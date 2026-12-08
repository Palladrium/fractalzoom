# K5 Validierung (48×32 Pixel, Wahrheit = direkte Iteration in dashu mit bits+64)

## v1e28 (neben Minibrot p3038), Zoom 1e28, maxiter 40000

Referenz: 157 Bit, 3038 Iterationen (Period), 0.01 s  
Referenz ohne Periodenstopp: 16390 Iterationen (Escaped), 0.03 s  
Perturbation (16 Varianten): 0.29 s  
Direkte Rechnung (221 Bit): 6.20 s  
Chaos-Test (±[1e-12, 1e-10, 1e-8, 1e-6, 0.0001] Pixel) für 676 Pixel: 31.75 s  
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

Gesamtzeit 38.3 s

