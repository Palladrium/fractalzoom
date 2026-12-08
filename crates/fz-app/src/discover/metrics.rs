//! Bewertungsmaße für Bilder (Entdecken V2, Paket E-E; Entwurf `docs/entwurf/entdecken-v2.md` §3.9).
//! Reine Funktionen auf dem Rohbild (`RawImage`), ohne KI, schnell (CPU, wenige ms bei 720p).
//!
//! | Maß | Berechnung | Wirkung |
//! |---|---|---|
//! | Unruhe (V1) | Anteil der Nachbarpaare mit Sprung in log(n) oder innen/außen | Details vorhanden |
//! | Box-Dimension | Kantenmaske (Sprung oder DE < 1 Pixel), Kästen 2 … 64, Steigung | Bandpass 1,2–1,8, Schwerpunkt 1,3–1,5 (Spehar/Taylor; Bies 2016): weder leer noch Rauschen |
//! | Entropie | Histogramm von log(n) (64 Klassen, innen eigene Klasse), normiert | Abwechslung |
//! | Drehsymmetrie | Polarabtastung um die Bildmitte (Ringe 0,2–0,9 der halben Höhe, über die Ringbreite geglättet), Korrelation bei Drehung um 360°/m, m = 2 … 8 | Mandala-Formen, prüft „Form verdoppeln“ |
//!
//! Gesamtwert: `Unruhe^½ · Bandpass(Dimension) · Mischung · (1 + 0,3·Symmetrie) · (1 + 0,2·Struktur)`
//! (Gewichte sind Startwerte aus dem Entwurf; ein Nutzertest legt sie fest).

use fz_core::types::flags;
use fz_core::{RawImage, RawPixel};

/// Sprung im logarithmierten Wert, ab dem ein Nachbarpaar als „unruhig“ zählt.
pub const ROUGH: f32 = 0.06;

/// Wert eines Pixels für die Maße (`None` = innen).
pub fn value(p: &RawPixel) -> Option<f32> {
    if p.flags & flags::LYAPUNOV != 0 {
        return Some(p.de * 4.0);
    }
    if p.flags & flags::CONVERGED != 0 {
        // Grenzen zwischen Einzugsgebieten zählen als Detail
        return Some(flags::root_index(p.flags) as f32 * 3.0 + (1.0 + p.n as f32 + p.frac).ln());
    }
    if p.flags & flags::ESCAPED != 0 {
        return Some((1.0 + p.n as f32 + p.frac.max(0.0)).ln());
    }
    None
}

/// Iterationen relativ zum kleinsten Fluchtwert des Bildes (`n − n_min`): In großer Tiefe haben alle
/// Pixel Zehntausende Iterationen, Nachbarn unterscheiden sich aber nur um wenige; `log(1 + n)` wäre
/// dort fast konstant und jedes Bild „ruhig“ (gemessen in 10^75: Bildwert 0). Die Färbung macht es
/// genauso (`n_min` der Bildstatistik).
pub fn relative_to_min(raw: &RawImage) -> std::borrow::Cow<'_, RawImage> {
    let n_min = raw.pixels.iter().filter(|p| p.flags & flags::ESCAPED != 0).map(|p| p.n).min().unwrap_or(0);
    if n_min < 2 {
        return std::borrow::Cow::Borrowed(raw);
    }
    let mut out = raw.clone();
    for p in &mut out.pixels {
        if p.flags & flags::ESCAPED != 0 {
            p.n -= n_min - 1;
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Rechteck in Pixeln (`x1`, `y1` ausschließlich).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Region {
    pub fn full(raw: &RawImage) -> Region {
        Region { x0: 0, y0: 0, x1: raw.width as usize, y1: raw.height as usize }
    }

    pub fn width(&self) -> usize {
        self.x1.saturating_sub(self.x0)
    }

    pub fn height(&self) -> usize {
        self.y1.saturating_sub(self.y0)
    }

    /// Kachel `(tx, ty)` von `nx × ny`.
    pub fn tile(raw: &RawImage, tx: usize, ty: usize, nx: usize, ny: usize) -> Region {
        let (w, h) = (raw.width as usize, raw.height as usize);
        Region { x0: tx * w / nx, x1: (tx + 1) * w / nx, y0: ty * h / ny, y1: (ty + 1) * h / ny }
    }
}

fn rough_pair(a: Option<f32>, b: Option<f32>) -> bool {
    match (a, b) {
        (Some(u), Some(v)) => (u - v).abs() > ROUGH,
        (None, None) => false,
        _ => true, // Rand zur Innenfläche
    }
}

/// Kantenmaske des ganzen Bildes (Zeilen zuerst): Sprung zum rechten oder unteren Nachbarn, Übergang
/// innen/außen oder Distanzschätzung unter einem Pixel.
pub fn edge_mask(raw: &RawImage) -> Vec<bool> {
    let (w, h) = (raw.width as usize, raw.height as usize);
    let vals: Vec<Option<f32>> = raw.pixels.iter().map(value).collect();
    let mut m = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = &raw.pixels[i];
            let mut e = p.flags & flags::DE_VALID != 0 && p.de < 1.0 && p.flags & flags::ESCAPED != 0;
            if x + 1 < w && rough_pair(vals[i], vals[i + 1]) {
                e = true;
                m[i + 1] = true;
            }
            if y + 1 < h && rough_pair(vals[i], vals[i + w]) {
                e = true;
                m[i + w] = true;
            }
            if e {
                m[i] = true;
            }
        }
    }
    m
}

/// Box-Dimension der Maske (Breite `w`) im Bereich: Kastengrößen 2, 4, … bis 64 bzw. höchstens ein
/// Viertel der kleineren Bereichsseite; Steigung von `log N(s)` über `log(1/s)` (kleinste Quadrate).
/// `None` bei leerer Maske oder weniger als drei Kastengrößen.
pub fn box_dimension(mask: &[bool], w: usize, r: Region) -> Option<f32> {
    let side = r.width().min(r.height());
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut s = 2usize;
    while s <= 64 && s * 4 <= side.max(8) && s <= side {
        let (nx, ny) = (r.width() / s, r.height() / s);
        let mut n = 0u32;
        for by in 0..ny {
            for bx in 0..nx {
                let hit = (0..s).any(|dy| {
                    let row = (r.y0 + by * s + dy) * w + r.x0 + bx * s;
                    mask[row..row + s].iter().any(|&b| b)
                });
                n += hit as u32;
            }
        }
        if n == 0 {
            return None;
        }
        pts.push(((1.0 / s as f64).ln(), (n as f64).ln()));
        s *= 2;
    }
    if pts.len() < 3 {
        return None;
    }
    let k = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mx, my) = (sx / k, sy / k);
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (x, y) in &pts {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
    }
    (sxx > 0.0).then(|| (sxy / sxx) as f32)
}

/// Bandpass der Dimension: 1 zwischen 1,3 und 1,5; linear abfallend auf 0,1 bei 1,0 bzw. 1,9.
pub fn bandpass(dim: f32) -> f32 {
    if !dim.is_finite() {
        return 0.1;
    }
    if dim < 1.3 {
        (0.1 + 0.9 * (dim - 1.0) / 0.3).clamp(0.1, 1.0)
    } else if dim <= 1.5 {
        1.0
    } else {
        (1.0 - 0.9 * (dim - 1.5) / 0.4).clamp(0.1, 1.0)
    }
}

/// Normierte Entropie (0 … 1) der Werte `log(1 + n)` im Bereich: 64 gleich breite Klassen über
/// `[min, max]` der Werte, Innenpixel als eigene Klasse. Ein flaches Bild hat Entropie 0.
pub fn entropy(raw: &RawImage, r: Region) -> f32 {
    let w = raw.width as usize;
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            if let Some(v) = value(&raw.pixels[y * w + x]) {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    let mut hist = [0u32; 65];
    let span = (hi - lo).max(1e-6);
    let mut total = 0u32;
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            let b = match value(&raw.pixels[y * w + x]) {
                Some(v) => (((v - lo) / span) * 63.999) as usize,
                None => 64,
            };
            hist[b.min(64)] += 1;
            total += 1;
        }
    }
    if total == 0 {
        return 0.0;
    }
    let mut e = 0.0f64;
    for &c in &hist {
        if c > 0 {
            let p = c as f64 / total as f64;
            e -= p * p.ln();
        }
    }
    (e / 65f64.ln()) as f32
}

/// Unruhe (Anteil unruhiger Nachbarpaare) und Innenanteil im Bereich; große Bereiche werden mit
/// Schrittweite `step` ausgedünnt.
pub fn unrest(raw: &RawImage, r: Region, step: usize) -> (f32, f32) {
    let (w, h) = (raw.width as usize, raw.height as usize);
    let step = step.max(1);
    let (mut rough, mut pairs, mut interior, mut total) = (0u32, 0u32, 0u32, 0u32);
    let mut y = r.y0;
    while y < r.y1 {
        let mut x = r.x0;
        while x < r.x1 {
            let v = value(&raw.pixels[y * w + x]);
            total += 1;
            interior += v.is_none() as u32;
            if x + step < w {
                rough += rough_pair(v, value(&raw.pixels[y * w + x + step])) as u32;
                pairs += 1;
            }
            if y + step < h {
                rough += rough_pair(v, value(&raw.pixels[(y + step) * w + x])) as u32;
                pairs += 1;
            }
            x += step;
        }
        y += step;
    }
    if total == 0 || pairs == 0 {
        return (0.0, 0.0);
    }
    (rough as f32 / pairs as f32, interior as f32 / total as f32)
}

/// Zahl der Winkelschritte der Polarabtastung (durch 2 … 8 teilbar).
const ANGLES: usize = 840;

/// Polarabtastung um die Bildmitte: `rings` Ringe zwischen 0,2 und 0,9 der halben Bildhöhe, je Ring
/// über drei Radien innerhalb der Ringbreite gemittelt (Glättung wie im Entwurf, Experiment E1).
fn polar_rings(raw: &RawImage, rings: usize) -> Vec<Vec<f32>> {
    let (w, h) = (raw.width as usize, raw.height as usize);
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let hh = h as f64 / 2.0;
    // Innenwert: etwas über dem größten Fluchtwert
    let vin = raw.pixels.iter().filter_map(value).fold(0.0f32, f32::max) + 0.5;
    let sample = |x: f64, y: f64| -> f32 {
        let (xi, yi) = (x.floor() as isize, y.floor() as isize);
        if xi < 0 || yi < 0 || xi >= w as isize || yi >= h as isize {
            return vin;
        }
        value(&raw.pixels[yi as usize * w + xi as usize]).unwrap_or(vin)
    };
    let band = 0.7 / rings as f64;
    (0..rings)
        .map(|k| {
            let r0 = (0.2 + band * (k as f64 + 0.5)) * hh;
            (0..ANGLES)
                .map(|i| {
                    let t = std::f64::consts::TAU * i as f64 / ANGLES as f64;
                    let mut acc = 0.0;
                    for dr in [-0.33, 0.0, 0.33] {
                        let r = r0 + dr * band * hh;
                        acc += sample(cx + r * t.cos(), cy - r * t.sin());
                    }
                    acc / 3.0
                })
                .collect()
        })
        .collect()
}

fn shifted_correlation(v: &[f32], shift: usize) -> Option<(f64, f64)> {
    let n = v.len();
    let mean = v.iter().map(|&x| x as f64).sum::<f64>() / n as f64;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for i in 0..n {
        let a = v[i] as f64 - mean;
        let b = v[(i + shift) % n] as f64 - mean;
        sxy += a * b;
        sxx += a * a;
    }
    (sxx > 1e-9).then(|| (sxy / sxx, sxx))
}

/// Drehsymmetrie der Ordnung m um die Bildmitte: Korrelation der Ringwerte mit sich selbst um 360°/m
/// gedreht, über die Ringe nach ihrer Varianz gewichtet; 0 … 1 (negativ wird 0).
#[cfg_attr(not(test), allow(dead_code))]
pub fn rotational_symmetry(raw: &RawImage, m: u32) -> f32 {
    symmetry_from_rings(&polar_rings(&relative_to_min(raw), 16), m)
}

/// Korrelation der Ringe bei Drehung um `shift` Winkelschritte, nach Varianz gewichtet (−1 … 1).
fn correlation_at(rings: &[Vec<f32>], shift: usize) -> f32 {
    let (mut num, mut den) = (0.0, 0.0);
    for v in rings {
        if let Some((c, var)) = shifted_correlation(v, shift % ANGLES) {
            num += c * var;
            den += var;
        }
    }
    if den <= 0.0 { 0.0 } else { (num / den) as f32 }
}

fn symmetry_from_rings(rings: &[Vec<f32>], m: u32) -> f32 {
    let m = m.clamp(2, 8) as usize;
    correlation_at(rings, ANGLES / m).clamp(0.0, 1.0)
}

/// Drehsymmetrie als **Spitze**: Korrelation bei 360°/m minus der größeren Korrelation bei den
/// Nachbarwinkeln 0,8 × und 1,25 × 360°/m (Welle 2). Glatte Bilder (Verläufe, Kreise) korrelieren bei
/// kleinen Drehungen ohnehin; ohne diesen Abzug war in der Vielfalt-Galerie fast jedes flache
/// Tricorn-Bild „8-fach symmetrisch“. Eine echte m-fache Form hat bei 360°/m eine scharfe Spitze.
fn symmetry_peak(rings: &[Vec<f32>], m: u32) -> f32 {
    let n = ANGLES as f64 / m.clamp(2, 8) as f64;
    let at = |k: f64| correlation_at(rings, (n * k).round() as usize);
    (at(1.0) - at(0.8).max(at(1.25)).max(0.0)).clamp(0.0, 1.0)
}

/// Beste Drehsymmetrie (Ordnung, Wert) über m = 2 … 8, als Spitze gemessen ([`symmetry_peak`]).
/// Höhere Ordnungen gewinnen bei gleichem Wert nicht (eine 4-fache Form ist auch 2-fach symmetrisch:
/// die kleinste Ordnung mit fast dem Bestwert zählt nicht, die größte schon).
pub fn best_symmetry(raw: &RawImage) -> (u32, f32) {
    let rings = polar_rings(&relative_to_min(raw), 16);
    let s: Vec<f32> = (2..=8).map(|m| symmetry_peak(&rings, m)).collect();
    let at = |m: u32| s[(m - 2) as usize];
    let mut best = (2u32..=8).fold((2u32, 0f32), |b, m| if at(m) > b.1 { (m, at(m)) } else { b });
    // Vielfache mit fast gleichem Wert: die höhere Ordnung beschreibt die Form genauer
    let b0 = best.0;
    for m in (2 * b0..=8).step_by(b0 as usize) {
        if best.1 > 0.0 && at(m) >= 0.85 * best.1 {
            best = (m, at(m));
        }
    }
    best
}

/// Maße einer Kachel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TileMetrics {
    pub unrest: f32,
    pub interior: f32,
    pub dimension: Option<f32>,
    pub entropy: f32,
}

/// Maße aller Kacheln `nx × ny` (Zeilen zuerst).
pub fn tile_metrics(raw: &RawImage, nx: usize, ny: usize) -> Vec<TileMetrics> {
    let raw = &*relative_to_min(raw);
    let (w, h) = (raw.width as usize, raw.height as usize);
    if w < nx * 2 || h < ny * 2 {
        return vec![TileMetrics::default(); nx * ny];
    }
    let mask = edge_mask(raw);
    let step = ((w * h) as f32 / 400_000.0).sqrt().max(1.0) as usize;
    let mut out = Vec::with_capacity(nx * ny);
    for ty in 0..ny {
        for tx in 0..nx {
            let r = Region::tile(raw, tx, ty, nx, ny);
            let (u, i) = unrest(raw, r, step);
            out.push(TileMetrics { unrest: u, interior: i, dimension: box_dimension(&mask, w, r), entropy: entropy(raw, r) });
        }
    }
    out
}

/// Punktzahl einer Kachel: `Unruhe^½ · Bandpass(Dimension) · Mischung`, Innenflächen stark abgewertet,
/// sehr ruhige Kacheln 0.
pub fn tile_score(m: &TileMetrics) -> f32 {
    if m.unrest < 0.01 {
        return 0.0;
    }
    let mix = 0.7 + 3.0 * m.interior * (1.0 - m.interior); // 0,7 … 1,45: etwas Innenfläche ist reizvoll
    let empty_penalty = if m.interior > 0.97 { 0.1 } else { 1.0 };
    let dim = m.dimension.map(bandpass).unwrap_or(0.5);
    m.unrest.min(0.6).sqrt() * dim * mix * empty_penalty
}

/// Maße des ganzen Bildes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageMetrics {
    pub unrest: f32,
    pub interior: f32,
    pub dimension: Option<f32>,
    pub entropy: f32,
    /// Beste Drehsymmetrie um die Mitte: (Ordnung, Wert 0 … 1).
    pub symmetry: (u32, f32),
    /// Gerichtetheit 0 … 1 (Kohärenz des Strukturtensors, Welle 2): 1 = alles in eine Richtung
    /// gestreckt (verzerrte Streifen), 0 = ohne Vorzugsrichtung.
    pub anisotropy: f32,
    /// Gesamtwert (siehe Moduldoku), ohne Zufall.
    pub score: f32,
}

/// Gerichtetheit des Bildes: Kohärenz `√((Jxx − Jyy)² + 4·Jxy²) / (Jxx + Jyy)` des Strukturtensors
/// der Gradienten von `log(1 + n − n_min)` (nur Paare entkommener Nachbarn). Tiefe Stellen der
/// Betragsformeln (Tricorn, Burning Ship) sind oft stark gestreckt: alle Fäden in eine Richtung,
/// eintönig, obwohl Unruhe und Dimension gut aussehen (gemessen in der Vielfalt-Galerie).
pub fn anisotropy(raw: &RawImage) -> f32 {
    // Erst über Blöcke mitteln: Pixelrauschen in den Streifen (Tricorn 3) hat Gradienten in alle
    // Richtungen und verdeckte sonst die Streckung (gemessen: 0,31 statt deutlich über 0,5)
    let b = if raw.width >= 400 { 4 } else { 2 };
    let (bw, bh) = ((raw.width as usize) / b, (raw.height as usize) / b);
    let mut vals: Vec<Option<f32>> = vec![None; bw * bh];
    for by in 0..bh {
        for bx in 0..bw {
            let (mut s, mut n) = (0.0f32, 0u32);
            for y in by * b..(by + 1) * b {
                for x in bx * b..(bx + 1) * b {
                    if let Some(v) = value(&raw.pixels[y * raw.width as usize + x]) {
                        s += v;
                        n += 1;
                    }
                }
            }
            if n * 2 >= (b * b) as u32 {
                vals[by * bw + bx] = Some(s / n as f32);
            }
        }
    }
    let (w, h) = (bw, bh);
    let (mut jxx, mut jyy, mut jxy) = (0.0f64, 0.0f64, 0.0f64);
    for y in 0..h.saturating_sub(1) {
        for x in 0..w.saturating_sub(1) {
            let i = y * w + x;
            let (Some(a), Some(bx), Some(by)) = (vals[i], vals[i + 1], vals[i + w]) else { continue };
            // Sprünge über Bänder hinweg (Unstetigkeiten) dämpfen
            let gx = ((bx - a) as f64).clamp(-1.0, 1.0);
            let gy = ((by - a) as f64).clamp(-1.0, 1.0);
            jxx += gx * gx;
            jyy += gy * gy;
            jxy += gx * gy;
        }
    }
    let tr = jxx + jyy;
    if tr <= 1e-12 {
        return 0.0;
    }
    ((((jxx - jyy).powi(2) + 4.0 * jxy * jxy).sqrt()) / tr) as f32
}

/// Abzug für gestreckte Bilder: 1 bis zur Gerichtetheit 0,38, dann linear bis 0,15 ab 0,55.
/// Geeicht an 960 × 540-Bildern (über 4 × 4-Blöcke gemittelt): Seepferdchental 0,17 … 0,25, die
/// 10⁷⁵-Spiralen 0,30, Newton und Burning Ship 3 0,16 … 0,36; gestreckte Tiefen von Tricorn 3 und
/// Herz-Mandelbrot 0,43 … 0,71.
pub fn anisotropy_factor(a: f32) -> f32 {
    1.0 - 0.85 * ((a - 0.38) / 0.17).clamp(0.0, 1.0)
}

/// Maße und Gesamtwert des ganzen Bildes. `structure`: 1, wenn der Strukturfinder ein Minibrot oder
/// eine Spirale im Bild meldet, sonst 0.
pub fn image_metrics(raw: &RawImage, structure: f32) -> ImageMetrics {
    let raw = &*relative_to_min(raw);
    let r = Region::full(raw);
    let (w, h) = (raw.width as usize, raw.height as usize);
    if w < 16 || h < 16 {
        return ImageMetrics::default();
    }
    let step = ((w * h) as f32 / 400_000.0).sqrt().max(1.0) as usize;
    let (u, i) = unrest(raw, r, step);
    let mask = edge_mask(raw);
    let dim = box_dimension(&mask, w, r);
    let ent = entropy(raw, r);
    let sym = best_symmetry(raw);
    let an = anisotropy(raw);
    let base = tile_score(&TileMetrics { unrest: u, interior: i, dimension: dim, entropy: ent });
    let score = base * (1.0 + 0.3 * sym.1) * (1.0 + 0.2 * structure.clamp(0.0, 1.0)) * anisotropy_factor(an);
    ImageMetrics { unrest: u, interior: i, dimension: dim, entropy: ent, symmetry: sym, anisotropy: an, score }
}

/// Interessant-Karte: Punktzahl je Kachel (`nx × ny`, Zeilen zuerst), auf das Maximum normiert (0 … 1).
pub fn interest_map(raw: &RawImage, nx: usize, ny: usize) -> Vec<f32> {
    let mut v: Vec<f32> = tile_metrics(raw, nx, ny).iter().map(tile_score).collect();
    let max = v.iter().copied().fold(0.0f32, f32::max);
    if max > 0.0 {
        for x in &mut v {
            *x /= max;
        }
    }
    v
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn esc(n: u32) -> RawPixel {
        RawPixel { n, frac: 0.0, de: 0.0, flags: flags::ESCAPED }
    }

    fn flat(w: u32, h: u32) -> RawImage {
        let mut img = RawImage::new(w, h);
        img.pixels.fill(esc(5));
        img
    }

    #[test]
    fn box_dimension_of_line_and_noise() {
        let (w, h) = (512usize, 512usize);
        // Gerade (diagonal, ein Pixel breit)
        let mut line = vec![false; w * h];
        for i in 0..w {
            line[i * w + i] = true;
        }
        let d = box_dimension(&line, w, Region { x0: 0, y0: 0, x1: w, y1: h }).unwrap();
        assert!((d - 1.0).abs() < 0.05, "Gerade: {d}");
        // Rauschen (jeder zweite Pixel zufällig)
        let mut rng = fz_color::presets::SplitMix::new(7);
        let noise: Vec<bool> = (0..w * h).map(|_| rng.next_u64().is_multiple_of(2)).collect();
        let d = box_dimension(&noise, w, Region { x0: 0, y0: 0, x1: w, y1: h }).unwrap();
        assert!((d - 2.0).abs() < 0.1, "Rauschen: {d}");
        assert!(box_dimension(&vec![false; w * h], w, Region { x0: 0, y0: 0, x1: w, y1: h }).is_none());
        assert_eq!(bandpass(1.4), 1.0);
        assert!(bandpass(1.95) < 0.2 && bandpass(1.0) < 0.2);
    }

    #[test]
    fn entropy_of_flat_and_varied_images() {
        let f = flat(64, 64);
        assert_eq!(entropy(&f, Region::full(&f)), 0.0);
        let mut v = flat(64, 64);
        for (i, p) in v.pixels.iter_mut().enumerate() {
            *p = esc(1 + (i as u32 * 7919) % 1000);
        }
        let e = entropy(&v, Region::full(&v));
        assert!(e > 0.7, "{e}");
    }

    /// Einfache f64-Rechnung (flache Tiefen) als Rohbild, Mitte (re, im), halbe Höhe `hh`.
    pub(crate) fn render(re: f64, im: f64, hh: f64, w: u32, h: u32, max_iter: u32) -> RawImage {
        let mut img = RawImage::new(w, h);
        let sp = 2.0 * hh / h as f64;
        for y in 0..h {
            for x in 0..w {
                let a = re + (x as f64 + 0.5 - w as f64 / 2.0) * sp;
                let b = im + (h as f64 / 2.0 - y as f64 - 0.5) * sp;
                let (mut zx, mut zy) = (0.0f64, 0.0f64);
                let mut px = RawPixel { n: max_iter, frac: 0.0, de: 0.0, flags: flags::INTERIOR };
                for n in 0..max_iter {
                    let t = zx * zx - zy * zy + a;
                    zy = 2.0 * zx * zy + b;
                    zx = t;
                    let r2 = zx * zx + zy * zy;
                    if r2 > 1e8 {
                        let frac = 1.0 - (0.5 * r2.ln()).ln() / std::f64::consts::LN_2;
                        px = RawPixel { n, frac: frac as f32, de: 0.0, flags: flags::ESCAPED };
                        break;
                    }
                }
                img.pixels[(y * w + x) as usize] = px;
            }
        }
        img
    }

    #[test]
    fn symmetry_detects_point_symmetric_pattern() {
        let (w, h) = (160u32, 90u32);
        let mut img = flat(w, h);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f64 + 0.5 - w as f64 / 2.0, y as f64 + 0.5 - h as f64 / 2.0);
                let t = dy.atan2(dx);
                // zweifach symmetrisch (cos 2θ), nicht dreifach
                let v = (20.0 + 15.0 * (2.0 * t).cos() + 0.2 * (dx * dx + dy * dy).sqrt()) as u32;
                img.pixels[(y * w + x) as usize] = esc(v);
            }
        }
        assert!(rotational_symmetry(&img, 2) > 0.9);
        assert!(rotational_symmetry(&img, 3) < 0.3);
        assert_eq!(best_symmetry(&img).0 % 2, 0);
    }

    #[test]
    fn shape_doubling_raises_twofold_symmetry() {
        // p39-Insel (Entwurf E1): vorher Ansicht um den Kern bei t = 0,5; nachher Formstufe 1 um c_p − s/2
        // bei t = 0,75. Die Drehsymmetrie m = 2 steigt deutlich.
        use fz_core::nucleus::{NewtonOptions, newton_nucleus};
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let start = fz_core::Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.7436423016578859", "0.1318265198125947", 0.0).unwrap();
        let n = newton_nucleus(fz_core::FormulaId::Mandelbrot, &fz_core::RefPoint::center_of(&start), 39, &NewtonOptions::default(), &cancel, &fz_core::frame::no_progress).unwrap();
        let nuc = n.point.to_f64();
        let s = n.size.to_f64();
        let c = (nuc.0 - 0.5 * s * n.size_arg.cos(), nuc.1 - 0.5 * s * n.size_arg.sin());
        let (w, h) = (192u32, 108u32);
        let before = render(nuc.0, nuc.1, s.powf(0.5), w, h, 3000);
        let after = render(c.0, c.1, s.powf(0.75), w, h, 8000);
        let (b, a) = (rotational_symmetry(&before, 2), rotational_symmetry(&after, 2));
        assert!(a > b + 0.15 && a > 0.4, "vorher {b}, nachher {a}");
        let m = image_metrics(&after, 0.0);
        assert!(m.score > 0.0 && m.dimension.is_some());
    }

    #[test]
    fn smooth_gradients_are_not_symmetric_forms() {
        // Linearer Verlauf und Kreise: Korrelation bei 45° hoch, aber keine 8-fache Form
        let (w, h) = (160u32, 90u32);
        let mut ramp = flat(w, h);
        let mut rings = flat(w, h);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f64 + 0.5 - w as f64 / 2.0, y as f64 + 0.5 - h as f64 / 2.0);
                ramp.pixels[(y * w + x) as usize] = esc((200.0 + dx * 1.5 + dy * 0.7) as u32);
                let noise = ((x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) % 5) as f64;
                rings.pixels[(y * w + x) as usize] = esc((20.0 + (dx * dx + dy * dy).sqrt() * 0.8 + noise) as u32);
            }
        }
        let (rm, rv) = best_symmetry(&ramp);
        assert!(rv < 0.2, "Verlauf: {rm}-fach {rv}");
        let (cm, cv) = best_symmetry(&rings);
        assert!(cv < 0.3, "Kreise: {cm}-fach {cv}");
        // Die verdoppelte p39-Form bleibt deutlich 2-fach (bzw. ein Vielfaches)
        use fz_core::nucleus::{NewtonOptions, newton_nucleus};
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let start = fz_core::Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.7436423016578859", "0.1318265198125947", 0.0).unwrap();
        let n = newton_nucleus(fz_core::FormulaId::Mandelbrot, &fz_core::RefPoint::center_of(&start), 39, &NewtonOptions::default(), &cancel, &fz_core::frame::no_progress).unwrap();
        let (nuc, s) = (n.point.to_f64(), n.size.to_f64());
        let c = (nuc.0 - 0.5 * s * n.size_arg.cos(), nuc.1 - 0.5 * s * n.size_arg.sin());
        let after = render(c.0, c.1, s.powf(0.75), 192, 108, 8000);
        let (m, v) = best_symmetry(&after);
        eprintln!("verdoppelt: {m}-fach {v}");
        assert!(m % 2 == 0 && v > 0.3, "{m} {v}");
    }

    #[test]
    fn stretched_images_are_marked_as_anisotropic() {
        // Streifen in eine Richtung (wie verzerrte Tricorn-Tiefen) gegen ein echtes Fraktalbild
        let (w, h) = (160u32, 90u32);
        let mut streaks = flat(w, h);
        for y in 0..h {
            for x in 0..w {
                let t = (x as f64 + 2.0 * y as f64) * 0.35;
                streaks.pixels[(y * w + x) as usize] = esc((30.0 + 12.0 * t.sin() + 0.05 * x as f64) as u32);
            }
        }
        let a = anisotropy(&streaks);
        assert!(a > 0.8, "Streifen {a}");
        let m = render(-0.7436, 0.1318, 0.002, 192, 108, 3000);
        let b = anisotropy(&relative_to_min(&m));
        assert!(b < 0.5, "Seepferdchental {b}");
        assert!((anisotropy_factor(0.3) - 1.0).abs() < 1e-6 && anisotropy_factor(1.0) < 0.35);
    }

    #[test]
    fn deep_images_are_measured_relative_to_n_min() {
        // Dasselbe Bild mit 40.000 Iterationen mehr (wie in großer Tiefe) wird gleich bewertet
        let img = render(-0.75, 0.1, 0.05, 160, 90, 500);
        let mut deep = img.clone();
        for p in &mut deep.pixels {
            if p.flags & flags::ESCAPED != 0 {
                p.n += 40_000;
            }
        }
        let sum = |m: Vec<TileMetrics>| m.iter().map(tile_score).sum::<f32>();
        let (a, b) = (sum(tile_metrics(&img, 8, 4)), sum(tile_metrics(&deep, 8, 4)));
        assert!(b > 0.0 && (a - b).abs() < 0.2 * a.max(1e-6), "{a} {b}");
    }

    #[test]
    fn interest_map_is_normalized() {
        let img = render(-0.75, 0.1, 0.05, 160, 90, 500);
        let v = interest_map(&img, 16, 9);
        assert_eq!(v.len(), 144);
        let max = v.iter().copied().fold(0.0f32, f32::max);
        assert!((max - 1.0).abs() < 1e-6);
    }
}
