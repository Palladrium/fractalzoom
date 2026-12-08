//! Sonderpunkte der allgemeinen Tiefzoom-Klassen (K4/K5, P4 Welle C) und der Spurplan eines
//! Referenzsatzes.
//!
//! Herleitung: `docs/herleitung/k4k5-rational.md` §3 (Plan: `tiefzoom-alle-formeln.md` §2.4, §4.3, §4.4).
//!
//! - **Kritische Punkte** (`f'(q) = 0`): eigene Spur ab `q` (Orbit von `q` beim Referenzparameter),
//!   Rebasing-Ziel. Ist das Bild `f(q)` selbst der Startwert einer anderen Spur (Magnet: die
//!   Nullstellen von `N` gehen auf 0), ist die Spur nur ein Wert lang und setzt exakt dort fort.
//! - **Anziehende Punkte** (Wurzeln der Newton-Formeln, 2-Zyklus von z³ − 2z + 2): konstante bzw.
//!   periodische Spur; Rebasing dorthin hält δ relativ klein, während das Pixel konvergiert (kein
//!   Fehlalarm des Detektors, Plan §4.3).
//! - Alle Werte in Hochpräzision (`Elem::poly_root` mit f64-Startwerten aus `poly_roots_f64`,
//!   `csqrt`), beim Referenzparameter `C` (Parameterebene) bzw. `k` (Julia-Modus).
//!
//! Die K7-Formeln (C2) können ihre Arme in [`plan`] ergänzen.

use fz_num::fixed::Fixed;
use fz_num::{CFixed, Elem, poly_roots_f64};

use crate::formula::FormulaId;
use crate::types::TrackKind;

/// Art eines Sonderpunkts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialKind {
    /// Kritischer Punkt (`f'(q) = 0`) mit eigener Spur: Rebasing-Ziel.
    Critical,
    /// Anziehender Fixpunkt bzw. Zykluspunkt (Wurzel): konstante bzw. periodische Spur.
    Attractor,
}

/// Geplante Spur eines Referenzsatzes.
#[derive(Clone, Debug)]
pub struct TrackSpec {
    pub kind: TrackKind,
    /// Startwert `Z_0` (Hochpräzision).
    pub start: CFixed,
    /// Nur der Startwert; danach exakte Fortsetzung auf Spur `.0` bei Index `.1`
    /// (`f(start) = Z_{.1}` dieser Spur).
    pub then: Option<(usize, u32)>,
    /// Konstante Spur (Fixpunkt): ein Wert, `Z_m = Z_0` für alle m.
    pub constant: bool,
    /// Periodische Spur der Länge p (`Z_p = Z_0`).
    pub period: Option<u32>,
}

impl TrackSpec {
    fn orbit(kind: TrackKind, start: CFixed) -> TrackSpec {
        TrackSpec { kind, start, then: None, constant: false, period: None }
    }
}

/// Sonderpunkt mit Rebasing-Ziel.
#[derive(Clone, Debug)]
pub struct SpecialSpec {
    pub kind: SpecialKind,
    /// Wert in Hochpräzision.
    pub value: CFixed,
    /// Rebasing-Ziel `(Spur, Index)` mit `Z_Index = value`.
    pub target: (usize, u32),
}

/// Spurplan: Spur 0 ist immer die Startspur (Bildmitte bzw. Startwert der Formel).
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub tracks: Vec<TrackSpec>,
    pub specials: Vec<SpecialSpec>,
}

/// Startwert `z₀` der Parameterebene (Nova 1, Magnet 0; `formeln.md` §3).
pub fn param_start(f: FormulaId) -> (f64, f64) {
    match f {
        FormulaId::Nova => (1.0, 0.0),
        _ => (0.0, 0.0),
    }
}

/// Nullstellen des Polynoms `Σ coeffs[k]·z^k` in Hochpräzision (doppelte bzw. fehlgeschlagene
/// Nullstellen werden ausgelassen).
pub fn poly_roots_hp(e: &mut Elem, coeffs: &[CFixed]) -> Vec<CFixed> {
    let c64: Vec<(f64, f64)> = coeffs.iter().map(|c| c.to_f64()).collect();
    let mut out: Vec<CFixed> = Vec::new();
    for s in poly_roots_f64(&c64) {
        if let Some(r) = e.poly_root(coeffs, s) {
            let (a, b) = r.to_f64();
            if out.iter().all(|o| {
                let (x, y) = o.to_f64();
                (x - a).hypot(y - b) > 1e-12
            }) {
                out.push(r);
            }
        }
    }
    out
}

fn cfx(re: f64, im: f64, frac: usize) -> CFixed {
    CFixed::from_f64(re, im, frac)
}

fn near(a: &CFixed, b: &CFixed, tol: f64) -> bool {
    let (x, y) = a.to_f64();
    let (u, v) = b.to_f64();
    (x - u).hypot(y - v) < tol
}

/// Wurzeln der Newton/Halley-Formel (Reihenfolge wie die Wurzelliste der Spezifikation).
fn newton_roots(f: FormulaId, e: &mut Elem) -> Vec<CFixed> {
    let fr = e.frac();
    let k = |re: f64, im: f64| cfx(re, im, fr);
    let poly: Vec<CFixed> = match f {
        FormulaId::Newton3 | FormulaId::Halley3 => vec![k(-1.0, 0.0), k(0.0, 0.0), k(0.0, 0.0), k(1.0, 0.0)],
        FormulaId::Newton4 => vec![k(-1.0, 0.0), k(0.0, 0.0), k(0.0, 0.0), k(0.0, 0.0), k(1.0, 0.0)],
        FormulaId::Newton5 => {
            let mut v = vec![k(-1.0, 0.0)];
            v.extend((0..4).map(|_| k(0.0, 0.0)));
            v.push(k(1.0, 0.0));
            v
        }
        FormulaId::NewtonCycle => vec![k(2.0, 0.0), k(-2.0, 0.0), k(0.0, 0.0), k(1.0, 0.0)],
        FormulaId::Newton8 => {
            let mut v = vec![k(0.0, 0.0); 9];
            v[0] = k(-16.0, 0.0);
            v[4] = k(15.0, 0.0);
            v[8] = k(1.0, 0.0);
            v
        }
        _ => return Vec::new(),
    };
    let mut roots = poly_roots_hp(e, &poly);
    // Reihenfolge der Spezifikation (Wurzelindex): nach der f64-Liste sortieren
    let order = crate::render::delta_rational::roots_f64(f);
    roots.sort_by_key(|r| {
        let (a, b) = r.to_f64();
        order
            .iter()
            .enumerate()
            .min_by(|x, y| (x.1 .0 - a).hypot(x.1 .1 - b).total_cmp(&(y.1 .0 - a).hypot(y.1 .1 - b)))
            .map_or(0, |(i, _)| i)
    });
    roots
}

/// Spurplan einer allgemeinen Formel.
///
/// - `start`: Startwert der Startspur (Parameterebene: [`param_start`]; Julia-Modus und K4:
///   Referenzpunkt).
/// - `c`: Referenzparameter (Parameterebene `C`, Julia-Modus `k`; K4 `None`).
/// - `julia`: Julia-Modus (bzw. Pixelebene K4). In der Parameterebene beginnt die Startspur mit
///   dem Startwert der Formel; ist er ein kritischer Punkt bzw. dessen Bild, dient sie selbst als
///   Rebasing-Ziel.
pub fn plan(f: FormulaId, params: &[f64; 4], c: Option<&CFixed>, julia: bool, start: &CFixed, e: &mut Elem) -> Plan {
    let fr = e.frac();
    let mut p = Plan { tracks: vec![TrackSpec::orbit(TrackKind::Center, start.clone())], specials: Vec::new() };
    match f {
        FormulaId::Newton3 | FormulaId::Newton4 | FormulaId::Newton5 | FormulaId::NewtonCycle | FormulaId::Newton8
        | FormulaId::Halley3 => {
            for r in newton_roots(f, e) {
                let t = p.tracks.len();
                p.tracks.push(TrackSpec { constant: true, ..TrackSpec::orbit(TrackKind::Constant, r.clone()) });
                p.specials.push(SpecialSpec { kind: SpecialKind::Attractor, value: r, target: (t, 0) });
            }
            if f == FormulaId::NewtonCycle {
                // superanziehender 2-Zyklus 0 → 1 → 0 (0 ist der freie kritische Punkt)
                let t = p.tracks.len();
                p.tracks.push(TrackSpec { period: Some(2), ..TrackSpec::orbit(TrackKind::Critical(0), cfx(0.0, 0.0, fr)) });
                p.specials.push(SpecialSpec { kind: SpecialKind::Attractor, value: cfx(0.0, 0.0, fr), target: (t, 0) });
                p.specials.push(SpecialSpec { kind: SpecialKind::Attractor, value: cfx(1.0, 0.0, fr), target: (t, 1) });
            }
        }
        FormulaId::Nova => {
            // kritische Punkte von g(z) = (1 − R/3)z + (R/3)/z²: z³ = 2R/(3 − R)
            let r = cfx(params[0], params[1], fr);
            let three_m_r = cfx(3.0 - params[0], -params[1], fr);
            if !three_m_r.is_zero() {
                let mut two_r = r.clone();
                two_r.mul_small(2);
                if let Some(q3) = e.cdiv(&two_r, &three_m_r) {
                    let poly = vec![q3.neg(), cfx(0.0, 0.0, fr), cfx(0.0, 0.0, fr), cfx(1.0, 0.0, fr)];
                    for (j, q) in poly_roots_hp(e, &poly).into_iter().enumerate() {
                        add_critical(&mut p, q, j as u8, julia);
                    }
                }
            }
        }
        FormulaId::Magnet1 | FormulaId::Magnet2 => {
            let Some(c) = c else { return p };
            // Spur des kritischen Werts 0 (Bild der Nullstellen von N): Parameterebene = Startspur
            let v0 = if !julia && start.is_zero() {
                0
            } else {
                p.tracks.push(TrackSpec::orbit(TrackKind::Critical(0), cfx(0.0, 0.0, fr)));
                p.tracks.len() - 1
            };
            let one = cfx(1.0, 0.0, fr);
            let cm1 = c.sub(&one);
            let mut two = one.clone();
            two.mul_small(2);
            let cm2 = c.sub(&two);
            let (zeros_n, crit_g): (Vec<CFixed>, Vec<CFixed>) = if f == FormulaId::Magnet1 {
                // N = z² + c − 1: ±√(1 − c); g' = 0: z = 1 (Fixpunkt) und z = 1 − c
                let s = e.csqrt(&one.sub(c));
                (vec![s.clone(), s.neg()], vec![one.sub(c)])
            } else {
                // N₃ = z³ + a z + b, a = 3(c − 1), b = (c − 1)(c − 2)
                let mut a = cm1.clone();
                a.mul_small(3);
                let b = e.cmul(&cm1, &cm2);
                let zn = poly_roots_hp(e, &[b.clone(), a.clone(), cfx(0.0, 0.0, fr), one.clone()]);
                // W = N₃'D₃ − N₃D₃' = 3(z − 1)²(z − 1 + c)² (doppelte Nullstellen): kritischer Punkt
                // von g außer dem Fixpunkt 1 ist nur 1 − c (k4k5-rational.md §3)
                (zn, vec![one.sub(c)])
            };
            for q in zeros_n {
                // f(q) = g(q)² = 0 = Startwert der Spur v0
                let t = p.tracks.len();
                p.tracks.push(TrackSpec { then: Some((v0, 0)), ..TrackSpec::orbit(TrackKind::Critical(t as u8), q.clone()) });
                p.specials.push(SpecialSpec { kind: SpecialKind::Critical, value: q, target: (t, 0) });
            }
            for (j, q) in crit_g.into_iter().enumerate() {
                add_critical(&mut p, q, 8 + j as u8, julia);
            }
        }
        // K7 (P4-C2): Orbits der singulären Werte, Ziele über die Spurart (`hp_trans.rs`)
        f if crate::hp_trans::supported(f) => crate::hp_trans::extend_plan(f, julia, &mut p, e),
        _ => {}
    }
    // doppelte Sonderpunkte (Verzweigungsparameter) nur einmal
    let mut uniq: Vec<SpecialSpec> = Vec::new();
    for s in p.specials.drain(..) {
        if uniq.iter().all(|u| !near(&u.value, &s.value, 1e-12)) {
            uniq.push(s);
        }
    }
    p.specials = uniq;
    p
}

/// Kritischer Punkt `q` mit eigener Spur; fällt er mit dem Startwert der Startspur zusammen
/// (Nova mit R = 1 in der Parameterebene: z₀ = 1 = q₀), ist die Startspur selbst das Ziel.
fn add_critical(p: &mut Plan, q: CFixed, j: u8, julia: bool) {
    if !julia && near(&p.tracks[0].start, &q, 1e-30) {
        let v = p.tracks[0].start.clone();
        p.specials.push(SpecialSpec { kind: SpecialKind::Critical, value: v, target: (0, 0) });
        return;
    }
    let t = p.tracks.len();
    p.tracks.push(TrackSpec::orbit(TrackKind::Critical(j), q.clone()));
    p.specials.push(SpecialSpec { kind: SpecialKind::Critical, value: q, target: (t, 0) });
}

/// Hilfe: Festkomma-Zahl aus f64 bei `frac` Limbs.
pub fn fixed(v: f64, frac: usize) -> Fixed {
    Fixed::from_f64(v, frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nova_critical_points() {
        let f = 3;
        let mut e = Elem::new(f);
        let start = cfx(1.0, 0.0, f);
        let p = plan(FormulaId::Nova, &[1.0, 0.0, 0.0, 0.0], Some(&cfx(-0.4, 0.1, f)), false, &start, &mut e);
        // R = 1: q³ = 1, q₀ = 1 = Startwert → Startspur, dazu zwei eigene Spuren
        assert_eq!(p.specials.len(), 3);
        assert_eq!(p.tracks.len(), 3);
        assert!(p.specials.iter().any(|s| s.target == (0, 0)));
        for s in &p.specials {
            let (a, b) = s.value.to_f64();
            assert!((a * a * a - 3.0 * a * b * b - 1.0).abs() < 1e-14, "{a} {b}");
        }
        // Julia-Modus: alle drei als eigene Spuren
        let pj = plan(FormulaId::Nova, &[1.0, 0.0, 0.0, 0.0], Some(&cfx(-0.4, 0.1, f)), true, &cfx(0.2, 0.3, f), &mut e);
        assert_eq!(pj.tracks.len(), 4);
    }

    #[test]
    fn magnet_special_points() {
        let f = 3;
        let mut e = Elem::new(f);
        let c = cfx(1.4, 0.3, f);
        let zero = cfx(0.0, 0.0, f);
        for form in [FormulaId::Magnet1, FormulaId::Magnet2] {
            let p = plan(form, &[0.0; 4], Some(&c), false, &zero, &mut e);
            let (cr, ci) = (1.4, 0.3);
            for s in &p.specials {
                let (a, b) = s.value.to_f64();
                let z = fz_num::Cx::new(a, b);
                let cc = fz_num::Cx::new(cr, ci);
                let one = fz_num::Cx::new(1.0, 0.0);
                // f'(q) = 0: Nullstelle von N oder von N'D − ND'
                let (n, d, dn, dd) = if form == FormulaId::Magnet1 {
                    (z.sqr() + cc - one, z.scale(2.0) + cc - one.scale(2.0), z.scale(2.0), fz_num::Cx::new(2.0, 0.0))
                } else {
                    let c1 = cc - one;
                    let c2 = cc - one.scale(2.0);
                    (
                        z.sqr() * z + (c1 * z).scale(3.0) + c1 * c2,
                        z.sqr().scale(3.0) + (c2 * z).scale(3.0) + c1 * c2 + one,
                        z.sqr().scale(3.0) + c1.scale(3.0),
                        z.scale(6.0) + c2.scale(3.0),
                    )
                };
                let w = dn * d - n * dd;
                assert!(n.abs() < 1e-12 || w.abs() < 1e-11, "{form:?} q = {a} {b}: N {n:?} W {w:?}");
            }
            // Magnet I: ±√(1−c) (zwei Kopfspuren) und 1 − c; Magnet II: 3 Nullstellen von N₃ und 1 − c
            let want = if form == FormulaId::Magnet1 { 3 } else { 4 };
            assert_eq!(p.specials.len(), want, "{form:?}");
        }
    }

    #[test]
    fn newton_roots_in_spec_order() {
        let mut e = Elem::new(2);
        for f in [FormulaId::Newton3, FormulaId::Newton4, FormulaId::Newton5, FormulaId::NewtonCycle, FormulaId::Newton8, FormulaId::Halley3] {
            let roots = newton_roots(f, &mut e);
            let want = crate::render::delta_rational::roots_f64(f);
            assert_eq!(roots.len(), want.len(), "{f:?}");
            for (r, w) in roots.iter().zip(&want) {
                let (a, b) = r.to_f64();
                assert!((a - w.0).abs() < 1e-12 && (b - w.1).abs() < 1e-12, "{f:?}: {a} {b} vs {w:?}");
            }
        }
    }
}
