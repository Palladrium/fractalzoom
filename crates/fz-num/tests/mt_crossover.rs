//! Messung (ignoriert): Referenzorbit mit 1 gegen 3 Threads je Präzision, für `MT_MIN_FRAC_LIMBS`.
//! `cargo test -p fz-num --release --test mt_crossover -- --ignored --nocapture`
//! Ergebnis siehe docs/messungen/v2-p1-qa.md.

use std::time::Instant;

use fz_num::fixed::Fixed;
use fz_num::orbit::{OrbitConfig, QuadRule, Threads, quad_orbit};

const RE: &str = "-0.74364388703715077917733712764865123365606512961";
const IM: &str = "0.13182590420532975019885386611159802085296335374";

fn us_per_iter(frac: usize, threads: Threads, iters: u64) -> f64 {
    let cx = Fixed::parse(RE, frac).unwrap();
    let cy = Fixed::parse(IM, frac).unwrap();
    let mut best = f64::INFINITY;
    for _ in 0..5 {
        let cfg = OrbitConfig { threads, ..OrbitConfig::new(iters) };
        let t0 = Instant::now();
        let end = quad_orbit(&cx, &cy, QuadRule::MANDELBROT, &cfg, |_, _, _| true);
        let dt = t0.elapsed().as_secs_f64();
        assert!(end.last_n > iters / 2);
        best = best.min(dt / end.last_n as f64 * 1e6);
    }
    best
}

#[test]
#[ignore]
fn crossover_1t_vs_3t() {
    eprintln!("| Bits | 1 Thread (µs/It.) | 3 Threads (µs/It.) | Faktor |");
    eprintln!("|---:|---:|---:|---:|");
    for limbs in [8usize, 12, 14, 16, 18, 20, 24, 32] {
        let iters = 1_500_000 / limbs as u64;
        let a = us_per_iter(limbs, Threads::One, iters);
        let b = us_per_iter(limbs, Threads::Three, iters);
        eprintln!("| {} | {a:.3} | {b:.3} | {:.2} |", limbs * 64, a / b);
    }
}
