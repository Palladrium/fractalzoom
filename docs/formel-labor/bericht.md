# Formel-Labor (P9): neue Fraktalformeln erfinden und bewerten

- **Stand:** 2026-12-05
- **Auftrag:** Roadmap V2, Paket P9. Neue Formeln erfinden, im Look des Programms rendern, automatisch und per Sichtprüfung bewerten, auf Neuheit prüfen, Tiefzoom-Eignung abschätzen.
- **Werkzeug:** [`prototypes/formel-labor/`](../../prototypes/formel-labor/README.md). Es ist eigenständig, ohne Abhängigkeit von Workspace-Crates. Die Färbung ist ein Schnappschuss von `fz-color`.
- **Galerie:** [`galerie/`](galerie/), Kontaktbogen: [`galerie/kontaktbogen-top.png`](galerie/kontaktbogen-top.png).
- **Git:** nichts committet.

## 0. Ergebnis in Kürze

1. **Umfang:**
   - **807 Kandidaten** in 30 Familien mit je einer mathematischen Hypothese, dazu 9 Referenzformeln und **144 Mutanten** aus einer Evolutionsrunde, zusammen 960.
   - Bewertet wurde in zwei Runden: 729 Kandidaten ohne und 960 mit Streifenmaß, zusammen **1.689 Bewertungen**. Jede umfasst Übersicht, Stabilitätsbild und eine automatische Zoomkette bis 10⁶.
   - Die Rechenzeit lag bei etwa 6 Minuten je Runde mit 8 Threads.
   - **Sichtprüfung:** rund 160 Kandidaten als Kontaktbogen (Übersicht + 3 Tiefen je Kandidat). **23 Finalisten** in 480p mit Supersampling gerendert, 15 in der Rangliste.
2. **Die besten Funde:**

   | Rang | Fund | Formel | Sichtnote | Neuheit | Tiefzoom |
   |---|---|---|---|---|---|
   | 1 | **Fibonacci-Celtic** | `\|Re(z_n·z_{n−1})\| + i·Im(z_n·z_{n−1}) + c` | 9/10 | keine Fundstelle | mittel–hoch |
   | 2 | **Newton-Hybrid** | `z² + c` im Wechsel mit einem Newton-Schritt für z⁴ − 1 bzw. z³ − 1 | 9/10 | keine direkte Fundstelle | mittel |
   | 3 | **Fibonacci-Mandelbrot** | `z_{n+1} = z_n·z_{n−1} + c` | 8/10 | keine Fundstelle als Fraktal | **am besten geeignet**, mittel |
   | 4 | **Pol-Mandelbrot „Augen“** | `z² + c + ε/(z − p)` | 8/10 | verwandt mit McMullen/Devaney | mittel |
   | 5 | **Twist-/Ikeda-Mandelbrot** | `z²·e^{iκ\|z\|²} + c` bzw. `z²·e^{iκ/(1+\|z\|²)} + c` | 8/10 Übersicht, 6/10 Tiefe | keine Fundstelle | mittel |
   | 6 | **Magnet-Potenz** | `((z² + c − 1)/(2z + c − 2))^b` | 7,5/10 | Mathematik bekannt, nicht in Programmen | gering nach P4 |

   - **Fibonacci-Celtic:** Der Startwert formt Komet, Pfeil, Fisch oder Käfer; in der Tiefe Federn, Flammen, Korallen.
   - **Newton-Hybrid:** Mandelbrot mit Blütenknospen bzw. Linsenketten, rauschfrei in jeder Tiefe.
   - **Fibonacci-Mandelbrot:** Wachstum mit dem Goldenen Schnitt, in der Tiefe so reich wie Mandelbrot.
   - **Pol-Mandelbrot:** in der Tiefe Blasenschaum.
   - **Twist-/Ikeda-Mandelbrot:** Spiralgalaxien.
   - **Magnet-Potenz:** Blüten und Schaum.
3. **Bestätigte Hypothesen:**
   - Holomorphe Neuerungen bleiben in der Tiefe reich: Produkt-Gedächtnis, Newton-Hybrid, Polstelle.
   - **Nicht-konforme Formeln zerfallen in der Tiefe fast immer in Streifen.** Das betrifft quadratische Ebenenabbildungen, gemischte Konjugation, Zahlensystem-Wechsel und glatte Faltung. Sie liefern neue Übersichten, aber keine neuen Tiefen (§7.1).
4. **Empfehlung (§8):** zuerst **Fibonacci-Mandelbrot** und **Newton-Hybrid** als neue Formeln einbauen, dazu **Fibonacci-Celtic** mit Startwert-Regler. Als billige Erweiterung einen Regler „Drehwinkel“ an den Betragsformeln. Die Magnet-Potenz läuft im Zuge von P4 mit.

## 1. Vorgehen

### 1.1 Werkzeug

Ein eigener Formel-Interpreter rechnet jede Kandidatenformel pro Pixel in f64.
- Die Formel ist ein Ausdrucksbaum. Er wird zu einem Postfix-Programm übersetzt und generisch über den Zahlentyp ausgewertet. Er dient zum Erzeugen, Mutieren und Anzeigen.
- Es gibt drei Zahlentypen:
  - **`Cx`**: nur der Wert, für das schnelle Screening.
  - **`Jx`**: Wert plus reelle 2×2-Jacobimatrix nach dem Pixel. Damit gibt es Distanzschätzung und Kantenbetonung auch für nicht-konforme Formeln (Beträge, Konjugation, Komponenten-Ausdrücke). Der Wert ist `de = |z|·ln|z| / ‖J‖`.
  - **`Jet`**: holomorpher Taylor-Jet bis Ordnung 3. Er liefert f, f′, f″, f‴ automatisch für jedes holomorphe f und damit Newton, Halley, Schröder, Tschebyschow und Householder 3 für beliebige Funktionen.
- **Zustände:**
  - Gedächtnis: z₋₁, z₋₂;
  - ein zweites Register mit eigener Vorschrift (Kopplung, Ableitung, gleitendes Mittel);
  - wanderndes c (Spider);
  - Hybrid-Fahrpläne (AB, AAB, …);
  - Zustandsschalter (`cond > 0 ? A : B`);
  - Konvergenz als zweiter Ausgang (Magnet-artig).
- **Glättung:** wie in [formeln.md](../spec/formeln.md) §1.2, `frac = 1 − ln(ln|z|/ln R)/ln d`.
  - Der Grad d wird je Formel automatisch gemessen: Wachstum `ln|z_{n+1}|/ln|z_n|` am Ende einer Probebahn, über eine volle Periode des Fahrplans.
  - So erhalten z. B. die Produkt-Gedächtnis-Formeln d = φ = 1,618.
- **Konvergente Formeln:** wie formeln.md §1.3, mit ε = 1e-9. Die Wurzeln werden über die End-z geclustert und über die Zoomstufen weitergereicht.
- **Färbung:** wie [faerbung.md](../spec/faerbung.md):
  - Oklab-LUT mit 1024 Einträgen und den 20 Vorlagen des Programms;
  - Histogramm-, Log-, Wurzel- und Linear-Transfer;
  - Newton-Färbung mit goldenem Schnitt;
  - Lyapunov;
  - Kantenbetonung über DE;
  - Supersampling in linearem Licht.
- **Rendern:** parallel mit rayon, fest **8 Threads**.

### 1.2 Bewertungsablauf je Kandidat

1. **Automatischer Ausschnitt.** Probebild 192×108 → Rahmen um Randpixel und Nicht-Flucht-Pixel. Berührt die Struktur den Rand, wird bis zu viermal herausgezoomt.
2. **Übersicht** 240×136 und **Stabilitätsbild** 120×68.
   - Die Abweichung zwischen beiden Auflösungen (Mehrheitsklasse der 2×2-Blöcke) misst die Pixel-Instabilität.
   - Daraus folgt der Faktor `stab = clamp(1,6 − Abweichung/(Randdichte + 0,002), 0,15, 1)`.
3. **Zoomkette** in Schritten ×10 bis 10⁶.
   - Je Stufe wählt eine Stellensuche ein Fenster mit:
     - viel Randstruktur (gedeckelt);
     - gemischtem Innen/Außen-Anteil;
     - **wenig Streifigkeit** (Kohärenz des Strukturtensors, siehe §1.3);
     - leichter Bevorzugung der Bildmitte.
   - Die Stufen 10, 10³ und 10⁶ werden wie die Übersicht vermessen.
   - Iterationen: Fluchtzeit `300·(1 + 0,6·log₁₀ Zoom)`, Nullstellenverfahren `150–200·(1 + 0,3·log₁₀ Zoom)`.
   - Mit 10⁶ relativ zur Übersicht bleibt die Rechnung weit innerhalb von f64.
4. **Metriken je Bild** (Vorfilter, §1.3) → **Bildgüte q** → **Punktzahl**
   `S = 100 · (0,4·q_Übersicht + 0,6·Mittel(q_10, q_10³, q_10⁶)) · stab`.
5. **Vorschaustreifen** (Übersicht + 3 Tiefen) und Kontaktbögen. Die Sichtprüfung ist die eigentliche Bewertung (§4).
6. **Finalisten:** 854×480 mit 2×2-Supersampling, Vorlage und Transfer je Kandidat, Kantenbetonung über DE wo sinnvoll, Julia-Variante.

### 1.3 Metriken

| Metrik | Definition | Zweck |
|---|---|---|
| Randdichte `edge` | Anteil der Pixel mit Klassenwechsel zum Nachbarn oder Sprung `\|Δv\| > max(2, 0,12·v)` (v = n + frac) | Struktur vorhanden? (relativ, damit glatte, steile Bänder an parabolischen Rändern nicht zählen) |
| Box-Dimension `dim` | Steigung von log N(s) über log(1/s), s = 1…16 Pixel, auf der Randkarte | 1 = glatte Kurve, → 2 = flächig verästelt |
| Entropie `ent` | 0,8·Shannon-Entropie von ln(1+v) in 32 Klassen + 0,2·Klassenentropie, normiert | Vielfalt der Iterationswerte |
| Sprenkel `spk` | Anteil isolierter Pixel (Klasse ≠ 7 von 8 Nachbarn) bzw. Ausreißer gegen den Median der Nachbarn | Pixelrauschen, Staub |
| Kompressibilität `comp` | PNG-Größe / Rohgröße des gefärbten Bildes | Komplexitätsmaß (leer ≈ 0,02, Rauschen > 0,6) |
| Symmetrie `sym` | beste Übereinstimmung mit Spiegelung x, y oder Drehung 180° | nur Information |
| Farbreichtum `colr` | Entropie über 512 RGB-Klassen nach Histogramm-Transfer | nur Information (der Histogramm-Transfer macht fast alles bunt) |
| **Streifigkeit** `aniso` | kantengewichtete lokale Kohärenz des Gradientenfelds von ln(1+v), Kacheln w/15 | erkennt die „Streifen“, in die nicht-konforme Formeln in der Tiefe zerfallen (§3, H6) |
| Stabilität `stab` | siehe §1.2 | Rauschen gegen echte Feinstruktur |

**Bildgüte:**
```
q = q_edge · (0,4 + 0,6·q_dim) · (0,5 + 0,5·ent) · q_noise · (0,7 + 0,3·q_comp) · q_aniso
```
mit:
- `q_edge`: Rampe 0,004 → 0,05, flach bis 0,4, danach fallend;
- `q_dim = clamp((dim − 1)/0,5)`;
- `q_noise = 1 − spk/0,12`;
- `q_comp`: Glocke 0,05 … 0,55;
- `q_aniso = 1 − 0,75·clamp((aniso − 0,5)/0,4)`.

**Eichung an bekannten Formeln** (Runde 2):

| Formel | S |
|---|---|
| Nova | 79,6 |
| Newton z³ − 1 | 76,7 |
| Magnet I | 72,8 |
| Phoenix | 72,5 |
| Mandelbrot | 62,1 |
| Multibrot 3 | 59,5 |
| Celtic | 55,6 |
| Tricorn | 43,6 |
| Burning Ship | 39,8 |

Die Zahl trennt „leer/Rauschen/Streifen“ zuverlässig von „Struktur“. Sie misst aber **nicht Schönheit**:
- Das Burning Ship bekommt wenig, weil die Zoomkette in sein staubiges Inneres gerät.
- Die Mandelbrot-Tiefe wirkt bei 240 px körnig.

Deshalb gilt:
- **S ≥ 50:** in die Sichtprüfung;
- **Rangfolge:** nach eigener Sichtbewertung (§4).

### 1.4 Runden und Mengen

| Runde | Inhalt | Kandidaten | Bewertung |
|---|---|---|---|
| 1 | 25 Familien (Ideen H1–H10, H12–H17) + 9 Referenzen | 729 | ohne Streifenmaß. Ergebnis: Nicht-konforme Formeln landen mit Streifenbildern oben, deshalb kam das Streifenmaß dazu |
| 2 | dieselben 729 erneut + Runde-3-Familien (FIB2, TWIST2, NHYB, DERIV, EMA: 87) | 816 | mit Streifenmaß und streifenmeidender Stellensuche |
| Evolution | je 6 Mutanten der 24 besten Fluchtzeit-Kandidaten der neuen Familien (FIB, TWIST, NHYB, POLE, MEM, DERIV, EMA, MAG, COUP, ROT) | 144 | wie Runde 2 |
| Finale | 23 Kandidaten in 854×480 mit 2×2-Supersampling, Übersicht + 2–3 Tiefen, 5 Julia-Varianten | 23 | eigene Sichtprüfung |

**Gesamt:** 960 verschiedene Kandidaten, 1.689 Bewertungen. Die Kontaktbögen der Sichtprüfung umfassten rund 160 Kandidaten: je Familie die besten, die neuen Familien ausführlicher.

### 1.5 Neuheitsprüfung

Gesucht wurde mit Websuche und Abrufen, insgesamt rund 70 Suchen und Abrufe:
- KF2+-Handbuch (Formelteil vollständig);
- Ultra-Fractal-Hilfe;
- Fractal Forums;
- Wikipedia und MathWorld;
- Paul Bourke;
- Fractint-Hilfe;
- arXiv und Zeitschriften.

**Clean Room:** nur Handbücher, Foren, Paper und Formelnamen. Quellcode fremder Programme wurde nicht geöffnet, auch nicht der von Fractal Zoomer. Ergebnisse je Kandidat stehen in §5, Quellen in §9.

**Wortwahl:**
- „keine Fundstelle gefunden“ heißt: in diesen Quellen nicht gefunden. Das ist kein Beweis der Neuheit.
- „bekannt als …“ und „verwandt mit …“ nennen die Quelle.

## 2. Hypothesen und was daraus wurde

| # | Richtung (Familie) | Hypothese vorher | Ergebnis |
|---|---|---|---|
| H1 | **Produkt-Gedächtnis** `z_{n+1} = z_n·z_{n−1} + c` (FIB, FIB2) | Wachstum mit nicht ganzzahligem Exponenten φ = 1,618, aber ohne Zweigschnitt. Die kritische Menge {z = 0} der Abbildung (z, w) ↦ (zw + c, z) fällt auf **einen** Punkt (c, 0). Damit verhält sich die Familie wie eine Familie mit einem kritischen Punkt: Mandelbrot-artiger Reichtum in der Tiefe, aber neue globale Form. | **Bestätigt.** Die reine Form ist global ein „Kissen“ und in der Tiefe so reich wie Mandelbrot (Minibrots, Spiralen). Mit Celtic-Faltung des Produkts entstehen völlig neue Formen: Komet, Pfeil, Fisch, Käfer; in der Tiefe Federn, Flammen, Korallen. Der Startwert (z₀, w₀) ist ein echter Formparameter. Der Grad φ wurde gemessen (1,618), die Glättung funktioniert damit. |
| H2 | **Radiusabhängige Drehung** `z²·e^{iκ\|z\|²} + c`, Ikeda-Phase `κ/(1+\|z\|²)` (TWIST) | Eine Scherung in Polarkoordinaten (r, θ) ↦ (r², 2θ + κr²) dreht die Knospen zu Spiralen. Einziger kritischer Punkt bleibt 0 (det J = 4\|z\|²), deshalb bleiben Minibrots in Kernnähe erhalten. | **Bestätigt.** Galaxie- und Wirbelformen, gut ab κ ≈ 0,5 (Ikeda: κ ≈ 4–8). In der Tiefe gibt es zwei Zonen: Mandelbrot-artige Inseln und **turbulente Marmorierung**. Diese ist bei 10⁶ teils pixelinstabil (Staub). Die DE-Kantenbetonung taugt hier nicht: Die Phasenableitung wächst mit \|z\|³, die Kanten werden schwarz. |
| H3 | **Faltung + Drehung** `e^{iφ}·Falt(z)² + c` (ROT) | Die Faltung bricht die Drehsymmetrie. Bei holomorphen Formeln wäre die Drehung eine bloße Konjugation (Kontrolle). | **Teilweise.** Neue, asymmetrische Schiffs-Silhouetten. In der Tiefe meist Burning-Ship-artige Streifen, an manchen Stellen Minibrot-Inseln. Im KF-Hybrid-Designer ohnehin baubar, also **nicht neu**. |
| H4 | **Glatte Faltung** `x²/√(x²+ε²)` statt `\|x\|` (SOFT) | Oberhalb der Skala ε sieht es aus wie Burning Ship, darunter wie eine glatte nicht-konforme Abbildung. Das Zoomen müsste das Bild „umschalten“. | **Bestätigt, aber optisch schwach.** Die Übersicht ist ein weichgezeichnetes Burning Ship. In der Tiefe Streifen und Marmor, kaum Minibrots. |
| H5 | **Zahlensysteme im Wechsel** komplex / split-komplex / dual (ALG) | Split-Quadrieren zerfällt in Lichtkegel-Koordinaten in zwei reelle Abbildungen (u², v²) und ist allein trivial (Quadrat). Im Wechsel mit komplexem Quadrieren werden die beiden gekoppelt, das Ergebnis ist nicht trivial. | **Bestätigt.** Allein: Quadrat bzw. Streifen. Im Wechsel: stachelige Stern- und Schiffsformen (z. B. u² = −1/−4, ABB). In der Tiefe aber vorwiegend Streifen. |
| H6 | **Atlas der reellen quadratischen Abbildungen** `z² + β\|z\|² + γ·z̄² + c` und kubisch (QUAD, MIXC, BLEND) | Bis auf lineare Konjugation ist der Raum klein. Mandelbrot und Tricorn sind Punkte darin. Ist die Jacobi-Determinante definit, bleibt 0 der einzige kritische Punkt. | **Übersicht ja, Tiefe nein.** 140 Zufallspunkte: viele neue Übersichtsformen (Sterne, Kreuze, Insekten). In der Tiefe zerfallen fast alle in **Streifen**: Anisotrope Streckung entlang der instabilen Richtung ist die Regel für nicht-konforme Abbildungen. Deshalb wurde das Streifenmaß eingeführt (§1.3). |
| H7 | **Gemischt holomorph/antiholomorph** `z³ + k·z̄² + c` usw. (MIXC) | Der höchste Grad bestimmt die globale Form, niedrigere antiholomorphe Terme verändern die Kerndynamik. | **Übersicht interessant, Tiefe Streifen** (wie H6). |
| H8 | **Hybride, Schalter, Überblendung** bekannter Schritte (HYB, SWITCH, BLEND) | Bekannte Klasse; Vergleichsmaßstab. | **Wie erwartet.** Viele brauchbare Bilder. Zustandsschalter erzeugen sichtbare **Nähte** (Unstetigkeit an der Schaltkante). Keine Neuheit. |
| H9 | **Polstelle neben dem kritischen Punkt** `z² + c + ε/(z − p)` (POLE) | Die Pole stanzen Fluchtlöcher („Augen“) in die Mandelbrot-Struktur. Der Versatz bricht die Symmetrie. | **Bestätigt.** „Mandelbrot mit Augen“, in der Tiefe **Blasenschaum** aus Polvorbildern. Optisch neu. Mathematisch verwandt mit McMullen/Devaney. |
| H10 | **Magnet mit Potenz b** und Yang–Zeng U(m,n) (MAG) | Grad b in ∞ ergibt Mini-Multibrot-Kopien und Blütenmuster. | **Bestätigt.** Schöne Blüten- und Schaumtexturen. Mathematisch bekannt (Potts-Modell auf Rautengittern), in keinem Programm gefunden. |
| H11 | **Fluchtschritt + Newton-Schritt im Wechsel** (NHYB, Runde 3) | Der Newton-Schritt für zᵐ − 1 hat einen Pol bei 0. Das Vorbild des Pols unter z² + c erzeugt Fluchtlöcher (wie H9). Die Newton-Kontraktion großer z (Faktor (m−1)/m) senkt den effektiven Grad auf √2 bzw. 2^{1/3}. | **Bestätigt, stärkster Überraschungsfund.** Mandelbrot-artige Menge mit sechsblättrigen Blüten-Knospen (m = 4) bzw. Spitzenketten mit Linsen (m = 3, ABB). In jeder Zoomstufe reich und rauschfrei. Gemessener Grad: 1,412 und 1,256. |
| H12 | **Nova und Parameterebenen anderer Verfahren** (NOVA, NPAR, SEC) | Höhere Verfahren ändern die Beckenform. In Parameterebenen tauchen Minibrots auf. | **Bestätigt, aber bekannt.** Blüten- und Perlenketten (Tschebyschow, Halley). Halley-, Schröder- und Householder-Nova stehen schon im KF-Handbuch. |
| H13 | **Transzendente Formeln** (TRANS) | Unendlich viele kritische Punkte → Haare und Bouquets. Γ(z) ist unerforscht. | **Gemischt.** Kepler-Abbildung schön (aber äquivalent zur komplexen Standardfamilie). Γ(z) + c bandig und staubig. sin(z²) + c und e^{z²} + c überwiegend Rauschen. |
| H14 | **Weitere Gedächtnisformen**: z_{n−2}, Impuls, gleitendes Mittel, Ableitungs-Rückkopplung, Kopplung in ℂ² (MEM, EMA, DERIV, COUP) | Neue Dekorationen bei Mandelbrot-artiger Grundgestalt. | **Bestätigt, aber optisch nah am Mandelbrot.** Für die Galerie zu ähnlich. Ausnahme: z² + c − 0,5·z_{n−2} mit lilienartigen Tiefenformen. |
| H15 | **Nicht-autonom** (Drehung e^{iωn}, ±k im Wechsel), **verallgemeinerte Spider**, **Tippetts-Prinzip** (NAUTO, SPID, TIPP) | Zeitabhängigkeit bzw. sequentielle Aktualisierung erzeugen neue Mengen. | **Schwach.** Nicht-autonome Formeln verwischen zu Staub. Spider-Varianten mit α ≠ ½ sind leer oder Streifen. Tippetts-Varianten sind gestreckte Streifen mit Staub. |
| H16 | **Lyapunov anderer Abbildungen, Collatz-Verallgemeinerungen** (LYAP, COLL) | Neue Schwalben und Membranen; Collatz mit Parameter a. | **Teilweise.** Die Ricker-Abbildung ergibt feine Linienmembranen. Die Collatz-Parameterebene in a zeigt Perlschnüre mit Minibrot-artigen Schuppen. Beides ist nur flach (f64) zoombar. |
| H17 | **Andere 2D-Zahlensysteme allein** (dual, split, „i² = p“) | Isomorph zu komplex, dual oder split. Dual und split sind trivial. | **Bestätigt (Fehlschlag mit Ansage):** dual = Streifen, split = Quadrat. Fishback (2005) zeigt allgemein: Jedes 2D-Zahlsystem ist zu einem der drei konjugiert. |

## 3. Familien und Zahlen

**Zahlen:** Runde 2, mit Streifenmaß. S = Punktzahl 0–100, „≥ 50“ = Anzahl der Kandidaten, die in die Sichtprüfung gingen. Die Sichtnote ist die beste Einzelnote der Familie, die eigene Bewertung (1–10).

| Familie | Idee | n | Mittel S | Max S | ≥ 50 | beste Sichtnote | Urteil |
|---|---|---|---|---|---|---|---|
| REF | Referenzen (Mandelbrot, BS, Tricorn, Celtic, Phoenix, Magnet I, Newton, Nova, Multibrot 3) | 9 | 62,5 | 79,6 | 7 | – | Eichung |
| FIB | Produkt-Gedächtnis: z·w, z²·w, z·w·v, mit Konjugation und Faltung, 2 Startwerte | 32 | 47,3 | 74,4 | 18 | **9** | sehr stark |
| FIB2 | FIB mit 5 Faltungen × 6 Startwerten, Überblendung z²↔z·w | 38 | 41,9 | 78,6 | 17 | **9** | sehr stark |
| TWIST | radiusabhängige Drehung (κ\|z\|², Ikeda, \|z\|, Re z), auch für BS, z³, Tricorn | 35 | 58,4 | 69,5 | 26 | 8 | stark (Übersicht) |
| TWIST2 | Verfeinerung κ, Log-Spirale, Twist+Faltung | 23 | 43,5 | 69,0 | 11 | 8 | wie TWIST |
| NHYB | Fluchtschritt + Newton-Schritt im Wechsel | 8 | 67,7 | 78,3 | 8 | **9** | sehr stark |
| POLE | Polstelle neben dem kritischen Punkt | 20 | 64,7 | 75,7 | 20 | 8 | stark |
| MAG | Magnet hoch 3/4, Yang–Zeng U(m,n), Magnet mit conj/Faltung | 8 | 69,9 | 75,7 | 8 | 8 | stark, aber Mathematik bekannt |
| ROT | Faltung + Drehung, 7 Faltungen × 12 Winkel | 84 | 47,0 | 75,2 | 27 | 6 | in KF baubar |
| ALG | komplex/dual/split im Wechsel | 37 | 55,0 | 73,9 | 30 | 6 | Übersicht neu, Tiefe Streifen |
| QUAD | Atlas: z² + β\|z\|² + γz̄², kubisch mit 3 Koeffizienten | 140 | 46,3 | 72,7 | 46 | 5 | Tiefe Streifen |
| MIXC | z^a + k·z̄^b gemischt | 23 | 49,5 | 67,5 | 9 | 5 | Tiefe Streifen |
| SOFT | glatte Faltung | 27 | 49,8 | 67,8 | 8 | 5 | schwach |
| BLEND | (1−t)·A + t·B | 26 | 46,6 | 70,1 | 11 | 5 | Zwischenformen |
| HYB | periodische Hybride bekannter Schritte | 50 | 53,6 | 74,0 | 31 | 6 | bekannte Klasse |
| SWITCH | Zustandsschalter zwischen bekannten Schritten | 40 | 54,1 | 76,1 | 25 | 4 | Nähte |
| MEM | Gedächtnis: conj(w), c·w, Impuls, z_{n−2}, Tricorn+w | 24 | 56,5 | 76,2 | 16 | 7 | nah am Mandelbrot |
| EMA | gleitendes Mittel als Gedächtnis | 6 | 69,6 | 77,3 | 6 | 6 | nah am Mandelbrot |
| DERIV | Ableitung dz/dc rückgekoppelt | 12 | 60,8 | 71,7 | 10 | 6 | nah am Mandelbrot |
| COUP | gekoppelte Mandelbrote in ℂ² | 12 | 59,0 | 76,4 | 9 | 6 | nah am Mandelbrot |
| SPID | Spider mit freiem α, β | 12 | 31,0 | 75,7 | 4 | 4 | meist leer/Streifen |
| NAUTO | nicht-autonom (e^{iωn}, ±k) | 10 | 53,7 | 61,9 | 9 | 4 | Staub |
| TIPP | Tippetts-Prinzip für BS, Celtic, z³ … | 10 | 46,5 | 59,4 | 4 | 4 | Streifen + Staub |
| NOVA | Nova für Newton/Halley/Tschebyschow/Householder × 6 Funktionen × 2 R | 48 | 32,6 | 73,0 | 16 | 7 | teils KF-bekannt |
| NPAR | Parameterebenen (Start im Wendepunkt) × 4 Verfahren × 6 Polynome | 24 | 49,2 | 77,1 | 13 | 7 | bekannte Klasse, schön |
| SEC | Sekante, Steffensen (Pixel = z₀) | 8 | 62,6 | 75,4 | 6 | 6 | bekannte Verfahren |
| TRANS | z·e^z, Kepler, Γ, sinc, e^{−z²}, z^z, … | 16 | 51,8 | 67,7 | 11 | 7 | Kepler schön, Rest schwach |
| LYAP | Lyapunov: Sinus, kubisch, Gauß, Kreis, Ricker × 3 Folgen | 16 | 55,7 | 66,7 | 13 | 6 | nur flach |
| COLL | Collatz a ≠ 3, a-Parameterebene, mod-3-Abbildung | 6 | 47,9 | 67,1 | 4 | 6 | nur flach |
| MISC | Polarbrot-Kontrollen, Phoenix-p-Ebene, Nova-R-Ebene, rationale ohne Fluchtgebiet | 9 | 35,4 | 76,1 | 4 | 6 | Phoenix-p-Ebene brauchbar |
| KLEIN | Kaliset, Hurwitz-Kettenbruch + c, Gitter-Faltung | 3 | 0 | 0 | 0 | 1 | leer (kein Fluchtgebiet) |
| EVO-* | 144 Mutanten der 24 besten neuen Kandidaten | 144 | 41–69 | 79,4 | 103 | 7 | nichts grundsätzlich Neues (§7) |

**Statistik über alle 960 Kandidaten der Runde 2:**
- 913 mit allen drei Tiefen;
- 19 mit Abbruch der Zoomkette (keine Struktur mehr gefunden);
- 20 „flach“ (Randdichte < 0,2 %);
- 8 „leer“ (keine Struktur im Startbild).

## 4. Rangliste

**Sichtnote (1–10):** eigene Bewertung der 480p-Bilder nach Schönheit, Vielfalt der Strukturen, Neuheit der Formen und Zoompotenzial. Zum Vergleich: Mandelbrot 9, Burning Ship 8, Tricorn 6, Celtic 6, Newton z³ − 1 7, Magnet I 8.

**S** ist die automatische Punktzahl (Runde 2), q₀ … q₃ sind die Bildgüten von Übersicht, 10, 10³ und 10⁶.

| Rang | Kandidat (ID) | Kurzbeschreibung | S (q₀/q₁/q₂/q₃) | Sicht | Neuheit | Tiefzoom |
|---|---|---|---|---|---|---|
| 1 | **Fibonacci-Celtic** (FIB2-002, -003, -006, FIB2-001) | `\|Re(z_n·z_{n−1})\| + i·Im(z_n·z_{n−1}) + c`. Der Startwert formt Komet, Pfeil, Fisch oder Käfer; in der Tiefe Federn, Flammen, Korallen. | 75,6 (0,75/0,79/0,76/0,73) für Start ½ | **9** | keine Fundstelle gefunden | ja: Polynom + diffabs, 2 Register; Aufwand mittel–hoch |
| 2 | **Newton-Hybrid** (NHYB-004, -007) | `z² + c` im Wechsel mit dem Newton-Schritt für z⁴ − 1 (AB) bzw. z³ − 1 (ABB). Mandelbrot mit Blütenknospen, Linsenketten. | 78,1 (0,75/0,79/0,84/0,78) | **9** | keine direkte Fundstelle; verwandt mit Nova und Iterationsschema-Fraktalen | ja: rational, Delta-Algebra + Pol-Behandlung; Aufwand mittel |
| 3 | **Fibonacci-Mandelbrot** (FIB-001; Variante z²·w: FIB-004) | `z_{n+1} = z_n·z_{n−1} + c`, Wachstum mit dem Goldenen Schnitt. Kissenform; in der Tiefe so reich wie Mandelbrot. | 60,9 / 65,1 | **8** | keine Fundstelle als Fraktal (Gradtheorie bekannt) | **sehr gut:** Polynom, ein kritischer Wert, BLA 2×2; Aufwand mittel |
| 4 | **Pol-Mandelbrot „Augen“** (POLE-009) | `z² + c + ε/(z − p)` mit Pol neben dem kritischen Punkt. Mandelbrot mit Augen, in der Tiefe Blasenschaum. | 72,0 (0,72/0,79/0,59/0,78) | **8** | verwandt (McMullen/Devaney, Devaney–Marotta); c-Ebene mit versetztem Pol nicht gefunden | ja: rational, 3 kritische Punkte; Aufwand mittel |
| 5 | **Twist-Mandelbrot / Ikeda-Mandelbrot** (TWIST2-001, TWIST-016) | `z²·e^{iκ\|z\|²} + c` bzw. `z²·e^{iκ/(1+\|z\|²)} + c`. Galaxie-Spiralen, Marmor. | 69,0 / 42,9 (Tiefe teils Staub) | **8** (Übersicht), 6 (Tiefe) | keine Fundstelle gefunden (Ikeda-Phase aus der Optik) | bedingt: glatt nicht-konform, ein kritischer Punkt, BLA 2×2 reell; Aufwand mittel |
| 6 | **Magnet-Potenz** (MAG-002, MAG-001) | `((z² + c − 1)/(2z + c − 2))^b`, b = 3, 4, sowie Yang–Zeng U(m,n). Blüten und Schaum. | 71,8 (0,74/0,82/0,63/0,65) | **7,5** | Mathematik bekannt (Yang–Zeng 2013, Qiao); in keinem Programm gefunden | ja, wie Magnet I (P2-Klasse K5); Aufwand mittel |
| 7 | **z_{n−2}-Gedächtnis** (MEM-020) | `z² + c − ½·z_{n−2}`. Lilien und Spiralen in der Tiefe. | 74,1 (0,75/0,86/0,65/0,70) | **7,5** | bekannt als Spezialfall von „DMJ Simurgh“ (Ultra Fractal, q·z_{n−2}) | ja (Phoenix-artig, Nachreferenzen); Aufwand mittel |
| 8 | **Phoenix-p-Ebene** (MISC-004) | Phoenix mit Pixel = Gedächtniskoeffizient p, c = −0,5 fest. Elegante Spiralen. | 76,1 (0,71/0,89/0,78/0,72) | **7** | Formel bekannt (Ushiki), diese Schnittebene nicht gefunden | wie Phoenix (P2 K6); Aufwand gering, wenn Phoenix tief kommt |
| 9 | **Gedrehte Faltung** (ROT-039: Perpendicular, 45°) | `e^{iφ}·Falt(z)² + c`. Neue Silhouetten, Minibrot-Gitter in der Tiefe. | 67,4 | **6,5** | in KF baubar (Hybrid-Operator mit komplexem Faktor) | **sehr leicht:** BS-Delta mal e^{iφ}; Aufwand gering |
| 10 | **Collatz-a-Ebene** (COLL-004) | Collatz-Interpolation mit Faktor a = Pixel, z₀ = 1. Perlschnüre mit Schuppen. | 67,1 | **6,5** | keine Fundstelle (nur feste a, Letherman–Schleicher–Wood) | nur flach (transzendent, transient-chaotisch) |
| 11 | **Komplex/elliptisch im Wechsel** (ALG-034) | Quadrat mit u² = −1, dann zweimal u² = −4 (ABB). Stachelstern. | 72,4 (Tiefe Streifen) | **6** | Wechsel nicht gefunden (Einzelsysteme bekannt) | Polynom ja, Bild in der Tiefe aber Streifen |
| 12 | **Tschebyschow-Parameterebene** (NPAR-003) | Tschebyschow-Verfahren für z³ + (c−1)z − c, Start im Wendepunkt. Blütenketten. | 77,1 | **6,5** | bekannte Klasse (Curry–Garnett–Sullivan; Chebyshev-Halley-Familien) | wie Nova; Aufwand mittel |
| 13 | **Ricker-Lyapunov** (LYAP-015) | Markus-Lyapunov mit der Ricker-Abbildung, Folge AABAB. Feine Linienmembranen. | 66,7 | **6** | keine Fundstelle gefunden | nur flach |
| 14 | **Ableitungs-Rückkopplung** (DERIV-004) | `z² + c + 0,2·(dz/dc)`. Mandelbrot mit Kleeblatt-Kern. | 71,7 | **5,5** | keine Fundstelle gefunden | Polynom in ℂ², keine feste Rebasing-Stelle; Aufwand hoch |
| 15 | **Gleitendes Gedächtnis** (EMA-004) | `z² + c + ½·m`, `m' = 0,8m + 0,2z`. Mandelbrot mit verdrehten Ranken. | 77,3 | **5,5** | keine Fundstelle (Phoenix-Verwandte) | wie DERIV; Aufwand hoch |

**Was die Zahl S übersieht:**
- Rang 1 und 3 haben eine niedrigere Punktzahl als manche Mandelbrot-Verwandte (EMA, MEM). Grund: Ihre Übersicht ist ein großflächiger, glatter Körper.
- Ihr Wert liegt in der **Neuheit der Form** und im Tiefenreichtum, und beides misst die Zahl schlecht.
- Umgekehrt stehen bei EMA-004 und DERIV-004 hohe Punktzahlen, die Bilder sind aber zu nah am Mandelbrot für eine eigene Formel.

## 5. Steckbriefe

### Allgemeine Angaben

- **Schreibweise:**
  - `z = x + iy`, `c = a + ib`;
  - `w = z_{n−1}` (Gedächtnis);
  - `absre(u) = |Re u| + i·Im u`.
- **Ansichten:**
  - Zoom Z ⇔ Bildhöhe 4/Z (wie im Programm), angegeben als Mitte und Höhe h.
  - Iterationen im Labor: Übersicht 600, bei 10⁶ etwa 2.800.
- **Bilder:** 854×480 mit 2×2-Supersampling in [`galerie/`](galerie/). Die Metriken stammen aus Runde 2 (240×136).

### 5.1 Fibonacci-Celtic (Rang 1, FIB2-002/-003/-006/-001)

- **Formel:**
  - `z_{n+1} = |Re(z_n·z_{n−1})| + i·Im(z_n·z_{n−1}) + c`;
  - als Zustandsabbildung `(z, w) ↦ (absre(z·w) + c, z)`.
- **Rollen:** c = Pixel. Startpaar `(z₀, w₀) = (s, s)` mit Formparameter s:
  - s = 1: Komet;
  - s = ½: Pfeil;
  - s = 0: Käfer;
  - `(z₀, w₀) = (1, 0)`: Fisch.
- **Abbruch:** `|z| > R` (Labor R = 10⁴; im Programm reicht R = 1000).
- **Glättung:** Grad **d = φ = 1,6180** (gemessen 1,618). Das Wachstum ist `ln|z_{n+1}| ≈ ln|z_n| + ln|z_{n−1}|`.
- **Parameter:**
  - s reell in [−1, 1,5] (komplexe s brechen die Spiegelsymmetrie);
  - sinnvolle Iterationen 500–3.000.
- **Standardansicht** (s = 1): Mitte (−2,13; 0), h = 2,71, zoom_log2 ≈ 0,56. Für s = ½: Mitte (−1,62; 0), h = 2,48.
- **Julia-Variante:** `c = k` fest, `z₀ = w₀ = p` (beide Register = Pixel, sonst geht das Pixel im ersten Schritt verloren). Bild: [Pfeil-Julia](galerie/01-fibonacci-celtic-julia.png) mit c = −1,58391 + 0,14583i (s = ½).
- **Bilder:**
  - [Komet, Übersicht](galerie/01-fibonacci-celtic-komet.png), [Federn bei 10³](galerie/01-fibonacci-celtic-komet-1e3.png), [bei 10⁶](galerie/01-fibonacci-celtic-komet-1e6.png);
  - [Pfeil](galerie/01-fibonacci-celtic-pfeil.png), [Pfeil bei 10⁶](galerie/01-fibonacci-celtic-pfeil-1e6.png);
  - [Fisch](galerie/01-fibonacci-celtic-fisch.png), [Fisch bei 10³](galerie/01-fibonacci-celtic-fisch-1e3.png);
  - [Käfer](galerie/01-fibonacci-celtic-kaefer.png).
- **Metriken (Pfeil, FIB2-003):** S 75,6; q 0,75/0,79/0,76/0,73; Randdichte 0,095; Box-Dimension 1,49; Entropie 0,56; Sprenkel 0,3 %; Streifigkeit 0,50 (Übersicht) und 0,40 (10⁶); stab 1,0.
  - Komet (FIB2-002): S 56,9. Seine automatische Zoomkette lief in Runde 2 in glatte Zonen; die Federn bei 10³ stammen aus der Kette der Runde 1.
- **Sichtnote 9:**
  - Ganz neue Silhouetten: ein brennender Komet mit Schweif, ein Pfeil mit Flammenspur, ein Fisch mit Flossen.
  - In der Tiefe organische Federn (Paisley), Flammenzungen und Korallen.
  - Kein Mandelbrot-Lookalike, keine Streifenwüste.
  - Ein einziger Formparameter (s) erzeugt eine ganze Familie.
- **Neuheit:** keine Fundstelle gefunden.
  - Rekurrenzen mit Produkt `z_n·z_{n−1}` erscheinen weder im KF-Handbuch noch in den Ultra-Fractal-Hilfen, Fractal-Forums-Treffern, Bourke oder Fractint.
  - Bekannt ist nur die Gradtheorie: Die Monomabbildung (x, y) ↦ (y, xy) hat den dynamischen Grad φ (Silverman; Hasselblatt–Propp).
  - Formelsprachen (UF `zold`, ChaosPro `oldz`) könnten die Formel ausdrücken, aber eine veröffentlichte Formel dazu fanden wir nicht.
- **Tiefzoom:** ja, Aufwand mittel bis hoch. Details in §6.2.

### 5.2 Newton-Hybrid (Rang 2, NHYB-004, NHYB-007)

- **Formel:** Fahrplan aus zwei Schritten.
  - Schritt A: `z ← z² + c`.
  - Schritt B: `z ← z − (z^m − 1)/(m·z^{m−1}) = ((m−1)·z^m + 1)/(m·z^{m−1})`.
  - NHYB-004: m = 4, Folge **AB**. NHYB-007: m = 3, Folge **ABB**.
- **Rollen:** c = Pixel, z₀ = 0.
- **Abbruch:** `|z| > R`.
  - Der Newton-Schritt verkleinert große z um den Faktor (m−1)/m. Darum ist der effektive Grad je Schritt `d = 2^{1/2}` (AB) bzw. `2^{1/3}` (ABB); gemessen 1,412 bzw. 1,256.
  - Für die Glättung zählt der Grad je Schritt oder je Fahrplan-Periode (d = 2, Glättung nach dem letzten A-Schritt).
- **Löcher:** B hat bei z = 0 einen Pol. Pixel, deren A-Schritt in die Nähe von 0 führt, fliehen sofort. Das sind die runden „Linsen“ und Knospen.
- **Parameter:**
  - m ∈ {3, 4, 5};
  - Fahrplan AB, AAB, ABB;
  - optional ein Faktor R am Newton-Schritt (Relaxation; im Labor nicht systematisch untersucht).
- **Standardansicht:**
  - NHYB-004: Mitte (−1,27; 0), h = 4,30.
  - NHYB-007: Mitte (−3,70; 0), h = 12,3; die Hauptstruktur liegt bei Re c ≈ −4.
- **Julia-Variante:** c = k, z₀ = p. Bild: [Julia](galerie/02-newton-hybrid-julia.png) mit c = −2,28100 + 0,03045i (Blütenreihe).
- **Bilder:**
  - [m = 4, Übersicht](galerie/02-newton-hybrid-m4.png), [bei 10⁶](galerie/02-newton-hybrid-m4-1e6.png);
  - [m = 3 ABB](galerie/02-newton-hybrid-m3.png), [bei 10⁶](galerie/02-newton-hybrid-m3-1e6.png).
- **Metriken:**
  - NHYB-004: S 78,1; q 0,75/0,79/0,84/0,78; Randdichte 0,143; Dimension 1,64; Streifigkeit 0,15/0,17; Sprenkel 0,3 %.
  - NHYB-007: S 78,4; q 0,76/0,79/0,82/0,79.
  - Beide gehören zu den besten Punktzahlen überhaupt und liegen gleichauf mit Nova (79,6).
- **Sichtnote 9:**
  - Bei m = 4 ein Mandelbrot-artiger Körper, besetzt mit sechsblättrigen Blüten-Knospen. Bei m = 3 Spitzenketten aus Linsen.
  - In jeder Tiefe neu und sauber, ohne Rauschen und ohne Streifen, weil holomorph.
  - Es ist ein neuer Look und kein Lookalike.
- **Neuheit:** keine direkte Fundstelle gefunden.
  - Verwandt: Nova (Derbyshire; z − R·N(z) + c in **einem** Schritt), das „Newton-Mandelbrot set“ (arXiv:2502.14872; Newton für z^p − z + c) und Fraktale aus Iterationsschemata (Picard–Thakur, Das–Debata).
  - Der KF-Hybrid-Designer kennt keine Division. Allgemeine Formelsprachen (UF, ChaosPro) könnten es ausdrücken.
- **Tiefzoom:** ja, rational. §6.3.

### 5.3 Fibonacci-Mandelbrot (Rang 3, FIB-001; Variante FIB-004)

- **Formel:** `z_{n+1} = z_n·z_{n−1} + c`, also `(z, w) ↦ (z·w + c, z)`.
- **Variante:** `z_{n+1} = z_n²·z_{n−1} + c` mit Grad 1 + √2 = 2,414.
- **Rollen:**
  - c = Pixel, `z₀ = w₀ = 0` (kritischer Start, siehe §6.2).
  - Variante: `z₀ = w₀ = 1`. Bei 0 gibt es keine Struktur, weil z²·w bei 0 doppelt kritisch ist.
- **Abbruch:** `|z| > R`. Glättung **d = φ** bzw. 1 + √2.
- **Standardansicht:**
  - FIB-001: Mitte (−0,35; 0), h = 2,54.
  - FIB-004: Mitte (−1,30; 0), h = 1,72.
- **Julia-Variante:** `z₀ = w₀ = p`. Bild: [Julia](galerie/03-fibonacci-mandelbrot-julia.png) mit c = 0,27862 − 0,65962i (dendritisch).
- **Bilder:**
  - [Übersicht](galerie/03-fibonacci-mandelbrot.png), [bei 10³](galerie/03-fibonacci-mandelbrot-1e3.png), [bei 10⁶](galerie/03-fibonacci-mandelbrot-1e6.png);
  - [z²·w Übersicht](galerie/03-fibonacci-z2w.png), [z²·w bei 10³](galerie/03-fibonacci-z2w-1e3.png).
- **Metriken (FIB-001):** S 60,9; q 0,59/0,84/0,65/0,38; Dimension 1,35; Streifigkeit 0,37/0,40.
  - Die niedrige q₃ kommt von körnigen Filamenten bei 240 px. In 480p mit Supersampling ist das Bild sauber.
- **Sichtnote 8:**
  - Die Übersicht ist ein eher schlichtes „Kissen“ mit gekerbtem Rand. Bei z²·w sind es zwei Lappen.
  - In der Tiefe dagegen Mandelbrot-Reichtum: Minibrots, Spiralen, Seepferdchen-Täler, Dendriten. Dazu eigene Rhythmen, weil der Grad φ nicht ganzzahlig ist.
  - Mathematisch die eleganteste Neuheit des Labors.
- **Neuheit:** keine Fundstelle als Fraktal; Gradtheorie bekannt (siehe 5.1).
- **Tiefzoom:** **am besten geeignet** von allen neuen Formeln (§6.2): Polynom, die kritische Linie fällt auf einen Punkt, Rebasing wie Zhuoran.

### 5.4 Pol-Mandelbrot „Augen“ (Rang 4, POLE-009)

- **Formel:** `z' = z² + c + ε/(z − p)`; Labor: ε = 0,15, p = 0,5.
- **Rollen:**
  - c = Pixel.
  - `z₀ = q` = kritischer Punkt, reelle Lösung von `2z(z − p)² = ε`. Für ε = 0,15, p = 0,5: z³ − z² + 0,25z − 0,075 = 0, also q ≈ 0,805200.
  - Die drei kritischen Punkte hängen nicht von c ab. Für die Parameterebene zählt der gewählte; die anderen Orbits erzeugen Nebenstrukturen.
- **Abbruch:** `|z| > R`, d = 2. Pixel in Polnähe fliehen in einem Schritt, das sind die „Augen“.
- **Parameter:** ε ∈ [0,01; 0,3], p ∈ ℂ mit |p| ∈ [0,3; 1].
  - Kleine ε: Mandelbrot mit Pupillen.
  - Große ε: Blasenschaum dominiert.
- **Standardansicht:** Mitte (−1,67; 0), h = 1,95.
- **Julia-Variante:** z₀ = p. Bild: [Julia](galerie/04-pol-mandelbrot-julia.png) mit c = −0,45968 − 0,02874i.
- **Bilder:** [Übersicht](galerie/04-pol-mandelbrot.png), [bei 10](galerie/04-pol-mandelbrot-1e1.png), [bei 10⁶](galerie/04-pol-mandelbrot-1e6.png).
- **Metriken:** S 72,0; q 0,72/0,79/0,59/0,78; Dimension 1,57; Sprenkel 0,2 %.
- **Sichtnote 8:**
  - Mandelbrot-Grundform mit leuchtenden runden Augen (Polvorbilder).
  - In der Tiefe Blasen- und Schaumgeflecht aus verschachtelten Kreisen.
  - Optisch eindeutig neu, aber Mandelbrot-Gene sichtbar.
- **Neuheit:**
  - Verwandt mit singulären Störungen `z^n + λ/z^d` (McMullen, Devaney u. a.).
  - Devaney–Marotta untersuchten die McMullen-Domäne bei Pol ≠ 0, Garijo–Marotta–Russell z² − 1 mit Polen bei 0 und −1.
  - Eine c-Ebene von z² + c + ε/(z − p) mit festem, versetztem Pol fanden wir nicht.
- **Tiefzoom:** §6.4.

### 5.5 Twist-Mandelbrot und Ikeda-Mandelbrot (Rang 5, TWIST2-001, TWIST-016)

- **Formel:**
  - Twist: `z' = z²·e^{iκ|z|²} + c`, κ = 0,5–1,25 (Galerie κ = 0,6).
  - Ikeda: `z' = z²·e^{iκ/(1+|z|²)} + c`, κ = 4–16 (Galerie κ = 8).
- **Rollen:** c = Pixel, z₀ = 0.
- **Abbruch:** `|z| > R`. Die Drehung ändert |z| nicht, darum gilt d = 2 exakt.
- **Standardansicht:**
  - Twist κ = 0,6: Mitte (0,093; 0,486), h = 3,0.
  - Ikeda κ = 8: Mitte (0,278; 0,324), h = 3,4.
- **Julia-Variante:** z₀ = p. Im Labor mit c = 0,31933 + 0,52353i gerendert: weich und wolkig, nicht in der Galerie.
- **Färbung:** **keine** DE-Kantenbetonung (siehe §7.11).
- **Bilder:** [Twist κ = 0,6](galerie/05-twist-mandelbrot.png), [bei 10³](galerie/05-twist-mandelbrot-1e3.png), [bei 10⁶](galerie/05-twist-mandelbrot-1e6.png), [Twist κ = 0,5 bei 10³](galerie/05-twist-k05-1e3.png), [Ikeda κ = 8](galerie/05-ikeda-mandelbrot.png).
  - Die Ikeda-Tiefe bei 10³ ergab an der automatisch gewählten Stelle nur Streifen.
- **Metriken:**
  - Twist κ = 0,6: S 69,0; q 0,67/0,81/0,70/0,61.
  - Ikeda κ = 8: S 42,9, weil die Kette in Runde 2 in Turbulenz geriet. In Runde 1 lag sie bei 70,6.
- **Sichtnote:**
  - **8 für die Übersicht:** eine Spiralgalaxie mit eingewickeltem Mandelbrot-Kern, ungewöhnlich und sehr ästhetisch.
  - **6 für die Tiefe:** Mandelbrot-Inseln wechseln mit marmorierter Turbulenz. Diese ist bei 10⁶ teils pixelinstabil.
- **Neuheit:** keine Fundstelle gefunden. Der Phasenterm κ/(1+|z|²) stammt aus der Ikeda-Abbildung (Optik, linear in z, Attraktor). Eine Kombination mit z² + c als Fluchtzeit-Parameterebene fanden wir nicht.
- **Tiefzoom:** §6.5.

### 5.6 Magnet-Potenz (Rang 6, MAG-002, MAG-001)

- **Formel:** `z' = ((z² + c − 1)/(2z + c − 2))^b` mit b = 3 oder 4.
  - Das ist Yang–Zengs `U_{2,b}`.
  - Allgemeiner: `U_{m,n}(z) = ([(z + c − 1)^m + (c − 1)(z − 1)^m]/[(z + c − 1)^m − (z − 1)^m])^n` (MAG-006 = U(4,2)).
- **Rollen:** c = Pixel, z₀ = 0.
- **Ausgänge:**
  - Flucht bei `|z| > 100`, Grad b;
  - Konvergenz gegen den Fixpunkt 1 (wie Magnet I).
- **Standardansicht:**
  - b = 4: Mitte (2,06; 0), h = 10,1.
  - b = 3: Mitte (1,71; 0), h = 7,6.
- **Julia-Variante:** wie Magnet.
- **Bilder:** [b = 4](galerie/06-magnet-potenz-4.png), [b = 4 bei 10⁶](galerie/06-magnet-potenz-4-1e6.png).
- **Metriken (b = 4):** S 71,8; q 0,74/0,82/0,63/0,65; Dimension 1,57.
- **Sichtnote 7,5:**
  - Übersicht wie ein Magnet I mit gröberer Krone.
  - In der Tiefe Blütenrosetten und Schaum mit b-zähligen Knoten. Hübsch, aber dem Magnet I verwandt.
- **Neuheit:** **Mathematik bekannt.**
  - Potts-Modell auf Rautengittern mit Verzweigung b: Yang–Zeng arXiv:1312.1617; Qiao, Mem. AMS 2015; Bleher–Lyubich.
  - Ultra Fractal und POV-Ray kennen nur Magnet 1/2. Als Programmformel nicht gefunden.
- **Tiefzoom:** wie Magnet I, P2-Klasse K5 (rationale Parameterebene, kritische Punkte z = 0 und z = 1 − c). Aufwand mittel; P4 baut das für Magnet ohnehin.

### 5.7 Weitere Finalisten (kurz)

**z_{n−2}-Gedächtnis (Rang 7, MEM-020)**
- Formel `z' = z² + c − ½·z_{n−2}`, `z₀ = z₋₁ = z₋₂ = 0`, d = 2.
- In der Tiefe violette Lilien und Spiralfächer ([bei 10⁶](galerie/07-zn2-gedaechtnis-1e6.png)). Sichtnote 7,5.
- **Bekannt** als Spezialfall von „DMJ Simurgh“ in der Ultra-Fractal-Formelsammlung (`z^a + c·z^d + p·z_{n−1} + q·z_{n−2}`).
- Tiefzoom wie Phoenix, mit drei Registern (P2 K6, Nachreferenzen).

**Phoenix-p-Ebene (Rang 8, MISC-004)**
- `z' = z² + k + p·z_{n−1}` mit **Pixel = p**, k = −0,5 fest, `z₀ = w₀ = 0`.
- Spiralen wie gedrechselt ([bei 10⁶](galerie/08-phoenix-p-ebene-1e6.png)). Sichtnote 7.
- Formel bekannt (Ushiki 1988), diese Schnittebene nicht gefunden.
- Einbau: nur ein Schalter „Pixel ist p“ an der vorhandenen Phoenix-Formel.

**Gedrehte Faltung (Rang 9, ROT-039)**
- `z' = e^{iφ}·Falt(z)² + c`. Galerie: Perpendicular-Faltung `conj(absre(z)²)`, φ = 45°.
- Neue schiefe Silhouetten, in der Tiefe Minibrot-Gitter an einem Bogen ([Übersicht](galerie/09-gedrehte-faltung.png), [bei 10³](galerie/09-gedrehte-faltung-1e3.png)). Sichtnote 6,5.
- Im KF-Hybrid-Designer baubar (komplexer Faktor am Operator).
- Für uns sehr billig: Delta wie Burning Ship, danach mal e^{iφ}.
- Als Regler „Drehwinkel“ an allen 11 Betragsformeln denkbar.

**Collatz-a-Ebene (Rang 10, COLL-004)**
- `z' = [z(1 + cos πz) + (a·z + 1)(1 − cos πz)]/4` mit **a = Pixel**, z₀ = 1, Flucht bei |Im z| > 20.
- Perlschnüre und Schuppen-Blüten ([Übersicht](galerie/10-collatz-a-ebene.png), [bei 10⁶](galerie/10-collatz-a-ebene-1e6.png)). Sichtnote 6,5.
- Keine Fundstelle (bekannt ist nur a = 3).
- Nur flach zoombar: transzendent und transient-chaotisch wie Collatz (P2 K7).

**Komplex/elliptisch im Wechsel (Rang 11, ALG-034)**
- `A: z' = (x² − y², 2xy) + c`, `B: z' = (x² − 4y², 2xy) + c`, Folge ABB.
- Stachelstern in der Übersicht ([Bild](galerie/11-alg-stern.png)), in der Tiefe Streifen. Sichtnote 6.
- Polynom, Delta trivial. Lohnt aber nur als flaches Bild.

**Tschebyschow-Parameterebene (Rang 12, NPAR-003)**
- Tschebyschow-Verfahren `z' = z − (f/f′)·(1 + f·f″/(2f′²))` für `f = z³ + (c−1)z − c`, z₀ = 0.
- Blütenketten mit fünf- und siebenzähligen Sternen. Sichtnote 6,5.
- Bekannte Klasse (Parameterebenen von Nullstellenverfahren).

**Ricker-Lyapunov (Rang 13, LYAP-015)**
- `x' = x·e^{r(1−x)}` mit r = A/B nach der Folge AABAB, A, B ∈ [2, 4].
- Feine Membranlinien auf Schwarz ([Bild](galerie/13-ricker-lyapunov.png)). Sichtnote 6. Keine Fundstelle, nur flach.

**Ableitungs-Rückkopplung (DERIV-004) und gleitendes Gedächtnis (EMA-004), Rang 14 und 15**
- Mathematisch neu (keine Fundstelle), Polynome in ℂ².
- Optisch nah am Mandelbrot. Sichtnote 5,5.
- Nicht zum Einbau empfohlen.

## 6. Spezifikation (Entwurf im Stil von `formeln.md`)

### 6.1 Tabelle für den Standard-Weg

Erweiterung von formeln.md §3; Schreibweise wie dort. Bezeichner sind Vorschläge für neue `FormulaId`.

| Formel (Vorschlag `FormulaId`) | Iteration | Start, Parameter | Ausgänge |
|---|---|---|---|
| Fibonacci-Mandelbrot (`FibonacciBrot`) | `z_{n+1} = z_n·z_{n−1} + c` | `z₀ = z₋₁ = s`, `s = params[0] + i·params[1]`, Standard 0. Julia: `z₀ = z₋₁ = p`, `c = k` | Escape, **Grad φ = (1+√5)/2**, R = 1000 |
| Fibonacci-Celtic (`FibonacciCeltic`) | `P = z_n·z_{n−1}`; `x' = \|Re P\| + a`, `y' = Im P + b` | `z₀ = z₋₁ = s`, Standard s = 1 („Komet“), Regler s ∈ [−1; 1,5]. Julia: `z₀ = z₋₁ = p` | Escape, Grad φ |
| (optional) Fibonacci-Potenz | `z_{n+1} = z_n²·z_{n−1} + c` | `z₀ = z₋₁ = 1` | Escape, Grad 1 + √2 |
| Newton-Hybrid (`NewtonHybrid`) | Schritt A `z ← z² + c`; Schritt B `z ← ((m−1)·z^m + 1)/(m·z^{m−1})`; Fahrplan AB (m = 4) bzw. ABB (m = 3); n zählt Einzelschritte | `z₀ = 0`, `m = params[0]` ∈ {3, 4, 5}, Fahrplan wählbar. Julia: `z₀ = p` | Escape `\|z\| > R` nach jedem Schritt; `z = 0` vor Schritt B → ESCAPED, frac = 0. Glättung mit `d = 2^{1/L}`, L = Länge des Fahrplans |
| Pol-Mandelbrot (`PoleMandelbrot`) | `z' = z² + c + ε/(z − p₀)` | `ε = params[0]` (Standard 0,15), `p₀ = params[1] + i·params[2]` (Standard 0,5). `z₀ = q` = kritischer Punkt: Nullstelle von `2z(z − p₀)² − ε`, beim Laden per Newton bestimmt (Standard q = 0,805200). Julia: `z₀ = p` | Escape, Grad 2; `z = p₀` → ESCAPED |
| Twist-Mandelbrot (`TwistMandelbrot`) | `z' = z²·e^{iκ\|z\|²} + c` | `z₀ = 0`, `κ = params[0]` ∈ [0; 3], Standard 0,6 | Escape, Grad 2 (die Drehung ändert \|z\| nicht). Keine DE-Kanten |
| Ikeda-Mandelbrot (Variante von Twist, `params[1] = 1`) | `z' = z²·e^{iκ/(1+\|z\|²)} + c` | `κ` ∈ [0; 20], Standard 8 | wie Twist |
| Magnet-Potenz (`MagnetPower`) | `z' = ((z² + c − 1)/(2z + c − 2))^b` | `z₀ = 0`, `b = params[0]` ∈ {2, 3, 4, 5} (b = 2 ist Magnet I). Julia wie Magnet | wie Magnet I: Escape `\|z\| > 100` mit Grad b; CONVERGED bei `\|z − 1\|² < 1e-8` |
| Gedrehte Faltung (Regler an den Betragsformeln) | `z' = e^{iφ}·F(z) + c`, F = quadratischer Teil der jeweiligen Betragsformel | `φ = params[k]` in Grad, Standard 0 (= heutige Formel) | wie die Grundformel |

### 6.2 Tiefzoom: Fibonacci-Mandelbrot und Fibonacci-Celtic

Referenzorbit `(Z_m, W_m)` zu C, Pixel `z = Z + δz`, `w = W + δw`, `c = C + δc`.

**Delta (exakt, ohne Auslöschung):**
```
δz' = W·δz + Z·δw + δz·δw + δc
δw' = δz
```
Für Fibonacci-Celtic mit `P = Z·W` und `δP = W·δz + Z·δw + δz·δw`:
```
δz' = diffabs(Re P, Re δP) + i·Im δP + δc,   δw' = δz
```

**Rebasing (eigen):**
- Die Jacobi-Matrix `[[w, z], [1, 0]]` hat die Determinante −z. Kritisch ist die ganze Gerade z = 0.
- Sie wird aber auf **einen** Punkt abgebildet: `F(0, w) = (c, 0)`, den einzigen kritischen Wert.
- Damit gilt dieselbe Lage wie bei Mandelbrot. Ist `|z| < |δz|`, rechnet man den nächsten Schritt direkt und setzt auf den Orbit des kritischen Werts auf:
  ```
  δz ← z·w + δc,   δw ← z,   m ← 1   (Referenz mit Z₁ = C, W₁ = 0)
  ```
  Das ist exakt, weil z klein ist.
- Für s = 0 ist das der Hauptorbit selbst. Ein Referenzorbit reicht dann.
- Für s ≠ 0 braucht es einen zweiten Orbit, den des kritischen Werts (C, 0). Das entspricht der Regel „ein Orbit je kritischem Punkt“ ([tiefzoom-alle-formeln.md](../herleitung/tiefzoom-alle-formeln.md) §2.4).
- Am Referenzende: Rebasing auf den Start wie heute.
- Bei Celtic kommt die Faltungslinie Re P = 0 dazu. Dort gibt es wie bei Celtic heute einen Zweigwechsel, aber keinen Informationsverlust.

**BLA:**
- Linearer Teil `L_m = [[W_m, Z_m], [1, 0]]` (komplexe 2×2-Matrix) plus `(δc, 0)`.
- Mischen: `L = L₂·L₁`, `B = L₂·B₁ + B₂`.
- Gültigkeit aus dem Glied zweiter Ordnung: `|δz·δw| ≤ ε·|L·δ|`.
- Für Celtic nur dort, wo Re P im Radius sein Vorzeichen behält (wie BLA für Betragsformeln, P3).

**Aufwand:**
- Neu sind das zweite Register im Pixelzustand (GPU: +2 Werte je Pixel) und BLA mit 2×2-Matrizen. Die Zahlentypen bleiben dieselben.
- Fibonacci-Mandelbrot: **mittel** (eher leichter als Phoenix, weil es ein festes Rebasing-Ziel gibt).
- Fibonacci-Celtic: **mittel bis hoch**.

### 6.3 Tiefzoom: Newton-Hybrid

**Schritt A:** `δz' = (2Z + δz)·δz + δc`.

**Schritt B:**
```
N(z) = ((m−1)/m)·z + (1/m)·z^{1−m}
δN = ((m−1)/m)·δz − (1/m)·D_k / (Z^k·(Z+δz)^k),   k = m − 1
D_k = (Z+δz)^k − Z^k = δz·Σ_{j=0}^{k−1} (Z+δz)^j·Z^{k−1−j}   (auslöschungsfrei)
```

**Besondere Punkte:**
- A hat den kritischen Punkt 0. Der Hauptorbit startet dort, Rebasing nach Zhuoran an Positionen mit Phase A.
- B hat superanziehende Fixpunkte an den Wurzeln (für die Flucht unerheblich) und einen **Pol bei 0**. Polnähe: lokale Formel und danach direkte Rechnung (P2 §2.2, §2.5).
- Die Referenz speichert den Phasenindex. Rebasing nur auf Positionen gleicher Phase.

**BLA:** holomorph:
- A: `A = 2Z`, `B = 1`;
- B: `A = ((m−1)/m)·(1 − Z^{−m})`, `B = 0`;
- Mischen je Periode.
- Nahe dem Pol ist der Radius klein, nahe den Wurzeln groß.

**Aufwand:** mittel. Es ist eine Hybrid-Infrastruktur mit einem rationalen Schritt. Die Bausteine stehen in P2 (Klasse K5 und Hybride).

### 6.4 Tiefzoom: Pol-Mandelbrot

**Delta:**
```
δz' = (2Z + δz)·δz − ε·δz / ((Z − p₀)·(Z + δz − p₀)) + δc
```

**Kritische Punkte:**
- Drei kritische Punkte q₀, q₁, q₂ (Nullstellen von `2z(z − p₀)² − ε`), unabhängig von c.
- Rebasing braucht je einen Orbit (Heiland-Allen), die Parameterebene folgt q₀.
- Der Pol erzeugt die Fluchtlöcher. Behandlung nach P2 §2.2.

**BLA:** konform, `A = 2Z − ε/(Z − p₀)²`.

**Aufwand:** mittel, mit drei Referenzorbits.

### 6.5 Tiefzoom: Twist- und Ikeda-Mandelbrot

Abkürzungen:
- `N = |Z|²`;
- `ΔN = 2·Re(Z̄·δz) + |δz|²`;
- `E = e^{iκN}` aus der Referenz (Phase κN mod 2π hochgenau);
- `T = e^{iκΔN}`, `T − 1 = 2i·sin(κΔN/2)·e^{iκΔN/2}`.

**Delta (auslöschungsfrei):**
```
δz' = E·[(2Z·δz + δz²)·T + Z²·(T − 1)] + δc
```
- **Ikeda:** `Δφ = −κ·ΔN / ((1+N)(1+N+ΔN))`, `T = e^{iΔφ}`.

**Kritische Punkte:** In Polarkoordinaten ist die Abbildung `(r, θ) ↦ (r², 2θ + κr²)`, also `det J = 4|z|²`. Einziger kritischer Punkt ist 0. **Rebasing nach Zhuoran gilt unverändert.**

**BLA:**
- Der lineare Teil ist nicht konform: `δz' ≈ a·δz + b·δz̄` mit `a = E·Z·(2 + iκ|Z|²)` und `b = iκ·E·Z³`.
- Für große |Z| geht `|b|/|a|` gegen 1. Das ist die starke Anisotropie, die die Wirbel streckt.
- BLA mit reeller 2×2-Matrix wie für Betragsformeln (P3).

**Aufwand:** mittel. Offen ist, ob die turbulenten Zonen jenseits 10⁶ noch sehenswert sind.

### 6.6 Tiefzoom: Magnet-Potenz und gedrehte Faltung

**Magnet-Potenz:**
- Wie Magnet I (P2, Klasse K5). Die äußere Potenz b wird mit `(Q + δQ)^b − Q^b = δQ·Σ …` behandelt.
- Kritische Punkte sind die von Magnet I, zusätzlich mit Ordnung b − 1 dort, wo der innere Bruch 0 ist (z² = 1 − c).
- **Aufwand:** gering, sobald P4 den Magnet I tief zoomt.

**Gedrehte Faltung:**
- `δz' = e^{iφ}·δF + δc`. δF ist die vorhandene Delta-Formel der Betragsformel ([betragsformeln.md](../herleitung/betragsformeln.md)), BLA wie dort.
- **Aufwand:** gering. Es ist eine komplexe Multiplikation mehr je Schritt und ein Regler.

## 7. Interessante Fehlschläge

1. **Nicht-konforme Formeln zerfallen in der Tiefe in Streifen** (QUAD, MIXC, ALG, SOFT, TIPP, große Teile von ROT).
   - Das ist der wichtigste allgemeine Befund des Labors.
   - **Mechanismus:** Ist die lineare Näherung `δz' ≈ a·δz + b·δz̄` mit `|b|` vergleichbar mit `|a|`, dann streckt jeder Schritt in eine Richtung und staucht in die andere. Nach vielen Schritten ist jede Struktur ein Bündel paralleler Linien.
   - Holomorphe Formeln (b = 0) haben das nicht. Darum zoomen Mandelbrot, Produkt-Gedächtnis und der Newton-Hybrid „rund“.
   - Burning Ship & Co. retten sich durch Inseln, in denen die Faltungen gerade aufgehen (Minibrot-Kopien).
   - Für die Bewertung wurde deshalb ein Streifenmaß nötig. Ohne es landeten in Runde 1 Streifenbilder oben in der Rangliste.
2. **Andere 2D-Zahlensysteme allein:**
   - dual: `(x², 2xy)` ergibt Streifen;
   - split-komplex: in Lichtkegel-Koordinaten `(u², v²)`, also das Produkt zweier reeller Mandelbrot-Intervalle, ein Quadrat;
   - `i² = p` mit p < 0: nur ein gestauchtes Mandelbrot.
   - Das war mit Ansage (Fishback 2005). Erst der **Wechsel** der Systeme erzeugt Neues (ALG), und auch das nur in der Übersicht.
3. **Formeln, die nur scheinbar neu sind** (vorab ausgeschlossen bzw. als Kontrolle gerechnet):
   - `z² + k·z + c`: quadratische Ergänzung, also Mandelbrot mit verschobenem c.
   - `e^{iφ}·z² + c`: konjugiert zu `z² + e^{iφ}c`, nur gedreht (Kontrolle).
   - `z² + c` im Wechsel mit `z² + c̄`: pixelgleich mit dem Tricorn (Beweis per Induktion, siehe §1.5).
   - Kepler `z − e·sin z + c`: mit `w = e^{iz}` die komplexe Standardfamilie.
   - `z^a·z̄^b` ist KF-Polarbrot.
   - Reparametrisierungen von c (Möbius, Kehrwert): Sie verzerren nur global. Lokal bestimmt die Dynamik das Bild, die Tiefe bleibt Mandelbrot.
4. **Zustandsschalter** (`x > 0 ? A : B` usw.): An der Schaltkante ist die Abbildung unstetig. Das ergibt harte gerade **Nähte** quer durchs Bild (Fractint warnte schon bei fn‖fn).
5. **Nicht-autonome Iteration** (e^{iωn}·z² + c, z² + c ± k): Das Bild verwischt zu Staub, weil jeder Schritt eine andere Abbildung ist. Es gibt keine selbstähnlichen Kopien.
6. **Spider mit freiem α:**
   - α > ½: c wächst mit, fast alles flieht sofort.
   - α < ½ oder komplex: Streifen.
   - Nur α = ½ (das Original) ist ausgewogen.
7. **Rationale Formeln ohne Fluchtgebiet** (`1/(z² + c)`, `(z² + c)/(z² − c)`): Fast alle Pixel landen in anziehenden Zyklen höherer Periode. Ohne Perioden-Färbung ist das Bild schwarz.
8. **Kaliset, Hurwitz-Kettenbruch + c, Gitter-Faltung:** Es gibt kein Fluchtgebiet, Fluchtzeit-Färbung zeigt nichts. Diese Formeln brauchen Bahnstatistik-Färbung (Orbit Traps, Mittelwerte). Das gehört nicht zum Auftrag.
9. **Transzendente Ausreißer:**
   - Γ(z) + c: super-exponentielles Wachstum, deshalb nur Bänder ohne Glättung, dazu Staub.
   - sin(z²) + c, e^{z²} + c: überwiegend Rauschen, weil in Sektoren doppelt-exponentiell.
10. **Evolution:**
    - 144 Mutanten der 24 besten neuen Kandidaten ergaben Punktzahlen wie die Eltern (bis 79,4), aber **nichts grundsätzlich Neues**.
    - Viele Mutationen waren trivial:
      - Drehung von c ergibt nur ein gedrehtes Bild;
      - Konstanten im Newton-Schritt, die das Ergebnis nicht ändern;
      - Zusatzterme, die die Dynamik nur leicht verschieben.
    - **Lehre:** Ein Mutationsoperator muss konjugationstriviale Änderungen vermeiden. Neues kam aus gezielten Hypothesen (H1, H11), nicht aus Zufall.
11. **DE-Kantenbetonung bei Twist-Formeln:** Die Ableitung der Phase κ|z|² wächst wie |z|³. Dadurch wird `|z|·ln|z|/‖J‖` winzig, und die Kanten färben alles schwarz. Für TWIST also keine Kantenbetonung.
12. **Twist bei 10⁶:** Die turbulente Marmorierung ist bei 10⁶ an vielen Stellen pixelinstabil (Stabilitätsbild weicht ab; Ikeda κ = 8 fiel deshalb in Runde 2 auf S = 42,9). Die Galerie zeigt eine stabile Stelle bei 10⁶ (Twist κ = 0,6).

## 8. Empfehlungen

**Einbauen (neue `FormulaId`, Reihenfolge nach Nutzen und Aufwand):**

1. **Fibonacci-Mandelbrot.**
   - Neu und mathematisch sauber: Grad φ, ein kritischer Wert.
   - In der Tiefe so ergiebig wie Mandelbrot und am besten tief zoombar.
   - Zuerst im Standard-Weg (f64), danach Deep mit 2-Register-Perturbation.
2. **Newton-Hybrid** mit Regler m ∈ {3, 4, 5} und Fahrplan (AB, ABB, AAB).
   - Optisch der eindrucksvollste holomorphe Fund.
   - Im Standard-Weg sofort machbar.
   - Deep über die P2-Bausteine (rationaler Schritt, Hybrid-Phase).
3. **Fibonacci-Celtic** mit Regler „Startwert s“ und vier Voreinstellungen: Komet s = 1, Pfeil s = ½, Käfer s = 0, Fisch (1, 0).
   - Der schönste Fund und eine ganze Familie in einem Regler.
   - Deep: wie 1, mit diffabs.
4. **Regler „Drehwinkel φ“** an den 11 Betragsformeln (gedrehte Faltung).
   - Fast kostenlos, auch im Deep-Weg.
   - Der Winkel ist zudem ein schöner Animationsparameter: Faltachse drehen.
5. **Pol-Mandelbrot** mit Reglern ε und p.
   - Neuer Look, Deep mit drei Referenzorbits.
6. **Magnet-Potenz** (b = 3, 4) zusammen mit Magnet I in P4.
7. **Twist-/Ikeda-Mandelbrot** zunächst nur im Standard-Weg.
   - Eine schöne Übersicht und ein guter Kandidat für Zoom-Videos bis etwa 10⁴.
   - Deep erst, wenn BLA für nicht-konforme Formeln (P3/P5) steht.

**Klein und optional:**
- „Pixel ist p“ als Ansicht der Phoenix-Formel (Phoenix-p-Ebene);
- Collatz-a-Ebene;
- Ricker-Lyapunov als weitere Lyapunov-Abbildung (Regler „Abbildung“).

**Nicht einbauen:**
- QUAD, MIXC, SOFT, ALG, TIPP: in der Tiefe Streifen.
- SWITCH: Nähte.
- NAUTO: Staub.
- SPID-Varianten.
- DERIV und EMA: zu nah am Mandelbrot.
- KLEIN und rationale Formeln ohne Fluchtgebiet: brauchen andere Färbung.

**Für das Programm allgemein:**
- **Streifenmaß und Stellensuche** des Labors eignen sich für „Entdecken“ (P3/P5):
  - Sie unterscheiden Struktur von Streifen und Staub.
  - Die Zoomkette wählt brauchbare Tiefenstellen ohne Hochpräzision.
- **Formel-Baukasten (Expertenmodus):**
  - Die VM des Labors (Postfix-Programm über `Cx`/`Jx`/`Jet`) ist ein fertiger Prototyp für den Standard-Weg.
  - Mit `Jx` gibt es DE für jede Formel, mit `Jet` Newton/Halley/Householder für jedes holomorphe f.
- **DE-Kantenbetonung:** Für Formeln mit radiusabhängiger Phase muss sie abschaltbar sein (§7.11).

**Nächster Laborschritt (falls gewünscht):**
- Formparameter s von Fibonacci-Celtic komplex durchscannen (Formatlas).
- Newton-Hybrid mit Relaxation R und weiteren Funktionen (sin, e^z − 1).
- Fibonacci-Mandelbrot in Hochpräzision bis 10³⁰ gegen die Delta-Formel prüfen.

## 9. Quellen

Gelesen wurden nur Handbücher, Beschreibungen, Paper und Formelnamen, kein Quellcode fremder Programme. „(Snippet)“ heißt: Nur der Suchtreffer war lesbar.

**Programme und Formelsammlungen**
- Kalles Fraktaler 2+ Handbuch, Formelteil (General Quadratic, Hybrid-Operatoren, Halley/Schröder/Householder-Nova, Polarbrot, Mothbrot, Omnibrot): https://mathr.co.uk/kf/manual.html
- Ultra Fractal Hilfe, Magnet: https://www.ultrafractal.com/help/formulas/standard/magnet.html
- Fractint/Xfractint-Hilfe (Typliste, fn‖fn, Phoenix, Unity): https://sources.debian.org/data/non-free/x/xfractint/3.04-1/help2.src
- Paul Bourke, Tippetts: https://paulbourke.net/fractals/tippetts/
- Paul Bourke, Danca u. a. (abwechselnde Julia-Mengen): https://paulbourke.net/papers/Danca/
- Wikipedia: Ikeda map https://en.wikipedia.org/wiki/Ikeda_map
- Wikipedia: Lyapunov fractal https://en.wikipedia.org/wiki/Lyapunov_fractal
- Wikipedia: Newton fractal / Nova https://en.wikipedia.org/wiki/Newton_fractal

**Fractal Forums**
- „infinite burning ships rotating the folding axis“ (Snippet): https://www.fractalforums.com/animations-showcase-(rate-my-short-animation)/infinite-burning-ships-rotating-the-folding-axis
- „smoothed mengerifs“: https://www.fractalforums.com/sierpinski-gasket/smoothed-mengerifs
- „'smooth' folding“: https://www.fractalforums.com/3d-fractal-generation/'smooth'-folding

**Weitere Seiten**
- M. Conroy, „burning ship fractal to mandelbrot set“ (Vimeo, Snippet): https://vimeo.com/58680480

**Mathematik**
- J. H. Silverman, Gradwachstum, Beispiel (x, y) ↦ (y, xy): arXiv:1111.5664 https://arxiv.org/pdf/1111.5664
- B. Hasselblatt, J. Propp, „Degree-growth of monomial maps“, ETDS: https://resolve.cambridge.org/core/journals/ergodic-theory-and-dynamical-systems/article/degreegrowth-of-monomial-maps/65EAA0AB8DF478FC75A9D89EEFD82DA8
- Y. Nien, B. Peckham, R. McGehee, „Classification of critical sets and their images for quadratic maps of the plane“: arXiv:1507.02732 https://arxiv.org/abs/1507.02732v1
- F. Yang, J. Zeng, „On the dynamics of a family of renormalization transformations“: arXiv:1312.1617 https://arxiv.org/abs/1312.1617
- J. Qiao, „Julia Sets and Complex Singularities of Free Energies“, Mem. AMS 234 (2015): https://www.ams.org/books/memo/1102
- P. Bleher, M. Lyubich: arXiv:math/9201275
- R. Devaney (McMullen-Familie z^n + λ/z^d), Conformal Geometry and Dynamics 2007: https://www.ams.org/ecgd/2007-11-12/S1088-4173-07-00166-X/
- Garijo, Marotta, Russell (Pole bei 0 und −1): https://ddd.uab.cat/pub/artpub/2013/gsduab_3286/GarMarRus2012.pdf
- Y. Shang, Überblick singuläre Störungen: arXiv:2012.14374
- C. Tang, „Fractal Dimension of Julia Set for Non-analytic Maps“ (z² + εz̄): https://arxiv.org/abs/cond-mat/9802308
- H. Bruin, M. van Noort, „Nonconformal perturbations of z → z²+c: the 1:3 resonance“, Nonlinearity 17 (2004): https://openresearch.surrey.ac.uk/esploro/outputs/journalArticle/Nonconformal-perturbations-of-z-to/99516114202346
- Hittmeyer, Krauskopf, Osinga, Bridges 2019: https://archive.bridgesmathart.org/2019/bridges2019-371.html
- Fishback, „Quadratic dynamics in binary number systems“ (2005), DOI 10.1080/10236190412331334482
- Blankers u. a. (Hyperbrot): arXiv:1901.02085 https://arxiv.org/pdf/1901.02085
- Wolfram Demonstrations, komplex/dual/split-komplex: https://demonstrations.wolfram.com/IteratedMapsUsingComplexDualAndSplitComplexNumbers/
- Isaeva, Kuznetsov (elliptisch/parabolisch/hyperbolisch): arXiv:nlin/0509013
- Isaeva, Kuznetsov, Ponomarenko (gekoppelte logistische Abbildungen): arXiv:nlin/0111001
- Rădulescu, Collier (Netze quadratischer Abbildungen): arXiv:2303.09329
- Gutiérrez, Magreñán, Varona, „The 'Gauss-Seidelization' of iterative methods“, Appl. Math. Comput. 218 (2011): https://investigacion.unirioja.es/documentos/5bbc683bb750603269e80510?lang=eu
- Pant, Bisht 2012 (Tippetts-Varianten): https://www.slideshare.net/AlexanderDecker/an-algorithm-for-generating-new-mandelbrot-and-julia-sets
- Fagella, Garijo, „Capture zones of the family λz^m exp(z)“: arXiv:math/0207103
- Fagella, Henriksen (komplexe Standardfamilie): https://ems.press/books/standalone/10/216
- Prasad, λ·sinh(z)/z, Regular and Chaotic Dynamics 10 (2005): https://www.mathnet.ru/eng/rcd697
- Iteration von Γ (Notebook): https://notebook.community/empet/Math/Gamma-iterated-factorial
- Letherman, Schleicher, Wood, „The 3n+1-problem and holomorphic dynamics“, Exp. Math. 1999: https://www.projecteuclid.org/euclid.em/1047262405
- „Mandelbrot sets for fixed template iterations“: arXiv:2206.03605 https://arxiv.org/pdf/2206.03605
- „Newton-Mandelbrot set and Murase-Mandelbrot set“: arXiv:2502.14872 https://arxiv.org/pdf/2502.14872
- Hybride Iterationsverfahren (Picard–Thakur), Alexandria Eng. J. 2024: https://doaj.org/article/e90d948e96ab4b9784a988d7244d5e21
- Das–Debata-Iteration auf Polynompaaren, Numer. Algorithms 2025: https://link.springer.com/article/10.1007/s11075-025-02217-3
- Distanzschätzung/Ableitung dz/dc: https://mrob.com/pub/muency/derivative.html, https://en.wikibooks.org/wiki/Fractals/Iterations_in_the_complex_plane/demm

**Eigene Projektdokumente**
- [spec/formeln.md](../spec/formeln.md), [spec/faerbung.md](../spec/faerbung.md)
- [herleitung/tiefzoom-alle-formeln.md](../herleitung/tiefzoom-alle-formeln.md) (Paket P2: Delta-Algebra, Rebasing auf singuläre Orbits, Nachreferenzen, BLA mit 2×2-Matrizen)
- [herleitung/betragsformeln.md](../herleitung/betragsformeln.md) (diffabs)
- Katalog-Bericht „Fraktal Katalog und KI Entdeckungen“ (intern, nicht veröffentlicht)

## Anhang: Reproduktion

Werkzeug und Befehle: [`prototypes/formel-labor/README.md`](../../prototypes/formel-labor/README.md).

**Reproduktion der Ergebnisse:**
- Runde 2: `formel-labor screen DIR`.
- Evolution: `formel-labor evolve DIR 24 6 FIB,TWIST,NHYB,POLE,MEM,DERIV,EMA,MAG,COUP,ROT`.
- Galerie: `formel-labor final DIR ID …` mit den Ansichten aus `results.tsv`. Die Zusatzansichten stehen in §5 und unten.

**Zusatzansichten (Mitte Re, Im, Höhe):**
- Komet 10³ (Kette aus Runde 1): `−2,00171663943355105; 0,0279227941176470665; 2,7125e-3`.
- Komet 10⁶: `−2,00106125156590364; 0,0281693125000000051; 2,7125e-6`.

**Kandidaten-IDs** sind deterministisch (`formel-labor list`), Mutanten heißen `ID~mK`. Die Arbeitsdaten (`results.tsv`, Vorschaustreifen, Kontaktbögen) liegen nur im Arbeitsordner des Agenten und sind nicht Teil des Repos.
