//! Lyapunov tief (Klasse K9, P4-C4): reelle Perturbation mit Phasen-Spuren.
//!
//! Herleitung: `docs/herleitung/k9-lyapunov-labor.md` §1 (Plan `tiefzoom-alle-formeln.md` §4.8).
//!
//! **Pixel** `(A, B) = (A₀ + δA, B₀ + δB)` relativ zum Referenzparameter, Zustand `(δu, Spur t,
//! Index m)` mit dem Vollwert `u = U^t_m + δu` (`u = x − ½`). Ein Schritt mit der Rate des
//! Fahrplans (`R` = Referenzrate, `δr = δA` bzw. `δB`, `r = R + δr`):
//! ```text
//! δu' = −R·(2U + δu)·δu + δr·(¼ − u²)          (exakt, ¼ − u² = (½ + u)(½ − u) beschränkt)
//! ```
//! **Rebasing** (Zhuoran, „ein Orbit je Phase“): Ist `|u| < |δu|`, dann `δu ← u` auf der Spur, die
//! beim kritischen Punkt `u = 0` mit dem Fahrplan des Pixels ab hier beginnt
//! (`crate::hp_lyap::Layout::target`). Am offenen Spurende (Flucht der Referenz) ebenso.
//!
//! **Exponent:** `λ = (1/N)·Σ ln|2·r_k·u_{k+1}|` über die Summenschritte (Vollwerte, relativ genau
//! dank Rebasing). **Log-Boden an der Pixelauflösung** (Nutzerentscheidung, Spezifikationsänderung
//! `formeln.md` §2.11): statt `max(|…|, 10⁻³⁰)` gilt `|2r|·max(|u|, min(σ, 2⁻²⁰))` mit der Ausdehnung
//! des Pixels `σ = |∂u/∂(A,B)|·s` (Tangente `T ← f_u·T + f_r·e` in f64, Pixelabstand `s`). Das ist
//! eine natürliche Kantenglättung der superstabilen Kurven (λ → −∞); die Kappe 2⁻²⁰ hält den Boden
//! in chaotischen Bereichen (σ makroskopisch) wirkungslos.
//!
//! **Zahlentyp:** f64, solange Pixelabstand und alle Spurwerte über 2⁻⁹⁵⁰ liegen, sonst floatexp.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rayon::prelude::*;

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

use crate::frame::{Cancelled, FrameSpec, Progress, Tile, is_cancelled};
use crate::hp::{cx_fe, fe_of};
use crate::hp_lyap::{Layout, WARMUP, phase, seq_of};
use crate::hpstep::{GenSet, TrackEnd};
use crate::render::{TileStats, sat_u32};
use crate::types::{OrbitZ, RawImage, RawPixel, flags};

/// Kappe des Log-Bodens (Ausdehnung des Pixels in `u`).
pub const FLOOR_CAP: f64 = 9.5367431640625e-7; // 2^-20
/// Detektor: Schwelle in Pixeln und Rundungsfehler je Schritt.
pub const DETECT_TAU: f64 = 1e-3;
const DETECT_EPS: f64 = 8.0 * 1.1102230246251565e-16;
/// Tangente: Begrenzung gegen Überlauf (nur die Größe zählt, und nur unterhalb der Kappe).
const T_MAX: f64 = 1e150;

/// Optionen für [`LyapContext::new`].
#[derive(Clone, Copy, Debug, Default)]
pub struct LyapOptions {
    /// Fehlerschranke Σ (Validierung).
    pub detect: bool,
    /// Nur floatexp (Gegenprobe des f64-Wegs).
    pub force_floatexp: bool,
}

/// Alles, was die Pixel eines Lyapunov-Bildes brauchen.
pub struct LyapContext {
    set: Arc<GenSet>,
    seq: Vec<bool>,
    lay: Layout,
    a0: f64,
    b0: f64,
    /// Bildmitte − Referenzparameter
    offset_fe: Cx<FloatExp>,
    spacing_fe: FloatExp,
    cos: f64,
    sin: f64,
    w: f64,
    h: f64,
    n_sum: u64,
    detect: bool,
    use_f64: bool,
    /// Spurwerte als f64 (nur mit `use_f64`)
    tracks64: Vec<Vec<f64>>,
}

impl LyapContext {
    pub fn new(frame: &FrameSpec, set: Arc<GenSet>, opts: LyapOptions) -> LyapContext {
        let loc = frame.location;
        let refpoint = set.c.as_ref().expect("Referenzparameter");
        let offset_fe = -cx_fe(refpoint.offset_from(loc));
        let (a0, b0) = refpoint.to_f64();
        let seq = seq_of(&loc.lyapunov_seq);
        let lay = Layout::new(seq.len());
        let spacing = loc.spacing(frame.height);
        let (cos, sin) = loc.rotation_cos_sin();
        let min_track = set
            .tracks
            .iter()
            .flat_map(|t| t.z.iter())
            .filter(|o| o.re != 0.0)
            .map(|o| o.log2_abs())
            .fold(f64::INFINITY, f64::min);
        let use_f64 = !opts.force_floatexp && spacing.log2_abs() > -950.0 && min_track > -950.0;
        LyapContext {
            n_sum: loc.max_iter.max(1),
            seq,
            lay,
            a0,
            b0,
            offset_fe,
            spacing_fe: fe_of(spacing),
            cos,
            sin,
            w: frame.width as f64,
            h: frame.height as f64,
            detect: opts.detect,
            use_f64,
            tracks64: if use_f64 { set.tracks.iter().map(|t| t.z.iter().map(|o| o.to_f64().0).collect()).collect() } else { Vec::new() },
            set,
        }
    }

    pub fn set(&self) -> &Arc<GenSet> {
        &self.set
    }

    /// Zahlentyp für die Statuszeile.
    pub fn number_label(&self) -> &'static str {
        if self.use_f64 { "f64" } else { "floatexp" }
    }

    #[inline]
    fn rot(&self, x: f64, y: f64) -> (f64, f64) {
        let dx = x + 0.5 - self.w / 2.0;
        let dy = self.h / 2.0 - (y + 0.5);
        (dx * self.cos - dy * self.sin, dx * self.sin + dy * self.cos)
    }

    /// Pixelversatz `(δA, δB)` zum Referenzparameter (Bruchteile von Pixeln erlaubt).
    fn delta_at(&self, x: f64, y: f64) -> Cx<FloatExp> {
        let (rx, ry) = self.rot(x, y);
        self.offset_fe + Cx::new(self.spacing_fe.scale(rx), self.spacing_fe.scale(ry))
    }

    /// Ein Pixel.
    pub fn pixel(&self, x: u32, y: u32) -> RawPixel {
        self.pixel_checked_at(x as f64, y as f64, self.detect).0
    }

    /// Ein Pixel mit Fehlerschranke Σ (Pixel).
    pub fn pixel_checked(&self, x: u32, y: u32) -> (RawPixel, f64) {
        self.pixel_checked_at(x as f64, y as f64, true)
    }

    /// Wie [`LyapContext::pixel_checked`] an einer beliebigen Stelle (Bildpixel, Bruchteile erlaubt).
    pub fn pixel_checked_at(&self, x: f64, y: f64, detect: bool) -> (RawPixel, f64) {
        let d = self.delta_at(x, y);
        let mut st = TileStats::default();
        let cancel = AtomicBool::new(false);
        if self.use_f64 && !detect {
            (self.run64(d, &mut st, &cancel), 0.0)
        } else if self.use_f64 {
            self.run::<f64>(d, detect, &mut st, &cancel)
        } else {
            self.run::<FloatExp>(d, detect, &mut st, &cancel)
        }
    }

    /// Schneller Weg ohne Detektor (`use_f64`): dieselbe Rechnung wie [`LyapContext::run`] mit
    /// vorab gewandelten Spurwerten; die Logarithmen werden als Produkt mit getrenntem Exponenten
    /// gesammelt (ein `ln` je Pixel statt je Schritt), die Tangente nur bei Bedarf normiert.
    fn run64(&self, d: Cx<FloatExp>, st: &mut TileStats, cancel: &AtomicBool) -> RawPixel {
        let n_sum = self.n_sum;
        let total = WARMUP + n_sum;
        let l = self.seq.len();
        let (da, db) = (d.re.to_f64(), d.im.to_f64());
        let (ra, rb) = (self.a0 + da, self.b0 + db);
        let s = self.spacing_fe.to_f64();
        let mut t = 0usize;
        let mut m = 0usize;
        let mut du = 0.0f64;
        let (mut ta, mut tb) = (0.0f64, 0.0f64);
        // Σ ln v = ln(prod) + e2·ln 2
        let mut prod = 1.0f64;
        let mut e2 = 0i64;
        let fin = |lambda: f64, st: &mut TileStats, steps: u64| -> RawPixel {
            st.iterations += steps;
            st.steps += steps;
            RawPixel { n: sat_u32(n_sum), frac: 0.0, de: lambda as f32, flags: flags::LYAPUNOV }
        };
        for n in 0..total {
            if n & 0xFFFF == 0 && n > 0 && is_cancelled(cancel) {
                return RawPixel { flags: flags::PENDING, ..Default::default() };
            }
            let tr = &self.tracks64[t];
            if m + 1 >= tr.len() {
                du += tr[m];
                t = self.lay.target(n);
                m = 0;
                st.rebases += 1;
            }
            let tr = &self.tracks64[t];
            let is_b = self.seq[phase(n, l)];
            let (rr, r, dr) = if is_b { (self.b0, rb, db) } else { (self.a0, ra, da) };
            let uu = tr[m];
            let u_old = uu + du;
            let fu = -2.0 * r * u_old;
            let xf = (0.5 + u_old) * (0.5 - u_old);
            ta = fu * ta + if is_b { 0.0 } else { xf };
            tb = fu * tb + if is_b { xf } else { 0.0 };
            if ta.abs().max(tb.abs()) > T_MAX {
                let tn = ta.hypot(tb);
                ta *= T_MAX / tn;
                tb *= T_MAX / tn;
            }
            du = -(rr * (uu + uu + du) * du) + dr * xf;
            m += 1;
            let u1 = tr[m] + du;
            if !((u1 + 0.5).abs() <= 1e10) {
                return fin(10.0, st, n + 1);
            }
            if n >= WARMUP {
                let au = u1.abs();
                let v = if au >= FLOOR_CAP {
                    au
                } else {
                    let sig = s * ta.hypot(tb);
                    au.max(sig.min(FLOOR_CAP)).max(f64::MIN_POSITIVE)
                };
                prod *= 2.0 * r.abs() * v;
                // Mantisse in [0,5; 1) halten (exakt über die Bits)
                let bits = prod.to_bits();
                let ex = ((bits >> 52) & 0x7ff) as i64;
                if ex == 0 || ex == 0x7ff {
                    // 0, subnormal oder nicht endlich: langsam (selten)
                    let (mm, ee) = fz_num::floatexp::frexp(prod);
                    prod = mm;
                    e2 += ee as i64;
                } else {
                    e2 += ex - 1022;
                    prod = f64::from_bits((bits & !(0x7ffu64 << 52)) | (1022u64 << 52));
                }
            }
            if u1.abs() < du.abs() {
                du = u1;
                t = self.lay.target(n + 1);
                m = 0;
                st.rebases += 1;
            }
        }
        let sum = prod.ln() + e2 as f64 * std::f64::consts::LN_2;
        fin(sum / n_sum as f64, st, total)
    }

    #[inline(always)]
    fn val<T: Real>(o: &OrbitZ) -> T {
        if o.re == 0.0 { T::zero() } else { T::from_mant_exp(o.re, o.exp_re as i64) }
    }

    /// Pixelschleife; Rückgabe Ergebnis und Σ (0 ohne Detektor).
    fn run<T: Real>(&self, d: Cx<FloatExp>, detect: bool, st: &mut TileStats, cancel: &AtomicBool) -> (RawPixel, f64) {
        let n_sum = self.n_sum;
        let total = WARMUP + n_sum;
        let l = self.seq.len();
        let (da, db) = (T::from_mant_exp(d.re.to_mant_exp().0, d.re.to_mant_exp().1), T::from_mant_exp(d.im.to_mant_exp().0, d.im.to_mant_exp().1));
        let ra = self.a0 + d.re.to_f64();
        let rb = self.b0 + d.im.to_f64();
        let (ra_t, rb_t) = (T::from_f64(self.a0), T::from_f64(self.b0));
        let s = T::from_mant_exp(self.spacing_fe.to_mant_exp().0, self.spacing_fe.to_mant_exp().1);
        let cap = T::from_f64(FLOOR_CAP);
        let tiny = T::from_mant_exp(1.0, -60000);
        let ln2 = std::f64::consts::LN_2;
        let mut t = 0usize;
        let mut m = 0usize;
        let mut du = T::zero();
        let (mut ta, mut tb) = (0.0f64, 0.0f64);
        let mut sum = 0.0f64;
        let mut sigma = 0.0f64;
        let fin = |lambda: f64, sigma: f64, st: &mut TileStats, steps: u64| -> (RawPixel, f64) {
            st.iterations += steps;
            st.steps += steps;
            let mut fl = flags::LYAPUNOV;
            if detect && !(sigma <= DETECT_TAU) {
                fl |= flags::APPROX;
            }
            (RawPixel { n: sat_u32(n_sum), frac: 0.0, de: lambda as f32, flags: fl }, sigma)
        };
        for n in 0..total {
            if n & 0xFFFF == 0 && n > 0 && is_cancelled(cancel) {
                return (RawPixel { flags: flags::PENDING, ..Default::default() }, 0.0);
            }
            // offenes Spurende (Flucht der Referenz): auf die Phasen-Spur ab hier
            let tr = &self.set.tracks[t];
            if m + 1 >= tr.z.len() {
                if !tr.end.is_open() && tr.end != TrackEnd::Length {
                    unreachable!("Lyapunov-Spuren enden offen");
                }
                du = Self::val::<T>(&tr.z[m]) + du;
                t = self.lay.target(n);
                m = 0;
                st.rebases += 1;
            }
            let tr = &self.set.tracks[t];
            let is_b = self.seq[phase(n, l)];
            let (rr, r, dr) = if is_b { (rb_t, rb, db) } else { (ra_t, ra, da) };
            let uu = Self::val::<T>(&tr.z[m]);
            let u_old = (uu + du).to_f64();
            // Tangente T = ∂u/∂(A, B) mit dem alten u
            let fu = -2.0 * r * u_old;
            let xf = (0.5 + u_old) * (0.5 - u_old);
            ta = fu * ta + if is_b { 0.0 } else { xf };
            tb = fu * tb + if is_b { xf } else { 0.0 };
            let tn = ta.hypot(tb);
            if tn > T_MAX {
                ta *= T_MAX / tn;
                tb *= T_MAX / tn;
            }
            // δu' = −R(2U + δu)δu + δr(¼ − u²)
            du = -(rr * (uu.mul2() + du) * du) + dr * T::from_f64(xf);
            m += 1;
            let u1 = Self::val::<T>(&tr.z[m]) + du;
            let un = u1.to_f64();
            if !((un + 0.5).abs() <= 1e10) {
                return fin(10.0, sigma, st, n + 1);
            }
            let tn = ta.hypot(tb);
            if n >= WARMUP {
                // ln|2r| + ln max(|u|, min(σ, Kappe)), σ = |T|·s
                let sig = s * T::from_f64(tn);
                let floor = if sig < cap { sig } else { cap };
                let au = u1.abs();
                let v = if au > floor { au } else { floor };
                let v = if v > tiny { v } else { tiny };
                sum += (2.0 * r).abs().ln() + v.log2_abs() * ln2;
            }
            if detect {
                let sg = (s * T::from_f64(tn)).to_f64();
                let e = DETECT_EPS * du.abs().to_f64();
                if sg > 0.0 {
                    sigma += e / sg;
                } else if e > 0.0 {
                    sigma = f64::INFINITY;
                }
            }
            // Rebasing am kritischen Punkt u = 0 (Ziel: Phasen-Spur ab Schritt n + 1)
            if u1.abs() < du.abs() {
                du = u1;
                t = self.lay.target(n + 1);
                m = 0;
                st.rebases += 1;
            }
        }
        fin(sum / n_sum as f64, sigma, st, total)
    }
}

/// Rechnet eine Kachel (parallel über die Zeilen im rayon-Pool des Aufrufers).
pub fn lyap_tile(ctx: &LyapContext, tile: &Tile, cancel: &AtomicBool, progress: Progress<'_>) -> Result<(RawImage, TileStats), Cancelled> {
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
                let d = ctx.delta_at(x as f64, y as f64);
                let px = if ctx.use_f64 && !ctx.detect {
                    ctx.run64(d, &mut st, cancel)
                } else if ctx.use_f64 {
                    ctx.run::<f64>(d, ctx.detect, &mut st, cancel).0
                } else {
                    ctx.run::<FloatExp>(d, ctx.detect, &mut st, cancel).0
                };
                row.push(px);
                st.pixels += 1;
            }
            let dn = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress(dn as f32 / oh.max(1) as f32);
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
