//! P4-C1: Validierung der rationalen Klassen K4 (Newton, Halley) und K5 (Nova, Magnet) gegen die
//! Festkomma-Wahrheit (`examples/deepcheck_parts/rational.rs`, hier über `deepcheck` eingebunden).
//!
//! - `rational_quick`: je Formel ein Auto-Zoom-Ort (10³⁰ bzw. 10¹⁰⁰), 16×9 Pixel, beide Zahlenwege
//!   (floatexp mit Detektor, gemischt f64/floatexp): 0 echte Fehler, weniger als 1 % markiert.
//! - `rational_truth_matches_f64_shallow`: Selbsttest der Wahrheit gegen f64 bei flachen Punkten.
//! - Die vollständige Messung (alle Formeln × 10³⁰/10¹⁰⁰/10³⁰⁰, Minibrot-Orte) steht in
//!   `docs/messungen/p4-tiefzoom.md` §6 (`deepcheck rational-check`).

#[path = "../examples/deepcheck.rs"]
mod deepcheck;

use deepcheck::*;
use fz_core::formula::FormulaId;
use fz_core::location::Location;

/// (Formel, Mitte re, im, Zoom log2, max_iter, Julia-Parameter)
#[allow(clippy::type_complexity)]
const SPOTS: &[(&str, &str, &str, f64, u64, Option<(f64, f64)>)] = &[
    ("newton3", "1.739585144377846940018065025777659838199373508443587", "2.353914613533563490479732174079778566740880909869765", 100.0, 400, None),
    ("newton5", "-4.532487263738736498745035970500140206701981843682908", "0.006500794707592288722664675931491776689834387202663", 100.0, 800, None),
    ("halley3", "-1.956043427137143540559215730708261201192561441808443704598759244806597327505289433035589827333050468101774949204289911524", "0", 332.0, 800, None),
    ("newton_cycle", "2.381084299534377977212310143446384649409133252978338567196476353812830646735642640435172554232314248095441196090920431131", "0", 332.0, 800, None),
    ("newton8", "-1.089425634051538927419235031815874234624829352761893", "0.861264478694659493635208293157403760279152510329729", 100.0, 1600, None),
    ("nova", "0.115876011545753653802480406433308490298301485429957", "-0.02159763335224822268577025585202916227143261592099", 100.0, 400, Some((-0.258985641324263, -0.008348149629217))),
    ("magnet2", "1.605462197016569176863514985924571928549719391922531", "0.619766636262417001147887807850136516600721274388308", 100.0, 500, None),
    ("magnet1", "-1.553693488180341719838291049498201949850458731593670825581644644967008164835443346516766069806591967437696717443238631896", "-1.406883315297287041461960051433389443652003452915810506512236596251027107703650797773434786460758002283808501917716380902", 332.0, 1000, Some((1.5, 0.5))),
];

fn location(s: &(&str, &str, &str, f64, u64, Option<(f64, f64)>)) -> Location {
    let f = FormulaId::all().find(|f| f.key() == s.0).expect("Formel");
    let mut l = Location::from_decimal(f, s.1, s.2, s.3).expect("Ort");
    l.max_iter = s.4;
    l.julia = s.5;
    l
}

#[test]
fn rational_quick() {
    let pool = pool();
    let mut bad = Vec::new();
    for s in SPOTS {
        let loc = location(s);
        for (lab, r) in [("Σ", rational::render_generic as Renderer), ("schnell", rational::render_generic_fast as Renderer)] {
            let rep = pool.install(|| validate_with(&loc, 16, 9, lab, r));
            eprintln!("{}", table_row(loc.formula, &rep));
            if rep.real_errors > 0 || rep.flagged * 100 >= rep.pixels {
                bad.push(format!("{} 2^{} {lab}: {} echt, {} markiert", s.0, s.3, rep.real_errors, rep.flagged));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Wahrheit der rationalen Formeln gegen eine direkte f64-Iteration bei flachen Punkten
/// (Selbsttest des Werkzeugs; Newton und Halley z³ − 1, Nova, Magnet I).
#[test]
fn rational_truth_matches_f64_shallow() {
    use fz_num::{Cx, Fixed};
    let one = Cx::new(1.0, 0.0);
    let roots = [(1.0, 0.0), (-0.5, 0.8660254037844386), (-0.5, -0.8660254037844386)];
    for f in [FormulaId::Newton3, FormulaId::Halley3, FormulaId::Nova, FormulaId::Magnet1] {
        let loc = Location::default_for(f);
        let t = truth_for(&loc).expect("Wahrheit");
        for &(a, b) in &[(0.31, -0.42), (-0.7, 0.2), (1.3, 0.6)] {
            let o = t.run(&Fixed::from_f64(a, 2), &Fixed::from_f64(b, 2), 200);
            let c = Cx::new(a, b);
            let (mut z, cc) = match f {
                FormulaId::Nova => (one, c),
                FormulaId::Magnet1 => (Cx::zero(), c),
                _ => (c, Cx::zero()),
            };
            let mut want = Outcome::Interior;
            for n in 0..=200u64 {
                if f == FormulaId::Magnet1 {
                    if z.norm() > 1e4 {
                        want = Outcome::Escaped(n);
                        break;
                    }
                    if (z - one).norm() < 1e-8 {
                        want = Outcome::Converged { n, root: 0 };
                        break;
                    }
                    if n == 200 {
                        break;
                    }
                    z = ((z.sqr() + cc - one) / (z.scale(2.0) + cc - one.scale(2.0))).sqr();
                    continue;
                }
                if n == 200 {
                    break;
                }
                let zn = match f {
                    FormulaId::Newton3 => (z.sqr() * z).scale(2.0) / z.sqr().scale(3.0) + one / z.sqr().scale(3.0),
                    FormulaId::Halley3 => {
                        let z3 = z.sqr() * z;
                        z * (z3 + one.scale(2.0)) / (z3.scale(2.0) + one)
                    }
                    _ => z - (z.sqr() * z - one) / z.sqr().scale(3.0) + cc,
                };
                let d = (zn - z).abs();
                z = zn;
                if d < 1e-9 {
                    let root = if f == FormulaId::Nova {
                        0
                    } else {
                        let dist = |i: usize| (z.re - roots[i].0).hypot(z.im - roots[i].1);
                        (0..3).min_by(|&i, &j| dist(i).total_cmp(&dist(j))).unwrap_or(0) as u32
                    };
                    want = Outcome::Converged { n: n + 1, root };
                    break;
                }
            }
            assert!(o.close(want, 200), "{f:?} ({a}, {b}): Wahrheit {o:?}, f64 {want:?}");
        }
    }
}
