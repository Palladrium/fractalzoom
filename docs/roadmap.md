# Roadmap

- **Status:** **freigegeben** vom Nutzer am 2026-12-03. **V1 umgesetzt am 2026-12-04**, Stand je Meilenstein: [v1-stand.md](v1-stand.md).
- **Stand:** 2026-12-03
- **Grundlage:**
  - [Anforderungen A1–A9](anforderungen.md)
  - [ADR 001](entscheidungen/001-grundarchitektur.md), [ADR 002](entscheidungen/002-gpu-zahlentypen-und-dispatch.md) (vorgeschlagen)
  - Messungen [K1](messungen/k1-bignum.md), [K2/K3](messungen/k2k3-gpu.md), [K4](messungen/k4-lizenzen.md), [K5](messungen/k5-bla.md)

## Leitlinien

1. **Früh etwas Benutzbares.** Schon nach M1 gibt es ein Fenster, in dem man zoomen kann. Jeder weitere Meilenstein macht das Programm sichtbar besser.
2. **Erst richtig, dann schnell.** Der CPU-Weg ist die geprüfte Referenz. Jeder schnellere Weg (GPU, SIMD) wird gegen ihn getestet.
3. **Entdecken (A1) ist das Ziel.** Rekordtiefe ist kein Ziel. Wo Aufwand für Tiefe und Aufwand für Erkunden konkurrieren, gewinnt das Erkunden.
4. **Messen statt schätzen.** Jeder Meilenstein hat Abnahmekriterien mit Zahlen.
5. **Durchgehende Regeln:**
   - Lizenzprüfung mit cargo-deny bei jedem Build (R4).
   - Clean Room (R5).
   - GPU-Sicherheit: Kein Dispatch nähert sich der 2-Sekunden-Grenze von Windows (TDR).

## Übersicht

| # | Meilenstein | Ergebnis für den Nutzer | Klärt | Größe |
|---|---|---|---|---|
| M0 | Fundament | – (Projektgerüst, Tests, Lizenzprüfung) | K17 | S |
| M1 | Erster Zoomer (CPU) | Mandelbrot in einem Fenster zoomen, Auflösungen umschalten, PNG speichern | – | M |
| M2 | GPU-Rechenkern | Dasselbe, aber flüssig, auf NVIDIA und AMD | K7, K8 | L |
| M3 | Farbe und Bild | Gradienten-Editor, Live-Umfärben, hochaufgelöste Bilder mit Kantenglättung | K6 | M |
| M4 | Fraktalarten | Auswahl über Vorschaubilder: Multibrot, Burning Ship & Co., Hybride, Julia, Newton, Nova, Magnet, Lyapunov … | K10, K13, K15 | L |
| M5 | Entdecken | Zum nächsten Minibrot springen, Vorschläge in der Nähe, Lesezeichen, Galerie | – | M |
| M6 | Video | Zoomvideos (Exponential Map) als H.264 oder PNG-Folge | K11 | M |
| M7 | Feinschliff und Veröffentlichung | CPU-SIMD, Mindesthardware, Installer, Lizenzhinweise, Hilfe | K9, K12, K16 | M |
| später | Erweiterungen | 3D (Mandelbulb), Formel-Mutator, KI-Ranking, Intel-GPUs, LA | K14 | – |

Größe: S = Tage, M = ein bis zwei Wochen, L = mehrere Wochen (grob, bei Arbeit mit Agenten).

## M0: Fundament

**Ziel:** ein Cargo-Workspace, in den der Code aus den Prototypen geordnet übernommen wird.

**Vorschlag für die Aufteilung:**

| Crate | Inhalt | Herkunft |
|---|---|---|
| `fz-num` | Zahlentypen: floatexp, Double-Float, eigener Festkomma-Bignum | K1 |
| `fz-core` | Formeln (Opcode-IR), Referenzorbit, Periodensuche, Newton, BLA, CPU-Pixelweg | K5 |
| `fz-gpu` | wgpu-Gerät, WGSL-Generator, Kernel, Scheduler mit Iterationsbudget | K2/K3 |
| `fz-color` | Rohdatenformat, Oklab-Gradienten, Färbe-Shader | neu |
| `fz-video` | Exponential Map, Zusammensetzen, Encoder | neu |
| `fz-app` | egui-Oberfläche | neu |

**Aufgaben:**
- Testszenen als Dateien: Koordinaten, Zoom und erwartete Prüfwerte.
- Ein Prüfwerkzeug, das jeden Rechenweg gegen Hochpräzision vergleicht, nach dem Muster von `validate.py` und K5.
- cargo-deny- und cargo-about-Konfiguration aus K4.
- Erster Git-Commit.
- K17: öffentliche Quellen (Artikel, Foren-Beiträge mit der Mathematik) lokal sichern.

**Fertig, wenn:** `cargo test` und die Lizenzprüfung grün sind und die Prüfszenen aus K5 im Workspace dieselben Ergebnisse liefern wie im Prototyp.

## M1: Erster Zoomer (CPU)

**Ziel:** Das erste benutzbare Programm, zunächst nur für Mandelbrot.

**Funktionen:**
- Fenster mit egui.
- Zoomen per Mausrad, Verschieben per Ziehen. Beim Zoomen wird zuerst eine grobe Vorschau gezeigt, dann wird verfeinert.
- Rechenkern: Perturbation, Rebasing und BLA auf der CPU.
- Referenzorbit mit dem eigenen Bignum (K1, 3 Threads), im Hintergrund gerechnet. Beim Weiterzoomen in dasselbe Minibrot wird die Referenz wiederverwendet, denn laut K2/K3 ist sie in der Tiefe der Engpass.
- Auflösung umschaltbar: 720p, 1080p, 1440p, 4K (A6).
- Rohdatenpuffer und ein einfacher Färbe-Shader mit einem festen Verlauf.
- PNG-Export und Koordinaten speichern/laden.

**Fertig, wenn:**
- Bei 720p ist eine Stelle bei Zoom 10¹⁰⁰ in unter 2 s fertig. K5 braucht für 800×450 mit 8 Threads 0,65 s, hochgerechnet auf 720p sind das etwa 1,7 s. Bei 10¹⁰⁰⁰ dauert das erste Vorschaubild unter 5 s.
- Das Prüfwerkzeug meldet 0 echte Fehler auf allen Testszenen.
- Die Oberfläche bleibt beim Rechnen bedienbar, auch beim Abbrechen und Weiterzoomen.

## M2: GPU-Rechenkern

**Ziel:** Die Pixel laufen auf der GPU. Die CPU bleibt Referenz und Rückfall.

Der Prototyp K2/K3 hat das Meiste schon gezeigt, siehe [ADR 002](entscheidungen/002-gpu-zahlentypen-und-dispatch.md).

**Aufgaben:**
- WGSL-Kernel für die Zahlentyp-Leiter:
  1. `f32`;
  2. `f32r`;
  3. f32-Mantisse mit BLA, ab ~5.000 Iterationen pro Pixel;
  4. als Qualitätsstufe `dfexp`, mit und ohne BLA.

  Neu zu bauen sind `f32r+bla` und `dfexp+bla`.
- BLA-Tabelle auf der CPU bauen und hochladen. K7: ε pro Zahlentyp festlegen (Prototyp: 2^-24 für f32).
- Scheduler laut ADR 002:
  - fortsetzbare Dispatches;
  - Zielzeit 16 ms beim Bedienen, 33–100 ms beim Rendern;
  - 2 Submits in der Schlange und Kompaktierung;
  - zuerst eine Vorschau mit 1/16 der Pixel.
- Selbsttest beim Gerätestart: fma oder Dekker-Produkt, Schutz von `two_sum`. Bei Geräteverlust auf die CPU zurückfallen.
- Innenerkennung auf der GPU.
- Automatische Wahl zwischen CPU und GPU per kurzem Benchmark beim ersten Start.
- K8: Kachelform und Divergenz auf der GPU.
- Entwicklung und Messung auf der RTX 3060. Auf der Vega-iGPU wird die Kompatibilität geprüft (A9), mit einer Zielzeit von 8 ms, weil sie den Desktop treibt.

**Fertig, wenn:**
- Kein Bild hat mehr echte Fehler gegen den CPU-Weg als im Prototyp: höchstens 0,05 % der Pixel, mit dfexp 0.
- Kein Submit dauert länger als die Zielzeit plus 25 %.
- Die Bilder laufen auf beiden Testgeräten, unter Vulkan und DX12.
- Ein 1080p-Bild bei Zoom 10¹⁰⁰ ist in unter 0,3 s fertig, bei 10¹⁰⁰⁰ in unter 1 s, jeweils ohne die Zeit für den Referenzorbit. Der Prototyp lässt 0,3–0,65 s bei bis zu 10¹¹³⁵ erwarten.

## M3: Farbe und Bild

**Ziel:** A3 und A7, also schöne und hochaufgelöste Bilder.

**Funktionen:**
- Rohdatenkanäle: Iterationen, Bruchteil, Endwinkel und Distanzschätzung.
- Gradienten-Editor:
  - Farbpunkte ziehen.
  - Interpolation in Oklab.
  - Vorlagen.
  - Live-Umfärben ohne Neuberechnung.
- Färbemodi:
  - glatte Iteration;
  - Distanzschätzung (Kanten, „Relief“);
  - Winkel und Stripe-Average (K6: geht das mit BLA?).
  - Ausgeschlossen ist die patentierte Feldlinien-Färbung (siehe K4).
- Hochauflösendes Rendern auf Knopfdruck (A7):
  - Auflösung und Supersampling wählbar.
  - Kantenglättung nach dem Färben in linearem Licht.
  - Dithering.
  - Kachelweises Rechnen, auch für 4K mit Supersampling.
- PNG-Export in 8 und 16 Bit.

**Fertig, wenn:**
- Umfärben von 1080p dauert unter 50 ms.
- Ein 4K-Bild mit 4-fachem Supersampling bei Zoom 10¹⁰⁰ ist in einer vertretbaren Zeit fertig. Der genaue Wert wird nach M2 festgelegt.

## M4: Fraktalarten

**Ziel:** A2 und A8, also möglichst viele Fraktale.

**Aufgaben:**
- Opcode-IR und WGSL-Generator, der die Formeln zur Laufzeit in Shader übersetzt. K10 misst dabei, wie lange das Kompilieren der Shader dauert.
- **Deep-Zoom-Weg** (Perturbation):
  - Multibrot;
  - Burning Ship und die anderen abs-Varianten, nach Prüfung der Formeln aus Primärquellen (K15);
  - Hybride;
  - Julia mit Rebasing (K13);
  - danach Magnet, Phoenix, Manowar und Spider.
- **Standard-Weg** (direkte Iteration):
  - Newton und Nova (Wurzelfärbung);
  - transzendente Formeln;
  - Lyapunov;
  - weitere Einträge aus dem Katalog-Bericht (intern, nicht veröffentlicht).
- Auswahl über Vorschaubilder statt Formelnamen (A4). Der Formel-Baukasten ist ein Expertenmodus.

**Fertig, wenn:**
- Jede eingebaute Formel hat eine Prüfszene und besteht den Vergleich gegen die direkte Rechnung.
- Bei V1 sind mindestens 30 Fraktalarten auswählbar.

## M5: Entdecken

**Ziel:** A1, das Hauptziel des Programms.

**Funktionen:**
- „Zum nächsten Minibrot“: Periodensuche plus Newton. Die Mathematik dafür ist schon aus K5 vorhanden.
- Vorschläge „interessante Stelle in der Nähe“ (Stufe 1 aus dem Katalog-Bericht). Die Bewertung ohne KI stützt sich auf:
  - Entropie und Streuung der Iterationszahlen;
  - Anteil von Rändern im Bild;
  - Sprünge bei Newton.
- Lesezeichen mit Vorschaubild, Verlauf mit Zurück und Vor, eine Galerie gefundener Orte.
- Stufe 2: eine Vielfalt-Galerie (MAP-Elites), die automatisch unterschiedliche Stellen sammelt.

**Fertig, wenn:** Ein Testnutzer ohne Mathematik-Vorwissen findet in 10 Minuten mindestens drei Stellen, die er speichern möchte.

## M6: Video

**Ziel:** Zoomvideos.

**Funktionen:**
- Keyframes als Exponential Map: Pro Zoomstufe wird ein Ring gerechnet, nicht jedes Videobild einzeln. Das braucht etwa 24-mal weniger Pixel.
- Eingebautes Zusammensetzen der Videobilder: Kamerafahrt, Geschwindigkeit, Farbverlauf über die Zeit.
- Ausgabe in drei Formen:
  - PNG-Folge;
  - H.264 über Windows Media Foundation (K4);
  - optional über ein vom Nutzer installiertes `ffmpeg.exe`.
- K11: Qualität und Durchsatz der Wege vergleichen.

**Fertig, wenn:** Ein 60-s-Zoom in 1080p60 auf 10¹⁰⁰ lässt sich auf dem Testrechner in vertretbarer Zeit erzeugen und spielt ruckelfrei ab.

## M7: Feinschliff und Veröffentlichung

**Aufgaben:**
- K9: Pixel per CPU-SIMD (AVX2) als Rückfall für Rechner ohne passende GPU.
- K12: Mindesthardware festlegen.
- K16: Energiebedarf messen (optional).
- Portable exe oder Installer.
- Lizenzhinweise per cargo-about, plus die 5 manuellen Hinweise aus K4.
- Hilfe im Programm.
- Absturzsicherheit, zum Beispiel bei Geräteverlust der GPU.

## Später

- **3D-Modus:** Mandelbulb und Co. per Raymarching. Dieser Modus bekommt einen eigenen Renderer, Perturbation gibt es dort nicht.
- **Entdecken, Stufen 3 und 4:** persönliches Ranking (CLIP), Formel-Mutator.
- **Hardware:** Intel-GPUs testen.
- **Algorithmen:**
  - LA statt BLA, falls Messungen es rechtfertigen (laut K5 höchstens 25–30 % Gewinn);
  - kritische Punkte ≠ 0 (K14).

## Was vor dem Start von M0 noch fehlt

1. ~~K2/K3: GPU-Zahlentypen und Dispatch-Design~~ erledigt, siehe [K2/K3](messungen/k2k3-gpu.md) und [ADR 002](entscheidungen/002-gpu-zahlentypen-und-dispatch.md).
2. ~~Finale Benchmarks von K1 und K5~~ erledigt am 2026-12-03, seriell auf ruhigem System mit 8 Threads.
3. Die Freigabe dieser Roadmap und von ADR 002 durch den Nutzer.
