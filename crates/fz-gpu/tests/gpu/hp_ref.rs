//! Hochpräzise Test-Referenz (dashu, nur Tests): direkte Iteration der Deep-Formeln als
//! „Wahrheit“, Referenzorbits (optional mit Ball-Periodenstopp, wie K5) im Vertragsformat.

use dashu_base::Abs;
use dashu_float::FBig;
use dashu_float::round::mode::HalfEven;
use dashu_int::ops::{BitTest, UnsignedAbs};
use dashu_int::{IBig, Sign};
use fz_core::{CFexp, FormulaId, Location, ReferenceOrbit};

pub type Hp = FBig<HalfEven, 2>;

pub const R2: f64 = 1e6;

/// Festkomma (IBig / 2^frac_bits) → Hp mit `prec` Bit.
pub fn hp_fixed(v: &IBig, frac_bits: u32, prec: usize) -> Hp {
    Hp::from_parts(v.clone(), -(frac_bits as isize)).with_precision(prec).value()
}

pub fn hp_i(v: i64, prec: usize) -> Hp {
    Hp::from(v).with_precision(prec).value()
}

/// x = m · 2^e, |m| in [0.5, 1)
pub fn to_mant_exp(x: &Hp) -> (f64, i64) {
    let repr = x.repr();
    let sig = repr.significand();
    if sig.is_zero() {
        return (0.0, 0);
    }
    let neg = sig.sign() == Sign::Negative;
    let mag = sig.unsigned_abs();
    let l = mag.bit_len();
    let top: u64 = if l > 64 { u64::try_from(mag >> (l - 64)).unwrap() } else { u64::try_from(mag).unwrap() << (64 - l) };
    let m = top as f64 * (1.0 / 18446744073709551616.0);
    (if neg { -m } else { m }, repr.exponent() as i64 + l as i64)
}

pub fn cfexp_of(x: &Hp, y: &Hp) -> CFexp {
    let (mx, ex) = to_mant_exp(x);
    let (my, ey) = to_mant_exp(y);
    if mx == 0.0 && my == 0.0 {
        return CFexp::ZERO;
    }
    let e = if mx == 0.0 {
        ey
    } else if my == 0.0 {
        ex
    } else {
        ex.max(ey)
    };
    let rx = fz_core::types::ldexp(mx, (ex - e).max(-2000) as i32);
    let ry = fz_core::types::ldexp(my, (ey - e).max(-2000) as i32);
    CFexp::new(rx, ry, e as i32)
}

fn norm_f64(x: &Hp, y: &Hp) -> f64 {
    let (mx, ex) = to_mant_exp(x);
    let (my, ey) = to_mant_exp(y);
    let a = fz_core::types::ldexp(mx, ex.clamp(-3000, 3000) as i32);
    let b = fz_core::types::ldexp(my, ey.clamp(-3000, 3000) as i32);
    a * a + b * b
}

/// Ein direkter Schritt z' = f(z) + c (formeln.md 2.2) in hoher Präzision.
pub fn step(f: FormulaId, x: &Hp, y: &Hp, a: &Hp, b: &Hp) -> (Hp, Hp) {
    use FormulaId as F;
    let two = Hp::from(2);
    let three = Hp::from(3);
    let cpow = |n: u32, x: &Hp, y: &Hp| -> (Hp, Hp) {
        let (mut rx, mut ry) = (x.clone(), y.clone());
        for _ in 1..n {
            let nx = &rx * x - &ry * y;
            let ny = &rx * y + &ry * x;
            rx = nx;
            ry = ny;
        }
        (rx, ry)
    };
    let (nx, ny) = match f {
        F::Mandelbrot => (x.sqr() - y.sqr(), &(x * y) * &two),
        F::Multibrot3 => cpow(3, x, y),
        F::Multibrot4 => cpow(4, x, y),
        F::Multibrot5 => cpow(5, x, y),
        F::Tricorn => (x.sqr() - y.sqr(), -(&(x * y) * &two)),
        F::Tricorn3 => cpow(3, x, &-y.clone()),
        F::BurningShip => (x.sqr() - y.sqr(), -(&(x * y).abs() * &two)),
        F::BurningShip3 => {
            let ax = x.clone().abs();
            let ay = y.clone().abs();
            let re = &(&ax.sqr() * &ax) - &(&(&ax * &y.sqr()) * &three);
            let im = -(&(&(&x.sqr() * &ay) * &three) - &(&ay.sqr() * &ay));
            (re, im)
        }
        F::Celtic => ((x.sqr() - y.sqr()).abs(), &(x * y) * &two),
        F::Buffalo => ((x.sqr() - y.sqr()).abs(), -(&(x * y).abs() * &two)),
        F::PerpendicularMandelbrot => (x.sqr() - y.sqr(), -(&(&x.clone().abs() * y) * &two)),
        F::PerpendicularBurningShip => (x.sqr() - y.sqr(), -(&(x * &y.clone().abs()) * &two)),
        F::Heart => (x.sqr() - y.sqr(), &(&x.clone().abs() * y) * &two),
        F::CelticMandelbar => ((x.sqr() - y.sqr()).abs(), -(&(x * y) * &two)),
        F::PerpendicularCeltic => ((x.sqr() - y.sqr()).abs(), -(&(&x.clone().abs() * y) * &two)),
        _ => unreachable!(),
    };
    (nx + a, ny + b)
}

/// Direkte Iteration: Fluchtiteration n oder `None` (innen).
pub fn direct_n(f: FormulaId, a: &Hp, b: &Hp, maxiter: u64) -> Option<u64> {
    let prec = a.precision().max(b.precision());
    let mut x = hp_i(0, prec);
    let mut y = hp_i(0, prec);
    for n in 1..=maxiter {
        let (nx, ny) = step(f, &x, &y, a, b);
        x = nx;
        y = ny;
        if norm_f64(&x, &y) > R2 {
            return Some(n);
        }
    }
    None
}

/// Pixel (x, y) eines Bildes w×h als Hp-Punkt (exakt: Mitte + Versatz in Festkomma).
pub fn pixel_hp(loc: &Location, x: f64, y: f64, w: u32, h: u32, prec: usize) -> (Hp, Hp) {
    let (re, im) = loc.pixel_point(x, y, w, h);
    (hp_fixed(&re, loc.frac_bits, prec), hp_fixed(&im, loc.frac_bits, prec))
}

/// Komplexe Zahl als (f64-Mantissen, gemeinsamer Exponent) für dZ/dc im Ball-Test.
#[derive(Clone, Copy)]
struct Cfe(f64, f64, i64);

impl Cfe {
    fn norm(self) -> Cfe {
        let a = self.0.abs().max(self.1.abs());
        if a == 0.0 {
            return Cfe(0.0, 0.0, 0);
        }
        let (_, e) = fz_core::types::frexp(a);
        Cfe(fz_core::types::ldexp(self.0, -e), fz_core::types::ldexp(self.1, -e), self.2 + e as i64)
    }
    fn log2_abs(self) -> f64 {
        let a = (self.0 * self.0 + self.1 * self.1).sqrt();
        if a == 0.0 { f64::NEG_INFINITY } else { a.log2() + self.2 as f64 }
    }
}

/// Referenzorbit Z_0 = 0, Z_{n+1} = f(Z_n) + C bis zur Flucht oder `maxiter`.
/// `ball_radius_log2`: Ball-Periodenstopp (nur Mandelbrot): Ende beim ersten n mit
/// |Z_n| < r·|dZ_n/dc|; der Orbit endet dann mit Z_n (period = None, Rebasing bei len − 1).
pub fn reference_orbit(f: FormulaId, loc: &Location, maxiter: u64, ball_radius_log2: Option<f64>) -> ReferenceOrbit {
    let prec = (loc.frac_bits as usize).max(64) + 32;
    let a = hp_fixed(&loc.center_re, loc.frac_bits, prec);
    let b = hp_fixed(&loc.center_im, loc.frac_bits, prec);
    let mut x = hp_i(0, prec);
    let mut y = hp_i(0, prec);
    let mut z = vec![CFexp::ZERO];
    let mut dz = Cfe(0.0, 0.0, 0);
    let mut escaped_at = None;
    let (mut mx, mut mn) = (f64::NEG_INFINITY, f64::INFINITY);
    for n in 1..=maxiter {
        if ball_radius_log2.is_some() {
            // dZ_{n} = 2 Z_{n-1} dZ_{n-1} + 1
            let zl = z.last().copied().unwrap();
            let (zr, zi) = (zl.re, zl.im);
            let re = 2.0 * (zr * dz.0 - zi * dz.1);
            let im = 2.0 * (zr * dz.1 + zi * dz.0);
            let e = zl.exp as i64 + dz.2;
            // + 1 (Exponent angleichen)
            let one = fz_core::types::ldexp(1.0, (-e).clamp(-3000, 3000) as i32);
            dz = Cfe(re + if e > 3000 { 0.0 } else { one }, im, e).norm();
            if zl.is_zero() {
                dz = Cfe(1.0, 0.0, 0).norm();
            }
        }
        let (nx, ny) = step(f, &x, &y, &a, &b);
        x = nx;
        y = ny;
        let c = cfexp_of(&x, &y);
        let l = c.log2_abs();
        mx = mx.max(l);
        mn = mn.min(l);
        z.push(c);
        if norm_f64(&x, &y) > R2 {
            escaped_at = Some(n as u32);
            break;
        }
        if let Some(r) = ball_radius_log2
            && n > 1 && l < r + dz.log2_abs() {
                break;
            }
    }
    let z = z.into_iter().map(fz_core::OrbitZ::from).collect();
    ReferenceOrbit { formula: f, z, period: None, escaped_at, ref_offset: CFexp::ZERO, max_log2: mx, min_log2: mn, cycle: None }
}

/// Sucht einen Randpunkt: Gitter g×g über die Ansicht, das entkommene Gitterpixel mit der größten
/// Iterationszahl wird neue Mitte, Zoom ×16. Liefert die Orte bei den gewünschten Zooms (log2).
pub fn find_boundary(f: FormulaId, zooms_log2: &[f64], g: u32, maxiter: impl Fn(f64) -> u64) -> Vec<(Location, u64)> {
    let mut loc = Location::default_for(f);
    loc.julia = None;
    let mut out = Vec::new();
    let mut targets: Vec<f64> = zooms_log2.to_vec();
    targets.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut z = loc.zoom_log2;
    let mut best_n = 0;
    for t in targets {
        loop {
            // Gitter über die aktuelle Ansicht, bestes entkommenes Pixel wird Mitte
            let mi = maxiter(z);
            loc.zoom_log2 = z;
            loc.ensure_precision(g);
            let prec = (z.max(0.0) as usize) + 96;
            let mut best: Option<(u64, u32, u32)> = None;
            let mut all: Vec<(u64, u32, u32)> = Vec::new();
            for j in 0..g {
                for i in 0..g {
                    let n = if z < 36.0 {
                        let p = crate::cpu_ref::pixel_point(&loc, i, j, g, g);
                        let mut zz = crate::cpu_ref::C::new(0.0, 0.0);
                        let mut r = None;
                        for n in 1..=mi {
                            zz = crate::cpu_ref::deep_step(f, zz, p);
                            if zz.re * zz.re + zz.im * zz.im > R2 {
                                r = Some(n);
                                break;
                            }
                        }
                        r
                    } else {
                        let (a, b) = pixel_hp(&loc, i as f64, j as f64, g, g, prec);
                        direct_n(f, &a, &b, mi)
                    };
                    if let Some(n) = n {
                        all.push((n, i, j));
                        if best.is_none_or(|bb| n > bb.0) {
                            best = Some((n, i, j));
                        }
                    }
                }
            }
            if z >= t - 1e-9 && all.len() > 4 {
                // letzte Stufe: Punkt mit dem 75-%-Quantil von n (glatter Fluchtbereich am Rand,
                // weniger chaotisch als das Maximum)
                all.sort();
                best = Some(all[all.len() * 3 / 4]);
            }
            if let Some((n, i, j)) = best {
                loc.center_on_pixel(i as f64 + 0.5, j as f64 + 0.5, g, g);
                best_n = n;
            }
            if z >= t - 1e-9 {
                break;
            }
            z = (z + 2.0).min(t);
        }
        loc.zoom_log2 = t;
        out.push((loc.clone(), best_n));
    }
    out
}

/// diffabs(A, a) = |A + a| − |A| (formeln.md 2.1) in hoher Präzision.
pub fn diffabs(big: &Hp, a: &Hp) -> Hp {
    let s = big + a;
    let zero = Hp::ZERO;
    if *big >= zero {
        if s >= zero { a.clone() } else { -(&(big + big) + a) }
    } else if s > zero {
        &(big + big) + a
    } else {
        -a.clone()
    }
}

/// Hp als Zahl für die Formel-IR von fz-gpu.
#[derive(Clone)]
pub struct H(pub Hp);

impl fz_gpu::internals::IrNum for H {
    fn konst(v: f64, like: &Self) -> Self {
        H(Hp::try_from(v).unwrap().with_precision(like.0.precision().max(8)).value())
    }
    fn add(&self, o: &Self) -> Self {
        H(&self.0 + &o.0)
    }
    fn sub(&self, o: &Self) -> Self {
        H(&self.0 - &o.0)
    }
    fn mul(&self, o: &Self) -> Self {
        H(&self.0 * &o.0)
    }
    fn neg(&self) -> Self {
        H(-self.0.clone())
    }
    fn abs(&self) -> Self {
        H(self.0.clone().abs())
    }
    fn diffabs(&self, a: &Self) -> Self {
        H(diffabs(&self.0, &a.0))
    }
}

/// Perturbation mit Rebasing (formeln.md 2.3) mit der Formel-IR, in der Präzision von `a`
/// (Orbit und δc vorher auf diese Präzision runden). Für den Präzisions-Chaos-Test.
pub fn perturbed_n(f: FormulaId, orbit: &[(Hp, Hp)], a: &Hp, b: &Hp, maxiter: u64) -> Option<u64> {
    let prec = a.precision();
    let mut x = H(hp_i(0, prec));
    let mut y = H(hp_i(0, prec));
    let (ha, hb) = (H(a.clone()), H(b.clone()));
    let mut m = 0usize;
    let last = orbit.len() - 1;
    for n in 1..=maxiter {
        let (zx, zy) = &orbit[m];
        let (nx, ny) = fz_gpu::internals::eval_delta(f, &H(zx.clone()), &H(zy.clone()), &x, &y, &ha, &hb).expect("Deep-Formel");
        x = nx;
        y = ny;
        m += 1;
        let (zx, zy) = &orbit[m];
        let fx = zx + &x.0;
        let fy = zy + &y.0;
        let nz = norm_f64(&fx, &fy);
        if nz > R2 {
            return Some(n);
        }
        if m == last || nz < norm_f64(&x.0, &y.0) {
            x = H(fx);
            y = H(fy);
            m = 0;
        }
    }
    None
}

/// Perturbation mit auf `bits` gerundetem Orbit und δc.
pub fn perturbed_n_bits(f: FormulaId, orbit: &[(Hp, Hp)], a: &Hp, b: &Hp, maxiter: u64, bits: usize) -> Option<u64> {
    let o: Vec<(Hp, Hp)> = orbit.iter().map(|(u, v)| (u.clone().with_precision(bits).value(), v.clone().with_precision(bits).value())).collect();
    perturbed_n(f, &o, &a.clone().with_precision(bits).value(), &b.clone().with_precision(bits).value(), maxiter)
}

/// Referenzorbit als Hp-Werte (für [`perturbed_n`]).
pub fn orbit_hp(f: FormulaId, loc: &Location, maxiter: u64) -> Vec<(Hp, Hp)> {
    let prec = (loc.frac_bits as usize).max(64) + 32;
    let a = hp_fixed(&loc.center_re, loc.frac_bits, prec);
    let b = hp_fixed(&loc.center_im, loc.frac_bits, prec);
    let mut v = vec![(hp_i(0, prec), hp_i(0, prec))];
    for _ in 0..maxiter {
        let (x, y) = v.last().unwrap();
        let (nx, ny) = step(f, x, y, &a, &b);
        let esc = norm_f64(&nx, &ny) > R2;
        v.push((nx, ny));
        if esc {
            break;
        }
    }
    v
}

/// Wie [`perturbed_n_bits`], dazu nach jedem Schritt relatives Rauschen ±2^-bits auf δz
/// (Modell für die Rundung der GPU-Arithmetik). `seed` wählt die Rauschfolge.
pub fn perturbed_n_noisy(f: FormulaId, orbit: &[(Hp, Hp)], a: &Hp, b: &Hp, maxiter: u64, bits: usize, seed: u64) -> Option<u64> {
    let o: Vec<(Hp, Hp)> = orbit.iter().map(|(u, v)| (u.clone().with_precision(bits + 16).value(), v.clone().with_precision(bits + 16).value())).collect();
    let prec = bits + 16;
    let a = a.clone().with_precision(prec).value();
    let b = b.clone().with_precision(prec).value();
    let mut rng = seed | 1;
    let mut noise = |v: &Hp| -> Hp {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let k = (rng >> 40) as i64 - (1 << 23);
        let d = Hp::from_parts(IBig::from(k), -(bits as isize) - 23).with_precision(prec).value();
        v + &(v * &d)
    };
    let mut x = H(hp_i(0, prec));
    let mut y = H(hp_i(0, prec));
    let (ha, hb) = (H(a.clone()), H(b.clone()));
    let mut m = 0usize;
    let last = o.len() - 1;
    for n in 1..=maxiter {
        let (zx, zy) = &o[m];
        let (nx, ny) = fz_gpu::internals::eval_delta(f, &H(zx.clone()), &H(zy.clone()), &x, &y, &ha, &hb).expect("Deep-Formel");
        x = H(noise(&nx.0));
        y = H(noise(&ny.0));
        m += 1;
        let (zx, zy) = &o[m];
        let fx = zx + &x.0;
        let fy = zy + &y.0;
        let nz = norm_f64(&fx, &fy);
        if nz > R2 {
            return Some(n);
        }
        if m == last || nz < norm_f64(&x.0, &y.0) {
            x = H(fx);
            y = H(fy);
            m = 0;
        }
    }
    None
}
