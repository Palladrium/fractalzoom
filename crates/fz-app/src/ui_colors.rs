//! Reiter „Farben“ der Seitenleiste (Färbung V2, `docs/entwurf/faerbung-v2.md` §9).
//!
//! Oben stehen die einfachen Einstellungen: Stil, Farbverlauf, Vorlagen, Verteilung. Darunter
//! folgen einklappbare Gruppen für Fortgeschrittene: Bänder und Sprünge, Iterationsregeln, Relief
//! und Glanz, Leuchtfäden, Kanten und Innenfarbe, Bild, Qualität.
//!
//! Jeder Regler zeigt seinen Wert als Zahlenfeld (anklicken und eintippen). Ein Rechtsklick auf
//! den Regler setzt den Standardwert. Alle Änderungen wirken sofort, ohne Neuberechnung.

use std::ops::RangeInclusive;

use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Sense, Stroke, Ui, Vec2};
use fz_color::{ColorStop, Coloring, IterRule, MAX_RULES, MAX_STEPS, Post, RuleKind, Transfer, presets};
use fz_core::FormulaKind;
use fz_core::types::flags;
use fz_i18n::{n_, tr, trc, trf};

use crate::app::{App, CanvasMode, IterTarget};
use crate::theme::{self, icon};

/// Darstellung eines Reglerwerts.
#[derive(Clone, Copy)]
enum Unit {
    /// Zahl mit Nachkommastellen und Einheit, wahlweise logarithmischer Regler.
    Num { decimals: usize, suffix: &'static str, log: bool },
    /// Gespeichert als 0..1 (oder mehr), angezeigt in Prozent.
    Pct { decimals: usize, log: bool },
}

const fn num(decimals: usize, suffix: &'static str) -> Unit {
    Unit::Num { decimals, suffix, log: false }
}

const fn num_log(decimals: usize, suffix: &'static str) -> Unit {
    Unit::Num { decimals, suffix, log: true }
}

const PCT: Unit = Unit::Pct { decimals: 0, log: false };

/// Name eines von Hand geänderten Verlaufs (gespeichert deutsch, angezeigt mit `tr`).
const CUSTOM_GRADIENT: &str = n_("Eigener Verlauf");

/// Zahl mit dem Dezimalzeichen der Sprache.
fn de_num(x: f64, decimals: usize) -> String {
    fz_i18n::dec(x, decimals)
}

fn unit_text(v: f32, unit: Unit) -> String {
    match unit {
        Unit::Num { decimals, suffix, .. } => format!("{}{suffix}", de_num(v as f64, decimals)),
        Unit::Pct { decimals, .. } => format!("{} %", de_num(v as f64 * 100.0, decimals)),
    }
}

/// Zahl im Zahlenfeld (Regler, Ziehfeld) wie bei egui, aber mit dem Dezimalzeichen der Sprache.
fn field_text(v: f64, decimals: RangeInclusive<usize>) -> String {
    fz_i18n::localize_decimal(&egui::emath::format_with_decimals_in_range(v, decimals))
}

/// Eingabe im Zahlenfeld: Komma oder Punkt als Dezimalzeichen (beide da: das letzte ist es, das
/// andere trennt Tausender), Leerzeichen und „−“ erlaubt.
fn field_parse(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '−' { '-' } else { c }).collect();
    let t = match (t.rfind(','), t.rfind('.')) {
        (Some(comma), Some(dot)) if comma > dot => t.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => t.replace(',', ""),
        _ => t.replace(',', "."),
    };
    t.parse().ok()
}

/// Ziehfeld mit Zahlen in der Schreibweise der Sprache.
fn drag_value<N: egui::emath::Numeric>(v: &mut N) -> egui::DragValue<'_> {
    egui::DragValue::new(v).custom_formatter(field_text).custom_parser(field_parse)
}

/// Regler mit Zahlenfeld. Rechtsklick setzt `default`. Rückgabe: geändert.
fn slider(ui: &mut Ui, v: &mut f32, range: RangeInclusive<f32>, default: f32, unit: Unit) -> bool {
    let (scale, decimals, suffix, log) = match unit {
        Unit::Num { decimals, suffix, log } => (1.0, decimals, suffix, log),
        Unit::Pct { decimals, log } => (100.0, decimals, " %", log),
    };
    let mut x = *v * scale;
    let r = ui.add(
        egui::Slider::new(&mut x, (*range.start() * scale)..=(*range.end() * scale))
            .logarithmic(log)
            .max_decimals(decimals)
            .suffix(suffix)
            .custom_formatter(field_text)
            .custom_parser(field_parse)
            .clamping(egui::SliderClamping::Always),
    );
    if r.secondary_clicked() {
        *v = default;
        return true;
    }
    if r.changed() {
        *v = x / scale;
        return true;
    }
    false
}

/// Zeile im Raster: Beschriftung mit Erklärung, Regler mit Zahlenfeld.
fn row(ui: &mut Ui, label: &str, tip: &str, v: &mut f32, range: RangeInclusive<f32>, default: f32, unit: Unit) -> bool {
    ui.label(label).on_hover_text(format!(
        "{tip}\n\n{}",
        trf!("Rechtsklick auf den Regler: Standardwert ({}).", unit_text(default, unit))
    ));
    let c = slider(ui, v, range, default, unit);
    ui.end_row();
    c
}

/// Feld für Iterationszahlen (großer Bereich, Kommazahlen erlaubt).
fn iter_field(ui: &mut Ui, v: &mut f64, range: RangeInclusive<f64>, tip: &str) -> bool {
    let speed = (v.abs() * 0.002).max(0.05);
    ui.add(drag_value(v).range(range).speed(speed).max_decimals(3)).on_hover_text(tip).changed()
}

/// Glatte Iterationszahl lesbar: „12.345,67“ (Englisch „12,345.67“).
pub fn iter_text(nu: f64) -> String {
    let whole = nu.floor().max(0.0);
    let frac = ((nu - whole) * 100.0).round() as u64;
    let (whole, frac) = if frac >= 100 { (whole + 1.0, 0) } else { (whole, frac) };
    format!("{}{}{frac:02}", theme::thousands(whole as u64), fz_i18n::decimal_sep())
}

/// Merkzettel für „alle Gruppen öffnen/schließen“ (egui-Speicher, ein Frame).
fn force_id() -> egui::Id {
    egui::Id::unique("farben-gruppen-alle")
}

/// Einklappbare Gruppe; `status` erscheint hinter dem Titel (z. B. „an“).
fn group(ui: &mut Ui, id: &str, glyph: &str, title: &str, status: Option<String>, add: impl FnOnce(&mut Ui)) {
    let p = theme::pal(ui);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.append(&format!("{glyph}  {title}"), 0.0, egui::TextFormat::simple(font.clone(), p.text));
    if let Some(s) = status {
        job.append(&format!("  ·  {s}"), 0.0, egui::TextFormat::simple(font, p.accent));
    }
    // „Alle öffnen/schließen“ (Knopf oder Skript) gilt für einen Frame
    let force = ui.data(|d| d.get_temp::<Option<bool>>(force_id())).flatten();
    egui::CollapsingHeader::new(job).id_salt(id).default_open(false).open(force).show(ui, |ui| {
        ui.add_space(2.0);
        add(ui);
        ui.add_space(4.0);
    });
}

fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    // gleich breite Beschriftungsspalte in allen Gruppen, damit die Regler untereinander stehen
    egui::Grid::new(id).num_columns(2).spacing([10.0, 8.0]).min_col_width(112.0).show(ui, add);
}

/// Änderung an der Liste der Iterationsregeln (nach dem Zeichnen ausgeführt).
enum RuleOp {
    Up(usize),
    Down(usize),
    Delete(usize),
}

impl App {
    pub(crate) fn tab_colors(&mut self, ui: &mut Ui) {
        let mut c = self.coloring.clone();
        // Regler so breit, dass Beschriftung und Zahlenfeld daneben passen
        ui.spacing_mut().slider_width = (ui.available_width() - 240.0).clamp(70.0, 240.0);

        self.colors_style(ui, &mut c);
        self.colors_gradient(ui, &mut c);
        self.colors_presets(ui, &mut c);
        self.colors_distribution(ui, &mut c);

        theme::section(ui, tr("Effekte und Feinheiten"));
        let mut force = self.color_groups_force.take();
        ui.horizontal(|ui| {
            if ui
                .small_button(format!("{} {}", icon::CARET_DOWN, tr("alle öffnen")))
                .on_hover_text(tr("Alle Gruppen aufklappen"))
                .clicked()
            {
                force = Some(true);
            }
            if ui
                .small_button(format!("{} {}", icon::CARET_UP, tr("alle schließen")))
                .on_hover_text(tr("Alle Gruppen zuklappen"))
                .clicked()
            {
                force = Some(false);
            }
        });
        ui.data_mut(|d| d.insert_temp(force_id(), force));
        self.colors_bands(ui, &mut c);
        self.colors_rules(ui, &mut c);
        colors_relief(ui, &mut c);
        colors_glow(ui, &mut c);
        colors_stripe(ui, &mut c);
        self.colors_edges(ui, &mut c);
        colors_post(ui, &mut c);
        colors_quality(ui, &mut c);

        ui.add_space(8.0);
        if theme::button(ui, format!("{}  {}", icon::ARROW_COUNTER_CLOCKWISE, tr("Farben zurücksetzen")))
            .on_hover_text(tr("Alle Farbeinstellungen auf den Anfangszustand"))
            .clicked()
        {
            c = crate::app::app_default_coloring();
            self.grad_edit.selected = None;
        }
        if c != self.coloring {
            crate::settings::sanitize_coloring(&mut c);
            self.coloring = c;
            self.coloring_changed();
        }
    }

    /// Stil: fertige Färbungen aus `presets::looks()`.
    fn colors_style(&mut self, ui: &mut Ui, c: &mut Coloring) {
        theme::section(ui, tr("Stil"));
        let looks = presets::looks();
        let current = looks.iter().find(|l| l.coloring == *c).map_or(tr("Eigene Einstellungen"), |l| tr(l.name));
        egui::ComboBox::from_id_salt("farb-stil").selected_text(current).width(ui.available_width() - 4.0).show_ui(
            ui,
            |ui| {
                for l in &looks {
                    if ui.selectable_label(l.coloring == *c, tr(l.name)).on_hover_text(tr(l.description)).clicked() {
                        *c = l.coloring.clone();
                        self.grad_edit.selected = None;
                    }
                }
            },
        )
        .response
        .on_hover_text(tr(
            "Fertige Färbungen mit Relief, Glanz, Leuchten oder Bändern. Danach ist alles einzeln einstellbar.",
        ));
    }

    fn colors_gradient(&mut self, ui: &mut Ui, c: &mut Coloring) {
        theme::section(ui, tr("Farbverlauf"));
        if crate::gradient_edit::gradient_editor(ui, &mut c.gradient, &mut self.grad_edit) {
            c.gradient.name = CUSTOM_GRADIENT.into();
        }
        // ausgewählter Punkt
        if let Some(i) = self.grad_edit.selected
            && i < c.gradient.stops.len()
        {
            theme::card_frame(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(trf!("Farbpunkt {}", i + 1));
                    let mut col = c.gradient.stops[i].color;
                    if egui::color_picker::color_edit_button_srgb(ui, &mut col).changed() {
                        c.gradient.stops[i].color = col;
                        c.gradient.name = CUSTOM_GRADIENT.into();
                    }
                    let mut pos = c.gradient.stops[i].pos;
                    if ui
                        .add(
                            drag_value(&mut pos).range(0.0..=0.9999).speed(0.002).max_decimals(4).prefix(tr("Position ")),
                        )
                        .on_hover_text(tr("Lage im Verlauf (0 bis 1); auch eintippen"))
                        .changed()
                    {
                        c.gradient.stops[i].pos = pos;
                        c.gradient.name = CUSTOM_GRADIENT.into();
                    }
                    if ui
                        .add(egui::Button::new(format!("{} {}", icon::LIGHTNING, tr("Sprung"))).frame_when_inactive(false))
                        .on_hover_text(tr(
                            "Sprung hier: fügt an derselben Stelle einen zweiten Farbpunkt ein. Die Farbe wechselt dann \
                             hart statt weich (danach die Farbe des neuen Punkts wählen).",
                        ))
                        .clicked()
                    {
                        let pos = c.gradient.stops[i].pos;
                        // Farbe des nächsten Punkts (zyklisch): harter Wechsel zu ihr
                        let sorted = c.gradient.normalized_stops();
                        let next = sorted
                            .iter()
                            .find(|s| s.pos > pos + 1e-6)
                            .or(sorted.first())
                            .map(|s| s.color)
                            .unwrap_or([255, 255, 255]);
                        c.gradient.stops.push(ColorStop { pos, color: next });
                        c.gradient.name = CUSTOM_GRADIENT.into();
                        self.grad_edit.selected = Some(c.gradient.stops.len() - 1);
                    }
                    let can_delete = c.gradient.stops.len() > 2;
                    if ui
                        .add_enabled(can_delete, egui::Button::new(icon::TRASH).frame_when_inactive(false))
                        .on_hover_text(tr("Farbpunkt löschen (Entf)"))
                        .clicked()
                    {
                        c.gradient.stops.remove(i);
                        self.grad_edit.selected = None;
                    }
                });
            });
        } else {
            theme::hint(ui, tr("Klicke in den Verlauf für einen neuen Farbpunkt, ziehe Punkte zum Verschieben."));
        }
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, format!("{}  {}", icon::SHUFFLE, tr("Zufall")))
                .on_hover_text(tr("Neuer zufälliger, harmonischer Verlauf (R)"))
                .clicked()
            {
                let seed = self.frame_no.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ self.started.elapsed().as_nanos() as u64;
                c.gradient = presets::random(seed);
            }
            if theme::button(ui, format!("{}  {}", icon::ARROWS_LEFT_RIGHT, tr("Umkehren")))
                .on_hover_text(tr("Reihenfolge der Farben umdrehen"))
                .clicked()
            {
                crate::gradient_edit::reverse(&mut c.gradient);
            }
            if theme::button(ui, format!("{}  {}", icon::DOTS_THREE, tr("Gleichmäßig")))
                .on_hover_text(tr("Farbpunkte in gleichen Abständen verteilen"))
                .clicked()
            {
                crate::gradient_edit::distribute_evenly(&mut c.gradient);
            }
        });
    }

    fn colors_presets(&mut self, ui: &mut Ui, c: &mut Coloring) {
        let p = theme::pal(ui);
        theme::section(ui, tr("Vorlagen"));
        let mut list = presets::all();
        list.extend(presets::v2_gradients());
        let width = ui.available_width();
        let cols = 3;
        let gap = 8.0;
        let w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for chunk in list.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for g in chunk {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
                    let bar = Rect::from_min_size(rect.min, Vec2::new(w, 18.0));
                    let tex = self.gradient_texture_cached(ui.ctx(), &format!("vorlage-{}", g.name), g);
                    theme::paint_texture_rounded(ui.painter(), bar, tex, 5);
                    let sel = c.gradient.name == g.name;
                    let stroke = if sel {
                        Stroke::new(2.0, p.accent)
                    } else if resp.hovered() {
                        Stroke::new(1.0, p.text_weak)
                    } else {
                        Stroke::new(1.0, p.border)
                    };
                    ui.painter().rect_stroke(bar, CornerRadius::same(5), stroke, egui::StrokeKind::Outside);
                    ui.painter().text(
                        egui::pos2(rect.left() + 2.0, bar.bottom() + 3.0),
                        egui::Align2::LEFT_TOP,
                        tr(&g.name),
                        egui::FontId::proportional(12.5),
                        if sel { p.text } else { p.text_weak },
                    );
                    if resp.clicked() {
                        c.gradient = g.clone();
                        self.grad_edit.selected = None;
                    }
                    resp.on_hover_text(trf!("Vorlage „{}“ übernehmen", tr(&g.name)));
                }
            });
        }
    }

    fn colors_distribution(&mut self, ui: &mut Ui, c: &mut Coloring) {
        theme::section(ui, tr("Verteilung"));
        let exact = c.cycle.enabled;
        grid(ui, "farben-verteilung", |ui| {
            ui.add_enabled(!exact, egui::Label::new(tr("Art")))
                .on_hover_text(tr("Wie die Rechenschritte auf den Verlauf abgebildet werden."));
            ui.add_enabled_ui(!exact, |ui| {
                egui::ComboBox::from_id_salt("transfer").selected_text(transfer_name(c.transfer)).width(180.0).show_ui(
                    ui,
                    |ui| {
                        for t in Transfer::ALL {
                            ui.selectable_value(&mut c.transfer, t, transfer_name(t)).on_hover_text(transfer_tip(t));
                        }
                    },
                );
            });
            ui.end_row();
            ui.add_enabled(!exact, egui::Label::new(tr("Farbdichte"))).on_hover_text(tr(
                "Wie oft der Verlauf durchlaufen wird. Mehr = mehr Farbringe.\n\nRechtsklick auf den Regler: Standardwert (1).",
            ));
            ui.add_enabled_ui(!exact, |ui| slider(ui, &mut c.density, 0.05..=50.0, 1.0, num_log(2, "")));
            ui.end_row();
            row(
                ui,
                tr("Verschiebung"),
                tr("Verschiebt die Farben entlang des Verlaufs."),
                &mut c.offset,
                0.0..=1.0,
                0.0,
                num(3, ""),
            );
            ui.label(tr("Animation")).on_hover_text(tr("Die Farben wandern langsam durch den Verlauf."));
            let mut on = self.color_cycle;
            if theme::toggle_switch(ui, &mut on, tr("Farben laufen lassen")).changed() {
                self.color_cycle = on;
            }
            ui.end_row();
            if self.color_cycle {
                row(
                    ui,
                    tr("Tempo"),
                    tr("Wie schnell die Farben wandern."),
                    &mut self.settings.color_cycle_speed,
                    0.005..=0.5,
                    0.05,
                    num_log(3, ""),
                );
            }
        });
        ui.add_space(4.0);
        theme::toggle_switch(ui, &mut c.cycle.enabled, tr("Exakt nach Iterationen")).on_hover_text(tr(
            "Statt „Art“ und „Farbdichte“: Du legst genau fest, wie viele Iterationen ein Farbdurchlauf dauert. \
             Gleiche Iteration = gleiche Farbe, in jeder Tiefe.",
        ));
        if c.cycle.enabled {
            grid(ui, "farben-exakt", |ui| {
                ui.label(tr("Iterationen je Durchlauf"))
                    .on_hover_text(tr("So viele Iterationen dauert ein ganzer Durchlauf des Farbverlaufs (z. B. 64)."));
                iter_field(ui, &mut c.cycle.period, 0.05..=1e9, tr("Zahl eintippen oder ziehen; Kommazahlen erlaubt"));
                ui.end_row();
                ui.label(tr("Start-Iteration"))
                    .on_hover_text(tr("Bei dieser Iteration beginnt der Verlauf (Farbe ganz links)."));
                ui.horizontal(|ui| {
                    iter_field(ui, &mut c.cycle.start, -1e9..=4e9, tr("Zahl eintippen oder ziehen"));
                    self.pick_button(ui, IterTarget::CycleStart);
                });
                ui.end_row();
            });
        }
    }

    /// Knopf „Iteration aus dem Bild übernehmen“: Der nächste Klick ins Bild setzt das Feld.
    fn pick_button(&mut self, ui: &mut Ui, target: IterTarget) {
        let active = self.canvas.mode == CanvasMode::PickIteration(target);
        if ui
            .add(egui::Button::new(icon::EYEDROPPER).selected(active).frame_when_inactive(false))
            .on_hover_text(tr("Iteration aus dem Bild übernehmen: danach ins Bild klicken (Esc bricht ab)"))
            .clicked()
        {
            if active {
                self.canvas.mode = CanvasMode::Normal;
            } else {
                self.canvas.mode = CanvasMode::PickIteration(target);
                self.toasts
                    .info(tr("Klicke jetzt ins Bild: Die Iteration an dieser Stelle wird übernommen (Esc bricht ab)."));
            }
        }
    }

    /// Klick ins Bild im Modus „Iteration übernehmen“ (Aufruf aus der Bildfläche).
    pub(crate) fn apply_picked_iteration(&mut self, target: IterTarget, px: f64, py: f64) {
        let raw = self.engine().pick(px.max(0.0) as u32, py.max(0.0) as u32);
        let Some(raw) = raw.filter(|r| {
            r.flags & (flags::ESCAPED | flags::CONVERGED) != 0
                && r.flags & (flags::INTERIOR | flags::PENDING | flags::LYAPUNOV) == 0
        }) else {
            self.toasts.info(tr("Dort gibt es keine Iterationszahl (Innenpunkt oder noch nicht berechnet)."));
            return;
        };
        let nu = ((raw.n as f64 + raw.frac as f64) * 100.0).round() / 100.0;
        let mut c = self.coloring.clone();
        match target {
            IterTarget::CycleStart => c.cycle.start = nu,
            IterTarget::RuleFrom(i) => {
                if let Some(r) = c.rules.get_mut(i) {
                    r.from = nu;
                }
            }
            IterTarget::RuleTo(i) => {
                if let Some(r) = c.rules.get_mut(i) {
                    r.to = nu;
                }
            }
        }
        crate::settings::sanitize_coloring(&mut c);
        self.set_coloring(c);
        self.toasts.info(trf!("Iteration {} übernommen.", iter_text(nu)));
    }

    fn colors_bands(&mut self, ui: &mut Ui, c: &mut Coloring) {
        let b = &c.bands;
        let on = b.hardness > 0.0 || b.steps > 0 || b.lines > 0.0;
        let p = theme::pal(ui);
        let mut bands = c.bands.clone();
        let gradient = c.gradient.clone();
        let mut preview: Option<egui::TextureId> = None;
        let need = self.bands_preview.as_ref().is_none_or(|(g, bb, _)| *g != gradient || *bb != bands);
        if need {
            let tmp = Coloring { gradient: gradient.clone(), bands: bands.clone(), ..Coloring::default() };
            let tex = crate::gradient_edit::lut_texture(ui.ctx(), "baender-vorschau", &tmp.lut());
            self.bands_preview = Some((gradient, bands.clone(), tex));
        }
        if let Some((_, _, t)) = &self.bands_preview {
            preview = Some(t.id());
        }
        group(ui, "g-baender", icon::STACK, tr("Bänder und Sprünge"), on.then(|| tr("an").to_string()), |ui| {
            if let Some(tex) = preview {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
                theme::paint_texture_rounded(ui.painter(), rect, tex, 4);
                ui.painter().rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
                ui.add_space(4.0);
            }
            grid(ui, "farben-baender", |ui| {
                row(
                    ui,
                    tr("Kantenhärte"),
                    tr("0 % = weiche Übergänge zwischen den Farbpunkten, 100 % = harte Wechsel (jede Farbe ein Band)."),
                    &mut bands.hardness,
                    0.0..=1.0,
                    0.0,
                    PCT,
                );
                ui.label(tr("Stufen")).on_hover_text(tr(
                    "Zerlegt den Verlauf in so viele einfarbige Bänder je Durchlauf (0 = aus). Mit „Logarithmisch“ \
                     entstehen gestufte Ringe.\n\nRechtsklick auf den Regler: Standardwert (0).",
                ));
                let r = ui.add(egui::Slider::new(&mut bands.steps, 0..=MAX_STEPS).clamping(egui::SliderClamping::Always));
                if r.secondary_clicked() {
                    bands.steps = 0;
                }
                ui.end_row();
                row(
                    ui,
                    tr("Trennlinien"),
                    tr("Dunkle Linien zwischen den Stufen (ohne Stufen: an den Farbpunkten). 0 % = aus, 100 % = schwarz."),
                    &mut bands.lines,
                    0.0..=1.0,
                    0.0,
                    PCT,
                );
                row(
                    ui,
                    tr("Linienbreite"),
                    tr("Breite der Trennlinien als Anteil eines Farbdurchlaufs."),
                    &mut bands.line_width,
                    0.0005..=0.5,
                    0.01,
                    Unit::Pct { decimals: 2, log: true },
                );
            });
            theme::hint(ui, tr("Sprung an einer Stelle: Farbpunkt im Verlauf anklicken, dann „Sprung“."));
        });
        c.bands = bands;
    }

    fn colors_rules(&mut self, ui: &mut Ui, c: &mut Coloring) {
        let active = c.rules.iter().filter(|r| r.enabled).count();
        let status = (!c.rules.is_empty()).then(|| trf!("{} aktiv", active));
        let mut op: Option<RuleOp> = None;
        let mut pick: Option<IterTarget> = None;
        let n = c.rules.len();
        let p = theme::pal(ui);
        let mode = self.canvas.mode;
        group(ui, "g-regeln", icon::LIST_NUMBERS, tr("Iterationsregeln"), status, |ui| {
            theme::hint(
                ui,
                tr("Bestimmte Iterationen bekommen eine feste Farbe, z. B. schwarz. Die Iteration unter der Maus steht \
                    unten in der Statuszeile; mit der Pipette übernimmst du sie per Klick ins Bild."),
            );
            for (i, r) in c.rules.iter_mut().enumerate() {
                ui.add_space(4.0);
                theme::card_frame(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // Kopfzeile: an/aus, Nummer, Reihenfolge, löschen
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut r.enabled, RichText::new(trf!("Regel {}", i + 1)).strong())
                            .on_hover_text(tr("Regel an/aus"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(icon::X).frame_when_inactive(false))
                                .on_hover_text(tr("Regel löschen"))
                                .clicked()
                            {
                                op = Some(RuleOp::Delete(i));
                            }
                            if ui
                                .add_enabled(i + 1 < n, egui::Button::new(icon::ARROW_DOWN).frame_when_inactive(false))
                                .on_hover_text(tr("Nach unten (wirkt später, liegt also obenauf)"))
                                .clicked()
                            {
                                op = Some(RuleOp::Down(i));
                            }
                            if ui
                                .add_enabled(i > 0, egui::Button::new(icon::ARROW_UP).frame_when_inactive(false))
                                .on_hover_text(tr("Nach oben (wirkt früher; spätere Regeln liegen obenauf)"))
                                .clicked()
                            {
                                op = Some(RuleOp::Up(i));
                            }
                        });
                    });
                    let pick_btn = |ui: &mut Ui, t: IterTarget, pick: &mut Option<IterTarget>| {
                        if ui
                            .add(egui::Button::new(icon::EYEDROPPER).selected(mode == CanvasMode::PickIteration(t)).frame_when_inactive(false))
                            .on_hover_text(tr("Iteration aus dem Bild übernehmen: danach ins Bild klicken (Esc bricht ab)"))
                            .clicked()
                        {
                            *pick = Some(t);
                        }
                    };
                    egui::Grid::new(("regel", i)).num_columns(2).spacing([8.0, 6.0]).min_col_width(86.0).show(ui, |ui| {
                        ui.label(tr("Art"));
                        egui::ComboBox::from_id_salt(("regel-art", i))
                            .selected_text(tr(r.kind.name_de()))
                            .width((ui.available_width() - 4.0).max(120.0))
                            .show_ui(ui, |ui| {
                                for k in RuleKind::ALL {
                                    ui.selectable_value(&mut r.kind, k, tr(k.name_de())).on_hover_text(rule_kind_tip(k));
                                }
                            });
                        ui.end_row();
                        match r.kind {
                            RuleKind::Range => {
                                ui.label(trc("regel", "von"));
                                ui.horizontal(|ui| {
                                    iter_field(ui, &mut r.from, -1e9..=4e9, tr("Erste Iteration des Bereichs"));
                                    pick_btn(ui, IterTarget::RuleFrom(i), &mut pick);
                                });
                                ui.end_row();
                                ui.label(trc("regel", "bis"));
                                ui.horizontal(|ui| {
                                    iter_field(ui, &mut r.to, -1e9..=4e9, tr("Bis zu dieser Iteration (ausschließlich)"));
                                    pick_btn(ui, IterTarget::RuleTo(i), &mut pick);
                                });
                                ui.end_row();
                            }
                            RuleKind::Below | RuleKind::Above => {
                                ui.label(if r.kind == RuleKind::Below { trc("regel", "unter") } else { trc("regel", "ab") });
                                ui.horizontal(|ui| {
                                    let tip = if r.kind == RuleKind::Below {
                                        tr("Alle Iterationen darunter")
                                    } else {
                                        tr("Diese Iteration und alle darüber")
                                    };
                                    iter_field(ui, &mut r.from, -1e9..=4e9, tip);
                                    pick_btn(ui, IterTarget::RuleFrom(i), &mut pick);
                                });
                                ui.end_row();
                            }
                            RuleKind::Periodic => {
                                ui.label(trc("regel", "alle"));
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut r.every).range(1..=1_000_000_000).speed(0.2))
                                        .on_hover_text(tr("Abstand der Bänder in Iterationen (ganze Zahl)"));
                                    ui.label(trc("einheit", "Iterationen"));
                                });
                                ui.end_row();
                                ui.label(tr("Breite"));
                                ui.horizontal(|ui| {
                                    let k = r.every as f64;
                                    ui.add(drag_value(&mut r.width).range(0.0..=k).speed(0.02).max_decimals(3))
                                        .on_hover_text(tr("Breite jedes Bandes in Iterationen (höchstens der Abstand)"));
                                    ui.label(trc("einheit", "Iterationen"));
                                });
                                ui.end_row();
                                ui.label(tr("Beginn"));
                                ui.horizontal(|ui| {
                                    iter_field(ui, &mut r.from, -1e9..=4e9, tr("Wo ein Band beginnt (Phase)"));
                                    pick_btn(ui, IterTarget::RuleFrom(i), &mut pick);
                                });
                                ui.end_row();
                            }
                        }
                        ui.label(tr("Farbe"));
                        ui.horizontal(|ui| {
                            egui::color_picker::color_edit_button_srgb(ui, &mut r.color);
                            for (col, name) in [([0, 0, 0], tr("Schwarz")), ([255, 255, 255], tr("Weiß"))] {
                                let (rr, resp) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::click());
                                ui.painter().rect_filled(rr, CornerRadius::same(3), Color32::from_rgb(col[0], col[1], col[2]));
                                ui.painter().rect_stroke(rr, CornerRadius::same(3), Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
                                if resp.on_hover_text(name).clicked() {
                                    r.color = col;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label(tr("Deckkraft")).on_hover_text(tr("100 % = Farbe deckt ganz, weniger = mischt mit dem Verlauf"));
                        let mut pct = r.opacity * 100.0;
                        if ui.add(drag_value(&mut pct).range(0.0..=100.0).suffix(" %").speed(0.5).max_decimals(0)).changed() {
                            r.opacity = pct / 100.0;
                        }
                        ui.end_row();
                        ui.label(tr("Weiche Kante")).on_hover_text(tr("Übergang in Iterationen (0 = hart; geglättet wird trotzdem)"));
                        ui.horizontal(|ui| {
                            ui.add(drag_value(&mut r.soft).range(0.0..=1e6).speed(0.05).max_decimals(2));
                            ui.label(trc("einheit", "Iterationen"));
                        });
                        ui.end_row();
                    });
                });
            }
            ui.add_space(4.0);
            ui.add_enabled_ui(n < MAX_RULES, |ui| {
                if theme::button(ui, format!("{}  {}", icon::PLUS, tr("Regel")))
                    .on_hover_text(tr("Neue Regel: jede 10. Iteration schwarz (danach anpassen). Höchstens 16 Regeln."))
                    .clicked()
                {
                    c.rules.push(IterRule { kind: RuleKind::Periodic, from: 0.0, every: 10, width: 2.0, ..IterRule::default() });
                }
            });
        });
        match op {
            Some(RuleOp::Up(i)) if i > 0 => c.rules.swap(i, i - 1),
            Some(RuleOp::Down(i)) if i + 1 < c.rules.len() => c.rules.swap(i, i + 1),
            Some(RuleOp::Delete(i)) if i < c.rules.len() => {
                c.rules.remove(i);
                if matches!(self.canvas.mode, CanvasMode::PickIteration(IterTarget::RuleFrom(_) | IterTarget::RuleTo(_))) {
                    self.canvas.mode = CanvasMode::Normal;
                }
            }
            _ => {}
        }
        if let Some(t) = pick {
            if self.canvas.mode == CanvasMode::PickIteration(t) {
                self.canvas.mode = CanvasMode::Normal;
            } else {
                self.canvas.mode = CanvasMode::PickIteration(t);
                self.toasts
                    .info(tr("Klicke jetzt ins Bild: Die Iteration an dieser Stelle wird übernommen (Esc bricht ab)."));
            }
        }
    }

    fn colors_edges(&mut self, ui: &mut Ui, c: &mut Coloring) {
        let p = theme::pal(ui);
        let newton = self.loc.formula.info().kind == FormulaKind::Convergent;
        let lyap = self.loc.formula.info().kind == FormulaKind::Lyapunov;
        let status = (c.edge_width > 0.0).then(|| tr("an").to_string());
        group(ui, "g-kanten", icon::CIRCLE_HALF, tr("Kanten und Innenfarbe"), status, |ui| {
            grid(ui, "farben-kanten", |ui| {
                ui.label(tr("Innenfarbe"))
                    .on_hover_text(tr("Farbe der Punkte, die nie entkommen (das Innere des Fraktals)."));
                ui.horizontal(|ui| {
                    egui::color_picker::color_edit_button_srgb(ui, &mut c.interior);
                    for (col, name) in
                        [([0, 0, 0], tr("Schwarz")), ([255, 255, 255], tr("Weiß")), ([12, 14, 30], tr("Nachtblau"))]
                    {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
                        ui.painter().rect_filled(r, CornerRadius::same(4), Color32::from_rgb(col[0], col[1], col[2]));
                        ui.painter().rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
                        if resp.on_hover_text(name).clicked() {
                            c.interior = col;
                        }
                    }
                });
                ui.end_row();
                row(
                    ui,
                    tr("Kanten betonen"),
                    tr("Dunkelt die Bereiche nahe am Rand des Fraktals ab (Breite in Bildpixeln). 0 = aus."),
                    &mut c.edge_width,
                    0.0..=8.0,
                    0.0,
                    num(1, " px"),
                );
                ui.add_enabled(newton, egui::Label::new(tr("Schattierung"))).on_hover_text(tr(
                    "Nur für Newton & Co.: dunkler, je länger ein Punkt bis zur Lösung braucht.\n\nRechtsklick auf den Regler: Standardwert (1).",
                ));
                ui.add_enabled_ui(newton, |ui| slider(ui, &mut c.newton_shading, 0.0..=3.0, 1.0, num(2, "")));
                ui.end_row();
                if lyap {
                    ui.label(tr("Chaos färben")).on_hover_text(tr(
                        "Nur für Lyapunov: Chaotische Gebiete bekommen einen gedämpften Farbverlauf statt nur der \
                         Innenfarbe. So zeigen auch tiefe Stellen im Chaos ihre Struktur. Aus = klassisch (Chaos in der \
                         Innenfarbe).",
                    ));
                    ui.checkbox(&mut c.lyapunov_chaos, "");
                    ui.end_row();
                }
            });
        });
    }
}

fn colors_relief(ui: &mut Ui, c: &mut Coloring) {
    let r = &mut c.relief;
    let on = r.strength > 0.0 || r.gloss > 0.0;
    group(ui, "g-relief", icon::MOUNTAINS, tr("Relief und Glanz"), on.then(|| tr("an").to_string()), |ui| {
        if !on {
            theme::hint(
                ui,
                tr("Stärke über 0 % schaltet das Relief ein: Das Fraktal wirkt wie getrieben, mit Licht und Schatten."),
            );
        }
        let mut height = r.height.abs().max(0.1);
        let mut invert = r.height < 0.0;
        grid(ui, "farben-relief", |ui| {
            row(
                ui,
                tr("Stärke"),
                tr("Wie stark Licht und Schatten die Farben verändern. 0 % = aus."),
                &mut r.strength,
                0.0..=1.0,
                0.0,
                PCT,
            );
            row(
                ui,
                tr("Höhe"),
                tr("Wie steil die Hänge sind: mehr = kräftigere Schatten."),
                &mut height,
                0.1..=5.0,
                1.0,
                num_log(2, ""),
            );
            row(
                ui,
                tr("Lichtrichtung"),
                tr("Woher das Licht kommt: 0° = von rechts, 90° = von oben, 135° = von links oben."),
                &mut r.azimuth,
                0.0..=360.0,
                135.0,
                num(0, "°"),
            );
            row(
                ui,
                tr("Lichthöhe"),
                tr("Wie hoch das Licht steht: flach = lange Schatten, 90° = von vorn."),
                &mut r.elevation,
                5.0..=90.0,
                45.0,
                num(0, "°"),
            );
            row(
                ui,
                tr("Glanz"),
                tr("Helle Glanzpunkte wie auf poliertem Metall. 0 % = matt."),
                &mut r.gloss,
                0.0..=2.0,
                0.0,
                PCT,
            );
            row(
                ui,
                tr("Glanzschärfe"),
                tr("Größer = kleinere, härtere Glanzpunkte."),
                &mut r.shininess,
                1.0..=512.0,
                24.0,
                num_log(0, ""),
            );
            row(
                ui,
                tr("Metall"),
                tr("Farbe des Glanzes: 0 % = weiß, 100 % = in der Farbe der Oberfläche (wie Kupfer)."),
                &mut r.metal,
                0.0..=1.0,
                0.0,
                PCT,
            );
            row(
                ui,
                tr("Tiefenausgleich"),
                tr("100 % = gleichmäßiges Relief überall, ruhig im Video (empfohlen). Weniger = Ränder steiler, flache \
                    Flächen flacher; im Video pumpt das Relief dann leicht bei jedem Schlüsselbild."),
                &mut r.balance,
                0.0..=1.0,
                1.0,
                PCT,
            );
        });
        ui.checkbox(&mut invert, tr("Umkehren (Täler statt Grate)"))
            .on_hover_text(tr("Dreht die Höhe um: Das Fraktal liegt in Tälern statt auf Graten."));
        r.height = if invert { -height } else { height };
    });
}

fn colors_glow(ui: &mut Ui, c: &mut Coloring) {
    let g = &mut c.glow;
    let on = g.strength > 0.0 || g.core > 0.0;
    group(ui, "g-leuchten", icon::LIGHTBULB, tr("Leuchtfäden"), on.then(|| tr("an").to_string()), |ui| {
        theme::hint(
            ui,
            tr("Fern vom Fraktal wird es dunkel, nur die feinen Fäden leuchten. In großer Tiefe Reichweite um 1 px wählen."),
        );
        grid(ui, "farben-leuchten", |ui| {
            row(
                ui,
                tr("Stärke"),
                tr("100 % = fern vom Fraktal schwarz, nur die Fäden leuchten. 0 % = aus."),
                &mut g.strength,
                0.0..=1.0,
                0.0,
                PCT,
            );
            row(
                ui,
                tr("Reichweite"),
                tr("Wie weit das Leuchten um die Fäden reicht (in Bildpixeln)."),
                &mut g.width,
                0.1..=50.0,
                4.0,
                num_log(1, " px"),
            );
            row(ui, tr("Weißer Kern"), tr("Macht die Mitte der Fäden weiß glühend."), &mut g.core, 0.0..=4.0, 0.0, PCT);
        });
    });
}

/// Stripe-Färbung (P5 §5, Stripe Average nach Härkönen 2007): Streifendichte und Glättung gehören zu
/// den Rohdaten (Änderung rechnet neu), Gewicht, Mischung, Verlaufsdichte und Phase sind live.
fn colors_stripe(ui: &mut Ui, c: &mut Coloring) {
    let st = &mut c.stripe;
    let on = st.enabled && st.weight > 0.0;
    group(ui, "g-streifen", icon::SPARKLE, tr("Streifen"), on.then(|| tr("an").to_string()), |ui| {
        theme::hint(
            ui,
            tr("Muster aus der Richtung der Bahn (Stripe Average): feine Streifen um das Fraktal, auch in großer Tiefe. Nur für Mandelbrot, Potenzen, Burning Ship und verwandte Formeln."),
        );
        theme::toggle_switch(ui, &mut st.enabled, tr("Streifen"))
            .on_hover_text(tr("Schaltet die Streifenfärbung ein (die Ansicht wird einmal neu gerechnet)."));
        if !st.enabled {
            return;
        }
        grid(ui, "farben-streifen", |ui| {
            row(
                ui,
                tr("Stärke"),
                tr("Wie stark die Streifen in die Farbe eingehen. 0 % = aus."),
                &mut st.weight,
                0.0..=1.0,
                0.6,
                PCT,
            );
            row(
                ui,
                tr("Farbdichte"),
                tr("Wie oft der Farbverlauf über die Streifen läuft."),
                &mut st.palette_density,
                0.0..=8.0,
                1.0,
                num(2, "×"),
            );
            row(
                ui,
                tr("Farbphase"),
                tr("Verschiebt die Farben der Streifen."),
                &mut st.palette_offset,
                0.0..=1.0,
                0.0,
                num(2, ""),
            );
            let mut dens = st.streak_density as f32;
            if row(
                ui,
                tr("Streifen je Umlauf"),
                tr("Zahl der Streifen (ganzzahlig, 1–16). Änderung rechnet das Bild neu."),
                &mut dens,
                1.0..=16.0,
                5.0,
                num(0, ""),
            ) {
                st.streak_density = dens.round().clamp(1.0, 16.0) as u32;
            }
            let mut sm = st.smoothing_log2 as f32;
            if row(
                ui,
                tr("Mittelung"),
                tr("Über wie viele Iterationen gemittelt wird (2^k). 0 = klassisch über alle Iterationen (in der Tiefe blass). Änderung rechnet neu."),
                &mut sm,
                0.0..=10.0,
                4.0,
                num(0, ""),
            ) {
                st.smoothing_log2 = sm.round().clamp(0.0, 16.0) as u32;
            }
        });
        theme::segmented(
            ui,
            &mut st.mode,
            &[
                (
                    fz_color::StripeMix::Gradient,
                    tr("Farbverlauf"),
                    tr("Die Streifen verschieben die Position im Farbverlauf"),
                ),
                (
                    fz_color::StripeMix::Brightness,
                    tr("Helligkeit"),
                    tr("Die Streifen machen die Farbe heller und dunkler"),
                ),
            ],
        );
        theme::hint(
            ui,
            tr("Stärke, Farben und Mischung wirken sofort; Streifenzahl und Mittelung rechnen die Ansicht neu."),
        );
    });
}

fn colors_post(ui: &mut Ui, c: &mut Coloring) {
    let on = !c.post.is_neutral();
    group(ui, "g-bild", icon::SUN, tr("Helligkeit und Kontrast"), on.then(|| tr("verändert").to_string()), |ui| {
        let q = &mut c.post;
        grid(ui, "farben-bild", |ui| {
            row(
                ui,
                tr("Belichtung"),
                tr("Heller oder dunkler, in Blendenstufen (+1 = doppelt so hell)."),
                &mut q.exposure,
                -4.0..=4.0,
                0.0,
                num(2, " EV"),
            );
            row(
                ui,
                tr("Kontrast"),
                tr("Mehr Kontrast: dunkle Töne dunkler, helle heller. Schwarz und Weiß bleiben."),
                &mut q.contrast,
                0.2..=5.0,
                1.0,
                Unit::Pct { decimals: 0, log: true },
            );
            row(
                ui,
                tr("Sättigung"),
                tr("0 % = grau, 100 % = unverändert, mehr = kräftigere Farben."),
                &mut q.saturation,
                0.0..=3.0,
                1.0,
                PCT,
            );
            row(
                ui,
                tr("Gamma"),
                tr("Mitteltöne: größer = heller, kleiner = dunkler."),
                &mut q.gamma,
                0.2..=5.0,
                1.0,
                num_log(2, ""),
            );
        });
        if theme::button(ui, format!("{}  {}", icon::ARROW_COUNTER_CLOCKWISE, tr("Bild zurücksetzen"))).clicked() {
            c.post = Post::default();
        }
    });
}

fn colors_quality(ui: &mut Ui, c: &mut Coloring) {
    let status = (!c.palette_filter).then(|| tr("Glättung aus").to_string());
    group(ui, "g-qualitaet", icon::SPARKLE, tr("Qualität"), status, |ui| {
        theme::toggle_switch(ui, &mut c.palette_filter, tr("Farbglättung")).on_hover_text(tr(
            "Mittelt Farbbänder, die feiner als ein Pixel sind: kein Farbrauschen in großer Tiefe. Empfohlen.",
        ));
    });
}

fn rule_kind_tip(k: RuleKind) -> &'static str {
    match k {
        RuleKind::Range => tr("Alle Iterationen von … bis (ausschließlich) bekommen die Farbe."),
        RuleKind::Below => tr("Alle Iterationen unter dem Wert bekommen die Farbe."),
        RuleKind::Above => tr("Alle Iterationen ab dem Wert bekommen die Farbe."),
        RuleKind::Periodic => tr("Alle K Iterationen ein Band der Breite W, z. B. jede 10. Iteration schwarz."),
    }
}

/// Name der Verteilung in der Sprache der Oberfläche.
pub fn transfer_name(t: Transfer) -> &'static str {
    match t {
        Transfer::Histogram => tr("Automatisch (ausgeglichen)"),
        Transfer::Log => tr("Logarithmisch"),
        Transfer::Sqrt => tr("Wurzel"),
        Transfer::Linear => tr("Linear"),
    }
}

/// Erklärung der Verteilung in der Sprache der Oberfläche.
pub fn transfer_tip(t: Transfer) -> &'static str {
    match t {
        Transfer::Histogram => tr("Verteilt die Farben gleichmäßig über das Bild – passt sich jeder Stelle an."),
        Transfer::Log => tr("Ruhige Farbübergänge, auch bei sehr vielen Rechenschritten."),
        Transfer::Sqrt => tr("Mittelweg zwischen linear und logarithmisch."),
        Transfer::Linear => tr("Gleichmäßige Farbringe: viele Ringe nahe am Fraktal."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_i18n::{Lang, with_lang};

    #[test]
    fn iter_text_is_german() {
        with_lang(Lang::De, || {
            assert_eq!(iter_text(12345.678), "12.345,68");
            assert_eq!(iter_text(7.0), "7,00");
            assert_eq!(iter_text(9.999), "10,00");
            assert_eq!(unit_text(0.25, PCT), "25 %");
            assert_eq!(unit_text(135.0, num(0, "°")), "135°");
            assert_eq!(unit_text(0.01, Unit::Pct { decimals: 2, log: true }), "1,00 %");
            assert_eq!(field_text(1.5, 0..=3), "1,5");
        });
    }

    #[test]
    fn numbers_in_english() {
        with_lang(Lang::En, || {
            assert_eq!(iter_text(12345.678), "12,345.68");
            assert_eq!(unit_text(0.01, Unit::Pct { decimals: 2, log: true }), "1.00 %");
            assert_eq!(field_text(1.5, 0..=3), "1.5");
        });
    }

    #[test]
    fn fields_accept_comma_and_point() {
        assert_eq!(field_parse("1,5"), Some(1.5));
        assert_eq!(field_parse("1.5"), Some(1.5));
        assert_eq!(field_parse(" −2,25 "), Some(-2.25));
        assert_eq!(field_parse("12.345,5"), Some(12345.5));
        assert_eq!(field_parse("12,345.5"), Some(12345.5));
        assert_eq!(field_parse("64"), Some(64.0));
        assert_eq!(field_parse("x"), None);
    }
}
