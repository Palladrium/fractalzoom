//! Deep-Weg der transzendenten Klasse K7 (P4-C2): Sinus, cosh, Exponential, Potenzturm, Glynn,
//! Newton sin, Collatz – Delta-Formeln und Pixelschleife über den Referenzsatz [`GenSet`] (Spuren
//! und Hilfswerte aus `crate::hp_trans`).
//!
//! Herleitung: `docs/herleitung/k7-transzendent.md` (Plan `tiefzoom-alle-formeln.md` §2.1, §2.4,
//! §2.5, §4.2, §4.6).
//!
//! **Delta-Formeln** (Hilfswerte aus dem Bignum, relativ genau; `sin δ = δ·sinc δ`,
//! `cos δ − 1 = −2 sin²(δ/2)`, `sinh δ = δ·sinc(iδ)`, `cosh δ − 1 = 2 sinh²(δ/2)`):
//!
//! | Formel | δ' |
//! |---|---|
//! | Sinus `c·sin z` | `C·Δs + δc·(sin Z + Δs)`, `Δs = cos Z·sin δ + sin Z·(cos δ − 1)` |
//! | cosh `cosh z + c` | `sinh Z·sinh δ + cosh Z·(cosh δ − 1) + δc` |
//! | Exponential `c·e^z` | `e^Z·(c·expm1 δ + δc)`, `c = C + δc` |
//! | Glynn `z^e + c` | `Z^e·expm1(e·(log1p(δ/Z) + 2πik))`; bei `Z = 0`: `δ^e` |
//! | Newton sin `z − tan z` | `δ − sin δ·(1/cos²Z)/(1 − tan Z·sin δ + (cos δ − 1))` |
//! | Collatz | `(7δ − 5δ·cos πz − (2 + 5Z)·Δc)/4`, `Δc = −sin πZ·sin πδ + cos πZ·(cos πδ − 1)` |
//!
//! **Rebasing** auf die Orbits der singulären Werte (Plan §2.4):
//! - Sinus: kritische Punkte `q_k = π/2 + kπ`, `c·sin(q_k + w) = ±c·sin(π/2 + w)`. Weil die Flucht
//!   `|Im z| > 50` und die Dynamik ungerade sind, genügt **ein** kritischer Orbit ohne Vorzeichenbit:
//!   Ist `|w| < |δ|` (`w = W + δ` modulo π, `W = Z − q_k` aus dem Bignum) oder endet die Spur, dann
//!   `δ ← w` auf dem Orbit von π/2 (`m = 0`).
//! - cosh: `q_k = iπk`, `cosh(iπk + w) = (−1)^k cosh w`: gerades k → Orbit von 0, ungerades k →
//!   Orbit von iπ (zwei kritische Spuren).
//! - Exponential, Potenzturm, Glynn: Orbit von 0 (asymptotischer Wert bzw. kritischer Punkt),
//!   `|Z + δ| < |δ|` → `δ ← Z + δ`. Exponential mit `Re δ < −0,7`: Vollwert multiplikativ
//!   `c·e^Z·e^δ` (relativ genau) und sofort Rebasing (Plan §4.6, „Zusatzregel“).
//! - Newton sin, Collatz: kein Rebasing-Ziel; am Spurende direkt in f64 (Plan §2.5, PtD), Detektor.
//!
//! **Potenzturm** (Plan §4.2): Exponential im Raum `λ = Log c`, Pixel `δλ = log1p(δp/P) + 2πik +
//! (Log P − Λ_ref)`; Flucht über `|z| = |u/λ| > 10¹⁰` bzw. `Re u > 50`, Zählung um eins versetzt.
//!
//! **Zahlentyp:** f64, solange der Pixelabstand ≥ 2^-400 (Julia-Modus 2^-300) ist, sonst floatexp;
//! wird ein f64-Schritt unendlich (Hilfswert außerhalb des f64-Bereichs), rechnet das Pixel in
//! floatexp neu. Detektor Σ (Plan §2.3) nur in floatexp.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rayon::prelude::*;

use fz_num::Cx;
use fz_num::RealFn;
use fz_num::floatexp::{FloatExp, Real};
use fz_num::floatexp_fn::{ccos, cexp, cexpm1, clog, clog1p, csin, csinc};

use crate::formula::FormulaId;
use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::hp::{RefPoint, cx_f64, cx_fe, fe_of};
use crate::hpstep::{GenSet, TrackEnd};
use crate::location::fixed_pair_to_cfexp;
use crate::render::{TileStats, interior_px, sat_u32, smooth_frac};
use crate::types::{RawImage, RawPixel, TrackKind, flags};

/// Schwelle des Detektors in Pixeln (τ).
pub const DETECT_TAU: f64 = 1e-3;
/// Rundungsfehler je Schritt (einige Dutzend Rundungen à 2^-53 in Transzendenten und Produkten).
const DETECT_EPS: f64 = 16.0 * 1.1102230246251565e-16;
/// Konvergenzschwelle der Newton-Formeln (f64, `formeln.md` §1.3).
const EPS_CONV: f64 = 1e-9;
/// Ab `|δ|² > MACRO2·max(1, |Z|²)` rechnet ein Schritt direkt (makroskopisch, Plan §2.5).
const MACRO2: f64 = 1.0 / 1048576.0;

/// Formelart der Schleife.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Sine,
    Cosh,
    Exp,
    Tetra,
    Glynn,
    NewtonSin,
    Collatz,
}

impl Kind {
    fn of(f: FormulaId) -> Option<Kind> {
        Some(match f {
            FormulaId::Sine => Kind::Sine,
            FormulaId::Cosh => Kind::Cosh,
            FormulaId::Exp => Kind::Exp,
            FormulaId::Tetration => Kind::Tetra,
            FormulaId::Glynn => Kind::Glynn,
            FormulaId::NewtonSin => Kind::NewtonSin,
            FormulaId::Collatz => Kind::Collatz,
            _ => return None,
        })
    }
}

/// Optionen für [`TransContext::new`].
#[derive(Clone, Copy, Debug, Default)]
pub struct TransOptions {
    /// Glitch-Detektor Σ (Validierung; floatexp).
    pub detect: bool,
    /// Nur floatexp (Tests, Gegenprobe des f64-Wegs).
    pub force_floatexp: bool,
}

/// Eine vorbereitete Spur: Orbit und Hilfswerte in f64 und floatexp.
struct Prep {
    z: Vec<Cx<FloatExp>>,
    z64: Vec<Cx<f64>>,
    a: Vec<Cx<FloatExp>>,
    a64: Vec<Cx<f64>>,
    end: TrackEnd,
}

/// Zahltyp der Schleife (f64 oder floatexp).
trait Num: RealFn {
    fn zv(p: &Prep, m: usize) -> Cx<Self>;
    fn av(p: &Prep, i: usize) -> Cx<Self>;
    fn of_fe(x: Cx<FloatExp>) -> Cx<Self>;
    fn of64(x: Cx<f64>) -> Cx<Self>;
}

impl Num for f64 {
    #[inline(always)]
    fn zv(p: &Prep, m: usize) -> Cx<f64> {
        p.z64[m]
    }
    #[inline(always)]
    fn av(p: &Prep, i: usize) -> Cx<f64> {
        p.a64[i]
    }
    #[inline(always)]
    fn of_fe(x: Cx<FloatExp>) -> Cx<f64> {
        Cx::new(x.re.to_f64(), x.im.to_f64())
    }
    #[inline(always)]
    fn of64(x: Cx<f64>) -> Cx<f64> {
        x
    }
}

impl Num for FloatExp {
    #[inline(always)]
    fn zv(p: &Prep, m: usize) -> Cx<FloatExp> {
        p.z[m]
    }
    #[inline(always)]
    fn av(p: &Prep, i: usize) -> Cx<FloatExp> {
        p.a[i]
    }
    #[inline(always)]
    fn of_fe(x: Cx<FloatExp>) -> Cx<FloatExp> {
        x
    }
    #[inline(always)]
    fn of64(x: Cx<f64>) -> Cx<FloatExp> {
        x.convert()
    }
}

#[inline(always)]
fn to64<T: Real>(z: Cx<T>) -> Cx<f64> {
    Cx::new(z.re.to_f64(), z.im.to_f64())
}

#[inline(always)]
fn finite(z: Cx<f64>) -> bool {
    z.re.is_finite() && z.im.is_finite()
}

/// `i·z`
#[inline(always)]
fn ci<T: Real>(z: Cx<T>) -> Cx<T> {
    Cx::new(-z.im, z.re)
}

/// `sin δ = δ·sinc δ` (relativ genau)
#[inline(always)]
fn sin_d<T: RealFn>(d: Cx<T>) -> Cx<T> {
    d * csinc(d)
}

/// `cos δ − 1 = −2 sin²(δ/2)` (relativ genau)
#[inline(always)]
fn cosm1_d<T: RealFn>(d: Cx<T>) -> Cx<T> {
    let s = sin_d(d.scale(0.5));
    (s * s).scale(-2.0)
}

/// `sinh δ = δ·sinc(iδ)`
#[inline(always)]
fn sinh_d<T: RealFn>(d: Cx<T>) -> Cx<T> {
    d * csinc(ci(d))
}

/// `cosh δ − 1 = 2 sinh²(δ/2)`
#[inline(always)]
fn coshm1_d<T: RealFn>(d: Cx<T>) -> Cx<T> {
    let s = sinh_d(d.scale(0.5));
    (s * s).scale(2.0)
}

/// Pixelabbildung des Potenzturms (λ-Raum).
struct Tetra {
    /// Bildmitte `P`.
    p: Cx<FloatExp>,
    p_arg: f64,
    /// `Log P − Λ_ref` (aus dem Bignum).
    off: Cx<FloatExp>,
}

/// Startwerte eines Pixels.
struct Start {
    d0: Cx<FloatExp>,
    dc: Cx<FloatExp>,
    /// voller Pixelparameter (f64; Potenzturm: λ)
    c: Cx<f64>,
    /// Potenzturm: Pixel genau bei c = 0 (innen wie V1)
    zero: bool,
}

/// Ausgang der Pixelschleife.
enum Out {
    Done(RawPixel, f64),
    /// f64-Schritt nicht darstellbar: in floatexp wiederholen
    Retry,
}

/// Alles, was die Pixel eines Bildes brauchen.
pub struct TransContext {
    formula: FormulaId,
    kind: Kind,
    set: Arc<GenSet>,
    tracks: Vec<Prep>,
    na: usize,
    julia: bool,
    tetra: Option<Tetra>,
    offset_fe: Cx<FloatExp>,
    c_ref: Cx<f64>,
    ex: f64,
    spacing_fe: FloatExp,
    cos: f64,
    sin: f64,
    w: f64,
    h: f64,
    max_iter: u64,
    detect: bool,
    use64: bool,
    /// Rebasing-Ziele: Orbit von π/2 bzw. 0 (`crit0`), cosh: Orbit von iπ (`crit1`)
    crit0: usize,
    crit1: usize,
    r2: f64,
    ln_r: f64,
}

impl TransContext {
    /// Baut den Kontext für ein Bild aus dem Referenzsatz (Ort = Ort der Ansicht; beim Potenzturm
    /// liegt der Referenzsatz im λ-Raum).
    pub fn new(frame: &FrameSpec, set: Arc<GenSet>, opts: TransOptions) -> TransContext {
        let loc = frame.location;
        let kind = Kind::of(set.formula).expect("K7-Formel");
        let na = set.aux_count;
        let spacing = loc.spacing(frame.height);
        let (cos, sin) = loc.rotation_cos_sin();
        let c_ref = set.c.as_ref().map_or(Cx::zero(), |c| {
            let (a, b) = c.to_f64();
            Cx::new(a, b)
        });
        let (offset_fe, tetra) = if kind == Kind::Tetra {
            let p = cx_fe(fixed_pair_to_cfexp(&loc.center_re, &loc.center_im, loc.frac_bits));
            let bits = set.frac_bits;
            let center = RefPoint::center_of(loc);
            let off = match (crate::hp_trans::tetration_lambda(&center, bits), set.c.as_ref()) {
                (Some(l), Some(lr)) => {
                    let lr = lr.with_frac_bits(bits);
                    cx_fe(fixed_pair_to_cfexp(&(&l.re - &lr.re), &(&l.im - &lr.im), bits))
                }
                _ => Cx::zero(),
            };
            let p_arg = p.im.atan2(p.re).to_f64();
            (Cx::zero(), Some(Tetra { p, p_arg, off }))
        } else {
            let refpoint = if set.julia { &set.start } else { set.c.as_ref().expect("Parameter der Parameterebene") };
            (-cx_fe(refpoint.offset_from(loc)), None)
        };
        let tracks: Vec<Prep> = set
            .tracks
            .iter()
            .map(|t| Prep {
                z: t.z.iter().map(|&v| cx_fe(v)).collect(),
                z64: t.z.iter().map(|&v| cx_f64(v)).collect(),
                a: t.aux.iter().map(|&v| cx_fe(v)).collect(),
                a64: t.aux.iter().map(|&v| cx_f64(v)).collect(),
                end: t.end,
            })
            .collect();
        let find = |k: TrackKind| set.tracks.iter().position(|t| t.kind == k);
        let crit0 = find(TrackKind::Critical(0)).unwrap_or(0);
        let crit1 = find(TrackKind::Critical(1)).unwrap_or(crit0);
        let s_log2 = spacing.log2_abs() - tetra.as_ref().map_or(0.0, |t| t.p.abs().log2_abs());
        let lim = if set.julia { -300.0 } else { -400.0 };
        let use64 = !opts.force_floatexp && !opts.detect && s_log2 >= lim && offset_fe.abs().log2_abs() < 900.0;
        let info = set.formula.info();
        let r = info.bailout.max(2.0);
        TransContext {
            formula: set.formula,
            kind,
            na,
            julia: set.julia,
            tetra,
            offset_fe,
            c_ref,
            ex: crate::hp_trans::glynn_exponent(&set.params),
            spacing_fe: fe_of(spacing),
            cos,
            sin,
            w: frame.width as f64,
            h: frame.height as f64,
            max_iter: loc.max_iter,
            detect: opts.detect,
            use64,
            crit0,
            crit1,
            r2: r * r,
            ln_r: r.ln(),
            tracks,
            set,
        }
    }

    /// Referenzsatz.
    pub fn set(&self) -> &Arc<GenSet> {
        &self.set
    }

    /// Zahlentyp für die Statuszeile.
    pub fn number_label(&self) -> &'static str {
        if self.use64 { "f64" } else { "floatexp" }
    }

    pub fn formula(&self) -> FormulaId {
        self.formula
    }

    #[inline]
    fn rot(&self, x: u32, y: u32) -> (f64, f64) {
        let dx = x as f64 + 0.5 - self.w / 2.0;
        let dy = self.h / 2.0 - (y as f64 + 0.5);
        (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos)
    }

    fn start(&self, x: u32, y: u32) -> Start {
        let (rx, ry) = self.rot(x, y);
        let d = Cx::new(self.spacing_fe.scale(rx), self.spacing_fe.scale(ry));
        if let Some(tp) = &self.tetra {
            // δλ = log1p(δp/P) + 2πik + (Log P − Λ_ref)
            let full = tp.p + d;
            if full.re.is_zero() && full.im.is_zero() {
                return Start { d0: Cx::zero(), dc: Cx::zero(), c: Cx::zero(), zero: true };
            }
            let l = clog1p(d / tp.p);
            let arg = full.im.atan2(full.re).to_f64();
            let k = ((arg - tp.p_arg - l.im.to_f64()) / TAU).round();
            let mut dl = l + tp.off;
            if k != 0.0 {
                dl.im = dl.im + FloatExp::from_f64(TAU * k);
            }
            let c = self.c_ref + to64(dl);
            return Start { d0: Cx::zero(), dc: dl, c, zero: false };
        }
        if self.julia {
            Start { d0: self.offset_fe + d, dc: Cx::zero(), c: self.c_ref, zero: false }
        } else {
            let dc = self.offset_fe + d;
            Start { d0: Cx::zero(), dc, c: self.c_ref + to64(dc), zero: false }
        }
    }

    /// Ein Pixel (Bildpixel `(x, y)`).
    pub fn pixel(&self, x: u32, y: u32) -> RawPixel {
        let mut st = TileStats::default();
        self.pixel_st(x, y, self.detect, &mut st, &AtomicBool::new(false)).0
    }

    /// Ein Pixel mit Detektor: Ergebnis und Fehlerschranke Σ (Pixel).
    pub fn pixel_checked(&self, x: u32, y: u32) -> (RawPixel, f64) {
        let mut st = TileStats::default();
        self.pixel_st(x, y, true, &mut st, &AtomicBool::new(false))
    }

    fn pixel_st(&self, x: u32, y: u32, detect: bool, st: &mut TileStats, cancel: &AtomicBool) -> (RawPixel, f64) {
        let s = self.start(x, y);
        if s.zero {
            return (interior_px(self.max_iter), 0.0);
        }
        if self.use64
            && !detect
            && let Out::Done(px, sg) = self.run::<f64>(&s, false, st, cancel)
        {
            return (px, sg);
        }
        match self.run::<FloatExp>(&s, detect, st, cancel) {
            Out::Done(px, sg) => (px, sg),
            Out::Retry => (interior_px(self.max_iter), 0.0),
        }
    }

    fn escaped(&self, n: u64, frac: f32) -> RawPixel {
        RawPixel { n: sat_u32(n), frac, de: 0.0, flags: flags::ESCAPED }
    }

    /// Ausgang vor dem nächsten Schritt (Vollwert `z` nach `n` Schritten, Schrittlänge `step`).
    #[inline]
    fn exit(&self, z: Cx<f64>, n: u64, step: f64, c: Cx<f64>) -> Option<RawPixel> {
        match self.kind {
            Kind::Sine => (!(z.im.abs() <= 50.0)).then(|| self.escaped(n, 0.0)),
            Kind::Cosh => (!(z.re.abs() <= 50.0) || !finite(z)).then(|| self.escaped(n, 0.0)),
            Kind::Exp => (!(z.re <= 50.0) || !finite(z)).then(|| self.escaped(n, 0.0)),
            Kind::Tetra => {
                // Exponential-Index j = n; Potenzturm-Schritt j − 1 (Plan §4.2, formeln.md §3)
                if n == 0 {
                    return None;
                }
                if !(z.norm() <= 1e20 * c.norm()) {
                    return Some(self.escaped(n - 1, 0.0));
                }
                if n > self.max_iter {
                    return Some(interior_px(self.max_iter));
                }
                (!(z.re <= 50.0)).then(|| self.escaped(n, 0.0))
            }
            Kind::Glynn => {
                let nr = z.norm();
                (!(nr <= self.r2)).then(|| self.escaped(n, smooth_frac(nr, self.ln_r, self.ex)))
            }
            Kind::Collatz => (!(z.im.abs() <= 20.0) || !(z.norm() <= 1e8) || !finite(z)).then(|| self.escaped(n, 0.0)),
            Kind::NewtonSin => {
                if n == 0 {
                    return None;
                }
                if step < EPS_CONV {
                    let frac = 1.0 - (step.ln() / EPS_CONV.ln()).log2().clamp(0.0, 1.0);
                    let frac = if frac.is_finite() { frac } else { 0.0 };
                    let k = ((z.re / PI).round() as i64).rem_euclid(8) as u32;
                    return Some(RawPixel { n: sat_u32(n), frac: frac as f32, de: 0.0, flags: flags::CONVERGED | (k.min(255) << flags::ROOT_SHIFT) });
                }
                (!finite(z) || z.norm() > 1e20).then(|| self.escaped(n, 0.0))
            }
        }
    }

    /// `(∂f/∂z, ∂f/∂c)` an der vollen Bahn (Detektor), f64.
    fn deriv(&self, z: Cx<f64>, c: Cx<f64>, cpix: Cx<f64>) -> (Cx<f64>, Cx<f64>) {
        match self.kind {
            Kind::Sine => (c * ccos(z), csin(z)),
            Kind::Cosh => (Cx::new(0.0, -1.0) * csin(ci(z)), Cx::one()),
            Kind::Exp => {
                let e = cexp(z);
                (c * e, e)
            }
            Kind::Tetra => {
                let e = cexp(z);
                let p = cpix_from_lambda(cpix);
                (c * e, e / p)
            }
            Kind::Glynn => {
                if z.re == 0.0 && z.im == 0.0 {
                    return (Cx::zero(), Cx::zero());
                }
                (cexp(clog(z).scale(self.ex - 1.0)).scale(self.ex), Cx::zero())
            }
            Kind::NewtonSin => {
                let t = csin(z) / ccos(z);
                (-(t * t), Cx::zero())
            }
            Kind::Collatz => {
                let pz = z.scale(PI);
                let two = Cx::new(2.0, 0.0);
                let f = Cx::new(7.0, 0.0) - ccos(pz).scale(5.0) + (two + z.scale(5.0)) * csin(pz).scale(PI);
                (f.scale(0.25), Cx::zero())
            }
        }
    }

    /// Direkter Schritt (nach dem Ende der Referenz ohne Rebasing-Ziel bzw. bei makroskopischem δ);
    /// `None`: Division durch 0.
    fn direct<T: Num>(&self, z: Cx<T>, c: Cx<T>) -> Option<Cx<T>> {
        Some(match self.kind {
            Kind::Sine => c * csin(z),
            Kind::Cosh => ccos(ci(z)) + c,
            Kind::Exp | Kind::Tetra => c * cexp(z),
            Kind::Glynn => {
                if z.re.is_zero() && z.im.is_zero() {
                    c
                } else {
                    cexp(clog(z).scale(self.ex)) + c
                }
            }
            Kind::NewtonSin => {
                let d = ccos(z);
                if d.re.is_zero() && d.im.is_zero() {
                    return None;
                }
                z - csin(z) / d
            }
            Kind::Collatz => {
                let two = Cx::new(T::from_f64(2.0), T::zero());
                (two + z.scale(7.0) - (two + z.scale(5.0)) * ccos(z.scale(PI))).scale(0.25)
            }
        })
    }

    /// Delta-Schritt an `(t, m)`; `None`: Division durch 0 (Newton sin).
    #[inline]
    fn delta<T: Num>(&self, t: usize, m: usize, d: Cx<T>, dc: Cx<T>, zn: Cx<T>) -> Option<Cx<T>> {
        let p = &self.tracks[t];
        let a = |i: usize| T::av(p, m * self.na + i);
        let zr = T::zv(p, m);
        Some(match self.kind {
            Kind::Sine => {
                let (s, co) = (a(0), a(1));
                let ds = co * sin_d(d) + s * cosm1_d(d);
                T::of64(self.c_ref) * ds + dc * (s + ds)
            }
            Kind::Cosh => a(0) * sinh_d(d) + a(1) * coshm1_d(d) + dc,
            // c·e^Z = Z_{m+1} aus dem Bignum (keine systematische f64-Rundung von C im Multiplikator)
            Kind::Exp | Kind::Tetra => {
                let em = cexpm1(d);
                zn * em + dc * a(0) * (Cx::<T>::one() + em)
            }
            Kind::Glynn => {
                if zr.re.is_zero() && zr.im.is_zero() {
                    if d.re.is_zero() && d.im.is_zero() {
                        return Some(d);
                    }
                    return Some(cexp(clog(d).scale(self.ex)));
                }
                let mut l = clog1p(d / zr);
                // Zweigschnitt: Arg(Z + δ) = Arg Z + Im l + 2πk
                let full = zr + d;
                let arg = full.im.atan2(full.re).to_f64();
                let az = zr.im.atan2(zr.re).to_f64();
                let k = ((arg - az - l.im.to_f64()) / TAU).round();
                if k != 0.0 {
                    l.im = l.im + T::from_f64(TAU * k);
                }
                a(0) * cexpm1(l.scale(self.ex))
            }
            Kind::NewtonSin => {
                let (tz, q) = (a(0), a(1));
                let sd = sin_d(d);
                let den = Cx::<T>::one() - tz * sd + cosm1_d(d);
                if den.re.is_zero() && den.im.is_zero() {
                    return None;
                }
                d - sd * q / den
            }
            Kind::Collatz => {
                let (s, co) = (a(0), a(1));
                let pd = d.scale(PI);
                let dcos = co * cosm1_d(pd) - s * sin_d(pd);
                let cosf = co + dcos;
                let two = Cx::new(T::from_f64(2.0), T::zero());
                (d.scale(7.0) - d.scale(5.0) * cosf - (two + zr.scale(5.0)) * dcos).scale(0.25)
            }
        })
    }

    /// Schritt bei makroskopischem δ (Plan §2.5): Vollwert direkt, aber ohne den f64-gerundeten
    /// Parameter (dessen Rundung wäre ein systematischer Fehler): Sinus mit `C = Z_{m+1}/sin Z`,
    /// cosh und Glynn als Differenz zu den Hilfswerten (`c` hebt sich auf), Newton sin und Collatz
    /// ohne Parameter. Rückgabe: δ zur nächsten Referenz `zn`.
    fn macro_step<T: Num>(&self, t: usize, m: usize, d: Cx<T>, dc: Cx<T>, zn: Cx<T>) -> Option<Cx<T>> {
        let p = &self.tracks[t];
        let a = |i: usize| T::av(p, m * self.na + i);
        let z = T::zv(p, m) + d;
        Some(match self.kind {
            Kind::Sine => {
                let s = a(0);
                let sz = csin(z);
                let cm = if s.norm() > T::from_f64(1e-6) { zn / s } else { T::of64(self.c_ref) };
                cm * (sz - s) + dc * sz
            }
            Kind::Cosh => (ccos(ci(z)) - a(1)) + dc,
            Kind::Glynn => {
                if z.re.is_zero() && z.im.is_zero() {
                    -a(0)
                } else {
                    cexp(clog(z).scale(self.ex)) - a(0)
                }
            }
            Kind::NewtonSin | Kind::Collatz => self.direct(z, Cx::zero())? - zn,
            Kind::Exp | Kind::Tetra => return self.delta(t, m, d, dc, zn),
        })
    }

    /// Nächster Index nach einem Schritt an `(t, m)` (Spur mit Folgewert).
    #[inline(always)]
    fn next_idx(&self, t: usize, m: usize) -> (usize, usize) {
        let p = &self.tracks[t];
        if m + 1 < p.z.len() {
            return (t, m + 1);
        }
        match p.end {
            TrackEnd::Continue { track, m } => (track as usize, m as usize),
            TrackEnd::Wrap => (t, 0),
            _ => (t, m),
        }
    }

    #[inline(always)]
    fn at_open_end(&self, t: usize, m: usize) -> bool {
        let p = &self.tracks[t];
        p.end.is_open() && m + 1 >= p.z.len()
    }

    /// Faltung auf einen kritischen Orbit (Sinus, cosh): `(w, Ziel-Spur)` mit `w` modulo π bzw. iπ.
    #[inline]
    fn fold<T: Num>(&self, t: usize, m: usize, d: Cx<T>) -> (Cx<T>, usize) {
        let p = &self.tracks[t];
        let w0 = T::av(p, m * self.na + 2) + d;
        let k = T::av(p, m * self.na + 3).re.to_f64();
        match self.kind {
            Kind::Sine => {
                let j = (w0.re.to_f64() / PI).round();
                let w = if j != 0.0 { Cx::new(w0.re - T::from_f64(j * PI), w0.im) } else { w0 };
                (w, self.crit0)
            }
            _ => {
                let j = (w0.im.to_f64() / PI).round();
                let w = if j != 0.0 { Cx::new(w0.re, w0.im - T::from_f64(j * PI)) } else { w0 };
                let odd = ((k + j) as i64).rem_euclid(2) == 1;
                (w, if odd { self.crit1 } else { self.crit0 })
            }
        }
    }

    /// Pixelschleife (Zahltyp T).
    fn run<T: Num>(&self, s0: &Start, detect: bool, st: &mut TileStats, cancel: &AtomicBool) -> Out {
        let max = self.max_iter;
        let dc: Cx<T> = T::of_fe(s0.dc);
        let cpix = s0.c;
        let mut t = 0usize;
        let mut m = 0usize;
        let mut d: Cx<T> = T::of_fe(s0.d0);
        let mut n = 0u64;
        // Detektor
        let s = self.spacing_fe;
        let eps = FloatExp::from_f64(DETECT_EPS);
        let mut tt = if self.julia { Cx::<FloatExp>::one() } else { Cx::zero() };
        let mut sigma = FloatExp::zero();
        let newton = self.kind == Kind::NewtonSin;
        let fin = |px: RawPixel, sigma: FloatExp| -> Out {
            let sg = sigma.to_f64();
            let mut px = px;
            if detect && px.flags & (flags::ESCAPED | flags::CONVERGED) != 0 && !(sg <= DETECT_TAU) {
                px.flags |= flags::APPROX;
            }
            Out::Done(px, sg)
        };
        let full = |t: usize, m: usize, d: Cx<T>| -> Cx<f64> { to64(T::zv(&self.tracks[t], m) + d) };
        let mut z = full(t, m, d);
        let mut zprev: Cx<f64>;
        // direkter Modus (Spurende ohne Rebasing-Ziel)
        let mut direct = false;
        let mut guard = 0u32;
        // Schrittlänge des letzten echten Schritts (Konvergenztest; ein Spurwechsel ohne Schritt ändert sie nicht)
        let mut step = f64::INFINITY;
        loop {
            if let Some(px) = self.exit(z, n, step, cpix) {
                st.iterations += n;
                return fin(px, sigma);
            }
            if n >= max + u64::from(self.kind == Kind::Tetra) {
                st.iterations += n;
                st.interior += 1;
                return Out::Done(interior_px(max), sigma.to_f64());
            }
            guard = guard.wrapping_add(1);
            if guard & 0xFFFF == 0 && is_cancelled(cancel) {
                return Out::Done(RawPixel { flags: flags::PENDING, ..Default::default() }, 0.0);
            }
            zprev = z;
            if direct {
                if detect {
                    let (fz, fc) = self.deriv(z, cpix, cpix);
                    tt = fz.convert::<FloatExp>() * tt + if self.julia { Cx::zero() } else { fc.convert() };
                }
                let Some(zn) = self.direct(z, cpix) else {
                    st.iterations += n;
                    return Out::Done(interior_px(max), sigma.to_f64());
                };
                z = zn;
                step = (z - zprev).abs();
                n += 1;
                st.steps += 1;
                if detect && (!newton || step >= 1e-4) {
                    let sig = tt.abs() * s;
                    sigma = if sig.is_zero() { FloatExp::from_f64(f64::INFINITY) } else { sigma + eps * FloatExp::from_f64(z.abs()) / sig };
                }
                continue;
            }
            // Rebasing bzw. Spurende vor dem Schritt
            if self.at_open_end(t, m) {
                match self.kind {
                    Kind::Sine | Kind::Cosh => {
                        let (w, tg) = self.fold(t, m, d);
                        d = w;
                        t = tg;
                        m = 0;
                    }
                    Kind::Exp | Kind::Tetra | Kind::Glynn => {
                        d = T::zv(&self.tracks[t], m) + d;
                        t = self.crit0;
                        m = 0;
                    }
                    Kind::NewtonSin | Kind::Collatz => {
                        direct = true;
                        continue;
                    }
                }
                st.rebases += 1;
                if self.at_open_end(t, m) {
                    // Ziel-Spur selbst ohne Folgewert: direkt weiter
                    z = full(t, m, d);
                    direct = true;
                    continue;
                }
            } else {
                match self.kind {
                    Kind::Sine | Kind::Cosh => {
                        let (w, tg) = self.fold(t, m, d);
                        if w.norm() < d.norm() && (tg, 0) != (t, m) {
                            d = w;
                            t = tg;
                            m = 0;
                            st.rebases += 1;
                        }
                    }
                    Kind::Exp | Kind::Tetra | Kind::Glynn => {
                        let zf = T::zv(&self.tracks[t], m) + d;
                        if zf.norm() < d.norm() && (self.crit0, 0) != (t, m) {
                            d = zf;
                            t = self.crit0;
                            m = 0;
                            st.rebases += 1;
                        }
                    }
                    _ => {}
                }
            }
            if detect {
                let zc = full(t, m, d);
                let (fz, fc) = self.deriv(zc, cpix, cpix);
                tt = fz.convert::<FloatExp>() * tt + if self.julia { Cx::zero() } else { fc.convert() };
            }
            // Schritt
            let multiplicative = matches!(self.kind, Kind::Exp | Kind::Tetra) && d.re.to_f64() < -0.7;
            if multiplicative {
                // z' = c·e^Z·e^δ relativ genau, dann Rebasing auf den Orbit von 0 (Plan §4.6)
                // c·e^Z = Z_{m+1} (Referenz, aus dem Bignum): kein systematischer Fehler aus der
                // f64-Rundung von C; z' = e^δ·(Z_{m+1} + δc·e^Z)
                let e = T::av(&self.tracks[t], m * self.na);
                let (t1, m1) = self.next_idx(t, m);
                d = cexp(d) * (T::zv(&self.tracks[t1], m1) + dc * e);
                t = self.crit0;
                m = 0;
                st.rebases += 1;
            } else {
                let (t1, m1) = self.next_idx(t, m);
                let zr = T::zv(&self.tracks[t], m);
                // makroskopisches δ: direkter Schritt (Delta-Formel ohne Vorteil, Auslöschung der
                // großen Terme bei großem |Im δ|), Abweichung zur nächsten Referenz (Plan §2.5)
                let zn = T::zv(&self.tracks[t1], m1);
                let big = !matches!(self.kind, Kind::Exp | Kind::Tetra) && d.norm() > (T::from_f64(MACRO2) * zr.norm().max(T::one())).min(T::from_f64(1024.0));
                let r = if big { self.macro_step(t, m, d, dc, zn) } else { self.delta(t, m, d, dc, zn) };
                match r {
                    Some(v) => d = v,
                    None => {
                        st.iterations += n;
                        return Out::Done(interior_px(max), sigma.to_f64());
                    }
                }
                t = t1;
                m = m1;
            }
            n += 1;
            st.steps += 1;
            if !(d.re.to_f64().is_finite() && d.im.to_f64().is_finite()) && T::NAME == "f64" {
                return Out::Retry;
            }
            if !(d.re.finite_t() && d.im.finite_t()) {
                st.iterations += n;
                return Out::Done(interior_px(max), sigma.to_f64());
            }
            z = full(t, m, d);
            step = (z - zprev).abs();
            if detect && (!newton || step >= 1e-4) {
                let sig = tt.abs() * s;
                sigma = if sig.is_zero() { FloatExp::from_f64(f64::INFINITY) } else { sigma + eps * d.abs().convert_fe() / sig };
            }
        }
    }
}

/// Potenzturm: Pixelparameter `p = e^λ` (für `∂λ/∂p = 1/p`).
fn cpix_from_lambda(l: Cx<f64>) -> Cx<f64> {
    cexp(l)
}

/// Endlichkeit für beide Zahltypen.
trait FiniteT {
    fn finite_t(&self) -> bool;
    fn convert_fe(self) -> FloatExp;
}

impl<T: Real> FiniteT for T {
    fn finite_t(&self) -> bool {
        let (m, _) = self.to_mant_exp();
        m.is_finite()
    }
    fn convert_fe(self) -> FloatExp {
        let (m, e) = self.to_mant_exp();
        FloatExp::from_mant_exp(m, e)
    }
}

/// Rechnet eine Kachel über den K7-Deep-Weg. Parallel über die Zeilen (rayon-Pool des Aufrufers).
pub fn trans_tile(ctx: &TransContext, tile: &Tile, cancel: &AtomicBool, progress: Progress<'_>) -> Result<(RawImage, TileStats), Cancelled> {
    let t0 = Instant::now();
    let (ow, oh) = (tile.out_width(), tile.out_height());
    let done = AtomicU64::new(0);
    let rows: Vec<(Vec<RawPixel>, TileStats)> = (0..oh)
        .into_par_iter()
        .map(|j| {
            let mut st = TileStats::default();
            let mut row = Vec::with_capacity(ow as usize);
            for i in 0..ow {
                if is_cancelled(cancel) {
                    break;
                }
                let (x, y) = tile.frame_pixel(i, j);
                row.push(ctx.pixel_st(x, y, ctx.detect, &mut st, cancel).0);
                st.pixels += 1;
            }
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress(d as f32 / oh.max(1) as f32);
            (row, st)
        })
        .collect();
    if is_cancelled(cancel) {
        return Err(Cancelled);
    }
    let mut img = RawImage { width: ow, height: oh, pixels: Vec::with_capacity((ow * oh) as usize) };
    let mut stats = TileStats::default();
    for (row, st) in rows {
        img.pixels.extend(row);
        stats.add(&st);
    }
    stats.seconds = t0.elapsed().as_secs_f64();
    Ok((img, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fe(z: Cx<f64>) -> Cx<FloatExp> {
        z.convert()
    }

    /// Delta-Formeln gegen die Differenz zweier direkter Auswertungen in floatexp (großes δ) und
    /// gegen die lineare Näherung (winziges δ, relativ).
    #[test]
    fn k7_delta_formulas() {
        let c = Cx::new(0.83, 0.41);
        for f in [FormulaId::Sine, FormulaId::Cosh, FormulaId::Exp, FormulaId::Glynn, FormulaId::NewtonSin, FormulaId::Collatz] {
            for zz in [Cx::new(0.7, 0.3), Cx::new(-1.9, -0.6), Cx::new(2.4, 1.1)] {
                for dd in [Cx::new(1e-3, -2e-3), Cx::new(3e-7, 1e-7)] {
                    let got = delta_ref(f, zz, dd, c);
                    let ex = crate::hp_trans::glynn_exponent(&[1.5, 0.0, 0.0, 0.0]);
                    let a = crate::hp_trans::direct_fe(f, fe(zz + dd), fe(c), ex);
                    let b = crate::hp_trans::direct_fe(f, fe(zz), fe(c), ex);
                    let want = to64(a - b);
                    assert!((got - want).abs() < 1e-9 * want.abs() + 1e-14 * to64(b).abs(), "{f:?} Z={zz:?} δ={dd:?}: {got:?} vs {want:?}");
                }
            }
        }
    }

    /// Hilfswerte wie im Referenzsatz, Delta über den Kontext-Code (ohne Spuren).
    fn delta_ref(f: FormulaId, z: Cx<f64>, d: Cx<f64>, c: Cx<f64>) -> Cx<f64> {
        let zf = fe(z);
        let aux: Vec<Cx<FloatExp>> = match f {
            FormulaId::Sine => vec![csin(zf), ccos(zf), Cx::zero(), Cx::zero()],
            FormulaId::Cosh => vec![Cx::new(FloatExp::zero(), FloatExp::from_f64(-1.0)) * csin(ci(zf)), ccos(ci(zf)), Cx::zero(), Cx::zero()],
            FormulaId::Exp => vec![cexp(zf)],
            FormulaId::Glynn => vec![cexp(clog(zf).scale(1.5))],
            FormulaId::NewtonSin => {
                let t = csin(zf) / ccos(zf);
                vec![t, Cx::<FloatExp>::one() + t * t]
            }
            FormulaId::Collatz => vec![csin(zf.scale(PI)), ccos(zf.scale(PI))],
            _ => unreachable!(),
        };
        let p = Prep { z: vec![zf], z64: vec![z], a64: aux.iter().map(|v| to64(*v)).collect(), a: aux, end: TrackEnd::Escaped };
        let ctx = TransContext {
            formula: f,
            kind: Kind::of(f).unwrap(),
            set: Arc::new(GenSet {
                formula: f,
                params: [1.5, 0.0, 0.0, 0.0],
                julia: true,
                start: RefPoint { re: dashu_int::IBig::ZERO, im: dashu_int::IBig::ZERO, frac_bits: 64 },
                c: None,
                tracks: Vec::new(),
                specials: Vec::new(),
                aux_count: p.a.len(),
                frac_bits: 64,
                max_iter: 1,
                seconds: 0.0,
            }),
            na: p.a.len(),
            tracks: vec![p],
            julia: true,
            tetra: None,
            offset_fe: Cx::zero(),
            c_ref: c,
            ex: 1.5,
            spacing_fe: FloatExp::one(),
            cos: 1.0,
            sin: 0.0,
            w: 1.0,
            h: 1.0,
            max_iter: 1,
            detect: false,
            use64: false,
            crit0: 0,
            crit1: 0,
            r2: 1e6,
            ln_r: 1000f64.ln(),
        };
        let zn = crate::hp_trans::direct_fe(f, fe(z), fe(c), 1.5);
        let r = ctx.delta::<FloatExp>(0, 0, fe(d), Cx::zero(), zn).unwrap();
        to64(r)
    }
}
