//! Shared helpers for the fz-core integration tests.
#![allow(dead_code)]

pub mod truth;

use std::sync::atomic::AtomicBool;

use fz_core::bla::{self, BlaOptions};
use fz_core::formula::{ComputePath, FormulaId};
use fz_core::frame::{FrameSpec, Tile, no_progress};
use fz_core::reference::{self, AutoOptions, Reference};
use fz_core::render::{DeepContext, TileStats, deep_tile, standard_tile};
use fz_core::types::{RawImage, flags};

/// Renders a tile over the path the engine would use: deep formulas (parameter plane) via
/// auto reference + BLA + deep path, everything else via the standard path.
pub fn render(frame: &FrameSpec, tile: &Tile) -> (RawImage, TileStats, Option<Reference>) {
    let cancel = AtomicBool::new(false);
    let loc = frame.location;
    if loc.formula.info().path == ComputePath::Deep && loc.julia.is_none() {
        let r = reference::auto_reference(frame, &AutoOptions::default(), &cancel, &no_progress).unwrap();
        let t = bla::build(&r.orbit, bla::dc_max_for(frame, &r), &BlaOptions::CPU_F64);
        let ctx = DeepContext::new(frame, &r, t.as_ref());
        let (img, st) = deep_tile(&ctx, tile, &cancel, &no_progress).unwrap();
        (img, st, Some(r))
    } else {
        let (img, st) = standard_tile(frame, tile, &cancel, &no_progress).unwrap();
        (img, st, None)
    }
}

/// All deep formulas.
pub fn deep_formulas() -> Vec<FormulaId> {
    FormulaId::all().filter(|f| f.info().path == ComputePath::Deep).collect()
}

/// Simple false-colour mapping for visual checks.
pub fn colorize(img: &RawImage) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.pixels.len() * 3);
    for p in &img.pixels {
        let rgb = if p.flags & flags::INTERIOR != 0 {
            [0.0, 0.0, 0.0]
        } else if p.flags & flags::LYAPUNOV != 0 {
            let l = p.de as f64;
            if l < 0.0 {
                let t = (-l).min(2.0) / 2.0;
                [0.2 + 0.8 * t, 0.15 + 0.7 * t, 0.0]
            } else {
                let t = l.min(1.0);
                [0.0, 0.1 * (1.0 - t), 0.3 + 0.5 * (1.0 - t)]
            }
        } else if p.flags & flags::CONVERGED != 0 {
            let k = flags::root_index(p.flags) as f64;
            let v = p.n as f64 + p.frac as f64;
            let shade = (-0.06 * v).exp() * 0.85 + 0.15;
            let h = (k * 0.618034).fract();
            hue(h).map(|c| c * shade)
        } else if p.flags & flags::ESCAPED != 0 {
            let v = p.n as f64 + p.frac as f64;
            let t = (1.0 + v).ln() * 0.9;
            let mut c = [
                0.5 + 0.5 * (std::f64::consts::TAU * (t + 0.0)).cos(),
                0.5 + 0.5 * (std::f64::consts::TAU * (t + 0.15)).cos(),
                0.5 + 0.5 * (std::f64::consts::TAU * (t + 0.3)).cos(),
            ];
            if p.flags & flags::DE_VALID != 0 {
                let k = (p.de as f64 / 1.5).clamp(0.0, 1.0).sqrt();
                c = c.map(|x| x * k);
            }
            c
        } else {
            [1.0, 0.0, 1.0] // pending / unknown
        };
        out.extend(rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
    }
    out
}

fn hue(h: f64) -> [f64; 3] {
    let f = |o: f64| (0.5 + 0.5 * (std::f64::consts::TAU * (h + o)).cos()).clamp(0.0, 1.0);
    [f(0.0), f(2.0 / 3.0), f(1.0 / 3.0)]
}

pub fn write_png(path: &std::path::Path, w: u32, h: u32, rgb: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgb).unwrap();
}

/// Output directory below the workspace target dir.
pub fn out_dir(name: &str) -> std::path::PathBuf {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").join(name);
    std::fs::create_dir_all(&d).unwrap();
    d
}
