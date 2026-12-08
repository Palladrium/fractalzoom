//! CPU-Wahrheit: Pixelschleife aus prototypes/k5-bla/src/render.rs (Perturbation + Rebasing,
//! optional BLA), unverändert bis auf das zusätzliche Feld `frac`.

use std::time::Instant;

use rayon::prelude::*;

use crate::bla::BlaTable;
use crate::hp::ESCAPE_R2;
use crate::num::{Cx, FloatExp, Real};

/// Zähler pro Bild (Summe über alle Pixel).
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub pixels: u64,
    /// logische Iterationen (Fluchtiteration bzw. maxiter für innen)
    pub iters: u64,
    /// ausgeführte Perturbationsschritte
    pub pert: u64,
    /// ausgeführte BLA-Sprünge
    pub bla: u64,
    /// per BLA übersprungene Iterationen
    pub skipped: u64,
    pub rebases: u64,
    pub interior: u64,
    /// Perturbationsschritte nach dem letzten BLA-Sprung bis zur Flucht ("Auslauf")
    pub tail: u64,
    /// Perturbationsschritte mit |z| > 2^-963 (≈1e-290): dort würde f64 statt FloatExp reichen
    pub wide: u64,
}

impl Stats {
    pub fn add(&mut self, o: &Stats) {
        self.pixels += o.pixels;
        self.iters += o.iters;
        self.pert += o.pert;
        self.bla += o.bla;
        self.skipped += o.skipped;
        self.rebases += o.rebases;
        self.interior += o.interior;
        self.tail += o.tail;
        self.wide += o.wide;
    }
}

/// Ergebnis eines Pixels: Fluchtiteration (-1 = innen) und geglättete Iterationszahl.
#[derive(Clone, Copy, Debug)]
pub struct PixelOut {
    pub n: i64,
    pub mu: f32,
    /// mu - n, in f64 gerechnet (mu als f32 verliert ab n > 2^24 den Bruchteil)
    pub frac: f32,
}

#[derive(Clone, Copy)]
pub struct Opts {
    pub maxiter: u64,
    pub rebase: bool,
}

/// Ein Pixel. `orb` = Z_0..Z_N im Pixeltyp, `c` = Abstand des Pixels von der Referenz.
#[inline]
pub fn pixel<T: Real>(orb: &[Cx<T>], bla: Option<&BlaTable<T>>, c: Cx<T>, o: Opts, st: &mut Stats) -> PixelOut {
    let last = orb.len() - 1;
    let esc = T::from_f64(ESCAPE_R2);
    let wide = T::from_mant_exp(1.0, -1926); // (2^-963)²
    let mut z = Cx::<T>::zero();
    let mut zn = T::zero(); // |z|²
    let mut m = 0usize;
    let mut n = 0u64;
    let mut tail = 0u64;
    st.pixels += 1;
    while n < o.maxiter {
        // 1) größter gültiger BLA-Sprung (|z| < R), sonst 2) ein normaler Perturbationsschritt
        let mut jumped = false;
        if let Some(t) = bla {
            if m > 0 {
                if let Some((e, len)) = t.lookup(m, zn, o.maxiter - n) {
                    z = e.a * z + e.b * c;
                    m += len;
                    n += len as u64;
                    st.bla += 1;
                    st.skipped += len as u64;
                    tail = 0;
                    jumped = true;
                }
            }
        }
        if !jumped {
            if zn > wide {
                st.wide += 1;
            }
            // z_{n+1} = (2 Z_m + z_n) z_n + c
            z = (orb[m].mul2() + z) * z + c;
            m += 1;
            n += 1;
            st.pert += 1;
            tail += 1;
        }
        let x = orb[m] + z;
        let xn = x.norm();
        if xn > esc {
            st.iters += n;
            st.tail += tail;
            let xf = xn.to_f64();
            // geglättete Iterationszahl n + 1 - log2(ln|X| / ln R), R = 1000
            let frac = 1.0 - (0.5 * xf.ln() / 1000f64.ln()).log2();
            let mu = n as f64 + frac;
            return PixelOut { n: n as i64, mu: mu as f32, frac: frac as f32 };
        }
        zn = z.norm();
        // Rebasing: näher an 0 als an der Referenz, oder Referenzorbit zu Ende
        if m == last || (o.rebase && xn < zn) {
            z = x;
            zn = xn;
            m = 0;
            st.rebases += 1;
        }
    }
    st.iters += o.maxiter;
    st.interior += 1;
    PixelOut { n: -1, mu: f32::NAN, frac: 0.0 }
}

/// Bildgeometrie wie render.py: Bildhöhe = 4/zoom, Zeile 0 oben.
#[derive(Clone, Copy)]
pub struct View<T> {
    pub width: usize,
    pub height: usize,
    pub spacing: T,
}

impl<T: Real> View<T> {
    #[inline]
    pub fn dc(&self, i: usize, j: usize) -> Cx<T> {
        let x = i as f64 - (self.width as f64 - 1.0) / 2.0;
        let y = (self.height as f64 - 1.0) / 2.0 - j as f64;
        Cx::new(T::from_f64(x) * self.spacing, T::from_f64(y) * self.spacing)
    }
    /// größtes |c| im Bild (halbe Diagonale)
    pub fn c_max(&self) -> T {
        let x = (self.width as f64 - 1.0) / 2.0;
        let y = (self.height as f64 - 1.0) / 2.0;
        T::from_f64((x * x + y * y).sqrt()) * self.spacing
    }
}

pub struct RenderResult {
    /// Pixel der gerechneten Zeilen, zeilenweise
    pub px: Vec<PixelOut>,
    pub rows: Vec<usize>,
    pub stats: Stats,
    pub seconds: f64,
}

/// Höchstens so viele Pixel pro rayon-Aufgabe (bei kleinen Stichproben weniger, damit
/// sich die Last trotz sehr unterschiedlicher Pixelkosten gut verteilt).
const CHUNK: usize = 32;

/// Rechnet die angegebenen Zeilen parallel (rayon, Blöcke zu CHUNK Pixeln).
pub fn render_rows<T: Real>(orb: &[Cx<T>], bla: Option<&BlaTable<T>>, view: &View<T>, rows: &[usize], o: Opts) -> RenderResult {
    let pixels: Vec<(usize, usize)> = rows.iter().flat_map(|&j| (0..view.width).map(move |i| (i, j))).collect();
    let dcs: Vec<Cx<T>> = pixels.iter().map(|&(i, j)| view.dc(i, j)).collect();
    let mut r = render_points(orb, bla, &dcs, o);
    r.rows = rows.to_vec();
    r
}

/// Rechnet beliebige Pixel (Abstände c) parallel.
pub fn render_points<T: Real>(orb: &[Cx<T>], bla: Option<&BlaTable<T>>, dcs: &[Cx<T>], o: Opts) -> RenderResult {
    let t0 = Instant::now();
    let chunk = (dcs.len() / (rayon::current_num_threads() * 16)).clamp(1, CHUNK);
    let parts: Vec<(Vec<PixelOut>, Stats)> = dcs
        .par_chunks(chunk)
        .map(|chunk| {
            let mut st = Stats::default();
            let out: Vec<PixelOut> = chunk.iter().map(|&c| pixel(orb, bla, c, o, &mut st)).collect();
            (out, st)
        })
        .collect();
    let seconds = t0.elapsed().as_secs_f64();
    let mut stats = Stats::default();
    let mut px = Vec::with_capacity(dcs.len());
    for (out, st) in parts {
        px.extend(out);
        stats.add(&st);
    }
    RenderResult { px, rows: Vec::new(), stats, seconds }
}

pub fn render<T: Real>(orb: &[Cx<T>], bla: Option<&BlaTable<T>>, view: &View<T>, o: Opts) -> RenderResult {
    let rows: Vec<usize> = (0..view.height).collect();
    render_rows(orb, bla, view, &rows, o)
}

// ---------------------------------------------------------------------------
// Gemischter Pfad für tiefe Zooms: FloatExp nur wo nötig
// ---------------------------------------------------------------------------

/// Untergrenze für |z|² im f64-Modus: 2^-960 (|z| > 2^-480 ≈ 1e-144). Weit über dem
/// Subnormalbereich, deshalb unterläuft in einem Perturbationsschritt nichts unbemerkt.
const LO64: f64 = f64::from_bits(((1023 - 960) as u64) << 52);

#[inline(always)]
fn fe_of(z: Cx<f64>) -> Cx<FloatExp> {
    Cx::new(FloatExp::from_f64(z.re), FloatExp::from_f64(z.im))
}

/// Wie [`pixel`] für FloatExp, aber Perturbationsschritte mit |z| > 2^-480 laufen in f64:
/// Dort ist c (bei tiefen Zooms in f64 = 0) gegen z vernachlässigbar, und alle Werte liegen
/// im f64-Bereich. BLA-Sprünge und Schritte mit kleinem |z| bleiben in FloatExp. Ist das
/// Ergebnis eines f64-Schritts kleiner als 2^-480, wird der Schritt in FloatExp wiederholt.
pub fn pixel_mixed(
    orb: &[Cx<FloatExp>],
    orb64: &[Cx<f64>],
    bla: Option<&BlaTable<FloatExp>>,
    c: Cx<FloatExp>,
    o: Opts,
    st: &mut Stats,
) -> PixelOut {
    let last = orb.len() - 1;
    let esc = FloatExp::from_f64(ESCAPE_R2);
    let lo = FloatExp::from_f64(LO64);
    let c64 = Cx::new(c.re.to_f64(), c.im.to_f64());
    let mut z = Cx::<FloatExp>::zero();
    let mut zn = FloatExp::zero();
    let mut wide = false; // true: Zustand steckt in z64/zn64
    let mut z64 = Cx::<f64>::zero();
    let mut zn64 = 0.0f64;
    let mut m = 0usize;
    let mut n = 0u64;
    let mut tail = 0u64;
    st.pixels += 1;
    let escaped = |n: u64, xf: f64, tail: u64, st: &mut Stats| {
        st.iters += n;
        st.tail += tail;
        let frac = 1.0 - (0.5 * xf.ln() / 1000f64.ln()).log2();
        let mu = n as f64 + frac;
        PixelOut { n: n as i64, mu: mu as f32, frac: frac as f32 }
    };
    while n < o.maxiter {
        if let Some(t) = bla {
            if m > 0 {
                let znq = if wide { FloatExp::from_f64(zn64) } else { zn };
                if let Some((e, len)) = t.lookup(m, znq, o.maxiter - n) {
                    if wide {
                        z = fe_of(z64);
                        wide = false;
                    }
                    z = e.a * z + e.b * c;
                    m += len;
                    n += len as u64;
                    st.bla += 1;
                    st.skipped += len as u64;
                    tail = 0;
                    let x = orb[m] + z;
                    let xn = x.norm();
                    if xn > esc {
                        return escaped(n, xn.to_f64(), tail, st);
                    }
                    zn = z.norm();
                    if m == last || xn < zn {
                        z = x;
                        zn = xn;
                        m = 0;
                        st.rebases += 1;
                    }
                    if zn > lo {
                        wide = true;
                        z64 = Cx::new(z.re.to_f64(), z.im.to_f64());
                        zn64 = z64.norm();
                    }
                    continue;
                }
            }
        }
        st.pert += 1;
        tail += 1;
        if wide {
            let zz = (orb64[m].mul2() + z64) * z64 + c64;
            let zzn = zz.norm();
            if zzn > LO64 {
                st.wide += 1;
                z64 = zz;
                zn64 = zzn;
                m += 1;
                n += 1;
                let x = orb64[m] + z64;
                let xn = x.norm();
                if xn > ESCAPE_R2 {
                    return escaped(n, xn, tail, st);
                }
                if m == last || xn < zn64 {
                    z64 = x;
                    zn64 = xn;
                    m = 0;
                    st.rebases += 1;
                    if zn64 <= LO64 {
                        z = fe_of(z64);
                        zn = z.norm();
                        wide = false;
                    }
                }
                continue;
            }
            // Ergebnis zu klein für den f64-Modus: Schritt in FloatExp wiederholen
            z = fe_of(z64);
            wide = false;
        }
        z = (orb[m].mul2() + z) * z + c;
        m += 1;
        n += 1;
        let x = orb[m] + z;
        let xn = x.norm();
        if xn > esc {
            return escaped(n, xn.to_f64(), tail, st);
        }
        zn = z.norm();
        if m == last || xn < zn {
            z = x;
            zn = xn;
            m = 0;
            st.rebases += 1;
        }
        if zn > lo {
            wide = true;
            z64 = Cx::new(z.re.to_f64(), z.im.to_f64());
            zn64 = z64.norm();
        }
    }
    st.iters += o.maxiter;
    st.interior += 1;
    PixelOut { n: -1, mu: f32::NAN, frac: 0.0 }
}

/// Ganzes Bild mit [`pixel_mixed`].
pub fn render_mixed(orb: &[Cx<FloatExp>], bla: Option<&BlaTable<FloatExp>>, view: &View<FloatExp>, o: Opts) -> RenderResult {
    let orb64: Vec<Cx<f64>> = orb.iter().map(|z| Cx::new(z.re.to_f64(), z.im.to_f64())).collect();
    let dcs: Vec<Cx<FloatExp>> = (0..view.height).flat_map(|j| (0..view.width).map(move |i| view.dc(i, j))).collect();
    let t0 = Instant::now();
    let chunk = (dcs.len() / (rayon::current_num_threads() * 16)).clamp(1, CHUNK);
    let parts: Vec<(Vec<PixelOut>, Stats)> = dcs
        .par_chunks(chunk)
        .map(|ch| {
            let mut st = Stats::default();
            let out: Vec<PixelOut> = ch.iter().map(|&c| pixel_mixed(orb, &orb64, bla, c, o, &mut st)).collect();
            (out, st)
        })
        .collect();
    let seconds = t0.elapsed().as_secs_f64();
    let mut stats = Stats::default();
    let mut px = Vec::with_capacity(dcs.len());
    for (out, st) in parts {
        px.extend(out);
        stats.add(&st);
    }
    RenderResult { px, rows: (0..view.height).collect(), stats, seconds }
}
