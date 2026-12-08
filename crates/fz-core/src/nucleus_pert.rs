//! Kernsuche per Perturbation (P5-1, Entwurf `docs/entwurf/v2-funktionen.md` §11): Ball-Periode und
//! Newton zum Minibrot-Kern relativ zu einem vorhandenen Referenzorbit, in f64/floatexp statt in
//! voller Präzision. Für Mandelbrot und Multibrot (`z^d + c`).
//!
//! - [`PertRef`]: Referenzorbit `Z_0 … Z_E` an `C` (Bignum-Punkt) mit f64-Kopie und optionaler
//!   BLA-Tabelle für den Suchradius.
//! - [`PertRef::eval`]: Orbit von `c = C + δc` per Perturbation mit Rebasing (wie ein Pixel,
//!   `render::deep`: floatexp, f64 ab `|δz| > 2^-480`, dazu „winzig-linear“ am Orbitanfang tiefer
//!   Orte), dazu die Ableitung `D = dz/dc` und auf Wunsch `L = Π f'(z_i)` (Ableitung nach `z`, für die
//!   Größe). BLA-Sprung: `δz ← A·δz + B·δc`, `D ← A·D + B`, `L ← A·L`.
//! - [`PertRef::ball_period`]: Ball-Periode eines Punkts `C + δc` (`|z_n| < r·|D_n|`), ohne BLA.
//! - [`PertRef::newton`]: Newton `δc ← δc − z_p/D_p` bis zur f64-Grenze (≈ `√p·2⁻⁵³·|δc|`); erst mit
//!   BLA (ε = 2⁻⁵⁰ je Sprung, unter der Rauschgrenze), falls nötig danach ohne.
//! - [`orbit_derivs`]: erste und zweite Ableitung, `λ`, `β` und Atom-Domäne aus einem **gespeicherten**
//!   Hochpräzisionsorbit, parallel (affine Abbildungen je Abschnitt, dann verkettet). Grundlage der
//!   Hochpräzisionsschritte `nucleus::refine_from`.
//!
//! Herleitung: `docs/herleitung/referenzorbit-perioden-newton.md` §6.

// `!(a <= b)` ist Absicht: NaN und ±inf gelten als ungültig.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rayon::prelude::*;

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real, frexp, pow2i};

use crate::bla::{self, BlaOptions, FastBla};
use crate::formula::FormulaId;
use crate::frame::{Cancelled, is_cancelled};
use crate::hp::{self, RefPoint, cx_f64, cx_fe, fe_of, fexp_of};
use crate::nucleus::NucleusError;
use crate::reference::{Reference, end_index, end_value};
use crate::render::delta::{Delta, Mandelbrot, Multibrot3, Multibrot4, Multibrot5};
use crate::types::{CFexp, Fexp, OrbitZ, ReferenceOrbit};

/// Fluchtgrenze wie in `nucleus.rs` (`|z|² > 10⁶`).
const ESCAPE_NORM: f64 = 1e6;
/// Gemischter Pfad wie `render::deep`: f64-Schritte für `|δz|² > 2^-960`.
const LO64: f64 = f64::from_bits(((1023 - 960) as u64) << 52);
/// ε der BLA-Tabelle (log2) für die Perturbationsphase: genauer als die Bilder (2^-40, ADR 004),
/// damit Newton mit BLA bis zur f64-Rauschgrenze `√p·2^-53` kommt und kein Schritt ohne BLA nötig ist.
const BLA_EPS_LOG2: i32 = -50;
/// Unterste BLA-Ebene (2⁴ = 16 Schritte; spart gegenüber Ebene 3 die Hälfte des Speichers).
const BLA_MIN_LEVEL: u32 = 4;
/// Winziger Zustand nur bei |Z_m|² > 2^-800 (|Z_m| > 2^-400 ≫ |δz| ≤ 2^-480).
const TINY_Z2: f64 = 1.5e-241; // ≈ 2^-800
/// Ab dieser Orbitlänge parallel (rayon); darunter warten Pool-Aufträge unter Fremdlast länger, als
/// die Arbeit dauert. Auch BLA lohnt erst ab hier ([`PertRef::worth_bla`]).
pub const PAR_MIN_LEN: usize = 1 << 16;

/// Komplexe Zahl `m·2^e` mit f64-Mantisse und gemeinsamem Exponenten: für Ableitungen, die den
/// f64-Bereich sprengen (`|dz/dc|` wächst bis `≈ 1/(Größe·λ)`). Renormiert, sobald `|m|` den Bereich
/// `[2^-256, 2^256]` verlässt.
#[derive(Clone, Copy, Debug)]
struct Scaled {
    m: Cx<f64>,
    e: i64,
    /// `2^-e` (die „1“ der Rekursion `D ← f'·D + 1` in Mantissen-Einheiten), 0 bei Unterlauf.
    one: f64,
}

const BIG: f64 = 1.157920892373162e77; // 2^256
const SMALL: f64 = 8.636168555094445e-78; // 2^-256

impl Scaled {
    fn zero() -> Scaled {
        Scaled { m: Cx::zero(), e: 0, one: 1.0 }
    }
    fn one() -> Scaled {
        Scaled { m: Cx::one(), e: 0, one: 1.0 }
    }

    /// `self ← f·self + 1`
    #[inline(always)]
    fn mul_add_one(&mut self, f: Cx<f64>) {
        if self.one.is_infinite() {
            // |self| < 2^-1022·|m|: neben der „+1“ vernachlässigbar
            *self = Scaled::zero();
        }
        self.m = f * self.m + Cx::new(self.one, 0.0);
        self.check();
    }

    /// `2^-e` für die „+1“ (0 bei Unterlauf, ∞ wenn `self` neben 1 verschwindet).
    #[inline]
    fn set_one(&mut self) {
        self.one = if self.e > 1074 {
            0.0
        } else if self.e < -1022 {
            f64::INFINITY
        } else {
            pow2i(-self.e as i32)
        };
    }

    /// `self ← f·self`
    #[inline(always)]
    fn mul(&mut self, f: Cx<f64>) {
        self.m = f * self.m;
        self.check();
    }

    #[inline(always)]
    fn check(&mut self) {
        let a = self.m.re.abs().max(self.m.im.abs());
        if !(a < BIG && a > SMALL) {
            self.renorm();
        }
    }

    #[cold]
    fn renorm(&mut self) {
        let a = self.m.re.abs().max(self.m.im.abs());
        if a == 0.0 {
            self.e = 0;
            self.one = 1.0;
            return;
        }
        if !a.is_finite() {
            return; // NaN/inf: Aufrufer erkennt das am Ergebnis
        }
        let k = frexp(a).1 as i64;
        let s = pow2i(-k as i32);
        self.m = Cx::new(self.m.re * s, self.m.im * s);
        self.e += k;
        self.set_one();
    }

    fn to_fe(self) -> Cx<FloatExp> {
        Cx::new(FloatExp::from_mant_exp(self.m.re, self.e), FloatExp::from_mant_exp(self.m.im, self.e))
    }

    fn from_fe(c: Cx<FloatExp>) -> Scaled {
        let (rm, re) = c.re.to_mant_exp();
        let (im, ie) = c.im.to_mant_exp();
        let e = if rm == 0.0 {
            ie
        } else if im == 0.0 {
            re
        } else {
            re.max(ie)
        };
        let sh = |m: f64, x: i64| if m == 0.0 { 0.0 } else { m * pow2i((x - e).clamp(-1100, 0) as i32) };
        let mut s = Scaled { m: Cx::new(sh(rm, re), sh(im, ie)), e: if rm == 0.0 && im == 0.0 { 0 } else { e }, one: 0.0 };
        s.set_one();
        s
    }

    /// Aus einem Orbitwert (Exponent je Komponente).
    fn from_orbit(z: OrbitZ) -> Scaled {
        Scaled::from_fe(cx_fe(z))
    }

    /// `self·b` (beide skaliert).
    #[inline(always)]
    fn mul_scaled(&mut self, b: &Scaled) {
        self.m = self.m * b.m;
        self.e += b.e;
        self.set_one();
        self.check_keep_tiny();
    }

    /// `self ← b·self + 1` (beide skaliert).
    #[inline(always)]
    fn mul_scaled_add_one(&mut self, b: &Scaled) {
        self.mul_scaled(b);
        if (self.m.re == 0.0 && self.m.im == 0.0) || self.one.is_infinite() {
            // 0·x + 1 = 1; bzw. self ≪ 1: self + 1 = 1 (relativer Fehler < 2^-760)
            *self = Scaled::one();
            return;
        }
        self.m.re += self.one;
        self.check_keep_tiny();
    }

    /// Wie `check`, aber ohne die „+1“-Rekursion (Produkte dürfen beliebig klein werden).
    #[inline(always)]
    fn check_keep_tiny(&mut self) {
        let a = self.m.re.abs().max(self.m.im.abs());
        if !(a < BIG && a > SMALL) && a != 0.0 && a.is_finite() {
            let k = frexp(a).1 as i64;
            let s = pow2i(-k as i32);
            self.m = Cx::new(self.m.re * s, self.m.im * s);
            self.e += k;
            self.set_one();
        }
    }
}

/// Abbildung eines Orbitabschnitts auf die Ableitungen: `D ↦ A·D + B` und
/// `D2 ↦ A·D2 + P·D² + Q·D + R` (zweite Ableitung `d²z/dc²`).
#[derive(Clone, Copy, Debug)]
struct Affine {
    a: Scaled,
    /// `B` als floatexp (kann neben `A` beliebig klein sein).
    b: Cx<FloatExp>,
    p: Cx<FloatExp>,
    q: Cx<FloatExp>,
    r: Cx<FloatExp>,
}

/// `a + b` (skaliert, Exponenten angeglichen).
#[inline(always)]
fn sc_add(a: Scaled, b: Scaled) -> Scaled {
    if a.m.re == 0.0 && a.m.im == 0.0 {
        return b;
    }
    if b.m.re == 0.0 && b.m.im == 0.0 {
        return a;
    }
    let (hi, lo) = if a.e >= b.e { (a, b) } else { (b, a) };
    let k = pow2i((lo.e - hi.e).max(-1100) as i32);
    let mut s = Scaled { m: hi.m + lo.m.scale(k), e: hi.e, one: 0.0 };
    s.set_one();
    s.check_keep_tiny();
    s
}

/// `a·b` (skaliert).
#[inline(always)]
fn sc_mul(a: Scaled, b: Scaled) -> Scaled {
    let mut s = a;
    s.mul_scaled(&b);
    s
}

/// `f''(z) = d(d−1)·z^{d−2}` (skaliert).
#[inline]
fn fsecond_scaled(z: OrbitZ, d: i32) -> Scaled {
    let mut p = Scaled::one();
    if d > 2 {
        let zs = Scaled::from_orbit(z);
        for _ in 2..d {
            p.mul_scaled(&zs);
        }
    }
    p.m = p.m.scale((d * (d - 1)) as f64);
    p.check_keep_tiny();
    p
}

/// `f'(z) = d·z^{d−1}` (skaliert).
#[inline]
fn fprime_scaled(z: OrbitZ, d: i32) -> Scaled {
    let zs = Scaled::from_orbit(z);
    let mut p = zs;
    for _ in 2..d {
        p.mul_scaled(&zs);
    }
    p.m = p.m.scale(d as f64);
    p.check_keep_tiny();
    p
}

/// Ableitungen am Ende eines gespeicherten Orbits `Z_0 … Z_p` (`Z_0 = 0`, `Z_1 = c`).
#[derive(Clone, Copy, Debug)]
pub struct OrbitDerivs {
    /// `Z_p`.
    pub zp: Cx<FloatExp>,
    /// `dZ_p/dc`.
    pub dzp: Cx<FloatExp>,
    /// `d²Z_p/dc²`: Krümmung, `K = d²Z_p/dc² / (2·dZ_p/dc)` ist der Maßstab der quadratischen
    /// Konvergenz (Newton: `e' ≈ K·e²`, Sekante: `e'' ≈ K·e'·e`).
    pub d2zp: Cx<FloatExp>,
    /// `λ = Π_{i=1}^{p−1} f'(Z_i)`.
    pub lambda: Cx<FloatExp>,
    /// `β = dZ_p/dc / λ = 1 + Σ_{k=1}^{p−1} 1/λ_k`.
    pub beta: Cx<FloatExp>,
    /// Atom-Domäne: `q = argmin_{1 ≤ q < p} |Z_q|` und `Z_q` (`None` für p = 1).
    pub atom: Option<(u32, Cx<FloatExp>)>,
}

/// Ableitung `dZ_p/dc`, `λ`, `β` und Atom-Domäne aus dem gespeicherten Orbit (`z.len() > p`),
/// parallel: Je Abschnitt `[a, b)` die affine Abbildung `D_b = A·D_a + B` mit `A = Π f'(Z_i)`, dann
/// verkettet (`D_1 = 1`). Rundung wie die serielle Rekursion (relativer Fehler ≈ √p·2⁻⁵³).
pub fn orbit_derivs(formula: FormulaId, z: &[OrbitZ], p: u32) -> Option<OrbitDerivs> {
    let p = p as usize;
    if p == 0 || z.len() <= p || !hp::is_power_formula(formula) {
        return None;
    }
    let d = hp::power_degree(formula) as i32;
    const CHUNK: usize = 1 << 14;
    let lo = 1usize;
    let hi = p; // f'(Z_i) für i = 1 … p−1
    let chunks: Vec<(usize, usize)> = (lo..hi.max(lo)).step_by(CHUNK).map(|a| (a, (a + CHUNK).min(hi))).collect();
    let chunk = |&(a, b): &(usize, usize)| {
            let mut aa = Scaled::one();
            let mut bb = Scaled::zero();
            let (mut pp, mut qq, mut rr) = (Scaled::zero(), Scaled::zero(), Scaled::zero());
            let mut best: Option<(f64, u32)> = None;
            for (i, &zi) in z[a..b].iter().enumerate() {
                let f = fprime_scaled(zi, d);
                // D2 ↦ f·D2 + g·D²: P ← f·P + g·A², Q ← f·Q + 2g·A·B, R ← f·R + g·B² (mit A, B vor
                // diesem Schritt)
                let g = fsecond_scaled(zi, d);
                let mut g2 = g;
                g2.m = g2.m.scale(2.0);
                pp = sc_add(sc_mul(f, pp), sc_mul(g, sc_mul(aa, aa)));
                qq = sc_add(sc_mul(f, qq), sc_mul(g2, sc_mul(aa, bb)));
                rr = sc_add(sc_mul(f, rr), sc_mul(g, sc_mul(bb, bb)));
                // D ↦ f·D + 1 nach der Abbildung des Abschnitts: A ← f·A, B ← f·B + 1
                bb.mul_scaled_add_one(&f);
                aa.mul_scaled(&f);
                let l = zi.log2_abs();
                if best.is_none_or(|(bl, _)| l < bl) {
                    best = Some((l, (a + i) as u32));
                }
            }
            (Affine { a: aa, b: bb.to_fe(), p: pp.to_fe(), q: qq.to_fe(), r: rr.to_fe() }, best)
    };
    // kurze Orbits ohne Pool (unter Fremdlast wartet ein Pool-Auftrag sonst auf freie Arbeiter)
    let parts: Vec<(Affine, Option<(f64, u32)>)> =
        if chunks.len() <= 4 { chunks.iter().map(chunk).collect() } else { chunks.par_iter().map(chunk).collect() };
    // verketten: D_1 = 1
    let mut dd = Cx::<FloatExp>::one();
    let mut d2 = Cx::<FloatExp>::zero();
    let mut lam = Scaled::one();
    let mut best: Option<(f64, u32)> = None;
    for (aff, b) in &parts {
        let a = aff.a.to_fe();
        d2 = a * d2 + aff.p * dd * dd + aff.q * dd + aff.r;
        dd = a * dd + aff.b;
        lam.mul_scaled(&aff.a);
        if let Some((l, q)) = *b
            && best.is_none_or(|(bl, _)| l < bl)
        {
            best = Some((l, q));
        }
    }
    let lambda = lam.to_fe();
    let beta = if lambda.norm().is_zero() { Cx::zero() } else { dd / lambda };
    Some(OrbitDerivs {
        zp: cx_fe(z[p]),
        dzp: dd,
        d2zp: d2,
        lambda,
        beta,
        atom: best.map(|(_, q)| (q, cx_fe(z[q as usize]))),
    })
}

/// Größe `|s| = 1/(|dZ_p/dc|·|λ|^{1/(d−1)})` (log2) und Winkel `−(arg D + arg λ/(d−1))`; gleich
/// `1/(β·λ^{d/(d−1)})` aus `nucleus.rs`, denn `dZ_p/dc = λ·β`.
pub fn size_from(dzp: Cx<FloatExp>, lambda: Cx<FloatExp>, d: u32) -> (f64, f64) {
    let k = 1.0 / (d as f64 - 1.0);
    let l2 = -(dzp.abs().log2_abs() + k * lambda.abs().log2_abs());
    let arg = |c: Cx<FloatExp>| {
        let a = c.abs();
        if a.is_zero() {
            return 0.0;
        }
        let u = c.scale_by(FloatExp::one() / a);
        u.im.to_f64().atan2(u.re.to_f64())
    };
    (l2, -(arg(dzp) + k * arg(lambda)))
}

/// Ergebnis einer Auswertung von `c = C + δc` per Perturbation.
#[derive(Clone, Copy, Debug)]
pub struct PertEval {
    /// Erreichte Iteration (Ziel, Ball-Treffer oder Flucht).
    pub n: u64,
    pub escaped: bool,
    /// Ball-Test hat bei `n` gefeuert.
    pub ball: bool,
    /// `z_n`.
    pub z: Cx<FloatExp>,
    /// `dz_n/dc`.
    pub dz: Cx<FloatExp>,
    /// `Π_{i=1}^{n−1} f'(z_i)` (nur mit `want_lambda`).
    pub lambda: Cx<FloatExp>,
    /// Ausgeführte Einzelschritte und BLA-Sprünge.
    pub steps: u64,
    pub jumps: u64,
}

/// Was [`PertRef::eval`] mitrechnet.
#[derive(Clone, Copy, Debug, Default)]
pub struct EvalOptions {
    pub use_bla: bool,
    pub want_lambda: bool,
    /// Ball-Test mit `r²` (schaltet BLA ab: der Test braucht jedes `n`).
    pub ball_r2: Option<FloatExp>,
}

/// Referenzorbit für die Kernsuche per Perturbation.
pub struct PertRef {
    formula: FormulaId,
    d: u32,
    point: RefPoint,
    orbit: Arc<ReferenceOrbit>,
    /// `Z_0 … Z_E` als f64 (Unterlauf → 0; floatexp kommt dann aus `orbit`).
    z64: Vec<Cx<f64>>,
    end: usize,
    end_fe: Cx<FloatExp>,
    bla: Option<FastBla<FloatExp>>,
    dc_max: Fexp,
    /// Hochpräzisionsorbit, aus dem dieser Bezug gebaut wurde (für die Weitergabe).
    reference: Reference,
}

impl PertRef {
    /// Baut den Bezug aus einer Referenz der Parameterebene (Mandelbrot/Multibrot). `dc_max`:
    /// größtes `|δc|` der Suche (für die BLA-Tabelle, `None` = ohne BLA). Läuft im rayon-Pool des
    /// Aufrufers. `None` für andere Formeln, Julia-Modus oder allgemeine Klassen.
    pub fn new(reference: Reference, dc_max: Option<Fexp>) -> Option<PertRef> {
        let f = reference.formula;
        if !hp::is_power_formula(f) || reference.julia.is_some() || reference.generic.is_some() || reference.orbit.z.is_empty() {
            return None;
        }
        let orbit = reference.orbit.clone();
        let end = end_index(&orbit);
        let mut z64: Vec<Cx<f64>> = if orbit.z.len() < PAR_MIN_LEN {
            orbit.z.iter().map(|&c| cx_f64(c)).collect()
        } else {
            orbit.z.par_iter().map(|&c| cx_f64(c)).collect()
        };
        let ev = end_value(&orbit);
        if orbit.period.is_some() {
            z64.push(cx_f64(ev));
        }
        z64.truncate(end + 1);
        let bla = dc_max.and_then(|dcm| {
            let t = bla::build(&orbit, dcm, &BlaOptions { epsilon_log2: BLA_EPS_LOG2, min_level: BLA_MIN_LEVEL })?;
            Some(FastBla::<FloatExp>::from_table(&t))
        });
        Some(PertRef {
            formula: f,
            d: hp::power_degree(f),
            point: reference.point.clone(),
            orbit,
            z64,
            end,
            end_fe: cx_fe(ev),
            bla,
            dc_max: dc_max.unwrap_or(Fexp::ZERO),
            reference,
        })
    }

    /// Lohnt eine BLA-Tabelle für diesen Orbit? (Erst ab [`PAR_MIN_LEN`] Werten: darunter kostet ein
    /// Newton-Schritt ohne Sprünge Zehntelmillisekunden.)
    pub fn worth_bla(reference: &Reference) -> bool {
        reference.orbit.z.len() >= PAR_MIN_LEN
    }

    /// Referenzpunkt `C`.
    pub fn point(&self) -> &RefPoint {
        &self.point
    }

    /// Die zugrunde liegende Referenz.
    pub fn reference(&self) -> &Reference {
        &self.reference
    }

    /// Endindex des Orbits (Rebasing spätestens hier).
    pub fn end(&self) -> usize {
        self.end
    }

    /// BLA-Tabelle vorhanden?
    pub fn has_bla(&self) -> bool {
        self.bla.is_some()
    }

    /// Größtes `|δc|`, für das die BLA-Tabelle gilt.
    pub fn dc_max(&self) -> Fexp {
        self.dc_max
    }

    /// Ist der Orbit vorzeitig entkommen? Dann verliert das Rebasing am Ende Genauigkeit (großes
    /// `z` am Neustart), die Ball-Tests weit dahinter sind unzuverlässig.
    pub fn escaped_early(&self) -> bool {
        self.orbit.escaped_at.is_some()
    }

    #[inline(always)]
    fn zfe(&self, m: usize) -> Cx<FloatExp> {
        if m == self.end { self.end_fe } else { cx_fe(self.orbit.z[m]) }
    }

    /// Orbit von `C + δc` über höchstens `max_n` Iterationen (siehe Moduldoku).
    pub fn eval(&self, dc: Cx<FloatExp>, max_n: u64, opts: &EvalOptions, cancel: &AtomicBool) -> Result<PertEval, Cancelled> {
        match self.formula {
            FormulaId::Mandelbrot => self.run::<Mandelbrot>(dc, max_n, opts, cancel),
            FormulaId::Multibrot3 => self.run::<Multibrot3>(dc, max_n, opts, cancel),
            FormulaId::Multibrot4 => self.run::<Multibrot4>(dc, max_n, opts, cancel),
            FormulaId::Multibrot5 => self.run::<Multibrot5>(dc, max_n, opts, cancel),
            other => panic!("{other:?}: keine Potenzformel"),
        }
    }

    /// Gemischter Pfad wie `render::deep::pixel_mixed`: Zustand `δz` in floatexp, Schritte mit
    /// `|δz| > 2^-480` in f64. Dazu ein dritter Zustand für **winzige** Abweichungen (`|δz| ≤ 2^-480`
    /// bei `|Z_m| > 2^-400`, am Orbitanfang tiefer Orte): `δz` skaliert (f64-Mantisse, eigener
    /// Exponent) und linear, `δz ← f'(Z_m)·δz + δc` (der quadratische Teil ist um mindestens 2^-80
    /// kleiner), ohne floatexp-Arithmetik. `D` und `L` skaliert (f64-Mantisse, eigener Exponent).
    fn run<Dl: Delta>(&self, dc: Cx<FloatExp>, max_n: u64, opts: &EvalOptions, cancel: &AtomicBool) -> Result<PertEval, Cancelled> {
        let orb64 = &self.z64[..];
        let end = self.end;
        let lo = FloatExp::from_f64(LO64);
        let bla = if opts.use_bla && opts.ball_r2.is_none() { self.bla.as_ref() } else { None };
        let want_l = opts.want_lambda;
        let ball = opts.ball_r2;
        let dc64 = Cx::new(dc.re.to_f64(), dc.im.to_f64());
        let esc = FloatExp::from_f64(ESCAPE_NORM);
        let mut z = Cx::<FloatExp>::zero();
        let mut zn = FloatExp::zero();
        let mut wide = false;
        let mut z64 = Cx::<f64>::zero();
        let mut zn64 = 0.0f64;
        // winziger Zustand: δz = tm·2^te, dcs = δc·2^-te
        let mut tiny = false;
        let mut tm = Cx::<f64>::zero();
        let mut te = 0i64;
        let mut dcs = Cx::<f64>::zero();
        let mut dd = Scaled::zero();
        let mut ll = Scaled::one();
        let mut m = 0usize;
        let mut n = 0u64;
        let mut steps = 0u64;
        let mut jumps = 0u64;
        // δc in Einheiten von 2^te (None: nicht darstellbar, dann kein winziger Zustand)
        let scale_dc = |te: i64| -> Option<Cx<f64>> {
            let s = |x: FloatExp| {
                let (m, e) = x.to_mant_exp();
                if m == 0.0 { 0.0 } else { m * pow2i((e - te).clamp(-1100, 1100) as i32) }
            };
            let v = Cx::new(s(dc.re), s(dc.im));
            (v.re.is_finite() && v.im.is_finite()).then_some(v)
        };
        let tiny_fe = |tm: Cx<f64>, te: i64| Cx::new(FloatExp::from_mant_exp(tm.re, te), FloatExp::from_mant_exp(tm.im, te));
        // Ball-Test: |z|² < r²·|D|² mit |D|² = |m_D|²·2^(2e)
        let ball_hit = |xn: FloatExp, dd: &Scaled| -> bool {
            match ball {
                None => false,
                Some(r2) => {
                    let dn = FloatExp::from_mant_exp(dd.m.norm(), 2 * dd.e);
                    xn < r2 * dn
                }
            }
        };
        let done = |n: u64, escaped: bool, ball: bool, z: Cx<FloatExp>, dd: Scaled, ll: Scaled, steps: u64, jumps: u64| PertEval {
            n,
            escaped,
            ball,
            z,
            dz: dd.to_fe(),
            lambda: ll.to_fe(),
            steps,
            jumps,
        };
        if max_n == 0 {
            return Ok(done(0, false, false, self.zfe(0), dd, ll, 0, 0));
        }
        // Nach einem Schritt im floatexp-Zustand: Prüfungen, Rebasing, Wechsel des Zustands.
        macro_rules! after_fe_step {
            () => {{
                let xz = self.zfe(m) + z;
                let xn = xz.norm();
                if xn > esc {
                    return Ok(done(n, true, false, xz, dd, ll, steps, jumps));
                }
                if ball_hit(xn, &dd) {
                    return Ok(done(n, false, true, xz, dd, ll, steps, jumps));
                }
                if n >= max_n {
                    return Ok(done(n, false, false, xz, dd, ll, steps, jumps));
                }
                zn = z.norm();
                if m == end || xn < zn {
                    z = xz;
                    zn = xn;
                    m = 0;
                }
                if zn > lo {
                    wide = true;
                    z64 = Cx::new(z.re.to_f64(), z.im.to_f64());
                    zn64 = z64.norm();
                } else if !zn.is_zero() && orb64[m].norm() > TINY_Z2 {
                    let s = Scaled::from_fe(z);
                    if let Some(v) = scale_dc(s.e) {
                        tiny = true;
                        tm = s.m;
                        te = s.e;
                        dcs = v;
                    }
                }
            }};
        }
        let mut guard = 0u32;
        loop {
            guard = guard.wrapping_add(1);
            if guard & 0xFFFF == 0 && is_cancelled(cancel) {
                return Err(Cancelled);
            }
            // BLA-Sprung (nur ab m ≥ 1, wie im Pixel)
            if let Some(tb) = bla
                && m > 0
            {
                let znq = if wide {
                    FloatExp::from_f64(zn64)
                } else if tiny {
                    FloatExp::from_mant_exp(tm.norm(), 2 * te)
                } else {
                    zn
                };
                if let Some((e, len)) = tb.lookup(m, znq, max_n - n) {
                    if wide {
                        z = z64.convert();
                        wide = false;
                    }
                    if tiny {
                        z = tiny_fe(tm, te);
                        tiny = false;
                    }
                    z = e.a * z + e.b * dc;
                    let dfe = e.a * dd.to_fe() + e.b;
                    dd = Scaled::from_fe(dfe);
                    if want_l {
                        let lfe = e.a * ll.to_fe();
                        ll = Scaled::from_fe(lfe);
                        ll.check_keep_tiny();
                    }
                    m += len;
                    n += len as u64;
                    jumps += 1;
                    after_fe_step!();
                    continue;
                }
            }
            steps += 1;
            if tiny {
                let zr = orb64[m];
                if zr.norm() > TINY_Z2 {
                    // f'(z_n) = f'(Z_m) bis auf 2^-80 (|δz| ≪ |Z_m|)
                    let fp = Dl::deriv(zr);
                    if n > 0 && want_l {
                        ll.mul(fp);
                    }
                    dd.mul_add_one(fp);
                    tm = fp * tm + dcs;
                    m += 1;
                    n += 1;
                    let a = tm.re.abs().max(tm.im.abs());
                    if !(a < BIG && a > SMALL) && a != 0.0 {
                        let s = Scaled::from_fe(tiny_fe(tm, te));
                        match scale_dc(s.e) {
                            Some(v) => {
                                tm = s.m;
                                te = s.e;
                                dcs = v;
                            }
                            None => {
                                z = tiny_fe(tm, te);
                                tiny = false;
                                after_fe_step!();
                                continue;
                            }
                        }
                    }
                    let xr = orb64[m];
                    let xn = xr.norm();
                    let big = te > -737 && FloatExp::from_mant_exp(tm.norm(), 2 * te) > lo;
                    if xn > TINY_Z2 && !big && m != end {
                        // z_n = Z_m + δz ≈ Z_m (relativ 2^-80)
                        if !(xn <= ESCAPE_NORM) {
                            return Ok(done(n, true, false, xr.convert(), dd, ll, steps, jumps));
                        }
                        if ball.is_some() && ball_hit(FloatExp::from_f64(xn), &dd) {
                            return Ok(done(n, false, true, xr.convert() + tiny_fe(tm, te), dd, ll, steps, jumps));
                        }
                        if n >= max_n {
                            return Ok(done(n, false, false, self.zfe(m) + tiny_fe(tm, te), dd, ll, steps, jumps));
                        }
                        continue;
                    }
                    // Rebasing, Übergang zu f64 oder winziges Z_m: weiter in floatexp
                    z = tiny_fe(tm, te);
                    tiny = false;
                    after_fe_step!();
                    continue;
                }
                z = tiny_fe(tm, te);
                tiny = false;
            }
            if wide {
                let zf = orb64[m] + z64;
                let fp = Dl::deriv(zf);
                if n > 0 && want_l {
                    ll.mul(fp);
                }
                dd.mul_add_one(fp);
                let zz = Dl::step(orb64[m], z64, dc64);
                let zzn = zz.norm();
                if zzn > LO64 {
                    z64 = zz;
                    zn64 = zzn;
                    m += 1;
                    n += 1;
                    let xz = orb64[m] + z64;
                    let xn = xz.norm();
                    if !(xn <= ESCAPE_NORM) {
                        return Ok(done(n, true, false, xz.convert(), dd, ll, steps, jumps));
                    }
                    if ball.is_some() && ball_hit(FloatExp::from_f64(xn), &dd) {
                        return Ok(done(n, false, true, xz.convert(), dd, ll, steps, jumps));
                    }
                    if n >= max_n {
                        return Ok(done(n, false, false, xz.convert(), dd, ll, steps, jumps));
                    }
                    if m == end || xn < zn64 {
                        z64 = xz;
                        zn64 = xn;
                        m = 0;
                        if zn64 <= LO64 {
                            z = z64.convert();
                            zn = z.norm();
                            wide = false;
                        }
                    }
                    continue;
                }
                // Ergebnis zu klein für f64: Schritt in floatexp wiederholen (D, L sind schon weiter)
                z = z64.convert();
                wide = false;
                z = Dl::step(self.zfe(m), z, dc);
            } else {
                let zf = self.zfe(m) + z;
                let fp = Dl::deriv(zf);
                let fp64 = Cx::new(fp.re.to_f64(), fp.im.to_f64());
                let ok64 = fp64.re.is_finite() && fp64.im.is_finite() && (fp.norm().is_zero() || fp64.norm() > 1e-300);
                if ok64 {
                    if n > 0 && want_l {
                        ll.mul(fp64);
                    }
                    dd.mul_add_one(fp64);
                } else {
                    if n > 0 && want_l {
                        ll = Scaled::from_fe(fp * ll.to_fe());
                    }
                    dd = Scaled::from_fe(fp * dd.to_fe() + Cx::one());
                }
                z = Dl::step(self.zfe(m), z, dc);
            }
            m += 1;
            n += 1;
            after_fe_step!();
        }
    }

    /// Ball-Periode von `C + δc` mit Radius `radius`: erstes `n ≤ max_iter` mit `|z_n| < r·|D_n|`
    /// (wie `nucleus::find_period`, aber per Perturbation). `None` bei Flucht oder `max_iter`.
    /// Für `δc = 0` liest es nur den gespeicherten Orbit (exakt bis zum Endindex).
    pub fn ball_period(&self, dc: Cx<FloatExp>, radius: Fexp, max_iter: u64, cancel: &AtomicBool) -> Result<Option<u32>, Cancelled> {
        let r = fe_of(radius);
        let opts = EvalOptions { use_bla: false, want_lambda: false, ball_r2: Some(r * r) };
        let ev = self.eval(dc, max_iter, &opts, cancel)?;
        Ok((ev.ball && ev.n <= u32::MAX as u64).then_some(ev.n as u32))
    }

    /// Newton zum Kern der Periode `period` ab `start` (Versatz zu `C`), siehe [`PertNewtonOptions`].
    pub fn newton(
        &self,
        start: Cx<FloatExp>,
        period: u32,
        opts: &PertNewtonOptions,
        cancel: &AtomicBool,
        on_step: &(dyn Fn(u32) + Sync),
    ) -> Result<PertNucleus, NucleusError> {
        if period == 0 {
            return Err(NucleusError::NotConverged);
        }
        let t0 = std::time::Instant::now();
        let p = period as u64;
        let eta_log2 = pert_noise_log2(period);
        let mut use_bla = opts.use_bla && self.bla.is_some();
        let mut dc = start;
        let mut last_good: Option<(Cx<FloatExp>, Cx<FloatExp>)> = None;
        let mut prev_sl = f64::INFINITY;
        let mut stagnant = 0;
        let mut polish = 0;
        let mut steps = 0u32;
        let mut stats = (0u64, 0u64);
        let max_wander = opts.max_dist_log2.map(|m| m + 24.0);
        loop {
            if steps >= opts.max_steps {
                return Err(NucleusError::NotConverged);
            }
            if is_cancelled(cancel) {
                return Err(NucleusError::Cancelled);
            }
            on_step(steps);
            let ev = self.eval(dc, p, &EvalOptions { use_bla, want_lambda: true, ball_r2: None }, cancel)?;
            steps += 1;
            stats.0 += ev.steps;
            stats.1 += ev.jumps;
            if ev.escaped || ev.n < p {
                // entkommen: letzten Schritt halbieren (Rückverfolgung wie V1)
                let Some((pdc, st)) = last_good.as_mut() else { return Err(NucleusError::Escaped) };
                *st = st.scale(0.5);
                if st.abs().log2_abs() < pdc.abs().log2_abs() - 60.0 || st.norm().is_zero() {
                    return Err(NucleusError::Escaped);
                }
                dc = *pdc - *st;
                continue;
            }
            if ev.dz.norm().is_zero() || !ev.dz.re.is_finite() {
                return Err(NucleusError::NotConverged);
            }
            let s = ev.z / ev.dz;
            let sl = s.abs().log2_abs();
            let next = dc - s;
            // Maßstab der Rauschgrenze: |δc| (Abstand des Kerns von C) bzw. der Start
            let scale = next.abs().log2_abs().max(start.abs().log2_abs());
            let rel = sl - scale;
            if let Some(w) = max_wander
                && (next - start).abs().log2_abs() > w
            {
                return Err(NucleusError::NotConverged);
            }
            let (size_log2, size_arg) = size_from(ev.dz, ev.lambda, self.d);
            let finish = |dc: Cx<FloatExp>, last: f64| PertNucleus {
                offset: dc,
                period,
                steps,
                last_step_log2: last,
                err_log2: sl.max(scale + eta_log2),
                size_log2,
                size_arg,
                seconds: t0.elapsed().as_secs_f64(),
                pert_steps: stats.0,
                bla_jumps: stats.1,
            };
            if !sl.is_finite() {
                return Ok(finish(dc, f64::NEG_INFINITY));
            }
            if use_bla {
                // mit BLA bis zur Rauschgrenze (ε = 2^-50 liegt meist darunter); reicht das nicht,
                // ohne BLA weiter (genauer)
                let floor = BLA_EPS_LOG2 as f64 + 4.0;
                if rel < eta_log2.max(floor) - 4.0 {
                    return Ok(finish(next, sl));
                }
                if rel < floor || (sl >= prev_sl - 0.5 && rel < -20.0) {
                    use_bla = false;
                    prev_sl = f64::INFINITY;
                    stagnant = 0;
                    last_good = Some((dc, s));
                    dc = next;
                    continue;
                }
            } else {
                polish += 1;
                if rel < eta_log2 - 4.0 {
                    return Ok(finish(next, sl));
                }
                if sl >= prev_sl - 0.5 && rel < -24.0 {
                    stagnant += 1;
                    if stagnant >= 2 || polish >= 4 {
                        // Rauschgrenze erreicht
                        return Ok(finish(next, sl));
                    }
                }
            }
            prev_sl = sl;
            last_good = Some((dc, s));
            dc = next;
        }
    }
}

/// Relativer Fehler (log2) von `dz/dc` bzw. der Newton-Lösung nach `p` Schritten in f64:
/// Zufallsweg `√p·2⁻⁵³`, mit Faktor 4 Reserve, höchstens 2⁻⁴⁸·… (kleine Perioden).
pub fn pert_noise_log2(period: u32) -> f64 {
    (-53.0 + 0.5 * (period.max(1) as f64).log2() + 2.0).max(-50.0)
}

/// Optionen für [`PertRef::newton`].
#[derive(Clone, Copy, Debug)]
pub struct PertNewtonOptions {
    /// Höchstzahl der Newton-Schritte (mit und ohne BLA zusammen).
    pub max_steps: u32,
    /// BLA nutzen (falls die Tabelle da ist).
    pub use_bla: bool,
    /// log2 des größten erlaubten Abstands vom Start; Newton bricht ab, wenn es mehr als 2^24-mal so
    /// weit läuft (divergiert). Die Prüfung „nah genug“ macht der Aufrufer.
    pub max_dist_log2: Option<f64>,
}

impl Default for PertNewtonOptions {
    fn default() -> Self {
        PertNewtonOptions { max_steps: 60, use_bla: true, max_dist_log2: None }
    }
}

/// Ergebnis von [`PertRef::newton`].
#[derive(Clone, Copy, Debug)]
pub struct PertNucleus {
    /// Kern − `C` (floatexp).
    pub offset: Cx<FloatExp>,
    pub period: u32,
    /// Newton-Schritte (Perturbationsauswertungen).
    pub steps: u32,
    /// log2 |letzter Newton-Schritt|.
    pub last_step_log2: f64,
    /// Geschätzter Abstand zum wahren Kern (log2): Rauschgrenze `≈ √p·2⁻⁵³·|δc|`.
    pub err_log2: f64,
    /// Größenschätzung (log2 |s|) und Drehung aus `D` und `L` der letzten Auswertung.
    pub size_log2: f64,
    pub size_arg: f64,
    pub seconds: f64,
    /// Summe der Einzelschritte und BLA-Sprünge (Diagnose).
    pub pert_steps: u64,
    pub bla_jumps: u64,
}

impl PertNucleus {
    /// Größe als Vertragswert.
    pub fn size(&self) -> Fexp {
        fexp_log2(self.size_log2)
    }
}

/// `C + δc` als hochgenauer Punkt mit `bits` Nachkommabits (δc exakt an der richtigen Bitposition).
pub fn offset_point(c: &RefPoint, dc: Cx<FloatExp>, bits: u32) -> RefPoint {
    let frac = fz_num::fixed::limbs_for_bits(bits);
    let (x, y) = c.with_frac_bits(64 * frac as u32).to_fixed(frac);
    let x = x.add(&fz_num::fixed::Fixed::from_floatexp(dc.re, frac));
    let y = y.add(&fz_num::fixed::Fixed::from_floatexp(dc.im, frac));
    RefPoint::from_fixed(&x, &y)
}

/// `a − b` als floatexp (exakte Differenz, dann gerundet).
pub fn point_diff(a: &RefPoint, b: &RefPoint) -> Cx<FloatExp> {
    let bits = a.frac_bits.max(b.frac_bits);
    let (a, b) = (a.with_frac_bits(bits), b.with_frac_bits(bits));
    cx_fe(crate::location::fixed_pair_to_cfexp(&(&a.re - &b.re), &(&a.im - &b.im), bits))
}

/// floatexp → Vertragsform.
pub fn cfexp(c: Cx<FloatExp>) -> CFexp {
    hp::cfexp_of(c)
}

/// Vertragsform → floatexp (Bequemlichkeit für Aufrufer außerhalb des Kerns).
pub fn fe(c: CFexp) -> Cx<FloatExp> {
    cx_fe(c)
}

/// log2 → Vertragswert.
pub fn fexp_log2(l: f64) -> Fexp {
    if !l.is_finite() {
        return Fexp::ZERO;
    }
    let f = l.floor();
    fexp_of(FloatExp::from_mant_exp((l - f).exp2(), f as i64))
}

/// log2 |c| (für Aufrufer ohne `fz_num::floatexp::Real`).
pub fn abs_log2(c: Cx<FloatExp>) -> f64 {
    c.abs().log2_abs()
}
