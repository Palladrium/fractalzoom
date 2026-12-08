//! P5-2: Der parallele Referenzorbit (`quad_orbit_par`, `Threads::Fixed`, `Threads::Auto`) ist für
//! jede Threadzahl bitgleich zum einthreadigen Orbit (`quad_orbit_st`): alle Werte, die der Besucher
//! sieht, `last_n`, `stopped` und `last` (Festkomma).
//!
//! Abnahme 9.5.1 des Entwurfs (`docs/entwurf/v2-funktionen.md`): T = 1, 3, 6, 9 an 10 Orten; hier
//! zusätzlich 2, 4, 5, 7, alle 10 Vorzeichenregeln, volles/kurzes Produkt, Mulders-Bäume.

use fz_num::fixed::{Fixed, MulMode};
use fz_num::floatexp::Real;
use fz_num::mul::{PARAMS_ADX, PARAMS_PORTABLE, Params};
use fz_num::orbit::{OrbitConfig, OrbitEnd, QuadRule, Threads, quad_orbit, quad_orbit_mt, quad_orbit_par, quad_orbit_st};

/// 10 Orte: Mandelbrot-Rand, Minibrot-Umgebungen, Spiralen, Inneres, Flucht.
const PLACES: [(&str, &str); 10] = [
    ("-0.74364388703715077917733712764865123365606512961", "0.13182590420532975019885386611159802085296335374"),
    ("-1.7548776662466927600495088963585286918946066177", "0.0000000000000000000000000000000000000000000001"),
    ("-0.10109636384562", "0.95628651080914"),
    ("0.2501", "0.0000001"),
    ("-0.77568377", "0.13646737"),
    ("-1.25066", "0.02012"),
    ("0.3602404434376143632361252444495453084826", "-0.6413130610648031748603750151793020665794"),
    ("-0.4", "0.6"),
    ("0.3", "-0.5"),
    ("-2.0", "0.0"),
];

const RULES: [QuadRule; 10] = [
    QuadRule::MANDELBROT,
    QuadRule::TRICORN,
    QuadRule::BURNING_SHIP,
    QuadRule::CELTIC,
    QuadRule::BUFFALO,
    QuadRule::PERPENDICULAR_MANDELBROT,
    QuadRule::PERPENDICULAR_BURNING_SHIP,
    QuadRule::HEART,
    QuadRule::CELTIC_MANDELBAR,
    QuadRule::PERPENDICULAR_CELTIC,
];

type Trace = Vec<(u64, (f64, i64), (f64, i64))>;

/// Orbit mit Aufzeichnung; Stopp bei |Z| > 1000 oder an `stop_at`.
fn trace(end_fn: impl FnOnce(&mut dyn FnMut(u64, fz_num::FloatExp, fz_num::FloatExp) -> bool) -> OrbitEnd, stop_at: u64) -> (Trace, OrbitEnd) {
    let mut v = Vec::new();
    let end = end_fn(&mut |n, x, y| {
        v.push((n, x.to_mant_exp(), y.to_mant_exp()));
        n != stop_at && x.to_f64().hypot(y.to_f64()) < 1000.0
    });
    (v, end)
}

fn st(cx: &Fixed, cy: &Fixed, rule: QuadRule, cfg: &OrbitConfig, stop_at: u64) -> (Trace, OrbitEnd) {
    trace(|vis| quad_orbit_st(cx, cy, rule, cfg, vis), stop_at)
}

fn par(cx: &Fixed, cy: &Fixed, rule: QuadRule, cfg: &OrbitConfig, t: usize, stop_at: u64) -> (Trace, OrbitEnd) {
    trace(|vis| quad_orbit_par(cx, cy, rule, cfg, t, vis), stop_at)
}

fn same(a: &(Trace, OrbitEnd), b: &(Trace, OrbitEnd), what: &str) {
    assert_eq!(a.1.last_n, b.1.last_n, "{what}: last_n");
    assert_eq!(a.1.stopped, b.1.stopped, "{what}: stopped");
    assert_eq!(a.0, b.0, "{what}: besuchte Werte");
    assert_eq!(a.1.last, b.1.last, "{what}: last");
}

#[test]
fn ten_places_bit_identical_for_1_3_6_9_threads() {
    for &frac in &[16usize, 53] {
        for (k, (re, im)) in PLACES.iter().enumerate() {
            let cx = Fixed::parse(re, frac).unwrap();
            let cy = Fixed::parse(im, frac).unwrap();
            let cfg = OrbitConfig::new(600);
            let want = st(&cx, &cy, QuadRule::MANDELBROT, &cfg, u64::MAX);
            for t in [1usize, 2, 3, 4, 5, 6, 7, 9] {
                let got = par(&cx, &cy, QuadRule::MANDELBROT, &cfg, t, u64::MAX);
                same(&want, &got, &format!("Ort {k} F={frac} T={t}"));
                if t > 1 {
                    assert_eq!(got.1.threads, t, "Ort {k} F={frac}: genutzte Threads");
                }
            }
        }
    }
}

#[test]
fn all_rules_both_modes_bit_identical() {
    let (re, im) = PLACES[0];
    for &frac in &[4usize, 20] {
        let cx = Fixed::parse(re, frac).unwrap();
        let cy = Fixed::parse(im, frac).unwrap();
        for rule in RULES {
            for mode in [MulMode::Short, MulMode::Full] {
                let cfg = OrbitConfig { mode, ..OrbitConfig::new(400) };
                let want = st(&cx, &cy, rule, &cfg, u64::MAX);
                for t in [2usize, 3, 4, 6, 9] {
                    let got = par(&cx, &cy, rule, &cfg, t, u64::MAX);
                    same(&want, &got, &format!("{rule:?} {mode:?} F={frac} T={t}"));
                }
            }
        }
    }
}

#[test]
fn mulders_trees_bit_identical() {
    let (re, im) = PLACES[6];
    // kleine Schwellen: Mulders-Quadrat mit rekursiven Streifen schon bei wenigen Limbs
    let small = Params { kara_mul: 8, kara_sqr: 8, toom3_mul: 30, toom3_sqr: 30, mulders_mul: 6, mulders_sqr: 6, beta: 0.7 };
    for (params, frac, iters) in [(small, 12usize, 300u64), (small, 41, 200), (PARAMS_PORTABLE, 150, 60), (PARAMS_ADX, 405, 25)] {
        let cx = Fixed::parse(re, frac).unwrap();
        let cy = Fixed::parse(im, frac).unwrap();
        let cfg = OrbitConfig { params, ..OrbitConfig::new(iters) };
        let want = st(&cx, &cy, QuadRule::MANDELBROT, &cfg, u64::MAX);
        for t in [2usize, 3, 5, 7, 9] {
            let got = par(&cx, &cy, QuadRule::MANDELBROT, &cfg, t, u64::MAX);
            same(&want, &got, &format!("Mulders F={frac} T={t} {params:?}"));
        }
    }
}

#[test]
fn stops_and_edges() {
    let (re, im) = PLACES[3];
    let cx = Fixed::parse(re, 17).unwrap();
    let cy = Fixed::parse(im, 17).unwrap();
    // Stopp durch den Besucher an verschiedenen Stellen (auch während der spekulativen Epoche)
    for stop_at in [0u64, 1, 2, 3, 57, 199, 200] {
        let cfg = OrbitConfig::new(200);
        let want = st(&cx, &cy, QuadRule::CELTIC, &cfg, stop_at);
        for t in [2usize, 3, 7] {
            let got = par(&cx, &cy, QuadRule::CELTIC, &cfg, t, stop_at);
            same(&want, &got, &format!("Stopp {stop_at} T={t}"));
        }
    }
    // max_iter 0, 1, 2
    for max_iter in [0u64, 1, 2] {
        let cfg = OrbitConfig::new(max_iter);
        let want = st(&cx, &cy, QuadRule::MANDELBROT, &cfg, u64::MAX);
        let got = par(&cx, &cy, QuadRule::MANDELBROT, &cfg, 5, u64::MAX);
        same(&want, &got, &format!("max_iter {max_iter}"));
    }
    // Flucht (|Z| > 1000) früh
    let ex = Fixed::parse("1.5", 17).unwrap();
    let ey = Fixed::parse("1.5", 17).unwrap();
    let cfg = OrbitConfig::new(100);
    let want = st(&ex, &ey, QuadRule::MANDELBROT, &cfg, u64::MAX);
    let got = par(&ex, &ey, QuadRule::MANDELBROT, &cfg, 4, u64::MAX);
    same(&want, &got, "Flucht");
    // winzige Präzision mit mehr Threads als Zeilen: wird begrenzt, bleibt bitgleich
    let tx = Fixed::parse("-0.75", 1).unwrap();
    let ty = Fixed::parse("0.1", 1).unwrap();
    let want = st(&tx, &ty, QuadRule::MANDELBROT, &cfg, u64::MAX);
    let got = par(&tx, &ty, QuadRule::MANDELBROT, &cfg, 9, u64::MAX);
    same(&want, &got, "F=1, T=9");
    assert!(got.1.threads <= 3);
}

#[test]
fn threads_enum_and_auto() {
    let (re, im) = PLACES[0];
    let frac = 20;
    let cx = Fixed::parse(re, frac).unwrap();
    let cy = Fixed::parse(im, frac).unwrap();
    let base = OrbitConfig::new(300);
    let want = st(&cx, &cy, QuadRule::MANDELBROT, &base, u64::MAX);
    for threads in [Threads::One, Threads::Three, Threads::Fixed(1), Threads::Fixed(4), Threads::Auto] {
        let cfg = OrbitConfig { threads, ..base };
        let got = trace(|vis| quad_orbit(&cx, &cy, QuadRule::MANDELBROT, &cfg, vis), u64::MAX);
        same(&want, &got, &format!("{threads:?}"));
    }
    // alter 3-Thread-Orbit (Vergleichsvariante) ebenfalls gleich
    let old = trace(|vis| quad_orbit_mt(&cx, &cy, QuadRule::MANDELBROT, &base, vis), u64::MAX);
    same(&want, &old, "quad_orbit_mt");
    let t = base.thread_count(frac);
    assert!((1..=fz_num::par::MAX_THREADS).contains(&t));
    assert_eq!(OrbitConfig { threads: Threads::Auto, ..base }.thread_count(8), 1, "unter 1 kBit einthreadig");
}

#[test]
fn visitor_panic_does_not_hang_and_team_recovers() {
    let (re, im) = PLACES[0];
    let cx = Fixed::parse(re, 24).unwrap();
    let cy = Fixed::parse(im, 24).unwrap();
    let cfg = OrbitConfig::new(500);
    let r = std::panic::catch_unwind(|| {
        quad_orbit_par(&cx, &cy, QuadRule::MANDELBROT, &cfg, 4, |n, _, _| {
            assert!(n < 77, "Testpanik im Besucher");
            true
        })
    });
    assert!(r.is_err());
    // danach läuft das (wiederverwendete) Team normal weiter
    let want = st(&cx, &cy, QuadRule::MANDELBROT, &cfg, u64::MAX);
    let got = par(&cx, &cy, QuadRule::MANDELBROT, &cfg, 4, u64::MAX);
    same(&want, &got, "nach Panik");
}

#[test]
fn concurrent_orbits_share_the_pool() {
    let (re, im) = PLACES[4];
    let cx = Fixed::parse(re, 30).unwrap();
    let cy = Fixed::parse(im, 30).unwrap();
    let cfg = OrbitConfig::new(300);
    let want = st(&cx, &cy, QuadRule::MANDELBROT, &cfg, u64::MAX);
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..3)
            .map(|k| {
                let (cx, cy, want) = (&cx, &cy, &want);
                s.spawn(move || {
                    for _ in 0..3 {
                        let got = par(cx, cy, QuadRule::MANDELBROT, &cfg, 2 + k, u64::MAX);
                        same(want, &got, &format!("gleichzeitig k={k}"));
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
    });
}
