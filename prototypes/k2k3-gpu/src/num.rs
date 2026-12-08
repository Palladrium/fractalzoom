//! Zahlentypen für die Pixel-Abweichung: `f64` und `FloatExp` (f64-Mantisse + i64-Exponent).
//!
//! Der restliche Code ist generisch über das Trait [`Real`] und den komplexen Typ [`Cx`].

use std::cmp::Ordering;
use std::fmt::Debug;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Skalarer Zahlentyp für Perturbation und BLA.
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
    /// m · 2^e (m beliebig, wird normalisiert)
    fn from_mant_exp(m: f64, e: i64) -> Self;
    /// Zerlegung m · 2^e mit |m| in [0.5, 1) (oder m = 0). Exakt.
    fn to_mant_exp(self) -> (f64, i64);
    /// Nach f64 (kann über-/unterlaufen).
    fn to_f64(self) -> f64;
    /// log2 |x| (für Ausgaben), -inf für 0.
    fn log2_abs(self) -> f64 {
        let (m, e) = self.to_mant_exp();
        if m == 0.0 { f64::NEG_INFINITY } else { m.abs().log2() + e as f64 }
    }
    fn mul2(self) -> Self;
    fn sqrt(self) -> Self;
    #[inline(always)]
    fn max0(self) -> Self {
        if self > Self::zero() { self } else { Self::zero() }
    }
    #[inline(always)]
    fn min(self, o: Self) -> Self {
        if o < self { o } else { self }
    }
}

// ---------------------------------------------------------------------------
// f64
// ---------------------------------------------------------------------------
impl Real for f64 {
    const NAME: &'static str = "f64";
    #[inline(always)]
    fn zero() -> Self { 0.0 }
    #[inline(always)]
    fn one() -> Self { 1.0 }
    #[inline(always)]
    fn from_f64(x: f64) -> Self { x }
    #[inline]
    fn from_mant_exp(m: f64, e: i64) -> Self {
        // in zwei Schritten skalieren, damit Zwischenwerte nicht überlaufen
        let e = e.clamp(-2200, 2200) as i32;
        let h = e / 2;
        m * pow2i(h) * pow2i(e - h)
    }
    fn to_mant_exp(self) -> (f64, i64) {
        FloatExp::from_f64(self).to_mant_exp()
    }
    #[inline(always)]
    fn to_f64(self) -> f64 { self }
    #[inline(always)]
    fn mul2(self) -> Self { self * 2.0 }
    #[inline(always)]
    fn sqrt(self) -> Self { f64::sqrt(self) }
}

/// 2^e als f64 (auch für Exponenten außerhalb des Normalbereichs: dann 0 oder inf).
fn pow2i(e: i32) -> f64 {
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

// ---------------------------------------------------------------------------
// FloatExp: Wert = m · 2^e, normalisiert mit |m| in [1, 2) oder m = 0 (dann e = ZERO_E)
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Debug)]
pub struct FloatExp {
    m: f64,
    e: i64,
}

/// Exponent der Null: so klein, dass jede Addition die Null "verschluckt",
/// und so groß, dass Null · Null nicht überläuft.
const ZERO_E: i64 = -(1 << 50);
const FE_ZERO: FloatExp = FloatExp { m: 0.0, e: ZERO_E };
const EXP_MASK: u64 = 0x7ff << 52;

impl FloatExp {
    /// Normalisiert m · 2^e über die Bits des f64-Exponenten (keine Division, kein log).
    #[inline(always)]
    fn norm(m: f64, e: i64) -> FloatExp {
        let bits = m.to_bits();
        let be = ((bits & EXP_MASK) >> 52) as i64;
        if be == 0 {
            // Null (Subnormale kommen in diesem Code nicht vor, sicherheitshalber behandelt)
            if m == 0.0 {
                return FE_ZERO;
            }
            return FloatExp::norm(m * 18446744073709551616.0, e - 64);
        }
        FloatExp {
            m: f64::from_bits((bits & !EXP_MASK) | (1023u64 << 52)),
            e: e + be - 1023,
        }
    }

    pub fn from_f64(x: f64) -> FloatExp {
        FloatExp::norm(x, 0)
    }

    /// Mantisse und Exponent (für die Tests).
    #[cfg(test)]
    pub fn parts(self) -> (f64, i64) {
        (self.m, self.e)
    }
}

/// 2^k für k in [-64, 0] (immer im Normalbereich).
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
        // schneller Weg für zwei positive Werte (Normen, Radien): erst Exponent, dann Mantisse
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
    fn zero() -> Self { FE_ZERO }
    #[inline(always)]
    fn one() -> Self { FloatExp { m: 1.0, e: 0 } }
    #[inline(always)]
    fn from_f64(x: f64) -> Self { FloatExp::norm(x, 0) }
    #[inline]
    fn from_mant_exp(m: f64, e: i64) -> Self { FloatExp::norm(m, e) }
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
}

// ---------------------------------------------------------------------------
// Komplexe Zahl über einem Real-Typ
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Debug)]
pub struct Cx<T> {
    pub re: T,
    pub im: T,
}

impl<T: Real> Cx<T> {
    #[inline(always)]
    pub fn new(re: T, im: T) -> Self { Cx { re, im } }
    #[inline(always)]
    pub fn zero() -> Self { Cx { re: T::zero(), im: T::zero() } }
    #[inline(always)]
    pub fn one() -> Self { Cx { re: T::one(), im: T::zero() } }
    /// |z|²
    #[inline(always)]
    pub fn norm(self) -> T { self.re * self.re + self.im * self.im }
    #[inline(always)]
    pub fn abs(self) -> T { self.norm().sqrt() }
    #[inline(always)]
    pub fn mul2(self) -> Self { Cx { re: self.re.mul2(), im: self.im.mul2() } }
}

impl<T: Real> Add for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn add(self, b: Cx<T>) -> Cx<T> { Cx { re: self.re + b.re, im: self.im + b.im } }
}

impl<T: Real> Sub for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn sub(self, b: Cx<T>) -> Cx<T> { Cx { re: self.re - b.re, im: self.im - b.im } }
}

impl<T: Real> Mul for Cx<T> {
    type Output = Cx<T>;
    #[inline(always)]
    fn mul(self, b: Cx<T>) -> Cx<T> {
        Cx {
            re: self.re * b.re - self.im * b.im,
            im: self.re * b.im + self.im * b.re,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fe(x: f64) -> FloatExp { FloatExp::from_f64(x) }

    #[test]
    fn floatexp_basic() {
        let vals = [3.5, -2.25, 1e-30, -7e20, 0.0, 1.0, 0.1];
        for &a in &vals {
            for &b in &vals {
                assert!(((fe(a) + fe(b)).to_f64() - (a + b)).abs() <= 1e-15 * (a.abs() + b.abs()));
                assert!(((fe(a) - fe(b)).to_f64() - (a - b)).abs() <= 1e-15 * (a.abs() + b.abs()));
                assert!(((fe(a) * fe(b)).to_f64() - a * b).abs() <= 1e-15 * (a * b).abs());
                assert_eq!(fe(a).partial_cmp(&fe(b)), a.partial_cmp(&b), "{a} vs {b}");
            }
        }
        assert_eq!(fe(16.0).sqrt().to_f64(), 4.0);
        assert_eq!(fe(8.0).sqrt().to_f64(), 8f64.sqrt());
        // tiefe Exponenten
        let tiny = FloatExp::from_mant_exp(1.5, -5000);
        let sq = tiny * tiny;
        assert_eq!(sq.parts(), (1.125, -9999));
        assert!(tiny > sq && sq > FloatExp::zero());
        assert_eq!((tiny + sq).parts(), tiny.parts());
        let (m, e) = tiny.to_mant_exp();
        assert_eq!((m, e), (0.75, -4999));
    }
}
