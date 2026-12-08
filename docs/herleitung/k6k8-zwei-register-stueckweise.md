# Herleitung: Tiefzoom der Klassen K6 (zwei Zustandsregister) und K8 (stückweise)

- **Stand:** 2026-12-06 (P4 Welle C, Paket C3)
- **Umfang:** K6 Phoenix, Manowar, Spider; neu aus dem Formel-Labor (P9) **Fibonacci-Mandelbrot** und **Fibonacci-Celtic**; K8 Barnsley I, II, III und Sierpiński. Parameterebene und Julia-Modus (wo es ihn gibt), CPU und GPU.
- **Plan:** [tiefzoom-alle-formeln.md](tiefzoom-alle-formeln.md) §2.3–§2.6, §4.5, §4.7, §4.9, §10 E4; Formel-Labor [bericht.md](../formel-labor/bericht.md) §5.1, §5.3, §6.2; Bausteine von C1 ([k4k5-rational.md](k4k5-rational.md)), Absprachen [p4-welle-c-absprachen.md](../messungen/p4-welle-c-absprachen.md).
- **Code:** [`fz-core/src/hp_two.rs`](../../crates/fz-core/src/hp_two.rs) (Hochpräzision, Referenzsätze), [`render/delta_two.rs`](../../crates/fz-core/src/render/delta_two.rs) (Delta-Formeln K6, Pixelschleife, Detektor, Nachreferenzen), [`render/delta_piecewise.rs`](../../crates/fz-core/src/render/delta_piecewise.rs) (Barnsley), [`render/sierpinski_exact.rs`](../../crates/fz-core/src/render/sierpinski_exact.rs) (Bitalgorithmus), [`fz-gpu/src/two.rs`](../../crates/fz-gpu/src/two.rs) und [`wgsl/deep_two.wgsl`](../../crates/fz-gpu/src/wgsl/deep_two.wgsl) (GPU), Validierung [`examples/deepcheck_parts/two.rs`](../../crates/fz-core/examples/deepcheck_parts/two.rs).
- **Messung:** [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §8.
- **Clean Room:** eigene Herleitungen; Rebasing nach Zhuoran und „ein Orbit je kritischem Punkt“ nach Heiland-Allen (Quellen [Q2], [Q5] der Planung), Glitch-Korrektur mit Nachreferenzen nach Pauldelbrot [Q1]. Kein Code fremder Fraktalprogramme.

## 1. Verfahren in Kürze

Schreibweise wie im Plan: Referenz `(Z, W)` (Hochpräzision), Pixel `z = Z + δz`, `w = W + δw`, Parameter `c = C + δc` (Parameterebene) bzw. fest `c = k` (Julia-Modus, `δc = 0`).

1. **Referenzsatz** (gleiches Format wie K4/K5/K7, `hpstep::GenSet`): Spur 0 = Startspur (Startwert der Formel bei `C` bzw. Referenzpunkt bei `k`). Je Schritt `Z_m` und als **Hilfswerte** das zweite Register `W_m` (bzw. das wandernde `c_m` bei Spider), bei Fibonacci-Celtic zusätzlich `P_m = Z_m·W_m`, bei Barnsley II `Q_m = Z_m·C` – jeweils aus dem Festkomma, also relativ genau (auch das Vorzeichen von `Re P` bzw. `Im Q`).
2. **Nullspur:** Orbit des Zustands 0 (`(0, 0)` bzw. `z = 0`) beim selben Parameter, falls die Startspur nicht schon dort beginnt. Sie ist das einzige Rebasing-Ziel: am **kritischen Punkt** (Fibonacci, Barnsley III) und am **offenen Spurende** aller Formeln. Weil sie exakt bei 0 beginnt, ist `δ ← Vollwert` exakt; die Rechnung bleibt danach relativ zu einem hochgenauen Orbit, auch wenn δ makroskopisch ist (das ersetzt „Umschalten auf direkt“, Plan §2.5, ohne zweiten Codeweg und ohne gerundetes `c`).
3. **Delta-Formeln** ohne Auslöschung (§2–§4).
4. **Detektor Σ** (Plan §2.3) mit zwei Registern und **Nachreferenzen** (Plan §2.6) für Formeln ohne festes Rebasing-Ziel (§3).
5. **Sierpiński:** exakter Bitalgorithmus ohne Referenz (§5).

## 2. Zwei Register: Delta-Formeln

| Formel | Zustand | Schritt | δz' | δw' |
|---|---|---|---|---|
| Phoenix (Manowar: P = 1) | `(z_n, z_{n−1})` | `(z² + c + P·w, z)` | `(2Z + δz)·δz + δc + P·δw` | `δz` |
| Spider | `(z_n, c_n)` | `(z² + k, k/2 + z² + k)` | `(2Z + δz)·δz + δk` | `δk/2 + δz'` |
| Fibonacci-Mandelbrot | `(z_n, z_{n−1})` | `(z·w + c, z)` | `W·δz + Z·δw + δz·δw + δc` | `δz` |
| Fibonacci-Celtic | `(z_n, z_{n−1})` | `(absre(z·w) + c, z)` | `diffabs(Re P, Re δP) + i·Im δP + δc` mit `δP = W·δz + Z·δw + δz·δw` | `δz` |

Alle Formen sind exakte Polynome bzw. `diffabs` (Plan §2.1); keine Differenz zweier großer Werte. Die Startwerte:

| Formel | Parameterebene `(z₀, w₀)`, Pixel-δ | Julia-Modus |
|---|---|---|
| Phoenix, Manowar | `(0, 0)`, `δ₀ = (0, 0)` | `(p, 0)`, `δ₀ = (δp, 0)` |
| Spider | `(0, c)`, `δ₀ = (0, δc)` | – |
| Fibonacci | `(params[0], params[1])` reell, `δ₀ = (0, 0)` | `(p, p)`, `δ₀ = (δp, δp)` |

### 2.1 Fibonacci: kritische Gerade mit einem kritischen Wert (Rebasing)

Die Jacobi-Matrix von `F(z, w) = (z·w + c, z)` ist `[[w, z], [1, 0]]` mit `det = −z`. Kritisch ist die ganze Gerade `z = 0`, sie wird aber auf **einen** Punkt abgebildet: `F(0, w) = (c, 0)` (Formel-Labor §6.2). Damit gilt dieselbe Lage wie bei Mandelbrot (eigen):

- Ist `|z| < |δz|` (das Pixel liegt näher an der kritischen Geraden als an der Referenz), dann `(δz, δw) ← (z, w)` auf der Nullspur, Index 0 (Zustand `(0, 0)`). Der nächste Schritt rechnet mit der normalen Delta-Formel bei `Z = W = 0`:
  ```
  δz' = 0·δz + 0·δw + δz·δw + δc = z·w + δc      relativ zu Z₁ = C,  W₁ = 0
  δw' = z
  ```
  Exakt, und `z·w` ist klein, weil `z` klein ist. Der absolute Fehler von `w` (makroskopisch, `ε|w|`) geht nur mit dem kleinen Faktor `z` ein, ist also relativ ε.
- Fibonacci-Celtic: `P = z·w` verschwindet ebenfalls auf `z = 0`, `absre(0) = 0`; dieselbe Regel mit `diffabs(0, a) = |a|`. Die Faltung `Re P = 0` ist wie bei Celtic ein Zweigwechsel ohne Informationsverlust (`diffabs` mit relativ genauem `Re P` aus dem Hilfswert).
- In der Parameterebene mit Startwerten 0 (Fibonacci-Mandelbrot Standard, Fibonacci-Celtic „Käfer“) ist die Startspur selbst die Nullspur: **ein** Orbit wie bei Mandelbrot. Sonst (Komet, Pfeil, Fisch, Julia-Modus) zwei Orbits – „ein Orbit je kritischem Punkt“.

### 2.2 Phoenix, Manowar, Spider: kein festes Rebasing-Ziel

- **Phoenix** ist eine komplexe Hénon-Abbildung: `det J = −P ≠ 0`, keine kritischen Punkte (Plan §4.5). Liegt `z` nahe 0, trägt das zweite Register die Information weiter. Genauigkeit geht nur an dynamisch gelegenen Faltungen (Tangenten stabiler und instabiler Richtungen) verloren; dafür gibt es kein festes Ziel. Rebasing auf `(0, 0)` mit `δ = (z, z_prev)` wäre ein Verlust (Plan §4.5). Also: **eine Referenz, Detektor, Nachreferenzen**. Am offenen Spurende (Referenz entkommen) rebased das Pixel auf die Nullspur (Parameterebene: Spur 0 selbst, exakt bei `(0, 0)`), damit gilt Plan §2.4 Punkt 5.
- **Spider:** `det J = z`, die Gerade `z = 0` ist kritisch, aber ihr Bild `(k, 3k/2)` hängt von `k` ab – kein fester kritischer Wert. Ein Rebasing-Ziel wäre ein eigener Orbit je Ereignis; genau das liefern Nachreferenzen (Plan §4.5). Der Zustand `(0, 0)` ist ein Fixpunkt (konstante Nullspur): Rebasing dorthin ist „direkt rechnen“.

### 2.3 Detektor mit zwei Registern

`T = ∂(z, w)/∂p·s` (Ableitung nach der Pixelrichtung, mal Pixelabstand), Schritt an der vollen Bahn:

| Formel | `T_z'` | `T_w'` |
|---|---|---|
| Phoenix | `2z·T_z + P·T_w + T_c` | `T_z` |
| Spider | `2z·T_z + T_w` | `T_w/2 + T_z'` |
| Fibonacci-Mandelbrot | `w·T_z + z·T_w + T_c` | `T_z` |
| Fibonacci-Celtic | `T_P = w·T_z + z·T_w`, `(sgn(Re P)·Re T_P, Im T_P) + T_c` (reelle Jacobi-Matrix) | `T_z` |

`T_c = s·e^{iθ}` in der Parameterebene (Pixelrichtung, Drehung θ), 0 im Julia-Modus; Start wie die Startwerte (`T₀ = (0, 0)`, Spider `(0, T_c)`, Julia `(s, 0)` bzw. Fibonacci `(s, s)`). Zuwachs je Schritt `ε·|δz'|/|T|` mit der Norm über beide Register (Spider: `ε·(|δz'| + |δk'|)`, dort entsteht in beiden Registern neuer Rundungsfehler; sonst ist `δw' = δz` eine Kopie ohne neuen Fehler). Die Norm über beide Register ist eine Abschätzung (Plan §2.3, „bei zwei Registern ist |T| eine Norm“); die Messung (§8 des Berichts) bestätigt sie: kein unmarkiertes Pixel außerhalb des erklärten Radius.

## 3. Nachreferenzen (Plan §2.6)

- **Markiert** ist ein entkommenes Pixel mit `Σ > τ = 10⁻³` Pixel, bei Barnsley I/II zusätzlich jedes Pixel mit einem Zweigwechsel, dessen Zuwachs allein `> τ` ist (§4.1) – gleich wie es endet.
- **Ablauf je Bild** (`TwoContext`, CPU): Die Kachel rechnet alle Pixel mit der Startreferenz. Markierte Pixel rechnet sie danach mit den vorhandenen Nachreferenzen (nächste zuerst) nach; was markiert bleibt, bekommt eine **neue Referenz am markierten Pixel mit dem größten n** (Hochpräzision wie die Startreferenz), dann wieder alle verbleibenden. Höchstens 16 Referenzen je Bild (Budget, `delta_two::MAX_REFS`); ein Pixel versucht die drei nächsten. **Erschöpfungsregel:** Behebt eine neue Nachreferenz weniger als 2 % (mindestens 16) der markierten Pixel, entstehen keine weiteren, und markierte Pixel versuchen nur noch die nächste – in präzisionschaotischen Gebieten (Barnsley-Parameterebene) hilft keine Referenz, dort bliebe sonst nur der Aufwand. Der Rest bleibt `APPROX` (Plan §12.3 Standard (a)). Die Nachreferenzen gelten für alle folgenden Bänder desselben Bildes.
- **In der App** laufen Detektor und Nachreferenzen nur für die Formeln ohne festes Rebasing-Ziel (Phoenix, Manowar, Spider, Barnsley I/II/III; `hp_two::needs_detector`); Fibonacci rechnet ohne Detektor (Rebasing wie Mandelbrot).
- Die Engine wählt wie bei K4/K5/K7 die Mitte bzw. das tiefste Pixel des vorigen Bildes als Startreferenz und ersetzt eine früh entkommene Referenz (`worth_replacing`).

## 3a. Zahlentyp der CPU: f64, skaliertes f64, floatexp

- **f64**, solange der Pixelabstand ≥ 2⁻³⁶⁰ ist (Referenzwerte vorab als f64 je Spur).
- **Skaliertes f64** darunter (eigen, statt floatexp): Abweichungen und Tangente als `ã·2^E` mit **einem** Exponenten E je Pixel (beide Register); Referenzwerte als f64. Terme zweiter Ordnung (`δz²`, `δz·δw`) bekommen den Faktor `S = 2^E`; unterläuft S zu 0, ist der Term relativ < 2⁻¹⁰⁰⁰ und darf fehlen. Vergleiche mit Referenzwerten (`diffabs` bei Fibonacci-Celtic, `diffmin` bei Barnsley III, Zweigwahl bei Barnsley I/II, Rebasing-Test) laufen über `X·2^-E` mit Sättigung (∞ ist für Vorzeichentests richtig). E wird nachgeführt, sobald `|ã|` 2^±64 verlässt.
  - Das Rebasing am kritischen Punkt (Fibonacci) rechnet den nächsten Schritt gleich mit: `δz' = z·w + δc` mit `w` als **unskaliertem** Vollwert, `δw' = z` – so muss das makroskopische `w` nie skaliert werden.
  - Nicht darstellbare Lagen (Sprung `±2C` bei Barnsley I/II tief unter 2⁻¹⁰⁰⁰, Überlauf) melden sich; das Pixel rechnet in floatexp neu.
  - Ergebnis: 5–10× schneller als floatexp, gleiche Bilder (Test `f64_and_floatexp_agree` vergleicht alle drei Wege).
- **floatexp** als Rückfall und für Tests (`TwoOptions::force_floatexp`).
- **Parallelität:** `two_tile` verteilt Pixelgruppen zu 32 Pixeln (nicht Zeilen) auf die Threads, weil die Engine teure CPU-Pixel in schmalen Bändern von 1–2 Zeilen rechnet.

## 4. Stückweise Abbildungen: Barnsley

### 4.1 Barnsley I und II: Zweigwechsel als Ereignis

`z' = (z − s)·c` mit `s = +1`, wenn `Re z ≥ 0` (I) bzw. `Re z·Im c + Re c·Im z = Im(z·c) ≥ 0` (II), sonst `s = −1`. Parameterebene `z₀ = c` (`δz₀ = δc`), Julia `z₀ = p`, `c = k`. Für Pixelzweig `s_p` und Referenzzweig `s_r` gilt exakt (eigen):

```
δz' = (z − s_p)·c − (Z − s_r)·C = δz·c + (Z − s_p)·δc + (s_r − s_p)·C
```

- **Gleicher Zweig** (`s_p = s_r`): affin, verlustfrei (`|f'| = |c|`).
- **Zweigwahl exakt:** I: Vorzeichen von `Re Z + Re δz` mit `Re Z` relativ genau (Orbitwert mit Exponent je Komponente); II: Vorzeichen von `Im Q + Im(δz·c + Z·δc)` mit dem Hilfswert `Q = Z·C` aus dem Festkomma. Bei exakt 0 gilt wie in der Spezifikation `s = +1`.
- **Anderer Zweig:** Sprung um `±2C`, δ wird makroskopisch; danach ist die Rechnung nur noch auf `ε|C|` absolut genau. Ist dann der Pixelabstand `σ = |T|` kleiner als `ε·2|C|/τ`, ist das Ergebnis Zufall – das Pixel ist **markiert** (Ereignis, unabhängig vom Ausgang; der Detektorzuwachs dieses Schritts zeigt es an). Abhilfe: Nachreferenz im Zweiggebiet des Pixels (§3). Die Zahl der Zweiggebiete in einem Bild ist klein (Plan §4.7), meist genügen wenige Nachreferenzen.
- Tangente: `T' = c·T + (z − s)·T_c`.
- **Nur CPU:** Ohne Nachreferenzen wären ganze Zweiggebiete falsch; die GPU hat keine Nachreferenzen. Barnsley I/II sind affin und billig (≈ 10 ns je Schritt in f64), die CPU reicht für flüssiges Zoomen.

### 4.2 Barnsley III: stetig, `diffmin`

`z' = z² − 1 + c·min(Re z, 0)`. Mit `diffmin(A, a) = min(A + a, 0) − min(A, 0)` (Fallunterscheidung, exakt: `A ≤ 0`: `A + a ≤ 0 ? a : −A`; `A > 0`: `A + a ≤ 0 ? A + a : 0`):

```
δz' = (2Z + δz)·δz + C·diffmin(X, δx) + δc·min(x, 0)        (X = Re Z, x = X + δx)
```

- **Kritischer Punkt 0** (Zweig `x > 0`: `f = z² − 1`): Rebasing auf die Nullspur bei `|z| < |δz|` wie Mandelbrot. Parameterebene `z₀ = c` (nicht kritisch): zwei Orbits (Startspur ab `C`, Nullspur ab 0).
- **Kritischer Kreis im Zweig `x ≤ 0`** (eigen): Dort ist die Abbildung reell, nicht holomorph; ihre Jacobi-Matrix `[[2x + a, −2y], [2y + b, 2x]]` (`c = a + ib`) hat `det = 4|z|² + 2·Re(z·c̄)`, das verschwindet auf dem Kreis `|z + c/4| = |c|/4`. Die Abbildung faltet dort entlang einer Kurve; ein einzelner Rebasing-Orbit reicht nicht. Deshalb läuft auch hier der Detektor mit Nachreferenzen (§3). Tangente mit der reellen Jacobi-Matrix: `T' = 2z·T + [x ≤ 0]·(c·Re T + x·T_c)`.

## 5. Sierpiński: exakter Bitalgorithmus (eigen)

Die Spezifikation (`formeln.md` §3) iteriert `x' = 2x − a`, `y' = 2y − b` mit `(a, b) = (0, 1)` falls `y > ½`, sonst `(1, 0)` falls `x > ½`, sonst `(0, 0)`; Flucht bei `x² + y² > 127`.

- Schreibt man `x = I + 0.b₁b₂b₃…` (`I = ⌊x⌋`, Binärziffern des Bruchteils, Zweierkomplement-Logik über ⌊·⌋ auch für negative x), dann ist nach n Schritten
  ```
  x_n = I_n + 0.b_{n+1}b_{n+2}…,    I_{n+1} = 2·I_n + b_{n+1} − a_n
  ```
  Der Bruchteil ist nur das **Ziffernfenster** ab Stelle n + 1 des Anfangspunkts; der ganzzahlige Teil bleibt klein (vor der Flucht ist `|x| < 11,3`).
- **Zweigwahl exakt:** `x_n > ½ ⇔ I_n ≥ 1` oder (`I_n = 0`, `b_{n+1} = 1` und hinter Stelle n + 1 folgt noch eine 1). „Noch eine 1“ entscheidet die Stelle der letzten gesetzten Ziffer (einmal je Pixel bestimmt). Damit sind auch die Grenzfälle `x = ½` exakt (dyadische Punkte, wie sie bei flachem Zoom aus f64 entstehen).
- **Fluchttest** nur, wenn er greifen kann (`max(|I|, |I + 1|)² + … > 127`), dann in f64 aus `I_n` und den nächsten 64 Ziffern. Für Eingaben aus f64 sind diese Werte exakt (Verdoppeln und Abziehen von 1 sind in f64 exakt), das Ergebnis ist **bitgleich** zur f64-Iteration der Spezifikation (Test `matches_f64_spec`, 20.000 Zufallspunkte und Grenzfälle). In der Tiefe stimmt es mit der Festkomma-Iteration überein (Test bei 2^-3400 ≈ 10⁻¹⁰²³ und Validierung §8 bei 10⁻¹⁰⁰⁰).
- **Kosten:** O(Limbs) für den exakten Pixelpunkt (Mitte im Festkomma + Versatz, wie die Grundwahrheit) und O(1) je Schritt. Keine Referenz (die Engine verwaltet einen Platzhalter-Referenzsatz, damit der Deep-Weg einheitlich bleibt), nur CPU (bei 480p und 10⁻¹⁰⁰⁰ unter 0,3 s).
- **Iterationen:** Ein Punkt im Dreieck braucht etwa `log2(Zoom)` Schritte bis zur ersten gemeinsamen 1. Mit der Standardgrenze (200) ist ab Zoom ≈ 2^190 alles „innen“; tiefe Orte brauchen `max_iter ≳ log2(Zoom) + 20` (Orte in `orte.json` setzen das).
- **Ehrlich:** Das Bild ist exakt selbstähnlich; jede Verdopplung zeigt dasselbe Muster mit um 1 verschobenen Iterationszahlen (Plan §4.7).

## 6. GPU

- Kernel [`deep_two.wgsl`](../../crates/fz-gpu/src/wgsl/deep_two.wgsl) für Phoenix, Manowar, Spider, Fibonacci-Mandelbrot, Fibonacci-Celtic und Barnsley III, Parameterebene und Julia-Modus; Zahlentyp immer `dfexp` (komplexes double-float mit gemeinsamem Exponenten, ADR 004), gleiche Delta-Formeln und dasselbe Rebasing wie die CPU (Nullspur = letzte Spur der Tabelle).
- Pixelzustand 56 Byte (`δz`, `δw` als CD, Spur, Index, n); `create_job` vergrößert den Zustand für diese Kernel (`two::state_bytes`). Upload und Auftrag über die Bausteine von C1 (`GenericRef`, `pack`); die Tabellenzeile 4 trägt bei K6 die Phoenix-Konstante `P`.
- **Ohne Detektor und Nachreferenzen** auf der GPU: Phoenix, Manowar und Spider brauchen sie in der Messung selten (§8); die Engine ersetzt früh entkommene Referenzen wie gehabt. Barnsley I/II (Zweigwechsel) und Sierpiński rechnen nur auf der CPU (`two::supported`).

## 7. Entscheidungen

1. **Startwerte der Fibonacci-Formeln** als zwei reelle Regler `z₀`, `z₋₁` (`params[0]`, `params[1]`) statt eines komplexen `s`: So sind alle vier Formen des Labors einstellbar, auch „Fisch“ `(1, 0)`, und komplexe Startwerte (die die Spiegelsymmetrie brechen) bleiben außen vor. Voreinstellungen als `FormulaId::presets` (Komet, Pfeil, Fisch, Käfer) mit eigener Übersicht.
2. **Nullspur statt direkter Rechnung** am Spurende: exakt relativ zu einem Orbit mit hochgenauem `C` (direktes f64 hätte `δc` verloren).
3. **Nachreferenzen im Bildkontext** (CPU) statt in einer Engine-Schleife: keine Änderung an Ansicht/Aufträgen (anderes Paket), wirkt auch für Vorschau und Export. Budget 16 je Bild.
4. **Barnsley I/II nur CPU**, Sierpiński nur CPU (exakt, schnell genug).
5. **Detektor in der App** nur für die Formeln ohne festes Rebasing-Ziel; der Zahlentyp der Statuszeile zeigt „+ Σ“.
