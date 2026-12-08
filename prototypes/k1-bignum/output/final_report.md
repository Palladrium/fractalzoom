# K1 Benchmark (vorläufig)

Varianten: **Rust gen.** = portabler u128-Code, generisches x86-64; **Rust nat.** = derselbe Code mit `-C target-cpu=native`; **ADX** = BMI2/ADX-Assemblerkern (mulx/adcx/adox) per Laufzeitweiche im generischen Build. Zeiten: Bestwert von 5 Messblöcken. GMP über gmpy2 (Python-Overhead abgezogen).

## Quadrat: µs pro Festkomma-Operation

„kurz“ = nur obere Hälfte (Schulbuch-kurz bzw. Mulders), „voll“ = volles Produkt (Karatsuba/Toom-3) und Abschneiden. dashu und GMP mpz: volles Produkt + Shift; MPFR: Gleitkomma mit gleicher Mantissenlänge.

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0.120 | 0.148 | 0.129 | 0.151 | 0.088 | 0.106 | 0.224 | 0.073 | 0.137 | 1.20 | 1.63 |
| 3300 | 0.716 | 1.123 | 0.726 | 1.141 | 0.440 | 0.677 | 1.051 | 0.718 | 0.556 | 0.79 | 1.29 |
| 10000 | 4.971 | 7.312 | 5.051 | 7.486 | 2.744 | 4.852 | 6.332 | 3.651 | 2.845 | 0.96 | 1.75 |
| 33000 | 34.19 | 47.02 | 34.67 | 47.95 | 23.50 | 33.17 | 41.06 | 20.47 | 17.44 | 1.35 | 1.96 |
| 100000 | 193.57 | 253.32 | 191.69 | 260.18 | 138.57 | 186.14 | 226.07 | 96.04 | 88.77 | 1.56 | 2.18 |

## Multiplikation: µs pro Festkomma-Operation

„kurz“ = nur obere Hälfte (Schulbuch-kurz bzw. Mulders), „voll“ = volles Produkt (Karatsuba/Toom-3) und Abschneiden. dashu und GMP mpz: volles Produkt + Shift; MPFR: Gleitkomma mit gleicher Mantissenlänge.

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0.177 | 0.206 | 0.184 | 0.207 | 0.118 | 0.144 | 0.296 | 0.158 | 0.223 | 0.75 | 1.12 |
| 3300 | 1.263 | 1.567 | 1.274 | 1.533 | 0.701 | 1.129 | 1.606 | 1.116 | 0.940 | 0.75 | 1.34 |
| 10000 | 7.474 | 9.935 | 7.304 | 9.460 | 5.067 | 7.107 | 9.201 | 5.746 | 4.800 | 1.06 | 1.56 |
| 33000 | 50.96 | 62.51 | 49.62 | 61.05 | 37.57 | 48.10 | 59.22 | 31.94 | 29.67 | 1.27 | 1.72 |
| 100000 | 284.17 | 336.07 | 277.93 | 331.76 | 221.53 | 261.44 | 317.89 | 152.52 | 136.47 | 1.62 | 2.08 |

## Referenzorbit: Iterationen pro Sekunde

Bestes Verfahren je Spalte (in Klammern; V1 = x², y², xy; V2 = (x+y)(x−y), xy; V3 = x², y², (x+y)²; kurz/voll wie oben). 3T = Hauptthread + 2 Worker (bei V2: 2 Threads). Der Orbit wird als floatexp gespeichert, Fluchttest jede Iteration. GMP: mpz-Festkomma (V1).

| Zoom | Bits | Rust gen. 1T | Rust nat. 1T | ADX 1T | ADX 3T | dashu 1T | GMP Python-Schleife | GMP nur Ops | Faktor ADX 1T / GMP | Faktor ADX 3T / GMP | 1 Mio. It. ADX 1T | 1 Mio. It. ADX 3T | 1 Mio. It. GMP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 3392 | 400490 (V3/short) | 397756 (V3/short) | 601480 (V3/short) | 1042126 (V3/short) | 242977 | 335157 | 382891 | 0.64 | 0.37 | 1.7 s | 1.0 s | 2.6 s |
| 1e3000 | 10048 | 63102 (V2/short) | 64442 (V2/short) | 109584 (V3/short) | 230730 (V3/short) | 43048 | 72005 | 75061 | 0.68 | 0.33 | 9.1 s | 4.3 s | 13.3 s |
| 1e10000 | 33344 | 9302 (V2/short) | 9566 (V2/short) | 13178 (V3/short) | 34815 (V3/short) | 6731 | 12993 | 13219 | 1.00 | 0.38 | 75.9 s | 28.7 s | 75.6 s |

## Referenzorbit, alle Varianten, Rust generisch: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 2.979 | 4.075 | 2.889 | 3.452 | 2.497 | 3.666 | 1.863 | 2.112 | 1.787 | 2.084 | 1.263 | 1.618 |
| 1e3000 | 18.15 | 25.34 | 15.85 | 21.01 | 16.05 | 22.97 | 8.596 | 11.42 | 8.720 | 11.09 | 6.427 | 8.950 |
| 1e10000 | 124.04 | 161.92 | 107.50 | 130.73 | 108.43 | 147.98 | 55.19 | 67.60 | 56.14 | 67.95 | 39.67 | 53.49 |

## Referenzorbit, alle Varianten, Rust native: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 2.976 | 4.107 | 2.883 | 3.382 | 2.514 | 3.782 | 1.857 | 2.078 | 1.844 | 1.967 | 1.309 | 1.679 |
| 1e3000 | 18.21 | 25.10 | 15.52 | 20.04 | 16.38 | 23.24 | 8.300 | 11.06 | 8.480 | 10.85 | 6.709 | 8.974 |
| 1e10000 | 125.07 | 163.51 | 104.54 | 128.94 | 109.10 | 150.40 | 54.17 | 67.47 | 54.65 | 66.64 | 39.83 | 54.37 |

## Referenzorbit, alle Varianten, ADX: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 1.823 | 2.776 | 1.678 | 2.546 | 1.663 | 2.407 | 1.220 | 1.619 | 1.139 | 1.620 | 0.960 | 1.209 |
| 1e3000 | 11.15 | 17.46 | 10.94 | 14.99 | 9.125 | 15.51 | 6.749 | 8.433 | 6.369 | 8.327 | 4.334 | 6.240 |
| 1e10000 | 90.00 | 119.49 | 80.31 | 99.05 | 75.88 | 105.41 | 41.58 | 51.82 | 42.54 | 52.12 | 28.72 | 38.59 |

## Crossover 1 Thread gegen 3 Threads, ADX (µs pro Iteration, kurzes Produkt)

| Bits | V1 1T | V1 3T | V2 1T | V2 2T | V3 1T | V3 3T | Speedup V3 3T/1T | Speedup bestes MT / bestes 1T |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 0.129 | 0.185 | 0.102 | 0.157 | 0.142 | 0.185 | 0.77 | 0.65 |
| 512 | 0.190 | 0.227 | 0.161 | 0.197 | 0.200 | 0.221 | 0.91 | 0.81 |
| 768 | 0.270 | 0.272 | 0.233 | 0.276 | 0.278 | 0.286 | 0.97 | 0.86 |
| 1024 | 0.364 | 0.323 | 0.315 | 0.314 | 0.369 | 0.343 | 1.08 | 1.00 |
| 1536 | 0.597 | 0.476 | 0.518 | 0.498 | 0.573 | 0.447 | 1.28 | 1.16 |
| 2048 | 0.860 | 0.650 | 0.778 | 0.666 | 0.829 | 0.570 | 1.45 | 1.36 |
| 3072 | 1.559 | 1.103 | 1.420 | 1.019 | 1.428 | 0.871 | 1.64 | 1.63 |
| 4096 | 2.459 | 1.675 | 2.270 | 1.602 | 2.201 | 1.289 | 1.71 | 1.71 |
| 6144 | 4.712 | 3.038 | 4.537 | 2.900 | 4.104 | 2.256 | 1.82 | 1.82 |
| 8192 | 7.783 | 4.784 | 7.512 | 4.584 | 6.538 | 3.279 | 1.99 | 1.99 |
| 12288 | 16.27 | 9.463 | 15.74 | 9.209 | 12.97 | 5.833 | 2.22 | 2.22 |

GMP: Python-Overhead pro Ausdruck (56 ns, gemessen mit 1-Limb-Operanden) ist von den Op-Zeiten abgezogen. „GMP nur Ops“ = 2·(x·x)>>s + (x·y)>>(s−1) + 5 Additionen, ohne Schleifen- und Speicher-Overhead.

