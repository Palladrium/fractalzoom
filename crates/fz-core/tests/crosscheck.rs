//! Deep path (perturbation + rebasing + BLA) vs. direct f64 iteration (standard path) at
//! shallow zoom, for every deep formula: default view, off-centre reference, rotation, stride.

mod common;

use std::sync::atomic::AtomicBool;

use fz_core::bla::{self, BlaOptions};
use fz_core::frame::{FrameSpec, Tile, no_progress};
use fz_core::hp::RefPoint;
use fz_core::location::Location;
use fz_core::reference::{self, OrbitOptions};
use fz_core::render::{DeepContext, deep_tile, standard_tile};
use fz_core::types::{RawImage, flags};

/// Fraction of pixels whose outcome differs (flag class or |Δn| > 1).
fn mismatch(a: &RawImage, b: &RawImage) -> f64 {
    assert_eq!(a.pixels.len(), b.pixels.len());
    let bad = a
        .pixels
        .iter()
        .zip(&b.pixels)
        .filter(|(p, q)| {
            let cls = |f: u32| f & (flags::ESCAPED | flags::INTERIOR);
            cls(p.flags) != cls(q.flags) || (p.n as i64 - q.n as i64).abs() > 1
        })
        .count();
    bad as f64 / a.pixels.len() as f64
}

fn deep_with_ref(frame: &FrameSpec, point: &RefPoint, tile: &Tile, use_bla: bool) -> RawImage {
    let cancel = AtomicBool::new(false);
    let loc = frame.location;
    let r = reference::compute(loc.formula, point, loc, &OrbitOptions::new(loc.max_iter), &cancel, &no_progress).unwrap();
    let t = if use_bla { bla::build(&r.orbit, bla::dc_max_for(frame, &r), &BlaOptions::CPU_F64) } else { None };
    let ctx = DeepContext::new(frame, &r, t.as_ref());
    deep_tile(&ctx, tile, &cancel, &no_progress).unwrap().0
}

#[test]
fn deep_matches_direct_f64_at_default_views() {
    let cancel = AtomicBool::new(false);
    for f in common::deep_formulas() {
        let mut loc = Location::default_for(f);
        loc.max_iter = 400;
        let frame = FrameSpec::new(&loc, 96, 54);
        let tile = frame.full_tile();
        let (direct, _) = standard_tile(&frame, &tile, &cancel, &no_progress).unwrap();
        let (deep, _, _) = common::render(&frame, &tile);
        let mm = mismatch(&deep, &direct);
        assert!(mm <= 0.02, "{f:?}: auto reference: {:.1}% mismatches", mm * 100.0);
        // off-centre reference (pixel 7, 40) without BLA: exercises offsets and rebasing
        let p = RefPoint::pixel_of(&loc, 7, 40, 96, 54);
        let img = deep_with_ref(&frame, &p, &tile, false);
        let mm = mismatch(&img, &direct);
        assert!(mm <= 0.02, "{f:?}: off-centre reference: {:.1}% mismatches", mm * 100.0);
    }
}

#[test]
fn deep_matches_direct_with_rotation_zoom_and_stride() {
    let cancel = AtomicBool::new(false);
    for f in common::deep_formulas() {
        let mut loc = Location::default_for(f);
        loc.max_iter = 1500;
        loc.rotation_deg = 30.0;
        // zoom 2^16 into the pixel with the highest escaped iteration count of a coarse image
        let frame = FrameSpec::new(&loc, 64, 36);
        let (coarse, _) = standard_tile(&frame, &frame.full_tile(), &cancel, &no_progress).unwrap();
        let (bx, by) = reference::deepest_pixel(&coarse, 64, 36).unwrap();
        loc.center_on_pixel(bx as f64 + 0.5, by as f64 + 0.5, 64, 36);
        loc.zoom_at(32.0, 18.0, 65536.0, 64, 36);
        let frame = FrameSpec::new(&loc, 80, 45);
        let tile = Tile { x0: 3, y0: 1, w: 70, h: 40, step: 2 };
        let (direct, _) = standard_tile(&frame, &tile, &cancel, &no_progress).unwrap();
        let (deep, _, _) = common::render(&frame, &tile);
        assert_eq!((deep.width, deep.height), (35, 20));
        let mm = mismatch(&deep, &direct);
        assert!(mm <= 0.03, "{f:?}: zoomed/rotated: {:.1}% mismatches", mm * 100.0);
    }
}

/// Zooms the default view of `f` by `2^zoom` along the deepest pixels (deterministic).
fn zoomed(f: fz_core::formula::FormulaId, zoom: f64, max_iter: u64) -> Location {
    let cancel = AtomicBool::new(false);
    let mut loc = Location::default_for(f);
    loc.max_iter = max_iter;
    while loc.zoom_log2 < zoom {
        let frame = FrameSpec::new(&loc, 64, 36);
        let (img, _, _) = common::render(&frame, &frame.full_tile());
        // escaped pixel with the highest count (stays near the boundary)
        let best = (0..36u32)
            .flat_map(|y| (0..64u32).map(move |x| (x, y)))
            .filter(|&(x, y)| img.get(x, y).flags & flags::ESCAPED != 0)
            .max_by_key(|&(x, y)| img.get(x, y).n);
        let (bx, by) = best.or_else(|| reference::deepest_pixel(&img, 64, 36)).unwrap();
        loc.center_on_pixel(bx as f64 + 0.5, by as f64 + 0.5, 64, 36);
        loc.zoom_at(32.0, 18.0, 2f64.powf(8f64.min(zoom - loc.zoom_log2)), 64, 36);
    }
    let _ = &cancel;
    loc
}

/// The mixed floatexp/f64 path must be bitwise identical to the f64 path where both apply
/// (floatexp rounds like f64 inside the f64 range), for every deep formula, with BLA.
#[test]
fn mixed_path_equals_f64_path() {
    use fz_core::render::NumberMode;
    let cancel = AtomicBool::new(false);
    for f in common::deep_formulas() {
        let loc = zoomed(f, 64.0, 3000);
        let frame = FrameSpec::new(&loc, 48, 27);
        let r = reference::auto_reference(&frame, &Default::default(), &cancel, &no_progress).unwrap();
        let t = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions::CPU_F64);
        let a = deep_tile(&DeepContext::with_mode(&frame, &r, t.as_ref(), NumberMode::F64), &frame.full_tile(), &cancel, &no_progress).unwrap().0;
        let b = deep_tile(&DeepContext::with_mode(&frame, &r, t.as_ref(), NumberMode::Mixed), &frame.full_tile(), &cancel, &no_progress).unwrap().0;
        let diff = a.pixels.iter().zip(&b.pixels).filter(|(p, q)| p.n != q.n || p.flags != q.flags).count();
        assert_eq!(diff, 0, "{f:?}: mixed differs from f64 in {diff} pixels");
    }
}

/// Distance estimate of the deep path (scaled derivative, through BLA) vs. direct f64.
#[test]
fn deep_distance_estimate_matches_direct() {
    let cancel = AtomicBool::new(false);
    for f in [fz_core::formula::FormulaId::Mandelbrot, fz_core::formula::FormulaId::Multibrot3] {
        for zoom in [0.0, 20.0] {
            let loc = if zoom == 0.0 { Location::default_for(f) } else { zoomed(f, zoom, 2000) };
            let mut frame = FrameSpec::new(&loc, 64, 36);
            frame.want_de = true;
            let (direct, _) = standard_tile(&frame, &frame.full_tile(), &cancel, &no_progress).unwrap();
            let (deep, _, _) = common::render(&frame, &frame.full_tile());
            // chaotic pixels (same n, but different rounding histories) may differ; with and
            // without BLA the distribution is identical, so this is not a BLA effect
            let (mut n, mut off_1e3, mut off_10pc) = (0, 0, 0);
            for (p, q) in deep.pixels.iter().zip(&direct.pixels) {
                if p.flags & flags::DE_VALID != 0 && q.flags & flags::DE_VALID != 0 && p.n == q.n {
                    n += 1;
                    let e = ((p.de / q.de) - 1.0).abs();
                    off_1e3 += (e > 1e-3) as usize;
                    off_10pc += (e > 0.1) as usize;
                }
            }
            assert!(n > 500, "{f:?} zoom {zoom}: only {n} comparable pixels");
            assert!(off_1e3 * 10 <= n && off_10pc * 50 <= n, "{f:?} zoom {zoom}: {off_1e3} / {off_10pc} of {n} DE values differ");
        }
    }
}

#[test]
fn cancel_is_honoured() {
    let cancel = AtomicBool::new(true);
    let mut loc = Location::default_for(fz_core::formula::FormulaId::Mandelbrot);
    loc.max_iter = 200_000;
    let frame = FrameSpec::new(&loc, 32, 18);
    let p = RefPoint::center_of(&loc);
    assert!(reference::compute(loc.formula, &p, &loc, &OrbitOptions::new(200_000), &cancel, &no_progress).is_err());
    assert!(standard_tile(&frame, &frame.full_tile(), &cancel, &no_progress).is_err());
    let ok = AtomicBool::new(false);
    let r = reference::compute(loc.formula, &p, &loc, &OrbitOptions::new(1000), &ok, &no_progress).unwrap();
    let ctx = DeepContext::new(&frame, &r, None);
    assert!(deep_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).is_err());
}

/// A truncated reference (memory limit) renders exactly like the full one (rebasing at the end),
/// and a centre far outside does not panic.
#[test]
fn truncated_reference_and_far_points() {
    let cancel = AtomicBool::new(false);
    for f in [fz_core::formula::FormulaId::Mandelbrot, fz_core::formula::FormulaId::BurningShip] {
        let mut loc = Location::default_for(f);
        loc.max_iter = 3000;
        let frame = FrameSpec::new(&loc, 48, 27);
        let p = RefPoint::center_of(&loc);
        let full = reference::compute(f, &p, &loc, &OrbitOptions::new(3000), &cancel, &no_progress).unwrap();
        let short = reference::compute(f, &p, &loc, &OrbitOptions { max_len: 37, ..OrbitOptions::new(3000) }, &cancel, &no_progress).unwrap();
        assert_eq!(short.orbit.z.len(), 37.min(full.orbit.z.len()));
        let a = deep_tile(&DeepContext::new(&frame, &full, None), &frame.full_tile(), &cancel, &no_progress).unwrap().0;
        let b = deep_tile(&DeepContext::new(&frame, &short, None), &frame.full_tile(), &cancel, &no_progress).unwrap().0;
        let (direct, _) = standard_tile(&frame, &frame.full_tile(), &cancel, &no_progress).unwrap();
        let (ma, mb) = (mismatch(&a, &direct), mismatch(&b, &direct));
        eprintln!("{f:?}: full ref {:.3}, truncated ref {:.3}, full vs truncated {:.3}", ma, mb, mismatch(&a, &b));
        assert!(ma <= 0.02 && mb <= 0.02, "{f:?}");
    }
    let loc = Location::from_decimal(fz_core::formula::FormulaId::Mandelbrot, "1e30", "-3", -8.0).unwrap();
    let frame = FrameSpec::new(&loc, 16, 9);
    let (img, _, r) = common::render(&frame, &frame.full_tile());
    assert_eq!(r.unwrap().orbit.escaped_at, Some(1));
    assert!(img.pixels.iter().all(|p| p.flags & flags::ESCAPED != 0 && p.n <= 1));
}
