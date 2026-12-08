//! Einfache Färbung wie render.py (geglättete Iterationszahl, log-Skala, zyklische Palette).

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use crate::render::PixelOut;

const PALETTE: [[f64; 3]; 5] = [
    [0.0, 7.0, 100.0],
    [32.0, 107.0, 203.0],
    [237.0, 255.0, 255.0],
    [255.0, 170.0, 0.0],
    [0.0, 2.0, 0.0],
];

fn palette(t: f64) -> [u8; 3] {
    let k = PALETTE.len() as f64;
    let pos = t.rem_euclid(1.0) * k;
    let i = pos.floor() as usize % PALETTE.len();
    let f = pos - pos.floor();
    let a = PALETTE[i];
    let b = PALETTE[(i + 1) % PALETTE.len()];
    let mut out = [0u8; 3];
    for c in 0..3 {
        out[c] = (a[c] * (1.0 - f) + b[c] * f).round().clamp(0.0, 255.0) as u8;
    }
    out
}

pub fn write_png(path: &Path, px: &[PixelOut], width: usize, height: usize, density: f64) -> std::io::Result<()> {
    let mu_min = px.iter().filter(|p| p.n >= 0).map(|p| p.mu as f64).fold(f64::INFINITY, f64::min);
    let mut rgb = Vec::with_capacity(width * height * 3);
    for p in px {
        if p.n < 0 {
            rgb.extend_from_slice(&[0, 0, 0]);
        } else {
            let t = (1.0 + (p.mu as f64 - mu_min).max(0.0)).ln() * density;
            rgb.extend_from_slice(&palette(t));
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let w = BufWriter::new(File::create(path)?);
    let mut enc = png::Encoder::new(w, width as u32, height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(&rgb).map_err(std::io::Error::other)?;
    Ok(())
}
