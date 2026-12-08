//! P4-C4: Validierung von Lyapunov (K9), Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid und dem
//! Drehwinkel φ der Betrags-/Tricorn-Formeln gegen die Festkomma-Wahrheit
//! (`examples/deepcheck_parts/c4.rs`, über `deepcheck` eingebunden).
//!
//! - `labor_quick`: je Formel Auto-Zoom-Orte bei 10³⁰ … 10³⁰⁰ (Parameterebene und Julia-Modus,
//!   gedrehte Faltungen), 16×9 Pixel, mit Detektor: 0 echte Fehler, weniger als 1 % markiert.
//! - `lyapunov_quick`: Chaos (10³⁰), superstabile Kurven mit Rebasing im Vorlauf (Folge AAB),
//!   floatexp-Weg bei 10³⁰¹: λ innerhalb der Streuung (keine echten Fehler), ohne systematische
//!   Abweichung des Mittelwerts.
//! - `rotation_zero_is_unchanged`: φ = 0 rechnet den bisherigen Weg (Referenz ohne eigenen Satz,
//!   gleiche Pixel wie vor P4-C4).
//! - Die vollständige Messung steht in `docs/messungen/p4-tiefzoom.md` §9.

#[path = "../examples/deepcheck.rs"]
mod deepcheck;

use deepcheck::*;
use fz_core::formula::FormulaId;
use fz_core::location::Location;

/// Ortszeilen wie `deepcheck c4-find` sie ausgibt.
const SPOTS: &[&str] = &include!("c4_spots.in");

#[test]
fn labor_quick() {
    let pool = pool();
    let mut bad = Vec::new();
    for s in SPOTS {
        let a: Vec<String> = s.split_whitespace().map(String::from).collect();
        let loc = c4::location_from_args(&a);
        let rep = pool.install(|| validate_with(&loc, 16, 9, "Σ", c4::render_c4));
        eprintln!("{}", table_row(loc.formula, &rep));
        if rep.real_errors > 0 || rep.flagged * 100 >= rep.pixels {
            bad.push(format!("{} 2^{:.0}: {} echt, {} markiert", loc.formula.key(), loc.zoom_log2, rep.real_errors, rep.flagged));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn lyapunov_quick() {
    let pool = pool();
    let deep_b = format!("3.125{}3", "0".repeat(297));
    let cases: Vec<Vec<String>> = vec![
        // Chaos (λ ≈ 0,42), viele Rebasings
        vec!["3.9".into(), "3.85".into(), "100".into(), "1000".into(), "AB".into()],
        // superstabile Kurve der Folge AAB (Periode 3, Rebasing schon im Vorlauf: Spuren Q_n)
        vec!["3.5".into(), "2.1162490312580728493929217257".into(), "90".into(), "1000".into(), "AAB".into()],
        // superstabile Kurve AB bei 10³⁰¹ (floatexp)
        vec!["3.2".into(), deep_b, "1000".into(), "1000".into(), "AB".into()],
        // „Zircon Zity“-Folge (L = 12, 62 Spuren)
        vec!["3.7".into(), "3.95".into(), "100".into(), "1000".into(), "BBBBBBAAAAAA".into()],
    ];
    let mut bad = Vec::new();
    for a in &cases {
        let loc = c4::lyap_location(a);
        let rep = pool.install(|| c4::validate_lyap(&loc, 16, 9, c4::render_c4));
        eprintln!("{}", c4::lyap_row(&loc, "Σ", &rep));
        // Mittelwert ohne systematische Abweichung (Streuung des Mittels ≈ 0,05/√144)
        let bias = (rep.mean_deep - rep.mean_lambda).abs();
        if rep.real_errors > 0 || rep.outliers * 100 > 2 * rep.pixels || bias > 0.02 {
            bad.push(format!("{} 2^{:.0}: {} echt, {} Ausreißer, Mittel {:.4}/{:.4}", loc.lyapunov_seq, loc.zoom_log2, rep.real_errors, rep.outliers, rep.mean_lambda, rep.mean_deep));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn rotation_zero_is_unchanged() {
    // φ = 0: kein eigener Referenzsatz (bisheriger K2-Weg); φ = 360°: eigener Weg mit e^{iφ} ≈ 1 –
    // beide Wege müssen (bis auf präzisionschaotische Pixel) dasselbe Bild liefern
    let mut loc = Location::from_decimal(FormulaId::BurningShip, "-1.7623", "0.0281", 40.0).unwrap();
    loc.max_iter = 800;
    assert!(!fz_core::rotfold::active(&loc));
    let (a, _, _) = render_deep(&loc, 32, 18);
    loc.params[0] = 360.0;
    assert!(fz_core::rotfold::active(&loc) && fz_core::hp_labor::loc_handled(&loc));
    let (b, _, _) = c4::render_c4_fast(&loc, 32, 18);
    let same = a.pixels.iter().zip(&b.pixels).filter(|(p, q)| p.flags == q.flags && p.n.abs_diff(q.n) <= 1).count();
    eprintln!("φ = 0 (K2) gegen φ = 360° (gedreht): {same}/{} gleich", a.pixels.len());
    assert!(same * 100 >= a.pixels.len() * 97, "{same}/{}", a.pixels.len());
}
