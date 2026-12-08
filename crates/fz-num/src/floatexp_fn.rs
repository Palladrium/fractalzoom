//! Elementarfunktionen für die Pixel-Zahltypen `f64` und [`FloatExp`] (P4, WP2).
//!
//! Das Trait [`RealFn`] ergänzt [`Real`] um die Funktionen, die die Delta-Formeln der
//! transzendenten Klassen brauchen (`docs/herleitung/tiefzoom-alle-formeln.md` §2.1, §6):
//! sin, cos, sinh, cosh, exp, ln, expm1, log1p, atan2 und die **relativen Funktionen**
//! `sinc(x) = sin x / x`, `expm1c(x) = expm1(x)/x`, `log1pc(x) = log1p(x)/x` sowie
//! `cosm1(x) = cos x − 1 = −2 sin²(x/2)`. Die relativen Funktionen haben für kleine Argumente
//! volle relative Genauigkeit; beim Unterlauf liefern sie exakt ihren Grenzwert
//! (`sinc(2^−5000) = 1`, `cosm1(2^−5000) = −2^−10001`).
//!
//! - **f64:** über `std` (`exp_m1`, `ln_1p`, …); `sinc`, `expm1c`, `log1pc` für |x| < 2^−8 über
//!   die Taylorreihe (wie auf der GPU geplant), sonst als Quotient.
//! - **FloatExp:** Argumente im f64-Bereich (Exponent in [−1020, 1020]) über f64; winzige
//!   Argumente über die führenden Reihenglieder (exakt bis auf Rundung in der letzten Stelle);
//!   große Argumente: exp mit Cody–Waite-Reduktion und Ergebnis-Exponent im i64, ln über
//!   Mantisse + Exponent·ln 2. sin/cos sind für |x| ≥ 2^1020 nicht definiert (NaN).
//!
//! Dazu komplexe Hilfen über [`Cx`]: `cexp`, `cexpm1`, `clog`, `clog1p`, `csin`, `ccos`,
//! `csinc` (Hauptzweige wie `docs/spec/formeln.md`).

use crate::floatexp::{Cx, FloatExp, Real};

/// Elementarfunktionen auf einem Pixel-Zahltyp.
pub trait RealFn: Real {
    fn sin(self) -> Self;
    fn cos(self) -> Self;
    fn sin_cos(self) -> (Self, Self) {
        (self.sin(), self.cos())
    }
    fn sinh(self) -> Self;
    fn cosh(self) -> Self;
    fn exp(self) -> Self;
    /// Natürlicher Logarithmus (NaN für x < 0, −∞ für 0).
    fn ln(self) -> Self;
    /// `e^x − 1` mit voller relativer Genauigkeit für kleine x.
    fn expm1(self) -> Self;
    /// `ln(1 + x)` mit voller relativer Genauigkeit für kleine x.
    fn log1p(self) -> Self;
    /// `sin x / x` (1 für x = 0).
    fn sinc(self) -> Self;
    /// `expm1(x) / x` (1 für x = 0).
    fn expm1c(self) -> Self;
    /// `log1p(x) / x` (1 für x = 0).
    fn log1pc(self) -> Self;
    /// `cos x − 1 = −2·sin²(x/2)` ohne Auslöschung.
    fn cosm1(self) -> Self;
    /// Hauptwert `atan2(self, x)` ∈ (−π, π]; `atan2(0, x < 0) = π`, `atan2(0, 0) = 0`.
    fn atan2(self, x: Self) -> Self;
}

const SMALL: f64 = 1.0 / 256.0; // 2^−8: darunter Reihen

#[inline]
fn sinc_series(x: f64) -> f64 {
    let x2 = x * x;
    1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0))
}

#[inline]
fn expm1c_series(x: f64) -> f64 {
    1.0 + x / 2.0 * (1.0 + x / 3.0 * (1.0 + x / 4.0 * (1.0 + x / 5.0 * (1.0 + x / 6.0 * (1.0 + x / 7.0)))))
}

#[inline]
fn log1pc_series(x: f64) -> f64 {
    // 1 − x/2 + x²/3 − x³/4 + … (Horner, Glieder bis x⁷)
    let mut s = 0.0;
    for k in (1..=8).rev() {
        s = 1.0 / k as f64 - x * s;
    }
    s
}

#[inline]
fn atan2_zero_pi(y: f64, x: f64) -> f64 {
    // Hauptwert mit atan2(±0, x < 0) = +π (Festkomma kennt kein −0)
    if y == 0.0 { if x < 0.0 { std::f64::consts::PI } else { 0.0 } } else { y.atan2(x) }
}

impl RealFn for f64 {
    #[inline]
    fn sin(self) -> f64 {
        f64::sin(self)
    }
    #[inline]
    fn cos(self) -> f64 {
        f64::cos(self)
    }
    #[inline]
    fn sin_cos(self) -> (f64, f64) {
        f64::sin_cos(self)
    }
    #[inline]
    fn sinh(self) -> f64 {
        f64::sinh(self)
    }
    #[inline]
    fn cosh(self) -> f64 {
        f64::cosh(self)
    }
    #[inline]
    fn exp(self) -> f64 {
        f64::exp(self)
    }
    #[inline]
    fn ln(self) -> f64 {
        f64::ln(self)
    }
    #[inline]
    fn expm1(self) -> f64 {
        f64::exp_m1(self)
    }
    #[inline]
    fn log1p(self) -> f64 {
        f64::ln_1p(self)
    }
    #[inline]
    fn sinc(self) -> f64 {
        if self.abs() < SMALL { sinc_series(self) } else { f64::sin(self) / self }
    }
    #[inline]
    fn expm1c(self) -> f64 {
        if self.abs() < SMALL { expm1c_series(self) } else { f64::exp_m1(self) / self }
    }
    #[inline]
    fn log1pc(self) -> f64 {
        if self.abs() < SMALL { log1pc_series(self) } else { f64::ln_1p(self) / self }
    }
    #[inline]
    fn cosm1(self) -> f64 {
        let s = f64::sin(0.5 * self);
        -2.0 * s * s
    }
    #[inline]
    fn atan2(self, x: f64) -> f64 {
        atan2_zero_pi(self, x)
    }
}

// ---------------------------------------------------------------------------
// FloatExp

/// Bereich der Exponenten, in dem FloatExp-Werte verlustfrei als normale f64 dargestellt sind.
const FE_LO: i64 = -1020;
const FE_HI: i64 = 1020;

#[inline]
fn fe(x: f64) -> FloatExp {
    FloatExp::from_f64(x)
}

/// Exponent e mit x = m·2^e, m ∈ [1, 2) (für 0: sehr klein).
#[inline]
fn ex(x: FloatExp) -> i64 {
    x.raw().1
}

#[inline]
fn in_f64(x: FloatExp) -> bool {
    let e = ex(x);
    x.is_zero() || (FE_LO..=FE_HI).contains(&e)
}

/// e^x für FloatExp (auch außerhalb des f64-Bereichs).
fn fe_exp(x: FloatExp) -> FloatExp {
    if !x.is_finite() {
        return fe(x.to_f64().exp());
    }
    if in_f64(x) {
        let v = x.to_f64();
        if v.abs() < 700.0 {
            return fe(v.exp());
        }
        if v.abs() < 1.0e12 {
            // Cody–Waite: x = k·ln 2 + r, ln 2 in zwei Teilen (hoher Teil mit Nullbits am Ende)
            const LN2_HI: f64 = f64::from_bits(0x3FE6_2E42_FEE0_0000); // ln 2 mit 21 Nullbits am Ende
            const LN2_LO: f64 = f64::from_bits(0x3DEA_39EF_3579_3C76); // ln 2 − LN2_HI
            let k = (v * std::f64::consts::LOG2_E).round();
            let r = (v - k * LN2_HI) - k * LN2_LO;
            return FloatExp::from_mant_exp(r.exp(), k as i64);
        }
        return if v > 0.0 { fe(f64::INFINITY) } else { FloatExp::zero() };
    }
    if ex(x) < FE_LO {
        // winzig: 1 + x (rundet auf 1)
        return FloatExp::one() + x;
    }
    if x.is_neg() { FloatExp::zero() } else { fe(f64::INFINITY) }
}

impl RealFn for FloatExp {
    fn sin(self) -> FloatExp {
        if in_f64(self) {
            fe(self.to_f64().sin())
        } else if ex(self) < FE_LO {
            self // sin x = x(1 − x²/6), x² unter jeder Rundung
        } else {
            fe(f64::NAN)
        }
    }
    fn cos(self) -> FloatExp {
        if in_f64(self) {
            fe(self.to_f64().cos())
        } else if ex(self) < FE_LO {
            FloatExp::one()
        } else {
            fe(f64::NAN)
        }
    }
    fn sin_cos(self) -> (FloatExp, FloatExp) {
        if in_f64(self) {
            let (s, c) = self.to_f64().sin_cos();
            (fe(s), fe(c))
        } else {
            (self.sin(), self.cos())
        }
    }
    fn sinh(self) -> FloatExp {
        if in_f64(self) {
            let v = self.to_f64();
            if v.abs() < 700.0 {
                return fe(v.sinh());
            }
        } else if ex(self) < FE_LO {
            return self;
        }
        let h = fe_exp(self.abs()).scale(0.5);
        if self.is_neg() { -h } else { h }
    }
    fn cosh(self) -> FloatExp {
        if in_f64(self) {
            let v = self.to_f64();
            if v.abs() < 700.0 {
                return fe(v.cosh());
            }
        } else if ex(self) < FE_LO {
            return FloatExp::one();
        }
        fe_exp(self.abs()).scale(0.5)
    }
    fn exp(self) -> FloatExp {
        fe_exp(self)
    }
    fn ln(self) -> FloatExp {
        if self.is_neg() {
            return fe(f64::NAN);
        }
        if self.is_zero() {
            return fe(f64::NEG_INFINITY);
        }
        if in_f64(self) {
            return fe(self.to_f64().ln()); // nahe 1 ohne Auslöschung ln m + e·ln 2
        }
        fe(self.ln_abs())
    }
    fn expm1(self) -> FloatExp {
        if in_f64(self) {
            let v = self.to_f64();
            if v.abs() < 700.0 {
                return fe(v.exp_m1());
            }
        } else if ex(self) < FE_LO {
            return self; // x + x²/2: x² unter der Rundung
        }
        if self.is_neg() { -FloatExp::one() } else { fe_exp(self) }
    }
    fn log1p(self) -> FloatExp {
        if in_f64(self) {
            return fe(self.to_f64().ln_1p());
        }
        if ex(self) < FE_LO {
            return self;
        }
        if self.is_neg() { fe(f64::NAN) } else { fe(self.ln_abs()) }
    }
    fn sinc(self) -> FloatExp {
        if in_f64(self) {
            return fe(self.to_f64().sinc());
        }
        if ex(self) < FE_LO {
            return FloatExp::one() - (self * self).scale(1.0 / 6.0); // = 1 exakt
        }
        FloatExp::zero() // |sinc| ≤ 2^−1020, Vorzeichen unbestimmt
    }
    fn expm1c(self) -> FloatExp {
        if in_f64(self) {
            let v = self.to_f64();
            if v.abs() < 700.0 {
                return fe(v.expm1c());
            }
        } else if ex(self) < FE_LO {
            return FloatExp::one() + self.scale(0.5); // = 1 exakt
        }
        self.expm1() / self
    }
    fn log1pc(self) -> FloatExp {
        if in_f64(self) {
            return fe(self.to_f64().log1pc());
        }
        if ex(self) < FE_LO {
            return FloatExp::one() - self.scale(0.5); // = 1 exakt
        }
        self.log1p() / self
    }
    fn cosm1(self) -> FloatExp {
        if in_f64(self) {
            let v = self.to_f64();
            if v.abs() < 1e-150 {
                // −x²/2 im floatexp (x² würde in f64 unterlaufen)
                return -(self * self).scale(0.5);
            }
            return fe(v.cosm1());
        }
        if ex(self) < FE_LO {
            return -(self * self).scale(0.5);
        }
        fe(f64::NAN)
    }
    fn atan2(self, x: FloatExp) -> FloatExp {
        let y = self;
        if y.is_zero() {
            return if x.is_neg() { fe(std::f64::consts::PI) } else { FloatExp::zero() };
        }
        if x.is_zero() {
            let h = fe(std::f64::consts::FRAC_PI_2);
            return if y.is_neg() { -h } else { h };
        }
        let d = ex(y) - ex(x);
        if d < -60 {
            // |y/x| < 2^−59: atan(t) = t(1 − t²/3), t² unter der Rundung
            let t = y / x;
            if !x.is_neg() {
                return t;
            }
            let pi = fe(std::f64::consts::PI);
            return if y.is_neg() { t - pi } else { pi + t };
        }
        if d > 60 {
            let t = x / y;
            let h = fe(std::f64::consts::FRAC_PI_2);
            return if y.is_neg() { -h - t } else { h - t };
        }
        let s = ex(y).max(ex(x));
        let (my, ey) = y.to_mant_exp();
        let (mx, exx) = x.to_mant_exp();
        let yf = <f64 as Real>::from_mant_exp(my, ey - s);
        let xf = <f64 as Real>::from_mant_exp(mx, exx - s);
        fe(atan2_zero_pi(yf, xf))
    }
}

// ---------------------------------------------------------------------------
// Komplexe Hilfen

/// `e^z`.
pub fn cexp<T: RealFn>(z: Cx<T>) -> Cx<T> {
    let e = z.re.exp();
    let (s, c) = z.im.sin_cos();
    Cx::new(e * c, e * s)
}

/// `e^z − 1` ohne Auslöschung für kleine z: `Re = expm1(x)·cos y + cosm1(y)`, `Im = e^x·sin y`.
pub fn cexpm1<T: RealFn>(z: Cx<T>) -> Cx<T> {
    let (s, c) = z.im.sin_cos();
    Cx::new(z.re.expm1() * c + z.im.cosm1(), z.re.exp() * s)
}

/// Hauptwert `Log z = ln|z| + i·Arg z`, Arg ∈ (−π, π].
pub fn clog<T: RealFn>(z: Cx<T>) -> Cx<T> {
    Cx::new(z.norm().ln().scale(0.5), z.im.atan2(z.re))
}

/// `Log(1 + z)` ohne Auslöschung für kleine z: `Re = ½·log1p(2x + x² + y²)`.
pub fn clog1p<T: RealFn>(z: Cx<T>) -> Cx<T> {
    let (x, y) = (z.re, z.im);
    let t = x.mul2() + x * x + y * y;
    Cx::new(t.log1p().scale(0.5), y.atan2(T::one() + x))
}

/// `sin z = sin x·cosh y + i·cos x·sinh y`.
pub fn csin<T: RealFn>(z: Cx<T>) -> Cx<T> {
    let (s, c) = z.re.sin_cos();
    Cx::new(s * z.im.cosh(), c * z.im.sinh())
}

/// `cos z = cos x·cosh y − i·sin x·sinh y`.
pub fn ccos<T: RealFn>(z: Cx<T>) -> Cx<T> {
    let (s, c) = z.re.sin_cos();
    Cx::new(c * z.im.cosh(), -(s * z.im.sinh()))
}

/// `sin z / z` (1 für z = 0; Reihe für |z| < 2^−8).
pub fn csinc<T: RealFn>(z: Cx<T>) -> Cx<T> {
    let n = z.norm();
    if n < T::from_f64(SMALL * SMALL) {
        // 1 − z²/6·(1 − z²/20·(1 − z²/42))
        let z2 = z.sqr();
        let one = Cx::<T>::one();
        let a = one - z2.scale(1.0 / 42.0);
        let b = one - (z2 * a).scale(1.0 / 20.0);
        return one - (z2 * b).scale(1.0 / 6.0);
    }
    csin(z) / z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underflow_limits_exact() {
        let t = FloatExp::from_mant_exp(1.0, -5000);
        assert_eq!(t.sinc().raw(), (1.0, 0));
        assert_eq!(t.expm1c().raw(), (1.0, 0));
        assert_eq!(t.log1pc().raw(), (1.0, 0));
        assert_eq!(t.sin().raw(), t.raw());
        assert_eq!(t.expm1().raw(), t.raw());
        assert_eq!(t.log1p().raw(), t.raw());
        assert_eq!(t.cos().raw(), (1.0, 0));
        assert_eq!(t.exp().raw(), (1.0, 0));
        assert_eq!(t.cosm1().raw(), (-1.0, -10001));
        assert_eq!(0.0f64.sinc(), 1.0);
        assert_eq!(0.0f64.expm1c(), 1.0);
        assert_eq!(0.0f64.log1pc(), 1.0);
    }
}
