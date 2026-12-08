# V1-Leistungstest (`fractalzoom --bench`)

- **Stand:** 2026-12-04 05-09-14
- **Szenen und Messweise:** [`crates/fz-engine/src/bench.rs`](../../crates/fz-engine/src/bench.rs), Spezifikation [engine.md §6](../spec/engine.md)
- Erzeugt mit `fractalzoom --bench`; „kalt“ ohne gespeicherte Referenz, „warm“ dieselbe Ansicht noch einmal.

| Szene | Rechenweg | Zahlentyp | Referenz | Vorschau | Gesamt (kalt) | Gesamt (warm) | Submit max / Anzahl |
|---|---|---|---:|---:|---:|---:|---:|
| Mandelbrot Gesamtansicht | GPU | f32 | 0,1 ms | 1,6 ms | 13,3 ms | 3,7 ms | 0,2 ms / 18 |
| Mandelbrot 1e12 (K5 s1e12) | GPU | f32 | 1,2 ms | 4,0 ms | 31,5 ms | 19,7 ms | 7,1 ms / 24 |
| Mandelbrot 1e97 (K5 m1e97) | GPU | Double-Float + Sprünge | 28,7 ms | 53,3 ms | 278 ms | 241 ms | 9,8 ms / 45 |
| Mandelbrot 2e333 (K5 m2e333) | GPU | Double-Float + Sprünge | 90,7 ms | 128 ms | 380 ms | 268 ms | 12,9 ms / 49 |
| Mandelbrot 1e1135 (K5 m1e1135) | GPU | Double-Float + Sprünge | 1631 ms | 1766 ms | 2201 ms | 365 ms | 14,8 ms / 76 |
| Burning Ship 1e20 | GPU | f32 | 0,0 ms | 1,4 ms | 24,8 ms | 13,8 ms | 0,6 ms / 16 |
| Newton z³ − 1 | GPU | f32 | 0,0 ms | 0,8 ms | 4,0 ms | 4,0 ms | 0,3 ms / 11 |
| Lyapunov (AB) | GPU | f32 | 0,0 ms | 1,9 ms | 16,5 ms | 16,5 ms | 4,4 ms / 19 |
| Mandelbrot Gesamtansicht | CPU (4 Threads) | f64 | 0,0 ms | 10,2 ms | 164 ms | | |
| Mandelbrot 1e12 (K5 s1e12) | CPU (4 Threads) | f64 | 1,2 ms | 106 ms | 2148 ms | | |
| Mandelbrot 1e97 (K5 m1e97) | CPU (4 Threads) | f64 + Sprünge | 28,9 ms | 187 ms | 3390 ms | | |
| Mandelbrot 2e333 (K5 m2e333) | CPU (4 Threads) | floatexp + Sprünge | | | ≈ 10,2 s (hochgerechnet aus 78 %) | | |
| Burning Ship 1e20 | CPU (4 Threads) | f64 | 0,0 ms | 16,6 ms | 273 ms | | |
| Newton z³ − 1 | CPU (4 Threads) | f64 | 0,0 ms | 6,0 ms | 91,0 ms | | |
| Lyapunov (AB) | CPU (4 Threads) | f64 | 0,0 ms | 90,0 ms | 1620 ms | | |

**Abnahme (Roadmap M2):**

- Erste Vorschau Mandelbrot Gesamtansicht (warm): 1,3 ms (Ziel < 50 ms)
- Erste Vorschau Newton z³ − 1 (warm): 1,9 ms (Ziel < 50 ms)
- Erste Vorschau Lyapunov (AB) (warm): 1,8 ms (Ziel < 50 ms)
- 1080p Mandelbrot 1e97 (K5 m1e97): **521 ms Pixel** (ohne Referenz, Double-Float + Sprünge; GPU-Zeit 513 ms), gesamt 521 ms, längster Submit 12,7 ms (Ziel < 300 ms)
- 1080p Mandelbrot 1e1135 (K5 m1e1135): **796 ms Pixel** (ohne Referenz, Double-Float + Sprünge; GPU-Zeit 785 ms), gesamt 796 ms, längster Submit 13,9 ms (Ziel < 1000 ms)
- Längster GPU-Submit aller Messungen: 14,8 ms (Ziel 16 ms, Grenze + 25 % = 20 ms)

GPU: NVIDIA GeForce RTX 3060 (Vulkan). Bild 1280×720 (Abnahme 1920×1080). CPU-Messungen höchstens 8 s, darüber hochgerechnet. Dauer des Tests: 24 s.

<!-- Ergänzungen -->
## Ergänzungen (von Hand, bleiben bei neuen Läufen erhalten)

### Einordnung

- **Abnahme M2 auf der RTX 3060:**
  - **Erfüllt:**
    - 1080p bei 1e1135 in rund 0,8 s, ohne Referenzorbit (Ziel < 1 s);
    - erste Vorschau flacher Ansichten unter 2 ms nach `set_view`;
    - längster Submit unter 16 ms (Grenze 20 ms).
  - **Verfehlt:** 1080p bei 1e97 braucht rund 0,52 s (Ziel < 0,3 s).
    - Das ist eine bewusste Entscheidung: [ADR 004](../entscheidungen/004-bla-stufe-dfexp.md) stellt Genauigkeit vor Tempo. Die schnelle Stufe `f32r+bla` (≈ 0,19 s) hatte rund 1 % sichtbar falsche Pixel.
    - In den Einstellungen gibt es „Tiefzoom: Schnell“ (≈ 0,35 s).
    - Beim Erkunden in 720p sind es etwa 0,24 s.
  - **Referenz bei 1e1135:**
    - Sie dauert 1,7–2,4 s (3 Threads, Periode 1.303.804). Newton ist dort zu teuer, deshalb wird die Mitte mit Ball-Stopp gerechnet.
    - Beim Weiterzoomen wird sie wiederverwendet (Spalte „warm“).
- „kalt“ enthält die Leiter-Prüfung nach der Vorschau (einmal Rohdaten lesen) und das
  Aufwärmen der GPU-Takte; Schwankungen von ±30 % zwischen Läufen sind normal (Desktop, andere
  Prozesse). Die GPU-Zeit (Zeitstempel) ist stabiler als die Wanduhr.
- CPU-Messungen sind auf 8 s begrenzt und bei 2e333 hochgerechnet (die Vorschau zählt dabei nicht
  zum Fortschritt, die Hochrechnung ist grob: 10–45 s in verschiedenen Läufen).
- Das Startbudget eines Auftrags merkt sich `fz-gpu` inzwischen je Kernel und Referenz. Ein Auftrag an einem neuen Ort startet mit der vorsichtigen Regel. Der frühere 2-ms-Notbehelf der Engine ist entfernt.

### AMD Radeon (iGPU des Ryzen 7 5700G), Vulkan, `FZ_ADAPTER=amd`

Zielzeit 8 ms (integrierte GPU, ADR 002). Auf der iGPU kostet schon ein Iterationsschritt über
1,6 Mio. aktive Pixel etwa 8 ms (Pixelzustand lesen und schreiben im gemeinsamen Hauptspeicher); der
Regler blieb dann bei Budget 1 stehen. Die Engine rechnet die Ansicht dort deshalb in Zeilenbändern
zu höchstens 300.000 Pixeln und Exporte in Kacheln zu 512×512.

| Messung | ohne Bänder | mit Bändern |
|---|---:|---:|
| 1080p 1e97, Pixel | 11,1 s | 2,2 s |
| 1080p 1e1135, Pixel | 17,9 s | 5,2 s |
| 720p 2e333, gesamt (kalt) | 5,6 s | 1,35 s |
| längster Submit (alle Szenen) | 20,2 ms | 9,4 ms (Grenze 10 ms) |
| Export 1080p mit 2×2-Supersampling bei 1e97 (Oberfläche) | 21,5 s | 8,4 s |

Die UI-Skripte `engine.json` laufen auf der iGPU ohne Fehler (Bänder ohne sichtbare Nähte).

### DX12 (`FZ_BACKEND=dx12`, RTX 3060)

FXC übersetzt einen Kernel in 0,3–3,6 s. Die Engine übersetzt im Hintergrund (eigener Thread, die
Formel der ersten Ansicht zuerst); solange ein Kernel fehlt, rechnet die Ansicht auf der CPU
(Statuszeile: „GPU-Kernel wird übersetzt, vorerst CPU“) und wechselt auf die GPU, sobald er fertig ist.
Die Oberfläche lief dabei gleichmäßig weiter (Skript mit 60 Aktionen direkt nach dem Start:
Abstand je Aktion 52 ms, höchstens 56 ms, also etwa 17 ms je Frame).
