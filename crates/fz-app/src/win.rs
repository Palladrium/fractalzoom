//! Kleine Windows-Hilfen (Bilderordner, Arbeitsspeicher). Auf anderen Systemen `None`.

use std::path::PathBuf;

/// Bilderordner des Nutzers (Known Folder `FOLDERID_Pictures`, folgt OneDrive-Umleitungen).
#[cfg(windows)]
pub fn known_pictures_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};
    let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: gültige GUID, Ausgabezeiger auf lokale Variable; Speicher wird mit CoTaskMemFree freigegeben.
    unsafe {
        let hr = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, std::ptr::null_mut(), &mut p);
        if hr < 0 || p.is_null() {
            if !p.is_null() {
                CoTaskMemFree(p as *const _);
            }
            return None;
        }
        let mut len = 0usize;
        while *p.add(len) != 0 {
            len += 1;
        }
        let s = std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, len));
        CoTaskMemFree(p as *const _);
        let path = PathBuf::from(s);
        path.is_dir().then_some(path)
    }
}

#[cfg(not(windows))]
pub fn known_pictures_dir() -> Option<PathBuf> {
    None
}

/// Physischer Arbeitsspeicher (gesamt, verfügbar) in Byte.
#[cfg(windows)]
pub fn memory_status() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: Struktur mit gesetzter Länge wird von der API gefüllt.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) != 0 { Some((m.ullTotalPhys, m.ullAvailPhys)) } else { None }
    }
}

#[cfg(not(windows))]
pub fn memory_status() -> Option<(u64, u64)> {
    None
}

/// Fehlermeldung als Windows-Meldungsfenster (blockiert bis zur Bestätigung).
#[cfg(windows)]
pub fn error_box(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (t, m) = (w(title), w(text));
    // SAFETY: nullterminierte UTF-16-Puffer leben bis zum Ende des Aufrufs; kein Elternfenster.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
pub fn error_box(_title: &str, _text: &str) {}

/// Lokale Uhrzeit als „2026-12-04 15-30-12“ (für Dateinamen).
#[cfg(windows)]
pub fn local_timestamp() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: Ausgabestruktur wird vollständig gefüllt.
    let t: SYSTEMTIME = unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(not(windows))]
pub fn local_timestamp() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{s}")
}

/// Öffnet eine Datei mit dem zugeordneten Programm (HTML: Standardbrowser). `false` bei Fehler.
#[cfg(windows)]
pub fn open_with_default_app(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: nullterminierte UTF-16-Puffer leben bis zum Ende des Aufrufs; kein Elternfenster.
    let h = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Rückgabewerte über 32 bedeuten Erfolg (Win32-Dokumentation zu ShellExecute)
    h as isize > 32
}

#[cfg(not(windows))]
pub fn open_with_default_app(_path: &std::path::Path) -> bool {
    false
}

// ------------------------------------------------------------------------------------------------
// Automatik im Hintergrund (Wunsch des Nutzers 2026-12-06): Skriptläufe (`--script`) holen das Fenster
// nie nach vorn. Das Fenster entsteht ohne Aktivierung (`ViewportBuilder::with_active(false)`, winit:
// `SW_SHOWNOACTIVATE`), liegt hinter den anderen Fenstern, und Minimieren/Wiederherstellen der
// Automatik aktiviert es nicht. Bildschirmfotos kommen aus dem eigenen gerechneten Frame (eframe malt
// dafür auch verdeckte Fenster), nicht vom Bildschirm.

use std::sync::atomic::{AtomicIsize, Ordering};

/// Fenstergriff (HWND) des Skriptlaufs, 0 = keiner (normaler Start).
static SCRIPT_HWND: AtomicIsize = AtomicIsize::new(0);

/// Merkt sich das Fenster des Skriptlaufs (aus dem Erzeugungskontext von eframe).
pub fn remember_script_window(w: &impl wgpu::rwh::HasWindowHandle) {
    if let Ok(h) = w.window_handle()
        && let wgpu::rwh::RawWindowHandle::Win32(h) = h.as_raw()
    {
        SCRIPT_HWND.store(h.hwnd.get(), Ordering::Relaxed);
    }
}

/// Läuft ein Skript mit eigenem Fenster (dann nie in den Vordergrund)?
pub fn script_window() -> Option<isize> {
    let h = SCRIPT_HWND.load(Ordering::Relaxed);
    (h != 0).then_some(h)
}

/// Legt das Skriptfenster hinter alle anderen Fenster, ohne es zu aktivieren.
#[cfg(windows)]
pub fn send_script_window_to_back() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOOWNERZORDER, SetWindowPos};
    let Some(h) = script_window() else { return };
    // SAFETY: gültiger Fenstergriff dieses Prozesses (lebt bis zum Ende von run_native); nur Z-Reihenfolge.
    unsafe {
        SetWindowPos(h as _, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}

#[cfg(not(windows))]
pub fn send_script_window_to_back() {}

/// Minimiert bzw. stellt das Skriptfenster wieder her, ohne es zu aktivieren. `false`: kein
/// Skriptfenster (dann Weg über eframe).
#[cfg(windows)]
pub fn minimize_no_activate(minimize: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, ShowWindow};
    let Some(h) = script_window() else { return false };
    // SAFETY: gültiger Fenstergriff dieses Prozesses; ShowWindow ohne Aktivierung.
    unsafe {
        ShowWindow(h as _, if minimize { SW_SHOWMINNOACTIVE } else { SW_SHOWNOACTIVATE });
    }
    if !minimize {
        send_script_window_to_back();
    }
    true
}

#[cfg(not(windows))]
pub fn minimize_no_activate(_minimize: bool) -> bool {
    false
}
