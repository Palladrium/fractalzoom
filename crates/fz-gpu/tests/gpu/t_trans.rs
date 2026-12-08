//! P4-C2 (WP6): Genauigkeit der GPU-Mathebibliothek `wgsl/trans.wgsl` gegen f64 auf der CPU.
//!
//! Abnahme (Plan `tiefzoom-alle-formeln.md` §11.5, WP6): f32-Funktionen ≤ 4 ULP, double-float
//! ≤ 2^-44 relativ auf dem genutzten Bereich. Die f64-Referenz ist auf ≈ 2^-52 genau, für die
//! Prüfung von 2^-44 ausreichend; DF-Eingaben `hi + lo` sind in f64 exakt.
//!
//! `FZ_TRANS_REPORT=1` druckt die Tabelle der größten Fehler (Messbericht).

#![allow(clippy::neg_cmp_op_on_partial_ord)]

use fz_gpu::internals::{fid, run_probe};

use crate::common::gpu;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// gleichverteilt in [0, 1)
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    fn sign(&mut self) -> f64 {
        if self.next() & 1 == 0 { 1.0 } else { -1.0 }
    }
    /// ±2^u mit u gleichverteilt in [lo, hi), Mantisse zufällig
    fn logu(&mut self, lo: f64, hi: f64) -> f64 {
        self.sign() * self.range(lo, hi).exp2()
    }
}

/// f64 → double-float (hi, lo); `hi + lo` ist in f64 exakt.
fn df(x: f64) -> (f32, f32) {
    let hi = x as f32;
    let lo = (x - hi as f64) as f32;
    (hi, lo)
}

fn dfv(x: f64) -> f64 {
    let (h, l) = df(x);
    h as f64 + l as f64
}

fn ulp32(r: f64) -> f64 {
    let a = r.abs();
    if a < f32::MIN_POSITIVE as f64 {
        return 2f64.powi(-149);
    }
    2f64.powi(a.log2().floor() as i32 - 23)
}

// ---- f64-Referenzen ---------------------------------------------------------------------------

fn sinc64(x: f64) -> f64 {
    if x.abs() < 1e-4 { 1.0 - x * x / 6.0 } else { x.sin() / x }
}
fn expm1c64(x: f64) -> f64 {
    if x.abs() < 1e-5 { 1.0 + x / 2.0 + x * x / 6.0 } else { x.exp_m1() / x }
}
fn cosm164(x: f64) -> f64 {
    let s = (0.5 * x).sin();
    -2.0 * s * s
}
fn log1pc64(x: f64) -> f64 {
    if x.abs() < 1e-5 { 1.0 - x / 2.0 + x * x / 3.0 } else { x.ln_1p() / x }
}
fn atan2_64(y: f64, x: f64) -> f64 {
    if y == 0.0 {
        return if x < 0.0 { std::f64::consts::PI } else { 0.0 };
    }
    y.atan2(x)
}

#[derive(Clone, Copy, Debug)]
struct C {
    re: f64,
    im: f64,
}
fn c(re: f64, im: f64) -> C {
    C { re, im }
}
impl C {
    fn mul(self, o: C) -> C {
        c(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn div(self, o: C) -> C {
        let n = o.re * o.re + o.im * o.im;
        c((self.re * o.re + self.im * o.im) / n, (self.im * o.re - self.re * o.im) / n)
    }
    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    fn scale(self, k: f64) -> C {
        c(self.re * k, self.im * k)
    }
    fn add(self, o: C) -> C {
        c(self.re + o.re, self.im + o.im)
    }
}
fn csin(z: C) -> C {
    c(z.re.sin() * z.im.cosh(), z.re.cos() * z.im.sinh())
}
fn ccos(z: C) -> C {
    c(z.re.cos() * z.im.cosh(), -z.re.sin() * z.im.sinh())
}
fn csinh(z: C) -> C {
    c(z.re.sinh() * z.im.cos(), z.re.cosh() * z.im.sin())
}
fn ccosh(z: C) -> C {
    c(z.re.cosh() * z.im.cos(), z.re.sinh() * z.im.sin())
}
fn cexp(z: C) -> C {
    let e = z.re.exp();
    c(e * z.im.cos(), e * z.im.sin())
}
fn cexpm1(z: C) -> C {
    c(z.re.exp_m1() * z.im.cos() + cosm164(z.im), z.re.exp() * z.im.sin())
}
fn clog(z: C) -> C {
    c(z.abs().ln(), atan2_64(z.im, z.re))
}
fn clog1p(z: C) -> C {
    c(0.5 * (2.0 * z.re + z.re * z.re + z.im * z.im).ln_1p(), atan2_64(z.im, 1.0 + z.re))
}
/// Reihe Σ coef(n)·z^n bis zur Konvergenz in f64
fn cser(z: C, coef: impl Fn(u32) -> f64) -> C {
    let mut acc = c(0.0, 0.0);
    let mut p = c(1.0, 0.0);
    for n in 0..60 {
        acc = acc.add(p.scale(coef(n)));
        p = p.mul(z);
        if p.abs() < 1e-30 {
            break;
        }
    }
    acc
}
fn fact(n: u32) -> f64 {
    (1..=n).map(|k| k as f64).product()
}
fn csinc(z: C) -> C {
    if z.abs() < 0.25 {
        let t = z.mul(z);
        cser(t, |n| if n % 2 == 0 { 1.0 } else { -1.0 } / fact(2 * n + 1))
    } else {
        csin(z).div(z)
    }
}
fn cshc(z: C) -> C {
    csinc(c(-z.im, z.re))
}
fn cexpm1c(z: C) -> C {
    if z.abs() < 0.25 { cser(z, |n| 1.0 / fact(n + 1)) } else { cexpm1(z).div(z) }
}
fn clog1pc(z: C) -> C {
    if z.abs() < 0.1 {
        cser(z, |n| if n % 2 == 0 { 1.0 } else { -1.0 } / (n + 1) as f64)
    } else {
        clog1p(z).div(z)
    }
}
fn ccosm1c(z: C) -> C {
    let s = csinc(z.scale(0.5));
    s.mul(s).scale(-0.5)
}
fn ccoshm1c(z: C) -> C {
    let s = cshc(z.scale(0.5));
    s.mul(s).scale(0.5)
}

// ---- Prüfrahmen --------------------------------------------------------------------------------

#[derive(Default, Debug, Clone)]
struct Stat {
    name: &'static str,
    n: usize,
    max: f64,
    worst: String,
}

fn report(stats: &[Stat], unit: &str) {
    if std::env::var("FZ_TRANS_REPORT").is_err() {
        return;
    }
    for s in stats {
        eprintln!("| {} | {} | {:.3} {unit} | {} |", s.name, s.n, s.max, s.worst);
    }
}

/// f32-Funktion: Eingaben x (und y), Referenz f64 → ULP-Fehler
fn check_f32(
    r: &fz_gpu::GpuRenderer,
    name: &'static str,
    f: u32,
    xs: &[(f32, f32)],
    reference: impl Fn(f64, f64) -> f64,
) -> Stat {
    let vals: Vec<[f32; 4]> = xs.iter().map(|&(x, y)| [x, 0.0, y, 0.0]).collect();
    let out = run_probe(r, f, &vals, &[]).expect("run_probe");
    let mut st = Stat { name, n: xs.len(), ..Default::default() };
    for (i, &(x, y)) in xs.iter().enumerate() {
        let want = reference(x as f64, y as f64);
        if !want.is_finite() || want.abs() > f32::MAX as f64 {
            continue;
        }
        let got = out[i][0] as f64;
        let e = (got - want).abs() / ulp32(want);
        if !(e <= st.max) {
            st.max = if e.is_nan() { f64::INFINITY } else { e };
            st.worst = format!("x={x:e} y={y:e} got={got:e} want={want:e}");
        }
    }
    st
}

/// DF-Funktion: relative Fehler (bzw. absolute, wenn |Referenz| < `floor`)
fn check_df(
    r: &fz_gpu::GpuRenderer,
    name: &'static str,
    f: u32,
    xs: &[(f64, f64)],
    reference: impl Fn(f64, f64) -> f64,
) -> Stat {
    let vals: Vec<[f32; 4]> = xs
        .iter()
        .map(|&(x, y)| {
            let (a, b) = df(x);
            let (cc, d) = df(y);
            [a, b, cc, d]
        })
        .collect();
    let out = run_probe(r, f, &vals, &[]).expect("run_probe");
    let mut st = Stat { name, n: xs.len(), max: -1000.0, ..Default::default() };
    for (i, &(x, y)) in xs.iter().enumerate() {
        let want = reference(dfv(x), dfv(y));
        if !want.is_finite() || want.abs() > 1e37 || want.abs() < 1e-24 {
            continue;
        }
        let got = out[i][0] as f64 + out[i][1] as f64;
        let e = ((got - want).abs() / want.abs()).log2();
        let e = if e.is_nan() { f64::INFINITY } else { e.max(-80.0) };
        if e > st.max {
            st.max = e;
            st.worst = format!("x={x:e} y={y:e} got={got:e} want={want:e}");
        }
    }
    st
}

/// komplexe Funktion: relative Fehler in der Norm (log2)
fn check_cx(r: &fz_gpu::GpuRenderer, name: &'static str, f: u32, zs: &[(C, i32)], reference: impl Fn(C) -> C) -> Stat {
    let vals: Vec<[f32; 4]> = zs
        .iter()
        .map(|&(z, _)| {
            let (a, b) = df(z.re);
            let (cc, d) = df(z.im);
            [a, b, cc, d]
        })
        .collect();
    let exps: Vec<i32> = zs.iter().map(|&(_, e)| e).collect();
    let out = run_probe(r, f, &vals, &exps).expect("run_probe");
    let mut st = Stat { name, n: zs.len(), max: -1000.0, ..Default::default() };
    for (i, &(z, e)) in zs.iter().enumerate() {
        let zz = c(dfv(z.re), dfv(z.im)).scale(2f64.powi(e));
        let want = reference(zz);
        if !(want.abs().is_finite()) || want.abs() > 1e37 || want.abs() < 1e-24 {
            continue;
        }
        let got = c(out[i][0] as f64 + out[i][1] as f64, out[i][2] as f64 + out[i][3] as f64);
        let err = c(got.re - want.re, got.im - want.im).abs() / want.abs();
        let l = err.log2();
        let l = if l.is_nan() { f64::INFINITY } else { l.max(-80.0) };
        if l > st.max {
            st.max = l;
            st.worst = format!("z={:e}{:+e}i got=({:e},{:e}) want=({:e},{:e})", zz.re, zz.im, got.re, got.im, want.re, want.im);
        }
    }
    st
}

const N: usize = 1 << 14;

fn f32_inputs(seed: u64, mk: impl Fn(&mut Rng) -> (f64, f64)) -> Vec<(f32, f32)> {
    let mut rng = Rng(seed);
    (0..N).map(|_| {
        let (x, y) = mk(&mut rng);
        (x as f32, y as f32)
    }).collect()
}

fn df_inputs(seed: u64, mk: impl Fn(&mut Rng) -> (f64, f64)) -> Vec<(f64, f64)> {
    let mut rng = Rng(seed);
    (0..N).map(|_| mk(&mut rng)).collect()
}

/// sin/cos-Argumente: log-gleichverteilt bis 2^hi und nahe Vielfachen von π/2
fn trig_arg(rng: &mut Rng, hi: f64) -> f64 {
    if rng.next().is_multiple_of(4) {
        let k = (rng.next() % 2000) as f64 - 1000.0;
        k * std::f64::consts::FRAC_PI_2 + rng.logu(-30.0, -2.0)
    } else {
        rng.logu(-30.0, hi)
    }
}

#[test]
fn trans_f32_accuracy() {
    let Some((g, _l)) = gpu() else { return };
    let r = &g.r;
    let mut st = Vec::new();
    let trig = f32_inputs(1, |r| (trig_arg(r, 13.0), 0.0));
    st.push(check_f32(r, "tf_sin", fid::TF_SIN, &trig, |x, _| x.sin()));
    st.push(check_f32(r, "tf_cos", fid::TF_COS, &trig, |x, _| x.cos()));
    let ex = f32_inputs(2, |r| (if r.next() % 3 == 0 { r.logu(-40.0, 0.0) } else { r.range(-87.0, 88.0) }, 0.0));
    st.push(check_f32(r, "tf_exp", fid::TF_EXP, &ex, |x, _| x.exp()));
    st.push(check_f32(r, "tf_expm1", fid::TF_EXPM1, &ex, |x, _| x.exp_m1()));
    st.push(check_f32(r, "tf_expm1c", fid::TF_EXPM1C, &ex, |x, _| expm1c64(x)));
    let lg = f32_inputs(3, |r| {
        (if r.next() % 4 == 0 { 1.0 + r.logu(-30.0, -1.0) } else { r.logu(-125.0, 127.0).abs() }, 0.0)
    });
    st.push(check_f32(r, "tf_log", fid::TF_LOG, &lg, |x, _| x.ln()));
    let l1 = f32_inputs(4, |r| {
        let x = match r.next() % 3 {
            0 => r.logu(-40.0, -1.0),
            1 => r.range(-0.999, 3.0),
            _ => r.logu(-2.0, 100.0).abs(),
        };
        (x, 0.0)
    });
    st.push(check_f32(r, "tf_log1p", fid::TF_LOG1P, &l1, |x, _| x.ln_1p()));
    st.push(check_f32(r, "tf_log1pc", fid::TF_LOG1PC, &l1, |x, _| log1pc64(x)));
    let at = f32_inputs(5, |r| (r.logu(-30.0, 30.0), r.logu(-30.0, 30.0)));
    st.push(check_f32(r, "tf_atan2", fid::TF_ATAN2, &at, |x, y| atan2_64(y, x)));
    let hy = f32_inputs(6, |r| (if r.next() % 2 == 0 { r.logu(-30.0, 0.0) } else { r.sign() * r.range(0.0, 88.0) }, 0.0));
    st.push(check_f32(r, "tf_sinh", fid::TF_SINH, &hy, |x, _| x.sinh()));
    st.push(check_f32(r, "tf_cosh", fid::TF_COSH, &hy, |x, _| x.cosh()));
    let rel = f32_inputs(7, |r| (r.logu(-30.0, 6.0), 0.0));
    st.push(check_f32(r, "tf_sinc", fid::TF_SINC, &rel, |x, _| sinc64(x)));
    st.push(check_f32(r, "tf_cosm1", fid::TF_COSM1, &rel, |x, _| cosm164(x)));
    report(&st, "ULP");
    for s in &st {
        assert!(s.max <= 4.0, "{}: {:.2} ULP ({})", s.name, s.max, s.worst);
    }
}

#[test]
fn trans_df_accuracy() {
    let Some((g, _l)) = gpu() else { return };
    let r = &g.r;
    let mut st = Vec::new();
    let trig = df_inputs(11, |r| (trig_arg(r, 20.0), 0.0));
    st.push(check_df(r, "td_sin", fid::TD_SIN, &trig, |x, _| x.sin()));
    st.push(check_df(r, "td_cos", fid::TD_COS, &trig, |x, _| x.cos()));
    let ex = df_inputs(12, |r| (if r.next() % 3 == 0 { r.logu(-60.0, 0.0) } else { r.range(-87.0, 88.0) }, 0.0));
    st.push(check_df(r, "td_exp", fid::TD_EXP, &ex, |x, _| x.exp()));
    st.push(check_df(r, "td_expm1", fid::TD_EXPM1, &ex, |x, _| x.exp_m1()));
    st.push(check_df(r, "td_expm1c", fid::TD_EXPM1C, &ex, |x, _| expm1c64(x)));
    let lg = df_inputs(13, |r| (if r.next() % 4 == 0 { 1.0 + r.logu(-40.0, -1.0) } else { r.logu(-80.0, 120.0).abs() }, 0.0));
    st.push(check_df(r, "td_log", fid::TD_LOG, &lg, |x, _| x.ln()));
    let l1 = df_inputs(14, |r| {
        let x = match r.next() % 3 {
            0 => r.logu(-60.0, -1.0),
            1 => r.range(-0.999, 3.0),
            _ => r.logu(-2.0, 100.0).abs(),
        };
        (x, 0.0)
    });
    st.push(check_df(r, "td_log1p", fid::TD_LOG1P, &l1, |x, _| x.ln_1p()));
    st.push(check_df(r, "td_log1pc", fid::TD_LOG1PC, &l1, |x, _| log1pc64(x)));
    let at = df_inputs(15, |r| (r.logu(-40.0, 40.0), r.logu(-40.0, 40.0)));
    st.push(check_df(r, "td_atan2", fid::TD_ATAN2, &at, |x, y| atan2_64(y, x)));
    let hy = df_inputs(16, |r| (if r.next() % 2 == 0 { r.logu(-60.0, 0.0) } else { r.sign() * r.range(0.0, 88.0) }, 0.0));
    st.push(check_df(r, "td_sinh", fid::TD_SINH, &hy, |x, _| x.sinh()));
    st.push(check_df(r, "td_cosh", fid::TD_COSH, &hy, |x, _| x.cosh()));
    let rel = df_inputs(17, |r| (r.logu(-60.0, 6.0), 0.0));
    st.push(check_df(r, "td_sinc", fid::TD_SINC, &rel, |x, _| sinc64(x)));
    st.push(check_df(r, "td_cosm1", fid::TD_COSM1, &rel, |x, _| cosm164(x)));
    report(&st, "(log2 rel.)");
    for s in &st {
        assert!(s.max <= -44.0, "{}: 2^{:.2} ({})", s.name, s.max, s.worst);
    }
}

#[test]
fn trans_complex_accuracy() {
    let Some((g, _l)) = gpu() else { return };
    let r = &g.r;
    let mk = |seed: u64, f: &dyn Fn(&mut Rng) -> C| -> Vec<(C, i32)> {
        let mut rng = Rng(seed);
        (0..N).map(|_| (f(&mut rng), 0)).collect()
    };
    let mut st = Vec::new();
    let mid = mk(21, &|r| c(r.sign() * r.range(0.0, 20.0), r.sign() * r.range(0.0, 40.0)));
    st.push(check_cx(r, "tc_sin", fid::TC_SIN, &mid, csin));
    st.push(check_cx(r, "tc_cos", fid::TC_COS, &mid, ccos));
    let hyp = mk(22, &|r| c(r.sign() * r.range(0.0, 40.0), r.sign() * r.range(0.0, 20.0)));
    st.push(check_cx(r, "tc_sinh", fid::TC_SINH, &hyp, csinh));
    st.push(check_cx(r, "tc_cosh", fid::TC_COSH, &hyp, ccosh));
    let ex = mk(23, &|r| c(r.range(-80.0, 80.0), r.sign() * r.range(0.0, 30.0)));
    st.push(check_cx(r, "tc_exp", fid::TC_EXP, &ex, cexp));
    let small = mk(24, &|r| {
        let a = r.range(0.0, std::f64::consts::TAU);
        let m = r.range(-40.0, 3.0).exp2();
        c(m * a.cos(), m * a.sin())
    });
    st.push(check_cx(r, "tc_expm1", fid::TC_EXPM1, &small, cexpm1));
    st.push(check_cx(r, "tc_sinc", fid::TC_SINC, &small, csinc));
    st.push(check_cx(r, "tc_shc", fid::TC_SHC, &small, cshc));
    st.push(check_cx(r, "tc_expm1c", fid::TC_EXPM1C, &small, cexpm1c));
    st.push(check_cx(r, "tc_cosm1c", fid::TC_COSM1C, &small, ccosm1c));
    let lsm = mk(25, &|r| {
        let a = r.range(0.0, std::f64::consts::TAU);
        let m = r.range(-40.0, 6.0).exp2();
        c(m * a.cos(), m * a.sin())
    })
    .into_iter()
    .filter(|(z, _)| c(1.0 + z.re, z.im).abs() > 0.05)
    .collect::<Vec<_>>();
    st.push(check_cx(r, "tc_log1p", fid::TC_LOG1P, &lsm, clog1p));
    st.push(check_cx(r, "tc_log1pc", fid::TC_LOG1PC, &lsm, clog1pc));
    let lg = mk(26, &|r| {
        let a = r.range(-std::f64::consts::PI, std::f64::consts::PI);
        let m = r.range(-80.0, 100.0).exp2();
        c(m * a.cos(), m * a.sin())
    });
    st.push(check_cx(r, "tc_log", fid::TC_LOG, &lg, clog));
    // relative Funktionen mit Exponent: Mantisse ~ 1, Exponent −200 … 2
    let mut rng = Rng(27);
    let tiny: Vec<(C, i32)> = (0..N)
        .map(|_| {
            let a = rng.range(0.0, std::f64::consts::TAU);
            let e = (rng.next() % 203) as i32 - 200;
            (c(0.75 * a.cos(), 0.75 * a.sin()), e)
        })
        .collect();
    st.push(check_cx(r, "tcd_sinc", fid::TCD_SINC, &tiny, csinc));
    st.push(check_cx(r, "tcd_shc", fid::TCD_SHC, &tiny, cshc));
    st.push(check_cx(r, "tcd_expm1c", fid::TCD_EXPM1C, &tiny, cexpm1c));
    st.push(check_cx(r, "tcd_log1pc", fid::TCD_LOG1PC, &tiny, clog1pc));
    st.push(check_cx(r, "tcd_cosm1c", fid::TCD_COSM1C, &tiny, ccosm1c));
    st.push(check_cx(r, "tcd_coshm1c", fid::TCD_COSHM1C, &tiny, ccoshm1c));
    report(&st, "(log2 rel.)");
    for s in &st {
        assert!(s.max <= -44.0, "{}: 2^{:.2} ({})", s.name, s.max, s.worst);
    }
}

// ---- K7: GPU = CPU ------------------------------------------------------------------------------

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fz_core::frame::{FrameSpec, no_progress};
use fz_core::render::{TransContext, TransOptions, trans_tile};
use fz_core::types::flags;
use fz_core::{FormulaId, Location, RawImage};
use fz_gpu::{DeepMapDesc, FrameDesc, PathSpec};

fn k7_key(p: &fz_core::RawPixel) -> (u32, u32, u32) {
    (p.flags & (flags::ESCAPED | flags::INTERIOR | flags::CONVERGED), p.n, flags::root_index(p.flags))
}

fn k7_close(a: (u32, u32, u32), b: (u32, u32, u32)) -> bool {
    a.0 == b.0 && a.2 == b.2 && a.1.abs_diff(b.1) <= 1
}

fn k7_cpu(loc: &Location, set: &Arc<fz_core::hpstep::GenSet>, w: u32, h: u32) -> RawImage {
    let frame = FrameSpec::new(loc, w, h);
    let ctx = TransContext::new(&frame, set.clone(), TransOptions::default());
    trans_tile(&ctx, &frame.full_tile(), &AtomicBool::new(false), &no_progress).expect("Kachel").0
}

/// Auto-Zoom (CPU, 32×18): je Stufe ×2^8 auf ein Randpixel mit größtem n.
fn k7_auto(mut loc: Location, zoom10: f64) -> Location {
    let (w, h) = (32u32, 18u32);
    for _ in 0..200 {
        if loc.zoom_log2 * std::f64::consts::LOG10_2 >= zoom10 {
            break;
        }
        let frame = FrameSpec::new(&loc, w, h);
        let r = fz_core::reference::auto_reference(&frame, &Default::default(), &AtomicBool::new(false), &no_progress).expect("Referenz");
        let img = k7_cpu(&loc, r.generic.as_ref().expect("K7-Satz"), w, h);
        let key = |i: u32, j: u32| k7_key(&img.pixels[(j * w + i) as usize]);
        let mut best: Option<(u32, u32, u32)> = None;
        let mut any: Option<(u32, u32, u32)> = None;
        for j in 0..h {
            for i in 0..w {
                let k = key(i, j);
                if k.0 & (flags::ESCAPED | flags::CONVERGED) == 0 || k.1 as u64 >= loc.max_iter {
                    continue;
                }
                if any.is_none_or(|b| k.1 > b.0) {
                    any = Some((k.1, i, j));
                }
                let edge = [(i.wrapping_sub(1), j), (i + 1, j), (i, j.wrapping_sub(1)), (i, j + 1)]
                    .iter()
                    .any(|&(a, b)| a < w && b < h && key(a, b) != k);
                if edge && best.is_none_or(|b| k.1 > b.0) {
                    best = Some((k.1, i, j));
                }
            }
        }
        let Some((n, i, j)) = best.or(any) else { break };
        if n as u64 * 2 > loc.max_iter {
            loc.max_iter = (loc.max_iter * 2).min(32_000);
        }
        loc.center_on_pixel(i as f64 + 0.5, j as f64 + 0.5, w, h);
        let step = (zoom10 / std::f64::consts::LOG10_2 - loc.zoom_log2).clamp(0.5, 8.0);
        loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, step.exp2(), w, h);
    }
    loc
}

fn k7_places() -> Vec<(&'static str, Location)> {
    let mk = |f: FormulaId, re: &str, im: &str, z: f64, it: u64, j: Option<(f64, f64)>, e: f64| {
        let mut l = Location::from_decimal(f, re, im, z).unwrap();
        l.max_iter = it;
        l.julia = j;
        if e > 0.0 {
            l.params[0] = e;
        }
        l
    };
    let z10 = std::env::var("FZ_K7_GPU_ZOOM").ok().and_then(|v| v.parse().ok()).unwrap_or(30.0);
    vec![
        ("Sinus, Parameterebene", mk(FormulaId::Sine, "1.352024301796", "-0.596966975851", 8.0, 1000, None, 0.0)),
        ("Sinus, Julia c = 1 + 0,2i", mk(FormulaId::Sine, "0", "0", -1.0, 500, Some((1.0, 0.2)), 0.0)),
        ("cosh, Parameterebene", mk(FormulaId::Cosh, "0", "0", -1.5, 500, None, 0.0)),
        ("cosh, Julia c = 0,8i", mk(FormulaId::Cosh, "0", "0", -1.0, 500, Some((0.0, 0.8)), 0.0)),
        ("Exponential, Parameterebene", mk(FormulaId::Exp, "1.5", "0", 0.5, 500, None, 0.0)),
        ("Exponential, Julia c = −0,5 + 0,6i", mk(FormulaId::Exp, "0", "0", -1.0, 500, Some((-0.5, 0.6)), 0.0)),
        ("Potenzturm", mk(FormulaId::Tetration, "1", "0", -0.5, 500, None, 0.0)),
        ("Glynn e = 1,5", mk(FormulaId::Glynn, "0", "0", 0.8, 1000, None, 0.0)),
        ("Glynn e = 2,3, c = 0,3 + 0,55i", mk(FormulaId::Glynn, "0", "0", 0.8, 1000, Some((0.3, 0.55)), 2.3)),
        ("Newton sin", mk(FormulaId::NewtonSin, "0", "0", -1.0, 100, None, 0.0)),
        ("Collatz", mk(FormulaId::Collatz, "0", "0", 1.0, 300, None, 0.0)),
    ]
    .into_iter()
    .map(|(n, l)| (n, k7_auto(l, z10)))
    .collect()
}

/// GPU = CPU je K7-Formel (Abnahme ADR 004: ≤ 0,05 % stabile Fehler nach K5-Lesart).
#[test]
fn k7_gpu_matches_cpu() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96u32, 54u32);
    let mut rep = String::from("| Formel | Zoom | max_iter | Pixel | GPU ≠ CPU | stabil (1e-2 px) | K5-Lesart | Zeit GPU / CPU |\n|---|---|---:|---:|---:|---:|---:|---:|\n");
    let mut fails = Vec::new();
    for (name, loc) in k7_places() {
        let frame = FrameSpec::new(&loc, w, h);
        let r = fz_core::reference::auto_reference(&frame, &Default::default(), &AtomicBool::new(false), &no_progress).expect("Referenz");
        let set = r.generic.clone().expect("K7-Satz");
        let t1 = std::time::Instant::now();
        let cpu = k7_cpu(&loc, &set, w, h);
        let cpu_ms = t1.elapsed().as_secs_f64() * 1e3;
        let plan = fz_core::paramap::deep_capability(&loc).expect("Plan");
        let t0 = std::time::Instant::now();
        let raw = {
            let (g, _lk) = gpu().unwrap();
            let dref = g.r.upload_generic_set(set.clone(), r.orbit.ref_offset).expect("Upload");
            let desc = FrameDesc {
                location: loc.clone(),
                width: w,
                height: h,
                tile: None,
                path: PathSpec::Deep { reference: dref, number_type: None, iters_hint: None, quality: false },
                distance_estimation: false,
                progressive: true,
                ref_offset: Some(r.offset_from(&loc)),
                deep: Some(DeepMapDesc::new(&plan, &loc, &loc)),
            };
            let (raw, pr) = g.render(&desc);
            assert!(pr.gpu_ms_max < 400.0, "Submit {} ms", pr.gpu_ms_max);
            raw
        };
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let n = (w * h) as usize;
        let mism: Vec<usize> = (0..n).filter(|&i| !k7_close(k7_key(&raw.pixels[i]), k7_key(&cpu.pixels[i]))).collect();
        let verdict = crate::common::par_map(mism.clone(), |i| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let want = k7_key(&raw.pixels[i]);
            let shifted = |rr: f64, k: u32| {
                let a = k as f64 * std::f64::consts::FRAC_PI_4;
                let mut l2 = loc.clone();
                l2.pan_pixels(rr * a.cos(), rr * a.sin(), h);
                let frame = FrameSpec::new(&l2, w, h);
                let ctx = TransContext::new(&frame, set.clone(), TransOptions::default());
                k7_key(&ctx.pixel(x, y))
            };
            let stable = !(0..8).any(|k| k7_close(shifted(1e-2, k), want));
            let k5 = stable && (0..8).all(|k| k7_close(shifted(1e-8, k), k7_key(&cpu.pixels[i])));
            (stable, k5)
        });
        let stable = verdict.iter().filter(|v| v.0).count();
        let k5 = verdict.iter().filter(|v| v.1).count();
        if std::env::var("FZ_K7_DEBUG").is_ok() {
            // Gegenprobe: CPU mit anderer Referenz (Rundungsgeschichte), Pixel präzisionsempfindlich?
            let pt = fz_core::RefPoint::pixel_of(&loc, w / 2 + 7, h / 2 - 5, w, h);
            let r2 = fz_core::hp_trans::compute_reference(&loc, &pt, h, &AtomicBool::new(false), &no_progress).unwrap();
            let alt = k7_cpu(&loc, r2.generic.as_ref().unwrap(), w, h);
            let n_alt = mism.iter().enumerate().filter(|(j, i)| verdict[*j].1 && !k7_close(k7_key(&alt.pixels[**i]), k7_key(&cpu.pixels[**i]))).count();
            eprintln!("  {name}: {n_alt} der stabilen Fehler ändern sich mit anderer CPU-Referenz");
            for (j, &i) in mism.iter().enumerate().filter(|(j, _)| verdict[*j].1).take(6) {
                let _ = j;
                eprintln!("  {name} px {} {}: GPU {:?} CPU {:?}", i as u32 % w, i as u32 / w, k7_key(&raw.pixels[i]), k7_key(&cpu.pixels[i]));
            }
        }
        rep.push_str(&format!(
            "| {name} | 1e{:.0} | {} | {n} | {} | {stable} | {k5} | {ms:.0} ms / {cpu_ms:.0} ms |\n",
            loc.zoom_log2 * std::f64::consts::LOG10_2,
            loc.max_iter,
            mism.len()
        ));
        if k5 as f64 > 0.0005 * n as f64 {
            fails.push(format!("{name}: {k5} stabile Fehler"));
        }
    }
    eprintln!("{rep}");
    assert!(fails.is_empty(), "{fails:?}");
}

// ---- IR-Knoten der relativen Funktionen (P4-C2) -------------------------------------------------

/// `δ' = δ·sinc δ` (= sin δ) aus der Formel-IR in allen Ausgabemodi: übersetzt auf dem Gerät;
/// Plain und ScaledDf auch gegen f64 (ScaledDf bei ep = 0 und ep = −300: Grenzwert sinc → 1).
#[test]
fn ir_relative_nodes() {
    use fz_gpu::internals::{Expr, IrC, Leaf, Mode, PRELUDE, RelFn, TRANS, run_kernel};
    let Some((g, _l)) = gpu() else { return };
    let r = &g.r;
    for mode in [Mode::Plain, Mode::ScaledF32, Mode::ScaledDf, Mode::Rf, Mode::Rd] {
        let mut e = Expr::new(false);
        let d = IrC { re: e.leaf(Leaf::Dx), im: e.leaf(Leaf::Dy) };
        let s = e.crel(RelFn::Sinc, d);
        let out = e.cmul(d, s);
        assert!(e.needs_trans());
        let (code, outs) = e.emit(&[out.re, out.im], mode, 1);
        assert!(code.contains("sinc"), "{code}");
        let (ty, args, pack) = match mode {
            Mode::Plain | Mode::ScaledF32 => ("f32", "v.x, v.z", format!("vec4<f32>({}, 0.0, {}, 0.0)", outs[0], outs[1])),
            Mode::ScaledDf => ("vec2<f32>", "v.xy, v.zw", format!("vec4<f32>({}, {})", outs[0], outs[1])),
            Mode::Rf => ("RF", "rf_norm(v.x, 0), rf_norm(v.z, 0)", format!("vec4<f32>({}.m, f32({}.e), 0.0, 0.0)", outs[0], outs[1])),
            Mode::Rd => ("RD", "rd_norm(v.xy, 0), rd_norm(v.zw, 0)", format!("vec4<f32>({}.v, 0.0, f32({}.e))", outs[0], outs[1])),
        };
        let src = format!(
            "{PRELUDE}\n{}\n{TRANS}\nvar<private> SC1: f32;\nvar<private> EPV: i32;\n\
             fn ftest(x: {ty}, y: {ty}) -> vec4<f32> {{\n{code}    return {pack};\n}}\n\
             struct TP {{ one: f32, fid: u32, n: u32, pad: u32 }}\n\
             @group(0) @binding(0) var<uniform> tp: TP;\n\
             @group(0) @binding(1) var<storage, read> tin: array<vec4<f32>>;\n\
             @group(0) @binding(2) var<storage, read> tex: array<i32>;\n\
             @group(0) @binding(3) var<storage, read_write> tout: array<vec4<f32>>;\n\
             @compute @workgroup_size(64)\nfn main(@builtin(global_invocation_id) gid: vec3<u32>) {{\n\
             let i = gid.x;\n if (i >= tp.n) {{ return; }}\n ONE = tp.one;\n EPV = tex[i];\n SC1 = p2c(EPV);\n\
             let v = tin[i];\n tout[i] = ftest({args});\n}}\n",
            fz_gpu::internals::ARITH_FOR_TESTS.replace("USE_FMA_VALUE", if r.selftest().use_fma { "true" } else { "false" })
        );
        let vals = [[0.6f32, 0.0, -0.3, 0.0], [0.6, 0.0, -0.3, 0.0]];
        let out = run_kernel(r, &src, 0, &vals, &[0, -300]).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        let want = csin(c(0.6f32 as f64, -0.3f32 as f64));
        match mode {
            Mode::Plain => {
                let err = c(out[0][0] as f64 - want.re, out[0][2] as f64 - want.im).abs() / want.abs();
                assert!(err < 1e-6, "Plain: {err}");
            }
            Mode::ScaledDf => {
                let got = c(out[0][0] as f64 + out[0][1] as f64, out[0][2] as f64 + out[0][3] as f64);
                let err = c(got.re - want.re, got.im - want.im).abs() / want.abs();
                assert!(err < 2f64.powi(-44), "ScaledDf ep 0: {err:e}");
                // ep = −300: sin δ = δ (Grad 1: w unverändert)
                let got = c(out[1][0] as f64 + out[1][1] as f64, out[1][2] as f64 + out[1][3] as f64);
                assert!((got.re - 0.6f32 as f64).abs() < 1e-15 && (got.im - (-0.3f32) as f64).abs() < 1e-15, "ScaledDf ep −300: {got:?}");
            }
            _ => {}
        }
    }
}
