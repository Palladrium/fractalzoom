# 3D-Fraktal: Mandelbulb

![Mandelbulb](output/mandelbulb.png)

Minimaler Raymarcher in numpy, etwa 20 Sekunden auf einem CPU-Kern.

```
..\python-perturbation\.venv\Scripts\python mandelbulb.py
```

## Was das Skript zeigt

1. **Die Formel:** Die Mandelbrot-Iteration z → z² + c funktioniert mit komplexen Zahlen, also in 2D. Für 3D fehlt eine echte „3D-Multiplikation“. Der Mandelbulb (Daniel White und Paul Nylander, 2009) behilft sich mit Kugelkoordinaten: Den Abstand vom Ursprung nimmt er hoch n, beide Winkel mal n, dann addiert er c. Mit n = 8 sieht das Ergebnis am schönsten aus.
2. **Distance Estimation:** Neben dem Wert wird die Ableitung mitgeführt. Daraus folgt an jedem Raumpunkt eine Schätzung, wie weit die Oberfläche mindestens entfernt ist.
3. **Sphere Tracing:** Ein Sehstrahl pro Pixel springt jeweils um diesen Abstand vor, bis er die Oberfläche trifft.
4. **Beleuchtung:**
   - Normale aus dem Gradienten der Abstandsfunktion
   - Licht, Glanz, Umgebungsverdeckung
   - Farbe über eine „Orbit Trap“ (wie nah die Iteration dem Ursprung kam)

## Grenzen (laut Recherche)

- **Kein echter Deep Zoom:** Für 3D-Fraktale gibt es keine dokumentierte Perturbationsrechnung. Der Mandelbulb ist mathematisch kein „Zahlkörper“, deshalb funktioniert der Trick aus 2D nicht (Boily & Rochon 2022). Mit `float` auf der GPU zeigen sich laut Recherche schon ab etwa 10⁴ bis 10⁵ Vergrößerung Artefakte, mit `double` entsprechend später. Von den 10¹⁰⁰⁰ und mehr im 2D-Mandelbrot ist das weit entfernt.
- **Rechenaufwand:** Pro Pixel sind hunderte Schritte mit je etwa 10 Iterationen nötig. Auf der GPU läuft das in Echtzeit, in Python dauert es Sekunden.
