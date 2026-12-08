//! Drehwinkel φ der Betrags- und Tricorn-Formeln (P4-C4, Formel-Labor §5.7/§6.6 „gedrehte
//! Faltung“): `z' = e^{iφ}·F(z) + c` mit dem quadratischen bzw. kubischen Teil `F` der Formel.
//!
//! Herleitung: `docs/herleitung/k9-lyapunov-labor.md` §5.
//!
//! - `φ = params[0]` in Grad; **φ = 0 ist die bisherige Formel** und läuft unverändert über die
//!   vorhandenen Wege (Standard-Weg, Deep-Weg K2 mit BLA) – bitgleich.
//! - φ ≠ 0: Standard-Weg über [`std_pixel`] (CPU) bzw. eine Verzweigung im GPU-Standardkernel;
//!   Deep-Weg über den Referenzsatz mit Phasen-Spuren (`crate::hp_labor`, eine Phase) und die
//!   Pixelschleife `render::delta_hybrid` mit `δz' = e^{iφ}·ΔF(Z, δz) + δc` (ΔF = vorhandene
//!   Delta-Formel ohne `δc`, `render::delta`). Rebasing auf den Orbit von 0 (Faltpunkt beider
//!   Achsen) wie im K2-Weg. Noch ohne BLA (Herleitung §5: Sprungfaktor `a ← e^{iφ}·a`).
//! - Beim Tricorn ist die Drehung eine Konjugation (`w = e^{−iφ/3}z`): Das Bild dreht sich nur um
//!   `−φ/3` (Tricorn 3: `−φ/4`). Der Regler steht trotzdem an allen 11 Formeln (Wunsch des Nutzers).

// `!(a <= b)` ist Absicht: NaN und ±inf gelten als entkommen.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use fz_num::Cx;
use fz_num::fixed::Fixed;
use fz_num::{CFixed, Elem};

use crate::formula::FormulaId;
use crate::location::Location;
use crate::render::{interior_px, sat_u32, smooth_frac};
use crate::types::{RawPixel, flags};

/// Hat die Formel den Regler „Drehwinkel φ“ (`params[0]`, Grad)?
pub fn formula_has_rotation(f: FormulaId) -> bool {
    use FormulaId::*;
    matches!(
        f,
        Tricorn
            | Tricorn3
            | BurningShip
            | BurningShip3
            | Celtic
            | Buffalo
            | PerpendicularMandelbrot
            | PerpendicularBurningShip
            | Heart
            | CelticMandelbar
            | PerpendicularCeltic
    )
}

/// Ist eine Drehung φ ≠ 0 aktiv?
pub fn active_params(f: FormulaId, params: &[f64; 4]) -> bool {
    formula_has_rotation(f) && params[0] != 0.0 && params[0].is_finite()
}

/// Wie [`active_params`] für einen Ort.
pub fn active(loc: &Location) -> bool {
    active_params(loc.formula, &loc.params)
}

/// `e^{iφ}` als f64-Paar (Definition der Drehung für alle Wege; Hochpräzision rechnet mit genau
/// diesen f64-Werten).
pub fn rot64(params: &[f64; 4]) -> Cx<f64> {
    let (s, c) = params[0].to_radians().sin_cos();
    Cx::new(c, s)
}

/// Vorzeichenregel der quadratischen Formeln: (Betrag von x² − y², Betrag x, Betrag y, Minus im
/// Imaginärteil) – wie `formeln.md` §2.2.
fn quad_rule(f: FormulaId) -> Option<(bool, bool, bool, bool)> {
    use FormulaId::*;
    Some(match f {
        Tricorn => (false, false, false, true),
        BurningShip => (false, true, true, true),
        Celtic => (true, false, false, false),
        Buffalo => (true, true, true, true),
        PerpendicularMandelbrot => (false, true, false, true),
        PerpendicularBurningShip => (false, false, true, true),
        Heart => (false, true, false, false),
        CelticMandelbar => (true, false, false, true),
        PerpendicularCeltic => (true, true, false, true),
        _ => return None,
    })
}

/// Faltung `F(z)` in f64 (ohne `+ c`).
pub fn fold64(f: FormulaId, z: Cx<f64>) -> Cx<f64> {
    let (x, y) = (z.re, z.im);
    if let Some((abs_re, ax, ay, minus)) = quad_rule(f) {
        let re = x * x - y * y;
        let re = if abs_re { re.abs() } else { re };
        let a = if ax { x.abs() } else { x };
        let b = if ay { y.abs() } else { y };
        let im = 2.0 * a * b;
        return Cx::new(re, if minus { -im } else { im });
    }
    match f {
        FormulaId::Tricorn3 => Cx::new(x * x * x - 3.0 * x * y * y, -(3.0 * x * x * y - y * y * y)),
        FormulaId::BurningShip3 => {
            let (ax, ay) = (x.abs(), y.abs());
            Cx::new(ax * ax * ax - 3.0 * ax * y * y, -(3.0 * x * x * ay - ay * ay * ay))
        }
        other => unreachable!("rotfold: {other:?}"),
    }
}

/// Faltung `F(z)` im Festkomma.
pub fn fold_hp(e: &mut Elem, f: FormulaId, z: &CFixed) -> CFixed {
    let (x, y) = (&z.re, &z.im);
    let x2 = e.sqr(x);
    let y2 = e.sqr(y);
    if let Some((abs_re, ax, ay, minus)) = quad_rule(f) {
        let mut re = x2.sub(&y2);
        if abs_re {
            re.make_abs();
        }
        let mut a = x.clone();
        let mut b = y.clone();
        if ax {
            a.make_abs();
        }
        if ay {
            b.make_abs();
        }
        let mut im = e.mul(&a, &b);
        im.shl1();
        if minus {
            im.negate();
        }
        return CFixed::new(re, im);
    }
    // kubisch: (x(x² − 3y²), −y(3x² − y²)) mit Beträgen (Burning Ship 3)
    let mut a = x.clone();
    let mut b = y.clone();
    if f == FormulaId::BurningShip3 {
        a.make_abs();
        b.make_abs();
    }
    let mut y3 = y2.clone();
    y3.mul_small(3);
    let mut x3 = x2.clone();
    x3.mul_small(3);
    let re = e.mul(&a, &x2.sub(&y3));
    let mut im = e.mul(&b, &x3.sub(&y2));
    im.negate();
    CFixed::new(re, im)
}

/// `e^{iφ}` im Festkomma (aus den f64-Werten von [`rot64`]).
pub fn rot_hp(params: &[f64; 4], frac: usize) -> (Fixed, Fixed) {
    let r = rot64(params);
    (Fixed::from_f64(r.re, frac), Fixed::from_f64(r.im, frac))
}

/// `(a + ib)·(c + id)` mit reellem Festkomma-Paar `rot`.
pub fn rotate_hp(e: &mut Elem, rot: &(Fixed, Fixed), z: &CFixed) -> CFixed {
    let re = e.mul(&z.re, &rot.0).sub(&e.mul(&z.im, &rot.1));
    let im = e.mul(&z.re, &rot.1).add(&e.mul(&z.im, &rot.0));
    CFixed::new(re, im)
}

/// Ein Pixel des Standard-Wegs (f64) mit Drehung: Parameterebene `z₀ = 0, c = p`, Julia `z₀ = p`.
#[allow(clippy::too_many_arguments)]
pub fn std_pixel(f: FormulaId, p: Cx<f64>, julia: Option<Cx<f64>>, params: &[f64; 4], max_iter: u64, bailout: f64, degree: f64, steps: &mut u64) -> RawPixel {
    let rot = rot64(params);
    let (mut z, c) = match julia {
        Some(k) => (p, k),
        None => (Cx::zero(), p),
    };
    let (r2, ln_r) = (bailout * bailout, bailout.ln());
    let mut n = 0u64;
    loop {
        let q = z.norm();
        if !(q <= r2) {
            *steps += n;
            return RawPixel { n: sat_u32(n), frac: smooth_frac(q, ln_r, degree), de: 0.0, flags: flags::ESCAPED };
        }
        if n >= max_iter {
            *steps += n;
            return interior_px(max_iter);
        }
        z = rot * fold64(f, z) + c;
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_matches_direct_step_and_hp() {
        let frac = 3;
        let mut e = Elem::new(frac);
        let c = Cx::new(0.11, -0.27);
        for f in FormulaId::all().filter(|f| formula_has_rotation(*f)) {
            for z in [Cx::new(0.7, 0.4), Cx::new(-1.3, 0.2), Cx::new(0.1, -0.6), Cx::new(-0.4, -0.9)] {
                let want = crate::render::standard::direct_step(f, z, c);
                let got = fold64(f, z) + c;
                assert!((got - want).abs() < 1e-15, "{f:?} {z:?}");
                let h = fold_hp(&mut e, f, &CFixed::from_f64(z.re, z.im, frac));
                let (a, b) = h.to_f64();
                assert!((a - fold64(f, z).re).abs() + (b - fold64(f, z).im).abs() < 1e-14, "{f:?} hp");
            }
        }
    }
}
