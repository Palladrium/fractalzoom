//! BLA (bilineare Approximation) für Mandelbrot und Multibrot: `δz_{m+l} ≈ A·δz_m + B·δc`,
//! gültig solange `|δz_m| < R` (Port aus `prototypes/k5-bla/src/bla.rs`).
//!
//! - Einzelschritt an Referenzindex m für `z^d + c`: `A = d·Z_m^{d−1}`, `B = 1`,
//!   `R = max{0, 2ε|Z_m|/(d−1) − |δc|_max/|A|}` (für d = 2: `ε|A| − |δc|/|A|` wie K5).
//! - Verschmelzen (x zuerst, dann y): `A = A_y·A_x`, `B = A_y·B_x + B_y`,
//!   `R = max{0, min{R_x, (R_y − |B_x|·|δc|_max)/|A_x|}}`.
//! - Binärbaum: Ebene k springt `2^k` Iterationen, Einträge starten bei `m = 1 + j·2^k`;
//!   Ebenen unter `min_level` werden nicht gespeichert (K5: Ebene 3 spart ¾ Speicher ohne Zeitverlust).
//!
//! **Betragsformeln und Tricorn** (P5, Entwurf `docs/entwurf/v2-funktionen.md` §2, Herleitung
//! `docs/herleitung/bla.md` §5): Bei festen Vorzeichen ist ein Schritt eine Ähnlichkeitsabbildung
//! mit Spiegelbit, `δz' ≈ a·F(δz) + δc` mit `F = conj` bei gesetztem Bit. Verschmolzen
//! `δz_{m+l} ≈ a·F(δz_m) + p·δc + q·conj(δc)`; der Radius ist zusätzlich durch den Abstand zur
//! Faltung gekappt (`κ·Kappe(Z_m)`, κ = ½), damit kein Vorzeichen innerhalb des Sprungs kippt.
//!
//! Herleitung: `docs/herleitung/bla.md`.

// `!(a <= b)` ist Absicht: NaN und ±inf gelten als entkommen bzw. ungültig.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use rayon::prelude::*;

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

use crate::formula::FormulaId;
use crate::frame::FrameSpec;
use crate::hp::{self, cfexp_from, cx_fe, fe_of, fexp_of};
use crate::reference::{Reference, end_index};
use crate::types::{BlaEntry, BlaTable, Fexp, ReferenceOrbit};

/// Formeln mit BLA: holomorphe Potenzformeln und (P5) alle Betragsformeln und Tricorn-Varianten
/// des Deep-Wegs (Klassen K1/K2).
pub fn supports_bla(f: FormulaId) -> bool {
    hp::family(f).is_some()
}

/// Sicherheitsfaktor κ auf den Abstand zur Faltung (Entwurf §2.2).
pub const FOLD_KAPPA: f64 = 0.5;

/// Linearer Teil eines Schritts am Referenzwert `Z = X + iY` bei festen Vorzeichen (Entwurf §2.1,
/// eigene Herleitung): `L(v) = (σ_x·Re(B·v), σ_y·Im(B·v))` mit `B = d·Z^{d−1}` (bzw. `B = 2Z`).
/// Rückgabe `(a, Spiegelbit, Kappe)` mit `L(v) = a·v` bzw. `a·conj(v)`; Kappe = Abstand zur
/// nächsten Faltung (`None`: keine). `sgn(0) = +1` wie im Zweig `A ≥ 0` von `diffabs`.
pub(crate) fn linear_step(f: FormulaId, z: Cx<FloatExp>) -> (Cx<FloatExp>, bool, Option<FloatExp>) {
    use FormulaId as F;
    let d = hp::power_degree(f) as i32;
    let mut b = z;
    for _ in 2..d {
        b = b * z;
    }
    let b = b.scale(d as f64);
    let (x, y) = (z.re, z.im);
    let sg = |v: FloatExp| if v.is_neg() { -1.0f64 } else { 1.0 };
    let ax = x.abs();
    let ay = y.abs();
    // Abstand zur Diagonalen |X| = |Y|: ||X| − |Y||/√2
    let diag = || (ax - ay).abs().scale(std::f64::consts::FRAC_1_SQRT_2);
    let min = |a: FloatExp, b: FloatExp| if b < a { b } else { a };
    let (sx, sy, cap): (f64, f64, Option<FloatExp>) = match f {
        F::Mandelbrot | F::Multibrot3 | F::Multibrot4 | F::Multibrot5 => (1.0, 1.0, None),
        F::Tricorn | F::Tricorn3 => (1.0, -1.0, None),
        F::BurningShip => (1.0, -sg(x) * sg(y), Some(min(ax, ay))),
        F::PerpendicularMandelbrot => (1.0, -sg(x), Some(ax)),
        F::PerpendicularBurningShip => (1.0, -sg(y), Some(ay)),
        F::Heart => (1.0, sg(x), Some(ax)),
        F::Celtic => (sg(ax - ay), 1.0, Some(diag())),
        F::Buffalo => (sg(ax - ay), -sg(x) * sg(y), Some(min(min(ax, ay), diag()))),
        F::CelticMandelbar => (sg(ax - ay), -1.0, Some(diag())),
        F::PerpendicularCeltic => (sg(ax - ay), -sg(x), Some(min(ax, diag()))),
        F::BurningShip3 => (sg(x), -sg(y), Some(min(ax, ay))),
        other => panic!("{other:?} hat keine BLA"),
    };
    // (σx, σy): (+,+) a = B; (+,−) a = conj(B), Spiegel; (−,+) a = −conj(B), Spiegel; (−,−) a = −B
    let (a, flip) = match (sx > 0.0, sy > 0.0) {
        (true, true) => (b, false),
        (true, false) => (b.conj(), true),
        (false, true) => (-b.conj(), true),
        (false, false) => (-b, false),
    };
    (a, flip, cap)
}

/// Optionen für [`build`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlaOptions {
    /// ε als Zweierlogarithmus.
    pub epsilon_log2: i32,
    /// Unterste gespeicherte Ebene (≥ 1).
    pub min_level: u32,
}

impl BlaOptions {
    /// GPU mit f32-Mantisse (ADR 002, K5): ε = 2^-24.
    pub const GPU_F32: BlaOptions = BlaOptions { epsilon_log2: -24, min_level: 3 };
    /// CPU mit f64-Mantisse (K5): ε = 2^-40.
    pub const CPU_F64: BlaOptions = BlaOptions { epsilon_log2: -40, min_level: 3 };
}

impl Default for BlaOptions {
    fn default() -> Self {
        BlaOptions::CPU_F64
    }
}

/// Größtes `|δc|` eines Bildes bei gegebener Referenz: `|C_ref − Mitte| + halbe Diagonale`.
pub fn dc_max_for(frame: &FrameSpec, reference: &Reference) -> Fexp {
    let off = cx_fe(reference.offset_from(frame.location)).abs();
    hp::fexp_of(off + fe_of(frame.half_diagonal()))
}

#[derive(Clone, Copy)]
struct Work {
    a: Cx<FloatExp>,
    b: Cx<FloatExp>,
    r: FloatExp,
    /// Betragsformeln: Faktor von `conj(δc)` und Spiegelbit (sonst 0 und `false`).
    q: Cx<FloatExp>,
    flip: bool,
}

#[inline]
fn single(z: Cx<FloatExp>, d: i32, eps: FloatExp, c_max: FloatExp) -> Work {
    let mut p = z;
    for _ in 2..d {
        p = p * z;
    }
    let a = p.scale(d as f64);
    let aa = a.abs();
    let r = if aa.is_zero() {
        FloatExp::zero()
    } else {
        // R_lin = 2ε|Z|/(d−1); für d = 2 gleich ε|A|
        let r_lin = (eps * z.abs()).scale(2.0 / (d as f64 - 1.0));
        (r_lin - c_max / aa).max0()
    };
    Work { a, b: Cx::one(), r, q: Cx::zero(), flip: false }
}

/// Einzelschritt einer Betragsformel (oder Tricorn): wie [`single`], dazu Spiegelbit und Kappe
/// `R ≤ κ·Abstand zur Faltung` (Entwurf §2.2).
#[inline]
fn single_abs(f: FormulaId, z: Cx<FloatExp>, d: i32, eps: FloatExp, c_max: FloatExp) -> Work {
    let (a, flip, cap) = linear_step(f, z);
    let aa = a.abs();
    let mut r = if aa.is_zero() {
        FloatExp::zero()
    } else {
        let r_lin = (eps * z.abs()).scale(2.0 / (d as f64 - 1.0));
        (r_lin - c_max / aa).max0()
    };
    if let Some(c) = cap {
        r = r.min(c.scale(FOLD_KAPPA));
    }
    Work { a, b: Cx::one(), r, q: Cx::zero(), flip }
}

/// Verschmelzen mit Spiegelbit (Entwurf §2.3): `x` zuerst, dann `y`.
#[inline]
fn merge_abs(x: &Work, y: &Work, c_max: FloatExp) -> Work {
    let fy = |v: Cx<FloatExp>| if y.flip { v.conj() } else { v };
    let a = y.a * fy(x.a);
    let (b, q) = if y.flip {
        (y.a * x.q.conj() + y.b, y.a * x.b.conj() + y.q)
    } else {
        (y.a * x.b + y.b, y.a * x.q + y.q)
    };
    let ax = x.a.abs();
    // |B_x| = größter Singulärwert von δc ↦ b·δc + q·conj(δc): |b| + |q|
    let bxc = (x.b.abs() + x.q.abs()) * c_max;
    let ry = if !ax.is_zero() {
        ((y.r - bxc) / ax).max0()
    } else if bxc < y.r {
        x.r
    } else {
        FloatExp::zero()
    };
    Work { a, b, r: x.r.min(ry), q, flip: x.flip ^ y.flip }
}

#[inline]
fn merge(x: &Work, y: &Work, c_max: FloatExp) -> Work {
    let a = y.a * x.a;
    let b = y.a * x.b + y.b;
    let ax = x.a.abs();
    let bxc = x.b.abs() * c_max;
    let ry = if !ax.is_zero() {
        ((y.r - bxc) / ax).max0()
    } else if bxc < y.r {
        x.r // A_x = 0: nach Schritt x ist δz = B_x·δc, unabhängig von δz
    } else {
        FloatExp::zero()
    };
    Work { a, b, r: x.r.min(ry), q: Cx::zero(), flip: false }
}

fn store(w: &[Work], len: u32) -> Vec<BlaEntry> {
    w.par_iter()
        .map(|e| BlaEntry {
            a: cfexp_from(e.a.re, e.a.im),
            b: cfexp_from(e.b.re, e.b.im),
            r: fexp_of(e.r),
            len,
            q: cfexp_from(e.q.re, e.q.im),
            flip: e.flip,
        })
        .collect()
}

/// Baut die BLA-Tabelle für einen Referenzorbit und das größte `|δc|` des Bildes
/// ([`dc_max_for`]). `None` für Formeln ohne BLA oder zu kurze Orbits.
/// Läuft parallel im rayon-Pool des Aufrufers.
pub fn build(orbit: &ReferenceOrbit, dc_max: Fexp, opts: &BlaOptions) -> Option<BlaTable> {
    if !supports_bla(orbit.formula) {
        return None;
    }
    let d = hp::power_degree(orbit.formula) as i32;
    let end = end_index(orbit);
    // Einzelschritte m = 1 .. end−1 (der Schritt von end−1 landet am Endindex, dort wird rebased)
    let count0 = end.saturating_sub(1);
    let min_level = opts.min_level.max(1);
    let eps = FloatExp::from_mant_exp(1.0, opts.epsilon_log2 as i64);
    let c_max = fe_of(dc_max);
    // Holomorphe Potenzformeln: wie bisher (bitgleich); sonst mit Spiegelbit und Kappe (P5 §2)
    let conformal = hp::is_power_formula(orbit.formula);
    let f = orbit.formula;
    let one = |m: usize| {
        if conformal { single(cx_fe(orbit.z[m]), d, eps, c_max) } else { single_abs(f, cx_fe(orbit.z[m]), d, eps, c_max) }
    };
    let mg = |x: &Work, y: &Work| if conformal { merge(x, y, c_max) } else { merge_abs(x, y, c_max) };
    let mut levels: Vec<Vec<BlaEntry>> = Vec::new();
    let mut cur: Vec<Work> = (0..count0 / 2)
        .into_par_iter()
        .map(|j| {
            let m = 1 + 2 * j;
            mg(&one(m), &one(m + 1))
        })
        .collect();
    let mut k = 1u32;
    while !cur.is_empty() {
        if k >= min_level {
            levels.push(store(&cur, 1 << k));
        }
        let next: Vec<Work> = (0..cur.len() / 2).into_par_iter().map(|j| mg(&cur[2 * j], &cur[2 * j + 1])).collect();
        cur = next;
        k += 1;
        if k >= 31 {
            break;
        }
    }
    Some(BlaTable { min_level, levels, epsilon_log2: opts.epsilon_log2, dc_max })
}

// ---------------------------------------------------------------------------
// Schrittweiser Bau aus einem Orbit-Strom (P5 §8)

/// BLA-Tabelle schrittweise aus einem Orbit-Präfix bauen (P5, Entwurf §8.1, `crate::stream`):
/// Ein Knoten (Ebene `k`, Start `m`) braucht nur `Z_m … Z_{m+2^k−1}`; er entsteht, sobald sein
/// Bereich vorliegt (Binärzähler über die Ebenen). Einzelschritte `m = 1 … avail−2` (der letzte Wert
/// `Z_{avail−1}` könnte der Endindex sein; dort wird nicht gesprungen). Ergebnis **bitgleich** zu
/// [`build`] für denselben Orbit, dasselbe `|δc|_max` und dieselben Optionen.
pub struct IncrementalBla {
    formula: FormulaId,
    d: i32,
    conformal: bool,
    eps: FloatExp,
    c_max: FloatExp,
    dc_max: Fexp,
    opts: BlaOptions,
    /// Je Ebene `k ≥ 0` (0 = Einzelschritt) ein wartender linker Knoten (gerader Index).
    carry: Vec<Option<Work>>,
    /// Gespeicherte Ebenen `k ≥ min_level` (wie `BlaTable::levels`).
    levels: Vec<Vec<BlaEntry>>,
    /// Je gespeicherter Ebene: Zahl der schon abgeholten Einträge ([`Self::take_new`]).
    taken: Vec<usize>,
    /// Noch nicht verbrauchte Orbitwerte ab Index `base`.
    pending: std::collections::VecDeque<crate::types::OrbitZ>,
    base: usize,
    /// Nächster Einzelschritt.
    next_m: usize,
}

impl IncrementalBla {
    /// `None` für Formeln ohne BLA.
    pub fn new(formula: FormulaId, dc_max: Fexp, opts: &BlaOptions) -> Option<IncrementalBla> {
        if !supports_bla(formula) {
            return None;
        }
        Some(IncrementalBla {
            formula,
            d: hp::power_degree(formula) as i32,
            conformal: hp::is_power_formula(formula),
            eps: FloatExp::from_mant_exp(1.0, opts.epsilon_log2 as i64),
            c_max: fe_of(dc_max),
            dc_max,
            opts: BlaOptions { min_level: opts.min_level.max(1), ..*opts },
            carry: Vec::new(),
            levels: Vec::new(),
            taken: Vec::new(),
            pending: Default::default(),
            base: 0,
            next_m: 1,
        })
    }

    fn single(&self, z: crate::types::OrbitZ) -> Work {
        if self.conformal {
            single(cx_fe(z), self.d, self.eps, self.c_max)
        } else {
            single_abs(self.formula, cx_fe(z), self.d, self.eps, self.c_max)
        }
    }

    fn merge(&self, x: &Work, y: &Work) -> Work {
        if self.conformal { merge(x, y, self.c_max) } else { merge_abs(x, y, self.c_max) }
    }

    /// Fertigen Knoten der Ebene `k` einreihen (Index in Reihenfolge).
    fn put(&mut self, k: usize, w: Work) {
        if k >= 31 {
            return; // wie `build`: höchstens Ebene 30
        }
        if k >= self.opts.min_level as usize {
            let i = k - self.opts.min_level as usize;
            while self.levels.len() <= i {
                self.levels.push(Vec::new());
                self.taken.push(0);
            }
            let e = &store(std::slice::from_ref(&w), 1 << k)[0];
            self.levels[i].push(*e);
        }
        while self.carry.len() <= k {
            self.carry.push(None);
        }
        match self.carry[k].take() {
            None => self.carry[k] = Some(w),
            Some(left) => {
                let up = self.merge(&left, &w);
                self.put(k + 1, up);
            }
        }
    }

    /// Neue Orbitwerte `Z_start …` (lückenlos anschließend); `avail` = Zahl aller Werte danach.
    pub fn push(&mut self, start: usize, values: &[crate::types::OrbitZ]) {
        assert_eq!(start, self.base + self.pending.len(), "Strom nicht lückenlos");
        self.pending.extend(values.iter().copied());
        let avail = self.base + self.pending.len();
        // Einzelschritte m = next_m … avail − 2
        while self.next_m + 2 <= avail {
            let m = self.next_m;
            while self.base < m {
                self.pending.pop_front();
                self.base += 1;
            }
            let w = self.single(self.pending[0]);
            if self.carry.is_empty() {
                self.carry.push(None);
            }
            match self.carry[0].take() {
                None => self.carry[0] = Some(w),
                Some(left) => {
                    let up = self.merge(&left, &w);
                    self.put(1, up);
                }
            }
            self.next_m += 1;
        }
    }

    /// Seit dem letzten Aufruf neue Einträge: `(Ebene ab min_level, erster Index, Einträge)`.
    pub fn take_new(&mut self) -> Vec<(usize, usize, &[BlaEntry])> {
        let mut out = Vec::new();
        for (i, lv) in self.levels.iter().enumerate() {
            let t = self.taken[i];
            if lv.len() > t {
                out.push((i, t, &lv[t..]));
            }
        }
        for (i, lv) in self.levels.iter().enumerate() {
            self.taken[i] = lv.len();
        }
        out
    }

    /// Zahl der Einträge je gespeicherter Ebene.
    pub fn counts(&self) -> Vec<usize> {
        self.levels.iter().map(|l| l.len()).collect()
    }

    pub fn min_level(&self) -> u32 {
        self.opts.min_level
    }

    /// Tabelle des bisherigen Präfixes (am Ende des Stroms gleich [`build`]).
    pub fn table(&self) -> BlaTable {
        BlaTable { min_level: self.opts.min_level, levels: self.levels.clone(), epsilon_log2: self.opts.epsilon_log2, dc_max: self.dc_max }
    }
}

// ---------------------------------------------------------------------------
// CPU-Form der Tabelle (R² statt R, im Pixel-Zahlentyp)

#[derive(Clone, Copy, Debug)]
pub(crate) struct FastEntry<T> {
    pub a: Cx<T>,
    pub b: Cx<T>,
    pub r2: T,
    /// Faktor von `conj(δc)` (nur Betragsformeln, sonst 0 und `has_q = false`).
    pub q: Cx<T>,
    pub has_q: bool,
    /// Spiegelbit: `a` wirkt auf `conj(δz)`.
    pub flip: bool,
}

impl<T: Real> FastEntry<T> {
    /// Sprung `δz ← a·F(δz) + b·δc (+ q·conj(δc))`. Für holomorphe Formeln (`flip = false`,
    /// `has_q = false`) genau `a·δz + b·δc` wie bisher (bitgleich).
    #[inline(always)]
    pub fn apply(&self, z: Cx<T>, dc: Cx<T>) -> Cx<T> {
        let zz = if self.flip { z.conj() } else { z };
        let r = self.a * zz + self.b * dc;
        if self.has_q { r + self.q * dc.conj() } else { r }
    }

    /// `|a|²` als floatexp (Innenerkennung: `|D|² ← |a|²·|D|²`).
    #[inline(always)]
    pub fn a_norm_fe(&self) -> FloatExp {
        self.a.convert::<FloatExp>().norm()
    }
}

/// BLA-Tabelle im Pixel-Zahlentyp (`f64` oder `FloatExp`).
pub(crate) struct FastBla<T> {
    /// levels[i] hat Sprunglänge 2^(min_level + i)
    levels: Vec<Vec<FastEntry<T>>>,
    min_level: u32,
}

impl<T: Real> FastBla<T> {
    pub fn from_table(t: &BlaTable) -> FastBla<T> {
        let conv = |c: crate::types::CFexp| -> Cx<T> {
            let v = cx_fe(c);
            Cx::new(T::from_mant_exp(v.re.to_mant_exp().0, v.re.to_mant_exp().1), T::from_mant_exp(v.im.to_mant_exp().0, v.im.to_mant_exp().1))
        };
        let levels = t
            .levels
            .par_iter()
            .map(|lvl| {
                lvl.iter()
                    .map(|e| {
                        let r = fe_of(e.r);
                        let r2 = r * r;
                        let (m, ex) = r2.to_mant_exp();
                        let a = conv(e.a);
                        let b = conv(e.b);
                        let q = conv(e.q);
                        let r2 = T::from_mant_exp(m, ex);
                        // f64: nicht darstellbare Koeffizienten machen den Eintrag ungültig
                        let finite = a.re.to_f64().is_finite()
                            && a.im.to_f64().is_finite()
                            && b.re.to_f64().is_finite()
                            && b.im.to_f64().is_finite()
                            && q.re.to_f64().is_finite()
                            && q.im.to_f64().is_finite();
                        let valid = finite || T::NAME != "f64";
                        FastEntry {
                            a,
                            b,
                            r2: if valid { r2 } else { T::zero() },
                            q,
                            has_q: !e.q.is_zero(),
                            flip: e.flip,
                        }
                    })
                    .collect()
            })
            .collect();
        FastBla { levels, min_level: t.min_level }
    }

    /// Größter gültiger Sprung ab Referenzindex `m ≥ 1` für `|δz|² = zn`, höchstens `max_len` lang.
    /// Die Radien fallen mit der Ebene (`R_k ≤ R_{k−1}` durch das min beim Verschmelzen), deshalb
    /// wird von unten gesucht und beim ersten ungültigen abgebrochen.
    #[inline(always)]
    pub fn lookup(&self, m: usize, zn: T, max_len: u64) -> Option<(&FastEntry<T>, usize)> {
        let j0 = m - 1;
        let mut best = None;
        for (i, lvl) in self.levels.iter().enumerate() {
            let k = self.min_level as usize + i;
            let len = 1usize << k;
            if j0 & (len - 1) != 0 || len as u64 > max_len {
                break;
            }
            let idx = j0 >> k;
            if idx >= lvl.len() {
                break;
            }
            let e = &lvl[idx];
            if !(zn < e.r2) {
                break;
            }
            best = Some((e, len));
        }
        best
    }
}

/// Speicherbedarf einer Tabelle in Byte (Vertragsform).
pub fn table_bytes(t: &BlaTable) -> usize {
    t.levels.iter().map(|l| l.len()).sum::<usize>() * std::mem::size_of::<BlaEntry>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;
    use crate::hp::RefPoint;
    use crate::location::Location;
    use crate::reference::{OrbitOptions, PeriodStop, compute};
    use std::sync::atomic::AtomicBool;

    /// Ein Sprung muss das Ergebnis von `len` exakten Perturbationsschritten auf ε genau treffen.
    #[test]
    fn jumps_match_perturbation_steps() {
        for f in [FormulaId::Mandelbrot, FormulaId::Multibrot3] {
            let mut loc = Location::from_decimal(f, "-0.7436438870371507791773", "0.1318259042053297501988", 60.0).unwrap();
            if f == FormulaId::Multibrot3 {
                loc = Location::from_decimal(f, "0.3849001794597505", "0.0000000001", 100.0).unwrap();
            }
            loc.max_iter = 20_000;
            let frame = FrameSpec::new(&loc, 64, 36);
            let cancel = AtomicBool::new(false);
            let r = compute(f, &RefPoint::center_of(&loc), &loc, &OrbitOptions { stop: PeriodStop::None, ..OrbitOptions::new(20_000) }, &cancel, &no_progress)
                .unwrap();
            let dcm = dc_max_for(&frame, &r);
            let t = build(&r.orbit, dcm, &BlaOptions { epsilon_log2: -40, min_level: 1 }).unwrap();
            assert!(!t.levels.is_empty());
            let fast = FastBla::<FloatExp>::from_table(&t);
            let d = hp::power_degree(f) as i32;
            // pixel at the corner: dc = dc_max-ish
            let dc = Cx::new(fe_of(dcm).scale(0.7), fe_of(dcm).scale(-0.7));
            let z: Vec<Cx<FloatExp>> = r.orbit.z.iter().map(|&c| cx_fe(c)).collect();
            let mut checked = 0;
            for m in [1usize, 3, 9, 17, 33, 129] {
                if m + 2 >= z.len() {
                    continue;
                }
                // start δz with |δz| well inside the smallest radius of the first level
                let e0 = &fast.levels[0][(m - 1) / 2];
                let r0 = e0.r2.sqrt();
                if r0.is_zero() {
                    continue;
                }
                let dz0 = Cx::new(r0.scale(0.3), r0.scale(0.2));
                let Some((e, len)) = fast.lookup(m, dz0.norm(), u64::MAX) else { continue };
                let mut dz = dz0;
                for k in 0..len {
                    let zm = z[m + k];
                    // exact delta of z^d + c: Σ_{j=1..d} C(d,j) Z^{d−j} δz^j + δc (Horner)
                    let binom = |n: i32, j: i32| (1..=j).fold(1.0, |acc, i| acc * (n - j + i) as f64 / i as f64);
                    let zpow = |e: i32| (0..e).fold(Cx::<FloatExp>::one(), |acc, _| acc * zm);
                    let mut h = Cx::<FloatExp>::one(); // coefficient of δz^d
                    for j in (1..d).rev() {
                        h = zpow(d - j).scale(binom(d, j)) + dz * h;
                    }
                    dz = dz * h + dc;
                }
                let approx = e.a * dz0 + e.b * dc;
                let err = (approx - dz).abs();
                let scale = dz.abs();
                assert!(err.log2_abs() <= scale.log2_abs() - 20.0, "{f:?} m={m} len={len}: err {err:?} vs {scale:?}");
                checked += 1;
            }
            assert!(checked >= 2, "{f:?}: too few jumps checked");
        }
    }
}

#[cfg(test)]
mod tests_abs {
    //! P5 §2.6, Abnahme 1: Sprünge der Betragsformeln und Tricorn-Varianten gegen exakte
    //! Perturbationsschritte (ε = 2^-40 → Fehler ≤ 2^-20 relativ), dazu: kein Sprung über eine Faltung.
    use super::*;
    use crate::frame::no_progress;
    use crate::hp::RefPoint;
    use crate::location::Location;
    use crate::reference::{OrbitOptions, compute};
    use std::sync::atomic::AtomicBool;

    /// Abseits der Achsen (validate.rs, Zoom 2^33): Formel, Re, Im.
    const SPOTS: [(FormulaId, &str, &str); 11] = [
        (FormulaId::Tricorn, "0.6455844706821222570599229806075", "1.0556278759958569112002429909122"),
        (FormulaId::Tricorn3, "-0.6616535671745186234493836250168", "0.8585397579051831824430388132672"),
        (FormulaId::BurningShip, "-0.779264140629218769664810525587", "0.6335787729825204594595152047328"),
        (FormulaId::BurningShip3, "0.0985535713671534285984289749341", "-1.1601235244285178843734552195849"),
        (FormulaId::Celtic, "-1.288709210093926562519573783141", "0.1525224226492422799424301578394"),
        (FormulaId::Buffalo, "-1.1841445091283984402624918823413", "0.982970485091209488494402055736"),
        (FormulaId::PerpendicularMandelbrot, "-0.2534810937251205327379401176231", "0.7242883322415529146906028865758"),
        (FormulaId::PerpendicularBurningShip, "-0.7283776313480404126162964449684", "-0.5768518282307519609560895846712"),
        (FormulaId::Heart, "-0.0440193892215136663086880827831", "0.2658730877770318262997874138344"),
        (FormulaId::CelticMandelbar, "-1.2461134841182719249406492307744", "0.1297342677911122811130615184806"),
        (FormulaId::PerpendicularCeltic, "-0.3448634468156982293172521180664", "1.0505569172954119481791217403662"),
    ];

    /// Exakte Perturbationsschritte `δz ← Delta(Z_k, δz, δc)` in floatexp.
    fn exact(f: FormulaId, z: &[Cx<FloatExp>], m: usize, len: usize, dz0: Cx<FloatExp>, dc: Cx<FloatExp>) -> Cx<FloatExp> {
        let mut dz = dz0;
        for k in 0..len {
            dz = crate::render::delta::with_delta!(f, D => <D as crate::render::delta::Delta>::step(z[m + k], dz, dc));
        }
        dz
    }

    #[test]
    fn abs_jumps_match_perturbation_steps() {
        for (f, re, im) in SPOTS {
            let mut loc = Location::from_decimal(f, re, im, 60.0).unwrap();
            loc.max_iter = 20_000;
            let frame = FrameSpec::new(&loc, 64, 36);
            let cancel = AtomicBool::new(false);
            let r = compute(f, &RefPoint::center_of(&loc), &loc, &OrbitOptions::new(20_000), &cancel, &no_progress).unwrap();
            let dcm = dc_max_for(&frame, &r);
            let t = build(&r.orbit, dcm, &BlaOptions { epsilon_log2: -40, min_level: 1 }).expect("Tabelle");
            let fast = FastBla::<FloatExp>::from_table(&t);
            let z: Vec<Cx<FloatExp>> = r.orbit.z.iter().map(|&c| cx_fe(c)).collect();
            let mut checked = 0;
            let mut flips = 0;
            for (i, dc) in [(0.7, -0.7), (-0.3, 0.9), (0.95, 0.2)].into_iter().enumerate() {
                let dc = Cx::new(fe_of(dcm).scale(dc.0), fe_of(dcm).scale(dc.1));
                for m in [1usize, 3, 9, 17, 33, 65, 129, 257, 1025] {
                    if m + 2 >= z.len() || fast.levels.is_empty() {
                        continue;
                    }
                    let e0 = &fast.levels[0][(m - 1) / 2];
                    let r0 = e0.r2.sqrt();
                    if r0.is_zero() {
                        continue;
                    }
                    let dz0 = Cx::new(r0.scale(0.3 - 0.1 * i as f64), r0.scale(0.2));
                    let Some((e, len)) = fast.lookup(m, dz0.norm(), u64::MAX) else { continue };
                    let want = exact(f, &z, m, len, dz0, dc);
                    let got = e.apply(dz0, dc);
                    let err = (got - want).abs();
                    assert!(
                        err.log2_abs() <= want.abs().log2_abs() - 20.0,
                        "{f:?} m={m} len={len}: Fehler 2^{:.1} bei |δz| 2^{:.1}",
                        err.log2_abs(),
                        want.abs().log2_abs()
                    );
                    flips += usize::from(e.flip);
                    checked += 1;
                }
            }
            assert!(checked >= 6, "{f:?}: zu wenige Sprünge geprüft ({checked})");
            // (Tricorn spiegelt in jedem Schritt; gespeicherte Sprünge haben Länge 2^k, k ≥ 1, und
            // spiegeln deshalb nie – das Bit zählt bei den Betragsformeln mit wechselnden Vorzeichen.)
            let _ = flips;
        }
    }

    /// Referenz auf der reellen Achse (Burning Ship, Im C = 0): `Y_m = 0` für alle m, also Kappe 0 –
    /// kein Eintrag darf einen Radius > 0 haben (die Faltung liegt mitten im Bild).
    #[test]
    fn no_jump_across_the_axis() {
        let f = FormulaId::BurningShip;
        let mut loc = Location::from_decimal(f, "-1.7626", "0", 40.0).unwrap();
        loc.max_iter = 5000;
        let frame = FrameSpec::new(&loc, 64, 36);
        let cancel = AtomicBool::new(false);
        let r = compute(f, &RefPoint::center_of(&loc), &loc, &OrbitOptions::new(5000), &cancel, &no_progress).unwrap();
        let t = build(&r.orbit, dc_max_for(&frame, &r), &BlaOptions { epsilon_log2: -40, min_level: 1 }).expect("Tabelle");
        let n: usize = t.levels.iter().map(|l| l.len()).sum();
        assert!(n > 0);
        assert!(t.levels.iter().flatten().all(|e| e.r.m == 0.0), "Sprung über die Achse");
        // Einzelschritt: Kappe = min(|X|, |Y|)
        let (_, _, cap) = linear_step(f, Cx::new(FloatExp::from_f64(-0.5), FloatExp::from_f64(1e-30)));
        assert_eq!(cap.unwrap().to_f64(), 1e-30);
    }
}

#[cfg(test)]
mod tests_incremental {
    use super::*;
    use crate::frame::no_progress;
    use crate::hp::RefPoint;
    use crate::location::Location;
    use crate::reference::{OrbitOptions, compute};
    use std::sync::atomic::AtomicBool;

    /// P5 §8: schrittweiser Bau in Blöcken unterschiedlicher Größe = Bau am Stück (bitgleich).
    #[test]
    fn incremental_equals_batch() {
        for (f, re, im) in [
            (FormulaId::Mandelbrot, "-0.7436438870371507791773", "0.1318259042053297501988"),
            (FormulaId::BurningShip, "-0.779264140629218769664810525587", "0.6335787729825204594595152047328"),
        ] {
            let mut loc = Location::from_decimal(f, re, im, 60.0).unwrap();
            loc.max_iter = 30_000;
            let frame = FrameSpec::new(&loc, 64, 36);
            let cancel = AtomicBool::new(false);
            let r = compute(f, &RefPoint::center_of(&loc), &loc, &OrbitOptions::new(30_000), &cancel, &no_progress).unwrap();
            let dcm = dc_max_for(&frame, &r);
            let opts = BlaOptions { epsilon_log2: -36, min_level: 3 };
            let batch = build(&r.orbit, dcm, &opts).unwrap();
            for chunk in [1usize, 7, 1000, 1 << 14] {
                let mut inc = IncrementalBla::new(f, dcm, &opts).unwrap();
                let mut start = 0;
                let mut taken = vec![0usize; 0];
                for c in r.orbit.z.chunks(chunk) {
                    inc.push(start, c);
                    start += c.len();
                    for (lv, first, e) in inc.take_new() {
                        while taken.len() <= lv {
                            taken.push(0);
                        }
                        assert_eq!(first, taken[lv]);
                        taken[lv] += e.len();
                    }
                }
                let t = inc.table();
                assert_eq!(t.levels.len(), batch.levels.len(), "{f:?} Block {chunk}: Ebenen");
                for (a, b) in t.levels.iter().zip(&batch.levels) {
                    assert_eq!(a, b, "{f:?} Block {chunk}: Einträge");
                }
                assert_eq!(taken, inc.counts());
            }
        }
    }
}
