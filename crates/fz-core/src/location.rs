//! Ort im Fraktal: Formel, hochgenaue Bildmitte, Zoom, Drehung, Iterationen, Parameter.
//!
//! **Konventionen** (verbindlich für alle Crates, siehe `docs/architektur.md`):
//! - Zoom 1 (`zoom_log2 = 0`) heißt: Die Bildhöhe überdeckt 4 Einheiten der komplexen Ebene.
//! - Pixelabstand `s = 4 / (2^zoom_log2 · H)`.
//! - Pixel `(x, y)` (x nach rechts, y nach unten, ganzzahlige Indizes) liegt bei der Mitte plus
//!   `rot(θ) · ((x + 0.5 − W/2)·s, (H/2 − (y + 0.5))·s)`. Imaginärteil zeigt nach **oben**.
//! - Die Mitte ist Festkomma: Wert = `center_re / 2^frac_bits`.

use crate::formula::FormulaId;
use crate::types::{CFexp, Fexp, frexp};
use dashu_base::BitTest;
use dashu_int::{IBig, UBig};
use fz_i18n::{tr, trf};
use serde::{Deserialize, Serialize};

/// Größter erlaubter Zoom als log2: 2^20 ≈ 10^315.652 (V2, ADR 005). Das ist eine **weiche** Grenze:
/// Die Zahlentypen tragen bis etwa 10^(10^7) (`docs/herleitung/tiefzoom-alle-formeln.md` §8), die
/// eigentliche Grenze ist die Rechenzeit des Referenzorbits. Ab [`SOFT_ZOOM_WARN_LOG2`] zeigt die
/// Oberfläche deshalb eine Zeitschätzung (V1: fest 33.000 ≈ 10^9934).
pub const MAX_ZOOM_LOG2: f64 = 1_048_576.0;
/// Ab dieser Tiefe (≈ 10^5000) zeigt die Oberfläche beim Weiterzoomen eine Zeitschätzung der
/// Referenz (Hinweis, nicht blockierend).
pub const SOFT_ZOOM_WARN_LOG2: f64 = 16_610.0;
/// Größter Dezimalexponent beim Einlesen von Zahlen (Orte aus Dateien, Eingaben): reicht für
/// [`MAX_ZOOM_LOG2`] (10^315.653) mit Reserve (V1: 20.000).
pub const MAX_DECIMAL_EXPONENT: i64 = 400_000;
/// Kleinster Zoom als log2.
pub const MIN_ZOOM_LOG2: f64 = -8.0;

/// Ein Ort im Fraktal (alles, was das Bild bestimmt, außer der Färbung).
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub formula: FormulaId,
    /// Mitte (Realteil) als Festkomma: Wert = `center_re / 2^frac_bits`.
    pub center_re: IBig,
    /// Mitte (Imaginärteil) als Festkomma.
    pub center_im: IBig,
    /// Nachkommabits der Mitte.
    pub frac_bits: u32,
    /// log2 des Zooms (0 = Bildhöhe 4).
    pub zoom_log2: f64,
    /// Drehung des Bildes in Grad (gegen den Uhrzeigersinn).
    pub rotation_deg: f64,
    /// Höchstzahl der Iterationen.
    pub max_iter: u64,
    /// `Some(c)`: Julia-Modus (Pixel = Startwert z0, c fest). Nur für `julia_capable`-Formeln.
    /// Für `pixel_is_z0`-Formeln mit Parameter (Glynn) ist hier der Parameter c abgelegt.
    /// Anzeige- und f64-Wert; der genaue Wert steht in [`Location::julia_hp`].
    pub julia: Option<(f64, f64)>,
    /// Julia-Parameter in Hochpräzision (ADR 005), z. B. nach Alt+Klick an einem tiefen Ort. Gilt
    /// nur, solange [`Location::julia`] gleich seiner f64-Rundung ist ([`Location::julia_fixed`]);
    /// wer `julia` ändert, verwirft ihn damit automatisch.
    pub julia_hp: Option<JuliaHp>,
    /// Zusatzparameter (Bedeutung: `FormulaInfo::params`).
    pub params: [f64; 4],
    /// Folge aus `A`/`B` für das Lyapunov-Fraktal.
    pub lyapunov_seq: String,
}

impl Location {
    /// Standardansicht einer Formel (aus dem Formelkatalog).
    pub fn default_for(formula: FormulaId) -> Location {
        let info = formula.info();
        let mut params = [0.0; 4];
        for (i, p) in info.params.iter().enumerate().take(4) {
            params[i] = p.default;
        }
        let frac_bits = 128;
        // Glynn ist eine reine Julia-Menge (Parameter c); Phoenix ist als Julia-Menge berühmt.
        let julia = match formula {
            FormulaId::Glynn | FormulaId::Phoenix => Some(info.default_julia),
            _ => None,
        };
        Location {
            formula,
            center_re: parse_decimal_fixed(info.default_center.0, frac_bits).unwrap_or_default(),
            center_im: parse_decimal_fixed(info.default_center.1, frac_bits).unwrap_or_default(),
            frac_bits,
            zoom_log2: info.default_zoom_log2,
            rotation_deg: 0.0,
            max_iter: info.default_max_iter,
            julia,
            julia_hp: None,
            params,
            lyapunov_seq: "AB".to_string(),
        }
    }

    /// Ort aus Dezimalstrings (z. B. aus einer Datei oder einem Eingabefeld).
    pub fn from_decimal(formula: FormulaId, re: &str, im: &str, zoom_log2: f64) -> Result<Location, String> {
        let mut loc = Location::default_for(formula);
        loc.zoom_log2 = zoom_log2.clamp(MIN_ZOOM_LOG2, MAX_ZOOM_LOG2);
        loc.frac_bits = bits_for_zoom(loc.zoom_log2, 4320);
        loc.center_re = parse_decimal_fixed(re, loc.frac_bits)?;
        loc.center_im = parse_decimal_fixed(im, loc.frac_bits)?;
        Ok(loc)
    }

    /// Pixelabstand `4 / (2^zoom_log2 · H)` als floatexp.
    pub fn spacing(&self, height: u32) -> Fexp {
        let l = 2.0 - self.zoom_log2 - (height.max(1) as f64).log2();
        let e = l.floor();
        Fexp::new(2f64.powf(l - e), e as i32)
    }

    /// log10 des Zooms (für Anzeigen).
    pub fn zoom_log10(&self) -> f64 {
        self.zoom_log2 * std::f64::consts::LOG10_2
    }

    /// Zoom als lesbarer Text, z. B. `"3.2e154"` oder `"12.5"`.
    pub fn zoom_text(&self) -> String {
        let l = self.zoom_log10();
        if l < 6.0 {
            let z = 10f64.powf(l);
            if z >= 100.0 { format!("{z:.0}") } else { format!("{z:.2}") }
        } else {
            let e = l.floor();
            format!("{:.2}e{}", 10f64.powf(l - e), e as i64)
        }
    }

    /// Kosinus und Sinus der Drehung.
    pub fn rotation_cos_sin(&self) -> (f64, f64) {
        let t = self.rotation_deg.to_radians();
        (t.cos(), t.sin())
    }

    /// Versatz eines Pixels (Mittelpunkt) zur Bildmitte als komplexe floatexp-Zahl.
    /// `x`, `y` sind Pixelkoordinaten (ganzzahlig = Pixel links oben, `+0.5` wird hier addiert).
    pub fn pixel_offset(&self, x: f64, y: f64, width: u32, height: u32) -> CFexp {
        let dx = x + 0.5 - width as f64 / 2.0;
        let dy = height as f64 / 2.0 - (y + 0.5);
        self.delta_offset(dx, dy, height)
    }

    /// Versatz für eine Verschiebung um `(dx, dy)` Pixel (dx nach rechts, **dy nach oben**).
    pub fn delta_offset(&self, dx: f64, dy: f64, height: u32) -> CFexp {
        let (c, s) = self.rotation_cos_sin();
        let rx = dx * c - dy * s;
        let ry = dx * s + dy * c;
        let sp = self.spacing(height);
        CFexp::new(rx * sp.m, ry * sp.m, sp.e)
    }

    /// Mindestzahl der Nachkommabits für die aktuelle Tiefe (Bildhöhe `height`).
    pub fn required_frac_bits(&self, height: u32) -> u32 {
        bits_for_zoom(self.zoom_log2, height)
    }

    /// Erhöht die Nachkommabits auf mindestens `required_frac_bits(height)` (verlustfrei).
    pub fn ensure_precision(&mut self, height: u32) {
        let need = self.required_frac_bits(height);
        if need > self.frac_bits {
            let sh = (need - self.frac_bits) as usize;
            self.center_re = &self.center_re << sh;
            self.center_im = &self.center_im << sh;
            self.frac_bits = need;
        }
    }

    /// Addiert einen Versatz (floatexp) zur Mitte.
    pub fn add_offset(&mut self, off: CFexp) {
        self.center_re += f64_scaled_to_fixed(off.re, off.exp, self.frac_bits);
        self.center_im += f64_scaled_to_fixed(off.im, off.exp, self.frac_bits);
    }

    /// Verschiebt die Mitte um `(dx, dy)` Bildschirmpixel eines Bildes der Höhe `height`
    /// (dx nach rechts, dy nach **unten**, wie Mausbewegungen). Ziehen nach rechts → `dx < 0` übergeben.
    pub fn pan_pixels(&mut self, dx: f64, dy: f64, height: u32) {
        self.ensure_precision(height);
        let off = self.delta_offset(dx, -dy, height);
        self.add_offset(off);
    }

    /// Zoomt um `factor` (> 1 hinein) so, dass der Punkt unter Pixel `(px, py)` (Bildschirmkoordinaten
    /// mit Bruchteil, links oben = 0,0) an derselben Stelle bleibt.
    pub fn zoom_at(&mut self, px: f64, py: f64, factor: f64, width: u32, height: u32) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let new_zoom = (self.zoom_log2 + factor.log2()).clamp(MIN_ZOOM_LOG2, MAX_ZOOM_LOG2);
        let f = 2f64.powf(new_zoom - self.zoom_log2);
        let dx = px - width as f64 / 2.0;
        let dy = height as f64 / 2.0 - py;
        // Punkt p = Mitte + d·s_alt. Neue Mitte = p − d·s_neu = Mitte + d·s_alt·(1 − 1/f)
        let k = 1.0 - 1.0 / f;
        let off = self.delta_offset(dx * k, dy * k, height);
        self.zoom_log2 = new_zoom;
        self.ensure_precision(height);
        self.add_offset(off);
    }

    /// Setzt die Mitte auf den Punkt unter Pixel `(px, py)` (Bildschirmkoordinaten mit Bruchteil).
    pub fn center_on_pixel(&mut self, px: f64, py: f64, width: u32, height: u32) {
        let dx = px - width as f64 / 2.0;
        let dy = height as f64 / 2.0 - py;
        self.ensure_precision(height);
        let off = self.delta_offset(dx, dy, height);
        self.add_offset(off);
    }

    /// Mitte als f64 (nur für flache Zooms/Anzeigen).
    pub fn center_f64(&self) -> (f64, f64) {
        (fixed_to_f64(&self.center_re, self.frac_bits), fixed_to_f64(&self.center_im, self.frac_bits))
    }

    /// Mitte als Dezimalstrings mit so vielen Stellen, wie die Nachkommabits tragen.
    pub fn center_decimal(&self) -> (String, String) {
        let digits = needed_decimal_digits(self.zoom_log2);
        (
            fixed_to_decimal(&self.center_re, self.frac_bits, digits),
            fixed_to_decimal(&self.center_im, self.frac_bits, digits),
        )
    }

    /// Differenz `punkt − Mitte` (beide Festkomma mit `frac_bits` dieses Orts) als floatexp.
    pub fn offset_of(&self, re: &IBig, im: &IBig) -> CFexp {
        let dre = re - &self.center_re;
        let dim = im - &self.center_im;
        fixed_pair_to_cfexp(&dre, &dim, self.frac_bits)
    }

    /// Hochgenauer Punkt unter einem Pixel (Festkomma mit `frac_bits` dieses Orts).
    pub fn pixel_point(&self, x: f64, y: f64, width: u32, height: u32) -> (IBig, IBig) {
        let off = self.pixel_offset(x, y, width, height);
        (
            &self.center_re + f64_scaled_to_fixed(off.re, off.exp, self.frac_bits),
            &self.center_im + f64_scaled_to_fixed(off.im, off.exp, self.frac_bits),
        )
    }

    /// Datei-/Austauschform (Mitte als Dezimalstrings).
    pub fn to_dto(&self) -> LocationDto {
        let (re, im) = self.center_decimal();
        LocationDto {
            formula: self.formula,
            center_re: re,
            center_im: im,
            zoom_log2: self.zoom_log2,
            rotation_deg: self.rotation_deg,
            max_iter: self.max_iter,
            julia: self.julia,
            julia_hp: self.julia_hp_valid().map(|j| j.to_decimal()),
            params: self.params,
            lyapunov_seq: self.lyapunov_seq.clone(),
        }
    }

    /// Hochgenauer Julia-Parameter, falls gesetzt und noch passend zu [`Location::julia`].
    pub fn julia_hp_valid(&self) -> Option<&JuliaHp> {
        let c = self.julia?;
        self.julia_hp.as_ref().filter(|j| j.to_f64() == c)
    }

    /// Setzt den Julia-Parameter hochgenau (`re/2^frac_bits + i·im/2^frac_bits`); [`Location::julia`]
    /// wird seine f64-Rundung.
    pub fn set_julia_hp(&mut self, re: IBig, im: IBig, frac_bits: u32) {
        let hp = JuliaHp { re, im, frac_bits };
        self.julia = Some(hp.to_f64());
        self.julia_hp = Some(hp);
    }

    /// Julia-Parameter als Festkomma mit `bits` Nachkommabits: aus [`Location::julia_hp`], solange er
    /// zu `julia` passt, sonst exakt aus dem f64-Wert. `None` ohne Julia-Modus.
    pub fn julia_fixed(&self, bits: u32) -> Option<(IBig, IBig)> {
        let c = self.julia?;
        match self.julia_hp_valid() {
            Some(j) => Some((shift_bits(&j.re, j.frac_bits, bits), shift_bits(&j.im, j.frac_bits, bits))),
            None => Some((f64_scaled_to_fixed(c.0, 0, bits), f64_scaled_to_fixed(c.1, 0, bits))),
        }
    }

    /// Nachkommabits des Julia-Parameters (0 ohne hochgenauen Wert): Referenzen brauchen
    /// mindestens so viele, damit `c` nicht gerundet wird.
    pub fn julia_bits(&self) -> u32 {
        self.julia_hp_valid().map_or(0, |j| j.frac_bits)
    }

    /// Aus der Datei-/Austauschform. Prüft Wertebereiche.
    pub fn from_dto(d: &LocationDto) -> Result<Location, String> {
        if !d.zoom_log2.is_finite() {
            return Err(tr("Zoom ist keine endliche Zahl").into());
        }
        let mut loc = Location::from_decimal(d.formula, &d.center_re, &d.center_im, d.zoom_log2)?;
        loc.rotation_deg = if d.rotation_deg.is_finite() { d.rotation_deg.rem_euclid(360.0) } else { 0.0 };
        loc.max_iter = d.max_iter.clamp(1, 1_000_000_000);
        loc.julia = d.julia.filter(|(a, b)| a.is_finite() && b.is_finite());
        if let (Some(c), Some((re, im))) = (loc.julia, d.julia_hp.as_ref()) {
            // Präzision nach der Ziffernzahl; passt der Wert nicht zu `julia`, gilt `julia`
            let digits = re.len().max(im.len()) as f64;
            let bits = ((digits * std::f64::consts::LOG2_10).ceil() as u32 + 64).max(128);
            if let (Ok(r), Ok(i)) = (parse_decimal_fixed(re, bits), parse_decimal_fixed(im, bits)) {
                let hp = JuliaHp { re: r, im: i, frac_bits: bits };
                if hp.to_f64() == c {
                    loc.julia_hp = Some(hp);
                }
            }
        }
        for (i, v) in d.params.iter().enumerate() {
            if v.is_finite() {
                loc.params[i] = *v;
            }
        }
        let seq: String = d.lyapunov_seq.chars().filter(|c| matches!(c, 'A' | 'B' | 'a' | 'b')).collect();
        loc.lyapunov_seq = if seq.is_empty() { "AB".into() } else { seq.to_ascii_uppercase() };
        Ok(loc)
    }
}

/// Serialisierbare Form eines Orts (Mitte als Dezimalstrings).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocationDto {
    pub formula: FormulaId,
    pub center_re: String,
    pub center_im: String,
    pub zoom_log2: f64,
    #[serde(default)]
    pub rotation_deg: f64,
    pub max_iter: u64,
    #[serde(default)]
    pub julia: Option<(f64, f64)>,
    /// Julia-Parameter in Hochpräzision als Dezimalstrings (ADR 005; fehlt in V1-Dateien).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub julia_hp: Option<(String, String)>,
    #[serde(default)]
    pub params: [f64; 4],
    #[serde(default = "default_seq")]
    pub lyapunov_seq: String,
}

fn default_seq() -> String {
    "AB".into()
}

/// Julia-Parameter in Hochpräzision: Wert = `re / 2^frac_bits + i·im / 2^frac_bits` (ADR 005).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JuliaHp {
    pub re: IBig,
    pub im: IBig,
    pub frac_bits: u32,
}

impl JuliaHp {
    /// f64-Rundung (wie [`fixed_to_f64`]).
    pub fn to_f64(&self) -> (f64, f64) {
        (fixed_to_f64(&self.re, self.frac_bits), fixed_to_f64(&self.im, self.frac_bits))
    }

    /// Dezimalstrings mit so vielen Stellen, wie die Nachkommabits tragen.
    pub fn to_decimal(&self) -> (String, String) {
        let digits = (self.frac_bits as f64 * std::f64::consts::LOG10_2).ceil() as usize + 1;
        (fixed_to_decimal(&self.re, self.frac_bits, digits), fixed_to_decimal(&self.im, self.frac_bits, digits))
    }
}

/// Festkomma `v / 2^from` als Festkomma mit `to` Nachkommabits (verlängert exakt, kürzt gerundet).
pub fn shift_bits(v: &IBig, from: u32, to: u32) -> IBig {
    if to >= from {
        v << (to - from) as usize
    } else {
        let sh = (from - to) as usize;
        let neg = *v < IBig::ZERO;
        let a: UBig = v.clone().into_parts().1;
        let r = IBig::from((a + (UBig::ONE << (sh - 1))) >> sh);
        if neg { -r } else { r }
    }
}

/// Nachkommabits für eine Tiefe: log2(Zoom) + log2(Bildhöhe) + 64, mindestens 128.
pub fn bits_for_zoom(zoom_log2: f64, height: u32) -> u32 {
    let need = zoom_log2.max(0.0) + (height.max(1) as f64).log2() + 64.0;
    (need.ceil() as u32).max(128)
}

/// Dezimalstellen, die bei dieser Tiefe sinnvoll sind (≈ log10(Zoom) + 20).
pub fn needed_decimal_digits(zoom_log2: f64) -> usize {
    (zoom_log2.max(0.0) * std::f64::consts::LOG10_2).ceil() as usize + 20
}

/// Dezimalstring (`"-0.75"`, `"1.5e-300"`, `"+2"`) → `round(Wert · 2^bits)`.
pub fn parse_decimal_fixed(s: &str, bits: u32) -> Result<IBig, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err(tr("leere Zahl").into());
    }
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let (mant, exp10) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], s[i + 1..].parse::<i64>().map_err(|_| trf!("ungültiger Exponent in {}", format!("{s:?}")))?),
        None => (s, 0),
    };
    let (ip, fp) = match mant.find('.') {
        Some(i) => (&mant[..i], &mant[i + 1..]),
        None => (mant, ""),
    };
    if ip.is_empty() && fp.is_empty() {
        return Err(trf!("keine Ziffern in {}", format!("{s:?}")));
    }
    if !ip.chars().chain(fp.chars()).all(|c| c.is_ascii_digit()) {
        return Err(trf!("ungültige Zahl {}", format!("{s:?}")));
    }
    if exp10.abs() > MAX_DECIMAL_EXPONENT {
        return Err(tr("Exponent zu groß").into());
    }
    let digits = format!("{ip}{fp}");
    let digits = digits.trim_start_matches('0');
    let d = if digits.is_empty() { UBig::ZERO } else { UBig::from_str_radix(digits, 10).map_err(|e| e.to_string())? };
    let e10 = exp10 - fp.len() as i64; // Wert = d · 10^e10
    let scaled: UBig = if e10 >= 0 {
        (d * UBig::from(10u8).pow(e10 as usize)) << bits as usize
    } else {
        let den = UBig::from(10u8).pow((-e10) as usize);
        let num = d << bits as usize;
        (num + (&den >> 1usize)) / den
    };
    let v = IBig::from(scaled);
    Ok(if neg { -v } else { v })
}

/// Festkomma → Dezimalstring mit höchstens `digits` Nachkommastellen (gerundet, ohne Endnullen).
pub fn fixed_to_decimal(v: &IBig, frac_bits: u32, digits: usize) -> String {
    let neg = *v < IBig::ZERO;
    let a: UBig = v.clone().into_parts().1;
    let scaled = (a * UBig::from(10u8).pow(digits) + (UBig::ONE << (frac_bits as usize).saturating_sub(1)))
        >> frac_bits as usize;
    let mut s = scaled.to_string();
    if s.len() <= digits {
        s = format!("{}{}", "0".repeat(digits + 1 - s.len()), s);
    }
    let (ip, fp) = s.split_at(s.len() - digits);
    let fp = fp.trim_end_matches('0');
    let mut out = String::new();
    if neg && (ip != "0" || !fp.is_empty()) {
        out.push('-');
    }
    out.push_str(ip);
    if !fp.is_empty() {
        out.push('.');
        out.push_str(fp);
    }
    out
}

/// Festkomma → f64 (gerundet über die obersten 64 Bit).
pub fn fixed_to_f64(v: &IBig, frac_bits: u32) -> f64 {
    let (m, e) = ibig_to_mant_exp(v);
    crate::types::ldexp(m, e.saturating_sub(frac_bits as i64).clamp(-4000, 4000) as i32)
}

/// Festkomma-Paar → komplexe floatexp-Zahl (gemeinsamer Exponent).
pub fn fixed_pair_to_cfexp(re: &IBig, im: &IBig, frac_bits: u32) -> CFexp {
    let (mr, er) = ibig_to_mant_exp(re);
    let (mi, ei) = ibig_to_mant_exp(im);
    if mr == 0.0 && mi == 0.0 {
        return CFexp::ZERO;
    }
    let e = if mr == 0.0 { ei } else if mi == 0.0 { er } else { er.max(ei) };
    let r = crate::types::ldexp(mr, (er - e).clamp(-4000, 0) as i32);
    let i = crate::types::ldexp(mi, (ei - e).clamp(-4000, 0) as i32);
    CFexp::new(r, i, (e - frac_bits as i64).clamp(i32::MIN as i64 / 2, i32::MAX as i64 / 2) as i32)
}

/// Festkomma (Ganzzahl) → `(m, e)` mit Wert = `m · 2^e`, `|m|` in `[0.5, 1)`, oder `(0, 0)`.
pub fn ibig_to_mant_exp(v: &IBig) -> (f64, i64) {
    let neg = *v < IBig::ZERO;
    let a: UBig = v.clone().into_parts().1;
    let bl = a.bit_len();
    if bl == 0 {
        return (0.0, 0);
    }
    let top: u64 = if bl > 64 {
        u64::try_from(&(&a >> (bl - 64))).unwrap_or(u64::MAX)
    } else {
        u64::try_from(&a).unwrap_or(0) << (64 - bl)
    };
    // top hat das höchste Bit gesetzt: Wert ≈ top · 2^(bl − 64)
    let m = (top as f64) / 18446744073709551616.0; // in [0.5, 1]
    let (m, e_adj) = if m >= 1.0 { (0.5, 1) } else { (m, 0) };
    let m = if neg { -m } else { m };
    (m, bl as i64 + e_adj)
}

/// `m · 2^e` (f64-Mantisse, ganzzahliger Exponent) → `round(m · 2^(e + frac_bits))` als Festkomma.
pub fn f64_scaled_to_fixed(m: f64, e: i32, frac_bits: u32) -> IBig {
    if m == 0.0 || !m.is_finite() {
        return IBig::ZERO;
    }
    let (mm, me) = frexp(m);
    // mm · 2^53 ist ganzzahlig
    let mi = (mm * 9007199254740992.0).round() as i64;
    let shift = me as i64 + e as i64 + frac_bits as i64 - 53;
    let v = IBig::from(mi);
    if shift >= 0 {
        v << shift as usize
    } else {
        let sh = (-shift) as usize;
        if sh >= 64 {
            return IBig::ZERO;
        }
        // Runden zur nächsten Ganzzahl (symmetrisch)
        let neg = mi < 0;
        let a = (mi.unsigned_abs() as u128 + (1u128 << (sh - 1))) >> sh;
        let r = IBig::from(a);
        if neg { -r } else { r }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_roundtrip() {
        let s = "-0.743643887037158704752191506114774";
        let v = parse_decimal_fixed(s, 200).unwrap();
        let back = fixed_to_decimal(&v, 200, 34);
        assert_eq!(back, "-0.743643887037158704752191506114774");
        let v = parse_decimal_fixed("1.5e-3", 100).unwrap();
        assert!((fixed_to_f64(&v, 100) - 1.5e-3).abs() < 1e-18);
        assert!(parse_decimal_fixed("abc", 64).is_err());
        assert!(parse_decimal_fixed("", 64).is_err());
        assert_eq!(fixed_to_decimal(&IBig::ZERO, 64, 10), "0");
    }

    #[test]
    fn zoom_keeps_point_under_cursor() {
        let mut loc = Location::default_for(FormulaId::Mandelbrot);
        let (w, h) = (1280, 720);
        let before = loc.pixel_point(300.0 - 0.5, 200.0 - 0.5, w, h);
        loc.zoom_at(300.0, 200.0, 8.0, w, h);
        let after = loc.pixel_point(300.0 - 0.5, 200.0 - 0.5, w, h);
        let d = loc.offset_of(&before.0, &before.1);
        let d2 = loc.offset_of(&after.0, &after.1);
        let (a, b) = d.to_f64();
        let (c, e) = d2.to_f64();
        assert!((a - c).abs() < 1e-12 && (b - e).abs() < 1e-12);
    }

    #[test]
    fn deep_pan_is_exact() {
        let mut loc = Location::from_decimal(FormulaId::Mandelbrot, "-1.5", "0", 3000.0).unwrap();
        loc.ensure_precision(720);
        let c0 = loc.center_re.clone();
        loc.pan_pixels(10.0, 0.0, 720);
        loc.pan_pixels(-10.0, 0.0, 720);
        assert_eq!(loc.center_re, c0);
        let s = loc.spacing(720);
        assert!((s.log2_abs() - (2.0 - 3000.0 - 720f64.log2())).abs() < 1e-9);
    }

    #[test]
    fn dto_roundtrip() {
        let loc = Location::from_decimal(FormulaId::BurningShip, "-1.762", "0.028", 40.0).unwrap();
        let dto = loc.to_dto();
        let json = serde_json::to_string(&dto).unwrap();
        let back: LocationDto = serde_json::from_str(&json).unwrap();
        let loc2 = Location::from_dto(&back).unwrap();
        assert_eq!(loc2.formula, FormulaId::BurningShip);
        let (a, b) = loc2.center_f64();
        assert!((a + 1.762).abs() < 1e-15 && (b - 0.028).abs() < 1e-15);
    }
}
