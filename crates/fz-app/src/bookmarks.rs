//! Lesezeichen (gespeicherte Orte mit Farben und Vorschaubild).
//!
//! Datei: `%APPDATA%\Fractalzoom\bookmarks.json`; Vorschaubilder als PNG in `bookmarks\<id>.png`.
//! Laden ist fehlertolerant: Einzelne kaputte Einträge werden übersprungen und gemeldet.

use std::path::Path;

use fz_color::Coloring;
use fz_core::{Location, LocationDto};
use fz_i18n::{tr, trf};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u64,
    pub name: String,
    /// Sekunden seit 1970 (UTC).
    #[serde(default)]
    pub created: u64,
    pub location: LocationDto,
    pub coloring: Coloring,
}

#[derive(Serialize, Deserialize)]
struct BookmarkFile {
    version: u32,
    bookmarks: Vec<serde_json::Value>,
}

/// Lädt alle Lesezeichen. Rückgabe: Liste + optionale Meldung (kaputte Datei/Einträge).
pub fn load(path: &Path) -> (Vec<Bookmark>, Option<String>) {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), None),
        Err(e) => return (Vec::new(), Some(trf!("Meine Fundorte nicht lesbar: {}", e))),
    };
    let file: BookmarkFile = match serde_json::from_slice(&bytes) {
        Ok(f) => f,
        Err(e) => {
            let bak = path.with_extension("json.defekt");
            let _ = std::fs::copy(path, &bak);
            log::warn!("Lesezeichen-Datei beschädigt ({e}), Kopie unter {}", bak.display());
            return (
                Vec::new(),
                Some(trf!(
                    "Die Datei mit deinen Fundorten ist beschädigt und konnte nicht geladen werden. Eine Kopie liegt unter {}.",
                    bak.display()
                )),
            );
        }
    };
    let mut out = Vec::new();
    let mut bad = 0;
    for v in file.bookmarks {
        match serde_json::from_value::<Bookmark>(v) {
            Ok(mut b) if Location::from_dto(&b.location).is_ok() => {
                crate::settings::sanitize_coloring(&mut b.coloring);
                if b.name.trim().is_empty() {
                    b.name = tr("Ohne Namen").into();
                }
                out.push(b);
            }
            _ => bad += 1,
        }
    }
    // doppelte IDs reparieren
    let mut seen = std::collections::HashSet::new();
    let mut next = out.iter().map(|b| b.id).max().unwrap_or(0) + 1;
    for b in &mut out {
        if !seen.insert(b.id) {
            b.id = next;
            next += 1;
            seen.insert(b.id);
        }
    }
    let msg = (bad > 0).then(|| {
        if bad == 1 {
            tr("Ein beschädigter Fundort wurde übersprungen.").to_string()
        } else {
            trf!("{} beschädigte Fundorte wurden übersprungen.", bad)
        }
    });
    (out, msg)
}

pub fn save(path: &Path, list: &[Bookmark]) -> Result<(), String> {
    let file =
        BookmarkFile { version: 1, bookmarks: list.iter().filter_map(|b| serde_json::to_value(b).ok()).collect() };
    let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    crate::paths::atomic_write(path, &json).map_err(|e| trf!("Fundorte nicht gespeichert: {}", e))
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Vorschlag für einen Namen: „Mandelbrot · Zoom 3.2e12“ (Formelname in der Sprache der Oberfläche;
/// der Name ist danach Eigentum des Nutzers und wird nicht mehr übersetzt).
pub fn suggest_name(loc: &Location) -> String {
    format!("{} · Zoom {}", tr(loc.formula.info().name), crate::theme::zoom_label(loc.zoom_log10()))
}

/// Datum in der Sprache der Oberfläche: „04.12.2026“ bzw. „4 Dec 2026“ (UTC, für die Liste genügt das).
pub fn format_date(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    // Civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    match fz_i18n::lang() {
        fz_i18n::Lang::De => format!("{d:02}.{m:02}.{y}"),
        fz_i18n::Lang::En => {
            const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            format!("{d} {} {y}", MONTHS[(m - 1).clamp(0, 11) as usize])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("fz-bm-test-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d.join("bookmarks.json")
    }

    fn sample(id: u64) -> Bookmark {
        let loc = Location::from_decimal(
            FormulaId::Mandelbrot,
            "-0.743643887037158704752191506114774",
            "0.131825904205311970493132056385139",
            60.0,
        )
        .unwrap();
        Bookmark {
            id,
            name: format!("Ort {id}"),
            created: 1_700_000_000,
            location: loc.to_dto(),
            coloring: Coloring::default(),
        }
    }

    #[test]
    fn roundtrip_keeps_precision() {
        let p = tmp("rt");
        let list = vec![sample(1), sample(2)];
        save(&p, &list).unwrap();
        let (back, msg) = load(&p);
        assert!(msg.is_none());
        assert_eq!(back, list);
        let loc = Location::from_dto(&back[0].location).unwrap();
        assert!(loc.center_decimal().0.starts_with("-0.74364388703715870475219150611477"));
    }

    #[test]
    fn everything_is_restored_exactly() {
        // Julia, Formelregler, Drehung, Iterationen und die ganze Färbung (auch die Felder der
        // Färbung V2) überstehen Speichern und Laden unverändert.
        let p = tmp("alles");
        let mut loc = Location::from_decimal(FormulaId::Phoenix, "0.1", "-0.2", 3.5).unwrap();
        loc.julia = Some((0.5667, -0.5));
        loc.params = [-0.5, 0.1, 0.0, 0.0];
        loc.rotation_deg = 37.5;
        loc.max_iter = 12_345;
        let mut c = Coloring { density: 2.5, offset: 0.375, edge_width: 1.5, ..Coloring::default() };
        c.gradient = fz_color::presets::by_name("Feuer").unwrap();
        c.cycle.enabled = true;
        c.cycle.period = 77.0;
        c.glow.strength = 0.4;
        let b = Bookmark { id: 9, name: "Alles drin".into(), created: 1, location: loc.to_dto(), coloring: c.clone() };
        save(&p, std::slice::from_ref(&b)).unwrap();
        let (back, msg) = load(&p);
        assert!(msg.is_none());
        assert_eq!(back[0], b);
        let l = Location::from_dto(&back[0].location).unwrap();
        assert_eq!(l.julia, loc.julia);
        assert_eq!(l.params, loc.params);
        assert_eq!(l.rotation_deg, 37.5);
        assert_eq!(l.max_iter, 12_345);
        assert_eq!(l.formula, FormulaId::Phoenix);
        assert_eq!(back[0].coloring, c);
    }

    #[test]
    fn broken_entries_are_skipped() {
        let p = tmp("broken");
        let good = serde_json::to_value(sample(7)).unwrap();
        let mut bad_center = serde_json::to_value(sample(8)).unwrap();
        bad_center["location"]["center_re"] = serde_json::json!("abc");
        let json = serde_json::json!({"version": 1, "bookmarks": [good, {"id": "x"}, bad_center, 42]});
        std::fs::write(&p, serde_json::to_vec(&json).unwrap()).unwrap();
        let (back, msg) = load(&p);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, 7);
        assert!(msg.unwrap().contains('3'));
    }

    #[test]
    fn garbage_file_is_reported_not_fatal() {
        let p = tmp("garbage");
        std::fs::write(&p, b"\x00\x01kein json").unwrap();
        let (back, msg) = load(&p);
        assert!(back.is_empty());
        assert!(msg.is_some());
    }

    #[test]
    fn duplicate_ids_are_repaired() {
        let p = tmp("dup");
        save(&p, &[sample(3), sample(3)]).unwrap();
        let (back, _) = load(&p);
        assert_eq!(back.len(), 2);
        assert_ne!(back[0].id, back[1].id);
    }

    #[test]
    fn date_format() {
        fz_i18n::with_lang(fz_i18n::Lang::De, || {
            assert_eq!(format_date(0), "01.01.1970");
            assert_eq!(format_date(1_796_342_400), "04.12.2026");
        });
    }

    #[test]
    fn date_format_english() {
        fz_i18n::with_lang(fz_i18n::Lang::En, || {
            assert_eq!(format_date(0), "1 Jan 1970");
            assert_eq!(format_date(1_796_342_400), "4 Dec 2026");
            assert_eq!(format_date(1_796_342_400 + 4 * 86_400 + 13 * 3600), "8 Dec 2026");
        });
    }
}
