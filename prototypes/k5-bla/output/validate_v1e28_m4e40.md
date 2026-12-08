# K5 Validierung (48×32 Pixel, Wahrheit = direkte Iteration in dashu mit bits+64)

## v1e28 (neben Minibrot p3038), Zoom 1e28, maxiter 40000

Referenz: 157 Bit, 3038 Iterationen (Period), 0.01 s  
Referenz ohne Periodenstopp: 16390 Iterationen (Escaped), 0.03 s  
Perturbation (18 Varianten): 0.55 s  
Direkte Rechnung (221 Bit): 10.98 s  
Chaos-Test (±[1e-12, 1e-10, 1e-8, 1e-6, 0.0001] Pixel) für 676 Pixel: 54.12 s  
Iterationen (direkt): min 15196, max 39739, innen 41 Pixel

| Variante | Abweichungen | chaotisch ≤ 1e-8 px | chaotisch 1e-6…1e-4 px | echte Fehler | max \|Δn\| echt | BLA-Sprünge/Pixel | Perturbationsschritte/Pixel |
|---|---:|---:|---:|---:|---:|---:|---:|
| f64, ohne BLA, ohne Rebasing, Referenz ohne Periodenstopp | 600 | 40 | 218 | 342 | 18389 | 0.0 | 16899.3 |
| f64, ohne BLA, Referenz ohne Periodenstopp | 3 | 3 | 0 | 0 | 0 | 0.0 | 18210.9 |
| f64, ohne BLA | 2 | 2 | 0 | 0 | 0 | 0.0 | 18210.9 |
| f64, BLA ε=2^-24 | 144 | 75 | 69 | 0 | 0 | 178.8 | 862.7 |
| f64, BLA ε=2^-32 | 49 | 49 | 0 | 0 | 0 | 229.2 | 1577.3 |
| f64, BLA ε=2^-40 | 19 | 19 | 0 | 0 | 0 | 300.3 | 2521.9 |
| f64, BLA ε=2^-48 | 6 | 6 | 0 | 0 | 0 | 436.7 | 3959.7 |
| f64, BLA ε=2^-53 | 3 | 3 | 0 | 0 | 0 | 570.5 | 5080.7 |
| f64, BLA ε=2^-24, R = ε·\|A\| (ohne c-Term) | 144 | 75 | 69 | 0 | 0 | 178.8 | 862.7 |
| f64, BLA ε=2^-53, R = ε·\|A\| (ohne c-Term) | 3 | 3 | 0 | 0 | 0 | 570.5 | 5080.7 |
| floatexp, ohne BLA | 2 | 2 | 0 | 0 | 0 | 0.0 | 18210.9 |
| floatexp, BLA ε=2^-24 | 144 | 75 | 69 | 0 | 0 | 178.8 | 862.7 |
| floatexp, BLA ε=2^-32 | 49 | 49 | 0 | 0 | 0 | 229.2 | 1577.3 |
| floatexp, BLA ε=2^-40 | 19 | 19 | 0 | 0 | 0 | 300.3 | 2521.9 |
| floatexp, BLA ε=2^-48 | 6 | 6 | 0 | 0 | 0 | 436.7 | 3959.7 |
| floatexp, BLA ε=2^-53 | 3 | 3 | 0 | 0 | 0 | 570.5 | 5080.7 |
| floatexp gemischt (f64-Schritte), BLA ε=2^-24 | 144 | 75 | 69 | 0 | 0 | 178.8 | 862.7 |
| floatexp gemischt (f64-Schritte), BLA ε=2^-40 | 19 | 19 | 0 | 0 | 0 | 300.3 | 2521.9 |

Fehlerkarte für "f64, ohne BLA, ohne Rebasing, Referenz ohne Periodenstopp" (X = echter Fehler, c = nur chaotisch):
```
..............................c..cXXXXXcXXccXXXX
................................XcXXcccXcXcXcccc
...........................cc.cXccXcXcXcXXXcXXXc
..............................XcXXXXXccXXXXcXXXX
............................ccccXXccXccXcccXXccX
.............................cXXXXXXXcccXcXccccX
.............................cXXXXXXXXcccXXccXcX
............................cc.XcXXXcccXccccXccc
..........................c.c.cXXXXcXXcXcccXccXc
.............................XXXXXXccXXXcccXccXX
.............................XXXcXXXXccXcXXXccXX
..........................c.X.XXXXXXXcXXXccccXXX
........................c....cccXXcXXXcXXccXXXXX
..........................cc.cXcccXccccXccccXXXX
............................cXXXXcXXcXXXXcccXXXX
..........................c.X.cXXccXXXcccXXcXXXX
..............c..............XXXXXXXXXXXXXcXXXXX
............................ccXXXXXcXcXXccXccXXX
............................XcXXcXXccccXccXccXXX
..........................c.cXccXXcXXcccXXccXXXX
........................c...XccXXXccXXXcXccXXcXX
.............................XXXXXXcccccXXXccXXX
..........................c..cXXXXXXcccXcXcXXccX
.............................XcXXXXXXXXccXXccccc
..............c.............X.cXXXXXXcXccXcccccc
..........................c.ccccXXcXXXXXXccXXccX
.............................cccXXcXccccXXcXXXcX
...........................c...ccXcXcXcXXcXXXXcX
................................cXX.X.XXXXXXXccc
................................cccXXXXXXXcXXXcX
..................................cXcXcXcXXcccXX
...................................XXc.XXXXXXcXc
```

Gesamtzeit 65.7 s

## m4e40 (Minibrot p5060), Zoom 4e40, maxiter 200000

Referenz: 198 Bit, 5060 Iterationen (Period), 0.01 s  
Referenz ohne Periodenstopp: 200000 Iterationen (MaxIter), 0.43 s  
Perturbation (18 Varianten): 0.62 s  
Direkte Rechnung (262 Bit): 19.21 s  
Chaos-Test (±[1e-12, 1e-10, 1e-8, 1e-6, 0.0001] Pixel) für 157 Pixel: 18.64 s  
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
| floatexp gemischt (f64-Schritte), BLA ε=2^-24 | 157 | 100 | 57 | 0 | 0 | 182.7 | 910.3 |
| floatexp gemischt (f64-Schritte), BLA ε=2^-40 | 18 | 18 | 0 | 0 | 0 | 244.5 | 2493.9 |

Gesamtzeit 38.9 s

