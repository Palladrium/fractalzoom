# Fractalzoom V2: Stand der Umsetzung

- **Stand:** 2026-12-06 (nach der Gesamt-QA [messungen/v2-qa.md](messungen/v2-qa.md))
- **Auftrag:** Wünsche N1–N19 des Nutzers vom 2026-12-04 nach dem Ausprobieren von V1, aufgeteilt in die Pakete P1–P9 und das Video-Paket ([roadmap-v2.md](roadmap-v2.md)); autonom, ohne Rückfragen, getestet auf Funktion, Leistung, Bedienbarkeit, Robustheit und Nutzerfreundlichkeit.
- **Ergebnis:** Programm `fractalzoom.exe` (Grundlage: [v1-stand.md](v1-stand.md)).
- **Veröffentlichung (Nachtrag 2026-12-08):** erste öffentliche Version **2.0.0** auf GitHub. Entschieden: Lizenz **MIT OR Apache-2.0**, Stripe-Färbung bleibt (Patenthinweis im README), ohne Support, Forks und Pull Requests willkommen, Oberfläche Deutsch und Englisch. Ausgabe mit `powershell -ExecutionPolicy Bypass -File tools/dist.ps1`: einzelne `Fractalzoom-2.0.0.exe` (statische C-Laufzeit, Lizenzhinweise eingebettet, ohne Pfade des Build-Rechners) und `Fractalzoom-2.0.0-windows-x64.zip`. Behoben vor der Veröffentlichung: v2-qa Q17, Q19, Q20 (Q18 offen). Nicht veröffentlicht sind die frühe Vorgänger-Analyse, die Recherche-Rohnotizen und der Katalog-Bericht (Clean Room, siehe [README.md](README.md)).

## 1. Was das Programm kann

| Bereich | Umfang |
|---|---|
| Fraktale | **47 Formeln** in 5 Gruppen, Auswahl über Vorschaubilder: die 41 aus V1 und sechs neue aus dem Formel-Labor (Fibonacci-Mandelbrot, Fibonacci-Celtic, Pol-Mandelbrot „Augen“, Magnet-Potenz, Newton-Hybrid, Twist-Mandelbrot); Regler „Drehwinkel φ“ an Burning Ship & Verwandten und den Tricorn-Formeln. Julia-Modus für alle geeigneten Formeln (auch per Alt + Klick). |
| Tiefe | **45 Formeln tief zoombar** bis zur weichen Grenze 2²⁰ ≈ 10³¹⁵⁶⁵² (Hinweis mit Zeitschätzung ab ≈ 10⁵⁰⁰⁰), **auch im Julia-Modus**: Mandelbrot-Familie, Betragsformeln und Tricorn mit BLA; Kehrwert-Mandelbrot, Lambda, Newton ×6, Halley, Nova, Magnet I/II, Sinus, cosh, Exponential, Potenzturm, Glynn, Collatz, Phoenix, Manowar, Spider, Barnsley I–III, Sierpiński (exakt), Lyapunov und die neuen Formeln über Referenzsätze mit Hilfswerten ([ADR 005](entscheidungen/005-referenzsaetze-hilfswerte-detektor.md)). Nur flach: Twist-Mandelbrot und Magnet-Potenz mit gebrochener Potenz b (Hinweis „Grenze der Rechengenauigkeit“). Innenerkennung (Automatisch/Ein/Aus), Referenzorbit mit beliebig vielen Threads, GPU rechnet schon während des Referenzorbits. |
| Erkunden | Mausrad, Ziehen, Doppelklick, Rahmen, Drehen; Verlauf; automatische Iterationen; **Auflösung 240p bis 4K**; **Menü mit allen Funktionen** und Tastenkürzeln; dicke Fortschrittsbalken mit Prozent. |
| Entdecken | Vorschläge in der Nähe; **Minibrot-Knopf mit Zielwahl** (Julia-Form · Form verdoppeln · Minibrot; Kernsuche per Perturbation, ohne Zeitgrenze, mit Restzeit, abbrechbar); **Was ist hier?** (Minibrots, Spiralzentren); **Form verdoppeln** mit Sofort-Vorschau; **Spirale** und Spiralflug; **Interessant-Karte**; **Live-Hinweis**; **Vielfalt-Galerie** (MAP-Elites); **Autopilot**; **Symmetrie aufbauen**; Expertenmodus mit Fachangaben. |
| Orte | **221 Orte** (davon 141 geprüfte Community-Orte mit Quelle bis 10²⁵⁶⁵, klassische Julia-Mengen, eigene Funde für Formeln ohne Community-Orte; 43 von 47 Formeln haben Orte); Standard nur die Orte des aktuellen Fraktals, Schalter „Alle Fraktale“; Koordinaten und Zoom an jeder Karte; „c im Mandelbrot zeigen“ bei Julia-Orten; **Meine Fundorte** mit Farben und Einstellungen; KFR-Import. |
| Farben | Verlaufseditor mit Sprüngen, 25 Vorlagen, **7 Stile** (Kupfer-Relief, Saphir, Neon-Filament, Konturbänder, Höhenlinien, Schwarze Ringe, Seidenstreifen); Relief mit Glanz und Metall, Leuchtfäden, Bänder/Härte/Trennlinien, **Iterationsregeln** und exakter Iterationsmodus mit Pipette, Belichtung/Kontrast/Sättigung/Gamma, Farbglättung, **Stripe-Färbung**, Newton-Schattierung, „Chaos färben“ bei Lyapunov; alles ohne Neuberechnung (außer Streifen), CPU = GPU. |
| Bilder | PNG 240p–4K (und eigene Größe in der Automatik), 1–4× Kantenglättung in linearem Licht, 8 oder 16 Bit; Ort und Färbung in der Datei. |
| Videos | Zoomflug **hinein oder heraus**, **Farbanimation** mitgerendert (GPU), **ruhiges Leuchten** (Färbung je Videobild im Maßstab), **Ring-Schlüsselbilder** ab 1080p, Stripe im Video; MP4 (H.264 über Media Foundation), PNG-Folge oder eigenes ffmpeg; 240p–4K, 30/60 Bilder/s; **läuft im Hintergrund** weiter (auch minimiert) mit **Aufgaben-Kasten**. |
| Oberfläche | Deutsch und Englisch (folgt der Windows-Anzeigesprache, umschaltbar in den Einstellungen, ohne Neustart; [glossar-ui.md](glossar-ui.md)), dunkel/hell, 90–175 % Skalierung, Hilfe (F1) aus derselben Tabelle wie das Menü, Willkommenshinweis, Fehlerprotokoll, Absturzschutz; Automatik für Tests läuft im Hintergrund (nie im Vordergrund). |
| Hardware | NVIDIA und AMD (RTX 3060, Radeon-iGPU), Vulkan mit DX12 als Rückfall, CPU-Rückfall; alle logischen Prozessoren (keine feste Obergrenze). |

Bedienung: [benutzung.md](benutzung.md).

## 2. Stand der Wünsche und Pakete

| Wunsch | Stand |
|---|---|
| N1 240p/480p | erledigt (P1) |
| N2 jedes Fraktal maximal tief, auch Julia | erledigt für 45 von 47 Formeln (P2/P4); Twist-Mandelbrot und Magnet-Potenz mit gebrochenem b nur flach (nicht winkeltreu bzw. kein Deep-Weg). Lyapunov, Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, Barnsley I/II, gedrehte Betragsformeln tief nur auf der CPU (langsam, §5) |
| N3 Video rückwärts | erledigt (P1) |
| N4 alles im Menü | erledigt (P1) |
| N5 keine „zu aufwendig“-Meldung | erledigt (P1, P5-1: Kernsuche ohne Zeitgrenze, Restzeit, Abbruch) |
| N6 Fortschrittsbalken | erledigt (P1) |
| N7 keine Thread-Begrenzung | erledigt (P1, P5-2) |
| N8 Innenerkennung | erledigt (P5; V2-QA: Automatik auf der CPU sparsamer) |
| N9 Kehrwert-Mandelbrot tief | erledigt (P4) |
| N10 fehlende V1-Funktionen | BLA für Betragsformeln, Stripe (jetzt auch im Video), MAP-Elites, Burning-Ship-Achsenfehler (`OrbitZ`) erledigt; **Exponential Map** bewusst nicht (Ring-Schlüsselbilder statt dessen, ADR 003); **Formel-Baukasten** offen (Entscheidung §6) |
| N11 Community-Orte | erledigt (P6: 141 geprüfte Orte mit Quelle; insgesamt 221) |
| N12 Julia-Orte erklärt, c zeigen, Koordinaten | erledigt (P1) |
| N13 eigene Fundorte | erledigt (P1) |
| N14 Orte nach Fraktal | erledigt (P1) |
| N15 Video im Hintergrund + Aufgaben-Kasten | erledigt (P1) |
| N16 Entdecken-Werkzeuge wie KF und Literatur | erledigt (P7 Welle 1 und 2); offen: E-H Entzerren (ADR), E-I weitere Formeln, E-J Strukturkarte |
| N17 Bildqualität wie Maths Town | erledigt (P8); offen: 3D-Höhenfeld |
| N18 Farbe nach Iteration | erledigt (P8) |
| N19 Farbanimation im Video | erledigt (P1, GPU im Video-Paket) |

| Paket | Stand |
|---|---|
| P1 Oberfläche/Robustheit | erledigt ([v2-p1-qa.md](messungen/v2-p1-qa.md)) |
| P2 Herleitung Tiefzoom | erledigt ([tiefzoom-alle-formeln.md](herleitung/tiefzoom-alle-formeln.md)) |
| P3 Entwurf V2-Funktionen | erledigt ([v2-funktionen.md](entwurf/v2-funktionen.md)) |
| P4 Tiefzoom aller Formeln | erledigt bis auf die GPU-Kernel mit Phasen (Lyapunov, C4) und BLA für φ ≠ 0 ([p4-tiefzoom.md](messungen/p4-tiefzoom.md)) |
| P5 V2-Funktionen | erledigt: Referenz-Threads, Kernsuche, Innenerkennung, Betrags-BLA, Strom, Stripe, Vielfalt-Galerie ([v2-bench.md](messungen/v2-bench.md)) |
| P6 Community-Orte | erledigt ([orte/quellen.md](orte/quellen.md)) |
| P7 Entdecken | Welle 1 und 2 erledigt ([v2-entdecken-qa.md](messungen/v2-entdecken-qa.md), [v2-entdecken2-qa.md](messungen/v2-entdecken2-qa.md)) |
| P8 Bildqualität | erledigt ([faerbung-v2.md](entwurf/faerbung-v2.md)); 3D-Höhenfeld offen |
| P9 Formel-Labor | erledigt; sechs Formeln eingebaut ([formel-labor/bericht.md](formel-labor/bericht.md)) |
| Video V2 | erledigt ([v2-video-qa.md](messungen/v2-video-qa.md)) |
| Gesamt-QA V2 | erledigt ([v2-qa.md](messungen/v2-qa.md)): 23 Befunde – 14 behoben bzw. gesichert (darunter 1 hoch: DX12 ohne GPU), 7 offen (niedrig oder mittel, mit Vorschlag), 2 nur dokumentiert |

## 3. Qualität

- **Tests:** 367 automatische Tests, alle grün (78 lange Messungen ignoriert). Clippy 0 Warnungen, `cargo deny` (Lizenzen, Verbote, Quellen) ok. Validierung gegen Hochpräzision für alle Deep-Wege (0 echte Fehler bis 10³⁰⁰, Mandelbrot bis 2·10³³³; P4/P5), GPU = CPU für alle Kernel-Familien (RTX 3060 und AMD-iGPU), Färbung GPU = CPU ±1–2 (auch Video, Stripe, Lyapunov-Chaos).
- **QA-Durchgang V2:** [messungen/v2-qa.md](messungen/v2-qa.md) – alle 47 Formeln (Übersicht, Julia, tiefster Ort) angesehen, alle Menüs, Dialoge, Werkzeuge, Export und Video, Robustheit (kaputte Dateien, Stürme, Abbruch, 75 Programmstarts, davon 65 unter GPU-Fremdlast), Plattformen Vulkan/DX12/AMD-iGPU/CPU, Größen 760–1920 px und 150 %.
- **Wichtigste Behebungen der QA:** DX12 war seit P8 ohne GPU (Färbe-Shader von FXC abgewiesen), Stripe fehlte im Video, Nova-Minibrots und Lyapunov-Chaos waren schwarz, Innenerkennung verdoppelte die CPU-Zeit tiefer Ansichten, seltener Absturz nach dem Beenden unter GPU-Fremdlast, Werkzeugleiste und Vorschläge bei 760 px, Automatik stahl den Fokus.
- **Gesichert gegen Rückfälle:** Speicherpuffer-Grenze aller Shader und Layouts (Test ohne GPU), DX12-Übersetzung des Renderers und jeder Kernel-Familie (Test mit DX12-Adapter).

## 4. Leistung

RTX 3060, `fractalzoom --bench`, 1280 × 720 außer 1080p-Zeilen (Einzelheiten [v2-qa.md](messungen/v2-qa.md) §3, [v2-bench.md](messungen/v2-bench.md)):

| Messung | V1 (2026-12-04) | **V2 (2026-12-06)** |
|---|---:|---:|
| Erste Vorschau (warm) | 1,3–1,9 ms | 1,6–4,6 ms |
| Start bis erstes Bild | ≈ 0,6 s | 0,52–0,60 s |
| 1080p 10⁹⁷ / 10¹¹³⁵ (Pixel) | 0,52 / 0,80 s | 0,62 / 0,85 s (Build 5.12. am selben Tag: 0,55 / 0,83 s) |
| Burning Ship 2,9·10⁷⁶ / 6·10¹⁹⁷ | 18–32 s / 4,4–7,9 s (ohne BLA) | **1,05 s / 0,12 s** |
| Im Minibrot 4·10³³⁴ (2·10⁷ It.) | 0,39 s (ohne Innenerkennung) | **0,20 s** (Innenerkennung) |
| Referenz 10⁴⁰⁷ „Staubinsel“ (5,3 Mio.) | – | 2,6 s, Bild gesamt 3,3 s |
| Minibrot-Suche p = 5,3 / 7,8 Mio. | 74 s / ≈ 100 s (V1-Weg) | **8,7 / 12,5 s** |
| CPU 10⁹⁷ (4 Threads) | 3,4 s (damals schnellerer Rechner) | 6,1 s (Build 5.12. heute: 5,0 s) |
| Längster GPU-Submit | 14,8 ms | 14–16 ms, Ausreißer 21/32 ms |
| UI-Thread je Frame | 0,4–2 ms | 0,5–1,1 ms, max 16 ms auch während Videos |
| Video 720p 4 s ab 10⁶ | 5–25 s | 5,5 s; 1080p mit Ringen 12–20 % schneller als ohne |
| Farbanimation im Video (720p je Bild) | – | 21–27 ms (GPU) |

## 5. Bekannte Grenzen

1. **Tiefzoom nur auf der CPU** für Lyapunov, Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, Barnsley I/II, Sierpiński (exakt) und gedrehte Betragsformeln (φ ≠ 0, ohne BLA): Lyapunov 720p 10⁶⁰ ≈ 107 s, 10¹⁰⁰ > 150 s; Magnet-Potenz 10¹⁸ ≈ 55 s.
2. **Nur flach:** Twist-Mandelbrot (nicht winkeltreu) und Magnet-Potenz mit gebrochener Potenz b; dort erscheint der Hinweis „Grenze der Rechengenauigkeit“.
3. **DX12:** Die transzendenten Formeln (K7) rechnen in der Tiefe auf der CPU, weil FXC ihren Kernel mit einem internen Fehler abweist (v2-qa Q23). Vulkan ist nicht betroffen.
4. **CPU-Perturbation** ist gegenüber dem Build vom 5.12. bis 50 % langsamer (v2-qa Q8); die CPU ist nur Rückfallweg.
5. **Präzisionschaos:** Barnsley I–III in der Parameterebene und transiente Chaosgebiete (Nova, Magnet nahe tiefer Minibrots) zeigen in der Tiefe Rauschen (markiert, nicht repariert); Manowar-Orte über 10⁶⁴ entarten; tiefes Lyapunov-Chaos ist einfarbig (λ konstant).
6. **Entdecken:** gestreckte Tiefen (Burning Ship 3, Herz, Celtic-Varianten) brauchen Entzerren (E-H); „Als Video speichern“ des Autopiloten ist ein Zoom ins Ende des Flugs; Live-Hinweis nur für Mandelbrot/Multibrot in der Parameterebene.
7. **Video:** Ringe erst ab 1080p (kleiner bringt auf der GPU nichts); keine Exponential Map (ADR 003).
8. **Media Foundation** wählt den Hardware-Encoder selbst (auf dem Testrechner den der AMD-iGPU).
9. **Kleinigkeiten:** Exponential-Julia per `J` überwiegend schwarz (v2-qa Q18). Behoben am 2026-12-08: `J` bei Phoenix (Q17), gestapelte Meldungen (Q19), Live-Hinweis nach Pos1 (Q20).

## 6. Vorschläge für danach

1. **GPU-Deep-Kernel mit Phasen-Spuren** für Lyapunov und die C4-Formeln (Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid) sowie BLA für gedrehte Betragsformeln – größter Leistungsgewinn in der Tiefe (heute Minuten statt Sekunden).
2. **DX12-K7:** `exp_of` so umformulieren, dass FXC keine Vorzeichen-Modifikatoren in Ganzzahlbefehle faltet (Vorschlag in v2-qa Q23), dann GPU-Tests unter Vulkan und DX12.
3. **CPU-Pfad:** Pixelschleife profilieren (Orbit-Umrechnung je Iteration), danach CPU-SIMD (K9).
4. **Entdecken:** E-H Entzerren für Burning Ship & Co. (ADR), E-I weitere Formeln für die Werkzeuge, E-J Strukturkarte; Autopilot-Flüge mit wechselnder Mitte als Video.
5. **3D-Höhenfeld** (Entwurf faerbung-v2.md §11).
6. **Ringe für kleine Videos** mit einem Pixelmasken-Durchgang statt fünf Rechtecken.
7. Installer und Signatur, erster Git-Commit.

## 7. Entscheidungen, die beim Nutzer liegen

- **Formel-Baukasten (Expertenmodus):** freie Formeln aus Bausteinen. Vorarbeiten liegen vor (IR-Knoten `CRel`/`Aux`, GPU-Mathebibliothek, Formel-VM des Labors). Aufwand groß, weil jede Formel ihren eigenen Deep-Weg braucht (Klassen K1–K9). Bauen oder nicht?
- **Burning Ship entzerren (Scherung/Streckung, ADR offen):** Gestreckte Tiefen der Betragsformeln wie in KF entzerren – als Ansichtstransformation mit Auswirkung auf Orte, Videos und Entdecken. Gewünscht?
- **CPU-SIMD (K9):** lohnt nur, wenn Rechner ohne brauchbare GPU eine Zielgruppe sind.
- **GPU-Deep-Kernel für die C4-Formeln und Lyapunov:** großer Gewinn, mittlerer Aufwand (Vorschlag 1). Freigeben?
- **3D-Höhenfeld:** Darstellung des Fraktals als Landschaft (Entwurf liegt vor).
- **Veröffentlichung:** entschieden am 2026-12-08 (siehe Kopf dieses Dokuments): Lizenz MIT OR Apache-2.0; Stripe-Färbung bleibt mit Patenthinweis im README ([herleitung/stripe.md](herleitung/stripe.md) §5), Feldlinien bleiben weg; erster Git-Commit und Veröffentlichung auf GitHub. Offen: Installer und Signatur.
- **Tiefzoom-Standard:** „Genau“ (ADR 004, 1080p 10⁹⁷ 0,62 s) oder „Schnell“.
- **Innenerkennung:** Standard „Automatisch“ kostet auf der GPU in Außenansichten ≈ 8–10 % (spart im Minibrot 50 %); Alternative Standard „Aus“.
