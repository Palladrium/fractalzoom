# Architektur von Fractalzoom (V1)

- **Stand:** 2026-12-04
- **Grundlage:**
  - Entscheidungen: [ADR 001](entscheidungen/001-grundarchitektur.md), [ADR 002](entscheidungen/002-gpu-zahlentypen-und-dispatch.md)
  - Planung und Anforderungen: [Roadmap](roadmap.md), [Anforderungen](anforderungen.md)
- **Spezifikationen:** [Formeln](spec/formeln.md), [Färbung](spec/faerbung.md)

## 1. Überblick

```
fz-app (egui/eframe, Bin "fractalzoom")
   │  spricht nur über die Engine-Schnittstelle
   ▼
fz-engine ── Rechenthread: Aufträge, Progressivität, Abbruch, CPU/GPU-Wahl, Referenz-Wiederverwendung, Export
   │                  │
   ▼                  ▼
fz-core (Mathe, CPU)   fz-gpu (wgpu/WGSL)
   │                  │
   ▼                  ▼
fz-num (Bignum)      fz-color (Färbung, Referenz für den Färbe-Shader)
```

| Crate | Inhalt |
|---|---|
| `fz-num` | Festkomma-Bignum (aus K1), floatexp-Arithmetik |
| `fz-core` | gemeinsame Typen, Formelkatalog, Orte, Referenzorbit, Periodensuche, Newton zum Minibrot, BLA, CPU-Renderer (Deep und Standard) |
| `fz-color` | Verläufe (Oklab), Transferfunktionen, CPU-Färbung, Vorlagen, Supersampling-Mittelung |
| `fz-gpu` | `GpuContext`, Kernel (Zahlentyp-Leiter, BLA, Standardformeln), Scheduler mit fortsetzbaren Dispatches, Färbe- und Verkleinerungs-Shader |
| `fz-engine` | die einzige Schnittstelle für die Oberfläche ([`lib.rs`](../crates/fz-engine/src/lib.rs)): Rechenthread, Referenzen, Kernel im Hintergrund, Bildaufträge, Leistungstest (Umsetzung: [engine.md §8](spec/engine.md)) |
| `fz-video` | Zoomvideos: Schlüsselbild-Plan, gemeinsame Farben, Zusammensetzen, Encoder (PNG, Media Foundation, ffmpeg.exe), [ADR 003](entscheidungen/003-video-schluesselbilder.md) |
| `fz-app` | Oberfläche |
| `fz-i18n` | Sprache der Oberfläche (Deutsch/Englisch): `tr`/`trf!`/`n_` mit dem deutschen Text als Schlüssel, englische Tabellen je Bereich, Zahlenformat, Erkennung der Windows-Anzeigesprache (seit 2.0.0; Glossar [glossar-ui.md](glossar-ui.md)) |

## 2. Verträge (nur in Absprache ändern)

1. **`fz-core::types`:**
   - `RawPixel` (16 Byte, gleich auf CPU und GPU), `flags`, `RawImage`;
   - `Fexp`/`CFexp` (reine Daten);
   - `ReferenceOrbit` (Orbitwerte als `OrbitZ` mit Exponent je Komponente), `BlaTable`/`BlaEntry`;
   - Referenzsatz `ReferenceSet`/`Track`/`TrackKind`/`TrackAux` (Spuren, Rebasing-Ziel, Hilfswerte; [ADR 005](entscheidungen/005-referenzsaetze-hilfswerte-detektor.md));
   - `IterStats`.
2. **`fz-core::formula`:** `FormulaId` und die Metadaten (seit P4 mit Tiefzoom-Klasse `DeepClass`). Neue Formeln dürfen hinzukommen. Wer eine hinzufügt, ergänzt auch die Spezifikation und beide Implementierungen.
3. **`fz-core::location`:** `Location`, `LocationDto` (seit P4 mit Julia-Parameter in Hochpräzision `julia_hp`, weiche Zoomgrenze `MAX_ZOOM_LOG2 = 2²⁰`) und die Pixelkonventionen (siehe unten). Wegwahl und Pixelabbildung des Deep-Wegs je Formel und Modus: `fz-core::paramap` (ADR 005).
4. **`fz-color`:**
   - `Coloring`, `Gradient`, `Transfer`;
   - die Färberegeln aus [faerbung.md](spec/faerbung.md).
5. **`fz-engine` (öffentliche API):**
   - `Engine`, `ViewRequest`, `EngineStatus`, `DisplayImage`;
   - `ImageJob`, `JobHandle`, `JobEvent`, `ImageResult`, `EngineSettings`.

Die echte Engine ersetzt nur die Implementierung (`stub.rs`), nicht die API.

## 3. Konventionen

- **Pixel und Zoom:**
  - Zoom 1 entspricht einer Bildhöhe von 4 Einheiten.
  - Pixelabstand `s = 4/(2^zoom_log2 · H)`.
  - Pixel `(x, y)` liegt bei `Mitte + rot(θ)·((x + ½ − W/2)·s, (H/2 − y − ½)·s)`. Der Imaginärteil zeigt nach oben.
- **Mitte:** Festkomma als `IBig / 2^frac_bits`. `frac_bits ≥ log2(Zoom) + log2(H) + 64`.
- **Seitenverhältnis:** Alle Ansichten und Exporte sind **16:9** (720p, 1080p, 1440p, 4K; seit V2 auch 240p = 426 × 240 und 480p = 854 × 480, gerade Breiten für H.264, Seitenverhältnis bis auf 0,1 % genau). Die Oberfläche zeigt das Bild eingepasst (Letterbox) und skaliert. Was man sieht, ist genau das, was gerendert wird.
- **Anzeigebild:** `Rgba8Unorm` mit sRGB-kodierten Werten. Es gehört der Engine und wird von der Oberfläche bei egui-wgpu registriert.
- **Sprache:**
  - Oberfläche: Deutsch und Englisch (`fz-i18n`, seit 2.0.0). Neue Texte immer mit `tr`/`trf!` und Eintrag in `crates/fz-i18n/src/en/`; Schlüssel in Dateien und Skripten bleiben sprachunabhängig.
  - Bezeichner im Code: Englisch.
  - Kommentare: Deutsch oder Englisch.

## 4. Threads

| Thread | Aufgabe |
|---|---|
| UI-Thread (eframe) | zeichnet, ruft nicht-blockierende Engine-Methoden auf |
| Engine-Thread | Auftragsschleife; reicht GPU-Arbeit in kurzen Submits ein (16 ms beim Bedienen, ADR 002) und prüft zwischen den Submits auf neue Befehle |
| CPU-Pool (rayon) | `EngineSettings::cpu_threads`; Standard: alle logischen Prozessoren, keine feste Obergrenze (V2, N7); Priorität „unter normal“, damit die Oberfläche flüssig bleibt |
| Referenzorbit | bis zu 3 Threads aus `fz-num` (K1), ab 1 kBit Präzision. Seit V2 (P5-2): bis zu „physische Kerne − 1“ (`Threads::Auto`, Vorab-Kalibrierung beim Start); solange ein Orbit läuft, nutzt die Bildpunkt-Rechnung entsprechend weniger Threads |
| Video, Bild speichern | eigene Threads; reichen ihre Bildaufträge über `JobSubmitter` selbst ein (unabhängig von UI-Frames) |
| Entdecken-Jobs (Minibrot-Suche, „Was ist hier?“, Zielberechnung; `fz-engine/src/navigate.rs`) | je ein eigener Thread, Priorität „unter normal“, ohne Zeitgrenze, abbrechbar |

Die GPU-Queue ist gemeinsam; Reihenfolge der Submits ⇒ Schreiben vor Anzeigen.

## 5. Regeln für alle Beteiligten

1. **Clean Room** (R5, [K4 9.3](messungen/k4-lizenzen.md)):
   - Kein Code aus Fraktaler 3, FractalShark, Imagina, Kalles Fraktaler oder zoomasm lesen oder übernehmen.
   - Die frühe Vorgänger-Analyse (nach fremdem AGPL-Quellcode, nicht veröffentlicht) nicht lesen.
   - Eigene Prototypen (`prototypes/k1-bignum`, `k5-bla`, `k2k3-gpu`) und `examples/` dürfen übernommen werden.
   - Zu jedem Kernmodul kommt eine kurze Herleitung nach `docs/herleitung/`.
2. **Lizenzen** (R4): Nur Abhängigkeiten unter MIT, Apache-2.0, BSD, ISC, Zlib, Unicode oder BSL-1.0. Geprüft wird mit `cargo deny check licenses bans sources` (siehe [deny.toml](../deny.toml)). Keine neuen Abhängigkeiten ohne diese Prüfung.
3. **GPU-Sicherheit:**
   - Kein Submit länger als 500 ms. Ziel: 16 ms beim Bedienen, höchstens 100 ms beim Rendern.
   - Jede Schleife im Shader ist durch ein Budget begrenzt.
   - Keine TDR-Registry ändern.
   - Bei Geräteverlust: nicht in einer Schleife neu versuchen, sondern auf die CPU zurückfallen und melden.
4. **CPU:** Builds mit höchstens 8 Jobs (`.cargo/config.toml`). Tests und Messungen mit höchstens 8 Threads, solange mehrere Agenten gleichzeitig arbeiten höchstens 4 (`RAYON_NUM_THREADS=4`).
5. **Laufzeit:** Kein Test und keine Messung länger als etwa 2 Minuten. Lange Validierungen werden mit `#[ignore]` markiert und nur gezielt gestartet.
6. **Git:** keine Commits (Vorgabe des Nutzers).

## 6. Tests

| Ebene | Was |
|---|---|
| Einheit | `cargo test` je Crate, schnell (< 30 s) |
| Kreuztest | GPU gegen CPU je Formel ([formeln.md, Abschnitt 5](spec/formeln.md)) |
| Validierung | Deep-Weg gegen Hochpräzision an Stichproben (aus K5) |
| UI | Automatik-Modus der App (`--script`, siehe `fz-app`) mit Screenshots; Fenster-Screenshot per [tools/capture-window.ps1](../tools/capture-window.ps1) |
| Leistung | `fractalzoom --bench` (kurz, < 2 min) |
