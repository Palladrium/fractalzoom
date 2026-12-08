# Glossar der Oberfläche (Deutsch → Englisch)

- **Stand:** 2026-12-08 (zweisprachige Oberfläche zur Veröffentlichung 2.0.0)
- **Wofür:** einheitliche Begriffe in der englischen Oberfläche. Wer Texte ergänzt oder ändert, hält sich an diese Tabelle.
- **Technik:** Der deutsche Text im Code ist der Schlüssel (`fz_i18n::tr("…")`, `trf!("… {} …", x)`, `n_("…")` in Konstanten), die englischen Texte stehen in `crates/fz-i18n/src/en/*.rs` (eine Datei je Bereich). Orte haben eigene Felder `name_en`/`description_en` in `crates/fz-app/data/orte.json`. Der Test `cargo test -p fz-i18n` findet fehlende, verwaiste und widersprüchliche Einträge sowie Platzhalter, die nicht zusammenpassen. Einzelheiten: [`crates/fz-i18n/src/lib.rs`](../crates/fz-i18n/src/lib.rs), Bedienung: [benutzung.md](benutzung.md) §10b.

## Stil

- **Britisches Englisch** wie im README: *colour, colouring, centre, licence* (Substantiv), *grey, favourite, behaviour*, Verben auf *-ise* (*optimise, visualise*).
- **Großschreibung:** Knöpfe, Menüeinträge, Reiter und Überschriften im *Sentence case* („Save image“, „My places“, nicht „Save Image“). Eigennamen und Formelnamen behalten ihre Schreibung (Burning Ship, Julia, Newton).
- **Ansprache:** direkt und freundlich wie im Deutschen („du“ → *you*), kurze Sätze, keine Fachsprache, wo das Deutsche keine hat.
- **Anführungszeichen:** „…“ → “…”; Auslassung „…“ bleibt `…` (Unicode), auch in „Bild speichern …“ → *Save image …*.
- **Zahlen:** Dezimalpunkt und Tausenderkomma (*1,234,567.5*); in Code nie selbst ersetzen, sondern `fz_i18n::dec`, `fz_i18n::thousands` bzw. `theme::zoom_label` nehmen. Wissenschaftliche Schreibweise *3.20 × 10¹⁵⁴* (deutsch *3,20 · 10¹⁵⁴*). Einheiten wie im Deutschen mit Leerzeichen: *12 s*, *75 %*, *2.1 GB*.
- **Große Zahlen:** deutsche *Billion* = englisch *trillion* (10¹²), *Milliarde* = *billion*, *Mio.* = *million* bzw. *M* (*12.4 M pixels*).
- **Tasten:** wie auf englischen Tastaturen.

## Tasten und Maus

| Deutsch | Englisch |
|---|---|
| Strg | Ctrl |
| Umschalt | Shift |
| Alt | Alt |
| Rücktaste | Backspace |
| Entf | Del |
| Pos1 | Home |
| Leertaste | Space |
| Eingabe(taste) | Enter |
| Pfeiltasten | arrow keys |
| Mausrad | mouse wheel |
| Klick, Doppelklick, Rechtsklick, Mittelklick | click, double-click, right-click, middle-click |
| Ziehen | drag |
| Umschalt+Ziehen | Shift+drag |

## Begriffe

| Deutsch | Englisch | Anmerkung |
|---|---|---|
| Fraktal, Fraktale (Reiter) | fractal, *Fractals* | |
| Farben (Reiter, Menü) | *Colours* | |
| Orte (Reiter) | *Places* | |
| Ansicht (Reiter, Menü) | *View* | |
| Datei, Navigation, Hilfe (Menü) | *File*, *Navigation*, *Help* | |
| ☰ Menü | ☰ *Menu* | |
| Seitenleiste | side panel | |
| Werkzeugleiste | toolbar | |
| Statuszeile | status bar | |
| Aufgaben-Kasten | task box | |
| Einstellungen | *Settings* | |
| Über Fractalzoom | *About Fractalzoom* | |
| Lizenzhinweise | licence notices | |
| Willkommenshinweis | welcome hint | |
| Datenordner, Protokoll | data folder, log | |
| Ort (Position, Ortsdatei, kopieren/einfügen/öffnen/speichern) | location | technische Position: *Copy location*, *Open location …*, *location file* |
| Ort (schöne Stelle), Sehenswürdigkeiten | place, landmarks | *Places* tab, *Landmarks* |
| Meine Fundorte | My places | |
| Merken, Diesen Ort merken | Bookmark, Bookmark this place | Knopf und Strg+B |
| Gesamtansicht | overview | Pos1 |
| Zurück / Vor | Back / Forward | |
| Hineinzoomen / Herauszoomen | Zoom in / Zoom out | |
| Rahmen aufziehen | drag a box | Rahmen-Zoom = *box zoom* |
| Verschieben | pan | |
| Drehung, drehen | rotation, rotate | |
| Auflösung beim Erkunden | exploring resolution | |
| Iterationen, Rechenschritte | iterations | |
| Detailtiefe | level of detail | |
| Julia-Menge, Julia-Modus | Julia set, Julia mode | |
| Apfelmännchen | Mandelbrot set | |
| Herz (Hauptkardioide), Kreis (Knospe) | main cardioid, bulb | in Ortsbeschreibungen |
| Seepferdchental, Elefantental | Seahorse Valley, Elephant Valley | |
| Minibrot, Minibrots | minibrot, minibrots | klein im Satz, groß am Anfang |
| Entdecken | Explore | Knopf, Menü; *Explore tools* |
| Vorschläge (in der Nähe) | suggestions (nearby) | |
| Minibrot – Ziel wählen, Zielwahl | Minibrot – choose target, target choice | |
| Julia-Form | Julia shape | |
| Form verdoppeln / vervierfachen / verachtfachen | Double the shape / Quadruple … / Octuple … | |
| Was ist hier? | What is here? | |
| Spiralzentrum, Spiralflug | spiral centre, spiral flight | |
| Interessant-Karte | interest map | |
| Live-Hinweis | live hint | |
| Tiefenleiste | depth bar | |
| Vielfalt-Galerie, Vielfalt | diversity gallery, *Diversity* | |
| Autopilot, Gefällt mir | autopilot, *I like this* | |
| ruhig ↔ abenteuerlich | calm ↔ adventurous | |
| Symmetrie aufbauen | Build symmetry | |
| Expertenmodus | expert mode | |
| Periode, Präperiode, Multiplikator | period, preperiod, multiplier | |
| Kern (eines Minibrots) | nucleus | |
| Färbung | colouring | |
| Farbverlauf, Verlauf | gradient | |
| Vorlage(n) | preset(s) | |
| Stil(e) | style(s) | 7 Stile |
| Farbpunkt | colour stop | |
| Sprung | jump | harter Wechsel im Verlauf |
| Verteilung | distribution | |
| Farbdichte | colour density | |
| Verschiebung (Farben) | offset | |
| Farben laufen lassen | Cycle colours | |
| Zufällige Farben | Random colours | |
| Bänder, Stufen, Trennlinien, Kantenhärte | bands, steps, separator lines, edge hardness | |
| Iterationsregeln | iteration rules | |
| Relief, Glanz, Metall | relief, gloss, metal | |
| Leuchtfäden | glowing filaments | |
| Streifen (Stripe Average) | stripes (stripe average) | |
| Innenfarbe | interior colour | |
| Kanten betonen | emphasise edges | |
| Schattierung | shading | |
| Belichtung, Kontrast, Sättigung | exposure, contrast, saturation | |
| Farbglättung | colour smoothing | |
| Innenerkennung, innen erkannt | interior detection, interior detected | |
| Tiefzoom: Genau / Schnell | deep zoom: Exact / Fast | |
| unendlich tief zoombar | infinitely deep zoom | Hinweis bei Formeln |
| Grenze der Rechengenauigkeit | precision limit | |
| Rechenweg | renderer | GPU / CPU |
| Grafikkarte, Prozessor | GPU, CPU | |
| Referenz, Referenzorbit | reference, reference orbit | |
| Vorschau, Pixel (Phase) | preview, pixels | |
| Bild speichern | Save image | |
| Kantenglättung | anti-aliasing | |
| Farbtiefe | colour depth | |
| Bildpunkte | pixels | |
| Zoomvideo | zoom video | |
| Schlüsselbild, Videobild | keyframe, video frame | |
| Ring-Schlüsselbilder | ring keyframes | |
| Ruhiges Leuchten | calm glow | |
| Farbanimation | colour animation | |
| Sanft anfahren und abbremsen | ease in and out | |
| PNG-Bildfolge | PNG sequence | |
| Im Hintergrund weiter | Continue in background | |
| Abbrechen, Schließen, Öffnen, Ordner zeigen | Cancel, Close, Open, Show folder | |
| Restzeit, noch ca. … | time left, about … left | |
| ca. | about | |
| Formel-Labor | formula lab | |
| Drehwinkel φ | rotation angle φ | |
| Regler | slider | |
| Startwert | start value | |
| Fahrplan | schedule | Newton-Hybrid |
| Hell / Dunkel (Farbschema) | Light / Dark | |
| Größe der Bedienelemente | UI size | |
| Sprache: Automatisch / Deutsch / English | Language: Automatic / Deutsch / English | Sprachnamen immer in der eigenen Sprache |
| Darstellung, Farbschema | Appearance, colour scheme | Einstellungen |
| Prozessor-Threads, GPU-Zeitscheibe | CPU threads, GPU time slice | |
| Beenden (Programm) / Beenden (Werkzeug, Autopilot) | Exit / Stop | `trc` trennt die beiden |
| Station (Autopilot) | station | |
| Wert, Feinheit (Vielfalt-Galerie) | score, fineness | |
| Sprungtabelle (BLA) | skip table | |
| Eigener Verlauf | Custom gradient | |
| Gleichmäßig (Verlauf) / Gleichmäßig (Videofarben) | Even out / Uniform | |
| Fachangaben zeigen | Show technical details | Expertenmodus |

## Prüfung (2026-12-08)

- **Vollständigkeit:** `cargo test -p fz-i18n` (Test `tabellen_vollstaendig`): Jeder Aufruf hat einen englischen Eintrag, keine verwaisten oder widersprüchlichen Einträge, gleiche Platzhalter und Ränder, kein Deutsch im Englischen. Dazu prüfen Tests in `fz-core`, `fz-color` und `fz-app`, dass jede Formel, Vorlage, jeder Stil und jeder der 221 Orte englische Texte hat.
- **Oberfläche:** UI-Skripte `crates/fz-app/scripts/v2-sprache.json` und `v2-sprache-groessen.json` in beiden Sprachen (Hintergrundmodus): alle Reiter, Menüs, Dialoge, Entdecken-Werkzeuge, Aufgaben-Kasten, Hinweise im Bild; 1280×800, 1600×900, 1920×1080, hell und dunkel, 100 % und 150 %; Umschalten Deutsch → Englisch → Automatisch ohne Neustart. Nichts läuft über oder wird abgeschnitten, was nicht auch im Deutschen gekürzt ist; Englisch ist fast überall kürzer. Behoben dabei: ☰ fehlte in der Schrift (Hilfe), „1 Zehnerpotenzen“ im Autopilot, überlappende Bildunterschriften in der Vielfalt-Galerie und abgeschnittene Kartennamen ohne „…“ (Zielwahl bei 150 %).
- **Bildschirmfotos** der englischen Oberfläche: [messungen/v2-i18n/](messungen/v2-i18n/).

## Gruppen der Fraktale

| Deutsch | Englisch |
|---|---|
| Mandelbrot & Potenzen | Mandelbrot & powers |
| Burning Ship & Verwandte | Burning Ship & relatives |
| Newton & Konvergenz | Newton & convergence |
| Exoten | Exotics |
| Klassiker | Classics |

## Stile (Färbungen)

| Deutsch | Englisch |
|---|---|
| Kupfer-Relief | Copper relief |
| Saphir | Sapphire |
| Neon-Filament | Neon filament |
| Konturbänder | Contour bands |
| Höhenlinien | Contour lines |
| Schwarze Ringe | Black rings |
| Seidenstreifen | Silk stripes |
