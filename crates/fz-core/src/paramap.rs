//! Deep-Weg je (Formel, Modus): Wegwahl, Arbeitsort und exakte Pixelabbildungen (ADR 005,
//! Herleitung `docs/herleitung/paramap.md`, Plan `docs/herleitung/tiefzoom-alle-formeln.md` §4.2, §5).
//!
//! - [`deep_plan`] sagt, ob und wie ein Ort über den Deep-Weg läuft: Parameterebene (K1/K2),
//!   Julia-Modus (K1/K2 und Lambda), Kehrwert-Mandelbrot und Lambda (K3, Parametertransformation
//!   auf den Mandelbrot-Weg).
//! - [`work_location`] bildet den Ort in den Raum ab, in dem Referenz, Wiederverwendung,
//!   BLA-Radius und Zahlentyp entschieden werden („Arbeitsort“): bei K3 die c- bzw. μ-Ebene des
//!   Mandelbrot-Wegs (Mitte hochgenau transformiert, Zoom und Drehung aus der lokalen Ähnlichkeit),
//!   sonst der Ort selbst.
//! - Die **Pixel** bildet der Kern dagegen exakt ab ([`PixelMap`]): `δc = −δp/(P(P+δp))`
//!   (Kehrwert), `δμ = (δc/4)(2 − 2C − δc)` (Lambda). Die lokale Ähnlichkeit dient nur der
//!   Verwaltung; ihre Verzerrung über das Bild (relativ `|δp/P|`) geht nicht in die Rechnung ein.

// `!(a < b)` ist Absicht: NaN gilt als „nicht kleiner“ (kein Deep-Weg bzw. unbeschränkt).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use dashu_int::{IBig, UBig};
use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

use crate::formula::{ComputePath, FormulaId};
use crate::location::{Location, bits_for_zoom, fixed_pair_to_cfexp, fixed_to_f64};
use crate::types::{CFexp, Fexp};

/// Wie die Pixel eines Bildes auf den Deep-Weg abgebildet werden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelMap {
    /// Parameterebene: `c = p`, `δc = (Mitte − C_ref) + rot(Versatz)·s`, `δz₀ = 0`.
    Param,
    /// Julia-Modus: `z₀ = p`, `δz₀ = (Mitte − Z₀_ref) + rot(Versatz)·s`, `δc = 0`; Rebasing auf den
    /// kritischen Orbit (Spur 1 des Referenzsatzes).
    Julia,
    /// Kehrwert-Mandelbrot: Pixel `p = P + δp` (Mitte `P`), Mandelbrot bei `c = 1/p`:
    /// `δc = −δp/(P(P + δp)) + (1/P − C_ref)`.
    Inverse,
    /// Lambda `z' = c·z(1 − z)`, `z₀ = ½`, als Mandelbrot in `w = c(½ − z)` bei `μ = c/2 − c²/4`:
    /// `δμ = (δc/4)(2 − 2C − δc) + (μ(C) − μ_ref)`. Flucht über `z = ½ − w/c`.
    Lambda,
}

/// Plan des Deep-Wegs für einen Ort.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DeepPlan {
    pub map: PixelMap,
    /// Formel des Rechenwegs (Delta-Formel, Referenzorbit, BLA). K3: Mandelbrot.
    pub formula: FormulaId,
    /// Fluchttest über `z = ½ − w/c` statt `|w| > R` (Lambda, auch im Julia-Modus mit `c = k`).
    pub lambda_escape: bool,
}

impl DeepPlan {
    /// Julia-Modus (Referenzsatz mit kritischem Orbit)?
    pub fn is_julia(&self) -> bool {
        self.map == PixelMap::Julia
    }

    /// Allgemeine Klasse (K4/K5, P4 Welle C): Referenzsatz `crate::hpstep::GenSet`, Pixelschleife
    /// `crate::render::pixel_generic` (statt `Reference::julia`/`render::deep`).
    pub fn is_generic(&self) -> bool {
        crate::hpstep::supported(self.formula)
    }

    /// Transzendente Klasse K7 (P4-C2): Referenzsatz `crate::hpstep::GenSet` mit Schritten aus
    /// `crate::hp_trans`, Pixelschleife `crate::render::delta_trans` (CPU) bzw. `deep_trans.wgsl`.
    pub fn is_trans(&self) -> bool {
        crate::hp_trans::supported(self.formula)
    }

    /// Klassen K6/K8 (P4-C3): Referenzsatz aus `crate::hp_two`, Pixelschleife
    /// `crate::render::delta_two` (Sierpiński: `crate::render::sierpinski_exact`, ohne Referenz).
    pub fn is_two(&self) -> bool {
        crate::hp_two::handles(self.formula)
    }

    /// Klasse K9 Lyapunov (P4-C4): Referenzsatz mit Phasen-Spuren aus `crate::hp_lyap`,
    /// Pixelschleife `crate::render::lyapunov_deep`.
    pub fn is_lyap(&self) -> bool {
        self.formula == FormulaId::Lyapunov
    }

    /// P4-C4: Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid (Referenzsatz `crate::hp_labor`,
    /// Pixelschleife `crate::render::delta_hybrid`).
    pub fn is_labor(&self) -> bool {
        crate::hp_labor::formula_of_module(self.formula)
    }

    /// Eine der Pixelschleifen von P4-C4 (`crate::render::c4`).
    pub fn is_c4(&self) -> bool {
        self.is_lyap() || self.is_labor()
    }

    /// Kurzname für Statuszeile und Protokoll.
    pub fn label_de(&self) -> &'static str {
        match (self.map, self.lambda_escape) {
            (PixelMap::Param, _) => "Parameterebene",
            (PixelMap::Julia, false) => "Julia",
            (PixelMap::Julia, true) => "Lambda-Julia",
            (PixelMap::Inverse, _) => "Kehrwert",
            (PixelMap::Lambda, _) => "Lambda",
        }
    }
}

/// Grenze des Standard-Wegs mit f32 auf der GPU (`formeln.md` §4): Pixelabstand ≥ max(|Mitte|, 1)·2⁻²⁰.
/// Bis hierhin rechnen Julia-Modus und K3 wie in V1 direkt (bitgleich zu V1, ohne Referenz);
/// darunter über den Deep-Weg.
pub const DIRECT_LIMIT_LOG2: f64 = 20.0;

/// Reicht der direkte Standard-Weg (wie V1) für diesen Ort? (Pixelabstand ≥ max(|Mitte|, 1)·2⁻²⁰)
pub fn direct_ok(loc: &Location, height: u32) -> bool {
    let (re, im) = loc.center_f64();
    let m = re.abs().max(im.abs()).max(1.0);
    let s = loc.spacing(height).log2_abs();
    m.is_finite() && s >= m.log2() - DIRECT_LIMIT_LOG2
}

/// Plan des Deep-Wegs, unabhängig von der Tiefe: Welche Abbildung **kann** dieser Ort nutzen?
/// `None`: kein Deep-Weg (noch nicht umgesetzte Klassen K4–K9, Potenzturm).
pub fn deep_capability(loc: &Location) -> Option<DeepPlan> {
    let f = loc.formula;
    let info = f.info();
    let julia = loc.julia.is_some() && info.julia_capable && !info.pixel_is_z0;
    if info.path == ComputePath::Deep {
        let map = if julia { PixelMap::Julia } else { PixelMap::Param };
        return Some(DeepPlan { map, formula: f, lambda_escape: false });
    }
    match f {
        FormulaId::InverseMandelbrot => {
            Some(DeepPlan { map: PixelMap::Inverse, formula: FormulaId::Mandelbrot, lambda_escape: false })
        }
        FormulaId::Lambda if julia => {
            Some(DeepPlan { map: PixelMap::Julia, formula: FormulaId::Mandelbrot, lambda_escape: true })
        }
        FormulaId::Lambda => Some(DeepPlan { map: PixelMap::Lambda, formula: FormulaId::Mandelbrot, lambda_escape: true }),
        // P4 Welle C (C1): K4 Newton/Halley (Pixelebene = Julia-Abbildung), K5 Nova/Magnet
        // (Parameterebene bzw. Julia-Modus) über die allgemeine Pixelschleife (`crate::hpstep`)
        f if crate::hpstep::supported(f) => {
            let map = if julia || info.pixel_is_z0 { PixelMap::Julia } else { PixelMap::Param };
            Some(DeepPlan { map, formula: f, lambda_escape: false })
        }
        // P4 Welle C (C2): K7 transzendent (Sinus, cosh, Exponential, Potenzturm im λ-Raum; Glynn,
        // Newton sin, Collatz als Pixelebene) über `crate::hp_trans` und `render::delta_trans`
        f if crate::hp_trans::supported(f) => {
            let map = if julia || info.pixel_is_z0 { PixelMap::Julia } else { PixelMap::Param };
            Some(DeepPlan { map, formula: f, lambda_escape: false })
        }
        // P4-C3: K6 (zwei Register: Phoenix, Manowar, Spider, Fibonacci) und K8 (Barnsley,
        // Sierpiński als Pixelebene) über `crate::hp_two` und `render::delta_two` bzw.
        // `render::sierpinski_exact`
        f if crate::hp_two::handles(f) => {
            let map = if julia || info.pixel_is_z0 { PixelMap::Julia } else { PixelMap::Param };
            Some(DeepPlan { map, formula: f, lambda_escape: false })
        }
        // P4-C4: K9 Lyapunov (Ebene der Raten A, B; Phasen-Spuren `crate::hp_lyap`, Pixelschleife
        // `render::lyapunov_deep`)
        FormulaId::Lyapunov => Some(DeepPlan { map: PixelMap::Param, formula: f, lambda_escape: false }),
        // P4-C4: Pol-Mandelbrot, Magnet-Potenz (ganzzahliges b), Newton-Hybrid mit Phasen-Spuren
        // (`crate::hp_labor`, Pixelschleife `render::delta_hybrid`)
        f if crate::hp_labor::handles(f, &loc.params) => {
            let map = if julia { PixelMap::Julia } else { PixelMap::Param };
            Some(DeepPlan { map, formula: f, lambda_escape: false })
        }
        _ => None,
    }
}

/// Wegwahl je (Formel, Modus, Zoom) (engine.md §2.1, ADR 005):
/// - K1/K2 in der Parameterebene: immer Deep (wie V1).
/// - Julia-Modus und K3: flach wie V1 direkt (Standard-Weg, [`direct_ok`]), darunter Deep.
///   Kehrwert-Mandelbrot zusätzlich nur, wenn das Bild den Pol `p = 0` nicht berührt (halbe
///   Diagonale < |P|/2); dort sind alle Pixel ohnehin nach einem Schritt entkommen.
///
/// `None`: Standard-Weg.
pub fn deep_plan(loc: &Location, width: u32, height: u32) -> Option<DeepPlan> {
    let plan = deep_capability(loc)?;
    // K1/K2 in der Parameterebene immer Deep; allgemeine Klassen (K4/K5) wie Julia/K3 erst
    // unterhalb der f32-Grenze des Standard-Wegs (flach bitgleich zu V1)
    if plan.map == PixelMap::Param && plan.formula == loc.formula && !plan.is_generic() && !plan.is_trans() && !plan.is_two() && !plan.is_c4() {
        return Some(plan);
    }
    if direct_ok(loc, height) {
        return None;
    }
    if plan.map == PixelMap::Inverse {
        let (re, im) = loc.center_f64();
        let r = half_diagonal(loc, width, height).to_f64();
        if !(r < 0.5 * re.hypot(im)) {
            return None;
        }
    }
    Some(plan)
}

/// Halbe Bilddiagonale (Ort, Bildgröße).
fn half_diagonal(loc: &Location, width: u32, height: u32) -> Fexp {
    let s = loc.spacing(height);
    let d = ((width as f64).powi(2) + (height as f64).powi(2)).sqrt() * 0.5;
    Fexp::new(s.m * d, s.e)
}

/// Größter Betrag der Pixelabbildung über das Bild (Schranke): `|δc|_max` des Arbeitsraums relativ
/// zur transformierten Mitte. Für Param/Julia die halbe Diagonale.
pub fn mapped_radius(plan: &DeepPlan, loc: &Location, width: u32, height: u32) -> Fexp {
    let r = half_diagonal(loc, width, height);
    match plan.map {
        PixelMap::Param => r,
        PixelMap::Julia => {
            if plan.lambda_escape {
                // Ähnlichkeit δw = −k·δz
                let (kr, ki) = loc.julia.unwrap_or((1.0, 0.0));
                Fexp::new(r.m * kr.hypot(ki), r.e)
            } else {
                r
            }
        }
        PixelMap::Inverse => {
            // |δc| = |δp| / (|P|·|P + δp|) ≤ ρ / (|P|(|P| − ρ))
            let (re, im) = loc.center_f64();
            let p = re.hypot(im);
            let rho = r.to_f64();
            if !(rho < p) {
                return Fexp::from_f64(f64::MAX);
            }
            Fexp::from_f64(rho / (p * (p - rho)))
        }
        PixelMap::Lambda => {
            // |δμ| = |δc|·|2 − 2C − δc|/4 ≤ ρ(|2 − 2C| + ρ)/4 (ρ als floatexp, Faktor in f64)
            let (re, im) = loc.center_f64();
            let k = (2.0 - 2.0 * re).hypot(-2.0 * im);
            let rho = r.to_f64();
            let fac = (k + if rho.is_finite() { rho } else { 0.0 }) * 0.25;
            Fexp::new(r.m * fac, r.e)
        }
    }
}

/// Arbeitsort: der Ort im Raum des Rechenwegs (Referenz, Wiederverwendung, BLA, Zahlentyp).
///
/// - Param, Julia (K1/K2): der Ort selbst (mit genug Nachkommabits für den Julia-Parameter).
/// - Kehrwert: Mandelbrot bei `C = 1/P` (Festkomma-Division, exakt gerundet), Zoom `·|P|²`,
///   Drehung `θ + 180° − 2·arg P`.
/// - Lambda: Mandelbrot bei `μ(C) = C/2 − C²/4`, Zoom und Drehung aus `μ'(C) = (1 − C)/2` (in der
///   Nähe der Verzweigung `C = 1` aus der Schranke [`mapped_radius`]).
/// - Lambda-Julia: Mandelbrot-Julia bei `μ(k)` mit Mitte `W₀ = k(½ − Z₀)`, Zoom `/|k|`,
///   Drehung `θ + arg(−k)` (die Abbildung `δw = −k·δz` ist eine exakte Ähnlichkeit).
///
/// `height`, `width`: Bildgröße (für die Präzision). Der Arbeitsort hat mindestens
/// `bits_for_zoom(Arbeitszoom, H)` Nachkommabits.
pub fn work_location(plan: &DeepPlan, loc: &Location, width: u32, height: u32) -> Location {
    match (plan.map, plan.lambda_escape) {
        (PixelMap::Param, _) => loc.clone(),
        (PixelMap::Julia, false) => {
            let mut w = loc.clone();
            let need = bits_for_zoom(w.zoom_log2, height).max(w.julia_bits());
            w.ensure_precision(height);
            if need > w.frac_bits {
                let sh = (need - w.frac_bits) as usize;
                w.center_re = &w.center_re << sh;
                w.center_im = &w.center_im << sh;
                w.frac_bits = need;
            }
            w
        }
        (PixelMap::Julia, true) => lambda_julia_work(loc, height),
        (PixelMap::Inverse, _) => inverse_work(loc, width, height),
        (PixelMap::Lambda, _) => lambda_work(loc, width, height),
    }
}

/// Festkomma-Produkt `round(a·b / 2^bits)`.
fn fx_mul(a: &IBig, b: &IBig, bits: u32) -> IBig {
    round_shr(&(a * b), bits as usize)
}

/// `round(v / 2^sh)` (symmetrisch).
fn round_shr(v: &IBig, sh: usize) -> IBig {
    if sh == 0 {
        return v.clone();
    }
    let neg = *v < IBig::ZERO;
    let a: UBig = v.clone().into_parts().1;
    let r = IBig::from((a + (UBig::ONE << (sh - 1))) >> sh);
    if neg { -r } else { r }
}

/// `round(num / den)` für den > 0.
fn round_div(num: &IBig, den: &IBig) -> IBig {
    let neg = *num < IBig::ZERO;
    let a: UBig = num.clone().into_parts().1;
    let d: UBig = den.clone().into_parts().1;
    let r = IBig::from((a + (&d >> 1usize)) / d);
    if neg { -r } else { r }
}

/// Mitte mit mindestens `bits` Nachkommabits (verlustfrei).
fn center_at(loc: &Location, bits: u32) -> (IBig, IBig, u32) {
    if bits > loc.frac_bits {
        let sh = (bits - loc.frac_bits) as usize;
        (&loc.center_re << sh, &loc.center_im << sh, bits)
    } else {
        (loc.center_re.clone(), loc.center_im.clone(), loc.frac_bits)
    }
}

/// Arbeitsort aus Mitte, Zoom, Drehung (Formel Mandelbrot, ohne Julia).
fn mandel_work(loc: &Location, re: IBig, im: IBig, bits: u32, zoom_log2: f64, rotation_deg: f64) -> Location {
    let mut w = loc.clone();
    w.formula = FormulaId::Mandelbrot;
    w.center_re = re;
    w.center_im = im;
    w.frac_bits = bits;
    w.zoom_log2 = zoom_log2;
    w.rotation_deg = rotation_deg.rem_euclid(360.0);
    w.julia = None;
    w.julia_hp = None;
    w
}

fn inverse_work(loc: &Location, _width: u32, height: u32) -> Location {
    let (pr, pi) = loc.center_f64();
    let p_abs2 = pr * pr + pi * pi;
    // c-Raum: Zoom · |P|², Drehung θ + 180° − 2·arg P
    let zoom_c = loc.zoom_log2 + p_abs2.log2();
    let rot_c = loc.rotation_deg + 180.0 - 2.0 * pi.atan2(pr).to_degrees();
    let bits_c = bits_for_zoom(zoom_c, height).max(bits_for_zoom(loc.zoom_log2, height));
    let (re, im, f) = center_at(loc, loc.frac_bits);
    let n = &re * &re + &im * &im; // |P|²·2^(2F)
    if n == IBig::ZERO {
        // Pol: kein sinnvoller Arbeitsort (deep_plan schließt das aus)
        return mandel_work(loc, IBig::ZERO, IBig::ZERO, bits_c, zoom_c.min(0.0), rot_c);
    }
    // C = conj(P)/|P|² = (pr, −pi)·2^F / N  →  Festkomma mit bits_c: · 2^(F + bits_c) / N
    let sh = (f + bits_c) as usize;
    let cre = round_div(&(&re << sh), &n);
    let cim = -round_div(&(&im << sh), &n);
    mandel_work(loc, cre, cim, bits_c, zoom_c, rot_c)
}

fn lambda_work(loc: &Location, width: u32, height: u32) -> Location {
    let (cr, ci) = loc.center_f64();
    // μ'(C) = (1 − C)/2; nahe C = 1 begrenzt die Schranke über das ganze Bild
    let d = 0.5 * (1.0 - cr).hypot(ci);
    let plan = DeepPlan { map: PixelMap::Lambda, formula: FormulaId::Mandelbrot, lambda_escape: true };
    let rho_mu = mapped_radius(&plan, loc, width, height).log2_abs();
    let rho = half_diagonal(loc, width, height).log2_abs();
    // effektiver Abstandsfaktor: max(|μ'(C)|, Schranke/Radius) – deckt die Verzweigung ab
    let fac_log2 = d.log2().max(rho_mu - rho).max(-1e6);
    let zoom_mu = loc.zoom_log2 - fac_log2;
    let rot_mu = loc.rotation_deg + (-ci).atan2(1.0 - cr).to_degrees();
    // Präzision: lokal |μ'(c)| ≥ max(|μ'(C)|, Pixelabstand/4)
    let s_log2 = loc.spacing(height).log2_abs();
    let local = d.log2().max(s_log2 - 2.0);
    let extra = (-local).max(0.0).ceil() as u32;
    let bits = bits_for_zoom(loc.zoom_log2, height).max(bits_for_zoom(zoom_mu, height)) + extra + 8;
    let (re, im, f) = center_at(loc, bits);
    // μ = C/2 − C²/4 (Festkomma mit f Bits)
    let sq_re = fx_mul(&re, &re, f) - fx_mul(&im, &im, f);
    let sq_im = fx_mul(&re, &im, f) << 1usize;
    let mre = (&re >> 1usize) - round_shr(&sq_re, 2);
    let mim = (&im >> 1usize) - round_shr(&sq_im, 2);
    mandel_work(loc, mre, mim, f, zoom_mu, rot_mu)
}

fn lambda_julia_work(loc: &Location, height: u32) -> Location {
    let (kr, ki) = loc.julia.unwrap_or((1.0, 0.0));
    let k_abs = kr.hypot(ki);
    let zoom_w = loc.zoom_log2 - k_abs.log2();
    let rot_w = loc.rotation_deg + (-ki).atan2(-kr).to_degrees();
    let bits = bits_for_zoom(loc.zoom_log2, height).max(bits_for_zoom(zoom_w, height)).max(loc.julia_bits()) + 8;
    let (zr, zi, f) = center_at(loc, bits);
    let (kre, kim) = loc.julia_fixed(f).unwrap_or((IBig::ONE << f as usize, IBig::ZERO));
    // W₀ = k(½ − Z₀)
    let ur = (IBig::ONE << (f as usize - 1)) - &zr;
    let ui = -zi;
    let wre = fx_mul(&kre, &ur, f) - fx_mul(&kim, &ui, f);
    let wim = fx_mul(&kre, &ui, f) + fx_mul(&kim, &ur, f);
    // μ(k) = k/2 − k²/4
    let sq_re = fx_mul(&kre, &kre, f) - fx_mul(&kim, &kim, f);
    let sq_im = fx_mul(&kre, &kim, f) << 1usize;
    let mre = (&kre >> 1usize) - round_shr(&sq_re, 2);
    let mim = (&kim >> 1usize) - round_shr(&sq_im, 2);
    let mut w = mandel_work(loc, wre, wim, f, zoom_w, rot_w);
    w.set_julia_hp(mre, mim, f);
    w
}

/// Exakte Pixelabbildung eines Bildes (für CPU und GPU): aus dem Pixelversatz `d` (gedreht, mal
/// Pixelabstand, relativ zur Bildmitte des **Orts**) wird die Abweichung im Arbeitsraum relativ zur
/// **Arbeitsmitte**. Param/Julia: identisch (der Arbeitsort ist der Ort).
#[derive(Clone, Copy, Debug)]
pub struct MapParams {
    pub map: PixelMap,
    /// Kehrwert: `P` (Mitte des Orts); Lambda: `C` (Mitte des Orts). Als floatexp-Paar.
    pub center: CFexp,
}

impl MapParams {
    pub fn new(plan: &DeepPlan, loc: &Location) -> MapParams {
        let center = match plan.map {
            PixelMap::Inverse | PixelMap::Lambda => fixed_pair_to_cfexp(&loc.center_re, &loc.center_im, loc.frac_bits),
            _ => CFexp::ZERO,
        };
        MapParams { map: plan.map, center }
    }

    /// Abweichung im Arbeitsraum für den Pixelversatz `d` (floatexp). Kehrwert: `−d/(P(P+d))`
    /// (unendlich am Pol); Lambda: `(d/4)(2 − 2C − d)`.
    #[inline]
    pub fn map(&self, d: Cx<FloatExp>) -> Cx<FloatExp> {
        match self.map {
            PixelMap::Param | PixelMap::Julia => d,
            PixelMap::Inverse => {
                let p = crate::hp::cx_fe(self.center);
                let q = p + d;
                let den = p * q;
                -(d / den)
            }
            PixelMap::Lambda => {
                let c = crate::hp::cx_fe(self.center);
                let two = Cx::new(FloatExp::from_f64(2.0), FloatExp::zero());
                (d * (two - c.mul2() - d)).scale(0.25)
            }
        }
    }

    /// Pixelparameter `c = C + d` als f64 (Lambda: für den Fluchttest `z = ½ − w/c`).
    #[inline]
    pub fn pixel_c64(&self, d: Cx<FloatExp>) -> Cx<f64> {
        let c = crate::hp::cx_fe(self.center) + d;
        Cx::new(c.re.to_f64(), c.im.to_f64())
    }
}

/// Exakter Arbeitsraum-Versatz eines Punkts `(re, im)` (Festkomma mit `loc.frac_bits`) zur
/// Arbeitsmitte, in Hochpräzision (Tests, Gegenproben): Kehrwert `1/p − 1/P`, Lambda `μ(p) − μ(C)`.
pub fn mapped_point_hp(plan: &DeepPlan, loc: &Location, work: &Location, re: &IBig, im: &IBig) -> CFexp {
    let f = work.frac_bits.max(loc.frac_bits);
    let sh = |v: &IBig, from: u32| -> IBig { v << (f - from) as usize };
    let (pr, pi) = (sh(re, loc.frac_bits), sh(im, loc.frac_bits));
    let (wr, wi) = (sh(&work.center_re, work.frac_bits), sh(&work.center_im, work.frac_bits));
    let (vr, vi) = match plan.map {
        PixelMap::Inverse => {
            let n = &pr * &pr + &pi * &pi;
            if n == IBig::ZERO {
                return CFexp::new(f64::MAX, 0.0, 0);
            }
            let s = 2 * f as usize;
            (round_div(&(&pr << s), &n), -round_div(&(&pi << s), &n))
        }
        PixelMap::Lambda => {
            let sq_re = fx_mul(&pr, &pr, f) - fx_mul(&pi, &pi, f);
            let sq_im = fx_mul(&pr, &pi, f) << 1usize;
            ((&pr >> 1usize) - round_shr(&sq_re, 2), (&pi >> 1usize) - round_shr(&sq_im, 2))
        }
        _ => (pr, pi),
    };
    fixed_pair_to_cfexp(&(vr - wr), &(vi - wi), f)
}

/// Lambda-Fluchttest: `z = ½ − w·(1/c)`; Rückgabe `|z|²` (NaN bei `c = 0`: nie entkommen, wie V1).
#[inline]
pub fn lambda_z_norm(w: Cx<f64>, inv_c: Cx<f64>) -> f64 {
    let z = Cx::new(0.5, 0.0) - w * inv_c;
    z.norm()
}

/// Mitte des Orts als f64 (Hilfe für Anzeige/Tests).
pub fn center_f64_of(loc: &Location) -> (f64, f64) {
    (fixed_to_f64(&loc.center_re, loc.frac_bits), fixed_to_f64(&loc.center_im, loc.frac_bits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans() {
        let mut m = Location::default_for(FormulaId::Mandelbrot);
        assert_eq!(deep_plan(&m, 64, 36).unwrap().map, PixelMap::Param);
        m.julia = Some((-0.8, 0.156));
        // flach: Standard-Weg wie V1
        assert!(deep_plan(&m, 64, 36).is_none());
        m.zoom_log2 = 60.0;
        assert_eq!(deep_plan(&m, 64, 36).unwrap().map, PixelMap::Julia);
        let mut inv = Location::default_for(FormulaId::InverseMandelbrot);
        assert!(deep_plan(&inv, 64, 36).is_none());
        inv.zoom_log2 = 40.0;
        let p = deep_plan(&inv, 64, 36).unwrap();
        assert_eq!((p.map, p.formula), (PixelMap::Inverse, FormulaId::Mandelbrot));
        let mut lam = Location::default_for(FormulaId::Lambda);
        lam.zoom_log2 = 40.0;
        assert_eq!(deep_plan(&lam, 64, 36).unwrap().map, PixelMap::Lambda);
        lam.julia = Some((2.9, 0.2));
        let p = deep_plan(&lam, 64, 36).unwrap();
        assert!(p.is_julia() && p.lambda_escape);
        let mut tet = Location::default_for(FormulaId::Tetration);
        tet.zoom_log2 = 40.0;
        // Potenzturm: K7 (P4-C2), Exponential im λ-Raum
        assert_eq!(deep_plan(&tet, 64, 36).map(|p| p.map), Some(PixelMap::Param));
    }

    #[test]
    fn inverse_work_center_is_reciprocal() {
        let loc = Location::from_decimal(FormulaId::InverseMandelbrot, "1.7", "0.3", 30.0).unwrap();
        let plan = deep_capability(&loc).unwrap();
        let w = work_location(&plan, &loc, 160, 90);
        let (a, b) = w.center_f64();
        let want = Cx::new(1.0f64, 0.0) / Cx::new(1.7, 0.3);
        assert!((a - want.re).abs() < 1e-15 && (b - want.im).abs() < 1e-15, "{a} {b}");
        assert!((w.zoom_log2 - (30.0 + (1.7f64 * 1.7 + 0.09).log2())).abs() < 1e-12);
        // exakte Abbildung eines Pixelversatzes = Differenz der Kehrwerte (Hochpräzision)
        let mp = MapParams::new(&plan, &loc);
        let (px, py) = loc.pixel_point(5.0, 7.0, 160, 90);
        let d = crate::hp::cx_fe(loc.offset_of(&px, &py));
        let got = mp.map(d);
        let want = crate::hp::cx_fe(mapped_point_hp(&plan, &loc, &w, &px, &py));
        let err = (got - want).abs();
        assert!(err.log2_abs() < want.abs().log2_abs() - 48.0, "{got:?} {want:?}");
    }

    #[test]
    fn lambda_work_center_and_map() {
        let loc = Location::from_decimal(FormulaId::Lambda, "3.2", "0.7", 30.0).unwrap();
        let plan = deep_capability(&loc).unwrap();
        let w = work_location(&plan, &loc, 160, 90);
        let (a, b) = w.center_f64();
        let c = Cx::new(3.2f64, 0.7);
        let mu = c.scale(0.5) - c.sqr().scale(0.25);
        assert!((a - mu.re).abs() < 1e-14 && (b - mu.im).abs() < 1e-14);
        let mp = MapParams::new(&plan, &loc);
        let (px, py) = loc.pixel_point(150.0, 3.0, 160, 90);
        let d = crate::hp::cx_fe(loc.offset_of(&px, &py));
        let got = mp.map(d);
        let want = crate::hp::cx_fe(mapped_point_hp(&plan, &loc, &w, &px, &py));
        let err = (got - want).abs();
        assert!(err.log2_abs() < want.abs().log2_abs() - 48.0, "{got:?} {want:?}");
    }

    #[test]
    fn lambda_julia_is_similarity() {
        let mut loc = Location::from_decimal(FormulaId::Lambda, "0.31", "-0.12", 30.0).unwrap();
        loc.julia = Some((2.9, 0.2));
        let plan = deep_capability(&loc).unwrap();
        let w = work_location(&plan, &loc, 160, 90);
        // Mitte W₀ = k(½ − Z₀), Parameter μ(k)
        let k = Cx::new(2.9f64, 0.2);
        let w0 = k * (Cx::new(0.5, 0.0) - Cx::new(0.31, -0.12));
        let (a, b) = w.center_f64();
        assert!((a - w0.re).abs() < 1e-14 && (b - w0.im).abs() < 1e-14);
        let mu = k.scale(0.5) - k.sqr().scale(0.25);
        let (mr, mi) = w.julia.unwrap();
        assert!((mr - mu.re).abs() < 1e-14 && (mi - mu.im).abs() < 1e-14);
        // Pixelversatz im Arbeitsraum = −k · Pixelversatz im Ort
        let d = loc.pixel_offset(10.0, 20.0, 160, 90);
        let dw = w.pixel_offset(10.0, 20.0, 160, 90);
        let (dr, di) = d.to_f64();
        let want = -(k * Cx::new(dr, di));
        let (gr, gi) = dw.to_f64();
        assert!((gr - want.re).abs() < 1e-12 * want.abs() && (gi - want.im).abs() < 1e-12 * want.abs());
    }
}
