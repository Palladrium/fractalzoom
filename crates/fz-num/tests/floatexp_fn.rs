//! WP2-Abnahme: `RealFn` für f64 und FloatExp gegen eine hochgenaue Referenz (dashu-float,
//! 256 Bit), gegen die f64-Werte im gemeinsamen Bereich und gegen die Reihen; exakte
//! Grenzwerte beim Unterlauf (`sinc(2^−5000) = 1`).

use dashu_float::FBig;
use dashu_float::round::mode::Zero;
use fz_num::floatexp_fn::{cexp, cexpm1, clog, clog1p, csin, csinc};
use fz_num::{Cx, FloatExp, Real, RealFn};

type F = FBig<Zero, 2>;
const PREC: usize = 256;

fn big(x: f64) -> F {
    F::try_from(x).unwrap().with_precision(PREC).value()
}

/// Relativer Fehler von `got` gegen den Referenzwert.
fn rel(got: f64, want: &F) -> f64 {
    let w = want.to_f64().value();
    if w == 0.0 {
        return got.abs();
    }
    ((got - w) / w).abs()
}

const ULP: f64 = f64::EPSILON; // 2^−52

fn xs() -> Vec<f64> {
    let mut v = Vec::new();
    for e in [-40, -30, -20, -12, -9, -8, -7, -5, -3, -1, 0, 1, 2, 4] {
        for m in [1.0, 1.37, -1.0, -1.83, 1.999] {
            v.push(m * 2f64.powi(e));
        }
    }
    v
}

#[test]
fn f64_relative_functions_vs_reference() {
    let mut worst = [0.0f64; 4];
    for x in xs() {
        let b = big(x);
        let sinc = b.sin() / b.clone();
        worst[0] = worst[0].max(rel(x.sinc(), &sinc));
        let expm1c = b.exp_m1() / b.clone();
        worst[1] = worst[1].max(rel(x.expm1c(), &expm1c));
        if x > -1.0 {
            let log1pc = b.ln_1p() / b.clone();
            worst[2] = worst[2].max(rel(x.log1pc(), &log1pc));
        }
        let cosm1 = b.cos() - big(1.0);
        worst[3] = worst[3].max(rel(x.cosm1(), &cosm1));
    }
    eprintln!(
        "f64 relativ (in 2^−52): sinc {:.2}, expm1c {:.2}, log1pc {:.2}, cosm1 {:.2}",
        worst[0] / ULP,
        worst[1] / ULP,
        worst[2] / ULP,
        worst[3] / ULP
    );
    for w in worst {
        assert!(w < 4.0 * ULP, "{w:e}");
    }
}

#[test]
fn floatexp_matches_f64_in_range() {
    let fe = FloatExp::from_f64;
    for x in xs() {
        let f = fe(x);
        let pairs: [(&str, FloatExp, f64); 11] = [
            ("sin", f.sin(), x.sin()),
            ("cos", f.cos(), x.cos()),
            ("sinh", f.sinh(), x.sinh()),
            ("cosh", f.cosh(), x.cosh()),
            ("exp", f.exp(), x.exp()),
            ("expm1", f.expm1(), x.exp_m1()),
            ("sinc", f.sinc(), x.sinc()),
            ("expm1c", f.expm1c(), x.expm1c()),
            ("cosm1", f.cosm1(), x.cosm1()),
            ("ln|x|", f.abs().ln(), x.abs().ln()),
            ("atan2", f.atan2(fe(0.3)), x.atan2(0.3)),
        ];
        for (n, a, b) in pairs {
            let a = a.to_f64();
            assert!((a - b).abs() <= 2.0 * ULP * b.abs(), "{n}({x}): {a} vs {b}");
        }
        if x > -1.0 {
            assert!((f.log1p().to_f64() - x.ln_1p()).abs() <= 2.0 * ULP * x.ln_1p().abs());
            assert!((f.log1pc().to_f64() - x.log1pc()).abs() <= 2.0 * ULP * x.log1pc().abs());
        }
    }
}

#[test]
fn floatexp_underflow_limits() {
    for e in [-1100i64, -5000, -100_000, -(1 << 40)] {
        let t = FloatExp::from_mant_exp(1.5, e);
        let one = FloatExp::one();
        assert_eq!(t.sinc(), one, "sinc 2^{e}");
        assert_eq!(t.expm1c(), one);
        assert_eq!(t.log1pc(), one);
        assert_eq!(t.cos(), one);
        assert_eq!(t.cosh(), one);
        assert_eq!(t.exp(), one);
        assert_eq!(t.sin().raw(), t.raw());
        assert_eq!(t.sinh().raw(), t.raw());
        assert_eq!(t.expm1().raw(), t.raw());
        assert_eq!(t.log1p().raw(), t.raw());
        // cos x − 1 = −x²/2 exakt darstellbar
        assert_eq!(t.cosm1().raw(), (-1.125, 2 * e));
        // ln x = ln 1,5 + e·ln 2
        let l = t.ln().to_f64();
        let want = 1.5f64.ln() + e as f64 * std::f64::consts::LN_2;
        assert!((l - want).abs() <= 4.0 * ULP * want.abs(), "ln: {l} {want}");
        // negative winzige Werte
        let n = -t;
        assert_eq!(n.sin().raw(), n.raw());
        assert_eq!(n.sinc(), one);
    }
    // im f64-Bereich, aber x² unterläuft: cosm1 über floatexp
    let t = FloatExp::from_f64(1e-200);
    let c = t.cosm1();
    assert!((c.ln_abs() - (1e-200f64.ln() * 2.0 - std::f64::consts::LN_2)).abs() < 1e-12);
}

#[test]
fn floatexp_large_arguments() {
    let fe = FloatExp::from_f64;
    for &x in &[800.0, 5000.0, 123456.75, -900.0, -5000.0] {
        let e = fe(x).exp();
        assert!((e.ln_abs() - x).abs() < 1e-12 * x.abs(), "exp({x}): ln = {}", e.ln_abs());
        if x > 0.0 {
            let c = fe(x).cosh();
            assert!((c.ln_abs() - (x - std::f64::consts::LN_2)).abs() < 1e-12 * x);
            let s = fe(-x).sinh();
            assert!(s.is_neg());
            assert!((s.ln_abs() - (x - std::f64::consts::LN_2)).abs() < 1e-12 * x);
            assert!((fe(x).expm1().ln_abs() - x).abs() < 1e-12 * x);
        } else {
            assert_eq!(fe(x).expm1().to_f64(), -1.0);
            let q = fe(x).expm1c().to_f64();
            assert!((q - 1.0 / -x).abs() < 1e-15 / -x);
        }
    }
    let huge = FloatExp::from_mant_exp(1.0, 5000);
    assert!((huge.ln().to_f64() - 5000.0 * std::f64::consts::LN_2).abs() < 1e-9);
    assert!((huge.log1p().to_f64() - 5000.0 * std::f64::consts::LN_2).abs() < 1e-9);
    assert!((huge.log1pc().ln_abs() - ((5000.0 * std::f64::consts::LN_2).ln() - 5000.0 * std::f64::consts::LN_2)).abs() < 1e-9);
    assert!(huge.sin().to_f64().is_nan());
    assert!(FloatExp::from_mant_exp(1.0, 3000).exp().to_f64().is_infinite());
    assert!(FloatExp::from_mant_exp(-1.0, 3000).exp().is_zero());
}

#[test]
fn floatexp_atan2_extremes() {
    let t = FloatExp::from_mant_exp(1.0, -5000);
    let one = FloatExp::one();
    let pi = std::f64::consts::PI;
    assert_eq!(t.atan2(one).raw(), t.raw());
    assert_eq!(t.atan2(-one).to_f64(), pi);
    assert_eq!((-t).atan2(-one).to_f64(), -pi);
    assert_eq!(one.atan2(t).to_f64(), std::f64::consts::FRAC_PI_2);
    assert_eq!(FloatExp::zero().atan2(-one).to_f64(), pi);
    assert_eq!(FloatExp::zero().atan2(FloatExp::zero()).to_f64(), 0.0);
    let a = t.scale(3.0).atan2(t.scale(4.0)).to_f64();
    assert!((a - 3f64.atan2(4.0)).abs() < 2.0 * ULP);
    let b = FloatExp::from_mant_exp(-1.0, 4000).atan2(FloatExp::from_mant_exp(-1.0, 3990)).to_f64();
    assert!((b - (-1.0f64).atan2(-2f64.powi(-10))).abs() < 4.0 * ULP);
    assert_eq!(0.0f64.atan2(-1.0), pi);
    assert_eq!(RealFn::atan2(-0.0f64, -1.0), pi, "Hauptwert ohne −0");
}

#[test]
fn complex_helpers() {
    let z = Cx::new(0.3, -0.7);
    let e = cexp(z);
    let (wr, wi) = (0.3f64.exp() * 0.7f64.cos(), -(0.3f64.exp() * 0.7f64.sin()));
    assert!((e.re - wr).abs() < 1e-15 && (e.im - wi).abs() < 1e-15);
    let m = cexpm1(z);
    assert!((m.re - (wr - 1.0)).abs() < 1e-15 && (m.im - wi).abs() < 1e-15);
    let l = clog(z);
    assert!((l.re - 0.5 * (0.09f64 + 0.49).ln()).abs() < 1e-15 && (l.im - (-0.7f64).atan2(0.3)).abs() < 1e-15);
    let l1 = clog1p(z);
    let l2 = clog(Cx::new(1.3, -0.7));
    assert!((l1.re - l2.re).abs() < 1e-15 && (l1.im - l2.im).abs() < 1e-15);
    let s = csin(z);
    assert!((s.re - 0.3f64.sin() * 0.7f64.cosh()).abs() < 1e-15 && (s.im + 0.3f64.cos() * 0.7f64.sinh()).abs() < 1e-15);
    let sc = csinc(z);
    let q = s / z;
    assert!((sc.re - q.re).abs() < 1e-15 && (sc.im - q.im).abs() < 1e-15);
    // kleine Argumente: volle relative Genauigkeit
    let small = Cx::new(3e-12, 4e-12);
    let m = cexpm1(small);
    assert!((m.re - (3e-12 + (9e-24 - 16e-24) / 2.0)).abs() < 1e-27 && (m.im - (4e-12 + 12e-24)).abs() < 1e-27);
    let l = clog1p(small);
    assert!((l.re - (3e-12 - (9e-24 - 16e-24) / 2.0)).abs() < 1e-27 && (l.im - (4e-12 - 12e-24)).abs() < 1e-27);
    let sc = csinc(small);
    assert!((sc.re - (1.0 - (9e-24 - 16e-24) / 6.0)).abs() < 1e-30 && (sc.im + 24e-24 / 6.0).abs() < 1e-30);
    // floatexp: winzige Argumente
    let tz = Cx::new(FloatExp::from_mant_exp(1.0, -5000), FloatExp::from_mant_exp(-1.5, -5001));
    let m = cexpm1(tz);
    assert_eq!(m.re.raw(), tz.re.raw());
    assert_eq!(m.im.raw(), tz.im.raw());
    let sc = csinc(tz);
    assert_eq!(sc.re, FloatExp::one());
    assert!(sc.im.is_zero() || sc.im.log2_abs() < -9000.0);
    let l = clog1p(tz);
    assert_eq!(l.re.raw(), tz.re.raw());
    assert_eq!(l.im.raw(), tz.im.raw());
}
