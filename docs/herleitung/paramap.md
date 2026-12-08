# Herleitung: Julia-Modus und Parametertransformation im Deep-Weg (P4, Welle B)

- **Stand:** 2026-12-05
- **Code:** [`fz-core/src/paramap.rs`](../../crates/fz-core/src/paramap.rs) (Wegwahl, Arbeitsort, Pixelabbildungen), [`fz-core/src/render/deep.rs`](../../crates/fz-core/src/render/deep.rs) (Spuren, Start, Fluchttest, Detektor), [`fz-core/src/reference.rs`](../../crates/fz-core/src/reference.rs) (Referenzsätze), GPU: [`fz-gpu/src/codegen.rs`](../../crates/fz-gpu/src/codegen.rs), [`wgsl/deep_scaled.wgsl`](../../crates/fz-gpu/src/wgsl/deep_scaled.wgsl), [`wgsl/deep_f32.wgsl`](../../crates/fz-gpu/src/wgsl/deep_f32.wgsl), [`wgsl/arith.wgsl`](../../crates/fz-gpu/src/wgsl/arith.wgsl).
- **Plan:** [tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §2.3, §2.4, §4.2, §5. Entscheidung: [ADR 005](../entscheidungen/005-referenzsaetze-hilfswerte-detektor.md).
- **Grundlagen:** [perturbation-rebasing.md](perturbation-rebasing.md) (Perturbation, Rebasing, Zahlentypen), [bla.md](bla.md), [betragsformeln.md](betragsformeln.md).
- **Clean Room:** eigene Herleitungen; Rebasing nach Zhuoran und „ein Orbit je kritischem Punkt“ nach Heiland-Allen (Quellen wie in der Planung, [Q2], [Q5]).

## 1. Julia-Modus der Mandelbrot-Familie und der Betragsformeln

Im Julia-Modus ist der Parameter fest, `c = k`, und das Pixel ist der Startwert: `z₀ = p`.

**Referenzsatz** (zwei Spuren):
- **Startspur** `Z_m`: Orbit des Referenzpunkts `Z₀` (meist die Bildmitte) bei `c = k`, in Hochpräzision.
- **Kritische Spur** `K_m`: Orbit von 0 bei `c = k` (gleich dem Orbit der Parameterebene bei `C = k`).

**Pixelzustand** `(δ, m, Spur)`, Start `δ₀ = p − Z₀ = (Mitte − Z₀) + rot(Versatz)·s`, `δc = 0`. Der Schritt ist die Delta-Formel der Parameterebene mit `δc = 0` (formeln.md §2.2), denn `δ' = f(Z_m + δ) − f(Z_m)` hängt nicht davon ab, ob `Z_m` von 0 oder von `Z₀` ausging.

**Rebasing** (Zhuoran, verallgemeinert):
- Ist `|Z_m + δ| < |δ|` oder endet die Spur, wechselt das Pixel auf die kritische Spur: `δ ← Z_m + δ`, `m ← 0`.
- **Exakt**, weil `K_0 = 0`: Die neue Zerlegung `z = K_0 + δ` ist dieselbe Zahl. Der nächste Schritt `Delta(0, δ, 0) = f(δ) − f(0)` ist die exakte Differenz zu `K_1 = f(0) + k`.
- **Warum es Glitches verhindert:** Information geht nur am kritischen Punkt 0 verloren (`f'(0) = 0`). Läuft das Pixel dort vorbei und die Referenz nicht, wäre `δ ≈ −Z_m` mit absolutem Fehler `2^-53|δ| ≫ 2^-53|z|`. Die Bedingung `|z| < |δ|` wechselt vorher auf den Orbit, der selbst durch 0 läuft. Bei den Betragsformeln ist 0 zugleich der Faltpunkt beider Achsen, die Achsen selbst behandelt `diffabs` exakt.
- Von der kritischen Spur geht es nie zurück; dort gilt dieselbe Regel wie in der Parameterebene (Rebasing auf `K_0`).
- **Ende der Startspur** (die Mitte entkommt früh): Das Pixel rebased mit makroskopischem `δ`; danach ist die Rechnung eine direkte f64-Rechnung relativ zum kritischen Orbit, geschützt durch das Rebasing an jedem Durchgang nahe 0 (Plan §2.4 Punkt 4). Pixel und Mitte haben sich dann um mindestens den Pixelabstand nach `m` Schritten getrennt, also `σ_m ≫ ε|z|`.

**Fluchttest am Start:** `z₀ = p` kann schon entkommen sein (V1: Test vor dem ersten Schritt). Der Deep-Weg prüft `|Z_0 + δ₀|² > R²` vor dem ersten Schritt und liefert dann `n = 0` wie V1.

**BLA:** Mit `δc = 0` ist `B·δc = 0`. Die Tabellen werden je Spur mit `|δc|_max = 0` gebaut ([bla.md](bla.md)); damit ist der Radius `R = ε|A|` ohne Abzug und gilt für jede Ansicht mit dieser Referenz. Die Startspur hat am Index 0 einen Wert `Z₀ ≠ 0`; sie wird wie in der Parameterebene erst ab `m ≥ 1` übersprungen.

**Zahlentyp (CPU):** Ohne `δc` bleibt nach dem Rebasing an 0 `δ' = δ²` stehen. Das kann quadratisch klein werden (Pixel `p` mit `|p| ~ s` ⇒ `δ₁ ~ s²`). Der reine f64-Pfad gilt daher im Julia-Modus nur bis zum Pixelabstand `2^-300` (statt `2^-440`); darunter der gemischte Pfad floatexp/f64. Auf der GPU ist `f32` (ohne Exponent) im Julia-Modus nur bis `2^-60` erlaubt (`δ²` muss über `2^-126` bleiben); die umskalierten Typen tragen jede Tiefe.

**Präzision:** Beide Spuren mit `log2(Zoom) + log2(H) + 64 + 40` Bit, mindestens der Präzision des Julia-Parameters. Der kritische Orbit hängt nur von (Formel, `k`, Präzision, `max_iter`) ab und wird über alle Ansichten mit demselben `k` übernommen (`reference::critical_fits`).

**Julia-Parameter in Hochpräzision** (`Location::julia_hp`, ADR 005): Bei Alt+Klick an einem Parameterort der Tiefe `10^-d` wäre ein f64-`c` um bis zu `10^-16` verschoben, die Julia-Menge also die eines anderen `c`. `julia_hp` speichert `c` mit den Nachkommabits des Orts. Er gilt nur, solange `julia` seine f64-Rundung ist; wer `julia` ändert (Schieberegler, Eingabe), verwirft ihn damit automatisch.

## 2. Parametertransformation (K3)

Kehrwert-Mandelbrot und Lambda sind lokal konforme Bilder des Mandelbrot-Wegs. Die Engine verwaltet die Referenz im **Arbeitsraum** (c- bzw. μ-Ebene), die Pixel bildet der Kern **exakt** ab.

### 2.1 Kehrwert-Mandelbrot

`z' = z² + c` mit `c = 1/p`. Mitte `P`, Pixel `p = P + δp`.

```
C = 1/P = conj(P)/|P|²                                   (Festkomma-Division, exakt gerundet)
δc = 1/(P + δp) − 1/P = −δp / (P·(P + δp))              (exakt, auslöschungsfrei)
```

- **Arbeitsort:** Mandelbrot bei `C = 1/P` mit Zoom `·|P|²` und Drehung `θ + 180° − 2·arg P` (lokale Ähnlichkeit `dc/dp = −1/P²`). Seine Nachkommabits: `bits_for_zoom` des Arbeitszooms.
- **Pixel:** `δc_Pixel = (1/P − C_ref) + (−δp/(P(P+δp)))`. Die Verzerrung der Ähnlichkeit über das Bild (relativ `|δp/P|`) steckt in der exakten Formel, nicht in einer Näherung.
- **BLA-Radius:** `|δc|_max ≤ |C_ref − 1/P| + ρ/(|P|(|P| − ρ))` mit der halben Diagonale `ρ` (Schranke über das ganze Bild).
- **Pol** `p = 0`: `P + δp = 0` ⇒ ESCAPED mit `n = 0` wie V1.
- **Wegwahl:** Deep, sobald der direkte Weg die f32-Grenze erreicht (Pixelabstand < `max(|P|,1)·2^-20`) und das Bild den Pol nicht berührt (`ρ < |P|/2`). Flach bleibt der Standard-Weg (bitgleich zu V1).
- **Bitgleichheit zum Mandelbrot-Weg:** Rechenformel, Referenz, BLA und Fluchttest sind die des Mandelbrot-Wegs; nur `δc` entsteht anders. Gemessen: Ein Kehrwert-Bild bei `p = 1/c` zeigt dasselbe wie das Mandelbrot-Bild bei `c` (K5-Ort 1e30: 55 von 20.736 Pixeln mit anderem `n`, alle an chaotischen Stellen; die Abbildung trifft `δc` auf `2^-48` relativ, Einheitstest gegen Hochpräzision).

### 2.2 Lambda

`z' = c·z(1 − z)`, `z₀ = ½`. Mit `w = c(½ − z)` gilt (Standardkonjugation, nachgerechnet):

```
w' = c(½ − c z(1−z)) = c/2 − c²z(1−z),   c²z(1−z) = c²/4 − (c(½ − z))² = c²/4 − w²
⇒ w' = w² + μ(c),   μ(c) = c/2 − c²/4,   w₀ = c(½ − ½) = 0
μ(C + δc) − μ(C) = δc/2 − (2Cδc + δc²)/4 = (δc/4)(2 − 2C − δc)          (exakt)
```

- Lambda ist also **Mandelbrot in w bei μ(c)**. BLA, Periodensuche und Newton zum Kern laufen unverändert im μ-Raum.
- **Arbeitsort:** Mandelbrot bei `μ(C)` (Festkomma, nur Produkte), Zoom aus `|μ'(C)| = |1 − C|/2`, Drehung `θ + arg((1 − C)/2)`. Nahe der Verzweigung `C = 1` (`μ' = 0`, die Lambda-Ebene ist dort eine zweiblättrige Überlagerung) nimmt der Arbeitszoom die Schranke `|δμ|_max ≤ ρ(|2 − 2C| + ρ)/4`, und die Präzision bekommt `log2(1/max(|μ'(C)|, s/4))` Bit dazu.
- **Fluchttest:** V1 prüft `|z| > R` (R = 1000). Mit `z = ½ − w/c` prüft der Kern denselben Wert aus der vollen Bahn `w = W_m + δ` (makroskopisch, f64 genügt) und `1/c` je Pixel. Damit sind `n` und `frac` dieselben wie in V1 (exakte Umformung). Die Referenz im w-Raum entkommt bei `|W| > 1000`; Pixel mit `|c| > 1` entkommen in z erst bei `|w| ≈ 1000|c|` und rebasen am Referenzende exakt.
- `c = 0`: `w ≡ 0`, `z = ½ − 0/0` ist NaN; NaN gilt nicht als entkommen ⇒ Inneres wie V1 (`z ≡ 0`).

### 2.3 Lambda-Julia

Bei festem `c = k` ist `δw = −k·δz` eine **exakte Ähnlichkeit**. Lambda-Julia ist daher der Julia-Modus von Mandelbrot bei `μ(k)` mit Mitte `W₀ = k(½ − Z₀)` (Festkomma), Zoom `/|k|` und Drehung `θ + arg(−k)`; Fluchttest über `z = ½ − w/k`. Zoom und Drehung des Arbeitsorts sind f64-Werte; ihr Rundungsfehler verschiebt Pixel um relativ `10^-16`, also `≈ 10^-13` Pixel.

### 2.4 Potenzturm (offen)

`z' = exp(z·Log c)` wird mit `w = λz`, `λ = Log c` zu `w' = λe^w` (Exponential-Orbit von 0 mit Parameter λ, um 1 versetzt; Plan §4.2). Dafür braucht es den Deep-Weg der Exponentialformel (Klasse K7, WP4b). Die Elementarfunktionen (`fz_num::Elem`, `CFixed::clog`) liegen seit P4-A vor; der Deep-Weg von `c·e^z` selbst noch nicht. Der Potenzturm bleibt deshalb in Welle B auf dem Standard-Weg.

## 3. Glitch-Detektor Σ (CPU, Validierung)

Herleitung: Plan §2.3. Umsetzung in `DeepContext::pixel_checked` bzw. `DeepOptions::detect`:

- `T` = Betrag der Ableitung nach dem Pixel. Alle 15 Formeln der Klassen K1/K2 sind lokal Ähnlichkeiten mit Spiegelungen (die Beträge falten nur), daher `|f'(z)| = d·|z|^{d−1}`: Julia-Modus `T ← |f'|·T` (exakt), Parameterebene `T ← |f'|·T + 1` (obere Schranke). BLA: `T ← |A|·T (+ |B|)`.
- Zuwachs je Schritt `ε·|δ|/(T·s)` mit `ε = 4·2^-53` (einige Rundungen), bei BLA-Sprüngen das ε der Tabelle.
- Entkommene Pixel mit `Σ > τ = 10^-3` Pixel bekommen `flags::APPROX` (markiert). **Innenpixel** werden nie markiert: In anziehenden Becken geht `σ → 0`, Σ explodiert, das Ergebnis ist aber stabil (Plan §2.3 Punkt 4, Fangbereich).
- Der Pfad rechnet in reinem floatexp (bitgleich zum gemischten Pfad, K5) und ist etwa doppelt so teuer; die App nutzt ihn nicht, die Validierung schon.
- **Grenze:** Σ ist eine Abschätzung erster Ordnung. Das „Leck“ im präzisionschaotischen Inneren der Betragsformeln (ein beschränkter chaotischer Orbit entkommt durch eine Rundung, [betragsformeln.md](betragsformeln.md)) erfasst er nicht (gemessen Σ ≈ 3·10^-13 an einem solchen Pixel).

## 4. GPU

- **Orbitpuffer:** Die Spuren liegen hintereinander (`[Startspur | kritische Spur]`), BLA-Tabellen ebenso. Der Zustand behält den **globalen** Index `m`; die Spur folgt aus `m ≥ base1` (`track_last`, `track_base` in `common.wgsl`), Rebasing setzt `m` auf den Anfang der Rebasing-Spur (`P.rb.x`). Der Pixelzustand wächst nicht (40 Byte dfexp).
- **Uniform** `Params` (784 Byte): hinten angehängt `tr` (Start und Ende der zweiten Spur, Ebenen, unterste Ebene), `rb`, `lam` (1/k für Lambda-Julia) und `bla1` (Ebenen der zweiten Spur). Der Hilfskernel `util.wgsl` liest nur den unveränderten Anfang.
- **Pixelabbildung** in `pixel_c` je Kernel (`KernelKey::Deep { map }`): Identität (Parameterebene, Julia), Kehrwert `−δp/(P(P+δp))`, Lambda `(δc/4)(2 − 2C − δc)`, je für die f32-Mantisse (CF) und double-float (CD). Julia: `pixel_c` liefert `δz₀`, der Kernel setzt `δc = 0` und prüft Flucht und Rebasing einmal vor dem ersten Schritt.
- **Komplexe Division** in double-float (`cd_div` über `df_div`): Quotient der hi-Teile, zwei Korrekturschritte `r = a − b·q`. **Die Teilquotienten müssen über `ONE` (1,0 aus dem Uniform) laufen:** Sonst vereinfacht der NVIDIA-Compiler `b·(a/b)` zu `a`, der Rest verliert genau den Rundungsfehler der Division, und das Ergebnis ist nur auf `2^-24` genau. Gemessen (Test `t_julia::wgsl_complex_division_is_accurate`): ohne Schutz `2^-24`, mit Schutz `2^-46`. Ohne die Korrektur wichen 4–7 % der Pixel eines Kehrwert-Bilds stabil von der CPU ab. Dieselbe Compiler-Eigenschaft kennt ADR 002 von `two_sum`.
- **Lambda-Fluchttest** in f32 aus der vollen Bahn `w = Z·2^ze + δ·2^ep` (makroskopisch) und `1/c`.

## 5. Validierung

Gemessen in [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §5 (Tests `fz-core/tests/julia_deep.rs`, `fz-gpu/tests/gpu/t_julia.rs`, `fz-engine/tests/engine.rs`).
