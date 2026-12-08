# Fractalzoom benutzen

- **Stand:** 2026-12-08 (V2 nach der Gesamt-QA, Oberfläche zweisprachig; Überblick [v2-stand.md](v2-stand.md), QA [messungen/v2-qa.md](messungen/v2-qa.md), frühere QA-Berichte [messungen/v1-qa.md](messungen/v1-qa.md), [messungen/v2-p1-qa.md](messungen/v2-p1-qa.md), [messungen/v2-entdecken-qa.md](messungen/v2-entdecken-qa.md))
- **Zielgruppe:** alle, die Fraktale erkunden wollen – Mathematik ist nicht nötig.

Fractalzoom zeigt Fraktale: Formen, die beim Hineinzoomen immer neue Details zeigen. Du fliegst mit der Maus hinein, suchst schöne Stellen, färbst sie nach deinem Geschmack und speicherst sie als Bild.

## 0. Installation und Start

Fractalzoom gibt es als **einzelne exe** (`Fractalzoom-<version>.exe`) und als **portable ZIP-Datei** (`Fractalzoom-<version>-windows-x64.zip`), beide erzeugt mit [`tools/dist.ps1`](../tools/dist.ps1). Eine Installation ist nicht nötig, auch kein Visual-C++-Paket: Die exe enthält alles, auch die Lizenzhinweise.

- **Voraussetzungen:** Windows 10 oder 11 (64 Bit), Grafikkarte mit Vulkan oder DirectX 12. Ohne passende Grafikkarte rechnet der Prozessor (deutlich langsamer).
- **Starten:** die exe doppelt anklicken (bzw. ZIP entpacken und im Ordner `fractalzoom.exe` doppelt anklicken). Das Programm ist nicht signiert; warnt Windows SmartScreen, „Weitere Informationen“ und dann „Trotzdem ausführen“ wählen.
- **Im ZIP-Ordner:** `fractalzoom.exe`, `LIESMICH.txt` und `README.txt` (Kurzanleitung deutsch/englisch), `Benutzung.md` (diese Anleitung), `THIRD-PARTY-NOTICES.html` (Lizenzhinweise der verwendeten Bibliotheken), `LICENSE-MIT` und `LICENSE-APACHE`.
- **Entfernen:** Ordner löschen; Einstellungen und Fundorte liegen getrennt in `%APPDATA%\Fractalzoom` (siehe Abschnitt 10).

## 1. Das Fenster

| Bereich | Was dort ist |
|---|---|
| **Werkzeugleiste** (oben) | **☰ Menü** (alle Funktionen mit Tastenkürzeln), Seitenleiste ein/aus, Fraktal-Auswahl, Zurück/Vor, Gesamtansicht, **Entdecken**, **Minibrot**, **Merken**, Auflösung beim Erkunden (240p bis 4K), **Video**, **Bild speichern**, Einstellungen, Hilfe, **Über Fractalzoom** (i-Symbol) |
| **Seitenleiste** (links) | vier Reiter: **Fraktale**, **Farben**, **Orte**, **Ansicht** |
| **Bild** (Mitte) | das Fraktal, immer im Format 16:9 |
| **Statuszeile** (unten) | Rechenzustand, Zoom, Iterationen, Position unter dem Mauszeiger, Rechenweg |
| **Aufgaben-Kasten** (rechts unten über dem Bild) | erscheint, solange ein Video, ein Bild, eine Minibrot-Suche oder ein Entdecken-Werkzeug („Was ist hier?“, „Form verdoppeln“, „Spirale“) im Hintergrund läuft (siehe Abschnitt 1a) |

In schmalen Fenstern verschwinden zuerst die Beschriftungen der Knöpfe, dann die Auflösungswahl; alles bleibt über das Menü erreichbar.

## 1a. Menü und Aufgaben-Kasten

- **☰ Menü** (ganz links oben) enthält **alle** Funktionen in Gruppen: *Datei*, *Ansicht*, *Navigation*, *Fraktal*, *Entdecken*, *Farben*, *Hilfe*. Neben jedem Eintrag steht sein Tastenkürzel. Auch Mausgesten gibt es dort: *Rahmen aufziehen* (danach im Bild einen Rahmen ziehen) und *Julia-Menge zu einem Punkt wählen* (danach ins Bild klicken); Esc bricht ab. Außerdem: Datenordner und Protokoll öffnen, Lizenzhinweise, helles/dunkles Design, Farbvorlagen, Drehung zurücksetzen.
- **Aufgaben-Kasten:** Läuft etwas im Hintergrund (Zoomvideo, Bild speichern, Minibrot-Suche), zeigt rechts unten eine Karte Titel, einen dicken Fortschrittsbalken mit Prozent und Restzeit und die Phase (z. B. „Schlüsselbild 12/466 · Videobild 300/3.600“). *Details* öffnet den Dialog, *Abbrechen* bricht ab. Mehrere Aufträge stehen untereinander. Ist ein Video oder Bild fertig, bleibt die Karte mit *Öffnen* und *Ordner zeigen*, bis du sie schließt.
- **Im Hintergrund heißt wirklich im Hintergrund:** Video und Bild rechnen weiter, während du erkundest, das Fenster minimierst oder einen Dateidialog offen hast. Die Ansicht hat Vorrang, die Aufträge bekommen aber mindestens ein Viertel der Rechenzeit.

Beim ersten Start erscheint ein kurzer Willkommenshinweis. Er lässt sich in den Einstellungen wieder einschalten.

## 2. Erkunden mit Maus und Tastatur

| Aktion | Wirkung |
|---|---|
| Mausrad | Zoomen an der Mausposition |
| Ziehen mit der linken Maustaste | Bild verschieben |
| Doppelklick | 4× hineinzoomen, die Stelle rückt in die Mitte |
| Rechtsklick oder Mittelklick | 4× herauszoomen |
| Umschalt + Ziehen | Rahmen aufziehen, dann wird genau dieser Ausschnitt gezeigt |
| Alt + Klick | Julia-Menge zu diesem Punkt (siehe Abschnitt 4) |
| `+` / `−` | hinein / heraus |
| Pfeiltasten | verschieben (mit Umschalt: fein) |
| `Pos1` | Gesamtansicht des Fraktals |
| Rücktaste, `Alt+←`, `Strg+Z` / `Alt+→`, `Strg+Y` | Zurück / Vor im Verlauf |
| `Q` / `W` | Bild drehen (15°-Schritte) |
| `E` | Entdecken (Vorschläge) |
| `J` | Julia-Modus an/aus |
| `R` | Zufällige Farben |
| `P` | Seitenleiste ein/aus |
| `Strg+S` | Bild speichern |
| `Strg+B` | Ort merken („Meine Fundorte“) |
| `Strg+C` / `Strg+V` | Ort kopieren / einfügen |
| `Strg+O` / `Strg+Umschalt+S` | Ortsdatei öffnen / speichern |
| `M` | Minibrot: Ziel wählen (Julia-Form · Form verdoppeln · Minibrot), dann `1`, `2`, `3` |
| `I` | Was ist hier? (Minibrots und Spiralen markieren) |
| `F` | Form verdoppeln (danach in die Form klicken) |
| `S` / `Umschalt+S` | Zum Spiralzentrum / Spiralflug an/aus |
| `H` | Interessant-Karte an/aus |
| `G` | Vielfalt-Galerie (viele verschiedene Stellen) |
| `A` | Autopilot an/aus; während des Flugs `L` = Gefällt mir, Rücktaste = Zurück, Leertaste = Pause |
| `B` | Symmetrie aufbauen (Vorschläge mit `1`–`6`) |
| `Esc` | Vorschläge, Dialog oder Farbanimation beenden |
| `F11` | Vollbild |
| `F1` | Hilfe |

**Sofortige Rückmeldung:** Beim Zoomen und Verschieben zeigt Fractalzoom sofort das vorhandene Bild vergrößert oder verschoben an. Das Bild ist dann kurz unscharf und wird beim Nachrechnen scharf. Ein deutlicher Balken oben im Bild zeigt den Fortschritt, darunter steht die Phase mit Prozent, z. B. „Referenz 35 %“ (der hochgenaue Bezugspunkt in großer Tiefe), „Vorschau“ oder „Pixel 72 %“.

Alle Tastenkürzel und Gesten stehen auch im **☰ Menü** und in der Hilfe (F1).

## 3. Fraktale wählen (Reiter „Fraktale“)

- Jedes Fraktal hat ein **Vorschaubild**. Ein Klick wechselt dorthin (Gesamtansicht).
- Die Fraktale sind in Gruppen sortiert: Mandelbrot & Potenzen, Burning Ship & Verwandte, Newton & Konvergenz, Exoten, Klassiker.
- Die Fraktal-Schaltfläche in der Werkzeugleiste öffnet eine kompakte Liste aller Namen.
- Manche Fraktale haben **Regler** (z. B. Phoenix, Nova, Glynn) oder eine **Folge** aus A und B (Lyapunov).
- **Neu aus dem Formel-Labor:** *Fibonacci-Mandelbrot* (`z·z₋₁ + c`: multipliziert die letzten beiden Werte; außen ein schlichtes Kissen, in der Tiefe Minibrots, Spiralen und Dendriten) und *Fibonacci-Celtic* (dasselbe mit Betrag im Realteil). Beide haben zwei Regler für die **Startwerte** z₀ und z₋₁. Fibonacci-Celtic hat dazu vier **Formen** als Knöpfe: *Komet* (1, 1), *Pfeil* (½, ½), *Fisch* (1, 0) und *Käfer* (0, 0); ein Klick stellt die Startwerte ein und zeigt die passende Übersicht.
- **Weitere Funde aus dem Formel-Labor (P4-C4):**
  - *Pol-Mandelbrot „Augen“* (`z² + c + ε/(z − p)`): ein Apfelmännchen mit einer Polstelle daneben – leuchtende Augen, in der Tiefe Blasenschaum. Regler: Polstärke ε und Lage des Pols p.
  - *Magnet-Potenz* (`((z² + c − 1)/(2z + c − 2))^b`): Magnet-Formel mit Potenz b; Blütenrosetten und Schaum. Mit ganzzahligem b (Standard 4) unendlich tief zoombar, mit gebrochenem b nur flach.
  - *Newton-Hybrid*: abwechselnd `z² + c` und ein Newton-Schritt für `z^m − 1`. Regler **Newton-Grad m** (3–5) und **Fahrplan** (0 = AB, 1 = ABB, 2 = AAB) in ganzen Schritten; Knöpfe *Blüten*, *Linsen*, *Doppelt*.
  - *Twist-Mandelbrot* (`z²·e^{iκ|z|²} + c`): Spiralgalaxien. Regler Drehstärke κ und Variante (Twist oder Ikeda); Knöpfe *Galaxie* und *Ikeda*. Die Formel ist nicht winkeltreu und deshalb nur flach zoombar (bis etwa 10¹²).
- **Drehwinkel φ** bei Burning Ship & Verwandten und den Tricorn-Formeln: dreht die Faltung gegen das Quadrat (`e^{iφ}·F(z) + c`) und erzeugt schiefe Schiffe und neue Silhouetten (beim Tricorn dreht sich nur das Bild). 0° ist die gewohnte Formel. Mit φ ≠ 0 rechnet die Tiefe auf dem Prozessor (langsamer).

## 4. Julia-Mengen

Zu jedem Punkt eines Fraktals wie Mandelbrot gehört eine eigene **Julia-Menge**.

- **Alt + Klick** ins Bild zeigt die Julia-Menge genau dieses Punkts.
- Oder: Im Reiter „Fraktale“ den Schalter **Julia-Modus** einschalten. Dann wird die Bildmitte verwendet.
- Im Julia-Modus kannst du an den Zahlen **Re** und **Im** ziehen: Die Julia-Menge verändert sich fließend.
- **Zurück zur Übersicht** (oder `J`) führt zum Punkt im ursprünglichen Fraktal.

## 5. Farben (Reiter „Farben“)

Farben ändern sich **sofort**, ohne dass neu gerechnet wird.

**Bedienung:**
- Neben jedem Regler steht sein Wert als **Zahlenfeld**: anklicken und genau eintippen.
- **Rechtsklick auf einen Regler** setzt ihn auf den Standardwert.
- Fährst du mit der Maus über eine Beschriftung, erscheint eine kurze Erklärung.

**Oben: die einfachen Einstellungen**

- **Stil:** fertige Färbungen mit Licht, Glanz, Leuchten oder Bändern. Danach lässt sich alles einzeln anpassen. Die Stile gibt es auch im Menü unter *Farben → Stile*.
  - *Kupfer-Relief:* getriebenes Kupfer mit Licht von links oben und metallischem Glanz.
  - *Saphir:* tiefblau mit hellen Glanzlichtern.
  - *Neon-Filament:* leuchtende Fäden auf Schwarz.
  - *Konturbänder:* harte Farbbänder mit schwarzen Trennlinien.
  - *Höhenlinien:* eine feine Linie bei jeder ganzen Iteration, wie auf einer Landkarte.
  - *Schwarze Ringe:* jede 6. Iteration schwarz.
  - *Seidenstreifen:* feine Streifen um das Fraktal, wie gefaltete Seide (Gruppe *Streifen*).
- **Farbverlauf:**
  - Klicke in den Balken, um einen Farbpunkt hinzuzufügen. Ziehe Punkte zum Verschieben.
  - Ein Klick wählt einen Punkt aus, darunter erscheinen Farbwähler und Position (auch zum Eintippen).
  - **⚡ Sprung** setzt an derselben Stelle einen zweiten Punkt: Die Farbe wechselt dort hart statt weich.
  - Rechtsklick oder `Entf` löscht einen Punkt.
- **Zufall**, **Umkehren**, **Gleichmäßig** verändern den ganzen Verlauf.
- **Vorlagen:** 25 fertige Verläufe, z. B. Nachtgold, Feuer, Eis, Ozean, Neon, Polarlicht, Kupferblech, Saphir, Glut.
- **Verteilung:** wie die Farben über das Bild verteilt werden.
  - *Logarithmisch* (Standard): ausgewogen in jeder Tiefe.
  - *Automatisch (ausgeglichen)*: passt sich jedem Bild an.
  - *Wurzel* und *Linear*: mehr Farbringe nahe am Fraktal.
- **Farbdichte:** wie oft der Verlauf durchlaufen wird.
- **Verschiebung:** verschiebt die Farben entlang des Verlaufs. **Farben laufen lassen** animiert das.
- **Exakt nach Iterationen:** Statt *Verteilung* und *Farbdichte* legst du genau fest, wie viele Iterationen ein Farbdurchlauf dauert (**Iterationen je Durchlauf**) und wo er beginnt (**Start-Iteration**). Gleiche Iteration heißt gleiche Farbe, in jeder Tiefe und auch im Video.
  - Die **Pipette** neben einem Iterationsfeld übernimmt den Wert per Klick ins Bild (Esc bricht ab).
  - Die Iteration unter dem Mauszeiger steht unten in der Statuszeile, zum Beispiel „Iteration 12.345,67“.

**Darunter: einklappbare Gruppen für Feinheiten**

Die Gruppen sind anfangs zu („alle öffnen“ klappt alle auf). Ist eine Gruppe in Gebrauch, steht hinter dem Titel „an“.

- **Bänder und Sprünge:** Ein Vorschaubalken zeigt den Verlauf mit Bändern.
  - **Kantenhärte:** 0 % weiche Übergänge, 100 % harte Wechsel zwischen den Farbpunkten.
  - **Stufen:** zerlegt den Verlauf in so viele einfarbige Bänder (0 = aus).
  - **Trennlinien** und **Linienbreite:** dunkle Linien zwischen den Stufen.
- **Iterationsregeln:** Bestimmte Iterationen bekommen eine feste Farbe, z. B. schwarz. Höchstens 16 Regeln.
  - Jede Regel lässt sich ein- und ausschalten, verschieben (↑ ↓) und löschen (✕); spätere Regeln liegen obenauf.
  - Arten: *Bereich* (von … bis), *Unter Iteration*, *Ab Iteration*, *Wiederkehrendes Band* (alle K Iterationen ein Band der Breite W).
  - Dazu Farbe, Deckkraft und eine weiche Kante (in Iterationen).
  - Kanten werden immer geglättet, auch ohne Kantenglättung beim Speichern.
- **Relief und Glanz:** Das Fraktal wirkt wie getrieben, mit Licht und Schatten.
  - **Stärke:** 0 % = aus.
  - **Höhe**, **Lichtrichtung** (135° = von links oben), **Lichthöhe**.
  - **Glanz**, **Glanzschärfe** und **Metall** (Glanz in der Farbe der Oberfläche).
  - **Umkehren:** Täler statt Grate.
  - **Tiefenausgleich:** 100 % (Standard) gibt gleichmäßiges Relief, das auch im Video ruhig bleibt.
- **Leuchtfäden:** Fern vom Fraktal wird es dunkel, nur die Fäden leuchten.
  - **Stärke**, **Reichweite** (in großer Tiefe um 1 Pixel), **Weißer Kern**.
- **Streifen** (Stripe Average): feine Streifen, die der Richtung der Bahn folgen, auch in großer Tiefe. Nur für Mandelbrot & Potenzen, Tricorn, Burning Ship & Verwandte (bei Julia-Mengen erst in der Tiefe).
  - Einschalten rechnet die Ansicht einmal neu (die Streifenwerte werden mitgerechnet).
  - **Stärke** (0 % = aus), **Farbdichte**, **Farbphase** und die Mischung (**Farbverlauf** oder **Helligkeit**) wirken sofort.
  - **Streifen je Umlauf** (1–16) und **Mittelung** (über etwa 2^k Iterationen; 0 = klassisch über alle Iterationen, in der Tiefe blass) rechnen neu.
  - Die Streifen erscheinen auch im **Zoomvideo** (seit 2026-12-06).
- **Kanten und Innenfarbe:**
  - **Innenfarbe:** Farbe der Punkte, die nie entkommen.
  - **Kanten betonen:** dunkelt die Bereiche nahe am Fraktal ab.
  - **Schattierung:** nur für Newton & Co. Bildpunkte, die langsamer zu ihrer Wurzel finden, werden dunkler. Gemessen wird ab dem schnellsten Bildpunkt im Bild; brauchen alle Bildpunkte sehr viele Schritte (tiefe Nova-Minibrots), zählt der Unterschied relativ dazu. So bleiben auch Formeln mit vielen Schritten hell.
  - **Chaos färben:** nur für Lyapunov (Standard an). Chaotische Gebiete bekommen einen gedämpften Farbverlauf statt nur der Innenfarbe; so sind auch tiefe Stellen im Chaos nicht schwarz. Aus = klassische Darstellung.
- **Helligkeit und Kontrast:** **Belichtung** (in Blendenstufen), **Kontrast**, **Sättigung**, **Gamma**; **Bild zurücksetzen**.
- **Qualität:** **Farbglättung** (Standard an) mittelt Farbbänder, die feiner als ein Pixel sind. So gibt es kein Farbrauschen in großer Tiefe.

**Speichern:** Alle Farbeinstellungen werden mitgespeichert, in den Einstellungen, unter *Meine Fundorte*, in Ortsdateien, in den PNG-Metadaten und im Video.

**Farben zurücksetzen** stellt den Anfangszustand wieder her.

## 6. Orte (Reiter „Orte“)

- **Diesen Ort merken** (auch `Strg+B` oder „Merken“ oben) speichert die Stelle unter **Meine Fundorte**: Fraktal, Mitte, Zoom, Iterationen, Julia-Parameter, Drehung, Formelregler und alle Farben, dazu ein Vorschaubild. Fundorte bleiben über Neustarts erhalten (`bookmarks.json`, früher „Lesezeichen“).
  - Ein Klick springt dorthin, **genau** wie gespeichert: Auch mit automatischen Iterationen gelten am gespeicherten Zoom die gespeicherten Iterationen (Statuszeile: „wie gespeichert“). Erst beim Weiterzoomen passt die Automatik wieder an.
  - Doppelklick auf den Namen oder der Stift benennt um, der Papierkorb löscht.
- **Nur das aktuelle Fraktal:** Standardmäßig zeigt der Reiter nur Orte des aktuellen Fraktals (im Burning Ship nur Burning-Ship-Orte). Julia-Orte gehören zu ihrer Formel. Der Schalter **Alle Fraktale** zeigt alle, nach Fraktal geordnet. Das gilt für Sehenswürdigkeiten und eigene Fundorte.
- **Jede Karte zeigt:** Fraktal, Zoom (z. B. „Zoom 4,90 · 10¹²³“), Iterationen und die Koordinaten (gekürzt; die vollen Werte stehen im Tooltip). Das Kopier-Symbol legt den Ort mit allen Stellen in die Zwischenablage (mit `Strg+V` wieder einfügen).
- **Julia-Orte** (z. B. „San-Marco-Drache“, „Feenstaub“) sind keine Ausschnitte des Apfelmännchens, sondern **Julia-Mengen zu einem Punkt c**. Die Karte zeigt „Julia-Menge zu c = …“. **c im Mandelbrot zeigen** springt in die Übersicht des Fraktals und markiert den Punkt c mit einem Ring.
- **Sehenswürdigkeiten** kommen aus der Datei `crates/fz-app/data/orte.json` (beim Bauen eingebunden, mit Quelle je Ort; Schema in `landmarks.rs`). Im Tooltip des Namens stehen Beschreibung und Quelle. Für Formeln ohne Community-Orte (Tricorn, Tricorn 3, Burning Ship 3, Newton z⁴/z⁵/sin/z⁸, Halley, Magnet II, cosh, Glynn, Buffalo, Perpendicular Celtic, Manowar, Spider, Barnsley II, Sierpiński) gibt es Orte mit der Quelle „Fractalzoom Entdecken“: mit der Vielfalt-Galerie gefunden und von Hand ausgewählt.
- **Position:** Koordinaten, Zoom, Iterationen (und bei Julia c) der Bildmitte.
  - *Kopieren* legt den Ort als Text (JSON) in die Zwischenablage, *Einfügen* übernimmt ihn. Einfügen und Öffnen verstehen auch **Ortstexte aus Kalles Fraktaler** (`.kfr`: `Re`, `Im`, `Zoom`, `Iterations`; der Zoom bedeutet dasselbe wie in Fractalzoom, Bildhöhe 4/Zoom). Drehung, Scherung und Farben aus KF werden nicht übernommen; Burning-Ship-Orte werden senkrecht gespiegelt, weil KF die imaginäre Achse nach unten zeigt.
  - *Speichern…* / *Öffnen…* arbeitet mit Ortsdateien (`.fzl`).
  - Mit Fractalzoom gespeicherte **PNG-Bilder** enthalten ihren Ort und lassen sich ebenfalls öffnen.
  - Dateien kann man auch einfach ins Fenster ziehen.

## 7. Entdecken

**Entdecken** (oder `E`) untersucht das aktuelle Bild und schlägt bis zu sechs Stellen mit vielen Details vor.

- Unten erscheinen Vorschaubilder, im Bild zeigen nummerierte Rahmen, wo sie liegen. Fährt die Maus über ein Vorschaubild, wird sein Rahmen hervorgehoben (auch wenn er unter der Leiste liegt).
- Ein Klick fliegt dorthin. *Andere Vorschläge* würfelt neu.
- Der Pfeil neben dem Schließen-Knopf **klappt die Leiste ein**: Dann bleibt nur die Kopfzeile, und alle Rahmen im unteren Bilddrittel sind frei sichtbar.

Tipp: Die schönsten Stellen liegen am Rand des Fraktals, dort wo es unruhig ist.

### 7a. Die Entdecken-Werkzeuge (Mandelbrot und Multibrot)

Alle Werkzeuge stehen im **☰ Menü → Entdecken** und im kleinen Pfeil **▾** neben *Entdecken* in der Werkzeugleiste. Im Julia-Modus und bei anderen Fraktalen sind sie ausgegraut (der Tooltip sagt warum). Was gerade rechnet, steht im Aufgaben-Kasten mit Prozent, Restzeit und *Abbrechen*; Esc schließt jedes Werkzeug.

- **Minibrot – Ziel wählen** (Knopf *Minibrot*, Taste `M`): sucht die nächste kleine Kopie des Apfelmännchens nahe der Bildmitte und zeigt dann **drei Bilder zur Wahl**:
  - **Julia-Form:** die Form, die das Minibrot umgibt – zweifach, wie eine Blüte.
  - **Form verdoppeln:** was du jetzt siehst, erscheint doppelt um die Mitte.
  - **Minibrot:** die kleine Kopie selbst.

  Ein Klick (oder `1`, `2`, `3`) fliegt hin. Darunter gibt es *Form vervierfachen* und *verachtfachen*. Im Bild markiert ein Ring, wo das Minibrot liegt. Die Suche hat **keine Zeitgrenze**: Meist dauert sie Sekundenbruchteile bis wenige Sekunden, bei sehr großen Perioden (Millionen) in großer Tiefe auch eine halbe Minute oder mehr. Der Aufgaben-Kasten zeigt die Phase („Periode des nächsten Minibrots suchen“, „Kern der Periode 20.353 annähern“, „… genau berechnen (2 von 3)“), Prozent und – sobald die Periode bekannt ist – die Restzeit; *Abbrechen* (oder ein zweiter Klick auf den Knopf) beendet sie. Die Zielwahl und „Form verdoppeln“ rechnen genauso.
- **Was ist hier?** (`I`): markiert im Bild **Minibrots** (Ring) und **Spiralzentren** (kleine Spirale). Oben links steht, was gefunden wurde, und ob du gerade in einer symmetrischen Form bist („Du bist in einer Form mit 2-facher Symmetrie“). Fährst du über eine Markierung, erklärt ein Schild, was es ist; ein Klick auf einen Ring öffnet die Zielwahl dieses Minibrots, ein Klick auf eine Spirale fliegt hin. Die Funde erscheinen nach und nach.
- **Form verdoppeln** (`F`, dann in die Form klicken): Ein Kreis am Mauszeiger zeigt, wo gesucht wird. Nach dem Klick sucht Fractalzoom das Minibrot in diesem Teil der Form und zeigt **sofort eine Vorschau**, wie die Form doppelt um die Mitte aussieht (aus dem jetzigen Bild berechnet; die Ecken, die im jetzigen Bild fehlen, füllt nach einem Augenblick ein kleines Bild der Umgebung, ganz außen wird es weich dunkel). Mit *2-fach*, *4-fach*, *8-fach* wählst du die Stufe, *Los* (oder Enter) fliegt hin. Klickst du danach in einen anderen Arm, entsteht die nächste Verdopplung – so baut man Schritt für Schritt symmetrische Formen.
- **Zum Spiralzentrum** (`S`): fliegt zur nächsten gut sichtbaren Spirale nahe der Bildmitte. Ein Hinweis sagt, wie stark sich das Bild dort beim Zoomen dreht.
- **Spiralflug** (`Umschalt+S`): endloser Zoom in das Spiralzentrum, das Bild dreht sich dabei mit (immer erst, wenn das nächste Bild fertig ist – so bleibt es scharf). Esc oder jede Bewegung mit der Maus beendet ihn.
- **Live-Hinweis:** Findet die Rechnung beim Zoomen ein Minibrot im Bild, erscheint unten links eine kleine Plakette „Minibrot der Periode 1.234 hier im Bild (Zoom …) – M“. Ein Klick (oder `M`) zeigt die Zielwahl dazu, das × blendet sie für diese Ansicht aus.
- **Interessant-Karte** (`H`): färbt Stellen mit vielen Details warm (gelb bis rot) und dunkelt ruhige Stellen leicht ab. Die Vorschläge (`E`) nutzen dieselben Maße.
- **Tiefenleiste:** Nach dem ersten Flug zu einer Struktur erscheint am rechten Bildrand eine schmale Leiste mit dem Weg: jeder Punkt ist eine angeflogene Stelle (Name und Zoom im Schild), das Dreieck die aktuelle Tiefe. Ein Klick auf einen Punkt springt zurück.
- **Expertenmodus** (Einstellungen → Entdecken, oder Menü): zeigt in den Schildern Fachangaben – Periode und Größe der Minibrots, Präperiode, Periode und Multiplikator der Spiralzentren (Misiurewicz-Punkte) mit der Drehung je Zoom × 10. Für das Entdecken ist er nicht nötig und standardmäßig aus.

**Neu in Welle 2** (alle auch im ☰ Menü → Entdecken und im Pfeil ▾ neben *Entdecken*):

- **Vielfalt-Galerie** (Knopf *Vielfalt*, Taste `G`, alle Fraktale): sucht ab der jetzigen Ansicht **viele verschiedene** schöne Stellen und zeigt sie als Galerie – Zeilen nach Art (Minibrot, Spirale, Julia-Form, Fäden, Beckengrenze), Spalten nach Tiefe (mit Zoomangaben ab der Startansicht). Die Suche läuft im Hintergrund (Aufgaben-Kasten mit *Abbrechen* und *Details*), Standard **60 s oder 150 Probebilder**; *Suchzeit* und *Bilder* lassen sich im Fenster einstellen. Über dem Gitter filtern *Symmetrie* (keine, 2-, 3-, 4-, 6-, 8-fach) und *Feinheit* (ruhig bis sehr fein). Mausüber zeigt Zoom, Wert, Symmetrie, Feinheit und den Weg dorthin („Start → Minibrot → Julia-Form“); **Klick fliegt hin**, der **Stern** oben rechts auf einem Bild speichert die Stelle unter **„Meine Fundorte“**, **Rechtsklick** zeigt alle Varianten eines Felds. *Weitersuchen* setzt die Suche mit den gefundenen Stellen fort, *Hier neu suchen* beginnt an der jetzigen Ansicht. Bei Mandelbrot und Multibrot nutzt die Galerie die Strukturwerkzeuge (Minibrot, Julia-Form, Formstufen, Spirale, Morph), bei allen anderen Fraktalen Hinein, Seitwärts und Heraus.
- **Autopilot** (Knopf *Autopilot*, Taste `A`, alle Fraktale): Fractalzoom fliegt selbst – Bild bewerten, ein spannendes Teilgebiet wählen, hinfliegen (in kleinen Schritten, jedes Bild scharf), wiederholen; bei Mandelbrot und Multibrot fliegt er auch gezielt zu Julia-Formen, Formstufen, Minibrots und Spiralen. Wird es leer, verrauscht oder drei Stationen lang nicht besser, geht er von selbst zurück und versucht ein anderes Ziel. Oben im Bild: **♥ Gefällt mir** (`L`, er sucht dann mehr Stellen wie diese), **Zurück** (Rücktaste, nicht hierhin – dieses Ziel meidet er), **Pause/Weiter** (Leertaste), Regler **ruhig ↔ abenteuerlich**, **Als Video speichern**, **Beenden** (Esc oder `A`). Bewegst du selbst, pausiert er. Flüge werden **nicht** automatisch gespeichert; der letzte Flug bleibt aber erhalten: *Als Video speichern* (auch im Menü „Letzten Flug als Video …“) öffnet den Video-Dialog mit dem Ende des Flugs als Ziel und seinem Startzoom als Start. Merken wie immer mit *Merken* (Strg+B).
- **Symmetrie aufbauen** (Taste `B`, Mandelbrot und Multibrot): baut Schritt für Schritt symmetrische Formen („Julia-Morphing“). In jeder Stufe zeigt Fractalzoom bis zu sechs **Vorschläge als Bilder** – jedes zeigt, wie es nach dem Schritt aussieht (die jetzige Form doppelt um eine neue Mitte, aus dem jetzigen Bild berechnet), der beste zuerst. Klick (oder `1`–`6`) fliegt hin, danach kommen die Vorschläge der nächsten Stufe. **n Schritte automatisch** (1–6) wählt die nächsten Stufen selbst. Jede Stufe geht etwa anderthalbmal so tief (im Zoom-Exponenten); in großer Tiefe dauert eine Stufe Sekunden bis Minuten (Fortschritt im Fenster). Esc oder `B` beendet.
- **Zielwahl in der Tiefe:** Liegt die Julia-Form eines Minibrots flacher als die jetzige Ansicht, zeigt die Zielwahl statt ihrer die nächste tiefere Stufe (*Form verdoppeln*, *vervierfachen*) – keine Karte zoomt mehr heraus.
- **Was ist hier?** findet jetzt auch in großer Tiefe die **großen Spiralen** des Bildes (vorher fast nur winzige).

Wie es funktioniert (kurz): Minibrots findet Fractalzoom über ihre Periode und Newton-Verfahren, Spiralzentren über „Misiurewicz-Domänen“. Die Tiefen der Zielwahl folgen der **Halbierungsregel**: Auf halbem Weg (im Zoom-Exponenten) zwischen der jetzigen Ansicht und dem Minibrot erscheint die jetzige Form doppelt, nach drei Vierteln vierfach. Einzelheiten: [entwurf/entdecken-v2.md](entwurf/entdecken-v2.md).

## 8. Ansicht (Reiter „Ansicht“)

- **Auflösung beim Erkunden:** 240p (426 × 240), 480p (854 × 480), 720p, 1080p, 1440p oder 4K. Kleiner ist flüssiger; 240p und 480p helfen auf langsamen Rechnern und in sehr großer Tiefe. Dieselbe Wahl gibt es oben in der Werkzeugleiste („720p ▾“) und im Menü.
- **Grenze der Rechengenauigkeit:** Fraktale ohne den Hinweis „unendlich tief zoombar“ werden direkt mit 64-Bit-Zahlen gerechnet (seit V2 tragen fast alle Fraktale und ihre Julia-Mengen den Hinweis, siehe §13). Ab etwa Zoom 10¹² reicht das nicht mehr, das Bild wird körnig. Dann erscheint oben im Bild ein Hinweis mit dem Knopf *Herauszoomen*.
- **Iterationen (Detailtiefe):**
  - *Automatisch* passt die Zahl der Rechenschritte an die Tiefe an. Wirken Ränder abgeschnitten, wird sie selbstständig erhöht.
  - Von Hand: Regler oder *Mehr Details* / *Schneller*.
- **Drehung:** Regler oder `Q`/`W`.

## 9. Bild speichern

**Bild speichern** (`Strg+S`) rechnet die aktuelle Stelle neu, in hoher Qualität:

- **Auflösung:** 240p bis 4K, unabhängig von der Auflösung beim Erkunden.
- **Kantenglättung:** 2×, 3× oder 4× rechnet mehr Bildpunkte und mittelt sie. Das ergibt weichere Kanten, kostet aber 4-, 9- bzw. 16-fache Zeit.
- **Farbtiefe:** 8 Bit (normal) oder 16 Bit (für Bildbearbeitung).
- Der Dialog schätzt **Dauer** und **Speicherbedarf** und warnt, wenn der Arbeitsspeicher knapp wird.
- Während des Rechnens kannst du weiter erkunden („Im Hintergrund weiter“) oder abbrechen. Das Bild rechnet und speichert auch bei minimiertem Fenster weiter; der Aufgaben-Kasten zeigt den Stand und danach *Öffnen* / *Ordner zeigen*.
- Ziel ist `Bilder\Fractalzoom`. Vorhandene Dateien werden nie überschrieben. Danach öffnet *Ordner öffnen* den Explorer.
- Im PNG stehen als Metadaten: Programm, Ort (JSON) und Farben (JSON).

## 10. Einstellungen

- **Farbschema** (dunkel/hell), **Größe der Bedienelemente**, **Sprache** (Automatisch, Deutsch, English; siehe Abschnitt 10b).
- **Rechenweg:** automatisch (Grafikkarte, wenn möglich) oder nur Prozessor.
- **Tiefzoom:** *Genau* (Standard) oder *Schnell (kleine Fehler möglich)*. *Schnell* rechnet in großer Tiefe mit vielen Rechenschritten etwa 2,5× so schnell, dafür können vereinzelt Bildpunkte falsch sein (ringförmige Fehler um Minibrote). Gilt auch für gespeicherte Bilder und Videos.
- **Innenerkennung:** *Automatisch* (Standard), *Ein* oder *Aus*. Schwarze Innenflächen (Punkte, die nie entkommen) werden früh erkannt, statt bis zur Höchstzahl der Iterationen gerechnet zu werden; in der Tiefe an und in Minibroten oft vielfach schneller, das Bild bleibt gleich. *Automatisch* schaltet sie ein, wenn die Bildmitte innen liegt, das vorige Bild Innenflächen hatte oder die Höchstzahl der Iterationen groß ist (ab 50.000). Die Statuszeile zeigt dann „Innen erkannt … %“. Gilt für Mandelbrot & Potenzen, Tricorn, Burning Ship & Verwandte.
- **Prozessor-Threads:** *automatisch* = alle logischen Prozessoren des Rechners (8, 16, 32 …, keine Obergrenze). Die Rechnung läuft mit etwas niedrigerer Priorität, damit die Oberfläche flüssig bleibt. Solange ein Referenzorbit läuft, nutzt die Bildpunkt-Rechnung entsprechend weniger Threads; wie viele der Orbit gerade nutzt, zeigt die Statuszeile beim Darüberfahren („Referenzorbit: n Threads“).
- **GPU-Zeitscheibe** (kleiner heißt flüssiger, größer heißt schneller fertig; für integrierte Grafik 8 ms).
- **Datenordner öffnen**, **Vorschaubilder neu erzeugen**, **Willkommenshinweis zeigen**.

Alle Einstellungen, der letzte Ort und die letzten Farben werden in `%APPDATA%\Fractalzoom` gespeichert und beim nächsten Start wiederhergestellt. Kaputte Dateien werden erkannt, beiseitegelegt (`*.defekt`) und durch Standardwerte ersetzt.

| Datei | Inhalt |
|---|---|
| `settings.json` | Einstellungen, letzter Ort, letzte Farben |
| `bookmarks.json`, `bookmarks\*.png` | Meine Fundorte und ihre Vorschaubilder |
| `cache\vorschau-*.png` | Vorschaubilder der Galerie (dürfen gelöscht werden) |
| `fractalzoom.log` | Protokoll: Warnungen, Fehler und Absturzberichte (bei mehr als 2 MB beim Start umbenannt in `fractalzoom.alt.log`) |

Stürzt Fractalzoom ab, erscheint ein Hinweis mit dem Pfad des Protokolls; dort stehen die Einzelheiten.

## 10a. Über Fractalzoom

Das **i-Symbol** oben rechts (oder *Über Fractalzoom* unten in der Hilfe) zeigt Programmname, Version, eine Kurzbeschreibung und die Quellen der Mathematik. **Lizenzhinweise öffnen** zeigt `THIRD-PARTY-NOTICES.html` im Browser: die Lizenztexte aller mitgelieferten Bibliotheken, der Icons und Schriften. Die Hinweise sind in die exe eingebettet; zum Anzeigen schreibt Fractalzoom sie als `THIRD-PARTY-NOTICES.html` in den Datenordner (`%APPDATA%\Fractalzoom`).

## 10b. Sprache der Oberfläche

Die Oberfläche gibt es auf **Deutsch** und **Englisch**. Diese Anleitung und die übrige Dokumentation sind deutsch.

- **Automatisch** (Standard): Fractalzoom richtet sich nach der Anzeigesprache von Windows – Deutsch bei jeder deutschen Anzeigesprache (`de-DE`, `de-AT`, `de-CH` …), sonst Englisch. Der Tooltip zeigt, welche Sprache Windows gerade meldet.
- **Deutsch** oder **English** in den *Einstellungen → Darstellung → Sprache* legt die Sprache fest. Das Umschalten wirkt **sofort**, ohne Neustart, und wird in `settings.json` gespeichert.
- Mit der Sprache wechselt auch die Schreibweise der Zahlen: Deutsch „1.234.567“, „2,5 s“, „Zoom 3,20 · 10¹⁵⁴“; Englisch „1,234,567“, „2.5 s“, „Zoom 3.20 × 10¹⁵⁴“. Die Zahlenfelder im Reiter „Farben“ und im Video-Dialog verstehen beim Eintippen Komma und Punkt.
- Mitgelieferte Orte haben deutsche und englische Namen und Beschreibungen. **Eigene Namen** (Meine Fundorte) werden nicht übersetzt.
- **Dateien bleiben sprachunabhängig:** Einstellungen, Fundorte, Ortsdateien, PNG-Metadaten und Skripte speichern feste Schlüssel (Formel-Schlüssel, deutsche Vorlagennamen, Menü-Aktionen), keine angezeigten Texte. Ein Bild oder Fundort aus der deutschen Oberfläche öffnet sich in der englischen genauso.
- Texte, die schon angezeigt werden (Meldungen, fertige Aufgaben im Aufgaben-Kasten), bleiben in der alten Sprache, bis sie neu entstehen.
- Für Entwickler: Begriffe und Stil der englischen Texte stehen im [Glossar](glossar-ui.md); wie neue Texte übersetzbar werden, steht in [`crates/fz-i18n/src/lib.rs`](../crates/fz-i18n/src/lib.rs).

## 11. Automatik für Tests (für Entwickler)

```
fractalzoom --script crates\fz-app\scripts\rundgang.json --out <ordner>
```

- Führt eine Liste von Aktionen aus: Fraktal, Ort, Zoomen, Verschieben, Reiter, Dialoge, Vorlagen, Auflösung, Fenstergröße, Minimieren, Export, Warten auf das fertige Bild, Bildschirmfoto.
- Schreibt Bildschirmfotos und ein Protokoll (`script-log.txt`) nach `<ordner>` und beendet sich danach.
- Nutzt einen frischen Datenordner `<ordner>\appdata`, damit die eigenen Einstellungen unberührt bleiben. `--data-dir` wählt einen anderen.
- **Sprache:** Die Umgebungsvariable `FZ_LANG=de` bzw. `FZ_LANG=en` legt die Sprache beim Start fest (vor der Einstellung und der Windows-Anzeigesprache); die Aktion `{"do": "settings", "language": "en"}` (`auto`, `de`, `en`) schaltet während des Laufs um. Alle Aktionen arbeiten mit festen Namen und funktionieren in beiden Sprachen gleich; nur Klicks an Fensterstellen (`screen_click`) hängen vom Layout und damit von der Textlänge ab.
- **Läuft im Hintergrund** (seit 2026-12-06): Das Fenster eines Skriptlaufs wird ohne Aktivierung geöffnet und hinter die anderen Fenster gelegt; es nimmt nie den Fokus, auch nicht beim Minimieren/Wiederherstellen (`minimize`) oder bei `window_size`. Man kann am selben Rechner ungestört weiterarbeiten. Bildschirmfotos (`screenshot`) kommen aus dem eigenen gerechneten Bild des Programms, nicht vom Bildschirm; sie gelingen also auch, wenn das Fenster verdeckt ist. Fällt ein Bild aus (z. B. weil die GPU gerade von einem anderen Programm belegt ist), fordert die Automatik es nach 1,5 s erneut an (Frist 15 s). Nur ein minimiertes Fenster malt nicht – Bildschirmfotos deshalb erst nach `minimize` mit `"value": false`. Der normale Start (ohne `--script`) öffnet das Fenster wie gewohnt im Vordergrund; `--bench`, `--vielfalt` und `--bilder` öffnen gar kein Fenster.
- Während eines Skripts werden echte Maus- und Zeiger-Ereignisse verworfen. Die Aktionen `mouse_wheel`, `mouse_drag`, `mouse_click` und `mouse_double_click` speisen stattdessen künstliche Ereignisse ein. So wird genau der Weg geprüft, den echte Mausbedienung nimmt, ohne die Maus des Nutzers zu bewegen.
- Beispiele liegen in `crates/fz-app/scripts/`:
  - `rundgang.json`: alle Reiter und Dialoge bei 1280×800
  - `erkunden.json`: Zoomen, Verschieben, Julia, Entdecken bei 1920×1080
  - `belastung.json`: Schnellzoom, extreme Orte, Minimieren, kleines Fenster, Export mit Abbruch
  - `orte.json`: alle Sehenswürdigkeiten
  - `farbtest.json`: Verteilungen im Vergleich
  - `formeln.json`: Formeln mit Reglern, Lesezeichen, Entdecken bei 1920×1080
  - `animation.json`: Zoom-Animation bei Doppel- und Rechtsklick
  - `maus.json`: Mausrad, Ziehen, Rahmen-Zoom, Doppelklick, Rechtsklick und Alt+Klick über die echte Eingabeschicht
  - `qa-*.json`: der QA-Durchgang ([messungen/v1-qa.md](messungen/v1-qa.md)), u. a. mit den Aktionen `key` (Tasten), `open_file`, `save_location`, `bookmark_rename`/`bookmark_delete`, `settings` und `frame_stats` (Bildzeiten des UI-Threads ins Protokoll)
  - `v2-*.json`: Paket P1 ([messungen/v2-p1-qa.md](messungen/v2-p1-qa.md)), mit den neuen Aktionen `task_status` (Stand der Hintergrundaufträge ins Protokoll), `task_dismiss_all`, `wait_video`, `screen_click`/`screen_hover` (Fensterkoordinaten, z. B. Menüs), `menu` (Menü-Aktion nach Namen), `places_all`, `show_c` und `log_location`
  - `v2-farben.json`: Paket P8, Reiter „Farben“ mit Stilen und allen Gruppen (dunkel/hell, 1280/1920, 150 %), Speichern in Fundort, Ortsdatei, PNG und Video. Neue Aktionen sind `color_groups` (alle Farbgruppen auf/zu), `screen_wheel` (Mausrad an einer Fensterstelle, z. B. Seitenleiste scrollen) und `menu` mit `"Stil:<schlüssel>"`.
  - `v2-entdecken.json`, `v2-entdecken-hell.json`: Paket P7 ([messungen/v2-entdecken-qa.md](messungen/v2-entdecken-qa.md)) mit den neuen Aktionen `what_is_here`, `open_feature`, `hover_feature`, `choose_target` (`julia`, `double`, `4`, `8`, `minibrot`), `double_at`, `double_stage`, `double_go`, `spiral`, `spiral_flight`, `interest_map`, `expert`, `hint_follow`, `discover_status`, `paste_text` (z. B. KFR-Text) und `minibrot` mit `choose` (`none` lässt die Zielwahl offen; ohne Angabe wird wie in V1 das Minibrot angeflogen).

  - `v2-entdecken2.json`, `v2-entdecken2-hell.json`: Entdecken Welle 2 ([messungen/v2-entdecken2-qa.md](messungen/v2-entdecken2-qa.md)) mit den Aktionen `vielfalt` (`seconds`, `evaluations`, `wait`), `vielfalt_resume`, `vielfalt_open`, `vielfalt_filter` (`symmetry`, `dimension`), `vielfalt_fly`/`vielfalt_save`/`vielfalt_variants` (`row` = Art 0–4, `col` = Tiefe 0–3), `vielfalt_export` (alle Stellen als PNG und `galerie.json`), `wait_vielfalt`, `autopilot` (`on`), `autopilot_like`, `autopilot_back`, `autopilot_pause`, `autopilot_adventure`, `autopilot_video`, `wait_autopilot` (`stations`), `morph` (`on`), `morph_choose` (`index`), `morph_auto` (`n`).
  - `v2-sprache.json`, `v2-sprache-groessen.json`: zweisprachige Oberfläche – Rundgang durch alle Reiter, Menüs, Dialoge und Entdecken-Werkzeuge bei 1280×800 sowie Fenstergrößen 1600 und 1920, hell/dunkel, 100/150 % und Umschalten der Sprache ohne Neustart; Aufruf mit `FZ_LANG=de` bzw. `FZ_LANG=en`. Englische Bildschirmfotos: [messungen/v2-i18n/](messungen/v2-i18n/).

Die Aktionen sind in [`script.rs`](../crates/fz-app/src/script.rs) beschrieben.

**Werkzeuge ohne Fenster** (Entdecken Welle 2, zum Finden und Prüfen von Orten):

```
fractalzoom --vielfalt <formel | ort.fzl | liste.json#n> --out <ordner> [--sekunden 60] [--bewertungen 150] [--samen 1] [--tief]
fractalzoom --bilder <liste.json> --out <ordner>
```

- `--vielfalt` rechnet die Vielfalt-Galerie ohne Fenster: Start ist die Gesamtansicht einer Formel (Schlüssel wie in Dateien, z. B. `tricorn`), eine Ortsdatei oder Eintrag n einer Ortsliste. `--tief` wählt die Eltern bevorzugt unter den tiefsten Stellen. Ergebnis: jede Stelle als PNG (240p), `galerie.json` (Einträge im Schema von `crates/fz-app/data/orte.json` mit Wert, Art und Weg) und `uebersicht.png` (alle Stellen in einem Bild).
- `--bilder` rendert jeden Eintrag einer Ortsliste (Schema `orte.json`) in 960 × 540 mit der Standardfärbung (bzw. der Farbvorlage des Eintrags) und schreibt die Bewertung ins Protokoll; dazu `uebersicht.png`.

## 12. Hinweise zu Drittkomponenten

Alle Lizenztexte stehen in `THIRD-PARTY-NOTICES.html` (im ZIP neben der exe und in die exe eingebettet; im Programm: *Über Fractalzoom* → *Lizenzhinweise öffnen*). Fractalzoom selbst steht wahlweise unter MIT oder Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`) und wird ohne Gewähr und ohne Support bereitgestellt.

| Komponente | Lizenz | Hinweis |
|---|---|---|
| Phosphor Icons (über `egui-phosphor`, MIT OR Apache-2.0) | MIT (Icons, <https://github.com/phosphor-icons/web>) | Die Icon-Schrift ist in die exe eingebettet. Ihr MIT-Lizenztext steht von Hand ergänzt in `THIRD-PARTY-NOTICES.html` (`tools/licenses/manual-notices.html`), da cargo-about nur die Crate-Lizenz sieht (K4, 7.2). |
| egui-Standardschriften (Ubuntu Light, Hack, Emoji-Icons) | OFL-1.1 / Ubuntu Font Licence | Nur Rückfall, falls Segoe UI fehlt. Siehe K4. |
| Segoe UI, Consolas | Windows-Systemschrift | Wird zur Laufzeit aus `C:\Windows\Fonts` geladen und **nicht** mitgeliefert. |
| rfd (Dateidialoge), windows-sys | MIT bzw. MIT/Apache-2.0 | – |

## 13. Bekannte Grenzen

- **Unendlich tief** zoomen lassen sich die Fraktale mit dem Hinweis „unendlich tief zoombar“. Seit V2 (P4) sind das fast alle, auch ihre Julia-Mengen: Mandelbrot & Potenzen, Burning Ship & Verwandte, Newton, Halley, Nova, Magnet, die transzendenten Formeln, Phoenix, Manowar, Spider, Fibonacci-Mandelbrot, Fibonacci-Celtic, Barnsley I–III, das Sierpiński-Dreieck und seit P4-C4 auch **Lyapunov**, Pol-Mandelbrot, Magnet-Potenz (ganzzahliges b) und Newton-Hybrid. Ohne Hinweis (Twist-Mandelbrot, Magnet-Potenz mit gebrochenem b) rechnet Fractalzoom direkt mit 64-Bit-Zahlen; ab etwa 10¹² wird das Bild körnig, ein Hinweis oben im Bild sagt das („Grenze der Rechengenauigkeit“).
- **Barnsley I und II** rechnen in der Tiefe nur auf dem Prozessor (an den Zweiggrenzen braucht das Bild mehrere Referenzpunkte), das **Sierpiński-Dreieck** exakt Bit für Bit. Das Dreieck ist vollkommen selbstähnlich: Jede Verdopplung zeigt dasselbe Muster. Es braucht etwa so viele Iterationen wie die Zweierpotenz des Zooms (bei 10³⁰⁰ etwa 1.000).
- **Lyapunov in der Tiefe:** Geordnete Gebiete (gelb) werden in der Tiefe glatt; dort sieht man nur noch die superstabilen Linien (dunkle Kanten, ihre Breite entspricht einem Bildpunkt). Chaotische Gebiete haben in der Tiefe überall fast denselben Lyapunov-Exponenten: Mit „Chaos färben“ (Reiter „Farben“, Standard an) erscheinen sie gleichmäßig bernsteinfarben mit leichtem Rauschen, ohne in Innenfarbe (schwarz). Benachbarte Punkte haben dort nach wenigen Schritten nichts mehr miteinander zu tun; das ist Mathematik, kein Rechenfehler. Mit der automatischen Iterationszahl wachsen die Iterationen in der Tiefe mit (Strukturen gibt es etwa bis 10^(−λ·N/50)). Die Tiefe von Lyapunov, Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid und gedrehten Faltungen rechnet der Prozessor (bei 720p und 10³⁰ einige Sekunden bis eine Minute, bei Lyapunov in 10⁶⁰ und tiefer mehrere Minuten).
- **Phoenix, Manowar, Spider, Barnsley:** In chaotischen Gebieten hängt das Ergebnis eines Bildpunkts von Stellen weit unter der Bildauflösung ab; solche Punkte werden markiert und mit weiteren Referenzpunkten nachgerechnet. Was dann noch unsicher ist, erscheint als Rauschen – das ist eine Eigenschaft der Formel, kein Rechenfehler.
- **Größte Tiefe:** Die Zoomgrenze ist weich bei 2²⁰ ≈ 10³¹⁵⁶⁵²; ab etwa 10⁵⁰⁰⁰ sagt ein Hinweis, wie lange ein Referenzpunkt dort etwa dauert. In sehr großer Tiefe dauert schon der erste Rechenschritt (Referenz) Sekunden bis Minuten; die Oberfläche bleibt bedienbar, und jeder Schritt lässt sich durch Weiterzoomen oder `Pos1` abbrechen. Seit V2 (P5) rechnet die Grafikkarte bei langen Referenzen schon mit dem fertigen Teil der Referenz (Mandelbrot & Verwandte); ein Bild, dessen Bildpunkte alle bis zum Ende der Referenz laufen, erscheint trotzdem erst mit ihrem Ende.
- **Zoomvideos in die Tiefe** kosten pro Verdopplung des Zooms ein Schlüsselbild: Bis 10²⁰ dauert ein 720p-Video etwa 25 s, bis 10¹⁰⁰ einige Minuten.
- Bei **Julia-Mengen transzendenter Formeln** (Sinus, Exponential, Kosinus hyperbolicus, Magnet) können Grafikkarte und Prozessor in chaotischen Bereichen leicht verschiedene Bilder liefern (Rechengenauigkeit).
- **DirectX 12** (nur wenn Vulkan fehlt oder `FZ_BACKEND=dx12`): Die transzendenten Formeln (Sinus, cosh, Exponential, Potenzturm, Glynn, Newton sin, Collatz) rechnen in der Tiefe auf dem Prozessor, weil der DirectX-Shader-Übersetzer ihren Grafikkarten-Code abweist. Alles andere läuft auch unter DirectX 12 auf der Grafikkarte.

## 14. Zoomvideo

**Video** in der Werkzeugleiste (neben *Bild speichern*) erstellt ein Video, das von weit draußen bis genau zur aktuellen Stelle hineinfliegt – oder umgekehrt heraus. Die aktuelle Ansicht ist das Ziel der Fahrt.

- **Start:** *Gesamtansicht* (das ganze Fraktal) oder *Eigener Zoom* (z. B. erst ab 10⁵).
- **Richtung:** *Hineinzoomen* (Übersicht → Ziel) oder *Herauszoomen* (Ziel → Übersicht; dieselben Bilder rückwärts, gleiche Rechenzeit).
- **Farbanimation:** *Farben laufen lassen (mitrendern)* lässt die Farben während des Videos durch den Verlauf wandern, wie „Farben laufen lassen“ im Reiter „Farben“ (ist es dort an, ist es hier vorgewählt; Tempo einstellbar, „je Sekunde“ = Anteil des Verlaufs). Bildgenau und wiederholbar, auch rückwärts und als PNG-Folge. Jedes Videobild wird dafür auf der Grafikkarte neu gefärbt (720p: etwa 20–30 ms je Bild, kaum mehr als ein Video mit ruhigen Farben); im CPU-Modus dauert es deutlich länger (etwa 0,1 s je 720p-Bild).
- **Ruhiges Leuchten:** Nutzt die Färbung Leuchten, Kantenbetonung oder Relief mit Tiefenausgleich unter 100 % (z. B. der Stil „Neon-Filament“), färbt das Video jedes Videobild im passenden Maßstab. Leuchtfäden und Kanten behalten so durch die ganze Fahrt ihre Breite und „pumpen“ nicht mehr bei jeder Verdopplung des Zooms. Der Dialog zeigt dann einen Hinweis; es kostet so viel wie die Farbanimation.
- **Streifen** (Stripe-Färbung, z. B. Stil „Seidenstreifen“) erscheinen auch im Video.
- **Länge:** 2 s bis 10 min. Der Dialog zeigt das Tempo („Faktor 10 alle 1,5 s“) und warnt, wenn der Flug zu schnell wird. *Sanft anfahren und abbremsen* beschleunigt am Anfang und bremst am Ende weich.
- **Bildrate:** 30 oder 60 Bilder/s. **Auflösung:** 240p bis 4K.
- **Format:**
  - *MP4 (H.264)* über Windows Media Foundation: Die Grafikkarte kodiert, wenn möglich, sonst Windows selbst. Qualität *gut*, *sehr gut* oder *maximal* (Bitrate steht im Tooltip). Klappt das nicht (z. B. Windows-N-Edition ohne Media Feature Pack), speichert Fractalzoom automatisch eine PNG-Bildfolge und sagt Bescheid.
  - *PNG-Bildfolge:* ein verlustfreies Bild pro Videobild (`bild_00001.png …`) in einem eigenen Ordner, dazu `LIESMICH.txt` mit Bildrate und einer ffmpeg-Zeile zum Zusammenfügen.
  - *MP4 über ffmpeg:* erscheint nur, wenn ein selbst installiertes `ffmpeg.exe` im `PATH` liegt. Fractalzoom liefert ffmpeg nicht mit. Unter *Zusätzliche Optionen* lassen sich eigene Encoder-Optionen angeben (z. B. `-c:v libx265`).
- **Farben:**
  - *Gleichmäßig* (empfohlen): Die Farben bleiben während der ganzen Fahrt ruhig, und jede Tiefe ist etwa so farbig wie die aktuelle Ansicht.
  - *Wie in der Ansicht:* genau die Verteilung aus dem Reiter „Farben“, aber mit festem Startwert für das ganze Video. Bei „Logarithmisch“ und „Wurzel“ können tiefe Stellen dabei eintönig werden.
  - Verlauf, Phase und Innenfarbe kommen in beiden Fällen aus dem Reiter „Farben“.
- Der Dialog schätzt **Dauer**, **Dateigröße** und Speicherbedarf. Während der Arbeit zeigt er die Einstellungen **des laufenden Videos** (nicht die der aktuellen Ansicht), die Phase (*Farben festlegen*, *Schlüsselbilder und Videobilder*, *Video abschließen*), die Restzeit und den Encoder. Du kannst weiter erkunden (*Im Hintergrund weiter*; der Fortschritt steht im Aufgaben-Kasten und in der Statuszeile), das Fenster minimieren oder abbrechen. Beim Abbrechen werden angefangene Dateien gelöscht.
- Ziel ist `Videos\Fractalzoom`. Vorhandene Dateien werden nie überschrieben. Danach öffnen *Ordner öffnen* bzw. *Abspielen* das Ergebnis.
- **So funktioniert es:** Für jede Verdopplung des Zooms wird ein **Schlüsselbild** in doppelter Videoauflösung gerechnet. Flache Schlüsselbilder rechnen mit weniger Iterationen als das tiefe Ziel (dieselbe Regel wie die automatischen Iterationen, nachgeprüft an einer kleinen Vorschau) – sonst bräuchte schon das erste Bild eines sehr tiefen Videos Stunden. Bei einer Fahrt bis 10¹⁰⁰ sind das 333 Schlüsselbilder. Die Videobilder entstehen durch weiches Überblenden und Verkleinern zweier benachbarter Schlüsselbilder. Deshalb kostet eine längere Dauer kaum Rechenzeit, eine größere Tiefe dagegen schon. Ab 1080p rechnet Fractalzoom von jedem Schlüsselbild (außer dem Ziel) die Mitte größtenteils nicht, sondern übernimmt sie aus den nächsten, tieferen Schlüsselbildern (**Ring-Schlüsselbilder**, etwa 18 % weniger Bildpunkte, Schlüsselbilder 10–24 % schneller). Einzelheiten: [ADR 003](entscheidungen/003-video-schluesselbilder.md), [engine.md §18](spec/engine.md).
- **Automatik:** Aktion `{"do": "video", "file": "zoom.mp4", "resolution": "720p", "fps": 30, "duration_s": 4, "format": "mp4"}`. Weitere Felder: `start_zoom_log10`, `quality` (`gut`, `sehr gut`, `maximal`), `colors` (`uniform`, `view`), `direction` (`in`, `out`), `color_animation` (Tempo, z. B. `0.05`) und `wait`. Dazu gibt es `cancel_video` und `wait_video`. Die Aktion `export` (Bild speichern) nimmt Größe und Kantenglättung nur aus der Aktion – `resolution` oder `width` und `height`, `supersample` (Standard 1), `sixteen_bit` – und nie aus den gespeicherten Werten des Dialogs; der Dialog bleibt zu, `timeout_ms` setzt die Frist für `wait` (Standard 110 s).
- Lizenzhinweis: H.264-Videos, die kostenlos im Internet gezeigt werden, sind gebührenfrei. Für kostenpflichtige Inhalte gelten die Regeln des Patentpools (K4).
