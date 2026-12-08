# K2/K3-Messung nvidia-vulkan (Stand 2026-12-03)

GPU: NVIDIA GeForce RTX 3060 | Backend: Vulkan | Treiber: NVIDIA 560.94 | wgpu 30.0.2 | SHADER_F64: true | Zeitstempel: true (Periode 1.000 ns) | fma fused: true

## K2: Zahlentypen (Ziel 16 ms pro Submit)

| Szene | Zoom | Bild | Typ | Mrd. Pixel-It/s | GPU-Zeit | Submits | anderes n | davon fein / grob / **stabil** | \|Δμ\| p50 / p99 | Status |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---|
| s1e12 | 1e12 | 800×450 | f32 | **106.31** | 7 ms | 7 | 10.05 % | 30444 / 5696 / **29** | 1.5e-4 / 1.9e2 | ok |
| s1e12 | 1e12 | 800×450 | f32r | **54.64** | 14 ms | 7 | 10.06 % | 30413 / 5778 / **33** | 1.5e-4 / 1.9e2 | ok |
| s1e12 | 1e12 | 800×450 | fexp | **24.66** | 30 ms | 8 | 10.06 % | 30413 / 5778 / **33** | 1.5e-4 / 1.9e2 | ok |
| s1e12 | 1e12 | 800×450 | dfexp | **11.53** | 64 ms | 10 | 0.31 % | 1107 / 0 / **0** | 6.0e-8 / 1.0e-3 | ok |
| s1e12 | 1e12 | 800×450 | f64 | **5.26** | 140 ms | 15 | 0.16 % | 564 / 0 / **0** | 6.0e-8 / 3.8e-5 | ok |
| m1e30 | 1e30 | 800×450 | f32 | **103.19** | 52 ms | 12 | 25.49 % | 67797 / 23789 / **188** | 9.9e-3 / 3.2e2 | ok |
| m1e30 | 1e30 | 800×450 | f32r | **53.55** | 100 ms | 14 | 25.50 % | 67874 / 23753 / **180** | 9.9e-3 / 3.2e2 | ok |
| m1e30 | 1e30 | 800×450 | fexp | **24.64** | 218 ms | 22 | 25.50 % | 67874 / 23753 / **180** | 9.9e-3 / 3.2e2 | ok |
| m1e30 | 1e30 | 800×450 | dfexp | **11.66** | 460 ms | 37 | 0.72 % | 2582 / 0 / **0** | 6.0e-8 / 6.6e-2 | ok |
| m1e30 | 1e30 | 800×450 | f64 | **5.26** | 1019 ms | 73 | 0.36 % | 1281 / 0 / **0** | 6.0e-8 / 2.5e-3 | ok |
| m4e40 | 4e40 | 800×450 | f32 | – | – | – | – | – | – | Pixelabstand 2^-142 unter dem Bereich von f32 |
| m4e40 | 4e40 | 800×450 | f32r | **55.37** | 212 ms | 23 | 32.72 % | 85038 / 32419 / **336** | 3.6e-2 / 3.9e2 | ok |
| m4e40 | 4e40 | 800×450 | fexp | **25.91** | 454 ms | 37 | 32.72 % | 85038 / 32419 / **336** | 3.6e-2 / 3.9e2 | ok |
| m4e40 | 4e40 | 800×450 | dfexp | **12.01** | 979 ms | 70 | 0.98 % | 3524 / 0 / **0** | 6.0e-8 / 2.9e-1 | ok |
| m4e40 | 4e40 | 800×450 | f64 | **5.37** | 2188 ms | 146 | 0.50 % | 1807 / 0 / **0** | 6.0e-8 / 1.2e-2 | ok |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | f32 | – | – | – | – | – | – | Pixelabstand 2^-329 unter dem Bereich von f32 |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | f32r | **38.84** | 471 ms | 37 | 52.22 % | 36161 / 25517 / **980** | 4.7e-1 / 7.6e2 | ok |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | fexp | **20.68** | 885 ms | 63 | 52.22 % | 36161 / 25517 / **980** | 4.7e-1 / 7.6e2 | ok |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | dfexp | **10.01** | 1829 ms | 123 | 1.50 % | 1799 / 0 / **0** | 8.9e-8 / 3.2e0 | ok |
| m1e97 | 1e97 | 800×450 (jedes 3. Pixel) | f64 | **5.13** | 3569 ms | 234 | 0.72 % | 860 / 0 / **0** | 6.0e-8 / 6.7e-2 | ok |
| m2e333 | 2e333 | 800×450 | f32 | – | – | – | – | – | – | Pixelabstand 2^-1114 unter dem Bereich von f32 |
| m2e333 | 2e333 | 800×450 | f32r | **62.77** | 8308 ms | 536 | 90.70 % | 155918 / 144427 / **26161** | 3.7e1 / 2.1e3 | ok |
| m2e333 | 2e333 | 800×450 | fexp | **27.06** | 19271 ms | 1233 | 90.70 % | 155918 / 144427 / **26161** | 3.7e1 / 2.1e3 | ok |
| m2e333 | 2e333 | 800×450 | dfexp | **12.33** | 42311 ms | 2698 | 3.19 % | 11496 / 0 / **0** | 4.2e-7 / 6.0e1 | ok |
| m2e333 | 2e333 | 800×450 | f64 | – | – | – | – | – | – | Pixelabstand 2^-1114 unter dem Bereich von f64 |
| m4e755 | 4e755 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-2516 unter dem Bereich von f32 |
| m4e755 | 4e755 | 400×225 | f32r | **45.22** | 13269 ms | 850 | 98.43 % | 54865 / 31764 / **1961** | 9.4e1 / 3.6e3 | ok |
| m4e755 | 4e755 | 400×225 | fexp | **22.47** | 26702 ms | 1704 | 98.43 % | 54865 / 31764 / **1961** | 9.4e1 / 3.6e3 | ok |
| m4e755 | 4e755 | 400×225 | dfexp | **10.54** | 56899 ms | 3624 | 5.74 % | 5163 / 0 / **0** | 6.2e-6 / 1.3e2 | ok |
| m4e755 | 4e755 | 400×225 | f64 | – | – | – | – | – | – | Pixelabstand 2^-2516 unter dem Bereich von f64 |
| m1e1135 | 1e1135 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-3776 unter dem Bereich von f32 |
| m1e1135 | 1e1135 | 400×225 | f32r | **40.80** | 30474 ms | 1944 | 99.25 % | 58644 / 29128 / **1551** | 1.8e2 / 5.1e3 | ok |
| m1e1135 | 1e1135 | 400×225 | fexp | **21.06** | 59052 ms | 3763 | 99.25 % | 58644 / 29128 / **1551** | 1.8e2 / 5.1e3 | ok |
| m1e1135 | 1e1135 | 400×225 | dfexp | **10.00** | 124379 ms | 7972 | 7.11 % | 6398 / 0 / **0** | 1.8e-5 / 1.5e2 | ok |
| m1e1135 | 1e1135 | 400×225 | f64 | – | – | – | – | – | – | Pixelabstand 2^-3776 unter dem Bereich von f64 |

- Szene s1e12 (Zoom 1e12, 800×450, maxiter 5000, Referenz 998 It.), Wahrheit plain (Cache), CPU k5 8 Threads: 0.00 Mrd. It/s

- Szene m1e30 (Zoom 1e30, 800×450, maxiter 100000, Referenz 3087 It.), Wahrheit plain (Cache), CPU k5 8 Threads: 0.00 Mrd. It/s

- Szene m4e40 (Zoom 4e40, 800×450, maxiter 200000, Referenz 5060 It.), Wahrheit plain (Cache), CPU k5 8 Threads: 0.00 Mrd. It/s

- Szene m1e97 (Zoom 1e97, 800×450 (jedes 3. Pixel), maxiter 1000000, Referenz 20353 It.), Wahrheit plain (neu gerechnet), CPU k5 8 Threads: 1.79 Mrd. It/s

- Szene m2e333 (Zoom 2e333, 800×450, maxiter 5000000, Referenz 162952 It.), Wahrheit bla53 (neu gerechnet), CPU k5 8 Threads: 68.27 Mrd. It/s (mit BLA, logische Iterationen)

- Szene m4e755 (Zoom 4e755, 400×225, maxiter 20000000, Referenz 651855 It.), Wahrheit bla53 (neu gerechnet), CPU k5 8 Threads: 287.41 Mrd. It/s (mit BLA, logische Iterationen)

- Szene m1e1135 (Zoom 1e1135, 400×225, maxiter 50000000, Referenz 1303804 It.), Wahrheit bla53 (neu gerechnet), CPU k5 8 Threads: 555.05 Mrd. It/s (mit BLA, logische Iterationen)


## K2: Bereichsgrenze von f32 (Ort m1e30, 400×225, maxiter 100.000)

| Szene | Zoom | Bild | Typ | Mrd. Pixel-It/s | GPU-Zeit | Submits | anderes n | davon fein / grob / **stabil** | \|Δμ\| p50 / p99 | Status |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---|
| m1e30 | 1e33 | 400×225 | f32 | **37.27** | 241 ms | 23 | 0.00 % | 0 / 0 / **0** | 0.0e0 / 0.0e0 | ok |
| m1e30 | 1e33 | 400×225 | f32r | **65.15** | 138 ms | 14 | 0.00 % | 0 / 0 / **0** | 0.0e0 / 0.0e0 | ok |
| m1e30 | 1e35 | 400×225 | f32 | **119.14** | 76 ms | 11 | 0.00 % | 0 / 0 / **0** | 0.0e0 / 0.0e0 | ok |
| m1e30 | 1e35 | 400×225 | f32r | **65.16** | 138 ms | 14 | 0.00 % | 0 / 0 / **0** | 0.0e0 / 0.0e0 | ok |
| m1e30 | 3e36 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-127 unter dem Bereich von f32 |
| m1e30 | 3e36 | 400×225 | f32r | **65.16** | 138 ms | 14 | 0.00 % | 0 / 0 / **0** | 0.0e0 / 0.0e0 | ok |
| m1e30 | 1e37 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-129 unter dem Bereich von f32 |
| m1e30 | 1e37 | 400×225 | f32r | **65.15** | 138 ms | 14 | 0.00 % | 0 / 0 / **0** | 0.0e0 / 0.0e0 | ok |
| m1e30 | 3e37 | 400×225 | f32 | – | – | – | – | – | – | Pixelabstand 2^-130 unter dem Bereich von f32 |
| m1e30 | 3e37 | 400×225 | f32r | **65.15** | 138 ms | 14 | 0.00 % | 0 / 0 / **0** | 0.0e0 / 0.0e0 | ok |

## K3: fortsetzbare Dispatches

### K3-A Zielzeit pro Submit (nvidia-vulkan, m4e40 800×450, Kompaktierung an, 1 Submit in der Schlange)

| Variante | Submits | GPU-Summe | Wand | Wand − GPU | Ø / max Submit (GPU) | Overhead/Submit | max Budget | Halbierungen | Mrd. It/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| f32r Ziel 8 ms | 35 | 207.7 ms | 217.9 ms | +10.2 ms (+4.9 %) | 5.94 / 8.26 ms | 0.291 ms | 33154 | 0 | 56.58 |
| f32r Ziel 16 ms | 22 | 210.1 ms | 216.3 ms | +6.3 ms (+3.0 %) | 9.55 / 15.91 ms | 0.285 ms | 67192 | 0 | 55.95 |
| f32r Ziel 33 ms | 15 | 209.8 ms | 214.7 ms | +5.0 ms (+2.4 %) | 13.98 / 32.87 ms | 0.330 ms | 117440 | 0 | 56.04 |
| f32r Ziel 100 ms | 11 | 214.0 ms | 220.2 ms | +6.2 ms (+2.9 %) | 19.45 / 84.72 ms | 0.566 ms | 153432 | 0 | 54.93 |
| dfexp Ziel 8 ms | 137 | 982.5 ms | 1040.4 ms | +57.9 ms (+5.9 %) | 7.17 / 7.87 ms | 0.423 ms | 11622 | 0 | 11.96 |
| dfexp Ziel 16 ms | 71 | 991.1 ms | 1022.6 ms | +31.5 ms (+3.2 %) | 13.96 / 15.79 ms | 0.443 ms | 22580 | 0 | 11.86 |
| dfexp Ziel 33 ms | 39 | 1007.9 ms | 1028.0 ms | +20.2 ms (+2.0 %) | 25.84 / 32.67 ms | 0.518 ms | 47034 | 0 | 11.66 |
| dfexp Ziel 100 ms | 19 | 1032.3 ms | 1040.2 ms | +7.8 ms (+0.8 %) | 54.33 / 99.67 ms | 0.411 ms | 140544 | 0 | 11.39 |

### K3-B One-shot (ein Dispatch, Budget = maxiter) gegen fortsetzbar (Ziel 16 ms), nvidia-vulkan

Nur Fälle, deren fortsetzbare GPU-Summe unter 120 ms liegt (Sicherheitsregel).

| Fall | fortsetzbar: Submits | GPU-Summe | Wand | One-shot: GPU | Wand | GPU-Mehrzeit fortsetzbar | Wand-Mehrzeit |
|---|---:|---:|---:|---:|---:|---:|---:|
| s1e12 f32 800×450 | 7 | 7.0 ms | 8.4 ms | 6.6 ms | 7.1 ms | +6.1 % | +19.0 % |
| s1e12 f32r 800×450 | 7 | 13.6 ms | 15.1 ms | 13.0 ms | 13.5 ms | +4.5 % | +12.3 % |
| s1e12 fexp 800×450 | 8 | 30.3 ms | 32.0 ms | 29.9 ms | 30.7 ms | +1.2 % | +4.2 % |
| m1e30 f32 800×450 | 12 | 52.9 ms | 55.7 ms | 47.5 ms | 47.9 ms | +11.6 % | +16.1 % |
| m1e30 f32r 800×450 | 15 | 101.5 ms | 105.8 ms | 87.6 ms | 88.5 ms | +15.8 % | +19.6 % |
| m1e30 f32 400×225 | 8 | 19.6 ms | 21.7 ms | 16.7 ms | 17.0 ms | +17.3 % | +27.4 % |
| m4e40 f32r 400×225 | 13 | 83.4 ms | 88.3 ms | 75.3 ms | 75.9 ms | +10.8 % | +16.4 % |

### K3-C/D Kompaktierung und Fertig-Erkennung (nvidia-vulkan, m4e40 800×450, f32r, Ziel 16 ms)

| Variante | Submits | GPU-Summe | Wand | Wand − GPU | Ø / max Submit (GPU) | Overhead/Submit | max Budget | Halbierungen | Mrd. It/s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| kompaktiert, Readback nach jedem Submit | 22 | 210.1 ms | 219.6 ms | +9.5 ms (+4.5 %) | 9.55 / 15.89 ms | 0.433 ms | 67050 | 0 | 55.95 |
| ohne Kompaktierung (alle Pixel pro Dispatch) | 200000 | 8162.6 ms | 35685.9 ms | +27523.3 ms (+337.2 %) | 0.04 / 20.39 ms | 0.138 ms | 200000 | 0 | 1.44 | ABBRUCH: max_submits 200000 erreicht
| kompaktiert, 2 Submits in der Schlange | 30 | 214.7 ms | 217.0 ms | +2.3 ms (+1.1 %) | 7.16 / 16.18 ms | 0.077 ms | 68998 | 0 | 54.75 |
| kompaktiert, 3 Submits in der Schlange | 37 | 208.7 ms | 211.0 ms | +2.2 ms (+1.1 %) | 5.64 / 16.43 ms | 0.060 ms | 68572 | 0 | 56.31 |
| kompaktiert, 2 in der Schlange, Ziel 33 ms | 23 | 211.8 ms | 213.3 ms | +1.5 ms (+0.7 %) | 9.21 / 33.36 ms | 0.067 ms | 118448 | 0 | 55.50 |

### K3-F Zwischenstände für die progressive Anzeige (nvidia-vulkan, m4e40, f32r, Ziel 16 ms)

| nach Submit | fertige Pixel | Bild |
|---:|---:|---|
| 3 | 0.0 % | `output/progress_vulkan_03.png` |
| 6 | 0.0 % | `output/progress_vulkan_06.png` |
| 10 | 0.0 % | `output/progress_vulkan_10.png` |
| 15 | 52.4 % | `output/progress_vulkan_15.png` |
| 22 (fertig) | 100 % | |

Budget-Verlauf (Submit: Budget, aktive Pixel danach, GPU-ms):

`1: 2, 360000, 0.1; 2: 8, 360000, 0.1; 3: 32, 360000, 0.2; 4: 128, 360000, 0.7; 5: 512, 360000, 2.7; 6: 2048, 360000, 10.6; 7: 3029, 360000, 15.6; 8: 3049, 360000, 15.7; 9: 3058, 360000, 15.8; 10: 3051, 360000, 15.7; 11: 3033, 360000, 15.7; 12: 2978, 360000, 15.4; 13: 2990, 360000, 15.7; 14: 2943, 351531, 15.3; 15: 2940, 171402, 15.7; 16: 2921, 58991, 7.8; 17: 5774, 19610, 5.6; 18: 11548, 8122, 4.7; 19: 23096, 5155, 6.3; 20: 46192, 4242, 11.4; 21: 61097, 3969, 14.3; 22: 66512, 0, 4.7; `

Laufzeit dieses Teils: 696 s
