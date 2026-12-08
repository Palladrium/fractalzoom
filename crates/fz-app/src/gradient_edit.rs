//! Verlaufseditor: Farbbalken mit ziehbaren Farbpunkten.
//!
//! - Klick in den Balken: neuer Punkt (Farbe = Verlauf an dieser Stelle).
//! - Punkt ziehen: verschieben (zyklisch, darf über den Rand wandern).
//! - Rechtsklick auf einen Punkt oder Entf: löschen (mindestens 2 Punkte bleiben).
//! - Punkt anklicken: auswählen → Farbwähler darunter.

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use fz_color::{ColorStop, Gradient};

use crate::theme;

#[derive(Default, Clone)]
pub struct GradientEditState {
    pub selected: Option<usize>,
    dragging: Option<usize>,
    /// LUT-Cache für die Balkenanzeige (Verlauf, Textur).
    cache: Option<(Gradient, egui::TextureHandle)>,
}

/// Textur eines Verlaufs (1024 × 1), für Balken und Vorlagen.
pub fn gradient_texture(ctx: &egui::Context, name: &str, g: &Gradient) -> egui::TextureHandle {
    lut_texture(ctx, name, &g.lut())
}

/// Textur einer fertigen Farbtabelle (z. B. mit Bändern, `Coloring::lut`).
pub fn lut_texture(ctx: &egui::Context, name: &str, lut: &[[u8; 4]]) -> egui::TextureHandle {
    let mut rgba = Vec::with_capacity(lut.len() * 4);
    for c in lut {
        rgba.extend_from_slice(c);
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([lut.len(), 1], &rgba);
    ctx.load_texture(name, img, egui::TextureOptions::LINEAR)
}

/// Zeichnet einen Verlaufsbalken (abgerundet) in `rect`.
pub fn paint_gradient_bar(ui: &Ui, rect: Rect, tex: &egui::TextureHandle, offset: f32) {
    let painter = ui.painter();
    // Mit Phasenverschiebung: Textur-UV um offset verschieben (Textur wiederholt sich nicht → zwei Teile)
    let off = offset.rem_euclid(1.0);
    if off <= 1e-4 {
        painter.image(tex.id(), rect, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)), Color32::WHITE);
    } else {
        let split = rect.left() + rect.width() * (1.0 - off);
        let a = Rect::from_min_max(rect.min, Pos2::new(split, rect.bottom()));
        let b = Rect::from_min_max(Pos2::new(split, rect.top()), rect.max);
        painter.image(tex.id(), a, Rect::from_min_max(Pos2::new(off, 0.0), Pos2::new(1.0, 1.0)), Color32::WHITE);
        painter.image(tex.id(), b, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(off, 1.0)), Color32::WHITE);
    }
    let p = theme::pal(ui);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
}

/// Farbe des Verlaufs an Position `t` (wie die Färbung, aus der LUT).
pub fn sample(g: &Gradient, t: f32) -> [u8; 3] {
    let lut = g.lut();
    let c = fz_color::lut_lookup(&lut, t);
    [c[0], c[1], c[2]]
}

/// Der Editor. Gibt `true` zurück, wenn der Verlauf geändert wurde.
pub fn gradient_editor(ui: &mut Ui, g: &mut Gradient, st: &mut GradientEditState) -> bool {
    let mut changed = false;
    let p = theme::pal(ui);
    let width = ui.available_width();
    let bar_h = 34.0;
    let handle_h = 16.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, bar_h + handle_h + 4.0), Sense::click_and_drag());
    let bar = Rect::from_min_size(rect.min, Vec2::new(width, bar_h));
    let handles_y = bar.bottom() + 3.0;

    // Textur aktualisieren, wenn sich der Verlauf geändert hat
    let need = st.cache.as_ref().is_none_or(|(cg, _)| cg != g);
    if need {
        let t = gradient_texture(ui.ctx(), "verlauf-editor", g);
        st.cache = Some((g.clone(), t));
    }
    if let Some((_, tex)) = &st.cache {
        paint_gradient_bar(ui, bar, tex, 0.0);
    }

    let x_of = |pos: f32| bar.left() + pos.rem_euclid(1.0) * bar.width();
    let pos_of = |x: f32| ((x - bar.left()) / bar.width()).rem_euclid(1.0);

    // Treffer: nächster Punkt innerhalb 9 px horizontal (im Griff- oder Balkenbereich)
    let hit = |g: &Gradient, ptr: Pos2| -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (i, s) in g.stops.iter().enumerate() {
            let d = (x_of(s.pos) - ptr.x).abs();
            if d < 9.0 && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    };

    if let Some(ptr) = resp.interact_pointer_pos().or(resp.hover_pos()) {
        if resp.drag_started() {
            st.dragging = hit(g, ptr);
            if st.dragging.is_some() {
                st.selected = st.dragging;
            }
        }
        if resp.dragged()
            && let Some(i) = st.dragging
            && i < g.stops.len()
        {
            g.stops[i].pos = pos_of(ptr.x).min(0.9999);
            changed = true;
        }
        if resp.drag_stopped() {
            st.dragging = None;
        }
        if resp.clicked() {
            match hit(g, ptr) {
                Some(i) => st.selected = Some(i),
                None => {
                    // neuen Punkt einfügen
                    let t = pos_of(ptr.x);
                    let color = sample(g, t);
                    g.stops.push(ColorStop { pos: t, color });
                    st.selected = Some(g.stops.len() - 1);
                    changed = true;
                }
            }
        }
        if resp.secondary_clicked()
            && let Some(i) = hit(g, ptr)
            && g.stops.len() > 2
        {
            g.stops.remove(i);
            st.selected = None;
            changed = true;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(if hit(g, ptr).is_some() {
                egui::CursorIcon::Grab
            } else {
                egui::CursorIcon::Crosshair
            });
        }
    }
    let resp = resp.on_hover_text(fz_i18n::tr(
        "Klicken: neuen Farbpunkt setzen · Punkt ziehen: verschieben · Rechtsklick auf Punkt (oder Entf): löschen",
    ));

    // Entf löscht den ausgewählten Punkt (nur wenn kein Textfeld aktiv ist)
    if let Some(i) = st.selected
        && !ui.ctx().text_edit_focused()
        && ui.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
        && g.stops.len() > 2
        && i < g.stops.len()
    {
        g.stops.remove(i);
        st.selected = None;
        changed = true;
    }
    if st.selected.is_some_and(|i| i >= g.stops.len()) {
        st.selected = None;
    }

    // Griffe zeichnen (Dreieck + Farbfeld)
    let painter = ui.painter();
    for (i, s) in g.stops.iter().enumerate() {
        let x = x_of(s.pos);
        let sel = st.selected == Some(i);
        let c = Color32::from_rgb(s.color[0], s.color[1], s.color[2]);
        let outline = if sel { p.accent } else { p.text_weak };
        // Linie im Balken
        painter.line_segment(
            [Pos2::new(x, bar.top() + 2.0), Pos2::new(x, bar.bottom() - 2.0)],
            Stroke::new(1.0, Color32::from_white_alpha(90)),
        );
        let tri =
            vec![Pos2::new(x, handles_y), Pos2::new(x - 6.0, handles_y + 6.0), Pos2::new(x + 6.0, handles_y + 6.0)];
        painter.add(Shape::convex_polygon(tri, outline, Stroke::NONE));
        let sq = Rect::from_center_size(Pos2::new(x, handles_y + 11.0), Vec2::splat(if sel { 12.0 } else { 10.0 }));
        painter.rect_filled(sq, CornerRadius::same(3), c);
        painter.rect_stroke(
            sq,
            CornerRadius::same(3),
            Stroke::new(if sel { 2.0 } else { 1.0 }, outline),
            egui::StrokeKind::Outside,
        );
    }
    let _ = resp;
    changed
}

/// Ordnet die Punkte gleichmäßig an (Reihenfolge bleibt).
pub fn distribute_evenly(g: &mut Gradient) {
    g.stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let n = g.stops.len().max(1) as f32;
    for (i, s) in g.stops.iter_mut().enumerate() {
        s.pos = i as f32 / n;
    }
}

/// Kehrt die Richtung um.
pub fn reverse(g: &mut Gradient) {
    for s in &mut g.stops {
        s.pos = (1.0 - s.pos).rem_euclid(1.0).min(0.9999);
    }
    g.stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        let mut g = fz_color::presets::default_gradient();
        let n = g.stops.len();
        distribute_evenly(&mut g);
        assert_eq!(g.stops.len(), n);
        assert_eq!(g.stops[0].pos, 0.0);
        assert!((g.stops[1].pos - 1.0 / n as f32).abs() < 1e-6);
        reverse(&mut g);
        assert!(g.stops.iter().all(|s| (0.0..1.0).contains(&s.pos)));
        let c = sample(&fz_color::presets::default_gradient(), 0.0);
        assert_eq!(c, [0, 7, 100]);
    }
}
