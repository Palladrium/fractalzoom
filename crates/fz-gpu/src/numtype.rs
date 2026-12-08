//! Zahlentypen des Deep-Wegs auf der GPU und die Leiter aus ADR 002 (BLA-Stufe nach ADR 004).

/// Zahlentyp der Pixel-Abweichung im Deep-Weg.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NumType {
    /// Einfaches f32 (Abweichung und Referenz). Nur für Pixelabstand ≥ 2^-120.
    F32,
    /// Umskaliertes f32 (`δz = w·2^ep`, ein Exponent pro Pixel), floatexp nur wo nötig. Jede Tiefe.
    F32r,
    /// Wie `F32r`, dazu BLA-Sprünge (Tabelle mit ε ≈ 2^-24).
    F32rBla,
    /// floatexp (f32-Mantisse + Exponent) in jedem Schritt. Langsamer als `F32r`, gleiche Ergebnisse;
    /// nur zum Vergleich.
    Fexp,
    /// floatexp mit BLA (Typ des Prototyps K2/K3).
    FexpBla,
    /// Double-float (2×f32, ~48 Bit) umskaliert, floatexp wo nötig: Qualitäts- und Prüfstufe.
    Dfexp,
    /// Wie `Dfexp`, dazu BLA (Tabelle mit ε = 2^-36). BLA-Stufe der Leiter (ADR 004).
    DfexpBla,
}

/// Speicherformat des Referenzorbits auf der GPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OrbitFormat {
    /// `vec2<f32>` (8 Byte)
    Plain,
    /// f32-Mantissen mit eigenem Exponenten je Komponente (16 Byte)
    Fe,
    /// double-float-Mantissen mit eigenem Exponenten je Komponente (24 Byte)
    Df,
}

impl OrbitFormat {
    pub fn stride(self) -> usize {
        match self {
            OrbitFormat::Plain => 8,
            OrbitFormat::Fe => 16,
            OrbitFormat::Df => 24,
        }
    }
    /// Bytes je BLA-Eintrag (Plain hat keine Tabelle).
    pub fn bla_stride(self) -> usize {
        match self {
            OrbitFormat::Plain => 0,
            OrbitFormat::Fe => 32,
            OrbitFormat::Df => 48,
        }
    }
}

/// Typ der BLA-Stufe auf der Leiter (ADR 004, Messung in docs/messungen/gpu-kern.md, Abschnitt 3.6):
/// `dfexp+bla` mit ε = 2^-36. `f32r+bla` ist 2,5× so schnell, verfehlt aber an den K5-Orten die
/// Abnahme (0,5–1 % der Pixel mit Fehlern, die keine Verschiebung um 1e-2 px erklärt; mit dem
/// Chaos-Test bei 1e-8 px 11–28 %). Es bleibt über [`NumType::F32rBla`] bzw. `FZ_NUMTYPE` wählbar.
pub const BLA_TIER: NumType = NumType::DfexpBla;

/// Grenze für `F32` (ADR 002: Pixelabstand ≥ 2^-120).
pub const F32_MIN_SPACING_LOG2: f64 = -120.0;
/// Grenze für `F32` im Julia-Modus (ADR 005): `δz²` am kritischen Punkt bleibt über 2^-120.
pub const F32_MIN_SPACING_LOG2_JULIA: f64 = -60.0;

/// Ab so vielen Iterationen pro Pixel (Schätzung) lohnt BLA (ADR 002, weich).
pub const BLA_MIN_ITERS: f64 = 5000.0;

impl NumType {
    pub const ALL: [NumType; 7] =
        [NumType::F32, NumType::F32r, NumType::F32rBla, NumType::Fexp, NumType::FexpBla, NumType::Dfexp, NumType::DfexpBla];

    /// Kurzer Schlüssel (Dateien, Logs).
    pub fn key(self) -> &'static str {
        match self {
            NumType::F32 => "f32",
            NumType::F32r => "f32r",
            NumType::F32rBla => "f32r+bla",
            NumType::Fexp => "fexp",
            NumType::FexpBla => "fexp+bla",
            NumType::Dfexp => "dfexp",
            NumType::DfexpBla => "dfexp+bla",
        }
    }

    /// Typ zu einem Schlüssel aus [`NumType::key`] (Groß-/Kleinschreibung egal).
    pub fn from_key(key: &str) -> Option<NumType> {
        NumType::ALL.into_iter().find(|t| t.key().eq_ignore_ascii_case(key.trim()))
    }

    /// Anzeigename für die Statuszeile (deutscher Schlüssel; anzeigen mit `fz_i18n::tr`).
    pub fn name_de(self) -> &'static str {
        use fz_i18n::n_;
        match self {
            NumType::F32 => "f32",
            NumType::F32r => n_("f32 skaliert"),
            NumType::F32rBla => n_("f32 + Sprünge"),
            NumType::Fexp => "floatexp",
            NumType::FexpBla => n_("floatexp + Sprünge"),
            NumType::Dfexp => n_("Double-Float"),
            NumType::DfexpBla => n_("Double-Float + Sprünge"),
        }
    }

    pub fn has_bla(self) -> bool {
        matches!(self, NumType::F32rBla | NumType::FexpBla | NumType::DfexpBla)
    }

    pub fn is_df(self) -> bool {
        matches!(self, NumType::Dfexp | NumType::DfexpBla)
    }

    /// floatexp in jedem Schritt (kein schneller Weg).
    pub fn force_slow(self) -> bool {
        matches!(self, NumType::Fexp | NumType::FexpBla)
    }

    /// Der gleiche Typ ohne BLA.
    pub fn without_bla(self) -> NumType {
        match self {
            NumType::F32rBla => NumType::F32r,
            NumType::FexpBla => NumType::Fexp,
            NumType::DfexpBla => NumType::Dfexp,
            t => t,
        }
    }

    pub fn orbit_format(self) -> OrbitFormat {
        match self {
            NumType::F32 => OrbitFormat::Plain,
            NumType::Dfexp | NumType::DfexpBla => OrbitFormat::Df,
            _ => OrbitFormat::Fe,
        }
    }

    /// Kleinster Pixelabstand (log2), den der Typ darstellen kann.
    pub fn min_spacing_log2(self) -> f64 {
        match self {
            NumType::F32 => F32_MIN_SPACING_LOG2,
            _ => f64::NEG_INFINITY,
        }
    }

    /// Wie [`NumType::min_spacing_log2`], im Julia-Modus enger für `F32` (2^-60): Am kritischen
    /// Punkt steht `δz²` ohne `δc` und muss im f32-Normalbereich bleiben (ADR 005).
    pub fn min_spacing_log2_for(self, julia: bool) -> f64 {
        match (self, julia) {
            (NumType::F32, true) => F32_MIN_SPACING_LOG2_JULIA,
            _ => self.min_spacing_log2(),
        }
    }

    /// Empfohlenes ε der BLA-Tabelle (log2) für diesen Typ (K7, ADR 004): 2^-24 für die f32-Mantisse,
    /// 2^-36 für dfexp (an den K5-Orten ohne stabile Fehler wie 2^-40, aber 15 % schneller; 2^-32
    /// verfehlt bei 1e30 die Abnahme).
    pub fn bla_epsilon_log2(self) -> i32 {
        if self.is_df() { -36 } else { -24 }
    }

    /// Zustandsgröße pro Pixel in Byte.
    pub fn state_bytes(self) -> u64 {
        if self.is_df() { 40 } else { 32 }
    }
}

/// Eingaben für die Wahl des Zahlentyps.
#[derive(Clone, Copy, Debug)]
pub struct LadderInput {
    /// log2 des Pixelabstands
    pub spacing_log2: f64,
    /// Geschätzte Iterationen pro Pixel (aus dem vorigen Bild oder der Vorschau), falls bekannt.
    pub iters_per_pixel: Option<f64>,
    /// Liegt eine BLA-Tabelle vor (und unterstützt die Formel BLA)?
    pub bla_available: bool,
    /// Qualitätsstufe (jedes Pixel exakt; Export/Prüfung).
    pub quality: bool,
}

/// Diagnose: `FZ_NUMTYPE=f32|f32r|fexp|dfexp|f32r+bla|fexp+bla|dfexp+bla` erzwingt den Zahlentyp des
/// Deep-Wegs auf der Leiter ([`choose_number_type`], damit auch in der Engine samt passender
/// BLA-Tabelle). Ohne Tabelle gilt der Typ ohne BLA; `f32` unter 2^-120 Pixelabstand wird wie sonst
/// zu `f32r`. Einmal je Prozess gelesen.
pub fn forced_number_type() -> Option<NumType> {
    static FORCED: std::sync::OnceLock<Option<NumType>> = std::sync::OnceLock::new();
    *FORCED.get_or_init(|| {
        let v = std::env::var("FZ_NUMTYPE").ok()?;
        let t = NumType::from_key(&v);
        match t {
            Some(t) => log::warn!("FZ_NUMTYPE: Zahlentyp des Deep-Wegs fest {} ({})", t.key(), t.name_de()),
            None => log::warn!("FZ_NUMTYPE={v} unbekannt (f32, f32r, fexp, dfexp, f32r+bla, fexp+bla, dfexp+bla): Leiter wie sonst"),
        }
        t
    })
}

/// Zahlentyp-Leiter (ADR 002, BLA-Stufe nach ADR 004).
pub fn choose_number_type(i: &LadderInput) -> NumType {
    if let Some(t) = forced_number_type() {
        return if t.has_bla() && !i.bla_available { t.without_bla() } else { t };
    }
    if i.quality {
        return if i.bla_available { NumType::DfexpBla } else { NumType::Dfexp };
    }
    if i.bla_available && i.iters_per_pixel.is_some_and(|n| n >= BLA_MIN_ITERS) {
        return BLA_TIER;
    }
    if i.spacing_log2 >= F32_MIN_SPACING_LOG2 { NumType::F32 } else { NumType::F32r }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_roundtrip() {
        for t in NumType::ALL {
            assert_eq!(NumType::from_key(t.key()), Some(t));
        }
        assert_eq!(NumType::from_key(" F32R+BLA "), Some(NumType::F32rBla));
        assert_eq!(NumType::from_key("f64"), None);
    }

    #[test]
    fn ladder() {
        let base = LadderInput { spacing_log2: -400.0, iters_per_pixel: Some(1e5), bla_available: true, quality: false };
        if forced_number_type().is_some() {
            return; // FZ_NUMTYPE gesetzt
        }
        assert_eq!(choose_number_type(&base), BLA_TIER);
        assert_eq!(choose_number_type(&LadderInput { iters_per_pixel: Some(100.0), ..base }), NumType::F32r);
        assert_eq!(choose_number_type(&LadderInput { iters_per_pixel: Some(100.0), spacing_log2: -60.0, ..base }), NumType::F32);
        assert_eq!(choose_number_type(&LadderInput { bla_available: false, ..base }), NumType::F32r);
        assert_eq!(choose_number_type(&LadderInput { quality: true, ..base }), NumType::DfexpBla);
    }
}
