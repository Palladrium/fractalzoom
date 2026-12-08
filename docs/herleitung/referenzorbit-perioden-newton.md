# Herleitung: Referenzorbit, Periodensuche, Newton zum Minibrot, Wahl der Referenz

- **Stand:** 2026-12-05 (Abschnitt 6: P5-1)
- **Code:** [`fz-core/src/reference.rs`](../../crates/fz-core/src/reference.rs), [`nucleus.rs`](../../crates/fz-core/src/nucleus.rs), [`nucleus_pert.rs`](../../crates/fz-core/src/nucleus_pert.rs), [`hp.rs`](../../crates/fz-core/src/hp.rs)
- **Grundlage:** eigener Prototyp K5 und [`examples/python-perturbation/find_minibrot.py`](../../examples/python-perturbation/find_minibrot.py); öffentliche Mathematik (Quellen unten).

## 1. Referenzorbit

Für eine Deep-Formel `z ← f(z) + c` (Parameterebene, `Z_0 = 0`) rechnet [`reference::compute`]
`Z_n` im Festkomma mit der Präzision des Referenzpunkts und speichert jedes `Z_n` als `CFexp`
(53-Bit-Mantisse, gemeinsamer Exponent). Der Orbit endet

- bei **Flucht** `|Z_n|² > R²` (gespeichert bis einschließlich `Z_n`, `escaped_at = n`),
- bei `max_iter` (gespeichert `Z_0 … Z_max_iter`),
- beim **Ball-Periodentest** (Abschnitt 2, gespeichert bis einschließlich `Z_n`, `period = None`),
- bei der **Kern-Periode** `p` (Abschnitt 3; nur `Z_0 … Z_{p−1}`, `period = Some(p)`).

**Endindex** `E`: mit Periode `E = len` und `Z_E := Z_0 = 0`, sonst `E = len − 1`. Ein Pixel rebased
spätestens bei `m = E`: `δz ← Z_E + δz`, `m ← 0`. Das ist für jeden Orbit exakt (die Zerlegung
`z = Z_m + δz` wird nur umgeschrieben); bei einem Kern ist `Z_p ≈ 0` mit `|Z_p| ≲ ulp·|Z_p'|`, der
Fehler relativ zur Pixelabweichung `δz_p ≈ Z_p'·δc` ist also `ulp/|δc| ≈ 2^-64`.

## 2. Periode per Ball-Methode

Sei `D` die Scheibe `|c − C| < r`. In erster Ordnung ist `Z_n(c) ≈ Z_n(C) + Z_n'(C)(c − C)`
(`Z_n' = dZ_n/dc`), das Bild von `D` also die Scheibe um `Z_n` mit Radius `r·|Z_n'|`. Enthält sie die
0, gibt es (in dieser Näherung) ein `c ∈ D` mit `Z_n(c) = 0`, also einen Kern der Periode `n`
(oder eines Teilers). Test: erstes `n` mit `|Z_n| < r·|Z_n'|`.

Ableitung für `z^d + c`: `Z'_{n+1} = d·Z_n^{d−1}·Z'_n + 1`, `Z'_0 = 0`. Sie läuft in floatexp mit,
denn sie ist ein Produkt mit Summe ohne Auslöschung (relativer Fehler ≈ n·2^-53). Der Test ist eine
Näherung; ob es den Kern wirklich gibt, entscheidet Newton. Fluchtgrenze wie im Orbit (`|Z|² > 10⁶`).
`r` ist die halbe Bilddiagonale. Nur für die holomorphen Potenzformeln (Mandelbrot, Multibrot); bei den
Betragsformeln ist die Ableitung eine 2×2-Matrix ohne diese Scheiben-Abbildung.

## 3. Newton zum Kern

Gesucht `c*` mit `Z_p(c*) = 0`. Newton: `c ← c − Z_p(c)/Z_p'(c)`.

- `Z_p` kommt aus dem Festkomma-Orbit, `Z_p'` aus der floatexp-Rekursion. Der **Quotient ist floatexp**
  und wird exakt (53 Bit an die richtige Bitposition) vom Festkomma-Punkt abgezogen; es gibt **keine
  Bignum-Division**.
- **Konvergenz:** Mit dem relativen Fehler `η ≈ p·2^-53` der Ableitung wird aus der quadratischen eine
  lineare Konvergenz mit Faktor `η` pro Schritt, sobald der Abstand unter `η·|Kerngröße|` fällt; das sind
  bei `p = 10⁶` immer noch ≈ 33 Bit pro Schritt. Ende, wenn der Schritt unter ≈ 16 ulp fällt oder zweimal
  nicht mehr kleiner wird (Rundungsrauschen erreicht).
- **Rauschen:** Im Festkomma hat `Z_p` den absoluten Fehler ≈ `ulp·|Z_p'|` (Summe der Rundungen,
  jeweils mit `∂Z_p/∂Z_k` verstärkt, und `Σ_k ∂Z_p/∂Z_k ≈ Z_p'`). Der Newton-Schritt hat damit
  Rauschen ≈ ulp: Der Kern ist auf die Präzision des Punkts genau.
- **Rückverfolgung:** Entkommt der Orbit vor `p`, wird der letzte Schritt halbiert.
- **Präzision für „Zoom auf das Minibrot“** (`refine_for_zoom`): Nach der Konvergenz Größe `s`
  schätzen (Abschnitt 4); braucht der Zielzoom `≈ 1/s` mehr Bits (`log2(1/s) + log2(4320) + 64 + 16`),
  wird der Punkt verlängert und Newton läuft weiter.
- **Laufzeitschutz:** `estimate_seconds(Formel, p, Bits)` nach dem K1-Modell
  (1,7 µs pro Iteration bei 54 Limbs, Exponent 1,6, Faktor Produkte/3, plus 0,1 µs floatexp);
  Newton verweigert mit `TooExpensive`, wenn `16 ×` die Schätzung für `p` Iterationen das Budget übersteigt.

## 4. Größenschätzung

Nahe dem Kern `c₀` (Periode `p`) und für kleines `z`: Der erste Schritt bildet `z` auf
`δz_1 = z^d + δc` ab (Referenz `Z_1 = c₀`); danach linear `δz_{k+1} = f'(Z_k)δz_k + δc`. Mit
`λ_k = Π_{j=1}^{k} f'(Z_j)`, `λ = λ_{p−1}` folgt

```
δz_p = λ·(z^d + δc) + λ·Σ_{k=1}^{p−1} δc/λ_k = λ·z^d + λβ·δc,   β = 1 + Σ_{k=1}^{p−1} 1/λ_k.
```

Wegen `Z_p = 0` ist das die Rückkehrabbildung `z ↦ λz^d + λβδc`. Mit `z = αw`, `α^{d−1} = 1/λ` wird sie
zu `w ↦ w^d + c'` mit `c' = β·λ^{d/(d−1)}·δc`. Das Minibrot ist also das Bild der ganzen Menge unter
`δc = c'/(β·λ^{d/(d−1)})`, seine Größe

```
size = 1 / (β · λ^{d/(d−1)})       (d = 2: 1/(β·λ²))
```

Betrag = Größe, Winkel = Drehung (für d > 2 bis auf die Wahl der (d−1)-ten Wurzel). λ, β laufen in
floatexp entlang des Orbits am Kern mit. Prüfung: Kern p5060 aus K5 → Größe 1,1e-41 wie im Prototyp.
Zoom, bei dem das Minibrot einen Anteil `f` der Bildhöhe füllt: `zoom ≈ 4f/(2,35·size)` (gemessen:
ein Minibrot ist ≈ 2,35 · size hoch).

## 5. Wahl und Wiederverwendung der Referenz

[`auto_reference`]:

1. **Mandelbrot/Multibrot:** Orbit der Mitte mit Ball-Test (Radius = halbe Diagonale). Feuert er bei
   `p`, sucht Newton den Kern (Budget: `max(3 s, 5 × Orbitzeit)`). Liegt der Kern innerhalb der halben
   Diagonale, wird er die Referenz (Orbit nur über eine Periode, wie K5 empfiehlt: Speicher und Zeit
   ≈ p statt max_iter, keine Glitches). Sonst bleibt der bei `p` gestoppte, exakte Orbit der Mitte.
2. **Sonst, nach einem ersten Bild:** das „tiefste“ Pixel (Innenpixel nahe der Mitte, sonst größtes
   `n + frac`); seine Referenz läuft am längsten mit den Pixeln mit.
3. **Sonst:** die Mitte.

[`check_reuse`] (für Pan/Zoom ohne neue Referenz): gleiche Formel, kein Julia-Modus,
Präzision des Punkts `≥ bits_for_zoom(Zoom, H)` und `|C_ref − Mitte| ≤ 4 ×` halbe Diagonale. Die
Abstandsgrenze hält `δc = (Mitte − C_ref) + Pixelversatz` in floatexp auflösbar (der Pixelanteil
verschwindet sonst in den 53 Bit des Versatzes) und die BLA-Radien groß. Ein kürzerer Orbit als das
neue `max_iter` ist kein Grund für eine neue Referenz (Rebasing am Ende ist exakt). [`worth_replacing`]
meldet, wenn eine früh entkommene Referenz viel kürzer ist als die Pixel laufen (viele Rebases).

## 6. Kernsuche per Perturbation (P5-1)

**Code:** [`nucleus_pert.rs`](../../crates/fz-core/src/nucleus_pert.rs), [`nucleus::refine_from`](../../crates/fz-core/src/nucleus.rs),
Ablauf in [`fz-engine/src/navigate.rs`](../../crates/fz-engine/src/navigate.rs). Messungen: [p5-kernsuche.md](../messungen/p5-kernsuche.md).
Entwurf: [v2-funktionen.md](../entwurf/v2-funktionen.md) §11.

Newton nach Abschnitt 3 rechnet je Schritt `p` Iterationen in voller Präzision. Bei `p` = 5–8 Mio. und
1–2 kBit sind das 5–15 s je Schritt, und Newton braucht vom Bildrand aus 10–20 Schritte. Fast alle davon
dienen nur der Annäherung an den Kern; dafür reicht die Genauigkeit einer Perturbation.

### 6.1 Newton per Perturbation

Gegeben ein Referenzorbit `Z_m` an `C` (Bignum, typisch der Orbit der Bildmitte bis zur Ball-Periode).
Kandidat `c = C + δc`, Orbit `z_n = Z_m + δz` wie ein Pixel (Rebasing bei `|z| < |δz|` und am Endindex,
Abschnitt 1). Dazu die Ableitungen nach `c` und nach `z`:

```
D_0 = 0:   D ← f'(z_n)·D + 1            (D_n = dz_n/dc)
L_1 = 1:   L ← f'(z_n)·L  für n ≥ 1       (L_p = λ = Π_{i=1}^{p−1} f'(z_i))
BLA-Sprung δz ← A·δz + B·δc:   D ← A·D + B,   L ← A·L
Rebasing ändert z nicht, also auch D und L nicht.
Newton:    δc ← δc − z_p / D_p
Größe:     D_p = λ·β  ⇒  size = 1/(β·λ^{d/(d−1)}) = 1/(D_p·λ^{1/(d−1)})
```

Die BLA-Formel für `D` folgt aus `δz_{m+l} ≈ A·δz_m + B·δc` und `dZ/dc = 0` (die Referenz hängt nicht
von `c` ab); `A = ∂δz_{m+l}/∂δz_m` ist zugleich die Ableitung nach `z` über den Sprung.

**Zahlentypen.** `δz` wie im gemischten Pixelpfad (floatexp, f64 ab `|δz| > 2^-480`), dazu ein dritter
Zustand für winzige Abweichungen am Orbitanfang tiefer Orte: Bei `|δz| ≤ 2^-480` und `|Z_m| > 2^-400` ist
`Delta(Z_m, δz, δc) = f'(Z_m)·δz + δc + O(δz²)` mit relativem Rest `≤ 2^-80`; der Schritt läuft dann linear
in einer f64-Mantisse mit eigenem Exponenten. `D` und `L` wachsen bis `≈ 1/(Größe·λ)` (bei 10¹¹³⁰ über
`2^3700`) und stehen ebenso skaliert (f64-Mantisse, i64-Exponent, renormiert außerhalb `[2^-256, 2^256]`).

**Genauigkeit.** Die Rundung ist relativ zu `δz` (nicht zu `Z`), je Schritt `≈ 2^-53`. Über `p` Schritte
addieren sich die Fehler wie ein Zufallsweg: `z_p` und `D_p` relativ `≈ √p·2^-53` zu `|D_p·δc|`. Der
Fixpunkt von Newton liegt damit `≈ √p·2^-53·|δc|` neben dem Kern (`δc` = Abstand des Kerns von `C`).
Gemessen (Test `pert_eval_matches_hp_orbit_deep`, p = 10.319, 2^732): `z_p` 2^-44, `D` 2^-51, `λ` exakt
wie im Hochpräzisionsorbit. Schranke im Code: `η = 4·√p·2^-53` (höchstens 2^-50).

**BLA.** Tabelle für `|δc|_max` = Suchradius (4 halbe Diagonalen) mit `ε = 2^-50` statt 2^-40 wie in den
Bildern (ADR 004): Der Fehler eines Sprungs bleibt unter der Rauschgrenze `η`, Newton braucht keinen
Schritt ohne BLA. Gemessen springt die Tabelle über eine ganze Periode von 5,3 Mio. in 7 Sprüngen; ein
Newton-Schritt kostet dann Mikrosekunden. Ende der Perturbationsphase: Schritt `< 2^(η−4)·|δc|` oder
Schritt wird nicht mehr kleiner (zweimal); entkommt der Orbit vor `p`, wird der letzte Schritt halbiert.

**Ball-Periode per Perturbation.** `|z_n| < r·|D_n|` mit `z_n = Z_m + δz` (Abschnitt 2), ohne BLA (der
Test braucht jedes `n`). Für Ring-Kandidaten um die Mitte reicht so **ein** Hochpräzisionsorbit; mit
`δc = 0` liest der Test nur den gespeicherten Orbit (exakt bis zum Endindex).

### 6.2 Abschluss in Hochpräzision: Newton, dann exakte Sekante

Nach der Perturbationsphase liegt der Punkt `c_0` etwa `e_0 = η·|δc|` neben dem Kern; nötig ist ein Kern auf
`Größe·2^-20` genau (Bildmitte am Ziel auf 2^-10 Pixel bei 4320 Zeilen) mit `log2(1/Größe) + 93` Bit
(Abschnitt 3). Liegt das Minibrot viel tiefer als die Ansicht, fehlen `log2(e_0/Größe) + 20` Bit, bei den
Messorten 400–450.

- **Newton mit floatexp-Ableitung.** `Z_p(c_k)` kommt exakt aus dem Festkomma, `dZ_p/dc` aus der
  floatexp-Rekursion mit relativem Fehler `η_D`. Der Schritt landet bei `e_{k+1} ≈ e_k·max(η_D, K·e_k)` mit
  `K = (d²Z_p/dc²)/(2·dZ_p/dc)`. Das ist **linear** mit Faktor `η_D`; gemessen `η_D = 2^-38` bei p = 5,3 und
  7,8 Mio. Für 413 Bit brauchte das 12 Auswertungen.
- **Sekante in floatexp** durch die letzten beiden `Z_p`: Steigung auf `2^-53` genau (Rundung der Werte),
  wieder linear, gemessen 53 Bit je Auswertung (10 Auswertungen).
- **Exakte Sekante.** Jede Auswertung liefert `Z_p` in voller Präzision (`OrbitEnd::last`, Fehler
  `≈ ulp·|dZ_p/dc|`), die Punkte `c_k` sind exakt. Der Schritt
  `s = F_k·(c_k − c_{k−1}) / (F_k − F_{k−1})` (mit `F = Z_p`) läuft in Ganzzahlen mit der Präzision der
  Auswertung (komplexe Division als `F·Δc·conj(ΔF)/|ΔF|²`, Mikrosekunden). Der relative Fehler der Steigung
  ist `≈ K·|Δc| + ulp/|Δc|`, also `e_{k+1} ≈ K·e_k·e_{k−1}` (Ordnung 1,6) bis zur Präzisionsgrenze. Der
  Maßstab `1/K` ist groß: gemessen 2^-164 bei Zoom 2^306, 2^-558 bei 2^1090, 2^-919 bei 2^1353, also etwa
  die halbe Tiefe der Ansicht und weit über Bildgröße und Atom-Domäne. Schon die erste Sekante landet
  daher an der Präzisionsgrenze (gemessen `|Z_p|` sinkt um 2^-459 bis 2^-472).
- **Wahl je Auswertung:** Sekante, wenn ihr erwarteter Fehler `max(K·|Δc|·2, ulp/|Δc|·2^8)` kleiner ist als
  der von Newton `max(η_D, K·|s|)`; `η_D` wird nach jedem Newton-Schritt an `|F_k/F_{k−1}|` gemessen, `K`
  kommt aus `d²Z_p/dc²` (unten). Liefert eine Sekante 2^12-mal weniger als erwartet, geht es mit Newton weiter.
- **Ende (a):** Der ausgewertete Punkt liegt selbst höchstens `Größe·2^-20` neben dem Kern (`|s| ≤ …`), bei
  einer Präzision der Auswertung `≥ log2(1/Größe) + 48` Bit. Dann ist der Orbit eine fertige Referenz für die
  Ansicht am Ziel: mit Ball-Stopp (`|Z_p|/|dZ_p/dc| = |s|`, wiederverwendbar bis Bildradius `|s|/16`), bei
  `|s| ≤ Größe·2^-50` als Kern-Orbit (`Z_p := 0`, Fehler je Periode `|Z_p| ≤ 2^-38` des Pixelabstands am Ziel).
- **Ende (b):** Der Schritt bringt den Punkt sicher dorthin: vorhergesagter Fehler `|s|·Faktor` mit Reserve
  `2^-8` (Newton, `η` ist nur geschätzt) bzw. `2^-4` (Sekante, `K` gemessen) unter `Größe·2^-20`, und
  `|s|·K ≤ 2^-30`. Größe, Drehung und Atom-Domäne hängen nur über die Krümmung vom Punkt ab (relativer Fehler
  `≈ |s|·K`), stimmen also auch an einem Punkt weit außerhalb des Minibrots, solange `|s| ≪ 1/K`. Das spart die
  Abschlussauswertung; der Orbit taugt dann nicht als Referenz am Ziel (Rest zu groß), die Ansicht rechnet dort
  wie bisher selbst.
- **Ergebnis:** 1 Auswertung, wenn der Kern höchstens etwa `2^20·η`-mal tiefer liegt als `|δc|` (Newton genügt,
  Ende a oder b), sonst 2 (Newton, dann Sekante bis zur Präzisionsgrenze, Ende b). Gemessen 2 statt 18 bei 5,3
  Mio. (Newton in voller Präzision mit Verfeinerung, Abschnitt 3) und 2 bei 7,8 Mio.

**Ableitungen aus dem gespeicherten Orbit, parallel.** Die Auswertung speichert `Z_0 … Z_p` (sie wird ja
Referenz) und rechnet die Ableitungen danach in Abschnitten von 2¹⁴ Werten parallel: je Abschnitt die
Abbildung `D_b = A·D_a + B`, `D2_b = A·D2_a + P·D_a² + Q·D_a + R` (`D2 = d²z/dc²`, Schritt
`D2 ← f'·D2 + f''·D²`, also `A ← f'A`, `B ← f'B + 1`, `P ← f'P + f''A²`, `Q ← f'Q + 2f''AB`,
`R ← f'R + f''B²`), danach der Reihe nach verkettet ab `D_1 = 1`, `D2_1 = 0`. `λ` ist das Produkt der `A`,
`β = D_p/λ`, die Atom-Domäne das Minimum von `|Z_q|` (q < p) aus allen Abschnitten. Gerundet wird wie in
der Reihe (Test `orbit_derivs_match_serial`: 2^-40 und besser gegen die serielle Rekursion).

### 6.3 Ablauf und Kosten

1. Hochpräzisionsorbit am Startpunkt (Mitte, Klickpunkt, bekannter Kern) mit Ball-Stopp: liefert die Periode
   und ist der Perturbationsbezug (wie bisher `find_period`, aber gespeichert). Radius 0,5 halbe Diagonale,
   sonst 2 halbe Diagonalen aus dem gespeicherten Orbit; „Form verdoppeln“ prüft die doppelten Radien ebenso
   ohne neuen Orbit.
2. Newton per Perturbation (BLA), Millisekunden bis wenige Zehntelsekunden.
3. Hochpräzision mit `log2(1/Größe) + 93` Bit von Anfang an (Größe aus der Perturbationsphase), 1–2
   Auswertungen (Rückverfolgung oder falsche Krümmungsannahme: mehr). Liegt der Kern schon auf `Größe·2^-20` am Startpunkt, ist dessen Orbit die erste Auswertung.
4. Ist das Minibrot der Mitte nicht tiefer als die Ansicht: Ball-Periode an 16 Ring-Punkten und Newton je
   Kandidat **parallel** per Perturbation an derselben Referenz, Hochpräzision nur für den gewählten
   Kandidaten (kleinste tiefere Periode, wie V1); das Minibrot der Mitte rechnet erst als Rückfall fertig.

Kosten statt `(Newton-Schritte + 1) × p` Iterationen in Hochpräzision (gemessen 18 + 1 bei 5,3 Mio.): `p`
(Startorbit, ohnehin nötig) plus 1–2 × `p`; endet die Suche nach Ende (a), ist die letzte Auswertung zugleich die
Referenz am Ziel.

### 6.4 Restzeit

Gemeldet wird der Zeitanteil `t/(t + Rest)`, die Oberfläche zeigt `t·(1 − x)/x` = Rest. Der Rest stützt sich
auf Messungen: Rate des Startorbits (s je Iteration, mit dem K1-Modell auf andere Präzisionen umgerechnet),
gemessene Dauer der Newton-Schritte und jeder Hochpräzisionsauswertung, erwartete Zahl der Auswertungen aus
dem Konvergenzmodell (`nucleus::expected_refine_evals`, vor der ersten Auswertung mit `1/K ≈` halbe Tiefe
der Ansicht, danach mit dem gemessenen `K`). Solange der Startorbit läuft (Länge = Periode noch unbekannt),
bleibt der Anteil unter 3 % und die Oberfläche zeigt noch keine Restzeit. Die erste Restzeit kommt nach 2 % der
ersten Hochpräzisionsauswertung aus deren eigener Rate (die Rate des Startorbits lag unter Fremdlast bis 3,8×
daneben); während einer Auswertung zählt ab 2 % ihre laufende Rate, sonst die gemessene Dauer der vorigen.

## Quellen

- C. Heiland-Allen: *Deriving the size estimate*, <https://mathr.co.uk/blog/2016-12-24_deriving_the_size_estimate.html>
- C. Heiland-Allen: *Newton's method for periodic points*, <https://mathr.co.uk/blog/2018-11-17_newtons_method_for_periodic_points.html>
- C. Heiland-Allen: *Atom domain size estimation*, <https://mathr.co.uk/blog/2013-12-10_atom_domain_size_estimation.html>
- R. Munafo: *Mu-Ency, Atom domain*, <https://mrob.com/pub/muency/atomdomain.html>
- Eigenes Beispiel `examples/python-perturbation/find_minibrot.py` (Ball-Periode, Newton, Größe).
