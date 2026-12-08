//! CPU-Renderer für beide Rechenwege. Ergebnis ist ein [`RawImage`](crate::types::RawImage) für eine Kachel
//! ([`Tile`](crate::frame::Tile)) eines Bildes ([`FrameSpec`]); parallel im rayon-Pool des Aufrufers, abbrechbar,
//! mit Fortschritt.
//!
//! - [`deep`]: Perturbation + Rebasing (+ BLA für Mandelbrot/Multibrot) für die 15 Deep-Formeln
//!   in Parameterebene und Julia-Modus (Spuren, Rebasing auf den kritischen Orbit) sowie für
//!   Kehrwert-Mandelbrot und Lambda (Parametertransformation, `crate::paramap`); Zahlentyp f64
//!   oder gemischt floatexp/f64 (K5), automatisch nach Tiefe; optional Glitch-Detektor Σ.
//! - [`standard`]: direkte f64-Iteration für alle Standard-Formeln, für Julia-Modus und K3 bei
//!   flachem Zoom (wie V1), Lyapunov.
//!
//! Herleitungen: `docs/herleitung/perturbation-rebasing.md`, `bla.md`, `betragsformeln.md`.

pub mod deep;
pub(crate) mod delta;
pub(crate) mod delta_piecewise;
pub(crate) mod delta_rational;
pub mod delta_trans;
pub mod delta_two;
pub mod pixel_generic;
pub mod sierpinski_exact;
pub mod standard;
/// P4-C4: Lyapunov tief (K9).
pub mod lyapunov_deep;
/// P4-C4: Standard-Weg der neuen Formeln aus dem Formel-Labor.
pub mod standard_labor;
/// P4-C4: Newton-Hybrid tief (Phasen-Spuren).
pub mod delta_hybrid;
/// P4-C4: gemeinsame Schnittstelle der C4-Pixelschleifen für die Engine.
pub mod c4;

pub use pixel_generic::{GenFormula, GenericContext, GenericOptions, generic_tile};
pub use delta_trans::{TransContext, TransOptions, trans_tile};
// P4-C3: K6 (zwei Register), K8 (Barnsley, Sierpiński)
pub use delta_two::{TwoContext, TwoOptions, two_tile};
pub use sierpinski_exact::{SierpinskiContext, sierpinski_tile};
// P4-C4: Lyapunov (K9)
pub use lyapunov_deep::{LyapContext, LyapOptions, lyap_tile};
pub use c4::{C4Context, c4_tile};
pub use deep::{DeepContext, DeepOptions, NumberMode, PreparedOrbit, deep_tile, deep_tile_aux, prepare_tracks};
pub use standard::{standard_pixel, standard_precision_ok, standard_tile};

use crate::formula::{ComputePath, FormulaId};
use crate::frame::FrameSpec;
use crate::types::RawPixel;

/// Zähler einer Kachel (Diagnose, Leistungsmessung).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TileStats {
    pub pixels: u64,
    /// Summe der logischen Iterationen (inkl. per BLA übersprungener).
    pub iterations: u64,
    /// Ausgeführte Perturbationsschritte (Deep) bzw. direkte Schritte (Standard).
    pub steps: u64,
    /// BLA-Sprünge und dabei übersprungene Iterationen.
    pub bla_jumps: u64,
    pub bla_skipped: u64,
    pub rebases: u64,
    pub interior: u64,
    /// Davon früh erkannt (Innenerkennung, P5 §1; `flags::INTERIOR_EARLY`).
    pub interior_early: u64,
    /// Rücksprünge über die Zyklus-Schleife der Referenz (P5 §1.7).
    pub loops: u64,
    /// Wandzeit der Kachel in Sekunden.
    pub seconds: f64,
}

impl TileStats {
    pub fn add(&mut self, o: &TileStats) {
        self.pixels += o.pixels;
        self.iterations += o.iterations;
        self.steps += o.steps;
        self.bla_jumps += o.bla_jumps;
        self.bla_skipped += o.bla_skipped;
        self.rebases += o.rebases;
        self.interior += o.interior;
        self.interior_early += o.interior_early;
        self.loops += o.loops;
    }
}

/// Empfohlener Rechenweg (`crate::paramap::deep_plan`): Deep für K1/K2 in der Parameterebene, für
/// Julia-Modus und K3 unterhalb der f32-Grenze des direkten Wegs; sonst Standard. (Der Deep-Weg ist
/// in jeder Tiefe exakt; die Engine darf Deep-Formeln bei flachem Zoom auch über den Standard-Weg
/// rechnen, solange [`standard_precision_ok`] gilt.)
pub fn recommended_path(frame: &FrameSpec) -> ComputePath {
    match crate::paramap::deep_plan(frame.location, frame.width, frame.height) {
        Some(_) => ComputePath::Deep,
        None => ComputePath::Standard,
    }
}

/// Distanzschätzung möglich (Mandelbrot, Multibrot).
pub fn supports_de(f: FormulaId) -> bool {
    crate::hp::is_power_formula(f)
}

#[inline]
pub(crate) fn sat_u32(n: u64) -> u32 {
    n.min(u32::MAX as u64) as u32
}

#[inline]
pub(crate) fn interior_px(max_iter: u64) -> RawPixel {
    RawPixel { n: sat_u32(max_iter), frac: 0.0, de: 0.0, flags: crate::types::flags::INTERIOR }
}

/// Glättung `frac = 1 − ln(ln|z| / ln R) / ln d` aus `|z|²` (siehe `formeln.md` §1.2).
#[inline]
pub(crate) fn smooth_frac(norm: f64, ln_r: f64, degree: f64) -> f32 {
    if degree <= 0.0 || !norm.is_finite() || norm <= 1.0 {
        return 0.0;
    }
    let lz = 0.5 * norm.ln();
    let f = 1.0 - (lz / ln_r).ln() / degree.ln();
    if f.is_finite() { f.clamp(-1.0, 2.0) as f32 } else { 0.0 }
}
