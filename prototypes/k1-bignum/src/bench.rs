//! Benchmarks. `bench_raw` measures this build and prints `R <key> <seconds>` lines;
//! `bench` runs bench_raw in-process (generic build), launches the native build and
//! the gmpy2 script as child processes, and prints markdown tables.

use crate::dashu_ref::*;
use crate::fixed::*;
use crate::mul::{self, Params};
use crate::orbit::*;
use crate::rng::Rng;
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::{Duration, Instant};

pub const OP_BITS: &[usize] = &[1000, 3300, 10000, 33000, 100000];
pub const ZOOMS: &[(u32, &str)] = &[(1000, "1e1000"), (3000, "1e3000"), (10000, "1e10000")];
pub const CROSS_FRAC: &[usize] = &[4, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192];

pub const CX: &str = "-0.74364388703715077917733712764865123365606512961";
pub const CY: &str = "0.13182590420532975019885386611159802085296335374";

pub fn frac_for_bits(bits: usize) -> usize {
    bits.div_ceil(64)
}

/// Best-of-5 time per call (seconds) with batches of >= target/8.
pub fn time_per_call<F: FnMut()>(mut f: F, target: Duration) -> f64 {
    f();
    let mut reps: u64 = 1;
    loop {
        let t = Instant::now();
        for _ in 0..reps {
            f();
        }
        let el = t.elapsed();
        if el >= target / 8 {
            break;
        }
        let factor = if el.as_nanos() == 0 { 16.0 } else { ((target / 8).as_secs_f64() / el.as_secs_f64() * 1.2).clamp(1.5, 16.0) };
        reps = ((reps as f64) * factor).ceil() as u64;
    }
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        for _ in 0..reps {
            f();
        }
        best = best.min(t.elapsed().as_secs_f64() / reps as f64);
    }
    best
}

fn rand_fixed(r: &mut Rng, frac: usize) -> Fixed {
    let mut mag = r.limbs(frac + 1);
    mag[frac] = r.below(4);
    Fixed { neg: false, mag }
}

pub struct Emit {
    pub quick: bool,
}

impl Emit {
    fn put(&self, key: &str, secs: f64) {
        println!("R {key} {secs:e}");
    }
    fn target(&self) -> Duration {
        if self.quick { Duration::from_millis(60) } else { Duration::from_millis(250) }
    }
}

/// Time per iteration of an orbit run (seconds). Runs ~`budget` seconds.
fn orbit_time(cx: &Fixed, cy: &Fixed, cfg: OrbitConfig, mt: bool, budget: f64) -> f64 {
    let run = |iters: usize| {
        let c = OrbitConfig { max_iter: iters, ..cfg };
        let t = Instant::now();
        let o = if mt { reference_orbit_mt(cx, cy, &c) } else { reference_orbit(cx, cy, &c) };
        let el = t.elapsed().as_secs_f64();
        assert!(o.escaped_at.is_none(), "benchmark orbit escaped at {:?}", o.escaped_at);
        black_box(&o);
        el / iters as f64
    };
    let probe = run(30);
    let iters = ((budget / 2.0 / probe) as usize).clamp(50, 200_000);
    let a = run(iters);
    let b = run(iters);
    a.min(b)
}

fn dashu_orbit_time(cx: &Fixed, cy: &Fixed, budget: f64) -> f64 {
    let (ix, iy) = (to_ibig(cx), to_ibig(cy));
    let f = cx.frac();
    let run = |iters: usize| {
        let t = Instant::now();
        let (it, esc, x, y) = dashu_orbit(&ix, &iy, f, iters, 2.0);
        let el = t.elapsed().as_secs_f64();
        assert!(!esc && it == iters);
        black_box((x, y));
        el / iters as f64
    };
    let probe = run(30);
    let iters = ((budget / 2.0 / probe) as usize).clamp(50, 200_000);
    run(iters).min(run(iters))
}

pub fn bench_raw(e: &Emit, tag: &str, with_dashu: bool, with_cross: bool) {
    let target = e.target();
    let p = Params::default();
    let mut r = Rng::new(1);
    println!("# build: {}, kernel: {}, tag: {tag}, params: {p:?}", build_label(), if crate::limbs::asm_enabled() { "BMI2/ADX" } else { "portable" });
    // --- single operations
    for &bits in OP_BITS {
        let f = frac_for_bits(bits);
        let n = f + 1;
        let a = rand_fixed(&mut r, f);
        let b = rand_fixed(&mut r, f);
        let mut out = vec![0u64; n];
        for (mode, mname) in [(MulMode::Short, "short"), (MulMode::Full, "full")] {
            let mut m = Mul::new(f, p, mode);
            let t = time_per_call(|| m.sqr_mag(black_box(&mut out), black_box(&a.mag)), target);
            e.put(&format!("op/{tag}/sqr/{mname}/{bits}"), t);
            let t = time_per_call(|| m.mul_mag(black_box(&mut out), black_box(&a.mag), black_box(&b.mag)), target);
            e.put(&format!("op/{tag}/mul/{mname}/{bits}"), t);
        }
        // raw full integer product without the fixed-point copy (Karatsuba/Toom only)
        let mut s = vec![0u64; mul::scratch_len(n)];
        let mut w = vec![0u64; 2 * n];
        let pk = Params { toom3_mul: usize::MAX, toom3_sqr: usize::MAX, ..p };
        let t = time_per_call(|| mul::sqr_n(black_box(&mut w), black_box(&a.mag), &mut s, &pk), target);
        e.put(&format!("op/{tag}/sqr/kara/{bits}"), t);
        let t = time_per_call(|| mul::mul_n(black_box(&mut w), black_box(&a.mag), black_box(&b.mag), &mut s, &pk), target);
        e.put(&format!("op/{tag}/mul/kara/{bits}"), t);
        if with_dashu {
            let (ia, ib) = (dashu_int::UBig::from_words(&a.mag), dashu_int::UBig::from_words(&b.mag));
            let shift = 64 * f;
            let t = time_per_call(|| drop(black_box(black_box(&ia).sqr() >> shift)), target);
            e.put(&format!("op/dashu/sqr/full/{bits}"), t);
            let t = time_per_call(|| drop(black_box((black_box(&ia) * black_box(&ib)) >> shift)), target);
            e.put(&format!("op/dashu/mul/full/{bits}"), t);
        }
    }
    // --- reference orbits
    let budget = if e.quick { 0.3 } else { 1.2 };
    for &(z, zname) in ZOOMS {
        let f = frac_limbs_for_zoom_log10(z as f64);
        let cx = Fixed::parse(CX, f).unwrap();
        let cy = Fixed::parse(CY, f).unwrap();
        for (formula, fname) in [(Formula::SqrSqrMul, "V1"), (Formula::MulMul, "V2"), (Formula::SqrSqrSqr, "V3")] {
            for (mode, mname) in [(MulMode::Short, "short"), (MulMode::Full, "full")] {
                let cfg = OrbitConfig { formula, mode, params: p, store: true, ..Default::default() };
                let t = orbit_time(&cx, &cy, cfg, false, budget);
                e.put(&format!("orbit/{tag}/st/{fname}/{mname}/{zname}"), t);
                let t = orbit_time(&cx, &cy, cfg, true, budget);
                e.put(&format!("orbit/{tag}/mt/{fname}/{mname}/{zname}"), t);
            }
        }
        if with_dashu {
            let t = dashu_orbit_time(&cx, &cy, budget);
            e.put(&format!("orbit/dashu/st/V1/full/{zname}"), t);
        }
    }
    // --- crossover single vs. multi-threaded
    if !with_cross {
        return;
    }
    let budget = if e.quick { 0.15 } else { 0.5 };
    for &f in CROSS_FRAC {
        let cx = Fixed::parse(CX, f).unwrap();
        let cy = Fixed::parse(CY, f).unwrap();
        for (formula, fname) in [(Formula::SqrSqrMul, "V1"), (Formula::MulMul, "V2"), (Formula::SqrSqrSqr, "V3")] {
            let cfg = OrbitConfig { formula, mode: MulMode::Short, params: p, store: true, ..Default::default() };
            e.put(&format!("cross/{tag}/st/{fname}/{f}"), orbit_time(&cx, &cy, cfg, false, budget));
            e.put(&format!("cross/{tag}/mt/{fname}/{f}"), orbit_time(&cx, &cy, cfg, true, budget));
        }
    }
}

pub fn build_label() -> String {
    let mut feats = vec![];
    if cfg!(target_feature = "bmi2") {
        feats.push("bmi2");
    }
    if cfg!(target_feature = "adx") {
        feats.push("adx");
    }
    if cfg!(target_feature = "avx2") {
        feats.push("avx2");
    }
    if feats.is_empty() { "generic x86-64".into() } else { format!("target-cpu=native ({})", feats.join(",")) }
}

pub fn parse_raw(text: &str) -> BTreeMap<String, f64> {
    let mut m = BTreeMap::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if it.next() == Some("R")
            && let (Some(k), Some(v)) = (it.next(), it.next())
                && let Ok(v) = v.parse::<f64>() {
                    m.insert(k.to_string(), v);
                }
    }
    m
}

// ---------------------------------------------------------------------------
// tuning sweeps (thresholds)

pub fn tune(quick: bool) {
    let target = if quick { Duration::from_millis(40) } else { Duration::from_millis(150) };
    let mut r = Rng::new(9);
    let base = Params::default();
    println!("Kernel: {}, Basis-Parameter: {base:?}
", if crate::limbs::asm_enabled() { "BMI2/ADX" } else { "portabel (u128)" });
    println!("## Schwellen-Sweep (Zeit pro Operation in µs, Bestwert von 5)\n");
    // Karatsuba thresholds: compare basecase vs karatsuba at size n (one level)
    println!("### Karatsuba-Schwelle (voller Produkt, Toom aus)\n");
    println!("| Limbs | mul Schulbuch | mul Karatsuba | sqr Schulbuch | sqr Karatsuba |");
    println!("|---:|---:|---:|---:|---:|");
    for n in [8usize, 12, 16, 20, 24, 28, 32, 40, 48, 64] {
        let a = r.limbs(n);
        let b = r.limbs(n);
        let mut w = vec![0u64; 2 * n];
        let mut s = vec![0u64; mul::scratch_len(n)];
        let pb = Params { kara_mul: usize::MAX, kara_sqr: usize::MAX, toom3_mul: usize::MAX, toom3_sqr: usize::MAX, ..base };
        // one Karatsuba level, basecase below
        let pk = Params { kara_mul: n, kara_sqr: n, toom3_mul: usize::MAX, toom3_sqr: usize::MAX, ..base };
        let t1 = time_per_call(|| mul::mul_n(&mut w, black_box(&a), black_box(&b), &mut s, &pb), target);
        let t2 = time_per_call(|| mul::mul_n(&mut w, black_box(&a), black_box(&b), &mut s, &pk), target);
        let t3 = time_per_call(|| mul::sqr_n(&mut w, black_box(&a), &mut s, &pb), target);
        let t4 = time_per_call(|| mul::sqr_n(&mut w, black_box(&a), &mut s, &pk), target);
        println!("| {n} | {:.3} | {:.3} | {:.3} | {:.3} |", t1 * 1e6, t2 * 1e6, t3 * 1e6, t4 * 1e6);
    }
    println!("\n### Toom-3-Schwelle (eine Toom-Stufe vs. Karatsuba)\n");
    println!("| Limbs | mul Karatsuba | mul Toom-3 | sqr Karatsuba | sqr Toom-3 |");
    println!("|---:|---:|---:|---:|---:|");
    for n in [64usize, 96, 128, 160, 200, 256, 320, 400, 521, 800] {
        let a = r.limbs(n);
        let b = r.limbs(n);
        let mut w = vec![0u64; 2 * n];
        let mut s = vec![0u64; mul::scratch_len(n)];
        let pk = Params { toom3_mul: usize::MAX, toom3_sqr: usize::MAX, ..base };
        let pt = Params { toom3_mul: n, toom3_sqr: n, ..base };
        let t1 = time_per_call(|| mul::mul_n(&mut w, black_box(&a), black_box(&b), &mut s, &pk), target);
        let t2 = time_per_call(|| mul::mul_n(&mut w, black_box(&a), black_box(&b), &mut s, &pt), target);
        let t3 = time_per_call(|| mul::sqr_n(&mut w, black_box(&a), &mut s, &pk), target);
        let t4 = time_per_call(|| mul::sqr_n(&mut w, black_box(&a), &mut s, &pt), target);
        println!("| {n} | {:.3} | {:.3} | {:.3} | {:.3} |", t1 * 1e6, t2 * 1e6, t3 * 1e6, t4 * 1e6);
    }
    println!("\n### Kurzes Produkt (Festkomma) gegen volles Produkt, verschiedene beta\n");
    println!("| Limbs | mul voll | mul kurz Schulbuch | mul Mulders b=0.5 | b=0.6 | b=0.7 | b=0.8 | sqr voll | sqr kurz Schulbuch | sqr Mulders b=0.5 | b=0.6 | b=0.7 | b=0.8 |");
    println!("|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for f in [12usize, 16, 24, 32, 40, 48, 53, 64, 96, 157, 300, 521, 1563] {
        let a = rand_fixed(&mut r, f);
        let b = rand_fixed(&mut r, f);
        let mut out = vec![0u64; f + 1];
        let mut row = vec![];
        for sq in [false, true] {
            let mut cols: Vec<(MulMode, Params)> = vec![(MulMode::Full, base)];
            cols.push((MulMode::Short, Params { mulders_mul: usize::MAX, mulders_sqr: usize::MAX, ..base }));
            for beta in [0.5, 0.6, 0.7, 0.8] {
                cols.push((MulMode::Short, Params { beta, ..base }));
            }
            for (mode, prm) in cols {
                let mut m = Mul::new(f, prm, mode);
                let t = if sq {
                    time_per_call(|| m.sqr_mag(&mut out, black_box(&a.mag)), target)
                } else {
                    time_per_call(|| m.mul_mag(&mut out, black_box(&a.mag), black_box(&b.mag)), target)
                };
                row.push(format!("{:.3}", t * 1e6));
            }
        }
        println!("| {} | {} |", f + 1, row.join(" | "));
    }
    println!("\n### Mulders-Schwelle (beta = {}), Schulbuch-kurz unterhalb\n", base.beta);
    println!("| Limbs | mul Schulbuch-kurz | mul Mulders (1 Stufe) | sqr Schulbuch-kurz | sqr Mulders (1 Stufe) |");
    println!("|---:|---:|---:|---:|---:|");
    for f in [16usize, 24, 32, 40, 48, 56, 64, 80, 96, 128] {
        let a = rand_fixed(&mut r, f);
        let b = rand_fixed(&mut r, f);
        let mut out = vec![0u64; f + 1];
        let p0 = Params { mulders_mul: usize::MAX, mulders_sqr: usize::MAX, ..base };
        let p1 = Params { mulders_mul: f + 1, mulders_sqr: f + 1, ..base };
        let mut m0 = Mul::new(f, p0, MulMode::Short);
        let mut m1 = Mul::new(f, p1, MulMode::Short);
        let t1 = time_per_call(|| m0.mul_mag(&mut out, black_box(&a.mag), black_box(&b.mag)), target);
        let t2 = time_per_call(|| m1.mul_mag(&mut out, black_box(&a.mag), black_box(&b.mag)), target);
        let t3 = time_per_call(|| m0.sqr_mag(&mut out, black_box(&a.mag)), target);
        let t4 = time_per_call(|| m1.sqr_mag(&mut out, black_box(&a.mag)), target);
        println!("| {} | {:.3} | {:.3} | {:.3} | {:.3} |", f + 1, t1 * 1e6, t2 * 1e6, t3 * 1e6, t4 * 1e6);
    }
}
