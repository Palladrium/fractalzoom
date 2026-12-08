# K5: Perturbation + Rebasing + BLA auf der CPU

- **Stand:** 2026-12-03
- **Frage:** Trägt E5 ([ADR 001](../entscheidungen/001-grundarchitektur.md)), also „Perturbation + Rebasing + BLA (ab einer Tiefe)“? Wie groß wird die BLA-Tabelle, wie lange dauert ihr Aufbau, wie viel bringt sie, und welches ε braucht welcher Zahlentyp?
- **Prototyp:** [prototypes/k5-bla](../../prototypes/k5-bla/README.md) (Rust 1.99, edition 2024, dashu-float für die Referenz, rayon). Clean Room: Die Formeln stammen aus den Recherche-Notizen zu den veröffentlichten Algorithmen (nicht veröffentlicht; Primärquellen in [herleitung/bla.md](../herleitung/bla.md) und [herleitung/perturbation-rebasing.md](../herleitung/perturbation-rebasing.md)) und aus dem [Python-Beispiel](../../examples/python-perturbation/README.md). Code anderer Renderer wurde nicht gelesen.
- **Final gemessen (2026-12-03, 23:41–23:45)** auf ruhigem System mit `bench --threads 8`. Laut Nutzer laufen CPU-Jobs mit höchstens 8 Threads. Rohwerte: [bench_final.md](../../prototypes/k5-bla/output/bench_final.md). Die Kopfzeile dort sagt noch „vorläufig“, weil sie fest im Programm steht.
  - „Ergebnis in Kürze“ beruht auf dem finalen Lauf.
  - Die Detailtabellen in Abschnitt 3 stammen aus dem vorläufigen Lauf unter Last. Die Zeiten dort sind etwas höher als im finalen Lauf, zum Beispiel 3,4 s statt 2,7 s bei 1e1135 (gemischter Pfad).
  - Die Zählgrößen (Einträge, Schritte, Abweichungen) sind in beiden Läufen gleich.

## Ergebnis in Kürze

1. **E5 trägt.** Perturbation + Rebasing + BLA ist an fünf Orten von 1e12 bis 2e333 gegen direkte Hochpräzision validiert, für f64 und floatexp:
   - Von 1e28 bis 2e333 gibt es **0 echte Fehler** in allen Varianten, für ε von 2^-24 bis 2^-53.
   - Die einzige Ausnahme im ganzen Versuch ist **ein** Pixel bei 1e12 mit ε = 2^-24, um eine Iteration daneben.
   - Bis 1e1135 ist es gegen die Rechnung ohne BLA geprüft: kein einziges „stabil abweichendes“ Pixel. Den Glitch-Fall des Python-Beispiels reproduziert der Prototyp genau: 342 echte Fehler ohne Rebasing, 0 mit Rebasing.
2. **Speedup (800×450, ε = 2^-40):**

   | Zoom | 1e12 | 1e16 | 1e20 | 1e24 | 1e30 | 4e40 | 1e97 | 2e333 | 4e755 | 1e1135 |
   |---|---|---|---|---|---|---|---|---|---|---|
   | Speedup | 1,0× | 1,2×* | 2,0×* | 2,4×* | 5× | 10× | 47× | 382× | 1.688× | 3.216× |

   - \* Diese Werte stammen aus dem vorläufigen Lauf. Der finale `bench` misst nur die übrigen sieben Orte.
   - Ab 2e333 gilt die Zeile für reinen floatexp. Der gemischte Pfad erreicht dort **1.033×, 3.473× und 6.439×**. Er rechnet die Perturbationsschritte mit großem |z| in f64, die Ergebnisse sind bitgleich.
   - Das ganze 800×450-Bild bei 1e1135 (13,8 Mio. Iterationen pro Pixel) dauert mit 8 Threads **2,7 s**. Im vorläufigen Lauf waren es 3,4 s. Ohne BLA wären es geschätzt 4,9 Stunden.
   - Zum Vergleich: Die GPU mit BLA ([K2/K3](k2k3-gpu.md)) braucht für dasselbe Bild 88 ms.
3. **Die Faustregel:** Speedup ≈ Iterationen pro Pixel / 3.000. Mit BLA bleiben pro Pixel fast unabhängig von der Tiefe rund 2.200–2.500 Perturbationsschritte und 190–350 Sprünge übrig. 79 % dieser Schritte liegen im **Auslauf nach dem letzten Sprung**, wenn das Pixel die Referenz verlassen hat und entkommt. Das ist die Untergrenze dieser BLA-Variante. Gegen sie helfen SIMD und GPU, keine bessere Tabelle.
4. **Tabelle: klein, schnell gebaut, Speicher wächst mit der Periode.**
   - Einträge ≈ Länge des Referenzorbits, mit Periodenstopp also ≈ Periode p.
   - 40 Byte pro Eintrag in f64, 80 Byte in floatexp.
   - p = 1,3 Mio. bei 1e1135 ergibt **104 MB** in **32 ms** Aufbauzeit (8 Threads).
   - Untere Ebenen weglassen hilft fast umsonst: ab Ebene 3 gespeichert sind es **26 MB bei gleicher Zeit** (5,34 s gegen 5,40 s im finalen Lauf).
5. **ε:** 2^-40 als fester Wert für f64 und floatexp. 2^-24 ist der Kandidat für f32-Mantissen (K7). Kleinere ε als 2^-40 kosten bis 1,5× Zeit und bringen nur weniger Rundungsrauschen. 2^-24 ist 2× schneller und erzeugt keine Glitches, aber 9–10 % Pixel mit verrauschter Iterationszahl.
6. **Periodenstopp per Ball-Test:** Referenzorbit und Tabelle schrumpfen auf eine Periode (40–50× weniger Speicher bei 4e40 und 1e97). Die Renderzeit bleibt gleich, die Ergebnisse auch. Mit Rebasing ist das exakt.
7. **Engpass bei extremer Tiefe ist der Referenzorbit.** Für 1,3 Mio. Iterationen bei 3.834 Bit braucht dashu 8,6 s (vorläufig 10,9 s), das Bild selbst nur 2,7 s. Das spricht für K1 (eigener Bignum) und dafür, den Orbit nur über eine Periode zu rechnen. Nach den finalen K1-Werten (1,0 µs pro Iteration bei 3,4 kBit, 3 Threads) wären es mit dem Eigenbau grob 1,5 bis 2 s.

## 1. Methode

### 1.1 Implementierung

- **Zahlentypen** für die Pixelabweichung, generisch über ein Trait `Real`:
  - `f64`
  - `FloatExp`: f64-Mantisse in [1, 2) plus i64-Exponent, nach jeder Operation über die Exponentbits normalisiert.

  Die Wahl folgt der Tiefe: f64, solange der Pixelabstand über 1e-290 liegt (wie in `render.py`), sonst FloatExp.
- **Referenzorbit** `Z_{n+1} = Z_n² + C` in `log2(zoom) + 64` Bit (dashu `FBig`, binär, HalfEven), gespeichert im Pixeltyp. Er endet bei Flucht (|Z| > 1000), bei maxiter oder beim **Ball-Periodentest** `|Z_n| < r·|dZ_n/dc|` (r = halbe Bilddiagonale; dZ/dc läuft billig in FloatExp mit). Dann wird nur eine Periode gespeichert. Mit Rebasing ist jedes Orbitende exakt: Das Pixel behält `X = Z_m + z` und folgt ab `Z_0 = 0` weiter.
- **Pixelschleife** wie in `render.py`:
  1. Größter gültiger BLA-Sprung, sonst ein Perturbationsschritt `z ← (2Z_m + z)·z + c`.
  2. Danach Fluchttest.
  3. Danach Rebasing, wenn `|Z_m + z| < |z|` oder m das Orbitende erreicht.
- **BLA** nach den Formeln der Notizen:
  - Einzelschritt: `A = 2Z_m`, `B = 1`, `R = max{0, ε|A| − |c|/|A|}`.
  - Verschmelzen: `A = A_y·A_x`, `B = A_y·B_x + B_y`, `R = max{0, min{R_x, (R_y − |B_x||c|)/|A_x|}}`. Dabei ist |c| die halbe Bilddiagonale.
  - Binärbaum: Ebene k springt 2^k Iterationen, Starts bei `m = 1 + j·2^k`. Jede Ebene wird parallel aus der darunter gebaut.
  - Ebene 0 wird nicht gespeichert, weil ein linearer Einzelschritt so viel kostet wie ein exakter Perturbationsschritt.
  - Suche: von der untersten Ebene aufwärts, bis zum ersten ungültigen Radius. Das reicht, weil `R_k ≤ R_{k−1}` durch das min beim Verschmelzen garantiert ist.
- **Testorte:** alle im Seahorse Valley. Sechs Minibrot-Bilder von 1e30 bis 1e1135, dazu der Glitch-Ort des Python-Beispiels (1e28) und ein flacher Ort (1e12).
  - Die tiefen Koordinaten erzeugt eine Kette mit den Funktionen aus `find_minibrot.py` (Ball-Periode, Newton, Größe `1/(b·l²)`). Jeder Schritt startet im Abstand `|size|^0.75` neben dem letzten Kern.
  - Die Perioden verdoppeln sich pro Schritt: 5060 → 10162 → 20353 → 40736 → 81476 → 162952 → 325925 → 651855 → 1303804.
  - Details und Befehle stehen im [README des Prototyps](../../prototypes/k5-bla/README.md#testorte).

### 1.2 Validierung

Der Ansatz ist der von `validate.py`:

1. Ein Raster von 48×32 Pixeln über denselben Bildausschnitt.
2. Jedes Pixel wird **direkt** in dashu mit `bits + 64` Bit iteriert, mit `c = C + dc` exakt. Das ist die Wahrheit.
3. Verglichen wird die ganzzahlige Fluchtiteration n (−1 = innen).

Erweitert gegenüber `validate.py` ist der **Chaos-Test**. Für jedes Pixel, das in irgendeiner Variante abweicht, wird die Wahrheit an `c ± s` Pixeln neu gerechnet, für s = 1e-12, 1e-10, 1e-8, 1e-6 und 1e-4. Daraus folgt, wie empfindlich das Pixel ist:

| Klasse | Bedingung | Bedeutung |
|---|---|---|
| **chaotisch ≤ 1e-8 px** | n ändert sich schon bei einer Verschiebung um höchstens 1e-8 Pixel | Rauschen auf Rundungsniveau |
| **chaotisch 1e-6…1e-4 px** | n ändert sich erst bei 1e-6 bis 1e-4 Pixel | grobes Subpixel-Rauschen, Antialiasing mittelt es weg |
| **echter Fehler** | n bleibt auch bei ±1e-4 Pixel stabil, die Variante liefert trotzdem etwas anderes | Glitch oder BLA-Fehler |

Varianten: f64 und FloatExp, jeweils ohne BLA und mit BLA für ε = 2^-24, 2^-32, 2^-40, 2^-48 und 2^-53. Dazu kommen:
- der Glitch-Fall „ohne Rebasing“ mit einer Referenz ohne Periodenstopp, wie `render.py`;
- BLA mit dem Radius `R = ε|A|` ohne c-Term.

### 1.3 Messung (`cargo run --release -- bench`)

- Bild 800×450, Fluchtradius 1000.
- Standard ist ε = 2^-40 für beide Typen. Die ε-Reihe steht in [3.4](#34-ε-reihe).
- „Mit BLA“ rechnet immer das ganze Bild.
- „Ohne BLA“ rechnet bis 4e40 das ganze Bild. Tiefer wäre das zu teuer: 2e333 bräuchte ohne BLA rund 40 Minuten. Dort wird nur jedes k-te Pixel gerechnet (k prim, gleichmäßig verteilt). Die Zeit wird über die gemessenen Pixel-Iterationen pro Sekunde auf die Iterationssumme des ganzen Bilds hochgerechnet.
- „Pixel mit anderem n“ und „mittl. |Δμ| bei gleichem n“ vergleichen BLA mit der Rechnung ohne BLA auf denselben Pixeln. μ ist die geglättete Iterationszahl.

## 2. Validierung gegen direkte Hochpräzision

Rohausgaben: `prototypes/k5-bla/output/validate_*.md`. Zelle = **Abweichungen / davon grob chaotisch (1e-6…1e-4 px) / echte Fehler**. Die übrigen Abweichungen sind fein chaotisch (≤ 1e-8 px).

| Variante | 1e12, Seahorse (1.536 Px) | 1e28, neben p3038 (1.536 Px) | 4e40, p5060 (1.536 Px) | 1e97, p20353 (1.536 Px) | 2e333, p162952 (384 Px, nur floatexp) |
|---|---:|---:|---:|---:|---:|
| Wahre Iterationen (min–max, innen) | 1.919–3.505, 0 | 15.196–39.739, 41 | 27.239–121.444, 19 | 132.406–732.681, 15 | 1.337.282–2.193.660, 4 |
| ohne BLA, **ohne Rebasing**, Referenz ohne Periodenstopp | 2 / 0 / 0 | 600 / 218 / **342** (max Δn 18.389) | 14 / 0 / 0 | 16 / 0 / 0 | 6 / 0 / 0 |
| ohne BLA, Referenz ohne Periodenstopp | 2 / 0 / 0 | 3 / 0 / 0 | 10 / 0 / 0 | 13 / 0 / 0 | 6 / 0 / 0 |
| ohne BLA (mit Periodenstopp) | 2 / 0 / 0 | 2 / 0 / 0 | 10 / 0 / 0 | 13 / 0 / 0 | 6 / 0 / 0 |
| BLA ε = 2^-24 | 111 / 77 / **1** (Δn = 1) | 144 / 69 / **0** | 157 / 57 / **0** | 145 / 27 / **0** | 31 / 3 / **0** |
| BLA ε = 2^-32 | 30 / 0 / 0 | 49 / 0 / 0 | 49 / 0 / 0 | 46 / 0 / 0 | 7 / 0 / 0 |
| BLA ε = 2^-40 | 2 / 0 / 0 (keine Sprünge) | 19 / 0 / 0 | 18 / 0 / 0 | 16 / 0 / 0 | 4 / 0 / 0 |
| BLA ε = 2^-48 | 2 / 0 / 0 (keine Sprünge) | 6 / 0 / 0 | 10 / 0 / 0 | 13 / 0 / 0 | 4 / 0 / 0 |
| BLA ε = 2^-53 | 2 / 0 / 0 (keine Sprünge) | 3 / 0 / 0 | 11 / 0 / 0 | 13 / 0 / 0 | 4 / 0 / 0 |
| BLA ε = 2^-24 bzw. 2^-53 mit R = ε·\|A\| (ohne c-Term) | wie mit c-Term | wie mit c-Term | wie mit c-Term | wie mit c-Term | wie mit c-Term |
| floatexp gemischt (Abschnitt 3.6), ε = 2^-24 / 2^-40 | – | wie floatexp | wie floatexp | – | – |

Die Zeilen gelten für f64 und floatexp gleichermaßen: Beide liefern an jedem Ort bis 1e97 dieselben Zahlen. Bei 2e333 gibt es nur floatexp.

Laufzeit der Validierung mit 8 Threads: 2 s (1e12), 38 s (1e28), 26 s (4e40), 117 s (1e97), 580 s (2e333 mit 24×16, davon 308 s direkte Rechnung bei 1.235 Bit).

**Befund:**

1. **Mit Rebasing gibt es von 1e28 bis 2e333 keine einzige echte Abweichung**, in keiner Variante. Das gilt für f64 und floatexp und für jedes ε von 2^-24 bis 2^-53. Die **einzige** echte Abweichung im ganzen Versuch: ein Pixel bei 1e12 mit ε = 2^-24, um genau eine Iteration daneben. Vermutlich ist das ein Grenzfall am Fluchtradius (nicht untersucht). Die geglättete Iterationszahl μ ist über solche Grenzen stetig, im Bild wäre das unsichtbar.
2. **f64 und floatexp liefern pixelgenau dieselben Iterationszahlen**, in allen Varianten bis 1e97. Der floatexp-Pfad ist damit gegen f64 geprüft und bei 2e333, wo f64 nicht mehr reicht, gegen dashu.
3. **Den Glitch-Fall reproduziert der Prototyp exakt.** Ohne Rebasing und mit einer Referenz, die wie in `render.py` bis zur Flucht läuft, gibt es bei 1e28 **342 echte Fehler**, dieselbe Zahl wie `validate.py`. Liegt die Referenz im Minibrot-Kern (4e40 bis 2e333), entstehen auch ohne Rebasing keine Glitches. Bei 1e28 liegt sie absichtlich daneben.
4. **ε bestimmt nur die Menge des Subpixel-Rauschens:**
   - ε = 2^-40 bis 2^-53: so viele Abweichungen wie ganz ohne BLA, alle auf Rundungsniveau.
   - ε = 2^-32: etwa 3× so viele, weiter alle ≤ 1e-8 px.
   - ε = 2^-24: 9–10 % der Pixel weichen ab, ein Teil davon „grob“ (die wahre Iterationszahl springt erst bei 1e-6…1e-4 Pixel). Das sind keine Glitches und im Bild nicht als Fleck zu sehen, siehe `output/m4e40_eps-24.png` gegen `m4e40.png`.
5. **Der c-Term im Radius (`− |c|/|A|`) ändert an keinem Testort etwas**, auch nicht bei 1e12. Er greift nur, wo `|2Z_m|² ≲ |c|/ε` gilt, also bei Z ≈ 0. Diese Stelle ist bei uns immer das Orbitende, und dafür gibt es keinen Eintrag. Er bleibt trotzdem drin, weil er nichts kostet und bei Orten mit flachen Einbrüchen von |Z| schützen kann. Dass bei 1e12 ab ε = 2^-40 kein Sprung zustande kommt, liegt am Einzelschritt-Radius `ε|2Z|`: Dort ist schon |z| ≈ 1e-12 zu groß dafür.

## 3. Messungen (vorläufig, 8 Threads)

Rohausgabe: `prototypes/k5-bla/output/bench.md`. Laufzeit des ganzen `bench`: 269 s.

### 3.1 Orte und Referenzorbit

| Szene | Zoom | Ort | maxiter | Pixeltyp | Präzision | Referenz-Iterationen | Zeit Referenz (dashu, seriell) | Orbit-Speicher |
|---|---|---|---:|---|---:|---:|---:|---:|
| s1e12 | 1e12 | Seahorse Valley | 5.000 | f64 | 103 Bit | 998 (Periode im Bild) | 1 ms | < 0,1 MB |
| m1e30 | 1e30 | Minibrot p3087 | 100.000 | f64 | 163 Bit | 3.087 | 9 ms | < 0,1 MB |
| m4e40 | 4e40 | Minibrot p5060 | 200.000 | f64 | 198 Bit | 5.060 | 13 ms | 0,1 MB |
| m1e97 | 1e97 | Minibrot p20353 | 1.000.000 | f64 | 386 Bit | 20.353 | 47 ms | 0,3 MB |
| m2e333 | 2e333 | Minibrot p162952 | 5.000.000 | floatexp | 1.171 Bit | 162.952 | 0,49 s | 5,2 MB |
| m4e755 | 4e755 | Minibrot p651855 | 20.000.000 | floatexp | 2.574 Bit | 651.855 | 3,83 s | 20,9 MB |
| m1e1135 | 1e1135 | Minibrot p1303804 | 50.000.000 | floatexp | 3.834 Bit | 1.303.804 | 10,90 s | 41,7 MB |

Der Ball-Periodentest stoppt jeden Orbit genau bei der Newton-Periode des Minibrots. Bei 1e12 findet er einen Kern der Periode 998 im Bild.

### 3.2 BLA-Tabelle (ε = 2^-40)

| Szene | Typ | Ebenen | Einträge | Speicher | Byte/Eintrag | Aufbau (parallel) |
|---|---|---:|---:|---:|---:|---:|
| m1e30 | f64 | 11 | 3.081 | 0,1 MB | 40 | 1 ms |
| m4e40 | f64 | 12 | 5.052 | 0,2 MB | 40 | < 1 ms |
| m1e97 | f64 | 14 | 20.346 | 0,8 MB | 40 | 1 ms |
| m2e333 | floatexp | 17 | 162.941 | 13,0 MB | 80 | 5–13 ms |
| m4e755 | floatexp | 19 | 651.843 | 52,1 MB | 80 | 22–28 ms |
| m1e1135 | floatexp | 20 | 1.303.789 | 104,3 MB | 80 | 39–51 ms |

- **Einträge ≈ Orbitlänge.** Die Ebenen 1, 2, 3 … halbieren sich jeweils, Ebene 0 wird nicht gespeichert.
- **Aufbau rund 30–40 ns pro Eintrag** mit 8 Threads. Das ist gegen Referenz und Bild vernachlässigbar.
- **Hochgerechnet:** Periode 10 Mio. ergibt rund 800 MB in floatexp, mit `min_level = 3` rund 200 MB.

### 3.3 Rendern 800×450

| Szene | Iterationen/Pixel | mit BLA | ohne BLA | Messung ohne BLA | Speedup | Pixel-Iter/s mit / ohne BLA |
|---|---:|---:|---:|---|---:|---:|
| s1e12 | 2.049 | 0,65 s | 0,53 s | ganzes Bild | **0,8×** | 1,1 / 1,4 Mrd. |
| m1e30 bei 1e16 \* | 3.154 | 0,55 s | 0,64 s | ganzes Bild | **1,2×** | 2,1 / 1,8 Mrd. |
| m1e30 bei 1e20 \* | 4.183 | 0,48 s | 0,98 s | ganzes Bild | **2,0×** | 3,1 / 1,5 Mrd. |
| m1e30 bei 1e24 \* | 6.250 | 0,57 s | 1,38 s | ganzes Bild | **2,4×** | 4,0 / 1,6 Mrd. |
| m1e30 | 14.887 | 0,87 s | 3,85 s | ganzes Bild | **4,4×** | 6,1 / 1,4 Mrd. |
| m4e40 | 32.650 | 1,01 s | 8,44 s | ganzes Bild | **8×** | 11,6 / 1,4 Mrd. |
| m1e97 | 152.562 | 0,93 s | 39,0 s | jedes 3. Pixel | **42×** | 59 / 1,4 Mrd. |
| m2e333 | 1.448.708 | 6,81 s | 2.488 s | jedes 97. Pixel | **365×** | 77 / 0,21 Mrd. |
| m4e755 | 6.666.595 | 7,21 s | 11.714 s | jedes 401. Pixel | **1.625×** | 333 / 0,20 Mrd. |
| m1e1135 | 13.816.707 | 7,86 s | 23.145 s | jedes 1009. Pixel | **2.944×** | 633 / 0,21 Mrd. |

\* Gleicher Ort wie m1e30 mit kleinerem Zoom, gemessen mit `render --scene m1e30 --zoom …`. Pixel-Iterationen pro Sekunde zählen die logischen Iterationen, also inklusive der übersprungenen.

**Schritte pro Pixel mit BLA:**

| Szene | BLA-Sprünge | Ø Sprunglänge | Perturbationsschritte | davon nach dem letzten Sprung | Rebases | innen |
|---|---:|---:|---:|---:|---:|---:|
| s1e12 | 0 | – | 2.049 | 100 % | 7,1 | 0 % |
| m1e30 | 190 | 66 | 2.311 | 81 % | 10,9 | 0,1 % |
| m4e40 | 236 | 127 | 2.541 | 79 % | 12,6 | 1,1 % |
| m1e97 | 236 | 637 | 2.261 | 79 % | 13,8 | 0,8 % |
| m2e333 | 285 | 5.071 | 2.252 | 79 % | 15,5 | 0,6 % |
| m4e755 | 327 | 20.375 | 2.211 | 79 % | 16,8 | 0,8 % |
| m1e1135 | 354 | 39.030 | 2.241 | 79 % | 17,4 | 0,5 % |

Was die Tabelle zeigt:

- **Feste Restarbeit pro Pixel.** Mit BLA bleiben, fast unabhängig von Tiefe und Periode, **rund 2.200–2.500 Perturbationsschritte** plus 190–350 Sprünge pro Pixel übrig. Der Speedup ist deshalb im Wesentlichen `Iterationen pro Pixel / Restarbeit`.
- **Die Restarbeit ist der Auslauf.** 79–81 % der Perturbationsschritte kommen nach dem letzten BLA-Sprung: Das Pixel hat den Bereich des Minibrots verlassen, folgt der Referenz nicht mehr (|z| ist nicht mehr klein, Rebases bei m = 0) und läuft „flach“ bis zur Flucht. Am selben Seahorse-Ort ist das immer ungefähr gleich lang, ähnlich der Fluchtzeit bei 1e12 (rund 2.000).
- **Kosten eines Sprungs.** Ausgleichsrechnung `Zeit = a·Sprünge + b·Schritte` über die ε-Reihe (f64) und die Ebenen-Reihe (floatexp):
  - f64: Schritt ≈ 6,6 ns, Sprung ≈ 22 ns pro Thread.
  - floatexp: Schritt ≈ 47 ns, Sprung ≈ 129 ns.
  - Ein Sprung kostet also 2,8–3,4 Schritte, und die Sprünge machen 24–30 % der Renderzeit aus.

### 3.4 ε-Reihe

Vergleich jeweils mit derselben Rechnung ohne BLA (dieselben Pixel).

| Szene | ε | mit BLA | Speedup | Sprünge / Schritte pro Pixel | Pixel mit anderem n | mittl. \|Δμ\| bei gleichem n |
|---|---|---:|---:|---:|---:|---:|
| m4e40 (f64) | 2^-24 | 0,47 s | **18×** | 185 / 942 | 10,3 % | 1,3e-2 |
| | 2^-32 | 0,71 s | **12×** | 217 / 1.664 | 3,4 % | 4,0e-3 |
| | 2^-40 | 1,00 s | **8×** | 236 / 2.541 | 1,2 % | 1,3e-3 |
| | 2^-48 | 1,32 s | **6×** | 257 / 3.550 | 0,5 % | 5,7e-4 |
| | 2^-53 | 1,55 s | **5×** | 285 / 4.240 | 0,5 % | 5,9e-4 |
| m1e97 (f64) | 2^-24 | 0,46 s | **84×** | 186 / 854 | 9,6 % | 1,2e-2 |
| | 2^-32 | 0,69 s | **57×** | 216 / 1.483 | 3,2 % | 3,7e-3 |
| | 2^-40 | 0,95 s | **41×** | 236 / 2.261 | 1,1 % | 1,2e-3 |
| | 2^-48 | 1,24 s | **31×** | 259 / 3.143 | 0,9 % | 1,1e-3 |
| | 2^-53 | 1,42 s | **27×** | 276 / 3.742 | 0,9 % | 1,1e-3 |
| m2e333 (floatexp) | 2^-24 | 3,01 s | **827×** | 234 / 858 | 8,8 % | 1,3e-2 |
| | 2^-32 | 4,77 s | **521×** | 264 / 1.480 | 3,1 % | 4,0e-3 |
| | 2^-40 | 6,40 s | **389×** | 285 / 2.252 | 1,7 % | 2,0e-3 |
| | 2^-48 | 8,36 s | **298×** | 309 / 3.122 | 1,8 % | 2,2e-3 |
| | 2^-53 | 9,87 s | **252×** | 328 / 3.715 | 1,8 % | 2,2e-3 |

- **ε wirkt fast nur auf den Auslauf.** Ein größeres ε lässt die Sprünge weiter in die Phase hineinreichen, in der das Pixel die Referenz verlässt.
- **Unterhalb von 2^-48 ist Schluss.** Die Abweichung gegen „ohne BLA“ sinkt nicht weiter. Was bleibt, ist das gegenseitige Rundungsrauschen beider Rechnungen.
- **Median von |Δμ| ist in allen Fällen 0.** Mehr als die Hälfte der Pixel hat mit und ohne BLA bitgleiche geglättete Werte.

### 3.5 Untere Tabellenebenen weglassen (1e1135, floatexp, ε = 2^-40)

| unterste gespeicherte Ebene | Einträge | Speicher | mit BLA | Sprünge / Schritte pro Pixel |
|---|---:|---:|---:|---:|
| 1 (Sprünge ab 2) | 1.303.789 | 104,3 MB | 6,75 s | 354 / 2.241 |
| 3 (Sprünge ab 8) | 325.938 | 26,1 MB | 6,67 s | 252 / 2.536 |
| 5 (Sprünge ab 32) | 81.476 | 6,5 MB | 9,13 s | 150 / 3.726 |
| 8 (Sprünge ab 256) | 10.177 | 0,8 MB | 16,09 s | 98 / 7.413 |

Ebene 3 kostet ein Viertel des Speichers bei gleicher Zeit (ein früherer Lauf: +5 %). Ebene 5 kostet ein Sechzehntel bei +35 %.

### 3.6 floatexp: Kosten und gemischter Pfad

**f64 gegen floatexp am selben Ort:**

| Ort | f64 mit BLA | floatexp mit BLA | Faktor | Pixel-Iter/s ohne BLA f64 / floatexp | Faktor |
|---|---:|---:|---:|---:|---:|
| 4e40 | 1,01 s | 6,92 s | 6,9× | 1,39 / 0,18 Mrd. | 7,7× |
| 1e97 | 0,93 s | 6,25 s | 6,7× | 1,41 / 0,19 Mrd. | 7,3× |

**Gemischter Pfad (`render::pixel_mixed`).** Die Spalte „davon mit |z| > 1e-290“ zeigt: **99–100 % der restlichen Perturbationsschritte** in den floatexp-Szenen haben ein |z|, das f64 darstellen kann. Der Auslauf ist eben „flach“. Der gemischte Pfad macht deshalb:

- BLA-Sprünge und Schritte mit |z| ≤ 2^-480 in floatexp;
- alle anderen Perturbationsschritte in f64, mit f64-Kopie des Orbits und c in f64 (bei tiefen Zooms 0, gegen |z| > 1e-144 vernachlässigbar);
- liegt ein f64-Ergebnis unter 2^-480, wird der Schritt in floatexp wiederholt.

| Szene | floatexp mit BLA | gemischt mit BLA | Gewinn | Schritte in f64 | Pixel mit anderem n als floatexp | Speedup gegen ohne BLA |
|---|---:|---:|---:|---:|---:|---:|
| m2e333 | 6,81 s | 2,49 s | **2,7×** | 99 % | **0** (max \|Δμ\| = 0) | **997×** |
| m4e755 | 7,21 s | 3,34 s | **2,2×** | 99 % | **0** | **3.507×** |
| m1e1135 | 7,86 s | 3,44 s | **2,3×** | 99 % | **0** | **6.736×** |

Die Ergebnisse sind bitgleich mit reinem floatexp. Die Validierung bei 1e28 und 4e40 ergibt für den gemischten Pfad dieselben Zahlen wie f64 und floatexp. Was dann noch an floatexp hängt, sind die Sprünge (rund 129 ns statt 22 ns in f64).

### 3.7 Periodenstopp an / aus

| Ort | Referenz-Iterationen | Zeit Referenz | BLA-Speicher | mit BLA | Schritte pro Pixel |
|---|---:|---:|---:|---:|---:|
| 4e40 | 5.060 / 200.000 | 13 ms / 440 ms | 0,2 / 8,0 MB | 1,01 s / 0,98 s | 2.541 / 2.541 |
| 1e97 | 20.353 / 1.000.000 | 47 ms / 2,39 s | 0,8 / 40,0 MB | 0,93 s / 0,99 s | 2.261 / 2.267 |

Ohne Stopp läuft die Referenz im Minibrot bis maxiter. Die Pixel rebasen dann seltener am Orbitende, aber genauso oft bei Z ≈ 0. Zeit und Ergebnis sind praktisch gleich, Speicher und Referenzzeit 40–50× kleiner mit Stopp.

### 3.8 Fehlerprüfung bis 1e1135 ohne Hochpräzision

Die direkte Rechnung in dashu kostet bei 2e333 schon rund 6 s pro Pixel und Thread (1,45 Mio. Iterationen bei 1.235 Bit), bei 1e1135 wären es Minuten. Deshalb vergleicht `bench` BLA mit der Rechnung ohne BLA auf denselben Pixeln. Jedes abweichende Pixel wird ohne BLA an c ± 1e-8 und c ± 1e-4 Pixel nachgerechnet.

| Szene | verglichene Pixel | anderes n | chaotisch ≤ 1e-8 px | nur bei 1e-4 px | stabil (Verdacht) |
|---|---:|---:|---:|---:|---:|
| m1e30 | 360.000 | 4.506 (1,25 %) | 4.504 | 2 | **0** |
| m4e40 | 360.000 | 4.266 (1,19 %) | 4.263 | 3 | **0** |
| m1e97 | 120.000 | 1.313 (1,09 %) | 1.312 | 1 | **0** |
| m2e333 | 3.711 | 64 (1,72 %) | 64 | 0 | **0** |
| m4e755 | 898 | 28 (3,12 %) | 28 | 0 | **0** |
| m1e1135 | 357 | 16 (4,48 %) | 16 | 0 | **0** |

Der Anteil abweichender Pixel steigt mit der Tiefe (1,2 % → 4,5 %). Alle sind aber fein chaotisch. Je mehr Runden ein Pixel durch die Minibrot-Umgebung macht (11 → 17 Rebases), desto empfindlicher wird seine Iterationszahl. Das betrifft die Rechnung ohne BLA genauso: Ohne BLA weichen bei 2e333 6 von 384 Pixeln von dashu ab, mit BLA ε = 2^-40 nur 4.

## 4. Bilder

`prototypes/k5-bla/output/<szene>.png` (800×450, mit BLA, ε = 2^-40, Färbung wie `render.py`), dazu `m4e40_eps-24.png` zum Vergleich mit ε = 2^-24. Alle Minibrots erscheinen dort, wo Newton sie vorhersagt. Das 4e40-Bild entspricht dem des Python-Beispiels.

## 5. Folgerungen für E5

1. **E5 bleibt wie beschlossen:** Perturbation + Rebasing + BLA, eine Referenz im Minibrot-Kern, Orbit nur über eine Periode (Ball-Test), keine Glitch-Reparatur. Validierung und Messung zeigen kein Gegenargument.
2. **BLA ab welcher Tiefe?** BLA lohnt, sobald die Iterationen pro Pixel deutlich über der Restarbeit von rund 3.000 Schritten liegen. Am Seahorse-Ort liegt die Gewinnschwelle bei etwa 1e13–1e16: 1e12 0,8×, 1e16 1,2×, 1e20 2×, 1e30 4×. Vorschlag in der einfachsten Form:
   - Tabelle immer bauen (≤ 1 ms bis 1e100).
   - Eine Stichprobe von rund 1 % der Pixel entscheidet: Macht sie keine Sprünge, wird BLA für das Bild abgeschaltet.
   - Ein fester Zoom-Schwellwert (etwa 1e20) ginge auch, ist aber ortsabhängig.
3. **ε pro Zahlentyp:**
   - **f64 und floatexp (f64-Mantisse):** fest **2^-40**. Rauschen wie ohne BLA, 1,5× schneller als 2^-53. Als optionale Schnellstufe taugt 2^-32 (+35–40 % Tempo, weiter nur feines Rauschen).
   - **f32-Mantisse (GPU, f32+exp):** 2^-24. Bei f64-Rundung sind dort 0 echte Fehler ab 1e28 gemessen, aber 9–10 % der Pixel tragen grobes Subpixel-Rauschen, und bei 1e12 gab es einen Fall mit Δn = 1. **K7 muss f32 selbst messen.**
   - ε bleibt ein interner Konstantenwert pro Typ, kein Benutzerparameter.
4. **Speicher bei hohen Perioden:**
   - Rechnung: Einträge ≈ p, also 80 Byte × p in floatexp. Das sind 104 MB bei p = 1,3 Mio. und rund 800 MB bei p = 10 Mio. Dazu kommt der Orbit mit 32 Byte × p.
   - **Ebene 0–2 nicht speichern** (`min_level = 3`): ¼ des Speichers ohne messbaren Zeitverlust. Das sollte der Standard sein.
   - Danach helfen kompaktere Einträge, etwa f32-Mantissen mit gemeinsamem Exponenten (≈ 30–40 Byte) oder eine LA (Abschnitt 6).
   - Für die GPU passen 26–104 MB in den VRAM der RTX 3060, aber nicht in einen Cache. Die Sprünge sind Gather-Zugriffe, ihr Anteil an der Zeit liegt aber nur bei 24–30 %.
5. **floatexp ist bei tiefen Zooms nur für Sprünge und kleine |z| nötig.** Der gemischte Pfad ist 2,2–2,7× schneller und bitgleich. Für die Engine heißt das: Den Auslauf rechnet immer der schnelle Typ (f64 auf der CPU, f32 oder f32+exp auf der GPU). Das gehört in E1/K9 (SIMD-Rückfall) und in die GPU-Planung.
6. **Die eigentliche Arbeit ist der Auslauf.** Rund 2.200–2.500 Schritte pro Pixel, unabhängig von der Tiefe. Er lässt sich nicht überspringen, weil das Pixel dort der Referenz nicht mehr folgt. Deshalb zählen danach vor allem SIMD und GPU, nicht eine noch bessere Tabelle. Eine LA brächte höchstens die 24–30 % Sprunganteil (Abschnitt 6).
7. **Referenzorbit:** Bei 1e1135 kostet er mit dashu 10,9 s, also mehr als das ganze Bild. K1 (eigener Bignum) und der Periodenstopp sind deshalb für extreme Tiefen wichtiger als weitere BLA-Optimierung.
8. **Innenerkennung** aus E5 bleibt nötig, auch wenn sie in diesen Testbildern kaum zählt (0,1–1 % innen).


## 6. Ausblick: periodensynchrone LA, eigene Herleitung (nicht implementiert)

Das ist die schriftliche Notiz zum Zusatzziel. Sie ist nur aus unseren BLA-Formeln und den Messungen oben hergeleitet. Code von Imagina oder Ports davon wurde nicht gelesen.

### 6.1 Was die Messung über das Potenzial sagt

- **Sprünge pro Runde.** Ein Pixel läuft in „Runden“: Rebase auf m = 0, ein Perturbationsschritt, dann Sprünge ab m = 1 bis kurz vor das Orbitende. Pro Runde braucht BLA heute rund **19–20 Sprünge** (BLA-Sprünge geteilt durch Rebases, zum Beispiel 354 / 17,4 bei 1e1135). Das ist etwa die Binärzerlegung von p plus die Ausrichtung.
- **Gewinn einer LA.** Eine Tabelle, die eine Runde in 1–3 Schritten überbrückt, spart höchstens diese Sprünge. Ein Sprung kostet etwa 2,8–3,4 Perturbationsschritte: Suche über mehrere Ebenen plus zwei komplexe Multiplikationen (Ausgleichsrechnung in Abschnitt 3.3). Damit machen die Sprünge grob ein Viertel der Zeit aus (24–30 %). **Der Zeitgewinn einer LA liegt hier also bei höchstens etwa 25–30 %.** Den Auslauf (Abschnitt 3.3) trifft eine LA nicht.
- **Speicher.** Hier liegt der große Gewinn: einige Einträge pro Runde statt rund p Einträge, also bei p ≈ 1,3 Mio. wenige KB statt 104 MB.

### 6.2 Tabelle unabhängig von der Bildgröße

Unser Radius hängt über |c| = halbe Bilddiagonale am Bild. Das lässt sich direkt aus der Verschmelzungsregel lösen:

1. Der Einzelschritt hat `R(|c|) = ε|A| − |c|/|A|`, ist also linear und fallend in |c|.
2. Die Verschmelzung `min{R_x, (R_y − |B_x||c|)/|A_x|}` erhält diese Gestalt: Jeder Radius ist ein Minimum solcher Geraden.
3. Eine konservative Zwei-Zahlen-Form ist `R(|c|) ≥ α − β·|c|`.
   - Einzelschritt: `α = ε|2Z_m|`, `β = 1/|2Z_m|`.
   - Verschmelzen: `α = min(α_x, α_y/|A_x|)`, `β = max(β_x, (β_y + |B_x|)/|A_x|)`.
4. Der Test pro Pixel lautet dann `|z| + β·|c| < α`. Er ist für jede Bildgröße gültig.

Damit dient eine Tabelle allen Zoomstufen mit derselben Referenz: interaktiv, im Video und beim Wechsel der Auflösung. Die Ungleichung folgt aus `min_i(α_i − β_i x) ≥ min_i α_i − max_i β_i·x`. Wie viel Radius diese Vergröberung kostet, ist ungeprüft und wäre die erste Messung.

### 6.3 Schrittgrenzen an den Einbrüchen von |Z|

- **Wo der Radius einbricht.** Ein Schritt über den Index j hat höchstens den Radius `ε|2Z_j|/|A_{s→j}|`. Der Radius bricht also genau dort ein, wo |Z_j| klein wird.
- **Welche Einbrüche es gibt.** Bei einer Referenz im Minibrot-Kern mit Periodenstopp ist der stärkste Einbruch das Orbitende j = p, und dort wird ohnehin gerebased. Dazu kommen die „Teilperioden“: Indizes, an denen |Z_j| ein neues laufendes Minimum erreicht (Atom-Domänen-Idee aus Abschnitt 9 der Notizen). In unserer Kette sind das vermutlich die Perioden der Vorgänger-Minibrots (3038, 5060, 10162, …). Das ist nicht nachgeprüft.
- **Vorschlag für den Aufbau:**
  1. **Stufe 0:** Von s = 1 aus Einzelschritte anhängen, solange `α_neu ≥ τ·α_bisher` bleibt (τ z. B. 1/16). Beim ersten stärkeren Einbruch schneiden und dort neu beginnen. So entstehen Schritte zwischen den Einbrüchen, lange in ruhigen Abschnitten und kurze um die Teilperioden.
  2. **Stufe k:** Aufeinanderfolgende Schritte der Stufe k−1 mit derselben Regel verschmelzen, bis eine Stufe nur noch wenige Schritte hat. Jeder Schritt merkt sich seinen Nachfolger eine Stufe tiefer.
  3. **Pro Pixel:** An einem Schrittanfang den längsten gültigen Schritt der höchsten Stufe nehmen, sonst eine Stufe tiefer, sonst einen Perturbationsschritt. Den Rebase-Test macht man nur an Schrittenden. Weil die Schritte vor den Einbrüchen enden, liegen die Rebase-Punkte natürlich auf Schrittgrenzen.
  4. **Synchronisation:** Da jedes Pixel eine Runde bei m = 1 beginnt, braucht jede Stufe einen Schritt ab m = 1. Dann überbrückt die höchste Stufe eine Runde in 1–3 Schritten.

### 6.4 Was zu messen wäre, bevor E5 die LA übernimmt

1. Zeit und Speicher gegen die BLA-Werte oben.
2. Fehler mit `validate` (die Werkzeuge stehen bereit).
3. Wie stark die α-β-Vergröberung den Radius verkleinert.
4. Ob τ eine feste Konstante sein kann.

Laut 6.1 ist der Zeitgewinn in unseren Szenen klein. Der Grund für eine LA wären Speicher und die Unabhängigkeit von der Bildgröße, nicht Tempo.

## 7. Offene Punkte

1. ~~**Finaler Zeitlauf**~~ ist erledigt (2026-12-03): seriell auf ruhigem System, mit 8 statt 16 Threads, weil laut Nutzer CPU-Jobs höchstens 8 Threads nutzen.
2. **f32 und f32+exp (K7).** Die ε-Reihe zeigt nur den Approximationsfehler bei f64-Rundung. K2/K3 hat inzwischen auf der GPU gemessen, dass ε = 2^-24 mit f32-Mantisse nur 1–10 echte Fehler pro 360.000 Pixel liefert (siehe [k2k3-gpu.md](k2k3-gpu.md), Abschnitt 4). Eine Validierung gegen direkte Hochpräzision mit `validate` steht noch aus.
3. **FloatExp-Tempo.** Der skalare FloatExp ist 7–8× langsamer als f64. Der gemischte Pfad (Abschnitt 3.6) holt davon das meiste zurück. Was bleibt, sind die Sprünge in FloatExp. Dafür gibt es zwei unerprobte Ideen:
   - ein komplexer Typ mit gemeinsamem Exponenten;
   - BLA-Koeffizienten als f64-Mantisse plus Skalierung.
4. **Auslauf.** Rund 2.200 Perturbationsschritte pro Pixel nach dem letzten Sprung sind die Untergrenze dieser BLA-Variante. Sie hängt vom „äußeren“ Ort ab (hier immer Seahorse Valley) und sollte an anderen Orten gemessen werden, etwa Elephant Valley, Antenne oder Spiralen. Mittel dagegen sind SIMD und GPU, nicht bessere Tabellen.
5. **BLA-Abschaltung bei flachen Zooms.** Bei 1e12 macht BLA keinen einzigen Sprung und kostet trotzdem 25–40 % Zeit für die vergebliche Suche. Nötig ist eine Regel, die automatisch entscheidet, etwa eine Stichprobe von 1 % der Pixel. Ein fester Zoom-Schwellwert wäre ortsabhängig.
6. **Innenerkennung** ist hier nicht gebaut. In den Testbildern sind nur 0,1–1 % der Pixel innen. Ein innen liegendes Pixel kostet mit BLA geschätzt (nicht gemessen) etwa maxiter / p Runden zu je rund 20 Sprüngen, also wenig. Für Bilder mit großen Innenflächen (Minibrot formatfüllend) muss die Innenerkennung aus E5 trotzdem kommen.
7. **Referenzorbit bei extremer Tiefe.** dashu brauchte für 1,3 Mio. Iterationen bei 3.834 Bit 11 s, mehr als das Bild selbst. Das ist Thema von K1 (eigener Bignum) und ein Argument dafür, den Orbit nur über eine Periode zu rechnen.
8. **LA** (Abschnitt 6): nur als Herleitung, nicht gebaut. Das Zusatzziel Burning Ship (2×2-Matrix-BLA mit diffabs) wurde nicht begonnen.
9. **Ausrichtung der Sprünge.** Die Starts bei `1 + j·2^k` erzwingen nach jedem Perturbationsschritt einige kurze Sprünge (Ø Sprunglänge 66–127 bei 1e30–4e40). Eine Tabelle mit Einträgen an jedem m für die oberen Ebenen würde Sprünge sparen, kostet aber Speicher. Ungemessen.
