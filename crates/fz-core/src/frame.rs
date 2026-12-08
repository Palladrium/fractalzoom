//! Bild- und Kachelbeschreibung, Abbruch und Fortschritt (gemeinsam für Referenz, BLA und
//! CPU-Renderer).

use crate::location::Location;
use crate::types::Fexp;
use std::sync::atomic::{AtomicBool, Ordering};

/// Ein ganzes Bild: Ort, Größe in Pixeln und ob die Distanzschätzung gewünscht ist.
#[derive(Clone, Copy, Debug)]
pub struct FrameSpec<'a> {
    pub location: &'a Location,
    pub width: u32,
    pub height: u32,
    /// Distanzschätzung (nur Mandelbrot/Multibrot, siehe `docs/spec/formeln.md` §2.4).
    pub want_de: bool,
}

impl<'a> FrameSpec<'a> {
    pub fn new(location: &'a Location, width: u32, height: u32) -> Self {
        FrameSpec { location, width, height, want_de: false }
    }

    /// Pixelabstand als floatexp.
    pub fn spacing(&self) -> Fexp {
        self.location.spacing(self.height)
    }

    /// log2 des Pixelabstands.
    pub fn spacing_log2(&self) -> f64 {
        self.spacing().log2_abs()
    }

    /// Halbe Bilddiagonale in der komplexen Ebene (größtes |δc| bei Referenz in der Mitte).
    pub fn half_diagonal(&self) -> Fexp {
        let s = self.spacing();
        let d = ((self.width as f64).powi(2) + (self.height as f64).powi(2)).sqrt() * 0.5;
        Fexp::new(s.m * d, s.e)
    }

    /// Das ganze Bild als eine Kachel.
    pub fn full_tile(&self) -> Tile {
        Tile { x0: 0, y0: 0, w: self.width, h: self.height, step: 1 }
    }
}

/// Rechteckiger Ausschnitt eines Bildes. Mit `step > 1` wird nur jedes `step`-te Pixel in
/// x und y gerechnet (Vorschau): Ausgabepixel `(i, j)` ist Bildpixel `(x0 + i·step, y0 + j·step)`.
/// Diese Pixel sind exakt dieselben wie im vollen Bild, die Verfeinerung kann sie übernehmen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub x0: u32,
    pub y0: u32,
    pub w: u32,
    pub h: u32,
    pub step: u32,
}

impl Tile {
    /// Breite des Ergebnisbildes.
    pub fn out_width(&self) -> u32 {
        self.w.div_ceil(self.step.max(1))
    }
    /// Höhe des Ergebnisbildes.
    pub fn out_height(&self) -> u32 {
        self.h.div_ceil(self.step.max(1))
    }
    /// Bildpixel zum Ausgabepixel `(i, j)`.
    pub fn frame_pixel(&self, i: u32, j: u32) -> (u32, u32) {
        let s = self.step.max(1);
        (self.x0 + i * s, self.y0 + j * s)
    }
}

/// Die Rechnung wurde über das Abbruch-Flag beendet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("abgebrochen")
    }
}

impl std::error::Error for Cancelled {}

/// Fortschritt in `[0, 1]`. Darf aus mehreren Threads aufgerufen werden.
pub type Progress<'a> = &'a (dyn Fn(f32) + Sync);

/// Fortschritt, der nichts tut.
pub fn no_progress(_: f32) {}

#[inline]
pub(crate) fn is_cancelled(c: &AtomicBool) -> bool {
    c.load(Ordering::Relaxed)
}
