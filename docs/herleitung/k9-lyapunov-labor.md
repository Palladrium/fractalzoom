# Herleitung: Lyapunov tief (K9), neue Formeln aus dem Formel-Labor, Drehwinkel der Betragsformeln

- **Stand:** 2026-12-06 (P4 Welle C, Paket C4)
- **Plan:** [tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §2.1–§2.5, §4.8, §9, §11.5 (WP4c); Formel-Labor [bericht.md](../formel-labor/bericht.md) §5, §6; Entscheidung [ADR 005](../entscheidungen/005-referenzsaetze-hilfswerte-detektor.md).
- **Code:** [`hp_lyap.rs`](../../crates/fz-core/src/hp_lyap.rs), [`render/lyapunov_deep.rs`](../../crates/fz-core/src/render/lyapunov_deep.rs) (Lyapunov); [`hp_labor.rs`](../../crates/fz-core/src/hp_labor.rs), [`render/delta_hybrid.rs`](../../crates/fz-core/src/render/delta_hybrid.rs) (Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, gedrehte Faltung); [`rotfold.rs`](../../crates/fz-core/src/rotfold.rs) (Drehwinkel φ); [`render/standard_labor.rs`](../../crates/fz-core/src/render/standard_labor.rs) (Standard-Weg der neuen Formeln); [`render/c4.rs`](../../crates/fz-core/src/render/c4.rs) (Schnittstelle zur Engine).
- **Messung:** [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §9.
- **Clean Room:** eigene Herleitungen; Rebasing nach Zhuoran, „ein Orbit je kritischem Punkt bzw. je Phase“ nach Heiland-Allen (Quellen [Q2], [Q3], [Q5] der Planung). Kein Code fremder Fraktalprogramme gelesen.

## 1. Lyapunov (K9)

### 1.1 Abbildung und Fahrplan

Pixel `(A, B) = (Re p, Im p)`, Folge `S` der Länge `L` (nur A und B). Die logistische Abbildung `x' = r·x(1 − x)` lautet in `u = x − ½`

```
u' = r·(¼ − u²) − ½,      kritischer Punkt u = 0 (x = ½), Start x₀ = ½ ⇔ u₀ = 0.
```

Die Spezifikation ([formeln.md](../spec/formeln.md) §3.1) rechnet 50 Schritte Vorlauf mit Phase `n mod L` und beginnt danach die Summe wieder mit Phase 0. Der globale Schritt `n` hat deshalb die Phase

```
phase(n) = n mod L          (n < 50)
         = (n − 50) mod L   (n ≥ 50)
```

Teilt `L` die 50 nicht (z. B. „AAB“, „ABBA“, „BBBBBBAAAAAA“), springt der Fahrplan bei Schritt 50.

### 1.2 Delta-Formel

Referenz `U_n` beim Referenzparameter `(A₀, B₀)` (Bildmitte), Pixel `u = U + δu`, Rate `r = R + δr` mit `R ∈ {A₀, B₀}` nach der Phase und `δr ∈ {δA, δB}`:

```
δu' = r(¼ − u²) − R(¼ − U²) = −R·(2U + δu)·δu + δr·(¼ − u²)          (exakt)
```

`¼ − u² = (½ + u)(½ − u) = x(1 − x)` ist ein beschränkter Vollwert (f64 genügt: sein absoluter Fehler `ε/4` wirkt wie eine Verschiebung des Pixels um `ε/|T|` Pixelabstände, siehe §1.5). Hilfswerte braucht die Formel keine; `U` liegt mit Exponent je Komponente vor (`OrbitZ`).

### 1.3 Phasen-Spuren und Rebasing

Der einzige Ort, an dem Information verloren geht, ist der kritische Punkt `u = 0` (`∂u'/∂u = −2ru`). Wie bei Mandelbrot (Zhuoran) rebased ein Pixel, sobald `|u| < |δu|`: `δu ← u`, und es rechnet relativ zu einem Orbit weiter, der **genau bei 0 beginnt**. Weil die Abbildung von der Phase abhängt, braucht jede Phase einen eigenen Orbit von 0 („ein Orbit je Phase“, Heiland-Allen [Q2]). Ziel ist die Spur, deren Fahrplan ab hier mit dem des Pixels übereinstimmt:

| Spur | Start | Fahrplan | Ziel für Rebasing bei Schritt n |
|---|---|---|---|
| `P_j` (j = 0 … L−1) | `u = 0` in Phase j | periodisch `j, j+1, …` | n ≥ 50 mit `phase(n) = j` |
| `Q_n` (n = 1 … 49, nur wenn L ∤ 50) | `u = 0` bei Schritt n | echter Fahrplan mit Sprung bei 50 | Vorlauf, Schritt n |
| `Q_0` | `u = 0` bei Schritt 0 | echter Fahrplan | Hauptspur (Referenz) |

Teilt `L` die 50, fallen alle zusammen: `L` Spuren, `P_0` ist die Hauptspur. Sonst sind es `1 + L + 49` Spuren. Alle Spuren werden parallel im Festkomma gerechnet (`hp_lyap::compute_set`, zwei Produkte je Schritt); sie enden nur, wenn die Referenz entkommt (`|u| > 2²⁰`, Raten außerhalb von [0, 4]). Am offenen Spurende wechselt das Pixel mit `δu ← u` auf die passende Phasen-Spur (exakt, makroskopisches δu).

**Warum Spuren für den Vorlauf?** Ein Pixel nahe einer superstabilen Kurve kleiner Periode (`u_n = 0` für ein n < 50) rebased schon im Vorlauf. Ohne `Q_n` würde sein Fahrplan bei Schritt 50 von dem der Ziel-Spur abweichen; ein Wechsel mit makroskopischem δu würde dann die ganze Tiefeninformation löschen (gemessen: alle Pixel gleich). Mit `Q_n` bleibt jede Rechnung relativ zu einem exakten Orbit mit gleichem Fahrplan.

### 1.4 Exponent und Log-Boden (Nutzerentscheidung, Spezifikationsänderung)

```
λ = (1/N)·Σ_{k=0}^{N−1} ln max( |2·r_k·u_{k+1}|,  |2r_k|·min(σ_{k+1}, 2⁻²⁰) )
σ_k = |T_k|·s,   T_{k+1} = −2r_k·u_k·T_k + (¼ − u_k²)·e_{phase},   T_0 = 0
```

- `|r(1 − 2x)| = |2ru|`; die Summe nutzt den **Vollwert** `u = U + δu`, der dank Rebasing relativ genau ist.
- `T = ∂u/∂(A, B)` (zwei reelle Komponenten, `e_A = (1, 0)`, `e_B = (0, 1)`), in f64 mitgeführt und bei `|T| > 10¹⁵⁰` auf diesen Betrag zurückgeskaliert (nur der Betrag zählt, und nur unterhalb der Kappe).
- **Boden = Pixelauflösung:** Der feste Boden `10⁻³⁰` der flachen Spezifikation schneidet in der Tiefe die superstabilen Kurven (λ → −∞) ab und macht sie unsichtbar. Mit `σ` (Ausdehnung des Pixels in `u`) wird `ln|u|` dort über das Pixel gemittelt; für ein Intervall `[u − σ, u + σ]`, das 0 enthält, ist das `ln σ − 1`, also bis auf eine Konstante der Boden. Ergebnis: eine natürliche Kantenglättung; die Kurve erscheint als dunkle Linie mit logarithmischem Abfall.
- **Kappe 2⁻²⁰:** In chaotischen Bereichen wächst `σ` exponentiell; ohne Kappe würde der Boden jede Summe bestimmen. Mit der Kappe ändert er dort nur die seltenen Schritte mit `|u| < 2⁻²⁰` (Anteil ≈ 2·2⁻²⁰, Effekt auf λ ≈ 10⁻⁵, weit unter der Streuung).
- Der Standard-Weg (flach) behält `max(|…|, 10⁻³⁰)`; der Deep-Weg beginnt wie bei allen allgemeinen Klassen unter der f32-Grenze (Pixelabstand `< max(|Mitte|, 1)·2⁻²⁰`).
- **Mehr Iterationen in der Tiefe** (Nutzerentscheidung): Die automatische Iterationszahl der App (`autoiter.rs`, Tiefenregel `Standard·(1 + log₁₀ Zoom/2)^1,25`) gilt auch für Lyapunov: N = 1.000 → 32.000 bei 10³⁰, 136.000 bei 10¹⁰⁰. Strukturen brauchen nach Plan §4.8 etwa `N ≈ 50·log₁₀(Zoom)/λ`; die Tiefenregel liegt darüber (sicher, aber langsamer als nötig).

### 1.5 Fehler und Detektor

Der Rundungsfehler eines Schritts ist `≈ ε·|δu|` (Perturbation); im Pixelmaß `ε|δu|/σ`. Der Detektor summiert das (`LyapOptions::detect`, Validierung). In stabilen Bereichen konvergiert `T` gegen einen festen Vektor, `|δu| ≈ |T|·|Versatz|`, also Zuwachs `≈ ε·W` je Schritt (W = Bildbreite in Pixeln) – harmlos.

### 1.6 Ehrliche Grenzen

- **Chaos ist Rauschen in jeder Tiefe** (Plan §4.8): Benachbarte Pixel sind nach `ln(1/s)/λ` Schritten unabhängig. Danach ist jede Rechnung mit endlicher Mantisse (auch die Festkomma-Wahrheit mit `log2(1/s) + 128` Bit) eine andere Ziehung derselben Verteilung; λ streut mit ≈ `σ_ln/√N` (gemessen 0,03–0,05 bei N = 1.000). Die Validierung (§1.7) prüft deshalb, ob λ **innerhalb dieser Streuung** liegt.
- **Glatte Verläufe in großer Tiefe:** Ist `ln(1/s)/λ > 50 + N`, erreicht kein Pixel das Chaos; das Bild ist ein glatter Verlauf (gemessen bei 10³⁰¹ mit N = 1.000: alle Pixel exakt wie die Wahrheit). Strukturen (Fenster) gibt es bis etwa `10^(−λN/50)`; tiefer braucht mehr Iterationen.
- Am exakt superstabilen Punkt bestimmt der Boden das Bild (λ ≈ `½·ln s`, z. B. −114 bei 10¹⁰⁰).

### 1.7 Validierung

Wahrheit `deepcheck_parts/c4.rs::lyap_truth`: λ in Festkomma (`log2(1/s) + 128` Bit) mit derselben Tangente und demselben Boden. Je Pixel:

1. `|Δλ| ≤ 2⁻²⁰·max(1, |λ|)` (f32-Speicherung in `RawPixel::de`) → „exakt“;
2. sonst Streuung `s_λ` = größere der beiden Standardabweichungen von λ der Wahrheit (a) auf einem Kreis mit 16 Punkten und Radius 10⁻³ Pixel und (b) unter Rauschen auf f64-Niveau (16 Saaten, relativ 2⁻⁵³ je Schritt). „Innerhalb“: `|Δλ| ≤ 4·√2·s_λ` (Differenz zweier unabhängiger Ziehungen);
3. Pixel außerhalb, deren λ unter f64-Rauschen nicht streut, sind **echte Fehler**; streut es (Chaos), zählen sie als statistische Ausreißer. Zur Eichung läuft eine weitere verrauschte Wahrheit als **Kontrolle** durch dieselbe Schranke.

## 2. Formel-Labor: allgemeine Phasen-Schleife

Pol-Mandelbrot, Magnet-Potenz und Newton-Hybrid (und die gedrehte Faltung, §5) laufen über eine Pixelschleife nach dem Vorbild von C1 (`pixel_generic.rs`, [k4k5-rational.md](k4k5-rational.md) §5) mit einer Erweiterung: **Phasen**. Die Abbildung des Schritts `n` hängt von `n mod L` ab (L = 1 außer beim Newton-Hybrid). Jede Spur beginnt in einer Phase `φ_t` (Spurart `Center` = 0, `Phase(j)` = j); ihr Index m gehört zur Phase `(φ_t + m) mod L`. Sonderpunkte (kritische Punkte) haben eine Phase und zielen auf eine Spur, die dort in dieser Phase beginnt. Im Festkomma speichert jede Spur je Schritt den nächsten Sonderpunkt **derselben** Phase mit `W = Z − q` (relativ genau), das Pixel rebased bei `|W + δ| < |δ|`. Bei makroskopischem δ prüft es alle Sonderpunkte seiner Phase über den Vollwert; am offenen Spurende wechselt es auf den nächsten Spurstart seiner Phase. Zahlentyp wie C1: f64, wenn alle Eingänge in `[2⁻⁴⁰⁰, 2⁴⁰⁰]` liegen, sonst floatexp.

## 3. Pol-Mandelbrot `z' = z² + c + ε/(z − p)`

- **Start:** `z₀ = q₀`, ein kritischer Punkt (Nullstelle von `f'(z) = 2z − ε/(z − p)² = 0`, also `2z(z − p)² = ε`). Gewählt wird die Nullstelle nahe `p + √(ε/(2p))` (Newton ab dort; für ε = 0,15, p = 0,5 die reelle Nullstelle 0,805197, Formel-Labor §5.4). Im Festkomma: `Elem::poly_root` ab dem f64-Wert.
- **Delta (Taylor-Rest-Form, eigen):** mit `W = Z − p` und `A = f'(Z) = 2Z − ε/W²` aus dem Festkomma
  ```
  δ' = A·δ + δ²·(1 + ε/(W²·(W + δ))) + δc
  ```
  (aus `ε/(W+δ) − ε/W = −εδ/W² + εδ²/(W²(W+δ))`). Am kritischen Punkt verschwindet `A`; die Formel bleibt relativ genau (Test `pole_taylor_form_at_critical_point`: δ = 2⁻⁵⁰⁰, δ' ≈ 2⁻¹⁰⁰⁰, relativer Fehler < 2⁻⁴⁰). Der Pol ist harmlos (Plan §2.2); `W` ist relativ genau.
- **Spuren:** alle drei kritischen Punkte `q_j` (unabhängig von c); in der Parameterebene ist die Startspur selbst das Ziel für `q₀`.
- **Ausgänge:** Flucht `|z| > 1000`, Grad 2; Division durch exakt 0 (Pixel auf dem Pol) → entkommen.

## 4. Magnet-Potenz `z' = g(z)^b`, `g = (z² + c − 1)/(2z + c − 2)`

- **Ganzzahliges b** (2 … 16): `Δg` wie Magnet I ([k4k5-rational.md](k4k5-rational.md) §2.6) mit den Hilfswerten `[G, W, D_r, Z − 1]`, dann
  ```
  δ' = (G + Δg)^b − G^b = Δg·Σ_{k=0}^{b−1} (G + Δg)^k·G^{b−1−k}      (Horner)
  ```
- **Sonderpunkte und Spuren** wie Magnet I: Nullstellen von N (`f(q) = 0`) als Kopfspuren auf den Orbit von 0, kritischer Punkt `1 − c` von g; an den Nullstellen von g hat f zusätzlich die Ordnung b − 1 (dieselben Punkte).
- **Ausgänge:** Flucht `|z| > 100` mit Glättung nach Grad b, Konvergenz gegen den Fixpunkt 1 (`|z − 1|² < 10⁻⁸`).
- **Reelles b:** Standard-Weg über den Hauptzweig `exp(b·Log g)`. Tief nur für ganzzahliges b: Für reelles b wäre `δ' = G^b·expm1(b·log1p(Δg/G) + 2πi·b·k)` mit Zweigschnitt-Korrektur `k` nötig (wie Glynn, C2) – an der Schnittlinie ist die Formel selbst unstetig. Offen.

## 5. Newton-Hybrid: `z² + c` im Wechsel mit Newton für `z^m − 1`

- **Fahrplan** `params[1]`: 0 = AB, 1 = ABB, 2 = AAB; Grad `m = params[0]` ∈ {3, 4, 5}. Schritt A `z ← z² + c`, Schritt B `z ← ((m−1)/m)z + (1/m)z^{1−m}`.
- **Delta:** A: `δ' = (2Z + δ)δ + δc`; B (Partialbrüche wie Newton zᵈ − 1): `δ' = ((m−1)/m)δ − (1/m)·δ·S/(Z^{m−1}z^{m−1})`, `S = Σ_{i=0}^{m−2} zⁱZ^{m−2−i}`.
- **Kritische Punkte je Phase:** A hat `0`, B hat die m Wurzeln von `z^m − 1` (`N'(r) = 0`, superanziehende Fixpunkte von B). Je A-Phase eine Spur ab 0 (in der Parameterebene ist die Startspur das Ziel in Phase 0), je B-Phase und Wurzel eine Spur ab r (erster Wert `N(r) = r`). AB mit m = 4: 5 Spuren; ABB mit m = 5: 11.
- **Ausgänge:** Flucht `|z| > 1000` nach jedem Schritt; `z = 0` vor Schritt B → entkommen (frac 0). **Glättung** mit `d = 2^{(Zahl der A-Schritte)/L}` (AB √2, ABB 2^{1/3}, AAB 4^{1/3}; gemessen im Labor 1,412 bzw. 1,256): `FormulaId::effective_degree`.

## 6. Drehwinkel φ der Betrags- und Tricorn-Formeln

- **Formel:** `z' = e^{iφ}·F(z) + c`, `F` = quadratischer bzw. kubischer Teil der Formel (`formeln.md` §2.2), `φ = params[0]` in Grad. `e^{iφ}` ist für alle Wege das f64-Paar `(cos φ, sin φ)`; das Festkomma rechnet mit genau diesen Werten.
- **φ = 0:** Alle bisherigen Wege laufen unverändert (Deep-Weg K2 mit BLA, Standard-Weg CPU; im GPU-Standardkernel steht derselbe Ausdruck in einem Zweig `P.prm.x == 0`). Bitgleich.
- **φ ≠ 0, Delta:** `δz' = e^{iφ}·ΔF(Z, δz) + δc` mit der vorhandenen auslöschungsfreien Delta-Formel `ΔF` (`render::delta`, mit δc = 0). Rebasing auf den Orbit von 0 (Faltpunkt beider Achsen, `|z| < |δz|`) wie im K2-Weg; im Julia-Modus eine eigene Spur ab 0.
- **Weg:** Referenzsatz `hp_labor` (eine Phase, Festkomma-Faltung `rotfold::fold_hp`), Pixelschleife `delta_hybrid`; nur CPU (die Engine nimmt für φ ≠ 0 den GPU-Deep-Weg nicht).
- **BLA (offen):** Bei festen Vorzeichen ist der lineare Teil der Faltung die Ähnlichkeit `a·v` bzw. `a·conj(v)` ([bla.md](bla.md) §5). Mit Drehung wird daraus `(e^{iφ}a)·v` bzw. `(e^{iφ}a)·conj(v)`: Spiegelbit, `|a|`, Radius und die Kappe (Abstand zur Faltung, am Referenzwert vor der Drehung) bleiben, der Faktor von δc bleibt 1. Die Einbindung in den K2-Weg (`bla.rs`, `deep.rs`, GPU) steht noch aus; ohne BLA kostet ein Pixel `n` Schritte.
- **Tricorn:** Mit `w = e^{−iφ/3}z` wird `e^{iφ}·conj(z)² + c` zu `conj(w)² + e^{−iφ/3}c` – das Bild dreht sich nur (Tricorn 3: um −φ/4). Der Regler steht der Einheitlichkeit halber trotzdem dort.

## 7. Twist-Mandelbrot (nur flach)

`z' = z²·e^{iκ|z|²} + c` (Ikeda-Variante `e^{iκ/(1+|z|²)}`). Die Abbildung ist nicht konform: Der lineare Teil ist `a·δ + b·conj(δ)` mit `|b|/|a| → 1` für große |Z| (Formel-Labor §6.5). Eine Delta-Formel wäre auslöschungsfrei möglich (`T − 1 = 2i·sin(κΔN/2)·e^{iκΔN/2}`), aber ohne BLA für nicht-konforme Abbildungen und mit starker Anisotropie (Streifen in der Tiefe, Labor §7.1) lohnt der Tiefzoom nicht. Der Deep-Weg fehlt bewusst; die App zeigt in der Tiefe den Hinweis „Genauigkeitsgrenze“ (f64 bis etwa 10¹³).

## 8. GPU

- **Standard-Weg** (f32) für alle neuen Formeln und den Drehwinkel: `fz-gpu/src/codegen.rs` (`C4_STD_HELPERS`), Glättungsgrad über `effective_degree` (`job.rs`); Kreuztest `t_standard.rs`/`t_fzcore.rs` gegen die f64-Referenz.
- **Deep-Weg:** Lyapunov, Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid und gedrehte Faltung rechnen tief **nur auf der CPU**. Ein GPU-Kernel bräuchte Phasen im Zustand (Phase = n mod L, Rebasing nur auf Sonderpunkte gleicher Phase) – eine Erweiterung von `deep_generic.wgsl` (C1) bzw. ein eigener Kernel; offen.
