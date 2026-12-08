# Herleitung: Tiefzoom für alle 41 Formeln und den Julia-Modus (Paket P2)

- **Stand:** 2026-12-04
- **Auftrag:** Paket P2 der [Roadmap V2](../roadmap-v2.md), Wunsch N2/N9 des Nutzers: „jedes Fraktal deep, auch Julia, so deep wie technisch nur möglich“. Dieses Dokument leitet die Verfahren her und plant die Umsetzung (P4, mehrere Agenten parallel). Es ändert keinen Code.
- **Grundlagen:** [formeln.md](../spec/formeln.md), [engine.md](../spec/engine.md), [perturbation-rebasing.md](perturbation-rebasing.md), [bla.md](bla.md), [betragsformeln.md](betragsformeln.md), [referenzorbit-perioden-newton.md](referenzorbit-perioden-newton.md), [bignum.md](bignum.md), [gpu-zahlentypen.md](gpu-zahlentypen.md), ADR [002](../entscheidungen/002-gpu-zahlentypen-und-dispatch.md)/[004](../entscheidungen/004-bla-stufe-dfexp.md), Messungen [K1](../messungen/k1-bignum.md), [K2/K3](../messungen/k2k3-gpu.md), [K5](../messungen/k5-bla.md).
- **Abstimmung:** P3 ([entwurf/v2-funktionen.md](../entwurf/v2-funktionen.md)) plant Innenerkennung, BLA für Betragsformeln, `OrbitZ` (Exponent je Komponente) und den Formel-Baukasten; P7 ([entwurf/entdecken-v2.md](../entwurf/entdecken-v2.md) §3.8) die Entdecken-Werkzeuge für andere Formeln. Dieses Dokument verweist darauf und ändert sie nicht.
- **Clean Room:** Nur Artikel, Paper, Bücher, Blog- und Forenbeiträge mit Mathematik (Quellen in §12 als [Qn]). Kein Code von GPL/AGPL-Fraktalprogrammen gelesen, die frühe Vorgänger-Analyse nicht benutzt. Eigene Herleitungen sind als „(eigen)“ markiert.
- **Experimente:** eigene Scratch-Crate `p2-experimente` (Rust, dashu als Grundwahrheit) in einem temporären Arbeitsordner (`<Arbeitsordner>\p2-experimente\`, nicht im Repo), Läufe je unter 2 Minuten mit 4 Threads. Ergebnisse in §10. Der Code gehört uns und darf in P4 (Validierungswerkzeug) übernommen werden.

Aufwand wie in P3: **S** = Tage, **M** = ein bis zwei Wochen, **L** = mehrere Wochen (bei Arbeit mit Agenten).

## Inhalt

0. [Ergebnis in Kürze](#0-ergebnis-in-kürze)
1. [Übersicht: alle 41 Formeln und der Julia-Modus](#1-übersicht-alle-41-formeln-und-der-julia-modus)
2. [Gemeinsame Theorie](#2-gemeinsame-theorie)
3. [Referenzorbit: Hochpräzisions-Operationen und Kosten](#3-referenzorbit-hochpräzisions-operationen-und-kosten)
4. [Klassen im Einzelnen](#4-klassen-im-einzelnen)
5. [Julia-Modus für alle Julia-fähigen Formeln](#5-julia-modus-für-alle-julia-fähigen-formeln)
6. [Zahlentypen auf GPU und CPU](#6-zahlentypen-auf-gpu-und-cpu)
7. [Universeller Rückfall: Hochpräzision pro Pixel](#7-universeller-rückfall-hochpräzision-pro-pixel)
8. [Grenzen der Tiefe und MAX_ZOOM_LOG2](#8-grenzen-der-tiefe-und-max_zoom_log2)
9. [Validierungsplan](#9-validierungsplan)
10. [Experimente](#10-experimente)
11. [Umsetzungsplan für P4](#11-umsetzungsplan-für-p4)
12. [Entscheidungen beim Nutzer](#12-entscheidungen-beim-nutzer)
13. [Quellen](#13-quellen)

## 0. Ergebnis in Kürze

1. **Alle 41 Formeln und der Julia-Modus lassen sich tief zoomen.** Keine Formel braucht dauerhaft Hochpräzision pro Pixel. Es gibt nur vier Bausteine, die sich kombinieren:
   - **Perturbation mit exakter Differenzformel** („Delta-Algebra“, §2.1). Für Brüche, `exp`, `sin`, `cos`, `log` und reelle Potenzen gibt es auslöschungsfreie Identitäten, z. B. `sin(Z+δ) − sin Z = cos Z·sin δ − 2 sin Z·sin²(δ/2)`.
   - **Rebasing auf die Orbits der singulären Werte** (kritische Punkte, asymptotische Werte; §2.4). Das verallgemeinert Zhuorans Rebasing [Q5] und folgt der Regel „ein Referenzorbit je kritischem Punkt“ von Heiland-Allen [Q2], [Q3].
   - **Umschalten auf direkte Rechnung**, sobald die Pixel makroskopisch auseinanderliegen (§2.5). Das ist genau dann korrekt, wenn die Abbildung danach keine Genauigkeit mehr „frisst“. Das passiert an kritischen Punkten und an Unstetigkeiten (Zweigwechsel, Zweigschnitte).
   - **Glitch-Detektor mit laufender Fehlerschranke** `Σ = Σ_k ε|δ_k| / (|∂z_k/∂p|·s)` (eigen, §2.3) und **Nachreferenzen**, wo es kein festes Rebasing-Ziel gibt (Phoenix, Manowar, Spider, Unstetigkeiten).
2. **Gemessen** (§10, Grundwahrheit Festkomma mit log2(1/s) + 128 Bit, 64×36 bzw. 48×27 Pixel):
   - Julia z² + c (drei Arten von c) bis 10⁻⁶⁰, Newton z³ − 1 und z³ − 2z + 2 bis 10⁻⁸⁰, Phoenix und Spider bis 10⁻⁴⁰, Manowar bis 10⁻²⁰, Sinus-Parameterebene bis 10⁻⁴⁰.
   - **0 echte Fehler** in allen nicht entarteten Bildern. Jede Abweichung lag innerhalb des vom Detektor gemeldeten Fehlerradius (unter 10⁻⁸ Pixel) oder war markiert.
   - Rein direkte f64-Rechnung ist ab 10⁻³⁰ zu 100 % falsch, der Detektor markiert sie vollständig.
3. **Die Tiefe begrenzt meist nicht die Mathematik, sondern der Referenzorbit:**
   - Polynome wie heute bis `MAX_ZOOM_LOG2 = 33.000` (≈ 10⁹⁹³⁴).
   - Rationale Formeln kosten je Iteration 2–5 Mandelbrot-Iterationen (Division), transzendente 7–30 bei optimierter Umsetzung (exp, sin, cos in Festkomma; naiv gemessen 40–190-mal so viele Produkte wie eine Mandelbrot-Iteration, §3).
   - Die Grenze lässt sich anheben (§8): Die Exponentenbereiche reichen bis etwa 10^(10⁷). Dann kosten Referenzen aber Minuten bis Stunden. Empfehlung: weiche Grenze mit Zeitschätzung.
4. **Ehrliche Grenzen** (keine Rechenfehler, sondern Eigenschaften der Fraktale):
   - **Lyapunov:** Chaotische Bereiche sind in jeder Tiefe statistisches Rauschen. Strukturen (Fenster) gibt es nur bis etwa 10^(−λN/50) bei N Iterationen. Tiefer brauchen mehr Iterationen.
   - **Sinus, cosh, Exponential, Collatz:** Ein Teil der Pixel ist **transient-chaotisch** (beim Sinus gemessen 6–7 % bei 10⁻²⁰/10⁻⁴⁰, bei den anderen erwartet). Ihr n ändert sich schon bei Verschiebung um 10⁻¹¹ Pixel; jedes Verfahren liefert dort Zufallswerte.
   - **Newton/Halley und Sierpiński:** beliebig tief exakt, aber das Bild wiederholt sich (Selbstähnlichkeit hyperbolischer Julia-Mengen bzw. des Dreiecks).
   - **Betragsformeln:** präzisionschaotisches Inneres wie in V1 ([perturbation-rebasing.md](perturbation-rebasing.md) §5).
5. **Umsetzung P4:** 11 Arbeitspakete (WP0–WP8, WP4 dreigeteilt) mit klarer Dateizuordnung (§11), zusammen etwa 3–5 Monate Agentenarbeit. Die erste Welle bringt den größten Nutzen:
   - Julia-Modus der 15 Deep-Formeln (GPU und CPU);
   - Kehrwert-Mandelbrot, Lambda und Potenzturm über Parametertransformation auf vorhandene Wege;
   - Newton-Familie.
6. **Entscheidungen beim Nutzer** (§12): Julia-Parameter c in Hochpräzision (Vertragsänderung), weiche Zoomgrenze, Rückfallstrategie für nicht reparierbare Pixel, Reihenfolge.

## 1. Übersicht: alle 41 Formeln und der Julia-Modus

**Klassen:**
- **K1** Mandelbrot-Familie;
- **K2** Betragsformeln;
- **K3** Parametertransformation auf einen vorhandenen Weg;
- **K4** Newton-artige Julia-Ebenen;
- **K5** rationale Parameterebenen;
- **K6** zwei Zustandsregister;
- **K7** transzendent;
- **K8** stückweise;
- **K9** Lyapunov.

**Kürzel:**
- **PtD** = Perturbation bis makroskopisch, dann direkt;
- **RB** = Rebasing;
- **NR** = Nachreferenzen;
- **MZ** = Programmgrenze `MAX_ZOOM` (heute ≈ 10⁹⁹³⁴).

| # | Formel | Kl. | Verfahren (Kern) | Julia-Modus | Tiefe: erwartet und Grund | Aufw. | Risiko |
|---|---|---|---|---|---|---|---|
| 1 | Mandelbrot | K1 | vorhanden: Perturbation + RB + BLA | Mitten-Referenz + kritischer Orbit (RB), BLA mit B = 0 | MZ; Referenzkosten, Iterationen | M (Julia, alle K1/K2 zusammen) | gering |
| 2–4 | Multibrot 3, 4, 5 | K1 | vorhanden | wie 1 | MZ | (mit 1) | gering |
| 5–6 | Tricorn, Tricorn 3 | K1 | vorhanden (antiholomorph; BLA mit 2×2 siehe P3) | wie 1 | MZ | (mit 1) | gering |
| 7–15 | Burning Ship, BS 3, Celtic, Buffalo, Perp. Mandelbrot, Perp. BS, Herz, Celtic Mandelbar, Perp. Celtic | K2 | vorhanden: diffabs + RB auf 0 | wie 1 (RB auf 0 gilt auch hier) | MZ; präzisionschaotisches Inneres (inhärent), Achsenfehler ab 10³²⁰ bis P3 (`OrbitZ`) | (mit 1) | gering |
| 16 | Newton z³ − 1 | K4 | Referenz (Division), Partialbruch-Delta, PtD, Wurzeln als Fangbereich | – (ist Julia-Ebene) | MZ; Referenz billig (≈ log2 Zoom Iterationen, gemessen 0,9·log2); Bild selbstähnlich | M (K4 zusammen) | gering (E3: 0 Fehler bis 10⁻⁸⁰) |
| 17–18 | Newton z⁴ − 1, z⁵ − 1 | K4 | wie 16 | – | wie 16 | (mit 16) | gering |
| 19 | Newton z³ − 2z + 2 | K4 | wie 16, Pole ±√(2/3) relativ gespeichert; 2-Zyklus = innen | – | wie 16 | (mit 16) | gering (E3) |
| 20 | Newton z⁸ + 15z⁴ − 16 | K4 | wie 16; 4 freie kritische Punkte (z⁴ = −45/14) prüfen, sonst deren Orbits als RB-Ziele | – | wie 16 | (mit 16) | mittel |
| 21 | Newton sin z | K4/K7 | wie 16, Referenz mit sin/cos; Delta `δ − sin δ/(cos Z·cos z)` | – | MZ; Referenz ≈ 30× teurer je Iteration, aber wenige Iterationen | M | mittel |
| 22 | Halley z³ − 1 | K4 | wie 16; keine freien kritischen Punkte ⇒ PtD beweisbar exakt | – | wie 16 | (mit 16) | gering |
| 23 | Nova | K5 | Referenz z₀ = 1, 3 kritische Orbits (z³ = 2R/(3−R)), RB, Taylor-Rest-Form, BLA | Mitte + 3 kritische Orbits | MZ; Referenz ≈ 3× Mandelbrot; Minibrots wie Mandelbrot | L | mittel |
| 24 | Magnet I | K5 | Referenz z₀ = 0; kritische Punkte ±√(1−c) (→ 0), 1 − c, Fixpunkt 1; (N, D)-Kettenregel mit relativ gespeicherten Werten | Mitte + kritische Orbits | MZ; Referenz ≈ 4× Mandelbrot | L | mittel |
| 25 | Magnet II | K5 | wie 24; kritische Punkte numerisch (Newton im Bignum) | wie 24 | MZ; Referenz ≈ 6× Mandelbrot | L | mittel–hoch |
| 26 | Phoenix | K6 | 2 Register, Perturbation ohne RB (keine kritischen Punkte, det J = −P), Detektor + NR | Mitte (z₋₁ = 0) + NR | MZ; NR-Zahl, wo der Detektor anspringt | M (K6 zusammen) | mittel (E4: 0 Fehler bis 10⁻⁴⁰) |
| 27 | Lambda | K3 | Konjugation an Mandelbrot: w = c(½ − z), μ = c/2 − c²/4; Flucht über z = ½ − w/c | Ähnlichkeit δw = −k·δz auf Mandelbrot-Julia | wie Mandelbrot | S (nach WP-T) | gering |
| 28 | Sinus c·sin z | K7 | Referenz mit sin/cos/exp; Delta mit gespeichertem sin Z, cos Z; RB auf π/2 + kπ (ein Orbit dank Vorzeichenbit) | Mitte + kritischer Orbit | technisch MZ; praktisch ≈ 10¹⁰⁰⁰–10³⁰⁰⁰ (Referenz je Iteration 10–30× Mandelbrot, naiv bis 190×); transient-chaotische Pixel | L (K7 zusammen) | mittel (E5: 0 Fehler bis 10⁻⁴⁰) |
| 29 | Exponential c·eᶻ | K7 | asymptotischer Wert 0 = Startwert; RB auf Orbit von 0; multiplikativer Schritt bei Re δ ≪ 0 | Mitte + Orbit von 0 | wie 28 | (mit 28) | mittel |
| 30 | cosh z + c | K7 | kritische Punkte iπk, zwei kritische Orbits (c ± 1) | Mitte + 2 kritische Orbits | wie 28 | (mit 28) | mittel |
| 31 | Potenzturm | K3/K7 | Konjugation an Exponential: λ = Log c, w = λz; δλ = log1p(δc/C) (+2πi am Schnitt); n − 1 | – | wie 29 | S (nach 29) | mittel |
| 32 | Manowar | K6 | identisch mit Phoenix für P = 1 | Mitte + NR | wie 26 | (mit 26) | mittel (E4) |
| 33 | Spider | K6 | 2 Register (z, cₙ), kritische Gerade z = 0 ohne festen Rebasing-Punkt; Detektor + NR | – | wie 26 | (mit 26) | mittel–hoch (E4: 0 Fehler) |
| 34 | Glynn zᵉ + c | K7 | Delta `Zᵉ·expm1(e·log1p(δ/Z))`; RB auf Orbit von 0; Zweigschnitt = Unstetigkeit ⇒ NR; e = 1,5 als z·√z billig | – (ist Julia-Ebene; c fest) | MZ; Referenz 5× (√) bis 60× (exp/log) | M | mittel |
| 35 | Collatz | K7 | Delta über gespeicherte sin(πZ), cos(πZ); unendlich viele kritische Punkte ohne Formel ⇒ Detektor + NR (+ Cache kritischer Orbits) | – | technisch MZ; praktisch NR-Aufwand; reelle Achse chaotisch | L | hoch |
| 36–37 | Barnsley I, II | K8 | affin je Zweig, \|f'\| = \|c\|; Zweigwechsel exakt erkannt ⇒ NR je Zweigregion oder Bignum pro Pixel (billig) | Mitte + NR | MZ | M (K8 zusammen) | mittel |
| 38 | Barnsley III | K8 | stetig stückweise polynomial: `diffmin` wie diffabs; RB auf Orbit von 0 | Mitte + Orbit von 0 | MZ | (mit 36) | gering |
| 39 | Sierpiński | K8 | exakter Bitalgorithmus (erste gemeinsame 1 der Binärdarstellungen, Rest in f64), keine Referenz | – | MZ exakt; Bild selbstähnlich | S | gering |
| 40 | Lyapunov | K9 | reelle Perturbation in u = x − ½, ein kritischer Orbit je Phase der Folge, λ aus Vollwerten; Log-Boden an Pixelauflösung | – | technisch MZ; sinnvoll bis ≈ 10^(−λN/50), darunter Rauschen bzw. glatte Verläufe | M | mittel |
| 41 | Mandelbrot (Kehrwert) | K3 | c = 1/p: C = 1/P (Bignum-Kehrwert), δc = −δp/(P(P+δp)); sonst Mandelbrot-Weg inkl. BLA | – | wie Mandelbrot | S–M | gering |
| – | **Julia-Modus** (alle 27 Julia-fähigen) | – | δc = 0, Startreferenz = Bildmitte, Rebasing-Ziele = Orbits der singulären Werte bei c = k (§5) | – | wie die Parameterebene; Genauigkeit von c (f64) begrenzt die Aussage, nicht die Rechnung | in den Klassen enthalten | gering–mittel |

**Julia-fähig** (`julia_capable`): 1–15, 23–30, 32, 36–38. **Julia-Ebenen von Natur aus** (`pixel_is_z0`): 16–22, 34, 35, 39.

## 2. Gemeinsame Theorie

Schreibweise wie in [formeln.md](../spec/formeln.md):
- Referenz `Z_m` (Hochpräzision, gespeichert mit 53-Bit-Mantisse), Pixel `z = Z_m + δ`, Parameter `c = C + δc`.
- Pixel `p`, Pixelabstand `s`.
- `ε` = Einheitsrundung des Pixel-Zahlentyps: 2⁻⁵³ (f64, floatexp), 2⁻⁴⁸ (double-float), 2⁻²⁴ (f32).

### 2.1 Delta-Algebra: auslöschungsfreie Differenzformeln

Gesucht ist `Δf = f(Z + δ) − f(Z)`, so umgeformt, dass jede Differenz als „kleines δ × beschränkter Faktor“ dasteht ([Q4], [perturbation-rebasing.md](perturbation-rebasing.md) §1). Jeder Teilausdruck `a` liefert ein Paar aus Referenzwert `A` und Differenz `Δa`, der Vollwert ist `a = A + Δa`. Die Regeln laufen bottom-up wie Vorwärts-Differentiation (eigen, Regeln teils in [Q4], [Q7], P3 §7.3):

| Knoten | Δ (exakt) | Bedingung für volle relative Genauigkeit |
|---|---|---|
| `a ± b` | `Δa ± Δb` | – |
| `a·b` | `Δa·b + A·Δb` (b = Vollwert) | – |
| `a²` | `Δa·(2A + Δa)` | – |
| `aⁿ` | `Δa·Σ_{k=0}^{n−1} aᵏ·A^{n−1−k}` (Horner) | – |
| `1/a` | `−Δa / (A·a)` | `A` relativ genau, auch nahe 0 (Pol) |
| `a/b` | `(Δa·B − A·Δb) / (B·b)` | `A`, `B` relativ genau |
| `exp a` | `exp(A)·expm1(Δa)` | `exp A` relativ genau (immer, wenn aus dem Bignum) |
| `sin a` | `cos A·sin Δa − 2 sin A·sin²(Δa/2)` | `sin A`, `cos A` relativ genau (nahe Nullstellen!) |
| `cos a` | `−sin A·sin Δa − 2 cos A·sin²(Δa/2)` | wie `sin` |
| `sinh a`, `cosh a` | `cosh A·sinh Δa + 2 sinh A·sinh²(Δa/2)` bzw. `sinh A·sinh Δa + 2 cosh A·sinh²(Δa/2)` | wie `sin` |
| `tan a` | `sin Δa / (cos A·cos a)` | `cos A` relativ genau |
| `log a` | `log1p(Δa/A)` (+ 2πik bei Schnittüberquerung) | `A` relativ genau |
| `aᵉ` (e reell) | `Aᵉ·expm1(e·log1p(Δa/A))` (+ Zweigkorrektur `e·2πik`) | `A`, `Aᵉ` relativ genau |
| `\|a\|` (reell) | `diffabs(A, Δa)` | Vorzeichen von `A` exakt |
| `min(a, 0)` | `(Δa − diffabs(A, Δa))/2` | wie `\|a\|` |
| `conj a` | `conj Δa` | – |
| Fallunterscheidung `cond(a) ? f : g` | gleicher Zweig: `Δf` bzw. `Δg`; anderer Zweig: `g(a) − f(A)` ist **makroskopisch** | Zweigwahl aus `A + Δa` exakt; Wechsel = Ereignis (§2.6) |

**Warum diese Formen:**
- `expm1`, `log1p`, `sin Δa` und `sin²(Δa/2)` haben für kleine Argumente volle relative Genauigkeit. Sie sind die „relativen Funktionen“, die f32r/dfexp brauchen (§6).
- `cos(A + Δa/2)·2 sin(Δa/2)` ist gleichwertig zu `cos A·sin Δa − 2 sin A·sin²(Δa/2)`. Die zweite Form braucht nur gespeicherte Referenzwerte und keinen Vollwert im Kosinus, deshalb ist sie für GPU und Speicherung besser.
- **Ultra Fractal** schreibt, nicht ganzzahlige Potenzen ließen sich nicht in Perturbationsform bringen [Q8]. Mit `log1p`/`expm1` geht es doch, solange der Zweigschnitt beachtet wird (eigen).

**Grundregel für die Referenzwerte:** Jeder Teilausdruck, der nahe 0 kommen kann und multiplikativ eingeht, muss **aus dem Bignum** mit relativer Genauigkeit kommen. Aus dem gerundeten `Z` in floatexp nachgerechnet wäre er absolut auf `ε|Z|` genau.

Typisch betrifft das:
- `f'(Z)` nahe kritischer Punkte;
- `N(Z)`, `D(Z)` nahe Null- und Polstellen;
- `sin Z`, `cos Z` nahe ihren Nullstellen;
- `Z − q` für jeden Sonderpunkt `q`.

Diese Werte entstehen beim Referenzorbit ohnehin (oder kosten wenige Produkte mehr). Sie werden je Schritt als **Hilfswerte** (`aux`) gespeichert (§11, WP0).

**Taylor-Rest-Form (eigen):** Verschwindet der lineare Koeffizient an einem kritischen Punkt, schreibt man

```
Δf = f'(Z)·δ + R₂(Z, δ)
```

mit `f'(Z)` aus dem Bignum und `R₂` in geschlossener, auslöschungsfreier Form. Beispiel Nova, `g(z) = (1 − R/3)z + (R/3)/z²`:

```
1/(Z+δ)² − 1/Z² + 2δ/Z³ = δ²·(3Z + 2δ) / (Z³·(Z+δ)²)
⇒ Δg = g'(Z)·δ + (R/3)·δ²·(3Z + 2δ) / (Z³·z²)
```

### 2.2 Rationale Abbildungen: Division in der Delta-Formel

Für `R = P/Q` gibt es zwei gleichwertige Wege (eigen):

1. **Partialbrüche** `R(z) = Polynom(z) + Σ a_jk/(z − p_j)^k`. Jeder Polterm hat die Delta-Form
   ```
   1/u^k − 1/U^k = −δ·Σ_{i=0}^{k−1} u^i·U^{k−1−i} / (u^k·U^k),   u = z − p, U = Z − p.
   ```
   Beispiel Newton z³ − 1, `N(z) = 2z/3 + 1/(3z²)`:
   ```
   ΔN = (2/3)·δ − δ·(2Z + δ) / (3·Z²·z²)
   ```
2. **Kreuzmultiplikation** `ΔR = (ΔP·Q − P·ΔQ)/(Q·q)` mit relativ gespeicherten `P(Z)`, `Q(Z)`.

**Pole sind harmlos, kritische Punkte nicht.** Nahe einem einfachen Pol ist R lokal eine Möbius-Abbildung. Sie erhält relative Information:
- Ein relativer Fehler η von `z − p` wird zu einem relativen Fehler ≈ η von `R(z)`.
- Das Verhältnis von Pixelabstand zu Fehler (§2.3) bleibt gleich (eigen; in E3 bestätigt).

Nötig ist nur, dass `Z − p` relativ genau vorliegt, wenn die Referenz selbst nahe am Pol vorbeiläuft. Dafür speichert man `W_p = Z − p` aus dem Bignum (bei Newton z³ − 1 ist p = 0, dort reicht `Z` selbst).

### 2.3 Fehlermodell und Glitch-Detektor (eigen)

Sei `T_n = ∂z_n/∂p` die Ableitung nach der Pixelkoordinate (bei zwei Registern ein Vektor, bei Betragsformeln eine 2×2-Matrix). Dann ist `σ_n = |T_n|·s` der Abstand benachbarter Pixel nach n Schritten.

- **Ein Rechenfehler `e_k`** in Schritt k wirkt in erster Ordnung wie eine Verschiebung des Pixels um `e_k/|T_k|`. In Pixeln ist das `e_k/σ_k`.
  - Für Julia-Ebenen ist das exakt (Kettenregel).
  - In Parameterebenen gilt es näherungsweise, für expandierende Abschnitte im Grenzwert exakt.
- **Laufende Fehlerschranke:**
  ```
  Σ_n = Σ_{k≤n} e_k / σ_k,    e_k ≈ c_f·ε·|δ_k|   (Perturbation)   bzw.   c_f·ε·|z_k|   (direkt)
  ```
  `c_f` ist eine kleine Konstante je Formel (Zahl der Rundungen).
- **Aussage:** Ist `Σ_N ≤ τ` (z. B. τ = 10⁻³ Pixel), so ist das Ergebnis in erster Ordnung das **exakte Ergebnis eines Punkts im Abstand ≤ τ Pixel**. Das ist so gut wie Supersampling-Jitter. Genauer lässt sich ein Pixel nicht sinnvoll definieren, wenn sich das wahre n innerhalb eines Bruchteils eines Pixels ändert.
- **Kosten:** eine komplexe Multiplikation und Addition je Schritt (`T ← f_z·T + f_c·s`). Das ist dieselbe Größe wie die Ableitung der Distanzschätzung. Mit BLA: `T ← A·T + B·s`.
- **Wann Σ wächst:**
  1. **Lineare Phase:** `δ_k ≈ T_k·(Pixelversatz zur Referenz)`, der Zuwachs je Schritt ≈ `ε·W` (W = Bildbreite in Pixeln), harmlos.
  2. **Kritischer Punkt q, den das Pixel passiert, die Referenz aber nicht:** σ schrumpft um `|f'(z)| ≈ |f''(q)|·|z − q|`, δ nicht. Der Zuwachs steigt um `1/|z − q|`. Das ist der klassische Glitch.
  3. **Direkte Rechnung:** Zuwachs `ε|z_k|/σ_k`.
  4. **Anziehende Becken** (Wurzeln, Inneres): σ → 0. Σ explodiert, das Ergebnis ist aber stabil. Das sind **Fehlalarme**, gemessen in E3/E4. Abhilfe:
     - Σ in **Fangbereichen** nicht weiterzählen (Kreisscheiben um Wurzeln und anziehende Zyklen, `|z| > R`);
     - oder auf den Fixpunkt rebasen (dann schrumpft δ mit);
     - oder die Innenerkennung aus P3 nutzen.

     NaN bzw. `T = 0` zählt als „markiert“.
- **Vergleich mit Pauldelbrots Kriterium** `|Z + z| < G·|Z|` [Q1]: Es misst denselben Mechanismus nur für den kritischen Punkt 0 der Mandelbrot-Familie, mit einer Schwelle G zwischen 10⁻² und 10⁻⁸, die man raten muss. Σ ist formelunabhängig und liefert die Fehlergröße in Pixeln.
- **Grenzen des Detektors:**
  - Er ist eine Abschätzung erster Ordnung.
  - Bei zwei Registern ist |T| eine Norm und kein Pixelabstand im strengen Sinn. Querfehler zur Pixelkurve werden nur über ihre Norm erfasst.
  - In E2–E5 gab es **kein** unmarkiertes Pixel, dessen Abweichung außerhalb des gemeldeten Radius lag.

### 2.4 Rebasing auf die Orbits der singulären Werte

**Zhuoran** [Q5]: Ist `|z| < |δ|`, dann `δ ← z`, `m ← 0`. Das ist exakt und verhindert Glitches, weil der Orbit von 0 (der kritische Orbit) durch den einzigen Ort läuft, an dem Information verloren geht.

**Verallgemeinerung:**
- **Heiland-Allen** [Q2], [Q3]: Mehrere kritische Punkte brauchen je einen Referenzorbit. Beim Rebasing nimmt man den, der `|(Z − Z_o) + z|` minimiert. Hybride brauchen einen Orbit je Phase.
- **Ergänzungen** (eigen):
  1. **Sonderpunkte.** Je Formel eine Liste `q_j` mit Art:
     - **kritisch** (`f'(q) = 0`) → eigener Orbit, Rebasing dorthin;
     - **Pol** → nur relativ gespeicherter Abstand, lokale Formel, danach direkt (§2.2);
     - **anziehender Fixpunkt** (Wurzel) → konstanter Orbit oder Fangbereich;
     - **asymptotischer Wert** (exp: 0) → Orbit des Werts, Rebasing „nach dem Schritt“.
  2. **Test mit relativer Genauigkeit.** `|z − q| < |δ|` wird als `|W_m + δ| < |δ|` gerechnet, mit `W_m = Z_m − q` aus dem Bignum für den nächstgelegenen Sonderpunkt (Index und Wert je Schritt gespeichert).

     Hängt q vom Parameter ab (Magnet: q = ±√(1 − c)), kommt der exakte Zusatzterm dazu:
     ```
     q(c) − q(C) = −δc / (√(1−c) + √(1−C))
     ```
  3. **Familien kritischer Punkte mit wenigen kritischen Werten** (sin, cosh): Alle `q_k = π/2 + kπ` haben die Werte ±c.
     - Ein Orbit reicht, wenn die Abbildung ungerade ist (`f(−z) = −f(z)`).
     - Der Pixelzustand bekommt ein Vorzeichenbit σ: `z = σ·(Z_m + δ)`.
     - Der erste Schritt nach dem Rebasing wird geschlossen gerechnet: `f(q_k + w) = (−1)^k·c·cos w`, also
       ```
       δ' = δc − 2c·sin²(w/2),   σ' = (−1)^k
       ```
       (E5).
  4. **Rebasing aus der direkten Rechnung heraus** erhält die Genauigkeit (eigen):
     - Direkt hat `z` den absoluten Fehler `ε|z|`.
     - Rebasing auf den kritischen Orbit mit `δ = z − q` ändert den Fehler nicht.
     - Die folgenden Schritte rechnen aber relativ zu einem hochgenauen Orbit weiter. Die Kompression am kritischen Punkt trifft Signal und Fehler gleich, das Verhältnis ρ (§2.5) bleibt.
     - Ohne Rebasing ginge um den Faktor `|z − q|` verloren.
  5. **Ende einer Referenz** (Flucht, Länge, Konvergenz):
     - Ist der Start der Referenz kritisch, rebased man auf deren Start (wie heute).
     - Sonst schaltet man auf direkte Rechnung um (§2.5) und bleibt durch Punkt 4 geschützt.
     - Endet die Referenz, solange die Pixel noch dicht bei ihr liegen, ist das der bekannte Fall „Referenz zu früh entkommen“: Der Detektor schlägt an (E2, entartete Orte), die Engine nimmt das tiefste Pixel als neue Referenz (wie V1).

### 2.5 Umschalten auf direkte Rechnung: Kriterium und Fehleranalyse

**Frage:** Darf ein Pixel, dessen Abweichung makroskopisch geworden ist, in f64 (bzw. double-float) direkt weiterrechnen?

**Kriterium (eigen):**
```
ρ_k = σ_k / (ε·|z_k|) ≥ 2^G   für alle k ab dem Umschalten        (G ≈ 20–30)
```
Gleichwertig: Σ wächst nach dem Umschalten um höchstens `τ`. Geprüft wird laufend mit dem Detektor (§2.3).

**Wann es gilt (hyperbolische Dynamik):**
- Liegen alle kritischen Punkte in Fatou-Komponenten, die von anziehenden Zyklen angezogen werden, dann hat die postkritische Menge positiven Abstand `d_P` von der Julia-Menge J. Auf einer Umgebung von J ist f expandierend, `|(fⁿ)'| ≥ K·λⁿ`, λ > 1 [Q18].
- Pixel nahe J haben dann geometrisch wachsendes σ bei beschränktem |z|. Die Zuwächse von Σ fallen geometrisch, Σ bleibt bei `≈ ε·|z|·const/σ_Umschalt`.
- Pixel, die in eine Fatou-Komponente fallen, sind entschieden (Fangbereich).
- Ergebnis: **PtD ist exakt im Sinn von §2.3.**
- Beispiele:
  - Newton zᵈ − 1: freier kritischer Punkt = Pol 0, `N(z) ≈ 1/(dz^{d−1})` erhält relative Information;
  - Halley z³ − 1: kritische Punkte nur an den Wurzeln, `H' = 2(z³−1)²/(2z³+1)²`, eigen;
  - Newton z³ − 2z + 2: freier kritischer Punkt im superanziehenden 2-Zyklus;
  - Julia-Mengen mit c in einer hyperbolischen Komponente.

**Wann es nicht gilt:**
1. **Kritischer Punkt in J oder dicht an J:**
   - c auf ∂M: Misiurewicz-, parabolische, Siegel-Parameter;
   - c nahe einem tiefen Minibrot: kleine Julia-Kopien um 0 mit Durchmesser r, der Orbit kehrt alle p Schritte bis auf ≈ r an 0 heran;
   - jeder Durchgang im Abstand d kostet `log2(1/d)` Bit.
2. **Parameterebenen allgemein:** Nahe Minibrots und eingebetteten Julia-Mengen kehren die Pixelbahnen wiederholt zum kritischen Punkt zurück. Das ist der Grund für das Rebasing im Mandelbrot-Weg.
3. **Stückweise Abbildungen:** Eine falsche Zweigwahl ist nicht klein. Wird sie getroffen, solange σ < ε|z|, ist das Ergebnis Zufall.
4. **Chaotische beschränkte Dynamik** (Lyapunov im Chaos, transiente Chaos-Pixel): Auch σ wächst exponentiell; ρ bleibt groß. Das Ergebnis ist im Sinn von §2.3 richtig, als Funktion des Pixels aber Rauschen.

**Alternativen, wo es nicht gilt:**
- Rebasing auf die kritischen Orbits (exakt, billig; §2.4). Damit ist „direkt“ nur noch ein Sonderfall: Referenz = Orbit eines singulären Werts mit makroskopischem δ.
- Mehrfachreferenzen (§2.6).
- Hochpräzision pro Pixel für den Rest (§7).

**Messung:** Für c in einem tiefen Minibrot (Periode 702, E2) hat PtD `Σ ≤ 4·10⁻⁹` Pixel und 0,3–0,4 % Pixel, deren n innerhalb dieses Radius springt. Mit Rebasing auf den kritischen Orbit ist `Σ ≤ 9·10⁻¹³`, keine Abweichung.

**Wozu PtD dann noch?**
1. Bei Formeln, deren Referenz endet, ohne dass ein kritischer Start existiert: Newton-Familie (die Referenz konvergiert), Pixelebenen.
2. Als schneller Pfad: Direkte Schritte sind bei transzendenten Formeln nicht teurer als Delta-Schritte, sparen aber die Speicherzugriffe auf den Orbit.

### 2.6 Glitch-Behandlung ohne festes Rebasing-Ziel: Nachreferenzen

Für Phoenix, Manowar, Spider, Collatz, Barnsley I/II und den Glynn-Zweigschnitt gibt es kein festes Rebasing-Ziel. Dort gilt:

1. **Ein Pixel ist „markiert“**, wenn `Σ > τ` (§2.3) oder ein Zweigwechsel eintritt, solange `σ < 2^G·ε·|z|`. Letzteres ist bei stückweisen Formeln eine **exakte** Erkennung.
2. **Nachreferenz:** Die Engine wählt ein markiertes Pixel als neue Referenz. Gewählt wird das mit dem größten n. Sie rechnet dafür einen Orbit und alle markierten Pixel neu mit `δc = p − C_neu`. Das wiederholt sie, bis keine markierten Pixel bleiben oder ein Budget (z. B. 16 Referenzen) erschöpft ist.

   Das ist Pauldelbrots Glitch-Korrektur aus der Zeit vor dem Rebasing [Q1], mit dem formelunabhängigen Detektor.
3. **Rest:** Hochpräzision pro Pixel (§7) oder Flag `APPROX`, je nach Einstellung (Entscheidung §12).

### 2.7 BLA für alle holomorphen Klassen

Für `z' = f(z, c)` holomorph ist der Einzelschritt `δ' ≈ A·δ + B·δc` mit `A = f_z(Z, C)`, `B = f_c(Z, C)` (im Julia-Modus `B = 0`). Der Radius folgt aus den Termen zweiter Ordnung wie in [bla.md](bla.md) §1 und P3 §7.4:
```
R = max{0, min( 2ε|A|/|f_zz|, ε'·d_Pol ) − |B|·|δc|_max/|A|}   (dazu der Mischterm |f_zc|·|δc| ≤ ε|A| als Bedingung)
```
`d_Pol` ist der Abstand zum nächsten Pol, `ε' ≈ 1/4`. Die Verschmelzung bleibt unverändert.

| Klasse | A | B | Besonderheit |
|---|---|---|---|
| K1 | `d·Z^{d−1}` | 1 | vorhanden |
| K3 Kehrwert, Lambda | wie Mandelbrot | 1 | auf das transformierte δc |
| K4 Newton | `N'(Z)` (aus dem Bignum) | 0 | nur δ-Teil; sehr wirksam in der linearen Phase |
| K5 Nova | `g'(Z)` | 1 | `f_zz = 2R/Z⁴` |
| K5 Magnet | `f'(Z)` | `f_c(Z)` | Pole von g begrenzen R |
| K7 Exponential | `C·e^Z = Z_{m+1}` | `e^Z` | `R = 2ε − \|δc\|/\|C\|`: absolut klein |
| K7 Sinus | `C·cos Z` | `sin Z` | |
| K7 cosh | `sinh Z` | 1 | |
| K6 Phoenix | 2×2-Matrix über ℂ `[[2Z, P], [1, 0]]` | `(1, 0)` | Matrix-BLA, Normen über Singulärwerte |
| K8 Barnsley I/II | `c` (exakt linear!) | `Z ∓ 1` | Radius = Abstand zur Zweiggrenze; nur der Mischterm `δ·δc` ist nichtlinear |
| K9 Lyapunov | `−2R_k·U` | `1/4 − U²` | dazu Summe der Logarithmen (§4.9) |
| K2 Betragsformeln | 2×2 real | – | P3 §2 |

**Priorität:**
- BLA lohnt erst ab etwa 5.000 Iterationen pro Pixel (ADR 002). Das betrifft Parameterebenen mit Minibrots: K1, K3, K5, K7.
- Für K4 (wenige Iterationen) und K6/K8 ist BLA optional.

## 3. Referenzorbit: Hochpräzisions-Operationen und Kosten

`fz-num` hat heute nur Addition, Subtraktion, Produkt, Quadrat, `·k` und Betrag im Festkomma (`Fixed`, ganzzahliger Teil < 2⁶⁴). Es fehlen:

| Operation | Verfahren (Lehrbuch [Q11], [Q12], [Q10]) | Kosten in Produkten M(n) | gebraucht von |
|---|---|---|---|
| Kehrwert, Division | Newton `x ← x(2 − ax)` mit Präzisionsverdopplung; Division als `a·(1/b)` mit einem Korrekturschritt | ≈ 2–3 M(n) (Kehrwert), +1 (Division) | K3 Kehrwert (einmal), K4, K5, Newton sin |
| Quadratwurzel | Newton auf `1/√a` mit Verdopplung, dann `a·(1/√a)` | ≈ 2–3 M(n) | Magnet-Sonderpunkte (einmal), Glynn e = 1,5 (je Schritt), Rückwärtsiteration |
| komplexe Wurzel | `√z = √((\|z\|+x)/2) + i·sgn(y)·√((\|z\|−x)/2)` | 3 Wurzeln ≈ 8 M(n) | Glynn, Startpunkte |
| exp | Reduktion `x = k·ln2 + r`, Halbierung `r/2^j`, Taylor (Paterson–Stockmeyer bzw. Rechteckzerlegung), j-mal quadrieren; besser: Tabellenreduktion nach Johansson | naiv gemessen 40–220 M(n) (0,5–10 kBit); optimiert ≈ 2√(n/j) + j ≈ 25–60 | K7 |
| sin, cos (zusammen) | Reduktion mod π/2, Halbierung, Taylor beider Reihen, Verdopplungsformeln | naiv 71–330 M(n); optimiert ≈ 30–80 | K7, Newton sin |
| ln | Newton auf exp (kubische Variante `y ← y + 2(x − e^y)/(x + e^y)`) mit Verdopplung, oder AGM [Q11] | ≈ 1,5–2× exp | Potenzturm (einmal), Glynn (allgemeines e) |
| atan2 | Newton auf tan bzw. komplexes log über AGM | ≈ wie ln | Potenzturm, Glynn |
| π, ln 2 | Machin bzw. Reihe `Σ 1/(k·2^k)`; nur Divisionen durch kleine Ganzzahlen; je Präzision zwischenspeichern | linear in n, einmalig | K7 |

**Gemessen** (E1, naive Taylor-Fassung mit Halbierung um ≈ √n/2 Bit, gezählt in Festkomma-Produkten; „D“ = Divisionen):

| Bit | exp | sin+cos | komplexes sin (`sin x·cosh y + i cos x·sinh y`) | Mandelbrot-Iteration | Verhältnis kompl. sin / Mandelbrot (Produkte) |
|---:|---:|---:|---:|---:|---:|
| 512 | 40 | 71 | 116 + 1 D | 3 | ≈ 39 |
| 1.024 | 60 | 99 | 164 + 1 D | 3 | ≈ 55 |
| 3.392 | 118 | 185 | 311 + 1 D | 3 | ≈ 104 |
| 10.240 | 220 | 330 | 558 + 1 D | 3 | ≈ 186 |

Mit Paterson–Stockmeyer und Tabellenreduktion ([Q10] meldet 3- bis 30-fache Beschleunigung gegenüber MPFR bis 4 kBit) sind **20–60 M(n) für ein komplexes sin** realistisch, also 7–20 Mandelbrot-Iterationen.

**Zeit je Referenziteration** mit dem eigenen Bignum. M(n) nach K1, ADX-Kern, kurzes Produkt, 1 Thread: ≈ 0,05 µs bei 0,5 kBit, 0,17 µs bei 1 kBit, 0,8 µs bei 3,4 kBit, 4,5 µs bei 10 kBit, 40 µs bei 33 kBit.

| Klasse | M(n) je Iteration | 10¹⁰⁰ | 10¹⁰⁰⁰ | 10³⁰⁰⁰ | 10¹⁰⁰⁰⁰ |
|---|---:|---:|---:|---:|---:|
| K1 Mandelbrot (3 Quadrate) | 3 | 0,15 µs | 1,7 µs (gemessen, K1) | 9 µs (K1) | 76 µs (K1) |
| K5 Nova/Magnet (Kehrwert + Produkte) | 8–15 | 0,6 µs | 8 µs | 50 µs | 0,5 ms |
| K7 Sinus/cosh/exp (optimiert) | 30–80 | 3 µs | 40 µs | 0,25 ms | 2,5 ms |
| K7 naiv (wie gemessen) | 120–560 | 10 µs | 0,25 ms | 1,4 ms | 20 ms |

**Folgerung:** Eine transzendente Referenz mit 10⁵ Iterationen bei 10¹⁰⁰⁰ dauert optimiert ≈ 4 s, naiv ≈ 25 s. Bei 10¹⁰⁰⁰⁰ und 10⁶ Iterationen sind es 40 min bis 6 h.

**Projektive Koordinaten als Alternative zur Division (eigen):**
- Für rationale R schreibt man `z = u/v` und iteriert `(u, v) ← (P̃(u, v), Q̃(u, v))` homogen. Beispiel Newton z³ − 1: `u' = 2u³ + v³`, `v' = 3u²v`.
- Nach jedem Schritt wird mit einer Zweierpotenz normiert, das ist exakt.
- Das braucht **keine Bignum-Division**. Festkomma mit `max(|u|, |v|) ≈ 1` hat gleichmäßige Genauigkeit in der chordalen Metrik der Riemannschen Zahlenkugel, also passend für rationale Abbildungen.
- `Z = u/v` und die Hilfswerte entstehen dann per floatexp-Division (billig).
- Nachteil: Werte nahe 0 und ∞ sind nur absolut genau. Die relativ genauen Sonderpunkt-Abstände (§2.4) brauchen dann doch eine Division (oder die Rechnung im passenden Kartenbereich).
- **Empfehlung:** echte Division in `fz-num` (wird ohnehin für Kehrwert-Mandelbrot, Wurzeln und den Formel-Baukasten gebraucht). Projektive Koordinaten nur, falls die Division in der Messung zu teuer ist.

**Sonderpunkte im Bignum:**
- Kritische Punkte und Pole, die von c abhängen (Magnet ±√(1 − c), 1 − c; Magnet II: Nullstellen von Polynomen 3./4. Grades; Nova ∛(2R/(3 − R))), werden einmal je Referenz bestimmt.
- Verfahren: f64-Startwert (Durand–Kerner), dann Newton im Bignum mit Präzisionsverdopplung, ≈ log2(n/53) + 2 Schritte.
- Kosten vernachlässigbar.

## 4. Klassen im Einzelnen

### 4.1 K1/K2: Mandelbrot-Familie und Betragsformeln

- **Parameterebene:** fertig (V1).
- **Offene Punkte aus P3:** BLA für Betragsformeln, `OrbitZ` gegen den Achsenfehler, Innenerkennung.
- **Julia-Modus:** §5.
- Die Delta-Formeln aus [formeln.md](../spec/formeln.md) §2.2 gelten unverändert mit `δc = 0`. Rebasing auf den kritischen Orbit (Orbit von 0 bei c = k).
  - Bei den Betragsformeln ist 0 zugleich Faltpunkt beider Achsen. Das Rebasing auf 0 ist dasselbe wie in der Parameterebene.
  - Die Achsen selbst behandelt `diffabs` exakt.

### 4.2 K3: Parametertransformation (Kehrwert-Mandelbrot, Lambda, Potenzturm)

**Idee:** Diese drei Formeln sind lokal konforme Bilder vorhandener Wege. Die Engine bildet die Bildmitte im Bignum ab, die Pixel exakt per Formel; den Rest erledigt der Ziel-Weg.

**Kehrwert-Mandelbrot** (c = 1/p, N9). Bildmitte P (Bignum), Pixel `p = P + δp`.
```
C = 1/P                        (Bignum-Kehrwert, einmal je Referenz)
δc = 1/(P + δp) − 1/P = −δp / (P·(P + δp))      (exakt, auslöschungsfrei solange P + δp ≠ 0)
```
- **Lokal eine Ähnlichkeit** mit `dc/dp = −1/P²`:
  - Zoom im c-Raum = Zoom·|P|²;
  - Drehung = θ + π − 2·arg P;
  - Pixelabstand im c-Raum `s_c = s/|P|²`.

  Die Verzerrung über das Bild ist relativ `|δp/P|`, also 10⁻ᵏ in der Tiefe. Die exakte Formel erfasst sie trotzdem.
- **Präzision:** `bits_for_zoom(Zoom·|P|², H)`. Interessant ist nur |P| ≥ ½, weil 1/p ∈ M ⇒ |1/p| ≤ 2.
- **BLA:** `|δc|_max` aus der exakten Formel an den vier Ecken, sonst unverändert.
- **Distanzschätzung:** `dz/dp = dz/dc·(−1/p²)` je Pixel.
- **Minibrot-Suche und „Zum nächsten Minibrot“** laufen im c-Raum. Zurück geht es mit `p = 1/c_Kern` (Bignum-Kehrwert), `Zoom_p = Zoom_c/|P|²`.
- **Sonderfall:** `p = 0` → ESCAPED mit n = 0. Das kommt nur bei flachem Zoom um den Ursprung vor (V1-Regel).
- **GPU:** δc je Pixel braucht eine komplexe Division in dfexp: Kehrwert mit f32-Startwert und einem DF-Newton-Schritt, ≈ 44 Bit. Alternativ rechnet die CPU die δc vor.

**Lambda** `z' = c·z(1 − z)`, z₀ = ½. Mit `w = c(½ − z)` gilt (eigen, Standardkonjugation):
```
w' = w² + μ(c),   μ(c) = c/2 − c²/4,   w₀ = 0
μ(C + δc) − μ(C) = (δc/4)·(2 − 2C − δc)        (exakt)
```
- Lambda ist damit Mandelbrot mit transformierter Pixelabbildung. BLA, Periode, Newton und Minibrot-Suche gelten unverändert.
- **Flucht:** Die Spezifikation prüft `|z| > R`. Der Kern rechnet aus dem Vollwert `z = ½ − w/c` (makroskopisch, f64 genügt). So bleiben n und `frac` identisch zu V1.
- **Verzweigung:** `μ'(c) = (1 − c)/2` verschwindet bei c = 1 (Bild: Spitze μ = ¼). Die Lambda-Ebene ist dort eine zweiblättrige Überlagerung von M. Die exakte Formel für δμ gilt weiter. Die Minibrot-Suche bildet zurück mit `c = 1 ± √(1 − 4μ)`; der Zweig ist der nächste zum aktuellen c.
- **Julia-Modus** (c = k fest): `δw = −k·δz`, eine reine Ähnlichkeit. Also Mandelbrot-Julia bei `μ(k)` mit gedrehter und skalierter Ansicht und Mitte `W₀ = k(½ − Z₀)` (Bignum).

**Potenzturm** `z' = exp(z·Log c)`, z₀ = 1. Mit `λ = Log c` und `w = λz` gilt (eigen):
```
w' = λ·e^w,   w₀ = λ        ⇒  wₙ = (Exponential-Orbit von 0 mit Parameter λ)_{n+1}
δλ = Log(C + δc) − Log C = log1p(δc/C) + 2πi·k      (k = Schnittkorrektur, Hauptzweig)
```
- **Abbruch:**
  - Tetration entkommt bei `Re w > 50` (= Exponential-Flucht, Zählung um 1 versetzt) oder bei `|w| > 10¹⁰·|λ|`. Beides prüft der Kern am Vollwert.
  - `c = 0` → INTERIOR wie V1.
- **Unstetigkeit:** Die negative reelle Achse in der c-Ebene ist eine Unstetigkeit der Formel (Hauptzweig). Die Pixelabbildung behandelt sie exakt über k.
- **Referenzparameter** `Λ = Log C`: komplexes ln im Bignum, einmal.

### 4.3 K4: Newton-artige Julia-Ebenen (Newton ×6, Halley)

Diese Formeln haben keinen Parameter. Das Bild ist die Julia-Menge einer festen rationalen (bzw. meromorphen) Abbildung.

**Referenz:**
- Orbit der Bildmitte im Bignum mit Division.
- Er endet, wenn er konvergiert (Schritt < 2^(−bits)) oder entkommt (`|z| > 10¹⁰`).
- Länge ≈ log2(Zoom) (E3: 91 bei 10⁻³⁰, 228 bei 10⁻⁸⁰), also billig: bei 10¹⁰⁰⁰ etwa 3.000–7.000 Iterationen mit je ≈ 10 M(n), zusammen unter 60 ms.

**Delta-Formeln** (Partialbrüche, §2.2):

| Formel | Zerlegung | Δ |
|---|---|---|
| z³ − 1 | `2z/3 + 1/(3z²)` | `(2/3)δ − δ(2Z + δ)/(3Z²z²)` |
| z⁴ − 1 | `3z/4 + 1/(4z³)` | `(3/4)δ − δ(z² + zZ + Z²)/(4Z³z³)` |
| z⁵ − 1 | `4z/5 + 1/(5z⁴)` | `(4/5)δ − δ(z+Z)(z²+Z²)/(5Z⁴z⁴)` |
| z³ − 2z + 2 | `2z/3 + ((4/3)z − 2)/(3z² − 2)` | `(2/3)δ + δ·[6(z+Z) − 4Zz − 8/3] / [(3z²−2)(3Z²−2)]`; Pole ±√(2/3) mit `W_± = Z ∓ p` relativ (E3) |
| z⁸ + 15z⁴ − 16 | `N = z − p/p'`, `p' = 4z³(2z⁴ + 15)` | Kreuzmultiplikation mit relativ gespeicherten `p(Z)`, `p'(Z)`; Pole 0 und z⁴ = −7,5 |
| sin z | `N = z − tan z` | `δ − sin δ/(cos Z·cos z)` mit `cos z = cos Z·cos δ − sin Z·sin δ`; Pole π/2 + kπ über `W = Z − q` |
| Halley z³ − 1 | `H = z(z³+2)/(2z³+1)` | Kreuzmultiplikation; Pole 2z³ = −1 |

**Verfahren: PtD.** Perturbation, bis `|δ| > 2⁻²⁰·max(|Z|, 1)` oder die Referenz endet, dann direkt in f64 (CPU) bzw. double-float (GPU).
- Konvergenztest `|z_{n+1} − z_n| < 10⁻⁹` am Vollwert. Er ist makroskopisch, sein absoluter Fehler `ε|Z|` liegt 10⁷-fach darunter.
- Wurzelindex wie V1.
- Fangbereiche um die Wurzeln (`|z − r| < 0,05`) beenden das Zählen von Σ.
- **Begründung:**
  - Hyperbolie (§2.5): z^d − 1, Halley, z³ − 2z + 2 erfüllen sie. Für z⁸ + 15z⁴ − 16 ist in P4 zu prüfen, ob die vier freien kritischen Punkte zu Wurzeln konvergieren.
  - Pole sind harmlos (§2.2).
  - E3: 0 Fehler bei 10⁻³⁰ und 10⁻⁸⁰.
- **Falls nicht hyperbolisch:** Rebasing auf die Orbits der freien kritischen Punkte (Nullstellen von p'' außerhalb der Pole). Sie werden im Bignum per Newton bestimmt.
- **Alternative für konvergierte Pixel:** Rebasing auf die Wurzel (konstanter Orbit). Beispiel z³ − 1 mit r³ = 1, eigen:
  ```
  N(r + δ) − r = δ²·(3r + 2δ) / (3·(r + δ)²)
  ```
  Das vermeidet Fehlalarme des Detektors ohne Fangbereich.

**Tiefe:** bis MZ. Die Pixel brauchen ≈ log2(Zoom) Iterationen (E3: n̄ = 84 bei 10⁻³⁰, 219 bei 10⁻⁸⁰).

**Ehrlich:** Hyperbolische Julia-Mengen sind an jedem Punkt asymptotisch selbstähnlich. Tiefes Zoomen zeigt immer wieder konforme Kopien derselben „Becken-Kreuzungen“ ([Q16]: „looks the same no matter where or how much you zoom in“). Neues entsteht bei Newton über die Formel, nicht über die Tiefe (siehe P7 §3.8).

### 4.4 K5: Rationale Parameterebenen (Nova, Magnet I, Magnet II)

Diese Ebenen enthalten Kopien von M [Q19] und sind deshalb **wie Mandelbrot** tief interessant: Minibrots, eingebettete Julia-Mengen.

**Nova** `z' = g(z) + c`, `g(z) = (1 − R/3)z + (R/3)/z²` (R = Relaxation, f64).
- **Kritische Punkte** von g: `z³ = 2R/(3 − R)`, also `q_j = ∛(2R/(3−R))·ω^j`, unabhängig von c. Für R = 1 sind es die Einheitswurzeln, z₀ = 1 ist dann der kritische Punkt der Spezifikation.
- **Pol** 0 (doppelt). ∞ ist abstoßender Fixpunkt (Multiplikator `1/(1 − R/3)`).
- **Referenzen:** Orbit von z₀ = 1 bei C, dazu die Orbits von `q_0, q_1, q_2` (bei R = 1 ist der erste derselbe). Bis zu 4 Orbits, parallel rechenbar.
- **Delta:** Taylor-Rest-Form (§2.1) mit `g'(Z)` aus dem Bignum, plus `δc`.
- **Rebasing:** `|W_j + δ| < |δ|` für den nächsten `q_j`, `W_j = Z − q_j` gespeichert.
- **Ausgänge:**
  - CONVERGED bei `|z_{n+1} − z_n| < 10⁻⁹`, makroskopisch;
  - ESCAPED bei `|z| > 10⁶`.
- **BLA:** `A = g'(Z)`, `B = 1`, `f_zz = 2R/Z⁴`.
- **Periode und Kern** wie bei Mandelbrot mit Start am kritischen Punkt. Die Verallgemeinerung der Größenschätzung steht in P7 §3.8.

**Magnet I** `f(z) = g(z)²`, `g = N/D`, `N = z² + c − 1`, `D = 2z + c − 2`, z₀ = 0.

Sonderpunkte (eigen):

| Punkt | Art | Bild | Behandlung |
|---|---|---|---|
| `±√(1 − c)` | kritisch (Nullstellen von N, f = g² doppelt) | 0 = z₀ | `W = Z − q(C)` plus Zusatzterm aus §2.4, Punkt 2. Rebasing: g mit relativer Genauigkeit aus `(z − q)(z + q)/D`, dann `f = g²` und Rebasing auf den Hauptorbit bei m = 0 |
| `1 − c` | kritisch (`g' = 0`) | `(1 − c)²` | eigener Orbit ab `1 − C` |
| `1` | kritisch und Fixpunkt (`g(1) = 1`), superanziehend | 1 | Fangbereich bzw. konstanter Orbit; Ausgang CONVERGED |
| `(2 − c)/2` | Pol von g | ∞ (superanziehend) | Flucht |

- **Delta** (Kreuzmultiplikation mit Taylor-Koeffizienten aus dem Bignum):
  ```
  Δg·D·D_r = δ·W(Z) + δ²·D_r + δc·(D_r − N_r)          (exakt, ohne weitere Terme)
  W(Z) = N'D − ND' = 2(Z − 1)(Z − (1 − C)),   D_r − N_r = −(Z − 1)²
  Δf = Δg·(2G + Δg)
  ```
  Die Faktorformen von `W` und `D_r − N_r` verschwinden genau an den Sonderpunkten und werden deshalb als Produkte relativ gespeicherter Abstände gerechnet.
- **Kosten:** etwa ein Kehrwert und 8 Produkte je Iteration ≈ 4 Mandelbrot-Iterationen.

**Magnet II:** gleiches Schema mit `g = N₃/D₃` (kubisch/quadratisch).
- Kritische Punkte: 3 Nullstellen von N₃ (Wert 0), die Nullstellen von `N₃'D₃ − N₃D₃'` (Grad 4, darunter 1).
- Pole: 2 Nullstellen von D₃.
- Alle Punkte bestimmt Newton im Bignum (§3). Bis zu 3 zusätzliche kritische Orbits.
- Aufwand L wegen der vielen Sonderpunkte. Risiko: Zuordnung der Sonderpunkte, wenn sie sich mit c kreuzen (Verzweigungsparameter). Dort fällt man auf den Detektor zurück.

### 4.5 K6: Zwei Zustandsregister (Phoenix, Manowar, Spider)

**Phoenix** `(z, w) ↦ (z² + c + P·w, z)`, Start `(0, 0)`; Julia: `(p, 0)`, c = k.
- **Identität (eigen):** Manowar `z_{n+1} = z_n² + z_{n−1} + c` mit z₀ = z₋₁ = 0 ist Phoenix mit P = 1. Eine Implementierung reicht.
- **Delta:** polynomial, exakt:
  ```
  δz' = (2Z + δz)·δz + δc + P·δw,   δw' = δz
  ```
- **Keine kritischen Punkte:** Die Jacobi-Matrix `[[2z, P], [1, 0]]` hat die Determinante −P ≠ 0. Die Abbildung ist ein Diffeomorphismus von ℂ² (komplexe Hénon-Abbildung).
  - Es gibt keinen Ort, an dem die Pixelinformation in einem Schritt kollabiert. Liegt z nahe 0, trägt das zweite Register die Information weiter.
  - Genauigkeit geht nur an dynamisch gelegenen Faltungen verloren (Tangenten zwischen stabiler und instabiler Richtung). Für sie gibt es kein festes Rebasing-Ziel.
- **Rebasing auf (0, 0) taugt nicht:** Es würde `δ = (z, z_{prev})` setzen, und `z_{prev}` ist makroskopisch. Das wäre ein Genauigkeitsverlust, kein Gewinn (eigen).
- **Verfahren:** Perturbation mit einer Referenz, Detektor mit Tangentenvektor `T = (T_z, T_w)`, Nachreferenzen (§2.6). Am Referenzende direkt (geschützt durch Σ).
- **Gemessen** (E4): Phoenix (P = −0,5) bei 10⁻²⁰/10⁻⁴⁰ und Manowar bei 10⁻²⁰ ohne jedes Rebasing:
  - Abweichungen nur innerhalb des Fehlerradius (Σ ≤ 1,2·10⁻¹⁰ Pixel);
  - 0 markierte entkommene Pixel, keine Nachreferenz nötig.
- **BLA:** 2×2-Matrix über ℂ (optional).

**Spider** `(z, k) ↦ (z² + k, k/2 + z² + k)`, Start `(0, p)`; nur Parameterebene.
- **Jacobi-Matrix** `[[2z, 1], [2z, 3/2]]`, Determinante = z. Die Gerade z = 0 ist kritisch: Dort hat die Abbildung Rang 1.
- Ein Rebasing-Ziel müsste ein Orbit durch `(0, K)` mit passendem K sein. Den gibt es nur als eigene Referenz je Ereignis. Genau das liefern Nachreferenzen an markierten Pixeln.
- **Gemessen** (E4, 10⁻²⁰ und 10⁻⁴⁰, n̄ = 593 bzw. 1.003): 0 Abweichungen. Markiert waren nur Innenpixel (Fehlalarm im Becken, §2.3).
- **Risiko mittel–hoch:** Es gibt keine theoretische Garantie. Der Detektor ist die Sicherung.

### 4.6 K7: Transzendente Formeln

**Sinus** `z' = c·sin z`, z₀ = π/2 (Flucht `|Im z| > 50`). Herleitung eigen, Differenzidentität Standard.
- **Kritische Punkte** `q_k = π/2 + kπ`, Werte `(−1)^k·c`. Wegen `sin(−z) = −sin z` reicht **ein** kritischer Orbit (der Referenzorbit selbst, er startet bei q₀) mit Vorzeichenbit (§2.4, Punkt 3).
- **Hilfswerte je Schritt** aus dem Bignum: `sin Z`, `cos Z`, `W = Z − q_{k(Z)}`, k.
- **Delta:**
  ```
  Δsin = cos Z·sin δ − 2 sin Z·sin²(δ/2)
  δ' = C·Δsin + δc·(sin Z + Δsin)
  ```
- **Rebasing:** `|W + δ| < |δ|` (bzw. direkt `|z − q| < |z|`) → Sonderschritt `δ' = δc − 2c·sin²(w/2)`, `σ' = (−1)^k`, m = 1.
- **BLA:** `A = C·cos Z`, `B = sin Z`.
- **Gemessen** (E5, Auto-Zoom-Ort bei 1,352 − 0,597i, 10⁻²⁰ und 10⁻⁴⁰, n̄ = 886 bzw. 1.991):
  - 0 echte Fehler mit und ohne Rebasing;
  - Σ ≤ 2,2·10⁻¹² (mit) bzw. 2,3·10⁻¹¹ Pixel (ohne);
  - 6–7 % der Pixel sind transient-chaotisch: Ihr n springt schon bei Verschiebung um 10⁻¹¹ Pixel, auch in der Grundwahrheit.

**cosh** `z' = cosh z + c`, z₀ = 0 (Flucht `|Re z| > 50`).
- Kritische Punkte `iπk`, Werte `c + (−1)^k`. cosh ist gerade, aber `cosh(z + iπ) = −cosh z` verschiebt den Wert. Deshalb **zwei** kritische Orbits: der Referenzorbit (k gerade, Start 0) und der Orbit ab `iπ` (Wert `c − 1`).
- **Delta:**
  ```
  Δcosh = sinh Z·sinh δ + 2 cosh Z·sinh²(δ/2)
  ```
- Hilfswerte `sinh Z`, `cosh Z`, `W = Z − iπk`.

**Exponential** `z' = c·e^z`, z₀ = 0 (Flucht `Re z > 50`).
- **Kein kritischer Punkt.** Singulärer Wert ist der **asymptotische Wert 0**, und der Startwert ist genau dieser Wert (Orbit von 0 = Referenz).
- **Delta:**
  ```
  δ' = C·e^Z·expm1(δ) + δc·e^z        (e^Z = Z_{m+1}/C, relativ genau)
  ```
- **Rebasing:** `|z| < |δ|` auf den Orbit von 0 (wie Zhuoran).
- **Zusatzregel (eigen):** Liegt das Pixel weit links der Referenz (`Re δ ≲ −ln 2`), dann gilt `|z'| < |δ'|`. `z' = Z' + δ'` würde sich auslöschen (Verlust `e^{Re δ}`). Deshalb rechnet man den Vollwert multiplikativ:
  ```
  z' = c·e^Z·e^δ        (relativ genau)
  ```
  und rebased sofort mit `δ = z'` auf den Orbit von 0.
- **BLA:** `A = Z_{m+1}`, `B = e^Z`, Radius absolut ≈ 2ε.

**Glynn** `z' = z^e + c` (Julia-Ebene, c fest, e reell).
- **Delta:**
  ```
  Δ = Z^e·expm1(e·log1p(δ/Z)) + Zweigterm
  ```
- **Sonderpunkt 0:** Verzweigungspunkt; für e > 1 ist `f'(0) = 0`, also „kritisch“. Rebasing auf den Orbit von 0 (0 → c → …) bei `|z| < |δ|`. Der erste Schritt danach ist exakt `δ' = δ^e`.
- **Zweigschnitt** (negative reelle Achse, Hauptwert): Liegen Pixel und Referenz auf verschiedenen Seiten, ist Δ makroskopisch (`e^{±iπe}`-Sprung). Das ist ein Zweigwechsel-Ereignis (§2.6) → Nachreferenz.
- **Referenz:**
  - e = 1,5 als `z·√z`, 3 Wurzeln ≈ 8 M(n);
  - allgemeines e über `exp(e·Log z)` ≈ 100 M(n).
- Hilfswerte `Z^e`, `Z^{e−1}` (relativ).

**Collatz** `f(z) = (2 + 7z − (2 + 5z)·cos(πz))/4` (Julia-Ebene; Flucht `|Im z| > 20` oder `|z| > 10⁴`).
- **Delta:**
  ```
  Δf = [7δ − 5δ·cos(πz) − (2 + 5Z)·Δcos] / 4
  Δcos = −sin(πZ)·sin(πδ) − 2 cos(πZ)·sin²(πδ/2)
  ```
  Hilfswerte `sin(πZ)`, `cos(πZ)`, `f'(Z)` aus dem Bignum.
- **Kritische Punkte:** Nullstellen von f', unendlich viele, ohne geschlossene Form, nahe der reellen Achse dicht gestreut. Ihre Orbits sind verschieden.
- **Verfahren:** Detektor + Nachreferenzen. Optional ein Zwischenspeicher kritischer Orbits: Bei Bedarf wird der nächste kritische Punkt im Bignum per Newton bestimmt und sein Orbit gerechnet.
- **Dynamik:**
  - Auf den ganzen Zahlen gilt `f'(n) = 1/2` (gerade) bzw. 3 (ungerade).
  - Der Zyklus 1 → 4 → 2 → 1 hat den Multiplikator 3/4, ist also anziehend (eigen; konsistent mit [Q17]: ganze Zahlen liegen im Fatou-Bereich).
  - Die reelle Achse dazwischen ist chaotisch.
- **Ehrlich:** Entlang der reellen Achse zeigt Collatz in jeder Tiefe neue, unruhige Bandstrukturen. Transient-chaotische Pixel wie beim Sinus sind zu erwarten.

### 4.7 K8: Stückweise Abbildungen

**Barnsley I/II**, `z' = (z ∓ 1)·c` je nach Vorzeichen von `Re z` bzw. `Im(z·c)`.
- **Affin je Zweig** mit konstantem `|f'| = |c|`. Ohne Zweigwechsel ist die Perturbation exakt und verlustfrei:
  ```
  δ' = δ·c + (Z ∓ 1)·δc
  ```
- **Zweigwechsel:** Wählt das Pixel den anderen Zweig, springt δ um `±2c` (makroskopisch).
  - Ist dann σ < 2^G·ε, ist das Pixel markiert. Die Erkennung ist exakt: Vorzeichen aus `Re Z + Re δ`, mit `Re Z` relativ aus dem Bignum.
  - Die Zahl der Zweigregionen im Bild ist klein. Grenzlinien kreuzen das Bild nur in Schritten mit `|Re Z_n| < max|δ_n|`; die Summe dieser Wahrscheinlichkeiten ist ≈ O(1) (eigen).
- **Abhilfe:**
  - eine Nachreferenz je Region;
  - oder Hochpräzision pro Pixel nur für die ersten Schritte. Das ist hier besonders billig: 1 komplexes Produkt je Schritt, danach f64, weil σ nie schrumpft.
- **BLA** exakt linear innerhalb eines Zweigs (Radius = Abstand zur Zweiggrenze).

**Barnsley III**, `z' = z² − 1 + c·min(Re z, 0)`, stetig.
- **Delta** mit `diffmin(A, a) = min(A + a, 0) − min(A, 0) = (a − diffabs(A, a))/2`:
  ```
  δ' = (2Z + δ)·δ + C·diffmin(X, δx) + δc·min(x, 0)
  ```
- Sonderpunkt 0 (kritisch für den Zweig x > 0, Faltung bei x = 0) → Orbit von 0 als Rebasing-Ziel. Die Parameterebene startet bei z₀ = c (nicht kritisch), also gibt es 2 Orbits.
- Wie Betragsformeln, Aufwand gering.

**Sierpiński** (`pixel_is_z0`): exakter Bitalgorithmus (eigen).
- Für `(x, y) ∈ [0, 1)²` mit Binärziffern `x = 0.x₁x₂…`, `y = 0.y₁y₂…` gilt:
  - Die Abbildung der Spezifikation streicht je Schritt die führende Ziffer.
  - Ist `y₁ = 1` und `x₁ = 1`, landet x bei ≥ 1 und wächst danach monoton.
  - Ein Punkt bleibt also genau dann, wenn `x AND y = 0` (bitweise), und entkommt kurz nach der ersten Stelle k mit `x_k = y_k = 1`.
- **Algorithmus:**
  1. Pixelkoordinaten als Festkomma (Mitte im Bignum + Versatz);
  2. bitweises UND;
  3. erste gesetzte Stelle k (O(Limbs));
  4. ab Schritt k − 1 das 64-Bit-Fenster der Ziffern nach f64 und die restlichen ≈ 3–8 Schritte exakt wie die Spezifikation (Verdoppeln und Subtrahieren von 1 sind in f64 exakt).
- Punkte außerhalb des Einheitsquadrats laufen die ersten Schritte direkt.
- Kosten O(Limbs) je Pixel, keine Referenz, Tiefe bis MZ, **bitgleich** zur Spezifikation.
- **Ehrlich:** Das Bild ist exakt selbstähnlich. Jede Verdopplung zeigt dasselbe Muster mit um 1 verschobenen Iterationszahlen.

### 4.8 K9: Lyapunov

Die logistische Abbildung ist quadratisch (eigen, Standardkonjugation).

**Schreibweise:**
- Folge S der Länge L (z. B. „AB“), Raten `r_k = A` oder `B` je nach `S[k mod L]`.
- Pixel `(A, B) = (Re p, Im p)`. Die zwei reellen Parameter stecken in einem komplexen Pixel. Gerechnet wird reell.
- In `u = x − ½` wird die Abbildung zu
  ```
  u' = r·(¼ − u²) − ½        (kritischer Punkt u = 0, x₀ = ½ ⇒ u₀ = 0)
  δu' = −R_k·(2U + δu)·δu + δr_k·(¼ − u²)       (δr_k = δA oder δB)
  ```
  `¼ − u² = x(1 − x)` ist ein beschränkter Vollwert. Er kommt als Produkt `(½ + u)(½ − u)` mit relativ gespeicherten `½ ± U`.

**Referenzen:** Die Abbildung hängt von der Phase `k mod L` ab. Wie bei Hybriden braucht man **einen kritischen Orbit je Phase**: `U^(j)` startet mit u = 0 in Phase j [Q2], [Q3]. Die Hauptreferenz ist der Orbit von Phase 0 (x₀ = ½). Rebasing bei `|u| < |δu|` auf `U^(k mod L)`, m = 0. Das sind L Orbits zu je N + 50 Werten.

**Exponent:**
```
λ = (1/N)·Σ_{k} ln|r_k·(1 − 2x_k)| = (1/N)·Σ ln|2·r_k·u_k|
```
- Die Summe läuft über die Vollwerte `u_k = U_k + δu_k`. Ihre relative Genauigkeit sichert das Rebasing.
- **Boden:** Die Spezifikation nimmt `max(|…|, 10⁻³⁰)`. In der Tiefe schneidet das die superstabilen Kurven (λ → −∞) ab und macht sie unsichtbar.
- **Vorschlag:** Boden = eigene Pixelauflösung `2|r|·σ_k`, mit σ aus dem Detektor. Das ist eine natürliche Kantenglättung (Änderung der Spezifikation, §12).

**BLA (optional, eigen):** Über einen Sprung braucht man außer `δu_{m+l} = A·δu + B·δr` auch `Σ ln|u_k|`. Mit
```
ln|U_k + δu_k| = ln|U_k| + Re(δu_k/U_k) + O(|δu/U|²)
```
ist das ein lineares Funktional `Σ ln|U_k| + α·δu + β·δr`. `α`, `β` lassen sich wie A, B verschmelzen. Bedingung: `|δu_k/U_k| < √ε`.

**Was die Tiefe zeigt (ehrlich):**
- **Stabile Bereiche** (λ < 0): λ ist glatt. Es gibt nur superstabile Kurven und Bifurkationskurven, die in der Tiefe zu geraden Linien werden.
- **Chaotische Bereiche** (λ > 0):
  - In der einparametrigen logistischen Familie sind periodische Fenster dicht [Q13]. Chaotische Parameter haben positives Maß [Q14].
  - Ein Fenster der Periode q hat die Größe ≈ e^(−λq). Sichtbar wird es nur, wenn der Orbit in N Iterationen zum Zyklus konvergiert, also etwa q ≲ N/20.
  - **Strukturen gibt es deshalb bis etwa 10^(−λN/50)**. Bei N = 1.000 und λ ≈ 0,5 sind das 10⁻¹⁰…10⁻²⁰. Mit mehr Iterationen wird es linear im Exponenten tiefer.
- **Darunter:** Benachbarte Pixel sind nach ln(1/s)/λ Schritten unabhängig. Ihr λ-Schätzwert schwankt mit ≈ σ_λ/√N. Das Bild ist **statistisches Rauschen**, keine Struktur, und kein Verfahren ändert das.

### 4.9 Formeln mit Gedächtnis im Julia-Modus und Barnsley-Startwert

- **Phoenix/Manowar Julia:** Startzustand `(p, 0)`, also `δ₀ = (δp, 0)`. Sonst wie §4.5.
- **Barnsley:** In der Parameterebene ist `z₀ = c` (Pixel). `δz₀ = δc` ist kein Problem.

## 5. Julia-Modus für alle Julia-fähigen Formeln

**Schema für alle 27 Julia-fähigen Formeln** (eigen; folgt [Q2] „ein Orbit je kritischem Punkt“):

1. **Parameter** c = k fest, also `δc = 0` und in jeder BLA `B = 0`.
2. **Startreferenz:** Orbit der Bildmitte `Z₀ = Mitte` (Bignum), Pixel `δ₀ = Pixelversatz`.
3. **Rebasing-Ziele:** Orbits der singulären Werte bei c = k. Je Formel:

   | Formel | Ziele |
   |---|---|
   | K1, K2 | Orbit von 0 |
   | Nova | 3 Orbits |
   | Magnet I | Orbit von 0 (über ±√(1 − k)), Orbit von 1 − k, Fixpunkt 1 |
   | Lambda | über die Konjugation (§4.2) |
   | Sinus | Orbit von π/2 + Vorzeichenbit |
   | cosh | 2 Orbits |
   | Exponential | Orbit von 0 |
   | Barnsley III | Orbit von 0 |
   | Phoenix, Manowar, Barnsley I/II | keine; Detektor + Nachreferenzen |

4. **Ende der Startreferenz** (Mitte entkommt oder konvergiert): Rebasing auf ein Ziel mit `δ = Vollwert − q`, sonst direkt.
5. **Wiederverwendung:**
   - Die Ziel-Orbits hängen nur von (Formel, k, Parametern, Präzision) ab. Sie werden über alle Ansichten mit demselben k zwischengespeichert.
   - Die Mitten-Referenz wird wie in der Parameterebene wiederverwendet (`check_reuse` ohne die Bedingung „kein Julia-Modus“).
6. **GPU:**
   - Der Orbitpuffer enthält die Orbits hintereinander. Der Pixelzustand bekommt einen Spur-Index, das Rebasing setzt (Spur, m) statt nur m.
   - Die BLA-Tabellen liegen je Spur hintereinander.
   - Das ist die kleinste GPU-Änderung im ganzen Plan.
7. **Präzision:** Der kritische Orbit braucht dieselben Bits wie die Ansicht. Gerebaste Pixel tragen δ auf der Skala ihres Abstands zum kritischen Punkt.

**Gemessen** (E2): 0 Abweichungen bzw. 1 innerhalb des Fehlerradius bis 10⁻⁶⁰, bei drei Arten von c:
- tiefer hyperbolischer Kern, Periode 702;
- Misiurewicz c = i mit Mitte an einem vorkritischen Punkt;
- Basilika mit Inneren.

**Genauigkeit von c:** `Location::julia` ist heute f64.
- Für die Rechnung genügt das: Gezoomt wird in die Julia-Menge genau dieses f64-c.
- Für den Inhalt nicht: Wer bei einem tiefen Parameterort (10⁻⁵⁰) Alt+Klick macht, will J_c zu **diesem** c. J_c nahe 0 ähnelt M nahe c (vgl. P7 §3.8: Julia-Ansicht bei z = 0 und Zoom ≈ 1/√|s|).
- Ein f64-c verwirft alle Ziffern unter 10⁻¹⁶. **Vorschlag:** c in Hochpräzision speichern (Vertragsänderung, §12).

## 6. Zahlentypen auf GPU und CPU

**CPU:**
- f64, solange der Pixelabstand ≥ 2⁻⁴⁴⁰ ist; darunter der gemischte Pfad floatexp/f64 (K5). Beides gilt für alle Klassen unverändert.
- **Neu:** Das `Real`-Trait braucht `sin`, `cos`, `sinh`, `cosh`, `exp`, `ln`, `expm1`, `log1p`, `atan2` und die relativen Funktionen `sinc`, `expm1c` (`expm1(x)/x`), `log1pc`.
  - Für f64 kommen sie aus `std`. `expm1`/`ln_1p` gibt es dort; `sinc` mit Reihe für |x| < 2⁻⁸.
  - Für floatexp: Argumente im f64-Bereich über f64, winzige Argumente über die führenden Reihenglieder (`sin x = x(1 − x²/6)` usw. genügt bei |x| < 2⁻³⁰).

**GPU:**
- Die Leiter aus ADR 002/004 gilt weiter: f32 → f32r → dfexp(+BLA).
- **Neue IR-Knoten** (in `fz-gpu/src/ir.rs`):

  | Knoten | Grad im umskalierten Modus |
  |---|---|
  | `Div(a, b)` | `deg a − deg b` |
  | `Recip` | `−deg` |
  | relative Funktionen `Sinc(a)`, `Expm1c(a)`, `Log1pc(a)`, `CosHalfSq(a)` = `(sin(a/2)/(a/2))²` | Ausgabe Grad 0; das Argument wird unskaliert gebraucht (`w·2^ep`, beim Unterlauf ist der Grenzwert 1 exakt) |
  | `Select(cond, a, b)` | – |
  | zweites Zustandsregister | – |
  | Vorzeichenbit | – |
  | Hilfswert-Blätter `Aux(i)` | Grad 0, wie `RefX`/`RefY` |

  Damit wird z. B. `sin δ = δ·sinc(δ)` zu Grad 1 und `sin²(δ/2)` zu Grad 2 mit Skalenfaktor `SC1`.
- **Eigene Funktionen statt WGSL-Builtins.** WGSL garantiert für `sin`/`cos` in f32 nur einen **absoluten Fehler von 2⁻¹¹ auf [−π, π]**; Division 2,5 ULP ([Q15]). Das reicht für den direkten Standardweg, nicht für Tiefzoom. Nötig sind:
  - Reduktion nach Cody–Waite mit DF-Konstanten für π/2 und ln 2;
  - Minimax-Polynome (f32: Grad ≈ 7–9, DF: Grad ≈ 13–17);
  - Neue Datei `wgsl/trans.wgsl` mit `sin`, `cos`, `exp`, `log`, `expm1`, `log1p` und ihren relativen Varianten, je für f32 und DF;
  - Selbsttest beim Start gegen die CPU wie für `two_sum`.
- **Genauigkeitsstufe:** Wie ADR 004 zeigt, erfüllt nur eine double-float-Mantisse die Abnahme in der Tiefe. Für die neuen Klassen gilt daher: **dfexp** als Standard, f32r höchstens als „Schnell“-Modus. Direkte Abschnitte (PtD) laufen auf der GPU in DF (48 Bit), nicht in f32: Das Kriterium `σ/(ε|z|) ≥ 2^G` hätte mit ε = 2⁻²⁴ nur ≈ 4 Bit Reserve.
- **Pixelzustand** wächst um (Spur-Index, Vorzeichen, Modus, Σ, T, zweites Register). Statt 40 Byte (ADR 004) sind es ≈ 64–80 Byte, bei 4K ≈ 0,6 GB. Für 4K kacheln oder den Zustand je Klasse kompakt halten.

**Zahlentyp je Klasse:**

| Klasse | CPU | GPU |
|---|---|---|
| K1–K3 | wie V1 | wie V1 (Julia: Spur-Index) |
| K4 Newton | f64 → floatexp gemischt; direkt in f64 | dfexp mit `Div`; direkt in DF |
| K5 | wie K4 | dfexp mit `Div`, Spuren, BLA |
| K6 | wie K1 mit 2 Registern | dfexp, 2 Register |
| K7 | wie K1 mit `RealFn` | dfexp mit `trans.wgsl` (größter GPU-Aufwand) |
| K8 | f64/floatexp; Sierpiński Festkomma | dfexp; Sierpiński: Bit-Kernel mit u32-Limbs (einfach) |
| K9 | reell f64/floatexp | reell dfexp + eigenes `log` |

## 7. Universeller Rückfall: Hochpräzision pro Pixel

**Kosten je Pixel-Iteration:** k·M(n) mit k = 3 (quadratisch), ≈ 12 (rational mit Division), 30–80 (transzendent, optimiert). M(n) wie in §3.

**Schätzung:**
- 240p = 426×240 = 102.240 Pixel, 480p = 854×480 = 409.920 Pixel.
- Im Mittel 1.000 Iterationen pro Pixel.
- Ryzen 7 5700G (8 Kerne/16 Threads, effektiv ≈ 9×).
- Zum Vergleich: Perturbation f64 auf der CPU ≈ 0,02–0,05 µs je Iteration und Thread, auf der GPU 10–100× schneller.

| Tiefe | Klasse | 240p | 480p | Perturbation CPU (480p) |
|---|---|---:|---:|---:|
| 10³⁰ | quadratisch | 0,7 s | 3 s | ≈ 1–2 s |
| 10¹⁰⁰ | quadratisch | 1,7 s | 7 s | ≈ 1–2 s |
| 10¹⁰⁰ | rational | 7 s | 27 s | ≈ 2–4 s |
| 10¹⁰⁰ | transzendent | 30 s | 2 min | ≈ 5–10 s |
| 10¹⁰⁰⁰ | quadratisch | 27 s | 2 min | ≈ 1–2 s (+ Referenz) |
| 10¹⁰⁰⁰ | rational | 2 min | 7 min | ≈ 2–4 s |
| 10¹⁰⁰⁰ | transzendent | 6–15 min | 25–60 min | ≈ 5–10 s |

**Hybrid pro Pixel (eigen):**
- Nur die ersten `n* ≈ log2(Zoom)/log2(Expansion)` Schritte in Hochpräzision, bis σ makroskopisch ist, danach f64 direkt (wenn §2.5 gilt).
- Das senkt die Kosten um den Faktor `N/n*`. Bei 10¹⁰⁰ mit Expansion 2 ist n* ≈ 330.

**Wo der Rückfall gebraucht wird:**
1. markierte Pixel, die nach dem Budget an Nachreferenzen übrig bleiben (K6, K7 Collatz/Glynn, K8);
2. Barnsley I/II als billige Alternative zu Nachreferenzen;
3. die Grundwahrheit der Validierung.

**Wo er die einzige Möglichkeit ist:** Für keine der 41 Formeln. Unbedingt nötig wäre er nur bei einer Formel, deren Delta-Form sich nicht auslöschungsfrei schreiben lässt. Die Delta-Algebra (§2.1) deckt alle hier vorkommenden Operationen ab.

**GPU-Festkomma mit mehreren Limbs** (u32, 16-Bit-Teilprodukte, eigen):
- Bis etwa 1 kBit (≈ 10³⁰⁰) passen die Zahlen in Register. Ein 13-Limb-Produkt kostet ≈ 1.000 Integer-Operationen; das ergibt grob 10⁸–10⁹ Mandelbrot-Iterationen pro Sekunde auf der RTX 3060.
- Darüber wird es speichergebunden.
- **Empfehlung:** nicht vorrangig. Höchstens als schnelle Grundwahrheit für die Validierung oder für Restpixel bis 10³⁰⁰.

## 8. Grenzen der Tiefe und MAX_ZOOM_LOG2

**Exponentenbereiche** (keine Grenze unterhalb von ≈ 10^(10⁷)):

| Typ | Exponent | Grenze |
|---|---|---|
| `Fexp`, `CFexp` (Vertrag) | i32 (`to_parts` klemmt auf ±2³⁰) | Zoom-Exponent bis ≈ 10⁹ Bit |
| floatexp (`fz-num`) | i64 | praktisch unbegrenzt |
| GPU f32r/dfexp | i32 je Pixel; Null-Marke `ZE = −2²⁸` | Exponenten müssen über −2²⁷ bleiben, Zoom bis ≈ 2^(1,3·10⁸) |
| `Location::frac_bits` | u32 | unkritisch |
| Dezimal-Einlesen | `parse_decimal_fixed` lehnt Exponenten > 20.000 ab | **Grenze bei 10²⁰⁰⁰⁰** für Orte aus Dateien und Eingaben; anheben |

**Speicher:** 24 Byte je Orbitwert. 10⁷ Werte = 240 MB, dazu BLA ≈ ¼ bis 1× davon. Auf CPU und GPU (12 GB) tragbar.

**Rechenzeit des Referenzorbits** ist die eigentliche Grenze:
- Entlang typischer Minibrot-Ketten wachsen die Perioden etwa wie `(log2 Zoom)^1,7`. K5: p = 5.060 bei 10⁴⁰, 1,3 Mio. bei 10¹¹³⁵.
- Grobe Hochrechnung:

  | Tiefe | Periode | Referenz (3 Threads, K1-Modell) |
  |---|---:|---:|
  | 10¹⁰⁰⁰⁰ | ≈ 5·10⁷ | ≈ 20 min |
  | 10³⁰⁰⁰⁰ | ≈ 3·10⁸ | ≈ 1 Tag (ohne FFT-Produkt; K1 ist bei 100 kBit 2× langsamer als GMP) |

- Orte abseits tiefer Minibrots (Spiralen, Filamente) brauchen viel weniger Iterationen und sind tiefer billig.

**Empfehlung** (Entscheidung §12):
1. `MAX_ZOOM_LOG2` als **weiche Grenze** auf 2²⁰ (≈ 10³¹⁵⁶⁵²) anheben. Ab etwa 10⁵⁰⁰⁰ vor der Referenz eine Zeitschätzung zeigen (`estimate_seconds` gibt es schon) und bestätigen lassen.
2. Dezimal-Exponentengrenze auf 400.000.
3. Für > 100 kBit ein FFT- bzw. NTT-Produkt in `fz-num` als späteres Paket.

**Grenzen je Formel** (Zusammenfassung):
- Rein rechnerisch tragen alle Klassen bis MZ.
- Praktisch: K7-Referenzen sind 10–60× teurer. K6/K8/Collatz hängen an der Zahl der Nachreferenzen. Lyapunov zeigt unterhalb von ≈ 10^(−λN/50) nur Rauschen bzw. glatte Verläufe.

## 9. Validierungsplan

**Werkzeug:** WP8 (§11), ausgehend vom P2-Experimentcode:
- Grundwahrheit pro Pixel in Festkomma (`fz-num`, nach WP1 auch transzendent) mit log2(1/s) + 128 Bit;
- Gegenprobe mit +128 Bit für abweichende Pixel.

**Orte je Formel und Modus:**
1. **Auto-Zoom** (wie E4/E5): Auf jeder Stufe auf das tiefste entkommene Pixel zentrieren, ×100 je Stufe, bis 10⁻¹⁰, 10⁻³⁰, 10⁻¹⁰⁰, 10⁻³⁰⁰. Für billige Formeln zusätzlich 10⁻¹⁰⁰⁰.

   **Achtung:** Halbierung auf der Fluchtgrenze bei derselben `max_iter` erzeugt **entartete** Orte. Alle Pixel entkommen dann bei ≈ max_iter (E2/E4). Solche Orte werden verworfen (Kriterium: Spannweite von n < 5 % oder mittleres n > 0,95·max_iter).
2. **Harte Fälle:**
   - Julia mit c in tiefen Minibrots und an Misiurewicz-Punkten, Mitte an vorkritischen Punkten;
   - Newton-Polstellen-Urbilder;
   - Nova/Magnet nahe Minibrots (Periode ≥ 1.000);
   - Sinus nahe kritischer Punkte;
   - Barnsley nahe Zweiggrenzen;
   - Lyapunov an superstabilen Kurven und in Fenstern.
3. **Gegenprobe GPU ↔ CPU** wie [formeln.md](../spec/formeln.md) §5, für jede neue Klasse und jeden Zahlentyp.

**Bildgröße:** 64×36 (Grundwahrheit < 2 min). Lange Läufe als `#[ignore]`.

**Metriken je Lauf:**

| Metrik | Bedeutung | Abnahme |
|---|---|---|
| exakt gleich (n, Art, Wurzel) | | informativ |
| \|Δn\| ≤ 1 und gleiche Art | wie V1 | informativ |
| präzisionschaotisch | Grundwahrheit ändert sich mit +128 Bit | getrennt gezählt |
| im Fehlerradius unbestimmt | Grundwahrheit ändert sich auf einem Kreis mit Radius 10·max(Σ, 10⁻¹³) Pixel (8 Punkte) oder reproduziert das Testergebnis | getrennt gezählt |
| **echte Fehler** | weder markiert noch erklärt | **0** |
| markiert (entkommene bzw. konvergierte Pixel) | Detektor | < 1 % nach Nachreferenzen |
| Fehlalarme | markiert, aber richtig | informativ (Fangbereiche wirken?) |
| max Σ, Verteilung | Fehlerradius | < 10⁻³ Pixel bei unmarkierten Pixeln |
| Konvergente Formeln: Wurzelindex | | gleich in allen nicht markierten Pixeln |
| Lyapunov: λ | \|Δλ\| verglichen mit der Streuung von λ auf dem Fehlerkreis | innerhalb der Streuung |
| Zeit, Speicher, Zahl der Referenzen | Budget | dokumentiert |

**Bericht:** `docs/messungen/p4-tiefzoom.md` mit einer Tabelle je Formel × Tiefe × Modus × Zahlentyp.

**Einheitstests je Delta-Formel:** wie P3 §7.3. Die Delta-Formel wird gegen die Differenz zweier direkter Auswertungen in Hochpräzision geprüft, an 64 Zufallspunkten und für `|δ|` von 10⁻³ bis 10⁻³⁰⁰; Fehler > 2⁻⁴⁰ relativ ist ein Fehler. Dazu Sonderpunkte: `Z` exakt am kritischen Punkt, am Pol, am Zweigschnitt.

## 10. Experimente

Crate `p2-experimente` (temporärer Arbeitsordner, nicht im Repo).
- **Grundwahrheit:** direkte Iteration in dashu-`IBig`-Festkomma mit `log2(1/s) + 128` Bit.
- **Prüflinge:** Perturbation in f64 mit Referenz aus demselben Festkomma.
- **Auswertung** wie §9:
  - „im Fehlerradius“ = Grundwahrheit auf einem Kreis mit Radius 10·Σ ändert sich bzw. reproduziert das Testergebnis;
  - „echt“ = sonst;
  - markiert = Σ > 10⁻³ Pixel.
- 4 Threads, jeder Lauf < 2 min.

### E1: Kosten der Elementarfunktionen

Siehe §3. Die naive Taylor-Fassung braucht für ein komplexes sin 116 (512 Bit) bis 558 (10 kBit) Festkomma-Produkte und eine Division. In dashu-Zeit ist das 39- bis 209-mal ein komplexes Quadrat.

### E2: Julia z² + c

- Mitte auf J (Rückwärtsiteration mit zufälligen Zweigen) bzw. an einem vorkritischen Punkt.
- Versatz 0,37/0,22 Pixel, damit die Referenz nicht exakt trifft.

| c | Ort | Tiefe | n̄ (innen) | PtD ohne krit. Rebasing | Rebasing auf krit. Orbit | nur f64 |
|---|---|---|---:|---|---|---|
| Kern p = 702: −0,74364417201296329 + 0,13182539739503271i | J-Punkt | 10⁻³⁰ | 130 | 7 abweichend (0,3 %), alle im Fehlerradius, Σ ≤ 2,1·10⁻⁹ | 0, Σ ≤ 4,3·10⁻¹³ | 100 % falsch, alle markiert |
| ebd. | | 10⁻⁶⁰ | 237 | 10 im Fehlerradius, 1 markiert (Σ ≈ 10¹¹²) | 1 im Fehlerradius, Σ ≤ 8,6·10⁻¹³ | 100 % |
| c = i (Misiurewicz) | 60. Urbild von 0 | 10⁻³⁰ / 10⁻⁶⁰ | 126 / 286 | 0, Σ ≤ 2,7·10⁻⁹ | 0, Σ ≤ 6,8·10⁻¹³ | 100 % |
| c = −1 (Basilika) | J-Punkt | 10⁻³⁰ / 10⁻⁶⁰ | 241 (118) / 857 (583) | 0, Σ ≤ 5,3·10⁻⁹ | 0, Σ ≤ 7,8·10⁻¹³ | 100 % |

**Ergebnis:**
- Rebasing auf den kritischen Orbit ist 3–4 Größenordnungen genauer als PtD.
- Ein einzelner Durchgang am kritischen Punkt (c = i) kostet in f64 praktisch nichts. Sichtbare Verluste brauchen **wiederholte** Annäherungen (§2.5).
- **Entarteter Ort:** Mitte auf dem Rand der kleinen Kopie um 0, per Halbierung mit derselben `max_iter`. Alle Pixel entkommen bei ≈ max_iter, die Referenz endet, solange die Pixel bei ihr liegen. Beide Verfahren weichen ab, aber alle Pixel sind markiert. Das ist der Fall „Referenz zu früh zu Ende“; der Detektor erkennt ihn.

### E3: Newton

Mitte = 2·log2(1/s)-tes Urbild eines Pols (in J) + Versatz.

| Formel | Tiefe | n̄ | Wurzeln (Anzahl Pixel) | PtD | nur f64 |
|---|---|---:|---|---|---|
| z³ − 1 | 10⁻³⁰ | 84 | 1015 / 363 / 926 | 0 abweichend, Σ ≤ 1,4·10⁻⁹ | 100 % |
| z³ − 1 | 10⁻⁸⁰ | 219 | 795 / 514 / 995 | 0, Σ ≤ 2,0·10⁻⁹ | 100 % |
| z³ − 2z + 2 | 10⁻³⁰ | 97 | 686 / 348 / 1234, 36 innen | 0, Σ ≤ 5,3·10⁻¹⁰ | 100 % |
| z³ − 2z + 2 | 10⁻⁸⁰ | 237 | 185 / 748 / 1339, 32 innen | 0, Σ ≤ 5,7·10⁻⁹ | 100 % |

- Ohne Fangbereiche markiert der Detektor 98–100 % der Pixel. Alles Fehlalarme: konvergierende Pixel, σ → 0.
- Mit Fangbereichen `|z − r| < 0,05` markiert er keine.
- Innenpixel des 2-Zyklus liefern `T = 0` → NaN. Im Produkt muss das als „markiert“ zählen (§2.3).

### E4: Phoenix, Manowar, Spider

- Parameterebene, Auto-Zoom (×100 je Stufe auf das tiefste entkommene Pixel).
- Perturbation mit **einer** Referenz, kein Rebasing, am Referenzende direkt.

| Formel | Mitte | Tiefe | n̄ (innen) | Ergebnis |
|---|---|---|---:|---|
| Phoenix P = −0,5 | −0,422945196084 − 0,480457092563i | 10⁻²⁰ | 1.758 | 12 im Fehlerradius (Σ ≤ 1,1·10⁻¹¹), 0 markiert |
| ebd. | | 10⁻⁴⁰ | 3.953 | 26 im Fehlerradius (Σ ≤ 1,7·10⁻¹¹), 0 markiert |
| Manowar (P = 1) | −0,775666150486 − 0,000000003099i | 10⁻²⁰ | 18.228 (464) | 25 im Fehlerradius (Σ ≤ 1,2·10⁻¹⁰), 0 markiert |
| Spider | −0,197254141120 − 0,119156998410i | 10⁻²⁰ / 10⁻⁴⁰ | 593 (760) / 1.003 (719) | 0 abweichend; markiert nur Innenpixel (Fehlalarm) |

Ein Manowar-Ort bei 10⁻⁴⁰ war entartet (alle Pixel bei max_iter) und ist nicht gewertet.

### E5: Sinus-Parameterebene

Auto-Zoom-Ort 1,352024301796 − 0,596966975851i, 48×27 Pixel.

| Tiefe | n̄ | ohne krit. Rebasing | mit Rebasing auf q_k (Vorzeichenbit) |
|---|---:|---|---|
| 10⁻²⁰ | 886 | 76 (5,9 %) im Fehlerradius, Σ ≤ 2,3·10⁻¹¹, 0 echt | 74 im Fehlerradius, Σ ≤ 2,2·10⁻¹², 0 echt |
| 10⁻⁴⁰ | 1.991 | 94 (7,3 %) im Fehlerradius, Σ ≤ 5,4·10⁻¹², 0 echt | 93, Σ ≤ 5,3·10⁻¹², 0 echt |

Die vielen Pixel „im Fehlerradius“ sind transient-chaotisch. Ihr n wechselt in der Grundwahrheit schon bei 10⁻¹¹ Pixel Verschiebung. Das ist eine Eigenschaft der Formel (lange chaotische Vorläufe vor der Flucht).

### Nicht gemessen (Aufgabe für WP8)

Nova, Magnet, cosh, Exponential, Glynn, Collatz, Barnsley, Sierpiński, Lyapunov, Kehrwert-Mandelbrot, Lambda, Potenzturm.

Für die letzten drei folgt die Korrektheit aus exakten Identitäten. Für Nova und Magnet ist die Validierung nahe Minibrots die wichtigste offene Prüfung.

## 11. Umsetzungsplan für P4

### 11.1 Grundsätze

- **P4 besitzt** (wie in P3 §13.1 vereinbart): `fz-core/src/render/*`, `delta.rs`, `reference.rs`, `hp.rs`, `bla.rs`, `formula.rs`, `fz-gpu/src/{codegen,ir}.rs`, `wgsl/*`, `fz-num/*`.
- **Ausnahme zugunsten P5-2:** P4 ändert `fz-num/src/orbit.rs` **nicht** und legt keine Datei `par.rs` an. Neue Funktionen kommen in neue Dateien (`elem.rs`, `cfixed.rs`, `floatexp_fn.rs`). P5-2 darf damit in Welle 1 anfangen.
- **`OrbitZ`** (P3 §3): P4 übernimmt diese Vertragsänderung in WP0. P4 baut die Referenz ohnehin um; die Hilfswerte verwenden denselben Typ.
- **P1** ändert `fz-engine/src/{view,jobs,worker,minibrot,lib}.rs` und `fz-core/src/nucleus.rs`. WP7 (Engine) beginnt dort erst nach P1-Freigabe und arbeitet bis dahin in `refs.rs`, `render.rs` und neuen Dateien.
- **Nachnutzung durch P5-10:** Die neuen IR-Knoten (`Div`, relative Funktionen, `Select`, `Aux`) und die Delta-Algebra-Regeln werden so gebaut, dass der Formel-Baukasten (P5-10, Klassen R und T) sie nutzt.
- **Regeln** wie gehabt: Clean Room, R4, kein Test > 2 min, ≤ 8 Build-Jobs, Tests mit 4 Threads, keine Commits, Herleitung je Kernmodul nach `docs/herleitung/`.

### 11.2 Vertragsänderungen (WP0, vor allen anderen)

| Vertrag | Änderung | Art |
|---|---|---|
| `fz-core::types` | `OrbitZ` (Exponent je Komponente, P3) | ändernd |
| `fz-core::types` | **`ReferenceSet { tracks: Vec<Track> }`** mit je Spur: Art (`Center`, `Critical(j)`, `Phase(j)`, `Constant`), Orbit `z: Vec<OrbitZ>`, optional zweites Register `z2`, Hilfswerte `aux: Vec<OrbitZ>` mit `aux_stride`, nächster Sonderpunkt je Schritt `special: Vec<SpecialRef>` (Index und `W = Z − q`), `period`, `escaped_at`, Endindex. `ReferenceOrbit` bleibt als Spur 0 für den vorhandenen Weg | additiv |
| `fz-core::types` | `BlaTable` je Spur (`Vec<BlaTable>` im Set) | additiv |
| `fz-core::formula` | `DeepClass` je Formel (K1–K9) statt `ComputePath::Standard`; Liste der Sonderpunkte, Fluchttest-Art, Spuren je Modus | ändernd (Metadaten) |
| `fz-core::location` | `julia` in Hochpräzision (falls §12.1 angenommen): `julia_hp: Option<(IBig, IBig)>` mit `frac_bits` der Mitte, `julia: Option<(f64, f64)>` bleibt als Anzeige; `LocationDto` additiv; `MAX_ZOOM_LOG2` (§12.2); Exponentengrenze beim Einlesen | additiv bzw. Konstante |
| `fz-core::types::flags` | `APPROX` (gibt es) = „markiert, nicht repariert“ | – |
| `RawPixel` | **unverändert** | – |

**Dazu:** [formeln.md](../spec/formeln.md) bekommt einen Abschnitt je Klasse (Delta-Formeln, Sonderpunkte, Pixelzustand), [engine.md](../spec/engine.md) die Wegwahl. Neu ist **ADR 005 „Referenzsätze, Hilfswerte, Detektor“**.

### 11.3 Arbeitspakete

| WP | Inhalt | besitzt (schreibt) | wartet auf | Aufwand |
|---|---|---|---|---|
| **WP0 Verträge** (Lead) | §11.2; Gerüst `ReferenceSet`, `DeepClass`; Spezifikation, ADR 005 | `fz-core/src/types.rs`, `formula.rs`, `location.rs`, `docs/spec/formeln.md`, `docs/spec/engine.md`, `docs/entscheidungen/005-*.md` | Nutzerentscheidungen §12 | M |
| **WP1 Hochpräzise Funktionen** | Kehrwert/Division (Newton, Verdopplung), √ und 1/√, exp, ln, sin/cos, sinh/cosh, atan2, π und ln 2 mit Zwischenspeicher; komplexe Hülle `CFixed` (mul, sqr, div, sqrt, exp, log, sin, cos, pow); Polynom-Nullstellen per Newton (Sonderpunkte); Kostenmessung | `fz-num/src/elem.rs`, `fz-num/src/cfixed.rs` (neu), `fz-num/src/lib.rs` (Exporte), `fz-num/tests/elem.rs`; Messbericht `docs/messungen/p4-elementar.md`; Herleitung `docs/herleitung/elementarfunktionen.md` | WP0 (nur Namen) | M–L |
| **WP2 floatexp-Funktionen** | Trait `RealFn: Real` mit sin, cos, exp, ln, expm1, log1p, sinc, expm1c, log1pc, atan2 für f64 und FloatExp | `fz-num/src/floatexp_fn.rs` (neu) | – | S |
| **WP3 Referenzsätze** | Hochpräzise Schritte aller Formeln mit Hilfswerten (Interpreter über `Fixed`/`CFixed`); Sonderpunkte je Formel; Spuren für Julia, kritische Orbits, Phasen (Lyapunov), Wurzeln; Kostenschätzung `estimate_seconds` je Klasse; Wiederverwendung | `fz-core/src/reference.rs`, `fz-core/src/hp.rs`, `fz-core/src/hpstep.rs` (neu), `fz-core/src/special.rs` (neu) | WP0, WP1 | L |
| **WP4a CPU: Julia + Transformationen** | Julia-Modus K1/K2 (Spuren, BLA mit B = 0); Parametertransformation (Kehrwert, Lambda, Potenzturm) inkl. Fluchttest-Haken und DE-Kettenregel; Detektor Σ im vorhandenen Deep-Weg | `fz-core/src/render/deep.rs`, `render/delta.rs`, `fz-core/src/paramap.rs` (neu), `bla.rs` (Spuren) | WP0, WP3 (Julia-Teil) | M |
| **WP4b CPU: K4/K5/K7** | Delta-Formeln rational und transzendent, Sonderpunkt-Rebasing, Vorzeichenbit, PtD, Fangbereiche | `fz-core/src/render/delta_rational.rs`, `render/delta_trans.rs`, `render/pixel_generic.rs` (neu; generische Pixelschleife mit Spuren und Modus) | WP0, WP2, WP3 | L |
| **WP4c CPU: K6/K8/K9 + Sierpiński** | zwei Register, Barnsley (Zweigwechsel-Ereignis, diffmin), Lyapunov (Phasen, λ, Log-Boden), Sierpiński-Bitalgorithmus | `fz-core/src/render/delta_two.rs`, `render/delta_piecewise.rs`, `render/lyapunov_deep.rs`, `render/sierpinski_exact.rs` (neu) | WP0, WP3; nutzt `pixel_generic.rs` lesend (Haken über WP4b) | M–L |
| **WP5 GPU: Julia + Transformationen** | Spur-Index im Pixelzustand und Orbitpuffer, BLA je Spur, δc-Abbildungen (DF-Division), Fluchttest-Haken | `fz-gpu/src/wgsl/deep_scaled.wgsl`, `fz-gpu/src/job.rs`, `fz-gpu/src/reference.rs`, `fz-gpu/src/numtype.rs` | WP4a (Referenzverhalten), WP0 | M |
| **WP6 GPU: IR und Mathebibliothek** | neue IR-Knoten (§6), Grade, `trans.wgsl` (f32 + DF), DF-Division, Selbsttest; danach Kernel für K4/K5/K7 und K6/K8/K9 | `fz-gpu/src/ir.rs`, `fz-gpu/src/codegen.rs`, `fz-gpu/src/wgsl/arith.wgsl`, `wgsl/trans.wgsl` (neu), `wgsl/deep_generic.wgsl` (neu), `fz-gpu/src/selftest.rs` | WP0; Kernel nach WP4b/WP4c | L–XL |
| **WP7 Engine** | Wegwahl je (Formel, Modus, Zoom); Referenzsatz-Verwaltung und Zwischenspeicher (kritische Orbits je k); Nachreferenz-Schleife für markierte Pixel; Leiter je Klasse; Statustexte; Wegfall „Genauigkeitsgrenze“; weiche Zoomgrenze mit Zeitschätzung | `fz-engine/src/refs.rs`, `render.rs`, `compile.rs`, `fz-engine/src/glitch.rs` (neu); nach P1-Freigabe `view.rs`, `jobs.rs` | WP3, WP4a, WP5 | M–L |
| **WP8 Validierung** | Werkzeug nach §9 (aus dem P2-Experimentcode); Auto-Zoom-Orte; Grundwahrheit über `fz-num` (WP1); Bericht | `fz-core/tests/deep_all.rs`, `fz-core/examples/deepcheck.rs` (neu), `docs/messungen/p4-tiefzoom.md` | Gerüst sofort (dashu); voll nach WP1 | M |

### 11.4 Reihenfolge

```
Welle A (Woche 1–2):   WP0 ──┬── WP1 ───────────┐
                              ├── WP2             │
                              └── WP8 (Gerüst)    │
Welle B (Woche 2–5):   WP3 (Julia-Teil zuerst) ───┼── WP4a ── WP5
                                                  └── WP6 (IR, trans.wgsl)
Welle C (Woche 4–10):  WP4b ∥ WP4c ∥ WP6 (Kernel) ∥ WP7
Welle D (laufend):     WP8 voll; Abnahme je Klasse
```

**Priorität nach Nutzen:**
1. Julia-Modus K1/K2 (CPU + GPU);
2. Kehrwert-Mandelbrot (N9), Lambda;
3. Newton/Halley;
4. Nova, Magnet;
5. Phoenix, Manowar, Spider, Barnsley, Sierpiński;
6. Sinus, cosh, Exponential, Potenzturm, Glynn;
7. Lyapunov, Collatz.

### 11.5 Abnahme je Paket

| WP | Abnahme |
|---|---|
| WP0 | Alle Verbraucher übersetzen. Vorhandene Tests grün. `OrbitZ`-Test aus P3 §3 grün. Spezifikation und ADR 005 geschrieben. |
| WP1 | Relativer Fehler ≤ 2^(−64F+8) gegen dashu-float (exp, ln) bzw. gegen Identitäten und doppelte Präzision (sin/cos, atan2) bei 0,5–33 kBit. Komplexes sin bei 3,4 kBit ≤ 80 M(n). Messbericht. |
| WP2 | Gegen f64-Referenz und Reihen. Unterlauf-Grenzwerte exakt (`sinc(2⁻⁵⁰⁰⁰) = 1`). |
| WP3 | Referenz jeder Formel gegen dashu-Orbit innerhalb der Schranke aus [bignum.md](bignum.md) §3. Hilfswerte relativ genau (auch exakt am Sonderpunkt). Sonderpunkte auf 2^(−bits+8). |
| WP4a | Julia K1/K2: E2-Orte und 3 weitere je Formel bis 10⁻³⁰⁰, 0 echte Fehler (§9). Kehrwert, Lambda, Potenzturm: bitgleich zur Mandelbrot- bzw. Exponential-Rechnung am transformierten Ort; Flucht/Zählung wie V1 bei flachem Zoom. |
| WP4b | K4/K5/K7: 0 echte Fehler bis 10⁻¹⁰⁰ (K7) bzw. 10⁻³⁰⁰ (K4/K5); Markierte < 1 %; Delta-Einheitstests (§9). Nova/Magnet nahe Minibrots mit p ≥ 1.000. |
| WP4c | K6/K8/K9: 0 echte Fehler bis 10⁻¹⁰⁰; Sierpiński bitgleich zur f64-Spezifikation bei flachem Zoom und zur Festkomma-Iteration bei 10⁻¹⁰⁰⁰; Lyapunov λ innerhalb der Streuung. |
| WP5 | GPU = CPU bei Julia K1/K2 und K3 (Abnahme ADR 004: ≤ 0,05 % stabile Fehler, keine Ringe); TDR-Regeln eingehalten. |
| WP6 | `trans.wgsl`: f32 ≤ 4 ULP, DF ≤ 2⁻⁴⁴ relativ auf dem ganzen genutzten Bereich; GPU = CPU je Klasse wie WP5. |
| WP7 | Jede Formel und jeder Julia-Modus zoomt in der App ohne Hinweis „Genauigkeitsgrenze“ bis 10⁻¹⁰⁰⁰ (K7: 10⁻³⁰⁰); Referenzen werden wiederverwendet; Nachreferenzen begrenzt; Bench-Szenen ergänzt. |
| WP8 | Bericht mit allen Formeln × {10⁻³⁰, 10⁻¹⁰⁰, 10⁻³⁰⁰} × {Parameter, Julia}; Gesamtlauf als `#[ignore]`, Einzeltests < 2 min. |

**Gesamtaufwand:** etwa 3–5 Monate Agentenarbeit bei 3–4 parallelen Agenten. Der Hauptanteil liegt bei WP6 (GPU-Mathebibliothek und Kernel) und WP4b.

## 12. Entscheidungen beim Nutzer

1. **Julia-Parameter in Hochpräzision** (Vertragsänderung `Location`, §5).
   - **Empfehlung: ja.** Sonst zeigt „Julia zu diesem Ort“ bei tiefen Parameterorten die Julia-Menge eines um bis zu 10⁻¹⁶ verschobenen c.
2. **Zoomgrenze:** `MAX_ZOOM_LOG2` als weiche Grenze auf 2²⁰ (≈ 10³¹⁵⁶⁵²) mit Zeitschätzung und Bestätigung ab ≈ 10⁵⁰⁰⁰ (§8).
   - **Empfehlung: ja.** Die feste Grenze 10⁹⁹³⁴ ist keine technische.
3. **Nicht reparierbare Pixel** (nach dem Budget an Nachreferenzen):
   - (a) als `APPROX` markiert anzeigen (schnell, Standard);
   - (b) Hochpräzision pro Pixel (exakt, bei 480p und 10¹⁰⁰⁰ Minuten bis eine Stunde, §7);
   - (c) wählbar in den Einstellungen.

   **Empfehlung: (c),** Standard (a).
4. **Reihenfolge der Umsetzung** wie §11.4 (Julia zuerst)?
5. **Lyapunov:**
   - Log-Boden an die Pixelauflösung koppeln (Spezifikationsänderung)?
   - Iterationen in der Tiefe automatisch erhöhen (Kosten linear)?

   **Empfehlung: beides ja.**
6. **Selbstähnliche Formeln** (Newton, Halley, Sierpiński): trotzdem tief anbieten?
   - **Empfehlung: ja.** Es ist billig, und der Nutzer will jedes Fraktal tief. Die Hilfe erklärt, was man sieht.
7. **GPU für alle Klassen oder CPU zuerst?**
   - **Empfehlung:** CPU für alle Klassen zuerst (WP4), GPU zuerst für K1–K5 (WP5/WP6). K6–K9 folgen auf der GPU, wenn Zeit bleibt. Die CPU reicht dort bei 480p für einige Sekunden je Bild.
8. **Glynn-Exponent:**
   - allgemeines reelles e (Referenz über exp/log, ≈ 60× Mandelbrot);
   - oder nur rationale e = p/q mit schnellem Wurzelweg?

   **Empfehlung:** allgemein, mit schnellem Pfad für e = 1,5.

## 13. Quellen

- **[Q1]** C. Heiland-Allen: *Deep zoom theory and practice* (2021). Glitch-Erkennung nach Pauldelbrot `|Z+z|² < G|Z|²`, Rescaling, floatexp. <https://mathr.co.uk/blog/2021-05-14_deep_zoom_theory_and_practice.html>
- **[Q2]** C. Heiland-Allen: *Deep zoom theory and practice (again)* (2022). Ein Referenzorbit je kritischem Punkt; beim Rebasing den mit minimalem `|(Z − Z_o) + z|` wählen; Hybride: Orbits je Phase; BLA nicht-holomorph über Operatornorm. <https://mathr.co.uk/blog/2022-02-21_deep_zoom_theory_and_practice_again.html>
- **[Q3]** C. Heiland-Allen: *Deep zoom* (Webseite). BLA für nicht-konforme Formeln (Singulärwerte), mehrere kritische Punkte und Hybride: Referenz und Tabelle je kritischem Punkt und Phase. <https://mathr.co.uk/web/deep-zoom.html>
- **[Q4]** C. Heiland-Allen: *Perturbation algebra* (2018). <https://mathr.co.uk/blog/2018-03-12_perturbation_algebra.html>
- **[Q5]** Zhuoran: *Another solution to perturbation glitches*, fractalforums.org (2021). Rebasing. <https://fractalforums.org/fractal-mathematics-and-new-theories/28/another-solution-to-perturbation-glitches/4360> (am 2026-12-04 nicht erreichbar, HTTP 503; Inhalt über [Q2], [Q7] und [perturbation-rebasing.md](perturbation-rebasing.md))
- **[Q6]** R. Munafo: *Mu-Ency: Perturbation methods*. <https://www.mrob.com/pub/muency/perturbationmethods.html>
- **[Q7]** G. Billotey: *Fractalshades documentation: Mathematical background*. Perturbation, Rebasing nach Zhuoran, BLA, Literaturliste. <https://gbillotey.github.io/Fractalshades-doc/math.html>
- **[Q8]** Ultra Fractal: *Perturbation equations* (Handbuch). Nicht ganzzahlige Potenzen „reduzieren nicht“; hier widerlegt über log1p/expm1. <http://www.ultrafractal.com/help/writing/formulas/perturbationequations.html>
- **[Q9]** Ultra Fractal: *Perturbation calculations* (Handbuch). <https://www.ultrafractal.com/help/formulas/perturbationcalculations.html>
- **[Q10]** F. Johansson: *Efficient implementation of elementary functions in the medium-precision range*, ARITH 22 (2015), arXiv:1410.7176. Tabellenreduktion, Rechteckzerlegung, Faktor 3–30 gegenüber MPFR bis 4 kBit. <https://arxiv.org/abs/1410.7176>
- **[Q11]** R. P. Brent: *Fast multiple-precision evaluation of elementary functions*, J. ACM 23(2), 1976. O(M(n)·log n) über AGM. <https://maths-people.anu.edu.au/~brent/pub/pub034.html>
- **[Q12]** R. Brent, P. Zimmermann: *Modern Computer Arithmetic*, Kap. 3–4 (Newton-Iteration, Kehrwert, Wurzel, Elementarfunktionen, Paterson–Stockmeyer). <https://members.loria.fr/PZimmermann/mca/mca-cup-0.5.9.pdf>
- **[Q13]** J. Graczyk, G. Świątek: *Generic hyperbolicity in the logistic family*, Ann. of Math. 146 (1997) 1–52. Reguläre (hyperbolische) Parameter sind offen und dicht. <https://portal.mardi4nfdi.de/wiki/Publication:1130208>
- **[Q14]** M. V. Jakobson: *Absolutely continuous invariant measures for one-parameter families of one-dimensional maps*, Commun. Math. Phys. 81 (1981) 39–88. Positives Maß chaotischer Parameter. Zusammenfassung u. a. in: *Smooth ergodic theory*, arXiv:0804.0167, <https://arxiv.org/abs/0804.0167>
- **[Q15]** W3C: *WebGPU Shading Language*, §15.7.4.1 „Accuracy of Concrete Floating Point Expressions“, <https://www.w3.org/TR/WGSL/>; dazu WebGPU-CTS *Floating point primer* (sin/cos absolut 2⁻¹¹, Division 2,5 ULP), <https://kdab.searchfox.org/firefox-main/source/dom/webgpu/tests/cts/checkout/docs/fp_primer.md>
- **[Q16]** hpdz.net: *Newton/Halley* (Galerie): klassische Newton-Bilder sind Julia-Mengen und sehen beim Zoomen gleich aus. <https://hpdz.net/StillImages/Newton-Halley.htm>
- **[Q17]** S. Letherman, D. Schleicher, R. Wood: *The 3n+1-problem and holomorphic dynamics*, Experimental Math. 8(3) (1999) 241–251. Ganze Fortsetzungen der 3n+1-Abbildung; ganze Zahlen im Fatou-Bereich. <https://projecteuclid.org/euclid.em/1047262405>
- **[Q18]** J. Milnor: *Dynamics in One Complex Variable* (3. Aufl. 2006). Fatou: jeder anziehende Zyklus zieht einen kritischen Punkt an; Hyperbolie ⇔ Expansion auf J. Frühfassung: <https://arxiv.org/abs/math/9201272>
- **[Q19]** C. McMullen: *The Mandelbrot set is universal* (2000). Parameterebenen holomorpher Familien enthalten Kopien von M (zitiert nach P7, [entwurf/entdecken-v2.md](../entwurf/entdecken-v2.md) §3.8).
- **[Q20]** *Newton's method applied to rational functions: Fixed points and Julia sets*, arXiv:2503.08498 (2025). Newton-Abbildungen von Polynomen: ∞ einziger abstoßender Fixpunkt, Julia-Menge zusammenhängend. <https://arxiv.org/abs/2503.08498>
- **[Q21]** Wikipedia: *Lyapunov fractal* (Markus und Hess 1989; Folge AB, Start am kritischen Punkt ½). <https://en.wikipedia.org/wiki/Lyapunov_fractal>
- **Projekt:** [formeln.md](../spec/formeln.md), [perturbation-rebasing.md](perturbation-rebasing.md), [bla.md](bla.md), [betragsformeln.md](betragsformeln.md), [bignum.md](bignum.md), [gpu-zahlentypen.md](gpu-zahlentypen.md), [K1](../messungen/k1-bignum.md), [K5](../messungen/k5-bla.md), [ADR 004](../entscheidungen/004-bla-stufe-dfexp.md), P3 [v2-funktionen.md](../entwurf/v2-funktionen.md), P7 [entdecken-v2.md](../entwurf/entdecken-v2.md).
