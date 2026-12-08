# Orte aus der Community: Quellen, Umrechnung, Prüfung

- **Stand:** 2026-12-05
- **Paket:** P6 der [Roadmap V2](../roadmap-v2.md), Wunsch N11 („keine kaum vergrößerten Standardorte, sondern tiefe Orte aus Foren, Galerien und Blogs, mit Quellenangabe“).
- **Daten:** [`orte-community.json`](orte-community.json) enthält die geprüften Orte. [`orte-spaeter.json`](orte-spaeter.json) enthält Orte, die das Programm heute noch nicht darstellen kann (zu tief für den Julia-Modus oder die Standard-Formeln, zu viele Iterationen). Sie sollen nach P4 noch einmal geprüft werden.
- **Prüfbilder:** [`pruefung/`](pruefung/) mit einigen Bildschirmfotos aus dem Programm (720p, Version 0.1.0 aus `dist/`). Die Statuszeile unten zeigt jeweils Zoom und Iterationen.
- **Format:** wie `crates/fz-app/data/orte.json` (Schema in `landmarks.rs`). Die Datei hat ein **zusätzliches optionales Feld `lyapunov_seq`**, nur bei den fünf Lyapunov-Orten (z. B. `"BBBBBBAAAAAA"`). Der Lader von P1 kennt es noch nicht und ignoriert es. Ohne das Feld erscheinen diese Orte mit der Standardfolge „AB“, also falsch. Beim Einbau muss `Record` das Feld bekommen. `orte-spaeter.json` hat zusätzlich das Feld `hinweis`.
- **Verteilung:** 141 geprüfte Orte, darunter 63 Mandelbrot, 17 Burning Ship, 10 Perpendicular Burning Ship und 8 Celtic. Die vollständige Übersicht steht in Abschnitt 3.

## 1. Vorgehen

1. **Sammeln.** Gesucht wurde in Forenbeiträgen (fractalforums.com über das Web-Archiv, fractalforums.org war nicht erreichbar), DeviantArt-Beschreibungen, Blogs (mathr.co.uk), Galerien (Fractalshades-Dokumentation, MDZ-Galerie, Paul Bourke), Wikimedia Commons, Mu-Ency und YouTube-Videobeschreibungen. Alle Ziffern wurden maschinell aus den abgerufenen Seiten kopiert (curl, dann Textauszug), nie abgetippt oder aus dem Gedächtnis ergänzt.
2. **Clean Room.** Übernommen wurden nur Fakten: Koordinaten, Zoom, Iterationen, Formelname, Julia-Parameter. Keine Bilder, keine Beschreibungstexte. Die Namen und Beschreibungen in der JSON-Datei sind eigene, deutsche Texte. Quellcode von GPL/AGPL-Fraktalprogrammen wurde nicht gelesen. Ortsdateien aus Programm-Repositories wurden nicht verwendet. Die zwei `.kfr`-Dateien, die in YouTube-Beschreibungen verlinkt sind, sind reine Ortsdateien auf der Website des Autors. Ihre Orte liegen aber jenseits unserer Grenze von etwa 1e9934 und sind deshalb nicht in der Liste.
3. **Umrechnen** in unsere Konvention (Abschnitt 2).
4. **Prüfen** mit `fractalzoom.exe --script` (Version 0.1.0 aus `dist/`, RTX 3060, 720p): Ort setzen, warten bis fertig, Bildschirmfoto, Ort speichern. Gegen Ende war der Bildschirm aus, Bildschirmfotos kamen nicht mehr an. Für die zweite Hälfte der Endprüfung diente deshalb der Bildexport (`export`, 720p). Jedes Bild wurde angesehen, meist als Kontaktbogen mit 9 bis 16 Bildern, Zweifelsfälle einzeln. Am Schluss wurden alle 141 Orte noch einmal genau aus den Werten der JSON-Datei gerendert und geprüft. Angenommen wurde ein Ort nur, wenn das Bild zum beschriebenen Motiv passt und nicht leer, schwarz, einfarbig oder verrauscht ist. Rechenzeit je Ort höchstens etwa zwei Minuten, Iterationen höchstens 20 Millionen (Obergrenze der Automatik).
5. **Iterationen** in der JSON-Datei: der Wert, mit dem das Prüfbild gut aussah. Die Iterationsautomatik von 0.1.0 hat ihn teils noch verändert. Wenn eine Quelle eine Zahl nannte, diente sie als Startwert.

## 2. Konventionen und Umrechnung

Unsere Konvention: Zoom Z heißt, die **Bildhöhe** ist 4/Z. Der Imaginärteil zeigt nach oben. Burning Ship ist gespiegelt definiert (`y' = −2|xy| + b`), damit das Schiff aufrecht steht.

| Quelle / Programm | Angabe dort | Bedeutung (Beleg) | Umrechnung in unseren Zoom |
|---|---|---|---|
| Kalles Fraktaler (KF), Fraktaler 3, Imagina (Maths Town, Fractal universe, VictK, CommandLineCowboy ab 2014, jeroensnake, Kosmic-Stardust, Microfractal, PantheraLeo1359531, panzerboy) | `Zoom: 3.4E1091` | Vergrößerung gegenüber der Gesamtansicht. „1.0 enthält die ganze Menge“ (Microfractal). Gegenprobe: Fractalshades-Beispiel 11 und Microfractal MDJM22 haben dieselbe Mitte, Fractalshades nennt die Bildbreite 2e-2608 bei 16:9, KF 3,8e2608. Das passt zu „Höhe = 4/Zoom“ (4 · 16/9 / 2e-2608 ≈ 3,6e2608). Unsere Prüfbilder zeigen die Motive im selben Ausschnitt wie die veröffentlichten Bilder. | Z = Zoom (unverändert) |
| Mandel Machine (Dinkydau, SeryZone, Kosmic-Stardust, olbaid-st) | `Magnification: 2^4073` bzw. `position.magnification=1308.941` | Zweierlogarithmus der Vergrößerung. Kosmic-Stardust nennt zusätzlich Bildbreiten: Breite · 2^m ≈ 6,4. | Z = 2^m. Das kann um bis zu einen Faktor 2 vom Original abweichen. Der Bildausschnitt wurde visuell geprüft. |
| Fractal eXtreme (Dinkydau bis 2013, CommandLineCowboy bis 2013) | `zooms 165`, `magnification 4.677e49` | Anzahl der Verdopplungen, Vergrößerung = 2^N (in der Beschreibung bestätigt). Ziffern sind mit Kommas gruppiert. | Z = 2^N; Kommas entfernt |
| Ultra Fractal (Kerry Mitchell, ignaciocalvo) | `magn=2E359`, `Mag: 1.2E121`, `Angle` | Vergrößerung, Vergrößerung 1 = Seitenlänge 4 (Angabe aus dem Forum, nicht amtlich) | Z = magn |
| Fractalshades-Dokumentation (G. Billotey, MIT-Lizenz) | `dx`, `xy_ratio` | `dx` = volle Bildbreite („The width of this image is only 2.e-2608“) | Z = 4 · xy_ratio / dx |
| mathr.co.uk (Claude Heiland-Allen) | `re + im i @ r` | r = Radius (halbe Bildhöhe). Die Bildfolge in „Two spirals out“ beginnt mit r = 2 bei der Gesamtansicht. | Z = 2 / r |
| Mu-Ency (Robert Munafo) | `@ 7.1e-28` | wie mathr. Die Seite nennt dazu „Vergrößerung etwa 3e27“. | Z = 2 / r |
| MDZ-Galerie (James W. Morris) | `size`, `aspect` | `size` = Länge der längeren Bildseite (mit den Kommentarzeilen xmin/xmax der Dateien nachgerechnet) | Höhe = size / aspect (Querformat) bzw. size (Hochformat); Z = 4 / Höhe |
| Wikimedia Commons, Aokoroko | `View size` | Bildbreite (ältere Uploads des Autors schreiben „width“) | Z = 4 · 16/9 / Breite |
| Wikimedia Commons, Wolfgang Beyer | Vergrößerung gegenüber Bild 00, „horizontal diameter“ | Bildbreite (Breite von Bild 00 = 3,0769) | Z = 4 · 4/3 / Breite |
| Paul Bourke | `range` | Breite des Ausschnitts | Z = 4 · 16/9 / range |
| YouTube @mc2ch (えむしーじじょう) | „縦方向の半径“ | halbe Bildhöhe | Z = 2 / r |

### 2.1 Orientierung der Betragsformeln (Burning Ship & Co.)

Diese Formeln sind nicht spiegelsymmetrisch zur reellen Achse. Ein falsches Vorzeichen führt bei tiefen Orten ins Leere. Deshalb wurde jede Umrechnung im Programm geprüft, bei Zweifeln beide Vorzeichen.

| Quelle | Formel dort | Umrechnung |
|---|---|---|
| Kalles Fraktaler, Burning Ship | `(\|x\| + i\|y\|)² + c` (Lehrbuchform), Imaginärachse auf dem Bildschirm nach unten | `im = −Im` |
| mathr.co.uk, Burning Ship | `Y := 2\|XY\| + B` | `im = −Im` |
| Maths Town, Burning Ship | Lehrbuchform, „dann senkrecht gespiegelt“ | `im = −Im` |
| Fractalshades, Burning Ship und Perpendicular Burning Ship | `y' = 2\|xy\| − b` bzw. `y' = 2x\|y\| − b` | unverändert (mit Y = −y gleich unserer Formel) |
| Kalles Fraktaler, Perpendicular Burning Ship `(x − i\|y\|)² + c` | gleich unserer Formel | unverändert |
| Kalles Fraktaler, Buffalo | Vorzeichen in KF 2.15.1 geändert | beide Vorzeichen geprüft, siehe Tabelle |
| Fractal eXtreme, Burning Ship (CommandLineCowboy 2011–2012) | eigenes Plugin, Schiff bei Re ≈ +1,86 | alle vier Vorzeichenkombinationen geprüft, siehe Tabelle |
| Celtic, Perpendicular Mandelbrot, Perpendicular Celtic, Celtic Mandelbar, Mandelbrot, Multibrot | spiegelsymmetrisch | Koordinaten unverändert. KF zeigt die Imaginärachse nach unten, unser Bild ist deshalb gegenüber dem Original senkrecht gespiegelt. |

Schräg- und Streckansichten (KF „Ratio“/Skew, Fractalshades `skew`, mathr `t`-Matrix) kann das Programm nicht darstellen. Solche Orte erscheinen gestaucht oder gestreckt. Wo das Motiv trotzdem gut aussieht, sind sie aufgenommen und in der Tabelle vermerkt. Drehungen (`Angle`, `rotation`) wurden übernommen, wenn das Bild damit dem Original entsprach.

## 3. Übersicht

| Formel | geprüfte Orte |
|---|---|
| Mandelbrot | 63 |
| Multibrot 3 | 5 |
| Multibrot 4 | 2 |
| Multibrot 5 | 3 |
| Burning Ship (Julia) | 1 |
| Burning Ship | 17 |
| Perpendicular Burning Ship | 10 |
| Celtic | 8 |
| Buffalo | 1 |
| Perpendicular Mandelbrot | 2 |
| Celtic Mandelbar | 1 |
| Perpendicular Celtic | 1 |
| Lyapunov | 5 |
| Potenzturm | 1 |
| Newton z³−1 | 2 |
| Newton z³−2z+2 | 1 |
| Nova (Julia) | 1 |
| Lambda (Julia) | 1 |
| Magnet I (Julia) | 1 |
| Exponential (Julia) | 1 |
| Mandelbrot (Kehrwert) | 1 |
| Phoenix (Julia) | 4 |
| Sinus (Julia) | 3 |
| Mandelbrot (Julia) | 6 |
| **Summe** | **141** |

**Quellen der aufgenommenen Orte** (Anzahl): Maths Town (YouTube) 22, jeroensnake (DeviantArt) 20, Dinkydau (DeviantArt) 15, CommandLineCowboy (YouTube) 11, Microfractal (DeviantArt) 8, G. Billotey (Fractalshades-Dokumentation) 8, Paul Bourke (paulbourke.net) 8, Infinity Loop Fractals (YouTube) 6, James W. Morris (MDZ-Galerie, gespiegelt auf mathr.co.uk) 5, Kosmic-Stardust (DeviantArt) 4, ignaciocalvo (DeviantArt) 4, olbaid-st (DeviantArt) 3, Aokoroko (Wikimedia Commons) 3, Claude Heiland-Allen (mathr.co.uk) 2, BernardH (Wikimedia Commons) 2, Silberring01 (Wikimedia Commons) 2, Solkoll (Wikimedia Commons) 2, Wolfgang Beyer (Wikimedia Commons) 1, SeryZone (DeviantArt) 1, Robert P. Munafo (Mu-Ency) 1, Kerry Mitchell (fractalforums.com, über das Web-Archiv) 1, jacknjellify (YouTube) 1, VictK (YouTube) 1, MatPhysDat (YouTube) 1, panzerboy (fractalforums.com, über das Web-Archiv) 1, Claude Heiland-Allen (fractalforums.org, über das Web-Archiv) 1, Kalles Fraktaler / Karl Runmo (fractalforums.com, über das Web-Archiv) 1, Emeritus22 (Wikimedia Commons) 1, えむしーじじょう (YouTube @mc2ch) 1, Georg-Johann Lay (Wikimedia Commons) 1, Escape Radius (YouTube) 1, ajh509 (YouTube) 1, Eequor (Wikimedia Commons) 1.

## 4. Geprüfte Orte

Alle Orte unten wurden mit Version 0.1.0 aus genau den Werten der JSON-Datei gerendert und angesehen. „OK“ heißt: Das Motiv ist zu sehen und passt zur Quelle. Besonderheiten stehen in der letzten Spalte. Der Zoom ist in unserer Konvention angegeben.

### Mandelbrot (63)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Elefantengabeln | Mandelbrot | 3.98e201 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Elephant-forks-726737289): „Elephant forks“ | OK |
| Goldenes Spiralparkett | Mandelbrot | 2.91e220 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Golden-Ratio-Tiling-664823929): „Golden Ratio Tiling“ | OK |
| Drachenmuster | Mandelbrot | 3.14e102 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Dragon-%28surface-version%29-657393427): „Dragon (surface version)“ | OK |
| Spinnen-Evolution | Mandelbrot | 5e651 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/X-forms-Evolution-of-spiders-512875266): „X-forms Evolution of spiders“ | OK |
| Achtzackiger Stern | Mandelbrot | 6.04e442 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Star-480862695): „Star“ | OK |
| Kreis der Formen | Mandelbrot | 9.75e649 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Sircle-478712239): „Sircle“ | OK |
| Symmetrische Zeitlinien | Mandelbrot | 8.99e421 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Symmetric-group-of-evolution-timelines-442771475): „Symmetric group of evolution timelines“ | OK |
| Ungewöhnliche Julia-Insel | Mandelbrot | 1.5e51 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Julia-set-454527018): „Julia set“ | OK |
| Goldene Spinne | Mandelbrot | 5.24e151 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Golden-spider-418877226): „Golden spider“ | OK |
| Elf Dimensionen | Mandelbrot | 1.41e219 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/11-dimensions-406748741): „11 dimensions“ | OK |
| Evolution der Bäume | Mandelbrot | 7.58e227 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Evolution-of-trees-402876071): „Evolution of trees“ | OK |
| Allsehendes Auge | Mandelbrot | 2.33e136 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/All-seeing-eye-396080741): „All seeing eye“ | OK |
| Rokoko | Mandelbrot | 2.95e93 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Rococo-389232606): „Rococo“ | OK |
| Drachenkreis | Mandelbrot | 4.7e149 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Dragons-387648580): „Dragons“ | OK |
| Natürliche Julia-Menge | Mandelbrot | 1.3e24 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/Natural-Julia-Set-926400613): „Natural Julia Set“ | OK |
| Minibrot im Ring | Mandelbrot | 7.95e29 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/Natural-Minibrot-926390346): „Natural Minibrot“ | OK |
| Holzspirale | Mandelbrot | 3.5e30 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/Wooden-Spiral-926356016): „Wooden Spiral“ | OK |
| Kristall | Mandelbrot | 4.97e78 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/Crystal-934711348): „Crystal“ | OK |
| Staubinsel | Mandelbrot | 1.97e407 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/Dust-940502209): „Dust“ | OK |
| Myriade | Mandelbrot | 7e783 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/Myriad-959257268): „Myriad“ | OK |
| Logisches Mosaik | Mandelbrot | 1.47e617 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/MDJM33%3A-Logical-Mosaic-900271933): „MDJM33: Logical Mosaic“ | OK |
| Weißer Baum | Mandelbrot | 1.38e251 | [olbaid-st (DeviantArt)](https://www.deviantart.com/olbaid-st/art/Deep-Mandelbrot-Set-009---10%5E251-679451042): „- Deep Mandelbrot Set 009 - 10^251“ | OK |
| Drei Minibrote im Oval | Mandelbrot | 6.31e64 | [olbaid-st (DeviantArt)](https://www.deviantart.com/olbaid-st/art/Deep-Mandelbrot-Set-001---10%5E65-673819040): „- Deep Mandelbrot Set 001 - 10^65“ | OK |
| Spitzendecke | Mandelbrot | 6.15e368 | [olbaid-st (DeviantArt)](https://www.deviantart.com/olbaid-st/art/Deep-Mandelbrot-Set-013---10%5E369-683310455): „- Deep Mandelbrot Set 013 - 10^369“ | OK |
| Gottes Auge | Mandelbrot | 9e132 | [Kosmic-Stardust (DeviantArt)](https://www.deviantart.com/kosmic-stardust/art/God%27s-Eye-476826686): „God's Eye“ | OK |
| Orions Gürtel | Mandelbrot | 1.07e394 | [Kosmic-Stardust (DeviantArt)](https://www.deviantart.com/kosmic-stardust/art/Orion%27s-Belt-4k-659443666): „Orion's Belt 4k“ | OK |
| Tanz des Feuerdrachen | Mandelbrot | 4.18e191 | [Kosmic-Stardust (DeviantArt)](https://www.deviantart.com/kosmic-stardust/art/Dance-of-the-Fire-Dragon-II-2016-FF-Contest-Winner-630161787): „Dance of the Fire Dragon II 2016 FF Contest Winner“ | OK |
| Zwei Spiralen hinaus | Mandelbrot | 3.05e287 | [Claude Heiland-Allen (mathr.co.uk)](https://mathr.co.uk/blog/2015-05-18_two_spirals_out.html): „Two spirals out... (final image)“ | OK |
| Speichen-Insel | Mandelbrot | 5.97e23 | [Claude Heiland-Allen (mathr.co.uk)](https://mathr.co.uk/blog/2013-02-01_navigating_by_spokes_in_the_mandelbrot_set.html): „Navigating by spokes in the Mandelbrot set: island 2/5*11123“ | OK |
| Bohne | Mandelbrot | 8.39e39 | [James W. Morris (MDZ-Galerie, gespiegelt auf mathr.co.uk)](https://mathr.co.uk/mdz/gallery/#bean): „bean (mdz fractal settings 0.1.2)“ | OK |
| Sitzsack | Mandelbrot | 4.51e76 | [James W. Morris (MDZ-Galerie, gespiegelt auf mathr.co.uk)](https://mathr.co.uk/mdz/gallery/#beanbag): „beanbag (mdz fractal settings 0.1.2)“ | OK |
| Fledermaus | Mandelbrot | 2.5e191 | [James W. Morris (MDZ-Galerie, gespiegelt auf mathr.co.uk)](https://mathr.co.uk/mdz/gallery/#bf05-bat): „bf05-bat (mdz fractal settings 0.1.2)“ | OK |
| Alte Holzschale | Mandelbrot | 2.23e152 | [James W. Morris (MDZ-Galerie, gespiegelt auf mathr.co.uk)](https://mathr.co.uk/mdz/gallery/#oldwooddish): „oldwooddish (mdz fractal settings 0.1.2)“ | OK |
| Zehnzackiger Stern | Mandelbrot | 5.66e175 | [James W. Morris (MDZ-Galerie, gespiegelt auf mathr.co.uk)](https://mathr.co.uk/mdz/gallery/#xx10-star): „xx10-star (mdz fractal settings 0.1.2)“ | OK |
| Vierarmiger Stern | Mandelbrot | 1.55e299 | [Aokoroko (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Mandelbrot_Set_Image_123.png): „Mandelbrot Set Image 123.png“ | OK |
| Sechseck-Blüte | Mandelbrot | 5.31e113 | [Aokoroko (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Mandelbrot_Set_Image_118.png): „Mandelbrot Set Image 118.png“ | OK |
| Verzierte Raute | Mandelbrot | 1.29e178 | [Aokoroko (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Mandelbrot_Set_Image_135.png): „Mandelbrot Set Image 135.png“ | OK |
| Satelliten-Insel | Mandelbrot | 1.04e11 | [Wolfgang Beyer (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Mandel_zoom_14_satellite_julia_island.jpg): „Mandel zoom 14 satellite julia island“ | OK |
| Atom | Mandelbrot | 6.65e35 | [SeryZone (DeviantArt)](https://www.deviantart.com/seryzone/art/Atom-390422051): „Atom“ | OK |
| Eisfüße | Mandelbrot | 5.2e49 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Brown-and-Blue-series---Icefeetspirals-498110743): „Brown and Blue series - Icefeetspirals“ | OK |
| Kranz um ein Minibrot | Mandelbrot | 2.5e21 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/08-run_perturb_DEM.html): „08 - DEM example with perturbation“ | OK |
| Doppelte Julia-Menge | Mandelbrot | 5.93e21 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/10-double_embedded_julia.html): „10 - Double embedded Julia set“ | OK |
| Tiefes Minibrot | Mandelbrot | 7.89e432 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/23-deep_min.html): „23 - A deep mini“ | OK |
| Dinkydau-Flocke | Mandelbrot | 2.35e157 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/09-run_flake_DEM.html): „09 - A deeper DEM example“ | OK |
| Antennen-Minibrot | Mandelbrot | 2.82e27 | [Robert P. Munafo (Mu-Ency)](https://mrob.com/pub/muency/deepest.html): „Deepest (Mu-Ency): end of fractal-animation.net zoom movie“ | OK |
| Periode-300-Minibrot | Mandelbrot | 2e359 | [Kerry Mitchell (fractalforums.com, über das Web-Archiv)](https://www.fractalforums.com/mandelbrot-and-julia-set/smallest-midget/): „three00 (period-300 midget on the real axis near -2)“ | OK |
| Dschungel-Zepter | Mandelbrot | 2e175 | [ignaciocalvo (DeviantArt)](https://www.deviantart.com/ignaciocalvo/art/Jungle-Scepter-Dragon-%28FractalMonster%29-1250420740): „Jungle Scepter Dragon (FractalMonster)“ | OK |
| Nautilus | Mandelbrot | 1.55e32 | [ignaciocalvo (DeviantArt)](https://www.deviantart.com/ignaciocalvo/art/Nautilus-1173124774): „Nautilus“ | OK |
| Hinimova | Mandelbrot | 5.5e98 | [ignaciocalvo (DeviantArt)](https://www.deviantart.com/ignaciocalvo/art/Hinimova-%28Jonathan-Leavitt%29-1165415614): „Hinimova (Jonathan Leavitt)“ | OK |
| Blumenkohlgarten | Mandelbrot | 6.32e84 | [ignaciocalvo (DeviantArt)](https://www.deviantart.com/ignaciocalvo/art/Garden-of-Cauliflowers-10%2C-variation-2-1164320569): „Garden of Cauliflowers 10, variation 2“ | OK |
| Auge des Universums | Mandelbrot | 3.4e1091 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=pCpLWbHVNhk): „Eye of the Universe - Mandelbrot Fractal Zoom (e1091) (4k 60“ | OK |
| Ziemlich tief | Mandelbrot | 4.77e2565 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=7CSrcN1jZ24): „Deepish - Mandelbrot Fractal Zoom (e2656) (4k 60fps)“ | OK |
| Rand der Unendlichkeit | Mandelbrot | 5.6e2011 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=u1pwtSBTnPU): „The Edge of Infinity - Mandelbrot Fractal Zoom (e2011) (4k 6“ | OK |
| Stufen zur Unendlichkeit | Mandelbrot | 2.04e1289 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=r3lS5Qb2J78): „Steps to Infinity - Mandelbrot Fractal Zoom (2e1289)“ | OK |
| Aus heiterem Himmel | Mandelbrot | 1.67e1234 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=pce65MbF2UY): „Out of the Blue - Mandelbrot Fractal Zoom Out (1e1234)“ | OK |
| Dinosaurier-Fossilien | Mandelbrot | 2.9e901 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=zLqMXDCMEVg): „Dinosaur Fossils - Mandelbrot Fractal Zoom (4k@60fps) (e901)“ | OK |
| Feuer und Eis | Mandelbrot | 3.52e510 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=_Tir6sNEiZs): „Fire & Ice - Mandelbrot Fractal Zoom. (4k 60fps) (e510)“ | OK |
| Auf der reellen Achse | Mandelbrot | 9.5e177 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=lvwJvIqBkco): „On The Real Number Line - Mandelbrot Fractal Zoom (4k@60fps)“ | OK |
| Minibrot auf der Nadel | Mandelbrot | 8e68 | [jacknjellify (YouTube)](https://www.youtube.com/watch?v=Y1x4W6XQPzY): „Mandelbrot Needle Zoom“ | OK |
| Klingonen-Kreissäge | Mandelbrot | 1.43e45 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=MhRHPman7io): „Klingon Buzzsaw - Mandelbrot Zoom“ | OK |
| Julia-Verwandlung | Mandelbrot | 2.73e98 | [VictK (YouTube)](https://www.youtube.com/watch?v=umiEF3BmrvU): „Zooms Compilation  - -  - -  Inverted Simonbrot, Celtic, Man“ | OK |
| Carte Blanche | Mandelbrot | 1.24e173 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=86GG3nun9jw): „Carte Blanche, Veracocha - Mandelbrot Zoom“ | OK mit 17 Mio. Iterationen (mit 0,5 Mio. schwarz) |
| Wenn Licht das Apfelmännchen berührt | Mandelbrot | 9.3e136 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/When-light-touches-the-Mandelbrot-set-985596536): „When light touches the Mandelbrot set“ | OK mit 13 Mio. Iterationen (mit 0,4 Mio. einfarbig) |

### Multibrot 3 (5)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Die Macht der Drei | Multibrot 3 | 9.47e226 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=guPW_0yCuTg): „Power of Three - 3rd Power Mandelbrot Fractal Zoom (8k 60fps“ | OK |
| Tribrot | Multibrot 3 | 4.77e344 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=QA1XKfDhxPY): „Tribrot - 3rd Power Mandelbrot Zoom (4k 60fps)“ | OK |
| 3x3 | Multibrot 3 | 8.46e124 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=nA0xcH3K1xg): „3x3 - 3rd Power Mandelbrot Zoom (4k 60fps)“ | OK |
| Tempel des Tribrots | Multibrot 3 | 1e61 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=6PnWebyspJ8): „Temple of the Tribrot - 3rd Power Mandelbrot Fractal Zoom“ | OK |
| Kubisches Dreieck | Multibrot 3 | 6.7e153 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Perturbation-for-z%5E3-%2B-c-453943049): „Perturbation for z^3 + c“ | OK |

### Multibrot 4 (2)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| 4x4 | Multibrot 4 | 2.49e83 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=eQBioS9t9Bc): „4x4 - 4th Power Mandelbrot Fractal Zoom (4k 60fps)“ | OK |
| Verschlungen | Multibrot 4 | 2.5e117 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=8-mvL8_mnsc): „Intertwined - 4th Power Mandelbrot Fractal (4k 60fps)“ | OK |

### Multibrot 5 (3)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Venus | Multibrot 5 | 9.8e103 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=ZkitMaS_mQc): „Venus, the Bringer of Peace - 5th Power Mandelbrot Fractal Z“ | OK |
| Mars | Multibrot 5 | 3.4e128 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=chkhfAVFqzY): „Mars, the Bringer of War - 5th Power Mandelbrot Zoom (4k 60f“ | OK |
| Merkur | Multibrot 5 | 1.07e76 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=nQb4uR6hXRI): „Mercury, the Winged Messenger - 5th Power Mandelbrot Zoom“ | OK |

### Burning Ship (Julia) (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Burning-Ship-Julia | Burning Ship (Julia) | 1 | [MatPhysDat (YouTube)](https://www.youtube.com/watch?v=5u-AyLR16II): „Burning Ship Julia set for c=0.3+0.005i #fractal“ | OK (Vorzeichen von Im c getauscht; beide Varianten sehen fast gleich aus) |

### Burning Ship (17)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Abhängen | Burning Ship | 7.8e103 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Just-hanging-out-485541310): „Just hanging out“ | OK (Vorzeichen Im getauscht, KF) |
| Auf dem Weg zum Logo | Burning Ship | 4.1e108 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Approaching-Logos-483753366): „Approaching Logos“ | OK (Vorzeichen Im getauscht, KF) |
| Funkensattel | Burning Ship | 8.23e604 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Saddle-of-Sparks-480042892): „Saddle of Sparks“ | OK (Vorzeichen Im getauscht, KF) |
| Entfaltetes Fernrohr | Burning Ship | 4.85e229 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Scope-unfolded-464416605): „Scope unfolded“ | OK (Vorzeichen Im getauscht, KF) |
| Eis | Burning Ship | 4.8e171 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Ice-467759322): „Ice“ | OK (Vorzeichen Im getauscht, KF) |
| Zum Frühstück | Burning Ship | 8e106 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/For-breakfast-466505916): „For breakfast“ | OK (Vorzeichen Im getauscht, KF) |
| Kommen und Gehen | Burning Ship | 8e55 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Coming-in%2C-Going-out-467062536): „Coming in, Going out“ | OK (Vorzeichen Im getauscht, KF) |
| Geteilter Würfel | Burning Ship | 5.8e68 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Glowing-cube-divided-480635196): „Glowing cube divided“ | OK (Vorzeichen Im getauscht, KF) |
| Gekapselte Mechanik | Burning Ship | 1.66e179 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Encapsulated-Mechanics-485555907): „Encapsulated Mechanics“ | OK (Vorzeichen Im getauscht, KF) |
| Transformer | Burning Ship | 2.11e156 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Transformer-481126440): „Transformer“ | OK (Vorzeichen Im getauscht, KF) |
| Bärtierchen | Burning Ship | 4.57e46 | [panzerboy (fractalforums.com, über das Web-Archiv)](http://www.fractalforums.com/kalles-fraktaler-gallery/trippy-tardigrade/): „Trippy Tardigrade“ | OK (Vorzeichen Im getauscht, KF) |
| Mini-Schiff im Oval | Burning Ship | 1.02e101 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/14-burning_ship-deeper_DEM.html): „14 - Burning ship deeper DEM“ | OK, ohne Scherung leicht gestreckt |
| Das brennende Schiff (tief) | Burning Ship | 5e598 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=2S3lc2G3rWs): „The Burning Ship - A Fractal Zoom (5e598) (4k 60fps)“ | OK (Vorzeichen Im getauscht) |
| Industrie | Burning Ship | 1.1e341 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=svxQ7CPcdPk): „Industrial - Burning Ship Fractal Zoom“ | OK (Vorzeichen Im getauscht) |
| Gemusterte Schriftrollen | Burning Ship | 1.32e64 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=WH9WFY_JUzY): „Patterned Scrolls - Kalles Fraktaler Burning Ship“ | OK (Vorzeichen Im getauscht, KF 2014) |
| Angedockte Mutterschiffe | Burning Ship | 3.92e56 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=Fhjwcg0Kb-M): „Motherships Docked - Burning Ship Zoom“ | OK (Fractal-eXtreme-Plugin: Vorzeichen von Re getauscht, alle vier Varianten geprüft) |
| Feuer im Gitter | Burning Ship | 4.68e49 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=tgSdLfNnwXo): „Fire in the Grid - Burning Ship fractal Zoom“ | OK (Fractal-eXtreme-Plugin: Koordinaten unverändert, alle vier Varianten geprüft) |

### Perpendicular Burning Ship (10)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Sierpiński-Teppiche | Perpendicular Burning Ship | 1.02e55 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/20-perpendicular_burning_ship_Sierpinski.html): „20 - "Perpendicular" Burning Ship: hidden Sierpinski carpets“ | OK, ohne Scherung leicht gestreckt |
| Koch-Schneeflocken | Perpendicular Burning Ship | 7.17e53 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/19-perpendicular_burning_ship_Koch.html): „19 - "Perpendicular" Burning Ship: hidden Koch snowflakes“ | OK, ohne Scherung leicht gestreckt |
| Versteckte Glynn-Spirale | Perpendicular Burning Ship | 1.55e40 | [G. Billotey (Fractalshades-Dokumentation)](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/18-perpendicular_burning_ship_glynn.html): „18 - "Perpendicular" Burning Ship: hidden Glynn spiral“ | OK, ohne Scherung leicht gestreckt |
| Koch-Dreieck | Perpendicular Burning Ship | 2.94e20 | [Kosmic-Stardust (DeviantArt)](https://www.deviantart.com/kosmic-stardust/art/Koch-Triangle-600411815): „Koch Triangle“ | OK |
| Käferfossil | Perpendicular Burning Ship | 2.93e20 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Fractal-Beetle-Fossil-493889257): „Fractal Beetle Fossil“ | OK (KF-Streckung „Ratio“ nicht übernommen) |
| Auge für die Tiefe | Perpendicular Burning Ship | 1e139 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Eye-for-Depth-497914508): „Eye for Depth“ | OK |
| Gestapelte Drähte | Perpendicular Burning Ship | 3.56e190 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Wire-stacking-497918483): „Wire stacking“ | OK |
| Abflug | Perpendicular Burning Ship | 8.75e99 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=iw4nadlZvUc): „Take Wing - Fractal Zoom - Perpendicular Burning Ship“ | OK |
| Dunkel zwischen den Sternen | Perpendicular Burning Ship | 2e146 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=sy8q19EcqtM): „Dark Between Stars - Fractal Zoom - Perpendicular Burning Sh“ | OK |
| Elemente | Perpendicular Burning Ship | 9.85e114 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=IMboVEl8zPY): „Elements (Psychadelik Pedestrian chillout edit) - Perpendicu“ | OK |

### Celtic (8)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Die vier Propheten | Celtic | 1.5e90 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/View-from-upstairs%2C-the-four-prophets-489672062): „View from upstairs, the four prophets“ | OK (Formel in der Quelle nicht genannt; als Celtic bestätigt, Burning Ship und Perpendicular Burning Ship ergaben leere Bilder) |
| Schmetterling auf dem Blatt | Celtic | 3e98 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Butterfly-found-a-Leaf-489874838): „Butterfly found a Leaf“ | OK |
| Springende Katze | Celtic | 2e139 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Jumping-Cat-487578358): „Jumping Cat“ | OK |
| Doppelhalsgitarre | Celtic | 1.1e172 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Double-neck-light-guitar-489675867): „Double neck light guitar“ | OK |
| Keltische Locken | Celtic | 5.1e98 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Celtic-Curls-on-the-horizon-487011826): „Celtic Curls on the horizon“ | OK |
| Aus der Dunkelheit | Celtic | 1.51e210 | [jeroensnake (DeviantArt)](https://www.deviantart.com/jeroensnake/art/Rising-up-from-the-darkness-489670029): „Rising up from the darkness“ | OK |
| Keltisches Blau | Celtic | 1.51e169 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=ha8CeH5bdNE): „Celtic Blue - Celtic Fractal Zoom (4k 60fps)“ | OK |
| Hufeisenreihen | Celtic | 1.05e65 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=jh1yWBtDRow): „Lines of Horseshoes - Celtic Mandelbrot Zoom“ | OK |

### Buffalo (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Büffel im Sonnenuntergang | Buffalo | 3.6e221 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=EwZcPsBxoTQ): „Sunset Buffalo - Buffalo Fractal Zoom“ | OK (Koordinaten unverändert; mit getauschtem Vorzeichen leer) |

### Perpendicular Mandelbrot (2)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Eingebettete Julia-Menge | Perpendicular Mandelbrot | 8.11e31 | [Claude Heiland-Allen (fractalforums.org, über das Web-Archiv)](https://fractalforums.org/fractal-image-gallery/18/a-perpendicular-mandelbrot-embedded-julia-set/782/): „a Perpendicular Mandelbrot embedded Julia set“ | OK |
| Spiralhänge | Perpendicular Mandelbrot | 3.36e7 | [Kalles Fraktaler / Karl Runmo (fractalforums.com, über das Web-Archiv)](http://www.fractalforums.com/kalles-fraktaler-gallery/perpendicular-mandelbrot-slopes/): „Perpendicular Mandelbrot Slopes“ | OK (flach, aufgenommen mangels tieferer Orte) |

### Celtic Mandelbar (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Masten am Fluchtpunkt | Celtic Mandelbar | 5.14e61 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=pfDSmHPmxcY): „Pylons at the Vanishing Point - Mandelbar Celtic Fractal Zoo“ | OK |

### Perpendicular Celtic (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Petrischale | Perpendicular Celtic | 7.49e50 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=eByrUT2O33A): „Petri Dish - Perpendicular Celtic Fractal Zoom“ | OK |

### Lyapunov (5)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Zirkonstadt | Lyapunov | 6.67 | [BernardH (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Lyapunov-fractal.png): „Lyapunov-fractal.png ('Zircon Zity')“ | OK (Achsen wie in der Commons-Beschreibung: A ∈ [2,5; 3,4], B ∈ [3,4; 4]) |
| Schwalbe | Lyapunov | 67.8 | [Silberring01 (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:TheSwallow.jpg): „TheSwallow.jpg ('known as the Swallow')“ | OK |
| Qualle | Lyapunov | 103 | [Silberring01 (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:JellyfishLyapunov.jpg): „JellyfishLyapunov.jpg ('known as Jellyfish')“ | OK |
| Landschaft AABAB | Lyapunov | 3.56 | [BernardH (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Lyapunov-fractal-AABAB.png): „Lyapunov-fractal-AABAB.png“ | OK |
| Lange Folge | Lyapunov | 2 | [Emeritus22 (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Lyapunov_full.jpg): „Lyapunov full.jpg“ | OK |

### Potenzturm (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Potenzturm-Spirale | Potenzturm | 356 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/tetration/): „Tetration fractals - gallery image spiral2.jpg“ | OK |

### Newton z³−1 (2)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Newton-Stern, tief | Newton z³−1 | 3.66e10 | [えむしーじじょう (YouTube @mc2ch)](https://www.youtube.com/watch?v=yZEAdKCwWmg): „ニュートンフラクタル : z^3 - 1“ | OK |
| Polstelle bei 0 | Newton z³−1 | 100000 | [Infinity Loop Fractals (YouTube)](https://www.youtube.com/watch?v=vQs16x4QAro): „Fractal Zoom: What Happens Where 3 Colors Meet? #Shorts“ | OK |

### Newton z³−2z+2 (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Schwarze Inseln | Newton z³−2z+2 | 44.4 | [Georg-Johann Lay (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Newton-Fractal_2z3-2z%2B2_closeup.png): „Newton-Fractal 2z3-2z+2 closeup.png“ | OK |

### Nova (Julia) (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Nova-Julia | Nova (Julia) | 50 | [Infinity Loop Fractals (YouTube)](https://www.youtube.com/watch?v=hYIF52NxBjQ): „This Zoom Never Ends — Nova ∞ #Shorts“ | OK (Werte in der Quelle auf 4 Stellen gerundet) |

### Lambda (Julia) (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Lambda-Spirale | Lambda (Julia) | 20 | [Infinity Loop Fractals (YouTube)](https://www.youtube.com/watch?v=kJbqGEGXPxc): „How Deep Does the Lambda Julia set Go? #Shorts“ | OK (Werte auf 4 Stellen gerundet) |

### Magnet I (Julia) (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Magnet-Kaleidoskop | Magnet I (Julia) | 20 | [Infinity Loop Fractals (YouTube)](https://www.youtube.com/watch?v=YY6UuejBRmw): „Inside a 6-Fold Fractal Kaleidoscope #Shorts“ | OK (Werte auf 4 Stellen gerundet) |

### Exponential (Julia) (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Exponential-Haare | Exponential (Julia) | 5 | [Infinity Loop Fractals (YouTube)](https://www.youtube.com/watch?v=4gKG1og00qI): „Zooming Into z → c·eᶻ Forever #Shorts“ | OK (Werte auf 4 Stellen gerundet) |

### Mandelbrot (Kehrwert) (1)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Umgestülpter Misiurewicz-Punkt | Mandelbrot (Kehrwert) | 20 | [Infinity Loop Fractals (YouTube)](https://www.youtube.com/watch?v=7IM-SKtqAWM): „The Mandelbrot Set, Inside Out — Zooming Out Forever #Shorts“ | OK (Werte auf 4 Stellen gerundet) |

### Phoenix (Julia) (4)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Phoenix-Spiegel | Phoenix (Julia) | 1.3 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/phoenix_julia/): „Phoenix Julia (April 2022) - c = 0.4, k = -0.25“ | OK |
| Phoenix-Flamme | Phoenix (Julia) | 1.3 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/phoenix_julia/): „Phoenix Julia (April 2022) - c = 0.1 + 0.6i, k = -0.35“ | OK |
| Phoenix-Säule | Phoenix (Julia) | 1.3 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/phoenix_julia/): „Phoenix Julia (April 2022) - c = 0.4 + 0.4i, k = 0.205“ | OK |
| Phoenix-Wirbel | Phoenix (Julia) | 1.3 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/phoenix_julia/): „Phoenix Julia (April 2022) - c = 0.1 + 0.1i, k = 0.855“ | OK |

### Sinus (Julia) (3)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Sinus-Girlanden | Sinus (Julia) | 0.318 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/sinjulia/): „Julia set of sin(z) - c = 1 + 0.3i“ | OK |
| Sinus-Sterne | Sinus (Julia) | 0.318 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/sinjulia/): „Julia set of sin(z) - c = 1 + i“ | OK |
| Sinus-Zacken | Sinus (Julia) | 0.318 | [Paul Bourke (paulbourke.net)](https://paulbourke.net/fractals/sinjulia/): „Julia set of sin(z) - c = 1.87939 + 0.68404i“ | OK |

### Mandelbrot (Julia) (6)

| Name | Formel | Zoom | Quelle | Prüfung |
|---|---|---|---|---|
| Julia-Spirale aus dem Seepferdchental | Mandelbrot (Julia) | 1.07e7 | [Escape Radius (YouTube)](https://www.youtube.com/watch?v=XXM-LC8TL38): „Julia Set Zoom to 10^7 – c from Seahorse Valley (1440p)“ | OK |
| Rand des San-Marco-Drachen | Mandelbrot (Julia) | 22222 | [ajh509 (YouTube)](https://www.youtube.com/watch?v=QLWznG-SeRY): „Julia set zoom“ | OK |
| Julia-Stern | Mandelbrot (Julia) | 100 | [Solkoll (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Julia_set_(Detail_01).jpg): „Julia set (Detail 01).jpg“ | OK (Vergrößerung in der Quelle nicht genannt, 100-fach gewählt) |
| Julia-Geäst | Mandelbrot (Julia) | 100 | [Solkoll (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Julia_set_(Detail_02).jpg): „Julia set (Detail 02).jpg“ | OK (Vergrößerung in der Quelle nicht genannt, 100-fach gewählt) |
| Rote Julia-Spirale | Mandelbrot (Julia) | 1.2 | [Eequor (Wikimedia Commons)](https://commons.wikimedia.org/wiki/File:Julia_set_(red).png): „Julia set (red).png“ | OK |
| Links der Mitte | Mandelbrot (Julia) | 1e12 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=wjWa7iUuq1A): „Left of Centre - A Julia Set Fractal Zoom“ | OK bei 10^12 (Tiefe in der Quelle nicht genannt; c heute nur als f64 genutzt) |

## 5. Verworfene Kandidaten

Geprüft, aber nicht aufgenommen. Nicht geprüfte Funde stehen in Abschnitt 6.

| Kandidat | Formel | Zoom | Quelle | Grund |
|---|---|---|---|---|
| „Enclosed Peanuts“ | Mandelbrot | 1.25e1226 | [Dinkydau](https://www.deviantart.com/dinkydauset/art/Enclosed-Peanuts-806812021) | Form erkennbar, Inneres in 720p fast einfarbig (Färbung) |
| „Spiral iteration Julia ghost“ | Mandelbrot | 1.32e805 | [Dinkydau](https://www.deviantart.com/dinkydauset/art/Spiral-iteration-Julia-ghost-810175899) | Form erkennbar, Inneres in 720p fast einfarbig (Färbung) |
| „Lattice evolution“ | Mandelbrot | 6.1e1142 | [Dinkydau](https://www.deviantart.com/dinkydauset/art/Lattice-evolution-709725089) | Struktur in 720p kaum sichtbar |
| „Trees Revisited“ | Mandelbrot | 7.72e2921 | [Dinkydau](https://www.deviantart.com/dinkydauset/art/Trees-Revisited-657040568) | Umriss erkennbar, Inneres einfarbig (Färbung, Detail nur in sehr hoher Auflösung) |
| „Cross of trees 2“ | Mandelbrot | 6.27e1489 | [Dinkydau](https://www.deviantart.com/dinkydauset/art/Cross-of-trees-2-540597136) | nur Ausschnitt einer Form, wenig Struktur in 720p |
| „The complexity of a line (deepest of three magnifi“ | Mandelbrot | 6.1e784 | [Dinkydau](https://www.fractalforums.com/images-showcase-(rate-my-fractal)/the-complexity-of-a-line/) | nur Teil einer Form, wenig Struktur in 720p |
| „Metallic“ | Mandelbrot | 4.2e1324 | [Microfractal](https://www.deviantart.com/microfractal/art/Metallic-973357545) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: über 4 Mrd. eingestellt) – in orte-spaeter.json |
| „String theory“ | Mandelbrot | 4.11e2369 | [Microfractal](https://www.deviantart.com/microfractal/art/String-theory-960250319) | Bild schwarz: braucht mehr als 20 Mio. Iterationen |
| „Golden zebra at sunrise“ | Mandelbrot | 1.6e1177 | [Microfractal](https://www.deviantart.com/microfractal/art/Golden-zebra-at-sunrise-943938504) | Bild schwarz: braucht mehr als 20 Mio. Iterationen |
| „Mandelbrot Deep Julia Morphing 22 (Golden Sphere)“ | Mandelbrot | 3.8e2608 | [Microfractal](https://www.deviantart.com/microfractal/art/Mandelbrot-Deep-Julia-Morphing-22-%28Golden-Sphere%29-886123409) | Kugel erkennbar, Inneres einfarbig (Färbung); gleicher Ort wie Fractalshades Beispiel 11 |
| „Mandelbrot Deep Julia Morphing 3“ | Mandelbrot | 4e261 | [Microfractal](https://www.deviantart.com/microfractal/art/Mandelbrot-Deep-Julia-Morphing-3-874207674) | wenig Struktur in 720p |
| „Electric cloud“ | Mandelbrot | 4.15e957 | [Microfractal](https://www.deviantart.com/microfractal/art/Electric-cloud-959357474) | wenig Struktur in 720p |
| „Underwater“ | Mandelbrot | 2.8e1057 | [Microfractal](https://www.deviantart.com/microfractal/art/Underwater-936487815) | Inneres einfarbig (Färbung) |
| „Bacterium“ | Mandelbrot | 1.2e273 | [Microfractal](https://www.deviantart.com/microfractal/art/Bacterium-933756032) | dichtes, verrauschtes Bild in 720p |
| „MDJM43: After The Sandstorm“ | Mandelbrot | 4e314 | [Microfractal](https://www.deviantart.com/microfractal/art/MDJM43%3A-After-The-Sandstorm-922604215) | dichtes, verrauschtes Bild in 720p |
| „MDJM40: Roses“ | Mandelbrot | 8e509 | [Microfractal](https://www.deviantart.com/microfractal/art/MDJM40%3A-Roses-908339820) | wenig Struktur in 720p |
| „MDJM37: Some Roots“ | Mandelbrot | 3.5e493 | [Microfractal](https://www.deviantart.com/microfractal/art/MDJM37%3A-Some-Roots-904562665) | wenig Struktur in 720p |
| „Mandelbrot Deep Julia Morphing 14“ | Mandelbrot | 9.62e1075 | [Microfractal](https://www.deviantart.com/microfractal/art/Mandelbrot-Deep-Julia-Morphing-14-885498923) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Deep Mandelbrot Set #036 Magnification=10^391.209“ | Mandelbrot | 1.62e391 | [olbaid-st](https://www.deviantart.com/olbaid-st/art/Deep-Mandelbrot-Set-036-Magnification%3D10%5E391.209-713697732) | wenig Struktur in 720p |
| „- Deep Mandelbrot Set 002 - 10^121“ | Mandelbrot | 3.75e120 | [olbaid-st](https://www.deviantart.com/olbaid-st/art/Deep-Mandelbrot-Set-002---10%5E121-674996007) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „- Deep Mandelbrot Set 010 - 10^181“ | Mandelbrot | 1.49e181 | [olbaid-st](https://www.deviantart.com/olbaid-st/art/Deep-Mandelbrot-Set-010---10%5E181-680327131) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Turd4k“ | Mandelbrot | 3e355 | [Kosmic-Stardust](https://www.deviantart.com/kosmic-stardust/art/Turd4k-1377924379) | wenig Struktur in 720p |
| „Silver Buckle 5k“ | Mandelbrot | 6e241 | [Kosmic-Stardust](https://www.deviantart.com/kosmic-stardust/art/Silver-Buckle-5k-1377498125) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Magnum Opus Dragon 2016 FF Contest Winner“ | Mandelbrot | 4.92e863 | [Kosmic-Stardust](https://www.deviantart.com/kosmic-stardust/art/Magnum-Opus-Dragon-2016-FF-Contest-Winner-630162143) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 77 Mio.) – in orte-spaeter.json |
| „Navigating by spokes in the Mandelbrot set: island“ | Mandelbrot | 9.01e40 | [Claude Heiland-Allen](https://mathr.co.uk/blog/2013-02-01_navigating_by_spokes_in_the_mandelbrot_set.html) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „rng3 (mdz fractal settings 0.1.2)“ | Mandelbrot | 1.73e49 | [James W. Morris](https://mathr.co.uk/mdz/gallery/#rng3) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Set Image 126.png“ | Mandelbrot | 1.48e251 | [Aokoroko](https://commons.wikimedia.org/wiki/File:Mandelbrot_Set_Image_126.png) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Set Image 128.png“ | Mandelbrot | 7.73e165 | [Aokoroko](https://commons.wikimedia.org/wiki/File:Mandelbrot_Set_Image_128.png) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Set Image 132.png“ | Mandelbrot | 1.15e200 | [Aokoroko](https://commons.wikimedia.org/wiki/File:Mandelbrot_Set_Image_132.png) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Gravity“ | Mandelbrot | 8.54e96 | [SeryZone](https://www.deviantart.com/seryzone/art/Gravity-502039557) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „S from S. Second try.“ | Mandelbrot | 2.17e1121 | [SeryZone](https://www.deviantart.com/seryzone/art/S-from-S.-Second-try.-505681382) | Form verschwommen, Inneres einfarbig |
| „Down The Rabbit Hole (2)“ | Mandelbrot | 1.44e1946 | [SeryZone](https://www.deviantart.com/seryzone/art/Down-The-Rabbit-Hole-%282%29-505527894) | Form verschwommen, Inneres einfarbig |
| „Higher Order Evolution. Saints Evolution of Julia.“ | Mandelbrot | 1.47e750 | [SeryZone](https://www.deviantart.com/seryzone/art/Higher-Order-Evolution.-Saints-Evolution-of-Julia.-504081503) | Form verschwommen, Inneres einfarbig |
| „2 Areas“ | Mandelbrot | 3.29e209 | [SeryZone](https://www.deviantart.com/seryzone/art/2-Areas-498647337) | wenig Struktur (Drehung 60° der Quelle nicht übernommen) |
| „S^7 Sunny place“ | Mandelbrot | 2.11e708 | [SeryZone](https://www.deviantart.com/seryzone/art/S%5E7-Sunny-place-446630004) | wenig Struktur in 720p |
| „Revolution of surrealism“ | Mandelbrot | 1.28e271 | [SeryZone](https://www.deviantart.com/seryzone/art/Revolution-of-surrealism-439555037) | Inneres einfarbig |
| „Fabric“ | Mandelbrot | 1.23e121 | [ignaciocalvo](https://www.deviantart.com/ignaciocalvo/art/Fabric-1400772008) | Ausschnitt verfehlt: nur Farbverlauf (Drehung −108° der Quelle, Konvention unklar) |
| „6spiked-doubledx6-ejs (James W. Morris)“ | Mandelbrot | 1.23e148 | [ignaciocalvo](https://www.deviantart.com/ignaciocalvo/art/6spiked-doubledx6-ejs-%28James-W.-Morris%29-1319332066) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „HookSpikeB14B 914E (mandelbrotEvolution)“ | Mandelbrot | 1e275 | [ignaciocalvo](https://www.deviantart.com/ignaciocalvo/art/HookSpikeB14B-914E-%28mandelbrotEvolution%29-1351670647) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Small Dog Spirit (mandelbrotEvolution)“ | Mandelbrot | 6e134 | [ignaciocalvo](https://www.deviantart.com/ignaciocalvo/art/Small-Dog-Spirit-%28mandelbrotEvolution%29-1246438028) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Hiden treasure from the Mandelbrot set“ | Mandelbrot | 1.5e51 | [deltaruka](https://www.deviantart.com/deltaruka/art/Hiden-treasure-from-the-Mandelbrot-set-541762771) | gleiche Vergrößerung wie Dinkydau „Julia set“, schwächeres Motiv |
| „11 Dimensions - Mandelbrot Fractal Zoom (4k 60fps)“ | Mandelbrot | 1.41e219 | [Maths Town](https://www.youtube.com/watch?v=Ujvy-DEA-UM) | gleicher Ort wie Dinkydau „11 dimensions“ (Original aufgenommen) |
| „Alpha - A Mandelbrot Fractal Zoom“ | Mandelbrot | 2.1e621 | [Maths Town](https://www.youtube.com/watch?v=xMTqyhgM3x8) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Retro Days - A Mandelbrot Fractal Zoom (8k 60fps)“ | Mandelbrot | 1.58e333 | [Maths Town](https://www.youtube.com/watch?v=6jItCI6QtMY) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Eye of the World - Mandelbrot Fractal Zoom [Depth “ | Mandelbrot | 4.16e1028 | [Maths Town](https://www.youtube.com/watch?v=ZiuZeBwamJ8) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „A Trip to Infinity - Mandelbrot Fractal Zoom (Dept“ | Mandelbrot | 1.22e1077 | [Maths Town](https://www.youtube.com/watch?v=fFyC68CIEio) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Glimpses of the magic behind the curtain - Kalles “ | Mandelbrot | 4.65e136 | [CommandLineCowboy](https://www.youtube.com/watch?v=_12DlRDID7M) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Lena Mandelbrot Zoom "Legendary Palette"“ | Mandelbrot | 2.51e58 | [CommandLineCowboy](https://www.youtube.com/watch?v=td-1H9sBKSw) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Zoom "Soft Stripes" \| Julia Morphing \| “ | Mandelbrot | 3.96e174 | [SeryZone Arts](https://www.youtube.com/watch?v=HqFhd-MCvm4) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Deep Zoom 2^742. July 2013. Mandel Mach“ | Mandelbrot | 2.31e223 | [SeryZone Arts](https://www.youtube.com/watch?v=h8ViBwr06mA) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Fast Zoom. July 2013. [3840x2160]“ | Mandelbrot | 4.35e186 | [SeryZone Arts](https://www.youtube.com/watch?v=GZCOOfNcfUg) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „SDF Super Deep Fractal zoom 10^384 [2560x1440]“ | Mandelbrot | 4.07e382 | [SeryZone Arts](https://www.youtube.com/watch?v=OvQugz1YDPI) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Zoom 10^185. [Full HD]“ | Mandelbrot | 1.7e184 | [SeryZone Arts](https://www.youtube.com/watch?v=LxRQIJOJtrQ) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot Deep Zoom 10^246 [Glitches] [2560x1440]“ | Mandelbrot | 3.5e246 | [SeryZone Arts](https://www.youtube.com/watch?v=KPezi8K6w_8) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „Mandelbrot zoom into denses spirals 10^218 - 75,00“ | Mandelbrot | 5.3e218 | [Fractal universe](https://www.youtube.com/watch?v=BjpI9Zqwalc) | geprüft OK, nicht aufgenommen (ähnliches Motiv schon in der Liste) |
| „The Hardest Trip - Mandelbrot Fractal Zoom“ | Mandelbrot | 7e1299 | [Maths Town](https://www.youtube.com/watch?v=LhOSM6uCWxk) | Bild schwarz: braucht mehr als 20 Mio. Iterationen – in orte-spaeter.json |
| „Mandelbrot hard zoom to 10^147, denses julia sets “ | Mandelbrot | 5.59e147 | [Fractal universe](https://www.youtube.com/watch?v=BKf9AXezblQ) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 200 Mio.) |
| „Mandelbrot zoom to 10^459 with minibrot zoom - 100“ | Mandelbrot | 7.99e459 | [Fractal universe](https://www.youtube.com/watch?v=b9kR2Rp8jhY) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 100 Mio.) |
| „[Legendary zoom] Mandelbrot and minibrot zoom 10E2“ | Mandelbrot | 1.6e223 | [Fractal universe](https://www.youtube.com/watch?v=8r7PMoThftM) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 10 Mrd.) |
| „[Legendary zoom] Hard mandelbrot zoom with recursi“ | Mandelbrot | 3.61e184 | [Fractal universe](https://www.youtube.com/watch?v=7RtdcmUhIpU) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 100 Mrd.) |
| „[Legendary zoom] Super Hard Mandelbrot zoom to 10E“ | Mandelbrot | 1.84e199 | [Fractal universe](https://www.youtube.com/watch?v=V_Iul3hPhXc) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 1,5 Mrd.) |
| „Mandelbrot Hard Julia morphing 250M iterations.“ | Mandelbrot | 6.12e245 | [Fractal universe](https://www.youtube.com/watch?v=2CfdtgOr0Vk) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 250 Mio.) |
| „The Hardest Mandelbrot Zoom in 2016 - New record, “ | Mandelbrot | 3.19e99 | [Fractal universe](https://www.youtube.com/watch?v=ModQ59muXmU) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 750 Mio.) |
| „Swirls of Color - A Mandelbrot Fractal Zoom to 1.5“ | Mandelbrot | 1.53e129 | [Mr. Madnelbrot](https://www.youtube.com/watch?v=WCCuvcFMYCU) | Bild schwarz: braucht mehr als 20 Mio. Iterationen (Quelle: 33,5 Mio.) – in orte-spaeter.json |
| „Density of the Spirals - Mandelbrot Fractal Zoom t“ | Mandelbrot | 2.3e305 | [Mr. Madnelbrot](https://www.youtube.com/watch?v=qBCpqkxL5hA) | Bild einfarbig, auch mit 20 Mio. Iterationen |
| „Islands of Spirals - A Mandelbrot Fractal Zoom to “ | Mandelbrot | 1e567 | [Mr. Madnelbrot](https://www.youtube.com/watch?v=PQKxtXDpgmI) | Bild einfarbig, auch mit 20 Mio. Iterationen |
| „Mandelbrot Zoom 10^106. Euphoria. [1280x720]“ | Mandelbrot | 5.87e107 | [SeryZone Arts](https://www.youtube.com/watch?v=n5GaNx7ZcPA) | Bild einfarbig, auch mit 20 Mio. Iterationen |
| „The Spirals  - -  - -  Mandelbrot fractal zoom in “ | Mandelbrot | 5.02e58 | [VictK](https://www.youtube.com/watch?v=2b2ECcW4VCw) | Bild einfarbig, auch mit 20 Mio. Iterationen |
| „Deep Mandelbrot zoom #040 Magnification = 10^2945 “ | Mandelbrot | 6.35e2945 | [Olbaid Fractalium](https://www.youtube.com/watch?v=S3ZjCNYPd2g) | Struktur zu fein für 720p, fast einfarbig |
| „12 - Burning Ship deep zoom“ | Burning Ship | 5.96e261 | [G. Billotey](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/12-burning_ship_deep.html) | ohne Scherungsmatrix stark gestreckt, Motiv nicht erkennbar |
| „15 - Burning Ship ultra-deep embedded Julia set“ | Burning Ship | 6.29e2430 | [G. Billotey](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/15-burning_ship-deepJulia_DEM.html) | ohne Scherungsmatrix gestreckt, Inneres einfarbig |
| „17 - "Perpendicular" Burning Ship“ | Perpendicular Burning Ship | 3.8e128 | [G. Billotey](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/17-perpendicular_burning_ship_DEM.html) | ohne Scherungsmatrix fast nur schwarze Fläche |
| „21 - "Perpendicular" Burning Ship: tree structures“ | Perpendicular Burning Ship | 5.35e29 | [G. Billotey](https://gbillotey.github.io/Fractalshades-doc/examples/batch_mode/21-perpendicular_burning_ship_trees.html) | ohne Drehung 120° und Scherung unruhig, Motiv nicht erkennbar |
| „A Burning Ship Fractal Zoom“ | Burning Ship | 1e167 | [Claude Heiland-Allen](https://mathr.co.uk/web/a-burning-ship-fractal-zoom.html) | Bild schwarz bzw. einfarbig, mit beiden Vorzeichen und 2 Mio. Iterationen |
| „et Gallery #8 'lines'“ | Burning Ship | 2.31e18 | [Claude Heiland-Allen](https://mathr.co.uk/web/et-gallery.html) | braucht starke Schermatrix, ohne sie nur Rauschen |
| „View from upstairs, the four prophets“ | Burning Ship | 1.5e90 | [jeroensnake](https://www.deviantart.com/jeroensnake/art/View-from-upstairs%2C-the-four-prophets-489672062) | als Burning Ship einfarbig; ist Celtic (aufgenommen) |
| „Burning Ship (8K+Smartphone Resolution)“ | Burning Ship | 3.56e12 | [MarkusAliasBob](https://www.deviantart.com/markusaliasbob/art/Burning-Ship-%288K%2BSmartphone-Resolution%29-1196349299) | nur ~10^12, Bild verrauscht |
| „KF gallery: Perpendicular burning ship - Koch curv“ | Perpendicular Burning Ship | 1e22 | [not stated](http://www.chillheimer.de/kallesfraktaler/fr_gallery.zip) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „KF gallery: Perpendicular burning ship - Secret tr“ | Perpendicular Burning Ship | 8.64e19 | [not stated](http://www.chillheimer.de/kallesfraktaler/fr_gallery.zip) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „KF gallery: Perpendicular burning ship - Secret tr“ | Perpendicular Burning Ship | 1.05e26 | [not stated](http://www.chillheimer.de/kallesfraktaler/fr_gallery.zip) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „KF gallery: Perpendicular burning ship - epic IFS“ | Perpendicular Burning Ship | 3e10 | [not stated](http://www.chillheimer.de/kallesfraktaler/fr_gallery.zip) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „KF gallery: Perpendicular burning ship - spirals a“ | Perpendicular Burning Ship | 2e17 | [not stated](http://www.chillheimer.de/kallesfraktaler/fr_gallery.zip) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „Trippy Tardigrade thread: "Engine block"-like loca“ | Burning Ship | 3.19e16 | [panzerboy](http://www.fractalforums.com/kalles-fraktaler-gallery/trippy-tardigrade/) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „Trippy Tardigrade thread: "Engine block2" (Kalles “ | Burning Ship | 1.3e16 | [Kalles Fraktaler](http://www.fractalforums.com/kalles-fraktaler-gallery/trippy-tardigrade/) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „Lizard tails“ | Celtic Mandelbar | 1.68e7 | [Kalles Fraktaler](http://www.fractalforums.com/kalles-fraktaler-gallery/lizard-tails/) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen; außerdem nur 1,7·10^7 |
| „Perpendicular burning ship - Ring“ | Perpendicular Burning Ship | 6.71e7 | [Kalles Fraktaler](http://www.fractalforums.com/kalles-fraktaler-gallery/perpendicular-burning-ship-ring/) | nur 6,7·10^7 und gestreckt |
| „Heart Leaf“ | Perpendicular Burning Ship | 8.91e17 | [Kalles Fraktaler](http://www.fractalforums.com/kalles-fraktaler-gallery/heart-leaf/) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen |
| „Buffalo IFS“ | Buffalo | 4.37e14 | [Kalles Fraktaler](http://www.fractalforums.com/kalles-fraktaler-gallery/buffalo-ifs/) | ohne KF-Streckung/Scherung (Ratio/Skew) nur Streifen oder Rauschen (beide Vorzeichen geprüft) |
| „Cubic Spiral Mask“ | Multibrot 3 | 1.6e40 | [jeroensnake](https://www.deviantart.com/jeroensnake/art/Cubic-Spiral-Mask-490779345) | Formel in der Quelle unklar („cubic“): als Multibrot 3 und als Burning Ship 3 (beide Vorzeichen) einfarbig |
| „Fire in the Grid - Burning Ship fractal Zoom“ | Burning Ship | 4.68e49 | [CommandLineCowboy](https://www.youtube.com/watch?v=tgSdLfNnwXo) | Vorzeichenvariante, einfarbig (Variante mit unveränderten Koordinaten aufgenommen) |
| „Big Top Aerogel - Burning Ship Fractal Zoom“ | Burning Ship | 2.32e77 | [CommandLineCowboy](https://www.youtube.com/watch?v=4xTwq2RQDtM) | Mini-Schiff mit flachem Fleck (vermutlich Renderfehler) – in orte-spaeter.json |
| „Motherships Docked - Burning Ship Zoom“ | Burning Ship | 3.92e56 | [CommandLineCowboy](https://www.youtube.com/watch?v=Fhjwcg0Kb-M) | Vorzeichenvariante, einfarbig |
| „The Volcano   - -  - -   Burning ship fractal zoom“ | Burning Ship | 5.98e197 | [VictK](https://www.youtube.com/watch?v=XXNXpFoetYs) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „Scuba - Fractal Zoom - Perpendicular Burning Ship“ | Perpendicular Burning Ship | 1.37e157 | [CommandLineCowboy](https://www.youtube.com/watch?v=TtWWtfma3hs) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „Coordinate Points - Fractal Zoom - Perpendicular B“ | Perpendicular Burning Ship | 5.47e98 | [CommandLineCowboy](https://www.youtube.com/watch?v=ie8TtlFaatM) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „Clubber and Deerfoot - Perpendicular Burning Ship “ | Perpendicular Burning Ship | 2.14e96 | [CommandLineCowboy](https://www.youtube.com/watch?v=jPoGvjbLkvM) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „Chippers the monk meets woodpecker - Fractal Zoom “ | Perpendicular Mandelbrot | 8.26e121 | [CommandLineCowboy](https://www.youtube.com/watch?v=7mpG68lWvtg) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „You Are Truth/Anima - Perpendicular Mandelbrot“ | Perpendicular Mandelbrot | 1.7e184 | [CommandLineCowboy](https://www.youtube.com/watch?v=O5rkfiOaUrE) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „Burning Ship Hardest Zoom 2^254 or 2.89*10^76. [25“ | Burning Ship | 2.89e76 | [SeryZone Arts](https://www.youtube.com/watch?v=TI-2DCp0OtM) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „The Otherside   - -  - -   Perpendicular mandelbro“ | Perpendicular Mandelbrot | 1.13e74 | [VictK](https://www.youtube.com/watch?v=s2_N_niVors) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „The Electricity  - -  - -  Buffalo fractal zoom in“ | Buffalo | 2.47e173 | [VictK](https://www.youtube.com/watch?v=FVvG6gFqbho) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json (beide Vorzeichen; eines lief in die Zeitgrenze) |
| „Zooms Compilation  - -  - -  Inverted Simonbrot, C“ | Celtic | 1.5e51 | [VictK](https://www.youtube.com/watch?v=umiEF3BmrvU) | Renderfehler in 0.1.0 (flache Flecken/Keile, vermutlich Perturbations-Glitch) – in orte-spaeter.json |
| „Telecom 12" - Fractal Zoom - Perpendicular Burning“ | Perpendicular Burning Ship | 6.93e128 | [CommandLineCowboy](https://www.youtube.com/watch?v=FsW2neZ3-ws) | Bild einfarbig, auch mit 2 Mio. Iterationen |
| „Sunset Buffalo - Buffalo Fractal Zoom“ | Buffalo | 3.6e221 | [Maths Town](https://www.youtube.com/watch?v=EwZcPsBxoTQ) | Vorzeichenvariante, einfarbig (Variante mit unveränderten Koordinaten aufgenommen) |
| „Lyapunov-fractal.png ('Zircon Zity')“ | Lyapunov | 4.44 | [BernardH](https://commons.wikimedia.org/wiki/File:Lyapunov-fractal.png) | Achsen vertauscht: rechte Bildhälfte außerhalb [0,4]; Variante mit Achsen laut Commons aufgenommen |
| „Lyapunov fractal segment.png ('Detail ... in the f“ | Lyapunov | 66.7 | [M01ecu1e](https://commons.wikimedia.org/wiki/File:Lyapunov_fractal_segment.png) | Spiegelbild der „Schwalbe“ (Folge AB statt BA) |
| „Tetration fractals - gallery image fig7.jpg“ | Potenzturm | 35.6 | [Paul Bourke](https://paulbourke.net/fractals/tetration/) | größtenteils schwarz/Streifen, Bourke-Abbruchbedingung weicht ab |
| „Tetration fractals - gallery image fig8.jpg“ | Potenzturm | 71.1 | [Paul Bourke](https://paulbourke.net/fractals/tetration/) | schwarz, Bourke-Abbruchbedingung weicht ab |
| „This Zoom Never Ends — Nova ∞ #Shorts“ | Nova | 50 | [Infinity Loop Fractals](https://www.youtube.com/watch?v=PyEgiADdLW8) | Mittelpunkt nur auf 4 Stellen, Bild unscharf getroffen |
| „Nova Fractal zoom at -0.5610029695, -0.78403.PNG“ | Nova | 100 | [Ahmad Adla](https://commons.wikimedia.org/wiki/File:Nova_Fractal_zoom_at_-0.5610029695,_-0.78403.PNG) | einfarbig (Zoom in der Quelle nicht angegeben) |
| „Nova Fractal zoom at 0.231565014, 0.514381289 (Man“ | Nova | 100 | [Ahmad Adla](https://commons.wikimedia.org/wiki/File:Nova_Fractal_zoom_at_0.231565014,_0.514381289_(Mandelbrot_Island).PNG) | wenig Struktur (Zoom in der Quelle nicht angegeben) |
| „Julia set zoom“ | Mandelbrot (Julia) | 1e13 | [defusix](https://www.youtube.com/watch?v=YOneAeBz8BQ) | bei 10^13 bereits blockig (f64-Grenze des Julia-Modus) |
| „Burning Ship Julia set for c=0.3+0.005i #fractal“ | Burning Ship (Julia) | 1 | [MatPhysDat](https://www.youtube.com/watch?v=5u-AyLR16II) | Vorzeichenvariante; Variante mit gespiegeltem c aufgenommen |

### 5.1 Für später (`orte-spaeter.json`)

Diese Orte sind in der Quelle sauber belegt, lassen sich aber mit Version 0.1.0 noch nicht darstellen. Nach P4 (Deep-Julia, mehr Iterationen, Glitch-Behebung) sollen sie neu geprüft werden.

| Ort | Formel | Zoom | Quelle | Warum noch nicht |
|---|---|---|---|---|
| Julia-Zoom „A Complex Place“ | Mandelbrot (Julia) | 1e61 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=W-kUseDUN7U) | Julia-Modus heute nur bis etwa 1e13, Julia-Parameter nur als f64 gespeichert. Nach P4 (Deep-Julia) prüfen. |
| Julia-Zoom aus dem Dreifach-Spiraltal | Mandelbrot (Julia) | 3.2e29 | [Escape Radius (YouTube)](https://www.youtube.com/watch?v=D8RQnWnelLA) | Julia-Modus heute nur bis etwa 1e13. Nach P4 prüfen. |
| Celtic-Julia „Connecto-Stix“ | Celtic (Julia) | 2.99e51 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=bOlAZEfQT80) | Julia-Modus heute nur bis etwa 1e13. Fractal-eXtreme-Plugin, Orientierung ungeprüft. |
| Buffalo-Julia | Buffalo (Julia) | 5.07e30 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=VUKOL3K_RJY) | Julia-Modus heute nur bis etwa 1e13. Fractal-eXtreme-Plugin: Vorzeichen von Re/Im ungeklärt (Re positiv). |
| KF e10000 | Mandelbrot | 1.73e10002 | [Kalles Fraktaler / Karl Runmo (YouTube, Ortsdatei e10000.kfr)](https://www.youtube.com/watch?v=WgzW_jr0xSw) | Jenseits der Zoomgrenze des Programms (MAX_ZOOM_LOG2 = 33000, etwa 1e9934). |
| KF e20004 | Mandelbrot | 1.28e20004 | [Kalles Fraktaler / Karl Runmo (YouTube, Ortsdatei e20004.kfr)](https://www.youtube.com/watch?v=W8jF0yTVCGM) | Jenseits der Zoomgrenze des Programms (etwa 1e9934). |
| Tiefes Minibrot (e15049) | Mandelbrot | 1.23e15049 | [SeryZone (DeviantArt)](https://www.deviantart.com/seryzone/art/Deep-Sky-Colored-Minibrot...-816882305) | Jenseits der Zoomgrenze des Programms (etwa 1e9934). |
| Eingeschlossene Seepferdchen-Julias | Mandelbrot | 7.34e1392 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Enclosed-strong-seahorse-Julias-806041729) | Braucht mehr als 20 Mio. Iterationen (Bild bleibt schwarz). |
| Elefanten-Schichten | Mandelbrot | 2.59e2406 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Elephant-shape-layer-alternating-evolution-739823500) | Braucht mehr als 20 Mio. Iterationen (Bild einfarbig). |
| Selbstähnlicher Drache | Mandelbrot | 6.19e2598 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Self-similar-Dragon-712311181) | Braucht mehr als 20 Mio. Iterationen (Bild einfarbig). |
| Drache (tiefe Version) | Mandelbrot | 2.36e1558 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Dragon-%28Deep-version%29-662507649) | Braucht mehr als 20 Mio. Iterationen (Bild einfarbig). |
| Bäume, wiederbesucht (2) | Mandelbrot | 5.14e9346 | [Dinkydau (DeviantArt)](https://www.deviantart.com/dinkydauset/art/Trees-Revisited...-Revisited-781651059) | Rechnung dauert länger als 2 Minuten (Zeitüberschreitung im Test). |
| Magnum-Opus-Drache | Mandelbrot | 4.92e863 | [Kosmic-Stardust (DeviantArt)](https://www.deviantart.com/kosmic-stardust/art/Magnum-Opus-Dragon-2016-FF-Contest-Winner-630162143) | Braucht etwa 77 Mio. Iterationen (Quelle); mit 20 Mio. schwarz. |
| Die härteste Reise | Mandelbrot | 7e1299 | [Maths Town (YouTube)](https://www.youtube.com/watch?v=LhOSM6uCWxk) | Mit 20 Mio. Iterationen schwarz. |
| Farbwirbel | Mandelbrot | 1.53e129 | [Mr. Madnelbrot (YouTube)](https://www.youtube.com/watch?v=WCCuvcFMYCU) | Quelle: 33,5 Mio. Iterationen; mit 12 Mio. schwarz. |
| Metallisch | Mandelbrot | 4.2e1324 | [Microfractal (DeviantArt)](https://www.deviantart.com/microfractal/art/Metallic-973357545) | Mit 20 Mio. Iterationen schwarz. |
| Der Vulkan | Burning Ship | 5.98e197 | [VictK (YouTube)](https://www.youtube.com/watch?v=XXNXpFoetYs) | Renderfehler in 0.1.0 (flache Flecken nahe der Achse). Nach P4/P5 prüfen. |
| Elektrizität | Buffalo | 2.47e173 | [VictK (YouTube)](https://www.youtube.com/watch?v=FVvG6gFqbho) | Renderfehler bzw. einfarbig in 0.1.0, Vorzeichen (KF 2.15.5) ungeklärt. |
| Celtic aus der Zoom-Sammlung | Celtic | 1.5e51 | [VictK (YouTube)](https://www.youtube.com/watch?v=umiEF3BmrvU) | Renderfehler in 0.1.0; Zuordnung der Koordinaten zum Videoabschnitt nur nach Reihenfolge. |
| Die andere Seite | Perpendicular Mandelbrot | 1.13e74 | [VictK (YouTube)](https://www.youtube.com/watch?v=s2_N_niVors) | Renderfehler in 0.1.0 (Bild halb schwarz, halb einfarbig). |
| Tauchgang | Perpendicular Burning Ship | 1.37e157 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=TtWWtfma3hs) | Renderfehler in 0.1.0 (flache Keile). |
| Keule und Hirschfuß | Perpendicular Burning Ship | 2.14e96 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=jPoGvjbLkvM) | Renderfehler in 0.1.0 (flache Keile). |
| Mönch trifft Specht | Perpendicular Mandelbrot | 8.26e121 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=7mpG68lWvtg) | Kleine Glitch-Strahlen in 0.1.0. |
| Schwerster Burning-Ship-Zoom 2013 | Burning Ship | 2.89e76 | [SeryZone Arts (YouTube)](https://www.youtube.com/watch?v=TI-2DCp0OtM) | Flacher Fleck im Mini-Schiff (vermutlich Renderfehler) in 0.1.0. |
| Koordinatenpunkte | Perpendicular Burning Ship | 5.47e98 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=ie8TtlFaatM) | Renderfehler in 0.1.0 (flache Keile). |
| Anima | Perpendicular Mandelbrot | 1.7e184 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=O5rkfiOaUrE) | Flacher Fleck im Minibrot (vermutlich Renderfehler) in 0.1.0. |
| Zirkuszelt | Burning Ship | 2.32e77 | [CommandLineCowboy (YouTube)](https://www.youtube.com/watch?v=4xTwq2RQDtM) | Flacher Fleck im Mini-Schiff (vermutlich Renderfehler) in 0.1.0. |

## 6. Formeln ohne Community-Orte und nicht übernommene Funde

### 6.1 Formeln, für die nichts gefunden wurde

| Formel | Ergebnis der Suche |
|---|---|
| Tricorn (Mandelbar), Tricorn 3 | Keine veröffentlichten Koordinaten gefunden, weder in Foren und Galerien noch auf YouTube. HPDZ erwähnt Tricorn-Animationen, nennt aber keine Orte und sperrt automatische Abrufe. |
| Herz-Mandelbrot | Nichts gefunden. Die KF-Galerie heißt zwar „Heart Leaf“, das ist aber ein Perpendicular-Burning-Ship-Ort (siehe dort). |
| Burning Ship 3 | Nur ein Kandidat mit unklarer Formel (jeroensnake, „Cubic Spiral Mask“). Als Multibrot 3 und als Burning Ship 3 mit beiden Vorzeichen ergab er nur einfarbige Bilder, siehe Abschnitt 5. |
| Newton z⁴ − 1, Newton z⁵ − 1, Newton sin(z), Halley z³ − 1 | Nichts mit Koordinaten gefunden. |
| Magnet II, cosh, Manowar, Spider, Barnsley II/III, Sierpiński | Nichts gefunden. Fractint-Dokumentation und Galerien zeigen nur Gesamtansichten ohne Zahlen. Die Fractint-Startwerte von Manowar und Spider weichen außerdem von unseren ab. |
| Collatz | Nur andere Interpolationen der Collatz-Funktion (Wikipedia, Commons), nicht unsere Formel |
| Glynn, Barnsley I, Newton z⁸ + 15z⁴ − 16 | Nur die Standardwerte (c = −0,2, Exponent 1,5; c = 0,6 + 1,1i; Gesamtansicht), die das Programm schon als Standardansicht hat |

### 6.2 Gefunden, aber nicht geprüft oder nicht übernommen

- **Höhere Potenzen** (Multibrot 8, 9, 10, 60, 100 von Maths Town, Mr. Madnelbrot, VictK): Diese Formeln hat das Programm nicht.
- **Hybride und Sonderformeln** (Möbius-Mandelbrot, „Multiple Folded“, Simonbrot, Nova der Potenz 7/8, NovaM, Fraqtive „Absolute Im.“): nicht im Programm.
- **Kehrwert-Mandelbrot von Maths Town (Ultra Fractal 6, Zoom 1e135):** Formelvariante nicht angegeben, Tiefe weit jenseits des Standard-Wegs. Nach N9 („Kehrwert-Mandelbrot tief“) neu prüfen.
- **Weitere Serien mit sehr ähnlichen Motiven:** Microfractal (75 Orte), olbaid-st (43), Dinkydau (83), Aokoroko (31), ignaciocalvo (39) und andere. Die Rohdaten (640 Kandidaten) liegen nicht im Projekt. Die Quellseiten stehen in den Tabellen, weitere Orte lassen sich mit derselben Methode nachholen.
- **Orte, die mehr als 20 Mio. Iterationen brauchen**, zum Beispiel Fractal universe „Legendary zoom“ (10 Mrd. bis 1 Billion Iterationen), Microfractal „Metallic“, „String theory“, „Golden zebra“ (Milliarden Iterationen) und Kosmic-Stardust „Magnum Opus“ (77 Mio.). Sie bleiben im Programm schwarz.

## 7. Die eingebauten Julia-Orte: Was sie sind und wo c liegt

Eine Julia-Menge gehört immer zu einem festen Punkt c. Liegt c **im** Mandelbrot-Apfelmännchen, ist die Julia-Menge zusammenhängend. Liegt c **außerhalb**, zerfällt sie in Staub. Je näher c am Rand liegt, desto reicher ist die Form. Die Lage von c wurde für diesen Bericht mit einer kleinen Rechnung bestimmt: Abstand zur Hauptkardioide und zum Periode-2-Kreis, Fluchttest mit 2 Mio. Iterationen.

| Name im Programm | c | Lage von c im Mandelbrot-Apfelmännchen | Vorschlag für den Text in der Oberfläche | Quelle für Name/Wert |
|---|---|---|---|---|
| San-Marco-Drache | −0,75 + 0i | Genau an der Einschnürung zwischen Hauptkörper (Kardioide) und Kopf (Periode-2-Kreis), am Eingang des Seepferdchentals. c liegt auf dem Rand (parabolischer Punkt), die Julia-Menge ist zusammenhängend. | „Julia-Menge zu c = −0,75: der Punkt, an dem Kopf und Körper des Apfelmännchens zusammenstoßen. Erinnert an die Kuppeln von San Marco samt Spiegelbild im Wasser.“ | MathWorld „San Marco Fractal“ (J(−3/4, 0)), PlanetMath „San Marco dragon“, Wikipedia „Mandelbrot set“ (c = −3/4 als Berührpunkt) |
| Feenstaub | 0,285 + 0,013i | Knapp außerhalb (Abstand ≈ 0,0012) der Spitze der Hauptkardioide bei c = 0,25, im **Elefantental**. Der Fluchttest entkommt nach 542 Schritten. Die Julia-Menge ist deshalb unzusammenhängender Staub, mit Spiralen, weil c so nah am Rand liegt. | „Julia-Menge zu einem Punkt knapp rechts der Herzspitze (Elefantental). Weil c gerade außerhalb liegt, zerfällt die Menge in spiralförmigen Staub.“ | Commons, Solkoll „Julia set (highres 02).jpg“ mit C = [0.285, 0.013]. Der Nachbar 0,285 + 0,01i ist ein exzellentes Bild auf Commons und steht in der Wikipedia-Galerie. |
| Douady-Kaninchen | −0,123 + 0,745i | Im oberen Periode-3-Kreis (dem „1/3-Ast“ oben auf dem Herzen), fast in dessen Mitte (Mitte ≈ −0,1226 + 0,7449i). Die Julia-Menge ist zusammenhängend und hat einen anziehenden 3-Zyklus. Deshalb treffen sich überall drei „Ohren“. | „Julia-Menge zu einem Punkt im oberen Periode-3-Kreis: An jedem Knoten treffen sich drei Ohren.“ | MathWorld „Douady's Rabbit Fractal“ (c = −0.123 + 0.745i), Mu-Ency „Douady Rabbit“ |
| Galaxie | −0,8 + 0,156i | Knapp außerhalb (Abstand ≈ 0,004) des Kopfes (Periode-2-Kreis), an dessen oberem rechtem Rand zum **Seepferdchental** hin. Der Fluchttest entkommt nach 251 Schritten, die Julia-Menge ist also Staub mit Spiralarmen. | „Julia-Menge zu einem Punkt knapp außerhalb des Kopfes, am Seepferdchental: zerfällt in Spiralarme wie eine Galaxie.“ | Wikipedia-Galerie „Julia set“ (c = −0.8 + 0.156i), John Burkardt (nach Peitgen/Jürgens/Saupe). Die Quellen nennen keine Lage, sie ist hier nachgerechnet. |
| Blitz | −0,7269 + 0,1889i | Knapp außerhalb (Abstand ≈ 0,004) der Hauptkardioide im **Seepferdchental**, nahe der Einschnürung zum Kopf. Der Fluchttest entkommt nach 430 Schritten, die Julia-Menge ist zerrissen. | „Julia-Menge zu einem Punkt im Seepferdchental, knapp außerhalb des Herzens: zerrissene, blitzartige Zacken.“ | Wikipedia-Galerie „Julia set“ (c = −0.7269 + 0.1889i). Commons, Eequor „Julia set (ice).png“ mit dem genaueren Wert −0,72689534770911… + 0,18888712904384…i, als „disconnected“ beschrieben. |
| Siegel-Scheibe | −0,390541 − 0,586788i | Genau auf dem Rand der Hauptkardioide (Abstand < 1e-5), untere Hälfte, beim inneren Winkel = Goldener Schnitt (θ ≈ 0,618). Die Julia-Menge hat eine Siegel-Scheibe: ein Gebiet, in dem sich die Punkte wie auf Ringen drehen, ohne je anzukommen. | „Julia-Menge zu einem Punkt auf dem Rand des Herzens beim Winkel des Goldenen Schnitts: Punkte kreisen endlos auf Ringen (Siegel-Scheibe).“ | MathWorld „Siegel Disk Fractal“ (c = −0.390541 − 0.586788i), Wikibooks „Fractals/Iterations in the complex plane“ (innerer Winkel = Goldener Schnitt) |

## 8. Auffälligkeiten im Programm (Version 0.1.0) für andere Pakete

1. **Zu wenige Iterationen ergeben ein einfarbiges Bild statt eines schwarzen.** Beispiele:
   - Dinkydau „Star“ (Mandelbrot, 2^1470,887): mit der Automatik (4 Mio.) einfarbig hellblau, mit 20 Mio. korrekt.
   - Derselbe Ort bei 2^700: mit 2 Mio. einfarbig, mit 20 Mio. korrekt.
   - Dinkydau „Dragon (surface version)“ (2^340,5): mit 1 bis 5 Mio. einfarbig, mit 20 Mio. korrekt. Die Automatik senkt danach auf 9 Mio.

   Für Nutzer sieht das aus wie ein falscher Ort. Ursache vermutlich: Pixel, die bei `max_iter` noch nicht entkommen sind, werden nicht als „innen“ gefärbt, oder das Histogramm wird entartet. **Für P1/P5:** einfarbige Bilder erkennen und Iterationen automatisch erhöhen, oder einen Hinweis „zu wenige Iterationen?“ zeigen.
2. **Die Iterationsautomatik schätzt bei dichten Orten (Formenstapeln, Julia-Verwandlungen) viel zu wenig.** Die Tiefenregel liefert bei 10^400 etwa 0,8 Mio., gebraucht werden 10 bis 20 Mio. Gespeicherte Orte bringen deshalb ihre Iterationszahl mit (siehe `max_iter` in der JSON-Datei). Diese Zahl muss beim Laden gelten.
3. **Färbung bei sehr tiefen „Form“-Orten:** Orte, deren Reiz im Inneren einer großen Form liegt (Dinkydau „Enclosed Peanuts“, „Spiral iteration Julia ghost“, „Trees Revisited“; Microfractal „Golden Sphere“), erscheinen in 720p mit dem Standardverlauf (Histogramm) als fast einfarbige Fläche. Die Originale sind mit 8k bis 16k und eigener Färbung gerendert. Diese Orte sind nur teilweise aufgenommen. Bessere Färbung für solche Orte, etwa Stripe- oder Log-Färbung mit Dichte (N10), würde mehr davon nutzbar machen.
4. **Die CPU ist bei tiefen Orten sehr langsam:** Dinkydau „Dragon“ bei 2^100 mit `compute: cpu` lief länger als 150 s (Zeitüberschreitung). Auf der GPU dauert derselbe Ort 14 s.
5. **Skew/Streckung:** Viele tiefe Burning-Ship-Orte aus KF und Fractalshades sind nur mit einer Scherung (Skew-Matrix) schön. Das Programm kann nur drehen. Eine Ansichtsmatrix wäre eine sinnvolle Erweiterung für die Betragsformeln.
6. **Renderfehler bei Betragsformeln:** Einige tiefe Orte zeigen große flache Flecken oder Keile, die nicht zum Motiv gehören. Typisch für nicht erkannte Perturbations-Glitches. Betroffen sind:
   - VictK „The Volcano“ (Burning Ship, 6e197),
   - CommandLineCowboy „Scuba“, „Coordinate Points“, „Clubber and Deerfoot“ (Perpendicular Burning Ship, 1e96 bis 1e157),
   - „Chippers“ und „Anima“ (Perpendicular Mandelbrot),
   - VictK „The Otherside“, „The Electricity“, Celtic aus „Zooms Compilation“.

   Sie stehen in `orte-spaeter.json` und eignen sich als Testfälle für P4/P5 (Glitch-Erkennung, BLA für Betragsformeln, Achsenfehler N10).
7. **Bildschirmfotos der Automatik setzen bei ausgeschaltetem Bildschirm aus** („Bildschirmfoto kam nicht an“). Der Bildexport (`export`) funktioniert weiter. Für lange unbeaufsichtigte Prüfläufe ist `export` die sichere Wahl.
8. **Lyapunov-Folge in der Ortsdatei:** Der Lader (`landmarks.rs`, `Record`) kennt kein Feld für die Folge. Die fünf Lyapunov-Orte brauchen `lyapunov_seq` (siehe Kopf dieses Dokuments).
