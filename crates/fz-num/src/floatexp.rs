//! Number types for pixel deltas: `f64` and [`FloatExp`] (f64 mantissa + i64 exponent),
//! generic over the trait [`Real`], plus the complex type [`Cx`].
//!
//! Port of `prototypes/k5-bla/src/num.rs`, extended by `abs`, sign tests, `diffabs`,
//! scaling by constants and the conversions to the plain-data form used by
//! `fz_core::types::{Fexp, CFexp}` (mantissa in `[0.5, 1)`, `i32` exponent).

use std::cmp::Ordering;
use std::fmt::Debug;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Scalar number type for perturbation and BLA.
pub trait Real:
    Copy
    + Send
    + Sync
    + Debug
    + PartialOrd
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
    + 'static
{
    const NAME: &'static str;
    fn zero() -> Self;
    fn one() -> Self;
    fn from_f64(x: f64) -> Self;
    /// m · 2^e (m arbitrary finite, normalized here)
    fn from_mant_exp(m: f64, e: i64) -> Self;
    /// Decomposition m · 2^e with |m| in [0.5, 1) (or m = 0). Exact.
    fn to_mant_exp(self) -> (f64, i64);
    /// To f64 (may overflow/underflow).
    fn to_f64(self) -> f64;
    /// log2 |x| (for comparisons/diagnostics), -inf for 0.
    fn log2_abs(self) -> f64 {
        let (m, e) = self.to_mant_exp();
        if m == 0.0 { f64::NEG_INFINITY } else { m.abs().log2() + e as f64 }
    }
    fn mul2(self) -> Self;
    /// Multiply by a (small, exact or nearly exact) f64 constant.
    fn scale(self, k: f64) -> Self;
    fn sqrt(self) -> Self;
    fn abs(self) -> Self;
    /// Strictly negative.
    fn is_neg(self) -> bool;
    fn is_zero(self) -> bool;
    #[inline(always)]
    fn max0(self) -> Self {
        if self.is_neg() { Self::zero() } else { self }
    }
    #[inline(always)]
    fn min(self, o: Self) -> Self {
        if o < self { o } else { self }
    }
    #[inline(always)]
    fn max(self, o: Self) -> Self {
        if o > self { o } else { self }
    }
}

/// `|A + a| − |A|` without cancellation (A: reference value, a: small delta).
/// See `docs/spec/formeln.md` §2.1.
#[inline(always)]
pub fn diffabs<T: Real>(big: T, d: T) -> T {
    let s = big + d;
    if !big.is_neg() {
        if !s.is_neg() { d } else { -(big.mul2() + d) }
    } else if !s.is_neg() && !s.is_zero() {
        big.mul2() + d
    } else {
        -d
    }
}

// ---------------------------------------------------------------------------
// f64
// ---------------------------------------------------------------------------
impl Real for f64 {
    const NAME: &'static str = "f64";
    #[inline(always)]
    fn zero() -> Self {
        0.0
    }
    #[inline(always)]
    fn one() -> Self {
        1.0
    }
    #[inline(always)]
    fn from_f64(x: f64) -> Self {
        x
    }
    #[inline]
    fn from_mant_exp(m: f64, e: i64) -> Self {
        // scale in two steps so that intermediate values do not overflow
        let e = e.clamp(-2200, 2200) as i32;
        let h = e / 2;
        m * pow2i(h) * pow2i(e - h)
    }
    fn to_mant_exp(self) -> (f64, i64) {
        FloatExp::from_f64(self).to_mant_exp()
    }
    #[inline(always)]
    fn to_f64(self) -> f64 {
        self
    }
    #[inline(always)]
    fn mul2(self) -> Self {
        self * 2.0
    }
    #[inline(always)]
    fn scale(self, k: f64) -> Self {
        self * k
    }
    #[inline(always)]
    fn sqrt(self) -> Self {
        f64::sqrt(self)
    }
    #[inline(always)]
    fn abs(self) -> Self {
        f64::abs(self)
    }
    #[inline(always)]
    fn is_neg(self) -> bool {
        self < 0.0
    }
    #[inline(always)]
    fn is_zero(self) -> bool {
        self == 0.0
    }
}

/// 2^e as f64 (also outside the normal range: then 0, subnormal or inf).
pub fn pow2i(e: i32) -> f64 {
    if e > 1023 {
        f64::INFINITY
    } else if e >= -1022 {
        f64::from_bits(((e + 1023) as u64) << 52)
    } else if e >= -1074 {
        f64::from_bits(1u64 << (e + 1074))
    } else {
        0.0
    }
}

/// `x = m · 2^e` with |m| in [0.5, 1). For 0/inf/nan: `(x, 0)`.
pub fn frexp(x: f64) -> (f64, i32) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let bits = x.to_bits();
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    if exp_bits == 0 {
        let (m, e) = frexp(x * f64::from_bits(0x4350_0000_0000_0000)); // 2^54
        return (m, e - 54);
    }
    let e = exp_bits - 1022;
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (1022u64 << 52));
    (m, e)
}

// ---------------------------------------------------------------------------
// FloatExp: value = m · 2^e, normalized with |m| in [1, 2) or m = 0 (then e = ZERO_E)
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Debug)]
pub struct FloatExp {
    m: f64,
    e: i64,
}

/// Exponent of zero: so small that every addition swallows zero, and large enough
/// that zero · zero does not overflow.
const ZERO_E: i64 = -(1 << 50);
const FE_ZERO: FloatExp = FloatExp { m: 0.0, e: ZERO_E };
const EXP_MASK: u64 = 0x7ff << 52;

impl FloatExp {
    pub const ZERO: FloatExp = FE_ZERO;
    pub const ONE: FloatExp = FloatExp { m: 1.0, e: 0 };

    /// Normalizes m · 2^e via the bits of the f64 exponent (no division, no log).
    #[inline(always)]
    fn norm(m: f64, e: i64) -> FloatExp {
        let bits = m.to_bits();
        let be = ((bits & EXP_MASK) >> 52) as i64;
        if be == 0 {
            if m == 0.0 {
                return FE_ZERO;
            }
            return FloatExp::norm(m * 18446744073709551616.0, e - 64);
        }
        if be == 0x7ff {
            // inf / nan: keep as is (callers test finiteness via to_f64)
            return FloatExp { m, e };
        }
        FloatExp { m: f64::from_bits((bits & !EXP_MASK) | (1023u64 << 52)), e: e + be - 1023 }
    }

    pub fn from_f64(x: f64) -> FloatExp {
        FloatExp::norm(x, 0)
    }

    /// Plain-data form `(m, e)`, |m| in [0.5, 1) or (0, 0), exponent clamped to the i32 range
    /// (same convention as `fz_core::types::Fexp`).
    pub fn to_parts(self) -> (f64, i32) {
        if self.m == 0.0 {
            return (0.0, 0);
        }
        let e = (self.e + 1).clamp(i32::MIN as i64 / 2, i32::MAX as i64 / 2) as i32;
        (self.m * 0.5, e)
    }

    /// From the plain-data form `m · 2^e` (any m).
    pub fn from_parts(m: f64, e: i32) -> FloatExp {
        FloatExp::norm(m, e as i64)
    }

    /// Raw mantissa in [1, 2) (or 0) and exponent (for tests and fast paths).
    pub fn raw(self) -> (f64, i64) {
        (self.m, self.e)
    }

    /// Natural logarithm of |x| (finite for x != 0).
    pub fn ln_abs(self) -> f64 {
        self.m.abs().ln() + self.e as f64 * std::f64::consts::LN_2
    }

    pub fn is_finite(self) -> bool {
        self.m.is_finite()
    }
}

/// 2^k for k in [-64, 0] (always in the normal range).
#[inline(always)]
fn pow2_small(k: i64) -> f64 {
    f64::from_bits(((1023 + k) as u64) << 52)
}

impl Add for FloatExp {
    type Output = FloatExp;
    #[inline(always)]
    fn add(self, b: FloatExp) -> FloatExp {
        let d = self.e - b.e;
        if d >= 0 {
            if d > 63 {
                return self;
            }
            FloatExp::norm(self.m + b.m * pow2_small(-d), self.e)
        } else {
            if d < -63 {
                return b;
            }
            FloatExp::norm(self.m * pow2_small(d) + b.m, b.e)
        }
    }
}

impl Sub for FloatExp {
    type Output = FloatExp;
    #[inline(always)]
    fn sub(self, b: FloatExp) -> FloatExp {
        self + FloatExp { m: -b.m, e: b.e }
    }
}

impl Mul for FloatExp {
    type Output = FloatExp;
    #[inline(always)]
    fn mul(self, b: FloatExp) -> FloatExp {
        FloatExp::norm(self.m * b.m, self.e + b.e)
    }
}

impl Div for FloatExp {
    type Output = FloatExp;
    #[inline(always)]
    fn div(self, b: FloatExp) -> FloatExp {
        FloatExp::norm(self.m / b.m, self.e - b.e)
    }
}

impl Neg for FloatExp {
    type Output = FloatExp;
    #[inline(always)]
    fn neg(self) -> FloatExp {
        FloatExp { m: -self.m, e: self.e }
    }
}

impl PartialEq for FloatExp {
    fn eq(&self, o: &FloatExp) -> bool {
        self.partial_cmp(o) == Some(Ordering::Equal)
    }
}

impl PartialOrd for FloatExp {
    #[inline(always)]
    fn partial_cmp(&self, o: &FloatExp) -> Option<Ordering> {
        // fast path for two positive values (norms, radii): exponent first, then mantissa
        if self.m > 0.0 && o.m > 0.0 {
            return match self.e.cmp(&o.e) {
                Ordering::Equal => self.m.partial_cmp(&o.m),
                ord => Some(ord),
            };
        }
        (*self - *o).m.partial_cmp(&0.0)
    }
}

impl Real for FloatExp {
    const NAME: &'static str = "floatexp";
    #[inline(always)]
    fn zero() -> Self {
        FE_ZERO
    }
    #[inline(always)]
    fn one() -> Self {
        FloatExp { m: 1.0, e: 0 }
    }
    #[inline(always)]
    fn from_f64(x: f64) -> Self {
        FloatExp::norm(x, 0)
    }
    #[inline]
    fn from_mant_exp(m: f64, e: i64) -> Self {
        FloatExp::norm(m, e)
    }
    fn to_mant_exp(self) -> (f64, i64) {
        if self.m == 0.0 { (0.0, 0) } else { (self.m * 0.5, self.e + 1) }
    }
    fn to_f64(self) -> f64 {
        if self.m == 0.0 {
            return 0.0;
        }
        <f64 as Real>::from_mant_exp(self.m, self.e)
    }
    #[inline(always)]
    fn mul2(self) -> Self {
        if self.m == 0.0 { self } else { FloatExp { m: self.m, e: self.e + 1 } }
    }
    #[inline(always)]
    fn scale(self, k: f64) -> Self {
        FloatExp::norm(self.m * k, self.e)
    }
    #[inline]
    fn sqrt(self) -> Self {
        if self.m <= 0.0 {
            return FE_ZERO;
        }
        if self.e & 1 == 0 {
            FloatExp::norm(self.m.sqrt(), self.e / 2)
        } else {
            FloatExp::norm((self.m * 2.0).sqrt(), (self.e - 1) / 2)
        }
    }
    #[inline(always)]
    fn abs(self) -> Self {
        FloatExp { m: self.m.abs(), e: self.e }
    }
    #[inline(always)]
    fn is_neg(self) -> bool {
        self.m < 0.0
    }
    #[inline(always)]
    fn is_zero(self) -> bool {
        self.m == 0.0
    }
}

// ---------------------------------------------------------------------------
// Complex number over a Real type
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cx<T> {
    pub re: T,
    pub im: T,
}

impl<T: Real> Cx<T> {
    #[inline(always)]
    pub fn new(re: T, im: T) -> Self {
        Cx { re, im }
    }
    #[inline(always)]
    pub fn zero() -> Self {
        Cx { re: T::zero(), im: T::zero() }
    }
    #[inline(always)]
    pub fn one() -> Self {
        Cx { re: T::one(), im: T::zero() }
    }
    /// |z|²
    #[inline(always)]
    pub fn norm(self) -> T {
        self.re * self.re + self.im * self.im
    }
    #[inline(always)]
    pub fn abs(self) -> T {
        self.norm().sqrt()
    }
    #[inline(always)]
    pub fn mul2(self) -> Self {
        Cx { re: self.re.mul2(), im: self.im.mul2() }
    }
    #[inline(always)]
    pub fn scale(self, k: f64) -> Self {
        Cx { re: self.re.scale(k), im: self.im.scale(k) }
    }
    #[inline(always)]
    pub fn scale_by(self, k: T) -> Self {
        Cx { re: self.re * k, im: self.im * k }
    }
    #[inline(always)]
    pub fn conj(self) -> Self {
        Cx { re: self.re, im: -self.im }
    }
    #[inline(always)]
    pub fn sqr(self) -> Self {
        Cx { re: self.re * self.re - self.im * self.im, im: (self.re * self.im).mul2() }
    }
    /// Convert to another Real type via (m, e).
    #[inline]
    pub fn convert<U: Real>(self) -> Cx<U> {
        let (rm, re) = self.re.to_mant_exp();
        let (im, ie) = self.im.to_mant_exp();
        Cx { re: U::from_mant_exp(rm, re), im: U::from_mant_exp(im, ie) }
    }
}

impl<T: Real> Add for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn add(self, b: Cx<T>) -> Cx<T> {
        Cx { re: self.re + b.re, im: self.im + b.im }
    }
}

impl<T: Real> Sub for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn sub(self, b: Cx<T>) -> Cx<T> {
        Cx { re: self.re - b.re, im: self.im - b.im }
    }
}

impl<T: Real> Neg for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn neg(self) -> Cx<T> {
        Cx { re: -self.re, im: -self.im }
    }
}

impl<T: Real> Mul for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn mul(self, b: Cx<T>) -> Cx<T> {
        Cx { re: self.re * b.re - self.im * b.im, im: self.re * b.im + self.im * b.re }
    }
}

impl<T: Real> Div for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn div(self, b: Cx<T>) -> Cx<T> {
        let d = b.norm();
        Cx { re: (self.re * b.re + self.im * b.im) / d, im: (self.im * b.re - self.re * b.im) / d }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fe(x: f64) -> FloatExp {
        FloatExp::from_f64(x)
    }

    #[test]
    fn floatexp_basic() {
        let vals = [3.5, -2.25, 1e-30, -7e20, 0.0, 1.0, 0.1];
        for &a in &vals {
            for &b in &vals {
                assert!(((fe(a) + fe(b)).to_f64() - (a + b)).abs() <= 1e-15 * (a.abs() + b.abs()));
                assert!(((fe(a) - fe(b)).to_f64() - (a - b)).abs() <= 1e-15 * (a.abs() + b.abs()));
                assert!(((fe(a) * fe(b)).to_f64() - a * b).abs() <= 1e-15 * (a * b).abs());
                assert_eq!(fe(a).partial_cmp(&fe(b)), a.partial_cmp(&b), "{a} vs {b}");
                assert_eq!(diffabs(fe(a), fe(b)).to_f64(), diffabs(a, b), "diffabs {a} {b}");
            }
        }
        assert_eq!(fe(16.0).sqrt().to_f64(), 4.0);
        assert_eq!(fe(8.0).sqrt().to_f64(), 8f64.sqrt());
        // deep exponents
        let tiny = FloatExp::from_mant_exp(1.5, -5000);
        let sq = tiny * tiny;
        assert_eq!(sq.raw(), (1.125, -9999));
        assert!(tiny > sq && sq > FloatExp::zero());
        assert_eq!((tiny + sq).raw(), tiny.raw());
        let (m, e) = tiny.to_mant_exp();
        assert_eq!((m, e), (0.75, -4999));
        assert_eq!(tiny.to_parts(), (0.75, -4999));
        assert_eq!(FloatExp::from_parts(0.75, -4999).raw(), tiny.raw());
        assert!((FloatExp::from_mant_exp(1.0, -2000).ln_abs() + 2000.0 * std::f64::consts::LN_2).abs() < 1e-9);
    }

    #[test]
    fn diffabs_cases() {
        // |A + a| - |A|
        for &(a_big, d) in &[(3.0, 1.0), (3.0, -5.0), (-3.0, 1.0), (-3.0, 5.0), (0.0, 2.0), (0.0, -2.0), (-1.0, 1.0)] {
            let exact: f64 = (a_big + d).abs() - f64::abs(a_big);
            assert_eq!(diffabs(a_big, d), exact, "{a_big} {d}");
        }
    }

    #[test]
    fn frexp_and_pow2() {
        assert_eq!(frexp(1.0), (0.5, 1));
        assert_eq!(frexp(-0.75), (-0.75, 0));
        let (m, e) = frexp(5e-320);
        assert!((0.5..1.0).contains(&m) && (m * pow2i(-1000) * pow2i(e + 1000) - 5e-320).abs() < 1e-322);
        assert_eq!(pow2i(-1074), f64::from_bits(1));
        assert_eq!(pow2i(-1080), 0.0);
    }
}
