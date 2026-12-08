//! P5-1 Kernsuche per Perturbation: Vergleich mit dem Hochpräzisions-Newton (V1) und Messungen.
//!
//! Die schnellen Tests laufen immer; die Messungen sind `#[ignore]`:
//! `cargo test -p fz-core --release --test nucleus_pert -- --ignored --nocapture --test-threads 1 <Name>`
//! (`FZ_PLACES=p998,p20353` wählt Orte, `FZ_OLD=0` lässt den alten Weg aus).

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fz_core::formula::FormulaId;
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::location::{Location, bits_for_zoom};
use fz_core::nucleus::{self, NewtonOptions, RefineOptions};
use fz_core::nucleus_pert::{self as np, PertNewtonOptions, PertRef};
use fz_core::reference::{self, OrbitOptions, PeriodStop};
use fz_core::{Fexp, RefPoint};
use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

fn orte() -> Vec<serde_json::Value> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fz-app/data/orte.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn zoom_log2_of(z: &str) -> f64 {
    let (m, e) = z.split_once('e').unwrap_or((z, "0"));
    m.parse::<f64>().unwrap().log2() + e.parse::<f64>().unwrap() * std::f64::consts::LOG2_10
}

fn k5(file: &str, key: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../prototypes/k5-bla/coords").join(file);
    let text = std::fs::read_to_string(&p).unwrap();
    text.lines().find_map(|l| l.trim().strip_prefix(&format!("{key}=")).map(str::to_string)).unwrap()
}

fn place(name: &str) -> Option<Location> {
    let o = orte().into_iter().find(|o| o["name"] == name)?;
    let mut loc = Location::from_decimal(
        FormulaId::Mandelbrot,
        o["re"].as_str()?,
        o["im"].as_str()?,
        zoom_log2_of(o["zoom"].as_str()?),
    )
    .ok()?;
    loc.max_iter = o["max_iter"].as_u64()?;
    Some(loc)
}

/// Ergebnis der neuen Kernsuche (wie `fz-engine/src/navigate.rs`, ohne Ereignisse).
struct NewResult {
    point: RefPoint,
    period: u32,
    size_log2: f64,
    atom_log2: Option<f64>,
    t_ref: f64,
    t_bla: f64,
    t_pert: f64,
    t_hp: f64,
    pert_steps: u32,
    evals: u32,
    eval_s: Vec<f64>,
    pert_err_log2: f64,
    pert_size_log2: f64,
    last_step_log2: f64,
    jumps: u64,
    single: u64,
    trace: Vec<nucleus::RefineTrace>,
}

/// Ansicht → Ball-Periode der Mitte (0,5 × halbe Diagonale) → Perturbation → Hochpräzision.
fn new_method(loc: &Location, w: u32, h: u32) -> NewResult {
    let f = loc.formula;
    let cancel = AtomicBool::new(false);
    let frame = FrameSpec::new(loc, w, h);
    let hd = frame.half_diagonal();
    let bits = bits_for_zoom(loc.zoom_log2, h) + 40;
    let center = RefPoint::center_of(loc).with_frac_bits(bits);
    let max_iter = loc.max_iter.saturating_mul(4).clamp(10_000, 20_000_000);
    let t0 = Instant::now();
    let o = OrbitOptions { stop: PeriodStop::Ball { radius: Fexp::new(hd.m * 0.5, hd.e) }, ..OrbitOptions::new(max_iter) };
    let r = reference::compute(f, &center, loc, &o, &cancel, &no_progress).unwrap();
    let p = r.ball_period.expect("Ball-Periode");
    let t_ref = t0.elapsed().as_secs_f64();
    let t1 = Instant::now();
    let pref = PertRef::new(r, Some(Fexp::new(hd.m * 4.0, hd.e))).unwrap();
    let t_bla = t1.elapsed().as_secs_f64();
    let t2 = Instant::now();
    let pn = pref
        .newton(Cx::zero(), p, &PertNewtonOptions { max_dist_log2: Some(hd.log2_abs() + 1.0), ..Default::default() }, &cancel, &|_| {})
        .expect("Newton per Perturbation");
    let t_pert = t2.elapsed().as_secs_f64();
    // Ball-Test eines Ring-Punkts (ohne BLA): Kosten der Ring-Suche je Punkt
    let tb = Instant::now();
    let ring = Cx::new(FloatExp::from_mant_exp(hd.m * 0.25, hd.e as i64), FloatExp::zero());
    let rp = pref.ball_period(ring, Fexp::new(hd.m * 0.15, hd.e), max_iter, &cancel).unwrap();
    eprintln!("    Ring-Punkt: Ball-Periode {rp:?} in {:.3} s", tb.elapsed().as_secs_f64());
    let t3 = Instant::now();
    let fbits = bits.max(nucleus::bits_for_size(pn.size_log2));
    let c0 = np::offset_point(pref.point(), pn.offset, fbits);
    let opts = RefineOptions { size_log2_hint: Some(pn.size_log2), max_dist_log2: Some(hd.log2_abs() + 1.0), ..Default::default() };
    let rf = nucleus::refine_from(f, &c0, p, loc, None, &opts, &cancel, &|_| {}).expect("Hochpräzision");
    let t_hp = t3.elapsed().as_secs_f64();
    NewResult {
        point: rf.nucleus.point.clone(),
        period: p,
        size_log2: rf.details.size.log2_abs(),
        atom_log2: rf.details.atom_size.map(|a| a.log2_abs()),
        t_ref,
        t_bla,
        t_pert,
        t_hp,
        pert_steps: pn.steps,
        evals: rf.nucleus.steps,
        eval_s: rf.eval_seconds.clone(),
        pert_err_log2: pn.err_log2,
        pert_size_log2: pn.size_log2,
        last_step_log2: rf.last_step_log2,
        jumps: pn.bla_jumps,
        single: pn.pert_steps,
        trace: rf.trace.clone(),
    }
}

/// Alter Weg (V1): Newton in voller Präzision mit `refine_for_zoom`, dann `nucleus_details`.
fn old_method(loc: &Location, h: u32, p: u32) -> (RefPoint, f64, Option<f64>, u32, f64) {
    let cancel = AtomicBool::new(false);
    let bits = bits_for_zoom(loc.zoom_log2, h) + 40;
    let center = RefPoint::center_of(loc).with_frac_bits(bits);
    let t = Instant::now();
    let opts = NewtonOptions { max_steps: 64, budget_seconds: f64::INFINITY, refine_for_zoom: true };
    let n = nucleus::newton_nucleus(loc.formula, &center, p, &opts, &cancel, &no_progress).expect("V1-Newton");
    let d = nucleus::nucleus_details(loc.formula, &n.point, p, &cancel).unwrap().unwrap();
    (n.point, d.size.log2_abs(), d.atom_size.map(|a| a.log2_abs()), n.steps, t.elapsed().as_secs_f64())
}

fn dist_log2(a: &RefPoint, b: &RefPoint) -> f64 {
    np::point_diff(a, b).abs().log2_abs()
}

/// K5 m4e40: Kern der Periode 5060, Start 1e-43 daneben (wie `nucleus::tests`), Größe 1,1e-41.
#[test]
fn pert_newton_finds_p5060_like_v1() {
    let start = Location::from_decimal(
        FormulaId::Mandelbrot,
        "-0.7436438870371507791773371276486512336560651286",
        "0.1318259042053297501988538661115980208529633538",
        140.0,
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let c = RefPoint::center_of(&start).with_frac_bits(256);
    let o = OrbitOptions { stop: PeriodStop::Ball { radius: Fexp::from_f64(1e-42) }, ..OrbitOptions::new(20_000) };
    let r = reference::compute(FormulaId::Mandelbrot, &c, &start, &o, &cancel, &no_progress).unwrap();
    assert_eq!(r.ball_period, Some(5060));
    // ohne und mit BLA
    for bla in [None, Some(Fexp::from_f64(1e-41))] {
        let pref = PertRef::new(r.clone(), bla).unwrap();
        // Ball-Periode per Perturbation (δc = 0 liest den gespeicherten Orbit)
        assert_eq!(pref.ball_period(Cx::zero(), Fexp::from_f64(1e-42), 20_000, &cancel).unwrap(), Some(5060));
        let pn = pref.newton(Cx::zero(), 5060, &PertNewtonOptions::default(), &cancel, &|_| {}).unwrap();
        assert!((pn.size_log2 - (1.1e-41f64).log2()).abs() < 0.2, "Größe {}", pn.size_log2);
        let c0 = np::offset_point(pref.point(), pn.offset, nucleus::bits_for_size(pn.size_log2));
        let rf = nucleus::refine_from(
            FormulaId::Mandelbrot,
            &c0,
            5060,
            &start,
            None,
            &RefineOptions { size_log2_hint: Some(pn.size_log2), ..Default::default() },
            &cancel,
            &|_| {},
        )
        .unwrap();
        assert_eq!(rf.nucleus.steps, 1, "eine Hochpräzisionsauswertung genügt");
        let old = nucleus::newton_nucleus(
            FormulaId::Mandelbrot,
            &c,
            5060,
            &NewtonOptions { refine_for_zoom: true, ..Default::default() },
            &cancel,
            &no_progress,
        )
        .unwrap();
        let s = rf.details.size.log2_abs();
        let off = dist_log2(&rf.nucleus.point, &old.point);
        assert!(off < s - 40.0, "Abstand zum V1-Kern 2^{off:.1}, Größe 2^{s:.1}");
        assert!((rf.details.size.to_f64() / old.size.to_f64() - 1.0).abs() < 1e-6);
        let det = nucleus::nucleus_details(FormulaId::Mandelbrot, &old.point, 5060, &cancel).unwrap().unwrap();
        assert_eq!(rf.details.atom_period, det.atom_period);
        assert!((rf.details.atom_size.unwrap().to_f64() / det.atom_size.unwrap().to_f64() - 1.0).abs() < 1e-6);
        assert!((rf.details.size_arg - det.size_arg).abs() < 1e-6);
        // Die letzte Auswertung ist eine taugliche Referenz am Ziel
        assert_eq!(rf.reference.ball_period, Some(5060));
        assert!(rf.reference.orbit.z.len() >= 5060);
    }
}

/// Multibrot 3: Kern der Periode 2 bei c = ±i (wie `nucleus::tests`), über beide Phasen.
#[test]
fn pert_newton_multibrot3() {
    let cancel = AtomicBool::new(false);
    let loc = Location::from_decimal(FormulaId::Multibrot3, "0.03", "0.97", 4.0).unwrap();
    let c = RefPoint::center_of(&loc).with_frac_bits(128);
    let o = OrbitOptions { stop: PeriodStop::Ball { radius: Fexp::from_f64(0.05) }, ..OrbitOptions::new(100) };
    let r = reference::compute(FormulaId::Multibrot3, &c, &loc, &o, &cancel, &no_progress).unwrap();
    assert_eq!(r.ball_period, Some(2));
    let pref = PertRef::new(r, None).unwrap();
    let pn = pref.newton(Cx::zero(), 2, &PertNewtonOptions::default(), &cancel, &|_| {}).unwrap();
    let c0 = np::offset_point(pref.point(), pn.offset, 256);
    let rf = nucleus::refine_from(FormulaId::Multibrot3, &c0, 2, &loc, None, &RefineOptions::default(), &cancel, &|_| {}).unwrap();
    let (re, im) = rf.nucleus.point.to_f64();
    assert!(re.abs() < 1e-30 && (im - 1.0).abs() < 1e-15, "{re} {im}");
    let (s2, _) = nucleus::minibrot_size(FormulaId::Multibrot3, &rf.nucleus.point, 2, &cancel).unwrap().unwrap();
    assert!((s2.to_f64() / rf.details.size.to_f64() - 1.0).abs() < 1e-9);
    // Perturbationsphase allein: auf f64-Genauigkeit am Kern
    let off = np::point_diff(&np::offset_point(pref.point(), pn.offset, 256), &rf.nucleus.point).abs().log2_abs();
    assert!(off < -45.0, "{off}");
}

/// Die parallele Ableitung über den gespeicherten Orbit stimmt mit der seriellen Rechnung überein.
#[test]
fn orbit_derivs_match_serial() {
    let cancel = AtomicBool::new(false);
    let loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.7436423016578859", "0.1318265198125947", 20.0).unwrap();
    let c = RefPoint::center_of(&loc).with_frac_bits(128);
    let n = nucleus::newton_nucleus(FormulaId::Mandelbrot, &c, 39, &NewtonOptions::default(), &cancel, &no_progress).unwrap();
    let o = OrbitOptions { stop: PeriodStop::None, max_len: 40, ..OrbitOptions::new(39) };
    let r = reference::compute(FormulaId::Mandelbrot, &n.point, &loc, &o, &cancel, &no_progress).unwrap();
    let dv = np::orbit_derivs(FormulaId::Mandelbrot, &r.orbit.z, 39).unwrap();
    let det = nucleus::nucleus_details(FormulaId::Mandelbrot, &n.point, 39, &cancel).unwrap().unwrap();
    let (sl, sa) = np::size_from(dv.dzp, dv.lambda, 2);
    assert!((sl - det.size.log2_abs()).abs() < 1e-9);
    assert!((sa - det.size_arg).abs() < 1e-9);
    assert_eq!(dv.atom.map(|a| a.0), det.atom_period);
    // seriell: D_{n+1} = 2 Z_n D_n + 1
    // und D2_{n+1} = 2 Z_n D2_n + 2 D_n²
    let mut d = Cx::<FloatExp>::zero();
    let mut d2 = Cx::<FloatExp>::zero();
    for z in &r.orbit.z[..39] {
        let zz = fz_core::hp::cx_fe(*z);
        d2 = zz.mul2() * d2 + (d * d).mul2();
        d = zz.mul2() * d + Cx::one();
    }
    assert!(((dv.dzp - d).abs() / d.abs()).to_f64() < 1e-12);
    assert!(((dv.d2zp - d2).abs() / d2.abs()).to_f64() < 1e-12, "{:?} {:?}", dv.d2zp, d2);
}

/// Vergleich alt/neu an Orten mit Perioden von 998 bis 7,8 Mio. (Messung für
/// `docs/messungen/p5-kernsuche.md`).
#[test]
#[ignore]
fn compare_old_and_new() {
    let sel = std::env::var("FZ_PLACES").unwrap_or_default();
    let run_old = std::env::var("FZ_OLD").map_or(true, |v| v != "0");
    let (w, h) = (1280u32, 720u32);
    let k5loc = |file: &str, zoom10: f64, mi: u64| {
        let mut l = Location::from_decimal(FormulaId::Mandelbrot, &k5(file, "re"), &k5(file, "im"), zoom10 * std::f64::consts::LOG2_10)
            .unwrap();
        l.max_iter = mi;
        l
    };
    let mut places: Vec<(&str, Location)> = Vec::new();
    let mut s = Location::from_decimal(FormulaId::Mandelbrot, "-0.743643887037151", "0.131825904205330", 12.0 * std::f64::consts::LOG2_10)
        .unwrap();
    s.max_iter = 5000;
    places.push(("p998", s));
    places.push(("p20353", k5loc("m1e97.txt", 92.0, 1_000_000)));
    places.push(("p162952", k5loc("m2e333.txt", 328.0, 5_000_000)));
    places.push(("p1303804", k5loc("m1e1135.txt", 1130.0, 5_000_000)));
    if let Some(l) = place("Staubinsel") {
        places.push(("staubinsel", l));
    }
    if let Some(l) = place("Orions Gürtel") {
        places.push(("orion", l));
    }
    for (name, loc) in places {
        if !sel.is_empty() && !sel.split(',').any(|s| s == name) {
            continue;
        }
        // FZ_SHIFT=a,b: Mitte um (a, b) halbe Diagonalen verschieben (Kern nicht in der Mitte)
        let mut loc = loc;
        if let Ok(s) = std::env::var("FZ_SHIFT") {
            let (a, b) = s.split_once(',').map(|(a, b)| (a.parse::<f64>().unwrap(), b.parse::<f64>().unwrap())).unwrap();
            let hd = FrameSpec::new(&loc, w, h).half_diagonal();
            loc.ensure_precision(h);
            loc.add_offset(fz_core::CFexp::new(a * hd.m, b * hd.m, hd.e));
        }
        let n = new_method(&loc, w, h);
        let hd = FrameSpec::new(&loc, w, h).half_diagonal().log2_abs();
        eprintln!(
            "{name:10} p {:9} zoom 2^{:.1} | neu: Referenz {:.2}s, BLA {:.2}s, Perturbation {:.3}s ({} Schritte, {} Einzelschritte, {} Sprünge, Fehler 2^{:.1}, Größe 2^{:.1}), Hochpräzision {:.2}s ({} Auswertungen {:?}, letzter Schritt 2^{:.1}) = {:.2}s | Größe 2^{:.2}, Atom 2^{:.2}, hd 2^{hd:.1}",
            n.period,
            loc.zoom_log2,
            n.t_ref,
            n.t_bla,
            n.t_pert,
            n.pert_steps,
            n.single,
            n.jumps,
            n.pert_err_log2,
            n.pert_size_log2,
            n.t_hp,
            n.evals,
            n.eval_s.iter().map(|t| format!("{t:.2}")).collect::<Vec<_>>(),
            n.last_step_log2,
            n.t_ref + n.t_bla + n.t_pert + n.t_hp,
            n.size_log2,
            n.atom_log2.unwrap_or(f64::NAN),
        );
        for t in &n.trace {
            eprintln!(
                "    Auswertung: {} Bit, Schritt 2^{:.1} (Größe·2^{:.1}), {}, rho 2^{:.1}, Krümmungsmaßstab 2^{:.1}, {:.2}s",
                t.bits,
                t.step_log2,
                t.step_log2 - n.size_log2,
                if t.secant { "Sekante" } else { "Newton" },
                t.rho_log2,
                t.scale_log2,
                t.seconds
            );
        }
        if run_old {
            // FZ_OLD_CACHE=<Ordner>: Ergebnis des alten Wegs zwischenspeichern (er dauert bei 5 Mio. Minuten)
            let cache = std::env::var("FZ_OLD_CACHE").ok().map(|d| std::path::PathBuf::from(d).join(format!("{name}-{}.txt", std::env::var("FZ_SHIFT").unwrap_or_default())));
            let cached = cache.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| {
                let v: Vec<&str> = s.lines().collect();
                let pt = RefPoint { re: v.first()?.parse().ok()?, im: v.get(1)?.parse().ok()?, frac_bits: v.get(2)?.parse().ok()? };
                let num = |i: usize| v.get(i).and_then(|x| x.parse::<f64>().ok());
                Some((pt, num(3)?, num(4), num(5)? as u32, num(6)?))
            });
            let (op, osize, oatom, steps, t) = match cached {
                Some(c) => c,
                None => {
                    let r = old_method(&loc, h, n.period);
                    if let Some(p) = &cache {
                        let s = format!("{}
{}
{}
{}
{}
{}
{}
", r.0.re, r.0.im, r.0.frac_bits, r.1, r.2.unwrap_or(f64::NAN), r.3, r.4);
                        let _ = std::fs::write(p, s);
                    }
                    r
                }
            };
            let d = dist_log2(&op, &n.point);
            eprintln!(
                "{name:10} alt: {steps} Newton-Schritte, {t:.2}s (+ Ball-Periode {:.2}s) | Abstand neu–alt 2^{d:.1} = Größe·2^{:.1} | Größe alt/neu −1 = {:.1e}, Atom {:.1e}",
                n.t_ref,
                d - n.size_log2,
                (osize - n.size_log2).exp2() - 1.0,
                oatom.zip(n.atom_log2).map_or(f64::NAN, |(a, b)| (a - b).exp2() - 1.0)
            );
            assert!(d < n.size_log2 - 40.0, "{name}: anderer Kern");
        }
    }
}

/// Die Perturbation (alle drei Zustände: floatexp, f64, winzig-linear; mit und ohne BLA) trifft
/// `z_p` und `dz_p/dc` des Hochpräzisionsorbits am selben Punkt. Ort 2^732 (δc ≈ 2^-740: Start im
/// winzigen Zustand).
#[test]
fn pert_eval_matches_hp_orbit_deep() {
    let loc = place("Goldenes Spiralparkett").expect("Ort");
    let cancel = AtomicBool::new(false);
    let (w, h) = (640u32, 360u32);
    let frame = FrameSpec::new(&loc, w, h);
    let hd = frame.half_diagonal();
    let bits = bits_for_zoom(loc.zoom_log2, h) + 40;
    let center = RefPoint::center_of(&loc).with_frac_bits(bits);
    let o = OrbitOptions { stop: PeriodStop::Ball { radius: Fexp::new(hd.m * 0.5, hd.e) }, ..OrbitOptions::new(200_000) };
    let r = reference::compute(FormulaId::Mandelbrot, &center, &loc, &o, &cancel, &no_progress).unwrap();
    let p = r.ball_period.expect("Ball-Periode");
    for (k, bla) in [(0.3, None), (0.02, None), (0.3, Some(Fexp::new(hd.m * 4.0, hd.e)))] {
        let pref = PertRef::new(r.clone(), bla).unwrap();
        let dc = Cx::new(FloatExp::from_mant_exp(hd.m * k, hd.e as i64), FloatExp::from_mant_exp(hd.m * k * 0.5, hd.e as i64));
        let ev = pref
            .eval(dc, p as u64, &np::EvalOptions { use_bla: bla.is_some(), want_lambda: true, ball_r2: None }, &cancel)
            .unwrap();
        let c = np::offset_point(&center, dc, bits);
        let oo = OrbitOptions { stop: PeriodStop::None, max_len: p as u64 + 1, ..OrbitOptions::new(p as u64) };
        let rr = reference::compute(FormulaId::Mandelbrot, &c, &loc, &oo, &cancel, &no_progress).unwrap();
        if rr.orbit.z.len() <= p as usize {
            assert!(ev.escaped, "HP entkommt, Perturbation nicht");
            continue;
        }
        assert!(!ev.escaped && ev.n == p as u64);
        let dv = np::orbit_derivs(FormulaId::Mandelbrot, &rr.orbit.z, p).unwrap();
        let rel = |a: Cx<FloatExp>, b: Cx<FloatExp>| ((a - b).abs() / b.abs()).log2_abs();
        let (ez, ed, el) = (rel(ev.z, dv.zp), rel(ev.dz, dv.dzp), rel(ev.lambda, dv.lambda));
        eprintln!("k {k} BLA {}: z_p 2^{ez:.1}, D 2^{ed:.1}, λ 2^{el:.1}, {} Schritte, {} Sprünge", bla.is_some(), ev.steps, ev.jumps);
        assert!(ez < -28.0 && ed < -28.0 && el < -28.0, "z 2^{ez:.1} D 2^{ed:.1} λ 2^{el:.1}");
    }
}

/// Hochpräzision von weiter weg (p20353, linearer Bereich `K·e < η`): Newton, dann exakte Sekante;
/// Startpunkt mit 440 Nachkommabits (kein Vielfaches von 64), damit die Einheiten der exakten Werte
/// `Z_p` zwischen den Auswertungen wechseln.
#[test]
fn refine_uses_exact_secant_across_precisions() {
    let cancel = AtomicBool::new(false);
    let loc = Location::from_decimal(FormulaId::Mandelbrot, &k5("m1e97.txt", "re"), &k5("m1e97.txt", "im"), 305.0).unwrap();
    let near = RefPoint::center_of(&loc).with_frac_bits(448);
    let old = nucleus::newton_nucleus(
        FormulaId::Mandelbrot,
        &near,
        20353,
        &NewtonOptions { refine_for_zoom: true, ..Default::default() },
        &cancel,
        &no_progress,
    )
    .unwrap();
    let size = old.size.log2_abs();
    // Start 2^-250 neben dem Kern (Größe 2^-323,6, Krümmungsmaßstab 2^-163,5), 440 Bit
    let start = np::offset_point(&old.point, Cx::new(FloatExp::from_mant_exp(0.6, -250), FloatExp::from_mant_exp(-0.8, -250)), 448)
        .with_frac_bits(440);
    let rf = nucleus::refine_from(FormulaId::Mandelbrot, &start, 20353, &loc, None, &RefineOptions::default(), &cancel, &|_| {}).unwrap();
    eprintln!("{:?}", rf.trace);
    // Newton, dann eine Sekante bis zur Präzisionsgrenze; Ende nach Vorhersage
    assert_eq!(rf.trace.len(), 2, "{:?}", rf.trace);
    assert!(rf.trace.len() >= 2 && rf.trace.iter().any(|t| t.secant), "{:?}", rf.trace);
    let off = dist_log2(&rf.nucleus.point, &old.point);
    assert!(off < size - 40.0, "Abstand 2^{off:.1}, Größe 2^{size:.1}, {:?}", rf.trace);
}
