//! Delta-Formeln der rationalen Klassen K4 (Newton, Halley) und K5 (Nova, Magnet I/II)
//! (P4 Welle C, WP4b): `δ' = f(Z + δ, C + δc) − f(Z, C)` ohne Auslöschung, generisch über den
//! Zahlentyp (`f64` oder `FloatExp`), dazu direkte Schritte, Ableitungen (Detektor) und Ausgänge.
//!
//! Herleitung: `docs/herleitung/k4k5-rational.md` §2 (Plan `tiefzoom-alle-formeln.md` §2.1, §2.2,
//! §4.3, §4.4). Schreibweise: Referenz `Z` (mit Hilfswerten `aux` aus dem Bignum, siehe
//! `crate::hpstep`), Pixel `z = Z + δ`, Parameter `c = C + δc`.
//!
//! - **Newton zᵈ − 1** (Partialbrüche): `N = ((d−1)/d)z + (1/d)z^{−(d−1)}`,
//!   `Δ = ((d−1)/d)δ − (1/d)·δ·S/(Z^{d−1}z^{d−1})`, `S = Σ_{i=0}^{d−2} zⁱZ^{d−2−i}`.
//! - **Newton z³ − 2z + 2:** `Δ = (2/3)δ + δ·[6(z+Z) − 4Zz − 8/3]/[(3z²−2)·Q]`, `Q = 3Z² − 2` (Hilfswert).
//! - **Newton z⁸ + 15z⁴ − 16:** Kreuzmultiplikation `Δ = δ − (Δp·P' − P·Δp')/(P'·p')` mit `P`, `P'`
//!   aus dem Bignum.
//! - **Halley z³ − 1:** `H = z/2 + (3/2)·z/(2z³+1)`, `Δ = δ/2 + (3/2)·δ[1 − 2zZ(z+Z)]/(D·D_r)`.
//! - **Nova** (Taylor-Rest-Form): `Δ = g'(Z)δ + (R/3)δ²(3Z + 2δ)/(Z³z²) + δc`, `g'(Z)` aus dem Bignum.
//! - **Magnet I/II:** `Δg·D·D_r = δ·W + … − δc·E·(Z−1)^k`, `Δf = Δg·(2G + Δg)` mit `G`, `W = N'D − ND'`,
//!   `D_r`, `Z − 1` aus dem Bignum.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen bzw. ungültig).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use fz_num::Cx;
use fz_num::floatexp::Real;

use crate::formula::FormulaId;
use crate::render::{sat_u32, smooth_frac};
use crate::types::{RawPixel, flags};

use super::pixel_generic::GenFormula;

#[inline(always)]
fn k<T: Real>(re: f64, im: f64) -> Cx<T> {
    Cx::new(T::from_f64(re), T::from_f64(im))
}

#[inline(always)]
fn kc<T: Real>(c: Cx<f64>) -> Cx<T> {
    Cx::new(T::from_f64(c.re), T::from_f64(c.im))
}

/// Konvergenz-Toleranz der konvergenten Formeln (`formeln.md` §1.3, f64).
pub const EPS_CONV: f64 = 1e-9;

/// Glättung der konvergenten Formeln: `frac = 1 − clamp(log2(ln d / ln ε), 0, 1)`.
#[inline]
pub fn conv_frac(d: f64, eps: f64) -> f32 {
    let f = 1.0 - (d.ln() / eps.ln()).log2().clamp(0.0, 1.0);
    if f.is_finite() { f as f32 } else { 0.0 }
}

/// Wurzeln der Newton/Halley-Formeln in der Reihenfolge der Spezifikation (Wurzelindex,
/// `formeln.md` §3); leer für Formeln ohne Wurzelliste.
pub fn roots_f64(f: FormulaId) -> Vec<(f64, f64)> {
    let s3 = 0.866_025_403_784_438_6;
    match f {
        FormulaId::Newton3 | FormulaId::Halley3 => vec![(1.0, 0.0), (-0.5, s3), (-0.5, -s3)],
        FormulaId::Newton4 => vec![(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)],
        FormulaId::Newton5 => (0..5)
            .map(|k| {
                let a = 2.0 * std::f64::consts::PI * k as f64 / 5.0;
                (a.cos(), a.sin())
            })
            .collect(),
        FormulaId::NewtonCycle => vec![
            (-1.769_292_354_238_631, 0.0),
            (0.884_646_177_119_316, 0.589_742_805_022_206),
            (0.884_646_177_119_316, -0.589_742_805_022_206),
        ],
        FormulaId::Newton8 => {
            let s = std::f64::consts::SQRT_2;
            vec![(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (s, s), (-s, s), (-s, -s), (s, -s)]
        }
        _ => Vec::new(),
    }
}

#[inline]
fn nearest(z: Cx<f64>, roots: &[(f64, f64)]) -> u32 {
    let mut best = (f64::INFINITY, 0u32);
    for (i, r) in roots.iter().enumerate() {
        let d = (z.re - r.0).powi(2) + (z.im - r.1).powi(2);
        if d < best.0 {
            best = (d, i as u32);
        }
    }
    best.1
}

/// Ausgang der konvergenten Formeln nach dem Schritt (`formeln.md` §1.3): `d < ε` → CONVERGED,
/// sonst Flucht bei `|z| > esc` oder nicht endlich.
#[inline]
fn convergent_exit(z: Cx<f64>, d: f64, n: u64, esc: f64, root: u32) -> Option<RawPixel> {
    if d < EPS_CONV {
        let k = root.min(255);
        return Some(RawPixel { n: sat_u32(n), frac: conv_frac(d, EPS_CONV), de: 0.0, flags: flags::CONVERGED | (k << flags::ROOT_SHIFT) });
    }
    if !(z.re.is_finite() && z.im.is_finite()) || !(z.norm() <= esc * esc) {
        return Some(RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED });
    }
    None
}

// ---- K4 -----------------------------------------------------------------------------------------

/// Newton für zᵈ − 1 (d = 3, 4, 5).
#[derive(Clone, Copy)]
pub(crate) struct NewtonPow {
    pub d: u32,
}

impl GenFormula for NewtonPow {
    #[inline(always)]
    fn delta<T: Real>(&self, z: Cx<T>, _aux: &[Cx<T>], d: Cx<T>, _dc: Cx<T>) -> Cx<T> {
        let zz = z + d;
        let dd = self.d as f64;
        // S = Σ zⁱ Z^{d−2−i}, Z^{d−1}, z^{d−1}
        let (s, zp, wp) = match self.d {
            3 => (zz + z, z.sqr(), zz.sqr()),
            4 => (zz.sqr() + zz * z + z.sqr(), z.sqr() * z, zz.sqr() * zz),
            _ => ((zz + z) * (zz.sqr() + z.sqr()), z.sqr().sqr(), zz.sqr().sqr()),
        };
        d.scale((dd - 1.0) / dd) - (d * s / (zp * wp)).scale(1.0 / dd)
    }
    fn direct(&self, z: Cx<f64>, _c: Cx<f64>) -> Option<Cx<f64>> {
        if z.re == 0.0 && z.im == 0.0 {
            return None;
        }
        let iz = Cx::one() / z;
        let mut p = iz;
        for _ in 2..self.d {
            p = p * iz;
        }
        let dd = self.d as f64;
        Some(z.scale((dd - 1.0) / dd) + p.scale(1.0 / dd))
    }
    fn deriv(&self, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let dd = self.d as f64;
        let mut p = Cx::one() / z;
        let iz = p;
        for _ in 1..self.d {
            p = p * iz;
        }
        ((Cx::one() - p).scale((dd - 1.0) / dd), Cx::zero())
    }
    fn exit_after(&self, z: Cx<f64>, d: f64, n: u64) -> Option<RawPixel> {
        let roots = match self.d {
            3 => roots_f64(FormulaId::Newton3),
            4 => roots_f64(FormulaId::Newton4),
            _ => roots_f64(FormulaId::Newton5),
        };
        if d < EPS_CONV {
            return convergent_exit(z, d, n, 1e10, nearest(z, &roots));
        }
        convergent_exit(z, d, n, 1e10, 0)
    }
}

/// Newton für z³ − 2z + 2 (Hilfswert `Q = 3Z² − 2`).
#[derive(Clone, Copy)]
pub(crate) struct NewtonCycle;

impl GenFormula for NewtonCycle {
    #[inline(always)]
    fn delta<T: Real>(&self, z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, _dc: Cx<T>) -> Cx<T> {
        let zz = z + d;
        let q = aux[0];
        let qz = q + (z.mul2() + d) * d.scale(3.0);
        let num = (zz + z).scale(6.0) - (z * zz).scale(4.0) - k(8.0 / 3.0, 0.0);
        d.scale(2.0 / 3.0) + d * num / (qz * q)
    }
    fn direct(&self, z: Cx<f64>, _c: Cx<f64>) -> Option<Cx<f64>> {
        let den = z.sqr().scale(3.0) - Cx::new(2.0, 0.0);
        if den.re == 0.0 && den.im == 0.0 {
            return None;
        }
        Some(z - (z.sqr() * z - z.scale(2.0) + Cx::new(2.0, 0.0)) / den)
    }
    fn deriv(&self, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let p = z.sqr() * z - z.scale(2.0) + Cx::new(2.0, 0.0);
        let dp = z.sqr().scale(3.0) - Cx::new(2.0, 0.0);
        (p * z.scale(6.0) / dp.sqr(), Cx::zero())
    }
    fn exit_after(&self, z: Cx<f64>, d: f64, n: u64) -> Option<RawPixel> {
        convergent_exit(z, d, n, 1e10, nearest(z, &roots_f64(FormulaId::NewtonCycle)))
    }
    fn captured(&self, z: Cx<f64>) -> bool {
        // 2-Zyklus 0 ↔ 1 (superanziehend)
        z.norm() < 0.0025 || (z - Cx::one()).norm() < 0.0025
    }
}

/// Newton für z⁸ + 15z⁴ − 16 (Hilfswerte `P = p(Z)`, `P' = p'(Z)`).
#[derive(Clone, Copy)]
pub(crate) struct Newton8;

impl GenFormula for Newton8 {
    #[inline(always)]
    fn delta<T: Real>(&self, z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, _dc: Cx<T>) -> Cx<T> {
        let zz = z + d;
        let (p, dp) = (aux[0], aux[1]);
        let z2 = z.sqr();
        let w2 = zz.sqr();
        let z4 = z2.sqr();
        let w4 = w2.sqr();
        // Δp = δ(z + Z)(z² + Z²)(z⁴ + Z⁴ + 15)
        let delta_p = d * (zz + z) * (w2 + z2) * (w4 + z4 + k(15.0, 0.0));
        // Δp' = δ[8·Σ_{i=0}^{6} zⁱZ^{6−i} + 60(z² + zZ + Z²)]; Summe nach Horner in z:
        // S_k = Z^k + z·S_{k−1}, S_0 = 1
        let zpow = [z, z2, z2 * z, z4, z4 * z, z4 * z2];
        let mut s6 = Cx::<T>::one();
        for zk in zpow {
            s6 = zk + zz * s6;
        }
        let delta_dp = d * (s6.scale(8.0) + (w2 + zz * z + z2).scale(60.0));
        let dpz = dp + delta_dp;
        d - (delta_p * dp - p * delta_dp) / (dp * dpz)
    }
    fn direct(&self, z: Cx<f64>, _c: Cx<f64>) -> Option<Cx<f64>> {
        let z3 = z.sqr() * z;
        let z4 = z3 * z;
        let d = (z4 * z3).scale(8.0) + z3.scale(60.0);
        if d.re == 0.0 && d.im == 0.0 {
            return None;
        }
        Some(z - (z4.sqr() + z4.scale(15.0) - Cx::new(16.0, 0.0)) / d)
    }
    fn deriv(&self, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let z2 = z.sqr();
        let z3 = z2 * z;
        let z4 = z2.sqr();
        let p = z4.sqr() + z4.scale(15.0) - Cx::new(16.0, 0.0);
        let dp = (z4 * z3).scale(8.0) + z3.scale(60.0);
        let ddp = (z4 * z2).scale(56.0) + z2.scale(180.0);
        (p * ddp / dp.sqr(), Cx::zero())
    }
    fn exit_after(&self, z: Cx<f64>, d: f64, n: u64) -> Option<RawPixel> {
        convergent_exit(z, d, n, 1e10, nearest(z, &roots_f64(FormulaId::Newton8)))
    }
}

/// Halley für z³ − 1 (Hilfswert `D_r = 2Z³ + 1`).
#[derive(Clone, Copy)]
pub(crate) struct Halley3;

impl GenFormula for Halley3 {
    #[inline(always)]
    fn delta<T: Real>(&self, z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, _dc: Cx<T>) -> Cx<T> {
        let zz = z + d;
        let dr = aux[0];
        let dz = dr + d.mul2() * (zz.sqr() + zz * z + z.sqr());
        let num = Cx::one() - (zz * z).mul2() * (zz + z);
        d.scale(0.5) + (d * num / (dz * dr)).scale(1.5)
    }
    fn direct(&self, z: Cx<f64>, _c: Cx<f64>) -> Option<Cx<f64>> {
        let z3 = z.sqr() * z;
        let d = z3.scale(2.0) + Cx::one();
        if d.re == 0.0 && d.im == 0.0 {
            return None;
        }
        Some(z * (z3 + Cx::new(2.0, 0.0)) / d)
    }
    fn deriv(&self, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let z3 = z.sqr() * z;
        let a = z3 - Cx::one();
        let b = z3.scale(2.0) + Cx::one();
        ((a * a).scale(2.0) / b.sqr(), Cx::zero())
    }
    fn exit_after(&self, z: Cx<f64>, d: f64, n: u64) -> Option<RawPixel> {
        convergent_exit(z, d, n, 1e10, nearest(z, &roots_f64(FormulaId::Halley3)))
    }
}

// ---- K5 -----------------------------------------------------------------------------------------

/// Nova `z' = z − R(z³ − 1)/(3z²) + c` (Hilfswert `g'(Z)`).
#[derive(Clone, Copy)]
pub(crate) struct Nova {
    pub r: Cx<f64>,
}

impl GenFormula for Nova {
    #[inline(always)]
    fn delta<T: Real>(&self, z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T> {
        let zz = z + d;
        let r3: Cx<T> = kc(self.r.scale(1.0 / 3.0));
        let rest = r3 * d.sqr() * (z.scale(3.0) + d.mul2()) / (z.sqr() * z * zz.sqr());
        aux[0] * d + rest + dc
    }
    fn direct(&self, z: Cx<f64>, c: Cx<f64>) -> Option<Cx<f64>> {
        if z.re == 0.0 && z.im == 0.0 {
            return None;
        }
        let iz = Cx::one() / z;
        Some(z - self.r * (z - iz.sqr()).scale(1.0 / 3.0) + c)
    }
    fn deriv(&self, z: Cx<f64>, _c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let iz = Cx::one() / z;
        (Cx::one() - self.r.scale(1.0 / 3.0) - self.r.scale(2.0 / 3.0) * iz * iz.sqr(), Cx::one())
    }
    fn exit_after(&self, z: Cx<f64>, d: f64, n: u64) -> Option<RawPixel> {
        convergent_exit(z, d, n, 1e6, 0)
    }
}

/// Magnet I (`cubic = false`) bzw. II: `f = g²`, Hilfswerte `[G, W, D_r, Z − 1]` (Magnet II dazu
/// `Z − G`); `c_ref` = `C`.
#[derive(Clone, Copy)]
pub(crate) struct Magnet {
    pub cubic: bool,
    pub c_ref: Cx<f64>,
}

/// `(N, D, N', D', ∂N/∂c = ∂D/∂c)` einer Magnet-Formel.
type MagnetParts = (Cx<f64>, Cx<f64>, Cx<f64>, Cx<f64>, Cx<f64>);

impl Magnet {
    #[inline]
    fn nd(&self, z: Cx<f64>, c: Cx<f64>) -> MagnetParts {
        let one = Cx::one();
        let two = Cx::new(2.0, 0.0);
        if self.cubic {
            let c1 = c - one;
            let c2 = c - two;
            let n = z.sqr() * z + (c1 * z).scale(3.0) + c1 * c2;
            let d = z.sqr().scale(3.0) + (c2 * z).scale(3.0) + c1 * c2 + one;
            let dn = z.sqr().scale(3.0) + c1.scale(3.0);
            let dd = z.scale(6.0) + c2.scale(3.0);
            // ∂N/∂c = ∂D/∂c = 3z + 2c − 3
            (n, d, dn, dd, z.scale(3.0) + c.scale(2.0) - Cx::new(3.0, 0.0))
        } else {
            (z.sqr() + c - one, z.scale(2.0) + c - two, z.scale(2.0), two, one)
        }
    }
}

impl GenFormula for Magnet {
    #[inline(always)]
    fn delta<T: Real>(&self, z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T> {
        let (g, w, dr, zm1) = (aux[0], aux[1], aux[2], aux[3]);
        let c: Cx<T> = kc(self.c_ref);
        let (num, dz) = if self.cubic {
            let zz = z + d;
            // E = 3z + c + C − 3 (volle Werte)
            let e = zz.scale(3.0) + c.mul2() + dc - k(3.0, 0.0);
            // δ²-Koeffizient 3·D_r·(Z − G) mit Z − G aus dem Bignum (verschwindet bei 1 − C)
            let num = d * w + d.sqr() * dr * aux[4].scale(3.0) + d.sqr() * d * dr - dc * e * zm1.sqr() * zm1;
            let dz = dr + d * (z.scale(6.0) + (c - k(2.0, 0.0)).scale(3.0)) + d.sqr().scale(3.0) + dc * e;
            (num, dz)
        } else {
            (d * w + d.sqr() * dr - dc * zm1.sqr(), dr + d.mul2() + dc)
        };
        let dg = num / (dz * dr);
        dg * (g.mul2() + dg)
    }
    fn direct(&self, z: Cx<f64>, c: Cx<f64>) -> Option<Cx<f64>> {
        let (n, d, ..) = self.nd(z, c);
        if d.re == 0.0 && d.im == 0.0 {
            return None;
        }
        Some((n / d).sqr())
    }
    fn deriv(&self, z: Cx<f64>, c: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        let (n, d, dn, dd, kappa) = self.nd(z, c);
        let g = n / d;
        let d2 = d.sqr();
        let gz = (dn * d - n * dd) / d2;
        let gc = kappa * (d - n) / d2;
        (g.mul2() * gz, g.mul2() * gc)
    }
    fn exit_before(&self, z: Cx<f64>, n: u64) -> Option<RawPixel> {
        let norm = z.norm();
        if !(norm <= 1e4) {
            return Some(RawPixel { n: sat_u32(n), frac: smooth_frac(norm, 100f64.ln(), 2.0), de: 0.0, flags: flags::ESCAPED });
        }
        let d1 = (z - Cx::one()).norm();
        if d1 < 1e-8 {
            return Some(RawPixel { n: sat_u32(n), frac: conv_frac(d1.sqrt(), 1e-4), de: 0.0, flags: flags::CONVERGED });
        }
        None
    }
    fn captured(&self, z: Cx<f64>) -> bool {
        (z - Cx::one()).norm() < 0.0025
    }
}

/// Ruft `$body` mit der Formel-Instanz `$v` (Typ implementiert `GenFormula`) auf.
/// `$r`: Nova-Relaxation, `$c`: Referenzparameter (Magnet).
macro_rules! with_rational {
    ($formula:expr, $r:expr, $c:expr, $v:ident => $body:expr) => {{
        use crate::formula::FormulaId as F;
        use crate::render::delta_rational as dr;
        match $formula {
            F::Newton3 => {
                let $v = dr::NewtonPow { d: 3 };
                Some($body)
            }
            F::Newton4 => {
                let $v = dr::NewtonPow { d: 4 };
                Some($body)
            }
            F::Newton5 => {
                let $v = dr::NewtonPow { d: 5 };
                Some($body)
            }
            F::NewtonCycle => {
                let $v = dr::NewtonCycle;
                Some($body)
            }
            F::Newton8 => {
                let $v = dr::Newton8;
                Some($body)
            }
            F::Halley3 => {
                let $v = dr::Halley3;
                Some($body)
            }
            F::Nova => {
                let $v = dr::Nova { r: $r };
                Some($body)
            }
            F::Magnet1 => {
                let $v = dr::Magnet { cubic: false, c_ref: $c };
                Some($body)
            }
            F::Magnet2 => {
                let $v = dr::Magnet { cubic: true, c_ref: $c };
                Some($body)
            }
            _ => None,
        }
    }};
}
pub(crate) use with_rational;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hpstep::map_for;
    use fz_num::floatexp::FloatExp;
    use fz_num::{CFixed, Elem};

    type AuxNext = (Vec<Cx<FloatExp>>, CFixed);

    /// Hilfswerte und Folgewert am Punkt Z in Hochpräzision.
    fn hp_aux(f: FormulaId, z: (f64, f64), c: (f64, f64), r: (f64, f64), frac: usize) -> AuxNext {
        let cf = CFixed::from_f64(c.0, c.1, frac);
        let m = map_for(f, &[r.0, r.1, 0.0, 0.0], Some(&cf), frac).unwrap();
        let mut e = Elem::new(frac);
        let mut aux = Vec::new();
        let nx = m.step(&mut e, &CFixed::from_f64(z.0, z.1, frac), &mut aux).unwrap();
        (aux.iter().map(|&a| crate::hp::cx_fe(a)).collect(), nx)
    }

    /// δ' der Delta-Formel gegen die Differenz zweier Hochpräzisions-Schritte, für |δ| von 10⁻³ bis
    /// 10⁻³⁰⁰ (Plan §9: relativer Fehler < 2⁻⁴⁰).
    #[test]
    fn delta_equals_hp_difference() {
        let frac = 20; // 1280 Bit
        let c = (0.31, -0.42);
        let r = (1.0, 0.0);
        let forms = [
            FormulaId::Newton3,
            FormulaId::Newton4,
            FormulaId::Newton5,
            FormulaId::NewtonCycle,
            FormulaId::Newton8,
            FormulaId::Halley3,
            FormulaId::Nova,
            FormulaId::Magnet1,
            FormulaId::Magnet2,
        ];
        for f in forms {
            for &z in &[(0.7, 0.4), (-1.3, 0.2), (0.05, -0.9)] {
                for &(lg, dir) in &[(-3.0f64, (0.6, 0.8)), (-30.0, (-0.28, 0.96)), (-300.0, (1.0, 0.0))] {
                    let (aux, nz) = hp_aux(f, z, c, r, frac);
                    // δ = 10^lg·dir exakt im Festkomma, δc = 0,3·δ (Parameterformeln)
                    let d = Cx::new(FloatExp::from_mant_exp(dir.0, 0), FloatExp::from_mant_exp(dir.1, 0))
                        .scale_by(FloatExp::from_mant_exp(1.0, (lg * std::f64::consts::LOG2_10) as i64));
                    let dc = if matches!(f, FormulaId::Nova | FormulaId::Magnet1 | FormulaId::Magnet2) { d.scale(0.3) } else { Cx::zero() };
                    let to_fx = |v: Cx<FloatExp>| {
                        CFixed::new(fz_num::fixed::Fixed::from_floatexp(v.re, frac), fz_num::fixed::Fixed::from_floatexp(v.im, frac))
                    };
                    let zf = CFixed::from_f64(z.0, z.1, frac).add(&to_fx(d));
                    let cfp = CFixed::from_f64(c.0, c.1, frac).add(&to_fx(dc));
                    let m2 = map_for(f, &[r.0, r.1, 0.0, 0.0], Some(&cfp), frac).unwrap();
                    let mut e = Elem::new(frac);
                    let mut a2 = Vec::new();
                    let nz2 = m2.step(&mut e, &zf, &mut a2).unwrap();
                    let diff = nz2.sub(&nz);
                    let want = Cx::new(diff.re.to_floatexp(), diff.im.to_floatexp());
                    let zz = Cx::new(FloatExp::from_f64(z.0), FloatExp::from_f64(z.1));
                    let got = with_rational!(f, Cx::new(r.0, r.1), Cx::new(c.0, c.1), v => v.delta(zz, &aux, d, dc)).unwrap();
                    let err = (got - want).abs();
                    let rel = err.log2_abs() - want.abs().log2_abs();
                    assert!(rel < -40.0, "{f:?} Z={z:?} |δ|=1e{lg}: rel 2^{rel:.1}, got {got:?} want {want:?}");
                    // f64-Pfad bei mäßigem |δ|
                    if lg > -200.0 {
                        let aux64: Vec<Cx<f64>> = aux.iter().map(|a| Cx::new(a.re.to_f64(), a.im.to_f64())).collect();
                        let g64 = with_rational!(f, Cx::new(r.0, r.1), Cx::new(c.0, c.1), v => v.delta(
                            Cx::new(z.0, z.1), &aux64, Cx::new(d.re.to_f64(), d.im.to_f64()), Cx::new(dc.re.to_f64(), dc.im.to_f64()))).unwrap();
                        let e64 = (Cx::new(g64.re - want.re.to_f64(), g64.im - want.im.to_f64())).abs();
                        assert!(e64 < 1e-12 * want.abs().to_f64(), "{f:?} f64: {g64:?} vs {want:?}");
                    }
                }
            }
        }
    }

    /// Magnet II am doppelt kritischen Punkt 1 − C: `W = 0` und `Z − G = 0`, δ' ist von dritter
    /// Ordnung und muss trotzdem relativ genau sein (Hilfswert `Z − G`).
    #[test]
    fn magnet2_third_order_at_one_minus_c() {
        let frac = 20;
        let c = (0.5625, -0.42);
        let z = (1.0 - c.0, -c.1); // exakt 1 − C (Subtraktion in f64 exakt, Sterbenz)
        let (aux, nz) = hp_aux(FormulaId::Magnet2, z, c, (1.0, 0.0), frac);
        assert!(aux[1].abs().log2_abs() < -1000.0 && aux[4].abs().log2_abs() < -1000.0, "W = Z − G = 0");
        let d = Cx::new(FloatExp::from_mant_exp(0.6, -300), FloatExp::from_mant_exp(0.8, -300));
        let to_fx = |v: Cx<FloatExp>| CFixed::new(fz_num::fixed::Fixed::from_floatexp(v.re, frac), fz_num::fixed::Fixed::from_floatexp(v.im, frac));
        let cf = CFixed::from_f64(c.0, c.1, frac);
        let m = map_for(FormulaId::Magnet2, &[0.0; 4], Some(&cf), frac).unwrap();
        let mut e = Elem::new(frac);
        let mut a2 = Vec::new();
        let nz2 = m.step(&mut e, &CFixed::from_f64(z.0, z.1, frac).add(&to_fx(d)), &mut a2).unwrap();
        let diff = nz2.sub(&nz);
        let want = Cx::new(diff.re.to_floatexp(), diff.im.to_floatexp());
        let zz = Cx::new(FloatExp::from_f64(z.0), FloatExp::from_f64(z.1));
        let got = Magnet { cubic: true, c_ref: Cx::new(c.0, c.1) }.delta(zz, &aux, d, Cx::zero());
        let rel = (got - want).abs().log2_abs() - want.abs().log2_abs();
        assert!(want.abs().log2_abs() < -850.0, "dritte Ordnung: {:?}", want.abs().log2_abs());
        assert!(rel < -40.0, "rel 2^{rel:.1}");
    }

    /// Nova mit allgemeiner komplexer Relaxation R (Hilfswert g'(Z) und Konstante R/3).
    #[test]
    fn nova_general_relaxation() {
        let frac = 20;
        let (c, r) = ((-0.4, 0.1), (1.5, 0.3));
        for &z in &[(0.7, 0.4), (-1.3, 0.2)] {
            let (aux, nz) = hp_aux(FormulaId::Nova, z, c, r, frac);
            let d = Cx::new(FloatExp::from_mant_exp(0.6, -200), FloatExp::from_mant_exp(-0.8, -200));
            let dc = d.scale(0.3);
            let to_fx = |v: Cx<FloatExp>| CFixed::new(fz_num::fixed::Fixed::from_floatexp(v.re, frac), fz_num::fixed::Fixed::from_floatexp(v.im, frac));
            let cf = CFixed::from_f64(c.0, c.1, frac).add(&to_fx(dc));
            let m = map_for(FormulaId::Nova, &[r.0, r.1, 0.0, 0.0], Some(&cf), frac).unwrap();
            let mut e = Elem::new(frac);
            let mut a2 = Vec::new();
            let nz2 = m.step(&mut e, &CFixed::from_f64(z.0, z.1, frac).add(&to_fx(d)), &mut a2).unwrap();
            let diff = nz2.sub(&nz);
            let want = Cx::new(diff.re.to_floatexp(), diff.im.to_floatexp());
            let zz = Cx::new(FloatExp::from_f64(z.0), FloatExp::from_f64(z.1));
            let got = Nova { r: Cx::new(r.0, r.1) }.delta(zz, &aux, d, dc);
            let rel = (got - want).abs().log2_abs() - want.abs().log2_abs();
            assert!(rel < -40.0, "Z={z:?}: rel 2^{rel:.1}");
        }
    }

    /// Am kritischen Punkt (Nova: Z = q mit g'(q) = 0) ist δ' von zweiter Ordnung und trotzdem
    /// relativ genau (Taylor-Rest-Form).
    #[test]
    fn nova_taylor_form_at_critical_point() {
        let frac = 20;
        let (_, q) = (0, (1.0, 0.0)); // R = 1: q = 1
        let (aux, _) = hp_aux(FormulaId::Nova, q, (-0.4, 0.1), (1.0, 0.0), frac);
        assert!(aux[0].abs().log2_abs() < -1000.0, "g'(1) = 0 für R = 1");
        let d = Cx::new(FloatExp::from_mant_exp(0.5, -900), FloatExp::zero());
        let got = Nova { r: Cx::new(1.0, 0.0) }.delta(Cx::new(FloatExp::one(), FloatExp::zero()), &aux, d, Cx::zero());
        // g(1 + δ) − g(1) = (1/3)δ²(3 + 2δ)/(1 + δ)² ≈ δ²
        let want = d.sqr();
        let rel = (got - want).abs().log2_abs() - want.abs().log2_abs();
        assert!(rel < -40.0, "{rel}");
    }
}
