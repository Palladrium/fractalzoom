//! Der Video-Auftrag: eigener Thread, Fortschritt in Phasen, Zeitschätzung, Abbruch.
//!
//! **Bildaufträge:** Mit [`VideoJob::start_with_engine`] reicht der Video-Thread seine Aufträge selbst
//! über einen [`JobSubmitter`] bei der Engine ein. Das Video läuft dann unabhängig von der Oberfläche
//! weiter (minimiertes Fenster, offener Dateidialog, Fenster wird verschoben). Mit
//! [`VideoJob::start`] schickt er [`ImageRequest`]s heraus; wer die Engine besitzt, reicht sie mit
//! [`VideoJob::pump`] ein. Tests und andere Bildquellen können Anfragen mit
//! [`VideoJob::next_request`] selbst beantworten.
//!
//! **Iterationen je Schlüsselbild:** Flache Schlüsselbilder rechnen mit weniger Iterationen als das
//! Ziel ([`crate::plan::keyframe_base_iterations`], Rückmeldung aus der Farbvorschau mit
//! [`crate::plan::keyframe_iterations`]). Vorher erbten alle Schlüsselbilder die Iterationen des
//! Ziels; ohne Innenerkennung rechnete dann jedes Innenpixel der Übersicht z. B. 11 Mio. Schritte
//! und das erste Schlüsselbild eines tiefen Videos brauchte Stunden („hängt bei Schlüsselbild 1“).
//!
//! **Richtung:** Rückwärts (herauszoomen) werden die Videobilder in umgekehrter Reihenfolge erzeugt;
//! die Schlüsselbilder kommen dann tief → flach.
//!
//! **Färbung je Videobild:** Mit Farbanimation ([`crate::VideoSettings::color_animation`]) oder einer
//! Färbung, die vom Pixelmaßstab abhängt (Leuchten, Kanten, Relief mit Ausgleich < 1;
//! [`crate::VideoSettings::calm_effects`]), bleiben die Schlüsselbilder als Rohdaten im Speicher und werden
//! für jedes Videobild mit dessen Phase und im Maßstab des Videobilds neu gefärbt: auf der GPU
//! (`fz_gpu::VideoColorizer`, gemeinsame Farbabbildung wie ohne Animation), sonst auf der CPU; vom äußeren
//! Schlüsselbild nur der sichtbare Ausschnitt.
//!
//! **Ring-Schlüsselbilder** (P5-4, [`crate::ring`]): Große Schlüsselbilder rechnen ihre Mitte größtenteils
//! nicht; sie wird aus den Rohdaten der nächsten, tieferen Schlüsselbilder gefüllt (`Vault`).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded, unbounded};
use fz_core::FormulaKind;
use fz_core::{RawAux, RawImage};
use fz_engine::{
    Engine, ImageFormat, ImageJob, ImageJobOptions, ImageResult, JobEvent, JobHandle, JobPriority,
    JobSubmitter,
};
use fz_i18n::{n_, tr, trf};
use parking_lot::Mutex;

use crate::assemble::{Keyframe, Tables, compose, outer_crop, outer_ratio};
use crate::colors::VideoColors;
use crate::encode::{EncoderStage, OutputKind, OutputSpec};
use crate::ring::{self, Ring};
use crate::{Plan, VideoSettings};

// ------------------------------------------------------------------------------------------------
// Anfragen an die Engine

/// Ein Bildauftrag des Video-Threads, der noch bei der Engine eingereicht werden muss.
pub struct ImageRequest {
    job: ImageJob,
    opts: ImageJobOptions,
    reply: Sender<Ticket>,
}

/// Antwort auf eine Anfrage: Ereignisse des Auftrags und Abbruch. Wird der Ticket vor dem Ende
/// fallen gelassen, wird der Auftrag abgebrochen.
pub(crate) struct Ticket {
    events: Receiver<JobEvent>,
    cancel: Box<dyn Fn() + Send>,
    done: bool,
}

impl Ticket {
    fn from_handle(h: JobHandle) -> Ticket {
        let events = h.events.clone();
        Ticket {
            events,
            cancel: Box::new(move || h.cancel()),
            done: false,
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if !self.done {
            (self.cancel)();
        }
    }
}

impl ImageRequest {
    pub fn job(&self) -> &ImageJob {
        &self.job
    }

    /// Zusatzoptionen des Auftrags (z. B. nur Rohdaten).
    pub fn options(&self) -> &ImageJobOptions {
        &self.opts
    }

    /// Bei der Engine einreichen.
    pub fn submit_to(self, engine: &Engine) {
        let h = engine.submit_image_ext(self.job.clone(), self.opts.clone());
        self.answer_handle(h);
    }

    /// Mit einem Engine-Griff beantworten.
    pub fn answer_handle(self, h: JobHandle) {
        // Ist der Video-Thread schon fort, bricht das Fallenlassen des Tickets den Auftrag ab.
        let _ = self.reply.send(Ticket::from_handle(h));
    }

    /// Mit einer eigenen Bildquelle beantworten (Tests, andere Quellen).
    pub fn answer(self, events: Receiver<JobEvent>, cancel: impl Fn() + Send + 'static) {
        let _ = self.reply.send(Ticket {
            events,
            cancel: Box::new(cancel),
            done: false,
        });
    }
}

// ------------------------------------------------------------------------------------------------
// Fortschritt und Ergebnis

/// Phase des Videos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VideoPhase {
    #[default]
    Starting,
    /// Vorschau aller Schlüsselbilder für die gemeinsamen Farben.
    Colors,
    /// Schlüsselbilder rechnen, Videobilder zusammensetzen und kodieren.
    Rendering,
    /// Datei abschließen.
    Finishing,
    Done,
    Failed,
    Cancelled,
}

impl VideoPhase {
    /// Name der Phase (deutscher Schlüssel; anzeigen mit `fz_i18n::tr`).
    pub fn name_de(self) -> &'static str {
        match self {
            VideoPhase::Starting => n_("Vorbereitung"),
            VideoPhase::Colors => n_("Farben festlegen"),
            VideoPhase::Rendering => n_("Schlüsselbilder und Videobilder"),
            VideoPhase::Finishing => n_("Video abschließen"),
            VideoPhase::Done => n_("Fertig"),
            VideoPhase::Failed => n_("Fehler"),
            VideoPhase::Cancelled => n_("Abgebrochen"),
        }
    }
    pub fn is_running(self) -> bool {
        !matches!(
            self,
            VideoPhase::Done | VideoPhase::Failed | VideoPhase::Cancelled
        )
    }
}

/// Fortschritt für die Anzeige.
#[derive(Clone, Debug, Default)]
pub struct VideoProgress {
    pub phase: VideoPhase,
    pub prepass_done: usize,
    pub keyframes_done: usize,
    pub keyframes_total: usize,
    /// Nummer (0-basiert, in Zoomreihenfolge) des Schlüsselbilds, auf das gerade gewartet wird.
    pub keyframe_index: usize,
    /// Fortschritt des gerade gerechneten Schlüsselbilds (Engine), `[0, 1]`.
    pub keyframe_progress: f32,
    pub frames_done: u32,
    pub frames_total: u32,
    /// Gesamtfortschritt `[0, 1]` (zeitgewichtet, sobald eine Schätzung vorliegt).
    pub fraction: f32,
    pub elapsed_s: f64,
    /// Geschätzte Restzeit.
    pub eta_s: Option<f64>,
    /// Encoder, z. B. „H.264 über Media Foundation: NVIDIA H.264 Encoder MFT (Hardware)“.
    pub encoder: String,
    pub warnings: Vec<String>,
}

/// Zeitmessungen (für Bericht und Schätzungen).
#[derive(Clone, Debug, Default)]
pub struct Timings {
    pub total_s: f64,
    /// Farbvorschau aller Schlüsselbilder.
    pub prepass_s: f64,
    pub keyframes: usize,
    pub keyframe_size: (u32, u32),
    /// Summe der Engine-Rechenzeiten der Schlüsselbilder.
    pub keyframe_render_s: f64,
    /// Zeit, die der Video-Thread auf Schlüsselbilder gewartet hat.
    pub keyframe_wait_s: f64,
    /// Färben + Mip-Stufen.
    pub colorize_s: f64,
    /// Zusammensetzen der Videobilder.
    pub assemble_s: f64,
    /// Zeit, die die Encoder-Threads mit Schreiben verbracht haben.
    pub encode_s: f64,
    /// Zeit, die der Video-Thread auf den Encoder gewartet hat.
    pub send_wait_s: f64,
    pub frames: u32,
    /// Färbung je Videobild (Farbanimation, Leuchten im Maßstab des Videobilds): Summe aus Färben
    /// und Mip-Stufen, und wo zuletzt gefärbt wurde („GPU“, „CPU“; leer: ruhige Farben, kein Färben
    /// je Videobild).
    pub frame_color_s: f64,
    pub frame_color_backend: String,
    /// Ring-Schlüsselbilder (P5-4): Zwischenringe (0 = aus) und mittlerer Anteil der nicht
    /// gerechneten Pixel je Schlüsselbild.
    pub ring_levels: usize,
    pub ring_saved: f64,
}

/// Ergebnis eines fertigen Videos.
#[derive(Clone, Debug)]
pub struct VideoOutput {
    /// Tatsächliches Format (MP4 kann auf PNG zurückfallen, siehe `warnings`).
    pub kind: OutputKind,
    /// Datei (MP4) oder Ordner (PNG).
    pub path: PathBuf,
    pub frames: u32,
    pub bytes: u64,
    pub encoder: String,
    pub warnings: Vec<String>,
    pub timings: Timings,
}

struct Shared {
    progress: Mutex<VideoProgress>,
    cancel: AtomicBool,
    result: Mutex<Option<Result<VideoOutput, String>>>,
}

/// Ein laufendes Video.
pub struct VideoJob {
    shared: Arc<Shared>,
    requests: Receiver<ImageRequest>,
    thread: Option<JoinHandle<()>>,
    pub settings: VideoSettings,
}

impl VideoJob {
    /// Prüft die Einstellungen und startet den Video-Thread. Seine Bildaufträge müssen mit
    /// [`Self::pump`] (oder [`Self::next_request`]) eingereicht werden.
    pub fn start(settings: VideoSettings) -> Result<VideoJob, String> {
        Self::start_inner(settings, None)
    }

    /// Wie [`Self::start`], aber der Video-Thread reicht seine Bildaufträge selbst bei der Engine ein:
    /// Das Video läuft unabhängig von der Oberfläche (auch bei minimiertem Fenster). [`Self::pump`]
    /// ist dann überflüssig (schadet aber nicht).
    pub fn start_with_engine(
        settings: VideoSettings,
        submitter: JobSubmitter,
    ) -> Result<VideoJob, String> {
        Self::start_inner(settings, Some(submitter))
    }

    fn start_inner(
        settings: VideoSettings,
        submitter: Option<JobSubmitter>,
    ) -> Result<VideoJob, String> {
        let plan = settings.validate()?;
        let shared = Arc::new(Shared {
            progress: Mutex::new(VideoProgress {
                keyframes_total: plan.keyframe_count(),
                frames_total: plan.frames,
                ..Default::default()
            }),
            cancel: AtomicBool::new(false),
            result: Mutex::new(None),
        });
        let (req_tx, req_rx) = unbounded();
        let sh = shared.clone();
        let s = settings.clone();
        let thread = std::thread::Builder::new()
            .name("fz-video".into())
            .spawn(move || {
                let t0 = Instant::now();
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let source = match submitter {
                        Some(sub) => Source::Engine(sub),
                        None => Source::Requests(req_tx),
                    };
                    Runner::new(s, plan, sh.clone(), source).and_then(|mut r| r.run())
                }));
                let res = match outcome {
                    Ok(Ok(o)) => Ok(o),
                    Ok(Err(Stop::Cancelled)) => Err(CANCELLED.to_string()),
                    Ok(Err(Stop::Failed(e))) => Err(e),
                    Err(p) => {
                        let msg = p
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_default();
                        Err(trf!("Interner Fehler beim Video: {}", msg))
                    }
                };
                {
                    let mut p = sh.progress.lock();
                    p.elapsed_s = t0.elapsed().as_secs_f64();
                    p.eta_s = None;
                    p.phase = match &res {
                        Ok(_) => VideoPhase::Done,
                        Err(e) if e == CANCELLED => VideoPhase::Cancelled,
                        Err(_) => VideoPhase::Failed,
                    };
                    if res.is_ok() {
                        p.fraction = 1.0;
                    }
                }
                *sh.result.lock() = Some(res);
            })
            .map_err(|e| trf!("Video-Thread: {}", e))?;
        Ok(VideoJob {
            shared,
            requests: req_rx,
            thread: Some(thread),
            settings,
        })
    }

    /// Reicht wartende Bildaufträge bei der Engine ein (nicht blockierend). Rückgabe: Anzahl.
    pub fn pump(&self, engine: &Engine) -> usize {
        let mut n = 0;
        while let Ok(req) = self.requests.try_recv() {
            if self.shared.cancel.load(Ordering::Relaxed) {
                continue; // fallen lassen: Video-Thread bemerkt den Abbruch
            }
            req.submit_to(engine);
            n += 1;
        }
        n
    }

    /// Nächste Anfrage für eine eigene Bildquelle.
    pub fn next_request(&self) -> Option<ImageRequest> {
        self.requests.try_recv().ok()
    }

    pub fn progress(&self) -> VideoProgress {
        let mut p = self.shared.progress.lock().clone();
        if p.phase.is_running() {
            p.elapsed_s = p.elapsed_s.max(0.0);
        }
        p
    }

    /// Abbrechen (angefangene Ausgabe wird gelöscht).
    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.shared.cancel.load(Ordering::Relaxed)
    }

    /// Ist der Video-Thread fertig (Erfolg, Fehler oder Abbruch)?
    pub fn is_finished(&self) -> bool {
        self.shared.result.lock().is_some()
    }

    /// Ergebnis abholen (nur einmal; `None`, solange es läuft). Fehlertext bei Abbruch: „Abgebrochen.“
    pub fn take_result(&mut self) -> Option<Result<VideoOutput, String>> {
        let r = self.shared.result.lock().take()?;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        Some(r)
    }

    /// Blockierend bis zum Ende, dabei Aufträge einreichen (Tests, Kommandozeile).
    pub fn run_to_end(mut self, engine: &Engine) -> Result<VideoOutput, String> {
        loop {
            self.pump(engine);
            if let Some(r) = self.take_result() {
                return r;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for VideoJob {
    fn drop(&mut self) {
        if let Some(t) = self.thread.take() {
            self.cancel();
            let _ = t.join();
        }
    }
}

/// Ring-Schlüsselbilder erst oberhalb dieser Größe (Pixel): Bis hierher rechnet die Engine ein
/// Schlüsselbild in einem Stück (`fz-engine` `jobs.rs`, `SINGLE_MAX_PX`).
pub const RING_MIN_PX: u64 = 4_194_304;

/// Fehlertext bei Abbruch durch den Nutzer. Kennung, die verglichen wird: nicht übersetzt (die
/// Oberfläche zeigt dafür einen eigenen Text).
pub const CANCELLED: &str = "Abgebrochen.";

// ------------------------------------------------------------------------------------------------
// Der Video-Thread

enum Stop {
    Cancelled,
    Failed(String),
}

impl From<String> for Stop {
    fn from(e: String) -> Self {
        Stop::Failed(e)
    }
}

/// Diagnose (`FZ_VIDEO_DUMP_KEYFRAMES=<ordner>`): Bild als PNG ablegen.
fn dump_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let Ok(f) = std::fs::File::create(path) else {
        return;
    };
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_compression(png::Compression::Fast);
    if let Ok(mut wr) = e.write_header() {
        let _ = wr.write_image_data(rgba);
    }
}

/// Größe der Farbvorschau je Schlüsselbild: höchstens 256 × 144, insgesamt höchstens ≈ 4 Mio. Pixel.
fn prepass_size(keyframes: usize) -> (u32, u32) {
    let per = 4.0e6 / keyframes.max(1) as f64;
    let h = ((per * 9.0 / 16.0).sqrt().floor() as u32).clamp(36, 144) & !1;
    let w = (h * 16 / 9) & !1;
    (w, h)
}

/// Woher die Bilder kommen.
enum Source {
    /// Anfragen nach außen (`pump`, `next_request`).
    Requests(Sender<ImageRequest>),
    /// Direkt bei der Engine einreichen (unabhängig von der Oberfläche).
    Engine(JobSubmitter),
}

/// Ein fertiges Schlüsselbild im Speicher: gefärbt (mit Mip-Stufen) oder – bei Färbung je Videobild
/// (Farbanimation, Leuchten im Maßstab des Videobilds) – als Rohdaten, optional auch auf der GPU.
enum Stored {
    Colored(Keyframe),
    Raw {
        raw: Arc<RawImage>,
        /// Zusatzkanal (Stripe) parallel zu `raw.pixels`, falls die Färbung ihn braucht.
        aux: Option<Arc<Vec<RawAux>>>,
        gpu: Option<fz_gpu::GpuRawImage>,
    },
}

/// GPU-Färbung je Videobild (eigene Pipelines auf dem Gerät der Engine).
struct GpuFrames {
    col: fz_gpu::VideoColorizer,
}

/// Schlüsselbilder im Speicher: angekommene Rohbilder (bei Ring-Schlüsselbildern Quellen der
/// Zwischenringe flacherer Bilder, P5-4) und fertige Bilder.
struct Vault {
    /// Zwischenringe (0 = keine Ringe).
    levels: usize,
    /// Färbung je Videobild: fertige Bilder bleiben Rohbilder.
    per_frame: bool,
    rings: Vec<Option<Ring>>,
    raws: Vec<Option<Arc<RawImage>>>,
    /// Zusatzkanäle (Stripe) zu `raws` (V2-QA: Stripe-Färbung im Video).
    auxs: Vec<Option<Arc<Vec<RawAux>>>>,
    done: Vec<bool>,
    store: Vec<Option<Stored>>,
}

impl Vault {
    fn new(k: usize, levels: usize, per_frame: bool) -> Vault {
        Vault {
            levels,
            per_frame,
            rings: vec![None; k],
            raws: (0..k).map(|_| None).collect(),
            auxs: (0..k).map(|_| None).collect(),
            done: vec![false; k],
            store: (0..k).map(|_| None).collect(),
        }
    }

    /// Kann Schlüsselbild `i` fertig werden (angekommen, alle Quellen seiner Zwischenringe da)?
    fn ready(&self, i: usize) -> bool {
        !self.done[i]
            && self.raws[i].is_some()
            && self.rings[i].as_ref().is_none_or(|r| {
                (1..=r.levels()).all(|m| self.raws.get(i + m).is_some_and(Option::is_some))
            })
    }

    /// Rohbilder freigeben, die kein noch nicht fertiges, flacheres Schlüsselbild mehr als Quelle
    /// braucht (bei Färbung je Videobild hält `store` sein Rohbild selbst).
    fn release(&mut self) {
        for s in 0..self.raws.len() {
            if self.raws[s].is_none() || !self.done[s] {
                continue;
            }
            let needed = (s.saturating_sub(self.levels)..s).any(|i| {
                !self.done[i] && self.rings[i].as_ref().is_some_and(|r| r.levels() >= s - i)
            });
            if !needed {
                self.raws[s] = None;
                self.auxs[s] = None;
            }
        }
    }
}

struct Runner {
    s: VideoSettings,
    plan: Plan,
    shared: Arc<Shared>,
    source: Source,
    t0: Instant,
    tables: Tables,
    pool: rayon::ThreadPool,
    tm: Timings,
    warnings: Vec<String>,
    /// Rechenzeit der Farbvorschau je Schlüsselbild (relative Kosten für die Restzeit).
    pre_ms: Vec<f64>,
    /// Engine-Rechenzeit der fertigen Schlüsselbilder.
    kf_ms: Vec<f64>,
    last_kf_done: Instant,
    /// Iterationen je Schlüsselbild für die Farbvorschau bzw. das Schlüsselbild selbst.
    pre_iters: Vec<u64>,
    kf_iters: Vec<u64>,
    /// Zeit für das Färben der Schlüsselbilder je Videobild (Farbanimation, Leuchten).
    anim_s: f64,
    /// Färbung je Videobild auf der GPU (`None`: CPU).
    gpu: Option<GpuFrames>,
    /// Gerät der Engine (für die GPU-Färbung je Videobild).
    gpu_ctx: Option<fz_engine::GpuContext>,
}

impl Runner {
    fn new(
        s: VideoSettings,
        plan: Plan,
        shared: Arc<Shared>,
        source: Source,
    ) -> Result<Runner, Stop> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(s.threads.max(1))
            .thread_name(|i| format!("fz-video-{i}"))
            .start_handler(|_| fz_engine::lower_thread_priority())
            .build()
            .map_err(|e| Stop::Failed(format!("Threads: {e}")))?;
        let now = Instant::now();
        let (pre_iters, kf_iters) = base_iterations(&s, &plan);
        let gpu_ctx = match &source {
            Source::Engine(sub) if s.gpu_color => Some(sub.gpu_context().clone()),
            _ => None,
        };
        Ok(Runner {
            s,
            plan,
            shared,
            source,
            t0: now,
            tables: Tables::default(),
            pool,
            tm: Timings::default(),
            warnings: Vec::new(),
            pre_ms: Vec::new(),
            kf_ms: Vec::new(),
            last_kf_done: now,
            pre_iters,
            kf_iters,
            anim_s: 0.0,
            gpu: None,
            gpu_ctx,
        })
    }

    fn cancelled(&self) -> bool {
        self.shared.cancel.load(Ordering::Relaxed)
    }

    fn check(&self) -> Result<(), Stop> {
        if self.cancelled() {
            Err(Stop::Cancelled)
        } else {
            Ok(())
        }
    }

    fn set(&self, f: impl FnOnce(&mut VideoProgress)) {
        let mut p = self.shared.progress.lock();
        p.elapsed_s = self.t0.elapsed().as_secs_f64();
        f(&mut p);
    }

    fn output_spec(&self) -> OutputSpec {
        let (re, im) = self.s.end.center_decimal();
        let dir = if self.s.reverse {
            tr("herauszoomen (Ziel → Start)")
        } else {
            tr("hineinzoomen (Start → Ziel)")
        };
        // Inhalt von `LIESMICH.txt` bzw. `README.txt` (Sprache der Oberfläche, Windows-Zeilenenden)
        let lines = [
            trf!(
                "Fractalzoom {} – Zoomvideo als PNG-Bildfolge",
                env!("CARGO_PKG_VERSION")
            ),
            String::new(),
            trf!(
                "Bilder: {} (bild_00001.png …), {} Bilder/s, {} × {} Pixel, sRGB",
                self.plan.frames,
                self.s.fps,
                self.s.width,
                self.s.height
            ),
            trf!(
                "Fraktal: {}, Ziel-Zoom 2^{}, Start-Zoom 2^{}, Richtung: {}",
                tr(self.s.end.formula.info().name),
                format!("{:.3}", self.plan.z_end),
                format!("{:.3}", self.plan.z_start),
                dir
            ),
            trf!("Mitte: {} {}", re, im),
            String::new(),
            tr("Zu einem Video zusammenfügen, z. B. mit ffmpeg:").to_string(),
            format!(
                "ffmpeg -framerate {} -i bild_%05d.png -c:v libx264 -pix_fmt yuv420p -crf 18 video.mp4",
                self.s.fps
            ),
        ];
        let info = lines.join("\r\n") + "\r\n";
        OutputSpec {
            kind: self.s.output,
            path: self.s.path.clone(),
            width: self.s.width,
            height: self.s.height,
            fps: self.s.fps,
            quality: self.s.quality,
            total_frames: self.plan.frames,
            ffmpeg_exe: self.s.ffmpeg_exe.clone(),
            ffmpeg_args: self.s.ffmpeg_extra_args.clone(),
            threads: self.s.threads,
            info,
            info_file: crate::encode::readme_name(),
        }
    }

    fn run(&mut self) -> Result<VideoOutput, Stop> {
        self.set(|p| p.phase = VideoPhase::Starting);
        let enc = EncoderStage::start(&self.output_spec())?;
        self.warnings.extend(enc.warnings());
        let desc = enc.description();
        let warnings = self.warnings.clone();
        self.set(|p| {
            p.encoder = desc;
            p.warnings = warnings;
        });
        match self.render(&enc) {
            Ok(()) => {
                self.set(|p| {
                    p.phase = VideoPhase::Finishing;
                    p.eta_s = None;
                    p.fraction = p.fraction.max(0.99);
                });
                self.tm.encode_s = enc.busy_s();
                let rep = enc.finish()?;
                self.tm.encode_s = rep.busy_s;
                self.tm.total_s = self.t0.elapsed().as_secs_f64();
                for w in rep.warnings {
                    if !self.warnings.contains(&w) {
                        self.warnings.push(w);
                    }
                }
                Ok(VideoOutput {
                    kind: rep.kind,
                    path: rep.path,
                    frames: self.plan.frames,
                    bytes: rep.bytes,
                    encoder: rep.description,
                    warnings: self.warnings.clone(),
                    timings: self.tm.clone(),
                })
            }
            Err(e) => {
                enc.abort();
                Err(e)
            }
        }
    }

    /// Bildauftrag für Schlüsselbild `idx` in der Größe `w × h` mit `iters` Iterationen.
    fn keyframe_job(&self, idx: usize, w: u32, h: u32, iters: u64) -> ImageJob {
        let mut loc = self.s.end.clone();
        loc.zoom_log2 = self.plan.keyframes[idx];
        loc.max_iter = iters.max(1);
        loc.ensure_precision(h);
        ImageJob {
            location: loc,
            coloring: self.s.coloring.clone(),
            width: w,
            height: h,
            supersample: 1,
            format: ImageFormat::Rgba8,
            priority: JobPriority::Background,
            want_raw: true,
        }
    }

    /// Reicht einen Auftrag ein. `raw_only`: nur Rohdaten (die Engine färbt nicht und braucht bei
    /// großen Bildern keinen Statistik-Vorlauf).
    fn submit(
        &self,
        job: ImageJob,
        raw_only: bool,
        rects: Option<Vec<[u32; 4]>>,
    ) -> Result<Ticket, Stop> {
        crate::trace(|| {
            format!(
                "Auftrag {}×{} bei Zoom 2^{:.2}, {} Iterationen",
                job.width, job.height, job.location.zoom_log2, job.location.max_iter
            )
        });
        let opts = ImageJobOptions {
            raw_only,
            compute_rects: rects,
            ..Default::default()
        };
        let tx = match &self.source {
            Source::Engine(sub) => {
                return Ok(Ticket::from_handle(sub.submit_image_ext(job, opts)));
            }
            Source::Requests(tx) => tx,
        };
        let (rtx, rx) = bounded(1);
        tx.send(ImageRequest {
            job,
            opts,
            reply: rtx,
        })
        .map_err(|_| Stop::Failed(tr("Der Video-Auftrag wurde getrennt.").into()))?;
        loop {
            self.check()?;
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(t) => return Ok(t),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    self.check()?;
                    return Err(Stop::Failed(
                        tr("Die Engine hat den Bildauftrag nicht angenommen.").into(),
                    ));
                }
            }
        }
    }

    /// Wartet auf das Ergebnis eines Auftrags. `keyframe`: Nummer für Meldungen und Fortschritt.
    fn wait(&self, mut t: Ticket, keyframe: Option<usize>) -> Result<ImageResult, Stop> {
        let mut idle = 0u64;
        loop {
            self.check()?;
            match t.events.recv_timeout(Duration::from_millis(50)) {
                Ok(JobEvent::Progress(p)) => {
                    if keyframe.is_some() {
                        self.set(|pr| pr.keyframe_progress = p.clamp(0.0, 1.0));
                    }
                }
                Ok(JobEvent::Finished(r)) => {
                    t.done = true;
                    return Ok(*r);
                }
                Ok(JobEvent::Failed(e)) => {
                    t.done = true;
                    let what = match keyframe {
                        Some(i) => {
                            trf!("Schlüsselbild {} von {}", i + 1, self.plan.keyframe_count())
                        }
                        None => tr("Farbvorschau").into(),
                    };
                    return Err(Stop::Failed(trf!(
                        "{} konnte nicht berechnet werden: {}",
                        what,
                        e
                    )));
                }
                Ok(JobEvent::Cancelled) => {
                    t.done = true;
                    self.check()?;
                    return Err(Stop::Failed(
                        tr("Die Engine hat die Berechnung abgebrochen.").into(),
                    ));
                }
                Err(RecvTimeoutError::Timeout) => {
                    idle += 1;
                    if idle.is_multiple_of(100) {
                        crate::trace(|| format!("warte seit {} s auf {keyframe:?}", idle / 20));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    t.done = true;
                    return Err(Stop::Failed(tr("Die Engine wurde beendet.").into()));
                }
            }
        }
    }

    /// Farbvorschau aller Schlüsselbilder → gemeinsame Färbung und Iterationen der Schlüsselbilder.
    fn color_prepass(&mut self) -> Result<Option<VideoColors>, Stop> {
        let t0 = Instant::now();
        let k = self.plan.keyframe_count();
        let (pw, ph) = prepass_size(k);
        let mut previews: Vec<Option<RawImage>> = (0..k).map(|_| None).collect();
        self.pre_ms = vec![0.0; k];
        // Reihenfolge tief → flach, das tiefste allein zuerst: Die Engine rechnet so zuerst die Referenz
        // der größten Tiefe, die für alle flacheren Bilder dieser Mitte taugt. (Flach → tief führt mit der
        // Engine vom 2026-12-04 zu fehlerhaften tiefen Bildern, siehe ADR 003, „Folgen“.)
        let order: Vec<usize> = (0..k).rev().collect();
        let mut pending: VecDeque<(usize, Ticket)> = VecDeque::new();
        let mut next = 0;
        let mut done = 0;
        while done < k {
            let window = if done == 0 { 1 } else { k };
            while next < k && pending.len() < window {
                let idx = order[next];
                let job = self.keyframe_job(idx, pw, ph, self.pre_iters[idx]);
                pending.push_back((idx, self.submit(job, true, None)?));
                next += 1;
            }
            let (idx, t) = pending.pop_front().expect("Vorschau beauftragt");
            let r = self.wait(t, None)?;
            crate::trace(|| {
                format!(
                    "Farbvorschau {idx} fertig: {:.0} ms, {}",
                    r.render_ms, r.backend
                )
            });
            self.pre_ms[idx] = r.render_ms.max(0.0) as f64;
            previews[idx] = r.raw.filter(|raw| raw.width == pw && raw.height == ph);
            done += 1;
            self.set(|p| {
                p.prepass_done = done;
                p.fraction = 0.03 * done as f32 / k as f32;
            });
        }
        // Iterationen der Schlüsselbilder: Rückmeldung aus der Vorschau (nur Fluchtzeit-Formeln)
        if self.s.end.formula.info().kind == FormulaKind::Escape {
            for (i, pv) in previews.iter().enumerate() {
                if let Some(raw) = pv {
                    let escaped: Vec<u32> = raw
                        .pixels
                        .iter()
                        .filter(|p| p.flags & fz_core::types::flags::ESCAPED != 0)
                        .map(|p| p.n)
                        .collect();
                    self.kf_iters[i] = crate::plan::keyframe_iterations(
                        self.s.end.max_iter,
                        self.kf_iters[i],
                        crate::plan::late_escape(escaped),
                    );
                }
            }
        }
        crate::trace(|| format!("Iterationen der Schlüsselbilder: {:?}", self.kf_iters));
        let colors = if previews.iter().all(Option::is_some) {
            let raws: Vec<RawImage> = previews.into_iter().flatten().collect();
            let s = self.s.keyframe_scale.clamp(1, 2) as f32;
            Some(
                self.pool
                    .install(|| VideoColors::new(&raws, &self.s.coloring, self.s.color_mode, s)),
            )
        } else {
            self.warnings.push(
                tr("Die Engine liefert keine Rohdaten. Die Schlüsselbilder werden einzeln gefärbt; die Farben können springen.")
                    .into(),
            );
            None
        };
        self.tm.prepass_s = t0.elapsed().as_secs_f64();
        Ok(colors)
    }

    /// Zwischenringe der Ring-Schlüsselbilder (P5-4), 0 = aus (Einstellung, ohne Rohdaten der Engine).
    ///
    /// - **Nur große Schlüsselbilder** (mehr als [`RING_MIN_PX`], ab 1080p-Video): Kleinere rechnet die
    ///   Engine in einem Stück; als Ring wären es fünf Durchgänge, und jeder hat auf der GPU feste
    ///   Kosten (Anlauf, Ausläufer der tiefsten Pixel, Auslesen), die die 15–18 % gesparten Pixel
    ///   aufzehren (gemessen, `docs/messungen/v2-video-qa.md` §1). Große Bilder rechnet die Engine
    ///   ohnehin in Kacheln; der Ring braucht dann sogar weniger Durchgänge.
    /// - 2 Zwischenringe bis 3840 × 2160 (1080p-Video), darüber 1 (ein Rohbild weniger im Speicher).
    /// - `FZ_VIDEO_RING=0|1|2` erzwingt die Zahl (Messungen).
    fn ring_levels(&self, have_raw: bool) -> usize {
        if !self.s.ring_keyframes || !have_raw {
            return 0;
        }
        if let Some(n) = self.s.ring_levels {
            return (n as usize).min(2);
        }
        if let Ok(v) = std::env::var("FZ_VIDEO_RING")
            && let Ok(n) = v.trim().parse::<usize>()
        {
            return n.min(2);
        }
        let (kw, kh) = self.s.keyframe_size();
        let px = kw as u64 * kh as u64;
        if px <= RING_MIN_PX {
            0
        } else if px <= 3840 * 2160 {
            2
        } else {
            1
        }
    }

    /// Ringgeometrie von Schlüsselbild `idx` (`None`: ganz rechnen; das Ziel immer).
    fn ring_for(&self, idx: usize, levels: usize) -> Option<Ring> {
        let k = self.plan.keyframe_count();
        if levels == 0 || idx + 1 >= k {
            return None;
        }
        let (kw, kh) = self.s.keyframe_size();
        let l = levels.min(k - 1 - idx);
        // Ist die tiefste Quelle das Ziel (ganz gerechnet), füllt sie auch den Kern
        Ring::new(kw, kh, l as u32, idx + l == k - 1)
    }

    /// Ein Schlüsselbild ist angekommen: Rohdaten ablegen und alles fertig machen, was jetzt geht
    /// (es selbst und flachere, die auf ihre Quellen gewartet haben).
    fn arrive(
        &mut self,
        idx: usize,
        res: ImageResult,
        kv: &mut Vault,
        colors: Option<&VideoColors>,
    ) -> Result<(), Stop> {
        let (kw, kh) = self.s.keyframe_size();
        if let Some(dir) = std::env::var_os("FZ_VIDEO_DUMP_KEYFRAMES")
            && let Some(rgba) = &res.rgba8
        {
            dump_png(
                &PathBuf::from(dir).join(format!("schluesselbild_{idx:03}_engine.png")),
                kw,
                kh,
                rgba,
            );
        }
        let wrong_size = || {
            Stop::Failed(trf!(
                "Die Engine hat für Schlüsselbild {} kein passendes Bild geliefert ({} × {} erwartet).",
                idx + 1,
                kw,
                kh
            ))
        };
        match (colors, res.raw) {
            (Some(_), Some(raw)) if raw.width == kw && raw.height == kh => {
                kv.auxs[idx] = res.aux.filter(|a| a.len() == raw.pixels.len()).map(Arc::new);
                kv.raws[idx] = Some(Arc::new(raw));
            }
            (Some(_), _) => return Err(wrong_size()),
            // Ohne Rohdaten der Engine: ihr gefärbtes Bild (keine Ringe, keine Färbung je Bild)
            (None, _) => {
                let rgba = match res.rgba8 {
                    Some(v) if v.len() == (kw * kh * 4) as usize => v,
                    _ => return Err(wrong_size()),
                };
                let t0 = Instant::now();
                let zoom = self.plan.keyframes[idx];
                let kf = self
                    .pool
                    .install(|| Keyframe::new(idx, zoom, kw, kh, rgba, &self.tables));
                self.tm.colorize_s += t0.elapsed().as_secs_f64();
                kv.store[idx] = Some(Stored::Colored(kf));
                kv.done[idx] = true;
                return Ok(());
            }
        }
        for i in idx.saturating_sub(kv.levels)..=idx {
            if kv.ready(i) {
                self.finalize(i, kv, colors)?;
            }
        }
        kv.release();
        Ok(())
    }

    /// Macht Schlüsselbild `idx` fertig: Zwischenringe aus den tieferen Rohbildern füllen, dann färben
    /// und Mip-Stufen bauen (ruhige Farben) bzw. als Rohbild ablegen (Färbung je Videobild).
    fn finalize(
        &mut self,
        idx: usize,
        kv: &mut Vault,
        colors: Option<&VideoColors>,
    ) -> Result<(), Stop> {
        let (kw, kh) = self.s.keyframe_size();
        let t0 = Instant::now();
        let mut raw = kv.raws[idx].take().expect("Rohbild angekommen");
        let mut aux = kv.auxs[idx].take();
        if let Some(ring) = &kv.rings[idx] {
            let r = Arc::make_mut(&mut raw);
            for m in 1..=ring.levels() {
                let src = kv.raws[idx + m].as_ref().expect("Quelle angekommen");
                let miss = ring::fill_level(ring, m, r, src, self.kf_iters[idx]);
                if miss > 0 {
                    log::warn!("Schlüsselbild {idx}: {miss} Quellpixel aus {} fehlen", idx + m);
                }
                // Stripe: Zusatzkanal der Zwischenringe aus demselben tieferen Bild
                if let (Some(a), Some(sa)) = (aux.as_mut(), kv.auxs[idx + m].as_ref()) {
                    ring::fill_level_aux(ring, m, r, Arc::make_mut(a).as_mut_slice(), sa);
                }
            }
        }
        let c = colors.expect("Farben bei Rohdaten");
        let stored = if kv.per_frame {
            let gpu = match self.gpu.as_ref() {
                Some(g) => match g.col.upload_raw_aux(&raw, aux.as_deref().map(Vec::as_slice)) {
                    Ok(b) => Some(b),
                    Err(e) => {
                        self.gpu_failed(&e.to_string());
                        None
                    }
                },
                None => None,
            };
            Stored::Raw {
                raw: raw.clone(),
                aux: aux.clone(),
                gpu,
            }
        } else {
            let zoom = self.plan.keyframes[idx];
            let tables = &self.tables;
            let kf = self.pool.install(|| {
                let rgba = c.colorize_aux(&raw, aux.as_deref().map(Vec::as_slice));
                if let Some(dir) = std::env::var_os("FZ_VIDEO_DUMP_KEYFRAMES") {
                    dump_png(
                        &PathBuf::from(dir).join(format!("schluesselbild_{idx:03}_gefaerbt.png")),
                        kw,
                        kh,
                        &rgba,
                    );
                }
                Keyframe::new(idx, zoom, kw, kh, rgba, tables)
            });
            Stored::Colored(kf)
        };
        self.tm.colorize_s += t0.elapsed().as_secs_f64();
        kv.raws[idx] = Some(raw);
        kv.auxs[idx] = aux;
        kv.store[idx] = Some(stored);
        kv.done[idx] = true;
        Ok(())
    }

    /// GPU-Färbung je Videobild abschalten (Fehler, Geräteverlust): weiter auf der CPU.
    fn gpu_failed(&mut self, e: &str) {
        if self.gpu.take().is_some() {
            log::warn!("Video: GPU-Färbung abgeschaltet ({e}), weiter auf der CPU");
            crate::trace(|| format!("GPU-Färbung abgeschaltet: {e}"));
        }
    }

    /// Phase des Verlaufs für Videobild `n` (Abspielreihenfolge) bei Farbanimation.
    fn frame_offset(&self, n: u32) -> f32 {
        let speed = self.s.color_animation.unwrap_or(0.0);
        let t = n as f64 / self.s.fps.max(1) as f64;
        (self.s.coloring.offset as f64 + speed * t).rem_euclid(1.0) as f32
    }

    /// Videobild aus Rohbildern (Färbung je Videobild): äußeres Schlüsselbild `j` nur im sichtbaren
    /// Ausschnitt, inneres ganz; Maßstab der Färbung = Schlüsselbildpixel je Videopixel (ruhiges
    /// Leuchten, faerbung-v2.md O2) bzw. fest (nur Farbanimation), Phase des Videobilds.
    #[allow(clippy::too_many_arguments)]
    fn compose_per_frame(
        &mut self,
        n: u32,
        j: usize,
        f: f64,
        kv: &Vault,
        c: &VideoColors,
        animated: bool,
        calm: bool,
        buf: &mut [u8],
    ) -> Result<(), Stop> {
        let k = self.plan.keyframe_count();
        let (kw, kh) = self.s.keyframe_size();
        let (w, h) = (self.s.width, self.s.height);
        let off = if animated {
            self.frame_offset(n)
        } else {
            c.offset()
        };
        let r_o = outer_ratio(kh, h, f);
        let fixed = self.s.keyframe_scale.clamp(1, 2) as f32;
        let (so, si) = if calm {
            (r_o as f32, (2.0 * r_o) as f32)
        } else {
            (fixed, fixed)
        };
        let col_o = c.frame_coloring(so, off);
        let col_i = c.frame_coloring(si, off);
        let crop = outer_crop(kw, kh, w, h, f);
        let raw_of = |idx: usize| match kv.store.get(idx).and_then(|s| s.as_ref()) {
            Some(Stored::Raw { raw, aux, gpu }) => Some((raw, gpu.as_ref(), aux.as_deref().map(Vec::as_slice))),
            _ => None,
        };
        let Some((ro, go, ao)) = raw_of(j) else {
            return Err(Stop::Failed(tr("Schlüsselbild fehlt (intern).").into()));
        };
        let inner = if j + 1 < k { raw_of(j + 1) } else { None };
        let full = [0, 0, kw, kh];
        let t0 = Instant::now();
        // GPU: beide Färbungen, ein Auslesen
        let mut colored: Option<(Vec<u8>, Option<Vec<u8>>)> = None;
        let gpu_inputs = match (go, inner) {
            (Some(a), Some((_, Some(b), _))) => Some((a, Some(b))),
            (Some(a), None) => Some((a, None)),
            _ => None,
        };
        if let (Some(g), Some((ga, gb))) = (self.gpu.as_mut(), gpu_inputs) {
            let mut jobs = vec![fz_gpu::CropJob {
                raw: ga,
                coloring: &col_o,
                rect: crop,
            }];
            if let Some(b) = gb {
                jobs.push(fz_gpu::CropJob {
                    raw: b,
                    coloring: &col_i,
                    rect: full,
                });
            }
            match g.col.colorize_crops(&jobs) {
                Ok(mut v) => {
                    let i = if gb.is_some() { v.pop() } else { None };
                    colored = v.pop().map(|o| (o, i));
                }
                Err(e) => self.gpu_failed(&e.to_string()),
            }
        }
        let backend = if colored.is_some() { "GPU" } else { "CPU" };
        let (rgba_o, rgba_i) = match colored {
            Some(x) => x,
            None => {
                // CPU: vom äußeren Bild nur den Ausschnitt und nicht unter dem deckenden inneren Bild
                let skip = inner
                    .and_then(|_| Ring::new(kw, kh, 1, false))
                    .map(|r| r.rects[0]);
                self.pool.install(|| {
                    rayon::join(
                        || c.colorize_crop(ro, ao, &col_o, crop, skip),
                        || inner.map(|(ri, _, ai)| c.colorize_crop(ri, ai, &col_i, full, None)),
                    )
                })
            }
        };
        let t_col = t0.elapsed().as_secs_f64() * 1000.0;
        let zoom = &self.plan.keyframes;
        let tables = &self.tables;
        let (outer, inner_kf) = self.pool.install(|| {
            rayon::join(
                || Keyframe::cropped(j, zoom[j], (kw, kh), crop[2], crop[3], rgba_o, tables),
                || rgba_i.map(|v| Keyframe::new(j + 1, zoom[j + 1], kw, kh, v, tables)),
            )
        });
        let ca = Instant::now();
        self.anim_s += ca.duration_since(t0).as_secs_f64();
        crate::trace(|| format!("Bild {n}: Färben {backend} {t_col:.1} ms, Mip-Stufen {:.1} ms", ca.duration_since(t0).as_secs_f64() * 1000.0 - t_col));
        self.tm.frame_color_backend = backend.into();
        self.pool
            .install(|| compose(&outer, inner_kf.as_ref(), f, w, h, buf, tables));
        self.tm.assemble_s += ca.elapsed().as_secs_f64();
        Ok(())
    }

    fn render(&mut self, enc: &EncoderStage) -> Result<(), Stop> {
        let k = self.plan.keyframe_count();
        let (w, h) = (self.s.width, self.s.height);
        self.tm.keyframes = k;
        self.tm.keyframe_size = self.s.keyframe_size();
        self.tm.frames = self.plan.frames;

        // 1) Gemeinsame Farben (und Iterationen der Schlüsselbilder)
        self.set(|p| p.phase = VideoPhase::Colors);
        let colors = self.color_prepass()?;
        let animated = self.s.color_animation.is_some_and(|v| v != 0.0) && colors.is_some();
        if self.s.color_animation.is_some_and(|v| v != 0.0) && colors.is_none() {
            self.warnings
                .push(tr("Die Farbanimation ist ohne Rohdaten der Engine nicht möglich.").into());
        }
        // Leuchten, Kanten und Relief (Ausgleich < 1) je Videobild im richtigen Maßstab färben
        let calm = self.s.calm_effects && colors.as_ref().is_some_and(|c| c.scale_dependent());
        let per_frame = animated || calm;
        let (kw, kh) = self.s.keyframe_size();
        if per_frame
            && let (Some(ctx), Some(c)) = (self.gpu_ctx.clone(), colors.as_ref())
        {
            match fz_gpu::VideoColorizer::new(&ctx) {
                Ok(mut col) if col.fits(kw, kh) => {
                    col.set_stats(c.stats(), c.gpu_transfer().as_ref());
                    self.gpu = Some(GpuFrames { col });
                }
                Ok(_) => crate::trace(|| "GPU-Färbung: Schlüsselbild zu groß".into()),
                Err(e) => log::warn!("Video: GPU-Färbung nicht verfügbar ({e})"),
            }
        }
        let levels = self.ring_levels(colors.is_some());
        let mut kv = Vault::new(k, levels, per_frame);
        for idx in 0..k {
            kv.rings[idx] = self.ring_for(idx, levels);
        }
        self.tm.ring_levels = levels;
        self.tm.ring_saved = (0..k)
            .map(|i| kv.rings[i].as_ref().map_or(0.0, |r| 1.0 - r.computed_fraction()))
            .sum::<f64>()
            / k as f64;
        crate::trace(|| {
            format!(
                "Ringe: {levels} Zwischenringe, {:.1} % weniger Pixel; Färbung je Videobild: {per_frame} (Animation {animated}, Leuchten {calm}, GPU {})",
                self.tm.ring_saved * 100.0,
                self.gpu.is_some()
            )
        });
        let warnings = self.warnings.clone();
        self.set(|p| {
            p.phase = VideoPhase::Rendering;
            p.warnings = warnings;
        });

        // 2) Schlüsselbilder der Reihe nach (rückwärts: tief → flach), Videobilder dazwischen
        let reverse = self.s.reverse;
        let lookahead = self.s.lookahead.min(4);
        // Reihenfolge der Schlüsselbilder und Position eines Schlüsselbilds darin
        let kf_order: Vec<usize> = if reverse {
            (0..k).rev().collect()
        } else {
            (0..k).collect()
        };
        let pos_of = |idx: usize| if reverse { k - 1 - idx } else { idx };
        let mut pending: VecDeque<(usize, Ticket)> = VecDeque::new();
        let mut next_pos = 0usize;
        let frames = self.plan.frames;
        self.last_kf_done = Instant::now();
        for n in 0..frames {
            self.check()?;
            // Videobild `n` in Abspielreihenfolge zeigt Bild `i` der Hinfahrt
            let i = if reverse { frames - 1 - n } else { n };
            let (j, f) = self.plan.segment(self.plan.frame_zoom(i));
            let inner_idx = (j + 1).min(k - 1);
            // Gebraucht werden `j` und `j + 1` fertig, dazu die Quellen ihrer Zwischenringe
            let mut need_pos = pos_of(j).max(pos_of(inner_idx));
            for x in [j, inner_idx] {
                if let Some(r) = &kv.rings[x] {
                    need_pos = need_pos.max(pos_of(x + r.levels()));
                }
            }
            loop {
                // Höchstens `lookahead` Schlüsselbilder über das gerade gebrauchte hinaus (Speicher!)
                while next_pos < k && next_pos <= need_pos + lookahead {
                    let idx = kf_order[next_pos];
                    let job = self.keyframe_job(idx, kw, kh, self.kf_iters[idx]);
                    let rects = kv.rings[idx].as_ref().map(|r| r.compute_rects());
                    let t = self.submit(job, colors.is_some(), rects)?;
                    pending.push_back((idx, t));
                    next_pos += 1;
                }
                if kv.done[j] && kv.done[inner_idx] {
                    break;
                }
                let (idx, t) = pending.pop_front().expect("Schlüsselbild beauftragt");
                let tw = Instant::now();
                self.set(|p| {
                    p.keyframe_progress = 0.0;
                    p.keyframe_index = idx;
                });
                crate::trace(|| format!("warte auf Schlüsselbild {idx}"));
                let res = self.wait(t, Some(idx))?;
                crate::trace(|| {
                    format!(
                        "Schlüsselbild {idx} fertig: Engine {:.0} ms, gewartet {:.0} ms, {}",
                        res.render_ms,
                        tw.elapsed().as_secs_f64() * 1000.0,
                        res.backend
                    )
                });
                self.tm.keyframe_wait_s += tw.elapsed().as_secs_f64();
                let wall = self.last_kf_done.elapsed().as_secs_f64() * 1000.0;
                self.last_kf_done = Instant::now();
                let ms = if res.render_ms > 0.0 {
                    res.render_ms as f64
                } else {
                    wall
                };
                self.kf_ms.push(ms);
                self.tm.keyframe_render_s += ms / 1000.0;
                self.arrive(idx, res, &mut kv, colors.as_ref())?;
                let nk = self.kf_ms.len();
                self.set(|p| p.keyframes_done = nk);
                self.update_eta(n);
            }
            // Nicht mehr gebrauchte Schlüsselbilder freigeben (schon fertige spätere bleiben; Rohbilder
            // als Quellen bleiben, solange ein flacheres sie noch braucht)
            for (idx, s) in kv.store.iter_mut().enumerate() {
                if (!reverse && idx < j) || (reverse && idx > inner_idx) {
                    *s = None;
                }
            }
            let mut buf = enc.buffer();
            let ta = Instant::now();
            if per_frame {
                let c = colors.as_ref().expect("Farben bei Färbung je Videobild");
                self.compose_per_frame(n, j, f, &kv, c, animated, calm, &mut buf)?;
            } else {
                let outer = match kv.store[j].as_ref() {
                    Some(Stored::Colored(kf)) => kf,
                    _ => return Err(Stop::Failed(tr("Schlüsselbild fehlt (intern).").into())),
                };
                let inner = if j + 1 < k {
                    match kv.store[j + 1].as_ref() {
                        Some(Stored::Colored(kf)) => Some(kf),
                        _ => None,
                    }
                } else {
                    None
                };
                let tables = &self.tables;
                self.pool
                    .install(|| compose(outer, inner, f, w, h, &mut buf, tables));
                self.tm.assemble_s += ta.elapsed().as_secs_f64();
            }
            let ts = Instant::now();
            crate::trace(|| {
                format!(
                    "Bild {n} (Hinfahrt {i}): Schlüsselbild {j}, f = {f:.3}, zusammengesetzt in {:.1} ms",
                    ta.elapsed().as_secs_f64() * 1000.0
                )
            });
            enc.send(n, buf)?;
            self.tm.send_wait_s += ts.elapsed().as_secs_f64();
            self.set(|p| p.frames_done = n + 1);
            if n % 4 == 3 || n + 1 == frames {
                self.update_eta(n + 1);
            }
        }
        self.tm.frame_color_s = self.anim_s;
        Ok(())
    }

    /// Restzeit: Schlüsselbilder (gewichtet mit den Kosten der Farbvorschau) und Videobilder laufen
    /// gleichzeitig; es zählt der langsamere Teil.
    fn update_eta(&self, frames_done: u32) {
        let k = self.plan.keyframe_count();
        let done = self.kf_ms.len();
        let eps = 1.0;
        // Kosten der Schlüsselbilder in Rechenreihenfolge (rückwärts: tief → flach)
        let pre: Vec<f64> = if self.s.reverse {
            self.pre_ms.iter().rev().copied().collect()
        } else {
            self.pre_ms.clone()
        };
        let kf_rem_s = if done > 0 && pre.len() == k {
            let w_done: f64 = pre[..done.min(k)].iter().map(|v| v + eps).sum();
            let w_rem: f64 = pre[done.min(k)..].iter().map(|v| v + eps).sum();
            let actual: f64 = self.kf_ms.iter().sum();
            actual / w_done.max(1e-9) * w_rem / 1000.0
        } else {
            0.0
        };
        let fr_rem_s = if frames_done > 0 {
            let per = (self.tm.assemble_s + self.tm.send_wait_s) / frames_done as f64;
            per * (self.plan.frames - frames_done) as f64
        } else {
            0.0
        };
        let eta = kf_rem_s.max(fr_rem_s) + 0.5;
        let el = self.t0.elapsed().as_secs_f64();
        self.set(|p| {
            p.eta_s = Some(eta);
            p.fraction = ((el / (el + eta)) as f32).clamp(p.fraction, 0.99);
        });
    }
}

/// Iterationen für Farbvorschau und Schlüsselbilder vor der Rückmeldung (siehe Moduldoku): Grundwert
/// nach der Tiefenregel; die Vorschau rechnet mit dem Achtfachen (höchstens dem Ziel), damit ihre
/// späten Fluchtzahlen zeigen, ob das Schlüsselbild mehr braucht. Formeln ohne Fluchtzeit (Newton,
/// Lyapunov …) behalten überall die Iterationen des Ziels.
fn base_iterations(s: &VideoSettings, plan: &Plan) -> (Vec<u64>, Vec<u64>) {
    let end_iter = s.end.max_iter.max(1);
    let info = s.end.formula.info();
    if info.kind != FormulaKind::Escape {
        let v = vec![end_iter; plan.keyframe_count()];
        return (v.clone(), v);
    }
    let base: Vec<u64> = plan
        .keyframes
        .iter()
        .map(|&z| {
            crate::plan::keyframe_base_iterations(end_iter, info.default_max_iter, z, plan.z_end)
        })
        .collect();
    let pre = base.iter().map(|&b| (8 * b).min(end_iter)).collect();
    (pre, base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColorMode, Quality};
    use fz_color::Coloring;
    use fz_core::types::{RawPixel, flags};
    use fz_core::{FormulaId, Location};

    /// Eigene, kleine Bildquelle: Mandelbrot in f64 (genügt bis Zoom ≈ 1e12).
    fn render_raw(job: &ImageJob) -> RawImage {
        let (w, h) = (job.width, job.height);
        let (cx, cy) = job.location.center_f64();
        let maxit = job.location.max_iter.min(5000) as u32;
        let mut img = RawImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = job.location.pixel_offset(x as f64, y as f64, w, h).to_f64();
                let (cr, ci) = (cx + dx, cy + dy);
                let (mut zr, mut zi) = (0.0f64, 0.0f64);
                let mut px = RawPixel {
                    n: maxit,
                    frac: 0.0,
                    de: 0.0,
                    flags: flags::INTERIOR,
                };
                for n in 0..maxit {
                    let (zr2, zi2) = (zr * zr, zi * zi);
                    if zr2 + zi2 > 1e6 {
                        let nu =
                            ((zr2 + zi2).ln() * 0.5 / 1e3f64.ln()).ln() / std::f64::consts::LN_2;
                        px = RawPixel {
                            n,
                            frac: (1.0 - nu) as f32,
                            de: 0.0,
                            flags: flags::ESCAPED,
                        };
                        break;
                    }
                    zi = 2.0 * zr * zi + ci;
                    zr = zr2 - zi2 + cr;
                }
                img.pixels[(y * w + x) as usize] = px;
            }
        }
        img
    }

    /// Beantwortet Anfragen in einem eigenen Thread, bis der Auftrag fertig ist.
    fn serve(
        job: &mut VideoJob,
        slow_ms: u64,
        cancel_after_frames: Option<u32>,
    ) -> Result<VideoOutput, String> {
        serve_with(job, slow_ms, cancel_after_frames, false)
    }

    /// Wie [`serve`]; `stripe_aux`: wie die Engine einen Zusatzkanal (Stripe) mitliefern, wenn die
    /// Färbung des Auftrags ihn braucht (Muster aus der Bildposition in der komplexen Ebene).
    fn serve_with(
        job: &mut VideoJob,
        slow_ms: u64,
        cancel_after_frames: Option<u32>,
        stripe_aux: bool,
    ) -> Result<VideoOutput, String> {
        loop {
            while let Some(req) = job.next_request() {
                let (tx, rx) = unbounded();
                let ij = req.job().clone();
                let rects = req.options().compute_rects.clone();
                req.answer(rx, || {});
                std::thread::sleep(Duration::from_millis(slow_ms));
                let mut raw = render_raw(&ij);
                // Wie die Engine: nur die Rechenrechtecke, sonst `PENDING`
                if let Some(rects) = rects {
                    for (i, p) in raw.pixels.iter_mut().enumerate() {
                        let (x, y) = (i as u32 % ij.width, i as u32 / ij.width);
                        let inside = rects
                            .iter()
                            .any(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]);
                        if !inside {
                            *p = RawPixel {
                                flags: flags::PENDING,
                                ..Default::default()
                            };
                        }
                    }
                }
                let aux = (stripe_aux && ij.coloring.stripe.raw_params().is_some()).then(|| {
                    raw.pixels
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let (x, y) = (i as u32 % ij.width, i as u32 / ij.width);
                            let (dx, dy) = ij.location.pixel_offset(x as f64, y as f64, ij.width, ij.height).to_f64();
                            let v = if p.flags & flags::ESCAPED != 0 { ((dx * 7.0e3 + dy * 3.0e3).sin() * 0.5 + 0.5) as f32 } else { 0.0 };
                            fz_core::RawAux { stripe: v, extra: 0.0 }
                        })
                        .collect::<Vec<_>>()
                });
                let res = ImageResult {
                    width: ij.width,
                    height: ij.height,
                    raw: Some(raw),
                    aux,
                    render_ms: 1.0,
                    ..Default::default()
                };
                let _ = tx.send(JobEvent::Finished(Box::new(res)));
            }
            if let Some(n) = cancel_after_frames
                && job.progress().frames_done >= n
            {
                job.cancel();
            }
            if let Some(r) = job.take_result() {
                return r;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn settings(dir: &std::path::Path) -> VideoSettings {
        let mut end =
            Location::from_decimal(FormulaId::Mandelbrot, "-0.743643887", "0.131825904", 12.0)
                .unwrap();
        end.max_iter = 800;
        let mut s = VideoSettings::new(end, Coloring::default(), dir.to_path_buf());
        s.width = 96;
        s.height = 56;
        s.fps = 10;
        s.duration_s = 2.0;
        s.output = OutputKind::PngSequence;
        s.quality = Quality::Good;
        s.color_mode = ColorMode::Uniform;
        s.threads = 2;
        s
    }

    #[test]
    fn small_png_video_end_to_end() {
        let dir = std::env::temp_dir().join(format!("fz-video-job-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = settings(&dir);
        let mut job = VideoJob::start(s).unwrap();
        let out = serve(&mut job, 0, None).unwrap();
        assert_eq!(out.kind, OutputKind::PngSequence);
        assert_eq!(out.frames, 20);
        let n = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
            .count();
        assert_eq!(n, 20);
        assert!(dir.join("LIESMICH.txt").is_file());
        assert_eq!(out.timings.keyframes, 13);
        let p = job.progress();
        assert_eq!(p.phase, VideoPhase::Done);
        assert_eq!(p.keyframes_done, 13);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_removes_partial_output() {
        let dir = std::env::temp_dir().join(format!("fz-video-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = settings(&dir);
        s.duration_s = 6.0;
        let mut job = VideoJob::start(s).unwrap();
        let t0 = Instant::now();
        let r = serve(&mut job, 1, Some(5));
        assert_eq!(r.unwrap_err(), CANCELLED);
        assert_eq!(job.progress().phase, VideoPhase::Cancelled);
        assert!(!dir.exists(), "angefangene PNG-Folge wurde nicht gelöscht");
        assert!(t0.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn engine_failure_is_reported_in_german() {
        let dir = std::env::temp_dir().join(format!("fz-video-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut job = VideoJob::start(settings(&dir)).unwrap();
        let r = loop {
            while let Some(req) = job.next_request() {
                let (tx, rx) = unbounded();
                req.answer(rx, || {});
                let _ = tx.send(JobEvent::Failed("GPU verloren".into()));
            }
            if let Some(r) = job.take_result() {
                break r;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        let e = r.unwrap_err();
        assert!(
            e.contains("Farbvorschau konnte nicht berechnet werden: GPU verloren"),
            "{e}"
        );
        assert!(!dir.exists());
    }

    #[test]
    fn prepass_sizes() {
        assert_eq!(prepass_size(28), (256, 144));
        let (w, h) = prepass_size(333);
        assert!(w * h * 333 <= 4_100_000 && h >= 36, "{w}×{h}");
        assert_eq!(h % 2, 0);
    }

    /// Liest alle Bilder einer PNG-Folge (RGBA8) in Abspielreihenfolge.
    fn read_frames(dir: &std::path::Path) -> Vec<Vec<u8>> {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "png"))
            .collect();
        files.sort();
        files
            .iter()
            .map(|p| {
                let dec =
                    png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).unwrap()));
                let mut r = dec.read_info().unwrap();
                let mut buf = vec![0u8; r.output_buffer_size().unwrap()];
                let info = r.next_frame(&mut buf).unwrap();
                buf.truncate(info.buffer_size());
                buf
            })
            .collect()
    }

    fn run_png(name: &str, f: impl FnOnce(&mut VideoSettings)) -> Vec<Vec<u8>> {
        let dir = std::env::temp_dir().join(format!("fz-video-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = settings(&dir);
        f(&mut s);
        let mut job = VideoJob::start(s).unwrap();
        serve(&mut job, 0, None).unwrap();
        let frames = read_frames(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        frames
    }

    /// V2-QA: Stripe-Färbung wirkt auch im Video (Zusatzkanal der Schlüsselbilder, auch in den
    /// Zwischenringen und bei Färbung je Videobild), und ohne Zusatzkanal bleibt das Video wie bisher.
    #[test]
    fn stripe_channel_reaches_the_video_frames() {
        let run = |name: &str, aux: bool, per_frame: bool| {
            let dir = std::env::temp_dir().join(format!("fz-video-stripe-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let mut s = settings(&dir);
            s.coloring.stripe.enabled = true;
            s.coloring.stripe.weight = 1.0;
            if per_frame {
                s.color_animation = Some(0.05);
            }
            let mut job = VideoJob::start(s).unwrap();
            serve_with(&mut job, 0, None, aux).unwrap();
            let frames = read_frames(&dir);
            let _ = std::fs::remove_dir_all(&dir);
            frames
        };
        for per_frame in [false, true] {
            let with = run(&format!("mit{per_frame}"), true, per_frame);
            let without = run(&format!("ohne{per_frame}"), false, per_frame);
            assert_eq!(with.len(), without.len());
            let differ = with.iter().zip(&without).filter(|(a, b)| a != b).count();
            assert!(differ * 10 >= with.len() * 9, "Stripe wirkt nur in {differ} von {} Videobildern (je Videobild: {per_frame})", with.len());
        }
        // Ohne Stripe in der Färbung liefert die Quelle keinen Zusatzkanal: Video wie bisher
        let plain = run_png("stripe-aus", |_| {});
        let dir = std::env::temp_dir().join(format!("fz-video-stripe-aus2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut job = VideoJob::start(settings(&dir)).unwrap();
        serve_with(&mut job, 0, None, true).unwrap();
        assert!(read_frames(&dir) == plain);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reverse_is_the_forward_video_backwards() {
        let fwd = run_png("vorwaerts", |_| {});
        let rev = run_png("rueckwaerts", |s| s.reverse = true);
        assert_eq!(fwd.len(), 20);
        assert_eq!(rev.len(), fwd.len());
        let n = fwd.len();
        for i in 0..n {
            assert!(
                fwd[i] == rev[n - 1 - i],
                "Bild {i} vorwärts ≠ Bild {} rückwärts",
                n - 1 - i
            );
        }
        assert!(fwd[0] != fwd[n - 1]);
    }

    #[test]
    fn color_animation_is_frame_exact_and_deterministic() {
        let still = run_png("ruhig", |_| {});
        let anim = run_png("anim", |s| s.color_animation = Some(0.25));
        let again = run_png("anim2", |s| s.color_animation = Some(0.25));
        assert_eq!(anim.len(), still.len());
        // Bild 0 hat die Ausgangsphase: gleich wie ohne Animation
        assert!(anim[0] == still[0], "Bild 0 weicht ab");
        // Danach wandern die Farben (bei 10 Bildern/s: 0,025 je Bild)
        assert!(anim[5] != still[5]);
        assert_eq!(anim, again, "nicht deterministisch");
        // Rückwärts: Bild n hat die Phase von Bild n, gezeigt wird die Hinfahrt rückwärts
        let rev = run_png("anim-rueck", |s| {
            s.color_animation = Some(0.25);
            s.reverse = true;
        });
        let still_rev = run_png("ruhig-rueck", |s| s.reverse = true);
        assert!(rev[0] == still_rev[0]);
        assert!(rev[7] != still_rev[7]);
        // Eine volle Umdrehung der Phase (Geschwindigkeit 10/s bei 10 Bildern/s = 1 je Bild) ist ruhig
        let full = run_png("anim-voll", |s| s.color_animation = Some(10.0));
        for (i, (a, b)) in full.iter().zip(&still).enumerate() {
            let diff = a
                .iter()
                .zip(b.iter())
                .filter(|(x, y)| x.abs_diff(**y) > 2)
                .count();
            assert!(diff * 1000 < a.len(), "Bild {i}: {diff} abweichende Werte");
        }
    }

    /// Ring-Schlüsselbilder (P5-4): Videobilder sind bitgleich zu Videos mit ganzen Schlüsselbildern,
    /// außer dort, wo das innere Schlüsselbild seine gefüllten Zwischenringe zeigt; vorwärts und
    /// rückwärts. Dort weichen sie nur durch die versetzte Abtastung ab.
    #[test]
    fn ring_keyframes_match_full_keyframes_outside_the_filled_rings() {
        let size = |s: &mut VideoSettings| {
            s.width = 160;
            s.height = 90;
        };
        let full = run_png("ring-aus", |s| {
            size(s);
            s.ring_keyframes = false;
        });
        let ring = run_png("ring-an", |s| {
            size(s);
            s.ring_levels = Some(2);
        });
        let ring_rev = run_png("ring-rueck", |s| {
            size(s);
            s.ring_levels = Some(2);
            s.reverse = true;
        });
        assert_eq!(ring.len(), full.len());
        let n = ring.len();
        for i in 0..n {
            assert!(ring[i] == ring_rev[n - 1 - i], "rückwärts: Bild {i} weicht ab");
        }
        let mut s = settings(std::path::Path::new("x"));
        size(&mut s);
        let plan = s.validate().unwrap();
        let k = plan.keyframe_count();
        let (kw, kh) = s.keyframe_size();
        let (w, h) = (s.width, s.height);
        let hole = Ring::new(kw, kh, 2, false).unwrap().rects[0];
        let (mut se, mut cnt, mut changed) = (0.0f64, 0usize, 0usize);
        for (i, (a, b)) in full.iter().zip(&ring).enumerate() {
            let (j, f) = plan.segment(plan.frame_zoom(i as u32));
            // Gefüllte Zwischenringe hat nur ein inneres Bild, das nicht das Ziel ist
            let allowed = (j + 2 < k).then(|| {
                let r_i = 2.0 * kh as f64 / h as f64 * (-f).exp2();
                let vx = |x: u32| w as f64 / 2.0 + (x as f64 - kw as f64 / 2.0) / r_i;
                let vy = |y: u32| h as f64 / 2.0 + (y as f64 - kh as f64 / 2.0) / r_i;
                (vx(hole[0]) - 3.0, vx(hole[1]) + 3.0, vy(hole[2]) - 3.0, vy(hole[3]) + 3.0)
            });
            // PNG-Folge: RGB (3 Kanäle)
            let ch = a.len() / (w * h) as usize;
            for (p, (ca, cb)) in a.chunks(ch).zip(b.chunks(ch)).enumerate() {
                let d: f64 = (0..3).map(|c| (ca[c] as f64 - cb[c] as f64).powi(2)).sum();
                se += d;
                cnt += 3;
                if d == 0.0 {
                    continue;
                }
                changed += 1;
                let (x, y) = ((p as u32 % w) as f64 + 0.5, (p as u32 / w) as f64 + 0.5);
                let ok = allowed.is_some_and(|(x0, x1, y0, y1)| x >= x0 && x <= x1 && y >= y0 && y <= y1);
                assert!(ok, "Bild {i} (Schlüsselbild {j}, f = {f:.2}): Pixel ({x}, {y}) weicht außerhalb der Zwischenringe ab");
            }
        }
        let psnr = 10.0 * (255.0f64 * 255.0 / (se / cnt as f64).max(1e-12)).log10();
        eprintln!("Ring-Schlüsselbilder: {changed} von {} Pixeln abweichend, PSNR {psnr:.1} dB", cnt / 3);
        assert!(changed > 0);
        assert!(psnr > 30.0, "PSNR {psnr:.1} dB");
    }

    #[test]
    fn small_even_sizes_are_valid() {
        let dir = std::env::temp_dir().join("fz-video-even");
        let mut s = settings(&dir);
        s.width = 426;
        s.height = 240;
        assert!(s.validate().is_ok());
        s.width = 427;
        assert!(s.validate().is_err());
        s.width = 854;
        s.height = 480;
        assert!(s.validate().is_ok());
    }

    #[test]
    fn shallow_keyframes_get_fewer_iterations() {
        let dir = std::env::temp_dir().join("fz-video-iter");
        let mut s = settings(&dir);
        s.end.max_iter = 1_000_000;
        s.end.zoom_log2 = 300.0;
        let plan = s.validate().unwrap();
        let (pre, kf) = base_iterations(&s, &plan);
        assert_eq!(*kf.last().unwrap(), 1_000_000);
        assert!(kf[0] < 2_000, "{}", kf[0]);
        assert!(pre.iter().zip(&kf).all(|(p, k)| p >= k));
        // Newton: keine Absenkung
        s.end.formula = fz_core::FormulaId::Newton3;
        let (_, kf) = base_iterations(&s, &plan);
        assert!(kf.iter().all(|&v| v == 1_000_000));
    }
}
