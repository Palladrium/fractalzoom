//! Unaufdringliche Meldungen oben rechts über dem Bild („Toasts“).

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CornerRadius, RichText, Stroke};

use crate::theme::{self, icon};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Info,
    Success,
    Warning,
    Error,
}

struct Toast {
    kind: Kind,
    text: String,
    /// Kennung für Meldungen, die zu einem Zustand gehören (z. B. der Ring um c) und mit ihm
    /// verschwinden sollen ([`Toasts::dismiss`]).
    tag: Option<&'static str>,
    created: Instant,
    ttl: Duration,
}

/// Höchstens so viele Meldungen gleichzeitig (V2-QA Q19: vorher stapelten sich bis zu fünf).
const MAX_TOASTS: usize = 3;

#[derive(Default)]
pub struct Toasts {
    list: Vec<Toast>,
}

impl Toasts {
    pub fn push(&mut self, kind: Kind, text: impl Into<String>) {
        self.push_inner(kind, None, text.into());
    }

    /// Meldung mit Kennung: ersetzt eine ältere Meldung mit derselben Kennung.
    pub fn push_tagged(&mut self, kind: Kind, tag: &'static str, text: impl Into<String>) {
        self.dismiss(tag);
        self.push_inner(kind, Some(tag), text.into());
    }

    /// Entfernt alle Meldungen mit dieser Kennung (der Zustand, zu dem sie gehören, ist vorbei).
    pub fn dismiss(&mut self, tag: &'static str) {
        self.list.retain(|t| t.tag != Some(tag));
    }

    fn push_inner(&mut self, kind: Kind, tag: Option<&'static str>, text: String) {
        // gleiche Meldung nicht stapeln
        if let Some(t) = self.list.iter_mut().find(|t| t.text == text) {
            t.created = Instant::now();
            return;
        }
        let ttl = match kind {
            Kind::Error => Duration::from_secs(8),
            Kind::Warning => Duration::from_secs(6),
            _ => Duration::from_millis(3500),
        };
        self.list.push(Toast { kind, text, tag, created: Instant::now(), ttl });
        while self.list.len() > MAX_TOASTS {
            // die älteste Meldung weicht (nie die neue), Fehler und Warnungen zuletzt
            let older = &self.list[..self.list.len() - 1];
            let i = older.iter().position(|t| matches!(t.kind, Kind::Info | Kind::Success)).unwrap_or(0);
            self.list.remove(i);
        }
    }

    #[cfg(test)]
    fn texts(&self) -> Vec<&str> {
        self.list.iter().map(|t| t.text.as_str()).collect()
    }
    pub fn info(&mut self, t: impl Into<String>) {
        self.push(Kind::Info, t)
    }
    pub fn success(&mut self, t: impl Into<String>) {
        self.push(Kind::Success, t)
    }
    pub fn warn(&mut self, t: impl Into<String>) {
        self.push(Kind::Warning, t)
    }
    pub fn error(&mut self, t: impl Into<String>) {
        self.push(Kind::Error, t)
    }

    /// Zeichnet die Meldungen in die rechte obere Ecke von `area` (neueste unten).
    pub fn show(&mut self, ctx: &egui::Context, area: egui::Rect) {
        let now = Instant::now();
        self.list.retain(|t| now.duration_since(t.created) < t.ttl);
        if self.list.is_empty() {
            return;
        }
        let dark = ctx.global_style().visuals.dark_mode;
        let p = if dark { &theme::DARK } else { &theme::LIGHT };
        let mut y = area.top() + 14.0;
        let mut remove = None;
        for (i, t) in self.list.iter().enumerate() {
            let age = now.duration_since(t.created).as_secs_f32();
            let left = t.ttl.as_secs_f32() - age;
            let alpha = (left / 0.4).clamp(0.0, 1.0) * (age / 0.15).clamp(0.0, 1.0);
            let (glyph, col) = match t.kind {
                Kind::Info => (icon::INFO, p.accent),
                Kind::Success => (icon::CHECK_CIRCLE, p.ok),
                Kind::Warning => (icon::WARNING, p.warn),
                Kind::Error => (icon::WARNING_OCTAGON, p.error),
            };
            let id = egui::Id::unique("toast").with(i).with(&t.text);
            let resp = egui::Area::new(id)
                .order(egui::Order::Foreground)
                .pivot(Align2::RIGHT_TOP)
                .fixed_pos(egui::pos2(area.right() - 14.0, y))
                .interactable(true)
                .show(ctx, |ui| {
                    ui.set_opacity(alpha);
                    egui::Frame::new()
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0, col.gamma_multiply(0.6)))
                        .corner_radius(CornerRadius::same(theme::RADIUS))
                        .inner_margin(egui::Margin::symmetric(12, 9))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 14,
                            spread: 0,
                            color: Color32::from_black_alpha(90),
                        })
                        .show(ui, |ui| {
                            ui.set_max_width(380.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(glyph).color(col).size(17.0));
                                ui.add(egui::Label::new(RichText::new(&t.text).color(p.text)).wrap());
                            });
                        });
                });
            if resp.response.clicked() {
                remove = Some(i);
            }
            y += resp.response.rect.height() + 8.0;
        }
        if let Some(i) = remove {
            self.list.remove(i);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tagged_toast_is_replaced_and_dismissed() {
        let mut t = Toasts::default();
        t.push_tagged(Kind::Info, "ring", "Ring a");
        t.push_tagged(Kind::Info, "ring", "Ring b");
        assert_eq!(t.texts(), ["Ring b"]);
        t.info("andere Meldung");
        t.dismiss("ring");
        assert_eq!(t.texts(), ["andere Meldung"]);
    }

    #[test]
    fn at_most_three_toasts_and_errors_stay_longest() {
        let mut t = Toasts::default();
        t.error("Fehler");
        for i in 0..5 {
            t.info(format!("Info {i}"));
        }
        assert_eq!(t.texts(), ["Fehler", "Info 3", "Info 4"]);
        t.info("Info 4"); // gleiche Meldung: nicht gestapelt
        assert_eq!(t.texts().len(), 3);
    }
}
