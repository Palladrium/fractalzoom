//! Zahlentypen für die Formel-VM.
//!
//! - [`Cx`]: nur Werte (Screening, schnell).
//! - [`Jx`]: Wert + reelle 2×2-Jacobimatrix nach dem Pixel (Distanzschätzung auch für nicht-konforme
//!   Abbildungen mit Beträgen, Konjugation, Komponenten-Ausdrücken).
//! - [`Jet`]: holomorpher Taylor-Jet bis Ordnung 3 in z (f, f', f'', f''' für Nullstellenverfahren).

use crate::cx::*;

pub trait Num: Copy + Send + Sync + 'static {
    /// Werden Ableitungen gebraucht? (Konstante: der Compiler entfernt die Ableitungsrechnung bei `Cx`.)
    const DERIV: bool;
    fn k(c: Cx) -> Self;
    fn v(&self) -> Cx;
    fn add(self, o: Self) -> Self;
    fn sub(self, o: Self) -> Self;
    fn mul(self, o: Self) -> Self;
    fn div(self, o: Self) -> Self;
    fn neg(self) -> Self;
    /// Multiplikation in der Algebra mit u² = −s (s = 1: komplex, s = 0: dual, s = −1: split-komplex).
    fn muls(self, o: Self, s: f64) -> Self;
    /// `Re self + i·Re o`
    fn make(self, o: Self) -> Self;
    /// Holomorphe Funktion: Wert und Ableitungen 1..3 an der Stelle `self.v()`.
    fn hol(self, f: Cx, d1: Cx, d2: Cx, d3: Cx) -> Self;
    /// Nicht-holomorphe Abbildung mit Wert `out` und reeller Jacobimatrix `d` (zeilenweise).
    fn lin(self, out: Cx, d: [f64; 4]) -> Self;
    /// Ableitungsnorm (Jx: Frobenius/√2, sonst 0).
    fn jnorm(&self) -> f64 {
        0.0
    }
}

impl Num for Cx {
    const DERIV: bool = false;
    #[inline(always)]
    fn k(c: Cx) -> Self {
        c
    }
    #[inline(always)]
    fn v(&self) -> Cx {
        *self
    }
    #[inline(always)]
    fn add(self, o: Self) -> Self {
        self + o
    }
    #[inline(always)]
    fn sub(self, o: Self) -> Self {
        self - o
    }
    #[inline(always)]
    fn mul(self, o: Self) -> Self {
        self * o
    }
    #[inline(always)]
    fn div(self, o: Self) -> Self {
        self / o
    }
    #[inline(always)]
    fn neg(self) -> Self {
        -self
    }
    #[inline(always)]
    fn muls(self, o: Self, s: f64) -> Self {
        cx(self.re * o.re - s * self.im * o.im, self.re * o.im + self.im * o.re)
    }
    #[inline(always)]
    fn make(self, o: Self) -> Self {
        cx(self.re, o.re)
    }
    #[inline(always)]
    fn hol(self, f: Cx, _: Cx, _: Cx, _: Cx) -> Self {
        f
    }
    #[inline(always)]
    fn lin(self, out: Cx, _: [f64; 4]) -> Self {
        out
    }
}

/// Wert + Jacobimatrix `j = [∂x/∂p₁, ∂x/∂p₂, ∂y/∂p₁, ∂y/∂p₂]`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Jx {
    pub v: Cx,
    pub j: [f64; 4],
}

#[inline(always)]
fn mj(p: Cx, j: [f64; 4]) -> [f64; 4] {
    [p.re * j[0] - p.im * j[2], p.re * j[1] - p.im * j[3], p.im * j[0] + p.re * j[2], p.im * j[1] + p.re * j[3]]
}
#[inline(always)]
fn dj(d: [f64; 4], j: [f64; 4]) -> [f64; 4] {
    [d[0] * j[0] + d[1] * j[2], d[0] * j[1] + d[1] * j[3], d[2] * j[0] + d[3] * j[2], d[2] * j[1] + d[3] * j[3]]
}
#[inline(always)]
fn ja(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
#[inline(always)]
fn js(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

impl Num for Jx {
    const DERIV: bool = true;
    fn k(c: Cx) -> Self {
        Jx { v: c, j: [0.0; 4] }
    }
    fn v(&self) -> Cx {
        self.v
    }
    fn add(self, o: Self) -> Self {
        Jx { v: self.v + o.v, j: ja(self.j, o.j) }
    }
    fn sub(self, o: Self) -> Self {
        Jx { v: self.v - o.v, j: js(self.j, o.j) }
    }
    fn mul(self, o: Self) -> Self {
        Jx { v: self.v * o.v, j: ja(mj(o.v, self.j), mj(self.v, o.j)) }
    }
    fn div(self, o: Self) -> Self {
        let ib = o.v.recip();
        let q = self.v * ib;
        Jx { v: q, j: js(mj(ib, self.j), mj(q * ib, o.j)) }
    }
    fn neg(self) -> Self {
        Jx { v: -self.v, j: [-self.j[0], -self.j[1], -self.j[2], -self.j[3]] }
    }
    fn muls(self, o: Self, s: f64) -> Self {
        let (a, b) = (self.v, o.v);
        let da = [b.re, -s * b.im, b.im, b.re];
        let db = [a.re, -s * a.im, a.im, a.re];
        Jx { v: self.muls_v(o, s), j: ja(dj(da, self.j), dj(db, o.j)) }
    }
    fn make(self, o: Self) -> Self {
        Jx { v: cx(self.v.re, o.v.re), j: [self.j[0], self.j[1], o.j[0], o.j[1]] }
    }
    fn hol(self, f: Cx, d1: Cx, _: Cx, _: Cx) -> Self {
        Jx { v: f, j: mj(d1, self.j) }
    }
    fn lin(self, out: Cx, d: [f64; 4]) -> Self {
        Jx { v: out, j: dj(d, self.j) }
    }
    fn jnorm(&self) -> f64 {
        let j = self.j;
        ((j[0] * j[0] + j[1] * j[1] + j[2] * j[2] + j[3] * j[3]) * 0.5).sqrt()
    }
}

impl Jx {
    fn muls_v(self, o: Self, s: f64) -> Cx {
        let (a, b) = (self.v, o.v);
        cx(a.re * b.re - s * a.im * b.im, a.re * b.im + a.im * b.re)
    }
}

/// Taylor-Jet `f(z₀+h) ≈ t₀ + t₁h + t₂h² + t₃h³`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Jet {
    pub t: [Cx; 4],
}

impl Jet {
    pub fn var(z: Cx) -> Jet {
        Jet { t: [z, ONE, ZERO, ZERO] }
    }
    /// (f, f', f'', f''')
    pub fn derivs(&self) -> (Cx, Cx, Cx, Cx) {
        (self.t[0], self.t[1], self.t[2].scale(2.0), self.t[3].scale(6.0))
    }
}

impl Num for Jet {
    const DERIV: bool = true;
    fn k(c: Cx) -> Self {
        Jet { t: [c, ZERO, ZERO, ZERO] }
    }
    fn v(&self) -> Cx {
        self.t[0]
    }
    fn add(self, o: Self) -> Self {
        Jet { t: [self.t[0] + o.t[0], self.t[1] + o.t[1], self.t[2] + o.t[2], self.t[3] + o.t[3]] }
    }
    fn sub(self, o: Self) -> Self {
        Jet { t: [self.t[0] - o.t[0], self.t[1] - o.t[1], self.t[2] - o.t[2], self.t[3] - o.t[3]] }
    }
    fn mul(self, o: Self) -> Self {
        let (a, b) = (self.t, o.t);
        Jet {
            t: [
                a[0] * b[0],
                a[0] * b[1] + a[1] * b[0],
                a[0] * b[2] + a[1] * b[1] + a[2] * b[0],
                a[0] * b[3] + a[1] * b[2] + a[2] * b[1] + a[3] * b[0],
            ],
        }
    }
    fn div(self, o: Self) -> Self {
        let (a, b) = (self.t, o.t);
        let ib = b[0].recip();
        let q0 = a[0] * ib;
        let q1 = (a[1] - q0 * b[1]) * ib;
        let q2 = (a[2] - q0 * b[2] - q1 * b[1]) * ib;
        let q3 = (a[3] - q0 * b[3] - q1 * b[2] - q2 * b[1]) * ib;
        Jet { t: [q0, q1, q2, q3] }
    }
    fn neg(self) -> Self {
        Jet { t: [-self.t[0], -self.t[1], -self.t[2], -self.t[3]] }
    }
    fn muls(self, o: Self, s: f64) -> Self {
        if s == 1.0 {
            self.mul(o)
        } else {
            Jet::k(cx(self.t[0].re * o.t[0].re - s * self.t[0].im * o.t[0].im, self.t[0].re * o.t[0].im + self.t[0].im * o.t[0].re))
        }
    }
    fn make(self, o: Self) -> Self {
        Jet::k(cx(self.t[0].re, o.t[0].re))
    }
    fn hol(self, f: Cx, d1: Cx, d2: Cx, d3: Cx) -> Self {
        let g = self.t;
        let g1s = g[1] * g[1];
        Jet {
            t: [
                f,
                d1 * g[1],
                d1 * g[2] + (d2 * g1s).scale(0.5),
                d1 * g[3] + d2 * g[1] * g[2] + (d3 * g1s * g[1]).scale(1.0 / 6.0),
            ],
        }
    }
    fn lin(self, out: Cx, _: [f64; 4]) -> Self {
        Jet::k(out)
    }
}
