//! Ortsdateien (`*.fzl`, JSON) und Zwischenablage.
//!
//! Format einer `.fzl`-Datei:
//! ```json
//! { "format": "fractalzoom-ort", "version": 1, "location": { …LocationDto… }, "coloring": { … } }
//! ```
//! Beim Einlesen (Datei, Zwischenablage, PNG-Metadaten) wird auch ein nacktes `LocationDto` akzeptiert.
//!
//! **KFR-Import** (Entdecken V2, P7): Ortstexte aus Kalles Fraktaler (`.kfr`, Zeilen `Schlüssel: Wert`)
//! werden ebenfalls verstanden, siehe [`parse_kfr`]. Grundlage ist nur das öffentlich verbreitete
//! Textformat (Ortsangaben in Foren, Videobeschreibungen; das KF-Handbuch nennt die Schlüssel nicht),
//! kein Quellcode.

use std::path::Path;

use fz_color::Coloring;
use fz_core::{Location, LocationDto};
use fz_i18n::{tr, trf};
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "fractalzoom-ort";
/// PNG-Schlüsselwörter der Metadaten.
pub const PNG_KEY_LOCATION: &str = "Fractalzoom-Location";
pub const PNG_KEY_COLORING: &str = "Fractalzoom-Coloring";

#[derive(Serialize, Deserialize)]
struct LocFile {
    format: String,
    version: u32,
    location: LocationDto,
    #[serde(default)]
    coloring: Option<Coloring>,
}

/// Ort + optionale Färbung aus Text (Datei, Zwischenablage).
pub fn parse(text: &str) -> Result<(Location, Option<Coloring>), String> {
    parse_with_note(text).map(|(l, c, _)| (l, c))
}

/// Wie [`parse`], dazu ein Hinweis für die Oberfläche (bei KFR-Orten: was übernommen wurde).
pub fn parse_with_note(text: &str) -> Result<(Location, Option<Coloring>, Option<String>), String> {
    let text = text.trim().trim_start_matches('\u{feff}');
    if text.is_empty() {
        return Err(tr("Kein Text").into());
    }
    if looks_like_kfr(text) {
        let (loc, note) = parse_kfr(text)?;
        return Ok((loc, None, Some(note)));
    }
    if let Ok(f) = serde_json::from_str::<LocFile>(text) {
        let loc = Location::from_dto(&f.location)?;
        let col = f.coloring.map(|mut c| {
            crate::settings::sanitize_coloring(&mut c);
            c
        });
        return Ok((loc, col, None));
    }
    match serde_json::from_str::<LocationDto>(text) {
        Ok(dto) => Ok((Location::from_dto(&dto)?, None, None)),
        Err(e) => {
            log::info!("Ort nicht lesbar: {e}");
            Err(json_error_de(&e).into())
        }
    }
}

// ------------------------------------------------------------------------------------------------
// KFR-Import (Kalles Fraktaler)

/// Sieht der Text wie ein KF-Ort aus (Zeilen `Re: …`, `Im: …`, `Zoom: …`)?
pub fn looks_like_kfr(text: &str) -> bool {
    let keys = kfr_pairs(text);
    ["re", "im", "zoom"].iter().all(|k| keys.iter().any(|(kk, _)| kk == k))
}

/// Schlüssel (klein geschrieben) und Werte aller Zeilen `Schlüssel: Wert` bzw. `Schlüssel = Wert`.
fn kfr_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let i = l.find([':', '='])?;
            let (k, v) = (l[..i].trim(), l[i + 1..].trim());
            (!k.is_empty() && !k.contains(' ')).then(|| (k.to_ascii_lowercase(), v.to_string()))
        })
        .collect()
}

/// Zoom aus KF-Schreibweise (`1.23E1091`, auch sehr große Exponenten) als log2. Gleiche Konvention wie
/// Fractalzoom: Zoom Z ⇔ Bildhöhe 4/Z (geprüft an Community-Orten, `docs/orte/quellen.md` §2).
pub fn kfr_zoom_log2(s: &str) -> Option<f64> {
    let s = s.trim();
    let (m, e) = match s.find(['e', 'E']) {
        Some(i) => (s[..i].trim().parse::<f64>().ok()?, s[i + 1..].trim().trim_start_matches('+').parse::<i64>().ok()?),
        None => (s.parse::<f64>().ok()?, 0),
    };
    if !(m.is_finite() && m > 0.0) {
        return None;
    }
    let l = m.log2() + e as f64 * std::f64::consts::LOG2_10;
    l.is_finite().then_some(l)
}

/// Ort aus einem KF-Ortstext: `Re`, `Im` (Dezimal, beliebig viele Stellen), `Zoom` (Z ⇔ Bildhöhe 4/Z),
/// `Iterations`; Formel aus `FractalType`/`Power`: 0 (oder fehlt) = Mandelbrot bzw. Multibrot 3–5,
/// 1 = Burning Ship (KF zeigt die Imaginärachse nach unten: `Im` wird gespiegelt, wie bei den
/// geprüften Community-Orten). Andere Typen sind nicht dokumentiert und werden als Mandelbrot geöffnet.
/// Drehung, Scherung und Farben werden nicht übernommen (KF hat das Format dafür mehrfach geändert).
pub fn parse_kfr(text: &str) -> Result<(Location, String), String> {
    let pairs = kfr_pairs(text);
    let get = |k: &str| pairs.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.as_str());
    let re = get("re").ok_or_else(|| tr("KF-Ort ohne „Re“"))?;
    let im = get("im").ok_or_else(|| tr("KF-Ort ohne „Im“"))?;
    let zoom = get("zoom").and_then(kfr_zoom_log2).ok_or_else(|| tr("KF-Ort: „Zoom“ ist keine Zahl"))?;
    let ftype = get("fractaltype").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let power = get("power").and_then(|v| v.parse::<i64>().ok()).unwrap_or(2);
    let mut notes = Vec::new();
    use fz_core::FormulaId as F;
    let (formula, flip_im) = match (ftype, power) {
        (0, 2) => (F::Mandelbrot, false),
        (0, 3) => (F::Multibrot3, false),
        (0, 4) => (F::Multibrot4, false),
        (0, 5) => (F::Multibrot5, false),
        (1, 3) => (F::BurningShip3, true),
        (1, _) => (F::BurningShip, true),
        _ => {
            notes.push(trf!("Fraktaltyp {} (Potenz {}) aus KF ist unbekannt – als Mandelbrot geöffnet", ftype, power));
            (F::Mandelbrot, false)
        }
    };
    let im_s = if flip_im {
        match im.trim().strip_prefix('-') {
            Some(r) => r.to_string(),
            None => format!("-{}", im.trim().trim_start_matches('+')),
        }
    } else {
        im.to_string()
    };
    let mut loc = Location::from_decimal(formula, re, &im_s, zoom).map_err(|e| trf!("KF-Ort nicht lesbar: {}", e))?;
    if let Some(n) = get("iterations").and_then(|v| v.parse::<f64>().ok()).filter(|n| n.is_finite() && *n >= 1.0) {
        loc.max_iter = (n as u64).clamp(16, 1_000_000_000);
    }
    let skewed = ["rotate", "rotateangle", "skewx", "skewy", "transformationmatrix"]
        .iter()
        .any(|k| get(k).and_then(|v| v.split([',', ' ']).next()?.trim().parse::<f64>().ok()).is_some_and(|x| x.abs() > 1e-9));
    if skewed {
        notes.push(tr("Drehung und Scherung aus KF werden nicht übernommen").into());
    }
    let mut note = trf!(
        "Ort aus Kalles Fraktaler übernommen ({}, Zoom {}, {} Iterationen)",
        tr(formula.info().name),
        crate::theme::zoom_label(loc.zoom_log10()),
        crate::theme::thousands(loc.max_iter)
    );
    for n in notes {
        note.push_str(". ");
        note.push_str(&n);
    }
    note.push('.');
    Ok((loc, note))
}

/// Laienverständliche Meldung zu einem JSON-Fehler (Einzelheiten nur im Protokoll).
fn json_error_de(e: &serde_json::Error) -> &'static str {
    use serde_json::error::Category;
    match e.classify() {
        Category::Eof => tr("Kein Fractalzoom-Ort: Der Inhalt ist unvollständig."),
        Category::Syntax => tr("Kein Fractalzoom-Ort: Der Inhalt hat nicht das erwartete Format."),
        Category::Data => tr("Kein Fractalzoom-Ort: Angaben fehlen oder sind ungültig (z. B. unbekanntes Fraktal)."),
        Category::Io => tr("Kein Fractalzoom-Ort: Der Inhalt konnte nicht gelesen werden."),
    }
}

/// Laienverständliche Meldung zu einem Dateifehler.
fn io_error_de(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => tr("Die Datei wurde nicht gefunden.").into(),
        std::io::ErrorKind::PermissionDenied => tr("Kein Zugriff auf die Datei.").into(),
        _ => trf!("Die Datei ist nicht lesbar ({}).", e),
    }
}

/// Text für Datei oder Zwischenablage.
pub fn to_text(loc: &Location, coloring: Option<&Coloring>) -> String {
    match coloring {
        Some(c) => serde_json::to_string_pretty(&LocFile {
            format: FORMAT.into(),
            version: 1,
            location: loc.to_dto(),
            coloring: Some(c.clone()),
        })
        .unwrap_or_default(),
        None => serde_json::to_string_pretty(&loc.to_dto()).unwrap_or_default(),
    }
}

pub fn save(path: &Path, loc: &Location, coloring: &Coloring) -> Result<(), String> {
    crate::paths::atomic_write(path, to_text(loc, Some(coloring)).as_bytes())
        .map_err(|e| trf!("Speichern fehlgeschlagen: {}", e))
}

/// Lädt `.fzl` (oder JSON) bzw. die Metadaten eines mit Fractalzoom gespeicherten PNG.
/// Fehlermeldungen beginnen mit dem Dateinamen.
#[cfg_attr(not(test), allow(dead_code))]
pub fn load(path: &Path) -> Result<(Location, Option<Coloring>), String> {
    load_with_note(path).map(|(l, c, _)| (l, c))
}

/// Wie [`load`], dazu ein Hinweis (KFR-Orte).
pub fn load_with_note(path: &Path) -> Result<(Location, Option<Coloring>, Option<String>), String> {
    let name = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    load_inner(path).map_err(|e| trf!("„{}“: {}", name, e))
}

fn load_inner(path: &Path) -> Result<(Location, Option<Coloring>, Option<String>), String> {
    let meta = std::fs::metadata(path).map_err(|e| io_error_de(&e))?;
    let is_png = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if is_png {
        let chunks = crate::pngio::read_text_chunks(path);
        let loc = chunks.iter().find(|(k, _)| k == PNG_KEY_LOCATION).ok_or_else(|| {
            tr("Das Bild enthält keinen Fractalzoom-Ort. Nur mit Fractalzoom gespeicherte Bilder lassen sich öffnen.")
        })?;
        let (loc, _) = parse(&loc.1)?;
        let col = chunks
            .iter()
            .find(|(k, _)| k == PNG_KEY_COLORING)
            .and_then(|(_, v)| serde_json::from_str::<Coloring>(v).ok())
            .map(|mut c| {
                crate::settings::sanitize_coloring(&mut c);
                c
            });
        return Ok((loc, col, None));
    }
    if meta.len() > 50_000_000 {
        return Err(tr("Die Datei ist zu groß für eine Ortsdatei.").into());
    }
    let bytes = std::fs::read(path).map_err(|e| io_error_de(&e))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        tr("Fractalzoom öffnet nur Ortsdateien (.fzl, .kfr) und mit Fractalzoom gespeicherte PNG-Bilder.").to_string()
    })?;
    parse_with_note(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    #[test]
    fn roundtrip_text() {
        let loc = Location::from_decimal(FormulaId::Celtic, "-0.123456789012345678901234567890", "0.5", 80.0).unwrap();
        let c = Coloring::default();
        let (l2, c2) = parse(&to_text(&loc, Some(&c))).unwrap();
        assert_eq!(l2.to_dto(), loc.to_dto());
        assert_eq!(c2, Some(c));
        let (l3, c3) = parse(&to_text(&loc, None)).unwrap();
        assert_eq!(l3.to_dto(), loc.to_dto());
        assert!(c3.is_none());
    }

    #[test]
    fn invalid_inputs_are_errors() {
        assert!(parse("").is_err());
        assert!(parse("hallo").is_err());
        assert!(parse("{}").is_err());
        assert!(
            parse(r#"{"formula":"mandelbrot","center_re":"x","center_im":"0","zoom_log2":0,"max_iter":10}"#).is_err()
        );
        assert!(
            parse(r#"{"formula":"gibtsnicht","center_re":"0","center_im":"0","zoom_log2":0,"max_iter":10}"#).is_err()
        );
        // extremer Zoom wird geklemmt statt abzustürzen
        let (l, _) =
            parse(r#"{"formula":"mandelbrot","center_re":"0","center_im":"0","zoom_log2":1e300,"max_iter":10}"#)
                .unwrap();
        assert!(l.zoom_log2 <= fz_core::location::MAX_ZOOM_LOG2);
        assert!(
            parse(r#"{"formula":"mandelbrot","center_re":"0","center_im":"0","zoom_log2":"NaN","max_iter":10}"#)
                .is_err()
        );
    }

    /// Färbung mit allen Einstellungen der Färbung V2 (P8) abseits der Standardwerte.
    fn full_v2_coloring() -> Coloring {
        use fz_color::{Bands, Glow, IterCycle, IterRule, Post, Relief, RuleKind};
        let mut c = fz_color::presets::looks()[0].coloring.clone();
        c.gradient.stops.push(fz_color::ColorStop { pos: c.gradient.stops[2].pos, color: [1, 2, 3] }); // Sprung
        c.cycle = IterCycle { enabled: true, period: 37.25, start: 1234.5 };
        c.bands = Bands { hardness: 0.3, steps: 9, lines: 0.7, line_width: 0.02 };
        c.rules = vec![
            IterRule { kind: RuleKind::Range, from: 10.5, to: 99.0, color: [9, 8, 7], opacity: 0.5, soft: 1.5, ..IterRule::default() },
            IterRule { enabled: false, kind: RuleKind::Periodic, every: 7, width: 2.5, ..IterRule::default() },
        ];
        c.relief = Relief { strength: 0.8, height: -1.7, balance: 0.4, azimuth: 33.0, elevation: 21.0, gloss: 0.9, shininess: 77.0, metal: 0.6 };
        c.glow = Glow { strength: 0.6, width: 1.3, core: 0.4 };
        c.post = Post { exposure: 0.5, contrast: 1.3, saturation: 0.8, gamma: 1.2 };
        c.palette_filter = false;
        c
    }

    #[test]
    fn v2_coloring_survives_location_file_and_png_metadata() {
        let dir = std::env::temp_dir().join(format!("fz-loc-v2-test-{}", std::process::id()));
        let loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.743643887037158704752191506114774", "0.13182590420532", 33.2).unwrap();
        let c = full_v2_coloring();
        // Ortsdatei
        let p = dir.join("ort.fzl");
        save(&p, &loc, &c).unwrap();
        let (_, back) = load(&p).unwrap();
        assert_eq!(back.as_ref(), Some(&c));
        // PNG-Metadaten wie beim Export (`export::write_result`)
        let png = dir.join("bild.png");
        let text = [
            (PNG_KEY_LOCATION, serde_json::to_string(&loc.to_dto()).unwrap()),
            (PNG_KEY_COLORING, serde_json::to_string(&c).unwrap()),
        ];
        crate::pngio::write_png(&png, 2, 1, crate::pngio::Pixels::Rgba8(&[0; 8]), &text).unwrap();
        let (l2, back) = load(&png).unwrap();
        assert_eq!(l2.to_dto(), loc.to_dto());
        assert_eq!(back.as_ref(), Some(&c));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// KF-Ortstext wie in Foren und Videobeschreibungen (nur die Ortsschlüssel und einige weitere).
    const KFR: &str = "Re: -1.7686162109375\r\nIm: 0.00180371093750000\r\nZoom: 2.5E3\r\nIterations: 4096\r\nIterDiv: 1.000000\r\nColorMethod: 7\r\nPower: 2\r\nFractalType: 0\r\nColors: 255,255,255,0,0,0,\r\n";

    #[test]
    fn kfr_text_becomes_location() {
        assert!(looks_like_kfr(KFR));
        let (loc, col, note) = parse_with_note(KFR).unwrap();
        assert!(col.is_none());
        assert!(note.unwrap().contains("Kalles Fraktaler"));
        assert_eq!(loc.formula, fz_core::FormulaId::Mandelbrot);
        // Zoom Z ⇔ Bildhöhe 4/Z: unverändert übernommen
        assert!((loc.zoom_log2 - 2500f64.log2()).abs() < 1e-9);
        assert_eq!(loc.max_iter, 4096);
        let (re, im) = loc.center_f64();
        assert!((re + 1.7686162109375).abs() < 1e-15 && (im - 0.0018037109375).abs() < 1e-15);
        // sehr tiefer Zoom, Dezimalstellen bleiben exakt
        let deep = "Re: -0.74364388703715870475219150611477\nIm: 0.13182590420531197049960412535\nZoom: 3.4E1091\nIterations: 17000000\n";
        let (l, _, _) = parse_with_note(deep).unwrap();
        assert!((l.zoom_log10() - (1091.0 + 3.4f64.log10())).abs() < 1e-9);
        assert_eq!(l.center_decimal().0.get(..20), Some("-0.74364388703715870"));
        // Burning Ship: KF zeigt die Imaginärachse nach unten → Im spiegeln
        let bs = "Re: -1.75\nIm: -0.03\nZoom: 100\nFractalType: 1\nPower: 2\n";
        let (b, _, _) = parse_with_note(bs).unwrap();
        assert_eq!(b.formula, fz_core::FormulaId::BurningShip);
        assert!((b.center_f64().1 - 0.03).abs() < 1e-15);
        // unbekannter Typ: Mandelbrot mit Hinweis; Multibrot über die Potenz
        let (_, _, n) = parse_with_note("Re: 0\nIm: 0\nZoom: 1\nFractalType: 57\n").unwrap();
        assert!(n.unwrap().contains("unbekannt"));
        let (m3, _, _) = parse_with_note("Re: 0\nIm: 1\nZoom: 1\nPower: 3\n").unwrap();
        assert_eq!(m3.formula, fz_core::FormulaId::Multibrot3);
        // Fehler: kaputter Zoom, fehlendes Im
        assert!(parse("Re: 0\nIm: 0\nZoom: viel\n").is_err());
        assert!(!looks_like_kfr("Re: 0\nZoom: 1\n"));
        assert!(kfr_zoom_log2("1E-5").is_some_and(|z| z < 0.0));
        assert!(kfr_zoom_log2("0").is_none());
    }

    #[test]
    fn kfr_file_opens() {
        let dir = std::env::temp_dir().join(format!("fz-kfr-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("ort.kfr");
        std::fs::write(&p, KFR).unwrap();
        let (l, _, note) = load_with_note(&p).unwrap();
        assert_eq!(l.max_iter, 4096);
        assert!(note.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_roundtrip() {
        let dir = std::env::temp_dir().join(format!("fz-loc-test-{}", std::process::id()));
        let p = dir.join("ort.fzl");
        let loc = Location::default_for(FormulaId::Newton3);
        save(&p, &loc, &Coloring::default()).unwrap();
        let (l, c) = load(&p).unwrap();
        assert_eq!(l.formula, FormulaId::Newton3);
        assert!(c.is_some());
        std::fs::write(&p, b"\xff\xfe kaputt").unwrap();
        assert!(load(&p).is_err());
        let e = load(&dir.join("fehlt.fzl")).unwrap_err();
        assert!(e.contains("fehlt.fzl") && e.contains("nicht gefunden"), "{e}");
        let e = load(&dir.join("fehlt.png")).unwrap_err();
        assert!(e.contains("nicht gefunden"), "{e}");
        std::fs::write(&p, b"{ \"formula\": \"mandelbrot\", ").unwrap();
        let e = load(&p).unwrap_err();
        assert!(e.contains("unvollständig") && !e.contains("line"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
