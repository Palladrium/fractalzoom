//! P4-C1 (Welle C): Grundwahrheit, Prüfling und Orte der rationalen Klassen K4/K5 für
//! `deepcheck` (Newton z³−1, z⁴−1, z⁵−1, z³−2z+2, z⁸+15z⁴−16, Halley z³−1, Nova, Magnet I/II).
//!
//! - [`RationalTruth`]: direkte Iteration nach `docs/spec/formeln.md` §1.3/§3 in Festkomma
//!   (`fz_num::CFixed`, Division über `Elem`), unabhängig von `fz_core::hpstep`. Ausgänge wie
//!   die Spezifikation (konvergent: Schritt, `|z_{n+1} − z_n| < 10⁻⁹`, Flucht; Magnet: Flucht
//!   `|z| > 100`, Konvergenz `|z − 1|² < 10⁻⁸` vor dem Schritt). Werte über 2⁶⁰ gelten als
//!   entkommen (alle Fluchtradien liegen darunter); eine Division durch exakt 0 endet innen.
//! - [`render_generic`]: der allgemeine Deep-Weg (`fz_core::render::pixel_generic`) mit Detektor;
//!   [`render_generic_fast`] ohne Detektor (gemischter Pfad f64/floatexp).
//! - [`autozoom_rational`]: Auto-Zoom (§9 Punkt 1) auf das Pixel mit dem größten `n + frac` an der
//!   Grenze zweier Ausgänge (Wurzel, Flucht, innen).

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen bzw. ungültig).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use super::*;
use fz_core::render::{GenericContext, GenericOptions, generic_tile};
use fz_num::{CFixed, Elem};
use fz_num::floatexp::Real as _;

/// Grundwahrheit der rationalen Klassen.
pub struct RationalTruth {
    f: FormulaId,
    params: [f64; 4],
    /// Pixel = Startwert (Newton-Formeln, Julia-Modus von Nova/Magnet).
    pixel_z0: bool,
    /// Ort (für den Julia-Parameter in voller Präzision).
    loc: Location,
}

impl RationalTruth {
    pub fn for_location(loc: &Location) -> Option<RationalTruth> {
        use FormulaId as F;
        let f = loc.formula;
        if !matches!(f, F::Newton3 | F::Newton4 | F::Newton5 | F::NewtonCycle | F::Newton8 | F::Halley3 | F::Nova | F::Magnet1 | F::Magnet2) {
            return None;
        }
        let info = f.info();
        Some(RationalTruth { f, params: loc.params, pixel_z0: info.pixel_is_z0 || loc.julia.is_some(), loc: loc.clone() })
    }
}

/// Wurzeln nach `formeln.md` §3 (Wurzelindex).
fn spec_roots(f: FormulaId) -> Vec<(f64, f64)> {
    let s3 = 3f64.sqrt() / 2.0;
    match f {
        FormulaId::Newton3 | FormulaId::Halley3 => vec![(1.0, 0.0), (-0.5, s3), (-0.5, -s3)],
        FormulaId::Newton4 => vec![(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)],
        FormulaId::Newton5 => (0..5).map(|k| (2.0 * std::f64::consts::PI * k as f64 / 5.0).sin_cos()).map(|(s, c)| (c, s)).collect(),
        FormulaId::NewtonCycle => {
            vec![(-1.769292354238631, 0.0), (0.884646177119316, 0.589742805022206), (0.884646177119316, -0.589742805022206)]
        }
        FormulaId::Newton8 => {
            let r = std::f64::consts::SQRT_2;
            vec![(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (r, r), (-r, r), (-r, -r), (r, -r)]
        }
        _ => Vec::new(),
    }
}

fn nearest_root(z: (f64, f64), roots: &[(f64, f64)]) -> u32 {
    let mut best = (f64::INFINITY, 0u32);
    for (i, r) in roots.iter().enumerate() {
        let d = (z.0 - r.0).hypot(z.1 - r.1);
        if d < best.0 {
            best = (d, i as u32);
        }
    }
    best.1
}

/// Ergebnis eines Schritts.
enum Step {
    Next(CFixed),
    /// Division durch exakt 0 (V1: innen)
    DivZero,
    /// Betrag über 2^60 (entkommen)
    Huge,
}

fn mag2(z: &CFixed) -> f64 {
    let (a, b) = z.to_f64();
    a * a + b * b
}

fn cf(re: f64, im: f64, f: usize) -> CFixed {
    CFixed::from_f64(re, im, f)
}

fn mulk(z: &CFixed, k: u64) -> CFixed {
    let mut r = z.clone();
    r.mul_small(k);
    r
}

impl RationalTruth {
    /// Ein Schritt nach `formeln.md` §3 (Formen ohne Festkomma-Überlauf, mathematisch gleich).
    fn step(&self, e: &mut Elem, z: &CFixed, c: &CFixed) -> Step {
        use FormulaId as F;
        let fr = z.frac();
        let one = cf(1.0, 0.0, fr);
        let div = |e: &mut Elem, a: &CFixed, b: &CFixed| -> Step {
            if b.is_zero() {
                return Step::DivZero;
            }
            match e.cdiv(a, b) {
                Some(q) if mag2(&q) < 1e36 => Step::Next(q),
                _ => Step::Huge,
            }
        };
        let big = mag2(z) > 1e9; // |z| > 2^15: Formen in w = 1/z
        match self.f {
            F::Newton3 | F::Newton4 | F::Newton5 => {
                // z − (z^d − 1)/(d·z^{d−1}) = ((d − 1)·z + z^{1−d})/d
                let d = match self.f {
                    F::Newton3 => 3u64,
                    F::Newton4 => 4,
                    _ => 5,
                };
                let iz = match div(e, &one, z) {
                    Step::Next(q) => q,
                    s => return s,
                };
                if mag2(&iz).log2() * (d - 1) as f64 > 110.0 {
                    return Step::Huge;
                }
                let mut p = iz.clone();
                for _ in 2..d {
                    p = e.cmul(&p, &iz);
                }
                let num = mulk(z, d - 1).add(&p);
                div(e, &num, &cf(d as f64, 0.0, fr))
            }
            F::NewtonCycle => {
                if big {
                    // N = z − z(1 − 2w² + 2w³)/(3 − 2w²), w = 1/z
                    let w = match div(e, &one, z) {
                        Step::Next(q) => q,
                        s => return s,
                    };
                    let w2 = e.csqr(&w);
                    let w3 = e.cmul(&w2, &w);
                    let num = one.sub(&mulk(&w2, 2)).add(&mulk(&w3, 2));
                    let den = cf(3.0, 0.0, fr).sub(&mulk(&w2, 2));
                    return match div(e, &num, &den) {
                        Step::Next(q) => Step::Next(z.sub(&e.cmul(z, &q))),
                        s => s,
                    };
                }
                let z2 = e.csqr(z);
                let z3 = e.cmul(&z2, z);
                let num = z3.sub(&mulk(z, 2)).add(&cf(2.0, 0.0, fr));
                let den = mulk(&z2, 3).sub(&cf(2.0, 0.0, fr));
                match div(e, &num, &den) {
                    Step::Next(q) => Step::Next(z.sub(&q)),
                    s => s,
                }
            }
            F::Newton8 => {
                if mag2(z) > 4.0 {
                    // p/p' = z(1 + 15w − 16w²)/(8 + 60w), w = 1/z⁴
                    let iz = match div(e, &one, z) {
                        Step::Next(q) => q,
                        s => return s,
                    };
                    let i2 = e.csqr(&iz);
                    let w = e.csqr(&i2);
                    let w2 = e.csqr(&w);
                    let num = one.add(&mulk(&w, 15)).sub(&mulk(&w2, 16));
                    let den = cf(8.0, 0.0, fr).add(&mulk(&w, 60));
                    return match div(e, &num, &den) {
                        Step::Next(q) => Step::Next(z.sub(&e.cmul(z, &q))),
                        s => s,
                    };
                }
                let z2 = e.csqr(z);
                let z3 = e.cmul(&z2, z);
                let z4 = e.csqr(&z2);
                let z7 = e.cmul(&z4, &z3);
                let z8 = e.csqr(&z4);
                let p = z8.add(&mulk(&z4, 15)).sub(&cf(16.0, 0.0, fr));
                let dp = mulk(&z7, 8).add(&mulk(&z3, 60));
                match div(e, &p, &dp) {
                    Step::Next(q) => Step::Next(z.sub(&q)),
                    s => s,
                }
            }
            F::Halley3 => {
                if big {
                    // z(z³ + 2)/(2z³ + 1) = z(1 + 2w³)/(2 + w³), w = 1/z
                    let w = match div(e, &one, z) {
                        Step::Next(q) => q,
                        s => return s,
                    };
                    let w2 = e.csqr(&w);
                    let w3 = e.cmul(&w2, &w);
                    return match div(e, &one.add(&mulk(&w3, 2)), &cf(2.0, 0.0, fr).add(&w3)) {
                        Step::Next(q) => Step::Next(e.cmul(z, &q)),
                        s => s,
                    };
                }
                let z2 = e.csqr(z);
                let z3 = e.cmul(&z2, z);
                let num = e.cmul(z, &z3.add(&cf(2.0, 0.0, fr)));
                let den = mulk(&z3, 2).add(&one);
                div(e, &num, &den)
            }
            F::Nova => {
                // z − R(z³ − 1)/(3z²) + c = z − R·(z − 1/z²)/3 + c
                let iz = match div(e, &one, z) {
                    Step::Next(q) => q,
                    s => return s,
                };
                if mag2(&iz) > 1e30 {
                    return Step::Huge;
                }
                let t = z.sub(&e.csqr(&iz));
                let r = cf(self.params[0], self.params[1], fr);
                let rt = e.cmul(&r, &t);
                match div(e, &rt, &cf(3.0, 0.0, fr)) {
                    Step::Next(q) => Step::Next(z.sub(&q).add(c)),
                    s => s,
                }
            }
            F::Magnet1 | F::Magnet2 => {
                let (n, d) = if self.f == F::Magnet1 {
                    (e.csqr(z).add(c).sub(&one), mulk(z, 2).add(c).sub(&cf(2.0, 0.0, fr)))
                } else {
                    let c1 = c.sub(&one);
                    let c2 = c.sub(&cf(2.0, 0.0, fr));
                    let c12 = e.cmul(&c1, &c2);
                    let z2 = e.csqr(z);
                    let z3 = e.cmul(&z2, z);
                    let n = z3.add(&mulk(&e.cmul(&c1, z), 3)).add(&c12);
                    let d = mulk(&z2, 3).add(&mulk(&e.cmul(&c2, z), 3)).add(&c12).add(&one);
                    (n, d)
                };
                match div(e, &n, &d) {
                    Step::Next(g) if mag2(&g) < 1e17 => Step::Next(e.csqr(&g)),
                    Step::Next(_) => Step::Huge,
                    s => s,
                }
            }
            _ => unreachable!(),
        }
    }
}

impl Truth for RationalTruth {
    fn run_noisy(&self, cx: &Fixed, cy: &Fixed, max_iter: u64, noise: Option<Noise>) -> Option<Outcome> {
        if noise.is_some() {
            return None;
        }
        let fr = cx.frac();
        let bits = 64 * fr as u32;
        let mut e = Elem::new(fr);
        let p = CFixed::new(cx.clone(), cy.clone());
        let (mut z, c) = if self.pixel_z0 {
            let c = match self.loc.julia_fixed(bits) {
                Some((re, im)) if !self.f.info().pixel_is_z0 => {
                    CFixed::new(Fixed::from_ibig(&re, bits, fr), Fixed::from_ibig(&im, bits, fr))
                }
                _ => CFixed::zero(fr),
            };
            (p, c)
        } else {
            let z0 = if self.f == FormulaId::Nova { cf(1.0, 0.0, fr) } else { CFixed::zero(fr) };
            (z0, p)
        };
        let roots = spec_roots(self.f);
        let magnet = matches!(self.f, FormulaId::Magnet1 | FormulaId::Magnet2);
        let esc = if self.f == FormulaId::Nova { 1e6f64 } else { 1e10 };
        let one = cf(1.0, 0.0, fr);
        let mut n = 0u64;
        loop {
            if magnet {
                let m = mag2(&z);
                if !(m <= 1e4) {
                    return Some(Outcome::Escaped(n));
                }
                if mag2(&z.sub(&one)) < 1e-8 {
                    return Some(Outcome::Converged { n, root: 0 });
                }
                if n >= max_iter {
                    return Some(Outcome::Interior);
                }
                match self.step(&mut e, &z, &c) {
                    Step::Next(zn) => z = zn,
                    Step::DivZero => return Some(Outcome::Interior),
                    Step::Huge => return Some(Outcome::Escaped(n + 1)),
                }
                n += 1;
                continue;
            }
            if n >= max_iter {
                return Some(Outcome::Interior);
            }
            let zn = match self.step(&mut e, &z, &c) {
                Step::Next(zn) => zn,
                Step::DivZero => return Some(Outcome::Interior),
                Step::Huge => return Some(Outcome::Escaped(n + 1)),
            };
            let d = mag2(&zn.sub(&z)).sqrt();
            z = zn;
            n += 1;
            if d < 1e-9 {
                let root = if roots.is_empty() { 0 } else { nearest_root(z.to_f64(), &roots) };
                return Some(Outcome::Converged { n, root });
            }
            if !(mag2(&z) <= esc * esc) {
                return Some(Outcome::Escaped(n));
            }
        }
    }
}

/// Prüfling: allgemeiner Deep-Weg mit Detektor (floatexp; `APPROX` für markierte Pixel).
pub fn render_generic(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    render_generic_opts(loc, w, h, GenericOptions { detect: true, ..Default::default() })
}

/// Prüfling: allgemeiner Deep-Weg ohne Detektor (wie in der App: f64/floatexp gemischt).
pub fn render_generic_fast(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    render_generic_opts(loc, w, h, GenericOptions::default())
}

pub fn render_generic_opts(loc: &Location, w: u32, h: u32, opts: GenericOptions) -> (RawImage, String, usize) {
    let cancel = AtomicBool::new(false);
    let frame = FrameSpec::new(loc, w, h);
    let r = reference::auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).expect("Referenz");
    let set = r.generic.clone().expect("allgemeiner Referenzsatz");
    let len = set.tracks[0].z.len();
    let ctx = GenericContext::new(&frame, set, opts);
    let (img, _) = generic_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    (img, if opts.detect { "floatexp+Σ".into() } else { ctx.number_label().into() }, len)
}

/// Klasse eines Ausgangs (für die Grenzsuche).
fn class(p: &RawPixel) -> u32 {
    if p.flags & flags::INTERIOR != 0 {
        1000
    } else if p.flags & flags::ESCAPED != 0 {
        2000
    } else {
        flags::root_index(p.flags)
    }
}

/// Auto-Zoom für K4/K5: auf das nicht innere Pixel mit dem größten `n + frac` an der Grenze zweier
/// Ausgänge zentrieren, je Stufe × 2^`step`; `max_iter` verdoppeln (bis `cap`), wenn das beste Pixel
/// nahe der Grenze liegt oder mehr als die Hälfte innen ist. Liefert den Ort bei jedem Ziel.
pub fn autozoom_rational(start: &Location, targets: &[f64], cap: u64, step: f64) -> Vec<Location> {
    let mut loc = start.clone();
    let (w, h) = (32u32, 18u32);
    let mut out = Vec::new();
    for &target in targets {
        let mut guard = 0;
        while loc.zoom_log2 < target - 1e-9 && guard < 400 {
            guard += 1;
            let (img, _, _) = render_generic_fast(&loc, w, h);
            let st = IterStats::from_raw(&img);
            if st.interior_fraction > 0.5 && loc.max_iter < cap {
                loc.max_iter = (loc.max_iter * 2).min(cap);
                continue;
            }
            let cls = |x: i64, y: i64| -> Option<u32> {
                (x >= 0 && y >= 0 && x < w as i64 && y < h as i64).then(|| class(&img.get(x as u32, y as u32)))
            };
            let mut best: Option<(f64, f64, u32, u32, u32)> = None;
            let mut best_any: Option<(f64, f64, u32, u32, u32)> = None;
            for y in 0..h {
                for x in 0..w {
                    let p = img.get(x, y);
                    if p.flags & flags::INTERIOR != 0 {
                        continue;
                    }
                    let v = p.n as f64 + p.frac as f64;
                    // an der Iterationsgrenze nicht weiter ins Minibrot (entartete Orte, §9)
                    if loc.max_iter >= cap && p.n as u64 * 2 >= loc.max_iter {
                        continue;
                    }
                    let k = class(&p);
                    let (xi, yi) = (x as i64, y as i64);
                    let border = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| cls(xi + dx, yi + dy).is_some_and(|o| o != k));
                    let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0);
                    let better = |b: &Option<(f64, f64, u32, u32, u32)>| b.is_none_or(|(bv, bd, ..)| v > bv || (v == bv && d < bd));
                    if border && better(&best) {
                        best = Some((v, d, p.n, x, y));
                    }
                    if better(&best_any) {
                        best_any = Some((v, d, p.n, x, y));
                    }
                }
            }
            let Some((_, _, bn, x, y)) = best.or(best_any) else {
                if loc.max_iter < cap {
                    loc.max_iter = (loc.max_iter * 2).min(cap);
                } else {
                    loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 1.0 / 16.0, w, h);
                }
                continue;
            };
            if bn as u64 * 10 >= loc.max_iter * 7 && loc.max_iter < cap {
                loc.max_iter = (loc.max_iter * 2).min(cap);
                continue;
            }
            loc.center_on_pixel(x as f64 + 0.5, y as f64 + 0.5, w, h);
            let s = (target - loc.zoom_log2).min(step);
            loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, s.exp2(), w, h);
        }
        out.push(loc.clone());
    }
    out
}

/// Ort als Textzeile (Formel, Mitte, Zoom, Iterationen, Julia-Parameter).
pub fn rational_spot_line(loc: &Location) -> String {
    let (re, im) = loc.center_decimal();
    format!("{} {re} {im} {:.1} {} {:?}", loc.formula.key(), loc.zoom_log2, loc.max_iter, loc.julia)
}

// ---------------------------------------------------------------------------
// Minibrots der K5-Parameterebene (Nova, Magnet): Ball-Periode und Newton zum Kern

/// Startwert des Orbits der Parameterebene (Nova: kritischer Punkt 1 bei R = 1; Magnet: der
/// kritische Wert 0).
fn z0_of(f: FormulaId) -> (f64, f64) {
    if f == FormulaId::Nova { (1.0, 0.0) } else { (0.0, 0.0) }
}

/// (∂f/∂z, ∂f/∂c) in f64 (Ableitung des Orbits nach c, nur Größenordnung und Newton-Richtung).
fn derivs(f: FormulaId, params: &[f64; 4], z: fz_num::Cx<f64>, c: fz_num::Cx<f64>) -> (fz_num::Cx<f64>, fz_num::Cx<f64>) {
    use fz_num::Cx;
    let one = Cx::new(1.0, 0.0);
    let two = Cx::new(2.0, 0.0);
    match f {
        FormulaId::Nova => {
            let r = Cx::new(params[0], params[1]);
            let iz = one / z;
            (one - r.scale(1.0 / 3.0) - r.scale(2.0 / 3.0) * iz * iz * iz, one)
        }
        _ => {
            let (n, d, dn, dd, kappa) = if f == FormulaId::Magnet1 {
                (z * z + c - one, z.scale(2.0) + c - two, z.scale(2.0), two, one)
            } else {
                let c1 = c - one;
                let c2 = c - two;
                (
                    z * z * z + (c1 * z).scale(3.0) + c1 * c2,
                    (z * z).scale(3.0) + (c2 * z).scale(3.0) + c1 * c2 + one,
                    (z * z).scale(3.0) + c1.scale(3.0),
                    z.scale(6.0) + c2.scale(3.0),
                    z.scale(3.0) + c.scale(2.0) - Cx::new(3.0, 0.0),
                )
            };
            let g = n / d;
            let d2 = d * d;
            (g.scale(2.0) * (dn * d - n * dd) / d2, g.scale(2.0) * kappa * (d - n) / d2)
        }
    }
}

/// Orbit des Startwerts bei `c` in Hochpräzision: ruft `visit(n, Z_n, dZ_n/dc)` für n = 1, 2, …
/// (bis `visit` false liefert, `max_n` oder Flucht/Überlauf). Rückgabe: letztes (Z, dZ).
fn crit_orbit(
    f: FormulaId,
    params: &[f64; 4],
    c: &CFixed,
    max_n: u64,
    mut visit: impl FnMut(u64, &CFixed, fz_num::Cx<fz_num::FloatExp>) -> bool,
) -> Option<(CFixed, fz_num::Cx<fz_num::FloatExp>)> {
    use fz_num::{Cx, FloatExp};
    let fr = c.frac();
    let map = fz_core::hpstep::map_for(f, params, Some(c), fr)?;
    let mut e = Elem::new(fr);
    let (a, b) = z0_of(f);
    let mut z = CFixed::from_f64(a, b, fr);
    let mut dz = Cx::<FloatExp>::zero();
    let c64 = {
        let (x, y) = c.to_f64();
        fz_num::Cx::new(x, y)
    };
    let mut aux = Vec::new();
    for n in 1..=max_n {
        let (x, y) = z.to_f64();
        let (fz, fc) = derivs(f, params, fz_num::Cx::new(x, y), c64);
        dz = fz.convert::<FloatExp>() * dz + fc.convert::<FloatExp>();
        aux.clear();
        z = map.step(&mut e, &z, &mut aux)?;
        if !visit(n, &z, dz) {
            break;
        }
    }
    Some((z, dz))
}

/// Ball-Periode: erstes n mit |Z_n − z₀| < r·|dZ_n/dc| (dann liegt ein Kern der Periode n in der
/// Scheibe vom Radius r um c).
pub fn ball_period(f: FormulaId, params: &[f64; 4], c: &CFixed, radius: f64, max_p: u64) -> Option<u32> {
    use fz_num::FloatExp;
    let (a, b) = z0_of(f);
    let z0 = CFixed::from_f64(a, b, c.frac());
    let r = FloatExp::from_f64(radius);
    let mut found = None;
    crit_orbit(f, params, c, max_p, |n, z, dz| {
        let d = z.sub(&z0);
        let dn = fz_num::Cx::new(d.re.to_floatexp(), d.im.to_floatexp()).abs();
        // Nova: Periode 1 ist das Konvergenzgebiet des Fixpunkts (kein Inneres)
        let pmin = if f == FormulaId::Nova { 2 } else { 1 };
        if n >= pmin && dn < r * dz.abs() {
            found = Some(n as u32);
            return false;
        }
        mag2(z) < 1e8
    })?;
    found
}

/// Newton zum Kern der Periode p ab c (Z_p(c) = z₀). `None` ohne Konvergenz.
pub fn nucleus(f: FormulaId, params: &[f64; 4], c: &CFixed, p: u32) -> Option<CFixed> {
    use fz_num::Cx;
    let fr = c.frac();
    let (a, b) = z0_of(f);
    let z0 = CFixed::from_f64(a, b, fr);
    let mut c = c.clone();
    for _ in 0..60 {
        let (zp, dz) = crit_orbit(f, params, &c, p as u64, |_, _, _| true)?;
        let d = zp.sub(&z0);
        let step = Cx::new(d.re.to_floatexp(), d.im.to_floatexp()) / dz;
        let sx = Fixed::from_floatexp(step.re, fr);
        let sy = Fixed::from_floatexp(step.im, fr);
        c = c.sub(&CFixed::new(sx, sy));
        let l = step.re.log2_abs().max(step.im.log2_abs());
        if l < -(64.0 * fr as f64) + 40.0 {
            // echte Periode p (nicht ein Teiler: der Kern des Teilers erfüllt Z_p = z₀ auch)
            let mut first = 0u64;
            crit_orbit(f, params, &c, p as u64, |n, z, _| {
                let d = z.sub(&z0);
                if first == 0 && mag2(&d) < 1e-40 {
                    first = n;
                }
                first == 0
            })?;
            return (first == p as u64).then_some(c);
        }
        if !l.is_finite() || l > 4.0 {
            return None;
        }
    }
    None
}

/// Ort mit Mitte `c` (Festkomma) und sonst den Werten von `loc`.
fn with_center(loc: &Location, c: &CFixed) -> Location {
    let bits = 64 * c.frac() as u32;
    let mut l = loc.clone();
    l.center_re = c.re.to_ibig(bits);
    l.center_im = c.im.to_ibig(bits);
    l.frac_bits = bits;
    l
}

pub fn center_cfixed(loc: &Location, h: u32) -> CFixed {
    let bits = (fz_core::location::bits_for_zoom(loc.zoom_log2, h) + 64).max(loc.frac_bits).div_ceil(64) * 64;
    let fr = limbs_for_bits(bits);
    let sh = (bits - loc.frac_bits) as usize;
    CFixed::new(
        Fixed::from_ibig(&(&loc.center_re << sh), bits, fr),
        Fixed::from_ibig(&(&loc.center_im << sh), bits, fr),
    )
}

/// Minibrot-Kette der K5-Parameterebene: Ball-Periode im Bild und Newton zum Kern (kleinste Periode
/// im Bild), Zoom so, dass das Minibrot 5–30 % des Bildes füllt, dann ein Stück neben das Minibrot
/// (in seine Verzierung) und × 2^5 vergrößern: die nächste Ball-Periode ist größer. Liefert je Ziel
/// den Ort (Mitte neben dem jüngsten Kern, dessen Minibrot im Bild liegt) und die Periode.
pub fn minibrot_chain(start: &Location, targets: &[f64], cap: u64, _step: f64) -> Vec<(Location, u32)> {
    let f = start.formula;
    let mut loc = start.clone();
    let (w, h) = (32u32, 18u32);
    let trace = std::env::var("FZ_TRACE").is_ok();
    let mut out = Vec::new();
    let mut period = 0u32;
    let interior_frac = |l: &Location| -> f64 {
        let (img, _, _) = render_generic_fast(l, w, h);
        img.pixels.iter().filter(|p| p.flags & flags::INTERIOR != 0).count() as f64 / (w * h) as f64
    };
    for &target in targets {
        let mut guard = 0;
        while guard < 200 {
            guard += 1;
            let c = center_cfixed(&loc, h);
            let r = FrameSpec::new(&loc, w, h).half_diagonal().to_f64();
            let Some(p) = ball_period(f, &loc.params, &c, r, cap / 4) else {
                loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 1.0 / 4.0, w, h);
                continue;
            };
            let Some(nc) = nucleus(f, &loc.params, &c, p) else {
                if trace {
                    eprintln!("  Ball p {p} bei 2^{:.1}: Newton ohne Kern", loc.zoom_log2);
                }
                loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 2.0, w, h);
                continue;
            };
            period = p;
            loc = with_center(&loc, &nc);
            loc.max_iter = (20 * p as u64).clamp(2000, cap);
            // Minibrot sichtbar: 5–30 % Inneres
            let mut fr = interior_frac(&loc);
            let mut k = 0;
            while !(0.05..=0.3).contains(&fr) && k < 40 {
                k += 1;
                let fac = if fr > 0.3 { 0.5 } else { 2.0 };
                loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, fac, w, h);
                fr = interior_frac(&loc);
            }
            if trace {
                eprintln!("  Kern p {p} bei 2^{:.1}, Inneres {:.0} %, it {}", loc.zoom_log2, 100.0 * fr, loc.max_iter);
            }
            if loc.zoom_log2 >= target {
                break;
            }
            // neben das Minibrot (rechts der Mitte) und tiefer
            loc.center_on_pixel(w as f64 * 0.5 + h as f64 * 0.45, h as f64 * 0.5 + 0.37, w, h);
            loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 32.0, w, h);
        }
        out.push((loc.clone(), period));
    }
    out
}
