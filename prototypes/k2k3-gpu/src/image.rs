//! PNG-Ausgabe (png-Crate, MIT/Apache): Färbung wie k5/render.py und Differenzbilder GPU gegen CPU.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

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

/// Pixelergebnis: n (-1 innen, -2 noch nicht fertig) und Bruchteil der geglätteten Zahl.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Px {
    pub n: i64,
    pub frac: f32,
}

impl Px {
    pub fn mu(&self) -> f64 {
        self.n as f64 + self.frac as f64
    }
}

pub fn mu_min(px: &[Px]) -> f64 {
    px.iter().filter(|p| p.n >= 0).map(|p| p.mu()).fold(f64::INFINITY, f64::min)
}

fn write_rgb(path: &Path, rgb: &[u8], width: usize, height: usize) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let w = BufWriter::new(File::create(path)?);
    let mut enc = png::Encoder::new(w, width as u32, height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(rgb).map_err(std::io::Error::other)?;
    Ok(())
}

/// Färbung wie render.py; `mmin` = gemeinsames Minimum (damit GPU- und CPU-Bild gleich gefärbt sind).
/// Noch nicht fertige Pixel (n = -2) erscheinen grau.
pub fn write_png(path: &Path, px: &[Px], width: usize, height: usize, density: f64, mmin: f64) -> std::io::Result<()> {
    let mut rgb = Vec::with_capacity(width * height * 3);
    for p in px {
        if p.n == -1 {
            rgb.extend_from_slice(&[0, 0, 0]);
        } else if p.n < -1 {
            rgb.extend_from_slice(&[96, 96, 96]);
        } else {
            let t = (1.0 + (p.mu() - mmin).max(0.0)).ln() * density;
            rgb.extend_from_slice(&palette(t));
        }
    }
    write_rgb(path, &rgb, width, height)
}

/// Differenzbild GPU gegen CPU. Ohne Chaos-Klassen: grau = gleich (|Δμ| < 0,01), gelb = |Δμ| 0,01…1
/// bei gleichem n, orange = |Δn| = 1, rot = |Δn| > 1 oder innen/außen vertauscht.
/// Mit Chaos-Klassen (nur Pixel mit anderem n): dunkelgelb = Wahrheit schon bei ±1e-4 px
/// instabil, orange = erst bei ±1e-2 px, ROT = stabil (echter Fehler).
pub fn write_diff_png(path: &Path, gpu: &[Px], cpu: &[Px], width: usize, height: usize, cls: Option<&[u8]>) -> std::io::Result<()> {
    let mut rgb = Vec::with_capacity(width * height * 3);
    for (k, (g, c)) in gpu.iter().zip(cpu).enumerate() {
        let col: [u8; 3] = if g.n == c.n {
            if g.n < 0 || (g.mu() - c.mu()).abs() < 0.01 {
                let v = if g.n < 0 { 20 } else { 110 };
                [v, v, v]
            } else if cls.is_some() {
                [130, 130, 90]
            } else {
                [230, 220, 40]
            }
        } else if let Some(cl) = cls {
            match cl[k] {
                2 => [150, 140, 30],
                1 => [240, 140, 0],
                _ => [255, 0, 0],
            }
        } else if g.n >= 0 && c.n >= 0 && (g.n - c.n).abs() == 1 {
            [255, 140, 0]
        } else {
            [230, 20, 20]
        };
        rgb.extend_from_slice(&col);
    }
    write_rgb(path, &rgb, width, height)
}
