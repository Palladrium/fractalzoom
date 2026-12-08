//! Vielfalt-Galerie (Entdecken Welle 2, Paket P5-3): **MAP-Elites** über die Merkmale aus P7.
//!
//! Entwurf: `docs/entwurf/v2-funktionen.md` §6 (Algorithmus, Archiv, Budget, Galerie) und
//! `docs/entwurf/entdecken-v2.md` §3.9–3.10 (Merkmale, Güte, Mutationen = Navigationswerkzeuge).
//!
//! - **Archiv:** Zellen über vier Merkmale – Strukturtyp (5), Drehsymmetrie (6 Ordnungen), Box-Dimension
//!   (4 Klassen 1,2 … 1,8), Tiefe (4 Klassen). Jede Zelle hält die beste Stelle („Elite“).
//! - **Ablauf:** Startbild bewerten; dann wiederholt eine besetzte Zelle zufällig wählen, ihre Elite
//!   mit einem Navigationswerkzeug verändern, in 240p rechnen (Engine-Bildauftrag, Priorität
//!   `Thumbnail`), bewerten ([`super::metrics`]) und einsortieren. Je Runde [`BATCH`] Kinder parallel.
//! - **Archiv-Tiefe in Dekaden** ([`Cell::band`]): Die Galerie zeigt vier Tiefenspalten, das Archiv hält
//!   aber je Dekade eine Stelle („Trittsteine“ in die Tiefe), höchstens [`MAX_ELITES`].
//! - **Mutationen** ([`Mutation`]): Hinein (Kachel nach Punktzahl), Zur Insel (Innenfläche bzw.
//!   Verzweigung dreier Einzugsgebiete, alle Formeln), Minibrot, Julia-Form, Formstufe k,
//!   Spirale, Morph-Schritt (Mandelbrot/Multibrot, über `fz_engine::find_target_detached`),
//!   Seitwärts, Heraus. Zufällige Koordinaten fänden in der Tiefe fast nur Rauschen oder Leere.
//! - **Budget:** Standard 60 s oder 150 Bewertungen (einstellbar), abbrechbar; Bewertungen mit einer
//!   Referenzschätzung über 2 s und Orte tiefer als Start + [`MAX_DEPTH_DEC`] Dekaden entfallen.
//!
//! **Abweichung vom Entwurf (Entscheidung Welle 2):** Die Tiefenklassen sind **relativ zum Start**
//! (bis ×10³, ×10³–10¹⁰, ×10¹⁰–10²⁵, darüber) statt absolut (10⁰–10¹⁰ …). Ein Lauf beginnt an der
//! Ansicht und reicht höchstens [`MAX_DEPTH_DEC`] Dekaden tiefer; mit absoluten Klassen bliebe meist
//! nur eine Spalte besetzt (Abnahme „≥ 50 % der 20 Felder“ wäre unerreichbar). Die Galerie zeigt
//! die Spalten trotzdem mit absoluten Zoomwerten.
//!
//! Der Lauf ist ein eigener Thread mit einem [`fz_engine::JobSubmitter`]; die Oberfläche liest das
//! Archiv unter einer Sperre ([`GalleryRun::archive`]). Ohne Fenster: [`run_cli`]
//! (`fractalzoom --vielfalt …`, Werkzeug zum Finden von Orten).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fz_color::Coloring;
use fz_color::presets::SplitMix;
use fz_core::navigate::TargetKind;
use fz_core::types::flags;
use fz_core::{Location, RawImage};
use fz_engine::{
    ImageFormat, ImageJob, ImageJobOptions, JobEvent, JobPriority, JobSubmitter, MinibrotTarget, NavEvent, TargetRequest,
};
use fz_i18n::{n_, tr, trf};

use super::metrics::{self, ImageMetrics};

/// Größe der Bewertungsbilder (240p wie in P7).
pub const EVAL_SIZE: (u32, u32) = (426, 240);
/// Kinder je Runde (Mutationen und Bildaufträge laufen parallel).
pub const BATCH: usize = 4;
/// Höchstens so viele Dekaden tiefer als der Start (Entwurf: 40; hier 60, weil Minibrot-Ketten in
/// 60 s gut 50 Dekaden schaffen und die tiefe Spalte sonst leer bliebe).
pub const MAX_DEPTH_DEC: f64 = 60.0;
/// Bewertungen mit einer längeren Referenzschätzung (Sekunden) werden übersprungen.
pub const MAX_REF_SECONDS: f64 = 2.0;
/// Ab diesem Symmetriewert zählt eine Drehsymmetrie (wie „Was ist hier?“).
pub const SYM_MIN: f32 = 0.45;
/// Grenzen der Tiefenklassen relativ zum Start (Dekaden).
pub const DEPTH_BOUNDS_DEC: [f64; 3] = [3.0, 10.0, 25.0];
/// Drehsymmetrie-Ordnungen der Symmetrie-Achse (1 = keine).
pub const SYMMETRIES: [u32; 6] = [1, 2, 3, 4, 6, 8];
/// Grenzen der Dimensionsklassen (1,2 … 1,8 in vier Klassen).
pub const DIM_BOUNDS: [f32; 3] = [1.35, 1.5, 1.65];

/// Strukturtyp (Zeile der Galerie).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Structure {
    Minibrot,
    Spiral,
    JuliaForm,
    Filament,
    Basin,
}

impl Structure {
    pub const ALL: [Structure; 5] =
        [Structure::Minibrot, Structure::Spiral, Structure::JuliaForm, Structure::Filament, Structure::Basin];

    /// Deutscher Name (auch in `galerie.json`); in der Oberfläche mit `tr(..)` übersetzt.
    pub fn name_de(self) -> &'static str {
        match self {
            Structure::Minibrot => n_("Minibrot"),
            Structure::Spiral => n_("Spirale"),
            Structure::JuliaForm => n_("Julia-Form"),
            Structure::Filament => n_("Fäden"),
            Structure::Basin => n_("Beckengrenze"),
        }
    }

    /// Erklärung für Laien (Tooltip, in der Sprache der Oberfläche).
    pub fn tip(self) -> &'static str {
        match self {
            Structure::Minibrot => tr("Stellen mit einer kleinen Kopie der ganzen Form (Insel)"),
            Structure::Spiral => tr("Stellen um ein Spiralzentrum: Das Bild dreht sich beim Zoomen endlos"),
            Structure::JuliaForm => tr("Symmetrische Formen um eine Mitte (verdoppelte Formen, Julia-Formen)"),
            Structure::Filament => tr("Feine Fäden, Verzweigungen und Ränder"),
            Structure::Basin => tr("Grenzen zwischen Einzugsgebieten (Newton-Fraktale und Verwandte)"),
        }
    }

    pub fn index(self) -> usize {
        Structure::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// Zelle des Archivs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub structure: Structure,
    /// Index in [`SYMMETRIES`].
    pub symmetry: u8,
    /// Dimensionsklasse 0 … 3.
    pub dimension: u8,
    /// Tiefenklasse 0 … 3 (relativ zum Start; Spalte der Galerie).
    pub depth: u8,
    /// Feinere Tiefe für das Archiv: ganze Dekaden relativ zum Start (0 … 63). Die Galerie zeigt je
    /// Spalte die beste Stelle; die feinen Stufen halten aber „Trittsteine“ in die Tiefe fest. Mit nur
    /// vier Tiefenklassen wurden fast alle Kinder als schlechter als die Elite ihrer Zelle verworfen
    /// (gemessen bei Tricorn: 246 von 270 Abweisungen), und kein Lauf kam tiefer als ×10³.
    pub band: u8,
}

/// Höchstzahl der Stellen im Archiv (Speicher: je Stelle ≈ 0,5 MB). Darüber fällt die schwächste
/// Stelle, die nicht die beste ihres Galerie-Felds ist.
pub const MAX_ELITES: usize = 160;
/// Größe der gespeicherten Farbbilder und Rohdaten (halbe Bewertungsgröße).
pub const THUMB_SIZE: (u32, u32) = (EVAL_SIZE.0 / 2, EVAL_SIZE.1 / 2);

/// Feine Tiefenstufe (ganze Dekaden relativ zum Start, 0 … 63).
pub fn depth_band(zoom_log10: f64, start_log10: f64) -> u8 {
    (zoom_log10 - start_log10).floor().clamp(0.0, 63.0) as u8
}

/// Symmetrieklasse (Index in [`SYMMETRIES`]) aus (Ordnung, Wert) von `metrics::best_symmetry`.
pub fn symmetry_class(sym: (u32, f32)) -> u8 {
    if sym.1 < SYM_MIN {
        return 0;
    }
    match sym.0 {
        2 => 1,
        3 => 2,
        4 | 5 => 3,
        6 => 4,
        7 | 8 => 5,
        _ => 0,
    }
}

/// Dimensionsklasse 0 … 3 (ohne Kanten: 0).
pub fn dimension_class(d: Option<f32>) -> u8 {
    match d {
        Some(d) if d >= DIM_BOUNDS[2] => 3,
        Some(d) if d >= DIM_BOUNDS[1] => 2,
        Some(d) if d >= DIM_BOUNDS[0] => 1,
        _ => 0,
    }
}

/// Tiefenklasse 0 … 3 aus dem Zoom relativ zum Start (Dekaden).
pub fn depth_class(zoom_log10: f64, start_log10: f64) -> u8 {
    let d = zoom_log10 - start_log10;
    DEPTH_BOUNDS_DEC.iter().filter(|b| d >= **b).count() as u8
}

/// Name einer Dimensionsklasse (Filter, in der Sprache der Oberfläche).
pub fn dimension_name(c: u8) -> &'static str {
    match c {
        0 => tr("ruhig"),
        1 => tr("ausgewogen"),
        2 => tr("reich"),
        _ => tr("sehr fein"),
    }
}

/// Navigationswerkzeug, das eine Stelle erzeugt hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutation {
    Start,
    /// Hinein: Kachel nach Punktzahl, Zoom × 2^U(1, 3,5).
    Zoom,
    /// Minibrot nahe einer guten Kachel, Zoom auf dessen Größe × U(0,2; 3).
    Minibrot,
    /// Julia-Form des Minibrots nahe einer guten Kachel.
    Julia,
    /// Formstufe k (2^k-fach) zum Minibrot nahe einer guten Kachel.
    Shape(u32),
    /// Spiralzentrum nahe einer guten Kachel, etwas tiefer.
    Spiral,
    /// Morph-Schritt: Formstufe 1 zu einem Minibrot in einem Arm nahe der Mitte.
    Morph,
    /// Seitwärts um 0,2–0,6 Bildbreiten.
    Side,
    /// Heraus: Zoom ÷ 2^U(1, 3).
    Out,
    /// Welle 2, ohne Newton (alle Fluchtzeit- und Konvergenzformeln): zu einer Innenfläche im Bild
    /// (Mini-Kopie, füllt danach etwa 30 % der Bildhöhe) bzw. zu einer Stelle, an der drei
    /// Einzugsgebiete zusammenstoßen; gibt es beides nicht, wie „Hinein“.
    Island,
}

impl Mutation {
    /// Deutscher Name (Weg in `galerie.json`); Oberfläche: [`Mutation::display_name`].
    pub fn name_de(self) -> String {
        match self {
            Mutation::Start => n_("Start").into(),
            Mutation::Zoom => n_("Hinein").into(),
            Mutation::Minibrot => n_("Minibrot").into(),
            Mutation::Julia => n_("Julia-Form").into(),
            Mutation::Shape(k) => format!("Form {}-fach", 1u32 << k.min(8)),
            Mutation::Spiral => n_("Spirale").into(),
            Mutation::Morph => n_("Morph").into(),
            Mutation::Side => n_("Seitwärts").into(),
            Mutation::Out => n_("Heraus").into(),
            Mutation::Island => n_("Zur Insel").into(),
        }
    }

    /// Name in der Sprache der Oberfläche (Weg in der Galerie).
    pub fn display_name(self) -> String {
        match self {
            Mutation::Shape(k) => trf!("Form {}-fach", 1u32 << k.min(8)),
            m => tr(&m.name_de()).to_string(),
        }
    }

    /// Strukturtyp, den die Mutation selbst erzeugt (sonst aus dem Bild).
    fn structure(self) -> Option<Structure> {
        match self {
            Mutation::Minibrot => Some(Structure::Minibrot),
            Mutation::Spiral => Some(Structure::Spiral),
            Mutation::Julia | Mutation::Shape(_) | Mutation::Morph => Some(Structure::JuliaForm),
            _ => None,
        }
    }
}

/// Wahl der Mutation: Anteile wie im Entwurf (Stufe 1 + Stufe 2). Ohne Struktur-Werkzeuge (andere
/// Formeln, Julia-Modus) nur Hinein, Seitwärts, Heraus.
pub fn choose_mutation(rng: &mut SplitMix, structural: bool) -> Mutation {
    let u = rng.next_f32();
    if structural {
        match u {
            u if u < 0.28 => Mutation::Zoom,
            u if u < 0.48 => Mutation::Minibrot,
            u if u < 0.58 => Mutation::Julia,
            u if u < 0.68 => Mutation::Shape(if rng.next_f32() < 0.6 { 1 } else { 2 }),
            u if u < 0.77 => Mutation::Spiral,
            u if u < 0.82 => Mutation::Morph,
            u if u < 0.93 => Mutation::Side,
            _ => Mutation::Out,
        }
    } else {
        // Welle 2: „Zur Insel“ (Innenflächen) bzw. „Zur Verzweigung“ (drei Einzugsgebiete) ersetzen
        // den Newton bei Formeln ohne Strukturwerkzeuge; fehlt beides im Bild, gilt „Hinein“
        match u {
            u if u < 0.42 => Mutation::Zoom,
            u if u < 0.72 => Mutation::Island,
            u if u < 0.88 => Mutation::Side,
            _ => Mutation::Out,
        }
    }
}

/// Zusammenhängende Innenflächen („Inseln“: Minibrots, Mini-Schiffe …) im Bild: Schwerpunkt (x, y in
/// Pixeln), Ausdehnung (größere Seite des umschließenden Rechtecks) und Pixelzahl. Flächen über
/// 15 % des Bildes zählen nicht (Hauptkörper).
pub fn islands(raw: &RawImage) -> Vec<(f64, f64, f64, usize)> {
    let (w, h) = (raw.width as usize, raw.height as usize);
    let inside = |i: usize| raw.pixels[i].flags & (flags::ESCAPED | flags::CONVERGED) == 0 && raw.pixels[i].flags & flags::PENDING == 0;
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if seen[start] || !inside(start) {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut n, mut sx, mut sy) = (0usize, 0f64, 0f64);
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            n += 1;
            sx += x as f64;
            sy += y as f64;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            let mut push = |j: usize| {
                if !seen[j] && inside(j) {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < w {
                push(i + 1);
            }
            if y > 0 {
                push(i - w);
            }
            if y + 1 < h {
                push(i + w);
            }
        }
        if n * 100 <= 15 * w * h {
            let ext = ((x1 - x0 + 1).max(y1 - y0 + 1)) as f64;
            out.push((sx / n as f64 + 0.5, sy / n as f64 + 0.5, ext, n));
        }
    }
    out
}

/// Stellen, an denen mindestens drei verschiedene Einzugsgebiete aneinanderstoßen (Newton und
/// Verwandte): je 8 × 8-Feld höchstens eine.
pub fn junctions(raw: &RawImage) -> Vec<(f64, f64)> {
    let (w, h) = (raw.width as usize, raw.height as usize);
    let root = |x: usize, y: usize| -> Option<u32> {
        let p = &raw.pixels[y * w + x];
        (p.flags & flags::CONVERGED != 0).then(|| flags::root_index(p.flags))
    };
    let mut out = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            if taken.contains(&(x / 8, y / 8)) {
                continue;
            }
            let mut rs: Vec<u32> = Vec::with_capacity(9);
            for dy in 0..3 {
                for dx in 0..3 {
                    if let Some(r) = root(x + dx - 1, y + dy - 1)
                        && !rs.contains(&r)
                    {
                        rs.push(r);
                    }
                }
            }
            if rs.len() >= 3 {
                taken.insert((x / 8, y / 8));
                out.push((x as f64 + 0.5, y as f64 + 0.5));
            }
        }
    }
    out
}

/// Eine Stelle im Archiv.
#[derive(Clone)]
pub struct Elite {
    pub id: u64,
    pub loc: Location,
    pub cell: Cell,
    pub metrics: ImageMetrics,
    /// Gesamtwert (Güte) mit Abzügen.
    pub score: f32,
    /// Weg vom Start (Namen der Mutationen).
    pub path: Vec<Mutation>,
    /// Rohdaten in halber Größe (Mutationen, Umfärben).
    pub raw: Arc<RawImage>,
    /// Farbbild in [`THUMB_SIZE`] mit der Färbung des Laufs.
    pub rgba: Arc<Vec<u8>>,
    /// Sekunden seit Laufbeginn.
    pub found_s: f32,
}

impl Elite {
    /// Weg als Text („Start → Hinein → Minibrot“, gekürzt), deutsch (`galerie.json`).
    pub fn path_text(&self) -> String {
        join_path(self.path.iter().map(|m| m.name_de()).collect())
    }

    /// Weg als Text in der Sprache der Oberfläche (Galerie).
    pub fn path_label(&self) -> String {
        join_path(self.path.iter().map(|m| m.display_name()).collect())
    }
}

/// Namen eines Wegs mit Pfeilen verbinden, lange Wege gekürzt.
fn join_path(names: Vec<String>) -> String {
    if names.len() <= 6 {
        names.join(" → ")
    } else {
        format!("{} → … → {}", names[..2].join(" → "), names[names.len() - 3..].join(" → "))
    }
}

/// Ergebnis des Einsortierens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insert {
    Added,
    Replaced,
    Rejected,
}

/// Das Archiv: je Zelle die beste Stelle.
#[derive(Clone, Default)]
pub struct Archive {
    pub cells: HashMap<Cell, Elite>,
    /// Startort (Zoom für die Tiefenklassen).
    pub start: Option<Location>,
    pub evaluations: u32,
    /// Zählt bei jeder Änderung hoch (Oberfläche: neu zeichnen).
    pub version: u64,
    next_id: u64,
}

impl Archive {
    pub fn new(start: Location) -> Archive {
        Archive { start: Some(start), ..Default::default() }
    }

    pub fn start_zoom_log10(&self) -> f64 {
        self.start.as_ref().map(|l| l.zoom_log10()).unwrap_or(0.0)
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Zeigt `loc` dasselbe Bild wie eine Elite (Zoom ±1, Mitte näher als 0,3 halbe Bildhöhen)?
    pub fn duplicate_of(&self, loc: &Location) -> Option<Cell> {
        self.cells.iter().find(|(_, e)| same_picture(&e.loc, loc)).map(|(c, _)| *c)
    }

    /// Einsortieren: leere Zelle → neu; bessere Güte → ersetzt. Ein Bild, das eine Elite einer
    /// anderen Zelle schon zeigt, wird abgewiesen (keine zwei Eliten mit gleichem Bild).
    pub fn insert(&mut self, e: Elite) -> Insert {
        if let Some(c) = self.duplicate_of(&e.loc)
            && c != e.cell
        {
            return Insert::Rejected;
        }
        let res = match self.cells.get(&e.cell) {
            None => Insert::Added,
            Some(old) if e.score > old.score => Insert::Replaced,
            Some(_) => Insert::Rejected,
        };
        if res != Insert::Rejected {
            self.cells.insert(e.cell, e);
            self.version += 1;
            self.evict();
        }
        res
    }

    /// Über [`MAX_ELITES`]: die schwächste Stelle entfernen, die nicht die beste ihres Galerie-Felds
    /// (Art × Tiefenklasse) ist.
    fn evict(&mut self) {
        while self.cells.len() > MAX_ELITES {
            let best_of_field = |e: &Elite| {
                !self.cells.values().any(|o| {
                    o.cell.structure == e.cell.structure && o.cell.depth == e.cell.depth && o.score > e.score
                })
            };
            let victim = self
                .cells
                .iter()
                .filter(|(_, e)| !best_of_field(e))
                .min_by(|a, b| a.1.score.total_cmp(&b.1.score))
                .map(|(c, _)| *c);
            match victim {
                Some(c) => {
                    self.cells.remove(&c);
                }
                None => break,
            }
        }
    }

    /// Projektion Strukturtyp × Tiefe (5 × 4): je Feld die beste Elite über die übrigen Achsen,
    /// gefiltert nach Symmetrie- und Dimensionsklasse.
    pub fn projection(&self, sym: Option<u8>, dim: Option<u8>) -> Vec<Vec<Option<&Elite>>> {
        let mut grid: Vec<Vec<Option<&Elite>>> = vec![vec![None; 4]; Structure::ALL.len()];
        for e in self.cells.values() {
            if sym.is_some_and(|s| s != e.cell.symmetry) || dim.is_some_and(|d| d != e.cell.dimension) {
                continue;
            }
            let slot = &mut grid[e.cell.structure.index()][e.cell.depth.min(3) as usize];
            if slot.is_none_or(|o| e.score > o.score) {
                *slot = Some(e);
            }
        }
        grid
    }

    /// Alle Eliten eines Projektionsfelds (Varianten über Symmetrie und Dimension), beste zuerst.
    pub fn variants(&self, s: Structure, depth: u8) -> Vec<&Elite> {
        let mut v: Vec<&Elite> = self.cells.values().filter(|e| e.cell.structure == s && e.cell.depth == depth).collect();
        v.sort_by(|a, b| b.score.total_cmp(&a.score));
        v
    }

    /// Gefüllte Felder der Projektion (ohne Filter).
    pub fn filled_fields(&self) -> usize {
        self.projection(None, None).iter().flatten().filter(|e| e.is_some()).count()
    }

    /// Alle Eliten, beste zuerst.
    pub fn sorted(&self) -> Vec<&Elite> {
        let mut v: Vec<&Elite> = self.cells.values().collect();
        v.sort_by(|a, b| b.score.total_cmp(&a.score));
        v
    }
}

/// Zeigen zwei Orte praktisch dasselbe Bild?
pub fn same_picture(a: &Location, b: &Location) -> bool {
    if !crate::view::same_content(a, b) || (a.zoom_log2 - b.zoom_log2).abs() >= 1.0 {
        return false;
    }
    let d = crate::view::center_delta(a, b).log2_abs();
    let half_h = fz_core::navigate::half_height_log2(a.zoom_log2.min(b.zoom_log2));
    d < half_h + (0.3f64).log2()
}

// ------------------------------------------------------------------------------------------------
// Lauf

/// Budget eines Laufs (in der Galerie einstellbar).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Budget {
    pub seconds: f64,
    pub evaluations: u32,
}

impl Default for Budget {
    fn default() -> Self {
        Budget { seconds: 60.0, evaluations: 150 }
    }
}

/// Einstellungen eines Laufs.
#[derive(Clone, Debug)]
pub struct RunConfig {
    pub start: Location,
    pub coloring: Coloring,
    pub budget: Budget,
    pub seed: u64,
    /// Eltern bevorzugt unter den tiefsten Stellen wählen (Ortssuche ohne Fenster: tiefe Orte).
    pub prefer_deep: bool,
}

/// Stand eines Laufs (Oberfläche, Aufgaben-Kasten).
#[derive(Clone, Debug, Default)]
pub struct RunStatus {
    /// Bewertungen dieses Laufs.
    pub evaluations: u32,
    pub elapsed_s: f64,
    pub budget: Budget,
    /// Phase (deutscher Schlüssel; die Oberfläche übersetzt in `GalleryState::status`).
    pub phase: String,
    pub done: bool,
    /// Warum der Lauf endete (Budget, abgebrochen, nichts zu verändern; deutscher Schlüssel wie `phase`).
    pub end_reason: String,
    /// Verworfene Kinder (leer, Rauschen, zu teuer, Doppel).
    pub rejected: u32,
    /// Gründe: [Mutation nicht möglich (kein Ziel, zu tief, zu teuer), Bild fehlt, leer oder Rauschen,
    /// Doppel oder schlechter als die Elite der Zelle].
    pub reasons: [u32; 4],
}

impl RunStatus {
    /// Fortschritt 0 … 1 (das knappere Budget zählt).
    pub fn fraction(&self) -> f32 {
        let a = self.evaluations as f64 / self.budget.evaluations.max(1) as f64;
        let b = self.elapsed_s / self.budget.seconds.max(1.0);
        a.max(b).clamp(0.0, 1.0) as f32
    }
}

/// Ein laufender (oder fertiger) Lauf. Verwerfen bricht ab.
pub struct GalleryRun {
    pub archive: Arc<Mutex<Archive>>,
    pub status: Arc<Mutex<RunStatus>>,
    cancel: Arc<AtomicBool>,
}

impl GalleryRun {
    /// Startet einen Lauf; `archive` = vorhandenes Archiv zum Weitersuchen (sonst neu am Start).
    pub fn start(cfg: RunConfig, sub: JobSubmitter, archive: Option<Archive>) -> GalleryRun {
        let archive = Arc::new(Mutex::new(archive.unwrap_or_else(|| Archive::new(cfg.start.clone()))));
        let status = Arc::new(Mutex::new(RunStatus { budget: cfg.budget, phase: n_("Start").into(), ..Default::default() }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (a, s, c) = (archive.clone(), status.clone(), cancel.clone());
        let spawned = std::thread::Builder::new().name("fz-vielfalt".into()).spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&cfg, &sub, &a, &s, &c)));
            let mut st = s.lock().unwrap_or_else(|e| e.into_inner());
            if res.is_err() {
                st.end_reason = n_("interner Fehler").into();
            }
            st.done = true;
        });
        if let Err(e) = spawned {
            log::error!("Vielfalt-Galerie: Thread nicht gestartet: {e}");
            status.lock().unwrap_or_else(|e| e.into_inner()).done = true;
        }
        GalleryRun { archive, status, cancel }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        !self.status.lock().map(|s| s.done).unwrap_or(true)
    }

    pub fn status(&self) -> RunStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for GalleryRun {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Ein Kind vor der Bewertung.
struct Child {
    loc: Location,
    mutation: Mutation,
    path: Vec<Mutation>,
}

fn set_phase(status: &Mutex<RunStatus>, s: &str) {
    if let Ok(mut st) = status.lock() {
        st.phase = s.to_string();
    }
}

fn run(cfg: &RunConfig, sub: &JobSubmitter, archive: &Mutex<Archive>, status: &Mutex<RunStatus>, cancel: &AtomicBool) {
    let t0 = Instant::now();
    let mut rng = SplitMix::new(cfg.seed ^ 0x5EED_0F7A_11E0);
    let structural = super::structure_availability(&cfg.start).0;
    let start_log10 = archive.lock().map(|a| a.start_zoom_log10()).unwrap_or(0.0);
    let over = |st: &RunStatus| st.evaluations >= cfg.budget.evaluations || t0.elapsed().as_secs_f64() >= cfg.budget.seconds;
    let deadline = t0 + Duration::from_secs_f64(cfg.budget.seconds.max(1.0));
    // Startbild (nur bei leerem Archiv)
    if archive.lock().map(|a| a.is_empty()).unwrap_or(true) {
        set_phase(status, n_("Startbild bewerten"));
        let kids = vec![Child { loc: cfg.start.clone(), mutation: Mutation::Start, path: vec![Mutation::Start] }];
        evaluate_batch(kids, cfg, sub, archive, status, cancel, deadline, start_log10, t0);
    }
    let mut empty_rounds = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            finish(status, n_("abgebrochen"), t0);
            return;
        }
        if status.lock().map(|s| over(&s)).unwrap_or(true) {
            finish(status, n_("Budget erreicht"), t0);
            return;
        }
        // Eltern: zufällige besetzte Zellen
        let parents: Vec<Elite> = {
            let a = archive.lock().unwrap_or_else(|e| e.into_inner());
            let mut all: Vec<&Elite> = a.cells.values().collect();
            // feste Reihenfolge (die HashMap ordnet zufällig): gleicher Samen, gleiche Wahl
            all.sort_by_key(|e| e.id);
            let mut deep: Vec<&Elite> = all.clone();
            deep.sort_by(|x, y| y.loc.zoom_log2.total_cmp(&x.loc.zoom_log2));
            deep.truncate(4);
            if all.is_empty() {
                Vec::new()
            } else {
                (0..BATCH)
                    .map(|_| {
                        if cfg.prefer_deep && rng.next_f32() < 0.6 {
                            deep[(rng.next_u64() % deep.len() as u64) as usize].clone()
                        } else {
                            all[(rng.next_u64() % all.len() as u64) as usize].clone()
                        }
                    })
                    .collect()
            }
        };
        if parents.is_empty() {
            finish(status, n_("Hier gibt es nichts zu verändern (das Startbild ist leer oder nur Rauschen)"), t0);
            return;
        }
        set_phase(status, n_("Stellen verändern"));
        let jobs: Vec<(Elite, Mutation, u64)> =
            parents.into_iter().map(|p| (p, choose_mutation(&mut rng, structural), rng.next_u64())).collect();
        let kids: Vec<Child> = std::thread::scope(|s| {
            let hs: Vec<_> = jobs
                .iter()
                .map(|(p, m, seed)| s.spawn(move || mutate(p, *m, *seed, start_log10, cancel, deadline)))
                .collect();
            hs.into_iter().filter_map(|h| h.join().ok().flatten()).collect()
        });
        let n_kids = kids.len();
        if let Ok(mut st) = status.lock() {
            st.rejected += (BATCH - n_kids) as u32;
            st.reasons[0] += (BATCH - n_kids) as u32;
        }
        if n_kids == 0 {
            empty_rounds += 1;
            if empty_rounds > 40 {
                finish(status, n_("Keine neuen Stellen mehr gefunden"), t0);
                return;
            }
            continue;
        }
        empty_rounds = 0;
        set_phase(status, n_("Bilder rechnen und bewerten"));
        evaluate_batch(kids, cfg, sub, archive, status, cancel, deadline, start_log10, t0);
    }
}

fn finish(status: &Mutex<RunStatus>, reason: &str, t0: Instant) {
    if let Ok(mut st) = status.lock() {
        st.end_reason = reason.to_string();
        st.elapsed_s = t0.elapsed().as_secs_f64();
        st.phase = n_("fertig").into();
    }
}

/// Bildauftrag für eine Bewertung (nur Rohdaten).
pub fn eval_job(loc: &Location, coloring: &Coloring) -> ImageJob {
    let mut l = loc.clone();
    l.ensure_precision(EVAL_SIZE.1);
    ImageJob {
        location: l,
        coloring: coloring.clone(),
        width: EVAL_SIZE.0,
        height: EVAL_SIZE.1,
        supersample: 1,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Thumbnail,
        want_raw: true,
    }
}

/// Wartet auf einen Bildauftrag (bis `deadline`; danach Abbruch).
pub fn wait_raw(h: &fz_engine::JobHandle, deadline: Instant, cancel: &AtomicBool) -> Option<RawImage> {
    loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() > deadline {
            h.cancel();
            return None;
        }
        match h.events.recv_timeout(Duration::from_millis(20)) {
            Ok(JobEvent::Finished(r)) => return r.raw,
            Ok(JobEvent::Failed(e)) => {
                log::info!("Vielfalt-Galerie: Bild fehlgeschlagen: {e}");
                return None;
            }
            Ok(JobEvent::Cancelled) => return None,
            Ok(JobEvent::Progress(_)) | Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_batch(
    kids: Vec<Child>,
    cfg: &RunConfig,
    sub: &JobSubmitter,
    archive: &Mutex<Archive>,
    status: &Mutex<RunStatus>,
    cancel: &AtomicBool,
    deadline: Instant,
    start_log10: f64,
    t0: Instant,
) {
    let handles: Vec<_> = kids
        .iter()
        .map(|k| sub.submit_image_ext(eval_job(&k.loc, &cfg.coloring), ImageJobOptions { raw_only: true, ..Default::default() }))
        .collect();
    // Etwas Nachlauf über das Budget hinaus: ein angefangenes Bild wird noch fertig (≤ 8 s)
    let wait_until = deadline.max(Instant::now()) + Duration::from_secs(8);
    let raws: Vec<Option<RawImage>> = handles.iter().map(|h| wait_raw(h, wait_until, cancel)).collect();
    let got: Vec<bool> = raws.iter().map(|r| r.is_some()).collect();
    let evaluated: Vec<Option<Elite>> = std::thread::scope(|s| {
        let hs: Vec<_> = kids
            .iter()
            .zip(raws)
            .map(|(k, r)| s.spawn(move || r.and_then(|raw| evaluate(k, raw, &cfg.coloring, start_log10))))
            .collect();
        hs.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    let mut a = archive.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = status.lock().unwrap_or_else(|e| e.into_inner());
    for (e, ok) in evaluated.into_iter().zip(got) {
        st.evaluations += 1;
        a.evaluations += 1;
        match e {
            Some(mut e) => {
                e.id = a.next_id();
                e.found_s = t0.elapsed().as_secs_f32();
                if a.insert(e) == Insert::Rejected {
                    st.rejected += 1;
                    st.reasons[3] += 1;
                }
            }
            None => {
                st.rejected += 1;
                st.reasons[if ok { 2 } else { 1 }] += 1;
            }
        }
    }
    st.elapsed_s = t0.elapsed().as_secs_f64();
}

/// Anteil der Pixel mit einer Markierung.
fn fraction_with(raw: &RawImage, flag: u32) -> f32 {
    if raw.pixels.is_empty() {
        return 0.0;
    }
    raw.pixels.iter().filter(|p| p.flags & flag != 0).count() as f32 / raw.pixels.len() as f32
}

/// Strukturtyp eines bewerteten Bildes: aus der Mutation, sonst aus dem Bild.
pub fn classify(m: Mutation, im: &ImageMetrics, converged: f32) -> Structure {
    if converged > 0.3 {
        return Structure::Basin;
    }
    if let Some(s) = m.structure() {
        return s;
    }
    if im.symmetry.1 >= 0.55 && im.symmetry.0 >= 2 {
        Structure::JuliaForm
    } else if im.interior > 0.01 && im.interior < 0.6 {
        Structure::Minibrot
    } else {
        Structure::Filament
    }
}

/// Bewertung eines gerechneten Kindes (`None` = leer, Rauschen oder unbrauchbar).
fn evaluate(k: &Child, raw: RawImage, coloring: &Coloring, start_log10: f64) -> Option<Elite> {
    if raw.width < 16 || raw.height < 16 {
        return None;
    }
    let structural = k.mutation.structure().is_some();
    let m = metrics::image_metrics(&raw, if structural { 1.0 } else { 0.0 });
    let approx = fraction_with(&raw, flags::APPROX);
    let converged = fraction_with(&raw, flags::CONVERGED);
    let mut score = m.score;
    if approx > 0.01 {
        score *= 0.5;
    }
    // Das Startbild zählt immer (als Ausgangspunkt), solange nicht alles innen ist; sonst endete ein
    // Lauf an einer gestreckten oder verrauschten Ansicht sofort (gemessen: Burning Ship bei 10¹⁰)
    let seed = k.mutation == Mutation::Start;
    if !seed && (m.interior > 0.97 || score < 0.05) {
        return None;
    }
    if seed && m.interior > 0.999 {
        return None;
    }
    // Rauschen (Dimension nahe 2) ist keine schöne Stelle
    if !seed && m.dimension.is_some_and(|d| d > 1.95) {
        return None;
    }
    let structure = classify(k.mutation, &m, converged);
    let cell = Cell {
        structure,
        symmetry: symmetry_class(m.symmetry),
        dimension: dimension_class(m.dimension),
        depth: depth_class(k.loc.zoom_log10(), start_log10),
        band: depth_band(k.loc.zoom_log10(), start_log10),
    };
    // Farbbild in voller Größe färben, in halber Größe aufbewahren (Speicher)
    let rgba = if raw.width == EVAL_SIZE.0 && raw.height == EVAL_SIZE.1 {
        fz_color::downsample_rgba8(&fz_color::colorize(&raw, coloring), EVAL_SIZE.0, EVAL_SIZE.1, 2)
    } else {
        Vec::new()
    };
    let small = super::downsample_raw(&raw, raw.width / 2).into_owned();
    Some(Elite {
        id: 0,
        loc: k.loc.clone(),
        cell,
        metrics: m,
        score,
        path: k.path.clone(),
        raw: Arc::new(small),
        rgba: Arc::new(rgba),
        found_s: 0.0,
    })
}

/// Bildpunkt (in Pixeln von `raw`) einer guten Kachel: Kachel nach Punktzahl² gewichtet, Lage in der
/// Kachel zufällig. `near_center`: nur Kacheln im inneren Ring (0,15 … 0,45 der halben Höhe).
pub fn pick_point(raw: &RawImage, rng: &mut SplitMix, near_center: bool) -> Option<(f64, f64)> {
    let (nx, ny) = (super::TILES_X, super::TILES_Y);
    let scores = super::tile_scores(raw);
    let (w, h) = (raw.width as f64, raw.height as f64);
    let weights: Vec<f64> = scores
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let (tx, ty) = ((i % nx) as f64 + 0.5, (i / nx) as f64 + 0.5);
            let (dx, dy) = ((tx / nx as f64 - 0.5) * w / (h / 2.0), (ty / ny as f64 - 0.5) * 2.0);
            let r = (dx * dx + dy * dy).sqrt();
            let ok = !near_center || (0.12..0.55).contains(&r);
            if ok { (s as f64).powi(2) } else { 0.0 }
        })
        .collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut u = rng.next_f32() as f64 * total;
    let mut i = 0;
    while i + 1 < weights.len() && u >= weights[i] {
        u -= weights[i];
        i += 1;
    }
    let (tx, ty) = ((i % nx) as f64, (i / nx) as f64);
    let x = (tx + rng.range(0.15, 0.85) as f64) * w / nx as f64;
    let y = (ty + rng.range(0.15, 0.85) as f64) * h / ny as f64;
    Some((x, y))
}

/// Iterationen für ein Kind: wie die Automatik der Ansicht nach der Tiefe, mindestens die der Eltern
/// (Minibrot-Ziele: genug für die Periode), höchstens eine Million.
fn child_iterations(loc: &Location, parent: &Location, extra: u64) -> u64 {
    let rule = crate::autoiter::depth_rule(loc.formula.info().default_max_iter, loc.zoom_log10());
    rule.max(parent.max_iter.min(1_000_000)).max(extra).clamp(100, 1_000_000)
}

/// Wartet auf das Ergebnis eines Navigations-Jobs (bis `until`; Verwerfen des Griffs bricht ab).
fn wait_nav(h: fz_engine::NavHandle, until: Instant, cancel: &AtomicBool) -> Option<NavEvent> {
    loop {
        if cancel.load(Ordering::Relaxed) || Instant::now() > until {
            return None;
        }
        match h.events.recv_timeout(Duration::from_millis(20)) {
            Ok(NavEvent::Progress(_) | NavEvent::Phase(_) | NavEvent::Feature(_)) => {}
            Ok(ev) => return Some(ev),
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(_) => return None,
        }
    }
}

/// Ziel zu einem Minibrot nach Mutation.
fn minibrot_child(t: &MinibrotTarget, m: Mutation, rng: &mut SplitMix) -> Option<Location> {
    let find = |k: TargetKind| t.targets.iter().find(|x| x.kind == k).map(|x| x.location.clone());
    match m {
        Mutation::Minibrot => {
            let mut l = t.location.clone();
            // Minibrot-Größe × U(0,2; 3): schließt die Umgebung der eingebetteten Julia-Menge ein
            l.zoom_log2 -= (rng.range(0.2, 3.0) as f64).log2();
            Some(l)
        }
        Mutation::Julia => find(TargetKind::JuliaForm).or_else(|| find(TargetKind::Shape(1))),
        Mutation::Shape(k) => find(TargetKind::Shape(k)).or_else(|| find(TargetKind::Shape(1))),
        Mutation::Morph => find(TargetKind::Shape(1)),
        _ => None,
    }
}

/// Eine Mutation ausführen. `None`: nicht möglich, zu tief, zu teuer, abgebrochen.
fn mutate(parent: &Elite, m: Mutation, seed: u64, start_log10: f64, cancel: &AtomicBool, deadline: Instant) -> Option<Child> {
    let mut rng = SplitMix::new(seed);
    let raw = &parent.raw;
    let (w, h) = (raw.width, raw.height);
    let ploc = &parent.loc;
    let mut extra_iter = 0u64;
    let loc = match m {
        Mutation::Start => return None,
        Mutation::Zoom => {
            let (x, y) = pick_point(raw, &mut rng, false)?;
            let mut l = ploc.clone();
            l.ensure_precision(h);
            l.center_on_pixel(x, y, w, h);
            l.zoom_log2 += rng.range(1.0, 3.5) as f64;
            l
        }
        Mutation::Side => {
            let a = rng.range(0.0, std::f32::consts::TAU) as f64;
            let d = rng.range(0.2, 0.6) as f64 * w as f64;
            let mut l = ploc.clone();
            l.ensure_precision(h);
            l.pan_pixels(d * a.cos(), d * a.sin(), h);
            l
        }
        Mutation::Out => {
            let mut l = ploc.clone();
            l.zoom_log2 -= rng.range(1.0, 3.0) as f64;
            l.zoom_log2 = l.zoom_log2.max(ploc.formula.info().default_zoom_log2 - 1.0);
            l
        }
        Mutation::Island => {
            let isl = islands(raw);
            let mut l = ploc.clone();
            l.ensure_precision(h);
            if !isl.is_empty() {
                // nach Größe gewichtet (kleine Inseln sind oft nur einzelne Pixel)
                let total: f64 = isl.iter().map(|i| (i.3 as f64).sqrt()).sum();
                let mut u = rng.next_f32() as f64 * total;
                let mut k = 0;
                while k + 1 < isl.len() && u >= (isl[k].3 as f64).sqrt() {
                    u -= (isl[k].3 as f64).sqrt();
                    k += 1;
                }
                let (x, y, ext, _) = isl[k];
                l.center_on_pixel(x, y, w, h);
                let factor = (0.3 * h as f64 / ext.max(1.0)).clamp(2.0, 256.0);
                l.zoom_log2 += factor.log2() + rng.range(-0.5, 0.5) as f64;
            } else {
                let js = junctions(raw);
                let (x, y) = if js.is_empty() {
                    pick_point(raw, &mut rng, false)?
                } else {
                    js[(rng.next_u64() % js.len() as u64) as usize]
                };
                l.center_on_pixel(x, y, w, h);
                l.zoom_log2 += rng.range(1.5, 4.0) as f64;
            }
            l
        }
        Mutation::Minibrot | Mutation::Julia | Mutation::Shape(_) | Mutation::Morph => {
            let (x, y) = pick_point(raw, &mut rng, m == Mutation::Morph)?;
            let until = (Instant::now() + Duration::from_secs(10)).min(deadline);
            let hnd = fz_engine::find_target_detached(
                ploc.clone(),
                w,
                h,
                TargetRequest::MinibrotAt { x, y, radius_frac: 0.06 },
            );
            let NavEvent::Minibrot(t) = wait_nav(hnd, until, cancel)? else { return None };
            extra_iter = (t.period as u64).saturating_mul(8);
            minibrot_child(&t, m, &mut rng)?
        }
        Mutation::Spiral => {
            let (x, y) = pick_point(raw, &mut rng, false)?;
            let until = (Instant::now() + Duration::from_secs(10)).min(deadline);
            let hnd = fz_engine::find_target_detached(ploc.clone(), w, h, TargetRequest::SpiralAt { x, y });
            let NavEvent::Spiral(t) = wait_nav(hnd, until, cancel)? else { return None };
            let mut l = t.location.clone();
            // etwas tiefer, aber nicht über die berechnete Genauigkeit des Zentrums hinaus
            l.zoom_log2 += rng.range(0.0, 5.0) as f64;
            let max_z = fz_core::navigate::zoom_log2_for_half_height(-(t.point.frac_bits as f64) + 40.0);
            l.zoom_log2 = l.zoom_log2.min(max_z);
            l
        }
    };
    let mut loc = loc;
    if loc.zoom_log10() > start_log10 + MAX_DEPTH_DEC {
        return None;
    }
    loc.max_iter = child_iterations(&loc, ploc, extra_iter);
    loc.ensure_precision(EVAL_SIZE.1);
    if fz_engine::reference_estimate_seconds(&loc, EVAL_SIZE.1) > MAX_REF_SECONDS {
        return None;
    }
    let mut path = parent.path.clone();
    path.push(m);
    Some(Child { loc, mutation: m, path })
}

// ------------------------------------------------------------------------------------------------
// Ohne Fenster: `fractalzoom --vielfalt <ort> --out <ordner> [--sekunden N] [--bewertungen N]`

/// Zoom `Z` als Text wie in `orte.json` („3.2e45“).
pub fn zoom_text(zoom_log2: f64) -> String {
    let l10 = zoom_log2 * std::f64::consts::LOG10_2;
    let e = l10.floor();
    let m = 10f64.powf(l10 - e);
    if e.abs() < 4.0 { format!("{:.3}", 10f64.powf(l10)) } else { format!("{m:.4}e{}", e as i64) }
}

/// Ort als Eintrag im Format von `orte.json` (ohne Name und Beschreibung).
pub fn place_record(loc: &Location) -> serde_json::Value {
    let (re, im) = loc.center_decimal();
    let mut v = serde_json::json!({
        "formula": loc.formula.key(),
        "re": re,
        "im": im,
        "zoom": zoom_text(loc.zoom_log2),
        "max_iter": loc.max_iter,
        // Formeln ohne Julia-Modus (z. B. Glynn) tragen ihr festes c nicht in der Ortsliste
        "julia": loc.julia.filter(|_| loc.formula.info().julia_capable && !loc.formula.info().pixel_is_z0).map(|(a, b)| [format!("{a}"), format!("{b}")]),
    });
    if loc.rotation_deg.abs() > 1e-9 {
        v["rotation_deg"] = serde_json::json!(loc.rotation_deg);
    }
    if loc.params != Location::default_for(loc.formula).params {
        v["params"] = serde_json::json!(loc.params);
    }
    v
}

/// Startort aus einem Kommandozeilen-Argument: Formel-Schlüssel (Gesamtansicht), Ortsdatei oder
/// `<liste.json>#<n>` (Eintrag n einer Ortsliste im Schema von `orte.json`, z. B. `galerie.json`).
fn cli_start(arg: &str) -> Result<(Location, Option<Coloring>), String> {
    if let Some((file, idx)) = arg.rsplit_once('#')
        && let Ok(i) = idx.parse::<usize>()
    {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let (places, _) = crate::landmarks::parse_places(&text);
        return places.get(i).map(|p| (p.location(), None)).ok_or_else(|| format!("{file}: kein Eintrag {i}"));
    }
    if let Ok(f) = serde_json::from_value::<fz_core::FormulaId>(serde_json::Value::String(arg.to_string())) {
        let mut l = Location::default_for(f);
        l.max_iter = f.info().default_max_iter;
        return Ok((l, None));
    }
    crate::locfile::load(Path::new(arg))
}

/// GPU ohne Fenster öffnen und eine Engine starten (Werkzeuge ohne Fenster).
pub fn headless_engine() -> Result<fz_engine::Engine, String> {
    let backends = crate::gpu_select::backends_from_env();
    let filter = crate::gpu_select::adapter_filter_from_env();
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    d.backends = backends;
    d.flags = wgpu::InstanceFlags::empty();
    let inst = wgpu::Instance::new(d);
    let adapters = pollster::block_on(inst.enumerate_adapters(backends));
    let a = crate::gpu_select::pick(&adapters, filter.as_deref()).ok_or("Kein passender GPU-Adapter gefunden.")?;
    let info = a.get_info();
    let only = match info.backend {
        wgpu::Backend::Vulkan => wgpu::Backends::VULKAN,
        wgpu::Backend::Dx12 => wgpu::Backends::DX12,
        _ => backends,
    };
    let ctx = fz_engine::GpuContext::open_headless(only, &info.name).ok_or_else(|| format!("GPU {} ließ sich nicht öffnen.", info.name))?;
    Ok(fz_engine::Engine::new(ctx, fz_engine::EngineSettings::default()))
}

/// Optionen von [`run_cli`].
pub struct CliOptions {
    pub start: String,
    pub out: PathBuf,
    pub budget: Budget,
    pub seed: u64,
    pub prefer_deep: bool,
}

/// Lauf ohne Fenster: Galerie rechnen, jede Elite als PNG und alle als `galerie.json` speichern.
/// Rückgabe: Exit-Code.
pub fn run_cli(o: &CliOptions) -> i32 {
    let say = |s: &str| {
        log::info!("{s}");
        eprintln!("{s}");
    };
    let (start, col) = match cli_start(&o.start) {
        Ok(x) => x,
        Err(e) => {
            say(&format!("Start: {e}"));
            return 2;
        }
    };
    let engine = match headless_engine() {
        Ok(e) => e,
        Err(e) => {
            say(&e);
            return 1;
        }
    };
    let _ = std::fs::create_dir_all(&o.out);
    let coloring = col.unwrap_or_else(crate::app::app_default_coloring);
    let cfg = RunConfig { start: start.clone(), coloring, budget: o.budget, seed: o.seed, prefer_deep: o.prefer_deep };
    say(&format!("Vielfalt-Galerie: {} ab Zoom {}, {} s / {} Bewertungen", start.formula.info().name, zoom_text(start.zoom_log2), o.budget.seconds, o.budget.evaluations));
    let run = GalleryRun::start(cfg, engine.submitter(), None);
    while run.is_running() {
        std::thread::sleep(Duration::from_millis(200));
    }
    let st = run.status();
    let a = run.archive.lock().map(|a| a.clone()).unwrap_or_default();
    say(&format!(
        "fertig: {} Bewertungen in {:.1} s, {} Eliten, {} von 20 Feldern, {} verworfen (Mutation {}, Bild {}, leer/Rauschen {}, Doppel/schlechter {}; {}), tiefste Stelle Zoom {}",
        st.evaluations,
        st.elapsed_s,
        a.len(),
        a.filled_fields(),
        st.rejected,
        st.reasons[0],
        st.reasons[1],
        st.reasons[2],
        st.reasons[3],
        st.end_reason,
        zoom_text(a.cells.values().map(|e| e.loc.zoom_log2).fold(0.0, f64::max))
    ));
    export_archive(&a, &o.out);
    say(&format!("Ergebnis: {}", o.out.join("galerie.json").display()));
    engine.shutdown();
    0
}

/// Archiv speichern: jede Elite als PNG (240p, Färbung des Laufs) und alle als `galerie.json`
/// (Einträge im Format von `orte.json` mit Bewertung und Weg). Rückgabe: Zahl der Stellen.
pub fn export_archive(a: &Archive, out: &Path) -> usize {
    let _ = std::fs::create_dir_all(out);
    let mut list = Vec::new();
    for (i, e) in a.sorted().iter().enumerate() {
        let file = format!(
            "e{i:03}-{}-t{}-s{}.png",
            e.cell.structure.name_de().replace('ä', "ae").replace(' ', "_"),
            e.cell.depth,
            SYMMETRIES[e.cell.symmetry as usize]
        );
        if e.rgba.len() == (THUMB_SIZE.0 * THUMB_SIZE.1 * 4) as usize {
            let _ = crate::pngio::write_rgba8_simple(&out.join(&file), THUMB_SIZE.0, THUMB_SIZE.1, &e.rgba);
        }
        let mut rec = place_record(&e.loc);
        // gültiger Ort im Schema von `orte.json` (für `--bilder` und als Start `galerie.json#n`)
        rec["name"] = serde_json::json!(format!("{} {i}", e.cell.structure.name_de()));
        rec["description"] = serde_json::json!(e.path_text());
        rec["source"] = serde_json::json!("Fractalzoom Entdecken");
        rec["file"] = serde_json::json!(file);
        rec["score"] = serde_json::json!(e.score);
        rec["structure"] = serde_json::json!(e.cell.structure.name_de());
        rec["depth_class"] = serde_json::json!(e.cell.depth);
        rec["symmetry"] = serde_json::json!([e.metrics.symmetry.0, e.metrics.symmetry.1]);
        rec["dimension"] = serde_json::json!(e.metrics.dimension);
        rec["interior"] = serde_json::json!(e.metrics.interior);
        rec["anisotropy"] = serde_json::json!(e.metrics.anisotropy);
        rec["path"] = serde_json::json!(e.path_text());
        list.push(rec);
    }
    let _ = std::fs::write(out.join("galerie.json"), serde_json::to_string_pretty(&list).unwrap_or_default());
    // Übersicht: alle Stellen in halber Größe (Reihenfolge wie die Liste, zeilenweise)
    let thumbs: Vec<(u32, u32, Vec<u8>)> = a
        .sorted()
        .iter()
        .filter(|e| e.rgba.len() == (THUMB_SIZE.0 * THUMB_SIZE.1 * 4) as usize)
        .map(|e| (THUMB_SIZE.0, THUMB_SIZE.1, e.rgba.as_ref().clone()))
        .collect();
    write_contact_sheet(&out.join("uebersicht.png"), &thumbs, 6);
    list.len()
}

/// Übersichtsbild: gleich große Bilder zeilenweise in `cols` Spalten (2 Pixel Abstand).
pub fn write_contact_sheet(path: &Path, imgs: &[(u32, u32, Vec<u8>)], cols: usize) {
    let Some((w, h)) = imgs.first().map(|(w, h, _)| (*w, *h)) else { return };
    let cols = cols.clamp(1, imgs.len());
    let rows = imgs.len().div_ceil(cols);
    let (sw, sh) = (cols as u32 * (w + 2), rows as u32 * (h + 2));
    let mut sheet = vec![0u8; (sw * sh * 4) as usize];
    for (i, (iw, ih, px)) in imgs.iter().enumerate() {
        if *iw != w || *ih != h || px.len() < (w * h * 4) as usize {
            continue;
        }
        let (ox, oy) = ((i % cols) as u32 * (w + 2), (i / cols) as u32 * (h + 2));
        for y in 0..h {
            let src = ((y * w) * 4) as usize;
            let dst = (((oy + y) * sw + ox) * 4) as usize;
            sheet[dst..dst + (w * 4) as usize].copy_from_slice(&px[src..src + (w * 4) as usize]);
        }
    }
    for p in sheet.chunks_mut(4) {
        p[3] = 255;
    }
    let _ = crate::pngio::write_rgba8_simple(path, sw, sh, &sheet);
}

/// `fractalzoom --bilder <orte.json> --out <ordner>`: rendert jeden Eintrag (Schema wie `orte.json`)
/// als PNG in 960 × 540 (Prüfung neuer Orte). Rückgabe: Exit-Code.
pub fn render_places_cli(list: &Path, out: &Path) -> i32 {
    let say = |s: &str| {
        log::info!("{s}");
        eprintln!("{s}");
    };
    let text = match std::fs::read_to_string(list) {
        Ok(t) => t,
        Err(e) => {
            say(&format!("{}: {e}", list.display()));
            return 2;
        }
    };
    let (places, errors) = crate::landmarks::parse_places(&text);
    for e in &errors {
        say(&format!("übersprungen: {e}"));
    }
    let engine = match headless_engine() {
        Ok(e) => e,
        Err(e) => {
            say(&e);
            return 1;
        }
    };
    let _ = std::fs::create_dir_all(out);
    let sub = engine.submitter();
    let mut sheet: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    for (i, p) in places.iter().enumerate() {
        let mut coloring = crate::app::app_default_coloring();
        if let Some(g) = p.gradient.as_deref().and_then(fz_color::presets::by_name) {
            coloring.gradient = g;
        }
        let mut loc = p.location();
        loc.ensure_precision(540);
        let job = ImageJob {
            location: loc,
            coloring,
            width: 960,
            height: 540,
            supersample: 1,
            format: ImageFormat::Rgba8,
            priority: JobPriority::Background,
            want_raw: true,
        };
        let t = Instant::now();
        let h = sub.submit_image(job);
        let mut res = None;
        while let Ok(ev) = h.events.recv_timeout(Duration::from_secs(300)) {
            match ev {
                JobEvent::Finished(r) => {
                    res = Some(r);
                    break;
                }
                JobEvent::Failed(_) | JobEvent::Cancelled => break,
                JobEvent::Progress(_) => {}
            }
        }
        let Some(r) = res else {
            say(&format!("{}: kein Bild", p.name));
            continue;
        };
        let file = format!("o{i:02}-{}.png", crate::paths::sanitize_file_name(&p.name));
        if let Some(rgba) = &r.rgba8 {
            let _ = crate::pngio::write_rgba8_simple(&out.join(&file), r.width, r.height, rgba);
            if r.width == 960 && r.height == 540 {
                sheet.push((480, 270, fz_color::downsample_rgba8(rgba, 960, 540, 2)));
            }
        }
        let m = r.raw.as_ref().map(|raw| metrics::image_metrics(&super::downsample_raw(raw, 640), 0.0));
        say(&format!(
            "{file}: {} · Zoom {} · {:.1} s · Wert {:.3} · Innen {:.0} % · Dimension {:?} · Symmetrie {:?} · Gerichtetheit {:.2} · {}",
            p.name,
            zoom_text(p.zoom_log2),
            t.elapsed().as_secs_f64(),
            m.map(|m| m.score).unwrap_or(0.0),
            m.map(|m| m.interior * 100.0).unwrap_or(0.0),
            m.and_then(|m| m.dimension),
            m.map(|m| m.symmetry),
            m.map(|m| m.anisotropy).unwrap_or(0.0),
            r.backend
        ));
    }
    write_contact_sheet(&out.join("uebersicht.png"), &sheet, 3);
    engine.shutdown();
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    fn elite(loc: Location, cell: Cell, score: f32) -> Elite {
        Elite {
            id: 0,
            loc,
            cell,
            metrics: ImageMetrics::default(),
            score,
            path: vec![Mutation::Start],
            raw: Arc::new(RawImage::new(4, 4)),
            rgba: Arc::new(Vec::new()),
            found_s: 0.0,
        }
    }

    fn at(re: &str, zoom: f64) -> Location {
        Location::from_decimal(FormulaId::Mandelbrot, re, "0.1", zoom).unwrap()
    }

    #[test]
    fn feature_classes() {
        assert_eq!(symmetry_class((2, 0.3)), 0);
        assert_eq!(symmetry_class((2, 0.6)), 1);
        assert_eq!(symmetry_class((4, 0.9)), 3);
        assert_eq!(symmetry_class((8, 0.5)), 5);
        assert_eq!(dimension_class(None), 0);
        assert_eq!(dimension_class(Some(1.2)), 0);
        assert_eq!(dimension_class(Some(1.4)), 1);
        assert_eq!(dimension_class(Some(1.55)), 2);
        assert_eq!(dimension_class(Some(1.75)), 3);
        assert_eq!(depth_class(6.0, 6.0), 0);
        assert_eq!(depth_class(10.0, 6.0), 1);
        assert_eq!(depth_class(20.0, 6.0), 2);
        assert_eq!(depth_class(60.0, 6.0), 3);
        assert_eq!(depth_class(1.0, 6.0), 0, "heraus = flachste Klasse");
        let m = ImageMetrics { symmetry: (2, 0.7), interior: 0.1, ..Default::default() };
        assert_eq!(classify(Mutation::Zoom, &m, 0.0), Structure::JuliaForm);
        assert_eq!(classify(Mutation::Spiral, &m, 0.0), Structure::Spiral);
        assert_eq!(classify(Mutation::Zoom, &m, 0.5), Structure::Basin);
        let plain = ImageMetrics { symmetry: (3, 0.2), interior: 0.0, ..Default::default() };
        assert_eq!(classify(Mutation::Side, &plain, 0.0), Structure::Filament);
    }

    #[test]
    fn archive_keeps_the_best_and_rejects_duplicates() {
        let c1 = Cell { structure: Structure::Filament, symmetry: 0, dimension: 1, depth: 0, band: 0 };
        let c2 = Cell { structure: Structure::Minibrot, symmetry: 0, dimension: 1, depth: 1, band: 4 };
        let mut a = Archive::new(at("-0.75", 2.0));
        assert_eq!(a.insert(elite(at("-0.75", 10.0), c1, 0.3)), Insert::Added);
        assert_eq!(a.insert(elite(at("-0.70", 10.0), c1, 0.2)), Insert::Rejected, "schlechter");
        assert_eq!(a.insert(elite(at("-0.70", 10.0), c1, 0.5)), Insert::Replaced);
        // gleiches Bild in anderer Zelle: abgewiesen
        assert_eq!(a.insert(elite(at("-0.70", 10.2), c2, 0.9)), Insert::Rejected);
        // anderes Bild (tiefer) in anderer Zelle: neu
        assert_eq!(a.insert(elite(at("-0.70", 14.0), c2, 0.9)), Insert::Added);
        assert_eq!(a.len(), 2);
        let p = a.projection(None, None);
        assert!(p[Structure::Filament.index()][0].is_some_and(|e| (e.score - 0.5).abs() < 1e-6));
        assert!(p[Structure::Minibrot.index()][1].is_some());
        assert_eq!(a.filled_fields(), 2);
        // Filter
        assert_eq!(a.projection(Some(1), None).iter().flatten().filter(|e| e.is_some()).count(), 0);
        assert_eq!(a.projection(None, Some(1)).iter().flatten().filter(|e| e.is_some()).count(), 2);
        assert_eq!(a.variants(Structure::Minibrot, 1).len(), 1);
    }

    #[test]
    fn mutation_choice_is_deterministic_and_respects_formulas() {
        let mut r1 = SplitMix::new(42);
        let mut r2 = SplitMix::new(42);
        let a: Vec<Mutation> = (0..200).map(|_| choose_mutation(&mut r1, true)).collect();
        let b: Vec<Mutation> = (0..200).map(|_| choose_mutation(&mut r2, true)).collect();
        assert_eq!(a, b);
        for m in [Mutation::Zoom, Mutation::Minibrot, Mutation::Julia, Mutation::Spiral, Mutation::Side, Mutation::Out] {
            assert!(a.contains(&m), "{m:?} fehlt");
        }
        let mut r = SplitMix::new(7);
        for _ in 0..500 {
            let m = choose_mutation(&mut r, false);
            assert!(matches!(m, Mutation::Zoom | Mutation::Island | Mutation::Side | Mutation::Out), "{m:?}");
        }
    }

    #[test]
    fn islands_and_junctions_are_found() {
        // Zwei Innenflächen (eine kleine, eine riesige) und drei Einzugsgebiete
        let (w, h) = (64u32, 36u32);
        let mut img = RawImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let conv = |r: u32| fz_core::RawPixel { n: 5, frac: 0.0, de: 0.0, flags: flags::CONVERGED | (r << flags::ROOT_SHIFT) };
                let p = if (10..14).contains(&x) && (5..8).contains(&y) {
                    fz_core::RawPixel { n: 100, frac: 0.0, de: 0.0, flags: flags::INTERIOR }
                } else if x < 32 {
                    fz_core::RawPixel { n: 5, frac: 0.0, de: 0.0, flags: flags::ESCAPED }
                } else if y < 18 {
                    conv(0)
                } else if x < 48 {
                    conv(1)
                } else {
                    conv(2)
                };
                img.pixels[(y * w + x) as usize] = p;
            }
        }
        let isl = islands(&img);
        assert_eq!(isl.len(), 1);
        let (cx, cy, ext, n) = isl[0];
        assert!((cx - 12.0).abs() < 0.6 && (cy - 6.5).abs() < 0.6 && ext == 4.0 && n == 12, "{:?}", isl[0]);
        let js = junctions(&img);
        assert!(js.iter().any(|(x, y)| (*x - 48.0).abs() < 2.0 && (*y - 18.0).abs() < 2.0), "{js:?}");
    }

    #[test]
    fn points_follow_detail() {
        // Detail nur rechts oben: gewählte Punkte liegen dort
        let img = super::super::metrics::tests::render(-0.75, 0.1, 0.4, 213, 120, 300);
        let mut rng = SplitMix::new(3);
        for _ in 0..20 {
            let (x, y) = pick_point(&img, &mut rng, false).expect("Punkt");
            assert!((0.0..213.0).contains(&x) && (0.0..120.0).contains(&y));
        }
        let mut flat = RawImage::new(213, 120);
        flat.pixels.fill(fz_core::RawPixel { n: 5, frac: 0.0, de: 0.0, flags: flags::ESCAPED });
        assert!(pick_point(&flat, &mut rng, false).is_none());
    }

    #[test]
    fn zoom_texts_and_records() {
        assert_eq!(zoom_text(10.0), "1024.000");
        assert!(zoom_text(200.0).starts_with("1.6069e60"), "{}", zoom_text(200.0));
        let l = at("-0.75", 40.0);
        let r = place_record(&l);
        assert_eq!(r["formula"], "mandelbrot");
        assert!(crate::landmarks::parse_zoom_log2(r["zoom"].as_str().unwrap()).is_ok_and(|z| (z - 40.0).abs() < 1e-3));
    }
}
