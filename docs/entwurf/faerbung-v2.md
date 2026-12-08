# Entwurf: Färbung V2 – Relief, Glanz, Leuchten, Bänder, Iterationsregeln (P8)

- **Stand:** 2026-12-04
- **Paket:** P8 „Bildqualität der Färbung (Relief, Glanz, Kontrast)“, siehe [Roadmap V2](../roadmap-v2.md)
- **Auftrag:** Der Nutzer zeigte den YouTube-Kanal *Maths Town* (Kalles Fraktaler, z. B. „Eye of the Universe (e1091)“, „The Edge of Infinity (e2011)“): *„Wie kriegt er diese Qualität an Kontrast, Schattierung, Farben hin? Unser Programm soll das auch können.“* Nachtrag: *„Maths Town macht z. B. manche Iterationen schwarz. Unser Farbsetting muss also manuelle Einstellungen zulassen, um Iteration, Farbe, Schritte, Sprünge zuzulassen.“*
- **Verbindlich:** [spec/faerbung.md](../spec/faerbung.md) §3 (Regeln), Referenzcode [`fz-color/src/shade.rs`](../../crates/fz-color/src/shade.rs)
- **Vergleichsbilder:** [faerbung-v2/](faerbung-v2/)

## 1. Ergebnis in Kürze

1. **Wie der Look entsteht:** Maths Town färbt die rohen Iterationsdaten von Kalles Fraktaler in einem eigenen After-Effects-Plug-in (KFMovieMaker). Den Eindruck machen drei Dinge:
   - **Hangschattierung („Slopes“):** Die glatte Iterationszahl wird als Höhenfeld beleuchtet. Das Plug-in bietet „Standard“ und „Angle Only (ignores distance for more dramatic lighting)“.
   - **Dichte, stufige Paletten:** zum Beispiel „Log Steps“ und Paletten mit harten Wechseln, dazu Farbbänder bei bestimmten Iterationen.
   - **Sauberes Supersampling.**

   Alles davon geht ohne Neuberechnung, nur aus den Rohdaten (Abschnitt 2).
2. **Umgesetzt** (CPU-Referenz und GPU, gleiche Ergebnisse, live). Alles kommt **ohne Änderung der Rohdaten** aus: Die Färbung liest die 3×3-Nachbarschaft und bildet daraus den Gradienten der glatten Iterationszahl.
   - Relief mit Glanz und Metall;
   - Leuchtfäden über die Distanz;
   - Sprünge, Kantenhärte, Stufen und Trennlinien im Verlauf;
   - Farbglättung gegen Farbrauschen;
   - exakter Iterationsmodus;
   - Iterationsregeln (Bereich, unter, ab, wiederkehrendes Band);
   - Belichtung, Kontrast, Sättigung und Gamma;
   - 6 Stile.
3. **Kosten:** 1080p färben auf der RTX 3060 in **0,8–1,4 ms** (vorher 0,8 ms). Die CPU-Referenz braucht für 3,7 Mpx etwa 130–210 ms (Export-Kacheln).
4. **Video:** Effekte in Bildpixeln (Leuchtweite, Kanten, Relief mit Tiefenausgleich < 1) springen beim Schlüsselbildwechsel. Gemessen ist das in Abschnitt 5. Deshalb ist der Standard für das Relief der **Tiefenausgleich 1 („nur Richtung“)**: Er ist maßstabsfrei und bleibt im Video ruhig. Für das Leuchten braucht `fz-video` eine Mehrfachfärbung der Schlüsselbilder (offener Punkt O2).

## 2. Recherche: Wie die besten Tiefzoom-Videos aussehen

Quellen stehen in Abschnitt 13. Gelesen wurden nur Dokumentation, Handbücher, Wiki- und Blogseiten, kein Quellcode von GPL-/AGPL-Programmen (Clean Room, Abschnitt 13).

| Eindruck im Video | Technik (öffentliche Beschreibung) | Hier |
|---|---|---|
| Plastisches Relief, Kupfer- oder Metallglanz, tiefe dunkle Falten | **Slopes:** Neigung aus Differenzen der glatten Iterationszahl benachbarter Pixel (oder aus der gerichteten Distanzschätzung, normiert auf den Pixelabstand). Seit KF 2.15.1 „unabhängig von Zoomtiefe und Iterationszahl“ [S7, S9]. KFMovieMaker: „Standard“ und „Angle Only“ mit Depth, Strength, Angle [S2]. Chéritat: Normalenkarte mit Lichtvektor und Höhenfaktor [S10]. | §3.6 Relief |
| Dichte Farbe, harte schwarz-weiße oder pastellfarbene Bänder | Paletten aus vielen Schlüsselfarben, „Iteration Division“, „Log Steps“ (gestufte Bänder über eine Log-Funktion), zwei Stufensätze überblendet („12 Dimensions“) [S2, S3, S7] | §3.2 Bänder, §3.4 Iterationsmodus, §3.5 Regeln |
| Feine helle Fäden auf Schwarz | Distanzschätzung: Farbe als Funktion von `d / Pixelgröße` [S10, S12] | §3.7 Leuchten |
| Satte, leuchtende Paletten | Paletten in HSB, „Infinite Waves“ [S7]; Nachbearbeitung im Videoschnitt | §3.8, Stile |
| Saubere Kanten in 4K/8K | Supersampling × Zielgröße, Jitter, Verkleinerung in linearem Licht, Dithering [S7]; zoomasm: 16 Ebenen je Pixel [S14]; Chéritat: 6× Überabtastung [S10] | §3.9 |
| Echtes 3D („The Next Dimension“) | Höhenfeld aus DE oder glatter Iteration, Perspektivkamera, Raymarching [S16]. Zum Verfahren von Maths Town selbst ist nichts veröffentlicht. | §11 Entwurf |

**Prozess von Maths Town** (aus der eigenen Dokumentation [S1, S2, S4–S6]):
- KF berechnet Schlüsselbilder mit Zoomfaktor 2 und schreibt sie als `.kfb` (Iterationsdaten) samt Palette.
- KFMovieMaker färbt **jedes Bild aus den Rohdaten** in After Effects: Farbmethoden, Transferfunktionen, Slopes, „Use Cached Frame“ (zwischen Schlüsselbildern skalieren und überblenden).
- Die Rechenzeiten liegen bei Tagen bis Wochen auf der CPU. „The Edge of Infinity“ (e2011, 4K60) brauchte etwa 2 Wochen, „Dreams“ in 8K etwa 30 Stunden auf 16 Kernen.

Den Supersampling-Faktor nennt Maths Town nicht.

**Unsere Ausgangslage ist dieselbe:**
- Rohdaten `RawPixel {n, frac, de, flags}` mit getrennter Färbung (ADR 001);
- Schlüsselbilder mit Zoomfaktor 2 (ADR 003);
- Mittelung in linearem Licht.

Neu ist nur der Färbe-Schritt.

## 3. Techniken

Alle Formeln stehen in [spec/faerbung.md](../spec/faerbung.md) §3, der Code in `fz-color/src/shade.rs` und `fz-gpu/src/wgsl/color.wgsl`. Er rechnet auf beiden Seiten in derselben Reihenfolge mit f32. Die abgeleiteten Konstanten (`Consts`, `RulePrep`, Präfixsummen) entstehen einmal auf der CPU und gehen unverändert an die GPU.

### 3.1 Nachbarschaft statt neuer Rohdaten

- **Frage aus dem Auftrag:** Nachbarzugriff im Färbe-Schritt oder die Ableitung in den Rohdaten? **Entscheidung: Nachbarzugriff.** Er kostet keine Rechenzeit im Kern und braucht keine Änderung an `RawPixel`, den Kernen oder dem Video. Er geht für **jede** Formel, auch ohne Distanzschätzung (Burning Ship, Newton …).
- **Gradient** `g = (∂ν/∂x, ∂ν/∂y)` der glatten Iterationszahl `ν = n + frac`, in Iterationen je Rechenpixel:
  - Je Zeile bzw. Spalte des 3×3-Fensters zentrale Differenz, gewichtet 1-2-1 (Sobel).
  - Fehlen Nachbarn (Bildrand, Kachelrand, andere Pixelart, noch nicht berechnet), einseitig. Auf glatten Feldern gibt das keine Kachelnähte (Test `color_at_on_tiles_matches_whole_image_for_smooth_fields`).
  - Differenzen werden **exakt** gebildet als `(n_q − n_c)` (ganzzahlig) plus `(frac_q − frac_c)`. So bleiben sie auch bei 17 Mio. Iterationen genau; `n + frac` in f32 hätte dort nur ganze Stellen.
  - Nachbarn sind nur Pixel derselben Klasse: entkommen mit entkommen, konvergiert nur mit derselben Wurzel.
- **Distanz aus dem Gradienten:**
  - Mit dem Green-Potential `G` gilt `ν = −log₂ G + konst.` Unsere Distanzschätzung ist `d = G/|∇G|`. Daraus folgt `|∇ν| = 1/(ln 2 · d)`.
  - Gemessen an fünf Mandelbrot-Szenen mit `DE_VALID`: Median von `de · |∇ν|` = **1,4429–1,4513**, 10–90 % = 1,442–1,50. Die Konstante ist `DE_FROM_GRADIENT = log₂ e`.
  - Die Messung bestätigt nebenbei, dass `n + frac` stetig ist.
  - Leuchtfäden gehen deshalb auch ohne Distanzschätzung.
- **Kosten:** 9 Lesezugriffe je Pixel, im Cache. Gemessen sind es +0,3–0,6 ms bei 1080p.

### 3.2 Verlauf: Sprünge, Kantenhärte, Stufen, Trennlinien

Wirkt nur auf die LUT (1024 Einträge) und kostet je Pixel nichts.

- **Sprung (harter Wechsel):** Zwei Farbpunkte an **derselben Position**. Links davon gilt die Farbe des ersten, ab der Position die des zweiten. Das ging schon in V1, weil die Sortierung stabil ist; jetzt ist es dokumentiert und getestet. Die Oberfläche braucht dafür nur „Sprung hier“, das den Punkt verdoppelt.
- **Kantenhärte** `h ∈ [0,1]`: Der Mischfaktor zwischen zwei Punkten wird zu `f' = clamp((f − ½)/(1 − h) + ½)`. Bei `h = 1` springt die Farbe in der Mitte zwischen zwei Punkten; jeder Punkt bekommt ein einfarbiges Band.
- **Stufen** `N` je Farbdurchlauf: Die LUT wird in `N` Bänder zerlegt, jedes in der Farbe seiner Mitte. Mit logarithmischem Transfer entspricht das den „Log Steps“ von KFMovieMaker.
- **Trennlinien:** dunkle Linien (Stärke 0..1) an den Stufengrenzen, ohne Stufen an den Farbpunkten. Die Breite ist ein Anteil des Farbdurchlaufs. Die Deckung wird je LUT-Eintrag geglättet.

### 3.3 Farbglättung (gegen Farbrauschen)

- **Problem:** In großer Tiefe ändern sich die Farbbänder schneller als ein Pixel. Jedes Pixel bekommt dann eine Zufallsfarbe aus dem Verlauf; das ist das „körnige Rauschen“ aus [v1-stand.md](../v1-stand.md), bekannte Grenze 4.
- **Lösung:**
  - Der Verlauf wird über den **Fußabdruck des Pixels** gemittelt: Kastenfilter der Breite `fw = |dt/dν| · |∇ν|` (Farbdurchläufe je Rechenpixel).
  - Gerechnet wird über die **Präfixsummen** der LUT in linearem Licht: zwei Zugriffe, exakt für die stückweise konstante LUT.
  - `dt/dν` gibt es für jeden Transfer: Linear `D/64`, Wurzel `D/(16√v)`, Log `D/(2(1+v))`, Histogramm `pdf[k]·D·4096/(u_max(1+v))`, Iterationsmodus `1/period`.
- **Wirkung:**
  - Wo Bänder unter einem Pixel liegen, erscheint ihre Mischfarbe (wie bei Mipmapping), statt zu rauschen.
  - Wo sie breiter sind, ändert sich nichts. Unter `fw · 1024 ≤ 1` wird wie in V1 der nächste Eintrag genommen.
  - Wirkt auch bei Stufen, Sprüngen und Trennlinien; sie bleiben bei 1× ohne Treppen.
- **Standard:** an. Alte Dateien bekommen es ebenfalls (`serde(default = true)`): Es ist eine reine Qualitätsverbesserung und ändert breite Bänder nicht.

### 3.4 Exakter Iterationsmodus (Nachtrag des Nutzers)

- **Formel:** `t = (ν − start) / period + offset`, mit der **absoluten** glatten Iterationszahl.
  - „Iterationen je Farbdurchlauf“ (`period`, ≥ 0,05) und „Start-Iteration“ (`start`) werden exakt eingegeben. Er ersetzt Transfer und Dichte.
  - Gleiche Iteration heißt gleiche Farbe, in jedem Bild und jeder Tiefe. Das ist auch ohne Statistik videoruhig.
- **Genauigkeit:** `n − start` wird ganzzahlig in einen 2¹⁶-, einen 2⁸- und einen Restanteil zerlegt: `t = frac(hi · frac(65536/P)) + frac(mid · frac(256/P)) + (lo + frac − s_frac)/P`. Die Konstanten rechnet die CPU in f64.
  - Fehler < 10⁻⁴ Durchläufe bis 3·10⁸ Iterationen (Test `cycle_is_exact_for_huge_iterations`).
  - Zum Vergleich: Maths Town „Eye of the Universe“ hat 17 Mio. Iterationen.
- `Coloring.offset` behält seine Bedeutung (Phase). Die Farbanimation im Video (P1) verschiebt weiter nur `offset`.

### 3.5 Iterationsregeln (Nachtrag des Nutzers: „manche Iterationen schwarz“)

- **Regeltypen:** Liste mit höchstens 16 Regeln, jede einzeln an- und abschaltbar. Sie wirken der Reihe nach, spätere liegen oben. Grundlage ist die absolute glatte Iterationszahl `ν`.

  | Art | Bedingung | Felder |
  |---|---|---|
  | Bereich | `von ≤ ν < bis` | von, bis |
  | Unter Iteration | `ν < von` | von |
  | Ab Iteration | `ν ≥ von` | von |
  | Wiederkehrendes Band | `(ν − von) mod K < W` | von (Phase), K (ganzzahlig ≥ 1), W (0..K) |

  Jede Regel hat außerdem eine Farbe, eine Deckkraft (0..1) und eine weiche Kante (in Iterationen, 0 = hart).
- **Kantenglättung:** Die Deckung ist der Anteil des Fußabdrucks `[ν − h, ν + h]` mit `h = |∇ν|/2 + weich/2`, der die Bedingung erfüllt.
  - Für Bereiche ist das stückweise linear.
  - Beim periodischen Band gibt es eine geschlossene Stammfunktion: `F(u) = ⌊u/K⌋·W + min(u mod K, W)`, die Deckung ist `(F(ν+h) − F(ν−h))/(2h)`.
  - So gibt es auch bei 1× keine Treppen. Wo die Bänder dichter als ein Pixel liegen, ergibt sich der Flächenanteil `W/K` (Test `periodic_band_coverage_is_area_preserving`).
  - Gemischt wird in linearem Licht.
- **Genauigkeit:** `ν − von` wird wie in §3.4 ganzzahlig über `n` gebildet, `(n − von) mod K` ganzzahlig.
- **Wirkung:** auf entkommene und konvergierte Pixel, vor dem Relief. Farbige Bänder werden also mit beleuchtet, schwarze bleiben schwarz.

### 3.6 Relief (Hangschattierung)

- **Höhenfeld:**
  - Die Höhe steigt mit `ν`, zum Fraktal hin. Steigung `s = Höhe · m^(1−a)` mit `m = |∇ν|` je Bildpixel und dem Tiefenausgleich `a`.
  - `a = 0`: echtes Höhenfeld. Fern vom Fraktal ist es flach, an den Rändern steil, weil `m ≈ 1,44/d`.
  - `a = 1`: nur die Richtung zählt, gleichmäßige Neigung überall (wie „Angle Only“ von KFMovieMaker).
  - Normale `N = (−s·ĝ, 1)/√(1+s²)` mit `ĝ = g/|g|` (y nach oben gedreht).
- **Licht:** Lichtrichtung (Azimut) und Lichthöhe. Diffus relativ zur flachen Fläche: `diff = max(N·L, 0)/L_z`, `Schatten = 1 + Stärke · (diff − 1)`. Flache Flächen behalten ihre Farbe, zum Licht geneigte werden heller, abgewandte dunkler (bis `1 − Stärke`).
- **Glanz (Blinn-Phong):** `Glanz · max(N·H, 0)^Schärfe` mit dem Halbvektor `H`. Die Glanzfarbe liegt je nach **Metall** zwischen Weiß und der auf Helligkeit 1 gebrachten Oberflächenfarbe. Bei Kupfer glänzt es kupferfarben, ohne weiße „Plastik“-Streifen.
- **Supersampling:** `scaled_for_pixels(f)` multipliziert die Höhe mit `f^(1−a)`. Dann ist die Steigung je **Bildpixel** gleich, egal wie fein gerechnet wird (Test `relief_is_resolution_consistent_with_scaling`). Schattiert wird je Teilpixel; erst danach wird in linearem Licht gemittelt.
- **Tiefe:** Wegen `m ≈ 1,44/d_px` hängt die Steigung nur von der Distanz in Pixeln ab, nicht von der Zoomtiefe. Bei `a = 1` ist sie völlig maßstabsfrei (Abschnitt 5).
- **Konvergente Formeln** (Newton, Nova) bekommen Relief über ihre Schrittzahl. Bei Newton zeigen sich dabei Terrassen, weil `frac` im Rechenkern bei nicht quadratischer Konvergenz abgeschnitten wird (offener Punkt O5).

### 3.7 Leuchten (Leuchtfäden)

- **Distanz:** `d` in Rechenpixeln. Mit `DE_VALID` ist das die Distanzschätzung, sonst `log₂ e / |∇ν|` (§3.1).
- **Formel:**
  - `q = d / Reichweite`, `I = 1/(1+q)²`
  - Helligkeit `(1 − Stärke) + Stärke · I`, dazu ein weißer Kern `Kern · I²`.
  - Stärke 1 heißt: fern vom Fraktal schwarz, nur die Fäden leuchten in der Verlaufsfarbe.
- **Wirkung:** auf entkommene und konvergierte Pixel. Bei Newton leuchten so die Grenzen der Einzugsgebiete.
- **In der Tiefe:** Fast jedes Pixel liegt nahe am Fraktal, darum braucht es Reichweiten von etwa 1 Pixel (Stil „Neon-Filament“: 0,9). Die bestehende Kantenbetonung (`edge_width`) bleibt unverändert.

### 3.8 Nachbearbeitung

Je Pixel, in dieser Reihenfolge, vor dem Supersampling-Mittel:

1. **Belichtung:** `× 2^EV`.
2. **Kontrast:** S-Kurve `x^c/(x^c + (1−x)^c)` auf dem sRGB-kodierten Wert. 0, ½ und 1 bleiben fest, es gibt kein Abschneiden von Schwarz oder Weiß.
3. **Sättigung:** um die Luminanz (Rec. 709), in linearem Licht.
4. **Gamma:** `l^(1/γ)`.

Neutral (0, 1, 1, 1) heißt aus.

Nicht umgesetzt, weil sie die Lage im Gesamtbild brauchen, die bei Export-Kacheln fehlt:
- **Vignette:** braucht die Bildlage.
- **Unscharfmaske:** braucht Nachbarfarben.

Beides gehört später in einen eigenen Schritt nach dem Zusammensetzen (offener Punkt O6).

### 3.9 Supersampling und Kantenglättung

- **Teilpixel:** Jedes Teilpixel wird vollständig gefärbt und schattiert, erst dann in linearem Licht gemittelt (`downsample`, unverändert).
- **Bildpixel-Größen:** Alle in Bildpixeln angegebenen Größen werden mit `Coloring::scaled_for_pixels(f)` umgerechnet: Kantenbreite, Leuchtweite und Reliefhöhe. Das nutzt die Engine (`display::coloring_for_supersample`).
- **Fußabdruck:** Farbglättung und Regelkanten rechnen mit dem Fußabdruck des **Teilpixels**. Supersampling zeigt also mehr Einzelheiten, statt sie vorher wegzumitteln.
- **Empfehlung für Videos und Bilder in Maths-Town-Qualität:** 2×2 bis 4×4 (die Engine kann 1–4). Jitter (zufällige Abtaststellen) wäre eine Erweiterung der Rechenkerne und ist nicht nötig, solange regelmäßig überabgetastet wird.

## 4. Reihenfolge je Pixel

```
PENDING → transparent
Farbe:  Lyapunov | konvergiert (Wurzel, Schrittzahl) | entkommen (t, Fußabdruck → gefilterter Verlauf) | innen
Fläche (entkommen/konvergiert):  Iterationsregeln → Relief (Licht, Glanz, Metall)
Kantenbetonung (DE, wie V1) → Leuchten (Fläche) → Nachbearbeitung → sRGB8
danach (Supersampling): Mittel in linearem Licht
```

## 5. Videoruhe

- **Verfahren:** Im Video (ADR 003) wechselt die Bildmitte beim Übergang zum nächsten Schlüsselbild von Schlüsselbild `j+1` auf `j+2`. Letzteres zeigt dieselbe Gegend doppelt so fein gerechnet. Alles, was in Bildpixeln gemessen wird, ändert sich dort um den Faktor 2.
- **Messung:** Seepferdchental bei Zoom 2^33,2 (A) und 2^34,2 (B), je 2560 × 1440. Gefärbt wird wie im Video (`scaled_for_pixels(2)`, gemeinsame Statistik, Log-Transfer). Verglichen wird die Mitte von A mit B, 2× verkleinert. Die Blöcke von 8 × 8 Bildpixeln entsprechen dem sichtbaren Sprung; einzelne Pixel unterscheiden sich schon durch die feinere Abtastung (Grundlinie). Programm: `cargo run -p fz-color --release --example faerbung_v2 -- <Rohdaten> <Ausgabe> --videoruhe`.

| Färbung | ∣ΔHelligkeit∣ Blöcke 8×8 (0..255), Mittel / 95 % | mittlere Helligkeit A → B |
|---|---|---|
| Kupfer ohne Relief (Grundlinie) | 2,6 / 10 | 104 → 107 |
| Kupfer-Relief, Ausgleich 0 | 7,6 / 23 | 86 → 92 |
| Kupfer-Relief, Ausgleich 0,3 | 8,0 / 23 | 86 → 93 |
| Kupfer-Relief, Ausgleich 0,6 | 7,4 / 20 | 87 → 94 |
| **Kupfer-Relief, Ausgleich 1 (Standard)** | **3,5 / 14** | 82 → 86 |
| Höhenlinien (Relief Ausgleich 1, Regeln) | 2,8 / 11 | 84 → 88 |
| Neon-Filament (Leuchtweite 0,9 px) | 12,7 / 29 | 108 → 94 |

Folgerungen:

1. **Relief mit Ausgleich 1 ist im Video ruhig**, kaum über der Grundlinie. Darum ist 1 der Standard, auch in allen Stilen. Wer Ausgleich < 1 wählt, bekommt im Video ein leichtes Pumpen an jedem Schlüsselbildwechsel. Die Oberfläche sollte das als Hinweis zeigen.
2. **Iterationsregeln, Iterationsmodus, Bänder und Verlauf sind maßstabsfrei**, weil sie nur von `ν` abhängen.
3. **Leuchten (und die alte Kantenbetonung) springen** um den Faktor 2 in der Breite. Die Abhilfe gehört in `fz-video`: Siehe O2.
4. **Bei Video und Histogramm-Transfer** gilt die gemeinsame Statistik der Vorschau (ADR 003). Der Iterationsmodus braucht keine Statistik.

## 6. Stile (`fz_color::presets::looks()`)

| Stil | Inhalt |
|---|---|
| **Kupfer-Relief** | Verlauf „Kupferblech“, Log ×1,5, Relief 0,9 (Licht 135°/35°, Glanz 0,5, Schärfe 40, Metall 0,7), Kontrast 1,1 |
| **Saphir** | Verlauf „Saphir“, Histogramm ×2, Relief 0,7 (Höhe 0,8, Glanz 0,8, Schärfe 60, Metall 0,3), Sättigung 1,15 |
| **Neon-Filament** | Verlauf „Neonfaden“, Log ×0,3, Leuchten 1,0 (Reichweite 0,9 px, Kern 0,2), Kontrast 1,1, Sättigung 1,3 |
| **Konturbänder** | Verlauf „Pastellkontur“, Histogramm ×2, 12 Stufen, Trennlinien 0,9 (1 %), Relief 0,5 |
| **Höhenlinien** | Verlauf „Glut“, Log ×1,5, Regel „jede Iteration eine Linie der Breite 0,12“ (schwarz), Relief 0,6 mit Glanz 0,2 |
| **Schwarze Ringe** | Verlauf „Glut“, Iterationsmodus 48 Iterationen je Durchlauf, Regel „jede 6. Iteration schwarz“ (Breite 1), Relief 0,6 |

Alle Stile haben Relief-Ausgleich 1. Die Verläufe der Stile gibt es auch einzeln (`presets::v2_gradients()`, gefunden über `by_name`): Kupferblech, Saphir, Neonfaden, Pastellkontur, Glut.

## 7. Messungen

**GPU** (RTX 3060, Vulkan, 1920 × 1080, Rohdaten bleiben auf der GPU wie in der Ansicht; einschließlich Statistik-Durchgängen und Tabellenbau auf der CPU von 0,1 ms). Programm: `cargo test -p fz-gpu --release --test gpu bench_colorize -- --ignored --nocapture`.

| Färbung | ms je Bild |
|---|---|
| V1 (ohne Effekte, ohne Farbglättung) | 0,76 |
| Standard (Farbglättung, Histogramm) | 1,42 |
| Kupfer-Relief | 1,07 |
| Saphir (Histogramm) | 1,34 |
| Neon-Filament | 1,13 |
| Konturbänder | 1,16 |
| Schwarze Ringe | 1,15 |

Umfärben bleibt damit live, auch in 4K (etwa 4× so viel, ≈ 5 ms).

**CPU-Referenz** (rayon, alle Kerne, 2560 × 1440): V1 85–105 ms, mit Effekten 130–210 ms. Das betrifft nur Export-Kacheln und den CPU-Modus.

**Gleichheit CPU ↔ GPU** (`t_color::colorize_matches_cpu_reference`):
- **Umfang:** 15 Färbungen × 7 Rohbilder = 105 Fälle (synthetisch mit allen Pixelarten, Nova-artig, Mandelbrot mit DE, Newton, Nova, Lyapunov, Magnet). Getestet werden alle neuen Stufen und alle Stile, auch ein Verlauf mit Sprung.
- **Ergebnis:** In 102 von 105 Fällen max |Δ| ≤ 1, meist 0. Die drei Ausnahmen:
  - Lyapunov mit Nachbearbeitung: max 2, in 2 Kanälen (gekippter LUT-Index).
  - Konturbänder (Histogramm mit harten Linien): max 3. Die geglättete Kante reagiert auf das letzte Bit von `ln`; eine stetige Ableitung des Histogramm-Transfers hat das von 18 auf 3 gesenkt.
  - Lyapunov mit Stufen und Linien: max 36 in 4 Kanälen (2 Pixel von 19 200). Ein um einen Eintrag gekippter Index (GPU-`sqrt` ≠ CPU-`sqrt` im letzten Bit) trifft dort die Nachbarstufe.
- **Toleranz:** Für LUTs mit harten Kanten lässt der Test höchstens 1 % der Kanäle über 1 und 0,02 % über 4 zu, sonst ±1 bzw. 2 (spec §4).

## 8. Vergleichsbilder

Alle Bilder sind 1280 × 720 mit 2×2-Supersampling, aus Rohdaten der echten Engine. Erzeugt mit:
- `cargo run -p fz-engine --release --example faerbung_rohdaten -- <Ordner>` (Rohdaten);
- `cargo run -p fz-color --release --example faerbung_v2 -- <Ordner> <Ausgabe>`.

Die Orte stehen in den `*.txt` daneben.

| Datei | Inhalt |
|---|---|
| [uebersicht.png](faerbung-v2/uebersicht.png) | **Alle Szenen × Stile.** Zeilen: Burning Ship „Armada“, Doppelspirale, tiefes Minibrot (≈ 1e31, Periode 8007), tiefes Muster (≈ 1e28), Newton-Stern, Seepferdchental 1e10, Seepferdchental 1e25. Spalten: V1, Kupfer-Relief, Saphir, Neon-Filament, Konturbänder, Höhenlinien, Schwarze Ringe. |
| [minibrot_tief__v1.png](faerbung-v2/minibrot_tief__v1.png) / [minibrot_tief__kupfer-relief.png](faerbung-v2/minibrot_tief__kupfer-relief.png) | Vorher/nachher an einem tiefen Minibrot |
| [seepferdchen_e10__neon-filament.png](faerbung-v2/seepferdchen_e10__neon-filament.png) | Leuchtfäden auf Schwarz |
| [seepferdchen_e10__hoehenlinien.png](faerbung-v2/seepferdchen_e10__hoehenlinien.png) | Iterationsregel „jede Iteration eine Linie“ mit Relief |
| [muster_tief__schwarze-ringe.png](faerbung-v2/muster_tief__schwarze-ringe.png) | Iterationsmodus und schwarze Iterationen in der Tiefe |
| [doppelspirale__saphir.png](faerbung-v2/doppelspirale__saphir.png) | Saphir: Relief mit Glanz |

Angesehen und beurteilt, auch Ausschnitte 1:1:
- Das Relief ist ohne Rauschen und ohne Treppen; der Glanz ist metallisch statt weißer Streifen.
- Bänder sind ohne Aliasing, auch die harten Stufen.
- Dichte Bereiche werden zur Mischfarbe statt zu Farbrauschen.

Schwächen:
- Bei Newton gibt es Terrassen im Relief (O5).
- Stile mit vielen Farbtönen (Konturbänder) werden in sehr dichten Gegenden zur grauen Mischfarbe. Das ist richtig gemittelt, aber blasser als das Farbrauschen ohne Glättung.

## 9. Bedienelemente für den Tab „Farben“ (umgesetzt 2026-12-05, `fz-app/src/ui_colors.rs`)

**Umgesetzt:**
- **Oben** (für alle): Stil, Farbverlauf (mit „⚡ Sprung“ am gewählten Punkt), Vorlagen (V1-Vorlagen und V2-Verläufe), Verteilung mit „Exakt nach Iterationen“.
- **Darunter einklappbar**, anfangs zu, mit „alle öffnen/schließen“: Bänder und Sprünge (mit Vorschaubalken des Verlaufs samt Bändern), Iterationsregeln, Relief und Glanz, Leuchtfäden, Kanten und Innenfarbe, Helligkeit und Kontrast, Qualität. Ein Status hinter dem Titel („an“, „2 aktiv“) zeigt, welche Gruppe wirkt.
- **Pipette** an jedem Iterationsfeld: Der nächste Klick ins Bild übernimmt `ν = n + frac` (Bildmodus `CanvasMode::PickIteration`).
- **Statuszeile** zeigt unter dem Mauszeiger „Iteration 12.345,67“.
- **Menü** *Farben → Stile*. Für Skripte gibt es `{"do":"menu","name":"Stil:kupfer-relief"}`, außerdem die neuen Skriptaktionen `color_groups` und `screen_wheel`.

Die Tabelle unten ist der Entwurf; die Umsetzung folgt ihm, mit den genannten Ergänzungen.

**Bildschirmfotos** liegen in [messungen/v2-p8-ui/](../messungen/v2-p8-ui/). Sie zeigen dunkles und helles Design, 1280 und 1920 Pixel Breite, 150 % Skalierung, die Iterationsregeln, die Pipette mit Statuszeile und das Menü „Stile“. Erzeugt mit `fractalzoom --script crates/fz-app/scripts/v2-farben.json`.

Geprüft, dass alle Farbeinstellungen überall erhalten bleiben:
- per Skript in `settings.json`, `bookmarks.json` (Meine Fundorte), der Ortsdatei, den PNG-Metadaten und einem Video, dessen Bilder Relief und schwarze Iterationsbänder zeigen;
- per Test `locfile::v2_coloring_survives_location_file_and_png_metadata` (alle V2-Felder abseits der Standardwerte, auch Sprung im Verlauf).

**Grundsätze:**
- Jeder Regler hat zusätzlich ein **Zahlenfeld** (egui `DragValue`), weil Nutzer genaue Einstellungen nachbauen.
- Prozentwerte werden als 0–100 % angezeigt und als 0..1 gespeichert.
- Ein Rechtsklick auf einen Regler setzt den Standardwert.
- Jeder Wert wirkt sofort und ohne Neuberechnung (`engine.set_coloring`).
- Beim Laden ruft `settings::sanitize_coloring` zusätzlich `Coloring::sanitize_v2()` auf.

| Gruppe | Bedienelement | Feld | Bereich | Standard | Hinweis |
|---|---|---|---|---|---|
| **Stil** (oben) | Auswahl „Stil“ + „Übernehmen“ | ganze `Coloring` aus `presets::looks()` | 6 Stile | – | Tooltip = `description`; danach ist alles einzeln änderbar |
| **Verlauf** | Verlaufseditor (wie V1) + Vorlagen inkl. `v2_gradients()` | `gradient` | – | – | neu: Knopf/Kontextmenü **„Sprung hier“** verdoppelt den gewählten Punkt an derselben Position |
| | Kantenhärte | `bands.hardness` | 0–100 % | 0 % | |
| | Stufen | `bands.steps` | 0 (aus), 2–256 | 0 | ganzzahlig |
| | Trennlinien | `bands.lines` | 0–100 % | 0 % | |
| | Linienbreite | `bands.line_width` | 0,05–50 % eines Durchlaufs | 1 % | nur sichtbar, wenn Trennlinien > 0 |
| **Verteilung** | Verteilung (wie V1) | `transfer` | 4 Arten | Log (App) | ausgegraut bei Iterationsmodus |
| | Dichte (wie V1) | `density` | 0,05–64 | 1 | ausgegraut bei Iterationsmodus |
| | Phase (wie V1) | `offset` | 0–1 | 0 | Farbanimation verschiebt diesen Wert |
| | ☐ **Exakt nach Iterationen** | `cycle.enabled` | an/aus | aus | |
| | Iterationen je Farbdurchlauf | `cycle.period` | 0,05–10⁹ | 64 | Zahlenfeld, logarithmischer Regler |
| | Start-Iteration | `cycle.start` | −10⁹–4·10⁹ | 0 | Zahlenfeld; Knopf „= Iteration unter der Maus“ (Pixelinfo `n + frac`) |
| **Iterationsregeln** | Liste, Knopf „+ Regel“ (höchstens 16) | `rules[]` | | leer | je Zeile: ☐ aktiv · Art · Felder · Farbe · Deckkraft · weich · ↑ ↓ ✕ |
| | Art | `kind` | Bereich / Unter Iteration / Ab Iteration / Wiederkehrendes Band | Bereich | `RuleKind::name_de()` |
| | von | `from` | −10⁹–4·10⁹ | 0 | Zahlenfeld, Kommazahlen erlaubt |
| | bis | `to` | wie von | 100 | nur bei Bereich |
| | alle K Iterationen | `every` | 1–10⁹ | 10 | nur bei Band, ganzzahlig |
| | Breite | `width` | 0–K | 1 | nur bei Band |
| | Farbe | `color` | sRGB | Schwarz | Farbwähler |
| | Deckkraft | `opacity` | 0–100 % | 100 % | |
| | Weiche Kante | `soft` | 0–10⁶ Iterationen | 0 | 0 = hart, trotzdem geglättet |
| **Relief** | Stärke | `relief.strength` | 0–100 % | 0 % (aus) | 0 schaltet Relief ab |
| | Höhe | `relief.height` | 0,1–5 | 1 | + ☐ „Umkehren“ (negatives Vorzeichen) |
| | Lichtrichtung | `relief.azimuth` | 0–360° | 135° (links oben) | Kreisregler oder Regler |
| | Lichthöhe | `relief.elevation` | 5–90° | 45° | |
| | Glanz | `relief.gloss` | 0–200 % | 0 % | |
| | Glanzschärfe | `relief.shininess` | 1–512 | 24 | logarithmisch |
| | Metall | `relief.metal` | 0–100 % | 0 % | Glanzfarbe Weiß → Oberflächenfarbe |
| | Tiefenausgleich | `relief.balance` | 0–100 % | 100 % | Tooltip: „100 % = gleichmäßig und ruhig im Video; weniger = Ränder steiler, flache Flächen flacher (Video pumpt leicht)“ |
| **Leuchten** | Stärke | `glow.strength` | 0–100 % | 0 % (aus) | |
| | Reichweite | `glow.width` | 0,1–50 px | 4 px | logarithmisch; Hinweis „in der Tiefe ≈ 1 px“ |
| | Weißer Kern | `glow.core` | 0–400 % | 0 % | |
| **Kanten** (wie V1) | Kantenbetonung, Newton-Schattierung | `edge_width`, `newton_shading` | wie V1 | | |
| **Bild** | Belichtung | `post.exposure` | −4 … +4 Blenden | 0 | |
| | Kontrast | `post.contrast` | 20–500 % | 100 % | |
| | Sättigung | `post.saturation` | 0–300 % | 100 % | |
| | Gamma | `post.gamma` | 0,2–5 | 1 | |
| | Knopf „Bild zurücksetzen“ | `post = Post::default()` | | | |
| **Qualität** | ☑ Farbglättung | `palette_filter` | an/aus | an | Tooltip: „mittelt Farbbänder, die feiner als ein Pixel sind (kein Farbrauschen)“ |

## 10. Einbau in andere Pakete (von P1 umgesetzt, Stand 2026-12-05: Punkte 1–3)

1. **`fz-video/src/colors.rs`** (P1). Die Videofärbung nutzt noch `color_pixel` ohne Nachbarn; Relief, Farbglättung und Leuchten ohne DE fehlen dort deshalb. Zu ändern:
   - `coloring.scaled_for_pixels(edge_scale)` statt `edge_width *= edge_scale`;
   - `let tables = coloring.tables()` (statt `gradient.lut()`, die LUT enthält dann die Bänder);
   - in `colorize` je Pixel `fz_color::color_at_mapped(raw, x, y, &coloring, &tables, &stats, &|p| …)`. Die Abbildung liefert für „Gleichmäßig“ `Some((map.t(v)·scale, Steigung·scale))` mit der Steigung der Quantiltabelle im Abschnitt von `v`, sonst `None`;
   - bei `coloring.cycle.enabled` die Quantilabbildung **nicht** verwenden, weil der Iterationsmodus schon videoruhig ist.

   Das sind etwa 30 Zeilen. Der Test `as_view_matches_fz_color_with_global_stats` vergleicht dann mit `color_at`.
2. **Distanzschätzung für das Leuchten** (`fz-engine/src/view.rs` Z. 98 und 817, `jobs.rs` Z. 312, P1): `c.edge_width > 0.0` durch `c.wants_de()` ersetzen. Ohne diese Änderung schätzt die Färbung die Distanz aus der Nachbarschaft. Das geht gut, ist aber etwas unruhiger.
3. **`fz-app/src/settings.rs`:** In `sanitize_coloring` zusätzlich `c.sanitize_v2()` aufrufen. Skripte können neue Felder schon heute über `Action::Coloring` (JSON) setzen.
4. **Farbanimation im Video** (P1): `offset` je Bild verschieben. Die Bedeutung ist unverändert; mit dem Iterationsmodus wandern die Farben über die Iterationen.

## 11. Entwurf: echtes 3D-Höhenfeld („The Next Dimension“)

Nur Entwurf, nicht umgesetzt.

- **Höhe:** `h(x, y) = H · f(ν)` oder `H · f(d)`.
  - Sinnvoll ist `f = −ln(d/d₀)`, gekappt mit `arctan`: Fäden werden Grate, das Innere wird ein Plateau bei `h_max`.
  - Alternativ die schon gefilterte Farbposition. Wikibooks „Landscapes“ beschreibt Kappung und Glättung [S16].
  - Damit die Landschaft beim Zoomen gleich aussieht, werden Höhen in Einheiten der Bildbreite gemessen (`d/Bildbreite`).
- **Kamera:** Perspektive über dem Rohbild: Höhe `c_z`, Neigung 30–60°, Blickpunkt in der Bildmitte.
- **Darstellung**, zwei Wege:
  - **(a) Raymarching** je Bildpixel durch die Höhenkarte (Rohbild als Textur): Schrittweite aus der Höhe über Grund, Verfeinerung per Bisektion.
  - **(b) Rasterung** als Dreiecksnetz (1 Vertex je Rohpixel, wgpu-Renderpipeline mit Tiefenpuffer). Einfacher und auf der GPU schnell, braucht aber 16 Byte × Pixel als Vertexpuffer.
  - Normale und Licht kommen wie in §3.6 aus dem Gradienten. Dazu kommen Schatten (Strahl zum Licht durch die Höhenkarte) und Nebel mit Entfernung.
- **Rohdaten:** Die Kamera sieht über den Bildrand hinaus. Das Rohbild muss deshalb **größer** gerechnet werden als das Ausgabebild (etwa 1,5–2× je Achse), sonst fehlen Hintergrund und Horizont. Hinten wird pro Bildpixel mehr Fläche sichtbar; dafür braucht es eine Mip-Kette des Rohbilds (Mittel von `ν` reicht nicht wegen Sprüngen; besser min/max je Kachel).
- **Video:** Je Videobild wird neu gerendert (die Kamera bewegt sich). Die Schlüsselbilder liefern Höhenkarten, die wie im 2D-Video ineinander geblendet werden: Die tiefe Karte liegt in der Mitte.
- **Aufwand:** etwa 5–8 Tage für ein Standbild (b) mit Licht und Nebel, etwa 4–6 weitere Tage für Video (Kartenwechsel ohne Springen, Schatten, Tests). Ganz ohne neue Abhängigkeiten.

## 12. Offene Punkte

| Nr. | Punkt | Aufwand |
|---|---|---|
| O1 | ~~Videofärbung mit Nachbarschaft (§10.1) und DE für Leuchten (§10.2)~~ – erledigt (P1, 2026-12-05) | – |
| O2 | ~~**Leuchten und Kanten ruhig im Video**~~ – erledigt (Video-Paket V2, 2026-12-06): jedes Videobild wird im aktuellen Maßstab gefärbt (äußeres Schlüsselbild `r`, inneres `2r` Schlüsselbildpixel je Videopixel), auf der GPU; P8-Maß Neon-Filament 12,7 → 0,7, Relief Ausgleich 0 7,6 → 3,6 ([v2-video-qa.md §3](../messungen/v2-video-qa.md), [engine.md §18.3](../spec/engine.md)) | – |
| O3 | Auflösungsunabhängige Einheiten (Leuchtweite, Kanten bezogen auf 1080p statt auf Bildpixel), damit Vorschau und 4K-Export gleich aussehen. Braucht die Ausgabegröße in `jobs.rs`/`view.rs` | 0,5 Tage |
| O4 | Kacheln mit 1 Pixel Überlappung (`jobs.rs`): heute einseitige Differenzen am Kachelrand. Auf glatten Feldern ist das exakt, an Fäden sind leichte Abweichungen möglich (nicht sichtbar gewesen) | 0,5 Tage |
| O5 | Glatte Schrittzahl bei Konvergenz (`fz-core` und GPU-Kerne): `frac = 1 − log₂(ln d/ln ε)` wird bei Konvergenzordnung ≠ 2 abgeschnitten → Terrassen im Relief bei Newton. Besser über die gemessene Ordnung `log(ln d_n/ln ε)/log(ln d_n/ln d_{n−1})` | 1 Tag |
| O6 | Vignette und Unscharfmaske als eigener Schritt nach dem Zusammensetzen (Bild und Video) | 1 Tag |
| O7 | Texturen und „Infinite Waves“ (Sinuswellen in HSB), Stripe-Average (P3/P5) | je 1–2 Tage |
| O8 | 3D-Höhenfeld (§11) | 9–14 Tage |

## 13. Quellen und Clean Room

**Clean Room:**
- Gelesen wurden nur Dokumentation, Handbuchseiten, Wikis, Blogs und Videobeschreibungen. Kein Quellcode von Kalles Fraktaler, Fraktaler 3, FractalShark, Imagina, zoomasm oder anderer GPL-/AGPL-Programme; keine Paletten oder Dateien daraus.
- Aus der frühen Vorgänger-Analyse (nicht veröffentlicht) wurde nur die Funktionsliste von KF2 verwendet (Abschnitt „Kalles Fraktaler 2“), nicht der Teil zu Fraktaler 3.
- Alle Formeln hier sind selbst hergeleitet: Sobel-Gradient, Höhenfeld-Normale, Blinn-Phong, Präfixsummen-Filter, Stammfunktion der Bänder, Kalibrierung `log₂ e`.

**Patente:** Keine der Techniken nutzt das Argument des End-z (Feldlinien, US-Patente 7,805,481 und 8,484,264, siehe K4). Das Relief verwendet nur den Gradienten der glatten Iterationszahl, also die Normale der Äquipotentiallinien, die Richtung von `∇G`. Den Winkel `arg z_n` verwendet es nicht.

**Abhängigkeiten:** keine neuen Laufzeitabhängigkeiten. `png` und `rayon` sind nur als Entwicklungsabhängigkeit von `fz-color` für das Beispiel dazugekommen; beide gibt es schon im Arbeitsbereich (MIT/Apache).

| Nr. | Quelle |
|---|---|
| S1 | Maths Town: *KFMovieMaker* – https://www.maths.town/after-effects-plugins/kfmoviemaker/ |
| S2 | Maths Town: *KFMovieMaker User Guide* – https://www.maths.town/after-effects-plugins/kfmoviemaker/kfmoviemaker-user-guide/ |
| S3 | Maths Town: *12 Dimensions*, Videobeschreibung (Internet Archive) – https://archive.org/details/youtube-n77SdKI77Y4 |
| S4 | Maths Town: *Dreams* – https://www.maths.town/videos/dreams-video/ |
| S5 | Maths Town: *The Edge of Infinity*, Videobeschreibung (Internet Archive) – https://archive.org/details/youtube-u1pwtSBTnPU |
| S6 | Maths Town: *Eye of the Universe* – https://www.maths.town/videos/eye-of-the-universe-video/ |
| S7 | C. Heiland-Allen: *Kalles Fraktaler 2+ Manual* (Handbuch, kein Code) – https://mathr.co.uk/kf/manual.html |
| S8 | Wikibooks: *Fractals/bumpmaping* – https://en.wikibooks.org/wiki/Fractals/bumpmaping |
| S9 | Wikibooks: *Fractals/kallesfraktaler* (nur Text; verlinkter Code nicht geöffnet) – https://en.wikibooks.org/wiki/Fractals/kallesfraktaler |
| S10 | A. Chéritat: *Mandelbrot set* (Normalenkarte, DE-Färbung, Überabtastung) – https://www.math.univ-toulouse.fr/~cheritat/wiki-draw/index.php/Mandelbrot_set |
| S11 | Ultra Fractal Hilfe: *Slope* – https://www.ultrafractal.com/help/formulas/standard/slope.html |
| S12 | I. Quilez: *Distance to fractals* – https://iquilezles.org/articles/distancefractals/ |
| S13 | I. Quilez: *Smooth iteration count* – https://iquilezles.org/articles/msetsmooth/ |
| S14 | C. Heiland-Allen: *zoomasm* (Dokumentation) – https://mathr.co.uk/zoomasm/ |
| S15 | hpdz.net: *Anti-Aliasing* (nur Suchergebnis gesehen) – https://hpdz.net/TechInfo/AntiAliasing.htm |
| S16 | Wikibooks: *Pictures of Julia and Mandelbrot Sets/Landscapes* – https://en.wikibooks.org/wiki/Pictures_of_Julia_and_Mandelbrot_Sets/Landscapes |

Nicht bestätigt (nicht gefunden):
- der Supersampling-Faktor von Maths Town;
- Angaben zu „The Hardest Trip“, „Saphire“ und „The Next Dimension (MMY3D)“, auch zu dessen 3D-Verfahren.

fractalforums.com war während der Recherche nicht erreichbar.
