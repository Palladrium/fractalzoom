//! Ein Bild oder eine Kachel rechnen – in kleinen, abbrechbaren Schritten:
//! GPU über `fz_gpu::GpuRenderer::step` (≈ ein Submit), CPU über Zeilenbänder im rayon-Pool.
//!
//! Die CPU-Vorschau rechnet jedes 4. Pixel in x und y (1/16, dieselben Pixel wie im vollen Bild)
//! und füllt damit die 4×4-Blöcke der Rohdaten; das Hauptbild überschreibt sie Band für Band.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fz_core::frame::no_progress;
use fz_core::render::{
    DeepContext, DeepOptions, GenericContext, GenericOptions, NumberMode, TileStats, TransContext, TransOptions, deep_tile, generic_tile, standard_tile,
    trans_tile,
};
use fz_core::{Cancelled, FrameSpec, Location, RawImage, Tile};
// P4-C3: K6/K8 (zwei Register, Barnsley) und Sierpiński (Bitalgorithmus)
use fz_core::render::{SierpinskiContext, TwoContext, TwoOptions, sierpinski_tile, two_tile};
// P4-C4: Lyapunov (K9), Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid
use fz_core::render::{C4Context, c4_tile};
use fz_gpu::{FrameJob, GpuError, GpuRenderer, NumType};
use fz_i18n::{tr, trf};

/// Ab so vielen Iterationen je Pixel nutzt die CPU BLA (K5, Abschnitt 3.3).
const CPU_BLA_MIN_ITERS: f64 = 3000.0;

/// Rechenweg einer Ansicht (engine.md §2.1, ADR 005).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Path {
    /// Perturbation mit Referenzsatz: Deep-Formeln (Parameterebene und Julia-Modus), Kehrwert-
    /// Mandelbrot und Lambda (`fz_core::paramap::deep_plan`).
    Deep,
    /// Direkte Iteration (übrige Formeln; Julia-Modus und K3 bei flachem Zoom wie V1).
    Standard,
}

/// Rechenweg für einen Ort der Größe `w × h`.
pub(crate) fn path_for(loc: &Location, w: u32, h: u32) -> Path {
    if fz_core::paramap::deep_plan(loc, w.max(1), h.max(1)).is_some() {
        Path::Deep
    } else {
        Path::Standard
    }
}

/// Standard-Weg: reicht f32 auf der GPU? (formeln.md §4: Pixelabstand ≥ max(|Mitte|, 1)·2⁻²⁰)
pub(crate) fn std_f32_ok(loc: &Location, height: u32) -> bool {
    let (re, im) = loc.center_f64();
    let m = re.abs().max(im.abs()).max(1.0);
    let s = loc.spacing(height).log2_abs();
    m.is_finite() && s >= m.log2() - 20.0
}

/// Standard-Weg: reicht f64 noch? (formeln.md §4: darunter ist auch f64 erschöpft)
pub(crate) fn std_f64_ok(loc: &Location, height: u32) -> bool {
    let (re, im) = loc.center_f64();
    let m = re.abs().max(im.abs()).max(1.0);
    let s = loc.spacing(height).log2_abs();
    m.is_finite() && s >= m.log2() - 50.0
}

/// Ab hier zeigt die Oberfläche den Hinweis „Grenze der Rechengenauigkeit“ (Standard-Weg): Pixelabstand
/// unter `max(|Mitte|, 1) · 2⁻⁴⁸`. Etwas vor der harten Grenze von [`std_f64_ok`] (2⁻⁵⁰), weil sich
/// Rundungsfehler über viele Iterationen aufschaukeln und das Bild schon vorher körnig wird.
const STD_HINT_LOG2: f64 = 48.0;

/// Ist der Ort für seinen Rechenweg zu fein (siehe [`crate::precision_limited`])? Der Deep-Weg hat
/// keine Grenze (bis `MAX_ZOOM_LOG2`); er gilt seit P4 auch für den Julia-Modus der 15
/// Deep-Formeln, Kehrwert-Mandelbrot und Lambda (ADR 005). Breite: 16:9.
pub(crate) fn precision_exhausted(loc: &Location, height: u32) -> bool {
    let width = (height as u64 * 16).div_ceil(9) as u32;
    if path_for(loc, width, height) == Path::Deep {
        return false;
    }
    let (re, im) = loc.center_f64();
    let m = re.abs().max(im.abs()).max(1.0);
    let s = loc.spacing(height).log2_abs();
    !(m.is_finite() && s >= m.log2() - STD_HINT_LOG2)
}

/// Stand nach einem Schritt.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SliceInfo {
    pub fraction: f32,
    pub preview_done: bool,
    pub finished: bool,
}

/// Ein Bild/eine Kachel in Arbeit.
#[allow(clippy::large_enum_variant)] // wenige, langlebige Werte
pub(crate) enum Unit {
    Gpu(GpuUnit),
    /// GPU in Zeilenbändern (integrierte GPUs, siehe [`TiledGpu`])
    Tiled(TiledGpu),
    Cpu(CpuUnit),
}

pub(crate) struct GpuUnit {
    pub job: FrameJob,
    pub ty: Option<NumType>,
    pub last: Option<fz_gpu::Progress>,
    /// Bisherige Schritte.
    pub steps: u32,
}

impl GpuUnit {
    pub fn new(job: FrameJob, ty: Option<NumType>) -> GpuUnit {
        GpuUnit {
            job,
            ty,
            last: None,
            steps: 0,
        }
    }

    /// Ein Schritt (≈ ein Submit).
    ///
    /// - 90 % der Zielzeit: Der Regler zielt auf 65 %, einzelne Submits schwanken bis zum
    ///   Doppelten; so bleibt jeder Submit unter Ziel + 25 % (Abnahme M2).
    /// - Das Startbudget übernimmt `fz-gpu` nur aus Aufträgen mit derselben Referenz (sonst die
    ///   vorsichtige Anlaufregel); der frühere erste Schritt mit 2 ms Zielzeit ist nicht mehr nötig.
    pub fn slice(&mut self, r: &GpuRenderer, target_ms: f32) -> Result<SliceInfo, GpuError> {
        let t = target_ms * 0.9;
        self.steps += 1;
        let p = r.step(&mut self.job, t)?;
        self.last = Some(p);
        Ok(SliceInfo {
            fraction: p.fraction(),
            preview_done: p.preview_done,
            finished: p.finished,
        })
    }
}

/// GPU-Rechnung in Zeilenbändern (je ein `FrameJob`), für integrierte GPUs: Dort kostet schon ein
/// einziger Iterationsschritt über 1,6 Mio. aktive Pixel etwa 8 ms (Zustand lesen/schreiben,
/// gemeinsamer Hauptspeicher). Der Regler bleibt dann bei Budget 1 hängen: 1080p bei 1e97 brauchte
/// 9,1 s statt 1,9 s, und kein Submit passte in 8 ms. Mit Bändern zu höchstens [`BAND_MAX_PX`]
/// Pixeln bleibt das Budget groß. Erst laufen die Vorschauen aller Bänder, dann der Rest; für die
/// Anzeige werden die Rohdaten zusammengesetzt und mit der Statistik des ganzen Bildes gefärbt
/// (keine Nähte).
pub(crate) struct TiledGpu {
    /// `(y, h)` je Band (volle Breite), Höhe ein Vielfaches von 4 (Vorschauraster)
    pub bands: Vec<(u32, u32)>,
    pub units: Vec<GpuUnit>,
    pub w: u32,
    pub h: u32,
    preview: Vec<bool>,
    done: Vec<bool>,
    frac: Vec<f32>,
    /// Band seit dem letzten Lesen verändert (fertige Bänder werden nur einmal gelesen)
    dirty: Vec<bool>,
    /// zusammengesetzte Rohdaten (ganzes Bild)
    pub raw: RawImage,
    /// P5 §5: zusammengesetzter Zusatzkanal (Stripe), falls die Bänder ihn rechnen
    pub aux: Option<Vec<fz_core::RawAux>>,
}

/// Größte Bandfläche auf integrierten GPUs (Pixel).
pub(crate) const BAND_MAX_PX: u64 = 300_000;

/// Bänder für ein Bild `w × h` (Höhen Vielfache von 4).
pub(crate) fn bands_for(w: u32, h: u32, max_px: u64) -> Vec<(u32, u32)> {
    let n = ((w as u64 * h as u64).div_ceil(max_px.max(1))).max(1) as u32;
    let bh = (h.div_ceil(n)).div_ceil(4) * 4;
    let mut v = Vec::new();
    let mut y = 0;
    while y < h {
        let hh = bh.min(h - y);
        v.push((y, hh));
        y += hh;
    }
    v
}

impl TiledGpu {
    pub fn new(units: Vec<GpuUnit>, bands: Vec<(u32, u32)>, w: u32, h: u32) -> TiledGpu {
        let n = units.len();
        let mut raw = RawImage::new(w, h);
        for p in raw.pixels.iter_mut() {
            p.flags = fz_core::types::flags::PENDING;
        }
        TiledGpu {
            bands,
            units,
            w,
            h,
            preview: vec![false; n],
            done: vec![false; n],
            frac: vec![0.0; n],
            dirty: vec![true; n],
            raw,
            aux: None,
        }
    }

    /// Ein Schritt: erst alle Vorschauen, dann die Bänder der Reihe nach.
    pub fn slice(&mut self, r: &GpuRenderer, target_ms: f32) -> Result<SliceInfo, GpuError> {
        let k = (0..self.units.len())
            .find(|&i| !self.preview[i])
            .or_else(|| (0..self.units.len()).find(|&i| !self.done[i]));
        if let Some(k) = k {
            let i = self.units[k].slice(r, target_ms)?;
            self.preview[k] = i.preview_done;
            self.done[k] = i.finished;
            self.frac[k] = i.fraction;
            self.dirty[k] = true;
        }
        let total = (self.w as u64 * self.h as u64).max(1) as f64;
        let fraction = self
            .bands
            .iter()
            .zip(&self.frac)
            .map(|((_, bh), f)| *f as f64 * (*bh as u64 * self.w as u64) as f64)
            .sum::<f64>()
            / total;
        Ok(SliceInfo {
            fraction: fraction as f32,
            preview_done: self.preview.iter().all(|&b| b),
            finished: self.done.iter().all(|&b| b),
        })
    }

    /// Rohdaten aller Bänder lesen und zusammensetzen.
    pub fn assemble(&mut self, r: &GpuRenderer) -> Result<&RawImage, GpuError> {
        for (k, (u, (y, _))) in self.units.iter().zip(&self.bands).enumerate() {
            if !self.dirty[k] {
                continue;
            }
            self.dirty[k] = false;
            let part = r.read_raw(&u.job)?;
            let start = (*y as usize) * self.w as usize;
            self.raw.pixels[start..start + part.pixels.len()].copy_from_slice(&part.pixels);
            if let Some(a) = r.read_aux(&u.job)? {
                let all = self.aux.get_or_insert_with(|| vec![fz_core::RawAux::default(); self.raw.pixels.len()]);
                all[start..start + a.len()].copy_from_slice(&a);
            }
        }
        Ok(&self.raw)
    }

    pub fn ty(&self) -> Option<NumType> {
        self.units.first().and_then(|u| u.ty)
    }
}

impl Unit {
    /// Rechnet die GPU?
    pub fn on_gpu(&self) -> bool {
        !matches!(self, Unit::Cpu(_))
    }

    /// Längster Submit, GPU-Zeit gesamt (ms), Zahl der Submits.
    pub fn gpu_stats(&self) -> Option<(f64, f64, u32)> {
        let ps: Vec<fz_gpu::Progress> = match self {
            Unit::Gpu(u) => u.last.into_iter().collect(),
            Unit::Tiled(t) => t.units.iter().filter_map(|u| u.last).collect(),
            Unit::Cpu(_) => return None,
        };
        if ps.is_empty() {
            return None;
        }
        Some((
            ps.iter().map(|p| p.gpu_ms_max).fold(0.0, f64::max),
            ps.iter().map(|p| p.gpu_ms_total).sum(),
            ps.iter().map(|p| p.submits).sum(),
        ))
    }

    /// Bisheriger Fortschritt in `[0, 1]`.
    pub fn fraction(&self) -> f32 {
        match self {
            Unit::Gpu(u) => u.last.map_or(0.0, |p| p.fraction()),
            Unit::Tiled(t) => {
                let total = (t.w as u64 * t.h as u64).max(1) as f32;
                t.bands
                    .iter()
                    .zip(&t.frac)
                    .map(|((_, bh), f)| f * (*bh * t.w) as f32)
                    .sum::<f32>()
                    / total
            }
            Unit::Cpu(u) => u.fraction(),
        }
    }

    /// Zahlentyp der GPU-Rechnung.
    pub fn gpu_type(&self) -> Option<NumType> {
        match self {
            Unit::Gpu(u) => u.ty,
            Unit::Tiled(t) => t.ty(),
            Unit::Cpu(_) => None,
        }
    }

    /// Aktuelle Rohdaten (GPU: gelesen; noch offene Pixel `PENDING`).
    pub fn read_raw(&mut self, r: Option<&GpuRenderer>) -> Result<RawImage, GpuError> {
        match self {
            Unit::Gpu(u) => match r {
                Some(r) => r.read_raw(&u.job),
                None => Err(GpuError::DeviceLost(tr("GPU nicht verfügbar").into())),
            },
            Unit::Tiled(t) => match r {
                Some(r) => t.assemble(r).cloned(),
                None => Err(GpuError::DeviceLost(tr("GPU nicht verfügbar").into())),
            },
            Unit::Cpu(u) => Ok(u.out.clone()),
        }
    }

    /// P5 §5: Zusatzkanal (Stripe) der aktuellen Rohdaten, falls gerechnet (Bänder: nach `read_raw`).
    pub fn read_aux(&self, r: Option<&GpuRenderer>) -> Result<Option<Vec<fz_core::RawAux>>, GpuError> {
        match self {
            Unit::Gpu(u) => match r {
                Some(r) => r.read_aux(&u.job),
                None => Ok(None),
            },
            Unit::Tiled(t) => Ok(t.aux.clone()),
            Unit::Cpu(u) => Ok(u.aux.clone()),
        }
    }
}
/// CPU-Rechnung einer Kachel des Bildes `w × h` (Deep-Weg mit Kontext, sonst Standard-Weg f64).
pub(crate) struct CpuUnit {
    pub loc: Location,
    pub w: u32,
    pub h: u32,
    /// Ausschnitt (Bildpixel), `step = 1`
    pub tile: Tile,
    pub want_de: bool,
    pub deep: Option<Arc<DeepContext>>,
    /// P4-C1: allgemeiner Deep-Weg (K4/K5, `fz_core::render::pixel_generic`).
    pub generic: Option<Arc<GenericContext>>,
    /// P4-C2: K7 transzendent (`fz_core::render::delta_trans`).
    pub trans: Option<Arc<TransContext>>,
    /// P4-C3: K6/K8 (`fz_core::render::delta_two`, mit Nachreferenzen).
    pub two: Option<Arc<TwoContext>>,
    /// P4-C3: Sierpiński exakt (`fz_core::render::sierpinski_exact`).
    pub sierpinski: Option<Arc<SierpinskiContext>>,
    /// P4-C4: Lyapunov und die neuen Formeln des Formel-Labors (`fz_core::render::c4`).
    pub c4: Option<Arc<C4Context>>,

    /// P5 §5: Zusatzkanal (Stripe) in Kachelgröße, wenn der Deep-Kontext Stripe rechnet.
    pub aux: Option<Vec<fz_core::RawAux>>,
    preview_done: bool,
    /// Vorschau in Bändern: nächste Bildzeile (Vielfaches von 4). Früher war die ganze Vorschau ein
    /// einziger Schritt; in großer Tiefe (K4/K5/K7 auf der CPU, solange der GPU-Kernel übersetzt)
    /// dauerte er Minuten, und die Ansicht konnte nicht auf die GPU wechseln, als der Kernel fertig war.
    preview_row: u32,
    next_row: u32,
    /// Ergebnis in Kachelgröße
    pub out: RawImage,
    /// gemessene Pixel pro Millisekunde (Bandgröße)
    px_per_ms: Option<f64>,
    pub target_ms: f64,
    pub stats: TileStats,
}

impl CpuUnit {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        loc: Location,
        w: u32,
        h: u32,
        tile: Tile,
        want_de: bool,
        deep: Option<Arc<DeepContext>>,
        progressive: bool,
        target_ms: f64,
    ) -> CpuUnit {
        let mut out = RawImage::new(tile.w, tile.h);
        for p in out.pixels.iter_mut() {
            p.flags = fz_core::types::flags::PENDING;
        }
        CpuUnit {
            loc,
            w,
            h,
            tile,
            want_de,
            deep,
            generic: None,
            trans: None,
            two: None,
            sierpinski: None,
            c4: None,

            preview_done: !progressive,
            preview_row: 0,
            aux: None,
            next_row: 0,
            out,
            px_per_ms: None,
            target_ms,
            stats: TileStats::default(),
        }
    }

    /// Allgemeiner Deep-Weg statt `deep` (P4-C1).
    pub fn with_generic(mut self, g: Arc<GenericContext>) -> CpuUnit {
        self.generic = Some(g);
        self
    }

    /// K7-Deep-Weg statt `deep` (P4-C2).
    pub fn with_trans(mut self, g: Arc<TransContext>) -> CpuUnit {
        self.trans = Some(g);
        self
    }

    /// K6/K8-Deep-Weg statt `deep` (P4-C3).
    pub fn with_two(mut self, g: Arc<TwoContext>) -> CpuUnit {
        self.two = Some(g);
        self
    }

    /// Sierpiński exakt statt `deep` (P4-C3).
    pub fn with_sierpinski(mut self, g: Arc<SierpinskiContext>) -> CpuUnit {
        self.sierpinski = Some(g);
        self
    }

    /// C4-Pixelschleife statt `deep` (P4-C4).
    pub fn with_c4(mut self, g: Arc<C4Context>) -> CpuUnit {
        self.c4 = Some(g);
        self
    }

    /// Zahlentyp für die Statuszeile.
    pub fn number_type(&self) -> String {
        if let Some(g) = &self.generic {
            return g.number_label().to_string();
        }
        if let Some(g) = &self.trans {
            return g.number_label().to_string();
        }
        if let Some(g) = &self.two {
            return g.number_label().to_string();
        }
        if let Some(g) = &self.sierpinski {
            return g.number_label().to_string();
        }
        if let Some(g) = &self.c4 {
            return g.number_label().to_string();
        }
        match &self.deep {
            Some(ctx) => {
                let base = match ctx.mode() {
                    NumberMode::F64 => "f64",
                    NumberMode::Mixed => "floatexp",
                };
                if ctx.uses_bla() {
                    trf!("{} + Sprünge", base)
                } else {
                    base.to_string()
                }
            }
            None => "f64".to_string(),
        }
    }

    /// Wie `render`, dazu der Zusatzkanal (P5 §5, nur Deep-Weg mit Stripe).
    fn render_aux(&self, t: &Tile, cancel: &AtomicBool) -> Result<(RawImage, Option<Vec<fz_core::RawAux>>, TileStats), Cancelled> {
        match &self.deep {
            Some(ctx) if ctx.stripe().is_some() && self.generic.is_none() && self.trans.is_none() => {
                fz_core::render::deep_tile_aux(ctx, t, cancel, &no_progress).map(|(i, a, s)| (i, Some(a), s))
            }
            _ => self.render(t, cancel).map(|(i, s)| (i, None, s)),
        }
    }

    fn render(&self, t: &Tile, cancel: &AtomicBool) -> Result<(RawImage, TileStats), Cancelled> {
        if let Some(g) = &self.generic {
            return generic_tile(g, t, cancel, &no_progress);
        }
        if let Some(g) = &self.trans {
            return trans_tile(g, t, cancel, &no_progress);
        }
        if let Some(g) = &self.two {
            return two_tile(g, t, cancel, &no_progress);
        }
        if let Some(g) = &self.sierpinski {
            return sierpinski_tile(g, t, cancel, &no_progress);
        }
        if let Some(g) = &self.c4 {
            return c4_tile(g, t, cancel, &no_progress);
        }
        match &self.deep {
            Some(ctx) => deep_tile(ctx, t, cancel, &no_progress),
            None => {
                let frame = FrameSpec {
                    location: &self.loc,
                    width: self.w,
                    height: self.h,
                    want_de: self.want_de,
                };
                standard_tile(&frame, t, cancel, &no_progress)
            }
        }
    }

    pub fn fraction(&self) -> f32 {
        self.next_row as f32 / self.tile.h.max(1) as f32
    }

    /// Ein Schritt: erst die Vorschau (falls progressiv), dann ein Zeilenband von etwa
    /// `target_ms`. Abbruch über `cancel`.
    pub fn slice(
        &mut self,
        pool: &rayon::ThreadPool,
        cancel: &AtomicBool,
    ) -> Result<SliceInfo, Cancelled> {
        let (tw, th) = (self.tile.w, self.tile.h);
        if !self.preview_done {
            // Vorschau (jedes 4. Pixel) in Bändern von etwa `target_ms`, mindestens eine Vorschauzeile
            // je CPU-Thread (die Zeilen laufen parallel)
            let t0 = Instant::now();
            let pw = tw.div_ceil(4).max(1);
            let left = th.saturating_sub(self.preview_row).div_ceil(4).max(1);
            let rows = match self.px_per_ms {
                Some(r) => ((self.target_ms * r / pw as f64) as u32).max(pool.current_num_threads() as u32),
                None => pool.current_num_threads() as u32,
            }
            .clamp(1, left);
            let y0 = self.preview_row;
            let pt = Tile {
                x0: self.tile.x0,
                y0: self.tile.y0 + y0,
                w: tw,
                h: (rows * 4).min(th - y0),
                step: 4,
            };
            let (img, aux, st) = pool.install(|| self.render_aux(&pt, cancel))?;
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            let rate = (img.pixels.len() as f64 / ms.max(0.05)).max(1.0);
            self.px_per_ms = Some(match self.px_per_ms {
                Some(old) => (0.5 * old + 0.5 * rate).min(rate * 1.5),
                None => rate,
            });
            self.stats.add(&st);
            let npx = self.out.pixels.len();
            for j in 0..img.height {
                for i in 0..img.width {
                    let p = img.get(i, j);
                    let a = aux.as_ref().map(|a| a[(j * img.width + i) as usize]);
                    for by in 0..4 {
                        let y = y0 + j * 4 + by;
                        if y >= th {
                            break;
                        }
                        let row = (y * tw) as usize;
                        for bx in 0..4 {
                            let x = i * 4 + bx;
                            if x >= tw {
                                break;
                            }
                            self.out.pixels[row + x as usize] = p;
                            if let Some(a) = a {
                                self.aux.get_or_insert_with(|| vec![fz_core::RawAux::default(); npx])[row + x as usize] = a;
                            }
                        }
                    }
                }
            }
            self.preview_row = (y0 + rows * 4).min(th);
            self.preview_done = self.preview_row >= th;
            return Ok(SliceInfo {
                fraction: 0.0,
                preview_done: self.preview_done,
                finished: false,
            });
        }
        if self.next_row >= th {
            return Ok(SliceInfo {
                fraction: 1.0,
                preview_done: true,
                finished: true,
            });
        }
        // Mindestens so viele Zeilen wie Threads: Die Kachelfunktionen verteilen über Zeilen; bei
        // teuren Pixeln ergäbe `target_ms` sonst 1–2 Zeilen, nur 1–2 Threads rechneten, und die
        // gemessene Rate bliebe klein (Befund P4-C3, Barnsley II 10¹⁰⁰: 110 s statt 13,5 s).
        let min_rows = pool.current_num_threads().max(1) as u32;
        let rows = match self.px_per_ms {
            Some(r) => ((self.target_ms * r / tw.max(1) as f64) as u32).max(min_rows),
            None => min_rows,
        }
        .clamp(1, th - self.next_row);
        let t0 = Instant::now();
        let bt = Tile {
            x0: self.tile.x0,
            y0: self.tile.y0 + self.next_row,
            w: tw,
            h: rows,
            step: 1,
        };
        let (img, aux, st) = pool.install(|| self.render_aux(&bt, cancel))?;
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let rate = (img.pixels.len() as f64 / ms.max(0.05)).max(1.0);
        // gleitend, vorsichtig nach oben
        self.px_per_ms = Some(match self.px_per_ms {
            Some(old) if self.next_row > 0 => (0.5 * old + 0.5 * rate).min(rate * 1.5),
            _ => rate,
        });
        self.stats.add(&st);
        let start = (self.next_row * tw) as usize;
        self.out.pixels[start..start + img.pixels.len()].copy_from_slice(&img.pixels);
        if let Some(a) = aux {
            let npx = self.out.pixels.len();
            self.aux.get_or_insert_with(|| vec![fz_core::RawAux::default(); npx])[start..start + a.len()].copy_from_slice(&a);
        }
        self.next_row += rows;
        let finished = self.next_row >= th;
        Ok(SliceInfo {
            fraction: self.fraction(),
            preview_done: true,
            finished,
        })
    }
}

// ------------------------------------------------------------------------------------------------
// Rechnung aufsetzen: GPU (Leiter, Kernel bereit?) oder CPU

/// Was gerechnet werden soll.
pub(crate) struct UnitSpec<'a> {
    pub loc: &'a Location,
    /// Größe des ganzen Bildes
    pub w: u32,
    pub h: u32,
    /// Ausschnitt `(x, y, w, h)`; `None` = ganzes Bild
    pub tile: Option<(u32, u32, u32, u32)>,
    pub path: Path,
    /// Deep-Weg: Plan und Arbeitsort (`Some` genau bei `Path::Deep`).
    pub deep: Option<&'a crate::refs::DeepView>,
    pub entry: Option<Arc<crate::refs::RefEntry>>,
    pub want_de: bool,
    pub progressive: bool,
    /// Geschätzte Iterationen je Pixel (Leiter)
    pub iters: f64,
    pub cpu_target_ms: f64,
    pub force_cpu: bool,
    /// Auf einen noch nicht übersetzten Kernel warten (statt CPU)?
    pub allow_wait: bool,
    /// Auf integrierten GPUs in Bändern rechnen (nur die interaktive Ansicht).
    pub bands: bool,
    /// P5: Innenerkennung (Deep-Weg K1/K2; `Worker::interior_for`).
    pub interior: bool,
    /// P5 §5: Stripe-Färbung (Zusatzkanal; Deep-Weg K1/K2; `Worker::stripe_for`).
    pub stripe: Option<fz_core::stripe::StripeParams>,
}

pub(crate) struct Made {
    pub unit: Unit,
    pub number_type: String,
    pub on_gpu: bool,
    /// Kernel, der noch übersetzt wird (die Rechnung läuft solange auf der CPU)
    pub pending_kernel: Option<fz_gpu::KernelKey>,
    pub table_ms: f32,
    pub note: Option<String>,
}

#[allow(clippy::large_enum_variant)]
pub(crate) enum MakeResult {
    Made(Made),
    WaitKernel(fz_gpu::KernelKey),
}

impl crate::worker::Worker {
    /// Legt die Rechnung an: GPU, wenn verfügbar, der Weg passt und der Kernel übersetzt ist;
    /// sonst CPU (bzw. Warten auf den Kernel, wenn `allow_wait`).
    pub fn make_unit(
        &mut self,
        spec: &UnitSpec,
        mut recycle: Option<FrameJob>,
    ) -> Result<MakeResult, String> {
        use crate::compile::{KState, std_key};
        let loc = spec.loc;
        let (w, h) = (spec.w.max(1), spec.h.max(1));
        let (tx, ty_, tw, th) = spec.tile.unwrap_or((0, 0, w, h));
        let frame = FrameSpec {
            location: loc,
            width: w,
            height: h,
            want_de: spec.want_de,
        };
        if spec.path == Path::Deep && (spec.entry.is_none() || spec.deep.is_none()) {
            return Err(tr("Deep-Weg ohne Referenz").into());
        }
        // P4-C4: gedrehte Betragsformeln (φ ≠ 0) rechnen tief nur auf der CPU (eigener Referenzsatz)
        let gpu_deep_ok = spec.deep.is_some_and(|d| fz_gpu::supports_deep_plan(&d.plan)) && !fz_core::rotfold::active(loc);
        let try_gpu = !spec.force_cpu
            && self.gpu_on().is_some()
            && self.compiler.is_some()
            && (if spec.path == Path::Deep { gpu_deep_ok } else { std_f32_ok(loc, h) });
        let mut pending = None;
        let mut note = None;
        let mut table_ms = 0.0f32;
        if try_gpu {
            let r = self.gpu.clone().expect("gpu_on");
            let compiler = self.compiler.clone().expect("compiler");
            let spacing_log2 = match spec.deep {
                Some(d) => loc.spacing(h).log2_abs().min(d.work.spacing(h).log2_abs()),
                None => loc.spacing(h).log2_abs(),
            };
            let mut ty = None;
            let mut tables = Vec::new();
            let key = match spec.path {
                Path::Deep => {
                    let dv = spec.deep.expect("Deep-Weg");
                    let cf = dv.plan.formula;
                    let bla_ok = cf.info().bla && fz_core::bla::supports_bla(cf);
                    let mut t = fz_gpu::choose_number_type(&fz_gpu::LadderInput {
                        spacing_log2,
                        iters_per_pixel: Some(spec.iters),
                        bla_available: bla_ok,
                        quality: false,
                    });
                    // Einstellung „Tiefzoom: Schnell“ (EngineSettings::fast_deep_zoom)
                    if self.settings.fast_deep_zoom
                        && t == fz_gpu::BLA_TIER
                        && fz_gpu::forced_number_type().is_none()
                    {
                        t = NumType::F32rBla;
                    }
                    if spacing_log2 < t.min_spacing_log2() {
                        t = NumType::F32r;
                    }
                    // P4-C1: allgemeiner Deep-Weg (K4/K5) immer in dfexp, ohne Sprungtabelle
                    if dv.plan.is_generic() || dv.plan.is_trans() || dv.plan.is_two() || dv.plan.is_c4() {
                        t = NumType::Dfexp;
                    }
                    if t.has_bla() {
                        let e = spec.entry.as_ref().expect("Referenz");
                        let t0 = Instant::now();
                        let dc = dv.dc_max(loc, w, h, &e.r);
                        let (tb, _) = e.tables(t.bla_epsilon_log2(), dc, &self.pool);
                        table_ms += t0.elapsed().as_secs_f32() * 1e3;
                        if tb.iter().all(|t| t.is_none()) {
                            t = t.without_bla();
                        }
                        tables = tb;
                    }
                    ty = Some(t);
                    crate::compile::deep_key_fx(&dv.plan, t, spec.want_de, fz_gpu::DeepFx { interior: spec.interior, stripe: spec.stripe.is_some() })
                }
                Path::Standard => std_key(loc, spec.want_de),
            };
            match compiler.request(key) {
                KState::Ready => {
                    let desc = match spec.path {
                        Path::Deep => {
                            let e = spec.entry.as_ref().expect("Referenz");
                            let dv = spec.deep.expect("Deep-Weg");
                            match e.gpu_ref(&r, &tables) {
                                Ok(dref) => Some(fz_gpu::FrameDesc {
                                    location: loc.clone(),
                                    width: w,
                                    height: h,
                                    tile: spec.tile.map(|(x, y, w, h)| fz_gpu::Tile { x, y, w, h }),
                                    path: fz_gpu::PathSpec::Deep {
                                        reference: dref,
                                        number_type: ty,
                                        iters_hint: Some(spec.iters),
                                        quality: false,
                                    },
                                    distance_estimation: spec.want_de,
                                    progressive: spec.progressive,
                                    ref_offset: Some(e.r.offset_from(&dv.work)),
                                    deep: Some({
                                        let mut d = fz_gpu::DeepMapDesc::new(&dv.plan, loc, &dv.work);
                                        d.fx.interior = spec.interior;
                                        d.fx.stripe = spec.stripe.is_some();
                                        d.stripe = spec.stripe.unwrap_or_default();
                                        d
                                    }),
                                }),
                                Err(err) => {
                                    self.on_gpu_error(&err);
                                    note = Some(format!("GPU: {err}"));
                                    None
                                }
                            }
                        }
                        Path::Standard => {
                            let mut d = fz_gpu::FrameDesc::standard(loc, w, h);
                            d.tile = spec.tile.map(|(x, y, w, h)| fz_gpu::Tile { x, y, w, h });
                            d.distance_estimation = spec.want_de;
                            d.progressive = spec.progressive;
                            Some(d)
                        }
                    };
                    // Integrierte GPU: ganzes Bild in Bändern (siehe [`TiledGpu`])
                    let banded = spec.bands
                        && self.integrated
                        && spec.tile.is_none()
                        && (w as u64 * h as u64) > BAND_MAX_PX;
                    if let Some(desc) = desc.as_ref().filter(|_| banded) {
                        let bands = bands_for(w, h, BAND_MAX_PX);
                        let mut units = Vec::with_capacity(bands.len());
                        let mut recycle = recycle.take();
                        let mut failed = None;
                        for &(y, bh) in &bands {
                            let mut d = desc.clone();
                            d.tile = Some(fz_gpu::Tile { x: 0, y, w, h: bh });
                            match r.create_job(&d, recycle.take()) {
                                Ok(job) => {
                                    let ty = job.number_type();
                                    units.push(GpuUnit::new(job, ty));
                                }
                                Err(err) => {
                                    failed = Some(err);
                                    break;
                                }
                            }
                        }
                        match failed {
                            None => {
                                let t = TiledGpu::new(units, bands, w, h);
                                let number_type = t
                                    .ty()
                                    .map_or("f32".to_string(), |t| tr(t.name_de()).to_string())
                                    + spec.deep.map_or("", |d| d.label());
                                return Ok(MakeResult::Made(Made {
                                    unit: Unit::Tiled(t),
                                    number_type,
                                    on_gpu: true,
                                    pending_kernel: None,
                                    table_ms,
                                    note: None,
                                }));
                            }
                            Some(err) => {
                                self.on_gpu_error(&err);
                                note = Some(format!("GPU: {err}"));
                            }
                        }
                    } else if let Some(desc) = desc {
                        match r.create_job(&desc, recycle.take()) {
                            Ok(job) => {
                                let ty = job.number_type();
                                let number_type = ty
                                    .map_or("f32".to_string(), |t| tr(t.name_de()).to_string())
                                    + spec.deep.map_or("", |d| d.label());
                                return Ok(MakeResult::Made(Made {
                                    unit: Unit::Gpu(GpuUnit::new(job, ty)),
                                    number_type,
                                    on_gpu: true,
                                    pending_kernel: None,
                                    table_ms,
                                    note: None,
                                }));
                            }
                            Err(err) => {
                                self.on_gpu_error(&err);
                                note = Some(format!("GPU: {err}"));
                            }
                        }
                    }
                }
                KState::Pending => {
                    if spec.allow_wait {
                        return Ok(MakeResult::WaitKernel(key));
                    }
                    pending = Some(key);
                    note = Some(tr("GPU-Kernel wird übersetzt, vorerst CPU").to_string());
                }
                KState::Failed(e) => {
                    note = Some(trf!("GPU-Kernel nicht verfügbar: {}", e));
                }
            }
        }
        // CPU
        // P4-C1: allgemeiner Deep-Weg (K4/K5) über `GenericContext`
        let generic = match (spec.path, spec.entry.as_ref().and_then(|e| e.r.generic.clone())) {
            (Path::Deep, Some(set)) if fz_core::hpstep::supported(set.formula) => {
                let t0 = Instant::now();
                let ctx = GenericContext::new(&frame, set, GenericOptions::default());
                table_ms += t0.elapsed().as_secs_f32() * 1e3;
                Some(Arc::new(ctx))
            }
            _ => None,
        };
        // P4-C2: K7 über `TransContext`
        let trans = match (spec.path, spec.entry.as_ref().and_then(|e| e.r.generic.clone())) {
            (Path::Deep, Some(set)) if fz_core::hp_trans::supported(set.formula) => {
                let t0 = Instant::now();
                let ctx = TransContext::new(&frame, set, TransOptions::default());
                table_ms += t0.elapsed().as_secs_f32() * 1e3;
                Some(Arc::new(ctx))
            }
            _ => None,
        };
        // P4-C3: K6/K8 über `TwoContext` (Nachreferenzen im Kontext), Sierpiński ohne Referenz
        let two = match (spec.path, spec.entry.as_ref().and_then(|e| e.r.generic.clone())) {
            (Path::Deep, Some(set)) if fz_core::hp_two::supported(set.formula) => {
                let t0 = Instant::now();
                let ctx = TwoContext::new(&frame, set, TwoOptions::default());
                table_ms += t0.elapsed().as_secs_f32() * 1e3;
                Some(Arc::new(ctx))
            }
            _ => None,
        };
        let sierpinski = match spec.path {
            Path::Deep if loc.formula == fz_core::FormulaId::Sierpinski => Some(Arc::new(SierpinskiContext::new(&frame))),
            _ => None,
        };
        // P4-C4: Lyapunov, Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid über `C4Context`
        let c4 = match (spec.path, spec.entry.as_ref().and_then(|e| e.r.generic.clone())) {
            (Path::Deep, Some(set)) if fz_core::render::c4::handles_set(&set) => {
                let t0 = Instant::now();
                let ctx = C4Context::for_set(&frame, set);
                table_ms += t0.elapsed().as_secs_f32() * 1e3;
                ctx.map(Arc::new)
            }
            _ => None,
        };
        let deep = match spec.path {
            Path::Deep if generic.is_some() || trans.is_some() || two.is_some() || sierpinski.is_some() || c4.is_some() => None,
            Path::Deep => {
                let e = spec.entry.as_ref().expect("Referenz");
                let dv = spec.deep.expect("Deep-Weg");
                let t0 = Instant::now();
                let prepared = e.prepared(&self.pool);
                let dc = dv.dc_max(loc, w, h, &e.r);
                // K5: BLA lohnt auf der CPU erst ab etwa 3.000 Iterationen je Pixel (bei 1e12 mit
                // 2.000 war es 0,8× so schnell)
                let (tb, _) = if spec.iters >= CPU_BLA_MIN_ITERS {
                    e.tables(
                        fz_core::bla::BlaOptions::CPU_F64.epsilon_log2,
                        dc,
                        &self.pool,
                    )
                } else {
                    (Vec::new(), false)
                };
                let ctx = self.pool.install(|| {
                    DeepContext::with_options(
                        &frame,
                        &e.r,
                        DeepOptions {
                            work: Some(&dv.work),
                            prepared: Some(prepared),
                            bla: tb.iter().map(|t| t.as_deref()).collect(),
                            interior: spec.interior,
                            stripe: spec.stripe,
                            ..Default::default()
                        },
                    )
                });
                table_ms += t0.elapsed().as_secs_f32() * 1e3;
                Some(Arc::new(ctx))
            }
            Path::Standard => None,
        };
        let tile = Tile {
            x0: tx,
            y0: ty_,
            w: tw.max(1),
            h: th.max(1),
            step: 1,
        };
        let u = CpuUnit::new(
            loc.clone(),
            w,
            h,
            tile,
            spec.want_de,
            deep,
            spec.progressive,
            spec.cpu_target_ms,
        );
        let u = match generic {
            Some(g) => u.with_generic(g),
            None => u,
        };
        let u = match trans {
            Some(g) => u.with_trans(g),
            None => u,
        };
        let u = match two {
            Some(g) => u.with_two(g),
            None => u,
        };
        let u = match sierpinski {
            Some(g) => u.with_sierpinski(g),
            None => u,
        };
        let u = match c4 {
            Some(g) => u.with_c4(g),
            None => u,
        };
        let mut number_type = u.number_type() + spec.deep.map_or("", |d| d.label());
        if spec.path == Path::Standard && !std_f64_ok(loc, h) {
            number_type.push_str(tr(" (Grenze)"));
        }
        Ok(MakeResult::Made(Made {
            unit: Unit::Cpu(u),
            number_type,
            on_gpu: false,
            pending_kernel: pending,
            table_ms,
            note,
        }))
    }
}
