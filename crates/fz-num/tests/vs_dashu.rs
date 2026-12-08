//! Correctness against dashu (independent MIT/Apache implementation).
//! Ported from `prototypes/k1-bignum/tests/vs_dashu.rs`, extended for the generalized
//! quadratic orbit (abs variants) and the IBig conversions.

use dashu_int::{IBig, Sign, UBig};
use fz_num::fixed::*;
use fz_num::floatexp::Real;
use fz_num::mul::{DEFAULT_PARAMS, PARAMS_ADX, Params};
use fz_num::orbit::*;

/// SplitMix64 (Steele, Lea, Flood 2014).
struct Rng(u64);
impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn limbs(&mut self, n: usize) -> Vec<u64> {
        (0..n).map(|_| self.next_u64()).collect()
    }
    fn below(&mut self, n: u64) -> u64 {
        ((self.next_u64() as u128 * n as u128) >> 64) as u64
    }
}

fn to_ibig(x: &Fixed) -> IBig {
    let m = UBig::from_words(&x.mag);
    IBig::from_parts(if x.neg { Sign::Negative } else { Sign::Positive }, m)
}

fn mag(x: &IBig) -> UBig {
    x.clone().into_parts().1
}

/// Signed fixed-point product with truncation toward zero (sign-magnitude).
fn mul_trunc(a: &IBig, b: &IBig, shift_bits: usize) -> IBig {
    let p = a * b;
    let (s, m) = p.into_parts();
    IBig::from_parts(s, m >> shift_bits)
}

fn rand_fixed(r: &mut Rng, frac: usize, int_max: u64) -> Fixed {
    let mut mag = r.limbs(frac + 1);
    mag[frac] = r.below(int_max + 1);
    match r.below(8) {
        0 => {
            let k = r.below(frac as u64 + 1) as usize;
            for v in mag.iter_mut().skip(k) {
                *v = 0;
            }
        }
        1 => {
            for v in mag[..frac].iter_mut() {
                *v = u64::MAX;
            }
        }
        _ => {}
    }
    let neg = r.below(2) == 1 && mag.iter().any(|&w| w != 0);
    Fixed { neg, mag }
}

fn params_variants() -> Vec<(&'static str, Params)> {
    vec![
        ("portable", DEFAULT_PARAMS),
        ("adx", PARAMS_ADX),
        (
            "small-thresholds",
            Params { kara_mul: 8, kara_sqr: 8, toom3_mul: 30, toom3_sqr: 30, mulders_mul: 6, mulders_sqr: 6, beta: 0.7 },
        ),
        ("karatsuba-only", Params { toom3_mul: usize::MAX, toom3_sqr: usize::MAX, ..DEFAULT_PARAMS }),
        ("beta-0.5", Params { beta: 0.5, mulders_mul: 10, mulders_sqr: 10, ..DEFAULT_PARAMS }),
    ]
}

fn check_sizes(sizes: &[usize]) {
    let mut r = Rng(42);
    for (pname, params) in params_variants() {
        let mut worst = 0u64;
        for &f in sizes {
            let reps = if f > 300 { 2 } else { 5 };
            let mut mf = Mul::new(f, params, MulMode::Full);
            let mut ms = Mul::new(f, params, MulMode::Short);
            let shift = 64 * f;
            for _ in 0..reps {
                let a = rand_fixed(&mut r, f, 3);
                let b = rand_fixed(&mut r, f, 3);
                let (ia, ib) = (to_ibig(&a), to_ibig(&b));
                assert_eq!(to_ibig(&a.add(&b)), &ia + &ib, "add f={f}");
                assert_eq!(to_ibig(&a.sub(&b)), &ia - &ib, "sub f={f}");
                for sq in [false, true] {
                    let exact = if sq { mul_trunc(&ia, &ia, shift) } else { mul_trunc(&ia, &ib, shift) };
                    let mut out = Fixed::zero(f);
                    if sq { mf.sqr(&mut out, &a) } else { mf.mul(&mut out, &a, &b) }
                    assert_eq!(to_ibig(&out), exact, "full mode {pname} f={f} sq={sq}");
                    if sq { ms.sqr(&mut out, &a) } else { ms.mul(&mut out, &a, &b) }
                    let got = to_ibig(&out);
                    let err = IBig::from(mag(&exact)) - IBig::from(mag(&got));
                    assert!(err >= IBig::ZERO, "short product larger than exact {pname} f={f}");
                    let e: u64 = u64::try_from(&mag(&err)).expect("error >= 2^64 ulps");
                    assert!(e <= 64 + 2 * f as u64, "short error {e} too large {pname} f={f} sq={sq}");
                    if got != IBig::ZERO {
                        assert_eq!(got.as_sign_words().0, exact.as_sign_words().0);
                    }
                    worst = worst.max(e);
                }
            }
        }
        eprintln!("worst short-product error (ulps), params {pname}: {worst}");
    }
}

#[test]
fn mul_sqr_add_vs_dashu() {
    check_sizes(&[1, 2, 3, 4, 5, 7, 8, 12, 16, 23, 24, 31, 32, 47, 48, 53, 64, 80, 81, 100, 157, 200, 257, 300]);
}

/// Larger sizes up to 100k bits (slow in debug builds).
#[test]
#[ignore]
fn mul_sqr_add_vs_dashu_large() {
    check_sizes(&[399, 400, 401, 521, 777, 1024, 1563]);
}

#[test]
fn parse_error_bound() {
    // value v = mag / 2^(64F) must satisfy  D*2^(64F) - mag*10^m in [0, 1.12*10^m)
    let mut r = Rng(7);
    for &f in &[1usize, 3, 4, 10, 53] {
        for _ in 0..10 {
            let m = 1 + r.below(300) as usize;
            let digits: String = (0..m).map(|_| char::from(b'0' + r.below(10) as u8)).collect();
            let s = format!("0.{digits}");
            let x = Fixed::parse(&s, f).unwrap();
            let d = UBig::from_str_radix(&digits, 10).unwrap();
            let ten_m = UBig::from(10u8).pow(m);
            let lhs = IBig::from(d << (64 * f)) - IBig::from(UBig::from_words(&x.mag) * &ten_m);
            assert!(lhs >= IBig::ZERO, "parse rounds up");
            assert!(lhs * IBig::from(100u8) < IBig::from(ten_m * UBig::from(112u8)), "parse error >= 1.12 ulps");
        }
    }
    let x = Fixed::parse("-1.25", 2).unwrap();
    assert!(x.neg && x.to_f64() == -1.25);
}

#[test]
fn ibig_conversion_matches_shift() {
    let mut r = Rng(9);
    for &(bits, f) in &[(100u32, 2usize), (128, 2), (130, 3), (1000, 16), (64, 1)] {
        for _ in 0..20 {
            let words = r.limbs(bits as usize / 64 + 1);
            let mut v = IBig::from(UBig::from_words(&words)) >> 70usize; // keep |v| < 2^(bits + 1)
            if r.below(2) == 1 {
                v = -v;
            }
            let x = Fixed::from_ibig(&v, bits, f);
            // exact if 64F >= bits, else truncated toward zero
            let back = x.to_ibig(bits);
            let diff = IBig::from(mag(&v)) - IBig::from(mag(&back));
            assert!(diff >= IBig::ZERO);
            if 64 * f as u32 >= bits {
                assert_eq!(back, v);
            } else {
                assert!(diff < IBig::ONE << (bits as usize - 64 * f));
            }
        }
    }
}

const CX: &str = "-0.74364388703715077917733712764865123365606512961";
const CY: &str = "0.13182590420532975019885386611159802085296335374";

/// dashu reference step for a quadratic rule (truncation toward zero for products).
fn dashu_quad_step(rule: QuadRule, x: &mut IBig, y: &mut IBig, cx: &IBig, cy: &IBig, shift: usize) {
    let x2 = mul_trunc(x, x, shift);
    let y2 = mul_trunc(y, y, shift);
    let xy = mul_trunc(x, y, shift - 1); // 2xy
    let mut re = x2 - y2;
    if rule.abs_re && re < IBig::ZERO {
        re = -re;
    }
    let idx = 2 * (*x < IBig::ZERO) as usize + (*y < IBig::ZERO) as usize;
    let a2xy = if xy < IBig::ZERO { -xy } else { xy };
    let im = if rule.im_neg[idx] { -a2xy } else { a2xy };
    *x = re + cx;
    *y = im + cy;
}

const RULES: [(&str, QuadRule); 10] = [
    ("mandelbrot", QuadRule::MANDELBROT),
    ("tricorn", QuadRule::TRICORN),
    ("burning_ship", QuadRule::BURNING_SHIP),
    ("celtic", QuadRule::CELTIC),
    ("buffalo", QuadRule::BUFFALO),
    ("perp_mandelbrot", QuadRule::PERPENDICULAR_MANDELBROT),
    ("perp_burning_ship", QuadRule::PERPENDICULAR_BURNING_SHIP),
    ("heart", QuadRule::HEART),
    ("celtic_mandelbar", QuadRule::CELTIC_MANDELBAR),
    ("perp_celtic", QuadRule::PERPENDICULAR_CELTIC),
];

/// Every rule: our orbit at ~200 bits vs a dashu fixed-point orbit at 1280 bits, compared
/// against the rigorous running bound e_{n+1} = (2|Z_n| + e_n) e_n + delta while the
/// bound stays < 1e-3 (the abs operations are 1-Lipschitz, so the bound of z²+c holds).
#[test]
fn quad_orbits_vs_dashu_high_precision() {
    let fref = 20; // 1280 bits
    let f = 3;
    let points = [(CX, CY), ("-1.7548776662466927600495", "0.0001"), ("-0.4", "0.6"), ("0.3", "-0.5")];
    for (name, rule) in RULES {
        for (px, py) in points {
            let cxr = to_ibig(&Fixed::parse(px, fref).unwrap());
            let cyr = to_ibig(&Fixed::parse(py, fref).unwrap());
            let cx = Fixed::parse(px, f).unwrap();
            let cy = Fixed::parse(py, f).unwrap();
            let mut st = QuadStepper::new(&cx, &cy, rule, MulMode::Short, DEFAULT_PARAMS);
            let (mut xr, mut yr) = (IBig::ZERO, IBig::ZERO);
            let ulp = fz_num::floatexp::pow2i(-(64 * f as i32));
            let per_op = 64.0 + 2.0 * f as f64;
            let delta = (6.0 * per_op + 6.0) * ulp * std::f64::consts::SQRT_2;
            let mut bound = 2.0 * ulp;
            let mut checked = 0;
            let mut escaped = false;
            for n in 1..=3000 {
                st.step();
                dashu_quad_step(rule, &mut xr, &mut yr, &cxr, &cyr, 64 * fref);
                let ours_x = to_ibig(&st.x) << (64 * (fref - f));
                let ours_y = to_ibig(&st.y) << (64 * (fref - f));
                let dx = words_to_floatexp((&ours_x - &xr).as_sign_words().1, fref, false).to_f64();
                let dy = words_to_floatexp((&ours_y - &yr).as_sign_words().1, fref, false).to_f64();
                let dev = dx.hypot(dy);
                let xf = Fixed::from_ibig(&xr, 64 * fref as u32, 2).to_f64();
                let yf = Fixed::from_ibig(&yr, 64 * fref as u32, 2).to_f64();
                let zr = xf.hypot(yf);
                if bound < 1e-3 {
                    assert!(dev <= bound, "{name} c=({px},{py}) n={n}: deviation {dev:e} > bound {bound:e}");
                    checked = n;
                }
                if zr > 2.0 {
                    escaped = bound < 1e-3;
                    break;
                }
                // abs and sign choices can differ only if a component is within dev of 0;
                // the bound covers that (|(|a|) - (|b|)| <= |a - b|; sign flips of 2|x||y| when
                // x or y is within the bound of 0 change y by at most 4|x||y| <= 4 (|x|+|y|) bound)
                bound = (2.0 * zr + bound) * bound * 3.0 + delta;
            }
            assert!(checked >= 5 || escaped, "{name} c=({px},{py}): bound exceeded too early ({checked})");
        }
    }
}

#[test]
fn mt_orbit_equals_single_thread() {
    for &f in &[4usize, 30] {
        let cx = Fixed::parse(CX, f).unwrap();
        let cy = Fixed::parse(CY, f).unwrap();
        for (name, rule) in RULES {
            for mode in [MulMode::Full, MulMode::Short] {
                let cfg = OrbitConfig { max_iter: 800, mode, ..OrbitConfig::new(800) };
                let mut a = Vec::new();
                let ea = quad_orbit_st(&cx, &cy, rule, &cfg, |_, x, y| {
                    a.push((x.raw(), y.raw()));
                    x.to_f64().hypot(y.to_f64()) < 1000.0
                });
                let mut b = Vec::new();
                let eb = quad_orbit_mt(&cx, &cy, rule, &cfg, |_, x, y| {
                    b.push((x.raw(), y.raw()));
                    x.to_f64().hypot(y.to_f64()) < 1000.0
                });
                assert_eq!(ea.last_n, eb.last_n, "{name}");
                assert_eq!(ea.stopped, eb.stopped);
                assert_eq!(a, b, "f={f} {name} {mode:?}");
                assert_eq!(ea.last, eb.last);
            }
        }
    }
}

#[test]
fn mandelbrot_orbit_matches_k1_reference_values() {
    // Z_1000 for C = Seahorse point at 1e1000 precision, compared against a dashu orbit
    let f = 53;
    let cx = Fixed::parse(CX, f).unwrap();
    let cy = Fixed::parse(CY, f).unwrap();
    let cfg = OrbitConfig::new(1000);
    let end = quad_orbit(&cx, &cy, QuadRule::MANDELBROT, &cfg, |_, _, _| true);
    assert_eq!(end.last_n, 1000);
    assert!(!end.stopped);
    let (mut xr, mut yr) = (IBig::ZERO, IBig::ZERO);
    let (cxr, cyr) = (to_ibig(&cx), to_ibig(&cy));
    for _ in 0..1000 {
        dashu_quad_step(QuadRule::MANDELBROT, &mut xr, &mut yr, &cxr, &cyr, 64 * f);
    }
    let xd = Fixed::from_ibig(&xr, 64 * f as u32, f).to_f64();
    let yd = Fixed::from_ibig(&yr, 64 * f as u32, f).to_f64();
    assert!((xd - end.last.0.to_f64()).abs() < 1e-12 && (yd - end.last.1.to_f64()).abs() < 1e-12);
}

/// Threshold sweep for the square (ADX kernel), prints µs per operation. Run with
/// `cargo test -p fz-num --release --test vs_dashu tune_thresholds -- --ignored --nocapture`.
#[test]
#[ignore]
fn tune_thresholds() {
    use std::time::Instant;
    let mut r = Rng(1);
    let base = Params::default();
    eprintln!("kernel: asm={} base={base:?}", fz_num::limbs::asm_enabled());
    for &n in &[48usize, 56, 64, 72, 80, 96, 112, 128] {
        let a = r.limbs(n);
        let mut s = vec![0u64; fz_num::mul::scratch_len(n)];
        let mut out = vec![0u64; 2 * n];
        let mut best = [f64::MAX; 2];
        for (k, kara) in [usize::MAX, 8].into_iter().enumerate() {
            // kara = MAX: schoolbook only; kara = 8: one Karatsuba level on top (recursion uses base)
            let p = Params { kara_sqr: if k == 0 { usize::MAX } else { n }, toom3_sqr: usize::MAX, ..base };
            let _ = kara;
            for _ in 0..5 {
                let reps = 2000;
                let t0 = Instant::now();
                for _ in 0..reps {
                    fz_num::mul::sqr_n(&mut out, &a, &mut s, &p);
                }
                best[k] = best[k].min(t0.elapsed().as_secs_f64() * 1e6 / reps as f64);
            }
        }
        eprintln!("n={n}: schoolbook sqr {:.3} µs, karatsuba sqr {:.3} µs", best[0], best[1]);
    }
}
