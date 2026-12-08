//! Delta-Formeln der Deep-Formeln (`docs/spec/formeln.md` §2.2): `δz' = Delta(Z, δz, δc)`.
//! Generisch über den Zahlentyp (`f64` oder `FloatExp`), statisch je Formel instanziiert.
//!
//! Schreibweise: Referenz `Z = X + iY`, Abweichung `δz = x + iy`, `δc = a + ib`.
//! Jede Differenz ist als „kleines Delta × beschränkter Faktor“ geschrieben (keine Auslöschung);
//! volle Beträge wie `|X + x|` dürfen in niedriger Genauigkeit stehen.
//! Herleitung der Betragsformeln: `docs/herleitung/betragsformeln.md`.

use fz_num::Cx;
use fz_num::floatexp::{Real, diffabs};

pub(crate) trait Delta: Copy + Send + Sync + 'static {
    /// Potenzformel mit Distanzschätzung und BLA (Mandelbrot, Multibrot): Grad, sonst 0.
    const POWER: i32;
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T>;
    /// f'(z) = d·z^{d−1} für die Ableitung nach c (nur `POWER > 0`).
    #[inline(always)]
    fn deriv<T: Real>(z: Cx<T>) -> Cx<T> {
        let mut p = z;
        for _ in 2..Self::POWER {
            p = p * z;
        }
        p.scale(Self::POWER as f64)
    }
}

/// Realteil `(2X + x)x − (2Y + y)y` = Differenz von `x² − y²`.
#[inline(always)]
fn dre_sq<T: Real>(z: Cx<T>, d: Cx<T>) -> T {
    (z.re.mul2() + d.re) * d.re - (z.im.mul2() + d.im) * d.im
}

/// `Xy + xY + xy` = Differenz von `xy`.
#[inline(always)]
fn dxy<T: Real>(z: Cx<T>, d: Cx<T>) -> T {
    z.re * d.im + d.re * (z.im + d.im)
}

/// Horner-Form von `Σ_{k=1..n} C(n,k)·Z^{n−k}·δz^k` für n = 3.
#[inline(always)]
fn cube_delta<T: Real>(z: Cx<T>, d: Cx<T>) -> Cx<T> {
    let z2 = z.sqr();
    d * (z2.scale(3.0) + d * (z.scale(3.0) + d))
}

#[derive(Clone, Copy)]
pub(crate) struct Mandelbrot;
impl Delta for Mandelbrot {
    const POWER: i32 = 2;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        (z.mul2() + d) * d + c
    }
    #[inline(always)]
    fn deriv<T: Real>(z: Cx<T>) -> Cx<T> {
        z.mul2()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Multibrot3;
impl Delta for Multibrot3 {
    const POWER: i32 = 3;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        cube_delta(z, d) + c
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Multibrot4;
impl Delta for Multibrot4 {
    const POWER: i32 = 4;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        let z2 = z.sqr();
        let z3 = z2 * z;
        d * (z3.scale(4.0) + d * (z2.scale(6.0) + d * (z.scale(4.0) + d))) + c
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Multibrot5;
impl Delta for Multibrot5 {
    const POWER: i32 = 5;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        let z2 = z.sqr();
        let z3 = z2 * z;
        let z4 = z2.sqr();
        d * (z4.scale(5.0) + d * (z3.scale(10.0) + d * (z2.scale(10.0) + d * (z.scale(5.0) + d)))) + c
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Tricorn;
impl Delta for Tricorn {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        ((z.mul2() + d) * d).conj() + c
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Tricorn3;
impl Delta for Tricorn3 {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        cube_delta(z, d).conj() + c
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BurningShip;
impl Delta for BurningShip {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        let re = dre_sq(z, d) + c.re;
        let im = -diffabs(z.re * z.im, dxy(z, d)).mul2() + c.im;
        Cx::new(re, im)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BurningShip3;
impl Delta for BurningShip3 {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        let (xx, yy) = (z.re, z.im);
        let (x, y) = (d.re, d.im);
        let p = (xx + x).abs();
        let ax = xx.abs();
        let dax = diffabs(xx, x);
        let q = (yy + y).abs();
        let ay = yy.abs();
        let day = diffabs(yy, y);
        let re = dax * (p * p + p * ax + ax * ax) - (p * ((yy.mul2() + y) * y) + dax * (yy * yy)).scale(3.0) + c.re;
        let im = -(((xx.mul2() + x) * x * q + xx * xx * day).scale(3.0) - day * (q * q + q * ay + ay * ay)) + c.im;
        Cx::new(re, im)
    }
}

/// Celtic-Realteil: `diffabs(X² − Y², Differenz von x² − y²)`.
#[inline(always)]
fn celtic_re<T: Real>(z: Cx<T>, d: Cx<T>) -> T {
    diffabs(z.re * z.re - z.im * z.im, dre_sq(z, d))
}

#[derive(Clone, Copy)]
pub(crate) struct Celtic;
impl Delta for Celtic {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        Cx::new(celtic_re(z, d) + c.re, dxy(z, d).mul2() + c.im)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Buffalo;
impl Delta for Buffalo {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        Cx::new(celtic_re(z, d) + c.re, -diffabs(z.re * z.im, dxy(z, d)).mul2() + c.im)
    }
}

/// Differenz von `|x|·y`: `|X + x|·y + diffabs(X, x)·Y`.
#[inline(always)]
fn d_absx_y<T: Real>(z: Cx<T>, d: Cx<T>) -> T {
    (z.re + d.re).abs() * d.im + diffabs(z.re, d.re) * z.im
}

#[derive(Clone, Copy)]
pub(crate) struct PerpendicularMandelbrot;
impl Delta for PerpendicularMandelbrot {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        Cx::new(dre_sq(z, d) + c.re, -d_absx_y(z, d).mul2() + c.im)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PerpendicularBurningShip;
impl Delta for PerpendicularBurningShip {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        // Differenz von x·|y|: (X + x)·diffabs(Y, y) + x·|Y|
        let t = (z.re + d.re) * diffabs(z.im, d.im) + d.re * z.im.abs();
        Cx::new(dre_sq(z, d) + c.re, -t.mul2() + c.im)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Heart;
impl Delta for Heart {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        Cx::new(dre_sq(z, d) + c.re, d_absx_y(z, d).mul2() + c.im)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CelticMandelbar;
impl Delta for CelticMandelbar {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        Cx::new(celtic_re(z, d) + c.re, -dxy(z, d).mul2() + c.im)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PerpendicularCeltic;
impl Delta for PerpendicularCeltic {
    const POWER: i32 = 0;
    #[inline(always)]
    fn step<T: Real>(z: Cx<T>, d: Cx<T>, c: Cx<T>) -> Cx<T> {
        Cx::new(celtic_re(z, d) + c.re, -d_absx_y(z, d).mul2() + c.im)
    }
}

/// Ruft `$body` mit dem Delta-Typ der Formel als `$t` auf.
macro_rules! with_delta {
    ($formula:expr, $t:ident => $body:expr) => {{
        use crate::formula::FormulaId as F;
        use crate::render::delta::*;
        match $formula {
            F::Mandelbrot => {
                type $t = Mandelbrot;
                $body
            }
            F::Multibrot3 => {
                type $t = Multibrot3;
                $body
            }
            F::Multibrot4 => {
                type $t = Multibrot4;
                $body
            }
            F::Multibrot5 => {
                type $t = Multibrot5;
                $body
            }
            F::Tricorn => {
                type $t = Tricorn;
                $body
            }
            F::Tricorn3 => {
                type $t = Tricorn3;
                $body
            }
            F::BurningShip => {
                type $t = BurningShip;
                $body
            }
            F::BurningShip3 => {
                type $t = BurningShip3;
                $body
            }
            F::Celtic => {
                type $t = Celtic;
                $body
            }
            F::Buffalo => {
                type $t = Buffalo;
                $body
            }
            F::PerpendicularMandelbrot => {
                type $t = PerpendicularMandelbrot;
                $body
            }
            F::PerpendicularBurningShip => {
                type $t = PerpendicularBurningShip;
                $body
            }
            F::Heart => {
                type $t = Heart;
                $body
            }
            F::CelticMandelbar => {
                type $t = CelticMandelbar;
                $body
            }
            F::PerpendicularCeltic => {
                type $t = PerpendicularCeltic;
                $body
            }
            other => panic!("{other:?} ist keine Deep-Formel"),
        }
    }};
}
pub(crate) use with_delta;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::FormulaId;
    use crate::render::standard::direct_step;

    /// δz' muss gleich f(Z + δz) − f(Z) sein (geprüft in f64 mit nicht zu kleinen Deltas, an
    /// Punkten ohne Vorzeichenwechsel und mit Vorzeichenwechseln).
    #[test]
    fn delta_equals_difference_of_direct_steps() {
        let pts = [
            (Cx::new(0.3, -0.7), Cx::new(1e-3, 2e-3)),
            (Cx::new(-0.2, 0.4), Cx::new(0.5, -0.9)), // signs flip
            (Cx::new(1e-4, -2e-4), Cx::new(-3e-4, 5e-4)),
            (Cx::new(0.7, 0.7), Cx::new(-1e-3, 1e-3)),
            (Cx::new(-1.1, 0.3), Cx::new(0.0, 0.0)),
        ];
        let c = Cx::new(-0.4, 0.25);
        let dc = Cx::new(1e-3, -2e-3);
        for f in FormulaId::all().filter(|f| crate::hp::family(*f).is_some()) {
            for &(z, d) in &pts {
                let want = direct_step(f, z + d, c + dc) - direct_step(f, z, c);
                let got = with_delta!(f, D => D::step(z, d, dc));
                let err = (got - want).abs();
                assert!(err < 1e-12 * (1.0 + want.abs()), "{f:?} z={z:?} d={d:?}: {got:?} vs {want:?}");
            }
        }
    }
}
