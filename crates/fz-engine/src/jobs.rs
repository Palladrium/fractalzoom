//! Bildaufträge (`submit_image`, engine.md §4): Export, Vorschaubilder, Entdecken, Video.
//!
//! - **Vorrang:** Die interaktive Ansicht geht vor, Aufträge bekommen aber mindestens
//!   `JOB_SHARE` (¼) der Rechenzeit, solange die Ansicht rechnet (dann mit kurzen Schritten); ist
//!   die Ansicht fertig, rechnen nur noch die Aufträge (`worker.rs`, `schedule_step`).
//!   Vorschaubilder gehen vor Hintergrundaufträgen. Zwischen zwei Schritten (ein GPU-Submit bzw.
//!   ein CPU-Band) prüft die Engine auf Befehle.
//! - **Referenzen** von Hintergrundaufträgen werden festgehalten (`Worker::job_refs`): Ein Video
//!   verliert die Referenz seines Ziels nicht, wenn die Ansicht beim Erkunden neue Referenzen
//!   rechnet.
//! - **Kacheln:** Bilder über 4 Mio. Rechenpixel (z. B. 1440p mit 2×2-Supersampling) werden in
//!   Kacheln zu 1024×1024 Rechenpixeln gerechnet, gefärbt, verkleinert und ins Ergebnis kopiert.
//!   Es gibt keinen Rohdatenpuffer über das ganze Rechenbild.
//! - **Bildstatistik der Färbung bei Kacheln** (`n_min`, Histogramm, Näherung): Sie kommt aus
//!   einem Vorlauf in Ergebnisgröße *ohne* Supersampling (über 4 Mio. Pixel: halbe Kantenlänge)
//!   und gilt für alle Kacheln – daher keine Nähte. Abweichung zur Statistik des ganzen
//!   Rechenbildes: `n_min` kann im Supersampling-Raster etwas kleiner sein (solche Pixel bekommen
//!   `v = 0`, `value_v` ist nie negativ), das Histogramm ist eine Stichprobe jedes `s`-ten Pixels.
//!   Ohne Kacheln gilt die exakte Statistik des ganzen Rechenbildes (wie die GPU-Färbung).
//! - **Färbung der Aufträge** auf der CPU (`fz_color::color_pixel`, parallel), damit Kacheln die
//!   gemeinsame Statistik nutzen können; Verkleinern in linearem Licht nach RGBA8 oder RGBA16.
//! - **Rohdaten** (`want_raw`): in Ergebnisgröße (ohne Supersampling: das Rechenbild; mit
//!   Supersampling: der Vorlauf).
//! - **Rechenrechtecke** (`ImageJobOptions::compute_rects`, nur mit `raw_only`): Nur diese Rechtecke
//!   werden gerechnet (je ein Durchgang, große in Kacheln), alle anderen Pixel bleiben `PENDING`
//!   (Ring-Schlüsselbilder des Videos, engine.md §18).

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crossbeam_channel::Sender;
use fz_color::ImageColorStats;
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::types::flags;
use fz_core::{Location, RawImage};
use fz_gpu::KernelKey;
use fz_i18n::{tr, trf};

use crate::display;
use crate::refs::{self, DeepView, RefEntry, RefGoal};
use crate::render::{MakeResult, Path, Unit, UnitSpec};
use crate::worker::Worker;
use crate::{ImageFormat, ImageJob, ImageResult, JobEvent, JobPriority};

/// Größte Rechenfläche ohne Kacheln (Pixel).
const SINGLE_MAX_PX: u64 = 4_194_304;
/// Zielzeit eines CPU-Schritts eines Auftrags, solange die Ansicht rechnet (ms).
const CPU_SLICE_SHARED_MS: f64 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PassKind {
    /// Vorlauf in Ergebnisgröße (Statistik, Rohdaten)
    Prepass,
    /// Rechenbild (mit Supersampling)
    Main,
}

#[derive(Clone, Copy, Debug)]
struct Pass {
    kind: PassKind,
    /// Größe des Bildes dieses Durchgangs
    fw: u32,
    fh: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

enum JStage {
    Init,
    WaitRef(u64),
    Run,
}

pub(crate) struct JobRun {
    pub id: u64,
    pub job: ImageJob,
    pub tx: Sender<JobEvent>,
    pub cancel: Arc<AtomicBool>,
    t0: Instant,
    stage: JStage,
    loc: Location,
    ss: u32,
    path: Path,
    /// Deep-Weg: Plan und Arbeitsort (ADR 005)
    deep: Option<DeepView>,
    want_de: bool,
    entry: Option<Arc<RefEntry>>,
    passes: VecDeque<Pass>,
    cur: Option<(Pass, Unit)>,
    tiled: bool,
    stats: Option<ImageColorStats>,
    out8: Vec<u8>,
    out16: Vec<u16>,
    raw_out: Option<RawImage>,
    /// Zusatzkanal (Stripe) zu `raw_out`, sobald eine Kachel ihn liefert (Ergebnisgröße).
    aux_out: Option<Vec<fz_core::RawAux>>,
    prepass: Option<RawImage>,
    done_px: u64,
    total_px: u64,
    backend: String,
    number_type: String,
    waiting_kernel: Option<KernelKey>,
    last_progress: Instant,
    iters: Option<f64>,
    force_cpu: bool,
    /// Vorübergehende GPU-Fehler dieses Auftrags (siehe [`crate::worker::GPU_RETRIES`]).
    gpu_retries: u32,
    last_gpu_error: Option<Instant>,
    /// Pixel und Zeit der GPU (für den Zahlentyp im Ergebnis)
    any_gpu: bool,
    any_cpu: bool,
    /// Ergebnis/Abbruch/Fehler gesendet (sonst meldet `Drop` einen Fehler)
    pub ended: bool,
    /// Nur Rohdaten, keine Färbung (`ImageJobOptions::raw_only`)
    raw_only: bool,
    /// Vorgegebene Färbe-Statistik (`ImageJobOptions::color_stats`)
    fixed_stats: Option<ImageColorStats>,
    /// Nur diese Rechtecke rechnen (`ImageJobOptions::compute_rects`, nur mit `raw_only`)
    rects: Option<Vec<[u32; 4]>>,
    /// Diagnose: erster Rechenschritt, Schritte, GPU-Zeit und Submits.
    diag_start: Option<Instant>,
    diag_steps: u32,
    diag_gpu_ms: f64,
    diag_submits: u32,
}

impl Drop for JobRun {
    /// Ein Auftrag, der ohne Ergebnis verschwindet (interner Fehler im Schritt), meldet das – sonst
    /// wartete die Oberfläche ewig.
    fn drop(&mut self) {
        if !self.ended {
            let _ = self.tx.send(JobEvent::Failed(
                tr("interner Fehler der Engine – bitte erneut versuchen").into(),
            ));
        }
    }
}

impl JobRun {
    /// Beendet den Auftrag mit einem Ereignis.
    pub fn end(mut self, ev: JobEvent) {
        if matches!(ev, JobEvent::Cancelled) {
            self.cancel.store(true, Ordering::Relaxed);
        }
        let _ = self.tx.send(ev);
        self.ended = true;
    }

    pub fn new(
        id: u64,
        job: ImageJob,
        opts: crate::ImageJobOptions,
        tx: Sender<JobEvent>,
        cancel: Arc<AtomicBool>,
    ) -> JobRun {
        JobRun {
            id,
            loc: job.location.clone(),
            job,
            tx,
            cancel,
            t0: Instant::now(),
            stage: JStage::Init,
            ss: 1,
            path: Path::Standard,
            deep: None,
            want_de: false,
            entry: None,
            passes: VecDeque::new(),
            cur: None,
            tiled: false,
            stats: None,
            out8: Vec::new(),
            out16: Vec::new(),
            raw_out: None,
            aux_out: None,
            prepass: None,
            done_px: 0,
            total_px: 1,
            backend: String::new(),
            number_type: String::new(),
            waiting_kernel: None,
            last_progress: Instant::now(),
            iters: None,
            force_cpu: false,
            gpu_retries: 0,
            last_gpu_error: None,
            any_gpu: false,
            any_cpu: false,
            ended: false,
            raw_only: opts.raw_only,
            fixed_stats: opts.color_stats,
            rects: opts.compute_rects,
            diag_start: None,
            diag_steps: 0,
            diag_gpu_ms: 0.0,
            diag_submits: 0,
        }
    }

    /// Wartet der Auftrag auf eine Referenz?
    pub fn waiting_ref(&self) -> Option<u64> {
        match self.stage {
            JStage::WaitRef(id) => Some(id),
            _ => None,
        }
    }

    pub fn kernel_ready(&mut self, k: KernelKey) {
        if self.waiting_kernel == Some(k) {
            self.waiting_kernel = None;
        }
    }

    fn big(&self) -> (u32, u32) {
        (
            self.job.width.max(1) * self.ss,
            self.job.height.max(1) * self.ss,
        )
    }
}

impl Worker {
    pub fn jobs_runnable(&self) -> bool {
        self.jobs.iter().any(|j| self.job_runnable(j))
    }

    fn job_runnable(&self, j: &JobRun) -> bool {
        if j.cancel.load(Ordering::Relaxed) {
            return true;
        }
        match j.stage {
            JStage::WaitRef(id) => {
                self.finished_refs.contains_key(&id) || !self.tasks.iter().any(|t| t.id == id)
            }
            _ => match j.waiting_kernel {
                Some(k) => self
                    .compiler
                    .as_ref()
                    .is_none_or(|c| c.state(k) != crate::compile::KState::Pending),
                None => true,
            },
        }
    }

    /// Ein Schritt des wichtigsten lauffähigen Auftrags.
    pub fn jobs_step(&mut self) -> bool {
        let pick = self
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| self.job_runnable(j))
            .max_by_key(|(_, j)| {
                (
                    j.job.priority == JobPriority::Thumbnail,
                    std::cmp::Reverse(j.id),
                )
            })
            .map(|(i, _)| i);
        let Some(i) = pick else { return false };
        let mut j = self.jobs.remove(i);
        let keep = self.job_step(&mut j);
        if keep {
            self.jobs.insert(i.min(self.jobs.len()), j);
        } else {
            j.ended = true;
        }
        true
    }

    /// `false`: Auftrag erledigt (Ergebnis/Abbruch/Fehler gesendet).
    fn job_step(&mut self, j: &mut JobRun) -> bool {
        if j.cancel.load(Ordering::Relaxed) {
            let _ = j.tx.send(JobEvent::Cancelled);
            return false;
        }
        let r = match j.stage {
            JStage::Init => self.job_init(j),
            JStage::WaitRef(id) => match self.take_ref(id) {
                None => Ok(true),
                Some(Ok(e)) => {
                    self.finished_refs.remove(&id);
                    let (bw, bh) = j.big();
                    if e.usable(&FrameSpec::new(&j.loc, bw, bh)) {
                        if j.job.priority == JobPriority::Background {
                            self.pin_job_ref(&e);
                        }
                        j.entry = Some(e);
                        self.job_plan(j);
                    } else {
                        j.stage = JStage::Init; // Referenz passt nicht (mehr): neu besorgen
                    }
                    Ok(true)
                }
                Some(Err(e)) => {
                    self.finished_refs.remove(&id);
                    Err(trf!("Referenz: {}", e))
                }
            },
            JStage::Run => self.job_run(j),
        };
        match r {
            Ok(keep) => keep,
            Err(e) => {
                log::warn!("Bildauftrag {}: {e}", j.id);
                let _ = j.tx.send(JobEvent::Failed(e));
                false
            }
        }
    }

    fn job_init(&mut self, j: &mut JobRun) -> Result<bool, String> {
        let maxd = self.ctx.limits.max_texture_dimension_2d.max(16384);
        if j.job.width == 0 || j.job.height == 0 {
            return Err(tr("leere Bildgröße").into());
        }
        if j.job.width > maxd || j.job.height > maxd {
            return Err(trf!("Bild zu groß ({}×{})", j.job.width, j.job.height));
        }
        // Nur Rohdaten: in Ergebnisgröße, ohne Supersampling
        j.ss = if j.raw_only {
            1
        } else {
            j.job.supersample.clamp(1, 4)
        };
        let (bw, bh) = j.big();
        j.loc = j.job.location.clone();
        j.loc.ensure_precision(bh);
        j.deep = refs::deep_view(&j.loc, bw, bh);
        j.path = if j.deep.is_some() { Path::Deep } else { Path::Standard };
        j.want_de = j.job.coloring.wants_de()
            && fz_core::render::supports_de(j.loc.formula)
            && j.loc.julia.is_none();
        let Some(work) = j.deep.as_ref().map(|d| d.work.clone()) else {
            self.job_plan(j);
            return Ok(true);
        };
        // Referenzen im Arbeitsraum (ADR 005)
        let frame = FrameSpec::new(&work, bw, bh);
        // Zuerst die festgehaltenen Referenzen anderer Aufträge (Video: alle Schlüsselbilder teilen
        // sich die Referenz des Ziels), dann der allgemeine Zwischenspeicher.
        if let Some(e) = self
            .find_job_ref(&frame)
            .or_else(|| self.cache.find(&frame))
        {
            if j.job.priority == JobPriority::Background {
                self.pin_job_ref(&e);
            }
            j.entry = Some(e);
            self.job_plan(j);
            return Ok(true);
        }
        if let Some(t) = self
            .tasks
            .iter()
            .find(|t| !t.refine && t.usable_for(&frame))
        {
            j.stage = JStage::WaitRef(t.id);
            return Ok(true);
        }
        if refs::estimate_seconds(&work, bh) < 0.01 {
            let critical = self.cache.critical_for(&work, bh);
            let e = refs::compute(
                &work,
                bw,
                bh,
                &RefGoal::Auto,
                0.02,
                critical.as_ref(),
                &j.cancel,
                &no_progress,
            )?;
            let e = Arc::new(e);
            self.cache.insert(e.clone());
            if j.job.priority == JobPriority::Background {
                self.pin_job_ref(&e);
            }
            j.entry = Some(e);
            self.job_plan(j);
            return Ok(true);
        }
        let id = self.start_ref_task(&work, bw, bh, RefGoal::Auto, false);
        j.stage = JStage::WaitRef(id);
        Ok(true)
    }

    /// Durchgänge planen (Vorlauf, Kacheln) und Ausgabepuffer anlegen.
    fn job_plan(&mut self, j: &mut JobRun) {
        let (w, h) = (j.job.width.max(1), j.job.height.max(1));
        let (bw, bh) = j.big();
        let ss = j.ss;
        // Größe ohne Kacheln: auch durch den GPU-Speicher begrenzt (Zustand ≤ 40 Byte je Pixel)
        let lim = (self.ctx.limits.max_storage_buffer_binding_size / 40).max(65_536);
        // Integrierte GPU: kleine Kacheln (ein Schritt über viele Pixel kostet dort schon ~8 ms,
        // siehe `render::TiledGpu`)
        let tile_px = if self.integrated {
            self.tile_px.min(512)
        } else {
            self.tile_px
        }
        .max(64);
        let t = tile_px as u64;
        // Standard (1024er Kacheln): bis 4 Mio. Rechenpixel in einem Stück (iGPU: eine Kachel)
        let single_max = if self.integrated { t * t } else { 4 * t * t }.min(lim);
        j.tiled = bw as u64 * bh as u64 > single_max;
        let tile = ((tile_px / ss) * ss).max(ss);
        let mut passes = VecDeque::new();
        let mut tiles_of = |kind: PassKind, fw: u32, fh: u32, step: u32, one: bool| {
            if one {
                passes.push_back(Pass {
                    kind,
                    fw,
                    fh,
                    x: 0,
                    y: 0,
                    w: fw,
                    h: fh,
                });
                return;
            }
            let mut y = 0;
            while y < fh {
                let th = step.min(fh - y);
                let mut x = 0;
                while x < fw {
                    let tw = step.min(fw - x);
                    passes.push_back(Pass {
                        kind,
                        fw,
                        fh,
                        x,
                        y,
                        w: tw,
                        h: th,
                    });
                    x += tw;
                }
                y += th;
            }
        };
        // Vorlauf für die Statistik nur, wenn sie nicht vorgegeben ist und gefärbt wird
        let need_prepass =
            (j.tiled && j.fixed_stats.is_none() && !j.raw_only) || (j.job.want_raw && ss > 1);
        let mut total = 0u64;
        if need_prepass {
            let (pw, ph) = if !j.job.want_raw && (w as u64 * h as u64) > SINGLE_MAX_PX {
                (w.div_ceil(2), h.div_ceil(2))
            } else {
                (w, h)
            };
            let one = (pw as u64 * ph as u64) <= single_max;
            tiles_of(PassKind::Prepass, pw, ph, tile.max(1), one);
            total += pw as u64 * ph as u64;
            j.prepass = Some(RawImage::new(pw, ph));
        }
        // Ring-Schlüsselbilder (P5-4): nur die vorgegebenen Rechtecke rechnen, jedes für sich in
        // Kacheln (nur mit `raw_only`, dort gilt `ss = 1`, das Rechenbild ist das Ergebnisbild).
        let rects = j
            .rects
            .as_ref()
            .filter(|_| j.raw_only && ss == 1)
            .map(|r| clip_rects(r, bw, bh));
        let rects_used = rects.is_some();
        match rects {
            Some(rects) => {
                for [x, y, rw, rh] in rects {
                    let one = rw as u64 * rh as u64 <= single_max;
                    tile_rect(&mut passes, PassKind::Main, (bw, bh), [x, y, rw, rh], tile, one);
                    total += rw as u64 * rh as u64;
                }
            }
            None => {
                tiles_of(PassKind::Main, bw, bh, tile, !j.tiled);
                total += bw as u64 * bh as u64;
            }
        }
        j.passes = passes;
        j.total_px = total.max(1);
        match j.job.format {
            _ if j.raw_only => {}
            ImageFormat::Rgba8 => j.out8 = vec![0u8; (w as usize) * (h as usize) * 4],
            ImageFormat::Rgba16 => j.out16 = vec![0u16; (w as usize) * (h as usize) * 4],
        }
        if (j.job.want_raw || j.raw_only) && ss == 1 {
            let mut ro = RawImage::new(w, h);
            if rects_used {
                // Nicht gerechnete Pixel sind „noch nicht berechnet“ (Färbung: transparent)
                for p in &mut ro.pixels {
                    p.flags = flags::PENDING;
                }
            }
            j.raw_out = Some(ro);
        }
        j.stage = JStage::Run;
        log::debug!(
            "Bildauftrag {}: {w}×{h} ×{ss}, {} Durchgänge{}",
            j.id,
            j.passes.len(),
            if j.tiled { " (Kacheln)" } else { "" }
        );
    }

    fn job_iters(&self, j: &JobRun) -> f64 {
        if let Some(i) = j.iters {
            return i;
        }
        if let Some(hh) = self.hint
            && hh.formula == j.loc.formula
            && (hh.zoom_log2 - j.loc.zoom_log2).abs() <= 24.0
        {
            return hh.iters.min(j.loc.max_iter as f64);
        }
        match &j.entry {
            Some(e) => e.iters_estimate(j.loc.max_iter),
            None => (j.loc.max_iter as f64).min(1000.0),
        }
    }

    fn job_run(&mut self, j: &mut JobRun) -> Result<bool, String> {
        if j.cur.is_none() {
            let Some(p) = j.passes.pop_front() else {
                self.job_finish(j);
                return Ok(false);
            };
            let iters = self.job_iters(j);
            let interior = self.interior_for(j.entry.as_ref(), &j.loc, j.deep.as_ref());
            let stripe = self.stripe_for(&j.job.coloring, j.deep.as_ref(), j.entry.as_ref());
            let spec = UnitSpec {
                loc: &j.loc,
                w: p.fw,
                h: p.fh,
                tile: Some((p.x, p.y, p.w, p.h)),
                path: j.path,
                deep: j.deep.as_ref(),
                entry: j.entry.clone(),
                want_de: j.want_de,
                progressive: false,
                iters,
                cpu_target_ms: if j.job.priority == JobPriority::Thumbnail {
                    40.0
                } else {
                    120.0
                },
                force_cpu: j.force_cpu,
                allow_wait: j.job.priority == JobPriority::Background,
                bands: false,
                interior,
                stripe,
            };
            let loc = j.loc.clone();
            let _ = loc;
            match self.make_unit(&spec, None)? {
                MakeResult::Made(m) => {
                    if m.on_gpu {
                        j.any_gpu = true;
                    } else {
                        j.any_cpu = true;
                    }
                    if j.number_type.is_empty() || p.kind == PassKind::Main {
                        j.number_type = m.number_type;
                    }
                    j.cur = Some((p, m.unit));
                }
                MakeResult::WaitKernel(k) => {
                    j.waiting_kernel = Some(k);
                    j.passes.push_front(p);
                    return Ok(true);
                }
            }
        }
        let thumb = j.job.priority == JobPriority::Thumbnail;
        // Rechnet die Ansicht gerade (Mindestanteil, siehe `Worker::schedule_step`), bleiben die
        // Schritte der Aufträge so kurz wie die der Ansicht: Sie soll flüssig bleiben.
        let view_busy = self.view_runnable();
        let target = if view_busy {
            self.view_target_ms()
        } else {
            self.job_target_ms(thumb)
        };
        let cpu_ms = match (thumb, view_busy) {
            (_, true) => CPU_SLICE_SHARED_MS,
            (true, false) => 40.0,
            (false, false) => 120.0,
        };
        let gpu = self.gpu.clone();
        j.diag_start.get_or_insert_with(Instant::now);
        j.diag_steps += 1;
        let (p, unit) = j.cur.as_mut().expect("Durchgang");
        let p = *p;
        if let Unit::Cpu(u) = unit {
            u.target_ms = cpu_ms;
        }
        let res = match unit {
            Unit::Gpu(u) => match &gpu {
                Some(r) if !self.lost => u.slice(r, target).map_err(Some),
                _ => Err(Some(fz_gpu::GpuError::DeviceLost(
                    tr("GPU nicht verfügbar").into(),
                ))),
            },
            Unit::Tiled(t) => match &gpu {
                Some(r) if !self.lost => t.slice(r, target).map_err(Some),
                _ => Err(Some(fz_gpu::GpuError::DeviceLost(
                    tr("GPU nicht verfügbar").into(),
                ))),
            },
            Unit::Cpu(u) => u.slice(self.cpu_pool(), &j.cancel).map_err(|_| None),
        };
        let info = match res {
            Ok(i) => i,
            Err(None) => return Ok(true), // abgebrochen: oben behandelt
            Err(Some(e)) => {
                self.on_gpu_error(&e);
                j.force_cpu |= crate::worker::count_gpu_error(
                    &mut j.gpu_retries,
                    &mut j.last_gpu_error,
                    self.lost,
                    &e,
                );
                j.passes.push_front(p);
                j.cur = None;
                return Ok(true);
            }
        };
        let frac_px =
            (info.fraction.clamp(0.0, 1.0) as f64 * (p.w as u64 * p.h as u64) as f64) as u64;
        if info.finished {
            let (p, unit) = j.cur.take().expect("Durchgang");
            if let Some((_, total, n)) = unit.gpu_stats() {
                j.diag_gpu_ms += total;
                j.diag_submits += n;
            }
            // P5 §5: Zusatzkanal (Stripe) der Kachel
            let aux = unit.read_aux(gpu.as_ref()).ok().flatten();
            let raw = match unit {
                Unit::Cpu(u) => u.out,
                mut gu => match gu.read_raw(gpu.as_ref()) {
                    Ok(r) => r,
                    Err(e) => {
                        self.on_gpu_error(&e);
                        j.force_cpu |= crate::worker::count_gpu_error(
                            &mut j.gpu_retries,
                            &mut j.last_gpu_error,
                            self.lost,
                            &e,
                        );
                        j.passes.push_front(p);
                        return Ok(true);
                    }
                },
            };
            self.job_consume(j, p, raw, aux);
            j.done_px += p.w as u64 * p.h as u64;
            self.job_progress(j, 0, true);
        } else {
            self.job_progress(j, frac_px, false);
        }
        Ok(true)
    }

    fn job_progress(&self, j: &mut JobRun, extra: u64, force: bool) {
        if force || j.last_progress.elapsed().as_millis() >= 100 {
            j.last_progress = Instant::now();
            let p = ((j.done_px + extra) as f64 / j.total_px as f64).clamp(0.0, 1.0) as f32;
            let _ = j.tx.send(JobEvent::Progress(p));
        }
    }

    /// Ergebnis eines Durchgangs verarbeiten.
    fn job_consume(&mut self, j: &mut JobRun, p: Pass, raw: RawImage, aux: Option<Vec<fz_core::RawAux>>) {
        match p.kind {
            PassKind::Prepass => {
                if let Some(pre) = j.prepass.as_mut() {
                    blit_raw(pre, &raw, p.x, p.y);
                }
                if !j.passes.iter().any(|q| q.kind == PassKind::Prepass)
                    && let Some(pre) = j.prepass.take()
                {
                    j.stats = Some(display::stats_of(&pre));
                    let st = fz_core::IterStats::from_raw(&pre);
                    let f = st.interior_fraction as f64;
                    j.iters = Some(((1.0 - f) * st.mean + f * j.loc.max_iter as f64).max(1.0));
                    if j.job.want_raw
                        && j.ss > 1
                        && pre.width == j.job.width
                        && pre.height == j.job.height
                    {
                        j.raw_out = Some(pre);
                    }
                }
            }
            PassKind::Main if j.raw_only => {
                if let Some(ro) = j.raw_out.as_mut() {
                    blit_raw(ro, &raw, p.x, p.y);
                    blit_aux(&mut j.aux_out, ro.width, ro.height, aux.as_deref(), &raw, p.x, p.y);
                }
            }
            PassKind::Main => {
                let ss = j.ss;
                let own;
                let st = match (&j.fixed_stats, &j.stats) {
                    (Some(s), _) => s,
                    (None, Some(s)) if j.tiled => s,
                    _ => {
                        own = display::stats_of(&raw);
                        &own
                    }
                };
                let col = display::coloring_for_supersample(&j.job.coloring, ss);
                let rgba = display::colorize_cpu_aux(&raw, aux.as_deref(), &col, st, &self.pool);
                let (ow, oh) = (raw.width / ss, raw.height / ss);
                let (ox, oy) = (p.x / ss, p.y / ss);
                let w = j.job.width as usize;
                match j.job.format {
                    ImageFormat::Rgba8 => {
                        let small =
                            display::downsample8(&rgba, raw.width, raw.height, ss, &self.pool);
                        for row in 0..oh as usize {
                            let dst = ((oy as usize + row) * w + ox as usize) * 4;
                            let src = row * ow as usize * 4;
                            j.out8[dst..dst + ow as usize * 4]
                                .copy_from_slice(&small[src..src + ow as usize * 4]);
                        }
                    }
                    ImageFormat::Rgba16 => {
                        let small =
                            display::downsample16(&rgba, raw.width, raw.height, ss, &self.pool);
                        for row in 0..oh as usize {
                            let dst = ((oy as usize + row) * w + ox as usize) * 4;
                            let src = row * ow as usize * 4;
                            j.out16[dst..dst + ow as usize * 4]
                                .copy_from_slice(&small[src..src + ow as usize * 4]);
                        }
                    }
                }
                if ss == 1
                    && let Some(ro) = j.raw_out.as_mut()
                {
                    blit_raw(ro, &raw, p.x, p.y);
                    blit_aux(&mut j.aux_out, ro.width, ro.height, aux.as_deref(), &raw, p.x, p.y);
                }
            }
        }
    }

    fn job_finish(&mut self, j: &mut JobRun) {
        let backend = match (j.any_gpu, j.any_cpu) {
            (true, false) => self.backend_gpu(),
            (false, _) => self.backend_cpu(),
            (true, true) => format!("{} + {}", self.backend_gpu(), self.backend_cpu()),
        };
        j.backend = format!("{backend} · {}", j.number_type);
        let mut res = ImageResult {
            width: j.job.width,
            height: j.job.height,
            raw: j.raw_out.take(),
            aux: j.aux_out.take(),
            render_ms: j.t0.elapsed().as_secs_f32() * 1e3,
            backend: j.backend.clone(),
            ..Default::default()
        };
        match j.job.format {
            _ if j.raw_only => {}
            ImageFormat::Rgba8 => res.rgba8 = Some(std::mem::take(&mut j.out8)),
            ImageFormat::Rgba16 => res.rgba16 = Some(std::mem::take(&mut j.out16)),
        }
        let wait_ms = j
            .diag_start
            .map_or(0.0, |t| t.duration_since(j.t0).as_secs_f64() * 1e3);
        let run_ms = j
            .diag_start
            .map_or(0.0, |t| t.elapsed().as_secs_f64() * 1e3);
        log::debug!(
            "Bildauftrag {} {}×{} fertig in {:.0} ms (Warteschlange {wait_ms:.0} ms, Rechnen {run_ms:.0} ms, {} Schritte, GPU {:.0} ms in {} Submits; {})",
            j.id,
            j.job.width,
            j.job.height,
            res.render_ms,
            j.diag_steps,
            j.diag_gpu_ms,
            j.diag_submits,
            res.backend
        );
        let _ = j.tx.send(JobEvent::Progress(1.0));
        let _ = j.tx.send(JobEvent::Finished(Box::new(res)));
    }
}

/// Beschneidet Rechenrechtecke `[x, y, w, h]` auf das Bild `bw × bh` und lässt leere weg.
fn clip_rects(rects: &[[u32; 4]], bw: u32, bh: u32) -> Vec<[u32; 4]> {
    rects
        .iter()
        .filter_map(|&[x, y, w, h]| {
            let (x0, y0) = (x.min(bw), y.min(bh));
            let (x1, y1) = (x.saturating_add(w).min(bw), y.saturating_add(h).min(bh));
            (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
        })
        .collect()
}

/// Durchgänge für ein Rechteck des Bildes `full = (fw, fh)`: eines (`one`) oder Kacheln zu `step`.
fn tile_rect(
    passes: &mut VecDeque<Pass>,
    kind: PassKind,
    full: (u32, u32),
    [x0, y0, w, h]: [u32; 4],
    step: u32,
    one: bool,
) {
    let (fw, fh) = full;
    let step = step.max(1);
    let (sx, sy) = if one { (w, h) } else { (step, step) };
    let mut y = y0;
    while y < y0 + h {
        let th = sy.min(y0 + h - y);
        let mut x = x0;
        while x < x0 + w {
            let tw = sx.min(x0 + w - x);
            passes.push_back(Pass {
                kind,
                fw,
                fh,
                x,
                y,
                w: tw,
                h: th,
            });
            x += tw;
        }
        y += th;
    }
}

/// Kopiert eine Kachel in ein größeres Rohbild.
/// Kopiert den Zusatzkanal einer Kachel (`aux` parallel zu `src.pixels`) an `(x, y)` in den
/// Zusatzkanal des Ergebnisses (`dw × dh`, beim ersten Mal mit Nullen angelegt). Ohne Zusatzkanal
/// der Kachel geschieht nichts.
fn blit_aux(dst: &mut Option<Vec<fz_core::RawAux>>, dw: u32, dh: u32, aux: Option<&[fz_core::RawAux]>, src: &RawImage, x: u32, y: u32) {
    let Some(a) = aux.filter(|a| a.len() == src.pixels.len()) else {
        return;
    };
    let d = dst.get_or_insert_with(|| vec![fz_core::RawAux::default(); (dw as usize) * (dh as usize)]);
    for row in 0..src.height {
        let dy = y + row;
        if dy >= dh {
            break;
        }
        let n = src.width.min(dw.saturating_sub(x)) as usize;
        let o = (dy * dw + x) as usize;
        let s = (row * src.width) as usize;
        d[o..o + n].copy_from_slice(&a[s..s + n]);
    }
}

fn blit_raw(dst: &mut RawImage, src: &RawImage, x: u32, y: u32) {
    for row in 0..src.height {
        let dy = y + row;
        if dy >= dst.height {
            break;
        }
        let n = src.width.min(dst.width.saturating_sub(x)) as usize;
        let d = (dy * dst.width + x) as usize;
        let s = (row * src.width) as usize;
        dst.pixels[d..d + n].copy_from_slice(&src.pixels[s..s + n]);
    }
    let _ = flags::PENDING;
}
