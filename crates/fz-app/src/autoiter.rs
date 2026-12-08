//! Automatische Iterationszahl.
//!
//! Regel (zwei Teile):
//! 1. **Tiefe:** `basis = Standard · (1 + max(0, log10 Zoom)/2)^1.25`. Zoom 1e10 → ≈ 9× Standard,
//!    1e100 → ≈ 136×, 1e300 → ≈ 530× (Mandelbrot: 9 400 / 136 000 / 530 000).
//! 2. **Rückmeldung aus dem fertigen Bild:** Entkommen mehr als 0,5 % aller Pixel erst in der oberen
//!    Hälfte (`n ≥ Grenze/2`) und gibt es Innenpixel, sind Ränder vermutlich abgeschnitten → Faktor
//!    `boost` verdoppeln und neu rechnen (höchstens 3× in Folge ohne Nutzeraktion, Faktor höchstens 64).
//!    Ebenso, wenn mehr als die Hälfte des Bildes innen liegt und über ein Viertel der entkommenen Pixel
//!    spät entkommt (tiefe Minibrot-Umgebung: sonst bliebe das Bild fast schwarz).
//!    Liegt die größte Fluchtzahl unter 10 % der Grenze, wird der Faktor beim nächsten Schritt halbiert.
//! 3. **Gespeicherte Orte** (Datei, Fundorte, Orte, PNG) bringen ihre Iterationszahl mit: Am gespeicherten
//!    Zoom gilt **genau** diese Zahl ([`AutoIter::pin`]), auch wenn die Regel mehr oder weniger ergäbe;
//!    die Rückmeldung aus dem Bild ändert sie dort nicht. Ist sie größer als die Regel, wird zudem der
//!    Faktor so gesetzt, dass sie beim Weiterzoomen mitwächst ([`AutoIter::adopt`]).
//!
//! Ergebnis = `basis · boost`, begrenzt auf [Standard, 20 Mio.].

use fz_core::RawImage;
use fz_core::types::flags;

/// Obergrenze der automatischen Iterationen.
pub const MAX_AUTO_ITER: u64 = 20_000_000;
const MAX_BOOST: f64 = 64.0;
/// Anteil „später“ Fluchtpixel, ab dem erhöht wird.
const LATE_THRESHOLD: f32 = 0.005;

/// Iterationen nur aus der Tiefe.
pub fn depth_rule(default_iter: u64, zoom_log10: f64) -> u64 {
    let z = if zoom_log10.is_finite() { zoom_log10.max(0.0) } else { 0.0 };
    let f = (1.0 + z / 2.0).powf(1.25);
    ((default_iter.max(1) as f64) * f).round().min(MAX_AUTO_ITER as f64) as u64
}

/// Kennzahlen eines fertigen Rohbilds für die Automatik.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewIterStats {
    /// Anteil aller Pixel, die erst bei `n ≥ max_iter/2` entkommen sind.
    pub late_fraction: f32,
    /// Anteil der entkommenen Pixel, die erst bei `n ≥ max_iter/2` entkommen sind.
    pub late_share_of_escaped: f32,
    /// Anteil der Innenpixel.
    pub interior_fraction: f32,
    /// Größte Fluchtzahl.
    pub max_escaped: u32,
    /// Zahl der entkommenen Pixel.
    pub escaped: u64,
}

impl ViewIterStats {
    pub fn from_raw(raw: &RawImage, max_iter: u64) -> ViewIterStats {
        let half = (max_iter / 2).min(u32::MAX as u64) as u32;
        let mut s = ViewIterStats::default();
        let (mut late, mut interior) = (0u64, 0u64);
        for p in &raw.pixels {
            if p.flags & flags::INTERIOR != 0 {
                interior += 1;
            } else if p.flags & flags::ESCAPED != 0 {
                s.escaped += 1;
                s.max_escaped = s.max_escaped.max(p.n);
                if p.n >= half {
                    late += 1;
                }
            }
        }
        let total = raw.pixels.len().max(1) as f32;
        s.late_fraction = late as f32 / total;
        s.late_share_of_escaped = if s.escaped > 0 { late as f32 / s.escaped as f32 } else { 0.0 };
        s.interior_fraction = interior as f32 / total;
        s
    }
}

/// Zustand der Automatik (lernt aus den fertigen Bildern).
#[derive(Clone, Debug, PartialEq)]
pub struct AutoIter {
    pub boost: f64,
    /// Gespeicherte Iterationen eines Orts: `(Zoom als log10, Iterationen)`. Gilt, solange der Zoom gleich
    /// bleibt (Verschieben ändert nichts, Zoomen beendet es).
    pinned: Option<(f64, u64)>,
    /// Für welche Ansicht (view_generation) die Rückmeldung schon ausgewertet wurde.
    last_observed: u64,
    /// Wie oft in Folge erhöht wurde (Schutz gegen Endlosschleifen).
    consecutive_raises: u32,
}

impl Default for AutoIter {
    fn default() -> Self {
        AutoIter { boost: 1.0, pinned: None, last_observed: 0, consecutive_raises: 0 }
    }
}

/// Was die Rückmeldung bewirkt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    /// Nichts zu tun.
    Keep,
    /// Mehr Iterationen nötig: sofort neu rechnen.
    Raise,
    /// Weniger würden reichen: beim nächsten Schritt anwenden (kein Neurechnen).
    Lower,
}

impl AutoIter {
    /// Iterationszahl für einen Ort.
    pub fn value(&self, default_iter: u64, zoom_log10: f64) -> u64 {
        if let Some((z, it)) = self.pinned
            && (z - zoom_log10).abs() < 1e-9
        {
            return it;
        }
        let base = depth_rule(default_iter, zoom_log10) as f64;
        (base * self.boost).round().clamp(default_iter.max(1) as f64, MAX_AUTO_ITER as f64) as u64
    }

    /// Wertet eine fertige Ansicht aus (`max_iter` = damit gerechnet).
    pub fn observe(&mut self, view_generation: u64, s: &ViewIterStats, max_iter: u64) -> Feedback {
        if view_generation <= self.last_observed {
            return Feedback::Keep;
        }
        self.last_observed = view_generation;
        // Am gespeicherten Ort bleiben dessen Iterationen
        if self.pinned.is_some_and(|(_, it)| it == max_iter) {
            return Feedback::Keep;
        }
        let can_raise = self.consecutive_raises < 3 && self.boost < MAX_BOOST && max_iter < MAX_AUTO_ITER;
        let mostly_inside_and_late = s.interior_fraction > 0.5 && s.late_share_of_escaped > 0.25;
        let cut_off = (s.late_fraction > LATE_THRESHOLD || mostly_inside_and_late) && s.interior_fraction > 0.0005;
        // Alles innen: Vielleicht liegen die Ränder hinter der Grenze (nur ein Versuch).
        let all_inside = s.escaped == 0 && s.interior_fraction > 0.999 && self.consecutive_raises == 0;
        if (cut_off || all_inside) && can_raise {
            self.boost = (self.boost * 2.0).min(MAX_BOOST);
            self.consecutive_raises += 1;
            return Feedback::Raise;
        }
        if cut_off || all_inside {
            return Feedback::Keep;
        }
        self.consecutive_raises = 0;
        if s.escaped > 0 && (s.max_escaped as u64) * 10 < max_iter && self.boost > 1.0 {
            self.boost = (self.boost * 0.5).max(1.0);
            return Feedback::Lower;
        }
        Feedback::Keep
    }

    /// Gespeicherten Ort übernehmen: Bringt er mehr Iterationen mit als die Tiefenregel, wird der Faktor
    /// so gesetzt, dass sie erhalten bleiben (und beim Weiterzoomen mitwachsen).
    pub fn adopt(&mut self, default_iter: u64, zoom_log10: f64, max_iter: u64) {
        let base = depth_rule(default_iter, zoom_log10) as f64;
        let want = max_iter as f64 / base.max(1.0);
        if want > self.boost {
            self.boost = want.min(MAX_BOOST);
        }
    }

    /// Gespeicherten Ort genau übernehmen: Am Zoom `zoom_log10` gilt `max_iter` (siehe Moduldoku).
    pub fn pin(&mut self, zoom_log10: f64, max_iter: u64) {
        self.pinned = (zoom_log10.is_finite() && max_iter > 0).then_some((zoom_log10, max_iter));
    }

    /// Gilt gerade eine gespeicherte Iterationszahl?
    pub fn is_pinned_at(&self, zoom_log10: f64) -> bool {
        self.pinned.is_some_and(|(z, _)| (z - zoom_log10).abs() < 1e-9)
    }

    /// Neue Formel oder Sprung an einen fremden Ort: Gelerntes vergessen.
    pub fn reset(&mut self) {
        self.boost = 1.0;
        self.pinned = None;
        self.consecutive_raises = 0;
    }

    /// Nach einer Nutzeraktion (Zoomen/Verschieben) darf wieder erhöht werden.
    pub fn user_moved(&mut self) {
        self.consecutive_raises = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::RawPixel;

    fn stats(late: f32, interior: f32, max_escaped: u32) -> ViewIterStats {
        ViewIterStats {
            late_fraction: late,
            late_share_of_escaped: late / (1.0 - interior).max(1e-6),
            interior_fraction: interior,
            max_escaped,
            escaped: 1000,
        }
    }

    #[test]
    fn depth_rule_grows_monotonically() {
        assert_eq!(depth_rule(1000, 0.0), 1000);
        assert_eq!(depth_rule(1000, -3.0), 1000, "herausgezoomt: nie weniger als Standard");
        let mut prev = 0;
        for z in [0.0, 1.0, 5.0, 10.0, 50.0, 100.0, 300.0, 1000.0] {
            let v = depth_rule(1000, z);
            assert!(v >= prev, "{z}: {v} < {prev}");
            prev = v;
        }
        let v10 = depth_rule(1000, 10.0);
        assert!((8000..12000).contains(&v10), "1e10: {v10}");
        let v100 = depth_rule(1000, 100.0);
        assert!((100_000..200_000).contains(&v100), "1e100: {v100}");
        assert!(depth_rule(1000, 1e9) <= MAX_AUTO_ITER);
        assert_eq!(depth_rule(1000, f64::NAN), 1000);
    }

    #[test]
    fn raises_when_many_pixels_escape_late() {
        let mut a = AutoIter::default();
        let it = a.value(1000, 0.0);
        assert_eq!(it, 1000);
        assert_eq!(a.observe(1, &stats(0.02, 0.2, 990), it), Feedback::Raise);
        assert_eq!(a.value(1000, 0.0), 2000);
        // dieselbe Ansicht wird nicht doppelt ausgewertet
        assert_eq!(a.observe(1, &stats(0.02, 0.2, 990), it), Feedback::Keep);
        // wenige späte Pixel: kein Grund zu erhöhen
        let mut b = AutoIter::default();
        assert_eq!(b.observe(1, &stats(0.001, 0.2, 990), 1000), Feedback::Keep);
    }

    #[test]
    fn raising_is_bounded() {
        let mut a = AutoIter::default();
        let mut raises = 0;
        for g in 1..20 {
            let it = a.value(1000, 0.0);
            if a.observe(g, &stats(0.05, 0.3, it as u32 - 1), it) == Feedback::Raise {
                raises += 1;
            }
        }
        assert_eq!(raises, 3, "ohne Nutzeraktion höchstens 3 Erhöhungen in Folge");
        a.user_moved();
        let it = a.value(1000, 0.0);
        assert_eq!(a.observe(100, &stats(0.05, 0.3, 10), it), Feedback::Raise);
    }

    #[test]
    fn lowers_when_far_below_limit() {
        let mut a = AutoIter { boost: 8.0, ..Default::default() };
        let it = a.value(1000, 0.0);
        assert_eq!(a.observe(1, &stats(0.0, 0.1, 50), it), Feedback::Lower);
        assert_eq!(a.boost, 4.0);
        a.reset();
        assert_eq!(a.boost, 1.0);
    }

    #[test]
    fn raises_when_mostly_inside_and_the_rest_escapes_late() {
        // Tiefe Minibrot-Umgebung: 99,8 % innen, die wenigen entkommenen Pixel alle spät
        let mut a = AutoIter::default();
        assert_eq!(a.observe(1, &stats(0.0015, 0.998, 990), 1000), Feedback::Raise);
        // Großes Minibrot mit gewöhnlichem Rand (späte Pixel selten): nicht erhöhen
        let mut b = AutoIter::default();
        assert_eq!(b.observe(1, &stats(0.0005, 0.6, 990), 1000), Feedback::Keep);
    }

    #[test]
    fn adopt_keeps_saved_iterations() {
        let mut a = AutoIter::default();
        let z = 97.0;
        let auto = a.value(1000, z);
        a.adopt(1000, z, 1_000_000);
        let v = a.value(1000, z);
        assert!(v >= 999_000 && v > auto, "{v}");
        // weniger als die Regel: nichts ändern
        let mut b = AutoIter::default();
        b.adopt(1000, z, 10);
        assert_eq!(b.value(1000, z), auto);
    }

    #[test]
    fn pinned_iterations_are_exact_until_zoom_changes() {
        let mut a = AutoIter::default();
        let z = 50.0;
        let rule = a.value(1000, z);
        // weniger als die Regel: trotzdem genau
        a.pin(z, 1234);
        assert_eq!(a.value(1000, z), 1234);
        assert!(a.is_pinned_at(z));
        // die Rückmeldung ändert nichts
        assert_eq!(a.observe(1, &stats(0.3, 0.3, 1200), 1234), Feedback::Keep);
        assert_eq!(a.value(1000, z), 1234);
        // anderer Zoom: wieder die Regel
        assert_eq!(a.value(1000, z + 0.3), a.value(1000, z + 0.3));
        assert_ne!(a.value(1000, z + 0.3), 1234);
        assert!(a.value(1000, z + 0.3) >= rule);
        a.reset();
        assert_eq!(a.value(1000, z), rule);
    }

    #[test]
    fn no_interior_means_no_raise() {
        let mut a = AutoIter::default();
        assert_eq!(a.observe(1, &stats(0.3, 0.0, 999), 1000), Feedback::Keep);
    }

    #[test]
    fn stats_from_raw() {
        let mut img = RawImage::new(4, 1);
        img.pixels[0] = RawPixel { n: 10, frac: 0.0, de: 0.0, flags: flags::ESCAPED };
        img.pixels[1] = RawPixel { n: 600, frac: 0.0, de: 0.0, flags: flags::ESCAPED };
        img.pixels[2] = RawPixel { n: 1000, frac: 0.0, de: 0.0, flags: flags::INTERIOR };
        img.pixels[3] = RawPixel { n: 3, frac: 0.0, de: 0.0, flags: flags::CONVERGED };
        let s = ViewIterStats::from_raw(&img, 1000);
        assert_eq!(s.escaped, 2);
        assert_eq!(s.max_escaped, 600);
        assert!((s.late_fraction - 0.25).abs() < 1e-6);
        assert!((s.late_share_of_escaped - 0.5).abs() < 1e-6);
        assert!((s.interior_fraction - 0.25).abs() < 1e-6);
    }
}
