# Spezifikation: Engine (Rechen-Orchestrierung)

- **Stand:** 2026-12-04
- **API:** [`crates/fz-engine/src/lib.rs`](../../crates/fz-engine/src/lib.rs). Sie ist stabil; zusätzliche Methoden sind erlaubt.
- **Grundlagen:**
  - [ADR 002](../entscheidungen/002-gpu-zahlentypen-und-dispatch.md)
  - [Formeln](formeln.md), Abschnitt 4 (Genauigkeitswahl)
  - [Färbung](faerbung.md)

## 1. Ziele

1. **Flüssiges Erkunden:**
   - Jede Eingabe zeigt nach spätestens etwa 50 ms ein erstes Bild. Die Oberfläche skaliert dafür sofort das alte Bild und meldet die neue Ansicht. Die Engine liefert zuerst eine grobe Vorschau, dann das ganze Bild.
   - Die Oberfläche bleibt bei 60 Bildern pro Sekunde bedienbar.
2. **Korrekte Bilder:** Gleiche Fehlerraten wie in den Prototypen (K5, K2/K3).
3. **Robust:**
   - Kein Absturz bei Geräteverlust, leeren Größen oder extremen Werten.
   - Jede Rechnung ist abbrechbar.

## 2. Interaktive Ansicht (`set_view`)

1. **Rechenweg wählen** (seit P4: `fz_core::paramap::deep_plan`, [ADR 005](../entscheidungen/005-referenzsaetze-hilfswerte-detektor.md), §11):
   - Die Formel hat `path = Deep` und es ist kein Julia-Modus aktiv: Deep-Weg.
   - Julia-Modus der Deep-Formeln, Kehrwert-Mandelbrot, Lambda: Deep-Weg unterhalb der f32-Grenze des Standard-Wegs, darüber Standard-Weg wie V1.
   - Sonst: Standard-Weg mit Genauigkeit laut [formeln.md §4](formeln.md), also GPU f32, darunter CPU f64 oder optional GPU f64.
2. **Deep-Weg, Referenz:**
   - **Wiederverwenden**, solange der Referenzpunkt in oder nahe der Ansicht liegt und seine Präzision reicht. Gleiche Formel vorausgesetzt.
   - **Präzisionsreserve:** Die Referenz wird mit `log2(Zoom) + log2(H) + 64 + 40` Bit gerechnet. Sie trägt damit noch etwa 2⁴⁰ tiefer.
   - **Laufende Referenzrechnung nicht abbrechen**, wenn die neue Ansicht sie weiter nutzen kann. Sonst würde beim stetigen Scrollen in großer Tiefe nie eine fertig.
   - **Referenzwahl:** zuerst die Bildmitte. Ist die Referenz früh entkommen und gibt es nach dem ersten Bild Pixel mit deutlich mehr Iterationen (oder `APPROX`-Pixel), wird der tiefste Pixel des Bildes neue Referenz. Das passiert höchstens zweimal pro Ansicht.
   - **Optional:** Wird eine Periode gefunden, kommt Newton zum Minibrot-Kern zum Einsatz. Die Referenz hat dann Periodenstopp.
3. **Deep-Weg, BLA-Tabelle:**
   - Wiederverwenden, solange dieselbe Referenz gilt und der neue Bildradius `|dc_max|` nicht größer ist als der der Tabelle. Kleinere Radien machen die Tabelle nur konservativ.
   - ε nach Zahlentyp: −24 für die GPU mit f32-Mantisse, −40 für CPU f64 bzw. floatexp.
4. **Zahlentyp** nach der Leiter aus ADR 002.
   - Die Iterationen pro Pixel werden aus dem Mittelwert der vorigen Ansicht (`IterStats`) geschätzt, beim ersten Bild aus der groben Vorschau.
   - In der Statuszeile steht ein lesbarer Name, z. B. „f32 + Sprünge“ oder „Double-Float“.
5. **Progressiv:**
   - Zuerst 1/16 der Pixel als grobe Vorschau, mit Füllung der Blöcke, dann der Rest.
   - Das Anzeigebild wird höchstens alle 100 ms und am Ende neu gefärbt.
   - `EngineStatus` meldet Phase, Fortschritt, Rechenweg, Zahlentyp, Zeit und `IterStats`.
6. **Abbruch:**
   - Eine neue Ansicht verwirft den laufenden Pixelauftrag sofort, der höchstens einen Submit nachläuft.
   - Für die Referenz gilt Punkt 2.
7. **Fertig:**
   - `last_raw` ist eine CPU-Kopie der Rohdaten. Für 4K darf das verzögert oder verkleinert sein, solange es dokumentiert ist.
   - `pick` liefert Rohwerte.

## 3. Färbung (`set_coloring`)

- Die Färbung wird auf der GPU aus den vorhandenen Rohdaten neu berechnet, ohne neue Rechnung. Ziel bei 1080p: unter 20 ms.
- Im CPU-Modus übernimmt das `fz_color::colorize`.

## 4. Bildaufträge (`submit_image`)

- **Vorrang:**
  - Die interaktive Ansicht geht immer vor. Zwischen den Submits eines Auftrags prüft die Engine auf interaktive Befehle.
  - Vorschaubilder (`Thumbnail`) gehen vor `Background`.
- **Große Bilder in Kacheln:** zum Beispiel 1024×1024 Rechenpixel pro Kachel.
  - Jede Kachel wird gerechnet, gefärbt, im Supersampling verkleinert und ins Ergebnis kopiert.
  - Es gibt keinen Rohdatenpuffer über das ganze Bild, denn 4K bei 4×4-Supersampling wären 2 GB.
- **Bildstatistik für die Färbung** (`n_min`, Histogramm):
  - Sie kommt aus einem Vorlauf in Ergebnisgröße ohne Supersampling, bei sehr großen Bildern verkleinert.
  - Sie gilt für alle Kacheln, damit es keine Nähte gibt. Diese Näherung ist dokumentiert.
- **Referenz und BLA:** wie bei der interaktiven Ansicht. Ist der Ort gleich, wird wiederverwendet.
- **Fortschritt:** `JobEvent::Progress`.
- **Ergebnis:** RGBA8 oder RGBA16 sowie optional Rohdaten in Ergebnisgröße.
- **Abbruch:** über `JobHandle::cancel`.

## 5. CPU-Rückfall und Geräteverlust

- **Geräteverlust** (`fz-gpu` meldet `is_lost()`):
  - Die Engine nutzt die GPU nur noch für die Anzeige-Textur. Ist auch das unmöglich, meldet die Oberfläche einen Neustart.
  - Gerechnet wird auf der CPU weiter.
  - `EngineStatus::error` erhält einen verständlichen Text.
- **`ComputePreference::CpuOnly`:** alles auf der CPU, auch die Färbung. Das Anzeigebild wird per `queue.write_texture` hochgeladen.

## 6. Leistungstest (`fractalzoom --bench`)

- **Szenen:** feste Szenen bei 1280×720.
  - Mandelbrot bei 1e12, 1e100 und 2e333 (K5-Orte);
  - Burning Ship bei 1e20;
  - Newton z³ − 1;
  - Lyapunov.
- **Messgrößen:** jeweils GPU und CPU, Zeit bis zur Vorschau, Gesamtzeit und Zahlentyp.
- **Ausgabe:** Markdown-Tabelle auf stdout und in die Datei `--out <datei.md>` (ohne `--out` nach `docs/messungen/v1-bench.md`).
- **Gesamtdauer:** unter 2 Minuten.
- **V2:** dazu Innenflächen- und Langreferenz-Szenen, Betrags-BLA, 1080p-Abnahme, Minibrot-Suche ([v2-bench.md](../messungen/v2-bench.md)). Vergleichsmessung der Innenerkennung mit `FZ_BENCH_INNEN=aus|ein` (Standard: Automatik wie in der App; V2-QA, [v2-qa.md](../messungen/v2-qa.md) §3).

## 7. Erweiterungen für spätere Meilensteine (additiv)

- **Entdecken (M5):**
  - `find_minibrot(location, w, h) -> JobHandle` liefert einen neuen Ort, nämlich Kern und passenden Zoom.
  - Kandidaten-Bewertung für Vorschläge über Bildaufträge mit `want_raw`.
- **Video (M6):** Schlüsselbilder über Bildaufträge.

## 8. Umsetzung (Stand 2026-12-04)

Code: [`crates/fz-engine`](../../crates/fz-engine/src/lib.rs) (Module `worker`, `view`, `jobs`, `refs`,
`render`, `compile`, `display`, `minibrot`, `bench`). Messungen: [v1-bench.md](../messungen/v1-bench.md).

- **Rechenweg:** Deep-Formeln ohne Julia-Modus immer über den Deep-Weg (auch flach, die Referenz ist
  dort billig und wird sofort gerechnet). Standard-Weg: GPU f32 bis `max(|Mitte|,1)·2⁻²⁰`, darunter
  CPU f64; unter `·2⁻⁵⁰` rechnet die CPU weiter und die Statuszeile meldet „Genauigkeitsgrenze“.
  GPU-f64 ist nicht umgesetzt (`fz-gpu` hat keine f64-Kernel).
- **Referenz:** Zwischenspeicher der letzten 4 Referenzen; billige Referenzen (Schätzung < 10 ms)
  sofort, sonst im Hintergrund-Thread; Newton zum Kern mit 1 s Budget. **Zusatzregel:** Ein Orbit, der
  per Ball-Periode ohne Kern endet, taugt nur bis 1/16 seines Rests `q = |Z_p|/|dZ_p/dc|` (sonst rebasen
  die Pixel auf ein `Z_p`, das viel größer ist als ihre Abstände; mit f32 wurden tiefe Bilder blockig).
  Das prüft `fz_core::reference::check_reuse` selbst (`ReuseRefusal::BallStop`, `q` in
  `Reference::ball_quotient_log2`, Konstante `BALL_REUSE_LOG2`).
- **Leiter:** Iterationsschätzung aus der vorigen Ansicht (gleiche Formel, Zoom ±2²⁴), sonst aus der
  Referenz (Periode bzw. Orbitlänge). Nach der GPU-Vorschau werden ihre Rohdaten einmal gelesen: Weicht
  der Mittelwert deutlich ab (BLA ja/nein), startet die Ansicht mit dem passenden Typ neu; ist die
  Referenz früh entkommen, wird das tiefste Vorschaupixel als neue Referenz gerechnet (höchstens zweimal).
- **Anzeige:** zwei Texturen im Wechsel (neue Ansicht färbt in die nicht angezeigte), GPU-Färbung mit
  `preview_fill`; CPU-Vorschau füllt die 4×4-Blöcke in den Rohdaten. Färben höchstens alle 100 ms
  (Bänder auf der iGPU: 250 ms).
- **Integrierte GPU:** Ansicht in Zeilenbändern zu ≤ 300.000 Pixeln (je ein GPU-Auftrag), Exporte in
  512er Kacheln; Zielzeit höchstens 8 ms.
- **Kernel:** Übersetzen nur im Hintergrund-Thread; fehlt ein Kernel, rechnet die Ansicht und jedes
  Vorschaubild auf der CPU, ein Export wartet.
- **Bildaufträge:** Färbung auf der CPU (`fz_color::color_pixel`), damit Kacheln eine gemeinsame
  Statistik nutzen; Kacheln ab 4 Mio. Rechenpixeln (Statistik aus dem Vorlauf, siehe `jobs.rs`).
  Zusatzoptionen über `Engine::submit_image_ext` (nur Rohdaten, vorgegebene Statistik).
- **`last_raw`:** immer in voller Ansichtsgröße (auch 4K: 133 MB, einmal je fertiger Ansicht gelesen).
- **Tiefzoom-Einstellung:** `EngineSettings::fast_deep_zoom` ersetzt auf der Leiter die genaue BLA-Stufe
  (`fz_gpu::BLA_TIER`, `dfexp+bla`) durch `f32r+bla` (etwa 2,5× schneller, ~1 % Fehlpixel möglich);
  `FZ_NUMTYPE` hat Vorrang. Eine Änderung rechnet die Ansicht neu.
- **Vorübergehende GPU-Fehler** (z. B. `map_async`, während die Oberfläche beim Ändern der Fenstergröße
  die Surface neu einrichtet): Ansicht und Bildauftrag versuchen es erneut auf der GPU; Fehler innerhalb
  von 500 ms zählen als einer. Erst nach mehr als 6 solchen Fehlern rechnen sie auf der CPU weiter
  (`worker::count_gpu_error`). Vorher fiel ein 4K-Bild in 10⁹⁷ schon beim ersten Fehler auf die CPU
  zurück (über 60 s statt 2 s).
- **Beenden:** Der Shader-Thread wird gestoppt und bis zu 2,5 s abgewartet, damit er nicht mehr übersetzt,
  während eframe das Gerät abbaut.
- **Robustheit:** Geräteverlust → CPU mit Fehlertext; ein Absturz im Rechenschritt (z. B. wgpu-Panik
  auf einem gerade verlorenen Gerät) schaltet die GPU ab und rechnet die Ansicht auf der CPU neu.
  Die Oberfläche installiert einen Fehler-Handler für wgpu (`gpu_select.rs`), weil `Surface::configure`
  sonst abbricht, wenn die Engine gleichzeitig einreicht.
- **Entdecken:** `Engine::find_minibrot` (Ball-Periode um die Mitte, Newton, Größe → Zoom; ist man
  schon dort, Suche auf zwei Ringen um die Mitte, Satelliten-Perioden `k·p` ausgenommen). Knopf
  „Zum nächsten Minibrot“ in der Vorschlagsleiste und Taste M.

## 9. Änderungen V2, Paket P1 (Stand 2026-12-05)

Messungen und Tests: [v2-p1-qa.md](../messungen/v2-p1-qa.md).

### 9.1 Bildaufträge im Hintergrund

- **`Engine::submitter()` → `JobSubmitter`** (klonbar, `Send + Sync`): Bildaufträge aus anderen Threads einreichen
  (`submit_image`, `submit_image_ext`). Video und „Bild speichern“ laufen damit unabhängig von UI-Frames weiter
  (minimiertes Fenster, offener Dateidialog, Fenster wird verschoben). Nach dem Beenden der Engine meldet ein
  neuer Auftrag sofort „getrennt“.
- **Mindestanteil für Aufträge** (`worker.rs`, `schedule_step`): Rechnet die Ansicht, bekommen lauffähige
  Aufträge mindestens `JOB_SHARE` = ¼ der Rechenzeit des Engine-Threads (Guthaben aus der Dauer der
  Ansichtsschritte, höchstens 60 ms angespart). Während die Ansicht rechnet, sind ihre Schritte kurz: GPU mit
  der Zielzeit der Ansicht (16 ms), CPU-Bänder mit 25 ms. Ist die Ansicht fertig oder wartet sie (Referenz),
  rechnen die Aufträge ohne Begrenzung. Vorher rechnete ein Auftrag nur, wenn die Ansicht nichts zu tun hatte:
  Beim Dauer-Zoomen stand ein Video still.
- **Referenzen der Aufträge festhalten** (`Worker::job_refs`, höchstens 2): Hintergrundaufträge (nicht
  Vorschaubilder) merken sich ihre Referenz; spätere Aufträge (die nächsten Schlüsselbilder) suchen zuerst
  dort, dann im allgemeinen Zwischenspeicher. So verdrängt die Ansicht beim Erkunden die (oft teure) Referenz
  des Videos nicht. Freigabe 20 s nachdem der letzte Auftrag fertig ist.
- **Fertige Referenzen**: Beim Aufräumen von `finished_refs` (mehr als 16) wird keine Referenz verworfen,
  auf die die Ansicht oder ein Auftrag noch wartet (sonst „Referenzrechnung verschwunden“).
- **BLA-Tabellen**: Eine Tabelle für einen größeren Bildradius wird nur bis zum Faktor 2⁴ wiederverwendet
  (`TABLE_SLACK_LOG2`), sonst neu gebaut. Ohne diese Grenze rechnete ein Video mit **einer** Referenz für alle
  Schlüsselbilder (flach → tief) alle tiefen Bilder mit der Tabelle eines flachen Schlüsselbilds: kaum Sprünge,
  4- bis 20-mal langsamer. Messung: 240p-Video aus 10⁹⁷ in 254 s → 54 s.
- **Diagnose**: `FZ_LOG=debug` schreibt je Bildauftrag Warteschlange, Rechenzeit, Schritte und GPU-Zeit ins Protokoll.

### 9.2 Genauigkeitsgrenze (seit P4 Welle B siehe §11: Julia-Modus der Deep-Formeln, Kehrwert, Lambda ohne Grenze)

`fz_engine::precision_limited(location, height)` und `EngineStatus::precision_limit`: Ist die Ansicht feiner,
als ihr Rechenweg genau rechnen kann? Deep-Weg: nein (bis `MAX_ZOOM_LOG2`). Standard-Weg (alle übrigen
Formeln und der Julia-Modus, CPU f64): ab Pixelabstand < `max(|Mitte|, 1)·2⁻⁴⁸` (etwas vor der harten Grenze
2⁻⁵⁰, weil sich Rundungsfehler über viele Iterationen aufschaukeln). Die Oberfläche zeigt dann einen Hinweis.
Paket P4 (Tiefzoom für alle Formeln) ändert nur diese Funktion.

### 9.3 Minibrot-Suche

Keine Zeitgrenze mehr für die vom Nutzer ausgelöste Suche (`minibrot.rs`, Newton-Budget ∞): Sie meldet
`MinibrotEvent::Phase` (z. B. „Kern der Periode 20.353 berechnen“) und `Progress` (Newton zählt dabei die
Iterationen innerhalb eines Schritts mit, `nucleus.rs`), läuft im eigenen Thread und ist jederzeit abbrechbar.
Die automatische Referenzwahl der Ansicht (`refs.rs`) behält ihr Budget von 1 s.

### 9.4 Threads

- `EngineSettings::default().cpu_threads` = alle logischen Prozessoren (`default_cpu_threads()`), keine feste
  Obergrenze (vorher die Hälfte, höchstens 8).
- Die Rechen-Threads (CPU-Pool der Engine, Video-Pool) laufen mit `THREAD_PRIORITY_BELOW_NORMAL`
  (`lower_thread_priority()`): Die Oberfläche kommt sofort dran, freie Kerne rechnen trotzdem.
  Gemessen bei CPU-Rechnung mit 16 Threads: 441–444 statt 355–373 Bilder in 12 s, Lücken > 50 ms 0–3 statt
  8–15, Rechenzeit gleich. Abschaltbar mit `FZ_THREAD_PRIO=normal`.
- Referenzorbit: 3 Threads ab 16 Nachkomma-Limbs (1 kBit) statt 24 (`fz_num::orbit::MT_MIN_FRAC_LIMBS`),
  gemessen 1,17–1,20× bei 1024 Bit, 1,3–1,6× ab 1280 Bit (`fz-num/tests/mt_crossover.rs`).

## 11. Änderungen V2, Paket P4 Welle B (Stand 2026-12-05)

Tiefzoom für den Julia-Modus der 15 Deep-Formeln, Kehrwert-Mandelbrot und Lambda ([ADR 005](../entscheidungen/005-referenzsaetze-hilfswerte-detektor.md),
Herleitung [paramap.md](../herleitung/paramap.md), Messung [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §5).

- **Wegwahl je (Formel, Modus, Zoom):** `refs::deep_view(loc, w, h)` → `Some(DeepView { plan, work })` bedeutet Deep-Weg
  (`render::Path::Deep`), `None` Standard-Weg. Julia-Modus und K3 bleiben flach (Pixelabstand ≥ `max(|Mitte|,1)·2⁻²⁰`)
  auf dem Standard-Weg (bitgleich zu V1).
- **Arbeitsort:** Referenzen, Zwischenspeicher, laufende Referenzrechnungen (`RefTask::usable_for`), Laufzeitschätzung und
  die Verfeinerung (tiefstes Pixel) arbeiten mit `DeepView::work`: bei K1/K2 der Ort selbst, beim Kehrwert-Mandelbrot die
  c-Ebene bei `1/P`, bei Lambda die μ-Ebene, bei Lambda-Julia der Julia-Modus von Mandelbrot bei `μ(k)`. Die Pixel bildet der
  Kern exakt ab; der Bildradius für die BLA-Tabellen ist `|C_ref − Arbeitsmitte| + paramap::mapped_radius` (Julia: 0).
- **Referenzsatz:** Im Julia-Modus enthält eine `RefEntry` Startspur und kritischen Orbit. Der kritische Orbit wird aus jeder
  Referenz mit demselben `c`, genug Präzision und `max_iter` übernommen (`RefCache::critical_for`, auch aus den
  festgehaltenen Referenzen der Bildaufträge); beim Verschieben einer Julia-Ansicht wird also nur die Startspur neu gerechnet.
  BLA-Tabellen, vorbereitete Orbits und GPU-Uploads gibt es je Spur bzw. je Satz.
- **GPU:** Kernel `deep/<formel><abbildung>/<typ>` (`GpuMap`: `/julia`, `/kehrwert`, `/lambda`, `/lambda-julia`); die
  Leiter (ADR 002/004) gilt unverändert, mit dem kleineren Pixelabstand aus Ort und Arbeitsort; `f32` im Julia-Modus nur bis
  2⁻⁶⁰. Vorübersetzt werden für den aktuellen Ort Deep- **und** Standard-Kernel (`compile::keys_for(loc)`).
- **Statuszeile:** Zahlentyp mit Zusatz „· Julia“, „· Kehrwert“, „· Lambda“, „· Lambda-Julia“ (z. B. „Double-Float + Sprünge ·
  Julia“). Der Hinweis „Grenze der Rechengenauigkeit“ (`precision_limited`) erscheint für diese Orte nicht mehr.
- **Weiche Zoomgrenze:** `MAX_ZOOM_LOG2 = 2²⁰` (≈ 10³¹⁵⁶⁵²). Beim Überschreiten von ≈ 10⁵⁰⁰⁰ zeigt die Oberfläche einmal einen
  Hinweis mit der geschätzten Referenzzeit (`fz_engine::reference_estimate_seconds`), Weiterzoomen bleibt möglich.
- **Julia-Parameter in Hochpräzision:** Alt+Klick und „Julia-Modus“ an einem tiefen Ort übernehmen `c` mit allen Stellen
  (`Location::julia_hp`); „Julia-Modus verlassen“ springt an genau dieses `c` zurück.

## 13. Änderungen V2, Paket P4 Welle C/C1 (Stand 2026-12-05)

Tiefzoom für Newton ×5 (z³−1, z⁴−1, z⁵−1, z³−2z+2, z⁸+15z⁴−16), Halley z³−1, Nova und Magnet I/II
(Parameterebene und Julia-Modus). Herleitung [k4k5-rational.md](../herleitung/k4k5-rational.md), Messung
[p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §6, Absprachen [p4-welle-c-absprachen.md](../messungen/p4-welle-c-absprachen.md).

- **Wegwahl:** `paramap::deep_plan` liefert für diese Formeln unterhalb der f32-Grenze des Standard-Wegs
  (Pixelabstand < `max(|Mitte|,1)·2⁻²⁰`) einen Plan mit `DeepPlan::is_generic()`; flach bleibt der
  Standard-Weg (wie V1). `precision_limited` meldet für sie keine Grenze mehr.
- **Referenz:** `reference::auto_reference` bzw. (Pixel-Ziel) `reference::compute_generic` rechnet den
  Referenzsatz (`Reference::generic`, `hpstep::GenSet`): Startspur, Spuren der Sonderpunkte mit
  Hilfswerten. Wiederverwendung nach `check_reuse` (zusätzlich: gleiche Formelparameter, kritische Spuren
  decken `max_iter` ab); laufende Rechnungen gelten nur bei gleichen Parametern und `max_iter` ≤ dem der
  Rechnung. Laufzeitschätzung `hpstep::estimate_seconds` (Newton/Halley: ≈ 3·log2(Zoom) Schritte).
- **CPU:** `CpuUnit::with_generic(GenericContext)` (`render::pixel_generic`), Statuszeile „f64/floatexp“.
- **GPU:** `RefEntry::gpu_ref` lädt über `GpuRenderer::upload_generic_set` hoch; Kernel
  `deep/<formel>[/julia]/dfexp` (immer double-float mit Exponent, keine Sprungtabelle), Statuszeile
  „Double-Float“ (Nova/Magnet im Julia-Modus „· Julia“). Vorübersetzt wird je Ort nur dieser Kernel.

## 14. Änderungen V2, Paket P4 Welle C/C2 (Stand 2026-12-05)

Tiefzoom der transzendenten Klasse K7: Sinus, cosh, Exponential (Parameterebene und Julia-Modus),
Potenzturm (Parameterebene, Exponential im λ-Raum), Glynn (beliebiges reelles e), Newton sin, Collatz
(Pixelebene). Herleitung [k7-transzendent.md](../herleitung/k7-transzendent.md), GPU-Mathebibliothek
[gpu-mathebibliothek.md](../herleitung/gpu-mathebibliothek.md), Messung [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §7.

- **Wegwahl:** `paramap::deep_plan` liefert unterhalb der f32-Grenze des Standard-Wegs einen Plan mit
  `DeepPlan::is_trans()`; flach bleibt der Standard-Weg (wie V1). `precision_limited` meldet keine Grenze.
- **Referenz:** `reference::auto_reference` bzw. (Pixel-Ziel) `hp_trans::compute_reference` rechnen den
  Referenzsatz im Format von §13 (`Reference::generic`); Wiederverwendung `hp_trans::check_reuse` (gleiche
  Formelparameter, gleicher fester Parameter – Julia `k`, Glynn `c` –, kritische Spuren decken `max_iter`,
  Präzision `log2(Zoom) + log2(H) + 104` Bit, beim Potenzturm im λ-Raum).
- **CPU:** `CpuUnit::with_trans(TransContext)` (`render::delta_trans`), Statuszeile „f64“ bzw. „floatexp“.
- **GPU:** Upload wie §13 (`upload_generic_set`), Kernel `deep/<formel>[/julia]/dfexp` aus
  `fz_gpu` `trans.rs` (`deep_trans.wgsl` + `trans.wgsl`), Statuszeile „Double-Float“.

## 14a. Änderungen V2, Paket P4 Welle C/C3 (Stand 2026-12-06)

Tiefzoom der Klassen K6 (zwei Register: Phoenix, Manowar, Spider, neu Fibonacci-Mandelbrot und
Fibonacci-Celtic) und K8 (Barnsley I/II/III, Sierpiński). Herleitung
[k6k8-zwei-register-stueckweise.md](../herleitung/k6k8-zwei-register-stueckweise.md), Messung
[p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §8.

- **Wegwahl:** `paramap::deep_plan` liefert unterhalb der f32-Grenze des Standard-Wegs einen Plan mit
  `DeepPlan::is_two()` (Parameterebene, Julia-Modus; Sierpiński als Pixelebene); flach bleibt der
  Standard-Weg (wie V1). `precision_limited` meldet für diese Formeln keine Grenze mehr.
- **Referenz:** `reference::auto_reference` bzw. (Pixel-Ziel) `hp_two::compute_reference` rechnen den
  Referenzsatz im Format von §13 (Startspur und Nullspur, zweites Register als Hilfswert);
  Wiederverwendung `hp_two::check_reuse` (gleiche Formelparameter – bei Fibonacci die Startwerte –, gleicher
  Julia-Parameter, Nullspur deckt `max_iter`, Präzision `log2(Zoom) + log2(H) + 104` Bit). Sierpiński
  bekommt einen Platzhalter (der Bitalgorithmus braucht keine Referenz). Laufende Rechnungen gelten wie bei
  K4/K5 nur bis zu ihrem `max_iter`.
- **CPU:** `CpuUnit::with_two(TwoContext)` (`render::delta_two`) bzw. `with_sierpinski(SierpinskiContext)`.
  Für Phoenix, Manowar, Spider und Barnsley rechnet der Kontext den Detektor Σ mit und rechnet markierte
  Pixel mit **Nachreferenzen** nach (bis 16 je Bild, im Kontext zwischengespeichert, gelten für alle
  Bänder). Unterhalb 2⁻³⁶⁰ Pixelabstand skaliertes f64 statt floatexp. Statuszeile „f64“, „f64 skaliert“ bzw. mit „+ Σ“; Sierpiński „exakt (Bits)“. `two_tile` parallelisiert über Pixelgruppen (schmale CPU-Bänder).
- **GPU:** Phoenix, Manowar, Spider, Fibonacci und Barnsley III: Upload wie §13, Kernel
  `deep/<formel>[/julia]/dfexp` aus `fz_gpu` `two.rs` (`deep_two.wgsl`, 56 Byte Zustand je Pixel),
  Statuszeile „Double-Float“; ohne Detektor und Nachreferenzen. Barnsley I/II und Sierpiński nur CPU
  (`supports_deep_plan` = false).
- **Oberfläche:** Fibonacci-Celtic hat Voreinstellungen (Komet, Pfeil, Fisch, Käfer: `FormulaId::presets`);
  das Abzeichen „unendlich tief zoombar“ folgt `paramap::deep_capability`.

## 14b. Änderungen V2, Paket P4 Welle C/C4 (Stand 2026-12-06)

Lyapunov tief (K9), neue Formeln aus dem Formel-Labor (Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid,
Twist-Mandelbrot) und Regler „Drehwinkel φ“ an den 11 Betrags-/Tricorn-Formeln. Herleitung
[k9-lyapunov-labor.md](../herleitung/k9-lyapunov-labor.md), Messung [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §9.

- **Wegwahl:** `paramap::deep_capability` hat Arme für Lyapunov (`DeepPlan::is_lyap`) und für Pol-Mandelbrot,
  Magnet-Potenz mit ganzzahligem b und Newton-Hybrid (`is_labor`, zusammen `is_c4`); unterhalb der
  f32-Grenze des Standard-Wegs Deep, flach Standard-Weg (wie V1). Twist und Magnet-Potenz mit reellem b
  haben keinen Deep-Weg (`precision_limited` meldet die Grenze). Betrags-/Tricorn-Formeln mit φ ≠ 0 behalten
  ihren K2-Plan, die Referenz wählt aber den eigenen Referenzsatz (`rotfold::active`).
- **Referenz:** `reference::auto_reference` → `hp_lyap::compute_reference` (Bildmitte; Phasen-Spuren `P_j`
  und, wenn L ∤ 50, `Q_n`) bzw. `hp_labor::compute_reference` (Mitte oder tiefstes Pixel; Spuren der
  kritischen Punkte je Phase). Wiederverwendung `hp_lyap::check_reuse` (Folge über `params[3]`-Kennung) bzw.
  `hp_labor::check_reuse`; K2-Referenzen ohne eigenen Satz gelten für φ ≠ 0 nicht. Laufende Aufträge
  vergleichen `hp_lyap::identity_params(loc)` (Folge gehört zur Identität).
- **CPU:** `CpuUnit::with_c4(C4Context)` (`fz_core::render::c4`: `LyapContext` bzw. `HybridContext`, f64/floatexp
  gemischt, parallel über Zeilen). Statuszeile „f64“, „floatexp“ bzw. „f64/floatexp“.
- **GPU:** Standard-Weg (f32) für alle neuen Formeln (`codegen.rs`, Glättungsgrad über
  `FormulaId::effective_degree` in `job.rs`) und für φ ≠ 0 (Zweig im Standardkernel; φ = 0 rechnet denselben
  Ausdruck wie vorher). Deep-Weg der C4-Formeln und der gedrehten Faltungen nur CPU (`supports_deep_plan`
  meldet sie nicht; für φ ≠ 0 schaltet `render.rs` den GPU-Deep-Weg ab).
- **Oberfläche:** ganzzahlige Regler (`FormulaId::param_is_integer`: Newton-Grad, Fahrplan, Twist-Variante);
  Voreinstellungen für Newton-Hybrid (Blüten, Linsen, Doppelt) und Twist (Galaxie, Ikeda).

## 10. Video (fz-video, Stand 2026-12-05)

Grundlage: [ADR 003](../entscheidungen/003-video-schluesselbilder.md). Ergänzungen in P1:

- **Einreichen**: `VideoJob::start_with_engine(settings, submitter)` – der Video-Thread reicht seine Aufträge
  selbst ein. `VideoJob::start` + `pump` bleibt für Tests und eigene Bildquellen.
- **Iterationen je Schlüsselbild** (`plan.rs`): Grundwert `default · g(Zoom) · b^(Zoom/Zielzoom)` mit der
  Tiefenregel der automatischen Iterationen `g(z) = (1 + max(0, log10 z)/2)^1.25` und der Verstärkung des Ziels
  `b = Ziel-Iterationen / (default · g(Zielzoom))` (b < 1: überall derselbe Faktor); das letzte Schlüsselbild
  hat genau die Iterationen des Ziels. Die Farbvorschau rechnet mit dem Achtfachen (höchstens Ziel); danach
  bekommt jedes Schlüsselbild mindestens das Doppelte des 99,5-%-Quantils seiner Fluchtzahlen. Nur für
  Fluchtzeit-Formeln; Newton, Lyapunov u. a. behalten die Iterationen des Ziels. **Grund (Nutzerbericht):**
  Vorher erbten alle Schlüsselbilder die Iterationen des Ziels (z. B. 11 Mio.); ohne Innenerkennung rechnete
  jedes Innenpixel der Übersicht 11 Mio. Schritte, das erste Schlüsselbild eines tiefen 1080p-Videos brauchte
  Stunden und der Fortschritt stand scheinbar bei „Schlüsselbild 1 (61 %)“.
- **Nur Rohdaten**: Farbvorschau und Schlüsselbilder werden als `raw_only` angefordert (die Engine färbt nicht
  und braucht bei Kacheln keinen Statistik-Vorlauf).
- **Richtung** (`VideoSettings::reverse`): Herauszoomen nutzt dieselben Schlüsselbilder und Farben, die
  Videobilder entstehen in umgekehrter Reihenfolge (Schlüsselbilder tief → flach). Bild `n` rückwärts ist
  bitgleich mit Bild `N−1−n` vorwärts (Test).
- **Farbanimation** (`VideoSettings::color_animation`, Verschiebung je Sekunde): Videobild `n` (Abspielreihenfolge)
  hat die Phase `offset + speed·n/fps` (bildgenau, deterministisch, auch rückwärts und als PNG-Folge). Die
  gemeinsame Farbabbildung (ADR 003) bleibt; nur die Phase wandert. Umsetzung: Die Schlüsselbilder bleiben als
  Rohdaten im Speicher und werden je Videobild auf der CPU neu gefärbt (zwei Schlüsselbilder + Mip-Stufen). Wahl
  CPU statt GPU: kein neuer Shader-Pfad nötig, gleiche Färbung wie ohne Animation. Kosten (gemessen):
  13–15 ms je Megapixel Schlüsselbild, zwei Schlüsselbilder je Videobild – 480p ≈ 48 ms, 720p ≈ 100 ms,
  1080p ≈ 230 ms je Videobild; Speicher +16 Byte je Pixel von drei Schlüsselbildern. **Seit dem Video-Paket V2
  (§18):** Färbung je Videobild auf der GPU (720p ≈ 21–27 ms je Videobild), auf der CPU nur noch der sichtbare
  Ausschnitt des äußeren Schlüsselbilds.
- **Färbung V2**: `VideoColors` nutzt `Coloring::scaled_for_pixels` und `color_at_mapped` (Nachbarschaft für
  Relief, Glättung, Leuchten); im Iterationsmodus (`cycle.enabled`) entfällt die gemeinsame Verteilung.
- **Größen**: Breite und Höhe müssen gerade sein (H.264 4:2:0), damit 240p (426 × 240) und 480p (854 × 480) gehen.

## 12. Änderungen V2, Paket P7: Entdecken-Jobs (Stand 2026-12-05)

Entwurf: [entdecken-v2.md](../entwurf/entdecken-v2.md); Mathematik: [herleitung/entdecken-misiurewicz-ziele.md](../herleitung/entdecken-misiurewicz-ziele.md);
QA: [v2-entdecken-qa.md](../messungen/v2-entdecken-qa.md). Modul `navigate.rs` (früher `minibrot.rs`, umbenannt und erweitert).
Alle Jobs: eigener Thread mit Priorität „unter normal“, nur CPU (`fz-core`), keine Zeitgrenze, Phase und Fortschritt als
Ereignis, Abbruch über den Griff (Verwerfen bricht ab).

| API (additiv in `lib.rs`) | Was | Ereignisse |
|---|---|---|
| `find_minibrot(loc, w, h)` (wie bisher) | Ball-Periode um die Mitte, Newton, Größe; **neu:** `MinibrotTarget` hat `nucleus`, `size` (komplex, `fz_core::navigate::ComplexSize`), `atom_log2` und `targets: Vec<NavTarget>` (Julia-Form, Formstufen 1–3, Minibrot mit fertigen Orten, relativ zur Ansicht beim Start) | `MinibrotEvent` (unverändert) |
| `find_structures(loc, w, h)` → `NavHandle` | „Was ist hier?“: `fz_core::structure::find_features` (Minibrots und Spiralzentren in der Ansicht) | `NavEvent::Feature` je Fund, dann `Done` |
| `find_target(loc, w, h, TargetRequest)` → `NavHandle` | `MinibrotAt {x, y, radius_frac}` („Form verdoppeln“: Ball-Periode um den Klick mit Radius × Bildhöhe, bis zu dreimal verdoppelt, Newton, Ziele); `SpiralAt {x, y}` (`structure::spiral_near`, Ort 8× tiefer auf dem Zentrum, Punkt mit Präzision für 2^11 tiefer + 40 Bit); `Nucleus {point, period}` (Ziele zu einem bekannten Kern) | `NavEvent::Minibrot` bzw. `NavEvent::Spiral(SpiralTarget)`, `Failed`, `Cancelled` |
| `view_finding()` → `Option<ViewFinding>` | Live-Hinweis: Fund der automatischen Referenzwahl der aktuellen Ansicht (`RefKind::Nucleus` mit Kern und Größe oder nur `ball_period`), sobald ihre Referenz steht | – (nicht blockierend, liest einen `Mutex`) |

- **Übergabe der Referenzwahl** (`worker.rs`, kleine Ergänzung): Die Auftragsschleife ruft je Durchlauf
  `publish_finding()`; das liest `ViewTask::entry` der aktuellen Ansicht und legt `navigate::finding_of(..)` in
  `Shared::finding` ab (nur Mandelbrot/Multibrot in der Parameterebene, nur wenn die Referenz dieselbe Formel hat). Kostet
  nichts: Ball-Test und Newton rechnet die Ansicht ohnehin. Eine wiederverwendete Referenz einer früheren Ansicht kann einen
  Kern außerhalb des Bildes melden; die Oberfläche zeigt den Hinweis dann nicht.
- **Kosten** (Ryzen 7 5700G, gemessen): Seepferdchental (Zoom 2^12,3): Strukturfinder ≈ 20 ms, Spiralzentrum ≈ 0,1 s;
  10⁷⁵ (p20353, 400.000 Iterationen): Strukturfinder ≈ 15 s (4 Minibrots, 7 Spiralen), Spiralzentrum ≈ 8 s (davon gut die Hälfte für die Reserve von 2^200 Zoom, die der Spiralflug braucht).
- **Nicht umgesetzt** (siehe Roadmap): Autopilot-Kern, „Morph-Stufe“/„Symmetrie aufbauen“, Strukturkarte als Kanal (E-J).
  Der perturbationsgestützte Newton für sehr große Perioden ist seit P5-1 da (Abschnitt 15).

## 15. Änderungen V2, Paket P5-1: Kernsuche per Perturbation (Stand 2026-12-05)

Herleitung: [herleitung/referenzorbit-perioden-newton.md](../herleitung/referenzorbit-perioden-newton.md) §6; Messung:
[messungen/p5-kernsuche.md](../messungen/p5-kernsuche.md). API unverändert (`find_minibrot`, `find_target`, Ereignisse wie
bisher); nur Ablauf, Phasen und Fortschritt in `navigate.rs` sind neu.

- **Ablauf** („Zum nächsten Minibrot“, „Form verdoppeln“, Zielwahl zu einem Kern): ein Hochpräzisionsorbit am Startpunkt mit
  Ball-Stopp (gespeichert, Perturbationsbezug mit BLA ε = 2⁻⁵⁰ ab 2¹⁶ Werten) → Newton per Perturbation
  (`fz_core::nucleus_pert`, Millisekunden) → 1–2 Hochpräzisionsauswertungen (`nucleus::refine_from`: Newton, dann exakte
  Sekante) → Ziele. Ring-Kandidaten (Ball-Periode und Newton) laufen parallel an derselben Referenz, Hochpräzision nur für den
  gewählten; das Minibrot der Mitte wird erst als Rückfall fertig gerechnet, wenn es nicht tiefer liegt.
- **Phasen:** „Periode des nächsten Minibrots suchen“ → „Kern der Periode p annähern“ → „Kern der Periode p genau berechnen
  (k von n)“ (bzw. „Mitte der Form suchen“, „Kleinere Minibrots in der Umgebung suchen“, „n kleinere Minibrots annähern“).
- **Fortschritt** = Zeitanteil `t/(t + Rest)`, fällt nie; Rest aus gemessenen Raten (Startorbit, Newton-Schritte, laufende
  Hochpräzisionsauswertung ab 2 %). Solange der Startorbit läuft und die Periode offen ist: unter 3 % (keine Restzeit).
- **Priorität:** Minibrot-Suche und „Ziel berechnen“ laufen mit normaler Priorität wie der Referenz-Thread der Ansicht
  (Hochpräzisionsorbit mit höchstens Kerne − 1 Threads, P5-2); „unter normal“ brach er unter Fremdlast auf ein Fünftel ein.
  Parallele Kandidaten und BLA-Bau im eigenen Pool „unter normal“ (`fz-kern-*`, alle logischen Prozessoren). „Struktur
  suchen“ bleibt „unter normal“.
- **Übergabe an die Ansicht** (vorbereitet): Die letzte Hochpräzisionsauswertung ist ein Orbit am Kern (Ball-Stopp oder
  Kern-Orbit); `navigate::handover_for(frame)` liefert ihn, wenn `check_reuse` passt. Eingebunden wird er in `refs.rs`
  (Absprache in [p4-welle-c-absprachen.md](../messungen/p4-welle-c-absprachen.md), Abschnitt P5-1).

## 16. Änderungen V2, Paket P5 Welle 2 (Stand 2026-12-06)

Entwurf [v2-funktionen.md](../entwurf/v2-funktionen.md) §1, §2, §5, §8; Herleitungen [innenerkennung.md](../herleitung/innenerkennung.md), [bla.md §5](../herleitung/bla.md), [strom.md](../herleitung/strom.md), [stripe.md](../herleitung/stripe.md); Messungen [v2-bench.md](../messungen/v2-bench.md).

- **Innenerkennung:** `EngineSettings::interior_detection` (`Auto` | `On` | `Off`, Standard `Auto`); Regel `Worker::interior_for`: ein bei einem Minibrot-Kern als Referenz, der ≥ 2⁻⁵ der halben Diagonale groß ist; sonst entscheidet eine vorige Ansicht derselben Formel in der Nähe (Zoom ±2²⁴): ein ab 2 % nicht entkommener Pixel (`Worker::interior_hint`); ohne sie: Referenz nicht entkommen (kein im Bild winziger Kern) oder `max_iter ≥ 50.000`. Julia-Modus nur mit anziehendem kritischem Orbit; nur K1/K2. CPU: `DeepOptions::interior`; GPU: Kernel-Merkmal `DeepFx::interior` (`KernelKey::DeepFx`, +8 Byte Zustand). Früh erkannte Pixel: `INTERIOR | INTERIOR_EARLY`, `n` = Iteration der Erkennung. `EngineStatus::interior` (Anteil), `ViewTimings::interior`; die Statuszeile zeigt „Innen erkannt n %“.
- **Zyklus-Schleife:** Referenzen der Mitte und der Verfeinerung werden mit `OrbitOptions::cycle_spacing_log2` gerechnet; endet der Orbit mit Schleife, nutzt die Engine ihn bis zu einem 2⁶-fach kleineren Pixelabstand (`ReuseRefusal::CycleLoop`).
- **Betrags-BLA:** Die Leiter gibt Betragsformeln und Tricorn ab ≈ 5.000 Iterationen die BLA-Stufe (wie Mandelbrot); Tabellen je Referenz/Spur/ε wie bisher.
- **Strom (GPU parallel zur Referenz):** neue Referenz der Mitte mit `refs::spawn_with(.., stream)`; ab 2¹⁶ Orbitwerten rechnet die Ansicht auf einem wachsenden GPU-Puffer (`fz_engine::stream`, `fz_gpu::GpuStream`), Tabelle schrittweise (`IncrementalBla`), bitgleich zur Rechnung nacheinander. Bedingungen und Takt: [strom.md §2](../herleitung/strom.md). Statuszeile „Rechne n % · Referenzpunkt m %“, Zahlentyp „… · parallel zur Referenz“. `ViewTimings::first_pixels_ms`. `FZ_STREAM=0` schaltet ab.
- **Stripe-Färbung:** `Coloring::stripe` (fz-color). Braucht die Färbung den Zusatzkanal (`StripeColoring::raw_params`), rechnen Ansicht und Bildaufträge ihn mit (`UnitSpec::stripe`; CPU `deep_tile_aux`, GPU Kernel-Merkmal `DeepFx::stripe` mit Ausgabe `RawAux`). Ein/Aus und Änderungen von Streifenzahl oder Mittelung rechnen neu; Stärke, Mischung, Farbdichte und Phase färben nur um. Nur Deep-Weg K1/K2; nicht im Strom.
- **Threads (P5-2-Anschluss):** `fz_num::warm_up_threads(&[16, 24, 40, 64, 100, 160, 250, 400, 520])` 1,5 s nach dem Start im Hintergrund (`FZ_ORBIT_WARMUP=0` aus); solange eine Referenz rechnet, nutzt die Engine für CPU-Pixel einen Pool mit „logische Prozessoren − Orbit-Budget“ Threads (`Worker::cpu_pool`); die Statuszeile zeigt die Threads des Referenzorbits im Hinweis.
- **CPU-Vorschau in Bändern:** Die Vorschau (jedes 4. Pixel) rechnet in Bändern von etwa `target_ms`. Vorher war sie ein Schritt; in großer Tiefe (K4–K7 auf der CPU, solange der GPU-Kernel übersetzt) dauerte er Minuten und verhinderte den Wechsel auf die GPU (Regressionstest `tests/engine.rs::view_switches_to_gpu_when_kernel_is_ready`).
- **Kernsuche (P5-1):** `refs::compute` übernimmt am Ziel die Referenz der Kernsuche (`navigate::handover_for`).

## 17. Änderungen V2, Entdecken Welle 2 (Stand 2026-12-06)

Entwürfe: [entdecken-v2.md](../entwurf/entdecken-v2.md) §3.3, §3.10, §3.11 und [v2-funktionen.md](../entwurf/v2-funktionen.md) §6;
Mathematik: [herleitung/entdecken-misiurewicz-ziele.md](../herleitung/entdecken-misiurewicz-ziele.md) §5–8; QA:
[v2-entdecken2-qa.md](../messungen/v2-entdecken2-qa.md). Alles additiv, keine Signaturänderung.

| API (`lib.rs`) | Was | Ereignisse |
|---|---|---|
| `TargetRequest::MinibrotsAt { points, radius_frac, max_results }` | Mehrere Minibrots auf einmal („Symmetrie aufbauen“, Autopilot): ein Hochpräzisionsorbit an der Bildmitte als Perturbationsbezug, Ball-Periode und Newton je Punkt parallel (`fz-kern`-Pool), Hochpräzision je verschiedenem Kern (doppelte Perioden einmal); bei kurzem Bezug (Mitte entkommt früh) je Punkt ein eigener Orbit wie V1 | je Fund `NavEvent::Minibrot`, am Ende `NavEvent::Done` (oder `Failed`) |
| `find_target_detached(loc, w, h, request)` (freie Funktion) | wie `Engine::find_target`, ohne die Engine: für Threads, die nur einen `JobSubmitter` halten (Vielfalt-Galerie) | wie `find_target` |

- **Vielfalt-Galerie** (fz-app `discover/vielfalt.rs`): ein eigener Thread mit `JobSubmitter`; Bewertungsbilder 426 × 240 über
  `submit_image_ext(.., ImageJobOptions { raw_only: true })`, Priorität `Thumbnail` (die Ansicht geht vor), je Runde 4 Kinder
  parallel; Navigations-Mutationen über `find_target_detached` (je höchstens 10 s). Orte mit `reference_estimate_seconds > 2 s`
  entfallen.
- **Strukturfinder** (fz-core, `structure.rs`/`misiurewicz.rs`): `DomainHit::dist_log2` (Newton-Schritt `|Z_{q+p} − Z_q| /
  |Z'_{q+p} − Z'_q|`) und `DomainScan::early` (je Periode die früheste Präperiode mit geschätztem Abstand unter dem halben
  Bildradius). „Was ist hier?“ prüft abwechselnd frühe und starke Domänen, Perioden 1 … 40 statt 24, Newton höchstens 24 Schritte,
  nach drei Funden beenden zehn erfolglose Versuche die Spiralsuche. Gemessen in 10⁷⁵ (p20353): beide großen Spiralen gefunden
  (M(40707, 39), 6 Pixel neben der Bildmitte der Spirale), gesamt ≈ 16 s (vorher ≈ 15 s, nur winzige Spiralen).
- **Ziel-Tiefen** (fz-core `navigate.rs`): `depth_targets` lässt die Julia-Form weg, wenn sie nicht mindestens
  `JULIA_MIN_DEEPER_LOG2` (2¹) tiefer als die Ansicht liegt; `main_targets` wählt die drei Karten der Zielwahl (fehlt die
  Julia-Form, rückt die nächste Formstufe nach).

## 18. Änderungen V2, Video-Paket (Stand 2026-12-06)

Entwurf: [v2-funktionen.md §4.4](../entwurf/v2-funktionen.md) (Ring-Schlüsselbilder, P5-4), [faerbung-v2.md §12 O2](../entwurf/faerbung-v2.md)
(ruhiges Leuchten); QA und Messungen: [v2-video-qa.md](../messungen/v2-video-qa.md). Grundlage bleibt [ADR 003](../entscheidungen/003-video-schluesselbilder.md);
eine Exponential Map wird nicht gebaut (Gewinn nur ≈ 1,6×, siehe Entwurf §4.2).

### 18.1 Engine (additiv)

- **`ImageJobOptions::compute_rects: Option<Vec<[u32; 4]>>`** (`jobs.rs`): Nur diese Rechtecke `[x, y, w, h]` rechnen, nur mit
  `raw_only`. Jedes Rechteck wird ein Durchgang (bei mehr als 4 Mio. Pixeln in Kacheln), über die vorhandene Kachel-Schnittstelle
  (`fz_gpu::Tile`, CPU `tile`); keine Kernänderung. Nicht gerechnete Pixel sind `PENDING`. Ohne die Option unverändert.
- **`JobSubmitter::gpu_context()`**: Gerät der Engine, für die Färbung je Videobild auf der GPU (eigene Pipelines, die Engine bleibt
  unberührt; kein zweiter Geräteverlust-Rückruf).
- **Färbe-Shader** (`fz-gpu` `color.rs`, `wgsl/color.wgsl`): `CParams` (208 Byte) hat zusätzlich einen Ausschnitt (`ox, oy, out_w,
  out_h`, Band `tyo`), feste Statistik (`flags` Bit 1: `n_min`, `u_max` und Histogramm vorgegeben, keine Statistik-Durchgänge) und die
  Quantil-Abbildung des Videos (`map_n`, `map_top`; Tabelle am Ende des Statistik-Puffers `Stats::qmap`, weil die Geräte-Grenze von
  8 Speicherpuffern je Stufe erreicht ist). Ohne diese Angaben färbt der Shader wie bisher (Ansicht, Bildaufträge).
  `fz_gpu::VideoColorizer`: `upload_raw`, `set_stats`, `colorize_crops` (mehrere Ausschnitte, Submits zu höchstens 2 Mio. Pixeln,
  **ein** gemeinsames Auslesen). GPU = CPU nach [faerbung.md §4](faerbung.md) (Test `fz-video/tests/gpu_color.rs`).

### 18.2 Ring-Schlüsselbilder (`fz-video/src/ring.rs`)

- **Korrektur des Entwurfs:** Die Mitte von Schlüsselbild `j` ist nur unsichtbar, solange `j` das äußere Bild ist; als inneres Bild
  (Abschnitt `j − 1`) wird es ganz gezeigt. Deshalb wird die Mitte nicht weggelassen, sondern **gefüllt**.
- **Geometrie:** Loch `H₁` = Rechteck der relativen Halbgröße 0,45 (deckende Fläche des inneren Bilds) minus 6 Pixel (Mip-Filter,
  3×3-Nachbarschaft der Färbung), Kanten auf 4 ausgerichtet; Zwischenringe `H_m \ H_{m+1}` (`m = 1 … L`), Kern `H_{L+1}` gerechnet
  (`H_{m+1}` so, dass jeder `2^m`-Block der Quelle außerhalb von `H₁` liegt). Ist die tiefste Quelle das Ziel (ganz gerechnet), füllt es
  auch den Kern.
- **Füllen** (nach Ankunft der `L` tieferen Rohbilder, vor dem Färben): Rohwert des Pixels von Schlüsselbild `j + m`, dessen Mitte dem
  Punkt am nächsten liegt (Versatz `2^−(m+1)` Pixel), `de · 2^−m` (Distanz in eigenen Pixeln, nicht bei Lyapunov), Flucht oder
  Konvergenz ab den eigenen Iterationen → innen. Danach ist das Rohbild vollständig.
- **Wann:** automatisch nur für Schlüsselbilder über `RING_MIN_PX` = 4.194.304 Pixel (ab 1080p-Video); `L = 2` bis 3840 × 2160, darüber
  `L = 1`. Grund (gemessen): Bis zu dieser Größe rechnet die Engine ein Schlüsselbild in einem Durchgang; fünf Ring-Durchgänge kosten auf
  der GPU feste Anteile (Anlauf, Ausläufer der tiefsten Pixel, Auslesen), die die 15–18 % gesparten Pixel aufzehren. Darüber spart der
  Ring 10–24 % Engine-Zeit je Schlüsselbild. `VideoSettings::ring_keyframes` (aus), `ring_levels` bzw. `FZ_VIDEO_RING` (erzwingen).
- **Ablauf** (`job.rs`, `Vault`): Rohbilder bleiben, bis jedes flachere Schlüsselbild, das sie als Quelle braucht, fertig ist (vorwärts
  hält das Video `L` Rohbilder mehr und setzt die Videobilder `L` Schlüsselbilder später zusammen; rückwärts sind die Quellen schon da).
- **Bitgleichheit:** Videobilder sind außerhalb der sichtbaren Zwischenringe des inneren Bilds bitgleich zu Videos ohne Ring
  (vorwärts und rückwärts, Tests); innen weichen sie um Abtastrauschen ab (PSNR des ganzen Videos 35–42 dB).

### 18.3 Färbung je Videobild (Farbanimation, ruhiges Leuchten)

- **Wann:** Farbanimation an **oder** die Färbung hängt vom Pixelmaßstab ab (`colors::scale_dependent`: Kantenbetonung, Leuchten,
  Relief mit Ausgleich < 1) und `VideoSettings::calm_effects` (Standard an). Sonst ruhige Farben wie bisher (jedes Schlüsselbild einmal
  gefärbt, bitgleich zu vorher).
- **Maßstab:** äußeres Schlüsselbild mit `scaled_for_pixels(r)`, `r = (Schlüsselbildhöhe/Videohöhe) · 2^−f`, inneres mit `2r`; die
  Leuchtweite usw. ist damit in jedem Videobild die eingestellte Zahl an Videopixeln (kein Pumpen am Schlüsselbildwechsel; P8-Maß für
  Neon-Filament 12,7 → 0,7, Grundlinie 2,6). Ohne `calm_effects` (nur Animation) fest der Maßstab der Schlüsselbilder wie vorher.
- **Ausschnitt:** Vom äußeren Bild wird nur der Ausschnitt gefärbt, den das Videobild zeigt (`assemble::outer_crop`, Rand 8 Pixel,
  Ursprung durch 4 teilbar → dieselben Mip-Pixel; `Keyframe::cropped`), auf der CPU zusätzlich ohne die vom inneren Bild verdeckte Mitte.
- **GPU:** `VideoSettings::gpu_color` (Oberfläche: aus im CPU-Modus). Rohbilder werden beim Fertigwerden hochgeladen; je Videobild zwei
  Färbungen und ein Auslesen, Mip-Stufen und Zusammensetzen auf der CPU. Fehler (auch Geräteverlust) → weiter auf der CPU. Gemessen 720p:
  21–27 ms je Videobild (CPU vorher 100–147 ms). `Timings::frame_color_s`, `frame_color_backend`.
- **Schätzung** (`estimate`): Färbung je Videobild ≈ 1,6 Schlüsselbilder × 4 ms/Mpx (GPU) bzw. 1,35 × 14 ms/Mpx (CPU); Ringe × 0,85 auf
  die Schlüsselbilder; Speicher + 16 Byte/Pixel je gehaltenem Rohbild.
