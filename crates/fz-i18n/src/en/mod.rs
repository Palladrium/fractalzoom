//! Englische Tabellen, eine Datei je Bereich der Oberfläche.

mod colors;
mod common;
mod dialogs;
mod discover;
mod engine;
mod formulas;
mod places;
mod shell;
mod side;
mod video;

/// Tabelle für `tr`/`trf!`/`n_`: (deutscher Schlüssel, englischer Text).
pub(crate) type Table = &'static [(&'static str, &'static str)];
/// Tabelle für `trc`: (Kontext, deutscher Schlüssel, englischer Text).
pub(crate) type ContextTable = &'static [(&'static str, &'static str, &'static str)];

/// Alle Tabellen mit ihrem Dateinamen (für die Meldungen des Tests).
#[cfg(test)]
pub(crate) const NAMED: &[(&str, Table, ContextTable)] = &[
    ("common", common::T, common::C),
    ("shell", shell::T, shell::C),
    ("dialogs", dialogs::T, dialogs::C),
    ("side", side::T, side::C),
    ("colors", colors::T, colors::C),
    ("formulas", formulas::T, formulas::C),
    ("discover", discover::T, discover::C),
    ("video", video::T, video::C),
    ("engine", engine::T, engine::C),
    ("places", places::T, places::C),
];

pub(crate) const TABLES: [Table; 10] = [
    common::T,
    shell::T,
    dialogs::T,
    side::T,
    colors::T,
    formulas::T,
    discover::T,
    video::T,
    engine::T,
    places::T,
];

pub(crate) const CONTEXT: [ContextTable; 10] = [
    common::C,
    shell::C,
    dialogs::C,
    side::C,
    colors::C,
    formulas::C,
    discover::C,
    video::C,
    engine::C,
    places::C,
];
