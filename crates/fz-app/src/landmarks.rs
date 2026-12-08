//! Orte („Sehenswürdigkeiten“): bekannte, schöne Stellen als Startpunkte, aus der Datendatei
//! `crates/fz-app/data/orte.json` (beim Bauen eingebunden, Roadmap V2, N11).
//!
//! **Schema** (Liste von Objekten):
//!
//! | Feld | Typ | Bedeutung |
//! |---|---|---|
//! | `name` | Text | Name (deutsch); zugleich Schlüssel für die Automatik (`{"do": "landmark", "name": …}`) |
//! | `description` | Text | ein Satz (deutsch, eigene Worte) |
//! | `name_en` | optional, Text | Name auf Englisch (fehlt er, gilt `name`) |
//! | `description_en` | optional, Text | Beschreibung auf Englisch (fehlt sie, gilt `description`) |
//! | `formula` | Text | Formel-Schlüssel wie in Dateien (`snake_case`, z. B. `mandelbrot`, `burning_ship`) |
//! | `re`, `im` | Text | Mitte als Dezimalzahl, beliebig viele Stellen |
//! | `zoom` | Text | Zoom `Z` als Dezimalzahl, auch mit Exponent (`"4.9e123"`); Bildhöhe `4/Z`, `zoom_log2 = log2 Z` |
//! | `max_iter` | Zahl | Iterationen |
//! | `julia` | `null` oder `[re, im]` (Texte) | Julia-Parameter `c` (Julia-Modus) |
//! | `params` | optional, 4 Zahlen | Formelparameter |
//! | `rotation_deg` | optional, Zahl | Drehung |
//! | `gradient` | optional, Text | Name einer Farbvorlage (`fz_color::presets`) |
//! | `source` | Text | Quelle (z. B. Forum, Galerie); deutsche Angaben übersetzt `tr` beim Anzeigen |
//! | `url` | Text oder `null` | Link zur Quelle |
//!
//! Der Lader ist robust: Ein fehlerhafter Eintrag wird übersprungen und im Protokoll gemeldet, die
//! anderen bleiben nutzbar. Ein Test prüft, dass jeder Eintrag der mitgelieferten Datei lesbar ist.

use std::sync::OnceLock;

use fz_core::{FormulaId, Location};
use serde::Deserialize;

/// Die mitgelieferte Datendatei.
const DATA: &str = include_str!("../data/orte.json");

/// Ein Eintrag der Datendatei (wie gespeichert).
#[derive(Clone, Debug, Deserialize)]
struct Record {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    name_en: Option<String>,
    #[serde(default)]
    description_en: Option<String>,
    formula: String,
    re: String,
    im: String,
    zoom: String,
    max_iter: u64,
    #[serde(default)]
    julia: Option<[String; 2]>,
    #[serde(default)]
    params: Option<[f64; 4]>,
    #[serde(default)]
    rotation_deg: Option<f64>,
    #[serde(default)]
    gradient: Option<String>,
    /// Folge der Raten bei Lyapunov (z. B. `"AABAB"`), sonst ohne Bedeutung.
    #[serde(default)]
    lyapunov_seq: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    url: Option<String>,
}

/// Ein Ort, geprüft und einsatzbereit.
#[derive(Clone, Debug)]
pub struct Landmark {
    /// Name (deutsch, Schlüssel der Automatik); zum Anzeigen [`Landmark::display_name`].
    pub name: String,
    /// Ein Satz für Laien (deutsch); zum Anzeigen [`Landmark::display_description`].
    pub description: String,
    /// Englischer Name und englische Beschreibung (leer = wie deutsch).
    pub name_en: String,
    pub description_en: String,
    pub formula: FormulaId,
    /// Mitte als Dezimaltext (volle Genauigkeit).
    pub re: String,
    pub im: String,
    /// log2 des Zooms (0 = Bildhöhe 4).
    pub zoom_log2: f64,
    pub max_iter: u64,
    /// Julia-Parameter (Julia-Modus), sonst `None`.
    pub julia: Option<(f64, f64)>,
    pub gradient: Option<String>,
    pub source: String,
    pub url: Option<String>,
    /// Fertiger Ort (einmal beim Laden gebaut).
    location: Location,
}

impl Landmark {
    /// Name in der Sprache der Oberfläche.
    pub fn display_name(&self) -> &str {
        match fz_i18n::lang() {
            fz_i18n::Lang::En if !self.name_en.is_empty() => &self.name_en,
            _ => &self.name,
        }
    }

    /// Beschreibung in der Sprache der Oberfläche.
    pub fn display_description(&self) -> &str {
        match fz_i18n::lang() {
            fz_i18n::Lang::En if !self.description_en.is_empty() => &self.description_en,
            _ => &self.description,
        }
    }

    /// Quellenangabe in der Sprache der Oberfläche (Eigennamen bleiben).
    pub fn display_source(&self) -> &str {
        fz_i18n::tr(&self.source)
    }

    /// Fertiger Ort mit den Iterationen aus der Datei.
    pub fn location(&self) -> Location {
        self.location.clone()
    }

    /// Schlüssel für den Vorschaubild-Cache.
    pub fn key(&self) -> String {
        format!(
            "lm:{}:{}:{}:{:.6}:{:?}:{}",
            self.formula.key(),
            self.re,
            self.im,
            self.zoom_log2,
            self.julia,
            self.max_iter
        )
    }
}

/// Zoom-Text (`"128"`, `"4.9e123"`, `"1E10000"`) → `log2` des Zooms.
pub fn parse_zoom_log2(s: &str) -> Result<f64, String> {
    let t = s.trim().replace(['_', ' '], "");
    let (mant, exp) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], &t[i + 1..]),
        None => (t.as_str(), "0"),
    };
    let m: f64 = mant.parse().map_err(|_| format!("Zoom „{s}“ ist keine Zahl"))?;
    let e: i64 = exp.trim_start_matches('+').parse().map_err(|_| format!("Exponent in „{s}“ ist ungültig"))?;
    if !(m.is_finite() && m > 0.0) {
        return Err(format!("Zoom „{s}“ muss größer als 0 sein"));
    }
    let l10 = m.log10() + e as f64;
    let l2 = l10 / std::f64::consts::LOG10_2;
    if !l2.is_finite() || !(fz_core::location::MIN_ZOOM_LOG2..=fz_core::location::MAX_ZOOM_LOG2).contains(&l2) {
        return Err(format!("Zoom „{s}“ liegt außerhalb des erlaubten Bereichs"));
    }
    Ok(l2)
}

fn build(r: Record) -> Result<Landmark, String> {
    let formula: FormulaId = serde_json::from_value(serde_json::Value::String(r.formula.clone()))
        .map_err(|_| format!("unbekannte Formel „{}“", r.formula))?;
    let zoom_log2 = parse_zoom_log2(&r.zoom)?;
    let mut loc = Location::from_decimal(formula, &r.re, &r.im, zoom_log2).map_err(|e| format!("Koordinaten: {e}"))?;
    if r.max_iter == 0 || r.max_iter > 2_000_000_000 {
        return Err(format!("Iterationen {} ungültig", r.max_iter));
    }
    loc.max_iter = r.max_iter;
    let julia = match &r.julia {
        Some([a, b]) => {
            let (x, y): (f64, f64) = (
                a.trim().parse().map_err(|_| format!("Julia-Parameter „{a}“ ungültig"))?,
                b.trim().parse().map_err(|_| format!("Julia-Parameter „{b}“ ungültig"))?,
            );
            if !(x.is_finite() && y.is_finite()) {
                return Err("Julia-Parameter ungültig".into());
            }
            let info = formula.info();
            if !info.julia_capable || info.pixel_is_z0 {
                return Err(format!("{} hat keinen Julia-Modus", info.name));
            }
            Some((x, y))
        }
        None => None,
    };
    loc.julia = julia;
    if let Some(p) = r.params {
        if p.iter().any(|v| !v.is_finite()) {
            return Err("Formelparameter ungültig".into());
        }
        loc.params = p;
    }
    let rotation_deg = r.rotation_deg.filter(|v| v.is_finite()).unwrap_or(0.0).rem_euclid(360.0);
    loc.rotation_deg = rotation_deg;
    if let Some(seq) = &r.lyapunov_seq {
        let s: String = seq.chars().filter(|c| matches!(c, 'A' | 'B' | 'a' | 'b')).collect();
        if s.is_empty() {
            return Err(format!("Lyapunov-Folge „{seq}“ ungültig (nur A und B)"));
        }
        loc.lyapunov_seq = s.to_ascii_uppercase();
    }
    if let Some(g) = &r.gradient
        && fz_color::presets::by_name(g).is_none()
    {
        return Err(format!("unbekannte Farbvorlage „{g}“"));
    }
    if r.name.trim().is_empty() {
        return Err("Name fehlt".into());
    }
    Ok(Landmark {
        name: r.name,
        description: r.description,
        name_en: r.name_en.map(|s| s.trim().to_string()).unwrap_or_default(),
        description_en: r.description_en.map(|s| s.trim().to_string()).unwrap_or_default(),
        formula,
        re: r.re,
        im: r.im,
        zoom_log2,
        max_iter: r.max_iter,
        julia,
        gradient: r.gradient,
        source: r.source,
        url: r.url,
        location: loc,
    })
}

/// Liest eine Ortsliste. Rückgabe: gültige Orte und Fehler (mit Nummer und Name des Eintrags).
pub fn parse_places(json: &str) -> (Vec<Landmark>, Vec<String>) {
    let values: Vec<serde_json::Value> = match serde_json::from_str(json) {
        Ok(v) => v,
        Err(e) => return (Vec::new(), vec![format!("Datei nicht lesbar: {e}")]),
    };
    let mut out = Vec::new();
    let mut errors = Vec::new();
    for (i, v) in values.into_iter().enumerate() {
        let name = v.get("name").and_then(|n| n.as_str()).unwrap_or("?").to_string();
        match serde_json::from_value::<Record>(v).map_err(|e| e.to_string()).and_then(build) {
            Ok(l) => out.push(l),
            Err(e) => errors.push(format!("Ort {} („{name}“): {e}", i + 1)),
        }
    }
    (out, errors)
}

/// Alle mitgelieferten Orte (Reihenfolge der Datei).
pub fn landmarks() -> &'static [Landmark] {
    static L: OnceLock<Vec<Landmark>> = OnceLock::new();
    L.get_or_init(|| {
        let (l, errors) = parse_places(DATA);
        for e in errors {
            log::warn!("Orte: {e} – übersprungen");
        }
        l
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_place_parses() {
        let (l, errors) = parse_places(DATA);
        assert!(errors.is_empty(), "{errors:#?}");
        assert!(l.len() >= 20);
        let mut keys = std::collections::HashSet::new();
        for p in &l {
            assert!(keys.insert(p.key()), "doppelt: {}", p.name);
            assert!(!p.description.is_empty() && !p.source.is_empty(), "{}", p.name);
            let loc = p.location();
            assert_eq!(loc.max_iter, p.max_iter);
            assert_eq!(loc.julia, p.julia);
        }
        // Julia-Orte gehören zu ihrer Formel und tragen ihr c
        let sm = l.iter().find(|p| p.name == "San-Marco-Drache").unwrap();
        assert_eq!(sm.formula, FormulaId::Mandelbrot);
        assert_eq!(sm.julia, Some((-0.75, 0.0)));
        // Community-Orte (P6): tief, mit Quelle; Lyapunov-Orte tragen ihre Folge
        assert!(l.len() >= 140, "{}", l.len());
        assert!(l.iter().any(|p| p.zoom_log2 > 8000.0), "tiefster Ort fehlt");
        let lyap: Vec<_> = l.iter().filter(|p| p.formula == FormulaId::Lyapunov).collect();
        assert!(!lyap.is_empty() && lyap.iter().any(|p| p.location().lyapunov_seq != "AB"));
    }

    #[test]
    fn every_shipped_place_is_bilingual() {
        let (l, _) = parse_places(DATA);
        let missing: Vec<&str> = l
            .iter()
            .filter(|p| p.name_en.is_empty() || p.description_en.is_empty())
            .map(|p| p.name.as_str())
            .collect();
        assert!(missing.is_empty(), "{} Orte ohne name_en/description_en: {missing:?}", missing.len());
        let sm = l.iter().find(|p| p.name == "San-Marco-Drache").unwrap();
        fz_i18n::with_lang(fz_i18n::Lang::De, || assert_eq!(sm.display_name(), "San-Marco-Drache"));
        fz_i18n::with_lang(fz_i18n::Lang::En, || assert_ne!(sm.display_name(), "San-Marco-Drache"));
    }

    #[test]
    fn zoom_texts() {
        assert!((parse_zoom_log2("128").unwrap() - 7.0).abs() < 1e-12);
        let z = parse_zoom_log2("4.9e123").unwrap();
        assert!((z * std::f64::consts::LOG10_2 - (123.0 + 4.9f64.log10())).abs() < 1e-9);
        assert!(parse_zoom_log2("1E9000").unwrap() > 29_000.0);
        assert!(parse_zoom_log2("1e+5").is_ok());
        assert!(parse_zoom_log2("0").is_err());
        assert!(parse_zoom_log2("-3").is_err());
        assert!(parse_zoom_log2("abc").is_err());
        assert!(parse_zoom_log2("1e999999999").is_err());
    }

    #[test]
    fn loader_is_robust() {
        // Tausende Stellen, gültige und kaputte Einträge gemischt
        let digits: String = std::iter::repeat_n("7", 3000).collect();
        let json = format!(
            r#"[
            {{"name": "Tief", "description": "x", "formula": "mandelbrot", "re": "-0.{digits}", "im": "0.1{digits}",
              "zoom": "3.5e2900", "max_iter": 5000000, "julia": null, "source": "Test", "url": null}},
            {{"name": "Kaputt", "formula": "gibtsnicht", "re": "0", "im": "0", "zoom": "1", "max_iter": 100, "julia": null, "source": "Test"}},
            {{"name": "Julia ohne Modus", "formula": "newton3", "re": "0", "im": "0", "zoom": "1", "max_iter": 100, "julia": ["0.1", "0.2"], "source": "Test"}},
            {{"name": "Schiff", "description": "y", "formula": "burning_ship", "re": "-1.76", "im": "0.03", "zoom": "45",
              "max_iter": 2000, "julia": null, "params": [0, 0, 0, 0], "rotation_deg": 90, "gradient": "Feuer", "source": "Test", "url": "https://example.org"}},
            {{"name": "Fehlt Zoom", "formula": "mandelbrot", "re": "0", "im": "0", "max_iter": 100, "source": "Test"}},
            "kein Objekt"
        ]"#
        );
        let (l, errors) = parse_places(&json);
        assert_eq!(l.len(), 2, "{errors:?}");
        assert_eq!(errors.len(), 4);
        assert!(l[0].location().frac_bits > 9000, "{}", l[0].location().frac_bits);
        assert_eq!(l[1].location().rotation_deg, 90.0);
        assert_eq!(parse_places("kein json").0.len(), 0);
    }
}
