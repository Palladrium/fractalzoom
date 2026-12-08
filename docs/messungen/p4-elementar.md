# P4 WP1/WP2: Elementarfunktionen – Genauigkeit und Kosten

- **Stand:** 2026-12-05
- **Code:** [`fz-num/src/elem.rs`](../../crates/fz-num/src/elem.rs), [`cfixed.rs`](../../crates/fz-num/src/cfixed.rs), [`floatexp_fn.rs`](../../crates/fz-num/src/floatexp_fn.rs); Herleitung: [elementarfunktionen.md](../herleitung/elementarfunktionen.md)
- **Tests und Messprogramme:** [`fz-num/tests/elem.rs`](../../crates/fz-num/tests/elem.rs) (`accuracy_*`, `complex_functions`, `polynomial_roots`, `cost_table`, `tune_sweep`), [`fz-num/tests/floatexp_fn.rs`](../../crates/fz-num/tests/floatexp_fn.rs)
- **Rechner:** Ryzen 7 5700G, 1 Thread, Release, ADX-Kern; andere Agenten arbeiteten parallel (Schwankung einzelner Zellen bis ≈ 20 %, bei 0,5 kBit mehr). Zeitmaß: Bestwert aus 5 Blöcken zu je ≥ 25 ms.
- **M(n):** ein kurzes Festkomma-Produkt (`Mul::mul`, Mulders/Schulbuch) bei F Limbs – dieselbe Einheit wie in §3 des Plans.

## Ergebnis in Kürze

1. **Genauigkeit (Abnahme ≤ 2^8 ulp):** Alle Funktionen liegen bei 0,5 / 1 / 3,4 / 10 / 33 kBit unter **1 ulp** (Abschneiden des Ergebnisses), gemessen gegen dashu-float mit 192 Bit Reserve, mit und ohne Tabellen. `sin² + cos² − 1` ≤ 7 ulp, Rechnung bei 2F gekürzt ≤ 1 ulp.
2. **Kosten bei 3,4 kBit (Zoom 1e1000), wiederholte Aufrufe (Tabellen):** exp 27 M(n), sin+cos 32, ln 54, atan2 77, **komplexes sin 67 M(n)** (Abnahme ≤ 80 ✓). Einzelner Aufruf ohne Tabellen: exp 34, sin+cos 41, komplexes sin 86.
3. **Gegen die naive Fassung aus P2/E1** (Taylor + Halbierung, gezählte Produkte): exp 118 → 27–34 M(n), sin+cos 185 → 32–41, komplexes sin 311 + 1 Division → 67–86 bei 3,4 kBit, also 3,5- bis 6-mal weniger.
4. **Kehrwert 2–3,5 M(n), Division 3–5, Wurzel 3–5** (Newton mit Präzisionsverdopplung, Karp–Markstein); damit kostet eine rationale Referenziteration (K4/K5) wie geplant ≈ 8–15 M(n).
5. **WP2:** relative Funktionen in f64 ≤ 1,1 ulp gegen die 256-Bit-Referenz; floatexp = f64 im gemeinsamen Bereich (≤ 2 ulp), Unterlauf-Grenzwerte exakt (`sinc(2^−5000) = 1`, `cosm1(1,5·2^−5000) = −1,125·2^−10000`).

## 1. Genauigkeit

`accuracy_small` (0,5/1 kBit, 28 Stichproben), `accuracy_medium` (3,4 kBit, 14), `accuracy_large` (10/33 kBit, 14/7, `--release`). Argumente: Beträge 10⁻³⁰ … 40 (exp, sinh, cosh), dazu 10¹⁵ (sin/cos), 2⁻²⁰⁰ … 2⁶⁰ (ln, √), Paare beliebiger Größen (atan2, Division). Größter Fehler in ulp = 2^(−64F), relativ zu max(1, |Ergebnis|):

| Bit | exp | ln | sin | cos | sin²+cos²−1 | sin/cos bei 2F | atan2 | sinh | cosh | √ | 1/√ | 1/x | a/b | π | ln 2 |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 512 | 0,9 | 0,0 | 1,0 | 1,0 | 4 | 1,0 | 0,8 | 1,0 | 0,9 | 0,9 | 0,7 | 0,8 | 1,0 | 0,2 | 0,2 |
| 1.024 | 0,9 | 0,1 | 0,9 | 0,9 | 3 | 0,9 | 0,9 | 1,0 | 1,0 | 0,8 | 1,0 | 0,9 | 1,0 | 0,2 | 0,0 |
| 3.392 | 1,0 | 0,1 | 0,8 | 1,0 | 3 | 1,0 | 0,9 | 0,9 | 0,9 | 1,0 | 0,8 | 0,7 | 1,0 | 0,2 | 0,1 |
| 10.240 | 1,0 | 0,1 | 1,0 | 1,0 | 3 | 1,0 | 0,7 | 0,9 | 0,8 | 0,9 | 0,7 | 0,7 | 0,8 | 0,0 | 0,9 |
| 33.344 | 0,9 | 0,1 | 0,9 | 1,0 | 7 | 1,0 | 0,7 | 1,0 | 0,9 | 0,8 | 0,9 | 0,8 | 0,8 | 0,2 | 0,1 |

Mit Tabellen (gleiche Stichproben) identische Höchstwerte. Laufzeit `accuracy_large`: 3 s (10 kBit), 26 s (33 kBit, überwiegend dashu-float).

**Komplex** (`complex_functions`, 0,5 und 3,4 kBit, |z| bis 1,5): csin, ccos, cexp, clog ≤ 1,0 ulp je Komponente; `csqrt(z)² = z` ≤ 4 ulp; `cdiv` (Probe `q·b = a`, b mit Imaginärteil 10⁻²⁰) ≤ 1,6 ulp; `z^2 = z²` ≤ 0,7 ulp; `z^1,5` schneller Weg = allgemeiner Weg und `z^0,5 = √z` ≤ 1,6 ulp. Hauptzweige: `√(−4) = 2i`, `Log(−1) = iπ` exakt, `Arg` knapp unter dem Schnitt = −π.

**Polynom-Nullstellen** (`polynomial_roots`): `z³ + 3(c−1)z + (c−1)(c−2)` (Magnet-II-artig, c = −0,3 + 0,2i) bei 1.280 Bit, alle drei Nullstellen mit |p(z)| < 2^(−64F+16).

**Sonderfälle** (`edge_cases`): Überlauf → `None` (exp(45), 1/x bei x < 2^−62), `exp_parts(1000)` ohne Überlauf, exp(−3000) = 0, ln(1) = 0 exakt, ln(2^−200) = −200·ln 2, `sin(ulp) = ulp`, `exp(ulp) = 1 + ulp`.

## 2. Kosten in M(n)

`cost_table` (`cargo test -p fz-num --release --test elem -- --ignored --nocapture cost_table`), Lauf 2026-12-05 bei geringer Last (M(n) wie in K1). „einzeln“: ohne Tabellen (erster Aufruf, `tab_after = u32::MAX`); „Tabellen“: nach dem Aufbau der Reduktionstabellen (Referenzorbit, viele Aufrufe). Argumente: |x| ≈ 0,8 bzw. 1,7, |z| ≈ 1,3.

| Bit | Modus | M(n) µs | 1/x | a/b | √ | exp | ln | sin+cos | sinh+cosh | atan2 | cmul | cdiv | csqrt | cexp | clog | **csin** | z^e (reell) | z^1,5 |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 512 | einzeln | 0,058 | 11,2 | 14,8 | 17,0 | 46,9 | 118 | 59,5 | 60,8 | 204 | 7,3 | 26,6 | 39,6 | 122 | 351 | 135 | 477 | 49,6 |
| 512 | Tabellen | 0,058 | 11,3 | 15,1 | 16,9 | 34,3 | 109 | 56,8 | 48,3 | 193 | 7,6 | 27,0 | 39,4 | 96,2 | 329 | 113 | 436 | 48,8 |
| 1.024 | einzeln | 0,125 | 7,7 | 10,0 | 11,4 | 39,9 | 92,6 | 47,5 | 48,5 | 150 | 5,6 | 18,1 | 27,1 | 101 | 276 | 112 | 376 | 33,8 |
| 1.024 | Tabellen | 0,125 | 7,5 | 9,9 | 11,1 | 28,5 | 87,0 | 44,0 | 38,3 | 143 | 5,5 | 18,0 | 27,2 | 79,4 | 251 | 88,1 | 338 | 33,1 |
| 3.392 | einzeln | 0,765 | 3,5 | 4,7 | 5,0 | 34,4 | 60,9 | 41,4 | 38,8 | 87,4 | 3,6 | 11,0 | 13,9 | 79,5 | 154 | 85,7 | 237 | 17,6 |
| 3.392 | Tabellen | 0,765 | 3,6 | 4,9 | 5,1 | **27,0** | 54,1 | **31,6** | 30,4 | 77,4 | 3,6 | 11,1 | 14,1 | 62,0 | 134 | **67,1** | 202 | 17,9 |
| 10.240 | einzeln | 5,80 | 2,1 | 3,2 | 3,0 | 36,7 | 52,8 | 45,2 | 39,1 | 69,8 | 3,1 | 8,3 | 9,2 | 83,9 | 127 | 90,0 | 215 | 12,5 |
| 10.240 | Tabellen | 5,80 | 2,1 | 3,2 | 3,0 | 30,5 | 47,6 | 34,0 | 32,9 | 57,4 | 3,1 | 8,4 | 9,3 | 66,7 | 106 | 70,8 | 175 | 12,2 |
| 33.344 | einzeln | 40,6 | 2,0 | 3,1 | 2,9 | 59,3 | 78,8 | 75,6 | 60,5 | 110 | 3,0 | 8,3 | 9,2 | 144 | 209 | 144 | 328 | 12,2 |
| 33.344 | Tabellen | 40,6 | 2,0 | 3,0 | 3,0 | 52,1 | 73,9 | 66,9 | 54,5 | 95,1 | 3,0 | 8,3 | 9,3 | 111 | 175 | 121 | 289 | 12,4 |

**Tabellenaufbau** (exp und sin/cos zusammen): 0,26 ms (512 Bit, 4.500 M(n)), 0,42 ms (1 kBit), 2,8 ms (3,4 kBit, 3.600 M(n)), 10 ms (10 kBit), 76 ms (33 kBit, 1.900 M(n)). Er lohnt sich nach ≈ 50–150 Aufrufen; `Elem` legt die Tabellen nach 16 Aufrufen bei voller Präzision an (`Tune::tab_after`), `prepare_tables()` sofort. Speicher ≈ 1.100·(F + 2)·8 Byte (0,5 MB bei 3,4 kBit, 4,6 MB bei 33 kBit) je `Elem`.

**Einordnung:**
- **Abnahme „komplexes sin bei 3,4 kBit ≤ 80 M(n)“: erfüllt mit 67 M(n)** im Referenzorbit-Betrieb (Tabellen). Ein einzelner Aufruf kostet 86 M(n).
- Ein zweiter Lauf unter Last (M(n) bei 3,4 kBit 1,07 µs statt 0,77 µs) ergab 76 M(n) mit Tabellen; Verhältnisse schwanken unter Last um bis ≈ 15 %, bei 512 Bit (M(n) = 58 ns) um bis 50 %.
- **Unter 1 kBit** dominiert fester Aufwand (Puffer, Reihenplanung, Divisionen durch ein Limb): exp ≈ 2–3 µs. Für Referenzorbits bis 10¹⁵⁰ ist das unkritisch (komplexes sin ≈ 7–8 µs je Iteration).
- **Hochrechnung für K7-Referenzen** (Plan §3, „optimiert 30–80 M(n)“): komplexes sin + 1 Produkt ≈ 70 M(n) bei 3,4 kBit, also ≈ 54 µs je Iteration (1 Thread); 10⁵ Iterationen ≈ 5 s. Plan §3 schätzte 40 µs.
- **ln ≈ 1,6–2 × exp, atan2 ≈ 2–2,5 × sin+cos** (Newton mit Präzisionsverdopplung): clog und reelle Potenzen sind teuer (134–202 M(n) bei 3,4 kBit). Für Glynn mit e = 1,5 nimmt `cpow_f64` den Weg `z·√z` (18 M(n)).
- **Kehrwert/Division/Wurzel** erreichen bei ≥ 10 kBit die Lehrbuchwerte (≈ 2 / 3 / 3 M(n)); bei 0,5–1 kBit überwiegen feste Kosten.
- **Gegen die naive Fassung aus P2/E1** (Taylor + Halbierung, gezählte Produkte): exp 118 → 27–34, sin+cos 185 → 32–41, komplexes sin 311 + 1 Division → 67–86 M(n) bei 3,4 kBit.

## 3. Parameterwahl

`tune_sweep` (Rastersuche über `c_j` ∈ {0 … 1,6} und `c_m` ∈ {0,25 … 1,3}, mit und ohne Tabellen; Bestwert in M(n) gegen den Standard):

| Bit | exp einzeln: bestes / Standard | sin+cos einzeln | exp mit Tabellen | sin+cos mit Tabellen |
|---:|---|---|---|---|
| 512 | 43,6 (c_j 1,6, c_m 0,9) / 49,0 | 63,3 (0,5; 1,3) / 65,8 | 34,8 (1,6; 1,3) / 37,5 | 54,2 (1,3; 1,3) / 55,6 |
| 1.024 | 39,0 (1,6; 1,3) / 41,3 | 52,9 (0,3; 0,9) / 53,9 | 30,5 (0,9; 1,3) / 33,8 | 42,5 (0,0; 1,3) / 43,6 |
| 3.392 | 35,2 (0,9; 0,6) / 35,5 | 42,0 (0,3; 0,4) / 44,4 | 27,1 (0,9; 0,6) / 27,4 | 30,6 (1,3; 0,6) / 30,7 |
| 10.240 | 38,4 (1,1; 0,6) / 39,2 | 46,3 (0,5; 0,25) / 48,7 | 32,2 (1,1; 0,4) / 32,8 | 32,4 (0,5; 0,4) / 33,6 |
| 33.344 | 60,7 (1,3; 0,4) / 66,0 | 80,6 (0,7; 0,25) / 86,4 | 53,4 (1,1; 0,25) / 56,2 | 61,6 (0,7; 0,25) / 66,2 |

Gewählt (`Tune::default`): `exp_j = 1,1`, `sin_j = 0,5`, `exp_jt = 1,0`, `sin_jt = 0,9`, `c_m = 0,6/0,5` mit dem Faktor `(3456/p)^0,35` (mehr Potenzen bei kleiner, weniger bei großer Präzision). Die Standardwerte liegen bei allen Präzisionen innerhalb von 10 % des Rasterbestwerts; feinere Abstimmung lohnt erst mit ruhigem Rechner.

**Verfahrensvergleich:**
- **cos über √(1 − sin²) statt zweiter Reihe:** sin+cos bei 3,4 kBit 61 → 44 M(n) (einzeln).
- **Tabellenreduktion (2⁻⁸, 2⁻¹⁶):** exp −20 %, sin+cos −25 %, komplexes sin 86 → 67 M(n) bei 3,4 kBit.
- **Verjüngte Gruppenpräzision und `mul_tiny`:** in allen Messungen enthalten (keine Variante ohne gemessen; Abschätzung aus der Herleitung: Horner-Teil ≈ 40 % der vollen Kosten).
- **AGM für ln, binäres Aufspalten für exp:** nicht gebaut, Begründung in der Herleitung §4 und §6 (im Festkomma bis 33 kBit nicht günstiger).

## 4. WP2: floatexp-Funktionen

`tests/floatexp_fn.rs`:
- **f64 gegen 256-Bit-Referenz** (x = ±(1 … 2)·2^e, e = −40 … 4): sinc 1,06 ulp, expm1c 1,00, log1pc 1,00, cosm1 1,07 (relativ, in 2^−52).
- **floatexp = f64** im gemeinsamen Bereich für sin, cos, sinh, cosh, exp, expm1, sinc, expm1c, cosm1, ln, atan2, log1p, log1pc: ≤ 2 ulp (ln nahe 1 läuft über f64, sonst Auslöschung in `ln m + e·ln 2`).
- **Unterlauf exakt** für Exponenten −1.100, −5.000, −100.000, −2⁴⁰: `sinc = expm1c = log1pc = cos = cosh = exp = 1`, `sin = sinh = expm1 = log1p = x`, `cosm1 = −x²/2`, `ln x` auf 4 ulp.
- **große Argumente:** `exp(±800 … 123456,75)` mit `ln|e^x| = x` auf 10⁻¹²·x, cosh, sinh, `expm1(−900) = −1`, `ln(2^5000)`, `log1p(2^5000)`, sin(2^5000) = NaN, exp(2^3000) = ∞, exp(−2^3000) = 0.
- **atan2 im floatexp:** `atan2(2^−5000, 1) = 2^−5000` exakt, `atan2(±2^−5000, −1) = ±π`, `atan2(1, 2^−5000) = π/2`, beide winzig wie im f64-Bereich, `atan2(0, −1) = π` auch für −0.
- **komplexe Hilfen:** cexp, cexpm1, clog, clog1p, csin, csinc gegen f64-Formeln; für kleine z volle relative Genauigkeit (`cexpm1(3·10⁻¹² + 4·10⁻¹²i)` auf 10⁻²⁷); im floatexp bei 2^−5000 exakt `cexpm1(z) = z`, `clog1p(z) = z`, `csinc(z) = 1`.
