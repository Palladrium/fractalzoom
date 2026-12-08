# V2-QA: Funktion, Leistung, Robustheit, Bedienbarkeit

- **Stand:** 2026-12-06
- **Prüfer:** Agent „Gesamt-QA V2“ (allein am Code; Vorlage: [v1-qa.md](v1-qa.md))
- **Testrechner:** Windows 10, Ryzen 7 5700G (8 Kerne, 16 Threads), RTX 3060 (Vulkan und DX12), AMD Radeon iGPU (Vulkan, nur Kompatibilität); Release-Build `cargo build --release -p fz-app`
- **Methode:** Automatik-Skripte (`fractalzoom --script … --out … --data-dir …`, seit dieser QA im Hintergrund, siehe Q15) mit künstlichen Maus- und Tastaturereignissen, Bildschirmfotos und Exporten, Protokoll `fractalzoom.log`, `ffprobe` für Videos, `--bench` für die Leistung, Fokus-Überwachung per `GetForegroundWindow`. Alle Bilder wurden angesehen. Die Skripte liegen als `crates/fz-app/scripts/v2-qa-*.json` im Projekt (`v2-qa-robust.json` erwartet die kaputten Testdateien im Ausgabeordner, siehe §4).
- **Bilder:** [`v2-qa/`](v2-qa/) (13 Übersichten als JPEG, 4,6 MB; Liste in §8).

## 1. Zusammenfassung

| Bereich | Ergebnis |
|---|---|
| Funktion | Alle **47 Formeln** (Übersicht, Julia-Modus per `J`, tiefster Ort je Formel – 43 Formeln haben Orte) rechnen und sehen plausibel aus; Menüs, Dialoge, 7 Stile, Persistenz (Einstellungen, Meine Fundorte, `.fzl`, PNG-Metadaten, Neustart), Orte-Filter und „c im Mandelbrot zeigen“, alle Entdecken-Werkzeuge, Export 240p–4K mit 16 Bit und 2×/4×-Glättung, Video (hinein/heraus, Farbanimation, Ringe bei 1080p, PNG-Folge, MF H.264, Hintergrund, minimiert, Abbruch), KFR-Import, Genauigkeitshinweis nur bei Twist und Magnet-Potenz mit gebrochenem b. **Behoben:** Stripe-Färbung im Video (Q1), schwarze Nova-Minibrots (Q5) und schwarzes Lyapunov-Chaos (Q6), veraltete Hilfe (Q14). |
| Leistung | Erste Vorschau 1,5–4,6 ms, Start bis erstes Bild 0,52–0,60 s, UI-Thread im Mittel 0,5–1,1 ms je Frame (max 16 ms), auch während Videos und Exporten. 1080p 10⁹⁷ 0,62 s, 10¹¹³⁵ 0,85 s; längster Submit typisch ≤ 16 ms (Ausreißer 21/32 ms). **Behoben:** Innenerkennung verdoppelte die CPU-Zeit tiefer Ansichten (Q7, 10,7 → 6,1 s). **Offen:** CPU-Perturbation langsamer als in V1 (Q8), Lyapunov/C4-Formeln tief nur auf der CPU und dort langsam (Q10). |
| Robustheit | **Behoben:** Unter DX12 war die GPU seit P8 unbenutzbar (Q22, hoch). Keine Panik, kein Fehlerprotokoll in allen übrigen Läufen. Kaputte und fremde Dateien, Stürme (500 Zoomschritte, 30 Mausräder, 94 Formelwechsel), Auflösungswechsel während 4K-Rechnung, alles gleichzeitig abbrechen, 10⁹ Iterationen, Zoom 2³⁰⁰⁰⁰⁰: bedienbar. 75 Starts im Kurzskript (davon 65 unter GPU-Fremdlast), nach der Behebung von Q4 ohne Absturz; Staging-Puffer-Panik nicht reproduziert, trotzdem gehärtet (Q3). Speicherpuffer-Grenze jetzt durch Tests gesichert (Q2). |
| Bedienbarkeit | Texte deutsch und verständlich, leere Zustände erklärt, Fehlermeldungen freundlich. **Behoben:** Werkzeugleiste und Vorschlagsleiste bei 760 px (Q11, Q12), Zielwahl blieb nach Pos1 offen (Q13), Automatik stahl den Fokus (Q15, Wunsch des Nutzers). |

## 2. Befunde

Schwere: **hoch** = Absturz/Datenverlust/falsches Ergebnis, **mittel** = Funktion fehlt oder deutlich gestört, **niedrig** = Schönheitsfehler/Komfort.

| ID | Bereich | Befund | Schwere | Behebung / Stand | Beleg |
|---|---|---|---|---|---|
| Q1 | Video | Stripe-Färbung („Seidenstreifen“) fehlte im Video: Schlüsselbilder kamen ohne Zusatzkanal, Videobilder sahen anders aus als die Ansicht. | mittel | **Behoben.** `ImageResult::aux`; Aufträge sammeln den Zusatzkanal (`jobs.rs`, `blit_aux`); `fz-video` hält ihn je Schlüsselbild, füllt ihn in den Zwischenringen aus denselben tieferen Bildern (`ring::fill_level_aux`, innen gewordene Pixel 0) und färbt mit ihm auf CPU (`colorize_aux`, `colorize_crop`) und GPU (`VideoColorizer::upload_raw_aux`). | Tests `stripe_channel_reaches_the_video_frames`, `fill_scales_distance_and_respects_iterations` (Zusatzkanal), `gpu_video_colors_match_cpu` (Stripe ±2); Videos 480p/720p/1080p mit Ringen, [`stripe-video.jpg`](v2-qa/stripe-video.jpg) |
| Q2 | GPU | Färbe-Shader und Stripe-Iterationslayout haben genau **8** Speicherpuffer, die Grenze von `wgpu::Limits::default()`; ein neunter Puffer ließ die Engine während der Videoarbeit auf die CPU zurückfallen. Nichts verhinderte eine Wiederholung (GPU-Tests übersprangen ohne GPU). | mittel | **Gesichert.** Layouts als Funktionen (`iter_layout_entries`, `color_layout_entries`, …); zwei Tests ohne GPU prüfen alle Layouts und **alle** erzeugten Kernel-Quelltexte (Speicherpuffer, Uniforms, Speichertexturen, Bindungen) gegen die Standardgrenzen. Das Gerät fordert weiterhin nur größere Puffer an, nicht mehr Bindungen: NVIDIA, AMD und DX12 bauen dieselben Pipelines. | `fz-gpu` `limits::layouts_fit_default_limits`, `limits::shaders_fit_default_limits` |
| Q3 | Start | Seltene Panik in egui-wgpu „Failed to create staging buffer“ beim Start (einmal bei P5-1 unter fremder GPU-Last). | mittel (selten) | **Nicht reproduziert** in 75 Starts (65 unter Last: 25 neben `cargo test --test gpu`, 40 neben einer zweiten Instanz mit 4K×2-Exporten bei 10⁹⁷; dazu 10 ohne Last). **Gehärtet:** Tritt die Panik in den ersten 30 s eines normalen Starts auf, startet Fractalzoom **einmal** neu (gleiche Argumente, `FZ_NEUSTART` verhindert Schleifen, nie in der Automatik); sonst wie bisher Fehlerfenster. Die Panik selbst sitzt in der Bibliothek und lässt sich dort nicht abfangen. | `logging.rs` (`restart_once`), Test `only_the_staging_buffer_panic_counts_as_transient` |
| Q4 | Beenden | Unter GPU-Fremdlast 1 Absturz in 25 Läufen **2 ms nach** „GPU freigegeben“ (0xC0000005 in entladenem Modul): Mit der Vulkan-Instanz entlädt der Loader die Treiber-DLL, deren Rückrufe beim Thread-/Prozessende noch ausstehen (Nachfolger von V1-B10). | mittel | **Behoben:** Warteschlange und Gerät werden wie bisher geordnet freigegeben, Adapter und Instanz bleiben bis zum Prozessende bestehen. Danach 0 Abstürze in 40 Läufen unter Last und in allen folgenden Skriptläufen. | `gpu_life.rs`; Protokolle `qa2-neustart-last*` |
| Q5 | Färbung | Nova-Minibrot in 10³⁰ (n ≈ 6·10⁴ … 2·10⁵) fast schwarz: Konvergenz-Schattierung `exp(−0,05·v)` mit `v = n − n_min` läuft bei so großen Unterschieden ins Schwarz. | mittel | **Behoben:** `v` wird mit `min(1, 32/n_min)` gestaucht, wenn alle Pixel viele Schritte brauchen; für `n_min ≤ 32` (Übersichten, fast alle Orte) bitgleich wie bisher. CPU = GPU. | `faerbung.md` §2; Tests `deep_nova_and_lyapunov_chaos_are_not_black`, `t_color::colorize_matches_cpu_reference`; [`farbe-vorher.jpg`](v2-qa/farbe-vorher.jpg) / [`farbe-nachher.jpg`](v2-qa/farbe-nachher.jpg) |
| Q6 | Färbung | Lyapunov-Chaos (λ ≥ 0) in der Innenfarbe (schwarz): tiefe Lyapunov-Orte waren im Chaos ganz schwarz, flache zu großen Teilen. | mittel | **Behoben:** Neuer Schalter **„Chaos färben“** (Reiter Farben, nur bei Lyapunov; `Coloring::lyapunov_chaos`, Standard an, ältere Dateien ebenfalls an): Chaos bekommt den gedämpften Verlauf der Gegenseite nach √λ (blau-gold wie die klassischen Bilder). Ehrlich: Tiefes Chaos ist mathematisch gleichförmig (λ überall gleich), es wird jetzt einfarbig bernstein statt schwarz – Struktur zeigen nur die stabilen Linien. | wie Q5; Qualle, Schwalbe, Zirkonstadt, Chaos 10²⁰ |
| Q7 | Leistung | Innenerkennung „Automatisch“ schaltete in tiefen Ansichten fast immer ein (Referenz nicht entkommen, `max_iter ≥ 50.000`, kleiner Kern im Bild). Auf der GPU kostet das ≈ 8–10 %, auf der **CPU 70 %**: Leistungstest m1e97 (CPU, 4 Threads) 10,7 s statt 6,1 s. | mittel | **Behoben:** Auf der CPU nur noch bei starken Zeichen: Kern ≥ ¼ der halben Bilddiagonale, vorige Ansicht ≥ 2 % Innenpixel, oder nicht entkommene Referenz bei < 50.000 Iterationen (Gesamtansicht bleibt schnell: 0,21 s). GPU unverändert. Neu: `FZ_BENCH_INNEN=aus|ein` für Vergleichsmessungen. | `worker.rs` `interior_for`; §3 |
| Q8 | Leistung | CPU-Perturbation langsamer als im Build vom 5.12. (am selben Tag gemessen): Mandelbrot 10¹² (f64 ohne Sprünge) 2,7 → 4,1 s (+50 %), 10⁹⁷ 5,0 → 6,1 s (+22 %), 2·10³³³ 12,6 → 14,4 s (+14 %); Newton, Lyapunov, Burning Ship 10²⁰ unverändert. | niedrig (CPU ist Rückfallweg) | **Offen, Vorschlag:** CPU-Pixelschleife profilieren (Umrechnung des Referenzorbits aus `OrbitZ` je Iteration, Zweige für Zusatzkanal/Innenerkennung), f64-Kopie des Orbits für die CPU, danach CPU-SIMD (K9). | Leistungstest §3 |
| Q9 | Leistung | GPU-Deep-Ansichten 3–16 % langsamer als im Build vom 5.12. (1080p 10⁹⁷ 0,55 → 0,62 s; 720p 10¹¹³⁵ warm 0,38 → 0,44 s); davon ≈ 8–10 % Innenerkennung (mit `aus`: 1080p 0,58 s). | niedrig | Dokumentiert. Ziel M2 „1080p 10⁹⁷ < 0,3 s“ war schon in V1 bewusst verfehlt (ADR 004, Genauigkeit). | §3 |
| Q10 | Leistung | Tiefzoom von Lyapunov und den C4-Formeln (Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, gedrehte Betragsformeln) gibt es nur auf der CPU: Lyapunov 720p 10²⁰ 30 s, 10⁶⁰ 107 s, 10¹⁰⁰ > 150 s; Magnet-Potenz (b = 4) 720p 10¹⁸ 55 s, Ort „10³⁰⁰“ 44 s; Newton-Hybrid 10³⁰ 9,5 s. | mittel | **Offen** (Entscheidung, siehe [v2-stand.md](../v2-stand.md) §6): GPU-Deep-Kernel mit Phasen-Spuren. Bis dahin: Statuszeile zeigt „CPU“, Rechnung bleibt abbrechbar und bedienbar. | Protokolle `qa2-farbe`, `qa2-b` |
| Q11 | Oberfläche | Fenster 760 px breit: „Bild speichern“ und „Video“ lagen über den Knöpfen Vielfalt, Autopilot, Minibrot und Merken. | niedrig | **Behoben:** Unter 900 px stehen Vielfalt, Autopilot und „Über“ nur im Menü. | [`schmal-760-vorher.jpg`](v2-qa/schmal-760-vorher.jpg), [`schmal-760-nachher.jpg`](v2-qa/schmal-760-nachher.jpg) |
| Q12 | Oberfläche | Vorschlagsleiste („Vorschläge in der Nähe“) bei 760 px breiter als das Bild: ragte über die Seitenleiste und rechts aus dem Fenster. | niedrig | **Behoben:** Leiste höchstens bildbreit, Karten schmaler (ab 48 px), in schmalen Bildern kurzer Titel und Symbolknöpfe mit Tooltip. | wie Q11 |
| Q13 | Entdecken | Die Zielwahl („Ziel wählen – Minibrot der Periode …“) blieb nach Pos1, Formelwechsel oder einem neuen Ort offen und bezog sich auf die alte Stelle. | niedrig | **Behoben:** Jeder Sprung schließt sie (`jump_to`); das Anfliegen eines Ziels schloss sie schon vorher. | [`robust.jpg`](v2-qa/robust.jpg) (vorher), `qa2-ui2/s3` (nachher) |
| Q14 | Hilfe | Hilfe (F1): Vielfalt-Galerie, Autopilot, Symmetrie aufbauen und Stile fehlten im Teil „Was es sonst noch gibt“ (nur als Kürzel); der Tipp zur Genauigkeitsgrenze galt noch für V1. | niedrig | **Behoben:** vier Einträge ergänzt; Tipp nennt jetzt nur Twist-Mandelbrot und Magnet-Potenz mit gebrochener Potenz b. | [`hintergrund-skript.jpg`](v2-qa/hintergrund-skript.jpg) |
| Q15 | Automatik | Skriptläufe öffneten ihr Fenster im Vordergrund und störten den Nutzer am selben Rechner (Wunsch des Nutzers). Bildschirmfotos fielen gelegentlich aus. | mittel | **Behoben:** Fenster ohne Aktivierung (`with_active(false)`), in den ersten Frames hinter alle Fenster (`SetWindowPos(HWND_BOTTOM, SWP_NOACTIVATE)`), `minimize` ohne Aktivierung (`SW_SHOWMINNOACTIVE`/`SW_SHOWNOACTIVATE`); Bildschirmfotos aus dem eigenen Frame (eframe malt dafür auch verdeckte Fenster), verlorene Anforderungen nach 1,5 s neu (Frist 15 s). Normaler Start unverändert. Geprüft: 171 Aktionen mit 42 Fotos, Firefox im Vordergrund – 246 Abtastungen, **0 Fokuswechsel**, 0 Fehler; ebenso Minimieren/Wiederherstellen. | `win.rs`, `main.rs`, `ui_main.rs`; [benutzung.md](../benutzung.md) §11 |
| Q16 | Doku | `benutzung.md`: `%APPDATA%Fractalzoom` (Backslash fehlte); README-Struktur ohne `fz-video`, Status V1; Dokumentenindex ohne V2-Dokumente. | niedrig | **Behoben** (README, `docs/README.md`, `benutzung.md`, `roadmap-v2.md`, neu `v2-stand.md`). | – |
| Q17 | Julia | `J` in einer Formel, deren Standardansicht schon eine Julia-Menge ist (Phoenix), verlässt den Julia-Modus und zeigt c in der Parameterebene bei Zoom 8 – das Bild ist dort fast schwarz. | niedrig | **Behoben (2026-12-08):** Ist die Standardansicht der Formel eine Julia-Menge, führt `J` in die Übersicht der Parameterebene und markiert c mit dem Ring (wie „c im Mandelbrot zeigen“); andere Formeln unverändert (`App::leave_julia`). | [`formeln-17-32.jpg`](v2-qa/formeln-17-32.jpg) (fj-26) |
| Q18 | Julia | Exponential-Julia per `J` (c = 0,3) zu 85 % schwarz (großes Fatou-Becken), Lambda-Julia (2,9 + 0,2i) klein in der Mitte. | niedrig | Offen (V1-Entscheidung B6 wegen GPU = CPU; mit der GPU-Mathebibliothek aus P4-C2 neu bewerten). | wie Q17 (fj-27, fj-29) |
| Q19 | Oberfläche | Die Meldung „Der Ring markiert c = …“ bleibt nach einem Formelwechsel stehen; bei vielen Aktionen stapeln sich bis zu vier Meldungen rechts oben. | niedrig | **Behoben (2026-12-08):** Die Ring-Meldung trägt eine Kennung und verschwindet beim Formelwechsel (`Toasts::push_tagged`/`dismiss`); höchstens drei Meldungen gleichzeitig, Fehler und Warnungen bleiben am längsten. Tests `tagged_toast_is_replaced_and_dismissed`, `at_most_three_toasts_and_errors_stay_longest`. | [`orte-entdecken.jpg`](v2-qa/orte-entdecken.jpg) (c05) |
| Q20 | Entdecken | Nach Pos1 nennt der Live-Hinweis noch „Minibrot der Periode 998 hier im Bild“: Die Gesamtansicht nutzt die Kern-Referenz der vorigen Stelle weiter (inhaltlich richtig, aber wenig hilfreich). | niedrig | **Behoben (2026-12-08):** kein Live-Hinweis in flachen Ansichten (Zoom unter 2¹⁰, `discover::hint_for`); Test `live_hint_only_for_deep_minibrots` erweitert. | `qa2-ui2/s3` |
| Q21 | GPU | Längster Submit im Leistungstest typisch 14–16 ms, in 2 von 7 Läufen einmalig 21 ms (m2e335z) bzw. 32 ms (m1e1135 mit Strom). | niedrig | Beobachtet; weit unter der Grenze von 500 ms (kein TDR-Risiko). | §3 |
| Q22 | DX12 | **Unter DX12 war die GPU unbenutzbar:** FXC übersetzte den Färbe-Shader nicht (`rule_cover`: „Not all control paths return a value“ – `switch` mit `return` in jedem Fall, eingeführt mit den Iterationsregeln in P8). Der Renderer startete nicht, die ganze App rechnete unbemerkt auf der CPU (Plattform-Skript 106 s statt 28 s). | **hoch** (nur DX12: Rückfall-Backend bzw. `FZ_BACKEND=dx12`) | **Behoben:** ein Rückgabewert am Ende statt `return` je Fall (gleiches Ergebnis). DX12 jetzt: Kern bereit nach 1,4 s, alle Ansichten außer den CPU-Wegen auf der GPU, Färbung GPU = CPU (`t_color` unter DX12 bestanden). **Neuer Wächter:** `t_compile::dx12_builds_color_pipelines_and_kernel_families` baut auf dem DX12-Adapter (falls vorhanden) Renderer, Färbe- und Hilfspipelines und je einen Kernel jeder Familie. | Protokolle `qa2-pf-dx12`, `qa2-pf-dx12b` |
| Q23 | DX12 | Der transzendente Deep-Kernel (K7: Sinus, cosh, Exponential, Potenzturm, Glynn, Newton sin, Collatz) löst in FXC einen **internen Compilerfehler** aus („Abs/Negate modifier not allowed for operand #4“: FXC faltet `abs`/`−x` in den Ganzzahlbefehl, der in `exp_of` das Exponentenfeld liest). Unter DX12 rechnen diese Formeln in der Tiefe auf der CPU (Ort „Tiefe Federfächer“ 69 s statt wenige s); alle anderen Familien übersetzen. | mittel (nur DX12) | **Offen, Vorschlag:** in `exp_of`/`cd_norm` den Wert vor dem Bitzugriff durch eine Gleitkomma-Operation führen, die Modifikatoren aufnimmt (z. B. `x * ONE`), dann alle GPU-Tests unter Vulkan und DX12 wiederholen. Gefunden mit `fxc.exe` aus dem Windows SDK und Halbierung der `abs`-Aufrufe im erzeugten HLSL (`cd_norm`). Die Ansicht bleibt bedienbar, andere Formeln bleiben auf der GPU. | Test (Q22) listet ihn als bekannt |

Kein Befund, nur zur Einordnung: Die erste Ansicht eines neuen Deep-Kernels rechnet auf der CPU, solange der Kernel übersetzt wird (z. B. „Flockenwolken“, Perpendicular Celtic, 0,3 s); danach GPU. Fest auf der CPU (dokumentiert): Lyapunov tief, C4-Formeln tief, Barnsley I/II tief, Sierpiński exakt, gedrehte Betragsformeln. Sonst rechnete in allen Läufen jede Ansicht auf der GPU (keine Rückfälle, keine Warnung im Protokoll).

## 3. Leistung

`fractalzoom --bench` (1280 × 720, RTX 3060, „kalt“ ohne gespeicherte Referenz), 7 Läufe am 2026-12-06; zum fairen Vergleich der Build vom 2026-12-05 (V1 + P1, `dist/`) am selben Tag gemessen. Die V1-Werte vom 2026-12-04 ([v1-bench.md](v1-bench.md)) liegen bei der CPU deutlich günstiger, der Rechner war damals schneller (Build 5.12. heute: CPU 10¹² 2,7 s statt 2,1 s).

| Szene | Build 5.12. (heute) | V2 vor Q7 | **V2 nach Q7** | Bemerkung |
|---|---:|---:|---:|---|
| Erste Vorschau Gesamtansicht (warm) | 1,4 ms | 1,5 ms | 1,6 ms | Ziel < 50 ms |
| Erste Vorschau Newton / Lyapunov (warm) | 1,7 / 2,4 ms | 5,0 / 2,1 ms | 4,6 / 2,1 ms | |
| GPU 720p 10⁹⁷ kalt / warm | 293 / 254 ms | 340 / 289 ms | 340 / 289 ms | Innenerkennung aus: 306 / 264 ms |
| GPU 720p 2·10³³³ kalt / warm | 375 / 281 ms | 426 / 294 ms | 426 / 294 ms | |
| GPU 720p 10¹¹³⁵ kalt / warm | 2.119 / 376 ms | 2.103 / 436 ms | 2.034–2.103 / 436–448 ms | kalt mit Strom parallel zur Referenz |
| **GPU 1080p 10⁹⁷** (Pixel) | 550 ms | 624 ms | 622 ms | Innenerkennung aus: 577 ms |
| **GPU 1080p 10¹¹³⁵** (Pixel) | 827 ms | 849 ms | 851 ms | Ziel < 1.000 ms |
| GPU Burning Ship 2,9·10⁷⁶ / „Vulkan“ 6·10¹⁹⁷ | – | 1.051 / 120 ms | 1.047 / 121 ms | Betrags-BLA (V1: 18–32 s ohne BLA) |
| GPU im Minibrot 4·10³³⁴ (2·10⁷ It.) | – | 205 ms | 196 ms | Innenerkennung |
| Minibrot-Suche „Staubinsel“ / „Orions Gürtel“ | – | 8,6 / 12,3 s | 8,7 / 12,5 s | P5-1 |
| CPU (4 Threads) Gesamtansicht | 230 ms | 214–223 ms | 205 ms | |
| CPU 10¹² (f64) | 2.712 ms | 4.217 ms | 4.099 ms | Q8 |
| **CPU 10⁹⁷ (f64 + Sprünge)** | 5.019 ms | ≈ 10,7 s | **6.100 ms** | Q7 |
| CPU 2·10³³³ (floatexp + Sprünge) | ≈ 12,6 s | ≈ 18,5 s | ≈ 14,4 s | hochgerechnet |
| CPU Burning Ship 10²⁰ / Newton / Lyapunov | 500 / 116 / 1.938 ms | 546 / 127 / 1.962 ms | 448 / 118 / 1.882 ms | |
| Längster GPU-Submit | 14,5 ms | 16,2–21,3 ms | 14,8–32,1 ms | Q21 |

Weitere Messungen:

| Messung | Ergebnis |
|---|---|
| Start bis erstes fertiges Bild | 0,52–0,60 s (10 Starts), Start–Ende eines Kurzskripts 0,9–1,0 s |
| UI-Thread je Frame | Mittel 0,5–1,1 ms, max 3,5–16 ms; während Exporten bis 4K×2 und Videos (auch drei gleichzeitig) max 16 ms, keine Abstände > 50 ms (außer minimiert) |
| Umfärben | Stilwechsel im nächsten Bild sichtbar (Skript wartet nur die Ansicht ab, 0,1–0,4 s inkl. Neurechnung bei Streifen) |
| Export Seepferdchental 10¹² | 240p 0,1 s, 720p 0,2 s, 1080p 0,2 s, 4K 1,0 s, 720p 2× 16 Bit 0,3 s, 1080p 4× 3,3 s, 4K 2× 16 Bit 3,6 s |
| Video 720p 4 s ab 10⁶ | 5,5 s (hinein), 5,7 s (heraus); 1080p 2 s mit Ringen 5,5 s; 480p mit Farbanimation 2,3 s |
| Video im Hintergrund, Fenster 4 s minimiert | fertig nach 6,9 s, Ansicht dabei bedienbar (zoomen, Formelwechsel) |
| Abbruch | Video und 4K×4-Export nach 0,8–2,5 s abgebrochen, keine halben Dateien |

## 4. Robustheit

| Test | Ergebnis |
|---|---|
| Kaputte/fremde Dateien: abgeschnittenes `.fzl`, Zufalls-PNG, fremdes PNG, Unsinns-`.kfr`, leeres JSON, `zoom_log2 = 1e300` mit `max_iter = 10³⁰`, falsche Typen, fehlende Datei, NaN/Inf, Glynn mit `julia` | Freundliche deutsche Meldung, Ansicht bleibt; Glynn mit `julia` öffnet als Glynn-Julia (gültig) |
| Einfügen: KFR Mandelbrot, KFR Burning Ship, unbekannter `FractalType` 57, Text ohne Ort | übernommen (BS gespiegelt), 57 als Mandelbrot mit Hinweis, „Die Zwischenablage enthält keinen Ort“ |
| Zoomsturm 500 Schritte, 30 Mausräder, 10 Ziehgesten | fertig nach 0,27 s, UI max 13,5 ms |
| 47 Formelwechsel ohne Warten, dann 47 Wechsel mit `J` | fertig nach 0,18 s, UI max 6,7 ms |
| Auflösung 4K → 240p → 1440p → 480p → 4K während 10⁹⁷ rechnet | 4K fertig nach 2,6 s |
| Minibrot-Suche, 4K×4-Export und 1080p-Video gleichzeitig, dann alles abbrechen | „Aufträge: keine“ nach 1,3 s; Zielwahl blieb offen → Q13 |
| 10⁹ Iterationen, 1 Iteration, Zoom 2³⁰⁰⁰⁰⁰ | bedienbar (max 13,5 ms je Frame), Hinweis „Sehr tiefer Zoom (über 10^5000)“, Pos1 sofort |
| 10 Neustarts hintereinander (gleicher Datenordner) | 10/10 ohne Fehler, GPU jedes Mal freigegeben |
| 25 + 40 Neustarts unter GPU-Fremdlast | vorher 1 Absturz nach dem Freigeben in 25 Läufen (Q4), nach der Behebung 0 in 40; keine Staging-Panik (Q3) |
| GPU-Tests unter Fremdlast | `cargo test --test gpu`: 31 bestanden (265 s) neben 25 Programmstarts |
| DX12, AMD-iGPU, nur CPU | siehe §5 (DX12: Q22 behoben, Q23 offen) |
| Geräteverlust | nicht ausgelöst (Vorgabe: kein TDR); Rückfallweg unverändert seit V1 (Tests der Engine) |
| Panics / Fehler im Protokoll | keine in allen Läufen (nur INFO-Zeilen) |

## 5. Plattformen

Skript `v2-qa-plattform.json` (8 Formeln inkl. der neuen, tiefe Orte Burning Ship 10¹⁰³, Fibonacci-Mandelbrot 10³⁰⁰, Pol-Mandelbrot 10¹⁰⁰, Seidenstreifen, 720p 2×, 240p-Video):

| Plattform | Ergebnis | Laufzeit |
|---|---|---:|
| RTX 3060, Vulkan | 0 Fehler, keine Warnung; CPU nur bei Newton-Hybrid tief (dokumentiert) | 28 s |
| RTX 3060, DX12 (`FZ_BACKEND=dx12`) | **vorher:** GPU unbenutzbar (Q22), alles auf der CPU. **Nachher:** Kern nach 1,4 s bereit; die ersten Ansichten rechnen auf der CPU, solange FXC übersetzt (0,5–2,7 s je Kernel); K7 tief auf der CPU (Q23) | 106 s → 36 s |
| AMD Radeon iGPU, Vulkan (`FZ_ADAPTER=amd`) | 0 Fehler, keine Warnung, Kern nach 0,14 s; Video und Export auf der iGPU | 60 s |
| Nur CPU (`"compute": "Cpu"`) | 0 Fehler, alle 14 Ansichten auf 16 Threads | 113 s |

GPU-Tests (`cargo test -p fz-gpu --test gpu`) unter DX12: `t_color` (Färbung GPU = CPU) und Selbsttest bestanden; AMD-iGPU wie in P5/C3 (Kompatibilität) nicht erneut vollständig.

## 6. Bedienbarkeit und Texte

- **Erster Start:** Willkommenshinweis mit Maus-, Tasten- und Entdecken-Erklärung; Seitenleiste mit Formelgalerie. Gut verständlich.
- **Texte:** durchgehend Deutsch, Fachwörter erklärt (Tooltips an allen Reglern, „Periode“, „Julia-Menge“). Fehlermeldungen nennen Datei und Grund ohne technische Codes.
- **Leere Zustände:** Formeln ohne Orte (Herz-Mandelbrot, Collatz, Barnsley I/III): „Für dieses Fraktal gibt es noch keine Sehenswürdigkeiten“ mit Hinweis auf „Alle Fraktale“; „Meine Fundorte (0)“ erklärt „Diesen Ort merken“.
- **Hilfe (F1):** Kürzel aus derselben Tabelle wie das Menü (vollständig, Test `shortcut_list_is_complete_and_unique`); Abschnitt „Was es sonst noch gibt“ jetzt mit allen V2-Werkzeugen (Q14).
- **Größen:** 1280 × 720, 1600 × 900, 1920 × 1080 ohne Überlappung; 760 × 480 nach Q11/Q12 ohne Überlappung (Dialoge mit eigener Bildlaufleiste); 150 % Skalierung: alle Reiter, Dialoge, Menü und Zielwahl lesbar ([`groessen-150.jpg`](v2-qa/groessen-150.jpg)).
- **Helles Design:** Reiter Orte und Farben lesbar.
- **Kleinigkeiten offen:** Q17–Q20.

## 7. Qualität

| Prüfung | Ergebnis |
|---|---|
| `cargo test --workspace --release` | **367 bestanden, 0 fehlgeschlagen**, 78 ignoriert (lange Messungen); vorher 361. Neu: `limits::layouts_fit_default_limits`, `limits::shaders_fit_default_limits` (Q2), `stripe_channel_reaches_the_video_frames` (Q1), `deep_nova_and_lyapunov_chaos_are_not_black` (Q5/Q6), `only_the_staging_buffer_panic_counts_as_transient` (Q3), `t_compile::dx12_builds_color_pipelines_and_kernel_families` (Q22/Q23); erweitert: Zusatzkanal im Ring-Test, Stripe in `gpu_video_colors_match_cpu`. Längste Testdatei: GPU-Tests 190 s gesamt (Einzeltests < 2 min) |
| `cargo clippy --workspace --all-targets` | 0 Warnungen |
| `cargo deny check licenses bans sources` | ok (keine neue Abhängigkeit; `THIRD-PARTY-NOTICES.html` unverändert gültig) |
| `cargo build --release --workspace` | ok |
| `powershell -File tools/dist.ps1 -NoBuild` | `dist/Fractalzoom-0.1.0-windows-x64.zip` (9,2 MB), Startprobe der ausgepackten exe ok (`-NoBuild`, weil das Skript sonst bei jeder laufenden fractalzoom.exe abbricht – auch einer fremden Testinstallation) |
| Aufräumen | Agenten-Build-Ordner unter `target/` außer `debug`/`release` gelöscht (u. a. `ent2`, `gpu-acc`, `video`, rund 11 GB) |

## 8. Bilder

| Datei | Inhalt |
|---|---|
| [`formeln-1-16.jpg`](v2-qa/formeln-1-16.jpg), [`formeln-17-32.jpg`](v2-qa/formeln-17-32.jpg), [`formeln-33-47.jpg`](v2-qa/formeln-33-47.jpg) | alle 47 Formeln: Übersicht (`f-`), nach `J` (`fj-`), tiefster Ort (`fd-`, Mandelbrot: tiefster Ort bis 10⁴⁰⁰) |
| [`farbe-vorher.jpg`](v2-qa/farbe-vorher.jpg), [`farbe-nachher.jpg`](v2-qa/farbe-nachher.jpg) | Lyapunov-Orte und Nova-Minibrot 10³⁰ vor und nach Q5/Q6 |
| [`stripe-video.jpg`](v2-qa/stripe-video.jpg) | Seidenstreifen: Ansicht und Videobilder (480p, 1080p mit Ringen) |
| [`schmal-760-vorher.jpg`](v2-qa/schmal-760-vorher.jpg), [`schmal-760-nachher.jpg`](v2-qa/schmal-760-nachher.jpg) | Q11–Q13 |
| [`orte-entdecken.jpg`](v2-qa/orte-entdecken.jpg), [`entdecken-kfr-grenze.jpg`](v2-qa/entdecken-kfr-grenze.jpg) | Orte-Filter, leere Zustände, c zeigen, alle Entdecken-Werkzeuge, KFR, Genauigkeitshinweis |
| [`robust.jpg`](v2-qa/robust.jpg) | kaputte Dateien, Stürme, 4K tief, Abbruch, extreme Werte |
| [`groessen-150.jpg`](v2-qa/groessen-150.jpg) | 1920 und 760 px, 150 % |
| [`hintergrund-skript.jpg`](v2-qa/hintergrund-skript.jpg) | Fotos eines Skriptlaufs im Hintergrund (Menü, Hilfe, Dialoge, Stile, hell) |
