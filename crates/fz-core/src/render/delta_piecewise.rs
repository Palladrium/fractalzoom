//! Delta-Formeln der stückweisen Klasse K8: Barnsley I, II, III (P4-C3).
//!
//! Herleitung: `docs/herleitung/k6k8-zwei-register-stueckweise.md` §4 (Plan
//! `tiefzoom-alle-formeln.md` §2.1 „Fallunterscheidung“, §4.7).
//!
//! - **Barnsley I/II** `z' = (z − s)·c`, `s = ±1` je nach Zweig (I: `Re z ≥ 0`; II: `Im(z·c) ≥ 0`).
//!   Für Pixel und Referenz in beliebigen Zweigen `s_p`, `s_r` gilt exakt
//!   `δ' = δ·c + (Z − s_p)·δc + (s_r − s_p)·C`. Gleicher Zweig: affin, verlustfrei. Anderer Zweig:
//!   Sprung um `±2C` (makroskopisch) – ein **Zweigwechsel-Ereignis**; ist dann der Pixelabstand σ
//!   kleiner als der Rundungsfehler `ε·2|C|`, ist das Pixel markiert (Nachreferenz). Die Zweigwahl
//!   selbst ist exakt: Vorzeichen von `Re Z + Re δ` (I) bzw. `Im(Z·C) + Im(δ·c + Z·δc)` (II) mit
//!   relativ genauen Referenzwerten (`Re Z` je Komponente, `Q = Z·C` als Hilfswert).
//! - **Barnsley III** `z' = z² − 1 + c·min(Re z, 0)` (stetig):
//!   `δ' = (2Z + δ)·δ + C·diffmin(X, δx) + δc·min(x, 0)` mit
//!   `diffmin(A, a) = min(A + a, 0) − min(A, 0)` (exakt per Fallunterscheidung).

use fz_num::Cx;
use fz_num::floatexp::Real;

/// `min(A + a, 0) − min(A, 0)` ohne Auslöschung (A: Referenzwert, a: Abweichung).
#[inline(always)]
pub(crate) fn diffmin<T: Real>(big: T, d: T) -> T {
    let s = big + d;
    let s_pos = !(s.is_neg() || s.is_zero());
    if big.is_neg() || big.is_zero() {
        // min(A, 0) = A
        if s_pos { -big } else { d }
    } else if s_pos {
        T::zero()
    } else {
        s
    }
}

/// Ergebnis eines Barnsley-I/II-Schritts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BarnsleyStep<T: Real> {
    pub d: Cx<T>,
    /// Zweig des Pixels (`true`: s = +1, also `(z − 1)·c`)
    pub plus: bool,
    /// Zweigwechsel gegenüber der Referenz
    pub event: bool,
}

/// Barnsley I (`two = false`) bzw. II (`two = true`): Delta-Schritt. `zr`: Referenz `Z`, `q`:
/// Hilfswert `Z·C` (nur II), `c`: Pixelparameter `C + δc`, `cref`: Referenzparameter `C`.
#[inline(always)]
pub(crate) fn barnsley12_delta<T: Real>(two: bool, zr: Cx<T>, q: Cx<T>, dz: Cx<T>, dc: Cx<T>, c: Cx<T>, cref: Cx<T>) -> BarnsleyStep<T> {
    let lin = dz * c;
    let (ref_plus, plus) = if two {
        // Im(z·c) − Im(Z·C) = Im(δ·c + Z·δc)
        let dq = (lin + zr * dc).im;
        (!q.im.is_neg(), !(q.im + dq).is_neg())
    } else {
        (!zr.re.is_neg(), !(zr.re + dz.re).is_neg())
    };
    let sp = if plus { T::one() } else { -T::one() };
    let mut d = lin + Cx::new(zr.re - sp, zr.im) * dc;
    let event = ref_plus != plus;
    if event {
        // (s_r − s_p)·C = ±2C
        d = d + if ref_plus { cref.mul2() } else { -cref.mul2() };
    }
    BarnsleyStep { d, plus, event }
}

/// Barnsley III: Delta-Schritt (`cref` = C, `dc` = δc).
#[inline(always)]
pub(crate) fn barnsley3_delta<T: Real>(zr: Cx<T>, dz: Cx<T>, dc: Cx<T>, cref: Cx<T>) -> Cx<T> {
    let x = zr.re + dz.re;
    let dm = diffmin(zr.re, dz.re);
    let mn = if x.is_neg() || x.is_zero() { x } else { T::zero() };
    (zr.mul2() + dz) * dz + cref.scale_by(dm) + dc.scale_by(mn)
}

/// Tangente (Detektor) für Barnsley I/II: `T' = c·T + (z − s)·T_c`.
#[inline(always)]
pub(crate) fn barnsley12_tangent<T: Real>(z: Cx<T>, plus: bool, c: Cx<T>, t: Cx<T>, tc: Cx<T>) -> Cx<T> {
    let sp = if plus { T::one() } else { -T::one() };
    c * t + Cx::new(z.re - sp, z.im) * tc
}

/// Tangente für Barnsley III (reelle Jacobi-Matrix auf den Vektor `T` angewandt):
/// `T' = 2z·T + [x ≤ 0]·(c·Re T + x·T_c)`.
#[inline(always)]
pub(crate) fn barnsley3_tangent<T: Real>(z: Cx<T>, c: Cx<T>, t: Cx<T>, tc: Cx<T>) -> Cx<T> {
    let x = z.re;
    let mut r = z.mul2() * t;
    if x.is_neg() || x.is_zero() {
        r = r + c.scale_by(t.re) + tc.scale_by(x);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_num::FloatExp;

    #[test]
    fn diffmin_cases() {
        let f = |a: f64, d: f64| (a + d).min(0.0) - a.min(0.0);
        for (a, d) in [(-1.0, 0.5), (-1.0, 2.0), (1.0, -0.5), (1.0, -3.0), (0.0, 1.0), (0.0, -1.0), (-0.5, 0.5)] {
            assert_eq!(diffmin(a, d), f(a, d), "{a} {d}");
            let fe = diffmin(FloatExp::from_f64(a), FloatExp::from_f64(d)).to_f64();
            assert_eq!(fe, f(a, d));
        }
    }

    /// Delta-Formeln gegen die Differenz zweier direkter Schritte (f64, makroskopisches δ).
    #[test]
    fn barnsley_deltas_match_direct() {
        let one = Cx::new(1.0, 0.0);
        let cref = Cx::new(0.6, 1.1);
        let dc = Cx::new(1e-3, -2e-3);
        let c = cref + dc;
        for (zr, dz) in [(Cx::new(0.3, -0.2), Cx::new(-0.5, 0.1)), (Cx::new(-0.4, 0.7), Cx::new(0.01, 0.02)), (Cx::new(0.2, 0.9), Cx::new(-0.3, -1.0))] {
            for two in [false, true] {
                let br = |z: Cx<f64>, c: Cx<f64>| -> Cx<f64> {
                    let plus = if two { z.re * c.im + c.re * z.im >= 0.0 } else { z.re >= 0.0 };
                    if plus { (z - one) * c } else { (z + one) * c }
                };
                let want = br(zr + dz, c) - br(zr, cref);
                let got = barnsley12_delta(two, zr, zr * cref, dz, dc, c, cref).d;
                assert!((got - want).abs() < 1e-14, "{two} {got:?} {want:?}");
            }
            let b3 = |z: Cx<f64>, c: Cx<f64>| {
                let b = z.sqr() - one;
                if z.re <= 0.0 { b + c.scale(z.re) } else { b }
            };
            let want = b3(zr + dz, c) - b3(zr, cref);
            let got = barnsley3_delta(zr, dz, dc, cref);
            assert!((got - want).abs() < 1e-14, "{got:?} {want:?}");
        }
    }
}
