# Funktionsvergleich: Kalles Fraktaler ↔ Fractalzoom

- **Stand:** 2026-12-04 (Paket P7, Zusatzauftrag des Nutzers: „Kannst du das Interface von Kalles Fraktaler analysieren, was es alles für Funktionalitäten gibt, und ob es welche gibt, die für uns interessant wären.“)
- **Grundlage:**
  - Das öffentliche Handbuch **Kalles Fraktaler 2+ (Linie 2.15.x)**, <https://mathr.co.uk/kf/manual.html>, mit Menüs, Dialogen, Änderungsprotokoll, Kommandozeile und EXR-Kanälen.
  - Wikibooks *Fractals/kallesfraktaler*.
  - Forenbeiträge und Tutorials (Quellen in [entdecken-v2.md](entdecken-v2.md)).
  - Für KF 2.11 (2016) der KF2-Abschnitt der frühen Vorgänger-Analyse (nicht veröffentlicht): Menüs und Dialoge aus der exe.
  - **Kein Quellcode gelesen.** Der F3-Teil der Vorgänger-Analyse ist keine Grundlage.
- **Spalte „haben wir?“:**
  - **V1:** im Programm vorhanden;
  - **P1–P8:** in Arbeit oder geplant im V2-Paket. Dabei: P1 Oberfläche, P2/P4 Tiefzoom aller Formeln, P3/P5 Innenerkennung, BLA für Betragsformeln, Exp-Map, Stripes, MAP-Elites, Baukasten, Streaming-Referenz und SIMD; P6 Community-Orte, P7 Entdecken, P8 Färbequalität;
  - **nein.**
- **Empfehlung:** **übernehmen** / **anders, besser lösen** / **nicht nötig**.

Die KF-Menüs (2.15): **File, Fraktal, View, Navigation, Advanced, About**. Dazu kommen die Dialoge Formula (Strg+F), Hybrid (Strg+H), Bailout (Strg+B), Colors (Strg+C), OpenGL/GLSL (Strg+G), Newton-Raphson (Strg+D), Information (Strg+I), Location, Transformation, Set window and image size, Number types, Perturbation/SA tuning und Settings.

---

## 1. Dateien, Orte, Austausch

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| Ortsdatei **.kfr** (Open, Save, Save as) | Text mit Re, Im (Dezimal), Zoom, Iterationen, Drehung/Skew, Formel und Farben | V1: `.fzl` (JSON) mit Ort und Farben | **übernehmen: KFR-Import**, kein Export | Viele Community-Orte gibt es nur als KFR-Text (P6). Der Import ist klein (S), weil Schlüssel und Zoom-Konvention einfach umzurechnen sind |
| Ort in **PNG/JPEG/TIFF-Kommentar**, Öffnen aus Bildern | Bilder tragen ihren Ort | V1 (PNG) | – | gleichwertig |
| **Copy/Paste** des Orts (Strg+X/V) | Ort als Text in die Zwischenablage | V1 (JSON, Strg+C/V) | erweitern: Einfügen erkennt auch KFR-Text | wie oben, S |
| Palette **.kfp** (Open/Save palette, Drag & Drop auf Farbdialog) | Farbverlauf getrennt speichern | V1: Verläufe als Vorlagen und im Ort; kein eigenes Dateiformat | **übernehmen**: Verlauf exportieren/importieren (eigenes JSON) | Austausch und Sammlung schöner Verläufe (A3), S |
| Einstellungen **.kfs** (Open/Save Settings) | Bildgröße, Qualität, Vorgaben als Datei, auch für die Kommandozeile | V1: `settings.json` automatisch | nicht nötig | Einstellungen liegen automatisch im Profil; für Stapelbetrieb siehe §10 |
| Iterationskarte **.kfb** (Open map) und **EXR** mit Kanälen N, NF, T, DEX/DEY, RGB (half) | Rohdaten speichern, später umfärben, mit Fremdwerkzeugen nachbearbeiten | nein (Umfärben live ohne Datei) | **anders lösen (später, S–M):** Rohdaten-Export als EXR (N, NF, DE) für Profis | Umfärben brauchen wir dafür nicht (live). Nützlich für Compositing und Video-Werkzeuge; Lizenzprüfung der EXR-Bibliothek nach R4 |
| 'Open' resets default parameters, 'Save' overwrites existing file | Verhalten beim Laden/Speichern | V1: eigene feste Regeln | nicht nötig | Schalter für Sonderfälle verwirren Laien |
| Check for update | Online nach neuer Version suchen | nein | später (M7/Installer) | erst mit Veröffentlichungsweg sinnvoll |

## 2. Navigation und Ansicht

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| Zoom mit Rad, ±, Bild auf/ab, Strg+Klick rein, Rechtsklick raus, **Zoom size** (Faktor je Klick, Strg+4) | Grundnavigation | V1: Rad mit Sofortvorschau, Ziehen, Doppelklick, Rahmen | – | V1 ist flüssiger (Vorschau, Reprojektion) |
| **Animate zoom** | Zoomschritte animiert | V1 (Zoom-Animation) | – | – |
| **Location**-Dialog | Koordinaten und Zoom von Hand eingeben | V1: Positionsfeld mit Kopieren/Einfügen | prüfen (P1): direkte Eingabe von Re/Im/Zoom | für Forenorte praktisch, S |
| **Transformation** (Drehen und Zoomen mit linker Maustaste, **Scheren** mit rechter), „imaginary axis points up“ | 2×2-Ansichtsmatrix | V1: Drehung; kein Scheren | **übernehmen** zusammen mit Entzerren (P7 Werkzeug 9, ADR) | Burning Ship und Co. sind oft gestreckt. Scheren von Hand nur als Expertenfunktion |
| **Auto skew (escape)** | Entzerren über die Ableitungen am Mittelpixel | nein | **übernehmen** (P7, M–L) | für Betragsformeln der wichtigste Komfortgewinn, siehe entdecken-v2 §3.7 |
| Reset Transformation (Strg+Shift+K/T) | Scherung/Drehung zurücksetzen | V1 (Drehung zurück) | mit Entzerren | – |
| **Set window and image size**, Arbitrary size | Seitenverhältnis, Bildhöhe, Supersampling, Fensterskalierung | V1: 720p–4K ein Klick; P1: 240p/480p | anders: zusätzlich freie Seitenverhältnisse für Export (P1, S) | A6/A7 verlangen Einfachheit. Freie Formate (Hochformat, Banner) gelegentlich gewünscht |
| **Shrink quality** (Fast/Default/Good/sRGB) | Qualität der Verkleinerung bei Supersampling | V1: Mittelung im linearen Licht | – | V1 ist schon „sRGB-korrekt“ |
| **Undo/Redo** (Strg+Z/Y), Reset | Verlauf, Gesamtansicht | V1 (Zurück/Vor, Gesamtansicht) | – | – |
| **Mirror** | Bild an der x-Achse spiegeln | nein | nicht nötig | Spielerei. Über Drehung um 180° bzw. Konjugation fast gleich |
| **Show crosshair window** | Lupe am Mauszeiger für Pixelwahl | nein | nicht nötig | Unsere Klick-Werkzeuge suchen selbst im Umkreis (Ringanzeige) |

## 3. Newton-Raphson-Zoom und Entdecker-Werkzeuge

Details und Mathematik in [entdecken-v2.md §1](entdecken-v2.md). Kurzfassung:

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| NR-Zoom: Period (Ball/Box), Center, Size | Minibrot finden, zentrieren, Zoom aus Größe | V1 „Zum nächsten Minibrot“ (Ball) | – | gleichwertig, bei uns ohne Zeitgrenze (P1/N5) |
| NR-Zoom: **Skew** | Entzerren am Minibrot | nein | **übernehmen** (P7) | Betragsformeln |
| Modi **Minibrot relativ/absolut, Atom Domain**, Size factor | Zoom auf Bruchteile der Minibrot-Tiefe (Verdopplung, Julia-Form) | nein | **übernehmen, besser:** benannte Ziele mit Vorschaukarten („Julia-Form“, „Form verdoppeln“) | wichtigstes Werkzeug der Video-Macher, für Laien als Zahl unbrauchbar |
| Save progress | Zwischenstände als KFR | nein | nicht nötig | Jobs sind abbrechbar, Ergebnisse landen im Verlauf |
| **Find Minibrot**, Non exact find Minibrot | automatisch ins Musterzentrum zoomen | V1 (direkt per Newton) | anders: Autopilot (P7) statt „non exact“ | – |
| **Center cursor** | Cursor ins Musterzentrum | nein | übernehmen im Strukturfinder („Mitte der Form“) | P7 |
| **Find highest iteration** | Cursor auf das tiefste Pixel | intern (Referenzwahl) | nicht als Knopf | Strukturfinder ist aussagekräftiger |
| **Show Inflection** | Schalter ohne Erklärung im Handbuch | nein | **übernehmen** als Vorschau „Form verdoppeln“ | Inflection-Abbildung c ↦ f + (c − f)² (Deutung unbelegt) |
| – (KF hat es nicht) | Spiralzentren, Strukturfinder, Autopilot, Interessant-Karte, Vorschläge | V1: Vorschläge; P7 | **unser Vorsprung** | siehe entdecken-v2 §4 |

## 4. Formeln und Hybrid-Designer

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| **Formelliste** (≈ 100 Typen): Mandelbrot, Burning Ship, Buffalo, Celtic, Mandelbar, Perpendicular-, Quasi-, Partial-, Cubic/4th/5th-Varianten, SimonBrot, TheRedshiftRider 1–9, General Quadratic, Mothbrot, HPDZ Buffalo, Omnibrot, Hidden Mandelbrot, Polarbrot, Mandelbrot Variation 1–5, Exponential, Cosbrot, Sinbrot, Talis, Newton/Nova/Halley/Schröder/Householder-Nova | Fraktalarten mit Tiefzoom | V1: 41 Formeln, 15 unendlich tief; P2/P4: alle tief | **anders:** Varianten über den Formel-Baukasten (P3/P5) statt Einzelformeln | KF schreibt jede Formel von Hand. Ein Baukasten deckt die Abs-/Spiegel-Varianten systematisch ab (A8) |
| Formel-Dialog: **Power, Seed, Factor A** | Exponent, Startwert z₀, Formelfaktor | V1: Parameter-Schieberegler je Formel | – | gleichwertig, bei uns mit Namen statt „Factor A“ |
| **Hybrid Formula** (Strg+H): Gruppen, Zeilen, Operatoren (+, ×, ÷), From/To Hybrid | Formeln aus Bausteinen, abwechselnd iteriert | nein | **übernehmen** als Formel-Baukasten (P3 Entwurf, P5) | Expertenmodus. Für Laien Vorschaubilder statt Operatoren (A4) |
| **Derivatives** (Schalter) | Ableitungen für analytische DE und Slopes | V1: DE automatisch, wenn die Färbung sie braucht | – | Bei uns kein Schalter nötig |
| **Bailout**-Dialog: Iterationen, Escape radius, Smooth method (auch Low bailout), Bailout Re/Im-Faktoren, Norm power (p-Norm) | Fluchtbedingung formen | V1: automatische Iterationen, fester Radius je Formel | anders: p-Norm und Faktoren als Expertenregler im Baukasten (P5, S) | Die p-Norm ändert die Bänder künstlerisch. Für Laien unnötig |
| Julia-Modus über Seed | Julia-Menge zu c | V1: Julia-Modus, Alt+Klick | – | V1 ist bequemer. P1 (N12) zeigt, wo c in M liegt |

## 5. Rechenweg: Zahlentypen, Näherungen, Geschwindigkeit

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| **Number Type Selection** (double, long double, floatexp, single, rescaled, scaled …) | erlaubte Zahlentypen von Hand wählen | V1: automatische Leiter (f32, f32+Exponent, f64, floatexp, DFexp) auf GPU/CPU | nicht nötig | Automatik ist besser (ADR 002) |
| **Series approximation**: Terme, Toleranzen, automatische Terme, „No SA“, rescaled SA | Iterationen überspringen | V1: BLA (ohne Parameter), Einstellung „Genau/Schnell“ | nicht nötig | BLA ersetzt SA, ohne Feineinstellung (ADR 004) |
| **NanoMB1/NanoMB2** (Biseries, nur Potenz 2), Interior checking (NanoMB) | ganze Perioden um ein Minibrot überspringen | nein; Innenerkennung P3/P5 | prüfen (P3): Periodensprung bei Kern-Referenz | Nur in extremer Tiefe relevant. Innenerkennung ist bei P3 geplant |
| **Reuse reference**, No reuse center | Referenz zwischen Zooms behalten | V1: automatische Wiederverwendung | – | – |
| **Guessing** | gleiche Nachbarn interpolieren (Innenflächen schneller) | nein | anders: Innenerkennung (P3/P5) | Raten kann Details verschlucken; Innenerkennung ist exakt |
| **SIMD vector/chunk size**, **Threads per CPU**, Multi-threaded reference, Half-float buffer, MT-EXR | Leistungseinstellungen | V1: Threads einstellbar, GPU-Rechnung; P1: alle Kerne; P3: SIMD, mehr Referenz-Threads | anders: automatisch, keine Regler | Laien wählen keine SIMD-Breiten |
| **OpenCL**-Geräteauswahl | GPU/CPU-Gerät wählen | V1: wgpu (Vulkan/DX12), Gerätewahl, CPU-Rückfall | – | V1 ist moderner und robuster |
| **Presets** (Fast/Best) | Qualitätsvorgaben | V1: „Tiefzoom genau/schnell“ | – | gleichwertig |

## 6. Glitches und Referenzen

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| **Auto solve glitches**, Reference selection method, Max references (10 000), Glitch tolerance, Derivative glitch test | Glitches erkennen und mit Zusatzreferenzen neu rechnen | nicht nötig | **nicht nötig** | Rebasing: Mit einer Referenz entstehen keine Glitches (V1, [herleitung](../herleitung/perturbation-rebasing.md)) |
| Set main reference, **Add reference (Color)**, Find center of glitch, Solve glitch with near pixel method, Ignore isolated small glitches, Show glitches | Glitch-Reparatur von Hand | nein | **nicht nötig** | wie oben |
| Reference strict zero | strengere Prüfung für Burning Ship an der „Nadel“ | nein | prüfen (P2/P4) | Betragsformeln an Achsen: der bekannte V1-Achsenfehler über 1e320 |
| Show iterations, Show smooth transition colors | Diagnoseansichten | teilweise (Log, Statuszeile) | später als „Diagnose“-Ansicht (S) | für Entwickler und QA nützlich, für Laien nicht |
| **Examine zoom sequence** (Glitches je Videobild nachbessern) | Nachbearbeitung von Zoomfolgen | nein | **nicht nötig** | ohne Glitches überflüssig. Das Handbuch nennt die Funktion selbst „probably broken“ |

## 7. Färbung

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| **Key colors** (1–1024), Expand double/all, Double, Merge, Show index | Palette aus Schlüsselfarben bearbeiten | V1: Verlaufseditor mit ziehbaren Punkten (Oklab) | – | V1 ist anschaulicher (A3) |
| **Random** (Seed), More/Less contrast | Zufallspalette, Kontrast | V1: Zufallsverlauf; Kontrast P8 | – | – |
| **Divide iteration**, **Color offset** | Dichte und Phase | V1 (Dichte, Phase) | – | – |
| **Smooth / Inverse smooth color transition** | weicher Übergang zwischen Farben | V1 (Kantenhärte, Bänder) | – | – |
| **Transfer functions**: linear, Quadrat-/Kubik-/Vierte Wurzel, Logarithmus, LogLog, ATan, Stretched (Min/Max), Distance-Varianten, DE + Standard | Iterationszahl → Farbposition | V1: automatisch (Histogramm), log, Wurzel, linear | **übernehmen (S):** Kubik-/vierte Wurzel, LogLog, ATan als zusätzliche Verteilungen (P8) | billige Vielfalt; „Stretched“ entspricht etwa unserer Automatik |
| **Show slopes** (Vergrößerung, Stärke) | 3D-Relief aus der Iterationszahl | P8 (Relief in Arbeit) | übernehmen (P8) | großer Bildgewinn |
| **Distance estimation**: Traditional, Forward/Central 3×3, Roberts 2×2, Least Squares, Laplacian, Analytic | DE aus Nachbarpixeln oder analytisch | V1: analytische DE (Kantenbetonung); P8: DE-Leuchten | nicht nötig (Bildschirm-DE) | Die analytische DE ist genauer; Nachbar-DE ist nur ein Notbehelf |
| **Palette waves** (Sinus auf R, G, B, Hell/Dunkel, Perioden, „prime“, Seed) | prozedurale Paletten | V1: 20 Vorlagen + Zufall | anders (S): „Wellen-Verlauf“ als Vorlagengenerator im Editor | Ergebnis landet als normaler Verlauf im Editor, bleibt also bearbeitbar |
| **Infinite waves** (Wellen auf Farbton, Sättigung, Helligkeit) | mehrere Farbperioden überlagert | nein | übernehmen als Option „Mehrfach-Perioden“ (P8, S) | gut in großen Iterationsbereichen der Tiefe |
| **Texture** (Bild als Hintergrund, durch Slopes verzerrt) | Bildtextur | nein | nicht nötig (vorerst) | Nische, Lizenzfragen bei Nutzertexturen gering, aber wenig Nutzen |
| **Phase (T-Kanal)** = Winkel des ersten entkommenen z; „Tri.Ineq.Avg.“ (OpenCL) | Winkel- und Mittelungsfärbung | nein | **nicht übernehmen / Patentprüfung** | Winkelfärbung ist wegen der US-Patente 7,805,481 / 8,484,264 ausgeschlossen ([K4 §9.4](../messungen/k4-lizenzen.md)). Stripe-Mittelung plant P3 getrennt (mit Prüfung) |
| **OpenGL/GLSL-Färbeeditor** (Strg+G, eigene Shader, float49) | Färbung als vom Nutzer geschriebener Shader | nein | nicht nötig (Laien); evtl. Expertenmodus später | A4: Färbung über Regler; Shader-Programmierung ist Expertensache |
| Colour cycling, Multiwave | laut Handbuch TODO (nicht vorhanden) | V1: Farbanimation | – | V1 ist hier voraus |
| sRGB-Ausgabe | gammakorrekt | V1 (Oklab, lineares Licht) | – | – |

## 8. Kantenglättung, Bild, Export

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| **Jitter** (Seed, Scale, Gaussian) | Pixelversatz; Bilder mit verschiedenen Seeds lassen sich stapeln | V1: 1–4× Supersampling, linear gemittelt | **übernehmen (S–M):** progressive Kantenglättung mit Jitter (Bild wird mit der Zeit glatter) | glatter als festes Raster bei gleicher Pixelzahl; passt zu „erst schnell, dann schön“ |
| Speichern als **PNG, JPEG, TIFF (auch unkomprimiert), EXR** | Bildformate | V1: PNG 8/16 Bit | JPEG (S) für kleine Dateien; EXR siehe §1 | JPEG zum Teilen. TIFF ist bei 16-Bit-PNG nicht nötig |
| **Supersampling** im Größendialog | höhere interne Auflösung | V1 (1–4×) | – | – |
| **kf-tile.exe** (Kachel-Rendern sehr großer Bilder) | Riesenbilder in Kacheln | nein | später (M): „Großes Bild“ (z. B. 16K) über Kacheln | Druck und Poster. Unser Rohbild ist kachelfähig |

## 9. Video und Zoomfolgen

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| **Store zoom-out images** (Faktor = Zoom size, Bilder + KFB/EXR je Schritt bis Tiefe < 1) | Schlüsselbilder für Videos rückwärts rechnen | V1: Video-Dialog mit Schlüsselbildern, MP4/PNG/ffmpeg | – | V1 baut das Video selbst; KF braucht Fremdwerkzeuge |
| **Resume zoom sequence** | abgebrochene Folge fortsetzen | nein | übernehmen (P1, S–M): Video-Job fortsetzen | lange Videos über Stunden |
| **Exponential Map** (breites Format, für zoomasm) | log-polare Streifen statt Einzelbilder | nein; ADR 003; P3 entwirft sie | übernehmen (P3/P5) | ≈ 24× weniger Pixel |
| Fremdwerkzeuge: zoomasm, KF Movie Maker, After-Effects-Plugin (Maths Town), SeryZone Map Visualizer / Fractal Video Maker, Zoom-Interpolatoren | Video aus Schlüsselbildern bauen | V1 eingebaut | – | Alles in einem Programm ist für Laien entscheidend |
| Zoom-Richtung | KF-Folgen laufen rückwärts (heraus) | P1: Video vorwärts und rückwärts (N3) | – | – |

## 10. Kommandozeile, Stapel, Einstellungen

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| `-l` Ort, `-s` Einstellungen, `-c` Palette, `-o` Karte laden; `-p/-j/-t/-x/-m` PNG/JPEG/TIFF/EXR/Karte speichern; `-z N` Zoomfolge; `--save-kfr`; `--log`; nicht interaktiv beim Speichern | Rendern ohne Oberfläche, Stapelbetrieb | V1: `--script`, `--out`, `--data-dir`, `--bench`, Datei als Argument | **übernehmen (S):** einfache Rendern-Optionen, z. B. `fractalzoom ort.fzl --png bild.png --size 3840x2160` | Stapelbetrieb, Serverläufe, Tests. Das Skript-System gibt es schon, es fehlen nur Kurzformen |
| Settings-Dateien (.kfs) | siehe §1 | V1 automatisch | nicht nötig | – |

## 11. Information, Hilfe

| Funktion | Was sie tut | haben wir? | Empfehlung | Begründung |
|---|---|---|---|---|
| **Information** (Strg+I): min/max Iterationen, SA-Iterationen und -Terme, Rechnungen/s | Rechenstatistik | V1: Statuszeile (Zustand, Zoom, Iterationen, Mausposition, Rechenweg) | erweitern (S): „Details“-Klappe mit Referenzlänge, BLA-Sprüngen, Zeit | hilft bei Fehlermeldungen und Leistungsfragen |
| Statusleiste (D % fertig, G % geraten, R % Referenz, A % übersprungen) | Fortschritt | V1 (P1: dicker Fortschrittsbalken mit %) | – | – |
| About, Handbuch (Web) | Hilfe | V1: F1-Hilfe, Willkommenshinweis, Über-Dialog | – | – |

---

## 12. Für uns interessant: priorisierte Liste

| Rang | Funktion (aus KF) | Unsere Umsetzung | Paket | Aufwand |
|---|---|---|---|---|
| 1 | NR-Zoom-Modi (relativ/absolut/Atom-Domäne) | benannte Ziele „Julia-Form · Form verdoppeln · Minibrot“ mit Vorschaukarten | P7 | S |
| 2 | Show Inflection | Sofort-Vorschau im Werkzeug „Form verdoppeln“ | P7 | M |
| 3 | Skew am Minibrot + Auto skew (escape) | „Gerade rücken“ für Burning Ship & Co. (2×2-Ansichtsmatrix, ADR) | P7 + P4 | M–L |
| 4 | Hybrid-Designer | Formel-Baukasten (Expertenmodus) | P3/P5 | L |
| 5 | Show slopes, Infinite waves, weitere Transferfunktionen | Relief, Mehrfach-Perioden, Kubik-/vierte Wurzel, LogLog, ATan | P8 | S–M |
| 6 | Exponential Map, Resume zoom sequence | Exp-Map-Video, Video-Job fortsetzen | P3/P5, P1 | M |
| 7 | KFR-Austausch (Copy/Paste, Dateien) | KFR-Import beim Einfügen und Öffnen (**umgesetzt in P7**, 2026-12-05) | P6/P1 | S |
| 8 | Jitter | progressive Kantenglättung | P8 oder P1 | S–M |
| 9 | Kommandozeile `-l … -p …` | Kurzformen für Rendern ohne Oberfläche | P1 | S |
| 10 | EXR-Rohdaten, kf-tile | Rohdaten-Export für Profis, Riesenbilder in Kacheln | später | M |
| 11 | Center cursor, Find Minibrot | Strukturfinder „Was ist hier?“, Autopilot | P7 | M |
| 12 | Bailout-p-Norm, Re/Im-Faktoren | Expertenregler im Baukasten | P5 | S |

**Bewusst nicht übernommen:**
- die ganze Glitch-Maschinerie (Rebasing macht sie überflüssig);
- SA-, Zahlentyp- und SIMD-Regler (Automatik);
- Phase/T-Kanal und Winkelfärbung (Patente, K4 §9.4);
- GLSL-Editor, Texturen, Fadenkreuz-Lupe, Mirror, Save Progress.
