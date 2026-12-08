# ADR 002: GPU-Zahlentypen und Dispatch-Design

- **Status:** angenommen (vom Nutzer freigegeben zusammen mit der [Roadmap](../roadmap.md), 2026-12-03); Stufe 3 der Leiter (BLA mit f32-Mantisse) ersetzt durch [ADR 004](004-bla-stufe-dfexp.md)
- **Datum:** 2026-12-03
- **Grundlage:** Messung [K2/K3](../messungen/k2k3-gpu.md) auf der RTX 3060, AMD-iGPU nur auf Kompatibilität geprüft
- **Präzisiert:** E1 und E2 aus [ADR 001](001-grundarchitektur.md). ADR 001 nannte als Leiter f32 → f32+exp → 2×f32+exp. Die Messung ergibt eine andere Reihenfolge, und BLA gehört mit auf die GPU.

## Kontext

ADR 001 legt fest, dass die GPU die Pixel rechnet. Offen war, welche Zahlendarstellung bis zu welcher Tiefe trägt. Ebenso offen war, wie man lange Rechnungen auf der GPU zerlegt, ohne dass Windows die Karte zurücksetzt (TDR, Grenze etwa 2 s).

## Entscheidung

### Zahlentyp-Leiter auf der GPU

| Stufe | Typ | Wann | RTX 3060 |
|---|---|---|---|
| 1 | `f32` | Pixelabstand ≥ 2^-120 und im Mittel weniger als ~5.000 Iterationen pro Pixel | 103–106 Mrd. It/s |
| 2 | `f32r` (umskaliertes f32) | darunter, bei weniger als ~5.000 Iterationen pro Pixel | 54–63 Mrd. It/s |
| 3 | **f32-Mantisse mit BLA** (ε = 2^-24) | ab ~5.000 Iterationen pro Pixel, in jeder Tiefe | 800×450 in 38–88 ms bis 10¹¹³⁵ |
| Q | `dfexp` (2×f32 + Exponent), später mit BLA | Qualitäts- und Referenzstufe | 10–12 Mrd. It/s, 0 echte Fehler |

- **f64 wird auf der GPU nicht verwendet.** Auf Consumer-GPUs ist es langsamer als dfexp, und unter DX12 fehlt es ganz.
- Die Schwelle von 5.000 Iterationen ist weich und wird im Produkt an mehr Orten nachgemessen.

### Dispatch-Design

1. **Fortsetzbare Dispatches:**
   - Jedes Pixel hat einen Zustand von 32 Byte in einem Puffer. Bei 4K sind das 265 MB.
   - Das Iterationsbudget kommt als Uniform. Jede Schleife ist durch das Budget begrenzt.
2. **Zielzeiten pro Submit:**
   - 16 ms beim Bedienen, 8 ms für die iGPU, die den Desktop treibt;
   - 33–100 ms für fertige Bilder und Videos.

   Die Gesamtzeit ändert sich dadurch nur um 1–4 %.
3. **Regler:**
   - Er misst über GPU-Zeitstempel und übernimmt das Budget vom vorigen Bild.
   - Als Sicherheitsnetz halbiert er das Budget über 150 ms und bricht über 500 ms ab.
4. **Durchsatz:**
   - Kompaktierung (spart 10 %).
   - 2 Submits in der Schlange (Overhead unter 1 %).
   - Pro Submit werden 32 Byte Zähler gelesen. Das Bild ist fertig, wenn alle Pixel fertig gemeldet sind.
5. **Progressive Anzeige:** Erst kommt 1/16 der Pixel als Vorschau, dann der Rest.
6. **Backend:** Vulkan zuerst, weil es 10–25 % schneller ist. DX12 ist der vollwertige Rückfall.
7. **Selbsttest bei jedem Gerätestart:**
   - Er wählt pro Gerät zwischen fma und dem Dekker-Produkt, weil FXC kein fma fusioniert.
   - Er schützt `two_sum` gegen Compiler-Vereinfachung: Ein Wert `one` aus dem Uniform-Puffer wird hineinmultipliziert.
8. **Geräteverlust:**
   - Auf dem verlorenen Gerät wird nichts mehr gestartet, und der Nutzer wird informiert.
   - Es gibt keine Wiederholungsschleife. Weiterrechnen auf der CPU ist möglich.

## Begründung

- Mit BLA ist die GPU bei Zoom 4·10⁴⁰ 25-mal so schnell wie K5 auf der CPU mit 8 Threads, bei 10¹¹³⁵ 89-mal.
- Mit BLA ist die GPU zugleich genauer als ohne, weil statt Millionen nur rund 2.500 gerundete Schritte pro Pixel bleiben.
- dfexp hatte an allen sieben Testorten 0 echte Fehler. Es eignet sich deshalb als Prüfstufe und für Fälle, in denen jedes Pixel exakt stimmen muss.
- Das Zerlegen in kurze Aufträge kostet unter 1 % Leistung. Es hält jeden Auftrag weit unter der TDR-Grenze: Gemessen wurden höchstens 20 ms bei einem Ziel von 16 ms.

## Folgen

- **Der Engpass wandert zur CPU.** Der Referenzorbit bei 10¹¹³⁵ dauert mit dashu 11 s, das GPU-Bild 88 ms. Deshalb gilt:
  - Der eigene Bignum aus K1 (mit 3 Threads) gehört schon in M1.
  - Ebenso die Wiederverwendung der Referenz beim Weiterzoomen in dasselbe Minibrot.
- Noch zu bauen und zu messen: `f32r+bla`, `dfexp+bla`, Innenerkennung auf der GPU, DXC statt FXC sowie Leistung und Bedienbarkeit auf der AMD-iGPU.
