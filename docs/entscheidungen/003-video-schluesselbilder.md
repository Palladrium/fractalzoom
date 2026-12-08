# ADR 003: Zoomvideos aus Schlüsselbildern, gemeinsame Farben, Systemencoder

- **Status:** angenommen (vom Nutzer freigegebene Roadmap M6, Umsetzung 2026-12-04)
- **Datum:** 2026-12-04
- **Grundlage:** [Roadmap M6](../roadmap.md#m6-video), [K4, Abschnitt 6](../messungen/k4-lizenzen.md#6-videoexport-ohne-gebühren) (Lizenz- und Patentlage der Video-Encoder), Messungen unten
- **Umsetzung:** Crate `fz-video` (Planung, Farben, Zusammensetzen, Encoder, Auftrag), Dialog `crates/fz-app/src/video.rs`

## Kontext

Nutzer sollen ein Zoomvideo von einer Übersicht bis genau zur aktuellen Stelle erzeugen können: MP4 (H.264) oder PNG-Folge, 720p bis 4K, 30 oder 60 Bilder/s, frei wählbare Länge, mit Fortschritt, Restzeit und Abbruch.

Jedes Videobild einzeln zu rechnen, wäre viel zu teuer: 60 s in 1080p60 sind 3600 Bilder, jedes so teuer wie ein Export. Zwei Videobilder, die nur ein Sechzigstel einer Sekunde auseinanderliegen, zeigen aber fast denselben Ausschnitt. Es reicht also, wenige Bilder zu rechnen und daraus die Videobilder zu skalieren.

Rahmen:
- Die Oberfläche spricht nur über `fz_engine::Engine` mit dem Rechenkern (ADR 001, Architektur Abschnitt 2). Bildaufträge laufen über `Engine::submit_image`.
- Lizenzen (R4, K4): kein eigener oder gelinkter H.264-Encoder (kein openh264, x264 oder FFmpeg im Programm). H.264 nur über Windows Media Foundation; ein vom Nutzer installiertes `ffmpeg.exe` darf über eine Pipe angesprochen werden.
- Höchstens 4 Threads für schwere Arbeit neben der Engine. Kein Test länger als etwa 2 Minuten.

## Optionen

1. **Exponential Map** (in der Roadmap vorgesehen): Pro Zoomstufe wird ein Ring in log-polaren Koordinaten gerechnet. Die Videobilder entstehen durch Rückabbildung.
   - Vorteil: etwa 24-mal weniger Pixel als bei vollen Bildern.
   - Nachteil: Beide Rechenkerne (CPU und GPU) bräuchten eine eigene Pixelabbildung (log-polar statt Raster). Dazu kämen eigene Regeln für Supersampling, Distanzschätzung und die Kachelung der Engine. Das ist ein Eingriff in `fz-core` und `fz-gpu`, der für V1 zu groß ist.
2. **Schlüsselbilder als normale Rasterbilder:** eines je Zoomfaktor 2, in doppelter Ausgabeauflösung, über die vorhandene Engine-Schnittstelle.
   - Vorteil: keine Änderung an Engine, Kernen oder Schnittstelle. Jedes Videobild nutzt 1 bis 16 gerechnete Punkte je Pixel, nichts wird vergrößert.
   - Nachteil: Pro Verdopplung entsteht ein volles Bild mit 4 × W × H Pixeln. Gegenüber der Exponential Map sind das rund 4- bis 6-mal mehr Pixel, gegenüber dem Rechnen jedes einzelnen Videobilds aber 15- bis 60-mal weniger (bei 1–4 Verdopplungen pro Sekunde und 30–60 Bildern/s).
3. **Jedes Videobild einzeln rechnen:** einfach, aber bei langen Videos unbezahlbar.

Für die Farben:

1. **Jedes Bild mit eigener Statistik färben** (wie Export und Ansicht): `n_min` und Histogramm springen von Schlüsselbild zu Schlüsselbild, das Video flackert.
2. **Eine gemeinsame Statistik für das ganze Video**, gebaut aus einer kleinen Vorschau aller Schlüsselbilder (Rohdaten). Die Farben sind ruhig.
3. **Statistik, die sich langsam mit dem Zoom ändert:** Die Farben „wandern“. Dafür müsste jedes Videobild aus Rohdaten gefärbt werden. Das kostet mehr Speicher (16 Byte je Pixel) und mehr Rechenzeit (10–16 Färbungen je Videopixel).

Für die Ausgabe: PNG-Folge, H.264 über den Media-Foundation-Sink-Writer, `ffmpeg.exe` des Nutzers über eine Pipe.

## Entscheidung

**Schlüsselbilder in doppelter Ausgabeauflösung (eines je Zoomfaktor 2), selbst aus Rohdaten mit einer gemeinsamen Statistik gefärbt, auf der CPU zu Videobildern zusammengesetzt. Ausgabe als PNG-Folge, als H.264 über Media Foundation (Standard; Rückfall PNG) oder über `ffmpeg.exe`.**

### Planung (`fz_video::plan`)

- Schlüsselbild `j` hat den Zoom `z_end − (K − 1 − j)` (log2). Das letzte ist genau das Ziel, das erste liegt höchstens eine Verdopplung vor dem Start. Alle zeigen die Mitte des Ziels, mit dessen Drehung, Formel und Iterationszahl.
- Standardstart ist die Gesamtansicht der Formel (`overview_zoom`); ein eigener Startzoom ist wählbar.
- Der Zoom läuft gleichmäßig in log2. Optional gibt es sanftes Anfahren und Abbremsen: Die Geschwindigkeit steigt per Kosinus-Rampe, die min(20 % der Länge, 2,5 s) dauert. Der Verlauf ist monoton und stetig differenzierbar.

### Zusammensetzen (`fz_video::assemble`)

- Ein Videobild mit Zoom `Z_j + f` (0 ≤ f < 1) zeigt Schlüsselbild `j`, um `2^f` vergrößert. Darüber liegt Schlüsselbild `j + 1`, das den mittleren Anteil `2^(f−1)` abdeckt. Sein Rand wird über 10 % der halben Ausdehnung weich eingeblendet (Smoothstep).
- Das Verhältnis ist `r = 2·2^(−f)` Schlüsselbildpixel je Videopixel außen und `2r` innen. Gefiltert wird trilinear über drei Mip-Stufen (2×2-Mittelung), alles in linearem Licht. Bei `f = 0` ist das Ergebnis genau die 2×2-Verkleinerung des Schlüsselbilds (Test).
- Es läuft auf der CPU (rayon, Standard 4 Threads). Messung siehe unten. Die GPU-Variante wäre schneller, ist aber nicht nötig.

### Farben (`fz_video::colors`)

- Vor den Schlüsselbildern wird eine **Farbvorschau** gerechnet: dieselben Orte in höchstens 256 × 144 Pixeln, insgesamt höchstens 4 Mio. Pixel. Daraus entsteht **eine** Abbildung Rohwert → Farbe für das ganze Video.
- **„Gleichmäßig“ (Standard):**
  - Entkommene Pixel werden über die gemeinsame Verteilung aller Vorschaubilder abgebildet. Dafür gibt es eine Quantiltabelle mit bis zu 65 536 Punkten; die 4096 Klassen von `fz-color` würden bei tiefen Zooms zu grob.
  - Die Dichte wird so gesetzt, dass ein typisches Schlüsselbild (Median der 5–95-%-Spannen) etwa so viele Farbwechsel zeigt wie die aktuelle Ansicht mit ihrer eigenen Statistik.
  - Ohne diese Anpassung sähe jedes Bild bei K Schlüsselbildern nur etwa 1/K des Verlaufs, tiefe Stellen wären also einfarbig.
- **„Wie in der Ansicht“:** exakt `fz_color::color_pixel` mit **einer** `ImageColorStats` aus allen Vorschaubildern (festes `n_min`, gemeinsames Histogramm). Das ist ruhig. Bei den Verteilungen Log und Wurzel werden tiefe Stellen allerdings eintönig, weil `v = n − n_min` dort groß ist und sich kaum ändert.
- Verlauf, Phase, Innenfarbe, Kanten (Breite in Videopixeln, also × 2 im Schlüsselbild), Newton- und Lyapunov-Färbung folgen `fz-color`.

### Speicher

- Die Schlüsselbilder werden **der Reihe nach** gerechnet, von flach nach tief, und sofort verarbeitet.
- Im Speicher liegen nur die zwei gerade gebrauchten Schlüsselbilder (sRGB mit Mip-Stufen, 4 Byte × 4/3 je Pixel) und höchstens eines, das die Engine vorausrechnet.
- Es gibt keine temporären Dateien und darum nichts aufzuräumen.
- Bei 4K: Schlüsselbilder 7680 × 4320, etwa 180 MB je Schlüsselbild, dazu die Rohdaten der Engine (16 Byte/Pixel, etwa 530 MB) während der Übergabe.

### Ausgabe (`fz_video::encode`)

1. **PNG-Folge:**
   - immer verfügbar;
   - `bild_00001.png …`, RGB 8 Bit, sRGB-Chunk, schnelle Kompression;
   - 2 Schreib-Threads;
   - eine `LIESMICH.txt` mit Bildrate, Ort und einer ffmpeg-Zeile zum Zusammenfügen.
2. **H.264/MP4 über Media Foundation** (`IMFSinkWriter`):
   - Eingabe NV12. Die Umrechnung RGB → Y'CbCr machen wir selbst: BT.709, begrenzter Bereich, Chroma als Mittelwert im 2×2-Block. Das Format ist getaggt.
   - Ausgabe: High Profile, VBR mit mittlerer Bitrate. Die Bitrate beträgt 0,15 / 0,25 / 0,45 Bit je Pixel und Bild („gut / sehr gut / maximal“), bei 60 Bildern/s 25 % weniger, höchstens 200 Mbit/s.
   - Versuche in dieser Reihenfolge: Hardware mit Encoder-Einstellungen, Hardware ohne Einstellungen, Software mit Einstellungen, Software ohne Einstellungen. Schlägt das Öffnen oder das erste Bild fehl, wird automatisch eine PNG-Folge geschrieben, mit einem deutschen Hinweis.
3. **`ffmpeg.exe` des Nutzers** (nur wenn im `PATH`):
   - RGBA-Rohbilder über stdin;
   - ffmpeg wählt seinen Standard-Encoder für MP4;
   - BT.709 per `scale`-Filter, CRF 21 / 18 / 14, `+faststart`;
   - zusätzliche Optionen sind eingebbar;
   - kein Konsolenfenster.

### Auftrag (`fz_video::VideoJob`)

- Ein eigener Thread. Die Engine gehört der Oberfläche; der Video-Thread schickt seine Bildaufträge als `ImageRequest` heraus, und die Oberfläche reicht sie mit `VideoJob::pump` ein (jeder UI-Frame, bei laufendem Video etwa 10-mal pro Sekunde).
- Phasen für die Anzeige: Vorbereitung → Farben festlegen → Schlüsselbilder und Videobilder → Video abschließen.
- Restzeit: Die Kosten der Schlüsselbilder werden mit den Rechenzeiten der Farbvorschau gewichtet; Schlüsselbilder und Videobilder laufen gleichzeitig, es zählt der langsamere Teil.
- Abbruch jederzeit. Laufende Engine-Aufträge werden abgebrochen, angefangene Dateien gelöscht (MP4, PNG-Bilder und der selbst angelegte Ordner).

## Begründung

- **Keine Schnittstellenänderung:** Schlüsselbilder sind gewöhnliche `ImageJob`s mit `want_raw`. Die echte Engine (GPU, Kachelung, Referenz-Wiederverwendung) wird ohne Zusatzarbeit genutzt.
- **Schärfe:** Bei doppelter Auflösung wird kein Schlüsselbildpixel vergrößert. Jedes Videopixel mittelt 1–4 (außen) bzw. 4–16 (innen) gerechnete Punkte; das wirkt wie Supersampling.
- **Ruhige Farben:** Eine gemeinsame Abbildung bedeutet: Derselbe Rohwert hat in jedem Schlüsselbild dieselbe Farbe (Test `same_raw_value_same_color_in_every_keyframe`). Die Dichteanpassung bei „Gleichmäßig“ hält jedes Bild farbig (Test `uniform_map_is_monotonic_and_colorful_in_every_depth`).
- **Lizenzen:** Media Foundation ist Teil von Windows, der Encoder kommt vom Betriebssystem bzw. Treiber; `windows` (MIT/Apache) bindet nur die API an. ffmpeg bleibt ein getrenntes Programm des Nutzers (K4 6.5). `cargo deny check licenses bans sources` ist grün.

## Messungen

Testrechner: RTX 3060, Windows 10. Gemessen mit der echten Engine (Stand 2026-12-04), Release-Build, 4 Threads für das Video, `cargo test -p fz-video --release --test video_integration -- --ignored --nocapture`. Ziel: Seepferdchental, Zoom 1 → 10⁸ (28 Schlüsselbilder), max. 4000 Iterationen. Die Zeiten der Engine schwanken um den Faktor 2, je nachdem, ob gleichzeitig andere GPU-Arbeit läuft.

| Lauf | gesamt | Schlüsselbild (Engine) | Färben + Mip | Zusammensetzen | Kodieren |
|---|---|---|---|---|---|
| MP4 720p30, 4 s (120 Bilder) | 5,4–9,6 s | 2560 × 1440: 226–504 ms | 43–51 ms | 6,8 ms/Bild (147 Bilder/s) | 3–5 ms/Bild (NVENC über MF) |
| PNG 720p30, 2 s (60 Bilder) | 5,1 s | 249 ms | 23 ms | 10,7 ms/Bild¹ | 7 ms/Bild (2 Threads), 0,9 MB/Bild |
| ffmpeg 720p30, 2 s | 5,7 s | 234 ms | 44 ms | 11,1 ms/Bild¹ | läuft in ffmpeg (libx264) |
| MP4 4K60, 1 s, Zoom 1 → 16 (5 Schlüsselbilder) | 11,8 s | 7680 × 4320: 2,9–3,2 s | 350–370 ms | 67 ms/Bild (15 Bilder/s) | 27–41 ms/Bild |

¹ vor der Optimierung mit vorberechneten Abtaststellen; danach etwa 7 ms je Megapixel.

- **1080p:** Zusammensetzen etwa 15 ms je Bild, also rund 65 Bilder/s. Gefordert waren mindestens 30.
- **Prüfung:** Media Foundation liest die MP4-Dateien zurück: H.264, richtige Größe, 120 bzw. 60 Bilder, Dauer 4,00 s bzw. 1,00 s. ffprobe bestätigt `h264, 1280×720, 120`. 4K60 über einen Hardware-Encoder geht (K11, Teilantwort). Media Foundation wählt den Hardware-MFT selbst; auf dem Testrechner war es beim Lauf aus der App der AMD-VCN-Encoder der Vega, obwohl die Engine auf der RTX 3060 rechnet.
- **Flackern:** ffmpeg `signalstats` misst den Helligkeitsunterschied zum Vorbild (YDIF) über die verlustfreie PNG-Folge. Er ändert sich gleichmäßig mit der Zoomgeschwindigkeit, an den Schlüsselbild-Grenzen gibt es keine Sprünge.
- **Angesehene Bilder:** Übersicht, Mitte und Ziel der 720p-Videos sowie ein 4K-Bild. Sie sind scharf, ohne sichtbare Überblendkanten, und das Ziel stimmt mit dem Engine-Bild der Stelle überein.
- **Engine-Fehler (gefunden beim Test):**
  - Werden an derselben Mitte erst flachere, dann tiefere Bildaufträge gerechnet (wie beim Hineinzoomen), sind die tiefen Bilder blockig (≈ 50 % der Farbkanäle falsch). Ursache ist vermutlich eine wiederverwendete Referenz, die für die größere Tiefe nicht taugt.
  - Beginnt die Folge mit dem tiefsten Bild, stimmt alles.
  - Umgehung in `fz-video`: Die Farbvorschau wird tief → flach gerechnet, das tiefste Bild allein zuerst.
  - Nachstellen: Test `engine_shallow_to_deep_sequence` in `crates/fz-video/tests/video_integration.rs`.

## Folgen

- **Später besser:**
  - Eine echte **Exponential Map** würde die Rechenarbeit für die Schlüsselbilder um etwa den Faktor 4–6 senken. Dazu brauchen beide Kerne eine log-polare Pixelabbildung (Engine-Schnittstelle: Auftrag mit Abbildungsart).
  - Ein **reiner Rohdaten-Auftrag** (ohne Färben in der Engine) und die Übergabe einer festen `ImageColorStats` an die Engine würden Zeit und Speicher sparen. Dann könnte auch der GPU-Färbe-Shader die Videofarben übernehmen.
  - Zusammensetzen auf der GPU (ein Shader, zwei Texturen mit Mipmaps) entlastet die CPU, sobald 4K60 häufig gebraucht wird.
  - Farben, die über die Zeit wandern („Farbverlauf über die Zeit“ in der Roadmap), lassen sich als Option 3 nachrüsten. Dafür müssten die Schlüsselbilder als Rohdaten gehalten werden.
- **Beobachten:**
  - Hardware-Encoder anderer Hersteller (AMD, Intel) und Windows-N-Editionen ohne Media Feature Pack. Der PNG-Rückfall greift dort, wird aber nur gemeldet.
  - 4K60 mit dem Software-Encoder (K11).
  - Speicher bei 4K: etwa 1,2 GB Spitze.
- **Grenze der Platzhalter-Engine:** Mit dem f64-Platzhalter werden Videos ab etwa Zoom 10¹³ pixelig; mit der echten Engine gilt das nicht.

## Nachtrag 2026-12-06 (Video-Paket V2)

- Die Entscheidung bleibt: keine Exponential Map (Gewinn nur ≈ 1,6× gegenüber diesen Schlüsselbildern, [v2-funktionen.md §4.2](../entwurf/v2-funktionen.md)).
- **Ring-Schlüsselbilder** (P5-4): Ab 1080p wird die Mitte jedes Schlüsselbilds (außer dem Ziel) größtenteils aus den nächsten zwei tieferen gefüllt statt gerechnet (16–18 % weniger Pixel, 10–24 % schnellere Schlüsselbilder); gemeinsame Farbstatistik unverändert.
- **Färbung je Videobild** (Farbanimation, ruhiges Leuchten) auf der GPU; das „Später besser“ oben zur GPU-Färbung ist damit erledigt, das Zusammensetzen läuft weiter auf der CPU.
- Einzelheiten: [engine.md §18](../spec/engine.md), [v2-video-qa.md](../messungen/v2-video-qa.md).
