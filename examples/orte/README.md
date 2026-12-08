# Sehenswerte Orte im Mandelbrot-Set

Startpunkte zum Testen und Erkunden. Quelle: Recherche-Notizen (nicht veröffentlicht), Abschnitt „Locations“; Community-Orte mit Quellen: [docs/orte/quellen.md](../../docs/orte/quellen.md).

Koordinaten sind als Zeichenketten angegeben, weil sie mehr Stellen haben können, als `double` speichert.

## Exakte Punkte (gut reproduzierbar)

| Name | Realteil | Imaginärteil | Was man sieht | Quelle |
|---|---|---|---|---|
| Wikipedia-Zoom (bis 3,18·10³¹) | `-0.743643887037158704752191506114774` | `0.131825904205311970493132056385139` | Doppelspiralen, Julia-Inseln. Referenz-Zoom: 475 Frames, 136 h auf 6 Kernen | [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Mandelbrot_sequence_new.gif) |
| Misiurewicz M₂₃,₂ | `-0.77568377` | `0.13646737` | Zentrum einer zweiarmigen Spirale im Seahorse Valley | [Wikipedia: Misiurewicz point](https://en.wikipedia.org/wiki/Misiurewicz_point) |
| Misiurewicz M₄,₁ | `-0.10109636384562` | `0.95628651080914` | Verzweigungspunkt mit drei Armen (1/3-Ast) | ebd. |
| Misiurewicz (1/3-Ast, Spitze) | `-0.228155493653962` | `1.115142508039937` | Spitze des anderen Hauptasts des 1/3-Asts | ebd. |
| Hauptantenne | `-1.54368901269208` | `0` | Verzweigungspunkt mit zwei Armen auf der Antenne | ebd. |
| c = i | `0` | `1` | Dendrit-Spitze | ebd. |
| Feigenbaum-Punkt | `-1.401155` | `0` | Häufungspunkt der Periodenverdopplung, selbstähnlicher Zoom entlang der reellen Achse | [Wikipedia: Mandelbrot set](https://en.wikipedia.org/wiki/Mandelbrot_set) |

## Regionen (kein einzelner Punkt)

| Name | Lage | Hinweis |
|---|---|---|
| Seahorse Valley | um `-0.75 + 0.1i`, Talpunkt `-0.75 + 0i` | Spalt zwischen Kardioide und Periode-2-Kreis |
| Elephant Valley | um `0.25 … 0.3 + 0i`, Talpunkt `0.25 + 0i` | „Rüssel“-Strukturen an der Kardioiden-Spitze. Quellen nennen leicht unterschiedliche Bereiche. |

## Tipps aus der Recherche

- **Misiurewicz-Punkte** eignen sich für endlose, selbstähnliche Loop-Videos: Das Muster wiederholt sich mit fester Drehung und Skalierung.
- **Minibrots** findet man am schnellsten, indem man von einem dieser Punkte startet und dann per Newton-Zoom automatisch hineinspringt.
- **Rekord-Koordinaten** (Zoom 10¹⁰⁰⁰ und tiefer) taugen schlecht als Voreinstellung. Sie brauchen 10⁸ bis 10¹² Iterationen.
