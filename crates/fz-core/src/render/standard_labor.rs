//! Standard-Weg (direkte f64-Iteration) der neuen Formeln aus dem Formel-Labor, Paket P4-C4
//! (`docs/spec/formeln.md` §3, Formel-Labor `bericht.md` §6.1): Pol-Mandelbrot, Magnet-Potenz,
//! Newton-Hybrid, Twist-/Ikeda-Mandelbrot.

// `!(a <= b)` ist Absicht: NaN und ±inf gelten als entkommen.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use fz_num::Cx;

use crate::formula::{FormulaId, hybrid_m, hybrid_schedule};
use crate::render::{interior_px, sat_u32, smooth_frac};
use crate::types::{RawPixel, flags};

type C = Cx<f64>;

#[inline(always)]
fn c(re: f64, im: f64) -> C {
    Cx::new(re, im)
}

/// Kritischer Startpunkt des Pol-Mandelbrots: Nullstelle von `2z(z − p)² − ε` nahe
/// `p + √(ε/(2p))` (für ε = 0,15, p = 0,5 die reelle Nullstelle 0,805200; Formel-Labor §5.4).
/// Newton in f64 (die Hochpräzision verfeinert dieselbe Nullstelle, `crate::hp_labor`).
pub fn pole_start(params: &[f64; 4]) -> (f64, f64) {
    let eps = params[0];
    let p = c(params[1], params[2]);
    let mut z = if p.norm() > 1e-18 {
        p + csqrt(c(eps, 0.0) / p.scale(2.0))
    } else {
        c((0.5 * eps).abs().cbrt(), 0.0)
    };
    for _ in 0..60 {
        let w = z - p;
        let h = (z * w.sqr()).scale(2.0) - c(eps, 0.0);
        let dh = (w * (z.scale(3.0) - p)).scale(2.0);
        if dh.norm() == 0.0 {
            break;
        }
        let step = h / dh;
        z = z - step;
        if step.norm() < 1e-34 {
            break;
        }
    }
    (z.re, z.im)
}

/// Hauptwert der komplexen Wurzel.
#[inline]
pub fn csqrt(z: C) -> C {
    let r = z.abs();
    let a = (0.5 * (r + z.re)).max(0.0).sqrt();
    let b = (0.5 * (r - z.re)).max(0.0).sqrt();
    c(a, if z.im < 0.0 { -b } else { b })
}

/// `z^b` (ganzzahliges b über Produkte, sonst Hauptzweig `exp(b·Log z)`, `0^b = 0`).
#[inline]
pub fn cpow_real(z: C, b: f64) -> C {
    if b == b.round() && (1.0..=64.0).contains(&b) {
        let mut r = z;
        for _ in 1..b as u32 {
            r = r * z;
        }
        return r;
    }
    if z.re == 0.0 && z.im == 0.0 {
        return Cx::zero();
    }
    let l = c(0.5 * z.norm().ln(), z.im.atan2(z.re)).scale(b);
    let e = l.re.exp();
    c(e * l.im.cos(), e * l.im.sin())
}

/// Ein Pixel einer C4-Formel. `julia`: Julia-Parameter (Julia-Modus), `p`: Pixelpunkt.
pub fn pixel(f: FormulaId, p: C, julia: Option<C>, params: &[f64; 4], max_iter: u64, bailout: f64, steps: &mut u64) -> RawPixel {
    let r2 = bailout * bailout;
    let ln_r = bailout.ln();
    match f {
        FormulaId::PoleMandelbrot => {
            let eps = c(params[0], 0.0);
            let p0 = c(params[1], params[2]);
            let (z0, cc) = match julia {
                Some(k) => (p, k),
                None => {
                    let (a, b) = pole_start(params);
                    (c(a, b), p)
                }
            };
            escape(z0, max_iter, r2, ln_r, 2.0, steps, |z| {
                let w = z - p0;
                if w.re == 0.0 && w.im == 0.0 { c(f64::INFINITY, 0.0) } else { z.sqr() + cc + eps / w }
            })
        }
        FormulaId::MagnetPower => {
            let (z0, cc) = match julia {
                Some(k) => (p, k),
                None => (Cx::zero(), p),
            };
            let b = params[0].max(1.0);
            let c1 = cc - Cx::one();
            let c2 = cc - c(2.0, 0.0);
            magnet_deg(z0, max_iter, bailout, b, steps, |z| {
                let den = z.scale(2.0) + c2;
                (den.re != 0.0 || den.im != 0.0).then(|| cpow_real((z.sqr() + c1) / den, b))
            })
        }
        FormulaId::NewtonHybrid => {
            let (z0, cc) = match julia {
                Some(k) => (p, k),
                None => (Cx::zero(), p),
            };
            let sched = hybrid_schedule(params);
            let m = hybrid_m(params);
            let deg = f.effective_degree(params);
            let mf = m as f64;
            let mut z = z0;
            let mut n = 0u64;
            loop {
                let norm = z.norm();
                if !(norm <= r2) {
                    *steps += n;
                    return RawPixel { n: sat_u32(n), frac: smooth_frac(norm, ln_r, deg), de: 0.0, flags: flags::ESCAPED };
                }
                if n >= max_iter {
                    *steps += n;
                    return interior_px(max_iter);
                }
                if sched[(n % sched.len() as u64) as usize] {
                    // Newton für z^m − 1: ((m−1)z^m + 1)/(m z^{m−1}); Pol bei 0 → entkommen
                    if z.re == 0.0 && z.im == 0.0 {
                        *steps += n;
                        return RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED };
                    }
                    let iz = Cx::one() / z;
                    let mut q = iz;
                    for _ in 2..m {
                        q = q * iz;
                    }
                    z = z.scale((mf - 1.0) / mf) + q.scale(1.0 / mf);
                } else {
                    z = z.sqr() + cc;
                }
                n += 1;
            }
        }
        FormulaId::TwistMandelbrot => {
            let (z0, cc) = match julia {
                Some(k) => (p, k),
                None => (Cx::zero(), p),
            };
            let kappa = params[0];
            let ikeda = params[1] >= 0.5;
            escape(z0, max_iter, r2, ln_r, 2.0, steps, |z| {
                let q = z.norm();
                let ph = if ikeda { kappa / (1.0 + q) } else { kappa * q };
                let (s, co) = ph.sin_cos();
                z.sqr() * c(co, s) + cc
            })
        }
        other => unreachable!("standard_labor: {other:?}"),
    }
}

/// Escape-Schleife `|z|² > R²` mit Glättung nach Grad `deg`.
#[inline(always)]
fn escape(z0: C, max_iter: u64, r2: f64, ln_r: f64, deg: f64, steps: &mut u64, mut step: impl FnMut(C) -> C) -> RawPixel {
    let mut z = z0;
    let mut n = 0u64;
    loop {
        let norm = z.norm();
        if !(norm <= r2) {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: smooth_frac(norm, ln_r, deg), de: 0.0, flags: flags::ESCAPED };
        }
        if n >= max_iter {
            *steps += n;
            return interior_px(max_iter);
        }
        z = step(z);
        n += 1;
    }
}

/// Magnet-Ausgänge (`formeln.md` §3, Magnet I) mit Glättung nach Grad `deg` (Magnet-Potenz: b).
fn magnet_deg(z0: C, max_iter: u64, r: f64, deg: f64, steps: &mut u64, mut step: impl FnMut(C) -> Option<C>) -> RawPixel {
    let (r2, ln_r) = (r * r, r.ln());
    let ln_eps = 1e-4f64.ln();
    let mut z = z0;
    let mut n = 0u64;
    loop {
        let norm = z.norm();
        if !(norm <= r2) {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: smooth_frac(norm, ln_r, deg), de: 0.0, flags: flags::ESCAPED };
        }
        let d1 = (z - Cx::one()).norm();
        if d1 < 1e-8 {
            *steps += n;
            let frac = 1.0 - (d1.sqrt().ln() / ln_eps).log2().clamp(0.0, 1.0);
            return RawPixel { n: sat_u32(n), frac: if frac.is_finite() { frac as f32 } else { 0.0 }, de: 0.0, flags: flags::CONVERGED };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pole_start_is_critical_point() {
        let (a, b) = pole_start(&[0.15, 0.5, 0.0, 0.0]);
        assert!((a - 0.805_197).abs() < 1e-5 && b.abs() < 1e-12, "{a} {b}");
        // komplexer Pol: Nullstelle von 2z(z − p)² − ε
        let pr = [0.1, 0.4, 0.3, 0.0];
        let (a, b) = pole_start(&pr);
        let z = c(a, b);
        let w = z - c(0.4, 0.3);
        let h = (z * w.sqr()).scale(2.0) - c(0.1, 0.0);
        assert!(h.abs() < 1e-14, "{h:?}");
    }

    #[test]
    fn magnet_power_two_is_magnet_one() {
        // b = 2: Magnet I
        let cc = c(1.4, 0.3);
        let z = c(0.3, -0.2);
        let g = (z.sqr() + cc - Cx::one()) / (z.scale(2.0) + cc - c(2.0, 0.0));
        let a = cpow_real(g, 2.0);
        let b = cpow_real(g, 2.000_000_000_1);
        assert!((a - g.sqr()).abs() < 1e-15 * a.abs() && (a - b).abs() < 1e-8 * a.abs(), "{a:?} {b:?}");
    }
}
