# Herleitung: Tiefzoom der rationalen Klassen K4 (Newton, Halley) und K5 (Nova, Magnet I/II)

- **Stand:** 2026-12-05 (P4 Welle C, Paket C1)
- **Plan:** [tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §2.1–§2.5, §3, §4.3, §4.4, §5; Entscheidung [ADR 005](../entscheidungen/005-referenzsaetze-hilfswerte-detektor.md).
- **Code:** [`fz-core/src/hpstep.rs`](../../crates/fz-core/src/hpstep.rs) (Hochpräzision, Referenzsätze), [`fz-core/src/special.rs`](../../crates/fz-core/src/special.rs) (Sonderpunkte, Spurplan), [`fz-core/src/render/delta_rational.rs`](../../crates/fz-core/src/render/delta_rational.rs) (Delta-Formeln), [`fz-core/src/render/pixel_generic.rs`](../../crates/fz-core/src/render/pixel_generic.rs) (Pixelschleife), [`fz-gpu/src/generic.rs`](../../crates/fz-gpu/src/generic.rs) und [`wgsl/deep_generic.wgsl`](../../crates/fz-gpu/src/wgsl/deep_generic.wgsl) (GPU).
- **Messung:** [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §6.
- **Clean Room:** eigene Herleitungen; Rebasing nach Zhuoran, „ein Orbit je kritischem Punkt“ nach Heiland-Allen (Quellen [Q2], [Q5] der Planung).

## 1. Verfahren in Kürze

Schreibweise: Referenz `Z` (Hochpräzision), Pixel `z = Z + δ`, Parameter `c = C + δc` (Parameterebene) bzw. fest `c = k` (Julia-Modus, `δc = 0`). Die Newton-Formeln haben keinen Parameter; ihre Pixelebene ist eine Julia-Ebene (`z₀ = p`).

1. **Referenzsatz** (`GenSet`): Startspur (Bildmitte bzw. Startwert der Formel) und Spuren der **Sonderpunkte** beim Referenzparameter: kritische Punkte (Rebasing-Ziele), Wurzeln (konstante Spuren), Zyklen. Je Schritt **Hilfswerte** aus dem Festkomma, die in den Delta-Formeln relativ genau sein müssen, und der **nächste Sonderpunkt** mit `W = Z − q` aus dem Festkomma.
2. **Delta-Formeln** ohne Auslöschung (§2), an kritischen Punkten in Taylor-Rest-Form (linearer Koeffizient aus dem Bignum).
3. **Rebasing** auf die Spur des Sonderpunkts `q`, sobald `|W + δ| < |δ|` (das Pixel liegt näher an `q` als an der Referenz): `δ ← W + δ = z − q`, Index ← Stelle von `q` in der Ziel-Spur. Exakt, weil die Ziel-Spur genau durch `q` läuft.
4. **Spurende:** konvergierte Spur = konstante Fortsetzung (Fixpunkt), exakte Fortsetzung (Kopfspur, §3), Zyklus; Flucht/Längengrenze: Rebasing auf die Spur mit dem nächsten Startwert (makroskopisches δ, Rechnung bleibt relativ zu einem exakten Orbit – das ersetzt „Umschalten auf direkt“, Plan §2.5, ohne zweiten Codeweg).

## 2. Delta-Formeln

### 2.1 Newton zᵈ − 1 (d = 3, 4, 5)

`N(z) = z − (zᵈ − 1)/(d z^{d−1}) = ((d−1)/d)·z + (1/d)·z^{−(d−1)}` (Partialbrüche). Mit
`z^{−k} − Z^{−k} = −δ·Σ_{i=0}^{k−1} zⁱZ^{k−1−i} / (z^k Z^k)`:

```
Δ = ((d−1)/d)·δ − (1/d)·δ·S / (Z^{d−1}·z^{d−1}),   S = Σ_{i=0}^{d−2} zⁱ Z^{d−2−i}
d = 3: S = z + Z;   d = 4: S = z² + zZ + Z²;   d = 5: S = (z + Z)(z² + Z²)
```

Der einzige freie kritische Punkt ist der Pol 0 (doppelter Pol auf der Zahlenkugel, Bild ∞ = abstoßender Fixpunkt). Pole erhalten relative Information (Plan §2.2), `Z` liegt relativ genau vor (Orbitwert mit Exponent je Komponente). Kein Hilfswert.

### 2.2 Newton z³ − 2z + 2

`N = 2z/3 + h`, `h = ((4/3)z − 2)/(3z² − 2)`; Ausmultiplizieren des Zählers von `h(z) − h(Z)` gibt

```
Δ = (2/3)δ + δ·[6(z + Z) − 4Zz − 8/3] / [(3z² − 2)·Q],   Q = 3Z² − 2 (Hilfswert),  3z² − 2 = Q + 3δ(2Z + δ)
```

Pole ±√(2/3) über `Q` relativ. Der freie kritische Punkt 0 liegt im superanziehenden 2-Zyklus 0 → 1 → 0 (Fangbereich, periodische Spur).

### 2.3 Newton z⁸ + 15z⁴ − 16

Kreuzmultiplikation mit `P = p(Z)`, `P' = p'(Z)` (Hilfswerte):

```
Δ = δ − (Δp·P' − P·Δp') / (P'·(P' + Δp'))
Δp  = δ(z + Z)(z² + Z²)(z⁴ + Z⁴ + 15)
Δp' = δ[8·Σ_{i=0}^{6} zⁱZ^{6−i} + 60(z² + zZ + Z²)]
```

Die vier freien kritischen Punkte (Nullstellen von `p''` außerhalb der Pole, `z⁴ = −45/14`) **konvergieren zu den Wurzeln √2(±1 ± i)** (nachgerechnet, 200 Schritte); die Abbildung ist hyperbolisch, Rebasing auf sie ist unnötig. Die O(δ)-Auslöschung der Kreuzform an den Wurzeln (`N'(r) = 0`) betrifft nur Pixel im anziehenden Becken (Ergebnis stabil).

### 2.4 Halley z³ − 1

`H = z(z³ + 2)/(2z³ + 1) = z/2 + (3/2)·z/(2z³ + 1)` und `z/D(z) − Z/D(Z) = δ[1 − 2zZ(z + Z)]/(D(z)D(Z))`:

```
Δ = δ/2 + (3/2)·δ·[1 − 2zZ(z + Z)] / (D·D_r),   D_r = 2Z³ + 1 (Hilfswert),  D = D_r + 2δ(z² + zZ + Z²)
```

`H' = 2(z³ − 1)²/(2z³ + 1)²`: alle 6 kritischen Punkte liegen auf den Wurzeln – Perturbation ist ohne Rebasing exakt.

### 2.5 Nova (Taylor-Rest-Form)

`f = g(z) + c`, `g = (1 − R/3)z + (R/3)/z²`. Mit `1/z² − 1/Z² + 2δ/Z³ = δ²(3Z + 2δ)/(Z³z²)`:

```
Δ = g'(Z)·δ + (R/3)·δ²·(3Z + 2δ)/(Z³·z²) + δc,     g'(Z) = (1 − R/3) − (2R/3)/Z³  (Hilfswert)
```

Kritische Punkte von g: `z³ = 2R/(3 − R)`, also drei (`q_j = ∛(2R/(3−R))·ωʲ`); für R = 1 die Einheitswurzeln. `g'(Z)` kommt aus dem Festkomma; außerhalb von `|Z| ∈ [2⁻²⁰, 2²⁰]` überwiegt einer der beiden Terme, dort genügt floatexp.

### 2.6 Magnet I

`f = g²`, `g = N/D`, `N = z² + c − 1`, `D = 2z + c − 2`. Wegen `∂N/∂c = ∂D/∂c = 1` ergibt Kreuzmultiplikation exakt (Plan §4.4)

```
Δg·D·D_r = δ·W + δ²·D_r − δc·(Z − 1)²,   W = N'D − ND' = 2(Z − 1)(Z − 1 + C)
D = D_r + 2δ + δc,   Δf = Δg·(2G + Δg)
```

Hilfswerte `[G = g(Z), W, D_r, Z − 1]`, alle aus dem Festkomma; `W` in Faktorform (relativ genau an seinen Nullstellen 1 und 1 − C). `G` ist relativ genau an den Nullstellen ±√(1 − C) von N, wo `f' = 2Gg'` verschwindet.

### 2.7 Magnet II

`g = N₃/D₃`, `N₃ = z³ + 3(c−1)z + (c−1)(c−2)`, `D₃ = 3z² + 3(c−2)z + (c−1)(c−2) + 1`. Beide hängen über `E(z) = 3z + c + C − 3` gleich von c ab (`N₃(z,c) − N₃(z,C) = D₃(z,c) − D₃(z,C) = δc·E`). Taylor in δ (Polynome) und `D₃ − N₃ = −(z − 1)³` geben

```
Δg·D·D_r = δ·W + 3δ²·D_r·(Z − G) + δ³·D_r − δc·E·(Z − 1)³
D = D_r + δ(6Z + 3(C − 2)) + 3δ² + δc·E,   Δf = Δg·(2G + Δg)
```

**Befund (eigen):** `W = N₃'D₃ − N₃D₃' = 3(z − 1)²(z − 1 + c)²` – die kritischen Punkte von g sind nur 1 (Fixpunkt) und 1 − c, je **doppelt**. Außerdem gilt `g(1 − c) = 1 − c` (mit `u = c − 1`: `N₃(−u) = −u(u+1)²`, `D₃(−u) = (u+1)²`). Deshalb verschwindet am kritischen Punkt 1 − C auch der δ²-Koeffizient; er braucht `Z − G` relativ genau (fünfter Hilfswert, aus dem Festkomma). `W` steht in Faktorform im Hilfswert.

### 2.8 Prüfung

Einheitstest `delta_equals_hp_difference`: jede Delta-Formel gegen die Differenz zweier Festkomma-Schritte (1280 Bit) an drei Punkten und `|δ|` = 10⁻³, 10⁻³⁰, 10⁻³⁰⁰ (mit `δc = 0,3·δ` bei Nova/Magnet), in floatexp und – bis 10⁻²⁰⁰ – in f64: relativer Fehler < 2⁻⁴⁰. Dazu `nova_taylor_form_at_critical_point` (Z = q, `g'(q) = 0`, δ = 2⁻⁹⁰¹) , `nova_general_relaxation` (R = 1,5 + 0,3i) und `magnet2_third_order_at_one_minus_c` (Z = 1 − C exakt, `W = Z − G = 0`, δ' von dritter Ordnung ≈ 2⁻⁹⁰⁰, relativ < 2⁻⁴⁰ gegen den Festkomma-Schritt).

## 3. Sonderpunkte und Spuren

| Formel | Spuren außer der Startspur | Sonderpunkte (Art → Ziel) |
|---|---|---|
| Newton zᵈ − 1, z⁸ + 15z⁴ − 16, Halley | je Wurzel eine konstante Spur | Wurzeln (anziehend) → konstante Spur |
| Newton z³ − 2z + 2 | dazu periodische Spur [0, 1] | Wurzeln; 0 → (Zyklus, 0), 1 → (Zyklus, 1) |
| Nova | je kritischem Punkt q_j eine Spur (Parameterebene mit R = 1: q₀ = 1 = z₀ ist die Startspur selbst) | q_j (kritisch) → Spur von q_j |
| Magnet I | Spur des kritischen Werts 0 (Parameterebene: Startspur, z₀ = 0); Kopfspuren [±√(1−C)] mit Fortsetzung auf die 0-Spur; Spur von 1 − C | ±√(1−C), 1 − C (kritisch) |
| Magnet II | wie Magnet I mit den drei Nullstellen von N₃ (Kopfspuren) und 1 − C | Nullstellen von N₃, 1 − C |

- **Hochpräzision:** Wurzeln und kritische Punkte per `Elem::poly_root` (f64-Startwerte aus `poly_roots_f64`, Newton mit Präzisionsverdopplung), `±√(1 − C)` per `csqrt`; doppelte (Verzweigungsparameter) werden nur einmal geführt.
- **Kopfspur:** Ist `f(q)` Startwert einer anderen Spur (Magnet: `f(±√(1−C)) = 0`), hat die Spur von q nur einen Wert; am Ende geht es exakt auf der anderen Spur weiter (`TrackEnd::Continue`). So entfällt das Doppeln langer Orbits.
- **Parameterabhängige kritische Punkte** (Magnet): Gerechnet wird mit `q(C)`. Das Pixel hat `q(c)`; der Test `|W + δ| < |δ|` ist eine Auswahlregel, die Genauigkeit kommt aus der Exaktheit des Rebasings (Fehler bleibt `ε|δ|`, also im Pixelmaß `ε·Bildbreite`, Plan §2.3). Der Zusatzterm `q(c) − q(C)` aus Plan §2.4 Punkt 2 ist deshalb nicht nötig.
- **Spurende im Festkomma:** Konvergenz bei Schrittweite < 2^(−Bits+16) (Konstante), Flucht bei `|Z| > R` (Newton/Halley 10¹⁰, Nova 10⁶, Magnet 100) bzw. Überlauf/Division durch 0, Länge `max_iter + 1`.
- **Festkomma-Überlauf** (`|x| < 2⁶⁴`): Die Schritte benutzen überlauffreie Formen (`w = 1/z` bei großem `|z|`), Werte über 2⁶⁰ gelten als entkommen; Hilfswerte bei großem `|z|` entstehen in floatexp (dort gibt es keine Auslöschung).

## 4. Hilfswerte

| Formel | Hilfswerte je Schritt |
|---|---|
| Newton zᵈ − 1 | – |
| Newton z³ − 2z + 2 | `Q = 3Z² − 2` |
| Newton z⁸ + 15z⁴ − 16 | `P = p(Z)`, `P' = p'(Z)` |
| Halley z³ − 1 | `D_r = 2Z³ + 1` |
| Nova | `g'(Z)` |
| Magnet I | `G`, `W = 2(Z−1)(Z−1+C)`, `D_r`, `Z − 1` |
| Magnet II | `G`, `W = 3(Z−1)²(Z−1+C)²`, `D_r`, `Z − 1`, `Z − G` |

Festkomma hat absolute Genauigkeit 2^(−Bits); mit `Bits = log2(Zoom) + log2(H) + 104` ist ein Wert relativ genau, solange er größer als etwa der Pixelabstand ist. Kommt die Referenz einem Sonderpunkt noch näher, übernimmt der nächste Term (δ², δ³) die Führung – der absolute Fehler des linearen Koeffizienten ist dann vernachlässigbar.

## 5. Pixelschleife (CPU)

Zustand `(δ, Spur t, Index m)`, Vollwert `z = Z^t_m + δ` in f64. Je Schritt:

1. Ausgang vor dem Schritt (Magnet: `|z| > 100` → entkommen mit Glättung Grad 2; `|z − 1|² < 10⁻⁸` → konvergiert), `n ≥ max_iter` → innen;
2. `δ ← Δf(Z^t_m, aux^t_m, δ, δc)`, Nachfolgeindex nach dem Spurende (§1 Punkt 4), `n += 1`; nicht endliches δ (Division durch exakt 0) → innen wie V1;
3. konvergente Formeln: `d = |z_{n+1} − z_n| < 10⁻⁹` → konvergiert (Wurzelindex der nächsten Wurzel, Glättung `1 − clamp(log2(ln d/ln ε), 0, 1)`), `|z| > R` → entkommen;
4. Rebasing (Sonderpunkt; bei `|δ| > 2⁻²⁴` alle Sonderpunkte über den Vollwert; offenes Spurende → nächster Spurstart).

**Zahlentyp:** Zustand in floatexp; ein Schritt läuft in f64, wenn Referenz, Hilfswerte, δ und δc in `[2⁻⁴⁰⁰, 2⁴⁰⁰]` liegen (oder 0) und das Ergebnis über 2⁻⁴⁸⁰ bleibt, sonst in floatexp. Beide Wege liefern in der Validierung dieselben Bilder (§6 der Messung: „Σ“ = floatexp, „schnell“ = gemischt).

**Detektor Σ** (Validierung, `GenericOptions::detect`): `T ← f_z·T (+ f_c)` aus der vollen Bahn, Zuwachs `ε|δ|/(|T|·s)` mit ε = 16·2⁻⁵³; ruht im Fangbereich und während das Pixel konvergiert (Schritt < 10⁻⁴). Markiert (`APPROX`) werden entkommene und konvergierte Pixel mit Σ > 10⁻³ Pixel.

**Wegwahl:** Wie Julia-Modus und K3 bis zur f32-Grenze des Standard-Wegs direkt (bitgleich zu V1), darunter Deep (`paramap::deep_plan`, `DeepPlan::is_generic`).

## 6. GPU

- **Zahlentyp:** komplexes double-float mit gemeinsamem Exponenten (`CD` aus `arith.wgsl`, ≈ 48 Bit) für δ und alle Zwischenwerte, ohne Umskalierung. ADR 004 zeigt, dass in der Tiefe nur eine double-float-Mantisse die Abnahme erfüllt; die rationalen Formeln brauchen Division (`cd_div` mit `df_div` und `ONE`-Schutz, paramap.md §4). Eine Komponente, die über 2¹²⁶-mal kleiner ist als die andere, fällt dabei weg – für holomorphe Formeln bedeutungslos.
- **Orbitpuffer:** je Schritt `R = NA + 3` Datensätze `[Z, aux…, W, Meta]` (double-float-Mantissen, Exponent je Komponente; Meta = Index des Sonderpunkts), Spuren hintereinander, globaler Schrittindex `g` im Zustand.
- **Tabelle** (Bindung 7): Spuren (Basis, Länge, Ende, Fortsetzung), Sonderpunkte (Ziel, Wert in f32), Kandidaten fürs Spurende, Wurzeln, Konstanten `C` und `R/3` in double-float.
- **Formelfunktionen** `g_delta`, `g_exit_before`, `g_exit_after` erzeugt `generic.rs` je Formel aus denselben Formeln wie §2 (CD-Arithmetik). Die IR (`ir.rs`) bleibt unverändert: Die komplexen Formeln sind kurz und lesen sich in `cd_*` besser als in reellen Knoten.
- **Zustand:** 32 Byte je Pixel (δ als CD, n, g, t), Budget und Kompaktierung wie alle Deep-Kernel (ADR 002).

## 7. Grenzen

- **Selbstähnlichkeit** der Newton/Halley-Bilder (Plan §4.3): Hyperbolische Julia-Mengen zeigen in jeder Tiefe konforme Kopien derselben Becken-Kreuzungen.
- **Iterationen:** Newton-Pixel brauchen etwa 1,75·log2(Zoom) (z³ − 1) bis 6·log2(Zoom) Schritte (z⁸ + 15z⁴ − 16); die automatische Iterationszahl der App (Tiefenregel) deckt das ab.
- **Nova bei R ≠ 1:** z₀ = 1 ist dann kein kritischer Punkt; die Startspur ist eine gewöhnliche Spur, die drei kritischen Punkte haben eigene Spuren.
- **Kein BLA** für K5 (Plan §2.7: optional); Kosten wachsen linear mit den Iterationen.
