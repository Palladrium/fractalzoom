# Herleitung: Tiefzoom der transzendenten Klasse K7 (P4-C2, WP4b/WP6)

- **Stand:** 2026-12-05
- **Formeln:** Sinus `c·sin z`, cosh `cosh z + c`, Exponential `c·e^z`, Potenzturm `exp(z·Log c)`, Glynn `z^e + c`, Newton sin `z − tan z`, Collatz `(2 + 7z − (2 + 5z)·cos πz)/4` ([formeln.md](../spec/formeln.md) §3, §2.10).
- **Code:** Hochpräzision [`fz-core/src/hp_trans.rs`](../../crates/fz-core/src/hp_trans.rs) (Schritte mit Hilfswerten, Spurpläne, Referenz, Wiederverwendung), CPU [`fz-core/src/render/delta_trans.rs`](../../crates/fz-core/src/render/delta_trans.rs), GPU [`fz-gpu/src/wgsl/deep_trans.wgsl`](../../crates/fz-gpu/src/wgsl/deep_trans.wgsl) + Generator [`fz-gpu/src/trans.rs`](../../crates/fz-gpu/src/trans.rs), Mathebibliothek [gpu-mathebibliothek.md](gpu-mathebibliothek.md).
- **Gemeinsame Bausteine (C1):** Referenzsatz `fz_core::hpstep::{GenSet, compute_set}` (Spuren, Hilfswerte je Schritt, Spurende), Spurplan `special::plan`, GPU-Upload `fz_gpu::generic` ([k4k5-rational.md](k4k5-rational.md)). K7 hängt je eine delegierende Zeile in `map_for`, `aux_count`, `plan` an (Absprache [p4-welle-c-absprachen.md](../messungen/p4-welle-c-absprachen.md)).
- **Plan:** [tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §2.1 (Delta-Algebra), §2.4 (Rebasing auf singuläre Werte), §2.5 (Umschalten auf direkt), §4.2 (Potenzturm), §4.6 (K7).
- **Clean Room:** Mathematik eigen bzw. aus dem Plan; Differenzidentitäten sind Standard (Additionstheoreme). Kein Fremdcode.

## 1. Referenzsatz und Hilfswerte

Je Schritt rechnet der Festkomma-Schritt (`HpMap::step`) neben `Z_{m+1}` die Werte, die die Delta-Formel **relativ genau** braucht (Plan §2.1, „Grundregel für die Referenzwerte“). Sie stammen aus dem Bignum; aus dem gerundeten `Z` in floatexp nachgerechnet wären sie nur absolut auf `ε|Z|` genau.

| Formel | Hilfswerte je Schritt | Spuren (Parameterebene / Julia-Modus bzw. Pixelebene) |
|---|---|---|
| Sinus | `sin Z`, `cos Z`, `W = Z − (π/2 + kπ)`, `k` | Startspur ab π/2 (= kritischer Orbit) / Mitte + Orbit von π/2 |
| cosh | `sinh Z`, `cosh Z`, `W = Z − iπk`, `k` | Orbit von 0 + Orbit von iπ / Mitte + beide |
| Exponential, Potenzturm | `e^Z` (Mantisse und Exponent getrennt: relativ genau auch bei `Re Z ≪ 0`) | Orbit von 0 (asymptotischer Wert) / Mitte + Orbit von 0 |
| Glynn | `Z^e` (normiert: `z = z'·4^s`, `z'·√z'·8^s` bzw. `exp(e·Log z)` über Mantisse/Exponent) | Mitte + Orbit von 0 |
| Newton sin | `tan Z`, `1/cos² Z` (für `|Im Z| > 20` über `u = e^{±2iZ}`: `tan = ∓i(u − 1)/(u + 1)`, `1/cos² = 4u/(1 + u)²`) | Mitte |
| Collatz | `sin πZ`, `cos πZ` | Mitte |

**Festkomma-Überlauf** (`Fixed` < 2⁶³): `sinh 50`, `e^50`, `cosh(20π)` passen nicht. Der Schritt prüft vorher (`|Im Z| > 43` usw.) und beendet die Spur dort („offenes Ende“); der Hilfswert dieses letzten Index kommt aus floatexp. Die Pixel prüfen ihre Flucht am Vollwert selbst; am offenen Ende falten sie auf den kritischen Orbit oder rechnen direkt (§3). Damit ist die Fluchtgrenze 50 (bzw. 20 bei Collatz) unabhängig vom Festkomma-Bereich.

**Präzision:** `log2(Zoom) + log2(H) + 64 + 40` Bit (Potenzturm: Zoom im λ-Raum, `·|C|`).

## 2. Delta-Formeln

Mit `sin δ = δ·sinc δ`, `cos δ − 1 = −2 sin²(δ/2)`, `sinh δ = δ·sinc(iδ)`, `cosh δ − 1 = 2 sinh²(δ/2)`, `expm1`, `log1p` (alle relativ genau, `fz_num::RealFn` bzw. `trans.wgsl`):

| Formel | Δ = f(Z + δ, c) − f(Z, C) |
|---|---|
| Sinus | `C·Δs + δc·(sin Z + Δs)`, `Δs = cos Z·sin δ + sin Z·(cos δ − 1)` |
| cosh | `sinh Z·sinh δ + cosh Z·(cosh δ − 1) + δc` |
| Exponential | `Z_{m+1}·expm1 δ + δc·e^Z·(1 + expm1 δ)` (statt `C·e^Z`: §4) |
| Glynn | `Z^e·expm1(e·(log1p(δ/Z) + 2πik))`; `k` so, dass `Arg Z + Im log1p + 2πk = Arg(Z + δ)` (Hauptzweig, Schnitt auf der negativen reellen Achse); bei `Z = 0`: `δ^e` |
| Newton sin | `δ − sin δ·(1/cos² Z)/(1 − tan Z·sin δ + (cos δ − 1))` (aus `tan(Z+δ) − tan Z = sin δ/(cos Z·cos(Z+δ))`, `cos(Z+δ) = cos Z·(1 + (cos δ − 1) − tan Z·sin δ)`) |
| Collatz | `(7δ − 5δ·cos πz − (2 + 5Z)·Δc)/4`, `Δc = cos πZ·(cos πδ − 1) − sin πZ·sin πδ`, `cos πz = cos πZ + Δc` |

Geprüft gegen die Differenz zweier floatexp-Auswertungen (Test `delta_trans::k7_delta_formulas`).

## 3. Rebasing auf die Orbits der singulären Werte

- **Sinus** (Plan §4.6): kritische Punkte `q_k = π/2 + kπ`, `c·sin(q_k + w) = (−1)^k·c·cos w`. Statt eines Vorzeichenbits (Plan §2.4 Punkt 3) genügt **gar keins**: Die Flucht `|Im z| > 50` und die Dynamik sind ungerade (`f(−z) = −f(z)`), das Ergebnis eines Pixels hängt also nicht vom Vorzeichen ab. Faltung: `w = (W + δ) mod π` (W relativ genau aus dem Bignum); ist `|w| < |δ|` oder endet die Spur, dann `δ ← w` auf dem Orbit von π/2 bei `m = 0`. Der Wert wechselt dabei seine Darstellung (`z → ±z − kπ`), die Folgewerte sind bis aufs Vorzeichen gleich; auch der Detektor bleibt richtig, weil `|∂z/∂p|` sich nicht ändert.
- **cosh:** `q_k = iπk`, `cosh(iπk + w) = (−1)^k cosh w`. Gerades k → Orbit von 0 mit `δ = w`; ungerades k → Orbit von iπ (`cosh(iπ + w) + c = c − cosh w`, gleicher Wert). Zwei kritische Spuren, keine Vorzeichen.
- **Exponential / Potenzturm:** kein kritischer Punkt; der asymptotische Wert 0 ist Startwert des Orbits (Parameterebene: die Referenz selbst). Rebasing `|Z + δ| < |δ|` → `δ ← Z + δ`, `m = 0`. **Multiplikativer Schritt** (Plan §4.6, Zusatzregel): Bei `Re δ < −0,7` ist `|z'| < |δ'|`; der Vollwert entsteht relativ genau als `z' = e^δ·(Z_{m+1} + δc·e^Z)` und das Pixel rebased sofort (`δ ← z'`).
- **Glynn:** 0 ist kritisch (e > 1) und Verzweigungspunkt; Rebasing auf den Orbit von 0, der erste Schritt danach ist exakt `δ^e`.
- **Newton sin, Collatz:** kein festes Ziel (Plan §2.5, §4.6). Newton sin ist hyperbolisch (kritische Punkte = Wurzeln kπ, superanziehend; Pole harmlos): Perturbation bis zum Ende der Referenz, danach direkt in f64 (PtD). Collatz: unendlich viele kritische Punkte ohne geschlossene Form; Perturbation, Detektor Σ, am Spurende direkt.

## 4. Makroskopisches δ und die Rundung des Parameters (eigen, gemessen)

Zwei Befunde aus der Gegenprobe GPU = CPU:

1. **Auslöschung großer Terme:** Bei makroskopischem δ mit großem `|Im δ|` heben sich in den Delta-Formeln Terme der Größe `e^{|Im Z| + |Im δ|}` gegenseitig auf (Newton sin: `cos δ − tan Z·sin δ` mit `tan Z ≈ i`). Ab `|δ|² > 2⁻²⁰·max(1, |Z|²)` (bzw. `|δ|² > 1024`) rechnet ein Schritt deshalb **direkt** (Plan §2.5) und zieht die nächste Referenz ab.
2. **Systematischer Parameterfehler:** Ein direkter Schritt mit dem in f64 (bzw. double-float) gerundeten Parameter `C̃` verschiebt **jedes** Pixel um denselben Parameter `C̃ − C ≈ 2⁻⁵³|C|` – bei 10³⁰ das 10¹⁴-fache des Pixelabstands. Für Pixel im Inneren nahe einem fast parabolischen Rand (schwach anziehend) summiert sich das zur Flucht (gemessen: Exponential-Parameterebene, GPU, 26 stabile Fehler von 5.184). Abhilfe: Der Parameter kommt in Vollwert-Schritten **nur über Referenzwerte aus dem Bignum** vor, deren Rundung je Schritt wechselt:
   - Exponential: `C·e^Z = Z_{m+1}` (auch im gewöhnlichen Delta-Schritt);
   - Sinus: `C = Z_{m+1}/sin Z` (bei `|sin Z| < 10⁻³` der gerundete Wert);
   - cosh, Glynn: Differenz `cosh z − cosh Z` bzw. `z^e − Z^e` (c hebt sich auf);
   - Newton sin, Collatz: ohne Parameter.
   Danach 0 stabile Fehler bei Exponential und Potenzturm.

**Überlauf auf der GPU:** `e^δ` mit `Re δ > 88` (Referenz weit links, Pixel nicht) läuft in f32 über; `k_expm1` nimmt dann `e^δ` als Mantisse + Exponent (`tcd_exp`).

## 5. Potenzturm über die Parametertransformation (Plan §4.2)

`w = λz`, `λ = Log c`: `w' = λ·e^w`, `w₀ = λ`, also `w_n = u_{n+1}` mit dem Exponential-Orbit `u` von 0 beim Parameter λ.

- **Referenz:** Exponential-Satz im λ-Raum, `Λ = Log C` im Festkomma (`hp_trans::tetration_lambda`), `GenSet.formula = Tetration`.
- **Pixel:** `δλ = log1p(δp/P) + 2πik + (Log P − Λ_ref)` (CPU, Bignum-Versatz) bzw. `log1p(e/C_ref) + 2πik` mit `e = p − C_ref` (GPU); k aus den Argumenten, exakt für den Hauptzweig (Unstetigkeit der Formel auf der negativen reellen Achse).
- **Flucht** (formeln.md §3: `|z| > 10¹⁰` oder `Re(z·Log c) > 50`, Zählung des Potenzturms): am Exponential-Index j: `|u_j| > 10¹⁰·|λ|` → n = j − 1; `Re u_j > 50` und `j ≤ max_iter` → n = j; Höchstzahl der Exponential-Schritte `max_iter + 1`. `c = 0` → innen (wie V1).

## 6. Zahlentypen

- **CPU:** f64, solange der Pixelabstand ≥ 2⁻⁴⁰⁰ (Julia-Modus/Pixelebene 2⁻³⁰⁰) ist, sonst floatexp; wird ein f64-Schritt unendlich (Hilfswert außerhalb des f64-Bereichs), rechnet das Pixel in floatexp neu. Detektor Σ (Validierung) nur in floatexp.
- **GPU:** immer dfexp (`CD`: double-float mit gemeinsamem Exponenten), Kernel `deep_trans.wgsl` mit den Funktionen aus `trans.wgsl`; Pixelzustand wie C1 (δ, g, Spur, n; Bit 31 der Spur = direkter Modus). Keine Umskalierung: Die Kosten der Transzendenten überwiegen, und im Tiefzoom brauchen die relativen Funktionen nur 1–2 Reihenglieder.

## 7. Grenzen (ehrlich)

- **Transientes Chaos** (Plan §0 Punkt 4): Sinus, cosh, Exponential haben in der Parameterebene große Anteile von Pixeln, deren n schon bei 10⁻¹² Pixel Verschiebung springt (gemessen bis ≈ 18 %, [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §7). Jedes Verfahren liefert dort Zufallswerte; das Bild zeigt Körnung.
- **Exponential-Julia-Mengen** (Cantor-Bündel): Abseits der unendlich dünnen „Haare“ ist n über große Bereiche konstant; Auto-Zoom-Orte in der Tiefe sind meist einfarbig.
- **Collatz:** Perturbation ohne Rebasing-Ziel; die Orte entlang der reellen Achse sind chaotisch, Pixel mit langen Vorläufen werden durch den Detektor markiert, Nachreferenzen gibt es noch nicht (WP7).
- **Reduktion großer Argumente** auf der GPU nur bis `|x| < 2²⁰` (Collatz-/Sinus-Werte mit `|Re z|` > 10⁶ sind dort nicht genau).
