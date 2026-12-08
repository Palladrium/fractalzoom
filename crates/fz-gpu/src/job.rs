//! Bildauftrag ([`FrameJob`]) und Scheduler ([`GpuRenderer::step`]), ADR 002:
//!
//! - Pixelzustand im Puffer, Iterationsbudget im Uniform, jede Shader-Schleife durch das Budget
//!   begrenzt;
//! - Kompaktierung (aktive Pixel als Liste, Überlebende per atomicAdd in die nächste Liste);
//! - höchstens 2 Submits in der Schlange; pro Submit werden 32 Byte Zähler (+ 16 Byte Zeitstempel)
//!   gelesen; fertig, wenn die Liste der letzten Phase leer ist;
//! - Regler auf GPU-Zeitstempeln (sonst Wanduhr): Ziel 65 % der Zielzeit (die Arbeit pro Schritt
//!   schwankt bei gleichem Budget bis zum Doppelten), Faktor 0,5–1,5 (2 bzw. 4 im Anlauf), halbieren
//!   über 150 ms, Abbruch über 500 ms;
//! - Startbudget jeder Phase aus dem gemessenen Durchsatz (¼ der Zielzeit); zu Beginn eines Auftrags
//!   nur aus einem früheren Auftrag mit demselben Kernel **und derselben Referenz** ([`RateKey`]),
//!   sonst die vorsichtige Anlaufregel (≤ 200 Schritte, ≤ 819.200 Pixel-Schritte);
//! - progressiv: erst jedes 4. Pixel in x und y (1/16), dann der Rest – in Teilen, die nacheinander
//!   an die aktive Liste angehängt werden, damit je Dispatch höchstens etwa [`ACTIVE_CHUNK`] Pixel
//!   aktiv sind (sonst kostet bei 4K schon ein Schritt je Dispatch mehr als die Zielzeit).

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use fz_core::{CFexp, ComputePath, FormulaId, Location, RawImage, RawPixel};

use crate::codegen::{DeepFx, GpuMap, KernelKey};
use crate::ir;
use crate::numtype::{LadderInput, NumType, OrbitFormat, choose_number_type};
use crate::reference::{DeepReference, GpuOrbit};
use crate::renderer::map_read;
use crate::{GpuError, GpuRenderer};

/// Rechenweg eines Auftrags.
#[derive(Clone, Debug)]
pub enum PathSpec {
    /// Perturbation + Rebasing (+ BLA) mit einer hochgeladenen Referenz (Parameterebene).
    Deep {
        reference: Arc<DeepReference>,
        /// Zahlentyp erzwingen (`None`: Leiter nach ADR 002).
        number_type: Option<NumType>,
        /// Geschätzte Iterationen pro Pixel (für die Leiter; aus dem vorigen Bild).
        iters_hint: Option<f64>,
        /// Qualitätsstufe (dfexp).
        quality: bool,
    },
    /// Direkte Iteration in f32 (alle Formeln, Julia-Modus).
    Standard,
}

/// Ausschnitt des Gesamtbildes (Pixel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Beschreibung eines Bildauftrags.
#[derive(Clone, Debug)]
pub struct FrameDesc {
    pub location: Location,
    /// Größe des Gesamtbildes (bestimmt Pixelabstand und Mitte).
    pub width: u32,
    pub height: u32,
    /// Nur diesen Ausschnitt rechnen (`None`: ganzes Bild).
    pub tile: Option<Tile>,
    pub path: PathSpec,
    /// Distanzschätzung (nur Mandelbrot/Multibrot, Parameterebene).
    pub distance_estimation: bool,
    /// Erst 1/16 der Pixel (Vorschau), dann den Rest.
    pub progressive: bool,
    /// `C_ref − Mitte` für dieses Bild (`None`: `orbit.ref_offset`). Bei Wiederverwendung einer
    /// Referenz für eine neue Ansicht muss die Engine den neuen Versatz setzen. Mit [`DeepMapDesc`]:
    /// Referenzpunkt − Mitte des **Arbeitsorts**.
    pub ref_offset: Option<CFexp>,
    /// Deep-Weg mit Pixelabbildung (ADR 005): Julia-Modus, Kehrwert-Mandelbrot, Lambda. `None`:
    /// Parameterebene wie V1.
    pub deep: Option<DeepMapDesc>,
}

/// Pixelabbildung eines Deep-Auftrags (ADR 005, `fz_core::paramap`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeepMapDesc {
    pub map: GpuMap,
    /// Formel des Rechenwegs (Kehrwert/Lambda: Mandelbrot).
    pub formula: FormulaId,
    /// Zoom und Drehung, in denen der Pixelversatz entsteht: Param/Julia der Arbeitsort
    /// (Lambda-Julia: `δw = −k·δz`), Kehrwert/Lambda der Ort selbst (`δp`).
    pub zoom_log2: f64,
    pub rotation_deg: f64,
    /// Lambda-Julia: `k` (Fluchttest `z = ½ − w/k`).
    pub k: (f64, f64),
    /// P5: Zusatzmerkmale des Kernels (Innenerkennung, Stripe); Standard: keine.
    pub fx: DeepFx,
    /// P5 §5: Rechenparameter der Stripe-Färbung (nur mit `fx.stripe`).
    pub stripe: fz_core::stripe::StripeParams,
}

impl DeepMapDesc {
    /// Aus dem Plan des CPU-Kerns, dem Ort und dem Arbeitsort.
    pub fn new(plan: &fz_core::DeepPlan, loc: &Location, work: &Location) -> DeepMapDesc {
        let map = GpuMap::of(plan);
        let px = match map {
            GpuMap::Inverse | GpuMap::Lambda => loc,
            _ => work,
        };
        DeepMapDesc {
            map,
            formula: plan.formula,
            zoom_log2: px.zoom_log2,
            rotation_deg: px.rotation_deg,
            k: loc.julia.unwrap_or((1.0, 0.0)),
            fx: DeepFx::default(),
            stripe: fz_core::stripe::StripeParams::default(),
        }
    }
}

impl FrameDesc {
    /// Deep-Weg mit Leiter, progressiv.
    pub fn deep(location: &Location, width: u32, height: u32, reference: Arc<DeepReference>) -> FrameDesc {
        FrameDesc {
            location: location.clone(),
            width,
            height,
            tile: None,
            path: PathSpec::Deep { reference, number_type: None, iters_hint: None, quality: false },
            distance_estimation: false,
            progressive: true,
            ref_offset: None,
            deep: None,
        }
    }

    /// Standard-Weg, progressiv.
    pub fn standard(location: &Location, width: u32, height: u32) -> FrameDesc {
        FrameDesc {
            location: location.clone(),
            width,
            height,
            tile: None,
            path: PathSpec::Standard,
            distance_estimation: false,
            progressive: true,
            ref_offset: None,
            deep: None,
        }
    }
}

/// Phase eines Auftrags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobPhase {
    /// Vorschau: jedes 4. Pixel in x und y.
    Preview,
    /// Alle (übrigen) Pixel.
    Main,
    Done,
}

/// Stand eines Auftrags nach [`GpuRenderer::step`].
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub phase: JobPhase,
    pub done_pixels: u64,
    pub total_pixels: u64,
    /// Die Vorschau (1/16) ist vollständig.
    pub preview_done: bool,
    pub finished: bool,
    pub submits: u32,
    /// Summe und Maximum der gemessenen Submit-Zeiten (GPU-Zeitstempel, sonst Wanduhr).
    pub gpu_ms_total: f64,
    pub gpu_ms_max: f64,
    pub last_submit_ms: f64,
    /// Budget (Schritte pro Pixel und Dispatch) für den nächsten Submit.
    pub budget: u32,
    /// Langsame (floatexp-)Schritte bisher (Diagnose; nur Deep-Typen mit Umskalierung).
    pub slow_steps: u32,
    pub number_type: Option<NumType>,
    /// Zeit gemessen mit GPU-Zeitstempeln.
    pub timestamps: bool,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        if self.total_pixels == 0 { 1.0 } else { self.done_pixels as f32 / self.total_pixels as f32 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Params {
    /// tile_w, tile_h, tile_x, tile_y, full_w, full_h, maxiter, budget, last, flags, min_level,
    /// nlevels, seq_len, pass_count, pass_mode, pad
    pub u: [u32; 16],
    pub sp: [f32; 4],
    pub rot: [f32; 4],
    pub roff: [f32; 4],
    pub center: [f32; 4],
    pub jc: [f32; 4],
    pub prm: [f32; 4],
    pub esc: [f32; 4],
    pub ie: [i32; 4],
    pub seq: [u32; 8],
    pub bla: [u32; 64],
    /// Referenzsatz: Start der 2. Spur, letzter Index, Ebenen, unterste Ebene (common.wgsl `tr`)
    pub tr: [u32; 4],
    /// Rebasing-Index (`rb.x`)
    pub rb: [u32; 4],
    /// Lambda-Julia: 1/k
    pub lam: [f32; 4],
    pub bla1: [u32; 64],
    /// P5: Strom (avail, final), Rücksprungziel der Zyklus-Schleife, frei (common.wgsl `st`)
    pub st: [u32; 4],
    /// P5: Δ der Zyklus-Schleife (Mantissen hi/lo) und Exponenten
    pub lpm: [f32; 4],
    pub lpe: [i32; 4],
    /// P5: Stripe-Parameter (s, 1 − α, α, frei)
    pub sx: [f32; 4],
}

const OFF_BUDGET: u64 = 28;
/// `pass_count`, `pass_mode`, `pad0` (Teil k | nb << 16) hintereinander
const OFF_PASS_COUNT: u64 = 52;
const OFF_PASS_MODE: u64 = 56;
const RING: usize = 3;
/// Höchstens so viele aktive Pixel je Dispatch (Richtwert). Jeder Dispatch kostet je aktivem Pixel
/// etwa so viel wie 50 Iterationsschritte (Zustand laden/speichern, Pixelort, Kompaktierung; RTX 3060
/// ≈ 1,5 ns). Bei 4K (7,8 Mio. Pixel im Hauptdurchgang) passte schon Budget 1 nicht mehr in die
/// Zielzeit: 650 statt 4.000–7.000 Pixel-Schritte je µs, die Ansicht war pro Pixel 4,5× langsamer als
/// der Export in Kacheln. Darum läuft der Rest (nach der Vorschau) in Teilen von etwa dieser Größe,
/// die nacheinander an die aktive Liste angehängt werden (`pass_mode` 3, util.wgsl).
pub const ACTIVE_CHUNK: u32 = 1 << 20;
const STAGE: u64 = 64;
/// Schlüssel des Durchsatz-Gedächtnisses: Kernel und Referenz (Kennung der [`DeepReference`], 0 im
/// Standard-Weg). Ein Auftrag übernimmt nur einen Durchsatz, der mit derselben Referenz gemessen wurde.
pub(crate) type RateKey = (KernelKey, u64);

/// Höchstzahl gespeicherter Durchsätze (danach wird das Gedächtnis geleert).
const RATES_MAX: usize = 256;

/// Harte Grenze pro Submit (ADR 002).
pub const HARD_MS: f64 = 500.0;
/// Über dieser Zeit wird das Budget halbiert.
pub const HALVE_MS: f64 = 150.0;

struct InFlight {
    slot: usize,
    idx: wgpu::SubmissionIndex,
    flag: Arc<AtomicU8>,
    t_submit: Instant,
    budget: u32,
    pass: u32,
    /// aktive Pixel zu Beginn (Schätzung, für den Durchsatz)
    active_est: u32,
}

/// Ein Bildauftrag auf der GPU (Puffer, Pipeline, Reglerzustand). Siehe [`GpuRenderer::step`].
pub struct FrameJob {
    pub(crate) key: KernelKey,
    rate_key: RateKey,
    pipeline: Arc<wgpu::ComputePipeline>,
    ty: Option<NumType>,
    pub(crate) tile_w: u32,
    pub(crate) tile_h: u32,
    npix: u32,
    maxiter: u32,
    params_buf: wgpu::Buffer,
    state_buf: wgpu::Buffer,
    pub(crate) out_buf: wgpu::Buffer,
    /// P5 §5: Zusatzkanal (`RawAux` je Pixel), nur bei Stripe-Kerneln.
    pub(crate) aux_buf: Option<wgpu::Buffer>,
    lists: [wgpu::Buffer; 2],
    ctr_buf: wgpu::Buffer,
    ind_buf: wgpu::Buffer,
    iter_bg: [wgpu::BindGroup; 2],
    util_bg: [wgpu::BindGroup; 2],
    staging: Vec<wgpu::Buffer>,
    qs: Option<wgpu::QuerySet>,
    resolve: wgpu::Buffer,
    _orbit: Option<Arc<GpuOrbit>>,
    progressive: bool,
    // Regler und Ablauf
    in_flight: VecDeque<InFlight>,
    parity: usize,
    phase: JobPhase,
    pass_id: u32,
    need_init: bool,
    first: bool,
    budget: u32,
    budget_written: u32,
    active: u32,
    done: u32,
    slow: u32,
    submits: u32,
    issued: u64,
    gpu_ms_total: f64,
    gpu_ms_max: f64,
    last_ms: f64,
    last_done_time: Option<Instant>,
    /// kleinster gemessener Durchsatz (Pixel-Schritte pro ms) bei ausgelasteten Submits dieses
    /// Auftrags; Startwert aus einem früheren Auftrag mit demselben Kernel und derselben Referenz
    rate: Option<f64>,
    target_ms: f64,
    aborted: Option<GpuError>,
    forced_budget: Option<u32>,
    /// (Budget, aktive Pixel vorher, ms) je ausgewertetem Submit (Diagnose)
    log: Vec<(u32, u32, f64)>,
    /// Hauptdurchgang (progressiv) in `sub_total` Teilen; der nächste anzuhängende ist `sub_next`.
    sub_total: u32,
    sub_next: u32,
    /// P5 §8: Präfix-Strom der Referenz (Uniform vor jedem Submit nachführen) und geschriebene Version.
    stream: Option<Arc<crate::stream::GpuStream>>,
    stream_ver: u64,
    /// P5 §8: Auswertungen ohne neue fertige Pixel in Folge (Vorschau, deren Rest geparkt ist).
    stall: u32,
}

impl FrameJob {
    /// Breite und Höhe dieses Auftrags (Kachel).
    pub fn size(&self) -> (u32, u32) {
        (self.tile_w, self.tile_h)
    }
    pub fn number_type(&self) -> Option<NumType> {
        self.ty
    }
    pub fn kernel_key(&self) -> KernelKey {
        self.key
    }
    pub fn phase(&self) -> JobPhase {
        self.phase
    }
    /// Nur für Tests und Messungen: festes Budget (Schritte pro Pixel und Dispatch) statt Regler.
    /// Achtung: ein zu großes Budget kann einen Submit beliebig lang machen.
    #[doc(hidden)]
    pub fn force_budget(&mut self, budget: Option<u32>) {
        self.forced_budget = budget;
    }

    /// Nur für Tests: Zahl der Teile des Hauptdurchgangs (progressiv) vorgeben, statt sie aus
    /// [`ACTIVE_CHUNK`] abzuleiten. Wirkt nur, solange noch kein Teil angehängt ist.
    #[doc(hidden)]
    pub fn force_sub_passes(&mut self, nb: u32) {
        if self.sub_next == 0 {
            self.sub_total = nb.clamp(1, self.tile_h.div_ceil(4).min(0xffff));
        }
    }

    /// Diagnose: (Budget, aktive Pixel vorher, ms) je ausgewertetem Submit.
    #[doc(hidden)]
    pub fn submit_log(&self) -> &[(u32, u32, f64)] {
        &self.log
    }

    pub fn is_finished(&self) -> bool {
        self.phase == JobPhase::Done
    }

    /// P5 §8: Rechnet der Auftrag aus einem noch offenen Strom?
    pub fn streaming(&self) -> bool {
        self.stream.as_ref().is_some_and(|s| !s.is_final())
    }

    fn progress(&self, ts: bool) -> Progress {
        Progress {
            phase: self.phase,
            done_pixels: self.done as u64,
            total_pixels: self.npix as u64,
            preview_done: self.phase != JobPhase::Preview,
            finished: self.phase == JobPhase::Done,
            submits: self.submits,
            gpu_ms_total: self.gpu_ms_total,
            gpu_ms_max: self.gpu_ms_max,
            last_submit_ms: self.last_ms,
            budget: self.budget,
            slow_steps: self.slow,
            number_type: self.ty,
            timestamps: ts,
        }
    }

    /// Zahl der Pixel der aktuellen Phase.
    fn pass_count(&self) -> (u32, u32) {
        let w = self.tile_w;
        let h = self.tile_h;
        let pw = w.div_ceil(4);
        let ph = h.div_ceil(4);
        match (self.progressive, self.phase) {
            (false, _) => (0, self.npix),
            (true, JobPhase::Preview) => (1, pw * ph),
            _ => (2, self.npix - pw * ph),
        }
    }

    /// Hauptdurchgang im Teilbetrieb (progressiv): Pixel werden in Teilen angehängt.
    fn banded(&self) -> bool {
        self.progressive && self.phase == JobPhase::Main
    }

    /// Pixel des Teils `k` von `sub_total` (Streifen zu 4 Zeilen mit `s % nb == k`, ohne Vorschaupixel).
    fn sub_count(&self, k: u32) -> u32 {
        sub_pass_count(self.tile_w, self.tile_h, k, self.sub_total)
    }
}

/// Pixel des Teils `k` von `nb` im Hauptdurchgang: die Streifen zu 4 Zeilen mit `s % nb == k`, ohne die
/// Vorschaupixel (jedes 4. in x und y). Gegenstück zu `init_list`, `pass_mode` 3 (util.wgsl).
pub(crate) fn sub_pass_count(w: u32, h: u32, k: u32, nb: u32) -> u32 {
    let pw = w.div_ceil(4);
    let stripes = h.div_ceil(4);
    let nb = nb.max(1);
    let mut n = 0u32;
    let mut s = k;
    while s < stripes {
        let rows = (h - 4 * s).min(4);
        n += rows * w - pw;
        s += nb;
    }
    n
}

/// Zahl der Teile für den Hauptdurchgang eines Bildes `w × h` (je höchstens etwa [`ACTIVE_CHUNK`] Pixel).
pub(crate) fn sub_pass_total(w: u32, h: u32) -> u32 {
    let rest = w as u64 * h as u64 - w.div_ceil(4) as u64 * h.div_ceil(4) as u64;
    let nb = rest.div_ceil(ACTIVE_CHUNK as u64).max(1);
    nb.min(h.div_ceil(4) as u64).min(0xffff) as u32
}

fn split_df(v: f64) -> (f32, f32) {
    let h = v as f32;
    (h, (v - h as f64) as f32)
}

fn groups(n: u32) -> [u32; 3] {
    let g = n.div_ceil(64);
    if g == 0 {
        [0, 1, 1]
    } else {
        let gx = g.min(32768);
        [gx, g.div_ceil(gx), 1]
    }
}

/// Flucht-Parameter (R², ln R, 1/ln d, d) einer Formel.
fn escape_params(f: FormulaId, loc: &Location) -> [f32; 4] {
    let info = f.info();
    let r = info.bailout.max(1.0001);
    let r2 = if f == FormulaId::Sierpinski { 127.0 } else { r * r };
    // Glynn: Exponent; P4-C4: Magnet-Potenz b, Newton-Hybrid nach Fahrplan (`effective_degree`)
    let d = f.effective_degree(&loc.params);
    let inv = if d > 1.0 { 1.0 / d.ln() } else { 0.0 };
    [r2 as f32, r.ln() as f32, inv as f32, d as f32]
}

impl GpuRenderer {
    /// Legt einen Auftrag an (Puffer, Pipeline; übersetzt den Kernel beim ersten Gebrauch).
    /// `recycle`: ein fertiger oder verworfener Auftrag, dessen Puffer wiederverwendet werden,
    /// wenn sie groß genug sind (spart Allokationen beim Bedienen).
    pub fn create_job(&self, desc: &FrameDesc, recycle: Option<FrameJob>) -> Result<FrameJob, GpuError> {
        self.check_lost()?;
        let loc = &desc.location;
        let f = loc.formula;
        let info = f.info();
        let tile = desc.tile.unwrap_or(Tile { x: 0, y: 0, w: desc.width, h: desc.height });
        if tile.w == 0 || tile.h == 0 || tile.x + tile.w > desc.width || tile.y + tile.h > desc.height {
            return Err(GpuError::Invalid(format!("Kachel {tile:?} außerhalb {}×{}", desc.width, desc.height)));
        }
        let npix64 = tile.w as u64 * tile.h as u64;
        if npix64 > (u32::MAX / 2) as u64 {
            return Err(GpuError::Unsupported(fz_i18n::tr("Kachel zu groß").into()));
        }
        let npix = npix64 as u32;
        let julia = loc.julia.is_some() && info.julia_capable;
        let dm = desc.deep.filter(|_| matches!(desc.path, PathSpec::Deep { .. }));
        let map = dm.map_or(GpuMap::Param, |d| d.map);
        // Formel des Rechenwegs (K3: Mandelbrot)
        let f = dm.map_or(f, |d| d.formula);
        let info = f.info();
        let spacing = match dm {
            Some(d) => {
                let mut l = loc.clone();
                l.zoom_log2 = d.zoom_log2;
                l.spacing(desc.height)
            }
            None => loc.spacing(desc.height),
        };
        let spacing_log2 = spacing.log2_abs().min(loc.spacing(desc.height).log2_abs());
        let de_ok = ir::de_degree(f).is_some() && map == GpuMap::Param;
        let want_de = desc.distance_estimation && de_ok;
        let (key, ty, orbit, ref_offset, ref_id) = match &desc.path {
            PathSpec::Standard => (KernelKey::Standard { formula: f, julia, de: want_de && !julia }, None, None, CFexp::ZERO, 0),
            // P4-C1: allgemeiner Deep-Weg (K4/K5): immer dfexp, eigener Kernel (generic.rs)
            PathSpec::Deep { reference, .. } if reference.is_generic() => {
                let gref = reference.generic.as_ref().expect("allgemein");
                if gref.set.formula != f || !crate::generic::supports_map(f, map) {
                    return Err(GpuError::Invalid("allgemeiner Referenzsatz passt nicht zu Formel/Abbildung".into()));
                }
                let g = gref.gpu(self)?;
                let roff = desc.ref_offset.unwrap_or(reference.orbit.ref_offset);
                (KernelKey::Deep { formula: f, ty: NumType::Dfexp, de: false, map }, Some(NumType::Dfexp), Some(g), roff, reference.id)
            }
            PathSpec::Deep { reference, number_type, iters_hint, quality } => {
                if info.path != ComputePath::Deep {
                    return Err(GpuError::Unsupported(format!("{}: kein Deep-Weg", f.key())));
                }
                if julia != map.is_julia() && map != GpuMap::LambdaJulia {
                    return Err(GpuError::Unsupported("Julia-Modus ohne passende Abbildung (DeepMapDesc)".into()));
                }
                if map.is_julia() != (reference.track_count() == 2) {
                    return Err(GpuError::Invalid("Referenzsatz passt nicht zum Modus (Julia: zwei Spuren)".into()));
                }
                if reference.formula() != f {
                    return Err(GpuError::Invalid("Referenz gehört zu einer anderen Formel".into()));
                }
                let bla_ok = reference.has_bla() && info.bla;
                let mut ty = number_type.unwrap_or_else(|| {
                    choose_number_type(&LadderInput {
                        spacing_log2,
                        iters_per_pixel: *iters_hint,
                        bla_available: bla_ok,
                        quality: *quality,
                    })
                });
                if ty.has_bla() && !bla_ok {
                    ty = ty.without_bla();
                }
                if spacing_log2 < ty.min_spacing_log2_for(map.is_julia()) {
                    if number_type.is_some() {
                        log::warn!("{}: Pixelabstand 2^{spacing_log2:.1} zu klein, nehme f32r", ty.key());
                    }
                    ty = NumType::F32r;
                }
                let fx = dm.map_or(DeepFx::default(), |d| d.fx);
                // P5 §5: Stripe braucht den Orbit mit Präfixsummen (nicht im Strom)
                let fx = DeepFx { stripe: fx.stripe && reference.stream().is_none(), ..fx };
                let g = if fx.stripe {
                    reference.gpu_stripe(self, ty.orbit_format(), dm.map(|d| d.stripe).unwrap_or_default().sanitized())?
                } else {
                    reference.gpu(self, ty.orbit_format())?
                };
                let roff = desc.ref_offset.unwrap_or(reference.orbit.ref_offset);
                (KernelKey::deep_fx(f, ty, want_de, map, fx), Some(ty), Some(g), roff, reference.id)
            }
        };
        let pipeline = self.pipeline(key)?;
        let dev = &self.ctx.device;
        let fx = match key {
            KernelKey::DeepFx { fx, .. } => fx,
            _ => DeepFx::default(),
        };
        let state_stride = ty.map_or(32, |t| t.state_bytes()) + fx.state_bytes();
        // P4-C3: K6/K8-Kernel mit zwei Registern (56 Byte, `two.rs`)
        let state_stride = if matches!(desc.path, PathSpec::Deep { .. }) { state_stride.max(crate::two::state_bytes(f)) } else { state_stride };
        let state_size = npix as u64 * state_stride;
        let limit = self.ctx.limits.max_storage_buffer_binding_size;
        if state_size > limit || state_size > self.ctx.limits.max_buffer_size {
            return Err(GpuError::Unsupported(fz_i18n::trf!(
                "Kachel zu groß für einen Auftrag ({} Byte Zustand > {})",
                state_size,
                limit
            )));
        }

        // ---- Parameter -----------------------------------------------------------------------
        let maxiter = loc.max_iter.min(u32::MAX as u64 - 1) as u32;
        let mut p = Params {
            u: [0; 16],
            sp: [0.0; 4],
            rot: [0.0; 4],
            roff: [0.0; 4],
            center: [0.0; 4],
            jc: [0.0; 4],
            prm: [0.0; 4],
            esc: escape_params(f, loc),
            ie: [0; 4],
            seq: [0; 8],
            bla: [0; 64],
            tr: [u32::MAX, u32::MAX, 0, 0],
            rb: [0; 4],
            lam: [0.0; 4],
            bla1: [0; 64],
            st: [u32::MAX, 1, u32::MAX, 0],
            lpm: [0.0; 4],
            lpe: [0; 4],
            sx: [0.0; 4],
        };
        p.u[0] = tile.w;
        p.u[1] = tile.h;
        p.u[2] = tile.x;
        p.u[3] = tile.y;
        p.u[4] = desc.width;
        p.u[5] = desc.height;
        p.u[6] = maxiter;
        p.u[7] = 1;
        p.u[9] = u32::from(want_de) | (u32::from(julia) << 1);
        let (sh, sl) = split_df(spacing.m);
        p.sp = [sh, sl, 1.0, spacing_log2 as f32];
        p.ie[0] = spacing.e;
        let (c, s) = match dm {
            Some(d) => {
                let t = d.rotation_deg.to_radians();
                (t.cos(), t.sin())
            }
            None => loc.rotation_cos_sin(),
        };
        let (ch, cl) = split_df(c);
        let (sh2, sl2) = split_df(s);
        p.rot = [ch, sh2, cl, sl2];
        let roff = CFexp::new(ref_offset.re, ref_offset.im, ref_offset.exp);
        let (rxh, rxl) = split_df(roff.re);
        let (ryh, ryl) = split_df(roff.im);
        p.roff = [rxh, ryh, rxl, ryl];
        p.ie[1] = if roff.is_zero() { 0 } else { roff.exp };
        let (cre, cim) = loc.center_f64();
        let (crh, crl) = split_df(cre);
        let (cih, cil) = split_df(cim);
        p.center = [crh, cih, crl, cil];
        let jc = loc.julia.unwrap_or(loc.formula.info().default_julia);
        p.jc = [jc.0 as f32, jc.1 as f32, 0.0, 0.0];
        if let Some(d) = dm {
            let (kr, ki) = d.k;
            let q = kr * kr + ki * ki;
            p.lam = [(kr / q) as f32, (-ki / q) as f32, 0.0, 0.0];
        }
        p.prm = [loc.params[0] as f32, loc.params[1] as f32, loc.params[2] as f32, loc.params[3] as f32];
        let seq: Vec<bool> = loc.lyapunov_seq.chars().filter(|c| matches!(c, 'A' | 'a' | 'B' | 'b')).map(|c| c == 'B' || c == 'b').take(256).collect();
        p.u[12] = seq.len().max(1) as u32;
        for (i, &b) in seq.iter().enumerate() {
            if b {
                p.seq[i / 32] |= 1 << (i % 32);
            }
        }
        // P5 §1.7: Zyklus-Schleife der Startspur (Parameterebene)
        if let PathSpec::Deep { reference, .. } = &desc.path
            && !reference.is_generic()
            && let Some(c) = reference.orbit.cycle
            && reference.orbit.period.is_none()
            && (c.start as usize) < reference.orbit.z.len()
        {
            let (hx, lx, ex) = crate::reference::comp_df(c.delta.re, c.delta.exp_re);
            let (hy, ly, ey) = crate::reference::comp_df(c.delta.im, c.delta.exp_im);
            p.st[2] = c.start;
            p.lpm = [hx, hy, lx, ly];
            p.lpe = [ex, ey, 0, 0];
        }
        if fx.stripe {
            let sp = dm.map(|d| d.stripe).unwrap_or_default().sanitized();
            p.sx = [sp.density as f32, sp.decay() as f32, sp.alpha() as f32, 0.0];
        }
        if let Some(g) = &orbit {
            p.u[8] = g.last;
            p.u[10] = g.min_level;
            p.tr = [g.base1, g.last1, 0, g.min_level1];
            p.rb = [g.rebase, 0, 0, 0];
            if ty.is_some_and(|t| t.has_bla()) && g.bla_buf.is_some() {
                p.u[11] = g.levels.len().min(32) as u32;
                for (k, &(off, cnt)) in g.levels.iter().take(32).enumerate() {
                    p.bla[2 * k] = off;
                    p.bla[2 * k + 1] = cnt;
                }
                p.tr[2] = g.levels1.len().min(32) as u32;
                for (k, &(off, cnt)) in g.levels1.iter().take(32).enumerate() {
                    p.bla1[2 * k] = off;
                    p.bla1[2 * k + 1] = cnt;
                }
            }
        }

        // ---- Puffer --------------------------------------------------------------------------
        let scope = dev.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let usage_s = wgpu::BufferUsages::STORAGE;
        let mk = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(16), usage, mapped_at_creation: false })
        };
        let reuse = recycle.filter(|r| {
            r.state_buf.size() >= state_size && r.out_buf.size() >= npix as u64 * 16 && r.lists[0].size() >= npix as u64 * 4
        });
        let (params_buf, state_buf, out_buf, lists, ctr_buf, ind_buf, qs, resolve) = match reuse {
            Some(r) => (r.params_buf, r.state_buf, r.out_buf, r.lists, r.ctr_buf, r.ind_buf, r.qs, r.resolve),
            None => (
                mk("fz-params", std::mem::size_of::<Params>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST),
                mk("fz-state", state_size, usage_s | wgpu::BufferUsages::COPY_DST),
                mk("fz-raw", npix as u64 * 16, usage_s | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST),
                [mk("fz-list-a", npix as u64 * 4, usage_s), mk("fz-list-b", npix as u64 * 4, usage_s)],
                mk("fz-ctr", 32, usage_s | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST),
                mk("fz-indirect", 16, wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST),
                if self.inner.has_ts {
                    Some(dev.create_query_set(&wgpu::QuerySetDescriptor {
                        label: Some("fz-ts"),
                        ty: wgpu::QueryType::Timestamp,
                        count: 2 * RING as u32,
                    }))
                } else {
                    None
                },
                mk("fz-resolve", 256 * RING as u64, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            ),
        };
        let staging: Vec<wgpu::Buffer> =
            (0..RING).map(|_| mk("fz-staging", STAGE, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST)).collect();
        // P5 §5: Zusatzkanal (8 Byte je Pixel), wird beim ersten Submit geleert
        let aux_buf = fx.stripe.then(|| mk("fz-aux", npix as u64 * 8, usage_s | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST));
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(GpuError::OutOfMemory(format!("Auftrag {}×{}: {e}", tile.w, tile.h)));
        }
        self.ctx.queue.write_buffer(&params_buf, 0, bytemuck::bytes_of(&p));
        let orbit_b = orbit.as_ref().map(|g| &g.orbit_buf).unwrap_or(&self.inner.dummy);
        let bla_b = orbit.as_ref().and_then(|g| g.bla_buf.as_ref()).unwrap_or(&self.inner.dummy);
        let ibg = |cur: &wgpu::Buffer, next: &wgpu::Buffer| {
            let mut entries = vec![
                wgpu::BindGroupEntry { binding: 0, resource: params_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: orbit_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: state_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: out_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: cur.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: next.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: ctr_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: bla_b.as_entire_binding() },
            ];
            if let Some(a) = &aux_buf {
                entries.push(wgpu::BindGroupEntry { binding: 8, resource: a.as_entire_binding() });
            }
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fz-iter"),
                layout: if aux_buf.is_some() { &self.inner.iter_bgl_stripe } else { &self.inner.iter_bgl },
                entries: &entries,
            })
        };
        let ubg = |list: &wgpu::Buffer| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fz-util"),
                layout: &self.inner.util_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: out_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: list.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: ctr_buf.as_entire_binding() },
                ],
            })
        };
        let iter_bg = [ibg(&lists[0], &lists[1]), ibg(&lists[1], &lists[0])];
        let util_bg = [ubg(&lists[0]), ubg(&lists[1])];
        let rate_key = (key, ref_id);
        let rate = self.inner.rates.lock().get(&rate_key).copied();
        Ok(FrameJob {
            key,
            rate_key,
            pipeline,
            ty,
            tile_w: tile.w,
            tile_h: tile.h,
            npix,
            maxiter: maxiter.max(1),

            params_buf,
            state_buf,
            out_buf,
            aux_buf,
            lists,
            ctr_buf,
            ind_buf,
            iter_bg,
            util_bg,
            staging,
            qs,
            resolve,
            _orbit: orbit,
            progressive: desc.progressive,
            in_flight: VecDeque::new(),
            parity: 0,
            phase: if desc.progressive { JobPhase::Preview } else { JobPhase::Main },
            pass_id: 0,
            need_init: true,
            first: true,
            budget: 1,
            budget_written: 1,
            active: npix,
            done: 0,
            slow: 0,
            submits: 0,
            issued: 0,
            gpu_ms_total: 0.0,
            gpu_ms_max: 0.0,
            last_ms: 0.0,
            last_done_time: None,
            rate,
            target_ms: 16.0,
            aborted: None,
            forced_budget: None,
            log: Vec::new(),
            sub_total: if desc.progressive { sub_pass_total(tile.w, tile.h) } else { 1 },
            sub_next: 0,
            stream: match &desc.path {
                PathSpec::Deep { reference, .. } => reference.stream().cloned(),
                PathSpec::Standard => None,
            },
            stream_ver: 0,
            stall: 0,
        })
    }

    /// Rechnet weiter: hält bis zu 2 Submits in der Schlange, wartet auf den ältesten (≈ ein
    /// Submit, `target_ms`, gekappt auf 1–100 ms), wertet Zähler und Zeit aus und regelt das Budget.
    /// Kehrt nach einem ausgewerteten Submit zurück; die Schlange bleibt gefüllt.
    pub fn step(&self, job: &mut FrameJob, target_ms: f32) -> Result<Progress, GpuError> {
        if let Some(e) = &job.aborted {
            return Err(e.clone());
        }
        self.check_lost()?;
        if job.phase == JobPhase::Done {
            return Ok(job.progress(self.inner.has_ts));
        }
        job.target_ms = (target_ms as f64).clamp(1.0, 100.0);
        // P5 §8: Stand des Stroms (avail, Tabelle, Ende) ins Uniform, vor dem nächsten Submit
        if let Some(s) = job.stream.clone() {
            job.stream_ver = s.write_params(self, &job.params_buf, job.stream_ver);
        }
        while job.in_flight.len() < 2 && job.phase != JobPhase::Done {
            self.submit(job)?;
        }
        if let Some(f) = job.in_flight.pop_front()
            && let Err(e) = self.harvest(job, f, true) {
                job.aborted = Some(e.clone());
                return Err(e);
            }
        // weitere schon fertige Submits ohne Warten auswerten
        while job.in_flight.front().is_some_and(|f| f.flag.load(Ordering::Acquire) != 0) {
            let f = job.in_flight.pop_front().expect("geprüft");
            if let Err(e) = self.harvest(job, f, false) {
                job.aborted = Some(e.clone());
                return Err(e);
            }
        }
        if job.phase != JobPhase::Done {
            while job.in_flight.len() < 2 {
                self.submit(job)?;
            }
        }
        Ok(job.progress(self.inner.has_ts))
    }

    /// Rechnet den Auftrag bis zum Ende (blockiert; für Exporte/Tests). Jeder Submit bleibt kurz.
    pub fn run_to_end(&self, job: &mut FrameJob, target_ms: f32) -> Result<Progress, GpuError> {
        loop {
            let p = self.step(job, target_ms)?;
            if p.finished {
                return Ok(p);
            }
        }
    }

    /// Startbudget einer Phase mit `n` aktiven Pixeln.
    fn initial_budget(&self, job: &FrameJob, n: u32) -> u32 {
        let n = n.max(1) as f64;
        // Prototyp-Regel: ≤ 200 Schritte und ≤ 819.200 Pixel-Schritte pro Dispatch
        let mut b = (819_200.0 / n).min(200.0);
        if let Some(q) = job.rate {
            // gemessener Durchsatz (konservativ): ein Viertel der Zielzeit
            b = b.max(0.25 * job.target_ms * q / n);
        }
        (b.floor() as u32).clamp(1, job.maxiter)
    }

    fn submit(&self, job: &mut FrameJob) -> Result<(), GpuError> {
        self.check_lost()?;
        let dev = &self.ctx.device;
        let q = &self.ctx.queue;
        let mut enc = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("fz-step") });
        if job.need_init && job.banded() {
            // Beginn des Hauptdurchgangs: Die Liste ist leer (ctr.cur = 0 auf der GPU); erster Teil.
            let c = self.encode_append(job, &mut enc);
            job.budget = self.initial_budget(job, c);
            job.active = c;
            job.need_init = false;
            job.first = false;
        } else if !job.need_init
            && job.banded()
            && job.sub_next < job.sub_total
            && job.active <= ACTIVE_CHUNK / 2
        {
            // Nächsten Teil anhängen, solange die laufenden Pixel noch rechnen. Ältere Submits in der
            // Schlange zählen danach nicht mehr für Regler und Ende (`pass_id`).
            let before = job.active;
            let c = self.encode_append(job, &mut enc);
            job.pass_id += 1;
            let after = before + c;
            let scaled = (job.budget as f64 * before as f64 / after.max(1) as f64) as u32;
            job.budget = scaled.max(self.initial_budget(job, after)).clamp(1, job.maxiter);
            job.active = after;
        }
        if job.need_init {
            let (mode, count) = job.pass_count();
            q.write_buffer(&job.params_buf, OFF_PASS_MODE, &mode.to_le_bytes());
            let g = groups(count);
            if job.first {
                enc.clear_buffer(&job.state_buf, 0, None);
                if let Some(a) = &job.aux_buf {
                    enc.clear_buffer(a, 0, None);
                }
                let ctr: [u32; 8] = [count, 0, 0, 0, g[0], g[1], g[2], 0];
                q.write_buffer(&job.ctr_buf, 0, bytemuck::cast_slice(&ctr));
            } else {
                q.write_buffer(&job.ctr_buf, 0, bytemuck::cast_slice(&[count, 0u32]));
                q.write_buffer(&job.ctr_buf, 16, bytemuck::cast_slice(&g));
            }
            q.write_buffer(&job.ind_buf, 0, bytemuck::cast_slice(&g));
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("fz-init"), timestamp_writes: None });
                pass.set_pipeline(&self.inner.init_pipe);
                pass.set_bind_group(0, &job.util_bg[job.parity], &[]);
                let gi = groups(job.npix);
                pass.dispatch_workgroups(gi[0], gi[1], 1);
            }
            job.budget = self.initial_budget(job, count);
            job.active = count;
            job.need_init = false;
            job.first = false;
        }
        if let Some(b) = job.forced_budget {
            job.budget = b.clamp(1, job.maxiter);
        }
        if job.budget != job.budget_written || job.issued == 0 {
            q.write_buffer(&job.params_buf, OFF_BUDGET, &job.budget.to_le_bytes());
            job.budget_written = job.budget;
        }
        let slot = (job.issued % RING as u64) as usize;
        {
            let tsw = job.qs.as_ref().map(|qs| wgpu::ComputePassTimestampWrites {
                query_set: qs,
                beginning_of_pass_write_index: Some(2 * slot as u32),
                end_of_pass_write_index: Some(2 * slot as u32 + 1),
            });
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("fz-iterate"), timestamp_writes: tsw });
            pass.set_pipeline(&job.pipeline);
            pass.set_bind_group(0, &job.iter_bg[job.parity], &[]);
            pass.dispatch_workgroups_indirect(&job.ind_buf, 0);
            pass.set_pipeline(&self.inner.finalize_pipe);
            pass.set_bind_group(0, &job.util_bg[job.parity], &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        enc.copy_buffer_to_buffer(&job.ctr_buf, 16, &job.ind_buf, 0, 12);
        if let Some(qs) = &job.qs {
            enc.resolve_query_set(qs, (2 * slot as u32)..(2 * slot as u32 + 2), &job.resolve, 256 * slot as u64);
            enc.copy_buffer_to_buffer(&job.resolve, 256 * slot as u64, &job.staging[slot], 32, 16);
        }
        enc.copy_buffer_to_buffer(&job.ctr_buf, 0, &job.staging[slot], 0, 32);
        let t_submit = Instant::now();
        let idx = q.submit([enc.finish()]);
        let flag = map_read(&job.staging[slot]);
        job.in_flight.push_back(InFlight {
            slot,
            idx,
            flag,
            t_submit,
            budget: job.budget,
            pass: job.pass_id,
            active_est: job.active,
        });
        job.issued += 1;
        job.parity ^= 1;
        Ok(())
    }

    /// Hängt den nächsten Teil des Hauptdurchgangs an die aktive Liste an (`init_list` mit `pass_mode` 3,
    /// dann `append_commit`, dann Dispatch-Größe nach `ind_buf`). Rückgabe: Zahl der neuen Pixel.
    fn encode_append(&self, job: &mut FrameJob, enc: &mut wgpu::CommandEncoder) -> u32 {
        let k = job.sub_next;
        let count = job.sub_count(k);
        let words: [u32; 3] = [count, 3, k | (job.sub_total << 16)];
        self.ctx.queue.write_buffer(&job.params_buf, OFF_PASS_COUNT, bytemuck::cast_slice(&words));
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("fz-append"), timestamp_writes: None });
            pass.set_pipeline(&self.inner.init_pipe);
            pass.set_bind_group(0, &job.util_bg[job.parity], &[]);
            let gi = groups(job.npix);
            pass.dispatch_workgroups(gi[0], gi[1], 1);
            pass.set_pipeline(&self.inner.append_pipe);
            pass.dispatch_workgroups(1, 1, 1);
        }
        enc.copy_buffer_to_buffer(&job.ctr_buf, 16, &job.ind_buf, 0, 12);
        job.sub_next += 1;
        count
    }

    fn harvest(&self, job: &mut FrameJob, f: InFlight, wait: bool) -> Result<(), GpuError> {
        let timeout = Duration::from_millis(if wait { 5000 } else { 1 });
        self.wait_mapped(&job.staging[f.slot], &f.flag, Some(f.idx.clone()), timeout)?;
        let now = Instant::now();
        let buf = &job.staging[f.slot];
        let (cur, done, stat, ts) = {
            let d = buf.get_mapped_range(..).map_err(|e| GpuError::Wgpu(format!("{e:?}")))?;
            let w = |i: usize| u32::from_le_bytes(d[4 * i..4 * i + 4].try_into().expect("4 Byte"));
            let ts = if job.qs.is_some() {
                let a = u64::from_le_bytes(d[32..40].try_into().expect("8 Byte"));
                let b = u64::from_le_bytes(d[40..48].try_into().expect("8 Byte"));
                Some(b.saturating_sub(a) as f64 * self.inner.ts_period_ns / 1e6)
            } else {
                None
            };
            (w(0), w(2), w(7), ts)
        };
        buf.unmap();
        // Zeit dieses Submits: Zeitstempel, sonst Wanduhr (ab Submit bzw. Ende des vorigen)
        let start = match job.last_done_time {
            Some(t) if t > f.t_submit => t,
            _ => f.t_submit,
        };
        let wall = now.duration_since(start).as_secs_f64() * 1e3;
        job.last_done_time = Some(now);
        let ms = ts.unwrap_or(wall);
        job.submits += 1;
        job.gpu_ms_total += ms;
        job.gpu_ms_max = job.gpu_ms_max.max(ms);
        job.last_ms = ms;
        job.log.push((f.budget, f.active_est, ms));
        // P5 §8: Submit eines offenen Stroms, der kurz war und kein Pixel fertig hatte: die Pixel parken
        // (warten auf Orbit). Dann das Budget nicht erhöhen – sonst wächst es im Leerlauf und der erste
        // Submit mit neuem Orbit wird viel zu lang (gemessen 79 ms bei Ziel 16 ms).
        let parked = job.streaming() && done == job.done && ms < job.target_ms / 3.0;
        // P5 §8: Vorschau, deren übrige Pixel alle am Ende des Strom-Präfixes parken: Hauptdurchgang
        // schon jetzt anhängen (die geparkten Pixel bleiben aktiv)
        if f.pass == job.pass_id && job.streaming() && cur > 0 && done == job.done {
            job.stall += 1;
            if job.phase == JobPhase::Preview && job.stall >= 3 && job.progressive {
                job.phase = JobPhase::Main;
                job.pass_id += 1;
                job.need_init = true;
                job.stall = 0;
            }
        } else {
            job.stall = 0;
        }
        job.done = done;
        job.slow = stat;
        let hard = if ts.is_some() { HARD_MS } else { 2.0 * HARD_MS };
        if ms > hard {
            log::error!("Submit {:.1} ms > {hard} ms (Budget {}, Kernel {}): Abbruch", ms, f.budget, job.key.label());
            return Err(GpuError::SubmitTooLong { ms, budget: f.budget });
        }
        if f.pass == job.pass_id {
            job.active = cur;
            if cur == 0 {
                if job.phase == JobPhase::Preview {
                    job.phase = JobPhase::Main;
                    job.pass_id += 1;
                    job.need_init = true;
                } else if job.banded() && job.sub_next < job.sub_total {
                    // Liste leer, aber noch Teile offen: Der nächste Submit hängt an.
                } else {
                    job.phase = JobPhase::Done;
                    if let Some(q) = job.rate.filter(|_| job.stream.is_none()) {
                        let mut rates = self.inner.rates.lock();
                        if rates.len() >= RATES_MAX {
                            rates.clear();
                        }
                        rates.insert(job.rate_key, q);
                    }
                }
                return Ok(());
            }
        }
        // Durchsatz (Pixel-Schritte pro ms), nur aus gut ausgelasteten Submits
        if ms >= 0.25 * job.target_ms && f.active_est > 0 {
            let q = f.active_est as f64 * f.budget as f64 / ms;
            job.rate = Some(job.rate.map_or(q, |r| r.min(q)));
        }
        // Regler (ADR 002): Ziel 65 % der Zielzeit, Faktor 0,5–1,5 (Anlauf: 2 unter 1/3, 4 unter 1/8)
        if ms > HALVE_MS {
            job.budget = (f.budget / 2).max(1);
            log::warn!("Submit {ms:.1} ms > {HALVE_MS} ms: Budget halbiert auf {}", job.budget);
        } else if f.pass == job.pass_id {
            let t = 0.65 * job.target_ms;
            let up = if parked {
                1.0
            } else if ms < job.target_ms / 8.0 {
                4.0
            } else if ms < job.target_ms / 3.0 {
                2.0
            } else {
                1.5
            };
            let fct = (t / ms.max(0.02)).clamp(0.5, up);
            job.budget = ((f.budget as f64 * fct).round() as u32).clamp(1, job.maxiter);
        }
        Ok(())
    }

    /// Liest die Rohdaten eines Auftrags (auch während er läuft; noch offene Pixel haben `PENDING`).
    pub fn read_raw(&self, job: &FrameJob) -> Result<RawImage, GpuError> {
        let bytes = self.read_buffer(&job.out_buf, 0, job.npix as u64 * 16)?;
        let pixels: Vec<RawPixel> = bytemuck::cast_slice::<u8, RawPixel>(&bytes).to_vec();
        Ok(RawImage { width: job.tile_w, height: job.tile_h, pixels })
    }

    /// P5 §5: Zusatzkanal eines Auftrags (Stripe), sonst `None`.
    pub fn read_aux(&self, job: &FrameJob) -> Result<Option<Vec<fz_core::RawAux>>, GpuError> {
        let Some(a) = &job.aux_buf else { return Ok(None) };
        let bytes = self.read_buffer(a, 0, job.npix as u64 * 8)?;
        Ok(Some(bytemuck::cast_slice::<u8, fz_core::RawAux>(&bytes).to_vec()))
    }

    /// Bytes GPU-Speicher, die ein Auftrag dieser Größe braucht (ohne Referenz).
    pub fn job_bytes(width: u32, height: u32, ty: Option<NumType>) -> u64 {
        let n = width as u64 * height as u64;
        n * (ty.map_or(32, |t| t.state_bytes()) + 16 + 8)
    }
}

#[allow(dead_code)]
fn _assert_layout() {
    // 480 Byte bis `bla`, dazu Referenzsatz (tr, rb, lam, bla1: 304 Byte, ADR 005), P5 (st, lpm, lpe,
    // sx: 64 Byte)
    const _: () = assert!(std::mem::size_of::<Params>() == 848);
    let _ = OrbitFormat::Plain;
}
