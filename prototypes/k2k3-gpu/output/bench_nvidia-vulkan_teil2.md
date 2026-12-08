# K2/K3-Messung nvidia-vulkan (Stand 2026-12-03)

GPU: NVIDIA GeForce RTX 3060 | Backend: Vulkan | Treiber: NVIDIA 560.94 | wgpu 30.0.2 | SHADER_F64: true | Zeitstempel: true (Periode 1.000 ns) | fma fused: true

## K2: Bereichsgrenze von f32 (Ort m4e40, flacher gezoomt, 400×225, maxiter 200.000)

| Szene | Zoom | Bild | Typ | Mrd. Pixel-It/s | GPU-Zeit | Submits | anderes n | davon fein / grob / **stabil** | \|Δμ\| p50 / p99 | Status |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---|
| m4e40 | 1e33 | 400×225 | f32 | **106.44** | 10 ms | 7 | 22.70 % | 16543 / 3872 / **18** | 5.2e-3 / 3.0e2 | ok |
| m4e40 | 1e33 | 400×225 | f32r | **56.35** | 18 ms | 7 | 22.82 % | 16580 / 3939 / **20** | 5.2e-3 / 3.0e2 | ok |
| m4e40 | 1e35 | 400×225 | f32 | **42.08** | 29 ms | 8 | 18.03 % | 12201 / 3979 / **50** | 1.7e-3 / 2.7e2 | ok |
| m4e40 | 1e35 | 400×225 | f32r | **25.69** | 47 ms | 9 | 16.24 % | 11918 / 2674 / **21** | 1.2e-3 / 2.5e2 | ok |
| m4e40 | 5e35 | 400×225 | f32 | **16.35** | 80 ms | 12 | 34.90 % | 16871 / 12700 / **1839** | 4.6e-2 / 4.0e2 | ok |
| m4e40 | 5e35 | 400×225 | f32r | **37.97** | 35 ms | 8 | 22.18 % | 15964 / 3970 / **25** | 4.8e-3 / 3.0e2 | ok |
| m4e40 | 1e36 | 400×225 | f32 | **9.72** | 139 ms | 16 | 44.14 % | 17361 / 17176 / **5186** | 1.7e-1 / 5.5e2 | ok |
| m4e40 | 1e36 | 400×225 | f32r | **56.69** | 24 ms | 8 | 22.52 % | 16168 / 4079 / **21** | 5.1e-3 / 3.1e2 | ok |
| m4e40 | 1.4e36 | 400×225 | f32 | **8.58** | 161 ms | 17 | 46.66 % | 16301 / 18155 / **7537** | 2.3e-1 / 6.0e2 | ok |
| m4e40 | 1.4e36 | 400×225 | f32r | **58.17** | 24 ms | 7 | 21.25 % | 15126 / 3978 / **23** | 3.5e-3 / 2.9e2 | ok |
| m4e40 | 3e36 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-127 unter dem Bereich von f32 |
| m4e40 | 3e36 | 400×225 | f32r | **9.65** | 143 ms | 15 | 14.38 % | 10549 / 2384 / **13** | 6.8e-4 / 2.3e2 | ok |

## K3: fortsetzbare Dispatches

### K3-A Zielzeit pro Submit (nvidia-vulkan, m4e40 800×450, Kompaktierung an, 1 Submit in der Schlange)

| Variante | Submits | GPU-Summe | Wand | Wand − GPU | Ø / max Submit (GPU) | Overhead/Submit | max Budget | Halbierungen | Mrd. It/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| f32r Ziel 8 ms | 35 | 206.2 ms | 215.8 ms | +9.6 ms (+4.7 %) | 5.89 / 8.10 ms | 0.274 ms | 33604 | 0 | 57.02 |
| f32r Ziel 16 ms | 22 | 208.7 ms | 215.4 ms | +6.7 ms (+3.2 %) | 9.49 / 15.82 ms | 0.303 ms | 67128 | 0 | 56.31 |
| f32r Ziel 33 ms | 15 | 209.8 ms | 214.5 ms | +4.7 ms (+2.2 %) | 13.99 / 32.93 ms | 0.311 ms | 117344 | 0 | 56.01 |
| f32r Ziel 100 ms | 11 | 213.5 ms | 216.3 ms | +2.9 ms (+1.3 %) | 19.41 / 84.71 ms | 0.262 ms | 154136 | 0 | 55.07 |
| dfexp Ziel 8 ms | 134 | 983.9 ms | 1016.9 ms | +33.0 ms (+3.4 %) | 7.34 / 7.83 ms | 0.246 ms | 11658 | 0 | 11.95 |
| dfexp Ziel 16 ms | 71 | 996.9 ms | 1017.8 ms | +20.8 ms (+2.1 %) | 14.04 / 15.80 ms | 0.293 ms | 22755 | 0 | 11.79 |
| dfexp Ziel 33 ms | 39 | 1001.7 ms | 1014.3 ms | +12.6 ms (+1.3 %) | 25.69 / 32.75 ms | 0.322 ms | 47223 | 0 | 11.73 |
| dfexp Ziel 100 ms | 19 | 1031.8 ms | 1039.6 ms | +7.8 ms (+0.8 %) | 54.30 / 99.69 ms | 0.410 ms | 140768 | 0 | 11.39 |

### K3-B One-shot (ein Dispatch, Budget = maxiter) gegen fortsetzbar (Ziel 16 ms), nvidia-vulkan

Nur Fälle, deren fortsetzbare GPU-Summe unter 120 ms liegt (Sicherheitsregel).

| Fall | fortsetzbar: Submits | GPU-Summe | Wand | One-shot: GPU | Wand | GPU-Mehrzeit fortsetzbar | Wand-Mehrzeit |
|---|---:|---:|---:|---:|---:|---:|---:|
| s1e12 f32 800×450 | 7 | 7.0 ms | 8.3 ms | 6.6 ms | 7.1 ms | +5.3 % | +16.6 % |
| s1e12 f32r 800×450 | 7 | 13.7 ms | 15.2 ms | 13.0 ms | 13.5 ms | +5.4 % | +12.6 % |
| s1e12 fexp 800×450 | 8 | 30.5 ms | 32.3 ms | 29.6 ms | 30.0 ms | +3.1 % | +7.5 % |
| m1e30 f32 800×450 | 12 | 52.8 ms | 55.1 ms | 47.0 ms | 47.5 ms | +12.3 % | +15.9 % |
| m1e30 f32r 800×450 | 14 | 101.7 ms | 105.7 ms | 87.4 ms | 87.9 ms | +16.4 % | +20.2 % |
| m1e30 f32 400×225 | 8 | 19.7 ms | 21.2 ms | 16.8 ms | 17.1 ms | +17.7 % | +24.1 % |
| m4e40 f32r 400×225 | 12 | 83.4 ms | 86.0 ms | 75.1 ms | 75.5 ms | +11.0 % | +14.0 % |

### K3-C/D Kompaktierung und Fertig-Erkennung (nvidia-vulkan, m4e40 800×450, f32r, Ziel 16 ms)

| Variante | Submits | GPU-Summe | Wand | Wand − GPU | Ø / max Submit (GPU) | Overhead/Submit | max Budget | Halbierungen | Mrd. It/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| kompaktiert, Readback nach jedem Submit | 22 | 209.6 ms | 215.1 ms | +5.6 ms (+2.7 %) | 9.53 / 15.94 ms | 0.254 ms | 68833 | 0 | 56.09 |
| ohne Kompaktierung (alle Pixel pro Dispatch) | 22 | 231.5 ms | 237.2 ms | +5.7 ms (+2.5 %) | 10.52 / 19.51 ms | 0.258 ms | 51379 | 0 | 50.77 |
| kompaktiert, 2 Submits in der Schlange | 29 | 210.0 ms | 211.7 ms | +1.7 ms (+0.8 %) | 7.24 / 16.19 ms | 0.058 ms | 67952 | 0 | 55.96 |
| kompaktiert, 3 Submits in der Schlange | 37 | 208.9 ms | 211.7 ms | +2.8 ms (+1.3 %) | 5.65 / 16.32 ms | 0.075 ms | 67972 | 0 | 56.26 |
| kompaktiert, 2 in der Schlange, Ziel 33 ms | 23 | 211.5 ms | 212.9 ms | +1.4 ms (+0.7 %) | 9.20 / 33.33 ms | 0.063 ms | 117984 | 0 | 55.58 |

### K3-F Zwischenstände für die progressive Anzeige (nvidia-vulkan, m4e40, f32r, Ziel 16 ms)

| nach Submit | fertige Pixel | Bild |
|---:|---:|---|
| 3 | 0.0 % | `output/progress_vulkan_03.png` |
| 6 | 0.0 % | `output/progress_vulkan_06.png` |
| 10 | 0.0 % | `output/progress_vulkan_10.png` |
| 15 | 52.7 % | `output/progress_vulkan_15.png` |
| 22 (fertig) | 100 % | |

Budget-Verlauf (Submit: Budget, aktive Pixel danach, GPU-ms):

`1: 2, 360000, 0.1; 2: 8, 360000, 0.1; 3: 32, 360000, 0.2; 4: 128, 360000, 0.7; 5: 512, 360000, 2.7; 6: 2048, 360000, 10.6; 7: 3032, 360000, 15.7; 8: 3038, 360000, 15.7; 9: 3039, 360000, 15.7; 10: 3040, 360000, 15.7; 11: 3025, 360000, 15.6; 12: 3040, 360000, 15.7; 13: 3013, 360000, 15.8; 14: 2950, 351414, 15.4; 15: 2995, 170395, 16.0; 16: 2944, 58419, 7.8; 17: 5861, 17950, 5.5; 18: 11722, 8110, 4.2; 19: 23444, 5148, 6.4; 20: 46888, 4230, 11.6; 21: 63669, 3959, 14.5; 22: 69276, 0, 3.8; `

### K3-G Grobe Vorschau zuerst (nvidia-vulkan, m4e40 800×450, f32r, Ziel 16 ms, 2 Submits in der Schlange)

| Phase | Pixel | Submits | GPU-Summe | Wand (ohne Puffer-Aufbau) | Puffer-Aufbau |
|---|---:|---:|---:|---:|---:|
| 1: jedes 4. Pixel in x und y (1/16) | 22600 | 16 | 52.0 ms | 53.1 ms | 1.4 ms |
| 2: übrige Pixel | 337400 | 29 | 197.9 ms | 199.6 ms | 19.1 ms |

Summe beider Phasen (Wand + Aufbau): 273.1 ms


Laufzeit dieses Teils: 20 s
