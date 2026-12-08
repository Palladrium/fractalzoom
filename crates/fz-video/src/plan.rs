//! Planung eines Zoomvideos: Schlüsselbilder, Zeitverlauf und Schätzungen.
//!
//! - **Schlüsselbilder:** eines je Zoomfaktor 2, ausgerichtet am Ziel: Schlüsselbild `j` hat den Zoom
//!   `z_end − (K − 1 − j)` (log2). Das erste liegt höchstens eine Verdopplung vor dem Startzoom, das letzte
//!   ist genau das Ziel. Alle zeigen die Mitte des Ziels.
//! - **Zeitverlauf:** Der Zoom läuft in log2 (gleichmäßige Zoomgeschwindigkeit). Optional fährt das Video
//!   sanft an und bremst sanft ab (Kosinus-Rampe der Geschwindigkeit, dazwischen konstant).

/// Kleinster Abstand Start → Ziel in log2 (eine Verdopplung).
pub const MIN_OCTAVES: f64 = 1.0;

/// Zeitplan eines Videos.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Zoom (log2) des ersten Videobildes.
    pub z_start: f64,
    /// Zoom (log2) des letzten Videobildes (= Ziel).
    pub z_end: f64,
    /// Zoom (log2) der Schlüsselbilder, aufsteigend. Abstand genau 1, das letzte ist `z_end`.
    pub keyframes: Vec<f64>,
    /// Anzahl der Videobilder (mindestens 2).
    pub frames: u32,
    pub fps: u32,
    /// Anteil der Laufzeit für Anfahren und (getrennt) Abbremsen, `0` = konstante Geschwindigkeit.
    pub ramp: f64,
}

impl Plan {
    /// Plant ein Video von `z_start` nach `z_end` (log2) mit `duration_s` Sekunden und `fps` Bildern/s.
    pub fn new(
        z_start: f64,
        z_end: f64,
        duration_s: f64,
        fps: u32,
        smooth: bool,
    ) -> Result<Plan, String> {
        use fz_i18n::tr;
        if !(z_start.is_finite() && z_end.is_finite()) {
            return Err(tr("Ungültiger Zoom.").into());
        }
        if z_end - z_start < MIN_OCTAVES - 1e-9 {
            return Err(
                tr("Start und Ziel liegen zu nah beieinander: Das Ziel muss mindestens doppelt so stark vergrößert sein.")
                    .into(),
            );
        }
        if !(duration_s.is_finite() && (0.5..=3600.0).contains(&duration_s)) {
            return Err(tr("Die Länge muss zwischen 0,5 s und 60 min liegen.").into());
        }
        if !(1..=240).contains(&fps) {
            return Err(tr("Die Bildrate muss zwischen 1 und 240 liegen.").into());
        }
        let frames = ((duration_s * fps as f64).round() as u32).max(2);
        let octaves = z_end - z_start;
        // Ganzzahliger Abstand (z. B. genau 26 Verdopplungen) ergibt kein zusätzliches Schlüsselbild.
        let k = (octaves - 1e-9).ceil().max(1.0) as usize + 1;
        let keyframes = (0..k).map(|j| z_end - (k - 1 - j) as f64).collect();
        let ramp = if smooth {
            (2.5 / duration_s).min(0.2)
        } else {
            0.0
        };
        Ok(Plan {
            z_start,
            z_end,
            keyframes,
            frames,
            fps,
            ramp,
        })
    }

    pub fn keyframe_count(&self) -> usize {
        self.keyframes.len()
    }

    /// Dauer in Sekunden (`frames / fps`).
    pub fn duration_s(&self) -> f64 {
        self.frames as f64 / self.fps as f64
    }

    /// Zoom (log2) des Videobildes `i` (`0 ≤ i < frames`).
    pub fn frame_zoom(&self, i: u32) -> f64 {
        let u = i.min(self.frames - 1) as f64 / (self.frames - 1) as f64;
        let e = ease(u, self.ramp);
        if i + 1 >= self.frames {
            self.z_end
        } else {
            self.z_start + (self.z_end - self.z_start) * e
        }
    }

    /// Schlüsselbild und Bruchteil für einen Zoom: `(j, f)` mit `zoom = keyframes[j] + f`, `0 ≤ f < 1`.
    /// Videobilder zeigen Schlüsselbild `j` (außen) und `j + 1` (innen, schärfer), falls vorhanden.
    pub fn segment(&self, zoom: f64) -> (usize, f64) {
        let k = self.keyframes.len();
        let x = (zoom - self.keyframes[0]).max(0.0);
        let mut j = (x.floor() as usize).min(k - 1);
        let mut f = (x - j as f64).clamp(0.0, 1.0);
        if f >= 1.0 - 1e-9 && j + 1 < k {
            j += 1;
            f = 0.0;
        }
        if j == k - 1 {
            f = 0.0;
        }
        (j, f.min(1.0 - 1e-12))
    }

    /// Zoomgeschwindigkeit in der Mitte des Videos (Verdopplungen pro Sekunde).
    pub fn octaves_per_second(&self) -> f64 {
        let v = if self.ramp > 0.0 {
            1.0 / (1.0 - self.ramp)
        } else {
            1.0
        };
        (self.z_end - self.z_start) * v / self.duration_s()
    }
}

/// Wachstum der nötigen Iterationen mit der Tiefe: dieselbe Regel wie die automatischen Iterationen
/// der Oberfläche (`fz-app`, `autoiter::depth_rule`): `(1 + max(0, log10 Zoom)/2)^1.25`.
pub fn depth_growth(zoom_log2: f64) -> f64 {
    let z = zoom_log2 * std::f64::consts::LOG10_2;
    let z = if z.is_finite() { z.max(0.0) } else { 0.0 };
    (1.0 + z / 2.0).powf(1.25)
}

/// Iterationen eines Schlüsselbilds beim Zoom `zoom_log2` (Grundwert, vor der Rückmeldung aus der
/// Farbvorschau).
///
/// - Tiefenregel wie die automatischen Iterationen: `default_iter · depth_growth(zoom)`.
/// - Das Ziel (`end_iter` bei `z_end`) hat oft ein Vielfaches davon („Verstärkung“ `b`: tiefe
///   Minibrots brauchen viele Iterationen). Diese Verstärkung wächst mit der Tiefe von 1 auf `b`
///   (`b^(zoom/z_end)`): Was das Ziel so teuer macht, taucht erst beim Hineinzoomen auf.
/// - Hat das Ziel weniger als die Regel, gilt derselbe Faktor (< 1) überall.
/// - Ergebnis zwischen `min(default_iter, end_iter)` und `end_iter`; das letzte Schlüsselbild hat
///   genau `end_iter`.
///
/// Warum: Mit den Iterationen des Ziels (z. B. 11 Mio.) rechnet jedes Innenpixel der Übersicht 11
/// Mio. Schritte (es gibt keine Innenerkennung): Das erste Schlüsselbild eines tiefen 1080p-Videos
/// dauerte so Stunden.
pub fn keyframe_base_iterations(
    end_iter: u64,
    default_iter: u64,
    zoom_log2: f64,
    z_end: f64,
) -> u64 {
    let end_iter = end_iter.max(1);
    let default_iter = default_iter.max(1);
    if zoom_log2 >= z_end {
        return end_iter;
    }
    let rule_end = default_iter as f64 * depth_growth(z_end);
    let boost = end_iter as f64 / rule_end.max(1.0);
    let t = if z_end > 0.0 {
        (zoom_log2 / z_end).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let b = if boost >= 1.0 { boost.powf(t) } else { boost };
    let v = (default_iter as f64 * depth_growth(zoom_log2) * b).round() as u64;
    v.clamp(default_iter.min(end_iter), end_iter)
}

/// Iterationen eines Schlüsselbilds nach der Farbvorschau: Grundwert `base`, mindestens das Doppelte
/// der Fluchtzahl `late_escape` (99,5-%-Quantil der entkommenen Pixel der Vorschau, siehe
/// [`late_escape`]), höchstens `end_iter`. Das Quantil statt des Maximums: Einzelne Pixel direkt
/// am Rand entkommen erst nach Zehntausenden Schritten; für sie lohnt es nicht, jedes Innenpixel so
/// lange rechnen zu lassen (die Ansicht mit automatischen Iterationen zeigt sie ebenfalls als innen).
pub fn keyframe_iterations(end_iter: u64, base: u64, late_escape: u32) -> u64 {
    base.max(2 * late_escape as u64).min(end_iter.max(1))
}

/// 99,5-%-Quantil der Fluchtzahlen `n` (entkommene Pixel); 0 ohne solche Pixel.
pub fn late_escape(mut escaped_n: Vec<u32>) -> u32 {
    if escaped_n.is_empty() {
        return 0;
    }
    let k = ((escaped_n.len() - 1) as f64 * 0.995).round() as usize;
    let (_, v, _) = escaped_n.select_nth_unstable(k);
    *v
}

/// Zeitverlauf `[0,1] → [0,1]`: monoton, `E(0) = 0`, `E(1) = 1`. Für `ramp > 0` steigt die Geschwindigkeit
/// im ersten Anteil `ramp` per Kosinus von 0 auf ihren Höchstwert, bleibt dann konstant und fällt am Ende
/// spiegelbildlich ab (stetig differenzierbar).
pub fn ease(u: f64, ramp: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    let a = ramp.clamp(0.0, 0.5);
    if a <= 0.0 {
        return u;
    }
    let v = 1.0 / (1.0 - a);
    let start = |u: f64| {
        v * (u / 2.0 - a / (2.0 * std::f64::consts::PI) * (std::f64::consts::PI * u / a).sin())
    };
    if u < a {
        start(u)
    } else if u <= 1.0 - a {
        v * (a / 2.0 + (u - a))
    } else {
        1.0 - start(1.0 - u)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_are_aligned_to_target() {
        let p = Plan::new(0.4, 26.575, 4.0, 30, true).unwrap();
        // 26,175 Verdopplungen → 27 Abschnitte → 28 Schlüsselbilder
        assert_eq!(p.keyframe_count(), 28);
        assert_eq!(*p.keyframes.last().unwrap(), 26.575);
        assert!(p.keyframes[0] <= 0.4 && p.keyframes[0] > 0.4 - 1.0);
        for w in p.keyframes.windows(2) {
            assert!((w[1] - w[0] - 1.0).abs() < 1e-12);
        }
        assert_eq!(p.frames, 120);
        // Ganzzahliger Abstand: kein überflüssiges Schlüsselbild
        let q = Plan::new(0.0, 10.0, 2.0, 30, false).unwrap();
        assert_eq!(q.keyframe_count(), 11);
        assert_eq!(q.keyframes[0], 0.0);
        assert!(Plan::new(5.0, 5.5, 4.0, 30, true).is_err());
        assert!(Plan::new(0.0, 5.0, 0.0, 30, true).is_err());
    }

    #[test]
    fn easing_is_monotonic_and_smooth() {
        for ramp in [0.0, 0.05, 0.2, 0.5] {
            let mut prev = ease(0.0, ramp);
            assert!(prev.abs() < 1e-12);
            let n = 10_000;
            let mut max_step: f64 = 0.0;
            let mut prev_step = 0.0;
            let mut max_jerk: f64 = 0.0;
            for i in 1..=n {
                let e = ease(i as f64 / n as f64, ramp);
                let step = e - prev;
                assert!(step >= -1e-15, "nicht monoton bei ramp={ramp}, i={i}");
                max_step = max_step.max(step);
                if i > 1 {
                    max_jerk = max_jerk.max((step - prev_step).abs());
                }
                prev_step = step;
                prev = e;
            }
            assert!((prev - 1.0).abs() < 1e-12);
            // Keine Sprünge in der Geschwindigkeit (C1): Änderung pro Schritt klein gegenüber dem Schritt
            assert!(
                max_jerk < max_step * 0.01 + 1e-12,
                "ramp={ramp}: jerk {max_jerk} step {max_step}"
            );
        }
        // Konstante Geschwindigkeit in der Mitte
        let r = 0.2;
        let d1 = ease(0.4, r) - ease(0.3, r);
        let d2 = ease(0.7, r) - ease(0.6, r);
        assert!((d1 - d2).abs() < 1e-12);
    }

    #[test]
    fn frames_cover_start_to_end_monotonically() {
        let p = Plan::new(-0.6, 40.2, 3.0, 60, true).unwrap();
        assert_eq!(p.frame_zoom(0), -0.6);
        assert_eq!(p.frame_zoom(p.frames - 1), 40.2);
        let mut prev = f64::NEG_INFINITY;
        let mut prev_seg = (0usize, 0.0f64);
        for i in 0..p.frames {
            let z = p.frame_zoom(i);
            assert!(z >= prev);
            prev = z;
            let (j, f) = p.segment(z);
            assert!((0.0..1.0).contains(&f));
            assert!((p.keyframes[j] + f - z).abs() < 1e-9 || j == p.keyframe_count() - 1);
            // Schlüsselbilder werden der Reihe nach gebraucht
            assert!(j >= prev_seg.0);
            prev_seg = (j, f);
        }
        assert_eq!(p.segment(40.2), (p.keyframe_count() - 1, 0.0));
        // Grenze genau auf einem Schlüsselbild
        let (j, f) = p.segment(p.keyframes[3]);
        assert_eq!(j, 3);
        assert!(f.abs() < 1e-9);
        let (j, f) = p.segment(p.keyframes[3] - 1e-12);
        assert!(j == 3 && f < 1e-9 || j == 2 && f > 0.999);
    }

    #[test]
    fn keyframe_iterations_follow_depth() {
        // Ziel 1e135 mit 11 Mio. Iterationen (Nutzerbericht): Übersicht wie die Tiefenregel
        let z_end = 135.0 / std::f64::consts::LOG10_2;
        let base0 = keyframe_base_iterations(11_000_000, 1000, 0.4, z_end);
        assert!((1000..1200).contains(&base0), "{base0}");
        let mid = keyframe_base_iterations(11_000_000, 1000, z_end / 2.0, z_end);
        assert!((300_000..1_500_000).contains(&mid), "{mid}");
        assert_eq!(
            keyframe_base_iterations(11_000_000, 1000, z_end, z_end),
            11_000_000
        );
        // monoton in der Tiefe
        let mut prev = 0;
        for z in [0.0, 10.0, 50.0, 200.0, 400.0, z_end] {
            let v = keyframe_base_iterations(11_000_000, 1000, z, z_end);
            assert!(v >= prev);
            prev = v;
        }
        // nie unter dem Formel-Standard, nie über dem Ziel
        assert_eq!(keyframe_base_iterations(5_000, 1000, 0.0, 400.0), 1000);
        assert_eq!(keyframe_base_iterations(500, 1000, 0.0, 400.0), 500);
        assert_eq!(keyframe_base_iterations(500, 1000, 400.0, 400.0), 500);
        // Ziel unter der Regel: gleicher Faktor überall
        let low = keyframe_base_iterations(20_000, 1000, 200.0, 400.0);
        assert!((1000..20_000).contains(&low), "{low}");
        // Rückmeldung aus der Vorschau
        assert_eq!(keyframe_iterations(1_000_000, 8_000, 100), 8_000);
        assert_eq!(keyframe_iterations(1_000_000, 8_000, 5_000), 10_000);
        assert_eq!(keyframe_iterations(1_000_000, 8_000, 900_000), 1_000_000);
        // Quantil: wenige Ausreißer zählen nicht
        let mut v: Vec<u32> = (0..1000).map(|i| 10 + i % 50).collect();
        v.extend([22_000, 15_000, 10_000]);
        assert!(late_escape(v) < 100);
        assert_eq!(late_escape(Vec::new()), 0);
    }

    #[test]
    fn speed() {
        let p = Plan::new(0.0, 30.0, 10.0, 30, false).unwrap();
        assert!((p.octaves_per_second() - 3.0).abs() < 1e-9);
        let q = Plan::new(0.0, 30.0, 10.0, 30, true).unwrap();
        assert!(q.octaves_per_second() > 3.0);
    }
}
