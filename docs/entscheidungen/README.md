# Architekturentscheidungen (ADRs)

Jede wichtige Technikentscheidung bekommt eine eigene Datei `NNN-kurztitel.md` nach der [Vorlage](000-vorlage.md). Einmal angenommene ADRs werden nicht mehr umgeschrieben, sondern durch neue ADRs ersetzt („ersetzt durch 00X“).

| ADR | Titel | Status |
|---|---|---|
| [001](001-grundarchitektur.md) | Grundarchitektur (E1–E7): CPU+GPU, Rust+wgpu, eigener Bignum, Perturbation+Rebasing+BLA, zwei Rechenwege, Shader-Färbung, egui | angenommen 2026-12-03 |
| [002](002-gpu-zahlentypen-und-dispatch.md) | GPU-Zahlentyp-Leiter (f32 → f32r → BLA mit f32-Mantisse, dfexp als Qualitätsstufe, kein f64) und fortsetzbare Dispatches | angenommen 2026-12-03; Stufe 3 (BLA) ersetzt durch 004 |
| [003](003-video-schluesselbilder.md) | Zoomvideos: Schlüsselbilder je Zoomfaktor 2 (statt Exponential Map), gemeinsame Farben, H.264 über Media Foundation / PNG / ffmpeg.exe | angenommen 2026-12-04 |
| [004](004-bla-stufe-dfexp.md) | BLA-Stufe der GPU-Leiter: `dfexp+bla` mit ε = 2^-36 statt `f32r+bla` (Abnahme ≤ 0,05 % stabile Fehler gegen die CPU an den K5-Orten); ersetzt Stufe 3 aus 002 | angenommen 2026-12-04 (Schnellmodus wählbar) |
| [005](005-referenzsaetze-hilfswerte-detektor.md) | Tiefzoom für alle Formeln (P4): Referenzsätze mit Spuren (Julia: Mitte + kritischer Orbit), `OrbitZ` (Exponent je Komponente), Hilfswerte je Spur, `DeepClass`, Julia-Parameter in Hochpräzision, Arbeitsort und exakte Pixelabbildung (Kehrwert, Lambda), Detektor Σ, weiche Zoomgrenze 2²⁰ | angenommen 2026-12-05 |

## Rahmenbedingungen

| # | Festlegung | Quelle |
|---|---|---|
| R1 | Zielplattform: **Windows** (10/11). Muss auf **NVIDIA und AMD** laufen (Testgeräte: RTX 3060, Radeon Vega iGPU). | Nutzer, 2026-12-03 |
| R2 | Eigene Implementierung, **kein Nachbau**, kein Code aus Fraktaler 3 (AGPL), FractalShark (GPL) oder Imagina (AGPL) | Nutzer + [reference/README.md](../../reference/README.md) |
| R3 | Fokus: Hardwareeffizienz, Deep Zoom, viele Fraktalarten, eindrucksvolle Bilder und Videos | Nutzer |
| R4 | **Lizenzen:** Das Programm soll später ohne Urheberrechtsprobleme und ohne Lizenzzahlungen veröffentlicht werden können. Erlaubt sind Abhängigkeiten, die nur eine **Namensnennung** verlangen (MIT, Apache-2.0, BSD, zlib). **Nicht erlaubt:** Copyleft (GPL, LGPL, AGPL), kostenpflichtige oder kommerziell lizenzierte Komponenten. Selbst bauen, wo es keinen Nachteil hat (Kern, Bignum). Nicht ausgelieferte Entwicklerwerkzeuge (z. B. gmpy2 in Prüfskripten) und vom Nutzer selbst installierte Programme (z. B. `ffmpeg.exe`) fallen nicht darunter. Patentlizenzen für Videocodecs: siehe [K4](../messungen/k4-lizenzen.md) (H.264 über Windows Media Foundation, kein eigener Encoder). **Schriften mit Font-Lizenzen** (z. B. egui: Ubuntu Font Licence, Bitstream Vera) **sind erlaubt**. | Nutzer, 2026-12-03 (präzisiert) |
| R5 | **Clean-Room-Vorgehen:** Implementierung nur aus Recherche-Notizen und öffentlichen Quellen. Die Vorgänger-Analyse ist als „nicht als Bauplan“ markiert. Implementierende Agenten lesen keinen GPL/AGPL-Code. Regeln: [K4, Abschnitt 9.3](../messungen/k4-lizenzen.md). | Nutzer, 2026-12-03 |

## Offene Klärungen

Die Liste K1–K17 steht im [Recherchebericht](<../reports/Fraktal Deep Zoom Grundlagen.md>), Abschnitt „Was wir vor der Roadmap noch klären sollten“. Ergebnisse kommen nach [docs/messungen/](../messungen/).
