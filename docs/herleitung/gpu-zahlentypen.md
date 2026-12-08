# Herleitung: Zahlentypen des GPU-Kerns (f32r, floatexp, double-float, BLA)

- **Stand:** 2026-12-04
- **Code:** `crates/fz-gpu` (`src/ir.rs`, `src/codegen.rs`, `src/wgsl/arith.wgsl`, `src/wgsl/deep_scaled.wgsl`)
- **Grundlage:** [ADR 002](../entscheidungen/002-gpu-zahlentypen-und-dispatch.md), [K2/K3](../messungen/k2k3-gpu.md), [Formeln](../spec/formeln.md) 2.1–2.4
- **Clean Room:** eigene Herleitung aus der Spezifikation und den eigenen Prototypen K2/K3 und K5.

## 1. Das Problem

Im Deep-Weg rechnet jedes Pixel die Abweichung `δz` von einer Referenzbahn `Z` (Perturbation,
formeln.md 2.3). Bei Zoom 10³⁰⁰ ist `|δz|` etwa 2^-1000, weit unter dem kleinsten f32 (2^-126).
WGSL kennt auf allen Zielen nur f32; f64 fehlt unter DX12 und ist auf Consumer-GPUs langsam (K2).
Es braucht also einen größeren Exponentenbereich, ohne jeden Rechenschritt teuer zu machen.

## 2. floatexp (RF, CF)

Eine Zahl ist `m · 2^e` mit f32-Mantisse `m` (|m| in [0,5; 1)) und i32-Exponent `e`. Die Null hat
die Mantisse 0 und den Exponenten `ZE = −2^28`, damit beim Addieren immer der andere Summand gewinnt
und `ZE + e` nicht überläuft.

- **Normieren** ohne `frexp`: Der Exponent steht in den Bits 23–30 der f32-Mantisse. Man liest ihn
  aus, multipliziert mit `2^-be` (wieder über die Exponentbits gebaut) und addiert `be` zum
  Exponenten. Das ist exakt, weil nur mit Zweierpotenzen multipliziert wird.
- **Addieren:** beide Mantissen auf den größeren Exponenten bringen (`m · 2^(e − e_max)`, einer der
  Faktoren ist 1), addieren, normieren. Ist der Abstand größer als 126, verschwindet der kleinere
  Summand – er liegt dann ohnehin unter der f32-Auflösung.
- **Multiplizieren:** Mantissen multiplizieren, Exponenten addieren, normieren.
- `RF` ist eine reelle Zahl, `CF` eine komplexe mit gemeinsamem Exponenten (für BLA-Sprünge und die
  Ableitung der Distanzschätzung).

floatexp ist genau, aber jede Operation kostet ein Normieren. Deshalb ist es nur der „langsame Weg“.

## 3. Umskaliertes f32 (f32r)

**Idee:** Der Exponent von `δz` ändert sich von Schritt zu Schritt kaum. Man speichert
`δz = w · 2^ep` mit **einem** Exponenten `ep` pro Pixel und rechnet in `w` mit gewöhnlichem f32.
`ep` wird nur nachgeführt, wenn die größere Komponente von `w` den Bereich [2^-20, 2^20] verlässt
(geprüft nach jedem Schritt, **vor** Flucht-, Rebasing- und BLA-Test), nach dem Rebasing und nach
langsamen Schritten und BLA-Sprüngen.

**Nicht über `|w|²` prüfen:** `|w|²` läuft in f32 schon für `|w| < 2^-63` unter (0 bzw. Subnormal).
Das passiert beim schnellen Schritt bei `Z = 0` (nach dem Rebasing am Periodenende): `w' = w²·2^ep`
mit `ep ≥ -100` ist klein. Bis 2026-12-04 prüfte der Kern `|w|²`; die Norm war dann 0, das Pixel
wurde nicht umskaliert, und der BLA-Test (`|δz|² = 0 < R²`) erlaubte den längsten Sprung – ganze
Ringe mit falschen Iterationszahlen in der Tiefe (ADR 004, gpu-kern.md 3.6).

**Grade.** Setzt man `δz = w·2^ep` in eine Delta-Formel ein, haben die Terme verschiedene Potenzen
von `2^ep`. Jeder Teilausdruck bekommt einen *Grad* g: Referenzwerte (`X`, `Y`, Konstanten) Grad 0,
Abweichungen (`x`, `y`, `δc`) Grad 1, Produkte addieren die Grade. Gespeichert wird ein Ausdruck vom
Grad g als `v · 2^(g·ep)`. Beim Addieren zweier Terme mit verschiedenen Graden wird der höhere auf
den niedrigeren gebracht, also mit `2^((g1 − g2)·ep)` multipliziert (`SC1…SC4`, je Pixel
vorberechnet). Unterläuft dieser Faktor, ist der Term gegenüber dem anderen vernachlässigbar – genau
das richtige Verhalten. Das Ergebnis der Delta-Formel hat Grad 1 und ist wieder `w'`.

Beispiel Mandelbrot, `δz' = (2Z + δz)·δz + δc`:

```
t  = 2Z + w·SC1        (Grad 0: δz in „echte“ Größe gebracht)
w' = t·w + cs          (Grad 1; cs = δc · 2^-ep)
```

Das ist der Kern aus K2 – hier aber nicht von Hand, sondern aus derselben Formel-IR erzeugt, die
auch floatexp und double-float liefert.

**Betragsformeln.** `diffabs(A, a) = |A + a| − |A|` (formeln.md 2.1) braucht `A` (Grad 0) im Maßstab
von `a` (Grad 1): `A · 2^-ep`. Das kann überlaufen. Da `diffabs` nur vom Vorzeichen von `A` und
`A + a` abhängt, solange `|A| ≫ |a|`, wird `A·2^-ep` bei ±2^100 gekappt (`up_f`). Das ändert das
Ergebnis nicht, denn `|w|` ist höchstens 2^20.

**Wann f32 nicht reicht (langsamer Weg in floatexp):**

1. Die Referenz ist klein: `|Z| < 2^(−100/(d−1))` (d = Polynomgrad; sonst unterlaufen
   Grad-0-Produkte wie `Z^(d−1)`). Bei Betragsformeln gilt die Schwelle je Komponente
   (`−120/d`), weil dort auch das Vorzeichen einer winzigen Komponente zählt. Ist `Z` exakt 0
   (direkt nach dem Rebasing), ist der schnelle Schritt exakt, solange `ep` nicht zu klein ist.
2. `ep < −100` und `|Z|` nicht mindestens 2^50-mal größer als `|δz|`: Dann unterlaufen die Terme
   höheren Grades, obwohl sie zählen.
3. `δc` ist mehr als 2^100-mal größer als `δz` (`cs` liefe über).

Diese Fälle sind selten (wenige Schritte pro Rebasing). Messung: f32r rechnet dieselben
Iterationszahlen wie floatexp in jedem Schritt (Tests `deep_*`), ist aber 2–3× schneller.

## 4. double-float (DF, RD, CD) für die Qualitätsstufe

Eine DF-Zahl ist ein Paar `(hi, lo)` mit `hi + lo` als Wert und `|lo| ≤ ½ ulp(hi)` – rund 48 Bit.

- `two_sum(a, b)`: `s = a + b`, `bb = s·ONE − a`, Fehler `(a − (s − bb)) + (b − bb)`. Ohne das
  `ONE` (1,0 aus dem Uniform-Puffer) vereinfachen die NVIDIA-Compiler `(a + b) − a` zu `b` und der
  Fehlerterm wird 0 (K2/K3; der Selbsttest misst das beim Start: ungeschützt 4.746 von 65.536 exakt,
  geschützt alle).
- `two_prod(a, b)`: mit `fma(a, b, −a·b)`, wenn der Selbsttest fusioniertes fma meldet (Vulkan),
  sonst Dekker-Produkt mit Aufteilung durch 4097 (FXC unter DX12 fusioniert nicht).
- `dfexp` ist **dieselbe Umskalierung wie f32r**, nur mit DF statt f32 als Arithmetik und RD
  (DF + Exponent) im langsamen Weg. Die Schwellen sind strenger (`|Z| ≥ 2^(−70/(d−1))`), damit auch
  die lo-Teile im Normalbereich bleiben.

## 5. Eine Formel, vier Ausgaben (IR)

Jede der 15 Delta-Formeln steht einmal als Ausdrucksbaum in `ir.rs` (Operationen add, sub, mul,
neg, abs, diffabs, Konstante; komplexe Helfer, Horner für Multibrot). Daraus erzeugt der Generator:

| Modus | Verwendung | Arithmetik |
|---|---|---|
| `Plain` | Typ `f32` (Pixelabstand ≥ 2^-120) und direkte Iteration (`Z = 0` eingesetzt) | f32 |
| `ScaledF32` | f32r, schneller Weg | f32 mit Grad-Faktoren |
| `ScaledDf` | dfexp, schneller Weg | DF mit Grad-Faktoren |
| `Rf` / `Rd` | langsamer Weg | floatexp mit eigenem Exponenten je Zahl |

Gleiche Teilausdrücke werden nur einmal ausgegeben. Konstanten 2^k werden als exakte Skalierung
ausgegeben, andere ganze Konstanten als DF-Produkt. Die Shader entstehen zur Laufzeit je (Formel,
Weg, Zahlentyp, Merkmale) und werden zwischengespeichert. Für die Tests wertet dieselbe IR auch
dashu-Zahlen aus (Präzisions-Chaos-Test).

## 6. BLA auf der GPU

Die Tabelle aus `fz-core` (`BlaTable`, Einträge ab `m = 1 + i·2^L`) wird je Zahlentyp gepackt:
A und B als komplexes floatexp (f32- bzw. DF-Mantissen, gemeinsamer Exponent), der Radius als
`r²` (Mantisse abgerundet, damit er nie größer wird). Der Shader sucht von der untersten Ebene
aufwärts, solange `(m − 1)` durch `2^L` teilbar ist, der Sprung vor `max_iter` und vor dem
Referenzende endet und `|δz|² < r²` gilt (Vergleich über die Exponenten, ohne Überlauf). Der Sprung
`δz ← A·δz + B·δc` läuft in CF bzw. CD, danach wird `δz` wieder in `w·2^ep` zerlegt. Mit
Distanzschätzung gilt zusätzlich `D ← A·D + B`.

Ein Sprung zählt wie ein Schritt gegen das Budget; die Suche ist durch die Zahl der Ebenen (≤ 32)
begrenzt.

## 7. Compiler-Fallen (gemessen)

1. `two_sum` wird ohne `ONE`-Schutz wegoptimiert (NVIDIA, Vulkan und DX12).
2. FXC (DX12) fusioniert `fma` nicht → Dekker-Produkt.
3. **FXC erzeugt ungültigen Bytecode** („Negate modifier not allowed for operand #5“), wenn ein
   Vertauschen per `select`-Paar (`swapc`) eine negierte Eingabe bekommt (`rf_sub = rf_add(a, −b)`)
   und wenn `abs()` auf Ganzzahlen verwendet wird (naga übersetzt das mit einer Negation ohne
   Vorzeichen). Abhilfe: floatexp-Addition ohne Vertauschen (beide Summanden skalieren) und keine
   Ganzzahl-`abs`, Zweierpotenzen `2^-k` über `127 − k` statt über eine Negation.
4. Fehler beim Übersetzen meldet wgpu bei FXC als *interne* Fehler, nicht als Validierungsfehler.
   Der Kern fängt deshalb beide Arten ab (sonst bricht die Anwendung ab).

## 8. Grenzen der Genauigkeit

Betragsformeln haben im Inneren chaotische Attraktoren: Bahnen bleiben beschränkt, aber ihre
Lage hängt an jedem Rundungsbit. Ob ein Pixel dort nach 200 Schritten doch entkommt, ist schon für
f64 (53 Bit) Zufall (Test: dashu-Perturbation mit 24–53 Bit entkommt bei Pixeln, die mit ≥ 64 Bit
beschränkt bleiben). Kein Zahlentyp unter etwa 64 Bit kann diese Pixel „richtig“ rechnen; die
Tests weisen sie als *chaotisch innen* aus (≤ 2 %). Das betrifft CPU und GPU gleichermaßen.
