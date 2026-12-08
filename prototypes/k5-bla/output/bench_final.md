# K5 Benchmark (vorläufig)

Ryzen 7 5700G, 8 Rayon-Threads, Bild 800×450, Standard-ε = 2^-40, Fluchtradius 1000. Referenz mit Ball-Periodenstopp. Zeiten vorläufig (Rechner nicht exklusiv).

## Szenen und Referenzorbit

| Szene | Zoom | Ort | maxiter | Pixeltyp | Präzision (Bit) | log2 Pixelabstand | Referenz-Iterationen (Ende) | Zeit Referenz | Orbit-Speicher (MB) |
|---|---|---|---:|---|---:|---:|---:|---:|---:|
| s1e12 | 1e12 | Seahorse Valley | 5000 | f64 | 103 | -47 | 998 (Period) | 1 ms | 0.0 |
| m1e30 | 1e30 | Minibrot p3087 | 100000 | f64 | 163 | -106 | 3087 (Period) | 7 ms | 0.0 |
| m4e40 | 4e40 | Minibrot p5060 | 200000 | f64 | 198 | -142 | 5060 (Period) | 10 ms | 0.1 |
| m1e97 | 1e97 | Minibrot p20353 | 1000000 | f64 | 386 | -329 | 20353 (Period) | 42 ms | 0.3 |
| m2e333 | 2e333 | Minibrot p162952 | 5000000 | floatexp | 1171 | -1114 | 162952 (Period) | 400 ms | 5.2 |
| m4e755 | 4e755 | Minibrot p651855 | 20000000 | floatexp | 2574 | -2517 | 651855 (Period) | 2.91 s | 20.9 |
| m1e1135 | 1e1135 | Minibrot p1303804 | 50000000 | floatexp | 3834 | -3777 | 1303804 (Period) | 8.62 s | 41.7 |

## BLA-Tabelle (ε = 2^-40)

| Szene | Typ | Ebenen | Einträge | Speicher (MB) | Byte/Eintrag | Aufbauzeit |
|---|---|---:|---:|---:|---:|---:|
| s1e12 | f64 | 9 | 990 | 0.0 | 40 | 0 ms |
| m1e30 | f64 | 11 | 3081 | 0.1 | 40 | 0 ms |
| m4e40 | f64 | 12 | 5052 | 0.2 | 40 | 0 ms |
| m1e97 | f64 | 14 | 20346 | 0.8 | 40 | 1 ms |
| m2e333 | floatexp | 17 | 162941 | 13.0 | 80 | 5 ms |
| m4e755 | floatexp | 19 | 651843 | 52.1 | 80 | 18 ms |
| m1e1135 | floatexp | 20 | 1303789 | 104.3 | 80 | 32 ms |

## Rendern 800×450

| Szene | mit BLA | ohne BLA | Messung ohne BLA | Speedup | Pixel-Iter/s mit BLA | Pixel-Iter/s ohne BLA |
|---|---:|---:|---|---:|---:|---:|
| s1e12 | 429 ms | 406 ms | ganzes Bild | **1×** | 1.72 Mrd. | 1.82 Mrd. |
| m1e30 | 606 ms | 2.96 s | ganzes Bild | **5×** | 8.84 Mrd. | 1.81 Mrd. |
| m4e40 | 674 ms | 6.61 s | ganzes Bild | **10×** | 17.44 Mrd. | 1.78 Mrd. |
| m1e97 | 650 ms | 30.59 s | jedes 3. Pixel (120000 Px), hochgerechnet | **47×** | 84.54 Mrd. | 1.80 Mrd. |
| m2e333 | 5.00 s | 1911.87 s | jedes 97. Pixel (3711 Px), hochgerechnet | **382×** | 104.25 Mrd. | 0.27 Mrd. |
| m4e755 | 5.16 s | 8708.08 s | jedes 401. Pixel (898 Px), hochgerechnet | **1688×** | 465.19 Mrd. | 0.28 Mrd. |
| m1e1135 | 5.47 s | 17585.92 s | jedes 1009. Pixel (357 Px), hochgerechnet | **3216×** | 909.68 Mrd. | 0.28 Mrd. |

## BLA gegen ohne BLA (dieselben Pixel; Chaos-Test per Perturbation ohne BLA an c ± s Pixel)

| Szene | verglichene Pixel | anderes n | davon chaotisch ≤ 1e-8 px | chaotisch nur bei 1e-4 px | stabil (Verdacht) | mittl. \|Δμ\| bei gleichem n | Median \|Δμ\| |
|---|---:|---:|---:|---:|---:|---:|---:|
| s1e12 | 360000 | 0 (0.00 %) | 0 | 0 | 0 | 0.0e0 | 0.0e0 |
| m1e30 | 360000 | 4506 (1.25 %) | 4504 | 2 | 0 | 1.4e-3 | 0.0e0 |
| m4e40 | 360000 | 4266 (1.19 %) | 4263 | 3 | 0 | 1.3e-3 | 0.0e0 |
| m1e97 | 120000 | 1313 (1.09 %) | 1312 | 1 | 0 | 1.2e-3 | 0.0e0 |
| m2e333 | 3711 | 64 (1.72 %) | 64 | 0 | 0 | 2.0e-3 | 0.0e0 |
| m4e755 | 898 | 28 (3.12 %) | 28 | 0 | 0 | 6.3e-3 | 0.0e0 |
| m1e1135 | 357 | 16 (4.48 %) | 16 | 0 | 0 | 8.8e-3 | 0.0e0 |

## Schritte pro Pixel (mit BLA)

| Szene | Iterationen/Pixel | BLA-Sprünge/Pixel | Ø Sprunglänge | Perturbationsschritte/Pixel | davon nach letztem Sprung | davon mit \|z\| > 1e-290 | Rebases/Pixel | innen |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| s1e12 | 2049 | 0.0 | 0 | 2049.1 | 100 % | – | 7.05 | 0.00 % |
| m1e30 | 14887 | 189.9 | 66 | 2311.0 | 81 % | – | 10.90 | 0.12 % |
| m4e40 | 32650 | 236.3 | 127 | 2540.7 | 79 % | – | 12.56 | 1.09 % |
| m1e97 | 152562 | 236.0 | 637 | 2260.8 | 79 % | – | 13.81 | 0.79 % |
| m2e333 | 1448708 | 285.2 | 5071 | 2251.9 | 79 % | 100 % | 15.46 | 0.64 % |
| m4e755 | 6666595 | 327.1 | 20375 | 2211.2 | 79 % | 100 % | 16.76 | 0.84 % |
| m1e1135 | 13816707 | 353.9 | 39030 | 2241.3 | 79 % | 99 % | 17.35 | 0.53 % |

## ε-Reihe (Vergleich jeweils gegen dieselbe Rechnung ohne BLA)

| Szene | Typ | ε | Aufbau | mit BLA | Speedup | BLA-Sprünge/Pixel | Perturbation/Pixel | Pixel mit anderem n | mittl. \|Δμ\| bei gleichem n |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| m4e40 | f64 | 2^-24 | 0 ms | 344 ms | **19×** | 184.8 | 942.2 | 10.31 % | 1.3e-2 |
| m4e40 | f64 | 2^-32 | 0 ms | 503 ms | **13×** | 216.6 | 1664.4 | 3.43 % | 4.0e-3 |
| m4e40 | f64 | 2^-40 | 0 ms | 712 ms | **9×** | 236.3 | 2540.7 | 1.19 % | 1.3e-3 |
| m4e40 | f64 | 2^-48 | 0 ms | 932 ms | **7×** | 256.6 | 3550.4 | 0.53 % | 5.7e-4 |
| m4e40 | f64 | 2^-53 | 0 ms | 1.16 s | **6×** | 284.8 | 4240.0 | 0.51 % | 5.9e-4 |
| m1e97 | f64 | 2^-24 | 1 ms | 314 ms | **97×** | 186.4 | 853.7 | 9.62 % | 1.2e-2 |
| m1e97 | f64 | 2^-32 | 1 ms | 487 ms | **63×** | 215.6 | 1482.7 | 3.23 % | 3.7e-3 |
| m1e97 | f64 | 2^-40 | 1 ms | 677 ms | **45×** | 236.0 | 2260.8 | 1.09 % | 1.2e-3 |
| m1e97 | f64 | 2^-48 | 1 ms | 887 ms | **34×** | 258.9 | 3142.5 | 0.85 % | 1.1e-3 |
| m1e97 | f64 | 2^-53 | 1 ms | 1.03 s | **30×** | 276.2 | 3741.6 | 0.85 % | 1.1e-3 |
| m2e333 | floatexp | 2^-24 | 5 ms | 2.24 s | **854×** | 234.0 | 857.7 | 8.84 % | 1.3e-2 |
| m2e333 | floatexp | 2^-32 | 5 ms | 3.43 s | **558×** | 264.0 | 1480.3 | 3.07 % | 4.0e-3 |
| m2e333 | floatexp | 2^-40 | 5 ms | 4.89 s | **391×** | 285.2 | 2251.9 | 1.72 % | 2.0e-3 |
| m2e333 | floatexp | 2^-48 | 6 ms | 6.54 s | **292×** | 309.3 | 3121.7 | 1.75 % | 2.2e-3 |
| m2e333 | floatexp | 2^-53 | 5 ms | 7.53 s | **254×** | 328.0 | 3714.6 | 1.75 % | 2.2e-3 |

## floatexp gemischt: Perturbationsschritte mit |z| > 2^-480 in f64 (ε = 2^-40)

| Szene | floatexp mit BLA | gemischt mit BLA | Gewinn | Perturbationsschritte in f64 | Pixel mit anderem n als floatexp | max \|Δμ\| bei gleichem n | Speedup gegen ohne BLA |
|---|---:|---:|---:|---:|---:|---:|---:|
| m2e333 | 5.00 s | 1.85 s | **2.7×** | 99 % | 0 | 0.0e0 | **1033×** |
| m4e755 | 5.16 s | 2.51 s | **2.1×** | 99 % | 0 | 0.0e0 | **3473×** |
| m1e1135 | 5.47 s | 2.73 s | **2.0×** | 99 % | 0 | 0.0e0 | **6439×** |

## Untere Tabellenebenen weglassen (Speicher gegen Zeit, ε = 2^-40)

| Szene | unterste Ebene | Einträge | Speicher (MB) | mit BLA | BLA-Sprünge/Pixel | Perturbation/Pixel |
|---|---|---:|---:|---:|---:|---:|
| m1e1135 | 1 (Sprünge ab 2) | 1303789 | 104.3 | 5.40 s | 353.9 | 2241.3 |
| m1e1135 | 3 (Sprünge ab 8) | 325938 | 26.1 | 5.34 s | 252.1 | 2536.3 |
| m1e1135 | 5 (Sprünge ab 32) | 81476 | 6.5 | 6.62 s | 150.3 | 3726.3 |
| m1e1135 | 8 (Sprünge ab 256) | 10177 | 0.8 | 11.51 s | 97.5 | 7413.1 |

## f64 gegen floatexp am selben Ort

| Szene | mit BLA f64 | mit BLA floatexp | Pixel-Iter/s ohne BLA f64 | ohne BLA floatexp | Faktor mit / ohne BLA |
|---|---:|---:|---:|---:|---:|
| m4e40 | 674 ms | 5.10 s | 1.78 Mrd. | 0.25 Mrd. | 7.6× / 7.2× |
| m1e97 | 650 ms | 4.63 s | 1.80 Mrd. | 0.27 Mrd. | 7.1× / 6.6× |

## Periodenstopp an / aus

| Szene | Referenz-Iterationen | BLA-Speicher | Zeit Referenz | mit BLA | Perturbation/Pixel |
|---|---:|---:|---:|---:|---:|
| m4e40 | 5060 / 200000 | 0.2 / 8.0 MB | 10 ms / 366 ms | 674 ms / 726 ms | 2540.7 / 2540.7 |
| m1e97 | 20353 / 1000000 | 0.8 / 40.0 MB | 42 ms / 1.95 s | 650 ms / 744 ms | 2260.8 / 2266.7 |

Gesamtlaufzeit bench: 203 s
