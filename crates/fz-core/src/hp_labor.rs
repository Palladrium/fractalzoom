//! Hochpräzise Referenzsätze der neuen rationalen Formeln aus dem Formel-Labor (P4-C4):
//! Pol-Mandelbrot, Magnet-Potenz (ganzzahliges b) und Newton-Hybrid (Fahrplan aus Schritten A
//! und B mit **Phasen-Spuren**).
//!
//! Herleitung: `docs/herleitung/k9-lyapunov-labor.md` §2–§4 (Plan `tiefzoom-alle-formeln.md` §2.1,
//! §2.4; Formel-Labor `bericht.md` §6.3–§6.6).
//!
//! **Phasen:** Die Abbildung hängt von der Phase `n mod L` ab (Pol und Magnet-Potenz: L = 1). Jede
//! Spur beginnt in einer Phase `φ_t` (Art `Center` = Phase 0, `Phase(j)` = Phase j); der Schritt am
//! Index m benutzt Phase `(φ_t + m) mod L`. Sonderpunkte (kritische Punkte) gehören zu einer Phase
//! und zielen auf eine Spur, die genau dort in dieser Phase beginnt („ein Orbit je Phase“,
//! Heiland-Allen). `GenTrack::special[m]` nennt den nächsten Sonderpunkt **derselben** Phase wie der
//! Index m.
//!
//! | Formel | Phasen | Hilfswerte | Sonderpunkte (→ eigene Spur) |
//! |---|---|---|---|
//! | Pol-Mandelbrot `z² + c + ε/(z − p)` | 1 | `A = f'(Z) = 2Z − ε/W²`, `W = Z − p` | drei kritische Punkte `2q(q − p)² = ε` |
//! | Magnet-Potenz `g^b` | 1 | `G`, `W = N'D − ND'`, `D`, `Z − 1` (wie Magnet I) | wie Magnet I (Nullstellen von N als Kopfspuren, `1 − c`) |
//! | Newton-Hybrid | 2–3 | – | A: `0`; B: die m Wurzeln von `z^m − 1` (kritische Punkte des Newton-Schritts) |

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fz_num::fixed::Fixed;
use fz_num::floatexp::{FloatExp, Real};
use fz_num::{CFixed, Cx, Elem};

use crate::formula::{FormulaId, hybrid_m, hybrid_schedule};
use crate::frame::{Cancelled, FrameSpec, Progress, is_cancelled};
use crate::hp::{RefPoint, orbit_z_from};
use crate::hpstep::{GenSet, GenSpecial, GenTrack, TrackEnd};
use crate::location::Location;
use crate::reference::{RefKind, Reference, ReuseRefusal};
use crate::special::{self, SpecialKind};
use crate::types::{OrbitZ, ReferenceOrbit, SpecialRef, TrackKind};

/// Hat die Formel (mit diesen Parametern) den Deep-Weg dieses Moduls? Magnet-Potenz nur mit
/// ganzzahligem b (reelles b: Zweigschnitt, siehe Herleitung §3).
pub fn handles(f: FormulaId, params: &[f64; 4]) -> bool {
    match f {
        FormulaId::PoleMandelbrot | FormulaId::NewtonHybrid => true,
        FormulaId::MagnetPower => magnet_power_b(params).is_some(),
        // Drehwinkel φ ≠ 0 der Betrags-/Tricorn-Formeln (`crate::rotfold`)
        f if crate::rotfold::active_params(f, params) => true,
        _ => false,
    }
}

/// Formel dieses Moduls (unabhängig von den Parametern)?
pub fn formula_of_module(f: FormulaId) -> bool {
    matches!(f, FormulaId::PoleMandelbrot | FormulaId::MagnetPower | FormulaId::NewtonHybrid)
}

/// Referenzsatz dieses Moduls (Formel oder gedrehte Betragsformel)?
pub fn set_handled(f: FormulaId, params: &[f64; 4]) -> bool {
    formula_of_module(f) || crate::rotfold::active_params(f, params)
}

/// Wie [`set_handled`] für einen Ort.
pub fn loc_handled(loc: &Location) -> bool {
    set_handled(loc.formula, &loc.params)
}

/// Ganzzahliges b der Magnet-Potenz (2…16), sonst `None`.
pub fn magnet_power_b(params: &[f64; 4]) -> Option<u32> {
    let b = params[0];
    (b == b.round() && (2.0..=16.0).contains(&b)).then_some(b as u32)
}

/// Fahrplan (`true` = Schritt B) der Formel; L = 1 außer beim Newton-Hybrid.
pub fn schedule(f: FormulaId, params: &[f64; 4]) -> &'static [bool] {
    match f {
        FormulaId::NewtonHybrid => hybrid_schedule(params),
        _ => &[false],
    }
}

/// Startphase einer Spur (aus der Spurart).
#[inline]
pub fn track_phase(kind: TrackKind) -> usize {
    match kind {
        TrackKind::Phase(j) => j as usize,
        _ => 0,
    }
}

/// Zahl der Hilfswerte je Schritt.
pub fn aux_count(f: FormulaId) -> usize {
    match f {
        FormulaId::PoleMandelbrot => 2,
        FormulaId::MagnetPower => 4,
        _ => 0,
    }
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

fn mag_log2(z: &CFixed) -> f64 {
    let c = cx(z);
    c.re.log2_abs().max(c.im.log2_abs())
}

fn small(z: &CFixed, n: u64) -> CFixed {
    let mut r = z.clone();
    r.mul_small(n);
    r
}

fn cfx(re: f64, im: f64, frac: usize) -> CFixed {
    CFixed::from_f64(re, im, frac)
}

// ---- Festkomma-Schritte -----------------------------------------------------------------------

/// Ein Festkomma-Schritt in der Phase `phase` mit Hilfswerten.
trait PhaseMap: Send + Sync {
    fn step(&self, e: &mut Elem, phase: usize, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed>;
    fn escape_radius(&self) -> f64;
}

/// Pol-Mandelbrot `z² + c + ε/(z − p)`; Hilfswerte `A = 2Z − ε/W²`, `W = Z − p`.
struct PoleMap {
    c: CFixed,
    eps: Fixed,
    p: CFixed,
}

impl PhaseMap for PoleMap {
    fn step(&self, e: &mut Elem, _phase: usize, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let w = z.sub(&self.p);
        if w.is_zero() {
            aux.push(OrbitZ::ZERO);
            aux.push(OrbitZ::ZERO);
            return None;
        }
        // |ε/W| > 2^58: entkommen (Hilfswerte in floatexp, dort ohne Auslöschung)
        if -mag_log2(&w) + self.eps.to_floatexp().log2_abs() > 58.0 {
            let wf = cx(&w);
            let ef = Cx::new(self.eps.to_floatexp(), FloatExp::zero());
            aux.push(oz(cx(z).mul2() - ef / wf.sqr()));
            aux.push(oz(wf));
            return None;
        }
        let iw = e.crecip(&w)?;
        let iw2 = e.csqr(&iw);
        let ew2 = CFixed::new(e.mul(&iw2.re, &self.eps), e.mul(&iw2.im, &self.eps));
        let a = small(z, 2).sub(&ew2);
        aux.push(ozf(&a));
        aux.push(ozf(&w));
        let ew = CFixed::new(e.mul(&iw.re, &self.eps), e.mul(&iw.im, &self.eps));
        Some(e.csqr(z).add(&self.c).add(&ew))
    }
    fn escape_radius(&self) -> f64 {
        1000.0
    }
}

/// Magnet-Potenz `g^b`, `g = (z² + c − 1)/(2z + c − 2)`; Hilfswerte `[G, W, D, Z − 1]` wie Magnet I.
struct MagPowMap {
    b: u32,
    cm1: CFixed,
    cm2: CFixed,
}

impl PhaseMap for MagPowMap {
    fn step(&self, e: &mut Elem, _phase: usize, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let f = z.frac();
        let one = cfx(1.0, 0.0, f);
        if mag_log2(z) > 12.0 {
            let zf = cx(z);
            let (cm1, cm2) = (cx(&self.cm1), cx(&self.cm2));
            let two = Cx::new(FloatExp::from_f64(2.0), FloatExp::zero());
            let n = zf.sqr() + cm1;
            let d = zf.mul2() + cm2;
            aux.push(oz(n / d));
            aux.push(oz(zf.mul2() * d - n * two));
            aux.push(oz(d));
            aux.push(oz(zf - Cx::one()));
            return None;
        }
        let n = e.csqr(z).add(&self.cm1);
        let d = small(z, 2).add(&self.cm2);
        let w = small(&e.cmul(&z.sub(&one), &z.add(&self.cm1)), 2);
        let g = e.cdiv(&n, &d);
        match &g {
            Some(g) => aux.push(ozf(g)),
            None => aux.push(oz(cx(&n) / cx(&d))),
        }
        aux.push(ozf(&w));
        aux.push(ozf(&d));
        aux.push(ozf(&z.sub(&one)));
        let g = g?;
        if mag_log2(&g) * self.b as f64 > 58.0 {
            return None; // g^b > 2^58: Flucht
        }
        let mut r = g.clone();
        for _ in 1..self.b {
            r = e.cmul(&r, &g);
        }
        Some(r)
    }
    fn escape_radius(&self) -> f64 {
        100.0
    }
}

/// Gedrehte Faltung `e^{iφ}·F(z) + c` (`crate::rotfold`).
struct RotFoldMap {
    f: FormulaId,
    rot: (Fixed, Fixed),
    c: CFixed,
}

impl PhaseMap for RotFoldMap {
    fn step(&self, e: &mut Elem, _phase: usize, z: &CFixed, _aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        let fz = crate::rotfold::fold_hp(e, self.f, z);
        Some(crate::rotfold::rotate_hp(e, &self.rot, &fz).add(&self.c))
    }
    fn escape_radius(&self) -> f64 {
        1000.0
    }
}

/// Newton-Hybrid: Schritt A `z² + c`, Schritt B `((m−1)/m)z + (1/m)z^{1−m}` (ohne Überlauf).
struct HybridMap {
    sched: &'static [bool],
    m: u32,
    c: CFixed,
    k1: Fixed,
    k2: Fixed,
}

impl PhaseMap for HybridMap {
    fn step(&self, e: &mut Elem, phase: usize, z: &CFixed, _aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
        if !self.sched[phase] {
            return Some(e.csqr(z).add(&self.c));
        }
        if z.is_zero() {
            return None;
        }
        let iz = e.crecip(z)?;
        if mag_log2(&iz) * (self.m - 1) as f64 > 58.0 {
            return None;
        }
        let mut p = iz.clone();
        for _ in 2..self.m {
            p = e.cmul(&p, &iz);
        }
        let a = CFixed::new(e.mul(&z.re, &self.k1), e.mul(&z.im, &self.k1));
        let b = CFixed::new(e.mul(&p.re, &self.k2), e.mul(&p.im, &self.k2));
        Some(a.add(&b))
    }
    fn escape_radius(&self) -> f64 {
        1000.0
    }
}

fn map_for(f: FormulaId, params: &[f64; 4], c: &CFixed, frac: usize) -> Box<dyn PhaseMap> {
    let mut e = Elem::new(frac);
    match f {
        f if crate::rotfold::active_params(f, params) => Box::new(RotFoldMap { f, rot: crate::rotfold::rot_hp(params, frac), c: c.clone() }),
        FormulaId::PoleMandelbrot => Box::new(PoleMap {
            c: c.clone(),
            eps: Fixed::from_f64(params[0], frac),
            p: cfx(params[1], params[2], frac),
        }),
        FormulaId::MagnetPower => Box::new(MagPowMap {
            b: magnet_power_b(params).unwrap_or(2),
            cm1: c.sub(&cfx(1.0, 0.0, frac)),
            cm2: c.sub(&cfx(2.0, 0.0, frac)),
        }),
        FormulaId::NewtonHybrid => {
            let m = hybrid_m(params);
            let k2 = e.div(&Fixed::from_f64(1.0, frac), &Fixed::from_f64(m as f64, frac)).expect("m ≠ 0");
            let k1 = Fixed::from_f64(1.0, frac).sub(&k2);
            Box::new(HybridMap { sched: hybrid_schedule(params), m, c: c.clone(), k1, k2 })
        }
        other => unreachable!("hp_labor: {other:?}"),
    }
}

// ---- Spurplan ---------------------------------------------------------------------------------

/// Geplante Spur.
struct TrackPlan {
    start: CFixed,
    phase: usize,
    /// Nur der Startwert, dann exakte Fortsetzung auf Spur `.0` bei Index `.1`.
    then: Option<(usize, u32)>,
}

/// Sonderpunkt mit Phase und Ziel (`Spur`, Index 0 bzw. `.target.1`).
struct SpecialPlan {
    value: CFixed,
    phase: usize,
    target: (usize, u32),
}

/// Kritische Punkte des Pol-Mandelbrots (Nullstellen von `2z³ − 4pz² + 2p²z − ε`), in
/// Hochpräzision; der erste ist der Startpunkt der Parameterebene (`standard_labor::pole_start`).
pub fn pole_critical_points(params: &[f64; 4], e: &mut Elem) -> Vec<CFixed> {
    let fr = e.frac();
    let p = cfx(params[1], params[2], fr);
    let p2 = e.csqr(&p);
    let coeffs = vec![
        cfx(-params[0], 0.0, fr),
        small(&p2, 2),
        small(&p, 4).neg(),
        cfx(2.0, 0.0, fr),
    ];
    let mut roots = special::poly_roots_hp(e, &coeffs);
    let (sa, sb) = crate::render::standard_labor::pole_start(params);
    roots.sort_by(|a, b| {
        let (x, y) = a.to_f64();
        let (u, v) = b.to_f64();
        (x - sa).hypot(y - sb).total_cmp(&(u - sa).hypot(v - sb))
    });
    // Startpunkt exakt aus der Hochpräzision (Newton ab dem f64-Wert)
    if let Some(r) = e.poly_root(&coeffs, (sa, sb)) {
        if let Some(first) = roots.first_mut() {
            *first = r;
        } else {
            roots.push(r);
        }
    }
    roots
}

fn plan(f: FormulaId, params: &[f64; 4], c: &CFixed, julia: bool, start: &CFixed, e: &mut Elem) -> (Vec<TrackPlan>, Vec<SpecialPlan>) {
    let fr = e.frac();
    let mut tracks = vec![TrackPlan { start: start.clone(), phase: 0, then: None }];
    let mut specials = Vec::new();
    match f {
        FormulaId::PoleMandelbrot => {
            let qs = pole_critical_points(params, e);
            for (j, q) in qs.into_iter().enumerate() {
                if j == 0 && !julia {
                    // Parameterebene: Startspur beginnt im kritischen Punkt q₀
                    tracks[0].start = q.clone();
                    specials.push(SpecialPlan { value: q, phase: 0, target: (0, 0) });
                    continue;
                }
                let t = tracks.len();
                tracks.push(TrackPlan { start: q.clone(), phase: 0, then: None });
                specials.push(SpecialPlan { value: q, phase: 0, target: (t, 0) });
            }
        }
        FormulaId::MagnetPower => {
            // dieselben Sonderpunkte und Spuren wie Magnet I (`special::plan`)
            let p = special::plan(FormulaId::Magnet1, params, Some(c), julia, start, e);
            tracks.clear();
            for t in p.tracks {
                tracks.push(TrackPlan { start: t.start, phase: 0, then: t.then });
            }
            for s in p.specials {
                specials.push(SpecialPlan { value: s.value, phase: 0, target: s.target });
            }
        }
        FormulaId::NewtonHybrid => {
            let sched = hybrid_schedule(params);
            let m = hybrid_m(params);
            for (ph, &is_b) in sched.iter().enumerate() {
                if !is_b {
                    // kritischer Punkt 0 von Schritt A
                    if ph == 0 && !julia && start.is_zero() {
                        specials.push(SpecialPlan { value: cfx(0.0, 0.0, fr), phase: 0, target: (0, 0) });
                        continue;
                    }
                    let t = tracks.len();
                    tracks.push(TrackPlan { start: cfx(0.0, 0.0, fr), phase: ph, then: None });
                    specials.push(SpecialPlan { value: cfx(0.0, 0.0, fr), phase: ph, target: (t, 0) });
                } else {
                    // kritische Punkte des Newton-Schritts: die Wurzeln von z^m − 1
                    for k in 0..m {
                        let a = 2.0 * std::f64::consts::PI * k as f64 / m as f64;
                        let mut coeffs = vec![cfx(-1.0, 0.0, fr)];
                        coeffs.extend((1..m).map(|_| cfx(0.0, 0.0, fr)));
                        coeffs.push(cfx(1.0, 0.0, fr));
                        let r = e.poly_root(&coeffs, (a.cos(), a.sin())).unwrap_or_else(|| cfx(a.cos(), a.sin(), fr));
                        let t = tracks.len();
                        tracks.push(TrackPlan { start: r.clone(), phase: ph, then: None });
                        specials.push(SpecialPlan { value: r, phase: ph, target: (t, 0) });
                    }
                }
            }
        }
        // gedrehte Faltung: kritischer Punkt 0 (Faltpunkt beider Achsen)
        f if crate::rotfold::formula_has_rotation(f) => {
            if !julia && start.is_zero() {
                specials.push(SpecialPlan { value: cfx(0.0, 0.0, fr), phase: 0, target: (0, 0) });
            } else {
                let t = tracks.len();
                tracks.push(TrackPlan { start: cfx(0.0, 0.0, fr), phase: 0, then: None });
                specials.push(SpecialPlan { value: cfx(0.0, 0.0, fr), phase: 0, target: (t, 0) });
            }
        }
        other => unreachable!("hp_labor::plan: {other:?}"),
    }
    (tracks, specials)
}

// ---- Referenzsatz -----------------------------------------------------------------------------

/// Anfrage für [`compute_set`].
#[derive(Clone, Debug)]
pub struct LaborRequest {
    pub formula: FormulaId,
    pub params: [f64; 4],
    /// Startwert der Startspur (Parameterebene: wird durch den Plan ersetzt; Julia: Referenzpunkt).
    pub start: RefPoint,
    /// Parameter: Parameterebene `C`, Julia-Modus `k`.
    pub c: RefPoint,
    pub julia: bool,
    pub max_iter: u64,
}

/// Rechnet alle Spuren (parallel).
pub fn compute_set(req: &LaborRequest, cancel: &AtomicBool, progress: Progress<'_>) -> Result<GenSet, Cancelled> {
    use rayon::prelude::*;
    let t0 = Instant::now();
    let f = req.formula;
    let bits = req.start.frac_bits.max(req.c.frac_bits).max(64);
    let frac = fz_num::fixed::limbs_for_bits(bits);
    let to = |p: &RefPoint| {
        let (re, im) = p.with_frac_bits(bits).to_fixed(frac);
        CFixed::new(re, im)
    };
    let start = to(&req.start);
    let c = to(&req.c);
    let map = map_for(f, &req.params, &c, frac);
    let sched = schedule(f, &req.params);
    let l = sched.len();
    let mut e = Elem::new(frac);
    let (tplan, splan) = plan(f, &req.params, &c, req.julia, &start, &mut e);
    let specials64: Vec<(CFixed, (f64, f64), usize)> = splan.iter().map(|s| (s.value.clone(), s.value.to_f64(), s.phase)).collect();
    let len = req.max_iter.saturating_add(1).min(crate::reference::DEFAULT_MAX_ORBIT_LEN);
    let na = aux_count(f);
    let conv_log2 = -(64.0 * frac as f64) + 16.0;
    let results: Vec<Result<GenTrack, Cancelled>> = tplan
        .par_iter()
        .enumerate()
        .map(|(ti, tp)| {
            let mut e = Elem::new(frac);
            let kind = if ti == 0 { TrackKind::Center } else { TrackKind::Phase(tp.phase as u8) };
            let max_len = if tp.then.is_some() { 1 } else { len };
            let cap = (max_len as usize).min(1 << 22);
            let mut t = GenTrack { kind, z: Vec::with_capacity(cap), aux: Vec::with_capacity(cap * na), special: Vec::with_capacity(cap), end: TrackEnd::Length };
            let mut z = tp.start.clone();
            let mut aux = Vec::with_capacity(na);
            let r = map.escape_radius();
            let mut n = 0u64;
            loop {
                if n & 1023 == 0 && n > 0 {
                    if is_cancelled(cancel) {
                        return Err(Cancelled);
                    }
                    if ti == 0 && n & 4095 == 0 {
                        progress((n as f64 / max_len.max(1) as f64).min(1.0) as f32);
                    }
                }
                let ph = (tp.phase + n as usize) % l;
                aux.clear();
                let (zr, zi) = z.to_f64();
                let big = !(zr.hypot(zi) <= r);
                let next = map.step(&mut e, ph, &z, &mut aux);
                aux.resize(na, OrbitZ::ZERO);
                t.z.push(ozf(&z));
                t.aux.extend_from_slice(&aux);
                // nächster Sonderpunkt derselben Phase
                let best = specials64
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.2 == ph)
                    .map(|(i, s)| (i, (s.1 .0 - zr).hypot(s.1 .1 - zi)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                t.special.push(match best {
                    Some((bi, _)) => {
                        let w = if big { OrbitZ::from_f64(zr - specials64[bi].1 .0, zi - specials64[bi].1 .1) } else { ozf(&z.sub(&specials64[bi].0)) };
                        SpecialRef { index: bi as u32, w }
                    }
                    None => SpecialRef { index: u32::MAX, w: OrbitZ::ZERO },
                });
                n += 1;
                if let Some((tt, m)) = tp.then {
                    t.end = TrackEnd::Continue { track: tt as u32, m };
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
                z = nx;
                if l == 1 && mag_log2(&d) < conv_log2 {
                    t.end = TrackEnd::Converged;
                    break;
                }
            }
            Ok(t)
        })
        .collect();
    let mut tracks = Vec::with_capacity(results.len());
    for r in results {
        tracks.push(r?);
    }
    progress(1.0);
    let specials = splan
        .iter()
        .map(|s| GenSpecial { kind: SpecialKind::Critical, value: ozf(&s.value), target: (s.target.0 as u32, s.target.1) })
        .collect();
    Ok(GenSet {
        formula: f,
        params: req.params,
        julia: req.julia,
        start: req.start.with_frac_bits(bits),
        c: Some(req.c.with_frac_bits(bits)),
        tracks,
        specials,
        aux_count: na,
        frac_bits: bits,
        max_iter: req.max_iter,
        seconds: t0.elapsed().as_secs_f64(),
    })
}

/// Bits: `log2(Zoom) + log2(H) + 64 + 40`, mindestens die des Punkts und des Julia-Parameters.
pub fn reference_bits(loc: &Location, point: &RefPoint, height: u32) -> u32 {
    (crate::location::bits_for_zoom(loc.zoom_log2, height) + 40).max(point.frac_bits).max(loc.julia_bits())
}

/// Julia-Modus dieses Orts?
pub fn is_julia(loc: &Location) -> bool {
    loc.julia.is_some() && loc.formula.info().julia_capable
}

/// Referenz am Referenzpunkt `point` (Parameterebene `C`, Julia `z₀`).
pub fn compute_reference(loc: &Location, point: &RefPoint, height: u32, cancel: &AtomicBool, progress: Progress<'_>) -> Result<Reference, Cancelled> {
    let t0 = Instant::now();
    let f = loc.formula;
    let bits = reference_bits(loc, point, height);
    let point = point.with_frac_bits(bits);
    let julia = is_julia(loc);
    let zero = RefPoint { re: dashu_int::IBig::ZERO, im: dashu_int::IBig::ZERO, frac_bits: bits };
    let (start, c) = if julia {
        let (re, im) = loc.julia_fixed(bits).expect("Julia-Parameter");
        (point.clone(), RefPoint { re, im, frac_bits: bits })
    } else {
        (zero, point.clone())
    };
    let req = LaborRequest { formula: f, params: loc.params, start, c, julia, max_iter: loc.max_iter };
    let set = compute_set(&req, cancel, progress)?;
    let t = &set.tracks[0];
    let (mut max_log2, mut min_log2) = (f64::NEG_INFINITY, f64::INFINITY);
    for v in t.z.iter().skip(1) {
        let l = v.log2_abs();
        if l.is_finite() {
            max_log2 = max_log2.max(l);
            min_log2 = min_log2.min(l);
        }
    }
    let orbit = ReferenceOrbit {
        formula: f,
        z: t.z.clone(),
        period: None,
        escaped_at: (t.end == TrackEnd::Escaped).then(|| (t.z.len() - 1) as u32),
        ref_offset: point.offset_from(loc),
        max_log2,
        min_log2: if min_log2.is_finite() { min_log2 } else { f64::NEG_INFINITY },
        cycle: None,
    };
    Ok(Reference {
        formula: f,
        point,
        orbit: Arc::new(orbit),
        julia: None,
        kind: RefKind::Given,
        max_iter: loc.max_iter,
        ball_period: None,
        ball_quotient_log2: None,
        seconds: t0.elapsed().as_secs_f64(),
        threads: 1,
        generic: Some(Arc::new(set)),
    })
}

/// Wiederverwendung: gleiche Parameter und gleicher Modus/Julia-Parameter, Spuren decken
/// `max_iter`, Präzision, Abstand ≤ 4 halbe Diagonalen.
pub fn check_reuse(r: &Reference, g: &GenSet, frame: &FrameSpec) -> Result<(), ReuseRefusal> {
    let loc = frame.location;
    if g.formula != loc.formula || g.params != loc.params {
        return Err(ReuseRefusal::Formula);
    }
    let julia = is_julia(loc);
    if g.julia != julia {
        return Err(ReuseRefusal::Julia);
    }
    if julia && let Some(c) = &g.c {
        if loc.julia_fixed(c.frac_bits) != Some((c.re.clone(), c.im.clone())) {
            return Err(ReuseRefusal::Julia);
        }
        if c.frac_bits < loc.julia_bits() {
            return Err(ReuseRefusal::Precision);
        }
    }
    if g.max_iter < loc.max_iter {
        return Err(ReuseRefusal::CriticalTooShort);
    }
    if r.point.frac_bits < reference_bits(loc, &r.point, frame.height) {
        return Err(ReuseRefusal::Precision);
    }
    let off = r.point.offset_from(loc);
    let lim = frame.half_diagonal().log2_abs() + crate::reference::REUSE_MAX_DISTANCE.log2();
    if off.log2_abs() > lim + 0.5 {
        return Err(ReuseRefusal::TooFar);
    }
    Ok(())
}

/// Geschätzte Rechenzeit (s, einthreadig) der Startspur.
pub fn estimate_seconds(f: FormulaId, steps: u64, bits: u32) -> f64 {
    let products = match f {
        FormulaId::PoleMandelbrot => 17.0,
        FormulaId::MagnetPower => 22.0,
        _ => 10.0,
    };
    let kb = bits as f64 / 1024.0;
    let mn = 0.17e-6 * kb.max(0.25).powf(1.6);
    steps as f64 * products * mn
}

/// Hochpräziser Einzelschritt (Tests, Wahrheit der Delta-Formeln): `f(z)` in der Phase `phase` mit
/// Hilfswerten.
pub fn hp_step(f: FormulaId, params: &[f64; 4], c: &CFixed, phase: usize, z: &CFixed, aux: &mut Vec<OrbitZ>) -> Option<CFixed> {
    let frac = z.frac();
    let map = map_for(f, params, c, frac);
    let mut e = Elem::new(frac);
    let r = map.step(&mut e, phase, z, aux);
    aux.resize(aux_count(f), OrbitZ::ZERO);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;

    #[test]
    fn pole_set_has_three_critical_points() {
        let bits = 192u32;
        let fx = |v: f64| crate::location::f64_scaled_to_fixed(v, 0, bits);
        let req = LaborRequest {
            formula: FormulaId::PoleMandelbrot,
            params: [0.15, 0.5, 0.0, 0.0],
            start: RefPoint { re: fx(0.0), im: fx(0.0), frac_bits: bits },
            c: RefPoint { re: fx(-1.6), im: fx(0.05), frac_bits: bits },
            julia: false,
            max_iter: 300,
        };
        let s = compute_set(&req, &AtomicBool::new(false), &no_progress).unwrap();
        assert_eq!(s.specials.len(), 3);
        assert_eq!(s.tracks.len(), 3, "Startspur = q₀ und zwei weitere");
        let (a, b) = s.tracks[0].z[0].to_f64();
        assert!((a - 0.8052).abs() < 1e-3 && b.abs() < 1e-12, "{a} {b}");
        assert_eq!(s.aux_count, 2);
        assert_eq!(s.tracks[0].special.len(), s.tracks[0].z.len());
    }

    #[test]
    fn hybrid_set_has_phase_tracks() {
        let bits = 192u32;
        let fx = |v: f64| crate::location::f64_scaled_to_fixed(v, 0, bits);
        let mk = |sched: f64| LaborRequest {
            formula: FormulaId::NewtonHybrid,
            params: [3.0, sched, 0.0, 0.0],
            start: RefPoint { re: fx(0.0), im: fx(0.0), frac_bits: bits },
            c: RefPoint { re: fx(-1.2), im: fx(0.1), frac_bits: bits },
            julia: false,
            max_iter: 100,
        };
        // ABB mit m = 3: Startspur (A, Phase 0) + 2 Phasen B × 3 Wurzeln
        let s = compute_set(&mk(1.0), &AtomicBool::new(false), &no_progress).unwrap();
        assert_eq!(s.tracks.len(), 7);
        assert!(s.tracks[1..].iter().all(|t| matches!(t.kind, TrackKind::Phase(1 | 2))));
        // AAB: zusätzlich der kritische Punkt 0 in Phase 1
        let s = compute_set(&mk(2.0), &AtomicBool::new(false), &no_progress).unwrap();
        assert_eq!(s.tracks.len(), 5);
        // Wurzelspur: N(r) = r, danach r² + c
        let t = s.tracks.iter().find(|t| t.kind == TrackKind::Phase(2)).unwrap();
        let (a, b) = t.z[0].to_f64();
        let (a1, b1) = t.z[1].to_f64();
        assert!((a - a1).abs() < 1e-15 && (b - b1).abs() < 1e-15);
    }
}
