//! Stripe-Färbung (Stripe Average nach Härkönen 2007; P5, Entwurf `docs/entwurf/v2-funktionen.md`
//! §5, Herleitung `docs/herleitung/stripe.md`).
//!
//! - `t(z) = ½ + ½·sin(s·arg z) = ½ + ½·Im((z/|z|)^s)` für ganzzahlige Dichte `s` (1–16): ohne
//!   `atan2`, durch Quadrieren.
//! - **Gleitend** (Standard): `S_n = (1 − α)·S_{n−1} + α·t(z_n)`, `α = 2^-k` (zählt etwa die letzten
//!   `2^k` Iterationen, Standard k = 4; in großer Tiefe bleibt das Muster sichtbar). **Klassisch**: Summe aller
//!   `t(z_k)` (Mittel über alle Iterationen; tief blass).
//! - **BLA-Sprünge:** Im Sprung folgt das Pixel der Referenz (`|δz| ≲ ε|Z|`), also
//!   `|t(z) − t(Z)| ≤ s·ε/2`. Statt Summen je BLA-Knoten führen wir **Präfixsummen entlang der
//!   Referenz** (`P_k = (1 − α)·P_{k−1} + α·t(Z_k)` bzw. `P_k = P_{k−1} + t(Z_k)`); ein Sprung von `m`
//!   nach `m + l` addiert `P_{m+l} − (1 − α)^l·P_m` (bzw. `P_{m+l} − P_m`). Das hängt nicht von ε
//!   und nicht von der Tabelle ab (ein Wert je Orbitindex statt je Knoten, eigene Herleitung).
//! - **Ausgabe:** `A_n` (gleitend normiert mit `1 − (1 − α)^n`), geglättet
//!   `A = d·A_n + (1 − d)·A_{n−1}` mit `d = frac`; Innenpixel 0.

// `!(a < b)` ist Absicht: NaN und ±inf gelten als ungültig.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};
use rayon::prelude::*;

use crate::types::OrbitZ;

/// Parameter der Stripe-Rechnung (Rohdaten; Farbe, Mischung und Phase sind Färbung und ändern sich
/// ohne Neurechnung).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StripeParams {
    /// Streifendichte `s` (1–16).
    pub density: u32,
    /// `α = 2^-alpha_log2` (gleitend); 0 = klassisch (Mittel über alle Iterationen).
    pub alpha_log2: u32,
}

impl Default for StripeParams {
    fn default() -> Self {
        // α = 2^-4 (≈ 16 Iterationen): in der Tiefe deutlich mehr Kontrast als 2^-6 (Messung
        // tests/stripe.rs bei 1e97: Streuung 0,081 gegen 0,048; klassisch 0,000)
        StripeParams { density: 5, alpha_log2: 4 }
    }
}

impl StripeParams {
    pub fn sanitized(self) -> StripeParams {
        StripeParams { density: self.density.clamp(1, 16), alpha_log2: self.alpha_log2.min(16) }
    }

    pub fn classic(self) -> bool {
        self.alpha_log2 == 0
    }

    /// `α` (gleitend) bzw. 1 (klassisch: Summe).
    pub fn alpha(self) -> f64 {
        if self.classic() { 1.0 } else { (-(self.alpha_log2 as f64)).exp2() }
    }

    /// `1 − α` (gleitend) bzw. 1 (klassisch).
    pub fn decay(self) -> f64 {
        if self.classic() { 1.0 } else { 1.0 - self.alpha() }
    }

    /// `t(z)` aus der Richtung von `z` (f64), 0,5 für `z = 0`.
    #[inline]
    pub fn t(self, z: Cx<f64>) -> f64 {
        let r = z.norm().sqrt();
        if !(r > 0.0) || !r.is_finite() {
            return 0.5;
        }
        let mut u = Cx::new(z.re / r, z.im / r);
        // u^s durch Quadrieren
        let mut e = self.density.clamp(1, 16);
        let mut acc = Cx::new(1.0, 0.0);
        while e > 0 {
            if e & 1 == 1 {
                acc = acc * u;
            }
            e >>= 1;
            if e > 0 {
                u = u * u;
            }
        }
        0.5 + 0.5 * acc.im
    }

    /// `t(z)` für floatexp-Werte (Richtung in f64).
    #[inline]
    pub fn t_fe(self, z: Cx<FloatExp>) -> f64 {
        let a = z.re.abs().max(z.im.abs());
        if a.is_zero() {
            return 0.5;
        }
        self.t(Cx::new((z.re / a).to_f64(), (z.im / a).to_f64()))
    }

    /// Präfixsummen `P_0 … P_{len−1}` entlang eines Orbits (`P_0 = 0`).
    pub fn prefix(self, z: &[OrbitZ]) -> Vec<f64> {
        let ts: Vec<f64> = z.par_iter().map(|&v| self.t_fe(crate::hp::cx_fe(v))).collect();
        let (a, d) = (self.alpha(), self.decay());
        let mut p = Vec::with_capacity(z.len());
        let mut acc = 0.0f64;
        for (k, t) in ts.iter().enumerate() {
            if k > 0 {
                acc = d * acc + a * t;
            }
            p.push(acc);
        }
        p
    }

    /// Wert eines entkommenen Pixels: `ss` = Summe bzw. gleitender Wert nach `n` Iterationen,
    /// `tl` = `t(z_n)`, `frac` = Glättungsanteil.
    pub fn finish(self, ss: f64, tl: f64, n: u64, frac: f32) -> f32 {
        let d = (frac as f64).clamp(0.0, 1.0);
        let v = if self.classic() {
            if n <= 1 {
                tl
            } else {
                let an = ss / n as f64;
                let an1 = (ss - tl) / (n - 1) as f64;
                d * an + (1.0 - d) * an1
            }
        } else {
            let (a, dc) = (self.alpha(), self.decay());
            let w = |k: u64| 1.0 - dc.powf(k as f64);
            let an = ss / w(n).max(1e-30);
            let s1 = (ss - a * tl) / dc;
            let an1 = if n > 1 { s1 / w(n - 1).max(1e-30) } else { an };
            d * an + (1.0 - d) * an1
        };
        if v.is_finite() { v.clamp(0.0, 1.0) as f32 } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_matches_sin_of_arg() {
        for s in 1..=16u32 {
            let p = StripeParams { density: s, alpha_log2: 6 };
            for k in 0..37 {
                let a = -3.0 + 0.17 * k as f64;
                let z = Cx::new(2.5 * a.cos(), 2.5 * a.sin());
                let want = 0.5 + 0.5 * (s as f64 * a).sin();
                assert!((p.t(z) - want).abs() < 1e-12, "s={s} a={a}");
            }
        }
    }

    #[test]
    fn prefix_jump_equals_steps() {
        let p = StripeParams { density: 3, alpha_log2: 4 };
        let z: Vec<OrbitZ> = (0..300).map(|k| OrbitZ::from_f64((k as f64 * 0.37).cos(), (k as f64 * 0.91).sin())).collect();
        let pre = p.prefix(&z);
        // Sprung 17 → 140 gleich Einzelschritten
        let mut s = 0.123f64;
        let s0 = s;
        for &zk in &z[18..=140] {
            s = p.decay() * s + p.alpha() * p.t_fe(crate::hp::cx_fe(zk));
        }
        let jump = p.decay().powi(123) * s0 + pre[140] - p.decay().powi(123) * pre[17];
        assert!((jump - s).abs() < 1e-12);
    }
}
