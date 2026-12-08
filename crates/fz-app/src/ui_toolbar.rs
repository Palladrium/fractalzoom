//! Obere Werkzeugleiste und untere Statuszeile.

use eframe::egui::{self, Align, Layout, Margin, RichText, Stroke, Vec2};
use fz_core::formula::FORMULAS;
use fz_core::{Category, FormulaId};
use fz_engine::Phase;
use fz_i18n::{tr, trf};

use crate::app::{App, Dialog};
use crate::settings::{Resolution, Tab};
use crate::theme::{self, icon};

impl App {
    pub fn ui_toolbar(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let frame =
            egui::Frame::new().fill(p.panel).inner_margin(Margin::symmetric(10, 7)).stroke(Stroke::new(1.0, p.border));
        egui::Panel::top("werkzeugleiste").frame(frame).show_separator_line(false).show(ui, |ui| {
            let width = ui.available_width();
            // Schmale Fenster: erst Beschriftungen weglassen, dann Auflösungswahl (bleibt im Menü)
            let compact = width < 1400.0;
            let tiny = width < 1100.0;
            let narrow = width < 900.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                self.main_menu_button(ui);
                let side_icon = if self.settings.side_panel_open { icon::SIDEBAR_SIMPLE } else { icon::SIDEBAR };
                if theme::icon_button(ui, side_icon, tr("Seitenleiste ein-/ausblenden (P)"), true).clicked() {
                    self.settings.side_panel_open = !self.settings.side_panel_open;
                }
                ui.add_space(2.0);
                ui.label(RichText::new(icon::SPIRAL).size(20.0).color(p.accent));
                if !compact {
                    ui.label(
                        RichText::new("Fractalzoom")
                            .font(egui::FontId::new(16.5, egui::FontFamily::Name(theme::SEMIBOLD.into()))),
                    );
                }
                ui.add_space(10.0);
                self.fractal_picker(ui);
                ui.add_space(8.0);
                ui.separator();
                if theme::icon_button(ui, icon::ARROW_LEFT, tr("Zurück (Rücktaste, Alt+←)"), self.history.can_back())
                    .clicked()
                {
                    self.go_back();
                }
                if theme::icon_button(ui, icon::ARROW_RIGHT, tr("Vor (Alt+→)"), self.history.can_forward()).clicked() {
                    self.go_forward();
                }
                if theme::icon_button(ui, icon::HOUSE, tr("Gesamtansicht dieses Fraktals (Pos1)"), true).clicked() {
                    self.go_home();
                }
                ui.separator();
                if theme::tool_button(
                    ui,
                    icon::SPARKLE,
                    if compact { "" } else { tr("Entdecken") },
                    tr("Vorschläge für interessante Stellen in diesem Bild (E)"),
                    self.suggestions.is_some(),
                )
                .clicked()
                {
                    if self.suggestions.is_some() {
                        self.suggestions = None;
                    } else {
                        self.open_suggestions();
                    }
                }
                // Aufklappmenü mit allen Entdecken-Werkzeugen (Was ist hier?, Form verdoppeln, Spirale …)
                self.discover_tools_button(ui);
                // Entdecken Welle 2: Vielfalt-Galerie und Autopilot (in sehr schmalen Fenstern nur im Menü,
                // V2-QA: bei 760 px lagen sie unter „Bild speichern“ und „Video“)
                if !narrow
                    && theme::tool_button(
                    ui,
                    icon::SQUARES_FOUR,
                    if compact { "" } else { tr("Vielfalt") },
                    tr("Vielfalt-Galerie: viele verschiedene schöne Stellen ab hier, nach Art und Tiefe (G)"),
                    self.discover.gallery.open,
                )
                .clicked()
                {
                    self.toggle_gallery();
                }
                if !narrow
                    && theme::tool_button(
                    ui,
                    icon::AIRPLANE_IN_FLIGHT,
                    if compact { "" } else { "Autopilot" },
                    tr("Autopilot: Fractalzoom fliegt selbst zu spannenden Stellen (A)"),
                    self.discover.autopilot.is_some(),
                )
                .clicked()
                {
                    self.toggle_autopilot();
                }
                // Minibrot: eigener Knopf (ausgegraut mit Begründung, wo es keine gibt)
                let (mb_ok, mb_why) = crate::discover::minibrot_availability(&self.loc);
                let mb_label = match &self.minibrot {
                    Some(s) => format!("{}  {:.0} %", icon::CROSSHAIR, s.progress * 100.0),
                    None if compact => icon::CROSSHAIR.to_string(),
                    None => format!("{}  Minibrot", icon::CROSSHAIR),
                };
                let mb_tip = if self.minibrot.is_some() { tr("Suche läuft – klicken bricht ab") } else { mb_why };
                let mb = ui
                    .add_enabled_ui(mb_ok || self.minibrot.is_some(), |ui| {
                        let mut b = egui::Button::new(mb_label)
                            .min_size(Vec2::new(0.0, 32.0))
                            .corner_radius(egui::CornerRadius::same(theme::RADIUS));
                        if self.minibrot.is_some() {
                            b = b.fill(p.accent_strong.gamma_multiply(0.35)).stroke(Stroke::new(1.0, p.accent));
                        } else {
                            b = b.frame_when_inactive(false);
                        }
                        ui.add(b).on_hover_text(mb_tip).on_disabled_hover_text(mb_why)
                    })
                    .inner;
                if mb.clicked() {
                    if self.minibrot.is_some() {
                        self.cancel_minibrot();
                    } else {
                        self.start_minibrot();
                    }
                }
                if theme::tool_button(
                    ui,
                    icon::BOOKMARK_SIMPLE,
                    if compact { "" } else { tr("Merken") },
                    tr("Diesen Ort mit Farben und Einstellungen unter „Meine Fundorte“ speichern (Strg+B)"),
                    false,
                )
                .clicked()
                {
                    self.add_bookmark(None);
                    self.settings.tab = Tab::Places;
                    self.settings.side_panel_open = true;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if theme::icon_button(ui, icon::QUESTION, tr("Hilfe und Tastenkürzel (F1)"), true).clicked() {
                        self.dialog = Dialog::Help;
                    }
                    if !narrow
                        && theme::icon_button(ui, icon::INFO, tr("Über Fractalzoom (Version, Quellen, Lizenzhinweise)"), true)
                            .clicked()
                    {
                        self.dialog = Dialog::About;
                    }
                    if theme::icon_button(ui, icon::GEAR_SIX, tr("Einstellungen"), true).clicked() {
                        self.dialog = Dialog::Settings;
                    }
                    ui.add_space(4.0);
                    let save_label = if narrow {
                        icon::DOWNLOAD_SIMPLE.to_string()
                    } else {
                        format!("{}  {}", icon::DOWNLOAD_SIMPLE, tr("Bild speichern"))
                    };
                    if theme::primary_button(ui, save_label)
                        .on_hover_text(tr("Diese Stelle in hoher Auflösung als PNG speichern (Strg+S)"))
                        .clicked()
                    {
                        self.open_export_dialog();
                    }
                    let video_label = if width < 1440.0 { "" } else { "Video" };
                    if theme::tool_button(
                        ui,
                        icon::FILM_STRIP,
                        video_label,
                        tr("Zoomvideo von der Gesamtansicht bis zu dieser Stelle erstellen"),
                        self.video.is_busy(),
                    )
                    .clicked()
                    {
                        self.open_video_dialog();
                    }
                    ui.add_space(8.0);
                    if !tiny {
                        self.resolution_picker(ui);
                    }
                });
            });
        });
    }

    /// Auflösung beim Erkunden: kompakter Knopf „720p ▾“ mit Liste (sechs Stufen).
    fn resolution_picker(&mut self, ui: &mut egui::Ui) {
        let cur = self.settings.explore_resolution;
        let text = RichText::new(format!("{}  {}  {}", icon::MONITOR, cur.label(), icon::CARET_DOWN));
        let button = egui::Button::new(text)
            .min_size(Vec2::new(0.0, 32.0))
            .corner_radius(egui::CornerRadius::same(theme::RADIUS))
            .frame_when_inactive(false);
        let mut chosen = None;
        let r = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            ui.set_min_width(330.0);
            theme::hint(ui, tr("Auflösung beim Erkunden – kleiner ist flüssiger:"));
            for r in Resolution::ALL {
                let tip = match r {
                    Resolution::R240 => tr("sehr grob, für langsame Rechner und große Tiefen"),
                    Resolution::R480 => tr("grob, aber sehr flüssig"),
                    Resolution::R720 => tr("flüssig (Standard)"),
                    Resolution::R1080 => tr("scharf"),
                    Resolution::R1440 => tr("sehr scharf"),
                    Resolution::R2160 => tr("am schärfsten, aber langsamer"),
                };
                let g = if r == cur { icon::RADIO_BUTTON } else { icon::CIRCLE };
                let [w, h] = r.size();
                let b = egui::Button::new(format!("{g}  {}  ({w} × {h})", r.label()))
                    .frame_when_inactive(false)
                    .shortcut_text(RichText::new(tip).size(12.0));
                if ui.add(b).clicked() {
                    chosen = Some(r);
                }
            }
        });
        r.0.on_hover_text(tr("Auflösung beim Erkunden (240p bis 4K)"));
        if let Some(r) = chosen {
            self.set_explore_resolution(r);
        }
    }

    fn fractal_picker(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let info = self.loc.formula.info();
        let julia = if self.loc.julia.is_some() && !info.pixel_is_z0 { " · Julia" } else { "" };
        let text = RichText::new(format!("{}  {}{}  {}", icon::POLYGON, tr(info.name), julia, icon::CARET_DOWN));
        let btn = ui
            .add(
                egui::Button::new(text)
                    .min_size(Vec2::new(if ui.ctx().content_rect().width() < 900.0 { 150.0 } else { 200.0 }, 32.0))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS)),
            )
            .on_hover_text(tr("Fraktal wählen (Vorschaubilder im Reiter „Fraktale“)"));
        let popup_id = egui::Popup::default_response_id(&btn);
        if self.fractal_menu_open {
            egui::Popup::open_id(ui.ctx(), popup_id);
            self.fractal_menu_open = false;
        }
        let mut chosen: Option<FormulaId> = None;
        egui::Popup::from_toggle_button_response(&btn)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(520.0)
            .show(|ui| {
                ui.set_min_width(520.0);
                let max_h = (ui.ctx().content_rect().height() - 120.0).clamp(200.0, 640.0);
                egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                    for cat in Category::ALL {
                        theme::section(ui, tr(cat.name_de()));
                        let list: Vec<_> = FORMULAS.iter().filter(|f| f.category == cat).collect();
                        let half = list.len().div_ceil(2);
                        ui.columns(2, |cols| {
                            for (c, chunk) in list.chunks(half.max(1)).enumerate() {
                                cols[c].with_layout(egui::Layout::top_down_justified(Align::Min), |ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    for f in chunk {
                                        let sel = f.id == self.loc.formula;
                                        let r = ui
                                            .add(
                                                egui::Button::selectable(sel, RichText::new(tr(f.name)))
                                                    .frame_when_inactive(false)
                                                    .min_size(Vec2::new(0.0, 26.0)),
                                            )
                                            .on_hover_text(tr(f.description));
                                        if r.clicked() {
                                            chosen = Some(f.id);
                                        }
                                    }
                                });
                            }
                        });
                    }
                    ui.add_space(4.0);
                    theme::hint(ui, tr("Tipp: Im Reiter „Fraktale“ gibt es zu jedem Fraktal ein Vorschaubild."));
                });
            });
        let _ = p;
        if let Some(f) = chosen {
            egui::Popup::close_id(ui.ctx(), popup_id);
            if f != self.loc.formula || self.loc.julia.is_some() {
                self.set_formula(f);
            }
        }
    }

    pub fn ui_statusbar(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let frame =
            egui::Frame::new().fill(p.panel).inner_margin(Margin::symmetric(12, 4)).stroke(Stroke::new(1.0, p.border));
        egui::Panel::bottom("statuszeile").frame(frame).show_separator_line(false).exact_size(28.0).show(ui, |ui| {
            let width = ui.available_width();
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let small = |s: String| RichText::new(s).size(12.5);
                let weak = |s: String| RichText::new(s).size(12.5).color(p.text_weak);
                // Phase
                let st = &self.status;
                let computing = self.is_computing();
                let (dot, text) = if let Some(e) = &st.error {
                    (p.error, trf!("Fehler: {}", e))
                } else if computing {
                    let msg = if st.view_generation == self.current_gen && !st.message.is_empty() {
                        st.message.clone()
                    } else {
                        tr(Phase::Preview.name_de()).to_string()
                    };
                    (p.accent, msg)
                } else {
                    (p.ok, trf!("Fertig in {}", theme::duration_text(st.last_render_ms as f64)))
                };
                let (r, painter) = ui.allocate_painter(Vec2::new(10.0, 10.0), egui::Sense::hover());
                painter.circle_filled(r.rect.center(), 4.0, dot);
                ui.label(small(text)).on_hover_text(tr("Rechenzustand der aktuellen Ansicht"));
                ui.label(weak(format!("Zoom {}", theme::zoom_label(self.loc.zoom_log10()))))
                    .on_hover_text(tr("Vergrößerung gegenüber der Gesamtansicht (e12 = 10¹², eine Billion)"));
                let auto = if !self.settings.auto_iterations {
                    ""
                } else if self.autoiter.is_pinned_at(self.loc.zoom_log10()) {
                    tr(" (wie gespeichert)")
                } else {
                    " (auto)"
                };
                ui.label(weak(trf!("Iterationen {}{}", theme::thousands(self.loc.max_iter), auto))).on_hover_text(tr(
                    "Höchstzahl der Rechenschritte je Bildpunkt. Mehr = feinere Details am Rand, aber langsamer.",
                ));
                if self.loc.rotation_deg.abs() > 1e-9 {
                    ui.label(weak(trf!("Drehung {}°", fz_i18n::dec(self.loc.rotation_deg, 0))));
                }
                if width > 860.0
                    && let Some(info) = &self.canvas.hover_info
                {
                    ui.label(small(info.clone()));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let nt = if st.number_type.is_empty() { String::new() } else { format!(" · {}", st.number_type) };
                    // P5: Innenerkennung und Threads des Referenzorbits
                    let inner = match st.interior {
                        Some(f) if f > 0.0 => trf!(" · Innen erkannt {} %", fz_i18n::dec(100.0 * f as f64, 0)),
                        Some(_) => tr(" · Innenerkennung").to_string(),
                        None => String::new(),
                    };
                    if width > 1100.0 {
                        let threads = if st.reference_threads > 0 {
                            trf!("\nReferenzorbit: {} Threads", st.reference_threads)
                        } else {
                            String::new()
                        };
                        ui.label(weak(format!("{}{nt}{inner}", st.backend)))
                            .on_hover_text(trf!("Rechenweg und Zahlentyp{}", threads));
                    }
                    if let crate::export::Phase::Rendering(r) = &self.export.phase {
                        ui.add(
                            egui::ProgressBar::new(r.progress)
                                .desired_width(120.0)
                                .desired_height(12.0)
                                .corner_radius(4),
                        );
                        ui.label(small(format!("{} {}", icon::DOWNLOAD_SIMPLE, tr("Bild wird gespeichert"))));
                    }
                    if let Some(vp) = self.video.running() {
                        ui.add(
                            egui::ProgressBar::new(vp.fraction)
                                .desired_width(120.0)
                                .desired_height(12.0)
                                .corner_radius(4),
                        );
                        let eta = vp.eta_s.map(|s| trf!(", noch {}", theme::duration_text(s * 1000.0))).unwrap_or_default();
                        let r = ui.add(
                            egui::Button::new(small(format!("{} Video {:.0} %{eta}", icon::FILM_STRIP, vp.fraction * 100.0)))
                                .frame_when_inactive(false),
                        );
                        if r.on_hover_text(tr("Video wird erstellt – klicken für Details")).clicked() {
                            self.dialog = Dialog::Video;
                        }
                    }
                });
            });
        });
    }
}
