//! Mathematik von Fractalzoom.
//!
//! - [`types`]: gemeinsame Datentypen (Vertrag, siehe `docs/architektur.md`)
//! - [`formula`]: Formelkatalog (Metadaten); Mathematik in `docs/spec/formeln.md`
//! - [`location`]: Orte mit hochgenauer Mitte, Pixelabbildung, Zoomen/Verschieben, Julia-Parameter in
//!   Hochpräzision ([`JuliaHp`])
//! - [`paramap`]: Wegwahl des Deep-Wegs je (Formel, Modus, Zoom), Arbeitsort und exakte
//!   Pixelabbildungen (Julia-Modus, Kehrwert-Mandelbrot, Lambda; ADR 005)
//!
//! # Rechenkern (CPU)
//!
//! - [`frame`]: [`FrameSpec`] (Ort + Bildgröße + `want_de`), [`Tile`] (Ausschnitt, Schrittweite für
//!   Vorschauen), [`Cancelled`], Fortschritt (`&(dyn Fn(f32) + Sync)`).
//! - [`hp`]: [`RefPoint`] (hochgenauer Punkt, `IBig / 2^frac_bits`), Hochpräzisions-Orbit aller
//!   Deep-Formeln (fz-num; quadratische Familie mit bis zu „physische Kerne − 1“ Threads, P5-2).
//! - [`mod@reference`]: Referenzorbit ([`reference::compute`] → [`Reference`] mit `Arc<ReferenceOrbit>`),
//!   automatische Wahl ([`reference::auto_reference`]: Minibrot-Kern im Bild, tiefstes Pixel, Mitte),
//!   Wiederverwendung ([`reference::check_reuse`]).
//! - [`nucleus`]: Ball-Periode ([`nucleus::find_period`]), Newton zum Kern
//!   ([`nucleus::newton_nucleus`]), Größe ([`nucleus::minibrot_size`], [`nucleus::zoom_log2_for_size`]),
//!   Laufzeitschätzung ([`nucleus::estimate_seconds`]), Hochpräzisionsschritte ab einem Startwert
//!   ([`nucleus::refine_from`]).
//! - [`nucleus_pert`]: Kernsuche per Perturbation an einem vorhandenen Referenzorbit (P5-1).
//! - Entdecken V2 (P7, `docs/entwurf/entdecken-v2.md`): [`misiurewicz`] (Domänen, voller Newton,
//!   Multiplikator, Spirale), [`navigate`] (Ziel-Tiefen nach der Halbierungsregel, Symmetriezentrum,
//!   Inflection-Vorschau), [`structure`] (Strukturfinder „Was ist hier?“).
//! - [`bla`]: BLA-Tabelle für Mandelbrot/Multibrot ([`bla::build`] → [`BlaTable`]; ε und `min_level`
//!   über [`bla::BlaOptions`], `GPU_F32` = 2^-24, `CPU_F64` = 2^-40).
//! - [`render`]: CPU-Renderer. Deep-Weg: [`render::DeepContext::new`] + [`render::deep_tile`];
//!   Standard-Weg: [`render::standard_tile`]. Beide liefern `(RawImage, TileStats)` für eine Kachel.
//!
//! Typischer Ablauf der Engine für ein Deep-Bild:
//!
//! ```no_run
//! # use fz_core::*;
//! # use std::sync::atomic::AtomicBool;
//! # let loc = Location::default_for(FormulaId::Mandelbrot);
//! let cancel = AtomicBool::new(false);
//! let frame = frame::FrameSpec { location: &loc, width: 1280, height: 720, want_de: false };
//! let r = reference::auto_reference(&frame, &Default::default(), &cancel, &|_| {}).unwrap();
//! let table = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &bla::BlaOptions::CPU_F64);
//! let ctx = render::DeepContext::new(&frame, &r, table.as_ref());
//! let (img, stats) = render::deep_tile(&ctx, &frame.full_tile(), &cancel, &|_| {}).unwrap();
//! ```
//!
//! Herleitungen: `docs/herleitung/` (bignum, referenzorbit-perioden-newton, perturbation-rebasing,
//! bla, betragsformeln).

pub mod bla;
pub mod cycle;
pub mod formula;
pub mod frame;
pub mod hp;
pub mod hp_trans;
/// P4-C3: Referenzsätze der Klassen K6 (zwei Register) und K8 (Barnsley).
pub mod hp_two;
pub mod hpstep;
/// P4-C4: Lyapunov (K9) mit Phasen-Spuren.
pub mod hp_lyap;
/// P4-C4: Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid (Formel-Labor) mit Phasen-Spuren.
pub mod hp_labor;
/// P4-C4: Drehwinkel φ der Betrags-/Tricorn-Formeln.
pub mod rotfold;
pub mod location;
pub mod misiurewicz;
pub mod navigate;
pub mod nucleus;
pub mod nucleus_pert;
pub mod paramap;
pub mod reference;
pub mod render;
pub mod special;
pub mod stream;
pub mod stripe;
pub mod structure;
pub mod types;

pub use formula::{Category, ComputePath, DeepClass, FormulaId, FormulaInfo, FormulaKind};
pub use frame::{Cancelled, FrameSpec, Tile};
pub use hp::RefPoint;
pub use location::{JuliaHp, Location, LocationDto};
pub use paramap::{DeepPlan, PixelMap};
pub use reference::Reference;
pub use types::{
    BlaEntry, BlaTable, CFexp, CycleLoop, Fexp, IterStats, OrbitZ, RawAux, RawImage, RawPixel, ReferenceOrbit, ReferenceSet, Track,
    TrackKind,
};
