# V2-Leistungsmessungen: P5 Welle 2 (Innenerkennung, Betrags-BLA, Strom, Stripe)

- **Stand:** 2026-12-06
- **Gerät:** RTX 3060 (Vulkan), Ryzen 7 5700G (8 Kerne, 16 Threads), Windows 10. Kompatibilität einmal auf der AMD-iGPU des 5700G (§7).
- **Messweg:** öffentliche Schnittstelle der Engine (`set_view` → `Phase::Done`), 1280×720, **kalt** (ohne gespeicherte Referenz und Schätzung, Kernel vorher übersetzt). Testdatei `crates/fz-engine/tests/p5_measure.rs` (nur gezielt, `--ignored`):

  ```
  cargo test --release -p fz-engine --test p5_measure -- --ignored --nocapture --test-threads 1 <interior_scenes|bla_scenes|stream_scenes|stripe_scenes|minibrot_search_scenes>
  ```

  Szenenwahl mit `FZ_SCENES=<Schlüssel,…>`; Vergleich ohne BLA mit `FZ_NUMTYPE=dfexp` bzw. `f32r`, ohne Strom mit `FZ_STREAM=0`.
- **Fremdlast:** Während der Messungen liefen Builds und Tests anderer Agenten; Einzelwerte schwanken um ±20 % (Referenzzeiten mehr). Die Verhältnisse wurden in mehreren Läufen bestätigt.
- **Neue Szenen im Leistungstest** (`fractalzoom --bench`, `fz-engine/src/bench.rs`): `m4e334i` (im Minibrot m2e333, 2·10⁷), `m2e335z` (innen, Kern außerhalb des Bilds: Zyklus-Schleife, 2·10⁷), `m6e339r` (Kardioidenrand des Minibrots, lange Referenz 2·10⁷), `m2e407s` („Staubinsel“, lange Referenz), `bs3e76` (Burning Ship „schwerster Zoom 2013“, 2,1·10⁶), `bs6e197` (Burning Ship „Der Vulkan“, 10⁵); dazu die Minibrot-Suche an „Staubinsel“ und „Orions Gürtel“ (P5-1, §6).

## 1. Innenerkennung (Aus gegen Automatisch)

GPU-Zeit = Summe der Submits; „Pixel“ = Zeit von der fertigen Referenz bis zum fertigen Bild.

| Szene | Zahlentyp | Aus: GPU / Pixel / Gesamt | Automatisch: GPU / Pixel / Gesamt | erkannt |
|---|---|---:|---:|---:|
| Mandelbrot Gesamtansicht (`m-flach`) | f32 | 2 / 4 / 4 ms | 2 / 4 / 4 ms | 9,0 % |
| Mandelbrot 1e12 (`s1e12`) | f32 | 25 / 34 / 36 ms | 25 / 34 / 36 ms | aus (Kern winzig) |
| Mandelbrot 1e97 (`m1e97`) | Double-Float + Sprünge | 257 / 269 / 303 ms | 280 / 292 / 326 ms | 0,5 % |
| Mandelbrot 2e333 (`m2e333`) | Double-Float + Sprünge | 286 / 298 / 390 ms | 313 / 325 / 408 ms | 0,3 % |
| **Mandelbrot 4e334 im Minibrot** (`m4e334i`, 2·10⁷) | Double-Float + Sprünge | 293 / 304 / 387 ms | **104 / 114 / 196 ms** | 92,8 % |
| **Mandelbrot 2e335 innen, Kern außerhalb** (`m2e335z`, 2·10⁷) | Double-Float + Sprünge | 385 / 2.122 / 2.263 ms | **145** / 1.884 / 2.029 ms | 100 % |
| Mandelbrot 6e339 Kardioidenrand (`m6e339r`, 2·10⁷) | Double-Float + Sprünge | 911 ms GPU, gesamt 11,6 s | 870 ms GPU, gesamt 13,9 s | 0,0 % |
| Burning Ship 1e20 (`bs1e20`) | f32 | 3 / 21 / 21 ms | 3 / 21 / 21 ms | aus |

- **Minibrot im Bild:** GPU-Zeit 2,8× kürzer, gesamt 2,0×. Das Entwurfsziel „Pixelzeit ≥ 5× kürzer“ wird **nicht** erreicht: Die BLA überspringt Innenpixel im Minibrot ohnehin in ganzen Perioden (2·10⁷ Iterationen kosten ohne Erkennung nur ≈ 0,3 µs je Pixel).
- **Kardioidenrand** (`m6e339r`, Pixel 10⁻⁶ innerhalb des Rands): `|D|` zieht dort je Iteration nur um ≈ 10⁻⁶ zusammen und erreicht 2⁻¹⁰ in 2·10⁷ Iterationen nicht – keine Erkennung, aber auch keine Kosten (Gesamtzeit = Referenzzeit, schwankt mit der Fremdlast).
- **Außenansichten mit wenig Innenfläche** (`m1e97`, `m2e333`, 0,3–0,5 %): +8–9 % GPU-Zeit. Kalt (ohne vorige Ansicht) schaltet die Automatik hier wegen `max_iter ≥ 50.000` ein; beim Navigieren entscheidet seitdem die vorige Ansicht (ein ab 2 % nicht entkommener Pixel, [innenerkennung.md](../herleitung/innenerkennung.md) §4), dann kostet es nichts.

**Zyklus-Schleife der Referenz** (`m2e335z`): Orbit 4.074.634 statt 20.000.001 Werte (1,9–2,7 s statt geschätzt ≈ 10–13 s wie `m6e339r`); Test `cycle_loop_gpu_matches_full_reference` (m1e97-Minibrot, 2·10⁶): 407.300 statt 2.000.001 Werte, 0,2 s statt 0,8–1,3 s, alle Pixel gleich (CPU und GPU, RTX 3060 und AMD-iGPU).

## 2. BLA für Betragsformeln

| Szene | ohne BLA, `dfexp` | ohne BLA, `f32r` | **mit BLA (Leiter: `dfexp+bla`)** | Gewinn |
|---|---:|---:|---:|---:|
| Burning Ship 2,9e76, 2,1·10⁶ (`bs3e76`) | 31,8 s (GPU 31,0 s, 3.332 Submits) | 18,1 s | **1,20 s** (GPU 0,65 s, 127 Submits) | 15–26× |
| Burning Ship 6e197 „Der Vulkan“, 10⁵ (`bs6e197`) | 7,93 s | 4,38 s | **0,13 s** (GPU 61 ms) | 34–62× |

- Längster Submit in allen Läufen ≤ 11,4 ms.
- Genauigkeit: [bla.md §5](../herleitung/bla.md) (0 echte Fehler gegen Hochpräzision an 1e30/1e100/1e300 und an den P6-Orten Vulkan, Tauchgang, Keule, Schwerster Zoom 2013, Koordinatenpunkte, Zirkuszelt; GPU `dfexp+bla` ändert kein stabiles Pixel, das die GPU ohne BLA richtig hat).

## 3. GPU parallel zum Referenzorbit (Strom)

„Erste Pixel“ = erstes fertiges Pixel der Hauptrechnung. Mit Strom meldet der Auftrag die Vorschau schon nach drei Auswertungen ohne neue Pixel als fertig (Regel gegen hängende Vorschau, [strom.md](../herleitung/strom.md) §2); der Wert „Vorschau“ ist dort kein Zeitpunkt fertiger Pixel.

| Szene | Referenz | nacheinander: gesamt / erste Pixel | **Strom: gesamt / erste Pixel** | Gewinn gesamt |
|---|---:|---:|---:|---:|
| `m2e335z` (Zyklus-Schleife, 4,07·10⁶ Werte) | 2,7 s | 3,32 / 3,14 s | **2,87 / 2,81 s** | −14 % |
| `m6e339r` (2·10⁷ Werte) | 13,0–13,7 s | 15,37 / 14,92 s | **14,42 / 14,04 s** | −6 % (Referenz + 0,76 s statt + 2,4 s) |
| `m2e407s` „Staubinsel“ (5,29·10⁶ Werte, Kern) | 3,8 s | 5,04 / 4,47 s | **4,54 / 4,21 s** | −10 % |
| „Orions Gürtel“ 1e394 (7,79·10⁶ Werte, Kern) | 4,9–5,7 s | 14,91 / 6,50 s | **10,01 / 5,28 s** | −33 % |

- **Bitgleich** mit der Rechnung nacheinander (Test `stream_matches_sequential_bitwise`: dfexp+bla, f32r+bla, f32r; mit und ohne Innenerkennung und Schleife).
- **Gesamtzeit ≤ Referenz + 10 %** (Entwurfsziel) erreicht: `m6e339r` +5,6 %, `m2e335z` +7,8 %.
- **Erste Pixel nach ≤ 1 s** (Entwurfsziel) an diesen Orten **nicht** erreicht: Bei allen vier laufen die Pixel über das Ende der Referenz hinaus (Kern-Referenz bzw. Pixel bis `max_iter`), fertig wird ein Pixel erst mit dem letzten Orbitwert. Der Strom spart hier Tabelle, Upload und den ersten Teil der Pixelrechnung.
- Längster Submit mit Strom 10,6 ms (vor der Reglerkorrektur 79 ms, [strom.md](../herleitung/strom.md) §2); Oberfläche bleibt bedienbar (Ansicht wechselt während des Stroms normal, Test `engine.rs`).

## 4. Stripe-Färbung (Kosten des Zusatzkanals)

| Szene | Zahlentyp | GPU ohne / mit Stripe | gesamt ohne / mit |
|---|---|---:|---:|
| Gesamtansicht | f32 | 2 / 3 ms | 4 / 7 ms |
| Mandelbrot 1e12 | f32 | 26 / 60 ms | 37 / 75 ms |
| Mandelbrot 1e97 | Double-Float + Sprünge | 291 / 352 ms (+21 %) | 353 / 416 ms |
| Mandelbrot 2e333 | Double-Float + Sprünge | 325 / 392 ms (+21 %) | 442 / 522 ms |
| Burning Ship 1e20 | f32 | 3 / 6 ms | 22 / 25 ms |
| Burning Ship 6e197 | Double-Float + Sprünge | 63 / 68 ms (+8 %) | 130 / 136 ms |

Färbungsänderungen (Gewicht, Mischung, Farbdichte, Phase) rechnen nicht neu; Streifenzahl und Mittelung rechnen neu. Genauigkeit: [stripe.md](../herleitung/stripe.md) §4.

## 5. Threads (P5-2-Anschluss)

- `fz_num::warm_up_threads` läuft 1,5 s nach dem Start im Hintergrund (Kalibrierung der Threadzahl für 16 … 520 Limbs); `FZ_ORBIT_WARMUP=0` schaltet ab.
- Solange ein Orbit läuft, rechnet die Engine CPU-Pixel in einem Pool mit „logische Prozessoren − Orbit-Budget“ Threads; die Statuszeile zeigt die Threads des Orbits im Tooltip („Referenzorbit: n Threads“).

## 6. Minibrot-Suche (P5-1) im Leistungstest

| Ort | Periode | Zeit bis zum Fund |
|---|---:|---:|
| „Staubinsel“ 2e407 | 5.293.337 | 11,3 s (P5-1: 11,8–13,0 s) |
| „Orions Gürtel“ 1e394 | 7.789.078 | 18,9 s (P5-1: 15,4–20 s) |

## 7. AMD-iGPU (Kompatibilität, einmal)

`FZ_TEST_GPU=AMD cargo test --release -p fz-gpu --test gpu t_interior`: alle fünf Tests bestanden (Innenerkennung GPU = CPU, Zyklus-Schleife, Betrags-BLA, Strom bitgleich, Stripe). Auf der iGPU schaltet die Engine den Strom ab (Bänder statt Dauerauftrag).
