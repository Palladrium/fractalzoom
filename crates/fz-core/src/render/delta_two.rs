//! Deep-Weg der Klassen K6 (zwei Zustandsregister: Phoenix, Manowar, Spider, Fibonacci-Mandelbrot,
//! Fibonacci-Celtic) und K8 (Barnsley I/II/III) auf der CPU (P4-C3): Delta-Formeln, Pixelschleife
//! mit Detektor Σ, Rebasing auf die Nullspur und Nachreferenzen.
//!
//! Herleitung: `docs/herleitung/k6k8-zwei-register-stueckweise.md` (Plan `tiefzoom-alle-formeln.md`
//! §2.3–§2.6, §4.5, §4.7; Formel-Labor `bericht.md` §6.2). Referenzsatz: [`crate::hp_two`].
//!
//! **Pixelzustand** `(δz, δw, Spur t, Index m)`, Vollwerte `z = Z^t_m + δz`, `w = W^t_m + δw`.
//!
//! | Formel | δz' | δw' |
//! |---|---|---|
//! | Phoenix (Manowar: P = 1) | `(2Z + δz)·δz + δc + P·δw` | `δz` |
//! | Spider (`w` = wanderndes c) | `(2Z + δz)·δz + δw` | `δw/2 + δz'` |
//! | Fibonacci-Mandelbrot | `W·δz + Z·δw + δz·δw + δc` | `δz` |
//! | Fibonacci-Celtic | `diffabs(Re P, Re δP) + i·Im δP + δc`, `δP = W·δz + Z·δw + δz·δw` | `δz` |
//! | Barnsley I/II/III | `crate::render::delta_piecewise` | – |
//!
//! **Rebasing** (immer auf die Nullspur, Index 0, die exakt beim Zustand 0 beginnt):
//! - Fibonacci, Barnsley III: `|z| < |δz|` ⇒ `(δz, δw) ← (z, w)` (Zhuoran; der nächste Schritt ist
//!   `δz' = z·w + δc` relativ zu `(C, 0)`, exakt, weil `z` klein ist);
//! - alle: am offenen Spurende (Referenz entkommen, Länge) ⇒ `(δz, δw) ← (z, w)`.
//!
//! **Detektor Σ** (Plan §2.3): Tangente `T = ∂(z, w)/∂p·s` (zwei Register; bei Betrag/Minimum die
//! reelle Jacobi-Matrix), Zuwachs `ε·|δz'|/|T|` je Schritt; Barnsley I/II zusätzlich das
//! Zweigwechsel-Ereignis: Ist der Zuwachs dieses Schritts > τ, ist das Pixel markiert, gleich wie es
//! endet. Markierte Pixel rechnet der Kontext mit **Nachreferenzen** nach (Plan §2.6): erst mit den
//! vorhandenen (nächste zuerst), dann – bis zu [`TwoOptions::max_refs`] je Bild – mit einer neuen
//! Referenz am markierten Pixel mit dem größten n.
//!
//! **Zahlentyp:** f64, solange der Pixelabstand ≥ 2^-360 ist (Referenzwerte vorab als f64), sonst
//! skaliertes f64 (`run_scaled`: gemeinsamer Exponent je Pixel); ein nicht darstellbarer bzw. nicht
//! endlicher Lauf wird in floatexp wiederholt. Parallel über Pixelgruppen (`two_tile`).

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use rayon::prelude::*;

use fz_num::floatexp::{FloatExp, Real, diffabs};
use fz_num::Cx;

use crate::formula::FormulaId;
use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::hp::{RefPoint, cx_fe, fe_of};
use crate::hpstep::{GenSet, TrackEnd};
use crate::location::Location;
use crate::render::delta_piecewise::{barnsley3_delta, barnsley3_tangent, barnsley12_delta, barnsley12_tangent, diffmin};
use crate::render::{TileStats, interior_px, smooth_frac};
use crate::types::{OrbitZ, RawImage, RawPixel, flags};

/// Schwelle des Detektors in Pixeln (τ).
pub const DETECT_TAU: f64 = 1e-3;
/// Rundungsfehler je Schritt (einige Rundungen à 2^-53).
const DETECT_EPS: f64 = 8.0 * 1.1102230246251565e-16;
/// f64-Weg bis zu diesem Pixelabstand (log2).
const F64_MIN_SPACING_LOG2: f64 = -360.0;
/// Höchstzahl der Referenzen je Bild (Startreferenz + Nachreferenzen).
pub const MAX_REFS: usize = 16;

/// Formelart der Pixelschleife.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Phoenix,
    Spider,
    FibM,
    FibC,
    B1,
    B2,
    B3,
}

impl Kind {
    fn of(f: FormulaId) -> Option<Kind> {
        Some(match f {
            FormulaId::Phoenix | FormulaId::Manowar => Kind::Phoenix,
            FormulaId::Spider => Kind::Spider,
            FormulaId::FibonacciMandelbrot => Kind::FibM,
            FormulaId::FibonacciCeltic => Kind::FibC,
            FormulaId::Barnsley1 => Kind::B1,
            FormulaId::Barnsley2 => Kind::B2,
            FormulaId::Barnsley3 => Kind::B3,
            _ => return None,
        })
    }

    /// Zweites Register mit Bedeutung (Vollwert `w = W + δw`, `W` = Hilfswert 0)?
    fn two(self) -> bool {
        matches!(self, Kind::Phoenix | Kind::Spider | Kind::FibM | Kind::FibC)
    }
}

/// Optionen für [`TwoContext::new`].
#[derive(Clone, Copy, Debug)]
pub struct TwoOptions {
    /// Detektor Σ: `None` = nach Formel (`crate::hp_two::needs_detector`), sonst erzwungen.
    pub detect: Option<bool>,
    /// Nur floatexp (Tests, Gegenprobe des f64-Wegs).
    pub force_floatexp: bool,
    /// Skaliertes f64 auch oberhalb der f64-Grenze (Tests).
    pub force_scaled: bool,
    /// Nachreferenzen für markierte Pixel.
    pub rereference: bool,
    /// Höchstzahl der Referenzen je Bild.
    pub max_refs: usize,
}

impl Default for TwoOptions {
    fn default() -> Self {
        TwoOptions { detect: None, force_floatexp: false, force_scaled: false, rereference: true, max_refs: MAX_REFS }
    }
}

/// Eine Referenz des Bildes (Startreferenz oder Nachreferenz).
struct Slot {
    set: Arc<GenSet>,
    /// `−(Referenzpunkt − Bildmitte)`: Pixel-Abweichung = `off + Versatz`.
    off: Cx<FloatExp>,
    /// Referenzparameter (Parameterebene `C`, Julia `k`).
    c_ref: Cx<FloatExp>,
    /// Index der Nullspur.
    zero: usize,
    /// f64-Kopien der Referenzwerte je Spur (nur auf dem f64-Weg).
    z64: Vec<Vec<Cx<f64>>>,
    a64: Vec<Vec<Cx<f64>>>,
}

impl Slot {
    fn new(set: Arc<GenSet>, loc: &Location, julia: bool, f64_path: bool) -> Slot {
        let refpoint = if julia { set.start.clone() } else { set.c.clone().expect("Referenzparameter") };
        let off = -cx_fe(refpoint.offset_from(loc));
        let c_ref = set.c.as_ref().map_or(Cx::zero(), rp_fe);
        let zero = crate::hp_two::zero_track(&set);
        let (z64, a64) = if f64_path {
            (
                set.tracks.iter().map(|t| t.z.iter().map(|o| oz64(*o)).collect()).collect(),
                set.tracks.iter().map(|t| t.aux.iter().map(|o| oz64(*o)).collect()).collect(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        Slot { set, off, c_ref, zero, z64, a64 }
    }

    /// Nachfolger von `(t, m)`.
    #[inline(always)]
    fn next(&self, t: usize, m: usize) -> (usize, usize) {
        let tr = &self.set.tracks[t];
        if m + 1 < tr.z.len() {
            return (t, m + 1);
        }
        match tr.end {
            TrackEnd::Continue { track, m } => (track as usize, m as usize),
            TrackEnd::Wrap => (t, 0),
            _ => (t, m),
        }
    }

    #[inline(always)]
    fn open_end(&self, t: usize, m: usize) -> bool {
        let tr = &self.set.tracks[t];
        tr.end.is_open() && m + 1 >= tr.z.len()
    }
}

fn rp_fe(p: &RefPoint) -> Cx<FloatExp> {
    // Referenzparameter als floatexp (53 Bit genügen: er geht nur multiplikativ bzw. als Sprung ein)
    let (a, b) = p.to_f64();
    Cx::new(FloatExp::from_f64(a), FloatExp::from_f64(b))
}

#[inline(always)]
fn oz64(o: OrbitZ) -> Cx<f64> {
    crate::hp::cx_f64(o)
}

/// Zahlentyp der Pixelschleife mit Zugriff auf die Referenzwerte.
trait Num: Real {
    fn zr(s: &Slot, t: usize, m: usize) -> Cx<Self>;
    fn aux(s: &Slot, t: usize, m: usize, i: usize, na: usize) -> Cx<Self>;
    fn of_fe(x: FloatExp) -> Self;
}

impl Num for f64 {
    #[inline(always)]
    fn zr(s: &Slot, t: usize, m: usize) -> Cx<f64> {
        s.z64[t][m]
    }
    #[inline(always)]
    fn aux(s: &Slot, t: usize, m: usize, i: usize, na: usize) -> Cx<f64> {
        s.a64[t][m * na + i]
    }
    #[inline(always)]
    fn of_fe(x: FloatExp) -> f64 {
        x.to_f64()
    }
}

impl Num for FloatExp {
    #[inline(always)]
    fn zr(s: &Slot, t: usize, m: usize) -> Cx<FloatExp> {
        cx_fe(s.set.tracks[t].z[m])
    }
    #[inline(always)]
    fn aux(s: &Slot, t: usize, m: usize, i: usize, na: usize) -> Cx<FloatExp> {
        cx_fe(s.set.tracks[t].aux[m * na + i])
    }
    #[inline(always)]
    fn of_fe(x: FloatExp) -> FloatExp {
        x
    }
}

#[inline(always)]
fn cfe<T: Num>(c: Cx<FloatExp>) -> Cx<T> {
    Cx::new(T::of_fe(c.re), T::of_fe(c.im))
}

#[inline(always)]
fn c64<T: Real>(c: Cx<T>) -> Cx<f64> {
    Cx::new(c.re.to_f64(), c.im.to_f64())
}

/// Ergebnis eines Pixellaufs.
#[derive(Clone, Copy, Debug)]
struct Out {
    px: RawPixel,
    sigma: f64,
    finite: bool,
}

/// Alles, was die Pixel eines Bildes brauchen (Referenzen, Abbildung, Optionen).
pub struct TwoContext {
    kind: Kind,
    formula: FormulaId,
    julia: bool,
    loc: Location,
    width: u32,
    height: u32,
    spacing_fe: FloatExp,
    cos: f64,
    sin: f64,
    max_iter: u64,
    r2: f64,
    ln_r: f64,
    degree: f64,
    pp: Cx<f64>,
    detect: bool,
    f64_path: bool,
    /// Skaliertes f64 (gemeinsamer Exponent je Pixel) unterhalb der f64-Grenze
    scaled: bool,
    rereference: bool,
    max_refs: usize,
    slots: RwLock<Vec<Arc<Slot>>>,
    /// Gerechnete Nachreferenzen (Statistik)
    rerefs: AtomicU64,
    /// Nachgerechnete Pixel (Statistik)
    repaired: AtomicU64,
    /// Neue Nachreferenzen helfen nicht mehr (präzisionschaotisches Gebiet): keine weiteren.
    exhausted: AtomicBool,
}

impl TwoContext {
    /// Kontext für ein Bild aus dem Referenzsatz (`crate::hp_two`). `frame.location`: Arbeitsort.
    pub fn new(frame: &FrameSpec, set: Arc<GenSet>, opts: TwoOptions) -> TwoContext {
        let loc = frame.location.clone();
        let f = set.formula;
        let kind = Kind::of(f).expect("K6/K8-Formel");
        let info = f.info();
        let julia = set.julia;
        let spacing = loc.spacing(frame.height);
        let (cos, sin) = loc.rotation_cos_sin();
        let f64_path = !opts.force_floatexp && !opts.force_scaled && spacing.log2_abs() >= F64_MIN_SPACING_LOG2;
        let scaled = !opts.force_floatexp && !f64_path;
        let detect = opts.detect.unwrap_or_else(|| crate::hp_two::needs_detector(f));
        let (pr, pi) = crate::hp_two::phoenix_p(f, &set.params);
        let r = info.bailout;
        let slot = Arc::new(Slot::new(set, &loc, julia, f64_path || scaled));
        TwoContext {
            kind,
            formula: f,
            julia,
            width: frame.width,
            height: frame.height,
            spacing_fe: fe_of(spacing),
            cos,
            sin,
            max_iter: loc.max_iter,
            r2: r * r,
            ln_r: r.ln(),
            degree: info.degree,
            pp: Cx::new(pr, pi),
            detect,
            f64_path,
            scaled,
            rereference: opts.rereference && detect,
            max_refs: opts.max_refs.max(1),
            slots: RwLock::new(vec![slot]),
            rerefs: AtomicU64::new(0),
            repaired: AtomicU64::new(0),
            exhausted: AtomicBool::new(false),
            loc,
        }
    }

    /// Startreferenzsatz.
    pub fn set(&self) -> Arc<GenSet> {
        self.slots.read().expect("Referenzen")[0].set.clone()
    }

    pub fn formula(&self) -> FormulaId {
        self.formula
    }

    /// Zahl der Referenzen (Start + Nachreferenzen) und der nachgerechneten Pixel.
    pub fn reference_stats(&self) -> (usize, u64) {
        (self.slots.read().expect("Referenzen").len(), self.repaired.load(Ordering::Relaxed))
    }

    /// Zahlentyp für die Statuszeile.
    pub fn number_label(&self) -> &'static str {
        match (self.f64_path, self.scaled, self.detect) {
            (true, _, false) => "f64",
            (true, _, true) => "f64 + Σ",
            (false, true, false) => fz_i18n::tr("f64 skaliert"),
            (false, true, true) => fz_i18n::tr("f64 skaliert + Σ"),
            (false, false, false) => "floatexp",
            (false, false, true) => "floatexp + Σ",
        }
    }

    /// Pixelversatz (gedreht, mal Pixelabstand) relativ zur Bildmitte.
    #[inline]
    fn offset(&self, x: u32, y: u32) -> Cx<FloatExp> {
        let dx = x as f64 + 0.5 - self.width as f64 / 2.0;
        let dy = self.height as f64 / 2.0 - (y as f64 + 0.5);
        let (rx, ry) = (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos);
        Cx::new(self.spacing_fe.scale(rx), self.spacing_fe.scale(ry))
    }

    /// Ein Pixel (mit Nachreferenzen, falls markiert).
    pub fn pixel(&self, x: u32, y: u32) -> RawPixel {
        self.pixel_checked(x, y).0
    }

    /// Ein Pixel: Ergebnis und Fehlerschranke Σ (Pixel; 0 ohne Detektor).
    pub fn pixel_checked(&self, x: u32, y: u32) -> (RawPixel, f64) {
        let mut st = TileStats::default();
        let s0 = self.slots.read().expect("Referenzen")[0].clone();
        let o = self.run_slot(&s0, x, y, &mut st);
        if o.px.flags & flags::APPROX == 0 || !self.rereference {
            return (o.px, o.sigma);
        }
        let mut items = vec![(x, y, o.px, o.sigma)];
        let cancel = AtomicBool::new(false);
        let _ = self.repair(&mut items, &cancel);
        (items[0].2, items[0].3)
    }

    fn run_slot(&self, s: &Slot, x: u32, y: u32, st: &mut TileStats) -> Out {
        let d = self.offset(x, y);
        if self.f64_path {
            let o = self.run::<f64>(s, d, st);
            if o.finite {
                return o;
            }
        } else if self.scaled {
            let o = self.run_scaled(s, d, st);
            if o.finite {
                return o;
            }
        }
        self.run::<FloatExp>(s, d, st)
    }

    /// Pixelschleife.
    fn run<T: Num>(&self, s: &Slot, d: Cx<FloatExp>, st: &mut TileStats) -> Out {
        let k = self.kind;
        let julia = self.julia;
        let detect = self.detect;
        let na = s.set.aux_count;
        let two = k.two();
        let zero = Cx::<T>::zero();
        let off: Cx<T> = cfe(s.off + d);
        let (mut dz, mut dw, dc) = if julia {
            (off, if matches!(k, Kind::FibM | Kind::FibC) { off } else { zero }, zero)
        } else {
            match k {
                Kind::Spider => (zero, off, off),
                Kind::B1 | Kind::B2 | Kind::B3 => (off, zero, off),
                _ => (zero, zero, off),
            }
        };
        let cref: Cx<T> = cfe(s.c_ref);
        let c: Cx<T> = cref + dc;
        let pp: Cx<T> = Cx::new(T::from_f64(self.pp.re), T::from_f64(self.pp.im));
        let crit = matches!(k, Kind::FibM | Kind::FibC | Kind::B3);
        // Detektor: Tangente (Ableitung nach der Pixel-x-Richtung, mal Pixelabstand)
        let sp: Cx<T> = cfe(Cx::new(self.spacing_fe.scale(self.cos), self.spacing_fe.scale(self.sin)));
        let tc = if julia { zero } else { sp };
        let (mut tz, mut tw) = if julia {
            (sp, if matches!(k, Kind::FibM | Kind::FibC) { sp } else { zero })
        } else {
            match k {
                Kind::Spider => (zero, sp),
                Kind::B1 | Kind::B2 | Kind::B3 => (sp, zero),
                _ => (zero, zero),
            }
        };
        let eps = T::from_f64(DETECT_EPS);
        let mut sigma = 0.0f64;
        let mut hard = false;
        let (mut t, mut m) = (0usize, 0usize);
        let mut n = 0u64;
        let max = self.max_iter;
        let wfull = |t: usize, m: usize, dw: Cx<T>| if two { T::aux(s, t, m, 0, na) + dw } else { zero };
        let mut z = T::zr(s, t, m) + dz;
        let fin = |px: RawPixel, sigma: f64, hard: bool| -> Out {
            let mut px = px;
            if detect && (hard || (px.flags & flags::ESCAPED != 0 && !(sigma <= DETECT_TAU))) {
                px.flags |= flags::APPROX;
            }
            Out { px, sigma, finite: true }
        };
        loop {
            let z64 = c64(z);
            let norm = z64.norm();
            if !(norm <= self.r2) {
                st.iterations += n;
                if !norm.is_finite() && !(z64.re.is_finite() && z64.im.is_finite()) && T::NAME == "f64" {
                    // f64 übergelaufen (Referenz- oder Pixelwert außerhalb): in floatexp neu
                    let big = z.re.to_mant_exp().1.max(z.im.to_mant_exp().1);
                    if big < 1000 {
                        return Out { px: RawPixel::default(), sigma, finite: false };
                    }
                }
                let px = RawPixel { n: crate::render::sat_u32(n), frac: smooth_frac(norm, self.ln_r, self.degree), de: 0.0, flags: flags::ESCAPED };
                return fin(px, sigma, hard);
            }
            if n >= max {
                st.iterations += max;
                st.interior += 1;
                return fin(interior_px(max), sigma, hard);
            }
            let zr = T::zr(s, t, m);
            let w = wfull(t, m, dw);
            // Detektor: Tangente am Vollwert (vor dem Schritt)
            let mut plus = true;
            let (dz1, dw1, event) = match k {
                Kind::Phoenix => ((zr.mul2() + dz) * dz + dc + pp * dw, dz, false),
                Kind::Spider => {
                    let n1 = (zr.mul2() + dz) * dz + dw;
                    (n1, dw.scale(0.5) + n1, false)
                }
                Kind::FibM => {
                    let wr = T::aux(s, t, m, 0, na);
                    (wr * dz + zr * dw + dz * dw + dc, dz, false)
                }
                Kind::FibC => {
                    let wr = T::aux(s, t, m, 0, na);
                    let pr = T::aux(s, t, m, 1, na);
                    let dp = wr * dz + zr * dw + dz * dw;
                    (Cx::new(diffabs(pr.re, dp.re), dp.im) + dc, dz, false)
                }
                Kind::B1 | Kind::B2 => {
                    let q = if k == Kind::B2 { T::aux(s, t, m, 0, na) } else { zero };
                    let r = barnsley12_delta(k == Kind::B2, zr, q, dz, dc, c, cref);
                    plus = r.plus;
                    (r.d, zero, r.event)
                }
                Kind::B3 => (barnsley3_delta(zr, dz, dc, cref), zero, false),
            };
            if detect {
                let (tz1, tw1) = match k {
                    Kind::Phoenix => (z.mul2() * tz + pp * tw + tc, tz),
                    Kind::Spider => {
                        let a = z.mul2() * tz + tw;
                        (a, tw.scale(0.5) + a)
                    }
                    Kind::FibM => (w * tz + z * tw + tc, tz),
                    Kind::FibC => {
                        let tp = w * tz + z * tw;
                        let pfull = z * w;
                        let re = if pfull.re.is_neg() { -tp.re } else { tp.re };
                        (Cx::new(re, tp.im) + tc, tz)
                    }
                    Kind::B1 | Kind::B2 => (barnsley12_tangent(z, plus, c, tz, tc), zero),
                    Kind::B3 => (barnsley3_tangent(z, c, tz, tc), zero),
                };
                tz = tz1;
                tw = tw1;
            }
            st.steps += 1;
            n += 1;
            (t, m) = s.next(t, m);
            dz = dz1;
            dw = dw1;
            if detect {
                let sig2 = tz.norm() + tw.norm();
                let err = if k == Kind::Spider { dz.abs() + dw.abs() } else { dz.abs() };
                let inc = if sig2.is_zero() { f64::INFINITY } else { (eps * err / sig2.sqrt()).to_f64() };
                let inc = if inc.is_nan() { f64::INFINITY } else { inc };
                sigma += inc;
                if event && !(inc <= DETECT_TAU) {
                    hard = true;
                }
            }
            z = T::zr(s, t, m) + dz;
            // Rebasing auf die Nullspur: kritischer Punkt (|z| < |δz|) bzw. offenes Spurende
            if (crit && z.norm() < dz.norm()) || s.open_end(t, m) {
                let wn = wfull(t, m, dw);
                dz = z;
                dw = wn;
                t = s.zero;
                m = 0;
                st.rebases += 1;
                z = T::zr(s, t, m) + dz;
            }
        }
    }

    /// Pixelschleife in **skaliertem f64** (unterhalb der f64-Grenze, statt floatexp): Abweichungen
    /// und Tangente als `ã·2^E` mit gemeinsamem Exponenten E je Pixel, Referenzwerte als f64.
    /// Terme zweiter Ordnung bekommen den Faktor `S = 2^E` (Unterlauf zu 0 ist dort richtig: sie sind
    /// dann relativ < 2^-1000). Vergleiche mit Referenzwerten (`diffabs`, Zweigwahl, Rebasing) über
    /// `X·2^-E` mit Sättigung. Das Rebasing am kritischen Punkt rechnet den nächsten Schritt gleich
    /// mit (`δz' = z·w + δc` relativ zu `(C, 0)`), damit das makroskopische `w` nicht skaliert werden
    /// muss. Nicht darstellbare Lagen (Zweigwechsel-Sprung bei Barnsley I/II, Überlauf) geben
    /// `finite = false`: Das Pixel rechnet dann in floatexp neu.
    fn run_scaled(&self, s: &Slot, d: Cx<FloatExp>, st: &mut TileStats) -> Out {
        let k = self.kind;
        let julia = self.julia;
        let detect = self.detect;
        let na = s.set.aux_count;
        let two = k.two();
        let bad = Out { px: RawPixel::default(), sigma: 0.0, finite: false };
        let zero = Cx::<f64>::zero();
        let off = s.off + d;
        // Startwerte (FloatExp) und gemeinsamer Exponent
        let (dz0, dw0, dc_fe) = if julia {
            (off, if matches!(k, Kind::FibM | Kind::FibC) { off } else { Cx::zero() }, Cx::<FloatExp>::zero())
        } else {
            match k {
                Kind::Spider => (Cx::zero(), off, off),
                Kind::B1 | Kind::B2 | Kind::B3 => (off, Cx::zero(), off),
                _ => (Cx::zero(), Cx::zero(), off),
            }
        };
        let sp_fe = Cx::new(self.spacing_fe.scale(self.cos), self.spacing_fe.scale(self.sin));
        let top = |c: Cx<FloatExp>| c.re.abs().max(c.im.abs());
        let start = top(dz0).max(top(dw0)).max(top(dc_fe)).max(top(sp_fe));
        if start.is_zero() {
            return bad;
        }
        let mut e: i64 = start.to_mant_exp().1;
        let sc = |c: Cx<FloatExp>, e: i64| -> Cx<f64> { Cx::new(scale_fe(c.re, -e), scale_fe(c.im, -e)) };
        let mut az = sc(dz0, e);
        let mut aw = sc(dw0, e);
        let mut g = sc(dc_fe, e);
        let mut s2 = p2(e);
        let tc_fe = if julia { Cx::zero() } else { sp_fe };
        let mut tcs = sc(tc_fe, e);
        let (mut tz, mut tw) = if julia {
            let t = sc(sp_fe, e);
            (t, if matches!(k, Kind::FibM | Kind::FibC) { t } else { zero })
        } else {
            match k {
                Kind::Spider => (zero, sc(sp_fe, e)),
                Kind::B1 | Kind::B2 | Kind::B3 => (sc(sp_fe, e), zero),
                _ => (zero, zero),
            }
        };
        let cref = Cx::new(s.c_ref.re.to_f64(), s.c_ref.im.to_f64());
        let c_full = cref + Cx::new((dc_fe.re).to_f64(), (dc_fe.im).to_f64());
        let pp = self.pp;
        let crit = matches!(k, Kind::FibM | Kind::FibC | Kind::B3);
        let mut sigma = 0.0f64;
        let mut hard = false;
        let (mut t, mut m) = (0usize, 0usize);
        // nach einem Rebasing am kritischen Punkt: w als Vollwert (unskaliert) für genau einen Schritt
        let mut w_full: Option<Cx<f64>> = None;
        let mut n = 0u64;
        let max = self.max_iter;
        let eps = DETECT_EPS;
        let fin = |px: RawPixel, sigma: f64, hard: bool| -> Out {
            let mut px = px;
            if detect && (hard || (px.flags & flags::ESCAPED != 0 && !(sigma <= DETECT_TAU))) {
                px.flags |= flags::APPROX;
            }
            Out { px, sigma, finite: true }
        };
        loop {
            let zr = s.z64[t][m];
            let zfull = zr + az.scale(s2);
            let norm = zfull.norm();
            if !(norm <= self.r2) {
                if norm.is_nan() {
                    return bad;
                }
                st.iterations += n;
                let px = RawPixel { n: crate::render::sat_u32(n), frac: smooth_frac(norm, self.ln_r, self.degree), de: 0.0, flags: flags::ESCAPED };
                return fin(px, sigma, hard);
            }
            if n >= max {
                st.iterations += max;
                st.interior += 1;
                return fin(interior_px(max), sigma, hard);
            }
            let wr = if two { s.a64[t][m * na] } else { zero };
            let wfull = match w_full {
                Some(wf) => wf,
                None => wr + aw.scale(s2),
            };
            let mut plus = true;
            let mut event = false;
            let (az1, aw1) = match (k, w_full) {
                // erster Schritt nach dem Rebasing am kritischen Punkt (Z = W = 0): δz' = δz·w + δc
                (Kind::FibM, Some(wf)) => (az * wf + g, az),
                (Kind::FibC, Some(wf)) => {
                    let q = az * wf;
                    (Cx::new(q.re.abs(), q.im) + g, az)
                }
                (Kind::Phoenix, _) => ((zr.mul2() + az.scale(s2)) * az + g + pp * aw, az),
                (Kind::Spider, _) => {
                    let a = (zr.mul2() + az.scale(s2)) * az + aw;
                    (a, aw.scale(0.5) + a)
                }
                (Kind::FibM, None) => (wr * az + zr * aw + (az * aw).scale(s2) + g, az),
                (Kind::FibC, None) => {
                    let pr = s.a64[t][m * na + 1];
                    let dp = wr * az + zr * aw + (az * aw).scale(s2);
                    (Cx::new(diffabs(mul_p2(pr.re, -e), dp.re), dp.im) + g, az)
                }
                (Kind::B1 | Kind::B2, _) => {
                    let (ref_plus, pix_plus) = if k == Kind::B2 {
                        let q = s.a64[t][m * na];
                        let dq = (az * c_full + zr * g).im;
                        (!(q.im < 0.0), !(mul_p2(q.im, -e) + dq < 0.0))
                    } else {
                        (!(zr.re < 0.0), !(mul_p2(zr.re, -e) + az.re < 0.0))
                    };
                    plus = pix_plus;
                    let sp = if plus { 1.0 } else { -1.0 };
                    let mut a = az * c_full + Cx::new(zr.re - sp, zr.im) * g;
                    if ref_plus != pix_plus {
                        event = true;
                        let jump = cref.scale(if ref_plus { 2.0 } else { -2.0 });
                        a = a + Cx::new(mul_p2(jump.re, -e), mul_p2(jump.im, -e));
                    }
                    (a, zero)
                }
                (Kind::B3, _) => {
                    let xs = mul_p2(zr.re, -e);
                    let dm = diffmin(xs, az.re);
                    let x = zr.re + az.re * s2;
                    let mn = if x <= 0.0 { x } else { 0.0 };
                    ((zr.mul2() + az.scale(s2)) * az + cref.scale(dm) + g.scale(mn), zero)
                }
            };
            if detect {
                let z = zfull;
                let (tz1, tw1) = match k {
                    Kind::Phoenix => (z.mul2() * tz + pp * tw + tcs, tz),
                    Kind::Spider => {
                        let a = z.mul2() * tz + tw;
                        (a, tw.scale(0.5) + a)
                    }
                    Kind::FibM => (wfull * tz + z * tw + tcs, tz),
                    Kind::FibC => {
                        let tp = wfull * tz + z * tw;
                        let pf = z * wfull;
                        let re = if pf.re < 0.0 { -tp.re } else { tp.re };
                        (Cx::new(re, tp.im) + tcs, tz)
                    }
                    Kind::B1 | Kind::B2 => (barnsley12_tangent(z, plus, c_full, tz, tcs), zero),
                    Kind::B3 => (barnsley3_tangent(z, c_full, tz, tcs), zero),
                };
                tz = tz1;
                tw = tw1;
            }
            st.steps += 1;
            n += 1;
            (t, m) = if w_full.is_some() { (s.zero, 1.min(s.set.tracks[s.zero].z.len() - 1)) } else { s.next(t, m) };
            if w_full.is_some() && s.set.tracks[s.zero].z.len() < 2 {
                // Nullspur ohne Folgewert: nicht darstellbar, in floatexp neu
                return bad;
            }
            w_full = None;
            az = az1;
            aw = aw1;
            if !(az.re.is_finite() && az.im.is_finite() && aw.re.is_finite() && aw.im.is_finite()) {
                return bad;
            }
            if detect {
                let sig = (tz.norm() + tw.norm()).sqrt();
                let err = if k == Kind::Spider { az.abs() + aw.abs() } else { az.abs() };
                let inc = if sig == 0.0 || !sig.is_finite() { f64::INFINITY } else { eps * err / sig };
                let inc = if inc.is_nan() { f64::INFINITY } else { inc };
                sigma += inc;
                if event && !(inc <= DETECT_TAU) {
                    hard = true;
                }
            }
            // Rebasing auf die Nullspur
            let zr1 = s.z64[t][m];
            if crit {
                // |z| < |δz| in Einheiten von 2^E (Referenzwert gesättigt skaliert)
                let zs = Cx::new(mul_p2(zr1.re, -e), mul_p2(zr1.im, -e)) + az;
                if zs.norm() < az.norm() {
                    // z (skaliert) und w (Vollwert) für den kombinierten Schritt auf der Nullspur
                    let wf = if two { s.a64[t][m * na] + aw.scale(s2) } else { zero };
                    az = zs;
                    aw = zero;
                    w_full = Some(wf);
                    t = s.zero;
                    m = 0;
                    st.rebases += 1;
                    if !(az.re.is_finite() && az.im.is_finite()) {
                        return bad;
                    }
                }
            }
            if w_full.is_none() && s.open_end(t, m) {
                // Vollwerte als neue Abweichung zur Nullspur (Index 0, Zustand 0)
                let zf = zr1 + az.scale(s2);
                let wf = if two { s.a64[t][m * na] + aw.scale(s2) } else { zero };
                let mag = zf.re.abs().max(zf.im.abs()).max(wf.re.abs()).max(wf.im.abs());
                if !(mag > 0.0 && mag.is_finite()) {
                    return bad;
                }
                let e_new = frexp_exp(mag);
                let r = p2(e - e_new);
                tz = tz.scale(r);
                tw = tw.scale(r);
                e = e_new;
                s2 = p2(e);
                az = zf.scale(p2(-e));
                aw = wf.scale(p2(-e));
                g = sc(dc_fe, e);
                tcs = sc(tc_fe, e);
                t = s.zero;
                m = 0;
                st.rebases += 1;
            }
            // Exponent nachführen (|ã| in [2^-64, 2^64])
            let mag = az.re.abs().max(az.im.abs()).max(aw.re.abs()).max(aw.im.abs());
            if mag > 0.0 && !(mag > 1.0 / 18446744073709551616.0 && mag < 18446744073709551616.0) {
                let de = frexp_exp(mag);
                let r = p2(-de);
                az = az.scale(r);
                aw = aw.scale(r);
                tz = tz.scale(r);
                tw = tw.scale(r);
                e += de;
                s2 = p2(e);
                g = sc(dc_fe, e);
                tcs = sc(tc_fe, e);
            }
        }
    }

    /// Rechnet markierte Pixel mit Nachreferenzen nach (`items`: x, y, Ergebnis, Σ; in place).
    fn repair(&self, items: &mut [(u32, u32, RawPixel, f64)], cancel: &AtomicBool) -> Result<(), Cancelled> {
        let mut tried: Vec<usize> = vec![1; items.len()]; // Slot 0 ist schon gerechnet
        let flagged = |items: &[(u32, u32, RawPixel, f64)]| items.iter().filter(|it| it.2.flags & flags::APPROX != 0).count();
        let mut new_slot = false;
        loop {
            let slots: Vec<Arc<Slot>> = self.slots.read().expect("Referenzen").clone();
            let before = flagged(items);
            // vorhandene Referenzen, nächste zuerst
            items.par_iter_mut().zip(tried.par_iter_mut()).with_max_len(1).for_each(|((x, y, px, sg), tr)| {
                if px.flags & flags::APPROX == 0 || *tr >= slots.len() {
                    *tr = slots.len();
                    return;
                }
                let d = self.offset(*x, *y);
                let mut order: Vec<(f64, usize)> =
                    (*tr..slots.len()).map(|i| ((slots[i].off + d).abs().log2_abs(), i)).collect();
                order.sort_by(|a, b| a.0.total_cmp(&b.0));
                // höchstens die drei nächsten Nachreferenzen (sie teilen am ehesten die Zweigfolge des
                // Pixels); erschöpft (präzisionschaotisches Gebiet): nur noch die nächste
                order.truncate(if self.exhausted.load(Ordering::Relaxed) { 1 } else { 3 });
                let mut st = TileStats::default();
                for (_, i) in order {
                    if is_cancelled(cancel) {
                        return;
                    }
                    let o = self.run_slot(&slots[i], *x, *y, &mut st);
                    if o.px.flags & flags::APPROX == 0 {
                        *px = o.px;
                        *sg = o.sigma;
                        self.repaired.fetch_add(1, Ordering::Relaxed);
                        break;
                    }
                }
                *tr = slots.len();
            });
            if is_cancelled(cancel) {
                return Err(Cancelled);
            }
            // Hilft eine neue Nachreferenz kaum (präzisionschaotische Pixel, z. B. Barnsley im Chaos),
            // keine weiteren rechnen: Die Pixel bleiben markiert.
            let after = flagged(items);
            if new_slot && before - after < (before / 50).max(16) {
                self.exhausted.store(true, Ordering::Relaxed);
            }
            if self.exhausted.load(Ordering::Relaxed) {
                return Ok(());
            }
            // neue Nachreferenz am markierten Pixel mit dem größten n
            let best = items.iter().filter(|it| it.2.flags & flags::APPROX != 0).max_by_key(|it| it.2.n).map(|it| (it.0, it.1));
            let Some((bx, by)) = best else { return Ok(()) };
            if slots.len() >= self.max_refs {
                return Ok(());
            }
            let pt = RefPoint::pixel_of(&self.loc, bx, by, self.width, self.height);
            let r = crate::hp_two::compute_reference(&self.loc, &pt, self.height, cancel, &|_| {})?;
            let set = r.generic.expect("Referenzsatz");
            let slot = Arc::new(Slot::new(set, &self.loc, self.julia, self.f64_path || self.scaled));
            {
                let mut g = self.slots.write().expect("Referenzen");
                if g.len() >= self.max_refs {
                    return Ok(());
                }
                g.push(slot);
            }
            self.rerefs.fetch_add(1, Ordering::Relaxed);
            new_slot = true;
        }
    }
}

/// `2^k` als f64 (gesättigt: 0 unter 2^-1074, ∞ über 2^1023).
#[inline(always)]
fn p2(k: i64) -> f64 {
    if k > 1023 {
        f64::INFINITY
    } else if k >= -1022 {
        f64::from_bits(((k + 1023) as u64) << 52)
    } else if k >= -1074 {
        f64::from_bits(1u64 << (k + 1074))
    } else {
        0.0
    }
}

/// `x·2^k` ohne NaN (0 bleibt 0, Über-/Unterlauf gesättigt).
#[inline(always)]
fn mul_p2(x: f64, k: i64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    let ex = frexp_exp(x);
    if ex + k > 1024 {
        return f64::INFINITY.copysign(x);
    }
    if ex + k < -1080 {
        return 0.0;
    }
    // in zwei Schritten (2^k allein könnte über- bzw. unterlaufen)
    let h = k / 2;
    x * p2(h) * p2(k - h)
}

/// Exponent e mit |x| = m·2^e, m ∈ [0.5, 1) (x endlich, ≠ 0).
#[inline(always)]
fn frexp_exp(x: f64) -> i64 {
    let b = ((x.to_bits() >> 52) & 0x7ff) as i64;
    if b == 0 {
        // subnormal
        let m = x.abs() * f64::from_bits(((64 + 1023) as u64) << 52);
        return frexp_exp(m) - 64;
    }
    b - 1022
}

/// floatexp-Wert `x·2^k` als f64 (gesättigt).
#[inline(always)]
fn scale_fe(x: FloatExp, k: i64) -> f64 {
    let (m, e) = x.to_mant_exp();
    if m == 0.0 {
        return 0.0;
    }
    mul_p2(m, e + k)
}

/// Rechnet eine Kachel (Zeilen parallel im rayon-Pool des Aufrufers), danach die markierten Pixel
/// mit Nachreferenzen.
pub fn two_tile(ctx: &TwoContext, tile: &Tile, cancel: &AtomicBool, progress: Progress<'_>) -> Result<(RawImage, TileStats), Cancelled> {
    let t0 = Instant::now();
    let (ow, oh) = (tile.out_width(), tile.out_height());
    let done = AtomicU64::new(0);
    let s0 = ctx.slots.read().expect("Referenzen")[0].clone();
    // Parallel über Pixelgruppen (nicht Zeilen): Die Engine rechnet teure CPU-Pixel in schmalen
    // Bändern (wenige Zeilen), dort wäre Zeilen-Parallelität auf wenige Threads begrenzt.
    const CHUNK: u32 = 32;
    let n = ow * oh;
    let nchunks = n.div_ceil(CHUNK);
    let parts: Vec<(Vec<(RawPixel, f64)>, TileStats)> = (0..nchunks)
        .into_par_iter()
        .map(|c| {
            let mut st = TileStats::default();
            let (lo, hi) = (c * CHUNK, (c * CHUNK + CHUNK).min(n));
            let mut part = Vec::with_capacity((hi - lo) as usize);
            for k in lo..hi {
                if is_cancelled(cancel) {
                    break;
                }
                let (x, y) = tile.frame_pixel(k % ow, k / ow);
                let o = ctx.run_slot(&s0, x, y, &mut st);
                part.push((o.px, o.sigma));
                st.pixels += 1;
            }
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            if d.is_multiple_of(16) || d == nchunks as u64 {
                progress(d as f32 / nchunks.max(1) as f32);
            }
            (part, st)
        })
        .collect();
    if is_cancelled(cancel) {
        return Err(Cancelled);
    }
    let mut img = RawImage { width: ow, height: oh, pixels: Vec::with_capacity((ow * oh) as usize) };
    let mut stats = TileStats::default();
    let mut flagged: Vec<(usize, (u32, u32, RawPixel, f64))> = Vec::new();
    for (part, st) in parts {
        for (px, sg) in part {
            if ctx.rereference && px.flags & flags::APPROX != 0 {
                let k = img.pixels.len() as u32;
                let (x, y) = tile.frame_pixel(k % ow, k / ow);
                flagged.push((img.pixels.len(), (x, y, px, sg)));
            }
            img.pixels.push(px);
        }
        stats.add(&st);
    }
    if !flagged.is_empty() {
        let mut items: Vec<(u32, u32, RawPixel, f64)> = flagged.iter().map(|f| f.1).collect();
        ctx.repair(&mut items, cancel)?;
        for (k, it) in flagged.iter().zip(items) {
            img.pixels[k.0] = it.2;
        }
    }
    stats.seconds = t0.elapsed().as_secs_f64();
    Ok((img, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;

    /// f64- und floatexp-Weg liefern dasselbe Bild (flacher Deep-Ort).
    #[test]
    fn f64_and_floatexp_agree() {
        for (f, re, im, z, julia) in [
            (FormulaId::Phoenix, "-0.4229451960", "-0.4804570925", 30.0, None),
            (FormulaId::FibonacciMandelbrot, "-0.35", "0.4", 25.0, None),
            (FormulaId::FibonacciCeltic, "-2.0017166", "0.0279228", 25.0, None),
            (FormulaId::Barnsley3, "0.1", "0.5", 25.0, Some((0.1, 0.36))),
            (FormulaId::Barnsley1, "0.62", "1.08", 25.0, None),
            (FormulaId::Spider, "-0.1972541411", "-0.1191569984", 30.0, None),
            (FormulaId::FibonacciMandelbrot, "0.2317217666362987691", "0.7426731582559047088", 50.0, Some((0.27862, -0.65962))),
        ] {
            let mut loc = Location::from_decimal(f, re, im, z).unwrap();
            loc.julia = julia;
            loc.max_iter = 400;
            let frame = FrameSpec::new(&loc, 24, 14);
            let cancel = AtomicBool::new(false);
            let r = crate::reference::auto_reference(&frame, &Default::default(), &cancel, &no_progress).unwrap();
            let set = r.generic.clone().unwrap();
            let a = TwoContext::new(&frame, set.clone(), TwoOptions { detect: Some(false), rereference: false, ..Default::default() });
            let b = TwoContext::new(&frame, set.clone(), TwoOptions { detect: Some(false), rereference: false, force_floatexp: true, ..Default::default() });
            let (ia, _) = two_tile(&a, &frame.full_tile(), &cancel, &no_progress).unwrap();
            let (ib, _) = two_tile(&b, &frame.full_tile(), &cancel, &no_progress).unwrap();
            let c = TwoContext::new(&frame, set.clone(), TwoOptions { detect: Some(false), rereference: false, force_scaled: true, ..Default::default() });
            let (ic, _) = two_tile(&c, &frame.full_tile(), &cancel, &no_progress).unwrap();
            let same = ia.pixels.iter().zip(&ib.pixels).filter(|(p, q)| p.n == q.n && p.flags == q.flags).count();
            assert!(same * 100 >= ia.pixels.len() * 98, "{f:?}: {same}/{}", ia.pixels.len());
            let same = ic.pixels.iter().zip(&ib.pixels).filter(|(p, q)| p.n == q.n && p.flags == q.flags).count();
            assert!(same * 100 >= ia.pixels.len() * 98, "{f:?} skaliert: {same}/{}", ia.pixels.len());
        }
    }
}
