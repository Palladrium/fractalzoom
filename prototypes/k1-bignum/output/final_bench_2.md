# K1 Benchmark (vorläufig)

Varianten: **Rust gen.** = portabler u128-Code, generisches x86-64; **Rust nat.** = derselbe Code mit `-C target-cpu=native`; **ADX** = BMI2/ADX-Assemblerkern (mulx/adcx/adox) per Laufzeitweiche im generischen Build. Zeiten: Bestwert von 5 Messblöcken. GMP über gmpy2 (Python-Overhead abgezogen).

## Quadrat: µs pro Festkomma-Operation

„kurz“ = nur obere Hälfte (Schulbuch-kurz bzw. Mulders), „voll“ = volles Produkt (Karatsuba/Toom-3) und Abschneiden. dashu und GMP mpz: volles Produkt + Shift; MPFR: Gleitkomma mit gleicher Mantissenlänge.

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0.120 | 0.148 | 0.129 | 0.152 | 0.088 | 0.106 | 0.229 | 0.074 | 0.137 | 1.19 | 1.62 |
| 3300 | 0.716 | 1.126 | 0.726 | 1.142 | 0.441 | 0.679 | 1.059 | 0.723 | 0.556 | 0.79 | 1.29 |
| 10000 | 4.971 | 7.317 | 5.119 | 7.517 | 2.765 | 4.856 | 6.332 | 3.651 | 2.850 | 0.97 | 1.74 |
| 33000 | 34.30 | 47.02 | 34.94 | 47.97 | 23.50 | 33.17 | 41.06 | 20.52 | 17.80 | 1.32 | 1.93 |
| 100000 | 193.80 | 253.32 | 191.69 | 264.56 | 140.11 | 190.51 | 227.79 | 96.04 | 89.24 | 1.57 | 2.17 |

## Multiplikation: µs pro Festkomma-Operation

„kurz“ = nur obere Hälfte (Schulbuch-kurz bzw. Mulders), „voll“ = volles Produkt (Karatsuba/Toom-3) und Abschneiden. dashu und GMP mpz: volles Produkt + Shift; MPFR: Gleitkomma mit gleicher Mantissenlänge.

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0.177 | 0.209 | 0.184 | 0.207 | 0.118 | 0.145 | 0.296 | 0.160 | 0.223 | 0.74 | 1.10 |
| 3300 | 1.263 | 1.567 | 1.274 | 1.533 | 0.701 | 1.129 | 1.607 | 1.143 | 0.944 | 0.74 | 1.34 |
| 10000 | 7.474 | 9.935 | 7.412 | 9.460 | 5.146 | 7.201 | 9.312 | 5.796 | 4.800 | 1.07 | 1.56 |
| 33000 | 50.96 | 62.51 | 49.62 | 61.05 | 37.71 | 48.51 | 59.22 | 32.21 | 29.88 | 1.26 | 1.71 |
| 100000 | 284.17 | 336.53 | 277.93 | 334.63 | 228.14 | 261.82 | 317.89 | 155.14 | 137.66 | 1.66 | 2.06 |

## Referenzorbit: Iterationen pro Sekunde

Bestes Verfahren je Spalte (in Klammern; V1 = x², y², xy; V2 = (x+y)(x−y), xy; V3 = x², y², (x+y)²; kurz/voll wie oben). 3T = Hauptthread + 2 Worker (bei V2: 2 Threads). Der Orbit wird als floatexp gespeichert, Fluchttest jede Iteration. GMP: mpz-Festkomma (V1).

| Zoom | Bits | Rust gen. 1T | Rust nat. 1T | ADX 1T | ADX 3T | dashu 1T | GMP Python-Schleife | GMP nur Ops | Faktor ADX 1T / GMP | Faktor ADX 3T / GMP | 1 Mio. It. ADX 1T | 1 Mio. It. ADX 3T | 1 Mio. It. GMP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 3392 | 382877 (V3/short) | 397756 (V3/short) | 601480 (V3/short) | 974701 (V3/short) | 242977 | 333760 | 382891 | 0.64 | 0.39 | 1.7 s | 1.0 s | 2.6 s |
| 1e3000 | 10048 | 63102 (V2/short) | 64442 (V2/short) | 108404 (V3/short) | 230730 (V3/short) | 42778 | 72005 | 74593 | 0.69 | 0.32 | 9.2 s | 4.3 s | 13.4 s |
| 1e10000 | 33344 | 9235 (V2/short) | 9548 (V2/short) | 13178 (V3/short) | 34359 (V3/short) | 6731 | 12993 | 13219 | 1.00 | 0.38 | 75.9 s | 29.1 s | 75.6 s |

## Referenzorbit, alle Varianten, Rust generisch: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 2.992 | 4.075 | 2.934 | 3.452 | 2.612 | 3.666 | 1.911 | 2.112 | 1.864 | 2.084 | 1.263 | 1.618 |
| 1e3000 | 18.16 | 25.44 | 15.85 | 21.22 | 16.16 | 23.10 | 8.596 | 11.54 | 8.720 | 11.09 | 6.476 | 8.950 |
| 1e10000 | 126.62 | 161.92 | 108.28 | 131.38 | 108.43 | 148.31 | 55.19 | 68.39 | 56.14 | 67.95 | 39.67 | 53.49 |

## Referenzorbit, alle Varianten, Rust native: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 2.978 | 4.146 | 2.904 | 3.382 | 2.514 | 3.782 | 1.906 | 2.078 | 1.844 | 2.034 | 1.316 | 1.679 |
| 1e3000 | 18.43 | 25.10 | 15.52 | 20.05 | 16.39 | 23.24 | 8.300 | 11.06 | 8.480 | 10.95 | 7.192 | 9.115 |
| 1e10000 | 125.07 | 164.06 | 104.74 | 128.94 | 109.82 | 151.50 | 54.51 | 69.09 | 54.83 | 67.49 | 40.50 | 54.37 |

## Referenzorbit, alle Varianten, ADX: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 1.862 | 2.776 | 1.678 | 2.549 | 1.663 | 2.419 | 1.244 | 1.619 | 1.260 | 1.620 | 1.026 | 1.209 |
| 1e3000 | 11.15 | 17.63 | 10.94 | 15.01 | 9.225 | 15.51 | 6.749 | 8.584 | 6.770 | 8.404 | 4.334 | 6.253 |
| 1e10000 | 90.00 | 119.49 | 80.66 | 99.05 | 75.88 | 105.41 | 41.58 | 52.02 | 42.56 | 52.12 | 29.10 | 38.59 |

## Crossover 1 Thread gegen 3 Threads, ADX (µs pro Iteration, kurzes Produkt)

| Bits | V1 1T | V1 3T | V2 1T | V2 2T | V3 1T | V3 3T | Speedup V3 3T/1T | Speedup bestes MT / bestes 1T |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 0.131 | 0.185 | 0.104 | 0.171 | 0.146 | 0.185 | 0.79 | 0.61 |
| 512 | 0.193 | 0.227 | 0.165 | 0.211 | 0.200 | 0.239 | 0.84 | 0.78 |
| 768 | 0.270 | 0.297 | 0.233 | 0.289 | 0.278 | 0.324 | 0.86 | 0.81 |
| 1024 | 0.368 | 0.323 | 0.315 | 0.314 | 0.369 | 0.360 | 1.03 | 1.00 |
| 1536 | 0.597 | 0.476 | 0.518 | 0.498 | 0.573 | 0.447 | 1.28 | 1.16 |
| 2048 | 0.869 | 0.659 | 0.780 | 0.666 | 0.836 | 0.579 | 1.44 | 1.35 |
| 3072 | 1.559 | 1.103 | 1.420 | 1.019 | 1.428 | 0.885 | 1.61 | 1.60 |
| 4096 | 2.459 | 1.675 | 2.270 | 1.602 | 2.205 | 1.381 | 1.60 | 1.60 |
| 6144 | 4.712 | 3.038 | 4.557 | 2.900 | 4.105 | 2.291 | 1.79 | 1.79 |
| 8192 | 7.904 | 4.784 | 7.512 | 4.584 | 6.607 | 3.370 | 1.96 | 1.96 |
| 12288 | 16.30 | 9.489 | 15.74 | 9.263 | 13.15 | 5.833 | 2.25 | 2.25 |

GMP: Python-Overhead pro Ausdruck (57 ns, gemessen mit 1-Limb-Operanden) ist von den Op-Zeiten abgezogen. „GMP nur Ops“ = 2·(x·x)>>s + (x·y)>>(s−1) + 5 Additionen, ohne Schleifen- und Speicher-Overhead.

