//! Ausgabe der Videobilder (Lizenzlage: `docs/messungen/k4-lizenzen.md`, Abschnitt 6):
//!
//! 1. **PNG-Bildfolge** – immer verfügbar, verlustfrei (`png`, MIT/Apache).
//! 2. **H.264 in MP4 über Windows Media Foundation** – Sink Writer des Betriebssystems, Hardware-Encoder
//!    (NVENC, AMD VCN, Intel QSV) bevorzugt, sonst der Software-Encoder von Windows. Wir liefern keinen
//!    Encoder aus. Klappt das nicht, wird automatisch eine PNG-Folge geschrieben (mit Hinweis).
//! 3. **`ffmpeg.exe` des Nutzers** über eine Pipe (Rohbilder RGBA auf stdin). Wir liefern nichts mit;
//!    der Encoder ist ffmpegs Standard für MP4.
//!
//! Die Encoder laufen in eigenen Threads hinter einem begrenzten Kanal (höchstens wenige Bilder im
//! Speicher). Puffer werden wiederverwendet.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

use crossbeam_channel::{Receiver, Sender, bounded};
use fz_i18n::{n_, tr, trf};
use parking_lot::Mutex;

mod ffmpeg;
#[cfg(windows)]
pub mod mf;
pub mod nv12;
mod png_seq;

pub use ffmpeg::{ffprobe, find_ffmpeg};

/// Ausgabeformat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OutputKind {
    /// H.264 in MP4 über Windows Media Foundation.
    #[default]
    Mp4,
    /// Ordner mit nummerierten PNG-Bildern.
    PngSequence,
    /// MP4 über ein vom Nutzer installiertes `ffmpeg.exe`.
    Ffmpeg,
}

impl OutputKind {
    /// Name (deutscher Schlüssel; anzeigen mit `fz_i18n::tr`).
    pub fn name_de(self) -> &'static str {
        match self {
            OutputKind::Mp4 => "MP4 (H.264)",
            OutputKind::PngSequence => n_("PNG-Bildfolge"),
            OutputKind::Ffmpeg => n_("MP4 über ffmpeg"),
        }
    }
}

/// Qualitätsstufe (Bitrate bei H.264, CRF bei ffmpeg).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Quality {
    Good,
    #[default]
    VeryGood,
    Max,
}

impl Quality {
    /// Name, zugleich Kennung der Automatik (deutscher Schlüssel; anzeigen mit `fz_i18n::tr`).
    pub fn name_de(self) -> &'static str {
        match self {
            Quality::Good => n_("gut"),
            Quality::VeryGood => n_("sehr gut"),
            Quality::Max => n_("maximal"),
        }
    }
    /// CRF für ffmpeg (x264/x265-Skala).
    pub fn crf(self) -> u32 {
        match self {
            Quality::Good => 21,
            Quality::VeryGood => 18,
            Quality::Max => 14,
        }
    }
}

/// Mittlere Bitrate (Bit/s) für H.264. Fraktalzooms sind sehr detailreich und bewegen sich überall,
/// deshalb deutlich mehr als für Filmmaterial: 0,15 / 0,25 / 0,45 Bit je Pixel und Bild (bei 60 Bildern/s
/// je Bild 25 % weniger, weil sich aufeinanderfolgende Bilder ähnlicher sind), höchstens 200 Mbit/s.
pub fn bitrate(w: u32, h: u32, fps: u32, q: Quality) -> u32 {
    let bpp = match q {
        Quality::Good => 0.15,
        Quality::VeryGood => 0.25,
        Quality::Max => 0.45,
    };
    let fps_factor = if fps > 30 { 0.75 } else { 1.0 };
    let b = w as f64 * h as f64 * fps as f64 * bpp * fps_factor;
    b.clamp(1e6, 200e6) as u32
}

/// Was der Encoder braucht.
#[derive(Clone, Debug)]
pub(crate) struct OutputSpec {
    pub kind: OutputKind,
    /// Datei (MP4) oder Ordner (PNG).
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub quality: Quality,
    pub total_frames: u32,
    pub ffmpeg_exe: Option<PathBuf>,
    pub ffmpeg_args: String,
    /// Threads für PNG bzw. den Software-H.264-Encoder.
    pub threads: usize,
    /// Text für die Textdatei im PNG-Ordner.
    pub info: String,
    /// Name dieser Textdatei ([`readme_name`]: `LIESMICH.txt` bzw. `README.txt`).
    pub info_file: &'static str,
}

/// Name der Textdatei im PNG-Ordner in der Sprache der Oberfläche: `LIESMICH.txt` bzw. `README.txt`.
pub(crate) fn readme_name() -> &'static str {
    match fz_i18n::lang() {
        fz_i18n::Lang::De => "LIESMICH.txt",
        fz_i18n::Lang::En => "README.txt",
    }
}

/// Ein Encoder (lebt in genau einem Thread).
pub(crate) trait Sink {
    fn write(&mut self, index: u32, rgba: &[u8]) -> Result<(), String>;
    /// Datei abschließen.
    fn finish(&mut self) -> Result<(), String>;
    /// Abbrechen und angefangene Ausgabe löschen.
    fn abort(&mut self);
}

struct StageShared {
    error: Mutex<Option<String>>,
    warnings: Mutex<Vec<String>>,
    aborting: AtomicBool,
    busy_ns: AtomicU64,
    /// Tatsächliche Ausgabe (kann bei einem MF-Fehler im ersten Bild zur PNG-Folge wechseln).
    actual: Mutex<(OutputKind, PathBuf, String)>,
}

/// Laufende Ausgabe: Kanal zu den Encoder-Threads.
pub(crate) struct EncoderStage {
    tx: Option<Sender<(u32, Vec<u8>)>>,
    spare_rx: Receiver<Vec<u8>>,
    workers: Vec<JoinHandle<()>>,
    shared: Arc<StageShared>,
    frame_bytes: usize,
    created_dir: Option<PathBuf>,
    /// Name der Textdatei im PNG-Ordner (beim Abbruch mit gelöscht).
    info_file: &'static str,
}

/// Ergebnis einer abgeschlossenen Ausgabe.
#[derive(Clone, Debug)]
pub(crate) struct StageReport {
    pub kind: OutputKind,
    pub path: PathBuf,
    pub description: String,
    pub warnings: Vec<String>,
    pub busy_s: f64,
    pub bytes: u64,
}

impl EncoderStage {
    /// Öffnet die Ausgabe. Media Foundation fällt bei Fehlern auf eine PNG-Folge zurück (mit Hinweis).
    pub fn start(spec: &OutputSpec) -> Result<EncoderStage, String> {
        match spec.kind {
            OutputKind::PngSequence => Self::start_png(spec, Vec::new()),
            OutputKind::Mp4 => match Self::start_single(spec) {
                Ok(s) => Ok(s),
                Err(e) => {
                    let folder = spec.path.with_extension("");
                    log::warn!(
                        "H.264 über Windows Media Foundation ist nicht verfügbar ({e}), PNG-Bildfolge in {}",
                        folder.display()
                    );
                    let warn = trf!(
                        "H.264 über Windows Media Foundation ist nicht verfügbar ({}). Das Video wird stattdessen als PNG-Bildfolge in „{}“ gespeichert.",
                        e,
                        folder.display()
                    );
                    let mut s2 = spec.clone();
                    s2.kind = OutputKind::PngSequence;
                    s2.path = folder;
                    Self::start_png(&s2, vec![warn])
                }
            },
            OutputKind::Ffmpeg => Self::start_single(spec),
        }
    }

    fn new_shared(
        kind: OutputKind,
        path: PathBuf,
        desc: String,
        warnings: Vec<String>,
    ) -> Arc<StageShared> {
        Arc::new(StageShared {
            error: Mutex::new(None),
            warnings: Mutex::new(warnings),
            aborting: AtomicBool::new(false),
            busy_ns: AtomicU64::new(0),
            actual: Mutex::new((kind, path, desc)),
        })
    }

    fn start_png(spec: &OutputSpec, warnings: Vec<String>) -> Result<EncoderStage, String> {
        let created_dir = if spec.path.is_dir() {
            None
        } else {
            Some(spec.path.clone())
        };
        std::fs::create_dir_all(&spec.path).map_err(|e| {
            trf!(
                "Ordner „{}“ lässt sich nicht anlegen: {}",
                spec.path.display(),
                e
            )
        })?;
        let n_workers = spec.threads.clamp(1, 4).div_ceil(2);
        let (tx, rx) = bounded::<(u32, Vec<u8>)>(n_workers * 2);
        let (spare_tx, spare_rx) = bounded::<Vec<u8>>(n_workers * 2 + 2);
        let desc = trf!("PNG-Bildfolge ({} Threads)", n_workers);
        let shared = Self::new_shared(OutputKind::PngSequence, spec.path.clone(), desc, warnings);
        let mut workers = Vec::new();
        for i in 0..n_workers {
            let rx = rx.clone();
            let spare_tx = spare_tx.clone();
            let shared = shared.clone();
            let sink =
                png_seq::PngSink::new(&spec.path, spec.width, spec.height, spec.total_frames);
            let h = std::thread::Builder::new()
                .name(format!("fz-video-png-{i}"))
                .spawn(move || worker_loop(Box::new(sink), rx, spare_tx, shared, None))
                .map_err(|e| format!("Thread: {e}"))?;
            workers.push(h);
        }
        let _ = std::fs::write(spec.path.join(spec.info_file), &spec.info);
        Ok(EncoderStage {
            tx: Some(tx),
            spare_rx,
            workers,
            shared,
            frame_bytes: (spec.width * spec.height * 4) as usize,
            created_dir,
            info_file: spec.info_file,
        })
    }

    /// Ein Encoder-Thread (Media Foundation oder ffmpeg); der Encoder wird im Thread geöffnet.
    fn start_single(spec: &OutputSpec) -> Result<EncoderStage, String> {
        if let Some(dir) = spec.path.parent()
            && !dir.as_os_str().is_empty()
        {
            std::fs::create_dir_all(dir)
                .map_err(|e| trf!("Ordner „{}“ lässt sich nicht anlegen: {}", dir.display(), e))?;
        }
        let (tx, rx) = bounded::<(u32, Vec<u8>)>(3);
        let (spare_tx, spare_rx) = bounded::<Vec<u8>>(5);
        let (open_tx, open_rx) = bounded::<Result<String, String>>(1);
        let shared = Self::new_shared(spec.kind, spec.path.clone(), String::new(), Vec::new());
        let sh = shared.clone();
        let sp = spec.clone();
        let h = std::thread::Builder::new()
            .name("fz-video-enc".into())
            .spawn(move || {
                let opened: Result<(Box<dyn Sink>, String), String> = match sp.kind {
                    OutputKind::Ffmpeg => ffmpeg::FfmpegSink::open(&sp).map(|s| {
                        let d = s.describe();
                        (Box::new(s) as Box<dyn Sink>, d)
                    }),
                    #[cfg(windows)]
                    OutputKind::Mp4 => mf::MfSink::open(&sp).map(|s| {
                        let d = s.describe();
                        (Box::new(s) as Box<dyn Sink>, d)
                    }),
                    #[cfg(not(windows))]
                    OutputKind::Mp4 => Err(tr("Media Foundation gibt es nur unter Windows").into()),
                    OutputKind::PngSequence => Err(tr("intern: PNG im Einzel-Thread").into()),
                };
                match opened {
                    Ok((sink, desc)) => {
                        sh.actual.lock().2 = desc.clone();
                        let _ = open_tx.send(Ok(desc));
                        let fallback = (sp.kind == OutputKind::Mp4).then(|| sp.clone());
                        worker_loop(sink, rx, spare_tx, sh, fallback);
                    }
                    Err(e) => {
                        let _ = open_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| format!("Thread: {e}"))?;
        match open_rx.recv() {
            Ok(Ok(_)) => Ok(EncoderStage {
                tx: Some(tx),
                spare_rx,
                workers: vec![h],
                shared,
                frame_bytes: (spec.width * spec.height * 4) as usize,
                created_dir: None,
                info_file: spec.info_file,
            }),
            Ok(Err(e)) => {
                let _ = h.join();
                Err(e)
            }
            Err(_) => {
                let _ = h.join();
                Err(tr("Encoder-Thread ist abgestürzt").into())
            }
        }
    }

    /// Beschreibung des Encoders, z. B. „H.264 (NVIDIA H.264 Encoder MFT, Hardware)“.
    pub fn description(&self) -> String {
        self.shared.actual.lock().2.clone()
    }

    pub fn warnings(&self) -> Vec<String> {
        self.shared.warnings.lock().clone()
    }

    /// Leerer (wiederverwendeter) Bildpuffer.
    pub fn buffer(&self) -> Vec<u8> {
        match self.spare_rx.try_recv() {
            Ok(b) if b.len() == self.frame_bytes => b,
            _ => vec![0u8; self.frame_bytes],
        }
    }

    /// Bild übergeben (blockiert, wenn der Encoder hinterherhinkt). Fehler des Encoders kommen hier an.
    pub fn send(&self, index: u32, rgba: Vec<u8>) -> Result<(), String> {
        if let Some(e) = self.shared.error.lock().clone() {
            return Err(e);
        }
        let tx = self.tx.as_ref().ok_or(tr("Encoder ist geschlossen"))?;
        tx.send((index, rgba)).map_err(|_| {
            self.shared
                .error
                .lock()
                .clone()
                .unwrap_or_else(|| tr("Encoder ist unerwartet beendet").into())
        })
    }

    /// Alle Bilder geschrieben: Datei abschließen.
    pub fn finish(mut self) -> Result<StageReport, String> {
        self.tx = None;
        for w in self.workers.drain(..) {
            if w.join().is_err() {
                *self.shared.error.lock() = Some(tr("Encoder-Thread ist abgestürzt").into());
            }
        }
        let failed = self.shared.error.lock().clone();
        if let Some(e) = failed {
            self.cleanup_after_abort();
            return Err(e);
        }
        let (kind, path, description) = self.shared.actual.lock().clone();
        let bytes = output_bytes(&path);
        Ok(StageReport {
            kind,
            path,
            description,
            warnings: self.shared.warnings.lock().clone(),
            busy_s: self.shared.busy_ns.load(Ordering::Relaxed) as f64 * 1e-9,
            bytes,
        })
    }

    /// Abbrechen: angefangene Ausgabe löschen.
    pub fn abort(mut self) {
        self.shared.aborting.store(true, Ordering::SeqCst);
        self.tx = None;
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
        self.cleanup_after_abort();
    }

    fn cleanup_after_abort(&mut self) {
        let (kind, path, _) = self.shared.actual.lock().clone();
        if kind == OutputKind::PngSequence {
            let _ = std::fs::remove_file(path.join(self.info_file));
            if let Some(d) = &self.created_dir {
                let _ = std::fs::remove_dir(d);
            } else if path.read_dir().is_ok_and(|mut r| r.next().is_none()) {
                let _ = std::fs::remove_dir(&path);
            }
        }
    }

    /// Zeit, die die Encoder-Threads mit Schreiben verbracht haben (Sekunden).
    pub fn busy_s(&self) -> f64 {
        self.shared.busy_ns.load(Ordering::Relaxed) as f64 * 1e-9
    }
}

impl Drop for EncoderStage {
    fn drop(&mut self) {
        if !self.workers.is_empty() {
            self.shared.aborting.store(true, Ordering::SeqCst);
            self.tx = None;
            for w in self.workers.drain(..) {
                let _ = w.join();
            }
            self.cleanup_after_abort();
        }
    }
}

/// Encoder-Schleife. `mp4_fallback`: Schlägt das **erste** Bild bei Media Foundation fehl, wird auf eine
/// PNG-Folge umgestellt (nichts geht verloren).
fn worker_loop(
    mut sink: Box<dyn Sink>,
    rx: Receiver<(u32, Vec<u8>)>,
    spare_tx: Sender<Vec<u8>>,
    shared: Arc<StageShared>,
    mp4_fallback: Option<OutputSpec>,
) {
    let mut first = true;
    let mut fallback = mp4_fallback;
    while let Ok((index, buf)) = rx.recv() {
        if shared.aborting.load(Ordering::Relaxed) || shared.error.lock().is_some() {
            continue;
        }
        let t = Instant::now();
        let mut res = sink.write(index, &buf);
        crate::trace(|| {
            format!(
                "Encoder: Bild {index} geschrieben in {:.1} ms",
                t.elapsed().as_secs_f64() * 1000.0
            )
        });
        if res.is_err()
            && first
            && let Some(spec) = fallback.take()
        {
            let e = res.clone().unwrap_err();
            sink.abort();
            let folder = spec.path.with_extension("");
            log::warn!(
                "H.264 über Windows Media Foundation ist beim ersten Bild fehlgeschlagen ({e}), PNG-Bildfolge in {}",
                folder.display()
            );
            let warn = trf!(
                "H.264 über Windows Media Foundation ist beim ersten Bild fehlgeschlagen ({}). Das Video wird stattdessen als PNG-Bildfolge in „{}“ gespeichert.",
                e,
                folder.display()
            );
            shared.warnings.lock().push(warn);
            match std::fs::create_dir_all(&folder) {
                Ok(()) => {
                    let _ = std::fs::write(folder.join(spec.info_file), &spec.info);
                    sink = Box::new(png_seq::PngSink::new(
                        &folder,
                        spec.width,
                        spec.height,
                        spec.total_frames,
                    ));
                    *shared.actual.lock() = (
                        OutputKind::PngSequence,
                        folder,
                        tr("PNG-Bildfolge (Rückfall)").into(),
                    );
                    res = sink.write(index, &buf);
                }
                Err(e2) => res = Err(trf!("{}; Ordner für PNG nicht anlegbar: {}", e, e2)),
            }
        }
        first = false;
        shared
            .busy_ns
            .fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
        if let Err(e) = res {
            let mut err = shared.error.lock();
            if err.is_none() {
                *err = Some(e);
            }
        }
        let _ = spare_tx.try_send(buf);
    }
    if shared.aborting.load(Ordering::SeqCst) || shared.error.lock().is_some() {
        sink.abort();
    } else if let Err(e) = sink.finish() {
        sink.abort();
        let mut err = shared.error.lock();
        if err.is_none() {
            *err = Some(e);
        }
    }
}

/// Größe einer Datei oder Summe der Dateien eines Ordners.
fn output_bytes(p: &Path) -> u64 {
    if p.is_file() {
        return p.metadata().map(|m| m.len()).unwrap_or(0);
    }
    std::fs::read_dir(p)
        .map(|r| {
            r.flatten()
                .filter_map(|e| e.metadata().ok())
                .filter(|m| m.is_file())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitrates_are_sane() {
        let b = bitrate(1920, 1080, 30, Quality::VeryGood);
        assert!((14_000_000..18_000_000).contains(&b), "{b}");
        assert!(bitrate(1920, 1080, 30, Quality::Good) < b);
        assert!(bitrate(1920, 1080, 30, Quality::Max) > b);
        assert!(bitrate(3840, 2160, 60, Quality::Max) <= 200_000_000);
        assert_eq!(bitrate(7680, 4320, 60, Quality::Max), 200_000_000);
        assert_eq!(bitrate(64, 36, 30, Quality::Good), 1_000_000);
    }

    #[test]
    fn png_stage_writes_and_aborts_cleanly() {
        let dir = std::env::temp_dir().join(format!("fz-video-stage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let spec = OutputSpec {
            kind: OutputKind::PngSequence,
            path: dir.clone(),
            width: 32,
            height: 16,
            fps: 30,
            quality: Quality::Good,
            total_frames: 3,
            ffmpeg_exe: None,
            ffmpeg_args: String::new(),
            threads: 2,
            info: "Test".into(),
            info_file: readme_name(),
        };
        let st = EncoderStage::start(&spec).unwrap();
        for i in 0..3 {
            let mut b = st.buffer();
            b.fill(i as u8 * 60);
            st.send(i, b).unwrap();
        }
        let rep = st.finish().unwrap();
        assert_eq!(rep.kind, OutputKind::PngSequence);
        let pngs = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
            .count();
        assert_eq!(pngs, 3);
        assert!(rep.bytes > 0);
        // Abbruch löscht alles, auch den Ordner
        let _ = std::fs::remove_dir_all(&dir);
        let st = EncoderStage::start(&spec).unwrap();
        st.send(0, st.buffer()).unwrap();
        st.abort();
        assert!(!dir.exists(), "Ordner blieb nach Abbruch stehen");
    }
}
