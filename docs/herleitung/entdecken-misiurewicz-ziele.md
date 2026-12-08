# Herleitung: Misiurewicz-Punkte, Ziel-Tiefen, Inflection-Vorschau, Strukturfinder

- **Stand:** 2026-12-05 (Entdecken V2, Pakete E-A, E-B, E-C)
- **Code:** [`fz-core/src/misiurewicz.rs`](../../crates/fz-core/src/misiurewicz.rs), [`navigate.rs`](../../crates/fz-core/src/navigate.rs), [`structure.rs`](../../crates/fz-core/src/structure.rs), neue Funktion `nucleus_details` in [`nucleus.rs`](../../crates/fz-core/src/nucleus.rs)
- **Entwurf mit Quellen:** [entwurf/entdecken-v2.md](../entwurf/entdecken-v2.md) §3.2–3.4; Grundlagen (Orbit, Ball-Periode, Kern-Newton, Größe): [referenzorbit-perioden-newton.md](referenzorbit-perioden-newton.md)
- **Clean Room:** nur Artikel (Heiland-Allen: *Newton's method for Misiurewicz points*, *Misiurewicz domains*, *Atom domain size estimation*; Devaney/Demidov; Tan Lei) und eigene Herleitung, kein Fremdcode.

Bezeichnungen: `Z_0 = 0`, `Z_{n+1} = Z_n^d + c`, `Z_n' = dZ_n/dc`, `f'(z) = d·z^{d−1}`.

## 1. Misiurewicz-Punkte

`c_M` hat Präperiode q und Periode p, wenn `Z_{q+p}(c_M) = Z_q(c_M)`. Mit dieser Zählung ist **q ≥ 2**: q = 1 hieße
`Z_{p+1} = Z_1`, also `Z_p² = 0`, ein Kern (Beispiele: c = i hat (2, 2), Devaneys Spirale −0,1011 + 0,9563i hat (4, 1)).

### 1.1 Voller Newton mit Deflation

Gesucht ist eine Nullstelle von `g = Z_{q+p} − Z_q`. Punkte kleinerer Präperiode `j < q` sind ebenfalls Nullstellen von g
(läuft der Orbit ab j periodisch, dann auch ab q). Newton würde oft dorthin laufen. Deshalb (Heiland-Allen 2015) die
deflationierte Funktion

```
f = g / h,   h = Π_{j=0}^{q−1} (Z_{j+p} − Z_j)          (j = 0: Z_p − 0, schließt auch Kerne der Periode p aus)
f'/f = g'/g − Σ_j h_j'/h_j,   Schritt  Δc = f/f' = 1 / (g'/g − Σ_j h_j'/h_j).
```

Umsetzung (`misiurewicz::newton`):

- `g` entsteht **im Festkomma** (Stand `Z_q` wird beim Iterieren kopiert, bei `q + p` abgezogen): Bei der Konvergenz ist
  g beliebig klein, in 53 Bit wäre es Rundungsrauschen. `g'`, `h_j`, `h_j'` laufen in floatexp aus dem Festkomma-Orbit
  mit (Ringpuffer der letzten p + 1 Werte). Terme mit `|h_j| < 2⁻⁴⁵·|Z|` (nicht auflösbar) zählen nicht.
- Der Schritt wird wie beim Kern exakt auf den Festkomma-Punkt addiert; Ende bei Schritt < 16 ulp oder zweimal ohne
  Fortschritt; Rückverfolgung (Schritt halbieren), wenn der Orbit vor `q + p` entkommt.
- Kosten je Schritt `q + p` Iterationen. Test: Start 10⁻⁵⁰ neben i mit 320 Bit → Abstand zu i < 2⁻³⁰⁰.

### 1.2 Typprüfung und Multiplikator

Am Ergebnis: kleinstes `p' | p` und kleinstes `q' ≤ q`, für die `|Z_{q'+p'} − Z_{q'}| < 2⁻⁴⁰·|Z|` bis q durchgehend gilt
(ein Durchlauf mit Ringpuffer). Multiplikator `D = Π_{i=q}^{q+p'−1} f'(Z_i)` (auf dem Zyklus).

### 1.3 Domänen (Startwerte)

`q*(p) = argmin |Z_{q+p} − Z_q|` über den Orbit eines Startpunkts (Heiland-Allen 2015), für Perioden `1 … 24`, die
**Atom-Perioden** (jedes n mit neuem Minimum von `|Z_n|`) und `2P`, `3P` der beiden größten Atom-Perioden P. Drei
eigene Regeln machen das in der Tiefe brauchbar (gemessen in 10⁷⁵ nahe dem Minibrot p20353, QA-Bericht):

1. **q ≥ 2** (siehe oben).
2. **Erst nach dem Verlassen des Musters:** Ein Minimum zählt erst, nachdem `|Z_{q+p} − Z_q|` einmal über `|Z|/16` lag.
   Nahe einem Minibrot der Periode P folgt der Orbit lange dem Zyklus des Kerns; dort ist die Differenz für p = P winzig
   (in floatexp sogar 0), ohne dass ein Misiurewicz-Punkt nahe ist.
3. **Maßstab der Ansicht:** Ein q zählt erst, wenn `|Z_q'|·r > 2⁻¹⁰` (r = Bildradius): Erst ab dort löst der Orbit
   Strukturen in Bildgröße auf. Ohne diese Regel gewinnen die Domänen der äußeren Spiralen, in denen der Ort liegt
   (Zentren in 10⁷⁵ bei Abständen 2⁻⁹⁰ … 2⁻¹⁶¹, die halbe Bildhöhe ist 2⁻²⁴⁹); mit ihr liegen die Funde im Bild
   (2⁻²⁵⁰ … 2⁻²⁶⁴).

Die Differenzen laufen in floatexp (53 Bit). Das genügt, weil eine im Bild sichtbare Spirale nach Regel 3 bei `q*` auf ein
Gebiet abgebildet wird, das nicht viel kleiner als ihr Zyklus ist. Für Messpunkte im Inneren eines Minibrots (Orbit
entkommt nie) wird Regel 3 nie erfüllt: Der Strukturfinder und „Zum Spiralzentrum“ messen deshalb an mehreren Punkten.

### 1.4 Spirale

Selbstähnlichkeit `M − c_M ≈ D·(M − c_M)` (Tan Lei): Eine Vergrößerung um `|D|` mit Drehung um `arg D` zeigt dasselbe Bild.
Die **Ansicht** muss beim Hineinzoomen um `−arg D / log2|D|` je Zoom-Verdopplung gedreht werden, damit das Bild stillsteht
(Herleitung: Ansicht B bei Radius r/|D| zeigt an der Bildstelle b, was A bei `e^{i·arg D}·b` zeigt). Kennzahl für Laien:
Drehung je Zoom × 10 = `arg D · log2(10) / log2|D|`. **Sichtbar** heißt hier 45° … 500° je × 10: Flachere Punkte zeigen im Bild
nur eine Verzweigung von Fäden (eine Umdrehung bräuchte mehr als 8 Zehnerpotenzen), steilere „drehen durch“.
Prüfwerte: c = i → D = 4 + 4i (Test ±10⁻⁹), (4, 1) bei −0,1011 + 0,9563i → arg D = 119,55° (±0,01°),
Seepferdchental → M(30, 33) bei −0,743608256744596 + 0,131787411550946i, Ringkorrelation bei c = i mit Drehung > 0,95,
ohne < 0,8.

## 2. Ziel-Tiefen (Halbierungsregel)

Herleitung im Entwurf §3.2: Rückkehrabbildung `w ↦ w^d + c'`, `c' = (c − c_p)/s`; die Zone k ist d^k-fach symmetrisch, die
Form vom Maßstab r erscheint d^k-fach bei `ρ_k = r^{d^{−k}}·|s|^{1−d^{−k}}`.

Umsetzung (`navigate.rs`), Zoom Z ⇔ halbe Bildhöhe `2/Z`:

- `z_s = 1 − log2|s|` (halbe Höhe = |s|), `z_k = z_now + (1 − d^{−k})·(z_s − z_now)`. **Abweichung vom Entwurfstext:** Der
  Entwurf schreibt `z_mini` (Minibrot mit 40 % Füllung). Mit `z_mini` läge die Formstufe 1 bei der p39-Insel bei t = 0,79
  statt 0,75 (`z_mini = z_s − 1,555`); das Experiment E1 (halbe Höhe `s^t`) verlangt `z_s`. Test: t = 0,75 ± 0,005 → exakt.
- **Mitte** der Formstufen (d = 2): `c_p − s/2` (komplexe Größe `s = |s|·e^{i·size_arg}`); Minibrot: `c_p`; d > 2: `c_p`.
- **Julia-Form:** halbe Höhe `|s|^{3/4}` (Faustregel, entspricht `s_O ≈ √s`); liegt die Atom-Domäne A zwischen Minibrot und
  `|s|^{1/2}`, das geometrische Mittel aus beiden. Atom-Domäne (`nucleus_details`): `A = |Z_q|/|Z_p'|` mit
  `q = argmin_{1≤q<p}|Z_q|` – der Rand der Domäne liegt dort, wo `|Z_p(c)| ≈ |Z_p'|·|c − c_p|` den Wert `|Z_q(c_p)|`
  erreicht (eigene Herleitung; Heiland-Allens Formel teilt durch `Z_q'`, das gab bei der p39-Insel 0,39, also mehr als die
  ganze Ansicht). p39-Insel: A = 2^−12,8 (t = 0,68), gemittelt t = 0,72; das Bild zeigt die verdoppelte Seepferdchen-Spirale.
- Formstufen, die nicht tiefer als die Ansicht liegen (`z_s ≤ z_now + 2`), entfallen.

## 3. Inflection-Vorschau

Ein Vorschaupixel bei `c = f + u` (Mitte `f = c_p − s/2`) liest das vorhandene Bild beim äußeren Parameter
`c_p + s·w_{k+1}`, `w_1 = c' = (c − c_p)/s`, `w_{j+1} = w_j^d + c'`. Für k = 1, d = 2: `w_2 = (u/s)² − ¼`, also genau
punktsymmetrisch in u und bis auf die Konstante die Inflection-Abbildung `f + u²/ρ` (ρ = s). Gerechnet wird in Pixeln der
aktuellen Ansicht: Kern-Versatz in f64, `s/Pixelabstand` und `u/s` in floatexp (funktioniert in jeder Tiefe). Tests:
Punktsymmetrie auf 10⁻⁶ Pixel, Abbildung gegen die geschlossene Formel auf 10⁻³ Pixel. Vorschau = CPU-Färbung des Rohbilds
(`fz_color::colorize`) + nächster Nachbar (384 × 216, einige ms), kein eigener Shader.

## 4. Strukturfinder („Was ist hier?“)

`structure::find_features`: Minibrots über Ball-Periode an der Mitte (drei Radien) und auf einem 6 × 4-Raster, Newton je
Periode (kleine zuerst), Ausschluss doppelter Kerne, von Kernen außerhalb des Bildes (+10 %) und von **Satelliten-Knospen**
(Periode `k·q` im Abstand < 4·|s_q| eines gefundenen Kerns der Periode q). Spiralen über Domänen (1.3) an Mitte und Raster,
je Messpunkt die drei stärksten Treffer, höchstens 40 Newton-Versuche, nur sichtbare Spiralen im Bild. Jeder Fund wird
sofort gemeldet. Laufzeit: Seepferdchental (Zoom 2^12,3) ≈ 20 ms; 10⁷⁵ (p20353, 400.000 Iterationen) ≈ 15 s.

## 5. Große Spiralen in der Tiefe: frühe Domänen (Welle 2)

**Befund** (10⁷⁵ nahe dem Minibrot p20353, halbe Höhe 2⁻²⁴⁹, Messpunkt 300 bzw. 500 Pixel neben der Mitte, Test
`structure::deep_debug`): Die drei stärksten Domänen je Messpunkt (kleinstes `|Z_{q+p} − Z_q|`) lagen bei q ≈ 40.900 … 44.500,
kurz vor der Flucht (Iteration 42.667 bzw. 44.608). Ihre Newton-Läufe konvergierten selten (Perioden 78, 39, 2, 4, 6: nein), und
wenn, dann zu winzigen Verzierungen 2⁻²⁵⁵ … 2⁻²⁶⁵ neben dem Messpunkt. Die großen Spiralen links und rechts im Bild fehlten.

**Abstandsschätzung.** Nahe einem Misiurewicz-Punkt ist `g(c) = Z_{q+p}(c) − Z_q(c)` linear: `g ≈ g'(c_M)·(c − c_M)`. Ein
Newton-Schritt `d = |g|/|g'|` mit `g' = Z'_{q+p} − Z'_q` schätzt den Abstand zur nächsten Nullstelle dieses Typs. Das kostet in
der Domänensuche nur die Ableitung im Ringpuffer (`DomainHit::dist_log2`). Gemessen: Konvergierte Läufe hatten d ≤ 2⁻²⁵⁰ und
landeten auf ±1 der Schätzung; die gescheiterten lagen bei d ≈ 2⁻²⁴⁵ … 2⁻²⁴⁹ (außerhalb oder am Rand des Bildes).

**Frühe Domäne.** Je kleiner q, desto gröber die Strukturen vom Typ (q, p): Die Nullstellen von g liegen bei kleinem q dünn, bei
großem dicht. Die **erste** Präperiode, bei der d unter den halben Bildradius fällt, gehört deshalb zur größten Struktur dieser
Periode im Bild (`DomainScan::early`, Schwelle `EARLY_MARGIN_LOG2 = −1`; mit +1 trafen fast nur Startwerte am Rand, deren Newton
nicht konvergierte). Ergebnis am Messpunkt neben der linken Spirale: M(40707, 39) genau in deren Zentrum (Pixel (121, 309), im Bild
(127, 307)); q = 40707 = 2·20353 + 1, die Periode 39 ist die der umgebenden Insel – die Spirale ist das verdoppelte Bild einer
Spirale des äußeren Musters (Halbierungsregel, Entwurf §3.2). Ihr Multiplikator ist fast parabolisch (|D| = 2^0,05): Im Bild eine
deutliche, große Spirale, beim weiteren Hineinzoomen „dreht sie durch“ (12.320° je Zoom × 10). Frühe Spiralen gelten deshalb ab
45° je Zoom × 10 ohne Obergrenze als sichtbar.

**Strukturfinder** (`structure::find_features`): je Messpunkt die drei frühesten und die zwei stärksten Domänen, abwechselnd geprüft
(in flachen Ansichten führen die starken zu den sichtbaren Spiralen, im Seepferdchental unverändert grün), Perioden 1 … 40.
10⁷⁵: beide großen Spiralen und eine dritte in 16 s (Welle 1: 15 s, nur kleine).

## 6. „Symmetrie aufbauen“ (Julia-Morphing)

Je Stufe (Ansicht mit halber Höhe r, Entwurf §3.3, Q4/Q10/Q13):

1. **Kandidaten:** Punkte auf drei Ringen (0,2 / 0,32 / 0,45 · r, je 8 Winkel), nach der Detailbewertung ihrer Kachel die 12
   besten (Arme der Form). `MinibrotsAt`: Ball-Periode mit Radius 0,05 · Bildhöhe, Newton, Größe s_q. Das Minibrot der Mitte (Periode
   der vorigen Stufe) und gleiche Perioden gleicher Größe zählen nicht.
2. **Ziel:** Formstufe 1 des Kandidaten relativ zur Ansicht: halbe Höhe `√(r·|s_q|)`, Mitte `c_q − s_q/2` (§2). Dort erscheint die
   jetzige Form doppelt um die neue Mitte – das ist der Morph-Schritt („ein Minibrot innerhalb der Form wählen“, Dinkydau).
3. **Vorschau und Rangfolge:** Inflection-Vorschau (§3) jedes Kandidaten auf die **Rohdaten** angewandt; die umgerechneten Rohdaten
   werden wie ein Bild bewertet (`metrics::image_metrics`, Strukturbonus), die Karten danach sortiert. Die Vorschau ist durch die
   Abbildung genau 2-fach symmetrisch, die Rangfolge entscheidet deshalb die Detailfülle.

Gemessen (p39-Insel, nach „Form verdoppeln“): Stufe 1 → 2^23,1 (Kern p80), drei Stufen bis 2^52,5 (p347) in 8 s auf der
CPU. Die log-Tiefe wächst je Stufe etwa um 1,3–1,6, die Periode etwa auf 2p + k (Entwurf §2.2, Regel 4).

## 7. Vorschau mit Umgebungsbild

Die Vorschau der Formstufe 1 hat die halbe Höhe ρ₁ = √(r·|s|). Ein Vorschaupixel im Abstand u von der Mitte liest das Bild bei
`|u|²/|s|`: Der obere Rand (u = ρ₁) liegt bei r, die Ecken (u = ρ₁·√(1 + (16/9)²) ≈ 2,04·ρ₁) bei ≈ 4,2·r – weit außerhalb des
Bildes (halbe Breite 1,78·r). Ein Umgebungsbild derselben Mitte, 2^2,25 = 4,76-fach herausgezoomt (426 × 240, Bildauftrag
`Thumbnail`), deckt das ab. Gefärbt wird es mit der Farbstatistik des Hauptbildes (`n_min`, Histogramm), sonst passten die
Farben nicht zusammen. Was auch dort fehlt (höhere Stufen), geht über eine halbe Bildhöhe weich in Dunkel über.

## 8. Vielfalt-Galerie: Merkmale

Archiv über Strukturtyp × Symmetrie (1, 2, 3, 4, 6, 8) × Feinheit (Box-Dimension < 1,35 / 1,5 / 1,65 / darüber) × Tiefe
(Entwurf v2-funktionen §6). Abweichungen und Ergänzungen:

- **Tiefe relativ zum Start** (bis ×10³, ×10³ … 10¹⁰, ×10¹⁰ … 10²⁵, darüber) statt absolut 10⁰ … 10¹⁰ …: Ein Lauf beginnt an
  der Ansicht und reicht höchstens 60 Dekaden tiefer; mit absoluten Klassen bliebe meist nur eine Spalte besetzt. Die Galerie
  beschriftet die Spalten mit den absoluten Zoomwerten.
- **Strukturtyp** aus der Mutation (Minibrot, Spirale; Julia-Form für Julia-Form, Formstufe und Morph), sonst aus dem Bild:
  Konvergenzanteil > 30 % → Beckengrenze, Drehsymmetrie ≥ 0,55 → Julia-Form, Innenanteil 1 … 60 % → Minibrot, sonst Fäden.
- **Drehsymmetrie als Spitze:** Korrelation bei 360°/m minus der größeren bei 0,8- und 1,25-fachem Winkel. Ohne den Abzug galt
  fast jedes flache Tricorn-Bild als 8-fach symmetrisch (glatte Verläufe korrelieren bei 45° ohnehin). Die verdoppelte p39-Form
  bleibt 2-fach mit 0,57 (Test `metrics::smooth_gradients_are_not_symmetric_forms`).
- **Güte:** Gesamtwert aus §3.9 des P7-Entwurfs; `APPROX` > 1 % halbiert, Innenanteil > 97 %, Wert < 0,05 oder Dimension > 1,95
  (Rauschen) verwerfen; das Startbild zählt immer (sonst endete ein Lauf an einer verrauschten Ansicht sofort). Bilder, die eine Elite einer anderen Zelle schon zeigt (Zoom ±1, Mitte näher als 0,3 halbe Höhen),
  werden abgewiesen.
- **Gerichtetheit** (neu): Kohärenz des Strukturtensors der Gradienten von `log(1 + n − n_min)`,
  `√((Jxx − Jyy)² + 4·Jxy²)/(Jxx + Jyy)`, über 4 × 4-Blöcke gemittelt (sonst verdeckt Pixelrauschen in den Streifen die Streckung); über 0,38 sinkt der Gesamtwert linear bis auf 15 % ab 0,55 (geeicht an 960 × 540: Seepferdchental 0,17 … 0,25, 10⁷⁵-Spiralen 0,30, Newton und Burning Ship 3 0,16 … 0,36, gestreckte Tiefen von Tricorn 3 und Herz-Mandelbrot 0,43 … 0,71). Tiefe Stellen der
  Betragsformeln (Tricorn) waren sonst fast nur gestreckte, gleichförmige Fadenfelder.
- **Trittsteine** (neu): Das Archiv unterscheidet die Tiefe in ganzen Dekaden (relativ zum Start), die Galerie fasst sie zu
  den vier Spalten zusammen. Mit nur vier Tiefenklassen wurden fast alle Kinder als „schlechter als die Elite ihrer Zelle“
  verworfen (Tricorn: 246 von 270 Abweisungen) und kein Lauf kam tiefer als ×10³; mit Dekaden 2,4·10⁴¹ in 12 s. Höchstens
  160 Stellen (je ≈ 0,5 MB: Farbbild und Rohdaten in 213 × 120); darüber fällt die schwächste, die nicht die beste ihres
  Galerie-Felds ist.
- **„Zur Insel“** (neu, Formeln ohne Strukturwerkzeuge): zur Mitte einer zusammenhängenden Innenfläche des Elternbilds
  (Mini-Kopie; Flächen über 15 % zählen nicht), Zoom so, dass sie 30 % der Bildhöhe füllt (Faktor 2 … 256); bei
  Konvergenzformeln zu einer Stelle, an der drei Einzugsgebiete aneinanderstoßen (×2^1,5 … 2^4). Ersetzt den Newton, den es
  für diese Formeln nicht gibt; Anteil 30 % der Mutationen.
