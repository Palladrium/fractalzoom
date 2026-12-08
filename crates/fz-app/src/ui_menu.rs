//! Menü „☰ Menü“ in der Werkzeugleiste: **alle** Funktionen in Gruppen, jeweils mit Tastenkürzel
//! (Roadmap V2, N4). Auch Mausgesten (Rahmen-Zoom, Alt+Klick für Julia) sind hier als Einträge zu
//! finden: Sie schalten einen Modus ein, in dem der nächste Zug bzw. Klick ins Bild die Geste
//! ausführt.

use eframe::egui::{self, RichText};
use fz_core::formula::FORMULAS;
use fz_core::{Category, FormulaId};

use crate::app::{App, Dialog};
use crate::settings::{Resolution, Tab, ThemeChoice};
use crate::theme::{self, icon};

/// Was im Menü gewählt wurde (ausgeführt nach dem Zeichnen).
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    SaveImage,
    Video,
    OpenLocation,
    SaveLocation,
    CopyLocation,
    PasteLocation,
    OpenDataFolder,
    OpenLog,
    Quit,
    TogglePanel,
    ToggleFullscreen,
    Resolution(Resolution),
    Theme(ThemeChoice),
    RotateLeft,
    RotateRight,
    ResetRotation,
    AutoIterations(bool),
    MoreIterations,
    FewerIterations,
    Settings,
    Back,
    Forward,
    Home,
    ZoomIn,
    ZoomOut,
    Pan(f64, f64),
    BoxZoom,
    ToggleJulia,
    PickJulia,
    Formula(FormulaId),
    Tab(Tab),
    Discover,
    Minibrot,
    /// Entdecken V2: „Was ist hier?“ (I)
    WhatIsHere,
    /// „Form verdoppeln“ (F): Klick-Werkzeug
    DoubleShape,
    /// „Zum Spiralzentrum“ (S)
    Spiral,
    /// Spiralflug an/aus (Umschalt+S)
    SpiralFlight,
    /// Interessant-Karte an/aus (H)
    InterestMap,
    /// Expertenmodus an/aus
    ExpertMode,
    /// Welle 2: Vielfalt-Galerie (G)
    Gallery,
    /// Welle 2: Autopilot an/aus (A)
    Autopilot,
    /// Welle 2: „Symmetrie aufbauen“ an/aus (B)
    BuildSymmetry,
    /// Welle 2: letzten Autopilot-Flug als Video
    FlightVideo,
    Bookmark,
    RandomColors,
    ColorCycle(bool),
    Preset(String),
    /// Stil (ganze Färbung) aus `fz_color::presets::looks()`, Schlüssel wie `kupfer-relief`.
    Look(String),
    ReverseGradient,
    Help,
    StartHint,
    Notices,
    About,
}

/// Menüeintrag mit Symbol, Text und Tastenkürzel (rechts, gedämpft).
fn item(ui: &mut egui::Ui, glyph: &str, text: &str, shortcut: &str, enabled: bool) -> egui::Response {
    let label = if glyph.is_empty() { text.to_string() } else { format!("{glyph}  {text}") };
    let mut b = egui::Button::new(label).frame_when_inactive(false);
    if !shortcut.is_empty() {
        b = b.shortcut_text(RichText::new(shortcut).size(12.0));
    }
    ui.add_enabled(enabled, b)
}

/// Eintrag zum Ein-/Ausschalten (Häkchen davor).
fn check(ui: &mut egui::Ui, on: bool, text: &str, shortcut: &str) -> egui::Response {
    let glyph = if on { icon::CHECK_SQUARE } else { icon::SQUARE };
    item(ui, glyph, text, shortcut, true)
}

impl App {
    /// Der Menüknopf (in der Werkzeugleiste).
    pub fn main_menu_button(&mut self, ui: &mut egui::Ui) {
        let mut act: Option<MenuAction> = None;
        let button = egui::Button::new(RichText::new(format!("{}  Menü", icon::LIST)))
            .min_size(egui::vec2(0.0, 32.0))
            .corner_radius(egui::CornerRadius::same(theme::RADIUS));
        let r = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            ui.set_min_width(300.0);
            self.menu_contents(ui, &mut act);
        });
        r.0.on_hover_text("Alle Funktionen mit ihren Tastenkürzeln");
        if let Some(a) = act {
            let ctx = ui.ctx().clone();
            self.run_menu_action(&ctx, a);
        }
    }

    fn menu_contents(&mut self, ui: &mut egui::Ui, act: &mut Option<MenuAction>) {
        let mut extra: Option<MenuAction> = None;
        let mut set = |a: MenuAction, r: egui::Response| {
            if r.clicked() {
                *act = Some(a);
            }
        };
        ui.menu_button(format!("{}  Datei", icon::FILE), |ui| {
            set(MenuAction::SaveImage, item(ui, icon::DOWNLOAD_SIMPLE, "Bild speichern …", "Strg+S", true));
            set(MenuAction::Video, item(ui, icon::FILM_STRIP, "Zoomvideo erstellen …", "", true));
            ui.separator();
            set(MenuAction::OpenLocation, item(ui, icon::FOLDER_OPEN, "Ort öffnen (auch PNG) …", "Strg+O", true));
            set(MenuAction::SaveLocation, item(ui, icon::FLOPPY_DISK, "Ort speichern unter …", "Strg+Umschalt+S", true));
            set(MenuAction::CopyLocation, item(ui, icon::COPY, "Ort kopieren", "Strg+C", true));
            set(MenuAction::PasteLocation, item(ui, icon::CLIPBOARD_TEXT, "Ort einfügen", "Strg+V", true));
            ui.separator();
            set(MenuAction::OpenDataFolder, item(ui, icon::FOLDER, "Datenordner öffnen", "", true));
            set(MenuAction::OpenLog, item(ui, icon::FILE_TEXT, "Protokoll öffnen (fractalzoom.log)", "", true));
            ui.separator();
            set(MenuAction::Quit, item(ui, icon::SIGN_OUT, "Beenden", "Alt+F4", true));
        });
        ui.menu_button(format!("{}  Ansicht", icon::MONITOR), |ui| {
            set(MenuAction::TogglePanel, check(ui, self.settings.side_panel_open, "Seitenleiste", "P"));
            let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
            set(MenuAction::ToggleFullscreen, check(ui, full, "Vollbild", "F11"));
            ui.menu_button(format!("{}  Auflösung beim Erkunden", icon::FRAME_CORNERS), |ui| {
                for r in Resolution::ALL {
                    let on = self.settings.explore_resolution == r;
                    let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                    set(MenuAction::Resolution(r), item(ui, g, r.long_label(), "", true));
                }
            });
            let dark = self.settings.theme == ThemeChoice::Dark;
            set(
                MenuAction::Theme(if dark { ThemeChoice::Light } else { ThemeChoice::Dark }),
                item(ui, if dark { icon::SUN } else { icon::MOON }, if dark { "Helles Design" } else { "Dunkles Design" }, "", true),
            );
            ui.separator();
            set(MenuAction::RotateLeft, item(ui, icon::ARROW_COUNTER_CLOCKWISE, "Nach links drehen (15°)", "Q", true));
            set(MenuAction::RotateRight, item(ui, icon::ARROW_CLOCKWISE, "Nach rechts drehen (15°)", "W", true));
            set(
                MenuAction::ResetRotation,
                item(ui, icon::ARROWS_COUNTER_CLOCKWISE, "Drehung zurücksetzen", "", self.loc.rotation_deg != 0.0),
            );
            ui.separator();
            set(
                MenuAction::AutoIterations(!self.settings.auto_iterations),
                check(ui, self.settings.auto_iterations, "Iterationen automatisch", ""),
            );
            set(MenuAction::MoreIterations, item(ui, icon::PLUS, "Mehr Details (doppelte Iterationen)", "", true));
            set(MenuAction::FewerIterations, item(ui, icon::MINUS, "Schneller (halbe Iterationen)", "", true));
            ui.separator();
            set(MenuAction::Settings, item(ui, icon::GEAR_SIX, "Einstellungen …", "", true));
        });
        ui.menu_button(format!("{}  Navigation", icon::COMPASS), |ui| {
            set(MenuAction::Back, item(ui, icon::ARROW_LEFT, "Zurück", "Rücktaste, Alt+←", self.history.can_back()));
            set(MenuAction::Forward, item(ui, icon::ARROW_RIGHT, "Vor", "Alt+→, Strg+Y", self.history.can_forward()));
            set(MenuAction::Home, item(ui, icon::HOUSE, "Gesamtansicht", "Pos1", true));
            ui.separator();
            set(MenuAction::ZoomIn, item(ui, icon::MAGNIFYING_GLASS_PLUS, "Hineinzoomen", "+, Mausrad", true));
            set(MenuAction::ZoomOut, item(ui, icon::MAGNIFYING_GLASS_MINUS, "Herauszoomen", "−, Rechtsklick", true));
            set(MenuAction::BoxZoom, item(ui, icon::SELECTION, "Rahmen aufziehen und hineinzoomen", "Umschalt+Ziehen", true));
            ui.menu_button(format!("{}  Verschieben", icon::ARROWS_OUT_CARDINAL), |ui| {
                set(MenuAction::Pan(1.0, 0.0), item(ui, icon::ARROW_LEFT, "Nach links", "←", true));
                set(MenuAction::Pan(-1.0, 0.0), item(ui, icon::ARROW_RIGHT, "Nach rechts", "→", true));
                set(MenuAction::Pan(0.0, 1.0), item(ui, icon::ARROW_UP, "Nach oben", "↑", true));
                set(MenuAction::Pan(0.0, -1.0), item(ui, icon::ARROW_DOWN, "Nach unten", "↓", true));
                theme::hint(ui, "Mit Umschalt: feiner. Oder einfach ziehen.");
            });
            ui.separator();
            let info = self.loc.formula.info();
            let julia_ok = info.julia_capable && !info.pixel_is_z0;
            let in_julia = self.loc.julia.is_some() && julia_ok;
            set(
                MenuAction::ToggleJulia,
                item(
                    ui,
                    icon::FLOWER_LOTUS,
                    if in_julia { "Julia-Modus verlassen" } else { "Julia-Modus (Bildmitte)" },
                    "J",
                    julia_ok,
                ),
            );
            set(
                MenuAction::PickJulia,
                item(ui, icon::CURSOR_CLICK, "Julia-Menge zu einem Punkt wählen …", "Alt+Klick", julia_ok && !in_julia),
            );
        });
        ui.menu_button(format!("{}  Fraktal", icon::POLYGON), |ui| {
            for cat in Category::ALL {
                ui.menu_button(cat.name_de(), |ui| {
                    for f in FORMULAS.iter().filter(|f| f.category == cat) {
                        let on = f.id == self.loc.formula;
                        let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                        set(MenuAction::Formula(f.id), item(ui, g, f.name, "", true).on_hover_text(f.description));
                    }
                });
            }
            ui.separator();
            set(MenuAction::Tab(Tab::Fractals), item(ui, icon::SQUARES_FOUR, "Vorschaubilder und Regler (Reiter „Fraktale“)", "", true));
        });
        ui.menu_button(format!("{}  Entdecken", icon::SPARKLE), |ui| {
            self.discover_menu_items(ui, &mut extra);
            ui.separator();
            set(
                MenuAction::ExpertMode,
                check(ui, self.settings.expert_mode, "Expertenmodus (Perioden, Multiplikator)", ""),
            );
            ui.separator();
            set(MenuAction::Bookmark, item(ui, icon::BOOKMARK_SIMPLE, "Diesen Ort merken", "Strg+B", true));
            set(MenuAction::Tab(Tab::Places), item(ui, icon::MAP_PIN, "Orte und meine Fundorte (Reiter „Orte“)", "", true));
        });
        ui.menu_button(format!("{}  Farben", icon::PALETTE), |ui| {
            set(MenuAction::RandomColors, item(ui, icon::SHUFFLE, "Zufällige Farben", "R", true));
            set(MenuAction::ColorCycle(!self.color_cycle), check(ui, self.color_cycle, "Farben laufen lassen", "Esc beendet"));
            set(MenuAction::ReverseGradient, item(ui, icon::ARROWS_LEFT_RIGHT, "Verlauf umkehren", "", true));
            ui.menu_button(format!("{}  Stile", icon::MAGIC_WAND), |ui| {
                for look in fz_color::presets::looks() {
                    let on = self.coloring == look.coloring;
                    let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                    set(MenuAction::Look(look.key.to_string()), item(ui, g, look.name, "", true).on_hover_text(look.description));
                }
            });
            ui.menu_button(format!("{}  Vorlagen", icon::SWATCHES), |ui| {
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for grad in fz_color::presets::all().into_iter().chain(fz_color::presets::v2_gradients()) {
                        let on = self.coloring.gradient.name == grad.name;
                        let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                        set(MenuAction::Preset(grad.name.to_string()), item(ui, g, &grad.name, "", true));
                    }
                });
            });
            ui.separator();
            set(MenuAction::Tab(Tab::Colors), item(ui, icon::SLIDERS_HORIZONTAL, "Alle Farbeinstellungen (Reiter „Farben“)", "", true));
        });
        ui.menu_button(format!("{}  Hilfe", icon::QUESTION), |ui| {
            set(MenuAction::Help, item(ui, icon::QUESTION, "Hilfe und Tastenkürzel", "F1", true));
            set(MenuAction::StartHint, item(ui, icon::HAND_WAVING, "Willkommenshinweis zeigen", "", true));
            set(MenuAction::Notices, item(ui, icon::FILE_HTML, "Lizenzhinweise öffnen", "", true));
            set(MenuAction::About, item(ui, icon::INFO, "Über Fractalzoom", "", true));
        });
        if extra.is_some() {
            *act = extra;
        }
    }

    /// Führt eine Menü-Aktion aus (auch für die Automatik).
    pub fn run_menu_action(&mut self, ctx: &egui::Context, a: MenuAction) {
        let [w, h] = self.explore_size();
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        match a {
            MenuAction::SaveImage => self.open_export_dialog(),
            MenuAction::Video => self.open_video_dialog(),
            MenuAction::OpenLocation => self.open_location_dialog(),
            MenuAction::SaveLocation => self.save_location_dialog(),
            MenuAction::CopyLocation => self.copy_location(ctx),
            MenuAction::PasteLocation => {
                self.paste_pending = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            MenuAction::OpenDataFolder => crate::paths::reveal_in_explorer(&self.paths.root),
            MenuAction::OpenLog => {
                let log = self.paths.root.join("fractalzoom.log");
                if !crate::win::open_with_default_app(&log) {
                    crate::paths::reveal_in_explorer(&self.paths.root);
                }
            }
            MenuAction::Quit => self.quit_requested = true,
            MenuAction::TogglePanel => self.settings.side_panel_open = !self.settings.side_panel_open,
            MenuAction::ToggleFullscreen => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
            }
            MenuAction::Resolution(r) => self.set_explore_resolution(r),
            MenuAction::Theme(t) => self.settings.theme = t,
            MenuAction::RotateLeft => self.rotate_by(15.0),
            MenuAction::RotateRight => self.rotate_by(-15.0),
            MenuAction::ResetRotation => {
                self.begin_change();
                self.loc.rotation_deg = 0.0;
            }
            MenuAction::AutoIterations(on) => {
                self.settings.auto_iterations = on;
                if on {
                    self.autoiter.reset();
                }
                self.view_dirty = true;
            }
            MenuAction::MoreIterations => self.scale_iterations(true),
            MenuAction::FewerIterations => self.scale_iterations(false),
            MenuAction::Settings => self.dialog = Dialog::Settings,
            MenuAction::Back => self.go_back(),
            MenuAction::Forward => self.go_forward(),
            MenuAction::Home => self.go_home(),
            MenuAction::ZoomIn => self.zoom_at_animated(cx, cy, 2.0),
            MenuAction::ZoomOut => self.zoom_at_animated(cx, cy, 0.5),
            MenuAction::Pan(dx, dy) => {
                let s = 0.1 * h as f64;
                self.pan_content(dx * s, dy * s);
            }
            MenuAction::BoxZoom => {
                self.canvas.mode = crate::app::CanvasMode::BoxZoom;
                self.toasts.info("Ziehe jetzt im Bild einen Rahmen auf (Esc bricht ab).");
            }
            MenuAction::ToggleJulia => self.toggle_julia(),
            MenuAction::PickJulia => {
                self.canvas.mode = crate::app::CanvasMode::PickJulia;
                self.toasts.info("Klicke jetzt auf einen Punkt im Bild: Seine Julia-Menge wird gezeigt (Esc bricht ab).");
            }
            MenuAction::Formula(f) => {
                if f != self.loc.formula || self.loc.julia.is_some() {
                    self.set_formula(f);
                }
            }
            MenuAction::Tab(t) => {
                self.settings.tab = t;
                self.settings.side_panel_open = true;
            }
            MenuAction::Discover => self.open_suggestions(),
            MenuAction::Minibrot => self.start_minibrot(),
            MenuAction::WhatIsHere => self.toggle_structures(),
            MenuAction::DoubleShape => self.start_double_pick(),
            MenuAction::Spiral => self.start_spiral(),
            MenuAction::SpiralFlight => self.toggle_spiral_flight(),
            MenuAction::InterestMap => self.toggle_heat_map(),
            MenuAction::ExpertMode => self.settings.expert_mode = !self.settings.expert_mode,
            MenuAction::Gallery => self.toggle_gallery(),
            MenuAction::Autopilot => self.toggle_autopilot(),
            MenuAction::BuildSymmetry => self.toggle_morph(),
            MenuAction::FlightVideo => self.flight_to_video(),
            MenuAction::Bookmark => self.add_bookmark(None),
            MenuAction::RandomColors => self.random_colors(),
            MenuAction::ColorCycle(on) => self.color_cycle = on,
            MenuAction::Preset(name) => {
                if let Some(g) = fz_color::presets::by_name(&name) {
                    let mut c = self.coloring.clone();
                    c.gradient = g;
                    self.set_coloring(c);
                }
            }
            MenuAction::Look(key) => {
                if let Some(l) = fz_color::presets::looks().into_iter().find(|l| l.key == key) {
                    self.grad_edit.selected = None;
                    self.set_coloring(l.coloring);
                    self.toasts.info(format!("Stil „{}“", l.name));
                }
            }
            MenuAction::ReverseGradient => {
                let mut c = self.coloring.clone();
                crate::gradient_edit::reverse(&mut c.gradient);
                self.set_coloring(c);
            }
            MenuAction::Help => self.dialog = Dialog::Help,
            MenuAction::StartHint => self.settings.show_start_hint = true,
            MenuAction::Notices => self.open_notices(),
            MenuAction::About => self.dialog = Dialog::About,
        }
    }

    /// Dreht das Bild um `deg` Grad (positiv = links herum).
    pub fn rotate_by(&mut self, deg: f64) {
        self.begin_change();
        self.loc.rotation_deg = (self.loc.rotation_deg + deg).rem_euclid(360.0);
    }

    /// Iterationen verdoppeln bzw. halbieren (schaltet die Automatik aus).
    pub fn scale_iterations(&mut self, more: bool) {
        self.settings.auto_iterations = false;
        self.begin_change();
        self.loc.max_iter =
            if more { self.loc.max_iter.saturating_mul(2).min(1_000_000_000) } else { (self.loc.max_iter / 2).max(16) };
    }

    /// Julia-Modus an/aus (Taste J).
    pub fn toggle_julia(&mut self) {
        if self.loc.julia.is_some() && !self.loc.formula.info().pixel_is_z0 {
            self.leave_julia();
        } else {
            let c = self.julia_param_for_toggle();
            self.enter_julia(c);
        }
    }
}

/// Menü-Aktion ohne Parameter nach Namen (Automatik).
pub fn action_by_name(name: &str) -> Option<MenuAction> {
    use MenuAction::*;
    // Stil nach Schlüssel: „Stil:kupfer-relief“
    if let Some(key) = name.strip_prefix("Stil:") {
        return fz_color::presets::looks().iter().any(|l| l.key == key).then(|| Look(key.to_string()));
    }
    Some(match name {
        "SaveImage" => SaveImage,
        "Video" => Video,
        "CopyLocation" => CopyLocation,
        "TogglePanel" => TogglePanel,
        "RotateLeft" => RotateLeft,
        "RotateRight" => RotateRight,
        "ResetRotation" => ResetRotation,
        "MoreIterations" => MoreIterations,
        "FewerIterations" => FewerIterations,
        "Settings" => Settings,
        "Back" => Back,
        "Forward" => Forward,
        "Home" => Home,
        "ZoomIn" => ZoomIn,
        "ZoomOut" => ZoomOut,
        "BoxZoom" => BoxZoom,
        "ToggleJulia" => ToggleJulia,
        "PickJulia" => PickJulia,
        "Discover" => Discover,
        "Minibrot" => Minibrot,
        "WhatIsHere" => WhatIsHere,
        "DoubleShape" => DoubleShape,
        "Spiral" => Spiral,
        "SpiralFlight" => SpiralFlight,
        "InterestMap" => InterestMap,
        "ExpertMode" => ExpertMode,
        "Gallery" => Gallery,
        "Autopilot" => Autopilot,
        "BuildSymmetry" => BuildSymmetry,
        "FlightVideo" => FlightVideo,
        "Bookmark" => Bookmark,
        "RandomColors" => RandomColors,
        "ReverseGradient" => ReverseGradient,
        "Help" => Help,
        "StartHint" => StartHint,
        "About" => About,
        _ => return None,
    })
}

/// Alle Menü-Aktionen mit Tastenkürzel, für die Hilfe (F1): (Gruppe, Funktion, Kürzel).
pub const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("Datei", "Bild speichern", "Strg+S"),
    ("Datei", "Ort öffnen (auch PNG)", "Strg+O"),
    ("Datei", "Ort speichern unter", "Strg+Umschalt+S"),
    ("Datei", "Ort kopieren / einfügen", "Strg+C / Strg+V"),
    ("Ansicht", "Seitenleiste ein/aus", "P"),
    ("Ansicht", "Vollbild", "F11"),
    ("Ansicht", "Drehen links / rechts (15°)", "Q / W"),
    ("Navigation", "Zoomen an der Mausposition", "Mausrad"),
    ("Navigation", "Verschieben", "Ziehen, Pfeiltasten (Umschalt: fein)"),
    ("Navigation", "4× hinein, Stelle in die Mitte", "Doppelklick"),
    ("Navigation", "4× heraus", "Rechtsklick, Mittelklick"),
    ("Navigation", "Hinein / heraus (2×)", "+ / −"),
    ("Navigation", "Rahmen aufziehen", "Umschalt+Ziehen"),
    ("Navigation", "Zurück / Vor", "Rücktaste, Alt+←, Strg+Z / Alt+→, Strg+Y"),
    ("Navigation", "Gesamtansicht", "Pos1"),
    ("Navigation", "Julia-Menge zu einem Punkt", "Alt+Klick"),
    ("Navigation", "Julia-Modus an/aus", "J"),
    ("Entdecken", "Vorschläge in der Nähe", "E"),
    ("Entdecken", "Minibrot: Ziel wählen (Julia-Form, Form verdoppeln, Minibrot)", "M"),
    ("Entdecken", "Zielwahl: Karte 1, 2, 3", "1 / 2 / 3"),
    ("Entdecken", "Was ist hier? (Minibrots und Spiralen markieren)", "I"),
    ("Entdecken", "Form verdoppeln (dann in die Form klicken)", "F"),
    ("Entdecken", "Zum Spiralzentrum", "S"),
    ("Entdecken", "Spiralflug an/aus", "Umschalt+S"),
    ("Entdecken", "Interessant-Karte an/aus", "H"),
    ("Entdecken", "Vielfalt-Galerie (viele verschiedene Stellen)", "G"),
    ("Entdecken", "Autopilot an/aus", "A"),
    ("Entdecken", "Autopilot: Gefällt mir / Zurück / Pause", "L / Rücktaste / Leertaste"),
    ("Entdecken", "Symmetrie aufbauen (Vorschläge: 1–6)", "B"),
    ("Entdecken", "Diesen Ort merken", "Strg+B"),
    ("Farben", "Zufällige Farben", "R"),
    ("Allgemein", "Dialog, Vorschläge, Modus oder Farbanimation beenden", "Esc"),
    ("Hilfe", "Hilfe", "F1"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_list_is_complete_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for (g, f, k) in SHORTCUTS {
            assert!(!g.is_empty() && !f.is_empty() && !k.is_empty());
            assert!(seen.insert(*f), "doppelt: {f}");
        }
        // Jede Taste aus handle_shortcuts steht in der Liste
        let all: String = SHORTCUTS.iter().map(|(_, _, k)| *k).collect::<Vec<_>>().join(" ");
        for key in ["Strg+S", "Strg+O", "Strg+Umschalt+S", "Strg+C", "Strg+V", "P", "F11", "Q", "W", "Pos1", "J", "E", "M", "Strg+B", "R", "Esc", "F1", "Alt+Klick", "Umschalt+Ziehen", "I", "F", "S", "Umschalt+S", "H", "G", "A", "B", "L", "Leertaste"] {
            assert!(all.contains(key), "fehlt: {key}");
        }
    }
}
