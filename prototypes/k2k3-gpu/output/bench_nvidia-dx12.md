# K2/K3-Messung nvidia-dx12 (Stand 2026-12-03)

GPU: NVIDIA GeForce RTX 3060 | Backend: Dx12 | Treiber: 32.0.15.6094  | wgpu 30.0.2 | SHADER_F64: false | Zeitstempel: true (Periode 1.000 ns) | fma fused: false

## K2: Zahlentypen (Ziel 16 ms pro Submit)

| Szene | Zoom | Bild | Typ | Mrd. Pixel-It/s | GPU-Zeit | Submits | anderes n | davon fein / grob / **stabil** | \|Δμ\| p50 / p99 | Status |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---|
| s1e12 | 1e12 | 800×450 | f32 | **80.02** | 9 ms | 7 | 10.05 % | 30444 / 5696 / **29** | 1.5e-4 / 1.9e2 | ok |
| s1e12 | 1e12 | 800×450 | f32r | **41.45** | 18 ms | 7 | 10.06 % | 30413 / 5778 / **33** | 1.5e-4 / 1.9e2 | ok |
| s1e12 | 1e12 | 800×450 | fexp | **22.18** | 33 ms | 9 | 10.06 % | 30413 / 5778 / **33** | 1.5e-4 / 1.9e2 | ok |
| s1e12 | 1e12 | 800×450 | dfexp | **10.11** | 73 ms | 11 | 0.48 % | 1728 / 0 / **0** | 6.0e-8 / 9.1e-3 | ok |
| s1e12 | 1e12 | 800×450 | f64 | – | – | – | – | – | – | SHADER_F64 fehlt |
| m1e30 | 1e30 | 800×450 | f32 | **78.26** | 68 ms | 13 | 25.49 % | 67797 / 23789 / **188** | 9.9e-3 / 3.2e2 | ok |
| m1e30 | 1e30 | 800×450 | f32r | **40.93** | 131 ms | 16 | 25.50 % | 67874 / 23753 / **180** | 9.9e-3 / 3.2e2 | ok |
| m1e30 | 1e30 | 800×450 | fexp | **22.05** | 243 ms | 23 | 25.50 % | 67874 / 23753 / **180** | 9.9e-3 / 3.2e2 | ok |
| m1e30 | 1e30 | 800×450 | dfexp | **10.38** | 516 ms | 41 | 1.46 % | 5247 / 0 / **0** | 1.1e-7 / 2.2e0 | ok |
| m1e30 | 1e30 | 800×450 | f64 | – | – | – | – | – | – | SHADER_F64 fehlt |
| m4e40 | 4e40 | 800×450 | f32 | – | – | – | – | – | – | Pixelabstand 2^-142 unter dem Bereich von f32 |
| m4e40 | 4e40 | 800×450 | f32r | **43.85** | 268 ms | 25 | 32.72 % | 85038 / 32419 / **336** | 3.6e-2 / 3.9e2 | ok |
| m4e40 | 4e40 | 800×450 | fexp | **23.48** | 501 ms | 40 | 32.72 % | 85038 / 32419 / **336** | 3.6e-2 / 3.9e2 | ok |
| m4e40 | 4e40 | 800×450 | dfexp | **10.82** | 1086 ms | 77 | 1.99 % | 7166 / 0 / **0** | 1.2e-7 / 2.2e1 | ok |
| m4e40 | 4e40 | 800×450 | f64 | – | – | – | – | – | – | SHADER_F64 fehlt |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | f32 | – | – | – | – | – | – | Pixelabstand 2^-329 unter dem Bereich von f32 |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | f32r | **31.18** | 587 ms | 44 | 52.22 % | 36161 / 25517 / **980** | 4.7e-1 / 7.6e2 | ok |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | fexp | **18.87** | 970 ms | 69 | 52.22 % | 36161 / 25517 / **980** | 4.7e-1 / 7.6e2 | ok |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | dfexp | **9.42** | 1943 ms | 132 | 2.88 % | 3452 / 0 / **0** | 3.0e-7 / 5.4e1 | ok |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | f64 | – | – | – | – | – | – | SHADER_F64 fehlt |
| m2e333 | 2e333 | 800×450 | f32 | – | – | – | – | – | – | Pixelabstand 2^-1114 unter dem Bereich von f32 |
| m2e333 | 2e333 | 800×450 | f32r | **48.11** | 10841 ms | 700 | 90.68 % | 155900 / 144370 / **26179** | 3.7e1 / 2.1e3 | ok |
| m2e333 | 2e333 | 800×450 | fexp | **24.53** | 21261 ms | 1365 | 90.70 % | 155918 / 144427 / **26161** | 3.7e1 / 2.1e3 | ok |
| m2e333 | 2e333 | 800×450 | dfexp | **11.25** | 46368 ms | 2968 | 5.39 % | 19419 / 0 / **0** | 4.8e-6 / 1.2e2 | ok |
| m2e333 | 2e333 | 800×450 | f64 | – | – | – | – | – | – | Pixelabstand 2^-1114 unter dem Bereich von f64 |
| m4e755 | 4e755 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-2516 unter dem Bereich von f32 |
| m4e755 | 4e755 | 400×225 | f32r | **36.62** | 16382 ms | 1053 | 98.46 % | 54878 / 31774 / **1966** | 9.4e1 / 3.6e3 | ok |
| m4e755 | 4e755 | 400×225 | fexp | **20.70** | 28981 ms | 1857 | 98.43 % | 54865 / 31764 / **1961** | 9.4e1 / 3.6e3 | ok |
| m4e755 | 4e755 | 400×225 | dfexp | **10.02** | 59892 ms | 3842 | 8.29 % | 7463 / 0 / **0** | 3.6e-5 / 1.7e2 | ok |
| m4e755 | 4e755 | 400×225 | f64 | – | – | – | – | – | – | Pixelabstand 2^-2516 unter dem Bereich von f64 |
| m1e1135 | 1e1135 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-3776 unter dem Bereich von f32 |
| m1e1135 | 1e1135 | 400×225 | f32r | **33.60** | 37010 ms | 2411 | 99.21 % | 58634 / 29104 / **1552** | 1.8e2 / 5.1e3 | ok |
| m1e1135 | 1e1135 | 400×225 | fexp | **19.53** | 63649 ms | 4109 | 99.25 % | 58644 / 29128 / **1551** | 1.8e2 / 5.1e3 | ok |
| m1e1135 | 1e1135 | 400×225 | dfexp | **9.66** | 128685 ms | 8286 | 9.65 % | 8683 / 0 / **0** | 7.8e-5 / 1.9e2 | ok |
| m1e1135 | 1e1135 | 400×225 | f64 | – | – | – | – | – | – | Pixelabstand 2^-3776 unter dem Bereich von f64 |

- Szene s1e12 (Zoom 1e12, 800×450, maxiter 5000, Referenz 998 It.), Wahrheit plain (Cache), CPU k5 8 Threads: 0.00 Mrd. It/s

- Szene m1e30 (Zoom 1e30, 800×450, maxiter 100000, Referenz 3087 It.), Wahrheit plain (Cache), CPU k5 8 Threads: 0.00 Mrd. It/s

- Szene m4e40 (Zoom 4e40, 800×450, maxiter 200000, Referenz 5060 It.), Wahrheit plain (Cache), CPU k5 8 Threads: 0.00 Mrd. It/s

- Szene m1e97 (Zoom 1e97, 800×450 (jedes 3. Pixel), maxiter 1000000, Referenz 20353 It.), Wahrheit plain (Cache), CPU k5 8 Threads: 1.79 Mrd. It/s

- Szene m2e333 (Zoom 2e333, 800×450, maxiter 5000000, Referenz 162952 It.), Wahrheit bla53 (Cache), CPU k5 8 Threads: 68.27 Mrd. It/s (mit BLA, logische Iterationen)

- Szene m4e755 (Zoom 4e755, 400×225, maxiter 20000000, Referenz 651855 It.), Wahrheit bla53 (Cache), CPU k5 8 Threads: 287.41 Mrd. It/s (mit BLA, logische Iterationen)

- Szene m1e1135 (Zoom 1e1135, 400×225, maxiter 50000000, Referenz 1303804 It.), Wahrheit bla53 (Cache), CPU k5 8 Threads: 555.05 Mrd. It/s (mit BLA, logische Iterationen)


## K2: Bereichsgrenze von f32 (Ort m4e40, flacher gezoomt, 400×225, maxiter 200.000)

| Szene | Zoom | Bild | Typ | Mrd. Pixel-It/s | GPU-Zeit | Submits | anderes n | davon fein / grob / **stabil** | \|Δμ\| p50 / p99 | Status |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---|
| m4e40 | 1e33 | 400×225 | f32 | **9.40** | 109 ms | 13 | 22.70 % | 16543 / 3872 / **18** | 5.2e-3 / 3.0e2 | ok |
| m4e40 | 1e33 | 400×225 | f32r | **29.89** | 34 ms | 8 | 22.82 % | 16580 / 3939 / **20** | 5.2e-3 / 3.0e2 | ok |
| m4e40 | 1e35 | 400×225 | f32 | **83.87** | 14 ms | 7 | 18.03 % | 12201 / 3979 / **50** | 1.7e-3 / 2.7e2 | ok |
| m4e40 | 1e35 | 400×225 | f32r | **43.81** | 28 ms | 8 | 16.24 % | 11918 / 2674 / **21** | 1.2e-3 / 2.5e2 | ok |
| m4e40 | 5e35 | 400×225 | f32 | **38.35** | 34 ms | 10 | 34.90 % | 16871 / 12700 / **1839** | 4.6e-2 / 4.0e2 | ok |
| m4e40 | 5e35 | 400×225 | f32r | **43.75** | 30 ms | 8 | 22.18 % | 15964 / 3970 / **25** | 4.8e-3 / 3.0e2 | ok |
| m4e40 | 1e36 | 400×225 | f32 | **19.55** | 69 ms | 12 | 44.14 % | 17361 / 17176 / **5186** | 1.7e-1 / 5.5e2 | ok |
| m4e40 | 1e36 | 400×225 | f32r | **22.86** | 59 ms | 10 | 22.52 % | 16168 / 4079 / **21** | 5.1e-3 / 3.1e2 | ok |
| m4e40 | 1.4e36 | 400×225 | f32 | **27.56** | 50 ms | 11 | 46.66 % | 16301 / 18155 / **7537** | 2.3e-1 / 6.0e2 | ok |
| m4e40 | 1.4e36 | 400×225 | f32r | **32.56** | 42 ms | 9 | 21.25 % | 15126 / 3978 / **23** | 3.5e-3 / 2.9e2 | ok |
| m4e40 | 3e36 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-127 unter dem Bereich von f32 |
| m4e40 | 3e36 | 400×225 | f32r | **8.16** | 169 ms | 17 | 14.38 % | 10549 / 2384 / **13** | 6.8e-4 / 2.3e2 | ok |

## K3: fortsetzbare Dispatches

### K3-A Zielzeit pro Submit (nvidia-dx12, m4e40 800×450, Kompaktierung an, 1 Submit in der Schlange)

| Variante | Submits | GPU-Summe | Wand | Wand − GPU | Ø / max Submit (GPU) | Overhead/Submit | max Budget | Halbierungen | Mrd. It/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| f32r Ziel 8 ms | 42 | 266.4 ms | 281.9 ms | +15.5 ms (+5.8 %) | 6.34 / 7.85 ms | 0.370 ms | 28388 | 0 | 44.13 |
| f32r Ziel 16 ms | 25 | 269.0 ms | 279.3 ms | +10.3 ms (+3.8 %) | 10.76 / 15.88 ms | 0.411 ms | 56535 | 0 | 43.69 |
| f32r Ziel 33 ms | 17 | 269.0 ms | 276.8 ms | +7.9 ms (+2.9 %) | 15.82 / 33.26 ms | 0.462 ms | 117070 | 0 | 43.70 |
| f32r Ziel 100 ms | 12 | 271.2 ms | 276.5 ms | +5.3 ms (+1.9 %) | 22.60 / 99.95 ms | 0.438 ms | 200000 | 0 | 43.34 |
| dfexp Ziel 8 ms | 148 | 1083.7 ms | 1136.5 ms | +52.9 ms (+4.9 %) | 7.32 / 7.79 ms | 0.357 ms | 11162 | 0 | 10.85 |
| dfexp Ziel 16 ms | 78 | 1092.1 ms | 1133.6 ms | +41.5 ms (+3.8 %) | 14.00 / 15.72 ms | 0.532 ms | 22531 | 0 | 10.76 |
| dfexp Ziel 33 ms | 42 | 1101.8 ms | 1123.8 ms | +22.0 ms (+2.0 %) | 26.23 / 32.65 ms | 0.524 ms | 46726 | 0 | 10.67 |
| dfexp Ziel 100 ms | 20 | 1135.5 ms | 1145.9 ms | +10.4 ms (+0.9 %) | 56.77 / 99.58 ms | 0.521 ms | 136128 | 0 | 10.35 |

### K3-B One-shot (ein Dispatch, Budget = maxiter) gegen fortsetzbar (Ziel 16 ms), nvidia-dx12

Nur Fälle, deren fortsetzbare GPU-Summe unter 120 ms liegt (Sicherheitsregel).

| Fall | fortsetzbar: Submits | GPU-Summe | Wand | One-shot: GPU | Wand | GPU-Mehrzeit fortsetzbar | Wand-Mehrzeit |
|---|---:|---:|---:|---:|---:|---:|---:|
| s1e12 f32 800×450 | 7 | 9.1 ms | 11.5 ms | 8.8 ms | 9.8 ms | +3.2 % | +16.7 % |
| s1e12 f32r 800×450 | 7 | 17.9 ms | 20.4 ms | 17.2 ms | 18.5 ms | +3.8 % | +10.1 % |
| s1e12 fexp 800×450 | 9 | 33.3 ms | 36.6 ms | 32.7 ms | 33.8 ms | +2.1 % | +8.5 % |
| m1e30 f32 800×450 | 13 | 68.6 ms | 73.3 ms | 63.8 ms | 64.9 ms | +7.5 % | +12.9 % |
| m1e30 f32r 800×450 | 16 | 130.6 ms | – | (zu groß für One-shot) | | | |
| m1e30 f32 400×225 | 9 | 24.6 ms | 27.3 ms | 20.2 ms | 20.8 ms | +21.7 % | +31.1 % |
| m4e40 f32r 400×225 | 14 | 103.1 ms | 108.6 ms | 96.4 ms | 97.0 ms | +6.9 % | +11.9 % |

### K3-C/D Kompaktierung und Fertig-Erkennung (nvidia-dx12, m4e40 800×450, f32r, Ziel 16 ms)

| Variante | Submits | GPU-Summe | Wand | Wand − GPU | Ø / max Submit (GPU) | Overhead/Submit | max Budget | Halbierungen | Mrd. It/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| kompaktiert, Readback nach jedem Submit | 25 | 269.4 ms | 279.4 ms | +10.1 ms (+3.7 %) | 10.77 / 15.92 ms | 0.403 ms | 55648 | 0 | 43.64 |
| ohne Kompaktierung (alle Pixel pro Dispatch) | 27 | 294.7 ms | 307.2 ms | +12.4 ms (+4.2 %) | 10.92 / 16.75 ms | 0.460 ms | 41176 | 0 | 39.88 |
| kompaktiert, 2 Submits in der Schlange | 33 | 267.3 ms | 269.7 ms | +2.4 ms (+0.9 %) | 8.10 / 16.77 ms | 0.072 ms | 60749 | 0 | 43.98 |
| kompaktiert, 3 Submits in der Schlange | 41 | 267.9 ms | 270.6 ms | +2.7 ms (+1.0 %) | 6.54 / 16.53 ms | 0.066 ms | 58798 | 0 | 43.87 |
| kompaktiert, 2 in der Schlange, Ziel 33 ms | 25 | 271.9 ms | 274.0 ms | +2.1 ms (+0.8 %) | 10.88 / 34.02 ms | 0.083 ms | 121333 | 0 | 43.23 |

### K3-F Zwischenstände für die progressive Anzeige (nvidia-dx12, m4e40, f32r, Ziel 16 ms)

| nach Submit | fertige Pixel | Bild |
|---:|---:|---|
| 3 | 0.0 % | `output/progress_dx12_03.png` |
| 6 | 0.0 % | `output/progress_dx12_06.png` |
| 10 | 0.0 % | `output/progress_dx12_10.png` |
| 15 | 0.0 % | `output/progress_dx12_15.png` |
| 25 (fertig) | 100 % | |

Budget-Verlauf (Submit: Budget, aktive Pixel danach, GPU-ms):

`1: 2, 360000, 0.1; 2: 8, 360000, 0.1; 3: 32, 360000, 0.2; 4: 128, 360000, 0.9; 5: 512, 360000, 3.5; 6: 2048, 360000, 13.9; 7: 2314, 360000, 15.7; 8: 2312, 360000, 15.7; 9: 2299, 360000, 15.6; 10: 2300, 360000, 15.6; 11: 2295, 360000, 15.6; 12: 2308, 360000, 15.7; 13: 2300, 360000, 15.6; 14: 2302, 360000, 15.7; 15: 2295, 360000, 15.9; 16: 2262, 360000, 15.8; 17: 2240, 309243, 15.8; 18: 2192, 169020, 13.6; 19: 2493, 59636, 8.6; 20: 4401, 22611, 5.9; 21: 8802, 9616, 5.3; 22: 17604, 5822, 5.9; 23: 35208, 4462, 10.2; 24: 53861, 4059, 14.9; 25: 56480, 0, 13.2; `

### K3-G Grobe Vorschau zuerst (nvidia-dx12, m4e40 800×450, f32r, Ziel 16 ms, 2 Submits in der Schlange)

| Phase | Pixel | Submits | GPU-Summe | Wand (ohne Puffer-Aufbau) | Puffer-Aufbau |
|---|---:|---:|---:|---:|---:|
| 1: jedes 4. Pixel in x und y (1/16) | 22600 | 17 | 60.8 ms | 62.7 ms | 2.2 ms |
| 2: übrige Pixel | 337400 | 32 | 256.5 ms | 259.8 ms | 19.4 ms |

Summe beider Phasen (Wand + Aufbau): 344.1 ms


Laufzeit dieses Teils: 572 s
