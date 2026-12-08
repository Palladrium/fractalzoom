//! Hohe Präzision (dashu-float, MIT/Apache): Koordinaten einlesen, Referenzorbit,
//! direkte Iteration als "Wahrheit" für die Validierung.

use std::str::FromStr;

use dashu_float::round::mode::HalfEven;
use dashu_float::{DBig, FBig};
use dashu_int::ops::{BitTest, UnsignedAbs};
use dashu_int::{IBig, Sign};

use crate::num::{Cx, FloatExp, Real};

/// Binäre Gleitkommazahl mit wählbarer Präzision, Rundung zur nächsten (gerade).
pub type Hp = FBig<HalfEven, 2>;

/// Fluchtradius 1000 wie im Python-Beispiel (glatte Färbung).
pub const ESCAPE_R2: f64 = 1e6;

/// Dezimalstring -> binäre Zahl mit `bits` Bit Mantisse (korrekt gerundet).
pub fn parse(s: &str, bits: usize) -> Hp {
    let d = DBig::from_str(s.trim()).unwrap_or_else(|e| panic!("Zahl '{s}' nicht lesbar: {e:?}"));
    d.with_base_and_precision::<2>(bits).value().with_rounding::<HalfEven>()
}

/// Präzision der Referenz wie in render.py: log2(zoom) + 64 Bit.
pub fn precision_for_zoom(zoom: &str) -> usize {
    let z = parse(zoom, 64);
    let (m, e) = to_mant_exp(&z);
    (m.log2() + e as f64).floor().max(0.0) as usize + 64
}

/// Exakte Zerlegung x = m · 2^e mit |m| in [0.5, 1] (auf 64 Bit gekürzt, dann f64-gerundet).
pub fn to_mant_exp(x: &Hp) -> (f64, i64) {
    let repr = x.repr();
    let sig = repr.significand();
    if sig.is_zero() {
        return (0.0, 0);
    }
    let neg = sig.sign() == Sign::Negative;
    let mag = sig.unsigned_abs();
    let l = mag.bit_len();
    let top: u64 = if l > 64 {
        u64::try_from(mag >> (l - 64)).unwrap()
    } else {
        u64::try_from(mag).unwrap() << (64 - l)
    };
    let m = top as f64 * (1.0 / 18446744073709551616.0);
    (if neg { -m } else { m }, repr.exponent() as i64 + l as i64)
}

pub fn to_floatexp(x: &Hp) -> FloatExp {
    let (m, e) = to_mant_exp(x);
    FloatExp::from_mant_exp(m, e)
}

/// Exakte Umwandlung eines Real-Werts (53-Bit-Mantisse) in eine Hp-Zahl.
pub fn from_real<T: Real>(x: T) -> Hp {
    let (m, e) = x.to_mant_exp();
    if m == 0.0 {
        return Hp::ZERO;
    }
    let mi = (m * 9007199254740992.0) as i64; // m · 2^53, exakt
    Hp::from_parts(IBig::from(mi), (e - 53) as isize)
}

/// Pixelabstand 4 / (zoom · Bildhöhe) als FloatExp (Bildhöhe überdeckt 4/zoom, wie render.py).
pub fn pixel_spacing(zoom: &str, height: usize) -> FloatExp {
    let z = parse(zoom, 128);
    let four = Hp::from(4u8).with_precision(128).value();
    let s = four / (z * Hp::from(height as u64));
    to_floatexp(&s)
}

/// Ergebnis der Referenzrechnung.
pub struct RefOrbit {
    /// Z_0 = 0, Z_1 = C, ..., Z_N (als FloatExp; f64-Version per Umwandlung)
    pub z: Vec<Cx<FloatExp>>,
    /// Warum der Orbit endet
    pub stop: RefStop,
    pub seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RefStop {
    /// Referenz entkommt bei Iteration N
    Escaped,
    /// Ball-Periodentest: Kern der Periode N in der Bildscheibe, Orbit nach einer Periode beendet
    Period,
    /// maxiter erreicht
    MaxIter,
}

impl RefOrbit {
    pub fn len_iters(&self) -> usize {
        self.z.len() - 1
    }
    /// Orbit im gewünschten Pixel-Zahlentyp.
    pub fn convert<T: Real>(&self) -> Vec<Cx<T>> {
        self.z
            .iter()
            .map(|c| {
                let (rm, re) = c.re.to_mant_exp();
                let (im, ie) = c.im.to_mant_exp();
                Cx::new(T::from_mant_exp(rm, re), T::from_mant_exp(im, ie))
            })
            .collect()
    }
}

/// Referenzorbit Z_{n+1} = Z_n² + C in `bits` Bit.
///
/// `period_radius`: Wenn gesetzt, läuft nebenher die Ableitung dZ/dc (in FloatExp, dort gibt es
/// keine Auslöschung) und der Orbit endet beim ersten n mit |Z_n| < r · |dZ_n/dc| (Ball-Methode,
/// wie find_minibrot.py): Dann liegt ein Kern der Periode n in der Bildscheibe vom Radius r.
/// Mit Rebasing ist jedes Orbit-Ende exakt (Pixel wechseln auf Z_0 = 0 und behalten X);
/// am Kern ist Z_n ≈ 0, das Pixel läuft also "nahtlos" in die nächste Periode.
pub fn reference_orbit(cre: &Hp, cim: &Hp, maxiter: usize, period_radius: Option<FloatExp>) -> RefOrbit {
    let t0 = std::time::Instant::now();
    let bits = cre.precision().max(cim.precision());
    let mut x = Hp::ZERO.with_precision(bits).value();
    let mut y = Hp::ZERO.with_precision(bits).value();
    let mut z = Vec::with_capacity(maxiter.min(1 << 22) + 1);
    z.push(Cx::<FloatExp>::zero());
    let mut dz = Cx::<FloatExp>::zero();
    let mut stop = RefStop::MaxIter;
    let two = Hp::from(2u8);
    for _n in 1..=maxiter {
        // Ableitung mit dem alten Z: dZ_{n+1} = 2 Z_n dZ_n + 1
        if period_radius.is_some() {
            let zl = *z.last().unwrap();
            dz = zl.mul2() * dz + Cx::one();
        }
        let xx = x.sqr();
        let yy = y.sqr();
        let xy = &x * &y;
        x = xx - yy + cre;
        y = xy * &two + cim;
        let zc = Cx::new(to_floatexp(&x), to_floatexp(&y));
        z.push(zc);
        if zc.norm().to_f64() > ESCAPE_R2 {
            stop = RefStop::Escaped;
            break;
        }
        if let Some(r) = period_radius {
            if zc.norm() < r * r * dz.norm() {
                stop = RefStop::Period;
                break;
            }
        }
    }
    RefOrbit { z, stop, seconds: t0.elapsed().as_secs_f64() }
}

/// Direkte Iteration eines Pixels in hoher Präzision (die "Wahrheit"):
/// Rückgabe Fluchtiteration n oder -1 (innen / maxiter erreicht).
/// `cre`, `cim` müssen bereits die volle Präzision haben (C + dc exakt).
pub fn direct_escape(cre: &Hp, cim: &Hp, maxiter: u64) -> i64 {
    let bits = cre.precision().max(cim.precision());
    let mut x = Hp::ZERO.with_precision(bits).value();
    let mut y = Hp::ZERO.with_precision(bits).value();
    let mut xx = x.clone();
    let mut yy = y.clone();
    let two = Hp::from(2u8);
    for n in 1..=maxiter {
        let xy = &x * &y;
        x = &(&xx - &yy) + cre;
        y = xy * &two + cim;
        xx = x.sqr();
        yy = y.sqr();
        let norm = to_mant_exp(&xx);
        let norm2 = to_mant_exp(&yy);
        let v = <f64 as Real>::from_mant_exp(norm.0, norm.1) + <f64 as Real>::from_mant_exp(norm2.0, norm2.1);
        if v > ESCAPE_R2 {
            return n as i64;
        }
    }
    -1
}

/// c = C + dc exakt in erhöhter Präzision (bits + 64, wie validate.py).
pub fn exact_point<T: Real>(cre: &Hp, cim: &Hp, dc: Cx<T>, bits: usize) -> (Hp, Hp) {
    let re = cre.clone().with_precision(bits).value() + from_real(dc.re);
    let im = cim.clone().with_precision(bits).value() + from_real(dc.im);
    (re, im)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mant_exp_roundtrip() {
        let x = parse("-0.74364388703715077917733712764865123365606512961", 200);
        let (m, e) = to_mant_exp(&x);
        assert!((m * 2f64.powi(e as i32) + 0.743643887037150779).abs() < 1e-16);
        let tiny = parse("3.25e-1000", 100);
        let fe = to_floatexp(&tiny);
        assert!((fe.log2_abs() - (3.25f64.log2() - 1000.0 * 10f64.log2())).abs() < 1e-9);
        let back = from_real(fe);
        let rel = (back - tiny.clone()) / tiny;
        assert!(rel.to_f64().value().abs() < 1e-15);
    }

    #[test]
    fn spacing() {
        let s = pixel_spacing("4e40", 450);
        assert!((s.to_f64() / (4.0 / (4e40 * 450.0)) - 1.0).abs() < 1e-14);
        assert_eq!(precision_for_zoom("1e28"), 93 + 64);
    }
}
