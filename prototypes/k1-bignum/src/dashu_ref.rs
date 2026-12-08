//! dashu (MIT/Apache) as comparison and correctness reference.
//! Fixed point with IBig: value = v / 2^(64F).

use crate::fixed::Fixed;
use dashu_int::{IBig, Sign, UBig};

pub fn to_ibig(x: &Fixed) -> IBig {
    let m = UBig::from_words(&x.mag);
    IBig::from_parts(if x.neg { Sign::Negative } else { Sign::Positive }, m)
}

/// Convert a fixed-point IBig (scaled by 2^(64*frac_src)) into a Fixed with `frac`
/// fraction limbs, truncating the magnitude (frac <= frac_src).
pub fn from_ibig(v: &IBig, frac_src: usize, frac: usize) -> Fixed {
    let (sign, words) = v.as_sign_words();
    let drop = frac_src - frac;
    let mut mag = vec![0u64; frac + 1];
    for (i, m) in mag.iter_mut().enumerate() {
        if let Some(&w) = words.get(i + drop) {
            *m = w;
        }
    }
    assert!(words.len() <= drop + frac + 1, "integer part too large");
    let neg = sign == Sign::Negative && mag.iter().any(|&w| w != 0);
    Fixed { neg, mag }
}

/// Signed fixed-point product with truncation toward zero (sign-magnitude), as reference.
pub fn mul_trunc(a: &IBig, b: &IBig, shift_bits: usize) -> IBig {
    let p = a * b;
    let (s, m) = p.into_parts();
    IBig::from_parts(s, m >> shift_bits)
}

/// Mandelbrot reference orbit with dashu IBig fixed point (floor shifts).
/// Returns (iterations, escaped, x, y). Escape test uses the squares already computed.
pub fn dashu_orbit(cx: &IBig, cy: &IBig, frac: usize, max_iter: usize, radius: f64) -> (usize, bool, IBig, IBig) {
    let shift = 64 * frac;
    let mut x = IBig::ZERO;
    let mut y = IBig::ZERO;
    let r2 = IBig::from((radius * radius * 65536.0) as u64) << (shift - 16);
    for it in 0..max_iter {
        let x2 = IBig::from(x.sqr() >> shift);
        let y2 = IBig::from(y.sqr() >> shift);
        if &x2 + &y2 > r2 {
            return (it, true, x, y);
        }
        let xy = (&x * &y) >> (shift - 1);
        x = x2 - y2 + cx;
        y = xy + cy;
    }
    (max_iter, false, x, y)
}

/// Generic "step" of the reference orbit in dashu fixed point (truncation toward
/// zero for products, like our type), used by the correctness test.
pub fn dashu_step(x: &mut IBig, y: &mut IBig, cx: &IBig, cy: &IBig, shift: usize) {
    let x2 = mul_trunc(x, x, shift);
    let y2 = mul_trunc(y, y, shift);
    let xy = mul_trunc(x, y, shift - 1);
    *x = x2 - y2 + cx;
    *y = xy + cy;
}

/// |a - b| as f64 in units of 2^(-64*frac)
pub fn diff_f64(a: &IBig, b: &IBig, frac: usize) -> f64 {
    let d = a - b;
    let (_, words) = d.as_sign_words();
    crate::fixed::words_to_floatexp(words, frac, false).to_f64()
}
