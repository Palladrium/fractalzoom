//! Hochpräzise Referenzsätze der Klassen K6 (zwei Zustandsregister: Phoenix, Manowar, Spider,
//! Fibonacci-Mandelbrot, Fibonacci-Celtic) und K8 (stückweise: Barnsley I/II/III; Sierpiński ohne
//! Referenz) – P4-C3.
//!
//! Herleitung: `docs/herleitung/k6k8-zwei-register-stueckweise.md` (Plan
//! `tiefzoom-alle-formeln.md` §2.3–§2.6, §4.5, §4.7, §4.9; Formel-Labor `bericht.md` §6.2).
//!
//! **Referenzsatz** = [`crate::hpstep::GenSet`] (gleiches Format wie K4/K5/K7, damit Upload und
//! Wiederverwendung gleich bleiben). Je Schritt `m`: `Z_m` (erstes Register) und als Hilfswerte
//! (relativ genau aus dem Festkomma):
//!
//! | Formel | Zustand `(z, w)` | Hilfswerte |
//! |---|---|---|
//! | Phoenix, Manowar (P = 1) | `(z_n, z_{n−1})` | `W` |
//! | Spider | `(z_n, c_n)` | `K` (wanderndes c) |
//! | Fibonacci-Mandelbrot | `(z_n, z_{n−1})` | `W` |
//! | Fibonacci-Celtic | `(z_n, z_{n−1})` | `W`, `P = Z·W` (Vorzeichen von `Re P` exakt) |
//! | Barnsley I, III | `z` | – |
//! | Barnsley II | `z` | `Q = Z·C` (Zweig über `Im(z·c)`, Vorzeichen exakt) |
//!
//! **Spuren:** Spur 0 = Startspur (Parameterebene: Startwert der Formel bei `c = C`; Julia-Modus:
//! Referenzpunkt bei `c = k`). Dazu die **Nullspur** (Orbit des Zustands 0, `Critical(0)`), falls die
//! Startspur nicht schon bei 0 beginnt: Ziel des Rebasings am kritischen Punkt (Fibonacci `z = 0`,
//! Barnsley III `z = 0`) und am offenen Spurende aller Formeln (`δ ← Vollwert`, exakt, weil die
//! Nullspur bei genau 0 beginnt). Spider: Der Zustand 0 ist ein Fixpunkt (konstante Spur).
// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fz_num::floatexp::FloatExp;
use fz_num::{CFixed, Cx, Elem};

use crate::formula::FormulaId;
use crate::frame::{Cancelled, FrameSpec, Progress, is_cancelled};
use crate::hp::{RefPoint, orbit_z_from};
use crate::hpstep::{GenSet, GenTrack, TrackEnd};
use crate::location::Location;
use crate::reference::{RefKind, Reference, ReuseRefusal};
use crate::types::{OrbitZ, ReferenceOrbit, TrackKind};

/// Hat die Formel den Deep-Weg der Klassen K6/K8 mit Referenzsatz (ohne Sierpiński)?
pub fn supported(f: FormulaId) -> bool {
    matches!(
        f,
        FormulaId::Phoenix
            | FormulaId::Manowar
            | FormulaId::Spider
            | FormulaId::FibonacciMandelbrot
            | FormulaId::FibonacciCeltic
            | FormulaId::Barnsley1
            | FormulaId::Barnsley2
            | FormulaId::Barnsley3
    )
}

/// Deep-Weg dieses Pakets (K6/K8 einschließlich Sierpiński, dessen Bitalgorithmus keine Referenz
/// braucht; `crate::render::sierpinski_exact`).
pub fn handles(f: FormulaId) -> bool {
    supported(f) || f == FormulaId::Sierpinski
}

/// Zahl der Hilfswerte je Schritt.
pub fn aux_count(f: FormulaId) -> usize {
    match f {
        FormulaId::Phoenix | FormulaId::Manowar | FormulaId::Spider | FormulaId::FibonacciMandelbrot => 1,
        FormulaId::FibonacciCeltic => 2,
        FormulaId::Barnsley2 => 1,
        _ => 0,
    }
}

/// Rebasing am kritischen Punkt `z = 0` (Fibonacci: die kritische Gerade `z = 0` hat den einzigen
/// kritischen Wert `(c, 0)`; Barnsley III: `f'(0) = 0` im Zweig `x > 0`).
pub fn critical_rebase(f: FormulaId) -> bool {
    matches!(f, FormulaId::FibonacciMandelbrot | FormulaId::FibonacciCeltic | FormulaId::Barnsley3)
}

/// Braucht die Formel den Detektor Σ und Nachreferenzen auch in der App (kein festes
/// Rebasing-Ziel: Phoenix, Manowar, Spider; Zweigwechsel: Barnsley I/II; kritischer Kreis im
/// Zweig `x ≤ 0`: Barnsley III)?
pub fn needs_detector(f: FormulaId) -> bool {
    matches!(
        f,
        FormulaId::Phoenix | FormulaId::Manowar | FormulaId::Spider | FormulaId::Barnsley1 | FormulaId::Barnsley2 | FormulaId::Barnsley3
    )
}

/// Phoenix-Parameter `P` (Manowar: 1).
pub fn phoenix_p(f: FormulaId, params: &[f64; 4]) -> (f64, f64) {
    match f {
        FormulaId::Manowar => (1.0, 0.0),
        _ => (params[0], params[1]),
    }
}

/// Startwerte `(z₀, w₀)` der Parameterebene als f64 (Spider: `w₀ = c`, hier 0 als Platzhalter;
/// Barnsley: `z₀ = c`, ebenso). Fibonacci: `(params[0], params[1])` reell.
pub fn param_start_f64(f: FormulaId, params: &[f64; 4]) -> ((f64, f64), (f64, f64)) {
    match f {
        FormulaId::FibonacciMandelbrot | FormulaId::FibonacciCeltic => ((params[0], 0.0), (params[1], 0.0)),
        _ => ((0.0, 0.0), (0.0, 0.0)),
    }
}

// ---- Hochpräzise Schritte -------------------------------------------------------------------

fn cx(z: &CFixed) -> Cx<FloatExp> {
    Cx::new(z.re.to_floatexp(), z.im.to_floatexp())
}

fn ozf(z: &CFixed) -> OrbitZ {
    let c = cx(z);
    orbit_z_from(c.re, c.im)
}

/// Ein Festkomma-Schritt `(z, w) ↦ (z', w')` mit Hilfswerten am Punkt `(z, w)`.
struct HpTwo {
    f: FormulaId,
    c: CFixed,
    /// Phoenix-Parameter (Manowar 1)
    p: CFixed,
    p_zero: bool,
    one: CFixed,
}

impl HpTwo {
    fn step(&self, e: &mut Elem, z: &CFixed, w: &CFixed, aux: &mut Vec<OrbitZ>) -> (CFixed, CFixed) {
        let fr = z.frac();
        match self.f {
            FormulaId::Phoenix | FormulaId::Manowar => {
                aux.push(ozf(w));
                let mut zn = e.csqr(z).add(&self.c);
                if !self.p_zero {
                    zn = zn.add(&e.cmul(&self.p, w));
                }
                (zn, z.clone())
            }
            FormulaId::Spider => {
                aux.push(ozf(w));
                let zn = e.csqr(z).add(w);
                let mut half = w.clone();
                half.scale2(-1);
                let kn = half.add(&zn);
                (zn, kn)
            }
            FormulaId::FibonacciMandelbrot => {
                aux.push(ozf(w));
                (e.cmul(z, w).add(&self.c), z.clone())
            }
            FormulaId::FibonacciCeltic => {
                aux.push(ozf(w));
                let p = e.cmul(z, w);
                aux.push(ozf(&p));
                let mut re = p.re.clone();
                re.make_abs();
                (CFixed::new(re, p.im).add(&self.c), z.clone())
            }
            FormulaId::Barnsley1 => {
                // Re z ≥ 0: (z − 1)·c, sonst (z + 1)·c
                let s = if z.re.is_negative() { z.add(&self.one) } else { z.sub(&self.one) };
                (e.cmul(&s, &self.c), CFixed::zero(fr))
            }
            FormulaId::Barnsley2 => {
                // Im(z·c) ≥ 0: z·c − c, sonst z·c + c
                let q = e.cmul(z, &self.c);
                aux.push(ozf(&q));
                let zn = if q.im.is_negative() { q.add(&self.c) } else { q.sub(&self.c) };
                (zn, CFixed::zero(fr))
            }
            FormulaId::Barnsley3 => {
                // z² − 1 + c·Re z für Re z ≤ 0
                let mut zn = e.csqr(z).sub(&self.one);
                if z.re.is_negative() || z.re.is_zero() {
                    zn = zn.add(&CFixed::new(e.mul(&self.c.re, &z.re), e.mul(&self.c.im, &z.re)));
                }
                (zn, CFixed::zero(fr))
            }
            other => unreachable!("hp_two: {other:?}"),
        }
    }

    /// Festkomma-Produkte je Schritt (Schätzung).
    fn products(f: FormulaId) -> f64 {
        match f {
            FormulaId::Phoenix | FormulaId::Manowar => 7.0,
            FormulaId::Spider | FormulaId::Barnsley3 => 4.0,
            _ => 4.0,
        }
    }
}

/// Anfrage für [`compute_set`].
#[derive(Clone, Debug)]
pub struct TwoRequest {
    pub formula: FormulaId,
    pub params: [f64; 4],
    /// Referenzpunkt: Parameterebene `C`, Julia-Modus `z₀`.
    pub point: RefPoint,
    /// Julia-Parameter `k` (nur Julia-Modus).
    pub julia_c: Option<RefPoint>,
    pub max_iter: u64,
    pub max_len: u64,
}

impl TwoRequest {
    pub fn julia(&self) -> bool {
        self.julia_c.is_some()
    }
}

/// Startzustand der Startspur `(z₀, w₀)` im Festkomma.
fn main_start(req: &TwoRequest, frac: usize, bits: u32) -> (CFixed, CFixed, CFixed) {
    let f = req.formula;
    let to = |p: &RefPoint| {
        let (re, im) = p.with_frac_bits(bits).to_fixed(frac);
        CFixed::new(re, im)
    };
    let point = to(&req.point);
    let zero = CFixed::zero(frac);
    match &req.julia_c {
        Some(k) => {
            let c = to(k);
            let w = match f {
                FormulaId::FibonacciMandelbrot | FormulaId::FibonacciCeltic => point.clone(),
                _ => zero,
            };
            (point, w, c)
        }
        None => {
            let c = point;
            match f {
                FormulaId::Spider => (zero, c.clone(), c),
                FormulaId::Barnsley1 | FormulaId::Barnsley2 | FormulaId::Barnsley3 => (c.clone(), zero, c),
                FormulaId::FibonacciMandelbrot | FormulaId::FibonacciCeltic => {
                    let ((a, _), (b, _)) = param_start_f64(f, &req.params);
                    (CFixed::from_f64(a, 0.0, frac), CFixed::from_f64(b, 0.0, frac), c)
                }
                _ => (zero.clone(), zero, c),
            }
        }
    }
}

/// Rechnet den Referenzsatz (Startspur und, falls nötig, Nullspur; parallel).
pub fn compute_set(req: &TwoRequest, cancel: &AtomicBool, progress: Progress<'_>) -> Result<GenSet, Cancelled> {
    let t0 = Instant::now();
    let f = req.formula;
    let bits = req.point.frac_bits.max(req.julia_c.as_ref().map_or(0, |c| c.frac_bits)).max(64);
    let frac = fz_num::fixed::limbs_for_bits(bits);
    let (z0, w0, c) = main_start(req, frac, bits);
    let (pr, pi) = phoenix_p(f, &req.params);
    let map = HpTwo {
        f,
        c: c.clone(),
        p: CFixed::from_f64(pr, pi, frac),
        p_zero: pr == 0.0 && pi == 0.0,
        one: CFixed::from_f64(1.0, 0.0, frac),
    };
    let r = f.info().bailout;
    let len = req.max_iter.saturating_add(1).min(req.max_len.max(2));
    let main_is_zero = z0.is_zero() && w0.is_zero();
    // (Art, z₀, w₀, konstant)
    let mut specs: Vec<(TrackKind, CFixed, CFixed, bool)> = vec![(TrackKind::Center, z0, w0, false)];
    if !main_is_zero {
        specs.push((TrackKind::Critical(0), CFixed::zero(frac), CFixed::zero(frac), f == FormulaId::Spider));
    }
    let results: Vec<Result<GenTrack, Cancelled>> = {
        use rayon::prelude::*;
        specs
            .par_iter()
            .enumerate()
            .map(|(ti, (kind, z, w, constant))| {
                let mut e = Elem::new(frac);
                run_track(&map, &mut e, *kind, z, w, *constant, len, r, cancel, if ti == 0 { Some(progress) } else { None })
            })
            .collect()
    };
    let mut tracks = Vec::with_capacity(results.len());
    for t in results {
        tracks.push(t?);
    }
    progress(1.0);
    let start = RefPoint::from_fixed(&specs[0].1.re, &specs[0].1.im).with_frac_bits(bits);
    let cpoint = RefPoint::from_fixed(&c.re, &c.im).with_frac_bits(bits);
    Ok(GenSet {
        formula: f,
        params: req.params,
        julia: req.julia(),
        start,
        c: Some(cpoint),
        tracks,
        specials: Vec::new(),
        aux_count: aux_count(f),
        frac_bits: bits,
        max_iter: req.max_iter,
        seconds: t0.elapsed().as_secs_f64(),
    })
}

#[allow(clippy::too_many_arguments)]
fn run_track(
    map: &HpTwo,
    e: &mut Elem,
    kind: TrackKind,
    z0: &CFixed,
    w0: &CFixed,
    constant: bool,
    max_len: u64,
    r: f64,
    cancel: &AtomicBool,
    progress: Option<Progress<'_>>,
) -> Result<GenTrack, Cancelled> {
    let na = aux_count(map.f);
    let cap = (max_len as usize).min(1 << 22);
    let mut t = GenTrack { kind, z: Vec::with_capacity(cap), aux: Vec::with_capacity(cap * na), special: Vec::new(), end: TrackEnd::Length };
    let mut z = z0.clone();
    let mut w = w0.clone();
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
        let (zn, wn) = map.step(e, &z, &w, &mut aux);
        debug_assert_eq!(aux.len(), na);
        t.z.push(ozf(&z));
        t.aux.extend_from_slice(&aux);
        n += 1;
        if constant {
            t.end = TrackEnd::Converged;
            break;
        }
        if big {
            t.end = TrackEnd::Escaped;
            break;
        }
        if n >= max_len {
            t.end = TrackEnd::Length;
            break;
        }
        z = zn;
        w = wn;
    }
    if let Some(p) = progress {
        p(1.0);
    }
    Ok(t)
}

/// Index der Nullspur (Spurstart exakt 0): Spur 0, wenn die Startspur bei 0 beginnt, sonst Spur 1.
pub fn zero_track(set: &GenSet) -> usize {
    if set.tracks.len() > 1 { 1 } else { 0 }
}

/// Bits eines Referenzsatzes: `log2(Zoom) + log2(H) + 64 + 40`, mindestens die des Punkts und des
/// Julia-Parameters.
pub fn reference_bits(loc: &Location, point: &RefPoint, height: u32) -> u32 {
    (crate::location::bits_for_zoom(loc.zoom_log2, height) + 40).max(point.frac_bits).max(loc.julia_bits())
}

/// Julia-Modus dieses Orts (nur Julia-fähige Formeln)?
pub fn is_julia(loc: &Location) -> bool {
    loc.julia.is_some() && loc.formula.info().julia_capable && !loc.formula.info().pixel_is_z0
}

/// Anfrage für den Referenzpunkt `point` (Parameterebene `C`, Julia `z₀`) mit `bits` Nachkommabits.
pub fn request(loc: &Location, point: &RefPoint, bits: u32) -> TwoRequest {
    let julia_c = if is_julia(loc) {
        loc.julia_fixed(bits).map(|(re, im)| RefPoint { re, im, frac_bits: bits })
    } else {
        None
    };
    TwoRequest {
        formula: loc.formula,
        params: loc.params,
        point: point.with_frac_bits(bits),
        julia_c,
        max_iter: loc.max_iter,
        max_len: crate::reference::DEFAULT_MAX_ORBIT_LEN,
    }
}

/// Referenz eines K6/K8-Orts am Referenzpunkt `point` (Parameterebene `C`, Julia `z₀`):
/// Referenzsatz [`compute_set`] (`Reference::generic`), Startspur als `orbit`. Sierpiński: leerer
/// Platzhalter (der Bitalgorithmus braucht keine Referenz).
pub fn compute_reference(
    loc: &Location,
    point: &RefPoint,
    height: u32,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Reference, Cancelled> {
    let t0 = Instant::now();
    let f = loc.formula;
    let bits = reference_bits(loc, point, height);
    let point = point.with_frac_bits(bits);
    let set = if f == FormulaId::Sierpinski {
        placeholder_set(loc, &point)
    } else {
        compute_set(&request(loc, &point, bits), cancel, progress)?
    };
    let t = &set.tracks[0];
    let (mut max_log2, mut min_log2) = (f64::NEG_INFINITY, f64::INFINITY);
    for v in t.z.iter().skip(1) {
        let l = v.log2_abs();
        if l.is_finite() {
            max_log2 = max_log2.max(l);
            min_log2 = min_log2.min(l);
        }
    }
    let escaped_at = (t.end == TrackEnd::Escaped).then(|| (t.z.len() - 1) as u32);
    let orbit = ReferenceOrbit {
        formula: f,
        z: t.z.clone(),
        period: None,
        escaped_at,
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

/// Sierpiński: Referenzsatz ohne Rechnung (eine Spur mit dem Punkt selbst), damit die Engine den
/// Deep-Weg wie für die anderen Formeln verwaltet.
fn placeholder_set(loc: &Location, point: &RefPoint) -> GenSet {
    let (a, b) = point.to_f64();
    GenSet {
        formula: loc.formula,
        params: loc.params,
        julia: true,
        start: point.clone(),
        c: None,
        tracks: vec![GenTrack {
            kind: TrackKind::Center,
            z: vec![OrbitZ::from_f64(a, b)],
            aux: Vec::new(),
            special: Vec::new(),
            end: TrackEnd::Converged,
        }],
        specials: Vec::new(),
        aux_count: 0,
        frac_bits: point.frac_bits,
        max_iter: loc.max_iter,
        seconds: 0.0,
    }
}

/// Wiederverwendung (wie `reference::check_reuse`): gleiche Formel und Parameter, gleicher Modus,
/// gleicher Julia-Parameter, Nullspur lang genug, Präzision, Abstand ≤ 4 halbe Diagonalen.
/// Sierpiński: immer (keine Referenz).
pub fn check_reuse(r: &Reference, g: &GenSet, frame: &FrameSpec) -> Result<(), ReuseRefusal> {
    let loc = frame.location;
    let f = loc.formula;
    if g.formula != f {
        return Err(ReuseRefusal::Formula);
    }
    if f == FormulaId::Sierpinski {
        return Ok(());
    }
    if g.params != loc.params {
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
    if !g.covers(loc.max_iter) {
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

/// Geschätzte Rechenzeit (s, einthreadig) des Referenzsatzes: Schritte × Produkte × M(n) (wie
/// `hpstep::estimate_seconds`). Sierpiński: 0.
pub fn estimate_seconds(f: FormulaId, steps: u64, bits: u32) -> f64 {
    if !supported(f) {
        return 0.0;
    }
    let kb = bits as f64 / 1024.0;
    let mn = 0.17e-6 * kb.max(0.25).powf(1.6);
    steps as f64 * HpTwo::products(f) * mn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;

    fn direct(f: FormulaId, z: Cx<f64>, w: Cx<f64>, c: Cx<f64>, p: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let one = Cx::new(1.0, 0.0);
        match f {
            FormulaId::Phoenix | FormulaId::Manowar => (z.sqr() + c + p * w, z),
            FormulaId::Spider => {
                let zn = z.sqr() + w;
                (zn, w.scale(0.5) + zn)
            }
            FormulaId::FibonacciMandelbrot => (z * w + c, z),
            FormulaId::FibonacciCeltic => {
                let q = z * w;
                (Cx::new(q.re.abs(), q.im) + c, z)
            }
            FormulaId::Barnsley1 => (if z.re >= 0.0 { (z - one) * c } else { (z + one) * c }, w),
            FormulaId::Barnsley2 => (if z.re * c.im + c.re * z.im >= 0.0 { (z - one) * c } else { (z + one) * c }, w),
            FormulaId::Barnsley3 => {
                let b = z.sqr() - one;
                (if z.re <= 0.0 { b + c.scale(z.re) } else { b }, w)
            }
            _ => unreachable!(),
        }
    }

    /// Festkomma-Schritte gegen f64.
    #[test]
    fn hp_steps_match_f64() {
        let frac = 3;
        let c = Cx::new(0.31, -0.42);
        let p = Cx::new(-0.5, 0.1);
        for f in FormulaId::all().filter(|f| supported(*f)) {
            let pp = if f == FormulaId::Manowar { Cx::new(1.0, 0.0) } else { p };
            let map = HpTwo {
                f,
                c: CFixed::from_f64(c.re, c.im, frac),
                p: CFixed::from_f64(pp.re, pp.im, frac),
                p_zero: false,
                one: CFixed::from_f64(1.0, 0.0, frac),
            };
            let mut e = Elem::new(frac);
            for (z, w) in [(Cx::new(0.7, 0.4), Cx::new(-0.2, 0.3)), (Cx::new(-1.3, 0.2), Cx::new(0.5, -0.9)), (Cx::new(0.1, -0.6), Cx::new(1.1, 0.0))] {
                let mut aux = Vec::new();
                let (zn, wn) = map.step(&mut e, &CFixed::from_f64(z.re, z.im, frac), &CFixed::from_f64(w.re, w.im, frac), &mut aux);
                assert_eq!(aux.len(), aux_count(f), "{f:?}");
                let (wz, ww) = direct(f, z, w, c, pp);
                let (a, b) = zn.to_f64();
                assert!((a - wz.re).abs() + (b - wz.im).abs() < 1e-13, "{f:?} {a} {b} {wz:?}");
                if matches!(f, FormulaId::Phoenix | FormulaId::Manowar | FormulaId::Spider | FormulaId::FibonacciMandelbrot | FormulaId::FibonacciCeltic) {
                    let (a, b) = wn.to_f64();
                    assert!((a - ww.re).abs() + (b - ww.im).abs() < 1e-13, "{f:?} w");
                }
            }
        }
    }

    #[test]
    fn sets_have_zero_track_when_needed() {
        let bits = 128u32;
        let fx = |v: f64| crate::location::f64_scaled_to_fixed(v, 0, bits);
        let mk = |f: FormulaId, params: [f64; 4], julia: Option<(f64, f64)>| TwoRequest {
            formula: f,
            params,
            point: RefPoint { re: fx(-0.3), im: fx(0.1), frac_bits: bits },
            julia_c: julia.map(|(a, b)| RefPoint { re: fx(a), im: fx(b), frac_bits: bits }),
            max_iter: 300,
            max_len: 1 << 20,
        };
        let cancel = AtomicBool::new(false);
        let s = compute_set(&mk(FormulaId::Phoenix, [-0.5, 0.0, 0.0, 0.0], None), &cancel, &no_progress).unwrap();
        assert_eq!(s.tracks.len(), 1);
        let s = compute_set(&mk(FormulaId::FibonacciCeltic, [1.0, 1.0, 0.0, 0.0], None), &cancel, &no_progress).unwrap();
        assert_eq!(s.tracks.len(), 2);
        assert_eq!(s.aux_count, 2);
        assert!(s.tracks[1].z[0].re == 0.0 && s.tracks[1].z[0].im == 0.0);
        let s = compute_set(&mk(FormulaId::Spider, [0.0; 4], None), &cancel, &no_progress).unwrap();
        assert_eq!(s.tracks.len(), 2);
        assert_eq!(s.tracks[1].end, TrackEnd::Converged);
        let s = compute_set(&mk(FormulaId::Barnsley3, [0.0; 4], Some((0.1, 0.36))), &cancel, &no_progress).unwrap();
        assert!(s.julia && s.tracks.len() == 2);
        // Startspur der Julia-Ebene beginnt beim Referenzpunkt
        let (a, b) = s.tracks[0].z[0].to_f64();
        assert!((a + 0.3).abs() < 1e-15 && (b - 0.1).abs() < 1e-15);
    }
}
