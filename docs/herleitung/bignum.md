# Herleitung: Festkomma-Bignum und Referenzorbit der quadratischen Familie

- **Stand:** 2026-12-04
- **Code:** [`crates/fz-num`](../../crates/fz-num/src/lib.rs) (aus dem eigenen Prototyp [K1](../../prototypes/k1-bignum/README.md), Messung: [k1-bignum.md](../messungen/k1-bignum.md))
- **Clean Room:** nur Lehrbuch und Fachartikel (Quellen unten). Kein Code aus GMP, MPFR, FLINT, malachite oder Fraktalprogrammen gelesen.

## 1. Zahlformat

Eine Zahl ist Vorzeichen-Betrag-Festkomma: `x = (−1)^s · M / 2^(64F)`, `M` hat `F + 1` Limbs zu 64 Bit
(little-endian), das oberste Limb ist der ganzzahlige Teil (`|x| < 2^64`).

- **Präzision:** `F = ⌈frac_bits / 64⌉` mit `frac_bits ≥ log2(Zoom) + log2(H) + 64` (Konvention der
  Architektur). Der Abstand zweier Pixel ist `s = 4/(Zoom·H)`; 64 Bit Reserve unter `s` decken die
  Fehlerverstärkung entlang des Orbits und die Rundung ab.
- **Ganzzahliger Teil:** Alle Orbits stoppen bei `|Z|² > R² = 10⁶`. Der nächste Schritt hat höchstens
  `|Z|^5 + |c| ≤ 10^15 < 2^64` (Multibrot 5). Periodensuche und Newton nutzen dieselbe Grenze.
- **Rundung:** Jede Operation schneidet den Betrag ab. Addition, Subtraktion, `·2` und `·k` sind
  exakt. Das volle Produkt hat Fehler < 1 ulp (ulp = `2^(−64F)`), das kurze Produkt (unten) wenige ulp.
  Der Fehler ist einseitig: der berechnete Betrag ist nie größer als der exakte.

## 2. Multiplikation

Das Festkomma-Produkt braucht nur die obere Hälfte des `2n`-Limb-Produkts: `⌊a·b / 2^(64F)⌋`.

1. **Schulbuch** mit `u128` (Knuth, TAOCP Bd. 2, §4.3.1). Die **Quadrierung** rechnet die Nebendiagonale
   `Σ_{i<j} a_i a_j B^{i+j}` einmal, verdoppelt per Shift und addiert die Diagonale `Σ a_i² B^{2i}`
   (halb so viele Teilprodukte).
2. **Karatsuba** (subtraktiv): `a·b = a₁b₁B^{2m} + (a₀b₀ + a₁b₁ − (a₀−a₁)(b₀−b₁))B^m + a₀b₀`;
   die Differenzen werden als Betrag mit Vorzeichen gerechnet, damit alles in natürlichen Zahlen bleibt.
3. **Toom-3** mit den Stützstellen 0, 1, −1, −2, ∞ und der Interpolationsfolge nach Bodrato (2007);
   die exakte Division durch 3 läuft über das Inverse `3^{-1} mod 2^64`.
4. **Kurzes Produkt nach Mulders (2000):** Für die obere Hälfte wird der Block der obersten
   `k = ⌈β·n⌉` Limbs voll multipliziert, die beiden Randstreifen rekursiv kurz. Die weggelassenen
   Teilprodukte sind nicht negativ, das Ergebnis ist also eine untere Schranke; der Fehler wächst nur
   langsam mit der Rekursionstiefe (gemessen ≤ 14 ulp bis 100 kBit). Unterhalb der Mulders-Schwelle
   ersetzt ein **gekürztes Schulbuch** mit zwei Schutzspalten das kurze Produkt (Fehler < 2 ulp).

**Schwellen (ADX-Kern):** Karatsuba ab 48 Limbs (Produkt) bzw. 96 (Quadrat), Toom-3 ab 200 / 256,
Mulders ab 200 / 400, β = 0,65. Die K1-Messung empfahl beim Quadrat „über 64“ und „≈ 400“; der
Nachlauf in fz-num (`tune_thresholds`, ignorierter Test) legt den Übergang Schulbuch/Karatsuba beim
Quadrat zwischen 96 und 112 Limbs.

**BMI2/ADX-Kern:** `addmul_1` (r += a·b) in Inline-Assembler: `mulx` liefert das 128-Bit-Produkt ohne
Flags zu ändern, `adcx` und `adox` führen zwei unabhängige Übertragsketten (CF, OF); die Schleife
steuern nur `lea`/`jrcxz`, die keine Flags ändern (Intel-Whitepaper 2012). Die Wahl fällt einmal zur
Laufzeit (`is_x86_feature_detected!("bmi2")` und `("adx")`); `FZ_NO_ASM=1` erzwingt den portablen Code.

## 3. Referenzorbit der quadratischen Familie

Zehn Deep-Formeln haben dieselbe Gestalt (siehe [formeln.md](../spec/formeln.md) §2.2):

```
x' = A(x² − y²) + a            A = Identität oder |·|
y' = σ(sign x, sign y) · 2|x||y| + b
```

`σ` ist eine Vorzeichentabelle über die vier Quadranten:

| Formel | A | σ(+,+) σ(+,−) σ(−,+) σ(−,−) | denn |
|---|---|---|---|
| Mandelbrot | id | + − − + | `2xy` |
| Tricorn | id | − + + − | `−2xy` |
| Burning Ship | id | − − − − | `−2|xy|` |
| Perpendicular Mandelbrot | id | − + − + | `−2|x|y` |
| Perpendicular Burning Ship | id | − − + + | `−2x|y|` |
| Herz | id | + − + − | `2|x|y` |
| Celtic | abs | + − − + | `|x²−y²|`, `2xy` |
| Buffalo | abs | − − − − | `|x²−y²|`, `−2|xy|` |
| Celtic Mandelbar | abs | − + + − | `|x²−y²|`, `−2xy` |
| Perpendicular Celtic | abs | − + − + | `|x²−y²|`, `−2|x|y` |

Mit `2|x||y| = (|x| + |y|)² − x² − y²` braucht jeder Schritt **drei gleich teure Quadrate**
(K1 „V3“, das kurze Quadrat ist die billigste Operation). Im Festkomma sind alle Fehler absolut,
deshalb kostet `|x| + |y|` statt `x + y` keine Genauigkeit. Bei 3 Threads rechnen zwei Worker `x²`
und `y²`, der Hauptthread `(|x|+|y|)²`, setzt zusammen und besucht den Wert; die Worker warten aktiv
auf einen atomaren Epochenzähler (Acquire/Release). Das Ergebnis ist bitgleich zur einthreadigen
Variante. 3 Threads ab 24 Nachkomma-Limbs (≈ 1,5 kBit, K1), seit P1 ab 16 (≈ 1 kBit); seit P5-2
beliebig viele Threads, siehe 3.1.

Die übrigen Deep-Formeln (Multibrot 3–5, Tricorn 3, Burning Ship 3) laufen einthreadig:
`z³ = (x(x² − 3y²), y(3x² − y²))` (4 Produkte; bei Burning Ship 3 mit `|x|`, `|y|`),
`z⁴ = (z²)²` (6), `z⁵ = z⁴·z` (10).

**Prüfung:** `crates/fz-num/tests/vs_dashu.rs`: Produkte bitgleich (voll) bzw. ≤ exakt mit kleinem
Fehler (kurz) gegen dashu; alle zehn Vorzeichenregeln gegen einen dashu-Orbit mit 1280 Bit innerhalb der
strengen Schranke `e_{n+1} ≤ 3(2|Z_n| + e_n)e_n + δ` (die Beträge sind 1-Lipschitz; ein Vorzeichenwechsel
von σ setzt voraus, dass `x` oder `y` innerhalb von `e_n` um 0 liegt); 3 Threads = 1 Thread bitgleich.

### 3.1 Beliebig viele Threads (P5-2, `crates/fz-num/src/par.rs`)

**Warum die Aufteilung bitgleich ist.** Das kurze Festkomma-Quadrat `sqr_mag` ist ein Baum:

- unter der Mulders-Schwelle ein **gekürztes Schulbuchquadrat** `t = 2·Σ_{i<j, i+j≥c0} a_i a_j B^{i+j−c0}
  + Σ_{2i+1≥c0} a_i² B^{2i−c0}` (bei ungeradem `c0` von der Spalte `c0 − 1` nur das obere Limb),
  Ergebnis `t[g .. g+n]`;
- darüber Mulders: volles Quadrat des oberen Blocks (exakt), plus zweimal der kurze Randstreifen
  `⌊a_hi·a_lo / B^l⌋` (selbst gekürztes Schulbuchprodukt oder wieder Mulders), dazwischen
  Abschneiden (`full[k−l ..]`).

Gerundet wird nur an den Schnitten zwischen den Ebenen. Jedes **Blatt** ist eine exakte Summe
nicht negativer Teilprodukte und passt ohne Überlauf in seinen Puffer (die Summe ist ≤ `a²/B^c0`).
Ganzzahlige Addition ist assoziativ und kommutativ: Teilt man die Zeilen `i` eines Blatts auf
Threads auf, summiert jeder Thread seine Zeilen in einen eigenen Puffer und addiert ein Sammler die
Puffer, entsteht **dieselbe ganze Zahl** wie beim Schulbuch in einem Thread. Danach laufen Verdoppeln,
Diagonale und alle Schnitte wie in `mul::sqrhi_n`/`mulhi_n` (gleiche Aufteilung `mulders_split`,
gleiche Schutzspalten `g`). Das gilt für jede Threadzahl und jede Zeilenverteilung, auch wenn die
Threadzahl mitten im Orbit wechselt.

**Volle Teilquadrate per Karatsuba.** Der obere Block bei Mulders (z. B. 340 von 523 Limbs bei
33 kBit) ist ein *volles*, also exaktes Quadrat. Ein Schulbuch dafür bräuchte ≈ 74.000 Teilprodukte
je Quadrat statt ≈ 41.000 im einthreadigen Toom-3-Weg. Der Baum zerlegt es deshalb per Karatsuba
(Knuth 4.3.3): `a² = a0² + (a0² + a1² − |a0 − a1|²)·B^m + a1²·B^2m`, `m = ⌈k/2⌉`, rekursiv bis zur
Schwelle `kara_sqr` (96 Limbs bei ADX). Die Hilfszahl `|a0 − a1|` ist eine *abgeleitete Eingabe*: Jeder
Thread, der sie braucht, bildet sie selbst (O(n), parallel). Exakt ist exakt, die Wahl des Verfahrens
ändert kein Bit. Gemessen: Plan mit einem Thread 0,98 × `sqr_mag` bei 522 Limbs.

**Verteilung.** Zeilengewicht = Zeilenlänge + 12 (Aufrufkosten). Die Zeilen der drei Quadrate
(`(|x|+|y|)²` zuerst) werden in `T` zusammenhängende Stücke gleicher Last geteilt; `T` ist beliebig.
Sammler und Hauptthread bekommen weniger Zeilen (Sammeln: 0,5 je örtliches Limb, 2,5 je Limb aus dem
Cache eines anderen Kerns; Besucher: 60). Grenzen nahe einer Quadratgrenze rücken auf diese. Der
Hauptthread rechnet `(|x|+|y|)²` und bildet `s = |x| + |y|` selbst; wer sonst Zeilen von `s²` hat,
bildet sich eine eigene Kopie. So wandern weder `s` noch `s²` zwischen Kernen hin und her.

**Synchronisation.** Je Iteration eine Epoche `e`: Der Hauptthread setzt das Startsignal jedes
Arbeiters (eine Cache-Zeile je Arbeiter, Release), die Arbeiter melden `2e − 1` (Zeilen fertig, nur
wenn ein anderer Sammler wartet) und `2e` (fertig) in eigenen Zeilen. Aktives Warten ohne Zeitabfragen
in der Schleife (die Grenze ist in `pause`-Runden umgerechnet). Nach 20 µs ohne neue Epoche parken
Arbeiter (`thread::park`). Das Wecken folgt dem Dekker-Muster mit SC-Zäunen auf beiden Seiten
(C++-/Rust-Speichermodell, Herlihy/Shavit Kap. 7): Der Arbeiter setzt sein Schläferbit, Zaun, liest das
Startsignal erneut. Der Hauptthread prüft die Schläferbits beim Veröffentlichen ohne Zaun (der Zaun
hielte ihn bis zum Verwerfen der Zeile in allen Kernen an) und mit Zaun in seiner Warteschleife; so
wird kein Arbeiter vergessen. Der Besucher von `Z_n` läuft, während die Arbeiter schon `Z_{n+1}`
quadrieren (spekulativ; stoppt er, wird die Epoche verworfen, `x`, `y` bleiben `Z_n`).

**Prüfung:** `par.rs` (Tests: Plan = `Mul::sqr_mag` für n = 1 … 600, kurzes/volles Produkt,
ADX-/portable/kleine Schwellen, T = 1 … 16), `tests/par_orbit.rs` (Orbit bitgleich für T = 1 … 9 an
10 Orten, alle zehn Regeln, Mulders-Bäume, Stopps, gleichzeitige Orbits, Panik im Besucher),
`orbit.rs` (Wechsel der Threadzahl mitten im Orbit). Messung: [p5-referenz-threads.md](../messungen/p5-referenz-threads.md).

## 4. Umwandlungen

- `Fixed ↔ IBig`-Festkomma (`Location` speichert `IBig / 2^frac_bits`): Verschiebung um
  `64F − frac_bits` Bit, beim Kürzen abgeschnitten.
- `Fixed → floatexp`: die obersten 64 Bit ab dem höchsten gesetzten Bit, auf 53 Bit gerundet.
- `floatexp → Fixed`: exakt (53-Bit-Mantisse an die richtige Bitposition), Bits unter `2^(−64F)`
  abgeschnitten. Damit addiert Newton seinen floatexp-Schritt direkt auf den Festkomma-Punkt.
- floatexp in fz-num: Mantisse in [1, 2) und i64-Exponent, Normalisierung über die Exponentbits
  (K5). Austausch mit `fz_core::types::{Fexp, CFexp}`: `(m, e)` mit `|m|` in [0,5; 1) und i32.

## Quellen

- D. E. Knuth: *The Art of Computer Programming*, Bd. 2, §4.3 (Mehrfachgenauigkeit, Karatsuba).
- R. Brent, P. Zimmermann: *Modern Computer Arithmetic*, Kap. 1.3 und 3.3 (Karatsuba, Toom-Cook, kurze Produkte), <https://members.loria.fr/PZimmermann/mca/mca-cup-0.5.9.pdf>.
- M. Bodrato: *Towards Optimal Toom-Cook Multiplication for Univariate and Multivariate Polynomials in Characteristic 2 and 0*, WAIFI 2007.
- T. Mulders: *On Short Multiplications and Divisions*, AAECC 11 (2000).
- Intel: *New Instructions Supporting Large Integer Arithmetic on Intel Architecture Processors*, Whitepaper 2012.
- M. Herlihy, N. Shavit: *The Art of Multiprocessor Programming*, Kap. 7 (Spin-Locks, Wartestrategien) und 17 (Barrieren) – für Epochenzähler, Aktiv-dann-Parken (P5-2).
- ISO C++ / Rust-Referenz, Speichermodell: `fence(SeqCst)` auf beiden Seiten schließt das „store buffer“-Muster aus (Dekker) – für das Wecken geparkter Arbeiter (P5-2).
- Microsoft-Dokumentation `GetLogicalProcessorInformationEx` (`RelationProcessorCore`, `EfficiencyClass`) – physische Kerne (P5-2).
