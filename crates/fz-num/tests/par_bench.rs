//! P5-2 Messungen (ignoriert, nur von Hand, Release):
//!
//! ```text
//! cargo test -p fz-num --release --test par_bench -- --ignored --nocapture --test-threads 1
//! ```
//!
//! - `threads_per_precision`: µs je Iteration und CPU-Auslastung für 1 kBit, 3,4 kBit (1e1000),
//!   10 kBit (1e3000), 33 kBit (1e10000) gegen den alten 3-Thread-Orbit (`quad_orbit_mt`) und je
//!   Threadzahl T des neuen (`quad_orbit_par`), dazu `Threads::Auto` (Kalibrierung).
//! - `visitor_overlap`: Besucher wie in der Engine (Ablage, floatexp-Rechnung): alt gegen neu.
//! - `ui_latency`: Weckverzug eines Threads mit normaler Priorität (Ersatz für die Oberfläche),
//!   während der Orbit läuft, mit und ohne Hintergrundlast (16 Threads „unter normal“).
//!
//! Ergebnisse: `docs/messungen/p5-referenz-threads.md`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fz_num::fixed::{Fixed, MulMode};
use fz_num::floatexp::{FloatExp, Real};
use fz_num::mul::Params;
use fz_num::orbit::{OrbitConfig, QuadRule, Threads, auto_threads, quad_orbit, quad_orbit_mt, quad_orbit_par};

const RE: &str = "-0.74364388703715077917733712764865123365606512961";
const IM: &str = "0.13182590420532975019885386611159802085296335374";

/// Prozess-CPU-Zeit (Benutzer + Kern) in Sekunden.
fn cpu_time() -> f64 {
    #[cfg(windows)]
    // SAFETY: Pseudo-Handle des eigenen Prozesses, Ausgabestrukturen auf dem Stack.
    unsafe {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut c, mut e, mut k, mut u) = (z, z, z, z);
        GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u);
        let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 * 1e-7;
        f(k) + f(u)
    }
    #[cfg(not(windows))]
    {
        0.0
    }
}

#[derive(Clone, Copy, Debug)]
enum Variant {
    Old3,
    Par(usize),
    Auto,
}

/// (µs je Iteration: bestes, Median; belegte CPU-Kerne im Mittel über alle Läufe)
fn measure(frac: usize, v: Variant, iters: u64, reps: usize, heavy_visitor: bool) -> (f64, f64, f64) {
    let cx = Fixed::parse(RE, frac).unwrap();
    let cy = Fixed::parse(IM, frac).unwrap();
    let mut times = Vec::new();
    let (mut cpu_sum, mut wall_sum) = (0.0, 0.0);
    let mut best = f64::INFINITY;
    let mut store: Vec<(FloatExp, FloatExp)> = Vec::with_capacity(iters as usize + 1);
    for _ in 0..reps {
        store.clear();
        let mut dz = (FloatExp::ZERO, FloatExp::ZERO);
        let mut acc = 0.0;
        let mut visit = |_n: u64, x: FloatExp, y: FloatExp| {
            if heavy_visitor {
                // wie der Besucher der Engine: Ablage, Ableitung (komplexe floatexp-Rechnung), Normtest
                store.push((x, y));
                let (dx, dy) = dz;
                let two = FloatExp::from_f64(2.0);
                dz = (two * (x * dx - y * dy) + FloatExp::from_f64(1.0), two * (x * dy + y * dx));
                let norm = x * x + y * y;
                norm.to_f64() < 1e6
            } else {
                acc += x.to_f64();
                true
            }
        };
        let cfg = OrbitConfig::new(iters);
        let c0 = cpu_time();
        let t0 = Instant::now();
        let end = match v {
            Variant::Old3 => quad_orbit_mt(&cx, &cy, QuadRule::MANDELBROT, &cfg, &mut visit),
            Variant::Par(t) => quad_orbit_par(&cx, &cy, QuadRule::MANDELBROT, &cfg, t, &mut visit),
            Variant::Auto => quad_orbit(&cx, &cy, QuadRule::MANDELBROT, &OrbitConfig { threads: Threads::Auto, ..cfg }, &mut visit),
        };
        let dt = t0.elapsed().as_secs_f64();
        let dc = cpu_time() - c0;
        std::hint::black_box(acc);
        assert_eq!(end.last_n, iters, "Orbit endete früh");
        let us = dt / iters as f64 * 1e6;
        times.push(us);
        best = best.min(us);
        cpu_sum += dc;
        wall_sum += dt;
    }
    times.sort_by(f64::total_cmp);
    (best, times[times.len() / 2], cpu_sum / wall_sum)
}

const SIZES: [(usize, &str, u64); 4] = [(16, "1 kBit", 250_000), (53, "3,4 kBit (1e1000)", 80_000), (157, "10 kBit (1e3000)", 20_000), (521, "33 kBit (1e10000)", 3_000)];

#[test]
#[ignore]
fn threads_per_precision() {
    eprintln!("Topologie: {:?}, Budget {}", fz_num::cpu_topology(), fz_num::orbit_thread_budget());
    let ts: Vec<usize> = std::env::var("FZ_BENCH_T")
        .ok()
        .map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 15]);
    for (frac, label, iters) in SIZES {
        let reps = 5;
        eprintln!("\n## {label}, F = {frac}, {iters} Iterationen, bestes/Median von {reps}");
        eprintln!("| Variante | µs/It. (bestes) | Median | Faktor zu alt 3T | CPU-Kerne |");
        eprintln!("|---|---:|---:|---:|---:|");
        let (old, oldm, oldc) = measure(frac, Variant::Old3, iters, reps, false);
        eprintln!("| alt 3 Threads | {old:.3} | {oldm:.3} | 1,00 | {oldc:.1} |");
        for &t in &ts {
            let (b, m, c) = measure(frac, Variant::Par(t), iters, reps, false);
            eprintln!("| neu T = {t} | {b:.3} | {m:.3} | {:.2} | {c:.1} |", old / b);
        }
        let t0 = Instant::now();
        let ta = auto_threads(frac, MulMode::Short, &Params::default());
        let cal_ms = t0.elapsed().as_secs_f64() * 1e3;
        let (b, m, c) = measure(frac, Variant::Auto, iters, reps, false);
        eprintln!("| Auto (T = {ta}, Kalibrierung {cal_ms:.0} ms) | {b:.3} | {m:.3} | {:.2} | {c:.1} |", old / b);
    }
    eprintln!("\nKalibrierung (Klasse = round(4·log2 n), Threads): {:?}", fz_num::par::calibration_table());
}

#[test]
#[ignore]
fn visitor_overlap() {
    eprintln!("Besucher wie in der Engine (Ablage + Ableitung + Normtest)");
    eprintln!("| Präzision | alt 3T (µs/It.) | neu T = 3 | neu Auto (T) | Faktor Auto/alt |");
    eprintln!("|---|---:|---:|---:|---:|");
    for (frac, label, iters) in SIZES {
        let (old, _, _) = measure(frac, Variant::Old3, iters, 5, true);
        let (p3, _, _) = measure(frac, Variant::Par(3), iters, 5, true);
        let ta = auto_threads(frac, MulMode::Short, &Params::default());
        let (a, _, _) = measure(frac, Variant::Auto, iters, 5, true);
        eprintln!("| {label} | {old:.3} | {p3:.3} | {a:.3} ({ta}) | {:.2} |", old / a);
    }
}

/// Weckverzug (Überschreitung von 1 ms Schlaf) eines Threads normaler Priorität: Mittel, 99 %, Max.
fn latency_probe(stop: &AtomicBool) -> (f64, f64, f64) {
    let mut v = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        std::thread::sleep(Duration::from_millis(1));
        v.push(t0.elapsed().as_secs_f64() * 1e3 - 1.0);
    }
    v.sort_by(f64::total_cmp);
    let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
    (mean, v[(v.len() * 99 / 100).min(v.len() - 1)], *v.last().unwrap_or(&0.0))
}

fn busy_below_normal(stop: &AtomicBool) {
    #[cfg(windows)]
    // SAFETY: Pseudo-Handle des eigenen Threads.
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    let mut x = 1u64;
    while !stop.load(Ordering::Relaxed) {
        for _ in 0..10_000 {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
        }
    }
    std::hint::black_box(x);
}

#[test]
#[ignore]
fn ui_latency() {
    let frac = 157;
    let iters = 6_000;
    // Kalibrierung vorab (sonst stünde sie in der ersten Auto-Messung)
    let ta = auto_threads(frac, MulMode::Short, &Params::default());
    eprintln!("Weckverzug eines Threads normaler Priorität (1 ms Schlaf), Orbit 10 kBit, {iters} Iterationen");
    eprintln!("| Last | Orbit | µs/It. | Verzug Mittel (ms) | 99 % | Max |");
    eprintln!("|---|---|---:|---:|---:|---:|");
    for load in [false, true] {
        for v in [None, Some(Variant::Old3), Some(Variant::Par(7)), Some(Variant::Auto)] {
            let stop = AtomicBool::new(false);
            let (lat, us) = std::thread::scope(|s| {
                let bg: Vec<_> = if load { (0..16).map(|_| s.spawn(|| busy_below_normal(&stop))).collect() } else { Vec::new() };
                let probe = s.spawn(|| latency_probe(&stop));
                std::thread::sleep(Duration::from_millis(50));
                let us = match v {
                    Some(v) => measure(frac, v, iters, 1, false).0,
                    None => {
                        std::thread::sleep(Duration::from_millis(300));
                        0.0
                    }
                };
                stop.store(true, Ordering::Relaxed);
                let lat = probe.join().unwrap();
                for b in bg {
                    b.join().unwrap();
                }
                (lat, us)
            });
            let name = match v {
                None => "keiner".to_string(),
                Some(Variant::Old3) => "alt 3T".into(),
                Some(Variant::Par(t)) => format!("neu T = {t}"),
                Some(Variant::Auto) => format!("Auto (Start T = {ta})"),
            };
            let ld = if load { "16 Threads unter normal" } else { "ruhig" };
            eprintln!("| {ld} | {name} | {us:.2} | {:.3} | {:.3} | {:.3} |", lat.0, lat.1, lat.2);
        }
    }
}

/// Abwechselnd gemessen (A B A B …), Minimum je Variante: Synchronisationskosten je Epoche.
#[test]
#[ignore]
fn interleaved() {
    let fracs: Vec<usize> = std::env::var("FZ_BENCH_F")
        .ok()
        .map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![2, 16, 53]);
    let ts: Vec<usize> = std::env::var("FZ_BENCH_T")
        .ok()
        .map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![3]);
    for frac in fracs {
        let iters = (2_000_000 / (frac as u64 + 8).pow(2)).clamp(2_000, 100_000);
        let mut vs = vec![Variant::Old3];
        vs.extend(ts.iter().map(|&t| Variant::Par(t)));
        let mut best = vec![f64::INFINITY; vs.len()];
        for _ in 0..15 {
            for (k, &v) in vs.iter().enumerate() {
                best[k] = best[k].min(measure(frac, v, iters, 1, false).0);
            }
        }
        let s: Vec<String> = vs.iter().zip(&best).map(|(v, b)| format!("{v:?} {b:.3}")).collect();
        eprintln!("F={frac}: {}", s.join(" | "));
    }
}

/// CPU-Zeit des Prozesses in einer Ruhepause nach einem Orbit mit 7 Threads (Arbeiter parken nach
/// 20 µs): sollte nahe 0 Kernen liegen.
#[test]
#[ignore]
fn idle_after_orbit() {
    let frac = 157;
    let _ = measure(frac, Variant::Par(7), 2_000, 1, false);
    for pause_ms in [5u64, 200] {
        let c0 = cpu_time();
        let t0 = Instant::now();
        std::thread::sleep(Duration::from_millis(pause_ms));
        let cores = (cpu_time() - c0) / t0.elapsed().as_secs_f64();
        eprintln!("Pause {pause_ms} ms nach dem Orbit: {cores:.3} Kerne belegt");
    }
    // Messauflösung von GetProcessTimes ≈ 15,6 ms: über 1 s mitteln
    let c0 = cpu_time();
    let t0 = Instant::now();
    std::thread::sleep(Duration::from_secs(1));
    eprintln!("1 s Ruhe: {:.4} Kerne belegt", (cpu_time() - c0) / t0.elapsed().as_secs_f64());
}
