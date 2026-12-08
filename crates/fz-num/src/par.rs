//! Paralleles kurzes Quadrat für den Referenzorbit (P5-2, Entwurf `docs/entwurf/v2-funktionen.md` §9,
//! Herleitung `docs/herleitung/bignum.md` §3.1, Messung `docs/messungen/p5-referenz-threads.md`).
//!
//! **Zerlegung.** Ein Orbitschritt braucht drei gleich teure Quadrate (`x²`, `y²`, `(|x|+|y|)²`).
//! Jedes ist im kurzen Modus ein gekürztes Schulbuchquadrat oder (ab der Mulders-Schwelle) ein Baum
//! aus vollen Quadraten/Produkten und gekürzten Schulbuchprodukten (Mulders 2000, Brent/Zimmermann
//! „Modern Computer Arithmetic“ §1.3, §3.3). Alle **Blätter** dieses Baums sind *exakte* Summen von
//! Teilprodukten `a_i·b_j·B^(i+j−c0)` über `i + j ≥ c0`; gerundet (abgeschnitten) wird nur beim
//! Zusammensetzen der Ebenen, genau wie in `mul::sqrhi_n`/`mulhi_n`. Die Zeilen `i` eines Blatts
//! lassen sich deshalb beliebig auf Threads verteilen: Jeder Thread summiert seine Zeilen
//! (`addmul_1`) in einen eigenen Puffer, ein **Sammler** addiert die Puffer (ganzzahlig, also
//! assoziativ), verdoppelt beim Quadrat, addiert die Diagonale und wertet den Baum aus. Das Ergebnis
//! ist **bitgleich** zu `Mul::sqr_mag` mit einem Thread, für jede Threadzahl (Tests unten und
//! `tests/par_orbit.rs`).
//!
//! **Volle Teilquadrate** (der obere Block bei Mulders) sind exakt; welches Verfahren sie rechnet,
//! ändert kein Bit. Der Baum zerlegt sie per Karatsuba (`a² = a0² + (a0² + a1² − |a0−a1|²)·B^m +
//! a1²·B^2m`, Knuth 4.3.3) in drei halb so große Quadrate, bis zur Schwelle `kara_sqr`; die Hilfszahl
//! `|a0 − a1|` ist eine **abgeleitete Eingabe**, die jeder beteiligte Thread selbst bildet.
//!
//! **Verteilung.** Die Zeilen aller drei Quadrate bilden eine Liste mit Gewichten (Teilprodukte plus
//! Aufrufkosten je Zeile), `(|x|+|y|)²` zuerst. Sie wird in `T` zusammenhängende Stücke gleicher Last
//! zerlegt; `T` ist beliebig (nicht nur `3k`). Sammler und der Hauptthread (Besucher, Zusammensetzen)
//! bekommen entsprechend weniger Zeilen; Grenzen nahe einer Quadratgrenze rücken auf diese. Der
//! Hauptthread rechnet und sammelt `(|x|+|y|)²` selbst: `s = |x| + |y|` bildet jeder Thread, der es
//! braucht, aus `x` und `y` (kein Hin und Her von `s` und `s²` zwischen den Kernen).
//!
//! **Team.** Dauerhafte Arbeiter-Threads (Pool, wiederverwendet über Orbits hinweg). Sie warten auf
//! einen Epochenzähler: höchstens [`SPIN_PARK`] aktiv, dann `thread::park`. Ohne laufenden Orbit
//! belegen sie also keine Rechenzeit. Priorität wie der aufrufende Thread (`caller_priority`:
//! „unter normal“ bricht das aktiv wartende Team unter gleich eingestufter Fremdlast ein).
//!
//! **Threadzahl.** [`cpu_topology`] zählt die physischen Kerne (Windows:
//! `GetLogicalProcessorInformationEx`, sonst logische / 2). [`orbit_thread_budget`] = Kerne − 1 (ein
//! Kern bleibt für Oberfläche und GPU-Treiber). Die Wahl je Präzision misst `orbit.rs` beim ersten
//! Gebrauch (Kalibrierung, hier zwischengespeichert, siehe [`calibrated`]).

use crate::fixed::MulMode;
use crate::limbs;
use crate::mul::Params;
use core::cmp::Ordering as Cmp;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering::*, fence};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

/// Höchstzahl der Threads eines Orbits (Hauptthread eingeschlossen). Die Schläfer-Maske ist ein `u64`.
pub const MAX_THREADS: usize = 64;

/// So lange warten Arbeiter aktiv auf die nächste Epoche, dann parken sie (Entwurf §9.4: 20 µs).
pub const SPIN_PARK: Duration = Duration::from_micros(20);
/// So lange wartet ein Thread innerhalb einer Epoche aktiv auf andere, danach gibt er den Kern mit
/// `yield_now` ab (Schutz, falls der Rechner überbucht ist und ein Beteiligter verdrängt wurde).
const SPIN_YIELD: Duration = Duration::from_micros(50);

/// Gewichte der Lastverteilung in „Teilprodukten“ (ein Limb in `addmul_1`): Aufrufkosten einer Zeile.
const ROW_OH: f64 = 12.0;
/// Ein Limb Addition/Verschiebung/Kopie beim Sammeln und Vorbereiten.
const ALPHA: f64 = 0.5;
/// Ein Limb aus dem Cache eines anderen Kerns beim Sammeln (Teilpuffer der anderen Beitragenden).
const REMOTE: f64 = 2.5;
/// Threadgrenzen, die näher als dieser Bruchteil eines Anteils an einer Quadratgrenze liegen, rücken
/// auf sie (ein kaum geteiltes Quadrat kostet eine Wartestelle und Sammelarbeit, bringt aber nichts).
const SNAP: f64 = 0.2;
/// Karatsuba für volle Teilquadrate im Baum mindestens ab dieser Größe (sonst ab `kara_sqr`).
const KARA_MIN: usize = 16;
/// Reihenfolge der Quadrate in der Zeilenliste: `(|x|+|y|)²` (Index 2) zuerst, also beim Hauptthread.
const ORDER: [usize; 3] = [2, 0, 1];

// ---------------------------------------------------------------------------
// Plan eines Quadrats

/// Quelle einer Eingabe: die Zahl selbst (`x`, `y` oder `s = x + y`, mit führender Null) oder eine
/// abgeleitete Eingabe (Index in `SqrPlan::ders`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Src {
    Base,
    Der(usize),
}

/// Quelle und Versatz in ihr.
type Loc = (Src, usize);

/// Ein Blatt: exakte Summe `Σ a_i·b_j·B^(i+j−c0)` über `i + j ≥ c0` (Quadrat: nur `i < j`, danach ×2
/// und Diagonale), `a`, `b` mit je `m` Limbs. Das Ergebnis hat `2m − c0` Limbs.
#[derive(Clone, Debug)]
struct Leaf {
    a: Loc,
    b: Loc,
    m: usize,
    square: bool,
    c0: usize,
    len: usize,
}

impl Leaf {
    fn square(a: Loc, m: usize, c0: usize) -> Leaf {
        debug_assert!(c0 < m.max(1));
        Leaf { a, b: a, m, square: true, c0, len: 2 * m - c0 }
    }

    fn product(a: Loc, b: Loc, m: usize, c0: usize) -> Leaf {
        debug_assert!(c0 < m);
        Leaf { a, b, m, square: false, c0, len: 2 * m - c0 }
    }

    /// Zahl der Zeilen `i` (Quadrat: Nebendiagonale, `i < m − 1`).
    fn nrows(&self) -> usize {
        if self.square { self.m.saturating_sub(1) } else { self.m }
    }

    /// Zeile `i`: erstes `j` (`js`), Spalte im Ergebnis (`off`) und Länge; der Übertrag der Zeile
    /// landet bei `off + len = i + m − c0` (wie `limbs::sqr_short_basecase`/`mul_short_basecase`).
    #[inline]
    fn row(&self, i: usize) -> (usize, usize, usize) {
        let js = if self.square { (i + 1).max(self.c0.saturating_sub(i)) } else { self.c0.saturating_sub(i) };
        (js, i + js - self.c0, self.m - js)
    }

    fn weight(&self, i: usize) -> f64 {
        self.row(i).2 as f64 + ROW_OH
    }
}

/// Abgeleitete Eingabe `|a − b|` (`a` mit `la` Limbs, `b` mit `lb ≤ la`, oben mit Nullen ergänzt).
#[derive(Clone, Debug)]
struct Derived {
    a: Loc,
    la: usize,
    b: Loc,
    lb: usize,
}

/// Auswertungsbaum. Jeder Knoten hat einen **Wert** (Zeiger auf Limbs): Blatt = sein Akkumulator,
/// sonst ein eigener Knotenpuffer (Index `buf`).
#[derive(Clone, Debug)]
enum Node {
    Leaf(usize),
    /// Volles Quadrat (2k Limbs) aus `lo = a0²`, `hi = a1²`, `mid = |a0 − a1|²`, `m = ⌈k/2⌉`.
    Kara { lo: Box<Node>, hi: Box<Node>, mid: Box<Node>, m: usize, k: usize, buf: usize },
    /// Kurzes Produkt/Quadrat nach Mulders: `full[skip .. skip + len] + Σ Streifen`.
    Mulders { full: Box<Node>, skip: usize, len: usize, strips: Vec<Strip>, buf: usize },
}

/// Streifen eines Mulders-Knotens: `Wert(node)[skip .. skip + len]`, `times`-mal an Stelle 0 addiert.
#[derive(Clone, Debug)]
struct Strip {
    node: Node,
    skip: usize,
    len: usize,
    times: u8,
}

/// Mulders-Aufteilung, identisch zu `mul::mulders_split` (dort privat; die Bitgleichheit prüfen die
/// Tests gegen `Mul::sqr_mag`, eine Abweichung fiele also sofort auf).
fn mulders_split(n: usize, beta: f64) -> (usize, usize) {
    let k = ((n as f64 * beta).ceil() as usize).max(n.div_ceil(2)).min(n - 1);
    (k, n - k)
}

struct Builder<'p> {
    p: &'p Params,
    leaves: Vec<Leaf>,
    ders: Vec<Derived>,
    bufs: Vec<usize>,
}

impl Builder<'_> {
    fn leaf(&mut self, l: Leaf) -> Node {
        self.leaves.push(l);
        Node::Leaf(self.leaves.len() - 1)
    }

    fn buf(&mut self, len: usize) -> usize {
        self.bufs.push(len);
        self.bufs.len() - 1
    }

    /// Volles Quadrat (exakt, `2k` Limbs) von `a` mit `k` Limbs.
    fn full_sqr(&mut self, a: Loc, k: usize) -> Node {
        if k < self.p.kara_sqr.max(KARA_MIN) {
            return self.leaf(Leaf::square(a, k, 0));
        }
        let m = k.div_ceil(2);
        let a1 = (a.0, a.1 + m);
        let lo = self.full_sqr(a, m);
        let hi = self.full_sqr(a1, k - m);
        self.ders.push(Derived { a, la: m, b: a1, lb: k - m });
        let d = (Src::Der(self.ders.len() - 1), 0);
        let mid = self.full_sqr(d, m);
        // Wert (2k) und Hilfsfeld t (2m + 1)
        let buf = self.buf(2 * k + 2 * m + 1);
        Node::Kara { lo: Box::new(lo), hi: Box::new(hi), mid: Box::new(mid), m, k, buf }
    }

    /// Kurzes Quadrat `⌊a²/B^nn⌋` (Gegenstück zu `mul::sqrhi_n`): (Knoten, Versatz im Wert).
    fn sqrhi(&mut self, a: Loc, nn: usize) -> (Node, usize) {
        if nn < self.p.mulders_sqr.max(4) {
            let g = 2.min(nn);
            return (self.leaf(Leaf::square(a, nn, nn - g)), g);
        }
        let (k, l) = mulders_split(nn, self.p.beta);
        let full = self.full_sqr((a.0, a.1 + l), k);
        let (sn, ss) = self.mulhi((a.0, a.1 + nn - l), a, l);
        let buf = self.buf(nn);
        let strips = vec![Strip { node: sn, skip: ss, len: l, times: 2 }];
        (Node::Mulders { full: Box::new(full), skip: k - l, len: nn, strips, buf }, 0)
    }

    /// Kurzes Produkt `⌊a·b/B^m⌋` (Gegenstück zu `mul::mulhi_n`).
    fn mulhi(&mut self, a: Loc, b: Loc, m: usize) -> (Node, usize) {
        if m < self.p.mulders_mul.max(4) {
            let g = 2.min(m);
            return (self.leaf(Leaf::product(a, b, m, m - g)), g);
        }
        let (k, l) = mulders_split(m, self.p.beta);
        let full = self.leaf(Leaf::product((a.0, a.1 + l), (b.0, b.1 + l), k, 0));
        let (s1, k1) = self.mulhi((a.0, a.1 + m - l), b, l);
        let (s2, k2) = self.mulhi(a, (b.0, b.1 + m - l), l);
        let buf = self.buf(m);
        let strips = vec![Strip { node: s1, skip: k1, len: l, times: 1 }, Strip { node: s2, skip: k2, len: l, times: 1 }];
        (Node::Mulders { full: Box::new(full), skip: k - l, len: m, strips, buf }, 0)
    }
}

/// Plan des Festkomma-Quadrats `trunc(a²/B^F)` für Beträge mit `n = F + 1` Limbs, genau wie
/// `Mul::sqr_mag` (Modus, Schwellen). Eingaben haben `n + 1` Limbs mit einer **führenden Null**
/// (`[0] = 0`, Betrag in `[1..]`): die erweiterte Zahl, die `sqr_mag` für Mulders kopiert.
#[derive(Clone, Debug)]
pub(crate) struct SqrPlan {
    n: usize,
    leaves: Vec<Leaf>,
    ders: Vec<Derived>,
    root: Node,
    /// Ergebnis = Wert(root)[root_skip .. root_skip + n]
    root_skip: usize,
    bufs: Vec<usize>,
}

impl SqrPlan {
    pub(crate) fn new(n: usize, mode: MulMode, p: &Params) -> SqrPlan {
        assert!(n >= 1);
        let f = n - 1;
        let mut b = Builder { p, leaves: Vec::new(), ders: Vec::new(), bufs: Vec::new() };
        let (root, root_skip) = match mode {
            // wie sqr_mag: volles Quadrat (2n Limbs), Ergebnis ab Limb F
            MulMode::Full => (b.full_sqr((Src::Base, 1), n), f),
            // gekürztes Schulbuch mit c0 = F − g, Ergebnis ab Limb g
            MulMode::Short if n < p.mulders_sqr.max(4) => {
                let g = 2.min(f);
                (b.leaf(Leaf::square((Src::Base, 1), n, f - g)), g)
            }
            // Mulders auf der erweiterten Zahl (n + 1 Limbs), Ergebnis = untere n Limbs
            MulMode::Short => b.sqrhi((Src::Base, 0), n + 1),
        };
        SqrPlan { n, leaves: b.leaves, ders: b.ders, root, root_skip, bufs: b.bufs }
    }

    fn rows_per_square(&self) -> usize {
        self.leaves.iter().map(Leaf::nrows).sum()
    }

    fn square_weight(&self) -> f64 {
        self.leaves.iter().map(|l| (0..l.nrows()).map(|i| l.weight(i)).sum::<f64>()).sum()
    }

    /// Mehr Threads als Zeilen gibt es nicht.
    pub(crate) fn clamp_threads(&self, t: usize) -> usize {
        t.clamp(1, MAX_THREADS).min((3 * self.rows_per_square()).max(1))
    }
}

// ---------------------------------------------------------------------------
// Aufteilung auf Threads und Ausführung

/// Rohpuffer (Zeiger in einen Speicherblock des Jobs).
#[derive(Clone, Copy, Debug)]
struct Buf {
    p: *mut u64,
    len: usize,
}

/// Puffer mit 64-Byte-Ausrichtung und Abstand zum Nachbarn (kein falsches Teilen von Cache-Zeilen).
fn alloc_buf(store: &mut Vec<Vec<u64>>, len: usize) -> Buf {
    let mut v = vec![0u64; len + 24];
    let mis = (v.as_ptr() as usize / 8) % 8;
    let off = (8 - mis) % 8 + 8;
    // SAFETY: off + len ≤ len + 16 < v.len(); der Vec wird bis zum Ende des Jobs nicht verändert.
    let p = unsafe { v.as_mut_ptr().add(off) };
    store.push(v);
    Buf { p, len }
}

/// Zeilenverteilung: `caps[u]` = Last von Thread u (Gewichtseinheiten). Ergebnis je Thread: Liste
/// `(q, leaf, i0, i1)` in der Reihenfolge [`ORDER`].
fn assign_rows(plan: &SqrPlan, caps: &[f64]) -> Vec<Vec<(usize, usize, usize, usize)>> {
    let t = caps.len();
    let w1 = plan.square_weight();
    let share = 3.0 * w1 / t as f64;
    let mut bounds = Vec::with_capacity(t);
    let mut acc = 0.0;
    for &c in caps {
        acc += c;
        bounds.push(acc);
    }
    for b in bounds.iter_mut().take(t.saturating_sub(1)) {
        for sb in [w1, 2.0 * w1] {
            if (*b - sb).abs() < SNAP * share {
                *b = sb;
            }
        }
    }
    for i in 1..t {
        if bounds[i] < bounds[i - 1] {
            bounds[i] = bounds[i - 1];
        }
    }
    let mut out: Vec<Vec<(usize, usize, usize, usize)>> = vec![Vec::new(); t];
    let mut s = 0.0;
    let mut cur = 0usize;
    for &q in &ORDER {
        for (li, leaf) in plan.leaves.iter().enumerate() {
            for i in 0..leaf.nrows() {
                let w = leaf.weight(i);
                let mid = s + 0.5 * w;
                while cur + 1 < t && mid >= bounds[cur] {
                    cur += 1;
                }
                match out[cur].last_mut() {
                    Some(seg) if seg.0 == q && seg.1 == li && seg.3 == i => seg.3 = i + 1,
                    _ => out[cur].push((q, li, i, i + 1)),
                }
                s += w;
            }
        }
    }
    out
}

/// Je (Quadrat, Blatt) der einzige Beitragende, falls genau einer das ganze Blatt rechnet.
fn sole_contributors(rows: &[Vec<(usize, usize, usize, usize)>], nl: usize) -> Vec<Vec<Option<usize>>> {
    let mut n = vec![vec![0usize; nl]; 3];
    let mut who = vec![vec![None; nl]; 3];
    for (u, list) in rows.iter().enumerate() {
        for &(q, li, _, _) in list {
            n[q][li] += 1;
            who[q][li] = Some(u);
        }
    }
    for q in 0..3 {
        for li in 0..nl {
            if n[q][li] != 1 {
                who[q][li] = None;
            }
        }
    }
    who
}

/// Markiert die abgeleitete Eingabe hinter `loc` und alles, woraus sie entsteht.
fn mark_der(ders: &[Derived], need: &mut [bool], loc: Loc) {
    if let Src::Der(j) = loc.0
        && !need[j]
    {
        need[j] = true;
        mark_der(ders, need, ders[j].a);
        mark_der(ders, need, ders[j].b);
    }
}

/// Bedarf an Eingaben je Thread: (s nötig, abgeleitete Eingaben [q][j]).
fn needs(plan: &SqrPlan, rows: &[Vec<(usize, usize, usize, usize)>], reducer: &[usize; 3]) -> Vec<(bool, Vec<Vec<bool>>)> {
    let nd = plan.ders.len();
    let mut v = vec![(false, vec![vec![false; nd]; 3]); rows.len()];
    for (u, list) in rows.iter().enumerate() {
        for &(q, li, _, _) in list {
            let l = &plan.leaves[li];
            mark_der(&plan.ders, &mut v[u].1[q], l.a);
            mark_der(&plan.ders, &mut v[u].1[q], l.b);
            v[u].0 |= q == 2;
        }
    }
    for q in 0..3 {
        let r = reducer[q];
        for l in plan.leaves.iter().filter(|l| l.square) {
            mark_der(&plan.ders, &mut v[r].1[q], l.a);
        }
        v[r].0 |= q == 2;
    }
    v
}

/// Zeilen `[i0, i1)` eines Blatts; Quellen und Puffer schon aufgelöst.
#[derive(Clone, Copy)]
struct RowSeg {
    a: *const u64,
    b: *const u64,
    m: usize,
    c0: usize,
    square: bool,
    i0: usize,
    i1: usize,
    buf: *mut u64,
    len: usize,
    lo: usize,
    /// Einziger Beitragender eines Quadrat-Blatts: gleich ×2 + Diagonale (Eingabe, m, c0), parallel
    /// statt später beim Sammler.
    fin: Option<(*const u64, usize, usize)>,
}

impl RowSeg {
    /// # Safety
    /// Eingaben gültig für `m` Limbs, Puffer gehört dem Thread (Epochenprotokoll).
    #[inline]
    unsafe fn exec(&self) {
        let leaf = Leaf { a: (Src::Base, 0), b: (Src::Base, 0), m: self.m, square: self.square, c0: self.c0, len: 0 };
        // SAFETY: laut Vertrag.
        let (a, b, buf) = unsafe {
            (
                core::slice::from_raw_parts(self.a, self.m),
                core::slice::from_raw_parts(self.b, self.m),
                core::slice::from_raw_parts_mut(self.buf, self.len),
            )
        };
        buf.fill(0);
        for i in self.i0..self.i1 {
            let (js, off, len) = leaf.row(i);
            let o = off - self.lo;
            let c = limbs::addmul_1(&mut buf[o..o + len], &b[js..], a[i]);
            buf[o + len] = c;
        }
        if let Some((a, m, c0)) = self.fin {
            let c = limbs::shl1_in_place(buf);
            debug_assert_eq!(c, 0);
            // SAFETY: laut Vertrag (Eingabe gültig für m Limbs).
            add_diagonal(buf, unsafe { core::slice::from_raw_parts(a, m) }, c0);
        }
    }
}

/// Bildet eine private Eingabe eines Threads.
#[derive(Clone, Copy)]
enum Prep {
    /// `dst = x + y` (`len` Limbs, mit führender Null)
    Sum { dst: *mut u64, x: *const u64, y: *const u64, len: usize },
    /// `dst = |a − b|` (`la` Limbs, `b` mit `lb ≤ la`)
    Diff { dst: *mut u64, a: *const u64, la: usize, b: *const u64, lb: usize },
}

impl Prep {
    /// # Safety
    /// Quellen gültig und in der Epoche unverändert, Ziel gehört dem Thread.
    #[inline]
    unsafe fn exec(&self) {
        // SAFETY: laut Vertrag.
        unsafe {
            match *self {
                Prep::Sum { dst, x, y, len } => {
                    let c = limbs::add_n(
                        core::slice::from_raw_parts_mut(dst, len),
                        core::slice::from_raw_parts(x, len),
                        core::slice::from_raw_parts(y, len),
                    );
                    debug_assert!(!c);
                }
                Prep::Diff { dst, a, la, b, lb } => abs_diff_padded(
                    core::slice::from_raw_parts_mut(dst, la),
                    core::slice::from_raw_parts(a, la),
                    core::slice::from_raw_parts(b, lb),
                ),
            }
        }
    }
}

/// Ein Blatt beim Sammeln: Akkumulator, weitere Teilpuffer (Zeiger, erste Spalte, Länge) und bei
/// Quadraten die Eingabe für ×2 + Diagonale (Zeiger, m, c0).
struct RedLeaf {
    acc: *mut u64,
    len: usize,
    zero: bool,
    others: Vec<(*const u64, usize, usize)>,
    diag: Option<(*const u64, usize, usize)>,
}

/// Auswertungsschritt eines Knotens (Nachordnung, Zeiger aufgelöst).
enum Op {
    /// `r = lo + (lo + hi − mid)·B^m + hi·B^2m` (2k Limbs), `t` Hilfsfeld (2m + 1)
    Kara { r: *mut u64, t: *mut u64, lo: *const u64, hi: *const u64, mid: *const u64, m: usize, k: usize },
    /// `out = full[..len] + Σ Streifen (Zeiger, Länge, Anzahl)`
    Mulders { out: *mut u64, full: *const u64, len: usize, strips: Vec<(*const u64, usize, u8)> },
}

/// Sammeln eines Quadrats.
struct Red {
    /// Beitragende Threads (ohne den Sammler)
    waits: Vec<usize>,
    leaves: Vec<RedLeaf>,
    ops: Vec<Op>,
}

impl Red {
    /// # Safety
    /// Nur durch den Sammler, nachdem alle Beitragenden fertig sind.
    unsafe fn exec(&self) {
        // SAFETY: alle Beitragenden haben ihre Puffer freigegeben (Acquire auf ihren Fertig-Zählern);
        // Längen aus dem Plan.
        unsafe {
            for l in &self.leaves {
                let acc = core::slice::from_raw_parts_mut(l.acc, l.len);
                if l.zero {
                    acc.fill(0);
                }
                for &(p, lo, len) in &l.others {
                    let c = limbs::add_assign(&mut acc[lo..], core::slice::from_raw_parts(p, len));
                    debug_assert!(!c);
                }
                if let Some((a, m, c0)) = l.diag {
                    let c = limbs::shl1_in_place(acc);
                    debug_assert_eq!(c, 0);
                    add_diagonal(acc, core::slice::from_raw_parts(a, m), c0);
                }
            }
            for op in &self.ops {
                match op {
                    &Op::Kara { r, t, lo, hi, mid, m, k } => {
                        // a² = a0² + (a0² + a1² − |a0 − a1|²)·B^m + a1²·B^2m
                        let r = core::slice::from_raw_parts_mut(r, 2 * k);
                        let t = core::slice::from_raw_parts_mut(t, 2 * m + 1);
                        let lo = core::slice::from_raw_parts(lo, 2 * m);
                        let hi = core::slice::from_raw_parts(hi, 2 * (k - m));
                        let mid = core::slice::from_raw_parts(mid, 2 * m);
                        r[..2 * m].copy_from_slice(lo);
                        r[2 * m..].copy_from_slice(hi);
                        t[..2 * m].copy_from_slice(lo);
                        t[2 * m] = 0;
                        let c = limbs::add_assign(t, hi);
                        let b = limbs::sub_assign(t, mid);
                        let c2 = limbs::add_assign(&mut r[m..], t);
                        debug_assert!(!c && !b && !c2);
                    }
                    Op::Mulders { out, full, len, strips } => {
                        let out = core::slice::from_raw_parts_mut(*out, *len);
                        out.copy_from_slice(core::slice::from_raw_parts(*full, *len));
                        for &(p, l, times) in strips {
                            let s = core::slice::from_raw_parts(p, l);
                            for _ in 0..times {
                                let c = limbs::add_assign(out, s);
                                debug_assert!(!c);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Alles, was ein Thread je Epoche tut (auf 128 Byte ausgerichtet: jede Aufgabe beginnt eine eigene
/// Cache-Zeile).
#[repr(align(128))]
struct Task {
    preps: Vec<Prep>,
    rows: Vec<RowSeg>,
    reds: Vec<Red>,
    /// „Zeilen fertig“ (`2e − 1`) eigens melden: nur, wenn ein anderer Sammler darauf wartet (jede
    /// zusätzliche Meldung holt die Zeile, auf der der Hauptthread wartet, einmal mehr hin und her).
    signal_rows: bool,
}

/// Übersetzt den Baum in Schritte (Nachordnung) und liefert den Wert-Zeiger des Knotens.
fn compile(node: &Node, acc: &[Buf], nodebuf: &[Buf], ops: &mut Vec<Op>) -> *mut u64 {
    match node {
        Node::Leaf(l) => acc[*l].p,
        Node::Kara { lo, hi, mid, m, k, buf } => {
            let lo = compile(lo, acc, nodebuf, ops);
            let hi = compile(hi, acc, nodebuf, ops);
            let mid = compile(mid, acc, nodebuf, ops);
            let nb = nodebuf[*buf].p;
            // SAFETY: Knotenpuffer hat 2k + 2m + 1 Limbs.
            let t = unsafe { nb.add(2 * k) };
            ops.push(Op::Kara { r: nb, t, lo, hi, mid, m: *m, k: *k });
            nb
        }
        Node::Mulders { full, skip, len, strips, buf } => {
            let f = compile(full, acc, nodebuf, ops);
            let strips = strips
                .iter()
                // SAFETY: skip + len liegt im Wert des Streifenknotens.
                .map(|s| (unsafe { compile(&s.node, acc, nodebuf, ops).add(s.skip) } as *const u64, s.len, s.times))
                .collect();
            let nb = nodebuf[*buf].p;
            // SAFETY: skip + len liegt im Wert des vollen Knotens.
            ops.push(Op::Mulders { out: nb, full: unsafe { f.add(*skip) }, len: *len, strips });
            nb
        }
    }
}

/// Ein Job: drei Quadrate je Epoche, verteilt auf `t` Threads (Index 0 = Hauptthread).
pub(crate) struct SqrJob {
    t: usize,
    tasks: Vec<Task>,
    /// Sammler je Quadrat.
    reducer: [usize; 3],
    /// Ergebnis je Quadrat (`n` Limbs, im Akkumulator bzw. Knotenpuffer der Wurzel).
    out: [*mut u64; 3],
    sh: Arc<Shared>,
    _store: Vec<Vec<u64>>,
}

// SAFETY: Die Rohzeiger zeigen auf Puffer, deren Zugriffe das Epochenprotokoll ordnet (Schreiber
// und Leser sind durch Release/Acquire auf den Fertig-Zählern getrennt).
unsafe impl Send for SqrJob {}
unsafe impl Sync for SqrJob {}

impl SqrJob {
    /// `xy`: `x`, `y` mit je `n + 1` Limbs (führende Null). `main_extra`: Zusatzlast des Hauptthreads
    /// in Gewichtseinheiten (Besucher während der Epoche).
    fn new(plan: SqrPlan, t: usize, xy: [*const u64; 2], sh: Arc<Shared>, main_extra: f64) -> SqrJob {
        let mut t = plan.clamp_threads(t);
        let w = 3.0 * plan.square_weight();
        let nl = plan.leaves.len();
        let (rows, reducer) = loop {
            // 1. Durchgang: gleiche Anteile → Sammler, Zahl der Beitragenden, Vorbereitungslast
            let eq = assign_rows(&plan, &vec![w / t as f64; t]);
            let mut wq = vec![[0.0f64; 3]; t];
            let mut contrib = vec![vec![0usize; nl]; 3];
            for (u, list) in eq.iter().enumerate() {
                for &(q, li, i0, i1) in list {
                    contrib[q][li] += 1;
                    wq[u][q] += (i0..i1).map(|i| plan.leaves[li].weight(i)).sum::<f64>();
                }
            }
            let mut reducer = [0usize; 3];
            for &q in &ORDER[1..] {
                // größter Anteil am Quadrat, bei Gleichstand der spätere; den Hauptthread nur, wenn
                // sonst niemand beiträgt
                let mut best = (0usize, -1.0f64);
                for (u, w) in wq.iter().enumerate() {
                    let x = if u == 0 { w[q] * 1e-9 } else { w[q] };
                    if x > 0.0 && x >= best.1 {
                        best = (u, x);
                    }
                }
                reducer[q] = best.0;
            }
            let mut extra = vec![0.0f64; t];
            let sole_eq = sole_contributors(&eq, nl);
            for q in 0..3 {
                // örtliche Arbeit (Verdoppeln, Diagonale, Knoten) und Limbs aus fremden Caches (Teilpuffer
                // der anderen Beitragenden, meist auch der Akkumulator). Blätter mit nur einem
                // Beitragenden schließt dieser selbst ab (×2 + Diagonale).
                let mut local: f64 = plan.bufs.iter().map(|&b| 2.0 * b as f64).sum();
                let mut remote = 0.0;
                for (li, leaf) in plan.leaves.iter().enumerate() {
                    if contrib[q][li] > 1 {
                        remote += (leaf.len * contrib[q][li]) as f64;
                    }
                    if leaf.square {
                        match sole_eq[q][li] {
                            Some(u) => extra[u] += ALPHA * (leaf.len + leaf.m) as f64,
                            None => local += (leaf.len + leaf.m) as f64,
                        }
                    }
                }
                extra[reducer[q]] += ALPHA * local + REMOTE * remote;
            }
            for (u, (s, der)) in needs(&plan, &eq, &reducer).iter().enumerate() {
                let mut prep = if *s { (plan.n + 1) as f64 } else { 0.0 };
                for dq in der {
                    prep += dq.iter().zip(&plan.ders).filter(|(n, _)| **n).map(|(_, d)| 2.0 * d.la as f64).sum::<f64>();
                }
                extra[u] += ALPHA * prep;
            }
            extra[0] += main_extra;
            // 2. Durchgang: Sammler und Hauptthread bekommen weniger Zeilen
            let base = (w + extra.iter().sum::<f64>()) / t as f64;
            let mut caps: Vec<f64> = extra.iter().map(|&x| (base - x).max(0.0)).collect();
            let sum: f64 = caps.iter().sum();
            if sum <= 0.0 {
                caps = vec![w / t as f64; t];
            } else {
                caps.iter_mut().for_each(|c| *c *= w / sum);
            }
            let rows = assign_rows(&plan, &caps);
            // Threads ohne Zeilen und ohne Sammelaufgabe: mit einem Thread weniger neu planen
            let idle = (0..t).any(|u| rows[u].is_empty() && !reducer.contains(&u));
            if !idle || t == 1 {
                break (rows, reducer);
            }
            t -= 1;
        };

        // Puffer: Akkumulator (erster Beitragender) bzw. Teilpuffer je Stück
        let mut store = Vec::new();
        let mut acc: Vec<Vec<Option<Buf>>> = vec![vec![None; nl]; 3];
        let mut others: Vec<Vec<Vec<(Buf, usize)>>> = vec![vec![Vec::new(); nl]; 3];
        let mut contributors: [Vec<usize>; 3] = Default::default();
        let mut segbufs: Vec<Vec<(Buf, usize)>> = vec![Vec::new(); t];
        for (u, list) in rows.iter().enumerate() {
            for &(q, li, i0, i1) in list {
                let leaf = &plan.leaves[li];
                let (b, lo) = if i0 == 0 {
                    let b = alloc_buf(&mut store, leaf.len);
                    acc[q][li] = Some(b);
                    (b, 0)
                } else {
                    let lo = leaf.row(i0).1;
                    let hi = (i1 - 1) + leaf.m - leaf.c0;
                    let b = alloc_buf(&mut store, hi - lo + 1);
                    others[q][li].push((b, lo));
                    (b, lo)
                };
                segbufs[u].push((b, lo));
                if u != reducer[q] && !contributors[q].contains(&u) {
                    contributors[q].push(u);
                }
            }
        }
        let mut acc_zero = vec![vec![false; nl]; 3];
        let acc: Vec<Vec<Buf>> = (0..3)
            .map(|q| {
                (0..nl)
                    .map(|li| match acc[q][li] {
                        Some(b) => b,
                        None => {
                            // Blatt ohne Zeilen (nur Diagonale, m ≤ 1): eigener Akkumulator des Sammlers
                            acc_zero[q][li] = true;
                            alloc_buf(&mut store, plan.leaves[li].len)
                        }
                    })
                    .collect()
            })
            .collect();
        let nodebuf: Vec<Vec<Buf>> = (0..3).map(|_| plan.bufs.iter().map(|&len| alloc_buf(&mut store, len)).collect()).collect();
        let sole = sole_contributors(&rows, nl);
        // private Eingaben je Thread
        let need = needs(&plan, &rows, &reducer);
        let mut priv_s: Vec<Option<Buf>> = Vec::with_capacity(t);
        let mut priv_der: Vec<Vec<Vec<Option<Buf>>>> = Vec::with_capacity(t);
        for (s, der) in &need {
            priv_s.push(s.then(|| alloc_buf(&mut store, plan.n + 1)));
            priv_der.push(
                der.iter()
                    .map(|dq| dq.iter().zip(&plan.ders).map(|(&nd, d)| nd.then(|| alloc_buf(&mut store, d.la))).collect())
                    .collect(),
            );
        }
        // Quelle aus Sicht von Thread u, Quadrat q
        let src = |u: usize, q: usize, loc: Loc| -> *const u64 {
            let base = match loc.0 {
                Src::Base if q < 2 => xy[q],
                Src::Base => priv_s[u].expect("s fehlt").p as *const u64,
                Src::Der(j) => priv_der[u][q][j].expect("abgeleitete Eingabe fehlt").p as *const u64,
            };
            base.wrapping_add(loc.1)
        };
        // Ergebnis-Zeiger und Auswertungsschritte je Quadrat
        let mut ops: Vec<Vec<Op>> = Vec::with_capacity(3);
        let mut out = [core::ptr::null_mut(); 3];
        for q in 0..3 {
            let mut v = Vec::new();
            let root = compile(&plan.root, &acc[q], &nodebuf[q], &mut v);
            // SAFETY: root_skip + n ≤ Länge des Wurzelwerts.
            out[q] = unsafe { root.add(plan.root_skip) };
            ops.push(v);
        }
        let mut ops: Vec<Option<Vec<Op>>> = ops.into_iter().map(Some).collect();
        // Aufgaben je Thread
        let mut tasks = Vec::with_capacity(t);
        for u in 0..t {
            let mut preps = Vec::new();
            if let Some(s) = priv_s[u] {
                preps.push(Prep::Sum { dst: s.p, x: xy[0], y: xy[1], len: plan.n + 1 });
            }
            for q in 0..3 {
                for (j, d) in plan.ders.iter().enumerate() {
                    if let Some(b) = priv_der[u][q][j] {
                        preps.push(Prep::Diff { dst: b.p, a: src(u, q, d.a), la: d.la, b: src(u, q, d.b), lb: d.lb });
                    }
                }
            }
            let segs = rows[u]
                .iter()
                .zip(&segbufs[u])
                .map(|(&(q, li, i0, i1), &(b, lo))| {
                    let l = &plan.leaves[li];
                    let fin = (l.square && sole[q][li] == Some(u)).then(|| (src(u, q, l.a), l.m, l.c0));
                    RowSeg { a: src(u, q, l.a), b: src(u, q, l.b), m: l.m, c0: l.c0, square: l.square, i0, i1, buf: b.p, len: b.len, lo, fin }
                })
                .collect();
            let mut reds = Vec::new();
            for &q in ORDER.iter().filter(|&&q| reducer[q] == u) {
                let leaves = plan
                    .leaves
                    .iter()
                    .enumerate()
                    .map(|(li, l)| RedLeaf {
                        acc: acc[q][li].p,
                        len: l.len,
                        zero: acc_zero[q][li],
                        others: others[q][li].iter().map(|&(b, lo)| (b.p as *const u64, lo, b.len)).collect(),
                        diag: (l.square && sole[q][li].is_none()).then(|| (src(u, q, l.a), l.m, l.c0)),
                    })
                    .collect();
                reds.push(Red { waits: contributors[q].clone(), leaves, ops: ops[q].take().unwrap_or_default() });
            }
            let signal_rows = rows[u].iter().any(|&(q, ..)| reducer[q] != u);
            tasks.push(Task { preps, rows: segs, reds, signal_rows });
        }
        SqrJob { t, tasks, reducer, out, sh, _store: store }
    }

    /// Arbeit von Thread u in Epoche e: Eingaben bilden, Zeilen, dann (als Sammler) warten und
    /// sammeln. Fertig-Zähler: `2e − 1` = Zeilen fertig, `2e` = alles fertig.
    /// `wake`: nur für den Hauptthread (weckt beim Warten Arbeiter, die die Epoche verpasst haben).
    ///
    /// # Safety
    /// Genau einmal je Epoche und Thread, Epoche vom Hauptthread veröffentlicht.
    unsafe fn run(&self, u: usize, e: u64, wake: Option<&dyn Fn()>) {
        let Some(task) = self.tasks.get(u) else { return };
        // SAFETY: laut Vertrag; Stücke und private Eingaben gehören Thread u.
        unsafe {
            for p in &task.preps {
                p.exec();
            }
            for r in &task.rows {
                r.exec();
            }
        }
        let done = &self.sh.done[u].0;
        if task.reds.is_empty() {
            done.store(2 * e, Release);
            return;
        }
        if task.signal_rows {
            done.store(2 * e - 1, Release);
        }
        for red in &task.reds {
            for &c in &red.waits {
                wait_ge(&self.sh.done[c].0, 2 * e - 1, wake);
            }
            // SAFETY: alle Beitragenden sind fertig.
            unsafe { red.exec() };
        }
        done.store(2 * e, Release);
    }
}

/// `r = |x − y|` mit `x.len() == r.len() ≥ y.len()` (`y` oben mit Nullen ergänzt).
fn abs_diff_padded(r: &mut [u64], x: &[u64], y: &[u64]) {
    let h = y.len();
    let x_hi_zero = x[h..].iter().all(|&v| v == 0);
    if x_hi_zero && limbs::cmp_n(&x[..h], y) == Cmp::Less {
        limbs::sub_n(&mut r[..h], y, &x[..h]);
        r[h..].fill(0);
    } else {
        let borrow = limbs::sub_n(&mut r[..h], &x[..h], y);
        r[h..].copy_from_slice(&x[h..]);
        if borrow {
            limbs::dec(&mut r[h..]);
        }
    }
}

/// Addiert `Σ a_i² B^(2i − c0)` für `2i + 1 ≥ c0` (bei ungeradem `c0` von Spalte `c0 − 1` nur das
/// obere Limb), wie die Diagonale in `limbs::sqr_short_basecase` (dort privat).
fn add_diagonal(t: &mut [u64], a: &[u64], c0: usize) {
    let n = a.len();
    let mut carry = false;
    let mut i = c0 / 2;
    if c0 % 2 == 1 {
        let sq = (a[i] as u128) * (a[i] as u128);
        let (s, c) = t[0].overflowing_add((sq >> 64) as u64);
        t[0] = s;
        carry = c;
        i += 1;
    }
    while i < n {
        let p = 2 * i - c0;
        let sq = (a[i] as u128) * (a[i] as u128);
        let (s0, c1) = adc(t[p], sq as u64, carry);
        let (s1, c2) = adc(t[p + 1], (sq >> 64) as u64, c1);
        t[p] = s0;
        t[p + 1] = s1;
        carry = c2;
        i += 1;
    }
    debug_assert!(!carry);
}

#[inline(always)]
fn adc(a: u64, b: u64, c: bool) -> (u64, bool) {
    let (s1, c1) = a.overflowing_add(b);
    let (s2, c2) = s1.overflowing_add(c as u64);
    (s2, c1 | c2)
}

/// Wartet, bis `flag ≥ v`: aktiv, nach [`SPIN_YIELD`] mit `yield_now`. `wake` (nur Hauptthread)
/// läuft alle 256 Runden. Gezählt wird in Runden (siehe [`spins_per_us`]): Zeitabfragen in der
/// Schleife verzögern das Bemerken der Freigabe.
#[inline]
fn wait_ge(flag: &AtomicU64, v: u64, wake: Option<&dyn Fn()>) {
    if flag.load(Acquire) >= v {
        return;
    }
    let limit = spins_per_us().saturating_mul(SPIN_YIELD.as_micros() as u64);
    let mut spins = 0u64;
    while flag.load(Acquire) < v {
        spins += 1;
        if spins.is_multiple_of(256) {
            if let Some(w) = wake {
                w();
            }
            if spins > limit {
                thread::yield_now();
                continue;
            }
        }
        std::hint::spin_loop();
    }
}

/// Runden von `spin_loop` je µs auf diesem Rechner (einmal gemessen; `pause` dauert je nach CPU
/// zwischen wenigen und über hundert Takten).
fn spins_per_us() -> u64 {
    static S: OnceLock<u64> = OnceLock::new();
    *S.get_or_init(|| {
        let n = 20_000u64;
        let t0 = Instant::now();
        for _ in 0..n {
            std::hint::spin_loop();
        }
        let us = t0.elapsed().as_secs_f64() * 1e6;
        ((n as f64 / us.max(1e-3)) as u64).clamp(1, 10_000)
    })
}

// ---------------------------------------------------------------------------
// Thread-Team

const STOP: u64 = u64::MAX;
/// Wert der Fertig-Zähler nach einem Absturz: lässt alle Wartenden weiterlaufen.
const POISON: u64 = u64::MAX >> 1;

#[repr(align(128))]
struct Pad<T>(T);

/// Gemeinsamer Zustand eines Teams.
struct Shared {
    /// Startsignal je Arbeiter (eigene Cache-Zeile: jeder Arbeiter holt nur seine): Epoche oder
    /// `STOP`. Eine gemeinsame Zeile müsste der Hauptthread nacheinander an alle Wartenden ausliefern.
    go: Vec<Pad<AtomicU64>>,
    /// Bit i: Arbeiter i parkt (oder ist im Begriff).
    sleepers: Pad<AtomicU64>,
    /// Angehängter Job (Mini-Seqlock über `epoch0`: `u64::MAX` = keiner/im Umbau).
    epoch0: AtomicU64,
    job_fn: AtomicUsize,
    job_data: AtomicPtr<()>,
    active: AtomicUsize,
    poisoned: AtomicBool,
    done: Vec<Pad<AtomicU64>>,
}

type JobFn = unsafe fn(*const (), usize, u64);

/// # Safety
/// `d` zeigt auf einen lebenden `SqrJob` (siehe Epochenprotokoll in [`Squarer`]).
unsafe fn job_trampoline(d: *const (), u: usize, e: u64) {
    // SAFETY: laut Vertrag.
    unsafe { (*(d as *const SqrJob)).run(u, e, None) }
}

struct Team {
    sh: Arc<Shared>,
    workers: Vec<(Thread, JoinHandle<()>)>,
    /// Aktuelle Priorität je Arbeiter (neue Threads: normal = 0).
    prio: Vec<i32>,
    /// Letzte veröffentlichte Epoche: nur der Hauptthread des ausleihenden Orbits liest und schreibt
    /// sie (nicht in `Shared`, damit ihr Schreiben keine von den Arbeitern gelesene Zeile verdrängt).
    epoch: u64,
}

impl Team {
    fn new() -> Team {
        Team {
            sh: Arc::new(Shared {
                go: (0..MAX_THREADS).map(|_| Pad(AtomicU64::new(0))).collect(),
                sleepers: Pad(AtomicU64::new(0)),
                epoch0: AtomicU64::new(u64::MAX),
                job_fn: AtomicUsize::new(0),
                job_data: AtomicPtr::new(core::ptr::null_mut()),
                active: AtomicUsize::new(0),
                poisoned: AtomicBool::new(false),
                done: (0..MAX_THREADS).map(|_| Pad(AtomicU64::new(0))).collect(),
            }),
            workers: Vec::new(),
            prio: Vec::new(),
            epoch: 0,
        }
    }

    /// Sorgt für mindestens `k` Arbeiter; liefert die tatsächliche Zahl (Thread-Erzeugung kann scheitern).
    fn ensure(&mut self, k: usize) -> usize {
        let k = k.min(MAX_THREADS - 1);
        while self.workers.len() < k {
            let idx = self.workers.len() + 1;
            let sh = self.sh.clone();
            // kein Orbit läuft gerade: der aktuelle Zähler ist die letzte gesehene Epoche
            let seen = sh.go[idx].0.load(Relaxed);
            match thread::Builder::new()
                .name(format!("fz-orbit-{idx}"))
                .stack_size(1 << 20)
                .spawn(move || worker_main(sh, idx, seen))
            {
                Ok(h) => {
                    self.workers.push((h.thread().clone(), h));
                    self.prio.push(0);
                }
                Err(_) => break,
            }
        }
        self.workers.len()
    }
}

impl Drop for Team {
    fn drop(&mut self) {
        for g in &self.sh.go {
            g.0.store(STOP, Release);
        }
        fence(SeqCst);
        for (t, _) in &self.workers {
            t.unpark();
        }
        for (_, h) in self.workers.drain(..) {
            let _ = h.join();
        }
    }
}

fn worker_main(sh: Arc<Shared>, idx: usize, mut seen: u64) {
    let bit = 1u64 << idx;
    loop {
        let e = wait_epoch(&sh, idx, bit, seen);
        if e == STOP {
            return;
        }
        seen = e;
        // Job lesen (Seqlock: epoch0 vor und nach den Feldern gleich, Epoche gehört zum Job)
        let s1 = sh.epoch0.load(Acquire);
        if s1 == u64::MAX || e < s1 {
            continue;
        }
        let f = sh.job_fn.load(Relaxed);
        let d = sh.job_data.load(Relaxed);
        let act = sh.active.load(Relaxed);
        fence(Acquire);
        if sh.epoch0.load(Relaxed) != s1 || idx >= act || f == 0 {
            continue;
        }
        // SAFETY: f ist `job_trampoline`, d ein lebender Job: Der Hauptthread hängt ihn erst ab, wenn
        // alle Beteiligten jede veröffentlichte Epoche abgeschlossen haben.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            let f: JobFn = std::mem::transmute::<usize, JobFn>(f);
            f(d as *const (), idx, e)
        }));
        if r.is_err() {
            sh.poisoned.store(true, Release);
            sh.done[idx].0.store(POISON, Release);
        }
    }
}

/// Wartet auf eine neue Epoche: aktiv bis [`SPIN_PARK`], dann parken. Nicht beteiligte Arbeiter
/// parken sofort. In der heißen Schleife nur das eigene Startsignal lesen (keine Zeitabfrage).
fn wait_epoch(sh: &Shared, idx: usize, bit: u64, seen: u64) -> u64 {
    let go = &sh.go[idx].0;
    loop {
        let limit = if idx < sh.active.load(Relaxed) { spins_per_us().saturating_mul(SPIN_PARK.as_micros() as u64) } else { 0 };
        let mut spins = 0u64;
        loop {
            let e = go.load(Acquire);
            if e != seen {
                return e;
            }
            if spins >= limit {
                break;
            }
            spins += 1;
            std::hint::spin_loop();
        }
        // Parken (Dekker mit Zäunen auf beiden Seiten, Gegenstück in `Crew::wake_sleepers`)
        sh.sleepers.0.fetch_or(bit, Relaxed);
        fence(SeqCst);
        if go.load(Relaxed) == seen {
            thread::park();
        }
        sh.sleepers.0.fetch_and(!bit, Relaxed);
    }
}


/// Priorität des aufrufenden Threads (Windows: `GetThreadPriority`, sonst 0).
///
/// Die Arbeiter übernehmen die Priorität des Hauptthreads, der den Orbit rechnet (Referenz-Thread
/// der Engine: normal; Aufruf aus einem Pool „unter normal“: unter normal). Gemessen
/// (`tests/par_bench.rs`, `ui_latency`): Arbeiter „unter normal“ teilen sich die Kerne mit gleich
/// eingestufter Fremdlast (CPU-Pixel, Videoauftrag), das aktiv wartende Team bricht dann ein
/// (Faktor 10–200). Die Oberfläche bleibt auch mit normaler Priorität flüssig, weil der Orbit
/// höchstens Kerne − 1 belegt. `FZ_ORBIT_PRIO=below` erzwingt „unter normal“.
fn caller_priority() -> i32 {
    if std::env::var("FZ_ORBIT_PRIO").as_deref() == Ok("below") {
        return -1; // THREAD_PRIORITY_BELOW_NORMAL
    }
    #[cfg(windows)]
    // SAFETY: Pseudo-Handle des aufrufenden Threads, nur gelesen.
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadPriority};
        let p = GetThreadPriority(GetCurrentThread());
        if p != 0x7FFF_FFFF {
            return p;
        }
    }
    0
}

/// Setzt die Priorität eines Arbeiters (Windows; sonst nichts).
fn set_priority(h: &JoinHandle<()>, prio: i32) {
    #[cfg(windows)]
    // SAFETY: Handle eines lebenden Threads (JoinHandle), nur die Priorität wird geändert.
    unsafe {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Threading::SetThreadPriority;
        SetThreadPriority(h.as_raw_handle() as _, prio);
    }
    #[cfg(not(windows))]
    let _ = (h, prio);
}

/// Freie Teams (Arbeiter parken). Mehr als zwei behält der Pool nicht.
static POOL: Mutex<Vec<Team>> = Mutex::new(Vec::new());
const MAX_IDLE_TEAMS: usize = 2;
/// Threads aller gerade laufenden parallelen Orbits (für `Threads::Auto` bei gleichzeitigen Orbits).
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ein ausgeliehenes Team für einen Orbit mit `t` Threads (Hauptthread + `t − 1` Arbeiter).
struct Crew {
    team: Option<Team>,
    t: usize,
    mask: u64,
    /// Beteiligte des angehängten Jobs (Hauptthread eingeschlossen).
    active_t: usize,
}

impl Crew {
    fn new(t: usize) -> Crew {
        let t = t.clamp(1, MAX_THREADS);
        let mut team = {
            let mut p = lock(&POOL);
            // das größte freie Team nehmen
            let best = (0..p.len()).max_by_key(|&i| p[i].workers.len());
            best.map(|i| p.swap_remove(i))
        }
        .unwrap_or_else(Team::new);
        let t = (team.ensure(t - 1) + 1).min(t);
        // Arbeiter laufen mit der Priorität des Hauptthreads (siehe `caller_priority`)
        let want = caller_priority();
        for i in 0..t - 1 {
            if team.prio[i] != want {
                set_priority(&team.workers[i].1, want);
                team.prio[i] = want;
            }
        }
        ACTIVE.fetch_add(t, Relaxed);
        let mask = if t >= 64 { u64::MAX } else { (1u64 << t) - 1 } & !1;
        Crew { team: Some(team), t, mask, active_t: 1 }
    }

    fn sh(&self) -> &Arc<Shared> {
        &self.team.as_ref().expect("Team").sh
    }

    fn attach(&mut self, f: JobFn, d: *const (), t: usize) {
        self.mask = if t >= 64 { u64::MAX } else { (1u64 << t) - 1 } & !1;
        self.active_t = t;
        let sh = self.sh();
        sh.epoch0.store(u64::MAX, Relaxed);
        fence(Release);
        sh.job_fn.store(f as usize, Relaxed);
        sh.job_data.store(d as *mut (), Relaxed);
        sh.active.store(t, Relaxed);
        let e0 = self.team.as_ref().expect("Team").epoch + 1;
        let sh = self.sh();
        sh.epoch0.store(e0, Release);
    }

    fn detach(&self) {
        let sh = self.sh();
        sh.epoch0.store(u64::MAX, Relaxed);
        fence(Release);
        sh.job_fn.store(0, Relaxed);
        sh.job_data.store(core::ptr::null_mut(), Relaxed);
        sh.active.store(0, Relaxed);
    }

    /// Veröffentlicht die nächste Epoche und weckt (längst) geparkte Beteiligte.
    ///
    /// Ohne Zaun: Ein Zaun hielte den Hauptthread an, bis alle wartenden Kerne die Zeile von `go`
    /// verworfen haben (≈ 30–50 ns je Iteration). Ein Arbeiter, der genau jetzt einschläft, kann die
    /// Epoche deshalb verpassen; das fängt [`Crew::wake_sleepers`] mit Zaun in der Warteschleife des
    /// Hauptthreads ab ([`Squarer::drain`]), bevor jemand ewig wartet.
    fn publish(&mut self) -> u64 {
        let team = self.team.as_mut().expect("Team");
        team.epoch += 1;
        let e = team.epoch;
        let sh = &team.sh;
        for g in &sh.go[1..self.active_t] {
            g.0.store(e, Release);
        }
        self.wake_sleepers(false);
        e
    }

    /// Weckt geparkte Beteiligte. `fenced`: mit Zaun (Dekker-Gegenstück zu `wait_epoch`): Ein
    /// Arbeiter, der die laufende Epoche verpasst hat und parkt, wird hier sicher gesehen.
    fn wake_sleepers(&self, fenced: bool) {
        let team = self.team.as_ref().expect("Team");
        if fenced {
            fence(SeqCst);
        }
        let mut s = team.sh.sleepers.0.load(Relaxed) & self.mask;
        while s != 0 {
            let i = s.trailing_zeros() as usize;
            s &= s - 1;
            team.workers[i - 1].0.unpark();
        }
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(self.t, Relaxed);
        let Some(team) = self.team.take() else { return };
        if team.sh.poisoned.load(Acquire) {
            return; // Team verwerfen (Drop beendet die Arbeiter)
        }
        let surplus = {
            let mut p = lock(&POOL);
            p.push(team);
            if p.len() > MAX_IDLE_TEAMS {
                let i = (0..p.len()).min_by_key(|&i| p[i].workers.len()).unwrap_or(0);
                Some(p.swap_remove(i))
            } else {
                None
            }
        };
        drop(surplus); // außerhalb der Sperre beenden
    }
}

/// Paralleles Quadrieren der drei Orbit-Quadrate über ein ausgeliehenes Team.
///
/// Ablauf je Iteration: `x`, `y` schreiben → [`Squarer::start`] (Arbeiter beginnen) → beliebige
/// Arbeit des Hauptthreads, die `x`, `y` nur liest → [`Squarer::finish`] (eigener Anteil, warten) →
/// Ergebnisse über [`Squarer::outputs`] lesen (und `(|x|+|y|)²` beim Zusammensetzen verändern).
pub(crate) struct Squarer {
    job: Box<SqrJob>,
    crew: Crew,
    /// Veröffentlichte, vom Hauptthread noch nicht abgeschlossene Epoche.
    pending: Option<u64>,
    reducers: Vec<usize>,
}

impl Squarer {
    /// `xy`: `x` und `y` mit je `n + 1` Limbs (führende Null). `main_extra`: Last des Hauptthreads
    /// während der Epoche (Gewichtseinheiten).
    ///
    /// # Safety
    /// `x`, `y` müssen den `Squarer` überleben. Zwischen `start` und `finish` darf niemand sie
    /// schreiben; außerhalb davon gehören sie dem Aufrufer.
    pub(crate) unsafe fn new(plan: SqrPlan, t: usize, xy: [*const u64; 2], main_extra: f64) -> Squarer {
        let mut crew = Crew::new(plan.clamp_threads(t));
        let job = Box::new(SqrJob::new(plan, crew.t, xy, crew.sh().clone(), main_extra));
        crew.attach(job_trampoline, &*job as *const SqrJob as *const (), job.t);
        let mut reducers: Vec<usize> = job.reducer.iter().copied().filter(|&r| r != 0).collect();
        reducers.sort_unstable();
        reducers.dedup();
        Squarer { job, crew, pending: None, reducers }
    }

    /// Threads dieses Jobs (Hauptthread eingeschlossen).
    pub(crate) fn threads(&self) -> usize {
        self.job.t
    }

    /// Ergebnisse `x²`, `y²`, `(|x|+|y|)²` (je `n` Limbs). Gültig zwischen `finish` und `start`.
    pub(crate) fn outputs(&self) -> [*mut u64; 3] {
        self.job.out
    }

    /// Startet die drei Quadrate der aktuellen Eingaben.
    pub(crate) fn start(&mut self) {
        debug_assert!(self.pending.is_none());
        self.pending = Some(self.crew.publish());
    }

    /// Anteil des Hauptthreads, dann warten, bis alle drei Quadrate fertig sind.
    pub(crate) fn finish(&mut self) {
        if !self.drain() {
            panic!("Orbit-Arbeiter abgestürzt");
        }
    }

    /// Wie `finish`, meldet einen Absturz eines Arbeiters aber nur (für `Drop`).
    fn drain(&mut self) -> bool {
        if let Some(e) = self.pending.take() {
            // Warten des Hauptthreads weckt regelmäßig (mit Zaun) Arbeiter, die die Epoche beim
            // Einschlafen verpasst haben (siehe `Crew::publish`).
            let crew = &self.crew;
            let wake = move || crew.wake_sleepers(true);
            let wake: Option<&dyn Fn()> = Some(&wake);
            // SAFETY: Epoche e ist veröffentlicht, Thread 0 ist der Hauptthread.
            unsafe { self.job.run(0, e, wake) };
            for &r in &self.reducers {
                wait_ge(&self.job.sh.done[r].0, 2 * e, wake);
            }
            if self.job.sh.poisoned.load(Acquire) {
                // Nach einem Absturz warten nicht alle aufeinander: alle Beteiligten abwarten,
                // bevor der Job freigegeben wird.
                for u in 1..self.job.t {
                    wait_ge(&self.job.sh.done[u].0, 2 * e, wake);
                }
            }
        }
        !self.job.sh.poisoned.load(Acquire)
    }
}

impl Drop for Squarer {
    fn drop(&mut self) {
        // laufende Epoche abschließen (auch beim Abwickeln einer Panik im Besucher), dann abhängen
        self.drain();
        self.crew.detach();
    }
}

/// Einmalige parallele Quadrierung (Tests): `x`, `y` mit führender Null; Ergebnis `x²`, `y²`,
/// `(x + y)²` mit je `n` Limbs und die genutzte Threadzahl.
#[cfg(test)]
fn par_sqr3(x: &[u64], y: &[u64], t: usize, mode: MulMode, p: &Params, main_extra: f64) -> ([Vec<u64>; 3], usize) {
    let n = x.len() - 1;
    let plan = SqrPlan::new(n, mode, p);
    // SAFETY: x, y leben bis nach dem Drop des Squarer.
    let mut sq = unsafe { Squarer::new(plan, t, [x.as_ptr(), y.as_ptr()], main_extra) };
    sq.start();
    sq.finish();
    // SAFETY: zwischen finish und start gehören die Ergebnisse dem Aufrufer.
    let out = sq.outputs().map(|p| unsafe { core::slice::from_raw_parts(p, n) }.to_vec());
    (out, sq.threads())
}

// ---------------------------------------------------------------------------
// Hardware und Threadwahl

/// Prozessor-Topologie dieses Rechners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuTopology {
    /// Logische Prozessoren, die der Prozess nutzen darf (`available_parallelism`).
    pub logical: usize,
    /// Physische Kerne (höchstens `logical`).
    pub physical: usize,
    /// Kerne der schnellsten Klasse (bei Hybrid-CPUs die P-Kerne, sonst = `physical`).
    pub perf_cores: usize,
    /// true: vom Betriebssystem gelesen; false: Schätzung logische / 2.
    pub detected: bool,
}

/// Topologie (einmal ermittelt).
pub fn cpu_topology() -> CpuTopology {
    static T: OnceLock<CpuTopology> = OnceLock::new();
    *T.get_or_init(detect_topology)
}

fn detect_topology() -> CpuTopology {
    let logical = thread::available_parallelism().map(|n| n.get()).unwrap_or(1).max(1);
    if let Some((cores, perf)) = os_cores() {
        let physical = cores.clamp(1, logical);
        return CpuTopology { logical, physical, perf_cores: perf.clamp(1, physical), detected: true };
    }
    let p = (logical / 2).max(1);
    CpuTopology { logical, physical: p, perf_cores: p, detected: false }
}

/// Ein physischer Kern mit seiner Effizienzklasse (Hybrid-CPUs: P-Kerne haben die höhere).
#[derive(Clone, Copy, Debug)]
struct CoreInfo {
    eff: u8,
}

/// Physische Kerne laut Betriebssystem (einmal gelesen; leer, wenn unbekannt).
fn core_list() -> &'static [CoreInfo] {
    static C: OnceLock<Vec<CoreInfo>> = OnceLock::new();
    C.get_or_init(read_cores)
}

/// Kerne über `GetLogicalProcessorInformationEx(RelationProcessorCore)`.
#[cfg(windows)]
fn read_cores() -> Vec<CoreInfo> {
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let mut len: u32 = 0;
    // SAFETY: Größenabfrage mit Nullpuffer (liefert FALSE und die nötige Länge).
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, core::ptr::null_mut(), &mut len) };
    if len == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: Puffer mit `len` Bytes, 8-Byte-ausgerichtet.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, buf.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX, &mut len)
    };
    if ok == 0 {
        return Vec::new();
    }
    let bytes = (len as usize).min(buf.len() * 8);
    let base = buf.as_ptr() as *const u8;
    let mut off = 0usize;
    let mut v = Vec::new();
    // Einträge variabler Länge: Relationship (i32, +0), Size (u32, +4), dann PROCESSOR_RELATIONSHIP:
    // Flags (u8, +8), EfficiencyClass (u8, +9), …
    while off + 10 <= bytes {
        // SAFETY: off + 10 ≤ bytes; ungeausrichtetes Lesen einzelner Felder.
        let (rel, size, eff) = unsafe {
            let p = base.add(off);
            ((p as *const i32).read_unaligned(), (p.add(4) as *const u32).read_unaligned() as usize, p.add(9).read())
        };
        if size == 0 {
            break;
        }
        if rel == RelationProcessorCore {
            v.push(CoreInfo { eff });
        }
        off += size;
    }
    v
}

#[cfg(not(windows))]
fn read_cores() -> Vec<CoreInfo> {
    Vec::new()
}

/// (Kerne, Kerne der höchsten Effizienzklasse).
fn os_cores() -> Option<(usize, usize)> {
    let c = core_list();
    let top = c.iter().map(|c| c.eff).max()?;
    Some((c.len(), c.iter().filter(|c| c.eff == top).count()))
}

/// Höchstzahl der Threads eines Referenzorbits auf diesem Rechner: physische Kerne − 1 (ein Kern
/// bleibt für Oberfläche, GPU-Treiber und Besucher), mindestens 3, wenn es mindestens 4 logische
/// Prozessoren gibt (bisheriges Verhalten). `FZ_ORBIT_MAX_THREADS` setzt den Wert fest.
pub fn orbit_thread_budget() -> usize {
    if let Some(v) = env_usize("FZ_ORBIT_MAX_THREADS") {
        return v.clamp(1, MAX_THREADS);
    }
    let t = cpu_topology();
    let b = t.physical.saturating_sub(1).max(t.logical.saturating_sub(1).min(3));
    b.clamp(1, MAX_THREADS)
}

/// Threads, die gerade für einen weiteren Orbit frei sind (Budget minus laufende Orbits, ≥ 1).
pub fn available_orbit_threads() -> usize {
    orbit_thread_budget().saturating_sub(ACTIVE.load(Relaxed)).max(1)
}

pub(crate) fn env_usize(name: &str) -> Option<usize> {
    std::env::var(name).ok()?.trim().parse::<usize>().ok().filter(|&v| v > 0)
}

/// Kalibrierte Threadzahlen je Größenklasse (Viertel-Oktaven der Limbzahl) und Modus.
static CAL: Mutex<Vec<(u64, usize)>> = Mutex::new(Vec::new());
/// Serialisiert Kalibrierungen (sie sollen sich nicht gegenseitig stören).
static CAL_RUN: Mutex<()> = Mutex::new(());

fn cal_key(n: usize, mode: MulMode, p: &Params, budget: usize) -> u64 {
    let class = (4.0 * (n.max(1) as f64).log2()).round() as u64;
    let full = (mode == MulMode::Full) as u64;
    let asm = limbs::asm_enabled() as u64;
    class
        | (full << 8)
        | (asm << 9)
        | ((p.mulders_sqr.min(0xffff) as u64) << 10)
        | ((p.mulders_mul.min(0xffff) as u64) << 26)
        | ((budget as u64 & 0xff) << 42)
}

/// Kalibrierte Threadzahl für `n = F + 1` Limbs; misst beim ersten Gebrauch je Größenklasse mit
/// `measure` (gegenseitig ausgeschlossen) und speichert das Ergebnis für die Laufzeit des Programms.
pub(crate) fn calibrated(n: usize, mode: MulMode, p: &Params, budget: usize, measure: impl FnOnce() -> usize) -> usize {
    let key = cal_key(n, mode, p, budget);
    if let Some(&(_, t)) = lock(&CAL).iter().find(|(k, _)| *k == key) {
        return t;
    }
    let _run = lock(&CAL_RUN);
    if let Some(&(_, t)) = lock(&CAL).iter().find(|(k, _)| *k == key) {
        return t;
    }
    let t = measure().clamp(1, MAX_THREADS);
    lock(&CAL).push((key, t));
    t
}

/// Alle bisher kalibrierten Größenklassen `(Klasse, Threads)` (Klasse = round(4·log2 n)), für
/// Statusanzeigen und Messprotokolle.
pub fn calibration_table() -> Vec<(u32, usize)> {
    let mut v: Vec<(u32, usize)> = lock(&CAL).iter().map(|&(k, t)| ((k & 0xff) as u32, t)).collect();
    v.sort_unstable();
    v
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixed::Mul;
    use crate::mul::{DEFAULT_PARAMS, PARAMS_ADX};

    fn rnd(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    /// Zufälliger Betrag mit kleinem Ganzteil (wie im Orbit, |x| < 4), mit führender Null.
    fn input(n: usize, st: &mut u64, kind: u32) -> Vec<u64> {
        let mut v = vec![0u64; n + 1];
        for x in v[1..].iter_mut() {
            *x = match kind {
                0 => u64::MAX,
                1 => 0,
                _ => rnd(st),
            };
        }
        v[n] = if kind == 0 { 3 } else { v[n] % 4 };
        v
    }

    fn expect(n: usize, mode: MulMode, p: &Params, x: &[u64], y: &[u64]) -> [Vec<u64>; 3] {
        let mut m = Mul::new(n - 1, *p, mode);
        let mut s = vec![0u64; n];
        assert!(!limbs::add_n(&mut s, &x[1..], &y[1..]));
        [&x[1..], &y[1..], &s[..]].map(|v| {
            let mut o = vec![0u64; n];
            m.sqr_mag(&mut o, v);
            o
        })
    }

    fn check(n: usize, mode: MulMode, p: &Params, threads: &[usize], st: &mut u64) {
        for (kx, ky) in [(0u32, 1u32), (2, 2), (2, 0), (1, 2)] {
            let x = input(n, st, kx);
            let y = input(n, st, ky);
            let want = expect(n, mode, p, &x, &y);
            for &t in threads {
                for extra in [0.0, 150.0] {
                    let (got, used) = par_sqr3(&x, &y, t, mode, p, extra);
                    for q in 0..3 {
                        assert_eq!(got[q], want[q], "n={n} {mode:?} t={t} (genutzt {used}) q={q} p={p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn plan_matches_sqr_mag_basecase() {
        let mut st = 1;
        for n in (1..40).chain([53, 54, 80, 157, 158]) {
            check(n, MulMode::Short, &PARAMS_ADX, &[1, 2, 3, 4, 5, 6, 7, 9, 12, 16], &mut st);
        }
    }

    #[test]
    fn plan_matches_sqr_mag_full_mode() {
        let mut st = 2;
        for n in [1usize, 2, 3, 5, 17, 33, 70, 200] {
            check(n, MulMode::Full, &PARAMS_ADX, &[1, 2, 3, 5, 8], &mut st);
        }
        // Karatsuba-Knoten schon bei kleinem n
        let small = Params { kara_sqr: 8, ..PARAMS_ADX };
        for n in [16usize, 17, 31, 40, 65] {
            check(n, MulMode::Full, &small, &[1, 3, 4, 7], &mut st);
        }
    }

    #[test]
    fn plan_matches_sqr_mag_mulders() {
        // kleine Schwellen: tiefe Mulders-Bäume (Quadrat und Produkt) mit Karatsuba schon bei kleinem n
        let mut st = 3;
        let small = Params { kara_mul: 8, kara_sqr: 8, toom3_mul: 30, toom3_sqr: 30, mulders_mul: 6, mulders_sqr: 6, beta: 0.7 };
        for n in (6..60).step_by(3).chain([97, 130]) {
            check(n, MulMode::Short, &small, &[1, 2, 3, 4, 6, 7, 10], &mut st);
        }
        for n in [100usize, 101, 140, 230] {
            check(n, MulMode::Short, &DEFAULT_PARAMS, &[2, 3, 5, 9], &mut st);
        }
        // ADX-Schwellen: Mulders ab 400 Limbs (33 kBit = 522 Limbs), Produkt-Mulders im Streifen ab ≈ 572
        for n in [400usize, 522, 600] {
            check(n, MulMode::Short, &PARAMS_ADX, &[1, 3, 7], &mut st);
        }
    }

    #[test]
    fn partition_covers_all_rows_once() {
        for n in [5usize, 17, 54, 158, 522] {
            let plan = SqrPlan::new(n, MulMode::Short, &PARAMS_ADX);
            for t in [1usize, 2, 3, 4, 7, 9, 15] {
                let rows = assign_rows(&plan, &vec![1.0; t]);
                let mut seen = vec![vec![Vec::new(); plan.leaves.len()]; 3];
                for list in &rows {
                    for &(q, li, i0, i1) in list {
                        assert!(i0 < i1);
                        seen[q][li].extend(i0..i1);
                    }
                }
                for q in 0..3 {
                    for (li, l) in plan.leaves.iter().enumerate() {
                        assert_eq!(seen[q][li], (0..l.nrows()).collect::<Vec<_>>(), "n={n} t={t}");
                    }
                }
            }
            // T = 3: genau ein Quadrat je Thread, (|x|+|y|)² beim Hauptthread
            let w = plan.square_weight();
            let rows = assign_rows(&plan, &[w, w, w]);
            assert!(rows[0].iter().all(|r| r.0 == 2) && rows[1].iter().all(|r| r.0 == 0) && rows[2].iter().all(|r| r.0 == 1));
        }
    }

    #[test]
    fn topology_is_plausible() {
        let t = cpu_topology();
        assert!(t.logical >= 1 && t.physical >= 1 && t.physical <= t.logical && t.perf_cores <= t.physical);
        let b = orbit_thread_budget();
        assert!((1..=MAX_THREADS).contains(&b));
        eprintln!("{t:?}, Budget {b}");
    }

    #[test]
    fn team_reuse_and_parking() {
        // mehrere Jobs nacheinander auf demselben Team, dazwischen parken die Arbeiter
        let mut st = 9;
        let n = 40;
        for round in 0..4 {
            let x = input(n, &mut st, 2);
            let y = input(n, &mut st, 2);
            let want = expect(n, MulMode::Short, &PARAMS_ADX, &x, &y);
            let (got, _) = par_sqr3(&x, &y, 3 + round, MulMode::Short, &PARAMS_ADX, 0.0);
            assert_eq!(got, want);
            if round == 1 {
                thread::sleep(Duration::from_millis(5)); // länger als SPIN_PARK
            }
        }
    }

    /// Kern allein (ignoriert, Release): drei Quadrate über den Plan mit T = 1 gegen 3× `sqr_mag`.
    #[test]
    #[ignore]
    fn kernel_cost() {
        let mut st = 5;
        for n in [17usize, 54, 158, 522] {
            let x = input(n, &mut st, 2);
            let y = input(n, &mut st, 2);
            let reps = (4_000_000 / (n * n)).max(50);
            let mut m = Mul::new(n - 1, PARAMS_ADX, MulMode::Short);
            let mut o = vec![0u64; n];
            let mut s = vec![0u64; n];
            let plan = SqrPlan::new(n, MulMode::Short, &PARAMS_ADX);
            // SAFETY: x, y leben länger.
            let mut sq = unsafe { Squarer::new(plan, 1, [x.as_ptr(), y.as_ptr()], 0.0) };
            let (mut best_a, mut best_b) = (f64::INFINITY, f64::INFINITY);
            for _ in 0..9 {
                let t0 = Instant::now();
                for _ in 0..reps {
                    limbs::add_n(&mut s, &x[1..], &y[1..]);
                    m.sqr_mag(&mut o, &x[1..]);
                    m.sqr_mag(&mut o, &y[1..]);
                    m.sqr_mag(&mut o, &s);
                }
                best_a = best_a.min(t0.elapsed().as_secs_f64() / reps as f64 * 1e9);
                let t0 = Instant::now();
                for _ in 0..reps {
                    sq.start();
                    sq.finish();
                }
                best_b = best_b.min(t0.elapsed().as_secs_f64() / reps as f64 * 1e9);
            }
            eprintln!("n={n}: 3× sqr_mag {best_a:.0} ns, Plan T=1 {best_b:.0} ns ({:.2})", best_b / best_a);
        }
    }
}
