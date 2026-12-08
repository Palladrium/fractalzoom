# Galerie: zwölf Fraktalarten im Überblick

![Galerie](output/galerie.png)

Flache Übersichtsbilder ohne Deep Zoom, einfach in `double` gerechnet. Sie zeigen, wie verschieden Fraktale aussehen, die alle nach demselben Grundprinzip entstehen: eine Formel immer wieder anwenden und beobachten, was mit dem Wert passiert.

```
..\python-perturbation\.venv\Scripts\python galerie.py
```

| # | Fraktal | Prinzip | Deep Zoom möglich? (laut Recherche) |
|---|---|---|---|
| 1 | Mandelbrot | z → z² + c, entkommt z? | ja, Referenzfall |
| 2–3 | Multibrot | höhere Potenz → mehr Symmetrie | ja |
| 4 | Tricorn / Mandelbar | z wird vor dem Quadrieren gespiegelt | ja |
| 5–6 | Burning Ship | Betrag von Real- und Imaginärteil → kantige „Schiffe“, „Kathedralen“ | ja (mit `diffabs` + 2×2-BLA) |
| 7 | Celtic | Betrag nur auf einen Teil | ja |
| 8 | Hybrid | Formeln abwechseln → unendlich viele neue Fraktale | ja |
| 9 | Julia-Menge | c fest, Startwert variiert. Jeder Punkt des Mandelbrot-Sets hat seine eigene Julia-Menge. | ja, aber selbstähnlicher |
| 10 | Newton | Nullstellensuche: Wohin konvergiert der Punkt? | nicht sinnvoll (exakt selbstähnlich) |
| 11 | Nova | Newton-Schritt + c, enthält Minibrots | teilweise, offenes Forschungsthema |
| 12 | Lyapunov | Chaos-Maß der logistischen Gleichung | nein |

Details zu allen Familien: [docs/spec/formeln.md](../../docs/spec/formeln.md).
