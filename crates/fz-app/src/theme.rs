//! Aussehen: Farben, Schriften, Abstände und kleine gestaltete Bausteine (Knöpfe, Abschnitte, Umschalter).
//!
//! Schriften: Segoe UI wird zur Laufzeit aus `C:\Windows\Fonts` geladen (nicht mitgeliefert); fehlt sie,
//! bleiben die egui-Standardschriften. Icons: Phosphor (egui-phosphor, MIT).

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Response, RichText, Sense,
    Shadow, Stroke, TextStyle, Ui, Vec2,
};

pub use egui_phosphor::regular as icon;

use crate::settings::ThemeChoice;

/// Farbpalette einer Variante (dunkel/hell).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub canvas: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    pub accent_strong: Color32,
    pub on_accent: Color32,
    pub warn: Color32,
    pub error: Color32,
    pub ok: Color32,
}

pub const DARK: Palette = Palette {
    canvas: Color32::from_rgb(9, 10, 13),
    panel: Color32::from_rgb(20, 22, 28),
    surface: Color32::from_rgb(29, 32, 40),
    surface_hover: Color32::from_rgb(39, 43, 54),
    border: Color32::from_rgb(48, 53, 66),
    text: Color32::from_rgb(230, 233, 240),
    text_weak: Color32::from_rgb(150, 158, 175),
    accent: Color32::from_rgb(124, 146, 255),
    accent_strong: Color32::from_rgb(92, 112, 240),
    on_accent: Color32::from_rgb(255, 255, 255),
    warn: Color32::from_rgb(245, 180, 70),
    error: Color32::from_rgb(240, 100, 100),
    ok: Color32::from_rgb(100, 210, 140),
};

pub const LIGHT: Palette = Palette {
    canvas: Color32::from_rgb(226, 229, 236),
    panel: Color32::from_rgb(246, 247, 250),
    surface: Color32::from_rgb(255, 255, 255),
    surface_hover: Color32::from_rgb(234, 237, 244),
    border: Color32::from_rgb(214, 218, 228),
    text: Color32::from_rgb(28, 33, 46),
    text_weak: Color32::from_rgb(92, 101, 120),
    accent: Color32::from_rgb(72, 92, 230),
    accent_strong: Color32::from_rgb(72, 92, 230),
    on_accent: Color32::from_rgb(255, 255, 255),
    warn: Color32::from_rgb(190, 120, 0),
    error: Color32::from_rgb(200, 50, 50),
    ok: Color32::from_rgb(30, 150, 80),
};

/// Palette passend zur aktuellen Darstellung eines `Ui`.
pub fn pal(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

pub const RADIUS: u8 = 8;
pub const RADIUS_BIG: u8 = 12;

/// Name der halbfetten Schriftfamilie (Überschriften).
pub const SEMIBOLD: &str = "semibold";

/// Lädt Schriften: Segoe UI (falls vorhanden) + Phosphor-Icons + egui-Standard als Rückfall.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let win = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let load = |file: &str| std::fs::read(win.join("Fonts").join(file)).ok();
    let mut prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(b) = load("segoeui.ttf") {
        fonts.font_data.insert("segoe".into(), Arc::new(FontData::from_owned(b)));
        prop.insert(0, "segoe".into());
    }
    fonts.families.insert(FontFamily::Proportional, prop.clone());
    // Halbfett für Überschriften (Rückfall: normale Schrift)
    let mut semi = prop.clone();
    if let Some(b) = load("seguisb.ttf") {
        fonts.font_data.insert("segoe-semibold".into(), Arc::new(FontData::from_owned(b)));
        semi.insert(0, "segoe-semibold".into());
    }
    fonts.families.insert(FontFamily::Name(SEMIBOLD.into()), semi);
    if let Some(b) = load("consola.ttf") {
        fonts.font_data.insert("consolas".into(), Arc::new(FontData::from_owned(b)));
        if let Some(m) = fonts.families.get_mut(&FontFamily::Monospace) {
            m.insert(0, "consolas".into());
        }
    }
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    // Icons auch in der Halbfett-Familie
    if let Some(f) = fonts.families.get_mut(&FontFamily::Name(SEMIBOLD.into())) {
        f.insert(1.min(f.len()), "phosphor".into());
    }
    ctx.set_fonts(fonts);
}

/// Stil für beide Varianten setzen; `theme` wählt die aktive.
pub fn apply_style(ctx: &egui::Context, theme: ThemeChoice) {
    ctx.set_theme(match theme {
        ThemeChoice::Dark => egui::Theme::Dark,
        ThemeChoice::Light => egui::Theme::Light,
    });
    ctx.style_mut_of(egui::Theme::Dark, |s| style(s, &DARK, true));
    ctx.style_mut_of(egui::Theme::Light, |s| style(s, &LIGHT, false));
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

fn style(s: &mut egui::Style, p: &Palette, dark: bool) {
    use egui::FontFamily::Proportional;
    s.text_styles = [
        (TextStyle::Small, FontId::new(12.0, Proportional)),
        (TextStyle::Body, FontId::new(14.0, Proportional)),
        (TextStyle::Button, FontId::new(14.0, Proportional)),
        (TextStyle::Heading, FontId::new(18.0, FontFamily::Name(SEMIBOLD.into()))),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    let sp = &mut s.spacing;
    sp.item_spacing = Vec2::new(8.0, 7.0);
    sp.button_padding = Vec2::new(10.0, 5.0);
    sp.interact_size = Vec2::new(36.0, 28.0);
    sp.window_margin = Margin::same(16);
    sp.menu_margin = Margin::same(8);
    sp.slider_width = 170.0;
    sp.combo_width = 170.0;
    sp.icon_width = 16.0;
    sp.icon_spacing = 6.0;
    sp.tooltip_width = 320.0;
    sp.indent = 16.0;

    let v = &mut s.visuals;
    *v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = if dark { Color32::from_rgb(14, 16, 21) } else { Color32::from_rgb(238, 240, 245) };
    v.faint_bg_color = p.surface;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(RADIUS_BIG);
    v.menu_corner_radius = CornerRadius::same(RADIUS);
    v.window_shadow =
        Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(if dark { 150 } else { 50 }) };
    v.popup_shadow =
        Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if dark { 120 } else { 40 }) };
    v.selection.bg_fill = p.accent_strong.gamma_multiply(if dark { 0.55 } else { 0.25 });
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.error;
    v.slider_trailing_fill = true;
    v.indent_has_left_vline = false;
    v.override_text_color = None;

    let r = CornerRadius::same(RADIUS);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r;
    w.inactive.bg_fill = p.surface;
    w.inactive.weak_bg_fill = p.surface;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = p.surface_hover;
    w.hovered.weak_bg_fill = p.surface_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent.gamma_multiply(0.7));
    w.hovered.fg_stroke = Stroke::new(1.5, p.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = p.surface_hover;
    w.active.weak_bg_fill = p.surface_hover;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(2.0, p.text);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;
    w.open.bg_fill = p.surface_hover;
    w.open.weak_bg_fill = p.surface_hover;
    w.open.bg_stroke = Stroke::new(1.0, p.accent);
    w.open.fg_stroke = Stroke::new(1.0, p.text);
    w.open.corner_radius = r;
}

// ------------------------------------------------------------------------------------------------
// Bausteine

/// Kleiner Icon-Knopf ohne Rahmen (Werkzeugleiste). Deaktiviert, wenn `enabled == false`.
pub fn icon_button(ui: &mut Ui, glyph: &str, tooltip: &str, enabled: bool) -> Response {
    let btn = egui::Button::new(RichText::new(glyph).size(18.0))
        .frame_when_inactive(false)
        .min_size(Vec2::new(34.0, 32.0))
        .corner_radius(CornerRadius::same(RADIUS));
    let resp = ui.add_enabled(enabled, btn);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// Werkzeugknopf mit Icon und Beschriftung.
pub fn tool_button(ui: &mut Ui, glyph: &str, label: &str, tooltip: &str, selected: bool) -> Response {
    let p = pal(ui);
    let text =
        if label.is_empty() { RichText::new(glyph).size(17.0) } else { RichText::new(format!("{glyph}  {label}")) };
    let mut b = egui::Button::new(text).min_size(Vec2::new(0.0, 32.0)).corner_radius(CornerRadius::same(RADIUS));
    if selected {
        b = b.fill(p.accent_strong.gamma_multiply(0.35)).stroke(Stroke::new(1.0, p.accent));
    } else {
        b = b.frame_when_inactive(false);
    }
    ui.add(b).on_hover_text(tooltip)
}

/// Hervorgehobener Hauptknopf (Akzentfarbe).
pub fn primary_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    let p = pal(ui);
    ui.add(
        egui::Button::new(RichText::new(text.into()).color(p.on_accent).strong())
            .fill(p.accent_strong)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(0.0, 32.0))
            .corner_radius(CornerRadius::same(RADIUS)),
    )
}

/// Normaler Knopf mit Mindesthöhe.
pub fn button(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(egui::Button::new(text.into()).min_size(Vec2::new(0.0, 30.0)).corner_radius(CornerRadius::same(RADIUS)))
}

/// Abschnittsüberschrift (klein, halbfett, gedämpft) mit etwas Abstand.
pub fn section(ui: &mut Ui, title: &str) {
    let p = pal(ui);
    ui.add_space(6.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .font(FontId::new(11.5, FontFamily::Name(SEMIBOLD.into())))
            .color(p.text_weak),
    );
    ui.add_space(2.0);
}

/// Gedämpfter Hilfetext.
pub fn hint(ui: &mut Ui, text: &str) -> Response {
    let p = pal(ui);
    ui.label(RichText::new(text).size(12.5).color(p.text_weak))
}

/// Rahmen für Karten/Gruppen.
pub fn card_frame(ui: &Ui) -> egui::Frame {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(10))
}

/// Segmentierter Umschalter (wie Reiter). Gibt `true` zurück, wenn sich der Wert geändert hat.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str, &str)]) -> bool {
    segmented_ex(ui, value, options, false)
}

/// Segmentierter Umschalter; `full_width`: alle Segmente gleich breit über die verfügbare Breite.
pub fn segmented_ex<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str, &str)],
    full_width: bool,
) -> bool {
    let p = pal(ui);
    let n = options.len().max(1);
    let font = FontId::proportional(13.5);
    let pad = 3.0;
    let h = 30.0;
    let galleys: Vec<_> = options
        .iter()
        .map(|(_, l, _)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::PLACEHOLDER))
        .collect();
    let widths: Vec<f32> = if full_width {
        let w = ((ui.available_width() - 2.0 * pad) / n as f32).floor().max(30.0);
        vec![w; n]
    } else {
        galleys.iter().map(|g| (g.size().x + 22.0).max(42.0)).collect()
    };
    let total: f32 = widths.iter().sum::<f32>() + 2.0 * pad;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS), p.surface);
    painter.rect_stroke(rect, CornerRadius::same(RADIUS), Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    let mut changed = false;
    let mut x = rect.left() + pad;
    for (i, ((v, _, tip), galley)) in options.iter().zip(galleys).enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top() + pad), Vec2::new(widths[i], h - 2.0 * pad));
        x += widths[i];
        let item = ui.interact(r, resp.id.with(i), Sense::click());
        let sel = *value == *v;
        if sel {
            ui.painter().rect_filled(r, CornerRadius::same(RADIUS - 2), p.accent_strong);
        } else if item.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(RADIUS - 2), p.surface_hover);
        }
        let color = if sel {
            p.on_accent
        } else if item.hovered() {
            p.text
        } else {
            p.text.gamma_multiply(0.85)
        };
        let pos = r.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, color);
        let item = if tip.is_empty() { item } else { item.on_hover_text(*tip) };
        if item.clicked() && !sel {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// Höhe des dicken Fortschrittsbalkens (Dialoge, Aufgaben-Kasten).
pub const PROGRESS_H: f32 = 22.0;

/// Dicker Fortschrittsbalken mit Text (z. B. „Pixel 72 %“), über die verfügbare Breite.
/// `busy_unknown`: Fortschritt unbekannt (wandernder Streifen).
pub fn big_progress(ui: &mut Ui, fraction: f32, text: &str, busy_unknown: bool) -> Response {
    let w = ui.available_width().max(60.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, PROGRESS_H), Sense::hover());
    let t = ui.input(|i| i.time);
    if busy_unknown {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
    paint_progress(ui.painter(), rect, fraction, text, pal(ui), busy_unknown.then_some(t));
    resp
}

/// Zeichnet einen Fortschrittsbalken mit Text in `rect`: Spur mit Rand, gefüllter Teil in
/// Akzentfarbe, Text mittig – über der Füllung in `on_accent`, daneben in `text` (lesbar im
/// dunklen und hellen Design). `anim`: Zeit für den wandernden Streifen bei unbekanntem Fortschritt.
pub fn paint_progress(
    painter: &egui::Painter,
    rect: egui::Rect,
    fraction: f32,
    text: &str,
    p: &Palette,
    anim: Option<f64>,
) {
    let r = CornerRadius::same(((rect.height() / 2.0).min(RADIUS as f32)) as u8);
    painter.rect_filled(rect, r, p.surface);
    painter.rect_filled(rect, r, p.accent.gamma_multiply(0.16));
    let f = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    let mut done = rect;
    match anim {
        Some(t) => {
            // Streifen, der von links nach rechts wandert
            let seg = rect.width() * 0.3;
            let x = rect.left() - seg + ((t * 0.6).fract() as f32) * (rect.width() + seg);
            done = egui::Rect::from_min_max(
                egui::pos2(x.max(rect.left()), rect.top()),
                egui::pos2((x + seg).min(rect.right()), rect.bottom()),
            );
        }
        None => done.set_width((rect.width() * f).max(if f > 0.0 { rect.height() * 0.6 } else { 0.0 })),
    }
    if done.width() > 0.0 {
        painter.rect_filled(done, r, p.accent_strong);
    }
    painter.rect_stroke(rect, r, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    if text.is_empty() {
        return;
    }
    let font = FontId::new((rect.height() * 0.6).clamp(10.0, 14.0), FontFamily::Name(SEMIBOLD.into()));
    let galley = painter.layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let pos = rect.center() - galley.size() / 2.0;
    // Text zweimal, jeweils auf die Füllung bzw. die Spur beschnitten
    painter.with_clip_rect(rect.intersect(done)).galley(pos, galley.clone(), p.on_accent);
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(done.left(), rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(done.right(), rect.top()), rect.max);
    if anim.is_none() {
        painter.with_clip_rect(right).galley(pos, galley, p.text);
    } else {
        painter.with_clip_rect(left).galley(pos, galley.clone(), p.text);
        painter.with_clip_rect(right).galley(pos, galley, p.text);
    }
}

/// Unsichtbare Fläche, die nur Klicks auffängt (z. B. um Overlays zu schließen).
pub fn _catch_clicks(ui: &mut Ui, rect: egui::Rect) -> Response {
    ui.allocate_rect(rect, Sense::click())
}

/// Zahl mit Tausendertrennzeichen der Sprache: 1234567 → „1.234.567“ bzw. „1,234,567“.
pub fn thousands(n: u64) -> String {
    fz_i18n::thousands(n)
}

/// Dauer lesbar (Dezimalzeichen der Sprache): „0,8 s“, „12 s“, „3 min 5 s“.
pub fn duration_text(ms: f64) -> String {
    if !ms.is_finite() || ms < 0.0 {
        return "–".into();
    }
    if ms < 1000.0 {
        return format!("{} ms", ms.round() as u64);
    }
    let s = ms / 1000.0;
    if s < 10.0 {
        return format!("{} s", fz_i18n::dec(s, 1));
    }
    if s < 90.0 {
        return format!("{} s", s.round() as u64);
    }
    let m = (s / 60.0).floor();
    if m < 90.0 {
        return format!("{} min {} s", m as u64, (s - m * 60.0).round() as u64);
    }
    format!("{} h", fz_i18n::dec(s / 3600.0, 1))
}

/// Bytes lesbar (Dezimalzeichen der Sprache): „512 MB“, „2,1 GB“.
pub fn bytes_text(b: f64) -> String {
    if b < 1e6 {
        format!("{} KB", (b / 1e3).round() as u64)
    } else if b < 1e9 {
        format!("{} MB", (b / 1e6).round() as u64)
    } else {
        format!("{} GB", fz_i18n::dec(b / 1e9, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formats() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1.000");
        assert_eq!(thousands(1234567), "1.234.567");
        assert_eq!(duration_text(820.0), "820 ms");
        assert_eq!(duration_text(1500.0), "1,5 s");
        assert_eq!(duration_text(185_000.0), "3 min 5 s");
        assert_eq!(bytes_text(2.1e9), "2,1 GB");
    }
}

/// Kippschalter (iOS-Stil) mit Beschriftung. Gibt `true` zurück, wenn umgeschaltet wurde.
pub fn toggle_switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let p = pal(ui);
    let desired = Vec2::new(36.0, 20.0);

    ui.horizontal(|ui| {
        let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
        if resp.clicked() {
            *on = !*on;
            resp.mark_changed();
        }
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let bg = if *on { p.accent_strong } else { p.surface_hover };
        ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, if *on { p.accent_strong } else { p.border }),
            egui::StrokeKind::Inside,
        );
        let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), 7.0, Color32::WHITE);
        let l = ui.add(egui::Label::new(label).sense(Sense::click()));
        if l.clicked() {
            *on = !*on;
            resp.mark_changed();
        }
        resp | l
    })
    .inner
}

/// Zeichnet eine Textur mit abgerundeten Ecken.
pub fn paint_texture_rounded(painter: &egui::Painter, rect: egui::Rect, tex: egui::TextureId, radius: u8) {
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter
        .add(egui::epaint::RectShape::filled(rect, CornerRadius::same(radius), Color32::WHITE).with_texture(tex, uv));
}

/// Platzhalter (wird gerade berechnet): dezenter, pulsierender Hintergrund.
pub fn paint_placeholder(ui: &Ui, rect: egui::Rect, radius: u8) {
    let p = pal(ui);
    let t = ui.input(|i| i.time) as f32;
    let a = 0.5 + 0.5 * (t * 3.0).sin();
    let c = p.surface.lerp_to_gamma(p.surface_hover, a);
    ui.painter().rect_filled(rect, CornerRadius::same(radius), c);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
}

/// Hochgestellte Ziffern: 154 → „¹⁵⁴“.
pub fn superscript(n: i64) -> String {
    const D: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut s = String::new();
    if n < 0 {
        s.push('⁻');
    }
    for ch in n.unsigned_abs().to_string().chars() {
        s.push(D[ch.to_digit(10).unwrap_or(0) as usize]);
    }
    s
}

/// Komplexe Zahl kurz in der Schreibweise der Sprache: „−0,8 + 0,156i“ bzw. „−0.8 + 0.156i“.
pub fn complex_text(c: (f64, f64)) -> String {
    let num = |v: f64| {
        let s = format!("{v:.6}");
        let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        let s = if s == "-0" { "0".to_string() } else { s };
        fz_i18n::localize_decimal(&s).replace('-', "−")
    };
    let (sign, im) = if c.1 < 0.0 { ("−", -c.1) } else { ("+", c.1) };
    format!("{} {sign} {}i", num(c.0), num(im))
}

/// Zoom lesbar in der Schreibweise der Sprache: „0,0039“, „1,00“, „384“, „12.345“, „3,20 · 10¹⁵⁴“
/// (Englisch: „0.0039“, „1.00“, „384“, „12,345“, „3.20 × 10¹⁵⁴“).
pub fn zoom_label(zoom_log10: f64) -> String {
    if !zoom_log10.is_finite() {
        return "–".into();
    }
    let de = |s: String| fz_i18n::localize_decimal(&s);
    if zoom_log10 < 0.0 {
        let z = 10f64.powf(zoom_log10);
        let digits = (1.0 - zoom_log10.floor()).clamp(2.0, 8.0) as usize;
        return de(format!("{z:.digits$}"));
    }
    if zoom_log10 < 2.0 {
        return de(format!("{:.2}", 10f64.powf(zoom_log10)));
    }
    if zoom_log10 < 6.0 {
        return thousands(10f64.powf(zoom_log10).round() as u64);
    }
    let e = zoom_log10.floor();
    let mut m = 10f64.powf(zoom_log10 - e);
    let mut e = e as i64;
    if (m * 100.0).round() >= 1000.0 {
        m /= 10.0;
        e += 1;
    }
    format!("{} {} 10{}", de(format!("{m:.2}")), fz_i18n::times_sign(), superscript(e))
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    #[test]
    fn zoom_labels() {
        assert_eq!(zoom_label(0.0), "1,00");
        assert_eq!(zoom_label(2f64.log10() * -8.0), "0,0039");
        assert_eq!(zoom_label(384f64.log10()), "384");
        assert_eq!(zoom_label(12345f64.log10()), "12.345");
        assert_eq!(zoom_label(154.0 + 3.2f64.log10()), "3,20 · 10¹⁵⁴");
        assert_eq!(zoom_label(9.99999), "1,00 · 10¹⁰");
        assert_eq!(superscript(-12), "⁻¹²");
        assert_eq!(zoom_label(f64::NAN), "–");
        assert_eq!(complex_text((-0.8, 0.156)), "−0,8 + 0,156i");
        assert_eq!(complex_text((0.285, -0.013)), "0,285 − 0,013i");
        assert_eq!(complex_text((-0.75, 0.0)), "−0,75 + 0i");
    }

    #[test]
    fn zoom_labels_english() {
        fz_i18n::with_lang(fz_i18n::Lang::En, || {
            assert_eq!(zoom_label(0.0), "1.00");
            assert_eq!(zoom_label(12345f64.log10()), "12,345");
            assert_eq!(zoom_label(154.0 + 3.2f64.log10()), "3.20 × 10¹⁵⁴");
            assert_eq!(complex_text((-0.8, 0.156)), "−0.8 + 0.156i");
            assert_eq!(duration_text(1500.0), "1.5 s");
            assert_eq!(bytes_text(2.1e9), "2.1 GB");
        });
    }
}
