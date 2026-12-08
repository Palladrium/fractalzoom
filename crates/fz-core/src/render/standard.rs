//! Standard-Weg: direkte Iteration in f64 (`docs/spec/formeln.md` §1, §3, §3.1).
//!
//! Gilt für alle Standard-Formeln, für die Deep-Formeln im Julia-Modus und – wenn die Engine es
//! wünscht – für Deep-Formeln bei flachem Zoom. Pixel `p` = Mitte (f64) + gedrehter Versatz.

// `!(a <= b)` ist Absicht: NaN und ±inf gelten als entkommen bzw. ungültig.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rayon::prelude::*;

use fz_num::Cx;

use crate::formula::{ComputePath, FormulaId};
use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::render::{TileStats, interior_px, sat_u32, smooth_frac};
use crate::types::{RawImage, RawPixel, flags};

type C = Cx<f64>;

#[inline(always)]
fn c(re: f64, im: f64) -> C {
    Cx::new(re, im)
}

// --- komplexe Funktionen (Hauptzweige) -------------------------------------------------------
#[inline]
fn cexp(z: C) -> C {
    let e = z.re.exp();
    c(e * z.im.cos(), e * z.im.sin())
}
#[inline]
fn csin(z: C) -> C {
    c(z.re.sin() * z.im.cosh(), z.re.cos() * z.im.sinh())
}
#[inline]
fn ccos(z: C) -> C {
    c(z.re.cos() * z.im.cosh(), -z.re.sin() * z.im.sinh())
}
#[inline]
fn ccosh(z: C) -> C {
    c(z.re.cosh() * z.im.cos(), z.re.sinh() * z.im.sin())
}
#[inline]
fn clog(z: C) -> C {
    c(0.5 * z.norm().ln(), z.im.atan2(z.re))
}
#[inline]
fn cpowi(z: C, n: u32) -> C {
    let mut r = z;
    for _ in 1..n {
        r = r * z;
    }
    r
}
#[inline]
fn finite(z: C) -> bool {
    z.re.is_finite() && z.im.is_finite()
}

/// Direkter Schritt `z ← f(z)` einer Deep-Formel mit Parameter `c` (f64, `formeln.md` §2.2).
#[inline]
pub fn direct_step(f: FormulaId, z: C, cc: C) -> C {
    use FormulaId::*;
    let (x, y) = (z.re, z.im);
    match f {
        Mandelbrot => z.sqr() + cc,
        Multibrot3 => cpowi(z, 3) + cc,
        Multibrot4 => z.sqr().sqr() + cc,
        Multibrot5 => z.sqr().sqr() * z + cc,
        Tricorn => z.conj().sqr() + cc,
        Tricorn3 => cpowi(z.conj(), 3) + cc,
        BurningShip => c(x * x - y * y + cc.re, -2.0 * (x * y).abs() + cc.im),
        BurningShip3 => {
            let (ax, ay) = (x.abs(), y.abs());
            c(ax * ax * ax - 3.0 * ax * y * y + cc.re, -(3.0 * x * x * ay - ay * ay * ay) + cc.im)
        }
        Celtic => c((x * x - y * y).abs() + cc.re, 2.0 * x * y + cc.im),
        Buffalo => c((x * x - y * y).abs() + cc.re, -2.0 * (x * y).abs() + cc.im),
        PerpendicularMandelbrot => c(x * x - y * y + cc.re, -2.0 * x.abs() * y + cc.im),
        PerpendicularBurningShip => c(x * x - y * y + cc.re, -2.0 * x * y.abs() + cc.im),
        Heart => c(x * x - y * y + cc.re, 2.0 * x.abs() * y + cc.im),
        CelticMandelbar => c((x * x - y * y).abs() + cc.re, -2.0 * x * y + cc.im),
        PerpendicularCeltic => c((x * x - y * y).abs() + cc.re, -2.0 * x.abs() * y + cc.im),
        other => panic!("direct_step: {other:?} ist keine Deep-Formel"),
    }
}

/// Reicht f64 für diesen Ausschnitt? (`formeln.md` §4: Pixelabstand ≥ max(|Mitte|, 1)·2⁻⁵⁰)
pub fn standard_precision_ok(frame: &FrameSpec) -> bool {
    let (re, im) = frame.location.center_f64();
    let m = re.abs().max(im.abs()).max(1.0);
    frame.spacing_log2() >= m.log2() - 50.0
}

/// Vorberechnete Werte für die Pixel eines Bildes.
struct Std {
    f: FormulaId,
    center: C,
    s: f64,
    cos: f64,
    sin: f64,
    w: f64,
    h: f64,
    max_iter: u64,
    julia: Option<C>,
    params: [f64; 4],
    seq: Vec<bool>,
    want_de: bool,
    bailout: f64,
    degree: f64,
}

impl Std {
    fn new(frame: &FrameSpec) -> Std {
        let loc = frame.location;
        let info = loc.formula.info();
        let (cr, ci) = loc.center_f64();
        let (cos, sin) = loc.rotation_cos_sin();
        let julia = if info.julia_capable || info.pixel_is_z0 {
            loc.julia.or(if loc.formula == FormulaId::Glynn { Some(info.default_julia) } else { None })
        } else {
            None
        };
        let mut seq: Vec<bool> = loc.lyapunov_seq.chars().filter_map(|ch| match ch {
            'A' | 'a' => Some(true),
            'B' | 'b' => Some(false),
            _ => None,
        }).collect();
        if seq.is_empty() {
            seq = vec![true, false];
        }
        Std {
            f: loc.formula,
            center: c(cr, ci),
            s: loc.spacing(frame.height).to_f64(),
            cos,
            sin,
            w: frame.width as f64,
            h: frame.height as f64,
            max_iter: loc.max_iter,
            julia: julia.map(|(a, b)| c(a, b)),
            params: loc.params,
            seq,
            want_de: frame.want_de,
            bailout: info.bailout,
            degree: info.degree,
        }
    }

    #[inline]
    fn point(&self, x: f64, y: f64) -> C {
        let dx = (x + 0.5 - self.w / 2.0) * self.s;
        let dy = (self.h / 2.0 - (y + 0.5)) * self.s;
        c(self.center.re + dx * self.cos - dy * self.sin, self.center.im + dx * self.sin + dy * self.cos)
    }

    fn pixel(&self, p: C, steps: &mut u64) -> RawPixel {
        use FormulaId::*;
        let mi = self.max_iter;
        let f = self.f;
        // P4-C4: Drehwinkel φ ≠ 0 der Betrags-/Tricorn-Formeln (`crate::rotfold`)
        if crate::rotfold::active_params(f, &self.params) {
            return crate::rotfold::std_pixel(f, p, self.julia, &self.params, mi, self.bailout, self.degree, steps);
        }
        if f.info().path == ComputePath::Deep {
            return self.deep_direct(p, steps);
        }
        match f {
            Newton3 => convergent(p, mi, 1e10, steps, |z| {
                let d = z.sqr().scale(3.0);
                nz(d).then(|| (cpowi(z, 3).scale(2.0) + Cx::one()) / d)
            }, |z| nearest(z, &ROOTS3)),
            Newton4 => convergent(p, mi, 1e10, steps, |z| {
                let d = cpowi(z, 3).scale(4.0);
                nz(d).then(|| z - (cpowi(z, 4) - Cx::one()) / d)
            }, |z| nearest(z, &ROOTS4)),
            Newton5 => convergent(p, mi, 1e10, steps, |z| {
                let d = cpowi(z, 4).scale(5.0);
                nz(d).then(|| z - (cpowi(z, 5) - Cx::one()) / d)
            }, |z| nearest(z, &roots5())),
            NewtonCycle => convergent(p, mi, 1e10, steps, |z| {
                let d = z.sqr().scale(3.0) - c(2.0, 0.0);
                nz(d).then(|| z - (cpowi(z, 3) - z.scale(2.0) + c(2.0, 0.0)) / d)
            }, |z| nearest(z, &ROOTS_CYCLE)),
            Newton8 => convergent(p, mi, 1e10, steps, |z| {
                let z3 = cpowi(z, 3);
                let z4 = z3 * z;
                let d = (z4 * z3).scale(8.0) + z3.scale(60.0);
                nz(d).then(|| z - (z4.sqr() + z4.scale(15.0) - c(16.0, 0.0)) / d)
            }, |z| nearest(z, &roots8())),
            NewtonSin => convergent(p, mi, 1e10, steps, |z| {
                let d = ccos(z);
                nz(d).then(|| z - csin(z) / d)
            }, |z| ((z.re / std::f64::consts::PI).round() as i64).rem_euclid(8) as u32),
            Halley3 => convergent(p, mi, 1e10, steps, |z| {
                let z3 = cpowi(z, 3);
                let d = z3.scale(2.0) + Cx::one();
                nz(d).then(|| z * (z3 + c(2.0, 0.0)) / d)
            }, |z| nearest(z, &ROOTS3)),
            Nova => {
                let r = c(self.params[0], self.params[1]);
                let (z0, cc) = match self.julia {
                    Some(k) => (p, k),
                    None => (Cx::one(), p),
                };
                convergent(z0, mi, 1e6, steps, |z| {
                    let d = z.sqr().scale(3.0);
                    nz(d).then(|| z - r * (cpowi(z, 3) - Cx::one()) / d + cc)
                }, |_| 0)
            }
            Magnet1 | Magnet2 => {
                let (z0, cc) = match self.julia {
                    Some(k) => (p, k),
                    None => (Cx::zero(), p),
                };
                let one = Cx::one();
                let two = c(2.0, 0.0);
                let c1 = cc - one;
                let c2 = cc - two;
                let magnet2 = f == Magnet2;
                magnet(z0, mi, self.bailout, steps, |z| {
                    let (num, den) = if magnet2 {
                        (cpowi(z, 3) + (c1 * z).scale(3.0) + c1 * c2, z.sqr().scale(3.0) + (c2 * z).scale(3.0) + c1 * c2 + one)
                    } else {
                        (z.sqr() + c1, z.scale(2.0) + c2)
                    };
                    nz(den).then(|| (num / den).sqr())
                })
            }
            Phoenix => {
                let pp = c(self.params[0], self.params[1]);
                let (z0, cc) = match self.julia {
                    Some(k) => (p, k),
                    None => (Cx::zero(), p),
                };
                let mut prev = Cx::zero();
                self.escape(z0, steps, |z| {
                    let next = z.sqr() + cc + pp * prev;
                    prev = z;
                    next
                })
            }
            Lambda => {
                let (z0, cc) = self.jz(p, c(0.5, 0.0));
                self.escape(z0, steps, |z| cc * z * (Cx::one() - z))
            }
            Sine => {
                let (z0, cc) = self.jz(p, c(std::f64::consts::FRAC_PI_2, 0.0));
                escape_custom(z0, mi, steps, |z| !(z.im.abs() <= 50.0), |z| cc * csin(z))
            }
            Exp => {
                let (z0, cc) = self.jz(p, Cx::zero());
                escape_custom(z0, mi, steps, |z| !(z.re <= 50.0) || !finite(z), |z| cc * cexp(z))
            }
            Cosh => {
                let (z0, cc) = self.jz(p, Cx::zero());
                escape_custom(z0, mi, steps, |z| !(z.re.abs() <= 50.0) || !finite(z), |z| ccosh(z) + cc)
            }
            Tetration => {
                if p.re == 0.0 && p.im == 0.0 {
                    return interior_px(mi);
                }
                let lc = clog(p);
                tetration(lc, mi, steps)
            }
            Manowar => {
                let (z0, cc) = self.jz(p, Cx::zero());
                let mut prev = Cx::zero();
                self.escape(z0, steps, |z| {
                    let next = z.sqr() + prev + cc;
                    prev = z;
                    next
                })
            }
            Spider => {
                let mut cc = p;
                self.escape(Cx::zero(), steps, |z| {
                    let next = z.sqr() + cc;
                    cc = cc.scale(0.5) + next;
                    next
                })
            }
            Glynn => {
                let cc = self.julia.unwrap_or(c(-0.2, 0.0));
                let e = self.params[0];
                let r = self.bailout;
                let (r2, ln_r) = (r * r, r.ln());
                let deg = if e > 0.0 { e } else { self.degree };
                run_escape(p, mi, steps, |z| !(z.norm() <= r2), |z| {
                    if z.re == 0.0 && z.im == 0.0 { cc } else { cexp(clog(z).scale(e)) + cc }
                }, |z| smooth_frac(z.norm(), ln_r, deg))
            }
            Collatz => escape_custom(p, mi, steps, |z| !(z.im.abs() <= 20.0) || !(z.norm() <= 1e8), |z| {
                let pi = std::f64::consts::PI;
                (c(2.0, 0.0) + z.scale(7.0) - (c(2.0, 0.0) + z.scale(5.0)) * ccos(z.scale(pi))).scale(0.25)
            }),
            Barnsley1 | Barnsley2 | Barnsley3 => {
                let (z0, cc) = match self.julia {
                    Some(k) => (p, k),
                    None => (p, p),
                };
                let one = Cx::one();
                escape_custom(z0, mi, steps, |z| !(z.norm() <= 4.0), |z| match f {
                    Barnsley1 => {
                        if z.re >= 0.0 { (z - one) * cc } else { (z + one) * cc }
                    }
                    Barnsley2 => {
                        if z.re * cc.im + cc.re * z.im >= 0.0 { (z - one) * cc } else { (z + one) * cc }
                    }
                    _ => {
                        let base = z.sqr() - one;
                        if z.re <= 0.0 { base + cc.scale(z.re) } else { base }
                    }
                })
            }
            Sierpinski => escape_custom(p, mi, steps, |z| !(z.norm() <= 127.0), |z| {
                if z.im > 0.5 {
                    c(2.0 * z.re, 2.0 * z.im - 1.0)
                } else if z.re > 0.5 {
                    c(2.0 * z.re - 1.0, 2.0 * z.im)
                } else {
                    c(2.0 * z.re, 2.0 * z.im)
                }
            }),
            InverseMandelbrot => {
                if p.re == 0.0 && p.im == 0.0 {
                    return RawPixel { n: 0, frac: 0.0, de: 0.0, flags: flags::ESCAPED };
                }
                let cc = Cx::one() / p;
                self.escape(Cx::zero(), steps, |z| z.sqr() + cc)
            }
            Lyapunov => lyapunov(p, mi, &self.seq, steps),
            // P4-C3: Fibonacci-Formeln (zwei Register z, w = z_{n−1}); Start (z₀, z₋₁) aus den
            // Formelparametern, Julia: beide Register = Pixel
            FibonacciMandelbrot | FibonacciCeltic => {
                let (z0, w0, cc) = match self.julia {
                    Some(k) => (p, p, k),
                    None => (c(self.params[0], 0.0), c(self.params[1], 0.0), p),
                };
                let celtic = f == FibonacciCeltic;
                let mut w = w0;
                self.escape(z0, steps, |z| {
                    let pr = z * w;
                    let pr = if celtic { c(pr.re.abs(), pr.im) } else { pr };
                    w = z;
                    pr + cc
                })
            }
            // P4-C4: Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, Twist (`standard_labor.rs`)
            PoleMandelbrot | MagnetPower | NewtonHybrid | TwistMandelbrot => {
                crate::render::standard_labor::pixel(f, p, self.julia, &self.params, mi, self.bailout, steps)
            }
            _ => unreachable!("Deep-Formeln oben behandelt"),
        }
    }

    /// Startwert/Parameter für Julia-fähige Formeln: Julia → (p, k), sonst (z0, p).
    #[inline]
    fn jz(&self, p: C, z0: C) -> (C, C) {
        match self.julia {
            Some(k) => (p, k),
            None => (z0, p),
        }
    }

    /// Standard-Flucht `|z|² > R²` mit Glättung nach Grad.
    #[inline]
    fn escape(&self, z0: C, steps: &mut u64, step: impl FnMut(C) -> C) -> RawPixel {
        let r = self.bailout;
        let (r2, ln_r, deg) = (r * r, r.ln(), self.degree);
        run_escape(z0, self.max_iter, steps, |z| !(z.norm() <= r2), step, |z| smooth_frac(z.norm(), ln_r, deg))
    }

    /// Deep-Formel direkt (Parameterebene oder Julia-Modus), optional mit Distanzschätzung.
    fn deep_direct(&self, p: C, steps: &mut u64) -> RawPixel {
        let f = self.f;
        let (z0, cc, julia) = match self.julia {
            Some(k) => (p, k, true),
            None => (Cx::zero(), p, false),
        };
        let power = crate::hp::is_power_formula(f);
        if !(self.want_de && power) {
            return self.escape(z0, steps, |z| direct_step(f, z, cc));
        }
        // mit Ableitung: D' = D·s (skaliert), Parameterebene D'_{n+1} = d z^{d−1} D' + s,
        // Julia D'_0 = s, D'_{n+1} = d z^{d−1} D'
        let d = crate::hp::power_degree(f);
        let r = self.bailout;
        let (r2, ln_r, deg) = (r * r, r.ln(), self.degree);
        let s = self.s;
        let mut dd = if julia { c(s, 0.0) } else { Cx::zero() };
        let mut z = z0;
        let mut n = 0u64;
        loop {
            let norm = z.norm();
            if !(norm <= r2) {
                *steps += n;
                let mut px = RawPixel { n: sat_u32(n), frac: smooth_frac(norm, ln_r, deg), de: 0.0, flags: flags::ESCAPED };
                let az = norm.sqrt();
                let de = az * az.ln() / dd.abs();
                if de.is_finite() {
                    px.de = de as f32;
                    px.flags |= flags::DE_VALID;
                }
                return px;
            }
            if n >= self.max_iter {
                *steps += n;
                return interior_px(self.max_iter);
            }
            let fp = cpowi(z, d - 1).scale(d as f64);
            dd = fp * dd + if julia { Cx::zero() } else { c(s, 0.0) };
            z = direct_step(f, z, cc);
            n += 1;
        }
    }
}

#[inline]
fn nz(d: C) -> bool {
    d.re != 0.0 || d.im != 0.0
}

const ROOTS3: [C; 3] = [
    Cx { re: 1.0, im: 0.0 },
    Cx { re: -0.5, im: 0.866_025_403_784_438_6 },
    Cx { re: -0.5, im: -0.866_025_403_784_438_6 },
];
const ROOTS4: [C; 4] = [Cx { re: 1.0, im: 0.0 }, Cx { re: 0.0, im: 1.0 }, Cx { re: -1.0, im: 0.0 }, Cx { re: 0.0, im: -1.0 }];
const ROOTS_CYCLE: [C; 3] = [
    Cx { re: -1.769_292_354_238_631, im: 0.0 },
    Cx { re: 0.884_646_177_119_316, im: 0.589_742_805_022_206 },
    Cx { re: 0.884_646_177_119_316, im: -0.589_742_805_022_206 },
];
fn roots5() -> [C; 5] {
    std::array::from_fn(|k| {
        let a = 2.0 * std::f64::consts::PI * k as f64 / 5.0;
        c(a.cos(), a.sin())
    })
}
fn roots8() -> [C; 8] {
    let s = std::f64::consts::SQRT_2;
    [c(1.0, 0.0), c(0.0, 1.0), c(-1.0, 0.0), c(0.0, -1.0), c(s, s), c(-s, s), c(-s, -s), c(s, -s)]
}

#[inline]
fn nearest(z: C, roots: &[C]) -> u32 {
    let mut best = (f64::INFINITY, 0u32);
    for (i, r) in roots.iter().enumerate() {
        let d = (z - *r).norm();
        if d < best.0 {
            best = (d, i as u32);
        }
    }
    best.1
}

/// Konvergenz-Toleranz f64 (`formeln.md` §1.3).
const EPS_F64: f64 = 1e-9;

/// Konvergente Formeln: `formeln.md` §1.3. `step` liefert `None` bei Division durch 0.
#[inline]
fn convergent(
    z0: C,
    max_iter: u64,
    esc_abs: f64,
    steps: &mut u64,
    mut step: impl FnMut(C) -> Option<C>,
    root: impl Fn(C) -> u32,
) -> RawPixel {
    let mut z = z0;
    let mut n = 0u64;
    let ln_eps = EPS_F64.ln();
    loop {
        if n >= max_iter {
            *steps += n;
            return interior_px(max_iter);
        }
        let Some(zn) = step(z) else {
            *steps += n;
            return interior_px(max_iter);
        };
        let d = (zn - z).abs();
        z = zn;
        n += 1;
        if d < EPS_F64 {
            *steps += n;
            let frac = 1.0 - (d.ln() / ln_eps).log2().clamp(0.0, 1.0);
            let frac = if frac.is_finite() { frac } else { 0.0 };
            let k = root(z).min(255);
            return RawPixel { n: sat_u32(n), frac: frac as f32, de: 0.0, flags: flags::CONVERGED | (k << flags::ROOT_SHIFT) };
        }
        if !finite(z) || z.norm() > esc_abs * esc_abs {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED };
        }
    }
}

/// Magnet: Flucht bei |z| > R (Grad 2, geglättet), Konvergenz bei |z − 1|² < 1e-8 (Index 0).
#[inline]
fn magnet(z0: C, max_iter: u64, r: f64, steps: &mut u64, mut step: impl FnMut(C) -> Option<C>) -> RawPixel {
    let (r2, ln_r) = (r * r, r.ln());
    let ln_eps = 1e-4f64.ln();
    let mut z = z0;
    let mut n = 0u64;
    loop {
        let norm = z.norm();
        if !(norm <= r2) {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: smooth_frac(norm, ln_r, 2.0), de: 0.0, flags: flags::ESCAPED };
        }
        let d1 = (z - Cx::one()).norm();
        if d1 < 1e-8 {
            *steps += n;
            let d = d1.sqrt();
            let frac = 1.0 - (d.ln() / ln_eps).log2().clamp(0.0, 1.0);
            let frac = if frac.is_finite() { frac } else { 0.0 };
            return RawPixel { n: sat_u32(n), frac: frac as f32, de: 0.0, flags: flags::CONVERGED };
        }
        if n >= max_iter {
            *steps += n;
            return interior_px(max_iter);
        }
        let Some(zn) = step(z) else {
            *steps += n;
            return interior_px(max_iter);
        };
        z = zn;
        n += 1;
    }
}

/// Escape-Schleife (`formeln.md` §1.2) mit eigener Fluchtbedingung und Glättung.
#[inline(always)]
fn run_escape(
    z0: C,
    max_iter: u64,
    steps: &mut u64,
    escaped: impl Fn(C) -> bool,
    mut step: impl FnMut(C) -> C,
    frac: impl Fn(C) -> f32,
) -> RawPixel {
    let mut z = z0;
    let mut n = 0u64;
    loop {
        if escaped(z) {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: frac(z), de: 0.0, flags: flags::ESCAPED };
        }
        if n >= max_iter {
            *steps += n;
            return interior_px(max_iter);
        }
        z = step(z);
        n += 1;
    }
}

/// Escape mit eigener Bedingung, ohne Glättung (Grad 0).
#[inline(always)]
fn escape_custom(z0: C, max_iter: u64, steps: &mut u64, escaped: impl Fn(C) -> bool, step: impl FnMut(C) -> C) -> RawPixel {
    run_escape(z0, max_iter, steps, |z| escaped(z) || !finite(z), step, |_| 0.0)
}

/// Potenzturm: z' = exp(z·Log c), z₀ = 1; Flucht bei |z| > 1e10 oder Re(z·Log c) > 50.
fn tetration(lc: C, max_iter: u64, steps: &mut u64) -> RawPixel {
    let mut z = Cx::one();
    let mut n = 0u64;
    loop {
        if !(z.norm() <= 1e20) {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED };
        }
        if n >= max_iter {
            *steps += n;
            return interior_px(max_iter);
        }
        let w = z * lc;
        n += 1;
        if !(w.re <= 50.0) {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED };
        }
        z = cexp(w);
    }
}

/// Lyapunov-Exponent (`formeln.md` §3.1).
fn lyapunov(p: C, max_iter: u64, seq: &[bool], steps: &mut u64) -> RawPixel {
    let (a, b) = (p.re, p.im);
    let r_of = |k: u64| if seq[(k % seq.len() as u64) as usize] { a } else { b };
    let mut x = 0.5;
    for k in 0..50u64 {
        let r = r_of(k);
        x = r * x * (1.0 - x);
    }
    let nmax = max_iter.max(1);
    let mut sum = 0.0;
    let mut lambda = None;
    for k in 0..nmax {
        let r = r_of(k);
        x = r * x * (1.0 - x);
        sum += (r * (1.0 - 2.0 * x)).abs().max(1e-30).ln();
        if !x.is_finite() || x.abs() > 1e10 {
            lambda = Some(10.0);
            break;
        }
    }
    *steps += nmax + 50;
    let l = lambda.unwrap_or(sum / nmax as f64);
    RawPixel { n: sat_u32(nmax), frac: 0.0, de: l as f32, flags: flags::LYAPUNOV }
}

/// Ein einzelnes Pixel (Bildpixel `(x, y)`, ganzzahlig = Pixel links oben) über den Standard-Weg.
pub fn standard_pixel(frame: &FrameSpec, x: u32, y: u32) -> RawPixel {
    let ctx = Std::new(frame);
    let mut st = 0;
    ctx.pixel(ctx.point(x as f64, y as f64), &mut st)
}

/// Rechnet eine Kachel über den Standard-Weg (f64). Parallel über die Zeilen im rayon-Pool
/// des Aufrufers.
pub fn standard_tile(
    frame: &FrameSpec,
    tile: &Tile,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<(RawImage, TileStats), Cancelled> {
    let t0 = Instant::now();
    let ctx = Std::new(frame);
    let (ow, oh) = (tile.out_width(), tile.out_height());
    let done = AtomicU64::new(0);
    let rows: Vec<(Vec<RawPixel>, TileStats)> = (0..oh)
        .into_par_iter()
        .map(|j| {
            let mut st = TileStats::default();
            let mut row = Vec::with_capacity(ow as usize);
            if is_cancelled(cancel) {
                return (row, st);
            }
            for i in 0..ow {
                let (x, y) = tile.frame_pixel(i, j);
                let mut steps = 0;
                let px = ctx.pixel(ctx.point(x as f64, y as f64), &mut steps);
                st.pixels += 1;
                st.steps += steps;
                st.iterations += px.n as u64;
                if px.flags & flags::INTERIOR != 0 {
                    st.interior += 1;
                }
                row.push(px);
            }
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress(d as f32 / oh.max(1) as f32);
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
    use crate::frame::no_progress;
    use crate::location::Location;

    #[test]
    fn newton_roots_and_lyapunov() {
        let loc = Location::default_for(FormulaId::Newton3);
        let frame = FrameSpec::new(&loc, 64, 36);
        let ctx = Std::new(&frame);
        let mut st = 0;
        let px = ctx.pixel(c(1.1, 0.05), &mut st);
        assert!(px.flags & flags::CONVERGED != 0 && flags::root_index(px.flags) == 0);
        let px = ctx.pixel(c(-0.6, -0.9), &mut st);
        assert_eq!(flags::root_index(px.flags), 2);
        let px = ctx.pixel(c(0.0, 0.0), &mut st);
        assert!(px.flags & flags::INTERIOR != 0, "division by zero -> interior");
        let mut loc = Location::default_for(FormulaId::Lyapunov);
        loc.max_iter = 200;
        let frame = FrameSpec::new(&loc, 64, 36);
        let ctx = Std::new(&frame);
        // r = 2 for both: x -> 0.5 superstable, λ very negative
        let px = ctx.pixel(c(2.0, 2.0), &mut st);
        assert!(px.flags & flags::LYAPUNOV != 0 && px.de < -5.0, "{px:?}");
        // r = 3.9: chaos, λ ≈ 0.49 (r = 4 with x0 = 0.5 lands on the fixed point 0)
        let px = ctx.pixel(c(3.9, 3.9), &mut st);
        assert!(px.de > 0.3 && px.de < 0.7, "{px:?}");
    }

    #[test]
    fn mandelbrot_direct_with_de() {
        let mut loc = Location::default_for(FormulaId::Mandelbrot);
        loc.max_iter = 500;
        let mut frame = FrameSpec::new(&loc, 64, 36);
        frame.want_de = true;
        let cancel = AtomicBool::new(false);
        let (img, st) = standard_tile(&frame, &frame.full_tile(), &cancel, &no_progress).unwrap();
        assert_eq!(img.pixels.len(), 64 * 36);
        assert!(st.interior > 100 && st.interior < 64 * 36 - 100);
        let esc: Vec<_> = img.pixels.iter().filter(|p| p.flags & flags::ESCAPED != 0).collect();
        assert!(esc.iter().all(|p| p.flags & flags::DE_VALID != 0 && p.de > 0.0));
        // left border at -4.3: ~20 px from the set (spacing 4/36); DE is a coarse estimate there
        let p = standard_pixel(&frame, 0, 18);
        assert!(p.de > 5.0 && p.de < 200.0, "{p:?}");
        // stride
        let tile = Tile { x0: 1, y0: 2, w: 10, h: 7, step: 3 };
        let (small, _) = standard_tile(&frame, &tile, &cancel, &no_progress).unwrap();
        assert_eq!((small.width, small.height), (4, 3));
        assert_eq!(small.get(1, 2), img.get(4, 8));
    }
}
