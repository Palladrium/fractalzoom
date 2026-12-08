# P5-2: Mehr Threads im Referenzorbit

- **Stand:** 2026-12-05
- **Auftrag:** Entwurf [v2-funktionen.md](../entwurf/v2-funktionen.md) §9, Arbeitspaket P5-2 (§13.2); Nutzerwunsch N7 („die ganze Hardware jedes PCs nutzen, 8/16/32 … Kerne“).
- **Code:** [`crates/fz-num/src/par.rs`](../../crates/fz-num/src/par.rs) (neu), [`crates/fz-num/src/orbit.rs`](../../crates/fz-num/src/orbit.rs); Herleitung [bignum.md §3.1](../herleitung/bignum.md).
- **Tests:** `par.rs` (Plan = `Mul::sqr_mag`), [`tests/par_orbit.rs`](../../crates/fz-num/tests/par_orbit.rs), `orbit.rs` (Wechsel der Threadzahl); Messungen [`tests/par_bench.rs`](../../crates/fz-num/tests/par_bench.rs).
- **Rechner:** AMD Ryzen 7 5700G (Zen 3, 8 Kerne/16 Threads, ein CCX), Windows 10, Rust 1.99, Release, BMI2/ADX-Kern.
- **Bedingungen:** Während der Messungen liefen drei weitere Agenten (Builds, Tests). Die CPU-Last schwankte zwischen 5 und 75 %. Deshalb: jede Variante mehrfach, Minimum *und* Median, dazu verschränkte Läufe (A B C … A B C …, Minimum je Variante). Die Streuung ist unten offen angegeben; Faktoren unter ±5 % sind nicht belastbar.

## Ergebnis in Kürze

1. **Bitgleich für jede Threadzahl** (T = 1 … 16 in den Tests, auch bei Wechsel der Threadzahl mitten im Orbit). Ein Plan aus exakten Blättern ersetzt das Quadrat; gerundet wird nur an denselben Stellen wie in `Mul::sqr_mag`.
2. **Gewinn gegen den bisherigen 3-Thread-Orbit** (Ryzen 7 5700G, verschränkt gemessen, bestes von drei Durchgängen bei mäßiger Fremdlast):

   | Präzision | alt 3 Threads (µs/It.) | neu, beste Zahl | Faktor | neu, 6 Threads | neu, 7 Threads (Budget) |
   |---|---:|---:|---:|---:|---:|
   | 1 kBit (F = 16) | 0,317 | 0,306 (T = 3) | 1,04 | 0,80 | 0,71 |
   | 3,4 kBit (1e1000) | 1,033 | 0,972 (T = 6) | 1,06 | 1,06 | 0,99 |
   | 10 kBit (1e3000) | 4,23 | 3,25 (T = 9) | 1,30 | 1,23 | 1,25 |
   | 33 kBit (1e10000) | 27,4 | 17,0 (T = 8) | 1,62 | 1,43 | 1,49 |

   Gegen **einen** Thread: 33 kBit 74 → 17–18,5 µs (4,0–4,4×), 10 kBit 9,3 → 3,3 µs (2,8×).
3. **Darunter kein Rückschritt:** Bei 1 kBit ist der neue 3-Thread-Weg 2–9 % schneller als der alte (verschränkt 0,306–0,311 gegen 0,317–0,335 µs). `Auto` wählt dort 3.
4. **Mehr als 3 Threads lohnen erst ab ≈ 10 kBit** (wie E3 vorhersagte, aber kleiner als im Entwurf geschätzt: dort 1,6–2,5× bei 10 kBit, hier 1,25–1,3×). Grund: seriell bleiben das Zusammensetzen (6 Durchläufe über n Limbs), drei Übergaben je Iteration und das Sammeln über Kerngrenzen (Abschnitt 3.4).
5. **Ohne Orbit keine Last:** Arbeiter parken nach 20 µs; 5 ms, 200 ms und 1 s nach einem Orbit belegt der Prozess **0,000 Kerne**. Während des Orbits belegt er T Kerne (aktives Warten).
6. **Robust bei Fremdlast:** Die Arbeiter übernehmen die Priorität des aufrufenden Threads (Engine-Referenz: normal). Mit 16 Fremd-Threads „unter normal“ (wie ein CPU-Videoauftrag) läuft T = 7 bei 10 kBit mit 5,0–6,1 µs/It. (ruhig 4,9–5,4), der alte 3-Thread-Orbit mit 23–98 µs, ein Team „unter normal“ mit 75–1426 µs. `Auto` passt die Zahl zusätzlich während des Orbits an (fällt bei > 30 % Verlangsamung auf 3).
7. **Oberfläche bleibt flüssig:** Weckverzug eines Threads normaler Priorität (1 ms Schlaf), 99-%-Wert 1,0–1,65 ms in allen Fällen des Endstands, ohne Orbit 1,0–1,4 ms. Der Orbit belegt höchstens Kerne − 1 (hier 7 von 16 logischen Prozessoren).
8. **Hardware-unabhängig:** physische Kerne werden zur Laufzeit gelesen (hier 8), Budget = Kerne − 1 (16-Kerner: 15, 32-Kerner: 31), die Zahl je Präzision kalibriert das Programm beim ersten Gebrauch (2–35 ms je Größenklasse) und passt sie während des Orbits an. Messungen hier nur auf dem 8-Kerner; mehr Kerne sind nicht gemessen.

## 1. Umsetzung

### 1.1 Zerlegung (bitgleich)

- Die drei Quadrate je Iteration (`x²`, `y²`, `(|x|+|y|)²`) werden **zeilenweise** auf `T` Threads verteilt. `T` ist beliebig (nicht nur `3k` wie im Entwurf): Die Zeilen aller drei Quadrate bilden eine Liste mit Gewichten (Teilprodukte + 12 je Zeile), die in `T` gleich schwere, zusammenhängende Stücke zerfällt.
- Ab der Mulders-Schwelle (400 Limbs) ist jedes Quadrat ein Baum; seine Blätter (exakte Summen von Teilprodukten) werden ebenso zeilenweise verteilt. Das volle Quadrat des oberen Blocks zerlegt der Baum per **Karatsuba** in exakte Teilquadrate (sonst wäre das Schulbuch dort ≈ 80 % mehr Arbeit als der einthreadige Toom-3-Weg). Plan mit einem Thread: 0,96–1,13 × `Mul::sqr_mag` (17–522 Limbs, Rauschen), bei 522 Limbs 0,98.
- **Bitgleich** für jede Threadzahl, weil ganzzahlige Summen assoziativ sind und gerundet nur an den Schnitten zwischen den Baumebenen wird, die unverändert bleiben (Herleitung §3.1).
- Der Hauptthread rechnet `(|x|+|y|)²` und bildet `s` selbst; Blätter mit nur einem Beitragenden schließt dieser selbst ab (×2 + Diagonale), nur geteilte Blätter und die Baumknoten sammelt ein Sammler.

### 1.2 Team und Synchronisation

- **Dauerhaftes Team** (Pool, bis zu zwei freie Teams): Arbeiter warten aktiv höchstens 20 µs auf die nächste Epoche, dann `thread::park`. Ohne Orbit belegen sie **keine** Rechenzeit (gemessen: CPU-Zeit des Prozesses steigt zwischen Orbits nicht).
- Ein **Startsignal je Arbeiter** (eigene Cache-Zeile), Fertig-Meldungen in eigenen Zeilen, keine Zeitabfrage in der Warteschleife (Grenzen in `pause`-Runden umgerechnet), kein Zaun beim Veröffentlichen (Dekker-Absicherung in der Warteschleife des Hauptthreads).
- **Besucher überlappt:** Der Hauptthread ruft den Besucher für `Z_n` auf, während die Arbeiter schon `Z_{n+1}` quadrieren (spekulativ; stoppt der Besucher, wird die Epoche verworfen). Die Schnittstelle (`FnMut`, kein `Send`) bleibt unverändert.
- **Priorität:** Die Arbeiter übernehmen die Priorität des aufrufenden Threads (Referenz-Thread der Engine: normal; aus einem Pool „unter normal“: unter normal). Zunächst liefen sie fest „unter normal“ wie der CPU-Pool der Engine; das ließ das Team unter gleich eingestufter Last einbrechen, ohne die Oberfläche messbar zu schonen (3.5). `FZ_ORBIT_PRIO=below` erzwingt „unter normal“.
- Absturz eines Arbeiters (Panik) blockiert nichts: Er meldet „vergiftet“, der Hauptthread wartet alle ab und löst die Panik aus; das Team wird verworfen. Panik im Besucher: die laufende Epoche wird beim Abwickeln abgeschlossen (Test).

### 1.3 Threadzahl

- **Physische Kerne** über `GetLogicalProcessorInformationEx(RelationProcessorCore)` (windows-sys, schon Workspace-Abhängigkeit), sonst logische / 2; dazu die Effizienzklasse (Hybrid-CPUs). Hier: 16 logisch, 8 physisch.
- **Budget** = physische Kerne − 1 (mindestens 3, wenn ≥ 4 logische Prozessoren), abzüglich der Threads gleichzeitig laufender Orbits. Hier: 7. `FZ_ORBIT_MAX_THREADS` setzt es fest, `FZ_ORBIT_THREADS` erzwingt eine Zahl.
- **Kalibrierung beim ersten Gebrauch** je Größenklasse (Viertel-Oktave der Limbzahl): T = 1 … Budget, drei verschränkte Runden à ≈ 1,5 ms. Wahl: 3, wenn 3 höchstens 8 % langsamer ist als die beste Zahl, sonst die kleinste Zahl innerhalb von 4 % der besten. Dauer: 4–35 ms je Klasse. `warm_up_threads(&[…])` kann das beim Programmstart im Hintergrund erledigen.
- **Anpassung während des Orbits** (`Threads::Auto`): zwei Zweige, die kalibrierte Zahl und 3 (ab 64 Limbs auch das volle Budget, wenn die Kalibrierung 3 ergab). Alle 10 ms µs/Iteration messen; wird der große Zweig um > 30 % langsamer als sein bestes Stück (Fremdlast, Überbuchung), sofort auf 3; sonst nach dem ersten, dann nach 16 (großer Zweig) bzw. 8 Stücken (3) den anderen Zweig ein Stück lang probieren und bleiben, wenn er ≥ 5 % schneller ist. Wechsel nur zwischen Epochen, Ergebnis bitgleich (Test).

## 2. Methode

- `cargo test -p fz-num --release --test par_bench -- --ignored --nocapture --test-threads 1 <Test>`
- Orbit: Seepferdchental (`-0.7436438870371507…`, `0.1318259042053297…`), Mandelbrot, kurzes Produkt; Präzision F = 16 / 53 / 157 / 521 Nachkomma-Limbs (1 kBit, 3,4 kBit ≈ 1e1000, 10 kBit ≈ 1e3000, 33 kBit ≈ 1e10000).
- „alt 3T“: `quad_orbit_mt` (Stand vor P5-2: 3 Threads, je Aufruf neu erzeugt, immer aktiv wartend). „neu T“: `quad_orbit_par` mit fester Threadzahl; „Auto“: `quad_orbit` mit `Threads::Auto` (Kalibrierung + Anpassung).
- CPU-Kerne: CPU-Zeit des Prozesses (`GetProcessTimes`) / Wandzeit über alle Wiederholungen.
- Oberfläche: Weckverzug eines Threads normaler Priorität, der 1 ms schläft (Ersatz für den UI-Thread), mit und ohne 16 Fremd-Threads „unter normal“ (Ersatz für einen CPU-rechnenden Videoauftrag).

## 3. Ergebnisse

### 3.1 Verschränkt gemessen (`interleaved`, Minimum aus 15 Runden je Variante)

Drei Durchgänge; Last vor/nach dem Durchgang in Klammern. A, B: Stand mit Abschluss der Blätter beim Beitragenden und verschränkter Kalibrierung; C: Endstand (Priorität vom Aufrufer). µs je Iteration.

| F | Durchgang | alt 3T | neu 3 | 6 | 7 | 8 | 9 |
|---:|---|---:|---:|---:|---:|---:|---:|
| 16 | A (39–74 % → 13–26 %) | 0,325 | 0,310 | 0,397 | 0,465 | 0,448 | 0,434 |
| 16 | B (13–26 % → 48–58 %) | 0,335 | 0,306 | 0,463 | 0,485 | 0,497 | 0,469 |
| 16 | C (25–37 % → 40–48 %) | 0,317 | 0,311 | 0,415 | 0,449 | 0,471 | 0,464 |
| 53 | A | 1,033 | 1,018 | 0,972 | 1,045 | 1,043 | 0,994 |
| 53 | B | 1,035 | 1,069 | 1,032 | 1,078 | 1,306 | (4,26) |
| 53 | C | 1,047 | 1,011 | 1,060 | 1,151 | 1,250 | 1,246 |
| 157 | A | 4,238 | 4,526 | 3,424 | 3,370 | 3,335 | 3,246 |
| 157 | B | 4,295 | 4,481 | 3,546 | 3,492 | 3,855 | 3,590 |
| 157 | C | 4,227 | 4,508 | 3,536 | 3,402 | 3,777 | 3,833 |
| 521 | A | 27,44 | 28,89 | 19,19 | 18,45 | 16,98 | 20,99 |
| 521 | B | 28,09 | 29,75 | 20,15 | 18,57 | 22,33 | 22,41 |
| 521 | C | 28,35 | 29,34 | 19,54 | 20,57 | 20,69 | 22,00 |

- Ein dritter Durchgang unter 45–58 % Last (nicht in der Tabelle) lag 10–50 % höher, bei T = 12 auch einmal 100-fach (Überbuchung, siehe 3.5).
- Neu mit 3 Threads ist bei 10 und 33 kBit 3–6 % langsamer als alt: Jeder Thread bildet bei 33 kBit seine Karatsuba-Hilfszahlen selbst, und das Sammeln der Baumknoten bleibt beim Sammler. `Auto` nimmt dort ohnehin 6–7.
- Aus früheren, ruhigeren Läufen (Entwicklungsstand mit festem Kern je Thread, `SetThreadAffinityMask`): 33 kBit T = 7 18,3 µs (1,55×) in drei Läufen; ohne feste Kerne 18,4–23,3 µs. Feste Kerne sind nicht eingebaut (Abschnitt 6).

### 3.2 Tabelle je Threadzahl (`threads_per_precision`, je 5 Läufe hintereinander, Last 3–12 % beim Start)

µs je Iteration (bestes / Median), Faktor zu alt 3T (bestes), mittlere CPU-Kerne:

| T | 1 kBit | 3,4 kBit | 10 kBit | 33 kBit |
|---|---|---|---|---|
| alt 3T | 0,300 / 0,301 · 1,00 · 3,0 | 0,989 / 1,003 · 1,00 · 3,0 | 4,32 / 4,34 · 1,00 · 3,0 | 27,4 / 27,5 · 1,00 · 2,9 |
| 1 | 0,397 · 0,76 · 1,0 | 1,713 · 0,58 · 1,0 | 9,27 · 0,47 · 1,0 | 74,1 · 0,37 · 1,0 |
| 2 | 0,405 · 0,74 | 1,379 · 0,72 | 6,24 · 0,69 | 43,9 · 0,62 |
| 3 | 0,306 / 0,326 · 0,98 · 3,0 | 1,040 / 1,063 · 0,95 · 2,9 | 4,49 / 4,51 · 0,96 · 3,0 | 29,4 / 30,4 · 0,93 · 3,0 |
| 4 | 0,456 · 0,66 | 1,179 · 0,84 | 4,40 · 0,98 | 25,7 · 1,06 |
| 5 | 0,458 · 0,66 | 1,133 · 0,87 | 3,97 · 1,09 | 23,3 · 1,18 |
| 6 | 0,408 · 0,74 | 1,001 · 0,99 | 3,41 / 3,57 · 1,27 · 6,0 | 21,5 / 27,4 · 1,27 · 6,0 |
| 7 | 0,462 · 0,65 | 1,105 · 0,89 | 3,79 / 3,89 · 1,14 · 7,2 | 28,2 / 29,2 · 0,97 · 7,2 |
| 8 (alle Kerne) | 0,483 · 0,62 | 1,111 · 0,89 | 3,79 · 1,14 | 30,3 · 0,90 |
| 9 (SMT) | 0,453 · 0,66 | 1,114 · 0,89 | 3,86 · 1,12 | 24,9 · 1,10 |
| 12 (SMT) | 0,513 · 0,59 | 1,191 · 0,83 | 3,90 · 1,11 | 20,6 · 1,33 |
| 15 (SMT) | 0,599 · 0,50 | 1,282 · 0,77 | 3,76 · 1,15 | 20,0 / 21,3 · 1,37 · 14,7 |
| Auto | 0,309 (T = 3) · 0,97 · 3,0 | 1,009 (T = 3) · 0,98 · 2,9 | 3,62 (T = 7) · 1,19 · 6,2 | 21,4 (T = 7) · 1,28 · 6,0 |

- Die Einzelwerte für T = 7/8 bei 33 kBit (28–30 µs) sind Ausreißer durch Fremdlast; verschränkt liegen sie bei 17–20,7 µs (3.1).
- **SMT** (mehr Threads als Kerne) bringt bei 33 kBit bis 1,37× (T = 15), ist aber unter Fremdlast am anfälligsten; das Budget bleibt bei Kerne − 1 (`FZ_ORBIT_MAX_THREADS` hebt es an).
- CPU-Kerne = T während des Orbits (aktives Warten). Danach 0 (Abschnitt 3.6).

### 3.3 Kalibrierung und `Auto`

| Größenklasse | gewählt (verschiedene Prozesse) | Dauer |
|---|---|---:|
| 1 kBit | 3 in allen Läufen | 2–4 ms |
| 3,4 kBit | 3, 3, 3; 5 unter 76–100 % Last; vor der Härtung einmal 6 | 15–29 ms |
| 10 kBit | 7, 7, 7, 7, 6, 5, 5, 4; 3 unter 52–74 % Last | 16–22 ms |
| 33 kBit | 7, 7, 7, 6, 6; 3 unter 76–100 % Last | 21–35 ms |

Unter Fremdlast streut die Wahl bei 10 kBit zwischen 3 und 7 (alle innerhalb weniger Prozent, siehe 3.1). Härtung: verschränkte Runden, 3 bleibt, solange die beste Zahl nicht mindestens 8 % schneller ist; Anpassung während des Orbits (Probe des anderen Zweigs nach dem ersten 10-ms-Stück, Rückfall auf 3 bei Verlangsamung > 30 %).

### 3.4 Wohin die Zeit geht (Phasenprofil, `rdtsc`, Entwicklungsstand)

Mit Zeitstempeln je Phase (TSC 3,8 GHz) bei F = 16 und 157:

- **Aufwecken:** alt 170 Takte (je Arbeiter eine eigene Zeile). Erste neue Fassung mit einer gemeinsamen Startzeile: 250–600 Takte, die Zeile wird den Wartenden nacheinander ausgeliefert. Mit Zeitabfragen (`Instant::now`) in der Warteschleife und einem vom Hauptthread beschriebenen Zähler in derselben Zeile wie die Job-Daten: bis 870 Takte. Endstand: 170–440 Takte (eigene Startzeile je Arbeiter, Runden statt Zeitabfragen, Epochenzähler nur beim Hauptthread).
- **Arbeit je Thread:** verschachtelte `Vec`s und `Option`-Abfragen kosteten ≈ 150 Takte je Epoche; flache, vorab aufgelöste Aufgaben je Thread beseitigen das.
- **Speicherverkehr:** In der ersten Fassung rechnete der Hauptthread `s = |x| + |y|`, ein anderer Thread quadrierte es, und der Hauptthread las `s²` zurück: zwei zusätzliche Kernwechsel von n Limbs je Iteration (+0,3 µs bei 10 kBit). Jetzt rechnet der Hauptthread `(|x|+|y|)²` selbst.
- **Sammeln:** Teilpuffer aus fremden Caches kosten ≈ 4–6 Takte je Limb (unter Last gemessen) (Gewicht 2,5 statt 0,5 im Plan). Blätter mit nur einem Beitragenden schließt dieser selbst ab.
- **Seriell** bleibt je Iteration: Zusammensetzen (`combine`, 6 Durchläufe über n Limbs), Gleitkomma-Umwandlung, 2–3 Übergaben (≈ 50–100 ns je Übergabe). Im Profil bei 10 kBit, T = 7: ≈ 1 µs von 3,5 µs außerhalb der parallelen Phase.

### 3.5 Fremdlast und Oberfläche (`ui_latency`, 10 kBit, 6000 Iterationen)

Weckverzug eines Threads normaler Priorität, der 1 ms schläft (Mittel / 99 % / Max in ms), Orbit in µs je Iteration. Endstand (Arbeiter mit der Priorität des Aufrufers = normal), zwei Läufe bei 17–43 % Fremdlast:

| Last | Orbit | µs/It. | Verzug Mittel | 99 % | Max |
|---|---|---:|---:|---:|---:|
| ruhig | keiner | – | 0,61–0,68 | 1,01–1,03 | 1,01–1,04 |
| ruhig | alt 3T | 6,46–6,49 | 0,70–0,73 | 1,02–1,04 | 1,02–1,04 |
| ruhig | neu T = 7 | 4,93–5,38 | 0,62–0,74 | 1,18–1,65 | 1,18–1,65 |
| ruhig | Auto | 5,80–6,63 | 0,67–0,73 | 1,02–1,28 | 1,02–1,28 |
| 16 Threads „unter normal“ | keiner | – | 0,32–0,33 | 1,00–1,01 | 1,01–1,25 |
| 16 Threads „unter normal“ | alt 3T | 40,1–97,8 | 0,32–0,38 | 1,01–1,02 | 1,03–1,06 |
| 16 Threads „unter normal“ | neu T = 7 | 5,04–6,12 | 0,15–0,51 | 1,02–1,03 | 1,02–1,03 |
| 16 Threads „unter normal“ | Auto | 5,90–7,34 | 0,35–0,51 | 1,00–1,02 | 1,00–1,02 |

Zum Vergleich mit Arbeitern „unter normal“ (`FZ_ORBIT_PRIO=below`, wie zunächst gebaut): unter Fremdlast T = 7 75–1426 µs/It., Auto 22–671 µs/It.; der Weckverzug war gleich gut. **Folgerung:** Die Priorität „unter normal“ schützt die Oberfläche hier nicht messbar besser (der Orbit lässt ohnehin Kerne frei), bricht aber den Orbit unter gleich eingestufter Last ein. Deshalb erben die Arbeiter die Priorität des Aufrufers.

### 3.6 Ruhe nach dem Orbit (`idle_after_orbit`)

Nach einem Orbit mit 7 Threads: CPU-Zeit des Prozesses in 5 ms, 200 ms und 1 s Pause jeweils **0,000 Kerne** (Arbeiter parken nach 20 µs).

### 3.7 Besucher parallel zur nächsten Epoche (`visitor_overlap`)

Mit einem Besucher wie in der Engine (Ablage, komplexe floatexp-Ableitung, Normtest), Last 3–14 %: 1 kBit alt 3T 0,454 µs, neu 3 Threads 0,353 µs (1,29×); 3,4 kBit 1,35 / 1,39; 10 kBit 4,93 / 5,91 (Auto 4,99); 33 kBit 38,8 / 37,4 (Auto 31,4). Zwei Wiederholungen unter 76–100 % Last waren unbrauchbar. Der Gewinn bei 1 kBit passt zur Erwartung (Besucher ≈ 50–80 ns außerhalb des kritischen Pfads), ist aber nur einmal sauber gemessen.

## 4. Abnahme (Entwurf §9.5)

| Punkt | Ziel | Ergebnis |
|---|---|---|
| 1 | Orbit bitgleich für T = 1, 3, 6, 9 an 10 Orten | **erfüllt**, dazu T = 2, 4, 5, 7, alle 10 Regeln, beide Produktarten, Mulders-Bäume, Stopps, Wechsel mitten im Orbit (`tests/par_orbit.rs`, `par.rs`, `orbit.rs`) |
| 2a | 10 kBit, 6 Threads ≥ 1,5× gegen 3 Threads | **nicht erfüllt:** 1,20–1,27× (beste Zahl 1,30×) |
| 2b | 33 kBit, 6 Threads ≥ 1,6× | **nicht erfüllt:** 1,39–1,45× mit 6; 1,38–1,51× mit 7; 1,62× mit 8 (in einem Durchgang); früher ruhig 1,55× mit 7 |
| 3 | unter 1,5 kBit kein Rückschritt (±3 %) | **erfüllt:** 1 kBit Auto = 3 Threads, 0,97–1,09× des alten Wegs (Rauschen ±5 %) |
| 4 | Besucher-Thread ≥ 8 % bei 1 kBit (1 Thread) | **anders gelöst:** kein eigener Besucher-Thread mit Ringpuffer (Vertragsänderung in `hp.rs`/`reference.rs`, Welle 2); der Besucher läuft parallel zur nächsten Epoche, bei 1 kBit mit Engine-Besucher 1,29× (eine saubere Messung) |

Die Entwurfsschätzung (Abschnitt 9.2) unterschätzte die seriellen Teile (Zusammensetzen, Übergaben) und den Speicherverkehr zwischen den Kernen. Ein Ansatz für mehr steht in Abschnitt 6.

## 5. Anschluss in der Engine (später, nicht in diesem Paket)

`fz-engine/src/refs.rs` und `fz-core/src/hp.rs` gehören gerade P4-B; dieses Paket ändert sie nicht. Die Engine profitiert trotzdem sofort: `OrbitOptions::new` setzt `Threads::Auto`, `hp::run_orbit` reicht das an `fz_num::orbit::quad_orbit` durch.

Später nötig bzw. sinnvoll (P5-5/P5-7, Welle 2):

1. **Vorab-Kalibrierung:** beim Programmstart im Hintergrund `fz_num::warm_up_threads(&[16, 24, 40, 64, 100, 160, 250, 400, 520])` (≈ 0,2 s einmalig), damit der erste tiefe Orbit nicht 4–35 ms kalibriert.
2. **Einstellung „Referenz-Threads“** (Automatik / Zahl) → `OrbitOptions::threads = Threads::Fixed(n)`; Statuszeile mit `Reference::threads` (meldet die größte genutzte Zahl).
3. **Nicht überbuchen:** Während ein Orbit mit T Threads läuft, sollte der rayon-Pool der Engine (Pixel, BLA) höchstens `logische − T` Threads beschäftigen (Entwurf §9.4). Die Anpassung (§1.3) fängt Überbuchung ab, kostet dann aber den Gewinn.
4. Kommentare in `hp.rs` (`run_orbit`: „bis zu 3 Threads“) und `EngineSettings::cpu_threads` („Referenzorbit nutzt zusätzlich bis zu 3“) auf „bis zu Kerne − 1“ ändern.
5. **Besucher-Thread mit Ringpuffer** (Entwurf §9.3) ist nicht umgesetzt: Er ändert den Vertrag des Besuchers (Stopps mit Vorlauf, `Send`) und damit `hp.rs`/`reference.rs`. Ersatz hier: der Besucher läuft spekulativ parallel zur nächsten Epoche (§1.2).

## 6. Offene Punkte

1. **Mehr Gewinn bei 10 kBit:** Das Zusammensetzen (`combine`) ist der größte serielle Rest. `x' = A(x² − y²) + a` und `y' = ±((|x|+|y|)² − x² − y²) + b` sind unabhängig; zwei Threads (oder die Sammler) könnten sie getrennt rechnen. Erwartung: −0,2 bis −0,3 µs je Iteration bei 10 kBit.
2. **Feste Kerne:** `SetThreadAffinityMask` je Arbeiter machte die Läufe bei 33 kBit gleichmäßiger (18,3 µs dreimal statt 18,4–23,3), übergeht aber die Kernwahl des Betriebssystems (bevorzugte Kerne, Ausweichen vor Last). Nicht eingebaut; ein Kandidat für CPUs mit mehreren CCDs, wo die Übergabe über die CCD-Grenze 2–3× teurer ist (Entwurf §9.4). Nicht gemessen (kein solcher Rechner).
3. **Kalibrierung unter Last** streut (10 kBit: 4–7). Die Engine sollte `warm_up_threads` beim Start im Leerlauf aufrufen; die Anpassung während des Orbits wählt nur zwischen zwei Zweigen.
4. **Große Präzision > 36 kBit:** Die Streifen bei Mulders werden dort selbst zu Mulders-Bäumen mit vollen *Produkten*; diese rechnet der Plan als Schulbuch (bitgleich, aber mehr Arbeit). Karatsuba für Produkte (zwei Hilfszahlen, Vorzeichen) wäre die Ergänzung.
5. **Viele Kerne (16, 32):** nur über das Modell abgesichert (Budget = Kerne − 1, Kalibrierung, Anpassung); auf diesem Rechner nicht messbar. Hybrid-CPUs (P-/E-Kerne): die Effizienzklasse wird gelesen (`CpuTopology::perf_cores`), aber noch nicht genutzt; die Kalibrierung misst, was der Planer daraus macht.
6. **Besucher-Thread mit Ringpuffer** (Entwurf §9.3) für 1 Thread unter 1 kBit: Welle 2 zusammen mit `hp.rs`.

## 7. Dateien und Befehle

- `crates/fz-num/src/par.rs`: Plan (Blätter, Karatsuba-/Mulders-Knoten, abgeleitete Eingaben), Aufteilung, Aufgaben je Thread, Team (Pool, Parken, Wecken), Topologie, Budget, Kalibrierungsspeicher.
- `crates/fz-num/src/orbit.rs`: `Threads::Fixed(n)`, `auto_threads`, `warm_up_threads`, Kalibrierung, `Adapt`, `quad_orbit_par`; `quad_orbit_mt` bleibt als Vergleich.
- `crates/fz-num/tests/par_orbit.rs`: Bitgleichheit; `crates/fz-num/tests/par_bench.rs`: Messungen (ignoriert).
- `cargo test -p fz-num`, `cargo clippy -p fz-num --all-targets` (0 Warnungen), `cargo deny check licenses bans sources` (grün).
