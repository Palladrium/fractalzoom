//! Färbung V2 (faerbung.md §3): Nachbarschaft, gefilterter Verlauf, Iterationsregeln, Relief,
//! Leuchten, Nachbearbeitung.
//!
//! **CPU = GPU:** Jeder Schritt hier hat ein Gegenstück in `fz-gpu/src/wgsl/color.wgsl` mit
//! denselben f32-Rechenschritten in derselben Reihenfolge. Abgeleitete Konstanten ([`Consts`],
//! [`RulePrep`], Präfixsummen) werden **einmal** auf der CPU berechnet und unverändert an die GPU
//! gegeben, damit beide Seiten mit denselben Zahlen rechnen.

use fz_core::types::{RawImage, RawPixel, flags};

use crate::{Coloring, ImageColorStats, LUT_SIZE, RuleKind, linear_to_srgb, lut_index, srgb_to_linear, transfer_dt_dv, transfer_t, value_v};

/// Höchstzahl aktiver Iterationsregeln.
pub const MAX_RULES: usize = 16;

/// Distanz aus dem Gradienten der glatten Iterationszahl, wenn keine Distanzschätzung vorliegt:
/// `d ≈ DE_FROM_GRADIENT / |∇ν|` (beide in Rechenpixeln). Herleitung: `ν = −log2 G + konst.` mit
/// dem Green-Potential `G`; unsere Distanzschätzung ist `d = G/|∇G|` → `|∇ν| = 1/(ln 2 · d)`.
/// Gemessen an Mandelbrot-Rohdaten mit `DE_VALID`: Median `de·|∇ν|` = 1,443 (faerbung-v2.md §4).
pub const DE_FROM_GRADIENT: f32 = std::f32::consts::LOG2_E;

/// Schalter in [`Consts::opts`].
pub const OPT_CYCLE: u32 = 1;
pub const OPT_FILTER: u32 = 2;
pub const OPT_RELIEF: u32 = 4;
pub const OPT_GLOW: u32 = 8;
pub const OPT_POST: u32 = 16;
/// Stripe-Färbung (P5 §5): Rohwert aus dem Zusatzkanal `RawAux::stripe`.
pub const OPT_STRIPE: u32 = 64;
/// Lyapunov: Chaos (λ ≥ 0) mit gedämpftem Verlauf (`Coloring::lyapunov_chaos`, V2-QA).
pub const OPT_LYAP_CHAOS: u32 = 128;
/// Helligkeit des Verlaufs im Lyapunov-Chaos (mal `clamp(1 − λ, 0.25, 1)`).
pub const LYAP_CHAOS_GAIN: f32 = 0.45;
/// Verschiebung des Verlaufs im Lyapunov-Chaos (Gegenseite; mit der halben Steigung `√λ · density · 0.25` landen typische λ ≈ 0,1 … 0,7 im hellen, warmen Teil der Standardverläufe).
pub const LYAP_CHAOS_SHIFT: f32 = 0.5;
/// Konvergenz-Schattierung: Ab `n_min` > `CONV_SCALE_N` (alle Pixel brauchen viele Schritte, z. B.
/// Nova-Minibrots) wird `v` mit `CONV_SCALE_N / n_min` gestaucht; darunter bleibt alles wie bisher.
pub const CONV_SCALE_N: f32 = 32.0;

/// Abgeleitete Konstanten einer Färbung (CPU-Referenz und GPU-Uniform).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Consts {
    pub opts: u32,
    /// Iterationsmodus: Start als ganzzahliger Teil (Zweierkomplement) und Bruchteil.
    pub cyc_s_int: u32,
    pub cyc_s_frac: f32,
    /// `frac(65536 / period)`, `frac(256 / period)`, `1 / period`.
    pub cyc_c16: f32,
    pub cyc_c8: f32,
    pub cyc_inv_p: f32,
    pub relief_strength: f32,
    pub relief_height: f32,
    /// Exponent `1 − balance` der Steigung.
    pub relief_expo: f32,
    /// Lichtrichtung (x rechts, y oben, z zum Betrachter), Einheitsvektor.
    pub light: [f32; 3],
    /// Halbvektor zwischen Licht und Blickrichtung (Glanz).
    pub half: [f32; 3],
    pub gloss: f32,
    pub shininess: f32,
    pub metal: f32,
    pub glow_strength: f32,
    pub glow_inv_width: f32,
    pub glow_core: f32,
    /// `2^exposure`.
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub inv_gamma: f32,
    /// Stripe (P5 §5): Gewicht `w` (0 = aus), Dichte und Phase der Verlaufsposition, Modus
    /// (0 = Verlauf mischen, 1 = Helligkeit).
    pub stripe_w: f32,
    pub stripe_density: f32,
    pub stripe_offset: f32,
    pub stripe_mode: u32,
}

fn cl(x: f32, lo: f32, hi: f32, d: f32) -> f32 {
    if x.is_finite() { x.clamp(lo, hi) } else { d }
}

/// `x − floor(x)` (wie WGSL `fract`, nicht `f32::fract`).
#[inline]
pub fn fract(x: f32) -> f32 {
    x - x.floor()
}

/// Ganzzahliger Teil (Zweierkomplement, für `n − a` modulo 2³²) und Bruchteil einer Iteration.
pub fn split_iter(a: f64) -> (u32, f32) {
    let a = if a.is_finite() { a.clamp(-2.0e9, 4.2e9) } else { 0.0 };
    let fl = a.floor();
    ((fl as i64) as u32, (a - fl) as f32)
}

impl Consts {
    pub fn new(c: &Coloring) -> Consts {
        let mut k = Consts { exposure: 1.0, contrast: 1.0, saturation: 1.0, inv_gamma: 1.0, ..Default::default() };
        if c.cycle.enabled {
            k.opts |= OPT_CYCLE;
            let p = if c.cycle.period.is_finite() { c.cycle.period.clamp(0.05, 1e9) } else { 64.0 };
            let (si, sf) = split_iter(c.cycle.start);
            k.cyc_s_int = si;
            k.cyc_s_frac = sf;
            let c16 = 65536.0 / p;
            let c8 = 256.0 / p;
            k.cyc_c16 = (c16 - c16.floor()) as f32;
            k.cyc_c8 = (c8 - c8.floor()) as f32;
            k.cyc_inv_p = (1.0 / p) as f32;
        }
        if c.palette_filter {
            k.opts |= OPT_FILTER;
        }
        if c.lyapunov_chaos {
            k.opts |= OPT_LYAP_CHAOS;
        }
        let r = &c.relief;
        let strength = cl(r.strength, 0.0, 1.0, 0.0);
        let gloss = cl(r.gloss, 0.0, 2.0, 0.0);
        if strength > 0.0 || gloss > 0.0 {
            k.opts |= OPT_RELIEF;
            k.relief_strength = strength;
            k.relief_height = cl(r.height, -1000.0, 1000.0, 1.0);
            k.relief_expo = 1.0 - cl(r.balance, 0.0, 1.0, 1.0);
            let az = cl(r.azimuth, -1e6, 1e6, 135.0).to_radians();
            let el = cl(r.elevation, 5.0, 90.0, 45.0).to_radians();
            k.light = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
            let h = [k.light[0], k.light[1], k.light[2] + 1.0];
            let hn = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
            k.half = [h[0] / hn, h[1] / hn, h[2] / hn];
            k.gloss = gloss;
            k.shininess = cl(r.shininess, 1.0, 512.0, 24.0);
            k.metal = cl(r.metal, 0.0, 1.0, 0.0);
        }
        let g = &c.glow;
        let gs = cl(g.strength, 0.0, 1.0, 0.0);
        let core = cl(g.core, 0.0, 4.0, 0.0);
        if gs > 0.0 || core > 0.0 {
            k.opts |= OPT_GLOW;
            k.glow_strength = gs;
            k.glow_inv_width = 1.0 / cl(g.width, 0.05, 1e6, 4.0);
            k.glow_core = core;
        }
        let s = &c.stripe;
        let sw = cl(s.weight, 0.0, 1.0, 0.0);
        if s.enabled && sw > 0.0 {
            k.opts |= OPT_STRIPE;
            k.stripe_w = sw;
            k.stripe_density = cl(s.palette_density, 0.0, 64.0, 1.0);
            k.stripe_offset = cl(s.palette_offset, -1e6, 1e6, 0.0);
            k.stripe_mode = u32::from(s.mode == crate::StripeMix::Brightness);
        }
        let p = &c.post;
        if !p.is_neutral() {
            k.opts |= OPT_POST;
            k.exposure = cl(p.exposure, -4.0, 4.0, 0.0).exp2();
            k.contrast = cl(p.contrast, 0.2, 5.0, 1.0);
            k.saturation = cl(p.saturation, 0.0, 3.0, 1.0);
            k.inv_gamma = 1.0 / cl(p.gamma, 0.2, 5.0, 1.0);
        }
        k
    }
}

/// Vorbereitete Iterationsregel (CPU-Referenz und GPU-Puffer).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RulePrep {
    /// 0 Bereich, 1 unter, 2 ab, 3 periodisch.
    pub kind: u32,
    pub a_int: u32,
    pub a_frac: f32,
    pub b_int: u32,
    pub b_frac: f32,
    /// Abstand der Bänder (≥ 1).
    pub every: u32,
    /// Bandbreite in `[0, every]`.
    pub width: f32,
    /// Halbe weiche Kante.
    pub half_soft: f32,
    pub opacity: f32,
    /// Farbe in linearem Licht.
    pub color: [f32; 3],
}

/// Aktive Regeln vorbereiten (höchstens [`MAX_RULES`]); Rückgabe: Anzahl.
pub fn prepare_rules(c: &Coloring, out: &mut [RulePrep; MAX_RULES]) -> usize {
    let mut n = 0;
    for r in c.rules.iter().filter(|r| r.enabled) {
        if n == MAX_RULES {
            break;
        }
        let (a_int, a_frac) = split_iter(r.from);
        let (b_int, b_frac) = split_iter(r.to);
        let every = r.every.clamp(1, 1_000_000_000);
        let width = if r.width.is_finite() { r.width.clamp(0.0, every as f64) as f32 } else { 1.0 };
        out[n] = RulePrep {
            kind: match r.kind {
                RuleKind::Range => 0,
                RuleKind::Below => 1,
                RuleKind::Above => 2,
                RuleKind::Periodic => 3,
            },
            a_int,
            a_frac,
            b_int,
            b_frac,
            every,
            width,
            half_soft: cl(r.soft, 0.0, 1e6, 0.0) * 0.5,
            opacity: cl(r.opacity, 0.0, 1.0, 1.0),
            color: [srgb_to_linear(r.color[0]), srgb_to_linear(r.color[1]), srgb_to_linear(r.color[2])],
        };
        n += 1;
    }
    n
}

/// Alle Tabellen einer Färbung: LUT, Präfixsummen (lineares Licht), Regeln, Konstanten.
#[derive(Clone, Debug)]
pub struct ColorTables {
    pub lut: Vec<[u8; 4]>,
    /// `prefix[i] = Σ_{j<i} lin(lut[j])` (RGB, vierte Komponente 0), Länge `LUT_SIZE + 1`.
    pub prefix: Vec<[f32; 4]>,
    pub rules: Vec<RulePrep>,
    pub k: Consts,
}

impl ColorTables {
    pub fn new(c: &Coloring) -> ColorTables {
        let lut = c.lut();
        let mut prefix = Vec::with_capacity(LUT_SIZE + 1);
        let mut acc = [0f32; 4];
        prefix.push(acc);
        for e in &lut {
            for ch in 0..3 {
                acc[ch] += srgb_to_linear(e[ch]);
            }
            prefix.push(acc);
        }
        let mut rules = [RulePrep::default(); MAX_RULES];
        let nr = prepare_rules(c, &mut rules);
        ColorTables { lut, prefix, rules: rules[..nr].to_vec(), k: Consts::new(c) }
    }

    /// Braucht die Färbung den Gradienten der Nachbarschaft?
    pub fn needs_gradient(&self) -> bool {
        self.k.opts & (OPT_FILTER | OPT_RELIEF | OPT_GLOW) != 0 || !self.rules.is_empty()
    }

    pub(crate) fn ctx(&self) -> Ctx<'_> {
        Ctx { lut: &self.lut, prefix: Some(&self.prefix), rules: &self.rules, k: &self.k }
    }
}

pub(crate) struct Ctx<'a> {
    pub lut: &'a [[u8; 4]],
    pub prefix: Option<&'a [[f32; 4]]>,
    pub rules: &'a [RulePrep],
    pub k: &'a Consts,
}

/// Pixelklasse für die Nachbarschaft: 0 = keine Fläche (noch nicht berechnet, innen, Lyapunov),
/// 1 = entkommen, 2 + Wurzel = konvergiert. Nur Pixel derselben Klasse sind Nachbarn.
#[inline]
pub fn class_of(f: u32) -> u32 {
    if f & (flags::PENDING | flags::LYAPUNOV | flags::INTERIOR) != 0 {
        return 0;
    }
    if f & flags::CONVERGED != 0 {
        return 2 + flags::root_index(f);
    }
    if f & flags::ESCAPED != 0 {
        return 1;
    }
    0
}

/// Gradient `(∂ν/∂x, ∂ν/∂y)` der glatten Iterationszahl in Iterationen je Rechenpixel (y nach unten),
/// aus der 3×3-Nachbarschaft: je Zeile (Spalte) zentrale Differenz, an Rändern und bei fremden
/// Nachbarn einseitig, gewichtet 1-2-1 (Sobel). Differenzen exakt über `n` (u32) und `frac`.
pub fn gradient_at(img: &RawImage, x: u32, y: u32) -> [f32; 2] {
    let (w, h) = (img.width as i64, img.height as i64);
    let c = img.get(x, y);
    let cls = class_of(c.flags);
    if cls == 0 {
        return [0.0, 0.0];
    }
    // v[r][s]: Wert relativ zur Mitte, ok[r][s]: gültiger Nachbar (r = Zeile, s = Spalte)
    let mut v = [[0f32; 3]; 3];
    let mut ok = [[false; 3]; 3];
    for r in 0..3usize {
        for s in 0..3usize {
            let (xx, yy) = (x as i64 + s as i64 - 1, y as i64 + r as i64 - 1);
            if xx < 0 || yy < 0 || xx >= w || yy >= h {
                continue;
            }
            let q = img.pixels[(yy * w + xx) as usize];
            if class_of(q.flags) != cls {
                continue;
            }
            ok[r][s] = true;
            v[r][s] = (q.n.wrapping_sub(c.n) as i32) as f32 + (q.frac - c.frac);
        }
    }
    let wt = [1.0f32, 2.0, 1.0];
    let diff = |a: f32, oa: bool, m: f32, om: bool, b: f32, ob: bool| -> Option<f32> {
        if oa && ob {
            Some((b - a) * 0.5)
        } else if ob && om {
            Some(b - m)
        } else if oa && om {
            Some(m - a)
        } else {
            None
        }
    };
    let (mut sx, mut wx, mut sy, mut wy) = (0f32, 0f32, 0f32, 0f32);
    for i in 0..3 {
        if let Some(d) = diff(v[i][0], ok[i][0], v[i][1], ok[i][1], v[i][2], ok[i][2]) {
            sx += wt[i] * d;
            wx += wt[i];
        }
        if let Some(d) = diff(v[0][i], ok[0][i], v[1][i], ok[1][i], v[2][i], ok[2][i]) {
            sy += wt[i] * d;
            wy += wt[i];
        }
    }
    [if wx > 0.0 { sx / wx } else { 0.0 }, if wy > 0.0 { sy / wy } else { 0.0 }]
}

#[inline]
fn lin3(c: [u8; 4]) -> [f32; 3] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2])]
}

/// Iterationsmodus: `t = (ν − start)/period` modulo 1, exakt für große `n`
/// (`n − start` wird ganzzahlig in 2¹⁶-, 2⁸- und Restanteil zerlegt).
#[inline]
pub fn cycle_t(p: &RawPixel, k: &Consts) -> f32 {
    let d = p.n.wrapping_sub(k.cyc_s_int) as i32;
    let hi = d >> 16;
    let mid = (d >> 8) & 255;
    let lo = d & 255;
    let a = fract(hi as f32 * k.cyc_c16);
    let b = fract(mid as f32 * k.cyc_c8);
    let r = (lo as f32 + (p.frac - k.cyc_s_frac)) * k.cyc_inv_p;
    a + b + r
}

/// Stammfunktion der LUT (lineares Licht) bei `u` Einträgen, `u ∈ [−LUT_SIZE, 2·LUT_SIZE)`.
#[inline]
fn lut_integral(cx: &Ctx, prefix: &[[f32; 4]], u: f32) -> [f32; 3] {
    let n = LUT_SIZE as f32;
    let (uu, base) = if u < 0.0 {
        (u + n, -1.0f32)
    } else if u >= n {
        (u - n, 1.0f32)
    } else {
        (u, 0.0f32)
    };
    let i = (uu.max(0.0) as usize).min(LUT_SIZE - 1);
    let f = uu - i as f32;
    let e = lin3(cx.lut[i]);
    let tot = prefix[LUT_SIZE];
    let pi = prefix[i];
    [
        base * tot[0] + pi[0] + f * e[0],
        base * tot[1] + pi[1] + f * e[1],
        base * tot[2] + pi[2] + f * e[2],
    ]
}

/// Farbe aus dem Verlauf an `t`, gemittelt über die Breite `fw` (Farbdurchläufe): Kastenfilter über
/// die Präfixsummen. `fw · LUT_SIZE ≤ 1` → nächster Eintrag (wie V1).
#[inline]
fn palette(cx: &Ctx, t: f32, fw: f32) -> [f32; 3] {
    let idx = lut_index(t);
    let Some(prefix) = cx.prefix else {
        return lin3(cx.lut[idx]);
    };
    let n = LUT_SIZE as f32;
    let span = fw * n;
    if span.is_nan() || span <= 1.0 {
        return lin3(cx.lut[idx]);
    }
    if span >= n {
        let tot = prefix[LUT_SIZE];
        return [tot[0] / n, tot[1] / n, tot[2] / n];
    }
    let mut tt = fract(t);
    if tt.is_nan() || tt < 0.0 {
        tt = 0.0;
    }
    let a = tt * n - span * 0.5;
    let b = tt * n + span * 0.5;
    let sa = lut_integral(cx, prefix, a);
    let sb = lut_integral(cx, prefix, b);
    let inv = 1.0 / (b - a);
    [(sb[0] - sa[0]) * inv, (sb[1] - sa[1]) * inv, (sb[2] - sa[2]) * inv]
}

/// Anteil von `[x − h, x + h]` mit Wert ≥ 0.
#[inline]
fn above(x: f32, h: f32) -> f32 {
    if h > 0.0 {
        ((x + h) / (h + h)).clamp(0.0, 1.0)
    } else if x >= 0.0 {
        1.0
    } else {
        0.0
    }
}

/// Stammfunktion des periodischen Bandes (Breite `w`, Abstand `k`).
#[inline]
fn band_integral(u: f32, k: f32, w: f32) -> f32 {
    let q = (u / k).floor();
    q * w + (u - q * k).min(w)
}

/// Deckung einer Regel am Pixel (Kastenfilter mit halber Breite `h` in Iterationen).
#[inline]
fn rule_cover(r: &RulePrep, p: &RawPixel, h: f32) -> f32 {
    let da = p.n.wrapping_sub(r.a_int) as i32;
    let xa = da as f32 + (p.frac - r.a_frac);
    match r.kind {
        0 => {
            let xb = (p.n.wrapping_sub(r.b_int) as i32) as f32 + (p.frac - r.b_frac);
            (above(xa, h) - above(xb, h)).clamp(0.0, 1.0)
        }
        1 => 1.0 - above(xa, h),
        2 => above(xa, h),
        _ => {
            let k = r.every as i32;
            let y = da.rem_euclid(k) as f32 + (p.frac - r.a_frac);
            let kf = k as f32;
            if h > 0.0 {
                ((band_integral(y + h, kf, r.width) - band_integral(y - h, kf, r.width)) / (h + h)).clamp(0.0, 1.0)
            } else {
                let ym = y - (y / kf).floor() * kf;
                if ym < r.width { 1.0 } else { 0.0 }
            }
        }
    }
}

/// Iterationsregeln der Reihe nach (in linearem Licht), Fußabdruck `foot` = halbe Pixelbreite in Iterationen.
#[inline]
fn apply_rules(mut lin: [f32; 3], p: &RawPixel, foot: f32, rules: &[RulePrep]) -> [f32; 3] {
    for r in rules {
        let a = rule_cover(r, p, foot + r.half_soft) * r.opacity;
        for (l, c) in lin.iter_mut().zip(r.color) {
            *l += (c - *l) * a;
        }
    }
    lin
}

/// Relief: Höhenfeld mit Steigung `s = height · m^expo` in Richtung des Gradienten, diffuse
/// Beleuchtung relativ zur flachen Fläche, Glanz nach Blinn-Phong (Farbe zwischen Weiß und der
/// auf Helligkeit 1 gebrachten Oberflächenfarbe, je nach `metal`).
#[inline]
fn relief(lin: [f32; 3], g: [f32; 2], m: f32, k: &Consts) -> [f32; 3] {
    let s = k.relief_height * m.powf(k.relief_expo);
    let ux = g[0] / m;
    let uy = -g[1] / m;
    let inv = 1.0 / (1.0 + s * s).sqrt();
    let ndl = (k.light[2] - s * (ux * k.light[0] + uy * k.light[1])) * inv;
    let diff = ndl.max(0.0) / k.light[2];
    let shade = 1.0 + k.relief_strength * (diff - 1.0);
    let ndh = (k.half[2] - s * (ux * k.half[0] + uy * k.half[1])) * inv;
    let spec = k.gloss * ndh.max(0.0).powf(k.shininess);
    let mx = lin[0].max(lin[1]).max(lin[2]).max(1e-4);
    let tint = |l: f32| (1.0 - k.metal) + k.metal * (l / mx);
    [lin[0] * shade + spec * tint(lin[0]), lin[1] * shade + spec * tint(lin[1]), lin[2] * shade + spec * tint(lin[2])]
}

/// Leuchten: Helligkeit `(1 − s) + s·I`, `I = 1/(1 + d/w)²`, dazu ein weißer Kern `core · I²`.
#[inline]
fn glow(lin: [f32; 3], d: f32, k: &Consts) -> [f32; 3] {
    let q = d.max(0.0) * k.glow_inv_width;
    let i = 1.0 / ((1.0 + q) * (1.0 + q));
    let f = (1.0 - k.glow_strength) + k.glow_strength * i;
    let core = k.glow_core * i * i;
    [lin[0] * f + core, lin[1] * f + core, lin[2] * f + core]
}

/// Nachbearbeitung: Belichtung, Kontrast (S-Kurve `x^c / (x^c + (1−x)^c)` auf dem sRGB-kodierten
/// Wert, 0, ½ und 1 bleiben fest), Sättigung (um die Luminanz), Gamma.
#[inline]
fn post(mut lin: [f32; 3], k: &Consts) -> [f32; 3] {
    for l in &mut lin {
        *l *= k.exposure;
    }
    if k.contrast != 1.0 {
        for l in &mut lin {
            let x = crate::oklab::linear_to_srgb_f(l.clamp(0.0, 1.0));
            *l = if x <= 0.0 {
                0.0
            } else if x >= 1.0 {
                1.0
            } else {
                let a = x.powf(k.contrast);
                let b = (1.0 - x).powf(k.contrast);
                crate::oklab::srgb_to_linear_f(a / (a + b))
            };
        }
    }
    if k.saturation != 1.0 {
        let y = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
        for l in &mut lin {
            *l = (y + (*l - y) * k.saturation).max(0.0);
        }
    }
    if k.inv_gamma != 1.0 {
        for l in &mut lin {
            *l = if *l > 0.0 { l.powf(k.inv_gamma) } else { 0.0 };
        }
    }
    lin
}

/// Färbt ein Pixel mit Gradient `g` (0 = keine Nachbarn) – der gemeinsame Kern von
/// [`crate::color_pixel`] und [`crate::color_at`]. `map`: Verlaufsposition von außen (Video).
pub(crate) fn color_core(
    p: &RawPixel,
    g: [f32; 2],
    c: &Coloring,
    cx: &Ctx,
    st: &ImageColorStats,
    map: Option<(f32, f32)>,
) -> [u8; 4] {
    color_core_aux(p, g, c, cx, st, map, None)
}

/// Wie [`color_core`], mit dem Stripe-Rohwert des Pixels (P5 §5; `None`: ohne Zusatzkanal, dann
/// wirkt die Stripe-Färbung nicht).
pub(crate) fn color_core_aux(
    p: &RawPixel,
    g: [f32; 2],
    c: &Coloring,
    cx: &Ctx,
    st: &ImageColorStats,
    map: Option<(f32, f32)>,
    stripe: Option<f32>,
) -> [u8; 4] {
    if p.flags & flags::PENDING != 0 {
        return [0, 0, 0, 0];
    }
    let k = cx.k;
    let m = (g[0] * g[0] + g[1] * g[1]).sqrt();
    let interior = [srgb_to_linear(c.interior[0]), srgb_to_linear(c.interior[1]), srgb_to_linear(c.interior[2])];
    let mut surface = false;
    let mut lin: [f32; 3] = if p.flags & flags::LYAPUNOV != 0 {
        let lambda = p.de;
        if lambda < 0.0 {
            lin3(cx.lut[lut_index((-lambda).sqrt() * c.density * 0.5 + c.offset)])
        } else if k.opts & OPT_LYAP_CHAOS != 0 {
            // Chaos (V2-QA): Innenfarbe plus gedämpfter Verlauf auf der Gegenseite nach √λ (halbe Steigung)
            let f = (1.0 - lambda).clamp(0.25, 1.0);
            let g = lin3(cx.lut[lut_index(lambda.sqrt() * c.density * 0.25 + c.offset + LYAP_CHAOS_SHIFT)]);
            let a = LYAP_CHAOS_GAIN * f;
            [interior[0] * f + g[0] * a, interior[1] * f + g[1] * a, interior[2] * f + g[2] * a]
        } else {
            let f = (1.0 - lambda).clamp(0.25, 1.0);
            [interior[0] * f, interior[1] * f, interior[2] * f]
        }
    } else if p.flags & flags::CONVERGED != 0 {
        let root = flags::root_index(p.flags) as f32;
        // Wie bei entkommenen Pixeln relativ zu `n_min` (faerbung.md §2.4, Änderung 2026-12-04).
        let v = value_v(p, st.n_min);
        // Farbton wandert mit der Schrittzahl (Änderung 2026-12-04b).
        let hue = c.density * (1.0 + v).ln() / st.u_max;
        let t = c.offset + root * 0.618_034 + hue;
        let base = lin3(cx.lut[lut_index(t)]);
        // V2-QA: brauchen alle Pixel viele Schritte (n_min groß, Nova-Minibrots), zählt v relativ dazu
        let vs = v * (CONV_SCALE_N / st.n_min.max(1) as f32).min(1.0);
        let shade = (-c.newton_shading * vs * 0.05).exp().clamp(0.0, 1.0);
        surface = true;
        [base[0] * shade, base[1] * shade, base[2] * shade]
    } else if p.flags & flags::ESCAPED != 0 {
        let (t0, dtdv) = match map {
            Some(x) => x,
            None if k.opts & OPT_CYCLE != 0 => (cycle_t(p, k), k.cyc_inv_p),
            None => {
                let v = value_v(p, st.n_min);
                (transfer_t(v, c, st), transfer_dt_dv(v, c, st))
            }
        };
        let fw = if k.opts & OPT_FILTER != 0 { dtdv.abs() * m } else { 0.0 };
        surface = true;
        match stripe.filter(|_| k.opts & OPT_STRIPE != 0) {
            // Stripe (P5 §5): Verlaufsposition mischen bzw. Helligkeit
            Some(sv) if k.stripe_mode == 0 => {
                let w = k.stripe_w;
                let ts = sv * k.stripe_density + k.stripe_offset;
                palette(cx, (1.0 - w) * t0 + w * ts + c.offset, fw * (1.0 - w))
            }
            Some(sv) => {
                let f = 1.0 - k.stripe_w + k.stripe_w * sv;
                let l = palette(cx, t0 + c.offset, fw);
                [l[0] * f, l[1] * f, l[2] * f]
            }
            None => palette(cx, t0 + c.offset, fw),
        }
    } else {
        interior
    };
    if surface {
        lin = apply_rules(lin, p, m * 0.5, cx.rules);
        if k.opts & OPT_RELIEF != 0 && m > 0.0 {
            lin = relief(lin, g, m, k);
        }
    }
    if c.edge_width > 0.0 && p.flags & flags::DE_VALID != 0 && p.flags & flags::INTERIOR == 0 {
        let e = (p.de / c.edge_width).clamp(0.0, 1.0).sqrt();
        lin = [lin[0] * e, lin[1] * e, lin[2] * e];
    }
    if surface && k.opts & OPT_GLOW != 0 {
        let d = if p.flags & flags::DE_VALID != 0 {
            p.de
        } else if m > 0.0 {
            DE_FROM_GRADIENT / m
        } else {
            1e30
        };
        lin = glow(lin, d, k);
    }
    if k.opts & OPT_POST != 0 {
        lin = post(lin, k);
    }
    [linear_to_srgb(lin[0]), linear_to_srgb(lin[1]), linear_to_srgb(lin[2]), 255]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bands, IterCycle, IterRule, Post, Relief, color_at, color_pixel, colorize};

    fn esc(n: u32, frac: f32) -> RawPixel {
        RawPixel { n, frac, de: 0.0, flags: flags::ESCAPED }
    }

    /// Bild mit `ν = a·x + b·y + c0` (linear), alle Pixel entkommen.
    fn ramp(w: u32, h: u32, a: f64, b: f64, c0: f64) -> RawImage {
        let mut img = RawImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let nu = c0 + a * x as f64 + b * y as f64;
                img.pixels[(y * w + x) as usize] = esc(nu.floor() as u32, (nu - nu.floor()) as f32);
            }
        }
        img
    }

    #[test]
    fn gradient_exact_on_ramp_including_borders() {
        let img = ramp(7, 5, 0.75, -1.25, 1_000_000.0);
        for y in 0..5 {
            for x in 0..7 {
                let g = gradient_at(&img, x, y);
                assert!((g[0] - 0.75).abs() < 1e-3 && (g[1] + 1.25).abs() < 1e-3, "({x},{y}) {g:?}");
            }
        }
        // Nachbarn anderer Klasse zählen nicht
        let mut img2 = img.clone();
        img2.pixels[3 * 7 + 4].flags = flags::INTERIOR;
        let g = gradient_at(&img2, 3, 3);
        assert!((g[0] - 0.75).abs() < 1e-3 && (g[1] + 1.25).abs() < 1e-3, "{g:?}");
    }

    #[test]
    fn cycle_is_exact_for_huge_iterations() {
        for &(period, start) in &[(64.0f64, 0.0f64), (12.5, 1000.25), (1.0, 0.0), (0.3, 7.0), (777.7, -50.0)] {
            let c = Coloring { cycle: IterCycle { enabled: true, period, start }, ..Coloring::default() };
            let k = Consts::new(&c);
            for &n in &[0u32, 5, 1000, 65_535, 65_536, 1_234_567, 17_000_000, 300_000_000] {
                for &frac in &[0.0f32, 0.25, 0.999] {
                    let p = esc(n, frac);
                    let want = ((n as f64 + frac as f64 - start) / period).rem_euclid(1.0);
                    let got = fract(cycle_t(&p, &k)) as f64;
                    let err = (got - want).abs().min(1.0 - (got - want).abs());
                    let tol = if n > 100_000_000 { 2e-3 } else { 1e-4 };
                    assert!(err < tol, "P {period} s {start} n {n}+{frac}: {got} statt {want}");
                }
            }
        }
    }

    #[test]
    fn rules_range_below_above_periodic() {
        let mut c = Coloring { palette_filter: false, ..Coloring::default() };
        c.interior = [0, 0, 0];
        let white = [255u8, 255, 255];
        c.rules = vec![IterRule { kind: RuleKind::Range, from: 100.0, to: 200.0, color: white, ..Default::default() }];
        let lut = c.lut();
        let st = ImageColorStats { n_min: 0, u_max: 10.0, ..Default::default() };
        let col = |c: &Coloring, n: u32, f: f32| color_pixel(&esc(n, f), c, &lut, &st);
        assert_eq!(&col(&c, 150, 0.0)[..3], &white);
        assert_eq!(&col(&c, 100, 0.0)[..3], &white);
        assert_ne!(&col(&c, 99, 0.9)[..3], &white);
        assert_ne!(&col(&c, 200, 0.0)[..3], &white);
        c.rules[0].kind = RuleKind::Below;
        assert_eq!(&col(&c, 99, 0.9)[..3], &white);
        assert_ne!(&col(&c, 100, 0.0)[..3], &white);
        c.rules[0].kind = RuleKind::Above;
        assert_eq!(&col(&c, 1_000_000, 0.0)[..3], &white);
        c.rules[0] = IterRule { kind: RuleKind::Periodic, from: 3.0, every: 10, width: 2.0, color: white, ..Default::default() };
        for (n, f, hit) in [(3, 0.0, true), (4, 0.9, true), (5, 0.0, false), (13, 0.5, true), (12, 0.9, false), (1_000_003, 0.1, true)] {
            assert_eq!(col(&c, n, f)[..3] == white, hit, "n {n}+{f}");
        }
        // Weiche Kante: halbe Deckung genau an der Grenze
        c.rules[0] = IterRule { kind: RuleKind::Above, from: 50.0, soft: 2.0, color: white, ..Default::default() };
        let mut rr = [RulePrep::default(); MAX_RULES];
        prepare_rules(&c, &mut rr);
        assert!((rule_cover(&rr[0], &esc(50, 0.0), rr[0].half_soft) - 0.5).abs() < 1e-6);
        // Deaktivierte Regeln wirken nicht
        c.rules[0].enabled = false;
        assert_ne!(&col(&c, 60, 0.0)[..3], &white);
    }

    #[test]
    fn periodic_band_coverage_is_area_preserving() {
        // Großer Fußabdruck → Deckung = Anteil W/K
        let r = RulePrep { kind: 3, every: 10, width: 3.0, opacity: 1.0, ..Default::default() };
        let cov = rule_cover(&r, &esc(1234, 0.37), 25.0);
        assert!((cov - 0.3).abs() < 0.02, "{cov}");
    }

    #[test]
    fn palette_filter_averages_over_footprint() {
        let c = Coloring::default();
        let tb = c.tables();
        let cx = tb.ctx();
        // Fußabdruck ≥ 1 Durchlauf: Mittelwert des ganzen Verlaufs
        let mean = palette(&cx, 0.3, 2.0);
        let tot = tb.prefix[LUT_SIZE];
        for ch in 0..3 {
            assert!((mean[ch] - tot[ch] / LUT_SIZE as f32).abs() < 1e-6);
        }
        // Winziger Fußabdruck: nächster Eintrag
        let near = palette(&cx, 0.3, 1e-5);
        assert_eq!(near, lin3(tb.lut[lut_index(0.3)]));
        // Mittel über genau einen Eintrag (ausgerichtet) = dieser Eintrag
        let i = 300usize;
        let t = (i as f32 + 0.5) / LUT_SIZE as f32;
        let one = palette(&cx, t, 1.0001 / LUT_SIZE as f32);
        let e = lin3(tb.lut[i]);
        for ch in 0..3 {
            assert!((one[ch] - e[ch]).abs() < 2e-3, "{one:?} {e:?}");
        }
        // Über die Naht (t nahe 0): stetig, kein Sprung
        let a = palette(&cx, 0.0005, 0.01);
        let b = palette(&cx, 0.9995, 0.01);
        for ch in 0..3 {
            assert!((a[ch] - b[ch]).abs() < 0.01, "{a:?} {b:?}");
        }
    }

    #[test]
    fn relief_lights_slopes_facing_the_light() {
        let mut c = Coloring { palette_filter: false, ..Coloring::default() };
        c.gradient.stops = vec![crate::ColorStop { pos: 0.0, color: [128, 128, 128] }];
        c.transfer = crate::Transfer::Linear;
        c.relief = Relief { strength: 1.0, height: 2.0, balance: 1.0, azimuth: 0.0, elevation: 45.0, gloss: 0.0, ..Default::default() };
        let lum = |img: &RawImage| {
            let rgba = colorize(img, &c);
            rgba[(2 * img.width as usize + 2) * 4] as i32
        };
        // ν steigt nach rechts: Hang fällt zum Licht (von rechts) hin ab? Höhe steigt mit ν → der Hang
        // zeigt nach links, weg vom Licht → dunkler als flach (128); ν fällt nach rechts → heller.
        let up = lum(&ramp(5, 5, 1.0, 0.0, 100.0));
        let down = lum(&ramp(5, 5, -1.0, 0.0, 100.0));
        assert!(up < 128 && down > 128, "up {up} down {down}");
        // Flach (keine Steigung): unverändert
        let mut flat = RawImage::new(5, 5);
        for p in flat.pixels.iter_mut() {
            *p = esc(100, 0.5);
        }
        assert_eq!(lum(&flat), 128);
    }

    #[test]
    fn relief_is_resolution_consistent_with_scaling() {
        // Gleiche Steigung je Bildpixel: Rampe mit Steigung 1/Bildpixel bei f = 1 und 1/2 je
        // Rechenpixel bei f = 2 → gleiche Schattierung
        let mut c = Coloring { palette_filter: false, transfer: crate::Transfer::Linear, ..Coloring::default() };
        c.gradient.stops = vec![crate::ColorStop { pos: 0.0, color: [128, 128, 128] }];
        c.relief = Relief { strength: 1.0, height: 1.0, balance: 0.3, azimuth: 30.0, ..Default::default() };
        let a = colorize(&ramp(5, 5, 0.8, 0.3, 50.0), &c);
        let c2 = c.scaled_for_pixels(2.0);
        let b = colorize(&ramp(5, 5, 0.4, 0.15, 50.0), &c2);
        let i = (2 * 5 + 2) * 4;
        assert!((a[i] as i32 - b[i] as i32).abs() <= 1, "{} {}", a[i], b[i]);
    }

    #[test]
    fn glow_and_post() {
        let mut c = Coloring { palette_filter: false, ..Coloring::default() };
        c.gradient.stops = vec![crate::ColorStop { pos: 0.0, color: [200, 100, 50] }];
        c.glow.strength = 1.0;
        c.glow.width = 2.0;
        let lut = c.lut();
        let st = ImageColorStats::default();
        let near = RawPixel { n: 5, frac: 0.0, de: 0.0, flags: flags::ESCAPED | flags::DE_VALID };
        let far = RawPixel { de: 1000.0, ..near };
        assert_eq!(&color_pixel(&near, &c, &lut, &st)[..3], &[200, 100, 50]);
        let f = color_pixel(&far, &c, &lut, &st);
        assert!(f[0] < 10, "{f:?}");
        // Nachbearbeitung neutral = unverändert; Belichtung +1 = doppelt so hell (linear)
        let mut c2 = Coloring { palette_filter: false, ..Coloring::default() };
        c2.gradient = c.gradient.clone();
        let base = color_pixel(&near, &c2, &lut, &st);
        c2.post = Post::default();
        assert_eq!(color_pixel(&near, &c2, &lut, &st), base);
        c2.post.exposure = 1.0;
        let br = color_pixel(&near, &c2, &lut, &st);
        let l0 = srgb_to_linear(base[2]);
        assert!((srgb_to_linear(br[2]) - 2.0 * l0).abs() < 0.01);
        // Kontrast hält Schwarz und Weiß fest, Sättigung 0 = grau
        c2.post = Post { contrast: 2.0, ..Default::default() };
        let _ = color_pixel(&near, &c2, &lut, &st);
        c2.post = Post { saturation: 0.0, ..Default::default() };
        let g = color_pixel(&near, &c2, &lut, &st);
        assert!(g[0] == g[1] && g[1] == g[2], "{g:?}");
    }

    #[test]
    fn features_off_match_v1() {
        // Ohne neue Effekte (und ohne Farbglättung bei fehlenden Nachbarn) genau wie V1:
        // LUT-Farbe, Kanten in linearem Licht.
        let c = Coloring { edge_width: 2.0, ..Coloring::default() };
        let lut = c.gradient.lut();
        let st = ImageColorStats { n_min: 3, u_max: 8.0, cdf: vec![0.0; crate::HIST_BINS], pdf: vec![0.0; crate::HIST_BINS] };
        for i in 0..200u32 {
            let p = RawPixel { n: 3 + i * 7, frac: (i as f32 * 0.37).fract(), de: i as f32 * 0.02, flags: flags::ESCAPED | flags::DE_VALID };
            let v = value_v(&p, st.n_min);
            let mut want = crate::lut_lookup(&lut, crate::transfer_t(v, &c, &st) + c.offset);
            want = crate::scale_linear(want, (p.de / c.edge_width).clamp(0.0, 1.0).sqrt());
            assert_eq!(color_pixel(&p, &c, &lut, &st), want);
        }
    }

    #[test]
    fn color_at_on_tiles_matches_whole_image_for_smooth_fields() {
        // Kachelränder: einseitige Differenzen geben auf glatten Feldern denselben Gradienten
        let img = ramp(16, 8, 0.31, 0.17, 400.0);
        let c = Coloring { relief: Relief { strength: 0.8, ..Default::default() }, ..Coloring::default() };
        let tb = c.tables();
        let st = ImageColorStats::from_raw(&img);
        let mut tile = RawImage::new(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                tile.pixels[(y * 8 + x) as usize] = img.get(x + 8, y);
            }
        }
        for y in 0..8 {
            let a = color_at(&img, 8, y, &c, &tb, &st);
            let b = color_at(&tile, 0, y, &c, &tb, &st);
            for ch in 0..3 {
                assert!(a[ch].abs_diff(b[ch]) <= 1, "{a:?} {b:?}");
            }
        }
        let _ = Bands::default();
    }
}
