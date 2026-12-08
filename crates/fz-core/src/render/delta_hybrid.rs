//! Pixelschleife mit **Phasen-Spuren** (P4-C4) für die neuen rationalen Formeln aus dem
//! Formel-Labor: Newton-Hybrid (Fahrplan AB, ABB, AAB), Pol-Mandelbrot und Magnet-Potenz
//! (beide mit einer Phase).
//!
//! Herleitung: `docs/herleitung/k9-lyapunov-labor.md` §2–§4; Aufbau wie C1s allgemeine
//! Pixelschleife (`pixel_generic.rs`, Herleitung `k4k5-rational.md` §5), zusätzlich:
//! - Der Schritt `n` benutzt die Abbildung der Phase `n mod L`; eine Spur beginnt in Phase `φ_t`,
//!   ihr Index `m` gehört zur Phase `(φ_t + m) mod L`.
//! - Rebasing nur auf Sonderpunkte **derselben** Phase (Ziel-Spur beginnt dort genau im
//!   kritischen Punkt dieser Phase): A-Schritt `0`, B-Schritt die Wurzeln von `z^m − 1`
//!   (`N'(r) = 0`), Pol-Mandelbrot die drei kritischen Punkte, Magnet-Potenz wie Magnet I.
//! - Spurende ohne Folgewert: auf den nächsten Spurstart derselben Phase.
//!
//! **Delta-Formeln** (Hilfswerte relativ genau aus dem Festkomma, `crate::hp_labor`):
//! - Schritt A: `δ' = (2Z + δ)δ + δc`.
//! - Schritt B (Newton `z^m − 1`): `δ' = ((m−1)/m)δ − (1/m)·δ·S/(Z^{m−1}z^{m−1})`,
//!   `S = Σ_{i=0}^{m−2} zⁱZ^{m−2−i}` (Partialbrüche, wie Newton zᵈ − 1).
//! - Pol-Mandelbrot (Taylor-Rest-Form): `δ' = A·δ + δ²·(1 + ε/(W²(W + δ))) + δc` mit
//!   `A = f'(Z) = 2Z − ε/W²`, `W = Z − p`.
//! - Magnet-Potenz: `Δg` wie Magnet I, `δ' = Δg·Σ_{k=0}^{b−1} (G + Δg)^k·G^{b−1−k}`.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rayon::prelude::*;

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

use crate::formula::{FormulaId, hybrid_m};
use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::hp::{cx_f64, cx_fe, fe_of};
use crate::hp_labor::{magnet_power_b, schedule, track_phase};
use crate::hpstep::{GenSet, TrackEnd};
use crate::paramap::PixelMap;
use crate::render::{TileStats, interior_px, sat_u32, smooth_frac};
use crate::types::{OrbitZ, RawImage, RawPixel, flags};

/// Schwelle des Detektors in Pixeln (τ) und Rundungsfehler je Schritt.
pub const DETECT_TAU: f64 = 1e-3;
const DETECT_EPS: f64 = 16.0 * 1.1102230246251565e-16;
const SAFE_LOG2: i64 = 400;
const LO64: f64 = f64::from_bits(((1023 - 480) as u64) << 52);
const MACRO_LOG2: f64 = -24.0;
/// `|δ|²` ab dem die Sonderpunkte über den Vollwert geprüft werden (= 2^(2·MACRO_LOG2)).
const MACRO_NORM: f64 = 3.552713678800501e-15;

/// Formel der Phasen-Schleife.
pub(crate) trait LaborFormula: Send + Sync {
    fn delta<T: Real>(&self, phase: usize, z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T>;
    /// `(∂f/∂z, ∂f/∂c)` an der vollen Bahn (Detektor).
    fn deriv(&self, phase: usize, z: Cx<f64>, c: Cx<f64>) -> (Cx<f64>, Cx<f64>);
    /// Ausgang vor dem Schritt.
    fn exit_before(&self, phase: usize, z: Cx<f64>, n: u64) -> Option<RawPixel>;
    /// Ergebnis bei einer Division durch exakt 0 (Pol).
    fn singular(&self, n: u64, max_iter: u64) -> RawPixel;
    fn captured(&self, _z: Cx<f64>) -> bool {
        false
    }
}

fn escaped(n: u64, norm: f64, ln_r: f64, deg: f64) -> RawPixel {
    RawPixel { n: sat_u32(n), frac: smooth_frac(norm, ln_r, deg), de: 0.0, flags: flags::ESCAPED }
}

/// Pol-Mandelbrot.
pub(crate) struct Pole {
    pub eps: f64,
    pub p: Cx<f64>,
}

impl LaborFormula for Pole {
    #[inline(always)]
    fn delta<T: Real>(&self, _ph: usize, _z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T> {
        let (a, w) = (aux[0], aux[1]);
        let rest = Cx::<T>::one() + Cx::new(T::from_f64(self.eps), T::zero()) / (w.sqr() * (w + d));
        a * d + d.sqr() * rest + dc
    }
    fn deriv(&self, _ph: usize, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let w = z - self.p;
        (z.mul2() - Cx::new(self.eps, 0.0) / w.sqr(), Cx::one())
    }
    fn exit_before(&self, _ph: usize, z: Cx<f64>, n: u64) -> Option<RawPixel> {
        let q = z.norm();
        (!(q <= 1e6)).then(|| escaped(n, q, 1000f64.ln(), 2.0))
    }
    fn singular(&self, n: u64, _max: u64) -> RawPixel {
        RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED }
    }
}

/// Magnet-Potenz mit ganzzahligem b.
pub(crate) struct MagPow {
    pub b: u32,
}

impl LaborFormula for MagPow {
    #[inline(always)]
    fn delta<T: Real>(&self, _ph: usize, _z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T> {
        let (g, w, dr, zm1) = (aux[0], aux[1], aux[2], aux[3]);
        let num = d * w + d.sqr() * dr - dc * zm1.sqr();
        let dz = dr + d.mul2() + dc;
        let dg = num / (dz * dr);
        let gg = g + dg;
        // S = Σ_{k=0}^{b−1} gg^k G^{b−1−k} (Horner): s ← s·gg + G^j
        let mut s = Cx::<T>::one();
        let mut gp = Cx::<T>::one();
        for _ in 1..self.b {
            gp = gp * g;
            s = s * gg + gp;
        }
        dg * s
    }
    fn deriv(&self, _ph: usize, z: Cx<f64>, c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let one = Cx::one();
        let n = z.sqr() + c - one;
        let d = z.mul2() + c - Cx::new(2.0, 0.0);
        let g = n / d;
        let d2 = d.sqr();
        let gz = (z.mul2() * d - n.mul2()) / d2;
        let gc = (d - n) / d2;
        let mut gb1 = Cx::one();
        for _ in 1..self.b {
            gb1 = gb1 * g;
        }
        let k = gb1.scale(self.b as f64);
        (k * gz, k * gc)
    }
    fn exit_before(&self, _ph: usize, z: Cx<f64>, n: u64) -> Option<RawPixel> {
        let q = z.norm();
        if !(q <= 1e4) {
            return Some(escaped(n, q, 100f64.ln(), self.b as f64));
        }
        let d1 = (z - Cx::one()).norm();
        if d1 < 1e-8 {
            let frac = crate::render::delta_rational::conv_frac(d1.sqrt(), 1e-4);
            return Some(RawPixel { n: sat_u32(n), frac, de: 0.0, flags: flags::CONVERGED });
        }
        None
    }
    fn singular(&self, _n: u64, max: u64) -> RawPixel {
        interior_px(max)
    }
    fn captured(&self, z: Cx<f64>) -> bool {
        (z - Cx::one()).norm() < 0.0025
    }
}

/// Newton-Hybrid.
pub(crate) struct Hybrid {
    pub sched: &'static [bool],
    pub m: u32,
    pub deg: f64,
}

impl LaborFormula for Hybrid {
    #[inline(always)]
    fn delta<T: Real>(&self, ph: usize, z: Cx<T>, _aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T> {
        if !self.sched[ph] {
            return (z.mul2() + d) * d + dc;
        }
        let zz = z + d;
        let mf = self.m as f64;
        let (s, zp, wp) = match self.m {
            3 => (zz + z, z.sqr(), zz.sqr()),
            4 => (zz.sqr() + zz * z + z.sqr(), z.sqr() * z, zz.sqr() * zz),
            _ => ((zz + z) * (zz.sqr() + z.sqr()), z.sqr().sqr(), zz.sqr().sqr()),
        };
        d.scale((mf - 1.0) / mf) - (d * s / (zp * wp)).scale(1.0 / mf)
    }
    fn deriv(&self, ph: usize, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        if !self.sched[ph] {
            return (z.mul2(), Cx::one());
        }
        let iz = Cx::one() / z;
        let mut p = iz;
        for _ in 1..self.m {
            p = p * iz;
        }
        let mf = self.m as f64;
        ((Cx::one() - p).scale((mf - 1.0) / mf), Cx::zero())
    }
    fn exit_before(&self, ph: usize, z: Cx<f64>, n: u64) -> Option<RawPixel> {
        let q = z.norm();
        if !(q <= 1e6) {
            return Some(escaped(n, q, 1000f64.ln(), self.deg));
        }
        if self.sched[ph] && q == 0.0 {
            return Some(RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED });
        }
        None
    }
    fn singular(&self, n: u64, _max: u64) -> RawPixel {
        RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED }
    }
}

/// Gedrehte Faltung `e^{iφ}·F(z) + c` der Betrags-/Tricorn-Formeln (`crate::rotfold`).
pub(crate) struct RotFold {
    pub f: FormulaId,
    pub rot: Cx<f64>,
    pub deg: f64,
}

impl LaborFormula for RotFold {
    #[inline(always)]
    fn delta<T: Real>(&self, _ph: usize, z: Cx<T>, _aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T> {
        use crate::render::delta::with_delta;
        let df: Cx<T> = with_delta!(self.f, D => D::step(z, d, Cx::zero()));
        Cx::new(T::from_f64(self.rot.re), T::from_f64(self.rot.im)) * df + dc
    }
    fn deriv(&self, _ph: usize, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        // Betrag der Jacobi-Matrix (Faltungen sind Isometrien): wie Potenz d
        let zp = if self.deg > 2.5 { z.sqr() } else { z };
        (self.rot * zp.scale(self.deg), Cx::one())
    }
    fn exit_before(&self, _ph: usize, z: Cx<f64>, n: u64) -> Option<RawPixel> {
        let q = z.norm();
        (!(q <= 1e6)).then(|| escaped(n, q, 1000f64.ln(), self.deg))
    }
    fn singular(&self, n: u64, _max: u64) -> RawPixel {
        RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED }
    }
}

enum Form {
    Pole(Pole),
    MagPow(MagPow),
    Hybrid(Hybrid),
    Rot(RotFold),
}

/// Optionen für [`HybridContext::new`].
#[derive(Clone, Copy, Debug, Default)]
pub struct HybridOptions {
    pub detect: bool,
    pub force_floatexp: bool,
}

#[derive(Clone, Copy, Debug)]
struct Cand {
    t: u32,
    z: Cx<FloatExp>,
    z64: Cx<f64>,
    phase: usize,
}

/// Alles, was die Pixel eines Bildes brauchen.
pub struct HybridContext {
    map: PixelMap,
    set: Arc<GenSet>,
    na: usize,
    l: usize,
    track_phase: Vec<usize>,
    offset_fe: Cx<FloatExp>,
    c_ref: Cx<f64>,
    spacing_fe: FloatExp,
    cos: f64,
    sin: f64,
    w: f64,
    h: f64,
    max_iter: u64,
    detect: bool,
    force_fe: bool,
    /// Schneller Weg: ganzes Pixel in f64 (Pixelabstand ≥ 2⁻⁴⁴⁰, alle Spurwerte im f64-Bereich)
    use_f64: bool,
    cands: Vec<Cand>,
    /// Sonderpunkte (f64) mit Ziel und Phase
    specials: Vec<(Cx<f64>, u32, u32, usize)>,
    form: Form,
}

impl HybridContext {
    pub fn new(frame: &FrameSpec, set: Arc<GenSet>, opts: HybridOptions) -> HybridContext {
        let loc = frame.location;
        let map = if set.julia { PixelMap::Julia } else { PixelMap::Param };
        let refpoint = if set.julia { &set.start } else { set.c.as_ref().expect("Parameter") };
        let offset_fe = -cx_fe(refpoint.offset_from(loc));
        let c_ref = set.c.as_ref().map_or(Cx::zero(), |c| {
            let (a, b) = c.to_f64();
            Cx::new(a, b)
        });
        let p = set.params;
        let sched = schedule(set.formula, &p);
        let l = sched.len();
        let track_phase: Vec<usize> = set.tracks.iter().map(|t| track_phase(t.kind) % l).collect();
        let mut cands = Vec::new();
        for (t, tr) in set.tracks.iter().enumerate() {
            if tr.z.is_empty() || (tr.z.len() == 1 && tr.end.is_open()) {
                continue;
            }
            cands.push(Cand { t: t as u32, z: cx_fe(tr.z[0]), z64: cx_f64(tr.z[0]), phase: track_phase[t] });
        }
        let specials = set
            .specials
            .iter()
            .filter(|s| (s.target.0 as usize) < set.tracks.len())
            .map(|s| (cx_f64(s.value), s.target.0, s.target.1, (track_phase[s.target.0 as usize] + s.target.1 as usize) % l))
            .collect();
        let form = match set.formula {
            FormulaId::PoleMandelbrot => Form::Pole(Pole { eps: p[0], p: Cx::new(p[1], p[2]) }),
            FormulaId::MagnetPower => Form::MagPow(MagPow { b: magnet_power_b(&p).unwrap_or(2) }),
            f if crate::rotfold::formula_has_rotation(f) => Form::Rot(RotFold { f, rot: crate::rotfold::rot64(&p), deg: f.info().degree }),
            _ => Form::Hybrid(Hybrid { sched, m: hybrid_m(&p), deg: FormulaId::NewtonHybrid.effective_degree(&p) }),
        };
        let spacing = loc.spacing(frame.height);
        let (cos, sin) = loc.rotation_cos_sin();
        let in_range = |o: &OrbitZ| (o.re == 0.0 || (-1000..900).contains(&o.exp_re)) && (o.im == 0.0 || (-1000..900).contains(&o.exp_im));
        let use_f64 = !opts.force_floatexp
            && spacing.log2_abs() > -440.0
            && set.tracks.iter().all(|t| t.z.iter().chain(t.aux.iter()).all(in_range) && t.special.iter().all(|s| in_range(&s.w)));
        HybridContext {
            use_f64,
            map,
            na: set.aux_count,
            l,
            track_phase,
            offset_fe,
            c_ref,
            spacing_fe: fe_of(spacing),
            cos,
            sin,
            w: frame.width as f64,
            h: frame.height as f64,
            max_iter: loc.max_iter,
            detect: opts.detect,
            force_fe: opts.force_floatexp,
            cands,
            specials,
            form,
            set,
        }
    }

    pub fn set(&self) -> &Arc<GenSet> {
        &self.set
    }

    pub fn number_label(&self) -> &'static str {
        if self.force_fe {
            "floatexp"
        } else if self.use_f64 {
            "f64"
        } else {
            "f64/floatexp"
        }
    }

    #[inline]
    fn start(&self, x: f64, y: f64) -> (Cx<FloatExp>, Cx<FloatExp>) {
        let dx = x + 0.5 - self.w / 2.0;
        let dy = self.h / 2.0 - (y + 0.5);
        let (rx, ry) = (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos);
        let d = Cx::new(self.spacing_fe.scale(rx), self.spacing_fe.scale(ry));
        match self.map {
            PixelMap::Param => (Cx::zero(), self.offset_fe + d),
            _ => (self.offset_fe + d, Cx::zero()),
        }
    }

    /// Ein Pixel.
    pub fn pixel(&self, x: u32, y: u32) -> RawPixel {
        self.pixel_at(x as f64, y as f64, self.detect).0
    }

    /// Ein Pixel mit Detektor: Ergebnis und Fehlerschranke Σ (Pixel).
    pub fn pixel_checked(&self, x: u32, y: u32) -> (RawPixel, f64) {
        self.pixel_at(x as f64, y as f64, true)
    }

    fn pixel_at(&self, x: f64, y: f64, detect: bool) -> (RawPixel, f64) {
        let mut st = TileStats::default();
        let cancel = AtomicBool::new(false);
        match &self.form {
            Form::Pole(f) => self.run_any(f, x, y, detect, &mut st, &cancel),
            Form::MagPow(f) => self.run_any(f, x, y, detect, &mut st, &cancel),
            Form::Hybrid(f) => self.run_any(f, x, y, detect, &mut st, &cancel),
            Form::Rot(f) => self.run_any(f, x, y, detect, &mut st, &cancel),
        }
    }

    #[inline(always)]
    fn next_idx(&self, t: usize, m: usize) -> (usize, usize) {
        let tr = &self.set.tracks[t];
        if m + 1 < tr.z.len() {
            return (t, m + 1);
        }
        match tr.end {
            TrackEnd::Continue { track, m } => (track as usize, m as usize),
            TrackEnd::Wrap => (t, 0),
            _ => (t, m),
        }
    }

    #[inline(always)]
    fn at_open_end(&self, t: usize, m: usize) -> bool {
        let tr = &self.set.tracks[t];
        tr.end.is_open() && m + 1 >= tr.z.len()
    }

    #[inline(always)]
    fn safe64(&self, t: usize, m: usize, d: Cx<FloatExp>, dc_ok: bool) -> bool {
        if self.force_fe || !dc_ok {
            return false;
        }
        let ok = |o: &OrbitZ| (o.re == 0.0 || (o.exp_re as i64).abs() < SAFE_LOG2) && (o.im == 0.0 || (o.exp_im as i64).abs() < SAFE_LOG2);
        let fe_ok = |x: FloatExp| x.is_zero() || x.raw().1.abs() < SAFE_LOG2;
        let tr = &self.set.tracks[t];
        fe_ok(d.re) && fe_ok(d.im) && ok(&tr.z[m]) && tr.aux[m * self.na..(m + 1) * self.na].iter().all(ok)
    }

    fn run<F: LaborFormula>(&self, f: &F, x: f64, y: f64, detect: bool, st: &mut TileStats, cancel: &AtomicBool) -> (RawPixel, f64) {
        let na = self.na;
        let l = self.l;
        let (dz0, dc) = self.start(x, y);
        let dc64 = Cx::new(dc.re.to_f64(), dc.im.to_f64());
        let dc_ok = (dc.re.is_zero() || dc.re.raw().1.abs() < SAFE_LOG2) && (dc.im.is_zero() || dc.im.raw().1.abs() < SAFE_LOG2);
        let c64 = self.c_ref + dc64;
        let julia = self.map != PixelMap::Param;
        let max = self.max_iter;
        let mut auxf: Vec<Cx<FloatExp>> = vec![Cx::zero(); na];
        let mut aux64: Vec<Cx<f64>> = vec![Cx::zero(); na];
        let (mut t, mut m) = (0usize, 0usize);
        let mut d = dz0;
        let mut n = 0u64;
        let s = self.spacing_fe;
        let eps = FloatExp::from_f64(DETECT_EPS);
        let mut tt = if julia { Cx::<FloatExp>::one() } else { Cx::zero() };
        let mut sigma = FloatExp::zero();
        let fin = |px: RawPixel, sigma: FloatExp| -> (RawPixel, f64) {
            let sg = sigma.to_f64();
            let mut px = px;
            if detect && px.flags & (flags::ESCAPED | flags::CONVERGED) != 0 && !(sg <= DETECT_TAU) {
                px.flags |= flags::APPROX;
            }
            (px, sg)
        };
        let full = |t: usize, m: usize, d: Cx<FloatExp>| -> Cx<f64> {
            let z = cx_fe(self.set.tracks[t].z[m]) + d;
            Cx::new(z.re.to_f64(), z.im.to_f64())
        };
        let mut z64 = full(t, m, d);
        if self.rebase(&mut t, &mut m, &mut d, z64, 0, st) {
            z64 = full(t, m, d);
        }
        let mut guard = 0u32;
        loop {
            let ph = (n % l as u64) as usize;
            debug_assert_eq!((self.track_phase[t] + m) % l, ph);
            if let Some(px) = f.exit_before(ph, z64, n) {
                st.iterations += n;
                return fin(px, sigma);
            }
            if n >= max {
                st.iterations += max;
                st.interior += 1;
                return (interior_px(max), sigma.to_f64());
            }
            guard = guard.wrapping_add(1);
            if guard & 0xFFFF == 0 && is_cancelled(cancel) {
                return (RawPixel { flags: flags::PENDING, ..Default::default() }, 0.0);
            }
            if detect {
                let (fz, fc) = f.deriv(ph, z64, c64);
                let fz = fz.convert::<FloatExp>();
                tt = if julia { fz * tt } else { fz * tt + fc.convert::<FloatExp>() };
            }
            let tr = &self.set.tracks[t];
            let a = &tr.aux[m * na..(m + 1) * na];
            let zr = tr.z[m];
            let (t1, m1) = self.next_idx(t, m);
            let mut done = false;
            if !detect && self.safe64(t, m, d, dc_ok) {
                for (o, v) in aux64.iter_mut().zip(a) {
                    *o = cx_f64(*v);
                }
                let r = f.delta(ph, cx_f64(zr), &aux64, Cx::new(d.re.to_f64(), d.im.to_f64()), dc64);
                let rn = r.norm();
                if rn > LO64 * LO64 && rn.is_finite() {
                    d = r.convert();
                    done = true;
                }
            }
            if !done {
                for (o, v) in auxf.iter_mut().zip(a) {
                    *o = cx_fe(*v);
                }
                d = f.delta(ph, cx_fe(zr), &auxf, d, dc);
            }
            st.steps += 1;
            n += 1;
            t = t1;
            m = m1;
            if !(d.re.is_finite() && d.im.is_finite()) {
                st.iterations += n;
                return fin(f.singular(n, max), sigma);
            }
            let z_new = full(t, m, d);
            let step = (z_new - z64).abs();
            z64 = z_new;
            if detect && step >= 1e-4 && !f.captured(z64) {
                let sig = tt.abs() * s;
                if sig.is_zero() {
                    sigma = FloatExp::from_f64(f64::INFINITY);
                } else {
                    sigma = sigma + eps * d.abs() / sig;
                }
            }
            if self.rebase(&mut t, &mut m, &mut d, z64, (n % l as u64) as usize, st) {
                z64 = full(t, m, d);
            }
        }
    }

    /// Schneller Weg (ganz in f64), sonst gemischt f64/floatexp bzw. mit Detektor.
    fn run_any<F: LaborFormula>(&self, f: &F, x: f64, y: f64, detect: bool, st: &mut TileStats, cancel: &AtomicBool) -> (RawPixel, f64) {
        if self.use_f64 && !detect {
            let mut st64 = TileStats::default();
            if let Some(px) = self.run64(f, x, y, &mut st64, cancel) {
                st.add(&st64);
                return (px, 0.0);
            }
        }
        self.run(f, x, y, detect, st, cancel)
    }

    /// Ganze Pixelschleife in f64 (gleiche Logik wie [`HybridContext::run`]). Sicher, weil der Pixelabstand
    /// ≥ 2⁻⁴⁴⁰ ist: δ fällt nur in anziehenden Gebieten (Pixel und Referenz laufen in denselben Zyklus)
    /// weit darunter, und dort ist das Ergebnis stabil.
    fn run64<F: LaborFormula>(&self, f: &F, x: f64, y: f64, st: &mut TileStats, cancel: &AtomicBool) -> Option<RawPixel> {
        let na = self.na;
        let l = self.l as u64;
        let (dz0, dc0) = self.start(x, y);
        let mut d = Cx::new(dz0.re.to_f64(), dz0.im.to_f64());
        let dc = Cx::new(dc0.re.to_f64(), dc0.im.to_f64());
        let max = self.max_iter;
        let mut aux: Vec<Cx<f64>> = vec![Cx::zero(); na];
        let (mut t, mut m) = (0usize, 0usize);
        let mut n = 0u64;
        let zf = |t: usize, m: usize| cx_f64(self.set.tracks[t].z[m]);
        let mut z = zf(t, m) + d;
        if self.rebase64(&mut t, &mut m, &mut d, z, 0, st) {
            z = zf(t, m) + d;
        }
        loop {
            let ph = (n % l) as usize;
            if let Some(px) = f.exit_before(ph, z, n) {
                st.iterations += n;
                return Some(px);
            }
            if n >= max {
                st.iterations += max;
                st.interior += 1;
                return Some(interior_px(max));
            }
            if n & 0xFFFF == 0xFFFF && is_cancelled(cancel) {
                return Some(RawPixel { flags: flags::PENDING, ..Default::default() });
            }
            let tr = &self.set.tracks[t];
            for (o, v) in aux.iter_mut().zip(&tr.aux[m * na..(m + 1) * na]) {
                *o = cx_f64(*v);
            }
            let (t1, m1) = self.next_idx(t, m);
            d = f.delta(ph, zf(t, m), &aux, d, dc);
            st.steps += 1;
            n += 1;
            t = t1;
            m = m1;
            if !(d.re.is_finite() && d.im.is_finite()) {
                st.iterations += n;
                return Some(f.singular(n, max));
            }
            z = zf(t, m) + d;
            if self.rebase64(&mut t, &mut m, &mut d, z, (n % l) as usize, st) {
                z = zf(t, m) + d;
            }
        }
    }

    /// [`HybridContext::rebase`] in f64.
    fn rebase64(&self, t: &mut usize, m: &mut usize, d: &mut Cx<f64>, z: Cx<f64>, ph: usize, st: &mut TileStats) -> bool {
        let mut changed = false;
        let tr = &self.set.tracks[*t];
        if let Some(sp) = tr.special.get(*m)
            && let Some(&(_, tt, mm, sph)) = self.specials.get(sp.index as usize)
            && sph == ph
            && (tt as usize, mm as usize) != (*t, *m)
        {
            let w = cx_f64(sp.w) + *d;
            if w.norm() < d.norm() {
                *d = w;
                *t = tt as usize;
                *m = mm as usize;
                st.rebases += 1;
                changed = true;
            }
        }
        let dn = d.norm();
        if !changed && dn > MACRO_NORM {
            let mut best: Option<(f64, u32, u32)> = None;
            for &(q, tt, mm, sph) in &self.specials {
                if sph != ph {
                    continue;
                }
                let e = (z - q).norm();
                if e < dn && best.is_none_or(|b| e < b.0) && (tt as usize, mm as usize) != (*t, *m) {
                    best = Some((e, tt, mm));
                }
            }
            if let Some((_, tt, mm)) = best {
                let k = cx_f64(self.set.tracks[tt as usize].z[mm as usize]);
                *d = (cx_f64(self.set.tracks[*t].z[*m]) - k) + *d;
                *t = tt as usize;
                *m = mm as usize;
                st.rebases += 1;
                changed = true;
            }
        }
        if self.at_open_end(*t, *m)
            && let Some(c) = self.cands.iter().filter(|c| c.phase == ph).min_by(|a, b| (z - a.z64).norm().total_cmp(&(z - b.z64).norm()))
        {
            *d = (cx_f64(self.set.tracks[*t].z[*m]) - c.z64) + *d;
            *t = c.t as usize;
            *m = 0;
            st.rebases += 1;
            changed = true;
        }
        changed
    }

    /// Rebasing nach einem Schritt (bzw. am Start); `ph` = Phase des nächsten Schritts.
    fn rebase(&self, t: &mut usize, m: &mut usize, d: &mut Cx<FloatExp>, z64: Cx<f64>, ph: usize, st: &mut TileStats) -> bool {
        let mut changed = false;
        let tr = &self.set.tracks[*t];
        if let Some(sp) = tr.special.get(*m)
            && let Some(&(_, tt, mm, sph)) = self.specials.get(sp.index as usize)
            && sph == ph
            && (tt as usize, mm as usize) != (*t, *m)
        {
            let w = cx_fe(sp.w) + *d;
            if w.norm() < d.norm() {
                *d = w;
                *t = tt as usize;
                *m = mm as usize;
                st.rebases += 1;
                changed = true;
            }
        }
        let dn = d.norm();
        if !changed && dn.log2_abs() > 2.0 * MACRO_LOG2 {
            let dn64 = dn.to_f64();
            let mut best: Option<(f64, u32, u32)> = None;
            for &(q, tt, mm, sph) in &self.specials {
                if sph != ph {
                    continue;
                }
                let e = (z64 - q).norm();
                if e < dn64 && best.is_none_or(|b| e < b.0) && (tt as usize, mm as usize) != (*t, *m) {
                    best = Some((e, tt, mm));
                }
            }
            if let Some((_, tt, mm)) = best {
                let k = cx_fe(self.set.tracks[tt as usize].z[mm as usize]);
                *d = (cx_fe(self.set.tracks[*t].z[*m]) - k) + *d;
                *t = tt as usize;
                *m = mm as usize;
                st.rebases += 1;
                changed = true;
            }
        }
        if self.at_open_end(*t, *m)
            && let Some(c) = self
                .cands
                .iter()
                .filter(|c| c.phase == ph)
                .min_by(|a, b| (z64 - a.z64).norm().total_cmp(&(z64 - b.z64).norm()))
        {
            *d = (cx_fe(self.set.tracks[*t].z[*m]) - c.z) + *d;
            *t = c.t as usize;
            *m = 0;
            st.rebases += 1;
            changed = true;
        }
        changed
    }
}

/// Rechnet eine Kachel (parallel über die Zeilen).
pub fn hybrid_tile(ctx: &HybridContext, tile: &Tile, cancel: &AtomicBool, progress: Progress<'_>) -> Result<(RawImage, TileStats), Cancelled> {
    let t0 = Instant::now();
    let (ow, oh) = (tile.out_width(), tile.out_height());
    let done = AtomicU64::new(0);
    let rows: Vec<(Vec<RawPixel>, TileStats)> = (0..oh)
        .into_par_iter()
        .map(|j| {
            let mut st = TileStats::default();
            let mut row = Vec::with_capacity(ow as usize);
            for i in 0..ow {
                if is_cancelled(cancel) {
                    break;
                }
                let (x, y) = tile.frame_pixel(i, j);
                let (x, y) = (x as f64, y as f64);
                let px = match &ctx.form {
                    Form::Pole(f) => ctx.run_any(f, x, y, ctx.detect, &mut st, cancel).0,
                    Form::MagPow(f) => ctx.run_any(f, x, y, ctx.detect, &mut st, cancel).0,
                    Form::Hybrid(f) => ctx.run_any(f, x, y, ctx.detect, &mut st, cancel).0,
                    Form::Rot(f) => ctx.run_any(f, x, y, ctx.detect, &mut st, cancel).0,
                };
                row.push(px);
                st.pixels += 1;
            }
            let dn = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress(dn as f32 / oh.max(1) as f32);
            (row, st)
        })
        .collect();
    if is_cancelled(cancel) {
        return Err(Cancelled);
    }
    let mut img = RawImage { width: ow, height: oh, pixels: Vec::with_capacity((ow * oh) as usize) };
    let mut stats = TileStats::default();
    for (row, st) in rows {
        img.pixels.extend(row);
        stats.add(&st);
    }
    stats.seconds = t0.elapsed().as_secs_f64();
    Ok((img, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hp_labor::hp_step;
    use fz_num::CFixed;

    /// Delta-Formeln gegen die Differenz zweier Hochpräzisionsschritte (Plan §9: rel. < 2⁻⁴⁰).
    #[test]
    fn delta_equals_hp_difference() {
        let frac = 20;
        let c = (-0.71, 0.23);
        let cases: [(FormulaId, [f64; 4], usize); 9] = [
            (FormulaId::BurningShip, [30.0, 0.0, 0.0, 0.0], 0),
            (FormulaId::PerpendicularCeltic, [-117.0, 0.0, 0.0, 0.0], 0),
            (FormulaId::BurningShip3, [45.0, 0.0, 0.0, 0.0], 0),
            (FormulaId::PoleMandelbrot, [0.15, 0.5, 0.0, 0.0], 0),
            (FormulaId::PoleMandelbrot, [0.1, 0.4, 0.3, 0.0], 0),
            (FormulaId::MagnetPower, [3.0, 0.0, 0.0, 0.0], 0),
            (FormulaId::MagnetPower, [5.0, 0.0, 0.0, 0.0], 0),
            (FormulaId::NewtonHybrid, [4.0, 0.0, 0.0, 0.0], 0),
            (FormulaId::NewtonHybrid, [5.0, 1.0, 0.0, 0.0], 1),
        ];
        let to_fx = |v: Cx<FloatExp>| CFixed::new(fz_num::fixed::Fixed::from_floatexp(v.re, frac), fz_num::fixed::Fixed::from_floatexp(v.im, frac));
        for (f, p, ph) in cases {
            let sched = schedule(f, &p);
            let form = match f {
                FormulaId::PoleMandelbrot => Form::Pole(Pole { eps: p[0], p: Cx::new(p[1], p[2]) }),
                FormulaId::MagnetPower => Form::MagPow(MagPow { b: p[0] as u32 }),
                f if crate::rotfold::formula_has_rotation(f) => Form::Rot(RotFold { f, rot: crate::rotfold::rot64(&p), deg: f.info().degree }),
                _ => Form::Hybrid(Hybrid { sched, m: hybrid_m(&p), deg: 1.4 }),
            };
            for &z in &[(0.7, 0.4), (-1.3, 0.2), (0.05, -0.9)] {
                for &(lg, dir) in &[(-3.0f64, (0.6, 0.8)), (-30.0, (-0.28, 0.96)), (-300.0, (1.0, 0.0))] {
                    let cf = CFixed::from_f64(c.0, c.1, frac);
                    let zf = CFixed::from_f64(z.0, z.1, frac);
                    let mut aux = Vec::new();
                    let nz = hp_step(f, &p, &cf, ph, &zf, &mut aux).unwrap();
                    let auxf: Vec<Cx<FloatExp>> = aux.iter().map(|&a| cx_fe(a)).collect();
                    let d = Cx::new(FloatExp::from_mant_exp(dir.0, 0), FloatExp::from_mant_exp(dir.1, 0))
                        .scale_by(FloatExp::from_mant_exp(1.0, (lg * std::f64::consts::LOG2_10) as i64));
                    let dc = if sched[ph] { Cx::zero() } else { d.scale(0.3) };
                    let mut a2 = Vec::new();
                    let nz2 = hp_step(f, &p, &cf.add(&to_fx(dc)), ph, &zf.add(&to_fx(d)), &mut a2).unwrap();
                    let diff = nz2.sub(&nz);
                    let want = Cx::new(diff.re.to_floatexp(), diff.im.to_floatexp());
                    let zz = Cx::new(FloatExp::from_f64(z.0), FloatExp::from_f64(z.1));
                    let got = match &form {
                        Form::Pole(v) => v.delta(ph, zz, &auxf, d, dc),
                        Form::MagPow(v) => v.delta(ph, zz, &auxf, d, dc),
                        Form::Hybrid(v) => v.delta(ph, zz, &auxf, d, dc),
                        Form::Rot(v) => v.delta(ph, zz, &auxf, d, dc),
                    };
                    let rel = (got - want).abs().log2_abs() - want.abs().log2_abs();
                    assert!(rel < -40.0, "{f:?} {p:?} Z={z:?} |δ|=1e{lg}: rel 2^{rel:.1}");
                }
            }
        }
    }

    /// Pol-Mandelbrot am kritischen Punkt: `A = f'(q) = 0`, δ' von zweiter Ordnung und relativ genau.
    #[test]
    fn pole_taylor_form_at_critical_point() {
        let frac = 20;
        let p = [0.15, 0.5, 0.0, 0.0];
        let mut e = fz_num::Elem::new(frac);
        let q = crate::hp_labor::pole_critical_points(&p, &mut e).remove(0);
        let cf = CFixed::from_f64(-1.5, 0.1, frac);
        let mut aux = Vec::new();
        let nz = hp_step(FormulaId::PoleMandelbrot, &p, &cf, 0, &q, &mut aux).unwrap();
        assert!(cx_fe(aux[0]).abs().log2_abs() < -1000.0, "f'(q) = 0");
        let d = Cx::new(FloatExp::from_mant_exp(0.6, -500), FloatExp::from_mant_exp(0.8, -500));
        let to_fx = |v: Cx<FloatExp>| CFixed::new(fz_num::fixed::Fixed::from_floatexp(v.re, frac), fz_num::fixed::Fixed::from_floatexp(v.im, frac));
        let mut a2 = Vec::new();
        let nz2 = hp_step(FormulaId::PoleMandelbrot, &p, &cf, 0, &q.add(&to_fx(d)), &mut a2).unwrap();
        let diff = nz2.sub(&nz);
        let want = Cx::new(diff.re.to_floatexp(), diff.im.to_floatexp());
        let auxf: Vec<Cx<FloatExp>> = aux.iter().map(|&a| cx_fe(a)).collect();
        let got = Pole { eps: p[0], p: Cx::new(p[1], p[2]) }.delta(0, cx_fe(OrbitZ::from_f64(q.to_f64().0, 0.0)), &auxf, d, Cx::zero());
        let rel = (got - want).abs().log2_abs() - want.abs().log2_abs();
        assert!(want.abs().log2_abs() < -950.0, "zweite Ordnung: {}", want.abs().log2_abs());
        assert!(rel < -40.0, "rel 2^{rel:.1}");
    }
}
