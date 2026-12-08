//! Zoomvideos: von einer Übersicht bis genau zur aktuellen Stelle (Roadmap M6, ADR 003).
//!
//! Ablauf eines [`VideoJob`]:
//! 1. **Planen** ([`plan`]): ein Schlüsselbild je Zoomfaktor 2, ausgerichtet am Ziel; Zeitverlauf mit sanftem
//!    Anfahren und Abbremsen in log-Zoom.
//! 2. **Farben festlegen** ([`colors`]): kleine Vorschau aller Schlüsselbilder (Rohdaten) → eine gemeinsame
//!    Färbung für das ganze Video (kein Flackern).
//! 3. **Schlüsselbilder rechnen** über die Engine ([`fz_engine::Engine::submit_image`], Rohdaten, doppelte
//!    Ausgabeauflösung, Priorität `Background`) und selbst färben. Es liegen nie mehr als drei im Speicher.
//! 4. **Videobilder zusammensetzen** ([`assemble`]): Schlüsselbild `j` skaliert, das schärfere `j + 1` weich
//!    eingeblendet in der Mitte, Filterung in linearem Licht (Mip-Stufen).
//! 5. **Kodieren** ([`encode`]): PNG-Folge, H.264 (MP4) über Windows Media Foundation oder ein vom Nutzer
//!    installiertes `ffmpeg.exe` über eine Pipe. Wir liefern keinen Encoder aus (K4).
//!
//! Der Video-Thread reicht seine Bildaufträge über einen [`fz_engine::JobSubmitter`] selbst bei der
//! Engine ein ([`VideoJob::start_with_engine`]); das Video läuft so unabhängig von der Oberfläche.
//! Ohne Engine (Tests, andere Bildquellen) gibt er sie als [`ImageRequest`] heraus
//! ([`VideoJob::pump`], [`VideoJob::next_request`]).
//!
//! Weitere Optionen: Richtung (hinein/heraus), Farbanimation, ruhiges Leuchten (Färbung je Videobild im
//! passenden Maßstab, auf der GPU) und Ring-Schlüsselbilder ([`ring`]) – siehe [`VideoSettings`].

use std::path::PathBuf;

use fz_color::Coloring;
use fz_core::Location;
use fz_i18n::tr;

pub mod assemble;
pub mod colors;
pub mod encode;
mod job;
pub mod plan;
pub mod ring;

pub use colors::ColorMode;
pub use encode::{OutputKind, Quality, find_ffmpeg};
pub use job::{ImageRequest, Timings, VideoJob, VideoOutput, VideoPhase, VideoProgress};
pub use plan::Plan;

/// Alle Einstellungen eines Videos.
#[derive(Clone, Debug)]
pub struct VideoSettings {
    /// Ziel (letztes Bild): Mitte, Zoom, Drehung, Iterationen, Formel. Alle Schlüsselbilder zeigen diese Mitte.
    pub end: Location,
    /// Startzoom (log2), z. B. [`overview_zoom`].
    pub start_zoom_log2: f64,
    /// Färbung (Verlauf, Phase, Innenfarbe …) – meist die der aktuellen Ansicht.
    pub coloring: Coloring,
    pub color_mode: ColorMode,
    /// Ausgabegröße (gerade Zahlen, 16:9 empfohlen).
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_s: f64,
    /// Sanft anfahren und abbremsen.
    pub smooth: bool,
    pub output: OutputKind,
    pub quality: Quality,
    /// Zieldatei (`.mp4`) bzw. Zielordner (PNG-Folge).
    pub path: PathBuf,
    /// Pfad zu `ffmpeg.exe` (nur für [`OutputKind::Ffmpeg`]).
    pub ffmpeg_exe: Option<PathBuf>,
    /// Zusätzliche Kommandozeilen-Optionen für ffmpeg (durch Leerzeichen getrennt, vor dem Ausgabenamen).
    pub ffmpeg_extra_args: String,
    /// Schlüsselbilder in `keyframe_scale`-facher Ausgabeauflösung (1 oder 2; Standard 2 = scharf).
    pub keyframe_scale: u32,
    /// Threads für Färben, Zusammensetzen und PNG (Standard: alle logischen Prozessoren).
    pub threads: usize,
    /// Wie viele Schlüsselbilder die Engine vorausrechnen darf (Standard 1).
    pub lookahead: usize,
    /// Richtung: `false` = hineinzoomen (Start → Ziel), `true` = herauszoomen (Ziel → Start).
    /// Rückwärts nutzt dieselben Schlüsselbilder und Farben, nur die Videobilder laufen in
    /// umgekehrter Reihenfolge.
    pub reverse: bool,
    /// Farbanimation („Farben laufen lassen“): Verschiebung des Verlaufs je Sekunde Video. Videobild
    /// `n` (in Abspielreihenfolge) hat die Phase `coloring.offset + speed · n / fps` (bildgenau, auch
    /// rückwärts). `None` = ruhige Farben.
    pub color_animation: Option<f64>,
    /// Ring-Schlüsselbilder (P5-4): Die Mitte jedes Schlüsselbilds (außer dem Ziel) wird zum großen
    /// Teil nicht gerechnet, sondern aus den nächsten, tieferen Schlüsselbildern gefüllt (≈ 17–19 %
    /// weniger Pixel). Standard an.
    pub ring_keyframes: bool,
    /// Zahl der Zwischenringe erzwingen (0–2; Tests und Messungen). `None` = automatisch (nur große
    /// Schlüsselbilder, siehe `docs/spec/engine.md` §18).
    pub ring_levels: Option<u32>,
    /// Leuchten, Kanten und Relief (Ausgleich < 1) ruhig: Hängt die Färbung vom Pixelmaßstab ab, wird
    /// jedes Videobild aus den Rohdaten im richtigen Maßstab gefärbt (sonst „pumpt“ die Breite an jedem
    /// Schlüsselbildwechsel um den Faktor 2, faerbung-v2.md §12 O2). Standard an.
    pub calm_effects: bool,
    /// Färbung je Videobild auf der GPU der Engine (sonst CPU). Standard an; ohne Engine-Gerät (Tests)
    /// oder bei Fehlern wird auf der CPU gefärbt.
    pub gpu_color: bool,
}

impl VideoSettings {
    /// Standardwerte: 1080p, 30 Bilder/s, 30 s, MP4 „sehr gut“, gleichmäßige Farben, Start in der Übersicht.
    pub fn new(end: Location, coloring: Coloring, path: PathBuf) -> VideoSettings {
        let n = fz_engine::default_cpu_threads();
        VideoSettings {
            start_zoom_log2: overview_zoom(&end),
            end,
            coloring,
            color_mode: ColorMode::Uniform,
            width: 1920,
            height: 1080,
            fps: 30,
            duration_s: 30.0,
            smooth: true,
            output: OutputKind::Mp4,
            quality: Quality::VeryGood,
            path,
            ffmpeg_exe: None,
            ffmpeg_extra_args: String::new(),
            keyframe_scale: 2,
            threads: n.max(1),
            lookahead: 1,
            reverse: false,
            color_animation: None,
            ring_keyframes: true,
            ring_levels: None,
            calm_effects: true,
            gpu_color: true,
        }
    }

    /// Zeitplan (prüft die Einstellungen).
    pub fn plan(&self) -> Result<Plan, String> {
        Plan::new(
            self.start_zoom_log2,
            self.end.zoom_log2,
            self.duration_s,
            self.fps,
            self.smooth,
        )
    }

    /// Größe der Schlüsselbilder.
    pub fn keyframe_size(&self) -> (u32, u32) {
        let s = self.keyframe_scale.clamp(1, 2);
        (self.width * s, self.height * s)
    }

    /// Prüft Größe, Bildrate und Ziel. Fehlermeldungen in der Sprache der Oberfläche.
    pub fn validate(&self) -> Result<Plan, String> {
        if self.width < 64 || self.height < 36 || self.width > 7680 || self.height > 4320 {
            return Err(tr("Die Videogröße muss zwischen 64 × 36 und 7680 × 4320 liegen.").into());
        }
        // H.264 (4:2:0) braucht gerade Kantenlängen; 240p ist 426 × 240, 480p 854 × 480.
        if !self.width.is_multiple_of(2) || !self.height.is_multiple_of(2) {
            return Err(tr("Breite und Höhe des Videos müssen gerade Zahlen sein.").into());
        }
        if let Some(v) = self.color_animation
            && !(v.is_finite() && v.abs() <= 10.0)
        {
            return Err(tr("Die Geschwindigkeit der Farbanimation ist ungültig.").into());
        }
        if self.output == OutputKind::Ffmpeg && self.ffmpeg_exe.is_none() {
            return Err(tr("ffmpeg.exe wurde nicht gefunden.").into());
        }
        if self.path.as_os_str().is_empty() {
            return Err(tr("Kein Ziel angegeben.").into());
        }
        self.plan()
    }
}

/// Diagnose: mit der Umgebungsvariable `FZ_VIDEO_TRACE` auf stderr, sonst `log::debug!`.
pub(crate) fn trace(msg: impl FnOnce() -> String) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let on = *ON.get_or_init(|| std::env::var_os("FZ_VIDEO_TRACE").is_some());
    if on {
        let t = T0
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64();
        eprintln!("[fz-video {t:8.3}] {}", msg());
    } else if log::log_enabled!(log::Level::Debug) {
        log::debug!("{}", msg());
    }
}

/// Zoom der Gesamtansicht (log2) für die Formel des Orts (Julia-Mengen: ganze Menge).
pub fn overview_zoom(loc: &Location) -> f64 {
    let info = loc.formula.info();
    if loc.julia.is_some() && info.julia_capable && !info.pixel_is_z0 {
        -0.3
    } else {
        Location::default_for(loc.formula).zoom_log2
    }
}

/// Färbung je Videobild auf der CPU: Färben (mit Nachbarschaft) + Mip-Stufen je Megapixel Schlüsselbild
/// (ms; gemessen 13–15 ms auf dem Ryzen 7 5700G mit 16 Threads, v2-p1-qa.md). Je Videobild werden
/// seit V2 nur ≈ 1,35 Schlüsselbilder gefärbt (vom äußeren nur der sichtbare Ausschnitt).
const ANIM_MS_PER_MPX: f64 = 14.0;
const ANIM_CPU_KEYFRAMES: f64 = 1.35;
/// Färbung je Videobild auf der GPU: Färben, Auslesen und Mip-Stufen je Megapixel Schlüsselbild
/// (ms, gemessen RTX 3060, v2-video-qa.md §2), ≈ 1,6 Schlüsselbilder je Videobild.
const ANIM_GPU_MS_PER_MPX: f64 = 4.0;
const ANIM_GPU_KEYFRAMES: f64 = 1.6;
/// Rechenzeit der Ring-Schlüsselbilder gegenüber ganzen (gemessen 0,76–0,85 bei 1080p, v2-video-qa.md §1).
const RING_TIME_FACTOR: f64 = 0.85;

/// Schätzung für den Dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub keyframes: usize,
    pub keyframe_size: (u32, u32),
    pub frames: u32,
    /// Geschätzte Gesamtdauer in Sekunden (`None`: keine Rechenzeit der Ansicht bekannt).
    pub seconds: Option<f64>,
    /// Geschätzte Dateigröße in Byte (MP4) bzw. Ordnergröße (PNG).
    pub bytes: f64,
    /// Höchster Arbeitsspeicherbedarf des Videos (ohne Engine-Puffer) in Byte.
    pub ram_bytes: f64,
    /// Zoomgeschwindigkeit in der Mitte (Verdopplungen pro Sekunde).
    pub octaves_per_second: f64,
}

/// Grobe Schätzung. `view_ms_per_mpx`: Rechenzeit der aktuellen Ansicht je Megapixel (am Ziel, also in der
/// teuersten Tiefe); flachere Schlüsselbilder sind billiger (pauschal 60 %).
pub fn estimate(s: &VideoSettings, view_ms_per_mpx: Option<f64>) -> Result<Estimate, String> {
    let plan = s.validate()?;
    let (kw, kh) = s.keyframe_size();
    let k = plan.keyframe_count();
    let kf_mpx = kw as f64 * kh as f64 / 1e6;
    let out_mpx = s.width as f64 * s.height as f64 / 1e6;
    // Zusammensetzen (≈ 7–8 ms/Mpx mit 4 Threads) + Kodieren parallel (gemessen, ADR 003): ms je Megapixel und Bild
    let per_frame_ms = out_mpx
        * match s.output {
            OutputKind::Mp4 => 10.0,
            OutputKind::PngSequence => 12.0,
            OutputKind::Ffmpeg => 20.0,
        };
    // Färbung je Videobild (Farbanimation, Leuchten im Maßstab): Schlüsselbilder je Videobild neu
    // färben und verkleinern (gemessen, siehe docs/spec/engine.md, Abschnitte 10 und 18)
    let animated = s.color_animation.is_some_and(|v| v != 0.0);
    let per_frame = animated || (s.calm_effects && colors::scale_dependent(&s.coloring));
    let per_frame_ms = per_frame_ms
        + match (per_frame, s.gpu_color) {
            (false, _) => 0.0,
            (true, true) => ANIM_GPU_KEYFRAMES * kf_mpx * ANIM_GPU_MS_PER_MPX,
            (true, false) => ANIM_CPU_KEYFRAMES * kf_mpx * ANIM_MS_PER_MPX,
        };
    // Ring-Schlüsselbilder (P5-4, nur große Schlüsselbilder)
    let ring = s.ring_keyframes && kw as u64 * kh as u64 > job::RING_MIN_PX;
    let ring_factor = if ring { RING_TIME_FACTOR } else { 1.0 };
    let frames_s = plan.frames as f64 * per_frame_ms / 1000.0;
    let seconds = view_ms_per_mpx
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| {
            let kf_s = k as f64 * kf_mpx * v * 0.6 * ring_factor / 1000.0;
            // Schlüsselbilder und Videobilder laufen gleichzeitig; Färben + Mip-Stufen ≈ 12 ms je Megapixel
            kf_s.max(frames_s) + k as f64 * kf_mpx * 0.012 + 1.0
        });
    let bytes = match s.output {
        OutputKind::Mp4 | OutputKind::Ffmpeg => {
            encode::bitrate(s.width, s.height, s.fps, s.quality) as f64 / 8.0 * plan.duration_s()
        }
        OutputKind::PngSequence => plan.frames as f64 * s.width as f64 * s.height as f64 * 1.2,
    };
    // Drei Schlüsselbilder mit Mip-Stufen (4 Byte/Pixel · 4/3) + Rohdaten eines Schlüsselbilds (16 Byte/Pixel)
    // + einige Videobilder im Puffer
    let ram_bytes = kf_mpx * 1e6 * (3.0 * 4.0 * 4.0 / 3.0 + 16.0 + 4.0) + out_mpx * 1e6 * 4.0 * 8.0;
    // Färbung je Videobild: Schlüsselbilder bleiben als Rohdaten (16 Byte/Pixel) im Speicher; Ringe:
    // Rohbilder als Quellen der Zwischenringe (1–2 Schlüsselbilder mehr)
    let raws = if per_frame { 3.0 } else { 0.0 } + if ring { 2.0 } else { 0.0 };
    let ram_bytes = ram_bytes + raws * kf_mpx * 1e6 * 16.0;
    Ok(Estimate {
        keyframes: k,
        keyframe_size: (kw, kh),
        frames: plan.frames,
        seconds,
        bytes,
        ram_bytes,
        octaves_per_second: plan.octaves_per_second(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    fn target() -> Location {
        Location::from_decimal(
            FormulaId::Mandelbrot,
            "-0.743643887037158704752191506114774",
            "0.131825904205311970493132056385139",
            26.575,
        )
        .unwrap()
    }

    #[test]
    fn defaults_and_estimate() {
        let s = VideoSettings::new(target(), Coloring::default(), PathBuf::from("x.mp4"));
        assert_eq!(s.start_zoom_log2, 0.4);
        assert_eq!(s.keyframe_size(), (3840, 2160));
        let e = estimate(&s, Some(100.0)).unwrap();
        assert_eq!(e.keyframes, 28);
        assert_eq!(e.frames, 900);
        assert!(e.seconds.unwrap() > 10.0);
        assert!(e.bytes > 10e6 && e.bytes < 200e6, "{}", e.bytes);
        assert!(estimate(&s, None).unwrap().seconds.is_none());
        let mut bad = s.clone();
        bad.width = 1001;
        assert!(estimate(&bad, None).is_err());
        let mut near = s.clone();
        near.start_zoom_log2 = 26.0;
        assert!(near.validate().is_err());
    }

    #[test]
    fn julia_overview() {
        let mut l = Location::default_for(FormulaId::Mandelbrot);
        l.julia = Some((-0.8, 0.156));
        assert_eq!(overview_zoom(&l), -0.3);
    }
}
