//! Menü „☰ Menü“ in der Werkzeugleiste: **alle** Funktionen in Gruppen, jeweils mit Tastenkürzel
//! (Roadmap V2, N4). Auch Mausgesten (Rahmen-Zoom, Alt+Klick für Julia) sind hier als Einträge zu
//! finden: Sie schalten einen Modus ein, in dem der nächste Zug bzw. Klick ins Bild die Geste
//! ausführt.

use eframe::egui::{self, RichText};
use fz_core::formula::FORMULAS;
use fz_core::{Category, FormulaId};
use fz_i18n::{n_, tr, trf};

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
        let button = egui::Button::new(RichText::new(format!("{}  {}", icon::LIST, tr("Menü"))))
            .min_size(egui::vec2(0.0, 32.0))
            .corner_radius(egui::CornerRadius::same(theme::RADIUS));
        let r = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            ui.set_min_width(300.0);
            self.menu_contents(ui, &mut act);
        });
        r.0.on_hover_text(tr("Alle Funktionen mit ihren Tastenkürzeln"));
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
        ui.menu_button(format!("{}  {}", icon::FILE, tr("Datei")), |ui| {
            set(MenuAction::SaveImage, item(ui, icon::DOWNLOAD_SIMPLE, tr("Bild speichern …"), tr("Strg+S"), true));
            set(MenuAction::Video, item(ui, icon::FILM_STRIP, tr("Zoomvideo erstellen …"), "", true));
            ui.separator();
            set(
                MenuAction::OpenLocation,
                item(ui, icon::FOLDER_OPEN, tr("Ort öffnen (auch PNG) …"), tr("Strg+O"), true),
            );
            set(
                MenuAction::SaveLocation,
                item(ui, icon::FLOPPY_DISK, tr("Ort speichern unter …"), tr("Strg+Umschalt+S"), true),
            );
            set(MenuAction::CopyLocation, item(ui, icon::COPY, tr("Ort kopieren"), tr("Strg+C"), true));
            set(MenuAction::PasteLocation, item(ui, icon::CLIPBOARD_TEXT, tr("Ort einfügen"), tr("Strg+V"), true));
            ui.separator();
            set(MenuAction::OpenDataFolder, item(ui, icon::FOLDER, tr("Datenordner öffnen"), "", true));
            set(MenuAction::OpenLog, item(ui, icon::FILE_TEXT, tr("Protokoll öffnen (fractalzoom.log)"), "", true));
            ui.separator();
            set(MenuAction::Quit, item(ui, icon::SIGN_OUT, tr("Beenden"), "Alt+F4", true));
        });
        ui.menu_button(format!("{}  {}", icon::MONITOR, tr("Ansicht")), |ui| {
            set(MenuAction::TogglePanel, check(ui, self.settings.side_panel_open, tr("Seitenleiste"), "P"));
            let full = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
            set(MenuAction::ToggleFullscreen, check(ui, full, tr("Vollbild"), "F11"));
            ui.menu_button(format!("{}  {}", icon::FRAME_CORNERS, tr("Auflösung beim Erkunden")), |ui| {
                for r in Resolution::ALL {
                    let on = self.settings.explore_resolution == r;
                    let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                    set(MenuAction::Resolution(r), item(ui, g, r.long_label(), "", true));
                }
            });
            let dark = self.settings.theme == ThemeChoice::Dark;
            set(
                MenuAction::Theme(if dark { ThemeChoice::Light } else { ThemeChoice::Dark }),
                item(
                    ui,
                    if dark { icon::SUN } else { icon::MOON },
                    if dark { tr("Helles Design") } else { tr("Dunkles Design") },
                    "",
                    true,
                ),
            );
            ui.separator();
            set(MenuAction::RotateLeft, item(ui, icon::ARROW_COUNTER_CLOCKWISE, tr("Nach links drehen (15°)"), "Q", true));
            set(MenuAction::RotateRight, item(ui, icon::ARROW_CLOCKWISE, tr("Nach rechts drehen (15°)"), "W", true));
            set(
                MenuAction::ResetRotation,
                item(ui, icon::ARROWS_COUNTER_CLOCKWISE, tr("Drehung zurücksetzen"), "", self.loc.rotation_deg != 0.0),
            );
            ui.separator();
            set(
                MenuAction::AutoIterations(!self.settings.auto_iterations),
                check(ui, self.settings.auto_iterations, tr("Iterationen automatisch"), ""),
            );
            set(MenuAction::MoreIterations, item(ui, icon::PLUS, tr("Mehr Details (doppelte Iterationen)"), "", true));
            set(MenuAction::FewerIterations, item(ui, icon::MINUS, tr("Schneller (halbe Iterationen)"), "", true));
            ui.separator();
            set(MenuAction::Settings, item(ui, icon::GEAR_SIX, tr("Einstellungen …"), "", true));
        });
        ui.menu_button(format!("{}  {}", icon::COMPASS, tr("Navigation")), |ui| {
            set(
                MenuAction::Back,
                item(ui, icon::ARROW_LEFT, tr("Zurück"), tr("Rücktaste, Alt+←"), self.history.can_back()),
            );
            set(
                MenuAction::Forward,
                item(ui, icon::ARROW_RIGHT, tr("Vor"), tr("Alt+→, Strg+Y"), self.history.can_forward()),
            );
            set(MenuAction::Home, item(ui, icon::HOUSE, tr("Gesamtansicht"), tr("Pos1"), true));
            ui.separator();
            set(MenuAction::ZoomIn, item(ui, icon::MAGNIFYING_GLASS_PLUS, tr("Hineinzoomen"), tr("+, Mausrad"), true));
            set(
                MenuAction::ZoomOut,
                item(ui, icon::MAGNIFYING_GLASS_MINUS, tr("Herauszoomen"), tr("−, Rechtsklick"), true),
            );
            set(
                MenuAction::BoxZoom,
                item(ui, icon::SELECTION, tr("Rahmen aufziehen und hineinzoomen"), tr("Umschalt+Ziehen"), true),
            );
            ui.menu_button(format!("{}  {}", icon::ARROWS_OUT_CARDINAL, tr("Verschieben")), |ui| {
                set(MenuAction::Pan(1.0, 0.0), item(ui, icon::ARROW_LEFT, tr("Nach links"), "←", true));
                set(MenuAction::Pan(-1.0, 0.0), item(ui, icon::ARROW_RIGHT, tr("Nach rechts"), "→", true));
                set(MenuAction::Pan(0.0, 1.0), item(ui, icon::ARROW_UP, tr("Nach oben"), "↑", true));
                set(MenuAction::Pan(0.0, -1.0), item(ui, icon::ARROW_DOWN, tr("Nach unten"), "↓", true));
                theme::hint(ui, tr("Mit Umschalt: feiner. Oder einfach ziehen."));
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
                    if in_julia { tr("Julia-Modus verlassen") } else { tr("Julia-Modus (Bildmitte)") },
                    "J",
                    julia_ok,
                ),
            );
            set(
                MenuAction::PickJulia,
                item(
                    ui,
                    icon::CURSOR_CLICK,
                    tr("Julia-Menge zu einem Punkt wählen …"),
                    tr("Alt+Klick"),
                    julia_ok && !in_julia,
                ),
            );
        });
        ui.menu_button(format!("{}  {}", icon::POLYGON, tr("Fraktal")), |ui| {
            for cat in Category::ALL {
                ui.menu_button(tr(cat.name_de()), |ui| {
                    for f in FORMULAS.iter().filter(|f| f.category == cat) {
                        let on = f.id == self.loc.formula;
                        let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                        set(MenuAction::Formula(f.id), item(ui, g, tr(f.name), "", true).on_hover_text(tr(f.description)));
                    }
                });
            }
            ui.separator();
            set(
                MenuAction::Tab(Tab::Fractals),
                item(ui, icon::SQUARES_FOUR, tr("Vorschaubilder und Regler (Reiter „Fraktale“)"), "", true),
            );
        });
        ui.menu_button(format!("{}  {}", icon::SPARKLE, tr("Entdecken")), |ui| {
            self.discover_menu_items(ui, &mut extra);
            ui.separator();
            set(
                MenuAction::ExpertMode,
                check(ui, self.settings.expert_mode, tr("Expertenmodus (Perioden, Multiplikator)"), ""),
            );
            ui.separator();
            set(MenuAction::Bookmark, item(ui, icon::BOOKMARK_SIMPLE, tr("Diesen Ort merken"), tr("Strg+B"), true));
            set(
                MenuAction::Tab(Tab::Places),
                item(ui, icon::MAP_PIN, tr("Orte und meine Fundorte (Reiter „Orte“)"), "", true),
            );
        });
        ui.menu_button(format!("{}  {}", icon::PALETTE, tr("Farben")), |ui| {
            set(MenuAction::RandomColors, item(ui, icon::SHUFFLE, tr("Zufällige Farben"), "R", true));
            set(
                MenuAction::ColorCycle(!self.color_cycle),
                check(ui, self.color_cycle, tr("Farben laufen lassen"), tr("Esc beendet")),
            );
            set(MenuAction::ReverseGradient, item(ui, icon::ARROWS_LEFT_RIGHT, tr("Verlauf umkehren"), "", true));
            ui.menu_button(format!("{}  {}", icon::MAGIC_WAND, tr("Stile")), |ui| {
                for look in fz_color::presets::looks() {
                    let on = self.coloring == look.coloring;
                    let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                    set(
                        MenuAction::Look(look.key.to_string()),
                        item(ui, g, tr(look.name), "", true).on_hover_text(tr(look.description)),
                    );
                }
            });
            ui.menu_button(format!("{}  {}", icon::SWATCHES, tr("Vorlagen")), |ui| {
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for grad in fz_color::presets::all().into_iter().chain(fz_color::presets::v2_gradients()) {
                        let on = self.coloring.gradient.name == grad.name;
                        let g = if on { icon::RADIO_BUTTON } else { icon::CIRCLE };
                        set(MenuAction::Preset(grad.name.to_string()), item(ui, g, tr(&grad.name), "", true));
                    }
                });
            });
            ui.separator();
            set(
                MenuAction::Tab(Tab::Colors),
                item(ui, icon::SLIDERS_HORIZONTAL, tr("Alle Farbeinstellungen (Reiter „Farben“)"), "", true),
            );
        });
        ui.menu_button(format!("{}  {}", icon::QUESTION, tr("Hilfe")), |ui| {
            set(MenuAction::Help, item(ui, icon::QUESTION, tr("Hilfe und Tastenkürzel"), "F1", true));
            set(MenuAction::StartHint, item(ui, icon::HAND_WAVING, tr("Willkommenshinweis zeigen"), "", true));
            set(MenuAction::Notices, item(ui, icon::FILE_HTML, tr("Lizenzhinweise öffnen"), "", true));
            set(MenuAction::About, item(ui, icon::INFO, tr("Über Fractalzoom"), "", true));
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
                self.toasts.info(tr("Ziehe jetzt im Bild einen Rahmen auf (Esc bricht ab)."));
            }
            MenuAction::ToggleJulia => self.toggle_julia(),
            MenuAction::PickJulia => {
                self.canvas.mode = crate::app::CanvasMode::PickJulia;
                self.toasts.info(tr("Klicke jetzt auf einen Punkt im Bild: Seine Julia-Menge wird gezeigt (Esc bricht ab)."));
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
                    self.toasts.info(trf!("Stil „{}“", tr(l.name)));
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

/// Alle Menü-Aktionen mit Tastenkürzel, für die Hilfe (F1): (Gruppe, Funktion, Kürzel). Deutsche
/// Schlüssel, angezeigt mit `tr`.
pub const SHORTCUTS: &[(&str, &str, &str)] = &[
    (n_("Datei"), n_("Bild speichern"), n_("Strg+S")),
    (n_("Datei"), n_("Ort öffnen (auch PNG)"), n_("Strg+O")),
    (n_("Datei"), n_("Ort speichern unter"), n_("Strg+Umschalt+S")),
    (n_("Datei"), n_("Ort kopieren / einfügen"), n_("Strg+C / Strg+V")),
    (n_("Ansicht"), n_("Seitenleiste ein/aus"), n_("P")),
    (n_("Ansicht"), n_("Vollbild"), n_("F11")),
    (n_("Ansicht"), n_("Drehen links / rechts (15°)"), n_("Q / W")),
    (n_("Navigation"), n_("Zoomen an der Mausposition"), n_("Mausrad")),
    (n_("Navigation"), n_("Verschieben"), n_("Ziehen, Pfeiltasten (Umschalt: fein)")),
    (n_("Navigation"), n_("4× hinein, Stelle in die Mitte"), n_("Doppelklick")),
    (n_("Navigation"), n_("4× heraus"), n_("Rechtsklick, Mittelklick")),
    (n_("Navigation"), n_("Hinein / heraus (2×)"), n_("+ / −")),
    (n_("Navigation"), n_("Rahmen aufziehen"), n_("Umschalt+Ziehen")),
    (n_("Navigation"), n_("Zurück / Vor"), n_("Rücktaste, Alt+←, Strg+Z / Alt+→, Strg+Y")),
    (n_("Navigation"), n_("Gesamtansicht"), n_("Pos1")),
    (n_("Navigation"), n_("Julia-Menge zu einem Punkt"), n_("Alt+Klick")),
    (n_("Navigation"), n_("Julia-Modus an/aus"), n_("J")),
    (n_("Entdecken"), n_("Vorschläge in der Nähe"), n_("E")),
    (n_("Entdecken"), n_("Minibrot: Ziel wählen (Julia-Form, Form verdoppeln, Minibrot)"), n_("M")),
    (n_("Entdecken"), n_("Zielwahl: Karte 1, 2, 3"), n_("1 / 2 / 3")),
    (n_("Entdecken"), n_("Was ist hier? (Minibrots und Spiralen markieren)"), n_("I")),
    (n_("Entdecken"), n_("Form verdoppeln (dann in die Form klicken)"), n_("F")),
    (n_("Entdecken"), n_("Zum Spiralzentrum"), n_("S")),
    (n_("Entdecken"), n_("Spiralflug an/aus"), n_("Umschalt+S")),
    (n_("Entdecken"), n_("Interessant-Karte an/aus"), n_("H")),
    (n_("Entdecken"), n_("Vielfalt-Galerie (viele verschiedene Stellen)"), n_("G")),
    (n_("Entdecken"), n_("Autopilot an/aus"), n_("A")),
    (n_("Entdecken"), n_("Autopilot: Gefällt mir / Zurück / Pause"), n_("L / Rücktaste / Leertaste")),
    (n_("Entdecken"), n_("Symmetrie aufbauen (Vorschläge: 1–6)"), n_("B")),
    (n_("Entdecken"), n_("Diesen Ort merken"), n_("Strg+B")),
    (n_("Farben"), n_("Zufällige Farben"), n_("R")),
    (n_("Allgemein"), n_("Dialog, Vorschläge, Modus oder Farbanimation beenden"), n_("Esc")),
    (n_("Hilfe"), n_("Hilfe"), n_("F1")),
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
