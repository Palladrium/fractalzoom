//! BLA (bilineare Approximation): z_{m+l} ≈ A·z_m + B·c, gültig solange |z_m| < R.
//!
//! Formeln aus den Recherche-Notizen (nicht veröffentlicht; siehe docs/herleitung/bla.md):
//! - Einzelschritt an Referenzindex m:  A = 2·Z_m,  B = 1
//! - Gültigkeitsradius (Form "2024", konform):  R = max{0, ε·|A| − |B|·|c|/|A|}
//!   alternativ "einfach":                       R = ε·|A|          (ohne c-Term)
//! - Verschmelzen x (zuerst), dann y:  A = A_y·A_x,  B = A_y·B_x + B_y,
//!   R = max{0, min{R_x, (R_y − |B_x|·|c|) / |A_x|}}
//!
//! Tabellenaufbau als Binärbaum: Ebene 0 hat einen Eintrag pro Referenziteration m = 1..N-1
//! (m = 0 hat Z = 0 und damit R = 0), Ebene k verschmilzt nicht überlappend je zwei Nachbarn
//! der Ebene k-1 und überspringt 2^k Iterationen, Start bei m = 1 + j·2^k.
//! Ebene 0 wird nie gespeichert: Ein linearer Einzelschritt kostet so viel wie ein exakter
//! Perturbationsschritt. Optional werden weitere untere Ebenen weggelassen (`min_level`).

use rayon::prelude::*;

use crate::num::{Cx, Real};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadiusForm {
    /// R = max{0, ε|A| − |B||c|/|A|}  (mathr deep-zoom page, nicht-konforme Form auf konform reduziert)
    WithC,
    /// R = ε|A|  (nur zum Vergleich)
    Simple,
}

#[derive(Clone, Copy, Debug)]
pub struct BlaParams {
    /// Genauigkeitsziel ε (z. B. 2^-40)
    pub eps: f64,
    /// Unterste gespeicherte Ebene (>= 1). 1 = alle sinnvollen Ebenen.
    pub min_level: usize,
    pub form: RadiusForm,
}

impl BlaParams {
    pub fn new(eps_log2: i32) -> Self {
        BlaParams { eps: 2f64.powi(eps_log2), min_level: 1, form: RadiusForm::WithC }
    }
}

/// Gespeicherter Eintrag: A, B und R² (Vergleich direkt mit |z|², ohne Wurzel).
#[derive(Clone, Copy, Debug)]
pub struct BlaEntry<T> {
    pub a: Cx<T>,
    pub b: Cx<T>,
    pub r2: T,
}

/// Eintrag während des Aufbaus (mit R statt R²).
#[derive(Clone, Copy)]
struct Work<T> {
    a: Cx<T>,
    b: Cx<T>,
    r: T,
}

pub struct BlaTable<T> {
    /// levels[k] = Einträge der Länge 2^k (leer für k < min_level)
    levels: Vec<Vec<BlaEntry<T>>>,
    min_level: usize,
    pub build_seconds: f64,
}

#[inline]
fn single<T: Real>(zm: Cx<T>, eps: T, c_max: T, form: RadiusForm) -> Work<T> {
    let a = zm.mul2();
    let aa = a.abs();
    let r = match form {
        RadiusForm::WithC => {
            if aa > T::zero() { (eps * aa - c_max / aa).max0() } else { T::zero() }
        }
        RadiusForm::Simple => eps * aa,
    };
    Work { a, b: Cx::one(), r }
}

#[inline]
fn merge<T: Real>(x: &Work<T>, y: &Work<T>, c_max: T) -> Work<T> {
    let a = y.a * x.a;
    let b = y.a * x.b + y.b;
    let ax = x.a.abs();
    let bxc = x.b.abs() * c_max;
    let ry = if ax > T::zero() {
        ((y.r - bxc) / ax).max0()
    } else if bxc < y.r {
        x.r // A_x = 0: nach Schritt x ist z = B_x·c, unabhängig von z
    } else {
        T::zero()
    };
    Work { a, b, r: x.r.min(ry) }
}

fn store<T: Real>(w: &[Work<T>]) -> Vec<BlaEntry<T>> {
    w.par_iter().map(|e| BlaEntry { a: e.a, b: e.b, r2: e.r * e.r }).collect()
}

impl<T: Real> BlaTable<T> {
    /// Baut die Tabelle für den Orbit Z_0..Z_N. `c_max` = größtes |c| im Bild (halbe Diagonale).
    pub fn build(orbit: &[Cx<T>], c_max: T, p: &BlaParams) -> BlaTable<T> {
        let t0 = std::time::Instant::now();
        let n = orbit.len() - 1;
        let count0 = n.saturating_sub(1); // Einträge für m = 1..N-1
        let eps = T::from_f64(p.eps);
        let min_level = p.min_level.max(1);
        let mut levels: Vec<Vec<BlaEntry<T>>> = vec![Vec::new()]; // Ebene 0: nie gespeichert
        // Ebene 1 direkt aus Paaren von Einzelschritten (parallel)
        let mut cur: Vec<Work<T>> = (0..count0 / 2)
            .into_par_iter()
            .map(|j| {
                let m = 1 + 2 * j;
                let x = single(orbit[m], eps, c_max, p.form);
                let y = single(orbit[m + 1], eps, c_max, p.form);
                merge(&x, &y, c_max)
            })
            .collect();
        let mut k = 1;
        while !cur.is_empty() {
            levels.push(if k >= min_level { store(&cur) } else { Vec::new() });
            let next: Vec<Work<T>> = (0..cur.len() / 2)
                .into_par_iter()
                .map(|j| merge(&cur[2 * j], &cur[2 * j + 1], c_max))
                .collect();
            cur = next;
            k += 1;
        }
        BlaTable { levels, min_level, build_seconds: t0.elapsed().as_secs_f64() }
    }

    /// Größter gültiger Schritt ab Referenzindex m (>= 1) für |z|² = `zn`, höchstens `max_len` lang.
    /// Die Radien fallen mit der Ebene (R_k <= R_{k-1} durch das min beim Verschmelzen),
    /// deshalb wird von unten gesucht und beim ersten ungültigen abgebrochen.
    #[inline(always)]
    pub fn lookup(&self, m: usize, zn: T, max_len: u64) -> Option<(&BlaEntry<T>, usize)> {
        let j0 = m - 1;
        let mut best = None;
        let mut k = self.min_level;
        while k < self.levels.len() {
            let len = 1usize << k;
            if j0 & (len - 1) != 0 || len as u64 > max_len {
                break;
            }
            let idx = j0 >> k;
            let lvl = &self.levels[k];
            if idx >= lvl.len() {
                break;
            }
            let e = &lvl[idx];
            if !(zn < e.r2) {
                break;
            }
            best = Some((e, len));
            k += 1;
        }
        best
    }

    /// Ebene k (leer für k < min_level)
    pub fn level(&self, k: usize) -> &[BlaEntry<T>] {
        &self.levels[k]
    }

    pub fn entries(&self) -> usize {
        self.levels.iter().map(|l| l.len()).sum()
    }

    pub fn bytes(&self) -> usize {
        self.entries() * std::mem::size_of::<BlaEntry<T>>()
    }

    pub fn num_levels(&self) -> usize {
        self.levels.len()
    }
}
