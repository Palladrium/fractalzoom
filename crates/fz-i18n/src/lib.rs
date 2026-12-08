//! Sprache der Oberfläche: Deutsch oder Englisch (Veröffentlichung 2.0.0).
//!
//! **Prinzip** (wie gettext): Der deutsche Text im Quellcode ist der Schlüssel. `tr("Datei")` gibt auf
//! Deutsch den Schlüssel selbst zurück, auf Englisch den Eintrag der Tabelle in [`en`](crate) (eine
//! Datei je Bereich, `src/en/*.rs`). Die Schlüssel bleiben stabil, solange der deutsche Text gleich
//! bleibt; wer ihn ändert, ändert den Tabelleneintrag mit. Der Test `tabellen_vollstaendig` sucht im
//! ganzen Arbeitsbereich alle Aufrufe und meldet fehlende, verwaiste und widersprüchliche Einträge
//! sowie Platzhalter, die nicht zusammenpassen.
//!
//! | Aufruf | Wofür |
//! |---|---|
//! | `tr("Datei")` | fester Text |
//! | `trf!("{} Iterationen", n)` | Text mit Platzhaltern: `{}` der Reihe nach oder `{0}`, `{1}` … (die englische Fassung darf umstellen, z. B. `"{1} of {0}"`); `{{` und `}}` für Klammern. Zahlen vorher formatieren ([`dec`], [`thousands`]). |
//! | `trc("kontext", "Stärke")` | gleicher deutscher Text, je nach Stelle andere Übersetzung (Tabelle `C`) |
//! | `n_("Nachtgold")` | markiert Texte in Konstanten und Tabellen, die erst beim Anzeigen mit `tr(x)` übersetzt werden (Formelnamen, Vorlagen, Tastenkürzel-Liste) |
//!
//! **Nicht übersetzt** werden Schlüssel in Dateien und Skripten (Formel-Schlüssel, Vorlagennamen in
//! gespeicherten Färbungen, Menü-Aktionen und Reiternamen der Automatik), das Protokoll
//! (`fractalzoom.log`, `script-log.txt`) und die Ausgaben der Kommandozeilenwerkzeuge (`--bench`,
//! `--vielfalt`, `--bilder`).
//!
//! **Sprachwahl:** `FZ_LANG=de|en` (für Tests) vor der Einstellung „Sprache“ (Automatisch, Deutsch,
//! English) vor der Windows-Anzeigesprache (`GetUserPreferredUILanguages`): Deutsch für `de-*`,
//! sonst Englisch. Die Oberfläche fragt die Sprache bei jedem Bild neu ab; Umschalten wirkt sofort.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::{Display, Write as _};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

mod en;

/// Sprache der Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Lang {
    #[default]
    De,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::De, Lang::En];

    /// Kurzzeichen nach BCP 47 (`de`, `en`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::De => "de",
            Lang::En => "en",
        }
    }

    /// Name der Sprache in ihr selbst („Deutsch“, „English“), unabhängig von der eingestellten Sprache.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::De => "Deutsch",
            Lang::En => "English",
        }
    }

    /// `de` bzw. `en` (ohne Beachtung der Groß-/Kleinschreibung), sonst `None`.
    pub fn from_code(s: &str) -> Option<Lang> {
        match s.trim().to_ascii_lowercase().as_str() {
            "de" | "deutsch" | "german" => Some(Lang::De),
            "en" | "english" | "englisch" => Some(Lang::En),
            _ => None,
        }
    }

    /// Sprache zu einem Gebietsschema-Namen wie `de-DE`, `de_AT`, `en-US`, `fr-FR`: Deutsch für jede
    /// deutsche Variante, sonst Englisch.
    pub fn from_locale(name: &str) -> Lang {
        let primary = name.trim().split(['-', '_', '.']).next().unwrap_or("");
        if primary.eq_ignore_ascii_case("de") { Lang::De } else { Lang::En }
    }
}

/// Gewählte Sprache für alle Threads (0 = Deutsch, 1 = Englisch). Standard Deutsch, damit Tests ohne
/// Einstellung die deutschen Texte sehen.
static LANG: AtomicU8 = AtomicU8::new(0);

thread_local! {
    /// Sprache nur für diesen Thread ([`with_lang`], für Tests); `u8::MAX` = keine.
    static OVERRIDE: Cell<u8> = const { Cell::new(u8::MAX) };
}

fn lang_to_u8(l: Lang) -> u8 {
    match l {
        Lang::De => 0,
        Lang::En => 1,
    }
}

/// Die aktuelle Sprache.
#[inline]
pub fn lang() -> Lang {
    let o = OVERRIDE.with(|c| c.get());
    let v = if o != u8::MAX { o } else { LANG.load(Ordering::Relaxed) };
    if v == 1 { Lang::En } else { Lang::De }
}

/// Sprache für das ganze Programm setzen (wirkt ab dem nächsten Bild).
pub fn set_lang(l: Lang) {
    LANG.store(lang_to_u8(l), Ordering::Relaxed);
}

/// `f` mit Sprache `l` nur in diesem Thread ausführen (Tests laufen parallel und dürfen die
/// gemeinsame Sprache nicht umstellen).
pub fn with_lang<R>(l: Lang, f: impl FnOnce() -> R) -> R {
    struct Restore(u8);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(OVERRIDE.with(|c| c.replace(lang_to_u8(l))));
    f()
}

/// `FZ_LANG=de|en` (für Tests und die Automatik), sonst `None`.
pub fn env_lang() -> Option<Lang> {
    std::env::var("FZ_LANG").ok().and_then(|s| Lang::from_code(&s))
}

/// Anzeigesprache des Systems: unter Windows die erste bevorzugte Sprache der Oberfläche
/// (`GetUserPreferredUILanguages`, Rückfall `GetUserDefaultUILanguage`), sonst `LANG`/`LC_ALL`.
pub fn system_lang() -> Lang {
    #[cfg(windows)]
    {
        if let Some(name) = windows_ui_language() {
            return Lang::from_locale(&name);
        }
        // LANGID: untere 10 Bit = Hauptsprache, 0x07 = Deutsch
        // SAFETY: einfache Abfrage ohne Zeiger.
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x07 { Lang::De } else { Lang::En }
    }
    #[cfg(not(windows))]
    {
        let v = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default();
        Lang::from_locale(&v)
    }
}

/// Erste bevorzugte Sprache der Windows-Oberfläche als Name (`de-DE`).
#[cfg(windows)]
fn windows_ui_language() -> Option<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let mut count = 0u32;
    let mut len = 0u32;
    // SAFETY: erster Aufruf nur mit Längenabfrage (Puffer null), zweiter mit passendem Puffer.
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut len) == 0 || len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buf.as_mut_ptr(), &mut len) == 0 {
            return None;
        }
        // Liste aus nullterminierten Namen, die erste ist die bevorzugte
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let name = String::from_utf16_lossy(&buf[..end]);
        (!name.is_empty()).then_some(name)
    }
}

/// Sprache bei „Automatisch“: `FZ_LANG`, sonst die Anzeigesprache des Systems.
pub fn auto_lang() -> Lang {
    env_lang().unwrap_or_else(system_lang)
}

// ------------------------------------------------------------------------------------------------
// Texte

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::with_capacity(4096);
        for t in en::TABLES {
            for (k, v) in t.iter() {
                m.insert(*k, *v);
            }
        }
        m
    })
}

fn context_table() -> &'static HashMap<(&'static str, &'static str), &'static str> {
    static T: OnceLock<HashMap<(&'static str, &'static str), &'static str>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::new();
        for t in en::CONTEXT {
            for (c, k, v) in t.iter() {
                m.insert((*c, *k), *v);
            }
        }
        m
    })
}

/// Text in der aktuellen Sprache. Der Schlüssel ist der deutsche Text; fehlt die Übersetzung, kommt
/// der Schlüssel zurück.
#[inline]
pub fn tr(key: &str) -> &str {
    if lang() == Lang::De {
        return key;
    }
    table().get(key).copied().unwrap_or(key)
}

/// Wie [`tr`], aber mit Kontext für deutsche Texte, die je nach Stelle verschieden übersetzt werden.
pub fn trc(context: &'static str, key: &'static str) -> &'static str {
    if lang() == Lang::De {
        return key;
    }
    context_table().get(&(context, key)).copied().unwrap_or(key)
}

/// Markiert einen Text zum späteren Übersetzen mit [`tr`] (in Konstanten); gibt ihn unverändert zurück.
pub const fn n_(key: &'static str) -> &'static str {
    key
}

/// Englische Übersetzung eines Schlüssels, falls vorhanden (für Tests der Datentabellen).
pub fn english(key: &str) -> Option<&'static str> {
    table().get(key).copied()
}

/// Text mit Platzhaltern in der aktuellen Sprache (Rückgabe von [`trf!`]).
pub fn tr_format(key: &str, args: &[&dyn Display]) -> String {
    fill(tr(key), args)
}

/// Text mit Platzhaltern: `trf!("{} von {}", a, b)`. Siehe Kopf des Moduls.
#[macro_export]
macro_rules! trf {
    ($key:literal $(, $arg:expr)* $(,)?) => {
        $crate::tr_format($key, &[$(&$arg as &dyn ::std::fmt::Display),*])
    };
}

/// Ein Stück einer Vorlage.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    Text(&'a str),
    /// Platzhalter mit Index des Arguments
    Arg(usize),
    /// `{…}` ohne Bedeutung als Platzhalter (z. B. `e^{iκ}` in Formeln), bleibt stehen
    Literal(&'a str),
}

/// Zerlegt eine Vorlage: `{}` (nächstes Argument der Reihe nach), `{N}` (Argument N), `{{`, `}}`.
fn parse(t: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut seq = 0usize;
    let b = t.as_bytes();
    let mut i = 0usize;
    let mut start = 0usize;
    while i < b.len() {
        match b[i] {
            b'{' if b.get(i + 1) == Some(&b'{') => {
                if start < i {
                    out.push(Piece::Text(&t[start..i]));
                }
                out.push(Piece::Text("{"));
                i += 2;
                start = i;
            }
            b'}' if b.get(i + 1) == Some(&b'}') => {
                if start < i {
                    out.push(Piece::Text(&t[start..i]));
                }
                out.push(Piece::Text("}"));
                i += 2;
                start = i;
            }
            b'{' => {
                if start < i {
                    out.push(Piece::Text(&t[start..i]));
                }
                let close = t[i..].find('}').map(|p| i + p);
                match close {
                    Some(c) => {
                        let inner = &t[i + 1..c];
                        if inner.is_empty() {
                            out.push(Piece::Arg(seq));
                            seq += 1;
                        } else if let Ok(n) = inner.parse::<usize>() {
                            out.push(Piece::Arg(n));
                        } else {
                            out.push(Piece::Literal(&t[i..=c]));
                        }
                        i = c + 1;
                    }
                    None => {
                        out.push(Piece::Literal(&t[i..]));
                        i = b.len();
                    }
                }
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < b.len() {
        out.push(Piece::Text(&t[start..]));
    }
    out
}

/// Setzt die Argumente in die Vorlage ein.
fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut s = String::with_capacity(template.len() + 16 * args.len());
    for p in parse(template) {
        match p {
            Piece::Text(t) | Piece::Literal(t) => s.push_str(t),
            Piece::Arg(n) => match args.get(n) {
                Some(a) => {
                    let _ = write!(s, "{a}");
                }
                None => {
                    let _ = write!(s, "{{{n}}}");
                }
            },
        }
    }
    s
}

/// Platzhalter einer Vorlage (sortierte Indizes und Literale), für den Vergleich Deutsch/Englisch.
#[doc(hidden)]
pub fn placeholder_signature(t: &str) -> (Vec<usize>, Vec<String>) {
    let mut idx = Vec::new();
    let mut lit = Vec::new();
    for p in parse(t) {
        match p {
            Piece::Arg(n) => idx.push(n),
            Piece::Literal(l) => lit.push(l.to_string()),
            Piece::Text(_) => {}
        }
    }
    idx.sort_unstable();
    lit.sort();
    (idx, lit)
}

// ------------------------------------------------------------------------------------------------
// Zahlen

/// Dezimaltrennzeichen: `,` (Deutsch) bzw. `.` (Englisch).
pub fn decimal_sep() -> char {
    match lang() {
        Lang::De => ',',
        Lang::En => '.',
    }
}

/// Tausendertrennzeichen: `.` (Deutsch) bzw. `,` (Englisch).
pub fn thousands_sep() -> char {
    match lang() {
        Lang::De => '.',
        Lang::En => ',',
    }
}

/// Zahl mit `decimals` Nachkommastellen in der Schreibweise der Sprache: „1,5“ bzw. „1.5“.
pub fn dec(x: f64, decimals: usize) -> String {
    let s = format!("{x:.decimals$}");
    match lang() {
        Lang::De => s.replace('.', ","),
        Lang::En => s,
    }
}

/// Ersetzt in einer mit `format!` erzeugten Zahl den Punkt durch das Dezimaltrennzeichen der Sprache.
pub fn localize_decimal(s: &str) -> String {
    match lang() {
        Lang::De => s.replace('.', ","),
        Lang::En => s.to_string(),
    }
}

/// Ganze Zahl mit Tausendertrennzeichen: „1.234.567“ bzw. „1,234,567“.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let sep = thousands_sep();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

/// Ganze Zahl mit Vorzeichen und Tausendertrennzeichen.
pub fn thousands_i(n: i64) -> String {
    if n < 0 { format!("−{}", thousands(n.unsigned_abs())) } else { thousands(n as u64) }
}

/// Malzeichen in wissenschaftlicher Schreibweise: „3,20 · 10¹⁵⁴“ bzw. „3.20 × 10¹⁵⁴“.
pub fn times_sign() -> &'static str {
    match lang() {
        Lang::De => "·",
        Lang::En => "×",
    }
}

#[cfg(test)]
mod tests;
