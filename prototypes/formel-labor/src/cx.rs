//! Komplexe Zahlen in f64 (eigene, minimale Implementierung).

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cx {
    pub re: f64,
    pub im: f64,
}

#[inline(always)]
pub const fn cx(re: f64, im: f64) -> Cx {
    Cx { re, im }
}

pub const ZERO: Cx = cx(0.0, 0.0);
pub const ONE: Cx = cx(1.0, 0.0);
pub const I: Cx = cx(0.0, 1.0);

impl Cx {
    #[inline(always)]
    pub fn norm(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    #[inline(always)]
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    #[inline(always)]
    pub fn conj(self) -> Cx {
        cx(self.re, -self.im)
    }
    #[inline(always)]
    pub fn sqr(self) -> Cx {
        cx(self.re * self.re - self.im * self.im, 2.0 * self.re * self.im)
    }
    #[inline(always)]
    pub fn scale(self, k: f64) -> Cx {
        cx(self.re * k, self.im * k)
    }
    #[inline(always)]
    pub fn recip(self) -> Cx {
        let n = self.norm();
        cx(self.re / n, -self.im / n)
    }
    #[inline(always)]
    pub fn mul_i(self) -> Cx {
        cx(-self.im, self.re)
    }
    #[inline]
    pub fn exp(self) -> Cx {
        let e = self.re.exp();
        let (s, c) = self.im.sin_cos();
        cx(e * c, e * s)
    }
    #[inline]
    pub fn ln(self) -> Cx {
        cx(0.5 * self.norm().ln(), self.im.atan2(self.re))
    }
    #[inline]
    pub fn sin(self) -> Cx {
        cx(self.re.sin() * self.im.cosh(), self.re.cos() * self.im.sinh())
    }
    #[inline]
    pub fn cos(self) -> Cx {
        cx(self.re.cos() * self.im.cosh(), -self.re.sin() * self.im.sinh())
    }
    #[inline]
    pub fn sinh(self) -> Cx {
        cx(self.re.sinh() * self.im.cos(), self.re.cosh() * self.im.sin())
    }
    #[inline]
    pub fn cosh(self) -> Cx {
        cx(self.re.cosh() * self.im.cos(), self.re.sinh() * self.im.sin())
    }
    #[inline]
    pub fn tan(self) -> Cx {
        self.sin() / self.cos()
    }
    #[inline]
    pub fn tanh(self) -> Cx {
        self.sinh() / self.cosh()
    }
    /// Hauptzweig.
    pub fn sqrt(self) -> Cx {
        let r = self.abs();
        if r == 0.0 {
            return ZERO;
        }
        let t = ((r + self.re.abs()) * 0.5).sqrt();
        if self.re >= 0.0 { cx(t, self.im / (2.0 * t)) } else { cx(self.im.abs() / (2.0 * t), t.copysign(self.im)) }
    }
    pub fn powf(self, r: f64) -> Cx {
        if self.re == 0.0 && self.im == 0.0 {
            return ZERO;
        }
        self.ln().scale(r).exp()
    }
    pub fn powi(self, n: i32) -> Cx {
        if n < 0 {
            return self.powi(-n).recip();
        }
        let mut base = self;
        let mut e = n as u32;
        let mut acc = ONE;
        while e > 0 {
            if e & 1 == 1 {
                acc = acc * base;
            }
            base = base * base;
            e >>= 1;
        }
        acc
    }
    #[inline(always)]
    pub fn finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
    pub fn cis(t: f64) -> Cx {
        cx(t.cos(), t.sin())
    }
}

impl Add for Cx {
    type Output = Cx;
    #[inline(always)]
    fn add(self, o: Cx) -> Cx {
        cx(self.re + o.re, self.im + o.im)
    }
}
impl AddAssign for Cx {
    #[inline(always)]
    fn add_assign(&mut self, o: Cx) {
        self.re += o.re;
        self.im += o.im;
    }
}
impl Sub for Cx {
    type Output = Cx;
    #[inline(always)]
    fn sub(self, o: Cx) -> Cx {
        cx(self.re - o.re, self.im - o.im)
    }
}
impl Mul for Cx {
    type Output = Cx;
    #[inline(always)]
    fn mul(self, o: Cx) -> Cx {
        cx(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
}
impl Div for Cx {
    type Output = Cx;
    #[inline(always)]
    fn div(self, o: Cx) -> Cx {
        let n = o.norm();
        cx((self.re * o.re + self.im * o.im) / n, (self.im * o.re - self.re * o.im) / n)
    }
}
impl Neg for Cx {
    type Output = Cx;
    #[inline(always)]
    fn neg(self) -> Cx {
        cx(-self.re, -self.im)
    }
}

/// Komplexe Gammafunktion (Lanczos, g = 7, n = 9; Spiegelung für Re z < 0,5).
pub fn gamma(z: Cx) -> Cx {
    const G: f64 = 7.0;
    const P: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if z.re < 0.5 {
        // Γ(z) = π / (sin(πz) Γ(1−z))
        let pi = std::f64::consts::PI;
        let s = z.scale(pi).sin();
        return cx(pi, 0.0) / (s * gamma(ONE - z));
    }
    let z1 = z - ONE;
    let mut x = cx(P[0], 0.0);
    for (i, &p) in P.iter().enumerate().skip(1) {
        x += cx(p, 0.0) / (z1 + cx(i as f64, 0.0));
    }
    let t = z1 + cx(G + 0.5, 0.0);
    let sq = (2.0 * std::f64::consts::PI).sqrt();
    // t^(z1+0.5) e^-t
    let lt = t.ln();
    (lt * (z1 + cx(0.5, 0.0)) - t).exp() * x.scale(sq)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gamma_values() {
        let g = gamma(cx(5.0, 0.0));
        assert!((g.re - 24.0).abs() < 1e-9, "{g:?}");
        let h = gamma(cx(0.5, 0.0));
        assert!((h.re - std::f64::consts::PI.sqrt()).abs() < 1e-9);
        let m = gamma(cx(-0.5, 0.0));
        assert!((m.re + 2.0 * std::f64::consts::PI.sqrt()).abs() < 1e-8, "{m:?}");
    }
    #[test]
    fn sqrt_ok() {
        for z in [cx(1.0, 2.0), cx(-3.0, 0.5), cx(-1.0, -1.0)] {
            let s = z.sqrt();
            let b = s * s;
            assert!((b - z).abs() < 1e-12);
        }
    }
}
