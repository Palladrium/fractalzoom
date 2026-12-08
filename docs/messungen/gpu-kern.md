# GPU-Rechenkern (M2): Messungen und Prüfungen

- **Stand:** 2026-12-04
- **Code:** [`crates/fz-gpu`](../../crates/fz-gpu/src/lib.rs), Tests in `crates/fz-gpu/tests/gpu/`
- **Grundlage:** [ADR 002](../entscheidungen/002-gpu-zahlentypen-und-dispatch.md), [K2/K3](k2k3-gpu.md), Herleitung [gpu-zahlentypen.md](../herleitung/gpu-zahlentypen.md)
- **System:** NVIDIA GeForce RTX 3060 (Treiber 560.94 Vulkan, 32.0.15.6094 DX12), Ryzen 7 5700G,
  Windows 10 22H2, Rust 1.99, wgpu 30.0.2. AMD Radeon (iGPU des 5700G) nur für die
  Kompatibilität (Abschnitt 7). Andere Agenten rechneten nebenher auf der CPU; Testseite höchstens
  4 Threads.

## Ergebnis in Kürze

1. **Alle 172 Kernel** (15 Deep-Formeln × 7 Zahlentypen × DE, 41 Formeln im Standard-Weg, Julia-Modus)
   entstehen aus einer Formel-IR und übersetzen unter **Vulkan und DX12 (FXC)**. Für FXC waren zwei
   Umgehungen nötig (interner Compilerfehler, Abschnitt 6).
2. **Deep-Weg 1080p mit BLA (`f32r+bla`):** 1e30 in 140 ms, **1e97 in 169 ms**, 2e333 in 195 ms
   GPU-Zeit (Ziel M2: 1e100 < 0,3 s). `f32r+bla` ist 1,6–1,7× so schnell wie `fexp+bla`. `dfexp+bla`
   (Qualität) braucht 0,47–0,63 s. **Nachtrag 2026-12-04 (Abschnitt 3.6, ADR 004):** `f32r+bla` hatte
   einen Fehler (Ringe mit falschen Iterationszahlen in der Tiefe), jetzt behoben (+7–11 % Zeit). Die
   f32-Mantisse verfehlt aber die Abnahme gegen die CPU (0,5–1 % stabile Fehler); BLA-Stufe der
   Leiter ist jetzt **`dfexp+bla` mit ε = 2^-36**: 1080p bei 1e97 in 0,50 s, 2e333 in 0,57 s,
   1e1135 in 0,77 s, stabile Fehler 0,009–0,026 %.
3. **Kreuztests bestanden** (Abschnitt 3): Standard-Weg gegen CPU-f64 für alle 41 Formeln (+ Julia),
   Deep-Weg gegen dashu für alle 15 Deep-Formeln und alle Typen bei 2^8, 1e10 und 1e30;
   **dfexp ohne echte Fehler**. Die CPU-Renderer aus `fz-core` stimmen mit der unabhängigen
   Test-Referenz überein; ihre Referenzorbits laufen unverändert auf der GPU.
4. **Färbung:** GPU gleich `fz_color::colorize` bis auf ±1 je Kanal; einzige Ausnahme ±2 in 4 von
   23.668 Kanälen (LUT-Index kippt an einer Klassengrenze, steiler Verlauf). Supersampling bitgleich.
5. **Fortsetzbare Dispatches** sind bitgleich zu einem Dispatch in einem Stück (7 Typen/Formeln, bis
   1.717 Submits). Der längste Submit lag bei Ziel 16 ms bei **10,7–13,9 ms**, bei Ziel 33 ms bei
   22,9–27,4 ms (Grenze: Ziel + 25 %). Das Startbudget eines Auftrags stammt nur noch aus Aufträgen
   mit derselben Referenz (Abschnitt 4).

## 1. Selbsttest beim Gerätestart

65.536 zufällige Paare (b = a·2^±20), Zahl der exakten Ergebnisse:

| Gerät | fma fusioniert | Dekker-Produkt | two_sum ungeschützt | two_sum mit `one` | gewählt |
|---|---:|---:|---:|---:|---|
| RTX 3060 Vulkan | 65.536 | 65.536 | 4.746 | 65.536 | fma |
| RTX 3060 DX12 (FXC) | 0 | 65.500 | 4.746 | 65.536 | Dekker |

## 2. Durchsatz (RTX 3060, Vulkan, Ziel 33 ms, 2 Submits in der Schlange, warm, Median aus 3)

Deep-Weg, Mandelbrot, Orte aus K5/K2K3 (Minibrot-Kette), Referenz mit Ball-Periodenstopp (dashu,
nur im Test), BLA-Tabelle aus `fz_core::bla::build` (ε = 2^-24, ab Ebene 3; dfexp: ε = 2^-40).
„It/s logisch“ zählt `n` je Pixel (innen = `max_iter`).

| Ort (max_iter) | Bild | Typ | GPU-Zeit | Wand | Submits | längster | Mrd. It/s logisch |
|---|---|---|---:|---:|---:|---:|---:|
| 1e30 (100 k) | 800×450 | **f32r+bla** | **32 ms** | 33 ms | 7 | 9,9 ms | 165 |
| 1e30 | 800×450 | fexp+bla | 54 ms | 55 ms | 10 | 14,7 ms | 99 |
| 1e30 | 800×450 | dfexp+bla | 100 ms | 101 ms | 14 | 15,7 ms | 54 |
| 1e30 | 800×450 | f32 (ohne BLA) | 57 ms | 57 ms | 9 | 16,5 ms | 95 |
| 1e30 | 800×450 | f32r (ohne BLA) | 155 ms | 157 ms | 18 | 21,7 ms | 34 |
| 1e30 | 1920×1080 | **f32r+bla** | **140 ms** | 149 ms | 16 | 19,0 ms | 221 |
| 1e30 | 1920×1080 | fexp+bla | 241 ms | 250 ms | 21 | 21,6 ms | 128 |
| 1e30 | 1920×1080 | dfexp+bla | 470 ms | 480 ms | 32 | 22,2 ms | 66 |
| 1e97 (1 Mio.) | 800×450 | **f32r+bla** | **37 ms** | 38 ms | 9 | 9,3 ms | 1.476 |
| 1e97 | 800×450 | fexp+bla | 59 ms | 60 ms | 11 | 13,1 ms | 933 |
| 1e97 | 800×450 | dfexp+bla | 106 ms | 106 ms | 12 | 15,8 ms | 522 |
| 1e97 | 1920×1080 | **f32r+bla** | **169 ms** | 183 ms | 18 | 18,6 ms | 1.880 |
| 1e97 | 1920×1080 | fexp+bla | 266 ms | 276 ms | 24 | 21,2 ms | 1.189 |
| 1e97 | 1920×1080 | dfexp+bla | 527 ms | 546 ms | 36 | 21,4 ms | 602 |
| 2e333 (5 Mio.) | 800×450 | **f32r+bla** | **40 ms** | 40 ms | 9 | 9,1 ms | 13.280 |
| 2e333 | 800×450 | fexp+bla | 63 ms | 64 ms | 10 | 13,2 ms | 8.237 |
| 2e333 | 800×450 | dfexp+bla | 121 ms | 122 ms | 14 | 16,7 ms | 4.315 |
| 2e333 | 1920×1080 | **f32r+bla** | **195 ms** | 205 ms | 19 | 19,0 ms | 15.526 |
| 2e333 | 1920×1080 | fexp+bla | 306 ms | 315 ms | 25 | 24,3 ms | 9.829 |
| 2e333 | 1920×1080 | dfexp+bla | 628 ms | 630 ms | 41 | 27,4 ms | 4.798 |

- Referenz (dashu, nur Test): 1e30 3.088 It. in 0,01 s, 1e97 20.354 It. in 0,05 s, 2e333 162.953 It.
  in 0,53 s. Tabelle 1–9 ms. Beides ist in der Wandzeit **nicht** enthalten.
- Gegen den Prototyp (K2/K3, `fexp+bla`, Ebene 1): `fexp+bla` ist hier etwas langsamer (54 statt
  38 ms bei 1e30), weil die Tabelle aus `fz-core` erst ab Ebene 3 speichert; `f32r+bla` gleicht das
  mehr als aus.
- `f32r` ohne BLA ist mit 34 Mrd. It/s langsamer als im Prototyp (54): mehr Arbeit pro Schritt
  (Referenz mit Exponent je Komponente für die Betragsformeln, allgemeine Formel statt
  Mandelbrot-Sonderfall). Die Stufe dient nur flachen Bildern unter ~5.000 Iterationen; dort zählt
  das wenig. Optimierung offen (Abschnitt 8).

Standard-Weg (f32 direkt), Standardansicht, 1920×1080:

| Formel | max_iter | GPU-Zeit | Wand | Mrd. It/s logisch |
|---|---:|---:|---:|---:|
| Mandelbrot | 5.000 | 5,3 ms | 14,0 ms | 184 |
| Burning Ship | 5.000 | 5,2 ms | 14,1 ms | 183 |
| Magnet I | 2.000 | 3,8 ms | 12,3 ms | 81 |
| Newton z⁵ − 1 | 200 | 2,2 ms | 10,4 ms | 13 (wenige Schritte je Pixel) |

Die Wandzeit enthält hier das Anlegen der Puffer (9 ms bei 2 Mio. Pixeln). Beim Bedienen
übergibt die Engine den vorigen Auftrag an `create_job(.., Some(alt))`, dann entfällt das.

## 3. Kreuztests (`cargo test -p fz-gpu`)

### 3.1 Standard-Weg gegen CPU-f64 (formeln.md 5)

64×36 in der Standardansicht, alle 41 Formeln, dazu Julia-Modus aller `julia_capable`-Formeln
(69 Fälle). Chaos-Test wie K5: abweichende Pixel werden auf der CPU um `2^-20·max(|p|,1)` verschoben
nachgerechnet; ändert sich die CPU-Antwort, ist das Pixel *chaotisch*. „Toleranz“: konvergiert
gegen innen, weil ε in f32 (1e-5) und f64 (1e-9) verschieden ist (formeln.md 1.3).

- **Stabile Fehler:** 0 in 62 Fällen; 1–4 Pixel (≤ 0,17 %) bei Perpendicular Mandelbrot, Phoenix,
  Sinus/Julia, cosh/Julia, Potenzturm, Lyapunov. Grenze 0,5 %. Mittleres Δn (geklemmt ±2) |·| < 0,25.
- **Abweichungen über 2 %** nur bei chaotischen bzw. präzisionsbegrenzten Fällen: Magnet I/Julia
  5,4 % (alle chaotisch), Sierpiński 3,1 % (die Verdopplungsabbildung verbraucht die 24 Bit von f32:
  Pixel auf den Linien entkommen ~29 Schritte früher als mit 53 Bit; alle chaotisch), cosh/Julia
  3,0 %, Sinus/Julia 2,3 %, Nova 2,0 % (Toleranz: langsame lineare Konvergenz, f32 erreicht 1e-5
  vor f64 1e-9).
- **Gefunden und behoben:** Newton z⁴/z⁵/z⁸, Nova und Newton sin liefen in f32 über, wenn eine Bahn
  nahe 0 weit hinausgeschleudert wird (z⁸ > 3·10³⁸ → NaN → „entkommen“). Jetzt in gleichwertiger,
  überlauffreier Form (z. B. `(3/4)z + 1/(4z³)`): Newton z⁴ 2,95 % → 0,17 %, z⁸ 1,56 % → 0,17 %.
- **Distanzschätzung** (Mandelbrot, Multibrot 3): 99,8 % der Pixel innerhalb 5 % der CPU.

### 3.2 Deep-Weg gegen dashu

Wahrheit: direkte Iteration in dashu mit `frac_bits + 64` Bit. Testorte: Randpunkte je Formel
(automatisch gesucht, Raster 9×9, Zoom ×4 je Stufe, letzte Stufe 75-%-Quantil von n), Bild 96×54.

**Flach (Zoom 2^8, max. 300 Iterationen, jedes 2. Pixel, 1.296 Stichproben):** der stärkste Test der
Delta-Formeln, weil dort fast alle Pixel stabil sind. Chaos-Test bei ±1e-6 Pixel und zusätzlich
**Präzisions-Chaos-Test**: dieselbe Perturbation in dashu mit p − 8 … p + 8 Bit (p = 24 bzw. 48) und
mit Rauschen ±2^-p je Schritt (8 Folgen). Ergebnis:

| | Mandelbrot, Multibrot 3–5, Tricorn, Tricorn 3, Celtic, Heart, Buffalo, Perp. Celtic | Burning Ship, Burning Ship 3, Perp. Mandelbrot, Perp. Burning Ship, Celtic Mandelbar |
|---|---|---|
| dfexp, dfexp+bla | **0 stabile Fehler** | **0 stabile Fehler**; 1–9 Pixel „chaotisch innen“ |
| f32, f32r, fexp, f32r+bla | 0 stabile Fehler | ≤ 2 stabile Fehler (≤ 0,15 %), 1–13 „chaotisch innen“ |

**„Chaotisch innen“:** Die Betragsformeln haben im Inneren chaotische Attraktoren. Die Wahrheit
(≥ 64 Bit) bleibt beschränkt, jede Rechnung mit 24–53 Bit entkommt irgendwann zufällig (geprüft: die
exakte Formel in dashu mit 40, 48 oder 53 Bit entkommt an denselben Pixeln nach 120–270 Schritten,
f64 und dashu liegen dort schon bei Zoom 2^12 auseinander). Das betrifft CPU und GPU gleich und ist
kein Fehler des Typs; Grenze im Test 2 %.

**Zoom 1e10 (max. 4.000, jedes 3. Pixel, 576 Stichproben)**, Chaos-Test ±1e-2 px: alle 15 Formeln ×
6 Typen ohne stabile Fehler (Tricorn f32-Typen: 1–2 „chaotisch innen“). Die Orte der Betragsformeln
sind dort so chaotisch, dass auch dfexp an 40–93 % der Stichproben ein anderes n hat – die Wahrheit
ändert sich dort schon bei ±1e-9 px. Mandelbrot dfexp: 46 von 576 anders, alle chaotisch.

**Zoom 1e30** (`deep_all_formulas_1e30`, `#[ignore]`, max. 10.000): siehe Abschnitt 3.3.

### 3.3 Zoom 1e30

`deep_all_formulas_1e30` (Zoom 2^99,7, max. 10.000, 96×54, jedes 3. Pixel, Chaos-Test ±1e-2 px,
70 s): **alle 15 Formeln × alle Typen ohne stabile Fehler.** Auszug:

| Formel | Typ | n-Bereich | anders | stabil |
|---|---|---|---:|---:|
| Mandelbrot | f32 / f32r / f32r+bla / fexp+bla | 2.600–5.712 | 244 / 244 / 230 / 232 | 0 |
| Mandelbrot | dfexp / dfexp+bla | | 56 / 68 | 0 |
| Multibrot 3 | f32r / f32r+bla / dfexp | 4.501–8.811 | 230 / 207 / 71 | 0 |
| Multibrot 5 | f32r / f32r+bla / dfexp | 3.712–8.964 | 237 / 213 / 65 | 0 |
| Tricorn | f32r / dfexp | 4.738–9.909 (94 innen) | 132 / 3 | 0 (1 chaotisch innen bei f32r) |
| Burning Ship | f32r / dfexp | 400–9.756 | 561 / 532 | 0 |
| Perp. Mandelbrot | f32r / dfexp | 276–9.881 | 567 / 545 | 0 |
| Celtic Mandelbar | f32r / dfexp | 342–4.836 | 538 / 476 | 0 |

BLA verringert die Zahl abweichender Pixel leicht (230 statt 244), wie in K2/K3: weniger gerundete
Schritte. Die hohen Zahlen bei den Betragsformeln sind Chaos (siehe 3.2).

### 3.4 Färbung und Supersampling

GPU-Färbung (`colorize_raw`) gegen `fz_color::colorize`, 5 Färbungen (alle Transfers inkl.
Histogramm, Kantenbetonung, Innenfarbe, Newton-Schattierung, verschiedene Verläufe), Rohbilder:
synthetisch (alle Pixelarten, 97×61) und echt (Mandelbrot mit DE, Newton 5, Lyapunov, Magnet I,
160×90):

| Rohbild | Histogramm | Log | Wurzel | Linear | Kanten+Innen |
|---|---|---|---|---|---|
| synthetisch | 0 | **2** (4 von 23.668 Kanälen) | 0 | 0 | 0 |
| Mandelbrot | 1 (10 Kanäle) | 0 | 0 | 0 | 1 (10) |
| Newton z⁵ − 1 | 0 | 0 | 0 | 1 (1) | 0 |
| Lyapunov | 0 | 0 | 0 | 0 | 0 |
| Magnet I | 0 | 0 | 0 | 0 | 0 |

Max. |Δ| je Kanal. Der Fall ±2: v = 960,6, Verlauf „Feuer“ mit Dichte 2,5 – `ln` auf GPU und CPU
unterscheidet sich im letzten Bit, der LUT-Index kippt um einen Eintrag, und benachbarte Einträge
unterscheiden sich in diesem steilen Abschnitt um 2. Das Histogramm (n_min per atomicMin, 4.096
Klassen, CDF auf der GPU in einer Arbeitsgruppe) weicht höchstens um 1 ab.

Supersampling (`downsample`, Faktor 2/3/4) gegen `fz_color::downsample_rgba8`: bitgleich.
16-Bit-Ausgabe (`downsample_rgba16`) auf 8 Bit gerundet ±1.

### 3.5 Gegen die CPU-Renderer aus `fz-core` (`t_fzcore`)

- **Zwei unabhängige Lesarten der Spezifikation stimmen überein:** Die f64-Test-Referenz dieses Kerns
  und `fz_core::render::standard::standard_pixel` liefern in allen 69 Fällen dasselbe Ergebnis
  (0,00 %), bis auf 4 chaotische Pixel bei Magnet I/Julia (0,17 %). GPU gegen `fz-core`: wie in 3.1.
- **Deep-Weg mit Referenz aus `fz_core::reference::compute`** (wie in der Engine): Das GPU-Bild mit
  diesem Orbit ist bitgleich zum GPU-Bild mit der Test-Referenz (Format, Rebasing am Ende, Versatz).
  Gegen die dashu-Wahrheit (1e30, 576 Stichproben, ohne BLA auf der CPU):

  | Formel | GPU f32r / f32r+bla / dfexp ≠ Wahrheit | fz-core CPU (f64) ≠ Wahrheit |
  |---|---:|---:|
  | Mandelbrot | 244 / 230 / 56 | 40 |
  | Multibrot 3 | 230 / 207 / 71 | 44 |
  | Burning Ship | 561 / – / 532 | 528 |

  dfexp (48 Bit) liegt nahe am CPU-f64 (53 Bit); alle Abweichungen sind chaotisch (3.3).
- **Gefunden und behoben:** Der Fluchttest im umskalierten Raum verglich mit einer Schwelle
  `R²·2^(−2ep)`, die bei `ep < −50` gekappt war; liegt dann `|Z|` zwischen R = 1000 und 2^10, entkam
  das Pixel einen Schritt zu spät. Jetzt `|x_s|²·2^(2ep) > R²` (exakt).

### 3.6 Tiefe Regression gegen die CPU (K5-Orte)

**Anlass (QA, 2026-12-04):** Die Anwendung zeigte bei 2e333 mit `f32r+bla` zusätzliche scharfe
Ringe und gepunktete Bänder, die auf der CPU (`floatexp + Sprünge`) fehlen. Bei 1e97 wichen die
Ringbreiten ab. Export 720p bei 2e333, GPU gegen CPU: **95,5 % der Pixel weichen um mehr als 8
Stufen je Kanal ab, 75,7 % um mehr als 32.**

**Test** `t_k5` (neu):
- **Orte:** K5-Orte 1e97, 2e333, 4e755, 1e1135 (dazu für Messungen 1e30 und 1e60).
- **Referenz wie in der Engine:**
  - `auto_reference` mit `bits_for_zoom + 40` Bit;
  - bei 4e755 und 1e1135 der Kern aus der K5-Datei, weil Newton dort zu teuer ist.
- **Tabellen:** `dc_max_for · 1,25`, ab Ebene 3.
- **Vergleich:** `μ = n + frac` je Pixel gegen den CPU-Renderer aus `fz-core` (gleiche Referenz, ε = 2^-40).
- **Chaos-Test:** Jedes abweichende Pixel rechnet die CPU an ±s Pixel in x und y nach, für s = 1e-8, 1e-4 und 1e-2. Zwei Lesarten:
  - **μ (streng):** |Δμ| > 0,05 gilt als Abweichung. Sie ist erklärt, wenn das GPU-μ im Bereich der verschobenen CPU-Werte liegt oder diese mindestens so stark schwanken wie der Fehler. „Stabil“ heißt: auch bei 1e-2 px nicht erklärt.
  - **n wie K5/K2K3:** Ein anderes n gilt als chaotisch bei s, wenn die CPU ihr n bei Verschiebung um s ändert.
- **Ringe:** Anteil stabiler Fehler im schlimmsten von 16 Ringen gleicher Pixelzahl (nach CPU-μ geordnet).
- **Abweichungskarten:** `target/<profil>/tmp/k5/*_diff.png`. Grau = gleich, gelb/orange/braun = durch 1e-8/1e-4/1e-2 px erklärt, rot = stabil.

**Ursache:** Nach dem Rebasing am Periodenende (`Z_0 = 0`) rechnet der schnelle Schritt `w' = w²·2^ep`
(Abschnitt 4, „Z = 0 schnell“). Für ep zwischen −100 und −63 ist `|w'|` < 2^-63, und `|w'|²` läuft in
f32 auf 0 unter. Das hatte drei Folgen:

- Die Umskalierung prüfte `|w|² < 2^-40 && |w|² > 0`. Sie griff nicht, weil `|w|²` = 0 war.
- Der BLA-Test las `|δz|² = 0 < R²` und nahm den längsten Sprung (bis 16.384 Iterationen), weit
  außerhalb seines Gültigkeitsradius.
- Betroffen waren alle Pixel, deren `|δz|` am Periodenende in einem bestimmten Bereich lag, also
  ganze Ringe.

Das gilt für `f32r+bla` und `dfexp+bla`, nicht für `fexp+bla`, das immer den floatexp-Schritt
rechnet. Gefunden mit einer Spur eines Pixels: `dfexp+bla` gegen `dfexp+bla` mit langsamem Schritt
nach jedem Sprung; die Spuren trennen sich genau dort. Ohne BLA blieb der Fehler harmlos (verspätete
Umskalierung). Deshalb fiel er in den Tests bis 1e30 (Abschnitt 3.3) nicht auf.

**Korrektur** (`deep_scaled.wgsl`): Umskaliert wird über die größere Komponente von `w` (Bereich
[2^-20, 2^20], kein Quadrat, kein Unterlauf). Die Prüfung läuft nach jedem Schritt **vor** dem
Flucht-, Rebasing- und BLA-Test.

**Genauigkeit** (320×180, alle Pixel; stabil in μ-Lesart / schlimmster Ring / K5-Lesart stabil bei 1e-8 · 1e-4 · 1e-2 px):

| Ort | `f32r+bla` vorher | `f32r+bla` nachher | `dfexp+bla` (2^-36) vorher | `dfexp+bla` (2^-36) nachher |
|---|---|---|---|---|
| 1e30 | – | 0,52 % / 1,7 % / 10,9 · 0 · 0 % | – | 0,014 % / 0,06 % / 0 · 0 · 0 |
| 1e97 | **30,6 % / 97,6 %** / 40,8 · 19,8 · 4,5 % | 0,64 % / 1,1 % / 13,2 · 0 · 0 % | **18,3 % / 97,3 %** / 17,5 · 11,1 · 2,9 % | 0,026 % / 0,08 % / 0 · 0 · 0 |
| 2e333 | **12,1 % / 51,0 %** / 30,6 · 4,5 · 0,3 % | 0,92 % / 1,2 % / 23,3 · 0,002 · 0 % | 3,3 % / 12,6 % / 2,8 · 1,2 · 0,01 % | 0,014 % / 0,06 % / 0 · 0 · 0 |
| 4e755 | **9,0 % / 63,9 %** / 33,1 · 2,3 · 0,05 % | 0,95 % / 1,3 % / 28,5 · 0 · 0 % | 2,6 % / 13,5 % / 2,2 · 0,6 · 0 % | 0,010 % / 0,03 % / 0 · 0 · 0 |
| 1e1135 | **10,3 % / 78,4 %** / 32,9 · 2,9 · 0,1 % | 0,83 % / 1,1 % / 27,2 · 0 · 0 % | 2,8 % / 15,1 % / 2,4 · 0,7 · 0,01 % | 0,009 % / 0,03 % / 0 · 0 · 0 |

- **`fexp+bla`:** nach der Korrektur wie `f32r+bla` (0,61–0,96 %). Die f32-Mantisse ist die Grenze.
  - Schon `δc` ist nur auf 2^-24·|δc| ≈ 1e-5 px genau.
  - In chaotischen „Staub“-Gebieten verstärkt die Dynamik die Rundung bis zu Hunderten Iterationen.
  - Beispiel 1e30, Pixel (115, 0): GPU 14.781, CPU 14.494. Die CPU selbst schwankt dort bei 1e-5 px um ±100, bei 1e-2 px um ±120.
  - ε = 2^-32 statt 2^-24 ändert nichts (2e333: 0,95 %).
- **`dfexp+bla` je ε** (stabil, μ-Lesart, 1e30 / 1e97 / 2e333 / 4e755 / 1e1135; K5-Lesart bei 1e-8 px überall 0, außer wo angegeben):

  | ε | 1e30 | 1e97 | 2e333 | 4e755 | 1e1135 |
  |---|---:|---:|---:|---:|---:|
  | 2^-40 | 0,002 % | 0,003 % | 0,007 % | 0,003 % | 0,005 % |
  | 2^-36 | 0,014 % | 0,026 % | 0,014 % | 0,010 % | 0,009 % |
  | 2^-32 | **0,061 %** (K5: 0,08 %) | 0,033 % | 0,028 % | 0,031 % | 0,024 % |
  | 2^-28 | – | – | 0,047 % (K5: 0,007 %) | – | 0,043 % |
  | 2^-24 | – | – | **0,13 %** (K5: 1,2 %) | – | **0,10 %** |

- **Abnahme** (≤ 0,05 % stabile Fehler, Chaos-Test bei 1e-8 px, keine Ringe): nur double-float-Typen. Gewählt: **`dfexp+bla` mit ε = 2^-36** ([ADR 004](../entscheidungen/004-bla-stufe-dfexp.md)).

**Zeit** (1920×1080, nicht progressiv, Ziel 33 ms, warm, Median aus 3, `t_k5::k5_bench`):

| Ort | `f32r+bla` vorher / nachher | `fexp+bla` | `dfexp+bla` 2^-40 vorher / nachher | 2^-36 | 2^-32 | 2^-28 |
|---|---:|---:|---:|---:|---:|---:|
| 1e97 | 175 / 191 ms | 280 ms | 533 / 578 ms | **500 ms** | 445 ms | 379 ms |
| 2e333 | 204 / 226 ms | 318 ms | 646 / 657 ms | **570 ms** | 510 ms | 439 ms |
| 1e1135 | 281 / 301 ms | 369 ms | 947 / 934 ms | **765 ms** | 652 ms | 539 ms |

- Die Korrektur kostet `f32r+bla` 7–11 %: Die falschen Sprünge hatten Iterationen übersprungen.
- Tiefere Tabellen (ab Ebene 1 oder 2 statt 3) sind langsamer. Bei 1e1135 und Ebene 1 waren es 503 statt 301 ms (`f32r+bla`) bzw. 1.243 statt 765 ms (`dfexp+bla`).

**In der Anwendung** (`fractalzoom --script`, Export 720p ohne Supersampling, gegen CPU-Export mit 4 Threads):

| | 1e97: Kanal > 8 / > 32 | 2e333: Kanal > 8 / > 32 | Bild fertig 1e97 / 2e333 |
|---|---:|---:|---:|
| vorher (`f32r+bla`, QA) | – | **95,5 % / 75,7 %** | |
| `dfexp+bla` (Leiter) | 0,25 % / 0,044 % | 0,025 % / 0,002 % | 1,47 s (Start, mit Referenz) / 0,52 s |
| `f32r+bla` (`FZ_NUMTYPE`) | 2,7 % / 0,52 % | 0,56 % / 0,063 % | 0,91 s / 0,34 s |
| CPU, 4 Threads | | | 3,7 s / 25,5 s |

Die Differenzkarten zeigen keine Ringe mehr, nur verstreute Einzelpixel im äußeren „Staub“. Die
Bildschirmfotos von GPU und CPU sind bei 1e97 und 2e333 optisch gleich.

**Diagnose:** `FZ_NUMTYPE=f32|f32r|fexp|dfexp|f32r+bla|fexp+bla|dfexp+bla` erzwingt den Zahlentyp
des Deep-Wegs auf der Leiter, auch in der Anwendung samt passender Tabelle
(`fz_gpu::forced_number_type`).

## 4. Fortsetzbare Dispatches und Regler

**Bitgleichheit:** Bild in vielen kleinen Submits (Budget 3–7, progressiv) gegen einen einzigen
Dispatch (Budget = max_iter, nicht progressiv), 128×72:

| Fall | Submits | Pixel verschieden |
|---|---:|---:|
| Mandelbrot 1e30 f32 / f32r / dfexp / f32r+bla | 1.512 / 1.469 / 1.542 / 1.035 | 0 |
| Burning Ship 1e30 f32 / f32r / dfexp | 1.717 | 0 |
| Phoenix (Zusatzregister), Lyapunov (Vorlauf), Newton z⁸ | 669 / 703 / 57 | 0 |

**Submit-Zeiten** (Mandelbrot 1e30, 1280×720, max_iter 20.000, progressiv):

| Typ | Ziel | Submits | längster Submit | GPU gesamt | Wand |
|---|---:|---:|---:|---:|---:|
| f32r | 16 ms | 20 | 11,0 ms | 80 ms | 82 ms |
| f32r+bla | 16 ms | 28 | 13,0 ms | 50 ms | 52 ms |
| dfexp | 16 ms | 33 | 11,0 ms | 156 ms | 158 ms |
| f32r | 33 ms | 15 | 24,6 ms | 87 ms | 88 ms |
| DX12: f32r / f32r+bla / dfexp | 16 ms | 32 / 30 / 45 | 10,7 / 13,9 / 11,2 ms | 90 / 71 / 207 ms | |

- **Warum 65 % der Zielzeit:** Die Arbeit pro Schleifendurchlauf schwankt bei gleichem Budget bis zum
  Doppelten (gemessen: 12 → 24 ms, als alle Pixel gleichzeitig das Ende einer entkommenen Referenz
  erreichten). Mit 90 % wie im Prototyp lag der längste Submit bei 24 ms (Ziel 16). Der Regler zielt
  jetzt auf 65 % und wächst um höchstens ×1,5 (×2 unter einem Drittel, ×4 unter einem Achtel des
  Ziels). Die Gesamtzeit ändert sich dadurch kaum.
- **Phasenwechsel:** Beim Übergang von der Vorschau (1/16) zum Rest steigt die Zahl der aktiven Pixel
  um das 15-Fache. Das Startbudget jeder Phase kommt deshalb neu aus dem gemessenen Durchsatz
  (konservativ ¼ der Zielzeit) bzw. der Prototyp-Regel (≤ 200 Schritte, ≤ 819.200 Pixel-Schritte).
- **Durchsatz-Gedächtnis je Referenz (2026-12-04):** Ein neuer Auftrag übernahm früher den Durchsatz
  des letzten Auftrags mit demselben Kernel, auch von einem anderen Ort. Bei 1e1135 ist ein
  Schleifendurchlauf bis 7× teurer als bei 2e333; die Engine maß einen ersten Submit von 27 ms bei
  16 ms Ziel und startete deshalb jeden Auftrag mit 2 ms Zielzeit. Jetzt gilt das Gedächtnis je
  (Kernel, Referenz) (`RateKey`, Kennung der `DeepReference`; Standard-Weg 0). Mit neuer Referenz
  startet der Auftrag mit der Prototyp-Regel, mit derselben Referenz (Bedienen, Weiterzoomen) mit dem
  gemessenen Durchsatz. Test `t_k5::k5_budget_per_reference` (1280×720, Ziel 16 ms, 2e333 → 1e1135 →
  1e1135): erster Submit am neuen Ort 0,2 ms (Budget 14 statt 356–523 aus dem alten Ort), längster
  Submit 15,5 ms (`dfexp+bla`) bzw. 15,9 ms (`f32r+bla`); der zweite Auftrag mit derselben Referenz
  startet mit Budget 221–222. Die 2-ms-Umgehung in der Engine (`GpuUnit::slice`) ist entfernt.
- **Z = 0 schnell:** Nach dem Rebasing ist `Z_0 = 0`. Der schnelle f32r-Schritt ist dort exakt, solange
  `ep` nicht zu klein ist; früher lief er in floatexp. Das spart 10–20 % bei Referenzen, die vor dem
  Pixel enden (f32r+bla 62 → 50 ms).

## 5. Übersetzungszeiten (K10)

Kalt (mit eindeutigem Wert im Code, sonst greift der Treiber-Cache; Kommentare entfernt naga):

| Kernel | WGSL | Vulkan | DX12 (FXC) |
|---|---:|---:|---:|
| deep/mandelbrot/f32 | 15 KB | 33 ms | 76 ms |
| deep/mandelbrot/f32r | 25 KB | 69 ms | 381 ms |
| deep/mandelbrot/f32r+bla | 25 KB | 89 ms | 586 ms |
| deep/mandelbrot/dfexp | 26 KB | 101 ms | 777 ms |
| deep/mandelbrot/dfexp+bla | 26 KB | 123 ms | 1.362 ms |
| deep/multibrot5/f32r+bla+de | 29 KB | 135 ms | 1.088 ms |
| deep/burning_ship3/f32r | 27 KB | 106 ms | 593 ms |
| deep/burning_ship3/dfexp | 27 KB | 164 ms | 1.895 ms |
| std/mandelbrot, newton8, magnet2, lyapunov, collatz | 17–18 KB | 25–33 ms | 60–108 ms |

Alle 172 Kernel: Vulkan 5 s kalt (Median 118 ms, max. 260 ms), mit Treiber-Cache 2 s; **DX12 78 s
(Median 101 ms, max. 3,6 s)**. Folgerung: Pipelines werden bei Bedarf gebaut und gecacht; die
Engine sollte die wahrscheinlich gebrauchten Kernel (Formel × Leiterstufen) nach dem Start im
Hintergrund mit `GpuRenderer::precompile` übersetzen, unter DX12 unbedingt.

## 6. DX12 (FXC): gefundene Compilerfehler

1. FXC fusioniert `fma` nicht (bekannt aus K2): Selbsttest wählt das Dekker-Produkt.
2. **Interner Compilerfehler** „Invalid Bytecode: Negate modifier not allowed for operand #5“ in allen
   umskalierten Kerneln. Ursache (eingegrenzt durch Weglassen einzelner Funktionen): das
   Vertauschen zweier Werte per `select`-Paar in der floatexp-Addition wird zu `swapc`, und
   `rf_sub = rf_add(a, −b)` reicht eine Negation hinein; dazu `abs()` auf Ganzzahlen (naga erzeugt
   `asint(-asuint(x))`). Umgehung: Addition ohne Vertauschen (beide Summanden auf den größeren
   Exponenten skalieren), keine Ganzzahl-`abs`, `2^-k` als `127 − k` in den Exponentbits.
3. wgpu meldet solche Fehler als *interne* Fehler. Der Kern fängt jetzt Validierungs- **und** interne
   Fehler ab; vorher hätte die Anwendung unter DX12 beim ersten Deep-Bild abgebrochen.

Danach laufen alle Tests unter DX12 wie unter Vulkan (Abschnitte 3–4).

## 7. AMD-Kompatibilität (Radeon iGPU des Ryzen 7 5700G)

Kurze Prüfung am Ende mit kleinen Bildern (64×36 bis 160×90, Ziel 8 ms, weil die iGPU den Desktop
treibt): dasselbe Testprogramm mit `FZ_TEST_GPU=AMD` (und `FZ_TEST_BACKEND=dx12`). Die Messung der
Submit-Zeiten bei 1280×720 läuft dort nicht.

| Prüfung | Vulkan | DX12 (FXC) |
|---|---|---|
| Treiber | 26.5.2 | 31.0.21925.1001 |
| Selbsttest | fma fusioniert (65.536/65.536); two_sum auch ungeschützt exakt → fma | fma 0/65.536, Dekker 65.536/65.536 → Dekker |
| Übersetzung aller 172 Kernel | 10,0 s (Median 22 ms, max. 304 ms) | nicht einzeln (FXC wie bei NVIDIA, Abschnitt 5) |
| Standard-Kreuztest (69 Fälle), DE | bestanden | bestanden |
| Deep 1e10 (15 Formeln × 6 Typen), Deep flach mit Präzisions-Chaos-Test | bestanden | bestanden |
| Färbung, Supersampling, Vorschau-Füllung | bestanden | bestanden |
| Fortsetzbar = in einem Stück | bitgleich | bitgleich |
| längster Submit (206 Bilder) | **4,55 ms** | **5,05 ms** |
| Fehler, Geräteverlust | keine | keine |
| Laufzeit des Testprogramms | 49 s | 95 s (FXC übersetzt bei Bedarf) |

## 8. Offene Punkte

1. `f32r` ohne BLA ist langsamer als im Prototyp (34 statt 54 Mrd. It/s): eine Variante mit
   gemeinsamem Exponenten für die holomorphen Formeln und vorberechnetem f32-Wert der Referenz
   würde den Abstand vermutlich schließen.
2. Lange DX12-Übersetzungszeiten (bis 3,6 s): Vorübersetzen im Hintergrund; DXC statt FXC prüfen.
3. Innenerkennung auf der GPU fehlt noch (Innenpixel rechnen bis `max_iter`).
4. Zoom 10¹⁰⁰⁰ nicht gemessen (Ziel M2: 1080p < 1 s); hochgerechnet aus 2e333 rund 0,25–0,3 s.
5. Testorte der Betragsformeln liegen bei 1e10/1e30 in sehr chaotischen Gebieten; bessere Orte
   (Mini-Schiffe) würden den Tief-Test schärfer machen. Der flache Test deckt die Formeln ab.
6. **Tempo der BLA-Stufe (ADR 004):** `dfexp+bla` braucht 2,4–2,6× so lange wie `f32r+bla`.
   1080p bei 1e97 dauert 0,50 s; das M2-Ziel von 0,3 s ist damit verfehlt. Möglich wären eine
   Zwei-Stufen-Rechnung beim Bedienen (erst `f32r+bla`, dann `dfexp+bla`), ein Schalter „schnell“ in
   der Oberfläche oder ein schnellerer dfexp-Schritt (ohne `δz²`-Glied, solange `2^ep` unterläuft).
7. Die Stufen `f32`/`f32r` ohne BLA (unter 5.000 Iterationen pro Pixel) haben dieselbe f32-Mantisse
   wie `f32r+bla`. An den K5-Orten kommen sie nicht vor; an tiefen Orten mit wenigen Iterationen
   ist ihre Genauigkeit gegen die CPU nicht gemessen.
