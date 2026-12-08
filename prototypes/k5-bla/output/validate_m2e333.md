# K5 Validierung (24×16 Pixel, Wahrheit = direkte Iteration in dashu mit bits+64)

## m2e333 (Minibrot p162952), Zoom 2e333, maxiter 5000000

Referenz: 1171 Bit, 162952 Iterationen (Period), 0.53 s  
Referenz ohne Periodenstopp: 5000000 Iterationen (MaxIter), 14.69 s  
Perturbation (10 Varianten): 9.39 s  
Direkte Rechnung (1235 Bit): 307.96 s  
Chaos-Test (±[1e-12, 1e-10, 1e-8, 1e-6, 0.0001] Pixel) für 31 Pixel: 247.63 s  
Iterationen (direkt): min 1337282, max 2193660, innen 4 Pixel

| Variante | Abweichungen | chaotisch ≤ 1e-8 px | chaotisch 1e-6…1e-4 px | echte Fehler | max \|Δn\| echt | BLA-Sprünge/Pixel | Perturbationsschritte/Pixel |
|---|---:|---:|---:|---:|---:|---:|---:|
| floatexp, ohne BLA, ohne Rebasing, Referenz ohne Periodenstopp | 6 | 6 | 0 | 0 | 0 | 0.0 | 1472755.2 |
| floatexp, ohne BLA, Referenz ohne Periodenstopp | 6 | 6 | 0 | 0 | 0 | 0.0 | 1472755.4 |
| floatexp, ohne BLA | 6 | 6 | 0 | 0 | 0 | 0.0 | 1472755.4 |
| floatexp, BLA ε=2^-24 | 31 | 28 | 3 | 0 | 0 | 236.9 | 813.1 |
| floatexp, BLA ε=2^-32 | 7 | 7 | 0 | 0 | 0 | 265.6 | 1448.0 |
| floatexp, BLA ε=2^-40 | 4 | 4 | 0 | 0 | 0 | 288.6 | 2214.7 |
| floatexp, BLA ε=2^-48 | 4 | 4 | 0 | 0 | 0 | 314.6 | 3087.9 |
| floatexp, BLA ε=2^-53 | 4 | 4 | 0 | 0 | 0 | 334.1 | 3686.0 |
| floatexp, BLA ε=2^-24, R = ε·\|A\| (ohne c-Term) | 31 | 28 | 3 | 0 | 0 | 236.9 | 813.1 |
| floatexp, BLA ε=2^-53, R = ε·\|A\| (ohne c-Term) | 4 | 4 | 0 | 0 | 0 | 334.1 | 3686.0 |

Gesamtzeit 580.2 s

