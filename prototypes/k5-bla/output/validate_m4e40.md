# K5 Validierung (48×32 Pixel, Wahrheit = direkte Iteration in dashu mit bits+64)

## m4e40 (Minibrot p5060), Zoom 4e40, maxiter 200000

Referenz: 198 Bit, 5060 Iterationen (Period), 0.01 s  
Referenz ohne Periodenstopp: 200000 Iterationen (MaxIter), 0.38 s  
Perturbation (16 Varianten): 0.39 s  
Direkte Rechnung (262 Bit): 13.27 s  
Chaos-Test (±[1e-12, 1e-10, 1e-8, 1e-6, 0.0001] Pixel) für 157 Pixel: 11.55 s  
Iterationen (direkt): min 27239, max 121444, innen 19 Pixel

| Variante | Abweichungen | chaotisch ≤ 1e-8 px | chaotisch 1e-6…1e-4 px | echte Fehler | max \|Δn\| echt | BLA-Sprünge/Pixel | Perturbationsschritte/Pixel |
|---|---:|---:|---:|---:|---:|---:|---:|
| f64, ohne BLA, ohne Rebasing, Referenz ohne Periodenstopp | 14 | 14 | 0 | 0 | 0 | 0.0 | 33480.9 |
| f64, ohne BLA, Referenz ohne Periodenstopp | 10 | 10 | 0 | 0 | 0 | 0.0 | 33481.2 |
| f64, ohne BLA | 10 | 10 | 0 | 0 | 0 | 0.0 | 33481.2 |
| f64, BLA ε=2^-24 | 157 | 100 | 57 | 0 | 0 | 182.7 | 910.3 |
| f64, BLA ε=2^-32 | 49 | 49 | 0 | 0 | 0 | 217.6 | 1614.6 |
| f64, BLA ε=2^-40 | 18 | 18 | 0 | 0 | 0 | 244.5 | 2493.9 |
| f64, BLA ε=2^-48 | 10 | 10 | 0 | 0 | 0 | 266.7 | 3528.8 |
| f64, BLA ε=2^-53 | 11 | 11 | 0 | 0 | 0 | 285.2 | 4252.3 |
| f64, BLA ε=2^-24, R = ε·\|A\| (ohne c-Term) | 157 | 100 | 57 | 0 | 0 | 182.7 | 910.3 |
| f64, BLA ε=2^-53, R = ε·\|A\| (ohne c-Term) | 11 | 11 | 0 | 0 | 0 | 285.2 | 4252.3 |
| floatexp, ohne BLA | 10 | 10 | 0 | 0 | 0 | 0.0 | 33481.2 |
| floatexp, BLA ε=2^-24 | 157 | 100 | 57 | 0 | 0 | 182.7 | 910.3 |
| floatexp, BLA ε=2^-32 | 49 | 49 | 0 | 0 | 0 | 217.6 | 1614.6 |
| floatexp, BLA ε=2^-40 | 18 | 18 | 0 | 0 | 0 | 244.5 | 2493.9 |
| floatexp, BLA ε=2^-48 | 10 | 10 | 0 | 0 | 0 | 266.7 | 3528.8 |
| floatexp, BLA ε=2^-53 | 11 | 11 | 0 | 0 | 0 | 285.2 | 4252.3 |

Gesamtzeit 25.6 s

