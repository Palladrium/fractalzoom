# Spezifikation: Färbung

- **Stand:** 2026-12-04 (Färbung V2, Paket P8, Entwurf: [entwurf/faerbung-v2.md](../entwurf/faerbung-v2.md))
- **Referenzimplementierung:** [`crates/fz-color/src/lib.rs`](../../crates/fz-color/src/lib.rs) und [`shade.rs`](../../crates/fz-color/src/shade.rs)
  - Bei Widerspruch gilt der Code.
  - Der GPU-Färbe-Shader in `fz-gpu` (`wgsl/color.wgsl`) muss dasselbe liefern, mit höchstens ±1 Abweichung pro Kanal (Ausnahmen in §4).
- **Ausgeschlossen:** Feldlinien- und Winkelfärbung (Argument des End-z). Grund sind die US-Patente 7,805,481 und 8,484,264, siehe [K4](../messungen/k4-lizenzen.md), Abschnitt 9.4. Das Relief (§3.5) nutzt nur den Gradienten der glatten Iterationszahl, nicht `arg z`. Die Stripe-Färbung (§3.8, P5) ist eine andere, veröffentlichte Technik (Mittel einer Winkelfunktion über die Iterationen, Härkönen 2007); Bewertung in [herleitung/stripe.md](../herleitung/stripe.md) §5, vor einer Veröffentlichung fachkundig prüfen lassen.

## 1. Eingaben

- **Rohbild:** `RawPixel { n, frac, de, flags }`, siehe [`types.rs`](../../crates/fz-core/src/types.rs). `ν = n + frac` ist die glatte Iterationszahl.
- **Parameter `Coloring`:**
  - Verlauf (zyklisch, Farbpunkte in sRGB; zwei Punkte an derselben Position = Sprung);
  - Transfer: Linear, Wurzel, Logarithmisch oder Histogramm;
  - `density` (Dichte) und `offset` (Phase);
  - Innenfarbe;
  - `edge_width` (Kantenbetonung über die Distanzschätzung);
  - `newton_shading`.
- **Seit V2,** alle mit `serde(default)`, alte Dateien laden unverändert:
  - `cycle`: exakter Iterationsmodus;
  - `bands`: Kantenhärte, Stufen, Trennlinien;
  - `rules`: Iterationsregeln, höchstens 16 aktive;
  - `relief`;
  - `glow`;
  - `post`: Belichtung, Kontrast, Sättigung, Gamma;
  - `palette_filter`: Farbglättung, Standard an, auch für alte Dateien.
  - `stripe`: Stripe-Färbung (P5, §3.8), Standard aus.
  - `lyapunov_chaos`: Lyapunov-Chaos mit gedämpftem Verlauf (§2, Tabelle „Andere Pixelarten“), Standard an. Fehlt das Feld in einer älteren Datei, gilt an.

  Grenzen siehe `Coloring::sanitize_v2`.

## 2. Ablauf

1. **Farbtabelle (LUT):** 1024 Einträge, auf der CPU gebaut (`Coloring::lut`).
   - Die Farbpunkte werden stabil sortiert. Der Verlauf ist zyklisch, das heißt nach dem letzten Punkt folgt der erste bei `pos + 1`.
   - Interpoliert wird in **Oklab**. Bänder (§3.2) werden in die Tabelle eingerechnet.
   - Die GPU bekommt die fertige Tabelle und ihre Präfixsummen in linearem Licht.
2. **Bildstatistik:** pro Bild, über entkommene Pixel.
   - `n_min` ist die kleinste Iterationszahl.
   - `v = (n − n_min) + frac`, wobei `v` nie negativ wird.
   - `u_max = ln(1 + v_max)` mit `v_max = max_n − n_min + 1`.
   - Histogramm mit 4096 Klassen über `u = ln(1 + v)`: Klasse `k = min(4095, ⌊u/u_max · 4096⌋)`.
   - Daraus `cdf[k]` als exklusive Präfixsumme, normiert, und `pdf[k]` als Anteil der Klasse.
3. **Abbildung entkommener Pixel auf `t`:**

   | Transfer | t | dt/dv (für §3.3) |
   |---|---|---|
   | Linear | `v · density / 64` | `density / 64` |
   | Wurzel | `√v · density / 8` | `density / (16 √max(v, ¼))` |
   | Logarithmisch | `ln(1 + v) · density / 2` | `density / (2 (1 + v))` |
   | Histogramm | `(cdf[k] + pdf[k] · (x − k)) · density` mit `x = u/u_max · 4096` | `pdf(x) · density · 4096 / (u_max (1 + v))`, `pdf` linear zwischen den Klassenmitten |
   | **Iterationsmodus** (`cycle.enabled`) | `(ν − start) / period` (§3.1) | `1 / period` |

   Danach `t ← t + offset`. Farbe = Verlauf an `t`, über den Fußabdruck gefiltert (§3.3). Ohne Fußabdruck gilt `LUT[⌊frac(t) · 1024⌋]`.
4. **Andere Pixelarten:**

   | Pixel | Farbe |
   |---|---|
   | Innenpunkt | Innenfarbe |
   | Konvergiert (Newton) | Basis `LUT[offset + k · 0.618034 + density · ln(1 + v)/u_max]` (Änderung 2026-12-04b: der Farbton wandert mit der Schrittzahl, sonst bleiben Formeln mit nur einem Attraktor wie Nova einfarbig) (Goldener Schnitt trennt die Wurzeln farblich, ohne ihre Zahl zu kennen), in linearem Licht mal `exp(−newton_shading · v_s · 0.05)` mit `v = (n − n_min) + frac` (wie bei entkommenen Pixeln; `n_min` über entkommene und konvergierte Pixel) und `v_s = v · min(1, 32 / max(n_min, 1))`. Änderung 2026-12-04: Vorher galt `v = n + frac`, damit wurden Formeln mit vielen Schritten (Nova) fast schwarz. Änderung 2026-12-06 (V2-QA): Brauchen alle Pixel viele Schritte (`n_min > 32`, z. B. Nova-Minibrots in 10³⁰ mit n ≈ 6·10⁴ … 2·10⁵), zählt `v` relativ zu `n_min`; sonst wäre das Bild schwarz. Für `n_min ≤ 32` bitgleich wie bisher. |
   | Lyapunov, λ < 0 | `LUT[√(−λ) · density · 0.5 + offset]` |
   | Lyapunov, λ ≥ 0 (Chaos) | `f = clamp(1 − λ, 0.25, 1)`; Innenfarbe in linearem Licht mal `f`. Mit **„Chaos färben“** (`lyapunov_chaos`, Standard an, seit 2026-12-06) dazu `0.45 · f · LUT[√λ · density · 0.25 + offset + 0.5]` (Gegenseite des Verlaufs, halbe Steigung): Chaosgebiete zeigen ihre Struktur statt schwarz zu sein (tiefe Lyapunov-Orte liegen fast ganz im Chaos). Aus = Verhalten bis V2-QA. |
   | Noch nicht berechnet (`PENDING`) | transparent `(0, 0, 0, 0)` |

5. **Kantenbetonung:** Gilt, wenn `edge_width > 0` ist, `DE_VALID` gesetzt ist und das Pixel nicht innen liegt. Die Farbe wird in linearem Licht mit `√clamp(de / edge_width, 0, 1)` multipliziert.
6. **Supersampling:**
   - Jedes Teilpixel wird vollständig gefärbt (alle Stufen aus §3), dann in **linearem Licht** gemittelt und zurück nach sRGB umgerechnet (`downsample_rgba8`).
   - Größen in Bildpixeln werden vorher mit `Coloring::scaled_for_pixels(f)` umgerechnet: `edge_width · f`, `glow.width · f`, `relief.height · f^(1 − balance)`.
7. **Reihenfolge je Pixel:**
   1. Grundfarbe (Nr. 3 und 4);
   2. bei Flächenpixeln (entkommen oder konvergiert): Iterationsregeln (§3.4), dann Relief (§3.5);
   3. Kantenbetonung (Nr. 5);
   4. Leuchten (§3.6, Flächenpixel);
   5. Nachbearbeitung (§3.7);
   6. sRGB8.

   Gerechnet wird durchgehend in linearem Licht (f32). Gerundet wird nur am Ende.

## 3. Färbung V2

### 3.1 Nachbarschaft, Gradient, Iterationsmodus

- **Gradient** `g = (∂ν/∂x, ∂ν/∂y)`, in Iterationen je Rechenpixel (y nach unten), aus dem 3×3-Fenster (`gradient_at`):
  - **Gültige Nachbarn:** nur Pixel derselben Klasse. Entkommen mit entkommen, konvergiert nur mit gleicher Wurzel; nicht berechnet, innen und Lyapunov zählen nicht.
  - **Werte:** relativ zur Mitte, exakt als `(n_q − n_c)` (Zweierkomplement) + `(frac_q − frac_c)`.
  - **Je Zeile** (für `∂x`) bzw. Spalte (für `∂y`), in dieser Reihenfolge:
    - beide Seiten gültig: `(b − a)/2`;
    - sonst rechts/unten mit Mitte: `b − m`;
    - sonst links/oben mit Mitte: `m − a`;
    - sonst entfällt die Zeile.
  - **Gewichte:** 1-2-1, normiert auf die Summe der verwendeten Gewichte.
  - **Betrag** `m = |g|`.
  - Nur wenn eine Stufe den Gradienten braucht, also Farbglättung, Relief, Leuchten oder mindestens eine Regel; sonst gilt `g = 0`.
- **Distanz ohne `DE_VALID`:** `d = log₂ e / m`, in Rechenpixeln. Gemessen: Median von `de · m` = 1,443.
- **Iterationsmodus:**
  - `d = n − s_int` als i32 (Zweierkomplement), zerlegt in `hi = d >> 16`, `mid = (d >> 8) & 255`, `lo = d & 255`.
  - `t = fract(hi · c16) + fract(mid · c8) + (lo + (frac − s_frac)) · inv_p`.
  - Die Konstanten rechnet die CPU in f64: `c16 = frac(65536/P)`, `c8 = frac(256/P)`, `inv_p = 1/P`. Dazu `start = s_int + s_frac`.
  - `period` liegt in `[0,05; 10⁹]`.

### 3.2 Bänder (LUT)

- **Kantenhärte `h`:** Mischfaktor zwischen zwei Punkten `f' = clamp((f − ½)/(1 − h) + ½, 0, 1)`; ab `h ≥ 0,999` ein Sprung bei `f = ½`.
- **Stufen `N` (1..256):**
  - Eintrag `i` gehört zur Stufe `j = ⌊i · N / 1024⌋`.
  - Er bekommt die Farbe des Verlaufs bei `(j + ½)/N`, mit Kantenhärte.
- **Trennlinien:**
  - Kanten liegen an `j/N`, ohne Stufen an den Farbpunkten, und werden zyklisch fortgesetzt.
  - Breite `line_width` (Anteil eines Durchlaufs). `Deckung` ist der Anteil des Eintrags `[i, i+1)/1024`, den Linien bedecken.
  - Der Eintrag wird in linearem Licht mit `1 − lines · Deckung` multipliziert.

### 3.3 Farbglättung

- **Fußabdruck:** `fw = |dt/dν| · m`, in Farbdurchläufen je Rechenpixel, mit `dt/dν` aus Tabelle §2.3. Nur bei `palette_filter`, sonst 0.
- **Ablauf** mit `span = fw · 1024`:
  - `span ≤ 1` oder NaN: der nächste Eintrag (wie V1);
  - `span ≥ 1024`: der Mittelwert der ganzen LUT;
  - sonst das Mittel der stückweise konstanten LUT über `[τ − span/2, τ + span/2]` mit `τ = frac(t) · 1024`, über die Präfixsummen `P[i] = Σ_{j<i} lin(LUT[j])`. Die Stammfunktion ist zyklisch fortgesetzt: `S(u) = ⌊u/1024⌋ · P[1024] + P[⌊u⌋] + (u − ⌊u⌋) · lin(LUT[⌊u⌋])` für `u ∈ [−1024, 2048)`.

### 3.4 Iterationsregeln

- **Geltung:** Aktive Regeln (`enabled`), höchstens 16, der Reihe nach, auf Flächenpixel.
- **Deckung `c ∈ [0,1]`** mit halber Fußabdruckbreite `h = m/2 + soft/2` (in Iterationen), über `x_a = (n − a_int) + (frac − a_frac)` mit `von = a`.
  - Hilfsfunktion `über(x) = clamp((x + h)/(2h), 0, 1)`; für `h = 0` gilt `[x ≥ 0]`.
  - Die Deckung je Art:

    | Art | Deckung |
    |---|---|
    | Bereich | `clamp(über(x_a) − über(x_b), 0, 1)` |
    | Unter | `1 − über(x_a)` |
    | Ab | `über(x_a)` |
    | Wiederkehrend | `y = ((n − a_int) mod K) + (frac − a_frac)` (Rest ganzzahlig, nicht negativ), `F(u) = ⌊u/K⌋ · W + min(u − ⌊u/K⌋ · K, W)`, `c = clamp((F(y+h) − F(y−h))/(2h))`; für `h = 0` gilt `[y mod K < W]` |

- **Mischen:** In linearem Licht, `lin ← lin + (Farbe − lin) · c · Deckkraft`.

### 3.5 Relief

- **Steigung:** `s = height · m^(1 − balance)` mit `m > 0`; für `m = 0` entfällt das Relief.
- **Richtung:** `ux = gx/m`, `uy = −gy/m`, `inv = 1/√(1 + s²)`.
- **Licht:** `L = (cos e · cos a, cos e · sin a, sin e)` aus Azimut `a` und Lichthöhe `e`. Halbvektor `H = normiert(L + (0,0,1))`.
- **Formeln:**
  - `N·L = (L_z − s (ux L_x + uy L_y)) · inv`, `diff = max(N·L, 0)/L_z`, `Schatten = 1 + strength (diff − 1)`;
  - `N·H` entsprechend, `Glanz = gloss · max(N·H, 0)^shininess`;
  - `mx = max(r, g, b, 10⁻⁴)`, `Glanzfarbe = (1 − metal) + metal · lin/mx`;
  - `lin ← lin · Schatten + Glanz · Glanzfarbe`.
- **Aktiv,** wenn `strength > 0` oder `gloss > 0`.

### 3.6 Leuchten

- **Distanz:** `d = de` bei `DE_VALID`, sonst `log₂ e / m`, sonst 10³⁰.
- **Formel:** `q = max(d, 0) / width`, `I = 1/(1 + q)²`, `lin ← lin · ((1 − strength) + strength · I) + core · I²`.
- **Aktiv,** wenn `strength > 0` oder `core > 0`.

### 3.7 Nachbearbeitung

Aktiv, wenn nicht neutral (0, 1, 1, 1). Die Schritte in dieser Reihenfolge:

1. **Belichtung:** `lin ← lin · 2^exposure`.
2. **Kontrast** (bei `c ≠ 1`): je Kanal `x = sRGB(clamp(lin))`. Für `x ∈ (0,1)` gilt `x ← x^c / (x^c + (1−x)^c)`, sonst 0 bzw. 1. Danach zurück nach linear.
3. **Sättigung:** `Y = 0,2126 r + 0,7152 g + 0,0722 b`, `lin ← max(Y + (lin − Y) · saturation, 0)`.
4. **Gamma:** `lin ← lin^(1/gamma)` für `lin > 0`.

### 3.8 Stripe-Färbung (P5, seit 2026-12-06)

Muster aus der Richtung der Bahn (Stripe Average nach J. Härkönen 2007). Herleitung und Messungen: [herleitung/stripe.md](../herleitung/stripe.md); Patentbewertung dort §5.

- **Rohwert** `stripe ∈ [0, 1]` im Zusatzkanal `RawAux` (parallel zum Rohbild, 8 Byte je Pixel), nur auf dem Deep-Weg der Formeln K1/K2 (Mandelbrot, Potenzen, Tricorn, Burning Ship und die anderen Betragsformeln; Parameterebene in jeder Tiefe, Julia-Modus unterhalb der f32-Grenze). Sonst gibt es keinen Zusatzkanal und die Stripe-Färbung wirkt nicht.
- **Rechnung** (Teil der Rohdaten, Änderung rechnet neu): `t(z) = ½ + ½·sin(s·arg z)` mit Streifendichte `s = streak_density` (1–16); gleitender Mittelwert `S_n = (1 − α)·S_{n−1} + α·t(z_n)`, `α = 2^-k` mit `k = smoothing_log2` (Standard 4), normiert mit `1 − (1 − α)^n`; `k = 0` ist das klassische Mittel über alle Iterationen. Geglättet mit `frac`: `A = frac·A_n + (1 − frac)·A_{n−1}`. Innenpixel 0. BLA-Sprünge über Präfixsummen entlang der Referenz.
- **Färbung** (ohne Neurechnung, nur entkommene Pixel, an Stelle der Grundfarbe in §2 Nr. 3), `w = weight` in `[0, 1]`, 0 = aus:
  - **Verlauf** (`mode = Gradient`): `t ← (1 − w)·t₀ + w·(stripe·palette_density + palette_offset) + offset`; der Fußabdruck der Farbglättung (§3.3) wird mit `1 − w` gewichtet.
  - **Helligkeit** (`mode = Brightness`): Farbe an `t₀ + offset`, in linearem Licht mal `1 − w + w·stripe`.
- **Danach** wie gehabt: Iterationsregeln, Relief, Kante, Leuchten, Nachbearbeitung.
- **Vorlage:** Look „Seidenstreifen“ (`streifen-seide`).
- **Video** (seit 2026-12-06, V2-QA): Die Schlüsselbilder bringen ihren Zusatzkanal mit (`ImageResult::aux`), die Zwischenringe übernehmen ihn aus denselben tieferen Bildern wie die Rohwerte (innen gewordene Pixel 0), gefärbt wird auf GPU (`VideoColorizer`, hochgeladener Zusatzkanal) bzw. CPU wie in der Ansicht. Vorher fehlte Stripe im Video. Test `stripe_channel_reaches_the_video_frames`, GPU = CPU in `gpu_color`.

## 4. Gleichheit CPU ↔ GPU

- **Gemeinsame Konstanten:** Abgeleitete Konstanten (`Consts`, `RulePrep`, Präfixsummen, Lichtvektoren) rechnet die CPU einmal und gibt sie unverändert an die GPU.
- **Regel:** ±1 je Kanal.
- **Ausnahmen** (Test `t_color::colorize_matches_cpu_reference`), weil `ln`/`sqrt`/`pow` auf der GPU nicht bitgleich sind:
  - Kippt ein LUT-Index an einer Klassengrenze, sind bis 2 erlaubt, in höchstens 0,05 % der Kanäle.
  - Bei LUTs mit harten Kanten (Stufen, Linien, Sprünge): höchstens 1 % der Kanäle über 1 und 0,02 % über 4.
- **Stripe** (§3.8): Färbung mit denselben Rohdaten wie ohne Stripe (gleich viele Kippstellen, Test `t_interior::stripe_gpu_matches_cpu`). Der Rohwert selbst ist zwischen GPU und CPU nicht bitgleich (f32 bzw. double-float auf der GPU): mittlere Abweichung ≤ 1,2·10⁻⁴.
- **Video (Färbung je Videobild, seit 2026-12-06):** `fz_gpu::VideoColorizer` färbt Rohbilder von Schlüsselbildern mit fester Statistik (`n_min`, `u_max`, Histogramm aus der Farbvorschau des Videos), der Quantil-Abbildung „Gleichmäßig“ (Konstanten je Abschnitt in f64 vorab, `t = frac(base + (v − q) · kslope)`) und Ausschnitten. Gleich `fz_video::colors::VideoColors` nach derselben Regel (Test `fz-video/tests/gpu_color.rs`: höchstens 0,0008 % der Kanäle mit 2–3).

## 5. Ausgabe

RGBA8 mit sRGB-kodierten Werten, Alpha 255. Das Anzeigebild für egui hat das Format `Rgba8Unorm` und enthält ebenfalls sRGB-kodierte Werte.
