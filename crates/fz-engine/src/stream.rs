//! P5 §8 (Entwurf `docs/entwurf/v2-funktionen.md`): GPU rechnet parallel zum Referenzorbit.
//!
//! Für eine neue Ansicht mit langem Orbit (Parameterebene K1/K2, `max_iter ≥ STREAM_MIN_ITER`,
//! geschätzte Referenzzeit ≥ `STREAM_MIN_SECONDS`) veröffentlicht der Referenz-Thread den Orbit der
//! Mitte blockweise (`fz_core::stream`). Sobald `STREAM_START` Werte vorliegen und der Kernel
//! übersetzt ist, legt die Ansicht einen GPU-Auftrag auf einem wachsenden Puffer an
//! (`fz_gpu::GpuStream`). Vor jedem Schritt holt [`Worker::stream_pump`] neue Blöcke ab, lädt sie
//! hoch und baut die BLA-Tabelle schrittweise (`fz_core::bla::IncrementalBla`, bitgleich zu
//! `bla::build`). Pixel parken am Ende des Präfixes; das Ergebnis ist bitgleich zur Rechnung
//! nacheinander.
//!
//! Endet der Orbit, setzt der Strom Endindex und Zyklus-Schleife. Ersetzt `auto_reference` die
//! Referenz danach (Newton zum Kern), wird der Auftrag verworfen und normal neu aufgesetzt.

use std::sync::Arc;
use std::time::Instant;

use fz_core::bla::{BlaOptions, IncrementalBla};
use fz_core::stream::OrbitStream;
use fz_gpu::{DeepFx, GpuStream, NumType};

use crate::render::{GpuUnit, Unit};
use crate::view::{VStage, ViewTask};
use crate::worker::Worker;
use crate::Phase;

/// Streamen erst ab so vielen Iterationen (darunter ist der Orbit kurz).
pub(crate) const STREAM_MIN_ITER: u64 = 1 << 17;
/// … und ab dieser geschätzten Rechenzeit der Referenz (s).
pub(crate) const STREAM_MIN_SECONDS: f64 = 0.25;
/// Auftrag anlegen, sobald so viele Orbitwerte vorliegen.
pub(crate) const STREAM_START: usize = 1 << 16;

/// Laufender Strom einer Ansicht.
pub(crate) struct StreamRun {
    pub task_id: u64,
    pub core: Arc<OrbitStream>,
    pub gpu: Arc<GpuStream>,
    pub inc: Option<IncrementalBla>,
    /// Hochgeladene Orbitwerte
    pub sent: usize,
    pub finished: bool,
    /// `avail` beim letzten GPU-Schritt und ob er neue Pixel fertig hatte (Takt)
    pub last_step_avail: usize,
    pub last_fraction: f32,
    /// Referenz-Ergebnis schon übernommen
    pub resolved: bool,
}

/// Ergebnis von [`Worker::stream_pump`].
pub(crate) enum Pump {
    /// GPU-Schritt sinnvoll
    Step,
    /// Kein neuer Orbit und keine Bewegung: diesmal nicht rechnen
    Idle,
    /// Auftrag verworfen (Referenz ersetzt oder Fehler); die Ansicht wurde neu aufgesetzt
    Restarted,
}

impl Worker {
    /// Darf diese Ansicht streamen? (vor dem Start der Referenzrechnung)
    pub fn stream_wanted(&self, v: &ViewTask, est_seconds: f64) -> bool {
        let Some(d) = &v.deep else { return false };
        self.gpu_on().is_some()
            && self.compiler.is_some()
            && !v.force_cpu
            && !self.integrated
            && d.plan.map == fz_core::PixelMap::Param
            && fz_core::hp::family(d.plan.formula).is_some()
            && v.req.location.max_iter >= STREAM_MIN_ITER
            && est_seconds >= STREAM_MIN_SECONDS
            && std::env::var("FZ_STREAM").as_deref() != Ok("0")
            // Stripe braucht den Orbit mit Präfixsummen (nicht im Strom)
            && self.coloring.stripe.raw_params().is_none()
    }

    /// Wartet die Ansicht auf eine gestreamte Referenz mit genug Werten: GPU-Auftrag auf dem Strom
    /// anlegen. `true`, wenn die Ansicht jetzt rechnet.
    pub fn stream_try_start(&mut self, v: &mut ViewTask, id: u64) -> bool {
        let Some(task) = self.tasks.iter().find(|t| t.id == id) else { return false };
        let Some(core) = task.stream.clone() else { return false };
        if core.len() < STREAM_START {
            return false;
        }
        let point = task.point.clone();
        let (Some(r), Some(compiler), Some(dv)) = (self.gpu_on().cloned(), self.compiler.clone(), v.deep.clone()) else {
            return false;
        };
        let loc = v.req.location.clone();
        let (w, h) = (v.req.width, v.req.height);
        let cf = dv.plan.formula;
        let bla_ok = cf.info().bla && fz_core::bla::supports_bla(cf);
        let spacing_log2 = loc.spacing(h).log2_abs().min(dv.work.spacing(h).log2_abs());
        let mut t = fz_gpu::choose_number_type(&fz_gpu::LadderInput {
            spacing_log2,
            iters_per_pixel: Some(loc.max_iter as f64),
            bla_available: bla_ok,
            quality: false,
        });
        if self.settings.fast_deep_zoom && t == fz_gpu::BLA_TIER && fz_gpu::forced_number_type().is_none() {
            t = NumType::F32rBla;
        }
        if spacing_log2 < t.min_spacing_log2() {
            t = NumType::F32r;
        }
        // Innenerkennung: Automatik ohne fertige Referenz (vorige Ansicht, sonst viele Iterationen)
        let interior = match self.settings.interior_detection {
            crate::InteriorDetection::Off => false,
            crate::InteriorDetection::On => true,
            crate::InteriorDetection::Auto => self.interior_hint(&loc).unwrap_or(loc.max_iter >= crate::worker::INTERIOR_AUTO_MAX_ITER),
        };
        let fx = DeepFx { interior, stripe: false };
        let key = crate::compile::deep_key_fx(&dv.plan, t, v.want_de, fx);
        if !matches!(compiler.request(key), crate::compile::KState::Ready) {
            return false;
        }
        // |δc|_max wie die Tabellen im Zwischenspeicher (mit Reserve), Referenzpunkt = Mitte
        let off = point.offset_from(&dv.work);
        let rad = fz_core::paramap::mapped_radius(&dv.plan, &loc, w, h);
        let dc = fz_core::hp::fexp_of(fz_core::hp::cx_fe(off).abs() + fz_core::hp::fe_of(rad));
        let dc = fz_core::Fexp::new(dc.m * crate::refs::TABLE_DC_RESERVE, dc.e);
        let opts = BlaOptions { epsilon_log2: t.bla_epsilon_log2(), min_level: 3 };
        let inc = if t.has_bla() { IncrementalBla::new(cf, dc, &opts) } else { None };
        let cap = (loc.max_iter + 2).min(fz_core::reference::DEFAULT_MAX_ORBIT_LEN + 1);
        let gs = match r.create_stream(cf, t.orbit_format(), cap, inc.as_ref().map(|i| i.min_level())) {
            Ok(g) => g,
            Err(e) => {
                log::info!("Strom nicht möglich ({e}) – warte auf die Referenz");
                return false;
            }
        };
        let mut run = StreamRun {
            task_id: id,
            core,
            gpu: gs.clone(),
            inc,
            sent: 0,
            finished: false,
            last_step_avail: 0,
            last_fraction: 0.0,
            resolved: false,
        };
        let first = run.core.take();
        if first.first().is_none_or(|(s, _)| *s != 0) {
            return false; // Strom schon (teilweise) verbraucht
        }
        let z01: Vec<fz_core::OrbitZ> = first.first().map(|(_, v)| v.iter().take(2).copied().collect()).unwrap_or_default();
        if z01.len() < 2 || self.stream_feed(&r, &mut run, first).is_err() {
            return false;
        }
        let stub = Arc::new(fz_core::ReferenceOrbit {
            formula: cf,
            z: z01,
            period: None,
            escaped_at: None,
            ref_offset: off,
            max_log2: 0.0,
            min_log2: 0.0,
            cycle: None,
        });
        let dref = match r.stream_reference(&gs, stub) {
            Ok(d) => d,
            Err(_) => return false,
        };
        let mut dm = fz_gpu::DeepMapDesc::new(&dv.plan, &loc, &dv.work);
        dm.fx = fx;
        let desc = fz_gpu::FrameDesc {
            location: loc.clone(),
            width: w,
            height: h,
            tile: None,
            path: fz_gpu::PathSpec::Deep { reference: dref, number_type: Some(t), iters_hint: None, quality: false },
            distance_estimation: v.want_de,
            progressive: true,
            ref_offset: Some(off),
            deep: Some(dm),
        };
        let recycle = self.display.slots.get_mut(v.slot).and_then(|s| s.job.take());
        let job = match r.create_job(&desc, recycle) {
            Ok(j) => j,
            Err(e) => {
                self.on_gpu_error(&e);
                return false;
            }
        };
        log::info!("Ansicht {}: rechnet ab {} Orbitwerten parallel zur Referenz ({})", v.vgen, run.sent, t.key());
        v.stage = VStage::Render(Unit::Gpu(GpuUnit::new(job, Some(t))));
        v.stream = Some(run);
        v.on_gpu = true;
        v.interior = interior;
        v.probe_done = true;
        v.number_type = fz_i18n::trf!("{} · parallel zur Referenz", fz_i18n::tr(t.name_de()));
        v.t_render.get_or_insert_with(Instant::now);
        v.unit_shown = false;
        let (backend, nt) = (self.backend_gpu(), v.number_type.clone());
        self.set_status(|s| {
            s.phase = Phase::Preview;
            s.backend = backend;
            s.number_type = nt;
            s.interior = interior.then_some(0.0);
        });
        true
    }

    /// Blöcke hochladen und die Tabelle fortschreiben.
    fn stream_feed(&self, r: &fz_gpu::GpuRenderer, run: &mut StreamRun, chunks: Vec<(usize, Vec<fz_core::OrbitZ>)>) -> Result<(), fz_gpu::GpuError> {
        for (start, vals) in chunks {
            run.gpu.append(r, start, &vals)?;
            if let Some(inc) = run.inc.as_mut() {
                inc.push(start, &vals);
                for (lv, first, e) in inc.take_new() {
                    run.gpu.append_bla(r, lv, first, e)?;
                }
            }
            run.sent = start + vals.len();
        }
        Ok(())
    }

    /// Vor jedem Schritt einer gestreamten Ansicht: neue Blöcke, Ende des Orbits, Ergebnis der
    /// Referenzrechnung.
    pub fn stream_pump(&mut self, v: &mut ViewTask) -> Pump {
        let Some(r) = self.gpu_on().cloned() else { return Pump::Step };
        let Some(mut run) = v.stream.take() else { return Pump::Step };
        let chunks = run.core.take();
        if let Err(e) = self.stream_feed(&r, &mut run, chunks) {
            log::warn!("Strom: {e} – neu ohne Strom");
            return self.stream_abort(v, run);
        }
        if !run.finished
            && let Some(end) = run.core.end()
            && end.len == run.sent
        {
            run.gpu.finish(end.len, end.cycle);
            run.finished = true;
        }
        if !run.resolved {
            match self.take_ref(run.task_id) {
                None => {}
                Some(Ok(e)) => {
                    self.finished_refs.remove(&run.task_id);
                    if run.core.is_result(&e.r.orbit) {
                        // Die gestreamte Referenz ist das Ergebnis: übernehmen, Tabelle in den Speicher
                        v.ref_ms = v.t0.elapsed().as_secs_f32() * 1e3;
                        if run.finished
                            && let Some(inc) = &run.inc
                        {
                            e.insert_table(0, Arc::new(inc.table()));
                        }
                        let threads = e.r.threads;
                        self.set_status(|s| s.reference_threads = threads);
                        v.entry = Some(e);
                        run.resolved = true;
                    } else {
                        // ersetzt (Newton zum Kern): Auftrag verwerfen, normal neu aufsetzen
                        log::info!("Ansicht {}: Referenz ersetzt ({}) – Strom verworfen", v.vgen, e.describe());
                        v.ref_ms = v.t0.elapsed().as_secs_f32() * 1e3;
                        v.entry = Some(e);
                        self.stream_drop_job(v);
                        v.stage = VStage::Start;
                        v.probe_done = false;
                        self.view_prepare(v);
                        return Pump::Restarted;
                    }
                }
                Some(Err(e)) => {
                    self.finished_refs.remove(&run.task_id);
                    log::warn!("Strom: Referenz {e}");
                    return self.stream_abort(v, run);
                }
            }
        }
        // Takt: geparkte Pixel nicht leer drehen lassen
        let avail = run.gpu.avail() as usize;
        let frac = match &v.stage {
            VStage::Render(u) => u.fraction(),
            _ => 0.0,
        };
        let grew = avail.saturating_sub(run.last_step_avail) >= (1usize << 16).max(avail / 10);
        let moved = frac > run.last_fraction;
        let pump = if run.finished || grew || moved || run.last_step_avail == 0 {
            run.last_step_avail = avail;
            run.last_fraction = frac;
            Pump::Step
        } else {
            Pump::Idle
        };
        v.stream = Some(run);
        pump
    }

    fn stream_drop_job(&mut self, v: &mut ViewTask) {
        if let VStage::Render(Unit::Gpu(u)) = std::mem::replace(&mut v.stage, VStage::Start)
            && v.slot < self.display.slots.len()
        {
            self.display.slots[v.slot].job = Some(u.job);
        }
    }

    fn stream_abort(&mut self, v: &mut ViewTask, run: StreamRun) -> Pump {
        self.stream_drop_job(v);
        // Der Strom ist teilweise verbraucht: nicht noch einmal daraus rechnen
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == run.task_id) {
            t.stream = None;
        }
        v.stage = if self.tasks.iter().any(|t| t.id == run.task_id) { VStage::WaitRef(run.task_id) } else { VStage::Start };
        Pump::Restarted
    }
}
