//! Hochpräzise Schritte und Spurpläne der transzendenten Klasse K7 (P4-C2): Sinus, cosh,
//! Exponential, Potenzturm (über Exponential im λ-Raum), Glynn, Newton sin, Collatz.
//!
//! Herleitung: `docs/herleitung/k7-transzendent.md` (Plan `tiefzoom-alle-formeln.md` §2.1, §2.4,
//! §4.2, §4.6). Die Schritte hängen als [`crate::hpstep::HpMap`] am allgemeinen Referenzsatz von
//! C1 ([`crate::hpstep::compute_set`]); die Pixelschleife steht in `render/delta_trans.rs`.
//!
//! **Hilfswerte je Schritt** (aus dem Festkomma, relativ genau; `OrbitZ`):
//!
//! | Formel | Hilfswerte |
//! |---|---|
//! | Sinus | `sin Z`, `cos Z`, `W = Z − (π/2 + kπ)`, `k` (reell) |
//! | cosh | `sinh Z`, `cosh Z`, `W = Z − iπk`, `k` |
//! | Exponential, Potenzturm | `e^Z` (Mantisse und Exponent getrennt gerechnet, auch für `Re Z ≪ 0`) |
//! | Glynn | `Z^e` (normiert gerechnet, relativ genau auch nahe 0) |
//! | Newton sin | `tan Z`, `1/cos² Z` (für große `|Im Z|` über `u = e^{±2iZ}`) |
//! | Collatz | `sin πZ`, `cos πZ` |
//!
//! **Spurende:** Läuft das Festkomma über (`|·| ≥ 2^62`, z. B. `sinh 50`), endet die Spur dort
//! („entkommen“, offen). Die Pixel prüfen ihre Flucht am Vollwert selbst; am offenen Ende falten sie
//! auf die kritische Spur bzw. rechnen direkt weiter.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (Spurende).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::f64::consts::{FRAC_PI_2, PI};

use dashu_int::IBig;
use fz_num::fixed::Fixed;
use fz_num::floatexp::{FloatExp, Real};
use fz_num::floatexp_fn::{ccos, cexp, csin};
use fz_num::{CFixed, Cx, Elem};

use crate::formula::FormulaId;
use crate::hp::{RefPoint, orbit_z_from};
use crate::hpstep::HpMap;
use crate::special::{Plan, TrackSpec};
use crate::types::{OrbitZ, TrackKind};

/// Formeln dieses Moduls (K7; Potenzturm rechnet im λ-Raum mit dem Exponential-Schritt).
pub fn supported(f: FormulaId) -> bool {
    matches!(
        f,
        FormulaId::Sine | FormulaId::Cosh | FormulaId::Exp | FormulaId::Tetration | FormulaId::Glynn | FormulaId::NewtonSin | FormulaId::Collatz
    )
}

/// Zahl der Hilfswerte je Schritt.
pub fn aux_count(f: FormulaId) -> usize {
    match f {
        FormulaId::Sine | FormulaId::Cosh => 4,
        FormulaId::NewtonSin | FormulaId::Collatz => 2,
        FormulaId::Exp | FormulaId::Tetration | FormulaId::Glynn => 1,
        _ => 0,
    }
}

// ---- Hilfen ---------------------------------------------------------------------------------

fn cfe(z: &CFixed) -> Cx<FloatExp> {
    Cx::new(z.re.to_floatexp(), z.im.to_floatexp())
}

fn oz(z: Cx<FloatExp>) -> OrbitZ {
    orbit_z_from(z.re, z.im)
}

fn ozf(z: &CFixed) -> OrbitZ {
    oz(cfe(z))
}

/// log2 der größeren Komponente (−∞ für 0).
fn mag_log2(z: &CFixed) -> f64 {
    let c = cfe(z);
    c.re.log2_abs().max(c.im.log2_abs())
}

/// `m · 2^k` als komplexe floatexp-Zahl.
fn scaled(m: &CFixed, k: i64) -> Cx<FloatExp> {
    let s = FloatExp::from_mant_exp(1.0, k);
    let c = cfe(m);
    Cx::new(c.re * s, c.im * s)
}

/// `k·π (+ π/2)` im Festkomma (k ganz, |k| < 2^62).
fn k_pi(e: &mut Elem, k: i64, half: bool) -> Fixed {
    let pi = e.pi();
    let mut r = pi.clone();
    r.mul_small(k.unsigned_abs());
    if k < 0 {
        r.negate();
    }
    if half {
        let mut h = CFixed::new(pi.clone(), Fixed::zero(pi.frac()));
        h.scale2(-1);
        r = r.add(&h.re);
    }
    r
}

fn kreal(k: f64) -> OrbitZ {
    OrbitZ::from_f64(k, 0.0)
}

// ---- Sinus: z' = c·sin z ---------------------------------------------------------------------

struct Sine {
    c: CFixed,
}

impl HpMap for Sine {
    fn aux_count(&self) -> usize {
        4
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let (zr, zi) = z.to_f64();
        let k = ((zr - FRAC_PI_2) / PI).round().clamp(-1e15, 1e15);
        let q = k_pi(e, k as i64, true);
        let w = CFixed::new(z.re.sub(&q), z.im.clone());
        if !(zi.abs() <= 43.0) {
            let zf = cfe(z);
            aux.extend([oz(csin(zf)), oz(ccos(zf)), ozf(&w), kreal(k)]);
            return None;
        }
        let Some((s, co)) = e.csin_cos(z) else {
            let zf = cfe(z);
            aux.extend([oz(csin(zf)), oz(ccos(zf)), ozf(&w), kreal(k)]);
            return None;
        };
        aux.extend([ozf(&s), ozf(&co), ozf(&w), kreal(k)]);
        if mag_log2(&s) + mag_log2(&self.c) > 60.0 {
            return None;
        }
        Some(e.cmul(&self.c, &s))
    }
    fn escape_radius(&self) -> f64 {
        f64::INFINITY
    }
    fn products(&self) -> f64 {
        80.0
    }
}

// ---- cosh: z' = cosh z + c -------------------------------------------------------------------

struct Cosh {
    c: CFixed,
}

impl HpMap for Cosh {
    fn aux_count(&self) -> usize {
        4
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let (zr, zi) = z.to_f64();
        let k = (zi / PI).round().clamp(-1e15, 1e15);
        let q = k_pi(e, k as i64, false);
        let w = CFixed::new(z.re.clone(), z.im.sub(&q));
        let approx = |aux: &mut Vec<OrbitZ>| {
            let zf = cfe(z);
            // sinh z = −i·sin(iz), cosh z = cos(iz)
            let iz = Cx::new(-zf.im, zf.re);
            let s = csin(iz);
            aux.extend([oz(Cx::new(s.im, -s.re)), oz(ccos(iz)), ozf(&w), kreal(k)]);
        };
        if !(zr.abs() <= 43.0) {
            approx(aux);
            return None;
        }
        let Some((sh, ch)) = e.csinh_cosh(z) else {
            approx(aux);
            return None;
        };
        aux.extend([ozf(&sh), ozf(&ch), ozf(&w), kreal(k)]);
        Some(ch.add(&self.c))
    }
    fn escape_radius(&self) -> f64 {
        f64::INFINITY
    }
    fn products(&self) -> f64 {
        80.0
    }
}

// ---- Exponential: z' = c·e^z (auch Potenzturm im λ-Raum) ---------------------------------------

struct ExpMap {
    c: CFixed,
}

impl HpMap for ExpMap {
    fn aux_count(&self) -> usize {
        1
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let (zr, _) = z.to_f64();
        if !(zr <= 50.0) {
            aux.push(oz(cexp(cfe(z))));
            return None;
        }
        let Some((m, k)) = e.cexp_parts(z) else {
            aux.push(oz(cexp(cfe(z))));
            return None;
        };
        aux.push(oz(scaled(&m, k)));
        if mag_log2(&m) + mag_log2(&self.c) + k as f64 > 60.0 {
            return None;
        }
        let mut p = e.cmul(&self.c, &m);
        if !p.scale2(k) {
            return None;
        }
        Some(p)
    }
    fn escape_radius(&self) -> f64 {
        f64::INFINITY
    }
    fn products(&self) -> f64 {
        65.0
    }
}

// ---- Glynn: z' = z^e + c ---------------------------------------------------------------------

struct Glynn {
    c: CFixed,
    ex: f64,
    exf: Fixed,
}

/// `z^e = m·2^k` (Hauptzweig, z ≠ 0), relativ genau auch für kleine |z|.
fn pow_parts(e: &mut Elem, z: &CFixed, ex: f64, exf: &Fixed) -> Option<(CFixed, i64)> {
    if ex == 1.5 {
        // z = z'·4^s mit |z'| ≈ 1: z^1,5 = z'·√z' · 8^s (gleicher Zweig: Log z = Log z' + s·ln 4)
        let l = mag_log2(z);
        let s = (l / 2.0).floor() as i64;
        let mut zp = z.clone();
        if !zp.scale2(-2 * s) {
            return None;
        }
        let r = e.csqrt(&zp);
        return Some((e.cmul(&zp, &r), 3 * s));
    }
    let lg = e.clog(z)?;
    let a = CFixed::new(e.mul(&lg.re, exf), e.mul(&lg.im, exf));
    e.cexp_parts(&a)
}

impl HpMap for Glynn {
    fn aux_count(&self) -> usize {
        1
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        if z.is_zero() {
            aux.push(OrbitZ::ZERO);
            return Some(self.c.clone());
        }
        let Some((m, k)) = pow_parts(e, z, self.ex, &self.exf) else {
            aux.push(OrbitZ::ZERO);
            return None;
        };
        aux.push(oz(scaled(&m, k)));
        if mag_log2(&m) + k as f64 > 60.0 {
            return None;
        }
        let mut p = m;
        if !p.scale2(k) {
            return None;
        }
        Some(p.add(&self.c))
    }
    fn escape_radius(&self) -> f64 {
        1000.0
    }
    fn products(&self) -> f64 {
        if self.ex == 1.5 { 18.0 } else { 210.0 }
    }
}

// ---- Newton sin: z' = z − tan z --------------------------------------------------------------

struct NewtonSin;

impl HpMap for NewtonSin {
    fn aux_count(&self) -> usize {
        2
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let f = z.frac();
        let (_, zi) = z.to_f64();
        if zi.abs() <= 20.0 {
            let Some((s, co)) = e.csin_cos(z) else {
                aux.extend([OrbitZ::ZERO, OrbitZ::ZERO]);
                return None;
            };
            let cf = cfe(&co);
            let q = if co.is_zero() { Cx::zero() } else { Cx::<FloatExp>::one() / cf.sqr() };
            let t = if co.is_zero() || mag_log2(&s) - mag_log2(&co) > 58.0 { None } else { e.cdiv(&s, &co) };
            match t {
                Some(t) => {
                    aux.extend([ozf(&t), oz(q)]);
                    Some(z.sub(&t))
                }
                None => {
                    // Pol (cos Z = 0) bzw. tan Z ≥ 2^58: Spurende
                    let tf = if co.is_zero() { Cx::zero() } else { cfe(&s) / cf };
                    aux.extend([oz(tf), oz(q)]);
                    None
                }
            }
        } else {
            // tan z = −i(u − 1)/(u + 1), u = e^{2iz} (Im z > 0); 1/cos² z = 4u/(1 + u)²
            // Im z < 0: tan z = i(u − 1)/(u + 1), u = e^{−2iz}
            let up = zi > 0.0;
            let mut a = CFixed::new(z.im.clone(), z.re.clone()); // i·z = (−Im z, Re z) → 2iz
            if up {
                a.re.negate();
            } else {
                a.im.negate();
            }
            a.mul_small(2);
            let (m, k) = e.cexp_parts(&a)?;
            let uf = scaled(&m, k);
            let one = Cx::<FloatExp>::one();
            let q = (uf.scale(4.0)) / (one + uf).sqr();
            let mut u = m;
            if !u.scale2(k) {
                aux.extend([OrbitZ::ZERO, oz(q)]);
                return None;
            }
            let one_fx = CFixed::from_f64(1.0, 0.0, f);
            let r = e.cdiv(&u.sub(&one_fx), &u.add(&one_fx))?;
            // ∓i·r
            let t = if up { CFixed::new(r.im.clone(), r.re.neg_clone()) } else { CFixed::new(r.im.neg_clone(), r.re.clone()) };
            aux.extend([ozf(&t), oz(q)]);
            Some(z.sub(&t))
        }
    }
    fn escape_radius(&self) -> f64 {
        1e10
    }
    fn products(&self) -> f64 {
        90.0
    }
}

trait NegClone {
    fn neg_clone(&self) -> Fixed;
}

impl NegClone for Fixed {
    fn neg_clone(&self) -> Fixed {
        let mut r = self.clone();
        r.negate();
        r
    }
}

// ---- Collatz: f(z) = (2 + 7z − (2 + 5z)·cos πz)/4 --------------------------------------------

struct Collatz;

impl HpMap for Collatz {
    fn aux_count(&self) -> usize {
        2
    }
    fn step(&self, e: &mut Elem, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let f = z.frac();
        let (_, zi) = z.to_f64();
        let pi = e.pi();
        let pz = CFixed::new(e.mul(&z.re, &pi), e.mul(&z.im, &pi));
        let approx = |aux: &mut Vec<OrbitZ>| {
            let p = cfe(&pz);
            aux.extend([oz(csin(p)), oz(ccos(p))]);
        };
        if !(zi.abs() <= 13.5) {
            approx(aux);
            return None;
        }
        let Some((s, co)) = e.csin_cos(&pz) else {
            approx(aux);
            return None;
        };
        aux.extend([ozf(&s), ozf(&co)]);
        let two = CFixed::from_f64(2.0, 0.0, f);
        let mut t = z.clone();
        t.mul_small(5);
        let t = t.add(&two);
        if mag_log2(&t) + mag_log2(&co) > 60.0 {
            return None;
        }
        let p = e.cmul(&t, &co);
        let mut r = z.clone();
        r.mul_small(7);
        let mut r = r.add(&two).sub(&p);
        r.scale2(-2);
        Some(r)
    }
    fn escape_radius(&self) -> f64 {
        1e4
    }
    fn products(&self) -> f64 {
        90.0
    }
}

/// Hochpräziser Schritt einer K7-Formel. `c`: Parameter (Parameterebene `C`, Julia `k`; Potenzturm
/// `λ = Log C`; Glynn der feste Parameter); bei Newton sin und Collatz ohne Bedeutung.
pub fn map_for(f: FormulaId, params: &[f64; 4], c: Option<&CFixed>, frac: usize) -> Option<Box<dyn HpMap>> {
    let c = c.cloned().unwrap_or_else(|| CFixed::zero(frac));
    Some(match f {
        FormulaId::Sine => Box::new(Sine { c }),
        FormulaId::Cosh => Box::new(Cosh { c }),
        FormulaId::Exp | FormulaId::Tetration => Box::new(ExpMap { c }),
        FormulaId::Glynn => {
            let ex = glynn_exponent(params);
            Box::new(Glynn { c, ex, exf: Fixed::from_f64(ex, frac + 1) })
        }
        FormulaId::NewtonSin => Box::new(NewtonSin),
        FormulaId::Collatz => Box::new(Collatz),
        _ => return None,
    })
}

/// Glynn-Exponent aus den Formelparametern (Standard 1,5).
pub fn glynn_exponent(params: &[f64; 4]) -> f64 {
    if params[0].is_finite() && params[0] > 0.0 { params[0] } else { 1.5 }
}

/// Startwert der Parameterebene: Sinus π/2, sonst 0 (`formeln.md` §3), mit `bits` Nachkommabits.
pub fn param_start(f: FormulaId, bits: u32) -> RefPoint {
    if f == FormulaId::Sine {
        let frac = fz_num::fixed::limbs_for_bits(bits);
        let mut e = Elem::new(frac);
        let h = k_pi(&mut e, 0, true);
        return RefPoint { re: h.to_ibig(bits), im: IBig::ZERO, frac_bits: bits };
    }
    RefPoint { re: IBig::ZERO, im: IBig::ZERO, frac_bits: bits }
}

/// Ergänzt den Spurplan (Spur 0 = Startspur ist schon angelegt): Orbits der singulären Werte als
/// Rebasing-Ziele (Plan §2.4, §4.6). Die Ziele wählt die Pixelschleife über die Spurart
/// (`Critical(0)`: Orbit von π/2 bzw. 0, `Critical(1)`: cosh-Orbit von iπ); in der Parameterebene
/// ist die Startspur selbst der kritische Orbit (Sinus ab π/2, cosh und Exponential ab 0).
pub fn extend_plan(f: FormulaId, julia: bool, p: &mut Plan, e: &mut Elem) {
    let fr = e.frac();
    let orbit = |kind: TrackKind, start: CFixed| TrackSpec { kind, start, then: None, constant: false, period: None };
    let zero = CFixed::zero(fr);
    match f {
        FormulaId::Sine if julia => {
            let h = k_pi(e, 0, true);
            p.tracks.push(orbit(TrackKind::Critical(0), CFixed::new(h, Fixed::zero(fr))));
        }
        FormulaId::Cosh => {
            if julia {
                p.tracks.push(orbit(TrackKind::Critical(0), zero));
            }
            let pi = e.pi();
            p.tracks.push(orbit(TrackKind::Critical(1), CFixed::new(Fixed::zero(fr), pi)));
        }
        FormulaId::Exp | FormulaId::Tetration | FormulaId::Glynn if julia || f == FormulaId::Glynn => {
            p.tracks.push(orbit(TrackKind::Critical(0), zero));
        }
        _ => {}
    }
}

/// Potenzturm (Plan §4.2): `λ = Log c` im Festkomma (Hauptzweig), `bits` Nachkommabits; `None` für
/// `c = 0`.
pub fn tetration_lambda(c: &RefPoint, bits: u32) -> Option<RefPoint> {
    let frac = fz_num::fixed::limbs_for_bits(bits);
    let mut e = Elem::new(frac);
    let (re, im) = c.with_frac_bits(bits).to_fixed(frac);
    let z = CFixed::new(re, im);
    if z.is_zero() {
        return None;
    }
    let l = e.clog(&z)?;
    Some(RefPoint { re: l.re.to_ibig(bits), im: l.im.to_ibig(bits), frac_bits: bits })
}

/// Referenzpunkt und Parameter eines K7-Orts (Anfrage an [`crate::hpstep::compute_set`]) mit
/// `bits` Nachkommabits; `ref_point`: Referenzpunkt im Raum des Orts (Parameterebene: `C`, Pixelebene
/// bzw. Julia-Modus: `z₀`), meist die Bildmitte.
///
/// - Parameterebene (Sinus, cosh, Exponential): Startwert der Formel, `c = C`.
/// - Julia-Modus und Pixelebene (Glynn, Newton sin, Collatz): Start `z₀`, `c` = Julia-Parameter
///   (Glynn: Standard −0,2), bei Newton sin und Collatz keiner.
/// - Potenzturm: Exponential im λ-Raum, Start 0, `c = λ = Log C` (`None` für `C = 0`).
pub fn trans_request(loc: &crate::location::Location, ref_point: &RefPoint, bits: u32) -> Option<crate::hpstep::SetRequest> {
    let f = loc.formula;
    if !supported(f) {
        return None;
    }
    let info = f.info();
    let julia = info.pixel_is_z0 || (info.julia_capable && loc.julia.is_some());
    let bits = bits.max(ref_point.frac_bits).max(loc.julia_bits());
    let jc = || -> Option<RefPoint> {
        let (re, im) = loc.julia_fixed(bits).or_else(|| {
            (f == FormulaId::Glynn).then(|| {
                let (a, b) = info.default_julia;
                (crate::location::f64_scaled_to_fixed(a, 0, bits), crate::location::f64_scaled_to_fixed(b, 0, bits))
            })
        })?;
        Some(RefPoint { re, im, frac_bits: bits })
    };
    let (start, c, julia) = match f {
        FormulaId::Tetration => (param_start(f, bits), Some(tetration_lambda(ref_point, bits)?), false),
        FormulaId::NewtonSin | FormulaId::Collatz => (ref_point.with_frac_bits(bits), None, true),
        _ if julia => (ref_point.with_frac_bits(bits), jc(), true),
        _ => (param_start(f, bits), Some(ref_point.with_frac_bits(bits)), false),
    };
    let max_iter = loc.max_iter + u64::from(f == FormulaId::Tetration);
    Some(crate::hpstep::SetRequest {
        formula: f,
        params: loc.params,
        start,
        c,
        julia,
        max_iter,
        max_len: crate::reference::DEFAULT_MAX_ORBIT_LEN,
    })
}


/// Bits eines K7-Referenzsatzes: `log2(Zoom) + log2(H) + 64 + 40` (Potenzturm: Zoom im λ-Raum,
/// `·|C|`), mindestens die des Referenzpunkts.
pub fn reference_bits(loc: &crate::location::Location, point: &RefPoint, height: u32) -> u32 {
    let mut z = loc.zoom_log2;
    if loc.formula == FormulaId::Tetration {
        let (a, b) = point.to_f64();
        let m = a.hypot(b);
        if m > 0.0 && m.is_finite() {
            z = z.max(z + m.log2());
        }
    }
    (crate::location::bits_for_zoom(z, height) + 40).max(point.frac_bits)
}

/// Referenz eines K7-Orts am Referenzpunkt `point` (Parameterebene `C`, sonst `z₀`): Referenzsatz
/// über [`crate::hpstep::compute_set`] (`Reference::generic`), dazu die Startspur als `orbit`
/// (Auskunft: Länge, Flucht).
pub fn compute_reference(
    loc: &crate::location::Location,
    point: &RefPoint,
    height: u32,
    cancel: &std::sync::atomic::AtomicBool,
    progress: crate::frame::Progress<'_>,
) -> Result<crate::reference::Reference, crate::frame::Cancelled> {
    let t0 = std::time::Instant::now();
    let f = loc.formula;
    let bits = reference_bits(loc, point, height);
    let mut point = point.with_frac_bits(bits);
    if f == FormulaId::Tetration && point.re == IBig::ZERO && point.im == IBig::ZERO {
        // Log 0 gibt es nicht: Referenz ein ulp daneben (der Pixel bei 0 ist innen, wie V1)
        point.re = IBig::ONE;
    }
    let req = trans_request(loc, &point, bits).expect("K7-Formel");
    let set = crate::hpstep::compute_set(&req, cancel, progress)?;
    let t = &set.tracks[0];
    let (mut max_log2, mut min_log2) = (f64::NEG_INFINITY, f64::INFINITY);
    for v in t.z.iter().skip(1) {
        let l = v.log2_abs();
        if l.is_finite() {
            max_log2 = max_log2.max(l);
            min_log2 = min_log2.min(l);
        }
    }
    let escaped_at = (t.end == crate::hpstep::TrackEnd::Escaped).then(|| (t.z.len() - 1) as u32);
    let orbit = crate::types::ReferenceOrbit {
        formula: f,
        z: t.z.clone(),
        period: None,
        escaped_at,
        ref_offset: point.offset_from(loc),
        max_log2,
        min_log2: if min_log2.is_finite() { min_log2 } else { f64::NEG_INFINITY },
        cycle: None,
    };
    Ok(crate::reference::Reference {
        formula: f,
        point,
        orbit: std::sync::Arc::new(orbit),
        julia: None,
        kind: crate::reference::RefKind::Given,
        max_iter: loc.max_iter,
        ball_period: None,
        ball_quotient_log2: None,
        seconds: t0.elapsed().as_secs_f64(),
        threads: 1,
        generic: Some(std::sync::Arc::new(set)),
    })
}

/// Wiederverwendung eines K7-Referenzsatzes (wie `reference::check_reuse`): gleiche Formel und
/// Parameter, gleicher Modus, gleicher fester Parameter (Julia `k`, Glynn `c`), kritische Spuren
/// lang genug, Präzision, Abstand ≤ 4 halbe Diagonalen.
pub fn check_reuse(
    r: &crate::reference::Reference,
    g: &crate::hpstep::GenSet,
    frame: &crate::frame::FrameSpec,
) -> Result<(), crate::reference::ReuseRefusal> {
    use crate::reference::ReuseRefusal as R;
    let loc = frame.location;
    let f = loc.formula;
    if g.formula != f {
        return Err(R::Formula);
    }
    if g.params != loc.params {
        return Err(R::Formula);
    }
    let info = f.info();
    let julia = info.pixel_is_z0 || (info.julia_capable && loc.julia.is_some());
    if g.julia != julia {
        return Err(R::Julia);
    }
    if julia
        && !matches!(f, FormulaId::NewtonSin | FormulaId::Collatz)
        && let Some(c) = &g.c
    {
        let want = loc.julia_fixed(c.frac_bits).or_else(|| {
            (f == FormulaId::Glynn).then(|| {
                let (a, b) = info.default_julia;
                (crate::location::f64_scaled_to_fixed(a, 0, c.frac_bits), crate::location::f64_scaled_to_fixed(b, 0, c.frac_bits))
            })
        });
        if want != Some((c.re.clone(), c.im.clone())) {
            return Err(R::Julia);
        }
        if c.frac_bits < loc.julia_bits() {
            return Err(R::Precision);
        }
    }
    if !g.covers(loc.max_iter + u64::from(f == FormulaId::Tetration)) {
        return Err(R::CriticalTooShort);
    }
    if r.point.frac_bits < reference_bits(loc, &r.point, frame.height) {
        return Err(R::Precision);
    }
    let off = r.point.offset_from(loc);
    let lim = frame.half_diagonal().log2_abs() + crate::reference::REUSE_MAX_DISTANCE.log2();
    if off.log2_abs() > lim + 0.5 {
        return Err(R::TooFar);
    }
    Ok(())
}

/// Direkter Schritt in floatexp (Wahrheit/Überlauf): `f(z)` für Parameter `c`.
pub fn direct_fe(f: FormulaId, z: Cx<FloatExp>, c: Cx<FloatExp>, ex: f64) -> Cx<FloatExp> {
    match f {
        FormulaId::Sine => c * csin(z),
        FormulaId::Cosh => {
            let iz = Cx::new(-z.im, z.re);
            ccos(iz) + c
        }
        FormulaId::Exp | FormulaId::Tetration => c * cexp(z),
        FormulaId::Glynn => {
            if z.re.is_zero() && z.im.is_zero() {
                c
            } else {
                let l = fz_num::floatexp_fn::clog(z);
                cexp(l.scale(ex)) + c
            }
        }
        FormulaId::NewtonSin => z - csin(z) / ccos(z),
        FormulaId::Collatz => {
            let pz = z.scale(PI);
            let two = Cx::new(FloatExp::from_f64(2.0), FloatExp::zero());
            (two + z.scale(7.0) - (two + z.scale(5.0)) * ccos(pz)).scale(0.25)
        }
        _ => z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c64(z: &CFixed) -> Cx<f64> {
        let (a, b) = z.to_f64();
        Cx::new(a, b)
    }

    fn direct(f: FormulaId, z: Cx<f64>, c: Cx<f64>) -> Cx<f64> {
        let r = direct_fe(f, z.convert(), c.convert(), 1.5);
        Cx::new(r.re.to_f64(), r.im.to_f64())
    }

    /// Festkomma-Schritte gegen f64; Hilfswerte gegen ihre Definition.
    #[test]
    fn k7_steps_match_f64() {
        let frac = 3;
        let c = Cx::new(0.91, -0.37);
        let cf = CFixed::from_f64(c.re, c.im, frac);
        for f in [FormulaId::Sine, FormulaId::Cosh, FormulaId::Exp, FormulaId::Glynn, FormulaId::NewtonSin, FormulaId::Collatz] {
            let m = map_for(f, &[1.5, 0.0, 0.0, 0.0], Some(&cf), frac).unwrap();
            let mut e = Elem::new(frac);
            for z in [Cx::new(0.7, 0.4), Cx::new(-1.3, 0.2), Cx::new(3.5, -2.0), Cx::new(2.1, 25.0), Cx::new(-0.3, -24.0)] {
                let zf = CFixed::from_f64(z.re, z.im, frac);
                let mut aux = Vec::new();
                let nx = m.step(&mut e, &zf, &mut aux);
                assert_eq!(aux.len(), m.aux_count(), "{f:?}");
                let want = direct(f, z, c);
                if let Some(nx) = &nx {
                    let got = c64(nx);
                    let err = (got - want).abs();
                    assert!(err < 1e-12 * want.abs().max(1.0), "{f:?} z={z:?}: {got:?} vs {want:?}");
                }
                let zz = z.convert::<FloatExp>();
                let h = |o: &OrbitZ| crate::hp::cx_f64(*o);
                match f {
                    FormulaId::Sine if nx.is_some() => {
                        let s = csin(zz);
                        assert!((h(&aux[0]) - Cx::new(s.re.to_f64(), s.im.to_f64())).abs() < 1e-12 * s.abs().to_f64());
                        let k = h(&aux[3]).re;
                        let w = h(&aux[2]);
                        assert!((w.re - (z.re - FRAC_PI_2 - k * PI)).abs() < 1e-12 && w.re.abs() <= FRAC_PI_2 + 1e-12);
                    }
                    FormulaId::Cosh if nx.is_some() => {
                        let k = h(&aux[3]).re;
                        let w = h(&aux[2]);
                        assert!((w.im - (z.im - k * PI)).abs() < 1e-12 && w.im.abs() <= FRAC_PI_2 + 1e-12);
                    }
                    FormulaId::NewtonSin => {
                        let t = csin(zz) / ccos(zz);
                        let t = Cx::new(t.re.to_f64(), t.im.to_f64());
                        assert!((h(&aux[0]) - t).abs() < 1e-12 * t.abs().max(1.0), "{z:?}: {:?} vs {t:?}", h(&aux[0]));
                        let q = Cx::new(1.0, 0.0) + t * t;
                        assert!((h(&aux[1]) - q).abs() < 1e-10 * q.abs().max(1e-30) + 1e-14, "{z:?}: {:?} vs {q:?}", h(&aux[1]));
                    }
                    _ => {}
                }
            }
        }
    }

    /// Relativ genaue Hilfswerte: e^Z bei Re Z = −3000, Glynn Z^e bei |Z| = 2^-900.
    #[test]
    fn k7_aux_relative() {
        let frac = 16;
        let mut e = Elem::new(frac);
        let m = map_for(FormulaId::Exp, &[0.0; 4], Some(&CFixed::from_f64(1.0, 0.0, frac)), frac).unwrap();
        let mut aux = Vec::new();
        let nx = m.step(&mut e, &CFixed::from_f64(-3000.0, 1.0, frac), &mut aux).unwrap();
        let ez = aux[0];
        assert!((ez.log2_abs() - (-3000.0 / std::f64::consts::LN_2 + 1.0f64.cos().abs().max(1.0f64.sin().abs()).log2())).abs() < 1e-6, "{ez:?}");
        assert!(nx.is_zero() || mag_log2(&nx) < -1000.0);
        for ex in [1.5, 2.3] {
            let g = map_for(FormulaId::Glynn, &[ex, 0.0, 0.0, 0.0], Some(&CFixed::from_f64(-0.2, 0.0, frac)), frac).unwrap();
            let mut aux = Vec::new();
            let z = CFixed::new(Fixed::from_mant_exp(0.6, -900, frac), Fixed::from_mant_exp(-0.8, -900, frac));
            g.step(&mut e, &z, &mut aux).unwrap();
            let want = -900.0 * ex; // |z| = 2^-900
            assert!((aux[0].log2_abs() - want - (0.8f64.max(0.6) * 0.0)).abs() < 1.0, "{ex}: {:?}", aux[0]);
            let p = crate::hp::cx_fe(aux[0]);
            assert!((p.abs().log2_abs() - want).abs() < 1e-9, "{ex}: {}", p.abs().log2_abs());
        }
    }
}
