# Entwurf: Entdecken V2 – Werkzeuge zum Finden schöner Stellen (P7)

- **Stand:** 2026-12-04
- **Umsetzung:** Welle 1 (E-A … E-F, KFR-Import) am 2026-12-05, Welle 2 (Vielfalt-Galerie, Autopilot, „Symmetrie aufbauen“, Verbesserungen) am 2026-12-06 umgesetzt, siehe Abschnitt 10 und die QA-Berichte [Welle 1](../messungen/v2-entdecken-qa.md), [Welle 2](../messungen/v2-entdecken2-qa.md).
- **Auftrag:** Paket P7 der [Roadmap V2](../roadmap-v2.md), Anforderung [A1](../anforderungen.md) (Hauptziel: grafisch interessante Stellen entdecken). Recherche und Entwurf, noch kein Code.
- **Ergebnis in einem Satz:** Die stärksten Entdecker-Werkzeuge sind keine Bildbewertungen, sondern **Strukturwerkzeuge**:
  - Minibrot,
  - eingebettete Julia-Menge,
  - Form verdoppeln,
  - Spiralzentrum.

  Sie beruhen auf zwei einfachen Gesetzen: der **Halbierungsregel im logarithmischen Zoom** und der **Selbstähnlichkeit an Misiurewicz-Punkten**. Beide sind hier hergeleitet und mit eigenen Experimenten bestätigt. Für Laien werden sie zu Ein-Klick-Knöpfen mit Vorschau.
- **Nachbarpakete:**
  - P3 ([v2-funktionen.md](v2-funktionen.md)) entwirft die MAP-Elites-Galerie (Algorithmus, Archiv, Hintergrundbetrieb) und den schnelleren Minibrot-Newton für sehr große Perioden. Hier steht nur, **wonach** gesucht wird (Abschnitt 3.10).
  - P2 ([../herleitung/tiefzoom-alle-formeln.md](../herleitung/tiefzoom-alle-formeln.md)) liefert den Tiefzoom für alle Formeln. Die Werkzeuge für andere Formeln (Abschnitt 3.8) setzen dort auf.
- **Vollständiger Funktionsvergleich mit Kalles Fraktaler** (alle Menüs und Dialoge): [kf-funktionsvergleich.md](kf-funktionsvergleich.md).

> **Clean Room:**
> - Grundlage sind nur öffentliche Dokumentation (KF-Handbuch, Foren, Blogs), Artikel und Paper sowie eigene Herleitungen und Experimente.
> - Es wurde kein Quellcode von KF, Fraktaler 3, Inflector Gadget oder anderer GPL/AGPL-Software gelesen. Zwei mathr-Blogartikel enthalten Codebeispiele; davon wurde nur der Text verwendet.
> - Die frühe Vorgänger-Analyse (nicht veröffentlicht) ist in ihrem F3-Teil **keine** Grundlage dieses Entwurfs.

---

## 0. Kurzfassung

**Was KF kann:**
- Newton-Zoom auf Minibrots, mit drei Tiefen-Modi (relativ, absolut, Atom-Domäne), Größenfaktor und automatischem Entzerren.
- „Find Minibrot“, „Find highest iteration“, „Center cursor“ und Fadenkreuz-Lupe.

Alles ist expertenlastig: Faktoren wie 0,5 oder 0,75 muss man kennen.

**Was Video-Macher tun:**
1. An einer Stelle bei Zoom-Exponent n vom Zentrum abweichen. Das nächste Minibrot liegt dann bei etwa 2n.
2. Auf ¾ seiner Tiefe zoomen: Die bisherige Form erscheint doppelt.
3. Wiederholen („Evolution“, „Julia-Morphing“, „Shape Stacking“).

Das Ende eines Videos ist fast immer ein Minibrot.

**Was wir bauen (Priorität, Aufwand S/M/L):**

| # | Werkzeug (Name im Programm) | Kern | Aufwand |
|---|---|---|---|
| 1 | **Minibrot-Ziele mit Tiefenwahl:** „Julia-Form · Form verdoppeln · Minibrot“ als Bildkarten | vorhandener Newton + Halbierungsregel | S |
| 2 | **„Was ist hier?“:** Strukturfinder mit Markierungen im Bild | Ball-Periode, Misiurewicz-Domänen, Newton | M |
| 3 | **„Form verdoppeln“:** Klick in eine Form, das Programm baut sie zweifach um die Mitte, mit sofortiger Vorschau | Minibrot nahe dem Klick + Halbierungsregel + Inflection-Vorschau | M |
| 4 | **„Spirale“:** zum Spiralzentrum fliegen, Spiralflug mit Mitdrehen | Misiurewicz-Newton + Multiplikator | M |
| 5 | **Live-Hinweise beim Zoomen** („Minibrot in Tiefe 10^412 – hinfliegen?“) | Ergebnisse der Referenzwahl wiederverwenden | S |
| 6 | **Interessant-Karte:** Overlay und bessere Bewertung | Unruhe + Dimension + Entropie + Symmetrie | S–M |
| 7 | **Autopilot:** geführter Flug mit „Gefällt mir“ und Zurück | Bewertung + Strukturziele + Abbruchregeln | M–L |
| 8 | **„Symmetrie aufbauen“:** Morph-Assistent, n Schritte automatisch | Wiederholung von 3 mit Wahl der Arme | L |
| 9 | **Entzerren für Burning Ship & Co.:** Minischiff-Newton 2D, Auto-Skew | 2×2-Jacobi-Matrizen (Heiland-Allen 2019) | M–L (braucht Ansichts-Scherung, ADR) |
| 10 | **Minibrot/Spirale für weitere holomorphe Formeln** (Nova, Lambda, Sinus …) | kritischer Orbit + Newton, Universalität von M | M |
| 11 | **Tiefenleiste mit Weg** und „Weg als Video“ | Pfadspeicher, Markierungen der Strukturen | M |
| 12 | **Struktur-Overlay für Experten** (Perioden-/Atom-Domänen) | min-\|z\|-Index je Pixel | S–M |
| später | Symbolische Navigation (externe Winkel, interne Adressen), „Ähnliche Orte“, gelernte Ästhetikmodelle | – | L |

---

## 1. Kalles Fraktaler: Navigations- und Entdeckerfunktionen

Quellen: KF-2.15-Handbuch ([mathr.co.uk/kf/manual.html](https://mathr.co.uk/kf/manual.html)), Forenbeiträge und Tutorials (Quellen Q1–Q8) sowie der KF2-Abschnitt der frühen Vorgänger-Analyse (Menüs und Dialoge aus der exe; nicht veröffentlicht). Die übrigen Funktionen (Formeln, Färbung, Video, Dateien) stehen in [kf-funktionsvergleich.md](kf-funktionsvergleich.md).

| KF-Funktion | Was sie tut | Mathematik dahinter | Nutzen fürs Finden | Für uns |
|---|---|---|---|---|
| **Newton-Raphson zooming** (Strg+D), Aktion *Period* | Periode des Minibrots in der Suchscheibe bestimmen, wahlweise mit **Ball** (Standard) oder **Box** | Ball: erstes n mit \|Z_n\| < r·\|dZ_n/dc\|. Box: Polygon-Ecken iterieren, Umlaufzahl um 0 (Munafo) | Grundlage aller Minibrot-Ziele | **haben wir** (Ball). Box nicht nötig, bei Scherung schlechter (laut KF-Handbuch) |
| NR-Zoom, Aktion *Center* | Newton zum Kern, Ansicht dorthin zentrieren | c ← c − Z_p/Z_p' | Hoch | **haben wir** |
| NR-Zoom, Aktion *Size* | Größe schätzen und passend zoomen | size = 1/(β λ²) | Hoch | **haben wir**, Füllgrad 40 % |
| NR-Zoom, Aktion *Skew* | Ansicht so scheren, dass Formen am Minibrot rund aussehen | normierte Inverse der Matrix β (2×2) | Hoch bei Burning Ship und Co. | **übernehmen** (Werkzeug 9) |
| Modus **Minibrot (Relative)** | Zoom auf einen Bruchteil zwischen Startzoom und Minibrot-Zoom. Potenz 2: 0,5 verdoppelt, 0,75 vervierfacht. Allgemein 1 − (1/P)^M | Halbierungsregel im log-Zoom (Abschnitt 3.2) | **Sehr hoch**: das wichtigste Werkzeug der Video-Macher | **übernehmen**, aber als benannte Ziele („Form verdoppeln“, „vervierfachen“) statt Zahlen |
| Modus **Minibrot (Absolute)** | Zoom relativ zur Minibrot-Größe allein. Exponent 0,75 liegt meist nahe der eingebetteten Julia-Menge, 1 beim Minibrot | s^0,75-Faustregel (Heiland-Allen 2019) | Hoch | **übernehmen** als „Julia-Form“ |
| Modus **Atom Domain (Absolute)** | Zoom relativ zur Atom-Domäne, etwa so groß wie die eingebettete Julia-Menge. 1,125 liegt manchmal nahe einem Julia-Morph | Atom-Domänen-Größe | Mittel | **intern** als zweite Schätzung, nicht als eigener Knopf |
| *Size factor* | Feinkorrektur nach jedem Modus | – | Für Experten | **intern** (Expertenregler) |
| *Save progress* | Zwischenschritte als KFR speichern (Fortsetzen nicht möglich) | – | Gering | **nein**: Abbruch und Fortsetzen lösen wir über Jobs (P1) |
| Suchstart per Klick, Suchradius = Zoomgröße, Fadenkreuz-Lupe | Wo gesucht wird | – | Mittel | **anders**: Klick-Werkzeug mit Ringanzeige, keine Lupe nötig |
| **Find Minibrot** | Zoomt automatisch ins „Zentrum des Musters“, bis ein Minibrot erreicht ist | Wiederholt Periodensuche/Mitte | Hoch | **haben wir** als „Zum nächsten Minibrot“ (direkt per Newton statt schrittweise) |
| **Non exact find Minibrot** | Wie oben, bricht aber alle 20 Zooms ab: Tiefe ohne Minibrot | – | Gering | **nein**; ersetzt durch Autopilot (Werkzeug 7) |
| **Center cursor** | Cursor ins Zentrum des Musters | Symmetriezentrum | Mittel | **übernehmen** im Strukturfinder („Mitte der Form“) |
| **Find highest iteration** | Cursor auf das Pixel mit der höchsten Iterationszahl | Maximum der Iterationszahl ≈ nahe einem tiefen Minibrot | Mittel | **intern** (V1-Referenzwahl „tiefstes Pixel“); als Knopf unnötig |
| **Find center of glitch** | Cursor auf einen Glitch-Fleck | – | Keiner (Reparatur) | **nein**: Rebasing, keine Glitches |
| **Show Inflection** | Laut Handbuch ein Schalter ohne Erklärung, seit 2.5.9 (Forenthread) | vermutlich die Inflection-Abbildung c ↦ f + (c − f)² (Abschnitt 3.3, **unbelegt**) | Hoch als Vorschau | **übernehmen** als Vorschau in „Form verdoppeln“ |
| **Auto skew (escape)** im Transformationsdialog | Ansicht über die Ableitungen am Mittelpixel entzerren | normierte Inverse der Jacobi-Matrix eines entkommenden Punkts | Hoch für Betragsformeln | **übernehmen** (Werkzeug 9) |
| Transformation: Drehen, Scheren von Hand | Ansicht drehen, scheren, strecken | 2×2-Ansichtsmatrix | Mittel | Drehen **haben wir**. Scheren nur zusammen mit Werkzeug 9 |
| Zoom size, Strg+Klick, Rahmen | Zoomfaktor je Klick | – | Bedienung | **haben wir** (Rad, Doppelklick, Rahmen) |
| Ort kopieren/einfügen (Strg+X/V), KFR in PNG/JPEG | Orte austauschen | Text mit Re, Im, Zoom, Iterationen | Hoch für Community-Orte | **haben wir** (JSON). **KFR-Import empfohlen** (P6, S) |
| Undo/Redo | Verlauf | – | Bedienung | **haben wir** (Zurück/Vor) |

**Bewertung:** KF bietet die richtigen mathematischen Bausteine, aber als Zahlenregler. Die Handbuch-Fehlerliste nennt ausdrücklich: NR-Zoom arbeitet schlecht bei gescherten Orten und bei Potenzen ≠ 2. Unsere Chance liegt darin, dieselben Bausteine **benannt, mit Vorschau und ohne Zahlen** anzubieten und sie um Spiralen und Formaufbau zu ergänzen.

---

## 2. Wie Ersteller berühmter Zoomvideos ihre Wege planen

### 2.1 Belegte Arbeitsweisen

| Wer | Vorgehen | Quelle |
|---|---|---|
| **Dinkydau** (Regel, zitiert auf Wikibooks) | Weicht man bei Zoom-Exponent n vom Zentrum ab, liegt das Minibrot bei etwa 2n, „never FURTHER than 2n“, manchmal früher. Doppelte Form bei 1,5n, vierfache bei 1,75n, achtfache bei 1,875n. | Q3, Q4 |
| **Dinkydau** (Evolution Zoom Method) | 1. *Verdoppeln:* ein Minibrot außerhalb der aktuellen Form wählen und auf etwa ¾ seiner Tiefe zoomen. 2. *Morphen:* ein Minibrot innerhalb der Form wählen. 3. Wiederholen; „the more steps taken, the better the result“. Automatisch: gleiche Koordinate, Tiefe × ¾. Newton-Zoom in KF ersetzte Handarbeit von „Tagen bis Wochen“. | Q4 |
| **Maths Town** („The Mandelbrot Set REMEMBERS!“) | „From the halfway point, we zoom only at the centre.“ Die Form verdoppelt sich in der Drehsymmetrie (2-, 4-, 8-fach), jede Stufe in halber Distanz. Damit lassen sich Formen „machen“; deshalb werden Videos gegen Ende kreisförmig. | Q5 |
| **Maths Town**, berühmte Videos | „Eye of the Universe“ (2017): Minibrot bei 3,4·10¹⁰⁹¹, ≈ 17 Mio. Iterationen, KF, zwei Farbdurchgänge. „A Trip to Infinity“: 1,2·10¹⁰⁷⁷; ein Minibrot bei 2·10⁶⁸ „has an effect on the rest of the zoom“, erste Spirale bei 3·10¹²¹. „The Edge of Infinity“: 5,6·10²⁰¹¹, zwei Wochen Rechenzeit. Werkzeuge: KF und ein eigenes After-Effects-Plugin. Manche Orte stammen von anderen (Dinkydau). | Q6 |
| **Leavitt-Navigation** (Munafo) | Zur Spitze einer eingebetteten Julia-Menge, Periodensuche, die kleinste Periode anfliegen, „X“-Form im Zentrum, dann neben die Achse: verzerrte Doppelkopie, weiter bis vier Kopien. | Q7 |
| **Heiland-Allen**, automatisches Julia-Morphing | 2016: Ziele aus verketteten Bitfolgen externer Winkel; Perioden 69 → 143 → 291 → 587 → 1179 (2p + 5); Aufwand O(p²); per Hand schneller. 2017: O(p) über Misiurewicz-Punkte und Kerne entlang der Spiralrücken; Startwerte aus Atom-Domänen-Koordinaten (×1,5 je Stufe); funktioniert nicht immer („symmetry trap“). | Q9, Q10, Q11 |
| **Heiland-Allen**, „Patterns in deep Mandelbrot zooms“ | „History repeats each time the navigator veers off-centre, doubled up and twice as fast.“ Die Entscheidungen stehen in den Binärziffern der externen Winkel des Ziel-Minibrots. | Q12 |
| **Jung** (2018, Paper) | „A great variety of shapes can be sculpted by zooming deeply into M, repeatedly choosing different levels and orders of embedded Julia sets, sometimes switching to a small Mandelbrot set outside of some structure to find that structure doubled.“ | Q13 |
| **Forum-Gegenbeispiel** (indirekt) | Abzweig bei 2^1219, erwartetes Minibrot 2^2438, tatsächlich 2^2027. Die Mitte (2^1623) ergab trotzdem die Verdopplung. „3/4 is not always accurate.“ | Q8 |
| **Burning Ship / Tricorn** (Maths Town, Fractalshades) | Scherung teils absichtlich behalten („The Land“, „Deskew“ ≈ 6000 %). Fractalshades: Entzerrungsmatrix vom „influencing mini-ship“, sonst schnelle Schätzung mit einer iterierten Ellipse. | Q6, Q14 |

### 2.2 Faustregeln (D = Zoom-Exponent, s = Minibrot-Größe, r = Bildgröße beim Abzweig)

1. **Ziel ist fast immer ein Minibrot.** Der Weg dorthin besteht aus Abzweigungen. Jede Abzweigung kostet die Hälfte der restlichen log-Tiefe.
2. **Verdopplung** bei √(r·s), also bei der Hälfte des log-Wegs vom Abzweig zum Minibrot. Vierfach bei ¾ des Wegs, achtfach bei ⅞. In absoluten Exponenten, wenn der Abzweig bei D/2 lag: 0,75 D, 0,875 D …
3. **Eingebettete Julia-Menge** zwischen äußerem Minibrot (s_O) und innerem (s_I): Größe √(s_O·s_I). Ist nur s_I bekannt: grob s_I^{3/4}.
4. **Morph-Kette:** Die Tiefe wächst je Schritt etwa um den Faktor 1,5, die Periode etwa um 2p + k.
5. **Ein Video endet** etwa bei der doppelten Tiefe der letzten Abzweigung. Die zweite Hälfte ist eine symmetrische „Wiederholung“.

Diese Regeln sind empirisch. Abschnitt 3.2 leitet sie her und zeigt, wann sie ungenau werden.

---

## 3. Mathematische Werkzeuge

Bezeichnungen wie in [herleitung/referenzorbit-perioden-newton.md](../herleitung/referenzorbit-perioden-newton.md):

- Orbit `Z_0 = 0`, `Z_{n+1} = Z_n^d + c`; Ableitung `Z_n' = dZ_n/dc`.
- Kern `c_p` der Periode p mit `Z_p(c_p) = 0`.
- Komplexe Größe `s = 1/(β λ²)` (d = 2) mit `λ = Π_{i=1}^{p−1} 2Z_i` und `β = 1 + Σ_{k=1}^{p−1} 1/λ_k`.

### 3.1 Periode, Kern, Größe (vorhanden), mit Erweiterungen

**Vorhanden:**
- `nucleus::find_period` (Ball), `newton_nucleus` (Festkomma-Orbit, floatexp-Ableitung, Präzision für den Zielzoom) und `minibrot_size`.
- `fz-engine/src/minibrot.rs` sucht zuerst um die Mitte, dann auf einem Ring.

**Erweiterungen für P7:**

| Erweiterung | Zweck | Kosten |
|---|---|---|
| **Komplexe Größe** `s` als Rückgabe (Betrag und Winkel; heute nur `size` und `size_arg`) | Symmetriezentrum `c_p − s/2` (Abschnitt 3.2), Drehung der Ansicht passend zum Minibrot | 0 |
| **Mehrere Kandidaten** statt nur einem Ziel: Ball-Test an k Punkten, Newton für jede gefundene Periode, Ergebnisliste | Bildkarten „nächstes, größtes, tiefstes“ | k × Kosten eines Newton |
| **Klickpunkt als Start** (heute: Mitte) | „Form verdoppeln“, „Minibrot hier“ | 0 |
| **Ausschluss von Satelliten-Knospen** k·p (gibt es schon) und Prüfung „Insel oder Knospe“ über die Form (Kardioide/Kreis) | Nur echte Minibrots als Ziel | O(p) |
| **Größenformel allgemein** für holomorphe Familien (Abschnitt 3.8) | Minibrot-Ziele für Nova, Lambda … | O(p) |

**Kosten** nach dem K1-Modell ([nucleus::estimate_seconds](../../crates/fz-core/src/nucleus.rs)), je Newton-Schritt p Festkomma-Iterationen, einthreadig:

| Periode p | Präzision | ≈ je Schritt | Newton gesamt (≈ 10–16 Schritte) |
|---|---|---|---|
| 10⁴ | 512 Bit | 2 ms | < 0,1 s |
| 10⁵ | 1 000 Bit | 0,04 s | < 1 s |
| 10⁶ | 3 500 Bit | 2 s | ≈ 30 s |
| 10⁷ | 10 000 Bit | 90 s | ≈ 25 min (P3 entwirft einen schnelleren Weg) |

### 3.2 Formverdopplung und eingebettete Julia-Mengen: die Halbierungsregel

**Herleitung** (eigene, im Einklang mit Q2, Q12, Q13 und dem KF-Handbuch).

1. **Renormierte Koordinaten.** Nahe dem Kern gilt nach p Schritten die Rückkehrabbildung `δz ↦ λ δz² + λβ δc` (Herleitung §4). Mit `δz = w/λ` und `c' = δc/s` wird daraus `w ↦ w² + c'`, beginnend bei `w_1 = c'`. Das gilt, solange w im **Renormierungsgebiet** `|w| < R` bleibt. Verlässt w es, läuft der Orbit „außen“ weiter und erzeugt das äußere Muster. Dieses Muster sieht man auch ohne das Minibrot, im Maßstab `r ≈ |s|·R`.
2. **Ein Extra-Umlauf.** Für `|c'| ≫ 1` gilt `w_2 = c'² + c' ≈ c'²`.
   - Liegt `|c'|` zwischen `R^{1/2}` und `R`, bleibt `w_1` innen und `w_2` liegt außen. Der Parameter verhält sich dann nach einem Extra-Umlauf wie ein Parameter mit `c'` ersetzt durch `c'²`.
   - Das Bild im Abstand `ρ` vom Kern ist also das äußere Bild im Abstand `ρ²/|s|`, zurückgezogen durch Quadrieren. Jede Form kommt **zweimal** vor, punktsymmetrisch.
   - Genau gilt `c'² + c' = (c' + ½)² − ¼`. Das Symmetriezentrum liegt also bei `c' = −½`, d. h. bei **`c_p − s/2`**.
3. **Stufen.** Die Zone k mit `R^{2^{-k}} < |c'| < R^{2^{-k+1}}` ist 2^k-fach symmetrisch. Die Form, die beim Abzweig im Maßstab r zu sehen war, erscheint 2^k-fach bei

   ```
   ρ_k = r^{2^{-k}} · |s|^{1 − 2^{-k}}      (log-Anteil 1 − 2^{-k} des Wegs von r nach s)
   ```

   Für Potenz d (`w ↦ w^d + c'`) entsteht d^k-fache Symmetrie beim Anteil `1 − d^{-k}`. Das deckt sich mit dem KF-Handbuch („power P uses factors 1-(1/P)^M“).
4. **Eingebettete Julia-Menge.**
   - Setzt man für r die Größe der äußeren Struktur ein, die das Minibrot umgibt, folgt `ρ_1 = √(r·s)`.
   - Ist das äußere Objekt ein Minibrot der Größe s_O, ist das genau Heiland-Allens `s_J ≈ √(s_O s_I)`.
   - Auf oberster Ebene (r ≈ 1) gilt `s_J ≈ √s`.
   - Die Faustregel `s_I^{3/4}` entspricht dem typischen Fall `s_O ≈ √s_I`. Dann ist auch Dinkydaus „Minibrot bei 2n“ erfüllt: Inseln nahe einem Punkt, der im Maßstab r gewählt wurde, haben oft die Größe ≈ r².

**Grenzen der Regel:**
- Der Rand R des Renormierungsgebiets ist nicht scharf. Die Rückkehrabbildung ist nur nahe 0 quadratisch.
- Das „nächste“ Minibrot kann flacher liegen als 2n (Forum: 2027 statt 2438).

Deshalb rechnen wir **relativ** zum tatsächlichen s und zum aktuellen r, nicht mit festen Exponenten. Dieser Ansatz ist robuster als KFs absolute Modi. Optional folgt eine Feinsuche: ±5 % in log-Zoom, die beste Symmetrie gewinnt (Maß in 3.9).

**Experiment E1** (Abschnitt 8):
- Insel der Periode 39 bei −0,7436423 + 0,1318265i, Größe 2,17·10⁻⁶. Bilder bei `rad = s^t`:
  - t = 0,5: Seepferdchen-Spirale (das äußere Muster);
  - t = 0,75: **dieselbe Spirale zweifach** (eingebettete Julia-Menge);
  - t = 0,875: das Minibrot mit **vierfachem** Kranz.
- Das bestätigt die Regel mit r = s^{0,5}: Verdopplung bei der log-Mitte.

**Algorithmus „Ziel-Tiefen“ zu einem gefundenen Kern** (alles nur Arithmetik nach dem Newton):

| Ziel (Name im Programm) | Zoom-log2 |
|---|---|
| Minibrot | `z_mini = zoom_log2_for_size(s, 0,4)` (vorhanden) |
| Julia-Form (eingebettete Julia-Menge) | `z_now + ½ (z_mini − z_now)`, wenn die Ansicht die äußere Struktur zeigt. Sonst `z_mini − ¼·log2(1/s)` (≙ s^{3/4}) |
| Form verdoppeln / vervierfachen / verachtfachen | `z_now + (1 − d^{-k}) (z_mini − z_now)`, k = 1, 2, 3 |
| Mitte | `c_p − s/2` (bei den Formstufen), `c_p` beim Minibrot |

### 3.3 Formen stapeln (Julia-Morphing) und die Inflection-Vorschau

**Ablauf** nach den Ersteller-Beschreibungen, übersetzt in Werkzeuge:
1. Der Nutzer klickt in der aktuellen Ansicht (Maßstab r) auf eine Stelle P in einem Arm der Form.
2. Ball-Periode um P mit kleinem Radius (≈ 1/20 Bildhöhe), dann Newton zum Kern `c_p` nahe P (Abstand ≤ Radius, sonst nächste Periode).
3. Ziel: Formstufe k = 1 um `c_p − s/2`. Die Form erscheint doppelt; ein Klick daneben in einen anderen Arm verdoppelt erneut („Morph“).
4. Wiederholen. Je Schritt wächst die log-Tiefe auf etwa das 1,5-Fache, die Periode auf ≈ 2p + k.

**Inflection-Vorschau** (sofort, ohne Rechnen):
- Die Abbildung `c ↦ f + (c − f)²` (Inflection mapping, Forenthread zum „Inflector Gadget“ von Heiland-Allen; nur die Formel, kein Code) beschreibt genau Schritt 2 in 3.2.
- Das verdoppelte Bild um f entsteht aus dem aktuellen Bild, indem jedes Vorschau-Pixel `u` (relativ zu f) aus `f + u²/ρ` des **vorhandenen** Rohbilds gelesen wird. ρ ist ein Maßstab, der das aktuelle Bild in den Vorschaurahmen bringt.
- Das ist eine Textur-Umrechnung, also auf der GPU in < 1 ms.
- Grenzen: Die Vorschau stimmt für die Form, nicht für Feinheiten der Umgebung (Forenhinweis). Auflösung und Randbereiche fehlen.
- Sie zeigt aber vor dem Flug, wie die Verdopplung aussieht. Nur damit kann ein Laie sinnvoll wählen.

**Vollautomatik („Symmetrie aufbauen“, n Schritte):**
- Die Armwahl lässt sich nach Heiland-Allen 2017 über Misiurewicz-Punkte automatisieren:
  - Spiralzentren und Spitzen der eingebetteten Julia-Menge unterscheiden sich in der Präperiode.
  - Entlang eines Spiralrückens liegen Kerne mit Perioden in Vielfachen der Inselperiode.
- Einfacher und robuster für uns: In jeder Stufe Kandidaten-Kerne auf einem Kreis um die Mitte (wie der heutige Ring in `minibrot.rs`) suchen. Pro Kandidat eine Inflection-Vorschau rechnen, die Vorschläge nach Bewertung (3.9) sortieren und dem Nutzer zeigen; bei Automatik den besten nehmen.
- **Kosten** je Stufe: k Ball-Tests + 1–3 Newton der Periode ≈ 2p. Bei p = 10⁴ … 10⁶ und 6 Stufen von Sekunden bis Minuten. Die Periode verdoppelt sich je Stufe, die Kosten wachsen also geometrisch; die letzte Stufe dominiert.

### 3.4 Misiurewicz-Punkte und Spiralen

**Definition:** `c_M` mit Präperiode q und Periode p, wenn `Z_{q+p}(c_M) = Z_q(c_M)` (Zählung ab `Z_0 = 0`). Heiland-Allen zählt ab `Z_1 = c`, seine Präperioden sind um 1 kleiner. Misiurewicz-Punkte liegen an Spitzen von Filamenten und **in den Zentren von Spiralen**.

**Selbstähnlichkeit** (Tan Lei 1990; Devaney/Demidov):
- Mit dem Zyklus-Multiplikator `D = Π_{i=q}^{q+p−1} f'(Z_i)` gilt lokal `M − c_M ≈ D·(M − c_M)`.
- Vergrößert man um `|D|` und dreht um `arg D`, sieht man wieder dasselbe Bild.
- Daraus folgt die **Spirale**: Drehung um `arg D / ln|D|` je e-facher Vergrößerung.
- Zusätzlich ähnelt die Julia-Menge `J_{c_M}` nahe `c_M` der Menge M nahe `c_M` (Tan Lei).
- Für Bilder heißt das: Ein Zoom auf einen Misiurewicz-Punkt ist **endlos und periodisch**, ideal für Endlos-Videos (Heiland-Allen 2017: `m(t) = r_0 D^{−s}`, s = (t mod p)/p).

**Finden** (Heiland-Allen 2015, eigene Umsetzung im Experiment):
1. **Misiurewicz-Domäne:** Für jede Periode p = 1 … P liefert der Orbit der Mitte `q*(p) = argmin_q |Z_{q+p} − Z_q|`. Die Domänen sind viel größer als die Punkte selbst und geben gute Startwerte.
2. **Newton (volle Variante):**
   - Löse `f = g/h = 0` mit `g = Z_{q+p} − Z_q` und `h = Π_{j<q} (Z_{j+p} − Z_j)`.
   - Das Teilen durch h verhindert, dass Newton in kleinere Präperioden läuft. Die Einzugsgebiete werden größer.
   - Schritt: `f/f'` mit `f'/f = g'/g − Σ h_j'/h_j`. Alles aus dem Orbit und der Ableitung, wie beim Kern.
3. **Typ prüfen:** kleinstes (q, p) am Ergebnis. Dann den Multiplikator D berechnen.

**Experiment E2:**
- c = i: Newton in 3 Schritten, `D = 4 + 4i` (|D| = 4√2, 45°). Das Ringbild bei ρ/|D| gleicht dem bei ρ, um arg D gedreht, mit Korrelation 0,99 (ohne Drehung 0,33–0,46).
- Bei −0,1011 + 0,9563i: `M_{4,1}` mit arg D = 119,55°, wie bei Devaney (119,553°).
- Um die Mitte −0,7436 + 0,1318i findet die Domänensuche (p ≤ 40) in 0,1 s acht Spiralzentren; das nächste ist `M_{30,33}` in 1,5·10⁻⁵ Abstand. Im Seepferdchental gibt es Punkte mit |D| nahe 1, z. B. `M_{63,2}`: |D| = 1,153 und 440° Drehung je Zoom × 10. Das sind sehr enge Spiralen, die beim Zoomen „durchdrehen“. Für Videos dann q oder p vervielfachen (Heiland-Allen).

**Kosten im Tiefzoom:**
- **Domänensuche:** Die Differenzen `Z_{q+p} − Z_q` können kleiner als 2⁻⁵³·|Z| sein. Deshalb läuft die Suche im **Festkomma-Orbit** mit einem Ringpuffer der letzten P Werte, nicht über die gespeicherten CFexp-Werte. Aufwand O(N·P) Festkomma-Subtraktionen; bei N = 10⁶, P = 64 und 50 Limbs ≈ 1–2 s.
- **Newton:** O(q + p) je Schritt. q kann im Tiefzoom so groß sein wie die Iterationszahl, die Kosten entsprechen dann einem Kern der Periode q + p.

### 3.5 Atom-Domänen, innere Koordinaten, Knospen-Wurzeln

- **Atom-Domäne der Periode p:**
  - Die Menge, in der `|Z_p|` das bisherige Minimum von `|Z_n|` ist (Munafo; Heiland-Allen 2013).
  - Sie umgibt die Komponente, ist viel größer und hat etwa die Größe der eingebetteten Julia-Menge (KF-Handbuch).
  - Domänengrenzen sind Orte, an denen die Struktur wechselt. Heiland-Allen vermutet (2021), dass Außenpunkte einer Domäne gute Newton-Startwerte für die Wurzel der Komponente sind.
  - Für uns: **Overlay** „Strukturkarte“ (jedes Pixel nach dem Index des |Z_n|-Minimums färben). Das kostet je Pixel einen Vergleich pro Iteration. Im Perturbationsweg gilt `Z_n + δz_n`, das Minimum lässt sich also direkt mitführen. Ausgabe: ein zusätzlicher u32-Kanal oder ein eigener Overlay-Durchgang in kleiner Auflösung.
- **Innere Koordinaten:**
  - Für ein Pixel im Inneren löst ein 2D-Newton `f^p(z) = z`, `(f^p)'(z) = b`. `b` mit `|b| ≤ 1` ist die innere Koordinate (Heiland-Allen 2013). P3 nutzt das für die Innenerkennung.
  - Mit `b = e^{2πi·k/n}` liefert derselbe Newton die **Wurzel der Knospe k/n** (Heiland-Allen, „bonds“).
  - Für uns: Expertenwerkzeug „Zur Knospe k/n“ und die Anzeige „innerer Winkel“; Aufwand O(p) je Schritt.
- **Nutzen für Laien:** gering als Knopf, hoch als **Erklärung**. Der Strukturfinder kann z. B. anzeigen: „Du bist in der 1/3-Knospe des Minibrots der Periode 47.“

### 3.6 Externe Winkel und interne Adressen (symbolische Navigation)

- **Externer Strahl** zum Winkel θ: Kurve konstanter „Fluchtrichtung“. Rationale Winkel landen an Wurzeln von Komponenten und an Misiurewicz-Punkten (Douady–Hubbard; Milnor).
- **Zeichnen** per Newton entlang von Äquipotentialen (Kawahira 2009). Aufwand O(p²) für einen Strahl zur Periode p, weil die Zahl der Punkte und die Kosten je Punkt beide mit p wachsen.
- **Gewinkelte interne Adressen** (Schleicher; Bruin–Schleicher) beschreiben den Weg „1 → 1/3 → 4 → …“ kombinatorisch.
- Heiland-Allen 2016 automatisiert Julia-Morphing über verkettete Winkel-Bitfolgen. Seine Analyse berühmter Zielorte zeigt die Navigationsentscheidungen in den Binärziffern.
- **Bewertung:** Für Laien kaum verständlich, Aufwand L. Für uns **später**: (a) „Adresse“ als Beschreibung niedriger Perioden im Strukturfinder, (b) eventuell Orte als Winkel austauschen. Kein V2-Kernwerkzeug.

### 3.7 Burning Ship und andere Betragsformeln

Nach Heiland-Allen, „At the Helm of the Burning Ship“ (EVA London 2019). Gelesen wurde nur die Mathematik des Papers:

- **Periode:**
  - Statt der komplexen Ableitung die 2×2-Jacobi-Matrix `J_n = ∂(x_n, y_n)/∂(a, b)` mitführen.
  - Periode p ist das erste n mit `‖(J_n κ r)^{-1} (x_n, y_n)‖ < 1`. Die Scheibe wird dabei durch eine Ellipse ersetzt (Technik nach „knighty“ 2017).
  - Unser V1 kann das noch nicht (Ball-Test nur für Potenzformeln).
- **Newton 2D:** `J_p · Δ = −(x_p, y_p)`, wobei die 2×2-Matrix invertiert wird. Bei Festkomma-Orbit und floatexp-Matrix ist das wie bei `nucleus.rs`.
- **Größe** (Hunt & Ott 1997, angepasst): `L_n = ∂(x_n,y_n)/∂(x_1,y_1)`, `β = Σ_{n=1}^{p−1} L_n^{-1}`, `S = L_p β`, `s = 1/√|det S|`. Prüfwerte aus dem Paper:
  - Hauptschiff p = 1: s = 0,143;
  - p = 3 bei (−1,7549, 0): s = 0,00865;
  - p = 3 bei (0,87744, −1,5198): s = 0,00941.
- **Entzerren:**
  - Um ein Minischiff: Die Ansichtsmatrix ist `κ = normiert(β^{-1})` mit `|det κ| = 1`.
  - Ohne Minischiff: `κ = normiert(J_n^{-1})` eines nahen entkommenden Punkts (KF: „Auto skew (escape)“).
  - Polarzerlegung (Uhlig 1981) trennt Drehung und Streckung.
- **Misiurewicz:** `(J_{q+p} − J_q) Δ = −((x,y)_{q+p} − (x,y)_q)`. Der Multiplikator ist eine 2×2-Matrix `m`, der Ähnlichkeitsfaktor `√|det m|`. Prüfwerte:
  - (0, −1): `m = [[4, 4], [−4, 4]]`, also 4√2 und 45°;
  - (0,82443, −1,6657): q = 3, p = 1, Faktor 3,3362 bei 40,387°.
  - Manche Misiurewicz-Domänen sind „Phantome“ ohne Punkt in der Mitte, weil die Abbildung nicht analytisch ist.
- **Eingebettete Quasi-Julia-Mengen:** auch hier `s_J ≈ √(s_O s_I)`.

**Architekturfolge:**
- `Location` kennt heute nur eine Drehung. Entzerren braucht eine **2×2-Ansichtsmatrix** (Drehung · Scherung) in `Location`, in der Pixelabbildung (`fz-core::frame`), in GPU-Kernen, im Video und in den Ortsdateien.
- Das ist eine Vertragsänderung und braucht ein ADR. Abstimmung mit P1/P4.
- Die Jacobi-Rekursion braucht die exakten Vorzeichen von x und y. Diese liefert der Festkomma-Orbit `hp`; der Achsenfehler aus V1 betrifft nur CFexp.

### 3.8 Andere Formeln

**Holomorphe Familien mit freiem kritischen Punkt** (Multibrot, Nova, Lambda, Sinus, cosh, Magnet mit kritischem Startwert …):
- Nach McMullen („The Mandelbrot set is universal“, 2000) enthalten ihre Parameterebenen **Kopien von M**. Unsere Minibrot-Werkzeuge verallgemeinern sich, wenn der Orbit beim kritischen Punkt (bzw. singulären Wert) `z_c` startet:
  - **Periode:** Ball-Test `|Z_n − z_c| < r·|dZ_n/dc|` mit `dZ_{n+1} = f_z(Z_n, c)·dZ_n + f_c(Z_n, c)`.
  - **Kern:** Newton auf `Z_p(c) − z_c = 0`.
  - **Größe** (eigene Verallgemeinerung von Herleitung §4): `s ≈ 1/(a · λ · Z_p'(c))` mit `λ = Π_{i=1}^{p−1} f_z(Z_i)` und `a = ½ f_zz(z_c)`. Für Mandelbrot ist a = 1 und `Z_p' = λβ`, also wieder `1/(βλ²)`.
  - Ein Rechentest gegen gerenderte Bilder steht noch aus.
- **Misiurewicz** analog mit `Z_{q+p} = Z_q`.
- **Exponential** (`e^z + c`) hat keinen kritischen Punkt, aber den asymptotischen Wert 0. Der Orbit von 0 spielt dieselbe Rolle.
- **Tiefe:** In V1 rechnen diese Formeln in f32/f64 bis etwa 10⁵ bzw. 10¹³. Die Werkzeuge laufen dort in f64 und sind praktisch kostenlos. Tiefer erst mit P2/P4.

**Newton-Fraktale (Wurzelbecken):**
- Interessant sind die Beckengrenzen, also die Julia-Menge der Newton-Abbildung. Dort treffen sich alle Becken.
- Bei kubischen und höheren Polynomen gibt es freie kritische Punkte der Newton-Abbildung (Nullstellen von f''). Liegen Parameter so, dass deren Orbit **keine** Wurzel erreicht, entstehen Mandelbrot-Kopien (Curry, Garnett, Sullivan 1983).
- Werkzeug: „Kopie finden“ über den Orbit des freien kritischen Punkts wie oben. Für reine Bilder ohne Parameter bleibt die Beckengrenze das Ziel; das bewertet V1 schon.
- Hubbard, Schleicher, Sutherland (2001) liefern Startpunkte, die garantiert alle Wurzeln finden. Damit lässt sich prüfen, ob eine Ansicht alle Wurzeln enthält.

**Julia-Mengen (dynamische Ebene, c fest):**
- J_c ist an abstoßenden periodischen Punkten **exakt selbstähnlich** (Linearisierung mit Multiplikator μ). Gleiches gilt an Urbildern des kritischen Punkts.
- Werkzeuge:
  - (a) „Zum Knoten“: Urbild von 0 nahe dem Klick, per Newton auf `f^k(z) = 0` oder direkt durch Rückwärtsiteration mit Zweigwahl.
  - (b) „Spirale“: abstoßender Zyklus `f^p(z) = z` per Newton, Multiplikator μ wie in 3.4.
  - (c) Bei c nahe einem tiefen Minibrot enthält J_c kleine Julia-Kopien um 0 und ihre Urbilder: „Zur kleinen Julia-Kopie“.
- **Wichtigster Hinweis für Laien:** Bei Julia-Mengen entsteht Neues über die **Wahl von c**, nicht über tiefes Zoomen. Das Werkzeug „Julia zu diesem Ort“ (Alt+Klick) gibt es schon. Ergänzung: Bei einem tiefen Mandelbrot-Ort ist c = Mitte und die Julia-Ansicht wird bei z = 0 und Zoom ≈ 1/√|s| geöffnet. Dort liegt die kleine Julia-Kopie.

**Lyapunov (Markus–Hess 1989):**
- Interessant ist die Grenze zwischen Stabilität (λ < 0) und Chaos (λ > 0) sowie die „superstabilen“ Kurven. Auf ihnen trifft der Orbit den kritischen Punkt x = ½, und λ geht gegen −∞ (dunkle Rückgrate der Formen).
- Werkzeug: Kacheln mit Vorzeichenwechsel von λ bevorzugen (DE-Kanal enthält λ, V1 nutzt ihn schon). Tiefe ist durch f64 begrenzt, deshalb kein Strukturwerkzeug.

**Phoenix, Manowar, Spider** (Formeln mit Gedächtnis, 2D-Abbildungen):
- Ball-Test mit 4×4- bzw. 2×2-Jacobi-Matrix wie bei Burning Ship. Ob es Minibrot-Kopien gibt, ist offen (Katalog-Bericht).
- Später, nach P2.

### 3.9 Automatische Bewertung (ohne KI zuerst)

V1 bewertet Kacheln über „Unruhe“ (Anteil der Sprünge zwischen Nachbarn), „Mischung“ (etwas Innenfläche) und eine Strafe für reine Innenflächen. Vorgeschlagene Maße, alle auf dem Rohbild (`RawImage`, 240p–720p, CPU, ≤ 10 ms):

| Maß | Berechnung | Wirkung | Beleg |
|---|---|---|---|
| Unruhe (V1) | Anteil der Nachbarpaare mit Sprung in log(n) oder innen/außen | Details vorhanden | V1 |
| **Box-Dimension** der Kantenmaske | Kanten = Sprung oder DE < 1 Pixel; Zählen bei Kastengrößen 2–64; Steigung | **Bandpass 1,2–1,8**, Schwerpunkt 1,3–1,5: weder leer noch Rauschen | Spehar/Taylor; Bies 2016; Katalog-Bericht |
| **Entropie** der Iterationswerte und Farben | Histogramm von log(n) bzw. der Helligkeit (64 Klassen) | Abwechslung; zu hoch = Rauschen | Ashlock & Tsang 2015 |
| **Kompressionsverhältnis** | Größe des komprimierten Graustufenbilds / Rohgröße | Bildkomplexität, korreliert mit menschlichen Urteilen | Machado & Cardoso 1998; Forsythe u. a. 2011 |
| **Drehsymmetrie** um die Mitte | Polarabtastung (Ringe 0,2–0,9 Bildhöhe, gefiltert), Korrelation bei Drehung um 360°/m, m = 2 … 8 | Bonus für Mandala-Formen; prüft „Form verdoppeln“ | eigenes Experiment E1 |
| **Strukturbonus** | Strukturfinder meldet Minibrot oder Spirale im Bild | „Etwas zu sehen“ | eigene Idee |
| **Neuheit** | Abstand der Merkmale zu den letzten k Ansichten und Lesezeichen | gegen Wiederholung (Autopilot) | Novelty Search (Lehman & Stanley 2011) |

**Gesamtwert:**
- Formel: `Unruhe^½ · Bandpass(Dim) · Mischung · (1 + 0,3·Symmetrie) · (1 + 0,2·Struktur)`, dazu ±20 % Zufall wie in V1.
- Die Gewichte sind Startwerte; ein Nutzertest legt sie fest.
- Gelernte Modelle (CLIP-IQA, LAION-Ästhetik) **nur später und nur zum Sortieren**. Der Katalog-Bericht zeigt: ρ ≈ 0,8 im Mittel, aber schwach bei Favoriten. Dazu kommen Modellgröße und Lizenz (R4 prüfen).

### 3.10 Vielfalt-Galerie (MAP-Elites): wonach suchen

Den Algorithmus entwirft P3. P7 legt fest:

- **Merkmalsachsen** (Zellen des Archivs):
  - (1) **Strukturtyp:** Minibrot / Spirale / Julia-Form k-fach / Filament / Beckengrenze;
  - (2) **Symmetrieordnung** m ∈ {1, 2, 4, 8, 3, 6};
  - (3) **Dimension** in 4 Klassen von 1,2 bis 1,8;
  - (4) **Tiefe** in Klassen 10⁰–10¹⁰, 10¹⁰–10⁵⁰, 10⁵⁰–10²⁰⁰, > 10²⁰⁰.
- **Güte:** Gesamtwert aus 3.9.
- **Mutationen = unsere Navigationswerkzeuge.** Zufällige Koordinaten finden in der Tiefe fast nur Rauschen oder Leere. Die Mutationen sind daher:
  - „zum Minibrot nahe einem zufälligen Kachelpunkt“;
  - „Formstufe k“;
  - „zur Spirale“;
  - „Morph-Schritt“;
  - „kleiner Versatz und Zoom × 2–8“;
  - „Farbphase und Verlauf“.

  So entstehen strukturierte, tiefe Kandidaten mit wenigen Renderings. Jede Mutation kostet einen Newton und ein 240p-Bild.

### 3.11 Autopilot (geführter Flug)

**Vorbilder:**
- XaoS fährt „into interesting boundaries“ und kehrt um, wenn es langweilig wird.
- Der Auto Explorer von Fractal eXtreme sucht Nachbarn mit stark verschiedener Iterationszahl.

**Unser Ablauf je Schritt (240p–480p):**
1. Bild rechnen, Kacheln bewerten (3.9), Strukturfinder auf die Mitte anwenden (Ergebnisse der Referenzwahl).
2. Ziel wählen: gewichteter Zufall über (Kachelwert × Neuheit). Mit Wahrscheinlichkeit p_s ein **Strukturziel**: Formstufe, Spirale, Minibrot-Julia-Form.
3. Hinfliegen mit der vorhandenen Zoom-Animation, Faktor 4–16 je Schritt oder direkt zur Strukturtiefe mit Zwischenbildern.
4. **Abbruch oder Rückschritt**, wenn:
   - Innenfläche > 90 %;
   - Dimension > 1,9 (Rauschen) oder < 1,1 (leer);
   - Iterationsgrenze oder Präzisionsgrenze erreicht;
   - drei Schritte ohne Wertgewinn.

   Rückschritt = zum besten Ort der letzten 5 Schritte, anderes Ziel.
5. Der Nutzer kann jederzeit eingreifen:
   - „Gefällt mir“ = Lesezeichen;
   - „Nicht hierhin“ = Rückschritt und dieses Ziel sperren;
   - Pause;
   - Regler „Abenteuerlust“ (Gewicht der Neuheit).
6. Der Weg wird als Pfad gespeichert. „Diesen Flug als Video“ rechnet ihn rückwärts als Zoomvideo (P1/P3).

**Kosten:** etwa 0,3–2 s je Schritt bei 240p bis 10¹⁰⁰⁰ (V1-Messungen), dazu Newton bei Strukturzielen.

---

## 4. Werkzeugkasten für unser Programm (Bedienkonzept)

**Grundsätze:**
- Kein Werkzeug verlangt Zahlen. Jedes zeigt vorher, **was** passiert (Vorschau oder Markierung), und ist abbrechbar (P1: Fortschritt, Restzeit).
- Alle sind im Menü und in der Hilfe erklärt (N4).
- Fachbegriffe stehen nur im Tooltip („Minibrot = kleine Kopie der ganzen Menge“).

### 4.1 Oberfläche

- **Werkzeugleiste:** Knopf **Entdecken** (V1: Vorschläge) mit Aufklappmenü:
  - Vorschläge
  - Was ist hier?
  - Form verdoppeln (Klick-Werkzeug)
  - Spirale
  - Minibrot
  - Autopilot
  - Interessant-Karte
- **Seitenleiste, neuer Reiter „Entdecken“:**
  - Strukturliste der aktuellen Ansicht als Bildkarten mit Aktionsknöpfen.
  - Tiefenleiste mit dem Weg.
  - Einstellungen für den Autopiloten.
- **Im Bild:** dünne Markierungen mit Symbol:
  - ◎ Minibrot;
  - ꩜ Spirale;
  - ✣ Julia-Form;
  - Kreis um die Suchstelle beim Klick-Werkzeug.

  Ein Klick auf eine Markierung öffnet eine kleine Karte mit Aktionen.

### 4.2 Die Werkzeuge im Einzelnen

| # | Name / Bedienung (Deutsch für Laien) | Was passiert intern | Kosten | Aufwand |
|---|---|---|---|---|
| 1 | **Minibrot-Ziele:** „Zum nächsten Minibrot“ (M) zeigt jetzt drei Karten: **Julia-Form** („die Form um das Minibrot, zweifach“), **Form verdoppeln** („was du jetzt siehst, doppelt“), **Minibrot**. Dazu „Mehr Minibrots“: nächstes / größtes / tiefstes | Vorhandene Suche + 3.2-Ziele; Vorschaukarten in 240p | wie heute + 3 kleine Bilder | S |
| 2 | **Was ist hier?** Ein Klick zeigt Markierungen und eine Liste: „Minibrot, Periode 1 234, Tiefe 10^412“, „Spiralzentrum (dreiarmig)“, „Du bist in einer Julia-Form (2-fach)“ | Ball-Periode an Mitte und Ring, Misiurewicz-Domänen p ≤ 64, Newton je Kandidat, Symmetriemaß | 0,1 s – einige s (abhängig von p, q) | M |
| 3 | **Form verdoppeln:** „Klicke auf eine Stelle der Form, die du verdoppeln willst.“ Sofort erscheint eine Vorschau (halbtransparent). „Los“ fliegt hin. Zweiter Modus „vierfach“ | Minibrot nahe dem Klick (3.3), Ziel 1 − 2^{-k}, Mitte `c_p − s/2`, Inflection-Vorschau auf der GPU | Newton + < 1 ms Vorschau | M |
| 4 | **Spirale:** „Zum Spiralzentrum“ und „Spiralflug“ (Zoom mit Mitdrehen, endlos) | Domäne, Newton (voll), D; Drehung `arg D / ln\|D\|`; im Video eine nahtlose Schleife über eine Periode | Domäne 0,1–2 s + Newton | M |
| 5 | **Live-Hinweise:** dezente Plakette unten rechts: „Minibrot in Tiefe 10^37 – hinfliegen?“ | `auto_reference` macht Ball-Test und Newton ohnehin. Ergebnis (Periode, Kern, Größe) an die Oberfläche geben | ≈ 0 | S |
| 6 | **Interessant-Karte:** Overlay mit Wärmefarben über spannenden Gebieten; Vorschläge (V1) nutzen dieselben Werte | 3.9 auf Kacheln 32×18 | < 10 ms | S–M |
| 7 | **Autopilot:** Start/Pause, „Gefällt mir“, „Nicht hierhin“, Regler „ruhig ↔ abenteuerlich“; am Ende „als Video“ | 3.11 | 0,3–2 s je Schritt | M–L |
| 8 | **Symmetrie aufbauen:** „Wie viele Stufen? 2–6“; je Stufe 3–6 Vorschlagskarten (Inflection-Vorschau), Wahl oder „Automatisch“ | Wiederholung von 3 mit Kandidatenring | Sekunden bis Minuten (p verdoppelt sich je Stufe) | L |
| 9 | **Entzerren** (Burning Ship & Co.): Knopf „Gerade rücken“, automatisch beim Minischiff-Ziel | 3.7, 2×2-Ansichtsmatrix | Newton 2D | M–L + ADR |
| 10 | **Minibrot und Spirale bei weiteren Formeln** (Nova, Lambda, Sinus, cosh, Multibrot-Julia) | 3.8, kritischer Orbit | f64, ms | M |
| 11 | **Tiefenleiste:** senkrechte Leiste am Rand mit log-Zoom, Marken der durchflogenen Strukturen; ein Klick springt zurück; „Weg als Video“ | Verlauf (V1) + Strukturmarken | 0 | M |
| 12 | **Strukturkarte für Experten:** Färbung nach Periode der Atom-Domäne, wahlweise Misiurewicz-Domänen | Zusatzkanal min-\|Z_n\|-Index oder CPU-Overlay in 240p | ≈ +5 % Rechenzeit, nur wenn aktiv | S–M |
| später | Symbolische Adresse anzeigen, Orte als Winkel; „Ähnliche Orte“ über MAP-Elites-Merkmale; gelernte Ästhetik | 3.6, 3.10 | – | L |

---

## 5. Abnahmekriterien und Tests

**Automatische Tests** (Rust, schnell, ohne lange Läufe):

| Prüfung | Sollwert | Quelle |
|---|---|---|
| Misiurewicz-Newton ab 0,05 + 0,95i, (q, p) = (2, 2) | Konvergenz auf i, D = 4 + 4i ± 10⁻⁹ | E2 |
| Misiurewicz bei −0,10109636 + 0,95628651i | Typ (4, 1), arg D = 119,55° ± 0,01° | E2, Devaney |
| Domänensuche + Newton um −0,7436 + 0,1318i, p ≤ 40 | findet `M_{30,33}` bei (−0,743608256744596, 0,131787411550946), < 1 s | E2 |
| Selbstähnlichkeit bei c = i | Ringkorrelation (ρ und ρ/\|D\| mit arg D gedreht) > 0,95 | E2 |
| Formstufen-Ziel p39-Insel, Ansicht bei t = 0,5 | Ziel-Zoom k = 1 bei t = 0,75 ± 0,005, Mitte `c_p − s/2` | E1 |
| Symmetrie nach „Form verdoppeln“ (p39, 240p) | Drehsymmetrie m = 2 deutlich höher als vorher (Schwelle im Test festlegen, E1 geglättet ≈ 0,5–0,6) | E1 |
| Burning Ship p = 3 bei (−1,7549, 0) bzw. (0,87744, −1,5198) | Größe 0,00865 bzw. 0,00941 (±2 %) | Helm-Paper |
| Burning Ship Misiurewicz (0, −1) | m = [[4, 4], [−4, 4]] (Vorzeichen je nach Achsenkonvention) | Helm-Paper |
| Kern p5060 (vorhanden) | Größe 1,1·10⁻⁴¹ | K5 |
| Inflection-Vorschau | Bild eines punktsymmetrischen Testmusters bleibt symmetrisch; Abbildung `f + u²/ρ` pixelgenau | eigener Test |
| Bewertungsmaße | Box-Dimension einer Geraden ≈ 1 ± 0,05, eines Rauschbilds ≈ 2 ± 0,1; Entropie eines flachen Bilds = 0 | synthetisch |

**Nutzertests** (M5-Kriterium, erweitert):
- Ein Testnutzer ohne Mathematik-Vorwissen findet in 10 Minuten mindestens 3 Stellen, die er speichern möchte (V1-Kriterium), davon **mindestens eine Julia-Form oder verdoppelte Form**.
- In 5 Minuten baut er mit „Form verdoppeln“ eine sichtbar 4-fach symmetrische Form (ohne Erklärung, nur mit Tooltips).
- Der Autopilot liefert in 3 Minuten mindestens 3 Orte, die der Nutzer „schön“ nennt, und bleibt nie länger als 10 s in leerem Innenraum oder Rauschen hängen.
- Kein Werkzeug blockiert die Oberfläche. Jedes zeigt Fortschritt und Restzeit und ist abbrechbar (N5).

---

## 6. Arbeitspakete für die spätere Umsetzung (parallelisierbar)

| Paket | Inhalt | Dateien / Module (Besitz) | Abhängig von | Aufwand |
|---|---|---|---|---|
| **E-A Mathematik Misiurewicz** | Domänensuche (Festkomma, Ringpuffer), voller Newton, Multiplikator, Typprüfung, Spiralparameter | neu `crates/fz-core/src/misiurewicz.rs` | – | M |
| **E-B Ziel-Tiefen und Inflection** | komplexe Größe, Formstufen-/Julia-Ziele, Symmetriezentrum, Inflection-Abbildung (reine Funktionen) | neu `crates/fz-core/src/navigate.rs`; in `nucleus.rs` nur neue Funktionen (komplexe Größe), keine Signaturänderung (P3 ändert Newton) | – | S |
| **E-C Strukturfinder** | Kandidaten (Kerne, Misiurewicz), Typen, Ergebnisliste `Feature {kind, point, period, preperiod, size, multiplier, targets}` | neu `crates/fz-core/src/structure.rs` | E-A, E-B | M |
| **E-D Engine-Jobs** | Hintergrund-Jobs „Struktur suchen“, „Ziel berechnen“, „Morph-Stufe“, Autopilot-Kern; Weitergabe der `auto_reference`-Funde | `crates/fz-engine/src/minibrot.rs` → umbenennen/erweitern zu `navigate.rs`; `lib.rs` (Events) | E-C, P1 (Job-Kasten) | M |
| **E-E Bewertung** | Maße 3.9 als reine Funktionen auf `RawImage`, Gesamtwert, Symmetriemaß | neu `crates/fz-app/src/discover/metrics.rs` (Umbau von `discover.rs` zu `discover/`) | – | S–M |
| **E-F Oberfläche** | Reiter „Entdecken“, Markierungen, Klick-Werkzeug mit Vorschau (GPU-Umrechnung im Färbe-Pfad), Karten, Tiefenleiste, Live-Plakette | `crates/fz-app/src/discover/ui.rs`, `overlay.rs`, `depthbar.rs`; kleine Änderungen in `ui_toolbar.rs`, `ui_canvas.rs`; Vorschau-Shader in `crates/fz-gpu/src/wgsl/` | E-D, E-E | M–L |
| **E-G Autopilot** | Steuerlogik 3.11, Pfad, „als Video“ | `crates/fz-app/src/discover/autopilot.rs`; Videoübergabe an `fz-video` (P1/P3) | E-D, E-E | M |
| **E-H Betragsformeln** | Jacobi-Periode, Newton 2D, Größe, Entzerren, Misiurewicz 2D | neu `crates/fz-core/src/nucleus2d.rs`; **ADR** „Ansichtsmatrix“ (`location.rs`, `frame.rs`, GPU, Video, Ortsdateien) | P4, ADR | M–L |
| **E-I Weitere Formeln** | kritischer Orbit, Ball/Newton/Größe für holomorphe Familien, Julia-Werkzeuge (Knoten, Zyklus) | neu `crates/fz-core/src/critical.rs` | Formelkatalog; tiefer erst mit P4 | M |
| **E-J Strukturkarte** | min-\|Z_n\|-Index als Zusatzkanal oder CPU-Overlay | `fz-core/src/render/`, `fz-gpu` (Kanal), `fz-color` (Overlay-Färbung) | P8 (Färbung) abstimmen | S–M |

**Reihenfolge:**
- Zuerst E-A, E-B und E-E parallel (reine Funktionen, eigene Dateien, keine Konflikte).
- Dann E-C, danach E-D und E-F.
- E-H nur nach dem ADR, E-I unabhängig.

**Konfliktregeln:**
- `nucleus.rs` gehört P3/P5 (schnellerer Newton). P7-Pakete fügen dort nur Funktionen hinzu.
- `discover.rs` wird von E-E in einen Ordner umgebaut. Das ist vorher mit P1 abzustimmen (Menü, Werkzeugleiste).

---

## 7. Offene Fragen an den Nutzer

1. **Symmetrie aufbauen:** Ein Klick für n Stufen? Das kann in großer Tiefe Minuten dauern. Oder Schritt für Schritt mit Vorschlagskarten? Vorschlag: Schritt für Schritt, mit „Automatisch“ als Zusatz.
2. **Entzerren (Burning Ship):** Darf die Ansicht geschert sein? Orte, Lesezeichen und Videos speichern dann eine 2×2-Matrix statt nur einer Drehung; ältere Ortsdateien bleiben lesbar. Das ist eine Architekturänderung (ADR).
3. **Expertenansichten** (Strukturkarte, Perioden, innere Winkel, später externe Winkel): Sollen sie sichtbar sein oder hinter einem Schalter „Expertenmodus“ liegen?
4. **Autopilot und Video:** Soll jeder Autopilot-Flug automatisch als Video-Weg gespeichert werden?
5. **Gelernte Ästhetik** (CLIP o. ä.): Das sind mehrere hundert MB Modell, und die Lizenz ist zu prüfen. Erst später, oder gar nicht?
6. **KFR-Import:** Viele Community-Orte gibt es als KFR-Text. Soll „Einfügen“ auch KFR verstehen (P6)?

---

## 8. Experimente (P7)

Ort: Scratch-Verzeichnis `p7-experimente/exp` (eigenes Rust-Programm, f64, ohne Abhängigkeiten, nicht im Workspace).

| # | Was | Ergebnis |
|---|---|---|
| E1 | Insel p = 39 bei −0,7436423016578859 + 0,1318265198125947i (Größe 2,17·10⁻⁶, Newton aus Rastersuche). Bilder bei Bildhalbhöhe s^t | t = 0,5: Seepferdchen-Spirale. t = 0,75: dieselbe Spirale zweifach, punktsymmetrisch. t = 0,875: Minibrot mit vierfachem Kranz. Die Halbierungsregel ist bestätigt. Ringkorrelation (geglättet) für m = 2: 0,5–0,63 bei t = 0,72–0,92, roh schwächer (Filamente, Zentrum `c_p − s/2`). Fazit: Für automatische Tests das Symmetriemaß glätten (Polarabtastung über Ringbreite). |
| E1b | Multibrot 3 | nicht aussagekräftig: Die Rastersuche fand nur Satelliten-Knospen. Die Regel `1 − d^{-k}` ist hergeleitet und deckt sich mit dem KF-Handbuch, ist aber nicht eigens gemessen. |
| E2 | Misiurewicz: c = i, `M_{4,1}`, Seepferdchental | siehe 3.4: D = 4 + 4i, Selbstähnlichkeit 0,99, arg D = 119,55°, 8 Spiralzentren in 0,1 s |

---

## 9. Quellen

**Kalles Fraktaler und Werkzeuge** (nur Dokumentation):
- Q1 C. Heiland-Allen, K. Runmo u. a.: *Kalles Fraktaler 2+ Manual* (2.15.x), <https://mathr.co.uk/kf/manual.html>
- Q2 R. Munafo: *Newton-Raphson Zooming*, Mu-Ency, <https://mrob.com/pub/muency/newtonraphsonzooming.html>
- Q3 Wikibooks: *Fractals/Iterations in the complex plane/sculpt* (zitiert Dinkydau), <https://en.wikibooks.org/wiki/Fractals/Iterations_in_the_complex_plane/sculpt>; Wikibooks: *Fractals/kallesfraktaler*, <https://en.wikibooks.org/wiki/Fractals/kallesfraktaler>
- Q4 DinkydauSet: *Newton-Raphson zooming and Evolution zoom method*, <https://www.deviantart.com/dinkydauset/journal/Newton-Raphson-zooming-and-Evolution-zoom-method-657051421>; *3rd Order Evolution*, <https://www.deviantart.com/dinkydauset/art/3rd-Order-Evolution-502391042>
- Q5 Maths Town: *The Mandelbrot Set REMEMBERS!* (Beschreibung über Internet-Archive-Spiegel), <https://archive.org/details/youtube-CdSXlzqN7Og>
- Q6 Maths Town: Videoseiten <https://www.maths.town/videos/> („Eye of the Universe“, „A Trip to Infinity“) und Beschreibungen über Internet-Archive-Spiegel: Eye of the Universe <https://archive.org/details/youtube-pCpLWbHVNhk>, A Trip to Infinity <https://archive.org/details/youtube-fFyC68CIEio>, The Edge of Infinity <https://archive.org/details/youtube-u1pwtSBTnPU>, The Land <https://archive.org/details/youtube-k6lBkuPp36s>, Deskew <https://archive.org/details/youtube-1OLG8jYmnEU>
- Q7 R. Munafo: *Leavitt navigation*, <https://mrob.com/pub/muency/leavittnavigation.html>; *Julia morphing*, <https://mrob.com/pub/muency/juliamorphing.html>
- Q8 fractalforums.com: *Concerning Newton Raphson Zooming* und *Kalles Fraktaler 2.9.3* (nur über Suchauszüge, Seite nicht erreichbar), <http://www.fractalforums.com/kalles-fraktaler/concerning-newton-raphson-zooming/>, <https://www.fractalforums.com/kalles-fraktaler/kalles-fraktaler-2-9-3>
- Q14 G. Billotey: *Fractalshades documentation* (Getting started, Mathematical background), <https://gbillotey.github.io/Fractalshades-doc/math.html>
- XaoS-Hilfe (Autopilot), Spiegel: <https://www.cs.usfca.edu/~wells/Math&Art/HomeLabs%20and%20Software/Xaos%203.5%20Mac%20OSX/XaoS.app/Contents/Resources/help/xaos.hlp>; Cygnus Software: *Fractal eXtreme Auto Explorer*, <https://cygnus-software.com/docs/html/AutoExplorerwindow.htm>
- Inflector Gadget, Forenthread (nur Beschreibung, GPL-Code nicht gelesen): <https://www.fractalforums.com/multi-platform/inflector-gadget-inflection-mapping-of-complex-quadratic-polynomials>

**Mathematik (Artikel und Paper):**
- Q9 C. Heiland-Allen: *Automated Julia morphing* (2016-02-25), <https://mathr.co.uk/blog/2016-02-25_automated_julia_morphing.html>
- Q10 C. Heiland-Allen: *Julia morphing symmetry* (2016-03-05), <https://mathr.co.uk/blog/2016-03-05_julia_morphing_symmetry.html>
- Q11 C. Heiland-Allen: *Efficient automated Julia morphing* (2017-11-09), <https://mathr.co.uk/blog/2017-11-09_efficent_automated_julia_morphing.html>
- Q12 C. Heiland-Allen: *Patterns in deep Mandelbrot zooms* (Zusammenfassung), <https://mathr.co.uk/web/m-patterns.html>, DOI 10.21428/108765d1.7c2589c1 (Paper nicht abrufbar)
- Q13 W. Jung: *Renormalization and embedded Julia sets in the Mandelbrot set*, Preprint 2018, <https://mndynamics.com/papers/embed.pdf>
- C. Heiland-Allen: *At the Helm of the Burning Ship*, Proc. EVA London 2019, DOI 10.14236/ewic/EVA2019.74, <https://mathr.co.uk/helm/AtTheHelmOfTheBurningShip-Paper.pdf>, Übersicht <https://mathr.co.uk/web/helm.html>
- C. Heiland-Allen: *Newton's method for Misiurewicz points* (2015-01-26), <https://mathr.co.uk/blog/2015-01-26_newtons_method_for_misiurewicz_points.html>
- C. Heiland-Allen: *Misiurewicz domains* (2015-02-01), <https://mathr.co.uk/blog/2015-02-01_misiurewicz_domains.html>
- C. Heiland-Allen: *Asymptotic self-similarity* (2017-06-06), <https://mathr.co.uk/blog/2017-06-06_asymptotic_selfsimilarity.html>
- C. Heiland-Allen: *Interior coordinates in the Mandelbrot set* (2013), <https://mathr.co.uk/blog/2013-04-01_interior_coordinates_in_the_mandelbrot_set.html>; *Atom domains and Newton basins* (2021), <https://mathr.co.uk/blog/2021-11-12_atom_domains_and_newton_basins.html>; *Newton's method in the Mandelbrot set* (bonds), <https://mathr.co.uk/mandelbrot/bonds.pdf>; *m-describe* (Beschreibung), <https://mathr.co.uk/web/m-describe.html>
- C. Heiland-Allen: *Deriving the size estimate* und *Atom domain size estimation* (siehe [herleitung](../herleitung/referenzorbit-perioden-newton.md))
- R. L. Devaney (Hrsg. E. Demidov): *Misiurewicz points and the M-set self-similarity*, LibreTexts, <https://math.libretexts.org/Bookshelves/Scientific_Computing_Simulations_and_Modeling/The_Mandelbrot_and_Julia_sets_Anatomy_(Demidov)/6%3A_Periodic_and_preperiodic_points/6.2%3A_Misiurewicz_points_and_the_M-set_self-similarity>
- R. Munafo: *Misiurewicz point*, <https://mrob.com/pub/muency/misiurewiczpoint.html>; *Atom domain*, <https://mrob.com/pub/muency/atomdomain.html>; *Finding the period of a mu-atom*, <https://www.mrob.com/pub/muency/period.html>
- Tan Lei: *Similarity between the Mandelbrot set and Julia sets*, Comm. Math. Phys. 134 (1990) 587–617
- T. Kawahira, M. Kisaka: *Julia sets appear quasiconformally in the Mandelbrot set*, arXiv:1804.00176
- A. Douady, X. Buff, R. Devaney, P. Sentenac: *Baby Mandelbrot sets are born in cauliflowers*, in: The Mandelbrot Set, Theme and Variations, LMS LN 274, 2000
- C. McMullen: *The Mandelbrot set is universal*, ebd., LMS LN 274, 2000
- B. Hunt, E. Ott: *Structure in the parameter dependence of order and chaos for the quadratic map*, J. Phys. A 30 (1997) 7067–7076
- T. Kawahira: *An algorithm to draw external rays of the Mandelbrot set* (2009), <https://www1.econ.hit-u.ac.jp/kawahira/programs/mandel-exray.pdf>
- D. Schleicher: *Internal addresses of the Mandelbrot set and Galois groups of polynomials* (arXiv:math/9411238); H. Bruin, D. Schleicher: *Symbolic dynamics of quadratic polynomials* (Mittag-Leffler-Report 2002)
- J. Milnor: *Periodic orbits, external rays and the Mandelbrot set: an expository account*, Astérisque 261 (2000)
- J. Curry, L. Garnett, D. Sullivan: *On the iteration of a rational function: computer experiments with Newton's method*, Comm. Math. Phys. 91 (1983) 267–277
- J. Hubbard, D. Schleicher, S. Sutherland: *How to find all roots of complex polynomials by Newton's method*, Invent. Math. 146 (2001) 1–33
- M. Markus, B. Hess: *Lyapunov exponents of the logistic map with periodic forcing*, Computers & Graphics 13 (1989) 553–558
- F. Uhlig: *Explicit polar decomposition and a near-characteristic polynomial: the 2×2 case*, Linear Algebra Appl. 38 (1981)

**Bewertung und Vielfalt** (Details im Katalog-Bericht, intern, nicht veröffentlicht):
- B. Spehar, R. Taylor: *Fractals in art and nature: why do we like them?*, SPIE 8651 (2013)
- A. J. Bies u. a.: *Aesthetic responses to exact fractals driven by physical complexity*, Front. Hum. Neurosci. 2016, <https://pmc.ncbi.nlm.nih.gov/articles/PMC4873502>
- D. Ashlock, J. Tsang (IEEE CEC 2015): evolutionäre Suche nach Iterationsformeln mit der Entropie der Fangzahl-Verteilung als Fitness, <https://gpbib.pmacs.upenn.edu/gp-html/Ashlock_2015_CEC.html>
- P. Machado, A. Cardoso: *Computing aesthetics*, SBIA 1998, LNCS 1515
- A. Forsythe u. a.: *Predicting beauty: fractal dimension and visual complexity in art*, Br. J. Psychol. 102 (2011) 49–70
- J. Lehman, K. Stanley: *Abandoning objectives: evolution through the search for novelty alone*, Evol. Comput. 19 (2011)
- J.-B. Mouret, J. Clune: *Illuminating search spaces by mapping elites*, arXiv:1504.04909
- J. McCormack, C. Cruz-Gambardella: *Quality-diversity for aesthetic evolution*, arXiv:2202.01961; Krol & McCormack 2026, arXiv:2606.00112

---

## 10. Stand der Umsetzung (Welle 1, 2026-12-05)

| Paket | Stand | Code |
|---|---|---|
| E-A Misiurewicz | fertig: Domänen (mit drei Regeln für die Tiefe), voller Newton mit Deflation im Festkomma, Typprüfung, Multiplikator, Spiral-Kennzahlen | `fz-core/src/misiurewicz.rs` |
| E-B Ziel-Tiefen, Inflection | fertig: komplexe Größe, Atom-Domäne (`nucleus::nucleus_details`), Formstufen, Julia-Form, Symmetriezentrum, Inflection-Vorschau | `fz-core/src/navigate.rs` |
| E-C Strukturfinder | fertig (Minibrots, Spiralen; Satelliten-Knospen ausgeschlossen) | `fz-core/src/structure.rs` |
| E-D Engine-Jobs | fertig: Minibrot-Suche mit Zielen, „Struktur suchen“, „Ziel berechnen“, Live-Hinweis aus der Referenzwahl | `fz-engine/src/navigate.rs`, `lib.rs`, `worker.rs` (`publish_finding`) |
| E-E Bewertung | fertig: Unruhe, Box-Dimension mit Bandpass, Entropie, Drehsymmetrie, Gesamtwert, Interessant-Karte | `fz-app/src/discover/metrics.rs` |
| E-F Oberfläche | fertig: Zielwahl mit Bildkarten, Markierungen mit Schildern, Form verdoppeln mit Vorschau, Spirale und Spiralflug, Live-Plakette, Interessant-Karte, Tiefenleiste, Expertenmodus, Menü, Hilfe | `fz-app/src/discover/{mod,ui}.rs` |
| KFR-Import | fertig (Einfügen, Öffnen) | `fz-app/src/locfile.rs` |
| E-G Autopilot | fertig (Welle 2): Kacheln × Ähnlichkeit × Neuheit, Strukturziele, Flug in Teilschritten, Rückschritt, „Gefällt mir“/„Zurück“/Pause/Abenteuerlust, letzter Flug → Video-Dialog | `fz-app/src/discover/autopilot.rs` |
| „Symmetrie aufbauen“ | fertig (Welle 2): Vorschlagskarten je Stufe (Ring-Kandidaten, `TargetRequest::MinibrotsAt`, bewertete Inflection-Vorschau), n Schritte automatisch | `fz-app/src/discover/morph.rs`, `fz-engine/src/navigate.rs` |
| Vielfalt-Galerie (P3 §6, P5-3) | fertig (Welle 2) | `fz-app/src/discover/vielfalt.rs`, `vielfalt_ui.rs` |
| Grenzen aus Welle 1 | große Spiralen in der Tiefe (frühe Domänen), Julia-Form nie flacher als die Ansicht, Vorschau mit Umgebungsbild | `fz-core/src/misiurewicz.rs`, `structure.rs`, `navigate.rs`; `fz-app/src/discover/preview.rs` |
| E-H … E-J | **offen** | – |

**Abweichungen vom Entwurf** (Begründung in [herleitung/entdecken-misiurewicz-ziele.md](../herleitung/entdecken-misiurewicz-ziele.md)):

1. Formstufen relativ zu `z_s` (halbe Bildhöhe = |s|), nicht zu `z_mini`; sonst t = 0,79 statt 0,75 bei E1.
2. Julia-Form: Mittel aus `|s|^{3/4}` und der Atom-Domäne `|Z_q|/|Z_p'|` (die Formel mit `Z_q'` ergab mehr als die ganze Ansicht).
3. Domänensuche: q ≥ 2, Minimum erst nach dem Verlassen des Musters, nur Präperioden ab der Auflösung der Ansicht; Perioden zusätzlich 2P und 3P der größten Atom-Perioden.
4. Spiralen gelten als sichtbar bei 45° … 500° Drehung je Zoom × 10.
5. Live-Hinweise lesen die fertige Referenz der Ansicht (keine zweite Rechnung); Hinweis nur, wenn der Kern im Bild liegt und das Minibrot mindestens 2⁵ tiefer liegt.
6. Vorschau von „Form verdoppeln“ auf der CPU statt im Färbe-Shader (kein Eingriff in die GPU-Kernel, P4-B).
7. Die Box-Dimension und alle Maße arbeiten mit `n − n_min` (in der Tiefe sonst wirkungslos).
8. (Welle 2) Vielfalt-Galerie: Tiefenklassen relativ zum Start, Drehsymmetrie als Spitze gegen die Nachbarwinkel (Herleitung §8).
9. (Welle 2) Autopilot: „Gefällt mir“ lenkt nur (keine Lesezeichen; Entscheidung des Nutzers: Flüge nicht automatisch speichern); „Diesen Flug als Video“ übergibt Start- und Endzoom an den vorhandenen Video-Dialog (ein Zoom in das Ende des Flugs) statt einen Pfad rückwärts zu rechnen.
10. (Welle 2) Julia-Form: entfällt, wenn sie nicht tiefer als die Ansicht liegt; die Zielwahl zeigt dann die nächste Formstufe (Herleitung §2, engine.md §17).
11. (Welle 2) Strukturfinder: frühe Misiurewicz-Domänen mit Newton-Abstandsschätzung (Herleitung §5), Perioden 1 … 40.

**Offene Fragen des Abschnitts 7:** Frage 3 (Expertenansichten) ist entschieden: hinter dem Schalter „Expertenmodus“, Standard aus. Frage 6 (KFR): ja, Import beim Einfügen und Öffnen.
