//! Sofort-Vorschau der Formstufen („Form verdoppeln“, „Symmetrie aufbauen“) aus dem vorhandenen Bild
//! über die Inflection-Abbildung (`fz_core::navigate::InflectionPreview`), mit **Umgebungsbild** für
//! die Ecken (Welle 2, QA Welle 1 §5: „dunkle Ecken“).
//!
//! Die Ecken der Vorschau lesen Stellen außerhalb des jetzigen Bildes: Der Rand der Vorschau
//! (Halbhöhe ρ₁ = √(r·|s|)) bildet auf den Rand des Bildes ab (Abstand r), die Ecken (Abstand
//! ρ₁·√(1 + (16/9)²) ≈ 2,04·ρ₁) auf etwa 4,2·r. Ein kleines Bild derselben Mitte, [`CONTEXT_OUT_LOG2`]
//! Zoomstufen heraus (halbe Höhe 4,76·r), deckt das ab. Es wird mit der Farbstatistik des
//! Hauptbildes gefärbt, damit die Farben zusammenpassen; Stellen außerhalb beider Bilder werden zum
//! Rand hin weich abgedunkelt.

use std::sync::Arc;

use fz_color::{Coloring, ImageColorStats};
use fz_core::navigate::InflectionPreview;
use fz_core::{Location, RawImage, RawPixel};
use fz_engine::{ImageFormat, ImageJob, JobPriority};

/// Umgebungsbild: so viele Zoom-Verdopplungen heraus (×4,76).
pub const CONTEXT_OUT_LOG2: f64 = 2.25;
/// Größe des Umgebungsbilds.
pub const CONTEXT_SIZE: (u32, u32) = (426, 240);
/// Farbe ohne Quelle (dunkel, wie bisher).
pub const NO_SOURCE: [u8; 4] = [18, 20, 26, 255];

/// Bildauftrag für das Umgebungsbild (nur Rohdaten).
pub fn context_job(loc: &Location, coloring: &Coloring) -> ImageJob {
    let mut l = loc.clone();
    l.zoom_log2 -= CONTEXT_OUT_LOG2;
    l.ensure_precision(CONTEXT_SIZE.1);
    ImageJob {
        location: l,
        coloring: coloring.clone(),
        width: CONTEXT_SIZE.0,
        height: CONTEXT_SIZE.1,
        supersample: 1,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Thumbnail,
        want_raw: true,
    }
}

/// Färbt ein Rohbild mit vorgegebener Statistik (gleiche Farben wie ein anderes Bild).
pub fn colorize_with(img: &RawImage, c: &Coloring, st: &ImageColorStats) -> Vec<u8> {
    let tables = c.tables();
    let mut out = Vec::with_capacity(img.pixels.len() * 4);
    for y in 0..img.height {
        for x in 0..img.width {
            out.extend_from_slice(&fz_color::color_at(img, x, y, c, &tables, st));
        }
    }
    out
}

/// Quelle der Vorschau: das jetzige Bild (gefärbt) und wahlweise das Umgebungsbild.
pub struct PreviewSource {
    pub raw: Arc<RawImage>,
    pub loc: Location,
    colored: Vec<u8>,
    stats: ImageColorStats,
    ctx: Option<(Arc<RawImage>, Vec<u8>)>,
}

/// Wo ein Vorschaupixel herkommt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    Main(u32, u32),
    Context(u32, u32),
    /// Außerhalb beider Bilder; Wert = Abstand zum Rand in Bildhöhen des Hauptbilds (für den Übergang).
    None(f32),
}

impl PreviewSource {
    pub fn new(raw: Arc<RawImage>, loc: Location, coloring: &Coloring) -> PreviewSource {
        let stats = ImageColorStats::from_raw(&raw);
        let colored = colorize_with(&raw, coloring, &stats);
        PreviewSource { raw, loc, colored, stats, ctx: None }
    }

    /// Umgebungsbild übernehmen (gefärbt mit der Statistik des Hauptbilds).
    pub fn set_context(&mut self, ctx: Arc<RawImage>, coloring: &Coloring) {
        let colored = colorize_with(&ctx, coloring, &self.stats);
        self.ctx = Some((ctx, colored));
    }

    /// Quelle für eine Stelle (Pixelkoordinaten mit Bruchteil im Hauptbild, wie
    /// [`InflectionPreview::source_unclipped`]).
    pub fn locate(&self, sx: f64, sy: f64) -> Src {
        let (w, h) = (self.raw.width as f64, self.raw.height as f64);
        let ix = (sx + 0.5).floor();
        let iy = (sy + 0.5).floor();
        if ix >= 0.0 && iy >= 0.0 && ix < w && iy < h {
            return Src::Main(ix as u32, iy as u32);
        }
        let (ox, oy) = (sx + 0.5 - w / 2.0, sy + 0.5 - h / 2.0);
        if let Some((c, _)) = &self.ctx {
            let (cw, ch) = (c.width as f64, c.height as f64);
            let k = ch / (h * CONTEXT_OUT_LOG2.exp2());
            let (cx, cy) = (ox * k + cw / 2.0, oy * k + ch / 2.0);
            if cx >= 0.0 && cy >= 0.0 && cx < cw && cy < ch {
                return Src::Context(cx as u32, cy as u32);
            }
        }
        // Abstand zum Rand des größten vorhandenen Bildes (in Höhen des Hauptbilds)
        let scale = if self.ctx.is_some() { CONTEXT_OUT_LOG2.exp2() } else { 1.0 };
        let (hw, hh) = (w / 2.0 * scale, h / 2.0 * scale);
        let dx = (ox.abs() - hw).max(0.0);
        let dy = (oy.abs() - hh).max(0.0);
        Src::None(((dx * dx + dy * dy).sqrt() / h) as f32)
    }

    /// Vorschau `pw × ph` (RGBA) und wahlweise die umgerechneten Rohdaten (für die Bewertung).
    pub fn remap(&self, prev: &InflectionPreview, pw: u32, ph: u32, want_raw: bool) -> (Vec<u8>, Option<RawImage>) {
        let mut out = vec![0u8; (pw * ph * 4) as usize];
        let mut raw = want_raw.then(|| RawImage::new(pw, ph));
        let empty = RawPixel { n: 0, frac: 0.0, de: 0.0, flags: 0 };
        let rw = self.raw.width;
        for y in 0..ph {
            for x in 0..pw {
                let o = ((y * pw + x) * 4) as usize;
                let src = match prev.source_unclipped(x as f64, y as f64, pw, ph) {
                    Some((sx, sy)) => self.locate(sx, sy),
                    None => Src::None(1.0),
                };
                let (rgba, px) = match src {
                    Src::Main(ix, iy) => {
                        let i = ((iy * rw + ix) * 4) as usize;
                        ([self.colored[i], self.colored[i + 1], self.colored[i + 2], 255], self.raw.pixels[(iy * rw + ix) as usize])
                    }
                    Src::Context(ix, iy) => {
                        let (c, col) = self.ctx.as_ref().expect("Umgebungsbild");
                        let i = ((iy * c.width + ix) * 4) as usize;
                        ([col[i], col[i + 1], col[i + 2], 255], c.pixels[(iy * c.width + ix) as usize])
                    }
                    Src::None(d) => {
                        // weicher Übergang zur dunklen Farbe: halbe Bildhöhe breit
                        let t = (d * 2.0).clamp(0.0, 1.0);
                        let edge = self.edge_color(prev, x, y, pw, ph);
                        let mix = |a: u8, b: u8| (a as f32 * (1.0 - t) + b as f32 * t).round() as u8;
                        ([mix(edge[0], NO_SOURCE[0]), mix(edge[1], NO_SOURCE[1]), mix(edge[2], NO_SOURCE[2]), 255], empty)
                    }
                };
                out[o..o + 4].copy_from_slice(&rgba);
                if let Some(r) = raw.as_mut() {
                    r.pixels[(y * pw + x) as usize] = px;
                }
            }
        }
        (out, raw)
    }

    /// Farbe des nächsten vorhandenen Bildpunkts in Richtung Vorschaumitte (für den weichen Rand).
    fn edge_color(&self, prev: &InflectionPreview, x: u32, y: u32, pw: u32, ph: u32) -> [u8; 4] {
        let (cx, cy) = (pw as f64 / 2.0, ph as f64 / 2.0);
        for k in 1..=8 {
            let t = 1.0 - k as f64 / 8.0;
            let (qx, qy) = (cx + (x as f64 - cx) * t, cy + (y as f64 - cy) * t);
            if let Some((sx, sy)) = prev.source_unclipped(qx, qy, pw, ph) {
                match self.locate(sx, sy) {
                    Src::Main(ix, iy) => {
                        let i = ((iy * self.raw.width + ix) * 4) as usize;
                        return [self.colored[i], self.colored[i + 1], self.colored[i + 2], 255];
                    }
                    Src::Context(ix, iy) => {
                        let (c, col) = self.ctx.as_ref().expect("Umgebungsbild");
                        let i = ((iy * c.width + ix) * 4) as usize;
                        return [col[i], col[i + 1], col[i + 2], 255];
                    }
                    Src::None(_) => {}
                }
            }
        }
        NO_SOURCE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::types::flags;

    fn esc(n: u32) -> RawPixel {
        RawPixel { n, frac: 0.0, de: 0.0, flags: flags::ESCAPED }
    }

    #[test]
    fn context_fills_the_corners() {
        // Ansicht 64×36, Kern in der Mitte: ohne Umgebungsbild sind die Ecken dunkel, mit ihm farbig
        let view = Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.5", "0.0", 10.0).unwrap();
        let nuc = fz_core::RefPoint::center_of(&view);
        let size = fz_core::navigate::ComplexSize { log2: -40.0, arg: 0.0 };
        let tz = fz_core::navigate::shape_stage_zoom(view.zoom_log2, size.log2, 1, 2);
        let mut main = RawImage::new(64, 36);
        for (i, p) in main.pixels.iter_mut().enumerate() {
            *p = esc(10 + (i % 7) as u32);
        }
        let prev = InflectionPreview::new(&view, 64, 36, &nuc, size, 2, 1, tz, 18);
        let col = crate::app::app_default_coloring();
        let mut src = PreviewSource::new(Arc::new(main), view.clone(), &col);
        let (a, r) = src.remap(&prev, 32, 18, true);
        assert_eq!(a.len(), 32 * 18 * 4);
        assert!(r.is_some_and(|r| r.pixels.len() == 32 * 18));
        assert_eq!(&a[0..3], &NO_SOURCE[0..3], "Ecke ohne Umgebung dunkel");
        // Umgebungsbild: überall entkommen mit n = 3
        let mut ctx = RawImage::new(64, 36);
        ctx.pixels.fill(esc(3));
        src.set_context(Arc::new(ctx), &col);
        let (b, _) = src.remap(&prev, 32, 18, false);
        assert_ne!(&b[0..3], &NO_SOURCE[0..3], "Ecke aus dem Umgebungsbild");
        // Mitte unverändert aus dem Hauptbild
        let mid = ((9 * 32 + 16) * 4) as usize;
        assert_eq!(&a[mid..mid + 4], &b[mid..mid + 4]);
        // Lage: Punkt knapp außerhalb des Hauptbilds liegt im Umgebungsbild nahe dessen Mitte
        match src.locate(70.0, 18.0) {
            Src::Context(x, y) => assert!((30..=42).contains(&x) && (15..=20).contains(&y), "{x} {y}"),
            s => panic!("{s:?}"),
        }
    }
}
