//! Pixelschleifen des Pakets P4-C4 hinter einer gemeinsamen Schnittstelle für die Engine:
//! Lyapunov (K9, [`super::lyapunov_deep`]) und die rationalen Formeln aus dem Formel-Labor mit
//! Phasen-Spuren ([`super::delta_hybrid`]: Newton-Hybrid, Pol-Mandelbrot, Magnet-Potenz).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::formula::FormulaId;
use crate::frame::{Cancelled, FrameSpec, Progress, Tile};
use crate::hpstep::GenSet;
use crate::render::TileStats;
use crate::render::delta_hybrid::{HybridContext, HybridOptions, hybrid_tile};
use crate::render::lyapunov_deep::{LyapContext, LyapOptions, lyap_tile};
use crate::types::RawImage;

/// Formeln mit eigener Pixelschleife aus P4-C4 (unabhängig von den Parametern).
pub fn handles(f: FormulaId) -> bool {
    f == FormulaId::Lyapunov || crate::hp_labor::formula_of_module(f)
}

/// Referenzsatz einer C4-Pixelschleife (auch gedrehte Betragsformeln, `crate::rotfold`)?
pub fn handles_set(set: &GenSet) -> bool {
    handles(set.formula) || crate::rotfold::active_params(set.formula, &set.params)
}

/// Kontext einer C4-Pixelschleife.
pub enum C4Context {
    Lyap(LyapContext),
    Hybrid(HybridContext),
}

impl C4Context {
    /// Kontext für ein Bild aus dem Referenzsatz (`None`, wenn die Formel nicht zu C4 gehört).
    pub fn for_set(frame: &FrameSpec, set: Arc<GenSet>) -> Option<C4Context> {
        Self::with_detect(frame, set, false)
    }

    /// Wie [`C4Context::for_set`], optional mit Detektor Σ (Validierung).
    pub fn with_detect(frame: &FrameSpec, set: Arc<GenSet>, detect: bool) -> Option<C4Context> {
        match set.formula {
            FormulaId::Lyapunov => Some(C4Context::Lyap(LyapContext::new(frame, set, LyapOptions { detect, ..Default::default() }))),
            f if crate::hp_labor::set_handled(f, &set.params) => {
                Some(C4Context::Hybrid(HybridContext::new(frame, set, HybridOptions { detect, ..Default::default() })))
            }
            _ => None,
        }
    }

    /// Zahlentyp für die Statuszeile.
    pub fn number_label(&self) -> &'static str {
        match self {
            C4Context::Lyap(c) => c.number_label(),
            C4Context::Hybrid(c) => c.number_label(),
        }
    }
}

/// Rechnet eine Kachel.
pub fn c4_tile(ctx: &C4Context, tile: &Tile, cancel: &AtomicBool, progress: Progress<'_>) -> Result<(RawImage, TileStats), Cancelled> {
    match ctx {
        C4Context::Lyap(c) => lyap_tile(c, tile, cancel, progress),
        C4Context::Hybrid(c) => hybrid_tile(c, tile, cancel, progress),
    }
}
