//! P4-C3: Validierung der Klassen K6 (zwei Register: Phoenix, Manowar, Spider, Fibonacci-
//! Mandelbrot, Fibonacci-Celtic) und K8 (Barnsley I/II/III, Sierpiński) gegen die
//! Festkomma-Wahrheit (`examples/deepcheck_parts/two.rs`, über `deepcheck` eingebunden).
//!
//! - `two_quick`: je Formel ein Auto-Zoom-Ort (10³⁰ bzw. 10¹⁰⁰, Parameterebene und Julia-Modus),
//!   16×9 Pixel, Deep-Weg mit Detektor und Nachreferenzen: 0 echte Fehler, weniger als 1 % markiert.
//! - `sierpinski_exact_deep`: Bitalgorithmus gleich der Festkomma-Iteration bei 10⁻¹⁰⁰⁰.
//! - `two_truth_matches_f64_shallow`: Selbsttest der Wahrheit gegen den f64-Standard-Weg.
//! - Die vollständige Messung (alle Formeln × 10³⁰/10¹⁰⁰/10³⁰⁰ × Modus) steht in
//!   `docs/messungen/p4-tiefzoom.md` §8 (`deepcheck two-check`).

#[path = "../examples/deepcheck.rs"]
mod deepcheck;

use deepcheck::*;
use fz_core::formula::FormulaId;
use fz_core::location::Location;

/// Ortszeile wie `deepcheck two-find` sie ausgibt: Formel, re, im, Zoom, max_iter, Julia (re, im
/// oder `-`), Startwerte/Formelparameter p0, p1.
const SPOTS: &[&str] = &include!("two_spots.in");

fn location(line: &str) -> Location {
    let a: Vec<String> = line.split_whitespace().map(String::from).collect();
    two::location_from_args(&a)
}

#[test]
fn two_quick() {
    let pool = pool();
    let mut bad = Vec::new();
    for s in SPOTS {
        let loc = location(s);
        let rep = pool.install(|| validate_with(&loc, 16, 9, "Σ+NR", two::render_two));
        eprintln!("{}", table_row(loc.formula, &rep));
        if rep.real_errors > 0 || rep.flagged * 100 >= rep.pixels {
            bad.push(format!("{} 2^{:.0}: {} echt, {} markiert", loc.formula.key(), loc.zoom_log2, rep.real_errors, rep.flagged));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Sierpiński bei 10⁻¹⁰⁰⁰ (2^3322): Bitalgorithmus = Festkomma-Iteration der Spezifikation.
#[test]
fn sierpinski_exact_deep() {
    // Mitte im Dreieck (x AND y = 0 über alle Stellen), etwas daneben
    let bits = 3400usize;
    let mut x = dashu_int::IBig::ZERO;
    let mut y = dashu_int::IBig::ZERO;
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    for k in 1..bits {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        match s % 3 {
            0 => x += dashu_int::IBig::ONE << (bits - k),
            1 => y += dashu_int::IBig::ONE << (bits - k),
            _ => {}
        }
    }
    let mut loc = Location::default_for(FormulaId::Sierpinski);
    loc.frac_bits = bits as u32;
    loc.center_re = x;
    loc.center_im = y;
    loc.zoom_log2 = 3322.0;
    loc.max_iter = 3500;
    let pool = pool();
    let rep = pool.install(|| validate_with(&loc, 16, 9, "exakt", two::render_sierpinski));
    eprintln!("{}", table_row(loc.formula, &rep));
    assert_eq!(rep.exact, rep.pixels, "Sierpiński nicht bitgleich zur Festkomma-Iteration");
    assert!(rep.max_n > 3000);
}

/// Wahrheit gegen den f64-Standard-Weg bei flachen Punkten (Selbsttest des Werkzeugs).
#[test]
fn two_truth_matches_f64_shallow() {
    use fz_core::frame::FrameSpec;
    for (f, julia, params) in [
        (FormulaId::Phoenix, None, [-0.5, 0.0]),
        (FormulaId::Phoenix, Some((0.5667, 0.0)), [-0.5, 0.0]),
        (FormulaId::Manowar, None, [0.0, 0.0]),
        (FormulaId::Spider, None, [0.0, 0.0]),
        (FormulaId::FibonacciMandelbrot, None, [0.0, 0.0]),
        (FormulaId::FibonacciCeltic, None, [1.0, 0.0]),
        (FormulaId::FibonacciCeltic, Some((-1.58391, 0.14583)), [0.5, 0.5]),
        (FormulaId::Barnsley1, None, [0.0, 0.0]),
        (FormulaId::Barnsley2, Some((0.6, 1.1)), [0.0, 0.0]),
        (FormulaId::Barnsley3, None, [0.0, 0.0]),
        (FormulaId::Sierpinski, None, [0.0, 0.0]),
    ] {
        let mut loc = Location::default_for(f);
        loc.julia = julia;
        loc.params[0] = params[0];
        loc.params[1] = params[1];
        // Sierpiński verdoppelt je Schritt: Die f64-Pixelpunkte des Standard-Wegs weichen vom exakten Punkt
        // der Wahrheit nach ≈ 50 Schritten ab, deshalb dort nur 30 Schritte
        loc.max_iter = if f == FormulaId::Sierpinski { 30 } else { 200 };
        let truth = truth_for(&loc).expect("Wahrheit");
        let (w, h) = (24u32, 14u32);
        let frame = FrameSpec::new(&loc, w, h);
        let mut same = 0;
        for y in 0..h {
            for x in 0..w {
                let std = Outcome::from_raw(&fz_core::render::standard_pixel(&frame, x, y));
                let gt = truth_at(truth.as_ref(), &loc, x as f64, y as f64, w, h, 0);
                if std.close(gt, loc.max_iter) {
                    same += 1;
                }
            }
        }
        assert!(same * 100 >= (w * h) as usize * 97, "{f:?} {julia:?}: {same}/{}", w * h);
    }
}
