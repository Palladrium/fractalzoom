//! „Symmetrie aufbauen“ (Julia-Morphing, Entdecken Welle 2; Entwurf `docs/entwurf/entdecken-v2.md`
//! §3.3, Werkzeug 8; Herleitung `docs/herleitung/entdecken-misiurewicz-ziele.md` §2–3).
//!
//! **Entscheidung des Nutzers:** Schritt für Schritt mit Vorschlagskarten, dazu ein Knopf
//! „n Schritte automatisch“.
//!
//! Je Stufe:
//! 1. **Kandidaten:** Punkte auf drei Ringen um die Bildmitte (0,2 / 0,32 / 0,45 der halben Höhe, je
//!    8 Winkel), nach der Detailbewertung ihrer Kachel ausgewählt (die Arme der Form), dann
//!    `TargetRequest::MinibrotsAt`: Ball-Periode und Newton je Punkt (ein Bezugsorbit an der Mitte,
//!    Perturbation), höchstens [`MAX_CANDIDATES`] verschiedene Minibrots. Das Minibrot der Mitte
//!    (Periode der vorigen Stufe) zählt nicht.
//! 2. **Vorschau:** Formstufe 1 jedes Kandidaten (halber log-Weg zwischen Ansicht und Minibrot, Mitte
//!    `c_p − s/2`) als Inflection-Vorschau aus dem jetzigen Bild (mit Umgebungsbild für die Ecken);
//!    die Vorschau wird wie ein echtes Bild bewertet ([`super::metrics`]: Gesamtwert mit
//!    Drehsymmetrie), die Karten sind danach sortiert.
//! 3. **Wahl:** Klick auf eine Karte (oder Automatik: die beste) fliegt zur Formstufe; die jetzige Form
//!    erscheint dort doppelt um die neue Mitte. Danach beginnt die nächste Stufe. Je Stufe wächst die
//!    log-Tiefe etwa um den Faktor 1,5 und die Periode auf etwa 2p + k (Entwurf §2.2, Regel 4).

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{self, Align2, Pos2, Rect, RichText};
use fz_core::navigate::{InflectionPreview, TargetKind};
use fz_core::{Location, RawImage};
use fz_engine::{JobEvent, JobHandle, MinibrotTarget, NavEvent, NavHandle, TargetRequest};
use fz_i18n::{dec, tr, trf};

use super::metrics;
use super::preview::{self, PreviewSource};
use crate::app::App;
use crate::theme::{self, icon};

/// Höchstens so viele Vorschläge je Stufe.
pub const MAX_CANDIDATES: u32 = 6;
/// Größe der Vorschaubilder auf den Karten.
pub const CARD_PREVIEW: (u32, u32) = (320, 180);
/// Ringe für die Kandidatenpunkte (Anteil der halben Bildhöhe).
pub const RINGS: [f64; 3] = [0.2, 0.32, 0.45];

/// Ein Vorschlag (Minibrot in einem Arm der Form).
pub struct Candidate {
    pub target: MinibrotTarget,
    /// Ort der Formstufe 1.
    pub location: Location,
    /// Bewertung der Vorschau und ihre beste Drehsymmetrie.
    pub score: f32,
    pub symmetry: (u32, f32),
    pub texture: Option<egui::TextureHandle>,
}

/// Eine laufende Sitzung „Symmetrie aufbauen“.
pub struct MorphSession {
    /// Fertige Stufen.
    pub stage: u32,
    /// Noch so viele Stufen automatisch.
    pub auto_left: u32,
    /// Gewählte Zahl für „n Schritte automatisch“.
    pub auto_n: u32,
    pub handle: Option<NavHandle>,
    context_job: Option<JobHandle>,
    src: Option<PreviewSource>,
    pub candidates: Vec<Candidate>,
    pub progress: f32,
    pub phase: String,
    pub error: Option<String>,
    /// Periode des Minibrots der jetzigen Mitte (vorige Stufe).
    pub last_period: Option<u32>,
    /// Nach dem Flug: auf das fertige Bild warten, dann neue Kandidaten suchen.
    pub waiting_view: bool,
    pub started: Instant,
    /// Weg der Stufen (Ort je Stufe).
    pub history: Vec<Location>,
}

impl MorphSession {
    pub fn searching(&self) -> bool {
        self.handle.is_some() || self.waiting_view
    }
}

/// Kandidatenpunkte (Pixel der Ansicht `w × h`): Ringe um die Mitte, nach Detail ihrer Kachel.
pub fn ring_points(raw: &RawImage, w: u32, h: u32) -> Vec<(f64, f64)> {
    let small = super::downsample_raw(raw, 640);
    let scores = super::tile_scores(&small);
    let (nx, ny) = (super::TILES_X, super::TILES_Y);
    let max = scores.iter().copied().fold(0.0f32, f32::max);
    let mut pts: Vec<(f32, (f64, f64))> = Vec::new();
    let (cx, cy, hh) = (w as f64 / 2.0, h as f64 / 2.0, h as f64 / 2.0);
    for (ri, r) in RINGS.iter().enumerate() {
        for k in 0..8 {
            let a = (k as f64 + 0.5 * ri as f64) * std::f64::consts::FRAC_PI_4;
            let (x, y) = (cx + r * hh * a.cos(), cy - r * hh * a.sin());
            let (tx, ty) = (((x / w as f64) * nx as f64) as usize, ((y / h as f64) * ny as f64) as usize);
            let s = scores.get(ty.min(ny - 1) * nx + tx.min(nx - 1)).copied().unwrap_or(0.0);
            pts.push((s, (x, y)));
        }
    }
    if max > 0.0 {
        pts.retain(|(s, _)| *s > 0.05 * max);
    }
    pts.sort_by(|a, b| b.0.total_cmp(&a.0));
    pts.truncate(12);
    pts.into_iter().map(|(_, p)| p).collect()
}

impl App {
    /// „Symmetrie aufbauen“ an/aus (Taste B, Menü).
    pub fn toggle_morph(&mut self) {
        if self.discover.morph.is_some() {
            self.close_morph();
            return;
        }
        let (ok, why) = super::structure_availability(&self.loc);
        if !ok {
            self.toasts.info(why);
            return;
        }
        if self.discover.autopilot.is_some() {
            self.stop_autopilot();
        }
        self.close_chooser();
        self.discover.doubling = None;
        self.suggestions = None;
        self.discover.gallery.open = false;
        self.discover.morph = Some(MorphSession {
            stage: 0,
            auto_left: 0,
            auto_n: 3,
            handle: None,
            context_job: None,
            src: None,
            candidates: Vec::new(),
            progress: 0.0,
            phase: String::new(),
            error: None,
            last_period: None,
            waiting_view: true,
            started: Instant::now(),
            history: vec![self.loc.clone()],
        });
        self.toasts.info(tr("Symmetrie aufbauen: Wähle in jeder Stufe, welche Form verdoppelt wird – die Bilder zeigen das Ergebnis."));
    }

    pub fn close_morph(&mut self) {
        if let Some(m) = self.discover.morph.take()
            && m.stage > 0
        {
            self.toasts.info(if m.stage == 1 {
                tr("Symmetrie aufbauen beendet nach 1 Stufe.").to_string()
            } else {
                trf!("Symmetrie aufbauen beendet nach {} Stufen.", m.stage)
            });
        }
    }

    /// „n Schritte automatisch“: die nächsten `n` Stufen wählt Fractalzoom selbst (jeweils die beste).
    pub fn morph_auto(&mut self, n: u32) {
        if let Some(m) = self.discover.morph.as_mut() {
            m.auto_n = n.clamp(1, 8);
            m.auto_left = m.auto_n;
        }
        self.morph_try_auto();
    }

    /// Kandidat `i` (Reihenfolge der Karten, beste zuerst) wählen: zur Formstufe fliegen.
    pub fn morph_choose(&mut self, i: usize) {
        let Some(m) = self.discover.morph.as_mut() else { return };
        if i >= m.candidates.len() {
            return;
        }
        let c = m.candidates.remove(i);
        m.candidates.clear();
        m.stage += 1;
        m.last_period = Some(c.target.period);
        m.waiting_view = true;
        m.handle = None;
        m.context_job = None;
        m.src = None;
        m.error = None;
        m.history.push(c.location.clone());
        let stage = m.stage;
        let d = fz_core::hp::power_degree(c.location.formula);
        self.fly_to(c.location, &trf!("Symmetrie: Stufe {}", stage));
        self.toasts.success(trf!(
            "Stufe {}: Die Form erscheint jetzt {}-fach um die neue Mitte. Fractalzoom sucht die nächsten Vorschläge …",
            stage,
            d
        ));
    }

    /// Automatik: sobald die Vorschläge da sind, den besten nehmen.
    fn morph_try_auto(&mut self) {
        let Some(m) = self.discover.morph.as_mut() else { return };
        if m.auto_left == 0 || m.handle.is_some() || m.waiting_view || m.candidates.is_empty() {
            return;
        }
        m.auto_left -= 1;
        self.morph_choose(0);
    }

    /// Je Frame: Kandidaten suchen, Ergebnisse und Umgebungsbild abholen, Vorschauen bauen.
    pub fn poll_morph(&mut self, ctx: &egui::Context) {
        let [w, h] = self.explore_size();
        let view_ready = !self.is_computing()
            && self.last_done_gen == self.current_gen
            && self.anim.as_ref().is_none_or(|a| a.progress(Instant::now()) >= 1.0);
        let Some(m) = self.discover.morph.as_mut() else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        // 1) neue Stufe: Kandidaten an der fertigen Ansicht suchen
        if m.waiting_view {
            if !view_ready {
                return;
            }
            let Some(raw) = self.engine().last_raw() else { return };
            if raw.width != w || raw.height != h {
                return;
            }
            let pts = ring_points(&raw, w, h);
            let loc = self.loc.clone();
            let handle = self.engine().find_target(
                loc.clone(),
                w,
                h,
                TargetRequest::MinibrotsAt { points: pts, radius_frac: 0.05, max_results: MAX_CANDIDATES },
            );
            let job = self.engine().submit_image_ext(
                preview::context_job(&loc, &self.coloring),
                fz_engine::ImageJobOptions { raw_only: true, ..Default::default() },
            );
            let src = PreviewSource::new(raw, loc, &self.coloring);
            let m = self.discover.morph.as_mut().expect("Sitzung");
            m.waiting_view = false;
            m.handle = Some(handle);
            m.context_job = Some(job);
            m.src = Some(src);
            m.progress = 0.0;
            m.phase = tr("Formen in den Armen suchen").into();
            m.started = Instant::now();
            return;
        }
        // 2) Umgebungsbild
        let mut ctx_raw = None;
        if let Some(j) = &m.context_job {
            while let Ok(ev) = j.events.try_recv() {
                match ev {
                    JobEvent::Finished(r) => ctx_raw = r.raw,
                    JobEvent::Failed(_) | JobEvent::Cancelled => ctx_raw = Some(RawImage::new(0, 0)),
                    JobEvent::Progress(_) => {}
                }
            }
        }
        if let Some(cr) = ctx_raw {
            m.context_job = None;
            if cr.width > 0 {
                let col = self.coloring.clone();
                if let Some(s) = m.src.as_mut() {
                    s.set_context(Arc::new(cr), &col);
                }
                // Vorschauen neu (mit Ecken)
                let targets: Vec<MinibrotTarget> = m.candidates.drain(..).map(|c| c.target).collect();
                for t in targets {
                    self.morph_add_candidate(ctx, t);
                }
            }
        }
        // 3) Kandidaten
        let Some(m) = self.discover.morph.as_mut() else { return };
        let mut found: Vec<MinibrotTarget> = Vec::new();
        let mut end: Option<Option<String>> = None;
        if let Some(hd) = &m.handle {
            while let Ok(ev) = hd.events.try_recv() {
                match ev {
                    NavEvent::Progress(p) => m.progress = m.progress.max(p),
                    NavEvent::Phase(t) => m.phase = t,
                    NavEvent::Minibrot(t) => found.push(*t),
                    NavEvent::Done | NavEvent::Cancelled => end = Some(None),
                    NavEvent::Failed(e) => end = Some(Some(e)),
                    NavEvent::Feature(_) | NavEvent::Spiral(_) => {}
                }
            }
        }
        for t in found {
            self.morph_add_candidate(ctx, t);
        }
        let Some(m) = self.discover.morph.as_mut() else { return };
        if let Some(e) = end {
            m.handle = None;
            if m.candidates.is_empty() {
                m.auto_left = 0;
                m.error = Some(match e {
                    // „abgebrochen“: interne Meldung der Engine bei Abbruch (bleibt deutsch)
                    Some(e) if !e.contains("abgebrochen") => trf!("{} Zoome etwas hinein oder heraus und versuche es erneut.", e),
                    _ => tr("Hier findet Fractalzoom keine Form zum Verdoppeln. Zoome etwas hinein oder heraus und versuche es erneut.").into(),
                });
            }
        }
        self.morph_try_auto();
    }

    /// Vorschau und Bewertung eines Kandidaten; einsortieren (beste zuerst).
    fn morph_add_candidate(&mut self, ctx: &egui::Context, t: MinibrotTarget) {
        let Some(m) = self.discover.morph.as_mut() else { return };
        if m.last_period == Some(t.period) {
            return;
        }
        let Some(loc) = t.targets.iter().find(|x| x.kind == TargetKind::Shape(1)).map(|x| x.location.clone()) else {
            return;
        };
        let Some(src) = &m.src else { return };
        if m.candidates.iter().any(|c| c.target.period == t.period && (c.target.size_log2 - t.size_log2).abs() < 0.5) {
            return;
        }
        let d = fz_core::hp::power_degree(loc.formula);
        let (pw, ph) = CARD_PREVIEW;
        let prev = InflectionPreview::new(&src.loc, src.raw.width, src.raw.height, &t.nucleus, t.size, d, 1, loc.zoom_log2, ph);
        let (rgba, raw) = src.remap(&prev, pw, ph, true);
        let im = raw.map(|r| metrics::image_metrics(&r, 1.0)).unwrap_or_default();
        let img = egui::ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], &rgba);
        let tex = ctx.load_texture(format!("morph-{}-{}", t.period, m.candidates.len()), img, egui::TextureOptions::LINEAR);
        let c = Candidate { target: t, location: loc, score: im.score, symmetry: im.symmetry, texture: Some(tex) };
        let pos = m.candidates.iter().position(|o| o.score < c.score).unwrap_or(m.candidates.len());
        m.candidates.insert(pos, c);
    }

    /// Bedienfeld „Symmetrie aufbauen“ (unten in der Mitte des Bildes).
    pub fn morph_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(m) = self.discover.morph.as_ref() else { return };
        let expert = self.settings.expert_mode;
        let stage = m.stage;
        let searching = m.searching();
        let progress = m.progress;
        let phase = if m.waiting_view { tr("Warte auf das fertige Bild …").to_string() } else { m.phase.clone() };
        let err = m.error.clone();
        let mut auto_n = m.auto_n;
        let auto_left = m.auto_left;
        let cards: Vec<(Option<egui::TextureId>, String, String)> = m
            .candidates
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let sym = if c.symmetry.1 >= 0.45 && c.symmetry.0 > 2 { format!(" · {}", trf!("{}-fach", c.symmetry.0)) } else { String::new() };
                let title = if expert {
                    trf!("{}  Periode {}{}", i + 1, theme::thousands(c.target.period as u64), sym)
                } else {
                    trf!("{}  Vorschlag{}", i + 1, sym)
                };
                let tip = trf!(
                    "Diese Form verdoppeln: Zoom {} · Wert {}{}",
                    theme::zoom_label(c.location.zoom_log10()),
                    dec(c.score as f64, 2),
                    if expert { trf!(" · Minibrot der Periode {}", theme::thousands(c.target.period as u64)) } else { String::new() }
                );
                (c.texture.as_ref().map(|t| t.id()), title, tip)
            })
            .collect();
        let (mut choose, mut close, mut auto) = (None, false, false);
        // Tasten 1–6 wählen die Karten
        if !ctx.text_edit_focused() {
            for (i, key) in [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6]
                .iter()
                .enumerate()
            {
                if i < cards.len() && ctx.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, *key)) {
                    choose = Some(i);
                }
            }
        }
        let card_w = ((rect.width() - 160.0) / cards.len().clamp(3, 6) as f32).clamp(120.0, 230.0);
        egui::Area::new(egui::Id::unique("symmetrie-aufbauen"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(rect.center().x, rect.bottom() - 16.0))
            .show(ctx, |ui| {
                let p = theme::pal(ui);
                super::ui::panel_frame(p).show(ui, |ui| {
                    ui.set_min_width((cards.len().max(3) as f32 * (card_w + 8.0) + 8.0).min(rect.width() - 64.0));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}  {}", icon::SNOWFLAKE, trf!("Symmetrie aufbauen – Stufe {}", stage + 1))).heading());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, icon::X, tr("Beenden (Esc, B)"), true).clicked() {
                                close = true;
                            }
                        });
                    });
                    theme::hint(ui, tr("Wähle, welche Form verdoppelt wird – jedes Bild zeigt das Ergebnis (aus dem jetzigen Bild berechnet). Klick oder Taste 1–6."));
                    ui.add_space(4.0);
                    if let Some(e) = &err {
                        ui.label(RichText::new(e).color(p.text));
                    }
                    if !cards.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for (i, (tex, title, tip)) in cards.iter().enumerate() {
                                let r = crate::ui_side::thumb_card(ui, card_w, *tex, title, i == 0, false).on_hover_text(tip);
                                if r.clicked() {
                                    choose = Some(i);
                                }
                            }
                        });
                    }
                    if searching {
                        theme::big_progress(ui, progress, &format!("{:.0} %", progress * 100.0), progress <= 0.0);
                        ui.label(RichText::new(phase).size(12.0).color(p.text_weak));
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Automatisch:")).color(p.text_weak));
                        for n in 1..=6u32 {
                            let tip = if n == 1 { tr("1 Stufe").to_string() } else { trf!("{} Stufen", n) };
                            if ui.selectable_label(auto_n == n, n.to_string()).on_hover_text(tip).clicked() {
                                auto_n = n;
                            }
                        }
                        let label = if auto_left > 0 {
                            format!("{}  {}", icon::STEPS, trf!("läuft (noch {})", auto_left))
                        } else if auto_n == 1 {
                            format!("{}  {}", icon::STEPS, tr("1 Schritt automatisch"))
                        } else {
                            format!("{}  {}", icon::STEPS, trf!("{} Schritte automatisch", auto_n))
                        };
                        if theme::button(ui, label)
                            .on_hover_text(tr("Fractalzoom wählt die nächsten Stufen selbst (jeweils den besten Vorschlag). In großer Tiefe kann jede Stufe Sekunden bis Minuten dauern."))
                            .clicked()
                        {
                            auto = true;
                        }
                    });
                });
            });
        if let Some(m) = self.discover.morph.as_mut() {
            m.auto_n = auto_n;
        }
        if close {
            self.close_morph();
        } else if let Some(i) = choose {
            if let Some(m) = self.discover.morph.as_mut() {
                m.auto_left = 0;
            }
            self.morph_choose(i);
        } else if auto {
            if auto_left > 0 {
                if let Some(m) = self.discover.morph.as_mut() {
                    m.auto_left = 0;
                }
            } else {
                self.morph_auto(auto_n);
            }
        }
    }

    /// Stand als Text (Automatik).
    pub fn morph_status_text(&self) -> String {
        match &self.discover.morph {
            Some(m) => format!(
                "Symmetrie aufbauen: Stufe {}, {} Vorschläge ({}), automatisch noch {}{}",
                m.stage + 1,
                m.candidates.len(),
                m.candidates
                    .iter()
                    .map(|c| format!("p{} Wert {:.3} Sym {}/{:.2}", c.target.period, c.score, c.symmetry.0, c.symmetry.1))
                    .collect::<Vec<_>>()
                    .join(", "),
                m.auto_left,
                if m.searching() { ", sucht" } else { "" }
            ),
            None => "Symmetrie aufbauen: aus".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_points_prefer_detail_and_stay_in_the_picture() {
        let img = super::super::metrics::tests::render(-0.7436, 0.1318, 0.002, 320, 180, 600);
        let pts = ring_points(&img, 320, 180);
        assert!(!pts.is_empty() && pts.len() <= 12);
        for (x, y) in &pts {
            assert!((0.0..320.0).contains(x) && (0.0..180.0).contains(y), "{x} {y}");
            let r = ((x - 160.0).powi(2) + (y - 90.0).powi(2)).sqrt() / 90.0;
            assert!((0.15..0.5).contains(&r), "Radius {r}");
        }
    }
}
