//! Rechen-Orchestrierung: Die Oberfläche spricht **nur** über diese Schnittstelle mit dem Rechenkern.
//!
//! - Interaktive Ansicht: [`Engine::set_view`] (bricht laufende Arbeit ab und rechnet progressiv neu),
//!   [`Engine::set_coloring`] (nur Umfärben), [`Engine::display`] (Textur zum Anzeigen),
//!   [`Engine::status`] (Fortschritt, Zeiten, Rechenweg).
//! - Aufträge im Hintergrund (Export, Vorschaubilder, Entdecken, Video): [`Engine::submit_image`].
//!
//! - Entdecken: [`Engine::find_minibrot`] (Ziel „nächstes Minibrot“ mit Ziel-Tiefen, abbrechbar),
//!   [`Engine::find_structures`] („Was ist hier?“), [`Engine::find_target`] („Form verdoppeln“,
//!   „Spirale“), [`Engine::view_finding`] (Live-Hinweis aus der Referenzwahl der Ansicht).
//!
//! **Vertrag:** Die öffentlichen Typen und Methoden dieser Datei sind stabil. Die Implementierung
//! (`worker.rs` mit `fz-core`/`fz-gpu`) darf sich ändern, die Schnittstelle nur in Absprache (siehe
//! `docs/architektur.md`); zusätzliche Methoden sind erlaubt.
//!
//! # Aufbau
//!
//! - `worker`: Rechenthread, Befehle, Auftragsschleife, GPU/CPU-Wahl, Geräteverlust.
//! - `view`: interaktive Ansicht (Referenz, Leiter, progressiv, Abbruch, Umfärben).
//! - `jobs`: Bildaufträge (Vorrang, Kacheln, Statistik-Vorlauf, RGBA8/16, Rohdaten).
//! - `refs`: Referenzen (Wiederverwendung, Hintergrund, +40 Bit, BLA-Tabellen).
//! - `render`: eine Rechnung in Schritten (GPU-Submit bzw. CPU-Zeilenband).
//! - `compile`: GPU-Kernel im Hintergrund übersetzen.
//! - `display`: Anzeigetexturen (zwei im Wechsel), Färbung auf der CPU.
//! - `navigate` (früher `minibrot`): Entdecken-Jobs „Zum nächsten Minibrot“, „Struktur suchen“,
//!   „Ziel berechnen“, Live-Hinweise.
//! - [`bench`]: `fractalzoom --bench`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossbeam_channel::Receiver;
pub use fz_color::Coloring;
pub use fz_core::{IterStats, Location, RawAux, RawImage, RawPixel};
pub use fz_gpu::GpuContext;

pub mod bench;
mod compile;
mod display;
mod jobs;
mod navigate;
mod refs;
mod render;
mod stream;
mod view;
mod worker;

/// Wo gerechnet werden soll.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ComputePreference {
    /// GPU, wenn vorhanden und geeignet; sonst CPU.
    #[default]
    Auto,
    /// Immer CPU (Rückfall, Vergleich).
    CpuOnly,
}

/// Innenerkennung (P5, `docs/entwurf/v2-funktionen.md` §1.6): Pixel, deren Bahn gegen einen
/// anziehenden Zyklus läuft (`|∂z/∂z₁| < 2^-10`), enden früh als innen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum InteriorDetection {
    /// Ein, wenn die Referenz nicht entkommen ist, die vorige Ansicht Innenpixel hatte (≥ 0,5 %)
    /// oder `max_iter ≥ 50.000`; im Julia-Modus nur, wenn der kritische Orbit gegen einen Zyklus läuft.
    #[default]
    Auto,
    /// Immer (Deep-Weg der Formeln K1/K2).
    On,
    /// Nie (Innenpixel laufen bis `max_iter`, wie V1).
    Off,
}

impl InteriorDetection {
    pub fn name_de(self) -> &'static str {
        match self {
            InteriorDetection::Auto => "Automatisch",
            InteriorDetection::On => "Ein",
            InteriorDetection::Off => "Aus",
        }
    }
}

/// Einstellungen der Engine.
#[derive(Clone, Debug)]
pub struct EngineSettings {
    /// Zahl der CPU-Threads für Pixel und Tabellen. Ein laufender Referenzorbit nutzt zusätzlich bis
    /// zu „physische Kerne − 1“ Threads (P5-2); solange er läuft, beschäftigt die Engine im
    /// CPU-Pool höchstens `logische − Orbit-Threads` (keine Überbuchung).
    /// Standard: alle logischen Prozessoren ([`default_cpu_threads`]); keine feste Obergrenze.
    pub cpu_threads: usize,
    pub compute: ComputePreference,
    /// Zielzeit pro GPU-Submit beim Bedienen in Millisekunden (ADR 002: 16; iGPU 8).
    pub interactive_submit_ms: f32,
    /// „Tiefzoom: Schnell“: BLA-Stufe der Leiter `f32r+bla` statt der genauen `dfexp+bla`
    /// (`fz_gpu::BLA_TIER`). Etwa 2,5× so schnell, aber ~1 % sichtbar falsche Pixel möglich (ADR 004).
    /// Gilt für Ansicht, Vorschaubilder, Bilder und Videos. `FZ_NUMTYPE` hat Vorrang.
    pub fast_deep_zoom: bool,
    /// Innenerkennung (P5): Automatisch (Standard), Ein, Aus.
    pub interior_detection: InteriorDetection,
}

/// Standardzahl der CPU-Threads: alle logischen Prozessoren dieses Rechners (8, 16, 32 …). Die
/// Rechen-Threads laufen mit etwas niedrigerer Priorität ([`lower_thread_priority`]), damit die
/// Oberfläche flüssig bleibt, auch wenn alle Kerne rechnen.
pub fn default_cpu_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .max(1)
}

/// Setzt die Priorität des aufrufenden Threads eine Stufe unter normal (Windows:
/// `THREAD_PRIORITY_BELOW_NORMAL`). Für Rechen-Threads (CPU-Pool der Engine, Video): Die Oberfläche
/// (normale Priorität) kommt dann sofort dran, die Rechnung nutzt trotzdem jeden freien Kern.
/// `FZ_THREAD_PRIO=normal` schaltet das ab (Messungen).
pub fn lower_thread_priority() {
    if std::env::var("FZ_THREAD_PRIO").as_deref() == Ok("normal") {
        return;
    }
    #[cfg(windows)]
    // SAFETY: GetCurrentThread liefert ein Pseudo-Handle des aufrufenden Threads (immer gültig,
    // muss nicht geschlossen werden); SetThreadPriority ändert nur dessen Priorität.
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

impl Default for EngineSettings {
    fn default() -> Self {
        EngineSettings {
            cpu_threads: default_cpu_threads(),
            compute: ComputePreference::Auto,
            interactive_submit_ms: 16.0,
            fast_deep_zoom: false,
            interior_detection: InteriorDetection::Auto,
        }
    }
}

/// Die interaktive Ansicht: Ort + Bildgröße in Pixeln.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewRequest {
    pub location: Location,
    pub width: u32,
    pub height: u32,
}

/// Rechenphase der interaktiven Ansicht.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    /// Hochgenauer Referenzorbit (Deep-Zoom-Weg)
    Reference,
    /// BLA-Tabelle
    Table,
    /// Grobe Vorschau
    Preview,
    /// Pixel
    Pixels,
    /// Fertig
    Done,
}

impl Phase {
    /// Name der Phase (deutscher Schlüssel; anzeigen mit `fz_i18n::tr`).
    pub fn name_de(self) -> &'static str {
        use fz_i18n::n_;
        match self {
            Phase::Idle => n_("Bereit"),
            Phase::Reference => n_("Referenzpunkt"),
            Phase::Table => n_("Sprungtabelle"),
            Phase::Preview => n_("Vorschau"),
            Phase::Pixels => n_("Rechne"),
            Phase::Done => n_("Fertig"),
        }
    }
}

/// Zustand der interaktiven Ansicht (für Statuszeile und Fortschrittsanzeige).
#[derive(Clone, Debug, Default)]
pub struct EngineStatus {
    /// Zählt mit jedem [`Engine::set_view`] hoch; gehört der Status zur aktuellen Ansicht?
    pub view_generation: u64,
    pub phase: Phase,
    /// Fortschritt der aktuellen Ansicht in `[0, 1]`.
    pub progress: f32,
    /// Kurztext in der Sprache der Oberfläche, z. B. „Referenzpunkt 45 %“ (wie Zahlentyp und
    /// Fehlermeldung beim Setzen übersetzt).
    pub message: String,
    /// Rechenweg, z. B. „GPU: NVIDIA GeForce RTX 3060 (Vulkan)“ oder „CPU (8 Threads)“.
    pub backend: String,
    /// Zahlentyp, z. B. „f32“, „f32 + Sprünge“, „Double-Float“, „f64“, „floatexp“.
    pub number_type: String,
    /// Dauer der letzten fertigen Ansicht in Millisekunden.
    pub last_render_ms: f32,
    /// Iterationsstatistik der letzten fertigen Ansicht.
    pub iter_stats: Option<IterStats>,
    /// Fehlermeldung (z. B. GPU verloren, Rückfall auf CPU).
    pub error: Option<String>,
    /// Die Ansicht ist feiner, als der Rechenweg genau rechnen kann (Standard-Weg mit f64, auch
    /// Julia-Modus): Das Bild zeigt nur noch Rechenrauschen. Die Oberfläche zeigt dann einen Hinweis.
    /// Gilt ab Beginn der Ansicht (aus Ort und Größe bestimmt, siehe [`precision_limited`]).
    pub precision_limit: bool,
    /// Innenerkennung der Ansicht (P5): `None` aus, sonst Anteil der früh als innen erkannten Pixel
    /// (0 während der Rechnung).
    pub interior: Option<f32>,
    /// Threads des laufenden bzw. letzten Referenzorbits (0: keiner).
    pub reference_threads: usize,
}

/// Ist dieser Ort in dieser Bildhöhe feiner, als sein Rechenweg genau rechnen kann? Allgemein über
/// das Wissen der Engine zum Rechenweg: Der Deep-Weg (Perturbation) hat praktisch keine Grenze, der
/// Standard-Weg (direkte Iteration in f64, alle übrigen Formeln und der Julia-Modus) endet, wenn der
/// Pixelabstand unter etwa `max(|Mitte|, 1) · 2⁻⁴⁸` fällt (bei 720p um Zoom 10¹²).
pub fn precision_limited(location: &Location, height: u32) -> bool {
    render::precision_exhausted(location, height.max(1))
}

/// Geschätzte Rechenzeit (Sekunden, einthreadig, grob) der Referenz dieses Orts, falls er über den
/// Deep-Weg läuft (sonst 0). Für den Hinweis an der weichen Zoomgrenze
/// (`fz_core::location::SOFT_ZOOM_WARN_LOG2`, ADR 005): Ab etwa 10⁵⁰⁰⁰ dauert eine Referenz Minuten.
pub fn reference_estimate_seconds(location: &Location, height: u32) -> f64 {
    let h = height.max(1);
    let w = (h as u64 * 16).div_ceil(9) as u32;
    match refs::deep_view(location, w, h) {
        Some(d) => refs::estimate_seconds(&d.work, h),
        None => 0.0,
    }
}

/// Anzeigebild der interaktiven Ansicht (gehört der Engine).
///
/// Format `Rgba8Unorm` mit **sRGB-kodierten** Werten (so erwartet es egui). Die Oberfläche registriert
/// `texture.create_view(..)` bei egui-wgpu und muss neu registrieren, wenn sich `generation` ändert.
#[derive(Clone, Debug)]
pub struct DisplayImage {
    pub texture: wgpu::Texture,
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    /// Zu welcher Ansicht (`view_generation`) der Inhalt gehört.
    pub view_generation: u64,
}

/// Ausgabeformat eines Bildauftrags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImageFormat {
    #[default]
    Rgba8,
    Rgba16,
}

/// Priorität eines Bildauftrags. Die interaktive Ansicht geht immer vor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum JobPriority {
    /// Export, Video: groß, darf dauern
    #[default]
    Background,
    /// Vorschaubilder (Galerie, Entdecken): klein, schnell
    Thumbnail,
}

/// Bildauftrag (Export, Vorschaubild, Entdecken, Videobild).
#[derive(Clone, Debug)]
pub struct ImageJob {
    pub location: Location,
    pub coloring: Coloring,
    /// Größe des **Ergebnisbildes**.
    pub width: u32,
    pub height: u32,
    /// Supersampling-Faktor je Achse (1–4): Es wird mit `width·s × height·s` gerechnet und in
    /// linearem Licht verkleinert.
    pub supersample: u32,
    pub format: ImageFormat,
    pub priority: JobPriority,
    /// Rohdaten zusätzlich zurückgeben (in Ergebnisgröße, ohne Supersampling; für Entdecken).
    pub want_raw: bool,
}

/// Zusatzoptionen für [`Engine::submit_image_ext`] (additiv zu [`ImageJob`]).
#[derive(Clone, Debug, Default)]
pub struct ImageJobOptions {
    /// Nur Rohdaten in Ergebnisgröße liefern (`ImageResult::raw`), ohne Färbung; `supersample`
    /// und `format` werden dann ignoriert, `rgba8`/`rgba16` bleiben leer.
    pub raw_only: bool,
    /// Färbe-Statistik (`n_min`, Histogramm) vorgeben statt sie aus dem Bild zu berechnen: alle
    /// Bilder mit derselben Statistik werden gleich gefärbt (Video). Gilt für alle Kacheln; der
    /// Statistik-Vorlauf entfällt.
    pub color_stats: Option<fz_color::ImageColorStats>,
    /// Nur diese Rechtecke `[x, y, w, h]` (Ergebnispixel) rechnen; alle übrigen Pixel bleiben
    /// `PENDING`. Gilt nur zusammen mit `raw_only` (sonst wird es ignoriert). `None` = ganzes Bild.
    /// Für Ring-Schlüsselbilder im Video (P5-4): Die Mitte deckt ohnehin das nächste, tiefere
    /// Schlüsselbild ab. Rechtecke werden auf das Bild beschnitten, Überlappungen doppelt gerechnet.
    pub compute_rects: Option<Vec<[u32; 4]>>,
}

/// Ergebnis eines Bildauftrags.
#[derive(Clone, Debug, Default)]
pub struct ImageResult {
    pub width: u32,
    pub height: u32,
    /// RGBA8 sRGB, falls `ImageFormat::Rgba8`
    pub rgba8: Option<Vec<u8>>,
    /// RGBA16 sRGB, falls `ImageFormat::Rgba16`
    pub rgba16: Option<Vec<u16>>,
    pub raw: Option<RawImage>,
    /// Zusatzkanal (Stripe, P5 §5) parallel zu `raw.pixels`, falls die Färbung ihn braucht und der
    /// Rechenweg ihn liefert (V2-QA: Stripe-Färbung im Video).
    pub aux: Option<Vec<fz_core::RawAux>>,
    pub render_ms: f32,
    /// Rechenweg und Zahlentyp (für Metadaten).
    pub backend: String,
}

/// Ereignisse eines Bildauftrags.
#[derive(Clone, Debug)]
pub enum JobEvent {
    Progress(f32),
    Finished(Box<ImageResult>),
    Failed(String),
    Cancelled,
}

/// Griff auf einen laufenden Bildauftrag.
#[derive(Debug)]
pub struct JobHandle {
    pub id: u64,
    pub events: Receiver<JobEvent>,
    cancel: Arc<AtomicBool>,
}

impl JobHandle {
    /// Bricht den Auftrag ab (Ereignis `Cancelled` folgt).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Griff zum Einreichen von Bildaufträgen aus anderen Threads (Video, Bild speichern).
///
/// Wer ihn hält, braucht die Oberfläche nicht: Aufträge laufen unabhängig von UI-Frames weiter, auch
/// bei minimiertem Fenster oder offenem Dateidialog. Billig zu klonen. Nach dem Beenden der Engine
/// melden neue Aufträge sofort „getrennt“ (der Ereignis-Kanal ist geschlossen).
#[derive(Clone)]
pub struct JobSubmitter {
    inner: worker::Submitter,
    /// Gerät der Engine (Video: Färbung je Videobild auf der GPU, eigene Pipelines).
    ctx: Arc<GpuContext>,
}

impl JobSubmitter {
    /// Gerät der Engine. Das Video färbt damit seine Schlüsselbilder je Videobild auf der GPU
    /// (`fz_gpu::VideoColorizer`, eigene Pipelines; die Engine bleibt unberührt).
    pub fn gpu_context(&self) -> &GpuContext {
        &self.ctx
    }

    /// Wie [`Engine::submit_image`].
    pub fn submit_image(&self, job: ImageJob) -> JobHandle {
        self.inner.submit(job, ImageJobOptions::default())
    }

    /// Wie [`Engine::submit_image_ext`].
    pub fn submit_image_ext(&self, job: ImageJob, options: ImageJobOptions) -> JobHandle {
        self.inner.submit(job, options)
    }
}

impl std::fmt::Debug for JobSubmitter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JobSubmitter")
    }
}

/// Ziel von [`Engine::find_minibrot`].
#[derive(Clone, Debug)]
pub struct MinibrotTarget {
    /// Ort: Kern des Minibrots als Mitte, Zoom so, dass es etwa 40 % der Bildhöhe füllt.
    /// `max_iter` ist mindestens 20 × Periode (Vorschlag; die Oberfläche darf anpassen).
    pub location: Location,
    pub period: u32,
    /// log2 der Größenschätzung (halbe Breite des Minibrots in der komplexen Ebene).
    pub size_log2: f64,
    /// Kern (hochgenau). Seit V2 (P7).
    pub nucleus: fz_core::RefPoint,
    /// Komplexe Größe (Betrag und Drehung). Seit V2 (P7).
    pub size: fz_core::navigate::ComplexSize,
    /// Atom-Domänen-Größe (log2), falls bestimmbar. Seit V2 (P7).
    pub atom_log2: Option<f64>,
    /// Ziel-Tiefen relativ zur Ansicht beim Start (Julia-Form, Formstufen 1–3, Minibrot), jeweils mit
    /// fertigem Ort (`docs/entwurf/entdecken-v2.md` §3.2). Seit V2 (P7).
    pub targets: Vec<NavTarget>,
}

/// Ein Ziel zu einem Minibrot (Halbierungsregel).
#[derive(Clone, Debug)]
pub struct NavTarget {
    pub kind: fz_core::navigate::TargetKind,
    /// Drehsymmetrie der Form am Ziel (2 = doppelt, 4 = vierfach …; Minibrot 1).
    pub symmetry: u32,
    pub location: Location,
}

/// Ziel eines Spiralzentrums (Misiurewicz-Punkt).
#[derive(Clone, Debug)]
pub struct SpiralTarget {
    /// Mitte auf dem Punkt, etwas tiefer als die Ansicht.
    pub location: Location,
    pub point: fz_core::RefPoint,
    pub preperiod: u32,
    pub period: u32,
    pub spiral: fz_core::misiurewicz::Spiral,
}

/// Was [`Engine::find_target`] berechnen soll.
#[derive(Clone, Debug)]
pub enum TargetRequest {
    /// Minibrot nahe einem Bildpunkt (`x`, `y` in Pixeln der Ansicht, links oben = 0): Ball-Periode mit
    /// Radius `radius_frac` × Bildhöhe, Newton, Ziel-Tiefen („Form verdoppeln“).
    MinibrotAt { x: f64, y: f64, radius_frac: f64 },
    /// Spiralzentrum nahe einem Bildpunkt.
    SpiralAt { x: f64, y: f64 },
    /// Ziele zu einem bekannten Kern (z. B. aus [`Engine::view_finding`]).
    Nucleus { point: fz_core::RefPoint, period: u32 },
    /// Mehrere Minibrots auf einmal (Entdecken Welle 2: „Symmetrie aufbauen“, Vielfalt-Galerie,
    /// Autopilot): je Bildpunkt (`x`, `y` in Pixeln der Ansicht) Ball-Periode mit Radius
    /// `radius_frac` × Bildhöhe, Newton, Ziele. Ein Hochpräzisionsorbit an der Bildmitte dient als
    /// Bezug für alle Punkte (Perturbation). Jeder verschiedene Kern kommt als [`NavEvent::Minibrot`]
    /// (höchstens `max_results`), am Ende [`NavEvent::Done`].
    MinibrotsAt { points: Vec<(f64, f64)>, radius_frac: f64, max_results: u32 },
}

/// Wie [`Engine::find_target`], aber ohne die Engine: für Hintergrund-Threads (Vielfalt-Galerie), die
/// nur einen [`JobSubmitter`] halten. Der Job läuft wie dort in einem eigenen Thread (nur CPU).
pub fn find_target_detached(location: Location, width: u32, height: u32, request: TargetRequest) -> NavHandle {
    navigate::spawn_target(location, width, height, request)
}

/// Ereignisse von [`Engine::find_structures`] und [`Engine::find_target`].
#[derive(Clone, Debug)]
pub enum NavEvent {
    /// Fortschritt in `[0, 1)` (grob).
    Progress(f32),
    /// Was gerade gerechnet wird (lesbarer deutscher Text).
    Phase(String),
    /// Ein Fund des Strukturfinders (kommen nach und nach).
    Feature(Box<fz_core::structure::Feature>),
    /// Ergebnis von [`TargetRequest::MinibrotAt`] / [`TargetRequest::Nucleus`].
    Minibrot(Box<MinibrotTarget>),
    /// Ergebnis von [`TargetRequest::SpiralAt`].
    Spiral(Box<SpiralTarget>),
    /// Strukturfinder fertig.
    Done,
    /// Nichts gefunden oder nicht möglich (lesbarer deutscher Text).
    Failed(String),
    Cancelled,
}

/// Griff auf einen laufenden Entdecken-Job. Wird beim Verwerfen abgebrochen.
#[derive(Debug)]
pub struct NavHandle {
    pub events: Receiver<NavEvent>,
    cancel: Arc<AtomicBool>,
}

impl NavHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for NavHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Fund der automatischen Referenzwahl einer Ansicht (Live-Hinweis „Minibrot in der Nähe“).
#[derive(Clone, Debug, PartialEq)]
pub struct ViewFinding {
    pub view_generation: u64,
    /// Ball-Periode bzw. Periode des Kerns.
    pub period: u32,
    /// Kern, falls Newton ihn gefunden hat (sonst nur die Periode).
    pub nucleus: Option<fz_core::RefPoint>,
    /// log2 der Größe des Minibrots (mit Kern).
    pub size_log2: Option<f64>,
}

/// Ereignisse von [`Engine::find_minibrot`].
#[derive(Clone, Debug)]
pub enum MinibrotEvent {
    /// Fortschritt in `[0, 1)`, fällt nie. Seit P5-1 der Zeitanteil `t / (t + Restzeit)` (Restzeit aus
    /// gemessenen Raten), also Restzeit = `t·(1 − x)/x`; unter 3 %, solange sie unbekannt ist.
    Progress(f32),
    /// Was gerade gerechnet wird (lesbarer deutscher Text, z. B. „Kern der Periode 20.353 berechnen“).
    Phase(String),
    Found(Box<MinibrotTarget>),
    /// Nichts gefunden oder nicht möglich (lesbarer deutscher Text).
    Failed(String),
    Cancelled,
}

/// Griff auf eine laufende Minibrot-Suche. Wird beim Verwerfen abgebrochen.
#[derive(Debug)]
pub struct MinibrotHandle {
    pub events: Receiver<MinibrotEvent>,
    cancel: Arc<AtomicBool>,
}

impl MinibrotHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for MinibrotHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Zeiten der zuletzt fertigen Ansicht (Statuszeile, Leistungstest).
#[derive(Clone, Debug, Default)]
pub struct ViewTimings {
    pub view_generation: u64,
    /// Referenzorbit inkl. Periodensuche/Newton (Wartezeit der Ansicht); 0 bei Wiederverwendung.
    pub reference_ms: f32,
    pub reference_reused: bool,
    /// BLA-Tabelle und GPU-Upload der Referenz.
    pub table_ms: f32,
    /// Zeit von `set_view` bis die grobe Vorschau (1/16) fertig ist.
    pub preview_ms: f32,
    /// Pixelrechnung (ab Start der Rechnung bis fertig, ohne Referenz).
    pub pixels_ms: f32,
    /// Gesamtzeit von `set_view` bis fertig.
    pub total_ms: f32,
    pub on_gpu: bool,
    pub number_type: String,
    pub backend: String,
    /// Summe der GPU-Zeit aller Submits (Zeitstempel; ms).
    pub gpu_ms: f32,
    /// Längster GPU-Submit (ms) und Zahl der Submits.
    pub max_submit_ms: f32,
    pub submits: u32,
    pub width: u32,
    pub height: u32,
    /// Referenz des Deep-Wegs (z. B. „Minibrot-Kern p20353, 20353 Werte, 426 Bit, 31 ms“); leer sonst.
    pub reference: String,
    /// Innenerkennung (P5): `None` aus, sonst Anteil der früh als innen erkannten Pixel.
    pub interior: Option<f32>,
    /// P5 Strom: Zeit von `set_view` bis zu den ersten fertigen Pixeln (ms), falls gestreamt wurde.
    pub first_pixels_ms: Option<f32>,
}

/// Die Engine. Methoden sind nicht blockierend (außer [`Engine::shutdown`]) und dürfen aus dem
/// UI-Thread in jedem Frame aufgerufen werden.
pub struct Engine {
    inner: worker::EngineImpl,
}

// Die Oberfläche hält die Engine in ihrem Zustand (eframe: `Send`); andere Threads (Video) dürfen sie
// über ein `Arc` mitbenutzen (`Sync`: alle Methoden nehmen `&self`).
const _: () = {
    const fn send<T: Send>() {}
    const fn sync<T: Sync>() {}
    send::<Engine>();
    sync::<Engine>();
};

impl Engine {
    /// Startet die Engine. `gpu` ist das Gerät von eframe (Anzeige immer über die GPU-Textur).
    pub fn new(gpu: GpuContext, settings: EngineSettings) -> Engine {
        Engine {
            inner: worker::EngineImpl::new(gpu, settings),
        }
    }

    /// Sucht das nächste Minibrot nahe der Bildmitte (nur Mandelbrot/Multibrot, ohne Julia-Modus).
    /// Läuft im Hintergrund ohne Zeitgrenze (auch sehr große Perioden), abbrechbar über den Griff;
    /// Fortschritt, Phase und Ergebnis über [`MinibrotHandle::events`]. Kernsuche per Perturbation mit
    /// wenigen Hochpräzisionsschritten (P5-1, `navigate.rs`).
    pub fn find_minibrot(&self, location: Location, width: u32, height: u32) -> MinibrotHandle {
        self.inner.find_minibrot(location, width, height)
    }

    /// „Was ist hier?“: sucht Minibrots und Spiralzentren in der Ansicht (Mandelbrot/Multibrot).
    /// Funde kommen nach und nach als [`NavEvent::Feature`], am Ende [`NavEvent::Done`].
    pub fn find_structures(&self, location: Location, width: u32, height: u32) -> NavHandle {
        navigate::spawn_structures(location, width, height)
    }

    /// „Ziel berechnen“: Minibrot nahe einem Klickpunkt, Spiralzentrum, Ziele zu einem Kern.
    /// Ergebnis als [`NavEvent::Minibrot`] bzw. [`NavEvent::Spiral`].
    pub fn find_target(&self, location: Location, width: u32, height: u32, request: TargetRequest) -> NavHandle {
        navigate::spawn_target(location, width, height, request)
    }

    /// Fund der automatischen Referenzwahl der aktuellen Ansicht (Kern oder Ball-Periode), sobald
    /// ihre Referenz steht; `None` ohne Fund oder auf dem Standard-Weg. Kostet nichts.
    pub fn view_finding(&self) -> Option<ViewFinding> {
        self.inner.view_finding()
    }

    /// Zeiten der zuletzt fertigen Ansicht.
    pub fn last_view_timings(&self) -> Option<ViewTimings> {
        self.inner.last_view_timings()
    }

    /// Gerät der Engine.
    pub fn context(&self) -> &GpuContext {
        self.inner.context()
    }

    /// Nur Tests/Messungen: wartet, bis die GPU-Kernel für diesen Ort übersetzt sind.
    #[doc(hidden)]
    pub fn warm_up(&self, location: &Location, timeout: Duration) -> bool {
        self.inner.warm_up(location, timeout)
    }

    /// Nur Tests/Messungen: Referenzen und Iterationsschätzung vergessen (kalter Start).
    #[doc(hidden)]
    pub fn clear_caches(&self) {
        self.inner.clear_caches()
    }

    /// Nur Tests: Kachelgröße für Bildaufträge (Rechenpixel je Kante, Standard 1024).
    #[doc(hidden)]
    pub fn set_export_tile_size(&self, px: u32) {
        self.inner.set_export_tile_size(px)
    }

    /// Neue interaktive Ansicht. Bricht die laufende Rechnung der alten Ansicht ab.
    /// Gibt die neue `view_generation` zurück.
    pub fn set_view(&self, req: ViewRequest) -> u64 {
        self.inner.set_view(req)
    }

    /// Neue Färbung: färbt die vorhandenen Rohdaten neu, ohne neu zu rechnen.
    pub fn set_coloring(&self, coloring: Coloring) {
        self.inner.set_coloring(coloring)
    }

    /// Einstellungen ändern (Threads, CPU/GPU).
    pub fn set_settings(&self, settings: EngineSettings) {
        self.inner.set_settings(settings)
    }

    /// Aktueller Zustand.
    pub fn status(&self) -> EngineStatus {
        self.inner.status()
    }

    /// Anzeigebild (oder `None`, solange noch nichts gerechnet wurde).
    pub fn display(&self) -> Option<DisplayImage> {
        self.inner.display()
    }

    /// Rohwert unter einem Pixel der interaktiven Ansicht (für die Statuszeile).
    pub fn pick(&self, x: u32, y: u32) -> Option<RawPixel> {
        self.inner.pick(x, y)
    }

    /// Rohdaten der letzten fertigen interaktiven Ansicht (CPU-Kopie; für Entdecken/Analyse).
    pub fn last_raw(&self) -> Option<Arc<RawImage>> {
        self.inner.last_raw()
    }

    /// Bildauftrag im Hintergrund.
    pub fn submit_image(&self, job: ImageJob) -> JobHandle {
        self.inner.submit_image(job, ImageJobOptions::default())
    }

    /// Bildauftrag mit Zusatzoptionen (nur Rohdaten, vorgegebene Färbe-Statistik), z. B. für
    /// Video-Schlüsselbilder, die über viele Bilder gleich gefärbt werden sollen.
    pub fn submit_image_ext(&self, job: ImageJob, options: ImageJobOptions) -> JobHandle {
        self.inner.submit_image(job, options)
    }

    /// Griff zum Einreichen von Bildaufträgen aus anderen Threads (siehe [`JobSubmitter`]).
    pub fn submitter(&self) -> JobSubmitter {
        JobSubmitter {
            inner: self.inner.submitter(),
            ctx: Arc::new(self.inner.context().clone()),
        }
    }

    /// Bricht alle Bildaufträge ab.
    pub fn cancel_all_jobs(&self) {
        self.inner.cancel_all_jobs()
    }

    /// Beendet die Engine und wartet auf den Rechenthread.
    pub fn shutdown(self) {
        self.inner.shutdown()
    }
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("gpu", &self.inner.context().describe())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    #[test]
    fn precision_limit_depends_on_compute_path() {
        let at = |f: FormulaId, zoom_log10: f64, julia: bool| {
            let mut l = Location::default_for(f);
            l.zoom_log2 = zoom_log10 / std::f64::consts::LOG10_2;
            if julia {
                l.julia = Some((-0.8, 0.156));
            }
            precision_limited(&l, 720)
        };
        // Deep-Weg: keine Grenze – seit P4 auch im Julia-Modus der Deep-Formeln und für
        // Kehrwert-Mandelbrot und Lambda (ADR 005)
        assert!(!at(FormulaId::Mandelbrot, 100.0, false));
        assert!(!at(FormulaId::Mandelbrot, 3000.0, false));
        assert!(!at(FormulaId::Mandelbrot, 6.0, true));
        assert!(!at(FormulaId::Mandelbrot, 14.0, true));
        assert!(!at(FormulaId::Mandelbrot, 300.0, true));
        assert!(!at(FormulaId::BurningShip, 300.0, true));
        assert!(!at(FormulaId::InverseMandelbrot, 300.0, false));
        assert!(!at(FormulaId::Lambda, 300.0, false));
        assert!(!at(FormulaId::Lambda, 300.0, true));
        // P4-C1: Newton/Halley (K4), Nova und Magnet (K5) über den allgemeinen Deep-Weg
        assert!(!at(FormulaId::Newton3, 8.0, false));
        assert!(!at(FormulaId::Newton3, 14.0, false));
        assert!(!at(FormulaId::Halley3, 300.0, false));
        assert!(!at(FormulaId::Nova, 300.0, false));
        assert!(!at(FormulaId::Nova, 300.0, true));
        assert!(!at(FormulaId::Magnet1, 300.0, true));
        assert!(!at(FormulaId::Magnet2, 300.0, false));
        // Potenzturm (P4-C2): Parametertransformation auf Exponential, tief
        assert!(!at(FormulaId::Tetration, 14.0, false));
        // P4-C3: K6 (zwei Register) und K8 (Barnsley, Sierpiński) tief, auch im Julia-Modus
        assert!(!at(FormulaId::Phoenix, 14.0, true));
        assert!(!at(FormulaId::Manowar, 300.0, false));
        assert!(!at(FormulaId::Spider, 300.0, false));
        assert!(!at(FormulaId::FibonacciMandelbrot, 300.0, false));
        assert!(!at(FormulaId::FibonacciCeltic, 300.0, true));
        assert!(!at(FormulaId::Barnsley1, 300.0, false));
        assert!(!at(FormulaId::Barnsley3, 300.0, true));
        assert!(!at(FormulaId::Sierpinski, 1000.0, false));
        // P4-C4: Lyapunov (Phasen-Spuren) und die Formel-Labor-Formeln tief; Twist bewusst nur flach
        assert!(!at(FormulaId::Lyapunov, 14.0, false));
        assert!(!at(FormulaId::Lyapunov, 300.0, false));
        assert!(!at(FormulaId::PoleMandelbrot, 300.0, false));
        assert!(!at(FormulaId::PoleMandelbrot, 300.0, true));
        assert!(!at(FormulaId::MagnetPower, 300.0, false));
        assert!(!at(FormulaId::NewtonHybrid, 300.0, true));
        assert!(at(FormulaId::TwistMandelbrot, 14.0, false));
        // Standard-Formeln ohne Deep-Weg (noch): um 10¹² ist Schluss (Lyapunov, solange P4-C4 aussteht)
        let lyap = Location::default_for(FormulaId::Lyapunov);
        if fz_core::paramap::deep_capability(&lyap).is_none() {
            assert!(at(FormulaId::Lyapunov, 14.0, false));
        }
    }
}
