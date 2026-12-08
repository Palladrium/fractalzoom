//! Färbung: Schnappschuss von `fz-color` (Stand 2026-12-04, eigener Code des Projekts), angepasst an
//! die Rohpixel des Labors. Regeln wie `docs/spec/faerbung.md`: zyklischer Oklab-Verlauf, LUT 1024,
//! Transfer Linear/Wurzel/Log/Histogramm, Newton-Färbung mit goldenem Schnitt, Lyapunov,
//! Kantenbetonung über die Distanzschätzung, Supersampling in linearem Licht.

use crate::cand::*;
use crate::render::Raw;

pub const LUT_SIZE: usize = 1024;
pub const HIST_BINS: usize = 4096;

// ---------- Oklab (Björn Ottosson, 2020, öffentliche Formeln) ----------------------------------
#[inline]
pub fn srgb_to_linear_f(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
#[inline]
pub fn linear_to_srgb_f(l: f32) -> f32 {
    if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}
pub fn linear_to_oklab(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c;
    let l = 0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l_, m_, s_) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    ]
}
pub fn oklab_to_linear(c: [f32; 3]) -> [f32; 3] {
    let [l, a, b] = c;
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3,
        -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3,
        -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3,
    ]
}
pub fn srgb8_to_oklab(c: [u8; 3]) -> [f32; 3] {
    linear_to_oklab([
        srgb_to_linear_f(c[0] as f32 / 255.0),
        srgb_to_linear_f(c[1] as f32 / 255.0),
        srgb_to_linear_f(c[2] as f32 / 255.0),
    ])
}
pub fn oklab_to_srgb8(c: [f32; 3]) -> [u8; 3] {
    let l = oklab_to_linear(c);
    let f = |x: f32| (linear_to_srgb_f(x.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8;
    [f(l[0]), f(l[1]), f(l[2])]
}

// ---------- Verlauf ----------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub struct Gradient {
    pub name: String,
    pub stops: Vec<(f32, [u8; 3])>,
}

impl Gradient {
    pub fn lut(&self) -> Vec<[u8; 3]> {
        let mut stops: Vec<(f32, [u8; 3])> = self.stops.iter().map(|&(p, c)| (p.rem_euclid(1.0), c)).collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let labs: Vec<[f32; 3]> = stops.iter().map(|s| srgb8_to_oklab(s.1)).collect();
        let n = stops.len();
        (0..LUT_SIZE)
            .map(|i| {
                let t = i as f32 / LUT_SIZE as f32;
                let mut k = n - 1;
                for (j, s) in stops.iter().enumerate() {
                    if s.0 <= t {
                        k = j;
                    }
                }
                let (b_idx, b_pos) = if k + 1 < n { (k + 1, stops[k + 1].0) } else { (0, stops[0].0 + 1.0) };
                let a_pos = if stops[k].0 <= t { stops[k].0 } else { stops[k].0 - 1.0 };
                let span = b_pos - a_pos;
                let f = if span > 1e-6 { ((t - a_pos) / span).clamp(0.0, 1.0) } else { 0.0 };
                let (la, lb) = (labs[k], labs[b_idx]);
                oklab_to_srgb8([la[0] + (lb[0] - la[0]) * f, la[1] + (lb[1] - la[1]) * f, la[2] + (lb[2] - la[2]) * f])
            })
            .collect()
    }
}

fn g(name: &str, stops: &[(f32, [u8; 3])]) -> Gradient {
    Gradient { name: name.into(), stops: stops.to_vec() }
}

/// Vorlagen aus `fz-color/src/presets.rs` (Schnappschuss).
pub fn presets() -> Vec<Gradient> {
    vec![
        g("Nachtgold", &[(0.0, [0, 7, 100]), (0.16, [32, 107, 203]), (0.42, [237, 255, 255]), (0.6425, [255, 170, 0]), (0.8575, [0, 2, 0])]),
        g("Feuer", &[(0.0, [8, 0, 0]), (0.2, [128, 10, 4]), (0.4, [232, 72, 8]), (0.55, [255, 176, 36]), (0.68, [255, 246, 196]), (0.82, [244, 120, 20]), (0.92, [96, 8, 2])]),
        g("Eis", &[(0.0, [4, 12, 38]), (0.22, [30, 72, 140]), (0.45, [120, 196, 236]), (0.6, [240, 252, 255]), (0.75, [148, 200, 230]), (0.9, [24, 48, 96])]),
        g("Ozean", &[(0.0, [2, 22, 42]), (0.2, [0, 82, 112]), (0.4, [24, 170, 170]), (0.55, [160, 232, 210]), (0.66, [246, 232, 190]), (0.8, [40, 120, 160]), (0.92, [6, 40, 80])]),
        g("Sonnenuntergang", &[(0.0, [36, 10, 64]), (0.18, [120, 24, 110]), (0.36, [226, 60, 96]), (0.52, [255, 138, 76]), (0.66, [255, 214, 120]), (0.8, [190, 70, 120]), (0.92, [70, 20, 90])]),
        g("Wald", &[(0.0, [8, 24, 12]), (0.2, [32, 82, 34]), (0.4, [108, 140, 48]), (0.55, [208, 196, 120]), (0.68, [244, 236, 200]), (0.82, [86, 120, 52]), (0.93, [20, 52, 26])]),
        g("Neon", &[(0.0, [6, 0, 20]), (0.15, [255, 0, 170]), (0.3, [30, 0, 60]), (0.48, [0, 240, 255]), (0.62, [0, 20, 50]), (0.78, [170, 255, 0]), (0.9, [10, 30, 0])]),
        g("Pastell", &[(0.0, [250, 200, 214]), (0.2, [214, 196, 246]), (0.4, [182, 216, 250]), (0.6, [188, 240, 214]), (0.8, [252, 226, 184])]),
        g("Graustufen", &[(0.0, [8, 8, 8]), (0.5, [246, 246, 246])]),
        g("Polarlicht", &[(0.0, [4, 8, 28]), (0.2, [12, 64, 90]), (0.38, [20, 190, 130]), (0.5, [180, 255, 170]), (0.62, [60, 160, 150]), (0.78, [120, 60, 180]), (0.9, [30, 14, 70])]),
        g("Lava", &[(0.0, [10, 4, 4]), (0.3, [70, 10, 8]), (0.5, [200, 30, 10]), (0.62, [255, 120, 20]), (0.7, [255, 220, 120]), (0.8, [160, 20, 10]), (0.9, [40, 6, 6])]),
        g("Kupfer", &[(0.0, [24, 12, 8]), (0.22, [110, 52, 26]), (0.42, [196, 110, 60]), (0.58, [240, 196, 140]), (0.7, [255, 240, 214]), (0.84, [150, 80, 44])]),
        g("Regenbogen", &[(0.0, [230, 40, 60]), (0.16, [250, 150, 30]), (0.33, [240, 230, 60]), (0.5, [60, 200, 90]), (0.66, [30, 150, 230]), (0.83, [140, 70, 220])]),
        g("Mitternacht", &[(0.0, [0, 0, 8]), (0.25, [16, 30, 110]), (0.45, [70, 110, 220]), (0.58, [220, 228, 255]), (0.72, [60, 80, 170]), (0.88, [8, 10, 50])]),
        g("Wueste", &[(0.0, [60, 26, 14]), (0.2, [170, 80, 40]), (0.38, [228, 160, 90]), (0.52, [250, 228, 180]), (0.66, [120, 170, 210]), (0.8, [200, 120, 70]), (0.92, [110, 46, 24])]),
        g("Kirschbluete", &[(0.0, [255, 248, 246]), (0.2, [250, 186, 206]), (0.4, [214, 80, 130]), (0.58, [90, 20, 60]), (0.74, [200, 90, 140]), (0.88, [252, 214, 222])]),
        g("Gift", &[(0.0, [4, 12, 4]), (0.22, [30, 80, 10]), (0.42, [140, 220, 20]), (0.54, [240, 255, 110]), (0.68, [60, 150, 30]), (0.86, [10, 40, 10])]),
        g("Sepia", &[(0.0, [28, 20, 14]), (0.25, [100, 72, 46]), (0.5, [196, 160, 112]), (0.65, [246, 234, 208]), (0.82, [140, 104, 70])]),
        g("Galaxie", &[(0.0, [6, 2, 20]), (0.2, [50, 16, 100]), (0.38, [150, 40, 160]), (0.5, [250, 150, 210]), (0.58, [255, 244, 250]), (0.7, [90, 110, 220]), (0.86, [20, 20, 70])]),
        g("Tropen", &[(0.0, [0, 60, 70]), (0.18, [0, 170, 150]), (0.34, [250, 240, 160]), (0.5, [255, 120, 90]), (0.66, [220, 40, 100]), (0.82, [60, 30, 90])]),
    ]
}

pub fn preset(name: &str) -> Gradient {
    presets().into_iter().find(|g| g.name.eq_ignore_ascii_case(name)).unwrap_or_else(|| presets()[0].clone())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transfer {
    Linear,
    Sqrt,
    Log,
    Histogram,
}

#[derive(Clone, Debug)]
pub struct Coloring {
    pub gradient: Gradient,
    pub transfer: Transfer,
    pub density: f32,
    pub offset: f32,
    pub interior: [u8; 3],
    pub edge_width: f32,
    pub newton_shading: f32,
}

impl Default for Coloring {
    fn default() -> Self {
        Coloring {
            gradient: presets()[0].clone(),
            transfer: Transfer::Histogram,
            density: 1.0,
            offset: 0.0,
            interior: [0, 0, 0],
            edge_width: 0.0,
            newton_shading: 1.0,
        }
    }
}

pub struct Stats {
    pub n_min: u32,
    pub u_max: f32,
    pub cdf: Vec<f32>,
    pub pdf: Vec<f32>,
}

#[inline]
pub fn value_v(p: &Px, n_min: u32) -> f32 {
    (p.n.saturating_sub(n_min) as f32 + p.frac).max(0.0)
}

pub fn stats(raw: &Raw) -> Stats {
    let mut min_n = u32::MAX;
    let mut max_n = 0;
    for p in &raw.px {
        if p.flags & (ESC | CONV) != 0 {
            min_n = min_n.min(p.n);
            max_n = max_n.max(p.n);
        }
    }
    if min_n == u32::MAX {
        min_n = 0;
    }
    let v_max = max_n.saturating_sub(min_n) as f32 + 1.0;
    let u_max = (1.0 + v_max).ln().max(1e-6);
    let mut count = vec![0u64; HIST_BINS];
    let mut total = 0u64;
    for p in &raw.px {
        if p.flags & ESC != 0 {
            let v = value_v(p, min_n);
            let k = (((1.0 + v).ln() / u_max * HIST_BINS as f32) as usize).min(HIST_BINS - 1);
            count[k] += 1;
            total += 1;
        }
    }
    let mut cdf = vec![0f32; HIST_BINS];
    let mut pdf = vec![0f32; HIST_BINS];
    if total > 0 {
        let mut acc = 0u64;
        for k in 0..HIST_BINS {
            cdf[k] = acc as f32 / total as f32;
            pdf[k] = count[k] as f32 / total as f32;
            acc += count[k];
        }
    }
    Stats { n_min: min_n, u_max, cdf, pdf }
}

fn transfer_t(v: f32, c: &Coloring, st: &Stats) -> f32 {
    match c.transfer {
        Transfer::Linear => v * c.density / 64.0,
        Transfer::Sqrt => v.sqrt() * c.density / 8.0,
        Transfer::Log => (1.0 + v).ln() * c.density / 2.0,
        Transfer::Histogram => {
            let u = (1.0 + v).ln();
            let x = u / st.u_max * HIST_BINS as f32;
            let k = (x as usize).min(HIST_BINS - 1);
            let within = (x - k as f32).clamp(0.0, 1.0);
            (st.cdf[k] + st.pdf[k] * within) * c.density
        }
    }
}

#[inline]
fn s2l(c: u8) -> f32 {
    srgb_to_linear_f(c as f32 / 255.0)
}
#[inline]
fn l2s(l: f32) -> u8 {
    (linear_to_srgb_f(l.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8
}
#[inline]
fn lut_lookup(lut: &[[u8; 3]], t: f32) -> [u8; 3] {
    let t = t - t.floor();
    lut[((t * LUT_SIZE as f32) as usize).min(LUT_SIZE - 1)]
}
#[inline]
fn scale_linear(c: [u8; 3], k: f32) -> [u8; 3] {
    [l2s(s2l(c[0]) * k), l2s(s2l(c[1]) * k), l2s(s2l(c[2]) * k)]
}

pub fn color_pixel(p: &Px, c: &Coloring, lut: &[[u8; 3]], st: &Stats) -> [u8; 3] {
    let mut rgb = if p.flags & LYAP != 0 {
        let lambda = p.de;
        if lambda < 0.0 {
            lut_lookup(lut, (-lambda).sqrt() * c.density * 0.5 + c.offset)
        } else {
            scale_linear(c.interior, (1.0 - lambda).clamp(0.25, 1.0))
        }
    } else if p.flags & CONV != 0 {
        let v = value_v(p, st.n_min);
        let hue = c.density * (1.0 + v).ln() / st.u_max;
        let base = lut_lookup(lut, c.offset + p.root as f32 * 0.618_034 + hue);
        scale_linear(base, (-c.newton_shading * v * 0.05).exp().clamp(0.0, 1.0))
    } else if p.flags & ESC != 0 {
        let v = value_v(p, st.n_min);
        lut_lookup(lut, transfer_t(v, c, st) + c.offset)
    } else {
        c.interior
    };
    if c.edge_width > 0.0 && p.flags & DEV != 0 && p.flags & INT == 0 {
        rgb = scale_linear(rgb, (p.de / c.edge_width).clamp(0.0, 1.0).sqrt());
    }
    rgb
}

/// Färbt ein Rohbild → RGB8.
pub fn colorize(raw: &Raw, c: &Coloring) -> Vec<u8> {
    let lut = c.gradient.lut();
    let st = stats(raw);
    let mut out = Vec::with_capacity(raw.px.len() * 3);
    for p in &raw.px {
        out.extend_from_slice(&color_pixel(p, c, &lut, &st));
    }
    out
}

/// Supersampling: Mittelung in linearem Licht.
pub fn downsample(src: &[u8], w: usize, h: usize, f: usize) -> Vec<u8> {
    let (ow, oh) = (w / f, h / f);
    let lin: Vec<f32> = (0..=255u8).map(s2l).collect();
    let inv = 1.0 / (f * f) as f32;
    let mut out = vec![0u8; ow * oh * 3];
    for oy in 0..oh {
        for ox in 0..ow {
            let mut acc = [0f32; 3];
            for sy in 0..f {
                for sx in 0..f {
                    let i = ((oy * f + sy) * w + ox * f + sx) * 3;
                    for ch in 0..3 {
                        acc[ch] += lin[src[i + ch] as usize];
                    }
                }
            }
            let o = (oy * ow + ox) * 3;
            for ch in 0..3 {
                out[o + ch] = l2s(acc[ch] * inv);
            }
        }
    }
    out
}
