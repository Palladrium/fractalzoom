//! Programmsymbol (Fenster, Taskleiste, „Über Fractalzoom“): zur Laufzeit gerechnet – ein Apfelmännchen
//! im Verlauf „Nachtgold“ auf einem abgerundeten Quadrat. Keine Bilddatei, keine fremde Grafik.

use eframe::egui;

/// Kantenlänge des Symbols in Pixeln (Windows verkleinert für Titelleiste und Taskleiste).
pub const SIZE: u32 = 64;

/// Symbol als RGBA (nicht vormultipliziert), `size × size`.
pub fn rgba(size: u32) -> Vec<u8> {
    let lut = fz_color::presets::default_gradient().lut();
    let s = size as f64;
    let ss = 4u32; // 4×4 Teilpixel je Pixel
    let radius = s * 0.22; // Ecken
    let bg = [10.0f64, 14.0, 32.0];
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0f64; 3];
            let mut cover = 0.0f64;
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = x as f64 + (sx as f64 + 0.5) / ss as f64;
                    let py = y as f64 + (sy as f64 + 0.5) / ss as f64;
                    if !inside_rounded(px, py, s, radius) {
                        continue;
                    }
                    cover += 1.0;
                    // Ausschnitt: ganzes Apfelmännchen, leicht nach links versetzt
                    let cr = -0.62 + (px / s - 0.5) * 2.9;
                    let ci = (py / s - 0.5) * 2.9;
                    let c = match escape(cr, ci, 200) {
                        None => [0.0, 0.0, 0.0],
                        Some(v) => {
                            let t = ((1.0 + v).ln() * 0.55 + 0.1).fract();
                            let e = lut[((t * lut.len() as f64) as usize).min(lut.len() - 1)];
                            // dunkler Rand nach außen: die Figur hebt sich vom Hintergrund ab
                            let k = (v / 6.0).clamp(0.0, 1.0);
                            [
                                bg[0] + (e[0] as f64 - bg[0]) * k,
                                bg[1] + (e[1] as f64 - bg[1]) * k,
                                bg[2] + (e[2] as f64 - bg[2]) * k,
                            ]
                        }
                    };
                    for ch in 0..3 {
                        acc[ch] += srgb_to_lin(c[ch]);
                    }
                }
            }
            let i = ((y * size + x) * 4) as usize;
            if cover > 0.0 {
                for ch in 0..3 {
                    out[i + ch] = lin_to_srgb(acc[ch] / cover);
                }
            }
            out[i + 3] = (cover / (ss * ss) as f64 * 255.0).round() as u8;
        }
    }
    out
}

/// Symbol für `ViewportBuilder::with_icon`.
pub fn icon_data() -> egui::IconData {
    egui::IconData { rgba: rgba(SIZE), width: SIZE, height: SIZE }
}

/// Fluchtzeit mit Glättung (`None`: innen).
fn escape(cr: f64, ci: f64, max: u32) -> Option<f64> {
    let (mut x, mut y) = (0.0f64, 0.0f64);
    for n in 0..max {
        let x2 = x * x;
        let y2 = y * y;
        if x2 + y2 > 256.0 {
            let nu = n as f64 + 1.0 - ((x2 + y2).ln() * 0.5).ln() / std::f64::consts::LN_2;
            return Some(nu.max(0.0));
        }
        y = 2.0 * x * y + ci;
        x = x2 - y2 + cr;
    }
    None
}

fn inside_rounded(px: f64, py: f64, s: f64, r: f64) -> bool {
    let cx = px.clamp(r, s - r);
    let cy = py.clamp(r, s - r);
    let (dx, dy) = (px - cx, py - cy);
    dx * dx + dy * dy <= r * r
}

fn srgb_to_lin(c: f64) -> f64 {
    let c = c / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn lin_to_srgb(l: f64) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let v = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_shape_and_transparent_corners() {
        let img = rgba(SIZE);
        assert_eq!(img.len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(img[3], 0, "Ecke oben links durchsichtig");
        let mid = ((SIZE / 2 * SIZE + SIZE / 2) * 4) as usize;
        assert_eq!(img[mid + 3], 255);
        // farbig, nicht einfarbig
        let distinct: std::collections::HashSet<[u8; 3]> =
            img.chunks(4).filter(|p| p[3] == 255).map(|p| [p[0], p[1], p[2]]).collect();
        assert!(distinct.len() > 50, "{}", distinct.len());
    }
}
