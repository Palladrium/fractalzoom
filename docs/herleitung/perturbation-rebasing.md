# Herleitung: Perturbation, Rebasing, Zahlentypen und Distanzschätzung (CPU, Deep-Weg)

- **Stand:** 2026-12-04
- **Code:** [`fz-core/src/render/deep.rs`](../../crates/fz-core/src/render/deep.rs), [`render/delta.rs`](../../crates/fz-core/src/render/delta.rs)
- **Grundlage:** eigener Prototyp [K5](../messungen/k5-bla.md), Spezifikation [formeln.md](../spec/formeln.md) §2. (Die Spezifikation verweist auf `rebasing.md`; die Herleitung steht hier.)

## 1. Perturbation

Referenz `Z_m` (Hochpräzision, gespeichert mit 53-Bit-Mantisse), Pixel `z = Z_m + δz`, `c = C + δc`.
Aus `z' = f(z) + c` und `Z_{m+1} = f(Z_m) + C` folgt exakt

```
δz' = f(Z_m + δz) − f(Z_m) + δc =: Delta(Z_m, δz, δc).
```

`Delta` wird so umgeformt, dass jede Differenz als „kleines δ × beschränkter Faktor“ dasteht, z. B.
`(2Z + δz)·δz + δc` für `z² + c`; dann ist der relative Fehler von `δz'` ≈ 2^-53, egal wie klein
`δz` ist. Für die Betragsformeln siehe [betragsformeln.md](betragsformeln.md).

**Fehler durch die gerundete Referenz:** Mit `Z̃_m = Z_m + e_m` (`|e_m| ≤ 2^-53|Z_m|`) gilt für den
berechneten Wert `z̃' = z' + (f'(z) − f'(Z_m))·e_m + e_{m+1} + O(e²)`. Holomorph ist der Zusatzterm
`f''·δz·e_m` (klein mal klein); bei Betragsformeln kann `f'(z) − f'(Z_m)` endlich sein, der Fehler ist
dann von der Größe `2^-53·|Z|²`, also wie bei direkter f64-Rechnung.

## 2. Rebasing (Zhuoran, 2021)

Nach jedem Schritt: Ist `|z|² < |δz|²` oder `m` der Endindex `E`, dann `δz ← z`, `m ← 0`.

- **Exakt:** Es wird nur die Zerlegung `z = Z_m + δz` durch `z = Z_0 + z` ersetzt (`Z_0 = 0`); der
  nächste Schritt `Delta(0, z, δc) = f(z) − f(0) + δc` ist wieder die exakte Differenz zu `Z_1 = f(0) + C`.
- **Warum es Glitches verhindert:** Glitches entstehen, wenn `|z| ≪ |δz|`: Dann trägt `δz` den Wert
  `≈ −Z_m` mit absolutem Fehler `2^-53|δz| ≫ 2^-53|z|`. Die Bedingung `|z| < |δz|` wechselt vorher auf
  die Referenz `0`, die näher am Pixel liegt; der Fehler bleibt `≲ 2^-53·max(|z|, |δz|)`.
- **Ende der Referenz:** Rebasing bei `m = E` macht jeden Orbit verwendbar (entkommen, Ball-Stopp,
  Kern); bei einem Kern ist `Z_E = Z_0 = 0`, `δz` bleibt unverändert.
- Gilt unverändert für die Betragsformeln: Die Delta-Formeln gelten für jede Referenz, auch `Z = 0`.

## 3. Zahlentypen (automatisch nach Tiefe)

| Modus | Bedingung | Rechnung |
|---|---|---|
| **F64** | log2(Pixelabstand) ≥ −440 | alles in f64 (alle Normen `|δz|²` bleiben normal) |
| **Mixed** | darunter | Zustand floatexp; Schritte mit `|δz| > 2^-480` in f64, sonst floatexp; BLA-Sprünge in floatexp |

Im gemischten Pfad liegen bei `|δz| > 2^-480` alle Terme, die nicht unter `2^-1022` fallen, im
f64-Bereich, und was darunter fällt, ist gegen `|δz|·2^-53` vernachlässigbar (auch `δc ≤ 2^-440`).
Fällt das Ergebnis eines f64-Schritts unter `2^-480`, wird der Schritt in floatexp wiederholt. Bei
Kubik- und höheren Formeln unterlaufen `δz^k`-Terme in f64; das betrifft nur Fälle, in denen das
Ergebnis klein ist, und die fängt die Wiederholung. K5: bitgleich zu reinem floatexp, 2,2–2,7× schneller.

## 4. Distanzschätzung (Mandelbrot, Multibrot)

Ableitung nach c, skaliert mit dem Pixelabstand `s`, in floatexp: `D' = (dz/dc)·s`.

- Schritt: `D' ← d·z^{d−1}·D' + s` (volle Bahn `z = Z_m + δz`),
- BLA-Sprung: `D' ← A·D' + B·s` (aus `δz_{m+l} = A δz_m + B δc`),
- Rebasing: unverändert (die volle Bahn ändert sich nicht).

Ausgabe `de = |z|·ln|z| / |D'| = |z|·ln|z| / |dz/dc| / s` in Pixeln (formeln.md §2.4).

## 5. Grenzen und Validierung

Validierung gegen direkte Iteration in dashu-`IBig` mit `frac_bits + 64` Bit
(`crates/fz-core/tests/validate.rs`), je Formel an zwei automatisch gefundenen Randpunkten bei
≈ 1e10 und ≈ 1e30 (je zwei Sätze: bis 16 000 und bis 1 000 Iterationen) und für Mandelbrot an den
K5-Orten bis 2e333. Eine Abweichung ist **kein** Fehler, wenn

1. sich die wahre Iterationszahl bei Verschiebung von `c` um ±1e-8, ±1e-6 oder ±1e-4 Pixel ändert
   (Chaos-Test aus K5), oder
2. sich das wahre Ergebnis ändert, wenn die Hochpräzisionsrechnung mit Rundungsrauschen der relativen
   Größe 2^-53, 2^-80 oder 2^-120 pro Schritt wiederholt wird („präzisionschaotisch“).

Punkt 2 trifft nur Innenpixel der Betragsformeln: Diese nicht konformen Abbildungen haben beschränkte
chaotische Bereiche mit „Lecks“. Messung (Burning Ship bei 1e30): Selbst mit Rauschen 2^-160 pro
Schritt entkommen 2–15 % der Läufe zu zufälligen Iterationen; das Ergebnis ist in keiner endlichen
Präzision festgelegt, und f64-Rechnungen (CPU wie GPU) zeigen dort vereinzelt entkommene Pixel in
Innenflächen. Ergebnis: 0 echte Fehler an allen 60 Formel-Orten und den K5-Orten (v1e28, m4e40,
m1e97, m2e333), siehe Bericht.

## Quellen

- Zhuoran: *Another solution to perturbation glitches*, fractalforums.org 2021, <https://fractalforums.org/fractal-mathematics-and-new-theories/28/another-solution-to-perturbation-glitches/4360>
- C. Heiland-Allen: *Deep zoom theory and practice*, <https://mathr.co.uk/blog/2021-05-14_deep_zoom_theory_and_practice.html>, und *… (again)*, <https://mathr.co.uk/blog/2022-02-21_deep_zoom_theory_and_practice_again.html>
- Wikipedia: *Plotting algorithms for the Mandelbrot set* (Perturbation, Distanzschätzung), <https://en.wikipedia.org/wiki/Plotting_algorithms_for_the_Mandelbrot_set>
- Eigener Prototyp K5 und `examples/python-perturbation/`.
