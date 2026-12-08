//! Der Rechenthread der Engine: Befehle, Auftragsschleife, GPU/CPU-Wahl, Geräteverlust.
//!
//! Die Schleife arbeitet in kleinen Schritten (ein GPU-Submit bzw. ein CPU-Zeilenband) und
//! prüft dazwischen auf neue Befehle. Die interaktive Ansicht geht immer vor, dann Vorschaubilder,
//! dann Hintergrundaufträge (engine.md §4). Referenzorbits laufen in eigenen Threads
//! (`refs.rs`), GPU-Kernel werden in einem eigenen Thread übersetzt (`compile.rs`).
//!
//! **Abbruch der Ansicht:** `set_view` setzt unter `Shared::ctl` das Abbruch-Flag der laufenden
//! CPU-Rechnung und sendet den Befehl. Der Thread installiert das Flag einer neuen Ansicht unter
//! derselben Sperre und nur, wenn keine neuere Ansicht angefordert ist. So geht kein Abbruch
//! verloren.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use fz_color::Coloring;
use fz_core::{Location, RawImage, RawPixel};
use fz_gpu::{GpuContext, GpuError, GpuRenderer, KernelKey};
use fz_i18n::{tr, trf};
use parking_lot::Mutex;

use crate::compile::Compiler;
use crate::display::Display;
use crate::jobs::JobRun;
use crate::refs::{RefCache, RefEntry, RefTask};
use crate::view::{LastView, ViewTask};
use crate::{
    ComputePreference, DisplayImage, EngineSettings, EngineStatus, ImageJob, JobEvent, JobHandle,
    MinibrotHandle, ViewRequest, ViewTimings,
};

/// Wie oft eine Ansicht oder ein Bildauftrag nach einem vorübergehenden GPU-Fehler erneut auf der GPU
/// rechnet, bevor er auf die CPU ausweicht.
pub(crate) const GPU_RETRIES: u32 = 6;

/// Zählt einen vorübergehenden GPU-Fehler. Fehler kommen beim Ändern der Fenstergröße in Schüben;
/// Fehler innerhalb von 500 ms nach dem vorigen zählen deshalb nicht neu. [`GpuError::Busy`]
/// (Ergebnis kam nicht rechtzeitig, kein Geräteproblem) zählt nur ein Viertel. Rückgabe: Jetzt auf
/// die CPU ausweichen?
pub(crate) fn count_gpu_error(
    retries: &mut u32,
    last: &mut Option<Instant>,
    lost: bool,
    e: &GpuError,
) -> bool {
    let now = Instant::now();
    if last.is_none_or(|t| now.duration_since(t) > Duration::from_millis(500)) {
        *retries += if e.is_transient() { 1 } else { 4 };
    }
    *last = Some(now);
    lost || *retries > 4 * GPU_RETRIES
}

pub(crate) enum Cmd {
    View(ViewRequest, u64),
    Coloring(Coloring),
    Settings(EngineSettings),
    Job(
        Box<(ImageJob, crate::ImageJobOptions)>,
        Sender<JobEvent>,
        Arc<AtomicBool>,
        u64,
    ),
    CancelJobs,
    RefDone(u64, Result<RefEntry, String>),
    KernelReady(KernelKey),
    ClearCaches,
    TileSize(u32),
    Shutdown,
}

/// Zwischen Oberfläche und Rechenthread geteilter Zustand.
pub(crate) struct Shared {
    pub status: Mutex<EngineStatus>,
    pub display: Mutex<Option<DisplayImage>>,
    pub last_raw: Mutex<Option<Arc<RawImage>>>,
    /// Abbruch-Flag der laufenden interaktiven CPU-Rechnung.
    pub ctl: Mutex<Arc<AtomicBool>>,
    /// Zuletzt angeforderte Ansicht.
    pub view_gen: AtomicU64,
    pub timings: Mutex<Option<ViewTimings>>,
    /// Fund der Referenzwahl der aktuellen Ansicht (Live-Hinweise, Entdecken V2; `navigate.rs`).
    pub finding: Mutex<Option<crate::ViewFinding>>,
    pub compiler: Mutex<Option<Arc<Compiler>>>,
}

/// Einreichen von Bildaufträgen (auch aus anderen Threads, siehe [`crate::JobSubmitter`]).
#[derive(Clone)]
pub(crate) struct Submitter {
    tx: Sender<Cmd>,
    job_id: Arc<AtomicU64>,
}

impl Submitter {
    pub fn submit(&self, job: ImageJob, opts: crate::ImageJobOptions) -> JobHandle {
        let (etx, erx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let id = self.job_id.fetch_add(1, Ordering::SeqCst) + 1;
        // Ist die Engine schon beendet, geht der Befehl samt Sender verloren: Der Empfänger meldet
        // dann „getrennt“, der Auftraggeber bricht ab.
        let _ = self
            .tx
            .send(Cmd::Job(Box::new((job, opts)), etx, cancel.clone(), id));
        JobHandle {
            id,
            events: erx,
            cancel,
        }
    }
}

/// Vorderseite (Methoden der öffentlichen [`crate::Engine`]).
pub(crate) struct EngineImpl {
    tx: Sender<Cmd>,
    shared: Arc<Shared>,
    sub: Submitter,
    worker: Mutex<Option<JoinHandle<()>>>,
    ctx: GpuContext,
}

impl EngineImpl {
    pub fn new(gpu: GpuContext, settings: EngineSettings) -> EngineImpl {
        let (tx, rx) = unbounded();
        let shared = Arc::new(Shared {
            status: Mutex::new(EngineStatus {
                message: tr("Start").into(),
                ..Default::default()
            }),
            display: Mutex::new(None),
            last_raw: Mutex::new(None),
            ctl: Mutex::new(Arc::new(AtomicBool::new(false))),
            view_gen: AtomicU64::new(0),
            timings: Mutex::new(None),
            finding: Mutex::new(None),
            compiler: Mutex::new(None),
        });
        let sh = shared.clone();
        let tx2 = tx.clone();
        let ctx = gpu.clone();
        // P5-2: Threadzahlen des Referenzorbits einmal im Hintergrund kalibrieren (≈ 0,2 s), damit der
        // erste tiefe Orbit nicht selbst kalibriert. Kurz warten: der Programmstart soll ruhig sein.
        if std::env::var("FZ_ORBIT_WARMUP").as_deref() != Ok("0") {
            let _ = std::thread::Builder::new().name("fz-orbit-warmup".into()).spawn(|| {
                std::thread::sleep(Duration::from_millis(1500));
                fz_num::warm_up_threads(&[16, 24, 40, 64, 100, 160, 250, 400, 520]);
            });
        }
        let worker = std::thread::Builder::new()
            .name("fz-engine".into())
            .spawn(move || Worker::new(gpu, settings, rx, tx2, sh).run())
            .expect("Engine-Thread");
        EngineImpl {
            sub: Submitter {
                tx: tx.clone(),
                job_id: Arc::new(AtomicU64::new(0)),
            },
            tx,
            shared,
            worker: Mutex::new(Some(worker)),
            ctx,
        }
    }

    pub fn set_view(&self, req: ViewRequest) -> u64 {
        let ctl = self.shared.ctl.lock();
        let g = self.shared.view_gen.fetch_add(1, Ordering::SeqCst) + 1;
        ctl.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Cmd::View(req, g));
        drop(ctl);
        g
    }
    pub fn set_coloring(&self, c: Coloring) {
        let _ = self.tx.send(Cmd::Coloring(c));
    }
    pub fn set_settings(&self, s: EngineSettings) {
        let ctl = self.shared.ctl.lock();
        ctl.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Cmd::Settings(s));
    }
    pub fn status(&self) -> EngineStatus {
        self.shared.status.lock().clone()
    }
    pub fn display(&self) -> Option<DisplayImage> {
        self.shared.display.lock().clone()
    }
    pub fn pick(&self, x: u32, y: u32) -> Option<RawPixel> {
        let r = self.shared.last_raw.lock();
        let r = r.as_ref()?;
        (x < r.width && y < r.height).then(|| r.get(x, y))
    }
    pub fn last_raw(&self) -> Option<Arc<RawImage>> {
        self.shared.last_raw.lock().clone()
    }
    pub fn submit_image(&self, job: ImageJob, opts: crate::ImageJobOptions) -> JobHandle {
        self.sub.submit(job, opts)
    }
    pub fn submitter(&self) -> Submitter {
        self.sub.clone()
    }
    pub fn cancel_all_jobs(&self) {
        let _ = self.tx.send(Cmd::CancelJobs);
    }
    pub fn find_minibrot(&self, location: Location, width: u32, height: u32) -> MinibrotHandle {
        crate::navigate::spawn_minibrot(location, width, height)
    }
    pub fn view_finding(&self) -> Option<crate::ViewFinding> {
        self.shared.finding.lock().clone()
    }
    pub fn last_view_timings(&self) -> Option<ViewTimings> {
        self.shared.timings.lock().clone()
    }
    pub fn clear_caches(&self) {
        let _ = self.tx.send(Cmd::ClearCaches);
    }
    pub fn set_export_tile_size(&self, px: u32) {
        let _ = self.tx.send(Cmd::TileSize(px));
    }
    /// Wartet, bis die GPU-Kernel für einen Ort übersetzt sind (Messungen, Tests).
    pub fn warm_up(&self, loc: &Location, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        loop {
            let c = self.shared.compiler.lock().clone();
            if let Some(c) = c {
                let keys = crate::compile::keys_for(loc);
                return c.wait_ready(&keys, end.saturating_duration_since(Instant::now()));
            }
            let st = self.status();
            if st.error.is_some() && st.backend.starts_with("CPU") {
                return false;
            }
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    pub fn context(&self) -> &GpuContext {
        &self.ctx
    }
    pub fn shutdown(&self) {
        {
            let ctl = self.shared.ctl.lock();
            ctl.store(true, Ordering::SeqCst);
            let _ = self.tx.send(Cmd::Shutdown);
        }
        if let Some(h) = self.worker.lock().take() {
            let _ = h.join();
        }
    }
}

impl Drop for EngineImpl {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Iterationsschätzung aus der vorigen Ansicht (Leiter, engine.md §2.4).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hint {
    pub formula: fz_core::FormulaId,
    pub zoom_log2: f64,
    pub iters: f64,
    /// Anteil der Innenpixel (Automatik der Innenerkennung, P5 §1.6).
    pub interior: f32,
}

/// P5 §1.6: Innenerkennung ab dieser Iterationszahl immer ein (Automatik).
pub(crate) const INTERIOR_AUTO_MAX_ITER: u64 = 50_000;
/// P5 §1.6: Ein Minibrot-Kern als Referenz schaltet die Erkennung ein, wenn das Minibrot mindestens
/// `2^-INTERIOR_AUTO_NUCLEUS_LOG2` der halben Bilddiagonale groß ist.
pub(crate) const INTERIOR_AUTO_NUCLEUS_LOG2: f64 = 5.0;
/// Wie [`INTERIOR_AUTO_NUCLEUS_LOG2`] für die CPU: Kern mindestens ¼ der halben Bilddiagonale (V2-QA).
pub(crate) const INTERIOR_AUTO_NUCLEUS_LOG2_CPU: f64 = 2.0;
/// P5 §1.6: Gibt es eine vorige Ansicht derselben Formel in der Nähe (Zoom ±2²⁴), entscheidet ihr
/// Anteil nicht entkommener Pixel: ein ab diesem Anteil. Darunter kostet die Erkennung mehr, als sie
/// spart (Messung `docs/messungen/v2-bench.md`: +9–10 % GPU-Zeit bei 0,3–0,5 % Innenpixeln, −64 % bei
/// 93 %; Gleichstand bei etwa 3 %).
pub(crate) const INTERIOR_AUTO_FRACTION: f32 = 0.02;

pub(crate) struct Worker {
    pub ctx: GpuContext,
    pub gpu: Option<GpuRenderer>,
    pub compiler: Option<Arc<Compiler>>,
    /// Bleibender Fehlertext (GPU verloren/unbrauchbar).
    pub gpu_error: Option<String>,
    pub lost: bool,
    pub integrated: bool,
    pub settings: EngineSettings,
    pub pool: rayon::ThreadPool,
    /// P5-2: kleinerer Pool, solange ein Referenzorbit mit mehreren Threads läuft (logische
    /// Prozessoren − Orbit-Threads; keine Überbuchung, `docs/messungen/p5-referenz-threads.md`).
    pub pool_lean: rayon::ThreadPool,
    pub rx: Receiver<Cmd>,
    pub tx: Sender<Cmd>,
    pub shared: Arc<Shared>,
    pub coloring: Coloring,
    pub display: Display,
    pub view: Option<ViewTask>,
    pub last: Option<LastView>,
    pub cache: RefCache,
    pub tasks: Vec<RefTask>,
    pub finished_refs: HashMap<u64, Result<Arc<RefEntry>, String>>,
    pub next_task: u64,
    pub jobs: Vec<JobRun>,
    pub hint: Option<Hint>,
    pub tile_px: u32,
    pub inbox: VecDeque<Cmd>,
    pub shutdown: bool,
    /// Aktuelle Ansicht (für den Neustart nach einem Absturz) und Zahl der Abstürze.
    pub current_view: Option<(ViewRequest, u64)>,
    pub panics: u32,
    /// Guthaben der Bildaufträge (ms), solange die Ansicht rechnet: Mindestanteil
    /// [`JOB_SHARE`] (siehe [`Worker::run`]).
    pub job_credit_ms: f64,
    /// Referenzen laufender Bildaufträge (Video, Export): Sie bleiben erhalten, auch wenn die
    /// Ansicht beim Erkunden viele neue Referenzen in den allgemeinen Zwischenspeicher legt.
    pub job_refs: Vec<Arc<RefEntry>>,
    /// Seit wann keine Bildaufträge mehr da sind (dann werden `job_refs` freigegeben).
    pub jobs_idle_since: Option<Instant>,
}

/// Mindestanteil der Rechenzeit für Bildaufträge, solange die Ansicht rechnet (Video, Export und
/// Vorschaubilder kommen so auch beim Dauer-Zoomen stetig voran; die Ansicht behält ¾).
pub(crate) const JOB_SHARE: f64 = 0.25;
/// Höchstes Guthaben der Aufträge (ms): kein Nachholen großer Rückstände auf Kosten der Ansicht.
const JOB_CREDIT_MAX_MS: f64 = 60.0;
/// Höchstens so viele Referenzen von Bildaufträgen festhalten.
const JOB_REFS_MAX: usize = 2;
/// So lange ohne Bildaufträge, dann die festgehaltenen Referenzen freigeben.
const JOB_REFS_KEEP: Duration = Duration::from_secs(20);

pub(crate) fn make_pool(threads: usize) -> rayon::ThreadPool {
    // Keine Obergrenze außer der Plausibilität (Roadmap V2, N7): so viele Threads wie eingestellt.
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads.clamp(1, 4096))
        .thread_name(|i| format!("fz-cpu-{i}"))
        .start_handler(|_| crate::lower_thread_priority())
        .build()
        .expect("Threadpool")
}

/// P5-2: Threads des CPU-Pools, solange ein Orbit rechnet: höchstens logische Prozessoren minus
/// Orbit-Budget (physische Kerne − 1), mindestens 1.
fn lean_threads(cpu_threads: usize) -> usize {
    let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    cpu_threads.min(logical.saturating_sub(fz_num::orbit_thread_budget())).max(1)
}

impl Worker {
    /// CPU-Pool für Pixel: der kleinere, solange eine Referenzrechnung läuft (P5-2).
    pub fn cpu_pool(&self) -> &rayon::ThreadPool {
        if self.tasks.is_empty() { &self.pool } else { &self.pool_lean }
    }

    fn new(
        ctx: GpuContext,
        settings: EngineSettings,
        rx: Receiver<Cmd>,
        tx: Sender<Cmd>,
        shared: Arc<Shared>,
    ) -> Worker {
        let pool = make_pool(settings.cpu_threads);
        let pool_lean = make_pool(lean_threads(settings.cpu_threads));
        let integrated = ctx.adapter_info.device_type == wgpu::DeviceType::IntegratedGpu;
        Worker {
            ctx,
            gpu: None,
            compiler: None,
            gpu_error: None,
            lost: false,
            integrated,
            settings,
            pool,
            pool_lean,
            rx,
            tx,
            shared,
            coloring: Coloring::default(),
            display: Display::new(),
            view: None,
            last: None,
            cache: RefCache::default(),
            tasks: Vec::new(),
            finished_refs: HashMap::new(),
            next_task: 0,
            jobs: Vec::new(),
            hint: None,
            tile_px: 1024,
            inbox: VecDeque::new(),
            shutdown: false,
            current_view: None,
            panics: 0,
            job_credit_ms: 0.0,
            job_refs: Vec::new(),
            jobs_idle_since: None,
        }
    }

    /// Referenz eines Bildauftrags festhalten (siehe `job_refs`).
    pub fn pin_job_ref(&mut self, e: &Arc<RefEntry>) {
        if let Some(i) = self.job_refs.iter().position(|x| Arc::ptr_eq(x, e)) {
            let x = self.job_refs.remove(i);
            self.job_refs.insert(0, x);
            return;
        }
        self.job_refs.insert(0, e.clone());
        self.job_refs.truncate(JOB_REFS_MAX);
    }

    /// Passende festgehaltene Referenz eines Bildauftrags (jüngste zuerst). `frame` mit dem
    /// Arbeitsort (`refs::DeepView::work`).
    pub fn find_job_ref(&self, frame: &fz_core::FrameSpec) -> Option<Arc<RefEntry>> {
        self.job_refs.iter().find(|e| e.usable(frame)).cloned()
    }

    /// GPU-Kern starten (Selbsttest, Übersetzungs-Thread). Fehler → CPU.
    pub fn init_gpu(&mut self) {
        if self.gpu.is_some() || self.lost || self.settings.compute == ComputePreference::CpuOnly {
            return;
        }
        let t0 = Instant::now();
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| GpuRenderer::new(&self.ctx)))
        {
            Ok(Ok(r)) => {
                log::info!(
                    "GPU-Kern bereit auf {} ({:.0} ms)",
                    self.ctx.describe(),
                    t0.elapsed().as_secs_f64() * 1e3
                );
                let tx = self.tx.clone();
                let c = Compiler::start(r.clone(), move |k| {
                    let _ = tx.send(Cmd::KernelReady(k));
                });
                *self.shared.compiler.lock() = Some(c.clone());
                self.compiler = Some(c);
                self.gpu = Some(r);
            }
            Ok(Err(e)) => {
                log::error!("GPU-Kern nicht nutzbar: {e}");
                self.gpu_error = Some(trf!(
                    "GPU nicht nutzbar ({}) – es wird auf der CPU gerechnet.",
                    e
                ));
                if matches!(e, GpuError::DeviceLost(_)) {
                    self.lost = true;
                }
            }
            Err(_) => {
                log::error!("GPU-Kern: Absturz beim Start");
                self.gpu_error = Some(
                    tr("GPU nicht nutzbar (Absturz beim Start) – es wird auf der CPU gerechnet.")
                        .into(),
                );
                self.lost = true;
            }
        }
    }

    /// Innenerkennung für ein Deep-Bild (P5 §1.6, [`crate::InteriorDetection`]): Ein/Aus nach der
    /// Einstellung; Automatik: ein bei einem im Bild großen Minibrot-Kern als Referenz; sonst nach der
    /// vorigen Ansicht derselben Formel (Zoom ±2²⁴, ab 2 % Innenpixeln); ohne sie, wenn die Referenz
    /// nicht entkommen ist (Periode, `max_iter`, Ball-Stopp oder Zyklus-Schleife; kein winziger Kern)
    /// oder `max_iter ≥ 50.000`. Julia-Modus: nur, wenn der kritische Orbit gegen einen Zyklus
    /// läuft (sonst gibt es kein Inneres, und Pixel nahe dem kritischen Punkt wären falsch-positiv).
    /// Nur Formeln K1/K2 (nicht der allgemeine Weg K4/K5).
    pub fn interior_for(&self, entry: Option<&Arc<RefEntry>>, loc: &Location, deep: Option<&crate::refs::DeepView>) -> bool {
        let (Some(e), Some(d)) = (entry, deep) else { return false };
        if e.r.generic.is_some() || !fz_core::hp::family(d.plan.formula).is_some() {
            return false;
        }
        match self.settings.interior_detection {
            crate::InteriorDetection::Off => return false,
            crate::InteriorDetection::On => return true,
            crate::InteriorDetection::Auto => {}
        }
        if d.plan.is_julia() && !e.critical_attracted() {
            return false;
        }
        // Minibrot-Kern als Referenz, das Minibrot ist im Bild groß: immer ein
        // Auf der CPU kostet die Erkennung je Iteration viel mehr als auf der GPU (V2-QA): dort nur bei
        // einem Minibrot, das wirklich einen Teil des Bildes füllt.
        let gpu = self.gpu_on().is_some();
        let nucleus_log2 = if gpu { INTERIOR_AUTO_NUCLEUS_LOG2 } else { INTERIOR_AUTO_NUCLEUS_LOG2_CPU };
        let (nucleus, big_nucleus) = match e.r.kind {
            fz_core::reference::RefKind::Nucleus { size, .. } => {
                let half = fz_core::FrameSpec::new(&d.work, 1280, 720).half_diagonal().log2_abs();
                (true, size.log2_abs() >= half - nucleus_log2)
            }
            _ => (false, false),
        };
        if big_nucleus {
            return true;
        }
        // Vorige Ansicht in der Nähe: ihr Anteil nicht entkommener Pixel entscheidet (gilt auch, wenn
        // sie ohne Erkennung gerechnet wurde)
        if let Some(on) = self.interior_hint(loc) {
            return on;
        }
        // Sonst: Referenz nicht entkommen (Innenflächen wahrscheinlich; ein im Bild winziger Kern
        // zählt nicht, Messung s1e12) oder viele Iterationen (nur GPU, dort kostet die Erkennung ≈ 8 %).
        // Auf der CPU kostet sie bis 70 % mehr Rechenzeit, wenn kaum Innenpixel im Bild sind (V2-QA,
        // Leistungstest m1e97: 10,7 s statt 6,2 s): dort gilt die nicht entkommene Referenz nur bei wenigen
        // Iterationen (flache Ansichten mit großen Innenflächen, Gesamtansicht 0,39 → 0,22 s); sonst
        // entscheidet die vorige Ansicht (≥ 2 % Innenpixel schalten sie für die nächste ein).
        let open_ref = !nucleus && e.r.orbit.escaped_at.is_none();
        if gpu {
            open_ref || loc.max_iter >= INTERIOR_AUTO_MAX_ITER
        } else {
            open_ref && loc.max_iter < INTERIOR_AUTO_MAX_ITER
        }
    }

    /// Automatik der Innenerkennung aus der vorigen Ansicht derselben Formel in der Nähe (Zoom ±2²⁴):
    /// ein ab [`INTERIOR_AUTO_FRACTION`] nicht entkommener Pixel; `None` ohne passende Ansicht.
    pub fn interior_hint(&self, loc: &Location) -> Option<bool> {
        self.hint
            .as_ref()
            .filter(|h| h.formula == loc.formula && (h.zoom_log2 - loc.zoom_log2).abs() <= 24.0)
            .map(|h| h.interior >= INTERIOR_AUTO_FRACTION)
    }

    /// Stripe-Färbung (P5 §5): Rechenparameter des Zusatzkanals, falls die Färbung ihn braucht und
    /// der Weg ihn liefert (Deep-Weg der Formeln K1/K2; nicht der allgemeine Weg K4–K7 und nicht der
    /// Standard-Weg).
    pub fn stripe_for(&self, coloring: &Coloring, deep: Option<&crate::refs::DeepView>, entry: Option<&Arc<RefEntry>>) -> Option<fz_core::stripe::StripeParams> {
        let (s, k) = coloring.stripe.raw_params()?;
        let d = deep?;
        if entry.is_some_and(|e| e.r.generic.is_some()) || fz_core::hp::family(d.plan.formula).is_none() {
            return None;
        }
        Some(fz_core::stripe::StripeParams { density: s, alpha_log2: k })
    }

    /// GPU für Pixelrechnung verfügbar?
    pub fn gpu_on(&self) -> Option<&GpuRenderer> {
        if self.settings.compute == ComputePreference::CpuOnly || self.lost {
            return None;
        }
        self.gpu.as_ref().filter(|r| !r.is_lost())
    }

    pub fn backend_gpu(&self) -> String {
        format!("GPU: {}", self.ctx.describe())
    }

    pub fn backend_cpu(&self) -> String {
        trf!("CPU ({} Threads)", self.settings.cpu_threads.max(1))
    }

    /// Zielzeit pro Submit beim Bedienen (ADR 002: 16 ms, iGPU 8 ms).
    pub fn view_target_ms(&self) -> f32 {
        let t = if self.settings.interactive_submit_ms.is_finite() {
            self.settings.interactive_submit_ms
        } else {
            16.0
        };
        let t = t.clamp(4.0, 100.0);
        if self.integrated { t.min(8.0) } else { t }
    }

    /// Zielzeit für Bildaufträge (ADR 002: 33–100 ms; iGPU wie beim Bedienen).
    pub fn job_target_ms(&self, thumbnail: bool) -> f32 {
        let v = self.view_target_ms();
        if thumbnail || self.integrated {
            v
        } else {
            (2.0 * v).clamp(v, 33.0)
        }
    }

    /// GPU-Fehler auswerten: Geräteverlust → dauerhaft CPU (keine Wiederholung). Andere Fehler sind oft
    /// vorübergehend (z. B. `map_async`, während die Oberfläche beim Ändern der Fenstergröße die Surface
    /// neu einrichtet): Ansicht bzw. Auftrag versuchen es bis zu [`GPU_RETRIES`]-mal erneut auf der GPU,
    /// erst dann rechnen sie auf der CPU (4K in der Tiefe wäre dort minutenlang).
    pub fn on_gpu_error(&mut self, e: &GpuError) {
        let lost =
            matches!(e, GpuError::DeviceLost(_)) || self.gpu.as_ref().is_some_and(|r| r.is_lost());
        if lost && !self.lost {
            log::error!("GPU verloren: {e} – weiter auf der CPU");
            self.lost = true;
            if let Some(c) = &self.compiler {
                c.stop();
            }
            for s in self.display.slots.iter_mut() {
                s.job = None;
            }
            self.gpu_error = Some(
                tr("Die GPU ist ausgefallen (Treiber-Reset). Es wird auf der CPU weitergerechnet; \
                    für die GPU bitte Fractalzoom neu starten.")
                .into(),
            );
            let err = self.gpu_error.clone();
            self.set_status(|s| s.error = err);
        } else if !lost && e.is_transient() {
            log::info!("{e} – neuer Versuch auf der GPU");
        } else if !lost {
            log::warn!(
                "GPU-Fehler: {e} – neuer Versuch auf der GPU (bei anhaltenden Fehlern auf der CPU)"
            );
        }
    }

    pub fn set_status(&self, f: impl FnOnce(&mut EngineStatus)) {
        f(&mut self.shared.status.lock());
    }

    fn run(mut self) {
        if self.settings.compute == ComputePreference::Auto {
            self.init_gpu();
        }
        let backend = if self.gpu_on().is_some() {
            self.backend_gpu()
        } else {
            self.backend_cpu()
        };
        let err = self.gpu_error.clone();
        self.set_status(|s| {
            s.backend = backend;
            s.error = err;
            s.message = tr("Bereit").into();
        });
        while !self.shutdown {
            let busy = self.view_runnable() || self.jobs_runnable();
            let timeout = if busy {
                None
            } else {
                Some(Duration::from_millis(100))
            };
            if !self.drain(timeout) {
                break;
            }
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if self.gpu.as_ref().is_some_and(|r| r.is_lost()) && !self.lost {
                    self.on_gpu_error(&GpuError::DeviceLost(tr("Gerät verloren").into()));
                    self.restart_view_on_cpu();
                }
                self.schedule_step();
                self.refresh_waiting_status();
                self.release_idle_job_refs();
                self.publish_finding();
            }));
            if r.is_err() {
                self.recover_from_panic();
            }
        }
        self.finish();
    }

    /// Ein Schritt: Ansicht oder Bildauftrag.
    ///
    /// Die Ansicht hat Vorrang, Bildaufträge bekommen aber einen Mindestanteil [`JOB_SHARE`] der
    /// Rechenzeit, solange die Ansicht rechnet (Guthaben aus der Zeit der Ansichtsschritte). Vorher
    /// rechnete ein Auftrag nur, wenn die Ansicht nichts zu tun hatte: Beim Dauer-Zoomen stand ein
    /// Video dann still. Ist die Ansicht fertig oder wartet sie (Referenz), laufen die Aufträge
    /// ohne Begrenzung. Während die Ansicht rechnet, rechnen Aufträge in kleinen Schritten (Zielzeit
    /// der Ansicht, siehe `jobs.rs`).
    fn schedule_step(&mut self) {
        let view_busy = self.view_runnable();
        if view_busy && self.job_credit_ms > 0.0 && self.jobs_runnable() {
            let t0 = Instant::now();
            self.jobs_step();
            let dt = t0.elapsed().as_secs_f64() * 1e3;
            self.job_credit_ms = (self.job_credit_ms - dt).max(-JOB_CREDIT_MAX_MS);
            return;
        }
        let t0 = Instant::now();
        let did = self.view_step();
        if did {
            if self.jobs_runnable() {
                let dt = t0.elapsed().as_secs_f64() * 1e3;
                self.job_credit_ms = (self.job_credit_ms + dt * JOB_SHARE / (1.0 - JOB_SHARE))
                    .min(JOB_CREDIT_MAX_MS);
            }
        } else {
            self.job_credit_ms = 0.0;
            self.jobs_step();
        }
    }

    /// Festgehaltene Referenzen freigeben, wenn länger keine Bildaufträge mehr da sind.
    /// Entdecken V2 (P7): Fund der automatischen Referenzwahl der aktuellen Ansicht (Minibrot-Kern oder
    /// Ball-Periode) für Live-Hinweise veröffentlichen, sobald ihre Referenz steht (kostet nichts).
    fn publish_finding(&self) {
        let Some(v) = &self.view else { return };
        let mut f = self.shared.finding.lock();
        if f.as_ref().is_some_and(|f| f.view_generation == v.vgen) {
            return;
        }
        match &v.entry {
            Some(e) => *f = crate::navigate::finding_of(&v.req, v.vgen, &e.r),
            None => {
                if f.as_ref().is_some_and(|f| f.view_generation < v.vgen) {
                    *f = None;
                }
            }
        }
    }

    fn release_idle_job_refs(&mut self) {
        if !self.jobs.is_empty() {
            self.jobs_idle_since = None;
            return;
        }
        let since = *self.jobs_idle_since.get_or_insert_with(Instant::now);
        if !self.job_refs.is_empty() && since.elapsed() > JOB_REFS_KEEP {
            log::debug!("Referenzen der Bildaufträge freigegeben");
            self.job_refs.clear();
        }
    }

    /// Nach einem Absturz im Schritt (z. B. wgpu-Panik auf einem gerade verlorenen Gerät, bevor
    /// der Verlust gemeldet ist): GPU abschalten und die Ansicht auf der CPU neu rechnen. Der
    /// gerade bearbeitete Auftrag meldet `Failed` (siehe `Drop for JobRun`), die anderen laufen
    /// weiter. Nach drei Abstürzen derselben Ansicht wird aufgegeben.
    fn recover_from_panic(&mut self) {
        self.panics += 1;
        log::error!("Interner Fehler im Rechenthread (Nr. {})", self.panics);
        let gpu_was_on = self.gpu_on().is_some();
        self.view = None;
        for s in self.display.slots.iter_mut() {
            s.job = None;
        }
        if gpu_was_on {
            self.on_gpu_error(&GpuError::DeviceLost(tr("Absturz im GPU-Teil").into()));
        }
        match self.current_view.clone() {
            Some((req, vgen)) if self.panics <= 3 && !self.newer_view_requested(vgen) => self.new_view(req, vgen),
            _ => self.set_status(|s| {
                s.error = Some(tr("Interner Fehler der Rechen-Engine – bitte die Ansicht ändern oder neu starten.").into());
                s.phase = crate::Phase::Done;
                s.progress = 1.0;
            }),
        }
    }

    fn finish(&mut self) {
        for t in &self.tasks {
            t.cancel.store(true, Ordering::Relaxed);
        }
        for j in self.jobs.drain(..) {
            j.end(JobEvent::Cancelled);
        }
        if let Some(c) = &self.compiler {
            // Ein laufendes Übersetzen abwarten (das App-Beenden wartet insgesamt höchstens 3 s)
            c.stop_and_wait(Duration::from_millis(2500));
        }
        self.view = None;
        for s in self.display.slots.iter_mut() {
            s.job = None;
        }
    }

    /// Verarbeitet alle wartenden Befehle (mit `timeout`: wartet auf den ersten). `false` = beenden.
    fn drain(&mut self, timeout: Option<Duration>) -> bool {
        let mut first = None;
        if self.inbox.is_empty()
            && let Some(t) = timeout
        {
            match self.rx.recv_timeout(t) {
                Ok(c) => first = Some(c),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
        let mut cmds: Vec<Cmd> = self.inbox.drain(..).collect();
        cmds.extend(first);
        cmds.extend(self.rx.try_iter());
        // Nur die neueste Ansicht zählt
        let last_view = cmds.iter().rposition(|c| matches!(c, Cmd::View(..)));
        for (i, cmd) in cmds.into_iter().enumerate() {
            match cmd {
                Cmd::View(req, g) => {
                    if Some(i) == last_view {
                        self.new_view(req, g);
                    }
                }
                Cmd::Coloring(c) => self.on_coloring(c),
                Cmd::Settings(s) => self.on_settings(s),
                Cmd::Job(j, tx, cancel, id) => {
                    let (job, opts) = *j;
                    self.jobs.push(JobRun::new(id, job, opts, tx, cancel))
                }
                Cmd::CancelJobs => {
                    for j in self.jobs.drain(..) {
                        j.end(JobEvent::Cancelled);
                    }
                }
                Cmd::RefDone(id, res) => self.on_ref_done(id, res),
                Cmd::KernelReady(k) => self.on_kernel_ready(k),
                Cmd::ClearCaches => {
                    self.cache.clear();
                    self.job_refs.clear();
                    self.hint = None;
                    self.finished_refs.clear();
                }
                Cmd::TileSize(px) => self.tile_px = px.clamp(64, 16384),
                Cmd::Shutdown => {
                    self.shutdown = true;
                    return false;
                }
            }
        }
        true
    }

    fn on_settings(&mut self, s: EngineSettings) {
        let old = std::mem::replace(&mut self.settings, s);
        if old.cpu_threads != self.settings.cpu_threads {
            self.pool = make_pool(self.settings.cpu_threads);
            self.pool_lean = make_pool(lean_threads(self.settings.cpu_threads));
        }
        if self.settings.compute == ComputePreference::Auto && self.gpu.is_none() && !self.lost {
            self.init_gpu();
        }
        let backend = if self.gpu_on().is_some() {
            self.backend_gpu()
        } else {
            self.backend_cpu()
        };
        self.set_status(|st| st.backend = backend);
        if old.compute != self.settings.compute
            || old.fast_deep_zoom != self.settings.fast_deep_zoom
            || old.interior_detection != self.settings.interior_detection
        {
            // Ansicht mit dem anderen Rechenweg bzw. Zahlentyp neu rechnen
            self.rerun_view();
        } else {
            self.reinstall_flag();
        }
    }

    /// Ein neues Abbruch-Flag für die aktuelle Ansicht (falls keine neuere angefordert ist).
    pub fn reinstall_flag(&mut self) {
        let Some(v) = self.view.as_mut() else { return };
        let mut ctl = self.shared.ctl.lock();
        if self.shared.view_gen.load(Ordering::SeqCst) == v.vgen {
            let f = Arc::new(AtomicBool::new(false));
            *ctl = f.clone();
            v.cancel = f;
        }
    }

    /// Gibt es eine neuere Ansicht als `vgen`?
    pub fn newer_view_requested(&self, vgen: u64) -> bool {
        self.shared.view_gen.load(Ordering::SeqCst) > vgen
    }

    fn on_ref_done(&mut self, id: u64, res: Result<RefEntry, String>) {
        let task = self
            .tasks
            .iter()
            .position(|t| t.id == id)
            .map(|i| self.tasks.remove(i));
        let refine = task.as_ref().is_some_and(|t| t.refine);
        let res = res.map(Arc::new);
        match &res {
            Ok(e) => {
                log::info!("Referenz {id} fertig: {}", e.describe());
                self.cache.insert(e.clone());
            }
            Err(e) => log::info!("Referenz {id}: {e}"),
        }
        if refine {
            if let Ok(e) = &res {
                self.on_refined(e.clone());
            }
        } else {
            self.finished_refs.insert(id, res);
            if self.finished_refs.len() > 16 {
                // Alte Ergebnisse vergessen – aber nie eines, auf das die Ansicht oder ein Auftrag
                // noch wartet (sonst schlüge ein Video beim Erkunden mit „Referenzrechnung
                // verschwunden“ fehl).
                let used = self.waiting_ref_ids();
                let mut ids: Vec<u64> = self
                    .finished_refs
                    .keys()
                    .copied()
                    .filter(|k| !used.contains(k))
                    .collect();
                ids.sort_unstable();
                for k in ids.into_iter().take(8) {
                    self.finished_refs.remove(&k);
                }
            }
        }
    }

    pub fn start_ref_task(
        &mut self,
        loc: &Location,
        w: u32,
        h: u32,
        goal: crate::refs::RefGoal,
        refine: bool,
    ) -> u64 {
        self.start_ref_task_with(loc, w, h, goal, refine, false)
    }

    /// Wie [`Self::start_ref_task`]; `stream`: P5 §8, den Orbit der Mitte blockweise veröffentlichen.
    pub fn start_ref_task_with(
        &mut self,
        loc: &Location,
        w: u32,
        h: u32,
        goal: crate::refs::RefGoal,
        refine: bool,
        stream: bool,
    ) -> u64 {
        self.next_task += 1;
        let id = self.next_task;
        let tx = self.tx.clone();
        // Julia-Modus: kritischen Orbit einer früheren Referenz mit demselben c übernehmen
        let critical = self
            .cache
            .critical_for(loc, h)
            .or_else(|| {
                let bits = (fz_core::location::bits_for_zoom(loc.zoom_log2, h) + crate::refs::HEADROOM_BITS)
                    .max(loc.julia_bits());
                self.job_refs
                    .iter()
                    .filter_map(|e| e.r.julia.clone())
                    .find(|j| fz_core::reference::critical_fits(j, loc, bits))
            });
        let t = crate::refs::spawn_with(id, loc, w, h, goal, refine, critical, stream, move |id, r| {
            let _ = tx.send(Cmd::RefDone(id, r));
        });
        self.tasks.push(t);
        id
    }

    /// Ergebnis einer Referenzrechnung abholen (`None`: läuft noch).
    pub fn take_ref(&mut self, id: u64) -> Option<Result<Arc<RefEntry>, String>> {
        if let Some(r) = self.finished_refs.get(&id) {
            return Some(r.clone());
        }
        if self.tasks.iter().any(|t| t.id == id) {
            None
        } else {
            Some(Err(tr("Referenzrechnung verschwunden").into()))
        }
    }

    pub fn task_progress(&self, id: u64) -> f32 {
        self.tasks
            .iter()
            .find(|t| t.id == id)
            .map_or(0.0, |t| t.progress())
    }

    /// Referenzrechnungen, auf die die Ansicht oder ein Auftrag wartet.
    fn waiting_ref_ids(&self) -> Vec<u64> {
        let mut used: Vec<u64> = Vec::new();
        if let Some(v) = &self.view
            && let crate::view::VStage::WaitRef(id) = v.stage
        {
            used.push(id);
        }
        // P5 §8: Die Ansicht rechnet aus dem Strom dieser Referenz
        if let Some(s) = self.view.as_ref().and_then(|v| v.stream.as_ref()).filter(|s| !s.resolved) {
            used.push(s.task_id);
        }
        for j in &self.jobs {
            if let Some(id) = j.waiting_ref() {
                used.push(id);
            }
        }
        used
    }

    /// Wird eine Referenzrechnung noch von der Ansicht oder einem Auftrag gebraucht?
    pub fn cancel_unused_tasks(&mut self) {
        let used = self.waiting_ref_ids();
        for t in &self.tasks {
            if !t.refine && !used.contains(&t.id) {
                t.cancel.store(true, Ordering::Relaxed);
            }
        }
    }
}
