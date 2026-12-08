//! Automatische Bildmetriken (Vorfilter): Randdichte, Box-Dimension des Randes, Entropie,
//! Innen/Außen-Balance, Rauschen (Sprenkel), Kompressibilität, Symmetrie, Farbreichtum,
//! Stabilität gegen doppelte Auflösung.

use crate::cand::*;
use crate::render::Raw;

#[derive(Clone, Copy, Debug, Default)]
pub struct Metrics {
    pub int: f64,
    pub esc: f64,
    pub conv: f64,
    pub edge: f64,
    pub dim: f64,
    pub ent: f64,
    pub speckle: f64,
    pub comp: f64,
    pub sym: f64,
    pub colr: f64,
    /// Streifigkeit: kantengewichtete lokale Kohärenz des Gradientenfelds (0 = isotrop, 1 = Streifen)
    pub aniso: f64,
}

/// Klasse eines Pixels: 0 = entkommen, 1 = innen, 2 + Wurzel = konvergiert, Lyapunov: Vorzeichen.
#[inline]
pub fn class(p: &Px) -> u32 {
    if p.flags & LYAP != 0 {
        if p.de < 0.0 { 0 } else { 1 }
    } else if p.flags & CONV != 0 {
        2 + p.root as u32
    } else if p.flags & ESC != 0 {
        0
    } else {
        1
    }
}

/// Kontinuierlicher Wert (Iterationen bzw. λ).
#[inline]
pub fn val(p: &Px) -> f32 {
    if p.flags & LYAP != 0 { p.de * 8.0 } else { p.n as f32 + p.frac }
}

#[inline]
fn differs(a: &Px, b: &Px) -> bool {
    let (ca, cb) = (class(a), class(b));
    if ca != cb {
        return true;
    }
    if ca == 1 && a.flags & LYAP == 0 {
        return false;
    }
    let (va, vb) = (val(a), val(b));
    let d = (va - vb).abs();
    if a.flags & LYAP != 0 {
        return d > 2.0;
    }
    d > 2.0 && d > 0.12 * va.abs().min(vb.abs())
}

/// Randkarte: Pixel, deren rechter oder unterer Nachbar eine andere Klasse oder einen Sprung > 2 hat.
pub fn edge_map(raw: &Raw) -> Vec<bool> {
    let (w, h) = (raw.w, raw.h);
    let mut e = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = &raw.px[i];
            if x + 1 < w && differs(p, &raw.px[i + 1]) {
                e[i] = true;
                e[i + 1] = true;
            }
            if y + 1 < h && differs(p, &raw.px[i + w]) {
                e[i] = true;
                e[i + w] = true;
            }
        }
    }
    e
}

fn box_dim(e: &[bool], w: usize, h: usize) -> f64 {
    let total: usize = e.iter().filter(|&&b| b).count();
    if total < 20 {
        return 0.0;
    }
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for s in [1usize, 2, 4, 8, 16] {
        if s * 4 > h {
            break;
        }
        let (bw, bh) = (w.div_ceil(s), h.div_ceil(s));
        let mut occ = vec![false; bw * bh];
        for y in 0..h {
            for x in 0..w {
                if e[y * w + x] {
                    occ[(y / s) * bw + x / s] = true;
                }
            }
        }
        let n = occ.iter().filter(|&&b| b).count().max(1);
        xs.push((1.0 / s as f64).ln());
        ys.push((n as f64).ln());
    }
    if xs.len() < 3 {
        return 0.0;
    }
    let m = xs.len() as f64;
    let (mx, my) = (xs.iter().sum::<f64>() / m, ys.iter().sum::<f64>() / m);
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for i in 0..xs.len() {
        sxy += (xs[i] - mx) * (ys[i] - my);
        sxx += (xs[i] - mx) * (xs[i] - mx);
    }
    sxy / sxx
}

fn entropy(raw: &Raw) -> f64 {
    let vals: Vec<f64> = raw
        .px
        .iter()
        .filter(|p| p.flags & (ESC | CONV | LYAP) != 0)
        .map(|p| if p.flags & LYAP != 0 { p.de as f64 } else { (1.0 + p.n as f64 + p.frac as f64).ln() })
        .collect();
    let total = raw.px.len() as f64;
    let mut hc = 0.0;
    let mut classes = std::collections::HashMap::new();
    for p in &raw.px {
        *classes.entry(class(p).min(6)).or_insert(0usize) += 1;
    }
    for (_, &c) in classes.iter() {
        let q = c as f64 / total;
        hc -= q * q.ln();
    }
    let hc = (hc / 3f64.ln()).min(1.0);
    if vals.len() < 10 {
        return 0.2 * hc;
    }
    let lo = vals.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if hi - lo < 1e-9 {
        return 0.2 * hc;
    }
    let bins = 32usize;
    let mut cnt = vec![0usize; bins];
    for v in &vals {
        let k = (((v - lo) / (hi - lo)) * bins as f64) as usize;
        cnt[k.min(bins - 1)] += 1;
    }
    let n = vals.len() as f64;
    let mut hh = 0.0;
    for &c in &cnt {
        if c > 0 {
            let q = c as f64 / n;
            hh -= q * q.ln();
        }
    }
    0.8 * hh / (bins as f64).ln() + 0.2 * hc
}

fn speckle(raw: &Raw) -> f64 {
    let (w, h) = (raw.w, raw.h);
    if w < 3 || h < 3 {
        return 0.0;
    }
    let mut cnt = 0usize;
    let mut nb = [0f32; 8];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let p = &raw.px[i];
            let cp = class(p);
            let mut diff = 0;
            let mut k = 0;
            let mut all_same_class = true;
            for dy in [-1i64, 0, 1] {
                for dx in [-1i64, 0, 1] {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let q = &raw.px[((y as i64 + dy) as usize) * w + (x as i64 + dx) as usize];
                    if class(q) != cp {
                        diff += 1;
                        all_same_class = false;
                    }
                    nb[k] = val(q);
                    k += 1;
                }
            }
            if diff >= 7 {
                cnt += 1;
                continue;
            }
            if all_same_class && cp != 1 {
                nb.sort_by(|a, b| a.total_cmp(b));
                let med = 0.5 * (nb[3] + nb[4]);
                let spread = nb[6] - nb[1];
                if (val(p) - med).abs() > 3.0 + 2.0 * spread {
                    cnt += 1;
                }
            }
        }
    }
    cnt as f64 / ((w - 2) * (h - 2)) as f64
}

fn symmetry(raw: &Raw) -> f64 {
    let (w, h) = (raw.w, raw.h);
    let same = |a: &Px, b: &Px| class(a) == class(b) && (class(a) == 1 || (val(a) - val(b)).abs() < 1.5);
    let mut best: f64 = 0.0;
    for mode in 0..3 {
        let mut s = 0usize;
        for y in 0..h {
            for x in 0..w {
                let (x2, y2) = match mode {
                    0 => (w - 1 - x, y),
                    1 => (x, h - 1 - y),
                    _ => (w - 1 - x, h - 1 - y),
                };
                if same(&raw.px[y * w + x], &raw.px[y2 * w + x2]) {
                    s += 1;
                }
            }
        }
        best = best.max(s as f64 / (w * h) as f64);
    }
    best
}

pub fn png_bytes(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        let mut wr = enc.write_header().expect("png");
        wr.write_image_data(rgb).expect("png");
    }
    out
}

pub fn metrics(raw: &Raw, rgb: &[u8]) -> Metrics {
    let n = raw.px.len() as f64;
    let int = raw.px.iter().filter(|p| class(p) == 1).count() as f64 / n;
    let esc = raw.px.iter().filter(|p| p.flags & ESC != 0).count() as f64 / n;
    let conv = raw.px.iter().filter(|p| p.flags & CONV != 0).count() as f64 / n;
    let e = edge_map(raw);
    let edge = e.iter().filter(|&&b| b).count() as f64 / n;
    let dim = box_dim(&e, raw.w, raw.h);
    let comp = png_bytes(rgb, raw.w, raw.h).len() as f64 / (raw.w * raw.h * 3) as f64;
    // Farbreichtum: Entropie über 512 RGB-Klassen
    let mut hist = vec![0usize; 512];
    for px in rgb.chunks(3) {
        let k = ((px[0] >> 5) as usize) << 6 | ((px[1] >> 5) as usize) << 3 | (px[2] >> 5) as usize;
        hist[k] += 1;
    }
    let mut hcol = 0.0;
    for &c in &hist {
        if c > 0 {
            let q = c as f64 / n;
            hcol -= q * q.ln();
        }
    }
    Metrics {
        int,
        esc,
        conv,
        edge,
        dim,
        ent: entropy(raw),
        speckle: speckle(raw),
        comp,
        sym: symmetry(raw),
        colr: hcol / 512f64.ln(),
        aniso: aniso(raw, &e),
    }
}

/// Abweichung zwischen 1× und 2× Auflösung (Mehrheitsklasse der 2×2-Blöcke).
pub fn mismatch(lo: &Raw, hi: &Raw) -> f64 {
    let (w, h) = (lo.w, lo.h);
    let mut bad = 0usize;
    for y in 0..h {
        for x in 0..w {
            let p = &lo.px[y * w + x];
            let mut cls = [0u32; 4];
            let mut vs = 0f32;
            let mut k = 0;
            for dy in 0..2 {
                for dx in 0..2 {
                    let q = &hi.px[(2 * y + dy) * hi.w + 2 * x + dx];
                    cls[k] = class(q);
                    vs += val(q);
                    k += 1;
                }
            }
            let cp = class(p);
            let agree = cls.iter().filter(|&&c| c == cp).count();
            if agree < 2 {
                bad += 1;
            } else if cp != 1 && cls.iter().all(|&c| c == cp) && (val(p) - vs / 4.0).abs() > 2.0 {
                bad += 1;
            }
        }
    }
    bad as f64 / (w * h) as f64
}

/// Bildqualität 0..1 aus den Metriken eines Bildes.
pub fn img_q(m: &Metrics) -> f64 {
    let e = m.edge;
    let q_edge = if e < 0.004 {
        0.0
    } else if e < 0.05 {
        ((e - 0.004) / 0.046).powf(0.7)
    } else if e < 0.4 {
        1.0
    } else {
        (1.0 - (e - 0.4) / 0.6 * 0.7).max(0.3)
    };
    let q_dim = ((m.dim - 1.0) / 0.5).clamp(0.0, 1.0);
    let q_noise = (1.0 - m.speckle / 0.12).clamp(0.0, 1.0);
    let q_comp = if m.comp < 0.05 {
        m.comp / 0.05
    } else if m.comp < 0.55 {
        1.0
    } else {
        (1.0 - (m.comp - 0.55) / 0.4).max(0.0)
    };
    let q_aniso = 1.0 - 0.75 * ((m.aniso - 0.5) / 0.4).clamp(0.0, 1.0);
    q_edge * (0.4 + 0.6 * q_dim) * (0.5 + 0.5 * m.ent) * q_noise * (0.7 + 0.3 * q_comp) * q_aniso
}

/// Gradient von u = ln(1+v) (zentrale Differenzen), nur wo alle vier Nachbarn dieselbe Klasse haben.
pub fn grad_field(raw: &Raw) -> Vec<(f64, f64)> {
    let (w, h) = (raw.w, raw.h);
    let u: Vec<f64> = raw
        .px
        .iter()
        .map(|p| if p.flags & LYAP != 0 { p.de as f64 } else { (1.0 + val(p).max(0.0) as f64).ln() })
        .collect();
    let mut g = vec![(0.0, 0.0); w * h];
    if w < 3 || h < 3 {
        return g;
    }
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let c0 = class(&raw.px[i]);
            if c0 == 1 && raw.px[i].flags & LYAP == 0 {
                continue;
            }
            if [i - 1, i + 1, i - w, i + w].iter().any(|&j| class(&raw.px[j]) != c0) {
                continue;
            }
            g[i] = ((u[i + 1] - u[i - 1]) * 0.5, (u[i + w] - u[i - w]) * 0.5);
        }
    }
    g
}

/// Kohärenz eines Strukturtensors.
#[inline]
pub fn coh(sxx: f64, syy: f64, sxy: f64) -> f64 {
    let e = sxx + syy;
    if e <= 1e-12 { 0.0 } else { (((sxx - syy) * (sxx - syy) + 4.0 * sxy * sxy).sqrt() / e).min(1.0) }
}

/// Streifigkeit: mittlere lokale Kohärenz in Kacheln, gewichtet mit der Randdichte der Kachel.
pub fn aniso(raw: &Raw, edges: &[bool]) -> f64 {
    let (w, h) = (raw.w, raw.h);
    let g = grad_field(raw);
    let t = (w / 15).max(8);
    let (mut num, mut den) = (0.0, 0.0);
    let mut ty = 0;
    while ty + t <= h {
        let mut tx = 0;
        while tx + t <= w {
            let (mut sxx, mut syy, mut sxy, mut ne) = (0.0, 0.0, 0.0, 0.0);
            for y in ty..ty + t {
                for x in tx..tx + t {
                    let i = y * w + x;
                    let (gx, gy) = g[i];
                    sxx += gx * gx;
                    syy += gy * gy;
                    sxy += gx * gy;
                    if edges[i] {
                        ne += 1.0;
                    }
                }
            }
            if ne > 0.0 {
                num += ne * coh(sxx, syy, sxy);
                den += ne;
            }
            tx += t;
        }
        ty += t;
    }
    if den > 0.0 { num / den } else { 0.0 }
}
