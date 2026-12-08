//! Hochpräzise Schritte und Referenzsätze der allgemeinen Tiefzoom-Klassen (P4 Welle C, WP3):
//! K4 (Newton, Halley) und K5 (Nova, Magnet I/II); K7 (C2) kann eigene Arme ergänzen.
//!
//! Herleitung: `docs/herleitung/k4k5-rational.md` §2–§4 (Plan `tiefzoom-alle-formeln.md` §2.1, §3, §4.3, §4.4).
//!
//! - [`HpMap`]: ein Festkomma-Schritt `z ← f(z, c)` (`fz_num::Elem`/`CFixed`, mit Division) und die
//!   **Hilfswerte** am Punkt `z`, die die Delta-Formeln relativ genau brauchen (z. B. `g'(Z)` bei
//!   Nova, `G = N/D`, `W = N'D − ND'`, `D`, `Z − 1` bei Magnet). Sie entstehen im Festkomma; nur bei
//!   großem `|z|` (dort gibt es keine Auslöschung) in floatexp.
//! - [`GenSet`]: Referenzsatz aus Spuren ([`GenTrack`]): Startspur (Bildmitte bzw. Startwert der
//!   Formel), Spuren der kritischen Punkte (Rebasing-Ziele), konstante Spuren der Wurzeln, Zyklen.
//!   Je Schritt der nächste Sonderpunkt und `W = Z − q` aus dem Festkomma.
//! - [`compute_set`]: rechnet alle Spuren (parallel), mit Abbruch und Fortschritt.
//! - [`estimate_seconds`]: Laufzeitschätzung (Produkte je Schritt × M(n)).

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen bzw. ungültig).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use rayon::prelude::*;

use fz_num::fixed::Fixed;
use fz_num::floatexp::{FloatExp, Real};
use fz_num::{CFixed, Cx, Elem};

use crate::formula::FormulaId;
use crate::frame::{Cancelled, Progress, is_cancelled};
use crate::hp::{RefPoint, orbit_z_from};
use crate::special::{self, SpecialKind};
use crate::types::{OrbitZ, SpecialRef, TrackKind};

/// Ein hochpräziser Schritt einer Formel mit Hilfswerten.
pub trait HpMap: Send + Sync {
    /// Zahl der Hilfswerte je Schritt.
    fn aux_count(&self) -> usize {
        0
    }
    /// Hängt die Hilfswerte am Punkt `z` an `aux` an (genau [`HpMap::aux_count`] Werte) und liefert
    /// `f(z)`; `None` bei Division durch 0 oder Überlauf des Festkommas (gilt als Flucht).
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed>;
    /// Fluchtradius der Spur: Ist `|Z| > R`, endet die Spur (vor dem Schritt).
    fn escape_radius(&self) -> f64;
    /// Festkomma-Produkte je Schritt (Schätzung, Division ≈ 8).
    fn products(&self) -> f64;
}

// ---- Hilfen ---------------------------------------------------------------------------------

fn cx(z: &CFixed) -> Cx<FloatExp> {
    Cx::new(z.re.to_floatexp(), z.im.to_floatexp())
}

fn oz(z: Cx<FloatExp>) -> OrbitZ {
    orbit_z_from(z.re, z.im)
}

fn ozf(z: &CFixed) -> OrbitZ {
    oz(cx(z))
}

/// `max(|re|, |im|)` als log2 (−∞ für 0).
fn mag_log2(z: &CFixed) -> f64 {
    cx(z).re.log2_abs().max(cx(z).im.log2_abs())
}

fn k(re: f64, im: f64, f: usize) -> CFixed {
    CFixed::from_f64(re, im, f)
}

/// `z · s` mit reeller Festkomma-Konstante.
fn scale_fx(e: &mut Elem, z: &CFixed, s: &Fixed) -> CFixed {
    CFixed::new(e.mul(&z.re, s), e.mul(&z.im, s))
}

/// `z · n` (kleine ganze Zahl, exakt).
fn small(z: &CFixed, n: u64) -> CFixed {
    let mut r = z.clone();
    r.mul_small(n);
    r
}

fn fe_c(z: &CFixed) -> Cx<FloatExp> {
    cx(z)
}

fn fe(v: f64) -> Cx<FloatExp> {
    Cx::new(FloatExp::from_f64(v), FloatExp::zero())
}

// ---- K4: Newton zᵈ − 1 ------------------------------------------------------------------------

/// Newton für zᵈ − 1: `N = ((d−1)/d)·z + (1/d)·z^{−(d−1)}` (ohne Überlauf).
struct NewtonPow {
    d: u32,
    k1: Fixed,
    k2: Fixed,
}

impl HpMap for NewtonPow {
    fn step(&self, e: &mut Elem, z: &CFixed, _aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        if z.is_zero() {
            return None;
        }
        let iz = e.crecip(z)?;
        // |1/z|^(d−1) < 2^60 (sonst ist N > 10¹⁰: Flucht)
        if mag_log2(&iz) * (self.d - 1) as f64 > 58.0 {
            return None;
        }
        let mut p = iz.clone();
        for _ in 2..self.d {
            p = e.cmul(&p, &iz);
        }
        let a = scale_fx(e, z, &self.k1);
        let b = scale_fx(e, &p, &self.k2);
        Some(a.add(&b))
    }
    fn escape_radius(&self) -> f64 {
        1e10
    }
    fn products(&self) -> f64 {
        8.0 + 3.0 * (self.d - 2) as f64 + 4.0
    }
}

// ---- K4: Newton z³ − 2z + 2 -------------------------------------------------------------------

/// `N = 2z/3 + h`, `h = ((4/3)z − 2)/(3z² − 2)`; Hilfswert `Q = 3Z² − 2` (Pole ±√(2/3)).
struct NewtonCycle {
    k23: Fixed,
    k43: Fixed,
}

impl HpMap for NewtonCycle {
    fn aux_count(&self) -> usize {
        1
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let f = z.frac();
        if mag_log2(z) > 16.0 {
            let zf = fe_c(z);
            aux.push(oz(zf.sqr().scale(3.0) - fe(2.0)));
            // h = ((4/3)w − 2w²)/(3 − 2w²), w = 1/z
            let w = e.crecip(z)?;
            let w2 = e.csqr(&w);
            let num = scale_fx(e, &w, &self.k43).sub(&small(&w2, 2));
            let den = k(3.0, 0.0, f).sub(&small(&w2, 2));
            let h = e.cdiv(&num, &den)?;
            return Some(scale_fx(e, z, &self.k23).add(&h));
        }
        let z2 = e.csqr(z);
        let q = small(&z2, 3).sub(&k(2.0, 0.0, f));
        aux.push(ozf(&q));
        let num = scale_fx(e, z, &self.k43).sub(&k(2.0, 0.0, f));
        let h = e.cdiv(&num, &q)?;
        Some(scale_fx(e, z, &self.k23).add(&h))
    }
    fn escape_radius(&self) -> f64 {
        1e10
    }
    fn products(&self) -> f64 {
        14.0
    }
}

// ---- K4: Newton z⁸ + 15z⁴ − 16 ----------------------------------------------------------------

/// `N = z − p/p'`, `p = z⁸ + 15z⁴ − 16`, `p' = 8z⁷ + 60z³`; Hilfswerte `P = p(Z)`, `P' = p'(Z)`.
struct Newton8;

fn n8_fe(z: Cx<FloatExp>) -> (Cx<FloatExp>, Cx<FloatExp>) {
    let z2 = z.sqr();
    let z3 = z2 * z;
    let z4 = z2.sqr();
    (z4.sqr() + z4.scale(15.0) - fe(16.0), (z4 * z3).scale(8.0) + z3.scale(60.0))
}

impl HpMap for Newton8 {
    fn aux_count(&self) -> usize {
        2
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let f = z.frac();
        if mag_log2(z) > 2.0 {
            let (p, dp) = n8_fe(fe_c(z));
            aux.push(oz(p));
            aux.push(oz(dp));
            // N = z − z(1 + 15w − 16w²)/(8 + 60w), w = 1/z⁴
            let iz = e.crecip(z)?;
            let iz2 = e.csqr(&iz);
            let w = e.csqr(&iz2);
            let w2 = e.csqr(&w);
            let num = k(1.0, 0.0, f).add(&small(&w, 15)).sub(&small(&w2, 16));
            let den = k(8.0, 0.0, f).add(&small(&w, 60));
            let q = e.cdiv(&num, &den)?;
            return Some(z.sub(&e.cmul(z, &q)));
        }
        let z2 = e.csqr(z);
        let z3 = e.cmul(&z2, z);
        let z4 = e.csqr(&z2);
        let z7 = e.cmul(&z4, &z3);
        let z8 = e.csqr(&z4);
        let p = z8.add(&small(&z4, 15)).sub(&k(16.0, 0.0, f));
        let dp = small(&z7, 8).add(&small(&z3, 60));
        aux.push(ozf(&p));
        aux.push(ozf(&dp));
        let q = e.cdiv(&p, &dp)?;
        Some(z.sub(&q))
    }
    fn escape_radius(&self) -> f64 {
        1e10
    }
    fn products(&self) -> f64 {
        20.0
    }
}

// ---- K4: Halley z³ − 1 ------------------------------------------------------------------------

/// `H = z/2 + (3/2)·z/(2z³ + 1)`; Hilfswert `D = 2Z³ + 1` (Pole 2z³ = −1).
struct Halley3;

impl HpMap for Halley3 {
    fn aux_count(&self) -> usize {
        1
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let f = z.frac();
        let half = |v: &CFixed| {
            let mut r = v.clone();
            r.scale2(-1);
            r
        };
        if mag_log2(z) > 16.0 {
            let zf = fe_c(z);
            aux.push(oz((zf.sqr() * zf).scale(2.0) + fe(1.0)));
            // z/(2z³ + 1) = w²/(2 + w³), w = 1/z
            let w = e.crecip(z)?;
            let w2 = e.csqr(&w);
            let w3 = e.cmul(&w2, &w);
            let t = e.cdiv(&w2, &k(2.0, 0.0, f).add(&w3))?;
            return Some(half(z).add(&half(&small(&t, 3))));
        }
        let z2 = e.csqr(z);
        let z3 = e.cmul(&z2, z);
        let d = small(&z3, 2).add(&k(1.0, 0.0, f));
        aux.push(ozf(&d));
        let t = e.cdiv(z, &d)?;
        Some(half(z).add(&half(&small(&t, 3))))
    }
    fn escape_radius(&self) -> f64 {
        1e10
    }
    fn products(&self) -> f64 {
        13.0
    }
}

// ---- K5: Nova ---------------------------------------------------------------------------------

/// `f = (1 − R/3)z + (R/3)/z² + c`; Hilfswert `g'(Z) = (1 − R/3) − (2R/3)/Z³`.
struct Nova {
    k1: CFixed,
    k3: CFixed,
    k2: CFixed,
    c: CFixed,
}

impl HpMap for Nova {
    fn aux_count(&self) -> usize {
        1
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let ml = mag_log2(z);
        if z.is_zero() {
            aux.push(OrbitZ::ZERO);
            return None;
        }
        if !(-20.0..=20.0).contains(&ml) {
            // keine Auslöschung: einer der Terme überwiegt
            let zf = fe_c(z);
            let iz = Cx::<FloatExp>::one() / zf;
            aux.push(oz(fe_c(&self.k1) - fe_c(&self.k2) * iz * iz.sqr()));
        }
        let iz = e.crecip(z)?;
        if mag_log2(&iz) > 30.0 {
            return None; // (R/3)/z² > 2^60: Flucht (> 10⁶)
        }
        let iz2 = e.csqr(&iz);
        if (-20.0..=20.0).contains(&ml) {
            let iz3 = e.cmul(&iz2, &iz);
            aux.push(ozf(&self.k1.sub(&e.cmul(&self.k2, &iz3))));
        }
        let a = e.cmul(&self.k1, z);
        let b = e.cmul(&self.k3, &iz2);
        Some(a.add(&b).add(&self.c))
    }
    fn escape_radius(&self) -> f64 {
        1e6
    }
    fn products(&self) -> f64 {
        17.0
    }
}

// ---- K5: Magnet I/II ---------------------------------------------------------------------------

/// Magnet I (`cubic = false`): `g = (z² + c − 1)/(2z + c − 2)`; Magnet II: `g = N₃/D₃`;
/// `f = g²`. Hilfswerte `[G, W, D, Z − 1]` mit `G = g(Z)`, `W = N'D − ND'`, `D = D(Z)`; Magnet II
/// zusätzlich `Z − G` (am doppelt kritischen Punkt 1 − c gilt `g(q) = q`, dort verschwindet der
/// Koeffizient von δ²). `W` in Faktorform: Magnet I `2(Z − 1)(Z − 1 + c)`, Magnet II
/// `3(Z − 1)²(Z − 1 + c)²`.
struct Magnet {
    cubic: bool,
    cm1: CFixed,
    cm2: CFixed,
    /// Magnet II: a = 3(c − 1), b = (c − 1)(c − 2), b + 1, 3(c − 2)
    a: CFixed,
    b: CFixed,
    b1: CFixed,
    e3: CFixed,
}

impl Magnet {
    /// (N, D, N', D') in floatexp (große |z|, ohne Auslöschung).
    fn nd_fe(&self, z: Cx<FloatExp>) -> (Cx<FloatExp>, Cx<FloatExp>, Cx<FloatExp>, Cx<FloatExp>) {
        if self.cubic {
            let (a, b, b1, e3) = (fe_c(&self.a), fe_c(&self.b), fe_c(&self.b1), fe_c(&self.e3));
            let z2 = z.sqr();
            (z2 * z + a * z + b, z2.scale(3.0) + e3 * z + b1, z2.scale(3.0) + a, z.scale(6.0) + e3)
        } else {
            let (cm1, cm2) = (fe_c(&self.cm1), fe_c(&self.cm2));
            (z.sqr() + cm1, z.scale(2.0) + cm2, z.scale(2.0), fe(2.0))
        }
    }
}

impl HpMap for Magnet {
    fn aux_count(&self) -> usize {
        if self.cubic { 5 } else { 4 }
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let f = z.frac();
        let one = k(1.0, 0.0, f);
        if mag_log2(z) > 12.0 {
            let zf = fe_c(z);
            let (n, d, dn, dd) = self.nd_fe(zf);
            aux.push(oz(n / d));
            aux.push(oz(dn * d - n * dd));
            aux.push(oz(d));
            aux.push(oz(zf - fe(1.0)));
            if self.cubic {
                aux.push(oz(zf - n / d));
            }
            return None; // weit jenseits des Fluchtradius 100
        }
        let (n, d, w) = if self.cubic {
            let z2 = e.csqr(z);
            let z3 = e.cmul(&z2, z);
            let n = z3.add(&e.cmul(&self.a, z)).add(&self.b);
            let d = small(&z2, 3).add(&e.cmul(&self.e3, z)).add(&self.b1);
            // W = 3(Z − 1)²(Z − 1 + c)²
            let u = e.cmul(&z.sub(&one), &z.add(&self.cm1));
            let w = small(&e.csqr(&u), 3);
            (n, d, w)
        } else {
            let n = e.csqr(z).add(&self.cm1);
            let d = small(z, 2).add(&self.cm2);
            // W = 2(Z − 1)(Z − 1 + c)
            let w = small(&e.cmul(&z.sub(&one), &z.add(&self.cm1)), 2);
            (n, d, w)
        };
        let g = e.cdiv(&n, &d);
        match &g {
            Some(g) => aux.push(ozf(g)),
            None => aux.push(oz(cx(&n) / cx(&d))),
        }
        aux.push(ozf(&w));
        aux.push(ozf(&d));
        aux.push(ozf(&z.sub(&one)));
        if self.cubic {
            match &g {
                Some(g) => aux.push(ozf(&z.sub(g))),
                None => aux.push(oz(cx(z) - cx(&n) / cx(&d))),
            }
        }
        let g = g?;
        if mag_log2(&g) > 30.0 {
            return None; // g² > 2^60: Flucht
        }
        Some(e.csqr(&g))
    }
    fn escape_radius(&self) -> f64 {
        100.0
    }
    fn products(&self) -> f64 {
        if self.cubic { 26.0 } else { 17.0 }
    }
}

/// Hochpräziser Schritt einer allgemeinen Formel. `c`: Parameter (Parameterebene `C`, Julia `k`),
/// bei den Newton-Formeln ohne Bedeutung. `frac`: Nachkomma-Limbs. `None` für Formeln ohne
/// allgemeinen Deep-Weg.
pub fn map_for(f: FormulaId, params: &[f64; 4], c: Option<&CFixed>, frac: usize) -> Option<Box<dyn HpMap>> {
    let mut e = Elem::new(frac);
    let one = Fixed::from_f64(1.0, frac);
    let third = |e: &mut Elem, num: f64| -> Fixed {
        // num/3 exakt gerundet
        let n = Fixed::from_f64(num, frac);
        let three = Fixed::from_f64(3.0, frac);
        e.div(&n, &three).unwrap_or_else(|| one.clone())
    };
    let inv = |e: &mut Elem, d: f64| -> Fixed { e.div(&Fixed::from_f64(1.0, frac), &Fixed::from_f64(d, frac)).expect("d ≠ 0") };
    Some(match f {
        FormulaId::Newton3 | FormulaId::Newton4 | FormulaId::Newton5 => {
            let d = match f {
                FormulaId::Newton3 => 3u32,
                FormulaId::Newton4 => 4,
                _ => 5,
            };
            let k2 = inv(&mut e, d as f64);
            let k1 = Fixed::from_f64(1.0, frac).sub(&k2);
            Box::new(NewtonPow { d, k1, k2 })
        }
        FormulaId::NewtonCycle => Box::new(NewtonCycle { k23: third(&mut e, 2.0), k43: third(&mut e, 4.0) }),
        FormulaId::Newton8 => Box::new(Newton8),
        FormulaId::Halley3 => Box::new(Halley3),
        FormulaId::Nova => {
            let r = CFixed::from_f64(params[0], params[1], frac);
            let three = CFixed::from_f64(3.0, 0.0, frac);
            let k3 = e.cdiv(&r, &three)?;
            let k1 = CFixed::from_f64(1.0, 0.0, frac).sub(&k3);
            let k2 = small(&k3, 2);
            Box::new(Nova { k1, k3, k2, c: c.cloned().unwrap_or_else(|| CFixed::zero(frac)) })
        }
        FormulaId::Magnet1 | FormulaId::Magnet2 => {
            let c = c.cloned().unwrap_or_else(|| CFixed::zero(frac));
            let cm1 = c.sub(&CFixed::from_f64(1.0, 0.0, frac));
            let cm2 = c.sub(&CFixed::from_f64(2.0, 0.0, frac));
            let a = small(&cm1, 3);
            let b = e.cmul(&cm1, &cm2);
            let b1 = b.add(&CFixed::from_f64(1.0, 0.0, frac));
            let e3 = small(&cm2, 3);
            Box::new(Magnet { cubic: f == FormulaId::Magnet2, cm1, cm2, a, b, b1, e3 })
        }
        // K7 (P4-C2): Schritte in `hp_trans.rs`
        f if crate::hp_trans::supported(f) => return crate::hp_trans::map_for(f, params, c, frac),
        _ => return None,
    })
}

/// Hat die Formel einen allgemeinen Deep-Weg (K4/K5, [`map_for`])?
pub fn supported(f: FormulaId) -> bool {
    matches!(
        f,
        FormulaId::Newton3
            | FormulaId::Newton4
            | FormulaId::Newton5
            | FormulaId::NewtonCycle
            | FormulaId::Newton8
            | FormulaId::Halley3
            | FormulaId::Nova
            | FormulaId::Magnet1
            | FormulaId::Magnet2
    )
}

/// Zahl der Hilfswerte je Schritt (ohne Rechnung).
pub fn aux_count(f: FormulaId) -> usize {
    match f {
        FormulaId::NewtonCycle | FormulaId::Halley3 | FormulaId::Nova => 1,
        FormulaId::Newton8 => 2,
        FormulaId::Magnet1 => 4,
        FormulaId::Magnet2 => 5,
        // K7 (P4-C2)
        f if crate::hp_trans::supported(f) => crate::hp_trans::aux_count(f),
        _ => 0,
    }
}

// ---- Referenzsatz -----------------------------------------------------------------------------

/// Wie eine Spur endet (Rebasing spätestens am letzten Index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackEnd {
    /// Konvergiert (Fixpunkt, Schritt < 2^(−Bits+16)): `Z_m = Z_{len−1}` für alle `m ≥ len − 1`.
    Converged,
    /// Entkommen (`|Z| > R`, Pol, Überlauf): am letzten Index Rebasing auf die Spur mit dem nächsten
    /// Startwert.
    Escaped,
    /// Längengrenze (`max_iter`, Speicher): wie `Escaped`.
    Length,
    /// Exakte Fortsetzung: `f(Z_{len−1}) = Z_m` der Spur `track`.
    Continue { track: u32, m: u32 },
    /// Periodisch: `f(Z_{len−1}) = Z_0`.
    Wrap,
}

impl TrackEnd {
    /// Muss das Pixel am letzten Index die Spur wechseln (kein Folgewert)?
    pub fn is_open(self) -> bool {
        matches!(self, TrackEnd::Escaped | TrackEnd::Length)
    }
}

/// Eine Spur eines allgemeinen Referenzsatzes.
#[derive(Clone, Debug)]
pub struct GenTrack {
    pub kind: TrackKind,
    /// `Z_0 … Z_{len−1}`.
    pub z: Vec<OrbitZ>,
    /// `aux_count` Hilfswerte je Schritt (hintereinander).
    pub aux: Vec<OrbitZ>,
    /// Nächster Sonderpunkt je Schritt (`index = u32::MAX`: keiner), `w = Z − q` aus dem Festkomma.
    pub special: Vec<SpecialRef>,
    pub end: TrackEnd,
}

impl GenTrack {
    pub fn len(&self) -> usize {
        self.z.len()
    }
    pub fn is_empty(&self) -> bool {
        self.z.is_empty()
    }
}

/// Sonderpunkt eines Referenzsatzes mit Rebasing-Ziel.
#[derive(Clone, Copy, Debug)]
pub struct GenSpecial {
    pub kind: SpecialKind,
    pub value: OrbitZ,
    /// `(Spur, Index)` mit `Z_Index = value`.
    pub target: (u32, u32),
}

/// Referenzsatz einer allgemeinen Formel (ADR 005, Welle C).
#[derive(Clone, Debug)]
pub struct GenSet {
    pub formula: FormulaId,
    /// Formelparameter (Nova: Relaxation) – Teil der Identität.
    pub params: [f64; 4],
    /// Julia-Modus bzw. Pixelebene (Pixel = Startwert, `δc = 0`).
    pub julia: bool,
    /// Startwert der Startspur (Parameterebene: `z₀` der Formel; sonst der Referenzpunkt).
    pub start: RefPoint,
    /// Parameter: Parameterebene `C` (= Referenzpunkt), Julia-Modus `k`; K4 `None`.
    pub c: Option<RefPoint>,
    pub tracks: Vec<GenTrack>,
    pub specials: Vec<GenSpecial>,
    pub aux_count: usize,
    pub frac_bits: u32,
    pub max_iter: u64,
    pub seconds: f64,
}

impl GenSet {
    /// Gespeicherte Werte (Orbit + Hilfswerte + Sonderpunkt) aller Spuren.
    pub fn values(&self) -> usize {
        self.tracks.iter().map(|t| t.z.len() * (2 + self.aux_count)).sum()
    }

    /// Decken die Spuren `max_iter` ab? Kritische Spuren müssen geendet haben (Konvergenz, Flucht,
    /// Fortsetzung, Zyklus) oder `max_iter` Werte lang sein (wie `reference::critical_covers`).
    pub fn covers(&self, max_iter: u64) -> bool {
        self.tracks
            .iter()
            .skip(1)
            .all(|t| t.end != TrackEnd::Length || t.z.len() as u64 > max_iter.min(crate::reference::DEFAULT_MAX_ORBIT_LEN - 1))
    }
}

/// Anfrage für [`compute_set`].
#[derive(Clone, Debug)]
pub struct SetRequest {
    pub formula: FormulaId,
    pub params: [f64; 4],
    /// Startwert der Startspur.
    pub start: RefPoint,
    pub c: Option<RefPoint>,
    pub julia: bool,
    pub max_iter: u64,
    /// Höchstlänge je Spur (Speicher).
    pub max_len: u64,
}

fn to_cfixed(p: &RefPoint, frac: usize) -> CFixed {
    let (re, im) = p.to_fixed(frac);
    CFixed::new(re, im)
}

/// Rechnet den Referenzsatz: alle Spuren des Spurplans (`special::plan`), parallel.
pub fn compute_set(req: &SetRequest, cancel: &AtomicBool, progress: Progress<'_>) -> Result<GenSet, Cancelled> {
    let t0 = Instant::now();
    let bits = req.start.frac_bits.max(req.c.as_ref().map_or(0, |c| c.frac_bits)).max(64);
    let frac = fz_num::fixed::limbs_for_bits(bits);
    let start = to_cfixed(&req.start.with_frac_bits(bits), frac);
    let c = req.c.as_ref().map(|c| to_cfixed(&c.with_frac_bits(bits), frac));
    let map = map_for(req.formula, &req.params, c.as_ref(), frac).expect("allgemeine Formel");
    let mut e = Elem::new(frac);
    let plan = special::plan(req.formula, &req.params, c.as_ref(), req.julia, &start, &mut e);
    let specials: Vec<(CFixed, (f64, f64))> = plan.specials.iter().map(|s| (s.value.clone(), s.value.to_f64())).collect();
    let conv_log2 = -(64.0 * frac as f64) + 16.0;
    let results: Vec<Result<GenTrack, Cancelled>> = plan
        .tracks
        .par_iter()
        .enumerate()
        .map(|(ti, spec)| {
            let mut e = Elem::new(frac);
            let max_len = if spec.constant || spec.then.is_some() {
                1
            } else if let Some(p) = spec.period {
                p as u64
            } else {
                req.max_iter.saturating_add(1).min(req.max_len.max(2))
            };
            run_track(map.as_ref(), &mut e, &spec.start, max_len, spec, &specials, conv_log2, cancel, if ti == 0 { Some(progress) } else { None })
        })
        .collect();
    let mut tracks = Vec::with_capacity(results.len());
    for r in results {
        tracks.push(r?);
    }
    let specials = plan
        .specials
        .iter()
        .map(|s| GenSpecial { kind: s.kind, value: ozf(&s.value), target: (s.target.0 as u32, s.target.1) })
        .collect();
    progress(1.0);
    Ok(GenSet {
        formula: req.formula,
        params: req.params,
        julia: req.julia,
        start: req.start.with_frac_bits(bits),
        c: req.c.as_ref().map(|c| c.with_frac_bits(bits)),
        tracks,
        specials,
        aux_count: map.aux_count(),
        frac_bits: bits,
        max_iter: req.max_iter,
        seconds: t0.elapsed().as_secs_f64(),
    })
}

#[allow(clippy::too_many_arguments)]
fn run_track(
    map: &dyn HpMap,
    e: &mut Elem,
    start: &CFixed,
    max_len: u64,
    spec: &special::TrackSpec,
    specials: &[(CFixed, (f64, f64))],
    conv_log2: f64,
    cancel: &AtomicBool,
    progress: Option<Progress<'_>>,
) -> Result<GenTrack, Cancelled> {
    let r = map.escape_radius();
    let na = map.aux_count();
    let cap = (max_len as usize).min(1 << 22);
    let mut t = GenTrack {
        kind: spec.kind,
        z: Vec::with_capacity(cap),
        aux: Vec::with_capacity(cap * na),
        special: Vec::with_capacity(if specials.is_empty() { 0 } else { cap }),
        end: TrackEnd::Length,
    };
    let mut z = start.clone();
    let mut aux = Vec::with_capacity(na);
    let mut n = 0u64;
    loop {
        if n & 1023 == 0 && n > 0 {
            if is_cancelled(cancel) {
                return Err(Cancelled);
            }
            if let Some(p) = progress
                && n & 4095 == 0
            {
                p((n as f64 / max_len.max(1) as f64).min(1.0) as f32);
            }
        }
        aux.clear();
        let (zr, zi) = z.to_f64();
        let big = !(zr.hypot(zi) <= r);
        let next = map.step(e, &z, &mut aux);
        debug_assert_eq!(aux.len(), na);
        aux.resize(na, OrbitZ::ZERO);
        t.z.push(ozf(&z));
        t.aux.extend_from_slice(&aux);
        if !specials.is_empty() {
            let (bi, _) = specials
                .iter()
                .enumerate()
                .map(|(i, s)| (i, (s.1 .0 - zr).hypot(s.1 .1 - zi)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .expect("nicht leer");
            let w = if big { OrbitZ::from_f64(zr - specials[bi].1 .0, zi - specials[bi].1 .1) } else { ozf(&z.sub(&specials[bi].0)) };
            t.special.push(SpecialRef { index: bi as u32, w });
        }
        n += 1;
        if spec.constant {
            t.end = TrackEnd::Converged;
            break;
        }
        if let Some((tt, m)) = spec.then {
            t.end = TrackEnd::Continue { track: tt as u32, m };
            break;
        }
        if spec.period.is_some_and(|p| n >= p as u64) {
            t.end = TrackEnd::Wrap;
            break;
        }
        if big {
            t.end = TrackEnd::Escaped;
            break;
        }
        let Some(nx) = next else {
            t.end = TrackEnd::Escaped;
            break;
        };
        if n >= max_len {
            t.end = TrackEnd::Length;
            break;
        }
        let d = nx.sub(&z);
        let dl = mag_log2(&d);
        z = nx;
        if dl < conv_log2 {
            t.end = TrackEnd::Converged;
            break;
        }
    }
    if let Some(p) = progress {
        p(1.0);
    }
    Ok(t)
}

/// Geschätzte Rechenzeit (s, einthreadig) eines Referenzsatzes: Spurlänge × Produkte je Schritt ×
/// M(n) (Messung K1: ≈ 0,05 µs bei 0,5 kBit, 0,17 µs bei 1 kBit, 4,5 µs bei 10 kBit) – für die
/// Startspur (die kritischen Spuren enden meist schnell und laufen parallel).
pub fn estimate_seconds(f: FormulaId, steps: u64, bits: u32) -> f64 {
    let Some(m) = map_for(f, &[1.0, 0.0, 0.0, 0.0], None, 1) else { return 0.0 };
    let kb = bits as f64 / 1024.0;
    let mn = 0.17e-6 * kb.max(0.25).powf(1.6);
    steps as f64 * m.products() * mn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;

    fn direct(f: FormulaId, z: Cx<f64>, c: Cx<f64>, r: Cx<f64>) -> Cx<f64> {
        let one = Cx::new(1.0, 0.0);
        let two = Cx::new(2.0, 0.0);
        match f {
            FormulaId::Newton3 => (z.sqr() * z).scale(2.0).add_k(1.0) / z.sqr().scale(3.0),
            FormulaId::Newton4 => z - (z.sqr().sqr() - one) / (z.sqr() * z).scale(4.0),
            FormulaId::Newton5 => z - (z.sqr().sqr() * z - one) / z.sqr().sqr().scale(5.0),
            FormulaId::NewtonCycle => z - (z.sqr() * z - z.scale(2.0) + two) / (z.sqr().scale(3.0) - two),
            FormulaId::Newton8 => {
                let z4 = z.sqr().sqr();
                z - (z4.sqr() + z4.scale(15.0) - Cx::new(16.0, 0.0)) / ((z4 * z.sqr() * z).scale(8.0) + (z.sqr() * z).scale(60.0))
            }
            FormulaId::Halley3 => {
                let z3 = z.sqr() * z;
                z * (z3 + two) / (z3.scale(2.0) + one)
            }
            FormulaId::Nova => z - r * (z.sqr() * z - one) / z.sqr().scale(3.0) + c,
            FormulaId::Magnet1 => ((z.sqr() + c - one) / (z.scale(2.0) + c - two)).sqr(),
            FormulaId::Magnet2 => {
                let c1 = c - one;
                let c2 = c - two;
                ((z.sqr() * z + (c1 * z).scale(3.0) + c1 * c2) / (z.sqr().scale(3.0) + (c2 * z).scale(3.0) + c1 * c2 + one)).sqr()
            }
            _ => unreachable!(),
        }
    }

    trait AddK {
        fn add_k(self, k: f64) -> Self;
    }
    impl AddK for Cx<f64> {
        fn add_k(self, k: f64) -> Self {
            Cx::new(self.re + k, self.im)
        }
    }

    /// Festkomma-Schritte gegen f64 (an Punkten ohne Auslöschung).
    #[test]
    fn hp_steps_match_f64() {
        let frac = 3;
        let c = Cx::new(0.31, -0.42);
        let r = Cx::new(1.0, 0.0);
        for f in [
            FormulaId::Newton3,
            FormulaId::Newton4,
            FormulaId::Newton5,
            FormulaId::NewtonCycle,
            FormulaId::Newton8,
            FormulaId::Halley3,
            FormulaId::Nova,
            FormulaId::Magnet1,
            FormulaId::Magnet2,
        ] {
            let cf = CFixed::from_f64(c.re, c.im, frac);
            let m = map_for(f, &[1.0, 0.0, 0.0, 0.0], Some(&cf), frac).unwrap();
            let mut e = Elem::new(frac);
            for z in [Cx::new(0.7, 0.4), Cx::new(-1.3, 0.2), Cx::new(3.5, -2.0), Cx::new(1e5, 3e4)] {
                let mut aux = Vec::new();
                let Some(nx) = m.step(&mut e, &CFixed::from_f64(z.re, z.im, frac), &mut aux) else {
                    assert!(matches!(f, FormulaId::Magnet1 | FormulaId::Magnet2 | FormulaId::Nova), "{f:?} {z:?}");
                    continue;
                };
                assert_eq!(aux.len(), m.aux_count());
                let want = direct(f, z, c, r);
                let (a, b) = nx.to_f64();
                let err = (a - want.re).hypot(b - want.im);
                assert!(err < 1e-12 * want.abs().max(1.0), "{f:?} z={z:?}: {a} {b} vs {want:?}");
            }
        }
    }

    #[test]
    fn newton_set_converges_to_root() {
        let req = SetRequest {
            formula: FormulaId::Newton3,
            params: [0.0; 4],
            start: RefPoint { re: dashu_int::IBig::from(3) << 200usize, im: dashu_int::IBig::from(1) << 200usize, frac_bits: 202 },
            c: None,
            julia: true,
            max_iter: 200,
            max_len: 1 << 20,
        };
        let s = compute_set(&req, &AtomicBool::new(false), &no_progress).unwrap();
        // Startspur + 3 Wurzeln
        assert_eq!(s.tracks.len(), 4);
        assert_eq!(s.tracks[0].end, TrackEnd::Converged);
        let (x, y) = s.tracks[0].z.last().unwrap().to_f64();
        assert!((x - 1.0).abs() < 1e-15 && y.abs() < 1e-15, "{x} {y}");
        assert_eq!(s.specials.len(), 3);
        assert_eq!(s.tracks[0].special.len(), s.tracks[0].z.len());
        assert!(s.tracks[1..].iter().all(|t| t.end == TrackEnd::Converged && t.z.len() == 1));
    }

    #[test]
    fn magnet_set_has_continuations() {
        let bits = 128u32;
        let one = |v: f64| dashu_int::IBig::from((v * 1024.0) as i64) << (bits as usize - 10);
        let req = SetRequest {
            formula: FormulaId::Magnet1,
            params: [0.0; 4],
            start: RefPoint { re: dashu_int::IBig::ZERO, im: dashu_int::IBig::ZERO, frac_bits: bits },
            c: Some(RefPoint { re: one(1.5), im: one(0.5), frac_bits: bits }),
            julia: false,
            max_iter: 500,
            max_len: 1 << 20,
        };
        let s = compute_set(&req, &AtomicBool::new(false), &no_progress).unwrap();
        assert_eq!(s.aux_count, 4);
        let cont: Vec<_> = s.tracks.iter().filter(|t| matches!(t.end, TrackEnd::Continue { track: 0, m: 0 })).collect();
        assert_eq!(cont.len(), 2, "{:?}", s.tracks.iter().map(|t| t.end).collect::<Vec<_>>());
        assert!(s.covers(500));
    }
}
