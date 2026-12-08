//! Referenzen für den Deep-Weg: Zwischenspeicher, Rechnen im Hintergrund, BLA-Tabellen und
//! hochgeladene GPU-Referenzen (`docs/spec/engine.md` §2.2–2.3).
//!
//! - **Wiederverwenden:** [`RefCache::find`] nutzt `fz_core::reference::check_reuse` (gleiche
//!   Formel, Präzision reicht, Referenzpunkt höchstens 4 halbe Diagonalen neben der Mitte). Die
//!   jüngste passende Referenz gewinnt (eine verfeinerte Referenz ist immer jünger).
//! - **Ball-Stopp nur in der Nähe seines Radius:** Ein Orbit, der per Ball-Periode (ohne Kern) bei
//!   `Z_p` endet, taugt nur bis zum Bildradius `q / 16` mit `q = |Z_p|/|dZ_p/dc|`
//!   (`fz_core::reference::BALL_REUSE_LOG2`); darunter rechnet die Engine neu. Das prüft
//!   `check_reuse` selbst (`ReuseRefusal::BallStop`, `q` steht in `Reference::ball_quotient_log2`).
//!   Nahe einem Minibrot-Kern ist `q` winzig, dort trägt die Referenz also weit. Kern-, entkommene
//!   und bis `max_iter` gelaufene Orbits sind nicht betroffen.
//! - **Präzisionsreserve:** Referenzen werden mit `bits_for_zoom + 40` Bit gerechnet und tragen
//!   damit etwa 2^40 tiefer.
//! - **Hintergrund:** Teure Referenzen laufen in einem eigenen Thread ([`spawn`]); eine laufende
//!   Rechnung wird nicht abgebrochen, solange die neue Ansicht sie nutzen kann
//!   ([`RefTask::usable_for`]).
//! - **BLA-Tabelle:** je Referenz, Spur und ε; wiederverwendet, solange der Bildradius `|δc|_max`
//!   nicht größer ist als der der Tabelle (gebaut mit 25 % Reserve für kleine Verschiebungen).
//!   Julia-Modus: `|δc|_max = 0` (B = 0), die Tabellen gelten also für jede Ansicht mit dieser Referenz.
//! - **Arbeitsort** (ADR 005, `fz_core::paramap`): Julia-Modus und K3 (Kehrwert-Mandelbrot,
//!   Lambda) verwalten ihre Referenzen im Raum des Rechenwegs ([`DeepView::work`]); dort gelten
//!   dieselben Regeln wie in der Parameterebene.
//! - **Kritischer Orbit** (Julia-Modus): Er hängt nur von Formel, `c`, Präzision und `max_iter` ab
//!   und wird aus einer früheren Referenz mit demselben `c` übernommen ([`RefCache::critical_for`]).

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

use fz_core::bla::{self, BlaOptions};
use fz_core::frame::FrameSpec;
use fz_core::location::bits_for_zoom;
use fz_core::paramap::{self, DeepPlan};
use fz_core::reference::{self, AutoOptions, BALL_REUSE_LOG2, JuliaTracks, OrbitOptions, RefKind, Reference};
use fz_core::render::PreparedOrbit;
use fz_core::{BlaTable, Fexp, FormulaId, Location, RefPoint};
use fz_gpu::{DeepReference, GpuError, GpuRenderer};
use parking_lot::Mutex;

/// Präzisionsreserve der Referenz in Bit (engine.md §2.2).
pub(crate) const HEADROOM_BITS: u32 = 40;
/// Reserve auf `|δc|_max` beim Bau einer Tabelle (Faktor).
pub(crate) const TABLE_DC_RESERVE: f64 = 1.25;
/// Eine Tabelle für einen größeren Bildradius taugt auch für kleinere, ist dort aber vorsichtiger
/// (weniger und kürzere Sprünge). Nur bis zu diesem Faktor (log2) wird sie wiederverwendet, sonst
/// neu gebaut. Ohne diese Grenze rechnete ein Video mit **einer** Referenz für alle Schlüsselbilder
/// die tiefen Bilder mit der Tabelle des ersten flachen Schlüsselbilds – 10- bis 20-mal langsamer
/// (Messung in docs/messungen/v2-p1-qa.md).
const TABLE_SLACK_LOG2: f64 = 4.0;

fn table_slack_log2() -> f64 {
    // Nur für Messungen: FZ_TABLE_SLACK=<log2>
    static V: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *V.get_or_init(|| {
        std::env::var("FZ_TABLE_SLACK")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(TABLE_SLACK_LOG2)
    })
}

/// Deep-Weg einer Ansicht bzw. eines Bildauftrags: Plan und Arbeitsort (ADR 005).
#[derive(Clone, Debug)]
pub(crate) struct DeepView {
    pub plan: DeepPlan,
    /// Ort im Raum des Rechenwegs (Referenz, Wiederverwendung, Leiter): bei K1/K2 der Ort selbst.
    pub work: Location,
}

/// Deep-Weg für einen Ort (`None`: Standard-Weg), `fz_core::paramap::deep_plan`.
pub(crate) fn deep_view(loc: &Location, w: u32, h: u32) -> Option<DeepView> {
    let plan = paramap::deep_plan(loc, w.max(1), h.max(1))?;
    let work = paramap::work_location(&plan, loc, w.max(1), h.max(1));
    Some(DeepView { plan, work })
}

impl DeepView {
    /// Bildradius `|δc|_max` für die BLA-Tabellen: Julia 0 (B = 0), sonst `|C_ref − Mitte|` plus
    /// die Schranke der Pixelabbildung (`paramap::mapped_radius`).
    pub fn dc_max(&self, loc: &Location, w: u32, h: u32, r: &Reference) -> Fexp {
        if self.plan.is_julia() {
            return Fexp::ZERO;
        }
        let off = fz_core::hp::cx_fe(r.offset_from(&self.work)).abs();
        let rad = paramap::mapped_radius(&self.plan, loc, w.max(1), h.max(1));
        fz_core::hp::fexp_of(off + fz_core::hp::fe_of(rad))
    }

    /// Zusatz für die Statuszeile (leer in der Parameterebene).
    pub fn label(&self) -> &'static str {
        // P4-C1: Newton/Halley rechnen in der Pixelebene (kein Zusatz), Nova/Magnet wie üblich
        if (self.plan.is_generic() || self.plan.is_trans() || self.plan.is_two()) && self.plan.formula.info().pixel_is_z0 {
            return "";
        }
        match (self.plan.map, self.plan.lambda_escape) {
            (fz_core::PixelMap::Param, _) => "",
            (fz_core::PixelMap::Julia, false) => " · Julia",
            (fz_core::PixelMap::Julia, true) => " · Lambda-Julia",
            (fz_core::PixelMap::Inverse, _) => fz_i18n::tr(" · Kehrwert"),
            (fz_core::PixelMap::Lambda, _) => " · Lambda",
        }
    }
}

/// Höchstzahl gespeicherter Referenzen.
const CACHE_MAX: usize = 4;
/// Höchstzahl gespeicherter Orbitwerte über alle Referenzen (Speicher).
const CACHE_MAX_VALUES: usize = 12_000_000;

/// Eine berechnete Referenz mit abgeleiteten Daten (lazy).
pub(crate) struct RefEntry {
    pub r: Reference,
    /// Rechenzeit (Sekunden, inkl. Periodensuche/Newton)
    pub seconds: f64,
    prepared: Mutex<Option<Vec<Arc<PreparedOrbit>>>>,
    /// (Spur, Tabelle)
    tables: Mutex<Vec<(usize, Arc<BlaTable>)>>,
    gpu: Mutex<Vec<(Vec<usize>, Arc<DeepReference>)>>,
    /// P5 §1.6: Julia-Modus – läuft der kritische Orbit gegen einen anziehenden Zyklus? (einmal)
    crit_attr: std::sync::OnceLock<bool>,
}

impl RefEntry {
    pub fn new(r: Reference, seconds: f64) -> RefEntry {
        RefEntry {
            r,
            seconds,
            prepared: Mutex::new(None),
            tables: Mutex::new(Vec::new()),
            gpu: Mutex::new(Vec::new()),
            crit_attr: std::sync::OnceLock::new(),
        }
    }

    /// P5 §1.6: Julia-Modus – fällt `|∂K_n/∂K_1|` des kritischen Orbits irgendwann unter 2^-10
    /// (anziehender Zyklus, das Julia-Bild hat ein Inneres)? Ohne Julia-Modus `true`.
    pub fn critical_attracted(&self) -> bool {
        *self.crit_attr.get_or_init(|| {
            let Some(j) = &self.r.julia else { return true };
            if j.critical.escaped_at.is_some() {
                return false;
            }
            let d = fz_core::hp::power_degree(j.critical.formula) as f64;
            let ld = d.log2();
            // log2|D_n| = Σ_{k=1}^{n−1} (log2 d + (d−1)·log2|K_k|)
            let mut s = 0.0f64;
            for z in j.critical.z.iter().skip(1) {
                s += ld + (d - 1.0) * z.log2_abs().max(-1e6);
                if s < -10.0 {
                    return true;
                }
            }
            false
        })
    }

    /// Taugt die Referenz für dieses Bild? (`check_reuse`, inkl. Ball-Stopp-Regel, siehe Moduldoku)
    pub fn usable(&self, frame: &FrameSpec) -> bool {
        reference::check_reuse(&self.r, frame).is_ok()
    }

    /// Alle Spuren im Pixel-Format der CPU (einmal je Referenz; Reihenfolge wie `Reference::set`).
    pub fn prepared(&self, pool: &rayon::ThreadPool) -> Vec<Arc<PreparedOrbit>> {
        let mut g = self.prepared.lock();
        if let Some(p) = g.as_ref() {
            return p.clone();
        }
        let p = pool.install(|| fz_core::render::prepare_tracks(&self.r));
        *g = Some(p.clone());
        p
    }

    /// Zahl der Spuren (Parameterebene 1, Julia-Modus 2).
    pub fn track_count(&self) -> usize {
        self.r.set().tracks.len()
    }

    /// BLA-Tabelle der Spur `track` für ε und `|δc|_max` (wiederverwendet oder neu gebaut).
    /// `None` ohne BLA. Zweiter Wert: neu gebaut?
    pub fn table(
        &self,
        track: usize,
        eps_log2: i32,
        dc_max: Fexp,
        pool: &rayon::ThreadPool,
    ) -> (Option<Arc<BlaTable>>, bool) {
        if !bla::supports_bla(self.r.formula) || !self.r.formula.info().bla {
            return (None, false);
        }
        let set = self.r.set();
        let Some(tr) = set.tracks.get(track) else {
            return (None, false);
        };
        let need = dc_max.log2_abs();
        let slack = table_slack_log2();
        let mut g = self.tables.lock();
        let best = g
            .iter()
            .filter(|(k, t)| {
                let have = t.dc_max.log2_abs();
                *k == track && t.epsilon_log2 == eps_log2 && have >= need && have <= need + slack
            })
            .min_by(|a, b| a.1.dc_max.log2_abs().total_cmp(&b.1.dc_max.log2_abs()))
            .map(|(_, t)| t.clone());
        if let Some(t) = best {
            return (Some(t), false);
        }
        let dc = Fexp::new(dc_max.m * TABLE_DC_RESERVE, dc_max.e);
        let opts = BlaOptions {
            epsilon_log2: eps_log2,
            min_level: 3,
        };
        let t = pool
            .install(|| bla::build(&tr.orbit, dc, &opts))
            .map(Arc::new);
        if let Some(t) = &t {
            g.push((track, t.clone()));
            if g.len() > 3 * set.tracks.len() {
                g.remove(0);
            }
        }
        (t, true)
    }

    /// P5 §8: Eine schrittweise (beim Strom) gebaute Tabelle der Startspur übernehmen; sie ist
    /// bitgleich zu `bla::build` mit demselben `|δc|_max` und wird wie eine selbst gebaute genutzt.
    pub fn insert_table(&self, track: usize, t: Arc<BlaTable>) {
        let mut g = self.tables.lock();
        g.push((track, t));
        if g.len() > 3 * self.track_count() {
            g.remove(0);
        }
    }

    /// Tabellen aller Spuren (`None` je Spur ohne BLA). Zweiter Wert: eine neu gebaut?
    pub fn tables(
        &self,
        eps_log2: i32,
        dc_max: Fexp,
        pool: &rayon::ThreadPool,
    ) -> (Vec<Option<Arc<BlaTable>>>, bool) {
        let mut out = Vec::new();
        let mut built = false;
        for k in 0..self.track_count() {
            let (t, b) = self.table(k, eps_log2, dc_max, pool);
            built |= b;
            out.push(t);
        }
        (out, built)
    }

    /// Hochgeladene GPU-Referenz (alle Spuren + evtl. Tabellen je Spur).
    pub fn gpu_ref(
        &self,
        r: &GpuRenderer,
        tables: &[Option<Arc<BlaTable>>],
    ) -> Result<Arc<DeepReference>, GpuError> {
        let key: Vec<usize> = tables.iter().map(|t| t.as_ref().map_or(0, |t| Arc::as_ptr(t) as usize)).collect();
        let mut g = self.gpu.lock();
        if let Some((_, d)) = g.iter().find(|(k, _)| *k == key) {
            return Ok(d.clone());
        }
        // P4-C1: allgemeiner Referenzsatz (K4/K5)
        let d = match &self.r.generic {
            Some(set) if fz_core::hpstep::supported(set.formula) || fz_core::hp_trans::supported(set.formula) || fz_core::hp_two::supported(set.formula) => {
                r.upload_generic_set(set.clone(), self.r.orbit.ref_offset)?
            }
            _ => r.upload_reference_set(&self.r.set(), tables)?,
        };
        g.push((key, d.clone()));
        if g.len() > 3 {
            g.remove(0);
        }
        Ok(d)
    }

    /// Geschätzte Iterationen je Pixel aus der Referenz (für die Leiter, wenn kein voriges Bild da
    /// ist): Pixel nahe einer Referenz mit Periode `p` laufen mindestens etwa `p` Schritte.
    pub fn iters_estimate(&self, max_iter: u64) -> f64 {
        let o = &self.r.orbit;
        let n = o
            .period
            .map(|p| p as u64)
            .or(self.r.ball_period.map(|p| p as u64))
            .unwrap_or(o.z.len() as u64);
        n.min(max_iter) as f64
    }

    /// Kurzbeschreibung (Log).
    pub fn describe(&self) -> String {
        let kind = match self.r.kind {
            RefKind::Center => "Mitte".to_string(),
            RefKind::Nucleus { period, .. } => format!("Minibrot-Kern p{period}"),
            RefKind::Pixel { x, y } => format!("Pixel ({x}, {y})"),
            RefKind::Given => "vorgegeben".to_string(),
        };
        let mut crit = self
            .r
            .julia
            .as_ref()
            .map(|j| format!(" + kritischer Orbit {} Werte", j.critical.z.len()))
            .unwrap_or_default();
        if let Some(g) = &self.r.generic {
            crit = format!(" + {} Sonderpunkt-Spuren ({} Werte)", g.tracks.len() - 1, g.values());
        }
        format!(
            "{kind}, {} Werte{crit}, {} Bit, {:.0} ms",
            self.r.orbit.z.len(),
            self.r.point.frac_bits,
            self.seconds * 1e3
        )
    }
}

/// Zuletzt gerechnete Referenzen.
#[derive(Default)]
pub(crate) struct RefCache {
    entries: VecDeque<Arc<RefEntry>>,
}

impl RefCache {
    /// Die jüngste Referenz, die für das Bild taugt.
    /// `frame` mit dem Arbeitsort ([`DeepView::work`]).
    pub fn find(&self, frame: &FrameSpec) -> Option<Arc<RefEntry>> {
        self.entries.iter().find(|e| e.usable(frame)).cloned()
    }

    /// Ein schon gerechneter kritischer Orbit für den Julia-Parameter dieses (Arbeits-)Orts.
    pub fn critical_for(&self, work: &Location, height: u32) -> Option<JuliaTracks> {
        work.julia?;
        let bits = bits_for_zoom(work.zoom_log2, height) + HEADROOM_BITS;
        self.entries
            .iter()
            .filter_map(|e| e.r.julia.as_ref())
            .find(|j| reference::critical_fits(j, work, bits.max(work.julia_bits())))
            .cloned()
    }

    pub fn insert(&mut self, e: Arc<RefEntry>) {
        self.entries.push_front(e);
        while self.entries.len() > CACHE_MAX {
            self.entries.pop_back();
        }
        while self.entries.len() > 1
            && self
                .entries
                .iter()
                .map(|e| e.r.values())
                .sum::<usize>()
                > CACHE_MAX_VALUES
        {
            self.entries.pop_back();
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Was eine Hintergrund-Referenz rechnet.
#[derive(Clone, Debug)]
pub(crate) enum RefGoal {
    /// Automatische Wahl (Mitte mit Periodensuche, Newton zum Kern, wenn billig).
    Auto,
    /// Ein bestimmtes Pixel (Verfeinerung: tiefstes Pixel eines Bildes).
    Pixel { x: u32, y: u32 },
}

/// Eine laufende Referenzrechnung.
pub(crate) struct RefTask {
    pub id: u64,
    pub formula: FormulaId,
    /// Ausgangspunkt (Mitte bzw. Pixel) mit der Rechenpräzision.
    pub point: RefPoint,
    pub cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
    pub refine: bool,
    /// log2 der halben Bilddiagonale des Auftrags (Ball-Radius, falls der Orbit so stoppt)
    pub radius_log2: f64,
    /// Julia-Modus: Parameter `c` (Festkomma mit der Rechenpräzision).
    pub julia: Option<RefPoint>,
    /// `max_iter` der Rechnung (Julia-Modus: der kritische Orbit muss die Iterationen der Ansicht
    /// abdecken, `reference::critical_covers`).
    pub max_iter: u64,
    /// Formelparameter (P4-C1: Nova-Relaxation gehört zur Identität des Referenzsatzes).
    pub params: [f64; 4],
    /// P5 §8: Präfix-Strom des Orbits der Mitte (nur Parameterebene K1/K2, lange Orbits).
    pub stream: Option<Arc<fz_core::stream::OrbitStream>>,
}

impl RefTask {
    pub fn progress(&self) -> f32 {
        f32::from_bits(self.progress.load(Ordering::Relaxed))
    }

    /// Taugt das Ergebnis für dieses Bild? (wie `check_reuse`, mit dem Ausgangspunkt; für die
    /// Ball-Stopp-Regel zählt der Radius des Auftrags, denn `q` ist noch unbekannt und höchstens so groß)
    pub fn usable_for(&self, frame: &FrameSpec) -> bool {
        let loc = frame.location;
        // P4-C4: Lyapunov-Folge gehört zur Identität (`hp_lyap::identity_params`)
        if loc.formula != self.formula || fz_core::hp_lyap::identity_params(loc) != self.params {
            return false;
        }
        // allgemeine Klassen: kritische Spuren mit max_iter der Rechnung (wie im Julia-Modus)
        if (fz_core::hpstep::supported(loc.formula) || fz_core::hp_two::supported(loc.formula) || fz_core::render::c4::handles(loc.formula)) && loc.max_iter > self.max_iter {
            return false;
        }
        match &self.julia {
            None if loc.julia.is_some() => return false,
            Some(c) if loc.julia_fixed(c.frac_bits) != Some((c.re.clone(), c.im.clone())) => return false,
            Some(_) if loc.max_iter > self.max_iter => return false,
            _ => {}
        }
        if self.point.frac_bits < bits_for_zoom(loc.zoom_log2, frame.height) {
            return false;
        }
        let off = self.point.offset_from(loc);
        let lim = frame.half_diagonal().log2_abs() + reference::REUSE_MAX_DISTANCE.log2();
        // Newton darf den Punkt um höchstens eine halbe Diagonale des alten Bildes verschieben:
        // etwas Abstand zur Grenze halten.
        off.log2_abs() <= lim - 0.5
            && frame.half_diagonal().log2_abs() >= self.radius_log2 - BALL_REUSE_LOG2
    }
}

/// Ort mit der Präzision für eine Referenz (`bits_for_zoom + 40`, im Julia-Modus mindestens die
/// Präzision des Parameters).
pub(crate) fn with_headroom(loc: &Location, height: u32) -> Location {
    let need = (bits_for_zoom(loc.zoom_log2, height) + HEADROOM_BITS).max(loc.julia_bits());
    let mut l = loc.clone();
    if need > l.frac_bits {
        let sh = (need - l.frac_bits) as usize;
        l.center_re = &l.center_re << sh;
        l.center_im = &l.center_im << sh;
        l.frac_bits = need;
    }
    l
}

/// Geschätzte Rechenzeit (s) einer automatischen Referenz (einthreadig, grob; Julia-Modus: Mitte
/// und kritischer Orbit). `loc`: Arbeitsort.
pub(crate) fn estimate_seconds(loc: &Location, height: u32) -> f64 {
    let bits = bits_for_zoom(loc.zoom_log2, height) + HEADROOM_BITS;
    // P4-C1: allgemeine Klassen; Newton/Halley konvergieren nach ≈ 2·log2(Zoom) Schritten
    if fz_core::hpstep::supported(loc.formula) {
        let steps = if loc.formula.info().pixel_is_z0 {
            loc.max_iter.min(3 * loc.zoom_log2.max(0.0) as u64 + 200)
        } else {
            loc.max_iter
        };
        return fz_core::hpstep::estimate_seconds(loc.formula, steps, bits);
    }
    // P4-C3: K6/K8 (Startspur und Nullspur parallel; Sierpiński ohne Referenz)
    if fz_core::hp_two::handles(loc.formula) {
        return fz_core::hp_two::estimate_seconds(loc.formula, loc.max_iter, bits);
    }
    // P4-C4: Lyapunov (Phasen-Spuren parallel), Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid
    if loc.formula == FormulaId::Lyapunov {
        return fz_core::hp_lyap::estimate_seconds(loc.max_iter, bits);
    }
    if fz_core::hp_labor::loc_handled(loc) {
        return fz_core::hp_labor::estimate_seconds(loc.formula, loc.max_iter, bits);
    }
    let one = fz_core::nucleus::estimate_seconds(loc.formula, loc.max_iter, bits);
    if loc.julia.is_some() { 2.0 * one } else { one }
}

/// Rechnet die Referenz (blockierend). `loc`: Arbeitsort ([`DeepView::work`]); `critical`: schon
/// gerechneter kritischer Orbit (Julia-Modus). `progress` in `[0, 1]`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute(
    loc: &Location,
    w: u32,
    h: u32,
    goal: &RefGoal,
    newton_budget_s: f64,
    critical: Option<&JuliaTracks>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<RefEntry, String> {
    compute_with(loc, w, h, goal, newton_budget_s, critical, cancel, progress, None)
}

/// Wie [`compute`]; `stream`: P5 §8, Präfix-Strom für den Orbit der Mitte ([`RefGoal::Auto`]).
#[allow(clippy::too_many_arguments)]
fn compute_with(
    loc: &Location,
    w: u32,
    h: u32,
    goal: &RefGoal,
    newton_budget_s: f64,
    critical: Option<&JuliaTracks>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
    stream: Option<fz_core::stream::StreamId>,
) -> Result<RefEntry, String> {
    let t0 = Instant::now();
    let l = with_headroom(loc, h);
    let frame = FrameSpec::new(&l, w.max(1), h.max(1));
    let r = match goal {
        RefGoal::Auto => {
            // P5-1: Referenz aus der Kernsuche am Ziel übernehmen (kein eigener Hochpräzisionsorbit)
            if let Some(r) = crate::navigate::handover_for(&frame) {
                return Ok(RefEntry::new(r, 0.0));
            }
            let opts = AutoOptions {
                try_nucleus: true,
                newton_budget_seconds: newton_budget_s,
                previous: None,
                critical,
                stream,
            };
            reference::auto_reference(&frame, &opts, cancel, progress)
        }
        RefGoal::Pixel { x, y } => {
            let pt = RefPoint::pixel_of(&l, (*x).min(w - 1), (*y).min(h - 1), w, h);
            if fz_core::hp_trans::supported(l.formula) {
                // P4-C2: K7-Referenzsatz am Pixel
                fz_core::hp_trans::compute_reference(&l, &pt, h, cancel, progress)
            } else if fz_core::hp_two::handles(l.formula) {
                // P4-C3: K6/K8-Referenzsatz am Pixel
                fz_core::hp_two::compute_reference(&l, &pt, h, cancel, progress)
            } else if l.formula == FormulaId::Lyapunov {
                // P4-C4: Lyapunov-Referenz am Pixel
                fz_core::hp_lyap::compute_reference(&l, &pt, h, cancel, progress)
            } else if fz_core::hp_labor::loc_handled(&l) {
                // P4-C4: Formel-Labor-Referenzsatz am Pixel
                fz_core::hp_labor::compute_reference(&l, &pt, h, cancel, progress)
            } else if fz_core::hpstep::supported(l.formula) {
                // P4-C1: allgemeiner Referenzsatz am Pixel
                reference::compute_generic(&l, &pt, cancel, progress)
            } else if l.julia.is_some() {
                let bits = pt.frac_bits.max(l.julia_bits());
                let c = reference::julia_point(&l, bits).expect("Julia-Parameter");
                let crit = match critical.filter(|j| reference::critical_fits(j, &l, bits)) {
                    Some(j) => Ok(j.critical.clone()),
                    None => reference::compute_critical(l.formula, &c, &OrbitOptions::new(l.max_iter), cancel, &|_| {}),
                };
                crit.and_then(|crit| {
                    reference::compute_julia(l.formula, &pt, &c, crit, &l, &OrbitOptions::new(l.max_iter), cancel, progress)
                })
            } else {
                // P5 §1.7: Zyklus-Schleife, falls das Pixel im Inneren liegt
                let o = OrbitOptions { cycle_spacing_log2: Some(frame.spacing_log2()), ..OrbitOptions::new(l.max_iter) };
                reference::compute(l.formula, &pt, &l, &o, cancel, progress)
            }
            .map(|mut r| {
                r.kind = RefKind::Pixel { x: *x, y: *y };
                r
            })
        }
    }
    .map_err(|_| "abgebrochen".to_string())?;
    Ok(RefEntry::new(r, t0.elapsed().as_secs_f64()))
}

/// Startet eine Referenzrechnung im Hintergrund. `loc`: Arbeitsort. `done(id, Ergebnis)` wird im
/// Thread aufgerufen. `stream`: P5 §8, der Orbit der Mitte wird blockweise veröffentlicht
/// ([`RefTask::stream`]), damit die GPU schon während der Rechnung Pixel rechnen kann.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_with(
    id: u64,
    loc: &Location,
    w: u32,
    h: u32,
    goal: RefGoal,
    refine: bool,
    critical: Option<JuliaTracks>,
    stream: bool,
    done: impl FnOnce(u64, Result<RefEntry, String>) + Send + 'static,
) -> RefTask {
    let stream = (stream && matches!(goal, RefGoal::Auto)).then(fz_core::stream::OrbitStream::new);
    let stream_id = stream.as_ref().map(fz_core::stream::register);
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(AtomicU32::new(0f32.to_bits()));
    let l = with_headroom(loc, h);
    let point = match goal {
        RefGoal::Auto => RefPoint::center_of(&l),
        RefGoal::Pixel { x, y } => RefPoint::pixel_of(
            &l,
            x.min(w.max(1) - 1),
            y.min(h.max(1) - 1),
            w.max(1),
            h.max(1),
        ),
    };
    let julia = reference::julia_point(&l, l.frac_bits.max(l.julia_bits()));
    let task = RefTask {
        id,
        formula: loc.formula,
        point,
        cancel: cancel.clone(),
        progress: progress.clone(),
        refine,
        radius_log2: FrameSpec::new(loc, w.max(1), h.max(1))
            .half_diagonal()
            .log2_abs(),
        julia,
        max_iter: loc.max_iter,
        params: fz_core::hp_lyap::identity_params(loc),
        stream,
    };
    let loc = loc.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("fz-ref-{id}"))
        .spawn(move || {
            let p = |x: f32| progress.store(x.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                compute_with(&loc, w, h, &goal, 1.0, critical.as_ref(), &cancel, &p, stream_id)
            }))
            .unwrap_or_else(|_| Err(fz_i18n::tr("Referenzrechnung abgestürzt").into()));
            done(id, res);
        });
    if let Err(e) = spawned {
        log::error!("Referenz-Thread: {e}");
    }
    task
}
