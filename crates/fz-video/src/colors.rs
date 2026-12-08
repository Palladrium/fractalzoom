//! Ruhige Farben: **eine** Abbildung Rohwert → Farbe für alle Schlüsselbilder des Videos.
//!
//! Die Färbung einzelner Bilder (`fz_color::colorize`) passt `n_min` und das Histogramm an jedes Bild an.
//! Im Video würde das flackern, weil jedes Schlüsselbild anders gefärbt wäre. Deshalb wird vorab eine
//! kleine Vorschau aller Schlüsselbilder gerechnet und daraus eine gemeinsame Färbung gebaut:
//!
//! - [`ColorMode::AsView`]: genau die Regeln aus `docs/spec/faerbung.md` (`fz_color::color_pixel`), aber mit
//!   **einer** [`ImageColorStats`] aus allen Vorschaubildern (festes `n_min`, gemeinsames Histogramm).
//! - [`ColorMode::Uniform`] (Standard): Entkommene Pixel werden über die gemeinsame Verteilung aller
//!   Vorschaubilder abgebildet (feine Quantil-Tabelle statt 4096 Klassen, damit auch sehr tiefe Zooms
//!   genug Auflösung haben). Die Dichte wird so gewählt, dass ein typisches Videobild etwa so viele
//!   Farbwechsel zeigt wie die aktuelle Ansicht. Ergebnis: ruhige **und** farbige Bilder in jeder Tiefe.
//!
//! Alles andere (Verlauf, Phase, Innenfarbe, Kanten, Newton-Schattierung, Lyapunov und die Effekte der
//! Färbung V2: Relief, Farbglättung, Bänder, Iterationsregeln, Leuchten, Nachbearbeitung) folgt
//! `fz_color` (`color_at_mapped` mit der 3×3-Nachbarschaft des Schlüsselbilds). Ist der
//! Iterationsmodus der Färbung an (`cycle.enabled`), entfällt die gemeinsame Verteilung: Er ist
//! schon von sich aus über alle Tiefen gleich (Farbe hängt nur von der Iterationszahl ab).
//!
//! **Farbanimation** (`colorize_offset`): dieselbe Abbildung mit anderer Phase `offset`.

use fz_color::{ColorTables, Coloring, ImageColorStats, color_at_mapped, transfer_t, value_v};
use fz_core::types::{RawAux, RawImage, RawPixel, flags};
use rayon::prelude::*;

/// Wie die Farben über das Video verteilt werden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorMode {
    /// Gleichmäßig über die ganze Fahrt, so farbig wie die aktuelle Ansicht (empfohlen).
    #[default]
    Uniform,
    /// Übertragung der Ansicht mit festem `n_min` für das ganze Video (tiefe Stellen können eintönig werden).
    AsView,
}

impl ColorMode {
    pub fn name_de(self) -> &'static str {
        match self {
            ColorMode::Uniform => "Gleichmäßig",
            ColorMode::AsView => "Wie in der Ansicht",
        }
    }
}

/// Hängt die Färbung vom Pixelmaßstab ab (Kantenbetonung, Leuchten, Relief mit Ausgleich < 1)? Dann
/// färbt das Video jedes Videobild im richtigen Maßstab (`VideoSettings::calm_effects`).
pub fn scale_dependent(c: &Coloring) -> bool {
    let k = c.tables().k;
    let glow = k.opts & fz_color::shade::OPT_GLOW != 0;
    let relief = k.opts & fz_color::shade::OPT_RELIEF != 0 && c.relief.balance < 1.0;
    c.edge_width > 0.0 || glow || relief
}

/// Höchstzahl der Quantilpunkte der gemeinsamen Verteilung.
const QUANTILES: usize = 65_536;
/// Höchstzahl der Stichproben für die Verteilung (gleichmäßig ausgedünnt).
const MAX_SAMPLES: usize = 4_000_000;

/// Monotone Abbildung `v → [0, 1]` (empirische Verteilungsfunktion, stückweise linear).
#[derive(Clone, Debug)]
struct QuantileMap {
    q: Vec<f64>,
}

impl QuantileMap {
    fn from_samples(mut v: Vec<f64>) -> Option<QuantileMap> {
        v.retain(|x| x.is_finite());
        if v.len() < 2 {
            return None;
        }
        v.sort_unstable_by(|a, b| a.total_cmp(b));
        let n = v.len().min(QUANTILES);
        let m = v.len() - 1;
        let q: Vec<f64> = (0..n).map(|k| v[(k * m) / (n - 1)]).collect();
        if q[n - 1] <= q[0] {
            return None;
        }
        Some(QuantileMap { q })
    }

    #[inline]
    fn t(&self, v: f64) -> f64 {
        self.t_and_slope(v).0
    }

    /// `t(v)` und die Steigung `dt/dv` im Abschnitt von `v` (für die Farbglättung).
    #[inline]
    fn t_and_slope(&self, v: f64) -> (f64, f64) {
        let q = &self.q;
        let n = q.len();
        let step = 1.0 / (n - 1) as f64;
        if v <= q[0] {
            return (0.0, 0.0);
        }
        if v >= q[n - 1] {
            return (1.0, 0.0);
        }
        let i = q.partition_point(|&x| x <= v).clamp(1, n - 1);
        let (a, b) = (q[i - 1], q[i]);
        let (frac, slope) = if b > a {
            ((v - a) / (b - a), step / (b - a))
        } else {
            (0.0, 0.0)
        };
        ((i - 1) as f64 * step + frac * step, slope)
    }
}

/// Entkommenes Pixel mit normaler Färbung (nicht Lyapunov, nicht konvergent, berechnet)?
#[inline]
fn plain_escaped(p: &RawPixel) -> bool {
    p.flags & flags::ESCAPED != 0
        && p.flags & (flags::PENDING | flags::LYAPUNOV | flags::CONVERGED) == 0
}

/// `v` in doppelter Genauigkeit (tiefe Zooms: große `n`, feine Bruchteile).
#[inline]
fn v64(p: &RawPixel, n_min: u32) -> f64 {
    (p.n.saturating_sub(n_min) as f64 + p.frac as f64).max(0.0)
}

/// Quantil `p ∈ [0,1]` einer (unsortierten) Liste.
fn quantile(v: &mut [f64], p: f64) -> f64 {
    v.sort_unstable_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// Die gemeinsame Färbung eines Videos.
#[derive(Clone, Debug)]
pub struct VideoColors {
    /// Färbung, wie übergeben (Größen in Videopixeln).
    base: Coloring,
    /// Färbung, auf den Pixelmaßstab der Schlüsselbilder umgerechnet.
    coloring: Coloring,
    tables: ColorTables,
    /// Gemeinsame Statistik aller Vorschaubilder (fz-color-Semantik).
    stats: ImageColorStats,
    mode: ColorMode,
    map: Option<QuantileMap>,
    /// Farbwechsel je Einheit der gemeinsamen Verteilung (nur `Uniform`).
    scale: f64,
}

impl VideoColors {
    /// Baut die Färbung aus den Vorschaubildern aller Schlüsselbilder (Reihenfolge: flach → tief, das letzte
    /// ist das Ziel). `edge_scale`: Schlüsselbild-Auflösung / Ausgabe (Kantenbreite gilt in Videopixeln).
    pub fn new(
        previews: &[RawImage],
        coloring: &Coloring,
        mode: ColorMode,
        edge_scale: f32,
    ) -> VideoColors {
        // Kantenbreite, Leuchtweite, Reliefhöhe gelten in Videopixeln
        let base = coloring.clone();
        let coloring = coloring.scaled_for_pixels(edge_scale.max(1.0));
        let tables = coloring.tables();
        // Gemeinsame Statistik: alle Vorschaupixel als ein Bild
        let total: usize = previews.iter().map(|r| r.pixels.len()).sum();
        let mut all = RawImage {
            width: total.max(1) as u32,
            height: 1,
            pixels: Vec::with_capacity(total),
        };
        for r in previews {
            all.pixels.extend_from_slice(&r.pixels);
        }
        if all.pixels.is_empty() {
            all.pixels.push(RawPixel::default());
        }
        let stats = ImageColorStats::from_raw(&all);
        drop(all);
        let mut vc = VideoColors {
            base,
            coloring,
            tables,
            stats,
            mode,
            map: None,
            scale: 1.0,
        };
        // Iterationsmodus: schon über alle Tiefen gleich, keine gemeinsame Verteilung nötig
        if mode == ColorMode::Uniform && !vc.coloring.cycle.enabled {
            vc.build_uniform(previews);
        }
        vc
    }

    fn build_uniform(&mut self, previews: &[RawImage]) {
        let n_min = self.stats.n_min;
        let escaped: usize = previews
            .iter()
            .map(|r| r.pixels.iter().filter(|p| plain_escaped(p)).count())
            .sum();
        let stride = escaped.div_ceil(MAX_SAMPLES).max(1);
        let mut samples = Vec::with_capacity(escaped / stride + 1);
        let mut k = 0usize;
        for r in previews {
            for p in r.pixels.iter().filter(|p| plain_escaped(p)) {
                if k.is_multiple_of(stride) {
                    samples.push(v64(p, n_min));
                }
                k += 1;
            }
        }
        let Some(map) = QuantileMap::from_samples(samples) else {
            return;
        };
        // Spanne (5 %–95 %) jedes Vorschaubilds in Einheiten der gemeinsamen Verteilung
        let mut spans: Vec<f64> = previews
            .iter()
            .filter_map(|r| {
                let mut t: Vec<f64> = r
                    .pixels
                    .iter()
                    .filter(|p| plain_escaped(p))
                    .map(|p| map.t(v64(p, n_min)))
                    .collect();
                if t.len() < 16 || t.len() * 100 < r.pixels.len() {
                    return None;
                }
                let lo = quantile(&mut t, 0.05);
                let hi = quantile(&mut t, 0.95);
                Some(hi - lo)
            })
            .collect();
        let typical_span = if spans.is_empty() {
            1.0
        } else {
            quantile(&mut spans, 0.5).max(1e-4)
        };
        // Farbwechsel in der aktuellen Ansicht (Ziel, eigene Statistik wie in der App)
        let user_cycles = previews
            .last()
            .and_then(|r| {
                let st = ImageColorStats::from_raw(r);
                let mut t: Vec<f64> = r
                    .pixels
                    .iter()
                    .filter(|p| plain_escaped(p))
                    .map(|p| transfer_t(value_v(p, st.n_min), &self.coloring, &st) as f64)
                    .collect();
                if t.len() < 16 {
                    return None;
                }
                let lo = quantile(&mut t, 0.05);
                let hi = quantile(&mut t, 0.95);
                Some(hi - lo)
            })
            .unwrap_or(self.coloring.density as f64)
            .clamp(0.3, 64.0);
        self.scale = (user_cycles / typical_span).clamp(0.1, 1e6);
        self.map = Some(map);
    }

    /// Farbwechsel je Einheit der gemeinsamen Verteilung (Diagnose).
    pub fn uniform_scale(&self) -> Option<f64> {
        self.map.as_ref().map(|_| self.scale)
    }

    /// Gemeinsames `n_min`.
    pub fn n_min(&self) -> u32 {
        self.stats.n_min
    }

    /// Farbe eines einzelnen Pixels ohne Nachbarn (sRGB, Alpha 255; noch nicht berechnete Pixel:
    /// transparent). Effekte, die die Nachbarschaft brauchen (Relief, Glättung), fehlen hier.
    pub fn color(&self, p: &RawPixel) -> [u8; 4] {
        let one = RawImage {
            width: 1,
            height: 1,
            pixels: vec![*p],
        };
        self.color_at(&one, 0, 0, &self.coloring)
    }

    /// Farbe von Pixel `(x, y)` mit der Färbung `c` (nur die Phase `offset` weicht ab).
    #[inline]
    fn color_at(&self, raw: &RawImage, x: u32, y: u32, c: &Coloring) -> [u8; 4] {
        self.color_at_tables(raw, None, x, y, c, &self.tables)
    }

    /// Färbt ein Rohbild (RGBA8, sRGB) parallel im aktuellen rayon-Pool.
    pub fn colorize(&self, raw: &RawImage) -> Vec<u8> {
        self.colorize_offset(raw, None, self.coloring.offset)
    }

    /// Wie [`Self::colorize`], mit dem Zusatzkanal (Stripe, P5 §5) parallel zu `raw.pixels`.
    pub fn colorize_aux(&self, raw: &RawImage, aux: Option<&[RawAux]>) -> Vec<u8> {
        self.colorize_offset(raw, aux, self.coloring.offset)
    }

    /// Färbt ein Rohbild mit der Phase `offset` statt der eigenen (Farbanimation im Video: jedes
    /// Videobild hat seine eigene Phase, alles andere bleibt gleich).
    pub fn colorize_offset(&self, raw: &RawImage, aux: Option<&[RawAux]>, offset: f32) -> Vec<u8> {
        let mut c = self.coloring.clone();
        c.offset = if offset.is_finite() {
            offset.rem_euclid(1.0)
        } else {
            0.0
        };
        let mut out = vec![0u8; raw.pixels.len() * 4];
        let w = raw.width.max(1) as usize;
        out.par_chunks_mut(w * 4).enumerate().for_each(|(y, o)| {
            for (x, px) in o.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                px.copy_from_slice(&self.color_at_tables(raw, aux, x as u32, y as u32, &c, &self.tables));
            }
        });
        out
    }

    /// Phase des Verlaufs (ohne Animation).
    pub fn offset(&self) -> f32 {
        self.coloring.offset
    }

    /// Hängt die Färbung vom Pixelmaßstab ab (Kantenbetonung, Leuchten, Relief mit Ausgleich < 1)?
    /// Dann „pumpt“ sie im Video an jedem Schlüsselbildwechsel um den Faktor 2, wenn jedes
    /// Schlüsselbild nur einmal gefärbt wird (faerbung-v2.md §5, O2).
    pub fn scale_dependent(&self) -> bool {
        scale_dependent(&self.base)
    }

    /// Färbung für ein Videobild: Größen in Videopixeln auf `scale` Schlüsselbildpixel je Videopixel
    /// umgerechnet, Phase `offset` (Farbanimation).
    pub fn frame_coloring(&self, scale: f32, offset: f32) -> Coloring {
        let mut c = self.base.scaled_for_pixels(scale.max(1e-3));
        c.offset = if offset.is_finite() {
            offset.rem_euclid(1.0)
        } else {
            0.0
        };
        c
    }

    /// Färbt den Ausschnitt `[x0, y0, w, h]` von `raw` mit der Färbung `c` (aus [`Self::frame_coloring`])
    /// auf der CPU (aktueller rayon-Pool). Die Nachbarschaft sieht das ganze Rohbild. Pixel im Rechteck
    /// `skip` (`[x0, x1, y0, y1]`, nie sichtbar: unter dem deckenden inneren Bild) bleiben schwarz.
    /// `aux`: Zusatzkanal (Stripe) parallel zu `raw.pixels`.
    pub fn colorize_crop(
        &self,
        raw: &RawImage,
        aux: Option<&[RawAux]>,
        c: &Coloring,
        [x0, y0, w, h]: [u32; 4],
        skip: Option<[u32; 4]>,
    ) -> Vec<u8> {
        let tables = c.tables();
        let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
        out.par_chunks_mut(w.max(1) as usize * 4)
            .enumerate()
            .for_each(|(dy, o)| {
                let y = y0 + dy as u32;
                let (sx0, sx1) = match skip {
                    Some([a, b, c0, c1]) if y >= c0 && y < c1 => (a, b),
                    _ => (0, 0),
                };
                for (dx, px) in o.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let x = x0 + dx as u32;
                    if x >= sx0 && x < sx1 {
                        px[3] = 255;
                        continue;
                    }
                    px.copy_from_slice(&self.color_at_tables(raw, aux, x, y, c, &tables));
                }
            });
        out
    }

    /// Wie `color_at`, mit fertigen Tabellen der Färbung `c`.
    #[inline]
    fn color_at_tables(&self, raw: &RawImage, aux: Option<&[RawAux]>, x: u32, y: u32, c: &Coloring, tables: &ColorTables) -> [u8; 4] {
        let map = |p: &RawPixel| self.mapped(p);
        match aux.filter(|a| a.len() == raw.pixels.len()) {
            Some(a) => fz_color::color_at_aux(raw, Some(a), x, y, c, tables, &self.stats, &map),
            None => color_at_mapped(raw, x, y, c, tables, &self.stats, &map),
        }
    }

    /// Verlaufsposition eines entkommenen Pixels aus der gemeinsamen Abbildung (`None`: Transfer der
    /// Färbung).
    #[inline]
    fn mapped(&self, p: &RawPixel) -> Option<(f32, f32)> {
        let m = self.map.as_ref()?;
        if !plain_escaped(p) {
            return None;
        }
        let (t, slope) = m.t_and_slope(v64(p, self.stats.n_min));
        // Nur der Bruchteil zählt (der Verlauf wiederholt sich): genau auch bei großen t
        Some((((t * self.scale).fract()) as f32, (slope * self.scale) as f32))
    }

    /// Gemeinsame Statistik (für die GPU-Färbung).
    pub fn stats(&self) -> &ImageColorStats {
        &self.stats
    }

    /// Die gemeinsame Abbildung für die GPU-Färbung (`None`: Transfer der Färbung mit der gemeinsamen
    /// Statistik). Konstanten in f64 vorab, siehe [`fz_gpu::VideoTransfer`].
    pub fn gpu_transfer(&self) -> Option<fz_gpu::VideoTransfer> {
        let m = self.map.as_ref()?;
        let n = m.q.len();
        let step = 1.0 / (n - 1) as f64;
        let mut t = fz_gpu::VideoTransfer {
            q_int: Vec::with_capacity(n),
            q_frac: Vec::with_capacity(n),
            base: Vec::with_capacity(n),
            kslope: Vec::with_capacity(n),
            top: self.scale.fract() as f32,
        };
        for (k, &q) in m.q.iter().enumerate() {
            let qi = q.floor().clamp(0.0, u32::MAX as f64);
            t.q_int.push(qi as u32);
            t.q_frac.push((q - qi) as f32);
            if k == 0 {
                t.base.push(0.0);
                t.kslope.push(0.0);
                continue;
            }
            let (a, b) = (m.q[k - 1], q);
            t.base.push(((k - 1) as f64 * step * self.scale).fract() as f32);
            t.kslope.push(if b > a { (step * self.scale / (b - a)) as f32 } else { 0.0 });
        }
        Some(t)
    }

    pub fn mode(&self) -> ColorMode {
        self.mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_color::Transfer;

    /// Synthetisches Rohbild: entkommene Pixel mit `n` gleichmäßig in `[lo, hi)`, ein Teil innen.
    fn synthetic(lo: u32, hi: u32, w: u32, h: u32) -> RawImage {
        let mut img = RawImage::new(w, h);
        for (i, p) in img.pixels.iter_mut().enumerate() {
            if i % 10 == 0 {
                *p = RawPixel {
                    n: 100_000,
                    frac: 0.0,
                    de: 0.0,
                    flags: flags::INTERIOR,
                };
            } else {
                let x = (i as f64 * 0.618_034).fract();
                let v = lo as f64 + x * (hi - lo) as f64;
                *p = RawPixel {
                    n: v.floor() as u32,
                    frac: v.fract() as f32,
                    de: 0.0,
                    flags: flags::ESCAPED,
                };
            }
        }
        img
    }

    fn previews() -> Vec<RawImage> {
        // Je tiefer, desto höher die Iterationszahlen (wie bei einem echten Zoom)
        (0..12)
            .map(|k| synthetic(1 + 40 * k, 60 + 60 * k, 64, 36))
            .collect()
    }

    #[test]
    fn same_raw_value_same_color_in_every_keyframe() {
        let pv = previews();
        for mode in [ColorMode::Uniform, ColorMode::AsView] {
            for transfer in Transfer::ALL {
                let c = Coloring {
                    transfer,
                    ..Coloring::default()
                };
                let vc = VideoColors::new(&pv, &c, mode, 2.0);
                assert_eq!(vc.n_min(), 1);
                let p = RawPixel {
                    n: 200,
                    frac: 0.25,
                    de: 0.0,
                    flags: flags::ESCAPED,
                };
                let a = vc.color(&p);
                // Dieselbe Abbildung für jedes Schlüsselbild: Farbe hängt nur vom Rohwert ab
                let img0 = vc.colorize(&RawImage {
                    width: 1,
                    height: 1,
                    pixels: vec![p],
                });
                assert_eq!(&img0[..], &a[..]);
                let inside = RawPixel {
                    n: 5,
                    frac: 0.0,
                    de: 0.0,
                    flags: flags::INTERIOR,
                };
                assert_eq!(vc.color(&inside), [0, 0, 0, 255]);
            }
        }
    }

    #[test]
    fn as_view_matches_fz_color_with_global_stats() {
        let pv = previews();
        let c = Coloring {
            transfer: Transfer::Log,
            ..Coloring::default()
        };
        let vc = VideoColors::new(&pv, &c, ColorMode::AsView, 1.0);
        let mut all = RawImage {
            width: 0,
            height: 1,
            pixels: vec![],
        };
        for r in &pv {
            all.pixels.extend_from_slice(&r.pixels);
        }
        all.width = all.pixels.len() as u32;
        let st = ImageColorStats::from_raw(&all);
        let tables = c.tables();
        let img = &pv[5];
        let ours = vc.colorize(img);
        for (i, px) in ours.as_chunks::<4>().0.iter().enumerate().take(400) {
            let (x, y) = (i as u32 % img.width, i as u32 / img.width);
            assert_eq!(*px, fz_color::color_at(img, x, y, &c, &tables, &st));
        }
    }

    #[test]
    fn uniform_map_is_monotonic_and_colorful_in_every_depth() {
        let pv = previews();
        let c = Coloring {
            transfer: Transfer::Histogram,
            density: 1.0,
            ..Coloring::default()
        };
        let vc = VideoColors::new(&pv, &c, ColorMode::Uniform, 1.0);
        let map = vc.map.as_ref().unwrap();
        let mut prev = -1.0;
        for i in 0..5000 {
            let t = map.t(i as f64 * 0.2);
            assert!((0.0..=1.0).contains(&t));
            assert!(t >= prev);
            prev = t;
        }
        // Ein typisches Vorschaubild sieht etwa einen Durchlauf des Verlaufs (Histogramm, Dichte 1 → ≈ 0,9);
        // flache Bilder mit schmalem Wertebereich etwas weniger, keines ist einfarbig.
        let mut spans: Vec<f64> = pv
            .iter()
            .map(|r| {
                let mut t: Vec<f64> = r
                    .pixels
                    .iter()
                    .filter(|p| plain_escaped(p))
                    .map(|p| map.t(v64(p, vc.n_min())) * vc.scale)
                    .collect();
                quantile(&mut t, 0.95) - quantile(&mut t, 0.05)
            })
            .collect();
        for s in &spans {
            assert!(*s > 0.25 && *s < 3.0, "Spanne {s}");
        }
        let median = quantile(&mut spans, 0.5);
        assert!((0.75..=1.05).contains(&median), "Median {median}");
        // Ohne Anpassung sähe jedes Bild nur einen Bruchteil des Verlaufs (überlappende Bereiche: ≈ 1/3)
        assert!(
            vc.uniform_scale().unwrap() > 2.0,
            "{:?}",
            vc.uniform_scale()
        );
    }

    #[test]
    fn empty_previews_do_not_panic() {
        let vc = VideoColors::new(&[], &Coloring::default(), ColorMode::Uniform, 2.0);
        let p = RawPixel {
            n: 3,
            frac: 0.5,
            de: 0.0,
            flags: flags::ESCAPED,
        };
        let _ = vc.color(&p);
        let inside = RawImage::new(8, 8);
        let vc = VideoColors::new(&[inside], &Coloring::default(), ColorMode::Uniform, 2.0);
        assert!(vc.uniform_scale().is_none());
    }
}
