//! „Bild speichern“: hochaufgelöster Export als PNG (8/16 Bit) mit Metadaten.
//!
//! Ablauf in einem eigenen Thread (unabhängig von der Oberfläche, läuft auch bei minimiertem Fenster
//! weiter): Auftrag an die Engine über einen [`JobSubmitter`] (`JobPriority::Background`) →
//! Fortschritt → Ergebnis → PNG schreiben. Die Oberfläche liest nur den Stand ([`ExportState::poll`]).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::RecvTimeoutError;
use fz_color::Coloring;
use fz_core::Location;
use fz_engine::{ImageFormat, ImageJob, ImageResult, JobEvent, JobPriority, JobSubmitter};
use fz_i18n::{tr, trf};

use crate::settings::{ExportSettings, Resolution};

/// Zwischen Oberfläche und Export-Thread geteilter Stand.
#[derive(Default)]
struct Shared {
    /// Fortschritt der Berechnung (`f32`-Bits).
    progress: AtomicU32,
    /// Die Datei wird geschrieben.
    writing: AtomicBool,
    cancel: AtomicBool,
}

/// Ein laufender Export.
pub struct Running {
    pub path: PathBuf,
    pub started: Instant,
    /// Fortschritt der Berechnung in `[0, 1]` (in [`ExportState::poll`] aktualisiert).
    pub progress: f32,
    /// Die Datei wird gerade geschrieben.
    pub writing: bool,
    pub location: Location,
    /// Größe des Bildes (für Anzeige).
    pub size: [u32; 2],
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Result<PathBuf, String>>>,
}

impl Running {
    /// Geschätzte Restzeit (Sekunden) aus dem bisherigen Fortschritt.
    pub fn eta_s(&self) -> Option<f64> {
        let el = self.started.elapsed().as_secs_f64();
        (self.progress > 0.02 && !self.writing).then(|| el * (1.0 - self.progress as f64) / self.progress as f64)
    }
}

pub enum Phase {
    Idle,
    Rendering(Box<Running>),
    Done(PathBuf, f32),
    Failed(String),
}

pub struct ExportState {
    pub phase: Phase,
    /// Dateiname (ohne Ordner) im Dialog.
    pub file_name: String,
}

impl Default for ExportState {
    fn default() -> Self {
        ExportState { phase: Phase::Idle, file_name: String::new() }
    }
}

/// Grobe Schätzung für den Dialog.
#[derive(Clone, Copy, Debug)]
pub struct Estimate {
    pub megapixels: f64,
    pub millis: Option<f64>,
    pub bytes: f64,
}

/// Schätzt Dauer (aus der letzten interaktiven Rechenzeit) und Speicherbedarf (Rohdaten + Farbbild).
pub fn estimate(res: Resolution, ss: u32, sixteen: bool, view_px: f64, last_view_ms: f32) -> Estimate {
    let [w, h] = res.size();
    let px = w as f64 * h as f64 * (ss * ss) as f64;
    let millis = (last_view_ms > 0.0 && view_px > 0.0).then(|| last_view_ms as f64 * px / view_px);
    let out = w as f64 * h as f64 * if sixteen { 8.0 } else { 4.0 };
    // Rohpixel 16 Byte + gefärbt 4 Byte je Teilpixel (ohne Kachelung) + Ergebnis
    let bytes = px * 20.0 + out;
    Estimate { megapixels: px / 1e6, millis, bytes }
}

pub fn default_file_name(loc: &Location) -> String {
    crate::paths::sanitize_file_name(&format!(
        "Fractalzoom {} {}.png",
        tr(loc.formula.info().name),
        crate::win::local_timestamp()
    ))
}

impl ExportState {
    pub fn is_busy(&self) -> bool {
        matches!(self.phase, Phase::Rendering(_))
    }

    /// Wird die Datei gerade geschrieben (dann nicht mehr abbrechbar)?
    pub fn is_writing(&self) -> bool {
        matches!(&self.phase, Phase::Rendering(r) if r.writing)
    }

    /// Startet den Export im Hintergrund.
    pub fn start(
        &mut self,
        submitter: JobSubmitter,
        path: PathBuf,
        location: Location,
        coloring: Coloring,
        opts: &ExportSettings,
    ) {
        let size = opts.resolution.size();
        self.start_sized(submitter, path, location, coloring, size, opts.supersample, opts.sixteen_bit);
    }

    /// Wie [`Self::start`] mit ausdrücklicher Größe `[w, h]`, Kantenglättung und Farbtiefe (Automatik:
    /// unabhängig von den gespeicherten Werten des Dialogs).
    #[allow(clippy::too_many_arguments)]
    pub fn start_sized(
        &mut self,
        submitter: JobSubmitter,
        path: PathBuf,
        location: Location,
        coloring: Coloring,
        [w, h]: [u32; 2],
        supersample: u32,
        sixteen_bit: bool,
    ) {
        // Ein laufender Export wird zuerst sauber beendet (die Oberfläche bietet keinen zweiten Start an,
        // die Automatik schon): sonst liefe der alte Auftrag verwaist weiter.
        self.shutdown();
        let (w, h) = (w.clamp(16, 16384), h.clamp(16, 16384));
        let ss = supersample.clamp(1, 4);
        let mut location = location;
        location.ensure_precision(h * ss);
        let job = ImageJob {
            location: location.clone(),
            coloring: coloring.clone(),
            width: w,
            height: h,
            supersample: ss,
            format: if sixteen_bit { ImageFormat::Rgba16 } else { ImageFormat::Rgba8 },
            priority: JobPriority::Background,
            want_raw: false,
        };
        let shared = Arc::new(Shared::default());
        let sh = shared.clone();
        let (p, loc) = (path.clone(), location.clone());
        let thread = std::thread::Builder::new()
            .name("fz-export".into())
            .spawn(move || run_export(&submitter, job, &p, &loc, &coloring, &sh))
            .map_err(|e| log::error!("Export-Thread: {e}"))
            .ok();
        if thread.is_none() {
            self.phase = Phase::Failed(tr("Der Export konnte nicht gestartet werden.").into());
            return;
        }
        self.phase = Phase::Rendering(Box::new(Running {
            path,
            started: Instant::now(),
            progress: 0.0,
            writing: false,
            location,
            size: [w, h],
            shared,
            thread,
        }));
    }

    /// Bricht die Berechnung ab (ein laufendes Schreiben wird noch beendet).
    pub fn cancel(&mut self) {
        if let Phase::Rendering(r) = &self.phase
            && !r.writing
        {
            r.shared.cancel.store(true, Ordering::Relaxed);
            // „Abgebrochen.“ bleibt deutsch: Kennung, die Oberfläche und Automatik vergleichen (übersetzt erst beim Anzeigen)
            self.phase = Phase::Failed("Abgebrochen.".into());
        }
    }

    /// Stand abholen. Rückgabe: Ergebnis (fertig/Fehler), falls der Export gerade geendet hat.
    pub fn poll(&mut self) -> Option<Result<PathBuf, String>> {
        let Phase::Rendering(r) = &mut self.phase else { return None };
        r.progress = f32::from_bits(r.shared.progress.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        r.writing = r.shared.writing.load(Ordering::Relaxed);
        if !r.thread.as_ref().is_some_and(|t| t.is_finished()) {
            return None;
        }
        let secs = r.started.elapsed().as_secs_f32();
        let res = match r.thread.take().map(|t| t.join()) {
            Some(Ok(res)) => res,
            _ => Err(tr("Schreiben abgestürzt").into()),
        };
        self.phase = match &res {
            Ok(p) => Phase::Done(p.clone(), secs),
            Err(e) => Phase::Failed(e.clone()),
        };
        Some(res)
    }

    /// Beim Beenden: Berechnung abbrechen, ein laufendes Schreiben noch fertigstellen.
    pub fn shutdown(&mut self) {
        if let Phase::Rendering(r) = std::mem::replace(&mut self.phase, Phase::Idle) {
            r.shared.cancel.store(true, Ordering::Relaxed);
            if let Some(t) = r.thread {
                let _ = t.join();
            }
        }
    }
}

/// Der Export-Thread: rechnen lassen, Fortschritt melden, PNG schreiben.
fn run_export(
    submitter: &JobSubmitter,
    job: ImageJob,
    path: &std::path::Path,
    loc: &Location,
    col: &Coloring,
    sh: &Shared,
) -> Result<PathBuf, String> {
    let h = submitter.submit_image(job);
    loop {
        if sh.cancel.load(Ordering::Relaxed) {
            h.cancel();
            return Err("Abgebrochen.".into());
        }
        match h.events.recv_timeout(Duration::from_millis(100)) {
            Ok(JobEvent::Progress(p)) => sh.progress.store(p.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed),
            Ok(JobEvent::Finished(res)) => {
                sh.progress.store(1f32.to_bits(), Ordering::Relaxed);
                sh.writing.store(true, Ordering::Relaxed);
                return write_result(path, *res, loc, col);
            }
            Ok(JobEvent::Failed(e)) => return Err(trf!("Bild konnte nicht berechnet werden: {}", e)),
            Ok(JobEvent::Cancelled) => return Err("Abgebrochen.".into()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(tr("Die Rechen-Engine wurde beendet.").into()),
        }
    }
}

fn write_result(path: &std::path::Path, res: ImageResult, loc: &Location, col: &Coloring) -> Result<PathBuf, String> {
    let mut text = vec![
        ("Software", format!("Fractalzoom {}", env!("CARGO_PKG_VERSION"))),
        (crate::locfile::PNG_KEY_LOCATION, serde_json::to_string(&loc.to_dto()).unwrap_or_default()),
        (crate::locfile::PNG_KEY_COLORING, serde_json::to_string(col).unwrap_or_default()),
    ];
    if !res.backend.is_empty() {
        text.push(("Fractalzoom-Backend", res.backend.clone()));
    }
    text.push(("Title", format!("{} · Zoom {}", loc.formula.info().name, loc.zoom_text())));
    let pixels = if let Some(d) = &res.rgba16 {
        crate::pngio::Pixels::Rgba16(d)
    } else if let Some(d) = &res.rgba8 {
        crate::pngio::Pixels::Rgba8(d)
    } else {
        return Err(tr("Die Engine hat kein Bild geliefert.").into());
    };
    crate::pngio::write_png(path, res.width, res.height, pixels, &text)?;
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_scale_with_supersampling() {
        let a = estimate(Resolution::R1080, 1, false, 1280.0 * 720.0, 100.0);
        let b = estimate(Resolution::R1080, 2, false, 1280.0 * 720.0, 100.0);
        assert!((b.megapixels / a.megapixels - 4.0).abs() < 1e-9);
        assert!((a.millis.unwrap() - 225.0).abs() < 1e-6);
        assert!(estimate(Resolution::R720, 1, false, 0.0, 0.0).millis.is_none());
        let s16 = estimate(Resolution::R720, 1, true, 1.0, 1.0);
        let s8 = estimate(Resolution::R720, 1, false, 1.0, 1.0);
        assert!(s16.bytes > s8.bytes);
    }

    #[test]
    fn file_name_is_safe() {
        let n = default_file_name(&Location::default_for(fz_core::FormulaId::Sierpinski));
        assert!(n.ends_with(".png"));
        assert!(!n.contains(':'));
    }
}
