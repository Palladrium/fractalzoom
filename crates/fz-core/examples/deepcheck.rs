//! WP8 (P4, Welle A): Validierungswerkzeug für den Tiefzoom aller Formeln (Gerüst).
//!
//! Plan: `docs/herleitung/tiefzoom-alle-formeln.md` §9; Bericht: `docs/messungen/p4-tiefzoom.md`.
//!
//! - **Grundwahrheit** je Pixel: direkte Iteration in Festkomma (`fz_num`) mit
//!   `log2(1/s) + 128` Bit (s = Pixelabstand), Gegenprobe mit weiteren 128 Bit. Die Formeln
//!   stecken hinter dem Trait [`Truth`]; Welle A deckt die 15 Formeln des vorhandenen Deep-Wegs
//!   (Parameterebene und Julia-Modus) ab, weitere Klassen ergänzen Welle B/C (z. B. mit
//!   `fz_num::Elem`, `CFixed`).
//! - **Prüfling** ([`Renderer`]): standardmäßig der vorhandene Deep-Weg (Auto-Referenz, BLA,
//!   `deep_tile`) wie in der Engine; neue Wege über [`validate_with`].
//! - **Metriken** (§9): exakt gleich, |Δn| ≤ 1, präzisionschaotisch, im Fehlerradius unbestimmt
//!   (Kreis mit 8 Punkten), f64-begrenzt (Rauschtest wie `tests/validate.rs`), markiert
//!   (`APPROX`), echte Fehler. Der vorhandene Weg liefert noch keine Fehlerschranke Σ; bis WP4a
//!   gilt die Leiter 10⁻¹², 10⁻¹⁰, 10⁻⁸, 10⁻⁶ Pixel, „echt“ ist eine Abweichung, die bis
//!   [`REAL_RADIUS`] nicht erklärt ist.
//! - **Orte:** Auto-Zoom (§9 Punkt 1) ab der Standardansicht und Misiurewicz-Mitten
//!   (holomorphe Formeln); entartete Orte (n̄ > 0,95·max_iter oder Spannweite von n ≤ 2)
//!   werden im Bericht gekennzeichnet.
//!
//! Aufruf (Release, höchstens 8 Threads, `FZ_THREADS`):
//! ```text
//! cargo run -p fz-core --release --example deepcheck -- find [formel|all] [100,332,997]
//! cargo run -p fz-core --release --example deepcheck -- misiurewicz
//! cargo run -p fz-core --release --example deepcheck -- all [B×H]
//! cargo run -p fz-core --release --example deepcheck -- check <formel> <re> <im> <zoom_log2> <max_iter> [B×H]
//! ```
//! Die Tests `crates/fz-core/tests/deep_all.rs` binden diese Datei als Modul ein.
#![allow(dead_code, clippy::too_many_arguments)]

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use dashu_int::IBig;
use rayon::prelude::*;

use fz_core::bla::{self, BlaOptions};
use fz_core::formula::{ComputePath, FormulaId};
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::location::{Location, f64_scaled_to_fixed};
use fz_core::reference::{self, AutoOptions};
use fz_core::render::{DeepContext, NumberMode, deep_tile};
use fz_core::types::{CFexp, IterStats, RawImage, RawPixel, flags};
use fz_num::{Fixed, Mul, limbs_for_bits};

/// Radien (in Pixeln) der Kreise für „im Fehlerradius unbestimmt“.
pub const RADII: [f64; 4] = [1e-12, 1e-10, 1e-8, 1e-6];
/// Bis zu diesem Radius erklärte Abweichungen gelten nicht als echte Fehler (10·Σ mit der
/// in E2–E5 gemessenen Schranke Σ ≤ 10⁻⁹ Pixel für Perturbation ohne Detektor).
pub const REAL_RADIUS: f64 = 1e-8;
/// Zusatzbits der Grundwahrheit über log2(1/s).
pub const TRUTH_EXTRA_BITS: u32 = 128;

// ---------------------------------------------------------------------------
// Ergebnis eines Pixels

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Escaped(u64),
    Interior,
    Converged { n: u64, root: u32 },
}

impl Outcome {
    pub fn from_raw(p: &RawPixel) -> Outcome {
        if p.flags & flags::ESCAPED != 0 {
            Outcome::Escaped(p.n as u64)
        } else if p.flags & flags::CONVERGED != 0 {
            Outcome::Converged { n: p.n as u64, root: flags::root_index(p.flags) }
        } else {
            Outcome::Interior
        }
    }

    pub fn n(self) -> Option<u64> {
        match self {
            Outcome::Escaped(n) | Outcome::Converged { n, .. } => Some(n),
            Outcome::Interior => None,
        }
    }

    /// Gleiche Art (und Wurzel) und |Δn| ≤ 1 (Vergleich wie V1). „Innen“ zählt als
    /// n = max_iter + 1, Flucht genau bei max_iter ist also nah an „innen“.
    pub fn close(self, o: Outcome, max_iter: u64) -> bool {
        match (self, o) {
            (Outcome::Escaped(a), Outcome::Escaped(b)) => a.abs_diff(b) <= 1,
            (Outcome::Interior, Outcome::Interior) => true,
            (Outcome::Escaped(a), Outcome::Interior) | (Outcome::Interior, Outcome::Escaped(a)) => a >= max_iter,
            // konvergente Formeln: gleiche Wurzel und |Δn| ≤ 1 (P4-C1: vorher nur die Wurzel)
            (Outcome::Converged { n: a, root: r1 }, Outcome::Converged { n: b, root: r2 }) => r1 == r2 && a.abs_diff(b) <= 1,
            _ => false,
        }
    }
}

/// Rauschen in der Grundwahrheit: nach jedem Schritt bekommt jede Komponente v einen
/// Pseudo-Zufallsanteil bis |v|·2^(10 − shift) (shift 63: Rundungsniveau von f64).
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    pub seed: u64,
    pub shift: u32,
}

/// `v += v·r·2^(−shift)` mit r ∈ [−1024, 1024] (auf den Limbs, ohne fz-num-Interna).
fn add_noise(v: &mut Fixed, tmp: &mut Fixed, state: &mut u64, shift: u32) {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    let r = ((z ^ (z >> 31)) % 2049) as i64 - 1024;
    let n = v.mag.len();
    let (q, s) = ((shift / 64) as usize, shift % 64);
    for i in 0..n {
        let lo = if i + q < n { v.mag[i + q] } else { 0 };
        let hi = if i + q + 1 < n { v.mag[i + q + 1] } else { 0 };
        tmp.mag[i] = if s == 0 { lo } else { (lo >> s) | (hi << (64 - s)) };
    }
    tmp.neg = v.neg != (r < 0);
    tmp.mul_small(r.unsigned_abs());
    v.add_assign(tmp);
}

// ---------------------------------------------------------------------------
// Grundwahrheit

/// P4-C1: Grundwahrheit, Prüfling und Orte der rationalen Klassen K4/K5.
#[path = "deepcheck_parts/rational.rs"]
pub mod rational;

/// P4-C3: Grundwahrheit, Prüfling und Orte der Klassen K6 (zwei Register) und K8 (Barnsley,
/// Sierpiński).
#[path = "deepcheck_parts/two.rs"]
pub mod two;

/// P4-C4: Lyapunov (K9), Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid.
#[path = "deepcheck_parts/c4.rs"]
pub mod c4;

/// Direkte Hochpräzisions-Iteration einer Formel (Grundwahrheit). Neue Formeln (Julia-Modus,
/// rationale und transzendente Klassen) implementieren dieses Trait, z. B. über
/// `fz_num::Elem`/`CFixed`.
pub trait Truth: Sync {
    /// Ergebnis für den Pixelpunkt `p = (cx, cy)` (Festkomma, beliebige Präzision).
    fn run(&self, cx: &Fixed, cy: &Fixed, max_iter: u64) -> Outcome {
        self.run_noisy(cx, cy, max_iter, None).expect("ohne Rauschen")
    }
    /// Wie `run`, mit Rauschen je Schritt (Test „f64-begrenzt“); `None`, wenn die Formel kein
    /// Rauschen unterstützt.
    fn run_noisy(&self, cx: &Fixed, cy: &Fixed, max_iter: u64, noise: Option<Noise>) -> Option<Outcome>;
}

/// Die 15 Formeln des vorhandenen Deep-Wegs (Parameterebene, z₀ = 0, c = p), unabhängig von
/// `fz_core::hp` mit `fz_num::Fixed`/`Mul` geschrieben (Formeln aus `docs/spec/formeln.md` §2.2).
pub struct DeepFamilyTruth {
    pub formula: FormulaId,
    pub bailout: f64,
    /// Julia-Modus: `Some(c)` (z₀ = Pixel, c fest; c als f64 exakt, bis WP0 `julia_hp` liefert)
    pub julia: Option<(f64, f64)>,
}

impl DeepFamilyTruth {
    pub fn new(formula: FormulaId) -> DeepFamilyTruth {
        DeepFamilyTruth { formula, bailout: formula.info().bailout, julia: None }
    }

    pub fn julia(formula: FormulaId, c: (f64, f64)) -> DeepFamilyTruth {
        DeepFamilyTruth { julia: Some(c), ..DeepFamilyTruth::new(formula) }
    }
}

/// Vorzeichenregel der quadratischen Familie: (Betrag von x², Betrag x, Betrag y, Minus).
fn quad_rule(f: FormulaId) -> Option<(bool, bool, bool, bool)> {
    use FormulaId::*;
    Some(match f {
        Mandelbrot => (false, false, false, false),
        Tricorn => (false, false, false, true),
        BurningShip => (false, true, true, true),
        Celtic => (true, false, false, false),
        Buffalo => (true, true, true, true),
        PerpendicularMandelbrot => (false, true, false, true),
        PerpendicularBurningShip => (false, false, true, true),
        Heart => (false, true, false, false),
        CelticMandelbar => (true, false, false, true),
        PerpendicularCeltic => (true, true, false, true),
        _ => return None,
    })
}

impl Truth for DeepFamilyTruth {
    fn run_noisy(&self, cx: &Fixed, cy: &Fixed, max_iter: u64, noise: Option<Noise>) -> Option<Outcome> {
        Some(self.iterate(cx, cy, max_iter, noise))
    }
}

impl DeepFamilyTruth {
    fn iterate(&self, cx: &Fixed, cy: &Fixed, max_iter: u64, noise: Option<Noise>) -> Outcome {
        use FormulaId::*;
        let mut nstate = noise.map_or(0, |n| n.seed);
        let f = cx.frac();
        let mut m = Mul::with_frac(f);
        let z = Fixed::zero(f);
        // Parameterebene: z₀ = 0, c = Pixel; Julia: z₀ = Pixel, c fest
        let (mut x, mut y, kx, ky) = match self.julia {
            None => (z.clone(), z.clone(), cx.clone(), cy.clone()),
            Some((a, b)) => (cx.clone(), cy.clone(), Fixed::from_f64(a, f), Fixed::from_f64(b, f)),
        };
        let mut t: [Fixed; 8] = std::array::from_fn(|_| z.clone());
        let r2 = self.bailout * self.bailout;
        let quad = quad_rule(self.formula);
        for n in 0..=max_iter {
            let (xf, yf) = (x.approx_f64(), y.approx_f64());
            if xf * xf + yf * yf > r2 {
                return Outcome::Escaped(n);
            }
            if n == max_iter {
                break;
            }
            let [x2, y2, a, b, re, im, u, v] = &mut t;
            m.sqr(x2, &x);
            m.sqr(y2, &y);
            if let Some((abs_re, ax, ay, minus)) = quad {
                re.set_sub(x2, y2);
                if abs_re {
                    re.make_abs();
                }
                a.set(&x);
                b.set(&y);
                if ax {
                    a.make_abs();
                }
                if ay {
                    b.make_abs();
                }
                m.mul(im, a, b);
                im.shl1();
                if minus {
                    im.negate();
                }
            } else {
                match self.formula {
                    Multibrot3 | Tricorn3 | BurningShip3 => {
                        // z³ = (x(x² − 3y²), y(3x² − y²))
                        a.set(y2);
                        a.mul_small(3);
                        u.set_sub(x2, a);
                        b.set(x2);
                        b.mul_small(3);
                        v.set_sub(b, y2);
                        a.set(&x);
                        b.set(&y);
                        if self.formula == BurningShip3 {
                            a.make_abs();
                            b.make_abs();
                        }
                        m.mul(re, a, u);
                        m.mul(im, b, v);
                        if self.formula != Multibrot3 {
                            im.negate();
                        }
                    }
                    Multibrot4 | Multibrot5 => {
                        u.set_sub(x2, y2);
                        m.mul(v, &x, &y);
                        v.shl1(); // z² = (u, v)
                        m.sqr(a, u);
                        m.sqr(b, v);
                        re.set_sub(a, b);
                        m.mul(im, u, v);
                        im.shl1(); // z⁴ = (re, im)
                        if self.formula == Multibrot5 {
                            m.mul(a, re, &x);
                            m.mul(b, im, &y);
                            m.mul(u, re, &y);
                            m.mul(v, im, &x);
                            re.set_sub(a, b);
                            im.set_add(u, v);
                        }
                    }
                    other => panic!("keine Grundwahrheit für {other:?}"),
                }
            }
            x.set_add(re, &kx);
            y.set_add(im, &ky);
            if let Some(nz) = noise {
                add_noise(&mut x, a, &mut nstate, nz.shift);
                add_noise(&mut y, a, &mut nstate, nz.shift);
            }
        }
        Outcome::Interior
    }
}

/// Grundwahrheit für einen Ort: die 15 Deep-Formeln in Parameterebene und Julia-Modus
/// (Welle A). Weitere Formeln (K3–K9) ergänzen Welle B/C hier.
pub fn truth_for(loc: &Location) -> Option<Box<dyn Truth>> {
    // P4-C1: rationale Klassen K4/K5 (Newton, Halley, Nova, Magnet)
    if let Some(t) = rational::RationalTruth::for_location(loc) {
        return Some(Box::new(t));
    }
    // P4-C3: K6/K8 (Phoenix, Manowar, Spider, Fibonacci, Barnsley, Sierpiński)
    if let Some(t) = two::TwoTruth::for_location(loc) {
        return Some(Box::new(t));
    }
    // P4-C4: Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid
    if let Some(t) = c4::LaborTruth::for_location(loc) {
        return Some(Box::new(t));
    }
    if loc.formula.info().path != ComputePath::Deep {
        return None;
    }
    Some(Box::new(match loc.julia {
        None => DeepFamilyTruth::new(loc.formula),
        Some(c) => DeepFamilyTruth::julia(loc.formula, c),
    }))
}

/// Bits der Grundwahrheit: log2(1/s) + 128 (+ `extra`).
pub fn truth_bits(loc: &Location, h: u32, extra: u32) -> u32 {
    let s = loc.spacing(h).log2_abs();
    ((-s).ceil().max(0.0) as u32 + TRUTH_EXTRA_BITS + extra).max(loc.frac_bits + 64)
}

/// Exakter Punkt unter Pixel `(px, py)` (Bruchteile erlaubt) als Festkomma mit `bits` (Vielfaches
/// von 64) Nachkommabits.
pub fn pixel_fixed(loc: &Location, px: f64, py: f64, w: u32, h: u32, bits: u32) -> (Fixed, Fixed) {
    let bits = bits.div_ceil(64) * 64;
    let off: CFexp = loc.pixel_offset(px, py, w, h);
    let sh = (bits - loc.frac_bits) as usize;
    let re: IBig = (&loc.center_re << sh) + f64_scaled_to_fixed(off.re, off.exp, bits);
    let im: IBig = (&loc.center_im << sh) + f64_scaled_to_fixed(off.im, off.exp, bits);
    let f = limbs_for_bits(bits);
    (Fixed::from_ibig(&re, bits, f), Fixed::from_ibig(&im, bits, f))
}

pub fn truth_at(t: &dyn Truth, loc: &Location, px: f64, py: f64, w: u32, h: u32, extra: u32) -> Outcome {
    let bits = truth_bits(loc, h, extra);
    let (cx, cy) = pixel_fixed(loc, px, py, w, h, bits);
    t.run(&cx, &cy, loc.max_iter)
}

// ---------------------------------------------------------------------------
// Prüfling: vorhandener Deep-Weg

/// Prüfling: rendert einen Ort und liefert (Rohbild, Zahlentyp als Text, Referenzlänge).
/// Welle B/C setzen hier ihre Wege ein (Julia-Modus, neue Klassen).
pub type Renderer = fn(&Location, u32, u32) -> (RawImage, String, usize);

/// Rendert über den vorhandenen Deep-Weg der Engine (Auto-Referenz, BLA für die CPU,
/// `deep_tile`; nur Parameterebene).
pub fn render_deep(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    assert!(loc.julia.is_none(), "der vorhandene Deep-Weg kennt keinen Julia-Modus (WP4a)");
    let cancel = AtomicBool::new(false);
    let mut frame = FrameSpec::new(loc, w, h);
    frame.want_de = false;
    let r = reference::auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).expect("Referenz");
    let t = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions::CPU_F64);
    let ctx = DeepContext::new(&frame, &r, t.as_ref());
    let (img, _) = deep_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    let mode = match ctx.mode() {
        NumberMode::F64 => "f64",
        NumberMode::Mixed => "floatexp/f64",
    };
    (img, mode.to_string(), r.orbit.len())
}

// ---------------------------------------------------------------------------
// Auswertung

/// Ergebnis eines Validierungslaufs (eine Formel, ein Ort, ein Modus, ein Zahlentyp).
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub label: String,
    pub zoom_log2: f64,
    pub max_iter: u64,
    pub mode: String,
    pub pixels: usize,
    pub exact: usize,
    pub close: usize,
    pub mismatches: usize,
    pub prec_chaotic: usize,
    /// f64-begrenzt (Rauschtest, siehe [`Verdict::F64Limited`])
    pub f64_limited: usize,
    /// erklärt (unbestimmt) bei Radius RADII[i]
    pub radius: [usize; 4],
    pub flagged: usize,
    pub false_alarms: usize,
    pub real_errors: usize,
    pub interior: usize,
    pub min_n: u64,
    pub max_n: u64,
    pub mean_n: f64,
    pub degenerate: bool,
    /// größte Fehlerschranke Σ unmarkierter Pixel (sobald der Deep-Weg sie liefert)
    pub sigma_max: Option<f64>,
    pub ref_len: usize,
    pub secs_render: f64,
    pub secs_truth: f64,
    pub secs_check: f64,
    pub real_list: Vec<(u32, u32, Outcome, Outcome)>,
}

/// Urteil über eine abweichende Pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Grundwahrheit ändert sich mit +128 Bit
    PrecChaotic,
    /// unbestimmt auf dem Kreis mit Radius RADII[i]
    Radius(usize),
    /// stabil bei +128 Bit, aber die Grundwahrheit ändert sich unter Rauschen auf f64-Niveau
    /// (relativ 2^−53, 2^−80, 2^−120 je Schritt, 24 Saaten): durch f64-Rundung nicht bestimmbar
    /// (wie `tests/validate.rs`); mit dem Detektor Σ aus WP4a würde das Pixel markiert
    F64Limited,
    /// nicht erklärt
    Real,
}

/// Prüft eine Abweichung (Reihenfolge wie §9: Präzision, Fehlerradius, Rauschen).
pub fn classify(t: &dyn Truth, loc: &Location, x: u32, y: u32, w: u32, h: u32, gt: Outcome, test: Outcome) -> Verdict {
    let (px, py) = (x as f64, y as f64);
    let mi = loc.max_iter;
    let hi = truth_at(t, loc, px, py, w, h, 128);
    if !hi.close(gt, mi) {
        return Verdict::PrecChaotic;
    }
    for (i, &r) in RADII.iter().enumerate().filter(|(_, r)| **r <= REAL_RADIUS) {
        if on_circle(t, loc, px, py, w, h, r, gt, test) {
            return Verdict::Radius(i);
        }
    }
    let bits = truth_bits(loc, h, 0);
    let (cx, cy) = pixel_fixed(loc, px, py, w, h, bits);
    for shift in [63u32, 90, 130] {
        for seed in 1..=24u64 {
            match t.run_noisy(&cx, &cy, mi, Some(Noise { seed, shift })) {
                Some(o) if !o.close(gt, mi) => return Verdict::F64Limited,
                _ => {}
            }
        }
    }
    for (i, &r) in RADII.iter().enumerate().filter(|(_, r)| **r > REAL_RADIUS) {
        if on_circle(t, loc, px, py, w, h, r, gt, test) {
            return Verdict::Radius(i);
        }
    }
    Verdict::Real
}

/// Ändert sich die Grundwahrheit auf dem Kreis (8 Punkte, Radius `r` Pixel) oder reproduziert
/// sie das Testergebnis?
fn on_circle(t: &dyn Truth, loc: &Location, px: f64, py: f64, w: u32, h: u32, r: f64, gt: Outcome, test: Outcome) -> bool {
    (0..8).any(|k| {
        let a = k as f64 * std::f64::consts::FRAC_PI_4;
        let o = truth_at(t, loc, px + r * a.cos(), py + r * a.sin(), w, h, 0);
        o.close(test, loc.max_iter) || !o.close(gt, loc.max_iter)
    })
}

/// Validiert den vorhandenen Deep-Weg an `loc` mit `w × h` Pixeln.
pub fn validate(loc: &Location, w: u32, h: u32, label: &str) -> Report {
    validate_with(loc, w, h, label, render_deep)
}

/// Validiert einen beliebigen Prüfling (`render`) gegen die Grundwahrheit.
pub fn validate_with(loc: &Location, w: u32, h: u32, label: &str, render: Renderer) -> Report {
    let truth = truth_for(loc).expect("Grundwahrheit für diese Formel fehlt (Welle B/C)");
    let t0 = Instant::now();
    let (img, mode, ref_len) = render(loc, w, h);
    let secs_render = t0.elapsed().as_secs_f64();
    let coords: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
    let t1 = Instant::now();
    let gt: Vec<Outcome> =
        coords.par_iter().with_max_len(1).map(|&(x, y)| truth_at(truth.as_ref(), loc, x as f64, y as f64, w, h, 0)).collect();
    let secs_truth = t1.elapsed().as_secs_f64();
    let mut rep = Report {
        label: label.to_string(),
        zoom_log2: loc.zoom_log2,
        max_iter: loc.max_iter,
        mode,
        pixels: coords.len(),
        ref_len,
        secs_render,
        secs_truth,
        min_n: u64::MAX,
        ..Default::default()
    };
    let mut suspects = Vec::new();
    let (mut sum_n, mut cnt_n) = (0.0, 0usize);
    for (k, &(x, y)) in coords.iter().enumerate() {
        let p = img.get(x, y);
        let test = Outcome::from_raw(&p);
        let flagged = p.flags & flags::APPROX != 0;
        if let Some(n) = gt[k].n() {
            rep.min_n = rep.min_n.min(n);
            rep.max_n = rep.max_n.max(n);
            sum_n += n as f64;
            cnt_n += 1;
        } else {
            rep.interior += 1;
        }
        if test == gt[k] {
            rep.exact += 1;
        }
        if test.close(gt[k], loc.max_iter) {
            rep.close += 1;
            if flagged {
                rep.false_alarms += 1;
                rep.flagged += 1;
            }
        } else {
            rep.mismatches += 1;
            if flagged {
                rep.flagged += 1;
            } else {
                suspects.push(k);
            }
        }
    }
    rep.mean_n = if cnt_n > 0 { sum_n / cnt_n as f64 } else { 0.0 };
    if cnt_n == 0 {
        rep.min_n = 0;
    }
    let span = rep.max_n.saturating_sub(rep.min_n) as f64;
    // entartet (§9): fast alles an der Iterationsgrenze oder praktisch nur ein n
    rep.degenerate = cnt_n > 0 && (span <= 2.0 || rep.mean_n > 0.95 * loc.max_iter as f64);
    let t2 = Instant::now();
    let verdicts: Vec<Verdict> = suspects
        .par_iter()
        .with_max_len(1)
        .map(|&k| {
            let (x, y) = coords[k];
            classify(truth.as_ref(), loc, x, y, w, h, gt[k], Outcome::from_raw(&img.get(x, y)))
        })
        .collect();
    rep.secs_check = t2.elapsed().as_secs_f64();
    for (q, v) in verdicts.into_iter().enumerate() {
        let k = suspects[q];
        let (x, y) = coords[k];
        match v {
            Verdict::PrecChaotic => rep.prec_chaotic += 1,
            Verdict::F64Limited => rep.f64_limited += 1,
            Verdict::Radius(i) => {
                rep.radius[i] += 1;
                if RADII[i] > REAL_RADIUS {
                    rep.real_errors += 1;
                    rep.real_list.push((x, y, gt[k], Outcome::from_raw(&img.get(x, y))));
                }
            }
            Verdict::Real => {
                rep.real_errors += 1;
                rep.real_list.push((x, y, gt[k], Outcome::from_raw(&img.get(x, y))));
            }
        }
    }
    rep
}

/// Kopfzeile der Berichtstabelle (Markdown).
pub fn table_header() -> String {
    "| Formel | Ort | Zoom | max_iter | Zahlentyp | Pixel | n (min/mittel/max) | innen | exakt | \\|Δn\\| ≤ 1 | abweichend | präz.-chaotisch | f64-begrenzt | unbestimmt ≤1e-12/1e-10/1e-8/1e-6 px | markiert | echte Fehler | Ref.-Länge | Zeit Render/Wahrheit/Prüfung |\n|---|---|---|---:|---|---:|---|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|---|"
        .to_string()
}

/// Zeile der Berichtstabelle.
pub fn table_row(formula: FormulaId, r: &Report) -> String {
    format!(
        "| {} | {}{} | 2^{:.0} (1e{:.0}) | {} | {} | {} | {}/{:.0}/{} | {} | {} | {} | {} | {} | {} | {}/{}/{}/{} | {} | **{}** | {} | {:.1}/{:.1}/{:.1} s |",
        formula.key(),
        r.label,
        if r.degenerate { " (entartet)" } else { "" },
        r.zoom_log2,
        r.zoom_log2 * std::f64::consts::LOG10_2,
        r.max_iter,
        r.mode,
        r.pixels,
        r.min_n,
        r.mean_n,
        r.max_n,
        r.interior,
        r.exact,
        r.close,
        r.mismatches,
        r.prec_chaotic,
        r.f64_limited,
        r.radius[0],
        r.radius[1],
        r.radius[2],
        r.radius[3],
        r.flagged,
        r.real_errors,
        r.ref_len,
        r.secs_render,
        r.secs_truth,
        r.secs_check
    )
}

// ---------------------------------------------------------------------------
// Orte: Auto-Zoom

/// Ein validierter Ort (Ergebnis von `find`).
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub f: FormulaId,
    pub re: &'static str,
    pub im: &'static str,
    pub zoom_log2: f64,
    pub max_iter: u64,
    /// Herkunft: „Auto-Zoom“ (§9 Punkt 1) oder „Misiurewicz“
    pub label: &'static str,
}

impl Spot {
    pub fn location(&self) -> Location {
        let mut loc = Location::from_decimal(self.f, self.re, self.im, self.zoom_log2).expect("Ort");
        loc.max_iter = self.max_iter;
        loc
    }
}

/// Auto-Zoom nach §9: wiederholt auf das entkommene Pixel mit dem größten n (bevorzugt am Rand
/// zum Inneren) zentrieren und um bis zu 2^`step` vergrößern; `max_iter` wird verdoppelt, wenn
/// mehr als die Hälfte innen liegt oder das beste Pixel an der Grenze entkommt (bis `cap`).
/// Liefert den Ort bei jedem Ziel aus `targets` (aufsteigende `zoom_log2`).
pub fn autozoom(f: FormulaId, targets: &[f64], start_iter: u64, cap: u64, step: f64) -> Vec<Location> {
    let mut loc = Location::default_for(f);
    loc.max_iter = start_iter;
    let (w, h) = (48u32, 27u32);
    let mut out = Vec::new();
    for &target in targets {
        let mut guard = 0;
        let mut flat_moves = 0u32;
        while loc.zoom_log2 < target - 1e-9 && guard < 600 {
            guard += 1;
            let (img, _, _) = render_deep(&loc, w, h);
            let st = IterStats::from_raw(&img);
            if st.interior_fraction > 0.5 && loc.max_iter < cap {
                loc.max_iter = (loc.max_iter * 2).min(cap);
                continue;
            }
            let interior = |x: i64, y: i64| {
                x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && img.get(x as u32, y as u32).flags & flags::INTERIOR != 0
            };
            let at_boundary = |x: u32, y: u32| {
                let (x, y) = (x as i64, y as i64);
                interior(x - 1, y) || interior(x + 1, y) || interior(x, y - 1) || interior(x, y + 1)
            };
            let capped = |p: &RawPixel| loc.max_iter >= cap && p.n as u64 * 2 >= loc.max_iter;
            let any_b = (0..h).any(|y| {
                (0..w).any(|x| {
                    let p = img.get(x, y);
                    p.flags & flags::ESCAPED != 0 && !capped(&p) && at_boundary(x, y)
                })
            });
            // glatter Wert n + frac: zeigt auch in flachen Ansichten (überall gleiches n) zur Menge
            let mut best: Option<(f64, f64, u32, u32, u32)> = None;
            let (mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY);
            for y in 0..h {
                for x in 0..w {
                    let p = img.get(x, y);
                    if p.flags & flags::ESCAPED == 0 {
                        continue;
                    }
                    let v = p.n as f64 + p.frac as f64;
                    vmin = vmin.min(v);
                    vmax = vmax.max(v);
                    // an der Iterationsgrenze nicht weiter in Richtung Minibrot (sonst entartete Orte,
                    // §9), sondern entlang der Filamente: nur Pixel mit n < Grenze/2
                    let at_cap = capped(&p);
                    if at_cap || (any_b && !at_boundary(x, y)) {
                        continue;
                    }
                    let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0);
                    if best.is_none_or(|(bv, bd, _, _, _)| v > bv || (v == bv && d < bd)) {
                        best = Some((v, d, p.n, x, y));
                    }
                }
            }
            let Some((_, _, bn, x, y)) = best else {
                // alles innen: erst mehr Iterationen, dann herauszoomen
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
            let flat = st.interior_fraction == 0.0 && vmax - vmin < 3.0;
            if flat {
                // weit weg von der Menge: nur verschieben; nach vielen Schritten herauszoomen
                flat_moves += 1;
                if flat_moves.is_multiple_of(24) {
                    loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 1.0 / 16.0, w, h);
                }
                continue;
            }
            flat_moves = 0;
            let s = (target - loc.zoom_log2).min(step);
            loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, s.exp2(), w, h);
        }
        out.push(loc.clone());
    }
    out
}

/// Misiurewicz-Punkt als Bildmitte (n wächst dort nur logarithmisch mit dem Zoom, der Ort ist
/// nie entartet): Mandelbrot c = i, Tricorn c = −2, Multibrot d: c^(d−1) = ω − 1 mit
/// ω = e^(2πi/d), denn dann ist f²(0) = c^d + c = ω·c ein Fixpunkt (f³(0) = f²(0)).
/// Gerechnet mit WP1 (`fz_num::Elem`, `CFixed`) bei `bits` Nachkommabits.
pub fn misiurewicz_center(f: FormulaId, bits: u32) -> Option<(IBig, IBig)> {
    let frac = limbs_for_bits(bits);
    let (re, im) = match f {
        FormulaId::Mandelbrot => (Fixed::zero(frac), Fixed::from_f64(1.0, frac)),
        FormulaId::Tricorn => (Fixed::from_f64(-2.0, frac), Fixed::zero(frac)),
        FormulaId::Multibrot3 | FormulaId::Multibrot4 | FormulaId::Multibrot5 => {
            let d = fz_core::hp::power_degree(f) as u64;
            let mut e = fz_num::Elem::new(frac);
            let mut two_pi = e.pi();
            two_pi.mul_small(2);
            let ang = e.div(&two_pi, &Fixed::from_f64(d as f64, frac))?;
            let (s, c) = e.sin_cos(&ang)?;
            let w = fz_num::CFixed::new(c.sub(&Fixed::from_f64(1.0, frac)), s);
            let k = e.recip(&Fixed::from_f64((d - 1) as f64, frac))?;
            let z = e.cpow_real(&w, &k)?;
            (z.re, z.im)
        }
        _ => return None,
    };
    Some((re.to_ibig(bits), im.to_ibig(bits)))
}

/// Ort mit Misiurewicz-Mitte bei `zoom_log2`.
pub fn misiurewicz_location(f: FormulaId, zoom_log2: f64, max_iter: u64) -> Option<Location> {
    let mut loc = Location::default_for(f);
    loc.zoom_log2 = zoom_log2;
    loc.frac_bits = fz_core::location::bits_for_zoom(zoom_log2, 4320);
    let (re, im) = misiurewicz_center(f, loc.frac_bits)?;
    loc.center_re = re;
    loc.center_im = im;
    loc.max_iter = max_iter;
    Some(loc)
}

/// Rust-Zeile für die Ortstabelle.
pub fn spot_line(loc: &Location, label: &str) -> String {
    let (re, im) = loc.center_decimal();
    format!(
        "    Spot {{ f: FormulaId::{:?}, re: \"{re}\", im: \"{im}\", zoom_log2: {:.1}, max_iter: {}, label: \"{label}\" }},",
        loc.formula, loc.zoom_log2, loc.max_iter
    )
}

/// Ziele der Basismessung: Zoom ≈ 1e30, 1e100, 1e300.
pub const TARGETS: [f64; 3] = [100.0, 332.0, 997.0];

/// Orte der Basismessung: `deepcheck misiurewicz` (holomorphe Formeln) und `deepcheck find all`
/// (Auto-Zoom ab der Standardansicht; Grenze 16.000 Iterationen). Holomorphe Auto-Zoom-Orte bei
/// 1e30 sind entartet und bleiben als Beleg im Bericht (docs/messungen/p4-tiefzoom.md §3).
pub const SPOTS: &[Spot] = &[
    // SPOTS-BEGIN
    Spot { f: FormulaId::Mandelbrot, re: "0", im: "1", zoom_log2: 100.0, max_iter: 4000, label: "Misiurewicz" },
    Spot { f: FormulaId::Mandelbrot, re: "0", im: "1", zoom_log2: 332.0, max_iter: 4000, label: "Misiurewicz" },
    Spot { f: FormulaId::Mandelbrot, re: "0", im: "1", zoom_log2: 997.0, max_iter: 4000, label: "Misiurewicz" },
    Spot {
        f: FormulaId::Multibrot3,
        re: "0.340625019316606640194394244037830888977210102549125",
        im: "1.271229878418706239135612991021064976728414328226778",
        zoom_log2: 100.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot3,
        re: "0.340625019316606640194394244037830888977210102549125303119702632614517377348795234363098894929139975317759460130571319972",
        im: "1.271229878418706239135612991021064976728414328226777678213679143693480791344744196914676716028263193339698518162663843728",
        zoom_log2: 332.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot3,
        re: "0.340625019316606640194394244037830888977210102549125303119702632614517377348795234363098894929139975317759460130571319972102258985648516678785020987543232005137724559654474662298990842181784879059644210903965592602443811239238719727078554421131207823193140792225506761148761281814354527528575303670565551419910233264753711",
        im: "1.271229878418706239135612991021064976728414328226777678213679143693480791344744196914676716028263193339698518162663843728326245038164424332898286319560664588947322396657371401530267968950691893452770057171200380923129220536858152585986337667665524044335959266190333013324568815215889689188795007020111433882817693478496553",
        zoom_log2: 997.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot4,
        re: "0.793700525984099737375852819636154130195746663949927",
        im: "0.793700525984099737375852819636154130195746663949927",
        zoom_log2: 100.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot4,
        re: "0.793700525984099737375852819636154130195746663949926504904142880912608252812109586636772106631110478511467380840661008952",
        im: "0.793700525984099737375852819636154130195746663949926504904142880912608252812109586636772106631110478511467380840661008952",
        zoom_log2: 332.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot4,
        re: "0.793700525984099737375852819636154130195746663949926504904142880912608252812109586636772106631110478511467380840661008951748829949076376139070005522270723309687759139281218436645256242536146168724887137682303583768553331909237855876175787530852280136396213254383907857234703475498122422525481938935011158646161304712483542",
        im: "0.793700525984099737375852819636154130195746663949926504904142880912608252812109586636772106631110478511467380840661008951748829949076376139070005522270723309687759139281218436645256242536146168724887137682303583768553331909237855876175787530852280136396213254383907857234703475498122422525481938935011158646161304712483542",
        zoom_log2: 997.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot5,
        re: "0.887826199632931252074933435849640258600100570819579",
        im: "0.544060594866340874808016663435373936434552876174175",
        zoom_log2: 100.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot5,
        re: "0.887826199632931252074933435849640258600100570819578936507355371471820132338344965286095423581536724549011326001728118134",
        im: "0.544060594866340874808016663435373936434552876174175138103925368892560204789084092694191586814824555809029626227638620551",
        zoom_log2: 332.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot {
        f: FormulaId::Multibrot5,
        re: "0.887826199632931252074933435849640258600100570819578936507355371471820132338344965286095423581536724549011326001728118134162736187674074650929374962179293596649650591375892622834574393941505696603654933844756031935168621149295040739806473223056916905521326798751767720453525483341179970678464849161312863356314782974815884",
        im: "0.544060594866340874808016663435373936434552876174175138103925368892560204789084092694191586814824555809029626227638620551285453689259138369607033128664917809213613483568210417350749279484985618079453488773821772598920334108484087011858909242494154539502256013512778769773067504532975543418589315743923371074098269070229881",
        zoom_log2: 997.0,
        max_iter: 4000,
        label: "Misiurewicz",
    },
    Spot { f: FormulaId::Tricorn, re: "-2", im: "0", zoom_log2: 100.0, max_iter: 4000, label: "Misiurewicz" },
    Spot { f: FormulaId::Tricorn, re: "-2", im: "0", zoom_log2: 332.0, max_iter: 4000, label: "Misiurewicz" },
    Spot { f: FormulaId::Tricorn, re: "-2", im: "0", zoom_log2: 997.0, max_iter: 4000, label: "Misiurewicz" },
    Spot {
        f: FormulaId::Mandelbrot,
        re: "0.393244168431508343792463225019608018226262305468303",
        im: "0.35598783992006201478671670872364147115824048644429",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Multibrot3,
        re: "-0.197571253144271260621559540066667114142696943940709",
        im: "0.912111671714974486787023707967348678148248294809181",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Multibrot4,
        re: "-0.195250977198937551456640267281472031805282554876881",
        im: "0.587858325470188015168675732093477734575015979667528",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Multibrot5,
        re: "-0.809490304678399937292448214205252998933486931081827",
        im: "0.618459622041811986521470217827580876037655807468029",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Tricorn,
        re: "0.645465754255747539982181672396210282849178100996507",
        im: "1.055950580669526786178956104498164663222050166750567",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Tricorn3,
        re: "-0.661587648843406908752238572598912795633831011102466",
        im: "0.858476338695018298239305551461829317702900502549317",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::BurningShip,
        re: "-0.814038313306222713294069395115388845295038966842642",
        im: "0.605525089667880841402281381541459434582557104185092",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::BurningShip,
        re: "-0.814038313306222713294069395112612497050554865006940953119099695105830497866870571136681697771815327766306756579480847344",
        im: "0.605525089667880841402281381540162837885968792633336346143392295984235747027062281874294141811161894509990778053391465835",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::BurningShip,
        re: "-0.814038313306222713294069395112612497050554865006940953119099695105830497866870571136681697771815327520608726984402203526352482246118428457677919183445403913280629043799450720228277371506489138927858586506850529639739580115685969471968770753723015227801442675749089419589981162263138457242310730989045513584734068670627031",
        im: "0.60552508966788084140228138154016283788596879263333634614339229598423574702706228187429414181116189472798876988442563364039779249348520519686398031670653001341222058189627523887415912518417860848759856095549340164126955442386824410712005178689704930785311501556049046248902340110075226841879165917150064096724901074703586",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::BurningShip3,
        re: "0.024223411225978187551229975216574562766884225712406",
        im: "-1.21502901185108468192844755740567867342916150480882",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::BurningShip3,
        re: "0.024223411225978187551229975217595994755028391781608601774627342341936204972166635462885195609967622582048504112182105879",
        im: "-1.215029011851084681928447557406038438445392935078650042041000510493895351935895892380754018959669267284744425818666360992",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::BurningShip3,
        re: "0.024223411225978187551229975217595994755028391781608601774627342341936204972166635462885195609967622706731408480128631987195321359208139935205910330480331552529405416693066244418390459369244934434528641861515047243904738328676786389395313259094828611994066015825117855886708494689211008828813772689948536005173741223558859",
        im: "-1.215029011851084681928447557406038438445392935078650042041000510493895351935895892380754018959669267370175343946041718547703446093226518197079268088508414080990950548059501200292722032873418659087783280762485840162943892542669970696620052217946830096831873723017458943185258181782492933940817529295007140264861041865823481",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Celtic,
        re: "-1.269153448497375869909266806665771000072129980415106",
        im: "0.120737676019618137285540313983792258889023607489939",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Celtic,
        re: "-1.269153448497375869909266806666771135254040201446106119931704021367045736030993617576314393985814267059950821639734027432",
        im: "0.120737676019618137285540313982986618770961864663155494696144324818804978873847685388306972674387001926176357162506963507",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Celtic,
        re: "-1.269153448497375869909266806666771135254040201446106119931704021367045736030993617576314393985814267410733530890136857271931766900980898748790197553505258382374836489435445251297791231097905370003864260981732881183095644481341135573546376420930565164869676776093425533985924743473395803862434251504351611823636263379510331",
        im: "0.120737676019618137285540313982986618770961864663155494696144324818804978873847685388306972674387002075614281830065985305766813862015589655804046225661845167067549182594918592026534932715055841029601234298451208628424029015490608235999049858465376360022806025933601119429934315987637786249890704707853821784211345339058607",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Buffalo,
        re: "-1.11663263973407554244989958243957080731100299104232",
        im: "0.962462108028608716563757780991156523048024394963813",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Buffalo,
        re: "-1.116632639734075542449899582439621673576521256353387721933493926175630709339213529344012875874689391262705268446193892526",
        im: "0.962462108028608716563757780990937423955561060815450919180300645943451427537589954361624230734662870961718546608969992201",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Buffalo,
        re: "-1.116632639734075542449899582439621673576521256353387721933493926175630709339213529344012875874689391454676198102110024763654188570396362996720803998176500554397433286733191332593537216096204112153344043416448336830041034010804777607956399193772477758502710091846094035614792203842295912940859262542342282279651813421400077",
        im: "0.962462108028608716563757780990937423955561060815450919180300645943451427537589954361624230734662871115460244063529660601370804404427914445958347845141980137187225412221216632043536600042531546781154316167692005166497436591778800006188273907058248116138427540635981284675494672805783848569796813949230329772937568203302082",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularMandelbrot,
        re: "-0.234116578505983393352102398283000014739923199361472",
        im: "0.712887762301654234177871418551730333602026000704789",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularMandelbrot,
        re: "-0.234116578505983393352102398282673411500295824135380318805856380505660548059047284278819964988259217682415475708362754159",
        im: "0.712887762301654234177871418550932116360953381483758679979883042465466592600370092955105753342283974641262906381322154308",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularMandelbrot,
        re: "-0.234116578505983393352102398282673411500295824135380318805856380505660548059047284278819964988259217878563329694059681489677351111434580148171593986710129043939229339759246759712326942464552549535940231954987553983981187286692852838324007870890625393048326265242516380266060375821287436778723921850662030984589457824083875",
        im: "0.712887762301654234177871418550932116360953381483758679979883042465466592600370092955105753342283974419547875879492941219827576607657217390343474222016382896578195665089790321701492893163171759139278435653647660439257783823219505728584782536709392680197344210780249012961575348289556051619799063142882044086523453380979644",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularBurningShip,
        re: "-0.716239968738372196851158547098462775670348898251262",
        im: "-0.576101886444386973685685153025195750647823165656851",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularBurningShip,
        re: "-0.71623996873837219685115854709690583368723054916721162574584070619169105970807547543136002768985498080914862790613356324",
        im: "-0.576101886444386973685685153024978625641164888449809833644972139269477169659654919553487675965893945249766178010920689611",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularBurningShip,
        re: "-0.716239968738372196851158547096905833687230549167211625745840706191691059708075475431360027689854981066492777508050703015459770576057578561955774311822672705750426241047565034970839797258197561624992344957139235903150086540124642074736114843596012019613438936870935653133847892000607470900118925248649839899187638126299478",
        im: "-0.576101886444386973685685153024978625641164888449809833644972139269477169659654919553487675965893945162455085425214129207237272598322899328710840996663741081206995069147649673185731796104106186505028175257814960555837403186643057494896427310167265951903657680083579354679471009815760656647248833010804510270480988871272365",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::CelticMandelbar,
        re: "-1.245112827413870085793421122255582752962445250537106",
        im: "0.129994796955580246687066831696918048894399339807594",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::CelticMandelbar,
        re: "-1.245112827413870085793421122257411632712919277334159264667059857824867555368763190162197389879333084778929177248914570194",
        im: "0.129994796955580246687066831696116781811135057050783655967897079000611886593477658387890745842728603177035007704452195562",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::CelticMandelbar,
        re: "-1.245112827413870085793421122257411632712919277334159264667059857824867555368763190162197389879333084805741038281575005850978824501940762748333047463957861462337919466587156785064782822051237045698025390603596480514104354715313838410311411721039433186226286991285222313537232005678905085281604767726170260928554626248365952",
        im: "0.129994796955580246687066831696116781811135057050783655967897079000611886593477658387890745842728602975213377483379356295056930285766789505696188522535729103692607618332584980159238178517460297228042498907677906457156425190410481235353085690664292584303432784955819766781505417551116180983742594528332726278686276904477435",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularCeltic,
        re: "-0.354420615479536971162241711854387842779237167388375",
        im: "1.037285027275615062243207123237483190496631489420373",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularCeltic,
        re: "-0.354420615479536971162241711854579968199704309926831865936249238376815918941824785294373802691908906961602670956311442922",
        im: "1.037285027275615062243207123238646650160131248709949270263440755598376555531284933894535875527610847871106636921225369404",
        zoom_log2: 332.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::PerpendicularCeltic,
        re: "-0.354420615479536971162241711854579968199704309926831865936249238376815918941824785294373802691908906686923290567589669608793183478675791973949357435816693905352257333598386601198386690303842265045536455308992202567462252523593097288215624543573372945077840604823726387348588975256888930069822444736045250399308341162076978",
        im: "1.037285027275615062243207123238646650160131248709949270263440755598376555531284933894535875527610848040420910060088967118522242458077770991468872257578736654722109907711259311212096668518772597015585083128832834853965955908408426347411958731748395261490132132306699564460236556582398358971336972687115495550510183309044336",
        zoom_log2: 997.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    Spot {
        f: FormulaId::Heart,
        re: "-0.043495338665870663294721680492053891316018543134557",
        im: "0.266198147662015694312451630817399405524681389358101",
        zoom_log2: 100.0,
        max_iter: 16000,
        label: "Auto-Zoom",
    },
    // SPOTS-END
];

/// Thread-Pool mit höchstens 8 Threads (Projektregel), `FZ_THREADS` überschreibt.
pub fn pool() -> rayon::ThreadPool {
    let n = std::env::var("FZ_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(8usize).clamp(1, 8);
    rayon::ThreadPoolBuilder::new().num_threads(n).build().expect("Pool")
}

fn parse_size(s: Option<&String>, def: (u32, u32)) -> (u32, u32) {
    s.and_then(|s| {
        let (a, b) = s.split_once(['x', '×'])?;
        Some((a.parse().ok()?, b.parse().ok()?))
    })
    .unwrap_or(def)
}

fn formulas_arg(a: Option<&String>) -> Vec<FormulaId> {
    match a.map(|s| s.as_str()) {
        None | Some("all") => FormulaId::all().filter(|f| f.info().path == ComputePath::Deep).collect(),
        Some(k) => FormulaId::all().filter(|f| f.key() == k).collect(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pool = pool();
    match args.get(1).map(|s| s.as_str()) {
        Some("find") => {
            let fs = formulas_arg(args.get(2));
            let targets: Vec<f64> =
                args.get(3).map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_else(|| TARGETS.to_vec());
            for f in fs {
                let t0 = Instant::now();
                // holomorphe Formeln brauchen in der Tiefe mehr Iterationen; Betragsformeln werden
                // mit vielen Iterationen präzisionschaotisch (ruhigere Orte mit kleinerer Grenze)
                let cap = 16_000;
                let locs = pool.install(|| autozoom(f, &targets, 1000, cap, 6.0));
                for l in &locs {
                    println!("{}", spot_line(l, "Auto-Zoom"));
                }
                eprintln!("  {} gefunden in {:.1}s", f.key(), t0.elapsed().as_secs_f64());
            }
        }
        Some("misiurewicz") => {
            for f in [FormulaId::Mandelbrot, FormulaId::Multibrot3, FormulaId::Multibrot4, FormulaId::Multibrot5, FormulaId::Tricorn] {
                for z in TARGETS {
                    let loc = misiurewicz_location(f, z, 4000).expect("Misiurewicz-Punkt");
                    println!("{}", spot_line(&loc, "Misiurewicz"));
                }
            }
        }
        Some("all") => {
            let (w, h) = parse_size(args.get(2), (32, 18));
            println!("{}", table_header());
            let mut total = 0;
            for s in SPOTS {
                let loc = s.location();
                let rep = pool.install(|| validate(&loc, w, h, s.label));
                println!("{}", table_row(s.f, &rep));
                for (x, y, gt, got) in &rep.real_list {
                    eprintln!("    echter Fehler bei ({x},{y}): Wahrheit {gt:?}, Deep-Weg {got:?}");
                }
                total += rep.real_errors;
            }
            eprintln!("echte Fehler gesamt: {total}");
        }
        Some("check") if args.len() >= 7 => {
            let f = formulas_arg(args.get(2)).into_iter().next().expect("Formel");
            let mut loc = Location::from_decimal(f, &args[3], &args[4], args[5].parse().expect("zoom_log2")).expect("Ort");
            loc.max_iter = args[6].parse().expect("max_iter");
            let (w, h) = parse_size(args.get(7), (32, 18));
            let rep = pool.install(|| validate(&loc, w, h, "Eingabe"));
            println!("{}\n{}", table_header(), table_row(f, &rep));
        }
        // P4-C1: rationale Klassen K4/K5
        Some("rational-find") if args.len() >= 3 => {
            let f = FormulaId::all().find(|f| f.key() == args[2]).expect("Formel");
            let targets: Vec<f64> =
                args.get(3).map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_else(|| TARGETS.to_vec());
            let mut loc = Location::default_for(f);
            loc.max_iter = loc.max_iter.max(200);
            // FZ_START="re,im,zoom_log2": Startansicht (z. B. ein sichtbares Minibrot)
            if let Ok(st) = std::env::var("FZ_START") {
                let v: Vec<&str> = st.split(',').collect();
                loc = Location::from_decimal(f, v[0], v[1], v[2].parse().expect("zoom")).expect("Start");
                loc.max_iter = 2000;
            }
            if let (Some(a), Some(b)) = (args.get(4), args.get(5)) {
                loc.julia = Some((a.parse().expect("Julia re"), b.parse().expect("Julia im")));
            }
            let t0 = Instant::now();
            let cap: u64 = std::env::var("FZ_CAP").ok().and_then(|v| v.parse().ok()).unwrap_or(50_000);
            let locs = pool.install(|| rational::autozoom_rational(&loc, &targets, cap, 6.0));
            for l in &locs {
                // Periode des nächsten Minibrots (Ball über das Bild, Parameterebene K5)
                let p = if l.julia.is_none() && !l.formula.info().pixel_is_z0 {
                    let c = rational::center_cfixed(l, 18);
                    let r = FrameSpec::new(l, 32, 18).half_diagonal().to_f64();
                    rational::ball_period(l.formula, &l.params, &c, r, 1 << 22).unwrap_or(0)
                } else {
                    0
                };
                println!("{} p={p}", rational::rational_spot_line(l));
            }
            eprintln!("  {} gefunden in {:.1}s", f.key(), t0.elapsed().as_secs_f64());
        }
        Some("rational-minibrot") if args.len() >= 3 => {
            let f = FormulaId::all().find(|f| f.key() == args[2]).expect("Formel");
            let targets: Vec<f64> =
                args.get(3).map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_else(|| TARGETS.to_vec());
            let cap: u64 = std::env::var("FZ_CAP").ok().and_then(|v| v.parse().ok()).unwrap_or(200_000);
            let loc = Location::default_for(f);
            let t0 = Instant::now();
            for (l, p) in pool.install(|| rational::minibrot_chain(&loc, &targets, cap, 6.0)) {
                println!("{} p={p}", rational::rational_spot_line(&l));
            }
            eprintln!("  {} in {:.1}s", f.key(), t0.elapsed().as_secs_f64());
        }
        Some("rational-check") if args.len() >= 7 => {
            let f = FormulaId::all().find(|f| f.key() == args[2]).expect("Formel");
            let mut loc = Location::from_decimal(f, &args[3], &args[4], args[5].parse().expect("zoom_log2")).expect("Ort");
            loc.max_iter = args[6].parse().expect("max_iter");
            let (w, h) = parse_size(args.get(7), (32, 18));
            if let (Some(a), Some(b)) = (args.get(8), args.get(9)) {
                loc.julia = Some((a.parse().expect("Julia re"), b.parse().expect("Julia im")));
            }
            println!("{}", table_header());
            for (lab, r) in [("Σ", rational::render_generic as Renderer), ("schnell", rational::render_generic_fast as Renderer)] {
                let rep = pool.install(|| validate_with(&loc, w, h, lab, r));
                println!("{}  Σmax {:?}", table_row(f, &rep), rep.sigma_max);
                for (x, y, gt, got) in &rep.real_list {
                    eprintln!("    echter Fehler bei ({x},{y}): Wahrheit {gt:?}, Deep-Weg {got:?}");
                }
            }
        }
        // P4-C3: K6/K8. two-find <formel> [z1,z2,…] [jre jim|- -] [p0 p1]; FZ_START="re,im,zoom", FZ_CAP
        Some("two-find") if args.len() >= 3 => {
            let f = FormulaId::all().find(|f| f.key() == args[2]).expect("Formel");
            let targets: Vec<f64> =
                args.get(3).map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_else(|| TARGETS.to_vec());
            let mut loc = Location::default_for(f);
            loc.julia = None;
            if let Ok(st) = std::env::var("FZ_START") {
                let v: Vec<&str> = st.split(',').collect();
                loc = Location::from_decimal(f, v[0], v[1], v[2].parse().expect("zoom")).expect("Start");
                loc.julia = None;
            }
            loc.max_iter = std::env::var("FZ_ITER").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
            if let (Some(a), Some(b)) = (args.get(4), args.get(5))
                && a != "-"
            {
                loc.julia = Some((a.parse().expect("Julia re"), b.parse().expect("Julia im")));
            }
            if let (Some(a), Some(b)) = (args.get(6), args.get(7)) {
                loc.params[0] = a.parse().expect("p0");
                loc.params[1] = b.parse().expect("p1");
            }
            let t0 = Instant::now();
            let cap: u64 = std::env::var("FZ_CAP").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
            for l in pool.install(|| two::autozoom_two(&loc, &targets, cap, 6.0)) {
                println!("{}", two::two_spot_line(&l));
            }
            eprintln!("  {} gefunden in {:.1}s", f.key(), t0.elapsed().as_secs_f64());
        }
        // two-png <datei> <formel> <re> <im> <zoom_log2> <max_iter> [jre jim|- -] [p0 p1]; FZ_SIZE=BxH
        Some("two-png") if args.len() >= 8 => {
            let loc = two::location_from_args(&args[3..]);
            let (w, h) = parse_size(std::env::var("FZ_SIZE").ok().as_ref(), (320, 180));
            pool.install(|| two::write_png(&loc, w, h, &args[2]));
        }
        // two-check <formel> <re> <im> <zoom_log2> <max_iter> [jre jim|- -] [p0 p1]; FZ_SIZE=BxH
        Some("two-check") if args.len() >= 7 => {
            let loc = two::location_from_args(&args[2..]);
            let (w, h) = parse_size(std::env::var("FZ_SIZE").ok().as_ref(), (32, 18));
            println!("{}", table_header());
            let which = std::env::var("FZ_RENDER").unwrap_or_else(|_| "sigma,app,plain".into());
            for (lab, r) in [("Σ+NR", two::render_two as Renderer), ("App", two::render_two_fast as Renderer), ("1 Ref.", two::render_two_plain as Renderer)] {
                let key = match lab {
                    "Σ+NR" => "sigma",
                    "App" => "app",
                    _ => "plain",
                };
                if !which.split(',').any(|k| k == key) {
                    continue;
                }
                let rep = pool.install(|| validate_with(&loc, w, h, lab, r));
                println!("{}", table_row(loc.formula, &rep));
                for (x, y, gt, got) in rep.real_list.iter().take(10) {
                    eprintln!("    echter Fehler bei ({x},{y}): Wahrheit {gt:?}, Deep-Weg {got:?}");
                }
            }
        }
        // P4-C4: c4-find <formel> [z1,z2,…] [jre jim|- -] [p0 p1 p2]; FZ_START="re,im,zoom", FZ_CAP
        Some("c4-find") if args.len() >= 3 => {
            let f = FormulaId::all().find(|f| f.key() == args[2]).expect("Formel");
            let targets: Vec<f64> =
                args.get(3).map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_else(|| TARGETS.to_vec());
            let mut loc = Location::default_for(f);
            loc.julia = None;
            if let Ok(st) = std::env::var("FZ_START") {
                let v: Vec<&str> = st.split(',').collect();
                loc = Location::from_decimal(f, v[0], v[1], v[2].parse().expect("zoom")).expect("Start");
                loc.julia = None;
            }
            loc.max_iter = std::env::var("FZ_ITER").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
            if let (Some(a), Some(b)) = (args.get(4), args.get(5))
                && a != "-"
            {
                loc.julia = Some((a.parse().expect("jre"), b.parse().expect("jim")));
            }
            for i in 0..3 {
                if let Some(v) = args.get(6 + i) {
                    loc.params[i] = v.parse().expect("Parameter");
                }
            }
            let cap = std::env::var("FZ_CAP").ok().and_then(|v| v.parse().ok()).unwrap_or(16_000);
            let locs = pool.install(|| c4::autozoom_c4(&loc, &targets, cap, 6.0));
            for l in &locs {
                println!("{}", c4::c4_spot_line(l));
            }
        }
        // c4-check <formel> <re> <im> <zoom_log2> <max_iter> [jre jim|- -] [p0 p1 p2]; FZ_SIZE=BxH
        Some("c4-check") if args.len() >= 7 => {
            let loc = c4::location_from_args(&args[2..]);
            let (w, h) = parse_size(std::env::var("FZ_SIZE").ok().as_ref(), (32, 18));
            println!("{}", table_header());
            let which = std::env::var("FZ_RENDER").unwrap_or_else(|_| "sigma,app".into());
            for (lab, key, r) in [("Σ", "sigma", c4::render_c4 as Renderer), ("App", "app", c4::render_c4_fast as Renderer)] {
                if !which.split(',').any(|k| k == key) {
                    continue;
                }
                let rep = pool.install(|| validate_with(&loc, w, h, lab, r));
                println!("{}", table_row(loc.formula, &rep));
                for (x, y, gt, got) in rep.real_list.iter().take(10) {
                    eprintln!("    echter Fehler bei ({x},{y}): Wahrheit {gt:?}, Deep-Weg {got:?}");
                }
            }
        }
        // lyap-find <Folge> [z1,z2,…]; FZ_START="re,im,zoom", FZ_ITER
        Some("lyap-find") if args.len() >= 3 => {
            let targets: Vec<f64> =
                args.get(3).map(|s| s.split(',').filter_map(|t| t.parse().ok()).collect()).unwrap_or_else(|| TARGETS.to_vec());
            let mut loc = Location::default_for(FormulaId::Lyapunov);
            if let Ok(st) = std::env::var("FZ_START") {
                let v: Vec<&str> = st.split(',').collect();
                loc = Location::from_decimal(FormulaId::Lyapunov, v[0], v[1], v[2].parse().expect("zoom")).expect("Start");
            }
            loc.lyapunov_seq = args[2].clone();
            loc.max_iter = std::env::var("FZ_ITER").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
            let locs = pool.install(|| c4::autozoom_lyap(&loc, &targets, 6.0));
            for l in &locs {
                let (re, im) = l.center_decimal();
                println!("{re} {im} {:.4} {} {}", l.zoom_log2, l.max_iter, l.lyapunov_seq);
            }
        }
        // c4-png <datei> <formel> <re> <im> <zoom_log2> <max_iter> [jre jim|- -] [p0 p1 p2]; FZ_SIZE, FZ_SEQ
        Some("c4-png") if args.len() >= 8 => {
            let mut loc = c4::location_from_args(&args[3..]);
            if let Ok(s) = std::env::var("FZ_SEQ") {
                loc.lyapunov_seq = s;
            }
            let (w, h) = parse_size(std::env::var("FZ_SIZE").ok().as_ref(), (320, 180));
            pool.install(|| c4::write_png(&loc, w, h, &args[2]));
        }
        // lyap-check <re> <im> <zoom_log2> <N> <Folge>; FZ_SIZE=BxH
        Some("lyap-check") if args.len() >= 6 => {
            let loc = c4::lyap_location(&args[2..]);
            let (w, h) = parse_size(std::env::var("FZ_SIZE").ok().as_ref(), (32, 18));
            println!("| Formel | Prüfling | Zoom | N | Zahlentyp | Pixel | exakt | in Streuung | Ausreißer (chaotisch) | markiert | echte Fehler | max \\|Δλ\\| | λ | Spurlänge | Zeit |");
            println!("|---|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---|");
            let which = std::env::var("FZ_RENDER").unwrap_or_else(|_| "sigma,app".into());
            for (lab, key, r) in [("Σ", "sigma", c4::render_c4 as Renderer), ("App", "app", c4::render_c4_fast as Renderer)] {
                if !which.split(',').any(|k| k == key) {
                    continue;
                }
                let rep = pool.install(|| c4::validate_lyap(&loc, w, h, r));
                println!("{}", c4::lyap_row(&loc, lab, &rep));
                for (x, y, gt, got, dev) in rep.list.iter().take(10) {
                    eprintln!("    echter Fehler bei ({x},{y}): λ Wahrheit {gt:.9}, Deep-Weg {got:.9}, |Δ| {dev:.2e}");
                }
            }
        }
        _ => {
            eprintln!("Aufruf: deepcheck find [formel|all] [z1,z2,…] | all [BxH] | check <formel> <re> <im> <zoom_log2> <max_iter> [BxH]");
        }
    }
}
