//! Videobilder aus Schlüsselbildern zusammensetzen.
//!
//! **Geometrie.** Ein Videobild mit Zoom `z = Z_j + f` (`0 ≤ f < 1`) zeigt den mittleren Teil `1/2^f` des
//! Schlüsselbilds `j` (Zoom `Z_j`), vergrößert um `2^f`. Das nächste Schlüsselbild `j + 1` (Zoom `Z_j + 1`)
//! deckt den mittleren Anteil `2^(f−1)` des Videobilds ab und ist dort schärfer; es wird mit weichem Rand
//! (Smoothstep über 10 % seiner halben Ausdehnung) über `j` gelegt.
//!
//! Für ein Videobild der Höhe `H` und Schlüsselbilder der Höhe `K = s·H` liegt das Ausgabepixel
//! `(x, y)` (Versatz `d = (x + ½ − W/2, y + ½ − H/2)` zur Mitte) im Schlüsselbild `j` bei
//! `K_mitte + d · r` mit `r = s · 2^(−f)` Schlüsselbildpixeln je Videopixel, in `j + 1` bei `r' = 2r`.
//!
//! **Filterung.** Beim Verkleinern (`r > 1`) wird wie bei GPU-Mipmaps zwischen zwei Stufen (2×2-Mittelung in
//! linearem Licht) bilinear und dazwischen linear gemischt (trilinear). Alles in linearem Licht; Ergebnis
//! sRGB, Alpha 255. Bei `s = 2` gilt `r ∈ (1, 2]` außen und `r' ∈ (2, 4]` innen: kein Pixel wird je
//! vergrößert, jedes Videopixel mittelt 1–16 gerechnete Punkte.

use rayon::prelude::*;

/// Anzahl der Mip-Stufen je Schlüsselbild (voll, ½, ¼).
pub const LEVELS: usize = 3;
/// Breite des weichen Rands des inneren Schlüsselbilds (Anteil der halben Ausdehnung).
pub const BLEND_MARGIN: f32 = 0.1;

const ENC_N: usize = 16_384;

/// Umrechnungstabellen sRGB ↔ linear.
pub struct Tables {
    to_lin: [f32; 256],
    to_srgb: Vec<u8>,
}

impl Default for Tables {
    fn default() -> Self {
        let mut to_lin = [0f32; 256];
        for (i, v) in to_lin.iter_mut().enumerate() {
            *v = fz_color::srgb_to_linear(i as u8);
        }
        let to_srgb = (0..ENC_N)
            .map(|i| fz_color::linear_to_srgb(i as f32 / (ENC_N - 1) as f32))
            .collect();
        Tables { to_lin, to_srgb }
    }
}

impl Tables {
    #[inline]
    fn lin(&self, c: u8) -> f32 {
        self.to_lin[c as usize]
    }
    #[inline]
    fn enc(&self, l: f32) -> u8 {
        let i = (l * (ENC_N - 1) as f32 + 0.5) as isize;
        self.to_srgb[i.clamp(0, ENC_N as isize - 1) as usize]
    }
}

/// Eine Mip-Stufe: RGBA8 (sRGB), Zeile für Zeile.
#[derive(Clone, Debug)]
pub struct Level {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Ein gefärbtes Schlüsselbild mit Mip-Stufen.
///
/// Es kann ein **mittiger Ausschnitt** des Schlüsselbilds sein (Färbung je Videobild: vom äußeren Bild
/// wird nur gefärbt, was das Videobild zeigt). `full_w × full_h` ist dann die Größe des ganzen
/// Schlüsselbilds (für den Maßstab), die Mitte des Ausschnitts ist die Mitte des Schlüsselbilds.
#[derive(Clone, Debug)]
pub struct Keyframe {
    pub index: usize,
    pub zoom_log2: f64,
    pub levels: Vec<Level>,
    /// Größe des ganzen Schlüsselbilds (ohne Ausschnitt gleich Stufe 0).
    pub full_w: u32,
    pub full_h: u32,
}

impl Keyframe {
    /// Baut die Mip-Stufen (im aktuellen rayon-Pool). `w`, `h` sollten durch 4 teilbar sein.
    pub fn new(
        index: usize,
        zoom_log2: f64,
        w: u32,
        h: u32,
        rgba: Vec<u8>,
        t: &Tables,
    ) -> Keyframe {
        assert_eq!(
            rgba.len(),
            (w * h * 4) as usize,
            "Schlüsselbild hat die falsche Größe"
        );
        let mut levels = vec![Level { w, h, rgba }];
        while levels.len() < LEVELS {
            let next = halve(levels.last().expect("Stufe"), t);
            levels.push(next);
        }
        Keyframe {
            index,
            zoom_log2,
            levels,
            full_w: w,
            full_h: h,
        }
    }

    /// Mittiger Ausschnitt `w × h` eines Schlüsselbilds der Größe `full_w × full_h` (Ursprung des
    /// Ausschnitts `((full_w − w)/2, (full_h − h)/2)`, durch 4 teilbar, damit die Mip-Stufen dieselben
    /// Pixel wie beim ganzen Bild haben).
    pub fn cropped(
        index: usize,
        zoom_log2: f64,
        (full_w, full_h): (u32, u32),
        w: u32,
        h: u32,
        rgba: Vec<u8>,
        t: &Tables,
    ) -> Keyframe {
        let mut k = Keyframe::new(index, zoom_log2, w, h, rgba, t);
        k.full_w = full_w;
        k.full_h = full_h;
        k
    }

    pub fn width(&self) -> u32 {
        self.levels[0].w
    }
    pub fn height(&self) -> u32 {
        self.levels[0].h
    }
    /// Speicherbedarf in Byte.
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.rgba.len()).sum()
    }
}

/// 2×2-Mittelung in linearem Licht (Ränder bei ungerader Größe: Randpixel wiederholt).
fn halve(src: &Level, t: &Tables) -> Level {
    let (w, h) = ((src.w / 2).max(1), (src.h / 2).max(1));
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let sw = src.w as usize;
    rgba.par_chunks_mut(w as usize * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let y0 = (2 * y).min(src.h as usize - 1);
            let y1 = (2 * y + 1).min(src.h as usize - 1);
            for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x0 = (2 * x).min(sw - 1);
                let x1 = (2 * x + 1).min(sw - 1);
                for (c, out) in px.iter_mut().take(3).enumerate() {
                    let s = t.lin(src.rgba[(y0 * sw + x0) * 4 + c])
                        + t.lin(src.rgba[(y0 * sw + x1) * 4 + c])
                        + t.lin(src.rgba[(y1 * sw + x0) * 4 + c])
                        + t.lin(src.rgba[(y1 * sw + x1) * 4 + c]);
                    *out = t.enc(s * 0.25);
                }
                px[3] = 255;
            }
        });
    Level { w, h, rgba }
}

/// Vorberechnete Abtaststelle auf einer Achse: Nachbarindizes und Gewicht des rechten/unteren Nachbarn.
#[derive(Clone, Copy, Debug)]
struct Tap {
    i0: u32,
    i1: u32,
    f: f32,
}

/// Abtaststellen einer Achse: Ausgabepixel `o` (Versatz `o + ½ − n/2` zur Mitte) liegt in Stufe `level`
/// bei `(mitte + d·r) / 2^level − ½` (Pixelmitten bei ganzen Zahlen; Ränder wiederholt).
fn axis_taps(n_out: u32, center: f64, r: f64, level: usize, len: u32) -> Vec<Tap> {
    let s = 1.0 / (1u32 << level) as f64;
    let max = len as i64 - 1;
    (0..n_out)
        .map(|o| {
            let d = o as f64 + 0.5 - n_out as f64 / 2.0;
            let u = (center + d * r) * s - 0.5;
            let fl = u.floor();
            Tap {
                i0: (fl as i64).clamp(0, max) as u32,
                i1: (fl as i64 + 1).clamp(0, max) as u32,
                f: (u - fl) as f32,
            }
        })
        .collect()
}

/// Bilineare Abtastung einer Mip-Stufe mit vorberechneten Achsen (gleicher Maßstab im ganzen Bild).
struct LevelTaps<'a> {
    lvl: &'a Level,
    xs: Vec<Tap>,
    ys: Vec<Tap>,
}

impl<'a> LevelTaps<'a> {
    fn new(k: &'a Keyframe, level: usize, r: f64, w: u32, h: u32) -> LevelTaps<'a> {
        let lvl = &k.levels[level];
        LevelTaps {
            lvl,
            xs: axis_taps(w, k.width() as f64 / 2.0, r, level, lvl.w),
            ys: axis_taps(h, k.height() as f64 / 2.0, r, level, lvl.h),
        }
    }

    #[inline]
    fn sample(&self, x: usize, y: usize, t: &Tables) -> [f32; 3] {
        let tx = self.xs[x];
        let ty = self.ys[y];
        let w = self.lvl.w as usize;
        let (r0, r1) = (ty.i0 as usize * w, ty.i1 as usize * w);
        let (x0, x1) = (tx.i0 as usize, tx.i1 as usize);
        let (a, b, c, d) = ((r0 + x0) * 4, (r0 + x1) * 4, (r1 + x0) * 4, (r1 + x1) * 4);
        let px = &self.lvl.rgba;
        let (fx, fy) = (tx.f, ty.f);
        let mut out = [0f32; 3];
        for ch in 0..3 {
            let top = t.lin(px[a + ch]) * (1.0 - fx) + t.lin(px[b + ch]) * fx;
            let bot = t.lin(px[c + ch]) * (1.0 - fx) + t.lin(px[d + ch]) * fx;
            out[ch] = top * (1.0 - fy) + bot * fy;
        }
        out
    }
}

/// Wahl von Stufe und Mischanteil für `r` Schlüsselbildpixel je Videopixel (trilinear).
#[derive(Clone, Copy, Debug)]
struct Sampler {
    level: usize,
    mix: f32,
}

impl Sampler {
    fn for_ratio(r: f64) -> Sampler {
        let lam = r.max(1e-9).log2().clamp(0.0, (LEVELS - 1) as f64);
        let level = (lam.floor() as usize).min(LEVELS - 1);
        let mix = if level + 1 < LEVELS {
            (lam - level as f64) as f32
        } else {
            0.0
        };
        Sampler { level, mix }
    }
}

/// Trilineare Abtastung eines Schlüsselbilds für ein ganzes Videobild.
struct KeyframeTaps<'a> {
    a: LevelTaps<'a>,
    b: Option<LevelTaps<'a>>,
    mix: f32,
}

impl<'a> KeyframeTaps<'a> {
    fn new(k: &'a Keyframe, r: f64, w: u32, h: u32) -> KeyframeTaps<'a> {
        let s = Sampler::for_ratio(r);
        let b = (s.mix > 1e-4).then(|| LevelTaps::new(k, s.level + 1, r, w, h));
        let mix = if b.is_some() { s.mix } else { 0.0 };
        KeyframeTaps {
            a: LevelTaps::new(k, s.level, r, w, h),
            b,
            mix,
        }
    }

    #[inline]
    fn sample(&self, x: usize, y: usize, t: &Tables) -> [f32; 3] {
        let a = self.a.sample(x, y, t);
        match &self.b {
            None => a,
            Some(lb) => {
                let b = lb.sample(x, y, t);
                let m = self.mix;
                [
                    a[0] + (b[0] - a[0]) * m,
                    a[1] + (b[1] - a[1]) * m,
                    a[2] + (b[2] - a[2]) * m,
                ]
            }
        }
    }
}

/// Keyframe-Pixel je Videopixel des äußeren Schlüsselbilds (Höhe `kh`) bei `f` (Videohöhe `h`).
pub fn outer_ratio(kh: u32, h: u32, f: f64) -> f64 {
    kh as f64 / h as f64 * (-f).exp2()
}

/// Mittiger Ausschnitt `[x0, y0, w, h]` des äußeren Schlüsselbilds `kw × kh`, den ein Videobild
/// `w × h` bei `f` abtastet, mit Rand für den Mip-Filter (8 Pixel). Ursprung durch 4 teilbar (gleiche
/// Mip-Pixel wie das ganze Bild), symmetrisch um die Mitte.
pub fn outer_crop(kw: u32, kh: u32, w: u32, h: u32, f: f64) -> [u32; 4] {
    let r = outer_ratio(kh, h, f);
    let edge = |k: u32, n: u32| -> u32 {
        let a = (n as f64 / 2.0) * r + 8.0;
        let x0 = (k as f64 / 2.0 - a).floor().max(0.0) as u32 / 4 * 4;
        x0.min(k.saturating_sub(4) / 2 / 4 * 4)
    };
    let (x0, y0) = (edge(kw, w), edge(kh, h));
    [x0, y0, kw - 2 * x0, kh - 2 * y0]
}

/// Setzt ein Videobild `w × h` zusammen: `outer` = Schlüsselbild `j`, `inner` = `j + 1` (falls vorhanden),
/// `f` = Bruchteil der Zoomstufe in `[0, 1)`. Schreibt RGBA8 (sRGB) nach `out` (im aktuellen rayon-Pool).
pub fn compose(
    outer: &Keyframe,
    inner: Option<&Keyframe>,
    f: f64,
    w: u32,
    h: u32,
    out: &mut [u8],
    t: &Tables,
) {
    assert_eq!(out.len(), (w * h * 4) as usize);
    // Maßstab aus der Größe des ganzen Schlüsselbilds (ein Ausschnitt hat dieselbe Mitte)
    let scale = outer.full_h as f64 / h as f64;
    let r_o = scale * (-f).exp2();
    let taps_o = KeyframeTaps::new(outer, r_o, w, h);
    // Innen: Ausdehnung in Videopixeln und Abstand zum Rand (0 = Mitte, 1 = Rand) je Spalte/Zeile
    let inner = inner.map(|k| {
        let r_i = r_o * 2.0 * (k.full_h as f64 / outer.full_h as f64);
        let hx = (k.full_w as f64 / 2.0) / r_i;
        let hy = (k.full_h as f64 / 2.0) / r_i;
        let qx: Vec<f32> = (0..w)
            .map(|x| ((x as f64 + 0.5 - w as f64 / 2.0).abs() / hx) as f32)
            .collect();
        let qy: Vec<f32> = (0..h)
            .map(|y| ((y as f64 + 0.5 - h as f64 / 2.0).abs() / hy) as f32)
            .collect();
        (KeyframeTaps::new(k, r_i, w, h), qx, qy)
    });
    out.par_chunks_mut(w as usize * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let row_inner = inner.as_ref().filter(|(_, _, qy)| qy[y] < 1.0);
            for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let mut w_in = 0f32;
                let mut col = [0f32; 3];
                if let Some((taps_i, qx, qy)) = row_inner {
                    let e = 1.0 - qx[x].max(qy[y]);
                    if e > 0.0 {
                        let q = (e / BLEND_MARGIN).min(1.0);
                        w_in = q * q * (3.0 - 2.0 * q);
                        let c = taps_i.sample(x, y, t);
                        col = [c[0] * w_in, c[1] * w_in, c[2] * w_in];
                    }
                }
                if w_in < 1.0 {
                    let c = taps_o.sample(x, y, t);
                    let wo = 1.0 - w_in;
                    col = [col[0] + c[0] * wo, col[1] + c[1] * wo, col[2] + c[2] * wo];
                }
                px[0] = t.enc(col[0]);
                px[1] = t.enc(col[1]);
                px[2] = t.enc(col[2]);
                px[3] = 255;
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetische „Welt“: glattes Farbmuster plus ein heller Punkt bei `(0.25, −0.12)` Welteinheiten.
    /// Schlüsselbild mit Zoom `z` (log2) und Höhe `kh`: Bildhöhe = 4 / 2^z Welteinheiten (wie fz-core).
    fn world_rgba(z: f64, kw: u32, kh: u32, dot: bool) -> Vec<u8> {
        let s = 4.0 / (z.exp2() * kh as f64);
        let mut v = vec![0u8; (kw * kh * 4) as usize];
        for y in 0..kh {
            for x in 0..kw {
                let wx = (x as f64 + 0.5 - kw as f64 / 2.0) * s;
                let wy = (kh as f64 / 2.0 - y as f64 - 0.5) * s;
                let i = ((y * kw + x) * 4) as usize;
                let (r, g, b) = if dot {
                    // Gaußscher Fleck mit Radius 0,02 Welteinheiten
                    let d2 = (wx - 0.25).powi(2) + (wy + 0.12).powi(2);
                    let a = (-d2 / (2.0 * 0.02f64.powi(2))).exp();
                    (a, a, a)
                } else {
                    let a = 0.5 + 0.5 * (wx * 3.0).sin() * (wy * 2.0).cos();
                    let b = 0.5 + 0.5 * (wx * 5.0 + wy).cos();
                    (a, b, 0.3)
                };
                v[i] = fz_color::linear_to_srgb(r as f32);
                v[i + 1] = fz_color::linear_to_srgb(g as f32);
                v[i + 2] = fz_color::linear_to_srgb(b as f32);
                v[i + 3] = 255;
            }
        }
        v
    }

    fn keyframe(j: usize, z: f64, kw: u32, kh: u32, dot: bool, t: &Tables) -> Keyframe {
        Keyframe::new(j, z, kw, kh, world_rgba(z, kw, kh, dot), t)
    }

    #[test]
    fn frame_at_f0_equals_downsampled_keyframe() {
        let t = Tables::default();
        let (w, h) = (64, 36);
        let k0 = keyframe(0, 1.0, 2 * w, 2 * h, false, &t);
        let mut out = vec![0u8; (w * h * 4) as usize];
        compose(&k0, None, 0.0, w, h, &mut out, &t);
        let reference = fz_color::downsample_rgba8(&k0.levels[0].rgba, 2 * w, 2 * h, 2);
        let maxd = out
            .iter()
            .zip(&reference)
            .map(|(a, b)| (*a as i32 - *b as i32).abs())
            .max()
            .unwrap();
        assert!(maxd <= 1, "Abweichung {maxd}");
    }

    #[test]
    fn dot_stays_where_geometry_says() {
        let t = Tables::default();
        let (w, h) = (160, 90);
        let z0 = 2.0;
        let k0 = keyframe(0, z0, 2 * w, 2 * h, true, &t);
        let k1 = keyframe(1, z0 + 1.0, 2 * w, 2 * h, true, &t);
        for f in [0.0, 0.2, 0.5, 0.8, 0.99] {
            let mut out = vec![0u8; (w * h * 4) as usize];
            compose(&k0, Some(&k1), f, w, h, &mut out, &t);
            // Schwerpunkt der Helligkeit (linear)
            let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
            for y in 0..h {
                for x in 0..w {
                    let l = t.lin(out[((y * w + x) * 4) as usize]) as f64;
                    sx += l * x as f64;
                    sy += l * y as f64;
                    sw += l;
                }
            }
            let (cx, cy) = (sx / sw, sy / sw);
            let s = 4.0 / ((z0 + f).exp2() * h as f64);
            let ex = 0.25 / s + w as f64 / 2.0 - 0.5;
            let ey = h as f64 / 2.0 + 0.12 / s - 0.5;
            assert!(
                (cx - ex).abs() < 0.35 && (cy - ey).abs() < 0.35,
                "f={f}: ({cx:.2},{cy:.2}) statt ({ex:.2},{ey:.2})"
            );
        }
    }

    #[test]
    fn consecutive_frames_are_continuous_across_keyframes() {
        let t = Tables::default();
        let (w, h) = (96, 54);
        let ks: Vec<Keyframe> = (0..3)
            .map(|j| keyframe(j, j as f64, 2 * w, 2 * h, false, &t))
            .collect();
        let frame = |z: f64| {
            let j = (z.floor() as usize).min(2);
            let f = z - j as f64;
            let mut out = vec![0u8; (w * h * 4) as usize];
            compose(&ks[j], ks.get(j + 1), f, w, h, &mut out, &t);
            out
        };
        let diff = |a: &[u8], b: &[u8]| {
            a.iter()
                .zip(b)
                .map(|(x, y)| (*x as f64 - *y as f64).abs())
                .sum::<f64>()
                / a.len() as f64
        };
        let step = 0.02;
        // Innerhalb eines Abschnitts
        let within = diff(&frame(0.5), &frame(0.5 + step));
        // Über die Grenze von Schlüsselbild 0/1 auf 1/2
        let across = diff(&frame(1.0 - step / 2.0), &frame(1.0 + step / 2.0));
        assert!(within > 0.0);
        assert!(
            across < within * 2.0 + 0.5,
            "Sprung an der Grenze: {across} gegenüber {within}"
        );
        // Fast gleicher Zoom → fast gleiches Bild
        let tiny = diff(&frame(1.0 - 1e-6), &frame(1.0));
        assert!(tiny < 0.6, "{tiny}");
    }

    /// Ein mittiger Ausschnitt des äußeren Bilds (nur was das Videobild zeigt) ergibt bitgleich
    /// dasselbe Videobild wie das ganze Schlüsselbild.
    #[test]
    fn cropped_outer_keyframe_gives_identical_frames() {
        let t = Tables::default();
        for (w, h) in [(96u32, 54u32), (106, 60)] {
            let (kw, kh) = (2 * w, 2 * h);
            let full = world_rgba(1.0, kw, kh, false);
            let k0 = Keyframe::new(0, 1.0, kw, kh, full.clone(), &t);
            let k1 = keyframe(1, 2.0, kw, kh, false, &t);
            for f in [0.0, 0.1, 0.37, 0.5, 0.8, 0.999] {
                let [x0, y0, cw, ch] = outer_crop(kw, kh, w, h, f);
                assert!(x0 % 4 == 0 && y0 % 4 == 0 && x0 + cw <= kw && y0 + ch <= kh);
                if f > 0.3 {
                    assert!(cw < kw && ch < kh, "f={f}: kein Ausschnitt");
                }
                let mut crop = Vec::with_capacity((cw * ch * 4) as usize);
                for y in y0..y0 + ch {
                    let i = ((y * kw + x0) * 4) as usize;
                    crop.extend_from_slice(&full[i..i + (cw * 4) as usize]);
                }
                let kc = Keyframe::cropped(0, 1.0, (kw, kh), cw, ch, crop, &t);
                let mut a = vec![0u8; (w * h * 4) as usize];
                let mut b = a.clone();
                compose(&k0, Some(&k1), f, w, h, &mut a, &t);
                compose(&kc, Some(&k1), f, w, h, &mut b, &t);
                assert!(a == b, "{w}×{h}, f={f}: Ausschnitt weicht ab");
                compose(&k0, None, f, w, h, &mut a, &t);
                compose(&kc, None, f, w, h, &mut b, &t);
                assert!(a == b, "{w}×{h}, f={f}: Ausschnitt ohne inneres Bild weicht ab");
            }
        }
    }

    #[test]
    fn mip_levels_have_expected_sizes() {
        let t = Tables::default();
        let k = keyframe(0, 0.0, 128, 72, false, &t);
        assert_eq!(k.levels.len(), LEVELS);
        assert_eq!((k.levels[1].w, k.levels[1].h), (64, 36));
        assert_eq!((k.levels[2].w, k.levels[2].h), (32, 18));
        assert!(k.bytes() > 128 * 72 * 4);
        let s = Sampler::for_ratio(2.0);
        assert_eq!((s.level, s.mix), (1, 0.0));
        let s = Sampler::for_ratio(1.5);
        assert_eq!(s.level, 0);
        assert!((s.mix - 1.5f32.log2()).abs() < 1e-6);
        assert_eq!(Sampler::for_ratio(8.0).level, 2);
    }
}
