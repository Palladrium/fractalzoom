//! Englische Texte – Rechenkern: Status, Phasen, Fehlermeldungen und Hinweise (fz-engine, fz-core, fz-gpu).
//!
//! Eintrag: (deutscher Schlüssel, englischer Text). Glossar: `docs/glossar-ui.md`.

/// Texte für `tr`, `trf!` und `n_`.
pub(crate) const T: &[(&str, &str)] = &[
    // --- crates/fz-engine/src/lib.rs (Phasen) ---
    ("Bereit", "Ready"),
    ("Referenzpunkt", "Reference"),
    ("Sprungtabelle", "Skip table"),
    ("Vorschau", "Preview"),
    ("Rechne", "Computing"),
    ("Fertig", "Done"),
    // --- crates/fz-engine/src/view.rs ---
    ("Referenzpunkt {} %", "Reference {} %"),
    ("Fehler: {}", "Error: {}"),
    ("GPU nicht verfügbar", "GPU not available"),
    ("Vorschau ({})", "Preview ({})"),
    ("Rechne {} %", "Computing {} %"),
    ("Rechne {} % ({})", "Computing {} % ({})"),
    (" · Referenzpunkt {} %", " · Reference {} %"),
    ("Fertig – Genauigkeitsgrenze von f64 erreicht", "Done – f64 precision limit reached"),
    ("Rechne {} % · Referenzpunkt {} %", "Computing {} % · Reference {} %"),
    // --- crates/fz-engine/src/worker.rs ---
    ("Start", "Start"),
    ("GPU nicht nutzbar ({}) – es wird auf der CPU gerechnet.", "GPU not usable ({}) – computing on the CPU."),
    (
        "GPU nicht nutzbar (Absturz beim Start) – es wird auf der CPU gerechnet.",
        "GPU not usable (crash at start) – computing on the CPU.",
    ),
    ("CPU ({} Threads)", "CPU ({} threads)"),
    (
        "Die GPU ist ausgefallen (Treiber-Reset). Es wird auf der CPU weitergerechnet; für die GPU bitte Fractalzoom neu starten.",
        "The GPU has failed (driver reset). Computing continues on the CPU; restart Fractalzoom to use the GPU again.",
    ),
    ("Gerät verloren", "Device lost"),
    ("Absturz im GPU-Teil", "Crash in the GPU part"),
    (
        "Interner Fehler der Rechen-Engine – bitte die Ansicht ändern oder neu starten.",
        "Internal error in the rendering engine – please change the view or restart.",
    ),
    ("Referenzrechnung verschwunden", "Reference computation vanished"),
    // --- crates/fz-engine/src/jobs.rs ---
    ("interner Fehler der Engine – bitte erneut versuchen", "internal engine error – please try again"),
    ("Referenz: {}", "Reference: {}"),
    ("leere Bildgröße", "empty image size"),
    ("Bild zu groß ({}×{})", "Image too large ({}×{})"),
    // --- crates/fz-engine/src/refs.rs ---
    (" · Kehrwert", " · Inverse"),
    ("Referenzrechnung abgestürzt", "Reference computation crashed"),
    // --- crates/fz-engine/src/render.rs, stream.rs, compile.rs ---
    ("{} + Sprünge", "{} + skips"),
    ("Deep-Weg ohne Referenz", "Deep path without reference"),
    ("GPU-Kernel wird übersetzt, vorerst CPU", "GPU kernel compiling, CPU for now"),
    ("GPU-Kernel nicht verfügbar: {}", "GPU kernel not available: {}"),
    (" (Grenze)", " (limit)"),
    ("{} · parallel zur Referenz", "{} · parallel to reference"),
    ("GPU verloren", "GPU lost"),
    // --- crates/fz-gpu/src/lib.rs, numtype.rs ---
    ("GPU-Gerät verloren: {}", "GPU device lost: {}"),
    ("Shader-Fehler: {}", "Shader error: {}"),
    ("nicht unterstützt: {}", "not supported: {}"),
    ("ungültige Eingabe: {}", "invalid input: {}"),
    ("GPU-Speicher reicht nicht: {}", "Not enough GPU memory: {}"),
    ("GPU-Submit dauerte {} ms (Budget {}), Auftrag abgebrochen", "GPU submit took {} ms (budget {}), job cancelled"),
    ("GPU-Selbsttest: {}", "GPU self-test: {}"),
    ("GPU vorübergehend nicht bereit: {}", "GPU temporarily not ready: {}"),
    ("f32 skaliert", "f32 scaled"),
    ("f32 + Sprünge", "f32 + skips"),
    ("floatexp + Sprünge", "floatexp + skips"),
    ("Double-Float", "double-float"),
    ("Double-Float + Sprünge", "double-float + skips"),
    // --- crates/fz-core/src/location.rs ---
    ("Zoom ist keine endliche Zahl", "Zoom is not a finite number"),
    ("leere Zahl", "empty number"),
    ("ungültiger Exponent in {}", "invalid exponent in {}"),
    ("keine Ziffern in {}", "no digits in {}"),
    ("ungültige Zahl {}", "invalid number {}"),
    ("Exponent zu groß", "exponent too large"),
    // --- crates/fz-core/src/render/delta_two.rs, sierpinski_exact.rs ---
    ("f64 skaliert", "f64 scaled"),
    ("f64 skaliert + Σ", "f64 scaled + Σ"),
    ("exakt (Bits)", "exact (bits)"),
    // --- fz-gpu: Fehler, die bis zur Oberfläche kommen können ---
    ("Auslesen nach {} ms nicht fertig", "Readback not finished after {} ms"),
    ("map_async fehlgeschlagen (Gerät zerstört oder verloren)", "map_async failed (device destroyed or lost)"),
    ("Kachel zu groß", "Tile too large"),
    ("Kachel zu groß für einen Auftrag ({} Byte Zustand > {})", "Tile too large for one job ({} bytes of state > {})"),
];

/// Texte für `trc` (Kontext, deutscher Schlüssel, englischer Text).
pub(crate) const C: &[(&str, &str, &str)] = &[
];
