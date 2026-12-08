//! Signed fixed-point numbers for reference orbits (port of `prototypes/k1-bignum/src/fixed.rs`).
//!
//! value = (-1)^neg * mag / 2^(64*F), `mag` has F+1 little-endian u64 limbs:
//! limbs 0..F are the fraction, limb F is the integer part (|x| < 2^64; the
//! orbits only need |x| < 2^50 or so: bailout 1000, Multibrot 5 gives |z|^5 <= 1e15).
//!
//! Rounding: every operation truncates the magnitude (rounds toward zero).
//! - add/sub/shl1/mul_small: exact (no rounding) unless the integer limb overflows.
//! - mul/sqr "full" mode: exact 2n-limb product, then truncation: error < 1 ulp.
//! - mul/sqr "short" mode: truncated schoolbook with 2 guard limbs (error < 2 ulps)
//!   or Mulders' short product (error a few ulps, measured <= 14 ulps up to 100k bits).
//! - parse: error < 1.12 ulps (digit-by-digit division by 10 with truncation).
//!
//! 1 ulp = 2^(-64F). The error is always a lower bound of the magnitude (result
//! magnitude <= exact magnitude), i.e. biased toward zero.

use crate::floatexp::{FloatExp, Real};
use crate::limbs;
use crate::mul::{self, Params};
use core::cmp::Ordering;
use dashu_int::{IBig, Sign, UBig};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fixed {
    pub neg: bool,
    pub mag: Vec<u64>,
}

/// Fraction limbs needed for `frac_bits` fractional bits.
#[inline]
pub fn limbs_for_bits(frac_bits: u32) -> usize {
    (frac_bits as usize).div_ceil(64).max(1)
}

impl Fixed {
    pub fn zero(frac: usize) -> Self {
        Fixed { neg: false, mag: vec![0; frac + 1] }
    }

    /// Number of fraction limbs F.
    #[inline]
    pub fn frac(&self) -> usize {
        self.mag.len() - 1
    }

    #[inline]
    pub fn is_zero(&self) -> bool {
        self.mag.iter().all(|&v| v == 0)
    }

    /// Strictly negative.
    #[inline]
    pub fn is_negative(&self) -> bool {
        self.neg && !self.is_zero()
    }

    /// Exact conversion from f64 (bits below 2^(-64F) are truncated).
    pub fn from_f64(v: f64, frac: usize) -> Self {
        if v == 0.0 || !v.is_finite() {
            return Fixed::zero(frac);
        }
        let (m, e) = crate::floatexp::frexp(v);
        Fixed::from_mant_exp(m, e as i64, frac)
    }

    /// `m · 2^e` (any finite f64 `m`) to fixed point, truncated toward zero. Exact if no bit
    /// falls below 2^(-64F). Panics if the integer part does not fit into one limb.
    pub fn from_mant_exp(m: f64, e: i64, frac: usize) -> Self {
        let mut r = Fixed::zero(frac);
        if m == 0.0 || !m.is_finite() {
            return r;
        }
        let (mm, me) = crate::floatexp::frexp(m);
        // |mm| in [0.5, 1): mant = |mm| * 2^53 is an integer < 2^53
        let mant = (mm.abs() * 9007199254740992.0) as u64;
        // value = mant * 2^(me + e - 53); bit position of mant's bit 0 in mag: + 64F
        let pos = me as i64 + e - 53 + 64 * frac as i64;
        let total_bits = 64 * (frac as i64 + 1);
        assert!(pos + 53 <= total_bits, "Fixed::from_mant_exp: integer part too large");
        for b in 0..53i64 {
            if (mant >> b) & 1 == 1 {
                let p = pos + b;
                if p >= 0 {
                    r.mag[(p / 64) as usize] |= 1 << (p % 64);
                }
            }
        }
        r.neg = mm < 0.0 && !r.is_zero();
        r
    }

    /// Floatexp value to fixed point (truncated toward zero).
    pub fn from_floatexp(x: FloatExp, frac: usize) -> Self {
        let (m, e) = x.to_mant_exp();
        Fixed::from_mant_exp(m, e, frac)
    }

    /// Parse a decimal string like "-0.74364388703715077917733712764865123365606512961".
    /// Optional exponent ("1.5e-3") is supported. Truncates (error < 1.12 ulps).
    pub fn parse(s: &str, frac: usize) -> Result<Self, String> {
        let s = s.trim();
        let (neg, s) = match s.as_bytes().first() {
            Some(b'-') => (true, &s[1..]),
            Some(b'+') => (false, &s[1..]),
            _ => (false, s),
        };
        let (s, exp10) = match s.find(['e', 'E']) {
            Some(i) => (&s[..i], s[i + 1..].parse::<i64>().map_err(|e| e.to_string())?),
            None => (s, 0),
        };
        let (ip, fp) = match s.find('.') {
            Some(i) => (&s[..i], &s[i + 1..]),
            None => (s, ""),
        };
        if ip.is_empty() && fp.is_empty() {
            return Err("empty number".into());
        }
        if exp10.abs() > 100_000 {
            return Err("exponent too large".into());
        }
        let mut digits: Vec<u8> = Vec::with_capacity(ip.len() + fp.len());
        for c in ip.bytes().chain(fp.bytes()) {
            if !c.is_ascii_digit() {
                return Err(format!("invalid character {:?}", c as char));
            }
            digits.push(c - b'0');
        }
        let point = ip.len() as i64 + exp10; // number of digits before the decimal point
        let mut int_part: u128 = 0;
        let mut frac_digits: Vec<u8> = Vec::new();
        if point < 0 {
            frac_digits.extend(std::iter::repeat_n(0, (-point) as usize));
            frac_digits.extend_from_slice(&digits);
        } else {
            for i in 0..point as usize {
                let d = digits.get(i).copied().unwrap_or(0);
                int_part = int_part * 10 + d as u128;
                if int_part >= 1 << 64 {
                    return Err("integer part too large".into());
                }
            }
            if (point as usize) < digits.len() {
                frac_digits.extend_from_slice(&digits[point as usize..]);
            }
        }
        // fraction: process digits from the last to the first: x = (x + d) / 10
        let mut mag = vec![0u64; frac + 1];
        for &d in frac_digits.iter().rev() {
            mag[frac] += d as u64;
            let mut rem: u128 = 0;
            for limb in mag.iter_mut().rev() {
                let cur = (rem << 64) | *limb as u128;
                *limb = (cur / 10) as u64;
                rem = cur % 10;
            }
        }
        mag[frac] = int_part as u64;
        let mut r = Fixed { neg, mag };
        if r.is_zero() {
            r.neg = false;
        }
        Ok(r)
    }

    /// From a fixed-point `IBig` with `frac_bits` fraction bits (value = v / 2^frac_bits),
    /// truncated toward zero to `frac` fraction limbs. Panics if |value| >= 2^64.
    pub fn from_ibig(v: &IBig, frac_bits: u32, frac: usize) -> Fixed {
        let (sign, words) = v.as_sign_words();
        let target = 64 * frac as i64;
        let shift = target - frac_bits as i64;
        let mag_u: UBig = UBig::from_words(words);
        let scaled = if shift >= 0 { mag_u << shift as usize } else { mag_u >> (-shift) as usize };
        let w = scaled.as_words();
        assert!(w.len() <= frac + 1, "Fixed::from_ibig: integer part too large");
        let mut mag = vec![0u64; frac + 1];
        mag[..w.len()].copy_from_slice(w);
        let neg = sign == Sign::Negative && mag.iter().any(|&x| x != 0);
        Fixed { neg, mag }
    }

    /// To a fixed-point `IBig` with `frac_bits` fraction bits (truncated toward zero if
    /// `frac_bits < 64F`).
    pub fn to_ibig(&self, frac_bits: u32) -> IBig {
        let m = UBig::from_words(&self.mag);
        let shift = frac_bits as i64 - 64 * self.frac() as i64;
        let m = if shift >= 0 { m << shift as usize } else { m >> (-shift) as usize };
        IBig::from_parts(if self.neg { Sign::Negative } else { Sign::Positive }, m)
    }

    /// Same value with another number of fraction limbs (extends exactly or truncates).
    pub fn with_frac(&self, frac: usize) -> Fixed {
        let f = self.frac();
        let mut mag = vec![0u64; frac + 1];
        if frac >= f {
            mag[frac - f..].copy_from_slice(&self.mag);
        } else {
            mag.copy_from_slice(&self.mag[f - frac..]);
        }
        let neg = self.neg && mag.iter().any(|&x| x != 0);
        Fixed { neg, mag }
    }

    /// Floatexp conversion from the top two nonzero limbs (truncated to 64 bits,
    /// then rounded to 53 bits).
    pub fn to_floatexp(&self) -> FloatExp {
        mag_to_floatexp(&self.mag, self.neg)
    }

    /// `(m, e)` with value ≈ m · 2^e, |m| in [0.5, 1) (or (0, 0)).
    pub fn to_mant_exp(&self) -> (f64, i64) {
        self.to_floatexp().to_mant_exp()
    }

    pub fn to_f64(&self) -> f64 {
        self.to_floatexp().to_f64()
    }

    /// Cheap approximation from the integer limb and the first fraction limb
    /// (absolute error < 2^-64).
    #[inline]
    pub fn approx_f64(&self) -> f64 {
        approx_f64(&self.mag, self.neg)
    }
}

#[inline]
pub fn approx_f64(mag: &[u64], neg: bool) -> f64 {
    let f = mag.len() - 1;
    let v = mag[f] as f64 + if f > 0 { mag[f - 1] as f64 * (1.0 / 18446744073709551616.0) } else { 0.0 };
    if neg { -v } else { v }
}

#[inline]
pub fn mag_to_floatexp(mag: &[u64], neg: bool) -> FloatExp {
    words_to_floatexp(mag, mag.len() - 1, neg)
}

/// value = words / 2^(64*frac) (words may have any length)
#[inline]
pub fn words_to_floatexp(mag: &[u64], frac: usize, neg: bool) -> FloatExp {
    let f = frac as i64;
    let Some(i) = mag.iter().rposition(|&v| v != 0) else {
        return FloatExp::ZERO;
    };
    let hi = mag[i];
    let lo = if i > 0 { mag[i - 1] } else { 0 };
    let lz = hi.leading_zeros();
    let m64 = if lz == 0 { hi } else { (hi << lz) | (lo >> (64 - lz)) };
    // m64 in [2^63, 2^64), value ~ m64 * 2^(64(i-F) - lz) = (m64 / 2^63) * 2^(64(i-F) - lz + 63)
    let m = m64 as f64 * (1.0 / 9223372036854775808.0); // [1, 2] (2 after rounding up)
    let e = 64 * (i as i64 - f) - lz as i64 + 63;
    FloatExp::from_mant_exp(if neg { -m } else { m }, e)
}

// ---------------------------------------------------------------------------
// signed add/sub on magnitudes

/// out = a + b (signed, sign-magnitude). out may not alias a or b. Returns the sign of out.
#[inline]
pub fn add_signed(out: &mut [u64], a: &[u64], an: bool, b: &[u64], bn: bool) -> bool {
    let neg;
    if an == bn {
        let c = limbs::add_n(out, a, b);
        debug_assert!(!c, "fixed-point overflow");
        neg = an;
    } else {
        match limbs::cmp_n(a, b) {
            Ordering::Less => {
                limbs::sub_n(out, b, a);
                neg = bn;
            }
            _ => {
                limbs::sub_n(out, a, b);
                neg = an;
            }
        }
    }
    neg && out.iter().any(|&v| v != 0)
}

/// a += b (signed) in place; returns new sign of a.
#[inline]
pub fn add_signed_assign(a: &mut [u64], an: bool, b: &[u64], bn: bool) -> bool {
    if an == bn {
        let c = limbs::add_assign(a, b);
        debug_assert!(!c, "fixed-point overflow");
        an && a.iter().any(|&v| v != 0)
    } else {
        match limbs::cmp_n(a, b) {
            Ordering::Less => {
                // a = b - a
                let mut borrow = false;
                for i in 0..a.len() {
                    let (d1, b1) = b[i].overflowing_sub(a[i]);
                    let (d2, b2) = d1.overflowing_sub(borrow as u64);
                    a[i] = d2;
                    borrow = b1 | b2;
                }
                bn
            }
            _ => {
                limbs::sub_assign(a, b);
                an && a.iter().any(|&v| v != 0)
            }
        }
    }
}

impl Fixed {
    pub fn add(&self, b: &Fixed) -> Fixed {
        let mut r = Fixed::zero(self.frac());
        r.neg = add_signed(&mut r.mag, &self.mag, self.neg, &b.mag, b.neg);
        r
    }
    pub fn sub(&self, b: &Fixed) -> Fixed {
        let mut r = Fixed::zero(self.frac());
        r.neg = add_signed(&mut r.mag, &self.mag, self.neg, &b.mag, !b.neg);
        r
    }
    /// self = a + b (no allocation; all operands have the same length).
    #[inline]
    pub fn set_add(&mut self, a: &Fixed, b: &Fixed) {
        self.neg = add_signed(&mut self.mag, &a.mag, a.neg, &b.mag, b.neg);
    }
    /// self = a − b (no allocation).
    #[inline]
    pub fn set_sub(&mut self, a: &Fixed, b: &Fixed) {
        self.neg = add_signed(&mut self.mag, &a.mag, a.neg, &b.mag, !b.neg);
    }
    /// self += b
    #[inline]
    pub fn add_assign(&mut self, b: &Fixed) {
        self.neg = add_signed_assign(&mut self.mag, self.neg, &b.mag, b.neg);
    }
    /// self −= b
    #[inline]
    pub fn sub_assign(&mut self, b: &Fixed) {
        self.neg = add_signed_assign(&mut self.mag, self.neg, &b.mag, !b.neg);
    }
    /// self = −self
    #[inline]
    pub fn negate(&mut self) {
        self.neg = !self.neg && !self.is_zero();
    }
    /// self = |self|
    #[inline]
    pub fn make_abs(&mut self) {
        self.neg = false;
    }
    pub fn shl1(&mut self) {
        let c = limbs::shl1_in_place(&mut self.mag);
        debug_assert_eq!(c, 0);
    }
    /// multiply by a small unsigned integer (exact)
    pub fn mul_small(&mut self, k: u64) {
        let mut carry = 0u64;
        for v in self.mag.iter_mut() {
            let t = (*v as u128) * (k as u128) + carry as u128;
            *v = t as u64;
            carry = (t >> 64) as u64;
        }
        debug_assert_eq!(carry, 0, "fixed-point overflow");
        if k == 0 {
            self.neg = false;
        }
    }
    pub fn cmp_abs(&self, b: &Fixed) -> Ordering {
        limbs::cmp_n(&self.mag, &b.mag)
    }
    /// Copy value from `b` (same length, no allocation).
    #[inline]
    pub fn set(&mut self, b: &Fixed) {
        self.mag.copy_from_slice(&b.mag);
        self.neg = b.neg;
    }
}

// ---------------------------------------------------------------------------
// multiplication workspace

/// Which algorithm family the fixed-point product uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MulMode {
    /// full 2n-limb product (Karatsuba/Toom-3), then truncation
    Full,
    /// only the high half: truncated schoolbook / Mulders' short product
    Short,
}

/// Per-thread workspace for products of F-fraction-limb fixed-point numbers.
pub struct Mul {
    pub frac: usize,
    pub n: usize,
    pub params: Params,
    pub mode: MulMode,
    scratch: Vec<u64>,
    wide: Vec<u64>,
    ea: Vec<u64>,
    eb: Vec<u64>,
}

impl Mul {
    pub fn new(frac: usize, params: Params, mode: MulMode) -> Self {
        let n = frac + 1;
        Mul {
            frac,
            n,
            params,
            mode,
            scratch: vec![0; mul::scratch_len(n + 2)],
            wide: vec![0; 2 * n + 8],
            ea: vec![0; n + 1],
            eb: vec![0; n + 1],
        }
    }

    /// Default workspace: short products, thresholds for the active kernel.
    pub fn with_frac(frac: usize) -> Self {
        Mul::new(frac, Params::default(), MulMode::Short)
    }

    /// out = trunc(a * b / B^F) on magnitudes (n limbs each).
    pub fn mul_mag(&mut self, out: &mut [u64], a: &[u64], b: &[u64]) {
        let (n, f) = (self.n, self.frac);
        debug_assert!(a.len() == n && b.len() == n && out.len() == n);
        match self.mode {
            MulMode::Full => {
                let w = &mut self.wide[..2 * n];
                mul::mul_n(w, a, b, &mut self.scratch, &self.params);
                debug_assert_eq!(w[2 * n - 1], 0, "fixed-point overflow");
                out.copy_from_slice(&w[f..f + n]);
            }
            MulMode::Short => {
                if n < self.params.mulders_mul.max(4) {
                    let g = 2.min(f);
                    let t = &mut self.wide[..n + 1 + g];
                    limbs::mul_short_basecase(t, a, b, f - g);
                    debug_assert_eq!(t[g + n], 0, "fixed-point overflow");
                    out.copy_from_slice(&t[g..g + n]);
                } else {
                    self.ea[0] = 0;
                    self.ea[1..].copy_from_slice(a);
                    self.eb[0] = 0;
                    self.eb[1..].copy_from_slice(b);
                    let w = &mut self.wide[..n + 1];
                    mul::mulhi_n(w, &self.ea, &self.eb, &mut self.scratch, &self.params);
                    debug_assert_eq!(w[n], 0, "fixed-point overflow");
                    out.copy_from_slice(&w[..n]);
                }
            }
        }
    }

    /// out = trunc(a^2 / B^F) on magnitudes.
    pub fn sqr_mag(&mut self, out: &mut [u64], a: &[u64]) {
        let (n, f) = (self.n, self.frac);
        debug_assert!(a.len() == n && out.len() == n);
        match self.mode {
            MulMode::Full => {
                let w = &mut self.wide[..2 * n];
                mul::sqr_n(w, a, &mut self.scratch, &self.params);
                debug_assert_eq!(w[2 * n - 1], 0, "fixed-point overflow");
                out.copy_from_slice(&w[f..f + n]);
            }
            MulMode::Short => {
                if n < self.params.mulders_sqr.max(4) {
                    let g = 2.min(f);
                    let t = &mut self.wide[..n + 1 + g];
                    limbs::sqr_short_basecase(t, a, f - g);
                    debug_assert_eq!(t[g + n], 0, "fixed-point overflow");
                    out.copy_from_slice(&t[g..g + n]);
                } else {
                    self.ea[0] = 0;
                    self.ea[1..].copy_from_slice(a);
                    let w = &mut self.wide[..n + 1];
                    mul::sqrhi_n(w, &self.ea, &mut self.scratch, &self.params);
                    debug_assert_eq!(w[n], 0, "fixed-point overflow");
                    out.copy_from_slice(&w[..n]);
                }
            }
        }
    }

    pub fn mul(&mut self, out: &mut Fixed, a: &Fixed, b: &Fixed) {
        self.mul_mag(&mut out.mag, &a.mag, &b.mag);
        out.neg = (a.neg != b.neg) && !out.is_zero();
    }

    pub fn sqr(&mut self, out: &mut Fixed, a: &Fixed) {
        self.sqr_mag(&mut out.mag, &a.mag);
        out.neg = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_convert() {
        let x = Fixed::parse("-0.74364388703715077917733712764865123365606512961", 4).unwrap();
        assert!(x.neg);
        assert!((x.to_f64() + 0.743_643_887_037_150_8).abs() < 1e-16);
        let (m, e) = x.to_mant_exp();
        assert_eq!(e, 0);
        assert!((m + 0.743_643_887_037_150_8).abs() < 1e-16);
        let y = Fixed::parse("1.5e-3", 2).unwrap();
        assert!((y.to_f64() - 1.5e-3).abs() < 1e-18);
        let z = Fixed::parse("3", 1).unwrap();
        assert_eq!(z.mag, vec![0, 3]);
        let h = Fixed::parse("0.5", 1).unwrap();
        assert_eq!(h.mag, vec![1 << 63, 0]);
        let t = Fixed::from_f64(-2.75, 3);
        assert_eq!(t.to_f64(), -2.75);
        let tiny = Fixed::parse("1e-300", 20).unwrap();
        let fe = tiny.to_floatexp();
        assert!((fe.to_f64() / 1e-300 - 1.0).abs() < 1e-15, "{fe:?}");
    }

    #[test]
    fn ibig_roundtrip_and_mant_exp() {
        // value -1.25 with 70 fraction bits
        let v = IBig::from(-5) << 68usize;
        let f = Fixed::from_ibig(&v, 70, 2);
        assert_eq!(f.to_f64(), -1.25);
        assert_eq!(f.to_ibig(70), v);
        assert_eq!(f.to_ibig(128), IBig::from(-5) << 126usize);
        // truncation when fewer bits
        let w = (IBig::from(3) << 200usize) + IBig::ONE; // 3 + 2^-200
        let g = Fixed::from_ibig(&w, 200, 1);
        assert_eq!(g.to_f64(), 3.0);
        assert_eq!(g.to_ibig(200), IBig::from(3) << 200usize);
        // from_mant_exp exact
        let k = Fixed::from_mant_exp(-0.75, -100, 3);
        assert_eq!(k.to_mant_exp(), (-0.75, -100));
        let k2 = k.with_frac(5);
        assert_eq!(k2.to_mant_exp(), (-0.75, -100));
        assert_eq!(k2.with_frac(3), k);
        // in-place ops
        let a = Fixed::from_f64(1.5, 2);
        let b = Fixed::from_f64(-2.25, 2);
        let mut c = Fixed::zero(2);
        c.set_add(&a, &b);
        assert_eq!(c.to_f64(), -0.75);
        c.set_sub(&a, &b);
        assert_eq!(c.to_f64(), 3.75);
        c.sub_assign(&a);
        assert_eq!(c.to_f64(), 2.25);
        c.add_assign(&b);
        assert!(c.is_zero() && !c.is_negative());
        let mut d = b.clone();
        d.mul_small(3);
        assert_eq!(d.to_f64(), -6.75);
        d.make_abs();
        assert_eq!(d.to_f64(), 6.75);
        d.negate();
        assert_eq!(d.to_f64(), -6.75);
    }
}
