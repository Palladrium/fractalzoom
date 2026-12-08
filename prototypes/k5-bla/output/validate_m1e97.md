# K5 Validierung (48×32 Pixel, Wahrheit = direkte Iteration in dashu mit bits+64)

## m1e97 (Minibrot p20353), Zoom 1e97, maxiter 1000000

Referenz: 386 Bit, 20353 Iterationen (Period), 0.04 s  
Referenz ohne Periodenstopp: 1000000 Iterationen (MaxIter), 1.96 s  
Perturbation (16 Varianten): 1.16 s  
Direkte Rechnung (450 Bit): 58.92 s  
Chaos-Test (±[1e-12, 1e-10, 1e-8, 1e-6, 0.0001] Pixel) für 145 Pixel: 55.27 s  
Iterationen (direkt): min 132406, max 732681, innen 15 Pixel

| Variante | Abweichungen | chaotisch ≤ 1e-8 px | chaotisch 1e-6…1e-4 px | echte Fehler | max \|Δn\| echt | BLA-Sprünge/Pixel | Perturbationsschritte/Pixel |
|---|---:|---:|---:|---:|---:|---:|---:|
| f64, ohne BLA, ohne Rebasing, Referenz ohne Periodenstopp | 16 | 16 | 0 | 0 | 0 | 0.0 | 156364.2 |
| f64, ohne BLA, Referenz ohne Periodenstopp | 13 | 13 | 0 | 0 | 0 | 0.0 | 156364.3 |
| f64, ohne BLA | 13 | 13 | 0 | 0 | 0 | 0.0 | 156364.2 |
| f64, BLA ε=2^-24 | 145 | 118 | 27 | 0 | 0 | 187.9 | 852.9 |
| f64, BLA ε=2^-32 | 46 | 46 | 0 | 0 | 0 | 217.2 | 1481.3 |
| f64, BLA ε=2^-40 | 16 | 16 | 0 | 0 | 0 | 238.9 | 2264.8 |
| f64, BLA ε=2^-48 | 13 | 13 | 0 | 0 | 0 | 264.4 | 3152.4 |
| f64, BLA ε=2^-53 | 13 | 13 | 0 | 0 | 0 | 280.5 | 3760.5 |
| f64, BLA ε=2^-24, R = ε·\|A\| (ohne c-Term) | 145 | 118 | 27 | 0 | 0 | 187.9 | 852.9 |
| f64, BLA ε=2^-53, R = ε·\|A\| (ohne c-Term) | 13 | 13 | 0 | 0 | 0 | 280.5 | 3760.5 |
| floatexp, ohne BLA | 13 | 13 | 0 | 0 | 0 | 0.0 | 156364.2 |
| floatexp, BLA ε=2^-24 | 145 | 118 | 27 | 0 | 0 | 187.9 | 852.9 |
| floatexp, BLA ε=2^-32 | 46 | 46 | 0 | 0 | 0 | 217.2 | 1481.3 |
| floatexp, BLA ε=2^-40 | 16 | 16 | 0 | 0 | 0 | 238.9 | 2264.8 |
| floatexp, BLA ε=2^-48 | 13 | 13 | 0 | 0 | 0 | 264.4 | 3152.4 |
| floatexp, BLA ε=2^-53 | 13 | 13 | 0 | 0 | 0 | 280.5 | 3760.5 |

Gesamtzeit 117.4 s

