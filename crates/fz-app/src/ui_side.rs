//! Seitenleiste mit den Reitern „Fraktale“, „Farben“, „Orte“ und „Ansicht“.

use eframe::egui::{self, CornerRadius, Margin, Rect, RichText, Sense, Stroke, Vec2};
use fz_core::formula::FORMULAS;
use fz_core::{Category, FormulaKind, Location};
use fz_i18n::{tr, trf};

use crate::app::App;
use crate::settings::{Resolution, Tab};
use crate::theme::{self, icon};
use crate::thumbs::thumb_job;

impl App {
    pub fn ui_side_panel(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let frame = egui::Frame::new()
            .fill(p.panel)
            .inner_margin(Margin { left: 12, right: 6, top: 10, bottom: 8 })
            .stroke(Stroke::new(1.0, p.border));
        let mut open = self.settings.side_panel_open;
        egui::Panel::left("seitenleiste")
            .frame(frame)
            .resizable(true)
            .default_size(348.0)
            .size_range(300.0..=560.0)
            .show_separator_line(false)
            .show_collapsible(ui, &mut open, |ui| {
                ui.set_min_width(280.0);
                let mut tab = self.settings.tab;
                ui.horizontal(|ui| {
                    ui.add_space(0.0);
                    let w = ui.available_width() - 6.0;
                    ui.allocate_ui(Vec2::new(w, 30.0), |ui| {
                        theme::segmented_ex(
                            ui,
                            &mut tab,
                            &[
                                (Tab::Fractals, &format!("{} {}", icon::POLYGON, tr("Fraktale")), tr("Fraktalart wählen")),
                                (Tab::Colors, &format!("{} {}", icon::PALETTE, tr("Farben")), tr("Farbverlauf und Färbung")),
                                (
                                    Tab::Places,
                                    &format!("{} {}", icon::MAP_PIN, tr("Orte")),
                                    tr("Meine Fundorte, Sehenswürdigkeiten, Koordinaten"),
                                ),
                                (
                                    Tab::View,
                                    &format!("{} {}", icon::SLIDERS_HORIZONTAL, tr("Ansicht")),
                                    tr("Auflösung, Iterationen, Drehung"),
                                ),
                            ],
                            true,
                        );
                    });
                });
                self.settings.tab = tab;
                ui.add_space(6.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 6.0);
                    match self.settings.tab {
                        Tab::Fractals => self.tab_fractals(ui),
                        Tab::Colors => self.tab_colors(ui),
                        Tab::Places => self.tab_places(ui),
                        Tab::View => self.tab_view(ui),
                    }
                    ui.add_space(12.0);
                });
            });
        self.settings.side_panel_open = open;
    }

    // --------------------------------------------------------------------------------------------
    // Fraktale

    fn tab_fractals(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let info = self.loc.formula.info();
        theme::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr(info.name)).heading());
            ui.add(egui::Label::new(RichText::new(tr(info.description)).color(p.text_weak)).wrap());
            ui.horizontal_wrapped(|ui| {
                badge(ui, tr(info.category.name_de()));
                // P4-C3: alle Formeln und Modi mit Deep-Weg (seit P4 auch Julia-Modus, K3–K8)
                if fz_core::paramap::deep_capability(&self.loc).is_some() {
                    badge(ui, tr("unendlich tief zoombar"))
                        .on_hover_text(tr("Dieses Fraktal kann beliebig weit vergrößert werden."));
                }
            });
            let julia_ok = info.julia_capable && !info.pixel_is_z0;
            if julia_ok {
                ui.add_space(4.0);
                let mut on = self.loc.julia.is_some();
                let r = theme::toggle_switch(ui, &mut on, tr("Julia-Modus")).on_hover_text(tr(
                    "Zu jedem Punkt eines Fraktals gehört eine eigene „Julia-Menge“. Schalte um, um sie zu sehen (J).",
                ));
                if r.changed() {
                    if on {
                        let c = self.julia_param_for_toggle();
                        self.enter_julia(c);
                    } else {
                        self.leave_julia();
                    }
                }
                if let Some(mut c) = self.loc.julia {
                    ui.horizontal(|ui| {
                        ui.label("Parameter");
                        let a = ui.add(egui::DragValue::new(&mut c.0).speed(0.0005).max_decimals(8).prefix("Re "));
                        let b = ui.add(egui::DragValue::new(&mut c.1).speed(0.0005).max_decimals(8).prefix("Im "));
                        if a.changed() || b.changed() {
                            self.begin_change();
                            self.loc.julia = Some(c);
                        }
                    });
                    theme::hint(ui, tr("Ziehe an den Zahlen, um die Julia-Menge fließend zu verändern."));
                    if theme::button(ui, format!("{}  {}", icon::ARROW_U_UP_LEFT, tr("Zurück zur Übersicht")))
                        .on_hover_text(tr("Julia-Modus verlassen und den Parameterpunkt im Fraktal zeigen"))
                        .clicked()
                    {
                        self.leave_julia();
                    }
                } else {
                    theme::hint(ui, tr("Tipp: Alt + Klick ins Bild zeigt die Julia-Menge zu genau diesem Punkt."));
                }
            }
            if info.pixel_is_z0 && self.loc.julia.is_some() {
                // Formeln mit festem Parameter c (Glynn)
                if let Some(mut c) = self.loc.julia {
                    ui.horizontal(|ui| {
                        ui.label("Parameter c");
                        let a = ui.add(egui::DragValue::new(&mut c.0).speed(0.0005).max_decimals(8).prefix("Re "));
                        let b = ui.add(egui::DragValue::new(&mut c.1).speed(0.0005).max_decimals(8).prefix("Im "));
                        if a.changed() || b.changed() {
                            self.begin_change();
                            self.loc.julia = Some(c);
                        }
                    });
                }
            }
            if !info.params.is_empty() {
                ui.add_space(2.0);
                egui::Grid::new("formelparameter").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    for (i, pi) in info.params.iter().enumerate().take(4) {
                        let mut v = self.loc.params[i];
                        ui.label(tr(pi.name_de));
                        // P4-C4: ganzzahlige Parameter (Newton-Hybrid: Grad, Fahrplan) in ganzen Schritten
                        let slider = if self.loc.formula.param_is_integer(i) {
                            egui::Slider::new(&mut v, pi.min..=pi.max).step_by(1.0).max_decimals(0)
                        } else {
                            egui::Slider::new(&mut v, pi.min..=pi.max).max_decimals(3)
                        };
                        let r = ui.add(slider);
                        if r.changed() {
                            self.begin_change();
                            self.loc.params[i] = v;
                        }
                        ui.end_row();
                    }
                });
                if ui
                    .add(egui::Button::new(format!("{}  {}", icon::ARROW_COUNTER_CLOCKWISE, tr("Standardwerte"))).small())
                    .clicked()
                {
                    self.begin_change();
                    for (i, pi) in info.params.iter().enumerate().take(4) {
                        self.loc.params[i] = pi.default;
                    }
                }
                // P4-C3: Voreinstellungen (Fibonacci-Celtic: Komet, Pfeil, Fisch, Käfer)
                let presets = self.loc.formula.presets();
                if !presets.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Form"));
                        for pr in presets {
                            let sel = self.loc.params == pr.params;
                            if ui.selectable_label(sel, tr(pr.name_de)).on_hover_text(tr(pr.description)).clicked()
                                && let Ok(mut l) = Location::from_decimal(self.loc.formula, pr.center.0, pr.center.1, pr.zoom_log2)
                            {
                                l.params = pr.params;
                                l.max_iter = self.loc.max_iter;
                                l.julia = None;
                                self.jump_to(l);
                            }
                        }
                    });
                }
            }
            if info.kind == FormulaKind::Lyapunov {
                ui.horizontal(|ui| {
                    ui.label(tr("Folge"));
                    let mut s = self.loc.lyapunov_seq.clone();
                    let r = ui.add(egui::TextEdit::singleline(&mut s).desired_width(140.0).hint_text(tr("z. B. AABAB")));
                    if r.changed() {
                        let clean: String = s
                            .chars()
                            .filter(|c| matches!(c, 'A' | 'B' | 'a' | 'b'))
                            .collect::<String>()
                            .to_ascii_uppercase();
                        if !clean.is_empty() && clean.len() <= 64 {
                            self.begin_change();
                            self.loc.lyapunov_seq = clean;
                        }
                    }
                });
                theme::hint(ui, tr("Aus A und B: Die Folge bestimmt, wie sich die beiden Raten abwechseln."));
            }
        });

        let width = ui.available_width();
        let cols = if width > 470.0 { 3 } else { 2 };
        let gap = 8.0;
        let card_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for cat in Category::ALL {
            theme::section(ui, tr(cat.name_de()));
            let list: Vec<_> = FORMULAS.iter().filter(|f| f.category == cat).collect();
            for row in list.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for f in row {
                        let key = format!("f:{}", f.id.key());
                        let gallery_col = self.gallery_coloring.clone();
                        let fid = f.id;
                        let tex = self
                            .thumbs
                            .get(ui.ctx(), &key, true, || thumb_job(Location::default_for(fid), gallery_col));
                        let failed = self.thumbs.is_failed(&key);
                        let sel = self.loc.formula == f.id;
                        let r = thumb_card(ui, card_w, tex.as_ref().map(|t| t.id()), tr(f.name), sel, failed).on_hover_ui(
                            |ui| {
                                ui.set_max_width(280.0);
                                ui.label(RichText::new(tr(f.name)).strong());
                                ui.label(tr(f.description));
                            },
                        );
                        if r.clicked() {
                            self.set_formula(f.id);
                        }
                    }
                });
            }
        }
    }

    // --------------------------------------------------------------------------------------------
    // Orte

    fn tab_places(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        if theme::primary_button(ui, format!("{}  {}", icon::BOOKMARK_SIMPLE, tr("Diesen Ort merken")))
            .on_hover_text(tr(
                "Speichert Ort, Iterationen, Julia-Parameter, Drehung, Formelregler und alle Farben unter „Meine Fundorte“ (Strg+B)",
            ))
            .clicked()
        {
            self.add_bookmark(None);
        }
        theme::section(ui, "Position");
        theme::card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (re, im) = self.loc.center_decimal();
            let short = |s: &str| if s.len() > 34 { format!("{}…", &s[..33]) } else { s.to_string() };
            egui::Grid::new("koordinaten").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(RichText::new(tr("Realteil")).color(p.text_weak));
                ui.label(RichText::new(short(&re)).monospace()).on_hover_text(&re);
                ui.end_row();
                ui.label(RichText::new(tr("Imaginärteil")).color(p.text_weak));
                ui.label(RichText::new(short(&im)).monospace()).on_hover_text(&im);
                ui.end_row();
                ui.label(RichText::new("Zoom").color(p.text_weak));
                ui.label(RichText::new(theme::zoom_label(self.loc.zoom_log10())).monospace());
                ui.end_row();
                ui.label(RichText::new(tr("Iterationen")).color(p.text_weak));
                ui.label(RichText::new(theme::thousands(self.loc.max_iter)).monospace());
                ui.end_row();
                if let Some(c) = self.loc.julia {
                    ui.label(RichText::new(tr("Julia zu c")).color(p.text_weak));
                    ui.label(RichText::new(theme::complex_text(c)).monospace());
                    ui.end_row();
                }
            });
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, format!("{}  {}", icon::COPY, tr("Kopieren")))
                    .on_hover_text(tr("Ort als Text in die Zwischenablage (Strg+C)"))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.copy_location(&ctx);
                }
                if theme::button(ui, format!("{}  {}", icon::CLIPBOARD_TEXT, tr("Einfügen")))
                    .on_hover_text(tr("Ort aus der Zwischenablage übernehmen (Strg+V)"))
                    .clicked()
                {
                    self.paste_pending = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
            });
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, format!("{}  {}", icon::FLOPPY_DISK, tr("Speichern…")))
                    .on_hover_text(tr("Ort als Datei (.fzl) speichern (Strg+Umschalt+S)"))
                    .clicked()
                {
                    self.save_location_dialog();
                }
                if theme::button(ui, format!("{}  {}", icon::FOLDER_OPEN, tr("Öffnen…")))
                    .on_hover_text(tr("Ortsdatei (.fzl) oder mit Fractalzoom gespeichertes PNG öffnen (Strg+O)"))
                    .clicked()
                {
                    self.open_location_dialog();
                }
            });
        });

        // Filter: nur das aktuelle Fraktal oder alle (nach Fraktal gruppiert)
        let current = self.loc.formula;
        ui.add_space(6.0);
        let mut all = self.settings.places_all_formulas;
        if theme::toggle_switch(ui, &mut all, tr("Alle Fraktale"))
            .on_hover_text(tr("Aus: nur Orte des aktuellen Fraktals. An: Orte aller Fraktale, nach Fraktal geordnet."))
            .changed()
        {
            self.settings.places_all_formulas = all;
        }
        if !all {
            theme::hint(ui, &trf!("Gezeigt werden Orte von „{}“.", tr(current.info().name)));
        }
        let order: Vec<fz_core::FormulaId> =
            if all { FORMULAS.iter().map(|f| f.id).collect() } else { vec![current] };
        let mut act: Option<PlaceAction> = None;

        // --- Meine Fundorte ---
        let list: Vec<_> = self.bookmarks.clone();
        let shown = list.iter().filter(|b| all || b.location.formula == current).count();
        let title = if all || shown == list.len() {
            trf!("Meine Fundorte ({})", list.len())
        } else {
            trf!("Meine Fundorte ({} von {})", shown, list.len())
        };
        theme::section(ui, &title);
        if list.is_empty() {
            theme::hint(ui, tr("Noch keine eigenen Fundorte. Gefällt dir eine Stelle, klicke auf „Diesen Ort merken“."));
        } else if shown == 0 {
            theme::hint(ui, tr("Für dieses Fraktal hast du noch keinen Fundort gespeichert. „Alle Fraktale“ zeigt alle."));
        }
        for f in &order {
            let group: Vec<_> = list.iter().filter(|b| b.location.formula == *f).collect();
            if group.is_empty() {
                continue;
            }
            if all {
                group_heading(ui, tr(f.info().name));
            }
            for b in group {
                let Ok(loc) = Location::from_dto(&b.location) else { continue };
                let key = format!("bm:{}", b.id);
                let path = self.bookmark_thumb_path(b.id);
                let col = b.coloring.clone();
                let l2 = loc.clone();
                let a = self.place_card(ui, PlaceCard {
                    key: &key,
                    disk: Some(path),
                    make_job: Box::new(move || thumb_job(l2, col)),
                    title: &b.name,
                    loc: &loc,
                    tooltip: None,
                    bookmark: Some((b.id, crate::bookmarks::format_date(b.created))),
                });
                if a.is_some() {
                    act = a;
                }
            }
        }

        // --- Sehenswürdigkeiten ---
        let lms = crate::landmarks::landmarks();
        let shown = lms.iter().filter(|l| all || l.formula == current).count();
        theme::section(ui, &trf!("Sehenswürdigkeiten ({})", shown));
        if shown == 0 {
            theme::hint(ui, tr("Für dieses Fraktal gibt es noch keine Sehenswürdigkeiten. „Alle Fraktale“ zeigt alle."));
        } else {
            theme::hint(ui, tr("Berühmte Stellen zum Losstarten. Ein Klick fliegt hin."));
        }
        for f in &order {
            let group: Vec<(usize, &crate::landmarks::Landmark)> =
                lms.iter().enumerate().filter(|(_, l)| l.formula == *f).collect();
            if group.is_empty() {
                continue;
            }
            if all {
                group_heading(ui, tr(f.info().name));
            }
            for (i, l) in group {
                let key = l.key();
                let loc = l.location();
                let mut col = self.gallery_coloring.clone();
                if let Some(g) = l.gradient.as_deref().and_then(fz_color::presets::by_name) {
                    col.gradient = g;
                }
                let l2 = loc.clone();
                let tip = format!(
                    "{}\n{}{}",
                    l.display_description(),
                    trf!("Quelle: {}", l.display_source()),
                    l.url.as_deref().map(|u| format!(" ({u})")).unwrap_or_default()
                );
                let disk = Some(self.thumbs.disk_path(&key));
                let a = self.place_card(ui, PlaceCard {
                    key: &key,
                    disk,
                    make_job: Box::new(move || thumb_job(l2, col)),
                    title: l.display_name(),
                    loc: &loc,
                    tooltip: Some(tip),
                    bookmark: None,
                });
                match a {
                    Some(PlaceAction::Open) => act = Some(PlaceAction::OpenLandmark(i)),
                    Some(other) => act = Some(other),
                    None => {}
                }
            }
        }

        // Aktionen ausführen
        match act {
            Some(PlaceAction::OpenBookmark(id)) => self.open_bookmark(id),
            Some(PlaceAction::OpenLandmark(i)) => {
                if let Some(l) = lms.get(i) {
                    self.open_landmark(l);
                }
            }
            Some(PlaceAction::ShowC(f, c)) => self.show_julia_parameter(f, c),
            Some(PlaceAction::Copy(text)) => {
                ui.ctx().copy_text(text);
                self.toasts.info(tr("Ort mit vollen Koordinaten in die Zwischenablage kopiert."));
            }
            Some(PlaceAction::StartRename(id, name)) => self.bookmark_rename = Some((id, name)),
            Some(PlaceAction::Rename(id, name)) => {
                if let Some(b) = self.bookmarks.iter_mut().find(|b| b.id == id) {
                    let n = name.trim();
                    if !n.is_empty() {
                        b.name = n.to_string();
                    }
                }
                self.bookmark_rename = None;
                ui.ctx().data_mut(|d| d.remove::<bool>(egui::Id::unique(("umbenennen", id))));
                self.save_bookmarks();
            }
            Some(PlaceAction::Delete(id)) => {
                self.delete_bookmark(id);
                self.toasts.info(tr("Fundort gelöscht."));
            }
            Some(PlaceAction::Open) | None => {}
        }
    }

    /// Eine Karte für einen Ort (eigener Fundort oder Sehenswürdigkeit): Vorschaubild, Name, Fraktal,
    /// Zoom, Iterationen, Koordinaten (gekürzt; voll im Tooltip und kopierbar), bei Julia-Orten der
    /// Parameter c mit „c im … zeigen“.
    fn place_card(&mut self, ui: &mut egui::Ui, card: PlaceCard<'_>) -> Option<PlaceAction> {
        let p = theme::pal(ui);
        let mut act = None;
        let loc = card.loc;
        let frame = egui::Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::same(6));
        let open_action = match card.bookmark {
            Some((id, _)) => PlaceAction::OpenBookmark(id),
            None => PlaceAction::Open,
        };
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, img_resp) = ui.allocate_exact_size(Vec2::new(112.0, 63.0), Sense::click());
                // Vorschaubild nur für sichtbare Karten beauftragen (tiefe Orte sind teuer)
                let tex = if ui.is_rect_visible(r) {
                    self.thumbs.get_with_path(ui.ctx(), card.key, card.disk, card.make_job)
                } else {
                    None
                };
                match &tex {
                    Some(t) => theme::paint_texture_rounded(ui.painter(), r, t.id(), 5),
                    None => theme::paint_placeholder(ui, r, 5),
                }
                if img_resp.on_hover_text(tr("Hierhin springen")).clicked() {
                    act = Some(open_action.clone());
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    // Name (bei Fundorten umbenennbar)
                    let renaming = card
                        .bookmark
                        .as_ref()
                        .is_some_and(|(id, _)| self.bookmark_rename.as_ref().is_some_and(|(r, _)| r == id));
                    if renaming {
                        let id = card.bookmark.as_ref().map(|(id, _)| *id).unwrap_or(0);
                        let (_, name) = self.bookmark_rename.as_mut().expect("rename");
                        let r = ui.add(egui::TextEdit::singleline(name).desired_width(ui.available_width() - 4.0));
                        // Nur beim Start des Umbenennens fokussieren (sonst stiehlt das Feld jeden Klick)
                        let started_id = egui::Id::unique(("umbenennen", id));
                        let first = ui.ctx().data_mut(|d| {
                            let seen = d.get_temp::<bool>(started_id).unwrap_or(false);
                            d.insert_temp(started_id, true);
                            !seen
                        });
                        if first {
                            r.request_focus();
                        }
                        if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            act = Some(PlaceAction::Rename(id, name.clone()));
                        }
                    } else {
                        let mut name =
                            ui.add(egui::Label::new(RichText::new(card.title).strong()).truncate().sense(Sense::click()));
                        if let Some(t) = &card.tooltip {
                            name = name.on_hover_text(t);
                        }
                        if name.double_clicked()
                            && let Some((id, _)) = &card.bookmark
                        {
                            act = Some(PlaceAction::StartRename(*id, card.title.to_string()));
                        } else if name.clicked() {
                            act = Some(open_action.clone());
                        }
                    }
                    let small = |s: String| RichText::new(s).size(12.0).color(p.text_weak);
                    ui.label(small(trf!(
                        "{} · Zoom {} · {} Iter.",
                        tr(loc.formula.info().name),
                        theme::zoom_label(loc.zoom_log10()),
                        theme::thousands(loc.max_iter)
                    )));
                    // Julia: Parameter c statt der (uninteressanten) Mitte
                    match loc.julia {
                        Some(c) => {
                            ui.label(small(trf!("Julia-Menge zu c = {}", theme::complex_text(c))))
                                .on_hover_text(tr(
                                    "Eine Julia-Menge gehört zu einem Punkt c des Fraktals: Jeder Punkt hat seine eigene. \
                                     Sie ist kein Ausschnitt des Apfelmännchens, sondern ein eigenes Bild.",
                                ));
                        }
                        None => {
                            let (re, im) = loc.center_decimal();
                            let short = |s: &str| if s.len() > 15 { format!("{}…", &s[..14]) } else { s.to_string() };
                            ui.label(RichText::new(format!("{}  {}", short(&re), short(&im))).size(11.5).monospace())
                                .on_hover_text(trf!("Realteil: {}\nImaginärteil: {}", re, im));
                        }
                    }
                    ui.horizontal(|ui| {
                        if let Some(c) = loc.julia {
                            let label = trf!("c im {} zeigen", tr(loc.formula.info().name));
                            if ui
                                .add(egui::Button::new(RichText::new(label).size(12.0)).small())
                                .on_hover_text(tr("Springt in die Übersicht des Fraktals und markiert den Punkt c, zu dem diese Julia-Menge gehört"))
                                .clicked()
                            {
                                act = Some(PlaceAction::ShowC(loc.formula, c));
                            }
                        }
                        if ui
                            .add(egui::Button::new(icon::COPY).frame_when_inactive(false).small())
                            .on_hover_text(tr("Ort mit vollen Koordinaten kopieren (mit Strg+V wieder einfügen)"))
                            .clicked()
                        {
                            act = Some(PlaceAction::Copy(crate::locfile::to_text(loc, None)));
                        }
                        if let Some((id, date)) = &card.bookmark {
                            ui.label(small(date.clone()));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(egui::Button::new(icon::TRASH).frame_when_inactive(false).small())
                                    .on_hover_text(tr("Fundort löschen"))
                                    .clicked()
                                {
                                    act = Some(PlaceAction::Delete(*id));
                                }
                                if ui
                                    .add(egui::Button::new(icon::PENCIL_SIMPLE).frame_when_inactive(false).small())
                                    .on_hover_text(tr("Umbenennen"))
                                    .clicked()
                                {
                                    act = Some(PlaceAction::StartRename(*id, card.title.to_string()));
                                }
                            });
                        }
                    });
                });
            });
        });
        ui.add_space(2.0);
        act
    }

    // --------------------------------------------------------------------------------------------
    // Ansicht

    fn tab_view(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, tr("Auflösung beim Erkunden"));
        let mut res = self.settings.explore_resolution;
        for r in Resolution::ALL {
            if ui.radio_value(&mut res, r, r.long_label()).changed() {
                self.set_explore_resolution(res);
            }
        }
        theme::hint(
            ui,
            tr("Kleinere Auflösung = flüssigeres Erkunden. Für fertige Bilder in hoher Qualität nimm „Bild speichern“."),
        );

        theme::section(ui, tr("Iterationen (Detailtiefe)"));
        let mut auto = self.settings.auto_iterations;
        if theme::toggle_switch(ui, &mut auto, tr("Automatisch anpassen"))
            .on_hover_text(tr("Erhöht die Rechenschritte beim Hineinzoomen und wenn Ränder abgeschnitten wirken."))
            .changed()
        {
            self.settings.auto_iterations = auto;
            if auto {
                self.autoiter.reset();
            }
            self.view_dirty = true;
        }
        let mut it = self.loc.max_iter as f64;
        let r = ui.add_enabled(
            !self.settings.auto_iterations,
            egui::Slider::new(&mut it, 50.0..=50_000_000.0).logarithmic(true).max_decimals(0).text(tr("Höchstzahl")),
        );
        if r.changed() {
            self.begin_change();
            self.loc.max_iter = it.round().max(1.0) as u64;
        }
        ui.horizontal(|ui| {
            if theme::button(ui, format!("{}  {}", icon::PLUS, tr("Mehr Details")))
                .on_hover_text(tr("Doppelt so viele Rechenschritte"))
                .clicked()
            {
                self.settings.auto_iterations = false;
                self.begin_change();
                self.loc.max_iter = (self.loc.max_iter.saturating_mul(2)).min(1_000_000_000);
            }
            if theme::button(ui, format!("{}  {}", icon::MINUS, tr("Schneller")))
                .on_hover_text(tr("Halb so viele Rechenschritte"))
                .clicked()
            {
                self.settings.auto_iterations = false;
                self.begin_change();
                self.loc.max_iter = (self.loc.max_iter / 2).max(16);
            }
        });
        theme::hint(ui, tr("Mehr Rechenschritte zeigen feinere Strukturen am Rand, brauchen aber länger."));

        theme::section(ui, tr("Drehung"));
        let mut rot = if self.loc.rotation_deg > 180.0 { self.loc.rotation_deg - 360.0 } else { self.loc.rotation_deg };
        ui.horizontal(|ui| {
            let r = ui.add(egui::Slider::new(&mut rot, -180.0..=180.0).suffix("°").max_decimals(1));
            if r.changed() {
                self.begin_change();
                self.loc.rotation_deg = rot.rem_euclid(360.0);
            }
            if ui
                .add(egui::Button::new(icon::ARROW_COUNTER_CLOCKWISE).frame_when_inactive(false))
                .on_hover_text(tr("Drehung zurücksetzen"))
                .clicked()
            {
                self.begin_change();
                self.loc.rotation_deg = 0.0;
            }
        });
        theme::hint(ui, tr("Tasten Q und W drehen in 15°-Schritten."));

        theme::section(ui, tr("Bedienung"));
        theme::hint(
            ui,
            tr("Mausrad: zoomen · Ziehen: verschieben · Doppelklick: 4× hinein · Rechtsklick: hinaus · Umschalt + Ziehen: Rahmen aufziehen · F1: alle Kürzel"),
        );
    }
}

/// Was auf einer Ortskarte angeklickt wurde.
#[derive(Clone, Debug)]
enum PlaceAction {
    Open,
    OpenBookmark(u64),
    OpenLandmark(usize),
    /// Julia-Ort: Punkt c in der Parameterebene zeigen.
    ShowC(fz_core::FormulaId, (f64, f64)),
    Copy(String),
    StartRename(u64, String),
    Rename(u64, String),
    Delete(u64),
}

/// Daten einer Ortskarte.
struct PlaceCard<'a> {
    key: &'a str,
    disk: Option<std::path::PathBuf>,
    make_job: Box<dyn FnOnce() -> fz_engine::ImageJob + 'a>,
    title: &'a str,
    loc: &'a Location,
    tooltip: Option<String>,
    /// Eigener Fundort: Kennung und Datum.
    bookmark: Option<(u64, String)>,
}

/// Überschrift einer Fraktal-Gruppe (Orte aller Fraktale).
fn group_heading(ui: &mut egui::Ui, name: &str) {
    let p = theme::pal(ui);
    ui.add_space(4.0);
    ui.label(RichText::new(name).size(12.5).strong().color(p.accent));
}

fn badge(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let p = theme::pal(ui);
    egui::Frame::new()
        .fill(p.accent_strong.gamma_multiply(0.18))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).color(p.accent));
        })
        .response
}

/// Karte mit Vorschaubild (16:9) und Name darunter.
pub fn thumb_card(
    ui: &mut egui::Ui,
    w: f32,
    tex: Option<egui::TextureId>,
    name: &str,
    selected: bool,
    failed: bool,
) -> egui::Response {
    let p = theme::pal(ui);
    let img_h = (w * 9.0 / 16.0).round();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, img_h + 24.0), Sense::click());
    let img = Rect::from_min_size(rect.min, Vec2::new(w, img_h));
    if ui.is_rect_visible(rect) {
        match tex {
            Some(t) => theme::paint_texture_rounded(ui.painter(), img, t, theme::RADIUS),
            None if failed => {
                ui.painter().rect_filled(img, CornerRadius::same(theme::RADIUS), p.surface);
                ui.painter().text(
                    img.center(),
                    egui::Align2::CENTER_CENTER,
                    icon::IMAGE_BROKEN,
                    egui::FontId::proportional(22.0),
                    p.text_weak,
                );
            }
            None => theme::paint_placeholder(ui, img, theme::RADIUS),
        }
        let stroke = if selected {
            Stroke::new(2.0, p.accent)
        } else if resp.hovered() {
            Stroke::new(1.5, p.text_weak)
        } else {
            Stroke::new(1.0, p.border)
        };
        ui.painter().rect_stroke(img, CornerRadius::same(theme::RADIUS), stroke, egui::StrokeKind::Outside);
        // Eine Zeile; zu lange Namen enden mit „…“ (schmale Fenster, große Bedienelemente)
        let mut job = egui::text::LayoutJob::simple_singleline(
            name.to_string(),
            egui::FontId::proportional(12.5),
            if selected { p.accent } else { p.text },
        );
        job.wrap = egui::text::TextWrapping { max_width: (w - 2.0).max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let galley = ui.painter().layout_job(job);
        let tp = egui::pos2(rect.left() + 2.0, img.bottom() + 4.0);
        let clip = Rect::from_min_size(egui::pos2(rect.left(), img.bottom()), Vec2::new(w, 22.0));
        ui.painter().with_clip_rect(clip).galley(tp, galley, p.text);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}
