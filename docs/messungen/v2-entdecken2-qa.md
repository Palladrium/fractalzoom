# QA Entdecken V2, Welle 2 (Vielfalt-Galerie, Autopilot, Symmetrie aufbauen, Verbesserungen, neue Orte)

- **Stand:** 2026-12-06
- **Rechner:** Ryzen 7 5700G (16 logische Prozessoren), RTX 3060 (Vulkan), Windows 10
- **Auftrag:** Entdecken Welle 2 (Anforderung A1: Laien finden leicht schöne Stellen) – Vielfalt-Galerie (P5-3, MAP-Elites),
  Autopilot (E-G), „Symmetrie aufbauen“ (Julia-Morphing), Grenzen aus Welle 1, Orte für Formeln ohne Community-Orte.
- **Entwürfe:** [entwurf/entdecken-v2.md](../entwurf/entdecken-v2.md) §3.3, §3.10, §3.11, §10;
  [entwurf/v2-funktionen.md](../entwurf/v2-funktionen.md) §6. **Mathematik:**
  [herleitung/entdecken-misiurewicz-ziele.md](../herleitung/entdecken-misiurewicz-ziele.md) §5–8. **Bedienung:**
  [benutzung.md](../benutzung.md) §7a, §11. **Engine:** [spec/engine.md](../spec/engine.md) §17.
- **Skripte:** `crates/fz-app/scripts/v2-entdecken2.json` (dunkel, 1280 × 800) und `v2-entdecken2-hell.json` (hell,
  1920 × 1080, Bedienung über Tasten). Bildschirmfotos (JPEG) in [v2-entdecken2-qa/](v2-entdecken2-qa/).
- **Werkzeuge ohne Fenster:** `fractalzoom --vielfalt …` (Galerie rechnen) und `--bilder …` (Orte prüfen), benutzung.md §11.

## 1. Automatische Tests (neu in Welle 2)

| Prüfung | Ergebnis | Test |
|---|---|---|
| Archiv: beste Elite je Zelle, keine zwei Eliten mit gleichem Bild, Projektion und Filter, Varianten | erfüllt | `vielfalt::archive_keeps_the_best_and_rejects_duplicates` |
| Merkmalsklassen (Symmetrie, Dimension, Tiefe relativ zum Start), Strukturtyp aus Mutation bzw. Bild | erfüllt | `vielfalt::feature_classes` |
| Mutationswahl deterministisch bei festem Samen; ohne Strukturwerkzeuge nur Hinein/Zur Insel/Seitwärts/Heraus | erfüllt | `vielfalt::mutation_choice_is_deterministic_and_respects_formulas` |
| Inseln (Innenflächen) und Verzweigungen dreier Einzugsgebiete | Schwerpunkt ±0,6 px, Ausdehnung exakt | `vielfalt::islands_and_junctions_are_found` |
| Kachelpunkte folgen dem Detail, flaches Bild → kein Punkt | erfüllt | `vielfalt::points_follow_detail` |
| Orte als `orte.json`-Einträge, Zoomtext | erfüllt | `vielfalt::zoom_texts_and_records` |
| Autopilot: Weg linear im Zoom-Exponenten, Zielpunkt läuft gerade zur Mitte; Sperrgebiete; „Gefällt mir“ hebt Ähnliches (Bonus 1 → 2,5) und mehr Strukturziele | erfüllt | `autopilot::path_runs_from_start_to_target`, `blocked_areas_and_likes` |
| „Symmetrie aufbauen“: Ringpunkte im Bild, Radius 0,15 … 0,5 der halben Höhe, nach Detail | erfüllt | `morph::ring_points_prefer_detail_and_stay_in_the_picture` |
| Vorschau mit Umgebungsbild: Ecken nicht mehr dunkel, Mitte unverändert, Lage im Umgebungsbild | erfüllt | `preview::context_fills_the_corners` |
| Drehsymmetrie als Spitze: linearer Verlauf < 0,2, Kreise < 0,3, verdoppelte p39-Form 2-fach 0,57 | erfüllt | `metrics::smooth_gradients_are_not_symmetric_forms` |
| Gerichtetheit: Streifen > 0,8, Seepferdchental < 0,5, Abzug 1 bis 0,38 | erfüllt | `metrics::stretched_images_are_marked_as_anisotropic` |
| Julia-Form nie flacher als die Ansicht; drei Karten in wachsender Tiefe | flach: Julia-Form · verdoppeln · Minibrot; tief: verdoppeln · vervierfachen · Minibrot; tiefer als alle Stufen: nur Minibrot | `navigate::julia_form_never_zooms_out` |
| Mehrere Minibrots auf einmal (`MinibrotsAt`) an der p39-Insel | ≤ 4 verschiedene Kerne, jeder mit Formstufe 1 tiefer als die Ansicht | `fz-engine navigate::many_minibrots_on_a_ring` |
| Spiralen im Seepferdchental, M(30, 33) über `spiral_near` | unverändert grün (Perioden jetzt 1 … 40, frühe Domänen) | `structure::tests::*` |
| Alle mitgelieferten Orte lesbar (jetzt 221) | grün | `landmarks::every_shipped_place_parses` |

## 2. Messungen

| Messung | Ergebnis |
|---|---|
| Vielfalt-Galerie, Seepferdchental 5·10³, Standardbudget (60 s / 150 Bilder), RTX 3060 | 152 Bilder in 9,5 s, 61 Stellen, **13 von 20 Feldern** (UI-Lauf); ohne Fenster 14/20 in 3,6 s, tiefste Stelle 2,8·10⁴⁸ |
| dieselbe, Seepferdchental 10⁶ (Entwurf §6.5) | 150 Bilder in 8,8 s, 52 Stellen, **13 von 20 Feldern**, tiefste Stelle 8,6·10⁴⁹ |
| dieselbe, Burning Ship 10¹⁰ (drei Startorte) | **nur 1–3 Felder**: Fast alle Kinder sind dichter Staub (Dimension > 1,95) oder gestreckt; Abnahme „≥ 50 %“ nicht erreicht (siehe §5). Ohne Strukturwerkzeuge gibt es ohnehin nur drei Zeilen (höchstens 12 Felder) |
| Galerie ohne Fenster, 60 s / 1.000 Bilder, `--tief`, Formeln ohne Strukturwerkzeuge | Tricorn 1.000 Bilder in 22 s, 10 Felder, tiefste Stelle 8·10⁵⁹; Newton z⁴/z⁵/sin je 1.000 in 35–51 s; Burning Ship 3 1.000 in 24 s, tiefste 4,7·10⁵⁹ |
| „Trittsteine“ (Tiefe in Dekaden statt vier Klassen), Tricorn 600 Bilder | vorher kein Lauf tiefer als ×10³ (246 von 270 Abweisungen „schlechter als die Elite“), nachher 2,4·10⁴¹ in 12 s |
| Autopilot, Seepferdchental, GPU | 8 Stationen in 18 s, 17 Zehnerpotenzen tief (2^12,3 → 2^69,5), darunter Spirale, Form verdoppeln, Julia-Form; „Zurück“ springt zur vorigen Station und meidet das Ziel |
| „Symmetrie aufbauen“, p39-Insel nach „Form verdoppeln“ | Stufe 1: 6 Vorschläge in ≈ 1,5 s (p80 … p107); Stufe 2 bei 2^23,1 (p185 …); „2 Schritte automatisch“ bis 2^52,5 (Kern p347) in 2,5 s |
| „Was ist hier?“ in 10⁷⁵ (p20353, 400.000 Iterationen) | 4 Minibrots und **beide großen Spiralen** (M(40707, 39), Pixel (121, 309) und (1158, 410), Bildzentren der Spiralen (127, 307) und (1153, 400)) plus eine dritte; 9 s (Welle 1: 15 s, nur kleine Spiralen) |
| Zielwahl in 10⁷⁵ (Julia-Form läge flacher) | Karten Form verdoppeln 3,1·10⁸⁶ · vervierfachen 1,3·10⁹² · Minibrot 1,8·10⁹⁷, keine zoomt heraus |
| UI-Skripte `v2-entdecken2.json` (dunkel, 1280 × 800) und `v2-entdecken2-hell.json` (hell, 1920 × 1080) | **0 Fehler**, 55 s bzw. 31 s |

## 3. Oberfläche (Bildschirmfotos)

| # | Was | Beobachtung |
|---|---|---|
| [01](v2-entdecken2-qa/01-g02-galerie-fertig.jpg) | Vielfalt-Galerie, dunkel, 1280 × 800 | 4 Zeilen (Beckengrenze entfällt bei Mandelbrot, solange leer), Spalten mit absoluten Zoomwerten, Budget-Regler, Filter, Fortschritt; alle Karten ohne Rollen sichtbar |
| [02](v2-entdecken2-qa/02-g04-varianten.jpg) | Rechtsklick: Varianten eines Felds | gleiche Art und Tiefe, verschiedene Symmetrie/Feinheit |
| [03](v2-entdecken2-qa/03-a02-autopilot-weiter.jpg), [12](v2-entdecken2-qa/12-h04-autopilot-gefaellt.jpg) | Autopilot, dunkel und hell | Bedienfeld oben: Gefällt mir (Zähler), Zurück, Pause, Als Video speichern, Beenden, Regler ruhig ↔ abenteuerlich |
| [04](v2-entdecken2-qa/04-a05-als-video.jpg) | „Als Video speichern“ | Video-Dialog mit „Eigener Zoom“ = Startzoom des Flugs bis zum Ende des Flugs |
| [05](v2-entdecken2-qa/05-m00-verdoppeln-ecken.jpg) | „Form verdoppeln“ mit Umgebungsbild | keine dunklen Ecken mehr (Welle 1: dunkel) |
| [06](v2-entdecken2-qa/06-m01-vorschlaege.jpg), [13](v2-entdecken2-qa/13-h06-symmetrie-vorschlaege.jpg) | „Symmetrie aufbauen“: sechs Vorschläge in einer Reihe | jede Karte zeigt die Form nach dem Schritt; Automatik 1–6 |
| [07](v2-entdecken2-qa/07-m04-ergebnis.jpg) | nach drei Stufen (2^52,5) | gemorphte, punktsymmetrische Form |
| [08](v2-entdecken2-qa/08-j01-zielwahl-tief.jpg) | Zielwahl in 10⁷⁵ | Form verdoppeln · vervierfachen · Minibrot (statt einer Julia-Form, die herauszoomen würde) |
| [09](v2-entdecken2-qa/09-j02-was-ist-hier-tief.jpg) | „Was ist hier?“ in 10⁷⁵ | Spiralmarken auf beiden großen Spiralen (links, rechts) und oben rechts |
| [10](v2-entdecken2-qa/10-z01-menue-entdecken.jpg) | ☰ Menü → Entdecken | neue Einträge mit Tasten G, A, B und „Letzten Flug als Video …“ |
| [11](v2-entdecken2-qa/11-h02-galerie-fertig.jpg) | Galerie, hell, 1920 × 1080 | gut lesbar, Karten zentriert |
| [14](v2-entdecken2-qa/14-neue-orte.jpg) | alle 45 neuen Orte (960 × 540 gerendert, verkleinert) | Reihenfolge wie in `orte.json` |
| [15](v2-entdecken2-qa/15-burning-ship3-mit-gerichtetheit.jpg), [16](v2-entdecken2-qa/16-tricorn3-ohne-gerichtetheit.jpg) | Galerie-Funde mit und ohne Abzug für Gerichtetheit | ohne Abzug fast nur gestreckte Streifen (Tricorn 3), mit Abzug Mini-Schiffe und Sternäste (Burning Ship 3) |

## 4. Neue Orte (`crates/fz-app/data/orte.json`, Quelle „Fractalzoom Entdecken“)

Gefunden mit `fractalzoom --vielfalt <formel> --tief` (60 s, 1.000 Bilder; C3-Formeln flach ohne `--tief`, 45 s), Kandidaten
je Art in 960 × 540 gerendert (`--bilder`) und **jeder einzeln angesehen**. 45 Orte für 17 Formeln:

| Formel | Zahl | Orte (Zoom) |
|---|---|---|
| `tricorn` | 3 | Blitzast im Tricorn (3.3797·10^32); Doppelbogen im Tricorn (6.9377·10^58); Fadenzweig im Tricorn (4.7564·10^59) |
| `newton4` | 3 | Blütenstern (Newton z⁴) (5.7680·10^29); Doppelblüte (Newton z⁴) (2.2937·10^19); Perlenstern (Newton z⁴) (1.4672·10^6) |
| `newton5` | 2 | Speichenrad (Newton z⁵) (1.0491·10^58); Rad mit Blüte (Newton z⁵) (2.4314·10^5) |
| `newton_sin` | 3 | Strudel (Newton sin) (1.9278·10^14); Tiefer Strudel (Newton sin) (3.0292·10^37); Bänderbogen (Newton sin) (3.6708·10^34) |
| `halley3` | 2 | Blasenkette (Halley) (2.6428·10^4); Blaue Blase (Halley) (1.1109·10^8) |
| `magnet2` | 3 | Ring im Schaum (Magnet II) (6.2661·10^18); Goldperlen im Schaum (Magnet II) (4.3913·10^14); Schaumküste (Magnet II) (3.3164·10^21) |
| `cosh` | 3 | Fächer um die Insel (cosh) (8.1508·10^37); Tiefe Federfächer (cosh) (1.1578·10^40); Fächerkranz (cosh) (3.2215·10^9) |
| `glynn` | 3 | Leuchtendes Blatt (Glynn) (3.8957·10^31); Blätterzweig (Glynn) (2.1793·10^23); Linsenfeld (Glynn) (3.3179·10^14) |
| `newton8` | 2 | Fächerkrone (Newton z⁸ + 15z⁴ − 16) (3.8055·10^32); Perlenfächer (Newton z⁸ + 15z⁴ − 16) (6.8037·10^30) |
| `buffalo` | 3 | Schneeflockenwolke (Buffalo) (3.1571·10^37); Flockenband (Buffalo) (6.7089·10^59); Flockenkreuz (Buffalo) (8.3804·10^19) |
| `burning_ship3` | 4 | Mini-Schiff mit Strahlenkranz (Burning Ship 3) (5.1920·10^6); Kreuzäste in der Tiefe (Burning Ship 3) (4.7000·10^59); Astgitter (Burning Ship 3) (4.1713·10^40); Schiff im Sternennetz (Burning Ship 3) (1.1538·10^5) |
| `manowar` | 3 | Federband (Manowar) (237.036); Federrückgrat (Manowar) (291.386); Fadeninsel (Manowar) (718.420) |
| `spider` | 2 | Spiraltunnel (Spider) (1.2783·10^4); Tiefer Spiraltunnel (Spider) (5.0226·10^10) |
| `barnsley2` | 2 | Netzbrücke (Barnsley II) (6.9882·10^4); Netzkreuzung (Barnsley II) (2.5029·10^4) |
| `sierpinski` | 2 | Dreieckstreppe (Sierpiński) (1.0437·10^5); Dreiecksterrassen (Sierpiński) (7.8701·10^5) |
| `tricorn3` | 3 | Mini-Tricorn im Fadenkranz (Tricorn 3) (8.7871·10^4); Kopie über dem Fadenfeld (Tricorn 3) (5.9617·10^4); Fadenpfad (Tricorn 3) (1.2876·10^4) |
| `perpendicular_celtic` | 2 | Insel im Flockenhof (Perpendicular Celtic) (1.6044·10^4); Flockenwolken (Perpendicular Celtic) (1.9342·10^58) |

- **Tief** (≥ 10²⁹): Tricorn, Newton z⁴/z⁵/sin/z⁸, Magnet II (10²¹), cosh (10⁴⁰), Glynn (10³¹), Buffalo (10⁶⁰), Burning Ship 3 (10⁶⁰), Perpendicular Celtic (10⁵⁸).
- **Flach mit Absicht:** Manowar, Spider, Barnsley II, Sierpiński (≤ 10¹¹) – deren Tiefzoom-Wege baut P4-C3 gerade um; Tricorn 3 (10⁴–10⁵) und Halley (10⁸): tiefer nur gestreckte Streifen bzw. Wiederholung.
- **Nicht aufgenommen:** Herz-Mandelbrot (alle Funde bis in flache Tiefen gestreckt oder verrauscht; ohne Abzug für Gerichtetheit nur Streifen, mit Abzug verwarf die Galerie schon das Startbild), Celtic Mandelbar (Funde detailarm), Barnsley III (nur Streifen). Diese Formeln brauchen Entzerren (E-H, ADR).

## 5. Befunde und Grenzen

| Befund | Wirkung | Behebung |
|---|---|---|
| Spiralen in der Tiefe: globale Domänen-Minima bei winzigen Verzierungen kurz vor der Flucht | große Spiralen fehlten, Newton scheiterte oft | frühe Domänen mit Newton-Abstandsschätzung (Herleitung §5) |
| große Spiralen sind fast parabolisch (\|D\| = 2^0,05) | beim Spiralflug ≈ 12.000° je Zoom × 10 | frühe Spiralen gelten ab 45° als sichtbar; Spiralflug begrenzt die Drehung auf 90° je Schritt |
| Archiv mit vier Tiefenklassen | Lauf blieb flach | Tiefe in Dekaden (Trittsteine), höchstens 160 Stellen |
| Drehsymmetrie als Korrelation | glatte Bilder „8-fach“ | Spitze gegen Nachbarwinkel |
| Gestreckte Tiefen (Tricorn 3, Herz, Celtic-Varianten, Burning Ship 3) | Galerie voller Streifen | Gerichtetheit über 4 × 4-Blöcke, Abzug bis 15 % |
| Formeln ohne Newton (Tricorn, Burning Ship 3 …) | keine Mini-Kopien | Mutation „Zur Insel“ (Innenflächen) bzw. Verzweigung bei Newton & Co.; Autopilot ebenso |
| Startbild abgewiesen | Lauf endete sofort | Startbild zählt immer |
| Glynn-Orte | `julia` im Ortseintrag abgewiesen (Glynn hat keinen Julia-Modus) | Ortseinträge ohne `julia` für solche Formeln |
| GPU-Färbepass zeitweise ungültig (9 Speicherpuffer, Grenze 8; Arbeit des Video-Pakets) | Engine fiel während eines Teils der Arbeit auf die CPU zurück | nicht in meinen Dateien; inzwischen wieder GPU |

**Offen:**
- Burning Ship (und andere Betragsformeln) in 10¹⁰: Galerie füllt nur wenige Felder; gestreckte Tiefen brauchen Entzerren (E-H, ADR).
- Strukturtyp „Spirale“/„Minibrot“ für Formeln ohne Newton nur aus dem Bild (Innenanteil), Symmetrie-Zeilen dort selten.
- Autopilot: „Als Video speichern“ ist ein Zoom in das Ende des Flugs (der Video-Dialog kennt keine Wege mit wechselnder Mitte).
- Morph-Vorschläge sind durch die Abbildung immer genau 2-fach symmetrisch; die Rangfolge entscheidet nur die Detailfülle.
- Archiv-Speicher bis ≈ 80 MB (160 Stellen) im laufenden Programm.

## 6. Qualität

| Prüfung | Ergebnis |
|---|---|
| `cargo test --workspace --release` | **361 bestanden, 0 fehlgeschlagen**, 78 ignoriert (Stand der Arbeitskopie 2026-12-06, mit den laufenden Änderungen anderer Pakete) |
| `cargo clippy -p fz-app -p fz-engine -p fz-core --all-targets` | 0 Befunde in den Dateien dieser Welle (`discover/*`, `navigate.rs`, `structure.rs`, `misiurewicz.rs`, `ui_menu.rs`, `ui_toolbar.rs`, `ui_main.rs`, `script.rs`, `tasks.rs`, `main.rs`); übrige Befunde in `hp_lyap.rs`, `rotfold.rs`, `fz-video/job.rs` (andere Pakete) |
| `cargo deny check licenses bans sources` | ok (keine neue Abhängigkeit) |
| Release-Build | ok |
| UI-Skripte | `v2-entdecken2`, `v2-entdecken2-hell`: 0 Fehler |

