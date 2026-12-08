//! Englische Texte – Gemeinsames: Spracheinstellung und Texte, die mehrere Bereiche nutzen.
//!
//! Eintrag: (deutscher Schlüssel, englischer Text). Glossar: `docs/glossar-ui.md`.

/// Texte für `tr`, `trf!` und `n_`.
pub(crate) const T: &[(&str, &str)] = &[
    ("Sprache", "Language"),
    ("Automatisch", "Automatic"),
    (
        "Wie die Anzeigesprache von Windows: Deutsch für Deutsch, sonst Englisch (jetzt: {})",
        "Follows the Windows display language: German for German, English otherwise (now: {})",
    ),
];

/// Texte für `trc` (Kontext, deutscher Schlüssel, englischer Text).
pub(crate) const C: &[(&str, &str, &str)] = &[
];
