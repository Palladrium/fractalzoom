//! Deep-Weg: Perturbation + Rebasing (+ BLA für Mandelbrot/Multibrot) auf der CPU.
//!
//! Pixelzustand `(δz, m, Spur)`, ein Schritt (`docs/spec/formeln.md` §2.3, ADR 005):
//! 1. größter gültiger BLA-Sprung ab `m` (falls Tabelle der Spur und `m ≥ 1`), sonst ein
//!    Perturbationsschritt `δz ← Delta(Z_m, δz, δc)`, `m += 1`;
//! 2. `z = Z_m + δz`, Fluchttest `|z|² > R²` (Lambda: `|½ − z/c|² > R²`);
//! 3. Rebasing, wenn `|z|² < |δz|²` oder `m` der Endindex der Spur ist: `δz ← z`, `m ← 0` auf der
//!    Rebasing-Spur des Referenzsatzes (Parameterebene: dieselbe; Julia-Modus: kritischer Orbit).
//!
//! Abbildungen der Pixel (`crate::paramap`, Herleitung `docs/herleitung/paramap.md`):
//! - **Parameterebene:** `δc = (Mitte − C_ref) + rot(Versatz)·s`, `δz₀ = 0`.
//! - **Julia-Modus:** `δz₀ = (Mitte − Z₀_ref) + rot(Versatz)·s`, `δc = 0`; vor dem ersten Schritt
//!   Fluchttest für `z₀ = p` (wie V1). Rebasing auf den Orbit von 0 bei `c = k` (§5 der Herleitung
//!   `tiefzoom-alle-formeln.md`): exakt, weil der kritische Orbit mit `Z_0 = 0` beginnt.
//! - **Kehrwert / Lambda:** `δc` (bzw. `δμ`) exakt aus dem Pixelversatz `δp` (`paramap::MapParams`),
//!   sonst Mandelbrot-Weg. Lambda prüft die Flucht über `z = ½ − w/c`, damit `n` und `frac` wie in
//!   V1 sind.
//!
//! Zahlentypen (K5, automatisch nach Tiefe, [`NumberMode`]):
//! - **F64**: alles in f64, solange der Pixelabstand ≥ 2^-440 ist (Julia-Modus: ≥ 2^-300, weil dort
//!   `δz²` am kritischen Punkt ohne `δc` stehen bleibt und quadratisch klein werden kann).
//! - **Mixed**: Zustand in floatexp; Perturbationsschritte mit `|δz| > 2^-480` laufen in f64
//!   (dort ist alles darstellbar, Werte unter 2^-1022 sind vernachlässigbar). Fällt das
//!   Ergebnis eines f64-Schritts unter 2^-480, wird der Schritt in floatexp wiederholt. BLA-Sprünge
//!   immer in floatexp. K5: bitgleich zu reinem floatexp, 2,2–2,7× schneller.
//!
//! **Glitch-Detektor Σ** (optional, [`DeepOptions::detect`], Herleitung `tiefzoom-alle-formeln.md`
//! §2.3): eigener Pfad in floatexp (bitgleich zum gemischten Pfad), der die laufende Fehlerschranke
//! `Σ = Σ_k ε|δ_k| / σ_k` mit dem Pixelabstand `σ_k = |∂z_k/∂p|·s` nach `k` Schritten mitführt.
//! Entkommene Pixel mit `Σ > τ` bekommen `flags::APPROX` („markiert“). Innenpixel zählen als
//! Fangbereich (σ → 0 ist dort kein Fehler) und werden nicht markiert.
//!
//! Distanzschätzung (`want_de`, nur Potenzformeln in der Parameterebene): skalierte Ableitung
//! `D' = (dz/dc)·s` in floatexp: Schritt `D' ← d·z^{d−1}·D' + s`, BLA `D' ← A·D' + B·s`, Rebasing
//! lässt `D'` unverändert. Ausgabe `de = |z|·ln|z| / |D'|` (in Pixeln, `formeln.md` §2.4).

// `!(a <= b)` ist Absicht: NaN und ±inf gelten als entkommen bzw. ungültig.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rayon::prelude::*;

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

use crate::bla::FastBla;
use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::hp::{cx_f64, cx_fe, fe_of};
use crate::location::Location;
use crate::paramap::{DeepPlan, MapParams, PixelMap, deep_capability, lambda_z_norm, work_location};
use crate::reference::{Reference, end_index, end_value};
use crate::render::delta::{Delta, with_delta};
use crate::render::{TileStats, interior_px, sat_u32, smooth_frac};
use crate::types::{BlaTable, CFexp, RawImage, RawPixel, ReferenceOrbit, flags};

/// Zahlentyp der Pixelrechnung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberMode {
    F64,
    Mixed,
}

/// Grenze für den reinen f64-Pfad: log2(Pixelabstand) ≥ −440.
pub const F64_MIN_SPACING_LOG2: f64 = -440.0;
/// Grenze für den reinen f64-Pfad im Julia-Modus: log2(Pixelabstand) ≥ −300 (`δz²` ohne `δc`).
pub const F64_MIN_SPACING_LOG2_JULIA: f64 = -300.0;
/// Gemischter Pfad: f64-Schritte für |δz|² > 2^-960.
const LO64: f64 = f64::from_bits(((1023 - 960) as u64) << 52);
/// Schwelle des Detektors in Pixeln (τ, `tiefzoom-alle-formeln.md` §2.3).
pub const DETECT_TAU: f64 = 1e-3;
/// Rundungsfehler je Schritt für den Detektor: einige Rundungen à 2^-53.
const DETECT_EPS: f64 = 4.0 * 1.1102230246251565e-16;
/// Innenerkennung (P5, Entwurf v2-funktionen.md §1.2): innen, sobald `|D|² < 2^INTERIOR_D2_LOG2`
/// mit `D = ∂z_n/∂z_1`, also `|D| < 2^-10` (E1: an keinem Testort falsch-positiv).
pub const INTERIOR_D2_LOG2: i64 = -20;

/// `|D|²` der Innenerkennung als f64-Mantisse mit eigenem Exponenten (`m · 2^e`), nur bei Bedarf
/// normiert. Der Test `|D|² < 2^-20` ist ein Vergleich `m < thr` mit `thr = 2^(-20 − e)`.
#[derive(Clone, Copy, Debug)]
struct DAcc {
    m: f64,
    e: i64,
    thr: f64,
}

/// Normierungsgrenzen der Mantisse von [`DAcc`].
const DACC_HI: f64 = f64::from_bits(((1023 + 500) as u64) << 52);
const DACC_LO: f64 = f64::from_bits(((1023 - 500) as u64) << 52);
/// Kleinere `|z|²` gehen über floatexp (sonst Unterlauf von `|z|^{2(d−1)}` in f64).
const DACC_XN_LO: f64 = f64::from_bits(((1023 - 200) as u64) << 52);

impl DAcc {
    #[inline(always)]
    fn one() -> DAcc {
        let mut d = DAcc { m: 1.0, e: 0, thr: 0.0 };
        d.set_thr();
        d
    }

    fn set_thr(&mut self) {
        let k = INTERIOR_D2_LOG2 - self.e;
        self.thr = if k < -1000 {
            0.0
        } else if k > 1000 {
            f64::INFINITY
        } else {
            crate::types::ldexp(1.0, k as i32)
        };
    }

    #[cold]
    fn renorm(&mut self) {
        if self.m == 0.0 || !self.m.is_finite() {
            // 0: Ableitung exakt null (Bahn genau auf dem kritischen Punkt); ∞ kommt nicht vor
            self.e = if self.m == 0.0 { i64::MIN / 4 } else { i64::MAX / 4 };
            self.m = if self.m == 0.0 { 0.0 } else { 1.0 };
        } else {
            let (m, k) = crate::types::frexp(self.m);
            self.m = m;
            self.e += k as i64;
        }
        self.set_thr();
    }

    /// `|D|² ← f·|D|²` mit einem f64-Faktor (`f` in `[2^-600, 2^600]`).
    #[inline(always)]
    fn mul(&mut self, f: f64) {
        self.m *= f;
        if !(self.m > DACC_LO && self.m < DACC_HI) {
            self.renorm();
        }
    }

    /// `|D|² ← f·|D|²` mit einem floatexp-Faktor.
    #[inline(always)]
    fn mul_fe(&mut self, f: FloatExp) {
        let (fm, fe) = f.to_parts();
        self.m *= fm;
        self.e = self.e.saturating_add(fe as i64);
        self.renorm();
    }

    /// Schritt mit `|f'(z)|² = d²·(|z|²)^{d−1}` aus `xn = |z|²` (f64).
    #[inline(always)]
    fn step64(&mut self, d: i32, xn: f64) {
        if xn < DACC_XN_LO {
            self.step_fe(d, FloatExp::from_f64(xn));
            return;
        }
        let f = match d {
            2 => 4.0 * xn,
            3 => 9.0 * (xn * xn),
            4 => 16.0 * (xn * xn * xn),
            _ => 25.0 * ((xn * xn) * (xn * xn)),
        };
        self.mul(f);
    }

    /// Wie [`Self::step64`] mit `|z|²` in floatexp.
    #[inline(always)]
    fn step_fe(&mut self, d: i32, xn: FloatExp) {
        let mut p = xn;
        for _ in 2..d {
            p = p * xn;
        }
        self.mul_fe(p.scale((d * d) as f64));
    }

    /// `|D|² < 2^-20`?
    #[inline(always)]
    fn below(&self) -> bool {
        self.m < self.thr
    }
}

/// Früh erkanntes Innenpixel (P5 §1): `n` = Iteration der Erkennung.
#[inline]
fn interior_early_px(n: u64) -> RawPixel {
    RawPixel { n: crate::render::sat_u32(n), frac: 0.0, de: 0.0, flags: flags::INTERIOR | flags::INTERIOR_EARLY }
}

/// Zyklus-Schleife einer Spur im Pixel-Zahlentyp (P5 §1.7).
#[derive(Clone, Copy, Debug)]
struct PreparedLoop {
    start: usize,
    d_fe: Cx<FloatExp>,
    d64: Cx<f64>,
}

/// Referenzorbit in den Pixel-Zahlentypen (einmal pro Referenz und Spur, für viele Bilder nutzbar).
pub struct PreparedOrbit {
    pub orbit: Arc<ReferenceOrbit>,
    /// `Z_0 … Z_E` (E = Endindex; bei Periode ist `Z_E = Z_0` angehängt).
    fe: Vec<Cx<FloatExp>>,
    f64: Vec<Cx<f64>>,
    end: usize,
    /// Zyklus-Schleife: am Endindex `δz ← δz + Δ`, `m ← start` statt Rebasing.
    cycle: Option<PreparedLoop>,
}

impl PreparedOrbit {
    pub fn new(orbit: Arc<ReferenceOrbit>) -> PreparedOrbit {
        let end = end_index(&orbit);
        let mut fe: Vec<Cx<FloatExp>> = orbit.z.par_iter().map(|&c| cx_fe(c)).collect();
        let mut f64v: Vec<Cx<f64>> = orbit.z.par_iter().map(|&c| cx_f64(c)).collect();
        if orbit.period.is_some() || fe.is_empty() {
            fe.push(cx_fe(end_value(&orbit)));
            f64v.push(cx_f64(end_value(&orbit)));
        }
        fe.truncate(end + 1);
        f64v.truncate(end + 1);
        let cycle = orbit
            .cycle
            .filter(|c| orbit.period.is_none() && (c.start as usize) < end && c.start >= 1)
            .map(|c| PreparedLoop { start: c.start as usize, d_fe: cx_fe(c.delta), d64: cx_f64(c.delta) });
        PreparedOrbit { orbit, fe, f64: f64v, end, cycle }
    }

    /// Endindex (Rebasing spätestens hier).
    pub fn end(&self) -> usize {
        self.end
    }

    /// Orbit als floatexp (`Z_0 … Z_E`).
    pub fn values_fe(&self) -> &[Cx<FloatExp>] {
        &self.fe
    }
}

/// Alle Spuren eines Referenzsatzes vorbereiten (Reihenfolge wie [`Reference::set`]).
pub fn prepare_tracks(reference: &Reference) -> Vec<Arc<PreparedOrbit>> {
    reference.set().tracks.into_iter().map(|t| Arc::new(PreparedOrbit::new(t.orbit))).collect()
}

/// Optionen für [`DeepContext::with_options`].
#[derive(Default)]
pub struct DeepOptions<'a> {
    /// Arbeitsort (`paramap::work_location`); `None`: hier berechnet. Muss der Ort sein, an dem die
    /// Referenz gewählt wurde (gleiche Mitte bei Kehrwert/Lambda).
    pub work: Option<&'a Location>,
    /// Vorbereitete Spuren (wie [`prepare_tracks`]); `None`: hier vorbereiten.
    pub prepared: Option<Vec<Arc<PreparedOrbit>>>,
    /// BLA-Tabelle je Spur (fehlende Einträge: ohne BLA).
    pub bla: Vec<Option<&'a BlaTable>>,
    /// Zahlentyp erzwingen (Tests, Diagnose).
    pub mode: Option<NumberMode>,
    /// Glitch-Detektor Σ (Validierung; langsamer, floatexp).
    pub detect: bool,
    /// Innenerkennung (P5 §1): Pixel mit `|∂z_n/∂z_1| < 2^-10` enden früh als innen
    /// (`flags::INTERIOR_EARLY`). Aus: Ergebnis bitgleich wie ohne das Merkmal.
    pub interior: bool,
    /// Stripe-Färbung (P5 §5, `crate::stripe`): Zusatzkanal [`RawAux`](crate::types::RawAux) über
    /// [`deep_tile_aux`]. Die übrigen Rohdaten bleiben bitgleich.
    pub stripe: Option<crate::stripe::StripeParams>,
}

/// Startwerte eines Pixels.
struct Start {
    dz0: Cx<FloatExp>,
    dc: Cx<FloatExp>,
    /// Lambda: `1/c` für den Fluchttest.
    inv_c: Option<Cx<f64>>,
    /// Kehrwert: Pixel genau am Pol `p = 0` (V1: ESCAPED mit n = 0).
    pole: bool,
}

/// Alles, was die Pixel eines Bildes brauchen (pro Bild aufbauen; billig bis auf die
/// Umwandlung der BLA-Tabellen).
pub struct DeepContext {
    formula: crate::formula::FormulaId,
    plan: DeepPlan,
    tracks: Vec<Arc<PreparedOrbit>>,
    rebase: usize,
    /// Arbeitsmitte − Referenzpunkt (Parameterebene: Anteil von `δc`; Julia: Anteil von `δz₀`)
    offset_fe: Cx<FloatExp>,
    map: MapParams,
    spacing_fe: FloatExp,
    cos: f64,
    sin: f64,
    w: f64,
    h: f64,
    max_iter: u64,
    escape_r2: f64,
    ln_r: f64,
    degree: f64,
    want_de: bool,
    mode: NumberMode,
    bla_fe: Vec<Option<FastBla<FloatExp>>>,
    bla64: Vec<Option<FastBla<f64>>>,
    bla_eps: Vec<f64>,
    /// Lambda-Julia: `1/k` für den Fluchttest.
    inv_k: Option<Cx<f64>>,
    detect: bool,
    /// Innenerkennung (P5 §1).
    interior: bool,
    /// Julia-Modus (Ableitung `∂z/∂z₀` ab dem ersten Schritt).
    julia: bool,
    /// Grad `d` der Formel (`|f'(z)| = d·|z|^{d−1}` für alle Deep-Formeln).
    ideg: i32,
    /// Stripe (P5 §5): Parameter und Präfixsummen je Spur.
    stripe: Option<crate::stripe::StripeParams>,
    stripe_pre: Vec<Arc<Vec<f64>>>,
}

impl DeepContext {
    /// Baut den Kontext für ein Bild. `bla`: Tabelle der Startspur aus [`crate::bla::build`] (mit
    /// `dc_max_for(frame, reference)`), `None` = ohne BLA. Plan und Arbeitsort folgen aus dem Ort
    /// (`paramap::deep_capability`, `work_location`).
    pub fn new(frame: &FrameSpec, reference: &Reference, bla: Option<&BlaTable>) -> DeepContext {
        DeepContext::with_options(frame, reference, DeepOptions { bla: vec![bla], ..Default::default() })
    }

    /// Wie [`DeepContext::new`], mit schon vorbereiteter Startspur (Wiederverwendung über Bilder).
    pub fn with_prepared(frame: &FrameSpec, reference: &Reference, orb: Arc<PreparedOrbit>, bla: Option<&BlaTable>) -> DeepContext {
        let mut prepared = vec![orb];
        if let Some(j) = &reference.julia {
            prepared.push(Arc::new(PreparedOrbit::new(j.critical.clone())));
        }
        DeepContext::with_options(frame, reference, DeepOptions { prepared: Some(prepared), bla: vec![bla], ..Default::default() })
    }

    /// Wie [`DeepContext::new`], aber mit vorgegebenem Zahlentyp (Tests, Diagnose). `F64` ist nur
    /// bei Pixelabständen ≥ 2^-440 sinnvoll; `Mixed` geht in jeder Tiefe.
    pub fn with_mode(frame: &FrameSpec, reference: &Reference, bla: Option<&BlaTable>, mode: NumberMode) -> DeepContext {
        DeepContext::with_options(frame, reference, DeepOptions { bla: vec![bla], mode: Some(mode), ..Default::default() })
    }

    /// Allgemeiner Aufbau (Spuren, BLA je Spur, Arbeitsort, Detektor).
    pub fn with_options(frame: &FrameSpec, reference: &Reference, opts: DeepOptions) -> DeepContext {
        let loc = frame.location;
        let plan = deep_capability(loc).expect("Deep-Weg für diesen Ort");
        assert_eq!(reference.formula, plan.formula, "Referenz gehört zu einer anderen Formel");
        assert_eq!(reference.julia.is_some(), plan.is_julia(), "Referenz passt nicht zum Modus");
        let own_work;
        let work = match opts.work {
            Some(w) => w,
            None => {
                own_work = work_location(&plan, loc, frame.width, frame.height);
                &own_work
            }
        };
        let tracks = opts.prepared.unwrap_or_else(|| prepare_tracks(reference));
        let rebase = if plan.is_julia() { 1.min(tracks.len() - 1) } else { 0 };
        let info = plan.formula.info();
        // Arbeitsmitte − Referenzpunkt
        let ref_off = reference.offset_from(work);
        let off = CFexp { re: -ref_off.re, im: -ref_off.im, exp: ref_off.exp };
        // Pixelversatz: Param/Julia im Arbeitsraum, Kehrwert/Lambda im Ort (δp, δc)
        let px_loc = match plan.map {
            PixelMap::Param | PixelMap::Julia => work,
            PixelMap::Inverse | PixelMap::Lambda => loc,
        };
        let spacing = px_loc.spacing(frame.height);
        let (cos, sin) = px_loc.rotation_cos_sin();
        let off_fe = cx_fe(off);
        let s_work = work.spacing(frame.height).log2_abs();
        let s_min = s_work.min(spacing.log2_abs());
        let span = off_fe.abs().log2_abs().max(s_work);
        let lim = if plan.is_julia() { F64_MIN_SPACING_LOG2_JULIA } else { F64_MIN_SPACING_LOG2 };
        let auto = if s_min >= lim && span < 900.0 { NumberMode::F64 } else { NumberMode::Mixed };
        let mode = opts.mode.unwrap_or(auto);
        let mut bla_fe = Vec::with_capacity(tracks.len());
        let mut bla64 = Vec::with_capacity(tracks.len());
        let mut bla_eps = Vec::with_capacity(tracks.len());
        for i in 0..tracks.len() {
            let t = opts.bla.get(i).copied().flatten();
            bla_eps.push(t.map_or(0.0, |t| (t.epsilon_log2 as f64).exp2()));
            match (t, mode) {
                (Some(t), NumberMode::F64) if !opts.detect => {
                    bla_fe.push(None);
                    bla64.push(Some(FastBla::<f64>::from_table(t)));
                }
                (Some(t), _) => {
                    bla_fe.push(Some(FastBla::<FloatExp>::from_table(t)));
                    bla64.push(None);
                }
                (None, _) => {
                    bla_fe.push(None);
                    bla64.push(None);
                }
            }
        }
        let r = info.bailout.max(2.0);
        let (r2, ln_r, degree) = if plan.lambda_escape {
            let li = crate::formula::FormulaId::Lambda.info();
            (li.bailout * li.bailout, li.bailout.ln(), li.degree)
        } else {
            (r * r, r.ln(), info.degree)
        };
        let inv_k = match (plan.map, plan.lambda_escape) {
            (PixelMap::Julia, true) => loc.julia.map(|(a, b)| Cx::new(1.0, 0.0) / Cx::new(a, b)),
            _ => None,
        };
        DeepContext {
            formula: plan.formula,
            plan,
            tracks,
            rebase,
            offset_fe: off_fe,
            map: MapParams::new(&plan, loc),
            spacing_fe: fe_of(spacing),
            cos,
            sin,
            w: frame.width as f64,
            h: frame.height as f64,
            max_iter: loc.max_iter,
            escape_r2: r2,
            ln_r,
            degree,
            want_de: frame.want_de && crate::hp::is_power_formula(plan.formula) && plan.map == PixelMap::Param,
            mode,
            bla_fe,
            bla64,
            bla_eps,
            inv_k,
            detect: opts.detect,
            interior: opts.interior,
            julia: plan.is_julia(),
            ideg: crate::hp::power_degree(plan.formula) as i32,
            stripe: opts.stripe.map(|p| p.sanitized()),
            stripe_pre: Vec::new(),
        }
        .with_stripe_tables()
    }

    /// Präfixsummen der Stripe-Färbung je Spur (`Z_0 … Z_E`, wie die vorbereiteten Spuren).
    fn with_stripe_tables(mut self) -> DeepContext {
        if let Some(p) = self.stripe {
            self.stripe_pre = self
                .tracks
                .iter()
                .map(|t| {
                    let mut z: Vec<crate::types::OrbitZ> = t.fe.iter().map(|v| crate::hp::orbit_z_from(v.re, v.im)).collect();
                    z.truncate(t.end + 1);
                    Arc::new(p.prefix(&z))
                })
                .collect();
        }
        self
    }

    /// Stripe-Färbung eingeschaltet?
    pub fn stripe(&self) -> Option<crate::stripe::StripeParams> {
        self.stripe
    }

    /// Innenerkennung eingeschaltet?
    pub fn interior(&self) -> bool {
        self.interior
    }

    /// Gewählter Zahlentyp.
    pub fn mode(&self) -> NumberMode {
        self.mode
    }

    /// Plan (Abbildung, Rechenformel).
    pub fn plan(&self) -> DeepPlan {
        self.plan
    }

    /// Ob BLA benutzt wird.
    pub fn uses_bla(&self) -> bool {
        self.bla_fe.iter().any(|b| b.is_some()) || self.bla64.iter().any(|b| b.is_some())
    }

    /// Versatz (dx nach rechts, dy nach oben) in Pixeln, gedreht.
    #[inline]
    fn rot(&self, x: u32, y: u32) -> (f64, f64) {
        let dx = x as f64 + 0.5 - self.w / 2.0;
        let dy = self.h / 2.0 - (y as f64 + 0.5);
        (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos)
    }

    /// Startwerte des Pixels `(x, y)` nach der Abbildung des Plans.
    #[inline]
    fn start(&self, x: u32, y: u32) -> Start {
        let (rx, ry) = self.rot(x, y);
        let d = Cx::new(self.spacing_fe.scale(rx), self.spacing_fe.scale(ry));
        let zero = Cx::<FloatExp>::zero();
        match self.plan.map {
            PixelMap::Param => Start { dz0: zero, dc: self.offset_fe + d, inv_c: None, pole: false },
            PixelMap::Julia => Start { dz0: self.offset_fe + d, dc: zero, inv_c: self.inv_k, pole: false },
            PixelMap::Inverse => {
                let m = self.map.map(d);
                let pole = !(m.re.is_finite() && m.im.is_finite());
                Start { dz0: zero, dc: self.offset_fe + m, inv_c: None, pole }
            }
            PixelMap::Lambda => {
                let c = self.map.pixel_c64(d);
                let ic = Cx::new(1.0, 0.0) / c;
                Start { dz0: zero, dc: self.offset_fe + self.map.map(d), inv_c: Some(ic), pole: false }
            }
        }
    }

    fn escaped(&self, n: u64, xn: f64, dd: Option<Cx<FloatExp>>) -> RawPixel {
        let mut px = RawPixel { n: sat_u32(n), frac: smooth_frac(xn, self.ln_r, self.degree), de: 0.0, flags: flags::ESCAPED };
        if let Some(dd) = dd {
            let az = xn.sqrt();
            let den = dd.abs();
            if !den.is_zero() {
                let de = FloatExp::from_f64(az * az.ln()) / den;
                let v = de.to_f64();
                if v.is_finite() {
                    px.de = v as f32;
                    px.flags |= flags::DE_VALID;
                }
            }
        }
        px
    }

    /// Fluchttest (f64): `Some(|z|²)` (Lambda: `|½ − w/c|²`) für die Glättung.
    #[inline(always)]
    fn esc64(&self, xz: Cx<f64>, xn: f64, ic: Option<Cx<f64>>) -> Option<f64> {
        match ic {
            None => (!(xn <= self.escape_r2)).then_some(xn),
            Some(ic) => {
                let zl = lambda_z_norm(xz, ic);
                (zl > self.escape_r2).then_some(zl)
            }
        }
    }

    /// Fluchttest (floatexp), wie [`Self::esc64`].
    #[inline(always)]
    fn esc_fe(&self, xz: Cx<FloatExp>, xn: FloatExp, ic: Option<Cx<f64>>) -> Option<f64> {
        match ic {
            None => (xn > FloatExp::from_f64(self.escape_r2)).then(|| xn.to_f64()),
            Some(ic) => {
                let zl = lambda_z_norm(Cx::new(xz.re.to_f64(), xz.im.to_f64()), ic);
                (zl > self.escape_r2).then_some(zl)
            }
        }
    }

    /// Ein Pixel (Bildpixel `(x, y)`).
    pub fn pixel(&self, x: u32, y: u32, cancel: &AtomicBool) -> RawPixel {
        let mut st = TileStats::default();
        let mut aux = 0.0f32;
        with_delta!(self.formula, D => self.pixel_dispatch::<D>(x, y, &mut st, cancel, &mut aux))
    }

    /// Ein Pixel mit Glitch-Detektor: Ergebnis und Fehlerschranke Σ in Pixeln
    /// (`tiefzoom-alle-formeln.md` §2.3). Rechnet in floatexp (wie der gemischte Pfad).
    pub fn pixel_checked(&self, x: u32, y: u32, cancel: &AtomicBool) -> (RawPixel, f64) {
        let mut st = TileStats::default();
        with_delta!(self.formula, D => self.pixel_detect::<D>(&self.start(x, y), &mut st, cancel))
    }

    #[inline]
    fn pixel_dispatch<D: Delta>(&self, x: u32, y: u32, st: &mut TileStats, cancel: &AtomicBool, aux: &mut f32) -> RawPixel {
        let s = self.start(x, y);
        *aux = 0.0;
        if s.pole {
            return RawPixel { n: 0, frac: 0.0, de: 0.0, flags: flags::ESCAPED };
        }
        if self.detect {
            return self.pixel_detect::<D>(&s, st, cancel).0;
        }
        match self.mode {
            NumberMode::F64 => self.pixel_f64::<D>(&s, st, cancel, aux),
            NumberMode::Mixed => self.pixel_mixed::<D>(&s, st, cancel, aux),
        }
    }

    /// Reiner f64-Pfad.
    fn pixel_f64<D: Delta>(&self, s0: &Start, st: &mut TileStats, cancel: &AtomicBool, aux: &mut f32) -> RawPixel {
        let mut t = 0usize;
        let mut orb = &self.tracks[0].f64[..];
        let mut end = self.tracks[0].end;
        let mut lp = self.tracks[0].cycle;
        let mut bla = self.bla64[0].as_ref();
        // Stripe (P5 §5): gleitender Wert bzw. Summe, letztes t, Präfixsummen der Spur
        let sp = self.stripe;
        let (sa, sd) = sp.map_or((0.0, 1.0), |p| (p.alpha(), p.decay()));
        let mut pre: &[f64] = self.stripe_pre.first().map_or(&[], |v| &v[..]);
        let (mut ss, mut tl) = (0.0f64, 0.5f64);
        macro_rules! switch_track {
            () => {
                if t != self.rebase {
                    t = self.rebase;
                    orb = &self.tracks[t].f64[..];
                    end = self.tracks[t].end;
                    lp = self.tracks[t].cycle;
                    bla = self.bla64[t].as_ref();
                    if sp.is_some() {
                        pre = &self.stripe_pre[t][..];
                    }
                }
            };
        }
        let max = self.max_iter;
        let de = self.want_de && D::POWER > 0;
        let s = self.spacing_fe;
        let ic = s0.inv_c;
        let dc = Cx::new(s0.dc.re.to_f64(), s0.dc.im.to_f64());
        let int_on = self.interior;
        let int_first = self.julia;
        let ideg = self.ideg;
        let mut dacc = DAcc::one();
        let mut dd = Cx::<FloatExp>::zero();
        let mut z = Cx::new(s0.dz0.re.to_f64(), s0.dz0.im.to_f64());
        let mut m = 0usize;
        let mut n = 0u64;
        // Start (Julia: z₀ = p kann schon entkommen sein; Startspur evtl. sofort zu Ende)
        let xz = orb[0] + z;
        let mut xn = xz.norm();
        if let Some(en) = self.esc64(xz, xn, ic) {
            return self.escaped(0, en, None);
        }
        let mut zn = z.norm();
        if m == end || xn < zn {
            z = xz;
            zn = xn;
            switch_track!();
        }
        let mut guard = 0u32;
        while n < max {
            guard = guard.wrapping_add(1);
            if guard & 0xFFFF == 0 && is_cancelled(cancel) {
                return RawPixel { flags: flags::PENDING, ..Default::default() };
            }
            let mut jumped = false;
            if let Some(tb) = bla
                && m > 0
                && let Some((e, len)) = tb.lookup(m, zn, max - n)
            {
                z = e.apply(z, dc);
                if de {
                    dd = e.a.convert::<FloatExp>() * dd + e.b.convert::<FloatExp>().scale_by(s);
                }
                if int_on {
                    dacc.mul_fe(e.a_norm_fe());
                }
                if sp.is_some() {
                    // Sprung: P_{m+l} − (1 − α)^l·P_m (im Sprung folgt das Pixel der Referenz)
                    let dl = sd.powi(len as i32);
                    ss = dl * ss + (pre[m + len] - dl * pre[m]);
                }
                m += len;
                n += len as u64;
                st.bla_jumps += 1;
                st.bla_skipped += len as u64;
                jumped = true;
            }
            if !jumped {
                if de {
                    let zf = (orb[m] + z).convert::<FloatExp>();
                    dd = D::deriv(zf) * dd + Cx::new(s, FloatExp::zero());
                }
                // D_{n+1} = f'(z_n)·D_n; der erste Schritt (z₀ = 0, Parameterebene) zählt nicht
                if int_on && (n > 0 || int_first) {
                    dacc.step64(ideg, xn);
                }
                z = D::step(orb[m], z, dc);
                m += 1;
                n += 1;
                st.steps += 1;
            }
            let xz = orb[m] + z;
            xn = xz.norm();
            if let Some(p) = sp {
                tl = p.t(xz);
                if !jumped {
                    ss = sd * ss + sa * tl;
                }
            }
            if let Some(en) = self.esc64(xz, xn, ic) {
                st.iterations += n;
                let px = self.escaped(n, en, de.then_some(dd));
                if let Some(p) = sp {
                    *aux = p.finish(ss, tl, n, px.frac);
                }
                return px;
            }
            if int_on && dacc.below() {
                st.iterations += n;
                st.interior += 1;
                st.interior_early += 1;
                return interior_early_px(n);
            }
            zn = z.norm();
            if xn < zn {
                z = xz;
                zn = xn;
                m = 0;
                st.rebases += 1;
                switch_track!();
            } else if m == end {
                match lp {
                    // Zyklus-Schleife: z = Z_E + δz = Z_{n₀} + (δz + Δ)
                    Some(c) => {
                        z = z + c.d64;
                        zn = z.norm();
                        m = c.start;
                        st.loops += 1;
                    }
                    None => {
                        z = xz;
                        zn = xn;
                        m = 0;
                        st.rebases += 1;
                        switch_track!();
                    }
                }
            }
        }
        st.iterations += max;
        st.interior += 1;
        interior_px(max)
    }

    /// Gemischter Pfad floatexp/f64 (K5 `pixel_mixed`, verallgemeinert auf alle Delta-Formeln,
    /// Spuren und Abbildungen).
    fn pixel_mixed<D: Delta>(&self, s0: &Start, st: &mut TileStats, cancel: &AtomicBool, aux: &mut f32) -> RawPixel {
        let mut t = 0usize;
        let mut orb = &self.tracks[0].fe[..];
        let mut orb64 = &self.tracks[0].f64[..];
        let mut end = self.tracks[0].end;
        let mut lp = self.tracks[0].cycle;
        let mut bla = self.bla_fe[0].as_ref();
        // Stripe (P5 §5)
        let sp = self.stripe;
        let (sa, sd) = sp.map_or((0.0, 1.0), |p| (p.alpha(), p.decay()));
        let mut pre: &[f64] = self.stripe_pre.first().map_or(&[], |v| &v[..]);
        let (mut ss, mut tl) = (0.0f64, 0.5f64);
        macro_rules! switch_track {
            () => {
                if t != self.rebase {
                    t = self.rebase;
                    orb = &self.tracks[t].fe[..];
                    orb64 = &self.tracks[t].f64[..];
                    end = self.tracks[t].end;
                    lp = self.tracks[t].cycle;
                    bla = self.bla_fe[t].as_ref();
                    if sp.is_some() {
                        pre = &self.stripe_pre[t][..];
                    }
                }
            };
        }
        let lo = FloatExp::from_f64(LO64);
        let max = self.max_iter;
        let de = self.want_de && D::POWER > 0;
        let s = self.spacing_fe;
        let ic = s0.inv_c;
        let dc = s0.dc;
        let dc64 = Cx::new(dc.re.to_f64(), dc.im.to_f64());
        let int_on = self.interior;
        let int_first = self.julia;
        let ideg = self.ideg;
        let mut dacc = DAcc::one();
        // |z|² der vollen Bahn vor dem nächsten Schritt (Innenerkennung): f64 oder floatexp
        let mut xl64 = 0.0f64;
        let mut xl_is64 = false;
        let mut dd = Cx::<FloatExp>::zero();
        let mut z = s0.dz0;
        let mut wide = false;
        let mut z64 = Cx::<f64>::zero();
        let mut zn64 = 0.0f64;
        let mut m = 0usize;
        let mut n = 0u64;
        let xz = orb[0] + z;
        let xn = xz.norm();
        if let Some(en) = self.esc_fe(xz, xn, ic) {
            return self.escaped(0, en, None);
        }
        let mut xl_fe = xn;
        let mut zn = z.norm();
        if m == end || xn < zn {
            z = xz;
            zn = xn;
            switch_track!();
        }
        if zn > lo {
            wide = true;
            z64 = Cx::new(z.re.to_f64(), z.im.to_f64());
            zn64 = z64.norm();
        }
        // Rebasing bzw. Zyklus-Schleife nach einem floatexp-Schritt (`xz`, `xn` volle Bahn)
        macro_rules! end_fe {
            ($xz:expr, $xn:expr) => {
                zn = z.norm();
                if $xn < zn {
                    z = $xz;
                    zn = $xn;
                    m = 0;
                    st.rebases += 1;
                    switch_track!();
                } else if m == end {
                    match lp {
                        Some(c) => {
                            z = z + c.d_fe;
                            zn = z.norm();
                            m = c.start;
                            st.loops += 1;
                        }
                        None => {
                            z = $xz;
                            zn = $xn;
                            m = 0;
                            st.rebases += 1;
                            switch_track!();
                        }
                    }
                }
                if zn > lo {
                    wide = true;
                    z64 = Cx::new(z.re.to_f64(), z.im.to_f64());
                    zn64 = z64.norm();
                }
            };
        }
        let mut guard = 0u32;
        while n < max {
            guard = guard.wrapping_add(1);
            if guard & 0xFFFF == 0 && is_cancelled(cancel) {
                return RawPixel { flags: flags::PENDING, ..Default::default() };
            }
            if let Some(tb) = bla
                && m > 0
            {
                let znq = if wide { FloatExp::from_f64(zn64) } else { zn };
                if let Some((e, len)) = tb.lookup(m, znq, max - n) {
                    if wide {
                        z = z64.convert();
                        wide = false;
                    }
                    z = e.apply(z, dc);
                    if de {
                        dd = e.a * dd + e.b.scale_by(s);
                    }
                    if int_on {
                        dacc.mul_fe(e.a_norm_fe());
                    }
                    if sp.is_some() {
                        let dl = sd.powi(len as i32);
                        ss = dl * ss + (pre[m + len] - dl * pre[m]);
                    }
                    m += len;
                    n += len as u64;
                    st.bla_jumps += 1;
                    st.bla_skipped += len as u64;
                    let xz = orb[m] + z;
                    let xn = xz.norm();
                    if let Some(p) = sp {
                        tl = p.t_fe(xz);
                    }
                    if let Some(en) = self.esc_fe(xz, xn, ic) {
                        st.iterations += n;
                        let px = self.escaped(n, en, de.then_some(dd));
                        if let Some(p) = sp {
                            *aux = p.finish(ss, tl, n, px.frac);
                        }
                        return px;
                    }
                    if int_on && dacc.below() {
                        st.iterations += n;
                        st.interior += 1;
                        st.interior_early += 1;
                        return interior_early_px(n);
                    }
                    xl_fe = xn;
                    xl_is64 = false;
                    end_fe!(xz, xn);
                    continue;
                }
            }
            st.steps += 1;
            if de {
                let zf = if wide { (orb64[m] + z64).convert::<FloatExp>() } else { orb[m] + z };
                dd = D::deriv(zf) * dd + Cx::new(s, FloatExp::zero());
            }
            // D_{n+1} = f'(z_n)·D_n (einmal je Schritt, auch wenn er in floatexp wiederholt wird)
            if int_on && (n > 0 || int_first) {
                if xl_is64 {
                    dacc.step64(ideg, xl64);
                } else {
                    dacc.step_fe(ideg, xl_fe);
                }
            }
            if wide {
                let zz = D::step(orb64[m], z64, dc64);
                let zzn = zz.norm();
                if zzn > LO64 {
                    z64 = zz;
                    zn64 = zzn;
                    m += 1;
                    n += 1;
                    let xz = orb64[m] + z64;
                    let xn = xz.norm();
                    if let Some(p) = sp {
                        tl = p.t(xz);
                        ss = sd * ss + sa * tl;
                    }
                    if let Some(en) = self.esc64(xz, xn, ic) {
                        st.iterations += n;
                        let px = self.escaped(n, en, de.then_some(dd));
                        if let Some(p) = sp {
                            *aux = p.finish(ss, tl, n, px.frac);
                        }
                        return px;
                    }
                    if int_on && dacc.below() {
                        st.iterations += n;
                        st.interior += 1;
                        st.interior_early += 1;
                        return interior_early_px(n);
                    }
                    xl64 = xn;
                    xl_is64 = true;
                    if xn < zn64 {
                        z64 = xz;
                        zn64 = xn;
                        m = 0;
                        st.rebases += 1;
                        switch_track!();
                    } else if m == end {
                        match lp {
                            Some(c) => {
                                z64 = z64 + c.d64;
                                zn64 = z64.norm();
                                m = c.start;
                                st.loops += 1;
                            }
                            None => {
                                z64 = xz;
                                zn64 = xn;
                                m = 0;
                                st.rebases += 1;
                                switch_track!();
                            }
                        }
                    }
                    if zn64 <= LO64 {
                        // nach Rebasing/Schleife zu klein für den f64-Modus: zurück zu floatexp
                        z = z64.convert();
                        zn = z.norm();
                        wide = false;
                    }
                    continue;
                }
                // Ergebnis zu klein für den f64-Modus: Schritt in floatexp wiederholen
                z = z64.convert();
                wide = false;
            }
            z = D::step(orb[m], z, dc);
            m += 1;
            n += 1;
            let xz = orb[m] + z;
            let xn = xz.norm();
            if let Some(p) = sp {
                tl = p.t_fe(xz);
                ss = sd * ss + sa * tl;
            }
            if let Some(en) = self.esc_fe(xz, xn, ic) {
                st.iterations += n;
                let px = self.escaped(n, en, de.then_some(dd));
                if let Some(p) = sp {
                    *aux = p.finish(ss, tl, n, px.frac);
                }
                return px;
            }
            if int_on && dacc.below() {
                st.iterations += n;
                st.interior += 1;
                st.interior_early += 1;
                return interior_early_px(n);
            }
            xl_fe = xn;
            xl_is64 = false;
            end_fe!(xz, xn);
        }
        st.iterations += max;
        st.interior += 1;
        interior_px(max)
    }

    /// Pfad mit Glitch-Detektor (reines floatexp, gleiche Schritte wie der gemischte Pfad).
    ///
    /// `T` = Betrag der Ableitung nach dem Pixel (Julia: `|∂z/∂z₀|`, sonst `|∂z/∂c|`). Alle Formeln
    /// der Klassen K1/K2 sind lokal Ähnlichkeiten mit Spiegelungen, `|f'| = d·|z|^{d−1}`; in der
    /// Parameterebene ist `T ← |f'|·T + 1` eine obere Schranke. Zuwachs je Schritt
    /// `ε·|δ|/(T·s)` (Perturbation; BLA mit ε der Tabelle).
    fn pixel_detect<D: Delta>(&self, s0: &Start, st: &mut TileStats, cancel: &AtomicBool) -> (RawPixel, f64) {
        if s0.pole {
            return (RawPixel { n: 0, frac: 0.0, de: 0.0, flags: flags::ESCAPED }, 0.0);
        }
        let julia = self.plan.is_julia();
        let d = crate::hp::power_degree(self.formula) as i32;
        let mut t = 0usize;
        let mut orb = &self.tracks[0].fe[..];
        let mut end = self.tracks[0].end;
        let mut lp = self.tracks[0].cycle;
        let mut bla = self.bla_fe[0].as_ref();
        macro_rules! switch_track {
            () => {
                if t != self.rebase {
                    t = self.rebase;
                    orb = &self.tracks[t].fe[..];
                    end = self.tracks[t].end;
                    lp = self.tracks[t].cycle;
                    bla = self.bla_fe[t].as_ref();
                }
            };
        }
        let max = self.max_iter;
        let s = self.spacing_fe;
        let ic = s0.inv_c;
        let dc = s0.dc;
        let eps = FloatExp::from_f64(DETECT_EPS);
        let one = FloatExp::one();
        let int_on = self.interior;
        let mut dacc = DAcc::one();
        let mut tt = if julia { one } else { FloatExp::zero() };
        let mut sigma = FloatExp::zero();
        let mut z = s0.dz0;
        let mut m = 0usize;
        let mut n = 0u64;
        let flag = |px: RawPixel, sigma: FloatExp| {
            let sg = sigma.to_f64();
            let mut px = px;
            if px.flags & flags::ESCAPED != 0 && !(sg <= DETECT_TAU) {
                px.flags |= flags::APPROX;
            }
            (px, sg)
        };
        let xz = orb[0] + z;
        let mut xn = xz.norm();
        if let Some(en) = self.esc_fe(xz, xn, ic) {
            return (self.escaped(0, en, None), 0.0);
        }
        let mut zn = z.norm();
        if m == end || xn < zn {
            z = xz;
            zn = xn;
            switch_track!();
        }
        let mut guard = 0u32;
        while n < max {
            guard = guard.wrapping_add(1);
            if guard & 0xFFFF == 0 && is_cancelled(cancel) {
                return (RawPixel { flags: flags::PENDING, ..Default::default() }, 0.0);
            }
            let mut err = eps;
            let mut jumped = false;
            if let Some(tb) = bla
                && m > 0
                && let Some((e, len)) = tb.lookup(m, zn, max - n)
            {
                z = e.apply(z, dc);
                // |B| ≤ |b| + |q| (größter Singulärwert von δc ↦ b·δc + q·conj(δc))
                let bq = if e.has_q { e.b.abs() + e.q.abs() } else { e.b.abs() };
                tt = e.a.abs() * tt + if julia { FloatExp::zero() } else { bq };
                if int_on {
                    dacc.mul_fe(e.a.norm());
                }
                err = FloatExp::from_f64(self.bla_eps[t].max(DETECT_EPS));
                m += len;
                n += len as u64;
                st.bla_jumps += 1;
                st.bla_skipped += len as u64;
                jumped = true;
            }
            if !jumped {
                // |f'(z)| = d·|z|^{d−1} (volle Bahn)
                let za = (orb[m] + z).abs();
                let mut fp = za;
                for _ in 2..d {
                    fp = fp * za;
                }
                tt = fp.scale(d as f64) * tt + if julia { FloatExp::zero() } else { one };
                if int_on && (n > 0 || julia) {
                    dacc.step_fe(d, xn);
                }
                z = D::step(orb[m], z, dc);
                m += 1;
                n += 1;
                st.steps += 1;
            }
            let sig_k = tt * s;
            if sig_k.is_zero() {
                sigma = FloatExp::from_f64(f64::INFINITY);
            } else {
                sigma = sigma + err * z.abs() / sig_k;
            }
            let xz = orb[m] + z;
            xn = xz.norm();
            if let Some(en) = self.esc_fe(xz, xn, ic) {
                st.iterations += n;
                return flag(self.escaped(n, en, None), sigma);
            }
            if int_on && dacc.below() {
                st.iterations += n;
                st.interior += 1;
                st.interior_early += 1;
                return (interior_early_px(n), sigma.to_f64());
            }
            zn = z.norm();
            if xn < zn {
                z = xz;
                zn = xn;
                m = 0;
                st.rebases += 1;
                switch_track!();
            } else if m == end {
                match lp {
                    Some(c) => {
                        z = z + c.d_fe;
                        zn = z.norm();
                        m = c.start;
                        st.loops += 1;
                    }
                    None => {
                        z = xz;
                        zn = xn;
                        m = 0;
                        st.rebases += 1;
                        switch_track!();
                    }
                }
            }
        }
        st.iterations += max;
        st.interior += 1;
        (interior_px(max), sigma.to_f64())
    }
}

/// Rechnet eine Kachel über den Deep-Weg. Parallel über die Zeilen (rayon-Pool des Aufrufers).
pub fn deep_tile(
    ctx: &DeepContext,
    tile: &Tile,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<(RawImage, TileStats), Cancelled> {
    deep_tile_aux(ctx, tile, cancel, progress).map(|(img, _, st)| (img, st))
}

/// Wie [`deep_tile`], dazu der Zusatzkanal je Pixel (P5 §5, Stripe; ohne Stripe alles 0).
pub fn deep_tile_aux(
    ctx: &DeepContext,
    tile: &Tile,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<(RawImage, Vec<crate::types::RawAux>, TileStats), Cancelled> {
    let t0 = Instant::now();
    let (ow, oh) = (tile.out_width(), tile.out_height());
    let done = AtomicU64::new(0);
    type Row = (Vec<RawPixel>, Vec<crate::types::RawAux>, TileStats);
    let rows: Vec<Row> = with_delta!(ctx.formula, D => {
        (0..oh)
            .into_par_iter()
            .map(|j| {
                let mut st = TileStats::default();
                let mut row = Vec::with_capacity(ow as usize);
                let mut arow = Vec::with_capacity(ow as usize);
                for i in 0..ow {
                    if is_cancelled(cancel) {
                        break;
                    }
                    let (x, y) = tile.frame_pixel(i, j);
                    let mut a = 0.0f32;
                    row.push(ctx.pixel_dispatch::<D>(x, y, &mut st, cancel, &mut a));
                    arow.push(crate::types::RawAux { stripe: a, extra: 0.0 });
                    st.pixels += 1;
                }
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                progress(d as f32 / oh.max(1) as f32);
                (row, arow, st)
            })
            .collect()
    });
    if is_cancelled(cancel) {
        return Err(Cancelled);
    }
    let mut img = RawImage { width: ow, height: oh, pixels: Vec::with_capacity((ow * oh) as usize) };
    let mut aux = Vec::with_capacity((ow * oh) as usize);
    let mut stats = TileStats::default();
    for (row, arow, st) in rows {
        img.pixels.extend(row);
        aux.extend(arow);
        stats.add(&st);
    }
    stats.seconds = t0.elapsed().as_secs_f64();
    Ok((img, aux, stats))
}
