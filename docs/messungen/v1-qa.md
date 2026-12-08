# V1-QA: Funktion, Leistung, Robustheit, Bedienbarkeit

- **Stand:** 2026-12-04
- **Prüfer:** Agent „QA & Feinschliff“ (parallel zum Agenten „GPU-Genauigkeit“, der `fz-gpu` bearbeitet hat);
  Nacharbeit und Abschluss von V1: Agent „Abschluss“ (Abschnitt 9)
- **Testrechner:** Windows 10, RTX 3060 (Vulkan und DX12), AMD Radeon iGPU (Vulkan), 16 logische Kerne;
  Release-Build `cargo build --release -p fz-app`
- **Methode:** Automatik-Skripte (`fractalzoom --script … --out … --data-dir …`) mit echten Maus- und
  Tastaturereignissen über die Eingabeschicht, Bildschirmfotos, Exporte als Messbilder, Pixelvergleich
  GPU ↔ CPU (eigenes PNG-Vergleichsskript: Anteil der Pixel mit einer Kanalabweichung > 48), Protokoll
  `fractalzoom.log` (neu, siehe B12). Neue Skript-Aktionen für die QA: `key`, `open_file`,
  `save_location`, `copy_paste_location`, `bookmark_open/rename/delete`, `settings`, `color_cycle`,
  `frame_stats` (Bildzeiten des UI-Threads).
- **Bilder:** [`v1-qa/`](v1-qa/) (Auswahl, Liste in Abschnitt 8). Leistungstest: [`v1-bench.md`](v1-bench.md)
  (am Ende mit der neuen Leiter neu erzeugt).

## 1. Zusammenfassung

| Bereich | Ergebnis |
|---|---|
| Funktion | Alle 41 Formeln und 27 Julia-Varianten rechnen auf GPU und CPU; Orte, Lesezeichen, Verlauf, Dateien, Farben, Entdecken, Minibrot, Export (720p–4K, 1–4×, 8/16 Bit), Video (MP4, PNG, Abbruch) funktionieren. 16 Befunde: 15 behoben, B14 untersucht (keine Ursache im Programm, Abschnitt 9). Neu: „Über Fractalzoom“, Programmsymbol, portable ZIP-Ausgabe. |
| Leistung | Start bis erstes Bild ≈ 0,6 s; UI-Thread im Mittel 0,4–2 ms je Frame, auch bei 4K in 10¹¹³⁵; Umfärben flüssig (60 Bilder/s bei „Farben laufen lassen“). 4K×4 bei 10¹¹³⁵ in 46 s; interaktive 4K-Ansicht dort jetzt 3,2 s statt 14,7 s (Abschnitt 9.2). |
| Robustheit | Keine Panik in allen Läufen. Stürme, Minimieren, Fenstergröße, 10⁹⁹³⁴, 10⁹ Iterationen, kaputte Dateien: bedienbar, kein Absturz. Behoben: 4K-Tiefe fiel beim Ändern der Fenstergröße auf die CPU (> 60 s statt 2 s); seltener Absturz beim Beenden (B10, Ursache gefunden, Abschnitt 9.1). |
| Bedienbarkeit | Verständlich und modern. Verbessert: englische Fehlertexte, schwarze/leere Standardansichten (Lyapunov, Julia-Mengen, Exponential, Kehrwert), Julia-Schalter in der Übersicht, Hilfe unvollständig, Dialoge bei 150 % abgeschnitten. |

## 2. Funktion

### 2.1 Alle Formeln, GPU gegen CPU

Skript: alle 41 Formeln in der Standardansicht und (wo möglich) im Julia-Modus über die Taste `J`, je ein
720p-Export; einmal mit `Auto` (GPU), einmal mit `"compute": "Cpu"` (4 Threads). Laufzeit 20 s (GPU)
bzw. 38 s (CPU) für 136 Bilder.

- **Deep-Formeln:** höchstens 1,3 % abweichende Pixel (Burning Ship), sonst < 0,5 %; überall am Rand des
  Fraktals (chaotische Pixel), keine Flächen.
- **Standard-Weg (GPU f32 gegen CPU f64), auffällig:**

  | Ansicht | Pixel abweichend | Bemerkung |
  |---|---:|---|
  | Kosinus hyperbolicus, Julia | 6,5 % | chaotische Bänder; f32-Transzendente |
  | Potenzturm | 3,0 % | |
  | Sinus, Julia | 2,7 % | |
  | Magnet I, Julia | 2,6 % | |
  | Sierpiński | 0,7 % | im Test `standard_all_formulas_match_cpu` mittleres Δn −0,06 (systematisch, unter der Grenze) |
  | Exponential, Julia bei c = −0,33 + 2,15i | 15 % (64×36-Test) | darum bleibt die Vorgabe c = 0,3 (siehe B6) |

- **Nova** ist auf GPU und CPU fast schwarz (B7, Färbung).
- **DX12** (`FZ_BACKEND=dx12`): alle Formeln laufen; Kernel beim ersten Start in 850 ms übersetzt (so
  lange rechnet die CPU, erstes Bild 1,5 s). Gegenüber Vulkan höchstens 2,5 % abweichende Pixel (Magnet I
  Julia), sonst < 1 %.
- **AMD-iGPU** (`FZ_ADAPTER=amd`, 720p): alle geprüften Formeln, 10⁹⁷ in 1,4 s, Export 720p 2× in 8,6 s.

Übersicht der Standardansichten (nach den Änderungen): [`v1-qa/formeln-standard.jpg`](v1-qa/formeln-standard.jpg),
Julia-Modus: [`v1-qa/formeln-julia.jpg`](v1-qa/formeln-julia.jpg).

### 2.2 Weitere Funktionen

| Funktion | Geprüft | Ergebnis |
|---|---|---|
| Navigation | Mausrad, Ziehen, Doppelklick, Rechtsklick, Rahmen, `+`, Pfeile, `Q`/`W`, `Pos1` | ok |
| Verlauf | Rücktaste, `back`, `forward`, `Strg+Y` | ok; Gesten innerhalb 700 ms bilden einen Eintrag (gewollt) |
| Orte | `.fzl` speichern/öffnen, PNG mit Metadaten öffnen, Kopieren/Einfügen | Ort, Iterationen und Farben stimmen exakt überein |
| Kaputte Dateien | abgeschnittene `.fzl`, Zufalls-PNG, fremdes PNG, fehlende Datei | kein Absturz; Meldungen waren englisch/technisch (B4, behoben) |
| Lesezeichen | anlegen, umbenennen (lang, Umlaute), löschen, öffnen, Vorschaubilder | ok; nach Neustart vorhanden |
| Farben | alle 20 Vorlagen, 4 Verteilungen, Dichte, Phase, Innenfarbe, Kanten, Newton-Schattierung 0/1/3, Farben laufen lassen | ok, Umfärben ohne Neurechnung |
| Entdecken (`E`) | Seepferdchental | 6 Vorschläge mit Rahmen; Leiste verdeckt das untere Drittel des Bildes (Rahmen dort unsichtbar) |
| Minibrot (`M`) | zweimal ab Seepferdchental | Periode 29 bei Zoom 3,6·10⁵, dann Periode 102 bei 1,4·10¹³, je < 1 s |
| Auflösungen | 720p, 1080p, 1440p, 4K beim Erkunden | ok |
| Auto-Iterationen | tiefe Orte | gespeicherte Iterationen gingen verloren (B3, behoben) |
| Formelparameter, Lyapunov-Folgen | Phoenix p, Nova-Relaxation, Glynn-Exponent, AABAB, BBBBBBAAAAAA, A, Drehung 30° | siehe 2.3 |
| Export | 720p 1×/8 Bit, 1080p 2×, 1440p 3×/16 Bit, 4K 1×, 720p 4×/16 Bit, 4K 4× (einmal) | Größe, Bittiefe und Metadaten (Ort, Färbung, Rechenweg) stimmen; PNG lässt sich wieder öffnen |
| Video | MP4 720p 4 s (Doppelspirale, 5 s Rechenzeit), PNG-Folge 2 s (60 Bilder + LIESMICH), MP4 bis 10²⁰ (25 s), Abbruch | ffprobe: H.264 1280×720, 30/s, 120 bzw. 150 Bilder; Abbruch löscht die Datei |
| Einstellungen | Threads, CPU/GPU, Zeitscheibe, Oberflächengröße, Farbschema, neu „Tiefzoom“ | gespeichert und nach Neustart wirksam |
| Hilfe, Ersthinweis | `F1`, Hinweis | Hilfe unvollständig (B9, behoben) |

### 2.3 Parameter, Folgen, Drehung

Je ein 720p-Export auf GPU und CPU ([`v1-qa/parameter.jpg`](v1-qa/parameter.jpg)):

| Ansicht | GPU ≠ CPU | Bemerkung |
|---|---:|---|
| Phoenix p = −0,5 / p = −0,35 + 0,2i | 0,2 % / 0 % | Regler wirken |
| Nova, Relaxation 1,6 + 0,3i | 0 % | dunkel (B7) |
| Glynn, Exponent 2 / 1,05 | 0 % | 1,05 (Reglerminimum) zeigt nur einen weichen Verlauf ohne Struktur |
| Lyapunov AABAB / BBBBBBAAAAAA / A | 0,5 % / 1,3 % / 0 % | „A“ ergibt erwartungsgemäß senkrechte Streifen |
| Seepferdchental, 30° gedreht | 2,3 % | nur Randpixel |

## 3. Leistung

| Messung | Ergebnis |
|---|---|
| `fractalzoom --bench` (25 s) | [`v1-bench.md`](v1-bench.md): 1080p 10⁹⁷ 0,51 s, 10¹¹³⁵ 0,81 s (Double-Float + Sprünge), Vorschau warm 1–2 ms, längster Submit 14,5 ms; Ziel M2 „10⁹⁷ < 0,3 s“ damit verfehlt (Genauigkeit gewählt, B16) |
| Start bis erstes fertiges Bild | ≈ 0,6 s (Protokoll „gestartet“ → „Ansicht 1 fertig“), DX12 beim ersten Start 1,5 s |
| Vorschaubilder, leerer Datenordner | sichtbare Galerie 0,63 s, Reiter „Orte“ 0,35 s |
| UI-Thread je Frame | Mittel 0,4–2,1 ms, max 9–45 ms; Abstände > 50 ms nur bei Fenster-/Auflösungswechseln |
| 4K erkunden (Mausrad, Seepferdchental) | 0,5–0,7 s je Bild, Oberfläche flüssig (max. Frameabstand 27 ms) |
| 4K bei 10¹¹³⁵ | Referenz 1,9 s, Bild 16–18 s (Double-Float + Sprünge); UI dabei 0,4 ms/Frame. **Nach 9.2:** Bild 3,2 s |
| 4K × 4 Export bei 10¹¹³⁵ | 46 s (133 Mio. Rechenpixel) |
| Speicher 4K + 4K×4-Export | Arbeitssatz max. 0,79 GB, privat max. 2,55 GB |
| Umfärben | Vorlagenwechsel ist im nächsten Bild sichtbar (Bildschirmfoto 16 ms nach der Änderung zeigt schon die neue Vorlage); 60 Bilder/s bei „Farben laufen lassen“ (auch 4K) |
| Video | 720p, 4 s, Zoom 2¹¹: 5 s; bis 10²⁰: 25 s; bis 10⁹⁷: mehrere Minuten (322 Schlüsselbilder) |
| Tiefzoom „Schnell“ | 1080p 10⁹⁷: 0,35 s statt 0,53 s, 2,1 % abweichende Pixel |

**Auffällig (an den Leiter):** Die interaktive 4K-Ansicht bei 10¹¹³⁵ braucht pro Pixel etwa 6× so lange wie
der 4K×4-Export desselben Orts (16 s für 8,3 Mio. gegenüber 46 s für 133 Mio. Pixel). → behoben, Ursache
und Messung in Abschnitt 9.2.

## 4. Robustheit

| Test | Ergebnis |
|---|---|
| Zoomsturm (200 Schritte in einem Frame), 15 Ziehgesten + 10 Mausräder | fertig nach 17 ms bzw. 0,2 s, UI max. 7 ms/Frame |
| Minimieren und Fenstergröße während 4K bei 10⁹⁷ | **vorher** > 60 s (Rückfall auf die CPU), jetzt 2,1 s (B2) |
| Größte Tiefe 2³³⁰⁰⁰ ≈ 10⁹⁹³⁴ | Oberfläche bleibt bedienbar (max. 43 ms/Frame); `Pos1` liefert die Übersicht nach 85 ms |
| Iterationen 1 und 10⁹ | 1: sofort; 10⁹: UI flüssig, Formelwechsel nach 33 ms; Lyapunov mit 10⁹ ebenso |
| Ganz heraus (Zoom 2⁻⁵⁰, Mausrad −20, `−`) | auf 2⁻⁸ begrenzt, ok |
| Nicht-endliche Eingaben (Faktor 0, Verschiebung 10³⁰⁸) | ignoriert bzw. begrenzt, kein Absturz |
| Kaputte `settings.json`, `bookmarks.json`, Vorschaubilder | Start ok, `*.defekt` angelegt, Vorschaubilder neu; Meldungen jetzt verständlich (B5) |
| Beenden während 4K×3-Export / Video | Fenster nach 0,14 s bzw. 0,16 s zu, keine halben Dateien |
| CPU-only | alle Formeln; 10⁹⁷ 720p in 3,4 s |
| DX12, AMD-iGPU | ok (siehe 2.1); beim Start und beim Ändern der Fenstergröße abgefangene wgpu-Fehler (B2; die Engine zählt sie seit 9.3 nicht mehr als Gerätefehler) |
| Panics | keine in allen Protokollen (Panic-Handler protokolliert jetzt, B12) |

## 5. Bedienbarkeit (als Neuling ohne Mathematik)

- **Fraktal wählen:** Galerie mit Vorschaubildern und Ein-Satz-Beschreibungen – klar. Mehrere
  Standardansichten waren aber überwiegend schwarz oder flächig (Lyapunov 35 % schwarz, Exponential 90 %,
  Kehrwert-Mandelbrot 75 %, Nova fast schwarz) → verbessert (B6), Nova offen (B7).
- **Julia:** Der Schalter „Julia-Modus“ nahm in der Übersicht die Bildmitte – bei Mandelbrot (−0,65) liegt
  sie innen, Ergebnis ein schwarzer Klecks. Jetzt nimmt er dort einen sehenswerten Parameter der Formel; die
  Julia-Ansicht füllt das Bild (B6).
- **Zoomen, Farben, Orte, Speichern:** Ersthinweis, Werkzeugleiste und Reiter erklären sich selbst;
  Farbvorlagen und „Zufall“ wirken sofort. Der Ersthinweis nennt jetzt auch Seitenleiste und „Bild
  speichern“.
- **Texte:** Deutsch, einheitlich („Lesezeichen“, „Ort“, „Bild speichern“). Englische Fehlertexte aus der
  JSON-Bibliothek und „(os error 2)“ ersetzt (B4, B5). Fachwörter bleiben nur, wo sie erklärt werden
  („GPU-Zeitscheibe“, „Periode“ in der Minibrot-Meldung).
- **Hilfe (`F1`):** fehlten `M`, `Esc`, `Strg+Z/Y` und der Hinweis auf „Video“ (B9, ergänzt).
- **Größen und Skalierung:** 1280×720 bei 100 % gut; bei 150 % verschwinden Werkzeugleisten-Beschriftungen
  (nur Symbole, Auflösung dann im Reiter „Ansicht“), der Video-Dialog war oben und unten abgeschnitten,
  „Video erstellen“ unerreichbar (B8, behoben; ebenso Einstellungen). 2560×1440 bei 125 % gut. Helles
  Farbschema gut lesbar.
- **Fehlermeldungen und leere Zustände:** „Noch keine Lesezeichen …“ erklärt den nächsten Schritt; Export-
  und Video-Dialog schätzen Dauer und Größe.

Bilder: Erster Start [`v1-qa/erster-start.jpg`](v1-qa/erster-start.jpg), Entdecken
[`v1-qa/entdecken.jpg`](v1-qa/entdecken.jpg), 150 % vorher [`v1-qa/150-prozent-vorher.jpg`](v1-qa/150-prozent-vorher.jpg).

## 6. Fehlerliste

| # | Schwere | Fehler | Status, Ort |
|---|---|---|---|
| B1 | mittel | `check_reuse` (fz-core) prüfte Ball-Stopp-Orbits ohne Kern nicht; nur die Engine umging es | behoben: `Reference::ball_quotient_log2`, `ReuseRefusal::BallStop`, `BALL_REUSE_LOG2` in [`reference.rs`](../../crates/fz-core/src/reference.rs) mit Test; Engine nutzt nur noch `check_reuse` ([`refs.rs`](../../crates/fz-engine/src/refs.rs)) |
| B2 | hoch | Vorübergehender GPU-Fehler (`map_async nicht fertig`, während die Oberfläche beim Ändern der Fenstergröße/Start die Surface neu einrichtet) → Ansicht bzw. Export sofort auf der CPU: 4K bei 10⁹⁷ > 60 s | behoben in der Engine: erneuter GPU-Versuch, Schübe < 500 ms zählen einmal, CPU erst nach > 6 Fehlern (`worker::count_gpu_error`, [`view.rs`](../../crates/fz-engine/src/view.rs), [`jobs.rs`](../../crates/fz-engine/src/jobs.rs)). **Ursache in `fz-gpu` behoben** (9.3): `wait_mapped` erkennt den verlorenen Rückruf, neuer Fehler `GpuError::Busy` zählt nur ¼ |
| B3 | hoch | Auto-Iterationen verwarfen die Iterationen geladener Orte (Datei, Lesezeichen, PNG): 10⁹⁷ mit 10⁶ gespeichert → 131 000 → Bild fast schwarz; die Rückmeldung erkannte „fast alles innen, Rest spät“ nicht | behoben: `AutoIter::adopt`, neue Regel `late_share_of_escaped` ([`autoiter.rs`](../../crates/fz-app/src/autoiter.rs), [`app.rs`](../../crates/fz-app/src/app.rs)), Tests |
| B4 | mittel | Fehlermeldungen beim Öffnen: „EOF while parsing a value at line 1 column 46“, „(os error 2)“, ohne Dateinamen | behoben ([`locfile.rs`](../../crates/fz-app/src/locfile.rs)): Dateiname + verständlicher Text, Einzelheiten im Protokoll |
| B5 | niedrig | Meldungen bei kaputter `settings.json`/`bookmarks.json` mit englischem serde-Text | behoben ([`settings.rs`](../../crates/fz-app/src/settings.rs), [`bookmarks.rs`](../../crates/fz-app/src/bookmarks.rs)) |
| B6 | mittel | Unattraktive Standardansichten: Lyapunov mit Raten > 4 (35 % schwarz), Exponential 90 % schwarz, Kehrwert-Mandelbrot 75 % schwarz; Julia-Vorgaben vieler Deep-Formeln ergaben schwarze Kleckse; Julia-Ansicht zu klein; Julia-Schalter nahm in der Übersicht einen Innenpunkt | behoben ([`formula.rs`](../../crates/fz-core/src/formula.rs): Lyapunov [2,4]×[2,44;3,56] mit Test, 13 neue Julia-Vorgaben aus Randpunkten mit Detailbewertung; [`app.rs`](../../crates/fz-app/src/app.rs): `julia_param_for_toggle`, Julia-Zoom 2^0,2 für Deep-Formeln) |
| B7 | mittel | Nova fast schwarz (GPU und CPU): Newton-Schattierung `exp(−0,05·n)` mit absolutem `n`, Nova braucht 50–200 Schritte | behoben (9.4): `v = (n − n_min) + frac` in [`fz-color`](../../crates/fz-color/src/lib.rs) und [`color.wgsl`](../../crates/fz-gpu/src/wgsl/color.wgsl), Tests |
| B8 | mittel | Video- und Einstellungsdialog bei 150 % / kleinem Fenster abgeschnitten, Knöpfe unerreichbar | behoben (Inhalt scrollt, [`video.rs`](../../crates/fz-app/src/video.rs), [`ui_dialogs.rs`](../../crates/fz-app/src/ui_dialogs.rs)) |
| B9 | niedrig | Hilfe ohne `M`, `Esc`, `Strg+Z/Y`, Video; Benutzerhandbuch beschrieb noch die Platzhalter-Engine | behoben ([`ui_dialogs.rs`](../../crates/fz-app/src/ui_dialogs.rs), [benutzung.md](../benutzung.md)) |
| B10 | mittel | Seltener Speicherzugriffsfehler beim Beenden (Exit-Code 139; vorher etwa jeder 4.–8. kurze Lauf), nach „Engine beendet“, vor Rückkehr aus `run_native` | **behoben** (9.1): Abbaureihenfolge Vulkan-Treiber ↔ Fenster, [`gpu_life.rs`](../../crates/fz-app/src/gpu_life.rs). Vorher teilweise: Der Shader-Thread wird jetzt gestoppt und abgewartet ([`compile.rs`](../../crates/fz-engine/src/compile.rs)); danach 2 Abstürze in etwa 45 Läufen, mit `FZ_CRASH_TRACE=1` keiner in 20. Ursache vermutlich der Treiber beim Abbau des Geräts; Einstellungen und Lesezeichen sind zu diesem Zeitpunkt gespeichert. `FZ_CRASH_TRACE=1` protokolliert Ausnahmen erster Stufe zur Eingrenzung. |
| B11 | niedrig | Neuer Export während eines laufenden ließ den alten verwaist weiterlaufen (nur über Automatik erreichbar) | behoben ([`export.rs`](../../crates/fz-app/src/export.rs)) |
| B12 | mittel | Kein Protokoll, kein Panic-Handler: Fehler und Abstürze der Fenster-exe gingen spurlos verloren | behoben: [`logging.rs`](../../crates/fz-app/src/logging.rs) (`fractalzoom.log`, Panic-Hook mit Backtrace, Hinweisfenster bei Abbruch des UI-Threads, Ausnahmefilter für Abstürze außerhalb von Rust) |
| B13 | niedrig | Automatik `dialog none` schloss das Fraktal-Menü nicht | behoben ([`ui_main.rs`](../../crates/fz-app/src/ui_main.rs)) |
| B14 | niedrig | Glättung in großer Tiefe mit BLA: Farbbänder mit körnigen Kanten (10⁹⁷, CPU und GPU gleich) | untersucht (9.5): weder BLA noch Farbweg noch Histogramm; echte Struktur (Unterabtastung, Median 112, 1 % über 6.000 Iterationen je Pixel). Abhilfe: Kantenglättung beim Speichern |
| B15 | niedrig | Entdecken-Leiste verdeckt Vorschlagsrahmen im unteren Bilddrittel | behoben (9.6): Leiste einklappbar und durchscheinend, Rahmen des Vorschaubilds unter der Maus liegt über der Leiste |
| B16 | info | Leistung: Deep-Leiter jetzt `dfexp+bla` (Genauigkeit vor Tempo, Entscheidung des Leiters): 1080p 10⁹⁷ 0,51 s statt 0,18 s (Roadmap-Ziel < 0,3 s verfehlt) | neue Einstellung „Tiefzoom: Genau (Standard) / Schnell (kleine Fehler möglich)“, gespeichert, über `EngineSettings::fast_deep_zoom` an die Leiter ([`render.rs`](../../crates/fz-engine/src/render.rs), [`ui_dialogs.rs`](../../crates/fz-app/src/ui_dialogs.rs)); `fz-gpu` unverändert |

## 7. Hinweise für `fz-gpu` (Stand der QA; Punkte 1, 2, 4, 5, 6 inzwischen erledigt, siehe Abschnitt 9)

1. **`renderer.rs` `wait_mapped`:** Liefert `poll(Wait)` ohne Fehler, der `map_async`-Rückruf ist aber noch
   nicht gekommen (gleichzeitig `Surface::configure` im UI-Thread: „Failed to wait for GPU to come idle
   before reconfiguring the Surface“), gibt die Funktion nach 4 `Poll`-Versuchen mit „map_async nicht fertig“
   auf. Sie sollte bis zur Frist weiter warten. Tritt bei jedem Start (alle Adapter) und bei jedem Ändern der
   Fenstergröße auf; die Engine fängt es jetzt ab (B2).
2. **Nova-Färbung (B7):** in `color.wgsl` und `fz_color::color_pixel` (Spezifikation faerbung.md §2.4)
   `v = (n − n_min) + frac` statt `n + frac` für konvergierte Pixel. `n_min` zählt dort schon CONVERGED.
3. **Standard-Weg f32:** größte Abweichungen GPU ↔ CPU bei transzendenten Julia-Mengen (Kosinus hyperbolicus
   6,5 %, Sinus 2,7 %, Magnet I 2,6 %, Potenzturm 3 %); Sierpiński mit systematischem mittlerem Δn −0,06.
4. **4K-Ansicht in großer Tiefe** etwa 6× langsamer pro Pixel als der Export (Abschnitt 3).
5. **clippy:** 14 Warnungen in `fz-gpu` (`ir.rs` redundant guards, `job.rs`, `lib.rs`, `renderer.rs`); die übrigen Crates sind ohne Warnung.
6. **Glättung mit BLA in der Tiefe (B14):** körnige Bandkanten bei 10⁹⁷ auf CPU und GPU – vermutlich
   überspringt ein BLA-Schritt die Fluchtgrenze, `|z|` ist dann weit über R.

## 8. Skripte und Bilder

- **QA-Skripte** in [`crates/fz-app/scripts/`](../../crates/fz-app/scripts/): `qa-formeln`, `qa-funktion`,
  `qa-export`, `qa-video`, `qa-robust`, `qa-leistung`, `qa-oberflaeche`, `qa-parameter`, `qa-autoiter`,
  `qa-tiefzoom` (jeweils unter 3 Minuten; Voraussetzungen stehen in der ersten `log`-Aktion).
- **Bilder** in [`v1-qa/`](v1-qa/):

  | Datei | Inhalt |
  |---|---|
  | [`formeln-standard.jpg`](v1-qa/formeln-standard.jpg) | alle 41 Standardansichten (GPU, nach den Änderungen) |
  | [`formeln-julia.jpg`](v1-qa/formeln-julia.jpg) | alle 27 Julia-Ansichten über die Taste `J` |
  | [`lyapunov-vorher-nachher.jpg`](v1-qa/lyapunov-vorher-nachher.jpg) | Lyapunov: Raten bis 4,78 (rechts schwarz) → [2, 4] |
  | [`tief-1e97-autoiter-vorher-nachher.jpg`](v1-qa/tief-1e97-autoiter-vorher-nachher.jpg) | 10⁹⁷ aus Datei mit Auto-Iterationen: vorher fast schwarz, nachher richtig (B3) |
  | [`fehlermeldungen-vorher-nachher.jpg`](v1-qa/fehlermeldungen-vorher-nachher.jpg) | Meldungen beim Öffnen kaputter Dateien (B4) |
  | [`150-prozent-vorher.jpg`](v1-qa/150-prozent-vorher.jpg), [`150-prozent-nachher.jpg`](v1-qa/150-prozent-nachher.jpg) | Dialoge bei 150 % auf 1280×720 (B8) |
  | [`erster-start.jpg`](v1-qa/erster-start.jpg) | erster Start mit erweitertem Willkommenshinweis |
  | [`entdecken.jpg`](v1-qa/entdecken.jpg) | Entdecken-Vorschläge (B15) |
  | [`parameter.jpg`](v1-qa/parameter.jpg) | Formelparameter, Lyapunov-Folgen, Drehung |
  | [`einstellungen-tiefzoom.jpg`](v1-qa/einstellungen-tiefzoom.jpg) | neue Einstellung „Tiefzoom“ |

## 9. Abschluss von V1 (Agent „Abschluss“)

Nacharbeit nach der QA: Fehler B2, B7, B10, B14, B15 und die Hinweise aus Abschnitt 7, dazu „Über
Fractalzoom“, Programmsymbol, Version im Fenstertitel und die portable Ausgabe. Messungen auf demselben
Rechner (RTX 3060, Vulkan), Release-Build.

### 9.1 Absturz beim Beenden (B10) – Ursache und Abhilfe

- **Eingrenzung:** Schleife „starten, erstes Bild abwarten, beenden“ (Skript `quit`), Exit-Code über
  PowerShell. Ohne Änderung **5 Abstürze in 210 Läufen**, jeweils `0xC0000005`, immer nach
  „Engine beendet“ und nach dem Freigeben der App, aber vor der Rückkehr aus `run_native`; weder der
  Ausnahmefilter (`fractalzoom.log`) noch Windows (Ereignis 1000) verzeichnen etwas. Viele zusätzliche
  Threads, die beim Beenden enden, ändern die Rate nicht (1 in 25) – Threads der Engine sind es nicht.
- **Ursache:** eframe baut beim Schließen die Oberfläche ab. `wgpu::Surface` gibt dabei zuerst die Surface im
  Kern frei – mit ihr die letzten Verweise auf Gerät und Instanz, also `vkDestroyDevice` und
  `vkDestroyInstance`, wobei der Vulkan-Loader die Treiber-DLLs entlädt – und erst danach ihr
  `Arc<Window>` (Feld `_handle_source`), also das Fenster. Naheliegende Erklärung (ohne Debugger nicht belegt): Der Treiber hängt sich für die Swapchain in das
  Fenster ein; erreicht beim `DestroyWindow` eine Nachricht noch diesen Haken, springt sie in
  entladenen Code. Ein Zugriffsfehler in einem Fensterprozedur-Rückruf beendet den Prozess am
  Ausnahmefilter vorbei – deshalb fehlte jede Spur im Protokoll.
- **Abhilfe:** [`gpu_life.rs`](../../crates/fz-app/src/gpu_life.rs): Die Oberfläche hält Klone von Instanz,
  Adapter, Gerät und Warteschlange bis nach `run_native`. Fenster und Surface sind dann schon weg; danach
  wartet sie, bis die GPU leer ist, und gibt Warteschlange, Gerät, Adapter und Instanz in dieser Reihenfolge
  frei (Protokoll: „GPU freigegeben“). Die Diagnose-Ausgaben der Eingrenzung sind wieder entfernt.
- **Messung:** mit der Abhilfe 0 Abstürze in 150 Läufen; Abnahme mit dem fertigen Build: **0 in 100 Läufen** (jedes Protokoll endet mit „GPU freigegeben“), zusammen 0 in 250.

### 9.2 4K-Ansicht in großer Tiefe 4,6× schneller

- **Ursache** (Diagnosetest `t_k5::k5_submit_profile`, Regler-Verlauf je Submit): Ein Dispatch kostet je
  aktivem Pixel einen festen Anteil (Zustand laden und speichern, Pixelort, Kompaktierung) von etwa 1,5 ns,
  so viel wie rund 50 Iterationsschritte. Im Hauptdurchgang einer 4K-Ansicht sind 7,8 Mio. Pixel aktiv:
  Schon Budget 1 brauchte 12 ms und damit mehr als die Zielzeit (0,65 · 14,4 ms). Der Regler blieb
  bei Budget 1 hängen, 650 statt 4.000–7.000 Pixel-Schritte je µs. Der Export rechnet in Kacheln zu
  1 Mio. Pixel und war deshalb nicht betroffen.
- **Abhilfe** (`fz-gpu`, [`job.rs`](../../crates/fz-gpu/src/job.rs), [`util.wgsl`](../../crates/fz-gpu/src/wgsl/util.wgsl)):
  Der Rest nach der Vorschau läuft in Teilen zu höchstens etwa `ACTIVE_CHUNK` = 2²⁰ Pixeln: verschränkte
  Streifen zu 4 Zeilen (`pass_mode` 3), die GPU-seitig an die aktive Liste angehängt werden
  (`append_commit`), sobald weniger als die Hälfte aktiv ist. Die Zahl aktiver Pixel je Dispatch bleibt
  begrenzt, die Liste läuft nie leer, das Bild wird gleichmäßig über die ganze Fläche scharf. Neuer Test
  `t_resume::sub_passes_equal_one_shot` (1–19 Teile, Höhen ohne Vielfaches von 4: bitgleich mit einem Stück).
- **Messung** (Ort K5 m1e1135, `fz-engine/tests/perf_4k.rs`, warm, ohne Referenz):

  | | vorher | nachher |
  |---|---:|---:|
  | 4K-Ansicht | 14,7 s, 1.473 Submits, 1.771 ms/MPixel | **3,2 s**, 368 Submits, **386 ms/MPixel** |
  | 1080p-Ansicht | 0,81 s, 389 ms/MPixel | 0,80 s, 384 ms/MPixel |
  | 4K-Export (×1, Kacheln) | 3,9 s, 470 ms/MPixel | 3,9 s, 468 ms/MPixel |
  | längster Submit 4K | 15,5 ms | 13,8 ms |

  Die Ansicht ist pro Pixel jetzt etwas schneller als der Export. Teilgröße 2¹⁹ statt 2²⁰ ändert nichts
  (3,07 s gegen 3,08 s GPU-Zeit).

### 9.3 `wait_mapped` und Fehlerzählung (B2, Hinweis 7.1)

- **Ursache:** Richtet die Oberfläche gleichzeitig die Surface neu ein (`Surface::configure` beim Start und
  bei jeder Größenänderung), wartet wgpu dort selbst auf die GPU und sammelt dabei auch die Map-Rückrufe
  der Engine ein. Bricht wgpu das Einrichten mit `GpuWaitTimeout` ab („Failed to wait for GPU to come idle“,
  weil die Engine gerade einreicht), verwirft wgpu 30 diese Rückrufe – der Puffer ist aber gemappt.
  Weiteres Warten allein hilft dann nicht.
- **Abhilfe** ([`renderer.rs`](../../crates/fz-gpu/src/renderer.rs)): `wait_mapped` pollt bis zur Frist mit
  wachsender Pause (20 µs bis 2 ms) und prüft dabei, ob der Puffer schon gemappt ist
  (`get_mapped_range` gelingt nur dann). Läuft die Frist ohne Ergebnis ab, meldet es den neuen
  vorübergehenden Fehler `GpuError::Busy`; die Engine protokolliert ihn als Info und zählt ihn nur zu ¼
  (`worker::count_gpu_error`). Zeitüberschreitung von `poll(Wait)` und gescheitertes Mappen bleiben
  Geräteverlust.
- **Messung:** In 591 Starts kein „map_async nicht fertig“ und kein GPU-Fehler der Engine mehr. Die
  abgefangene Meldung der Oberfläche („Surface::configure … come idle“) erscheint weiter in 28 der 591 Starts;
  sie ist harmlos (die Oberfläche richtet die Surface im nächsten Frame neu ein).

### 9.4 Nova-Färbung (B7)

`v = (n − n_min) + frac` für konvergierte Pixel in der Referenz [`fz-color`](../../crates/fz-color/src/lib.rs)
und im Färbe-Shader [`color.wgsl`](../../crates/fz-gpu/src/wgsl/color.wgsl) (faerbung.md §2.4). Tests: neuer
Einheitstest `converged_shading_is_relative_to_n_min`, der CPU↔GPU-Test `t_color::colorize_matches_cpu_reference`
prüft zusätzlich ein Nova-artiges Rohbild (nur konvergierte Pixel, n = 80–230) und die echte Nova-Ansicht
(±1 je Kanal). Sichtprüfung: Nova zeigt jetzt Struktur (vorher fast schwarz); ihr Farbton ist der
Verlaufsanfang (alle Pixel laufen zum selben Fixpunkt, Wurzelindex 0), bei „Nachtgold“ also Dunkelblau.
Newton z³ − 1 und Magnet I unverändert gut, die Einzugsgebiete bei Newton etwas heller.

**Nachtrag (Lead, 2026-12-04):** Damit Formeln mit nur einem Attraktor nicht einfarbig bleiben, wandert der Farbton konvergierter Pixel jetzt mit der Schrittzahl: Basis `LUT[offset + k·0,618034 + density·ln(1 + v)/u_max]` (faerbung.md, Änderung 2026-12-04b; CPU-Referenz und Shader gleich, CPU↔GPU-Test ±1 grün). Ergebnis bei „Nachtgold“: Nova goldbraun und blau mit deutlicher Struktur, Newton farbiger, Magnet I unverändert gut. **B7 vollständig erledigt.**

### 9.5 Körnige Bandkanten in der Tiefe (B14)

Diagnosetest `fz-core/tests/grain.rs` (CPU, 1e97, 320×180, mit und ohne BLA):

- BLA gegen ohne BLA: |Δv| im Median 0, 99 % unter 0,38; die Körnigkeit (Abweichung vom Median der
  8 Nachbarn) ist mit und ohne BLA **identisch**. `frac` liegt immer in [0, 1] – kein Sprung über die
  Fluchtgrenze (R = 1000).
- Farbweg in f32 gegen f64: größte Abweichung der Verlaufsposition 2,7·10⁻⁷ (ein LUT-Eintrag = 9,8·10⁻⁴).
  Histogramm: 4096 Klassen mit linearer Interpolation in der Klasse, stetig.
- Ursache ist das Bild selbst: Zwischen waagrechten Nachbarpixeln ändert sich der geglättete Wert im Median
  um 112 Iterationen, bei 10 % um mehr als 1.235, bei 1 % um mehr als 6.029. Die Farbbänder sind dort
  unterabgetastet. Abhilfe für Bilder: Kantenglättung 2×–4× beim Speichern; kein Fehler im Programm.

### 9.6 Oberfläche

- **Entdecken (B15):** Die Leiste ist durchscheinend und lässt sich über den Pfeil neben „Schließen“ einklappen
  (nur die Kopfzeile bleibt). Der Rahmen des Vorschaubilds unter der Maus wird über der Leiste gezeichnet.
  Automatik: `{"do": "discover_collapse", "collapsed": true}`.
- **Über Fractalzoom:** i-Symbol in der Werkzeugleiste und Knopf unten in der Hilfe (Automatik:
  `dialog about`): Name, Version aus Cargo, Kurzbeschreibung, Quellen der Mathematik, „Lizenzhinweise öffnen“
  (`THIRD-PARTY-NOTICES.html` neben der exe, in der Entwicklung im Projektordner; fehlt sie, nennt der
  Dialog den erwarteten Ort).
- **Programmsymbol:** zur Laufzeit gerechnet (Apfelmännchen im Verlauf „Nachtgold“, [`appicon.rs`](../../crates/fz-app/src/appicon.rs)),
  für Fenster und Taskleiste; Fenstertitel „Fractalzoom 0.1.0“.
- Bilder: [`v1-qa/abschluss-nova.jpg`](v1-qa/abschluss-nova.jpg), [`v1-qa/abschluss-entdecken-eingeklappt.jpg`](v1-qa/abschluss-entdecken-eingeklappt.jpg),
  [`v1-qa/abschluss-ueber.jpg`](v1-qa/abschluss-ueber.jpg).

### 9.7 Portable Ausgabe

[`tools/dist.ps1`](../../tools/dist.ps1) baut `fractalzoom.exe` (Release) und legt
`dist\Fractalzoom-<version>\` an: `fractalzoom.exe`, `THIRD-PARTY-NOTICES.html`, `LIESMICH.txt` (Was ist das,
Voraussetzungen, Start, Datenordner, Anleitung, „Lizenz: wird vom Rechteinhaber festgelegt“) und
`Benutzung.md`; dazu `dist\Fractalzoom-<version>-windows-x64.zip`. `dist/` steht in `.gitignore`. Eine
Lizenzdatei für Fractalzoom selbst gibt es bewusst nicht. Ergebnis: `distFractalzoom-0.1.0-windows-x64.zip`, 7,2 MB, Einträge `Fractalzoom-0.1.0/fractalzoom.exe` (19,7 MB), `THIRD-PARTY-NOTICES.html`, `LIESMICH.txt` (UTF-8, Windows-Zeilenenden), `Benutzung.md`; ausgepackt startet und beendet sich die exe ohne Fehler. Die Abhängigkeiten sind unverändert, die Lizenzhinweise mussten nicht neu erzeugt werden.

### 9.8 Regression

| Prüfung | Ergebnis |
|---|---|
| `cargo test --workspace` (`RAYON_NUM_THREADS=8`) | 162 Tests bestanden, 0 fehlgeschlagen (2 min 7 s) |
| `cargo clippy --workspace --all-targets` | ohne Warnung (vorher 14 in `fz-gpu`) |
| `cargo deny check licenses bans sources` | bans ok, licenses ok, sources ok; keine neuen Abhängigkeiten |
| Skripte `engine`, `rundgang`, `erkunden`, `formeln` (Release) | alle durchgelaufen, 0 Fehler, keine Warnung im Protokoll; Bildschirmfotos (1e97, 2e333, Export 1080p 2×, Hilfe, Seepferdchental, Newton) unverändert gut |
| `fractalzoom --bench` | [`v1-bench.md`](v1-bench.md): 1080p 10⁹⁷ 0,52 s, 10¹¹³⁵ 0,80 s, längster Submit 14,8 ms (wie vorher) |

### 9.9 Offen

- Die abgefangene wgpu-Meldung beim Einrichten der Surface (9.3) bleibt; harmlos.
- Nova hat mit „Nachtgold“ einen dunklen Grundton (9.4); hellere Vorlagen oder „Verschiebung“ ändern das.
- M2-Ziel „1080p 10⁹⁷ < 0,3 s“ weiter verfehlt (B16, Entscheidung für Genauigkeit; „Tiefzoom: Schnell“).
- Größte Abweichungen GPU ↔ CPU bei transzendenten Julia-Mengen (7.3) unverändert.
