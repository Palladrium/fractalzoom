//! Allgemeine Pixelschleife des Deep-Wegs für Referenzsätze mit Hilfswerten (P4 Welle C, WP4b):
//! Klassen K4 (Newton, Halley) und K5 (Nova, Magnet I/II); so gebaut, dass weitere Klassen
//! (K6–K9) nur einen [`GenFormula`]-Typ und einen Arm in der Auswahl brauchen.
//!
//! Herleitung: `docs/herleitung/k4k5-rational.md` §5 (Plan `tiefzoom-alle-formeln.md` §2.3–§2.5).
//!
//! **Pixelzustand** `(δ, Spur t, Index m)` mit dem Vollwert `z = Z^t_m + δ`. Ein Schritt:
//! 1. Ausgang vor dem Schritt (`GenFormula::exit_before`, z. B. Magnet), `max_iter`;
//! 2. `δ ← Δf(Z^t_m, aux^t_m, δ, δc)`, `(t, m) ← Nachfolger` (nächster Index; am Spurende: konstante
//!    Fortsetzung bei Konvergenz, exakte Fortsetzung auf eine andere Spur, Zyklus);
//! 3. Ausgang nach dem Schritt mit `d = |z_{n+1} − z_n|` (konvergente Formeln), Detektor Σ;
//! 4. **Rebasing:**
//!    - Sonderpunkt: Ist `|W + δ| < |δ|` mit `W = Z^t_m − q` (nächster Sonderpunkt dieses Schritts,
//!      relativ genau aus dem Bignum), dann `δ ← W + δ` auf der Spur von `q` (Index mit `Z = q`).
//!      Exakt, weil die Ziel-Spur genau durch `q` läuft (Zhuoran/Heiland-Allen, Plan §2.4);
//!    - bei makroskopischem `δ` zusätzlich alle Sonderpunkte über den Vollwert (Plan §2.4 Punkt 4);
//!    - Spurende ohne Folgewert (Flucht, Länge): `δ ← z − K_0` auf der Spur, deren Startwert `K_0`
//!      am nächsten liegt (makroskopisches δ, exakte Weiterrechnung relativ zu einem Orbit).
//!
//! **Zahlentyp:** Zustand in floatexp; ein Schritt läuft in f64, wenn alle Eingänge im sicheren
//! Bereich liegen (`|·| ∈ [2^-400, 2^400]` oder 0), sonst in floatexp (wie der gemischte Pfad von
//! `deep.rs`). Der Detektorpfad rechnet nur in floatexp.
//!
//! **Detektor Σ** (Plan §2.3): `T ← f_z·T (+ f_c)`, `σ = |T|·s`, Zuwachs `ε|δ|/σ` je Schritt; ruht im
//! Fangbereich (`GenFormula::captured`) und solange das Pixel konvergiert (`d < 10⁻⁴`). Entkommene
//! bzw. konvergierte Pixel mit `Σ > τ` bekommen `APPROX`.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rayon::prelude::*;

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::hp::{cx_f64, cx_fe, fe_of};
use crate::hpstep::{GenSet, TrackEnd};
use crate::paramap::PixelMap;
use crate::render::delta_rational::with_rational;
use crate::render::{TileStats, interior_px};
use crate::types::{OrbitZ, RawImage, RawPixel, flags};

/// Formel der allgemeinen Pixelschleife.
pub trait GenFormula: Send + Sync {
    /// `Δf = f(Z + δ, C + δc) − f(Z, C)` ohne Auslöschung; `aux`: Hilfswerte des Schritts
    /// (`crate::hpstep::HpMap`).
    fn delta<T: Real>(&self, z: Cx<T>, aux: &[Cx<T>], d: Cx<T>, dc: Cx<T>) -> Cx<T>;
    /// Direkter Schritt in f64 (`None`: Division durch 0).
    fn direct(&self, z: Cx<f64>, c: Cx<f64>) -> Option<Cx<f64>>;
    /// `(∂f/∂z, ∂f/∂c)` an der vollen Bahn (Detektor).
    fn deriv(&self, z: Cx<f64>, c: Cx<f64>) -> (Cx<f64>, Cx<f64>);
    /// Ausgang vor dem Schritt (Vollwert `z`, bisherige Schritte `n`).
    fn exit_before(&self, _z: Cx<f64>, _n: u64) -> Option<RawPixel> {
        None
    }
    /// Ausgang nach dem Schritt (neuer Vollwert, Schrittlänge `d = |z_{n+1} − z_n|`).
    fn exit_after(&self, _z: Cx<f64>, _d: f64, _n: u64) -> Option<RawPixel> {
        None
    }
    /// Fangbereich (anziehender Punkt): Der Detektor zählt dort nicht.
    fn captured(&self, _z: Cx<f64>) -> bool {
        false
    }
}

/// Schwelle des Detektors in Pixeln (τ).
pub const DETECT_TAU: f64 = 1e-3;
/// Rundungsfehler je Schritt (einige Dutzend Rundungen à 2^-53 in den rationalen Formeln).
const DETECT_EPS: f64 = 16.0 * 1.1102230246251565e-16;
/// f64-Schritt nur, wenn alle Eingänge in `[2^-SAFE, 2^SAFE]` liegen (oder 0).
const SAFE_LOG2: i64 = 400;
/// Ergebnis eines f64-Schritts unter `2^-480`: in floatexp wiederholen.
const LO64: f64 = f64::from_bits(((1023 - 480) as u64) << 52);
/// Ab diesem |δ| (makroskopisch) werden alle Sonderpunkte über den Vollwert geprüft.
const MACRO_LOG2: f64 = -24.0;

/// Optionen für [`GenericContext::new`].
#[derive(Clone, Copy, Debug, Default)]
pub struct GenericOptions {
    /// Glitch-Detektor Σ (Validierung; nur floatexp).
    pub detect: bool,
    /// Nur floatexp (Tests, Gegenprobe des f64-Wegs).
    pub force_floatexp: bool,
}

/// Rebasing-Kandidat: `(Spur, Index)` mit Wert `Z`.
#[derive(Clone, Copy, Debug)]
struct Cand {
    t: u32,
    m: u32,
    z: Cx<FloatExp>,
    z64: Cx<f64>,
}

/// Alles, was die Pixel eines Bildes brauchen.
pub struct GenericContext {
    formula: crate::formula::FormulaId,
    map: PixelMap,
    set: Arc<GenSet>,
    na: usize,
    /// Bildmitte − Referenzpunkt (Parameterebene: Anteil von `δc`; Julia/K4: von `δz₀`)
    offset_fe: Cx<FloatExp>,
    /// Referenzparameter (Parameterebene `C`, Julia `k`) in f64.
    c_ref: Cx<f64>,
    /// Nova: Relaxation R.
    r: Cx<f64>,
    spacing_fe: FloatExp,
    cos: f64,
    sin: f64,
    w: f64,
    h: f64,
    max_iter: u64,
    detect: bool,
    force_fe: bool,
    /// Ziele beim Spurende ohne Folgewert (Startwerte aller Spuren, Sonderpunkte).
    cands: Vec<Cand>,
    /// Sonderpunkte (f64) mit Ziel (Prüfung bei makroskopischem δ).
    specials: Vec<(Cx<f64>, u32, u32)>,
}

impl GenericContext {
    /// Baut den Kontext für ein Bild aus dem Referenzsatz (Ort = Arbeitsort; K4/K5 haben keine
    /// Parametertransformation).
    pub fn new(frame: &FrameSpec, set: Arc<GenSet>, opts: GenericOptions) -> GenericContext {
        let loc = frame.location;
        let map = if set.julia { PixelMap::Julia } else { PixelMap::Param };
        let refpoint = if set.julia { &set.start } else { set.c.as_ref().expect("Parameter der Parameterebene") };
        let off = refpoint.offset_from(loc);
        let offset_fe = -cx_fe(off);
        let c_ref = set.c.as_ref().map_or(Cx::zero(), |c| {
            let (a, b) = c.to_f64();
            Cx::new(a, b)
        });
        let spacing = loc.spacing(frame.height);
        let (cos, sin) = loc.rotation_cos_sin();
        let mut cands = Vec::new();
        for (t, tr) in set.tracks.iter().enumerate() {
            if tr.z.is_empty() || (tr.z.len() == 1 && tr.end.is_open()) {
                continue;
            }
            cands.push(Cand { t: t as u32, m: 0, z: cx_fe(tr.z[0]), z64: cx_f64(tr.z[0]) });
        }
        let specials = set
            .specials
            .iter()
            .filter(|s| (s.target.0 as usize) < set.tracks.len())
            .map(|s| (cx_f64(s.value), s.target.0, s.target.1))
            .collect();
        GenericContext {
            formula: set.formula,
            map,
            na: set.aux_count,
            offset_fe,
            c_ref,
            r: Cx::new(set.params[0], set.params[1]),
            spacing_fe: fe_of(spacing),
            cos,
            sin,
            w: frame.width as f64,
            h: frame.height as f64,
            max_iter: loc.max_iter,
            detect: opts.detect,
            force_fe: opts.force_floatexp,
            cands,
            specials,
            set,
        }
    }

    /// Referenzsatz.
    pub fn set(&self) -> &Arc<GenSet> {
        &self.set
    }

    /// Zahlentyp für die Statuszeile.
    pub fn number_label(&self) -> &'static str {
        if self.force_fe { "floatexp" } else { "f64/floatexp" }
    }

    #[inline]
    fn rot(&self, x: u32, y: u32) -> (f64, f64) {
        let dx = x as f64 + 0.5 - self.w / 2.0;
        let dy = self.h / 2.0 - (y as f64 + 0.5);
        (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos)
    }

    /// Startwerte `(δz₀, δc)` des Pixels.
    #[inline]
    fn start(&self, x: u32, y: u32) -> (Cx<FloatExp>, Cx<FloatExp>) {
        let (rx, ry) = self.rot(x, y);
        let d = Cx::new(self.spacing_fe.scale(rx), self.spacing_fe.scale(ry));
        match self.map {
            PixelMap::Param => (Cx::zero(), self.offset_fe + d),
            _ => (self.offset_fe + d, Cx::zero()),
        }
    }

    /// Ein Pixel.
    pub fn pixel(&self, x: u32, y: u32) -> RawPixel {
        let mut st = TileStats::default();
        let cancel = AtomicBool::new(false);
        with_rational!(self.formula, self.r, self.c_ref, v => self.run(&v, x, y, self.detect, &mut st, &cancel).0)
            .unwrap_or_else(|| interior_px(self.max_iter))
    }

    /// Ein Pixel mit Detektor: Ergebnis und Fehlerschranke Σ (Pixel).
    pub fn pixel_checked(&self, x: u32, y: u32) -> (RawPixel, f64) {
        let mut st = TileStats::default();
        let cancel = AtomicBool::new(false);
        with_rational!(self.formula, self.r, self.c_ref, v => self.run(&v, x, y, true, &mut st, &cancel))
            .unwrap_or((interior_px(self.max_iter), 0.0))
    }

    /// Nachfolger von `(t, m)`.
    #[inline(always)]
    fn next_idx(&self, t: usize, m: usize) -> (usize, usize) {
        let tr = &self.set.tracks[t];
        if m + 1 < tr.z.len() {
            return (t, m + 1);
        }
        match tr.end {
            TrackEnd::Converged => (t, m),
            TrackEnd::Continue { track, m } => (track as usize, m as usize),
            TrackEnd::Wrap => (t, 0),
            TrackEnd::Escaped | TrackEnd::Length => (t, m),
        }
    }

    /// Steht das Pixel am offenen Ende seiner Spur (kein Folgewert)?
    #[inline(always)]
    fn at_open_end(&self, t: usize, m: usize) -> bool {
        let tr = &self.set.tracks[t];
        tr.end.is_open() && m + 1 >= tr.z.len()
    }

    /// Kann der Schritt bei `(t, m)` in f64 laufen?
    #[inline(always)]
    fn safe64(&self, t: usize, m: usize, d: Cx<FloatExp>, dc_ok: bool) -> bool {
        if self.force_fe || !dc_ok {
            return false;
        }
        let ok = |o: &OrbitZ| {
            (o.re == 0.0 || (o.exp_re as i64).abs() < SAFE_LOG2) && (o.im == 0.0 || (o.exp_im as i64).abs() < SAFE_LOG2)
        };
        let fe_ok = |x: FloatExp| x.is_zero() || x.raw().1.abs() < SAFE_LOG2;
        let tr = &self.set.tracks[t];
        fe_ok(d.re) && fe_ok(d.im) && ok(&tr.z[m]) && tr.aux[m * self.na..(m + 1) * self.na].iter().all(ok)
    }

    /// Bestes Ziel für ein Rebasing am Spurende: Spurstart bzw. Sonderpunkt mit kleinstem `|z − K|`.
    fn nearest_cand(&self, z64: Cx<f64>) -> Option<Cand> {
        self.cands.iter().copied().min_by(|a, b| (z64 - a.z64).norm().total_cmp(&(z64 - b.z64).norm()))
    }

    /// Pixelschleife; Rückgabe Ergebnis und Σ (0 ohne Detektor).
    fn run<F: GenFormula>(&self, f: &F, x: u32, y: u32, detect: bool, st: &mut TileStats, cancel: &AtomicBool) -> (RawPixel, f64) {
        let na = self.na;
        let (dz0, dc) = self.start(x, y);
        let dc64 = Cx::new(dc.re.to_f64(), dc.im.to_f64());
        let dc_ok = dc.re.is_zero() || dc.re.raw().1.abs() < SAFE_LOG2;
        let dc_ok = dc_ok && (dc.im.is_zero() || dc.im.raw().1.abs() < SAFE_LOG2);
        let c64 = self.c_ref + dc64;
        let julia = self.map != PixelMap::Param;
        let max = self.max_iter;
        let mut auxf: Vec<Cx<FloatExp>> = vec![Cx::zero(); na];
        let mut aux64: Vec<Cx<f64>> = vec![Cx::zero(); na];
        let mut t = 0usize;
        let mut m = 0usize;
        let mut d = dz0;
        let mut n = 0u64;
        // Detektor
        let s = self.spacing_fe;
        let eps = FloatExp::from_f64(DETECT_EPS);
        let mut tt = if julia { Cx::<FloatExp>::one() } else { Cx::zero() };
        let mut sigma = FloatExp::zero();
        let fin = |px: RawPixel, sigma: FloatExp| -> (RawPixel, f64) {
            let sg = sigma.to_f64();
            let mut px = px;
            if detect && px.flags & (flags::ESCAPED | flags::CONVERGED) != 0 && !(sg <= DETECT_TAU) {
                px.flags |= flags::APPROX;
            }
            (px, sg)
        };
        let full = |t: usize, m: usize, d: Cx<FloatExp>| -> Cx<f64> {
            let z = cx_fe(self.set.tracks[t].z[m]) + d;
            Cx::new(z.re.to_f64(), z.im.to_f64())
        };
        let mut z64 = full(t, m, d);
        // Rebasing am Start (Spur sofort zu Ende, Sonderpunkt näher als die Referenz)
        self.rebase(&mut t, &mut m, &mut d, z64, st);
        z64 = full(t, m, d);
        let mut guard = 0u32;
        loop {
            if let Some(px) = f.exit_before(z64, n) {
                st.iterations += n;
                return fin(px, sigma);
            }
            if n >= max {
                st.iterations += max;
                st.interior += 1;
                return (interior_px(max), sigma.to_f64());
            }
            guard = guard.wrapping_add(1);
            if guard & 0xFFFF == 0 && is_cancelled(cancel) {
                return (RawPixel { flags: flags::PENDING, ..Default::default() }, 0.0);
            }
            if detect {
                let (fz, fc) = f.deriv(z64, c64);
                let fz = fz.convert::<FloatExp>();
                tt = if julia { fz * tt } else { fz * tt + fc.convert::<FloatExp>() };
            }
            let tr = &self.set.tracks[t];
            let a = &tr.aux[m * na..(m + 1) * na];
            let zr = tr.z[m];
            let (t1, m1) = self.next_idx(t, m);
            let mut done = false;
            if !detect && self.safe64(t, m, d, dc_ok) {
                for (o, v) in aux64.iter_mut().zip(a) {
                    *o = cx_f64(*v);
                }
                let r = f.delta(cx_f64(zr), &aux64, Cx::new(d.re.to_f64(), d.im.to_f64()), dc64);
                let rn = r.norm();
                if rn > LO64 * LO64 && rn.is_finite() {
                    d = r.convert();
                    done = true;
                }
            }
            if !done {
                for (o, v) in auxf.iter_mut().zip(a) {
                    *o = cx_fe(*v);
                }
                d = f.delta(cx_fe(zr), &auxf, d, dc);
            }
            st.steps += 1;
            n += 1;
            t = t1;
            m = m1;
            if !(d.re.is_finite() && d.im.is_finite()) {
                // Division durch 0 (Pixel genau auf einem Pol): wie V1 innen
                st.iterations += n;
                return (interior_px(max), sigma.to_f64());
            }
            let z_new = full(t, m, d);
            let step = (z_new - z64).abs();
            z64 = z_new;
            if let Some(px) = f.exit_after(z64, step, n) {
                st.iterations += n;
                return fin(px, sigma);
            }
            if detect && step >= 1e-4 && !f.captured(z64) {
                let sig = tt.abs() * s;
                if sig.is_zero() {
                    sigma = FloatExp::from_f64(f64::INFINITY);
                } else {
                    sigma = sigma + eps * d.abs() / sig;
                }
            }
            if self.rebase(&mut t, &mut m, &mut d, z64, st) {
                z64 = full(t, m, d);
            }
        }
    }

    /// Rebasing nach einem Schritt (bzw. am Start). Rückgabe: geändert?
    #[inline]
    fn rebase(&self, t: &mut usize, m: &mut usize, d: &mut Cx<FloatExp>, z64: Cx<f64>, st: &mut TileStats) -> bool {
        let mut changed = false;
        let tr = &self.set.tracks[*t];
        // Sonderpunkt dieses Schritts: |W + δ| < |δ| (relativ genau)
        if let Some(sp) = tr.special.get(*m)
            && let Some(&(_, tt, mm)) = self.specials.get(sp.index as usize)
            && (tt as usize, mm as usize) != (*t, *m)
        {
            let w = cx_fe(sp.w) + *d;
            if w.norm() < d.norm() {
                *d = w;
                *t = tt as usize;
                *m = mm as usize;
                st.rebases += 1;
                changed = true;
            }
        }
        // makroskopisches δ: alle Sonderpunkte über den Vollwert
        let dn = d.norm();
        if !changed && dn.log2_abs() > 2.0 * MACRO_LOG2 {
            let dn64 = dn.to_f64();
            let mut best: Option<(f64, u32, u32)> = None;
            for &(q, tt, mm) in &self.specials {
                let e = (z64 - q).norm();
                if e < dn64 && best.is_none_or(|b| e < b.0) && (tt as usize, mm as usize) != (*t, *m) {
                    best = Some((e, tt, mm));
                }
            }
            if let Some((_, tt, mm)) = best {
                let k = cx_fe(self.set.tracks[tt as usize].z[mm as usize]);
                *d = (cx_fe(self.set.tracks[*t].z[*m]) - k) + *d;
                *t = tt as usize;
                *m = mm as usize;
                st.rebases += 1;
                changed = true;
            }
        }
        // Spurende ohne Folgewert: auf den nächsten Spurstart
        if self.at_open_end(*t, *m)
            && let Some(c) = self.nearest_cand(z64)
        {
            *d = (cx_fe(self.set.tracks[*t].z[*m]) - c.z) + *d;
            *t = c.t as usize;
            *m = c.m as usize;
            st.rebases += 1;
            changed = true;
        }
        changed
    }
}

/// Rechnet eine Kachel über den allgemeinen Deep-Weg. Parallel über die Zeilen (rayon-Pool des
/// Aufrufers).
pub fn generic_tile(ctx: &GenericContext, tile: &Tile, cancel: &AtomicBool, progress: Progress<'_>) -> Result<(RawImage, TileStats), Cancelled> {
    let t0 = Instant::now();
    let (ow, oh) = (tile.out_width(), tile.out_height());
    let done = AtomicU64::new(0);
    let rows: Option<Vec<(Vec<RawPixel>, TileStats)>> = with_rational!(ctx.formula, ctx.r, ctx.c_ref, v => {
        (0..oh)
            .into_par_iter()
            .map(|j| {
                let mut st = TileStats::default();
                let mut row = Vec::with_capacity(ow as usize);
                for i in 0..ow {
                    if is_cancelled(cancel) {
                        break;
                    }
                    let (x, y) = tile.frame_pixel(i, j);
                    row.push(ctx.run(&v, x, y, ctx.detect, &mut st, cancel).0);
                    st.pixels += 1;
                }
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                progress(d as f32 / oh.max(1) as f32);
                (row, st)
            })
            .collect()
    });
    if is_cancelled(cancel) {
        return Err(Cancelled);
    }
    let rows = rows.expect("allgemeine Formel");
    let mut img = RawImage { width: ow, height: oh, pixels: Vec::with_capacity((ow * oh) as usize) };
    let mut stats = TileStats::default();
    for (row, st) in rows {
        img.pixels.extend(row);
        stats.add(&st);
    }
    stats.seconds = t0.elapsed().as_secs_f64();
    Ok((img, stats))
}

/// Wurzeln der Newton/Halley-Formeln in der Reihenfolge der Spezifikation (Wurzelindex; leer für
/// Formeln ohne Wurzelliste). Für den GPU-Kern.
pub fn roots_of(f: crate::formula::FormulaId) -> Vec<(f64, f64)> {
    crate::render::delta_rational::roots_f64(f)
}
