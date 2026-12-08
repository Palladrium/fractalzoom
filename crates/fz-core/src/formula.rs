//! Formelkatalog: Kennungen und Metadaten aller Fraktalarten.
//!
//! Die Mathematik (Iterationsvorschrift, Startwert, Abbruch, Perturbationsformel) steht verbindlich in
//! `docs/spec/formeln.md`. CPU-Kern (`fz-core`) und GPU-Kern (`fz-gpu`) implementieren beide danach;
//! ein Kreuztest vergleicht sie.
//!
//! Die Standardansichten (`default_*`) sind Startwerte und dürfen nach Sichtprüfung verbessert werden.

use fz_i18n::n_;
use serde::{Deserialize, Serialize};

/// Rechenweg (ADR 001, „zwei Rechenwege“).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ComputePath {
    /// Perturbation + Rebasing (+ BLA, wo unterstützt): beliebig tief.
    Deep,
    /// Direkte Iteration (GPU f32, CPU f64): Zoom bis etwa 1e5 (f32) bzw. 1e13 (f64).
    Standard,
}

/// Tiefzoom-Klasse einer Formel (`docs/herleitung/tiefzoom-alle-formeln.md` §1, ADR 005). Bestimmt
/// Verfahren, Referenzsatz und Pixelzustand des Deep-Wegs. Welche Klassen schon umgesetzt sind,
/// sagt [`crate::paramap::deep_plan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeepClass {
    /// K1 Mandelbrot-Familie (holomorphe bzw. antiholomorphe Potenzen): Perturbation, Rebasing, BLA.
    Power,
    /// K2 Betragsformeln (Burning Ship & Co.): `diffabs`, Rebasing auf den Orbit von 0.
    Abs,
    /// K3 Parametertransformation auf einen vorhandenen Weg (Kehrwert-Mandelbrot, Lambda, Potenzturm).
    Transform,
    /// K4 Newton-artige Julia-Ebenen (Newton, Halley): Referenz mit Division, Perturbation bis
    /// makroskopisch, dann direkt.
    Newton,
    /// K5 rationale Parameterebenen (Nova, Magnet).
    Rational,
    /// K6 zwei Zustandsregister (Phoenix, Manowar, Spider): Detektor + Nachreferenzen.
    TwoRegister,
    /// K7 transzendent (Sinus, Exponential, cosh, Glynn, Collatz).
    Transcendental,
    /// K8 stückweise (Barnsley, Sierpiński).
    Piecewise,
    /// K9 Lyapunov.
    Lyapunov,
}

impl DeepClass {
    /// Kürzel wie in der Herleitung (K1 … K9).
    pub fn key(self) -> &'static str {
        match self {
            DeepClass::Power => "K1",
            DeepClass::Abs => "K2",
            DeepClass::Transform => "K3",
            DeepClass::Newton => "K4",
            DeepClass::Rational => "K5",
            DeepClass::TwoRegister => "K6",
            DeepClass::Transcendental => "K7",
            DeepClass::Piecewise => "K8",
            DeepClass::Lyapunov => "K9",
        }
    }
}

/// Art des Ergebnisses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FormulaKind {
    /// Fluchtzeit (Escape-Time): Pixel entkommen oder bleiben innen.
    Escape,
    /// Konvergenz zu Wurzeln/Fixpunkten (Newton, Halley, Nova); Wurzelindex im Rohpixel.
    Convergent,
    /// Wie Escape, zusätzlich Konvergenz zu einem Fixpunkt als zweiter Ausgang (Magnet).
    EscapeOrConverge,
    /// Lyapunov-Exponent (Markus-Lyapunov-Fraktal).
    Lyapunov,
}

/// Gruppe für die Auswahl in der Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    /// Mandelbrot und Potenzen
    Mandelbrot,
    /// Burning Ship, Celtic, Buffalo & Co. (Betragsformeln)
    AbsVariants,
    /// Newton, Halley, Nova
    Newton,
    /// Rationale und transzendente Formeln, Magnet, Phoenix …
    Exotic,
    /// Klassiker: Barnsley, Sierpinski, Lyapunov …
    Classic,
}

impl Category {
    pub const ALL: [Category; 5] =
        [Category::Mandelbrot, Category::AbsVariants, Category::Newton, Category::Exotic, Category::Classic];

    pub fn name_de(self) -> &'static str {
        match self {
            Category::Mandelbrot => n_("Mandelbrot & Potenzen"),
            Category::AbsVariants => n_("Burning Ship & Verwandte"),
            Category::Newton => n_("Newton & Konvergenz"),
            Category::Exotic => n_("Exoten"),
            Category::Classic => n_("Klassiker"),
        }
    }
}

/// Kennung einer Formel. Reihenfolge = Reihenfolge in der Oberfläche. Serialisiert als `snake_case`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormulaId {
    // --- Deep-Zoom-Weg -------------------------------------------------------------------------
    Mandelbrot,
    Multibrot3,
    Multibrot4,
    Multibrot5,
    Tricorn,
    Tricorn3,
    BurningShip,
    BurningShip3,
    Celtic,
    Buffalo,
    PerpendicularMandelbrot,
    PerpendicularBurningShip,
    Heart,
    CelticMandelbar,
    PerpendicularCeltic,
    // --- Standard-Weg --------------------------------------------------------------------------
    Newton3,
    Newton4,
    Newton5,
    NewtonCycle,
    Newton8,
    NewtonSin,
    Halley3,
    Nova,
    Magnet1,
    Magnet2,
    Phoenix,
    Lambda,
    Sine,
    Exp,
    Cosh,
    Tetration,
    Manowar,
    Spider,
    Glynn,
    Collatz,
    Barnsley1,
    Barnsley2,
    Barnsley3,
    Sierpinski,
    Lyapunov,
    InverseMandelbrot,
    // --- P4-C3: neue Formeln aus dem Formel-Labor (P9, `docs/formel-labor/bericht.md` §5.1, §5.3) ---
    /// `z_{n+1} = z_n·z_{n−1} + c` (Grad φ), zwei Zustandsregister.
    FibonacciMandelbrot,
    /// `z_{n+1} = |Re(z_n·z_{n−1})| + i·Im(z_n·z_{n−1}) + c` (Grad φ), zwei Zustandsregister.
    FibonacciCeltic,
    // --- P4-C4: weitere Formeln aus dem Formel-Labor (`bericht.md` §5.2, §5.4–§5.6, §6) ---
    /// Pol-Mandelbrot „Augen“: `z² + c + ε/(z − p)`, Start im kritischen Punkt.
    PoleMandelbrot,
    /// Magnet-Potenz: `((z² + c − 1)/(2z + c − 2))^b`.
    MagnetPower,
    /// Newton-Hybrid: `z² + c` im Wechsel mit dem Newton-Schritt für `z^m − 1` (Fahrplan AB, ABB, AAB).
    NewtonHybrid,
    /// Twist-Mandelbrot: `z²·e^{iκ|z|²} + c` (Ikeda-Variante `z²·e^{iκ/(1+|z|²)} + c`), nur Standard-Weg.
    TwistMandelbrot,
}

/// Ein reeller Formelparameter (z. B. Phoenix-`p`, Nova-Relaxation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamInfo {
    pub name_de: &'static str,
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

/// Metadaten einer Formel.
#[derive(Clone, Copy, Debug)]
pub struct FormulaInfo {
    pub id: FormulaId,
    /// Anzeigename (deutsch)
    pub name: &'static str,
    /// Ein Satz für Laien (Tooltip in der Galerie)
    pub description: &'static str,
    pub category: Category,
    pub path: ComputePath,
    pub kind: FormulaKind,
    /// Grad `d` für die Glättung `frac = 1 − log(log|z|/log R)/log d` (Escape). 0 = andere Glättung (siehe Spezifikation).
    pub degree: f64,
    /// Fluchtradius R (|z| > R) bzw. Formel-spezifisch, siehe Spezifikation.
    pub bailout: f64,
    /// Julia-Modus möglich (Pixel = Startwert z0, c = fester Parameter).
    pub julia_capable: bool,
    /// Formel ist von Natur aus eine Julia-/Startwert-Ebene (kein Parameter-c-Modus): Pixel = z0.
    pub pixel_is_z0: bool,
    /// BLA-Sprünge unterstützt (sonst nur Perturbation + Rebasing). Seit P5 alle Deep-Formeln K1/K2
    /// (Betragsformeln und Tricorn mit Spiegelbit und Kappe, `bla.rs`).
    pub bla: bool,
    /// Standardansicht: Mitte (Dezimalstrings), Zoom als log2 (Zoom 1 = Bildhöhe 4), Iterationen.
    pub default_center: (&'static str, &'static str),
    pub default_zoom_log2: f64,
    pub default_max_iter: u64,
    /// Standard-Julia-Parameter c (für Julia-Modus bzw. `pixel_is_z0`-Formeln mit Parameter).
    pub default_julia: (f64, f64),
    /// Bis zu 4 reelle Zusatzparameter.
    pub params: &'static [ParamInfo],
}

const NO_PARAMS: &[ParamInfo] = &[];
/// P4-C4: Drehwinkel φ der Betrags-/Tricorn-Formeln (Formel-Labor §5.7, `crate::rotfold`):
/// `z' = e^{iφ}·F(z) + c`; 0 = die bisherige Formel.
const P_ROT: &[ParamInfo] = &[ParamInfo { name_de: n_("Drehwinkel φ (Grad)"), default: 0.0, min: -180.0, max: 180.0 }];

const P_NOVA: &[ParamInfo] = &[
    ParamInfo { name_de: n_("Relaxation (Re)"), default: 1.0, min: -3.0, max: 3.0 },
    ParamInfo { name_de: n_("Relaxation (Im)"), default: 0.0, min: -3.0, max: 3.0 },
];
const P_PHOENIX: &[ParamInfo] = &[
    ParamInfo { name_de: n_("p (Re)"), default: -0.5, min: -2.0, max: 2.0 },
    ParamInfo { name_de: n_("p (Im)"), default: 0.0, min: -2.0, max: 2.0 },
];
const P_GLYNN: &[ParamInfo] = &[ParamInfo { name_de: n_("Exponent"), default: 1.5, min: 1.05, max: 4.0 }];
/// P4-C3: Startwerte der Fibonacci-Formeln (reell, Formel-Labor §6.1; komplexe Startwerte brechen
/// die Spiegelsymmetrie). `params[0] = z₀`, `params[1] = z₋₁`.
const P_FIB_MANDEL: &[ParamInfo] = &[
    ParamInfo { name_de: n_("Startwert z₀"), default: 0.0, min: -1.0, max: 1.5 },
    ParamInfo { name_de: n_("Startwert z₋₁"), default: 0.0, min: -1.0, max: 1.5 },
];
const P_FIB_CELTIC: &[ParamInfo] = &[
    ParamInfo { name_de: n_("Startwert z₀"), default: 1.0, min: -1.0, max: 1.5 },
    ParamInfo { name_de: n_("Startwert z₋₁"), default: 1.0, min: -1.0, max: 1.5 },
];

/// P4-C4: Pol-Mandelbrot `z² + c + ε/(z − p)` (Formel-Labor §5.4): Stärke ε und Pol p.
const P_POLE: &[ParamInfo] = &[
    ParamInfo { name_de: n_("Polstärke ε"), default: 0.15, min: 0.01, max: 0.3 },
    ParamInfo { name_de: n_("Pol p (Re)"), default: 0.5, min: -1.0, max: 1.0 },
    ParamInfo { name_de: n_("Pol p (Im)"), default: 0.0, min: -1.0, max: 1.0 },
];
/// P4-C4: Magnet-Potenz (§5.6): Exponent b (ganzzahlig: schneller Weg; b = 2 ist Magnet I).
const P_MAGNET_POWER: &[ParamInfo] = &[ParamInfo { name_de: n_("Potenz b"), default: 4.0, min: 2.0, max: 6.0 }];
/// P4-C4: Newton-Hybrid (§5.2): Grad m des Newton-Schritts und Fahrplan (0 = AB, 1 = ABB, 2 = AAB).
const P_NEWTON_HYBRID: &[ParamInfo] = &[
    ParamInfo { name_de: n_("Newton-Grad m"), default: 4.0, min: 3.0, max: 5.0 },
    ParamInfo { name_de: n_("Fahrplan (AB·ABB·AAB)"), default: 0.0, min: 0.0, max: 2.0 },
];
/// P4-C4: Twist-Mandelbrot (§5.5): Drehstärke κ und Variante (0 = Twist κ|z|², 1 = Ikeda κ/(1+|z|²)).
const P_TWIST: &[ParamInfo] = &[
    ParamInfo { name_de: n_("Drehstärke κ"), default: 0.6, min: 0.0, max: 16.0 },
    ParamInfo { name_de: n_("Variante (Ikeda)"), default: 0.0, min: 0.0, max: 1.0 },
];

/// Goldener Schnitt φ = (1 + √5)/2: Grad der Fibonacci-Formeln (`ln|z_{n+1}| ≈ ln|z_n| + ln|z_{n−1}|`).
pub const GOLDEN_RATIO: f64 = std::f64::consts::GOLDEN_RATIO;

/// Voreinstellung einer Formel (P4-C3): Formelparameter und passende Übersicht.
#[derive(Clone, Copy, Debug)]
pub struct FormulaPreset {
    /// Anzeigename (deutsch)
    pub name_de: &'static str,
    /// Ein Satz für Laien (Tooltip)
    pub description: &'static str,
    pub params: [f64; 4],
    /// Mitte der Übersicht (Dezimalstrings) und Zoom als log2 (Zoom 1 = Bildhöhe 4)
    pub center: (&'static str, &'static str),
    pub zoom_log2: f64,
}

/// Fibonacci-Celtic: vier Startwerte (Formel-Labor §5.1).
const PRESETS_FIB_CELTIC: &[FormulaPreset] = &[
    FormulaPreset {
        name_de: n_("Komet"),
        description: n_("Startwerte 1 und 1: ein brennender Komet mit Schweif."),
        params: [1.0, 1.0, 0.0, 0.0],
        center: ("-2.13", "0"),
        zoom_log2: 0.5617,
    },
    FormulaPreset {
        name_de: n_("Pfeil"),
        description: n_("Startwerte ½ und ½: ein Pfeil mit Flammenspur."),
        params: [0.5, 0.5, 0.0, 0.0],
        center: ("-1.62", "0"),
        zoom_log2: 0.6895,
    },
    FormulaPreset {
        name_de: n_("Fisch"),
        description: n_("Startwerte 1 und 0: ein Fisch mit Flossen."),
        params: [1.0, 0.0, 0.0, 0.0],
        center: ("-1.0", "0"),
        zoom_log2: 0.4,
    },
    FormulaPreset {
        name_de: n_("Käfer"),
        description: n_("Startwerte 0 und 0: ein Käfer."),
        params: [0.0, 0.0, 0.0, 0.0],
        center: ("-0.8", "0"),
        zoom_log2: 0.4,
    },
];

/// P4-C4: Newton-Hybrid – die beiden Labor-Finalisten (Formel-Labor §5.2) und AAB.
const PRESETS_NEWTON_HYBRID: &[FormulaPreset] = &[
    FormulaPreset {
        name_de: n_("Blüten (m 4, AB)"),
        description: n_("z² + c im Wechsel mit Newton für z⁴ − 1: sechsblättrige Blütenknospen."),
        params: [4.0, 0.0, 0.0, 0.0],
        center: ("-1.27", "0"),
        zoom_log2: -0.104,
    },
    FormulaPreset {
        name_de: n_("Linsen (m 3, ABB)"),
        description: n_("Einmal z² + c, zweimal Newton für z³ − 1: Spitzenketten aus Linsen."),
        params: [3.0, 1.0, 0.0, 0.0],
        center: ("-3.70", "0"),
        zoom_log2: -1.621,
    },
    FormulaPreset {
        name_de: n_("Doppelt (m 4, AAB)"),
        description: n_("Zweimal z² + c, dann Newton für z⁴ − 1."),
        params: [4.0, 2.0, 0.0, 0.0],
        center: ("-0.9", "0"),
        zoom_log2: 0.0,
    },
];

/// P4-C4: Twist-Mandelbrot und Ikeda-Variante (Formel-Labor §5.5).
const PRESETS_TWIST: &[FormulaPreset] = &[
    FormulaPreset {
        name_de: n_("Galaxie (κ 0,6)"),
        description: n_("Twist z²·e^{iκ|z|²} + c: eine Spiralgalaxie mit Mandelbrot-Kern."),
        params: [0.6, 0.0, 0.0, 0.0],
        center: ("0.093", "0.486"),
        zoom_log2: 0.415,
    },
    FormulaPreset {
        name_de: n_("Ikeda (κ 8)"),
        description: n_("Ikeda-Phase z²·e^{iκ/(1+|z|²)} + c: Wirbel nach der Ikeda-Abbildung der Optik."),
        params: [8.0, 1.0, 0.0, 0.0],
        center: ("0.278", "0.324"),
        zoom_log2: 0.234,
    },
];

macro_rules! info {
    ($id:ident, $name:expr, $desc:expr, $cat:ident, $path:ident, $kind:ident, deg $deg:expr, R $r:expr,
     julia $jc:expr, z0 $z0:expr, bla $bla:expr, center ($cre:expr, $cim:expr), zoom $zl:expr, iter $it:expr,
     jc ($jre:expr, $jim:expr), params $params:expr) => {
        FormulaInfo {
            id: FormulaId::$id,
            name: $name,
            description: $desc,
            category: Category::$cat,
            path: ComputePath::$path,
            kind: FormulaKind::$kind,
            degree: $deg,
            bailout: $r,
            julia_capable: $jc,
            pixel_is_z0: $z0,
            bla: $bla,
            default_center: ($cre, $cim),
            default_zoom_log2: $zl,
            default_max_iter: $it,
            default_julia: ($jre, $jim),
            params: $params,
        }
    };
}

/// Alle Formeln in Anzeigereihenfolge.
pub static FORMULAS: &[FormulaInfo] = &[
    // --- Deep ---
    info!(Mandelbrot, n_("Mandelbrot"), n_("Das klassische Apfelmännchen: z² + c. Unendlich tief zoombar."),
        Mandelbrot, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.65", "0"), zoom 0.4, iter 1000, jc (-0.8, 0.156), params NO_PARAMS),
    info!(Multibrot3, n_("Multibrot (Potenz 3)"), n_("z³ + c: dreifache Symmetrie statt Apfelmännchen."),
        Mandelbrot, Deep, Escape, deg 3.0, R 1000.0, julia true, z0 false, bla true,
        center ("0", "0"), zoom 0.0, iter 1000, jc (-0.225, -1.1639), params NO_PARAMS),
    info!(Multibrot4, n_("Multibrot (Potenz 4)"), n_("z⁴ + c: vierfache Symmetrie."),
        Mandelbrot, Deep, Escape, deg 4.0, R 1000.0, julia true, z0 false, bla true,
        center ("0", "0"), zoom 0.0, iter 1000, jc (0.6, 0.55), params NO_PARAMS),
    info!(Multibrot5, n_("Multibrot (Potenz 5)"), n_("z⁵ + c: fünffache Symmetrie, wie eine Blüte."),
        Mandelbrot, Deep, Escape, deg 5.0, R 1000.0, julia true, z0 false, bla true,
        center ("0", "0"), zoom 0.0, iter 1000, jc (-0.575, -0.8972), params NO_PARAMS),
    info!(Tricorn, n_("Tricorn (Mandelbar)"), n_("Wie Mandelbrot, aber mit gespiegeltem z: dreizackige Form."),
        Mandelbrot, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.3", "0"), zoom 0.0, iter 1000, jc (0.5083, 0.7028), params P_ROT),
    info!(Tricorn3, n_("Tricorn (Potenz 3)"), n_("Gespiegeltes z hoch drei: vierzackige Formen."),
        Mandelbrot, Deep, Escape, deg 3.0, R 1000.0, julia true, z0 false, bla true,
        center ("0", "0"), zoom 0.0, iter 1000, jc (-0.6583, 0.8528), params P_ROT),
    info!(BurningShip, n_("Burning Ship"), n_("Beträge vor dem Quadrieren: ein brennendes Schiff mit Masten."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.4", "0.5"), zoom 0.3, iter 1000, jc (0.7439, 1.1114), params P_ROT),
    info!(BurningShip3, n_("Burning Ship (Potenz 3)"), n_("Burning Ship mit dritter Potenz."),
        AbsVariants, Deep, Escape, deg 3.0, R 1000.0, julia true, z0 false, bla true,
        center ("0", "0"), zoom 0.0, iter 1000, jc (0.6417, 0.5694), params P_ROT),
    info!(Celtic, n_("Celtic"), n_("Betrag des Realteils von z²: keltische Knotenmuster."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.5", "0"), zoom 0.0, iter 1000, jc (-1.0083, 0.1361), params P_ROT),
    info!(Buffalo, n_("Buffalo"), n_("Celtic und Burning Ship kombiniert: ein Büffelkopf."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.5", "0.4"), zoom 0.0, iter 1000, jc (-0.8083, -0.0306), params P_ROT),
    info!(PerpendicularMandelbrot, n_("Perpendicular Mandelbrot"), n_("Betrag nur beim Realteil im Mischterm: schiefe Apfelmännchen."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.5", "0"), zoom 0.0, iter 1000, jc (0.3583, 0.5194), params P_ROT),
    info!(PerpendicularBurningShip, n_("Perpendicular Burning Ship"), n_("Betrag nur beim Imaginärteil: senkrechte Schiffsstrukturen."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.5", "0"), zoom 0.0, iter 1000, jc (0.3917, 0.5861), params P_ROT),
    info!(Heart, n_("Herz-Mandelbrot"), n_("Spiegelsymmetrische Variante mit Herzform."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.3", "0"), zoom 0.0, iter 1000, jc (0.375, -0.0972), params P_ROT),
    info!(CelticMandelbar, n_("Celtic Mandelbar"), n_("Celtic mit gespiegeltem z."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.3", "0"), zoom 0.0, iter 1000, jc (-1.0417, 0.0528), params P_ROT),
    info!(PerpendicularCeltic, n_("Perpendicular Celtic"), n_("Celtic mit Betrag im Mischterm."),
        AbsVariants, Deep, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla true,
        center ("-0.4", "0"), zoom 0.0, iter 1000, jc (-0.9917, 0.1361), params P_ROT),
    // --- Standard ---
    info!(Newton3, n_("Newton z³ − 1"), n_("Newton-Verfahren für drei Wurzeln: farbige Einzugsgebiete mit unendlich feinen Grenzen."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia false, z0 true, bla false,
        center ("0", "0"), zoom -0.5, iter 100, jc (0.0, 0.0), params NO_PARAMS),
    info!(Newton4, n_("Newton z⁴ − 1"), n_("Newton-Verfahren für vier Wurzeln."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia false, z0 true, bla false,
        center ("0", "0"), zoom -0.5, iter 100, jc (0.0, 0.0), params NO_PARAMS),
    info!(Newton5, n_("Newton z⁵ − 1"), n_("Newton-Verfahren für fünf Wurzeln: Sternmuster."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia false, z0 true, bla false,
        center ("0", "0"), zoom -0.5, iter 100, jc (0.0, 0.0), params NO_PARAMS),
    info!(NewtonCycle, n_("Newton z³ − 2z + 2"), n_("Newton mit einem anziehenden Zyklus: schwarze Inseln, die nie eine Wurzel finden."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia false, z0 true, bla false,
        center ("0", "0"), zoom -0.5, iter 100, jc (0.0, 0.0), params NO_PARAMS),
    info!(Newton8, n_("Newton z⁸ + 15z⁴ − 16"), n_("Newton für acht Wurzeln: verschachtelte Blütenmuster."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia false, z0 true, bla false,
        center ("0", "0"), zoom -0.5, iter 100, jc (0.0, 0.0), params NO_PARAMS),
    info!(NewtonSin, n_("Newton sin(z)"), n_("Newton-Verfahren für die Sinusfunktion: unendlich viele Wurzeln in einer Reihe."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia false, z0 true, bla false,
        center ("0", "0"), zoom -1.0, iter 100, jc (0.0, 0.0), params NO_PARAMS),
    info!(Halley3, n_("Halley z³ − 1"), n_("Halley-Verfahren (schneller als Newton): rundere Einzugsgebiete."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia false, z0 true, bla false,
        center ("0", "0"), zoom -0.5, iter 100, jc (0.0, 0.0), params NO_PARAMS),
    info!(Nova, n_("Nova"), n_("Newton-Schritt plus c: Apfelmännchen-artige Inseln in Newton-Mustern."),
        Newton, Standard, Convergent, deg 0.0, R 0.0, julia true, z0 false, bla false,
        center ("-0.45", "0"), zoom 2.3, iter 200, jc (-0.5, 0.0), params P_NOVA),
    info!(Magnet1, n_("Magnet I"), n_("Aus der Physik der Magnetisierung: Escape und Fixpunkt zugleich."),
        Exotic, Standard, EscapeOrConverge, deg 2.0, R 100.0, julia true, z0 false, bla false,
        center ("1.4", "0"), zoom -0.5, iter 500, jc (1.5, 0.5), params NO_PARAMS),
    info!(Magnet2, n_("Magnet II"), n_("Höhere Variante des Magnet-Modells."),
        Exotic, Standard, EscapeOrConverge, deg 2.0, R 100.0, julia true, z0 false, bla false,
        center ("1.0", "0"), zoom -0.1, iter 500, jc (1.2, 0.4), params NO_PARAMS),
    info!(Phoenix, n_("Phoenix"), n_("Erinnert sich an den vorletzten Wert: flammenartige Julia-Mengen."),
        Exotic, Standard, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla false,
        center ("0", "0"), zoom 0.3, iter 1000, jc (0.5667, 0.0), params P_PHOENIX),
    info!(Lambda, n_("Lambda (logistisch)"), n_("Die logistische Gleichung c·z·(1−z) in der komplexen Ebene."),
        Exotic, Standard, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla false,
        center ("1", "0"), zoom -1.3, iter 1000, jc (2.9, 0.2), params NO_PARAMS),
    info!(Sine, n_("Sinus c·sin(z)"), n_("Transzendente Formel: unendlich viele Kopien, die sich wiederholen."),
        Exotic, Standard, Escape, deg 0.0, R 50.0, julia true, z0 false, bla false,
        center ("0", "0"), zoom -1.0, iter 500, jc (1.0, 0.2), params NO_PARAMS),
    info!(Exp, n_("Exponential c·eᶻ"), n_("Exponentialfunktion: Haare und Spiralen."),
        Exotic, Standard, Escape, deg 0.0, R 50.0, julia true, z0 false, bla false,
        center ("1.5", "0"), zoom 0.5, iter 500, jc (0.3, 0.0), params NO_PARAMS),
    info!(Cosh, n_("Kosinus hyperbolicus cosh(z) + c"), n_("Transzendente Formel mit geschwungenen Bändern."),
        Exotic, Standard, Escape, deg 0.0, R 50.0, julia true, z0 false, bla false,
        center ("0", "0"), zoom -1.5, iter 500, jc (0.0, 0.8), params NO_PARAMS),
    info!(Tetration, n_("Potenzturm c^z"), n_("Unendliche Potenztürme: wo konvergiert c^c^c^…?"),
        Exotic, Standard, Escape, deg 0.0, R 1.0e10, julia false, z0 false, bla false,
        center ("1", "0"), zoom -0.5, iter 500, jc (0.0, 0.0), params NO_PARAMS),
    info!(Manowar, n_("Manowar"), n_("Addiert den vorletzten Wert: quallenartige Formen."),
        Exotic, Standard, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla false,
        center ("-0.3", "0"), zoom 0.5, iter 1000, jc (0.1, 0.05), params NO_PARAMS),
    info!(Spider, n_("Spider"), n_("Der Parameter wandert mit: spinnenbeinartige Ranken."),
        Exotic, Standard, Escape, deg 2.0, R 1000.0, julia false, z0 false, bla false,
        center ("-0.5", "0"), zoom 0.3, iter 1000, jc (0.0, 0.0), params NO_PARAMS),
    info!(Glynn, n_("Glynn"), n_("Julia-Menge mit gebrochenem Exponenten: baumartige Verzweigungen."),
        Exotic, Standard, Escape, deg 1.5, R 1000.0, julia false, z0 true, bla false,
        center ("0.0", "0.0"), zoom 0.8, iter 1000, jc (-0.2, 0.0), params P_GLYNN),
    info!(Collatz, n_("Collatz"), n_("Die Collatz-Vermutung, fortgesetzt in die komplexe Ebene."),
        Classic, Standard, Escape, deg 0.0, R 1.0e4, julia false, z0 true, bla false,
        center ("0", "0"), zoom 1.0, iter 300, jc (0.0, 0.0), params NO_PARAMS),
    info!(Barnsley1, n_("Barnsley I"), n_("Klassiker von Michael Barnsley: je nach Vorzeichen eine von zwei Abbildungen."),
        Classic, Standard, Escape, deg 0.0, R 2.0, julia true, z0 false, bla false,
        center ("0", "0"), zoom -0.5, iter 500, jc (0.6, 1.1), params NO_PARAMS),
    info!(Barnsley2, n_("Barnsley II"), n_("Zweite Barnsley-Variante mit anderer Fallunterscheidung."),
        Classic, Standard, Escape, deg 0.0, R 2.0, julia true, z0 false, bla false,
        center ("0", "0"), zoom -0.5, iter 500, jc (0.6, 1.1), params NO_PARAMS),
    info!(Barnsley3, n_("Barnsley III"), n_("Dritte Barnsley-Variante: z² − 1 mit Störterm."),
        Classic, Standard, Escape, deg 0.0, R 2.0, julia true, z0 false, bla false,
        center ("0", "0"), zoom -0.5, iter 500, jc (0.1, 0.36), params NO_PARAMS),
    info!(Sierpinski, n_("Sierpiński-Dreieck"), n_("Das berühmte Dreieck aus Dreiecken als Fluchtzeit-Fraktal."),
        Classic, Standard, Escape, deg 0.0, R 11.27, julia false, z0 true, bla false,
        center ("0.5", "0.5"), zoom 2.0, iter 200, jc (0.0, 0.0), params NO_PARAMS),
    info!(Lyapunov, n_("Lyapunov"), n_("Ordnung und Chaos der logistischen Gleichung mit zwei wechselnden Raten."),
        Classic, Standard, Lyapunov, deg 0.0, R 0.0, julia false, z0 false, bla false,
        center ("3.0", "3.0"), zoom 1.84, iter 1000, jc (0.0, 0.0), params NO_PARAMS),
    info!(InverseMandelbrot, n_("Mandelbrot (Kehrwert)"), n_("Das Apfelmännchen in der Ebene 1/c: von innen nach außen gestülpt."),
        Mandelbrot, Standard, Escape, deg 2.0, R 1000.0, julia false, z0 false, bla false,
        center ("1.7", "0"), zoom 0.55, iter 1000, jc (0.0, 0.0), params NO_PARAMS),
    // --- P4-C3: Formel-Labor (P9) ---
    info!(FibonacciMandelbrot, n_("Fibonacci-Mandelbrot"), n_("Multipliziert die letzten beiden Werte: z·z₋₁ + c. Außen ein schlichtes Kissen, in der Tiefe Minibrots, Spiralen und eigene Rhythmen."),
        Exotic, Standard, Escape, deg GOLDEN_RATIO, R 1000.0, julia true, z0 false, bla false,
        center ("-0.35", "0"), zoom 0.655, iter 1000, jc (0.27862, -0.65962), params P_FIB_MANDEL),
    info!(FibonacciCeltic, n_("Fibonacci-Celtic"), n_("Wie Fibonacci-Mandelbrot, aber mit Betrag im Realteil: Komet, Pfeil, Fisch oder Käfer – je nach Startwert. In der Tiefe Federn und Flammen."),
        Exotic, Standard, Escape, deg GOLDEN_RATIO, R 1000.0, julia true, z0 false, bla false,
        center ("-2.13", "0"), zoom 0.5617, iter 1000, jc (-1.58391, 0.14583), params P_FIB_CELTIC),
    // --- P4-C4: Formel-Labor (P9) ---
    info!(PoleMandelbrot, n_("Pol-Mandelbrot „Augen“"), n_("Apfelmännchen mit einer Polstelle daneben: z² + c + ε/(z − p). Leuchtende Augen, in der Tiefe Blasenschaum."),
        Exotic, Standard, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla false,
        center ("-1.67", "0"), zoom 1.0365, iter 1000, jc (-0.45968, -0.02874), params P_POLE),
    info!(MagnetPower, n_("Magnet-Potenz"), n_("Magnet-Formel mit höherer Potenz b: Blütenrosetten und Schaum mit b-zähligen Knoten."),
        Exotic, Standard, EscapeOrConverge, deg 4.0, R 100.0, julia true, z0 false, bla false,
        center ("2.06", "0"), zoom -1.3363, iter 500, jc (1.5, 0.5), params P_MAGNET_POWER),
    info!(NewtonHybrid, n_("Newton-Hybrid"), n_("Abwechselnd z² + c und ein Newton-Schritt für zᵐ − 1: Apfelmännchen mit Blütenknospen und Linsenketten, sauber in jeder Tiefe."),
        Exotic, Standard, Escape, deg std::f64::consts::SQRT_2, R 1000.0, julia true, z0 false, bla false,
        center ("-1.27", "0"), zoom -0.1043, iter 1000, jc (-2.281, 0.03045), params P_NEWTON_HYBRID),
    info!(TwistMandelbrot, n_("Twist-Mandelbrot"), n_("z² mit einer Drehung, die mit |z| wächst: Spiralgalaxien. Nur flach zoombar (die Formel ist nicht winkeltreu)."),
        Exotic, Standard, Escape, deg 2.0, R 1000.0, julia true, z0 false, bla false,
        center ("0.093", "0.486"), zoom 0.415, iter 1000, jc (0.31933, 0.52353), params P_TWIST),
];

impl FormulaId {
    /// Metadaten (Tabelle [`FORMULAS`]).
    pub fn info(self) -> &'static FormulaInfo {
        FORMULAS.iter().find(|f| f.id == self).expect("jede FormulaId steht in FORMULAS")
    }

    /// Alle Formeln in Anzeigereihenfolge.
    pub fn all() -> impl Iterator<Item = FormulaId> {
        FORMULAS.iter().map(|f| f.id)
    }

    /// Voreinstellungen (Formelparameter + Übersicht), z. B. die vier Startwerte von Fibonacci-Celtic
    /// (P4-C3). Leer für die meisten Formeln.
    pub fn presets(self) -> &'static [FormulaPreset] {
        match self {
            FormulaId::FibonacciCeltic => PRESETS_FIB_CELTIC,
            // P4-C4
            FormulaId::NewtonHybrid => PRESETS_NEWTON_HYBRID,
            FormulaId::TwistMandelbrot => PRESETS_TWIST,
            _ => &[],
        }
    }

    /// Glättungsgrad mit den Formelparametern (P4-C4): Magnet-Potenz `b`, Newton-Hybrid
    /// `2^(Zahl der A-Schritte / Länge des Fahrplans)`, Glynn der Exponent; sonst
    /// `FormulaInfo::degree`.
    pub fn effective_degree(self, params: &[f64; 4]) -> f64 {
        match self {
            FormulaId::Glynn if params[0] > 0.0 => params[0],
            FormulaId::MagnetPower if params[0] > 1.0 => params[0],
            FormulaId::NewtonHybrid => {
                let s = hybrid_schedule(params);
                let a = s.iter().filter(|&&b| !b).count() as f64;
                2f64.powf(a / s.len() as f64)
            }
            _ => self.info().degree,
        }
    }

    /// Ist Formelparameter `i` ganzzahlig (Regler in ganzen Schritten)? (P4-C4)
    pub fn param_is_integer(self, i: usize) -> bool {
        matches!((self, i), (FormulaId::NewtonHybrid, 0 | 1) | (FormulaId::TwistMandelbrot, 1))
    }

    /// Stabiler Text-Schlüssel (wie in Dateien), z. B. `"burning_ship"`.
    pub fn key(self) -> String {
        serde_json_key(self)
    }

    /// Tiefzoom-Klasse (`docs/herleitung/tiefzoom-alle-formeln.md` §1).
    pub fn deep_class(self) -> DeepClass {
        use FormulaId::*;
        match self {
            Mandelbrot | Multibrot3 | Multibrot4 | Multibrot5 | Tricorn | Tricorn3 => DeepClass::Power,
            BurningShip | BurningShip3 | Celtic | Buffalo | PerpendicularMandelbrot | PerpendicularBurningShip
            | Heart | CelticMandelbar | PerpendicularCeltic => DeepClass::Abs,
            InverseMandelbrot | Lambda | Tetration => DeepClass::Transform,
            Newton3 | Newton4 | Newton5 | NewtonCycle | Newton8 | NewtonSin | Halley3 => DeepClass::Newton,
            Nova | Magnet1 | Magnet2 => DeepClass::Rational,
            Phoenix | Manowar | Spider | FibonacciMandelbrot | FibonacciCeltic => DeepClass::TwoRegister,
            Sine | Exp | Cosh | Glynn | Collatz => DeepClass::Transcendental,
            Barnsley1 | Barnsley2 | Barnsley3 | Sierpinski => DeepClass::Piecewise,
            Lyapunov => DeepClass::Lyapunov,
            // P4-C4: Pol-Mandelbrot, Magnet-Potenz und Newton-Hybrid sind rationale Parameterebenen
            // (K5-Verfahren; der Hybrid mit Phasen-Spuren), Twist ist nicht konform (nur flach)
            PoleMandelbrot | MagnetPower | NewtonHybrid => DeepClass::Rational,
            TwistMandelbrot => DeepClass::Abs,
        }
    }
}

/// Fahrplan des Newton-Hybrids (P4-C4): `false` = Schritt A (`z² + c`), `true` = Schritt B
/// (Newton für `z^m − 1`). `params[1]`: 0 = AB, 1 = ABB, 2 = AAB.
pub fn hybrid_schedule(params: &[f64; 4]) -> &'static [bool] {
    match params[1].round() as i64 {
        1 => &[false, true, true],
        2 => &[false, false, true],
        _ => &[false, true],
    }
}

/// Newton-Grad `m` des Newton-Hybrids (3, 4 oder 5).
pub fn hybrid_m(params: &[f64; 4]) -> u32 {
    (params[0].round() as i64).clamp(3, 5) as u32
}

fn serde_json_key(id: FormulaId) -> String {
    // Serialisierung über serde ohne serde_json-Abhängigkeit: Debug-Name -> snake_case.
    let s = format!("{id:?}");
    let mut out = String::with_capacity(s.len() + 4);
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_has_info_and_unique_position() {
        let mut seen = std::collections::HashSet::new();
        for f in FORMULAS {
            assert!(seen.insert(f.id), "doppelt: {:?}", f.id);
            assert_eq!(f.id.info().id, f.id);
        }
        assert!(FORMULAS.len() >= 40);
    }

    #[test]
    fn lyapunov_default_view_stays_inside_valid_rates() {
        // Raten außerhalb von [0, 4] sind chaotisch/undefiniert und erscheinen schwarz.
        let f = FormulaId::Lyapunov.info();
        let h = 4.0 / f.default_zoom_log2.exp2();
        let w = h * 16.0 / 9.0;
        let (cx, cy): (f64, f64) = (f.default_center.0.parse().unwrap(), f.default_center.1.parse().unwrap());
        for v in [cx - w / 2.0, cx + w / 2.0, cy - h / 2.0, cy + h / 2.0] {
            assert!((0.0..=4.0).contains(&v), "Rand {v} außerhalb [0,4]");
        }
    }

    /// Namen, Beschreibungen, Gruppen, Regler und Vorlagen werden beim Anzeigen mit `tr` übersetzt:
    /// Jeder Text braucht einen englischen Eintrag (`fz-i18n/src/en/formulas.rs`).
    #[test]
    fn texts_have_english() {
        let mut missing = Vec::new();
        let mut check = |s: &str| {
            if fz_i18n::english(s).is_none() {
                missing.push(s.to_string());
            }
        };
        for c in Category::ALL {
            check(c.name_de());
        }
        for f in FORMULAS {
            check(f.name);
            check(f.description);
            for p in f.params {
                check(p.name_de);
            }
            for pr in f.id.presets() {
                check(pr.name_de);
                check(pr.description);
            }
        }
        assert!(missing.is_empty(), "ohne englischen Text: {missing:?}");
    }

    #[test]
    fn key_matches_serde() {
        for f in FORMULAS {
            let json = serde_json::to_string(&f.id).unwrap();
            assert_eq!(json, format!("\"{}\"", f.id.key()));
        }
    }
}
