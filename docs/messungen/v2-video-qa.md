# QA Video-Paket V2: Ring-Schlüsselbilder, Farbanimation auf der GPU, ruhiges Leuchten, Skript-Export

- **Stand:** 2026-12-06
- **Rechner:** Ryzen 7 5700G (16 logische Prozessoren), RTX 3060 (Vulkan), Windows 10. Parallel liefen Prüfungen anderer Pakete auf CPU und GPU; Zeiten schwanken darum um 10–30 %, angegeben sind Bereiche bzw. die besten Läufe.
- **Auftrag:** P5-4 Ring-Schlüsselbilder ([v2-funktionen.md §4.4](../entwurf/v2-funktionen.md)), Farbanimation im Video auf der GPU, ruhiges Leuchten und ruhige Kanten ([faerbung-v2.md §12 O2](../entwurf/faerbung-v2.md)), Skript-Aktion `export` (Befund P4-C1).
- **Spezifikation:** [engine.md §10 und §18](../spec/engine.md)
- **Messprogramme:** `crates/fz-video/tests/video_v2.rs` (alle `#[ignore]`, echte Engine), `crates/fz-video/tests/gpu_color.rs` (GPU ↔ CPU), `cargo run -p fz-color --release --example faerbung_v2 -- <Rohdaten> <Ausgabe> --videoruhe` (Verfahren P8)

## 1. Ring-Schlüsselbilder (P5-4)

### 1.1 Korrektur des Entwurfs

Der Entwurf (§4.4) nahm an, die Mitte eines Schlüsselbilds sei nie sichtbar, weil das nächste, tiefere sie abdeckt. Das gilt nur, solange das Schlüsselbild das **äußere** Bild ist. Im vorigen Abschnitt ist es das **innere** Bild und wird ganz gezeigt, auch seine Mitte (Ausdehnung im Videobild bis 0,225 der halben Bildhöhe). Ein Loch einfach wegzulassen, hätte dort fehlende Pixel gegeben; eine Kette weiterer Schlüsselbilder zum Auffüllen bräuchte etwa log₂(Bildhöhe) Schlüsselbilder gleichzeitig im Speicher.

**Umsetzung** (`fz-video/src/ring.rs`): Jedes Schlüsselbild außer dem Ziel rechnet den Ring außerhalb des Lochs (relative Halbgröße 0,45 minus 6 Pixel, auf 4 ausgerichtet) und einen kleinen Kern; die zwei **Zwischenringe** dazwischen werden aus den Rohdaten der nächsten zwei tieferen Schlüsselbilder gefüllt (Rohwert des nächstgelegenen Abtastpunkts, ¼ bzw. ⅛ Pixel versetzt, Distanz in eigenen Pixeln, eigene Iterationen). Danach ist das Rohbild vollständig und wird wie bisher gefärbt. Die Engine rechnet nur die Rechtecke (`ImageJobOptions::compute_rects`, `jobs.rs`), ohne Kernänderung. Gespart: 16,7–18,4 % der Pixel je Ring-Schlüsselbild (Mittel über ein Video mit dem ganzen Ziel: 15–16 %).

### 1.2 Bitgleichheit und Bildqualität

Vergleich mit Videos aus ganzen Schlüsselbildern (PNG-Folgen, gleiche Fahrt, `ring_savings_*`):

| Video | Pixel bitgleich | abweichend außerhalb der gefüllten Zwischenringe | PSNR (ganzes Video) |
|---|---:|---:|---:|
| 240p, 10⁹⁷, vorwärts und rückwärts | 93,0 % | **0** | 39,3 dB |
| 240p, 10³⁰⁰ | 92,9 % | **0** | 35,5 dB |
| 480p, 10⁹⁷ / 10³⁰⁰ | 92,8 % | **0** | 40,4 / 36,1 dB |
| 1080p, 10⁹⁷ / 10³⁰⁰ | 93,6–93,7 % | **0** | 42,5 / 38,2 dB |

- Abweichungen gibt es nur dort, wo das innere Schlüsselbild seine Zwischenringe zeigt (Test im Code: jedes abweichende Pixel liegt in diesem Rechteck); rückwärts ist das Video bitgleich das rückwärts gespielte Vorwärtsvideo.
- Die Abweichung ist Abtastrauschen: Die gefüllten Pixel sind echte Abtastpunkte, nur um ¼ bzw. ⅛ Pixel versetzt. In fraktalem Feinstaub unterscheiden sich zwei solche Abtastungen deutlich; sichtbar ist das nicht (angesehen: Mitte eines 1080p-Videobilds bei 10⁹⁷ 1:1, keine Kanten oder Rechtecke). Das Ziel des Entwurfs „PSNR ≥ 50 dB“ setzte voraus, dass die Mitte nie sichtbar ist (§1.1); es ist mit gefüllten Ringen nicht erreichbar.

### 1.3 Rechenzeit

**Engine allein** (ein Schlüsselbild, nacheinander, je dreimal, `ring_engine_microbench`), ms:

| Schlüsselbild | 10⁹⁷ ganz | 10⁹⁷ Ring | 10³⁰⁰ ganz | 10³⁰⁰ Ring |
|---|---:|---:|---:|---:|
| 852 × 480 (240p) | 138–231 | 162–291 | 9–16 | 10–59 |
| 1708 × 960 (480p) | 509–605 | 510–659 | 33–44 | 62–92 |
| 2560 × 1440 (720p) | 1151–1307 | 1009–1157 (**−10 %**) | 82–92 | 75–130 |
| 3840 × 2160 (1080p) | 2764–2973 | 2109–2236 (**−24 %**) | 218–297 | 171–285 (−10 … −15 %) |
| 852 × 480, nur CPU | 3280–3735 | 2812–3128 (**−15 %**) | 250–365 | 250–422 |

**Befund:** Auf der GPU ist die Rechenzeit eines Bilds nicht proportional zur Pixelzahl. Jeder Durchgang hat feste Kosten: Anlauf des Budgets, der Ausläufer der tiefsten Pixel (wenige aktive Pixel, viele Submits) und das Auslesen. Der Ring braucht fünf Durchgänge (vier Ringrechtecke, Kern). Bis 4 Mio. Pixel rechnet die Engine ein ganzes Schlüsselbild in **einem** Durchgang; dort fressen die vier zusätzlichen Durchgänge die gesparten Pixel auf. Größere Schlüsselbilder rechnet die Engine ohnehin in 1024er-Kacheln (3840 × 2160: zwölf Durchgänge); der Ring braucht dann **weniger** Durchgänge und weniger Pixel.

**Ganze Videos** (PNG-Folge, 2 s, 30 Bilder/s, Zeit nach der Farbvorschau = Schlüsselbilder + Videobilder; 240p/480p: 8 Verdopplungen, 9 Schlüsselbilder, nach Aufwärmlauf je zweimal; Ringe dafür erzwungen):

| Video | ohne Ring | mit Ring |
|---|---:|---:|
| 240p 10⁹⁷ vorwärts / rückwärts | 1,5–1,7 / 2,4 s | 2,1–2,2 / 2,3 s |
| 240p 10³⁰⁰ vorwärts / rückwärts | 2,0–2,1 / 3,2 s | 2,6 / 2,9 s |
| 480p 10⁹⁷ vorwärts / rückwärts | 5,1–5,7 / 5,0 s | 5,0–6,1 / 4,8 s |
| 480p 10³⁰⁰ vorwärts / rückwärts | 4,7–6,0 / 7,0 s | 4,4–6,2 / 7,6 s |
| **1080p 10⁹⁷** (5 Verdopplungen, 6 Schlüsselbilder 3840 × 2160, Ringe automatisch) | 15,9 / 21,7 s | **13,9** / 23,5 s (bestes −12 %) |
| **1080p 10³⁰⁰** | 19,2 / 16,7 s | **16,1 / 13,7 s** (bestes −18 %) |

(240p/480p: Gesamtzeiten ohne Abzug der Farbvorschau aus dem ersten Messlauf; im Rahmen der Streuung kein Gewinn.)

### 1.4 Entscheidung

- **Ringe automatisch nur für Schlüsselbilder über 4 Mio. Pixel** (`RING_MIN_PX`, ab 1080p-Video; dort 2 Zwischenringe, ab 1440p 1 Zwischenring wegen des Speichers). Bei 240p, 480p und 720p rechnet das Video wie bisher mit ganzen Schlüsselbildern: Gewinn null bis negativ (GPU), die gemessene Ersparnis der CPU (−15 % bei 10⁹⁷) lohnt die Ausnahme nicht, weil billige Bilder (10³⁰⁰) dort langsamer werden.
- Erzwingen für Messungen: `VideoSettings::ring_levels = Some(0..2)` bzw. `FZ_VIDEO_RING=0|1|2`.
- 1080p-Videos: nach der Farbvorschau −12 % (10⁹⁷) bzw. −18 % (10³⁰⁰), im ersten Lauf (Gesamtzeit) −20 % bzw. −5 %; die Streuung kommt von gleichzeitiger GPU-Last anderer Pakete.

## 2. Farbanimation im Video auf der GPU

**Umsetzung:** Bei Färbung je Videobild (Farbanimation oder §3) färbt `fz_gpu::VideoColorizer` (eigene Pipelines auf dem Gerät der Engine) die Rohdaten der zwei gebrauchten Schlüsselbilder: vom äußeren nur den sichtbaren Ausschnitt, beide in einem gemeinsamen Auslesen. Der Färbe-Shader `color.wgsl` hat dafür feste Statistik (`n_min`, `u_max`, Histogramm), die Quantil-Abbildung „Gleichmäßig“ (bis 65.536 Punkte, Binärsuche; Konstanten je Abschnitt in f64 vorab) und Ausschnitte bekommen. Mip-Stufen und Zusammensetzen bleiben auf der CPU. Ohne GPU (CPU-Modus, Fehler, Rohbild zu groß für den Speicherpuffer) färbt die CPU, jetzt ebenfalls nur den sichtbaren Ausschnitt des äußeren Bilds ohne die verdeckte Mitte.

**Gleichheit GPU ↔ CPU** (`gpu_color.rs`, 512 × 288 mit Distanzschätzung, alle 7 Stile + Standard + Histogramm, „Gleichmäßig“ und „Wie in der Ansicht“, Maßstab 1,37/2/3,6, Ausschnitt): höchstens ±1 je Kanal; Ausnahmen 2–3 in höchstens 0,0008 % der Kanäle (Kippstellen an LUT- bzw. Klassengrenzen, erlaubt nach [faerbung.md §4](../spec/faerbung.md)).

**Tempo** (Seepferdchental 10⁸, 720p, 4 s, 120 Bilder, Schlüsselbilder 2560 × 1440, `color_animation_speed_720p`, drei Läufe):

| | ms je Videobild (Färben + Mip-Stufen) | Video gesamt |
|---|---:|---:|
| ruhige Farben (Vergleich) | – | 4,0–7,0 s |
| **Animation, GPU (neu)** | **21–51** (Färben + Auslesen ≈ 18, Mip-Stufen 3–9) | 4,6–9,8 s |
| Animation, CPU (neu, Ausschnitt) | 106 (allein) bzw. 111–152 (im Video) | 15–20 s |
| Animation, altes Verfahren P1 (zwei ganze Schlüsselbilder, CPU) | 121–147 (P1: ≈ 100) | (P1: 13,7 s) |

Die Farbanimation kostet auf der GPU fast nichts mehr (+0,2–0,6 s auf 4–6 s); der höchste Wert (51 ms) stammt aus dem ersten Lauf, als die Engine gleichzeitig auf derselben GPU Schlüsselbilder rechnete und das Auslesen auf deren Submits wartete. Auf der CPU spart der Ausschnitt ≈ 23 %.

## 3. Ruhiges Leuchten und ruhige Kanten (P8, O2)

**Ursache:** Jedes Schlüsselbild wurde einmal mit dem Maßstab 2 gefärbt, im Video aber mit 1–2 (außen) bzw. 2–4 (innen) Schlüsselbildpixeln je Videopixel gezeigt. Am Schlüsselbildwechsel springt die Leuchtweite (und die Kantenbreite, das Relief mit Ausgleich < 1) um den Faktor 2.

**Lösung** (Entwurf O2, Variante „im aktuellen Maßstab“): Hängt die Färbung vom Maßstab ab (`fz_video::colors::scale_dependent`: Kantenbetonung, Leuchten, Relief mit Ausgleich < 1), wird **jedes Videobild aus den Rohdaten** gefärbt, das äußere Schlüsselbild mit `scaled_for_pixels(r)` (r = 2·2^−f), das innere mit 2r. Die Breiten sind damit in jedem Videobild genau so viele Videopixel wie in der Ansicht eingestellt. Dafür reicht die GPU-Färbung aus §2; ohne GPU kostet es die CPU-Zeit aus §2. Einstellung `VideoSettings::calm_effects` (Standard an).

**Verfahren P8** (`--videoruhe`, Seepferdchental 2^33,2/2^34,2, 2560 × 1440, Blöcke 8 × 8, Mittel / 95 %):

| Färbung | bisher (Maßstab fest 2) | je Videobild (2 / 4) |
|---|---:|---:|
| Kupfer ohne Relief (Grundlinie) | 2,59 / 10 | 2,59 / 10 |
| Kupfer-Relief Ausgleich 0 | 7,62 / 23 | **3,60 / 14** |
| Kupfer-Relief Ausgleich 0,3 | 8,00 / 23 | **3,63 / 15** |
| Kupfer-Relief Ausgleich 0,6 | 7,42 / 20 | **3,68 / 15** |
| Kupfer-Relief Ausgleich 1 (Standard) | 3,54 / 14 | 3,54 / 14 (unverändert, maßstabsfrei) |
| **Neon-Filament** | **12,67 / 29** (Helligkeit 108 → 94) | **0,67 / 2** (108 → 109) |
| Höhenlinien | 2,80 / 11 | 2,80 / 11 |

**Ganzes Videobild am Wechsel** (`calm_glow_at_keyframe_switch`: dasselbe Videobild 1280 × 720 kurz vor dem Wechsel aus Schlüsselbild j, j+1 und danach aus j+1, j+2; Engine-Rohdaten mit Distanzschätzung, Blöcke 8 × 8, Mittel / 95 %):

| Färbung | bisher | je Videobild |
|---|---:|---:|
| Kupfer ohne Relief (Grundlinie) | 0,57 / 4 | 0,57 / 4 |
| Kupfer-Relief Ausgleich 1 | 0,79 / 5 | 0,79 / 5 |
| Kupfer-Relief Ausgleich 0 | 2,08 / 11 | **0,80 / 5** |
| **Neon-Filament** | **3,71 / 18** | **0,17 / 1** |
| Kantenbetonung 1,5 px | 2,20 / 16 | **0,31 / 2** |
| Höhenlinien | 0,64 / 4 | 0,64 / 4 |

Leuchten und Kanten liegen jetzt unter der Grundlinie, das Relief mit Ausgleich < 1 auf ihr: kein Pumpen mehr.

## 4. Skript-Aktion `export` (Befund P4-C1)

- **Vorher:** Die Aktion öffnete den Dialog „Bild speichern“, der die gespeicherten Werte zeigte (Standard 4K mit 2× Glättung); „Erneut versuchen“ im Dialog nahm diese Werte. Die Frist war fest 110 s.
- **Jetzt:** Größe (`resolution` oder `width` + `height`) und `supersample` kommen nur aus der Aktion (`Export::start_sized`), das Protokoll nennt sie („Export 800 × 450, Kantenglättung 2×“); der Dialog wird nicht geöffnet (ein offener Export-Dialog wird geschlossen); `timeout_ms` setzt die Frist für `wait`.
- Geprüft im Skript `video2.json` (eigener Ordner): Export 800 × 450 mit 2× Glättung in 0,2 s, Dialog bleibt zu.

## 5. Oberfläche (Skript `video2.json`, Bildschirmfotos und Videobilder angesehen)

- Seepferdchental 10⁸ mit Stil „Neon-Filament“: Video-Dialog zeigt den Hinweis „Leuchten, Kanten und Relief werden für jedes Videobild im passenden Maßstab gefärbt“. Zwei 480p-PNG-Folgen (mit und ohne Farbanimation) mit Färbung je Videobild auf der GPU (180 Videobilder, Färben + Auslesen ≈ 18 ms je Bild), Videobilder ohne Nähte.
- 10⁹⁷, Stil „Kupfer-Relief“ (maßstabsfrei, also ruhige Farben wie bisher), 1080p-MP4 3 s ab 10^95,5: Ringe automatisch an (2 Zwischenringe, 15,8 % weniger Pixel im Mittel), 15 s gesamt; Mitte eines Videobilds 1:1 ohne sichtbare Ringe.

## 6. Qualität

| Prüfung | Ergebnis |
|---|---|
| `cargo test --workspace --release` | 361 bestanden, 0 fehlgeschlagen, 78 ignoriert (lange Messungen) |
| `cargo clippy --workspace --all-targets` | 0 Warnungen in den Dateien dieses Pakets (übrige Warnungen in fz-core `hp_lyap.rs`, `rotfold.rs` und fz-gpu `tests/gpu/cpu_ref.rs` anderer Pakete) |
| `cargo deny check licenses bans sources` | ok (keine neue Abhängigkeit; fz-video nutzt jetzt das Workspace-Crate fz-gpu) |
| `cargo build --release --workspace` | ok |
| Tests neu | `ring.rs` (Geometrie für alle Videogrößen, Quelle = nächster Abtastpunkt, Füllen), `assemble.rs` (Ausschnitt bitgleich), `job.rs` (`ring_keyframes_match_full_keyframes_outside_the_filled_rings`, vorwärts/rückwärts), `gpu_color.rs` (GPU = CPU) |

## 7. Offen

- Ringe für kleine Schlüsselbilder auf der GPU bräuchten einen Durchgang mit Pixelmaske (Kernänderung) statt fünf Rechtecken; dann wären auch 240p–720p 15–18 % schneller.
- Färbung je Videobild: Mip-Stufen und Zusammensetzen laufen noch auf der CPU; ganz auf der GPU (Zusammensetzen als Shader) bliebe nur das Auslesen des Videobilds.
- Auf der CPU (ohne GPU) kostet die Färbung je Videobild bei Leuchten/Kanten ≈ 0,1 s je 720p-Bild (vorher fiel sie nur bei Farbanimation an).
- Stripe-Färbung im Video weiterhin ohne Zusatzkanal (wie vor V2).
