# Herleitung: GPU-Mathebibliothek `trans.wgsl` (P4-C2, WP6)

- **Stand:** 2026-12-05
- **Code:** [`fz-gpu/src/wgsl/trans.wgsl`](../../crates/fz-gpu/src/wgsl/trans.wgsl), Prüfkernel [`fz-gpu/src/trans.rs`](../../crates/fz-gpu/src/trans.rs) (`internals::run_probe`)
- **Tests:** [`fz-gpu/tests/gpu/t_trans.rs`](../../crates/fz-gpu/tests/gpu/t_trans.rs) (`trans_f32_accuracy`, `trans_df_accuracy`, `trans_complex_accuracy`; Tabelle mit `FZ_TRANS_REPORT=1`)
- **Plan:** [tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §6 („Eigene Funktionen statt WGSL-Builtins“), §11.5 (Abnahme WP6: f32 ≤ 4 ULP, double-float ≤ 2⁻⁴⁴ relativ)
- **Clean Room:** nur Lehrbuchverfahren (Quellen unten). Kein Code aus libm/glibc, GMP/MPFR, CUDA-Mathebibliotheken oder Fraktalprogrammen gelesen. Konstanten und Reihenkoeffizienten sind aus dem eigenen Festkomma (`fz_num::pi_fixed`, `ln2_fixed`, `Elem::recip`) erzeugt (Hilfsprogramm in einem temporären Arbeitsordner, nicht im Repo; Ausgabe als Dezimal-Literale in `trans.wgsl`).

## 1. Warum eigene Funktionen

WGSL garantiert für `sin`/`cos` nur einen **absoluten** Fehler von 2⁻¹¹ auf [−π, π], für `exp`/`log` einige ULP mit Ausnahmebereichen, für die Division 2,5 ULP und für `atan2` 4096 ULP ([W3C WGSL] §15.7.4.1, Floating-Point-Primer der WebGPU-CTS). Die Delta-Formeln der transzendenten Klasse K7 brauchen dagegen **relative** Genauigkeit für kleine Argumente (`sin δ = δ·sinc δ`, `expm1 δ`, `log1p q`) und volle double-float-Genauigkeit (≈ 48 Bit) für Referenz-nahe Rechnungen. Deshalb rechnet `trans.wgsl` alles selbst, nur mit `+ − ×` (korrekt gerundet in WGSL), `fma` (falls fusioniert, sonst Dekker) und Bitoperationen.

## 2. Bausteine

| Präfix | Typ | Ziel |
|---|---|---|
| `tf_*` | f32 | ≤ 4 ULP |
| `td_*` | double-float `vec2<f32>` (hi + lo) | ≤ 2⁻⁴⁴ relativ |
| `tc_*` | komplexes double-float `TC2` (ohne Exponent) | ≤ 2⁻⁴⁴ relativ in der Norm |
| `tcd_*` | relative Funktionen eines komplexen double-float **mit Exponent** (`CD`) | ≤ 2⁻⁴⁴ relativ, jede Größenordnung |

**Fehlerfreie Transformationen** aus `arith.wgsl` (ADR 002): `two_sum`, `two_prod`, `df_add` (genaue Addition mit zwei `two_sum`), `df_mul`, `df_div` (zwei Korrekturschritte). `ONE` (1,0 aus dem Uniform) verhindert, dass der Compiler `(a + b) − a` bzw. `b·(a/b)` vereinfacht. Dazu `tf_div`: Quotient mit einem Korrekturschritt `q + (a − q·b)/b` (Rest exakt über `two_prod`), weil WGSL nur 2,5 ULP verspricht.

## 3. Argumentreduktion (Cody–Waite mit exakten Produkten)

- **sin, cos:** `x = k·π/2 + r`, `|r| ≤ π/4`, Quadrant `k mod 4`. `π/2` liegt in **vier** f32-Teilen vor (≈ 100 Bit). Die Teilprodukte `k·c₀`, `k·c₁`, `k·c₂` sind über `two_prod` **exakt**, die Abzüge laufen in double-float. Weil `x` und `k·c₀` auf derselben Größenordnung liegen und das exakte Zwischenergebnis höchstens 48 Bit braucht, ist jede Subtraktion exakt oder auf 2⁻⁴⁸ des **reduzierten** Werts gerundet ([CW], [Mu] Kap. 11: „Cody and Waite’s method“ mit mehrteiliger Konstante). Gültig für `|x| < 2²⁰` (darüber wächst der Fehler mit k; im Deep-Weg treten nur Argumente bis ≈ 10³ auf).
- **exp, expm1:** `x = k·ln 2 + r`, `|r| ≤ ln2/2`, `ln 2` in drei Teilen, genauso.
- **log:** `x = m·2^e` mit `m ∈ [1/√2, √2)` über die Exponentenbits (exakt), `ln x = e·ln 2 + 2·atanh(s)`, `s = (m − 1)/(m + 1)`, `|s| ≤ 0,1716`. `m − 1` ist exakt (Sterbenz).
- **log1p:** für `x ∈ (√½ − 1, √2 − 1)` ist `1 + x` schon reduziert: `s = x/(2 + x)` ohne Auslöschung, also relativ genau. Sonst `log(1 + x)` mit `1 + x` in double-float.
- **atan2:** `t = min/max ∈ [0, 1]`, `j = round(8t)`, `u = (t − j/8)/(1 + t·j/8)`, `|u| ≤ 1/16`; `atan t = atan(j/8) + atan u` mit einer Tabelle `atan(j/8)` in double-float; danach Oktanten (`π/2 − a`, `π − a`, Vorzeichen). Konvention wie `fz_num` (`atan2(0, x < 0) = π`).

## 4. Reihen mit Gliederzahl nach |Argument|

Taylorreihen (Muller [Mu] Kap. 3) in Horner-Form, Koeffizienten `1/n!` bzw. `1/(2n+1)` als double-float. Die Zahl der Glieder wählt eine kleine f32-Schleife: Glied n wird genommen, solange sein Beitrag `|t|^(n+1)·c_n` ≥ 2⁻⁵⁶ ist (für das Ergebnis ≈ 1). Kleine Argumente (der Regelfall im Tiefzoom: `|δ| < 2⁻³⁰`) kosten dadurch nur ein bis zwei Glieder.

| Reihe | Bereich | Glieder (höchstens) |
|---|---|---|
| `sinc r = 1 + t·Σ (−t)ⁿ/(2n+3)!`, `t = r²` | `|r| ≤ π/4` | 8 (Rest < 2⁻⁵⁴) |
| `cos r = 1 + t·Σ (−t)ⁿ/(2n+2)!` | `|r| ≤ π/4` | 8 |
| `expm1(r)/r = Σ rⁿ/(n+1)!` | `|r| ≤ ln2/2` (komplex: `|z| < ½`) | 16 bzw. 18 |
| `atanh(s)/s = Σ s²ⁿ/(2n+1)` | `|s| ≤ 0,1716` (komplex `log1pc`: `|s| ≤ ⅓`) | 16 bzw. 20 |
| `atan(u)/u = Σ (−u²)ⁿ/(2n+1)` | `|u| ≤ 1/16` | 12 |

Die f32-Fassungen nehmen feste Polynome kleineren Grades (Rest < 2⁻²⁷) und dieselbe double-float-Reduktion; das Ergebnis `r_hi` wird mit `r_lo` erster Ordnung korrigiert (`sin(r_hi + r_lo) ≈ sin r_hi + r_lo`).

## 5. Abgeleitete Funktionen ohne Auslöschung

- `expm1(x) = 2^k·expm1(r) + (2^k − 1)` (kein `e^x − 1` nahe 0, keine Auslöschung bei `k = ±1`).
- `sinh|x| = (em + em/(em + 1))/2` mit `em = expm1|x|`: relativ genau für alle x, ohne eigene Reihe; `cosh = (e + 1/e)/2`.
- `cos x − 1 = −2 sin²(x/2)` (relativ genau auch nahe `x = 2πk`).
- komplex: `sin z = sin a·cosh b + i cos a·sinh b`; `e^z − 1 = (expm1 a·cos b + (cos b − 1)) + i·e^a·sin b`; `Log z` mit Normierung durch eine Zweierpotenz (kein Über-/Unterlauf von |z|²); `Log(1 + z) = ½·log1p(2a + a² + b²) + i·atan2(b, 1 + a)`, bei `|1 + z|` klein direkt `Log(1 + z)` (dann ist `1 + a` in double-float exakt).
- relative komplexe Funktionen: `sinc z`, `sinh z / z = sinc(iz)`, `expm1c`, `log1pc = (2/(2 + z))·atanh(s)/s`, `(cos z − 1)/z² = −½·sinc²(z/2)`, `(cosh z − 1)/z² = ½·shc²(z/2)`.
- `tcd_*` (mit Exponent): für `|δ| < 2⁻²⁴` die ersten Glieder (`1 − δ²/6`, `1 + δ/2 + δ²/6`, …), wobei `δ²` unterlaufen darf; sonst über `TC2`. `tcd_exp` liefert `e^z` als CD (Mantisse + Exponent, kein Unterlauf auch bei `Re z = −10⁶`), `tcd_log` addiert den Exponenten als `e·ln 2`.

## 6. Wertebereich von double-float ohne Exponent

Gemessen und begründet: Die lo-Hälfte eines double-float liegt bis zu 2⁻²⁴ unter der hi-Hälfte, kann aber beliebig klein sein. GPUs schneiden Subnormale weg (Flush-to-Zero). Für Beträge unter ≈ 2⁻⁸⁰ sind daher nicht mehr alle 48 Bit gesichert (gemessen: `td_exp(−66)` = 2⁻⁹⁵ nur auf 2⁻³¹). **Folgerung für die Kernel:** Pixelabweichungen und alle Größen, die klein werden können, rechnen als `CD` (double-float **mit** Exponent, `arith.wgsl`), die Funktionen von `δ` über die `tcd_*`-Fassungen. `TC2`/`td_*` nur für makroskopische Werte (Beträge ≥ 2⁻⁸⁰).

## 7. Messung (RTX 3060, Vulkan, Treiber 560.94)

`cargo test -p fz-gpu --release --test gpu t_trans` (je 16.384 Zufallsargumente, Referenz f64 auf der CPU; DF-Eingaben `hi + lo` sind in f64 exakt). Größter Fehler; f32 in ULP des Ergebnisses, double-float als log2 des relativen Fehlers (komplex: in der Norm).

| Funktion | Bereich | größter Fehler |
|---|---|---:|
| `tf_sin`, `tf_cos` | `|x|` 2⁻³⁰ … 2¹³ und nahe kπ/2 | 0,98 ULP |
| `tf_exp` / `tf_expm1` / `tf_expm1c` | −87 … 88, dazu 2⁻⁴⁰ … 1 | 0,93 / 1,39 / 1,64 ULP |
| `tf_log` / `tf_log1p` / `tf_log1pc` | 2⁻¹²⁵ … 2¹²⁷, nahe 1; −0,999 … 2¹⁰⁰ | 1,74 / 1,59 / 2,35 ULP |
| `tf_atan2` | Quotienten 2⁻⁶⁰ … 2⁶⁰, alle Quadranten | 1,48 ULP |
| `tf_sinh` / `tf_cosh` | `|x|` ≤ 88, dazu 2⁻³⁰ … 1 | 2,42 / 1,12 ULP |
| `tf_sinc` / `tf_cosm1` | 2⁻³⁰ … 2⁶ | 1,41 / 2,33 ULP |
| `td_sin` / `td_cos` | `|x|` 2⁻³⁰ … 2²⁰ und nahe kπ/2 | 2⁻⁴⁷,² / 2⁻⁴⁶,⁹ |
| `td_exp` / `td_expm1` / `td_expm1c` | −87 … 88 (Ergebnis ≥ 2⁻⁸⁰), 2⁻⁶⁰ … 1 | 2⁻⁴⁷,⁹ / 2⁻⁴⁶,⁷ / 2⁻⁴⁶,³ |
| `td_log` / `td_log1p` / `td_log1pc` | 2⁻⁸⁰ … 2¹²⁰, nahe 1; −0,999 … 2¹⁰⁰ | 2⁻⁴⁶,⁵ / 2⁻⁴⁶,² / 2⁻⁴⁶,¹ |
| `td_atan2` | Quotienten 2⁻⁸⁰ … 2⁸⁰ | 2⁻⁴⁶,⁴ |
| `td_sinh` / `td_cosh` | `|x|` ≤ 88, 2⁻⁶⁰ … 1 | 2⁻⁴⁶,³ / 2⁻⁴⁷,² |
| `td_sinc` / `td_cosm1` | 2⁻⁶⁰ … 2⁶ | 2⁻⁴⁶,⁸ / 2⁻⁴⁶,⁰ |
| `tc_sin`, `tc_cos` | `|Re|` ≤ 20, `|Im|` ≤ 40 | 2⁻⁴⁶,⁴ / 2⁻⁴⁶,⁵ |
| `tc_sinh`, `tc_cosh` | `|Re|` ≤ 40, `|Im|` ≤ 20 | 2⁻⁴⁶,² / 2⁻⁴⁶,³ |
| `tc_exp` / `tc_expm1` | `Re` −80 … 80 / `|z|` 2⁻⁴⁰ … 8 | 2⁻⁴⁶,³ / 2⁻⁴⁵,⁸ |
| `tc_log` / `tc_log1p` / `tc_log1pc` | `|z|` 2⁻⁸⁰ … 2¹⁰⁰ / 2⁻⁴⁰ … 64 | 2⁻⁴⁷,⁰ / 2⁻⁴⁶,¹ / 2⁻⁴⁵,⁸ |
| `tc_sinc`, `tc_shc`, `tc_expm1c`, `tc_cosm1c` | `|z|` 2⁻⁴⁰ … 8 | 2⁻⁴⁶,⁰ / 2⁻⁴⁶,² / 2⁻⁴⁶,¹ / 2⁻⁴⁴,⁹ |
| `tcd_sinc`, `tcd_shc`, `tcd_expm1c`, `tcd_log1pc`, `tcd_cosm1c`, `tcd_coshm1c` | `|δ|` = 2⁻²⁰⁰ … 4 | 2⁻⁴⁶,⁶ / 2⁻⁴⁶,³ / 2⁻⁴⁶,⁵ / 2⁻⁴⁵,⁹ / 2⁻⁴⁵,⁸ / 2⁻⁴⁵,⁴ |

**Abnahme WP6 erfüllt:** f32 höchstens 2,4 ULP (Ziel 4), double-float höchstens 2⁻⁴⁴,⁹ (Ziel 2⁻⁴⁴) auf dem genutzten Bereich. Die Grenzwerte sind exakt (`sinc(2⁻²⁰⁰) = 1`, `expm1c(0) = 1`).

**AMD-iGPU** (Radeon des Ryzen 7 5700G, `FZ_TEST_GPU=AMD`): siehe [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §7 (Kompatibilitätslauf).

## 8. Grenzen

- `sin`/`cos` reduzieren genau bis `|x| < 2²⁰`; darüber wächst der absolute Fehler etwa wie `|x|·2⁻⁷⁰`.
- `TC2`/`td_*` ohne Exponent: volle Genauigkeit nur für Beträge ≥ 2⁻⁸⁰ und ≤ 2¹²⁷ (Überlauf liefert ±inf; f32-Funktionen liefern statt inf den größten endlichen Wert `TR_BIG`, weil WGSL-Konstanten nicht unendlich sein dürfen).
- Kosten: ein double-float-`sin`/`cos` mit voller Reihe ≈ 400–600 f32-Operationen; im Tiefzoom sind die Argumente der relativen Funktionen klein und brauchen 1–3 Glieder.

## Quellen

- **[Mu]** J.-M. Muller: *Elementary Functions: Algorithms and Implementation*, 3. Aufl., Birkhäuser 2016 (Kap. 3 Polynome, Kap. 11 Argumentreduktion, Cody–Waite).
- **[CW]** W. J. Cody, W. Waite: *Software Manual for the Elementary Functions*, Prentice-Hall 1980 (Reduktion mit zweiteiliger Konstante).
- **[Dek]** T. J. Dekker: *A floating-point technique for extending the available precision*, Numer. Math. 18 (1971) 224–242 (`two_prod` ohne fma, double-float).
- **[JMP]** M. Joldes, J.-M. Muller, V. Popescu: *Tight and rigorous error bounds for basic building blocks of double-word arithmetic*, ACM TOMS 44(2), 2017 (Fehlerschranken der double-float-Addition und -Multiplikation).
- **[W3C WGSL]** W3C: *WebGPU Shading Language*, §15.7.4.1 „Accuracy of Concrete Floating Point Expressions“.
