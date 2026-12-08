# QA Entdecken V2, Welle 1 (P7: E-A … E-F, KFR-Import)

- **Stand:** 2026-12-05
- **Rechner:** Ryzen 7 5700G (16 logische Prozessoren), RTX 3060 (Vulkan), Windows 10
- **Auftrag:** [roadmap-v2.md](../roadmap-v2.md), Paket P7; Entwurf [entwurf/entdecken-v2.md](../entwurf/entdecken-v2.md) (§10 Stand der Umsetzung); Mathematik [herleitung/entdecken-misiurewicz-ziele.md](../herleitung/entdecken-misiurewicz-ziele.md); Bedienung [benutzung.md](../benutzung.md) §7a; Engine [spec/engine.md](../spec/engine.md) §12
- **Skripte:** `crates/fz-app/scripts/v2-entdecken.json` (dunkel, 1280 × 800, alle Werkzeuge, 101 Aktionen) und `v2-entdecken-hell.json` (hell, 1920 × 1080, Bedienung über Tasten M, 2, I, F, H, Hilfe, Einstellungen), dazu ein Tiefenlauf (10⁷⁵, unten). Alle drei: **0 Fehler**. Bildschirmfotos (JPEG, 7 MB) in [v2-entdecken-qa/](v2-entdecken-qa/).

## 1. Mathematik (automatische Tests, Sollwerte aus Entwurf §5)

| Prüfung | Soll | Ergebnis | Test |
|---|---|---|---|
| Misiurewicz-Newton ab 0,05 + 0,95i, (q, p) = (2, 2) | Konvergenz auf i, D = 4 + 4i ± 10⁻⁹ | Punkt auf 10⁻³⁰ genau, D = 4 + 4i auf 10⁻⁹, < 12 Schritte | `misiurewicz::newton_finds_c_equals_i` |
| Festkomma jenseits von f64 | – | Start 10⁻⁵⁰ neben i, 320 Bit: Abstand zu i < 2⁻³⁰⁰ | `newton_is_exact_beyond_f64` |
| Spirale bei −0,10109636 + 0,95628651i | Typ (4, 1), arg D = 119,55° ± 0,01° | (4, 1), 119,55°, Punkt −0,101096363845622 + 0,956286510809142i (±10⁻¹²) | `devaney_point_m41` |
| Domänen + Newton um −0,7436 + 0,1318i, p ≤ 40 | M(30, 33) bei (−0,743608256744596, 0,131787411550946), < 1 s | gefunden (±10⁻¹²), \|D\| = 18,2287, Laufzeit Millisekunden | `seahorse_domains_find_m_30_33`, `structure::spiral_near_finds_m_30_33` |
| Selbstähnlichkeit bei c = i | Ringkorrelation mit Drehung arg D > 0,95 | > 0,95 (P7-Experiment 0,99); ohne Drehung < 0,8 | `self_similarity_at_c_equals_i` |
| Multibrot 3: `Z_3 = Z_2` | c² = ω − 1, Typ (2, 1), \|D\| = 3√3 | auf 10⁻¹² bzw. 10⁻⁹ | `multibrot_and_errors` |
| Formstufen-Ziel p39-Insel, Ansicht bei t = 0,5 | Stufe 1 bei t = 0,75 ± 0,005, Mitte `c_p − s/2` | t = 0,75 exakt, Stufe 2 bei 0,875; Mitte auf 10⁻³·\|s\| | `navigate::halving_rule_on_p39_island` |
| Größe der p39-Insel | 2,17·10⁻⁶ | ±2 %; Atom-Domäne 2^−12,8 (t = 0,68), Julia-Form t = 0,72 | `nucleus::details_match_newton_and_give_atom_domain`, `navigate::julia_form_with_atom_domain_is_plausible` |
| Kern p5060 (vorhanden) | Größe 1,1·10⁻⁴¹ | unverändert grün | `newton_finds_p5060_minibrot` |
| Inflection-Vorschau | punktsymmetrisch, `f + u²/ρ` pixelgenau | Symmetrie auf 10⁻⁶ Pixel, Formel auf 10⁻³ Pixel (|s| = 10⁻³⁰, Drehung 20°) | `inflection_preview_is_point_symmetric_and_exact` |
| Bewertungsmaße | Box-Dimension Gerade 1 ± 0,05, Rauschen 2 ± 0,1; Entropie flach = 0 | erfüllt | `metrics::box_dimension_of_line_and_noise`, `entropy_of_flat_and_varied_images` |
| Symmetrie nach „Form verdoppeln“ (p39) | m = 2 deutlich höher als vorher | Schwelle im Test: +0,15 und ≥ 0,4 (192 × 108, f64-Bild) | `shape_doubling_raises_twofold_symmetry` |
| Tiefe Bilder | – | Maße relativ zu `n_min`: Bild mit 40.000 Iterationen mehr bewertet wie das Original (±20 %) | `deep_images_are_measured_relative_to_n_min` |
| Live-Hinweis aus der Referenzwahl | – | Referenz der p39-Ansicht → Fund p39 mit Kern und Größe 2^−18,8; Julia-Modus: kein Fund | `fz-engine navigate::live_hint_comes_from_the_view_reference` |
| Ziele der Engine | – | Klick auf die p39-Insel → p39, Julia-Form · Formstufen · Minibrot, Stufe 1 2-fach | `minibrot_targets_follow_the_halving_rule` |
| KFR-Import | Zoom Z ⇔ Bildhöhe 4/Z | Re/Im/Zoom/Iterations, Zoom 3,4E1091 ohne Genauigkeitsverlust, Burning Ship mit gespiegeltem Im, unbekannter Typ → Mandelbrot mit Hinweis, Datei `.kfr` | `locfile::kfr_text_becomes_location`, `kfr_file_opens` |

Nicht umgesetzt (verschoben): Burning-Ship-Prüfwerte (E-H), Autopilot-Kriterien (E-G).

## 2. Oberfläche (Bildschirmfotos)

| # | Was | Beobachtung |
|---|---|---|
| [01](v2-entdecken-qa/01-was-ist-hier.jpg) | „Was ist hier?“ im Seepferdchental (Zoom 5.043) | 10 Minibrots (Ringe, an den Inseln zwischen den Seepferdchen), 6 Spiralen (an den Einrollungen der Schwänze), Ergebnisliste oben links, Live-Hinweis unten links; fertig in ≈ 50 ms |
| [02](v2-entdecken-qa/02-schild-expertenmodus.jpg) | Schild über einer Spirale im Expertenmodus | einfacher Text („dreht sich hier endlos, rechts herum“) + Fachangaben M(q, p), \|D\|, arg D, Drehung je Zoom × 10 |
| [03](v2-entdecken-qa/03-zielwahl.jpg), [04](v2-entdecken-qa/04-julia-form.jpg) | Klick auf einen Minibrot-Ring → Zielwahl mit drei Bildkarten; „Julia-Form“ gewählt | die Form um das Minibrot p35 erscheint zweifach punktsymmetrisch |
| [05](v2-entdecken-qa/05-abzweig-p39.jpg) … [07](v2-entdecken-qa/07-verdoppelt.jpg) | „Form verdoppeln“ an der p39-Insel (halbe Höhe s^0,5) | Sofort-Vorschau aus dem jetzigen Bild zeigt die doppelte Seepferdchen-Spirale; das echte Bild nach „Los“ (Zoom 35.446) stimmt mit der Vorschau überein – das bestätigt Halbierungsregel und Symmetriezentrum (E1) |
| [08](v2-entdecken-qa/08-vierfach-vorschau.jpg), [09](v2-entdecken-qa/09-vierfach.jpg) | zweiter Klick in einen Arm, Stufe 4-fach | Vorschau: vierfach symmetrisches Mandala; Ziel (Zoom 4,7·10⁷): Minibrot p80 mit acht Armen |
| [10](v2-entdecken-qa/10-spiralzentrum.jpg), [11](v2-entdecken-qa/11-spiralflug.jpg) | „Zum Spiralzentrum“ (S), Spiralflug (Umschalt+S) | Mitte auf der Einrollung; Spiralflug 4 s: Zoom 2^15,3 → 2^17,7, Drehung 67°, Bild immer scharf (Schritte im Takt der Rechnung) |
| [12](v2-entdecken-qa/12-interessant-karte.jpg) | Interessant-Karte (H) | ruhige Flächen abgedunkelt, Ränder und Fäden gelb bis rot, weiches Netz über 32 × 18 Kacheln |
| [13](v2-entdecken-qa/13-live-hinweis-1e75.jpg), [14](v2-entdecken-qa/14-zielwahl-1e75.jpg) | Live-Hinweis in 10⁷⁵ (Referenzwahl fand den Kern p20353) → Klick → Zielwahl | „Minibrot der Periode 20.353 hier im Bild (Zoom 1,82 · 10⁹⁷)“; Ziele: Julia-Form 2^229, Formstufen 2^287/306/315, Minibrot 2^323; Flug zum Minibrot 2,5 s Rechnung |
| [15](v2-entdecken-qa/15-was-ist-hier-1e75.jpg), [16](v2-entdecken-qa/16-spirale-1e75.jpg) | „Was ist hier?“ und „Spirale“ in 10⁷⁵ (400.000 Iterationen) | 4 Minibrots (p20353 … p41603), 7 Spiralen, „Du bist in einer Form mit 4-facher Symmetrie“ (Wert 0,92); Suche ≈ 15 s mit Fortschritt im Aufgaben-Kasten; Spiralzentrum ≈ 8 s (≈ 3 s ohne die Genauigkeitsreserve 2^200 für den Spiralflug) |
| [17](v2-entdecken-qa/17-zielwahl-hell-1920.jpg) … [19](v2-entdecken-qa/19-verdoppeln-hell-1920.jpg) | helles Design, 1920 × 1080, Bedienung über M, 2, I, F | gut lesbar; nach „Form verdoppeln“ meldet „Was ist hier?“ die 2-fache Symmetrie |
| [20](v2-entdecken-qa/20-hilfe-1920.jpg), [21](v2-entdecken-qa/21-einstellungen-1920.jpg), [22](v2-entdecken-qa/22-menue-entdecken.jpg) | F1-Hilfe, Einstellungen (Abschnitt „Entdecken“: Expertenmodus, Interessant-Karte), ☰ Menü → Entdecken | alle Werkzeuge mit Tastenkürzel im Menü, im Aufklappmenü der Werkzeugleiste und in der Hilfe |
| [23](v2-entdecken-qa/23-kfr-import.jpg) | KFR-Text eingefügt | „Ort aus Kalles Fraktaler übernommen (Mandelbrot, Zoom 2.500, 4.096 Iterationen)“ |

## 3. Messungen und Befunde während der Arbeit

| Befund | Wirkung | Behebung |
|---|---|---|
| Domänensuche mit q = 1 | Nahe einem Kern ist `Z_{p+1} − Z_1` exakt 0 → „Misiurewicz-Punkt“ = Kern | q ≥ 2 (q = 1 heißt `Z_p = 0`) |
| Domänen in 10⁷⁵ | Treffer waren die äußeren Spiralen, in deren Domänen der Ort liegt (Abstand 2⁻⁹⁰ … 2⁻¹⁶¹ bei halber Bildhöhe 2⁻²⁴⁹); Atom-Perioden lieferten winzige Differenzen ohne Misiurewicz-Punkt | Minimum erst nach Verlassen des Musters, nur Präperioden ab der Auflösung der Ansicht (`|Z_q'|·r > 2⁻¹⁰`), Perioden 2P, 3P; danach Funde im Bild (2⁻²⁵⁰ … 2⁻²⁶⁴) |
| Messpunkt im Inneren | Die Bildmitte in 10⁷⁵ liegt im Minibrot p20353: Orbit entkommt nie, keine Spirale | „Zum Spiralzentrum“ misst an 9 Punkten (Mitte, zwei Ringe); bricht nach einer gut sichtbaren Spirale ab (≈ 3 s statt 12,7 s) |
| „Spiralen“ mit \|D\| = 2²⁰ | markiert, aber im Bild nur Verzweigungen (Drehung < 30° je × 10) | Sichtbarkeit 45° … 500° je × 10; Spiralen an Mitte und Raster gesucht (die großen Seepferdchen-Spiralen werden gefunden) |
| Bewertung in der Tiefe | `log(1 + n)` fast konstant (n ≈ 40.000): Bildwert 0 in 10⁷⁵ | Maße mit `n − n_min` (wie die Färbung) |
| Spiralflug im freien Takt | 0,6 Verdopplungen/s neu beauftragt: nur grobe Vorschauen, Ecken ohne Bild | Schritt erst nach fertigem Bild, Animation so lang wie die letzte Rechenzeit |
| Live-Hinweis nach Verschieben | wiederverwendete Referenz meldete ein Minibrot außerhalb des Bildes | Hinweis nur, wenn der Kern im Bild liegt und ≥ 2⁵ tiefer ist; Hauptform (p = 1) nie |
| Atom-Domäne mit `|Z_q|/|Z_q'|` | 0,39 bei der p39-Insel (größer als die Ansicht) | `|Z_q|/|Z_p'|` (eigene Herleitung): 2^−12,8 |
| Bildschirmfotos | ein Lauf lieferte ab 14 s keine Fotos („Bildschirmfoto kam nicht an“), offenbar war das Fenster verdeckt | Wiederholung ohne Fehler |

## 4. Qualität

| Prüfung | Ergebnis |
|---|---|
| `cargo test --workspace` (RAYON_NUM_THREADS=4) | 268 bestanden, 0 fehlgeschlagen (vollständiger Lauf vor den letzten zwei kleinen Änderungen); danach `fz-core`, `fz-engine`, `fz-app` erneut: alle P7-Tests grün. Rot ist nur `fz-engine::tests::precision_limit_depends_on_compute_path` – Test und Umsetzung gehören zur laufenden Arbeit von P4-B (Deep-Weg für Julia/Lambda), nicht zu P7 |
| `cargo clippy --workspace --all-targets` | 0 Befunde in den P7-Dateien; die übrigen (u. a. `fz-gpu/tests/gpu/t_trans.rs`, `fz-core/src/hp_trans.rs`, `render/delta_rational.rs`) liegen in Dateien, an denen P4-A/P4-B gerade arbeiten |
| `cargo deny check licenses bans sources` | ok (keine neue Abhängigkeit) |
| Release-Build | ok |
| UI-Skripte | `v2-entdecken`, `v2-entdecken-hell`, Tiefenlauf 10⁷⁵: 0 Fehler. Die P1-Skripte (`v2-minibrot*.json`, `minibrot.json`) laufen unverändert: `{"do": "minibrot"}` wählt nach der Suche automatisch „Minibrot“ (Feld `choose`, Standard wie V1) |

## 5. Offen und Grenzen

- **Verschoben** (Auftrag): E-G Autopilot, „Symmetrie aufbauen“ (Julia-Morphing in n Stufen), E-H Entzerren/Burning Ship (ADR), E-I weitere Formeln, E-J Strukturkarte, P5-1 (Newton mit Perturbation für sehr große Perioden).
- **Spiralen in der Tiefe:** gefunden werden vor allem enge Spiralen der Periode 2 (440° je × 10); die großen Spiralen der äußeren Perioden (19, 23 …) in 10⁷⁵ noch nicht zuverlässig (Kandidatenwahl nach Domänenwert).
- **Julia-Form** kann flacher als die aktuelle Ansicht liegen (dann zoomt die Karte heraus), z. B. in 10⁷⁵.
- **Vorschau** „Form verdoppeln“ hat dunkle Ecken (Stellen außerhalb des jetzigen Bildes) und die Auflösung des jetzigen Bildes.
- **Spiralflug** endet an der berechneten Genauigkeit des Zentrums (Ziel „Zum Spiralzentrum“: Reserve 2²⁰⁰; aus einer Markierung: ≈ 2⁴⁰); erneut S rechnet weiter.
- **Satelliten-Knospen** werden nur ausgeschlossen, wenn ihr Mutter-Minibrot im selben Lauf gefunden wurde.
- KFR: Drehung, Scherung und Farben werden nicht übernommen; nur `FractalType` 0 und 1 sind zugeordnet.
- Live-Hinweis nur für Mandelbrot/Multibrot in der Parameterebene (die Referenzwahl anderer Formeln sucht keine Kerne).
