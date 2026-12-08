# Anforderungen (Produktziele)

Vom Nutzer festgelegt. Neue Anforderungen werden unten angehängt und nicht umgeschrieben.

| # | Anforderung | Datum |
|---|---|---|
| A1 | **Ziel des Programms: grafisch interessante Stellen entdecken.** Erkunden steht im Vordergrund, nicht Rekordtiefe. | 2026-12-03 |
| A2 | Der Nutzer kann **zwischen verschiedenen Fraktalarten wählen** (Mandelbrot, Multibrot, Burning Ship & Varianten, Hybride, Julia, …; siehe [examples/galerie/](../examples/galerie/README.md)). | 2026-12-03 |
| A3 | Der Nutzer kann **Farben und Farbverläufe (Gradienten) selbst ändern**. | 2026-12-03 |
| A4 | Das **Interface muss verständlich sein**, auch ohne Mathematik-Vorwissen. | 2026-12-03 |
| A5 | Plattform Windows; hardwareeffizient; eindrucksvolle Bilder und Zoomvideos (siehe [entscheidungen/README.md](entscheidungen/README.md), R1–R4). | 2026-12-03 |
| A6 | **Auflösung ganz einfach umschaltbar:** 720p, 1080p, 1440p („2K“), 4K. | 2026-12-03 |
| A7 | **Erkunden in niedriger Auflösung (z. B. 720p), auf Wunsch dieselbe Stelle in hoher Auflösung rendern.** | 2026-12-03 |
| A8 | **So viele Fraktale wie möglich** einbauen, insbesondere möglichst viele 2D-Fraktale, inklusive Newton (siehe [ADR 001](entscheidungen/001-grundarchitektur.md), zwei Rechenwege). | 2026-12-03 |
| A9 | Läuft auf **NVIDIA- und AMD-GPUs** (auch integrierte Grafik). | 2026-12-03 |

## Daraus abgeleitete Ideen (noch nicht beschlossen)

- **Entdeckerhilfen** für A1:
  - automatischer Newton-Zoom zum nächsten Minibrot;
  - Vorschläge „interessante Stelle in der Nähe“;
  - Lesezeichen und Galerie gefundener Orte;
  - optionaler Formel-Mutator.
- **Fraktalauswahl** für A2/A4: Auswahl über Vorschaubilder statt über Formelnamen. Der Formel-Baukasten ist ein Expertenmodus.
- **Gradienten-Editor** für A3:
  - Farbpunkte auf einem Verlauf ziehen;
  - Vorlagen;
  - live auf dem Bild sichtbar, ohne Neuberechnung (Rohdaten + Färbung im Shader).
