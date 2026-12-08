//! P4 Welle B (WP4a, Abnahme nach `docs/herleitung/tiefzoom-alle-formeln.md` §9, §11.5):
//! Julia-Modus der 15 Deep-Formeln (K1/K2) und Parametertransformation (Kehrwert-Mandelbrot,
//! Lambda) im CPU-Deep-Weg gegen eine Festkomma-Grundwahrheit.
//!
//! - **Grundwahrheit:** direkte Iteration in `fz_num::Fixed` mit `log2(1/s) + 128` Bit, eigene
//!   Schritte (unabhängig von `fz_core::hp`): Julia `z' = f(z) + k` ab `z₀ = p`; Kehrwert
//!   `z' = z² + 1/p` (Kehrwert per Ganzzahldivision); Lambda `z' = c·z(1 − z)` ab `z₀ = ½`.
//! - **Prüfling:** Deep-Weg mit Auto-Referenz (Mitte + kritischer Orbit bzw. Mandelbrot-Referenz im
//!   Arbeitsraum), BLA je Spur (ε = 2^-40), Glitch-Detektor Σ.
//! - **Auswertung:** wie WP8 (`examples/deepcheck.rs`): abweichende Pixel werden erklärt, wenn die
//!   Wahrheit mit +128 Bit anders ausfällt (präzisionschaotisch) oder sich auf einem Kreis mit
//!   Radius `r ≤ max(10·Σ, 1e-8)` Pixel ändert bzw. das Testergebnis liefert; sonst **echter
//!   Fehler**. Markierte Pixel (`APPROX`, Σ > 10⁻³) zählen getrennt.
//! - **Orte:** Auto-Zoom auf das tiefste entkommene Pixel (×16 je Stufe) mit Zwischenständen bei
//!   10³⁰, 10¹⁰⁰, 10³⁰⁰; für z² + c zusätzlich die E2-Orte (Mitte auf J per Rückwärtsiteration).
//!
//! Schnelle Tests (< 2 min, `--release`): `julia_quick`, `k3_quick`. Gesamtlauf (`#[ignore]`):
//! `julia_all`, `k3_all`; Ausgabe als Markdown-Tabelle (für `docs/messungen/p4-tiefzoom.md`).

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use dashu_base::SquareRoot;
use dashu_int::{IBig, UBig};
use rayon::prelude::*;

use fz_core::bla::{self, BlaOptions};
use fz_core::formula::{ComputePath, FormulaId};
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::location::{Location, f64_scaled_to_fixed};
use fz_core::paramap::{self, PixelMap};
use fz_core::reference::{self, AutoOptions};
use fz_core::render::{DeepContext, DeepOptions, deep_tile, prepare_tracks};
use fz_core::types::{RawImage, flags};
use fz_num::{Fixed, Mul, limbs_for_bits};

// ---------------------------------------------------------------------------------------------
// Ergebnis eines Pixels

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Escaped(u64),
    Interior,
}

impl Outcome {
    fn close(self, o: Outcome) -> bool {
        match (self, o) {
            (Outcome::Escaped(a), Outcome::Escaped(b)) => a.abs_diff(b) <= 1,
            (a, b) => a == b,
        }
    }
    fn n(self) -> Option<u64> {
        match self {
            Outcome::Escaped(n) => Some(n),
            Outcome::Interior => None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Grundwahrheit

/// Ein Schritt `z ← f(z) + c` der 15 Deep-Formeln in Festkomma (formeln.md §2.2).
struct Stepper {
    m: Mul,
    t: [Fixed; 8],
}

impl Stepper {
    fn new(frac: usize) -> Stepper {
        Stepper { m: Mul::with_frac(frac), t: std::array::from_fn(|_| Fixed::zero(frac)) }
    }

    fn step(&mut self, f: FormulaId, x: &mut Fixed, y: &mut Fixed, a: &Fixed, b: &Fixed) {
        use FormulaId::*;
        let m = &mut self.m;
        let [x2, y2, p, q, re, im, u, v] = &mut self.t;
        m.sqr(x2, x);
        m.sqr(y2, y);
        // quadratische Familie: (|x²−y²|?, |x|?, |y|?, Minus im Imaginärteil?)
        let quad = match f {
            Mandelbrot => Some((false, false, false, false)),
            Tricorn => Some((false, false, false, true)),
            BurningShip => Some((false, true, true, true)),
            Celtic => Some((true, false, false, false)),
            Buffalo => Some((true, true, true, true)),
            PerpendicularMandelbrot => Some((false, true, false, true)),
            PerpendicularBurningShip => Some((false, false, true, true)),
            Heart => Some((false, true, false, false)),
            CelticMandelbar => Some((true, false, false, true)),
            PerpendicularCeltic => Some((true, true, false, true)),
            _ => None,
        };
        if let Some((abs_re, ax, ay, minus)) = quad {
            re.set_sub(x2, y2);
            if abs_re {
                re.make_abs();
            }
            p.set(x);
            q.set(y);
            if ax {
                p.make_abs();
            }
            if ay {
                q.make_abs();
            }
            m.mul(im, p, q);
            im.shl1();
            if minus {
                im.negate();
            }
        } else {
            match f {
                Multibrot3 | Tricorn3 | BurningShip3 => {
                    p.set(y2);
                    p.mul_small(3);
                    u.set_sub(x2, p);
                    q.set(x2);
                    q.mul_small(3);
                    v.set_sub(q, y2);
                    p.set(x);
                    q.set(y);
                    if f == BurningShip3 {
                        p.make_abs();
                        q.make_abs();
                    }
                    m.mul(re, p, u);
                    m.mul(im, q, v);
                    if f != Multibrot3 {
                        im.negate();
                    }
                }
                Multibrot4 | Multibrot5 => {
                    u.set_sub(x2, y2);
                    m.mul(v, x, y);
                    v.shl1();
                    m.sqr(p, u);
                    m.sqr(q, v);
                    re.set_sub(p, q);
                    m.mul(im, u, v);
                    im.shl1();
                    if f == Multibrot5 {
                        m.mul(p, re, x);
                        m.mul(q, im, y);
                        m.mul(u, re, y);
                        m.mul(v, im, x);
                        re.set_sub(p, q);
                        im.set_add(u, v);
                    }
                }
                other => panic!("keine Grundwahrheit für {other:?}"),
            }
        }
        x.set_add(re, a);
        y.set_add(im, b);
    }
}

fn escape_run(f: FormulaId, x: Fixed, y: Fixed, a: &Fixed, b: &Fixed, max_iter: u64) -> Outcome {
    escape_run_noisy(f, x, y, a, b, max_iter, None, 53)
}

/// Wie [`escape_run`], optional mit Rundungsrauschen der relativen Größe 2^-level je Schritt und
/// Komponente (Seed): Test auf „präzisionschaotisch“ wie `validate.rs` (V1).
#[allow(clippy::too_many_arguments)]
fn escape_run_noisy(f: FormulaId, mut x: Fixed, mut y: Fixed, a: &Fixed, b: &Fixed, max_iter: u64, seed: Option<u64>, level: i32) -> Outcome {
    let r2 = f.info().bailout.powi(2);
    let frac = x.frac();
    let mut st = Stepper::new(frac);
    let mut rng = seed.unwrap_or(0) | 1;
    let mut noise = |v: &mut Fixed| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let u = (rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
        let d = v.approx_f64() * u * 2f64.powi(-level);
        if d != 0.0 && d.is_finite() {
            v.add_assign(&Fixed::from_f64(d, frac));
        }
    };
    for n in 0..=max_iter {
        let (xf, yf) = (x.approx_f64(), y.approx_f64());
        if xf * xf + yf * yf > r2 {
            return Outcome::Escaped(n);
        }
        if n == max_iter {
            break;
        }
        st.step(f, &mut x, &mut y, a, b);
        if seed.is_some() {
            noise(&mut x);
            noise(&mut y);
        }
    }
    Outcome::Interior
}

/// Julia K1/K2: Wahrheit am Pixel mit Rauschen (`seed`), siehe [`escape_run_noisy`].
fn truth_noisy(loc: &Location, px: f64, py: f64, w: u32, h: u32, seed: u64, level: i32) -> Option<Outcome> {
    let f = loc.formula;
    if f.info().path != ComputePath::Deep {
        return None;
    }
    let bits = truth_bits(loc, h, 0);
    let (re, im) = pixel_ibig(loc, px, py, w, h, bits);
    let (kr, ki) = loc.julia_fixed(bits)?;
    Some(escape_run_noisy(f, fixed(&re, bits), fixed(&im, bits), &fixed(&kr, bits), &fixed(&ki, bits), loc.max_iter, Some(seed), level))
}

/// Lambda `z' = c·z(1 − z)` ab `z₀ = ½`, Flucht `|z| > 1000`.
fn lambda_run(mut x: Fixed, mut y: Fixed, a: &Fixed, b: &Fixed, max_iter: u64) -> Outcome {
    let frac = a.frac();
    let mut m = Mul::with_frac(frac);
    let one = Fixed::from_f64(1.0, frac);
    let mut t: [Fixed; 6] = std::array::from_fn(|_| Fixed::zero(frac));
    let r2 = FormulaId::Lambda.info().bailout.powi(2);
    for n in 0..=max_iter {
        let (xf, yf) = (x.approx_f64(), y.approx_f64());
        if xf * xf + yf * yf > r2 {
            return Outcome::Escaped(n);
        }
        if n == max_iter {
            break;
        }
        let [u, v, p, q, r, s] = &mut t;
        // w = z(1 − z) = (x(1−x) + y², y(1 − 2x))
        u.set_sub(&one, &x);
        m.mul(p, &x, u);
        m.sqr(q, &y);
        u.set_add(p, q); // Re w
        r.set(&x);
        r.shl1();
        s.set_sub(&one, r);
        m.mul(v, &y, s); // Im w
        // z = c·w
        m.mul(p, a, u);
        m.mul(q, b, v);
        x.set_sub(p, q);
        m.mul(p, a, v);
        m.mul(q, b, u);
        y.set_add(p, q);
    }
    Outcome::Interior
}

/// Bits der Grundwahrheit: log2(1/s) + 128 (+ `extra`), Vielfaches von 64.
fn truth_bits(loc: &Location, h: u32, extra: u32) -> u32 {
    // FZ_TRUTH_EXTRA: zusätzliche Bits für schwierige Orte (Julia bei c in tiefen Minibrots)
    let extra = extra + std::env::var("FZ_TRUTH_EXTRA").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let s = loc.spacing(h).log2_abs();
    (((-s).ceil().max(0.0) as u32 + 128 + extra).max(loc.frac_bits + 64)).div_ceil(64) * 64
}

/// Exakter Punkt unter Pixel `(px, py)` mit `bits` Nachkommabits (IBig).
fn pixel_ibig(loc: &Location, px: f64, py: f64, w: u32, h: u32, bits: u32) -> (IBig, IBig) {
    let off = loc.pixel_offset(px, py, w, h);
    let sh = (bits - loc.frac_bits) as usize;
    (
        (&loc.center_re << sh) + f64_scaled_to_fixed(off.re, off.exp, bits),
        (&loc.center_im << sh) + f64_scaled_to_fixed(off.im, off.exp, bits),
    )
}

fn fixed(v: &IBig, bits: u32) -> Fixed {
    Fixed::from_ibig(v, bits, limbs_for_bits(bits))
}

/// Wahrheit am Pixel `(px, py)` für einen Ort (Julia K1/K2, Kehrwert, Lambda, Lambda-Julia).
fn truth_at(loc: &Location, px: f64, py: f64, w: u32, h: u32, extra: u32) -> Outcome {
    let bits = truth_bits(loc, h, extra);
    let (re, im) = pixel_ibig(loc, px, py, w, h, bits);
    let f = loc.formula;
    let julia = loc.julia_fixed(bits);
    match f {
        FormulaId::InverseMandelbrot => {
            let n = &re * &re + &im * &im;
            if n == IBig::ZERO {
                return Outcome::Escaped(0);
            }
            let s = 2 * bits as usize;
            let cre = div_round(&(&re << s), &n);
            let cim = -div_round(&(&im << s), &n);
            let z = Fixed::zero(limbs_for_bits(bits));
            escape_run(FormulaId::Mandelbrot, z.clone(), z, &fixed(&cre, bits), &fixed(&cim, bits), loc.max_iter)
        }
        FormulaId::Lambda => match julia {
            Some((kr, ki)) => lambda_run(fixed(&re, bits), fixed(&im, bits), &fixed(&kr, bits), &fixed(&ki, bits), loc.max_iter),
            None => {
                let frac = limbs_for_bits(bits);
                lambda_run(Fixed::from_f64(0.5, frac), Fixed::zero(frac), &fixed(&re, bits), &fixed(&im, bits), loc.max_iter)
            }
        },
        _ => {
            let (kr, ki) = julia.expect("Julia-Modus");
            escape_run(f, fixed(&re, bits), fixed(&im, bits), &fixed(&kr, bits), &fixed(&ki, bits), loc.max_iter)
        }
    }
}

fn div_round(num: &IBig, den: &IBig) -> IBig {
    let neg = *num < IBig::ZERO;
    let a: UBig = num.clone().into_parts().1;
    let d: UBig = den.clone().into_parts().1;
    let r = IBig::from((a + (&d >> 1usize)) / d);
    if neg { -r } else { r }
}

// ---------------------------------------------------------------------------------------------
// Prüfling

/// Rendert über den Deep-Weg (erzwungen, auch flach): Arbeitsort, Auto-Referenz, BLA je Spur,
/// optional mit Detektor. Rückgabe: Bild, Σ je Pixel (leer ohne Detektor), Modusname.
fn render(loc: &Location, w: u32, h: u32, detect: bool) -> (RawImage, Vec<f64>, String) {
    let cancel = AtomicBool::new(false);
    let plan = paramap::deep_capability(loc).expect("Deep-Weg");
    let work = paramap::work_location(&plan, loc, w, h);
    let wframe = FrameSpec::new(&work, w, h);
    let r = reference::auto_reference(&wframe, &AutoOptions::default(), &cancel, &no_progress).expect("Referenz");
    let set = r.set();
    let radius = paramap::mapped_radius(&plan, loc, w, h);
    let dc_max = if plan.is_julia() {
        fz_core::Fexp::ZERO
    } else {
        let off = fz_core::hp::cx_fe(r.offset_from(&work)).abs();
        fz_core::hp::fexp_of(off + fz_core::hp::fe_of(radius))
    };
    let tables: Vec<Option<fz_core::BlaTable>> = set.tracks.iter().map(|t| bla::build(&t.orbit, dc_max, &BlaOptions::CPU_F64)).collect();
    let frame = FrameSpec::new(loc, w, h);
    let ctx = DeepContext::with_options(
        &frame,
        &r,
        DeepOptions {
            work: Some(&work),
            prepared: Some(prepare_tracks(&r)),
            bla: tables.iter().map(|t| t.as_ref()).collect(),
            mode: None,
            detect: false,
            ..Default::default()
        },
    );
    let mode = format!("{:?}{}", ctx.mode(), if ctx.uses_bla() { "+BLA" } else { "" });
    let (img, _) = deep_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    let mut sig = Vec::new();
    if detect {
        let dctx = DeepContext::with_options(
            &frame,
            &r,
            DeepOptions {
                work: Some(&work),
                prepared: Some(prepare_tracks(&r)),
                bla: tables.iter().map(|t| t.as_ref()).collect(),
                mode: None,
                detect: true,
                ..Default::default()
            },
        );
        let coords: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
        sig = coords.par_iter().map(|&(x, y)| dctx.pixel_checked(x, y, &cancel)).map(|(p, s)| if p.flags & flags::APPROX != 0 { f64::INFINITY } else { s }).collect();
    }
    (img, sig, mode)
}

// ---------------------------------------------------------------------------------------------
// Auswertung

#[derive(Default, Debug)]
struct Report {
    #[allow(dead_code)]
    pixels: usize,
    exact: usize,
    close: usize,
    mismatches: usize,
    prec_chaotic: usize,
    in_radius: usize,
    flagged: usize,
    real: usize,
    interior: usize,
    mean_n: f64,
    max_n: u64,
    sigma_max: f64,
    degenerate: bool,
    mode: String,
    secs_render: f64,
    secs_truth: f64,
}

const RADII: [f64; 3] = [1e-12, 1e-10, 1e-8];

fn validate(loc: &Location, w: u32, h: u32) -> Report {
    let t0 = Instant::now();
    let (img, sig, mode) = render(loc, w, h, true);
    let secs_render = t0.elapsed().as_secs_f64();
    let coords: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
    let t1 = Instant::now();
    let gt: Vec<Outcome> = coords.par_iter().with_max_len(1).map(|&(x, y)| truth_at(loc, x as f64, y as f64, w, h, 0)).collect();
    let mut rep = Report { pixels: coords.len(), mode, secs_render, secs_truth: t1.elapsed().as_secs_f64(), ..Default::default() };
    let (mut sum, mut cnt) = (0.0, 0usize);
    let mut min_n = u64::MAX;
    let mut suspects = Vec::new();
    for (k, &(x, y)) in coords.iter().enumerate() {
        let p = img.get(x, y);
        let test = if p.flags & flags::ESCAPED != 0 { Outcome::Escaped(p.n as u64) } else { Outcome::Interior };
        let s = sig.get(k).copied().unwrap_or(0.0);
        // markiert: entkommene Pixel mit Σ > τ (Innenpixel sind Fangbereich)
        let flagged = test.n().is_some() && (!s.is_finite() || s > 1e-3);
        match gt[k].n() {
            Some(n) => {
                sum += n as f64;
                cnt += 1;
                rep.max_n = rep.max_n.max(n);
                min_n = min_n.min(n);
            }
            None => rep.interior += 1,
        }
        if flagged {
            rep.flagged += 1;
        } else if test.n().is_some() {
            rep.sigma_max = rep.sigma_max.max(s);
        }
        if test == gt[k] {
            rep.exact += 1;
        }
        if test.close(gt[k]) {
            rep.close += 1;
        } else {
            rep.mismatches += 1;
            if !flagged {
                suspects.push((k, test, s));
            }
        }
    }
    rep.mean_n = if cnt > 0 { sum / cnt as f64 } else { 0.0 };
    let span = rep.max_n.saturating_sub(if cnt > 0 { min_n } else { 0 }) as f64;
    // entartet (§9): Spannweite von n unter 5 % des Mittels oder n̄ > 0,95·max_iter
    rep.degenerate = cnt > 0 && (span < 0.05 * rep.mean_n || rep.mean_n > 0.95 * loc.max_iter as f64);
    let verdict: Vec<u8> = suspects
        .par_iter()
        .with_max_len(1)
        .map(|&(k, test, s)| {
            let (x, y) = coords[k];
            let (px, py) = (x as f64, y as f64);
            if !truth_at(loc, px, py, w, h, 128).close(gt[k]) {
                return 1u8;
            }
            // präzisionschaotisch (V1, validate.rs): Rauschen 2^-53, 2^-80, 2^-120 je Schritt (24
            // Seeds je Stufe) ändert das Ergebnis
            for level in [53, 80, 120] {
                for seed in 1..=24u64 {
                    if let Some(o) = truth_noisy(loc, px, py, w, h, seed, level)
                        && (!o.close(gt[k]) || o.close(test))
                    {
                        return 1u8;
                    }
                }
            }
            let lim = (10.0 * s).max(1e-8);
            for &r in RADII.iter().filter(|&&r| r <= lim) {
                for q in 0..8 {
                    let a = q as f64 * std::f64::consts::FRAC_PI_4;
                    let o = truth_at(loc, px + r * a.cos(), py + r * a.sin(), w, h, 0);
                    if o.close(test) || !o.close(gt[k]) {
                        return 2;
                    }
                }
            }
            eprintln!("    echter Fehler bei ({x},{y}): Wahrheit {:?}, Deep-Weg {test:?}, Σ = {s:.1e}", gt[k]);
            0
        })
        .collect();
    rep.prec_chaotic = verdict.iter().filter(|&&v| v == 1).count();
    rep.in_radius = verdict.iter().filter(|&&v| v == 2).count();
    rep.real = verdict.iter().filter(|&&v| v == 0).count();
    rep
}

fn header() -> &'static str {
    "| Formel | Modus | c | Zoom | max_iter | Zahlentyp | n̄ (innen) | exakt | \\|Δn\\| ≤ 1 | abweichend | präz.-chaot. | im Radius | markiert | **echt** | max Σ (unmarkiert) | Zeit Deep / Wahrheit |\n|---|---|---|---|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|"
}

fn row(loc: &Location, rep: &Report) -> String {
    let c = loc.julia.map_or("–".to_string(), |(a, b)| format!("{a:.6}{b:+.6}i"));
    let mode = match paramap::deep_capability(loc).map(|p| (p.map, p.lambda_escape)) {
        Some((PixelMap::Julia, false)) => "Julia",
        Some((PixelMap::Julia, true)) => "Lambda-Julia",
        Some((PixelMap::Inverse, _)) => "Kehrwert",
        Some((PixelMap::Lambda, _)) => "Parameter",
        _ => "?",
    };
    format!(
        "| {} | {mode} | {c} | 1e{:.0} | {} | {} | {:.0} ({}) | {} | {} | {} | {} | {} | {} | **{}** | {:.1e} | {:.1} s / {:.1} s |{}",
        loc.formula.info().name,
        loc.zoom_log10(),
        loc.max_iter,
        rep.mode,
        rep.mean_n,
        rep.interior,
        rep.exact,
        rep.close,
        rep.mismatches,
        rep.prec_chaotic,
        rep.in_radius,
        rep.flagged,
        rep.real,
        rep.sigma_max,
        rep.secs_render,
        rep.secs_truth,
        if rep.degenerate { " entartet" } else { "" }
    )
}

// ---------------------------------------------------------------------------------------------
// Orte

/// Auto-Zoom (Deep-Weg erzwungen): Stufe für Stufe ×2^step auf das tiefste entkommene Pixel (nahe
/// einem Innenpixel bzw. dem Rand), Zwischenstände an den Zielen (log2 des Zooms).
fn autozoom(mut loc: Location, targets: &[f64], step: f64) -> Vec<Location> {
    let (w, h) = (32u32, 18u32);
    let mut out = Vec::new();
    let mut ti = 0;
    let mut guard = 0;
    while ti < targets.len() && guard < 2000 {
        guard += 1;
        let (img, _, _) = render(&loc, w, h, false);
        let mut best: Option<(u64, f64, u32, u32)> = None;
        for y in 0..h {
            for x in 0..w {
                let p = img.get(x, y);
                if p.flags & flags::ESCAPED == 0 {
                    continue;
                }
                let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0);
                let s = p.n as u64;
                if best.is_none_or(|(bs, bd, _, _)| s > bs || (s == bs && d < bd)) {
                    best = Some((s, d, x, y));
                }
            }
        }
        let Some((n, _, x, y)) = best else { break };
        // Iterationen mitwachsen lassen (sonst entartet); FZ_ITER_CAP begrenzt (Betragsformeln:
        // sehr lange Läufe sind dort meist präzisionschaotisch)
        let cap = std::env::var("FZ_ITER_CAP").ok().and_then(|s| s.parse().ok()).unwrap_or(200_000u64);
        if n as f64 > 0.4 * loc.max_iter as f64 {
            loc.max_iter = (loc.max_iter * 2).min(cap);
        }
        let next_zoom = (loc.zoom_log2 + step).min(targets[ti]);
        loc.center_on_pixel(x as f64 + 0.5, y as f64 + 0.5, w, h);
        let f = (next_zoom - loc.zoom_log2).exp2();
        loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, f, w, h);
        loc.ensure_precision(h);
        if loc.zoom_log2 >= targets[ti] - 1e-9 {
            out.push(loc.clone());
            ti += 1;
        }
    }
    out
}

/// Punkt auf der Julia-Menge von z² + c: Rückwärtsiteration `z ← ±√(z − c)` in Festkomma mit
/// zufälligen Zweigen (Startpunkt 1,7 + 0,3i, `steps` Schritte).
fn julia_point_quadratic(c: (f64, f64), bits: u32, steps: usize, seed: u64) -> (IBig, IBig) {
    let one = IBig::ONE << bits as usize;
    let cr = f64_scaled_to_fixed(c.0, 0, bits);
    let ci = f64_scaled_to_fixed(c.1, 0, bits);
    let mut zr = f64_scaled_to_fixed(1.7, 0, bits);
    let mut zi = f64_scaled_to_fixed(0.3, 0, bits);
    let mut rng = seed;
    let isqrt = |v: &IBig| -> IBig {
        // √(v/2^bits)·2^bits = √(v·2^bits)
        let a: UBig = v.clone().into_parts().1;
        IBig::from((a << bits as usize).sqrt())
    };
    for _ in 0..steps {
        let (wr, wi) = (&zr - &cr, &zi - &ci);
        // |w|
        let n2 = (&wr * &wr + &wi * &wi) >> bits as usize;
        let r = isqrt(&n2);
        let a = isqrt(&((&r + &wr) >> 1usize).max(IBig::ZERO));
        let mut b = isqrt(&((&r - &wr) >> 1usize).max(IBig::ZERO));
        if wi < IBig::ZERO {
            b = -b;
        }
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        if (rng >> 33) & 1 == 1 {
            zr = -a;
            zi = -b;
        } else {
            zr = a;
            zi = b;
        }
    }
    let _ = one;
    (zr, zi)
}

fn julia_loc(f: FormulaId, c: (f64, f64), zoom_log2: f64, max_iter: u64) -> Location {
    let mut loc = Location::default_for(f);
    loc.center_re = IBig::ZERO;
    loc.center_im = IBig::ZERO;
    loc.frac_bits = 128;
    loc.zoom_log2 = zoom_log2;
    loc.julia = Some(c);
    loc.max_iter = max_iter;
    loc.ensure_precision(4320);
    loc
}

/// E2-Ort: Julia z² + c bei Tiefe `10^-d10`, Mitte auf J (+ Versatz 0,37/0,22 Pixel).
fn e2_loc(c: (f64, f64), d10: f64, max_iter: u64, h: u32) -> Location {
    let zoom_log2 = d10 / std::f64::consts::LOG10_2 + 2.0 - (h as f64).log2();
    let mut loc = julia_loc(FormulaId::Mandelbrot, c, zoom_log2, max_iter);
    let bits = fz_core::location::bits_for_zoom(zoom_log2, h) + 64;
    let (zr, zi) = julia_point_quadratic(c, bits, bits as usize + 200, 12345);
    loc.center_re = zr;
    loc.center_im = zi;
    loc.frac_bits = bits;
    loc.pan_pixels(-0.37, 0.22, h);
    loc
}

fn pool() -> rayon::ThreadPool {
    let n = std::env::var("RAYON_NUM_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4usize).min(8);
    rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap()
}

fn run_all(locs: &[Location], w: u32, h: u32) -> usize {
    let mut real = 0;
    eprintln!("{}", header());
    for loc in locs {
        let rep = validate(loc, w, h);
        eprintln!("{}", row(loc, &rep));
        real += rep.real;
    }
    real
}

/// Tiefe (log2 des Zooms) für eine Pixelgröße 10^-d bei Bildhöhe h.
fn zoom_for(d10: f64, h: u32) -> f64 {
    d10 / std::f64::consts::LOG10_2 + 2.0 - (h as f64).log2()
}

// ---------------------------------------------------------------------------------------------
// Tests

/// Kurzlauf: E2-Orte für z² + c bei 10⁻³⁰ und 10⁻³⁰⁰, Burning-Ship-Julia per Auto-Zoom bei 10¹⁰⁰.
#[test]
fn julia_quick() {
    pool().install(|| {
        let (w, h) = (24u32, 14u32);
        let nuc = (-0.743_643_887_037_151, 0.131_825_904_205_33);
        let mut locs = vec![
            e2_loc((0.0, 1.0), 30.0, 2000, h),
            e2_loc((-1.0, 0.0), 30.0, 4000, h),
            e2_loc((0.0, 1.0), 300.0, 4000, h),
        ];
        let _ = nuc;
        let bs = autozoom(julia_loc(FormulaId::BurningShip, FormulaId::BurningShip.info().default_julia, 0.2, 2000), &[zoom_for(100.0, h)], 6.0);
        locs.extend(bs);
        let real = run_all(&locs, w, h);
        assert_eq!(real, 0, "echte Fehler im Julia-Deep-Weg");
    });
}

/// Kurzlauf K3: Kehrwert-Mandelbrot und Lambda (Parameter und Julia) per Auto-Zoom bis 10⁵⁰.
#[test]
fn k3_quick() {
    pool().install(|| {
        let (w, h) = (24u32, 14u32);
        let mut locs = Vec::new();
        let mut inv = Location::default_for(FormulaId::InverseMandelbrot);
        inv.max_iter = 2000;
        locs.extend(autozoom(inv, &[zoom_for(50.0, h)], 6.0));
        let mut lam = Location::default_for(FormulaId::Lambda);
        lam.max_iter = 2000;
        locs.extend(autozoom(lam, &[zoom_for(50.0, h)], 6.0));
        let lj = julia_loc(FormulaId::Lambda, FormulaId::Lambda.info().default_julia, -0.3, 2000);
        locs.extend(autozoom(lj, &[zoom_for(50.0, h)], 6.0));
        let real = run_all(&locs, w, h);
        assert_eq!(real, 0, "echte Fehler im K3-Deep-Weg");
    });
}

/// Gesamtlauf Julia: alle 15 Deep-Formeln per Auto-Zoom (c = Vorgabe der Formel) bei 10³⁰, 10¹⁰⁰,
/// 10³⁰⁰ und die E2-Orte (drei Arten von c) bei 10⁻³⁰, 10⁻⁶⁰, 10⁻³⁰⁰.
#[test]
#[ignore]
fn julia_all() {
    pool().install(|| {
        let (w, h) = (32u32, 18u32);
        let mut locs = Vec::new();
        let nuc = (-0.743_643_887_037_151, 0.131_825_904_205_33);
        for (c, it) in [(nuc, 20_000u64), ((0.0, 1.0), 4000), ((-1.0, 0.0), 8000)] {
            for d in [30.0, 60.0, 300.0] {
                locs.push(e2_loc(c, d, it, h));
            }
        }
        let only = std::env::var("FZ_JULIA_ONLY").ok();
        for f in FormulaId::all().filter(|f| f.info().path == ComputePath::Deep) {
            if only.as_ref().is_some_and(|o| !f.key().contains(o.as_str())) {
                continue;
            }
            let start = julia_loc(f, f.info().default_julia, 0.2, 2000);
            let t0 = Instant::now();
            let found = autozoom(start, &[zoom_for(30.0, h), zoom_for(100.0, h), zoom_for(300.0, h)], 6.0);
            eprintln!("  {}: {} Orte in {:.1} s", f.key(), found.len(), t0.elapsed().as_secs_f64());
            locs.extend(found);
        }
        let real = run_all(&locs, w, h);
        assert_eq!(real, 0, "echte Fehler im Julia-Deep-Weg");
    });
}

/// Gesamtlauf K3: Kehrwert-Mandelbrot, Lambda und Lambda-Julia bei 10³⁰, 10¹⁰⁰, 10³⁰⁰.
#[test]
#[ignore]
fn k3_all() {
    pool().install(|| {
        let (w, h) = (32u32, 18u32);
        let targets = [zoom_for(30.0, h), zoom_for(100.0, h), zoom_for(300.0, h)];
        let mut locs = Vec::new();
        let mut inv = Location::default_for(FormulaId::InverseMandelbrot);
        inv.max_iter = 2000;
        locs.extend(autozoom(inv, &targets, 6.0));
        let mut lam = Location::default_for(FormulaId::Lambda);
        lam.max_iter = 2000;
        locs.extend(autozoom(lam, &targets, 6.0));
        let lj = julia_loc(FormulaId::Lambda, FormulaId::Lambda.info().default_julia, -0.3, 2000);
        locs.extend(autozoom(lj, &targets, 6.0));
        let real = run_all(&locs, w, h);
        assert_eq!(real, 0, "echte Fehler im K3-Deep-Weg");
    });
}

/// Flacher Zoom: Der Deep-Weg (erzwungen) zählt wie V1 (Standard-Weg in f64): Kehrwert, Lambda,
/// Julia. Abweichungen nur an Rändern (Rundung), höchstens 2 % mit |Δn| > 1.
#[test]
fn flat_like_v1() {
    let (w, h) = (64u32, 36u32);
    let cancel = AtomicBool::new(false);
    let mut cases = vec![Location::default_for(FormulaId::Lambda), Location::default_for(FormulaId::InverseMandelbrot)];
    cases[1].zoom_log2 = 3.0; // weg vom Pol
    cases.push(julia_loc(FormulaId::Mandelbrot, (-0.8, 0.156), 0.2, 500));
    cases.push(julia_loc(FormulaId::BurningShip, FormulaId::BurningShip.info().default_julia, 0.2, 500));
    cases.push(julia_loc(FormulaId::Lambda, (2.9, 0.2), -0.3, 500));
    for loc in cases {
        let (deep, _, _) = render(&loc, w, h, false);
        let (std_img, _) = fz_core::render::standard_tile(&FrameSpec::new(&loc, w, h), &FrameSpec::new(&loc, w, h).full_tile(), &cancel, &no_progress).unwrap();
        let mut bad = 0;
        for (a, b) in deep.pixels.iter().zip(&std_img.pixels) {
            let ka = a.flags & (flags::ESCAPED | flags::INTERIOR);
            let kb = b.flags & (flags::ESCAPED | flags::INTERIOR);
            if ka != kb || (a.n as i64 - b.n as i64).abs() > 1 {
                bad += 1;
            }
        }
        let frac = bad as f64 / deep.pixels.len() as f64;
        eprintln!("{:?} julia={:?}: {bad} von {} abweichend", loc.formula, loc.julia, deep.pixels.len());
        assert!(frac <= 0.02, "{:?}: {:.1} % abweichend", loc.formula, 100.0 * frac);
    }
}

/// Hilfe (kein Test im engeren Sinn): Auto-Zoom-Orte als JSON ausgeben (für feste Orte in den
/// GPU-Tests `fz-gpu/tests/gpu/t_julia.rs` und die App-Skripte).
#[test]
#[ignore]
fn print_spots() {
    pool().install(|| {
        let h = 18u32;
        let mut out = Vec::new();
        let bs = julia_loc(FormulaId::BurningShip, FormulaId::BurningShip.info().default_julia, 0.2, 2000);
        out.extend(autozoom(bs, &[zoom_for(30.0, h), zoom_for(100.0, h)], 6.0));
        let m3 = julia_loc(FormulaId::Multibrot3, FormulaId::Multibrot3.info().default_julia, 0.2, 2000);
        out.extend(autozoom(m3, &[zoom_for(30.0, h)], 6.0));
        let mut inv = Location::default_for(FormulaId::InverseMandelbrot);
        inv.max_iter = 2000;
        out.extend(autozoom(inv, &[zoom_for(30.0, h), zoom_for(100.0, h), zoom_for(300.0, h)], 6.0));
        let mut lam = Location::default_for(FormulaId::Lambda);
        lam.max_iter = 2000;
        out.extend(autozoom(lam, &[zoom_for(30.0, h), zoom_for(100.0, h)], 6.0));
        let lj = julia_loc(FormulaId::Lambda, FormulaId::Lambda.info().default_julia, -0.3, 2000);
        out.extend(autozoom(lj, &[zoom_for(30.0, h)], 6.0));
        for l in out {
            println!("{}", serde_json::to_string(&l.to_dto()).unwrap());
        }
    });
}

/// Die festen Orte der GPU-Tests (`fz-gpu/tests/gpu/data/julia_k3_spots.jsonl`) gegen die
/// Grundwahrheit (CPU-Deep-Weg). `FZ_SPOT` filtert nach Formel-Schlüssel.
#[test]
#[ignore]
fn gpu_spots_cpu_truth() {
    pool().install(|| {
        let (w, h) = (48u32, 27u32);
        let text = include_str!("../../fz-gpu/tests/gpu/data/julia_k3_spots.jsonl");
        let only = std::env::var("FZ_SPOT").ok();
        let mut locs = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let dto: fz_core::LocationDto = serde_json::from_str(line).unwrap();
            let mut loc = Location::from_dto(&dto).unwrap();
            loc.max_iter = loc.max_iter.min(20_000);
            if only.as_ref().is_some_and(|o| !loc.formula.key().contains(o.as_str())) {
                continue;
            }
            locs.push(loc);
        }
        let real = run_all(&locs, w, h);
        assert_eq!(real, 0);
    });
}

/// Suche nach nicht präzisionschaotischen Julia-Orten der Betragsformeln (für GPU-Tests):
/// Auto-Zoom bis 10³⁰ mit begrenzten Iterationen, Prüfung gegen die Wahrheit, Ausgabe als JSON.
#[test]
#[ignore]
fn print_k2_spots() {
    pool().install(|| {
        let (w, h) = (24u32, 14u32);
        for f in [FormulaId::BurningShip, FormulaId::Celtic, FormulaId::Heart, FormulaId::PerpendicularMandelbrot, FormulaId::Buffalo] {
            let start = julia_loc(f, f.info().default_julia, 0.2, 1000);
            for l in autozoom(start, &[zoom_for(30.0, h)], 6.0) {
                let rep = validate(&l, w, h);
                eprintln!("{}", row(&l, &rep));
                println!("{}", serde_json::to_string(&l.to_dto()).unwrap());
            }
        }
    });
}

/// Diagnose eines Pixels (FZ_PX="x,y"): Deep-Weg (f64, gemischt, Detektor) gegen die Wahrheit,
/// Bahn der Wahrheit in f64 alle 100 Schritte.
#[test]
#[ignore]
fn debug_pixel() {
    let text = std::fs::read_to_string(std::env::var("FZ_SPOT_FILE").unwrap_or_else(|_| "tests/bs_julia_spot.json".into())).unwrap();
    let dto: fz_core::LocationDto = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let loc = Location::from_dto(&dto).unwrap();
    let (w, h) = (24u32, 14u32);
    let px = std::env::var("FZ_PX").unwrap_or_else(|_| "10,7".into());
    let (x, y) = px.split_once(',').map(|(a, b)| (a.parse::<u32>().unwrap(), b.parse::<u32>().unwrap())).unwrap();
    let cancel = AtomicBool::new(false);
    let plan = paramap::deep_capability(&loc).unwrap();
    let work = paramap::work_location(&plan, &loc, w, h);
    let r = reference::auto_reference(&FrameSpec::new(&work, w, h), &AutoOptions::default(), &cancel, &no_progress).unwrap();
    eprintln!("Referenz: Mitte {} Werte (entkommen {:?}), kritisch {} Werte (entkommen {:?}), Bits {}", r.orbit.z.len(), r.orbit.escaped_at, r.julia.as_ref().unwrap().critical.z.len(), r.julia.as_ref().unwrap().critical.escaped_at, r.point.frac_bits);
    let frame = FrameSpec::new(&loc, w, h);
    for mode in [fz_core::render::NumberMode::F64, fz_core::render::NumberMode::Mixed] {
        let ctx = DeepContext::with_options(&frame, &r, DeepOptions { work: Some(&work), mode: Some(mode), ..Default::default() });
        eprintln!("{mode:?}: {:?}", ctx.pixel(x, y, &cancel));
    }
    let ctx = DeepContext::with_options(&frame, &r, DeepOptions { work: Some(&work), detect: true, ..Default::default() });
    eprintln!("Detektor: {:?}", ctx.pixel_checked(x, y, &cancel));
    eprintln!("Wahrheit: {:?}", truth_at(&loc, x as f64, y as f64, w, h, 0));
    for (k, l) in [(1u64, 53), (2, 40), (3, 30), (4, 20)] {
        eprintln!("Wahrheit verrauscht (seed {k}, 2^-{l}): {:?}", truth_noisy(&loc, x as f64, y as f64, w, h, k, l));
    }
    // Bahn der Wahrheit
    let bits = truth_bits(&loc, h, 0);
    let (re, im) = pixel_ibig(&loc, x as f64, y as f64, w, h, bits);
    let (kr, ki) = loc.julia_fixed(bits).unwrap();
    let (mut zx, mut zy) = (fixed(&re, bits), fixed(&im, bits));
    let (a, b) = (fixed(&kr, bits), fixed(&ki, bits));
    let mut st = Stepper::new(zx.frac());
    // f64-Bahn direkt zum Vergleich (zeigt, ab wann f64 auseinanderläuft)
    let (mut fx, mut fy) = (zx.approx_f64(), zy.approx_f64());
    let (ka, kb) = loc.julia.unwrap();
    for n in 0..1200u32 {
        if n % 50 == 0 || (1150..1170).contains(&n) {
            eprintln!("  n={n}: Wahrheit ({:.6e}, {:.6e})  f64 direkt ({fx:.6e}, {fy:.6e})", zx.approx_f64(), zy.approx_f64());
        }
        st.step(FormulaId::BurningShip, &mut zx, &mut zy, &a, &b);
        let t = fx * fx - fy * fy + ka;
        fy = -2.0 * (fx * fy).abs() + kb;
        fx = t;
    }
}

/// Diagnose Burning-Ship-Julia (10,7): Wie selten ist das Entkommen? 400 verrauschte Läufe der
/// Wahrheit (2^-53) und der Deep-Weg unter Verschiebungen um 1e-15 … 1e-9 Pixel.
#[test]
#[ignore]
fn debug_bs_leak() {
    pool().install(|| {
        let (w, h) = (24u32, 14u32);
        let start = julia_loc(FormulaId::BurningShip, FormulaId::BurningShip.info().default_julia, 0.2, 1000);
        // wie print_k2_spots (FZ_ITER_CAP=4000 setzen)
        let loc = autozoom(start, &[zoom_for(30.0, h)], 6.0).pop().unwrap();
        let (x, y) = (10u32, 7u32);
        {
            let cancel = AtomicBool::new(false);
            let plan = paramap::deep_capability(&loc).unwrap();
            let work = paramap::work_location(&plan, &loc, w, h);
            let rf = reference::auto_reference(&FrameSpec::new(&work, w, h), &AutoOptions::default(), &cancel, &no_progress).unwrap();
            for mode in [fz_core::render::NumberMode::F64, fz_core::render::NumberMode::Mixed] {
                let ctx = DeepContext::with_options(&FrameSpec::new(&loc, w, h), &rf, DeepOptions { work: Some(&work), mode: Some(mode), ..Default::default() });
                eprintln!("genau: {mode:?} {:?}", ctx.pixel(x, y, &cancel));
            }
            let ctx = DeepContext::with_options(&FrameSpec::new(&loc, w, h), &rf, DeepOptions { work: Some(&work), detect: true, ..Default::default() });
            eprintln!("genau: Detektor {:?}", ctx.pixel_checked(x, y, &cancel));
            let (img, _, _) = render(&loc, w, h, false);
            eprintln!("genau: render() {:?}", img.get(x, y));
        }
        let esc: usize = (1..=400u64)
            .into_par_iter()
            .map(|s| usize::from(matches!(truth_noisy(&loc, x as f64, y as f64, w, h, s, 53), Some(Outcome::Escaped(_)))))
            .sum();
        eprintln!("Wahrheit mit Rauschen 2^-53: {esc} von 400 Läufen entkommen");
        let cancel = AtomicBool::new(false);
        for e in [15, 13, 11, 9] {
            let mut n_esc = 0;
            for k in 0..8 {
                let a = k as f64 * std::f64::consts::FRAC_PI_4;
                let r = 10f64.powi(-e);
                let mut l2 = loc.clone();
                l2.pan_pixels(r * a.cos(), r * a.sin(), h);
                let plan = paramap::deep_capability(&l2).unwrap();
                let work = paramap::work_location(&plan, &l2, w, h);
                let rf = reference::auto_reference(&FrameSpec::new(&work, w, h), &AutoOptions::default(), &cancel, &no_progress).unwrap();
                let ctx = DeepContext::with_options(&FrameSpec::new(&l2, w, h), &rf, DeepOptions { work: Some(&work), ..Default::default() });
                let p = ctx.pixel(x, y, &cancel);
                n_esc += usize::from(p.flags & flags::ESCAPED != 0);
            }
            eprintln!("Deep-Weg, Verschiebung 1e-{e} px: {n_esc} von 8 entkommen");
        }
    });
}

/// Orte für die App-Skripte (`fz-app/scripts/p4-tiefzoom-julia.json`) als JSON: Julia z² + c beim
/// Fall des Nutzers (c ≈ 0,0642 + 0,2550i) bei 10¹⁴, 10⁵⁰, 10³⁰⁰ (Mitte auf J) und der K5-Ort 1e97
/// als Kehrwert-Mandelbrot (p = 1/c) und als Lambda (c = 1 − √(1 − 4μ)).
#[test]
#[ignore]
fn print_app_spots() {
    let h = 720u32;
    let user = (0.0642142269, 0.2550177642);
    for d in [14.4232, 50.0, 300.0] {
        let zoom_log2 = d / std::f64::consts::LOG10_2;
        let mut loc = julia_loc(FormulaId::Mandelbrot, user, zoom_log2, if d < 20.0 { 3000 } else { 6000 });
        let bits = fz_core::location::bits_for_zoom(zoom_log2, 4320) + 64;
        let (zr, zi) = julia_point_quadratic(user, bits, bits as usize + 200, 4711);
        loc.center_re = zr;
        loc.center_im = zi;
        loc.frac_bits = bits;
        println!("{}", serde_json::to_string(&loc.to_dto()).unwrap());
    }
    let text = include_str!("../../../prototypes/k5-bla/coords/m1e97.txt");
    let coord = |k: &str| text.lines().find_map(|l| l.trim().strip_prefix(&format!("{k}=")).map(str::to_string)).unwrap();
    let m = Location::from_decimal(FormulaId::Mandelbrot, &coord("re"), &coord("im"), 97.0 / std::f64::consts::LOG10_2).unwrap();
    let bits = m.frac_bits + 64;
    let sh = (bits - m.frac_bits) as usize;
    let (cr, ci) = (&m.center_re << sh, &m.center_im << sh);
    let (fr, fi) = m.center_f64();
    // Kehrwert
    let n = &cr * &cr + &ci * &ci;
    let s2 = 2 * bits as usize;
    let mut inv = Location::default_for(FormulaId::InverseMandelbrot);
    inv.center_re = (&cr << s2) / &n;
    inv.center_im = -((&ci << s2) / &n);
    inv.frac_bits = bits;
    inv.zoom_log2 = m.zoom_log2 + (fr * fr + fi * fi).log2();
    inv.rotation_deg = (-180.0 - 2.0 * fi.atan2(fr).to_degrees()).rem_euclid(360.0);
    inv.max_iter = 1_000_000;
    let _ = h;
    println!("{}", serde_json::to_string(&inv.to_dto()).unwrap());
    // Lambda: c = 1 − √(1 − 4μ)
    let one = IBig::ONE << bits as usize;
    let isqrt = |v: &IBig| -> IBig {
        let a: UBig = v.clone().into_parts().1;
        IBig::from((a << bits as usize).sqrt())
    };
    let (wr, wi) = (&one - (&cr << 2usize), -(&ci << 2usize));
    let r = isqrt(&((&wr * &wr + &wi * &wi) >> bits as usize));
    let a = isqrt(&((&r + &wr) >> 1usize).max(IBig::ZERO));
    let mut b = isqrt(&((&r - &wr) >> 1usize).max(IBig::ZERO));
    if wi < IBig::ZERO {
        b = -b;
    }
    let mut lam = Location::default_for(FormulaId::Lambda);
    lam.center_re = &one - a;
    lam.center_im = -b;
    lam.frac_bits = bits;
    let (lr, li) = lam.center_f64();
    lam.zoom_log2 = m.zoom_log2 + (0.5 * (1.0 - lr)).hypot(-0.5 * li).log2();
    lam.rotation_deg = (-(-li).atan2(1.0 - lr).to_degrees()).rem_euclid(360.0);
    lam.max_iter = 1_000_000;
    println!("{}", serde_json::to_string(&lam.to_dto()).unwrap());
    println!("{}", serde_json::to_string(&m.to_dto()).unwrap());
    // Julia zu c = Pixel neben dem Minibrot (1280×720, x = 0,58·W): nahe 0 bei 10^48,5, einmal mit c
    // hochgenau, einmal mit c als f64
    let mut m2 = m.clone();
    m2.ensure_precision(720);
    let (pr, pi) = m2.pixel_point(0.58 * 1280.0, 360.0, 1280, 720);
    let mut j = julia_loc(FormulaId::Mandelbrot, (0.0, 0.0), 48.5 / std::f64::consts::LOG10_2, 100_000);
    j.set_julia_hp(pr, pi, m2.frac_bits);
    println!("{}", serde_json::to_string(&j.to_dto()).unwrap());
    let mut jf = j.clone();
    jf.julia_hp = None;
    println!("{}", serde_json::to_string(&jf.to_dto()).unwrap());
}

/// Validierung eines beliebigen Orts aus einer JSON-Datei (`FZ_DTO`, LocationDto) mit `FZ_SIZE`
/// (Standard 32x18) gegen die Wahrheit.
#[test]
#[ignore]
fn validate_dto() {
    let Ok(path) = std::env::var("FZ_DTO") else { return };
    let dto: fz_core::LocationDto = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let loc = Location::from_dto(&dto).unwrap();
    let (w, h) = std::env::var("FZ_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
        .unwrap_or((32u32, 18u32));
    pool().install(|| {
        let real = run_all(&[loc], w, h);
        assert_eq!(real, 0);
    });
}

/// Diagnose Detektor bei Lambda-Julia 10³⁰⁰.
#[test]
#[ignore]
fn debug_lambda_julia_detector() {
    pool().install(|| {
        let (w, h) = (32u32, 18u32);
        let lj = julia_loc(FormulaId::Lambda, FormulaId::Lambda.info().default_julia, -0.3, 2000);
        let loc = autozoom(lj, &[zoom_for(300.0, h)], 6.0).pop().unwrap();
        let cancel = AtomicBool::new(false);
        let plan = paramap::deep_capability(&loc).unwrap();
        let work = paramap::work_location(&plan, &loc, w, h);
        let r = reference::auto_reference(&FrameSpec::new(&work, w, h), &AutoOptions::default(), &cancel, &no_progress).unwrap();
        eprintln!("Arbeitsort Zoom {:.1}, Abstand 2^{:.1}; Referenz {} Werte, kritisch {} Werte", work.zoom_log2, work.spacing(h).log2_abs(), r.orbit.z.len(), r.julia.as_ref().unwrap().critical.z.len());
        let frame = FrameSpec::new(&loc, w, h);
        for bla in [false, true] {
            let t: Vec<Option<fz_core::BlaTable>> = r.set().tracks.iter().map(|t| if bla { bla::build(&t.orbit, fz_core::Fexp::ZERO, &BlaOptions::CPU_F64) } else { None }).collect();
            let ctx = DeepContext::with_options(&frame, &r, DeepOptions { work: Some(&work), bla: t.iter().map(|t| t.as_ref()).collect(), detect: true, ..Default::default() });
            for (x, y) in [(0u32, 0u32), (16, 9)] {
                eprintln!("BLA {bla}: ({x},{y}) {:?}", ctx.pixel_checked(x, y, &cancel));
            }
        }
    });
}

/// Gegenprobe mit der unabhängigen Grundwahrheit von P4-A (`examples/deepcheck.rs`,
/// `DeepFamilyTruth::julia`, `validate_with`) und diesem Deep-Weg als Renderer: E2-Orte
/// (c = i, c = −1) bei 10⁻³⁰ und 10⁻³⁰⁰.
#[path = "../examples/deepcheck.rs"]
#[allow(unused_imports)]
mod deepcheck;

fn render_for_deepcheck(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    let (img, _, mode) = render(loc, w, h, false);
    (img, mode, 0)
}

#[test]
fn julia_crosscheck_with_deepcheck_truth() {
    pool().install(|| {
        let (w, h) = (16u32, 9u32);
        let mut real = 0;
        for (c, it, d) in [((0.0, 1.0), 2000u64, 30.0), ((-1.0, 0.0), 4000, 30.0), ((0.0, 1.0), 4000, 300.0)] {
            let loc = e2_loc(c, d, it, h);
            let rep = deepcheck::validate_with(&loc, w, h, "E2", render_for_deepcheck);
            eprintln!("{}", deepcheck::table_row(loc.formula, &rep));
            real += rep.real_errors;
        }
        assert_eq!(real, 0, "echte Fehler gegen die Wahrheit aus deepcheck");
    });
}
