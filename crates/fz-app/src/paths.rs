//! Speicherorte: Einstellungen, Lesezeichen, Cache (unter `%APPDATA%\Fractalzoom`) und Bilderordner.
//!
//! Bewusst ohne `dirs`/`directories` (MPL-Abhängigkeit, siehe K4): `%APPDATA%` und `%USERPROFILE%`.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Alle Pfade der Anwendungsdaten.
#[derive(Clone, Debug)]
pub struct Paths {
    /// Wurzel, z. B. `%APPDATA%\Fractalzoom`.
    pub root: PathBuf,
}

impl Paths {
    /// Standard: `%APPDATA%\Fractalzoom` (Rückfall: Ordner neben der exe, dann Temp).
    pub fn from_env() -> Paths {
        let root = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .map(|p| p.join("Fractalzoom"))
            .or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("fractalzoom-daten"))))
            .unwrap_or_else(|| std::env::temp_dir().join("Fractalzoom"));
        Paths { root }
    }

    pub fn with_root(root: impl Into<PathBuf>) -> Paths {
        Paths { root: root.into() }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn bookmarks_file(&self) -> PathBuf {
        self.root.join("bookmarks.json")
    }
    pub fn bookmark_thumbs(&self) -> PathBuf {
        self.root.join("bookmarks")
    }
    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Legt die Ordner an (Fehler werden ignoriert; Speichern meldet sie später).
    pub fn ensure(&self) {
        let _ = std::fs::create_dir_all(&self.root);
        let _ = std::fs::create_dir_all(self.cache());
        let _ = std::fs::create_dir_all(self.bookmark_thumbs());
    }
}

/// Standardordner für gespeicherte Bilder: `Bilder\Fractalzoom` (auch bei OneDrive-Umleitung).
pub fn pictures_dir() -> PathBuf {
    if let Some(p) = crate::win::known_pictures_dir() {
        return p.join("Fractalzoom");
    }
    if let Some(up) = std::env::var_os("USERPROFILE") {
        let p = PathBuf::from(up).join("Pictures");
        if p.is_dir() {
            return p.join("Fractalzoom");
        }
    }
    std::env::temp_dir().join("Fractalzoom")
}

/// Schreibt eine Datei atomar (erst `*.tmp`, dann umbenennen), damit ein Absturz nie halbe Dateien hinterlässt.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// Dateiname ohne verbotene Zeichen.
pub fn sanitize_file_name(s: &str) -> String {
    let t: String =
        s.chars()
            .map(|c| {
                if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { "Fractalzoom".into() } else { t }
}

/// Öffnet den Explorer mit markierter Datei (oder den Ordner).
pub fn reveal_in_explorer(path: &Path) {
    let r = if path.is_file() {
        std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn()
    } else {
        std::process::Command::new("explorer").arg(path).spawn()
    };
    if let Err(e) = r {
        log::warn!("Explorer konnte nicht geöffnet werden: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize() {
        assert_eq!(sanitize_file_name("a/b:c*?.png"), "a_b_c__.png");
        assert_eq!(sanitize_file_name("   "), "Fractalzoom");
        assert_eq!(sanitize_file_name("Ort."), "Ort");
    }

    #[test]
    fn atomic_write_roundtrip() {
        let dir = std::env::temp_dir().join(format!("fz-test-{}", std::process::id()));
        let p = dir.join("x.json");
        atomic_write(&p, b"hallo").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"hallo");
        atomic_write(&p, b"neu").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"neu");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
