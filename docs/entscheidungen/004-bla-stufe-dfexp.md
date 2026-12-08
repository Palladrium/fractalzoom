# ADR 004: BLA-Stufe der GPU-Leiter: `dfexp+bla` (ε = 2^-36) statt `f32r+bla`

- **Status:** angenommen 2026-12-04 (Entscheidung im autonomen Bauauftrag des Nutzers: Genauigkeit vor Tempo; die schnelle Stufe `f32r+bla` bleibt als wählbarer „Schnellmodus“ in den Einstellungen)
- **Datum:** 2026-12-04
- **Ersetzt:** Stufe 3 der Leiter aus [ADR 002](002-gpu-zahlentypen-und-dispatch.md) („f32-Mantisse mit BLA, ε = 2^-24“). Stufen 1, 2 und Q bleiben.
- **Messung:** [gpu-kern.md, Abschnitt 3.6](../messungen/gpu-kern.md#36-tiefe-regression-gegen-die-cpu-k5-orte)

## Kontext

Die QA verglich GPU- und CPU-Bilder der Anwendung an den K5-Orten. Ab etwa 5.000 Iterationen pro Pixel rechnet die GPU mit der BLA-Stufe der Leiter, bisher `f32r+bla`. Bei 1e97 wichen die Ringbreiten leicht ab. Bei 2e333 zeigte die GPU zusätzliche scharfe Ringe und gepunktete Bänder, die auf der CPU fehlen. Beim Export bei 2e333 wichen 95 % der Pixel um mehr als 8 Stufen je Kanal ab.

Ursache war ein Fehler im Kern, der jetzt behoben ist (gpu-kern.md 3.6). Der schnelle Schritt bei `Z = 0` nach dem Rebasing am Periodenende liefert `w' = w²·2^ep`, also ein kleines `w`. Dessen Norm `|w|²` lief in f32 auf 0 unter. Damit unterblieb das Umskalieren, und der BLA-Test las `|δz|² = 0`, sodass jeder Sprung als gültig galt. Betroffen waren ganze Ringe gleicher Iterationszahl, in `f32r+bla` und `dfexp+bla`, nicht aber im Prototyp-Typ `fexp+bla`, der den schnellen Schritt nicht nutzt.

Danach blieb die Frage, ob die f32-Mantisse die Abnahme des Leads erfüllt. Die Abnahme verlangt höchstens 0,05 % stabile Fehler gegen die CPU (fz-core, ε = 2^-40) an 1e97, 2e333, 4e755 und 1e1135 und keine Ringstrukturen. Als Chaos-Test dient eine Verschiebung um 1e-8 Pixel.

## Optionen

1. **`f32r+bla` behalten (nach der Korrektur).**
   - Vorteil: 2,5× so schnell wie `dfexp+bla`, Bilder optisch gleich.
   - Nachteil: 0,5–1 % der Pixel haben Fehler, die keine Verschiebung um 1e-2 Pixel erklärt. Nach K5-Lesart sind bei 1e-8 Pixel 11–28 % stabil. Die f32-Mantisse speichert schon `δc` nur auf etwa 1e-5 Pixel genau. Kleineres ε (2^-32) ändert daran nichts.
2. **`fexp+bla`.** Genauso ungenau wie `f32r+bla` (f32-Mantisse) und 1,2–1,5× langsamer.
3. **`dfexp+bla` mit ε = 2^-40** (Tabelle wie die CPU).
   - Vorteil: 0,002–0,007 % stabile Fehler.
   - Nachteil: 2,9–3,1× so langsam wie `f32r+bla`.
4. **`dfexp+bla` mit ε = 2^-36.**
   - Vorteil: 0,009–0,026 % stabile Fehler, nach K5-Lesart 0 bei 1e-8 Pixel, an allen fünf Orten (dazu 1e30).
   - Nachteil: 2,4–2,6× so langsam wie `f32r+bla`, aber 15–18 % schneller als ε = 2^-40.
5. **`dfexp+bla` mit ε = 2^-32 oder 2^-28.** Noch schneller, verfehlt aber bei 1e30 die Abnahme (2^-32: 0,061 %) bzw. liegt an der Grenze (2^-28: bis 0,047 %).
6. **Je Tiefe umschalten.** Bringt nichts, denn `f32r+bla` verfehlt die Abnahme schon bei 1e30.

## Entscheidung

Die BLA-Stufe der Leiter (`fz_gpu::BLA_TIER`) ist **`dfexp+bla` mit einer BLA-Tabelle für ε = 2^-36** (`NumType::DfexpBla.bla_epsilon_log2()`), ab etwa 5.000 Iterationen pro Pixel, in jeder Tiefe.

## Begründung

Gemessen auf der RTX 3060 (Vulkan), 320×180, alle Pixel, gegen die CPU. „stabil“ heißt: Fehler bei Verschiebung um 1e-2 Pixel nicht erklärt (μ-Lesart). Die K5-Lesart zählt Pixel mit anderem n, deren CPU-n sich bei 1e-8 Pixel nicht ändert.

| Ort | `f32r+bla` stabil / K5 @1e-8 | `dfexp+bla` ε = 2^-36 stabil / K5 @1e-8 | ε = 2^-40 stabil |
|---|---:|---:|---:|
| 1e30 | 0,52 % / 10,9 % | 0,014 % / 0 | 0,002 % |
| 1e97 | 0,64 % / 13,2 % | 0,026 % / 0 | 0,003 % |
| 2e333 | 0,92 % / 23,3 % | 0,014 % / 0 | 0,007 % |
| 4e755 | 0,95 % / 28,5 % | 0,010 % / 0 | 0,003 % |
| 1e1135 | 0,83 % / 27,2 % | 0,009 % / 0 | 0,005 % |

GPU-Zeit bei 1920×1080, warm:

| Ort | `f32r+bla` | `dfexp+bla` 2^-36 | `dfexp+bla` 2^-40 |
|---|---:|---:|---:|
| 1e97 | 191 ms | 500 ms | 578 ms |
| 2e333 | 226 ms | 570 ms | 657 ms |
| 1e1135 | 301 ms | 765 ms | 934 ms |

- Nur ein Typ mit double-float-Mantisse erfüllt die Abnahme. ε = 2^-36 ist dabei der schnellste Wert mit Abstand zur Grenze.
- Die Bilder der Anwendung (Export 720p) weichen danach in 0,25 % (1e97) bzw. 0,025 % (2e333) der Pixel um mehr als 8 Stufen ab. Mit `f32r+bla` sind es 2,7 % bzw. 0,56 %, vor der Korrektur 95 % (2e333).

## Folgen

- **Tiefe Bilder brauchen auf der GPU etwa 2,5× so lange:**
  - 1080p bei 1e97 rund 0,5 s statt 0,19 s;
  - bei 1e1135 rund 0,77 s statt 0,3 s.

  **Die M2-Abnahme „1080p bei 1e97 < 0,3 s“ (`fractalzoom --bench`) wird damit verfehlt**, die Grenze von 1 s bei 1e1135 gehalten. Die Vorschau (1/16 der Pixel) bleibt schnell.
- **Wer Tempo vor Genauigkeit stellt,** bekommt `f32r+bla` mit `FZ_NUMTYPE=f32r+bla` zurück (Diagnose, ganzer Prozess). Ein Umschalter in der Oberfläche oder eine Zwei-Stufen-Rechnung (erst `f32r+bla`, dann `dfexp+bla`) wäre ein eigener Schritt für Engine und App.
- **Speicher:** Der Pixelzustand wächst von 32 auf 40 Byte pro Pixel. Die Engine baut für die GPU eine zweite Tabelle (ε = 2^-36) neben der CPU-Tabelle (2^-40).
- **DX12 (FXC):** `dfexp+bla` übersetzt in 1,4 s statt 0,6 s. Die Engine übersetzt die Leiterstufen ohnehin im Hintergrund vor.
- **Beobachten:**
  - Leistung auf der AMD-iGPU;
  - ob ε = 2^-36 an Orten außerhalb der Seahorse-Kette trägt (Regressionstest `t_k5::k5_gpu_matches_cpu`);
  - ob die Stufen `f32`/`f32r` ohne BLA, die bei unter 5.000 Iterationen pro Pixel gelten, dieselbe Abnahme brauchen (dort ist die f32-Mantisse unverändert).
