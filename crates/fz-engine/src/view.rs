//! Interaktive Ansicht (`set_view`, engine.md §2): Rechenweg, Referenz, Leiter, progressive
//! Anzeige, Abbruch, Verfeinerung der Referenz, Umfärben.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use fz_color::Coloring;
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::reference::{deepest_pixel, worth_replacing};
use fz_core::types::flags;
use fz_core::{IterStats, RawImage};
use fz_gpu::{ColorizeOptions, KernelKey};
use fz_i18n::{tr, trf};

use crate::display;
use crate::refs::{self, DeepView, RefEntry, RefGoal};
use crate::render::{Path, Unit, UnitSpec, std_f64_ok};
use crate::worker::{Hint, Worker};
use crate::{DisplayImage, Phase, ViewRequest, ViewTimings};

/// Fortschritt `[0, 1]` als ganze Prozentzahl für die Statuszeile („45“).
fn pct(p: f32) -> String {
    fz_i18n::dec(p as f64 * 100.0, 0)
}

/// Höchstens so viele Verfeinerungen der Referenz je Ansicht (engine.md §2.2).
const MAX_REFINE: u32 = 2;
/// Neu färben höchstens alle 100 ms (engine.md §2.5).
const RECOLOR_MS: u128 = 100;

#[allow(clippy::large_enum_variant)]
pub(crate) enum VStage {
    Start,
    WaitRef(u64),
    Render(Unit),
    Done,
}

pub(crate) struct ViewTask {
    pub req: ViewRequest,
    pub vgen: u64,
    pub t0: Instant,
    pub cancel: Arc<AtomicBool>,
    pub stage: VStage,
    pub path: Path,
    /// Deep-Weg: Plan und Arbeitsort (ADR 005); `Some` genau bei `Path::Deep`.
    pub deep: Option<DeepView>,
    pub want_de: bool,
    pub slot: usize,
    pub entry: Option<Arc<RefEntry>>,
    pub ref_ms: f32,
    pub ref_reused: bool,
    pub table_ms: f32,
    pub t_render: Option<Instant>,
    pub preview_ms: Option<f32>,
    pub last_color: Option<Instant>,
    pub recolor: bool,
    pub published: bool,
    /// Die aktuelle Rechnung wurde schon einmal gefärbt.
    pub unit_shown: bool,
    pub refine_count: u32,
    pub refine_task: Option<u64>,
    pub probe_done: bool,
    pub iters: Option<f64>,
    pub hint_from_prev: bool,
    pub awaiting_kernel: Option<KernelKey>,
    pub switch_to_gpu: bool,
    pub force_cpu: bool,
    /// Vorübergehende GPU-Fehler dieser Ansicht (siehe [`crate::worker::GPU_RETRIES`]).
    pub gpu_retries: u32,
    pub last_gpu_error: Option<Instant>,
    pub number_type: String,
    pub on_gpu: bool,
    pub note: Option<String>,
    pub max_submit_ms: f64,
    pub gpu_ms: f64,
    pub submits: u32,
    /// P5: Innenerkennung dieser Rechnung (`Worker::interior_for`).
    pub interior: bool,
    /// P5 Strom: Zeitpunkt der ersten fertigen Pixel (ms seit `set_view`).
    pub first_pixels_ms: Option<f32>,
    /// P5 §8: Die Ansicht rechnet aus dem Präfix-Strom der Referenz.
    pub stream: Option<crate::stream::StreamRun>,
    /// P5 §5: Stripe-Zusatzkanal dieser Rechnung.
    pub stripe: Option<fz_core::stripe::StripeParams>,
}

/// Die zuletzt fertige Ansicht (Umfärben, Neustart bei Einstellungsänderung).
pub(crate) struct LastView {
    pub req: ViewRequest,
    pub vgen: u64,
    pub raw: Arc<RawImage>,
    pub slot: usize,
    pub slot_version: u64,
    pub has_de: bool,
    /// P5 §5: Zusatzkanal (Stripe) und seine Rechenparameter.
    pub aux: Option<Arc<Vec<fz_core::RawAux>>>,
    pub stripe: Option<fz_core::stripe::StripeParams>,
}

enum StepErr {
    Cancelled,
    Gpu(fz_gpu::GpuError),
}

impl Worker {
    pub fn view_runnable(&self) -> bool {
        matches!(
            self.view.as_ref().map(|v| &v.stage),
            Some(VStage::Start) | Some(VStage::Render(_))
        )
    }

    /// DE gewünscht und möglich?
    fn want_de(&self, loc: &fz_core::Location) -> bool {
        self.coloring.wants_de() && fz_core::render::supports_de(loc.formula) && loc.julia.is_none()
    }

    /// Neue Ansicht (aus `set_view`).
    pub fn new_view(&mut self, mut req: ViewRequest, vgen: u64) {
        let maxd = self.ctx.limits.max_texture_dimension_2d.max(1);
        req.width = req.width.clamp(1, maxd);
        req.height = req.height.clamp(1, maxd);
        req.location.ensure_precision(req.height);
        if let Some(old) = self.view.take() {
            self.retire_view(old);
        }
        // Abbruch-Flag der neuen Ansicht (nur, wenn keine neuere angefordert ist)
        let flag = {
            let mut ctl = self.shared.ctl.lock();
            if self.shared.view_gen.load(Ordering::SeqCst) != vgen {
                return;
            }
            let f = Arc::new(AtomicBool::new(false));
            *ctl = f.clone();
            f
        };
        let (w, h) = (req.width, req.height);
        if self.current_view.as_ref().is_none_or(|(_, g)| *g != vgen) {
            self.panics = 0;
        }
        self.current_view = Some((req.clone(), vgen));
        if self.display.w != w || self.display.h != h {
            self.display.ensure(&self.ctx.device, w, h);
        }
        let slot = self.display.back();
        let deep = refs::deep_view(&req.location, w, h);
        let path = if deep.is_some() { Path::Deep } else { Path::Standard };
        let want_de = self.want_de(&req.location);
        let mut v = ViewTask {
            req,
            vgen,
            t0: Instant::now(),
            cancel: flag,
            stage: VStage::Start,
            path,
            deep,
            want_de,
            slot,
            entry: None,
            ref_ms: 0.0,
            ref_reused: false,
            table_ms: 0.0,
            t_render: None,
            preview_ms: None,
            last_color: None,
            recolor: false,
            published: false,
            unit_shown: false,
            refine_count: 0,
            refine_task: None,
            probe_done: false,
            iters: None,
            hint_from_prev: false,
            awaiting_kernel: None,
            switch_to_gpu: false,
            force_cpu: false,
            gpu_retries: 0,
            last_gpu_error: None,
            number_type: String::new(),
            on_gpu: false,
            note: None,
            max_submit_ms: 0.0,
            gpu_ms: 0.0,
            submits: 0,
            interior: false,
            first_pixels_ms: None,
            stream: None,
            stripe: None,
        };
        let err = self.gpu_error.clone();
        let limit = crate::render::precision_exhausted(&v.req.location, h);
        self.set_status(|s| {
            s.view_generation = vgen;
            s.phase = Phase::Preview;
            s.progress = 0.0;
            s.message = tr("Vorschau").into();
            s.error = err;
            s.precision_limit = limit;
            s.interior = None;
        });
        self.view_start(&mut v);
        self.view = Some(v);
        self.cancel_unused_tasks();
    }

    /// Alte Ansicht verwerfen: GPU-Puffer zur Wiederverwendung in ihre Fläche zurücklegen.
    fn retire_view(&mut self, old: ViewTask) {
        if let VStage::Render(Unit::Gpu(u)) = old.stage
            && old.slot < self.display.slots.len()
        {
            self.display.slots[old.slot].job = Some(u.job);
        }
    }

    /// Referenz besorgen (Zwischenspeicher, laufende Rechnung, sofort oder im Hintergrund).
    fn view_start(&mut self, v: &mut ViewTask) {
        if v.path == Path::Standard {
            self.view_prepare(v);
            return;
        }
        let (w, h) = (v.req.width, v.req.height);
        // Referenzen im Arbeitsraum (ADR 005; K1/K2 in der Parameterebene: der Ort selbst)
        let Some(loc) = v.deep.as_ref().map(|d| d.work.clone()) else {
            self.view_prepare(v);
            return;
        };
        let frame = FrameSpec::new(&loc, w, h);
        if let Some(e) = self.cache.find(&frame) {
            v.entry = Some(e);
            v.ref_reused = true;
            self.view_prepare(v);
            return;
        }
        if let Some(t) = self
            .tasks
            .iter()
            .find(|t| !t.refine && t.usable_for(&frame))
        {
            v.stage = VStage::WaitRef(t.id);
            self.set_status(|s| {
                s.phase = Phase::Reference;
                s.message = tr("Referenzpunkt").into();
            });
            return;
        }
        if refs::estimate_seconds(&loc, h) < 0.01 {
            let t0 = Instant::now();
            let critical = self.cache.critical_for(&loc, h);
            // Fehler = abgebrochen: eine neue Ansicht kommt
            if let Ok(e) = refs::compute(
                &loc,
                w,
                h,
                &RefGoal::Auto,
                0.02,
                critical.as_ref(),
                &v.cancel,
                &no_progress,
            ) {
                let e = Arc::new(e);
                self.cache.insert(e.clone());
                v.entry = Some(e);
                v.ref_ms = t0.elapsed().as_secs_f32() * 1e3;
                self.view_prepare(v);
            }
            return;
        }
        // P5 §8: lange Orbits im Strom rechnen (die GPU beginnt mit dem fertigen Präfix)
        let stream = self.stream_wanted(v, refs::estimate_seconds(&loc, h));
        let id = self.start_ref_task_with(&loc, w, h, RefGoal::Auto, false, stream);
        v.stage = VStage::WaitRef(id);
        self.set_status(|s| {
            s.phase = Phase::Reference;
            s.progress = 0.0;
            s.message = trf!("Referenzpunkt {} %", 0);
        });
    }

    /// Iterationen je Pixel für die Leiter: aus der vorigen Ansicht, sonst aus der Referenz.
    fn iters_for(&self, v: &ViewTask) -> (f64, bool) {
        let loc = &v.req.location;
        if let Some(hh) = self.hint
            && hh.formula == loc.formula
            && (hh.zoom_log2 - loc.zoom_log2).abs() <= 24.0
        {
            return (hh.iters.min(loc.max_iter as f64), true);
        }
        match &v.entry {
            Some(e) => (e.iters_estimate(loc.max_iter), false),
            None => ((loc.max_iter as f64).min(1000.0), false),
        }
    }

    /// Rechnung aufsetzen (GPU oder CPU).
    pub(crate) fn view_prepare(&mut self, v: &mut ViewTask) {
        let (iters, from_prev) = match v.iters {
            Some(i) => (i, v.hint_from_prev),
            None => self.iters_for(v),
        };
        v.iters = Some(iters);
        v.hint_from_prev = from_prev;
        // alte Rechnung dieser Ansicht (Neustart) bzw. Puffer der Fläche wiederverwenden
        let recycle = match std::mem::replace(&mut v.stage, VStage::Start) {
            VStage::Render(Unit::Gpu(u)) => Some(u.job),
            _ => self
                .display
                .slots
                .get_mut(v.slot)
                .and_then(|s| s.job.take()),
        };
        if v.path == Path::Deep {
            self.set_status(|s| {
                s.phase = Phase::Table;
                s.message = tr("Sprungtabelle").into();
            });
        }
        v.interior = self.interior_for(v.entry.as_ref(), &v.req.location, v.deep.as_ref());
        v.stripe = self.stripe_for(&self.coloring, v.deep.as_ref(), v.entry.as_ref());
        let threads = v.entry.as_ref().map_or(0, |e| e.r.threads);
        let interior = v.interior;
        self.set_status(|s| {
            s.interior = interior.then_some(0.0);
            s.reference_threads = threads;
        });
        let spec = UnitSpec {
            loc: &v.req.location,
            w: v.req.width,
            h: v.req.height,
            tile: None,
            path: v.path,
            deep: v.deep.as_ref(),
            entry: v.entry.clone(),
            want_de: v.want_de,
            progressive: true,
            iters,
            cpu_target_ms: 50.0,
            force_cpu: v.force_cpu,
            allow_wait: false,
            bands: true,
            interior: v.interior,
            stripe: v.stripe,
        };
        match self.make_unit(&spec, recycle) {
            Ok(crate::render::MakeResult::Made(m)) => {
                v.table_ms += m.table_ms;
                v.number_type = m.number_type;
                v.on_gpu = m.on_gpu;
                v.awaiting_kernel = m.pending_kernel;
                v.note = m.note;
                v.switch_to_gpu = false;
                v.unit_shown = false;
                v.t_render.get_or_insert_with(Instant::now);
                v.stage = VStage::Render(m.unit);
                let backend = if v.on_gpu {
                    self.backend_gpu()
                } else {
                    self.backend_cpu()
                };
                let nt = v.number_type.clone();
                self.set_status(|s| {
                    s.phase = Phase::Preview;
                    s.message = tr("Vorschau").into();
                    s.backend = backend;
                    s.number_type = nt;
                });
            }
            Ok(crate::render::MakeResult::WaitKernel(_)) => {
                v.stage = VStage::Start;
            }
            Err(e) => {
                log::error!("Ansicht {}: {e}", v.vgen);
                self.set_status(|s| {
                    s.phase = Phase::Done;
                    s.progress = 1.0;
                    s.message = trf!("Fehler: {}", e);
                });
                v.stage = VStage::Done;
            }
        }
    }

    /// Ein Schritt der Ansicht. `true`, wenn gearbeitet wurde.
    pub fn view_step(&mut self) -> bool {
        let Some(mut v) = self.view.take() else {
            return false;
        };
        let did = match &v.stage {
            VStage::Start => {
                self.view_start(&mut v);
                true
            }
            VStage::WaitRef(id) => {
                let id = *id;
                // P5 §8: genug Orbit im Strom → schon jetzt auf der GPU rechnen
                if self.stream_try_start(&mut v, id) {
                    self.view = Some(v);
                    return true;
                }
                match self.take_ref(id) {
                    None => false,
                    Some(Ok(e)) => {
                        self.finished_refs.remove(&id);
                        let frame = FrameSpec::new(&v.req.location, v.req.width, v.req.height);
                        if e.usable(&frame) {
                            v.ref_ms = v.t0.elapsed().as_secs_f32() * 1e3;
                            v.entry = Some(e);
                            self.view_prepare(&mut v);
                        } else {
                            v.stage = VStage::Start;
                        }
                        true
                    }
                    Some(Err(e)) => {
                        self.finished_refs.remove(&id);
                        if self.newer_view_requested(v.vgen) {
                            false
                        } else {
                            log::warn!("Referenz für Ansicht {}: {e} – neuer Versuch", v.vgen);
                            v.stage = VStage::Start;
                            true
                        }
                    }
                }
            }
            VStage::Render(_) => {
                if v.switch_to_gpu {
                    self.view_prepare(&mut v);
                    true
                } else if v.stream.is_some() {
                    // P5 §8: Strom nachführen, dann (falls sinnvoll) ein Schritt
                    match self.stream_pump(&mut v) {
                        crate::stream::Pump::Step => {
                            self.view_render_step(&mut v);
                            true
                        }
                        crate::stream::Pump::Idle => {
                            self.refresh_stream_status(&v);
                            std::thread::sleep(std::time::Duration::from_millis(2));
                            false
                        }
                        crate::stream::Pump::Restarted => true,
                    }
                } else {
                    self.view_render_step(&mut v);
                    true
                }
            }
            VStage::Done => false,
        };
        self.view = Some(v);
        did
    }

    fn view_render_step(&mut self, v: &mut ViewTask) {
        let target = self.view_target_ms();
        let gpu = self.gpu.clone();
        let res = {
            let VStage::Render(unit) = &mut v.stage else {
                return;
            };
            match unit {
                Unit::Gpu(u) => match &gpu {
                    Some(r) if !self.lost => u.slice(r, target).map_err(StepErr::Gpu),
                    _ => Err(StepErr::Gpu(fz_gpu::GpuError::DeviceLost(
                        tr("GPU nicht verfügbar").into(),
                    ))),
                },
                Unit::Tiled(t) => match &gpu {
                    Some(r) if !self.lost => t.slice(r, target).map_err(StepErr::Gpu),
                    _ => Err(StepErr::Gpu(fz_gpu::GpuError::DeviceLost(
                        tr("GPU nicht verfügbar").into(),
                    ))),
                },
                Unit::Cpu(u) => u
                    .slice(self.cpu_pool(), &v.cancel)
                    .map_err(|_| StepErr::Cancelled),
            }
        };
        let info = match res {
            Ok(i) => i,
            Err(StepErr::Cancelled) => {
                if !self.newer_view_requested(v.vgen) && !self.shutdown {
                    let mut ctl = self.shared.ctl.lock();
                    if self.shared.view_gen.load(Ordering::SeqCst) == v.vgen {
                        let f = Arc::new(AtomicBool::new(false));
                        *ctl = f.clone();
                        v.cancel = f;
                    }
                }
                return;
            }
            Err(StepErr::Gpu(e)) => {
                self.on_gpu_error(&e);
                if crate::worker::count_gpu_error(
                    &mut v.gpu_retries,
                    &mut v.last_gpu_error,
                    self.lost,
                    &e,
                ) {
                    v.force_cpu = true;
                }
                v.probe_done = true;
                if let VStage::Render(_) = &v.stage {
                    v.stage = VStage::Start;
                }
                if self.lost {
                    for s in self.display.slots.iter_mut() {
                        s.job = None;
                    }
                }
                self.view_prepare(v);
                return;
            }
        };
        if let VStage::Render(unit) = &v.stage
            && let Some((max, total, n)) = unit.gpu_stats()
        {
            v.max_submit_ms = max;
            v.gpu_ms = total;
            v.submits = n;
        }
        if info.preview_done && v.preview_ms.is_none() {
            v.preview_ms = Some(v.t0.elapsed().as_secs_f32() * 1e3);
        }
        if info.fraction > 0.0 && v.first_pixels_ms.is_none() {
            v.first_pixels_ms = Some(v.t0.elapsed().as_secs_f32() * 1e3);
        }
        // Leiter prüfen und Referenz verfeinern (einmal, nach der Vorschau, nur GPU-Deep)
        if info.preview_done && !info.finished && !v.probe_done && v.on_gpu && v.path == Path::Deep
        {
            v.probe_done = true;
            if self.view_probe(v) {
                return; // neu aufgesetzt
            }
        }
        let since = v.last_color.map_or(u128::MAX, |t| t.elapsed().as_millis());
        // Bänder (iGPU): Zusammensetzen kostet Lesen und Hochladen – seltener färben
        let recolor_ms = if matches!(&v.stage, VStage::Render(Unit::Tiled(_))) {
            250
        } else {
            RECOLOR_MS
        };
        let early = v.t_render.is_some_and(|t| t.elapsed().as_millis() > 150);
        // Teilweise Vorschau nur, solange von dieser Ansicht noch nichts zu sehen ist (sonst würde
        // ein Neustart auf der GPU das CPU-Bild durch ein fast leeres ersetzen).
        let due = info.finished
            || (info.preview_done && (v.recolor || !v.unit_shown || since >= recolor_ms))
            || (!info.preview_done && !v.published && early && since >= recolor_ms);
        if due {
            self.view_colorize(v);
        }
        let p = info.fraction.clamp(0.0, 1.0);
        let note = v.note.clone();
        let phase = if info.preview_done {
            Phase::Pixels
        } else {
            Phase::Preview
        };
        // P5 §8: parallel zur Referenz auch deren Fortschritt zeigen
        let refp = v.stream.as_ref().filter(|s| !s.resolved).map(|s| self.task_progress(s.task_id));
        self.set_status(|s| {
            s.phase = phase;
            s.progress = p;
            s.message = match (phase, note) {
                (Phase::Preview, None) => tr("Vorschau").into(),
                (Phase::Preview, Some(n)) => trf!("Vorschau ({})", n),
                (_, None) => trf!("Rechne {} %", pct(p)),
                (_, Some(n)) => trf!("Rechne {} % ({})", pct(p), n),
            };
            if let Some(rp) = refp {
                s.message.push_str(&trf!(" · Referenzpunkt {} %", pct(rp)));
            }
        });
        if info.finished {
            self.view_finish(v);
        }
    }

    /// Nach der Vorschau: Rohdaten der Vorschaupixel lesen, Leiter prüfen, ggf. Referenz
    /// verfeinern. `true`, wenn die Rechnung neu aufgesetzt wurde.
    fn view_probe(&mut self, v: &mut ViewTask) -> bool {
        let Some(entry) = v.entry.clone() else {
            return false;
        };
        let f = v.deep.as_ref().map_or(v.req.location.formula, |d| d.plan.formula);
        let bla_formula = f.info().bla && fz_core::bla::supports_bla(f);
        let early_escape = entry.r.orbit.period.is_none() && entry.r.orbit.escaped_at.is_some();
        let need_ladder = !v.hint_from_prev && bla_formula;
        let need_refine = early_escape && v.refine_count < MAX_REFINE && v.refine_task.is_none();
        if !need_ladder && !need_refine {
            return false;
        }
        let Some(r) = self.gpu.clone() else {
            return false;
        };
        let VStage::Render(unit) = &mut v.stage else {
            return false;
        };
        if !unit.on_gpu() {
            return false;
        }
        let cur_ty = unit.gpu_type();
        let raw = match unit.read_raw(Some(&r)) {
            Ok(r) => r,
            Err(e) => {
                self.on_gpu_error(&e);
                return false;
            }
        };
        let (w, h) = (v.req.width, v.req.height);
        let (pw, ph) = (w.div_ceil(4), h.div_ceil(4));
        let mut prev = RawImage::new(pw, ph);
        let max_iter = v.req.location.max_iter as f64;
        let (mut sum, mut cnt) = (0.0f64, 0u64);
        for j in 0..ph {
            for i in 0..pw {
                let p = raw.get(i * 4, j * 4);
                prev.pixels[(j * pw + i) as usize] = p;
                if p.flags & flags::PENDING != 0 {
                    continue;
                }
                sum += if p.flags & flags::INTERIOR != 0 {
                    max_iter
                } else {
                    p.n as f64 + p.frac.max(0.0) as f64
                };
                cnt += 1;
            }
        }
        let mut restart = false;
        if need_ladder && cnt > 0 {
            let avg = sum / cnt as f64;
            let has_bla = cur_ty.is_some_and(|t| t.has_bla());
            let want_bla = avg >= fz_gpu::BLA_MIN_ITERS;
            // Nur bei deutlichem Unterschied neu starten (Hysterese)
            if (want_bla && !has_bla && avg >= 1.5 * fz_gpu::BLA_MIN_ITERS)
                || (!want_bla && has_bla && avg < 0.5 * fz_gpu::BLA_MIN_ITERS)
            {
                log::info!("Leiter: Vorschau zeigt {avg:.0} It./Pixel – neuer Zahlentyp");
                v.iters = Some(avg);
                v.hint_from_prev = true;
                restart = true;
            }
        }
        if need_refine && worth_replacing(&entry.r, &prev) {
            self.start_refine(v, &prev);
        }
        if restart {
            self.view_prepare(v);
        }
        restart
    }

    /// Verfeinerung: tiefstes Pixel als neue Referenz (Hintergrund).
    fn start_refine(&mut self, v: &mut ViewTask, img: &RawImage) {
        let (w, h) = (v.req.width, v.req.height);
        let Some(work) = v.deep.as_ref().map(|d| d.work.clone()) else {
            return;
        };
        if let Some((x, y)) = deepest_pixel(img, w, h) {
            // Pixel im Arbeitsraum (K3: über die lokale Ähnlichkeit, nur als Startpunkt)
            let id = self.start_ref_task(&work, w, h, RefGoal::Pixel { x, y }, true);
            v.refine_task = Some(id);
            v.refine_count += 1;
            log::info!("Referenz früh entkommen – verfeinere mit Pixel ({x}, {y})");
        }
    }

    /// Eine verfeinerte Referenz ist fertig: laufende Ansicht umstellen, wenn sie noch am Anfang
    /// steht (sonst gilt sie ab der nächsten Ansicht).
    pub fn on_refined(&mut self, e: Arc<RefEntry>) {
        let Some(mut v) = self.view.take() else {
            return;
        };
        let frac = match &v.stage {
            VStage::Render(u) => u.fraction(),
            _ => 1.0,
        };
        let work = v.deep.as_ref().map_or_else(|| v.req.location.clone(), |d| d.work.clone());
        let frame = FrameSpec::new(&work, v.req.width, v.req.height);
        v.refine_task = None;
        if frac < 0.5 && matches!(v.stage, VStage::Render(_)) && e.usable(&frame) {
            log::info!("Ansicht {}: wechsle auf verfeinerte Referenz", v.vgen);
            v.entry = Some(e);
            v.probe_done = false;
            self.view_prepare(&mut v);
        }
        self.view = Some(v);
    }

    /// Färbt den aktuellen Stand der Ansicht in ihre Fläche und veröffentlicht sie.
    fn view_colorize(&mut self, v: &mut ViewTask) {
        let VStage::Render(unit) = &mut v.stage else {
            return;
        };
        let (w, h) = (v.req.width, v.req.height);
        if v.slot >= self.display.slots.len() {
            return;
        }
        let tex = self.display.slots[v.slot].tex.clone();
        match unit {
            Unit::Gpu(u) => {
                let Some(r) = self.gpu.clone() else { return };
                if let Err(e) = r.colorize(
                    &u.job,
                    &self.coloring,
                    &tex,
                    ColorizeOptions { preview_fill: true },
                ) {
                    self.on_gpu_error(&e);
                    return;
                }
            }
            Unit::Tiled(t) => {
                let Some(r) = self.gpu.clone() else { return };
                if let Err(e) = t.assemble(&r) {
                    self.on_gpu_error(&e);
                    return;
                }
                let (raw, aux) = (t.raw.clone(), t.aux.clone());
                self.colorize_raw_to(&tex, &raw, aux.as_deref(), true);
            }
            Unit::Cpu(u) => {
                let (raw, aux) = (u.out.clone(), u.aux.clone());
                self.colorize_raw_to(&tex, &raw, aux.as_deref(), false);
            }
        }
        let generation = self.display.publish(v.slot);
        *self.shared.display.lock() = Some(DisplayImage {
            texture: tex,
            generation,
            width: w,
            height: h,
            view_generation: v.vgen,
        });
        v.published = true;
        v.unit_shown = true;
        v.recolor = false;
        v.last_color = Some(Instant::now());
    }

    /// Färbt ein Rohbild in eine Textur: GPU, wenn verfügbar (Auto), sonst CPU + Upload.
    pub fn colorize_raw_to(&mut self, tex: &wgpu::Texture, raw: &RawImage, aux: Option<&[fz_core::RawAux]>, preview_fill: bool) {
        if raw.pixels.is_empty() {
            return;
        }
        if let Some(r) = self.gpu_on().cloned() {
            match r.colorize_raw_aux(raw, aux, &self.coloring, tex, ColorizeOptions { preview_fill }) {
                Ok(()) => return,
                Err(e) => self.on_gpu_error(&e),
            }
        }
        let st = display::stats_of(raw);
        let rgba = display::colorize_cpu_aux(raw, aux, &self.coloring, &st, &self.pool);
        display::upload(&self.ctx.queue, tex, &rgba, raw.width, raw.height);
    }

    fn view_finish(&mut self, v: &mut ViewTask) {
        let unit = match std::mem::replace(&mut v.stage, VStage::Done) {
            VStage::Render(u) => u,
            other => {
                v.stage = other;
                return;
            }
        };
        let (w, h) = (v.req.width, v.req.height);
        let t_done = Instant::now();
        let total_ms = t_done.duration_since(v.t0).as_secs_f32() * 1e3;
        let pixels_ms = v
            .t_render
            .map_or(total_ms, |t| t_done.duration_since(t).as_secs_f32() * 1e3);
        // P5 §5: Zusatzkanal (Stripe) für Umfärben und Analyse
        let aux = if v.stripe.is_some() {
            match unit.read_aux(self.gpu.as_ref()) {
                Ok(a) => a.map(Arc::new),
                Err(e) => {
                    self.on_gpu_error(&e);
                    None
                }
            }
        } else {
            None
        };
        let raw: Option<Arc<RawImage>> = match unit {
            Unit::Gpu(u) => {
                let res = self.gpu.as_ref().map(|r| r.read_raw(&u.job));
                let raw = match res {
                    Some(Ok(r)) => Some(Arc::new(r)),
                    Some(Err(e)) => {
                        self.on_gpu_error(&e);
                        None
                    }
                    None => None,
                };
                if !self.lost && v.slot < self.display.slots.len() {
                    self.display.slots[v.slot].job = Some(u.job);
                }
                raw
            }
            Unit::Tiled(mut t) => match self.gpu.clone().map(|r| t.assemble(&r).map(|_| ())) {
                Some(Ok(())) => Some(Arc::new(std::mem::take(&mut t.raw))),
                Some(Err(e)) => {
                    self.on_gpu_error(&e);
                    None
                }
                None => None,
            },
            Unit::Cpu(u) => Some(Arc::new(u.out)),
        };
        let loc = v.req.location.clone();
        let mut stats = None;
        let mut early = None;
        if let Some(raw) = &raw {
            let st = IterStats::from_raw(raw);
            let interior = st.interior_fraction as f64;
            // Innenerkennung (P5): Anteil der früh erkannten Pixel und ihre mittlere Erkennung
            let (mut ne, mut sn) = (0u64, 0.0f64);
            for p in raw.pixels.iter().filter(|p| p.flags & flags::INTERIOR_EARLY != 0) {
                ne += 1;
                sn += p.n as f64;
            }
            if v.interior {
                early = Some(ne as f32 / raw.pixels.len().max(1) as f32);
            }
            let late = interior - ne as f64 / raw.pixels.len().max(1) as f64;
            let det = if ne > 0 { sn / ne as f64 } else { 0.0 };
            let avg = (1.0 - interior) * st.mean + late.max(0.0) * loc.max_iter as f64 + (interior - late.max(0.0)) * det;
            self.hint = Some(Hint {
                formula: loc.formula,
                zoom_log2: loc.zoom_log2,
                iters: avg.max(1.0),
                interior: st.interior_fraction,
            });
            stats = Some(st);
            // Verfeinerung der Referenz für die nächsten Ansichten
            if v.path == Path::Deep
                && v.refine_count < MAX_REFINE
                && v.refine_task.is_none()
                && let Some(e) = v.entry.clone()
                && worth_replacing(&e.r, raw)
            {
                self.start_refine(v, raw);
            }
            *self.shared.last_raw.lock() = Some(raw.clone());
            if v.slot < self.display.slots.len() {
                self.last = Some(LastView {
                    req: v.req.clone(),
                    vgen: v.vgen,
                    raw: raw.clone(),
                    slot: v.slot,
                    slot_version: self.display.slots[v.slot].version,
                    has_de: v.want_de,
                    aux: aux.clone(),
                    stripe: v.stripe,
                });
            }
        }
        let limit = v.path == Path::Standard && !v.on_gpu && !std_f64_ok(&loc, h);
        let msg = if limit {
            tr("Fertig – Genauigkeitsgrenze von f64 erreicht").to_string()
        } else {
            tr("Fertig").to_string()
        };
        let timings = ViewTimings {
            view_generation: v.vgen,
            reference_ms: v.ref_ms,
            reference_reused: v.ref_reused,
            table_ms: v.table_ms,
            preview_ms: v.preview_ms.unwrap_or(total_ms),
            pixels_ms,
            total_ms,
            on_gpu: v.on_gpu,
            number_type: v.number_type.clone(),
            backend: if v.on_gpu {
                self.backend_gpu()
            } else {
                self.backend_cpu()
            },
            max_submit_ms: v.max_submit_ms as f32,
            gpu_ms: v.gpu_ms as f32,
            submits: v.submits,
            width: w,
            height: h,
            reference: v.entry.as_ref().map(|e| e.describe()).unwrap_or_default(),
            interior: early,
            first_pixels_ms: v.first_pixels_ms,
        };
        log::info!(
            "Ansicht {} fertig: {total_ms:.0} ms (Referenz {:.0} ms{}, Pixel {pixels_ms:.0} ms, {}), {}",
            v.vgen,
            v.ref_ms,
            if v.ref_reused { " wiederverwendet" } else { "" },
            v.number_type,
            timings.backend
        );
        *self.shared.timings.lock() = Some(timings.clone());
        let nt = v.number_type.clone();
        let err = self.gpu_error.clone();
        self.set_status(|s| {
            s.phase = Phase::Done;
            s.progress = 1.0;
            s.message = msg;
            s.last_render_ms = total_ms;
            s.iter_stats = stats;
            s.backend = timings.backend.clone();
            s.number_type = nt;
            s.error = err;
            s.interior = early;
        });
    }

    /// P5 §8: Status einer gestreamten Ansicht, die gerade auf Orbit wartet.
    fn refresh_stream_status(&self, v: &ViewTask) {
        if let Some(s) = v.stream.as_ref().filter(|s| !s.resolved) {
            let rp = self.task_progress(s.task_id);
            let p = match &v.stage {
                VStage::Render(u) => u.fraction(),
                _ => 0.0,
            };
            self.set_status(|st| {
                st.message = trf!("Rechne {} % · Referenzpunkt {} %", pct(p), pct(rp));
            });
        }
    }

    /// Statusanzeige während des Wartens auf die Referenz.
    pub fn refresh_waiting_status(&mut self) {
        if let Some(v) = &self.view
            && let VStage::WaitRef(id) = v.stage
        {
            let p = self.task_progress(id);
            self.set_status(|s| {
                s.phase = Phase::Reference;
                s.progress = p;
                s.message = trf!("Referenzpunkt {} %", pct(p));
            });
        }
    }

    /// Neue Färbung: Anzeige neu färben, ohne zu rechnen (engine.md §3).
    pub fn on_coloring(&mut self, c: Coloring) {
        let de_now = c.wants_de();
        // P5 §5: Stripe ein/aus oder andere Rechenparameter (Dichte s, Glättung) → neu rechnen
        let stripe_now = c.stripe.raw_params();
        self.coloring = c;
        let stripe_of = |p: Option<fz_core::stripe::StripeParams>| p.map(|p| (p.density, p.alpha_log2));
        if let Some(v) = self.view.as_ref()
            && v.deep.as_ref().is_some_and(|d| fz_core::hp::family(d.plan.formula).is_some())
            && stripe_of(v.stripe) != stripe_now
        {
            self.rerun_view();
            return;
        }
        if self.view.as_ref().is_none_or(|v| matches!(v.stage, VStage::Done))
            && let Some(l) = &self.last
            && fz_core::paramap::deep_plan(&l.req.location, l.req.width, l.req.height).is_some_and(|p| fz_core::hp::family(p.formula).is_some())
            && stripe_of(l.stripe) != stripe_now
        {
            self.rerun_view();
            return;
        }
        if let Some(v) = self.view.as_mut()
            && !matches!(v.stage, VStage::Done)
        {
            let need_de = de_now
                && !v.want_de
                && fz_core::render::supports_de(v.req.location.formula)
                && v.req.location.julia.is_none();
            if need_de {
                self.rerun_view();
                return;
            }
            if v.published {
                v.recolor = true;
                return;
            }
            self.recolor_last();
            return;
        }
        if let Some(l) = &self.last
            && de_now
            && !l.has_de
            && fz_core::render::supports_de(l.req.location.formula)
            && l.req.location.julia.is_none()
        {
            self.rerun_view();
            return;
        }
        self.recolor_last();
    }

    /// Färbt die zuletzt fertige Ansicht neu (falls sie angezeigt wird).
    fn recolor_last(&mut self) {
        let Some(l) = &self.last else { return };
        if self.display.front != Some((l.slot, l.slot_version))
            || l.slot >= self.display.slots.len()
        {
            return;
        }
        let tex = self.display.slots[l.slot].tex.clone();
        let raw = l.raw.clone();
        let aux = l.aux.clone();
        if let Some(r) = self.gpu_on().cloned()
            && let Some(job) = &self.display.slots[l.slot].job
            && job.is_finished()
            && job.size() == (raw.width, raw.height)
        {
            if let Err(e) = r.colorize(
                job,
                &self.coloring,
                &tex,
                ColorizeOptions { preview_fill: true },
            ) {
                self.on_gpu_error(&e);
            } else {
                return;
            }
        }
        self.colorize_raw_to(&tex, &raw, aux.as_deref().map(|a| a.as_slice()), false);
    }

    /// Aktuelle (oder letzte) Ansicht neu rechnen (Rechenweg/DE geändert).
    pub fn rerun_view(&mut self) {
        let req = match (&self.view, &self.last) {
            (Some(v), _) => Some((v.req.clone(), v.vgen)),
            (None, Some(l)) => Some((l.req.clone(), l.vgen)),
            _ => None,
        };
        if let Some((req, vgen)) = req
            && !self.newer_view_requested(vgen)
        {
            self.new_view(req, vgen);
        }
    }

    /// Nach Geräteverlust: laufende Ansicht auf der CPU neu aufsetzen.
    pub fn restart_view_on_cpu(&mut self) {
        let Some(mut v) = self.view.take() else {
            return;
        };
        if matches!(&v.stage, VStage::Render(u) if u.on_gpu()) {
            v.stage = VStage::Start;
            v.force_cpu = true;
            v.probe_done = true;
            if v.entry.is_some() || v.path == Path::Standard {
                self.view_prepare(&mut v);
            }
        }
        self.view = Some(v);
    }

    /// Kernel fertig: Ansicht, die deshalb auf der CPU rechnet, auf die GPU umstellen.
    pub fn on_kernel_ready(&mut self, k: KernelKey) {
        if let Some(v) = self.view.as_mut()
            && v.awaiting_kernel == Some(k)
        {
            v.awaiting_kernel = None;
            let frac = match &v.stage {
                VStage::Render(Unit::Cpu(u)) => u.fraction(),
                _ => 1.0,
            };
            if frac < 0.7 && !v.force_cpu {
                v.switch_to_gpu = true;
            }
        }
        for j in self.jobs.iter_mut() {
            j.kernel_ready(k);
        }
    }
}
