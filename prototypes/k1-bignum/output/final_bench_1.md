# K1 Benchmark (vorläufig)

Varianten: **Rust gen.** = portabler u128-Code, generisches x86-64; **Rust nat.** = derselbe Code mit `-C target-cpu=native`; **ADX** = BMI2/ADX-Assemblerkern (mulx/adcx/adox) per Laufzeitweiche im generischen Build. Zeiten: Bestwert von 5 Messblöcken. GMP über gmpy2 (Python-Overhead abgezogen).

## Quadrat: µs pro Festkomma-Operation

„kurz“ = nur obere Hälfte (Schulbuch-kurz bzw. Mulders), „voll“ = volles Produkt (Karatsuba/Toom-3) und Abschneiden. dashu und GMP mpz: volles Produkt + Shift; MPFR: Gleitkomma mit gleicher Mantissenlänge.

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0.122 | 0.150 | 0.129 | 0.151 | 0.090 | 0.109 | 0.224 | 0.073 | 0.140 | 1.22 | 1.66 |
| 3300 | 0.716 | 1.123 | 0.733 | 1.141 | 0.440 | 0.677 | 1.051 | 0.718 | 0.557 | 0.79 | 1.28 |
| 10000 | 4.981 | 7.312 | 5.051 | 7.486 | 2.744 | 4.852 | 6.366 | 3.667 | 2.845 | 0.96 | 1.75 |
| 33000 | 34.19 | 47.31 | 34.67 | 47.95 | 23.66 | 33.19 | 41.54 | 20.47 | 17.44 | 1.36 | 1.96 |
| 100000 | 193.57 | 254.86 | 192.38 | 260.18 | 138.57 | 186.14 | 226.07 | 96.59 | 88.77 | 1.56 | 2.18 |

## Multiplikation: µs pro Festkomma-Operation

„kurz“ = nur obere Hälfte (Schulbuch-kurz bzw. Mulders), „voll“ = volles Produkt (Karatsuba/Toom-3) und Abschneiden. dashu und GMP mpz: volles Produkt + Shift; MPFR: Gleitkomma mit gleicher Mantissenlänge.

| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1000 | 0.180 | 0.206 | 0.186 | 0.207 | 0.118 | 0.144 | 0.296 | 0.158 | 0.226 | 0.75 | 1.13 |
| 3300 | 1.273 | 1.579 | 1.282 | 1.533 | 0.701 | 1.139 | 1.606 | 1.116 | 0.940 | 0.75 | 1.35 |
| 10000 | 7.616 | 10.02 | 7.304 | 9.696 | 5.067 | 7.107 | 9.201 | 5.746 | 4.820 | 1.05 | 1.58 |
| 33000 | 51.19 | 62.77 | 49.97 | 61.35 | 37.57 | 48.10 | 59.38 | 31.94 | 29.67 | 1.27 | 1.73 |
| 100000 | 285.92 | 336.07 | 278.53 | 331.76 | 221.53 | 261.44 | 320.79 | 152.52 | 136.47 | 1.62 | 2.10 |

## Referenzorbit: Iterationen pro Sekunde

Bestes Verfahren je Spalte (in Klammern; V1 = x², y², xy; V2 = (x+y)(x−y), xy; V3 = x², y², (x+y)²; kurz/voll wie oben). 3T = Hauptthread + 2 Worker (bei V2: 2 Threads). Der Orbit wird als floatexp gespeichert, Fluchttest jede Iteration. GMP: mpz-Festkomma (V1).

| Zoom | Bits | Rust gen. 1T | Rust nat. 1T | ADX 1T | ADX 3T | dashu 1T | GMP Python-Schleife | GMP nur Ops | Faktor ADX 1T / GMP | Faktor ADX 3T / GMP | 1 Mio. It. ADX 1T | 1 Mio. It. ADX 3T | 1 Mio. It. GMP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 3392 | 400490 (V3/short) | 396248 (V3/short) | 600607 (V3/short) | 1042126 (V3/short) | 240128 | 335157 | 380465 | 0.63 | 0.37 | 1.7 s | 1.0 s | 2.6 s |
| 1e3000 | 10048 | 62900 (V2/short) | 62609 (V2/short) | 109584 (V3/short) | 226723 (V3/short) | 43048 | 71552 | 75061 | 0.68 | 0.33 | 9.1 s | 4.4 s | 13.3 s |
| 1e10000 | 33344 | 9302 (V2/short) | 9566 (V2/short) | 13148 (V3/short) | 34815 (V3/short) | 6716 | 12975 | 13185 | 1.00 | 0.38 | 76.1 s | 28.7 s | 75.8 s |

## Referenzorbit, alle Varianten, Rust generisch: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 2.979 | 4.217 | 2.889 | 3.475 | 2.497 | 3.692 | 1.863 | 2.127 | 1.787 | 2.101 | 1.269 | 1.649 |
| 1e3000 | 18.15 | 25.34 | 15.90 | 21.01 | 16.05 | 22.97 | 8.643 | 11.42 | 9.063 | 11.17 | 6.427 | 9.101 |
| 1e10000 | 124.04 | 164.68 | 107.50 | 130.73 | 108.70 | 147.98 | 56.00 | 67.60 | 57.47 | 68.67 | 40.21 | 53.76 |

## Referenzorbit, alle Varianten, Rust native: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 2.976 | 4.107 | 2.883 | 3.458 | 2.524 | 3.829 | 1.857 | 2.086 | 1.851 | 1.967 | 1.309 | 1.701 |
| 1e3000 | 18.21 | 25.48 | 15.97 | 20.04 | 16.38 | 23.87 | 8.538 | 11.18 | 8.611 | 10.85 | 6.709 | 8.974 |
| 1e10000 | 125.65 | 163.51 | 104.54 | 129.80 | 109.10 | 150.40 | 54.17 | 67.47 | 54.65 | 66.64 | 39.83 | 55.24 |

## Referenzorbit, alle Varianten, ADX: µs pro Iteration

| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1e1000 | 1.823 | 2.776 | 1.704 | 2.546 | 1.665 | 2.407 | 1.220 | 1.619 | 1.139 | 1.667 | 0.960 | 1.253 |
| 1e3000 | 11.17 | 17.46 | 11.16 | 14.99 | 9.125 | 15.60 | 6.751 | 8.433 | 6.369 | 8.327 | 4.411 | 6.240 |
| 1e10000 | 91.14 | 121.21 | 80.31 | 99.47 | 76.06 | 106.18 | 42.48 | 51.82 | 42.54 | 52.24 | 28.72 | 40.64 |

## Crossover 1 Thread gegen 3 Threads, ADX (µs pro Iteration, kurzes Produkt)

| Bits | V1 1T | V1 3T | V2 1T | V2 2T | V3 1T | V3 3T | Speedup V3 3T/1T | Speedup bestes MT / bestes 1T |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 0.129 | 0.194 | 0.102 | 0.157 | 0.142 | 0.191 | 0.74 | 0.65 |
| 512 | 0.190 | 0.249 | 0.161 | 0.197 | 0.204 | 0.221 | 0.92 | 0.81 |
| 768 | 0.279 | 0.272 | 0.257 | 0.276 | 0.278 | 0.286 | 0.97 | 0.95 |
| 1024 | 0.364 | 0.340 | 0.321 | 0.356 | 0.371 | 0.343 | 1.08 | 0.94 |
| 1536 | 0.610 | 0.519 | 0.538 | 0.507 | 0.602 | 0.462 | 1.30 | 1.16 |
| 2048 | 0.860 | 0.650 | 0.778 | 0.683 | 0.829 | 0.570 | 1.45 | 1.36 |
| 3072 | 1.566 | 1.149 | 1.436 | 1.097 | 1.428 | 0.871 | 1.64 | 1.64 |
| 4096 | 2.469 | 1.699 | 2.291 | 1.686 | 2.201 | 1.289 | 1.71 | 1.71 |
| 6144 | 4.724 | 3.051 | 4.537 | 2.977 | 4.104 | 2.256 | 1.82 | 1.82 |
| 8192 | 7.783 | 4.916 | 7.536 | 4.708 | 6.538 | 3.279 | 1.99 | 1.99 |
| 12288 | 16.27 | 9.463 | 15.76 | 9.209 | 12.97 | 6.032 | 2.15 | 2.15 |

GMP: Python-Overhead pro Ausdruck (56 ns, gemessen mit 1-Limb-Operanden) ist von den Op-Zeiten abgezogen. „GMP nur Ops“ = 2·(x·x)>>s + (x·y)>>(s−1) + 5 Additionen, ohne Schleifen- und Speicher-Overhead.

