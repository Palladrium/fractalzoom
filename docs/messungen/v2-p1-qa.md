# QA Paket P1 (V2): Oberfläche und Robustheit

- **Stand:** 2026-12-05
- **Rechner:** Ryzen 7 5700G (16 logische Prozessoren), RTX 3060 (Vulkan), Windows 10
- **Auftrag:** [roadmap-v2.md](../roadmap-v2.md), Paket P1 (N1, N3–N7, N11–N15, Genauigkeitsgrenze, Farbanimation im Video)
- **Skripte:** `crates/fz-app/scripts/v2-*.json` (Aufruf siehe [benutzung.md §11](../benutzung.md)); Bildschirmfotos in [v2-p1-qa/](v2-p1-qa/)

## 1. Video im Hintergrund (N15, Nutzerbericht)

**Bericht:** 1080p-Video (60 Bilder/s, 1 min) einer tiefen Stelle (≈ 10¹³⁵, ≈ 11 Mio. Iterationen, 466 Schlüsselbilder), „Im Hintergrund weiter“, weiter gezoomt, Pos1 → Anzeige blieb bei „Schlüsselbild 1 von 466 (61 %) · Videobild 0 von 3.600“; der wieder geöffnete Dialog warnte „Start und Ziel liegen zu nah beieinander“.

**Nachgestellt** mit V1 (`fractalzoom-v1.exe`): 10⁹⁷, 1 Mio. Iterationen, 720p, 4 s. Nach 60 s: „Schlüsselbild 1 von 323 (93 %)“, keine Bewegung mehr ([00](v2-p1-qa/00-v1-haengt-bei-schluesselbild-1.jpg)).

### Ursachen

| # | Ursache | Wirkung | Behebung |
|---|---|---|---|
| U1 | Alle Schlüsselbilder erbten die **Iterationen des Ziels**. Ohne Innenerkennung rechnet jedes Innenpixel der flachen Schlüsselbilder alle Iterationen (11 Mio.). | Schlüsselbild 1 (Übersicht, 3840 × 2160 im Nutzerfall) braucht Stunden; der Fortschritt steht bei dem Anteil der entkommenen Pixel (61 % bzw. 93 %). **Hauptursache.** | Iterationen je Schlüsselbild nach der Tiefenregel mit einwachsender Verstärkung, Rückmeldung aus der Farbvorschau (99,5-%-Quantil), engine.md §10. Schlüsselbild 1 im Nachbau: **0,37 s** statt > 1 h. |
| U2 | **BLA-Tabellen** wurden für jeden kleineren Bildradius wiederverwendet. Ein Video nutzt eine Referenz für alle Tiefen, flach → tief: Die Tabelle des ersten flachen Schlüsselbilds galt für alle tiefen. | Tiefe Schlüsselbilder 10- bis 20-mal langsamer (1,2–2,8 s statt 0,1 s bei 852 × 480). | Wiederverwendung nur bis 16-facher Radius (engine.md §9.1). 240p-Video aus 10⁹⁷: **254 s → 54 s**. |
| U3 | Bildaufträge rechneten nur, wenn die **Ansicht nichts zu tun** hatte. | Beim Dauer-Zoomen stand das Video still. | Mindestanteil ¼ für Aufträge (`schedule_step`). Test `background_job_progresses_while_view_is_busy`: Auftrag fertig nach **0,65 s** während 42 Ansichtswechseln; mit Anteil 0 (altes Verhalten) nach 40 s noch nicht fertig (Test schlägt fehl). |
| U4 | Die Bildaufträge des Videos gingen über **UI-Frames** (`pump` in `poll_video`). | Bei blockierter Oberfläche (Dateidialog, Fenster verschieben) kein Nachschub; minimiert nur dank `logic()`. | `JobSubmitter`: Video- und Export-Thread reichen selbst ein; Export schreibt das PNG im eigenen Thread. |
| U5 | Referenzen konnten verloren gehen: Der allgemeine Zwischenspeicher (4 Einträge) wird beim Erkunden überschrieben; `finished_refs` warf beim Aufräumen auch Ergebnisse weg, auf die ein Auftrag wartete. | Neuberechnung der teuren Referenz je Schlüsselbild bzw. Fehler „Referenzrechnung verschwunden“. | `job_refs` (Referenzen der Hintergrundaufträge festhalten), Aufräumen schont wartende Ergebnisse. |
| U6 | Der Video-Dialog prüfte bei laufendem Video die **aktuelle Ansicht**. | Falsche Warnung „Start und Ziel liegen zu nah beieinander“, falsche Schätzung. | Dialog zeigt Ziel, Start, Dateiname und Schätzung des laufenden Videos ([02](v2-p1-qa/02-video-dialog-zeigt-laufendes-video.jpg)). |
| – | `Surface::configure – Failed to wait for GPU to come idle` im Protokoll | Harmlos: entsteht, wenn die Oberfläche die Bildfläche neu einrichtet, während die Engine rechnet; die nächste Bildausgabe richtet sie neu ein, die Engine holt ihre Ergebnisse trotzdem ab. Kein Zusammenhang mit dem Stillstand. | Wird jetzt als Warnung mit Erklärung protokolliert. |

### Prüfung (`v2-hintergrund.json`, 10⁹⁷, 1 Mio. Iterationen, Video 480p 6 s + Bild 1080p mit 2× Glättung)

| Schritt | Stand |
|---|---|
| 1,5 s nach Start | Video: Farbvorschau 44/323, Bild 0 % ([01](v2-p1-qa/01-aufgaben-kasten-zwei-auftraege.jpg): zwei Karten im Aufgaben-Kasten) |
| 10 Zoomschritte (3 s), Bildzeiten | Oberfläche: max. 2,1 ms je Frame, größter Abstand 19 ms; Video weiter (Farbvorschau 62/323) |
| Pos1 | Ansicht fertig in 150 ms; Video und Bild laufen weiter |
| 15 s minimiert | vorher Farbvorschau 154/323 → danach **Schlüsselbild 45/323, Videobild 37/180**, Bild in der Zwischenzeit fertig gespeichert (13 s) |
| Ende | Video fertig nach 112 s (180 Bilder, 2,4 MB, H.264), Kasten zeigt „Video fertig“ / „Bild gespeichert“ mit *Öffnen* und *Ordner zeigen* ([03](v2-p1-qa/03-aufgaben-kasten-fertig.jpg)) |

Beobachtung: Ein Bild, das während der Farbvorschau eines Videos gestartet wird, wartet, bis die (bis zu 323 kleinen) Vorschau-Aufträge durch sind (hier 11 s); danach wechseln sich Schlüsselbilder und Bild ab.

## 2. Auflösungen 240p und 480p (N1)

- 240p = 426 × 240, 480p = 854 × 480 für Erkunden, Bild und Video ([14](v2-p1-qa/14-erkunden-240p.jpg)). Videos brauchen nur noch gerade Kantenlängen.
- `v2-video-optionen.json`: MP4 240p (0,5 MB) und 480p (1,3 MB) über Media Foundation (AMD-Encoder) ohne Rückfall auf PNG; Bilder 240p und 480p (2× Glättung) gespeichert. Schlüsselbilder 852 × 480 bzw. 1708 × 960.

## 3. Video rückwärts und Farbanimation (N3, Zusatzwunsch)

- Test `reverse_is_the_forward_video_backwards`: Bild n rückwärts ist **bitgleich** mit Bild N−1−n vorwärts.
- Test `color_animation_is_frame_exact_and_deterministic`: Bild 0 = ruhiges Video; danach wandern die Farben; zwei Läufe bitgleich; rückwärts gilt die Phase des Abspielbilds; volle Umdrehung je Bild = ruhig.
- Laufzeit (Doppelspirale, 720p 4 s): ruhig 2,8 s, mit Animation und rückwärts 13,7 s (Färben 12,1 s für 120 Bilder ≈ 100 ms je Bild = 13–15 ms je Megapixel Schlüsselbild); 480p-PNG-Folge mit Animation 4,9 s.
- Dialog mit „Richtung“ und „Farbanimation“ ([13](v2-p1-qa/13-video-dialog-optionen.jpg)).

## 4. Menü (N4)

- „☰ Menü“ mit Datei, Ansicht, Navigation, Fraktal, Entdecken, Farben, Hilfe, jeder Eintrag mit Tastenkürzel ([04](v2-p1-qa/04-menue-datei.jpg), [05](v2-p1-qa/05-menue-navigation.jpg)). Geprüft gegen `handle_shortcuts`, die Mausgesten (Rahmen-Zoom, Alt+Klick, Doppel-/Rechtsklick, Drehen), Dialoge, Einstellungen, Farbanimation, Kopieren/Einfügen, Vollbild, Design, Protokoll: alles erreichbar. Test `shortcut_list_is_complete_and_unique`.
- Minibrot-Knopf neben „Entdecken“, bei Newton & Co. und im Julia-Modus ausgegraut mit Begründung ([16](v2-p1-qa/16-minibrot-ausgegraut.jpg)).
- Werkzeugleiste ohne Überlappung bei 1000, 1280 und 1600 Punkten Breite (Beschriftungen und Auflösungswahl weichen zuerst).

## 5. Minibrot ohne „zu aufwendig“ (N5)

- `v2-minibrot-tief.json`: 10¹¹³⁰ auf der K5-Stelle m1e1135 (Periode 1.303.804, ≈ 3.900 Bit). V1 lehnte hier ab (Schätzung 46 s > 30 s Budget). Jetzt: Phase „Kern der Periode 1.303.804 berechnen“, 14 % → 23 % → 33 % mit Restzeit 32 s → 23 s, gefunden nach **≈ 15 s**, Flug auf Zoom 2^3771,6 (10¹¹³⁵) ([15](v2-p1-qa/15-minibrot-suche-1e1130.jpg)).
- Abbrechen über Kasten, Knopf und Automatik (`cancel_minibrot`) geprüft. Engine-Test `find_minibrot_near_p5060` angepasst (neues Ereignis `Phase`).

## 6. Fortschrittsbalken (N6)

8 px über die ganze Bildbreite plus Schild „Referenz 35 %“ / „Sprungtabelle“ / „Vorschau“ / „Pixel 72 %“, gut lesbar im hellen und dunklen Design ([07](v2-p1-qa/07-fortschritt-hell.jpg), [08](v2-p1-qa/08-fortschritt-dunkel.jpg)). Dialoge und Kasten: 22 px mit zweifarbigem Text. Test `progress_labels`.

## 7. Threads (N7)

- Standard = alle logischen Prozessoren (Statuszeile: „CPU (16 Threads)“); keine Obergrenze in Programmcode (Video-Pool, Engine-Pool; der Media-Foundation-Encoder begrenzt selbst auf 64).
- **Priorität „unter normal“** für Rechen-Threads, gemessen mit `FZ_THREAD_PRIO` (CPU-Rechnung, 1080p, 10²⁰, 24 Zoomschritte à 250 ms, je zwei Läufe):

| Priorität | Bilder der Oberfläche | Lücken > 50 ms | größte Lücke | Ansicht fertig |
|---|---:|---:|---:|---:|
| normal | 355 / 373 | 15 / 8 | 64 / 58 ms | 944 / 969 ms |
| unter normal | 441 / 444 | 3 / 0 | 54 / 44 ms | 924 / 996 ms |

- **Referenzorbit 1 gegen 3 Threads** (`fz-num/tests/mt_crossover.rs`, µs je Iteration, bestes von 5):

| Bit | 1 Thread | 3 Threads | Faktor |
|---:|---:|---:|---:|
| 768 | 0,365 | 0,388 | 0,94 |
| 896 | 0,401 | 0,422 | 0,95 |
| 1024 | 0,499 | 0,416 | 1,20 |
| 1152 | 0,487 | 0,446 | 1,09 |
| 1280 | 0,782 | 0,552 | 1,42 |
| 1536 | 0,884 | 0,697 | 1,27 |
| 2048 | 1,413 | 0,872 | 1,62 |

  Bestätigt K1 (1,28× bei 1024 Bit): Schwelle von 24 auf 16 Limbs (1 kBit) gesenkt.

## 8. Hinweis an der Genauigkeitsgrenze

Julia-Modus bei Zoom 1,2 · 10¹³: Hinweis oben im Bild mit „Herauszoomen“, auch im schmalen Fenster umbrechend ([06](v2-p1-qa/06-genauigkeitsgrenze-schmal.jpg)). Test `precision_limit_depends_on_compute_path` (Deep-Weg nie, Julia/Newton ab ≈ 10¹²).

## 9. Orte (N11–N14)

- `crates/fz-app/data/orte.json` mit den 20 Orten aus V1; Tests `every_shipped_place_parses`, `loader_is_robust` (3000-stellige Koordinaten, Zoom 3,5e2900, fehlerhafte Einträge übersprungen), `zoom_texts`.
- Filter nach Fraktal (im Burning Ship nur dessen Orte), „Alle Fraktale“ nach Fraktal gruppiert ([11](v2-p1-qa/11-orte-alle-fraktale.jpg)).
- Julia-Orte zeigen „Julia-Menge zu c = −0,75 + 0i“; „c im Mandelbrot zeigen“ springt zur Parameterebene und markiert c ([09](v2-p1-qa/09-orte-julia.jpg), [10](v2-p1-qa/10-c-im-mandelbrot.jpg)).
- **Meine Fundorte** über Neustart (`orte1b.json` + `orte2.json` mit demselben Datenordner): Julia (−0,8 + 0,156i), Drehung 15°, Verlauf „Feuer“, Zoom 2^1,785 und **336 Iterationen** (unter der Regel von 1.346) kommen mit eingeschalteter Automatik exakt zurück, Statuszeile „wie gespeichert“ ([12](v2-p1-qa/12-fundort-nach-neustart.jpg)); Umbenennen und Löschen geprüft. Tests `everything_is_restored_exactly`, `pinned_iterations_are_exact_until_zoom_changes`.

## 10. Qualität

| Prüfung | Ergebnis |
|---|---|
| `cargo test --workspace` (RAYON_NUM_THREADS=4) | 193 bestanden, 0 fehlgeschlagen, 37 ignoriert (lange Validierungen) |
| `cargo clippy --workspace --all-targets` | 0 Warnungen |
| `cargo deny check licenses bans sources` | ok (keine neue Abhängigkeit; `windows-sys` bekam nur das Feature `Win32_System_Threading`) |
| `tools/dist.ps1` | `dist/Fractalzoom-0.1.0-windows-x64.zip` (7,4 MB) |
| UI-Skripte | `v2-hintergrund`, `v2-video-optionen`, `v2-minibrot`, `v2-minibrot-tief`, `v2-menue` und die Orte-Skripte: 0 Fehler |

## 11. Offen

- Farbanimation kostet ≈ 100 ms je 720p-Videobild (CPU). Schneller: nur den sichtbaren Ring des äußeren Schlüsselbilds färben (≈ −33 %) oder GPU-Färbung.
- Ein Bild, das während der Farbvorschau eines Videos startet, wartet auf deren kleine Aufträge (Reihenfolge nach Eingang).
- Tiefe Community-Orte (P6): Vorschaubilder werden nur für sichtbare Karten beauftragt; bei Orten mit vielen Millionen Iterationen kann ein Vorschaubild trotzdem Sekunden dauern.
- Die Restzeit der Minibrot-Suche ist grob (Newton-Schritte geschätzt), im Test eher zu hoch.
