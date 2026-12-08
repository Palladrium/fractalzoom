//! P4-C2 (WP4b K7): Deep-Weg der transzendenten Formeln gegen eine Festkomma-Grundwahrheit.
//!
//! Grundwahrheit: direkte Iteration jedes Pixels im Festkomma (`fz_num::Elem`/`CFixed` über die
//! Schritte aus `hp_trans`, ohne Delta-Formeln, Rebasing oder Hilfswerte) mit
//! `log2(1/s) + 128` Bit; Überlauf (`sinh 50`) über floatexp. Bewertung wie
//! `docs/messungen/p4-tiefzoom.md` §1/§5: abweichende Pixel sind „präzisionschaotisch“ (Wahrheit
//! ändert sich mit +128 Bit), „unbestimmt“ (Wahrheit ändert sich auf einem Kreis von 10⁻¹², 10⁻¹⁰
//! bzw. 10⁻⁸ Pixel oder reproduziert dort das Ergebnis), „markiert“ (Detektor Σ > 10⁻³ Pixel) oder
//! **echte Fehler**.
//!
//! Orte: Auto-Zoom (×2^8 je Stufe auf das entkommene Pixel mit dem größten n, Iterationen wachsen
//! mit) ab einem Startort je Formel und Modus. `FZ_K7_REPORT=1` druckt die Tabellenzeilen.
//! Schnelle Tests bis 10⁻³⁰ (< 2 min), Gesamtlauf bis 10⁻³⁰⁰ als `#[ignore]`.

#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::type_complexity)]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use dashu_int::IBig;
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::hp::RefPoint;
use fz_core::hp_trans;
use fz_core::hpstep::compute_set;
use fz_core::location::bits_for_zoom;
use fz_core::render::{TransContext, TransOptions, trans_tile};
use fz_core::types::flags;
use fz_core::{FormulaId, Location, RawPixel};
use fz_num::floatexp::Real;
use fz_num::{CFixed, Cx, Elem};

const W: u32 = 32;
const H: u32 = 18;

/// Ergebnis eines Pixels (Art, n, Wurzel)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Res {
    Esc(u64),
    In,
    Conv(u64, u32),
    /// Wahrheit nicht bestimmbar (Überlauf ohne Entscheidung)
    Undet,
}

fn res_of(p: &RawPixel) -> Res {
    if p.flags & flags::CONVERGED != 0 {
        Res::Conv(p.n as u64, flags::root_index(p.flags))
    } else if p.flags & flags::ESCAPED != 0 {
        Res::Esc(p.n as u64)
    } else {
        Res::In
    }
}

fn n_of(r: Res, max: u64) -> u64 {
    match r {
        Res::Esc(n) | Res::Conv(n, _) => n,
        _ => max + 1,
    }
}

/// Ort mit `extra` zusätzlichen Nachkommabits.
fn with_bits(loc: &Location, bits: u32) -> Location {
    let mut l = loc.clone();
    if bits > l.frac_bits {
        let sh = (bits - l.frac_bits) as usize;
        l.center_re = &l.center_re << sh;
        l.center_im = &l.center_im << sh;
        l.frac_bits = bits;
    }
    l
}

fn cfx(re: &IBig, im: &IBig, from: u32, frac: usize) -> CFixed {
    let p = RefPoint { re: re.clone(), im: im.clone(), frac_bits: from };
    let (a, b) = p.to_fixed(frac);
    CFixed::new(a, b)
}

/// Grundwahrheit für den Punkt unter Pixelkoordinate `(x, y)` (Bruchteile erlaubt).
fn truth(loc: &Location, x: f64, y: f64, extra: u32) -> Res {
    let f = loc.formula;
    let bits = bits_for_zoom(loc.zoom_log2, H) + 64 + extra;
    let l = with_bits(loc, bits);
    let (pr, pi) = l.pixel_point(x, y, W, H);
    let frac = fz_num::fixed::limbs_for_bits(bits);
    let mut e = Elem::new(frac);
    let p = cfx(&pr, &pi, bits, frac);
    let info = f.info();
    let julia = info.pixel_is_z0 || (info.julia_capable && loc.julia.is_some());
    let max = loc.max_iter;
    // Startwert, Parameter
    let jc = || {
        let (re, im) = loc.julia_fixed(bits).unwrap_or_else(|| {
            let (a, b) = info.default_julia;
            (fz_core::location::f64_scaled_to_fixed(a, 0, bits), fz_core::location::f64_scaled_to_fixed(b, 0, bits))
        });
        cfx(&re, &im, bits, frac)
    };
    let (z0, c) = match f {
        FormulaId::Tetration => {
            if p.is_zero() {
                return Res::In;
            }
            (CFixed::zero(frac), e.clog(&p).expect("Log c"))
        }
        FormulaId::NewtonSin | FormulaId::Collatz => (p.clone(), CFixed::zero(frac)),
        _ if julia => (p.clone(), jc()),
        _ => {
            let s = hp_trans::param_start(f, bits);
            (cfx(&s.re, &s.im, bits, frac), p.clone())
        }
    };
    let lam2 = {
        let (a, b) = c.to_f64();
        a * a + b * b
    };
    let map = hp_trans::map_for(f, &loc.params, Some(&c), frac).expect("K7");
    let ex = hp_trans::glynn_exponent(&loc.params);
    let mut aux = Vec::new();
    let mut z = z0;
    let mut zprev = (0.0f64, 0.0f64);
    let mut n = 0u64;
    let exit = |zz: (f64, f64), n: u64, step: f64| -> Option<Res> {
        let (a, b) = zz;
        let fin = a.is_finite() && b.is_finite();
        let nr = a * a + b * b;
        match f {
            FormulaId::Sine => (!(b.abs() <= 50.0)).then_some(Res::Esc(n)),
            FormulaId::Cosh => (!(a.abs() <= 50.0) || !fin).then_some(Res::Esc(n)),
            FormulaId::Exp => (!(a <= 50.0) || !fin).then_some(Res::Esc(n)),
            FormulaId::Tetration => {
                if n == 0 {
                    return None;
                }
                if !(nr <= 1e20 * lam2) {
                    return Some(Res::Esc(n - 1));
                }
                if n > max {
                    return Some(Res::In);
                }
                (!(a <= 50.0)).then_some(Res::Esc(n))
            }
            FormulaId::Glynn => (!(nr <= 1e6)).then_some(Res::Esc(n)),
            FormulaId::Collatz => (!(b.abs() <= 20.0) || !(nr <= 1e8) || !fin).then_some(Res::Esc(n)),
            FormulaId::NewtonSin => {
                if n == 0 {
                    return None;
                }
                if step < 1e-9 {
                    let k = ((a / std::f64::consts::PI).round() as i64).rem_euclid(8) as u32;
                    return Some(Res::Conv(n, k));
                }
                (!fin || nr > 1e20).then_some(Res::Esc(n))
            }
            _ => unreachable!(),
        }
    };
    let maxn = max + u64::from(f == FormulaId::Tetration);
    loop {
        let zz = z.to_f64();
        let step = if n > 0 { (zz.0 - zprev.0).hypot(zz.1 - zprev.1) } else { f64::INFINITY };
        if let Some(r) = exit(zz, n, step) {
            return r;
        }
        if n >= maxn {
            return Res::In;
        }
        zprev = zz;
        aux.clear();
        match map.step(&mut e, &z, &mut aux) {
            Some(nx) => {
                z = nx;
                n += 1;
            }
            None => {
                // Überlauf bzw. Spurende: nächster Wert in floatexp, nur zur Fluchtentscheidung
                let zf = Cx::new(z.re.to_floatexp(), z.im.to_floatexp());
                let cf = Cx::new(c.re.to_floatexp(), c.im.to_floatexp());
                let nx = hp_trans::direct_fe(f, zf, cf, ex);
                let v = (nx.re.to_f64(), nx.im.to_f64());
                let step = (v.0 - zz.0).hypot(v.1 - zz.1);
                return exit(v, n + 1, step).unwrap_or(Res::Undet);
            }
        }
    }
}

/// Prüfling: Referenzsatz an der Bildmitte, K7-Pixelschleife.
struct Run {
    loc: Location,
    fast: Vec<RawPixel>,
    checked: Vec<(RawPixel, f64)>,
    label: &'static str,
    ref_len: usize,
    ref_s: f64,
    render_s: f64,
}

fn render(loc: &Location, detect: bool) -> Run {
    let cancel = AtomicBool::new(false);
    let bits = bits_for_zoom(loc.zoom_log2, H) + 40;
    let center = RefPoint::center_of(loc).with_frac_bits(bits.max(loc.frac_bits));
    let req = hp_trans::trans_request(loc, &center, bits).expect("K7-Anfrage");
    let t0 = Instant::now();
    let set = Arc::new(compute_set(&req, &cancel, &no_progress).expect("Referenzsatz"));
    let ref_s = t0.elapsed().as_secs_f64();
    let ref_len = set.tracks[0].z.len();
    let frame = FrameSpec { location: loc, width: W, height: H, want_de: false };
    let ctx = TransContext::new(&frame, set.clone(), TransOptions::default());
    let t1 = Instant::now();
    let (img, _) = trans_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    let render_s = t1.elapsed().as_secs_f64();
    let checked = if detect {
        let cd = TransContext::new(&frame, set, TransOptions { detect: true, force_floatexp: true });
        use rayon::prelude::*;
        (0..W * H).into_par_iter().map(|i| cd.pixel_checked(i % W, i / W)).collect()
    } else {
        Vec::new()
    };
    Run { loc: loc.clone(), fast: img.pixels, checked, label: ctx.number_label(), ref_len, ref_s, render_s }
}

/// Auto-Zoom: je Stufe ×2^8 auf das entkommene (bzw. konvergierte) Pixel mit dem größten n.
fn auto_zoom(start: Location, targets10: &[f64]) -> Vec<Location> {
    // Exponential, Potenzturm: nicht in Richtung (fast) parabolischer Ränder zoomen (n wächst dort
    // ohne Grenze, die Orte werden einfarbig): Pixel mit n < max/2, Iterationen höchstens 8.000
    let expish = matches!(start.formula, FormulaId::Exp | FormulaId::Tetration);
    let mut loc = start;
    let mut out = Vec::new();
    let mut ti = 0;
    let mut guard = 0;
    while ti < targets10.len() && guard < 200 {
        guard += 1;
        let r = render(&loc, false);
        let max = loc.max_iter;
        let mut best: Option<(u64, f64, u32)> = None;
        let mut any: Option<(u64, f64, u32)> = None;
        let mut interior = 0;
        for (i, p) in r.fast.iter().enumerate() {
            let res = res_of(p);
            let (n, ok) = match res {
                Res::Esc(n) | Res::Conv(n, _) => (n, n < max / if expish { 2 } else { 1 }),
                _ => {
                    interior += 1;
                    (0, false)
                }
            };
            if !ok {
                continue;
            }
            let (x0, y0) = ((i as u32 % W) as f64 + 0.5 - W as f64 / 2.0, (i as u32 / W) as f64 + 0.5 - H as f64 / 2.0);
            if any.is_none_or(|b| n > b.0 || (n == b.0 && x0.hypot(y0) < b.1)) {
                any = Some((n, x0.hypot(y0), i as u32));
            }
            // bevorzugt Randpixel (ein Nachbar mit anderem Ergebnis): sonst führt der Zoom in glatte Bereiche
            let (px, py) = (i as u32 % W, i as u32 / W);
            let nb = [(px.wrapping_sub(1), py), (px + 1, py), (px, py.wrapping_sub(1)), (px, py + 1)];
            if !nb.iter().any(|&(a, b)| a < W && b < H && res_of(&r.fast[(b * W + a) as usize]) != res) {
                continue;
            }
            let (x, y) = ((i as u32 % W) as f64 + 0.5 - W as f64 / 2.0, (i as u32 / W) as f64 + 0.5 - H as f64 / 2.0);
            let dist = x.hypot(y);
            if best.is_none_or(|b| n > b.0 || (n == b.0 && dist < b.1)) {
                best = Some((n, dist, i as u32));
            }
        }
        let Some((n, _, i)) = best.or(any) else {
            eprintln!("[auto] {:?}: kein entkommenes Pixel bei 2^{:.1} (innen {interior})", loc.formula, loc.zoom_log2);
            break;
        };
        if n * 2 > max || interior * 2 > r.fast.len() {
            loc.max_iter = (max * 2).min(if expish { 8_000 } else { 64_000 });
        }
        let zoom10 = loc.zoom_log2 * std::f64::consts::LOG10_2;
        if zoom10 >= targets10[ti] {
            out.push(loc.clone());
            ti += 1;
            continue;
        }
        loc.center_on_pixel((i % W) as f64 + 0.5, (i / W) as f64 + 0.5, W, H);
        let step = (targets10[ti] / std::f64::consts::LOG10_2 - loc.zoom_log2).clamp(0.5, 8.0);
        loc.zoom_at(W as f64 / 2.0, H as f64 / 2.0, step.exp2(), W, H);
    }
    out
}

#[derive(Default, Debug)]
struct Report {
    exact: usize,
    near: usize,
    dev: usize,
    chaotic: usize,
    undet: [usize; 3],
    marked: usize,
    real: usize,
    interior: usize,
    nmin: u64,
    nmax: u64,
    nsum: f64,
    sigma_max: f64,
    fast_vs_checked: usize,
    worst: Vec<String>,
}

fn evaluate(run: &Run) -> Report {
    use rayon::prelude::*;
    let loc = &run.loc;
    let max = loc.max_iter;
    let results: Vec<(Res, Res, Option<(RawPixel, f64)>, Option<&'static str>)> = (0..W * H)
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % W) as f64, (i / W) as f64);
            let t = truth(loc, x, y, 0);
            let got = res_of(&run.fast[i as usize]);
            let ch = run.checked.get(i as usize).copied();
            if t == got {
                return (t, got, ch, None);
            }
            // präzisionschaotisch?
            let t2 = truth(loc, x, y, 128);
            if t2 != t || t == Res::Undet {
                return (t, got, ch, Some("chaotic"));
            }
            for (k, r) in [1e-12f64, 1e-10, 1e-8].iter().enumerate() {
                for j in 0..8 {
                    let a = j as f64 * std::f64::consts::FRAC_PI_4 + 0.3;
                    let tc = truth(loc, x + r * a.cos(), y + r * a.sin(), 0);
                    if tc != t || tc == got {
                        return (t, got, ch, Some(["r12", "r10", "r8"][k]));
                    }
                }
            }
            (t, got, ch, Some("real"))
        })
        .collect();
    let mut rep = Report { nmin: u64::MAX, ..Default::default() };
    let mut cnt = 0usize;
    for (i, (t, got, ch, why)) in results.iter().enumerate() {
        let nt = n_of(*t, max);
        if matches!(t, Res::In) {
            rep.interior += 1;
        } else {
            rep.nmin = rep.nmin.min(nt);
            rep.nmax = rep.nmax.max(nt);
            rep.nsum += nt as f64;
            cnt += 1;
        }
        let marked = ch.is_some_and(|c| c.0.flags & flags::APPROX != 0);
        if let Some((cp, sg)) = ch {
            if res_of(cp) != *got {
                rep.fast_vs_checked += 1;
            }
            if !marked && sg.is_finite() && matches!(got, Res::Esc(_) | Res::Conv(..)) {
                rep.sigma_max = rep.sigma_max.max(*sg);
            }
        }
        match why {
            None => rep.exact += 1,
            Some(w) => {
                rep.dev += 1;
                if (n_of(*t, max) as i64 - n_of(*got, max) as i64).abs() <= 1 && std::mem::discriminant(t) == std::mem::discriminant(got) {
                    rep.near += 1;
                }
                match *w {
                    "chaotic" => rep.chaotic += 1,
                    "r12" => rep.undet[0] += 1,
                    "r10" => rep.undet[1] += 1,
                    "r8" => rep.undet[2] += 1,
                    _ => {
                        if marked {
                            rep.marked += 1;
                        } else {
                            rep.real += 1;
                            if rep.worst.len() < 4 {
                                rep.worst.push(format!("px {} {}: Wahrheit {t:?}, Deep {got:?}", i as u32 % W, i as u32 / W));
                            }
                        }
                    }
                }
            }
        }
    }
    if cnt == 0 {
        rep.nmin = 0;
    } else {
        rep.nsum /= cnt as f64;
    }
    rep
}

fn line(name: &str, mode: &str, run: &Run, r: &Report) -> String {
    format!(
        "| {name} | {mode} | 1e{:.0} | {} | {} | {}/{:.0}/{} | {} | {} | {} | {} | {} | {}/{}/{} | {} | **{}** | {:.1e} | {} | {:.2} s / {:.2} s |",
        run.loc.zoom_log2 * std::f64::consts::LOG10_2,
        run.loc.max_iter,
        run.label,
        r.nmin,
        r.nsum,
        r.nmax,
        r.interior,
        r.exact,
        r.near,
        r.dev,
        r.chaotic,
        r.undet[0],
        r.undet[1],
        r.undet[2],
        r.marked,
        r.real,
        r.sigma_max,
        run.ref_len,
        run.ref_s,
        run.render_s
    )
}

fn pool() -> rayon::ThreadPool {
    let n = std::env::var("FZ_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap()
}

/// Startorte je Formel und Modus.
fn start(name: &str) -> (Location, &'static str) {
    let l = |f: FormulaId, re: &str, im: &str, z: f64, it: u64| {
        let mut l = Location::from_decimal(f, re, im, z).unwrap();
        l.max_iter = it;
        l
    };
    match name {
        // E5-Ort (P2): Auto-Zoom-Ort der Sinus-Parameterebene
        "sine" => (l(FormulaId::Sine, "1.352024301796", "-0.596966975851", 8.0, 1000), "Parameter"),
        "sine_j" => {
            let mut x = l(FormulaId::Sine, "0", "0", -1.0, 500);
            x.julia = Some((1.0, 0.2));
            (x, "Julia c = 1 + 0,2i")
        }
        "cosh" => (l(FormulaId::Cosh, "0", "0", -1.5, 500), "Parameter"),
        "cosh_j" => {
            let mut x = l(FormulaId::Cosh, "0", "0", -1.0, 500);
            x.julia = Some((0.0, 0.8));
            (x, "Julia c = 0,8i")
        }
        "exp" => (l(FormulaId::Exp, "1.5", "0", 0.5, 500), "Parameter"),
        "exp_j" => {
            // „Exponential-Haare“ (Community-Ort): c > 1/e, die Julia-Menge ist die ganze Ebene
            let mut x = l(FormulaId::Exp, "2.9682", "-1.5122", 2.3, 727);
            x.julia = Some((0.9951, 0.0039));
            (x, "Julia c = 0,9951 + 0,0039i")
        }
        // „Potenzturm-Spirale“ (Community-Ort, docs/orte/orte-community.json)
        "tetration" => (l(FormulaId::Tetration, "-0.188", "0.235", 8.5, 1397), "Parameter"),
        "glynn" => (l(FormulaId::Glynn, "0", "0", 0.8, 1000), "Pixelebene e = 1,5"),
        "glynn23" => {
            let mut x = l(FormulaId::Glynn, "0", "0", 0.8, 1000);
            x.params[0] = 2.3;
            x.julia = Some((0.3, 0.55));
            (x, "Pixelebene e = 2,3, c = 0,3 + 0,55i")
        }
        "newton_sin" => (l(FormulaId::NewtonSin, "0", "0", -1.0, 100), "Pixelebene"),
        "collatz" => (l(FormulaId::Collatz, "0", "0", 1.0, 300), "Pixelebene"),
        _ => unreachable!(),
    }
}

fn run_set(names: &[&str], targets10: &[f64], detect: bool) -> usize {
    let report = std::env::var("FZ_K7_REPORT").is_ok();
    pool().install(|| {
        let mut real = 0;
        let only = std::env::var("FZ_K7_ONLY").ok();
        for name in names.iter().copied().filter(|n| only.as_deref().is_none_or(|o| o.split(',').any(|x| x == *n))) {
            let (s, mode) = start(name);
            let f = s.formula;
            let locs = auto_zoom(s, targets10);
            assert!(!locs.is_empty(), "{name}: kein Ort gefunden");
            for loc in locs {
                let run = render(&loc, detect);
                let r = evaluate(&run);
                if report {
                    eprintln!("{}", line(&f.key(), mode, &run, &r));
                    for w in &r.worst {
                        eprintln!("    {w}");
                    }
                    if r.fast_vs_checked > 0 {
                        eprintln!("    f64-Weg ≠ floatexp-Weg: {} Pixel", r.fast_vs_checked);
                    }
                }
                real += r.real;
            }
        }
        real
    })
}

#[test]
fn k7_shallow_matches_truth() {
    // flache Ansichten (1e4) aller Formeln: Deep-Weg = Wahrheit bis auf erklärte Pixel
    let names = ["sine", "sine_j", "cosh", "cosh_j", "exp", "exp_j", "tetration", "glynn", "glynn23", "newton_sin", "collatz"];
    assert_eq!(run_set(&names, &[4.0], true), 0);
}

#[test]
fn k7_param_1e30() {
    assert_eq!(run_set(&["sine", "cosh", "exp", "tetration"], &[30.0], true), 0);
}

#[test]
fn k7_julia_1e30() {
    assert_eq!(run_set(&["sine_j", "cosh_j", "exp_j", "glynn", "glynn23", "newton_sin", "collatz"], &[30.0], true), 0);
}

#[test]
#[ignore]
fn k7_all_deep() {
    let names = ["sine", "sine_j", "cosh", "cosh_j", "exp", "exp_j", "tetration", "glynn", "glynn23", "newton_sin", "collatz"];
    let r = run_set(&names, &[30.0, 100.0, 300.0], true);
    assert_eq!(r, 0);
}

/// Orte für die App-Prüfung (UI-Skript): Auto-Zoom je Formel bis 10³⁰⁰, ohne Wahrheit.
/// `FZ_K7_LOCS=<datei>` schreibt je Ort eine Zeile `{"name", "zoom10", "dto"}` (JSON).
#[test]
#[ignore]
fn k7_export_locations() {
    let Ok(path) = std::env::var("FZ_K7_LOCS") else { return };
    let names = ["sine", "sine_j", "cosh", "cosh_j", "exp", "exp_j", "tetration", "glynn", "glynn23", "newton_sin", "collatz"];
    let zooms: Vec<f64> = std::env::var("FZ_K7_ZOOMS")
        .ok()
        .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![30.0, 100.0]);
    let only = std::env::var("FZ_K7_ONLY").ok();
    pool().install(|| {
        for name in names.iter().filter(|n| only.as_deref().is_none_or(|o| o.split(',').any(|x| x == **n))) {
            let (s, _) = start(name);
            for loc in auto_zoom(s, &zooms) {
                use std::io::Write as _;
                let z10 = (loc.zoom_log2 * std::f64::consts::LOG10_2).round();
                let line = serde_json::json!({ "name": name, "zoom10": z10, "dto": loc.to_dto() });
                let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
                writeln!(f, "{line}").unwrap();
            }
        }
    });
}
