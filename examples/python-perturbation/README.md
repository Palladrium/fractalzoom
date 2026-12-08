# Python-Referenzbeispiel: Deep Zoom mit Perturbation und Rebasing

Kleines Lehrbeispiel, um die Kernmathematik des Fractalzoomers zu verstehen und zu prüfen,
bevor wir den Produktions-Stack wählen. Bewusst **ohne** Iterationen-Überspringen (BLA/SA):
nur Perturbation und Rebasing, in reinem Python + numpy. Eigene Implementierung nach der
veröffentlichten Mathematik (Clean Room, kein Code aus Fraktaler 3).

![Minibrot bei Zoom 4e40](output/minibrot_p5060_4e40.png)

## Was das Beispiel zeigt

1. **Referenzorbit** `Z_{n+1} = Z_n² + C` für *einen* Punkt (Bildmitte) in hoher Präzision
   (gmpy2/MPFR, `log2(zoom) + 64` Bit), gespeichert als `complex128`.
2. **Perturbation** pro Pixel in normalem `double`, numpy-vektorisiert über alle Pixel:
   `z_{n+1} = 2·Z_m·z_n + z_n² + c` (c = Abstand des Pixels von der Bildmitte).
3. **Rebasing** (Zhuoran 2021): Wird `|Z_m + z| < |z|`, gilt `z := Z_m + z`, `m := 0`.
   Ebenso, wenn `m` das Ende des Referenzorbits erreicht. Jedes Pixel hat seinen **eigenen
   Referenzindex m** (numpy-Array). Eine einzige Referenz genügt, Glitches entstehen nicht.
4. **Färbung**: geglättete Iterationszahl, zyklische Palette, optional Distanzschätzung (DE)
   über die mitgerechnete Ableitung `dX/dc`.
5. **Beweis** (`validate.py`): Vergleich mit direkter Rechnung jedes Pixels in MPFR, einmal mit
   und einmal ohne Rebasing.

## Dateien

| Datei | Inhalt |
|---|---|
| `render.py` | Renderer (CLI), die ganze Mathematik mit deutschen Kommentaren, ca. 270 Zeilen |
| `validate.py` | Prüfung gegen direkte Hochpräzisionsrechnung, Glitch-Karte |
| `find_minibrot.py` | Hilfsskript: so wurde die Koordinate des 1e40-Bilds gefunden (Ball-Periode + Newton) |
| `requirements.txt` | numpy, pillow, gmpy2 |
| `output/` | Beispielbilder |

## Installation (Windows, Python 3.12)

In PowerShell:

```powershell
cd <Projektordner>\examples\python-perturbation
py -3.12 -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
```

gmpy2 bringt fertige Windows-Wheels mit (getestet: gmpy2 2.3.2, numpy 2.5.5, pillow 13.0.0).
Alle folgenden Befehle nutzen `.venv\Scripts\python`. Nach `.venv\Scripts\Activate.ps1`
reicht `python`.

## Beispielaufrufe

```powershell
# 1) Seahorse Valley, Zoom 1e12, mit DE-Schattierung  -> output/seahorse_1e12.png
.venv\Scripts\python render.py --re -0.743643887037151 --im 0.131825904205330 --zoom 1e12 --maxiter 5000 --de --out output/seahorse_1e12.png

# 2) Minibrot der Periode 5060, Zoom 4e40  -> output/minibrot_p5060_4e40.png
.venv\Scripts\python render.py --re -0.74364388703715077917733712764865123365606512961 --im 0.13182590420532975019885386611159802085296335374 --zoom 4e40 --maxiter 200000 --out output/minibrot_p5060_4e40.png

# 3) Glitch-Demo bei Zoom 1e28: einmal mit, einmal ohne Rebasing (400x225).
#    output/glitch_vergleich_1e28.png zeigt genau diese beiden Bilder nebeneinander.
.venv\Scripts\python render.py --re -0.7436438870371507791816632192617917 --im 0.1318259042053297501912972631286389 --zoom 1e28 --width 400 --height 225 --maxiter 40000 --out output/mit.png
.venv\Scripts\python render.py --re -0.7436438870371507791816632192617917 --im 0.1318259042053297501912972631286389 --zoom 1e28 --width 400 --height 225 --maxiter 40000 --no-rebase --out output/ohne.png

# 4) Validierung (48x32 Pixel, Zoom 1e28)
.venv\Scripts\python validate.py
```

Weitere Optionen von `render.py`: `--width`, `--height` (Standard 800x450), `--density`
(Farbzyklen), `--de` (DE-Schattierung), `--no-rebase` (zum Vergleich). `--re`, `--im` und
`--zoom` sind Strings und dürfen beliebig viele Stellen haben.

## Beispielbilder

| Bild | Ort | Zoom | maxiter | Laufzeit |
|---|---|---|---|---|
| `output/seahorse_1e12.png` | Seahorse Valley | 1e12 | 5.000 | ca. 10 s |
| `output/minibrot_p5060_4e40.png` | Minibrot Periode 5060 | 4e40 | 200.000 | ca. 105 s |
| `output/glitch_vergleich_1e28.png` | neben Minibrot Periode 3038 | 1e28 | 40.000 | 19 s + 15 s |

Gemessen auf AMD Ryzen 7 5700G, `render.py` nutzt **einen** Kern (numpy), `validate.py` für
die direkte Rechnung alle Kerne. Der Referenzorbit kostet fast nichts (0,25 s für 200.000
Iterationen mit 199 Bit), die Zeit steckt komplett in der Pixelschleife: rund
70 bis 110 Mio. Pixel-Iterationen pro Sekunde.

**Seahorse Valley, Zoom 1e12.** Hier ist `double` allein schon am Ende (Pixelabstand 9e-15).

![Seahorse Valley 1e12](output/seahorse_1e12.png)

**Glitch-Vergleich, Zoom 1e28.** Die Referenz (Bildmitte) liegt 3e-28 links neben einem
Minibrot der Periode 3038. Links mit Rebasing: Minibrot und Farbringe korrekt. Rechts ohne
Rebasing: Der Minibrot verschwindet in einem flachen Glitch-Fleck. Genau diese Fehler hat
Kalles Fraktaler 2 mit Zusatzreferenzen und Reparatur-Dialogen bekämpft.

![Glitch-Vergleich](output/glitch_vergleich_1e28.png)

### Herkunft der Koordinaten

- **Seahorse Valley** `-0.743643887037151 + 0.131825904205330 i`: Mittelpunkt von Schritt 14
  der bekannten Zoomsequenz von Wolfgang Beyer (Ultra Fractal 3) auf Wikimedia Commons,
  Datei *Mandel_zoom_14_satellite_julia_island.jpg* (Vergrößerung dort 6e10), verwendet im
  Wikipedia-Artikel „Mandelbrot set“, Abschnitt „Image gallery of a zoom sequence“.
- **Minibrot Periode 5060** (Größe 1,1e-41): selbst bestimmt mit `find_minibrot.py`,
  ausgehend vom Seahorse-Punkt, in zwei Schritten:

  ```powershell
  # Schritt 1: Minibrot Periode 3038, Größe 1,0e-28, Kern -0.7436438870371507791816632189617917 + 0.1318259042053297501912972631286389 i
  .venv\Scripts\python find_minibrot.py --re -0.743643887037151 --im 0.131825904205330 --radius 1e-15
  # Schritt 2: Startpunkt = Kern aus Schritt 1 + 1e-20 * (0.5 + 0.866 i), also in dessen Dekoration
  .venv\Scripts\python find_minibrot.py --re -0.7436438870371507791766632189617917 --im 0.1318259042053297501999572631286389 --radius 1e-22
  ```

  Verfahren (veröffentlichte Mathematik): Periode per Ball-Methode (`|Z_n| < r·|dZ_n/dc|`),
  Kern per Newton auf `Z_p(c) = 0`, Größenschätzung `1/(b·l²)` nach Claude Heiland-Allen
  (mathr.co.uk, siehe https://mathr.co.uk/web/deep-zoom.html).
- **Glitch-Demo/Validierung**: Kern aus Schritt 1, Realteil um 3e-28 verschoben.

## Ergebnis der Validierung

`validate.py` rechnet 48x32 Pixel bei Zoom 1e28 (maxiter 40.000, Iterationen 15.196 bis
39.739) dreifach: direkt in MPFR mit 221 Bit, Perturbation mit und ohne Rebasing.

```
Perturbation MIT Rebasing:   Abweichungen:    3 von 1536, davon chaotisch:   3  =>  echte Fehler:    0
Perturbation OHNE Rebasing:  Abweichungen:  601 von 1536, davon chaotisch: 259  =>  echte Fehler:  342
```

**Mit Rebasing gibt es keinen einzigen echten Fehler.** Die 3 Abweichungen sind „chaotische“
Pixel: Verschiebt man dort c um **1/10.000 Pixel**, ändert sich schon die *wahre*
Iterationszahl um Hunderte (z. B. 20.788 → 20.569 → 20.708). Ein solches Pixel hat keinen
eindeutigen Wert, jede `double`-Rechnung trifft einen minimal verschobenen Punkt.
Sogar vektorisierte (numpy) und skalare (reines Python) Perturbation liefern dort
verschiedene Zahlen, nur wegen minimal anderer Rundung. Das ist Rauschen auf Sub-Pixel-Ebene (Antialiasing mittelt es weg),
kein Glitch. Ohne Rebasing sind dagegen 342 Pixel echt falsch (bis zu 21.380 Iterationen
daneben), als zusammenhängender Fleck um den Minibrot: der klassische Glitch.

Laufzeit von `validate.py`: ca. 10 s (direkte Rechnung parallel auf allen Kernen).

## Die Mathematik in Kurzform

- **Perturbation:** Pixel = Referenz + Abweichung, `X_n = Z_m + z_n`, `c_pixel = C + c`.
  Einsetzen in `X² + C + c` und Abziehen von `Z_{m+1} = Z_m² + C` ergibt
  `z_{n+1} = (2·Z_m + z_n)·z_n + c`. C kommt nicht mehr vor, nur kleine Zahlen.
  Rundungsfehler sind *relativ zu z*, also winzig gegenüber dem Pixelabstand.
- **Warum Glitches?** Kommt das Pixel nahe an 0, während die Referenz weit weg ist, wird
  `X = Z_m + z` zur Differenz fast gleich großer Zahlen (Auslöschung). Die weitere
  Dynamik hängt aber genau von diesem kleinen X ab.
- **Rebasing:** In diesem Moment `z := X`, `m := 0` (weil `Z_0 = 0`, ändert sich X nicht).
  Danach gilt wieder `|z| ≤ |X|`. Das Pixel folgt nun dem *Anfang* der Referenz, darum
  braucht jedes Pixel einen eigenen Index m. Rebasing ist selten: beim 4e40-Bild
  ca. 3,2 Mio. Rebasings auf 11,8 Mrd. Pixel-Iterationen.
- **Präzision der Referenz:** `log2(zoom) + 64` Bit. Diese hohe Präzision braucht nur die
  Referenz, nie die Pixel.
- **Glatte Iterationszahl:** `n + 1 − log2(ln|X| / ln R)` mit Fluchtradius R = 1000.
- **Distanzschätzung:** `dX_{n+1} = 2·X_n·dX_n + 1`, `d ≈ |X|·ln|X| / |dX|`. Die Ableitung
  braucht keine Perturbation (sie wächst stark, keine Auslöschung), `double` mit dem vollen X
  genügt. Geprüft: stimmt bei Zoom 6e40 auf 10 Stellen mit der direkten MPFR-Rechnung überein.

## Grenzen

- **Exponentbereich von complex128:** `double` reicht nur bis ca. 1e-308. Die Pixelabstände
  (≈ 4 / (zoom · Höhe)) und damit alle Abweichungen z müssen darüber liegen, die Ableitung
  `dX/dc` (≈ 1/Pixelabstand) darunter. `render.py` bricht deshalb bei Pixelabständen
  unter 1e-290 ab (bei 450 Pixeln Höhe also ab etwa Zoom 1e288).
  Für tiefere Zooms braucht man einen **floatexp**-Typ: eine Mantisse (`double` oder `float`)
  plus ein eigener ganzzahliger Exponent. Jede Operation multipliziert die Mantissen,
  addiert die Exponenten und normalisiert. Damit sind Zooms wie 1e10000 möglich,
  allerdings mehrfach langsamer. Kalles Fraktaler 2 und Fraktaler 3 machen das so.
  Für die GPU heißt das: `float` + Exponent statt `double`.
- **Kein Überspringen von Iterationen:** Jedes Pixel rechnet jede Iteration. Das 4e40-Bild
  braucht so 11,8 Mrd. Pixel-Iterationen. BLA (bilineare Approximation) springt hier
  hunderte bis tausende Iterationen auf einmal und ist der nächste Schritt.
- **Keine Erkennung des Inneren:** Pixel im Minibrot laufen bis maxiter
  (Periodizitätsprüfung fehlt).
- **numpy-Tempo:** ca. 20 Durchläufe über die Arrays pro Iteration, ein Kern. Kompilierter
  SIMD-Code oder die GPU sind um Größenordnungen schneller. Das Beispiel ist für die
  Mathematik da, nicht für Tempo.
- **Feste Referenz in der Bildmitte:** Entkommt die Referenz früh (Seahorse-Bild: nach 3.088
  Iterationen), rebasen die Pixel am Orbit-Ende auf den Anfang. Das funktioniert, ist aber
  nicht optimal. Besser ist eine Referenz im Inneren eines Minibrots (siehe `find_minibrot.py`).
- **DE bei großer Tiefe:** Nahe tiefer Minibrots liegt fast in jedem Pixel ein Filament
  näher als 0,01 Pixel. Die DE-Schattierung macht das Bild dann fast schwarz. Deshalb ist
  `--de` optional, das 4e40-Bild ist ohne DE gerechnet.

## Was das für das echte Projekt bedeutet

1. **Rebasing funktioniert wie versprochen:** eine Referenz, 0 echte Fehler, keine
   Glitch-Erkennung und keine Zusatzreferenzen. Das bestätigt die geplante Architektur
   (Perturbation mit Rebasing).
2. **Der Pixelzustand ist klein:** z (2 Zahlen), m (Integer), n, optional dX. Rebasing ist eine
   seltene Verzweigung (ca. 1 auf 3.600 Pixel-Iterationen beim 4e40-Bild), passt also auch
   zur GPU.
3. **Die Referenz ist nicht der Engpass:** 200.000 Iterationen MPFR in 0,25 s, 3,2 MB als
   complex128. Der Aufwand steckt in der Pixelschleife, also gehören Optimierungen dorthin:
   zuerst BLA, dann SIMD/GPU.
4. **Speicherbandbreite zählt:** In Blöcken zu 32.768 Pixeln (Cache) war numpy 6,7x schneller
   als mit allen Pixeln auf einmal. Die Produktions-Engine sollte kachelbasiert arbeiten.
5. **Präzision der Pixel:** Mit `double` gibt es ca. 0,2 % chaotische Pixel, die nur auf
   Sub-Pixel-Ebene abweichen. Mit `float` (24 Bit Mantisse, GPU) wird das mehr. Ob es
   sichtbar wird, lässt sich genau mit dem Ansatz von `validate.py` messen.
6. **`validate.py` als Testvorlage:** Kleines Raster, direkte MPFR-Rechnung als Wahrheit,
   Chaos-Test gegen Fehlalarme. Das eignet sich als automatischer Regressionstest für jede
   spätere Engine (CPU, SIMD, GPU, floatexp, BLA).

## Quellen

- Perturbation für Fraktale: K. I. Martin, SuperFractalThing (2013).
- Rebasing: Zhuoran, fractalforums.org (2021). Übersicht der Deep-Zoom-Theorie:
  https://mathr.co.uk/web/deep-zoom.html
- Distanzschätzung: Milnor/Thurston-Formel, siehe Wikipedia „Plotting algorithms for the
  Mandelbrot set“.
- Seahorse-Koordinate: Wolfgang Beyer, Wikimedia Commons, *Mandel_zoom_14_satellite_julia_island.jpg*.
