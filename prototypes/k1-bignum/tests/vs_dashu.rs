//! Correctness against dashu (independent MIT/Apache implementation).

use dashu_int::{IBig, UBig};
use k1_bignum::dashu_ref::*;
use k1_bignum::fixed::*;
use k1_bignum::mul::{self, Params, DEFAULT_PARAMS, PARAMS_ADX};
use k1_bignum::orbit::*;
use k1_bignum::rng::Rng;

fn mag(x: &IBig) -> UBig {
    x.clone().into_parts().1
}

fn rand_fixed(r: &mut Rng, frac: usize, int_max: u64) -> Fixed {
    let mut mag = r.limbs(frac + 1);
    mag[frac] = r.below(int_max + 1);
    // sometimes leading zero limbs / special patterns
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

const SIZES: &[usize] = &[
    1, 2, 3, 4, 5, 7, 8, 12, 15, 16, 20, 23, 24, 31, 32, 39, 40, 47, 48, 52, 53, 63, 64, 80, 100, 128, 157, 159, 160, 161, 199, 200, 256, 300,
    400, 521, 777, 1024, 1563,
];

fn params_variants() -> Vec<(&'static str, Params)> {
    vec![
        ("default", DEFAULT_PARAMS),
        ("adx", PARAMS_ADX),
        (
            "small-thresholds",
            Params { kara_mul: 8, kara_sqr: 8, toom3_mul: 30, toom3_sqr: 30, mulders_mul: 6, mulders_sqr: 6, beta: 0.7 },
        ),
        (
            "karatsuba-only",
            Params { toom3_mul: usize::MAX, toom3_sqr: usize::MAX, ..DEFAULT_PARAMS },
        ),
        ("beta-0.5", Params { beta: 0.5, mulders_mul: 10, mulders_sqr: 10, ..DEFAULT_PARAMS }),
    ]
}

#[test]
fn mul_sqr_add_vs_dashu() {
    let mut r = Rng::new(42);
    let mut worst_short = vec![];
    for (pname, params) in params_variants() {
        for &f in SIZES {
            let reps = if f > 500 { 2 } else { 6 };
            let mut mf = Mul::new(f, params, MulMode::Full);
            let mut ms = Mul::new(f, params, MulMode::Short);
            let shift = 64 * f;
            let mut worst = 0u64;
            for _ in 0..reps {
                let a = rand_fixed(&mut r, f, 3);
                let b = rand_fixed(&mut r, f, 3);
                let (ia, ib) = (to_ibig(&a), to_ibig(&b));

                // add / sub: exact
                assert_eq!(to_ibig(&a.add(&b)), &ia + &ib, "add f={f}");
                assert_eq!(to_ibig(&a.sub(&b)), &ia - &ib, "sub f={f}");

                for sq in [false, true] {
                    let exact = if sq { mul_trunc(&ia, &ia, shift) } else { mul_trunc(&ia, &ib, shift) };
                    let mut out = Fixed::zero(f);
                    if sq { mf.sqr(&mut out, &a) } else { mf.mul(&mut out, &a, &b) }
                    assert_eq!(to_ibig(&out), exact, "full mode {pname} f={f} sq={sq}");
                    if sq { ms.sqr(&mut out, &a) } else { ms.mul(&mut out, &a, &b) }
                    // short mode: same sign, magnitude <= exact, small error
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
            worst_short.push((pname, f, worst));
        }
    }
    for (pname, _) in params_variants() {
        let w: Vec<_> = worst_short.iter().filter(|x| x.0 == pname).map(|x| (x.1, x.2)).collect();
        let m = w.iter().map(|x| x.1).max().unwrap_or(0);
        eprintln!("worst short-product error (ulps), params {pname}: max {m}, per frac limbs {w:?}");
    }
}

#[test]
fn parse_error_bound() {
    // value v = mag / 2^(64F) must satisfy  D*2^(64F) - mag*10^m in [0, 1.12*10^m)
    let mut r = Rng::new(7);
    for &f in &[1usize, 3, 4, 10, 53, 157] {
        for _ in 0..20 {
            let m = 1 + r.below(400) as usize;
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
    // negative and integer parts
    let x = Fixed::parse("-1.25", 2).unwrap();
    assert!(x.neg && x.to_f64() == -1.25);
}

const CX: &str = "-0.74364388703715077917733712764865123365606512961";
const CY: &str = "0.13182590420532975019885386611159802085296335374";

/// Reference orbit at ~200 bits vs a dashu fixed-point orbit at 2560 bits for 10,000
/// iterations. The deviation must stay below a rigorous running bound
/// e_{n+1} = (2|Z_n| + e_n) e_n + delta, delta = per-step rounding of our implementation
/// (+ the parse error of C), until the bound reaches 1e-3.
#[test]
fn orbit_vs_dashu_high_precision() {
    let fref = 40; // 2560 bits
    let cxr = to_ibig(&Fixed::parse(CX, fref).unwrap());
    let cyr = to_ibig(&Fixed::parse(CY, fref).unwrap());
    for &(f, formula, mode) in &[
        (3usize, Formula::SqrSqrMul, MulMode::Full),
        (4, Formula::SqrSqrMul, MulMode::Full),
        (4, Formula::SqrSqrMul, MulMode::Short),
        (4, Formula::MulMul, MulMode::Short),
        (4, Formula::SqrSqrSqr, MulMode::Short),
        (15, Formula::SqrSqrSqr, MulMode::Short),
    ] {
        let cx = Fixed::parse(CX, f).unwrap();
        let cy = Fixed::parse(CY, f).unwrap();
        let p = if f == 15 { Params { mulders_mul: 6, mulders_sqr: 6, kara_mul: 8, kara_sqr: 8, ..DEFAULT_PARAMS } } else { DEFAULT_PARAMS };
        let mut st = Stepper::new(&cx, &cy, formula, mode, p);
        let (mut xr, mut yr) = (IBig::ZERO, IBig::ZERO);
        let ulp = k1_bignum::fixed::ldexp(1.0, -(64 * f as i64));
        // per step: up to 3 truncated products (<= 64 ulps each in short mode, we use a generous
        // bound), the doubling of xy, and the parse errors of cx, cy (< 1.12 ulps each)
        let per_op = if mode == MulMode::Full { 1.0 } else { 64.0 + 2.0 * f as f64 };
        let delta = (4.0 * per_op + 4.0) * ulp * std::f64::consts::SQRT_2;
        let mut bound = 2.0 * ulp; // |C - C_ref|
        let mut max_ratio = 0.0f64;
        let mut max_dev = 0.0f64;
        let mut max_bound = 0.0f64;
        let mut checked = 0;
        let mut escaped = None;
        for n in 1..=10_000 {
            st.step();
            dashu_step(&mut xr, &mut yr, &cxr, &cyr, 64 * fref);
            // Z_n of ours (scaled to fref) vs reference
            let ours_x = to_ibig(&st.x) << (64 * (fref - f));
            let ours_y = to_ibig(&st.y) << (64 * (fref - f));
            let dx = diff_f64(&ours_x, &xr, fref);
            let dy = diff_f64(&ours_y, &yr, fref);
            let dev = dx.hypot(dy); // hypot: dx*dx would underflow at ~1e-290
            let zr = {
                let xf = from_ibig(&xr, fref, 2).to_f64();
                let yf = from_ibig(&yr, fref, 2).to_f64();
                (xf * xf + yf * yf).sqrt()
            };
            // bound for Z_n uses |Z_{n-1}| — we update after the check using |Z_n|
            if bound < 1e-3 {
                assert!(dev <= bound, "f={f} {formula:?} {mode:?} n={n}: deviation {dev:e} > bound {bound:e}");
                max_ratio = max_ratio.max(dev / bound);
                max_dev = max_dev.max(dev);
                max_bound = max_bound.max(bound);
                checked = n;
            }
            if zr > 2.0 && escaped.is_none() {
                escaped = Some(n);
                break;
            }
            bound = (2.0 * zr + bound) * bound + delta;
        }
        eprintln!(
            "orbit f={f} ({} bits) {formula:?} {mode:?}: checked {checked} iterations, max |dZ| = {max_dev:.3e} (= {:.1} ulps), max bound = {max_bound:.3e}, max |dZ|/bound = {max_ratio:.3}, escaped at {escaped:?}",
            64 * f,
            max_dev / ulp
        );
        assert!(checked >= 1000, "bound exceeded too early");
    }
}

#[test]
fn mt_orbit_equals_single_thread() {
    for &f in &[4usize, 53] {
        let cx = Fixed::parse(CX, f).unwrap();
        let cy = Fixed::parse(CY, f).unwrap();
        for formula in [Formula::SqrSqrMul, Formula::MulMul, Formula::SqrSqrSqr] {
            for mode in [MulMode::Full, MulMode::Short] {
                let cfg = OrbitConfig { max_iter: 3000, formula, mode, ..Default::default() };
                let a = reference_orbit(&cx, &cy, &cfg);
                let b = reference_orbit_mt(&cx, &cy, &cfg);
                assert_eq!(a.iters, b.iters);
                assert_eq!(a.escaped_at, b.escaped_at);
                assert_eq!(a.points, b.points, "f={f} {formula:?} {mode:?}");
                assert_eq!(a.last, b.last);
            }
        }
    }
}

#[test]
fn orbit_matches_dashu_orbit_low_bits() {
    // our orbit (full mode, 1e1000 precision) vs dashu fixed-point orbit: the f64 views agree
    let f = frac_limbs_for_zoom_log10(1000.0);
    let cx = Fixed::parse(CX, f).unwrap();
    let cy = Fixed::parse(CY, f).unwrap();
    let cfg = OrbitConfig { max_iter: 2000, mode: MulMode::Full, formula: Formula::SqrSqrMul, ..Default::default() };
    let o = reference_orbit(&cx, &cy, &cfg);
    let (it, _esc, x, y) = dashu_orbit(&to_ibig(&cx), &to_ibig(&cy), f, 2000, 2.0);
    assert_eq!(it, o.iters);
    let xd = from_ibig(&x, f, f).to_f64();
    let yd = from_ibig(&y, f, f).to_f64();
    assert!((xd - o.last.0.to_f64()).abs() < 1e-12 && (yd - o.last.1.to_f64()).abs() < 1e-12);
    let _ = mul::scratch_len(1);
}
