//! Färbung: Rohdaten ([`RawPixel`]) → sRGB-Farbe.
//!
//! Dieses Modul ist die **Referenzimplementierung** der Spezifikation `docs/spec/faerbung.md`.
//! Der GPU-Färbe-Shader in `fz-gpu` muss dieselben Ergebnisse liefern (±1 pro Kanal).
//!
//! Ablauf: Gradient (Farbpunkte, zyklisch) → LUT mit [`LUT_SIZE`] Einträgen, interpoliert in Oklab
//! (dazu Härte, Stufen und Trennlinien, [`Bands`]) → Abbildung `v = (n − n_min) + frac` über eine
//! Transferfunktion (oder exakt über Iterationen, [`IterCycle`]) auf `t` → Farbe aus der LUT, über
//! den Pixel-Fußabdruck gefiltert → Iterationsregeln → Relief → Kanten und Leuchten →
//! Nachbearbeitung. Die Schritte ab der LUT stehen in [`shade`] (faerbung.md §3).

use fz_core::types::{IterStats, RawImage, RawPixel, flags};
use fz_i18n::n_;
use serde::{Deserialize, Serialize};

pub mod oklab;
pub mod presets;
pub mod shade;

pub use shade::{ColorTables, Consts, MAX_RULES, OPT_STRIPE, RulePrep, gradient_at};

/// Einträge der Farbtabelle.
pub const LUT_SIZE: usize = 1024;
/// Klassen des Histogramms (Transfer [`Transfer::Histogram`]).
pub const HIST_BINS: usize = 4096;

/// Ein Farbpunkt im Verlauf.
///
/// **Sprünge:** Zwei Punkte an derselben Position ergeben einen harten Wechsel (links die Farbe des
/// ersten, ab der Position die des zweiten Punktes).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorStop {
    /// Position in `[0, 1)`.
    pub pos: f32,
    /// sRGB (8 Bit je Kanal).
    pub color: [u8; 3],
}

/// Farbverlauf. **Zyklisch:** Nach dem letzten Punkt geht es zum ersten (bei `pos + 1`) weiter,
/// damit sich wiederholende Verläufe keine Naht haben.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    pub name: String,
    pub stops: Vec<ColorStop>,
}

impl Gradient {
    /// Punkte nach Position sortiert (stabil: gleiche Positionen behalten ihre Reihenfolge, das
    /// ergibt Sprünge), Positionen in `[0,1)` gefaltet. Mindestens ein Punkt.
    pub fn normalized_stops(&self) -> Vec<ColorStop> {
        let mut s: Vec<ColorStop> = self
            .stops
            .iter()
            .map(|c| ColorStop { pos: if c.pos.is_finite() { c.pos.rem_euclid(1.0) } else { 0.0 }, color: c.color })
            .collect();
        if s.is_empty() {
            s.push(ColorStop { pos: 0.0, color: [0, 0, 0] });
        }
        s.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        s
    }

    /// Farbtabelle mit [`LUT_SIZE`] Einträgen (sRGB, Alpha 255), Interpolation in Oklab.
    /// Eintrag `i` gehört zu `t = i / LUT_SIZE`.
    pub fn lut(&self) -> Vec<[u8; 4]> {
        self.lut_with(&Bands::default())
    }

    /// Farbe (Oklab) an der Stelle `t ∈ [0,1)` mit Kantenhärte `hardness` (0 = weich, 1 = Sprung in
    /// der Mitte zwischen zwei Punkten).
    fn oklab_at(stops: &[ColorStop], labs: &[[f32; 3]], t: f32, hardness: f32) -> [f32; 3] {
        let n = stops.len();
        // Segment finden: letzter Punkt mit pos <= t (zyklisch)
        let mut k = n - 1;
        for (j, s) in stops.iter().enumerate() {
            if s.pos <= t {
                k = j;
            }
        }
        let a = &stops[k];
        let (b_idx, b_pos) = if k + 1 < n { (k + 1, stops[k + 1].pos) } else { (0, stops[0].pos + 1.0) };
        let a_pos = if a.pos <= t { a.pos } else { a.pos - 1.0 };
        let span = b_pos - a_pos;
        let mut f = if span > 1e-6 { ((t - a_pos) / span).clamp(0.0, 1.0) } else { 0.0 };
        if hardness > 0.0 {
            f = if hardness >= 0.999 {
                if f < 0.5 { 0.0 } else { 1.0 }
            } else {
                ((f - 0.5) / (1.0 - hardness) + 0.5).clamp(0.0, 1.0)
            };
        }
        let la = labs[k];
        let lb = labs[b_idx];
        [la[0] + (lb[0] - la[0]) * f, la[1] + (lb[1] - la[1]) * f, la[2] + (lb[2] - la[2]) * f]
    }

    /// Farbtabelle mit Bändern ([`Bands`]): Kantenhärte, Stufen und Trennlinien (faerbung.md §3.2).
    pub fn lut_with(&self, b: &Bands) -> Vec<[u8; 4]> {
        let stops = self.normalized_stops();
        let labs: Vec<[f32; 3]> = stops.iter().map(|s| oklab::srgb8_to_oklab(s.color)).collect();
        let hardness = if b.hardness.is_finite() { b.hardness.clamp(0.0, 1.0) } else { 0.0 };
        let steps = b.steps.min(MAX_STEPS) as usize;
        let mut lut: Vec<[u8; 4]> = (0..LUT_SIZE)
            .map(|i| {
                let mut t = i as f32 / LUT_SIZE as f32;
                if steps > 0 {
                    // Stufen: jede Stufe bekommt die Farbe ihrer Mitte
                    let j = (i * steps) / LUT_SIZE;
                    t = (j as f32 + 0.5) / steps as f32;
                }
                let c = oklab::oklab_to_srgb8(Self::oklab_at(&stops, &labs, t, hardness));
                [c[0], c[1], c[2], 255]
            })
            .collect();
        // Trennlinien (dunkel) an den Stufengrenzen bzw. an den Farbpunkten
        let lines = if b.lines.is_finite() { b.lines.clamp(0.0, 1.0) } else { 0.0 };
        if lines > 0.0 {
            let width = if b.line_width.is_finite() { b.line_width.clamp(0.0005, 0.5) } else { 0.01 };
            let edges: Vec<f32> = if steps > 0 {
                (0..steps).map(|j| j as f32 / steps as f32).collect()
            } else {
                let mut e: Vec<f32> = stops.iter().map(|s| s.pos).collect();
                e.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                e
            };
            for (i, px) in lut.iter_mut().enumerate() {
                // Anteil des Eintrags [i, i+1)/LUT_SIZE, der von einer Linie bedeckt ist
                let (x0, x1) = (i as f32 / LUT_SIZE as f32, (i + 1) as f32 / LUT_SIZE as f32);
                let mut cover = 0.0f32;
                for &e in &edges {
                    for shift in [-1.0f32, 0.0, 1.0] {
                        let (l0, l1) = (e + shift - width * 0.5, e + shift + width * 0.5);
                        cover += (x1.min(l1) - x0.max(l0)).max(0.0);
                    }
                }
                let cover = (cover * LUT_SIZE as f32).clamp(0.0, 1.0);
                if cover > 0.0 {
                    *px = scale_linear(*px, 1.0 - lines * cover);
                }
            }
        }
        lut
    }
}

/// Höchstzahl der Stufen je Farbdurchlauf ([`Bands::steps`]).
pub const MAX_STEPS: u32 = 256;

/// Wie `v` auf die Verlaufsposition abgebildet wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transfer {
    /// `t = v · density / 64`
    Linear,
    /// `t = sqrt(v) · density / 8`
    Sqrt,
    /// `t = ln(1 + v) · density / 2`
    Log,
    /// Histogramm-Ausgleich: `t = cdf(v) · density` (passt sich jedem Bild an)
    Histogram,
}

impl Transfer {
    pub const ALL: [Transfer; 4] = [Transfer::Histogram, Transfer::Log, Transfer::Sqrt, Transfer::Linear];
    /// Deutscher Name; die Oberfläche übersetzt ihn beim Anzeigen (`fz_i18n::tr`).
    pub fn name_de(self) -> &'static str {
        match self {
            Transfer::Linear => n_("Linear"),
            Transfer::Sqrt => n_("Wurzel"),
            Transfer::Log => n_("Logarithmisch"),
            Transfer::Histogram => n_("Automatisch (Histogramm)"),
        }
    }
}

/// Exakte Zuordnung Iteration → Verlauf (ersetzt den Transfer, wenn `enabled`):
/// `t = (ν − start) / period + offset` mit der **absoluten** glatten Iterationszahl `ν = n + frac`.
/// Gleiche Iteration = gleiche Farbe, in jedem Bild und in jeder Tiefe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IterCycle {
    pub enabled: bool,
    /// Iterationen je Farbdurchlauf (≥ 0,05).
    pub period: f64,
    /// Iteration, bei der der Verlauf beginnt (`t = 0` vor `offset`).
    pub start: f64,
}

impl Default for IterCycle {
    fn default() -> Self {
        IterCycle { enabled: false, period: 64.0, start: 0.0 }
    }
}

/// Bänder im Verlauf: harte Kanten, Stufen, Trennlinien. Wirkt auf die LUT, kostet je Pixel nichts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bands {
    /// Kantenhärte zwischen den Farbpunkten: 0 = weicher Verlauf, 1 = harter Sprung (Mitte).
    pub hardness: f32,
    /// Stufen je Farbdurchlauf (0 = aus): der Verlauf wird in so viele einfarbige Bänder zerlegt.
    pub steps: u32,
    /// Trennlinien zwischen den Stufen (bzw. an den Farbpunkten): 0 = aus, 1 = schwarz.
    pub lines: f32,
    /// Linienbreite als Anteil eines Farbdurchlaufs.
    pub line_width: f32,
}

impl Default for Bands {
    fn default() -> Self {
        Bands { hardness: 0.0, steps: 0, lines: 0.0, line_width: 0.01 }
    }
}

/// Art einer Iterationsregel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleKind {
    /// `from ≤ ν < to`
    #[default]
    Range,
    /// `ν < from`
    Below,
    /// `ν ≥ from`
    Above,
    /// Alle `every` Iterationen ein Band der Breite `width`, beginnend bei `from`:
    /// `(ν − from) mod every < width`
    Periodic,
}

impl RuleKind {
    pub const ALL: [RuleKind; 4] = [RuleKind::Range, RuleKind::Below, RuleKind::Above, RuleKind::Periodic];
    /// Deutscher Name; die Oberfläche übersetzt ihn beim Anzeigen (`fz_i18n::tr`).
    pub fn name_de(self) -> &'static str {
        match self {
            RuleKind::Range => n_("Bereich (von … bis)"),
            RuleKind::Below => n_("Unter Iteration"),
            RuleKind::Above => n_("Ab Iteration"),
            RuleKind::Periodic => n_("Wiederkehrendes Band"),
        }
    }
}

/// Iterationsregel: Pixel mit bestimmten glatten Iterationszahlen `ν = n + frac` (absolut)
/// bekommen eine feste Farbe. Regeln wirken der Reihe nach (spätere liegen oben).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IterRule {
    pub enabled: bool,
    pub kind: RuleKind,
    /// Untere Grenze bzw. Schwelle bzw. Phase (Iterationen).
    pub from: f64,
    /// Obere Grenze (nur [`RuleKind::Range`]).
    pub to: f64,
    /// Abstand der Bänder in Iterationen (nur [`RuleKind::Periodic`], ganzzahlig ≥ 1).
    pub every: u32,
    /// Breite der Bänder in Iterationen (nur [`RuleKind::Periodic`]).
    pub width: f64,
    /// Farbe (sRGB).
    pub color: [u8; 3],
    /// Deckkraft 0..1.
    pub opacity: f32,
    /// Weiche Kante in Iterationen (0 = hart; geglättet wird immer über den Pixel-Fußabdruck).
    pub soft: f32,
}

impl Default for IterRule {
    fn default() -> Self {
        IterRule {
            enabled: true,
            kind: RuleKind::Range,
            from: 0.0,
            to: 100.0,
            every: 10,
            width: 1.0,
            color: [0, 0, 0],
            opacity: 1.0,
            soft: 0.0,
        }
    }
}

/// Relief (Hangschattierung): Die glatte Iterationszahl wird als Höhenfeld beleuchtet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Relief {
    /// Stärke 0..1 (0 = aus): wie stark die Beleuchtung die Farbe verändert.
    pub strength: f32,
    /// Höhe (Steilheit) des Reliefs. Negativ: umgekehrt (Täler statt Grate).
    pub height: f32,
    /// Tiefenausgleich 0..1: 0 = echtes Höhenfeld (flache Flächen bleiben flach, Ränder steil),
    /// 1 = nur die Richtung zählt (gleichmäßiges Relief überall, unabhängig von Auflösung und Tiefe,
    /// ruhig im Video; Standard).
    pub balance: f32,
    /// Lichtrichtung in Grad (0 = von rechts, 90 = von oben, gegen den Uhrzeigersinn).
    pub azimuth: f32,
    /// Lichthöhe über dem Horizont in Grad (5..90).
    pub elevation: f32,
    /// Glanz (Spiegelung, weiß) 0..2.
    pub gloss: f32,
    /// Glanzschärfe (Exponent, 1..512): größer = kleinere, härtere Glanzpunkte.
    pub shininess: f32,
    /// Metall 0..1: Farbe des Glanzes (0 = weiß, 1 = Farbe der Oberfläche).
    pub metal: f32,
}

impl Default for Relief {
    fn default() -> Self {
        Relief { strength: 0.0, height: 1.0, balance: 1.0, azimuth: 135.0, elevation: 45.0, gloss: 0.0, shininess: 24.0, metal: 0.0 }
    }
}

/// Leuchten über die Distanz zum Fraktal (Distanzschätzung, sonst aus der Nachbarschaft geschätzt).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Glow {
    /// Stärke 0..1 (0 = aus, 1 = fern vom Fraktal schwarz, nur die Fäden leuchten).
    pub strength: f32,
    /// Reichweite des Leuchtens in Bildpixeln.
    pub width: f32,
    /// Weißer Kern der Fäden 0..4.
    pub core: f32,
}

impl Default for Glow {
    fn default() -> Self {
        Glow { strength: 0.0, width: 4.0, core: 0.0 }
    }
}

/// Nachbearbeitung je Pixel (in linearem Licht, vor dem Supersampling-Mittel).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Post {
    /// Belichtung in Blendenstufen (−4..4): Faktor `2^exposure`.
    pub exposure: f32,
    /// Kontrast (S-Kurve, 1 = neutral, 0,2..5).
    pub contrast: f32,
    /// Sättigung (0 = grau, 1 = neutral, bis 3).
    pub saturation: f32,
    /// Gamma (Mitteltöne, 1 = neutral, > 1 heller, 0,2..5).
    pub gamma: f32,
}

impl Default for Post {
    fn default() -> Self {
        Post { exposure: 0.0, contrast: 1.0, saturation: 1.0, gamma: 1.0 }
    }
}

impl Post {
    /// Alle Werte neutral?
    pub fn is_neutral(&self) -> bool {
        *self == Post::default()
    }
}

fn yes() -> bool {
    true
}

/// Alle Färbeparameter (werden mit Orten/Lesezeichen gespeichert).
///
/// Felder ab „Färbung V2“ haben `#[serde(default)]`: alte Dateien laden unverändert.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Coloring {
    pub gradient: Gradient,
    pub transfer: Transfer,
    /// Dichte (> 0): wie oft der Verlauf durchlaufen wird, Einheit je nach Transfer (siehe oben).
    pub density: f32,
    /// Phasenverschiebung in `[0, 1)`.
    pub offset: f32,
    /// Farbe der Innenpunkte (sRGB).
    pub interior: [u8; 3],
    /// Kantenbetonung über die Distanzschätzung (0 = aus; sonst Breite in Pixeln). Nur wo `DE_VALID`.
    pub edge_width: f32,
    /// Schattierung nach Schrittzahl bei konvergenten Formeln (Newton): 0 = aus, 1 = normal.
    pub newton_shading: f32,
    /// Exakter Iterationsmodus (ersetzt `transfer`/`density`, wenn eingeschaltet).
    #[serde(default)]
    pub cycle: IterCycle,
    /// Kantenhärte, Stufen, Trennlinien.
    #[serde(default)]
    pub bands: Bands,
    /// Iterationsregeln (höchstens [`MAX_RULES`] aktive).
    #[serde(default)]
    pub rules: Vec<IterRule>,
    /// Relief (Hangschattierung).
    #[serde(default)]
    pub relief: Relief,
    /// Leuchtfäden über die Distanz.
    #[serde(default)]
    pub glow: Glow,
    /// Belichtung, Kontrast, Sättigung, Gamma.
    #[serde(default)]
    pub post: Post,
    /// Farbglättung: Der Verlauf wird über den Pixel-Fußabdruck gemittelt (kein Farbrauschen, wenn
    /// die Farbbänder feiner als ein Pixel sind).
    #[serde(default = "yes")]
    pub palette_filter: bool,
    /// Stripe-Färbung (P5, Stripe Average nach Härkönen 2007): Muster aus dem Winkel der Bahn.
    #[serde(default)]
    pub stripe: StripeColoring,
    /// Lyapunov: chaotische Gebiete (λ ≥ 0) mit gedämpftem Verlauf statt nur in der Innenfarbe
    /// (V2-QA: tiefe Lyapunov-Orte waren im Chaos fast ganz schwarz). Standard an.
    #[serde(default = "yes")]
    pub lyapunov_chaos: bool,
}

/// Wie der Stripe-Wert in die Farbe eingeht.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StripeMix {
    /// Verlaufsposition: `t = (1 − w)·t_iter + w·(stripe·Dichte + Phase)`.
    #[default]
    Gradient,
    /// Helligkeit: `Farbe · (1 − w + w·stripe)`.
    Brightness,
}

/// Stripe-Färbung (P5, `docs/entwurf/v2-funktionen.md` §5, `docs/spec/faerbung.md` §3.8).
///
/// `streak_density` und `smoothing_log2` gehören zu den **Rohdaten** (Änderung rechnet neu);
/// Gewicht, Mischung, Verlaufsdichte und Phase ändern nur die Färbung.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StripeColoring {
    pub enabled: bool,
    /// Streifendichte `s` (1–16, ganzzahlig): Zahl der Streifen je Umlauf.
    pub streak_density: u32,
    /// Gleitender Mittelwert über etwa `2^k` Iterationen (`α = 2^-k`); 0 = klassisch (Mittel über
    /// alle Iterationen, in der Tiefe blass).
    pub smoothing_log2: u32,
    /// Gewicht `w` in `[0, 1]`.
    pub weight: f32,
    pub mode: StripeMix,
    /// Wie oft der Verlauf über die Stripe-Werte 0…1 läuft (Modus Verlauf).
    pub palette_density: f32,
    pub palette_offset: f32,
}

impl Default for StripeColoring {
    fn default() -> Self {
        StripeColoring {
            enabled: false,
            streak_density: 5,
            smoothing_log2: 4,
            weight: 0.6,
            mode: StripeMix::Gradient,
            palette_density: 1.0,
            palette_offset: 0.0,
        }
    }
}

impl StripeColoring {
    /// Braucht die Färbung den Zusatzkanal (und mit welchen Rechenparametern)? `(s, k)`.
    pub fn raw_params(&self) -> Option<(u32, u32)> {
        (self.enabled && self.weight > 0.0).then_some((self.streak_density.clamp(1, 16), self.smoothing_log2.min(16)))
    }
}

impl Default for Coloring {
    fn default() -> Self {
        Coloring {
            gradient: presets::default_gradient(),
            transfer: Transfer::Histogram,
            density: 1.0,
            offset: 0.0,
            interior: [0, 0, 0],
            edge_width: 0.0,
            newton_shading: 1.0,
            cycle: IterCycle::default(),
            bands: Bands::default(),
            rules: Vec::new(),
            relief: Relief::default(),
            glow: Glow::default(),
            post: Post::default(),
            palette_filter: true,
            stripe: StripeColoring::default(),
            lyapunov_chaos: true,
        }
    }
}

/// `x` endlich? Sonst `d`; danach in `[lo, hi]`.
fn fin<T: Into<f64> + Copy>(x: T, d: T, lo: f64, hi: f64) -> f64 {
    let v: f64 = x.into();
    if v.is_finite() { v.clamp(lo, hi) } else { d.into().clamp(lo, hi) }
}

impl Coloring {
    /// Farbtabelle dieser Färbung (Verlauf mit Bändern).
    pub fn lut(&self) -> Vec<[u8; 4]> {
        self.gradient.lut_with(&self.bands)
    }

    /// Alle vorberechneten Tabellen und Konstanten (CPU und GPU gleich).
    pub fn tables(&self) -> ColorTables {
        ColorTables::new(self)
    }

    /// Soll die Engine die Distanzschätzung mitrechnen? Kantenbetonung braucht sie, Leuchten wird
    /// damit genauer (ohne sie schätzt die Färbung die Distanz aus der Nachbarschaft).
    pub fn wants_de(&self) -> bool {
        self.edge_width > 0.0 || self.glow.strength > 0.0 || self.glow.core > 0.0
    }

    /// Färbung für ein Raster mit `f` Rechenpixeln je Bildpixel und Achse (Supersampling,
    /// Video-Schlüsselbilder): Alle in Bildpixeln angegebenen Größen werden umgerechnet
    /// (Kantenbreite, Leuchtweite, Reliefhöhe).
    pub fn scaled_for_pixels(&self, f: f32) -> Coloring {
        let f = if f.is_finite() { f.max(1e-3) } else { 1.0 };
        let mut c = self.clone();
        c.edge_width *= f;
        c.glow.width *= f;
        let e = 1.0 - c.relief.balance.clamp(0.0, 1.0);
        c.relief.height *= f.powf(e);
        c
    }

    /// Bringt alle V2-Felder in gültige Bereiche (NaN → Standard). Die alten Felder prüft die
    /// Oberfläche selbst.
    pub fn sanitize_v2(&mut self) {
        let d = Coloring::default();
        let c = &mut self.cycle;
        c.period = fin(c.period, 64.0, 0.05, 1e9);
        c.start = fin(c.start, 0.0, -1e9, 4e9);
        let b = &mut self.bands;
        b.hardness = fin(b.hardness, 0.0, 0.0, 1.0) as f32;
        b.steps = b.steps.min(MAX_STEPS);
        b.lines = fin(b.lines, 0.0, 0.0, 1.0) as f32;
        b.line_width = fin(b.line_width, 0.01, 0.0005, 0.5) as f32;
        self.rules.truncate(MAX_RULES);
        for r in &mut self.rules {
            r.from = fin(r.from, 0.0, -1e9, 4e9);
            r.to = fin(r.to, 100.0, -1e9, 4e9);
            r.every = r.every.clamp(1, 1_000_000_000);
            r.width = fin(r.width, 1.0, 0.0, r.every as f64);
            r.opacity = fin(r.opacity, 1.0, 0.0, 1.0) as f32;
            r.soft = fin(r.soft, 0.0, 0.0, 1e6) as f32;
        }
        let r = &mut self.relief;
        r.strength = fin(r.strength, 0.0, 0.0, 1.0) as f32;
        r.height = fin(r.height, d.relief.height, -1000.0, 1000.0) as f32;
        r.balance = fin(r.balance, d.relief.balance, 0.0, 1.0) as f32;
        r.azimuth = (fin(r.azimuth, d.relief.azimuth, -1e6, 1e6) as f32).rem_euclid(360.0);
        r.elevation = fin(r.elevation, d.relief.elevation, 5.0, 90.0) as f32;
        r.gloss = fin(r.gloss, 0.0, 0.0, 2.0) as f32;
        r.shininess = fin(r.shininess, d.relief.shininess, 1.0, 512.0) as f32;
        r.metal = fin(r.metal, 0.0, 0.0, 1.0) as f32;
        let g = &mut self.glow;
        g.strength = fin(g.strength, 0.0, 0.0, 1.0) as f32;
        g.width = fin(g.width, d.glow.width, 0.05, 1000.0) as f32;
        g.core = fin(g.core, 0.0, 0.0, 4.0) as f32;
        let p = &mut self.post;
        p.exposure = fin(p.exposure, 0.0, -4.0, 4.0) as f32;
        p.contrast = fin(p.contrast, 1.0, 0.2, 5.0) as f32;
        p.saturation = fin(p.saturation, 1.0, 0.0, 3.0) as f32;
        p.gamma = fin(p.gamma, 1.0, 0.2, 5.0) as f32;
        let s = &mut self.stripe;
        s.weight = fin(s.weight, d.stripe.weight, 0.0, 1.0) as f32;
        s.palette_density = fin(s.palette_density, 1.0, 0.0, 64.0) as f32;
        s.palette_offset = fin(s.palette_offset, 0.0, -1e6, 1e6) as f32;
        s.streak_density = s.streak_density.clamp(1, 16);
        s.smoothing_log2 = s.smoothing_log2.min(16);
    }
}

/// Vorberechnete Bildgrößen für die Färbung eines Bildes (CPU und GPU gleich).
#[derive(Clone, Debug, Default)]
pub struct ImageColorStats {
    /// Kleinste Iterationszahl entkommener/konvergierter Pixel (`v = (n − n_min) + frac`).
    pub n_min: u32,
    /// `u_max = ln(1 + v_max)`, `v_max = max_n − n_min + 1`.
    pub u_max: f32,
    /// Exklusive Präfixsumme der Histogrammklassen, normiert (Länge [`HIST_BINS`]).
    pub cdf: Vec<f32>,
    /// Anteil jeder Klasse (Länge [`HIST_BINS`]).
    pub pdf: Vec<f32>,
}

impl ImageColorStats {
    /// Berechnet `n_min`, `u_max` und das Histogramm (nur entkommene Pixel, `ESCAPED`).
    pub fn from_raw(img: &RawImage) -> ImageColorStats {
        let st = IterStats::from_raw(img);
        let n_min = st.min_n;
        let v_max = (st.max_n.saturating_sub(n_min)) as f32 + 1.0;
        let u_max = (1.0 + v_max).ln().max(1e-6);
        let mut count = vec![0u64; HIST_BINS];
        let mut total = 0u64;
        for p in &img.pixels {
            if p.flags & flags::ESCAPED != 0 {
                let v = value_v(p, n_min);
                let k = hist_bin(v, u_max);
                count[k] += 1;
                total += 1;
            }
        }
        let mut cdf = vec![0f32; HIST_BINS];
        let mut pdf = vec![0f32; HIST_BINS];
        if total > 0 {
            let mut acc = 0u64;
            for k in 0..HIST_BINS {
                cdf[k] = acc as f32 / total as f32;
                pdf[k] = count[k] as f32 / total as f32;
                acc += count[k];
            }
        }
        ImageColorStats { n_min, u_max, cdf, pdf }
    }
}

/// `v = (n − n_min) + frac`, nie negativ.
#[inline]
pub fn value_v(p: &RawPixel, n_min: u32) -> f32 {
    (p.n.saturating_sub(n_min) as f32 + p.frac).max(0.0)
}

/// Histogrammklasse von `v`: `k = min(B−1, floor(ln(1+v)/u_max · B))`.
#[inline]
pub fn hist_bin(v: f32, u_max: f32) -> usize {
    let u = (1.0 + v).ln();
    ((u / u_max * HIST_BINS as f32) as usize).min(HIST_BINS - 1)
}

/// Verlaufsposition (vor `offset` und Wiederholung) für ein entkommenes Pixel.
pub fn transfer_t(v: f32, c: &Coloring, st: &ImageColorStats) -> f32 {
    match c.transfer {
        Transfer::Linear => v * c.density / 64.0,
        Transfer::Sqrt => v.sqrt() * c.density / 8.0,
        Transfer::Log => (1.0 + v).ln() * c.density / 2.0,
        Transfer::Histogram => {
            if st.cdf.is_empty() {
                return 0.0;
            }
            let u = (1.0 + v).ln();
            let x = u / st.u_max * HIST_BINS as f32;
            let k = (x as usize).min(HIST_BINS - 1);
            let within = (x - k as f32).clamp(0.0, 1.0);
            (st.cdf[k] + st.pdf[k] * within) * c.density
        }
    }
}

/// Ableitung `dt/dv` der Transferfunktion (Breite des Pixel-Fußabdrucks im Verlauf).
pub fn transfer_dt_dv(v: f32, c: &Coloring, st: &ImageColorStats) -> f32 {
    match c.transfer {
        Transfer::Linear => c.density / 64.0,
        Transfer::Sqrt => c.density / (16.0 * v.max(0.25).sqrt()),
        Transfer::Log => c.density / (2.0 * (1.0 + v)),
        Transfer::Histogram => {
            if st.cdf.is_empty() {
                return 0.0;
            }
            // Anteil der Klasse, linear zwischen den Klassenmitten (stetig: ein im letzten Bit
            // anderes ln auf der GPU ändert die Filterbreite nur minimal)
            let u = (1.0 + v).ln();
            let x = u / st.u_max * HIST_BINS as f32 - 0.5;
            let xc = x.clamp(0.0, (HIST_BINS - 1) as f32);
            let j = (xc as usize).min(HIST_BINS - 2);
            let w = xc - j as f32;
            let pdf = st.pdf[j] + (st.pdf[j + 1] - st.pdf[j]) * w;
            pdf * c.density * HIST_BINS as f32 / (st.u_max * (1.0 + v))
        }
    }
}

/// sRGB-Kanal (0..255) → linear (0..1).
#[inline]
pub fn srgb_to_linear(c: u8) -> f32 {
    oklab::srgb_to_linear_f(c as f32 / 255.0)
}

/// Linear (0..1) → sRGB-Kanal (0..255), gerundet.
#[inline]
pub fn linear_to_srgb(l: f32) -> u8 {
    (oklab::linear_to_srgb_f(l.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8
}

/// LUT-Zugriff mit `t` beliebig (wird in `[0,1)` gefaltet), nächster Eintrag.
#[inline]
pub fn lut_lookup(lut: &[[u8; 4]], t: f32) -> [u8; 4] {
    lut[lut_index(t)]
}

/// Index des LUT-Eintrags zu `t` (gefaltet; NaN → 0).
#[inline]
pub fn lut_index(t: f32) -> usize {
    let mut t = t - t.floor();
    if t.is_nan() || t < 0.0 {
        t = 0.0;
    }
    ((t * LUT_SIZE as f32) as usize).min(LUT_SIZE - 1)
}

/// Färbt ein einzelnes Pixel **ohne Nachbarn** (kein Relief, keine Farbglättung, Leuchten nur mit
/// Distanzschätzung). `lut` = `coloring.lut()` (bzw. `coloring.gradient.lut()` ohne Bänder).
/// Für ganze Bilder: [`color_at`].
pub fn color_pixel(p: &RawPixel, c: &Coloring, lut: &[[u8; 4]], st: &ImageColorStats) -> [u8; 4] {
    let k = Consts::new(c);
    let mut rules = [RulePrep::default(); MAX_RULES];
    let nr = shade::prepare_rules(c, &mut rules);
    let ctx = shade::Ctx { lut, prefix: None, rules: &rules[..nr], k: &k };
    shade::color_core(p, [0.0, 0.0], c, &ctx, st, None)
}

/// Färbt Pixel `(x, y)` eines Rohbilds mit seiner 3×3-Nachbarschaft (Relief, Farbglättung, Leuchten
/// ohne Distanzschätzung, geglättete Regelkanten). `tables` = `c.tables()`.
pub fn color_at(img: &RawImage, x: u32, y: u32, c: &Coloring, tables: &ColorTables, st: &ImageColorStats) -> [u8; 4] {
    color_at_mapped(img, x, y, c, tables, st, &|_: &RawPixel| None)
}

/// Wie [`color_at`], aber die Verlaufsposition entkommener Pixel kann von außen kommen
/// (`map(p) = Some((t ohne offset, dt/dν))`, z. B. die gemeinsame Abbildung eines Videos).
/// `None` → Transfer bzw. Iterationsmodus der Färbung.
pub fn color_at_mapped(
    img: &RawImage,
    x: u32,
    y: u32,
    c: &Coloring,
    tables: &ColorTables,
    st: &ImageColorStats,
    map: &dyn Fn(&RawPixel) -> Option<(f32, f32)>,
) -> [u8; 4] {
    let p = img.get(x, y);
    let g = if tables.needs_gradient() && shade::class_of(p.flags) != 0 { gradient_at(img, x, y) } else { [0.0, 0.0] };
    let m = if p.flags & flags::ESCAPED != 0 { map(&p) } else { None };
    shade::color_core(&p, g, c, &tables.ctx(), st, m)
}

/// Multipliziert eine sRGB-Farbe in linearem Licht mit `k`.
#[inline]
pub fn scale_linear(c: [u8; 4], k: f32) -> [u8; 4] {
    [
        linear_to_srgb(srgb_to_linear(c[0]) * k),
        linear_to_srgb(srgb_to_linear(c[1]) * k),
        linear_to_srgb(srgb_to_linear(c[2]) * k),
        c[3],
    ]
}

/// Wie [`color_at_mapped`], mit dem Zusatzkanal (Stripe, P5 §5); `aux` parallel zu `img.pixels`.
#[allow(clippy::too_many_arguments)]
pub fn color_at_aux(
    img: &RawImage,
    aux: Option<&[fz_core::RawAux]>,
    x: u32,
    y: u32,
    c: &Coloring,
    tables: &ColorTables,
    st: &ImageColorStats,
    map: &dyn Fn(&RawPixel) -> Option<(f32, f32)>,
) -> [u8; 4] {
    let p = img.get(x, y);
    let g = if tables.needs_gradient() && shade::class_of(p.flags) != 0 { gradient_at(img, x, y) } else { [0.0, 0.0] };
    let m = if p.flags & flags::ESCAPED != 0 { map(&p) } else { None };
    let sv = aux.and_then(|a| a.get((y as usize) * (img.width as usize) + x as usize)).map(|a| a.stripe);
    shade::color_core_aux(&p, g, c, &tables.ctx(), st, m, sv)
}

/// Wie [`colorize`], mit Zusatzkanal (Stripe).
pub fn colorize_aux(img: &RawImage, aux: Option<&[fz_core::RawAux]>, c: &Coloring) -> Vec<u8> {
    let tables = c.tables();
    let st = ImageColorStats::from_raw(img);
    let mut out = Vec::with_capacity(img.pixels.len() * 4);
    for y in 0..img.height {
        for x in 0..img.width {
            out.extend_from_slice(&color_at_aux(img, aux, x, y, c, &tables, &st, &|_: &RawPixel| None));
        }
    }
    out
}

/// Färbt ein ganzes Rohbild (CPU-Referenz). Rückgabe: RGBA8 (sRGB), Zeile für Zeile.
pub fn colorize(img: &RawImage, c: &Coloring) -> Vec<u8> {
    let tables = c.tables();
    let st = ImageColorStats::from_raw(img);
    let mut out = Vec::with_capacity(img.pixels.len() * 4);
    for y in 0..img.height {
        for x in 0..img.width {
            out.extend_from_slice(&color_at(img, x, y, c, &tables, &st));
        }
    }
    out
}

/// Verkleinert ein RGBA8-Bild um den ganzzahligen Faktor `f` (Supersampling), Mittelung in linearem Licht.
/// `w`, `h` = Größe des großen Bildes (Vielfache von `f`).
pub fn downsample_rgba8(src: &[u8], w: u32, h: u32, f: u32) -> Vec<u8> {
    let f = f.max(1);
    let (ow, oh) = (w / f, h / f);
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    let lin: Vec<f32> = (0..=255u8).map(srgb_to_linear).collect();
    let inv = 1.0 / (f * f) as f32;
    for oy in 0..oh {
        for ox in 0..ow {
            let mut acc = [0f32; 4];
            for sy in 0..f {
                for sx in 0..f {
                    let i = (((oy * f + sy) * w + ox * f + sx) * 4) as usize;
                    for ch in 0..3 {
                        acc[ch] += lin[src[i + ch] as usize];
                    }
                    acc[3] += src[i + 3] as f32;
                }
            }
            let o = ((oy * ow + ox) * 4) as usize;
            for ch in 0..3 {
                out[o + ch] = linear_to_srgb(acc[ch] * inv);
            }
            out[o + 3] = (acc[3] * inv + 0.5) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lut_is_cyclic_and_hits_stops() {
        let g = Gradient {
            name: "t".into(),
            stops: vec![
                ColorStop { pos: 0.0, color: [255, 0, 0] },
                ColorStop { pos: 0.5, color: [0, 0, 255] },
            ],
        };
        let lut = g.lut();
        assert_eq!(lut.len(), LUT_SIZE);
        assert_eq!(&lut[0][..3], &[255, 0, 0]);
        assert_eq!(&lut[LUT_SIZE / 2][..3], &[0, 0, 255]);
        // Kurz vor 1.0 wieder nahe Rot
        let last = lut[LUT_SIZE - 1];
        assert!(last[0] > 200 && last[2] < 60);
    }

    #[test]
    fn interior_and_escape() {
        let mut img = RawImage::new(2, 1);
        img.pixels[0] = RawPixel { n: 10, frac: 0.5, de: 0.0, flags: flags::ESCAPED };
        img.pixels[1] = RawPixel { n: 1000, frac: 0.0, de: 0.0, flags: flags::INTERIOR };
        let c = Coloring::default();
        let rgba = colorize(&img, &c);
        assert_eq!(&rgba[4..8], &[0, 0, 0, 255]);
        assert_eq!(rgba[3], 255);
    }

    #[test]
    fn converged_shading_is_relative_to_n_min() {
        // Nova-artig: alle Pixel konvergieren erst nach vielen Schritten. Das schnellste Pixel bekommt
        // die volle Grundfarbe (v = 0), langsamere werden dunkler (faerbung.md §2.4).
        let mut img = RawImage::new(3, 1);
        let conv = flags::CONVERGED | (1 << flags::ROOT_SHIFT);
        img.pixels[0] = RawPixel { n: 120, frac: 0.0, de: 0.0, flags: conv };
        img.pixels[1] = RawPixel { n: 140, frac: 0.0, de: 0.0, flags: conv };
        img.pixels[2] = RawPixel { n: 1000, frac: 0.0, de: 0.0, flags: flags::INTERIOR };
        let c = Coloring::default();
        let lut = c.gradient.lut();
        let st = ImageColorStats::from_raw(&img);
        assert_eq!(st.n_min, 120);
        let base = lut_lookup(&lut, c.offset + 0.618_034);
        let a = color_pixel(&img.pixels[0], &c, &lut, &st);
        let b = color_pixel(&img.pixels[1], &c, &lut, &st);
        assert_eq!(a, base, "schnellstes Pixel unverdunkelt");
        let lum = |p: [u8; 4]| p[0] as u32 + p[1] as u32 + p[2] as u32;
        assert!(lum(b) < lum(a) && lum(b) > 0, "{a:?} {b:?}");
    }

    #[test]
    fn deep_nova_and_lyapunov_chaos_are_not_black() {
        // V2-QA: Nova-Minibrot in 1e30 (alle Pixel brauchen 6·10⁴ … 2·10⁵ Schritte) und Lyapunov im Chaos
        let lum = |p: [u8; 4]| p[0] as u32 + p[1] as u32 + p[2] as u32;
        let conv = flags::CONVERGED | (1 << flags::ROOT_SHIFT);
        let mut img = RawImage::new(3, 1);
        img.pixels[0] = RawPixel { n: 61_000, frac: 0.0, de: 0.0, flags: conv };
        img.pixels[1] = RawPixel { n: 122_000, frac: 0.0, de: 0.0, flags: conv };
        img.pixels[2] = RawPixel { n: 200_000, frac: 0.0, de: 0.0, flags: flags::INTERIOR };
        let c = Coloring::default();
        let lut = c.gradient.lut();
        let st = ImageColorStats::from_raw(&img);
        let a = color_pixel(&img.pixels[0], &c, &lut, &st);
        let b = color_pixel(&img.pixels[1], &c, &lut, &st);
        assert!(lum(b) < lum(a) && lum(b) * 8 > lum(a), "doppelte Schrittzahl soll dunkler, aber nicht schwarz sein: {a:?} {b:?}");
        // Unterhalb der Schwelle (n_min ≤ 32) bleibt die Schattierung exakt wie bisher
        let mut few = RawImage::new(2, 1);
        few.pixels[0] = RawPixel { n: 3, frac: 0.0, de: 0.0, flags: conv };
        few.pixels[1] = RawPixel { n: 43, frac: 0.0, de: 0.0, flags: conv };
        let st2 = ImageColorStats::from_raw(&few);
        let base = lut_lookup(&lut, c.offset + 0.618_034 + c.density * (1.0f32 + 40.0).ln() / st2.u_max);
        let k = (-40.0f32 * 0.05).exp();
        let want = scale_linear(base, k);
        assert_eq!(color_pixel(&few.pixels[1], &c, &lut, &st2), want);
        // Lyapunov-Chaos: mit „Chaos färben“ sichtbar, ohne in der Innenfarbe (schwarz)
        let mut ly = RawImage::new(2, 1);
        ly.pixels[0] = RawPixel { n: 1000, frac: 0.0, de: 0.3, flags: flags::LYAPUNOV };
        ly.pixels[1] = RawPixel { n: 1000, frac: 0.0, de: -0.5, flags: flags::LYAPUNOV };
        let st3 = ImageColorStats::from_raw(&ly);
        assert!(lum(color_pixel(&ly.pixels[0], &c, &lut, &st3)) > 30);
        let classic = Coloring { lyapunov_chaos: false, ..Coloring::default() };
        assert_eq!(color_pixel(&ly.pixels[0], &classic, &lut, &st3), [0, 0, 0, 255]);
        // stabile Gebiete unverändert
        assert_eq!(color_pixel(&ly.pixels[1], &c, &lut, &st3), color_pixel(&ly.pixels[1], &classic, &lut, &st3));
    }

    #[test]
    fn downsample_linear_light() {
        // Schwarz + Weiß gemittelt in linearem Licht ergibt sRGB ≈ 188, nicht 128
        let src = vec![0, 0, 0, 255, 255, 255, 255, 255];
        let out = downsample_rgba8(&src, 2, 1, 1);
        assert_eq!(out.len(), 8);
        let src2 = vec![0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255];
        let out2 = downsample_rgba8(&src2, 2, 2, 2);
        assert!((out2[0] as i32 - 188).abs() <= 1, "{}", out2[0]);
    }

    #[test]
    fn srgb_roundtrip_is_exact() {
        // Die Färbung rechnet in linearem Licht; ohne Effekte muss jede LUT-Farbe unverändert ankommen.
        for c in 0..=255u8 {
            assert_eq!(linear_to_srgb(srgb_to_linear(c)), c);
        }
    }

    #[test]
    fn old_files_load_with_defaults() {
        // Färbung im Format der V1 (ohne die neuen Felder)
        let v1 = r#"{"gradient":{"name":"x","stops":[{"pos":0.0,"color":[1,2,3]}]},"transfer":"Log",
            "density":2.0,"offset":0.25,"interior":[0,0,0],"edge_width":1.5,"newton_shading":1.0}"#;
        let c: Coloring = serde_json::from_str(v1).unwrap();
        assert_eq!(c.density, 2.0);
        assert_eq!(c.relief, Relief::default());
        assert_eq!(c.cycle, IterCycle::default());
        assert!(c.rules.is_empty());
        assert!(c.palette_filter);
        // Neue Felder: Hin und zurück
        let mut c2 = Coloring::default();
        c2.relief.strength = 0.7;
        c2.rules.push(IterRule { kind: RuleKind::Periodic, every: 7, ..Default::default() });
        c2.cycle = IterCycle { enabled: true, period: 12.5, start: 1000.0 };
        let s = serde_json::to_string(&c2).unwrap();
        let back: Coloring = serde_json::from_str(&s).unwrap();
        assert_eq!(back, c2);
        // Teilweise angegebene Unterstrukturen
        let part = r#"{"gradient":{"name":"x","stops":[]},"transfer":"Linear","density":1.0,"offset":0.0,
            "interior":[0,0,0],"edge_width":0.0,"newton_shading":1.0,"relief":{"strength":0.5}}"#;
        let c3: Coloring = serde_json::from_str(part).unwrap();
        assert_eq!(c3.relief.strength, 0.5);
        assert_eq!(c3.relief.azimuth, Relief::default().azimuth);
    }

    #[test]
    fn sanitize_clamps_everything() {
        let mut c = Coloring::default();
        c.cycle.period = f64::NAN;
        c.relief.elevation = 0.0;
        c.relief.azimuth = -90.0;
        c.post.gamma = f32::INFINITY;
        c.bands.steps = 100_000;
        c.rules = vec![IterRule { every: 0, width: 50.0, ..Default::default() }; 40];
        c.sanitize_v2();
        assert_eq!(c.cycle.period, 64.0);
        assert_eq!(c.relief.elevation, 5.0);
        assert_eq!(c.relief.azimuth, 270.0);
        assert_eq!(c.post.gamma, 1.0);
        assert_eq!(c.bands.steps, MAX_STEPS);
        assert_eq!(c.rules.len(), MAX_RULES);
        assert_eq!(c.rules[0].every, 1);
        assert_eq!(c.rules[0].width, 1.0);
    }

    #[test]
    fn duplicate_stops_make_hard_jump() {
        let g = Gradient {
            name: "sprung".into(),
            stops: vec![
                ColorStop { pos: 0.0, color: [0, 0, 0] },
                ColorStop { pos: 0.5, color: [255, 255, 255] },
                ColorStop { pos: 0.5, color: [255, 0, 0] },
            ],
        };
        let lut = g.lut();
        // kurz vor 0,5: fast weiß; ab 0,5: rot
        let a = lut[LUT_SIZE / 2 - 1];
        let b = lut[LUT_SIZE / 2];
        assert!(a[0] > 240 && a[1] > 240, "{a:?}");
        assert_eq!(&b[..3], &[255, 0, 0]);
    }

    #[test]
    fn bands_steps_hardness_lines() {
        let g = presets::default_gradient();
        // Stufen: genau 8 verschiedene Farben
        let lut = g.lut_with(&Bands { steps: 8, ..Default::default() });
        let mut distinct: Vec<[u8; 4]> = lut.clone();
        distinct.dedup();
        assert_eq!(distinct.len(), 8);
        // Härte 1: Sprung zwischen den Punkten, an den Punkten die reine Farbe
        let hard = g.lut_with(&Bands { hardness: 1.0, ..Default::default() });
        let mut d2 = hard.clone();
        d2.dedup();
        assert!(d2.len() <= g.stops.len() + 1, "{}", d2.len());
        // Linien: an den Stufengrenzen dunkel, in der Stufenmitte unverändert
        let lined = g.lut_with(&Bands { steps: 8, lines: 1.0, line_width: 0.01, ..Default::default() });
        assert_eq!(&lined[0][..3], &[0, 0, 0]);
        assert_eq!(lined[64], lut[64]);
    }
}
