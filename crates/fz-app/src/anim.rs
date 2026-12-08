//! Kurze Zoom-Animation für Sprünge (Doppelklick, Rechtsklick, Tasten, Rahmen-Zoom).
//!
//! Die Engine bekommt sofort den Zielort; nur die Anzeige gleitet in ≈ 250 ms dorthin (aus den
//! vorhandenen Bildern, siehe [`crate::view`]). Der Pfad hält den Bildpunkt, der am Ende in der Mitte
//! liegt, auf einer geraden Bahn zur Mitte (beim Herauszoomen umgekehrt), damit es natürlich wirkt.

use std::time::{Duration, Instant};

use dashu_int::IBig;
use fz_core::Location;

#[derive(Clone, Debug)]
pub struct ZoomAnim {
    pub from: Location,
    pub start: Instant,
    pub duration: Duration,
}

impl ZoomAnim {
    pub fn new(from: Location) -> ZoomAnim {
        ZoomAnim { from, start: Instant::now(), duration: Duration::from_millis(260) }
    }

    /// Fortschritt in `[0, 1]` (1 = fertig).
    pub fn progress(&self, now: Instant) -> f64 {
        (now.saturating_duration_since(self.start).as_secs_f64() / self.duration.as_secs_f64()).clamp(0.0, 1.0)
    }
}

fn ease_out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

/// Gewicht des Mittenversatzes zum Zeitpunkt `t` bei Zoomänderung `dz` (log2).
pub fn center_weight(t: f64, dz: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let w = if dz >= 0.0 { 1.0 - (1.0 - t) * (-dz * t).exp2() } else { t * (dz * (1.0 - t)).exp2() };
    if w.is_finite() { w.clamp(0.0, 1.0) } else { t }
}

/// Ort zwischen `a` und `b` (Zeit `t` in `[0,1]`, wird geglättet).
pub fn interpolate(a: &Location, b: &Location, t: f64) -> Location {
    let t = ease_out_cubic(t.clamp(0.0, 1.0));
    if t >= 1.0 {
        return b.clone();
    }
    let mut r = b.clone();
    let dz = b.zoom_log2 - a.zoom_log2;
    r.zoom_log2 = a.zoom_log2 + dz * t;
    let w = center_weight(t, dz);
    let bits = a.frac_bits.max(b.frac_bits);
    let sh = |v: &IBig, fb: u32| -> IBig { v << (bits - fb) as usize };
    let (are, aim) = (sh(&a.center_re, a.frac_bits), sh(&a.center_im, a.frac_bits));
    let (bre, bim) = (sh(&b.center_re, b.frac_bits), sh(&b.center_im, b.frac_bits));
    const ONE: i64 = 1 << 30;
    let wf = IBig::from((w * ONE as f64).round() as i64);
    r.center_re = &are + (((&bre - &are) * &wf) >> 30usize);
    r.center_im = &aim + (((&bim - &aim) * &wf) >> 30usize);
    r.frac_bits = bits;
    // Drehung: kürzester Weg
    let mut dr = (b.rotation_deg - a.rotation_deg).rem_euclid(360.0);
    if dr > 180.0 {
        dr -= 360.0;
    }
    r.rotation_deg = (a.rotation_deg + dr * t).rem_euclid(360.0);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    #[test]
    fn endpoints_and_monotonic_weight() {
        for dz in [-4.0, -1.0, 0.0, 2.0, 10.0] {
            assert!((center_weight(0.0, dz)).abs() < 1e-12);
            assert!((center_weight(1.0, dz) - 1.0).abs() < 1e-12);
            let mut prev = 0.0;
            for i in 0..=20 {
                let w = center_weight(i as f64 / 20.0, dz);
                assert!(w + 1e-12 >= prev, "dz {dz}");
                prev = w;
            }
        }
    }

    #[test]
    fn interpolation_hits_target_and_stays_precise() {
        let a = Location::from_decimal(
            FormulaId::Mandelbrot,
            "-0.743643887037158704752191506114774",
            "0.131825904205311970493132056385139",
            200.0,
        )
        .unwrap();
        let mut b = a.clone();
        b.center_and_zoom_for_test();
        let mid = interpolate(&a, &b, 0.5);
        assert!(mid.zoom_log2 > a.zoom_log2 && mid.zoom_log2 < b.zoom_log2);
        let end = interpolate(&a, &b, 1.0);
        assert_eq!(end, b);
        let start = interpolate(&a, &b, 0.0);
        assert_eq!(start.center_decimal(), a.center_decimal());
    }

    trait TestExt {
        fn center_and_zoom_for_test(&mut self);
    }
    impl TestExt for Location {
        fn center_and_zoom_for_test(&mut self) {
            self.center_on_pixel(900.0, 100.0, 1280, 720);
            self.zoom_at(640.0, 360.0, 4.0, 1280, 720);
        }
    }
}
