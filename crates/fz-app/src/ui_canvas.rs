//! Die Bildfläche: Anzeige mit sofortiger Rückmeldung, Maus- und Gestensteuerung, Überlagerungen
//! (Fortschritt, Ersthinweis, Entdecken-Vorschläge, Rahmen-Zoom).

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Margin, PointerButton, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use fz_core::types::flags;
use fz_engine::Phase;
use fz_i18n::{tr, trf};

use crate::app::App;
use crate::theme::{self, icon};
use crate::thumbs::thumb_job;
use crate::view::{fit_16_9, image_corners, magnification, paint_image, same_content};

impl App {
    pub fn ui_canvas(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal(ui);
        let frame = egui::Frame::new().fill(p.canvas).inner_margin(Margin::same(0));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            let avail = ui.max_rect();
            let [w, h] = self.explore_size();
            let aspect = w as f32 / h as f32;
            let img_rect = fit_16_9(avail.shrink(0.0), aspect);
            if img_rect.width() < 2.0 || img_rect.height() < 2.0 {
                // Fenster minimiert oder winzig: nichts zeichnen, nichts rechnen lassen
                self.canvas.image_rect = None;
                return;
            }
            self.canvas.image_rect = Some(img_rect);
            let resp = ui.allocate_rect(avail, Sense::click_and_drag());
            self.paint_view(ui, img_rect);
            // Während der Automatik kommen nur künstliche Eingaben an (siehe inject.rs)
            self.canvas_input(ui, &resp, img_rect);
            self.paint_discover(ui, &resp, img_rect);
            self.paint_overlays(ui, img_rect);
        });
    }

    /// Zeichnet Unterlage und Engine-Bild, beide an die aktuelle Ansicht angepasst.
    fn paint_view(&mut self, ui: &egui::Ui, rect: Rect) {
        let p = theme::pal(ui);
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            if ui.visuals().dark_mode { Color32::from_rgb(16, 18, 24) } else { Color32::from_rgb(200, 204, 214) },
        );
        let aspect_of = |s: [u32; 2]| s[0] as f64 / s[1].max(1) as f64;

        // Engine-Bild: Qualität (1 = fertig, 0.25 = grobe Vorschau)
        let mut layers: Vec<(egui::TextureId, [[f64; 2]; 4], f64)> = Vec::new();
        let cur = self.view_loc().into_owned();
        let shown = self.shown.clone().filter(|s| same_content(&s.loc, &self.loc));
        let backdrop = self.display.backdrop().filter(|b| same_content(&b.loc, &self.loc));
        let mut disp_q = 0.0;
        if let Some(s) = &shown {
            let q = if s.view_generation == self.last_done_gen {
                1.0
            } else if s.view_generation == self.status.view_generation {
                match self.status.phase {
                    Phase::Done => 1.0,
                    Phase::Pixels => 0.25 + 0.75 * self.status.progress as f64,
                    _ => 0.25,
                }
            } else {
                0.25
            };
            disp_q = q / magnification(&s.loc, &cur).max(1.0);
            if let Some(c) = image_corners(&s.loc, aspect_of(s.size), &cur) {
                layers.push((s.tex, c, disp_q));
            }
        }
        if let Some(b) = &backdrop
            && shown.as_ref().is_none_or(|s| s.view_generation != b.view_generation)
            && let Some(c) = image_corners(&b.loc, aspect_of(b.size), &cur)
        {
            let q = 1.0 / magnification(&b.loc, &cur).max(1.0);
            // Schlechteres Bild zuerst (unten), besseres darüber
            if q > disp_q {
                layers.push((b.tex, c, q));
            } else {
                layers.insert(0, (b.tex, c, q));
            }
        }
        for (tex, corners, _) in &layers {
            paint_image(&painter, rect, *tex, corners);
        }
        if layers.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                tr("Wird berechnet …"),
                egui::FontId::proportional(16.0),
                p.text_weak,
            );
        }
        // Fortschritt: dicker Balken oben im Bild mit Phase und Prozent
        if self.is_computing() {
            self.paint_view_progress(ui, rect);
        }
    }

    /// Fortschritt der Ansicht: 8 px hoher Balken über die ganze Bildbreite (dunkle Spur, Akzent-Füllung,
    /// heller Rand – auf jedem Fraktalbild sichtbar) und darunter ein Schild mit Phase und Prozent,
    /// z. B. „Referenz 35 %“ oder „Pixel 72 %“.
    fn paint_view_progress(&self, ui: &egui::Ui, rect: Rect) {
        let p = theme::pal(ui);
        let current = self.status.view_generation == self.current_gen && !self.view_dirty;
        let (frac, label) = if current { view_progress_label(&self.status) } else { (0.0, tr("Vorschau").to_string()) };
        let painter = ui.painter().with_clip_rect(rect);
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 8.0));
        painter.rect_filled(bar, CornerRadius::ZERO, Color32::from_black_alpha(150));
        let mut done = bar;
        done.set_width(bar.width() * frac.clamp(0.0, 1.0).max(0.01));
        painter.rect_filled(done, CornerRadius::ZERO, p.accent);
        // feine helle Kante unter dem Balken (Kontrast auf dunklen Bildern)
        painter.line_segment(
            [bar.left_bottom(), bar.right_bottom()],
            Stroke::new(1.0, Color32::from_white_alpha(70)),
        );
        // Schild mit Text
        let font = egui::FontId::new(13.0, egui::FontFamily::Name(theme::SEMIBOLD.into()));
        let galley = painter.layout_no_wrap(label, font, Color32::WHITE);
        let pad = Vec2::new(9.0, 4.0);
        let pill = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, bar.bottom() + 6.0),
            galley.size() + 2.0 * pad,
        );
        painter.rect_filled(pill, CornerRadius::same(theme::RADIUS), Color32::from_black_alpha(170));
        painter.rect_stroke(
            pill,
            CornerRadius::same(theme::RADIUS),
            Stroke::new(1.0, Color32::from_white_alpha(60)),
            egui::StrokeKind::Inside,
        );
        painter.galley(pill.min + pad, galley, Color32::WHITE);
    }

    fn canvas_input(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) {
        let [w, h] = self.explore_size();
        let to_px = |pos: Pos2| -> (f64, f64) {
            (
                ((pos.x - rect.left()) / rect.width() * w as f32) as f64,
                ((pos.y - rect.top()) / rect.height() * h as f32) as f64,
            )
        };
        let scale = w as f32 / rect.width(); // Bildpixel je Bildschirmpunkt
        let mods = ui.input(|i| i.modifiers);

        // Mausrad / Zwei-Finger-Zoom
        if resp.contains_pointer() && !self.canvas.dragging {
            let (scroll, zoom_delta) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            let notch = scroll.y + if mods.shift { scroll.x } else { 0.0 };
            let mut factor = (notch as f64 / 70.0).exp2();
            if (zoom_delta - 1.0).abs() > 1e-4 {
                factor *= zoom_delta as f64;
            }
            if (factor - 1.0).abs() > 1e-6
                && let Some(pos) = resp.hover_pos()
            {
                let (px, py) = to_px(pos);
                self.zoom_at(px, py, factor);
            }
        }

        // Klick ins Bild nimmt Eingabefeldern/Knöpfen den Fokus, damit Pfeiltasten wieder das Bild bewegen.
        if (resp.clicked() || resp.drag_started() || resp.secondary_clicked())
            && let Some(id) = ui.ctx().memory(|m| m.focused())
        {
            ui.ctx().memory_mut(|m| m.surrender_focus(id));
        }
        // Ziehen: verschieben (Umschalt oder Menü-Modus: Rahmen-Zoom)
        let box_mode = self.canvas.mode == crate::app::CanvasMode::BoxZoom;
        let pick_mode = self.canvas.mode == crate::app::CanvasMode::PickJulia;
        if resp.drag_started_by(PointerButton::Primary) {
            if mods.shift || box_mode {
                self.canvas.mode = crate::app::CanvasMode::Normal;
                self.canvas.box_start = resp.interact_pointer_pos();
            } else {
                self.canvas.dragging = true;
            }
        }
        if self.canvas.dragging && resp.dragged_by(PointerButton::Primary) {
            let d = resp.drag_delta();
            if d != Vec2::ZERO {
                self.pan_content((d.x * scale) as f64, (d.y * scale) as f64);
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(start) = self.canvas.box_start {
            if let Some(cur) = resp.interact_pointer_pos().or(resp.hover_pos()) {
                let b = box_rect(start, cur, rect.width() / rect.height());
                let painter = ui.painter();
                painter.rect_filled(b, CornerRadius::same(2), Color32::from_white_alpha(18));
                painter.rect_stroke(
                    b,
                    CornerRadius::same(2),
                    Stroke::new(1.5, Color32::WHITE),
                    egui::StrokeKind::Middle,
                );
                if resp.drag_stopped() {
                    if b.width() > 8.0 {
                        let (cx, cy) = to_px(b.center());
                        let factor = rect.width() as f64 / b.width() as f64;
                        self.center_and_zoom(cx, cy, factor);
                    }
                    self.canvas.box_start = None;
                }
            } else {
                self.canvas.box_start = None;
            }
        }
        if resp.drag_stopped() {
            self.canvas.dragging = false;
        }

        // Klicks
        if resp.double_clicked_by(PointerButton::Primary)
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let (px, py) = to_px(pos);
            self.center_and_zoom(px, py, 4.0);
        } else if resp.clicked_by(PointerButton::Primary)
            && let crate::app::CanvasMode::PickIteration(target) = self.canvas.mode
            && let Some(pos) = resp.interact_pointer_pos()
        {
            // Reiter „Farben“: Iteration aus dem Bild übernehmen
            self.canvas.mode = crate::app::CanvasMode::Normal;
            let (px, py) = to_px(pos);
            self.apply_picked_iteration(target, px, py);
        } else if resp.clicked_by(PointerButton::Primary)
            && self.canvas.mode == crate::app::CanvasMode::PickDouble
            && let Some(pos) = resp.interact_pointer_pos()
        {
            // Entdecken: „Form verdoppeln“ an dieser Stelle
            let (px, py) = to_px(pos);
            self.double_at(px, py);
        } else if resp.clicked_by(PointerButton::Primary)
            && (mods.alt || pick_mode)
            && let Some(pos) = resp.interact_pointer_pos()
        {
            self.canvas.mode = crate::app::CanvasMode::Normal;
            let info = self.loc.formula.info();
            if info.julia_capable && !info.pixel_is_z0 && self.loc.julia.is_none() {
                let (px, py) = to_px(pos);
                // c in voller Präzision (ADR 005): an tiefen Orten zählt jede Stelle
                let c = self.enter_julia_at(px, py);
                self.toasts.info(trf!("Julia-Menge zu c = {}", theme::complex_text(c)));
            } else if self.loc.julia.is_some() {
                self.toasts.info(tr("Schon im Julia-Modus – „J“ führt zurück zur Übersicht."));
            } else {
                self.toasts.info(tr("Dieses Fraktal hat keinen Julia-Modus."));
            }
        }
        if (resp.secondary_clicked() || resp.clicked_by(PointerButton::Middle))
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let (px, py) = to_px(pos);
            self.zoom_at_animated(px, py, 0.25);
        }

        // Info unter dem Mauszeiger
        self.canvas.hover_info = None;
        if let Some(pos) = resp.hover_pos()
            && rect.contains(pos)
        {
            if (mods.shift || box_mode) && !self.canvas.dragging {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            } else if pick_mode {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            } else if matches!(self.canvas.mode, crate::app::CanvasMode::PickIteration(_) | crate::app::CanvasMode::PickDouble) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            let (px, py) = to_px(pos);
            let (re, im) = self.point_at(px, py);
            let mut s = format!("{} {re:.10} {im:+.10}i", icon::CROSSHAIR_SIMPLE);
            let up_to_date = !self.view_dirty && self.last_done_gen == self.current_gen && !self.canvas.dragging;
            if up_to_date && let Some(raw) = self.engine().pick(px.max(0.0) as u32, py.max(0.0) as u32) {
                let v = if raw.flags & flags::LYAPUNOV != 0 {
                    format!("λ = {:.3}", raw.de)
                } else if raw.flags & flags::CONVERGED != 0 {
                    trf!("Lösung {} nach {} Schritten", flags::root_index(raw.flags) + 1, raw.n)
                } else if raw.flags & flags::ESCAPED != 0 {
                    // glatte Iterationszahl ν = n + frac (für Iterationsregeln und den Iterationsmodus)
                    format!("Iteration {}", crate::ui_colors::iter_text(raw.n as f64 + raw.frac as f64))
                } else if raw.flags & flags::INTERIOR != 0 {
                    tr("innen").to_string()
                } else {
                    String::new()
                };
                if !v.is_empty() {
                    s.push_str(&format!("  ·  {v}"));
                }
            }
            self.canvas.hover_info = Some(s);
        }
    }

    fn paint_overlays(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let p = theme::pal(ui);
        let ctx = ui.ctx().clone();
        // Ersthinweis
        if self.settings.show_start_hint && self.dialog == crate::app::Dialog::None {
            egui::Area::new(egui::Id::unique("ersthinweis"))
                .order(egui::Order::Foreground)
                .pivot(Align2::CENTER_BOTTOM)
                .fixed_pos(Pos2::new(rect.center().x, rect.bottom() - 24.0))
                .show(&ctx, |ui| {
                    overlay_frame(p).show(ui, |ui| {
                        ui.set_max_width(560.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::HAND_WAVING).size(26.0).color(p.accent));
                            ui.vertical(|ui| {
                                ui.label(RichText::new(tr("Willkommen bei Fractalzoom!")).heading());
                                ui.label(tr("Entdecke unendlich detailreiche Formen – einfach mit der Maus:"));
                            });
                        });
                        ui.add_space(4.0);
                        egui::Grid::new("hinweis").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                            for (k, t) in [
                                (tr("Mausrad"), tr("hinein- und herauszoomen (an der Mausposition)")),
                                (tr("Ziehen"), tr("Bild verschieben")),
                                (tr("Doppelklick"), tr("4× hineinzoomen, dort zentriert")),
                                (tr("Rechtsklick"), tr("herauszoomen")),
                                (tr("Entdecken (E)"), tr("Vorschläge für spannende Stellen")),
                                (tr("Seitenleiste"), tr("andere Fraktale, Farben und berühmte Orte")),
                                (tr("Bild speichern"), tr("die Stelle in bis zu 4K sichern (oben rechts, auch als Video)")),
                                ("F1", tr("alle Tastenkürzel und Tipps")),
                            ] {
                                ui.label(RichText::new(k).strong().color(p.accent));
                                ui.label(t);
                                ui.end_row();
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if theme::primary_button(ui, tr("Los geht's")).clicked() {
                                self.settings.show_start_hint = false;
                            }
                            if theme::button(ui, tr("Hilfe öffnen")).clicked() {
                                self.settings.show_start_hint = false;
                                self.dialog = crate::app::Dialog::Help;
                            }
                        });
                    });
                });
        }
        // Entdecken-Vorschläge
        if self.suggestions.is_some() {
            self.suggestion_strip(&ctx, ui, rect);
        }
        // Markierter Punkt c (Julia-Orte: „c im Mandelbrot zeigen“)
        if let Some(m) = self.marker {
            if std::time::Instant::now() > m.until || m.formula != self.loc.formula || self.loc.julia.is_some() {
                self.marker = None;
            } else if let Some(pos) = self.complex_to_screen(m.c, rect) {
                let painter = ui.painter().with_clip_rect(rect);
                let accent = p.accent;
                painter.circle_stroke(pos, 11.0, Stroke::new(3.0, Color32::from_black_alpha(180)));
                painter.circle_stroke(pos, 11.0, Stroke::new(2.0, accent));
                painter.circle_filled(pos, 2.5, Color32::WHITE);
                let label = format!("c = {}", theme::complex_text(m.c));
                let galley = painter.layout_no_wrap(label, egui::FontId::proportional(13.0), Color32::WHITE);
                let r = Rect::from_min_size(pos + Vec2::new(16.0, -10.0), galley.size() + Vec2::new(12.0, 6.0));
                painter.rect_filled(r, CornerRadius::same(6), Color32::from_black_alpha(170));
                painter.galley(r.min + Vec2::new(6.0, 3.0), galley, Color32::WHITE);
            }
        }
        // Hinweis an der Grenze der Rechengenauigkeit (Wissen der Engine über den Rechenweg)
        let [_, h] = self.explore_size();
        if fz_engine::precision_limited(&self.loc, h) {
            self.precision_hint(&ctx, rect);
        }
    }

    /// Bildschirmposition eines Punkts der komplexen Ebene (für Markierungen; f64 genügt, Markierungen
    /// gibt es nur in flachen Ansichten). Umkehrung von `Location::pixel_offset` (architektur.md §3).
    fn complex_to_screen(&self, c: (f64, f64), rect: Rect) -> Option<Pos2> {
        let [w, h] = self.explore_size();
        let (cx, cy) = self.loc.center_f64();
        let s = 4.0 / (self.loc.zoom_log2.exp2() * h as f64);
        let (dx, dy) = (c.0 - cx, c.1 - cy);
        let th = -self.loc.rotation_deg.to_radians();
        let (a, b) = (dx * th.cos() - dy * th.sin(), dx * th.sin() + dy * th.cos());
        let x = a / s + w as f64 / 2.0;
        let y = h as f64 / 2.0 - b / s;
        let sx = rect.left() + (x / w as f64) as f32 * rect.width();
        let sy = rect.top() + (y / h as f64) as f32 * rect.height();
        (sx.is_finite() && sy.is_finite()).then(|| Pos2::new(sx, sy))
    }

    /// Unaufdringlicher Hinweis oben in der Bildmitte: Hier ist die Rechengenauigkeit erschöpft.
    fn precision_hint(&mut self, ctx: &egui::Context, rect: Rect) {
        let text = if self.loc.julia.is_some() {
            tr("Grenze der Rechengenauigkeit: Tiefer kann Fractalzoom diese Julia-Menge noch nicht berechnen.")
        } else {
            tr("Grenze der Rechengenauigkeit: Tiefer kann Fractalzoom dieses Fraktal noch nicht berechnen.")
        };
        let mut zoom_out = false;
        egui::Area::new(egui::Id::unique("genauigkeitsgrenze"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(Pos2::new(rect.center().x, rect.top() + 14.0))
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_black_alpha(185))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(245, 180, 70, 160)))
                    .corner_radius(CornerRadius::same(theme::RADIUS))
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.set_max_width((rect.width() - 60.0).max(240.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(icon::WARNING).size(16.0).color(Color32::from_rgb(245, 180, 70)));
                            ui.label(RichText::new(text).color(Color32::WHITE)).on_hover_text(tr(
                                "Ab hier reichen die Nachkommastellen der Rechnung nicht mehr aus: Das Bild zeigt keine \
                                 echten Details mehr, sondern Rechenrauschen (körnige Flächen). Zoome heraus, um wieder \
                                 ein scharfes Bild zu sehen. Mandelbrot, Multibrot, Tricorn und Burning Ship (auch im \
                                 Julia-Modus), Kehrwert-Mandelbrot und Lambda lassen sich dagegen fast beliebig tief \
                                 erkunden.",
                            ));
                            if ui
                                .add(egui::Button::new(RichText::new(tr("Herauszoomen")).color(Color32::WHITE)).small())
                                .on_hover_text(tr("Zurück zu einer Tiefe, die noch genau gerechnet wird"))
                                .clicked()
                            {
                                zoom_out = true;
                            }
                        });
                    });
            });
        if zoom_out {
            // So weit heraus, dass der Hinweis verschwindet (plus etwas Abstand)
            let [w, h] = self.explore_size();
            self.begin_change();
            while fz_engine::precision_limited(&self.loc, h) && self.loc.zoom_log2 > 0.0 {
                self.loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 0.5, w, h);
            }
            self.loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 0.25, w, h);
        }
    }

    fn suggestion_strip(&mut self, ctx: &egui::Context, ui: &egui::Ui, rect: Rect) {
        let p = theme::pal(ui);
        let Some(sug) = &self.suggestions else { return };
        let items = sug.items.clone();
        let collapsed = sug.collapsed;
        let mut toggle = false;
        let mut jump = None;
        let mut close = false;
        let mut again = false;
        let mut minibrot = false;
        let mut hovered: Option<usize> = None;
        // V2-QA: Leiste nie breiter als das Bild (bei 760 px Fensterbreite ragte sie über die Seitenleiste)
        let narrow = rect.width() < 720.0;
        let card_w = ((rect.width() - 64.0) / items.len().max(1) as f32 - 6.0).clamp(48.0, 190.0);
        egui::Area::new(egui::Id::unique("vorschlaege"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(rect.center().x, rect.bottom() - 16.0))
            .show(ctx, |ui| {
                // Durchscheinend, damit Rahmen unter der Leiste zu ahnen sind; einklappbar (B15).
                overlay_frame(p).fill(p.panel.gamma_multiply(0.82)).show(ui, |ui| {
                    ui.set_max_width((rect.width() - 40.0).max(200.0));
                    if collapsed {
                        ui.set_max_width(card_w * items.len().max(1) as f32);
                    }
                    ui.horizontal(|ui| {
                        let title = if narrow {
                            format!("{}  {}", icon::SPARKLE, tr("Vorschläge"))
                        } else {
                            format!("{}  {}", icon::SPARKLE, tr("Vorschläge in der Nähe"))
                        };
                        ui.label(RichText::new(title).heading());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, icon::X, tr("Schließen (Esc)"), true).clicked() {
                                close = true;
                            }
                            let (glyph, tip) = if collapsed {
                                (icon::CARET_UP, tr("Vorschaubilder zeigen"))
                            } else {
                                (icon::CARET_DOWN, tr("Leiste einklappen (die Rahmen im Bild bleiben sichtbar)"))
                            };
                            if theme::icon_button(ui, glyph, tip, true).clicked() {
                                toggle = true;
                            }
                            let again_label = if narrow { icon::ARROWS_CLOCKWISE.to_string() } else { format!("{}  {}", icon::ARROWS_CLOCKWISE, tr("Andere Vorschläge")) };
                            if theme::button(ui, again_label).on_hover_text(tr("Andere Vorschläge")).clicked() {
                                again = true;
                            }
                            if crate::discover::minibrot_possible(&self.loc) {
                                let label = match &self.minibrot {
                                    Some(s) if narrow => format!("{}  {:.0} %", icon::CROSSHAIR, s.progress * 100.0),
                                    Some(s) => format!(
                                        "{}  {}",
                                        icon::CROSSHAIR,
                                        trf!("Suche Minibrot … {} %", fz_i18n::dec(s.progress as f64 * 100.0, 0))
                                    ),
                                    None if narrow => icon::CROSSHAIR.to_string(),
                                    None => format!("{}  {}", icon::CROSSHAIR, tr("Zum nächsten Minibrot")),
                                };
                                let tip = if self.minibrot.is_some() {
                                    tr("Suche abbrechen")
                                } else {
                                    tr("Sucht das nächste Minibrot nahe der Bildmitte und fliegt hin (Taste M)")
                                };
                                if theme::button(ui, label).on_hover_text(tip).clicked() {
                                    minibrot = true;
                                }
                            }
                        });
                    });
                    if collapsed {
                        return;
                    }
                    if !narrow {
                        theme::hint(
                            ui,
                            tr("Klicke auf ein Bild, um dorthin zu fliegen. Die Rahmen im Bild zeigen, wo es liegt."),
                        );
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        for (i, (loc, key)) in items.iter().enumerate() {
                            let col = self.coloring.clone();
                            let l = loc.clone();
                            let tex = self.thumbs.get(ui.ctx(), key, false, || thumb_job(l, col));
                            let failed = self.thumbs.is_failed(key);
                            let r = crate::ui_side::thumb_card(
                                ui,
                                card_w,
                                tex.as_ref().map(|t| t.id()),
                                &format!("Zoom {}", theme::zoom_label(loc.zoom_log10())),
                                false,
                                failed,
                            );
                            if r.hovered() {
                                hovered = Some(i);
                            }
                            if r.clicked() {
                                jump = Some(loc.clone());
                            }
                        }
                    });
                });
            });
        // Rahmen der Vorschläge im Bild
        let [w, h] = self.explore_size();
        let aspect = w as f64 / h as f64;
        let painter = ui.painter().with_clip_rect(rect);
        // Der gewählte Rahmen liegt über der Leiste, damit er auch im unteren Bilddrittel sichtbar ist.
        let top = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("vorschlag-rahmen"))).with_clip_rect(rect);
        for (i, (loc, _)) in items.iter().enumerate() {
            if let Some(c) = image_corners(loc, aspect, &self.loc) {
                let hc = rect.height() as f64;
                let pts: Vec<Pos2> = c
                    .iter()
                    .map(|q| {
                        Pos2::new(
                            (rect.center().x as f64 + q[0] * hc) as f32,
                            (rect.center().y as f64 + q[1] * hc) as f32,
                        )
                    })
                    .collect();
                let strong = hovered == Some(i);
                let col = if strong { p.accent } else { Color32::from_white_alpha(150) };
                let painter = if strong { &top } else { &painter };
                painter.add(egui::Shape::closed_line(pts.clone(), Stroke::new(if strong { 2.5 } else { 1.2 }, col)));
                painter.text(
                    pts[0] + Vec2::new(4.0, 2.0),
                    Align2::LEFT_TOP,
                    format!("{}", i + 1),
                    egui::FontId::proportional(12.0),
                    col,
                );
            }
        }
        if minibrot {
            if self.minibrot.is_some() {
                self.minibrot = None; // Verwerfen bricht die Suche ab
            } else {
                self.start_minibrot();
            }
        }
        if toggle && let Some(s) = self.suggestions.as_mut() {
            s.collapsed = !s.collapsed;
        }
        if close {
            self.suggestions = None;
            self.thumbs.forget_prefix("sug:");
        } else if again {
            self.open_suggestions();
        } else if let Some(l) = jump {
            self.thumbs.forget_prefix("sug:");
            self.jump_to(l);
        }
    }
}

/// Fortschritt und Text für den Balken der Ansicht: „Referenz 35 %“, „Sprungtabelle“, „Vorschau“,
/// „Pixel 72 %“. Der Balken zeigt den Fortschritt der jeweiligen Phase.
pub fn view_progress_label(st: &fz_engine::EngineStatus) -> (f32, String) {
    let pct = |f: f32| (f.clamp(0.0, 1.0) * 100.0).floor() as u32;
    match st.phase {
        Phase::Reference => (st.progress, trf!("Referenz {} %", pct(st.progress))),
        Phase::Table => (0.0, tr("Sprungtabelle").to_string()),
        Phase::Preview => (0.03, tr("Vorschau").to_string()),
        Phase::Pixels => (st.progress, trf!("Pixel {} %", pct(st.progress))),
        Phase::Idle | Phase::Done => (1.0, tr("Fertig").to_string()),
    }
}

fn overlay_frame(p: &theme::Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.panel.gamma_multiply(0.96))
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(theme::RADIUS_BIG))
        .inner_margin(Margin::same(14))
        .shadow(egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(120) })
}

/// Rechteck mit festem Seitenverhältnis zwischen zwei Punkten (Rahmen-Zoom).
fn box_rect(a: Pos2, b: Pos2, aspect: f32) -> Rect {
    let dx = (b.x - a.x).abs();
    let dy = (b.y - a.y).abs();
    let (w, h) = if dx / aspect > dy { (dx, dx / aspect) } else { (dy * aspect, dy) };
    let x0 = if b.x >= a.x { a.x } else { a.x - w };
    let y0 = if b.y >= a.y { a.y } else { a.y - h };
    Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_labels() {
        let st = |phase, progress| fz_engine::EngineStatus { phase, progress, ..Default::default() };
        assert_eq!(view_progress_label(&st(Phase::Reference, 0.354)).1, "Referenz 35 %");
        assert_eq!(view_progress_label(&st(Phase::Pixels, 0.72)).1, "Pixel 72 %");
        assert_eq!(view_progress_label(&st(Phase::Pixels, 0.999)).1, "Pixel 99 %");
        assert_eq!(view_progress_label(&st(Phase::Table, 0.0)).1, "Sprungtabelle");
        let (f, _) = view_progress_label(&st(Phase::Pixels, 0.5));
        assert!((f - 0.5).abs() < 1e-6);
        fz_i18n::with_lang(fz_i18n::Lang::En, || {
            assert_eq!(view_progress_label(&st(Phase::Pixels, 0.72)).1, "Pixels 72 %");
            assert_eq!(view_progress_label(&st(Phase::Reference, 0.354)).1, "Reference 35 %");
        });
    }

    #[test]
    fn box_keeps_aspect() {
        let r = box_rect(Pos2::new(100.0, 100.0), Pos2::new(260.0, 120.0), 16.0 / 9.0);
        assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 1e-4);
        assert_eq!(r.min, Pos2::new(100.0, 100.0));
        let r2 = box_rect(Pos2::new(100.0, 100.0), Pos2::new(50.0, 0.0), 16.0 / 9.0);
        assert!(r2.max.x <= 100.0 + 1e-3 && r2.max.y <= 100.0 + 1e-3);
    }
}
