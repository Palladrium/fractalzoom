//! „Entdecken“ (V1 + Entdecken V2, P7): Werkzeuge zum Finden schöner Stellen, für Laien zuerst.
//!
//! - **Vorschläge in der Nähe** (V1, E): Kacheln des Bildes nach den Maßen aus [`metrics`] bewerten,
//!   räumlich getrennte Vorschläge mit etwas Zufall.
//! - **Minibrot mit Zielwahl** (M): Die Suche liefert jetzt drei Bildkarten „Julia-Form · Form
//!   verdoppeln · Minibrot“ (Halbierungsregel, `fz_core::navigate`) statt sofort zu fliegen.
//! - **Was ist hier?** (I): Strukturfinder (`fz_engine::Engine::find_structures`) markiert Minibrots und
//!   Spiralzentren im Bild; ein Klick auf eine Markierung fliegt hin bzw. öffnet die Zielwahl.
//! - **Form verdoppeln** (F): Klick in eine Form → Minibrot nahe dem Klick → Sofort-Vorschau aus dem
//!   vorhandenen Bild (Inflection-Abbildung) → „Los“.
//! - **Spirale** (S): zum nächsten Spiralzentrum; **Spiralflug** (Umschalt+S): endloser Zoom mit
//!   Mitdrehen um `arg D / log2|D|` je Verdopplung.
//! - **Live-Hinweis**: Plakette „Minibrot in der Nähe“ aus der Referenzwahl der Ansicht.
//! - **Interessant-Karte** (H): Wärmefarben über spannenden Kacheln.
//!
//! Welle 2:
//! - **Vielfalt-Galerie** (G, [`vielfalt`], [`vielfalt_ui`]): MAP-Elites über Strukturtyp, Symmetrie,
//!   Feinheit und Tiefe, Galerie mit Karten; „Meine Fundorte“ per Stern.
//! - **Autopilot** (A, [`autopilot`]): geführter Flug mit „Gefällt mir“, „Zurück“, Pause; der letzte
//!   Flug geht auf Wunsch als Zoomvideo an den Video-Dialog.
//! - **Symmetrie aufbauen** (B, [`morph`]): Julia-Morphing Stufe für Stufe mit Vorschlagskarten oder
//!   n Schritte automatisch.
//! - **Vorschau mit Umgebungsbild** ([`preview`]): keine dunklen Ecken mehr bei „Form verdoppeln“.
//!
//! Zeichnen: [`ui`]. Entwurf: `docs/entwurf/entdecken-v2.md`; Bedienung: `docs/benutzung.md` §7.

pub mod autopilot;
pub mod metrics;
pub mod morph;
pub mod preview;
pub mod ui;
pub mod vielfalt;
pub mod vielfalt_ui;

use std::time::{Duration, Instant};

use fz_core::RawImage;
use fz_core::navigate::TargetKind;
use fz_core::structure::{Feature, FeatureKind};
use fz_engine::{MinibrotTarget, NavEvent, NavHandle, SpiralTarget, TargetRequest};
use fz_i18n::{tr, trf};

use crate::app::App;

/// Ein Vorschlag: Bildpunkt (Pixel der Ansicht) und Zoomfaktor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub zoom_factor: f64,
    pub score: f32,
}

const TILES_X: usize = 16;
const TILES_Y: usize = 9;

/// Punktzahl je Kachel (Zeilen zuerst), 0 = uninteressant (Maße und Gewichte: [`metrics`]).
pub fn tile_scores(raw: &RawImage) -> Vec<f32> {
    metrics::tile_metrics(raw, TILES_X, TILES_Y).iter().map(metrics::tile_score).collect()
}

/// Bis zu `count` räumlich getrennte Vorschläge, beste zuerst. `seed` streut die Auswahl.
pub fn suggestions(raw: &RawImage, count: usize, seed: u64) -> Vec<Spot> {
    let scores = tile_scores(raw);
    let mut rng = fz_color::presets::SplitMix::new(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0xD15C_0FE2);
    // Zufälliges Zittern der Punktzahlen (±20 %) für Abwechslung
    let mut order: Vec<(usize, f32)> =
        scores.iter().enumerate().map(|(i, &s)| (i, s * rng.range(0.8, 1.2))).filter(|(_, s)| *s > 0.0).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut chosen: Vec<usize> = Vec::new();
    for (i, _) in &order {
        if chosen.len() >= count {
            break;
        }
        let (tx, ty) = (i % TILES_X, i / TILES_X);
        let far = chosen.iter().all(|&j| {
            let (jx, jy) = (j % TILES_X, j / TILES_X);
            tx.abs_diff(jx) > 1 || ty.abs_diff(jy) > 1
        });
        if far {
            chosen.push(*i);
        }
    }
    let (w, h) = (raw.width as f32, raw.height as f32);
    chosen
        .into_iter()
        .map(|i| {
            let (tx, ty) = ((i % TILES_X) as f32, (i / TILES_X) as f32);
            let x = (tx + rng.range(0.3, 0.7)) * w / TILES_X as f32;
            let y = (ty + rng.range(0.3, 0.7)) * h / TILES_Y as f32;
            let zoom_factor = [4.0, 6.0, 8.0, 12.0][(rng.next_u64() % 4) as usize];
            Spot { x, y, zoom_factor, score: scores[i] }
        })
        .collect()
}

/// Verkleinert ein Rohbild (jeder k-te Bildpunkt), damit die Maße auch bei 4K schnell bleiben.
pub fn downsample_raw(raw: &RawImage, max_w: u32) -> std::borrow::Cow<'_, RawImage> {
    if raw.width <= max_w {
        return std::borrow::Cow::Borrowed(raw);
    }
    let k = raw.width.div_ceil(max_w);
    let (w, h) = (raw.width / k, raw.height / k);
    let mut out = RawImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            out.pixels[(y * w + x) as usize] = raw.pixels[((y * k) * raw.width + x * k) as usize];
        }
    }
    std::borrow::Cow::Owned(out)
}

// ------------------------------------------------------------------------------------------------
// „Zum nächsten Minibrot“ (Engine: Periodensuche + Newton, siehe `fz_engine::Engine::find_minibrot`)

/// Eine laufende Minibrot-Suche. Verwerfen bricht sie ab.
pub struct MinibrotSearch {
    pub handle: fz_engine::MinibrotHandle,
    /// Fortschritt in `[0, 1)` (nie rückwärts).
    pub progress: f32,
    pub started: Instant,
    /// Zoom der Ansicht beim Start (für den Aufgaben-Kasten).
    pub from_zoom_log10: f64,
    /// Was die Engine gerade rechnet.
    pub phase: String,
}

impl MinibrotSearch {
    /// Phase für die Anzeige.
    pub fn phase_text(&self) -> String {
        if self.phase.is_empty() { tr("Suche startet").to_string() } else { self.phase.clone() }
    }
}

/// Geht „Zum nächsten Minibrot“ für diesen Ort? (Mandelbrot/Multibrot, ohne Julia-Modus)
pub fn minibrot_possible(loc: &fz_core::Location) -> bool {
    minibrot_availability(loc).0
}

/// Wie [`minibrot_possible`], mit Begründung für den Tooltip, wenn es nicht geht.
pub fn minibrot_availability(loc: &fz_core::Location) -> (bool, &'static str) {
    if loc.julia.is_some() {
        return (false, tr("Im Julia-Modus gibt es keine Minibrots. Verlasse den Julia-Modus (J)."));
    }
    if !fz_core::render::supports_de(loc.formula) {
        return (
            false,
            tr("Minibrots (kleine Kopien des Apfelmännchens) sucht Fractalzoom nur bei Mandelbrot und Multibrot."),
        );
    }
    (true, tr("Sucht das nächste Minibrot nahe der Bildmitte und zeigt drei Ziele zur Wahl (Taste M)"))
}

/// Gehen die Struktur-Werkzeuge (Was ist hier?, Form verdoppeln, Spirale) für diesen Ort?
pub fn structure_availability(loc: &fz_core::Location) -> (bool, &'static str) {
    if loc.julia.is_some() {
        return (false, tr("Im Julia-Modus gibt es dieses Werkzeug nicht. Verlasse den Julia-Modus (J)."));
    }
    if !fz_core::hp::is_power_formula(loc.formula) {
        return (false, tr("Dieses Werkzeug gibt es bisher nur bei Mandelbrot und Multibrot."));
    }
    (true, "")
}

// ------------------------------------------------------------------------------------------------
// Zustand der Entdecken-Werkzeuge

/// Zielwahl mit Bildkarten (nach „Minibrot“, nach einem Klick auf eine Minibrot-Markierung oder aus
/// dem Live-Hinweis).
pub struct TargetChooser {
    pub target: MinibrotTarget,
    /// Schlüssel der Vorschaubilder.
    pub key: u64,
}

/// „Was ist hier?“: Suche und Funde für die Ansicht `view`.
pub struct StructureScan {
    pub handle: Option<NavHandle>,
    pub view: fz_core::Location,
    pub features: Vec<Feature>,
    pub progress: f32,
    pub phase: String,
    pub started: Instant,
    /// Beste Drehsymmetrie des Bildes (Ordnung, Wert) beim Start.
    pub symmetry: Option<(u32, f32)>,
    /// Gesamtwert des Bildes (Maße aus [`metrics`]) beim Start.
    pub score: Option<f32>,
}

/// Wofür eine Zielberechnung läuft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetPurpose {
    /// „Form verdoppeln“ nach einem Klick.
    Double,
    /// „Zum Spiralzentrum“.
    Spiral,
    /// Zielwahl zu einem bekannten Kern (Live-Hinweis).
    Chooser,
}

/// Eine laufende Zielberechnung.
pub struct TargetJob {
    pub handle: NavHandle,
    pub purpose: TargetPurpose,
    pub progress: f32,
    pub phase: String,
    pub started: Instant,
}

/// Sofort-Vorschau von „Form verdoppeln“.
pub struct DoublingPreview {
    /// Klickpunkt (Bildpixel der Ansicht).
    pub click: (f64, f64),
    /// Rohbild und Ort, aus denen die Vorschau entsteht (Ansicht beim Klick).
    pub raw: std::sync::Arc<RawImage>,
    pub raw_loc: fz_core::Location,
    /// Gefärbtes Bild und Umgebungsbild (Welle 2: Ecken aus einem kleinen Bild weiter draußen).
    pub src: Option<preview::PreviewSource>,
    /// Bildauftrag für das Umgebungsbild.
    pub context_job: Option<fz_engine::JobHandle>,
    /// Ergebnis der Suche.
    pub target: Option<MinibrotTarget>,
    /// Gewählte Stufe (1 = doppelt, 2 = vierfach, 3 = achtfach).
    pub k: u32,
    /// Vorschaubild zur Stufe `k`.
    pub texture: Option<(u32, eframe::egui::TextureHandle)>,
    pub error: Option<String>,
}

/// Endloser Zoom auf ein Spiralzentrum mit Mitdrehen.
#[derive(Clone, Debug)]
pub struct SpiralFlight {
    pub target: SpiralTarget,
    /// Zoom-Verdopplungen je Sekunde.
    pub speed: f64,
    pub last: Instant,
}

/// Live-Hinweis „Minibrot in der Nähe“.
#[derive(Clone, Debug)]
pub struct LiveHint {
    pub finding: fz_engine::ViewFinding,
    pub text: String,
}

/// Interessant-Karte einer fertigen Ansicht.
pub struct HeatMap {
    pub view_generation: u64,
    pub loc: fz_core::Location,
    pub nx: usize,
    pub ny: usize,
    pub values: Vec<f32>,
}

/// Eine Station auf dem Weg (Tiefenleiste).
#[derive(Clone, Debug)]
pub struct PathMark {
    pub zoom_log2: f64,
    pub label: String,
    pub loc: fz_core::Location,
}

/// Zustand aller Entdecken-Werkzeuge (ein Feld in [`App`]).
#[derive(Default)]
pub struct DiscoverState {
    pub chooser: Option<TargetChooser>,
    pub structures: Option<StructureScan>,
    pub target_job: Option<TargetJob>,
    pub doubling: Option<DoublingPreview>,
    pub flight: Option<SpiralFlight>,
    /// Zuletzt angeflogenes Spiralzentrum (für „Spiralflug“).
    pub last_spiral: Option<SpiralTarget>,
    pub hint: Option<LiveHint>,
    /// Ansicht, für die der Hinweis weggeklickt wurde.
    pub hint_dismissed: Option<u64>,
    pub heat: Option<HeatMap>,
    /// Weg der angeflogenen Strukturen (Tiefenleiste).
    pub path: Vec<PathMark>,
    /// Automatik: Ziel, das nach der nächsten Minibrot-Suche sofort gewählt wird (wie V1: Minibrot).
    pub auto_choose: Option<TargetKind>,
    next_key: u64,
    /// Vielfalt-Galerie (Welle 2).
    pub gallery: vielfalt_ui::GalleryState,
    /// Autopilot (Welle 2) und der zuletzt beendete Flug (für „Als Video speichern“).
    pub autopilot: Option<autopilot::Autopilot>,
    pub last_flight: Option<autopilot::Flight>,
    /// „Symmetrie aufbauen“ (Welle 2).
    pub morph: Option<morph::MorphSession>,
}

impl DiscoverState {
    /// Läuft gerade eine Berechnung (für „warten“ in der Automatik und das Neuzeichnen)? Galerie und
    /// Autopilot zählen nicht (sie laufen dauerhaft im Hintergrund), die Vorschlagssuche von
    /// „Symmetrie aufbauen“ schon.
    pub fn busy(&self) -> bool {
        self.structures.as_ref().is_some_and(|s| s.handle.is_some())
            || self.target_job.is_some()
            || self.morph.as_ref().is_some_and(|m| m.searching())
    }
}

/// Höchstgeschwindigkeit des Spiralflugs (Zoom-Verdopplungen je Sekunde).
pub const FLIGHT_SPEED: f64 = 0.6;
/// Kacheln der Interessant-Karte.
pub const HEAT_TILES: (usize, usize) = (32, 18);

impl App {
    // --------------------------------------------------------------------------------------------
    // Minibrot mit Zielwahl

    /// Startet die Suche nach dem nächsten Minibrot nahe der Bildmitte.
    pub fn start_minibrot(&mut self) {
        if self.minibrot.is_some() {
            return;
        }
        let (ok, why) = minibrot_availability(&self.loc);
        if !ok {
            self.discover.auto_choose = None;
            self.toasts.info(why);
            return;
        }
        let [w, h] = self.explore_size();
        let handle = self.engine().find_minibrot(self.loc.clone(), w, h);
        self.minibrot = Some(MinibrotSearch {
            handle,
            progress: 0.0,
            started: Instant::now(),
            from_zoom_log10: self.loc.zoom_log10(),
            phase: String::new(),
        });
    }

    /// Bricht die laufende Minibrot-Suche ab (Verwerfen des Griffs bricht ab).
    pub fn cancel_minibrot(&mut self) {
        self.discover.auto_choose = None;
        if self.minibrot.take().is_some() {
            self.toasts.info(tr("Minibrot-Suche abgebrochen."));
        }
    }

    /// Ergebnis der Minibrot-Suche abholen (einmal pro Frame): Zielwahl öffnen oder Hinweis.
    pub fn poll_minibrot(&mut self) {
        let Some(s) = self.minibrot.as_mut() else { return };
        let mut result = None;
        while let Ok(ev) = s.handle.events.try_recv() {
            match ev {
                fz_engine::MinibrotEvent::Progress(p) => s.progress = s.progress.max(p),
                fz_engine::MinibrotEvent::Phase(t) => s.phase = t,
                other => {
                    result = Some(other);
                    break;
                }
            }
        }
        let Some(ev) = result else { return };
        self.minibrot = None;
        match ev {
            fz_engine::MinibrotEvent::Found(t) => self.open_chooser(*t),
            fz_engine::MinibrotEvent::Failed(e) => {
                self.discover.auto_choose = None;
                self.toasts.info(e)
            }
            fz_engine::MinibrotEvent::Cancelled
            | fz_engine::MinibrotEvent::Progress(_)
            | fz_engine::MinibrotEvent::Phase(_) => {}
        }
    }

    /// Zielwahl mit Bildkarten öffnen.
    pub fn open_chooser(&mut self, t: MinibrotTarget) {
        self.suggestions = None;
        self.thumbs.forget_prefix("ziel:");
        self.discover.next_key += 1;
        let key = self.discover.next_key;
        self.discover.chooser = Some(TargetChooser { target: t, key });
        if let Some(k) = self.discover.auto_choose.take() {
            self.choose_target(k);
        }
    }

    /// Zielwahl schließen.
    pub fn close_chooser(&mut self) {
        if self.discover.chooser.take().is_some() {
            self.thumbs.forget_prefix("ziel:");
        }
    }

    /// Ziel einer offenen Zielwahl anfliegen.
    pub fn choose_target(&mut self, kind: TargetKind) {
        let Some(c) = self.discover.chooser.take() else { return };
        self.thumbs.forget_prefix("ziel:");
        let t = &c.target;
        // Fehlt die Julia-Form (flacher als die Ansicht), gilt die nächste tiefere Stufe (Welle 2)
        let kind = if kind == TargetKind::JuliaForm && !t.targets.iter().any(|x| x.kind == kind) {
            let kinds: Vec<TargetKind> = t.targets.iter().map(|x| x.kind).chain(std::iter::once(TargetKind::Minibrot)).collect();
            fz_core::navigate::main_targets(&kinds).first().copied().unwrap_or(TargetKind::Minibrot)
        } else {
            kind
        };
        let loc = match kind {
            TargetKind::Minibrot => Some(t.location.clone()),
            k => t.targets.iter().find(|x| x.kind == k).map(|x| x.location.clone()),
        };
        let Some(loc) = loc else { return };
        let d = fz_core::hp::power_degree(loc.formula);
        let name = kind.name_de(d);
        self.fly_to(loc, &name);
        let msg = match kind {
            TargetKind::Minibrot => trf!(
                "Minibrot der Periode {} (Zoom {}).",
                theme_thousands(t.period),
                crate::theme::zoom_label(self.loc.zoom_log10())
            ),
            TargetKind::JuliaForm => tr("Julia-Form: die Form um das Minibrot, zweifach.").to_string(),
            TargetKind::Shape(k) => trf!("{}: Was du gesehen hast, erscheint jetzt {}-fach.", name, d.pow(k)),
            TargetKind::Spiral => name.clone(),
        };
        self.toasts.success(msg);
    }

    /// Fliegt zu einem Ort (kurze Animation, wenn möglich) und merkt die Station für die Tiefenleiste.
    pub fn fly_to(&mut self, loc: fz_core::Location, label: &str) {
        let from = self.view_loc().into_owned();
        let dz = loc.zoom_log2 - from.zoom_log2;
        let max_iter = loc.max_iter;
        self.discover.path.push(PathMark { zoom_log2: loc.zoom_log2, label: label.to_string(), loc: loc.clone() });
        if self.discover.path.len() > 64 {
            self.discover.path.remove(0);
        }
        self.jump_to(loc);
        if !self.settings.auto_iterations {
            self.loc.max_iter = self.loc.max_iter.max(max_iter);
        }
        if dz.abs() <= 16.0 && crate::view::same_content(&from, &self.loc) {
            self.anim = Some(crate::anim::ZoomAnim::new(from));
        }
    }

    // --------------------------------------------------------------------------------------------
    // „Was ist hier?“

    /// Startet den Strukturfinder für die aktuelle Ansicht.
    pub fn start_structures(&mut self) {
        let (ok, why) = structure_availability(&self.loc);
        if !ok {
            self.toasts.info(why);
            return;
        }
        let [w, h] = self.explore_size();
        let handle = self.engine().find_structures(self.loc.clone(), w, h);
        let m = self.engine().last_raw().map(|r| metrics::image_metrics(&downsample_raw(&r, 640), 0.0));
        let (symmetry, score) = (m.map(|m| m.symmetry), m.map(|m| m.score));
        self.discover.structures = Some(StructureScan {
            handle: Some(handle),
            view: self.loc.clone(),
            features: Vec::new(),
            progress: 0.0,
            phase: String::new(),
            started: Instant::now(),
            symmetry,
            score,
        });
    }

    /// Strukturfinder abbrechen bzw. Markierungen entfernen.
    pub fn close_structures(&mut self) {
        self.discover.structures = None;
    }

    /// „Was ist hier?“ umschalten (Taste I, Menü).
    pub fn toggle_structures(&mut self) {
        if self.discover.structures.is_some() {
            self.close_structures();
        } else {
            self.start_structures();
        }
    }

    /// Klick auf eine Markierung: Minibrot → Zielwahl, Spirale → hinfliegen.
    pub fn open_feature(&mut self, f: &Feature) {
        let view = self.discover.structures.as_ref().map(|s| s.view.clone()).unwrap_or_else(|| self.loc.clone());
        let [_, h] = self.explore_size();
        match f.kind {
            FeatureKind::Minibrot => {
                let Some(size) = f.size else { return };
                let d = fz_core::hp::power_degree(view.formula);
                let mut base = view.clone();
                base.max_iter = view.max_iter.max((f.period as u64).saturating_mul(20)).min(100_000_000);
                let targets: Vec<fz_engine::NavTarget> = f
                    .targets
                    .iter()
                    .map(|t| fz_engine::NavTarget {
                        kind: t.kind,
                        symmetry: t.kind.symmetry(d),
                        location: fz_core::navigate::target_location(&base, &f.point, size, d, t, h),
                    })
                    .collect();
                let mini = targets.iter().find(|t| t.kind == TargetKind::Minibrot).map(|t| t.location.clone());
                let Some(location) = mini else { return };
                self.open_chooser(MinibrotTarget {
                    location,
                    period: f.period,
                    size_log2: size.log2,
                    nucleus: f.point.clone(),
                    size,
                    atom_log2: f.atom_log2,
                    targets,
                });
            }
            FeatureKind::Spiral => {
                let Some(sp) = f.multiplier else { return };
                let zoom = f.targets.first().map(|t| t.zoom_log2).unwrap_or(view.zoom_log2 + 3.0);
                let mut l = fz_core::structure::spiral_location(&view, &f.point, zoom, h);
                l.max_iter = view.max_iter;
                let t = SpiralTarget { location: l.clone(), point: f.point.clone(), preperiod: f.preperiod, period: f.period, spiral: sp };
                self.arrive_at_spiral(t);
            }
        }
    }

    // --------------------------------------------------------------------------------------------
    // „Form verdoppeln“ und „Spirale“

    /// Werkzeug „Form verdoppeln“: Der nächste Klick ins Bild wählt die Form.
    pub fn start_double_pick(&mut self) {
        let (ok, why) = structure_availability(&self.loc);
        if !ok {
            self.toasts.info(why);
            return;
        }
        self.canvas.mode = crate::app::CanvasMode::PickDouble;
        self.discover.doubling = None;
        self.toasts.info(tr("Klicke auf eine Stelle der Form, die du verdoppeln willst (Esc bricht ab)."));
    }

    /// Klick bei „Form verdoppeln“: Minibrot nahe dem Klick suchen, Vorschau vorbereiten.
    pub fn double_at(&mut self, px: f64, py: f64) {
        self.canvas.mode = crate::app::CanvasMode::Normal;
        let Some(raw) = self.engine().last_raw() else {
            self.toasts.info(tr("Einen Moment – das Bild wird noch berechnet."));
            return;
        };
        let Some(raw_loc) = self.loc_of_gen(self.last_done_gen).cloned() else { return };
        // Klick in Pixeln des fertigen Bildes (gleiche Größe wie die Ansicht)
        let handle = self.engine().find_target(
            raw_loc.clone(),
            raw.width,
            raw.height,
            TargetRequest::MinibrotAt { x: px, y: py, radius_frac: 0.05 },
        );
        self.discover.target_job = Some(TargetJob {
            handle,
            purpose: TargetPurpose::Double,
            progress: 0.0,
            phase: String::new(),
            started: Instant::now(),
        });
        // Umgebungsbild für die Ecken der Vorschau (klein, im Hintergrund)
        let context_job = self.engine().submit_image_ext(
            preview::context_job(&raw_loc, &self.coloring),
            fz_engine::ImageJobOptions { raw_only: true, ..Default::default() },
        );
        self.discover.doubling = Some(DoublingPreview {
            click: (px, py),
            raw,
            raw_loc,
            src: None,
            context_job: Some(context_job),
            target: None,
            k: 1,
            texture: None,
            error: None,
        });
        self.suggestions = None;
        self.close_chooser();
    }

    /// „Form verdoppeln“ ausführen (Stufe `k` der Vorschau).
    pub fn double_go(&mut self) {
        let Some(d) = self.discover.doubling.take() else { return };
        let Some(t) = d.target else { return };
        let kind = TargetKind::Shape(d.k);
        let loc = t.targets.iter().find(|x| x.kind == kind).map(|x| x.location.clone());
        match loc {
            Some(l) => {
                let deg = fz_core::hp::power_degree(l.formula);
                self.fly_to(l, &kind.name_de(deg));
                self.toasts.success(trf!(
                    "{}: Die Form erscheint jetzt {}-fach. Klicke in einen anderen Arm, um weiter zu verdoppeln (F).",
                    kind.name_de(deg),
                    deg.pow(d.k)
                ));
            }
            None => self.toasts.info(tr("Hier ist man schon tiefer als die Form – wähle „Minibrot“ (M).")),
        }
    }

    /// Stufe der Vorschau wechseln (1 = doppelt, 2 = vierfach, 3 = achtfach).
    pub fn set_double_stage(&mut self, k: u32) {
        if let Some(d) = self.discover.doubling.as_mut()
            && d.k != k
        {
            d.k = k.clamp(1, fz_core::navigate::MAX_STAGE);
            d.texture = None;
        }
    }

    /// „Zum Spiralzentrum“ nahe der Bildmitte.
    pub fn start_spiral(&mut self) {
        let (ok, why) = structure_availability(&self.loc);
        if !ok {
            self.toasts.info(why);
            return;
        }
        if self.discover.target_job.as_ref().is_some_and(|j| j.purpose == TargetPurpose::Spiral) {
            return;
        }
        let [w, h] = self.explore_size();
        let handle = self.engine().find_target(
            self.loc.clone(),
            w,
            h,
            TargetRequest::SpiralAt { x: w as f64 / 2.0, y: h as f64 / 2.0 },
        );
        self.discover.target_job = Some(TargetJob {
            handle,
            purpose: TargetPurpose::Spiral,
            progress: 0.0,
            phase: String::new(),
            started: Instant::now(),
        });
    }

    fn arrive_at_spiral(&mut self, t: SpiralTarget) {
        self.fly_to(t.location.clone(), tr("Spiralzentrum"));
        let deg = t.spiral.degrees_per_zoom10().abs();
        self.toasts.success(trf!(
            "Spiralzentrum gefunden: Beim Hineinzoomen dreht sich das Bild um {}° je Zoom × 10. Spiralflug: Umschalt+S.",
            fz_i18n::dec(deg, 0)
        ));
        self.discover.last_spiral = Some(t);
    }

    /// Spiralflug an/aus (endloser Zoom auf das zuletzt gefundene Spiralzentrum).
    pub fn toggle_spiral_flight(&mut self) {
        if self.discover.flight.take().is_some() {
            return;
        }
        let Some(t) = self.discover.last_spiral.clone() else {
            self.toasts.info(tr("Erst ein Spiralzentrum suchen (Taste S), dann startet hier der Spiralflug."));
            return;
        };
        // Zur Spirale zurück, falls man weggeflogen ist
        let [_, h] = self.explore_size();
        let off = t.point.offset_from(&self.loc).log2_abs();
        if !crate::view::same_content(&t.location, &self.loc) || off > self.loc.spacing(h).log2_abs() {
            let mut l = t.location.clone();
            l.zoom_log2 = self.loc.zoom_log2.max(t.location.zoom_log2 - 3.0);
            l.rotation_deg = self.loc.rotation_deg;
            let bits = t.point.frac_bits.max(l.frac_bits);
            let p = t.point.with_frac_bits(bits);
            l.center_re = p.re;
            l.center_im = p.im;
            l.frac_bits = bits;
            self.jump_to(l);
        }
        self.discover.flight = Some(SpiralFlight { target: t, speed: FLIGHT_SPEED, last: Instant::now() });
        self.toasts.info(tr("Spiralflug: endloser Zoom mit Mitdrehen. Esc oder eine Bewegung beendet ihn."));
    }

    /// Ein Schritt des Spiralflugs (je Frame).
    ///
    /// Im Takt der Rechnung: Ein neuer Schritt beginnt erst, wenn die Ansicht fertig ist und die
    /// Animation des vorigen Schritts steht. Die Animation läuft etwa so lange, wie die Ansicht zuletzt
    /// zum Rechnen brauchte; so zeigt die Anzeige immer ein scharfes Bild, das sich weich vergrößert
    /// und dreht (sonst sähe man bei jedem Bild nur die grobe Vorschau).
    fn step_flight(&mut self) {
        let [_, h] = self.explore_size();
        let now = Instant::now();
        if self.discover.flight.is_none()
            || self.is_computing()
            || self.anim.as_ref().is_some_and(|a| a.progress(now) < 1.0)
        {
            return;
        }
        let render_s = (self.status.last_render_ms as f64 / 1000.0).clamp(0.25, 1.5);
        let from = self.view_loc().into_owned();
        let Some(f) = self.discover.flight.as_mut() else { return };
        f.last = now;
        // Fast parabolische Zentren (|D| nahe 1, z. B. die großen Spiralen in der Tiefe) drehen je
        // Zoomschritt sehr weit: dann kleinere Schritte, höchstens 90° Drehung je Schritt (Welle 2)
        let per_doubling = f.target.spiral.turn_per_zoom_doubling().abs().max(1e-9);
        let dz = (f.speed * render_s).clamp(0.1, 0.8).min(std::f64::consts::FRAC_PI_2 / per_doubling);
        let turn = -f.target.spiral.turn_per_zoom_doubling() * dz;
        // Ende der berechneten Genauigkeit des Punkts
        if fz_core::location::bits_for_zoom(self.loc.zoom_log2 + dz, h) + 16 > f.target.point.frac_bits {
            self.discover.flight = None;
            self.toasts.info(tr("Spiralflug beendet: Hier endet die berechnete Genauigkeit des Spiralzentrums."));
            return;
        }
        self.loc.zoom_log2 += dz;
        self.loc.rotation_deg = (self.loc.rotation_deg + turn.to_degrees()).rem_euclid(360.0);
        self.loc.ensure_precision(h);
        self.last_loc_change = now;
        self.view_dirty = true;
        let mut a = crate::anim::ZoomAnim::new(from);
        a.duration = Duration::from_secs_f64(render_s);
        self.anim = Some(a);
    }

    // --------------------------------------------------------------------------------------------
    // Abfragen je Frame

    /// Ergebnisse der Entdecken-Jobs abholen, Live-Hinweis, Interessant-Karte, Spiralflug (je Frame).
    pub fn poll_discover(&mut self, ctx: &eframe::egui::Context) {
        // Strukturfinder
        if let Some(s) = self.discover.structures.as_mut()
            && let Some(hd) = &s.handle
        {
            let mut done = None;
            while let Ok(ev) = hd.events.try_recv() {
                match ev {
                    NavEvent::Progress(p) => s.progress = s.progress.max(p),
                    NavEvent::Phase(t) => s.phase = t,
                    NavEvent::Feature(f) => s.features.push(*f),
                    NavEvent::Done | NavEvent::Cancelled => done = Some(None),
                    NavEvent::Failed(e) => done = Some(Some(e)),
                    NavEvent::Minibrot(_) | NavEvent::Spiral(_) => {}
                }
            }
            if let Some(err) = done {
                s.handle = None;
                s.progress = 1.0;
                match err {
                    Some(e) => self.toasts.info(e),
                    None => {
                        let (m, sp) = (
                            s.features.iter().filter(|f| f.kind == FeatureKind::Minibrot).count(),
                            s.features.iter().filter(|f| f.kind == FeatureKind::Spiral).count(),
                        );
                        if m + sp == 0 {
                            self.toasts.info(tr("Hier hat Fractalzoom keine Minibrots oder Spiralen gefunden."));
                        }
                    }
                }
            }
        }
        // Markierungen verwerfen, wenn man das Fraktal gewechselt hat oder weit weg ist
        if let Some(s) = &self.discover.structures
            && (!crate::view::same_content(&s.view, &self.loc) || (s.view.zoom_log2 - self.loc.zoom_log2).abs() > 12.0)
        {
            self.discover.structures = None;
        }
        self.poll_target_job(ctx);
        self.update_live_hint();
        self.update_heat_map();
        self.step_flight();
        // Welle 2
        self.poll_gallery(ctx);
        self.step_autopilot(ctx);
        self.poll_morph(ctx);
        if self.discover.flight.is_some() || self.discover.busy() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn poll_target_job(&mut self, ctx: &eframe::egui::Context) {
        let Some(j) = self.discover.target_job.as_mut() else {
            self.render_double_preview(ctx);
            return;
        };
        let mut result = None;
        while let Ok(ev) = j.handle.events.try_recv() {
            match ev {
                NavEvent::Progress(p) => j.progress = j.progress.max(p),
                NavEvent::Phase(t) => j.phase = t,
                NavEvent::Feature(_) | NavEvent::Done => {}
                other => {
                    result = Some(other);
                    break;
                }
            }
        }
        let Some(ev) = result else { return };
        let purpose = j.purpose;
        self.discover.target_job = None;
        match (purpose, ev) {
            (TargetPurpose::Double, NavEvent::Minibrot(t)) => {
                if let Some(d) = self.discover.doubling.as_mut() {
                    d.target = Some(*t);
                    d.texture = None;
                }
                self.render_double_preview(ctx);
            }
            (TargetPurpose::Double, NavEvent::Failed(e)) => {
                if let Some(d) = self.discover.doubling.as_mut() {
                    d.error = Some(e);
                }
            }
            (TargetPurpose::Chooser, NavEvent::Minibrot(t)) => self.open_chooser(*t),
            (TargetPurpose::Spiral, NavEvent::Spiral(t)) => self.arrive_at_spiral(*t),
            (_, NavEvent::Failed(e)) => self.toasts.info(e),
            (TargetPurpose::Double, NavEvent::Cancelled) => self.discover.doubling = None,
            _ => {}
        }
    }

    /// Bricht die laufende Zielberechnung ab.
    pub fn cancel_target_job(&mut self) {
        if let Some(j) = self.discover.target_job.take()
            && j.purpose == TargetPurpose::Double
        {
            self.discover.doubling = None;
        }
    }

    /// Vorschaubild für „Form verdoppeln“ (CPU: Rohbild färben, Inflection-Abbildung; Ecken aus dem
    /// Umgebungsbild, sobald es da ist).
    fn render_double_preview(&mut self, ctx: &eframe::egui::Context) {
        let coloring = self.coloring.clone();
        let Some(d) = self.discover.doubling.as_mut() else { return };
        // Umgebungsbild abholen: dann die Vorschau neu zeichnen
        let mut ctx_raw = None;
        if let Some(j) = &d.context_job {
            while let Ok(ev) = j.events.try_recv() {
                match ev {
                    fz_engine::JobEvent::Finished(r) => ctx_raw = Some(r.raw),
                    fz_engine::JobEvent::Failed(_) | fz_engine::JobEvent::Cancelled => ctx_raw = Some(None),
                    fz_engine::JobEvent::Progress(_) => {}
                }
            }
        }
        if let Some(r) = ctx_raw {
            d.context_job = None;
            if let Some(r) = r {
                let src = d.src.get_or_insert_with(|| preview::PreviewSource::new(d.raw.clone(), d.raw_loc.clone(), &coloring));
                src.set_context(std::sync::Arc::new(r), &coloring);
                d.texture = None;
            }
        }
        if d.texture.as_ref().is_some_and(|(k, _)| *k == d.k) {
            return;
        }
        let Some(t) = &d.target else { return };
        let kind = TargetKind::Shape(d.k);
        let Some(tz) = t.targets.iter().find(|x| x.kind == kind).map(|x| x.location.zoom_log2) else {
            // Stufe gibt es nicht (schon tiefer): auf Stufe 1 zurück
            if d.k > 1 {
                d.k = 1;
            }
            return;
        };
        let (pw, ph) = ui::PREVIEW_SIZE;
        let deg = fz_core::hp::power_degree(d.raw_loc.formula);
        let prev = fz_core::navigate::InflectionPreview::new(
            &d.raw_loc, d.raw.width, d.raw.height, &t.nucleus, t.size, deg, d.k, tz, ph,
        );
        let src = d.src.get_or_insert_with(|| preview::PreviewSource::new(d.raw.clone(), d.raw_loc.clone(), &coloring));
        let (rgba, _) = src.remap(&prev, pw, ph, false);
        let img = eframe::egui::ColorImage::from_rgba_unmultiplied([pw as usize, ph as usize], &rgba);
        let tex = ctx.load_texture("form-verdoppeln", img, eframe::egui::TextureOptions::LINEAR);
        d.texture = Some((d.k, tex));
    }

    /// Live-Hinweis aus der Referenzwahl der fertigen Ansicht.
    fn update_live_hint(&mut self) {
        let finding = self.engine().view_finding();
        let Some(f) = finding.filter(|f| f.view_generation == self.current_gen && !self.view_dirty) else {
            if self.discover.hint.as_ref().is_some_and(|h| h.finding.view_generation != self.current_gen) {
                self.discover.hint = None;
            }
            return;
        };
        if self.discover.hint.as_ref().is_some_and(|h| h.finding == f) || self.discover.hint_dismissed == Some(f.view_generation) {
            return;
        }
        self.discover.hint = hint_for(&f, &self.loc, self.explore_size()[1]).map(|text| LiveHint { finding: f, text });
    }

    /// Klick auf den Live-Hinweis: Zielwahl zu diesem Minibrot.
    pub fn follow_hint(&mut self) {
        let Some(h) = self.discover.hint.take() else { return };
        self.discover.hint_dismissed = Some(h.finding.view_generation);
        match h.finding.nucleus {
            Some(point) => {
                let [w, hh] = self.explore_size();
                let handle =
                    self.engine().find_target(self.loc.clone(), w, hh, TargetRequest::Nucleus { point, period: h.finding.period });
                self.discover.target_job = Some(TargetJob {
                    handle,
                    purpose: TargetPurpose::Chooser,
                    progress: 0.0,
                    phase: String::new(),
                    started: Instant::now(),
                });
            }
            None => self.start_minibrot(),
        }
    }

    /// Interessant-Karte zur fertigen Ansicht berechnen (wenn eingeschaltet).
    fn update_heat_map(&mut self) {
        if !self.settings.interest_map {
            self.discover.heat = None;
            return;
        }
        if self.discover.heat.as_ref().is_some_and(|h| h.view_generation == self.last_done_gen) || self.last_done_gen == 0 {
            return;
        }
        if self.last_done_gen != self.current_gen || self.view_dirty {
            return;
        }
        let Some(raw) = self.engine().last_raw() else { return };
        let Some(loc) = self.loc_of_gen(self.last_done_gen).cloned() else { return };
        let small = downsample_raw(&raw, 1280);
        let (nx, ny) = HEAT_TILES;
        let values = metrics::interest_map(&small, nx, ny);
        self.discover.heat = Some(HeatMap { view_generation: self.last_done_gen, loc, nx, ny, values });
    }

    /// Interessant-Karte an/aus (Taste H).
    pub fn toggle_heat_map(&mut self) {
        self.settings.interest_map = !self.settings.interest_map;
        if self.settings.interest_map {
            self.toasts.info(tr("Interessant-Karte: Je wärmer die Farbe, desto mehr Details gibt es dort."));
        }
    }

    /// Alle Entdecken-Überlagerungen schließen (Esc); `true`, wenn etwas offen war.
    pub fn close_discover_overlays(&mut self) -> bool {
        if self.discover.flight.take().is_some() {
            return true;
        }
        if self.discover.gallery.variants.take().is_some() {
            return true;
        }
        if self.discover.gallery.open {
            self.discover.gallery.open = false;
            return true;
        }
        if self.discover.autopilot.is_some() {
            self.stop_autopilot();
            return true;
        }
        if self.discover.morph.is_some() {
            self.close_morph();
            return true;
        }
        if self.discover.doubling.is_some() || self.discover.target_job.is_some() {
            self.cancel_target_job();
            self.discover.doubling = None;
            return true;
        }
        if self.discover.chooser.is_some() {
            self.close_chooser();
            return true;
        }
        if self.discover.structures.is_some() {
            self.close_structures();
            return true;
        }
        false
    }

    /// Stand der Entdecken-Werkzeuge als Text (Automatik, Protokoll).
    pub fn discover_status_text(&self) -> String {
        let mut parts = Vec::new();
        if let Some(s) = &self.discover.structures {
            let list: Vec<String> = s
                .features
                .iter()
                .map(|f| match f.kind {
                    FeatureKind::Minibrot => format!(
                        "Minibrot p{} (Größe 2^{:.1})",
                        f.period,
                        f.size.map(|z| z.log2).unwrap_or(f64::NAN)
                    ),
                    FeatureKind::Spiral => {
                        let sp = f.multiplier.unwrap();
                        format!("Spirale M{{{},{}}} (|D| 2^{:.2}, {:.1}° je ×10)", f.preperiod, f.period, sp.repeat_zoom_log2, sp.degrees_per_zoom10())
                    }
                })
                .collect();
            parts.push(format!(
                "Was ist hier: {} ({}){}",
                if s.handle.is_some() { "läuft" } else { "fertig" },
                list.join(", "),
                s.symmetry.map(|(m, v)| format!(", Symmetrie {m}-fach {v:.2}")).unwrap_or_default()
                    + &s.score.map(|v| format!(", Bildwert {v:.3}")).unwrap_or_default()
            ));
        }
        if let Some(c) = &self.discover.chooser {
            let z: Vec<String> = c
                .target
                .targets
                .iter()
                .map(|t| format!("{:?} 2^{:.2}", t.kind, t.location.zoom_log2))
                .collect();
            parts.push(format!("Zielwahl p{}: {}", c.target.period, z.join(", ")));
        }
        if let Some(d) = &self.discover.doubling {
            parts.push(format!(
                "Form verdoppeln: {}",
                match (&d.target, &d.error) {
                    (Some(t), _) => format!("Minibrot p{}, Stufe {}", t.period, d.k),
                    (None, Some(e)) => format!("Fehler: {e}"),
                    _ => "sucht".into(),
                }
            ));
        }
        if let Some(h) = &self.discover.hint {
            parts.push(format!("Hinweis: {}", h.text));
        }
        if let Some(f) = &self.discover.flight {
            parts.push(format!("Spiralflug ({:.1}° je ×10)", f.target.spiral.degrees_per_zoom10()));
        }
        if let Some(h) = &self.discover.heat {
            let hot = h.values.iter().filter(|v| **v > 0.5).count();
            parts.push(format!("Interessant-Karte: {hot} heiße Kacheln"));
        }
        // Stand des Laufs mit den deutschen Texten (Protokoll), nicht übersetzt wie `gallery.status()`
        if let Some(st) = self.discover.gallery.run.as_ref().map(|r| r.status()) {
            let (n, fields) = self.discover.gallery.archive().map(|a| (a.len(), a.filled_fields())).unwrap_or((0, 0));
            parts.push(format!(
                "Vielfalt-Galerie: {} ({} Bilder, {:.1} s, {n} Stellen, {fields}/20 Felder, {} verworfen{})",
                if st.done { "fertig" } else { "läuft" },
                st.evaluations,
                st.elapsed_s,
                st.rejected,
                if st.done { format!(", {}", st.end_reason) } else { String::new() }
            ));
        }
        if self.discover.autopilot.is_some() || self.discover.last_flight.is_some() {
            parts.push(self.autopilot_status_text());
        }
        if self.discover.morph.is_some() {
            parts.push(self.morph_status_text());
        }
        if parts.is_empty() { "  Entdecken: nichts offen".into() } else { format!("  Entdecken: {}", parts.join(" | ")) }
    }
}

/// Text des Live-Hinweises, wenn sich ein Hinweis lohnt: Das Minibrot liegt deutlich tiefer als die
/// Ansicht (sonst sieht man es schon) und ist keine Knospe der Hauptform (Periode ≥ 2).
///
/// V2-QA Q20: In flachen Ansichten (Gesamtansicht nach Pos1, Zoom unter 2^10) gibt es keinen
/// Hinweis. Dort ist das ganze Fraktal mit unzähligen Minibrots zu sehen, und die Referenz stammt
/// oft noch von der vorigen, tiefen Stelle – der Hinweis wäre richtig, aber nicht hilfreich.
pub fn hint_for(f: &fz_engine::ViewFinding, view: &fz_core::Location, h: u32) -> Option<String> {
    const MIN_VIEW_ZOOM_LOG2: f64 = 10.0;
    if f.period < 2 || view.zoom_log2 < MIN_VIEW_ZOOM_LOG2 {
        return None;
    }
    let period = theme_thousands(f.period);
    match (f.size_log2, &f.nucleus) {
        (Some(s), Some(p)) => {
            let z = fz_core::navigate::minibrot_zoom(s);
            // Mindestens 2^5 tiefer, sonst ist es schon gut zu sehen
            if z < view.zoom_log2 + 5.0 {
                return None;
            }
            // Nur Kerne im Bild (die Referenz einer früheren Ansicht kann weiter weg liegen)
            let inside = p.offset_from(view).log2_abs() < view.spacing(h).log2_abs() + (h as f64).log2() - 1.0;
            if !inside {
                return None;
            }
            Some(trf!(
                "Minibrot der Periode {} hier im Bild (Zoom {}) – M",
                period,
                crate::theme::zoom_label(z * std::f64::consts::LOG10_2)
            ))
        }
        _ => Some(trf!("Minibrot der Periode {} in der Nähe – M", period)),
    }
}

/// Gehen „Symmetrie aufbauen“ und die Strukturmutationen der Galerie hier? (wie die Strukturwerkzeuge)
pub fn morph_availability(loc: &fz_core::Location) -> (bool, &'static str) {
    let (ok, why) = structure_availability(loc);
    if ok { (true, tr("Baut Schritt für Schritt symmetrische Formen: Vorschläge wählen oder n Schritte automatisch")) } else { (false, why) }
}

/// Zielart aus einem Namen (Automatik): `julia`, `double`/`2`, `4`, `8`, `minibrot`.
pub fn target_kind_by_name(s: &str) -> Option<TargetKind> {
    Some(match s {
        "julia" | "julia-form" => TargetKind::JuliaForm,
        "double" | "2" => TargetKind::Shape(1),
        "4" => TargetKind::Shape(2),
        "8" => TargetKind::Shape(3),
        "minibrot" => TargetKind::Minibrot,
        _ => return None,
    })
}

fn theme_thousands(n: u32) -> String {
    crate::theme::thousands(n as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::RawPixel;
    use fz_core::types::flags;

    fn img_with_detail_at(cx: u32, cy: u32) -> RawImage {
        let (w, h) = (320u32, 180u32);
        let mut img = RawImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let d = ((x as i32 - cx as i32).abs() + (y as i32 - cy as i32).abs()) as u32;
                img.pixels[(y * w + x) as usize] = if d < 6 {
                    RawPixel { n: 1000, frac: 0.0, de: 0.0, flags: flags::INTERIOR }
                } else if d < 30 {
                    // starkes Muster
                    RawPixel { n: 10 + (x * 7 + y * 13) % 50, frac: 0.5, de: 0.0, flags: flags::ESCAPED }
                } else {
                    RawPixel { n: 3, frac: 0.2, de: 0.0, flags: flags::ESCAPED }
                };
            }
        }
        img
    }

    #[test]
    fn finds_the_detailed_region() {
        let img = img_with_detail_at(250, 40);
        let s = suggestions(&img, 3, 1);
        assert!(!s.is_empty());
        let best = s[0];
        assert!((best.x - 250.0).abs() < 50.0 && (best.y - 40.0).abs() < 40.0, "{best:?}");
    }

    #[test]
    fn flat_or_tiny_images_give_nothing_useful() {
        let tiny = RawImage::new(4, 4);
        assert!(suggestions(&tiny, 3, 1).is_empty());
        let mut flat = RawImage::new(320, 180);
        flat.pixels.fill(RawPixel { n: 1000, frac: 0.0, de: 0.0, flags: flags::INTERIOR });
        assert!(suggestions(&flat, 3, 1).is_empty());
    }

    #[test]
    fn suggestions_are_separated() {
        let img = img_with_detail_at(160, 90);
        let s = suggestions(&img, 6, 7);
        for i in 0..s.len() {
            for j in i + 1..s.len() {
                let dx = (s[i].x - s[j].x).abs();
                let dy = (s[i].y - s[j].y).abs();
                assert!(dx > 20.0 || dy > 20.0, "{:?} {:?}", s[i], s[j]);
            }
        }
    }

    #[test]
    fn suggestions_prefer_fractal_detail_over_noise() {
        // Echtes Fraktalbild: der Rand der Menge schlägt die flache Außenfläche
        let img = metrics::tests::render(-0.75, 0.1, 0.4, 320, 180, 400);
        let s = suggestions(&img, 3, 3);
        assert!(!s.is_empty());
    }

    #[test]
    fn live_hint_only_for_deep_minibrots() {
        let view = fz_core::Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.75", "0.1", 20.0).unwrap();
        let p = fz_core::RefPoint::center_of(&view);
        let f = |period, size: Option<f64>| fz_engine::ViewFinding {
            view_generation: 1,
            period,
            nucleus: size.map(|_| p.clone()),
            size_log2: size,
        };
        assert!(hint_for(&f(1, Some(-60.0)), &view, 720).is_none(), "Hauptform");
        assert!(hint_for(&f(37, Some(-21.0)), &view, 720).is_none(), "schon sichtbar");
        let t = hint_for(&f(1234, Some(-60.0)), &view, 720).unwrap();
        assert!(t.contains("1.234") && t.contains("hier im Bild"), "{t}");
        assert!(hint_for(&f(99, None), &view, 720).unwrap().contains("in der Nähe"));
        // Q20: Gesamtansicht (Pos1) mit der Kern-Referenz der vorigen, tiefen Stelle: kein Hinweis
        let home = fz_core::Location::default_for(fz_core::FormulaId::Mandelbrot);
        let fh = fz_engine::ViewFinding {
            view_generation: 2,
            period: 998,
            nucleus: Some(fz_core::RefPoint::center_of(&home)),
            size_log2: Some(-300.0),
        };
        assert!(hint_for(&fh, &home, 720).is_none(), "Gesamtansicht");
        assert!(hint_for(&f(99, None), &home, 720).is_none(), "Gesamtansicht, Kern unbekannt");
    }

    #[test]
    fn downsampling_keeps_aspect() {
        let img = RawImage::new(3840, 2160);
        let s = downsample_raw(&img, 1280);
        assert_eq!((s.width, s.height), (1280, 720));
    }
}
