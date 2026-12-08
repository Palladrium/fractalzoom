//! WP8 (P4): Validierung des Tiefzooms gegen die Festkomma-Grundwahrheit (Gerüst, Welle A).
//!
//! Werkzeug und Ortstabelle: `crates/fz-core/examples/deepcheck.rs` (hier als Modul
//! eingebunden). Bericht: `docs/messungen/p4-tiefzoom.md`.
//!
//! - `truth_matches_f64_shallow`: Grundwahrheit der 15 Deep-Formeln gegen eine f64-Iteration
//!   bei flachen Punkten (Selbsttest des Werkzeugs).
//! - `baseline_quick`: vorhandener Deep-Weg an allen Orten bei 1e30 und Mandelbrot bei 1e300, 16×9
//!   (< 2 min auch im Debug-Profil).
//! - `baseline_all` (`#[ignore]`, mit `--release`): alle 15 Formeln × {1e30, 1e100, 1e300}.

#[path = "../examples/deepcheck.rs"]
mod deepcheck;

use deepcheck::*;
use fz_core::formula::{ComputePath, FormulaId};
use fz_num::Fixed;

/// Direkte f64-Iteration (nur für flache, schnell entkommende Punkte).
fn f64_escape(f: FormulaId, c: (f64, f64), max_iter: u64, r: f64) -> Option<u64> {
    let (a, b) = c;
    let (mut x, mut y) = (0.0f64, 0.0f64);
    for n in 0..=max_iter {
        if x * x + y * y > r * r {
            return Some(n);
        }
        let (ax, ay) = (x.abs(), y.abs());
        let (nx, ny) = match f {
            FormulaId::Mandelbrot => (x * x - y * y, 2.0 * x * y),
            FormulaId::Tricorn => (x * x - y * y, -2.0 * x * y),
            FormulaId::BurningShip => (x * x - y * y, -2.0 * ax * ay),
            FormulaId::Celtic => ((x * x - y * y).abs(), 2.0 * x * y),
            FormulaId::Buffalo => ((x * x - y * y).abs(), -2.0 * ax * ay),
            FormulaId::PerpendicularMandelbrot => (x * x - y * y, -2.0 * ax * y),
            FormulaId::PerpendicularBurningShip => (x * x - y * y, -2.0 * x * ay),
            FormulaId::Heart => (x * x - y * y, 2.0 * ax * y),
            FormulaId::CelticMandelbar => ((x * x - y * y).abs(), -2.0 * x * y),
            FormulaId::PerpendicularCeltic => ((x * x - y * y).abs(), -2.0 * ax * y),
            FormulaId::Multibrot3 => (x * x * x - 3.0 * x * y * y, 3.0 * x * x * y - y * y * y),
            FormulaId::Tricorn3 => (x * x * x - 3.0 * x * y * y, -(3.0 * x * x * y - y * y * y)),
            FormulaId::BurningShip3 => (ax * ax * ax - 3.0 * ax * y * y, -(3.0 * x * x * ay - ay * ay * ay)),
            FormulaId::Multibrot4 | FormulaId::Multibrot5 => {
                let (u, v) = (x * x - y * y, 2.0 * x * y);
                let (p, q) = (u * u - v * v, 2.0 * u * v);
                if f == FormulaId::Multibrot4 { (p, q) } else { (p * x - q * y, p * y + q * x) }
            }
            _ => unreachable!(),
        };
        x = nx + a;
        y = ny + b;
    }
    None
}

#[test]
fn truth_matches_f64_shallow() {
    let fs: Vec<FormulaId> = FormulaId::all().filter(|f| f.info().path == ComputePath::Deep).collect();
    assert_eq!(fs.len(), 15);
    let pts = [(-0.31, 0.62), (0.4, 0.35), (-1.2, 0.3), (0.28, -0.55), (-0.75, 0.12), (0.6, 0.9)];
    for f in fs {
        let t = DeepFamilyTruth::new(f);
        for &c in &pts {
            let want = f64_escape(f, c, 40, t.bailout);
            let got = t.run(&Fixed::from_f64(c.0, 4), &Fixed::from_f64(c.1, 4), 40);
            let got = match got {
                Outcome::Escaped(n) => Some(n),
                _ => None,
            };
            assert_eq!(got, want, "{f:?} bei {c:?}");
        }
    }
}

fn run(spots: &[Spot], w: u32, h: u32) -> usize {
    let pool = pool();
    let mut total = 0;
    eprintln!("{}", table_header());
    for s in spots {
        let loc = s.location();
        let rep = pool.install(|| validate(&loc, w, h, s.label));
        eprintln!("{}", table_row(s.f, &rep));
        for (x, y, gt, got) in &rep.real_list {
            eprintln!("    echter Fehler bei ({x},{y}): Wahrheit {gt:?}, Deep-Weg {got:?}");
        }
        total += rep.real_errors;
    }
    total
}

#[test]
fn baseline_quick() {
    let pick: Vec<Spot> = SPOTS
        .iter()
        .filter(|s| {
            // alle Formeln bei 1e30, dazu Mandelbrot bei 1e300
            s.zoom_log2 < 150.0 || (s.f == FormulaId::Mandelbrot && s.zoom_log2 > 900.0)
        })
        .copied()
        .collect();
    assert!(!pick.is_empty(), "Ortstabelle leer");
    let real = run(&pick, 16, 9);
    assert_eq!(real, 0, "echte Fehler im Deep-Weg");
}

#[test]
#[ignore]
fn baseline_all() {
    let (w, h) = std::env::var("FZ_DEEP_SIZE")
        .ok()
        .and_then(|s| {
            let (a, b) = s.split_once('x')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .unwrap_or((32, 18));
    let real = run(SPOTS, w, h);
    assert_eq!(real, 0, "echte Fehler im Deep-Weg");
}
