# Herleitung: Elementarfunktionen in Festkomma und floatexp (P4, WP1/WP2)

- **Stand:** 2026-12-05
- **Code:** [`fz-num/src/elem.rs`](../../crates/fz-num/src/elem.rs) (reell, Arbeitsbereich `Elem`), [`fz-num/src/cfixed.rs`](../../crates/fz-num/src/cfixed.rs) (komplex, `CFixed`, Polynom-Nullstellen), [`fz-num/src/floatexp_fn.rs`](../../crates/fz-num/src/floatexp_fn.rs) (Trait `RealFn` für f64 und floatexp)
- **Tests:** [`fz-num/tests/elem.rs`](../../crates/fz-num/tests/elem.rs), [`fz-num/tests/floatexp_fn.rs`](../../crates/fz-num/tests/floatexp_fn.rs)
- **Messung:** [p4-elementar.md](../messungen/p4-elementar.md)
- **Plan:** [tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §3 (Operationen und Kosten), §6 (Zahlentypen), §11 (WP1, WP2)
- **Clean Room:** nur Bücher und Fachartikel (Quellen am Ende). Kein Code aus GMP, MPFR, FLINT/Arb, MPC, malachite oder Fraktalprogrammen gelesen. dashu-float (MIT/Apache) dient nur über seine öffentliche Schnittstelle als Testreferenz.

## 1. Zahlformat, Arbeitspräzision, Fehlermaß

`Fixed` ist Festkomma mit `F` Nachkomma-Limbs und einem Ganzzahl-Limb: `x = ±M/2^(64F)`, `|x| < 2^64` ([bignum.md](bignum.md) §1). Alle Operationen schneiden ab.

- **Schutz-Limb:** Ein Arbeitsbereich `Elem` für die Zielpräzision F rechnet intern mit `w = F + 1` Nachkomma-Limbs und schneidet erst das Ergebnis auf F ab. 64 Schutzbits decken alle internen Rundungen (kurze Produkte bis 14 ulp, Reihen, Newton) und die Fehlerverstärkung der Halbierungsverfahren (bis 2^48, §4) ab.
- **Fehlermaß der Abnahme:** `|ŷ − y| ≤ 2^(−64F+8)·max(1, |y|)`. Festkomma hat für `|y| < 1` nur absolute Genauigkeit. Das passt zur Kondition: Ein absoluter Eingabefehler ε ändert `e^x` um `|e^x|·ε`, `sin x` um höchstens ε. Für große Ergebnisse (`e^40`, Kehrwert kleiner Zahlen) ist der Fehler relativ.
- **Normierung mit Zweierpotenzen:** Kehrwert, Division, Wurzel, ln und atan2 schieben ihre Argumente exakt (bzw. mit 64 Schutzbits) auf `[1/2, 1)` oder `[1/4, 1)` und schieben das Ergebnis zurück. So bleibt die relative Genauigkeit auch für sehr kleine oder große Argumente erhalten.
- **Überlauf:** Ergebnisse ≥ 2^63 liefern `None`. `exp_parts`/`cexp_parts` geben `e^x = m·2^k` mit `m ∈ [0,7; 1,42]` zurück und haben keine Grenze außer `|x| < 4·10^18`.

## 2. Newton mit Präzisionsverdopplung (Kehrwert, Wurzeln, ln, atan2)

**Präzisionsfolge (eigen):** Ein Newton-Schritt bei `f` Limbs liefert aus `a` richtigen Bits `min(2a, 64f − 8)` Bit. Rückwärts vom Ziel `b_K = 64w − 8`: Schritt k läuft bei `f_k = ⌈(b_k + 8)/64⌉` Limbs und braucht `b_(k−1) = b_k/2 + 4` Bit als Eingang. Die Folge endet, sobald der f64-Startwert reicht (48 Bit). Beispiel w = 55: 2, 2, 4, 8, 14, 28, 55 Limbs.

**Iterationen** (Brent–Zimmermann [MCA] Kap. 3.4–3.5, Muller [Mu] Kap. 2):

| Größe | Iteration | Fehler danach |
|---|---|---|
| `1/m`, m ∈ [½, 1) | `y ← y + y·(1 − m·y)` | `e² ` |
| `1/√m`, m ∈ [¼, 1) | `y ← y + y·(1 − m·y²)/2` | `≈ 1,5·e²` |
| `ln m`, m ∈ [1/√2, √2) | `y ← y + m·e^(−y) − 1` | `≈ e²/2` |
| `atan2(y, x)` | `θ ← θ + (y·cos θ − x·sin θ)/r` | `≈ e³/6` |

- **Kleine Korrektur billig (eigen):** Der Faktor `1 − m·y` (bzw. `y cos θ − x sin θ`) hat nach dem Schritt bei halber Präzision ≈ 32f führende Null-Bits. `mul_tiny` multipliziert ihn ohne diese Null-Limbs: Mit `z` führenden Null-Limbs ist `t·2^(64z)` bei `f − z` Limbs dieselbe Limb-Folge; das Produkt kostet `M(f − z)`, der Fehler bleibt ein paar ulp. Ein Newton-Schritt kostet so `M(f) + M(f/2)` statt `2 M(f)`.
- **Division und Wurzel nach Karp–Markstein** [KM]: Der Kehrwert `y ≈ 1/b` bzw. `y ≈ 1/√a` wird nur bis zur vorletzten Stufe (≈ halbe Präzision) gerechnet. Dann
  ```
  q₀ = a·y,  q = q₀ + y·(a − b·q₀)          (Division)
  s₀ = a·y,  s = s₀ + y·(a − s₀²)/2         (Wurzel)
  ```
  Der letzte Schritt braucht nur ein volles Produkt (bzw. Quadrat) und zwei halbe. Gemessen: Kehrwert 2,0–3,6 M(n), Division 3,0–4,9, Wurzel 2,9–5,1 bei 3,4–33 kBit.
- **atan2:** `x cos θ + y sin θ = r·cos(θ* − θ) = r·(1 − O(δ²))`. Deshalb genügt `1/r = 1/√(x² + y²)` einmal bei halber Präzision für alle Schritte (eigen). Der Hauptwert liegt in (−π, π]: `atan2(0, x < 0) = π`, `atan2(0, 0) = 0` (Festkomma kennt kein −0).

## 3. Reihen: Rechteckzerlegung mit ganzzahligen Gruppenkoeffizienten

Gesucht ist `S = Σ_{i<N} σ^i·v^i / d_i` mit `d_i = Π_{t≤i} q(t)` und kleinen Ganzzahlen `q(t)`; `σ = −1` bei alternierenden Reihen. Für exp gilt `q(t) = t`, für sin in `v = u²`: `q(t) = 2t(2t + 1)`.

**Rechteckzerlegung** (Paterson–Stockmeyer [PS], „rectangular splitting“ bei Smith [Sm] und Johansson [Jo]): Mit vorab berechneten Potenzen `v, v², …, v^m` (m − 1 Produkte) läuft Horner über Gruppen von höchstens m Gliedern. Nur der Übergang zwischen Gruppen braucht ein volles Produkt, innerhalb der Gruppe genügen Produkte „Festkomma × Ganzzahl“ (O(n)).

**Ganzzahlige Gruppenkoeffizienten (eigene Herleitung):** Für die Gruppe `[s, e)` mit `g = e − s` Gliedern sei `R_s = Σ_{i≥s} σ^(i−s) v^(i−s) d_s/d_i` der normierte Rest. Mit `D = Π_{t=s+1}^{e} q(t)` gilt
```
R_s · D = Σ_{j=0}^{g−1} σ^j·v^j·c_j  +  σ^g·v^g·R_e,      c_j = Π_{t=s+j+1}^{e} q(t)  (ganz)
```
und `S = R_0`. Die `c_j` und D sind ganz; die Gruppe ist so gewählt, dass D in **zwei** Faktoren unter 2^62 zerfällt (Koeffizienten bis 2^124, Division als zwei Durchläufe `⌊⌊a/d₁⌋/d₂⌋ = ⌊a/(d₁d₂)⌋`). Pro Glied kostet das ein bis zwei `addmul_1`-Durchläufe, pro Gruppe ein Produkt und zwei Divisionen durch ein Limb (Maschinenbefehl `div`, Rest kleiner als der Divisor).

**Abnehmende Präzision (eigen, Idee nach [MCA] §4.4 und [Jo]):** Glied s hat das Gewicht `2^(−W_s)` mit `W_s = s·log2(1/v) + log2 d_s`. Die Gruppe ab s wird deshalb nur mit `f_s = w − ⌊(W_s − 24)/64⌋` Limbs gerechnet (die unteren Limbs der Potenzen fallen weg, die Sicht ist ein Teilstück desselben Speichers). Ihr Fehler wirkt mit dem Gewicht `2^(−W_s)`, also unter `2^(−64w−16)`. Das Produkt `v^g·R_e` nutzt zusätzlich die führenden Null-Limbs von `v^g` wie `mul_tiny`. `log2 q` wird über eine Sehne nach unten abgeschätzt; das gibt höchstens ein Glied zu viel, nie zu wenig.

**Gliederzahl:** kleinstes N mit `W_N ≥ 64w + 24`. **Potenzen:** `m = √(c_m·N)`, mit `c_m` leicht fallend in der Präzision (Messung: bei 0,5 kBit lohnen mehr Potenzen, bei 33 kBit weniger, weil die verjüngten Gruppen billig sind).

## 4. exp

1. **Reduktion:** `k = round(x/ln 2)`, `r = x − k·ln 2` mit `ln 2` bei `w + 1` Limbs (Fehler `|k|·2^(−64(w+1)) < 2^(−64w)`), `|r| ≤ ln 2/2`.
2. **Halbierung:** `u = r/2^J` mit `J = ⌈c_j·p^(1/3) + log2|r|⌉`, also `|u| ≈ 2^(−c_j p^(1/3))` (p = Bits). Das Verhältnis aus Reihengliedern (~√N Produkte) und Quadraten (J) ergibt das Optimum bei `J ∝ p^(1/3)` ([MCA] §4.4.1).
3. **Reihe** `Σ u^i/i!` nach §3, alternierend für `u < 0`.
4. **J Quadrate.** Der relative Fehler verdoppelt sich je Quadrat; mit J ≤ 48 bleibt er unter `2^(−64w+48+4)`, also unter dem Schutz-Limb.

**Tabellenreduktion (nach Johansson [Jo], eigene Ausführung):** Nach 16 Aufrufen bei voller Präzision (Parameter `tab_after`) legt `Elem` die Tabellen `e^(k/2^8)` (|k| ≤ 90) und `e^(k/2^16)` (|k| ≤ 128) an, jeweils durch fortgesetztes Multiplizieren mit `e^(±2^(−8))` bzw. `e^(±2^(−16))` (≤ 128 Produkte, Fehler ≤ 2^11 interne ulp). Dann ist `r = a/2^8 + b/2^16 + t` mit `|t| ≤ 2^(−17)` (die Brüche sind exakt), `e^r = T₁[a]·T₂[b]·e^t`: zwei Produkte ersetzen 16 Quadrate und verkürzen die Reihe. Aufbau ≈ 440 M(n), Speicher ≈ 440·(F + 2)·8 Byte.

**Nicht gewählt:**
- **Binäres Aufspalten mit „bit-burst“** [Br76], [MCA] §4.9: asymptotisch O(M(n) log² n), lohnt laut Literatur erst weit über 10⁴–10⁵ Bit und braucht unbalancierte Ganzzahlprodukte, die `fz-num` nicht hat. Bis 33 kBit nicht nötig (Messung: exp 27–59 M(n)).
- **Newton für exp über ln:** teurer, weil ln selbst über exp läuft.

## 5. sin und cos

1. **Reduktion mod π/2:** `k = round(x/(π/2))`, `r = x − k·π/2` mit π bei `w + 1` Limbs; `|x|` bis `4·10^18` (dann `|k| < 2^62`, Fehler `< 2^(−64w)`).
2. **Halbierung** `u = r/2^J` wie bei exp; **Reihe für sin** in `v = u²` (alternierend), `sin u = u·Σ (−v)^k/(2k+1)!`.
3. **cos aus sin (eigen):** `cos u = √(1 − sin² u)`. Für kleines u ist `1 − s²` nahe 1, die Wurzel absolut gut konditioniert (Ableitung `−s/c`, |s| ≪ 1). Eine Wurzel (≈ 4–5 M) ist billiger als die zweite Reihe (gemessen ≈ 12–15 M bei 3,4 kBit). Umgekehrt (sin aus cos) wäre falsch: `√(1 − c²)` verliert bei kleinem Winkel `log2(1/s)` Bit.
4. **J Verdopplungen mit zwei Quadraten (eigen):** `sin 2t = (s + c)² − 1`, `cos 2t = 1 − 2s²` (beide nutzen `s² + c² = 1`). Weicht `s² + c²` um η von 1 ab, so ist danach `η' = 4s(s + c)·η + Rundung`. Da s sich je Schritt verdoppelt und am Ende ≤ sin(π/4) ist, bleibt das Produkt der Faktoren beschränkt (≈ 8); der Winkelfehler verdoppelt sich wie bei exp und liegt im Schutz-Limb.
5. **Quadrant** aus `k mod 4`.

**Tabellen:** `(cos, sin)(k/2^8)` für 0 ≤ k ≤ 202 und `(k/2^16)` für 0 ≤ k ≤ 128, aufgebaut durch fortgesetzte Drehung (komplexes Produkt mit 3 Multiplikationen). Winkeladdition `r = a/2^8 + b/2^16 + t` als zwei komplexe Produkte (6 M) statt 16 Verdopplungen (≈ 21 M); negative a, b über `sin(−a) = −sin a`. Aufbau ≈ 1000 M(n).

## 6. ln

Newton auf exp (§2) mit Normierung `x = m·2^s`, `m ∈ [1/√2, √2)`, `ln x = ln m + s·ln 2`. Kosten ≈ `E(n) + E(n/2) + …` ≈ 1,6–1,8 exp (gemessen).

**AGM verworfen (eigen, für Festkomma):** `ln x ≈ π/(2·AGM(1, 4/s)) − m ln 2` mit `s = x·2^m > 2^(p/2)` [Br76], [MCA] §4.8.2. Im Festkomma ist `4/s ≈ 2^(−p/2)` nur auf p/2 Bit genau; die AGM braucht ihn aber relativ genau. Man müsste mit 1,5·p Bit rechnen (≈ 1,9-mal teurere Produkte), ≈ 15 AGM-Schritte mit je einer Wurzel: bei 3,4 kBit geschätzt ≈ 100 M(n) gegen gemessen 54–61 M(n) für Newton. Ein Gleitkomma-Bignum würde das ändern, `fz-num` hat keinen.

## 7. sinh, cosh

`e = e^|x|` (§4), `1/e` per Kehrwert, `cosh = (e + 1/e)/2`, `sinh = ±(e − 1/e)/2`. Für kleine x ist `e − 1/e` absolut genau (Festkomma). Überlauf ab `|x| > 62·ln 2 ≈ 43` → `None`.

**Hinweis für WP3:** Die Fluchtgrenzen der K7-Formeln (Sinus `|Im z| > 50`, Exponential `Re z > 50`, cosh `|Re z| > 50`) liegen über `ln 2^63 ≈ 43,7`. `Fixed` (|x| < 2^64) kann `e^50` nicht darstellen. Lösungen: Flucht schon bei 43 prüfen (Ergebnis gleich, weil der nächste Schritt sicher flieht), oder `exp_parts`/`cexp_parts` (Mantisse + Exponent) und den Wert als floatexp speichern.

## 8. π und ln 2

- **π** nach Machin: `π = 16·arctan(1/5) − 4·arctan(1/239)`.
- **ln 2** nach der Machin-artigen Formel `ln 2 = 18·artanh(1/26) − 2·artanh(1/4801) + 8·artanh(1/8749)` (numerisch nachgeprüft, Test gegen dashu-float).
- Je Glied zwei Divisionen durch kleine Ganzzahlen (`m²`, `2k + 1`); die Divisionen beginnen beim höchsten Limb ≠ 0, werden also mit fallenden Gliedern kürzer. Ein Schutz-Limb deckt die ≈ 0,28·64F abgeschnittenen Glieder.
- **Zwischenspeicher:** global (Mutex) die höchste bisher berechnete Präzision (mit 25 % Vorrat); kürzere Präzisionen durch Abschneiden (Fehler < 2 ulp). Jeder `Elem` hält eine Kopie bei `F + 2` Limbs.

## 9. Komplexe Funktionen (`CFixed`)

Hauptzweige wie [formeln.md](../spec/formeln.md): `Log z = ln|z| + i·Arg z`, `Arg ∈ (−π, π]`, Schnitt auf der negativen reellen Achse mit `Arg = +π` dort.

| Funktion | Formel | Kosten (3,4 kBit, gemessen) |
|---|---|---|
| `cmul` | Gauß: `k₁ = c(a+b)`, `k₂ = a(d−c)`, `k₃ = b(c+d)`, `Re = k₁ − k₃`, `Im = k₁ + k₂` | 3,6 M |
| `csqr` | `(a+b)(a−b) + 2iab` | 2 M |
| `cdiv` | beide Operanden auf max(\|Re\|, \|Im\|) ∈ [½, 1) normiert, q = a·conj(b)·(1/\|b\|²) | 11 M |
| `csqrt` | normiert mit gerader Zweierpotenz; t = √((\|z\| + \|x\|)/2); x ≥ 0: (t, y/(2t)), sonst (\|y\|/(2t), ±t) mit + für y = 0 (stabil, ohne Auslöschung) | 14 M |
| `cexp` | `e^x·(cos y + i sin y)` | 62–80 M |
| `clog` | ln\|z\| = ½·ln(x'² + y'²) + s·ln 2 nach Normierung, `Arg = atan2` | 134–154 M |
| `csin`, `ccos` | `sin x cosh y + i cos x sinh y`, `cos x cosh y − i sin x sinh y` (zusammen) | 67–86 M |
| `csinh`, `ccosh` | `sinh x cos y + i cosh x sin y`, `cosh x cos y + i sinh x sin y` | wie `csin` |
| `cpow_real`, `cpow` | `exp(e·Log z)`, `0^e = 0` | 202–237 M |
| `cpow_f64(z, 1,5)` | `z·√z` — gleicher Zweig, denn `Log z + ½ Log z = 1,5·Log z` exakt | 18 M |

**Polynom-Nullstellen (Sonderpunkte, §3 des Plans):** `poly_roots_f64` bestimmt alle Nullstellen in f64 (Weierstraß/Durand–Kerner [DK], Startkreis aus der Cauchy-Schranke, danach zwei Newton-Schritte). `Elem::poly_root` verfeinert eine einfache Nullstelle per Newton (`z ← z − p(z)/p'(z)`, Horner für p und p') mit Präzisionsverdopplung und drei Schlussschritten bei voller Präzision. Bei mehrfachen Nullstellen konvergiert Newton nur linear; dann `None` (Aufrufer: Deflation oder die mehrfache Nullstelle analytisch).

## 10. WP2: Funktionen für f64 und floatexp

`RealFn: Real` ergänzt sin, cos, sinh, cosh, exp, ln, expm1, log1p, atan2 sowie die **relativen Funktionen** `sinc = sin x/x`, `expm1c = expm1(x)/x`, `log1pc = log1p(x)/x` und `cosm1 = cos x − 1 = −2 sin²(x/2)`. Sie liefern die Faktoren der Delta-Algebra ([tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §2.1) mit voller relativer Genauigkeit: `sin δ = δ·sinc δ`, `−2 sin²(δ/2) = cosm1 δ`, `expm1(δ) = δ·expm1c δ`.

- **f64:** `std` (`exp_m1`, `ln_1p` sind dort genau). Für |x| < 2^(−8) laufen sinc, expm1c, log1pc über die Taylorreihe (Glieder bis x⁶ bzw. x⁷; Restglied < 2^(−60)), sonst als Quotient. `cosm1` immer als `−2 sin²(x/2)`.
- **floatexp, Argument im f64-Bereich** (Exponent in [−1020, 1020]): über f64, ln dort direkt in f64 (sonst Auslöschung in `ln m + e·ln 2` nahe 1); `cosm1` für |x| < 10^(−150) als `−x²/2` im floatexp (x² würde in f64 unterlaufen).
- **winzige Argumente** (Exponent < −1020): führende Reihenglieder, deren Rest unter jeder Rundung liegt: `sin x = sinh x = expm1 x = log1p x = x`, `cos = cosh = exp = 1`, `sinc = expm1c = log1pc = 1` (exakt, als `1 ∓ x²/6` usw. gerechnet), `cosm1 = −x²/2` (exakt darstellbar, z. B. `cosm1(2^(−5000)) = −2^(−10001)`), `ln x = ln m + e·ln 2`.
- **große Argumente:** `exp` mit Cody–Waite-Reduktion [CW] (`ln 2` in zwei Teilen, der hohe mit Null-Bits am Ende) und Ergebnis-Exponent im i64 bis `|x| < 10^12`; `ln x = ln m + e·ln 2`; sinh, cosh = `e^|x|/2`; `expm1(−groß) = −1`. sin/cos sind ab |x| ≥ 2^1020 nicht definiert (NaN); `sinc` gibt dort 0.
- **atan2 im floatexp:** skaleninvariant. Ist der Exponentenunterschied > 60, gilt `atan t = t(1 − t²/3)` mit t² unter der Rundung: `atan2(y, x) = y/x` (x > 0), `±π + y/x` (x < 0), `±π/2 − x/y`. Sonst beide auf einen gemeinsamen Exponenten schieben und f64-atan2.
- **Komplexe Hilfen** (generisch über `Cx<T: RealFn>`): `cexp`; `cexpm1` mit `Re = expm1(x)·cos y + cosm1(y)`, `Im = e^x·sin y` (eigen umgeformt, ohne Auslöschung für kleine z); `clog`; `clog1p` mit `Re = ½·log1p(2x + x² + y²)`, `Im = atan2(y, 1 + x)`; `csin`, `ccos`; `csinc` mit Reihe für |z| < 2^(−8).

## 11. Wahl der Verfahren

Gemessen bei 0,5 / 1 / 3,4 / 10 / 33 kBit ([p4-elementar.md](../messungen/p4-elementar.md)):
- Reihenparameter `c_j`, `c_m` per Rastersuche; die Standardwerte liegen innerhalb von 5–10 % des Optimums aller Präzisionen.
- Tabellen lohnen ab etwa 50–150 Aufrufen bei gleicher Präzision (Aufbau 1.800–4.500 M(n)); Referenzorbits rufen exp/sin tausend- bis millionenfach auf.
- AGM für ln und binäres Aufspalten für exp sind bis 33 kBit im Festkomma nicht günstiger (§4, §6).

## Quellen

- **[MCA]** R. Brent, P. Zimmermann: *Modern Computer Arithmetic*, Cambridge University Press 2010, Kap. 3 (Newton, Kehrwert, Wurzel, Karp–Markstein), Kap. 4 (Reihen, Argumentreduktion, Rechteckzerlegung, AGM, binäres Aufspalten). <https://members.loria.fr/PZimmermann/mca/mca-cup-0.5.9.pdf>
- **[Br76]** R. P. Brent: *Fast multiple-precision evaluation of elementary functions*, J. ACM 23(2), 1976, 242–251.
- **[Jo]** F. Johansson: *Efficient implementation of elementary functions in the medium-precision range*, ARITH 22 (2015), arXiv:1410.7176 (Tabellenreduktion, Rechteckzerlegung mit ganzzahligen Koeffizienten). Nur der Artikeltext.
- **[KM]** A. H. Karp, P. Markstein: *High-precision division and square root*, ACM TOMS 23(4), 1997, 561–589.
- **[PS]** M. S. Paterson, L. J. Stockmeyer: *On the number of nonscalar multiplications necessary to evaluate polynomials*, SIAM J. Comput. 2(1), 1973.
- **[Sm]** D. M. Smith: *Efficient multiple-precision evaluation of elementary functions*, Math. Comp. 52 (1989), 131–134.
- **[Mu]** J.-M. Muller: *Elementary Functions: Algorithms and Implementation*, 3. Aufl., Birkhäuser 2016 (Argumentreduktion, Cody–Waite, Tabellen).
- **[CW]** W. J. Cody, W. Waite: *Software Manual for the Elementary Functions*, Prentice-Hall 1980 (Reduktion mit zweiteiliger Konstante).
- **[DK]** E. Durand (1960), I. O. Kerner: *Ein Gesamtschrittverfahren zur Berechnung der Nullstellen von Polynomen*, Numer. Math. 8 (1966), 290–294.
- Machin-Formel für π und Machin-artige Formeln für ln 2 (artanh-Darstellung): Standardliteratur, z. B. J. M. Borwein, P. B. Borwein: *Pi and the AGM*, Wiley 1987.
