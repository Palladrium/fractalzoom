//! Ziel-Tiefen zu einem Minibrot (Halbierungsregel), Symmetriezentrum und Inflection-Vorschau.
//! Reine Funktionen (Entdecken V2, Paket E-B; Herleitung `docs/entwurf/entdecken-v2.md` §3.2–3.3).
//!
//! **Halbierungsregel im logarithmischen Zoom.** Nahe einem Kern `c_p` (Periode p, komplexe Größe s)
//! verhält sich die Rückkehrabbildung wie `w ↦ w^d + c'` mit `c' = (c − c_p)/s`. Liegt `|c'|` in der
//! Zone k (`R^{d^{-k}} < |c'| < R^{d^{-k+1}}`), läuft der Orbit nach k Extra-Umläufen wie ein Parameter
//! des äußeren Musters: Die Form, die beim Abzweig im Maßstab r (halbe Bildhöhe) zu sehen war, erscheint
//! **d^k-fach** bei
//!
//! ```text
//! ρ_k = r^{d^{-k}} · |s|^{1 − d^{-k}}      (Anteil 1 − d^{-k} des log-Wegs von r nach |s|)
//! ```
//!
//! In Zoom-Exponenten (Zoom Z ⇔ Bildhöhe 4/Z, halbe Höhe 2/Z): `z_k = z_now + (1 − d^{-k})·(z_s − z_now)`
//! mit `z_s` = Zoom, bei dem die halbe Bildhöhe `|s|` ist. Wir rechnen **relativ** zum tatsächlichen s
//! und zur aktuellen Ansicht, nicht mit festen Exponenten (robuster als feste Faktoren).
//!
//! **Symmetriezentrum** (d = 2): `c'² + c' = (c' + ½)² − ¼`, also liegt die Mitte der verdoppelten
//! Form bei `c' = −½`, d. h. bei `c_p − s/2`. Für d > 2 nehmen wir `c_p` (die Verschiebung ist dort
//! gegenüber der Bildgröße der Formstufen vernachlässigbar).
//!
//! **Eingebettete Julia-Menge („Julia-Form“):** Größe ≈ `√(s_O·s)` (äußere Struktur s_O); ohne
//! Kenntnis von s_O die Faustregel `|s|^{3/4}`. Als zweite Schätzung dient die Atom-Domäne
//! ([`crate::nucleus::NucleusDetails::atom_size`]).
//!
//! **Inflection-Vorschau:** Das Bild der Formstufe k um das Symmetriezentrum entsteht aus dem
//! **vorhandenen** Bild: Ein Vorschaupixel bei `c` liest das aktuelle Bild beim äußeren Parameter
//! `c_p + s·w_{k+1}` mit `w_1 = c'`, `w_{j+1} = w_j^d + c'`. Für k = 1, d = 2 ist das genau die
//! Inflection-Abbildung `c ↦ f + (c − f)²/s − s/4` um `f = c_p − s/2` (bis auf die Konstante
//! `c_p − s/4` die bekannte Form `f + u²/ρ`).

use fz_i18n::{tr, trf};
use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};

use crate::hp::{self, RefPoint};
use crate::location::Location;
use crate::types::{CFexp, Fexp};

/// Anteil der Bildhöhe, den das Minibrot am Ziel „Minibrot“ füllt (wie V1).
pub const MINIBROT_FILL: f64 = 0.4;

/// Höchste Formstufe für Ziele (2^3 = 8-fach).
pub const MAX_STAGE: u32 = 3;

/// Komplexe Größe `s = 1/(β·λ^{d/(d−1)})` eines Minibrots: Betrag (log2) und Winkel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComplexSize {
    pub log2: f64,
    /// Drehung des Minibrots (Bogenmaß); für d > 2 bis auf die Wahl der (d−1)-ten Wurzel.
    pub arg: f64,
}

impl ComplexSize {
    pub fn new(size: Fexp, arg: f64) -> ComplexSize {
        ComplexSize { log2: size.log2_abs(), arg }
    }

    /// `s` als komplexe floatexp-Zahl (Vertragsform).
    pub fn to_cfexp(self) -> CFexp {
        let e = self.log2.floor();
        let m = (self.log2 - e).exp2();
        CFexp::new(m * self.arg.cos(), m * self.arg.sin(), e as i32)
    }

    pub fn to_cx(self) -> Cx<FloatExp> {
        hp::cx_fe(self.to_cfexp())
    }

    pub fn abs(self) -> Fexp {
        fexp_from_log2(self.log2)
    }
}

/// Zoom (log2) mit halber Bildhöhe `2^h_log2` (Bildhöhe 4/Z, also halbe Höhe 2/Z).
pub fn zoom_log2_for_half_height(h_log2: f64) -> f64 {
    1.0 - h_log2
}

/// Halbe Bildhöhe (log2) bei Zoom `2^zoom_log2`.
pub fn half_height_log2(zoom_log2: f64) -> f64 {
    1.0 - zoom_log2
}

/// Art eines Ziels zu einem Minibrot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    /// Eingebettete Julia-Menge um das Minibrot (zweifach).
    JuliaForm,
    /// Formstufe k: die aktuelle Form d^k-fach (k = 1: „Form verdoppeln“).
    Shape(u32),
    /// Das Minibrot selbst.
    Minibrot,
    /// Spiralzentrum (Misiurewicz-Punkt): Mitte auf dem Punkt, Zoom frei wählbar.
    Spiral,
}

impl TargetKind {
    /// Kurzer Name für die Oberfläche (ohne Fachbegriffe, in der Sprache der Oberfläche).
    pub fn name_de(self, d: u32) -> String {
        match self {
            TargetKind::JuliaForm => tr("Julia-Form").into(),
            TargetKind::Shape(1) if d == 2 => tr("Form verdoppeln").into(),
            TargetKind::Shape(2) if d == 2 => tr("Form vervierfachen").into(),
            TargetKind::Shape(3) if d == 2 => tr("Form verachtfachen").into(),
            TargetKind::Shape(k) => trf!("Form {}-fach", d.pow(k)),
            TargetKind::Minibrot => tr("Minibrot").into(),
            TargetKind::Spiral => tr("Spiralzentrum").into(),
        }
    }

    /// Drehsymmetrie der Form am Ziel.
    pub fn symmetry(self, d: u32) -> u32 {
        match self {
            TargetKind::JuliaForm => d,
            TargetKind::Shape(k) => d.saturating_pow(k),
            TargetKind::Minibrot | TargetKind::Spiral => 1,
        }
    }

    /// Ziel liegt im Symmetriezentrum (Formstufen, Julia-Form) statt im Kern.
    pub fn at_symmetry_center(self) -> bool {
        matches!(self, TargetKind::JuliaForm | TargetKind::Shape(_))
    }
}

/// Ein Ziel: Art und Zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthTarget {
    pub kind: TargetKind,
    pub zoom_log2: f64,
}

/// Zoom der Formstufe k (d^k-fach) zwischen der aktuellen Ansicht (`z_now`) und dem Minibrot der
/// Größe `2^size_log2`.
pub fn shape_stage_zoom(z_now: f64, size_log2: f64, k: u32, d: u32) -> f64 {
    let z_s = zoom_log2_for_half_height(size_log2);
    let frac = 1.0 - (d.max(2) as f64).powi(-(k as i32));
    z_now + frac * (z_s - z_now)
}

/// Zoom des Ziels „Minibrot“ (füllt [`MINIBROT_FILL`] der Bildhöhe).
pub fn minibrot_zoom(size_log2: f64) -> f64 {
    crate::nucleus::zoom_log2_for_size(fexp_from_log2(size_log2), MINIBROT_FILL)
}

/// Halbe Bildhöhe (log2) der Julia-Form: Faustregel `|s|^{3/4}`; liegt die Atom-Domäne
/// (`atom_log2`) deutlich zwischen Minibrot und `|s|^{1/2}`, wird sie mit der Faustregel gemittelt
/// (geometrisch). Die Atom-Domäne allein streut zu stark (Messung im Test).
pub fn julia_form_half_height_log2(size_log2: f64, atom_log2: Option<f64>) -> f64 {
    let rule = 0.75 * size_log2;
    match atom_log2 {
        Some(a) if a.is_finite() && a > size_log2 + 1.0 && a < 0.5 * size_log2 => 0.5 * (rule + a),
        _ => rule,
    }
}

/// Zoom der Julia-Form.
pub fn julia_form_zoom(size_log2: f64, atom_log2: Option<f64>) -> f64 {
    zoom_log2_for_half_height(julia_form_half_height_log2(size_log2, atom_log2))
}

/// Alle Ziele zu einem Minibrot: Julia-Form, Formstufen 1 … `max_k`, Minibrot. Formstufen, die nicht
/// tiefer als die aktuelle Ansicht liegen (man ist schon tiefer), entfallen.
///
/// **Julia-Form flacher als die Ansicht** (Welle 2, QA Welle 1 §5): Liegt die Faustregel-Tiefe nicht
/// mindestens [`JULIA_MIN_DEEPER_LOG2`] tiefer als die Ansicht, entfällt das Ziel (die Karte zoomte
/// sonst heraus). Die eingebettete Julia-Menge **relativ zur Ansicht** (`ρ = √(r·|s|)`, Entwurf §3.2
/// Punkt 4 mit r = halbe Bildhöhe) ist dann genau die Formstufe 1; die Oberfläche zeigt statt der
/// Julia-Form die nächste tiefere Stufe ([`main_targets`]).
pub fn depth_targets(z_now: f64, size_log2: f64, atom_log2: Option<f64>, d: u32, max_k: u32) -> Vec<DepthTarget> {
    let jz = julia_form_zoom(size_log2, atom_log2);
    let mut v = Vec::new();
    if jz >= z_now + JULIA_MIN_DEEPER_LOG2 {
        v.push(DepthTarget { kind: TargetKind::JuliaForm, zoom_log2: jz });
    }
    let z_s = zoom_log2_for_half_height(size_log2);
    if z_s > z_now + 2.0 {
        for k in 1..=max_k {
            v.push(DepthTarget { kind: TargetKind::Shape(k), zoom_log2: shape_stage_zoom(z_now, size_log2, k, d) });
        }
    }
    v.push(DepthTarget { kind: TargetKind::Minibrot, zoom_log2: minibrot_zoom(size_log2) });
    v
}

/// So viel tiefer (log2) als die Ansicht muss die Julia-Form mindestens liegen, sonst entfällt sie.
pub const JULIA_MIN_DEEPER_LOG2: f64 = 1.0;

/// Die drei Hauptziele der Zielwahl (Bildkarten): Julia-Form, Form verdoppeln, Minibrot. Fehlt die
/// Julia-Form (flacher als die Ansicht), rückt die nächste tiefere Formstufe nach, sodass es – wo
/// möglich – immer drei Karten in wachsender Tiefe sind.
pub fn main_targets(kinds: &[TargetKind]) -> Vec<TargetKind> {
    let mut out: Vec<TargetKind> = Vec::new();
    if kinds.contains(&TargetKind::JuliaForm) {
        out.push(TargetKind::JuliaForm);
    }
    for k in 1..=MAX_STAGE {
        if out.len() >= 2 {
            break;
        }
        if kinds.contains(&TargetKind::Shape(k)) {
            out.push(TargetKind::Shape(k));
        }
    }
    if kinds.contains(&TargetKind::Minibrot) {
        out.push(TargetKind::Minibrot);
    }
    out
}

/// Versatz des Symmetriezentrums zum Kern: `−s/2` für d = 2, sonst 0.
pub fn symmetry_offset(size: ComplexSize, d: u32) -> CFexp {
    if d != 2 {
        return CFexp::ZERO;
    }
    let s = size.to_cfexp();
    CFexp::new(-0.5 * s.re, -0.5 * s.im, s.exp)
}

/// Ort für ein Ziel: Formel, Drehung, Parameter und Iterationen vom Basisort; Mitte = Kern (bzw.
/// Symmetriezentrum), Zoom des Ziels; Präzision passend zu `height`.
pub fn target_location(
    base: &Location,
    nucleus: &RefPoint,
    size: ComplexSize,
    d: u32,
    t: &DepthTarget,
    height: u32,
) -> Location {
    let mut l = base.clone();
    l.julia = None;
    l.julia_hp = None;
    l.zoom_log2 = t.zoom_log2.clamp(crate::location::MIN_ZOOM_LOG2, crate::location::MAX_ZOOM_LOG2);
    let bits = nucleus.frac_bits.max(crate::location::bits_for_zoom(l.zoom_log2, height.max(1)));
    let p = nucleus.with_frac_bits(bits);
    l.center_re = p.re;
    l.center_im = p.im;
    l.frac_bits = bits;
    if t.kind.at_symmetry_center() {
        l.add_offset(symmetry_offset(size, d));
    }
    l.ensure_precision(height.max(1));
    l
}

/// Inflection-Abbildung `c ↦ f + (c − f)²` (Forenthread zum „Inflector Gadget“; nur die Formel).
pub fn inflect(c: Cx<f64>, f: Cx<f64>) -> Cx<f64> {
    let u = c - f;
    f + u * u
}

/// Sofort-Vorschau einer Formstufe aus dem vorhandenen Bild (siehe Moduldoku).
///
/// Alle Größen sind relativ zur aktuellen Ansicht in deren Pixeln gerechnet; die winzigen Größen
/// (s, Pixelabstand der Vorschau) in floatexp, damit es in jeder Tiefe funktioniert.
#[derive(Clone, Debug)]
pub struct InflectionPreview {
    /// Kern relativ zur Mitte der aktuellen Ansicht, in deren (ungedrehten) Pixeln.
    nucleus_px: (f64, f64),
    /// s / Pixelabstand der aktuellen Ansicht (komplex, ungedreht).
    s_px: Cx<FloatExp>,
    /// Versatz des Symmetriezentrums zum Kern geteilt durch s (−½ bei d = 2).
    center_rel: Cx<FloatExp>,
    /// Pixelabstand der Vorschau / s.
    step_rel: FloatExp,
    d: u32,
    k: u32,
    view_w: f64,
    view_h: f64,
}

impl InflectionPreview {
    /// `view`: aktuelle Ansicht (`view_w × view_h` Pixel); `target_zoom_log2`: Zoom der Vorschau,
    /// die `preview_h` Pixel hoch ist.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        view: &Location,
        view_w: u32,
        view_h: u32,
        nucleus: &RefPoint,
        size: ComplexSize,
        d: u32,
        k: u32,
        target_zoom_log2: f64,
        preview_h: u32,
    ) -> InflectionPreview {
        let sp0 = hp::fe_of(view.spacing(view_h));
        let off = hp::cx_fe(nucleus.offset_from(view));
        let (c, s) = view.rotation_cos_sin();
        // in ungedrehte Bildkoordinaten: rot(−θ)·off
        let o = Cx::new(off.re.scale(c) + off.im.scale(s), off.im.scale(c) - off.re.scale(s)).scale_by(FloatExp::one() / sp0);
        let s_cx = size.to_cx();
        let s_rot = Cx::new(s_cx.re.scale(c) + s_cx.im.scale(s), s_cx.im.scale(c) - s_cx.re.scale(s));
        let center_rel = if d == 2 { Cx::new(FloatExp::from_f64(-0.5), FloatExp::zero()) } else { Cx::zero() };
        // Pixelabstand der Vorschau: 4/(Z·H_p)
        let l = 2.0 - target_zoom_log2 - (preview_h.max(1) as f64).log2();
        let step = FloatExp::from_mant_exp((l - l.floor()).exp2(), l.floor() as i64);
        InflectionPreview {
            nucleus_px: (o.re.to_f64(), o.im.to_f64()),
            s_px: s_rot.scale_by(FloatExp::one() / sp0),
            center_rel,
            step_rel: step / s_cx.abs(),
            d,
            k,
            view_w: view_w as f64,
            view_h: view_h as f64,
        }
    }

    /// Quelle im aktuellen Bild (Pixelkoordinaten mit Bruchteil wie [`Location::pixel_offset`], d. h.
    /// Pixel `(x, y)` hat die Mitte bei `x + 0.5`) für Vorschaupixel `(x, y)` einer Vorschau
    /// `pw × ph`. `None`, wenn die Quelle außerhalb des Bildes liegt.
    pub fn source(&self, x: f64, y: f64, pw: u32, ph: u32) -> Option<(f64, f64)> {
        let (sx, sy) = self.source_unclipped(x, y, pw, ph)?;
        (sx >= -0.5 && sy >= -0.5 && sx < self.view_w - 0.5 && sy < self.view_h - 0.5).then_some((sx, sy))
    }

    /// Wie [`Self::source`], ohne Prüfung auf das Bild.
    pub fn source_unclipped(&self, x: f64, y: f64, pw: u32, ph: u32) -> Option<(f64, f64)> {
        let dx = x + 0.5 - pw as f64 / 2.0;
        let dy = ph as f64 / 2.0 - (y + 0.5);
        // Die Vorschau ist wie die Ansicht gedreht: in ungedrehten Koordinaten ist der Versatz (dx, dy)
        // · Pixelabstand; relativ zu s (gedreht): c' = center_rel + (dx, dy)·step/s_rot
        let s_unit = self.s_px.scale_by(FloatExp::one() / self.s_px.abs()); // e^{i·arg s'}
        let u = Cx::new(FloatExp::from_f64(dx), FloatExp::from_f64(dy)).scale_by(self.step_rel) / s_unit;
        let cp = self.center_rel + u;
        // k Extra-Umläufe: w_1 = c', w_{j+1} = w_j^d + c'
        let mut w = cp;
        for _ in 0..self.k {
            let mut p = w;
            for _ in 1..self.d {
                p = p * w;
            }
            w = p + cp;
        }
        let q = self.s_px * w;
        let (qx, qy) = (q.re.to_f64(), q.im.to_f64());
        if !(qx.is_finite() && qy.is_finite()) {
            return None;
        }
        let rx = self.nucleus_px.0 + qx;
        let ry = self.nucleus_px.1 + qy;
        Some((rx + self.view_w / 2.0 - 0.5, self.view_h / 2.0 - ry - 0.5))
    }
}

/// `2^l` als floatexp.
pub fn fexp_from_log2(l: f64) -> Fexp {
    let e = l.floor();
    Fexp::new((l - e).exp2(), e as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::FormulaId;
    use crate::frame::no_progress;
    use crate::location::parse_decimal_fixed;
    use crate::nucleus::{self, NewtonOptions};
    use std::sync::atomic::AtomicBool;

    fn pt(re: &str, im: &str, bits: u32) -> RefPoint {
        RefPoint { re: parse_decimal_fixed(re, bits).unwrap(), im: parse_decimal_fixed(im, bits).unwrap(), frac_bits: bits }
    }

    fn p39() -> (RefPoint, ComplexSize, nucleus::NucleusDetails) {
        let cancel = AtomicBool::new(false);
        let start = pt("-0.7436423016578859", "0.1318265198125947", 128);
        let n = nucleus::newton_nucleus(FormulaId::Mandelbrot, &start, 39, &NewtonOptions::default(), &cancel, &no_progress)
            .unwrap();
        let det = nucleus::nucleus_details(FormulaId::Mandelbrot, &n.point, 39, &cancel).unwrap().unwrap();
        (n.point, ComplexSize::new(n.size, n.size_arg), det)
    }

    #[test]
    fn halving_rule_on_p39_island() {
        // Ansicht bei halber Höhe s^0,5 (t = 0,5): Formstufe k = 1 bei t = 0,75 ± 0,005 (Entwurf E1)
        let (nuc, size, _) = p39();
        let ls = size.log2;
        let z_now = zoom_log2_for_half_height(0.5 * ls);
        let t_of = |z: f64| half_height_log2(z) / ls;
        let z1 = shape_stage_zoom(z_now, ls, 1, 2);
        assert!((t_of(z1) - 0.75).abs() < 0.005, "t = {}", t_of(z1));
        assert!((t_of(shape_stage_zoom(z_now, ls, 2, 2)) - 0.875).abs() < 0.005);
        // Potenz d: Anteil 1 − d^-k
        assert!((t_of(shape_stage_zoom(z_now, ls, 1, 3)) - (0.5 + 0.5 * (2.0 / 3.0))).abs() < 1e-9);
        // Ziele: Mitte = Kern − s/2 bei den Formstufen, Kern beim Minibrot
        let base = Location::default_for(FormulaId::Mandelbrot);
        let ts = depth_targets(z_now, ls, None, 2, 3);
        assert_eq!(ts.first().unwrap().kind, TargetKind::JuliaForm);
        assert_eq!(ts.last().unwrap().kind, TargetKind::Minibrot);
        let shape = ts.iter().find(|t| t.kind == TargetKind::Shape(1)).unwrap();
        let l = target_location(&base, &nuc, size, 2, shape, 720);
        let off = nuc.offset_from(&l); // Kern − Mitte = s/2
        let s = size.to_cfexp().to_f64();
        let (ox, oy) = off.to_f64();
        assert!((ox - 0.5 * s.0).abs() < 1e-3 * size.abs().to_f64() && (oy - 0.5 * s.1).abs() < 1e-3 * size.abs().to_f64());
        let lm = target_location(&base, &nuc, size, 2, ts.last().unwrap(), 720);
        assert!(nuc.offset_from(&lm).log2_abs() < size.log2 - 40.0);
        // Julia-Form: Faustregel s^0,75 bzw. gemittelt mit der Atom-Domäne
        assert!((t_of(julia_form_zoom(ls, None)) - 0.75).abs() < 1e-9);
    }

    #[test]
    fn julia_form_never_zooms_out() {
        // Ansicht schon tiefer als |s|^{3/4}: keine Julia-Form, statt ihrer die nächsten Formstufen
        let ls = -100.0;
        let z_now = zoom_log2_for_half_height(0.8 * ls);
        let ts = depth_targets(z_now, ls, None, 2, 3);
        assert!(ts.iter().all(|t| t.kind != TargetKind::JuliaForm));
        assert!(ts.iter().all(|t| t.zoom_log2 > z_now));
        let kinds: Vec<_> = ts.iter().map(|t| t.kind).collect();
        assert_eq!(main_targets(&kinds), vec![TargetKind::Shape(1), TargetKind::Shape(2), TargetKind::Minibrot]);
        // flache Ansicht: Julia-Form, Form verdoppeln, Minibrot
        let z_flat = zoom_log2_for_half_height(0.3 * ls);
        let kinds: Vec<_> = depth_targets(z_flat, ls, None, 2, 3).iter().map(|t| t.kind).collect();
        assert_eq!(main_targets(&kinds), vec![TargetKind::JuliaForm, TargetKind::Shape(1), TargetKind::Minibrot]);
        // schon tiefer als alle Formstufen: nur das Minibrot
        let z_deep = zoom_log2_for_half_height(0.99 * ls);
        let kinds: Vec<_> = depth_targets(z_deep, ls, None, 2, 3).iter().map(|t| t.kind).collect();
        assert_eq!(main_targets(&kinds), vec![TargetKind::Minibrot]);
    }

    #[test]
    fn julia_form_with_atom_domain_is_plausible() {
        let (_, size, det) = p39();
        let a = det.atom_size.unwrap().log2_abs();
        let h = julia_form_half_height_log2(size.log2, Some(a));
        let t = h / size.log2;
        eprintln!("p39: |s| = 2^{:.2}, Atom-Domäne 2^{a:.2} (t = {:.3}), Julia-Form t = {t:.3}", size.log2, a / size.log2);
        // zwischen der Formstufe 1 eines flachen Abzweigs (0,5) und dem Minibrot
        assert!(t > 0.6 && t < 0.9, "t = {t}, Atom 2^{a}");
    }

    #[test]
    fn inflection_formula() {
        let f = Cx::new(0.25, -0.5);
        let c = Cx::new(1.25, 0.5); // u = 1 + i → u² = 2i
        let r = inflect(c, f);
        assert!((r.re - 0.25).abs() < 1e-15 && (r.im - 1.5).abs() < 1e-15);
    }

    #[test]
    fn inflection_preview_is_point_symmetric_and_exact() {
        // Synthetischer Kern, s = 1e-30·e^{0,3i} (tief: s weit unter f64-Normalbereich der Pixel)
        let mut view = Location::from_decimal(FormulaId::Mandelbrot, "-0.5", "0.25", 80.0).unwrap();
        view.rotation_deg = 20.0;
        let (vw, vh) = (426u32, 240u32);
        view.ensure_precision(vh);
        let sp = view.spacing(vh).to_f64();
        // Kern 30 Pixel rechts, 10 oben (gedreht)
        let mut nl = view.clone();
        nl.pan_pixels(30.0, -10.0, vh);
        let nuc = RefPoint::center_of(&nl);
        let size = ComplexSize { log2: -99.65784284662087, arg: 0.3 }; // |s| ≈ 1e-30
        let r_log2 = half_height_log2(view.zoom_log2);
        let tz = shape_stage_zoom(view.zoom_log2, size.log2, 1, 2);
        let (pw, ph) = (160u32, 90u32);
        let prev = InflectionPreview::new(&view, vw, vh, &nuc, size, 2, 1, tz, ph);
        // Punktsymmetrie um die Vorschaumitte
        for (x, y) in [(10.0, 20.0), (80.0, 44.0), (3.0, 70.0), (150.0, 5.0)] {
            let a = prev.source_unclipped(x, y, pw, ph).unwrap();
            let b = prev.source_unclipped(pw as f64 - 1.0 - x, ph as f64 - 1.0 - y, pw, ph).unwrap();
            assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "{a:?} {b:?}");
        }
        // Exakt: Vorschaupixel u (relativ zu f = c_p − s/2) → c_p + u²/s − s/4 (komplex, Bildebene)
        let (x, y) = (120.0, 30.0);
        let src = prev.source_unclipped(x, y, pw, ph).unwrap();
        let step = 4.0 / (tz.exp2() * ph as f64);
        let (c, s) = view.rotation_cos_sin();
        let (dx, dy) = (x + 0.5 - pw as f64 / 2.0, ph as f64 / 2.0 - (y + 0.5));
        // u in der Ebene (relativ, skaliert mit 1/|s|, um in f64 zu bleiben)
        let sabs = size.log2.exp2();
        let u = Cx::new((dx * c - dy * s) * step / sabs, (dx * s + dy * c) * step / sabs);
        let su = Cx::new(size.arg.cos(), size.arg.sin()); // s/|s|
        let w = (u / su) * (u / su) - Cx::new(0.25, 0.0); // (u/s)² − ¼ in Einheiten von |s|… mal s:
        let q = su * w; // (c − c_p)/|s|
        // Kern in der Bildebene relativ zur Mitte (Pixel ungedreht) + q·|s|/sp gedreht
        let qpx = Cx::new(q.re * sabs / sp, q.im * sabs / sp);
        let (qx, qy) = (qpx.re * c + qpx.im * s, qpx.im * c - qpx.re * s);
        let want = (30.0 + qx + vw as f64 / 2.0 - 0.5, vh as f64 / 2.0 - (10.0 + qy) - 0.5);
        // Kern-Pixel aus pan_pixels: 30 nach rechts, 10 nach oben (dy = −10 = nach oben)
        assert!((src.0 - want.0).abs() < 1e-3 && (src.1 - want.1).abs() < 1e-3, "{src:?} {want:?}");
        // Die Vorschau der Formstufe zeigt das aktuelle Bild im Maßstab r: Rand der Vorschau ≈ r
        let edge = prev.source_unclipped(0.0, ph as f64 / 2.0, pw, ph).unwrap();
        let dist_px = ((edge.0 - want.0).hypot(edge.1 - want.1)).max(1.0);
        let _ = r_log2;
        assert!(dist_px > 10.0);
    }
}
