//! Stripe-Färbung (P5, Entwurf `docs/entwurf/v2-funktionen.md` §5.5, Abnahme 1 und 4):
//! - BLA ein gegen aus (CPU, ε = 2^-40): mittleres `|Δ stripe| < 1e-3`, größtes `< 1e-2` über die
//!   Pixel mit gleichem `n` (nicht chaotisch);
//! - in der Tiefe zeigt „gleitend“ ein Muster (Streuung > 0,1), „klassisch“ ist blass.

use std::sync::atomic::AtomicBool;

use fz_core::bla::{self, BlaOptions};
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::reference::{self, OrbitOptions, PeriodStop};
use fz_core::render::{DeepContext, DeepOptions, deep_tile_aux};
use fz_core::stripe::StripeParams;
use fz_core::types::flags;
use fz_core::{FormulaId, Location, RefPoint};

fn k5(text: &str, zoom_log10: f64, max_iter: u64) -> Location {
    let coord = |which: &str| text.lines().find_map(|l| l.trim().strip_prefix(&format!("{which}=")).map(str::to_string)).unwrap_or_default();
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, &coord("re"), &coord("im"), zoom_log10 * 10f64.log2()).unwrap();
    l.max_iter = max_iter;
    l
}

fn run(name: &str, loc: &Location, nucleus: Option<(&Location, u32)>, pattern: bool) {
    let (w, h) = (96u32, 54u32);
    let cancel = AtomicBool::new(false);
    let mut l = loc.clone();
    l.ensure_precision(h);
    let bits = fz_core::location::bits_for_zoom(l.zoom_log2, h) + 40;
    let r = match nucleus {
        Some((nl, p)) => {
            let o = OrbitOptions { stop: PeriodStop::Nucleus { period: p }, ..OrbitOptions::new(loc.max_iter) };
            reference::compute(loc.formula, &RefPoint::center_of(nl).with_frac_bits(bits.max(nl.frac_bits)), &l, &o, &cancel, &no_progress).unwrap()
        }
        None => reference::compute(loc.formula, &RefPoint::center_of(&l).with_frac_bits(bits), &l, &OrbitOptions::new(loc.max_iter), &cancel, &no_progress).unwrap(),
    };
    let frame = FrameSpec::new(loc, w, h);
    let table = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions::CPU_F64);
    let render = |sp: StripeParams, with_bla: bool| {
        let ctx = DeepContext::with_options(
            &frame,
            &r,
            DeepOptions { bla: vec![if with_bla { table.as_ref() } else { None }], stripe: Some(sp), ..Default::default() },
        );
        deep_tile_aux(&ctx, &frame.full_tile(), &cancel, &no_progress).unwrap()
    };
    let mut sds = Vec::new();
    for sp in [
        StripeParams { density: 5, alpha_log2: 3 },
        StripeParams { density: 5, alpha_log2: 4 },
        StripeParams { density: 5, alpha_log2: 6 },
        StripeParams { density: 5, alpha_log2: 0 },
    ] {
        let (a, aa, sta) = render(sp, true);
        let (b, ab, _) = render(sp, false);
        let (mut sum, mut max, mut cnt) = (0.0f64, 0.0f64, 0usize);
        let mut vals = Vec::new();
        for i in 0..a.pixels.len() {
            let (p, q) = (a.pixels[i], b.pixels[i]);
            assert_eq!(p.flags & flags::ESCAPED, q.flags & flags::ESCAPED);
            // gleiche Bahn am Ende (gleiches n und frac; sonst präzisionschaotisch)
            if p.flags & flags::ESCAPED != 0 && p.n == q.n && (p.frac - q.frac).abs() < 1e-4 {
                let d = (aa[i].stripe - ab[i].stripe).abs() as f64;
                sum += d;
                max = max.max(d);
                cnt += 1;
                vals.push(aa[i].stripe as f64);
            }
        }
        let mean = vals.iter().sum::<f64>() / vals.len().max(1) as f64;
        let sd = (vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len().max(1) as f64).sqrt();
        let mode = if sp.classic() { "klassisch".to_string() } else { format!("gleitend α=2^-{}", sp.alpha_log2) };
        eprintln!(
            "[stripe] {name} {mode}: {cnt} Pixel, |Δ| BLA ein/aus mittel {:.2e}, größtes {max:.2e}; Streuung {sd:.3}; BLA-Sprünge {}",
            sum / cnt.max(1) as f64,
            sta.bla_jumps
        );
        assert!(cnt > 50, "{name}: zu wenige vergleichbare Pixel");
        assert!(sum / (cnt as f64) < 1e-3 && max < 1e-2, "{name} {mode}: BLA verändert Stripe");
        sds.push((sp, sd));
    }
    if pattern {
        // „gleitend“ (α = 2^-4, Standard) zeigt in der Tiefe ein Muster, „klassisch“ verblasst
        let g = sds.iter().find(|(p, _)| p.alpha_log2 == 4).unwrap().1;
        let k = sds.iter().find(|(p, _)| p.classic()).unwrap().1;
        assert!(g > 0.05 && g > 3.0 * k, "{name}: gleitend {g:.3} gegen klassisch {k:.3}");
    }
}

#[test]
fn stripe_bla_on_off_and_pattern() {
    let mut s30 = Location::from_decimal(FormulaId::Mandelbrot, "0.3975761038683034281884754389763", "0.3511031264362988490554857389257", 100.0).unwrap();
    s30.max_iter = 16_000;
    run("Mandelbrot 1e30", &s30, None, false);
    let n97 = k5(include_str!("../../fz-engine/bench/m1e97.txt"), (2.0 / (1.5 * 3.745e-98f64)).log10(), 200_000);
    let mut m97 = n97.clone();
    m97.center_on_pixel(56.0, 24.0, 96, 54);
    run("m1e97", &m97, Some((&n97, 20353)), true);
    // 1e300: Misiurewicz-Punkt i (wie deep_all), kurze Bahnen
    let mut m300 = Location::from_decimal(FormulaId::Mandelbrot, "0", "1", 997.0).unwrap();
    m300.max_iter = 4000;
    run("Misiurewicz i 1e300", &m300, None, false);
}

/// Diagnose (nur gezielt): Glätte des Stripe-Werts nahe dem Minibrot m2e333 bei 1e333. Eine Zeile
/// Teilpixel (1/32 Bildpixel der 720p-Ansicht) mit und ohne BLA.
#[test]
#[ignore]
fn stripe_smoothness_m2e333() {
    // wie die Ansicht der Oberfläche: Zoom 2^(333·log2 10 − 1)
    let n333 = k5(include_str!("../../fz-engine/bench/m2e333.txt"), 333.0 - 2f64.log10(), 2_000_000);
    let mut l = n333.clone();
    let px: f64 = std::env::var("FZ_PX").ok().and_then(|v| v.parse().ok()).unwrap_or(300.0);
    let py: f64 = std::env::var("FZ_PY").ok().and_then(|v| v.parse().ok()).unwrap_or(200.0);
    l.center_on_pixel(px, py, 1280, 720);
    let zoom_in: f64 = std::env::var("FZ_ZOOM_IN").ok().and_then(|v| v.parse().ok()).unwrap_or(5.0);
    l.zoom_log2 += zoom_in;
    let (w, h) = (64u32, 8u32);
    let cancel = AtomicBool::new(false);
    l.ensure_precision(h);
    let bits = fz_core::location::bits_for_zoom(l.zoom_log2, h) + 40;
    let o = OrbitOptions { stop: PeriodStop::Nucleus { period: 162952 }, ..OrbitOptions::new(l.max_iter) };
    let r = reference::compute(l.formula, &RefPoint::center_of(&n333).with_frac_bits(bits.max(n333.frac_bits)), &l, &o, &cancel, &no_progress).unwrap();
    let frame = FrameSpec::new(&l, w, h);
    let table = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions::CPU_F64);
    for with_bla in [true, false] {
        let ctx = DeepContext::with_options(
            &frame,
            &r,
            DeepOptions { bla: vec![if with_bla { table.as_ref() } else { None }], stripe: Some(StripeParams::default()), ..Default::default() },
        );
        let (img, aux, _) = deep_tile_aux(&ctx, &frame.full_tile(), &cancel, &no_progress).unwrap();
        let row = 4usize;
        let line: Vec<String> = (0..w as usize)
            .map(|x| {
                let i = row * w as usize + x;
                format!("{}+{:.2}:{:.3}", img.pixels[i].n, img.pixels[i].frac, aux[i].stripe)
            })
            .collect();
        eprintln!("BLA {with_bla}: {}", line.join(" "));
    }
}
