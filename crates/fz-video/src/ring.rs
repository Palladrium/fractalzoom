//! Ring-Schlüsselbilder (P5-4, Entwurf `docs/entwurf/v2-funktionen.md` §4.4; Umsetzung und Messung
//! in `docs/spec/engine.md` §18 und `docs/messungen/v2-video-qa.md`).
//!
//! **Idee.** Beim Zusammensetzen ([`crate::assemble`]) deckt Schlüsselbild `j + 1` die Mitte von
//! Schlüsselbild `j` ab (relative Halbgröße 0,5, deckend bis 0,45). Ist `j` das äußere Bild, sieht man
//! diese Mitte nie. Ist `j` aber selbst das *innere* Bild (Abschnitt `j − 1`), sieht man es ganz, auch
//! seine Mitte. Die Mitte einfach wegzulassen (Entwurf §4.4) geht deshalb nicht; sie muss anders
//! gefüllt werden.
//!
//! **Umsetzung.** Jedes Schlüsselbild außer dem Ziel rechnet
//! - den **Ring** außerhalb des Lochs `H₁` (relative Halbgröße ≈ 0,45 minus [`MARGIN`], Kanten auf
//!   4 Pixel ausgerichtet) und
//! - einen kleinen **Kern** `H_{L+1}` in der Mitte.
//!
//! Die **Zwischenringe** `H_m \ H_{m+1}` (`m = 1 … L`) kommen aus den Rohdaten des `m`-ten tieferen
//! Schlüsselbilds: Pixel `x` liegt dort bei `2^m·(x − M) + M` (Streckung um `2^m` um die Mitte `M`),
//! nach Wahl von `H_{m+1}` immer im *gerechneten* Ring jenes Bilds. Übernommen wird der Rohwert des
//! Pixels, dessen Mitte dem Punkt am nächsten liegt (um `2^−(m+1)` Pixel versetzt: ein echter
//! Abtastpunkt), mit Distanzschätzung in eigenen Pixeln (`de · 2^−m`) und den eigenen Iterationen
//! (Flucht erst danach → innen). Danach ist das Rohbild vollständig und wird wie bisher gefärbt.
//!
//! **Ersparnis:** `L = 1`: 13–15 % der Pixel, `L = 2`: 17–19 % (Videogröße 240p … 4K). `L = 2` hält ein
//! Rohbild mehr im Speicher und lässt die Videobilder ein Schlüsselbild länger warten.
//!
//! **Bitgleichheit:** Das äußere Bild wird nur außerhalb von 0,45 abgetastet; mit dem Rand von
//! [`MARGIN`] Pixeln (Mip-Filter, 3×3-Nachbarschaft der Färbung) liest es nur gerechnete Pixel mit
//! gerechneten Nachbarn. Videobilder sind daher außerhalb der sichtbaren Zwischenringe des inneren
//! Bilds bitgleich zu Videos ohne Ring (Test in `job.rs`).

use fz_core::types::{RawAux, RawImage, RawPixel, flags};

/// Abstand des Lochs zur deckenden Fläche des inneren Bilds (Schlüsselbildpixel): Mip-Stufe 1
/// (bilinear, ±2 Pixel der Stufe 0), Nachbarschaft der Färbung (1 Pixel), Reserve.
pub const MARGIN: u32 = 6;

/// Deckender Anteil des inneren Bilds (relative Halbgröße im äußeren Bild): `0,5 · (1 − 0,1)`.
const OPAQUE: f64 = 0.5 * (1.0 - crate::assemble::BLEND_MARGIN as f64);

/// Geometrie eines Ring-Schlüsselbilds `kw × kh` (Pixelgrenzen halboffen `[a, b)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub kw: u32,
    pub kh: u32,
    /// `H₁ ⊃ H₂ ⊃ … ⊃ H_{L+1}` als `[x0, x1, y0, y1]`. `H₁` ist das Loch, `H_{L+1}` der Kern.
    pub rects: Vec<[u32; 4]>,
}

/// Eine Achse: Loch `[lo, hi)` und die geschachtelten Grenzen für `m = 1 … L`.
fn axis(k: u32, levels: u32) -> Option<Vec<(u32, u32)>> {
    let half = k as f64 / 2.0;
    let reach = OPAQUE * half - MARGIN as f64;
    if reach < 8.0 {
        return None;
    }
    let lo = ((half - reach).ceil() as u32).next_multiple_of(4);
    let hi = ((half + reach).floor() as u32) / 4 * 4;
    if hi <= lo + 8 {
        return None;
    }
    let m = (k / 2) as i64;
    let mut out = vec![(lo, hi)];
    for l in 1..=levels {
        let s = 1i64 << l;
        // Alle Quellen (Block aus `2^l` Pixeln) links von `lo` bzw. rechts ab `hi`:
        // c0 = ⌊(lo − M)/2^l⌋ + M, c1 = ⌈(hi − M)/2^l⌉ + M
        let c0 = (lo as i64 - m).div_euclid(s) + m;
        let c1 = -((m - hi as i64).div_euclid(s)) + m;
        let (p0, p1) = *out.last().expect("Grenze");
        if !(c0 > p0 as i64 && c1 < p1 as i64 && c0 < c1) {
            return None;
        }
        out.push((c0 as u32, c1 as u32));
    }
    Some(out)
}

impl Ring {
    /// Ringgeometrie für ein Schlüsselbild `kw × kh` (gerade) mit `levels` Zwischenringen (1 oder 2).
    /// `last_complete`: Die tiefste Quelle (`levels` Schlüsselbilder tiefer) ist ganz gerechnet (das
    /// Ziel); dann füllt sie auch den Kern, der Kern ist leer. `None`, wenn das Bild zu klein ist.
    pub fn new(kw: u32, kh: u32, levels: u32, last_complete: bool) -> Option<Ring> {
        if kw < 64 || kh < 36 || !kw.is_multiple_of(2) || !kh.is_multiple_of(2) || levels == 0 {
            return None;
        }
        let xs = axis(kw, levels)?;
        let ys = axis(kh, levels)?;
        let mut rects: Vec<[u32; 4]> = xs
            .iter()
            .zip(&ys)
            .map(|(&(x0, x1), &(y0, y1))| [x0, x1, y0, y1])
            .collect();
        if last_complete {
            let (mx, my) = (kw / 2, kh / 2);
            *rects.last_mut().expect("Kern") = [mx, mx, my, my];
        }
        Some(Ring { kw, kh, rects })
    }

    /// Zahl der Zwischenringe `L` (so viele tiefere Schlüsselbilder braucht das Füllen).
    pub fn levels(&self) -> usize {
        self.rects.len() - 1
    }

    /// Rechenrechtecke `[x, y, w, h]`: Ring (oben, unten, links, rechts) und Kern.
    pub fn compute_rects(&self) -> Vec<[u32; 4]> {
        let [x0, x1, y0, y1] = self.rects[0];
        let [cx0, cx1, cy0, cy1] = *self.rects.last().expect("Kern");
        let (kw, kh) = (self.kw, self.kh);
        vec![
            [0, 0, kw, y0],
            [0, y1, kw, kh - y1],
            [0, y0, x0, y1 - y0],
            [x1, y0, kw - x1, y1 - y0],
            [cx0, cy0, cx1 - cx0, cy1 - cy0],
        ]
    }

    /// Anteil der gerechneten Pixel.
    pub fn computed_fraction(&self) -> f64 {
        let area = |r: &[u32; 4]| (r[1] - r[0]) as f64 * (r[3] - r[2]) as f64;
        let hole = area(&self.rects[0]);
        let core = area(self.rects.last().expect("Kern"));
        1.0 - (hole - core) / (self.kw as f64 * self.kh as f64)
    }

    /// Zwischenring `m ≥ 1` von `(x, y)` (aus dem `m`-ten tieferen Schlüsselbild gefüllt) oder `None`
    /// (gerechnet: Ring oder Kern).
    #[inline]
    pub fn level_of(&self, x: u32, y: u32) -> Option<usize> {
        let inside = |r: &[u32; 4]| x >= r[0] && x < r[1] && y >= r[2] && y < r[3];
        if !inside(&self.rects[0]) {
            return None;
        }
        (1..self.rects.len()).find(|&m| !inside(&self.rects[m]))
    }

    /// Quellpixel im `m`-ten tieferen Schlüsselbild (gleiche Größe) für `(x, y)`: das Pixel, dessen
    /// Mitte dem Punkt der Ebene am nächsten liegt (oben links der mittleren vier im `2^m`-Block).
    #[inline]
    pub fn source(&self, x: u32, y: u32, m: usize) -> (u32, u32) {
        let s = 1i64 << m;
        let f = |v: u32, k: u32| -> u32 {
            let c = (k / 2) as i64;
            (s * (v as i64 - c) + c + s / 2 - 1) as u32
        };
        (f(x, self.kw), f(y, self.kh))
    }
}

/// Rohwert aus dem `m`-ten tieferen Schlüsselbild als Wert dieses Schlüsselbilds (`max_iter` = eigene
/// Iterationen): Distanz in eigenen Pixeln (`· 2^−m`), Flucht erst nach `max_iter` → innen.
#[inline]
fn adopt(p: RawPixel, m: usize, max_iter: u64) -> RawPixel {
    if p.flags & flags::PENDING != 0 {
        return p;
    }
    let mut q = p;
    if q.flags & (flags::ESCAPED | flags::CONVERGED) != 0
        && q.flags & flags::LYAPUNOV == 0
        && q.n as u64 >= max_iter
    {
        return RawPixel {
            n: max_iter.min(u32::MAX as u64) as u32,
            frac: 0.0,
            de: 0.0,
            flags: flags::INTERIOR,
        };
    }
    if q.flags & flags::DE_VALID != 0 && q.flags & flags::LYAPUNOV == 0 {
        q.de *= (-(m as f32)).exp2();
    }
    q
}

/// Füllt den Zwischenring `m` von `dst` (Schlüsselbild `j`, `max_iter` Iterationen) aus `src`
/// (Schlüsselbild `j + m`, gelesen werden nur dessen gerechnete Pixel). Rückgabe: Zahl der
/// Quellpixel, die nicht gerechnet waren (0 erwartet; sie bleiben `PENDING`).
pub fn fill_level(ring: &Ring, m: usize, dst: &mut RawImage, src: &RawImage, max_iter: u64) -> usize {
    assert_eq!((dst.width, dst.height), (ring.kw, ring.kh));
    assert_eq!((src.width, src.height), (ring.kw, ring.kh));
    let [x0, x1, y0, y1] = ring.rects[m - 1];
    let w = ring.kw as usize;
    let mut missing = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if ring.level_of(x, y) != Some(m) {
                continue;
            }
            let (sx, sy) = ring.source(x, y, m);
            let p = src.pixels[sy as usize * w + sx as usize];
            if p.flags & flags::PENDING != 0 {
                missing += 1;
            }
            dst.pixels[y as usize * w + x as usize] = adopt(p, m, max_iter);
        }
    }
    missing
}

/// Füllt den Zusatzkanal (Stripe) des Zwischenrings `m` wie [`fill_level`] die Rohwerte: `dst_aux`
/// gehört zu `dst` (schon gefüllt), `src_aux` zu Schlüsselbild `j + m`. Pixel, die beim Übernehmen
/// innen wurden (Flucht erst nach den eigenen Iterationen), bekommen den Wert innen liegender Pixel (0).
pub fn fill_level_aux(ring: &Ring, m: usize, dst: &RawImage, dst_aux: &mut [RawAux], src_aux: &[RawAux]) {
    let w = ring.kw as usize;
    let n = w * ring.kh as usize;
    if dst_aux.len() != n || src_aux.len() != n || dst.pixels.len() != n {
        return;
    }
    let [x0, x1, y0, y1] = ring.rects[m - 1];
    for y in y0..y1 {
        for x in x0..x1 {
            if ring.level_of(x, y) != Some(m) {
                continue;
            }
            let (sx, sy) = ring.source(x, y, m);
            let i = y as usize * w + x as usize;
            dst_aux[i] = if dst.pixels[i].flags & flags::INTERIOR != 0 {
                RawAux::default()
            } else {
                src_aux[sy as usize * w + sx as usize]
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_for_all_video_sizes() {
        for levels in [1, 2] {
            for (w, h) in [(426, 240), (854, 480), (1280, 720), (1920, 1080), (3840, 2160), (96, 56)] {
                let (kw, kh) = (2 * w, 2 * h);
                let r = Ring::new(kw, kh, levels, false).expect("Ring");
                assert_eq!(r.levels(), levels as usize);
                let [x0, x1, y0, y1] = r.rects[0];
                // Loch auf 4 ausgerichtet, mit Rand innerhalb der deckenden Fläche des inneren Bilds
                assert!(x0 % 4 == 0 && x1 % 4 == 0 && y0 % 4 == 0 && y1 % 4 == 0);
                let reach_x = OPAQUE * kw as f64 / 2.0 - MARGIN as f64;
                let reach_y = OPAQUE * kh as f64 / 2.0 - MARGIN as f64;
                assert!(kw as f64 / 2.0 - x0 as f64 <= reach_x && x1 as f64 - kw as f64 / 2.0 <= reach_x);
                assert!(kh as f64 / 2.0 - y0 as f64 <= reach_y && y1 as f64 - kh as f64 / 2.0 <= reach_y);
                // Jede Quelle eines Zwischenring-Pixels (ganzer 2^m-Block) liegt im gerechneten Ring des
                // m-ten tieferen Bilds (außerhalb seines Lochs, innerhalb des Bilds)
                for y in y0..y1 {
                    for x in x0..x1 {
                        let Some(m) = r.level_of(x, y) else { continue };
                        let s = 1u32 << m;
                        let bx = s * x + kw / 2 - s * (kw / 2);
                        let by = s * y + kh / 2 - s * (kh / 2);
                        let (sx, sy) = r.source(x, y, m);
                        assert!(sx >= bx && sx < bx + s && sy >= by && sy < by + s);
                        for (qx, qy) in [(bx, by), (bx + s - 1, by), (bx, by + s - 1), (bx + s - 1, by + s - 1)] {
                            assert!(qx < kw && qy < kh);
                            let in_hole = qx >= x0 && qx < x1 && qy >= y0 && qy < y1;
                            assert!(!in_hole, "{w}×{h}, L={levels}: ({x},{y}) m={m} → ({qx},{qy}) im Loch");
                        }
                    }
                }
                // Gerechnete Rechtecke überdecken genau Ring + Kern
                let area: u64 = r.compute_rects().iter().map(|q| q[2] as u64 * q[3] as u64).sum();
                let expect = (r.computed_fraction() * kw as f64 * kh as f64).round() as u64;
                assert_eq!(area, expect);
                let saved = 1.0 - r.computed_fraction();
                assert!(saved > 0.05 && saved < 0.2, "{w}×{h}: {saved}");
                if w >= 426 {
                    let min = if levels == 1 { 0.13 } else { 0.16 };
                    assert!(saved > min, "{w}×{h}, L={levels}: {saved}");
                }
            }
        }
        assert!(Ring::new(40, 30, 1, false).is_none());
    }

    #[test]
    fn source_is_nearest_sample_of_the_same_point() {
        let r = Ring::new(852, 480, 2, false).unwrap();
        // Punkt der Pixelmitte x + ½ (relativ zur Bildmitte M) → im m-ten Bild 2^m·(x + ½ − M) + M;
        // die Mitte des Quellpixels liegt ½ Pixel davor (2^−(m+1) Pixel des eigenen Bilds)
        for m in [1usize, 2] {
            // ein Pixel im Zwischenring m
            let (x, y) = (0..852u32)
                .flat_map(|x| (0..480u32).map(move |y| (x, y)))
                .find(|&(x, y)| r.level_of(x, y) == Some(m))
                .expect("Zwischenring");
            let (sx, sy) = r.source(x, y, m);
            let s = (1u32 << m) as f64;
            let px = s * (x as f64 + 0.5 - 426.0) + 426.0;
            let py = s * (y as f64 + 0.5 - 240.0) + 240.0;
            assert_eq!(sx as f64 + 0.5, px - 0.5);
            assert_eq!(sy as f64 + 0.5, py - 0.5);
        }
    }

    #[test]
    fn fill_scales_distance_and_respects_iterations() {
        let r = Ring::new(256, 144, 2, false).unwrap();
        let mut src = RawImage::new(256, 144);
        for (i, p) in src.pixels.iter_mut().enumerate() {
            *p = RawPixel {
                n: 100 + (i % 7) as u32 * 100,
                frac: 0.5,
                de: 2.0,
                flags: flags::ESCAPED | flags::DE_VALID,
            };
        }
        let mut dst = RawImage::new(256, 144);
        for p in &mut dst.pixels {
            p.flags = flags::PENDING;
        }
        assert_eq!(fill_level(&r, 1, &mut dst, &src, 450), 0);
        assert_eq!(fill_level(&r, 2, &mut dst, &src, 450), 0);
        let mut filled = [0; 3];
        for y in 0..144 {
            for x in 0..256 {
                let p = dst.get(x, y);
                match r.level_of(x, y) {
                    Some(m) => {
                        filled[m] += 1;
                        if p.flags & flags::INTERIOR != 0 {
                            assert_eq!(p.n, 450);
                        } else {
                            assert!(p.n < 450);
                            assert_eq!(p.de, 2.0 / (1 << m) as f32);
                        }
                    }
                    None => assert_eq!(p.flags, flags::PENDING),
                }
            }
        }
        assert!(filled[1] > 0 && filled[2] > 0);
        // Zusatzkanal (Stripe): dieselben Quellpixel, innen gewordene Pixel 0, Rest unverändert
        let src_aux: Vec<RawAux> = (0..256 * 144).map(|i| RawAux { stripe: 0.25 + (i % 5) as f32 * 0.1, extra: 0.0 }).collect();
        let mut aux = vec![RawAux { stripe: 9.0, extra: 0.0 }; 256 * 144];
        fill_level_aux(&r, 1, &dst, &mut aux, &src_aux);
        fill_level_aux(&r, 2, &dst, &mut aux, &src_aux);
        for y in 0..144 {
            for x in 0..256 {
                let a = aux[(y * 256 + x) as usize].stripe;
                match r.level_of(x, y) {
                    Some(m) if dst.get(x, y).flags & flags::INTERIOR != 0 => {
                        let _ = m;
                        assert_eq!(a, 0.0);
                    }
                    Some(m) => {
                        let (sx, sy) = r.source(x, y, m);
                        assert_eq!(a, src_aux[(sy * 256 + sx) as usize].stripe);
                    }
                    None => assert_eq!(a, 9.0),
                }
            }
        }
    }
}
