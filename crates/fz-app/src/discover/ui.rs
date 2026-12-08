//! Zeichnen der Entdecken-Werkzeuge über dem Bild: Markierungen („Was ist hier?“), Zielwahl mit
//! Bildkarten, „Form verdoppeln“ mit Sofort-Vorschau, Live-Hinweis, Spiralflug, Interessant-Karte,
//! Tiefenleiste; dazu das Aufklappmenü „Entdecken“ der Werkzeugleiste.
//!
//! Alle Texte in einfacher Sprache; Fachangaben (Periode, Präperiode, Multiplikator) nur im
//! Expertenmodus (Einstellungen).

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2,
};
use fz_core::navigate::{InflectionPreview, TargetKind};
use fz_core::structure::{Feature, FeatureKind};
use fz_i18n::{dec, tr, trc, trf};

use crate::app::App;
use crate::theme::{self, icon};

/// Größe der Vorschau von „Form verdoppeln“ (Pixel).
pub const PREVIEW_SIZE: (u32, u32) = (384, 216);

/// Vorschau aus dem gefärbten Bild (`colored`, `w × h`) über die Inflection-Abbildung; Stellen ohne
/// Quelle im Bild werden dunkel. (Welle 1; die Oberfläche nutzt seit Welle 2
/// [`super::preview::PreviewSource`] mit Umgebungsbild.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn remap_preview(colored: &[u8], w: u32, h: u32, prev: &InflectionPreview, pw: u32, ph: u32) -> Vec<u8> {
    let mut out = vec![0u8; (pw * ph * 4) as usize];
    for y in 0..ph {
        for x in 0..pw {
            let o = ((y * pw + x) * 4) as usize;
            match prev.source(x as f64, y as f64, pw, ph) {
                Some((sx, sy)) => {
                    let (xi, yi) = ((sx + 0.5).floor().clamp(0.0, w as f64 - 1.0) as u32, (sy + 0.5).floor().clamp(0.0, h as f64 - 1.0) as u32);
                    let i = ((yi * w + xi) * 4) as usize;
                    out[o..o + 4].copy_from_slice(&colored[i..i + 4]);
                    out[o + 3] = 255;
                }
                None => out[o..o + 4].copy_from_slice(&[18, 20, 26, 255]),
            }
        }
    }
    out
}

/// Bildschirmposition eines Bildpixels (Mittelpunktkonvention von `navigate_pixel`).
fn px_to_screen(rect: Rect, w: u32, h: u32, p: (f64, f64)) -> Pos2 {
    Pos2::new(
        rect.left() + ((p.0 + 0.5) / w as f64) as f32 * rect.width(),
        rect.top() + ((p.1 + 0.5) / h as f64) as f32 * rect.height(),
    )
}

/// Beschriftung in einem dunklen Schild (lesbar auf jedem Bild).
fn label_box(painter: &egui::Painter, at: Pos2, text: &str, max_w: f32) -> Rect {
    let galley = painter.layout(text.to_string(), FontId::proportional(13.0), Color32::WHITE, max_w);
    let r = Rect::from_min_size(at, galley.size() + Vec2::new(14.0, 8.0));
    painter.rect_filled(r, CornerRadius::same(6), Color32::from_black_alpha(200));
    painter.rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, Color32::from_white_alpha(60)), egui::StrokeKind::Inside);
    painter.galley(r.min + Vec2::new(7.0, 4.0), galley, Color32::WHITE);
    r
}

/// Markierung „Minibrot“: Ring mit Punkt.
fn paint_minibrot_marker(painter: &egui::Painter, c: Pos2, r: f32, col: Color32, strong: bool) {
    let w = if strong { 3.0 } else { 2.0 };
    painter.circle_stroke(c, r, Stroke::new(w + 1.5, Color32::from_black_alpha(170)));
    painter.circle_stroke(c, r, Stroke::new(w, col));
    painter.circle_filled(c, 2.5, Color32::WHITE);
}

/// Markierung „Spiralzentrum“: kleine logarithmische Spirale (Drehsinn wie die echte Spirale).
fn paint_spiral_marker(painter: &egui::Painter, c: Pos2, r: f32, col: Color32, turn_sign: f64, strong: bool) {
    let pts: Vec<Pos2> = (0..=60)
        .map(|i| {
            let t = i as f64 / 60.0;
            let a = t * 2.6 * std::f64::consts::TAU * if turn_sign < 0.0 { -1.0 } else { 1.0 };
            let rr = r as f64 * (0.15 + 0.85 * t);
            Pos2::new(c.x + (rr * a.cos()) as f32, c.y - (rr * a.sin()) as f32)
        })
        .collect();
    let w = if strong { 2.6 } else { 1.8 };
    painter.add(Shape::line(pts.clone(), Stroke::new(w + 1.5, Color32::from_black_alpha(170))));
    painter.add(Shape::line(pts, Stroke::new(w, col)));
    painter.circle_filled(c, 2.2, Color32::WHITE);
}

/// Text zu einer Struktur (Tooltip): einfach, mit Fachangaben im Expertenmodus.
pub fn feature_text(f: &Feature, expert: bool, view_zoom_log2: f64) -> String {
    let mut s = match f.kind {
        FeatureKind::Minibrot => {
            let depth = f
                .targets
                .iter()
                .find(|t| t.kind == TargetKind::Minibrot)
                .map(|t| trf!(" Tiefe {}.", theme::zoom_label(t.zoom_log2 * std::f64::consts::LOG10_2)))
                .unwrap_or_default();
            trf!("Minibrot – eine kleine Kopie der ganzen Form.{}\nKlicken: Ziel wählen (Julia-Form, Form verdoppeln, Minibrot).", depth)
        }
        FeatureKind::Spiral => {
            let sp = f.multiplier.unwrap_or(fz_core::misiurewicz::Spiral { repeat_zoom_log2: 1.0, turn: 0.0 });
            let dir = if sp.turn >= 0.0 { tr("links herum") } else { tr("rechts herum") };
            trf!(
                "Spiralzentrum – beim Hineinzoomen dreht sich das Bild hier endlos ({}).\nKlicken: hinfliegen; danach Spiralflug mit Umschalt+S.",
                dir
            )
        }
    };
    if expert {
        match f.kind {
            FeatureKind::Minibrot => {
                let size = f.size.map(|z| z.log2).unwrap_or(f64::NAN);
                s.push_str(&trf!(
                    "\n\nPeriode {} · Größe 2^{} (Ansicht 2^{}) · Drehung {}°{}",
                    theme::thousands(f.period as u64),
                    dec(size, 1),
                    dec(fz_core::navigate::half_height_log2(view_zoom_log2), 1),
                    dec(f.size.map(|z| z.arg.to_degrees()).unwrap_or(0.0), 1),
                    f.atom_log2.map(|a| trf!(" · Atom-Domäne 2^{}", dec(a, 1))).unwrap_or_default()
                ));
            }
            FeatureKind::Spiral => {
                if let Some(sp) = f.multiplier {
                    s.push_str(&trf!(
                        "\n\nMisiurewicz-Punkt M({}, {}) (Präperiode, Periode) · |D| = 2^{} · arg D = {}° · {}° je Zoom × 10",
                        f.preperiod,
                        f.period,
                        dec(sp.repeat_zoom_log2, 2),
                        dec(sp.turn.to_degrees(), 2),
                        dec(sp.degrees_per_zoom10(), 1)
                    ));
                }
            }
        }
    }
    s
}

/// Plakette/Karte im Stil der übrigen Überlagerungen.
pub(super) fn panel_frame(p: &theme::Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.panel.gamma_multiply(0.96))
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(theme::RADIUS_BIG))
        .inner_margin(Margin::same(12))
        .shadow(egui::Shadow { offset: [0, 6], blur: 22, spread: 0, color: Color32::from_black_alpha(120) })
}

impl App {
    /// Alle Entdecken-Überlagerungen (nach der Eingabe der Bildfläche, mit deren Antwort für Klicks).
    pub fn paint_discover(&mut self, ui: &mut egui::Ui, resp: &egui::Response, rect: Rect) {
        let ctx = ui.ctx().clone();
        self.paint_heat_map(ui, rect);
        self.paint_structure_markers(ui, resp, rect);
        self.paint_double_pick(ui, resp, rect);
        self.paint_depth_bar(ui, resp, rect);
        if self.discover.chooser.is_some() {
            self.chooser_strip(&ctx, ui, rect);
        }
        if self.discover.doubling.is_some() {
            self.doubling_panel(&ctx, ui, rect);
        }
        if self.discover.structures.is_some() {
            self.structure_panel(&ctx, rect);
        }
        if self.discover.flight.is_some() {
            self.flight_badge(&ctx, rect);
        } else if self.discover.hint.is_some()
            && self.discover.chooser.is_none()
            && self.discover.doubling.is_none()
            && self.suggestions.is_none()
            && self.minibrot.is_none()
            && self.discover.morph.is_none()
            && self.discover.autopilot.is_none()
        {
            self.hint_badge(&ctx, rect);
        }
        // Welle 2
        if self.discover.morph.is_some() {
            self.morph_panel(&ctx, rect);
        }
        if self.discover.autopilot.is_some() {
            self.autopilot_panel(&ctx, rect);
        }
        if self.discover.gallery.open {
            self.gallery_panel(&ctx, rect);
        }
    }

    /// Interessant-Karte: Wärmefarben je Kachel, an die aktuelle Ansicht angepasst.
    fn paint_heat_map(&self, ui: &egui::Ui, rect: Rect) {
        let Some(hm) = &self.discover.heat else { return };
        if !crate::view::same_content(&hm.loc, &self.loc) {
            return;
        }
        let [w, h] = self.explore_size();
        let cur = self.view_loc();
        let Some(c) = crate::view::image_corners(&hm.loc, w as f64 / h as f64, &cur) else { return };
        let hc = rect.height() as f64;
        let to = |q: [f64; 2]| Pos2::new((rect.center().x as f64 + q[0] * hc) as f32, (rect.center().y as f64 + q[1] * hc) as f32);
        let [tl, tr, br, bl] = c.map(to);
        let at = |u: f32, v: f32| -> Pos2 {
            let top = tl + (tr - tl) * u;
            let bot = bl + (br - bl) * u;
            top + (bot - top) * v
        };
        let painter = ui.painter().with_clip_rect(rect);
        // Weiches Netz über die Kachelmitten: Werte an den Gitterpunkten (Mittel der angrenzenden
        // Kacheln), Farben dazwischen interpoliert. Ruhige Stellen werden leicht abgedunkelt, spannende
        // warm eingefärbt (gelb → orange → rot).
        let (nx, ny) = (hm.nx, hm.ny);
        let val = |gx: usize, gy: usize| -> f32 {
            let (mut s, mut n) = (0.0, 0.0);
            for (tx, ty) in [(gx.wrapping_sub(1), gy.wrapping_sub(1)), (gx, gy.wrapping_sub(1)), (gx.wrapping_sub(1), gy), (gx, gy)] {
                if tx < nx && ty < ny {
                    s += hm.values[ty * nx + tx];
                    n += 1.0;
                }
            }
            if n > 0.0 { s / n } else { 0.0 }
        };
        let color = |s: f32| -> Color32 {
            if s < 0.35 {
                Color32::from_black_alpha((40.0 + 130.0 * (1.0 - s / 0.35)) as u8)
            } else {
                let t = ((s - 0.35) / 0.65).clamp(0.0, 1.0);
                Color32::from_rgba_unmultiplied(255, (210.0 - 190.0 * t) as u8, (40.0 + 20.0 * t) as u8, (50.0 + 120.0 * t) as u8)
            }
        };
        let mut mesh = egui::Mesh::default();
        for gy in 0..=ny {
            for gx in 0..=nx {
                mesh.colored_vertex(at(gx as f32 / nx as f32, gy as f32 / ny as f32), color(val(gx, gy)));
            }
        }
        let idx = |gx: usize, gy: usize| (gy * (nx + 1) + gx) as u32;
        for gy in 0..ny {
            for gx in 0..nx {
                mesh.add_triangle(idx(gx, gy), idx(gx + 1, gy), idx(gx + 1, gy + 1));
                mesh.add_triangle(idx(gx, gy), idx(gx + 1, gy + 1), idx(gx, gy + 1));
            }
        }
        painter.add(Shape::mesh(mesh));
        // `tr` ist hier eine Ecke des Bildes, daher voll qualifiziert
        let legend = fz_i18n::tr("Interessant-Karte: je wärmer, desto mehr Details (H schaltet aus)");
        let galley = painter.layout_no_wrap(legend.into(), FontId::proportional(12.5), Color32::WHITE);
        let r = Rect::from_min_size(Pos2::new(rect.left() + 10.0, rect.bottom() - 32.0), galley.size() + Vec2::new(14.0, 8.0));
        painter.rect_filled(r, CornerRadius::same(6), Color32::from_black_alpha(170));
        painter.galley(r.min + Vec2::new(7.0, 4.0), galley, Color32::WHITE);
    }

    /// Markierungen von „Was ist hier?“ und der Zielwahl; Klick auf eine Markierung.
    fn paint_structure_markers(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) {
        let p = theme::pal(ui);
        let [w, h] = self.explore_size();
        let cur = self.view_loc().into_owned();
        let painter = ui.painter().with_clip_rect(rect);
        let hover = resp.hover_pos();
        let expert = self.settings.expert_mode;
        let mut clicked: Option<Feature> = None;
        // Zielwahl: Kern markieren
        if let Some(c) = &self.discover.chooser {
            let pos = px_to_screen(rect, w, h, fz_core::structure::navigate_pixel(&cur, w, h, &c.target.nucleus));
            if rect.expand(20.0).contains(pos) {
                paint_minibrot_marker(&painter, pos, 12.0, p.accent, true);
                label_box(&painter, pos + Vec2::new(16.0, -10.0), tr("Minibrot"), 200.0);
            }
        }
        let Some(s) = &self.discover.structures else { return };
        let mut tip: Option<(Pos2, String)> = None;
        for f in &s.features {
            let pos = px_to_screen(rect, w, h, fz_core::structure::navigate_pixel(&cur, w, h, &f.point));
            if !rect.contains(pos) {
                continue;
            }
            let near = hover.is_some_and(|hp| hp.distance(pos) < 16.0);
            match f.kind {
                FeatureKind::Minibrot => {
                    // Ring mindestens so groß wie das Minibrot auf dem Bildschirm
                    let size_px = f
                        .size
                        .map(|z| (z.log2 - cur.spacing(h).log2_abs()).exp2() as f32 * rect.height() / h as f32 * 1.2)
                        .unwrap_or(0.0);
                    let col = if near { p.accent } else { Color32::from_rgb(120, 220, 255) };
                    paint_minibrot_marker(&painter, pos, size_px.clamp(9.0, 60.0), col, near);
                }
                FeatureKind::Spiral => {
                    let col = if near { p.accent } else { Color32::from_rgb(255, 200, 90) };
                    let sign = f.multiplier.map(|m| m.turn).unwrap_or(1.0);
                    paint_spiral_marker(&painter, pos, 11.0, col, sign, near);
                }
            }
            if near {
                tip = Some((pos, feature_text(f, expert, cur.zoom_log2)));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if resp.clicked_by(PointerButton::Primary)
                    && self.canvas.mode == crate::app::CanvasMode::Normal
                    && self.discover.doubling.is_none()
                {
                    clicked = Some(f.clone());
                }
            }
        }
        if let Some((pos, text)) = tip {
            let top = ui
                .ctx()
                .layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("struktur-tooltip")))
                .with_clip_rect(rect);
            let mut at = pos + Vec2::new(18.0, 8.0);
            if at.x > rect.right() - 330.0 {
                at.x = pos.x - 340.0;
            }
            if at.y > rect.bottom() - 90.0 {
                at.y = pos.y - 90.0;
            }
            label_box(&top, at, &text, 320.0);
        }
        if let Some(f) = clicked {
            self.open_feature(&f);
        }
    }

    /// „Form verdoppeln“: Suchkreis am Mauszeiger, Klickpunkt und Mitte der gefundenen Form.
    fn paint_double_pick(&self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let [w, h] = self.explore_size();
        if self.canvas.mode == crate::app::CanvasMode::PickDouble
            && let Some(hp) = resp.hover_pos()
            && rect.contains(hp)
        {
            let r = 0.05 * rect.height();
            painter.circle_stroke(hp, r, Stroke::new(3.0, Color32::from_black_alpha(160)));
            painter.circle_stroke(hp, r, Stroke::new(1.5, Color32::WHITE));
            label_box(&painter, hp + Vec2::new(r + 6.0, -12.0), tr("Hier verdoppeln"), 200.0);
        }
        if let Some(d) = &self.discover.doubling {
            let cur = self.view_loc();
            if crate::view::same_content(&d.raw_loc, &cur) {
                // Klickpunkt im aktuellen Bild
                let mut l = d.raw_loc.clone();
                l.center_on_pixel(d.click.0, d.click.1, d.raw.width, d.raw.height);
                let cp = fz_core::RefPoint::center_of(&l);
                let pos = px_to_screen(rect, w, h, fz_core::structure::navigate_pixel(&cur, w, h, &cp));
                painter.circle_stroke(pos, 0.05 * rect.height(), Stroke::new(1.5, Color32::from_white_alpha(140)));
                if let Some(t) = &d.target {
                    let np = px_to_screen(rect, w, h, fz_core::structure::navigate_pixel(&cur, w, h, &t.nucleus));
                    paint_minibrot_marker(&painter, np, 10.0, theme::pal(ui).accent, true);
                }
            }
        }
    }

    /// Tiefenleiste am rechten Bildrand: angeflogene Strukturen, aktuelle Tiefe; Klick springt zurück.
    fn paint_depth_bar(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) {
        if self.discover.path.is_empty() || rect.height() < 200.0 {
            return;
        }
        let p = theme::pal(ui);
        let zmax = self.discover.path.iter().map(|m| m.zoom_log2).fold(self.loc.zoom_log2, f64::max).max(8.0) * 1.05;
        let bar = Rect::from_min_max(
            Pos2::new(rect.right() - 22.0, rect.top() + 40.0),
            Pos2::new(rect.right() - 14.0, rect.bottom() - 70.0),
        );
        let y_of = |z: f64| bar.top() + (z.max(0.0) / zmax) as f32 * bar.height();
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(bar, CornerRadius::same(4), Color32::from_black_alpha(140));
        painter.rect_stroke(bar, CornerRadius::same(4), Stroke::new(1.0, Color32::from_white_alpha(60)), egui::StrokeKind::Inside);
        // aktuelle Tiefe
        let yc = y_of(self.loc.zoom_log2);
        painter.add(Shape::convex_polygon(
            vec![Pos2::new(bar.left() - 8.0, yc - 5.0), Pos2::new(bar.left() - 1.0, yc), Pos2::new(bar.left() - 8.0, yc + 5.0)],
            p.accent,
            Stroke::new(1.0, Color32::from_black_alpha(160)),
        ));
        let hover = resp.hover_pos();
        let mut jump = None;
        let mut tip = None;
        for (i, m) in self.discover.path.iter().enumerate() {
            let c = Pos2::new(bar.center().x, y_of(m.zoom_log2));
            let near = hover.is_some_and(|hp| hp.distance(c) < 8.0);
            painter.circle_filled(c, if near { 5.0 } else { 3.5 }, if near { p.accent } else { Color32::WHITE });
            if near {
                tip = Some((c, trf!("{} · Zoom {} – klicken springt zurück", m.label, theme::zoom_label(m.zoom_log2 * std::f64::consts::LOG10_2))));
                if resp.clicked_by(PointerButton::Primary) {
                    jump = Some(i);
                }
            }
        }
        if let Some((c, t)) = tip {
            let galley = painter.layout_no_wrap(t, FontId::proportional(12.5), Color32::WHITE);
            let r = Rect::from_min_size(Pos2::new(c.x - galley.size().x - 26.0, c.y - 10.0), galley.size() + Vec2::new(12.0, 6.0));
            painter.rect_filled(r, CornerRadius::same(6), Color32::from_black_alpha(200));
            painter.galley(r.min + Vec2::new(6.0, 3.0), galley, Color32::WHITE);
        }
        if let Some(i) = jump {
            let m = self.discover.path[i].clone();
            self.discover.path.truncate(i + 1);
            self.jump_to(m.loc);
        }
    }

    /// Zielwahl mit drei Bildkarten (Julia-Form · Form verdoppeln · Minibrot) und weiteren Stufen.
    fn chooser_strip(&mut self, ctx: &egui::Context, ui: &egui::Ui, rect: Rect) {
        let p = theme::pal(ui);
        let Some(c) = &self.discover.chooser else { return };
        let key = c.key;
        let period = c.target.period;
        let d = fz_core::hp::power_degree(c.target.location.formula);
        // Drei Karten in wachsender Tiefe; liegt die Julia-Form flacher als die Ansicht, rückt die
        // nächste tiefere Formstufe nach (Welle 2)
        let kinds: Vec<TargetKind> =
            c.target.targets.iter().map(|t| t.kind).chain(std::iter::once(TargetKind::Minibrot)).collect();
        let main: Vec<(TargetKind, fz_core::Location)> = fz_core::navigate::main_targets(&kinds)
            .into_iter()
            .filter_map(|k| match k {
                TargetKind::Minibrot => Some((k, c.target.location.clone())),
                k => c.target.targets.iter().find(|t| t.kind == k).map(|t| (k, t.location.clone())),
            })
            .collect();
        let more: Vec<(TargetKind, fz_core::Location)> = c
            .target
            .targets
            .iter()
            .filter(|t| matches!(t.kind, TargetKind::Shape(_)) && !main.iter().any(|(k, _)| *k == t.kind))
            .map(|t| (t.kind, t.location.clone()))
            .collect();
        let mut choose = None;
        let mut close = false;
        // Tasten 1–3 wählen die Karten
        if !ctx.text_edit_focused() {
            for (i, key) in [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3].iter().enumerate() {
                if i < main.len() && ctx.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, *key)) {
                    choose = Some(main[i].0);
                }
            }
        }
        let card_w = ((rect.width() - 120.0) / 3.0).clamp(130.0, 220.0);
        egui::Area::new(egui::Id::unique("zielwahl"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(rect.center().x, rect.bottom() - 16.0))
            .show(ctx, |ui| {
                panel_frame(p).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}  {}", icon::CROSSHAIR, tr("Ziel wählen"))).heading());
                        ui.label(
                            RichText::new(trf!("Minibrot der Periode {}", theme::thousands(period as u64))).color(p.text_weak),
                        )
                        .on_hover_text(tr("Die Periode zählt, nach wie vielen Schritten sich die Rechnung im Minibrot wiederholt – je größer, desto tiefer liegt es."));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, icon::X, tr("Schließen (Esc)"), true).clicked() {
                                close = true;
                            }
                        });
                    });
                    theme::hint(ui, tr("Wie tief soll es gehen? Klicke auf ein Bild (oder Taste 1, 2, 3)."));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        for (i, (kind, loc)) in main.iter().enumerate() {
                            let k = format!("ziel:{key}:{kind:?}");
                            let col = self.coloring.clone();
                            let l = loc.clone();
                            let tex = self.thumbs.get(ui.ctx(), &k, false, || crate::thumbs::thumb_job(l, col));
                            let failed = self.thumbs.is_failed(&k);
                            let title = format!("{}  {} · Zoom {}", i + 1, kind.name_de(d), theme::zoom_label(loc.zoom_log10()));
                            let tip = match kind {
                                TargetKind::JuliaForm => tr("Julia-Form: die Form, die das Minibrot umgibt – zweifach, wie eine Blüte.").to_string(),
                                TargetKind::Shape(1) => tr("Form verdoppeln: Was du jetzt siehst, erscheint doppelt um die Mitte.").to_string(),
                                TargetKind::Shape(_) => trf!("Was du jetzt siehst, erscheint {}-fach um die Mitte.", kind.symmetry(d)),
                                _ => tr("Minibrot: die kleine Kopie des Apfelmännchens selbst.").to_string(),
                            };
                            // Zoom auch im Tooltip: Bei schmalen Karten kürzt die Unterschrift
                            let tip = format!("{tip}\n{title}");
                            let r = crate::ui_side::thumb_card(ui, card_w, tex.as_ref().map(|t| t.id()), &title, false, failed)
                                .on_hover_text(tip);
                            if r.clicked() {
                                choose = Some(*kind);
                            }
                        }
                    });
                    if !more.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("Noch mehr Symmetrie:")).color(p.text_weak));
                            for (kind, loc) in &more {
                                if theme::button(ui, kind.name_de(d))
                                    .on_hover_text(trf!(
                                        "Die aktuelle Form {}-fach um die Mitte (Zoom {}).",
                                        kind.symmetry(d),
                                        theme::zoom_label(loc.zoom_log10())
                                    ))
                                    .clicked()
                                {
                                    choose = Some(*kind);
                                }
                            }
                        });
                    }
                });
            });
        if close {
            self.close_chooser();
        } else if let Some(k) = choose {
            self.choose_target(k);
        }
    }

    /// Karte „Form verdoppeln“: Sofort-Vorschau, Stufe, „Los“.
    fn doubling_panel(&mut self, ctx: &egui::Context, ui: &egui::Ui, rect: Rect) {
        let p = theme::pal(ui);
        let Some(d) = &self.discover.doubling else { return };
        let (pw, ph) = PREVIEW_SIZE;
        let scale = ((rect.height() * 0.42) / ph as f32).clamp(0.6, 1.3);
        let size = Vec2::new(pw as f32 * scale, ph as f32 * scale);
        let tex = d.texture.as_ref().map(|(_, t)| t.id());
        let ready = d.target.is_some();
        let err = d.error.clone();
        let k = d.k;
        let stages: Vec<u32> = d
            .target
            .as_ref()
            .map(|t| t.targets.iter().filter_map(|x| if let TargetKind::Shape(k) = x.kind { Some(k) } else { None }).collect())
            .unwrap_or_default();
        let deg = fz_core::hp::power_degree(d.raw_loc.formula);
        let job = self.discover.target_job.as_ref().map(|j| (j.progress, if j.phase.is_empty() { tr("Suche startet").to_string() } else { j.phase.clone() }));
        let mut go = false;
        let mut cancel = false;
        let mut stage = None;
        egui::Area::new(egui::Id::unique("form-verdoppeln-karte"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(rect.center().x, rect.bottom() - 16.0))
            .show(ctx, |ui| {
                panel_frame(p).show(ui, |ui| {
                    ui.set_width(size.x);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}  {}", icon::COPY, tr("Form verdoppeln"))).heading());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, icon::X, tr("Abbrechen (Esc)"), true).clicked() {
                                cancel = true;
                            }
                        });
                    });
                    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                    match (tex, &err) {
                        (Some(t), _) => {
                            theme::paint_texture_rounded(ui.painter(), r, t, theme::RADIUS);
                            ui.painter().text(
                                r.left_bottom() + Vec2::new(8.0, -8.0),
                                Align2::LEFT_BOTTOM,
                                tr("Vorschau aus dem jetzigen Bild"),
                                FontId::proportional(12.0),
                                Color32::from_white_alpha(200),
                            );
                        }
                        (None, Some(e)) => {
                            ui.painter().rect_filled(r, CornerRadius::same(theme::RADIUS), p.surface);
                            ui.put(r.shrink(16.0), egui::Label::new(RichText::new(e).color(p.text)).wrap());
                        }
                        (None, None) => {
                            theme::paint_placeholder(ui, r, theme::RADIUS);
                            if let Some((f, ph)) = &job {
                                let inner = r.shrink2(Vec2::new(24.0, r.height() / 2.0 - 30.0));
                                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                                    ui.label(RichText::new(ph).color(p.text));
                                    theme::big_progress(ui, *f, &format!("{:.0} %", f * 100.0), false);
                                });
                            }
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ready {
                            for s in &stages {
                                let lbl = trf!("{}-fach", deg.pow(*s));
                                if ui.selectable_label(*s == k, lbl).on_hover_text(tr("Wie oft die Form um die Mitte erscheinen soll")).clicked() {
                                    stage = Some(*s);
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::primary_button(ui, format!("{}  {}", icon::AIRPLANE_TILT, tr("Los"))).on_hover_text(tr("Hinfliegen (Enter)")).clicked() {
                                    go = true;
                                }
                            });
                        } else if err.is_none() {
                            theme::hint(ui, tr("Fractalzoom sucht die Mitte der Form, die du angeklickt hast …"));
                        } else {
                            theme::hint(ui, tr("Klicke mit „Form verdoppeln“ (F) an eine andere Stelle."));
                        }
                    });
                });
            });
        if ready && !ctx.text_edit_focused() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            go = true;
        }
        if let Some(s) = stage {
            self.set_double_stage(s);
        }
        if cancel {
            self.cancel_target_job();
            self.discover.doubling = None;
        } else if go {
            self.double_go();
        }
    }

    /// Ergebnisliste von „Was ist hier?“ (oben links im Bild).
    fn structure_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(s) = &self.discover.structures else { return };
        let running = s.handle.is_some();
        let n_mini = s.features.iter().filter(|f| f.kind == FeatureKind::Minibrot).count();
        let n_spiral = s.features.iter().filter(|f| f.kind == FeatureKind::Spiral).count();
        let progress = s.progress;
        let phase = s.phase.clone();
        let sym = s.symmetry;
        let mut close = false;
        egui::Area::new(egui::Id::unique("was-ist-hier"))
            .order(egui::Order::Foreground)
            .pivot(Align2::LEFT_TOP)
            .fixed_pos(Pos2::new(rect.left() + 12.0, rect.top() + 40.0))
            .show(ctx, |ui| {
                let p = theme::pal(ui);
                panel_frame(p).show(ui, |ui| {
                    ui.set_width(250.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}  {}", icon::MAGNIFYING_GLASS, tr("Was ist hier?"))).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, icon::X, tr("Markierungen ausblenden (Esc, I)"), true).clicked() {
                                close = true;
                            }
                        });
                    });
                    let row = |ui: &mut egui::Ui, glyph: &str, col: Color32, text: String, tip: &str| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(glyph).size(16.0).color(col));
                            ui.label(text).on_hover_text(tip);
                        });
                    };
                    row(
                        ui,
                        icon::CIRCLE_DASHED,
                        Color32::from_rgb(120, 220, 255),
                        match n_mini {
                            0 => tr("keine Minibrots").into(),
                            1 => tr("1 Minibrot").into(),
                            n => trf!("{} Minibrots", n),
                        },
                        tr("Minibrot = kleine Kopie der ganzen Form. Klick auf den Ring: Ziel wählen."),
                    );
                    row(
                        ui,
                        icon::SPIRAL,
                        Color32::from_rgb(255, 200, 90),
                        match n_spiral {
                            0 => tr("keine Spiralzentren").into(),
                            1 => tr("1 Spiralzentrum").into(),
                            n => trf!("{} Spiralzentren", n),
                        },
                        tr("Spiralzentrum = Stelle, an der sich das Bild beim Zoomen endlos dreht."),
                    );
                    if let Some((m, v)) = sym
                        && v > 0.45
                    {
                        row(
                            ui,
                            icon::FLOWER,
                            Color32::from_rgb(200, 150, 255),
                            trf!("Du bist in einer Form mit {}-facher Symmetrie", m),
                            tr("Die Mitte des Bildes ist eine verdoppelte Form (Julia-Form). „Form verdoppeln“ (F) macht daraus noch mehr Arme."),
                        );
                    }
                    if running {
                        theme::big_progress(ui, progress, &format!("{:.0} %", progress * 100.0), false);
                        ui.label(RichText::new(phase).size(12.0).color(p.text_weak));
                    } else {
                        theme::hint(ui, tr("Fahre über eine Markierung für Einzelheiten, klicke zum Hinfliegen."));
                    }
                });
            });
        if close {
            self.close_structures();
        }
    }

    /// Plakette „Minibrot in der Nähe“ (unten links im Bild).
    fn hint_badge(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(h) = &self.discover.hint else { return };
        let text = h.text.clone();
        let mut follow = false;
        let mut dismiss = false;
        let lift = if self.settings.interest_map { 40.0 } else { 0.0 };
        egui::Area::new(egui::Id::unique("live-hinweis"))
            .order(egui::Order::Foreground)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(Pos2::new(rect.left() + 12.0, rect.bottom() - 14.0 - lift))
            .show(ctx, |ui| {
                let p = theme::pal(ui);
                egui::Frame::new()
                    .fill(Color32::from_black_alpha(190))
                    .stroke(Stroke::new(1.0, p.accent.gamma_multiply(0.8)))
                    .corner_radius(CornerRadius::same(theme::RADIUS))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::CIRCLE_DASHED).color(Color32::from_rgb(120, 220, 255)));
                            let r = ui
                                .add(egui::Button::new(RichText::new(&text).color(Color32::WHITE).size(13.0)).frame_when_inactive(false))
                                .on_hover_text(tr("Klicken (oder M): Ziele zu diesem Minibrot zeigen – Julia-Form, Form verdoppeln, Minibrot."));
                            if r.clicked() {
                                follow = true;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new(icon::X).color(Color32::from_white_alpha(180))).frame_when_inactive(false))
                                .on_hover_text(tr("Hinweis ausblenden"))
                                .clicked()
                            {
                                dismiss = true;
                            }
                        });
                    });
            });
        if follow {
            self.follow_hint();
        } else if dismiss {
            self.discover.hint_dismissed = self.discover.hint.take().map(|h| h.finding.view_generation);
        }
    }

    /// Plakette während des Spiralflugs.
    fn flight_badge(&mut self, ctx: &egui::Context, rect: Rect) {
        let mut stop = false;
        let deg = self.discover.flight.as_ref().map(|f| f.target.spiral.degrees_per_zoom10()).unwrap_or(0.0);
        egui::Area::new(egui::Id::unique("spiralflug"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(Pos2::new(rect.center().x, rect.top() + 40.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_black_alpha(190))
                    .corner_radius(CornerRadius::same(theme::RADIUS))
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::SPIRAL).size(18.0).color(Color32::from_rgb(255, 200, 90)));
                            let extra = if self.settings.expert_mode { trf!(" ({}° je Zoom × 10)", dec(deg, 0)) } else { String::new() };
                            ui.label(RichText::new(trf!("Spiralflug{} – Esc beendet", extra)).color(Color32::WHITE));
                            if ui.add(egui::Button::new(RichText::new(trc("anhalten", "Beenden")).color(Color32::WHITE)).small()).clicked() {
                                stop = true;
                            }
                        });
                    });
            });
        if stop {
            self.discover.flight = None;
        }
    }

    /// Aufklappmenü „Entdecken“ in der Werkzeugleiste (neben dem Knopf „Entdecken“).
    pub fn discover_tools_button(&mut self, ui: &mut egui::Ui) {
        let button = egui::Button::new(RichText::new(icon::CARET_DOWN))
            .min_size(Vec2::new(22.0, 32.0))
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .frame_when_inactive(false);
        let mut act: Option<crate::ui_menu::MenuAction> = None;
        let r = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            ui.set_min_width(320.0);
            self.discover_menu_items(ui, &mut act);
        });
        r.0.on_hover_text(tr("Alle Entdecken-Werkzeuge"));
        if let Some(a) = act {
            let ctx = ui.ctx().clone();
            self.run_menu_action(&ctx, a);
        }
    }

    /// Einträge der Entdecken-Werkzeuge (Menü und Werkzeugleiste).
    pub fn discover_menu_items(&self, ui: &mut egui::Ui, act: &mut Option<crate::ui_menu::MenuAction>) {
        use crate::ui_menu::MenuAction as A;
        let item = |ui: &mut egui::Ui, glyph: &str, text: &str, key: &str, enabled: bool, tip: &str| -> egui::Response {
            let mut b = egui::Button::new(format!("{glyph}  {text}")).frame_when_inactive(false);
            if !key.is_empty() {
                b = b.shortcut_text(RichText::new(key).size(12.0));
            }
            let r = ui.add_enabled(enabled, b);
            if enabled { r.on_hover_text(tip) } else { r.on_disabled_hover_text(tip) }
        };
        let (st_ok, st_why) = structure_tip(&self.loc);
        let (mb_ok, mb_why) = crate::discover::minibrot_availability(&self.loc);
        let mut set = |a: A, r: egui::Response| {
            if r.clicked() {
                *act = Some(a);
            }
        };
        set(A::Discover, item(ui, icon::SPARKLE, tr("Vorschläge in der Nähe"), "E", true, tr("Bilder von spannenden Stellen in diesem Bild")));
        set(
            A::WhatIsHere,
            item(ui, icon::MAGNIFYING_GLASS, tr("Was ist hier?"), "I", st_ok, if st_ok { tr("Markiert Minibrots und Spiralzentren im Bild") } else { st_why }),
        );
        set(A::Minibrot, item(ui, icon::CROSSHAIR, tr("Minibrot – Ziel wählen"), "M", mb_ok, mb_why));
        set(
            A::DoubleShape,
            item(ui, icon::COPY, tr("Form verdoppeln …"), "F", st_ok, if st_ok { tr("Klicke in eine Form: Sie erscheint doppelt um die Mitte") } else { st_why }),
        );
        set(
            A::Spiral,
            item(ui, icon::SPIRAL, tr("Zum Spiralzentrum"), "S", st_ok, if st_ok { tr("Fliegt zur nächsten Spirale nahe der Bildmitte") } else { st_why }),
        );
        set(
            A::SpiralFlight,
            item(
                ui,
                icon::PLAY,
                if self.discover.flight.is_some() { tr("Spiralflug beenden") } else { tr("Spiralflug") },
                tr("Umschalt+S"),
                self.discover.last_spiral.is_some() || self.discover.flight.is_some(),
                tr("Endloser Zoom auf das Spiralzentrum, das Bild dreht sich mit (erst „Zum Spiralzentrum“)"),
            ),
        );
        let heat_glyph = if self.settings.interest_map { icon::CHECK_SQUARE } else { icon::SQUARE };
        set(A::InterestMap, item(ui, heat_glyph, tr("Interessant-Karte"), "H", true, tr("Wärmefarben über Stellen mit vielen Details")));
        ui.separator();
        // Welle 2
        set(
            A::Gallery,
            item(ui, icon::SQUARES_FOUR, tr("Vielfalt-Galerie"), "G", true, tr("Sucht ab hier viele verschiedene schöne Stellen und zeigt sie als Galerie")),
        );
        let ap_on = self.discover.autopilot.is_some();
        set(
            A::Autopilot,
            item(
                ui,
                icon::AIRPLANE_IN_FLIGHT,
                if ap_on { tr("Autopilot beenden") } else { tr("Autopilot") },
                "A",
                true,
                tr("Fractalzoom fliegt selbst zu spannenden Stellen – du lenkst mit „Gefällt mir“ und „Zurück“"),
            ),
        );
        let (mo_ok, mo_why) = crate::discover::morph_availability(&self.loc);
        set(
            A::BuildSymmetry,
            item(
                ui,
                icon::SNOWFLAKE,
                if self.discover.morph.is_some() { tr("Symmetrie aufbauen beenden") } else { tr("Symmetrie aufbauen …") },
                "B",
                mo_ok || self.discover.morph.is_some(),
                mo_why,
            ),
        );
        let has_flight = self.discover.autopilot.as_ref().is_some_and(|a| !a.flight.stations.is_empty()) || self.discover.last_flight.is_some();
        set(
            A::FlightVideo,
            item(
                ui,
                icon::FILM_STRIP,
                tr("Letzten Flug als Video …"),
                "",
                has_flight,
                tr("Den letzten Autopilot-Flug als Zoomvideo speichern (öffnet den Video-Dialog)"),
            ),
        );
    }
}

fn structure_tip(loc: &fz_core::Location) -> (bool, &'static str) {
    crate::discover::structure_availability(loc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_remap_copies_pixels_and_darkens_outside() {
        // Ansicht 64×36, Kern in der Mitte, |s| winzig: die Mitte der Vorschau liest nahe der Bildmitte
        let view = fz_core::Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.5", "0.0", 10.0).unwrap();
        let nuc = fz_core::RefPoint::center_of(&view);
        let size = fz_core::navigate::ComplexSize { log2: -40.0, arg: 0.0 };
        let tz = fz_core::navigate::shape_stage_zoom(view.zoom_log2, size.log2, 1, 2);
        let (w, h) = (64u32, 36u32);
        let colored: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, 7, 9, 255]).collect();
        let prev = InflectionPreview::new(&view, w, h, &nuc, size, 2, 1, tz, 18);
        let out = remap_preview(&colored, w, h, &prev, 32, 18);
        assert_eq!(out.len(), 32 * 18 * 4);
        assert!(out.chunks(4).all(|p| p[3] == 255));
        // Ecken der Vorschau liegen außerhalb des Bildes (u² wächst): dunkel
        assert_eq!(&out[0..3], &[18, 20, 26]);
        assert!(feature_text(
            &Feature {
                kind: FeatureKind::Spiral,
                point: nuc.clone(),
                period: 2,
                preperiod: 2,
                size: None,
                atom_log2: None,
                multiplier: Some(fz_core::misiurewicz::Spiral { repeat_zoom_log2: 2.5, turn: 0.785 }),
                targets: vec![],
            },
            true,
            10.0
        )
        .contains("M(2, 2)"));
    }
}
