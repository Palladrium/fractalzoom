# K1: eigener Festkomma-Bignum für Referenzorbits

Wegwerf-Prototyp zur Frage **K1** aus dem [Recherchebericht](<../../docs/reports/Fraktal Deep Zoom Grundlagen.md>): Wie schnell ist ein selbst gebauter Festkomma-Bignum in Rust im Vergleich zu dashu und GMP? Das Ergebnis entscheidet **E3** in [ADR 001](../../docs/entscheidungen/001-grundarchitektur.md). Die Messergebnisse stehen in [docs/messungen/k1-bignum.md](../../docs/messungen/k1-bignum.md).

## Schnellstart

```powershell
cargo test --release                 # Korrektheit (BMI2/ADX-Kern, falls die CPU ihn hat)
$env:K1_NO_ASM=1; cargo test --release; Remove-Item Env:K1_NO_ASM   # dasselbe mit portablem Code
cargo run --release -- bench         # alle Messungen, Markdown-Tabellen auf stdout (~3-5 min)
cargo run --release -- bench --quick # Kurzfassung (~1 min)
cargo run --release -- tune          # Schwellen-Sweeps für den aktiven Kern
cargo run --release -- report target/bench_raw_1.txt target/bench_raw_2.txt   # mehrere Läufe zusammenführen (Minimum je Wert)
cargo run --release -- orbit --zoom 3000 --iters 100000 --mt   # ein Orbit, Zeit und Z_n
```

`bench` misst nacheinander drei Varianten und die GMP-Messlatte:

1. **Rust generisch:** portabler u128-Code, Standardziel x86-64 (`K1_NO_ASM=1`), dazu dashu,
2. **ADX:** derselbe generische Build, aber mit dem BMI2/ADX-Assemblerkern per Laufzeitweiche, dazu die Crossover-Tabelle 1 Thread gegen 3 Threads,
3. **Rust native:** der portable Code, gebaut mit `RUSTFLAGS=-C target-cpu=native` in `target/native` (baut `bench` selbst),
4. **GMP:** `bench_gmp.py` mit dem Python aus `examples/python-perturbation/.venv` (gmpy2), Aufruf mit `-I`.

Rohwerte landen in `target/bench_raw.txt` (vor dem nächsten Lauf umbenennen, wenn mehrere Läufe mit `report` zusammengeführt werden sollen). GMP allein:

```powershell
..\..\examples\python-perturbation\.venv\Scripts\python.exe -I bench_gmp.py          # Tabelle
..\..\examples\python-perturbation\.venv\Scripts\python.exe -I bench_gmp.py --check  # Z_n bei 1e1000 zum Abgleich
```

**CPU-Last:** `.cargo/config.toml` begrenzt Builds auf 8 Jobs. Die Benchmarks nutzen höchstens 3 Threads. Für endgültige Zahlen `bench` auf einem ruhigen System laufen lassen, nicht parallel zu anderen Builds.

## Zahlformat

`Fixed { neg, mag }` ist Vorzeichen-Betrag-Festkomma: Wert = ±`mag` / 2^(64·F). `mag` hat F+1 Limbs (u64, little-endian). Limb F ist der ganzzahlige Teil (|x| < 2^64; der Orbit braucht |x| < 4). F folgt aus der Zoomtiefe: Bits ≈ log2(Zoom) + 64, also F = 53 bei 1e1000, 157 bei 1e3000 und 521 bei 1e10000 (`frac_limbs_for_zoom_log10`).

Operationen: `add`/`sub` (auch in place, Vorzeichen-Betrag), `shl1`, `mul_small`, `cmp_abs`, `Mul::mul`/`Mul::sqr` (ein `Mul` pro Thread hält allen Arbeitsspeicher, keine Allokation im heißen Pfad), `to_f64`, `to_floatexp` (f64-Mantisse in [1,2) und i64-Exponent), `approx_f64` (nur oberste zwei Limbs, für den Fluchttest) und `parse` (Dezimalstring, auch mit Exponent).

### Rundung und Fehler

Alles schneidet ab, also Rundung zum Betrag hin nach unten. 1 ulp = 2^(−64F).

| Operation | Fehler |
|---|---|
| add, sub, shl1, mul_small | exakt (Überlauf des Ganzzahl-Limbs nur per `debug_assert` geprüft) |
| mul/sqr, Modus „voll“ | < 1 ulp (exaktes 2n-Limb-Produkt, dann abgeschnitten) |
| mul/sqr, Modus „kurz“, Schulbuch | < 2 ulp (zwei Schutzspalten unterhalb der Ergebnisposition) |
| mul/sqr, Modus „kurz“, Mulders | wenige ulp, wächst langsam mit der Rekursionstiefe: gemessen bis 100k Bit max. 14 ulp (portable Schwellen) bzw. 7 ulp (ADX-Schwellen), mit künstlich kleinen Schwellen (Mulders ab 10 Limbs, β = 0,5) bis 257 ulp (Test `mul_sqr_add_vs_dashu`) |
| parse | < 1,12 ulp |

Der Fehler ist einseitig: Der berechnete Betrag ist nie größer als der exakte. Bei 64 Bit Reserve über log2(Zoom) spielen ein paar ulp keine Rolle. Entscheidend ist die Fehlerverstärkung im Orbit selbst (siehe Test unten).

## Algorithmen (Clean Room)

Quellen sind nur Lehrbuch und Fachartikel: Knuth TAOCP Bd. 2 §4.3, Brent/Zimmermann *Modern Computer Arithmetic* (Karatsuba, Toom-Cook, Abschnitt 3.3 kurze Produkte), Bodrato 2007 (Interpolationsfolge Toom-3), Mulders 2000 (kurzes Produkt), Intel-Whitepaper 2012 zu MULX/ADCX/ADOX. Code aus GMP, MPFR, FLINT oder malachite wurde nicht gelesen. Von dashu wurden nur die öffentliche API und die Schwellenkonstanten angesehen.

- **`limbs.rs`:** Grundkerne auf Limb-Slices. Das Schulbuch-Produkt nutzt u128 und, im portablen Pfad, einen Zwei-Zeilen-Kern (`addmul_2`). Die **Quadrierung** berechnet die Nebendiagonale einmal, verdoppelt per Shift und addiert die Diagonale (≈ halbe Teilprodukte). Dazu kommen **gekürzte Schulbuch-Produkte** für Festkomma (`mul_short_basecase`, `sqr_short_basecase`): nur die Spalten ab F−2.
- **ADX-Kern (`limbs::adx::addmul_1`):** Inline-Assembler mit `mulx` und zwei unabhängigen Übertragsketten (`adcx` über CF, `adox` über OF), 4-fach entrollt. Die Schleife steuern nur `lea`/`jrcxz`, die die Flags nicht verändern. Die Wahl fällt zur Laufzeit (`is_x86_feature_detected!("bmi2")` und `("adx")`, einmal zwischengespeichert). `K1_NO_ASM=1` erzwingt den portablen Code. So funktioniert die Laufzeitweiche, die ein ausgeliefertes Programm braucht: ein generischer Build mit schnellem Pfad für alle CPUs seit Intel Broadwell bzw. AMD Zen 1.
- **`mul.rs`:** Karatsuba in der subtraktiven Variante, also |a0−a1|·|b0−b1| mit Vorzeichen, für Produkt und Quadrat. **Toom-3** mit den Punkten 0, 1, −1, −2, ∞ und Bodratos Interpolation; Zwischenwerte als Vorzeichen-Betrag, exakte Division durch 3 per Inversem mod 2^64. **Mulders' kurzes Produkt** für die obere Hälfte: k = ⌈β·n⌉ Limbs als volles Produkt, die beiden Randstreifen rekursiv kurz. Bei der Quadrierung ist es nur ein Randstreifen, der doppelt addiert wird.
- **Schwellen** (`Params`, je Kern eigene Werte, `tune` misst sie, Stand vorläufig):

  | | Karatsuba mul/sqr | Toom-3 mul/sqr | Mulders mul/sqr | β |
  |---|---|---|---|---|
  | portabel | 24 / 32 Limbs | 160 / 200 | 64 / 100 | 0,70 |
  | ADX | 48 / 64 | 200 / 256 | 200 / 280 | 0,65 |

- **Festkomma-Produkt (`fixed::Mul`):** Modus `Short` (Standard) nutzt unterhalb der Mulders-Schwelle das gekürzte Schulbuch, darüber Mulders auf den um ein Null-Limb erweiterten Operanden. Modus `Full` bildet das volle Produkt und schneidet ab.

## Referenzorbit (`orbit.rs`)

Z_{n+1} = Z_n² + C mit Z_0 = 0, drei Formeln für die drei reellen Produkte:

- **V1:** x², y², x·y (2 Quadrate + 1 Produkt),
- **V2:** (x+y)(x−y), x·y (2 Produkte),
- **V3:** x², y², (x+y)²; 2xy = (x+y)² − x² − y² (3 Quadrate, gleich teure Teilaufgaben).

`reference_orbit` rechnet einthreadig (`Stepper` macht einen Schritt), speichert jede Iteration als floatexp-Paar und prüft |Z| > R über `approx_f64`. `reference_orbit_mt` verteilt die Produkte einer Iteration auf den Hauptthread und 2 Worker (V2: 1 Worker). Die Worker warten aktiv (spin) auf einen atomaren Epochenzähler; Hauptthread und Worker synchronisieren mit Acquire/Release, ohne Betriebssystem-Schlaf im heißen Pfad. Das Ergebnis ist bitgleich zur einthreadigen Variante (Test).

## Tests

- `limbs`/`mul` (Unit-Tests): Schulbuch gegen naive Referenz, Karatsuba/Toom-3 gegen Schulbuch (bis 500 Limbs, auch Extremwerte 0xFF…), ADX-Kern gegen portablen Kern, Fehlerschranke der kurzen Produkte.
- `tests/vs_dashu.rs`:
  - `mul_sqr_add_vs_dashu`: Zufallswerte mit 1 bis 1563 Nachkomma-Limbs und vier Parametersätzen. add/sub und der Modus „voll“ müssen bitgleich zu dashu sein (Produkt + Abschneiden). Der Modus „kurz“ muss ≤ exakt sein, mit Fehler ≤ 64 + 2F ulp; das Maximum wird ausgegeben.
  - `parse_error_bound`: exakte Prüfung mit dashu: 0 ≤ D·2^(64F) − mag·10^m < 1,12·10^m.
  - `orbit_vs_dashu_high_precision`: Orbit von C = −0,7436438870…+0,1318259042…i über 10.000 Iterationen bei 192, 256 und 960 Bit gegen einen dashu-Orbit mit 2560 Bit. Geprüft wird gegen eine strenge laufende Schranke e_{n+1} = (2|Z_n| + e_n)·e_n + δ (δ = Rundung pro Schritt + Fehler von C).
  - `mt_orbit_equals_single_thread`: alle Formeln und Modi, bitgleich.
  - `orbit_matches_dashu_orbit_low_bits`: 2000 Iterationen bei 1e1000-Präzision gegen dashu-Festkomma.
- Abgleich mit GMP: `bench_gmp.py --check` und `cargo run --release -- orbit --zoom 1000 --iters 10001 --formula v1` geben für Z_1 bis Z_10000 dieselben 17 Ziffern aus.

## Abhängigkeiten

| Crate | Lizenz | Zweck |
|---|---|---|
| dashu-int, dashu-float 0.6.2 | MIT OR Apache-2.0 | Vergleich und Testreferenz |
| dashu-base, cfg-if, static_assertions | MIT OR Apache-2.0 | transitiv |
| num-modular, num-order | Apache-2.0 | transitiv |

Die Zahlarithmetik des Prototyps braucht keine Fremd-Crate; dashu dient nur als Messlatte und Testreferenz. GMP läuft ausschließlich extern über gmpy2 im Python-venv und ist nicht Teil des Crates (R4).
