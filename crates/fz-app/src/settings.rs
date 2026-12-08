//! Einstellungen und zuletzt benutzter Zustand (JSON unter `%APPDATA%\Fractalzoom\settings.json`).
//!
//! Robust: Eine kaputte oder fremde Datei führt nie zum Absturz. Unbekannte Felder werden ignoriert,
//! fehlende mit Standardwerten gefüllt; eine unlesbare Datei wird als `settings.json.defekt` beiseite gelegt.

use std::path::Path;

use fz_color::Coloring;
use fz_core::LocationDto;
use serde::{Deserialize, Serialize};

/// Bildgröße (16:9; 240p und 480p mit gerader Breite 426 bzw. 854 wie bei Videoportalen, H.264 braucht
/// gerade Kantenlängen).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Resolution {
    #[serde(rename = "240p")]
    R240,
    #[serde(rename = "480p")]
    R480,
    #[default]
    #[serde(rename = "720p")]
    R720,
    #[serde(rename = "1080p")]
    R1080,
    #[serde(rename = "1440p")]
    R1440,
    #[serde(rename = "4k")]
    R2160,
}

impl Resolution {
    pub const ALL: [Resolution; 6] = [
        Resolution::R240,
        Resolution::R480,
        Resolution::R720,
        Resolution::R1080,
        Resolution::R1440,
        Resolution::R2160,
    ];

    pub fn size(self) -> [u32; 2] {
        match self {
            Resolution::R240 => [426, 240],
            Resolution::R480 => [854, 480],
            Resolution::R720 => [1280, 720],
            Resolution::R1080 => [1920, 1080],
            Resolution::R1440 => [2560, 1440],
            Resolution::R2160 => [3840, 2160],
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Resolution::R240 => "240p",
            Resolution::R480 => "480p",
            Resolution::R720 => "720p",
            Resolution::R1080 => "1080p",
            Resolution::R1440 => "1440p",
            Resolution::R2160 => "4K",
        }
    }
    pub fn long_label(self) -> &'static str {
        match self {
            Resolution::R240 => fz_i18n::tr("240p (426 × 240): sehr klein, am schnellsten"),
            Resolution::R480 => "480p (SD, 854 × 480)",
            Resolution::R720 => "720p (HD, 1280 × 720)",
            Resolution::R1080 => "1080p (Full HD, 1920 × 1080)",
            Resolution::R1440 => "1440p (2K, 2560 × 1440)",
            Resolution::R2160 => "4K (Ultra HD, 3840 × 2160)",
        }
    }
    pub fn from_label(s: &str) -> Option<Resolution> {
        let s = s.trim().to_ascii_lowercase();
        Resolution::ALL
            .into_iter()
            .find(|r| r.label().to_ascii_lowercase() == s || (s == "2160p" && *r == Resolution::R2160))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ComputeChoice {
    #[default]
    Auto,
    Cpu,
}

/// Reiter der Seitenleiste.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Tab {
    #[default]
    Fractals,
    Colors,
    Places,
    View,
}

/// Einstellungen des Dialogs „Bild speichern“.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    pub resolution: Resolution,
    pub supersample: u32,
    pub sixteen_bit: bool,
    /// Zielordner; `None` = Bilder\Fractalzoom.
    pub folder: Option<String>,
}

impl Default for ExportSettings {
    fn default() -> Self {
        ExportSettings { resolution: Resolution::R2160, supersample: 2, sixteen_bit: false, folder: None }
    }
}

/// Innenerkennung (P5, `docs/entwurf/v2-funktionen.md` §1.6): Innenpunkte enden früh, statt bis zur
/// Höchstzahl der Iterationen zu laufen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InteriorChoice {
    #[default]
    Auto,
    On,
    Off,
}

/// Sprache der Oberfläche. „Automatisch“ folgt der Windows-Anzeigesprache (Deutsch für `de-*`, sonst
/// Englisch); `FZ_LANG=de|en` geht beim Start vor (für Tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageChoice {
    #[default]
    Auto,
    De,
    En,
}

impl LanguageChoice {
    /// Die Sprache, die diese Wahl bedeutet (bei „Automatisch“: `FZ_LANG` bzw. Windows).
    pub fn resolve(self) -> fz_i18n::Lang {
        match self {
            LanguageChoice::Auto => fz_i18n::auto_lang(),
            LanguageChoice::De => fz_i18n::Lang::De,
            LanguageChoice::En => fz_i18n::Lang::En,
        }
    }

    /// Aus der Automatik (`auto`, `de`, `en`).
    pub fn from_code(s: &str) -> Option<LanguageChoice> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "automatisch" => Some(LanguageChoice::Auto),
            other => fz_i18n::Lang::from_code(other).map(|l| match l {
                fz_i18n::Lang::De => LanguageChoice::De,
                fz_i18n::Lang::En => LanguageChoice::En,
            }),
        }
    }
}

/// Alles, was zwischen zwei Starts erhalten bleibt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// CPU-Threads für die Engine; 0 = automatisch.
    pub cpu_threads: usize,
    pub compute: ComputeChoice,
    /// Zielzeit je GPU-Auftrag beim Bedienen (ms).
    pub interactive_submit_ms: f32,
    /// „Tiefzoom: Schnell“ (kleine Fehler möglich) statt „Genau“ (Standard).
    pub fast_deep_zoom: bool,
    /// Innenerkennung (P5): Automatisch (Standard), Ein, Aus.
    pub interior_detection: InteriorChoice,
    /// Skalierung der Oberfläche (1.0 = Windows-Vorgabe).
    pub ui_scale: f32,
    pub theme: ThemeChoice,
    /// Auflösung beim Erkunden.
    pub explore_resolution: Resolution,
    /// Iterationen automatisch an die Tiefe anpassen.
    pub auto_iterations: bool,
    /// Ersthinweis noch zeigen.
    pub show_start_hint: bool,
    pub side_panel_open: bool,
    pub tab: Tab,
    pub export: ExportSettings,
    /// Ort und Farben beim Beenden (werden beim Start wiederhergestellt).
    pub last_location: Option<LocationDto>,
    pub last_coloring: Option<Coloring>,
    /// Geschwindigkeit von „Farben laufen lassen“ (Durchläufe pro Sekunde).
    pub color_cycle_speed: f32,
    /// Reiter „Orte“: Orte aller Fraktale zeigen (sonst nur die des aktuellen Fraktals).
    pub places_all_formulas: bool,
    /// Entdecken: Interessant-Karte über dem Bild (Taste H).
    pub interest_map: bool,
    /// Expertenmodus: Fachangaben (Periode, Präperiode, Multiplikator, Atom-Domäne) in den
    /// Entdecken-Werkzeugen zeigen (Entscheidung P7: standardmäßig aus).
    pub expert_mode: bool,
    /// Sprache der Oberfläche (Automatisch, Deutsch, English).
    pub language: LanguageChoice,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: 1,
            cpu_threads: 0,
            compute: ComputeChoice::Auto,
            interactive_submit_ms: 16.0,
            fast_deep_zoom: false,
            interior_detection: InteriorChoice::Auto,
            ui_scale: 1.0,
            theme: ThemeChoice::Dark,
            explore_resolution: Resolution::R720,
            auto_iterations: true,
            show_start_hint: true,
            side_panel_open: true,
            tab: Tab::Fractals,
            export: ExportSettings::default(),
            last_location: None,
            last_coloring: None,
            color_cycle_speed: 0.05,
            places_all_formulas: false,
            interest_map: false,
            expert_mode: false,
            language: LanguageChoice::Auto,
        }
    }
}

impl Settings {
    /// Werte in gültige Bereiche bringen (nach dem Laden fremder/alter Dateien).
    pub fn sanitize(&mut self) {
        self.cpu_threads = self.cpu_threads.min(256);
        if !self.interactive_submit_ms.is_finite() {
            self.interactive_submit_ms = 16.0;
        }
        self.interactive_submit_ms = self.interactive_submit_ms.clamp(4.0, 100.0);
        if !self.ui_scale.is_finite() {
            self.ui_scale = 1.0;
        }
        self.ui_scale = self.ui_scale.clamp(0.6, 2.5);
        self.export.supersample = self.export.supersample.clamp(1, 4);
        if !self.color_cycle_speed.is_finite() {
            self.color_cycle_speed = 0.05;
        }
        self.color_cycle_speed = self.color_cycle_speed.clamp(0.002, 2.0);
        if let Some(c) = &mut self.last_coloring {
            sanitize_coloring(c);
        }
    }

    /// Lädt die Einstellungen. Fehlt die Datei → Standard ohne Meldung. Ist sie kaputt → Standard,
    /// die Datei wird umbenannt, und es kommt eine Meldung für die Oberfläche zurück.
    pub fn load(path: &Path) -> (Settings, Option<String>) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), None),
            Err(e) => return (Settings::default(), Some(fz_i18n::trf!("Einstellungen nicht lesbar: {}", e))),
        };
        match serde_json::from_slice::<Settings>(&bytes) {
            Ok(mut s) => {
                s.sanitize();
                (s, None)
            }
            Err(e) => {
                let bak = path.with_extension("json.defekt");
                let _ = std::fs::rename(path, &bak);
                log::warn!("Einstellungen beschädigt ({e}), beiseitegelegt als {}", bak.display());
                (
                    Settings::default(),
                    Some(fz_i18n::tr("Die Einstellungen waren beschädigt und wurden auf Standardwerte zurückgesetzt.").into()),
                )
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::paths::atomic_write(path, &json).map_err(|e| fz_i18n::trf!("Einstellungen nicht gespeichert: {}", e))
    }
}

/// Bringt eine Färbung aus einer Datei in gültige Bereiche (keine NaN, Dichte > 0, mindestens 1 Punkt).
pub fn sanitize_coloring(c: &mut Coloring) {
    if !c.density.is_finite() || c.density <= 0.0 {
        c.density = 1.0;
    }
    c.density = c.density.clamp(0.01, 1000.0);
    if !c.offset.is_finite() {
        c.offset = 0.0;
    }
    c.offset = c.offset.rem_euclid(1.0);
    if !c.edge_width.is_finite() || c.edge_width < 0.0 {
        c.edge_width = 0.0;
    }
    c.edge_width = c.edge_width.min(64.0);
    if !c.newton_shading.is_finite() {
        c.newton_shading = 1.0;
    }
    c.newton_shading = c.newton_shading.clamp(0.0, 4.0);
    // Felder der Färbung V2 (Iterationsmodus, Bänder, Regeln, Relief, Leuchten, Nachbearbeitung)
    c.sanitize_v2();
    c.gradient.stops.retain(|s| s.pos.is_finite());
    for s in &mut c.gradient.stops {
        s.pos = s.pos.rem_euclid(1.0);
    }
    if c.gradient.stops.is_empty() {
        c.gradient = fz_color::presets::default_gradient();
    }
    c.gradient.stops.truncate(64);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("fz-settings-test-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d.join("settings.json")
    }

    #[test]
    fn missing_file_gives_defaults_silently() {
        let p = tmp("missing");
        let _ = std::fs::remove_file(&p);
        let (s, msg) = Settings::load(&p);
        assert_eq!(s, Settings::default());
        assert!(msg.is_none());
    }

    #[test]
    fn corrupt_file_resets_and_reports() {
        let p = tmp("corrupt");
        std::fs::write(&p, b"{ das ist kein JSON").unwrap();
        let (s, msg) = Settings::load(&p);
        assert_eq!(s, Settings::default());
        assert!(msg.unwrap().contains("beschädigt"));
        assert!(!p.exists(), "kaputte Datei wird beiseite gelegt");
        assert!(p.with_extension("json.defekt").exists());
    }

    #[test]
    fn partial_and_out_of_range_values_are_fixed() {
        let p = tmp("partial");
        std::fs::write(
            &p,
            br#"{"ui_scale": 99.0, "export": {"supersample": 17}, "unbekannt": 5, "explore_resolution": "1440p"}"#,
        )
        .unwrap();
        let (s, msg) = Settings::load(&p);
        assert!(msg.is_none());
        assert_eq!(s.ui_scale, 2.5);
        assert_eq!(s.export.supersample, 4);
        assert_eq!(s.explore_resolution, Resolution::R1440);
        assert!(s.auto_iterations, "fehlende Felder = Standard");
    }

    #[test]
    fn roundtrip() {
        let p = tmp("roundtrip");
        let s = Settings {
            theme: ThemeChoice::Light,
            last_location: Some(fz_core::Location::default_for(fz_core::FormulaId::BurningShip).to_dto()),
            last_coloring: Some(Coloring::default()),
            ..Default::default()
        };
        s.save(&p).unwrap();
        let (back, msg) = Settings::load(&p);
        assert!(msg.is_none());
        assert_eq!(back, s);
    }

    #[test]
    fn coloring_sanitize() {
        let mut c = Coloring { density: f32::NAN, offset: 3.25, ..Default::default() };
        c.gradient.stops.clear();
        sanitize_coloring(&mut c);
        assert_eq!(c.density, 1.0);
        assert!((c.offset - 0.25).abs() < 1e-6);
        assert!(!c.gradient.stops.is_empty());
    }

    #[test]
    fn resolution_labels() {
        assert_eq!(Resolution::from_label("4K"), Some(Resolution::R2160));
        assert_eq!(Resolution::from_label("1080p"), Some(Resolution::R1080));
        assert_eq!(Resolution::from_label("8K"), None);
        assert_eq!(Resolution::R1440.size(), [2560, 1440]);
        assert_eq!(Resolution::from_label("240p"), Some(Resolution::R240));
        assert_eq!(Resolution::from_label("480P"), Some(Resolution::R480));
        // Alle Größen gerade (H.264) und fast genau 16:9
        for r in Resolution::ALL {
            let [w, h] = r.size();
            assert!(w % 2 == 0 && h % 2 == 0, "{}", r.label());
            assert!((w as f64 / h as f64 - 16.0 / 9.0).abs() < 0.01, "{}", r.label());
        }
        // Gespeicherte Werte bleiben lesbar
        let v: Resolution = serde_json::from_str("\"480p\"").unwrap();
        assert_eq!(v, Resolution::R480);
    }
}
