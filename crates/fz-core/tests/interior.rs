//! Innenerkennung (P5, Entwurf `docs/entwurf/v2-funktionen.md` §1.9, Abnahme 1 und 5):
//!
//! - **Keine falsch-positiven Pixel:** Ein früh als innen erkanntes Pixel (`INTERIOR_EARLY`) darf
//!   in der „Wahrheit“ nicht entkommen. Wahrheit = derselbe Deep-Weg ohne Erkennung mit
//!   `10 × max_iter` und derselben Referenz (gleiche Arithmetik, nur länger).
//! - **Entkommene Pixel unverändert:** Mit Erkennung entkommene Pixel haben dasselbe `n` und `frac`
//!   (bitgleich), denn die Erkennung ändert die Arithmetik nicht.
//! - Orte: die vier E1-Orte (Seepferdchental, Kardioidenspitze, Kardioidenrand, Ansatz der
//!   ⅓-Knospe; f64-Pfad) und tiefe Minibrot-Ränder (1e30 mit Newton gesucht, K5 m1e97, K5 m2e333;
//!   mit BLA, f64 bzw. gemischter Pfad).

use std::sync::atomic::AtomicBool;

use fz_core::bla::{self, BlaOptions};
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::reference::{self, OrbitOptions, PeriodStop};
use fz_core::render::{DeepContext, DeepOptions, deep_tile};
use fz_core::types::{RawImage, flags};
use fz_core::{FormulaId, Location, RefPoint};

struct Res {
    false_pos: usize,
    escaped_diff: usize,
    interior_truth: usize,
    detected: usize,
    total: usize,
    steps_det: u64,
    steps_plain: u64,
}

fn render(loc: &Location, w: u32, h: u32, r: &reference::Reference, use_bla: bool, interior: bool) -> (RawImage, u64) {
    let frame = FrameSpec::new(loc, w, h);
    let table = if use_bla { bla::build(&r.orbit, bla::dc_max_for(&frame, r), &BlaOptions::CPU_F64) } else { None };
    let ctx = DeepContext::with_options(&frame, r, DeepOptions { bla: vec![table.as_ref()], interior, ..Default::default() });
    let cancel = AtomicBool::new(false);
    let (img, st) = deep_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    (img, st.steps + st.bla_jumps)
}

/// `nucleus`: Referenz auf einem Minibrot-Kern (Punkt, Periode) statt der Mitte. Ohne Kern muss
/// `10 × max_iter` unter der Speichergrenze des Orbits (2^25) bleiben, sonst rebasen die Pixel am
/// Ende des gekürzten Orbits mit makroskopischem `δz` und verlieren `δc` (keine Wahrheit mehr).
fn check(name: &str, loc: &Location, w: u32, h: u32, use_bla: bool, nucleus: Option<(&Location, u32)>) -> Res {
    let cancel = AtomicBool::new(false);
    let mut long = loc.clone();
    long.max_iter = loc.max_iter * 10;
    let mut l = long.clone();
    l.ensure_precision(h);
    let bits = fz_core::location::bits_for_zoom(l.zoom_log2, h) + 40;
    let r = match nucleus {
        Some((nl, p)) => {
            let pt = RefPoint::center_of(nl).with_frac_bits(bits.max(nl.frac_bits));
            let opts = OrbitOptions { stop: PeriodStop::Nucleus { period: p }, ..OrbitOptions::new(long.max_iter) };
            let r = reference::compute(loc.formula, &pt, &l, &opts, &cancel, &no_progress).expect("Referenz");
            assert_eq!(r.orbit.period, Some(p), "{name}: Kern-Referenz");
            r
        }
        None => {
            assert!(long.max_iter < reference::DEFAULT_MAX_ORBIT_LEN, "{name}: Wahrheit zu lang");
            let pt = RefPoint::center_of(&l).with_frac_bits(bits);
            let opts = OrbitOptions { stop: PeriodStop::None, ..OrbitOptions::new(long.max_iter) };
            reference::compute(loc.formula, &pt, &l, &opts, &cancel, &no_progress).expect("Referenz")
        }
    };
    let (det, steps_det) = render(loc, w, h, &r, use_bla, true);
    let (plain, steps_plain) = render(loc, w, h, &r, use_bla, false);
    let (truth, _) = render(&long, w, h, &r, use_bla, false);
    let mut res = Res { false_pos: 0, escaped_diff: 0, interior_truth: 0, detected: 0, total: det.pixels.len(), steps_det, steps_plain };
    for ((d, p), t) in det.pixels.iter().zip(&plain.pixels).zip(&truth.pixels) {
        if t.flags & flags::INTERIOR != 0 {
            res.interior_truth += 1;
        }
        if d.flags & flags::INTERIOR_EARLY != 0 {
            assert!(d.flags & flags::INTERIOR != 0, "INTERIOR_EARLY ohne INTERIOR");
            res.detected += 1;
            if t.flags & flags::ESCAPED != 0 {
                if res.false_pos < 12 {
                    println!("  falsch-positiv: erkannt bei n = {}, Wahrheit entkommt bei n = {} (+{:.3})", d.n, t.n, t.frac);
                }
                res.false_pos += 1;
            }
        } else if d != p {
            res.escaped_diff += 1;
        }
    }
    println!(
        "{name}: {}×{} max_iter {}: innen (Wahrheit) {:.1} %, erkannt {} von {} innen, falsch-positiv {}, andere Pixel {}, Schritte {:.1} % von ohne",
        w,
        h,
        loc.max_iter,
        100.0 * res.interior_truth as f64 / res.total as f64,
        res.detected,
        res.interior_truth,
        res.false_pos,
        res.escaped_diff,
        100.0 * res.steps_det as f64 / res.steps_plain.max(1) as f64
    );
    res
}

fn loc(re: &str, im: &str, half_height: f64, max_iter: u64) -> Location {
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, re, im, (2.0 / half_height).log2()).unwrap();
    l.max_iter = max_iter;
    l
}

fn k5(text: &str, zoom_log10: f64, max_iter: u64) -> Location {
    let coord = |which: &str| {
        text.lines().find_map(|l| l.trim().strip_prefix(&format!("{which}=")).map(str::to_string)).unwrap_or_default()
    };
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, &coord("re"), &coord("im"), zoom_log10 * 10f64.log2()).unwrap();
    l.max_iter = max_iter;
    l
}

#[test]
fn e1_places_have_no_false_positives() {
    let t = (1.0f64).sin_cos();
    let (s1, c1) = t;
    // Kardioidenrand bei t = 1 rad: c = e^{it}/2 − e^{2it}/4
    let (s2, c2) = (2.0f64).sin_cos();
    let edge = (0.5 * c1 - 0.25 * c2, 0.5 * s1 - 0.25 * s2);
    let places = [
        ("Seepferdchental 2e-7", loc("-0.7436438870371587", "0.1318259042053120", 2e-7, 20_000)),
        ("Kardioidenspitze 2e-3", loc("0.25", "0", 2e-3, 20_000)),
        ("Kardioidenrand 1e-4", loc(&format!("{:.17}", edge.0), &format!("{:.17}", edge.1), 1e-4, 20_000)),
        ("Ansatz 1/3-Knospe 1e-4", loc("-0.125", "0.649519052838329", 1e-4, 20_000)),
    ];
    for (name, l) in &places {
        let r = check(name, l, 96, 54, false, None);
        assert_eq!(r.false_pos, 0, "{name}: falsch-positive Pixel");
        assert_eq!(r.escaped_diff, 0, "{name}: Pixel ohne Erkennung verändert");
    }
}

#[test]
fn deep_minibrot_edges_have_no_false_positives() {
    // K5-Orte (Minibrot-Kerne): das ganze Minibrot im Bild (halbe Höhe 1,5 × Größe), etwas neben
    // den Kern geschoben, damit Rand und Außen im Bild sind
    let n97 = k5(include_str!("../../fz-engine/bench/m1e97.txt"), (2.0 / (1.5 * 3.745e-98f64)).log10(), 2_000_000);
    let mut m97 = n97.clone();
    m97.center_on_pixel(56.0, 24.0, 96, 54);
    let n333 = k5(include_str!("../../fz-engine/bench/m2e333.txt"), 334.0 + (2.0 / (1.5 * 1.636f64)).log10(), 6_000_000);
    let mut m333 = n333.clone();
    m333.center_on_pixel(36.0, 16.0, 64, 36);
    for (name, l, w, h, nuc) in [("m1e97 Rand", &m97, 96u32, 54u32, (&n97, 20353u32)), ("m2e333 Rand", &m333, 64, 36, (&n333, 162952))] {
        let r = check(name, l, w, h, true, Some(nuc));
        assert_eq!(r.false_pos, 0, "{name}: falsch-positive Pixel");
        assert_eq!(r.escaped_diff, 0, "{name}: Pixel ohne Erkennung verändert");
        assert!(r.detected > 0, "{name}: nichts erkannt");
    }
}

/// Zyklus-Schleife (P5 §1.7, Abnahme 5): Referenz im Inneren des Minibrots m1e97 (Periode 20353),
/// Kern außerhalb des Bildes. Der Orbit endet mit Schleife weit vor `max_iter`; Pixel, die über das
/// Ende hinaus laufen, liefern dieselben Ergebnisse wie mit der vollen Referenz.
#[test]
fn reference_cycle_loop_inside_minibrot() {
    let cancel = AtomicBool::new(false);
    let size = 3.745e-98f64;
    let (w, h) = (96u32, 54u32);
    for (frac, half) in [(0.15f64, 0.04f64), (0.15, 0.12), (0.2, 0.35)] {
        let mut l = k5(include_str!("../../fz-engine/bench/m1e97.txt"), (2.0 / (half * size)).log10(), 2_000_000);
        l.ensure_precision(h);
        // Mitte = Kern + frac·Größe (im Inneren der Hauptkardioide des Minibrots)
        let off = fz_core::CFexp::new(frac * size, 0.0, 0);
        l.add_offset(off);
        let frame = FrameSpec::new(&l, w, h);
        let bits = fz_core::location::bits_for_zoom(l.zoom_log2, h) + 40;
        let pt = RefPoint::center_of(&l).with_frac_bits(bits);
        let t0 = std::time::Instant::now();
        let with = reference::compute(
            l.formula,
            &pt,
            &l,
            &OrbitOptions { cycle_spacing_log2: Some(frame.spacing_log2()), ..OrbitOptions::new(l.max_iter) },
            &cancel,
            &no_progress,
        )
        .unwrap();
        let t_with = t0.elapsed().as_secs_f64();
        let t0 = std::time::Instant::now();
        let plain = reference::compute(l.formula, &pt, &l, &OrbitOptions::new(l.max_iter), &cancel, &no_progress).unwrap();
        let t_plain = t0.elapsed().as_secs_f64();
        let c = with.orbit.cycle.expect("Zyklus-Schleife erwartet");
        println!(
            "Referenz bei {frac}·Größe, halbe Höhe {half}·Größe: Schleife n₀ = {}, L = {} (Länge {} statt {}), |Δ| = 2^{:.1}; {:.2} s statt {:.2} s",
            c.start,
            c.len,
            with.orbit.z.len(),
            plain.orbit.z.len(),
            c.delta.log2_abs(),
            t_with,
            t_plain
        );
        assert!(with.orbit.z.len() * 4 < plain.orbit.z.len());
        assert_eq!(c.len as u64 % 20353, 0, "Schleife kein Vielfaches der Periode");
        for interior in [false, true] {
            let (a, _) = render(&l, w, h, &with, true, interior);
            let (b, _) = render(&l, w, h, &plain, true, interior);
            let mut diff = 0;
            let mut past = 0;
            let mut dfrac = 0.0f32;
            for (p, q) in a.pixels.iter().zip(&b.pixels) {
                if p.n as usize > with.orbit.z.len() {
                    past += 1;
                }
                // Entkommene Pixel: gleiches n; innen: gleiche Einstufung (der Index der Erkennung darf
                // abweichen, weil die BLA-Sprünge mit der kürzeren Referenz anders enden)
                // (`frac` darf in den letzten Bits abweichen: δz + Δ wird gerundet)
                let esc = |f: u32| f & flags::ESCAPED != 0;
                if esc(p.flags) != esc(q.flags) || (esc(p.flags) && p.n != q.n) {
                    diff += 1;
                }
                if esc(p.flags) && p.n == q.n {
                    dfrac = dfrac.max((p.frac - q.frac).abs());
                }
            }
            println!("  Innenerkennung {interior}: {past} Pixel über das Schleifenende hinaus, {diff} mit anderem Ergebnis, größtes |Δfrac| {dfrac:.1e}");
            assert_eq!(diff, 0, "Schleife ändert Ergebnisse");
        }
    }
}
