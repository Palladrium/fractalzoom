//! Protokolldatei und Absturzbericht.
//!
//! Die exe läuft ohne Konsole (`windows_subsystem = "windows"`): Ohne Protokolldatei gingen Warnungen
//! und Panics spurlos verloren. Deshalb:
//! - **Protokoll** `fractalzoom.log` im Datenordner (`%APPDATA%\Fractalzoom`, bei der Automatik der
//!   Datenordner des Skripts). Eigene Crates ab `info`, fremde (wgpu, eframe …) ab `warn`. Ist die
//!   Datei beim Start größer als 2 MB, wird sie zu `fractalzoom.alt.log` (eine Generation).
//! - **Panics** aller Threads landen mit Ort und Backtrace im Protokoll (auch solche, die die Engine
//!   abfängt und auf der CPU weiterrechnet). Bricht der UI-Thread ab, erscheint zusätzlich ein
//!   verständlicher Hinweis mit dem Pfad des Protokolls (nicht bei der Automatik).
//! - **Abstürze außerhalb von Rust** (Speicherzugriffsfehler, z. B. im Grafiktreiber) schreibt ein
//!   Windows-Ausnahmefilter mit Code, Modul und Backtrace ins Protokoll.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use std::sync::Mutex;

struct FileLogger {
    file: Mutex<Option<std::fs::File>>,
    path: PathBuf,
}

static LOGGER: OnceLock<FileLogger> = OnceLock::new();
/// Startzeit (für den Neustart nach einem vorübergehenden Fehler beim Start, siehe [`restart_once`]).
static STARTED: OnceLock<std::time::Instant> = OnceLock::new();

/// Umgebungsvariable des automatisch neu gestarteten Prozesses (höchstens ein Neustart).
const RESTARTED_ENV: &str = "FZ_NEUSTART";

/// Vorübergehender Fehler der Oberflächen-Grafik beim Start? egui-wgpu bricht ab, wenn
/// `Queue::write_buffer_with` keinen Zwischenpuffer bekommt (Grafikspeicher kurz knapp, z. B. weil ein
/// anderes Programm die GPU belegt; einmal bei P5-1 beobachtet). Der Fehler sitzt in der Bibliothek
/// und lässt sich dort nicht abfangen.
fn transient_start_failure(msg: &str) -> bool {
    msg.contains("Failed to create staging buffer")
}

/// V2-QA: Bricht die Oberfläche in den ersten 30 Sekunden mit einem vorübergehenden Grafikfehler ab,
/// startet sich das Programm **einmal** neu (gleiche Argumente, ohne Fehlerfenster; nur bei normalem
/// Start, nie in der Automatik). Keine Schleife: Der neue Prozess trägt `FZ_NEUSTART`. In den ersten
/// Sekunden geht nichts verloren (Einstellungen und Fundorte liegen in Dateien).
fn restart_once(msg: &str) -> bool {
    let early = STARTED.get().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(30));
    if !early || !transient_start_failure(msg) || std::env::var_os(RESTARTED_ENV).is_some() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    match std::process::Command::new(exe).args(std::env::args_os().skip(1)).env(RESTARTED_ENV, "1").spawn() {
        Ok(_) => {
            log::warn!("Vorübergehender Grafikfehler beim Start ({msg}) – Fractalzoom startet einmal neu");
            log::logger().flush();
            true
        }
        Err(e) => {
            log::error!("Neustart nach Grafikfehler nicht möglich: {e}");
            false
        }
    }
}

/// Größe, ab der die Datei beim Start beiseitegelegt wird.
const ROTATE_BYTES: u64 = 2 * 1024 * 1024;

fn own_target(target: &str) -> bool {
    target.starts_with("fz") || target.starts_with("fractalzoom")
}

/// Ausführliches Protokoll der eigenen Teile (`FZ_LOG=debug`, für die Fehlersuche).
fn own_level() -> log::Level {
    static L: OnceLock<log::Level> = OnceLock::new();
    *L.get_or_init(|| match std::env::var("FZ_LOG").as_deref() {
        Ok("debug") => log::Level::Debug,
        _ => log::Level::Info,
    })
}

impl log::Log for FileLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= if own_target(m.target()) { own_level() } else { log::Level::Warn }
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!("{} {:5} [{}] {}\n", timestamp(), record.level(), record.target(), record.args());
        if let Ok(mut g) = self.file.lock()
            && let Some(f) = g.as_mut()
        {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        if let Ok(mut g) = self.file.lock()
            && let Some(f) = g.as_mut()
        {
            let _ = f.flush();
        }
    }
}

/// Uhrzeit (UTC) ohne Zusatz-Crate.
fn timestamp() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let s = t.as_secs();
    let (h, m, sec) = ((s / 3600) % 24, (s / 60) % 60, s % 60);
    format!("{h:02}:{m:02}:{sec:02}.{:03}Z", t.subsec_millis())
}

/// Protokoll nach `<dir>/fractalzoom.log` und Panic-Handler einrichten. `interactive`: Bei einem Abbruch
/// des UI-Threads einen Hinweis zeigen.
pub fn init(dir: &Path, interactive: bool) {
    let _ = STARTED.set(std::time::Instant::now());
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("fractalzoom.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > ROTATE_BYTES) {
        let _ = std::fs::rename(&path, dir.join("fractalzoom.alt.log"));
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok();
    let logger = LOGGER.get_or_init(|| FileLogger { file: Mutex::new(file), path: path.clone() });
    if log::set_logger(logger).is_ok() {
        log::set_max_level(own_level().to_level_filter());
    }
    log::info!(
        "Fractalzoom {} gestartet ({})",
        env!("CARGO_PKG_VERSION"),
        std::env::args().skip(1).collect::<Vec<_>>().join(" ")
    );
    #[cfg(windows)]
    // SAFETY: setzt nur einen Funktionszeiger; der Filter liest die vom System gelieferten Strukturen.
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(crash_filter));
        if std::env::var_os("FZ_CRASH_TRACE").is_some() {
            windows_sys::Win32::System::Diagnostics::Debug::AddVectoredExceptionHandler(1, Some(first_chance));
        }
    }
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("?").to_string();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(unbekannt)".into());
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let bt = std::backtrace::Backtrace::force_capture();
        log::error!("PANIK im Thread „{name}“ bei {loc}: {msg}\n{bt}");
        log::logger().flush();
        if interactive && name == "main" && restart_once(&msg) {
            std::process::exit(0);
        }
        if interactive && name == "main" {
            let log_path = LOGGER.get().map(|l| l.path.display().to_string()).unwrap_or_default();
            crate::win::error_box(
                fz_i18n::tr("Fractalzoom – unerwarteter Fehler"),
                &fz_i18n::trf!(
                    "Fractalzoom muss leider beendet werden.\n\nFehler: {}\n\nEinzelheiten stehen in:\n{}\n\n\
                     Deine Fundorte und die zuletzt gespeicherten Einstellungen bleiben erhalten.",
                    msg,
                    log_path
                ),
            );
        }
        default_hook(info);
    }));
}


/// Schreibt einen Absturz (unbehandelte SEH-Ausnahme) ins Protokoll und überlässt ihn dann Windows.
#[cfg(windows)]
unsafe extern "system" fn crash_filter(
    info: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    // SAFETY: Windows übergibt gültige Zeiger auf Ausnahme- und Kontextdaten.
    let (code, addr) = unsafe {
        let rec = (*info).ExceptionRecord;
        if rec.is_null() { (0u32, std::ptr::null_mut()) } else { ((*rec).ExceptionCode as u32, (*rec).ExceptionAddress) }
    };
    let module = module_of(addr as *const u8);
    let name = std::thread::current().name().unwrap_or("?").to_string();
    let bt = std::backtrace::Backtrace::force_capture();
    log::error!("ABSTURZ im Thread „{name}“: Ausnahme 0x{code:08X} bei {addr:?} in {module}
{bt}");
    log::logger().flush();
    0 // EXCEPTION_CONTINUE_SEARCH
}

/// Dateiname des Moduls (exe/dll), das die Adresse enthält.
#[cfg(windows)]
fn module_of(addr: *const u8) -> String {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
        GetModuleHandleExW,
    };
    let mut h = std::ptr::null_mut();
    let mut buf = [0u16; 260];
    // SAFETY: Adresse wird nur nachgeschlagen; Puffer mit passender Länge.
    unsafe {
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            addr as *const u16,
            &mut h,
        ) == 0
        {
            return "(unbekanntes Modul)".into();
        }
        let n = GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) as usize;
        String::from_utf16_lossy(&buf[..n.min(buf.len())])
    }
}

/// Nur zur Fehlersuche (`FZ_CRASH_TRACE=1`): protokolliert die ersten Speicherzugriffsfehler schon beim
/// Auftreten (auch wenn der Absturz später an `SetUnhandledExceptionFilter` vorbeigeht, etwa beim Beenden).
#[cfg(windows)]
unsafe extern "system" fn first_chance(
    info: *mut windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    // SAFETY: Windows übergibt gültige Zeiger.
    let (code, addr) = unsafe {
        let rec = (*info).ExceptionRecord;
        if rec.is_null() { (0u32, std::ptr::null_mut()) } else { ((*rec).ExceptionCode as u32, (*rec).ExceptionAddress) }
    };
    let fatal = matches!(code, 0xC000_0005 | 0xC000_0374 | 0xC000_0409 | 0xC000_001D);
    if fatal && COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 {
        let module = module_of(addr as *const u8);
        let name = std::thread::current().name().unwrap_or("?").to_string();
        let bt = std::backtrace::Backtrace::force_capture();
        log::error!("Ausnahme (erste Stufe) im Thread „{name}“: 0x{code:08X} bei {addr:?} in {module}
{bt}");
        log::logger().flush();
    }
    0 // EXCEPTION_CONTINUE_SEARCH
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_staging_buffer_panic_counts_as_transient() {
        assert!(super::transient_start_failure(
            "Failed to create staging buffer for index data. Index count: 3. Required index buffer size: 12."
        ));
        assert!(!super::transient_start_failure("index out of bounds"));
    }
}
