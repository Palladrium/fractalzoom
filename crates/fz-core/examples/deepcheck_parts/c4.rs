//! P4-C4: Grundwahrheit, Prüflinge und Orte für Lyapunov (K9) und die neuen Formeln aus dem
//! Formel-Labor (Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid).
//!
//! - [`LaborTruth`]: direkte Iteration nach `docs/spec/formeln.md` §3 in Festkomma (`CFixed`,
//!   Division über `Elem`), unabhängig von `fz_core::hp_labor` (nur der Startpunkt des
//!   Pol-Mandelbrots kommt aus `hp_labor::pole_critical_points`).
//! - [`lyap_truth`]: λ in Festkomma mit der Tangente in f64 und dem Log-Boden der Tiefe
//!   (`render::lyapunov_deep`); [`validate_lyap`] vergleicht λ mit der Streuung auf einem Kreis
//!   (8 Punkte, Radius 10⁻³ Pixel), wie Plan §9 verlangt.
//! - [`render_c4`]: die C4-Pixelschleifen (`render::c4`) mit Detektor; [`render_c4_fast`] ohne.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use super::*;
use fz_core::hp_lyap::{WARMUP, phase, seq_of};
use fz_core::render::c4::{C4Context, c4_tile};
use fz_core::render::lyapunov_deep::FLOOR_CAP;
use fz_num::floatexp::{FloatExp, Real as _};
use fz_num::{CFixed, Elem};

/// Grundwahrheit Pol-Mandelbrot, Magnet-Potenz (ganzzahliges b), Newton-Hybrid.
pub struct LaborTruth {
    f: FormulaId,
    params: [f64; 4],
    loc: Location,
}

impl LaborTruth {
    pub fn for_location(loc: &Location) -> Option<LaborTruth> {
        fz_core::hp_labor::handles(loc.formula, &loc.params).then(|| LaborTruth { f: loc.formula, params: loc.params, loc: loc.clone() })
    }
}

fn mag2(z: &CFixed) -> f64 {
    let (a, b) = z.to_f64();
    a * a + b * b
}

impl Truth for LaborTruth {
    fn run_noisy(&self, cx: &Fixed, cy: &Fixed, max_iter: u64, noise: Option<Noise>) -> Option<Outcome> {
        let fr = cx.frac();
        let bits = 64 * fr as u32;
        let mut e = Elem::new(fr);
        let pix = CFixed::new(cx.clone(), cy.clone());
        let julia = self.loc.julia.is_some();
        let p = &self.params;
        let (mut z, c) = if julia {
            let (re, im) = self.loc.julia_fixed(bits).expect("Julia-Parameter");
            (pix, CFixed::new(Fixed::from_ibig(&re, bits, fr), Fixed::from_ibig(&im, bits, fr)))
        } else {
            let z0 = match self.f {
                FormulaId::PoleMandelbrot => fz_core::hp_labor::pole_critical_points(p, &mut e).remove(0),
                _ => CFixed::zero(fr),
            };
            (z0, pix)
        };
        let one = CFixed::from_f64(1.0, 0.0, fr);
        let sched = fz_core::hp_labor::schedule(self.f, p);
        let m = fz_core::formula::hybrid_m(p);
        let b = fz_core::hp_labor::magnet_power_b(p).unwrap_or(2);
        let mut state = noise.map_or(0, |n| n.seed);
        let mut tmp = Fixed::zero(fr);
        let r2 = match self.f {
            FormulaId::MagnetPower => 1e4,
            _ => 1e6,
        };
        for n in 0..=max_iter {
            let q = mag2(&z);
            if !(q <= r2) {
                return Some(Outcome::Escaped(n));
            }
            if self.f == FormulaId::MagnetPower && mag2(&z.sub(&one)) < 1e-8 {
                return Some(Outcome::Converged { n, root: 0 });
            }
            if n == max_iter {
                break;
            }
            let ph = (n % sched.len() as u64) as usize;
            z = match self.f {
                f if fz_core::rotfold::active_params(f, p) => {
                    // gedrehte Faltung e^{iφ}·F(z) + c
                    let fz = fz_core::rotfold::fold_hp(&mut e, f, &z);
                    let rot = fz_core::rotfold::rot_hp(p, fr);
                    fz_core::rotfold::rotate_hp(&mut e, &rot, &fz).add(&c)
                }
                FormulaId::PoleMandelbrot => {
                    let w = z.sub(&CFixed::from_f64(p[1], p[2], fr));
                    let Some(iw) = e.crecip(&w) else { return Some(Outcome::Escaped(n + 1)) };
                    let epsf = Fixed::from_f64(p[0], fr);
                    e.csqr(&z).add(&c).add(&CFixed::new(e.mul(&iw.re, &epsf), e.mul(&iw.im, &epsf)))
                }
                FormulaId::MagnetPower => {
                    let num = e.csqr(&z).add(&c).sub(&one);
                    let mut z2 = z.clone();
                    z2.mul_small(2);
                    let den = z2.add(&c).sub(&CFixed::from_f64(2.0, 0.0, fr));
                    let Some(g) = e.cdiv(&num, &den) else { return Some(Outcome::Interior) };
                    if mag2(&g) > 1e30 {
                        return Some(Outcome::Escaped(n + 1));
                    }
                    let mut r = g.clone();
                    for _ in 1..b {
                        r = e.cmul(&r, &g);
                    }
                    r
                }
                _ => {
                    if !sched[ph] {
                        e.csqr(&z).add(&c)
                    } else {
                        // ((m−1)z^m + 1)/(m z^{m−1})
                        if z.is_zero() {
                            return Some(Outcome::Escaped(n));
                        }
                        let mut zm1 = z.clone();
                        for _ in 2..m {
                            zm1 = e.cmul(&zm1, &z);
                        }
                        let zm = e.cmul(&zm1, &z);
                        let mut num = zm.clone();
                        num.mul_small((m - 1) as u64);
                        let num = num.add(&one);
                        let mut den = zm1;
                        den.mul_small(m as u64);
                        let Some(v) = e.cdiv(&num, &den) else { return Some(Outcome::Escaped(n + 1)) };
                        v
                    }
                }
            };
            if let Some(nz) = noise {
                add_noise(&mut z.re, &mut tmp, &mut state, nz.shift);
                add_noise(&mut z.im, &mut tmp, &mut state, nz.shift);
            }
        }
        Some(Outcome::Interior)
    }
}

fn c4_render(loc: &Location, w: u32, h: u32, detect: bool) -> (RawImage, String, usize) {
    let cancel = AtomicBool::new(false);
    let frame = FrameSpec::new(loc, w, h);
    let r = reference::auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).expect("Referenz");
    let set = r.generic.clone().expect("Referenzsatz");
    let len = set.tracks[0].z.len();
    let nt = set.tracks.len();
    let ctx = C4Context::with_detect(&frame, set, detect).expect("C4-Formel");
    let (img, st) = c4_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    (img, format!("{} ({nt} Spuren, {} Rebasings)", ctx.number_label(), st.rebases), len)
}

/// Prüfling: C4-Pixelschleife mit Detektor Σ.
pub fn render_c4(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    c4_render(loc, w, h, true)
}

/// Prüfling: wie in der App (ohne Detektor, gemischt f64/floatexp).
pub fn render_c4_fast(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    c4_render(loc, w, h, false)
}

/// Ort aus Argumenten: `<formel> <re> <im> <zoom_log2> <max_iter> [jre jim|- -] [p0 p1 p2]`.
pub fn location_from_args(a: &[String]) -> Location {
    let f = FormulaId::all().find(|f| f.key() == a[0]).expect("Formel");
    let mut loc = Location::from_decimal(f, &a[1], &a[2], a[3].parse().expect("zoom_log2")).expect("Ort");
    loc.max_iter = a[4].parse().expect("max_iter");
    loc.julia = None;
    if let (Some(x), Some(y)) = (a.get(5), a.get(6))
        && x != "-"
    {
        loc.julia = Some((x.parse().expect("Julia re"), y.parse().expect("Julia im")));
    }
    for i in 0..3 {
        if let Some(v) = a.get(7 + i) {
            loc.params[i] = v.parse().expect("Parameter");
        }
    }
    loc
}

/// Ort als Textzeile.
pub fn c4_spot_line(loc: &Location) -> String {
    let (re, im) = loc.center_decimal();
    let (jr, ji) = loc.julia.map_or(("-".to_string(), "-".to_string()), |(a, b)| (format!("{a}"), format!("{b}")));
    format!(
        "{} {re} {im} {:.4} {} {jr} {ji} {} {} {}",
        loc.formula.key(),
        loc.zoom_log2,
        loc.max_iter,
        loc.params[0],
        loc.params[1],
        loc.params[2]
    )
}

/// Auto-Zoom (Plan §9 Punkt 1) mit dem C4-Prüfling: auf das entkommene Randpixel (Nachbar innen
/// oder anderer Ausgang) mit dem größten `n + frac` zentrieren, je Stufe × 2^`step`.
pub fn autozoom_c4(start: &Location, targets: &[f64], cap: u64, step: f64) -> Vec<Location> {
    let mut loc = start.clone();
    let (w, h) = (48u32, 27u32);
    let mut out = Vec::new();
    let class = |p: &RawPixel| if p.flags & flags::ESCAPED != 0 { 0 } else if p.flags & flags::CONVERGED != 0 { 1 } else { 2 };
    for &target in targets {
        let mut guard = 0;
        while loc.zoom_log2 < target - 1e-9 && guard < 600 {
            guard += 1;
            let render = if paramap_deep(&loc) { render_c4_fast } else { render_standard };
            let (img, _, _) = render(&loc, w, h);
            let st = IterStats::from_raw(&img);
            if st.interior_fraction > 0.5 && loc.max_iter < cap {
                loc.max_iter = (loc.max_iter * 2).min(cap);
                continue;
            }
            let other = |x: i64, y: i64, k: u32| {
                x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && class(&img.get(x as u32, y as u32)) != k
            };
            let mut best: Option<(f64, f64, u32, u32, u32)> = None;
            let mut cands: Vec<(f64, f64, u32, u32, u32)> = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let p = img.get(x, y);
                    if p.flags & flags::ESCAPED == 0 {
                        continue;
                    }
                    let (xi, yi) = (x as i64, y as i64);
                    let b = other(xi - 1, yi, 0) || other(xi + 1, yi, 0) || other(xi, yi - 1, 0) || other(xi, yi + 1, 0);
                    if !b {
                        continue;
                    }
                    let v = p.n as f64 + p.frac as f64;
                    let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0);
                    if best.is_none_or(|(bv, bd, _, _, _)| v > bv || (v == bv && d < bd)) {
                        best = Some((v, d, p.n, x, y));
                    }
                    cands.push((v, d, p.n, x, y));
                }
            }
            // FZ_PICK=q (0..1): statt des tiefsten Randpixels das Quantil q (meidet entartete Orte)
            if let Some(q) = std::env::var("FZ_PICK").ok().and_then(|v| v.parse::<f64>().ok())
                && !cands.is_empty()
            {
                cands.sort_by(|a, b| a.0.total_cmp(&b.0));
                let i = ((cands.len() - 1) as f64 * q.clamp(0.0, 1.0)).round() as usize;
                best = Some(cands[i]);
            }
            let Some((_, _, bn, x, y)) = best else {
                if loc.max_iter < cap {
                    loc.max_iter = (loc.max_iter * 2).min(cap);
                } else {
                    loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 1.0 / 16.0, w, h);
                }
                continue;
            };
            if bn as u64 * 20 >= loc.max_iter * 19 && loc.max_iter < cap {
                loc.max_iter = (loc.max_iter * 2).min(cap);
                continue;
            }
            loc.center_on_pixel(x as f64 + 0.5, y as f64 + 0.5, w, h);
            let s = (target - loc.zoom_log2).min(step);
            loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, s.exp2(), w, h);
        }
        out.push(loc.clone());
    }
    out
}

fn paramap_deep(loc: &Location) -> bool {
    fz_core::paramap::deep_plan(loc, 48, 27).is_some()
}

/// Standard-Weg (flache Stufen des Auto-Zooms).
pub fn render_standard(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    let cancel = AtomicBool::new(false);
    let frame = FrameSpec::new(loc, w, h);
    let (img, _) = fz_core::render::standard_tile(&frame, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    (img, "f64 (Standard)".into(), 0)
}

// ---------------------------------------------------------------------------
// Lyapunov

/// λ in Festkomma (Grundwahrheit) am Punkt `(a, b)` mit Pixelabstand `s` (für den Log-Boden).
pub fn lyap_truth(a: &Fixed, b: &Fixed, seq: &[bool], n_sum: u64, s: FloatExp) -> f64 {
    lyap_truth_noisy(a, b, seq, n_sum, s, None)
}

/// Wie [`lyap_truth`], mit Rauschen je Schritt (Rundungsniveau `2^(10 − shift)` relativ).
pub fn lyap_truth_noisy(a: &Fixed, b: &Fixed, seq: &[bool], n_sum: u64, s: FloatExp, noise: Option<Noise>) -> f64 {
    let fr = a.frac();
    let mut state = noise.map_or(0, |n| n.seed);
    let mut tmp = Fixed::zero(fr);
    let mut e = Elem::new(fr);
    let quarter = Fixed::from_f64(0.25, fr);
    let half = Fixed::from_f64(0.5, fr);
    let mut u = Fixed::zero(fr);
    let (ra, rb) = (a.to_f64(), b.to_f64());
    let (mut ta, mut tb) = (0.0f64, 0.0f64);
    let cap = FloatExp::from_f64(FLOOR_CAP);
    let mut sum = 0.0f64;
    let l = seq.len();
    for n in 0..WARMUP + n_sum {
        let is_b = seq[phase(n, l)];
        let (rf, r) = if is_b { (b, rb) } else { (a, ra) };
        let u64v = u.to_f64();
        if !(u64v.abs() <= 1e9) {
            return 10.0;
        }
        let fu = -2.0 * r * u64v;
        let xf = (0.5 + u64v) * (0.5 - u64v);
        ta = fu * ta + if is_b { 0.0 } else { xf };
        tb = fu * tb + if is_b { xf } else { 0.0 };
        let tn = ta.hypot(tb);
        if tn > 1e150 {
            ta *= 1e150 / tn;
            tb *= 1e150 / tn;
        }
        let sq = e.sqr(&u);
        u = e.mul(rf, &quarter.sub(&sq)).sub(&half);
        if let Some(nz) = noise {
            add_noise(&mut u, &mut tmp, &mut state, nz.shift);
        }
        let un = u.to_f64();
        if !((un + 0.5).abs() <= 1e10) {
            return 10.0;
        }
        if n >= WARMUP {
            let sig = s * FloatExp::from_f64(ta.hypot(tb));
            let floor = if sig < cap { sig } else { cap };
            let au = u.to_floatexp().abs();
            let v = if au > floor { au } else { floor };
            sum += (2.0 * r).abs().ln() + v.log2_abs() * std::f64::consts::LN_2;
        }
    }
    sum / n_sum as f64
}

/// Ergebnis einer Lyapunov-Prüfung.
#[derive(Clone, Debug, Default)]
pub struct LyapReport {
    pub pixels: usize,
    /// |Δλ| ≤ 2⁻²⁰·max(1, |λ|) (f32-Speicherung)
    pub exact: usize,
    /// innerhalb der Streuung auf dem Kreis (10⁻³ Pixel)
    pub within: usize,
    pub flagged: usize,
    pub real_errors: usize,
    pub max_dev: f64,
    pub max_sigma: f64,
    pub chaotic: usize,
    pub mean_lambda: f64,
    /// Mittelwert des Prüflings (systematische Abweichung?)
    pub mean_deep: f64,
    /// Kontrolle: verrauschte Wahrheit außerhalb derselben Schranke
    pub control_out: usize,
    /// chaotische Pixel außerhalb der Schranke (statistische Ausreißer)
    pub outliers: usize,
    pub mode: String,
    pub ref_len: usize,
    pub secs_render: f64,
    pub secs_truth: f64,
    pub list: Vec<(u32, u32, f64, f64, f64)>,
}

/// λ-Wahrheit an Bildpixel `(px, py)` (Bruchteile erlaubt).
pub fn lyap_truth_at(loc: &Location, px: f64, py: f64, w: u32, h: u32) -> f64 {
    let bits = truth_bits(loc, h, 0);
    let (a, b) = pixel_fixed(loc, px, py, w, h, bits);
    let s = fz_core::hp::fe_of(loc.spacing(h));
    lyap_truth(&a, &b, &seq_of(&loc.lyapunov_seq), loc.max_iter.max(1), s)
}

/// Lyapunov-Validierung (Plan §9: λ innerhalb der Streuung). `render`: Prüfling.
pub fn validate_lyap(loc: &Location, w: u32, h: u32, render: Renderer) -> LyapReport {
    let t0 = Instant::now();
    let (img, mode, ref_len) = render(loc, w, h);
    let secs_render = t0.elapsed().as_secs_f64();
    let coords: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
    let t1 = Instant::now();
    let rows: Vec<(f64, f64, bool, bool, bool, bool)> = coords
        .par_iter()
        .with_max_len(1)
        .map(|&(x, y)| {
            let gt = lyap_truth_at(loc, x as f64, y as f64, w, h);
            let p = img.get(x, y);
            let got = p.de as f64;
            let dev = (got - gt).abs();
            let tol = 2f64.powi(-20) * gt.abs().max(1.0);
            if dev <= tol {
                return (gt, dev, true, true, false, false);
            }
            // Streuung auf dem Kreis (16 Punkte, 10⁻³ Pixel): Standardabweichung s der Wahrheit. Sind
            // Prüfling und Wahrheit unabhängige Ziehungen derselben Verteilung (Chaos), hat ihre
            // Differenz die Streuung s·√2; „innerhalb“ heißt |Δλ| ≤ 4·√2·s (+ f32-Rundung).
            let vals: Vec<f64> = (0..16)
                .map(|k| {
                    let a = k as f64 * std::f64::consts::PI / 8.0;
                    lyap_truth_at(loc, x as f64 + 1e-3 * a.cos(), y as f64 + 1e-3 * a.sin(), w, h)
                })
                .collect();
            let mean = vals.iter().sum::<f64>() / vals.len() as f64;
            let sd = (vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() - 1) as f64).sqrt();
            // dazu die Streuung unter Rauschen auf f64-Niveau (16 Saaten): so weit streut jede Rechnung
            // mit 53-Bit-Mantisse in chaotischen Bereichen
            let bits = truth_bits(loc, h, 0);
            let (fa, fb) = pixel_fixed(loc, x as f64, y as f64, w, h, bits);
            let s = fz_core::hp::fe_of(loc.spacing(h));
            let seq = seq_of(&loc.lyapunov_seq);
            let nv: Vec<f64> = (1..=16u64).map(|seed| lyap_truth_noisy(&fa, &fb, &seq, loc.max_iter.max(1), s, Some(Noise { seed, shift: 63 }))).collect();
            let nm = nv.iter().sum::<f64>() / nv.len() as f64;
            let nsd = (nv.iter().map(|v| (v - nm).powi(2)).sum::<f64>() / (nv.len() - 1) as f64).sqrt();
            let sd = sd.max(nsd);
            let lim = 4.0 * std::f64::consts::SQRT_2 * sd + tol;
            // Kontrolle: eine weitere verrauschte Wahrheit gegen dieselbe Schranke (wie oft fällt eine
            // gleichwertige Rechnung heraus?)
            let ctl = lyap_truth_noisy(&fa, &fb, &seq, loc.max_iter.max(1), s, Some(Noise { seed: 1000, shift: 63 }));
            (gt, dev, false, dev <= lim, (ctl - gt).abs() > lim, nsd > 1e-6)
        })
        .collect();
    let secs_truth = t1.elapsed().as_secs_f64();
    let mut rep = LyapReport { pixels: coords.len(), mode, ref_len, secs_render, secs_truth, ..Default::default() };
    let mut sum = 0.0;
    let mut sum_deep = 0.0;
    for (k, &(x, y)) in coords.iter().enumerate() {
        let (gt, dev, exact, within, ctl_out, noisy) = rows[k];
        rep.control_out += usize::from(ctl_out);
        let p = img.get(x, y);
        sum += gt;
        sum_deep += p.de as f64;
        if gt > 0.0 {
            rep.chaotic += 1;
        }
        rep.max_dev = rep.max_dev.max(dev);
        if exact {
            rep.exact += 1;
        }
        if within {
            rep.within += 1;
        } else if p.flags & flags::APPROX != 0 {
            rep.flagged += 1;
        } else if noisy {
            // chaotisch: λ streut schon unter f64-Rundung; Ausreißer statistisch (vgl. Kontrolle)
            rep.outliers += 1;
            rep.list.push((x, y, gt, p.de as f64, dev));
        } else {
            rep.real_errors += 1;
            rep.list.push((x, y, gt, p.de as f64, dev));
        }
    }
    rep.mean_lambda = sum / coords.len().max(1) as f64;
    rep.mean_deep = sum_deep / coords.len().max(1) as f64;
    rep
}

/// Lyapunov-Ort aus Argumenten: `<re> <im> <zoom_log2> <N> <Folge>`.
pub fn lyap_location(a: &[String]) -> Location {
    let mut loc = Location::from_decimal(FormulaId::Lyapunov, &a[0], &a[1], a[2].parse().expect("zoom_log2")).expect("Ort");
    loc.max_iter = a[3].parse().expect("N");
    loc.lyapunov_seq = a.get(4).cloned().unwrap_or_else(|| "AB".into());
    loc
}

/// Auto-Zoom Lyapunov: je Stufe auf das stabile Pixel (λ < 0) mit dem größten λ-Sprung zu den
/// Nachbarn zentrieren (Ränder stabiler Fenster, superstabile Kurven), × 2^`step`.
pub fn autozoom_lyap(start: &Location, targets: &[f64], step: f64) -> Vec<Location> {
    let mut loc = start.clone();
    let (w, h) = (48u32, 27u32);
    let mut out = Vec::new();
    for &target in targets {
        let mut guard = 0;
        while loc.zoom_log2 < target - 1e-9 && guard < 600 {
            guard += 1;
            let (img, _, _) = if paramap_deep(&loc) { render_c4_fast(&loc, w, h) } else { render_standard(&loc, w, h) };
            let lam = |x: i64, y: i64| -> Option<f64> {
                (x >= 0 && y >= 0 && x < w as i64 && y < h as i64).then(|| img.get(x as u32, y as u32).de as f64)
            };
            let mut best: Option<(f64, u32, u32)> = None;
            for y in 0..h {
                for x in 0..w {
                    let l0 = img.get(x, y).de as f64;
                    if !(l0 < 0.0) {
                        continue;
                    }
                    let (xi, yi) = (x as i64, y as i64);
                    let jump = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .filter_map(|(dx, dy)| lam(xi + dx, yi + dy))
                        .map(|v| (v - l0).abs())
                        .fold(0.0f64, f64::max);
                    let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0);
                    let score = jump - 1e-3 * d;
                    if best.is_none_or(|b| score > b.0) {
                        best = Some((score, x, y));
                    }
                }
            }
            if let Some((_, x, y)) = best {
                loc.center_on_pixel(x as f64 + 0.5, y as f64 + 0.5, w, h);
            }
            let s = (target - loc.zoom_log2).min(step);
            loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, s.exp2(), w, h);
        }
        out.push(loc.clone());
    }
    out
}

/// Zeile der Lyapunov-Tabelle.
pub fn lyap_row(loc: &Location, label: &str, r: &LyapReport) -> String {
    format!(
        "| lyapunov {} | {label} | 2^{:.0} (1e{:.0}) | {} | {} | {} | {} | {} | {} | {} | **{}** | {:.2e} | λ̄ {:.4} (Prüfling {:.4}), chaotisch {}, Kontrolle außerhalb {} | {} | {:.1}/{:.1} s |",
        loc.lyapunov_seq,
        loc.zoom_log2,
        loc.zoom_log2 * std::f64::consts::LOG10_2,
        loc.max_iter,
        r.mode,
        r.pixels,
        r.exact,
        r.within,
        r.outliers,
        r.flagged,
        r.real_errors,
        r.max_dev,
        r.mean_lambda,
        r.mean_deep,
        r.chaotic,
        r.control_out,
        r.ref_len,
        r.secs_render,
        r.secs_truth
    )
}

/// Vorschaubild eines Orts (wie in der App: Deep-Weg unterhalb der f32-Grenze, sonst Standard-Weg)
/// mit einfacher Färbung: Flucht nach `ln(n + frac)`, innen schwarz, konvergiert grün, Lyapunov
/// gelb (λ < 0) bzw. blau (λ > 0). Zum Suchen von Orten.
pub fn write_png(loc: &Location, w: u32, h: u32, path: &str) {
    let t0 = Instant::now();
    let (img, mode, _) = if fz_core::paramap::deep_plan(loc, w, h).is_some() { render_c4_fast(loc, w, h) } else { render_standard(loc, w, h) };
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in &img.pixels {
        let px = if p.flags & flags::LYAPUNOV != 0 {
            let l = p.de as f64;
            if l < 0.0 {
                let t = (1.0 - (-l).min(3.0) / 3.0).powf(0.6);
                [(255.0 * t) as u8, (220.0 * t) as u8, 0]
            } else {
                let t = (l.min(1.5) / 1.5).powf(0.5);
                [0, (60.0 * t) as u8, (255.0 * t) as u8]
            }
        } else if p.flags & flags::ESCAPED != 0 {
            let v = (p.n as f64 + p.frac as f64 + 1.0).ln() * 1.7;
            let c = |o: f64| ((0.5 + 0.5 * (v + o).cos()) * 255.0) as u8;
            [c(0.0), c(2.1), c(4.2)]
        } else if p.flags & flags::CONVERGED != 0 {
            let v = (p.n as f64 + 1.0).ln();
            [0, (120.0 + 60.0 * v.sin()) as u8, 60]
        } else {
            [0, 0, 0]
        };
        rgb.extend_from_slice(&px);
    }
    let file = std::fs::File::create(path).expect("Datei");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().expect("PNG").write_image_data(&rgb).expect("PNG");
    eprintln!("{path}: {mode}, {:.1} s", t0.elapsed().as_secs_f64());
}
