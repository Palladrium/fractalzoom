# K1: Eigener Festkomma-Bignum gegen dashu und GMP

- **Stand:** 2026-12-03
- **Frage:** Trägt E3 ([ADR 001](../entscheidungen/001-grundarchitektur.md)), also „eigener Bignum (Festkomma, 64-Bit-Limbs, Karatsuba, eigene Quadrierung) statt GMP“? Liegt der Eigenbau innerhalb von etwa 3× zu GMP? Ab welcher Präzision lohnen parallele Teilprodukte? Welche Schwellen sind zu empfehlen?
- **Prototyp:** [prototypes/k1-bignum](../../prototypes/k1-bignum/README.md) (Rust 1.99.1 stable MSVC, edition 2024). Vergleich mit dashu 0.6.2 (MIT/Apache) im selben Prozess und mit GMP 6.3.0 / MPFR 4.2.2 über gmpy2 2.3.2 im Python-venv des Beispiels. GMP dient nur als externe Messlatte und ist nicht im Crate (R4).
- **Clean Room:** Lehrbuch- und Artikelquellen (Knuth, Brent/Zimmermann, Bodrato 2007, Mulders 2000, Intel-Whitepaper zu MULX/ADCX/ADOX). Kein Code aus GMP, MPFR, FLINT oder malachite gelesen. Von dashu nur die öffentliche API angesehen.
- **Final gemessen (2026-12-03, 23:36–23:41)** auf ruhigem System, ohne andere Last. Es gab zwei vollständige `bench`-Läufe, ausgewertet mit `report`, dazu `tune` ohne `--quick`. Builds liefen mit 8 Jobs, die Benchmarks mit höchstens 3 Threads. Die beiden Läufe brauchten 135 s und 133 s. Rohwerte: [final_report.md](../../prototypes/k1-bignum/output/final_report.md), [final_tune.md](../../prototypes/k1-bignum/output/final_tune.md).
  - „Ergebnis in Kürze“ und die Empfehlungen in Abschnitt 4 beruhen auf dem finalen Lauf.
  - Die Detailtabellen in Abschnitt 3 stammen noch aus den vorläufigen Läufen unter Last. Damals lief parallel die Arbeit anderer Agenten, und die Werte schwankten um bis zu 50 %. Ihre Zeiten liegen bis etwa 2-mal über den finalen Werten, am stärksten beim Orbit mit 3 Threads. Die Rangfolge der Varianten stimmt.
  - Die Korrektheitsergebnisse hängen nicht von der Last ab.

## Ergebnis in Kürze

1. **E3 trägt.** Der Eigenbau liegt bei allen Größen klar **innerhalb von 3× zu GMP**. Verglichen wird jeweils mit dem besseren Wert aus GMP-mpz und MPFR:
   - **Mit dem BMI2/ADX-Kern** (Laufzeitweiche) braucht eine Festkomma-Quadratur oder -Multiplikation das **0,75- bis 1,6-fache**. Bis 10 kBit ist der Eigenbau gleich schnell oder schneller.
   - **Portabler Rust-Code** ohne Assembler braucht das 1,1- bis 2,2-fache.
   - **Referenzorbit einthreadig:** gleich schnell bis 1,5-mal schneller als GMP-mpz (Faktor 0,64 bis 1,0). Gemessen ist das an den reinen GMP-Operationen ohne Python-Schleife.
   - **Mit 3 Threads:** 2,6- bis 3-mal schneller als GMP einthreadig.
2. **Referenzorbit mit 1 Mio. Iterationen** (ADX, kurzes Produkt, Formel V3, finaler Lauf):

   | Zoom | 1 Thread | 3 Threads | GMP-mpz, 1 Thread (nur Operationen) | dashu, 1 Thread |
   |---|---:|---:|---:|---:|
   | 1e1000 | 1,7 s | **1,0 s** | 2,6 s | 4,1 s |
   | 1e3000 | 9,1 s | **4,3 s** | 13,3 s | 23,2 s |
   | 1e10000 | 75,9 s | **28,7 s** | 75,6 s | 149 s |

   - **Vergleich mit der Schätzung im Recherchebericht für 1e3000:** Geschätzt waren etwa 15 s mit GMP und etwa 45 s mit generischem Rust. Gemessen sind 13 s mit GMP, 16 s mit portablem Rust (generischer Build), 9 s mit ADX und 4,3 s mit 3 Threads.
   - **Vorläufige Werte unter Last zum Vergleich:** 1 Thread 3,0 / 11,8 / 93 s, 3 Threads 2,0 / 6,6 / 43 s.
3. **dashu ist kein nötiger Rückfall.** Beim vollen Produkt ist dashu 1,2- bis 2,1-mal langsamer als der Eigenbau mit ADX, im Orbit 2,0- bis 2,5-mal. dashu bleibt als unabhängige Testreferenz nützlich.
4. **Was am meisten bringt:**
   - Der ADX-Kern: etwa 1,5- bis 2-mal schneller pro Teilprodukt als portabler u128-Code (im Orbit 1,5- bis 2,2-mal).
   - Das kurze Produkt (nur obere Hälfte): spart im Orbit 30–40 %.
   - Formel V3 (drei gleich teure Quadrate) plus 3 Threads.
   - `target-cpu=native` allein bringt dem portablen Code im Orbit 30–50 %, bei Einzeloperationen wenig. LLVM erzeugt von sich aus keine doppelten Übertragsketten; der ADX-Kern im generischen Build ist gleich schnell oder bis 1,4× schneller als der native Build. Für das Produkt reicht deshalb ein **generischer Build mit Laufzeitweiche auf den ADX-Kern**.
5. **Parallele Teilprodukte lohnen ab etwa 1,5 kBit** (Zoom ≈ 1e440). Bei 1 kBit gleichen sie sich gerade aus. Speedup im finalen Lauf:

   | Präzision | Speedup |
   |---|---:|
   | 1,5 kBit | 1,16 |
   | 2 kBit | 1,4 |
   | 3 kBit | 1,6 |
   | 3,4 kBit (1e1000), Orbit | 1,7 |
   | 10 kBit (1e3000), Orbit | 2,1 |
   | 33 kBit (1e10000), Orbit | 2,6 |

   Unterhalb dieser Grenze kostet die Synchronisation mehr, als sie bringt.
6. **Schwäche bei sehr großen Zahlen:** Bei 100k Bit liegt der Eigenbau bei etwa 2× GMP, weil nur Karatsuba und Toom-3 implementiert sind. GMP hat höhere Toom-Stufen und FFT. Für Zooms bis 1e10000 ist das unkritisch.

## 1. Methode

### 1.1 Implementierung (Kurzfassung, Details im [README](../../prototypes/k1-bignum/README.md))

- **Format:** Vorzeichen-Betrag-Festkomma, Wert = ±mag / 2^(64F). `mag` hat F Nachkomma-Limbs und 1 Ganzzahl-Limb (u64, little-endian). F = ⌈(log2(Zoom) + 64)/64⌉, also 53 Limbs bei 1e1000, 157 bei 1e3000 und 521 bei 1e10000.
- **Rundung:** immer Abschneiden, zum Betrag hin nach unten. add/sub sind exakt. Das Produkt ist im Modus „voll“ < 1 ulp genau, im Modus „kurz“ < 2 ulp (Schulbuch mit 2 Schutzspalten) bzw. wenige ulp (Mulders, gemessen max. 14 ulp). Das Einlesen ist < 1,12 ulp genau.
- **Multiplikation:**
  - Schulbuch mit u128; im portablen Pfad ein Zwei-Zeilen-Kern.
  - **BMI2/ADX-Kern** in Inline-Assembler (`mulx` + `adcx`/`adox` mit zwei Übertragsketten), per `is_x86_feature_detected!` zur Laufzeit gewählt.
  - Eigene **Quadrierung** (Nebendiagonale einmal, verdoppeln, Diagonale addieren).
  - **Karatsuba** (subtraktiv) und **Toom-3** (Punkte 0, 1, −1, −2, ∞, Interpolation nach Bodrato), jeweils für Produkt und Quadrat.
  - **Kurzes Produkt** für Festkomma: gekürztes Schulbuch (nur Spalten ab F−2) bzw. **Mulders** (k = ⌈β·n⌉ voll, Randstreifen rekursiv kurz).
- **Referenzorbit:** Z_{n+1} = Z_n² + C mit drei Formeln für die drei reellen Produkte:
  - V1: x², y², xy,
  - V2: (x+y)(x−y), xy,
  - V3: x², y², (x+y)², mit 2xy = (x+y)² − x² − y².

  Jede Iteration speichert Z als floatexp (f64-Mantisse + i64-Exponent) und prüft auf Flucht (|Z| > 2). Die Mehrthread-Variante verteilt die Produkte einer Iteration auf Hauptthread + 2 Worker (V2: 1 Worker). Die Worker warten aktiv auf einen atomaren Epochenzähler (Acquire/Release), ohne Schlaf im heißen Pfad.

### 1.2 Messung

- **Varianten im selben Lauf** (`cargo run --release -- bench`):
  1. **Rust gen.:** portabler Code, generisches x86-64 (`K1_NO_ASM=1`).
  2. **Rust nat.:** derselbe Code mit `RUSTFLAGS=-C target-cpu=native` (AVX2, BMI2, ADX vorhanden; AVX-512 nicht).
  3. **ADX:** generischer Build mit Assemblerkern per Laufzeitweiche, also das, was ein ausgeliefertes Programm hätte.
  4. **dashu:** `UBig`-Produkt bzw. `sqr()` plus Shift; Orbit mit `IBig`-Festkomma.
  5. **GMP:** gmpy2 `(a*b) >> s` (mpz) und MPFR-`mul`/`square` mit gleicher Mantissenlänge. Der Python-Overhead pro Ausdruck (≈ 90 ns, gemessen mit 1-Limb-Operanden) ist abgezogen. „GMP nur Ops“ = 2 Quadrate + 1 Produkt (+ Shifts) + 5 Additionen ohne Schleifen-Overhead. Die echte Python-Schleife ist 5–20 % langsamer.
- **Größen:** 1k, 3,3k, 10k, 33k und 100k Bit Nachkommaanteil (F = 16, 52, 157, 516, 1563 Limbs, dazu 1 Ganzzahl-Limb). Operanden sind Zufallswerte in [0, 4).
- **Orbit:** C = −0,74364388703715077917733712764865123365606512961 + 0,13182590420532975019885386611159802085296335374 i mit der Präzision für 1e1000, 1e3000 und 1e10000. Der Punkt flieht nicht. Pro Variante etwa 1,2 s Laufzeit (bis 200.000 Iterationen), Bestwert aus 2 Durchgängen, Orbit-Speicherung eingeschlossen.
- **Zeitmaß:** Bestwert aus 5 Blöcken. Jeder Block läuft mindestens 1/8 der Zielzeit (250 ms).

## 2. Korrektheit

Alle Tests laufen mit ADX-Kern und mit portablem Code (`K1_NO_ASM=1`), jeweils in Debug (Überlaufprüfungen) und Release:

- **Gegen dashu, exakt:** add/sub und Produkt/Quadrat im Modus „voll“ bei 39 Größen von 1 bis 1563 Limbs, mit vier Parametersätzen (Standard, ADX-Schwellen, sehr kleine Schwellen, nur Karatsuba) und Sonderwerten (0, 0xFF…). Alle bitgleich.
- **Kurzes Produkt:** Ergebnis ≤ exakt. Maximaler Fehler bis 100k Bit: 14 ulp mit portablen Schwellen, 7 ulp mit ADX-Schwellen. Mit künstlich kleinen Schwellen (Mulders ab 10 Limbs, β = 0,5) sind es 257 ulp, also etwa 8 Bit, die die 64-Bit-Reserve ohne Weiteres abdeckt.
- **Einlesen:** exakt gegen dashu geprüft, 0 ≤ D·2^(64F) − mag·10^m < 1,12·10^m.
- **Referenzorbit:** 10.000 Iterationen gegen einen dashu-Orbit mit 2560 Bit. Geprüft wird gegen die strenge laufende Schranke e_{n+1} = (2|Z_n| + e_n)·e_n + δ (δ = Rundung pro Schritt + Fehler von C):

  | Präzision | Formel, Modus | geprüft | max \|ΔZ\| | max \|ΔZ\| / Schranke |
  |---|---|---:|---:|---:|
  | 192 Bit | V1, voll | 10.000 | 8,1e−37 | 0,24 |
  | 256 Bit | V1, voll | 10.000 | 7,5e−56 | 0,49 |
  | 256 Bit | V1, kurz | 10.000 | 7,5e−56 | 0,49 |
  | 256 Bit | V2, kurz | 10.000 | 7,6e−56 | 0,49 |
  | 256 Bit | V3, kurz | 10.000 | 2,1e−56 | 0,49 |
  | 960 Bit | V3, kurz (Mulders) | 10.000 | 4,3e−268 | 0,39 |

  Die Abweichung bleibt in allen 10.000 Iterationen unter der Schranke. Zu sehen ist aber, wie der Orbit Fehler verstärkt: Bei 256 Bit wächst der Anfangsfehler von etwa 2^−256 zwischendurch auf 2^−183 (≈ 2^73 ulp) und fällt dann wieder. Die Rundungsart spielt daneben keine Rolle.
- **3 Threads = 1 Thread:** Bei allen Formeln und Modi sind Orbit, Fluchtzeitpunkt und Endwert bitgleich.
- **Gegen GMP:** Z_1, Z_10, Z_100, Z_1000 und Z_10000 bei 1e1000-Präzision (`bench_gmp.py --check` gegen `k1-bignum orbit --zoom 1000 --iters 10001`) stimmen in allen 17 ausgegebenen Ziffern überein, für V1 voll und für V3 kurz mit 3 Threads.

## 3. Ergebnisse (vorläufige Läufe unter Last; finale Werte: „Ergebnis in Kürze“ und [final_report.md](../../prototypes/k1-bignum/output/final_report.md))

### 3.1 Quadrat: µs pro Festkomma-Operation

„kurz“ = nur obere Hälfte, „voll“ = volles Produkt und Abschneiden. Der Faktor bezieht sich jeweils auf den besten eigenen Wert der Spalte und den besseren Wert aus GMP-mpz und MPFR.

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0,136 | 0,166 | 0,160 | 0,192 | 0,158 | 0,185 | 0,249 | 0,098 | 0,187 | 1,61 | 1,40 |
| 3300 | 0,784 | 1,291 | 0,871 | 1,423 | 0,765 | 1,098 | 1,176 | 0,920 | 0,667 | 1,15 | 1,18 |
| 10000 | 5,73 | 9,62 | 6,21 | 9,68 | 4,53 | 7,68 | 9,05 | 4,19 | 3,13 | 1,45 | 1,83 |
| 33000 | 45,0 | 69,5 | 41,0 | 57,8 | 38,9 | 44,1 | 51,2 | 23,1 | 23,2 | 1,68 | 1,95 |
| 100000 | 272 | 388 | 230 | 307 | 212 | 280 | 320 | 125 | 104 | 2,04 | 2,62 |

### 3.2 Multiplikation: µs pro Festkomma-Operation

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0,205 | 0,249 | 0,221 | 0,237 | 0,177 | 0,203 | 0,345 | 0,165 | 0,281 | 1,07 | 1,24 |
| 3300 | 1,388 | 1,753 | 1,624 | 1,798 | 1,167 | 1,794 | 1,853 | 1,315 | 1,092 | 1,07 | 1,27 |
| 10000 | 8,48 | 13,3 | 8,42 | 11,2 | 8,82 | 10,6 | 12,7 | 6,86 | 5,54 | 1,59 | 1,53 |
| 33000 | 73,3 | 85,8 | 59,1 | 72,1 | 53,5 | 67,0 | 87,4 | 44,4 | 41,3 | 1,29 | 1,77 |
| 100000 | 419 | 539 | 320 | 394 | 366 | 354 | 463 | 187 | 168 | 2,11 | 2,49 |

Einordnung:

- **Kleine Größen:** Bei 1k Bit sind GMP-Werte unsicher. Der abgezogene Python-Overhead (≈ 90 ns) ist so groß wie die Rechnung selbst.
- **Lastrauschen:** Bei 1k und 10k Bit liegt ADX in einzelnen Zellen hinter dem portablen Code. Das ist Rauschen durch die Last: Isoliert gemessen (Schulbuch, 16–158 Limbs) braucht der ADX-Kern 0,39–0,51 ns pro Teilprodukt, der portable Code 0,74–0,85 ns.
- **Quadrat gegen Produkt** (ADX, kurz): Das Quadrat kostet 0,5–0,75 eines Produkts, bei 1k Bit 0,9.
- **Kurz gegen voll** (ADX): Das kurze Produkt kostet 0,6–0,9 des vollen. Nur bei der 100k-Bit-Multiplikation ist es gleichauf, dort trägt Mulders auf Toom-3 nicht mehr.
- **dashu gegen ADX:** dashu ist 1,3- bis 2,0-mal langsamer.

### 3.3 Referenzorbit: Iterationen pro Sekunde

Bestes Verfahren je Spalte in Klammern. 3T = Hauptthread + 2 Worker. GMP: mpz-Festkomma mit V1.

| Zoom | Bits | Rust gen. 1T | Rust nat. 1T | ADX 1T | ADX 3T | dashu 1T | GMP Python-Schleife | GMP nur Ops | Faktor ADX 1T / GMP | Faktor ADX 3T / GMP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 3392 | 225.469 (V3 kurz) | 324.442 (V3 kurz) | 333.783 (V3 kurz) | 492.332 (V3 kurz) | 136.248 | 270.864 | 331.047 | 0,99 | 0,67 |
| 1e3000 | 10048 | 39.143 (V2 kurz) | 58.692 (V2 kurz) | 84.619 (V3 kurz) | 150.405 (V3 kurz) | 27.095 | 57.753 | 61.189 | 0,72 | 0,41 |
| 1e10000 | 33344 | 5.958 (V2 kurz) | 7.702 (V2 kurz) | 10.792 (V3 kurz) | 23.202 (V3 kurz) | 4.022 | 10.376 | 11.009 | 1,02 | 0,47 |

Hochgerechnet auf **1 Mio. Iterationen**:

| Zoom | Rust gen. 1T | ADX 1T | ADX 3T | dashu 1T | GMP (nur Ops) |
|---|---:|---:|---:|---:|---:|
| 1e1000 | 4,4 s | 3,0 s | 2,0 s | 7,3 s | 3,0 s |
| 1e3000 | 25,5 s | 11,8 s | 6,6 s | 36,9 s | 16,3 s |
| 1e10000 | 168 s | 93 s | 43 s | 249 s | 91 s |

Der GMP-Orbit nutzt mpz mit V1, also volle Produkte und keine Quadratformel V3. Mit MPFR (kurze Produkte) und V3 wäre GMP vermutlich 20–40 % schneller. Der faire Faktor für ADX einthreadig liegt damit eher bei 0,9–1,4 statt 0,7–1,0.

### 3.4 Orbit-Varianten, ADX: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V2 kurz 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 3,16 | 4,73 | 3,08 | 4,39 | **3,00** | 4,40 | 2,49 | 2,04 | **2,03** | 2,67 |
| 1e3000 | 18,7 | 26,7 | 17,8 | 25,3 | **11,8** | 19,7 | 10,8 | 12,7 | **6,65** | 10,1 |
| 1e10000 | 113 | 149 | 98,7 | 119 | **92,7** | 133 | 58,3 | 56,3 | **43,1** | 58,5 |

- **V3 kurz** ist einthreadig und mit 3 Threads am schnellsten. Sie besteht aus 3 gleich teuren Quadraten, und das kurze Quadrat ist die billigste Operation.
- **V2** (2 Produkte) ist im portablen Code teils gleichauf.
- **Kurzes Produkt:** spart im Orbit 30–40 % (V3: 0,68 / 0,60 / 0,70 des vollen).

### 3.5 Crossover 1 Thread gegen 3 Threads (ADX, kurzes Produkt): µs pro Iteration

| Bits | V1 1T | V1 3T | V2 1T | V2 2T | V3 1T | V3 3T | Speedup V3 3T/1T |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 0,171 | 0,254 | 0,133 | 0,190 | 0,193 | 0,243 | 0,80 |
| 512 | 0,246 | 0,278 | 0,206 | 0,260 | 0,248 | 0,324 | 0,76 |
| 768 | 0,342 | 0,404 | 0,294 | 0,310 | 0,348 | 0,406 | 0,86 |
| 1024 | 0,456 | 0,416 | 0,419 | 0,447 | 0,466 | 0,363 | 1,28 |
| 1536 | 0,732 | 0,576 | 0,613 | 0,538 | 0,684 | 0,610 | 1,12 |
| 2048 | 1,020 | 0,841 | 0,898 | 0,759 | 0,970 | 0,679 | 1,43 |
| 3072 | 1,815 | 1,307 | 1,658 | 1,287 | 1,691 | 1,117 | 1,51 |
| 4096 | 2,821 | 2,034 | 2,651 | 1,989 | 2,681 | 1,669 | 1,61 |
| 6144 | 5,882 | 4,064 | 5,419 | 3,548 | 5,096 | 2,878 | 1,77 |
| 8192 | 9,154 | 6,425 | 9,376 | 5,965 | 8,304 | 3,834 | 2,17 |
| 12288 | 20,25 | 13,10 | 19,61 | 12,06 | 17,13 | 9,477 | 1,81 |

- **Synchronisationskosten:** etwa 0,1–0,2 µs pro Iteration (Spin auf einer Cache-Line, alle Kerne des 5700G in einem CCX).
- **Ab etwa 1 kBit** lohnen 3 Threads, ab 3 kBit deutlich (≥ 1,5×). Bei 33 kBit (1e10000) beträgt der Speedup 2,15.
- **Obergrenze:** Bei V3 liegt sie bei knapp 3×, weil das Zusammensetzen seriell bleibt.

### 3.6 Generisch, native und ADX

- **Native gegen generisch:** `target-cpu=native` macht den portablen Code im Orbit 1,3- bis 1,5-mal schneller. Bei den Einzeloperationen bewegt sich der Gewinn zwischen −10 % und +30 %, unter der Last schwer zu trennen.
- **ADX-Kern:** Er nutzt die zweite Übertragskette (ADOX), die LLVM nicht von selbst erzeugt. Damit ist der generische Build dem nativen ebenbürtig oder bis 1,4× überlegen.
- **Folge für das Produkt:** Für die Auslieferung ist kein eigener „native“-Build nötig. Die Laufzeitweiche greift auf allen CPUs seit Intel Broadwell (2014) bzw. AMD Zen 1 (2017). Ältere CPUs fallen auf den portablen Code zurück: bei Einzeloperationen bis 1,3×, im Orbit 1,5- bis 2,2-mal langsamer, aber immer noch innerhalb von 3× zu GMP.

## 4. Folgerung für E3

- **E3 bleibt:** Eigenbau, Festkomma, 64-Bit-Limbs, kein GMP/MPFR im Programm.
- **Abstand zu GMP:** Die Befürchtung „2–3× langsamer als GMP“ trifft für die relevanten Tiefen bis 1e10000 nicht zu. Im finalen Lauf ist der Eigenbau mit ADX-Kern einthreadig gleich schnell wie GMP-mpz oder bis 1,5-mal schneller. Gegenüber einem optimalen MPFR-Orbit dürfte er etwa gleichauf liegen. Mit 3 Threads ist er 2,6- bis 3-mal schneller. Erst bei 100k Bit wächst der Abstand auf etwa 2×.
- **dashu als Rückfall** ist nicht nötig: langsamer bei gleicher Lizenzlage. Als Testreferenz behalten.

**Empfehlungen für die Umsetzung.** Die Schwellen für ADX sind mit dem finalen `tune` auf ruhigem System geprüft, siehe [final_tune.md](../../prototypes/k1-bignum/output/final_tune.md). Zwei Schwellen für das Quadrat sollten höher liegen als vorläufig angenommen, die Tabelle ist entsprechend angepasst. Die portablen Schwellen sind nicht nachgemessen.

| Punkt | Empfehlung |
|---|---|
| Kern | BMI2/ADX-Assembler (`mulx`/`adcx`/`adox`) mit Laufzeitweiche; portabler u128-Code als Rückfall und Referenz |
| Festkomma-Produkt | standardmäßig **kurzes Produkt** (obere Hälfte), volles Produkt nur für Tests |
| Karatsuba ab | ADX: 48 Limbs (Produkt, bestätigt) / **über 64 Limbs** (Quadrat; bei 64 Limbs ist Schulbuch noch 10 % schneller, genaue Schwelle beim Übernehmen nach `fz-num` messen); portabel: 24 / 32 |
| Toom-3 ab | ADX: 200 / 256 Limbs (bestätigt, Übergang flach; Toom-3 klar besser erst ab ~400 / ~520); portabel: 160 / 200 |
| Mulders statt gekürztem Schulbuch ab | ADX: 200 Limbs (Produkt, bestätigt) / **~400 Limbs** (Quadrat; bei 301 Limbs ist das gekürzte Schulbuch noch schneller), β ≈ 0,65 (0,7 beim Produkt, 0,6 beim Quadrat minimal besser); portabel: 64 / 100 Limbs, β ≈ 0,7 |
| Orbit-Formel | **V3** (x², y², (x+y)²) |
| Parallele Teilprodukte | 3 Threads ab **F ≥ 24 Nachkomma-Limbs** (≈ 1,5 kBit, Zoom ≳ 1e440); darunter 1 Thread. Ab 3 kBit klar lohnend |
| Präzision | F = ⌈(log2(Zoom) + 64)/64⌉ wie im Prototyp; der Fehler der kurzen Produkte (≤ 14 ulp) frisst davon weniger als 4 Bit |

## 5. Offene Punkte

1. ~~**Finaler serieller Lauf** auf ruhigem System~~ ist erledigt (2026-12-03): 2× `bench`, `report` und `tune`.
2. **GMP-Build von gmpy2:** Unklar ist, ob die GMP im Windows-Wheel von gmpy2 mit Zen-optimierten Assemblerkernen gebaut ist (fat build) oder generisch. Ein nativ gebautes GMP könnte bei kleinen Größen schneller sein. Die 3×-Grenze bliebe bei den gemessenen Faktoren (≤ 2,1, im Orbit ≤ 1,0) trotzdem sehr wahrscheinlich eingehalten.
3. **Große Zahlen (≥ 33 kBit):** Toom-4/Toom-6 oder eine FFT/NTT würden den Abstand bei 100k Bit (≈ 2×) verkleinern. Für Zooms bis 1e10000 ist das nicht vordringlich.
4. **Weitere Kernoptimierungen:**
   - `addmul_2` in Assembler (zwei Zeilen pro Durchlauf), eigener Assembler-Diagonalteil für die Quadrierung, `mul_1` in Assembler.
   - Kleinere Mulders-Fehler durch ein zusätzliches Schutz-Limb.
5. **Threads:** Die Worker warten aktiv und belegen 2 zusätzliche Kerne, solange ein Orbit läuft. Im Programm zusammen mit den CPU-Pixel-Workern einplanen; eventuell kurz spinnen, dann parken. Thread-Pinning wurde nicht untersucht.
6. **Division (Newton)** für den Newton-Weg aus E4 fehlt noch: Kehrwert per Newton-Iteration auf Basis der Multiplikation.
7. **Fehlerverstärkung im Orbit:** Der Test zeigt eine Verstärkung bis etwa 2^73 innerhalb von 10.000 Iterationen. Ob die Regel „log2(Zoom) + 64 Bit“ für die Pixelgenauigkeit immer reicht, gehört zu K5 (Validierung gegen direkte Hochpräzision), nicht zu K1.
8. **Periodenstopp und Wiederverwendung** der Referenz (E5) verkürzen die nötigen Iterationszahlen. Die Zeiten oben sind deshalb eine Obergrenze für den Bignum-Anteil.

## 6. Dateien und Befehle

- Crate: [prototypes/k1-bignum](../../prototypes/k1-bignum/README.md)
  - `src/limbs.rs`: Kerne, ADX-Assembler, Laufzeitweiche
  - `src/mul.rs`: Karatsuba, Toom-3, Mulders, Schwellen
  - `src/fixed.rs`: Festkomma-Typ, Einlesen, Konvertierung, `Mul`
  - `src/orbit.rs`: Orbit 1T/3T
  - `src/bench.rs`, `src/main.rs`: Benchmarks
  - `tests/vs_dashu.rs`: Korrektheit
- GMP-Messlatte: `prototypes/k1-bignum/bench_gmp.py` (mit `..\..\examples\python-perturbation\.venv\Scripts\python.exe -I` aufrufen)
- Befehle:
  - `cargo test --release`
  - `cargo run --release -- bench`
  - `cargo run --release -- report target/bench_raw_*.txt`
  - `cargo run --release -- tune`
  - `cargo run --release -- orbit --zoom 3000 --iters 100000 --mt`
