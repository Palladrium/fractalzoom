# ADR 001: Grundarchitektur (E1–E7)

- **Status:** angenommen
- **Datum:** 2026-12-03
- **Grundlage:** [Recherchebericht Grundlagen](<../reports/Fraktal Deep Zoom Grundlagen.md>) (Abschnitt „Vorgeschlagene Entscheidungen“), Katalog-Bericht (intern, nicht veröffentlicht), [Anforderungen](../anforderungen.md)

## Entscheidungen

| # | Frage | Entscheidung | Offene Prüfung |
|---|---|---|---|
| E1 | CPU, GPU oder beides? | **Beides.** Die GPU rechnet die Pixel (f32 → f32+exp → 2×f32+exp). Die CPU rechnet Referenzorbit, BLA-Tabelle und Newton, außerdem Pixel per SIMD als Rückfall. Ein Benchmark pro Gerät wählt den Weg. | K2, K9 |
| E2 | Sprache und GPU-API | **Rust** (stable, MSVC) + **wgpu**, Vulkan zuerst, DX12 als Rückfall. Die Shader (WGSL) werden aus der Opcode-IR generiert. Kein CUDA/HIP/OpenCL in V1. **Muss auf NVIDIA und AMD laufen.** | K3, K4, K10 |
| E3 | Bignum | **Eigenbau** (Festkomma, 64-Bit-Limbs, Karatsuba, eigene Quadrierung) hinter einer Schnittstelle. dashu (MIT/Apache) als Vergleich und Rückfall. Kein GMP/MPFR im Programm. | K1 |
| E4 | Fraktalfamilien | **So viele 2D-Fraktale wie möglich**, ausdrücklich **inklusive Newton**. Zwei Rechenwege, siehe unten. 3D später als eigener Modus. | K13–K15 |
| E5 | Kernalgorithmen | **Perturbation + Rebasing + BLA** (ab einer Tiefe), Referenz im Minibrot-Kern mit Periodenstopp, Innenerkennung, Ableitungen nur bei Bedarf. LA erst nach Messung. Keine SA, keine Glitch-Reparatur, kein x87. | K5, K7 |
| E6 | Färbung und Video | **Rohdatenpuffer + Färbe-Shader** (lineares Licht, Oklab-Gradienten, AA nach der Färbung, Dithering), Videos über **Exponential Map** mit eingebautem Assembler. **Auflösungen umschaltbar: 720p, 1080p, 1440p, 4K. Erkunden in niedriger Auflösung, Rendern in hoher auf Knopfdruck.** | K6, K11 |
| E7 | GUI | **egui auf wgpu**, UI-Schicht dünn. Vorschaubilder statt Formelnamen. | – |

## Folgerung aus E4: zwei Rechenwege für maximale Breite

„So viele Fraktale wie möglich“ verträgt sich nicht damit, nur perturbierbare Formeln anzubieten. Deshalb:

1. **Deep-Zoom-Weg:** Perturbation + Rebasing + BLA über Opcodes (`sqr`, `mul`, `abs`, `neg`, `rot`, `add`, ergänzt um `select` und ein zweites Zustandsregister). Damit laufen die Mandelbrot-Familie, die abs-Varianten, Hybride, Julia, perspektivisch Magnet, Phoenix, Manowar und Spider sowie die Nova- und Newton-Parameterebenen tief.
2. **Standard-Weg:** Direkte Iteration in f32/f64 (später double-double) für alle übrigen Formeln, etwa Newton-Julia-Ebenen, transzendente Formeln und Lyapunov. Zoom ist dort begrenzt (etwa 10¹³ bzw. 10²⁸), dafür ist praktisch jede Formel möglich.

Beide Wege liefern dieselben Rohdaten-Kanäle. Färbung, Oberfläche, Lesezeichen und Video funktionieren deshalb für alle Fraktale gleich.

## Begründung
Siehe Recherchebericht. Die wichtigsten Punkte:
- Consumer-GPUs rechnen FP64 nur mit 1/16 bis 1/64 der Geschwindigkeit.
- Ein GPU-Renderer ist im Benchmark von 2026 4- bis 8-mal schneller.
- Rebasing macht die Glitch-Reparatur überflüssig.
- Der Eigenbau-Bignum ist die einzige Stelle, an der R4 echte Leistung kostet. Geschätzt ist er 2- bis 3-mal langsamer als GMP; K1 misst das.

## Folgen
- Testmatrix: RTX 3060 (NVIDIA, Ampere) und Radeon Vega iGPU (AMD, im Ryzen 7 5700G) im selben Rechner. Intel ist vorerst nicht testbar.
- Die Messungen K1–K5 laufen als Prototypen in `prototypes/`, die Ergebnisse stehen in `docs/messungen/`.
