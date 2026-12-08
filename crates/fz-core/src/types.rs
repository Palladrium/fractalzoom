//! Gemeinsame Datentypen (Vertrag zwischen CPU-Kern, GPU-Kern, Färbung, Engine und Oberfläche).
//!
//! **Änderungen an diesen Typen nur in Absprache** (siehe `docs/architektur.md`, Abschnitt „Verträge“).
//! Die GPU-Seite (WGSL) spiegelt [`RawPixel`] exakt.

use bytemuck::{Pod, Zeroable};

/// Rohdaten eines Pixels: 16 Byte, identisch auf CPU und GPU.
///
/// WGSL-Gegenstück:
/// ```wgsl
/// struct RawPixel { n: u32, frac: f32, de: f32, flags: u32 }
/// ```
///
/// Bedeutung je nach Formelart (siehe `docs/spec/faerbung.md`):
/// - **Escape** (`flags & ESCAPED`): geglättete Iterationszahl `n + frac`. `n` ist die ganze
///   Iterationszahl beim Entkommen (gesättigt bei `u32::MAX`), `frac` der Glättungsanteil
///   (typisch in `[0, 1)`, darf leicht darüber/darunter liegen).
/// - **Innen** (`flags & INTERIOR`): `max_iter` erreicht. `n = max_iter` (gesättigt), `frac = 0`.
/// - **Konvergent** (`flags & CONVERGED`, Newton & Co.): `n + frac` = geglättete Zahl der Schritte bis
///   zur Konvergenz, Wurzelindex in den Bits 8..15.
/// - **Lyapunov** (`flags & LYAPUNOV`): `de` enthält den Lyapunov-Exponenten λ, `n` die Iterationen.
/// - `de` enthält sonst (falls `DE_VALID`) die Distanzschätzung in Pixeln.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct RawPixel {
    pub n: u32,
    pub frac: f32,
    pub de: f32,
    pub flags: u32,
}

/// Bits in [`RawPixel::flags`].
pub mod flags {
    /// Escape-Formel: Orbit hat den Fluchtradius verlassen.
    pub const ESCAPED: u32 = 1 << 0;
    /// `max_iter` erreicht, weder entkommen noch konvergiert.
    pub const INTERIOR: u32 = 1 << 1;
    /// Konvergente Formel (Newton, Nova, Magnet-Fixpunkt …) hat eine Wurzel/einen Zyklus erreicht.
    pub const CONVERGED: u32 = 1 << 2;
    /// `de` enthält eine gültige Distanzschätzung (in Pixeln).
    pub const DE_VALID: u32 = 1 << 3;
    /// `de` enthält den Lyapunov-Exponenten.
    pub const LYAPUNOV: u32 = 1 << 4;
    /// Ergebnis ist eine Näherung mit bekannter Unsicherheit: „markiert, nicht repariert“
    /// (ADR 005: Glitch-Detektor Σ über der Schwelle, Referenz zu kurz). Nur Diagnose; die Färbung
    /// behandelt das Pixel wie sonst.
    pub const APPROX: u32 = 1 << 5;
    /// Pixel wurde noch nicht berechnet (progressive Anzeige).
    pub const PENDING: u32 = 1 << 6;
    /// Innenerkennung (P5, Entwurf v2-funktionen.md §1): Das Pixel wurde früh als innen erkannt
    /// (`|∂z_n/∂z_1| < 2^-10`), immer zusammen mit [`INTERIOR`]. `n` ist dann die Iteration der
    /// Erkennung statt `max_iter`. Die Färbung behandelt das Pixel wie jedes Innenpixel.
    pub const INTERIOR_EARLY: u32 = 1 << 7;
    /// Wurzelindex (konvergente Formeln): Bits 8..15.
    pub const ROOT_SHIFT: u32 = 8;
    pub const ROOT_MASK: u32 = 0xFF << ROOT_SHIFT;

    pub fn root_index(flags: u32) -> u32 {
        (flags & ROOT_MASK) >> ROOT_SHIFT
    }
}

/// Rohbild (Zeilen von oben nach unten, Pixel von links nach rechts).
#[derive(Clone, Debug, Default)]
pub struct RawImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<RawPixel>,
}

impl RawImage {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, pixels: vec![RawPixel::default(); (width as usize) * (height as usize)] }
    }
    pub fn get(&self, x: u32, y: u32) -> RawPixel {
        self.pixels[(y as usize) * (self.width as usize) + x as usize]
    }
}

/// Reelle floatexp-Zahl als reine Daten: Wert = `m · 2^e`. Normiert: `|m|` in `[0.5, 1)` oder `m = 0, e = 0`.
///
/// Arithmetik liegt in `fz-num`; dieser Typ dient nur dem Austausch zwischen Crates.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fexp {
    pub m: f64,
    pub e: i32,
}

impl Fexp {
    pub const ZERO: Fexp = Fexp { m: 0.0, e: 0 };

    /// Normierte Darstellung von `x` (endlich vorausgesetzt).
    pub fn from_f64(x: f64) -> Fexp {
        if x == 0.0 || !x.is_finite() {
            return Fexp::ZERO;
        }
        let (m, e) = frexp(x);
        Fexp { m, e }
    }

    /// `m · 2^e` als f64 (Unterlauf -> 0, Überlauf -> ±inf).
    pub fn to_f64(self) -> f64 {
        ldexp(self.m, self.e)
    }

    /// `m · 2^e`, aus beliebigem (nicht normiertem) Paar.
    pub fn new(m: f64, e: i32) -> Fexp {
        let f = Fexp::from_f64(m);
        if f.m == 0.0 { Fexp::ZERO } else { Fexp { m: f.m, e: f.e + e } }
    }

    /// log2(|x|) (für Größenvergleiche); -inf für 0.
    pub fn log2_abs(self) -> f64 {
        if self.m == 0.0 { f64::NEG_INFINITY } else { self.m.abs().log2() + self.e as f64 }
    }
}

/// Komplexe floatexp-Zahl als reine Daten: Wert = `(re + i·im) · 2^exp`, gemeinsamer Exponent.
/// Normiert: `max(|re|, |im|)` in `[0.5, 1)` oder beide 0 und `exp = 0`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CFexp {
    pub re: f64,
    pub im: f64,
    pub exp: i32,
}

impl CFexp {
    pub const ZERO: CFexp = CFexp { re: 0.0, im: 0.0, exp: 0 };

    /// Aus zwei f64 (endlich vorausgesetzt).
    pub fn from_f64(re: f64, im: f64) -> CFexp {
        CFexp::new(re, im, 0)
    }

    /// `(re + i·im) · 2^exp` aus beliebigem Paar, normiert.
    pub fn new(re: f64, im: f64, exp: i32) -> CFexp {
        let a = re.abs().max(im.abs());
        if a == 0.0 || !a.is_finite() {
            return CFexp::ZERO;
        }
        let (_, e) = frexp(a);
        CFexp { re: ldexp(re, -e), im: ldexp(im, -e), exp: exp + e }
    }

    /// Als f64-Paar (Unterlauf -> 0).
    pub fn to_f64(self) -> (f64, f64) {
        (ldexp(self.re, self.exp), ldexp(self.im, self.exp))
    }

    pub fn is_zero(self) -> bool {
        self.re == 0.0 && self.im == 0.0
    }

    /// log2(max(|re|,|im|)), -inf für 0.
    pub fn log2_abs(self) -> f64 {
        let a = self.re.abs().max(self.im.abs());
        if a == 0.0 { f64::NEG_INFINITY } else { a.log2() + self.exp as f64 }
    }
}

/// Orbitwert mit **eigenem Exponenten je Komponente** (P3 §3, ADR 005):
/// Wert = `re · 2^exp_re + i · im · 2^exp_im`. Normiert: `|re|` in `[0.5, 1)` oder `re = 0` und
/// `exp_re = 0`; ebenso `im`. 24 Byte wie [`CFexp`].
///
/// Grund: Mit gemeinsamem Exponenten ([`CFexp`]) geht eine Komponente, die mehr als 2^1074-mal
/// kleiner ist als die andere, samt Vorzeichen verloren. Betragsformeln brauchen aber genau dieses
/// Vorzeichen (`diffabs`), sobald die Pixelabweichung so klein ist wie die Komponente
/// (Burning-Ship-Achsenfehler ab 1e320, `docs/entwurf/v2-funktionen.md` §3).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbitZ {
    pub re: f64,
    pub im: f64,
    pub exp_re: i32,
    pub exp_im: i32,
}

impl OrbitZ {
    pub const ZERO: OrbitZ = OrbitZ { re: 0.0, im: 0.0, exp_re: 0, exp_im: 0 };

    /// `re_m · 2^re_e + i · im_m · 2^im_e` aus beliebigen Paaren, je Komponente normiert.
    pub fn new(re_m: f64, re_e: i32, im_m: f64, im_e: i32) -> OrbitZ {
        let a = Fexp::new(re_m, re_e);
        let b = Fexp::new(im_m, im_e);
        OrbitZ { re: a.m, im: b.m, exp_re: a.e, exp_im: b.e }
    }

    /// Aus zwei f64 (endlich vorausgesetzt).
    pub fn from_f64(re: f64, im: f64) -> OrbitZ {
        OrbitZ::new(re, 0, im, 0)
    }

    /// Aus der Form mit gemeinsamem Exponenten (verlustfrei).
    pub fn from_cfexp(c: CFexp) -> OrbitZ {
        OrbitZ::new(c.re, c.exp, c.im, c.exp)
    }

    /// In die Form mit gemeinsamem Exponenten (die kleinere Komponente kann dabei unterlaufen).
    pub fn to_cfexp(self) -> CFexp {
        let e = if self.re == 0.0 {
            self.exp_im
        } else if self.im == 0.0 {
            self.exp_re
        } else {
            self.exp_re.max(self.exp_im)
        };
        CFexp::new(
            ldexp(self.re, (self.exp_re as i64 - e as i64).clamp(-4000, 0) as i32),
            ldexp(self.im, (self.exp_im as i64 - e as i64).clamp(-4000, 0) as i32),
            e,
        )
    }

    /// Realteil als reelle floatexp-Zahl.
    pub fn re_fexp(self) -> Fexp {
        Fexp { m: self.re, e: self.exp_re }
    }

    /// Imaginärteil als reelle floatexp-Zahl.
    pub fn im_fexp(self) -> Fexp {
        Fexp { m: self.im, e: self.exp_im }
    }

    /// Als f64-Paar (Unterlauf → 0).
    pub fn to_f64(self) -> (f64, f64) {
        (ldexp(self.re, self.exp_re), ldexp(self.im, self.exp_im))
    }

    pub fn is_zero(self) -> bool {
        self.re == 0.0 && self.im == 0.0
    }

    /// log2 der größeren Komponente, -inf für 0.
    pub fn log2_abs(self) -> f64 {
        self.re_fexp().log2_abs().max(self.im_fexp().log2_abs())
    }
}

impl From<CFexp> for OrbitZ {
    fn from(c: CFexp) -> OrbitZ {
        OrbitZ::from_cfexp(c)
    }
}

/// `x = m · 2^e` mit `|m|` in `[0.5, 1)`. Für 0/inf/nan: `(x, 0)`.
pub fn frexp(x: f64) -> (f64, i32) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let bits = x.to_bits();
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    if exp_bits == 0 {
        // subnormal: erst hochskalieren
        let (m, e) = frexp(x * f64::from_bits(0x4350_0000_0000_0000)); // 2^54
        return (m, e - 54);
    }
    let e = exp_bits - 1022;
    let m = f64::from_bits((bits & !(0x7ff << 52)) | (1022u64 << 52));
    (m, e)
}

/// `m · 2^e` ohne Zwischen-Über/Unterlauf (sättigt bei extremen Exponenten).
pub fn ldexp(m: f64, e: i32) -> f64 {
    if m == 0.0 || !m.is_finite() {
        return m;
    }
    let mut r = m;
    let mut e = e.clamp(-2200, 2200);
    while e > 1000 {
        r *= f64::from_bits(((1023 + 1000) as u64) << 52);
        e -= 1000;
    }
    while e < -1000 {
        r *= f64::from_bits(((1023 - 1000) as u64) << 52);
        e += 1000;
    }
    r * f64::from_bits(((1023 + e) as u64) << 52)
}

/// Referenzorbit für den Deep-Zoom-Weg (Perturbation).
///
/// Erzeugt vom CPU-Kern (Hochpräzision, `fz-num`), verbraucht von CPU- und GPU-Pixelrechnung.
#[derive(Clone, Debug)]
pub struct ReferenceOrbit {
    /// Formel, für die der Orbit gilt.
    pub formula: crate::formula::FormulaId,
    /// `Z_0, Z_1, …, Z_{len-1}`. Im Mandelbrot-Modus ist `Z_0 = 0`.
    /// Mit Periodenstopp (`period = Some(p)`) gilt `len == p` und `Z_p = Z_0` (Rebasing an `m = 0`),
    /// das Pixel rebased bei `m == len`. Ohne Periode ist `Z_{len-1}` der letzte Wert (entkommen,
    /// Ball-Stopp oder `max_iter`), das Pixel rebased spätestens bei `m == len − 1`
    /// (siehe `fz_core::reference::end_index`).
    ///
    /// Julia-Modus (ADR 005): Startspur `Z_0 = ` Referenzpunkt (Bildmitte), kritische Spur `Z_0 = 0`.
    /// Exponent je Komponente ([`OrbitZ`]).
    pub z: Vec<OrbitZ>,
    /// Periode, falls die Referenz ein Minibrot-Kern ist (Ball-Test + Newton, siehe K5).
    pub period: Option<u32>,
    /// Iteration, bei der die Referenz entkommen ist (sonst `None`: lief bis `max_iter` oder Periode).
    pub escaped_at: Option<u32>,
    /// Lage der Referenz relativ zur Bildmitte: `C_ref − Mitte` (bzw. `z0_ref − Mitte` im Julia-Modus).
    pub ref_offset: CFexp,
    /// Für die Zahlentyp-Wahl: größter und kleinster `log2|Z_n|` (ohne `Z_0 = 0`).
    pub max_log2: f64,
    pub min_log2: f64,
    /// Zyklus-Schleife (P5, Entwurf v2-funktionen.md §1.7): Die Referenz liegt im Inneren und ist
    /// gegen einen anziehenden Zyklus gelaufen. Am Endindex `E = len − 1` springt das Pixel zurück:
    /// `δz ← δz + Δ`, `m ← start` (exakt, Δ aus dem Festkomma). `None`: Ende wie bisher.
    pub cycle: Option<CycleLoop>,
}

/// Zyklus-Schleife einer innen liegenden Referenz (P5, Entwurf v2-funktionen.md §1.7,
/// Herleitung `docs/herleitung/innenerkennung.md` §3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CycleLoop {
    /// Rücksprungziel `n₀` (`≡ 1 mod 1024`, damit BLA-Sprünge ausgerichtet bleiben).
    pub start: u32,
    /// Schleifenlänge `L = E − n₀`, ein Vielfaches der Periode des Zyklus.
    pub len: u32,
    /// `Δ = Z_E − Z_{n₀}`, exakt im Festkomma gebildet und dann gerundet.
    pub delta: OrbitZ,
    /// log2 des kleinsten Pixelabstands (im Raum des Rechenwegs), für den `|Δ|` klein genug ist
    /// (Wiederverwendung tiefer erst nach neuer Rechnung, `reference::check_reuse`).
    pub spacing_log2: f64,
}

/// Zusatzkanal eines Pixels (P5, Entwurf v2-funktionen.md §5.3): 8 Byte, CPU = GPU. Nur bei Bedarf
/// gerechnet (Stripe-Färbung); [`RawPixel`] bleibt 16 Byte.
///
/// WGSL-Gegenstück: `struct RawAux { stripe: f32, extra: f32 }`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct RawAux {
    /// Stripe-Wert in `[0, 1]` (geglättet), Innenpixel 0.
    pub stripe: f32,
    /// Reserviert (Index des kleinsten `|z_n|`, Periode/Strukturkarte); derzeit 0.
    pub extra: f32,
}

impl ReferenceOrbit {
    pub fn len(&self) -> usize {
        self.z.len()
    }
    pub fn is_empty(&self) -> bool {
        self.z.is_empty()
    }
}

/// Art einer Spur in einem [`ReferenceSet`] (ADR 005).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrackKind {
    /// Startspur: Orbit des Referenzpunkts. Parameterebene: `Z_0 = 0` bei `c = C_ref`;
    /// Julia-Modus: `Z_0 = ` Referenzpunkt (meist die Bildmitte) bei festem `c = k`.
    Center,
    /// Orbit des j-ten singulären Werts (kritischer Punkt, asymptotischer Wert) bei festem
    /// Parameter: Rebasing-Ziel (`docs/herleitung/tiefzoom-alle-formeln.md` §2.4). Julia-Modus
    /// K1/K2: `Critical(0)` = Orbit von 0 bei `c = k`.
    Critical(u8),
    /// Orbit je Phase einer Folge (Lyapunov, Hybride). Noch nicht benutzt.
    Phase(u8),
    /// Konstanter Orbit (Fixpunkt, Wurzel). Noch nicht benutzt.
    Constant,
}

/// Nächster Sonderpunkt eines Orbitschritts (ADR 005, für K4–K7): Index `index` in der Liste der
/// Formel und der relativ genaue Abstand `w = Z − q` aus dem Bignum. Noch nicht benutzt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpecialRef {
    pub index: u32,
    pub w: OrbitZ,
}

/// Hilfswerte einer Spur (ADR 005). Für K1/K2/K3 leer; die Klassen K4–K9 legen hier je Schritt
/// relativ genaue Werte aus dem Bignum ab (z. B. `f'(Z)`, `sin Z`, `cos Z`, `N(Z)`, `D(Z)`).
#[derive(Clone, Debug, Default)]
pub struct TrackAux {
    /// `stride` Werte je Orbitschritt hintereinander.
    pub values: Vec<OrbitZ>,
    pub stride: u32,
    /// Nächster Sonderpunkt je Schritt (leer = keiner).
    pub special: Vec<SpecialRef>,
    /// Zweites Zustandsregister je Schritt (Phoenix, Manowar, Spider; leer = keins).
    pub z2: Vec<OrbitZ>,
}

/// Eine Spur eines Referenzsatzes: Art, Orbit (mit Periode, Fluchtindex, Endindex wie
/// [`ReferenceOrbit`]) und optionale Hilfswerte.
#[derive(Clone, Debug)]
pub struct Track {
    pub kind: TrackKind,
    pub orbit: std::sync::Arc<ReferenceOrbit>,
    pub aux: Option<std::sync::Arc<TrackAux>>,
}

/// Referenzsatz (ADR 005): alle Orbits, die die Pixel eines Bildes brauchen.
///
/// - Spur 0 ist die **Startspur**: Jedes Pixel beginnt dort mit `m = 0`.
/// - `rebase_track` ist das **Rebasing-Ziel**: Ist `|Z_m + δ| < |δ|` oder endet die aktuelle Spur,
///   wechselt das Pixel dorthin (`δ ← Z_m + δ`, `m ← 0`). Das Ziel beginnt mit `Z_0 = 0` (kritischer
///   Punkt), daher ist der Wechsel exakt.
/// - Parameterebene (K1/K2, auch K3 nach der Transformation): eine Spur, Rebasing auf sich selbst.
/// - Julia-Modus K1/K2: Spur 0 = Orbit der Bildmitte, Spur 1 = kritischer Orbit, Rebasing auf 1.
///
/// BLA-Tabellen gibt es je Spur (Liste parallel zu `tracks`, gebaut mit [`crate::bla::build`] und
/// `|δc|_max = 0` im Julia-Modus).
#[derive(Clone, Debug)]
pub struct ReferenceSet {
    pub tracks: Vec<Track>,
    pub rebase_track: u32,
}

impl ReferenceSet {
    /// Eine Spur, Rebasing auf sich selbst (Parameterebene, V1).
    pub fn single(orbit: std::sync::Arc<ReferenceOrbit>) -> ReferenceSet {
        ReferenceSet { tracks: vec![Track { kind: TrackKind::Center, orbit, aux: None }], rebase_track: 0 }
    }

    /// Startspur.
    pub fn start(&self) -> &std::sync::Arc<ReferenceOrbit> {
        &self.tracks[0].orbit
    }

    /// Rebasing-Ziel.
    pub fn rebase(&self) -> &std::sync::Arc<ReferenceOrbit> {
        &self.tracks[(self.rebase_track as usize).min(self.tracks.len() - 1)].orbit
    }

    /// Gesamtzahl gespeicherter Orbitwerte (Speicher).
    pub fn values(&self) -> usize {
        self.tracks.iter().map(|t| t.orbit.z.len()).sum()
    }
}

/// Ein Eintrag der BLA-Tabelle: Für `|z| < r` gilt nach `len` Iterationen ab Startindex
/// `z_{m+len} ≈ a·z_m + b·dc` (Mandelbrot-Modus; `dc` = Pixel-Abstand zur Referenz).
///
/// Betragsformeln und Tricorn (P5, Entwurf v2-funktionen.md §2): `z_{m+len} ≈ a·F(z_m) + b·dc +
/// q·conj(dc)` mit `F = conj`, falls `flip`, sonst Identität. Für holomorphe Formeln `q = 0`,
/// `flip = false` (unverändert).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlaEntry {
    pub a: CFexp,
    pub b: CFexp,
    /// Gültigkeitsradius (für `|z|`), schon um `|b|·|dc_max|` verkleinert (siehe K5, Merge-Regel).
    pub r: Fexp,
    /// Zahl der übersprungenen Iterationen.
    pub len: u32,
    /// Faktor von `conj(dc)` (Betragsformeln; sonst 0).
    pub q: CFexp,
    /// Spiegelbit: `a` wirkt auf `conj(z)` (Betragsformeln, Tricorn; sonst `false`).
    pub flip: bool,
}

/// BLA-Tabelle als Binärbaum über die Iterationen der Referenz.
///
/// `levels[k]` enthält Einträge mit `len = 2^(min_level + k)`. Eintrag `i` beginnt beim
/// Referenzindex `m = 1 + i · 2^(min_level + k)` (wie K5 und K2/K3: der Index 0 hat `Z_0 = 0` und
/// wird nie übersprungen; ein Pixel sucht ab `m ≥ 1` mit `(m − 1) mod len == 0`). Ein unvollständiger
/// Rest am Ende einer Ebene entfällt. Ebenen unterhalb `min_level` werden nicht gespeichert (K5: Ebene 3).
/// Die Sprünge reichen höchstens bis zum Endindex der Referenz (`len` mit Periode, sonst `len − 1`),
/// danach greift das Rebasing.
#[derive(Clone, Debug, Default)]
pub struct BlaTable {
    pub min_level: u32,
    pub levels: Vec<Vec<BlaEntry>>,
    /// ε als Zweierlogarithmus (z. B. -24 für f32-Mantisse, -40 für f64; ADR 002 / K5).
    pub epsilon_log2: i32,
    /// Größter `|dc|` (Bildradius), für den die Radien berechnet wurden.
    pub dc_max: Fexp,
}

/// Statistik der Iterationszahlen eines Bildes (für Färbung, Auto-Iterationen und Entdecken).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IterStats {
    /// Kleinste/größte ganze Iterationszahl entkommener (bzw. konvergierter) Pixel.
    pub min_n: u32,
    pub max_n: u32,
    /// Mittelwert von `n + frac` über entkommene/konvergierte Pixel.
    pub mean: f64,
    /// Anteil der Innen-Pixel (`INTERIOR`) in `[0, 1]`.
    pub interior_fraction: f32,
    /// Zahl der berücksichtigten Pixel.
    pub count: u64,
}

impl IterStats {
    /// Berechnet die Statistik aus einem Rohbild.
    pub fn from_raw(img: &RawImage) -> IterStats {
        let mut s = IterStats { min_n: u32::MAX, max_n: 0, mean: 0.0, interior_fraction: 0.0, count: 0 };
        let mut sum = 0.0f64;
        let mut interior = 0u64;
        for p in &img.pixels {
            if p.flags & flags::INTERIOR != 0 {
                interior += 1;
            } else if p.flags & (flags::ESCAPED | flags::CONVERGED) != 0 {
                s.min_n = s.min_n.min(p.n);
                s.max_n = s.max_n.max(p.n);
                sum += p.n as f64 + p.frac as f64;
                s.count += 1;
            }
        }
        if s.count == 0 {
            s.min_n = 0;
        } else {
            s.mean = sum / s.count as f64;
        }
        let total = img.pixels.len().max(1) as f32;
        s.interior_fraction = interior as f32 / total;
        s
    }
}
