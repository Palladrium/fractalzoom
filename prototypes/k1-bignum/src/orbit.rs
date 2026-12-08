//! Mandelbrot reference orbit Z_{n+1} = Z_n^2 + C in fixed point.
//!
//! Single-threaded and a 3-thread variant (main thread + 2 spinning workers,
//! one product each per iteration, synchronized with atomics).

use crate::fixed::*;
use crate::limbs;
use crate::mul::Params;
use std::sync::atomic::{AtomicU64, Ordering::*};

/// How the three real products of one complex square are formed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formula {
    /// x^2, y^2, x*y (2 squares + 1 product)
    SqrSqrMul,
    /// (x+y)(x-y), x*y (2 products)
    MulMul,
    /// x^2, y^2, (x+y)^2 with 2xy = (x+y)^2 - x^2 - y^2 (3 squares)
    SqrSqrSqr,
}

impl Formula {
    pub fn name(self) -> &'static str {
        match self {
            Formula::SqrSqrMul => "x²,y²,xy",
            Formula::MulMul => "(x+y)(x−y),xy",
            Formula::SqrSqrSqr => "x²,y²,(x+y)²",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OrbitConfig {
    pub max_iter: usize,
    pub escape_radius: f64,
    pub store: bool,
    pub formula: Formula,
    pub mode: MulMode,
    pub params: Params,
}

impl Default for OrbitConfig {
    fn default() -> Self {
        OrbitConfig {
            max_iter: 1000,
            escape_radius: 2.0,
            store: true,
            formula: Formula::SqrSqrSqr,
            mode: MulMode::Short,
            params: Params::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Orbit {
    /// Z_0 .. Z_{iters-1} as floatexp pairs (only if cfg.store)
    pub points: Vec<(FloatExp, FloatExp)>,
    /// first n with |Z_n| > R, if any
    pub escaped_at: Option<usize>,
    /// number of iterations computed (points Z_0..Z_{iters-1} were visited)
    pub iters: usize,
    /// final value Z_iters in full precision
    pub last: (Fixed, Fixed),
}

/// Combines the three products into the next Z (shared by both variants).
/// `pa`, `pb`, `pc` meaning depends on the formula (see `step_products`).
#[inline]
#[allow(clippy::too_many_arguments)]
fn combine(
    formula: Formula,
    x: &mut [u64],
    xn: &mut bool,
    y: &mut [u64],
    yn: &mut bool,
    pa: &[u64],
    pa_neg: bool,
    pb: &[u64],
    pc: &mut [u64],
    pc_neg: bool,
    t: &mut [u64],
    cx: &Fixed,
    cy: &Fixed,
) {
    match formula {
        Formula::SqrSqrMul => {
            // pa = x^2, pb = y^2, pc = |x*y| with sign pc_neg
            let tn = add_signed(t, pa, false, pb, true);
            *xn = add_signed(x, t, tn, &cx.mag, cx.neg);
            let c = limbs::shl1_in_place(pc);
            debug_assert_eq!(c, 0);
            *yn = add_signed(y, pc, pc_neg, &cy.mag, cy.neg);
        }
        Formula::MulMul => {
            // pa = (x+y)(x-y) with sign pa_neg, pc = x*y with sign pc_neg
            *xn = add_signed(x, pa, pa_neg, &cx.mag, cx.neg);
            let c = limbs::shl1_in_place(pc);
            debug_assert_eq!(c, 0);
            *yn = add_signed(y, pc, pc_neg, &cy.mag, cy.neg);
        }
        Formula::SqrSqrSqr => {
            // pa = x^2, pb = y^2, pc = (x+y)^2
            let tn = add_signed(t, pa, false, pb, true);
            *xn = add_signed(x, t, tn, &cx.mag, cx.neg);
            // t = pa + pb ; pc = pc - t (signed) ; y = pc + cy
            let c = limbs::add_n(t, pa, pb);
            debug_assert!(!c);
            let un = add_signed_assign(pc, false, t, true);
            *yn = add_signed(y, pc, un, &cy.mag, cy.neg);
        }
    }
}

/// Single-threaded orbit state; `step` performs Z <- Z^2 + C.
pub struct Stepper<'c> {
    pub x: Fixed,
    pub y: Fixed,
    cx: &'c Fixed,
    cy: &'c Fixed,
    formula: Formula,
    m: Mul,
    pa: Vec<u64>,
    pb: Vec<u64>,
    pc: Vec<u64>,
    s: Vec<u64>,
    d: Vec<u64>,
    t: Vec<u64>,
}

impl<'c> Stepper<'c> {
    pub fn new(cx: &'c Fixed, cy: &'c Fixed, formula: Formula, mode: MulMode, params: Params) -> Self {
        let f = cx.frac();
        assert_eq!(cy.frac(), f);
        let n = f + 1;
        Stepper {
            x: Fixed::zero(f),
            y: Fixed::zero(f),
            cx,
            cy,
            formula,
            m: Mul::new(f, params, mode),
            pa: vec![0; n],
            pb: vec![0; n],
            pc: vec![0; n],
            s: vec![0; n],
            d: vec![0; n],
            t: vec![0; n],
        }
    }

    #[inline]
    pub fn step(&mut self) {
        let (x, y) = (&mut self.x, &mut self.y);
        let m = &mut self.m;
        let mut pa_neg = false;
        
        let pc_neg = match self.formula {
            Formula::SqrSqrMul => {
                m.sqr_mag(&mut self.pa, &x.mag);
                m.sqr_mag(&mut self.pb, &y.mag);
                m.mul_mag(&mut self.pc, &x.mag, &y.mag);
                x.neg != y.neg
            }
            Formula::MulMul => {
                let sn = add_signed(&mut self.s, &x.mag, x.neg, &y.mag, y.neg);
                let dn = add_signed(&mut self.d, &x.mag, x.neg, &y.mag, !y.neg);
                m.mul_mag(&mut self.pa, &self.s, &self.d);
                pa_neg = sn != dn;
                m.mul_mag(&mut self.pc, &x.mag, &y.mag);
                x.neg != y.neg
            }
            Formula::SqrSqrSqr => {
                add_signed(&mut self.s, &x.mag, x.neg, &y.mag, y.neg);
                m.sqr_mag(&mut self.pa, &x.mag);
                m.sqr_mag(&mut self.pb, &y.mag);
                m.sqr_mag(&mut self.pc, &self.s);
                false
            }
        };
        combine(
            self.formula,
            &mut x.mag,
            &mut x.neg,
            &mut y.mag,
            &mut y.neg,
            &self.pa,
            pa_neg,
            &self.pb,
            &mut self.pc,
            pc_neg,
            &mut self.t,
            self.cx,
            self.cy,
        );
    }
}

/// Single-threaded reference orbit starting at Z_0 = 0.
pub fn reference_orbit(cx: &Fixed, cy: &Fixed, cfg: &OrbitConfig) -> Orbit {
    let mut st = Stepper::new(cx, cy, cfg.formula, cfg.mode, cfg.params);
    let r2 = cfg.escape_radius * cfg.escape_radius;
    let mut out = Orbit { points: Vec::with_capacity(if cfg.store { cfg.max_iter } else { 0 }), ..Default::default() };
    let mut it = 0;
    while it < cfg.max_iter {
        if cfg.store {
            out.points.push((st.x.to_floatexp(), st.y.to_floatexp()));
        }
        let (xf, yf) = (st.x.approx_f64(), st.y.approx_f64());
        if xf * xf + yf * yf > r2 {
            out.escaped_at = Some(it);
            break;
        }
        st.step();
        it += 1;
    }
    out.iters = it;
    out.last = (st.x, st.y);
    out
}

// ---------------------------------------------------------------------------
// 3-thread variant

#[derive(Clone, Copy)]
struct P(*mut u64);
unsafe impl Send for P {}
unsafe impl Sync for P {}

#[repr(align(128))]
struct Flag(AtomicU64);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    SqrX,
    SqrY,
    MulXY,
}

const STOP: u64 = u64::MAX;

/// Reference orbit with the products of one iteration spread over threads:
/// SqrSqrMul / SqrSqrSqr: workers compute x^2 and y^2, the main thread x*y or (x+y)^2;
/// MulMul: one worker computes x*y, the main thread (x+y)(x-y) (2 threads total).
/// Workers spin on an atomic epoch counter (no OS sleep in the hot loop).
pub fn reference_orbit_mt(cx: &Fixed, cy: &Fixed, cfg: &OrbitConfig) -> Orbit {
    let f = cx.frac();
    assert_eq!(cy.frac(), f);
    let n = f + 1;
    let mut x = vec![0u64; n];
    let mut y = vec![0u64; n];
    let mut pa = vec![0u64; n];
    let mut pb = vec![0u64; n];
    let mut pc = vec![0u64; n];
    let (xp, yp, pap, pbp, pcp) = (P(x.as_mut_ptr()), P(y.as_mut_ptr()), P(pa.as_mut_ptr()), P(pb.as_mut_ptr()), P(pc.as_mut_ptr()));
    // jobs for the workers: (job, output)
    let jobs: Vec<(Job, P)> = match cfg.formula {
        Formula::SqrSqrMul | Formula::SqrSqrSqr => vec![(Job::SqrX, pap), (Job::SqrY, pbp)],
        Formula::MulMul => vec![(Job::MulXY, pcp)],
    };
    let go: Vec<Flag> = jobs.iter().map(|_| Flag(AtomicU64::new(0))).collect();
    let done: Vec<Flag> = jobs.iter().map(|_| Flag(AtomicU64::new(0))).collect();
    let mut out = Orbit { points: Vec::with_capacity(if cfg.store { cfg.max_iter } else { 0 }), ..Default::default() };
    let (mut xn, mut yn) = (false, false);
    let mut it = 0usize;

    std::thread::scope(|sc| {
        for (w, &(job, outp)) in jobs.iter().enumerate() {
            let go = &go[w];
            let done = &done[w];
            let params = cfg.params;
            let mode = cfg.mode;
            sc.spawn(move || {
                let (xp, yp, outp) = (xp, yp, outp);
                let mut m = Mul::new(f, params, mode);
                let mut last = 0u64;
                loop {
                    let e = loop {
                        let e = go.0.load(Acquire);
                        if e != last {
                            break e;
                        }
                        std::hint::spin_loop();
                    };
                    if e == STOP {
                        break;
                    }
                    // SAFETY: the main thread does not write x, y or this output
                    // between go.store(e) and our done.store(e).
                    unsafe {
                        let xs = core::slice::from_raw_parts(xp.0, n);
                        let ys = core::slice::from_raw_parts(yp.0, n);
                        let o = core::slice::from_raw_parts_mut(outp.0, n);
                        match job {
                            Job::SqrX => m.sqr_mag(o, xs),
                            Job::SqrY => m.sqr_mag(o, ys),
                            Job::MulXY => m.mul_mag(o, xs, ys),
                        }
                    }
                    done.0.store(e, Release);
                    last = e;
                }
            });
        }

        // main thread
        let mut m = Mul::new(f, cfg.params, cfg.mode);
        let mut s = vec![0u64; n];
        let mut d = vec![0u64; n];
        let mut t = vec![0u64; n];
        let mut own = vec![0u64; n];
        let r2 = cfg.escape_radius * cfg.escape_radius;
        let mut epoch = 0u64;
        while it < cfg.max_iter {
            // workers are idle here: exclusive access to x, y, pa, pb, pc
            let (xs, ys) = unsafe { (core::slice::from_raw_parts(xp.0, n), core::slice::from_raw_parts(yp.0, n)) };
            if cfg.store {
                out.points.push((mag_to_floatexp(xs, xn), mag_to_floatexp(ys, yn)));
            }
            let (xf, yf) = (approx_f64(xs, xn), approx_f64(ys, yn));
            if xf * xf + yf * yf > r2 {
                out.escaped_at = Some(it);
                break;
            }
            epoch += 1;
            for g in go.iter() {
                g.0.store(epoch, Release);
            }
            // own product (reads x, y concurrently with the workers)
            let mut own_neg = false;
            match cfg.formula {
                Formula::SqrSqrMul => {
                    m.mul_mag(&mut own, xs, ys);
                    own_neg = xn != yn;
                }
                Formula::SqrSqrSqr => {
                    add_signed(&mut s, xs, xn, ys, yn);
                    m.sqr_mag(&mut own, &s);
                }
                Formula::MulMul => {
                    let sn = add_signed(&mut s, xs, xn, ys, yn);
                    let dn = add_signed(&mut d, xs, xn, ys, !yn);
                    m.mul_mag(&mut own, &s, &d);
                    own_neg = sn != dn;
                }
            }
            for dn in done.iter() {
                while dn.0.load(Acquire) != epoch {
                    std::hint::spin_loop();
                }
            }
            // all workers done: exclusive access again
            unsafe {
                let x = core::slice::from_raw_parts_mut(xp.0, n);
                let y = core::slice::from_raw_parts_mut(yp.0, n);
                let pa = core::slice::from_raw_parts_mut(pap.0, n);
                let pb = core::slice::from_raw_parts_mut(pbp.0, n);
                let pc = core::slice::from_raw_parts_mut(pcp.0, n);
                match cfg.formula {
                    Formula::SqrSqrMul | Formula::SqrSqrSqr => {
                        combine(cfg.formula, x, &mut xn, y, &mut yn, pa, false, pb, &mut own, own_neg, &mut t, cx, cy);
                    }
                    Formula::MulMul => {
                        let pc_neg = xn != yn;
                        combine(cfg.formula, x, &mut xn, y, &mut yn, &own, own_neg, pb, pc, pc_neg, &mut t, cx, cy);
                    }
                }
            }
            it += 1;
        }
        for g in go.iter() {
            g.0.store(STOP, Release);
        }
    });
    out.iters = it;
    out.last = (Fixed { neg: xn, mag: x }, Fixed { neg: yn, mag: y });
    out
}
