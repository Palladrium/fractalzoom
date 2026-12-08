# Fractalzoom V1: Stand der Umsetzung

- **Stand:** 2026-12-04
- **Auftrag:** Die Roadmap wurde am 2026-12-03 freigegeben. Der Nutzer hat danach den autonomen Bau beauftragt:
  - ohne Rückfragen;
  - getestet auf Funktion, Leistung, Bedienbarkeit, Robustheit und Nutzerfreundlichkeit;
  - mit modernem Interface;
  - ohne stundenlange Rechenläufe.
- **Ergebnis:** Programm `fractalzoom.exe`, portabel als `dist/Fractalzoom-0.1.0-windows-x64.zip` (7,2 MB).
- **Git:** Noch nichts ist committet (Vorgabe des Nutzers).

## 1. Was das Programm kann

| Bereich | Umfang |
|---|---|
| Fraktale | **41 Formeln** in 5 Gruppen, Auswahl über Vorschaubilder (V2: **43** mit Fibonacci-Mandelbrot und Fibonacci-Celtic aus dem Formel-Labor, P4-C3; **47** mit Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid und Twist-Mandelbrot, P4-C4, dazu Regler „Drehwinkel φ“ an Burning Ship & Verwandten und den Tricorn-Formeln).<br>• 15 unendlich tief zoombar: Mandelbrot, Multibrot 3–5, Tricorn, Burning Ship & Verwandte.<br>• 26 weitere: Newton ×6, Halley, Nova, Magnet I/II, Phoenix, Lambda, Sinus, Exponential, cosh, Potenzturm, Manowar, Spider, Glynn, Collatz, Barnsley I–III, Sierpiński, Lyapunov, Kehrwert-Mandelbrot.<br>• Julia-Modus für alle geeigneten Formeln, auch per Alt + Klick.<br>• Formelparameter per Schieberegler. |
| Tiefe | Mandelbrot-Familie bis etwa **10⁹⁹³⁴**: eigener Bignum, Perturbation mit Rebasing, Sprungtabelle (BLA) auf GPU und CPU. Die übrigen Formeln reichen bis etwa 10⁵ (GPU f32) bzw. 10¹³ (CPU f64).<br>**Stand V2 (P4 Welle B/C, 2026-12-05):** Auch der **Julia-Modus** dieser 15 Formeln sowie **Kehrwert-Mandelbrot** und **Lambda** (auch Julia), seit Welle C/C1 **Newton ×5, Halley, Nova, Magnet I/II** (auch Julia), seit Welle C/C2 die **transzendenten Formeln** Sinus, cosh, Exponential (auch Julia), Potenzturm, Glynn, Newton sin und Collatz, seit Welle C/C3 **Phoenix, Manowar, Spider, Barnsley I–III** (auch Julia) und das **Sierpiński-Dreieck** (exakt per Bitalgorithmus) sowie die neuen Formeln **Fibonacci-Mandelbrot** und **Fibonacci-Celtic** (Formel-Labor, auch Julia), seit Welle C/C4 **Lyapunov** (Phasen-Spuren, Log-Boden an der Pixelauflösung), **Pol-Mandelbrot**, **Magnet-Potenz** (ganzzahliges b) und **Newton-Hybrid** (auch Julia; nur CPU) sowie gedrehte Betragsformeln (φ ≠ 0, nur CPU) zoomen tief (Deep-Weg mit Referenzsatz bzw. Parametertransformation, GPU und CPU, [ADR 005](entscheidungen/005-referenzsaetze-hilfswerte-detektor.md)); die Zoomgrenze ist weich bei 2²⁰ ≈ 10³¹⁵⁶⁵² mit Zeithinweis ab ≈ 10⁵⁰⁰⁰. |
| Erkunden | • Mausrad-Zoom mit sofortiger Vorschau, Ziehen, Doppelklick, Rahmen-Zoom, Drehen.<br>• Verlauf zurück und vor.<br>• Automatische Iterationen.<br>• Auflösung 720p, 1080p, 1440p oder 4K mit einem Klick. |
| Entdecken | • „Vorschläge in der Nähe“: 6 bewertete Stellen als Bildkarten.<br>• „Zum nächsten Minibrot“ (Taste M).<br>• 20 Sehenswürdigkeiten.<br>• Lesezeichen mit Vorschaubild. |
| Farben | • Verlaufseditor mit ziehbaren Punkten und 20 Vorlagen, Zufallsverlauf.<br>• Verteilungen: automatisch (Histogramm), logarithmisch, Wurzel, linear.<br>• Dichte, Phase, Farbanimation, Innenfarbe, Kantenbetonung, Newton-Schattierung.<br>• Alles live, ohne Neuberechnung. |
| Bilder | • PNG 720p bis 4K mit 1–4× Kantenglättung (Mittelung in linearem Licht), 8 oder 16 Bit.<br>• Ort und Farben stecken in der Datei, Bilder lassen sich wieder öffnen. |
| Videos | • Zoomfahrt von der Übersicht bis zur aktuellen Stelle.<br>• MP4 (H.264 über Windows Media Foundation), PNG-Folge oder eigenes ffmpeg.<br>• 720p bis 4K, 30 oder 60 Bilder/s, ruhige Farben ohne Flackern. |
| Oberfläche | • Deutsch, dunkles und helles Design, Segoe UI und Phosphor-Icons.<br>• Hilfe (F1), Willkommenshinweis, Über-Dialog mit Lizenzhinweisen.<br>• Einstellungen: Threads, CPU/GPU, Tiefzoom genau/schnell, Skalierung.<br>• Fehlerprotokoll `fractalzoom.log`. |
| Hardware | • NVIDIA und AMD, getestet auf RTX 3060 und Radeon-iGPU.<br>• Vulkan, mit DX12 als Rückfall.<br>• CPU-Rückfall bei Geräteverlust oder auf Wunsch. |

Bedienung: [benutzung.md](benutzung.md).

## 2. Stand der Meilensteine

| # | Meilenstein | Stand | Abweichungen |
|---|---|---|---|
| M0 | Fundament | erledigt | **Offen:** K17 (Quellen lokal archivieren). |
| M1 | Erster Zoomer (CPU) | erledigt | – |
| M2 | GPU-Rechenkern | erledigt | 1080p bei 1e97 braucht 0,52 s statt < 0,3 s. Das ist eine bewusste Entscheidung für Genauigkeit ([ADR 004](entscheidungen/004-bla-stufe-dfexp.md)); „Schnell“ in den Einstellungen braucht ≈ 0,35 s. |
| M3 | Farbe und Bild | erledigt | **Offen:** K6 (Stripe-Färbung mit BLA). Feldlinien sind wegen der Patente bewusst weggelassen. (V2/P5: Stripe-Färbung umgesetzt, Patentprüfung vor Veröffentlichung offen.) |
| M4 | Fraktalarten | erledigt (41 statt ≥ 30) | Formeln sind per Hand je Formel geschrieben, **nicht** als frei kombinierbarer Opcode-Baukasten. Einen Expertenmodus gibt es noch nicht. |
| M5 | Entdecken | erledigt (Stufe 1 und Minibrot) | **Offen:** Stufe 2 (Vielfalt-Galerie MAP-Elites). |
| M6 | Video | erledigt | Schlüsselbilder statt Exponential Map ([ADR 003](entscheidungen/003-video-schluesselbilder.md)). |
| M7 | Feinschliff und Veröffentlichung | weitgehend | **Erledigt:** portables ZIP, Lizenzhinweise, Hilfe, Absturzschutz.<br>**Offen:** K9 (CPU-SIMD), K12 (Mindesthardware), K16 (Energie), Installer, Lizenz des eigenen Programms. |

## 3. Qualität

- **Tests:**
  - 162 automatische Tests, alle grün. Clippy meldet 0 Warnungen, `cargo deny` (Lizenzen, Verbote, Quellen) ist in Ordnung.
  - Validierung gegen Hochpräzision für alle 15 Deep-Formeln (0 echte Fehler) und für Mandelbrot bis 2e333.
  - Abgleich GPU gegen CPU für alle Formeln, Tiefzoom bis 1e1135 mit 0 stabilen Fehlern in der Standardstufe.
- **QA-Durchgang:** [messungen/v1-qa.md](messungen/v1-qa.md) mit 16 Befunden, alle bearbeitet.
  - Beendet-Absturz: 0 in 250 Läufen.
  - Getestet unter DX12 und auf der AMD-iGPU.
  - Getestet mit kaputten Dateien und Eingabestürmen.
  - Oberfläche geprüft mit 150 % Skalierung und kleinen Fenstern.
- **Leistung** auf der RTX 3060 ([messungen/v1-bench.md](messungen/v1-bench.md)):

| Messung | Ergebnis |
|---|---|
| Erste Vorschau | 1–2 ms |
| 720p bei 1e97 | ≈ 0,24 s |
| 1080p bei 1e97 / 1e1135 | 0,52 s / 0,80 s, ohne Referenzorbit |
| Referenzorbit bei 1e1135 | ≈ 2 s, beim Weiterzoomen wiederverwendet |
| Umfärben 1080p | ≈ 1 ms |
| Längster GPU-Auftrag | 14,8 ms (Windows-Grenze 2 s) |
| 4K-Ansicht bei 1e1135 | 3,2 s |
| 4-s-Video 720p | 5–25 s, je nach Tiefe |

## 4. Bekannte Grenzen

1. **Betragsformeln** (Burning Ship & Co.):
   - Keine BLA, deshalb in großer Tiefe langsamer. (V2/P5: BLA für alle Betragsformeln und Tricorn, Burning Ship bei 1e76–1e197 15–62× schneller, [v2-bench.md](messungen/v2-bench.md) §2.)
   - Einige Innenpunkte sind „präzisionschaotisch“ und erscheinen als Sprenkel.
   - Oberhalb von etwa 1e320 direkt an einer Achse geht ein Vorzeichen verloren, weil `CFexp` einen gemeinsamen Exponenten nutzt. (V2/P4: Der Referenzorbit speichert jetzt einen Exponenten je Komponente, `OrbitZ`.)
2. **Standardformeln:** Sie werden ab etwa Zoom 10⁵ auf der CPU gerechnet und sind dort langsamer. Transzendente Julia-Mengen weichen zwischen GPU (f32) und CPU (f64) teils sichtbar ab (bis 6 % der Pixel, Chaos). (V2/P4: Julia-Modus der Deep-Formeln, Kehrwert-Mandelbrot und Lambda laufen ab dieser Tiefe über den Deep-Weg, auch auf der GPU; seit Welle C/C1 auch Newton ×5, Halley, Nova und Magnet I/II einschließlich Julia-Modus, seit C2 die transzendenten Formeln (Sinus, cosh, Exponential, Potenzturm, Glynn, Newton sin, Collatz) mit eigener GPU-Mathebibliothek statt der ungenauen WGSL-Funktionen, seit C3 Phoenix, Manowar, Spider, Barnsley I–III und Sierpiński, seit C4 Lyapunov; ohne Deep-Weg bleiben nur Twist-Mandelbrot (nicht winkeltreu) und Magnet-Potenz mit gebrochenem b.)
3. **Innenerkennung fehlt:** Große Innenflächen rechnen bis zur Höchstzahl der Iterationen. (V2/P5: Innenerkennung für Mandelbrot & Potenzen, Tricorn und Betragsformeln auf GPU und CPU, Einstellung *Automatisch/Ein/Aus*; nahe dem Rand einer Komponente greift sie erst spät oder nicht, dort rechnen Pixel weiter bis zur Höchstzahl.)
4. **Körnige Farbbänder in großer Tiefe** entstehen durch Unterabtastung, nicht durch Rechenfehler. Abhilfe: Kantenglättung beim Speichern.
5. **Media Foundation** wählt den Hardware-Encoder selbst. Auf diesem Rechner nimmt es den der AMD-iGPU.
6. **Selten erscheint beim Start eine abgefangene wgpu-Meldung** im Protokoll (28 von 591 Starts). Sie ist harmlos.

## 5. Vorschläge für danach

1. Innenerkennung (GPU und CPU) und BLA für Betragsformeln.
2. Exponential Map für Videos, schneller und schärfer.
3. Entdecken Stufe 2 (MAP-Elites-Galerie) und ein Formel-Baukasten (Opcode-IR) als Expertenmodus.
4. Deep-Julia mit Rebasing (K13) und GPU-f64 für tiefere Standardformeln. (V2/P4: Deep-Julia erledigt; statt GPU-f64 Tiefzoom aller Formeln nach [tiefzoom-alle-formeln.md](herleitung/tiefzoom-alle-formeln.md).)
5. Installer, Signatur, Lizenzwahl für das eigene Programm, erster Git-Commit.

## 6. Entscheidungen, die beim Nutzer liegen

- **Git:** erster Commit (bisher ausdrücklich nicht gewünscht).
- **Lizenz des eigenen Programms:** In `Cargo.toml` steht als Platzhalter „MIT OR Apache-2.0“. In `LIESMICH.txt` steht „wird vom Rechteinhaber festgelegt“.
- **Tiefzoom-Standard:** „Genau“ (ADR 004) oder „Schnell“.
