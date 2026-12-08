# Spezifikation: Formeln

- **Stand:** 2026-12-06 (P4 Welle B: Julia-Modus der Deep-Formeln und Parametertransformation tief, §2.5–§2.7; Welle C/C1: Newton, Halley, Nova, Magnet tief, §2.8; C2: K7 §2.9; C3: Phoenix, Manowar, Spider, Fibonacci, Barnsley, Sierpiński tief, §2.10, neue Formeln Fibonacci-Mandelbrot und Fibonacci-Celtic in §3; C4: Lyapunov tief, Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, Twist, Drehwinkel φ, §2.11)
- **Verbindlich für:** CPU-Kern (`fz-core`) und GPU-Kern (`fz-gpu`). Beide implementieren unabhängig nach diesem Dokument. Ein Kreuztest vergleicht sie.
- **Metadaten** (Namen, Kategorie, Fluchtradius, Grad, Standardansicht): [`crates/fz-core/src/formula.rs`](../../crates/fz-core/src/formula.rs).
- **Clean Room:** Alle Formeln sind veröffentlichte Mathematik oder hier selbst hergeleitet. Kein Code anderer Fraktalprogramme verwenden (siehe [K4, 9.3](../messungen/k4-lizenzen.md)).

## 1. Allgemeine Regeln

### 1.1 Pixel, Parameter und Startwert

`p` ist der Punkt eines Pixels in der komplexen Ebene, nach den Konventionen in `location.rs`.

| Modus | c | z₀ |
|---|---|---|
| Parameterebene (Standard) | `c = p` | formelabhängig (meist 0 = kritischer Punkt) |
| Julia-Modus (`Location::julia = Some(k)`, nur `julia_capable`) | `c = k` | `z₀ = p` |
| `pixel_is_z0`-Formeln (Newton, Glynn, Collatz, Sierpiński) | Parameter aus `julia` bzw. keiner | `z₀ = p` |

Schreibweise: `z = x + iy`, `c = a + ib`. Bei mehreren Zustandsregistern (Phoenix, Manowar, Spider) steht der Anfangszustand jeweils dabei.

### 1.2 Iterationsschleife und Ausgänge (Escape-Formeln)

```
n = 0; z = z₀
loop:
    if escaped(z):      → ESCAPED mit n und frac(z)
    if n == max_iter:   → INTERIOR mit n = max_iter, frac = 0
    z = f(z); n += 1
```

- **Standard-Fluchttest:** `|z|² > R²` mit `R = bailout` aus den Metadaten. Abweichende Tests stehen bei der Formel.
- **Glättung**, falls `degree d > 0`: `frac = 1 − ln(ln|z| / ln R) / ln d` mit dem ersten `z`, das den Test besteht. Damit liegt `frac` ungefähr in `(0, 1]`.
- **Glättung bei `degree = 0`**: `frac = 0` (Bänder sind erwartet).
- **Rohpixel:** `RawPixel { n, frac, de, flags }` gemäß `types.rs`.

### 1.3 Konvergente Formeln (Newton & Co.)

```
n = 0; z = z₀
loop:
    if n == max_iter:  → INTERIOR
    z_neu = f(z); d = |z_neu − z|; z = z_neu; n += 1
    if d < ε:          → CONVERGED, n, frac, Wurzelindex k
    if !finite(z) or |z| > 1e10: → ESCAPED mit n, frac = 0
```

- **Toleranz:** `ε = 1e-5` in f32 und `ε = 1e-9` in f64. Die Schrittzahlen von f32 und f64 dürfen deshalb um 1–2 abweichen. Der Kreuztest vergleicht nur den Wurzelindex.
- **Glättung:** `frac = 1 − clamp(log2(ln d / ln ε), 0, 1)`. Das ergibt den Wert 1, wenn `d` knapp unter `ε` liegt, und 0, wenn `d ≤ ε²`.
- **Wurzelindex `k`:** Index der Wurzel aus der Liste der Formel, die dem End-`z` am nächsten liegt. Er steht in Bit 8..15 von `flags` (`flags::ROOT_SHIFT`). Ist keine Wurzelliste angegeben, ist `k = 0`.
- **Division durch 0** (Ableitung 0): Das Pixel endet sofort als INTERIOR.

## 2. Deep-Zoom-Formeln (Weg „Deep“)

Für jede Formel gibt es zwei Implementierungen:
- **Direkt:** `z ← f(z)`. Sie dient dem Julia-Modus, dem Standard-Weg und der Validierung.
- **Delta:** für die Perturbation. Die Referenz `Z = X + iY` gehört zu `C` (Hochpräzision, `Z₀ = 0`). Das Pixel ist `z = Z + δz` und `c = C + δc` mit `δz = x + iy` und `δc = a + ib`. `δz₀ = 0`.

**Julia-Modus der Deep-Formeln** läuft seit P4 ebenfalls über den Deep-Weg (§2.5), Kehrwert-Mandelbrot und Lambda über eine exakte Parametertransformation auf den Mandelbrot-Weg (§2.6, §2.7). Bei flachem Zoom (Pixelabstand ≥ `max(|Mitte|,1)·2⁻²⁰`) rechnen diese drei direkt wie in V1 (Standard-Weg). Welche Klasse eine Formel hat und welcher Weg gilt: `FormulaId::deep_class`, `fz_core::paramap::deep_plan` ([ADR 005](../entscheidungen/005-referenzsaetze-hilfswerte-detektor.md)).

### 2.1 Hilfsfunktion diffabs

`diffabs(A, a) = |A + a| − |A|` ohne Auslöschung. `A` ist ein Referenzwert, `a` ein kleiner Delta-Wert:

```
diffabs(A, a) =
    if A >= 0:  if A + a >= 0 then  a        else −(2A + a)
    else:       if A + a >  0 then  2A + a   else −a
```

Die Delta-Formeln unten drücken jede Differenz als „kleines Delta × beschränkter Faktor“ aus. Volle Beträge wie `|X + x|` dürfen in niedriger Genauigkeit gerechnet werden.

### 2.2 Formeln

**Mandelbrot:** `z' = z² + c`.
- **Delta:** `δz' = 2Z·δz + δz² + δc`.
- **BLA:** ja (K5). Einzelschritt `A = 2Z`, `B = 1`.

**Multibrot n** (n = 3, 4, 5): `z' = zⁿ + c`.
- **Delta:** `δz' = Σ_{k=1..n} C(n,k)·Z^{n−k}·δz^k + δc`, nach Horner ausgewertet:
  `δz·(n·Z^{n−1} + δz·(C(n,2)·Z^{n−2} + δz·(… + δz)))`.
- **BLA:** Einzelschritt `A = n·Z^{n−1}`, `B = 1`. Die Gültigkeit hängt am Term zweiter Ordnung: `|δz| < ε·|A| / (C(n,2)·|Z|^{n−2})`, für Z ≈ 0 entsprechend kleiner. Die Merge-Regel ist dieselbe wie bei Mandelbrot. Falls das zu aufwendig wird: BLA für n > 2 weglassen und `bla = false` in den Metadaten setzen. Das muss dann dokumentiert werden.

**Tricorn (Mandelbar):** `z' = conj(z)² + c`, also `x' = x² − y² + a`, `y' = −2xy + b`.
- **Delta:** `δz' = conj(2Z·δz + δz²) + δc`.

**Tricorn 3:** `z' = conj(z)³ + c`.
- **Delta:** `δz' = conj(3Z²·δz + 3Z·δz² + δz³) + δc`.

**Burning Ship.**
- **Formel:** `x' = x² − y² + a`, `y' = −2|xy| + b`. Gespiegelt, damit das Schiff bei Imaginärteil nach oben aufrecht steht. Das ist gleichwertig zur Lehrbuchform `(|x| + i|y|)² + c` mit gespiegelter Achse.
- **Delta:**
  - `δx' = 2Xx + x² − 2Yy − y² + a`
  - `δy' = −2·diffabs(XY, Xy + xY + xy) + b`

**Burning Ship 3.**
- **Formel** (`(|x| + i|y|)³ + c`, gespiegelt):
  - `x' = |x|³ − 3|x|y² + a`
  - `y' = −(3x²|y| − |y|³) + b`
- **Abkürzungen:**
  - `P = |X + x|`, `AX = |X|`, `ax = diffabs(X, x)`
  - `Q = |Y + y|`, `AY = |Y|`, `ay = diffabs(Y, y)`
- **Delta:**
  - `δx' = ax·(P² + P·AX + AX²) − 3·(P·(2Yy + y²) + ax·Y²) + a`
  - `δy' = −(3·((2Xx + x²)·Q + X²·ay) − ay·(Q² + Q·AY + AY²)) + b`

**Celtic:** `x' = |x² − y²| + a`, `y' = 2xy + b`.
- **Delta:**
  - `δx' = diffabs(X² − Y², 2Xx + x² − 2Yy − y²) + a`
  - `δy' = 2(Xy + xY + xy) + b`

**Buffalo:** `x' = |x² − y²| + a`, `y' = −2|xy| + b`.
- **Delta:**
  - `δx'` wie bei Celtic
  - `δy' = −2·diffabs(XY, Xy + xY + xy) + b`

**Perpendicular Mandelbrot:** `x' = x² − y² + a`, `y' = −2|x|y + b`.
- **Delta:**
  - `δx'` wie bei Mandelbrot
  - `δy' = −2·(|X + x|·y + diffabs(X, x)·Y) + b`

**Perpendicular Burning Ship:** `x' = x² − y² + a`, `y' = −2x|y| + b`.
- **Delta:**
  - `δx'` wie bei Mandelbrot
  - `δy' = −2·((X + x)·diffabs(Y, y) + x·|Y|) + b`

**Herz-Mandelbrot:** `x' = x² − y² + a`, `y' = 2|x|y + b`.
- **Delta:**
  - `δx'` wie bei Mandelbrot
  - `δy' = 2·(|X + x|·y + diffabs(X, x)·Y) + b`

**Celtic Mandelbar:** `x' = |x² − y²| + a`, `y' = −2xy + b`.
- **Delta:**
  - `δx'` wie bei Celtic
  - `δy' = −2(Xy + xY + xy) + b`

**Perpendicular Celtic:** `x' = |x² − y²| + a`, `y' = −2|x|y + b`.
- **Delta:**
  - `δx'` wie bei Celtic
  - `δy'` wie bei Perpendicular Mandelbrot

### 2.3 Rebasing und Ende der Referenz (alle Deep-Formeln)

Der Pixelzustand ist `(δz, m)` mit Referenzindex `m` (seit P4: `(δz, m, Spur)` mit dem Referenzsatz aus ADR 005; in der Parameterebene gibt es eine Spur, das Rebasing-Ziel ist sie selbst). Ein Schritt:

1. `δz ← Delta(Z_m, δz, δc)`, `m ← m + 1`, `n ← n + 1`.
2. `z = Z_m + δz`. Dabei gilt `Z_len = Z₀`, wenn die Referenz eine Periode hat.
3. Fluchttest mit `z`.
4. **Rebasing:**
   - **Bedingung:** `|z|² < |δz|²` oder `m == len` (Ende der Referenz, ob entkommen oder Periode).
   - **Wirkung:** `δz ← z`, `m ← 0` auf der Rebasing-Spur (Parameterebene: dieselbe; Julia-Modus: kritischer Orbit, §2.5).
   - Mit Periodenstopp (`Z_p = 0`) bleibt `δz` dabei unverändert.

Das gilt unverändert für die Betragsformeln, denn die Delta-Formeln oben gelten für jede Referenz. **Quelle:** Zhuoran (fractalforums, 2021). Die Herleitung gehört nach `docs/herleitung/rebasing.md`.

### 2.4 Distanzschätzung (optional, nur Mandelbrot und Multibrot)

**Ableitung nach c:**
- `D_{n+1} = d·z_n^{d−1}·D_n + 1` mit `D₀ = 0` und voller Bahn `z = Z + δz`.
- **Durch BLA:** `D ← A·D + B`.
- **Beim Rebasing:** `D` bleibt unverändert.

**Ausgabe:** `de = |z|·ln|z| / |D| / Pixelabstand` (in Pixeln), dazu `DE_VALID`.

### 2.5 Julia-Modus der Deep-Formeln (P4)

- **Referenzsatz:** Startspur `Z_m` = Orbit des Referenzpunkts `Z₀` (Bildmitte oder tiefstes Pixel) bei `c = k`; kritische Spur `K_m` = Orbit von 0 bei `c = k`. Beide in Hochpräzision mit `log2(Zoom) + log2(H) + 64 + 40` Bit, mindestens der Präzision des Julia-Parameters (`Location::julia_hp`).
- **Start:** `δz₀ = (Mitte − Z₀) + rot(Versatz)·s`, `δc = 0`, `m = 0` auf der Startspur. Vor dem ersten Schritt: Fluchttest für `z₀ = Z_0 + δz₀` (wie §1.2, n = 0) und Rebasing-Test.
- **Schritt:** Delta-Formeln aus §2.2 mit `δc = 0`.
- **Rebasing:** wie §2.3, Ziel ist immer die kritische Spur (`δz ← z`, `m ← 0` auf `K`). Von dort geht es nicht zurück.
- **Länge:** Der kritische Orbit wird mit `max_iter` gerechnet und muss es abdecken (oder entkommen sein); sonst ist eine neue Referenz nötig (ADR 005). Die Startspur darf kürzer sein.
- **BLA:** Tabellen je Spur mit `|δc|_max = 0` (also `B·δc = 0`).
- **Distanzschätzung:** im Julia-Modus nicht (wie V1).
- Herleitung: [paramap.md](../herleitung/paramap.md) §1.

### 2.6 Kehrwert-Mandelbrot (P4)

- **Rechenweg:** Mandelbrot (§2.2) bei `c = 1/p`. Mitte `P` des Orts, Pixel `p = P + δp` mit `δp = rot(Versatz)·s`.
- **Referenz** im Arbeitsraum: Mandelbrot-Ort mit Mitte `1/P` (Festkomma-Division), Zoom `·|P|²`, Drehung `θ + 180° − 2·arg P`; Referenzwahl, Kernsuche und Wiederverwendung dort.
- **Pixel:** `δc = (1/P − C_ref) − δp/(P·(P + δp))` (exakt). `P + δp = 0` ⇒ ESCAPED mit n = 0.
- **BLA-Radius:** `|δc|_max ≤ |C_ref − 1/P| + ρ/(|P|(|P| − ρ))` (ρ = halbe Diagonale).
- **Deep** ab Pixelabstand < `max(|P|,1)·2⁻²⁰`, wenn das Bild den Pol nicht berührt (`ρ < |P|/2`); sonst §3.
- Herleitung: [paramap.md](../herleitung/paramap.md) §2.1.

### 2.7 Lambda (P4)

- **Konjugation:** `w = c(½ − z)` ⇒ `w' = w² + μ`, `μ = c/2 − c²/4`, `w₀ = 0`: Mandelbrot in `w` bei `μ(c)`.
- **Referenz** im Arbeitsraum: Mandelbrot-Ort mit Mitte `μ(C)`, Zoom und Drehung aus `μ'(C) = (1 − C)/2` (nahe `C = 1` aus der Schranke `ρ(|2 − 2C| + ρ)/4`).
- **Pixel:** `δμ = (μ(C) − μ_ref) + (δc/4)(2 − 2C − δc)` (exakt).
- **Fluchttest:** `|z|² > R²` mit `z = ½ − w/c` aus der vollen Bahn (f64 genügt); Glättung aus diesem `|z|` mit Grad 2. `n` und `frac` wie §3.
- **Julia-Modus** (`c = k`): `δw = −k·δz` (Ähnlichkeit) ⇒ Julia-Modus von Mandelbrot bei `μ(k)` (§2.5) mit Mitte `W₀ = k(½ − Z₀)`, Zoom `/|k|`, Drehung `θ + arg(−k)`, Fluchttest über `z = ½ − w/k`.
- Herleitung: [paramap.md](../herleitung/paramap.md) §2.2–2.3.

### 2.8 Rationale Klassen K4/K5: Newton, Halley, Nova, Magnet (P4 Welle C)

- **Weg:** allgemeiner Deep-Weg (`fz_core::hpstep`, `render::pixel_generic`, GPU `deep_generic.wgsl`) unterhalb der f32-Grenze des Standard-Wegs (Pixelabstand < `max(|Mitte|,1)·2⁻²⁰`); flach wie V1 (§3). Newton/Halley: Pixelebene (`z₀ = p`); Nova und Magnet: Parameterebene (`z₀` = Startwert aus §3, `c = p`) und Julia-Modus (`z₀ = p`, `c = k`).
- **Referenzsatz:** Startspur (Bildmitte bzw. Startwert der Formel) und Spuren der Sonderpunkte beim Referenzparameter: Wurzeln (konstant), 2-Zyklus von z³ − 2z + 2, kritische Punkte von Nova (`z³ = 2R/(3 − R)`) und Magnet (Nullstellen von N als Kopfspuren auf den Orbit von 0, `1 − c`). Je Schritt Hilfswerte (relativ genau aus dem Festkomma) und der nächste Sonderpunkt mit `W = Z − q`.
- **Delta-Formeln** (Hilfswerte in Klammern):
  - Newton zᵈ − 1: `Δ = ((d−1)/d)δ − (1/d)·δ·S/(Z^{d−1}z^{d−1})`, `S = Σ zⁱZ^{d−2−i}`.
  - Newton z³ − 2z + 2: `Δ = (2/3)δ + δ[6(z+Z) − 4Zz − 8/3]/[(3z²−2)·Q]` (`Q = 3Z² − 2`).
  - Newton z⁸ + 15z⁴ − 16: `Δ = δ − (Δp·P' − P·Δp')/(P'·p')` (`P`, `P'`).
  - Halley z³ − 1: `Δ = δ/2 + (3/2)δ[1 − 2zZ(z+Z)]/(D·D_r)` (`D_r = 2Z³ + 1`).
  - Nova: `Δ = g'(Z)δ + (R/3)δ²(3Z + 2δ)/(Z³z²) + δc` (`g'(Z)`).
  - Magnet I: `Δg·D·D_r = δW + δ²D_r − δc(Z−1)²`, `Δf = Δg(2G + Δg)` (`G`, `W`, `D_r`, `Z − 1`).
  - Magnet II: `Δg·D·D_r = δW + 3δ²D_r(Z − G) + δ³D_r − δc·E·(Z−1)³`, `E = 3z + c + C − 3` (`G`, `W`, `D_r`, `Z − 1`, `Z − G`).
- **Schritt und Rebasing:** Ausgänge wie §1.3 bzw. Magnet (§3); nach dem Schritt Rebasing auf die Spur des nächsten Sonderpunkts, wenn `|W + δ| < |δ|`; am Spurende konstante Fortsetzung (konvergiert), exakte Fortsetzung (Kopfspur), Zyklus oder Rebasing auf den nächsten Spurstart (Flucht/Länge). Division durch exakt 0 → INTERIOR (wie §1.3).
- **Zahlentypen:** CPU f64/floatexp gemischt (Detektorpfad floatexp); GPU immer `dfexp` (komplexes double-float mit Exponent).
- Herleitung: [k4k5-rational.md](../herleitung/k4k5-rational.md); Messung: [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §6.

### 2.9 Transzendente Klasse K7: Sinus, cosh, Exponential, Potenzturm, Glynn, Newton sin, Collatz (P4 Welle C)

- **Weg:** Referenzsatz wie §2.8 (`hpstep::GenSet`, Schritte aus `fz_core::hp_trans`), Pixelschleife `render::delta_trans` (CPU) bzw. Kernel `deep_trans.wgsl` (GPU, immer `dfexp`), unterhalb der f32-Grenze des Standard-Wegs (Pixelabstand < `max(|Mitte|,1)·2⁻²⁰`); flach wie V1 (§3). Sinus, cosh, Exponential: Parameterebene und Julia-Modus; Potenzturm: Parameterebene (über Exponential im λ-Raum); Glynn, Newton sin, Collatz: Pixelebene (`z₀ = p`; Glynn mit `c = julia` bzw. −0,2).
- **Hilfswerte je Schritt** (relativ genau aus dem Festkomma): Sinus `sin Z, cos Z, W = Z − (π/2 + kπ), k`; cosh `sinh Z, cosh Z, W = Z − iπk, k`; Exponential `e^Z`; Glynn `Z^e`; Newton sin `tan Z, 1/cos² Z`; Collatz `sin πZ, cos πZ`.
- **Delta-Formeln** (`sin δ = δ·sinc δ`, `cos δ − 1 = −2sin²(δ/2)`, `sinh δ = δ·sinc(iδ)`, `cosh δ − 1 = 2sinh²(δ/2)`):
  - Sinus: `δ' = C·Δs + δc·(sin Z + Δs)`, `Δs = cos Z·sin δ + sin Z·(cos δ − 1)`.
  - cosh: `δ' = sinh Z·sinh δ + cosh Z·(cosh δ − 1) + δc`.
  - Exponential: `δ' = Z_{m+1}·expm1 δ + δc·e^Z·(1 + expm1 δ)`.
  - Glynn: `δ' = Z^e·expm1(e·(log1p(δ/Z) + 2πik))` (k: Zweigschnitt, Hauptwert), bei `Z = 0`: `δ^e`.
  - Newton sin: `δ' = δ − sin δ·(1/cos²Z)/(1 − tan Z·sin δ + (cos δ − 1))`.
  - Collatz: `δ' = (7δ − 5δ·cos πz − (2 + 5Z)·Δc)/4`, `Δc = cos πZ·(cos πδ − 1) − sin πZ·sin πδ`.
- **Rebasing:** Sinus auf den Orbit von π/2 (`δ ← (W + δ) mod π`, ohne Vorzeichenbit, weil Flucht und Dynamik ungerade sind); cosh auf den Orbit von 0 (k gerade) bzw. iπ (k ungerade); Exponential, Potenzturm, Glynn auf den Orbit von 0 (`|Z + δ| < |δ|`); jeweils auch am offenen Spurende. Exponential mit `Re δ < −0,7`: Vollwert `e^δ·(Z_{m+1} + δc·e^Z)`, dann Rebasing. Newton sin, Collatz: Perturbation bis zum Spurende, danach direkt (f64).
- **Makroskopisches δ** (`|δ|² > 2⁻²⁰·max(1,|Z|²)`): direkter Schritt ohne den gerundeten Parameter (Sinus `C = Z_{m+1}/sin Z`, cosh/Glynn als Differenz zu den Hilfswerten).
- **Potenzturm:** `λ = Log c`, `w = λz`: Exponential-Orbit von 0 beim Parameter λ; Pixel `δλ = log1p(δc/C) + 2πik`; Flucht am Exponential-Index j: `|u_j| > 10¹⁰|λ|` → n = j − 1, `Re u_j > 50` → n = j (j ≤ max_iter); `c = 0` → INTERIOR.
- **Ausgänge** wie §3 (Sinus `|Im z| > 50`, cosh `|Re z| > 50`, Exponential `Re z > 50`, Glynn `|z| > 1000` mit Glättung nach Grad e, Collatz `|Im z| > 20` oder `|z| > 10⁴`, Newton sin §1.3). Der Festkomma-Überlauf (`sinh 50` > 2⁶³) beendet nur die Referenzspur, nicht das Pixel.
- Herleitung: [k7-transzendent.md](../herleitung/k7-transzendent.md), GPU-Mathebibliothek [gpu-mathebibliothek.md](../herleitung/gpu-mathebibliothek.md); Messung: [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §7.

### 2.10 Klassen K6 und K8: Phoenix, Manowar, Spider, Fibonacci, Barnsley, Sierpiński (P4 Welle C, C3)

- **Weg:** unterhalb der f32-Grenze des Standard-Wegs (Pixelabstand < `max(|Mitte|,1)·2⁻²⁰`) Deep, flach wie V1 (§3). Referenzsatz `hpstep::GenSet` aus `fz_core::hp_two`, Pixelschleife `render::delta_two` (CPU), Kernel `deep_two.wgsl` (GPU, immer `dfexp`; Phoenix, Manowar, Spider, Fibonacci, Barnsley III). Barnsley I/II und Sierpiński nur CPU. Phoenix, Manowar, Fibonacci, Barnsley: Parameterebene und Julia-Modus; Spider: Parameterebene; Sierpiński: Pixelebene.
- **Zustand** `(δz, δw)` mit `w` = zweites Register (Phoenix/Manowar/Fibonacci `z_{n−1}`, Spider `c_n`); Hilfswerte je Schritt aus dem Festkomma: `W` (zweites Register), Fibonacci-Celtic zusätzlich `P = Z·W`, Barnsley II `Q = Z·C`.
- **Delta-Formeln:**
  - Phoenix (Manowar: `P = 1`): `δz' = (2Z + δz)δz + δc + P·δw`, `δw' = δz`.
  - Spider: `δz' = (2Z + δz)δz + δk`, `δk' = δk/2 + δz'` (Start `δ₀ = (0, δc)`).
  - Fibonacci-Mandelbrot: `δz' = W·δz + Z·δw + δz·δw + δc`, `δw' = δz`.
  - Fibonacci-Celtic: `δP = W·δz + Z·δw + δz·δw`, `δz' = diffabs(Re P, Re δP) + i·Im δP + δc`, `δw' = δz`.
  - Barnsley I/II: `δz' = δz·c + (Z − s_p)·δc + (s_r − s_p)·C` mit den Zweigen `s_p` (Pixel) und `s_r` (Referenz); Zweig I aus `Re Z + Re δz`, II aus `Im Q + Im(δz·c + Z·δc)` (≥ 0 ⇒ `s = +1`).
  - Barnsley III: `δz' = (2Z + δz)δz + C·diffmin(X, δx) + δc·min(x, 0)`, `diffmin(A, a) = min(A + a, 0) − min(A, 0)` per Fallunterscheidung.
- **Rebasing** immer auf die **Nullspur** (Orbit des Zustands 0 beim Referenzparameter; Spur 0, wenn die Startspur bei 0 beginnt, sonst Spur 1; Spider: konstanter Fixpunkt 0), Index 0, `(δz, δw) ← (z, w)`: Fibonacci und Barnsley III bei `|z| < |δz|` (kritischer Punkt), alle am offenen Spurende.
- **Detektor und Nachreferenzen** (CPU, Phoenix, Manowar, Spider, Barnsley I/II/III): `Σ` mit Tangente über beide Register; entkommene Pixel mit `Σ > 10⁻³` und Barnsley-I/II-Pixel mit einem Zweigwechsel bei zu kleinem Pixelabstand sind markiert und werden mit Nachreferenzen nachgerechnet (bis 16 je Bild, am markierten Pixel mit dem größten n); was übrig bleibt, trägt `APPROX`.
- **Sierpiński** exakt per Bitalgorithmus (keine Referenz): `x_n = I_n + 0.b_{n+1}…`, `I_{n+1} = 2I_n + b_{n+1} − a_n`, Zweigwahl aus `I_n`, der Ziffer `b_{n+1}` und der Stelle der letzten 1; Fluchttest in f64 aus `I_n` und 64 Ziffern. Bitgleich zur f64-Iteration für f64-Eingaben, gleich der Festkomma-Iteration in jeder Tiefe.
- **Ausgänge** wie §3 (Flucht `|z|² > R²`, Glättung nach Grad: Phoenix/Manowar/Spider 2, Fibonacci φ, Barnsley und Sierpiński `frac = 0`).
- Herleitung: [k6k8-zwei-register-stueckweise.md](../herleitung/k6k8-zwei-register-stueckweise.md); Messung: [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §8.

### 2.11 Lyapunov (K9), Formel-Labor-Formeln und Drehwinkel (P4 Welle C, C4)

- **Weg:** unterhalb der f32-Grenze des Standard-Wegs (Pixelabstand < `max(|Mitte|,1)·2⁻²⁰`) Deep, flach wie bisher (§3). Nur CPU (`fz_core::render::c4`). Referenzsätze `hpstep::GenSet` aus `fz_core::hp_lyap` bzw. `fz_core::hp_labor`.
- **Lyapunov:** `u = x − ½`, `δu' = −R·(2U + δu)·δu + δr·(¼ − u²)`; Rebasing bei `|u| < |δu|` auf die **Phasen-Spur** mit Start `u = 0` und gleichem Fahrplan ab hier (`P_j` periodisch ab Phase j; `Q_n` für Schritte n < 50 mit dem Phasensprung bei 50, nur wenn L die 50 nicht teilt). **Log-Boden in der Tiefe** (ersetzt `10⁻³⁰`): Summand `ln max(|2r·u|, |2r|·min(σ, 2⁻²⁰))` mit der Pixelausdehnung `σ = |∂u/∂(A,B)|·s` (Tangente in f64). Flucht wie §3.1 (`|x| > 10¹⁰` → λ = 10).
- **Pol-Mandelbrot:** `δ' = A·δ + δ²(1 + ε/(W²(W + δ))) + δc` mit `A = f'(Z) = 2Z − ε/W²`, `W = Z − p` (Hilfswerte); Spuren der drei kritischen Punkte `2q(q − p)² = ε`.
- **Magnet-Potenz** (ganzzahliges b; reelles b nur flach): `Δg` wie Magnet I (§2.8), `δ' = Δg·Σ_{k=0}^{b−1}(G + Δg)^k·G^{b−1−k}`; Spuren wie Magnet I.
- **Newton-Hybrid:** Phase `n mod L` nach dem Fahrplan; A: `δ' = (2Z + δ)δ + δc`; B: `δ' = ((m−1)/m)δ − (1/m)·δ·S/(Z^{m−1}z^{m−1})`, `S = Σ_{i=0}^{m−2} zⁱZ^{m−2−i}`. Kritische Punkte je Phase (A: 0; B: die Wurzeln von `z^m − 1`) mit eigenen Spuren; Rebasing nur auf Sonderpunkte der eigenen Phase.
- **Drehwinkel φ ≠ 0** (11 Betrags-/Tricorn-Formeln, `params[0]` in Grad): `z' = e^{iφ}·F(z) + c`, `δz' = e^{iφ}·ΔF(Z, δz) + δc` (ΔF aus §2.2 ohne δc), Rebasing auf den Orbit von 0; ohne BLA. φ = 0 rechnet unverändert über §2.2–§2.5 (bitgleich).
- **Twist-Mandelbrot:** kein Deep-Weg (nicht konform), Hinweis „Genauigkeitsgrenze“.
- Herleitung: [k9-lyapunov-labor.md](../herleitung/k9-lyapunov-labor.md); Messung: [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §9.

## 3. Standard-Formeln (Weg „Standard“, direkte Iteration)

Rechnung in f32 auf der GPU bzw. f64 auf der CPU. Fluchtradius und Grad laut Metadaten, sofern hier nichts anderes steht.

| Formel | Iteration | Start, Parameter | Ausgänge | Wurzeln (Reihenfolge = Index) |
|---|---|---|---|---|
| Newton z³ − 1 | `z' = (2z³ + 1) / (3z²)` | `z₀ = p` | konvergent | `1`, `e^{2πi/3}`, `e^{4πi/3}` |
| Newton z⁴ − 1 | `z' = z − (z⁴ − 1)/(4z³)` | `z₀ = p` | konvergent | `1, i, −1, −i` |
| Newton z⁵ − 1 | `z' = z − (z⁵ − 1)/(5z⁴)` | `z₀ = p` | konvergent | `e^{2πik/5}`, k = 0..4 |
| Newton z³ − 2z + 2 | `z' = z − (z³ − 2z + 2)/(3z² − 2)` | `z₀ = p` | konvergent; der Zyklus 0 ↔ 1 bleibt INTERIOR | `−1.769292354238631`, `0.884646177119316 + 0.589742805022206i`, `0.884646177119316 − 0.589742805022206i` |
| Newton z⁸ + 15z⁴ − 16 | `z' = z − p/p'` mit `p' = 8z⁷ + 60z³` | `z₀ = p` | konvergent | `1, i, −1, −i, √2(1+i), √2(−1+i), √2(−1−i), √2(1−i)` |
| Newton sin(z) | `z' = z − tan z` (als `sin z / cos z`) | `z₀ = p` | konvergent | Index `k = round(Re z / π) mod 8` (nicht negativ) |
| Halley z³ − 1 | `z' = z·(z³ + 2) / (2z³ + 1)` | `z₀ = p` | konvergent | wie Newton z³ − 1 |
| Nova | `z' = z − R·(z³ − 1)/(3z²) + c`, `R = params[0] + i·params[1]` | `z₀ = 1`; Julia: `z₀ = p`, `c = k` | konvergent (Index 0); `|z| > 1e6` → ESCAPED (`frac = 0`) | – |
| Magnet I | `z' = ((z² + c − 1)/(2z + c − 2))²` | `z₀ = 0`; Julia | ESCAPED bei `|z| > 100` (Grad 2); CONVERGED (Index 0) bei `|z − 1|² < 1e-8` (f32: `1e-6`) | – |
| Magnet II | `z' = ((z³ + 3(c−1)z + (c−1)(c−2)) / (3z² + 3(c−2)z + (c−1)(c−2) + 1))²` | `z₀ = 0`; Julia | wie Magnet I | – |
| Phoenix | `z_{n+1} = z_n² + c + P·z_{n−1}`, `P = params[0] + i·params[1]` | `z₀ = 0`, `z₋₁ = 0`; Julia: `z₀ = p`, `z₋₁ = 0`, `c = k` | Escape | – |
| Lambda | `z' = c·z·(1 − z)` | `z₀ = 0.5`; Julia | Escape | – |
| Sinus | `z' = c·sin z` | `z₀ = π/2`; Julia | ESCAPED, wenn `|Im z| > 50` | – |
| Exponential | `z' = c·e^z` | `z₀ = 0`; Julia | ESCAPED, wenn `Re z > 50` | – |
| cosh | `z' = cosh z + c` | `z₀ = 0`; Julia | ESCAPED, wenn `|Re z| > 50` | – |
| Potenzturm | `z' = exp(z·Log c)` (Hauptzweig) | `z₀ = 1`; `c = 0` → INTERIOR | ESCAPED bei `|z| > 1e10` oder `Re(z·Log c) > 50` | – |
| Manowar | `z_{n+1} = z_n² + z_{n−1} + c` | `z₀ = 0`, `z₋₁ = 0`; Julia: `z₀ = p` | Escape | – |
| Spider | `z_{n+1} = z_n² + c_n`, `c_{n+1} = c_n/2 + z_{n+1}` | `z₀ = 0`, `c₀ = p` | Escape | – |
| Glynn | `z' = exp(e·Log z) + c` (Hauptzweig, `z = 0` → 0), `e = params[0]` | `z₀ = p`, `c = julia` (Standard −0.2) | Escape, Grad `e` | – |
| Collatz | `z' = (2 + 7z − (2 + 5z)·cos(πz)) / 4` | `z₀ = p` | ESCAPED, wenn `|Im z| > 20` oder `|z| > 1e4` (`frac = 0`) | – |
| Barnsley I | `z' = (z − 1)·c` falls `Re z ≥ 0`, sonst `(z + 1)·c` | `z₀ = c`; Julia: `z₀ = p` | `|z|² > 4` | – |
| Barnsley II | wie I, Fallunterscheidung `Re z·Im c + Re c·Im z ≥ 0` | `z₀ = c`; Julia | `|z|² > 4` | – |
| Barnsley III | `z' = z² − 1`, falls `Re z ≤ 0` zusätzlich `+ c·Re z` | `z₀ = c`; Julia | `|z|² > 4` | – |
| Sierpiński | `(2x, 2y − 1)` falls `y > 0.5`, sonst `(2x − 1, 2y)` falls `x > 0.5`, sonst `(2x, 2y)` | `z₀ = p` | `|z|² > 127` | – |
| Mandelbrot (Kehrwert) | `z' = z² + c` mit `c = 1/p`; `p = 0` → ESCAPED mit n = 0 | `z₀ = 0` | Escape | – |
| Fibonacci-Mandelbrot (P4-C3, Formel-Labor) | `z_{n+1} = z_n·z_{n−1} + c` | `z₀ = params[0]`, `z₋₁ = params[1]` (reell, Standard 0, 0); Julia: `z₀ = z₋₁ = p`, `c = k` | Escape, Grad φ = (1 + √5)/2 | – |
| Fibonacci-Celtic (P4-C3, Formel-Labor) | `P = z_n·z_{n−1}`; `z_{n+1} = \|Re P\| + i·Im P + c` | `z₀ = params[0]`, `z₋₁ = params[1]` (reell, Standard 1, 1 „Komet“; Voreinstellungen Pfeil ½, ½, Fisch 1, 0, Käfer 0, 0); Julia: `z₀ = z₋₁ = p` | Escape, Grad φ | – |
| Pol-Mandelbrot (P4-C4, Formel-Labor) | `z' = z² + c + ε/(z − p)`, `ε = params[0]` (0,15), `p = params[1] + i·params[2]` (0,5) | `z₀ = q₀`: Nullstelle von `2z(z − p)² − ε` nahe `p + √(ε/(2p))` (Newton; Standard 0,805197); Julia: `z₀ = p`, `c = k` | Escape, Grad 2; `z = p` → ESCAPED | – |
| Magnet-Potenz (P4-C4) | `z' = ((z² + c − 1)/(2z + c − 2))^b`, `b = params[0]` (Standard 4; ganzzahlig über Produkte, sonst `exp(b·Log g)`, `0^b = 0`) | `z₀ = 0`; Julia | wie Magnet I, Glättung mit Grad b | – |
| Newton-Hybrid (P4-C4) | Schritt `n` nach dem Fahrplan `params[1]` (0 AB, 1 ABB, 2 AAB) an Stelle `n mod L`: A `z' = z² + c`, B `z' = ((m−1)z^m + 1)/(m z^{m−1})`, `m = params[0]` ∈ {3, 4, 5} | `z₀ = 0`; Julia: `z₀ = p`, `c = k` | Escape `\|z\| > 1000` vor jedem Schritt; `z = 0` vor Schritt B → ESCAPED, frac 0; Glättung mit `d = 2^{(A-Schritte)/L}` | – |
| Twist-Mandelbrot (P4-C4) | `z' = z²·e^{iκ\|z\|²} + c`, Variante `params[1] ≥ 0,5`: `z²·e^{iκ/(1+\|z\|²)} + c` (Ikeda), `κ = params[0]` | `z₀ = 0`; Julia | Escape, Grad 2 | – |
| Drehwinkel φ (P4-C4, 11 Betrags-/Tricorn-Formeln) | `z' = e^{iφ}·F(z) + c`, `F` = Formel aus §2.2 ohne c, `φ = params[0]` Grad | wie die Grundformel | wie die Grundformel; φ = 0 ist die Grundformel | – |

### 3.1 Lyapunov

- **Abbildung:** Pixel `p` → `(A, B) = (Re p, Im p)`.
- **Folge `S`:** `Location::lyapunov_seq`, nur `A`/`B`, Standard `"AB"`.
- **Ablauf:**

```
x = 0.5
50 Schritte Vorlauf: r = S[k mod |S|] ? A : B;  x = r·x·(1 − x)
sum = 0
für k in 0..N (N = max_iter):
    r = (S[k mod |S|] == 'A') ? A : B
    x = r·x·(1 − x)
    sum += ln(max(|r·(1 − 2x)|, 1e-30))
    if !finite(x) or |x| > 1e10: λ = 10, Abbruch
λ = sum / N
```

- **Ausgabe:** `RawPixel { n: N, frac: 0, de: λ, flags: LYAPUNOV }`.
- **Tiefzoom (P4-C4, §2.11):** Unterhalb der f32-Grenze rechnet der Deep-Weg denselben Ablauf mit Perturbation; der Boden `10⁻³⁰` wird dort durch die Pixelauflösung ersetzt: `ln max(|r·(1 − 2x)|, |2r|·min(σ, 2⁻²⁰))` mit `σ = |∂u/∂(A,B)|·s` (Nutzerentscheidung, Plan §12.5).

## 4. Genauigkeitswahl

**Standard-Weg:**
- Julia-Modus der Deep-Formeln, Kehrwert-Mandelbrot und Lambda wechseln unterhalb dieser f32-Grenze auf den Deep-Weg (§2.5–2.7).
- Die GPU rechnet in f32, solange `Pixelabstand ≥ max(|Mitte|, 1)·2⁻²⁰`.
- Darunter rechnet die CPU in f64. Optional darf die GPU in f64 rechnen, unter Vulkan mit `SHADER_F64`, aber nur polynomiale und rationale Formeln, weil WGSL-Transzendente kein f64 kennen.
- Unterhalb von `Pixelabstand < max(|Mitte|,1)·2⁻⁵⁰` ist auch f64 erschöpft. Die Engine begrenzt den Zoom dort und zeigt einen Hinweis.

**Deep-Weg:** Zahlentyp-Leiter nach [ADR 002](../entscheidungen/002-gpu-zahlentypen-und-dispatch.md), auf der CPU f64, floatexp und der gemischte Pfad (K5). Julia-Modus: reines f64 auf der CPU bis Pixelabstand 2⁻³⁰⁰ (statt 2⁻⁴⁴⁰), GPU-Typ `f32` bis 2⁻⁶⁰ (statt 2⁻¹²⁰), weil am kritischen Punkt `δz²` ohne `δc` stehen bleibt. Größter Zoom: weiche Grenze `MAX_ZOOM_LOG2 = 2²⁰` (ADR 005).

## 5. Prüfung

- **Jede Formel:** Bei 64×36 Pixeln in der Standardansicht vergleicht ein Test CPU f64 gegen GPU f32.
  - Escape-Formeln: höchstens 2 % der Pixel mit `|Δn| > 1` (Chaos an Rändern), keine systematischen Abweichungen.
  - Konvergente Formeln: Wurzelindex in ≥ 98 % der Pixel gleich.
- **Jede Deep-Formel:** Ein Test vergleicht die Delta-Implementierung (CPU, f64, Referenz aus `fz-num`) mit der direkten Hochpräzisionsrechnung an Stichproben, bei Zoom 1e10 und 1e30. Echte Fehler nach dem Chaos-Test aus K5 und K2/K3: 0.

### 5.1 Ergänzungen nach der Umsetzung (2026-12-04)

- **Konvergente Formeln:** Die Schrittzahl kann zwischen f32 und f64 abweichen, weil `ε` verschieden ist. Verglichen wird nur der Wurzelindex.
- **Betragsformeln** (Burning Ship & Co.):
  - **Chaotisches Inneres:** Manche Innenpixel sind „präzisionschaotisch“. Schon Rundung unterhalb von etwa 64 Bit lässt sie zufällig entkommen, auch in CPU-f64. Das sind keine Rechenfehler. Im Test zählen sie getrennt, bis 2 % sind erlaubt. Im Bild erscheinen dort vereinzelte Sprenkel.
  - **Tiefe Zooms an einer Achse:** Bei mehr als etwa 1e320 direkt an einer Achse verliert der gemeinsame Exponent von `CFexp` das Vorzeichen der kleinen Komponente. Das ist eine bekannte Grenze von V1. Seit P4 speichert der Referenzorbit Exponenten je Komponente (`OrbitZ`, ADR 005); die BLA-Koeffizienten (`CFexp`) und der GPU-Pixelzustand mit einem Exponenten bleiben (P3 §3.1: dort harmlos).
- **Sierpiński in f32:** Durch die Verdopplung pro Schritt ist f32 nach 24 Schritten erschöpft. Abweichungen zur f64-Rechnung sind dort erwartet.
- **Magnet, konvergierte Pixel:** `frac = 0`.
- **BLA:** für Mandelbrot und Multibrot 3–5. Der Radius bei Multibrot ist `2ε|Z|/(d−1)`, Herleitung in `docs/herleitung/bla.md`. Betragsformeln haben noch keine BLA.
