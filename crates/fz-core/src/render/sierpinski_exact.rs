//! Sierpiński-Dreieck exakt in jeder Tiefe (P4-C3, Klasse K8): Bitalgorithmus ohne Referenz.
//!
//! Herleitung: `docs/herleitung/k6k8-zwei-register-stueckweise.md` §5 (Plan
//! `tiefzoom-alle-formeln.md` §4.7).
//!
//! Die Abbildung der Spezifikation (`formeln.md` §3) ist `x' = 2x − a`, `y' = 2y − b` mit
//! `(a, b) ∈ {(0, 1), (1, 0), (0, 0)}` (Verdoppeln und Abziehen von 1). Schreibt man
//! `x = I + 0.b₁b₂b₃…` (`I = ⌊x⌋`, Binärziffern des Bruchteils), dann ist nach n Schritten
//! `x_n = I_n + 0.b_{n+1}b_{n+2}…` mit `I_{n+1} = 2I_n + b_{n+1} − a_n`: Der Bruchteil ist nur das
//! Ziffernfenster ab Stelle n + 1, der ganzzahlige Teil bleibt klein (Flucht bei `|z|² > 127`).
//! Die Zweigwahl `y_n > ½` ist `I^y_n ≥ 1` oder (`I^y_n = 0`, `b^y_{n+1} = 1` und danach noch eine 1),
//! genauso `x_n > ½`. Jeder Schritt kostet also O(1) auf den Ziffern des exakten Pixelpunkts
//! (Mitte im Festkomma + Versatz), ohne Rundung. Der Fluchttest rechnet `x_n² + y_n²` in f64 aus
//! `I_n` und dem 64-Bit-Fenster der folgenden Ziffern; bei Eingaben aus f64 (flacher Zoom) sind diese
//! Werte exakt, das Ergebnis ist dann **bitgleich** zur f64-Iteration der Spezifikation.
//!
//! Ehrlich: Das Bild ist exakt selbstähnlich; jede Verdopplung zeigt dasselbe Muster mit um 1
//! verschobenen Iterationszahlen (Plan §4.7).

// `!(a <= b)` ist Absicht: NaN gilt als entkommen (wie die Spezifikation).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use dashu_int::{IBig, UBig};
use rayon::prelude::*;

use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::location::{Location, f64_scaled_to_fixed};
use crate::render::{TileStats, interior_px, sat_u32};
use crate::types::{RawImage, RawPixel, flags};

/// Eine Koordinate als ganzzahliger Teil und Ziffernfolge des Bruchteils.
struct Digits {
    /// `⌊v⌋` (falls riesig: gesättigt, dann entkommt der Punkt sofort)
    int: i64,
    /// Bruchteil `v − ⌊v⌋ ∈ [0, 1)` als Wörter (little endian) mit `bits` Nachkommabits.
    words: Vec<u64>,
    bits: u64,
    /// Stelle der letzten 1 (1-basiert hinter dem Komma), 0 = Bruchteil 0.
    last: u64,
}

impl Digits {
    fn new(v: &IBig, bits: u32) -> Digits {
        let one = IBig::ONE << bits as usize;
        // ⌊v / 2^bits⌋ (abrunden auch für negative v)
        let int = if *v >= IBig::ZERO { v >> bits as usize } else { -((-v + &one - IBig::ONE) >> bits as usize) };
        let fr = v - (&int << bits as usize);
        let fr: UBig = fr.try_into().unwrap_or(UBig::ZERO);
        let int = i64::try_from(&int).unwrap_or(if *v >= IBig::ZERO { i64::MAX / 4 } else { i64::MIN / 4 });
        let mut words: Vec<u64> = fr.as_words().to_vec();
        let nw = (bits as usize).div_ceil(64);
        words.resize(nw.max(1), 0);
        let tz = words.iter().enumerate().find(|(_, w)| **w != 0).map(|(i, w)| i as u64 * 64 + w.trailing_zeros() as u64);
        let last = tz.map_or(0, |t| bits as u64 - t);
        Digits { int, words, bits: bits as u64, last }
    }

    /// Ziffer an Stelle `k ≥ 1` hinter dem Komma.
    #[inline(always)]
    fn bit(&self, k: u64) -> u64 {
        if k == 0 || k > self.bits {
            return 0;
        }
        let p = self.bits - k;
        (self.words[(p / 64) as usize] >> (p % 64)) & 1
    }

    /// 64 Ziffern ab Stelle `k + 1` als Zahl in [0, 1) (f64, gerundet).
    #[inline]
    fn window(&self, k: u64) -> f64 {
        // Stellen k+1 … k+64 → Bits 63 … 0
        let top = self.bits as i64 - k as i64 - 1; // Bitindex (vom LSB) der Stelle k + 1
        if top < 0 {
            return 0.0;
        }
        let read = |i: i64| -> u64 {
            if i < 0 {
                return 0;
            }
            let w = (i / 64) as usize;
            let b = (i % 64) as u32;
            let lo = self.words[w] >> b;
            if b == 0 || w + 1 >= self.words.len() { lo } else { lo | (self.words[w + 1] << (64 - b)) }
        };
        // Wort, dessen höchstes Bit die Stelle k + 1 ist: Bits top-63 … top
        let lo = top - 63;
        let u = if lo >= 0 { read(lo) } else { read(0) << (-lo) as u32 };
        u as f64 * (1.0 / 18446744073709551616.0)
    }

    /// Wert bei Stelle n als f64: `I + 0.b_{n+1}…`
    #[inline]
    fn value(&self, int: i64, n: u64) -> f64 {
        int as f64 + self.window(n)
    }

    /// `v_n > ½` mit ganzzahligem Teil `int` nach n Schritten.
    #[inline(always)]
    fn gt_half(&self, int: i64, n: u64) -> bool {
        int >= 1 || (int == 0 && self.bit(n + 1) == 1 && self.last > n + 1)
    }
}

/// Exaktes Ergebnis für den Punkt `(re, im)` (Festkomma mit `bits` Nachkommabits).
pub fn sierpinski_exact(re: &IBig, im: &IBig, bits: u32, max_iter: u64) -> (RawPixel, u64) {
    let x = Digits::new(re, bits);
    let y = Digits::new(im, bits);
    let (mut ix, mut iy) = (x.int, y.int);
    let mut n = 0u64;
    loop {
        // Fluchttest |z|² > 127 (nur, wenn er überhaupt greifen kann)
        let bx = (ix.unsigned_abs()).max((ix + 1).unsigned_abs()) as f64;
        let by = (iy.unsigned_abs()).max((iy + 1).unsigned_abs()) as f64;
        if bx * bx + by * by > 127.0 {
            let xv = x.value(ix, n);
            let yv = y.value(iy, n);
            let norm = xv * xv + yv * yv;
            if !(norm <= 127.0) {
                return (RawPixel { n: sat_u32(n), frac: 0.0, de: 0.0, flags: flags::ESCAPED }, n);
            }
        }
        if n >= max_iter {
            return (interior_px(max_iter), n);
        }
        let (a, b) = if y.gt_half(iy, n) {
            (0, 1)
        } else if x.gt_half(ix, n) {
            (1, 0)
        } else {
            (0, 0)
        };
        ix = 2 * ix + x.bit(n + 1) as i64 - a;
        iy = 2 * iy + y.bit(n + 1) as i64 - b;
        n += 1;
    }
}

/// Kontext für ein Bild (exakte Pixelpunkte: Mitte im Festkomma + Versatz).
pub struct SierpinskiContext {
    loc: Location,
    width: u32,
    height: u32,
    /// Nachkommabits der Pixelpunkte (Vielfaches von 64, genug für den Versatz).
    bits: u32,
}

impl SierpinskiContext {
    pub fn new(frame: &FrameSpec) -> SierpinskiContext {
        let loc = frame.location.clone();
        let s = loc.spacing(frame.height).log2_abs();
        let bits = (((-s).ceil().max(0.0) as u32 + 128).max(loc.frac_bits + 64)).div_ceil(64) * 64;
        SierpinskiContext { loc, width: frame.width, height: frame.height, bits }
    }

    /// Exakter Punkt unter Pixel `(x, y)` (wie die Grundwahrheit der Validierung).
    pub fn point(&self, x: u32, y: u32) -> (IBig, IBig) {
        let loc = &self.loc;
        let off = loc.pixel_offset(x as f64, y as f64, self.width, self.height);
        let sh = (self.bits - loc.frac_bits) as usize;
        (
            (&loc.center_re << sh) + f64_scaled_to_fixed(off.re, off.exp, self.bits),
            (&loc.center_im << sh) + f64_scaled_to_fixed(off.im, off.exp, self.bits),
        )
    }

    pub fn pixel(&self, x: u32, y: u32) -> RawPixel {
        let (re, im) = self.point(x, y);
        sierpinski_exact(&re, &im, self.bits, self.loc.max_iter).0
    }

    pub fn number_label(&self) -> &'static str {
        fz_i18n::tr("exakt (Bits)")
    }
}

/// Rechnet eine Kachel (Zeilen parallel).
pub fn sierpinski_tile(ctx: &SierpinskiContext, tile: &Tile, cancel: &AtomicBool, progress: Progress<'_>) -> Result<(RawImage, TileStats), Cancelled> {
    let t0 = Instant::now();
    let (ow, oh) = (tile.out_width(), tile.out_height());
    let done = AtomicU64::new(0);
    let rows: Vec<(Vec<RawPixel>, TileStats)> = (0..oh)
        .into_par_iter()
        .map(|j| {
            let mut st = TileStats::default();
            let mut row = Vec::with_capacity(ow as usize);
            for i in 0..ow {
                if is_cancelled(cancel) {
                    break;
                }
                let (x, y) = tile.frame_pixel(i, j);
                let (re, im) = ctx.point(x, y);
                let (px, steps) = sierpinski_exact(&re, &im, ctx.bits, ctx.loc.max_iter);
                st.pixels += 1;
                st.steps += steps;
                st.iterations += px.n as u64;
                if px.flags & flags::INTERIOR != 0 {
                    st.interior += 1;
                }
                row.push(px);
            }
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress(d as f32 / oh.max(1) as f32);
            (row, st)
        })
        .collect();
    if is_cancelled(cancel) {
        return Err(Cancelled);
    }
    let mut img = RawImage { width: ow, height: oh, pixels: Vec::with_capacity((ow * oh) as usize) };
    let mut stats = TileStats::default();
    for (row, st) in rows {
        img.pixels.extend(row);
        stats.add(&st);
    }
    stats.seconds = t0.elapsed().as_secs_f64();
    Ok((img, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// f64-Iteration der Spezifikation (`formeln.md` §3).
    fn spec(px: f64, py: f64, max_iter: u64) -> RawPixel {
        let (mut x, mut y) = (px, py);
        let mut n = 0u64;
        loop {
            if !(x * x + y * y <= 127.0) {
                return RawPixel { n: n as u32, frac: 0.0, de: 0.0, flags: flags::ESCAPED };
            }
            if n >= max_iter {
                return interior_px(max_iter);
            }
            if y > 0.5 {
                x *= 2.0;
                y = 2.0 * y - 1.0;
            } else if x > 0.5 {
                x = 2.0 * x - 1.0;
                y *= 2.0;
            } else {
                x *= 2.0;
                y *= 2.0;
            }
            n += 1;
        }
    }

    fn fx(v: f64, bits: u32) -> IBig {
        f64_scaled_to_fixed(v, 0, bits)
    }

    /// Bitgleich zur f64-Spezifikation für f64-Eingaben (Zufallspunkte, Dyadische, Ränder).
    #[test]
    fn matches_f64_spec() {
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut rnd = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut pts: Vec<(f64, f64)> = (0..20000).map(|_| (rnd() * 3.0 - 1.0, rnd() * 3.0 - 1.0)).collect();
        for &(a, b) in &[(0.5, 0.5), (0.5, 0.25), (0.375, 0.25), (1.0, 0.0), (0.0, 1.0), (0.75, 0.125), (-0.25, 0.5), (0.5, -1e-300), (11.0, 2.0)] {
            pts.push((a, b));
        }
        for (a, b) in pts {
            for mi in [60u64, 200] {
                let want = spec(a, b, mi);
                let (got, _) = sierpinski_exact(&fx(a, 1216), &fx(b, 1216), 1216, mi);
                assert_eq!((got.n, got.flags), (want.n, want.flags), "({a}, {b}) max {mi}");
            }
        }
    }

    /// Gegen exakte Festkomma-Iteration bei 2^-3400 (≈ 10⁻¹⁰²³).
    #[test]
    fn matches_fixed_point_iteration_deep() {
        let bits = 3520u32;
        let one = IBig::ONE << bits as usize;
        let half = IBig::ONE << (bits as usize - 1);
        let exact = |x0: &IBig, y0: &IBig, max_iter: u64| -> RawPixel {
            let (mut x, mut y) = (x0.clone(), y0.clone());
            let lim = IBig::from(127) << (2 * bits as usize);
            for n in 0..=max_iter {
                if &x * &x + &y * &y > lim {
                    return RawPixel { n: n as u32, frac: 0.0, de: 0.0, flags: flags::ESCAPED };
                }
                if n == max_iter {
                    break;
                }
                if y > half {
                    x = &x << 1usize;
                    y = (&y << 1usize) - &one;
                } else if x > half {
                    x = (&x << 1usize) - &one;
                    y = &y << 1usize;
                } else {
                    x = &x << 1usize;
                    y = &y << 1usize;
                }
            }
            interior_px(max_iter)
        };
        // Punkte im Dreieck: x AND y = 0 bis Stelle ≈ 3400, dann Störungen
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..24 {
            let (mut x, mut y) = (IBig::ZERO, IBig::ZERO);
            for k in 1..3400usize {
                let r = next() % 3;
                if r == 0 {
                    x += IBig::ONE << (bits as usize - k);
                } else if r == 1 {
                    y += IBig::ONE << (bits as usize - k);
                }
            }
            let tail = IBig::from(next() >> 4) << 20usize;
            let x = &x + &tail;
            let y = &y + (IBig::from(next() >> 5) << 30usize);
            let want = exact(&x, &y, 4000);
            let (got, _) = sierpinski_exact(&x, &y, bits, 4000);
            assert_eq!((got.n, got.flags), (want.n, want.flags));
        }
        let _ = fx(0.0, 64);
    }
}
