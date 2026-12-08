//! Kleine, unabhängige f64-Referenz der direkten Iteration aller Formeln (formeln.md 1–3),
//! nur für die Kreuztests. Ergebnis als [`Px`].

use fz_core::{FormulaId, Location};

use crate::common::Px;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C {
    pub re: f64,
    pub im: f64,
}

impl C {
    pub const fn new(re: f64, im: f64) -> C {
        C { re, im }
    }
    fn add(self, o: C) -> C {
        C::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: C) -> C {
        C::new(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: C) -> C {
        C::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    fn scale(self, k: f64) -> C {
        C::new(self.re * k, self.im * k)
    }
    fn norm(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    fn div(self, o: C) -> C {
        let d = o.norm();
        C::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
    fn sqr(self) -> C {
        self.mul(self)
    }
    fn powi(self, n: u32) -> C {
        let mut r = C::new(1.0, 0.0);
        for _ in 0..n {
            r = r.mul(self);
        }
        r
    }
    fn exp(self) -> C {
        let e = self.re.exp();
        C::new(e * self.im.cos(), e * self.im.sin())
    }
    fn ln(self) -> C {
        C::new(0.5 * self.norm().ln(), self.im.atan2(self.re))
    }
    fn sin(self) -> C {
        C::new(self.re.sin() * self.im.cosh(), self.re.cos() * self.im.sinh())
    }
    fn cos(self) -> C {
        C::new(self.re.cos() * self.im.cosh(), -self.re.sin() * self.im.sinh())
    }
    fn cosh(self) -> C {
        C::new(self.re.cosh() * self.im.cos(), self.re.sinh() * self.im.sin())
    }
    fn finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
}

/// Punkt unter Pixel (x, y) eines Bildes w×h (location.rs), in f64.
pub fn pixel_point(loc: &Location, x: u32, y: u32, w: u32, h: u32) -> C {
    let (cr, ci) = loc.center_f64();
    let s = loc.spacing(h).to_f64();
    let (c, sn) = loc.rotation_cos_sin();
    let dx = (x as f64 + 0.5 - w as f64 / 2.0) * s;
    let dy = (h as f64 / 2.0 - (y as f64 + 0.5)) * s;
    C::new(cr + dx * c - dy * sn, ci + dx * sn + dy * c)
}

/// Direkte Iteration einer Deep-Formel: z' = f(z) + c.
pub fn deep_step(f: FormulaId, z: C, c: C) -> C {
    use FormulaId as F;
    let (x, y) = (z.re, z.im);
    let r = match f {
        F::Mandelbrot => z.sqr(),
        F::Multibrot3 => z.powi(3),
        F::Multibrot4 => z.powi(4),
        F::Multibrot5 => z.powi(5),
        F::Tricorn => C::new(x, -y).sqr(),
        F::Tricorn3 => C::new(x, -y).powi(3),
        F::BurningShip => C::new(x * x - y * y, -2.0 * (x * y).abs()),
        F::BurningShip3 => {
            let (ax, ay) = (x.abs(), y.abs());
            C::new(ax * ax * ax - 3.0 * ax * y * y, -(3.0 * x * x * ay - ay * ay * ay))
        }
        F::Celtic => C::new((x * x - y * y).abs(), 2.0 * x * y),
        F::Buffalo => C::new((x * x - y * y).abs(), -2.0 * (x * y).abs()),
        F::PerpendicularMandelbrot => C::new(x * x - y * y, -2.0 * x.abs() * y),
        F::PerpendicularBurningShip => C::new(x * x - y * y, -2.0 * x * y.abs()),
        F::Heart => C::new(x * x - y * y, 2.0 * x.abs() * y),
        F::CelticMandelbar => C::new((x * x - y * y).abs(), -2.0 * x * y),
        F::PerpendicularCeltic => C::new((x * x - y * y).abs(), -2.0 * x.abs() * y),
        _ => unreachable!(),
    };
    r.add(c)
}

fn smooth(z: C, r: f64, d: f64) -> f64 {
    if d <= 1.0 {
        return 0.0;
    }
    1.0 - ((0.5 * z.norm().ln()) / r.ln()).ln() / d.ln()
}

fn escaped(n: u64, frac: f64) -> Px {
    Px { kind: 0, n, frac, root: 0, de: 0.0 }
}

fn interior(maxit: u64) -> Px {
    Px { kind: 1, n: maxit, frac: 0.0, root: 0, de: 0.0 }
}

fn converged(n: u64, frac: f64, root: u32) -> Px {
    Px { kind: 2, n, frac, root, de: 0.0 }
}

fn nearest(z: C, roots: &[C]) -> u32 {
    let mut best = 0;
    let mut bd = f64::INFINITY;
    for (i, r) in roots.iter().enumerate() {
        let d = z.sub(*r).norm();
        if d < bd {
            bd = d;
            best = i as u32;
        }
    }
    best
}

/// Referenzpixel (f64) einer Formel an Punkt p.
pub fn pixel(loc: &Location, p: C) -> Px {
    use FormulaId as F;
    let f = loc.formula;
    let info = f.info();
    let maxit = loc.max_iter;
    let julia = loc.julia.filter(|_| info.julia_capable);
    let jk = loc.julia.unwrap_or(info.default_julia);
    let k = C::new(jk.0, jk.1);
    let prm = loc.params;
    let r = info.bailout;
    let d = info.degree;
    // Escape-Schleife (1.2) mit Test-, Schritt- und Glättungsfunktion
    let esc_loop = |mut z: C, mut aux: C, c: C, test: &dyn Fn(C) -> bool, smooth_on: bool, step: &dyn Fn(C, C, C) -> (C, C), rr: f64, dd: f64| -> Px {
        let mut n = 0u64;
        loop {
            if test(z) {
                return escaped(n, if smooth_on { smooth(z, rr, dd) } else { 0.0 });
            }
            if n == maxit {
                return interior(maxit);
            }
            let (zn, an) = step(z, aux, c);
            z = zn;
            aux = an;
            n += 1;
        }
    };
    let norm_test = move |z: C| z.norm() > r * r;
    // Konvergenz-Schleife (1.3)
    let conv_loop = |mut z: C, step: &dyn Fn(C) -> Option<C>, roots: &dyn Fn(C) -> u32, lim: f64| -> Px {
        let eps = 1e-9;
        let mut n = 0u64;
        loop {
            if n == maxit {
                return interior(maxit);
            }
            let Some(zn) = step(z) else { return interior(maxit) };
            let dd = zn.sub(z).norm().sqrt();
            z = zn;
            n += 1;
            if dd < eps {
                let fr = 1.0 - ((dd.max(1e-300).ln() / f64::ln(eps)).log2()).clamp(0.0, 1.0);
                return converged(n, fr, roots(z));
            }
            if !z.finite() || z.norm() > lim * lim {
                return escaped(n, 0.0);
            }
        }
    };
    let one = C::new(1.0, 0.0);
    match f {
        _ if info.path == fz_core::ComputePath::Deep => {
            let (z0, c) = match julia {
                Some(_) => (p, k),
                None => (C::new(0.0, 0.0), p),
            };
            esc_loop(z0, z0, c, &norm_test, true, &|z, a, c| (deep_step(f, z, c), a), r, d)
        }
        F::Newton3 | F::Halley3 => {
            let s3 = 3f64.sqrt() / 2.0;
            let roots = [one, C::new(-0.5, s3), C::new(-0.5, -s3)];
            let step = |z: C| -> Option<C> {
                if f == F::Newton3 {
                    let den = z.sqr().scale(3.0);
                    if den.norm() == 0.0 { None } else { Some(z.powi(3).scale(2.0).add(one).div(den)) }
                } else {
                    let z3 = z.powi(3);
                    let den = z3.scale(2.0).add(one);
                    if den.norm() == 0.0 { None } else { Some(z.mul(z3.add(C::new(2.0, 0.0))).div(den)) }
                }
            };
            conv_loop(p, &step, &|z| nearest(z, &roots), 1e10)
        }
        F::Newton4 => {
            let roots = [one, C::new(0.0, 1.0), C::new(-1.0, 0.0), C::new(0.0, -1.0)];
            let step = |z: C| {
                let den = z.powi(3).scale(4.0);
                if den.norm() == 0.0 { None } else { Some(z.sub(z.powi(4).sub(one).div(den))) }
            };
            conv_loop(p, &step, &|z| nearest(z, &roots), 1e10)
        }
        F::Newton5 => {
            let roots: Vec<C> = (0..5)
                .map(|k| {
                    let t = 2.0 * std::f64::consts::PI * k as f64 / 5.0;
                    C::new(t.cos(), t.sin())
                })
                .collect();
            let step = |z: C| {
                let den = z.powi(4).scale(5.0);
                if den.norm() == 0.0 { None } else { Some(z.sub(z.powi(5).sub(one).div(den))) }
            };
            conv_loop(p, &step, &|z| nearest(z, &roots), 1e10)
        }
        F::NewtonCycle => {
            let roots = [
                C::new(-1.769292354238631, 0.0),
                C::new(0.884646177119316, 0.589742805022206),
                C::new(0.884646177119316, -0.589742805022206),
            ];
            let step = |z: C| {
                let den = z.sqr().scale(3.0).sub(C::new(2.0, 0.0));
                if den.norm() == 0.0 {
                    None
                } else {
                    Some(z.sub(z.powi(3).sub(z.scale(2.0)).add(C::new(2.0, 0.0)).div(den)))
                }
            };
            conv_loop(p, &step, &|z| nearest(z, &roots), 1e10)
        }
        F::Newton8 => {
            let s = std::f64::consts::SQRT_2;
            let roots = [
                one,
                C::new(0.0, 1.0),
                C::new(-1.0, 0.0),
                C::new(0.0, -1.0),
                C::new(s, s),
                C::new(-s, s),
                C::new(-s, -s),
                C::new(s, -s),
            ];
            let step = |z: C| {
                let pz = z.powi(8).add(z.powi(4).scale(15.0)).sub(C::new(16.0, 0.0));
                let den = z.powi(7).scale(8.0).add(z.powi(3).scale(60.0));
                if den.norm() == 0.0 { None } else { Some(z.sub(pz.div(den))) }
            };
            conv_loop(p, &step, &|z| nearest(z, &roots), 1e10)
        }
        F::NewtonSin => {
            let step = |z: C| {
                let den = z.cos();
                if den.norm() == 0.0 { None } else { Some(z.sub(z.sin().div(den))) }
            };
            let root = |z: C| ((z.re / std::f64::consts::PI).round() as i64).rem_euclid(8) as u32;
            conv_loop(p, &step, &root, 1e10)
        }
        F::Nova => {
            let (z0, c) = match julia {
                Some(_) => (p, k),
                None => (one, p),
            };
            let rr = C::new(prm[0], prm[1]);
            let step = move |z: C| {
                let den = z.sqr().scale(3.0);
                if den.norm() == 0.0 { None } else { Some(z.sub(rr.mul(z.powi(3).sub(one).div(den))).add(c)) }
            };
            conv_loop(z0, &step, &|_| 0, 1e6)
        }
        F::Magnet1 | F::Magnet2 => {
            let (mut z, c) = match julia {
                Some(_) => (p, k),
                None => (C::new(0.0, 0.0), p),
            };
            let mut n = 0u64;
            loop {
                if z.norm() > r * r {
                    return escaped(n, smooth(z, r, d));
                }
                if z.sub(one).norm() < 1e-8 {
                    return converged(n, 0.0, 0);
                }
                if n == maxit {
                    return interior(maxit);
                }
                let (num, den) = if f == F::Magnet1 {
                    (z.sqr().add(c).sub(one), z.scale(2.0).add(c).sub(C::new(2.0, 0.0)))
                } else {
                    let c1 = c.sub(one);
                    let c2 = c.sub(C::new(2.0, 0.0));
                    let c12 = c1.mul(c2);
                    (z.powi(3).add(c1.mul(z).scale(3.0)).add(c12), z.sqr().scale(3.0).add(c2.mul(z).scale(3.0)).add(c12).add(one))
                };
                if den.norm() == 0.0 {
                    return interior(maxit);
                }
                z = num.div(den).sqr();
                n += 1;
            }
        }
        F::Phoenix => {
            let (z0, c) = match julia {
                Some(_) => (p, k),
                None => (C::new(0.0, 0.0), p),
            };
            let pp = C::new(prm[0], prm[1]);
            esc_loop(z0, C::new(0.0, 0.0), c, &norm_test, true, &|z, a, c| (z.sqr().add(c).add(pp.mul(a)), z), r, d)
        }
        F::Lambda => {
            let (z0, c) = match julia {
                Some(_) => (p, k),
                None => (C::new(0.5, 0.0), p),
            };
            esc_loop(z0, z0, c, &norm_test, true, &|z, a, c| (c.mul(z.mul(one.sub(z))), a), r, d)
        }
        F::Sine | F::Exp | F::Cosh => {
            let z00 = if f == F::Sine { C::new(std::f64::consts::FRAC_PI_2, 0.0) } else { C::new(0.0, 0.0) };
            let (z0, c) = match julia {
                Some(_) => (p, k),
                None => (z00, p),
            };
            let test: &dyn Fn(C) -> bool = match f {
                F::Sine => &|z: C| z.im.abs() > 50.0,
                F::Exp => &|z: C| z.re > 50.0,
                _ => &|z: C| z.re.abs() > 50.0,
            };
            let step: &dyn Fn(C, C, C) -> (C, C) = match f {
                F::Sine => &|z: C, a, c: C| (c.mul(z.sin()), a),
                F::Exp => &|z: C, a, c: C| (c.mul(z.exp()), a),
                _ => &|z: C, a, c: C| (z.cosh().add(c), a),
            };
            esc_loop(z0, z0, c, test, false, step, r, d)
        }
        F::Tetration => {
            if p.norm() == 0.0 {
                return interior(maxit);
            }
            let l = p.ln();
            let test = move |z: C| z.norm() > 1e20 || z.mul(l).re > 50.0;
            esc_loop(one, one, p, &test, false, &|z, a, _| (z.mul(l).exp(), a), r, d)
        }
        F::Manowar => {
            let (z0, c) = match julia {
                Some(_) => (p, k),
                None => (C::new(0.0, 0.0), p),
            };
            esc_loop(z0, C::new(0.0, 0.0), c, &norm_test, true, &|z, a, c| (z.sqr().add(a).add(c), z), r, d)
        }
        F::Spider => esc_loop(C::new(0.0, 0.0), p, p, &norm_test, true, &|z, a, _| {
            let zn = z.sqr().add(a);
            (zn, a.scale(0.5).add(zn))
        }, r, d),
        // P4-C3: Fibonacci-Formeln (a = z_{n−1})
        F::FibonacciMandelbrot | F::FibonacciCeltic => {
            let (z0, a0, c) = match julia {
                Some(_) => (p, p, k),
                None => (C::new(prm[0], 0.0), C::new(prm[1], 0.0), p),
            };
            let celtic = f == F::FibonacciCeltic;
            esc_loop(z0, a0, c, &norm_test, true, &move |z: C, a: C, c: C| {
                let pr = z.mul(a);
                let pr = if celtic { C::new(pr.re.abs(), pr.im) } else { pr };
                (pr.add(c), z)
            }, r, d)
        }
        F::Glynn => {
            let e = prm[0];
            esc_loop(p, p, k, &norm_test, true, &|z, a, c| {
                if z.norm() == 0.0 { (c, a) } else { (z.ln().scale(e).exp().add(c), a) }
            }, r, e)
        }
        F::Collatz => {
            let test = |z: C| z.im.abs() > 20.0 || z.norm() > 1e8;
            esc_loop(p, p, p, &test, false, &|z, a, _| {
                let t = C::new(2.0, 0.0).add(z.scale(7.0)).sub(C::new(2.0, 0.0).add(z.scale(5.0)).mul(z.scale(std::f64::consts::PI).cos()));
                (t.scale(0.25), a)
            }, r, d)
        }
        F::Barnsley1 | F::Barnsley2 | F::Barnsley3 => {
            let c = if julia.is_some() { k } else { p };
            let step = move |z: C, a: C, c: C| -> (C, C) {
                let zn = match f {
                    F::Barnsley1 => {
                        if z.re >= 0.0 { z.sub(one).mul(c) } else { z.add(one).mul(c) }
                    }
                    F::Barnsley2 => {
                        if z.re * c.im + c.re * z.im >= 0.0 { z.sub(one).mul(c) } else { z.add(one).mul(c) }
                    }
                    _ => {
                        let mut t = z.sqr().sub(one);
                        if z.re <= 0.0 {
                            t = t.add(c.scale(z.re));
                        }
                        t
                    }
                };
                (zn, a)
            };
            esc_loop(p, p, c, &|z: C| z.norm() > 4.0, false, &step, r, d)
        }
        F::Sierpinski => esc_loop(p, p, p, &|z: C| z.norm() > 127.0, false, &|z, a, _| {
            let zn = if z.im > 0.5 {
                C::new(2.0 * z.re, 2.0 * z.im - 1.0)
            } else if z.re > 0.5 {
                C::new(2.0 * z.re - 1.0, 2.0 * z.im)
            } else {
                z.scale(2.0)
            };
            (zn, a)
        }, r, d),
        F::Lyapunov => {
            let seq: Vec<bool> = loc.lyapunov_seq.chars().map(|c| c == 'B' || c == 'b').collect();
            let seq = if seq.is_empty() { vec![false, true] } else { seq };
            let (a, b) = (p.re, p.im);
            let rr = |k: usize| if seq[k % seq.len()] { b } else { a };
            let mut x = 0.5;
            for k in 0..50 {
                x = rr(k) * x * (1.0 - x);
            }
            let nn = maxit as usize;
            let mut sum = 0.0;
            let mut lam = None;
            for k in 0..nn {
                let r = rr(k);
                x = r * x * (1.0 - x);
                sum += (r * (1.0 - 2.0 * x)).abs().max(1e-30).ln();
                if !x.is_finite() || x.abs() > 1e10 {
                    lam = Some(10.0);
                    break;
                }
            }
            let lam = lam.unwrap_or(sum / nn as f64);
            Px { kind: 3, n: maxit, frac: 0.0, root: 0, de: lam }
        }
        F::InverseMandelbrot => {
            if p.norm() == 0.0 {
                return escaped(0, 0.0);
            }
            let c = one.div(p);
            esc_loop(C::new(0.0, 0.0), one, c, &norm_test, true, &|z, a, c| (z.sqr().add(c), a), r, d)
        }
        // P4-C4: Formel-Labor (formeln.md §3)
        F::PoleMandelbrot | F::MagnetPower | F::NewtonHybrid | F::TwistMandelbrot => {
            let (mut z, c) = match julia {
                Some(_) => (p, k),
                None if f == F::PoleMandelbrot => {
                    // kritischer Punkt: Nullstelle von 2z(z − p)² − ε nahe p + √(ε/(2p))
                    let pp = C::new(prm[1], prm[2]);
                    let q = C::new(prm[0], 0.0).div(pp.scale(2.0));
                    let (m, a) = (q.norm().sqrt().sqrt(), 0.5 * q.im.atan2(q.re));
                    let mut z = pp.add(C::new(m * a.cos(), m * a.sin()));
                    for _ in 0..60 {
                        let w = z.sub(pp);
                        let h = z.mul(w.sqr()).scale(2.0).sub(C::new(prm[0], 0.0));
                        let dh = w.mul(z.scale(3.0).sub(pp)).scale(2.0);
                        if dh.norm() == 0.0 {
                            break;
                        }
                        z = z.sub(h.div(dh));
                    }
                    (z, p)
                }
                None => (C::new(0.0, 0.0), p),
            };
            let deg = f.effective_degree(&loc.params);
            let mut n = 0u64;
            loop {
                if z.norm().is_nan() || z.norm() > r * r {
                    return escaped(n, smooth(z, r, deg));
                }
                if f == F::MagnetPower && z.sub(one).norm() < 1e-8 {
                    return converged(n, 0.0, 0);
                }
                if n == maxit {
                    return interior(maxit);
                }
                z = match f {
                    F::PoleMandelbrot => z.sqr().add(c).add(C::new(prm[0], 0.0).div(z.sub(C::new(prm[1], prm[2])))),
                    F::MagnetPower => {
                        let den = z.scale(2.0).add(c).sub(C::new(2.0, 0.0));
                        if den.norm() == 0.0 {
                            return interior(maxit);
                        }
                        let g = z.sqr().add(c).sub(one).div(den);
                        let b = prm[0];
                        if b == b.round() {
                            g.powi(b as u32)
                        } else if g.norm() == 0.0 {
                            g
                        } else {
                            g.ln().scale(b).exp()
                        }
                    }
                    F::NewtonHybrid => {
                        let sched: &[bool] = match prm[1].round() as i64 {
                            1 => &[false, true, true],
                            2 => &[false, false, true],
                            _ => &[false, true],
                        };
                        if sched[(n % sched.len() as u64) as usize] {
                            if z.norm() == 0.0 {
                                return escaped(n, 0.0);
                            }
                            let m = (prm[0].round() as i64).clamp(3, 5) as u32;
                            let mf = m as f64;
                            z.scale((mf - 1.0) / mf).add(one.div(z.powi(m - 1)).scale(1.0 / mf))
                        } else {
                            z.sqr().add(c)
                        }
                    }
                    _ => {
                        let q = z.norm();
                        let ph = if prm[1] >= 0.5 { prm[0] / (1.0 + q) } else { prm[0] * q };
                        z.sqr().mul(C::new(ph.cos(), ph.sin())).add(c)
                    }
                };
                n += 1;
            }
        }
        _ => unreachable!("{f:?}"),
    }
}

/// Distanzschätzung (2.4) direkt in f64 für Mandelbrot/Multibrot (Parameterebene).
pub fn de_pixel(loc: &Location, p: C, spacing: f64) -> Option<f64> {
    let d = match loc.formula {
        FormulaId::Mandelbrot => 2,
        FormulaId::Multibrot3 => 3,
        FormulaId::Multibrot4 => 4,
        FormulaId::Multibrot5 => 5,
        _ => return None,
    };
    let mut z = C::new(0.0, 0.0);
    let mut dz = C::new(0.0, 0.0);
    for _ in 0..loc.max_iter {
        if z.norm() > 1e6 {
            let az = z.norm().sqrt();
            return Some(az * az.ln() / dz.norm().sqrt() / spacing);
        }
        dz = z.powi(d - 1).mul(dz).scale(d as f64).add(C::new(1.0, 0.0));
        z = deep_step(loc.formula, z, p);
    }
    None
}
