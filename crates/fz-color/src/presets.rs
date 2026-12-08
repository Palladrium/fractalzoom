//! Verlaufsvorlagen und Zufallsverläufe.
//!
//! Alle Vorlagen sind für die **zyklische** Verwendung gedacht: Der letzte Farbpunkt läuft weich in den
//! ersten über (siehe [`crate::Gradient`]), damit beim mehrfachen Durchlaufen keine Naht entsteht.
//! Die Namen sind deutsch und zugleich Schlüssel (gespeicherte Färbungen, Lesezeichen, Skripte,
//! [`by_name`]); die Oberfläche übersetzt sie erst beim Anzeigen (`fz_i18n::tr`), ebenso Namen und
//! Beschreibungen der Stile.

use crate::{Bands, ColorStop, Coloring, Glow, Gradient, IterCycle, IterRule, Post, Relief, RuleKind, Transfer, oklab};
use fz_i18n::n_;

fn g(name: &str, stops: &[(f32, [u8; 3])]) -> Gradient {
    Gradient { name: name.to_string(), stops: stops.iter().map(|&(pos, color)| ColorStop { pos, color }).collect() }
}

/// Standardverlauf: Nachtblau – Weiß – Gold – Dunkelbraun.
pub fn default_gradient() -> Gradient {
    g(
        n_("Nachtgold"),
        &[
            (0.0, [0, 7, 100]),
            (0.16, [32, 107, 203]),
            (0.42, [237, 255, 255]),
            (0.6425, [255, 170, 0]),
            (0.8575, [0, 2, 0]),
        ],
    )
}

/// Alle Vorlagen (Reihenfolge = Anzeige in der Oberfläche).
pub fn all() -> Vec<Gradient> {
    vec![
        default_gradient(),
        g(
            n_("Feuer"),
            &[
                (0.0, [8, 0, 0]),
                (0.2, [128, 10, 4]),
                (0.4, [232, 72, 8]),
                (0.55, [255, 176, 36]),
                (0.68, [255, 246, 196]),
                (0.82, [244, 120, 20]),
                (0.92, [96, 8, 2]),
            ],
        ),
        g(
            n_("Eis"),
            &[
                (0.0, [4, 12, 38]),
                (0.22, [30, 72, 140]),
                (0.45, [120, 196, 236]),
                (0.6, [240, 252, 255]),
                (0.75, [148, 200, 230]),
                (0.9, [24, 48, 96]),
            ],
        ),
        g(
            n_("Ozean"),
            &[
                (0.0, [2, 22, 42]),
                (0.2, [0, 82, 112]),
                (0.4, [24, 170, 170]),
                (0.55, [160, 232, 210]),
                (0.66, [246, 232, 190]),
                (0.8, [40, 120, 160]),
                (0.92, [6, 40, 80]),
            ],
        ),
        g(
            n_("Sonnenuntergang"),
            &[
                (0.0, [36, 10, 64]),
                (0.18, [120, 24, 110]),
                (0.36, [226, 60, 96]),
                (0.52, [255, 138, 76]),
                (0.66, [255, 214, 120]),
                (0.8, [190, 70, 120]),
                (0.92, [70, 20, 90]),
            ],
        ),
        g(
            n_("Wald"),
            &[
                (0.0, [8, 24, 12]),
                (0.2, [32, 82, 34]),
                (0.4, [108, 140, 48]),
                (0.55, [208, 196, 120]),
                (0.68, [244, 236, 200]),
                (0.82, [86, 120, 52]),
                (0.93, [20, 52, 26]),
            ],
        ),
        g(
            n_("Neon"),
            &[
                (0.0, [6, 0, 20]),
                (0.15, [255, 0, 170]),
                (0.3, [30, 0, 60]),
                (0.48, [0, 240, 255]),
                (0.62, [0, 20, 50]),
                (0.78, [170, 255, 0]),
                (0.9, [10, 30, 0]),
            ],
        ),
        g(
            n_("Pastell"),
            &[
                (0.0, [250, 200, 214]),
                (0.2, [214, 196, 246]),
                (0.4, [182, 216, 250]),
                (0.6, [188, 240, 214]),
                (0.8, [252, 226, 184]),
            ],
        ),
        g(n_("Graustufen"), &[(0.0, [8, 8, 8]), (0.5, [246, 246, 246])]),
        g(
            n_("Polarlicht"),
            &[
                (0.0, [4, 8, 28]),
                (0.2, [12, 64, 90]),
                (0.38, [20, 190, 130]),
                (0.5, [180, 255, 170]),
                (0.62, [60, 160, 150]),
                (0.78, [120, 60, 180]),
                (0.9, [30, 14, 70]),
            ],
        ),
        g(
            n_("Lava"),
            &[
                (0.0, [10, 4, 4]),
                (0.3, [70, 10, 8]),
                (0.5, [200, 30, 10]),
                (0.62, [255, 120, 20]),
                (0.7, [255, 220, 120]),
                (0.8, [160, 20, 10]),
                (0.9, [40, 6, 6]),
            ],
        ),
        g(
            n_("Kupfer"),
            &[
                (0.0, [24, 12, 8]),
                (0.22, [110, 52, 26]),
                (0.42, [196, 110, 60]),
                (0.58, [240, 196, 140]),
                (0.7, [255, 240, 214]),
                (0.84, [150, 80, 44]),
            ],
        ),
        g(
            n_("Regenbogen"),
            &[
                (0.0, [230, 40, 60]),
                (0.16, [250, 150, 30]),
                (0.33, [240, 230, 60]),
                (0.5, [60, 200, 90]),
                (0.66, [30, 150, 230]),
                (0.83, [140, 70, 220]),
            ],
        ),
        g(
            n_("Mitternacht"),
            &[
                (0.0, [0, 0, 8]),
                (0.25, [16, 30, 110]),
                (0.45, [70, 110, 220]),
                (0.58, [220, 228, 255]),
                (0.72, [60, 80, 170]),
                (0.88, [8, 10, 50]),
            ],
        ),
        g(
            n_("Wüste"),
            &[
                (0.0, [60, 26, 14]),
                (0.2, [170, 80, 40]),
                (0.38, [228, 160, 90]),
                (0.52, [250, 228, 180]),
                (0.66, [120, 170, 210]),
                (0.8, [200, 120, 70]),
                (0.92, [110, 46, 24]),
            ],
        ),
        g(
            n_("Kirschblüte"),
            &[
                (0.0, [255, 248, 246]),
                (0.2, [250, 186, 206]),
                (0.4, [214, 80, 130]),
                (0.58, [90, 20, 60]),
                (0.74, [200, 90, 140]),
                (0.88, [252, 214, 222]),
            ],
        ),
        g(
            n_("Gift"),
            &[
                (0.0, [4, 12, 4]),
                (0.22, [30, 80, 10]),
                (0.42, [140, 220, 20]),
                (0.54, [240, 255, 110]),
                (0.68, [60, 150, 30]),
                (0.86, [10, 40, 10]),
            ],
        ),
        g(
            n_("Sepia"),
            &[
                (0.0, [28, 20, 14]),
                (0.25, [100, 72, 46]),
                (0.5, [196, 160, 112]),
                (0.65, [246, 234, 208]),
                (0.82, [140, 104, 70]),
            ],
        ),
        g(
            n_("Galaxie"),
            &[
                (0.0, [6, 2, 20]),
                (0.2, [50, 16, 100]),
                (0.38, [150, 40, 160]),
                (0.5, [250, 150, 210]),
                (0.58, [255, 244, 250]),
                (0.7, [90, 110, 220]),
                (0.86, [20, 20, 70]),
            ],
        ),
        g(
            n_("Tropen"),
            &[
                (0.0, [0, 60, 70]),
                (0.18, [0, 170, 150]),
                (0.34, [250, 240, 160]),
                (0.5, [255, 120, 90]),
                (0.66, [220, 40, 100]),
                (0.82, [60, 30, 90]),
            ],
        ),
    ]
}

/// Vorlage nach Namen (Groß-/Kleinschreibung egal).
pub fn by_name(name: &str) -> Option<Gradient> {
    all().into_iter().find(|g| g.name.eq_ignore_ascii_case(name)).or_else(|| v2_gradients().into_iter().find(|g| g.name.eq_ignore_ascii_case(name)))
}

/// Verläufe der Stile (Färbung V2), auch einzeln wählbar.
pub fn v2_gradients() -> Vec<Gradient> {
    vec![
        g(
            n_("Kupferblech"),
            &[
                (0.0, [22, 9, 5]),
                (0.17, [96, 40, 20]),
                (0.34, [178, 92, 48]),
                (0.48, [232, 158, 98]),
                (0.58, [255, 226, 182]),
                (0.7, [200, 112, 58]),
                (0.85, [74, 30, 14]),
            ],
        ),
        g(
            n_("Saphir"),
            &[
                (0.0, [2, 5, 26]),
                (0.18, [8, 26, 104]),
                (0.38, [24, 82, 206]),
                (0.5, [110, 180, 255]),
                (0.58, [226, 242, 255]),
                (0.68, [52, 112, 228]),
                (0.84, [8, 18, 78]),
            ],
        ),
        g(
            n_("Neonfaden"),
            &[(0.0, [255, 36, 196]), (0.33, [36, 196, 255]), (0.66, [176, 255, 56])],
        ),
        g(
            n_("Pastellkontur"),
            &[
                (0.0, [250, 178, 150]),
                (0.2, [140, 190, 250]),
                (0.4, [160, 236, 150]),
                (0.6, [250, 226, 120]),
                (0.8, [200, 160, 250]),
            ],
        ),
        g(
            n_("Glut"),
            &[
                (0.0, [6, 2, 2]),
                (0.25, [120, 16, 6]),
                (0.45, [236, 90, 12]),
                (0.58, [255, 200, 80]),
                (0.66, [255, 250, 220]),
                (0.8, [190, 50, 10]),
            ],
        ),
    ]
}

/// Ein Stil: komplette Färbung (Verlauf und Effekte) mit Namen und Beschreibung.
#[derive(Clone, Debug)]
pub struct Look {
    /// Kurzname (Dateinamen, Skripte).
    pub key: &'static str,
    /// Anzeigename.
    pub name: &'static str,
    pub description: &'static str,
    pub coloring: Coloring,
}

fn v2g(name: &str) -> Gradient {
    v2_gradients().into_iter().find(|g| g.name == name).expect("Verlauf")
}

/// Stile der Färbung V2 (Reihenfolge = Anzeige). Alle wirken ohne Neuberechnung.
pub fn looks() -> Vec<Look> {
    let base = Coloring::default;
    vec![
        Look {
            key: "kupfer-relief",
            name: n_("Kupfer-Relief"),
            description: n_("Getriebenes Kupfer: Relief mit Licht von links oben und metallischem Glanz."),
            coloring: Coloring {
                gradient: v2g("Kupferblech"),
                transfer: Transfer::Log,
                density: 1.5,
                relief: Relief { strength: 0.9, height: 1.0, balance: 1.0, azimuth: 135.0, elevation: 35.0, gloss: 0.5, shininess: 40.0, metal: 0.7 },
                post: Post { contrast: 1.1, ..Post::default() },
                ..base()
            },
        },
        Look {
            key: "saphir",
            name: n_("Saphir"),
            description: n_("Tiefblau mit hellen Glanzlichtern, wie geschliffener Edelstein."),
            coloring: Coloring {
                gradient: v2g("Saphir"),
                transfer: Transfer::Histogram,
                density: 2.0,
                relief: Relief { strength: 0.7, height: 0.8, balance: 1.0, azimuth: 120.0, elevation: 40.0, gloss: 0.8, shininess: 60.0, metal: 0.3 },
                post: Post { saturation: 1.15, ..Post::default() },
                ..base()
            },
        },
        Look {
            key: "streifen-seide",
            name: n_("Seidenstreifen"),
            description: n_("Feine Streifen um das Fraktal (Stripe Average), wie gefaltete Seide – auch in großer Tiefe."),
            coloring: Coloring {
                gradient: v2g("Saphir"),
                transfer: Transfer::Log,
                density: 0.8,
                stripe: crate::StripeColoring { enabled: true, weight: 0.7, palette_density: 1.0, ..Default::default() },
                post: Post { contrast: 1.1, ..Post::default() },
                ..base()
            },
        },
        Look {
            key: "neon-filament",
            name: n_("Neon-Filament"),
            description: n_("Leuchtende Fäden auf Schwarz: nur die Nähe zum Fraktal leuchtet."),
            coloring: Coloring {
                gradient: v2g("Neonfaden"),
                transfer: Transfer::Log,
                density: 0.3,
                glow: Glow { strength: 1.0, width: 0.9, core: 0.2 },
                post: Post { contrast: 1.1, saturation: 1.3, ..Post::default() },
                ..base()
            },
        },
        Look {
            key: "konturbaender",
            name: n_("Konturbänder"),
            description: n_("Harte Farbbänder mit schwarzen Trennlinien und leichtem Relief."),
            coloring: Coloring {
                gradient: v2g("Pastellkontur"),
                transfer: Transfer::Histogram,
                density: 2.0,
                bands: Bands { steps: 12, lines: 0.9, line_width: 0.01, hardness: 0.0 },
                relief: Relief { strength: 0.5, height: 1.0, balance: 1.0, ..Relief::default() },
                ..base()
            },
        },
        Look {
            key: "hoehenlinien",
            name: n_("Höhenlinien"),
            description: n_("Eine feine schwarze Linie bei jeder ganzen Iteration, wie auf einer Landkarte."),
            coloring: Coloring {
                gradient: v2g("Glut"),
                transfer: Transfer::Log,
                density: 1.5,
                rules: vec![IterRule { kind: RuleKind::Periodic, from: 0.0, every: 1, width: 0.12, ..IterRule::default() }],
                relief: Relief { strength: 0.6, height: 1.0, balance: 1.0, gloss: 0.2, metal: 0.5, ..Relief::default() },
                ..base()
            },
        },
        Look {
            key: "schwarze-ringe",
            name: n_("Schwarze Ringe"),
            description: n_("Exakter Iterationsmodus (48 Iterationen je Farbdurchlauf), jede 6. Iteration schwarz."),
            coloring: Coloring {
                gradient: v2g("Glut"),
                cycle: IterCycle { enabled: true, period: 48.0, start: 0.0 },
                rules: vec![IterRule { kind: RuleKind::Periodic, from: 0.0, every: 6, width: 1.0, ..IterRule::default() }],
                relief: Relief { strength: 0.6, height: 1.0, balance: 1.0, ..Relief::default() },
                ..base()
            },
        },
    ]
}

/// Kleiner deterministischer Zufallsgenerator (SplitMix64), damit Zufallsverläufe reproduzierbar sind.
#[derive(Clone, Debug)]
pub struct SplitMix(u64);

impl SplitMix {
    pub fn new(seed: u64) -> SplitMix {
        SplitMix(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Gleichverteilt in `[0, 1)`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// Farbe aus OkLCh (Helligkeit `l` in `[0,1]`, Buntheit `c`, Farbton `h` in Grad) → sRGB8 (geklemmt).
pub fn oklch_to_srgb8(l: f32, c: f32, h_deg: f32) -> [u8; 3] {
    let h = h_deg.to_radians();
    oklab::oklab_to_srgb8([l, c * h.cos(), c * h.sin()])
}

/// Harmonischer Zufallsverlauf (zyklisch): wechselt zwischen dunklen und hellen Punkten, Farbtöne nach
/// einem zufälligen Schema (benachbart, komplementär, Dreiklang). Gleicher `seed` → gleicher Verlauf.
pub fn random(seed: u64) -> Gradient {
    let mut r = SplitMix::new(seed ^ 0x5EED_F2AC_7A10_0001);
    let base = r.range(0.0, 360.0);
    let scheme = r.next_u64() % 4;
    let n = 4 + (r.next_u64() % 3) as usize; // 4..6 Punkte
    let hue_of = |i: usize, r: &mut SplitMix| -> f32 {
        let jitter = r.range(-12.0, 12.0);
        let h = match scheme {
            0 => base + i as f32 * 28.0,                               // benachbart
            1 => base + if i.is_multiple_of(2) { 0.0 } else { 180.0 }, // komplementär
            2 => base + (i % 3) as f32 * 120.0,                        // Dreiklang
            _ => base + i as f32 * (360.0 / n as f32),                 // Farbkreis
        };
        (h + jitter).rem_euclid(360.0)
    };
    // Gleichmäßige Abstände mit etwas Zufall; Helligkeit abwechselnd dunkel/hell für Kontrast.
    let mut stops = Vec::with_capacity(n);
    let dark_first = r.next_u64().is_multiple_of(2);
    for i in 0..n {
        let pos = (i as f32 + r.range(-0.18, 0.18)) / n as f32;
        let dark = i.is_multiple_of(2) == dark_first;
        let (l, c) =
            if dark { (r.range(0.12, 0.32), r.range(0.04, 0.12)) } else { (r.range(0.68, 0.95), r.range(0.06, 0.18)) };
        let h = hue_of(i, &mut r);
        stops.push(ColorStop { pos: pos.clamp(0.0, 0.999), color: oklch_to_srgb8(l, c, h) });
    }
    stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    Gradient { name: n_("Zufall").to_string(), stops }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_valid_and_distinct() {
        let all = all();
        assert!(all.len() >= 16, "zu wenige Vorlagen: {}", all.len());
        let mut names = std::collections::HashSet::new();
        for g in &all {
            assert!(names.insert(g.name.clone()), "doppelter Name {}", g.name);
            assert!(g.stops.len() >= 2, "{}: zu wenige Punkte", g.name);
            for s in &g.stops {
                assert!((0.0..1.0).contains(&s.pos), "{}: Position {}", g.name, s.pos);
            }
            // aufsteigend sortiert
            assert!(g.stops.windows(2).all(|w| w[0].pos < w[1].pos), "{}: unsortiert", g.name);
            assert_eq!(g.lut().len(), crate::LUT_SIZE);
        }
        assert_eq!(by_name("feuer").unwrap().name, "Feuer");
        assert!(by_name("gibt es nicht").is_none());
    }

    #[test]
    fn cyclic_seam_is_smooth() {
        // Zwischen letztem und erstem LUT-Eintrag darf kein großer Sprung liegen.
        for g in all() {
            let lut = g.lut();
            let a = lut[crate::LUT_SIZE - 1];
            let b = lut[0];
            let d: i32 = (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap();
            assert!(d < 40, "{}: Naht {d}", g.name);
        }
    }

    #[test]
    fn looks_are_valid_and_serializable() {
        let looks = looks();
        assert!(looks.len() >= 6);
        let mut keys = std::collections::HashSet::new();
        for l in &looks {
            assert!(keys.insert(l.key), "doppelter Stil {}", l.key);
            // Alle Werte schon im gültigen Bereich
            let mut s = l.coloring.clone();
            s.sanitize_v2();
            assert_eq!(s, l.coloring, "{}: Werte außerhalb der Grenzen", l.key);
            let json = serde_json::to_string(&l.coloring).unwrap();
            let back: Coloring = serde_json::from_str(&json).unwrap();
            assert_eq!(back, l.coloring);
        }
        for g in v2_gradients() {
            assert!(g.stops.windows(2).all(|w| w[0].pos < w[1].pos), "{}", g.name);
            assert_eq!(by_name(&g.name).unwrap(), g);
            assert!(all().iter().all(|a| a.name != g.name), "Name doppelt: {}", g.name);
        }
    }

    /// Alle Namen, die die Oberfläche mit `tr` anzeigt, haben einen englischen Eintrag
    /// (`fz-i18n/src/en/colors.rs`).
    #[test]
    fn names_have_english() {
        let mut names: Vec<String> = all().into_iter().chain(v2_gradients()).map(|g| g.name).collect();
        names.push(random(1).name);
        for l in looks() {
            names.push(l.name.to_string());
            names.push(l.description.to_string());
        }
        names.extend(crate::RuleKind::ALL.iter().map(|k| k.name_de().to_string()));
        names.extend(crate::Transfer::ALL.iter().map(|t| t.name_de().to_string()));
        let missing: Vec<&String> = names.iter().filter(|n| fz_i18n::english(n).is_none()).collect();
        assert!(missing.is_empty(), "ohne englischen Text: {missing:?}");
    }

    #[test]
    fn random_is_deterministic_and_varied() {
        let a = random(42);
        let b = random(42);
        let c = random(43);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.stops.len() >= 4);
        assert!(a.stops.windows(2).all(|w| w[0].pos <= w[1].pos));
    }
}
