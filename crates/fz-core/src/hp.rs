//! Hochpräzision für den Deep-Weg: Referenzpunkte und die direkte Iteration aller
//! Deep-Formeln in Festkomma (`fz_num::Fixed`).
//!
//! - Die zehn quadratischen Formeln (Mandelbrot, Tricorn, Burning Ship, Celtic, …) laufen über
//!   den schnellen Orbit aus `fz_num::orbit` (K1, Formel V3; ab ≈ 1 kBit mehrthreadig, bis zu
//!   „physische Kerne − 1“ Threads, kalibriert und angepasst nach P5-2).
//! - Multibrot 3–5, Tricorn 3 und Burning Ship 3 laufen über einen allgemeinen, einthreadigen
//!   Schrittmacher ([`GenericStepper`]).
//!
//! Herleitung: `docs/herleitung/referenzorbit-perioden-newton.md`.

use crate::formula::FormulaId;
use crate::location::{Location, fixed_pair_to_cfexp};
use crate::types::{CFexp, OrbitZ};
use dashu_int::IBig;
use fz_num::fixed::{Fixed, Mul, MulMode, limbs_for_bits};
use fz_num::floatexp::{FloatExp, Real};
use fz_num::mul::Params;
use fz_num::orbit::{OrbitConfig, OrbitEnd, QuadRule, Threads, quad_orbit};

/// Hochgenauer Punkt der komplexen Ebene: Wert = `re / 2^frac_bits + i·im / 2^frac_bits`
/// (gleiche Konvention wie die Mitte in [`Location`]).
#[derive(Clone, Debug, PartialEq)]
pub struct RefPoint {
    pub re: IBig,
    pub im: IBig,
    pub frac_bits: u32,
}

impl RefPoint {
    /// Die Bildmitte eines Orts.
    pub fn center_of(loc: &Location) -> RefPoint {
        RefPoint { re: loc.center_re.clone(), im: loc.center_im.clone(), frac_bits: loc.frac_bits }
    }

    /// Der Punkt unter dem Mittelpunkt von Pixel `(x, y)` eines Bildes `w × h`.
    pub fn pixel_of(loc: &Location, x: u32, y: u32, w: u32, h: u32) -> RefPoint {
        let (re, im) = loc.pixel_point(x as f64, y as f64, w, h);
        RefPoint { re, im, frac_bits: loc.frac_bits }
    }

    /// Derselbe Wert mit `bits` Nachkommabits (verlängert exakt, kürzt durch Abschneiden).
    pub fn with_frac_bits(&self, bits: u32) -> RefPoint {
        if bits >= self.frac_bits {
            let sh = (bits - self.frac_bits) as usize;
            RefPoint { re: &self.re << sh, im: &self.im << sh, frac_bits: bits }
        } else {
            let sh = (self.frac_bits - bits) as usize;
            RefPoint { re: trunc_shr(&self.re, sh), im: trunc_shr(&self.im, sh), frac_bits: bits }
        }
    }

    /// `self − Mitte` als komplexe floatexp-Zahl (Differenz exakt, danach gerundet).
    pub fn offset_from(&self, loc: &Location) -> CFexp {
        let bits = self.frac_bits.max(loc.frac_bits);
        let a = self.with_frac_bits(bits);
        let c = RefPoint::center_of(loc).with_frac_bits(bits);
        fixed_pair_to_cfexp(&(&a.re - &c.re), &(&a.im - &c.im), bits)
    }

    /// Als Festkomma-Paar mit `frac` Nachkomma-Limbs.
    pub fn to_fixed(&self, frac: usize) -> (Fixed, Fixed) {
        (Fixed::from_ibig(&self.re, self.frac_bits, frac), Fixed::from_ibig(&self.im, self.frac_bits, frac))
    }

    /// Aus einem Festkomma-Paar (Nachkommabits = 64·F).
    pub fn from_fixed(re: &Fixed, im: &Fixed) -> RefPoint {
        let bits = 64 * re.frac() as u32;
        RefPoint { re: re.to_ibig(bits), im: im.to_ibig(bits), frac_bits: bits }
    }

    /// Näherung als f64 (Anzeige, Tests).
    pub fn to_f64(&self) -> (f64, f64) {
        (crate::location::fixed_to_f64(&self.re, self.frac_bits), crate::location::fixed_to_f64(&self.im, self.frac_bits))
    }
}

fn trunc_shr(v: &IBig, sh: usize) -> IBig {
    // Abschneiden zum Betrag hin (symmetrisch), wie der Festkomma-Typ
    if *v < IBig::ZERO { -((-v) >> sh) } else { v >> sh }
}

/// Familie der Hochpräzisions-Iteration einer Deep-Formel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HpFamily {
    /// x' = A(x² − y²) + a, y' = ±2|x||y| + b (schneller Orbit aus fz-num)
    Quad(QuadRule),
    /// z' = z^d + c, d = 3, 4, 5
    Multibrot(u32),
    /// z' = conj(z)³ + c
    Tricorn3,
    /// x' = |x|³ − 3|x|y² + a, y' = −(3x²|y| − |y|³) + b
    BurningShip3,
}

/// Familie einer Formel, `None` für Formeln des Standard-Wegs.
pub fn family(f: FormulaId) -> Option<HpFamily> {
    use FormulaId::*;
    Some(match f {
        Mandelbrot => HpFamily::Quad(QuadRule::MANDELBROT),
        Tricorn => HpFamily::Quad(QuadRule::TRICORN),
        BurningShip => HpFamily::Quad(QuadRule::BURNING_SHIP),
        Celtic => HpFamily::Quad(QuadRule::CELTIC),
        Buffalo => HpFamily::Quad(QuadRule::BUFFALO),
        PerpendicularMandelbrot => HpFamily::Quad(QuadRule::PERPENDICULAR_MANDELBROT),
        PerpendicularBurningShip => HpFamily::Quad(QuadRule::PERPENDICULAR_BURNING_SHIP),
        Heart => HpFamily::Quad(QuadRule::HEART),
        CelticMandelbar => HpFamily::Quad(QuadRule::CELTIC_MANDELBAR),
        PerpendicularCeltic => HpFamily::Quad(QuadRule::PERPENDICULAR_CELTIC),
        Multibrot3 => HpFamily::Multibrot(3),
        Multibrot4 => HpFamily::Multibrot(4),
        Multibrot5 => HpFamily::Multibrot(5),
        Tricorn3 => HpFamily::Tricorn3,
        BurningShip3 => HpFamily::BurningShip3,
        _ => return None,
    })
}

/// Grad `d` der Potenz (für Ableitung, Periodensuche, Größenschätzung).
pub fn power_degree(f: FormulaId) -> u32 {
    match f {
        FormulaId::Multibrot3 | FormulaId::Tricorn3 | FormulaId::BurningShip3 => 3,
        FormulaId::Multibrot4 => 4,
        FormulaId::Multibrot5 => 5,
        _ => 2,
    }
}

/// Holomorphe Potenzformeln (Mandelbrot, Multibrot): Ball-Periode, Newton, Größe, DE, BLA.
pub fn is_power_formula(f: FormulaId) -> bool {
    matches!(f, FormulaId::Mandelbrot | FormulaId::Multibrot3 | FormulaId::Multibrot4 | FormulaId::Multibrot5)
}

/// Zahl der Festkomma-Produkte pro Iteration (für Laufzeitschätzungen).
pub fn products_per_iter(f: FormulaId) -> u32 {
    match family(f) {
        Some(HpFamily::Quad(_)) => 3,
        Some(HpFamily::Multibrot(3)) | Some(HpFamily::Tricorn3) | Some(HpFamily::BurningShip3) => 4,
        Some(HpFamily::Multibrot(4)) => 6,
        Some(HpFamily::Multibrot(_)) => 10,
        None => 3,
    }
}

/// Einthreadiger Schrittmacher für die nicht quadratischen Deep-Formeln.
pub struct GenericStepper {
    pub x: Fixed,
    pub y: Fixed,
    cx: Fixed,
    cy: Fixed,
    fam: HpFamily,
    m: Mul,
    t: [Fixed; 8],
}

impl GenericStepper {
    pub fn new(cx: &Fixed, cy: &Fixed, fam: HpFamily) -> GenericStepper {
        let f = cx.frac();
        assert_eq!(cy.frac(), f);
        let z = Fixed::zero(f);
        GenericStepper {
            x: z.clone(),
            y: z.clone(),
            cx: cx.clone(),
            cy: cy.clone(),
            fam,
            m: Mul::new(f, Params::default(), MulMode::Short),
            t: std::array::from_fn(|_| z.clone()),
        }
    }

    /// Ein Schritt `z ← f(z)` (direkte Form, `docs/spec/formeln.md` §2.2).
    pub fn step(&mut self) {
        let [x2, y2, t1, t2, re, im, u, v] = &mut self.t;
        let m = &mut self.m;
        match self.fam {
            HpFamily::Quad(_) => unreachable!("quadratische Formeln laufen über fz_num::orbit"),
            HpFamily::Multibrot(3) | HpFamily::Tricorn3 | HpFamily::BurningShip3 => {
                // z³ = (x(x² − 3y²), y(3x² − y²))
                m.sqr(x2, &self.x);
                m.sqr(y2, &self.y);
                t1.set(y2);
                t1.mul_small(3);
                u.set_sub(x2, t1); // x² − 3y²
                t2.set(x2);
                t2.mul_small(3);
                v.set_sub(t2, y2); // 3x² − y²
                match self.fam {
                    HpFamily::BurningShip3 => {
                        self.x.make_abs();
                        self.y.make_abs();
                        m.mul(re, &self.x, u); // |x|³ − 3|x|y²
                        m.mul(im, &self.y, v); // 3x²|y| − |y|³
                        im.negate();
                    }
                    HpFamily::Tricorn3 => {
                        m.mul(re, &self.x, u);
                        m.mul(im, &self.y, v);
                        im.negate();
                    }
                    _ => {
                        m.mul(re, &self.x, u);
                        m.mul(im, &self.y, v);
                    }
                }
            }
            HpFamily::Multibrot(d) => {
                // z² = (x² − y², 2xy), dann (z²)² und ggf. · z
                m.sqr(x2, &self.x);
                m.sqr(y2, &self.y);
                m.mul(t1, &self.x, &self.y);
                u.set_sub(x2, y2);
                t1.shl1(); // 2xy
                m.sqr(x2, u);
                m.sqr(y2, t1);
                m.mul(t2, u, t1);
                re.set_sub(x2, y2);
                t2.shl1();
                im.set(t2);
                if d == 5 {
                    // (re + i im)(x + i y)
                    m.mul(x2, re, &self.x);
                    m.mul(y2, im, &self.y);
                    m.mul(t1, re, &self.y);
                    m.mul(t2, im, &self.x);
                    re.set_sub(x2, y2);
                    im.set_add(t1, t2);
                } else {
                    debug_assert_eq!(d, 4);
                }
            }
        }
        self.x.set_add(re, &self.cx);
        self.y.set_add(im, &self.cy);
    }
}

/// Orbit einer Deep-Formel in Hochpräzision: `visit(n, X_n, Y_n)` für n = 0, 1, …, bis `visit`
/// `false` liefert oder `n = max_iter` besucht wurde. `threads` gilt nur für die quadratische
/// Familie (sonst immer 1 Thread).
pub fn run_orbit(
    formula: FormulaId,
    cx: &Fixed,
    cy: &Fixed,
    max_iter: u64,
    threads: Threads,
    mut visit: impl FnMut(u64, FloatExp, FloatExp) -> bool,
) -> OrbitEnd {
    let fam = family(formula).expect("run_orbit: keine Deep-Formel");
    match fam {
        HpFamily::Quad(rule) => {
            let cfg = OrbitConfig { threads, ..OrbitConfig::new(max_iter) };
            quad_orbit(cx, cy, rule, &cfg, visit)
        }
        _ => {
            let mut st = GenericStepper::new(cx, cy, fam);
            let mut n = 0u64;
            let stopped = loop {
                if !visit(n, st.x.to_floatexp(), st.y.to_floatexp()) {
                    break true;
                }
                if n >= max_iter {
                    break false;
                }
                st.step();
                n += 1;
            };
            OrbitEnd { last_n: n, stopped, last: (st.x, st.y), threads: 1 }
        }
    }
}

/// Wie [`run_orbit`], aber mit Startwert `Z_0 = (x0, y0)` statt 0: Orbit der Bildmitte im
/// Julia-Modus (festes `c = (cx, cy)`). Einthreadig, denn der 3-Thread-Orbit aus `fz_num::orbit`
/// beginnt immer bei 0 (den kritischen Orbit rechnet [`run_orbit`] mehrthreadig, bis zu „physische Kerne − 1“).
pub fn run_orbit_from(
    formula: FormulaId,
    x0: &Fixed,
    y0: &Fixed,
    cx: &Fixed,
    cy: &Fixed,
    max_iter: u64,
    mut visit: impl FnMut(u64, FloatExp, FloatExp) -> bool,
) -> OrbitEnd {
    let fam = family(formula).expect("run_orbit_from: keine Deep-Formel");
    let f = cx.frac();
    assert!(x0.frac() == f && y0.frac() == f && cy.frac() == f, "gleiche Präzision für Start und c");
    match fam {
        HpFamily::Quad(rule) => {
            let mut st = fz_num::orbit::QuadStepper::new(cx, cy, rule, MulMode::Short, Params::default());
            st.x = x0.clone();
            st.y = y0.clone();
            let mut n = 0u64;
            let stopped = loop {
                if !visit(n, st.x.to_floatexp(), st.y.to_floatexp()) {
                    break true;
                }
                if n >= max_iter {
                    break false;
                }
                st.step();
                n += 1;
            };
            OrbitEnd { last_n: n, stopped, last: (st.x, st.y), threads: 1 }
        }
        _ => {
            let mut st = GenericStepper::new(cx, cy, fam);
            st.x = x0.clone();
            st.y = y0.clone();
            let mut n = 0u64;
            let stopped = loop {
                if !visit(n, st.x.to_floatexp(), st.y.to_floatexp()) {
                    break true;
                }
                if n >= max_iter {
                    break false;
                }
                st.step();
                n += 1;
            };
            OrbitEnd { last_n: n, stopped, last: (st.x, st.y), threads: 1 }
        }
    }
}

/// Fraction limbs for a point.
pub fn frac_limbs(p: &RefPoint) -> usize {
    limbs_for_bits(p.frac_bits)
}

/// Orbitwert (Vertragsform mit Exponent je Komponente) aus zwei floatexp-Komponenten: ohne
/// Angleichen der Exponenten, also ohne Unterlauf der kleineren Komponente (P3 §3).
pub fn orbit_z_from(x: FloatExp, y: FloatExp) -> OrbitZ {
    let (mx, ex) = x.to_parts();
    let (my, ey) = y.to_parts();
    OrbitZ { re: mx, im: my, exp_re: ex, exp_im: ey }
}

/// Komplexe floatexp-Zahl (Vertragsform) aus zwei floatexp-Komponenten. **Gemeinsamer Exponent:**
/// Eine Komponente, die mehr als 2^1074-mal kleiner ist, wird 0 (für Orbitwerte
/// [`orbit_z_from`] nehmen).
pub fn cfexp_from(x: FloatExp, y: FloatExp) -> CFexp {
    let (mx, ex) = x.to_mant_exp();
    let (my, ey) = y.to_mant_exp();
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
    let re = crate::types::ldexp(mx, (ex - e).clamp(-4000, 0) as i32);
    let im = crate::types::ldexp(my, (ey - e).clamp(-4000, 0) as i32);
    CFexp::new(re, im, e.clamp(i32::MIN as i64 / 2, i32::MAX as i64 / 2) as i32)
}

/// Komplexe Vertragsformen ([`CFexp`], [`OrbitZ`]) in Rechenwerte umwandeln.
pub trait ContractCx: Copy {
    fn to_cx_fe(self) -> fz_num::Cx<FloatExp>;
    fn to_cx_f64(self) -> fz_num::Cx<f64>;
}

impl ContractCx for CFexp {
    #[inline]
    fn to_cx_fe(self) -> fz_num::Cx<FloatExp> {
        fz_num::Cx::new(FloatExp::from_parts(self.re, self.exp), FloatExp::from_parts(self.im, self.exp))
    }
    #[inline]
    fn to_cx_f64(self) -> fz_num::Cx<f64> {
        let (re, im) = self.to_f64();
        fz_num::Cx::new(re, im)
    }
}

impl ContractCx for OrbitZ {
    #[inline]
    fn to_cx_fe(self) -> fz_num::Cx<FloatExp> {
        fz_num::Cx::new(FloatExp::from_parts(self.re, self.exp_re), FloatExp::from_parts(self.im, self.exp_im))
    }
    #[inline]
    fn to_cx_f64(self) -> fz_num::Cx<f64> {
        let (re, im) = self.to_f64();
        fz_num::Cx::new(re, im)
    }
}

/// Vertragsform ([`CFexp`] oder [`OrbitZ`]) → komplexer floatexp-Wert.
#[inline]
pub fn cx_fe(c: impl ContractCx) -> fz_num::Cx<FloatExp> {
    c.to_cx_fe()
}

/// Vertragsform ([`CFexp`] oder [`OrbitZ`]) → komplexer f64-Wert (Unterlauf → 0).
#[inline]
pub fn cx_f64(c: impl ContractCx) -> fz_num::Cx<f64> {
    c.to_cx_f64()
}

/// Komplexer floatexp-Wert → Vertragsform mit gemeinsamem Exponenten.
#[inline]
pub fn cfexp_of(c: fz_num::Cx<FloatExp>) -> CFexp {
    cfexp_from(c.re, c.im)
}

/// Vertragsform (reell) → floatexp.
#[inline]
pub fn fe_of(f: crate::types::Fexp) -> FloatExp {
    FloatExp::from_parts(f.m, f.e)
}

/// floatexp → Vertragsform (reell).
#[inline]
pub fn fexp_of(x: FloatExp) -> crate::types::Fexp {
    let (m, e) = x.to_parts();
    crate::types::Fexp { m, e }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direct_f64(f: FormulaId, c: (f64, f64), n: usize) -> (f64, f64) {
        let (a, b) = c;
        let (mut x, mut y) = (0.0f64, 0.0f64);
        for _ in 0..n {
            let (nx, ny) = match f {
                FormulaId::Multibrot3 => (x * x * x - 3.0 * x * y * y + a, 3.0 * x * x * y - y * y * y + b),
                FormulaId::Tricorn3 => (x * x * x - 3.0 * x * y * y + a, -(3.0 * x * x * y - y * y * y) + b),
                FormulaId::BurningShip3 => {
                    let (ax, ay) = (x.abs(), y.abs());
                    (ax * ax * ax - 3.0 * ax * y * y + a, -(3.0 * x * x * ay - ay * ay * ay) + b)
                }
                FormulaId::Multibrot4 => {
                    let (u, v) = (x * x - y * y, 2.0 * x * y);
                    (u * u - v * v + a, 2.0 * u * v + b)
                }
                FormulaId::Multibrot5 => {
                    let (u, v) = (x * x - y * y, 2.0 * x * y);
                    let (p, q) = (u * u - v * v, 2.0 * u * v);
                    (p * x - q * y + a, p * y + q * x + b)
                }
                _ => unreachable!(),
            };
            x = nx;
            y = ny;
        }
        (x, y)
    }

    #[test]
    fn generic_stepper_matches_f64() {
        for f in [FormulaId::Multibrot3, FormulaId::Tricorn3, FormulaId::BurningShip3, FormulaId::Multibrot4, FormulaId::Multibrot5]
        {
            let c = (-0.31, 0.42);
            let cx = Fixed::from_f64(c.0, 3);
            let cy = Fixed::from_f64(c.1, 3);
            let mut last = (0.0, 0.0);
            let end = run_orbit(f, &cx, &cy, 12, Threads::One, |_, x, y| {
                last = (x.to_f64(), y.to_f64());
                true
            });
            assert_eq!(end.last_n, 12);
            let want = direct_f64(f, c, 12);
            assert!((last.0 - want.0).abs() < 1e-12 && (last.1 - want.1).abs() < 1e-12, "{f:?} {last:?} {want:?}");
        }
    }

    /// P3 §3 Abnahme 1: Exponent je Komponente behält Vorzeichen und Betrag winziger Komponenten;
    /// der gemeinsame Exponent (`cfexp_from`) verliert sie.
    #[test]
    fn orbit_z_keeps_tiny_components() {
        let tiny = FloatExp::from_mant_exp(-0.75, -1400); // ≈ −1e-421
        let one = FloatExp::from_f64(1.0);
        let z = orbit_z_from(one, tiny);
        assert_eq!(z.re_fexp().to_f64(), 1.0);
        assert!(z.im < 0.0 && (z.im_fexp().log2_abs() + 1400.415).abs() < 0.01, "{z:?}");
        let w = orbit_z_from(tiny, one);
        assert!(w.re < 0.0 && w.im > 0.0);
        let back = cx_fe(z);
        assert!(back.im.is_neg() && (back.im.log2_abs() - tiny.log2_abs()).abs() < 1e-12);
        // gemeinsamer Exponent: die kleine Komponente unterläuft zu 0 (V1-Grenze, formeln.md §5.1)
        let c = cfexp_from(one, tiny);
        assert_eq!(c.im, 0.0);
        assert_eq!(OrbitZ::from_cfexp(c).im, 0.0);
        // Umwandlungen
        assert_eq!(OrbitZ::from_f64(0.5, -3.0).to_f64(), (0.5, -3.0));
        assert_eq!(OrbitZ::from_cfexp(CFexp::from_f64(0.25, 2.0)).to_f64(), (0.25, 2.0));
        assert!(OrbitZ::ZERO.is_zero());
    }

    #[test]
    fn refpoint_offsets() {
        let loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.75", "0.1", 10.0).unwrap();
        let p = RefPoint::pixel_of(&loc, 0, 0, 160, 90);
        let off = p.offset_from(&loc);
        let want = loc.pixel_offset(0.0, 0.0, 160, 90);
        let (a, b) = off.to_f64();
        let (c, d) = want.to_f64();
        assert!((a - c).abs() < 1e-15 && (b - d).abs() < 1e-15);
        let q = p.with_frac_bits(p.frac_bits + 70).with_frac_bits(p.frac_bits);
        assert_eq!(q, p);
        let (fx, fy) = p.to_fixed(3);
        let back = RefPoint::from_fixed(&fx, &fy).with_frac_bits(p.frac_bits);
        assert_eq!(back, p);
        let z = cfexp_from(FloatExp::from_f64(3.0), FloatExp::from_f64(-1e-300));
        assert_eq!(cx_f64(z).re, 3.0);
        assert!((cx_f64(z).im + 1e-300).abs() < 1e-310);
    }
}
