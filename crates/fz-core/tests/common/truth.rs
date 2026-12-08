//! Independent "truth" for the validation: direct iteration of every deep formula in dashu
//! `IBig` fixed point (no fz-num code involved), at `bits` fraction bits.
#![allow(dead_code)]

use dashu_int::IBig;
use fz_core::formula::FormulaId;
use fz_core::location::{f64_scaled_to_fixed, ibig_to_mant_exp};
use fz_core::types::CFexp;

/// Fixed-point product (floor shift, independent of the fz-num rounding).
fn mulf(a: &IBig, b: &IBig, bits: usize) -> IBig {
    (a * b) >> bits
}

fn to_f64(v: &IBig, bits: usize) -> f64 {
    let (m, e) = ibig_to_mant_exp(v);
    m * 2f64.powi((e - bits as i64).clamp(-1000, 1000) as i32)
}

/// Exact point `center + offset` at `bits` fraction bits (`center` has `center_bits`).
pub fn point(center_re: &IBig, center_im: &IBig, center_bits: u32, off: CFexp, bits: u32) -> (IBig, IBig) {
    let sh = (bits - center_bits) as usize;
    (
        (center_re << sh) + f64_scaled_to_fixed(off.re, off.exp, bits),
        (center_im << sh) + f64_scaled_to_fixed(off.im, off.exp, bits),
    )
}

/// Escape iteration count of the direct iteration `z_0 = 0`, `z ← f(z)` with `c = (a, b)`
/// (fixed point with `bits` fraction bits), bailout `r`; `None` = interior after `max_iter`.
pub fn escape_n(f: FormulaId, a: &IBig, b: &IBig, bits: u32, max_iter: u64, r: f64) -> Option<u64> {
    escape_n_noisy(f, a, b, bits, max_iter, r, None)
}

/// Like [`escape_n`], but with `noise = Some(seed)` every new `z` gets a pseudo-random relative
/// perturbation of up to 2^-53 per component (the rounding level of f64): tells whether the
/// outcome of a pixel is determined at f64 precision at all.
pub fn escape_n_noisy(f: FormulaId, a: &IBig, b: &IBig, bits: u32, max_iter: u64, r: f64, noise: Option<u64>) -> Option<u64> {
    escape_n_noise_level(f, a, b, bits, max_iter, r, noise, 63)
}

/// Noise of up to |v|·2^(10 − shift) per component (shift 63: 2^-53).
#[allow(clippy::too_many_arguments)]
pub fn escape_n_noise_level(f: FormulaId, a: &IBig, b: &IBig, bits: u32, max_iter: u64, r: f64, noise: Option<u64>, shift: usize) -> Option<u64> {
    let bits = bits as usize;
    let r2 = r * r;
    let mut x = IBig::ZERO;
    let mut y = IBig::ZERO;
    let abs = |v: IBig| if v < IBig::ZERO { -v } else { v };
    let mut seed = noise.unwrap_or(0);
    let mut rnd = move || {
        seed = seed.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) % 2049) as i64 - 1024 // [-1024, 1024]
    };
    for n in 0..=max_iter {
        if noise.is_some() && n > 0 {
            // |Δ| ≤ |v|·2^-53 per component
            x = &x + (&x >> shift) * IBig::from(rnd());
            y = &y + (&y >> shift) * IBig::from(rnd());
        }
        let (xf, yf) = (to_f64(&x, bits), to_f64(&y, bits));
        if xf * xf + yf * yf > r2 {
            return Some(n);
        }
        if n == max_iter {
            break;
        }
        let x2 = mulf(&x, &x, bits);
        let y2 = mulf(&y, &y, bits);
        let (nx, ny) = match f {
            FormulaId::Mandelbrot => (&x2 - &y2, mulf(&x, &y, bits - 1)),
            FormulaId::Tricorn => (&x2 - &y2, -mulf(&x, &y, bits - 1)),
            FormulaId::BurningShip => (&x2 - &y2, -abs(mulf(&x, &y, bits - 1))),
            FormulaId::Celtic => (abs(&x2 - &y2), mulf(&x, &y, bits - 1)),
            FormulaId::Buffalo => (abs(&x2 - &y2), -abs(mulf(&x, &y, bits - 1))),
            FormulaId::PerpendicularMandelbrot => (&x2 - &y2, -mulf(&abs(x.clone()), &y, bits - 1)),
            FormulaId::PerpendicularBurningShip => (&x2 - &y2, -mulf(&x, &abs(y.clone()), bits - 1)),
            FormulaId::Heart => (&x2 - &y2, mulf(&abs(x.clone()), &y, bits - 1)),
            FormulaId::CelticMandelbar => (abs(&x2 - &y2), -mulf(&x, &y, bits - 1)),
            FormulaId::PerpendicularCeltic => (abs(&x2 - &y2), -mulf(&abs(x.clone()), &y, bits - 1)),
            FormulaId::Multibrot3 | FormulaId::Tricorn3 => {
                // z³ = (x³ − 3xy², 3x²y − y³)
                let re = mulf(&x, &(&x2 - &y2 * IBig::from(3)), bits);
                let im = mulf(&y, &(&x2 * IBig::from(3) - &y2), bits);
                if f == FormulaId::Tricorn3 { (re, -im) } else { (re, im) }
            }
            FormulaId::BurningShip3 => {
                let ax = abs(x.clone());
                let ay = abs(y.clone());
                let re = mulf(&ax, &(&x2 - &y2 * IBig::from(3)), bits);
                let im = mulf(&ay, &(&x2 * IBig::from(3) - &y2), bits);
                (re, -im)
            }
            FormulaId::Multibrot4 | FormulaId::Multibrot5 => {
                let (u, v) = (&x2 - &y2, mulf(&x, &y, bits - 1));
                let (p, q) = (mulf(&u, &u, bits) - mulf(&v, &v, bits), mulf(&u, &v, bits - 1));
                if f == FormulaId::Multibrot4 {
                    (p, q)
                } else {
                    (mulf(&p, &x, bits) - mulf(&q, &y, bits), mulf(&p, &y, bits) + mulf(&q, &x, bits))
                }
            }
            other => panic!("{other:?}"),
        };
        x = nx + a;
        y = ny + b;
    }
    None
}
