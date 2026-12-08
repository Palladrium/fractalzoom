//! Autopilot (Entdecken Welle 2, Paket E-G; Entwurf `docs/entwurf/entdecken-v2.md` §3.11).
//!
//! Ein geführter Flug: Bild bewerten → spannendes Teilgebiet wählen → hinfliegen → wiederholen.
//!
//! - **Ziel je Schritt:** gewichteter Zufall über die Kacheln (Punktzahl aus [`super::metrics`] ×
//!   „Gefällt mir“-Ähnlichkeit × Neuheit), Zoom ×4–16. Bei Mandelbrot/Multibrot mit
//!   Wahrscheinlichkeit `p_s` ein **Strukturziel** (Minibrot nahe einer guten Kachel mit Julia-Form,
//!   Formstufe oder Minibrot; Spiralzentrum).
//! - **Flug** in Teilschritten von höchstens [`STEP_LOG2`] Zoom-Verdopplungen, jeder erst nach dem
//!   fertigen Bild (wie der Spiralflug, immer scharf); die Mitte gleitet so, dass der Zielpunkt auf
//!   gerader Bahn in die Bildmitte läuft.
//! - **Rückschritt** (Entwurf §3.11 Punkt 4) bei Innenfläche > 90 %, Dimension > 1,9 (Rauschen) oder
//!   < 1,1 (leer), Genauigkeitsgrenze, zu teurer Referenz oder drei Schritten ohne Wertgewinn: zum
//!   besten Ort der letzten fünf Stationen, das verlassene Ziel wird gesperrt.
//! - **Eingreifen:** „Gefällt mir“ (lenkt: ähnliche Stellen werden bevorzugt), „Zurück“ (Rückschritt und
//!   Ziel sperren), Pause, Regler „ruhig ↔ abenteuerlich“. Eigene Bewegung pausiert den Autopiloten.
//! - **Entscheidung des Nutzers:** Flüge werden **nicht** automatisch gespeichert. Der letzte Flug
//!   bleibt im Speicher und lässt sich mit „Als Video speichern“ an den Video-Dialog übergeben
//!   (Zoomvideo vom Startzoom des Flugs bis zu seinem Ende).

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke};
use fz_color::presets::SplitMix;
use fz_core::Location;
use fz_core::navigate::TargetKind;
use fz_engine::{NavEvent, NavHandle, TargetRequest};
use fz_i18n::{tr, trc, trf};

use super::metrics;
use crate::app::App;
use crate::theme::{self, icon};

/// Größter Zoomschritt je Teilflug (log2).
pub const STEP_LOG2: f64 = 1.5;
/// Rückschritt nach so vielen Stationen ohne Wertgewinn.
pub const NO_GAIN_LIMIT: u32 = 3;
/// Strukturziele höchstens so viel tiefer (log2) als die Ansicht.
pub const MAX_STRUCT_JUMP_LOG2: f64 = 48.0;
/// Referenzen mit längerer Schätzung (s) gelten als zu teuer (Rückschritt).
pub const MAX_REF_SECONDS: f64 = 20.0;

/// Merkmale einer Station (für „Gefällt mir“).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feats {
    pub symmetry: f32,
    pub dimension: f32,
    pub interior: f32,
    pub entropy: f32,
}

impl Feats {
    fn of(m: &metrics::ImageMetrics) -> Feats {
        Feats {
            symmetry: m.symmetry.1,
            dimension: m.dimension.map(|d| ((d - 1.2) / 0.6).clamp(0.0, 1.0)).unwrap_or(0.0),
            interior: m.interior,
            entropy: m.entropy,
        }
    }

    fn of_tile(t: &metrics::TileMetrics) -> Feats {
        Feats {
            symmetry: 0.0,
            dimension: t.dimension.map(|d| ((d - 1.2) / 0.6).clamp(0.0, 1.0)).unwrap_or(0.0),
            interior: t.interior,
            entropy: t.entropy,
        }
    }

    /// Ähnlichkeit 0 … 1 (ohne Symmetrie, die es je Kachel nicht gibt).
    fn similarity(&self, o: &Feats) -> f32 {
        let d2 = (self.dimension - o.dimension).powi(2) + (self.interior - o.interior).powi(2) + (self.entropy - o.entropy).powi(2);
        (-d2 / 0.06).exp()
    }
}

/// Eine angeflogene Stelle.
#[derive(Clone, Debug)]
pub struct Station {
    pub loc: Location,
    pub score: f32,
    pub label: String,
    pub feats: Feats,
}

/// Der Weg eines Flugs (Start und Stationen).
#[derive(Clone, Debug)]
pub struct Flight {
    pub start: Location,
    pub stations: Vec<Station>,
}

impl Flight {
    pub fn end(&self) -> &Location {
        self.stations.last().map(|s| &s.loc).unwrap_or(&self.start)
    }

    /// Tiefe des Flugs in Dekaden (Ende − Start).
    pub fn depth_dec(&self) -> f64 {
        self.end().zoom_log10() - self.start.zoom_log10()
    }
}

/// Was der Autopilot gerade tut. (Es gibt genau einen Zustand; die Größe der Varianten ist egal.)
#[allow(clippy::large_enum_variant)]
pub enum Phase {
    /// Warten auf das fertige Bild, dann bewerten und das nächste Ziel wählen.
    Settle { revisit: bool },
    /// Ein Strukturziel wird gerechnet.
    Planning { handle: NavHandle, spiral: bool, started: Instant, fallback: Location },
    /// Flug in Teilschritten.
    Flying { from: Location, to: Location, step: u32, steps: u32, label: String },
}

/// Zustand des Autopiloten.
pub struct Autopilot {
    pub phase: Phase,
    pub paused: bool,
    pub flight: Flight,
    pub liked: Vec<Feats>,
    /// Verlassene Ziele (Rückschritt, „Zurück“): nicht wieder anfliegen.
    pub blocked: Vec<Location>,
    /// 0 = ruhig (kleine Schritte, beste Kacheln), 1 = abenteuerlich (größere Schritte, mehr Zufall).
    pub adventure: f32,
    pub steps: u32,
    pub message: String,
    no_gain: u32,
    best_recent: f32,
    rng: SplitMix,
    /// Ort, den der Autopilot zuletzt gesetzt hat (eigene Bewegung des Nutzers erkennen).
    expected: Location,
}

/// Zeigen zwei Orte denselben Ausschnitt (Iterationen und Präzision egal)?
pub fn same_spot(a: &Location, b: &Location, h: u32) -> bool {
    if !crate::view::same_content(a, b) || (a.zoom_log2 - b.zoom_log2).abs() > 1e-9 || (a.rotation_deg - b.rotation_deg).abs() > 1e-9 {
        return false;
    }
    crate::view::center_delta(a, b).log2_abs() < a.spacing(h).log2_abs() - 8.0
}

/// Ort auf dem Weg von `a` nach `b` beim Anteil `t` (linear im Zoom-Exponenten; die Mitte so, dass der
/// Zielpunkt auf gerader Bahn in die Bildmitte läuft, wie [`crate::anim::center_weight`]).
pub fn path_point(a: &Location, b: &Location, t: f64) -> Location {
    if t >= 1.0 {
        return b.clone();
    }
    let mut r = b.clone();
    let dz = b.zoom_log2 - a.zoom_log2;
    r.zoom_log2 = a.zoom_log2 + dz * t;
    let w = crate::anim::center_weight(t, dz);
    let bits = a.frac_bits.max(b.frac_bits);
    let sh = |v: &dashu_int::IBig, fb: u32| -> dashu_int::IBig { v << (bits - fb) as usize };
    let (are, aim) = (sh(&a.center_re, a.frac_bits), sh(&a.center_im, a.frac_bits));
    let (bre, bim) = (sh(&b.center_re, b.frac_bits), sh(&b.center_im, b.frac_bits));
    const ONE: i64 = 1 << 30;
    let wf = dashu_int::IBig::from((w * ONE as f64).round() as i64);
    r.center_re = &are + (((&bre - &are) * &wf) >> 30usize);
    r.center_im = &aim + (((&bim - &aim) * &wf) >> 30usize);
    r.frac_bits = bits;
    r
}

/// Liegt `c` in einem gesperrten Gebiet (ähnlicher Zoom, Mitte innerhalb der halben Bildhöhe)?
pub fn near_blocked(blocked: &[Location], c: &Location) -> bool {
    blocked.iter().any(|b| {
        crate::view::same_content(b, c)
            && (b.zoom_log2 - c.zoom_log2).abs() < 4.0
            && crate::view::center_delta(b, c).log2_abs() < fz_core::navigate::half_height_log2(b.zoom_log2.min(c.zoom_log2)) - 1.0
    })
}

impl Autopilot {
    fn new(start: Location, seed: u64) -> Autopilot {
        Autopilot {
            phase: Phase::Settle { revisit: false },
            paused: false,
            flight: Flight { start: start.clone(), stations: Vec::new() },
            liked: Vec::new(),
            blocked: Vec::new(),
            adventure: 0.4,
            steps: 0,
            message: tr("Startet …").into(),
            no_gain: 0,
            best_recent: 0.0,
            rng: SplitMix::new(seed ^ 0xA070_9170),
            expected: start,
        }
    }

    /// Bonus für Ähnlichkeit mit gemochten Stellen (1 … 2,5).
    fn like_bonus(&self, f: &Feats) -> f32 {
        let best = self.liked.iter().map(|l| l.similarity(f)).fold(0.0f32, f32::max);
        1.0 + 1.5 * best
    }

    /// Wahrscheinlichkeit für ein Strukturziel (mehr, wenn symmetrische Stellen gemocht wurden).
    fn p_struct(&self) -> f32 {
        let sym = self.liked.iter().map(|l| l.symmetry).fold(0.0f32, f32::max);
        (0.3 + 0.3 * sym + 0.1 * self.adventure).min(0.75)
    }
}

impl App {
    /// Autopilot starten bzw. beenden (Taste A, Menü, Werkzeugleiste).
    pub fn toggle_autopilot(&mut self) {
        if self.discover.autopilot.is_some() {
            self.stop_autopilot();
        } else {
            self.start_autopilot();
        }
    }

    pub fn start_autopilot(&mut self) {
        self.discover.flight = None;
        self.close_chooser();
        self.discover.doubling = None;
        self.discover.morph = None;
        self.suggestions = None;
        self.discover.gallery.open = false;
        let seed = self.frame_no.wrapping_mul(0x2545_F491) ^ self.started.elapsed().as_nanos() as u64;
        self.discover.autopilot = Some(Autopilot::new(self.loc.clone(), seed));
        self.toasts.info(tr("Autopilot: Fractalzoom fliegt selbst zu spannenden Stellen. ♥ lenkt, Zurück verwirft, Esc beendet."));
    }

    /// Autopilot beenden; der Flug bleibt als „letzter Flug“ (für „Als Video speichern“).
    pub fn stop_autopilot(&mut self) {
        if let Some(ap) = self.discover.autopilot.take()
            && !ap.flight.stations.is_empty()
        {
            let n = ap.flight.stations.len();
            let dec = ap.flight.depth_dec();
            self.discover.last_flight = Some(ap.flight);
            let stations = if n == 1 { tr("1 Station").to_string() } else { trf!("{} Stationen", n) };
            let powers = dec.max(0.0).round() as u64;
            let depth = if powers == 1 { tr("1 Zehnerpotenz tief").to_string() } else { trf!("{} Zehnerpotenzen tief", powers) };
            self.toasts.info(trf!(
                "Autopilot beendet: {}, {}. „Als Video speichern“ macht daraus ein Zoomvideo.",
                stations,
                depth
            ));
        }
    }

    pub fn autopilot_pause(&mut self, pause: bool) {
        let loc = self.loc.clone();
        if let Some(ap) = self.discover.autopilot.as_mut() {
            ap.paused = pause;
            if !pause {
                // weiter ab hier (auch wenn der Nutzer inzwischen selbst geflogen ist)
                ap.expected = loc;
                ap.phase = Phase::Settle { revisit: false };
                ap.no_gain = 0;
                ap.message = tr("weiter").into();
            } else {
                ap.message = tr("pausiert").into();
            }
        }
    }

    /// „Gefällt mir“: Merkmale der jetzigen Station merken (lenkt die Zielwahl).
    pub fn autopilot_like(&mut self) {
        let Some(ap) = self.discover.autopilot.as_mut() else { return };
        let f = match ap.flight.stations.last() {
            Some(s) => s.feats,
            None => return,
        };
        ap.liked.push(f);
        if ap.liked.len() > 8 {
            ap.liked.remove(0);
        }
        self.toasts.success(tr("Gefällt mir: Der Autopilot sucht jetzt mehr Stellen wie diese. (Speichern: Strg+B)"));
    }

    /// „Zurück“: zur vorigen Station, dieses Ziel sperren.
    pub fn autopilot_back(&mut self) {
        let [_, h] = self.explore_size();
        let Some(ap) = self.discover.autopilot.as_mut() else { return };
        let n = ap.flight.stations.len();
        if n < 2 {
            self.toasts.info(tr("Noch keine vorige Station."));
            return;
        }
        let cur = ap.flight.stations.pop().expect("n ≥ 2");
        ap.blocked.push(cur.loc);
        let prev = ap.flight.stations.last().expect("n ≥ 2").clone();
        ap.no_gain = 0;
        ap.best_recent = prev.score;
        ap.phase = Phase::Settle { revisit: true };
        ap.paused = false;
        ap.message = tr("zurück – anderes Ziel").into();
        let _ = h;
        self.ap_fly_jump(prev.loc);
    }

    /// Sprung (mit kurzer Animation) als Autopilot, ohne „eigene Bewegung“ auszulösen.
    fn ap_fly_jump(&mut self, loc: Location) {
        let from = self.view_loc().into_owned();
        let dz = loc.zoom_log2 - from.zoom_log2;
        self.jump_to(loc);
        if dz.abs() <= 16.0 && crate::view::same_content(&from, &self.loc) {
            let mut a = crate::anim::ZoomAnim::new(from);
            a.duration = Duration::from_millis(600);
            self.anim = Some(a);
        }
        let l = self.loc.clone();
        if let Some(ap) = self.discover.autopilot.as_mut() {
            ap.expected = l;
        }
    }

    /// Letzten Flug als Zoomvideo: Ende des Flugs als Ziel, Startzoom des Flugs als Start, dann den
    /// Video-Dialog öffnen (rechnet erst nach „Erstellen“).
    pub fn flight_to_video(&mut self) {
        let flight = self.discover.autopilot.as_ref().map(|a| a.flight.clone()).or_else(|| self.discover.last_flight.clone());
        let Some(f) = flight.filter(|f| !f.stations.is_empty()) else {
            self.toasts.info(tr("Es gibt noch keinen Autopilot-Flug. Starte ihn mit A."));
            return;
        };
        if let Some(ap) = self.discover.autopilot.as_mut() {
            ap.paused = true;
            ap.message = tr("pausiert (Video)").into();
        }
        let [_, h] = self.explore_size();
        let end = f.end().clone();
        if !same_spot(&self.loc, &end, h) {
            self.jump_to(end);
        }
        if let Some(ap) = self.discover.autopilot.as_mut() {
            ap.expected = self.loc.clone();
        }
        let ov = fz_video::overview_zoom(&self.loc) * std::f64::consts::LOG10_2;
        let start = f.start.zoom_log10().max(ov);
        self.video.opts.start = crate::video::StartChoice::Custom;
        self.video.opts.start_zoom_log10 = (start * 10.0).floor() / 10.0;
        self.open_video_dialog();
        self.toasts.info(trf!(
            "Der letzte Flug als Zoomvideo: von Zoom {} bis zu seinem Ende. Länge und Größe einstellen, dann erstellen.",
            theme::zoom_label(self.video.opts.start_zoom_log10)
        ));
    }

    /// Ein Schritt des Autopiloten (je Frame).
    pub fn step_autopilot(&mut self, ctx: &egui::Context) {
        let [w, h] = self.explore_size();
        let now = Instant::now();
        let view_ready = !self.is_computing()
            && self.last_done_gen == self.current_gen
            && self.anim.as_ref().is_none_or(|a| a.progress(now) >= 1.0);
        let Some(ap) = self.discover.autopilot.as_mut() else { return };
        ctx.request_repaint_after(Duration::from_millis(30));
        if ap.paused {
            return;
        }
        // Eigene Bewegung des Nutzers: pausieren
        let moved = !same_spot(&self.loc, &ap.expected, h);
        if moved {
            ap.paused = true;
            ap.message = tr("pausiert – du hast selbst bewegt (Weiter: ▶)").into();
            if let Phase::Planning { .. } = ap.phase {
                ap.phase = Phase::Settle { revisit: false };
            }
            return;
        }
        #[allow(clippy::large_enum_variant)]
        enum Next {
            Wait,
            Planned(Option<NavEvent>, Location),
            Fly,
            Settle(bool),
        }
        let next = match &mut ap.phase {
            Phase::Planning { handle, spiral, started, fallback } => {
                let mut res = None;
                while let Ok(ev) = handle.events.try_recv() {
                    match ev {
                        NavEvent::Progress(_) | NavEvent::Phase(_) | NavEvent::Feature(_) => {}
                        other => {
                            res = Some(other);
                            break;
                        }
                    }
                }
                let timeout = started.elapsed() > Duration::from_secs(if *spiral { 10 } else { 15 });
                if res.is_none() && !timeout { Next::Wait } else { Next::Planned(res, fallback.clone()) }
            }
            Phase::Flying { .. } if view_ready => Next::Fly,
            Phase::Settle { revisit } if view_ready => Next::Settle(*revisit),
            _ => Next::Wait,
        };
        match next {
            Next::Wait => {}
            Next::Planned(res, fb) => {
                let cur = self.loc.clone();
                let (to, label) = match res {
                    Some(NavEvent::Minibrot(t)) => self.ap_struct_choice(&t, &cur).unwrap_or((fb, tr("Hinein").into())),
                    Some(NavEvent::Spiral(t)) => {
                        let ap = self.discover.autopilot.as_mut().expect("Autopilot");
                        let mut l = t.location.clone();
                        l.zoom_log2 += ap.rng.range(1.0, 5.0) as f64;
                        let max_z = fz_core::navigate::zoom_log2_for_half_height(-(t.point.frac_bits as f64) + 40.0);
                        l.zoom_log2 = l.zoom_log2.min(max_z);
                        (l, tr("Spirale").to_string())
                    }
                    _ => (fb, tr("Hinein").into()),
                };
                self.ap_begin_flight(to, label);
            }
            Next::Fly => self.ap_flight_step(),
            Next::Settle(revisit) => {
                let Some(raw) = self.engine().last_raw() else { return };
                if raw.width != w || raw.height != h {
                    return;
                }
                self.ap_settle(&raw, revisit);
            }
        }
    }

    /// Bewerten, Station merken, Rückschritt oder nächstes Ziel.
    fn ap_settle(&mut self, raw: &fz_core::RawImage, revisit: bool) {
        let [w, h] = self.explore_size();
        let small = super::downsample_raw(raw, 640);
        let m = metrics::image_metrics(&small, 0.0);
        let tiles = metrics::tile_metrics(&small, super::TILES_X, super::TILES_Y);
        let precision = self.status.precision_limit;
        let loc = self.loc.clone();
        let Some(ap) = self.discover.autopilot.as_mut() else { return };
        let feats = Feats::of(&m);
        let score = m.score * ap.like_bonus(&feats);
        let label = match &ap.phase {
            Phase::Settle { .. } => ap.message.clone(),
            _ => String::new(),
        };
        if !revisit {
            let label = if ap.flight.stations.is_empty() { "Start".to_string() } else { label };
            ap.flight.stations.push(Station { loc: loc.clone(), score, label, feats });
            if ap.flight.stations.len() > 500 {
                ap.flight.stations.remove(0);
            }
        }
        // Rückschritt? (nicht an der ersten Station)
        let empty = m.interior > 0.9 || m.dimension.is_none_or(|d| !(1.1..=1.9).contains(&d)) || score < 0.03;
        if !revisit {
            if score > ap.best_recent * 1.02 {
                ap.best_recent = score;
                ap.no_gain = 0;
            } else {
                ap.no_gain += 1;
            }
        }
        let n = ap.flight.stations.len();
        if n > 1 && (empty || precision || ap.no_gain >= NO_GAIN_LIMIT) {
            let why = if precision {
                tr("Genauigkeitsgrenze")
            } else if m.interior > 0.9 {
                tr("fast nur Innenfläche")
            } else if empty {
                tr("leer oder Rauschen")
            } else {
                tr("drei Schritte ohne Gewinn")
            };
            // bester Ort der letzten fünf Stationen (ohne die jetzige)
            let lo = n.saturating_sub(6);
            let (bi, _) = ap.flight.stations[lo..n - 1]
                .iter()
                .enumerate()
                .fold((0usize, f32::MIN), |b, (i, s)| if s.score > b.1 { (i, s.score) } else { b });
            let back = lo + bi;
            let cur = ap.flight.stations.pop().expect("n > 1");
            ap.blocked.push(cur.loc);
            ap.flight.stations.truncate(back + 1);
            let target = ap.flight.stations[back].clone();
            ap.no_gain = 0;
            ap.best_recent = target.score;
            ap.phase = Phase::Settle { revisit: true };
            ap.message = trf!("zurück ({})", why);
            self.ap_fly_jump(target.loc);
            return;
        }
        // Nächstes Ziel
        ap.steps += 1;
        let structural = super::structure_availability(&loc).0;
        let adventure = ap.adventure;
        // Kachel nach Punktzahl × Ähnlichkeit × Neuheit (Temperatur nach Abenteuerlust)
        let scores: Vec<f32> = tiles.iter().map(metrics::tile_score).collect();
        let (nx, ny) = (super::TILES_X, super::TILES_Y);
        let (sw, sh) = (small.width as f64, small.height as f64);
        let mut weights: Vec<f64> = Vec::with_capacity(scores.len());
        let mut cands: Vec<Location> = Vec::with_capacity(scores.len());
        let dz = (ap.rng.range(2.0, 4.0) * (0.75 + 0.5 * adventure)) as f64;
        for (i, s) in scores.iter().enumerate() {
            let (tx, ty) = ((i % nx) as f64, (i / nx) as f64);
            let x = (tx + ap.rng.range(0.25, 0.75) as f64) * sw / nx as f64 * w as f64 / sw;
            let y = (ty + ap.rng.range(0.25, 0.75) as f64) * sh / ny as f64 * h as f64 / sh;
            let mut c = loc.clone();
            c.ensure_precision(h);
            c.center_on_pixel(x, y, w, h);
            c.zoom_log2 += dz;
            let mut wgt = (*s as f64).powf(2.5 - 1.5 * adventure as f64) * ap.like_bonus(&Feats::of_tile(&tiles[i])) as f64;
            if near_blocked(&ap.blocked, &c) {
                wgt *= 0.02;
            }
            weights.push(wgt);
            cands.push(c);
        }
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            // nichts Spannendes: zurück, falls möglich
            ap.no_gain = NO_GAIN_LIMIT;
            ap.phase = Phase::Settle { revisit: true };
            ap.message = tr("hier ist nichts – zurück").into();
            if n > 1 {
                let target = ap.flight.stations[n - 2].clone();
                let cur = ap.flight.stations.pop().expect("n > 1");
                ap.blocked.push(cur.loc);
                self.ap_fly_jump(target.loc);
            } else {
                ap.paused = true;
                ap.message = tr("hier gibt es nichts zu entdecken – zoome heraus oder wähle eine andere Stelle").into();
            }
            return;
        }
        let mut u = ap.rng.next_f32() as f64 * total;
        let mut k = 0;
        while k + 1 < weights.len() && u >= weights[k] {
            u -= weights[k];
            k += 1;
        }
        let zoom_target = cands.swap_remove(k);
        let factor = dz.exp2();
        // Formeln ohne Strukturwerkzeuge: manchmal gezielt zu einer Innenfläche (Mini-Kopie)
        if !structural && ap.rng.next_f32() < 0.35 {
            let isl: Vec<(f64, f64, f64, usize)> =
                super::vielfalt::islands(&small).into_iter().filter(|i| i.3 >= 2).collect();
            if !isl.is_empty() {
                let (x, y, ext, _) = isl[(ap.rng.next_u64() % isl.len() as u64) as usize];
                let mut c = loc.clone();
                c.ensure_precision(h);
                c.center_on_pixel(x * w as f64 / sw, y * h as f64 / sh, w, h);
                c.zoom_log2 += (0.3 * sh / ext.max(1.0)).clamp(2.0, 64.0).log2();
                if !near_blocked(&ap.blocked, &c) {
                    self.ap_begin_flight(c, tr("Zur Insel").into());
                    return;
                }
            }
        }
        // Strukturziel?
        if structural && ap.rng.next_f32() < ap.p_struct() {
            let (tx, ty) = ((k % nx) as f64 + 0.5, (k / nx) as f64 + 0.5);
            let (x, y) = (tx / nx as f64 * w as f64, ty / ny as f64 * h as f64);
            let spiral = ap.rng.next_f32() < 0.25;
            let req = if spiral { TargetRequest::SpiralAt { x, y } } else { TargetRequest::MinibrotAt { x, y, radius_frac: 0.06 } };
            let handle = self.engine().find_target(loc.clone(), w, h, req);
            let ap = self.discover.autopilot.as_mut().expect("Autopilot");
            ap.message = if spiral { tr("sucht ein Spiralzentrum").into() } else { tr("sucht eine Form").into() };
            ap.phase = Phase::Planning { handle, spiral, started: Instant::now(), fallback: zoom_target };
            return;
        }
        self.ap_begin_flight(zoom_target, trf!("Hinein ×{}", fz_i18n::dec(factor, 0)));
    }

    /// Ziel zu einem gefundenen Minibrot: Julia-Form, Formstufe oder Minibrot (nicht zu tief).
    fn ap_struct_choice(&mut self, t: &fz_engine::MinibrotTarget, cur: &Location) -> Option<(Location, String)> {
        let d = fz_core::hp::power_degree(cur.formula);
        let ap = self.discover.autopilot.as_mut()?;
        let mut opts: Vec<(TargetKind, Location, f32)> = Vec::new();
        let weight = |k: TargetKind| match k {
            TargetKind::JuliaForm => 0.35,
            TargetKind::Shape(1) => 0.25,
            TargetKind::Shape(_) => 0.12,
            TargetKind::Minibrot => 0.25,
            TargetKind::Spiral => 0.0,
        };
        for x in &t.targets {
            opts.push((x.kind, x.location.clone(), weight(x.kind)));
        }
        opts.push((TargetKind::Minibrot, t.location.clone(), weight(TargetKind::Minibrot)));
        opts.retain(|(_, l, _)| l.zoom_log2 > cur.zoom_log2 + 1.0 && l.zoom_log2 <= cur.zoom_log2 + MAX_STRUCT_JUMP_LOG2);
        opts.retain(|(_, l, _)| !near_blocked(&ap.blocked, l));
        if opts.is_empty() {
            return None;
        }
        let total: f32 = opts.iter().map(|o| o.2).sum();
        let mut u = ap.rng.next_f32() * total;
        let mut i = 0;
        while i + 1 < opts.len() && u >= opts[i].2 {
            u -= opts[i].2;
            i += 1;
        }
        let (k, mut l, _) = opts.swap_remove(i);
        l.max_iter = l.max_iter.max(cur.max_iter);
        Some((l, k.name_de(d)))
    }

    /// Flug zum Ziel beginnen (Teilschritte).
    fn ap_begin_flight(&mut self, to: Location, label: String) {
        let [_, h] = self.explore_size();
        let from = self.loc.clone();
        let Some(ap) = self.discover.autopilot.as_mut() else { return };
        // zu teure Referenz: nicht hin (wie ein leeres Ziel)
        if fz_engine::reference_estimate_seconds(&to, h) > MAX_REF_SECONDS {
            ap.blocked.push(to);
            ap.phase = Phase::Settle { revisit: true };
            ap.message = tr("Ziel wäre sehr teuer – anderes Ziel").into();
            return;
        }
        let dz = (to.zoom_log2 - from.zoom_log2).abs();
        let steps = (dz / STEP_LOG2).ceil().max(1.0) as u32;
        ap.message = label.clone();
        ap.phase = Phase::Flying { from, to, step: 0, steps, label };
        self.ap_flight_step();
    }

    /// Nächster Teilschritt des Flugs (Ansicht ist fertig).
    fn ap_flight_step(&mut self) {
        let [_, h] = self.explore_size();
        let render_s = (self.status.last_render_ms as f64 / 1000.0).clamp(0.35, 1.2);
        let view = self.view_loc().into_owned();
        let Some(ap) = self.discover.autopilot.as_mut() else { return };
        let Phase::Flying { from, to, step, steps, label } = &mut ap.phase else { return };
        if *step >= *steps {
            ap.message = label.clone();
            ap.phase = Phase::Settle { revisit: false };
            return;
        }
        *step += 1;
        let t = *step as f64 / *steps as f64;
        let mut next = path_point(from, to, t);
        next.ensure_precision(h);
        let keep_iter = self.loc.max_iter;
        if !self.settings.auto_iterations {
            next.max_iter = next.max_iter.max(keep_iter);
        }
        self.loc = next;
        self.loc.ensure_precision(h);
        self.last_loc_change = Instant::now();
        self.view_dirty = true;
        let mut a = crate::anim::ZoomAnim::new(view);
        a.duration = Duration::from_secs_f64(render_s);
        self.anim = Some(a);
        let l = self.loc.clone();
        if let Some(ap) = self.discover.autopilot.as_mut() {
            ap.expected = l;
        }
    }

    /// Bedienfeld des Autopiloten (oben in der Mitte des Bildes).
    pub fn autopilot_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(ap) = self.discover.autopilot.as_ref() else { return };
        let paused = ap.paused;
        let steps = ap.flight.stations.len();
        let msg = ap.message.clone();
        let mut adventure = ap.adventure;
        let liked = ap.liked.len();
        let (mut like, mut back, mut pause, mut stop, mut video) = (false, false, None, false, false);
        egui::Area::new(egui::Id::unique("autopilot"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(Pos2::new(rect.center().x, rect.top() + 36.0))
            .show(ctx, |ui| {
                let p = theme::pal(ui);
                egui::Frame::new()
                    .fill(p.panel.gamma_multiply(0.95))
                    .stroke(Stroke::new(1.0, p.accent.gamma_multiply(0.7)))
                    .corner_radius(CornerRadius::same(theme::RADIUS_BIG))
                    .inner_margin(Margin::symmetric(12, 8))
                    .shadow(egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(110) })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::AIRPLANE_IN_FLIGHT).size(20.0).color(p.accent));
                            ui.label(RichText::new(tr("Autopilot")).strong());
                            ui.label(
                                RichText::new(format!(
                                    "Station {steps} · Zoom {} · {msg}",
                                    theme::zoom_label(self.loc.zoom_log10())
                                ))
                                .color(p.text_weak),
                            );
                        });
                        ui.horizontal(|ui| {
                            let like_txt = if liked > 0 {
                                format!("{}  {} ({liked})", icon::HEART, tr("Gefällt mir"))
                            } else {
                                format!("{}  {}", icon::HEART, tr("Gefällt mir"))
                            };
                            if theme::button(ui, like_txt).on_hover_text(tr("Diese Stelle gefällt mir – der Autopilot sucht mehr Stellen wie diese (L)")).clicked() {
                                like = true;
                            }
                            if theme::button(ui, format!("{}  {}", icon::ARROW_BEND_UP_LEFT, tr("Zurück")))
                                .on_hover_text(tr("Nicht hierhin: zurück zur vorigen Station, dieses Ziel meiden (Rücktaste)"))
                                .clicked()
                            {
                                back = true;
                            }
                            let (glyph, text, tip) = if paused {
                                (icon::PLAY, trc("autopilot", "Weiter"), tr("Weiterfliegen ab der jetzigen Ansicht (Leertaste)"))
                            } else {
                                (icon::PAUSE, tr("Pause"), tr("Anhalten – in Ruhe ansehen (Leertaste)"))
                            };
                            if theme::button(ui, format!("{glyph}  {text}")).on_hover_text(tip).clicked() {
                                pause = Some(!paused);
                            }
                            if theme::button(ui, format!("{}  {}", icon::FILM_STRIP, tr("Als Video speichern")))
                                .on_hover_text(tr("Den bisherigen Flug als Zoomvideo: öffnet den Video-Dialog mit Start und Ende des Flugs"))
                                .clicked()
                            {
                                video = true;
                            }
                            if theme::button(ui, format!("{}  {}", icon::STOP, trc("anhalten", "Beenden")))
                                .on_hover_text(tr("Autopilot beenden (Esc, A)"))
                                .clicked()
                            {
                                stop = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("ruhig")).size(12.0).color(p.text_weak));
                            ui.add(egui::Slider::new(&mut adventure, 0.0..=1.0).show_value(false))
                                .on_hover_text(tr("Ruhig: kleine Schritte zu den besten Stellen. Abenteuerlich: größere Schritte, mehr Zufall, öfter Formen und Spiralen."));
                            ui.label(RichText::new(tr("abenteuerlich")).size(12.0).color(p.text_weak));
                        });
                    });
            });
        if let Some(ap) = self.discover.autopilot.as_mut() {
            ap.adventure = adventure;
        }
        if like {
            self.autopilot_like();
        }
        if back {
            self.autopilot_back();
        }
        if let Some(p) = pause {
            self.autopilot_pause(p);
        }
        if video {
            self.flight_to_video();
        }
        if stop {
            self.stop_autopilot();
        }
    }

    /// Stand des Autopiloten als Text (Automatik).
    pub fn autopilot_status_text(&self) -> String {
        match &self.discover.autopilot {
            Some(ap) => format!(
                "Autopilot: {} · {} Stationen · Zoom 2^{:.1} · {} · Werte {:?}",
                if ap.paused { "pausiert" } else { "fliegt" },
                ap.flight.stations.len(),
                self.loc.zoom_log2,
                ap.message,
                ap.flight.stations.iter().rev().take(5).map(|s| format!("{} {:.3}", s.label, s.score)).collect::<Vec<_>>()
            ),
            None => match &self.discover.last_flight {
                Some(f) => format!("Autopilot aus; letzter Flug {} Stationen, {:.1} Dekaden", f.stations.len(), f.depth_dec()),
                None => "Autopilot aus".into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    #[test]
    fn path_runs_from_start_to_target() {
        let a = Location::from_decimal(FormulaId::Mandelbrot, "-0.75", "0.1", 4.0).unwrap();
        let b = Location::from_decimal(FormulaId::Mandelbrot, "-0.7436", "0.1318", 16.0).unwrap();
        let p0 = path_point(&a, &b, 0.0);
        assert!((p0.zoom_log2 - 4.0).abs() < 1e-12 && same_spot(&p0, &a, 720));
        assert!(same_spot(&path_point(&a, &b, 1.0), &b, 720));
        let mid = path_point(&a, &b, 0.5);
        assert!((mid.zoom_log2 - 10.0).abs() < 1e-12);
        // Der Zielpunkt liegt in jedem Zwischenbild näher an der Mitte (in Bildhöhen gemessen)
        let mut prev = f64::INFINITY;
        for i in 0..=8 {
            let p = path_point(&a, &b, i as f64 / 8.0);
            let d = crate::view::center_delta(&b, &p).log2_abs() - fz_core::navigate::half_height_log2(p.zoom_log2);
            assert!(d <= prev + 1e-9, "{i}: {d} > {prev}");
            prev = d;
        }
    }

    #[test]
    fn blocked_areas_and_likes() {
        let a = Location::from_decimal(FormulaId::Mandelbrot, "-0.75", "0.1", 20.0).unwrap();
        let mut near = a.clone();
        near.zoom_log2 += 1.0;
        let far = Location::from_decimal(FormulaId::Mandelbrot, "-0.70", "0.1", 20.0).unwrap();
        assert!(near_blocked(std::slice::from_ref(&a), &near));
        assert!(!near_blocked(std::slice::from_ref(&a), &far));
        let mut ap = Autopilot::new(a, 1);
        let f = Feats { symmetry: 0.8, dimension: 0.4, interior: 0.1, entropy: 0.6 };
        assert!((ap.like_bonus(&f) - 1.0).abs() < 1e-6);
        let p0 = ap.p_struct();
        ap.liked.push(f);
        assert!(ap.like_bonus(&f) > 2.4);
        assert!(ap.like_bonus(&Feats { dimension: 1.0, interior: 0.9, entropy: 0.0, symmetry: 0.0 }) < 1.1);
        assert!(ap.p_struct() > p0, "symmetrische Vorliebe → mehr Strukturziele");
    }
}
