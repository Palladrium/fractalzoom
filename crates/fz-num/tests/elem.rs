//! WP1-Abnahme: Elementarfunktionen in Festkomma gegen dashu-float (exp, ln, sin/cos, atan2,
//! sinh/cosh, Wurzel, Kehrwert, Division) bei 0,5–33 kBit, dazu Identitäten und doppelte
//! Präzision (sin² + cos² = 1, Rechnung bei 2F gekürzt), komplexe Funktionen und
//! Polynom-Nullstellen.
//!
//! Fehlermaß: |ours − ref| / max(1, |ref|) in ulp = 2^(−64F); Abnahme ≤ 2^8.
//!
//! - `accuracy_small` / `accuracy_medium`: 0,5–3,4 kBit (immer).
//! - `accuracy_large` (`#[ignore]`, mit `--release`): 10 und 33 kBit.
//! - `cost_table` (`#[ignore]`, mit `--release`): Kosten in M(n) (Messbericht).
//! - `tune_sweep` (`#[ignore]`, mit `--release`): Reihenparameter J, m.

use dashu_float::FBig;
use dashu_float::round::mode::Zero;
use dashu_int::{IBig, Sign, UBig};
use fz_num::{CFixed, Elem, Fixed, Mul, Tune, ln2_fixed, pi_fixed, poly_roots_f64};
use std::time::Instant;

type F = FBig<Zero, 2>;

fn rnd(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Zufallszahl mit vollen Nachkommabits, Betrag ≈ `scale` (Wert = ±(0,5…1)·scale).
fn rand_fixed(st: &mut u64, frac: usize, scale: f64) -> Fixed {
    let m = 0.5 + 0.5 * (rnd(st) >> 11) as f64 / (1u64 << 53) as f64;
    let mut x = Fixed::from_f64(m * scale, frac);
    if x.is_zero() {
        return x;
    }
    let lo = x.mag.iter().position(|&v| v != 0).unwrap();
    for i in 0..lo {
        x.mag[i] = rnd(st);
    }
    x.neg = rnd(st) & 1 == 1;
    x
}

fn to_f(x: &Fixed, prec: usize) -> F {
    let m = UBig::from_words(&x.mag);
    let s = IBig::from_parts(if x.neg { Sign::Negative } else { Sign::Positive }, m);
    F::from_parts(s, -(64 * x.frac() as isize)).with_precision(prec).value()
}

fn pow2(e: isize) -> F {
    F::from_parts(IBig::ONE, e)
}

/// Fehler in ulp(F), relativ zu max(1, |ref|).
fn err_ulps(ours: &Fixed, reference: &F, prec: usize) -> f64 {
    let o = to_f(ours, prec);
    let d = (o - reference.clone()) * pow2(64 * ours.frac() as isize);
    let d = d.to_f64().value().abs();
    let r = reference.to_f64().value().abs();
    d / r.max(1.0)
}

const LIMIT: f64 = 256.0; // 2^8 ulp

struct Acc {
    name: &'static str,
    max: f64,
    n: usize,
}

impl Acc {
    fn new(name: &'static str) -> Acc {
        Acc { name, max: 0.0, n: 0 }
    }
    fn add(&mut self, e: f64, what: &dyn Fn() -> String) {
        self.n += 1;
        if e > self.max {
            self.max = e;
        }
        assert!(e <= LIMIT, "{}: Fehler {e:.1} ulp > 2^8 bei {}", self.name, what());
    }
}

fn check_precision(frac: usize, samples: usize, seed: u64, tables: bool) -> Vec<(String, f64)> {
    let prec = 64 * frac + 192;
    let mut st = seed;
    let mut e = Elem::new(frac);
    if tables {
        e.prepare_tables();
    } else {
        e.tune.tab_after = u32::MAX;
    }
    let mut accs = vec![
        Acc::new("exp"),
        Acc::new("ln"),
        Acc::new("sin"),
        Acc::new("cos"),
        Acc::new("sin²+cos²−1"),
        Acc::new("sin/cos 2F"),
        Acc::new("atan2"),
        Acc::new("sinh"),
        Acc::new("cosh"),
        Acc::new("sqrt"),
        Acc::new("rsqrt"),
        Acc::new("recip"),
        Acc::new("div"),
        Acc::new("pi"),
        Acc::new("ln2"),
    ];
    // Konstanten
    let pi_ref = F::pi(prec);
    let one_ref = to_f(&Fixed::from_f64(1.0, frac), prec);
    accs[13].add(err_ulps(&e.pi(), &pi_ref, prec), &|| "π".into());
    let two = to_f(&Fixed::from_f64(2.0, frac), prec);
    accs[14].add(err_ulps(&e.ln2(), &two.ln(), prec), &|| "ln 2".into());
    let mut e2 = Elem::new(2 * frac);
    let scales = [1e-30, 1e-3, 0.3, 1.0, 3.0, 20.0, 40.0];
    for i in 0..samples {
        let sc = scales[i % scales.len()];
        // exp: |x| bis 40 (e^40 < 2^63)
        let x = rand_fixed(&mut st, frac, sc);
        let xr = to_f(&x, prec);
        let got = e.exp(&x).expect("exp");
        accs[0].add(err_ulps(&got, &xr.exp(), prec), &|| format!("exp({})", x.to_f64()));
        // sinh/cosh
        let (sh, ch) = e.sinh_cosh(&x).expect("sinh_cosh");
        accs[7].add(err_ulps(&sh, &xr.sinh(), prec), &|| format!("sinh({})", x.to_f64()));
        accs[8].add(err_ulps(&ch, &xr.cosh(), prec), &|| format!("cosh({})", x.to_f64()));
        // sin/cos: auch große Argumente
        let xs = if i % 5 == 4 { rand_fixed(&mut st, frac, 1e15) } else { x.clone() };
        let xsr = to_f(&xs, prec);
        let (s, c) = e.sin_cos(&xs).expect("sin_cos");
        accs[2].add(err_ulps(&s, &xsr.sin(), prec), &|| format!("sin({})", xs.to_f64()));
        accs[3].add(err_ulps(&c, &xsr.cos(), prec), &|| format!("cos({})", xs.to_f64()));
        let id = e.sqr(&s).add(&e.sqr(&c)).sub(&Fixed::from_f64(1.0, frac));
        accs[4].add(err_ulps(&id, &F::ZERO, prec), &|| format!("sin²+cos² bei {}", xs.to_f64()));
        let (s2, c2) = e2.sin_cos(&xs).expect("sin_cos 2F");
        accs[5].add(err_ulps(&s, &to_f(&s2, prec), prec).max(err_ulps(&c, &to_f(&c2, prec), prec)), &|| format!("2F bei {}", xs.to_f64()));
        // ln: x > 0, Größen von 2^-200 bis 2^60
        let mut lx = rand_fixed(&mut st, frac, 2f64.powi((i as i32 * 37) % 260 - 200));
        lx.neg = false;
        if !lx.is_zero() {
            let got = e.ln(&lx).expect("ln");
            accs[1].add(err_ulps(&got, &to_f(&lx, prec).ln(), prec), &|| format!("ln({:e})", lx.to_f64()));
            // sqrt, rsqrt, recip
            let r = to_f(&lx, prec);
            let got = e.sqrt(&lx).unwrap();
            accs[9].add(err_ulps(&got, &r.sqrt(), prec), &|| format!("sqrt({:e})", lx.to_f64()));
            if lx.to_f64() > 2f64.powi(-120) {
                let got = e.rsqrt(&lx).unwrap();
                accs[10].add(err_ulps(&got, &(one_ref.clone() / r.sqrt()), prec), &|| format!("rsqrt({:e})", lx.to_f64()));
                let got =
                    e.recip(&lx).filter(|_| lx.to_f64() > 2f64.powi(-62)).unwrap_or_else(|| e.recip(&Fixed::from_f64(0.75, frac)).unwrap());
                accs[11].add(
                    err_ulps(
                        &got,
                        &(one_ref.clone()
                            / if lx.to_f64() > 2f64.powi(-62) { r.clone() } else { to_f(&Fixed::from_f64(0.75, frac), prec) }),
                        prec,
                    ),
                    &|| format!("recip({:e})", lx.to_f64()),
                );
            }
        }
        // atan2 und div
        let y = rand_fixed(&mut st, frac, scales[(i * 3 + 1) % scales.len()]);
        let xa = rand_fixed(&mut st, frac, scales[(i * 5 + 2) % scales.len()]);
        let got = e.atan2(&y, &xa);
        accs[6]
            .add(err_ulps(&got, &to_f(&y, prec).atan2(&to_f(&xa, prec)), prec), &|| format!("atan2({:e}, {:e})", y.to_f64(), xa.to_f64()));
        if let Some(q) = e.div(&y, &xa) {
            accs[12].add(err_ulps(&q, &(to_f(&y, prec) / to_f(&xa, prec)), prec), &|| format!("div({:e}, {:e})", y.to_f64(), xa.to_f64()));
        }
    }
    // Sonderwerte atan2 (Hauptwert)
    let z = Fixed::zero(frac);
    let one = Fixed::from_f64(1.0, frac);
    let mone = Fixed::from_f64(-1.0, frac);
    let pi = e.pi();
    assert_eq!(e.atan2(&z, &mone), pi, "atan2(0, −1) = π");
    assert!(e.atan2(&z, &one).is_zero());
    assert!(e.atan2(&z, &z).is_zero());
    accs.iter().map(|a| (a.name.to_string(), a.max)).collect()
}

fn report(frac: usize, tables: bool, r: &[(String, f64)]) {
    let s: Vec<String> = r.iter().map(|(n, m)| format!("{n} {m:.1}")).collect();
    eprintln!("F = {frac} ({} Bit){}: max ulp: {}", 64 * frac, if tables { " Tabellen" } else { "" }, s.join(", "));
}

#[test]
fn accuracy_small() {
    for &f in &[8usize, 16] {
        for tables in [false, true] {
            let r = check_precision(f, 28, 17 + f as u64, tables);
            report(f, tables, &r);
        }
    }
}

#[test]
fn accuracy_medium() {
    let f = 53; // 3,4 kBit (Zoom 1e1000)
    for tables in [false, true] {
        let r = check_precision(f, 14, 99, tables);
        report(f, tables, &r);
    }
}

#[test]
#[ignore]
fn accuracy_large() {
    for &f in &[160usize, 521] {
        let t0 = Instant::now();
        for tables in [false, true] {
            let r = check_precision(f, if f > 200 { 7 } else { 14 }, 5 + f as u64, tables);
            report(f, tables, &r);
        }
        eprintln!("  [{:.1}s]", t0.elapsed().as_secs_f64());
    }
}

#[test]
fn constants_cached_consistent() {
    let a = pi_fixed(40);
    let b = pi_fixed(10);
    assert_eq!(a.with_frac(10), b);
    let l = ln2_fixed(30);
    assert_eq!(l.with_frac(5), ln2_fixed(5));
}

#[test]
fn edge_cases() {
    let f = 4;
    let mut e = Elem::new(f);
    // Überlauf und Definitionsbereich
    assert!(e.exp(&Fixed::from_f64(45.0, f)).is_none());
    let (m, k) = e.exp_parts(&Fixed::from_f64(1000.0, f)).unwrap();
    assert!((m.to_f64().ln() + k as f64 * std::f64::consts::LN_2 - 1000.0).abs() < 1e-12);
    assert!(e.exp(&Fixed::from_f64(-3000.0, f)).unwrap().is_zero());
    assert!(e.ln(&Fixed::zero(f)).is_none());
    assert!(e.ln(&Fixed::from_f64(-1.0, f)).is_none());
    assert!(e.sqrt(&Fixed::from_f64(-1.0, f)).is_none());
    assert!(e.recip(&Fixed::zero(f)).is_none());
    assert!(e.sqrt(&Fixed::zero(f)).unwrap().is_zero());
    assert_eq!(e.exp(&Fixed::zero(f)).unwrap(), Fixed::from_f64(1.0, f));
    let (s, c) = e.sin_cos(&Fixed::zero(f)).unwrap();
    assert!(s.is_zero() && c == Fixed::from_f64(1.0, f));
    // kleinste Zahl: sin x = x, exp(x) = 1 + x
    let mut tiny = Fixed::zero(f);
    tiny.mag[0] = 1;
    assert_eq!(e.sin(&tiny).unwrap(), tiny);
    let ex = e.exp(&tiny).unwrap();
    assert_eq!(ex.sub(&Fixed::from_f64(1.0, f)), tiny);
    // ln(1) = 0, ln(2^k) = k ln 2
    assert!(e.ln(&Fixed::from_f64(1.0, f)).unwrap().is_zero());
    let l = e.ln(&Fixed::from_f64(2f64.powi(-200), f)).unwrap();
    let mut want = e.ln2();
    want.mul_small(200);
    want.negate();
    assert!(l.sub(&want).to_f64().abs() < 1e-70, "{:e}", l.sub(&want).to_f64());
    // √(x²) = |x|
    let x = Fixed::from_f64(-0.123456789, f);
    let x2 = e.sqr(&x);
    let r = e.sqrt(&x2).unwrap();
    assert!(r.sub(&Fixed::from_f64(0.123456789, f)).to_f64().abs() < 1e-75);
}

fn cf(e: &mut Elem, re: f64, im: f64) -> CFixed {
    CFixed::from_f64(re, im, e.frac())
}

#[test]
fn complex_functions() {
    for &f in &[8usize, 53] {
        let prec = 64 * f + 192;
        let mut e = Elem::new(f);
        let mut st = 7 + f as u64;
        let mut worst = [0.0f64; 8];
        for _ in 0..10 {
            let z = CFixed::new(rand_fixed(&mut st, f, 1.5), rand_fixed(&mut st, f, 1.5));
            let (x, y) = (to_f(&z.re, prec), to_f(&z.im, prec));
            // sin, cos
            let (s, c) = e.csin_cos(&z).unwrap();
            let (sx, cx) = (x.sin(), x.cos());
            let (shy, chy) = (y.sinh(), y.cosh());
            worst[0] =
                worst[0].max(err_ulps(&s.re, &(sx.clone() * chy.clone()), prec)).max(err_ulps(&s.im, &(cx.clone() * shy.clone()), prec));
            worst[1] = worst[1].max(err_ulps(&c.re, &(cx * chy), prec)).max(err_ulps(&c.im, &-(sx * shy), prec));
            // exp
            let ez = e.cexp(&z).unwrap();
            let ex = x.exp();
            worst[2] = worst[2].max(err_ulps(&ez.re, &(ex.clone() * y.cos()), prec)).max(err_ulps(&ez.im, &(ex * y.sin()), prec));
            // log
            let lz = e.clog(&z).unwrap();
            let n = x.clone() * x.clone() + y.clone() * y.clone();
            worst[3] = worst[3].max(err_ulps(&lz.re, &(n.ln() * pow2(-1)), prec)).max(err_ulps(&lz.im, &y.atan2(&x), prec));
            // sqrt: s² = z, Re s ≥ 0
            let sq = e.csqrt(&z);
            assert!(!sq.re.is_negative());
            let s2 = e.csqr(&sq);
            worst[4] = worst[4].max(err_ulps(&s2.re, &x, prec)).max(err_ulps(&s2.im, &y, prec));
            // div
            let w = CFixed::new(rand_fixed(&mut st, f, 0.7), rand_fixed(&mut st, f, 1e-20));
            let q = e.cdiv(&z, &w).unwrap();
            let back = e.cmul(&q, &w);
            worst[5] = worst[5].max(err_ulps(&back.re, &x, prec)).max(err_ulps(&back.im, &y, prec));
            // pow: z^2 = z², z^1,5 (schneller Weg) = allgemeiner Weg, z^0,5 = √z
            let p2 = e.cpow_real(&z, &Fixed::from_f64(2.0, f)).unwrap();
            let zz = e.csqr(&z);
            worst[6] = worst[6].max(err_ulps(&p2.re, &to_f(&zz.re, prec), prec)).max(err_ulps(&p2.im, &to_f(&zz.im, prec), prec));
            let fast = e.cpow_f64(&z, 1.5).unwrap();
            let general = e.cpow_real(&z, &Fixed::from_f64(1.5, f)).unwrap();
            let half = e.cpow_real(&z, &Fixed::from_f64(0.5, f)).unwrap();
            worst[7] = worst[7]
                .max(err_ulps(&fast.re, &to_f(&general.re, prec), prec))
                .max(err_ulps(&fast.im, &to_f(&general.im, prec), prec))
                .max(err_ulps(&half.re, &to_f(&sq.re, prec), prec))
                .max(err_ulps(&half.im, &to_f(&sq.im, prec), prec));
        }
        eprintln!(
            "F = {f}: csin {:.1}, ccos {:.1}, cexp {:.1}, clog {:.1}, csqrt² {:.1}, cdiv {:.1}, cpow2 {:.1}, cpow1.5/0.5 {:.1} ulp",
            worst[0], worst[1], worst[2], worst[3], worst[4], worst[5], worst[6], worst[7]
        );
        for (i, w) in worst.iter().enumerate() {
            assert!(*w <= LIMIT, "komplexe Funktion {i}: {w} ulp");
        }
        // Hauptzweige
        let neg = cf(&mut e, -4.0, 0.0);
        let s = e.csqrt(&neg).to_f64();
        assert_eq!(s, (0.0, 2.0));
        let l = e.clog(&neg).unwrap();
        assert_eq!(l.im, e.pi());
        let below = CFixed::new(Fixed::from_f64(-4.0, f), {
            let mut t = Fixed::zero(f);
            t.mag[0] = 1;
            t.neg = true;
            t
        });
        let lb = e.clog(&below).unwrap().im.to_f64();
        assert!((lb + std::f64::consts::PI).abs() < 1e-15, "Arg knapp unter dem Schnitt: {lb}");
        assert!(e.cpow_real(&CFixed::zero(f), &Fixed::from_f64(1.5, f)).unwrap().is_zero());
    }
}

#[test]
fn polynomial_roots() {
    // Magnet II, kritische Punkte: Nullstellen eines kubischen Polynoms mit c-abhängigen
    // Koeffizienten; hier z³ + 3(c−1)z + (c−1)(c−2) bei c = −0,3 + 0,2i
    let f = 20;
    let mut e = Elem::new(f);
    let c = cf(&mut e, -0.3, 0.2);
    let one = cf(&mut e, 1.0, 0.0);
    let two = cf(&mut e, 2.0, 0.0);
    let cm1 = c.sub(&one);
    let cm2 = c.sub(&two);
    let mut a1 = cm1.clone();
    a1.mul_small(3);
    let a0 = e.cmul(&cm1, &cm2);
    let coeffs = vec![a0, a1, CFixed::zero(f), one.clone()];
    let starts: Vec<(f64, f64)> = coeffs.iter().map(|c| c.to_f64()).collect();
    let roots = poly_roots_f64(&starts);
    assert_eq!(roots.len(), 3);
    for r in roots {
        let z = e.poly_root(&coeffs, r).expect("Nullstelle");
        // p(z) mit dem Arbeitsbereich auswerten
        let z2 = e.csqr(&z);
        let z3 = e.cmul(&z2, &z);
        let t = e.cmul(&coeffs[1], &z);
        let p = z3.add(&t).add(&coeffs[0]);
        let (pr, pi) = p.to_f64();
        let lim = -(64.0 * f as f64) + 16.0;
        assert!(p.re.to_mant_exp().1 as f64 <= lim && p.im.to_mant_exp().1 as f64 <= lim, "p(z) = {pr:e} {pi:e}");
    }
}

// ---------------------------------------------------------------------------
// Kostenmessung (in M(n) = kurzes Festkomma-Produkt bei F Limbs)

fn time_it(mut f: impl FnMut(), min_secs: f64) -> f64 {
    // Bestwert aus 5 Blöcken
    let mut best = f64::INFINITY;
    let mut reps = 1usize;
    loop {
        let t0 = Instant::now();
        for _ in 0..reps {
            f();
        }
        if t0.elapsed().as_secs_f64() > min_secs / 10.0 {
            break;
        }
        reps *= 2;
    }
    for _ in 0..5 {
        let t0 = Instant::now();
        for _ in 0..reps {
            f();
        }
        best = best.min(t0.elapsed().as_secs_f64() / reps as f64);
    }
    best
}

fn m_time(frac: usize, min_secs: f64) -> f64 {
    let mut st = 3;
    let a = rand_fixed(&mut st, frac, 0.7);
    let b = rand_fixed(&mut st, frac, 0.9);
    let mut m = Mul::with_frac(frac);
    let mut out = Fixed::zero(frac);
    time_it(|| m.mul(&mut out, &a, &b), min_secs)
}

const SIZES: [(usize, &str); 5] = [(8, "0,5k"), (16, "1k"), (53, "3,4k"), (160, "10k"), (521, "33k")];

fn cost_row(e: &mut Elem, f: usize, mt: f64, min: f64) -> Vec<f64> {
    let mut st = 11;
    let x = rand_fixed(&mut st, f, 0.8);
    let y = rand_fixed(&mut st, f, 1.7);
    let mut xp = x.clone();
    xp.neg = false;
    let z = CFixed::new(rand_fixed(&mut st, f, 1.3), rand_fixed(&mut st, f, 0.9));
    let w = CFixed::new(rand_fixed(&mut st, f, 0.6), rand_fixed(&mut st, f, 1.1));
    let ef = Fixed::from_f64(2.37, f);
    let r = |t: f64| t / mt;
    vec![
        r(time_it(|| drop(e.recip(&x)), min)),
        r(time_it(|| drop(e.div(&y, &x)), min)),
        r(time_it(|| drop(e.sqrt(&xp)), min)),
        r(time_it(|| drop(e.exp(&y)), min)),
        r(time_it(|| drop(e.ln(&xp)), min)),
        r(time_it(|| drop(e.sin_cos(&y)), min)),
        r(time_it(|| drop(e.sinh_cosh(&y)), min)),
        r(time_it(|| drop(e.atan2(&y, &x)), min)),
        r(time_it(|| drop(e.cmul(&z, &w)), min)),
        r(time_it(|| drop(e.cdiv(&z, &w)), min)),
        r(time_it(|| drop(e.csqrt(&z)), min)),
        r(time_it(|| drop(e.cexp(&z)), min)),
        r(time_it(|| drop(e.clog(&z)), min)),
        r(time_it(|| drop(e.csin(&z)), min)),
        r(time_it(|| drop(e.cpow_real(&z, &ef)), min)),
        r(time_it(|| drop(e.cpow_f64(&z, 1.5)), min)),
    ]
}

/// Kostentabelle: einzelne Aufrufe (ohne Tabellen) und wiederholte Aufrufe (mit Tabellen).
#[test]
#[ignore]
fn cost_table() {
    let min = 0.25;
    println!(
        "| Bit | Modus | M(n) µs | recip | div | sqrt | exp | ln | sin+cos | sinh+cosh | atan2 | cmul | cdiv | csqrt | cexp | clog | csin | cpow (reell) | z^1,5 |"
    );
    println!("|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for &(f, label) in &SIZES {
        let mt = m_time(f, min);
        let mut e = Elem::new(f);
        e.tune.tab_after = u32::MAX;
        let cold = cost_row(&mut e, f, mt, min);
        let t0 = Instant::now();
        e.prepare_tables();
        let tab_t = t0.elapsed().as_secs_f64();
        let warm = cost_row(&mut e, f, mt, min);
        for (mode, cols) in [("einzeln", &cold), ("Tabellen", &warm)] {
            let s: Vec<String> = cols.iter().map(|c| format!("{c:.1}")).collect();
            println!("| {label} | {mode} | {:.3} | {} |", mt * 1e6, s.join(" | "));
        }
        println!("    Tabellenaufbau: {:.2} ms = {:.0} M(n)", tab_t * 1e3, tab_t / mt);
    }
}

/// Parameterwahl: J- und m-Koeffizienten für exp und sin/cos, mit und ohne Tabellen.
#[test]
#[ignore]
fn tune_sweep() {
    let min = 0.12;
    let all = std::env::var("FZ_SWEEP_ALL").is_ok();
    for &(f, label) in &SIZES {
        let mut st = 5;
        let y = rand_fixed(&mut st, f, 1.7);
        let mt = m_time(f, min);
        let mut e = Elem::new(f);
        for tables in [false, true] {
            if tables {
                e.prepare_tables();
            } else {
                e.tune.tab_after = u32::MAX;
            }
            let mut best_exp = (f64::INFINITY, 0.0, 0.0);
            let mut best_sin = (f64::INFINITY, 0.0, 0.0);
            for &cj in &[0.0, 0.3, 0.5, 0.7, 0.9, 1.1, 1.3, 1.6] {
                for &cm in &[0.25, 0.4, 0.6, 0.9, 1.3] {
                    let base = e.tune;
                    e.tune = if tables {
                        Tune { exp_jt: cj, sin_jt: cj, exp_m: cm, sin_m: cm, ..base }
                    } else {
                        Tune { exp_j: cj, sin_j: cj, exp_m: cm, sin_m: cm, ..base }
                    };
                    let te = time_it(|| drop(e.exp(&y)), min) / mt;
                    let ts = time_it(|| drop(e.sin_cos(&y)), min) / mt;
                    e.tune = base;
                    if te < best_exp.0 {
                        best_exp = (te, cj, cm);
                    }
                    if ts < best_sin.0 {
                        best_sin = (ts, cj, cm);
                    }
                    if all {
                        println!("  {label} Tab {tables}: cj {cj:.1} cm {cm:.2}: exp {te:.1} sincos {ts:.1}");
                    }
                }
            }
            let te = time_it(|| drop(e.exp(&y)), min) / mt;
            let ts = time_it(|| drop(e.sin_cos(&y)), min) / mt;
            println!(
                "{label} Tabellen {tables}: exp bestes {:.1} M (cj {:.1}, cm {:.2}), Standard {te:.1}; sin+cos bestes {:.1} M (cj {:.1}, cm {:.2}), Standard {ts:.1}",
                best_exp.0, best_exp.1, best_exp.2, best_sin.0, best_sin.1, best_sin.2
            );
        }
    }
}
