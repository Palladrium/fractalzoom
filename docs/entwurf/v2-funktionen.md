# Entwurf: Funktionen für V2 (Paket P3)

- **Stand:** 2026-12-04
- **Auftrag:** Paket P3 der [Roadmap V2](../roadmap-v2.md). Recherche und technischer Entwurf für:
  - N8: Innenerkennung;
  - N10: Exponential Map, BLA für Betragsformeln, Stripe-Färbung, Entdecken Stufe 2, Formel-Baukasten, Burning-Ship-Achsenfehler;
  - aus den Gesprächen: GPU parallel zum Referenzorbit, mehr Threads im Referenzorbit (N7), CPU-SIMD, schnellere Minibrot-Kernsuche.

  Umgesetzt wird in Paket P5 mit parallelen Agenten (Abschnitt 13).
- **Grundlagen:** [v1-stand.md](../v1-stand.md), [architektur.md](../architektur.md), [spec/](../spec/), [herleitung/](../herleitung/), [ADR 002](../entscheidungen/002-gpu-zahlentypen-und-dispatch.md)–[004](../entscheidungen/004-bla-stufe-dfexp.md), Messungen [K1](../messungen/k1-bignum.md), [K5](../messungen/k5-bla.md), [v1-bench](../messungen/v1-bench.md).
- **Nachbarentwürfe:** P7 [entdecken-v2.md](entdecken-v2.md) (Entdecken-Werkzeuge, Bewertung, Merkmale der Vielfalt-Galerie) und P8 [faerbung-v2.md](faerbung-v2.md) (Färbung V2, Kern umgesetzt). Abschnitt 6 baut auf P7 auf, die Stripe-Färbung (5.4) auf P8.
- **Tiefzoom aller Formeln:** P2 schreibt parallel `herleitung/tiefzoom-alle-formeln.md`, P4 setzt das um. Dieser Entwurf hängt nicht davon ab. Er nennt die Stellen, an denen P4 dieselben Dateien ändert (Abschnitt 13).
- **Clean Room:**
  - Gelesen wurden nur Artikel, Paper, Blog- und Forenbeiträge mit Mathematik sowie Handbücher in Prosa.
  - Kein Code von GPL/AGPL-Fraktalprogrammen. Die frühe Vorgänger-Analyse wurde nicht benutzt.
  - Eigene Herleitungen sind mit „(eigene Herleitung)“ markiert. Quellen stehen in Abschnitt 16 als [Qn].
- **Experimente:** E1–E3, kurze Läufe in einem temporären Arbeitsordner (`<Arbeitsordner>\p3-experimente\`, nicht im Repo). Ergebnisse in [Anhang A](#anhang-a-experimente).
- **Status:** Entwurf. Einige Punkte warten auf Entscheidungen des Nutzers (Abschnitt 15).

## Inhalt

0. [Überblick](#0-überblick)
1. [Innenerkennung](#1-innenerkennung)
2. [BLA für Betragsformeln](#2-bla-für-betragsformeln)
3. [Burning-Ship-Achsenfehler ab 1e320](#3-burning-ship-achsenfehler-ab-1e320)
4. [Exponential Map für Videos](#4-exponential-map-für-videos)
5. [Stripe-Färbung mit BLA (K6)](#5-stripe-färbung-mit-bla-k6)
6. [Entdecken Stufe 2: MAP-Elites-Galerie](#6-entdecken-stufe-2-map-elites-galerie)
7. [Formel-Baukasten (Expertenmodus)](#7-formel-baukasten-expertenmodus)
8. [GPU parallel zum Referenzorbit](#8-gpu-parallel-zum-referenzorbit)
9. [Mehr Threads für den Referenzorbit](#9-mehr-threads-für-den-referenzorbit)
10. [CPU-SIMD](#10-cpu-simd)
11. [Minibrot-Kernsuche für große Perioden](#11-minibrot-kernsuche-für-große-perioden)
12. [Vertragsänderungen im Überblick](#12-vertragsänderungen-im-überblick)
13. [Reihenfolge und Arbeitspakete für P5](#13-reihenfolge-und-arbeitspakete-für-p5)
14. [Abnahme und Tests im Überblick](#14-abnahme-und-tests-im-überblick)
15. [Entscheidungen beim Nutzer](#15-entscheidungen-beim-nutzer)
16. [Quellen](#16-quellen)
- [Anhang A: Experimente](#anhang-a-experimente)

Aufwand wie in der Roadmap: **S** = Tage, **M** = ein bis zwei Wochen, **L** = mehrere Wochen (bei Arbeit mit Agenten).

## 0. Überblick

| # | Thema | Kern der Lösung | Aufwand | Risiko | Nutzen | Welle |
|---|---|---|---|---|---|---|
| 1 | Innenerkennung | Ableitung `D = ∂z/∂z₁` je Pixel, Test `\|D\| < 2⁻¹⁰`. BLA trägt `D` mit (`D ← A·D`). Liegt die Referenz innen, endet sie mit einer Zyklus-Schleife statt bei `max_iter`. | M | mittel | sehr hoch: Innenflächen typisch 10- bis 100-mal schneller, nahe am Komponentenrand weniger | 2 |
| 2 | BLA für Betragsformeln | Bei festen Vorzeichen ist ein Schritt eine Ähnlichkeitsabbildung: `A = (a, Spiegelbit)`, `B·δc = p·δc + q·conj(δc)`. Radius wie bei Mandelbrot, gekappt durch den Abstand zur Faltung. | M | mittel | hoch: Betragsformeln in der Tiefe 10- bis 1000-mal schneller (fern von Achsen) | 2 |
| 3 | Achsenfehler ab 1e320 | Orbitwerte mit eigenem Exponenten je Komponente. Bleibt 24 Byte groß. Das GPU-Format kann das schon. | S | gering | korrekte Bilder an Achsen ab 1e320 | 2 (zuerst) |
| 4 | Exponential Map | Log-polare Streifen. Sie sparen nur etwa **1,6×** Pixel gegenüber den Schlüsselbildern, nicht 4–6×. Sofort: Ring-Schlüsselbilder (−20 %). Exp-Map ergänzend für Drehung und Neuschnitt ohne Neurechnung. | S (Ring) + L | mittel | mittel | 1 (Ring), 3 |
| 5 | Stripe-Färbung | Stripe-Summen je BLA-Knoten, gleitender Mittelwert für die Tiefe, eigener Rohkanal mit 8 Byte | M | mittel | mittel (Bildwirkung) | 2 |
| 6 | MAP-Elites | Archiv über die Merkmale von P7 (Struktur, Symmetrie, Dimension, Tiefe), Galerie als Projektion Struktur × Tiefe. Gütemaß von P7. Mutationen sind die Navigationswerkzeuge. Budget 60 s, abbrechbar. | M | gering | hoch (A1, Hauptziel) | 1 |
| 7 | Formel-Baukasten | Eigener Parser → AST → Störungsregeln (B, P) → vorhandene IR. Tiefzoom für Polynome, der Rest über den Standardweg. | L | hoch | mittel | 3 |
| 8 | GPU parallel zur Referenz | Präfix-Strom: Pixel parken an der Präfixgrenze, die BLA-Tabelle wächst ebenenweise | M–L | mittel bis hoch | hoch bei langen Referenzen: ≈ −30 %, erste Pixel nach < 1 s | 2 |
| 9 | Mehr Threads im Referenzorbit | Jedes der 3 Quadrate zeilenweise auf k Threads (3k gesamt), dazu ein Besucher-Thread. Lohnt ab ≈ 3 kBit. | M | mittel | 1,4–3,8× ab ≈ 1e1000, je nach Präzision und Kernzahl; darunter wenig | 1 |
| 10 | CPU-SIMD | Spuren zu 4 bzw. 8 Pixeln mit Nachfüllen, bitgleich zur skalaren Rechnung, Laufzeitweiche AVX2/AVX-512 | M | mittel | CPU-Weg 2–4× | 2 |
| 11 | Kernsuche | Newton per Perturbation an der vorhandenen Referenz (ms je Schritt), danach 1–3 Schritte in Hochpräzision | M | gering | hoch: Beispiel p = 8,4 Mio. von ≈ 35 s auf ≈ 3–8 s | 1 |

**Wellen** (Abschnitt 13):

- **Welle 1** läuft parallel zu P4 und berührt keine P4-Dateien.
- **Welle 2** folgt nach P4. Sie betrifft den Deep-Kern in `fz-core`, `fz-gpu` und `fz-num`.
- **Welle 3** sind große Ergänzungen.

**Empfohlene Reihenfolge:**

1. Welle 1: 11 → 9 → 6 → 4 (Ring).
2. Welle 2: 3 → 2 → 1 → 8 → 5 → 10.
3. Welle 3: 4 (Exp-Map, falls gewünscht) → 7.

## 1. Innenerkennung

### 1.1 Problem

- In V1 iterieren Innenpixel bis `max_iter`. Mit BLA kostet jede Periode einige Sprünge und Schritte. Bei `max_iter = 2·10⁷` und Periode `p` sind das `2·10⁷/p` Perioden je Pixel.
- **Beispiel des Nutzers:** 720p bei 1e290 und 20 Mio. Iterationen. Die Referenz braucht 8 s, die Pixel 3,7 s auf der GPU.
  - Die Referenz lief bis 19,5 Mio. Iterationen, die Bildmitte liegt also im Inneren. Der Ball-Test feuert dort nicht, weil die Bahn gegen einen Zyklus läuft und nicht gegen 0.
- **Zwei Hebel:**
  - Pixel erkennen früh, dass sie innen liegen (1.2–1.6).
  - Eine innen liegende Referenz endet früh (1.7).

### 1.2 Kriterium

Für ein Pixel mit Bahn `z₀ = 0, z₁ = c, z₂, …`:

```
D₁ = 1,   D_{n+1} = J(z_n) · D_n        (D_n = ∂z_n/∂z₁)
innen, sobald |D_n| < ε_I               (Standard ε_I = 2⁻¹⁰ ≈ 1e-3)
```

**Die Ableitung `J`:**

- **Holomorphe Formeln:** `J = f'(z)`, also `2z` (Mandelbrot) bzw. `d·z^{d−1}` (Multibrot).
- **Tricorn und Betragsformeln:** `J` ist in jedem Punkt eine **Ähnlichkeitsabbildung**, gegebenenfalls mit Spiegelung (Abschnitt 2.1). `J·v = a·v` oder `J·v = a·conj(v)`.
  - Damit bleibt `D` eine komplexe Zahl mit Spiegelbit, und `|D|` ist eindeutig.
  - Eine allgemeine 2×2-Matrix mit Operatornorm ist nicht nötig. [Q1] beschreibt sie für allgemeine nicht konforme Formeln. (eigene Herleitung)

**Warum das Kriterium trägt** ([Q1], [Q4]):

- **Innen:** In einer hyperbolischen Komponente zieht ein Zyklus der Periode `q` mit Multiplikator `μ` an (`|μ| < 1`). Dann gilt `D_{n+q} ≈ μ·D_n → 0`.
- **Außen:** Bei entkommenden Punkten wächst `D` am Ende, denn für große `|z|` ist `|f'(z)| > 1`.
- **Falsch-positive Fälle:** Ein kurzer Einbruch von `D`, wenn die Bahn nahe an 0 vorbeiläuft, kann ein Außenpixel fälschlich als innen melden. Das passiert vor allem nahe parabolischer Punkte, etwa an der Kardioidenspitze und an Knospenansätzen [Q4].
  - E1 misst mit `ε_I = 1e-2` falsch-positive Pixel an der Kardioidenspitze, mit `1e-3` an keinem der vier Testorte.

**Die Tiefe ändert nichts an der Schwelle** (eigene Herleitung, aufbauend auf [herleitung/referenzorbit-perioden-newton.md §4](../herleitung/referenzorbit-perioden-newton.md)):

- Nahe einem Minibrot der Periode `p` mit `λ = Π_{k=1}^{p−1} f'(Z_k)` wirkt eine Periode in den Koordinaten `w = λ·z` wie `w ↦ w² + c'`.
- Die Ableitung über eine Periode ist dort `2λz_p = 2w`. Sie hängt nicht von der Tiefe ab.
- `ε_I` hat damit in jeder Tiefe dieselbe Bedeutung wie in der Gesamtansicht. Eine Schwelle, die mit dem Pixelabstand mitwächst, ist nicht nötig.

**Kosten bis zur Erkennung:**

- Ein Pixel braucht etwa `ln ε_I / ln|μ|` Perioden bis zur Erkennung.
- Nahe dem Rand einer Komponente (`|μ| → 1`) dauert das lange. In E1 („Kardioidenrand“) wurden dort nur 48 % der Innenpixel innerhalb von 10⁵ Iterationen erkannt.
- Das ist eine natürliche Grenze. `max_iter` bleibt die Obergrenze.

### 1.3 Messung E1

Direkte f64-Iteration, Mandelbrot, 160 × 90 Pixel, `max_iter = 10⁵`, Wahrheit = Flucht innerhalb von 10⁵ Iterationen.

| Ort | Innenanteil | ε_I | falsch-positiv | erkannt / innen | Iterationen gegenüber „ohne“ |
|---|---:|---|---:|---:|---:|
| Seepferdchen, Halbhöhe 2e-7 | 73 % | 1e-2 | 0 | 98,7 % | 7,2 % |
| | | **1e-3** | **0** | 97,9 % | **10,1 %** |
| | | 1e-6 | 0 | 95,8 % | 17,3 % |
| Kardioidenspitze c = ¼, 2e-3 | 96 % | 1e-2 | **16 (2,7 % der entkommenen)** | 99,97 % | 0,19 % |
| | | **1e-3** | **0** | 99,94 % | 0,40 % |
| Kardioidenrand (generisch), 1e-4 | 62 % | **1e-3** | 0 | 48 % | 80 % |
| Ansatz der ⅓-Knospe, 1e-4 | 100 % | **1e-3** | 0 | 100 % | 1,6 % |
| | | 1e-6 | 0 | 65 % | 68 % |

**Folgerung:**

- **`ε_I = 2⁻¹⁰`** ist der Standard. Er ergab an keinem Testort falsch-positive Pixel und spart typisch das 10- bis 250-Fache. Am Rand einer Komponente (|μ| nahe 1) spart er wenig.
- Eine strengere Schwelle (2⁻²⁰) kostet viel und bringt nur in seltenen Fällen etwas. Sie wird nicht angeboten, bleibt aber als Konstante für Tests.

### 1.4 Perturbation, Rebasing und BLA

- **Voller Wert:** `z = Z_m + δz` wird für den Flucht- und Rebasing-Test ohnehin gebildet. `D ← J(z)·D` braucht keine Perturbation, denn ein Produkt hat keine Auslöschung ([Q18] §3.1, ebenso [Q1]).
- **Erster Schritt:** Der Schritt `n = 0` (`z₀ = 0 → z₁ = c`) multipliziert nicht. Nach jedem Rebasing (`m = 0`, aber `n > 0`) wird normal multipliziert.
- **BLA-Sprung** über `l` Iterationen ab `m`: `D ← A·D`, bei Spiegelbit `D ← a·conj(D)`.
  - `A = Π J(Z_k)` steht ohnehin in der Tabelle; die Rekursion für `A` steht auch in [Q8].
  - Die wahre Ableitung ist `Π J(Z_k + δz_k)`. Ein gültiger Sprung hat `|δz_k| ≲ ε|Z_k|`, der relative Fehler ist also `≲ l·ε`. Für einen Schwellentest spielt das keine Rolle. (eigene Herleitung)
- **Rebasing:** `D` bleibt unverändert. Der Wert `z` ändert sich nicht, nur seine Zerlegung.
- **Ganze Perioden** (Innenpixel an einer Kern-Referenz): Die BLA-Knoten decken eine Periode `1 … p` mit etwa `popcount(p − 1)` Sprüngen ab, also 10–20. Eine eigene Periodensprung-Tabelle höherer Ordnung, wie „NanoMB“ in Kalles Fraktaler ([kf-funktionsvergleich.md](kf-funktionsvergleich.md)), ist deshalb nicht nötig.
- **Zahlformat:** `D` überstreicht einen riesigen Exponentenbereich (Produkte über Millionen Schritte, `λ` bis 2^±10000).
  - CPU: `Cx<FloatExp>` oder f64 mit Umnormierung.
  - GPU: CF (`vec2<f32>` + `i32`). Umnormiert wird nur, wenn `max(|m.x|, |m.y|)` den Bereich [2⁻⁶⁰, 2⁶⁰] verlässt.
  - Der Test `|D| < ε_I` vergleicht zuerst die Exponenten, dann die Mantisse.
- **Kosten:** etwa +30–50 % je Perturbationsschritt. Das ist eine komplexe Multiplikation in der Pixel-Arithmetik plus eine Exponentenaddition. Ein Sprung kostet eine CF-Multiplikation extra. Für reine Außenansichten deshalb die Automatik in 1.6.

### 1.5 GPU

- **Merkmal `INTERIOR`** im `KernelKey`, wie `DE`. Ohne das Merkmal ist der Kernel unverändert.
- **Zustand `ST`:** + `dzm: vec2<f32>`, `dze: i32`, also 12 Byte.
  - Mit Ausrichtung sind das 48 Byte (f32r) bzw. 56 Byte (dfexp) statt 32/40.
  - Bei einer 4K-Ansicht sind das etwa +130 MB.
- **`deep_scaled.wgsl`, nach jedem Schritt:**
  - Den vollen Wert gibt es skaliert ohnehin: `xs = zh·2^d + wh`, also `z = xs·2^ep`; bei `d > 60` gilt `z ≈ zh·2^ze`.
  - Daraus `D.m ← D.m ⊗ J(xs)` (komplexe f32-Multiplikation; bei Betragsformeln mit Vorzeichenregel aus 2.1) und `D.e += (d−1)·ep` für eine Formel vom Grad `d`, weil `J(z) = J(xs)·2^{(d−1)·ep}`.
  - Test, danach `finish(p, n, 0, info, F_INTERIOR | F_INTERIOR_EARLY)`.
- **BLA-Sprung:** `dd`-Code wie bei DE, aber `D ← A·D` ohne `+B`.
- **`deep_f32.wgsl`** (Typ f32 bis Pixelabstand 2⁻¹²⁰): dasselbe mit f32-Mantisse und `i32`-Exponent.
- **Neues Flag** `INTERIOR_EARLY = 1 << 7` (Bit 7 ist frei).
  - `n` ist dann die Iteration der Erkennung statt `max_iter`, und `de` trägt optional die Periode (1.8).
  - Die Färbung behandelt das Pixel weiter als `INTERIOR`, das Bild sieht also unverändert aus. `IterStats` zählt es als innen.
- **Standardweg** (direkte Iteration der übrigen Formeln): `J` je Formel. Das gehört zu P4, das die Ableitungen für seine BLA-Varianten ohnehin braucht. Hier nur als Ausbaustufe.

### 1.6 Automatik in der Engine

- `EngineSettings::interior_detection: Auto | Ein | Aus`, Standard `Auto` (additiv).
- **`Auto` schaltet das Merkmal ein, wenn mindestens eines gilt:**
  - die Referenz ist nicht entkommen (Periode, `max_iter` oder Zyklus-Schleife);
  - die vorige Ansicht derselben Formel (Zoom ±2²⁴) hatte `interior_fraction ≥ 0,5 %`;
  - `max_iter ≥ 50 000`.
- **Vorschau:** Mit dem Merkmal enden Innenpixel auch in der Vorschau (1/16) früh. Die Schätzung der Iterationen für die Leiter wird dadurch besser.
- **Statuszeile:** „Innenerkennung: an“ und der Anteil erkannter Pixel.

### 1.7 Referenz im Inneren: Zyklus-Schleife

**Idee (eigene Herleitung):**

- Zhuorans Rebasing [Q25] ersetzt die Zerlegung `z = Z_m + δz` durch `z = Z_0 + z`. Das ist exakt, weil `Z_0 = 0` ist.
- Dasselbe gilt für **jeden** Index `n₀`, dessen Wert bekannt ist: `δz' = z − Z_{n₀} = (Z_E − Z_{n₀}) + δz`.
- Wird `Δ = Z_E − Z_{n₀}` in Hochpräzision gebildet und erst dann gerundet, entsteht keine Auslöschung. Der Fehler ist relativ 2⁻⁵³ zum neuen `δz'`, genau wie beim normalen Rebasing.

**Ablauf in `reference::compute`:**

1. Der Besucher führt `DZ = ∂Z_n/∂Z₁` in floatexp mit. Das kostet eine komplexe floatexp-Multiplikation je Iteration, wie die vorhandene Ableitung nach `c`.
2. **Erkennen:** `|DZ_n| < 2⁻²⁰` (strenger als bei Pixeln). Die Periode `q` ist das kleinste `k ≤ n/2` mit `|Z_n − Z_{n−k}| < 2⁻²⁰·|Z_n|`. Gesucht wird in den gespeicherten floatexp-Werten, einmal und O(n).
3. **Weiterrechnen**, bis `|Z_n − Z_{n−q}| < 2⁻³²·|Z_n|`. Dann ist `n₀ = n`, aufgerundet auf `n₀ ≡ 1 (mod 2¹⁰)`, damit die BLA-Sprünge nach der Schleife ausgerichtet bleiben.
4. **Orbit bei `n₀` anhalten:** `OrbitEnd::last` liefert `Z_{n₀}` in Festkomma. Ein `QuadStepper` mit `x, y = Z_{n₀}` (die Felder sind `pub`) rechnet `q` weitere Schritte und speichert sie.
   - Dann ist `Δ = Z_{n₀+q} − Z_{n₀}`, als Festkomma-Differenz exakt, danach floatexp.
   - Für die Formeln außerhalb der quadratischen Familie gilt dasselbe mit `GenericStepper`.
5. **Ergebnis:** `ReferenceOrbit::cycle = Some(CycleLoop { start: n₀, delta: Δ })`, Endindex `E = n₀ + q`.
6. **Konvergiert die Referenz nicht vor `max_iter`,** bleibt alles wie bisher.

**Im Pixel** (CPU `deep.rs`, GPU-Rebasing-Zweig): Bei `m == E` mit Schleife gilt `δz ← δz + Δ, m ← n₀`; ohne Schleife wie bisher. Die Regel `|z| < |δz| → m ← 0` gilt weiter.

**Kosten:**

- Die Referenz kostet `n₀ + q` statt `max_iter` Iterationen.
- `n₀` hängt von `|μ|` der Komponente ab, in der die Bildmitte liegt:
  - tief im Inneren ist es sehr klein;
  - nahe am Rand groß.
- Für das Beispiel des Nutzers ist das nur eine **Schätzung**: zwischen 2× und mehr als 50× weniger Referenziterationen. Messen gehört zur Abnahme.

**Abgrenzung zum Kern:**

- Liegt der Kern der Komponente nahe (Ball-Periode), bleibt der Kern mit Periodenstopp die bessere Referenz (V1-Regel).
- Die Schleife greift, wenn der Kern weit außerhalb des Bildes liegt. Typisch ist eine Ansicht tief am Rand einer großen Komponente.

### 1.8 Ausbaustufe: Periode und Innenfärbung

- **Atom-Domäne [Q6], [Q7]:** Je Pixel werden `min |z_n|` und die zugehörige Iteration (die „Partials“) mitgeführt. Die letzte Partial vor der Erkennung ist die Kandidatenperiode.
- **Kosten:** 8 Byte Zustand. `|z|²` wird für den Rebasing-Test ohnehin gerechnet.
- **Über BLA-Sprünge:** Je Knoten werden `min_k |Z_k|` und der zugehörige Index gespeichert (+8 Byte je Eintrag). Innerhalb eines Sprungs gilt `|Z_k + δz_k| ≈ |Z_k|`.
- **Ausgabe:** Bei `INTERIOR_EARLY` wird `de = Periode` als f32 geschrieben (exakt bis 2²⁴).
- **Innere Koordinate:** Mit der Periode kann ein 2D-Newton `f^p(z) = z` die innere Koordinate `b = (f^p)'(z)` liefern ([Q6]; P7 §3.5). Das dient Innenfärbung und Werkzeugen, nicht der Erkennung.
- **Färbung „Innen nach Periode“** wäre dann eine Sache für P8. Nicht Teil der Pflicht.
- **Abstimmung mit P7:** Dieselben Daten (Index des kleinsten `|z_n|`) braucht die „Strukturkarte“ von P7 (Paket E-J). Beide nutzen denselben Zusatzkanal `RawAux::extra` (5.3) und dieselbe Kernel-Erweiterung.

### 1.9 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-core/src/types.rs` | `flags::INTERIOR_EARLY`; `ReferenceOrbit::cycle: Option<CycleLoop>` (additiv) |
| `fz-core/src/render/deep.rs` | `D` in `pixel_f64`/`pixel_mixed`, Test, Rebasing-Zweig Schleife |
| `fz-core/src/render/delta.rs` | `Delta::jacobian(z) -> (Cx, flip)` für alle Deep-Formeln (Betragsformeln nach 2.1) |
| `fz-core/src/reference.rs`, `hp.rs` | `DZ` im Besucher, Erkennung, Periode, Schleife (1.7) |
| `fz-gpu/src/codegen.rs`, `wgsl/deep_scaled.wgsl`, `wgsl/deep_f32.wgsl`, `numtype.rs` | Merkmal `INTERIOR`, Zustand, Schritt, Sprung, Schleifen-Uniform (`loop_start`, `loop_delta`) |
| `fz-gpu/src/job.rs` | Zustandsgröße, Merkmal im Schlüssel |
| `fz-engine/src/view.rs`, `jobs.rs`, `lib.rs` | `EngineSettings::interior_detection`, Automatik, Status |
| `fz-app` | Einstellung „Innenerkennung: Automatisch/Ein/Aus“ (P1-Dateien, nach P1) |
| Doku | `spec/formeln.md` §1.2 und §2.3, `herleitung/innenerkennung.md` (neu) |

- **Aufwand:** M. Pixeltest auf CPU und GPU S–M, Zyklus-Schleife M.
- **Risiken:**
  - falsch-positive Pixel an Orten, die E1 nicht abdeckt (Gegenmittel: Abnahmetest an parabolischen Stellen in der Tiefe);
  - Zustandsgröße auf der iGPU (Gegenmittel: nur bei Bedarf über die Automatik);
  - die Schleife berührt den Rebasing-Kern (Gegenmittel: Validierung gegen Hochpräzision).
- **Abnahme:**
  1. **Keine falsch-positiven Pixel:** E1-Orte als Test (`fz-core/tests/interior.rs`, f64 direkt) und zusätzlich 3 Deep-Orte (1e30, 1e100, 1e300 an Minibrot-Rändern). Wahrheit: Flucht bei 10× `max_iter`, Chaos-Test wie K5. Ergebnis 0.
  2. GPU und CPU stimmen bei der Klassifikation innen/außen in ≥ 99,9 % der Pixel überein.
  3. **Ansicht mit ≥ 50 % Innenfläche** (1e290, 20 Mio. Iterationen, 720p): Pixelzeit mindestens 5× kürzer. Referenz mit Schleife mindestens 2× kürzer, wenn `n₀ < max_iter/2`.
  4. Reine Außenansicht mit Merkmal „Ein“: höchstens 15 % langsamer. Mit „Auto“ ist es aus und kostet 0 %.
  5. **Schleife gegen Hochpräzision:** Pixel, die über `E` hinaus laufen, liefern dieselben Iterationszahlen wie ohne Schleife (0 echte Fehler).

**Umsetzung (P5 Welle 2, 2026-12-06)** → [herleitung/innenerkennung.md](../herleitung/innenerkennung.md). Abweichungen vom Entwurf:

- Zustand nur `|D|²` (+8 Byte auf der GPU statt +12): Für alle K1/K2-Formeln ist `J(z)` eine Ähnlichkeit, die Phase von `D` wird nicht gebraucht.
- Schleifenkriterium nicht `|Z_n − Z_{n−q}| < 2^-32·|Z_n|`, sondern `|Δ| ≤ 2^-8·Pixelabstand·|dZ/dc|` (sonst verlieren tiefe Pixel ihre Lage); gemessen wird in der Phase des `min |Z|`-Rekords, exakt geprüft im Festkomma; die Referenz trägt nur bis zu 2^6-fach kleinerem Pixelabstand.
- Automatik zusätzlich: Kern-Referenz nur, wenn das Minibrot mindestens 2^-5 der halben Bilddiagonale groß ist; Julia-Modus nur mit anziehendem kritischem Orbit.
- Ergebnis Abnahme 1/2/5: 0 falsch-positive Pixel (E1-Orte, m1e97, m2e333), GPU = CPU bei der Einstufung, Schleife ohne Abweichung. Abnahme 3 (5× Pixelzeit) **nicht erreicht**: Die BLA überspringt Innenpixel im Minibrot ohnehin schnell, gemessen GPU-Zeit 2,8×, gesamt 2,0× (m4e334i, 92,8 % innen); Referenz mit Schleife 4,07 statt 20 Mio. Werte ([messungen/v2-bench.md](../messungen/v2-bench.md) §1). Abnahme 4: Außenansicht mit Erkennung +8–15 %; „Auto“ entscheidet beim Navigieren nach der vorigen Ansicht (ein ab 2 % Innenpixeln), kalt nach Referenz und `max_iter` (dann ggf. +8–9 %).

## 2. BLA für Betragsformeln

### 2.1 Linearisierung bei festen Vorzeichen (eigene Herleitung)

**Ausgangspunkt:**

- Solange sich in einem Schritt kein Vorzeichen ändert, ist `diffabs(U, u) = sgn(U)·u`. Die Delta-Formel ist dann ein Polynom ([herleitung/betragsformeln.md](../herleitung/betragsformeln.md)). [Q3] und [Q2] beschreiben diesen Fall.
- Für alle zehn quadratischen Formeln hat der lineare Teil die Form

```
L(v) = ( σ_x · Re(2Z·v),  σ_y · Im(2Z·v) ),     σ_x, σ_y ∈ {+1, −1}
```

**Darstellung als komplexe Zahl mit Spiegelbit.** Mit `a` komplex und Spiegelbit `s`: `L(v) = a·v` (s = 0) bzw. `L(v) = a·conj(v)` (s = 1).

| (σ_x, σ_y) | Abbildung | a | Spiegelbit s |
|---|---|---|---|
| (+, +) | `2Z·v` | `2Z` | 0 |
| (+, −) | `conj(2Z·v)` | `conj(2Z)` | 1 |
| (−, +) | `−conj(2Z·v)` | `−conj(2Z)` | 1 |
| (−, −) | `−2Z·v` | `−2Z` | 0 |

`L` ist also **immer eine Ähnlichkeitsabbildung**: beide Singulärwerte sind `|2Z|`.

**Vorzeichen je Formel.** Sie gelten in Spiegelkonvention (y nach oben) und für den Referenzwert `Z_m = X + iY`, mit `sgn(0) = +1` (wie im Zweig `A ≥ 0` von `diffabs`):

| Formel | σ_x | σ_y | Kappe (Abstand zur Faltung) |
|---|---|---|---|
| Mandelbrot | + | + | – |
| Tricorn | + | − | – |
| Burning Ship | + | `−sgn(XY)` | `min(\|X\|, \|Y\|)` |
| Perpendicular Mandelbrot | + | `−sgn X` | `\|X\|` |
| Perpendicular Burning Ship | + | `−sgn Y` | `\|Y\|` |
| Herz | + | `sgn X` | `\|X\|` |
| Celtic | `sgn(X² − Y²)` | + | `\|\|X\| − \|Y\|\|/√2` |
| Buffalo | `sgn(X² − Y²)` | `−sgn(XY)` | `min(\|X\|, \|Y\|, \|\|X\| − \|Y\|\|/√2)` |
| Celtic Mandelbar | `sgn(X² − Y²)` | − | `\|\|X\| − \|Y\|\|/√2` |
| Perpendicular Celtic | `sgn(X² − Y²)` | `−sgn X` | `min(\|X\|, \|\|X\| − \|Y\|\|/√2)` |
| Burning Ship 3 | `sgn X` | `−sgn Y` | `min(\|X\|, \|Y\|)`; Basis `3Z²` statt `2Z` |
| Tricorn 3 | + | − | –; Basis `3Z²` |

**Woher die Kappen kommen:**

- `sgn(X + x) = sgn X` gilt sicher für `|x| ≤ |δz| < |X|`.
- `sgn(X² − Y²) = sgn(|X| − |Y|)` bleibt erhalten, solange `|x| + |y| ≤ √2·|δz| < ||X| − |Y||`.

**Der Rest:**

- Mit festen Vorzeichen ist der Rest **exakt** der quadratische Term mit derselben Vorzeichenregel, also `|N| = |δz|²`.
- Bei Burning Ship 3 sind es die Terme 2. und 3. Grades wie bei Multibrot 3.

**`B` (Faktor von `δc`)** ist beim Einzelschritt die Identität. Nach dem Verschmelzen ist es eine allgemeine reell-lineare Abbildung. Jede solche Abbildung von ℂ nach ℂ lässt sich schreiben als

```
B·w = p·w + q·conj(w)        (p, q komplex; größter Singulärwert |p| + |q|, kleinster ||p| − |q||)
```

### 2.2 Gültigkeitsradius

Einzelschritt am Index `m`:

```
R_lin = max{0, ε·|a| − |δc|_max/|a|}            (quadratisch; Grad 3: 2ε|Z|/(d−1) − |δc|_max/|a| wie bla.md)
R     = min{R_lin, κ · Kappe(Z_m)}               κ = ½
```

- **`R_lin`** ist dieselbe Formel wie für Mandelbrot ([herleitung/bla.md §1](../herleitung/bla.md)), weil `|a| = |2Z|` und `|N| = |δz|²`.
- **Mit Spiegelbit** gilt dieselbe Rechnung: die Gültigkeit hängt nur von Beträgen ab.
- **Die Kappe** garantiert, dass für alle `|δz| < R` die Vorzeichen fest bleiben. Ohne sie wäre der Sprung an der Faltung qualitativ falsch, nicht nur ungenau.
- **`κ = ½`** ist ein Sicherheitsfaktor gegen Rundung und Fehler der Referenz (vgl. [Q1]: „paranoia factor“). In E2 kostet er an Orten fern der Achse nichts, weil dort `R_lin` bindet.

### 2.3 Verschmelzen

`x` zuerst, dann `y`. `F_y` ist `conj` bei gesetztem Spiegelbit `s_y`, sonst die Identität.

```
a = a_y · F_y(a_x)                 s = s_x ⊕ s_y
p = a_y · F_y(p_x) + p_y           falls s_y = 0
q = a_y · F_y(q_x) + q_y
p = a_y · conj(q_x) + p_y          falls s_y = 1
q = a_y · conj(p_x) + q_y
R = max{0, min{R_x, (R_y − (|p_x| + |q_x|)·|δc|_max) / |a_x|}}
```

- Produkte von Ähnlichkeiten sind Ähnlichkeiten. Deshalb gilt `|A_x| = |a_x|` exakt, und die Merge-Regel aus [herleitung/bla.md §2](../herleitung/bla.md) überträgt sich unverändert. Für `B` zählt nur der größte Singulärwert.
- [Q1] gibt für allgemeine 2×2-Matrizen dieselbe Regel mit `inf|A|`/`sup|A|`. Unser Fall ist der Spezialfall `inf = sup`.

**Sprung im Pixel:**

```
δz ← a·F(δz) + p·δc + q·conj(δc)
```

- `p·δc + q·conj(δc)` kostet zwei komplexe Multiplikationen. Das sind eine mehr als bei Mandelbrot.
- Innenerkennung: `D ← a·F(D)`.
- Distanzschätzung (nur Potenzformeln) ist bei Betragsformeln nicht vorgesehen. Sie bleibt aus.

### 2.4 ε und Genauigkeit (ADR 004)

- **Dieselben Stufen wie bei Mandelbrot:**
  - GPU `dfexp+bla` mit ε = 2⁻³⁶;
  - CPU mit 2⁻⁴⁰;
  - „Schnell“ (`f32r+bla`) mit 2⁻²⁴.
- **E2 (Python, f64, Burning Ship bei Halbhöhe 2e-14):**
  - Der größte relative Sprungfehler liegt beim 1- bis 30-Fachen von ε. Mandelbrot liegt in derselben Messung beim 3- bis 5-Fachen.
  - Eingesparte Iterationen: 63 % bei ε = 2⁻²⁴, 41 % bei 2⁻³², 21 % bei 2⁻³⁶. Bei dieser flachen Tiefe ist das wenig, in großer Tiefe wächst es wie bei Mandelbrot (K5-Faustregel: Iterationen pro Pixel / 3000).
  - Pixel mit abweichender Iterationszahl, die nicht chaotisch sind (Verschiebung um 1e-6 Pixel ändert nichts): 84 bei 2⁻²⁴, 6 bei 2⁻³², 3 bei 2⁻³⁶, jeweils von 960. Das liegt in der Größenordnung von Mandelbrot.
- **Folgerung:** Die Stufen aus ADR 004 werden übernommen. Die Abnahme prüft das in der Tiefe gegen Hochpräzision.
- **Wichtig für die Prüfung:** Betragsformeln haben „präzisionschaotische“ Innenbereiche ([herleitung/perturbation-rebasing.md §5](../herleitung/perturbation-rebasing.md)). In E2 waren an zwei Orten über 95 % der Pixel chaotisch. Der Test muss diese Klasse getrennt zählen.

### 2.5 Grenzen

- **Referenz auf einer Achse:** Bleibt `Y_m = 0` für alle `m` (Antenne von Burning Ship, Minischiffe auf der reellen Achse), ist die Kappe 0. Es gibt dann **keine** Sprünge.
  - Das ist keine Schwäche des Verfahrens, sondern die Faltung selbst. Pixel ober- und unterhalb der Achse folgen verschiedenen Zweigen.
  - Achsennahe Ansichten bleiben auf V1-Tempo.
  - Eine abseits gelegte Referenz hilft kaum: ihr `|Y_m|` ist dann so groß wie die Pixelabweichungen, die Kappe bindet trotzdem.
- **Celtic-Familie:** nahe den Diagonalen `|X| = |Y|` gilt dasselbe.
- **Hybride** (Wechsel der Formel je Iteration, Ausbau aus Abschnitt 7): je Phase eine Tabelle [Q2].

### 2.6 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-core/src/types.rs` | `BlaEntry` + `q: CFexp`, `flip: bool`, mit Standardwerten 0 bzw. `false`; bestehende Tabellen bleiben gleich (Vertrag) |
| `fz-core/src/bla.rs` | `supports_bla` für die Betragsformeln; `single()` über `linear_step(formula, Z) -> (a, flip, kappe)` (neue Datei `bla_abs.rs` oder in `delta.rs` neben `Delta::jacobian`, siehe 1.9); `merge` mit `q`/Spiegelbit; `FastBla` mit `q`/Spiegelbit |
| `fz-core/src/render/deep.rs` | Sprung `a·F(δz) + p·δc + q·conj(δc)` |
| `fz-core/src/formula.rs` | Metadaten `bla: true` für die 12 Formeln |
| `fz-gpu/src/reference.rs` | `pack_bla` mit neuem Layout: Fe 48 Byte, Df 72 Byte (a, p, q, Exponenten, r², Spiegelbit) |
| `fz-gpu/src/codegen.rs`, `wgsl/deep_scaled.wgsl` | `HAS_BLA` für Betragsformeln, `BLE`-Variante, Sprungcode |
| `fz-engine/src/view.rs` | Leiter: Betragsformeln bekommen ab ≈ 5.000 Iterationen die BLA-Stufe |
| Doku | `herleitung/bla.md` §5 (neu: Betragsformeln), `spec/formeln.md` §5.1 |

- **Aufwand:** M.
- **Risiken:**
  - Genauigkeit an Faltungen (Gegenmittel: Kappe mit κ = ½, HP-Validierung);
  - kein Gewinn an Achsen (Grenze, siehe 2.5);
  - größere GPU-Tabellen (+50 %).
- **Abnahme:**
  1. **Einheitstest** wie `bla::tests::jumps_match_perturbation_steps` für alle 12 Formeln: Ein Sprung trifft die exakten Perturbationsschritte auf 2⁻²⁰ relativ (ε = 2⁻⁴⁰). Dazu ein Test mit einer Referenz, die eine Achse kreuzt: kein Sprung über die Faltung.
  2. **Validierung gegen Hochpräzision** (`tests/validate.rs`) für Burning Ship, Celtic, Buffalo und Perpendicular Burning Ship bei 1e30, 1e100 und 1e300 abseits der Achsen: 0 echte Fehler. Präzisionschaotische Pixel werden getrennt gezählt.
  3. **GPU gegen CPU** an denselben Orten: ≤ 0,05 % stabile Fehler (ADR 004).
  4. **Tempo:** Burning Ship bei 1e100 abseits der Achse, 720p, mit `max_iter ≥ 10⁶` mindestens 10× schneller als V1.

**Umsetzung (P5 Welle 2, 2026-12-06)** → [herleitung/bla.md §5](../herleitung/bla.md). Alle 11 nicht holomorphen Formeln der Familie (9 Betragsformeln, Tricorn, Tricorn 3; der Entwurf zählte 12) bekommen die BLA-Stufe; Linearteil `p·δc + q·conj(δc)` mit Spiegelbit, Gültigkeitsradius mit Faltungsabstand (κ = ½). Abnahme 1–3 erfüllt (Einheitstests, 0 echte Fehler gegen Hochpräzision inkl. der P6-Orte, GPU `dfexp+bla` ohne zusätzliche stabile Fehler auf RTX 3060 und AMD-iGPU). Abnahme 4: Burning Ship 2,9e76 mit 2,1·10⁶ Iterationen 1,2 s statt 18–32 s ohne BLA, „Der Vulkan“ 6e197 0,13 s statt 4,4–7,9 s (15–62×, [messungen/v2-bench.md](../messungen/v2-bench.md) §2).

## 3. Burning-Ship-Achsenfehler ab 1e320

### 3.1 Ursache

- **Wo die Information verloren geht:** `reference::compute` speichert jeden Orbitwert mit `hp::cfexp_from(x, y)`.
  - Der gemeinsame Exponent ist `e = max(ex, ey)`.
  - Die kleinere Komponente wird zu `ldexp(m, ey − e)`. Für `ey − e < −1074` (Grenze der f64-Subnormalen) ist das **0**: Vorzeichen und Betrag sind weg.
- **Betroffen** ist alles, was den Orbit aus `CFexp` liest:
  - CPU-Mixed-Pfad (`PreparedOrbit`);
  - BLA-Tabellen;
  - GPU-Upload. Das GPU-Format `ORB` hat zwar schon einen Exponenten je Komponente, die Information fehlt aber schon vorher.
- **Wann es schadet:**
  - Für holomorphe Formeln ist der Verlust harmlos: relativer Fehler ≤ 2⁻¹⁰⁷⁴ ≪ 2⁻⁵³.
  - Für Betragsformeln entscheiden Vorzeichen und Betrag der kleinen Komponente den Zweig von `diffabs(Y, y)`, sobald die Pixelabweichung `|y|` so klein ist wie `|Y|`. Das tritt genau in Tiefen ≥ 1e320 nahe einer Achse auf.
- **Die Pixel selbst** sind in Ordnung (eigene Herleitung):
  - Die CPU rechnet `Cx<FloatExp>` mit Exponent je Komponente.
  - Die GPU hält `δz = w·2^ep` mit gemeinsamem `ep`. Die kleine Komponente von `δz` geht dort unter 2⁻¹²⁶·|δz| verloren.
  - Für die quadratischen Betragsformeln ist das harmlos: `J` ist eine Ähnlichkeit (2.1), also wächst kein Fehler in eine Richtung stärker. Außerdem ist `|diffabs(Y, y) − diffabs(Y, 0)| ≤ 2|y| ≲ 2⁻¹²⁵|δz|`.
  - Winzige Referenzkomponenten fängt schon der langsame Weg je Komponente ab (`ZMIN_COMP`).

### 3.2 Lösung

- **Neuer Vertragstyp für Orbitwerte:**

  ```rust
  #[repr(C)]
  pub struct OrbitZ { pub re: f64, pub im: f64, pub exp_re: i32, pub exp_im: i32 }   // 24 Byte wie CFexp
  ```

  - `ReferenceOrbit::z: Vec<OrbitZ>`.
  - `hp::orbit_z_from(x, y)` setzt Mantisse und Exponent je Komponente ohne Angleichen, also ohne Unterlauf.
  - `CFexp` bleibt für `BlaEntry` und `ref_offset` unverändert.
- **Umwandlungen:**
  - `cx_fe(OrbitZ)` und `cx_f64(OrbitZ)` in `hp.rs`;
  - `fz-gpu/reference.rs`: `comp_f32(v, e)` bekommt den Exponenten je Komponente (das Format hat ihn schon);
  - `nucleus.rs`, `bla.rs` und die Tests lesen über diese Funktionen.
- **`max_log2`/`min_log2`:** das Maximum beider Komponenten, wie bisher.
- **Die BLA-Kappen aus 2.2** brauchen `|X|` und `|Y|` einzeln. Sie lesen ebenfalls `OrbitZ`.
- **Alternative** (nicht empfohlen): `CFexp` selbst auf zwei Exponenten umstellen. Das ginge ohne Speicherzuwachs (die 4 Byte Füllung werden genutzt), ändert aber auch BLA-Tabellen und Versätze ohne Nutzen.

### 3.3 Einbau, Aufwand, Risiken, Abnahme

- **Dateien:**
  - `fz-core/src/types.rs` (Vertrag);
  - `hp.rs`, `reference.rs`, `render/deep.rs` (`PreparedOrbit`), `bla.rs`, `nucleus.rs`;
  - `fz-gpu/src/reference.rs`;
  - Tests.
- **Aufwand:** S, aber er berührt jeden Verbraucher des Orbits. P4 baut dort gleichzeitig um. Deshalb ist das die **erste** Änderung der Welle 2, oder P4 übernimmt sie in seinem Umbau (Abschnitt 13).
- **Risiko:** gering.
- **Abnahme:**
  1. **Einheitstest:** `OrbitZ` aus `(1, 1e-400)` und `(−1e-400, 1)` behält Vorzeichen und Betrag. Ein Test dokumentiert den Verlust bei `cfexp_from`.
  2. **Regressionstest gegen Hochpräzision:** Burning Ship mit Referenz nahe der Achse, `|Im C| ≈ 1e-350`, Zoom 1e360. Vergleich Deep gegen direkte Hochpräzision (`validate.rs`). Vorher Fehler, nachher 0 echte Fehler.
  3. GPU gegen CPU am selben Ort: ≤ 0,05 % stabile Fehler.

## 4. Exponential Map für Videos

### 4.1 Abbildung

Ein Streifen hat `W` Spalten (Winkel) und Zeilen (logarithmischer Radius) um die Zielmitte `c₀` ([Q9], [Q10]):

```
θ_k = 2π·(k + ½)/W + θ₀                         Spalte k = 0 … W−1
r_j = r_oben · 2^(−(j + ½)/J)                    Zeile j, nach innen
c   = c₀ + r_j · e^{iθ_k}
J   = W · ln 2 / (2π)                            Zeilen je Oktave (quadratische Pixel)
```

- Die Abbildung ist konform: Jeder Streifenpixel ist lokal quadratisch mit dem Abstand `s_j = r_j·2π/W`.
- Eine Oktave (Zoomfaktor 2) hat `J` Zeilen.
- Die Prosa-Dokumentation von zoomasm [Q11] empfiehlt `W ≈ π · Bilddiagonale`. Dann kommt in der Bildecke etwa ein Streifenpixel auf ein Videopixel. Für 1080p sind das 6912 × 768 je Oktave, für 4K 12288 × 1360.
- Ein Videobild mit Zoom `Z` setzt sich aus den Oktaven `Z … Z + 16` zusammen. Die innersten liegen unter einem Pixel.

### 4.2 Vergleich mit den Schlüsselbildern (ADR 003)

Pixel je Oktave bei 1080p (16:9, Diagonale 2203 Pixel). „Abtastung“ = gerechnete Punkte je Videopixel, linear.

| Verfahren | Pixel je Oktave | Abtastung außen → innen | Verhältnis |
|---|---:|---|---:|
| Schlüsselbilder V1 (2× Auflösung) | 3840 × 2160 = 8,29 Mio. | 1–2 außen, 2–4 innen | 1,00 |
| **Ring-Schlüsselbilder** (4.4) | 6,61 Mio. | wie V1 | 0,80 |
| Exponential Map, `W = π·Diagonale` | 6912 × 768 = 5,31 Mio. | 1 (Ecke) → 2 (Rand oben/unten) → steigend zur Mitte | 0,64 |

- **Rechnung:** Exp-Map `(π·ln2/2)·Diag² = 1,09·Diag²`, Schlüsselbilder `4·w·h`.
- **Bei gleicher Mindestabtastung** (1 Punkt je Videopixel) spart die Exponential Map also das **≈ 1,57-Fache** gegenüber V1 und das ≈ 1,25-Fache gegenüber Ring-Schlüsselbildern.
- **ADR 003 schätzte „4–6×“.** Das hält der Rechnung nicht stand. Der Vergleich mit dem Einzelbild-Rechnen (15–60×) gilt für beide Verfahren.
- **Tempo je Pixel:** gleich, dieselben Kerne. Das Zusammensetzen liegt in derselben Kostenklasse (Mip-Abtastung).
- **Echte Vorteile der Exponential Map:**
  1. **Drehung während der Fahrt** kostet nichts: `θ₀` verschiebt sich je Bild. Schlüsselbilder müssten dafür ein Quadrat mit der Bilddiagonale als Seite abdecken, also +134 % Pixel.
  2. **Neuschnitt ohne Neurechnung:** Werden die Streifen gespeichert, lassen sich Tempo, Richtung (N3: vorwärts und rückwärts), Drehung und Länge ändern. Mit gespeicherten Schlüsselbildern ginge das auch, ohne Drehung.
  3. **Streifen-Export** für externe Werkzeuge.
- **Nachteile:**
  - neue Pixelabbildung in beiden Kernen;
  - Distanzschätzung und Relief brauchen eine Umrechnung je Radius;
  - mehr Code in Engine und Video.

### 4.3 Entscheidung (Vorschlag)

- **Ersetzen: nein.** Die Schlüsselbilder bleiben Standard.
- **Sofort (Welle 1, S): Ring-Schlüsselbilder.** Sie holen 80 % des Abstands zur Exponential Map ohne Kernänderung.
- **Exponential Map als zusätzlicher Modus** („Spiralfahrt / Streifen“), Welle 3, wenn der Nutzer Drehung oder Neuschnitt will. Das ist Nutzerentscheidung 15.1. Der Entwurf unten ist dafür vollständig.

### 4.4 Ring-Schlüsselbilder (Welle 1)

> **Umsetzung und Korrektur (Video-Paket V2, 2026-12-06):** Die Annahme unten, das Loch sei nie sichtbar, gilt nur, solange Schlüsselbild `j` das äußere Bild ist; als inneres Bild (Abschnitt `j − 1`) wird es ganz gezeigt. Umgesetzt ist deshalb ein Ring mit **gefüllten** Zwischenringen (Rohdaten der nächsten zwei tieferen Schlüsselbilder) und kleinem gerechneten Kern: 16–18 % weniger Pixel, außerhalb der gefüllten Ringe bitgleiche Videobilder, sonst PSNR 35–42 dB (Abtastrauschen, nicht 50 dB). Auf der GPU lohnt es sich erst ab 1080p (vorher kosten die zusätzlichen Durchgänge so viel, wie die Pixel sparen), dort 10–24 % schnellere Schlüsselbilder. Siehe [engine.md §18](../spec/engine.md), [v2-video-qa.md §1](../messungen/v2-video-qa.md).

- **Idee:** Den mittleren Bereich von Schlüsselbild `j` überdeckt beim Zusammensetzen immer Schlüsselbild `j + 1` (`fz_video::assemble`: mittlerer Anteil `2^(f−1)`, Rand über 10 % weich eingeblendet).
  - Pixel im Rechteck mit relativer Halbgröße `0,5·(1 − 0,1) = 0,45` sind deshalb nie sichtbar, abzüglich eines Rands von 4 Pixeln für den Mip-Filter.
  - Sie werden nicht gerechnet. Das sind 0,45² ≈ 20 % der Pixel.
  - Das letzte Schlüsselbild (das Ziel) wird ganz gerechnet.
- **Einbau ohne Kernänderung:** Das Schlüsselbild wird als **Ring aus vier Rechtecken** über die vorhandene Kachelung der Bildaufträge gerechnet (`fz-gpu::Tile`, Kacheln in `fz-engine/src/jobs.rs`).
  - `ImageJob` bekommt dafür optional eine Liste von Rechenrechtecken (additiv). Das Loch bleibt `PENDING`.
  - Die gemeinsame Farbstatistik kommt ohnehin aus der Farbvorschau (ADR 003) und ist nicht betroffen.
  - `fz-video/src/assemble.rs`: Die Mip-Stufen gewichten `PENDING` mit 0. Ein Test stellt sicher, dass kein sichtbares Videopixel aus dem Loch liest.
- **Abnahme:**
  - Videobilder gleich zu V1 (PSNR ≥ 50 dB über ein 4-s-Video).
  - Rechenzeit der Schlüsselbilder −15…−22 %.

### 4.5 Exponential Map: Kerne

- **Pixelabbildung als Auftragseigenschaft** (additiv):

  ```rust
  pub enum PixelMap {
      Raster,
      LogPolar { cols: u32, rows_per_octave: f64, top_log2: f64, theta0: f64, jitter_seed: u32 },
  }
  ```

  in `fz_core::frame::FrameSpec` (CPU) und `fz_gpu::FrameDesc` (GPU). `top_log2` ist `log2 r_oben` als reine Zahl, der Exponent kann jenseits von ±1022 liegen.
  P7 schlägt für Burning Ship eine „Ansichtsmatrix“ (Scherung) per ADR vor (entdecken-v2.md, Paket E-H). Kommt sie, trägt `PixelMap::Raster` die 2×2-Matrix; beide Änderungen gehören in dasselbe ADR.
- **GPU, `pixel_c` in `codegen.rs`:** eine dritte Variante neben f32/DF.

  ```
  L    = top_log2 − (row + ½ + jitter_r)/J
  e    = floor(L);  m = exp2(L − e)                   (m in [1, 2), f32)
  th   = 2π·(col + ½ + jitter_c)/W + theta0
  δc   = cf_norm(m·(cos th, sin th), e) − (C_ref − c₀)
  ```

  - Mit f32-`exp2`/`cos`/`sin` liegt der Lagefehler bei etwa 2⁻²³·r, also ≈ 1e-4 Streifenpixel bei W = 6912. Das reicht auch für `dfexp`.
  - Der Jitter ist ein Hash aus `(row, col, jitter_seed)` in [−½, ½). Er verhindert Moiré [Q11].
- **CPU:** `DeepContext::dc_fe`/`dc64` und der Standardweg mit derselben Abbildung.
- **Distanzschätzung:** Der Kern skaliert `D'` je Pixel mit `s_j` statt mit dem festen Abstand. `de` ist damit in Streifenpixeln. Das Zusammensetzen rechnet `de_out = de_strip · 2π·r_px / W` (eigene Herleitung; vgl. die Korrektur „DE scaling“ im KF-Changelog [Q12]).
- **Referenz:** die Zielmitte mit Präzision für die Endtiefe plus Reserve, wiederverwendet für alle Streifen (wie V1).
- **BLA-Tabelle:** `dc_max = |C_ref − c₀| + r_oben` je Streifen. Gebaut je Oktave, oder mit Reserve für 4 Oktaven.
- **Iterationen je Streifen:** `fz_video::plan::keyframe_iterations` je Oktave.
- **Kacheln:** 1080p-Streifen (5,3 Mio. Pixel) in einem Auftrag. 4K (16,7 Mio.) in Spaltenblöcken zu 1024.

### 4.6 Zusammensetzen

- **Ein Videobild** mit Zoom `Z_f` (log2) und Drehung `φ_f`. Für ein Videopixel mit Abstand `r_px` und Winkel `α` zur Mitte gilt:

  ```
  ρ = J·(Z_f − log2 r_px) + konst        (globale Zeile über alle Oktaven)
  κ = W·(α − φ_f)/(2π)  mod W
  ```

  - `−J·log2 r_px` und `W·α/2π` werden **einmal je Video** und Videopixel vorberechnet.
  - Je Bild kommen nur zwei Additionen dazu. Das ist billiger als die V1-Abtaststellen.
- **Filter:** Der Fußabdruck eines Videopixels im Streifen ist isotrop, `f = W/(2π·r_px)` Streifenpixel.
  - Mip-Stufe `log2 f`, trilinear, in linearem Licht wie V1.
  - Für `r_px < 1` (das Mittelpixel) gilt der Mittelwert der tiefsten verfügbaren Zeilen.
- **Speicher:** Ein gleitendes Fenster von 17 Oktaven, gefärbt als RGBA8 mit Mip-Stufen.
  - 1080p: 17 × 28 MB ≈ 480 MB.
  - 4K: 1,5 GB. Mit 12 Oktaven sind es 1,1 GB, weil die innersten unter 1/16 Pixel liegen.
  - Rohdaten braucht man nur, wenn sich die Farben mit der Zeit ändern sollen.
- **Vorwärts und rückwärts:** dieselben Streifen.
  - Rückwärts beginnt die Rechnung tief, wie die V1-Farbvorschau (tief → flach).
  - Optional speichert `*.fzstrip` (PNG mit Rohkanal) die Streifen für späteren Neuschnitt.
- **Ort:** `fz-video/src/expmap.rs` (neu), Auswahl im Video-Dialog (P1-Dateien, nach P1).

### 4.7 Farbstabilität

- **Wie ADR 003:** eine gemeinsame Statistik aus einer Farbvorschau, hier kleine Streifen (z. B. 864 × 96 je Oktave). Ein Rohwert hat in jedem Bild dieselbe Farbe.
- **Neu:** Effekte, die Nachbarn oder Distanz brauchen (Kanten, Relief und Leuchten aus P8), müssen in Videopixel umgerechnet werden.
  - Die Distanz siehe 4.5.
  - Der Gradient der glatten Iterationszahl im Streifen wird mit `2π·r_px/W` skaliert und um `α` gedreht. Die Abbildung ist konform.
  - Das ist ein Hinweis an P8.

### 4.8 Aufwand, Risiken, Abnahme

- **Aufwand:**
  - Ring-Schlüsselbilder: S.
  - Exponential Map: L, nämlich Kerne (M), Engine-Auftrag (S), Zusammensetzen mit Drehung, Rückwärtslauf und Speicher (M), Dialog (S).
- **Risiken:**
  - Aliasing nahe der Mitte (Gegenmittel: Mip-Filter, Jitter);
  - Speicher bei 4K;
  - Pflege zweier Videowege.
- **Abnahme (Exponential Map):**
  - Gleiche Fahrt ohne Drehung wie mit Schlüsselbildern: PSNR ≥ 38 dB im Mittel; kein Bild mit sichtbaren Ringen (YDIF-Test aus ADR 003).
  - Rechenzeit je Oktave ≤ 0,7× der V1-Schlüsselbilder.
  - Drehung 1 Umdrehung je 10 s ohne Mehrkosten.
  - Vorwärts und rückwärts aus denselben Streifen.

## 5. Stripe-Färbung mit BLA (K6)

### 5.1 Formel

**Stripe Average nach Härkönen** ([Q13], über die Darstellung in Wikibooks):

```
t(z)   = ½ + ½·sin(s·arg z)                    (s = Streifendichte)
A_n    = Mittel von t(z_k) über k = k₀+1 … n   (die ersten Iterationen auslassen)
A      = d·A_n + (1 − d)·A_{n−1}               (d = Glättungsanteil, wie frac)
```

Härkönen gibt zusätzlich eine kubische Variante (Catmull-Rom über `A_n … A_{n−3}`).

**Problem in der Tiefe (eigene Herleitung):**

- Bei `n ≈ 10⁶` folgen benachbarte Pixel fast die ganze Zeit derselben Referenz. Ihr `t(z_k)` ist bis kurz vor der Flucht praktisch gleich.
- Die Unterschiede des Mittels über alle Iterationen schrumpfen deshalb wie `K/n`, wobei `K` die Länge des Auslaufs ist (≈ 2.000 laut K5).
- Das Muster verblasst.

**Abhilfe:** ein **gleitender Mittelwert** (exponentiell gewichtet), der die letzten etwa `1/α` Iterationen zählt:

```
S_n = (1 − α)·S_{n−1} + α·t(z_n),       α = 2^-k  (Standard k = 6, also ≈ 64 Iterationen)
S_{n−1} = (S_n − α·t(z_n)) / (1 − α)     (für die Glättung, ohne zweiten Speicher)
```

- **Modi:** „Gleitend“ (Standard, alle Tiefen) und „Klassisch“ (Mittel über alle Iterationen, für flache Ansichten und den Standardweg).
- **Kein `atan2`:** Für ganzzahliges `s` (1–16) ist `sin(s·arg z) = Im((z/|z|)^s)`, mit Quadrieren und einer Wurzel. Das ist auf der GPU billiger als `atan2` plus `sin`. Nicht ganzzahliges `s` erzeugt ohnehin eine Naht an der negativen reellen Achse, deshalb nur ganzzahlige Werte.

### 5.2 Stripe-Summen über BLA-Sprünge (eigene Herleitung)

- **Näherung im Sprung:** Für einen gültigen Sprung gilt `|δz_k| ≲ ε|Z_k|`. Daraus folgt `|arg(Z_k + δz_k) − arg Z_k| ≲ ε`, also `|t(Z_k + δz_k) − t(Z_k)| ≤ s·ε/2`.
  - Im Sprung darf deshalb `t(Z_k)` der **Referenz** stehen.
  - Der Fehler im Mittel ist ≤ `s·ε`, bei ε ≤ 2⁻²⁴ also unsichtbar.
- **Je BLA-Knoten** (Ebene, Start `m`, Länge `l`) eine Zahl:

  ```
  klassisch: T = Σ_{j=1..l} t(Z_{m+j})                     Verschmelzen: T = T_x + T_y
  gleitend:  T = Σ_{j=1..l} α(1−α)^{l−j} t(Z_{m+j})        Verschmelzen: T = (1−α)^{l_y}·T_x + T_y
  ```

- **Im Pixel bei einem Sprung:**
  - klassisch: `summe += T` (die Anzahl ist ohnehin `n`);
  - gleitend: `S ← (1−α)^l·S + T`. `(1−α)^l` steht als Zahl je Ebene im Uniform.
- **Bei Einzelschritten:** `t(z)` aus dem vollen Wert, der ohnehin gebildet wird.
- **Die Tabelle hängt von `s` und `α` ab.** Sie bekommt einen eigenen Stripe-Teil, und zwar nur, wenn Stripe aktiv ist.
  - `refs.rs` erweitert den Schlüssel um `(s, α)`.
  - Der Bau kostet O(Orbitlänge), etwa so viel wie die BLA-Tabelle.

### 5.3 Rohdaten und Zustand

- **`RawPixel` bleibt 16 Byte.** Neu ist ein **optionaler Zusatzkanal**:

  ```rust
  #[repr(C)] pub struct RawAux { pub stripe: f32, pub extra: f32 }   // 8 Byte, CPU = GPU
  ```

  - Er wird nur bei Bedarf gerechnet und gepuffert (`FrameDesc::want_aux`, `RawImage::aux: Option<Vec<RawAux>>`).
  - Das hält die 16 Byte für alle anderen Wege und spart 50 % Bandbreite, wenn Stripe aus ist.
  - `extra` ist für den Index des kleinsten `|z_n|` vorgesehen (Periode bzw. Strukturkarte von P7, 1.8).
- **Pixelzustand:** +4 Byte (`S` bzw. Summe). `t(z_n)` beim Entkommen ergibt sich aus dem letzten `z`.
- **Ausgabe:** `aux.stripe = d·S_n + (1−d)·S_{n−1}` in [0, 1]. Für Innenpixel 0.
- **Ändert man `s` oder `α`,** muss neu gerechnet werden: Rohdaten nur der Pixel, Referenz und BLA-Grundtabelle bleiben. Farben, Dichte und Mischung lassen sich live ändern.

### 5.4 Färbung

- **Vorschlag für `spec/faerbung.md`** (Umsetzung in `fz-color/src/shade.rs` und `fz-gpu/src/wgsl/color.wgsl`; P8 hat die Färbung V2 im Kern umgesetzt und führt Stripe als offenen Punkt O7):
  - `t_stripe = stripe · stripe_density + stripe_offset`;
  - Mischen mit dem Iterationswert: `t = (1 − w)·t_iter + w·t_stripe`, Gewicht `w` (0 = aus);
  - oder als Helligkeit: `Farbe · (1 − w + w·stripe)`.
- **Spiegelung CPU = GPU:** wie bei allen Färbeschritten (±1 je Kanal).

### 5.5 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-core/src/types.rs` | `RawAux`, `RawImage::aux` (additiv) |
| `fz-core/src/bla.rs` | Stripe-Teil der Tabelle (eigene Struktur `StripeTable`, gleiche Ebenen) |
| `fz-core/src/render/deep.rs`, `standard.rs` | `S` führen, Ausgabe |
| `fz-gpu/src/codegen.rs`, `wgsl/deep_scaled.wgsl`, `standard.wgsl`, `job.rs`, `reference.rs` | Merkmal `STRIPE`, Zustand, Aux-Puffer, Tabelle |
| `fz-engine` | `want_aux`, Weitergabe an Färbung und Export |
| `fz-color`, `color.wgsl` | Stripe-Mischung (nach P8) |
| `fz-app` | Bedienelemente (nach P1/P8) |

- **Aufwand:** M.
- **Risiken:**
  - Abstimmung mit P8, das die Färbung umbaut;
  - zusätzlicher Zustand;
  - die Bildwirkung des gleitenden Mittels ist Geschmackssache (Gegenmittel: beide Modi);
  - **Patentfrage:** Stripe Average mittelt `sin(s·arg z_k)` über alle Iterationen. Das ist nicht die ausgeschlossene Feldlinien- bzw. Endwinkel-Färbung, aber ebenfalls winkelbasiert. Ob die Everest-Patente (US 7,805,481 / 8,484,264, nur USA, Ablauf 2027/2029, Ansprüche ungeprüft, [K4 §9.4](../messungen/k4-lizenzen.md)) das berühren, ist offen. Relevant nur bei Verkauf in den USA vor 2029 (Entscheidung 15.9).
- **Abnahme:**
  1. BLA ein gegen aus (CPU, ε = 2⁻⁴⁰) an 1e30, 1e100 und 1e300: mittleres `|Δ stripe| < 1e-3`, größtes `< 1e-2`, ohne chaotische Pixel.
  2. GPU gegen CPU ±1 je Kanal nach dem Färben.
  3. Eine Änderung der Farbparameter rechnet nicht neu.
  4. Bei einer tiefen Ansicht (1e300) liefert „gleitend“ ein sichtbares Muster: Streuung von `stripe` über das Bild > 0,1. „Klassisch“ wird als blass dokumentiert.

**Umsetzung (P5 Welle 2, 2026-12-06)** → [herleitung/stripe.md](../herleitung/stripe.md), [spec/faerbung.md](../spec/faerbung.md) §3.8. Abweichungen vom Entwurf:

- Präfixsummen je Orbitindex statt Summen je BLA-Knoten (unabhängig von ε und Tabelle; auf der GPU als `f32` im Orbit-Eintrag, kein neuer Speicherpuffer im Iterationskernel).
- Standard `k = 4` statt 6 (in der Tiefe mehr Kontrast: Streuung 0,081 statt 0,048 bei 1e97); das absolute Ziel „Streuung > 0,1“ hängt vom Ort ab, geprüft wird „gleitend ≥ 3 × klassisch und > 0,05“.
- Rohwert im Zusatzkanal `RawAux` (8 Byte, Bindung 8 nur für Stripe-Kernel), Färbung über Bindung 9; Gewicht, Mischung, Farbdichte und Phase ohne Neurechnung, Streifenzahl und Mittelung rechnen neu.
- Abnahme 1–3 erfüllt (mittleres `|Δ|` ≤ 1,7·10⁻⁶, größtes ≤ 1,3·10⁻³; Färbung GPU = CPU mit denselben Kippstellen wie ohne Stripe). **Patente:** Bewertung in herleitung/stripe.md §5; vor einer Veröffentlichung fachkundig prüfen lassen (Nutzerentscheidung).

## 6. Entdecken Stufe 2: MAP-Elites-Galerie

> **Umgesetzt am 2026-12-06** (Entdecken Welle 2, P5-3): `fz-app/src/discover/vielfalt.rs`, `vielfalt_ui.rs`; QA
> [messungen/v2-entdecken2-qa.md](../messungen/v2-entdecken2-qa.md). Abweichungen: Tiefenklassen relativ zum Start (bis ×10³,
> ×10³–10¹⁰, ×10¹⁰–10²⁵, darüber; mit absoluten Klassen bliebe meist eine Spalte), höchstens Start + 60 statt 40 Dekaden,
> Budget in der Galerie einstellbar (Standard 60 s / 150 Bilder), Drehsymmetrie als Spitze gegen die Nachbarwinkel
> ([herleitung/entdecken-misiurewicz-ziele.md](../herleitung/entdecken-misiurewicz-ziele.md) §8), Rohdaten je Elite in halber
> Größe (213 × 120) zum Umfärben. Rechtsklick zeigt die Varianten eines Felds; der Stern speichert unter „Meine Fundorte“.

**Arbeitsteilung mit P7:** P7 ([entdecken-v2.md §3.9–3.10](entdecken-v2.md)) legt fest, **wonach** gesucht wird: Merkmalsachsen, Gütemaß, Navigationswerkzeuge als Mutationen. Dieser Abschnitt entwirft den **Algorithmus**, das Archiv, den Hintergrundbetrieb, die Grenzen und die Galerie.

### 6.1 Verfahren

**MAP-Elites** [Q14] hält ein Archiv aus Zellen über frei gewählte Merkmale. Jede Zelle bewahrt die beste Lösung („Elite“).

**Ablauf:**

1. Start mit einigen Lösungen aus der aktuellen Ansicht.
2. Wiederholen:
   - eine besetzte Zelle zufällig wählen;
   - ihre Elite verändern;
   - Qualität und Merkmale bewerten;
   - einsortieren, wenn die Zelle leer ist oder die neue Lösung besser.

Ergebnis ist eine Galerie, die **verschieden** und **gut** zugleich ist. Das passt zu A1 besser als eine Bestenliste: Stufe 1 liefert nur „die 6 besten Stellen in der Nähe“.

- **Archivgröße:** Die Merkmalsachsen von P7 ergeben 5 × 6 × 4 × 4 = 480 Zellen. Für 4 Achsen genügt ein festes, dünn besetztes Gitter (`HashMap<Zelle, Elite>`).
- **CVT-MAP-Elites** [Q15] lohnt erst bei mehr Achsen oder stetigen Merkmalen. Das ist Ausbau.
- Anwendungen auf Bilder gibt es ([Q16], Innovation Engines), auf Fraktale nicht.

### 6.2 Lösung, Mutationen, Bewertung

- **Lösung:** ein `Location`, also Mitte, Zoom, Drehung, `max_iter` automatisch. Formel und Julia-Parameter bleiben die der Ansicht. Das Mutieren der Formel ist Stufe 4 („Formel-Mutator“, nicht hier).
- **Mutationen:** Das sind die Navigationswerkzeuge von P7, weil zufällige Koordinaten in der Tiefe fast nur Rauschen oder Leere finden.
  - **Stufe 1** (ohne P7-Werkzeuge, sofort baubar):

    | Operator | Wirkung | p |
    |---|---|---|
    | Hinein | Ziel aus der Kachelbewertung der Elite (Kachel nach Punktzahl gewichtet, Lage in der Kachel zufällig), Zoom × 2^U(1, 3) | 0,45 |
    | Minibrot | Ball-Periode nahe einem zufälligen guten Kachelpunkt. Mit Perturbations-Newton (Abschnitt 11) zum Kern, dann Zoom auf Minibrot-Größe × U(0,2, 3); das schließt die Umgebung der eingebetteten Julia-Menge ein [Q19]. Nur Mandelbrot und Multibrot. | 0,3 |
    | Seitwärts | Verschiebung um 0,2–0,6 Bildbreiten, gleicher Zoom | 0,15 |
    | Heraus | Zoom ÷ 2^U(1, 3) | 0,1 |

  - **Stufe 2:** Sobald P7 sie liefert (Pakete E-B, E-C, E-D), kommen „Formstufe k“, „zur Spirale“ und „Morph-Schritt“ dazu, mit gleichen Anteilen aus „Hinein“ und „Minibrot“.
  - Die Mutation „Farbphase und Verlauf“ aus P7 gehört nicht ins Archiv. Die Galerie färbt mit der aktuellen Färbung.
- **Bewertung:** Vorschau in **240p** (426 × 240, wie bei P7) über `Engine::submit_image_ext` (Priorität `Thumbnail`, `want_raw`).
  - **Qualität:** der Gesamtwert aus P7 §3.9 (Modul `discover/metrics.rs`, P7-Paket E-E).
  - Bis E-E fertig ist, gilt das Mittel der besten 30 % von `discover::tile_scores`.
  - Abzüge: `APPROX`-Pixel > 1 % ergibt × 0,5; Innenanteil > 97 % oder Wert < 0,05 gilt als leer.
- **Merkmale:** die Achsen von P7 §3.10.
  - Strukturtyp: Minibrot, Spirale, Julia-Form, Filament, Beckengrenze;
  - Symmetrieordnung `m` ∈ {1, 2, 3, 4, 6, 8};
  - Dimension in 4 Klassen von 1,2 bis 1,8;
  - Tiefe in 4 Klassen.
  - Woher sie kommen:
    - Strukturtyp aus dem Strukturfinder (E-C), solange er fehlt aus der Mutation selbst („Minibrot“ → Minibrot, sonst über Innenanteil und Unruhe grob geschätzt);
    - Symmetrie und Dimension aus `metrics.rs`;
    - Tiefe aus dem Zoom.

### 6.3 Budget und Grenzen

- **Ein Lauf:** höchstens **60 s** oder **150 Bewertungen**, abbrechbar. Er läuft als Hintergrundauftrag im Auftragskasten (N15).
- **Weitersuchen** setzt das Archiv fort. „Neu“ startet bei der aktuellen Ansicht.
- **Referenzen:**
  - Kinder nutzen die Referenz der Elite, solange `check_reuse` sie annimmt. Bei „Hinein“ mit Faktor ≤ 4 ist das der Normalfall.
  - Die Minibrot-Mutation rechnet die Kern-Referenz ohnehin (Abschnitt 11).
  - Bewertungen mit einer Referenzschätzung über 2 s (`refs::estimate_seconds`) werden übersprungen. Das verhindert Hänger in großer Tiefe.
- **Tiefe:** höchstens Startzoom + 40 Dekaden je Lauf; `max_iter` bis 200.000 für Vorschaubilder.
- **Rechenleistung:** Bewertungen haben die Priorität `Thumbnail`. Die interaktive Ansicht geht immer vor. Ein 240p-Bild auf der GPU dauert flach 2–30 ms, bei 1e100 etwa 80 ms.
- **CPU:** Die Bewertung der Maße läuft parallel zur nächsten GPU-Bewertung (rayon).
- **Erwartung:** 150 Bewertungen in 20–60 s.

### 6.4 Oberfläche

- **Knopf „Vielfalt“** neben „Entdecken“, im Menü unter „Entdecken → Vielfalt-Galerie“.
- **Ansicht:** Das Archiv hat 4 Achsen, gezeigt wird eine Projektion.
  - Gitter **Strukturtyp (Zeilen) × Tiefe (Spalten)**, also 5 × 4 = 20 Felder, je Feld die beste Elite über die übrigen Achsen.
  - Darüber zwei Filter: Symmetrie (alle, 2, 3, 4, 6, 8) und Dimension (alle, 4 Klassen).
  - Leere Felder grau, Fortschrittsbalken (N6).
- **Feld:**
  - Mausüber zeigt Zoom, Wert, Symmetrie, Dimension und Weg (z. B. „Hinein ×8 → Minibrot“).
  - Klick fliegt hin (Animation wie bei „Zum nächsten Minibrot“).
  - Stern = „Merken“ (Lesezeichen).
  - Rechtsklick zeigt alle Eliten dieses Felds (die Varianten über Symmetrie und Dimension).
- **Färbung der Vorschaubilder** mit der aktuellen Färbung aus den Rohdaten. Umfärben ohne Neurechnung.
- **Speicher:** Höchstens 150 Eliten × 426 × 240 × 16 Byte ≈ 245 MB Rohdaten wären zu viel. Gehalten werden für jede Elite die Rohdaten in 160 × 90 (35 MB) und das 240p-Farbbild.

### 6.5 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-app/src/discover/vielfalt.rs` (neu; vor dem Umbau durch P7 E-E: `fz-app/src/qd.rs`) | Archiv, Mutationen, Projektion, Ablauf, Zufall (`fz_color::presets::SplitMix`) |
| `fz-app/src/discover/vielfalt_ui.rs` (neu) | Galerie, Filter, Bedienung |
| `fz-app/src/discover/metrics.rs` (P7 E-E) | nur lesen: Gütemaß und Merkmale |
| `fz-app` Menü und Werkzeugleiste | Einhängen (P1-Dateien, nach P1) |
| `fz-engine` | keine API-Änderung nötig (`submit_image_ext`). Für „Minibrot“ der Perturbations-Newton aus Abschnitt 11. |

- **Aufwand:** M.
- **Risiken:**
  - Merkmale und Gewichte sind Geschmackssache. Gegenmittel: Konstanten an einer Stelle, Skript-Test mit Bildschirmfotos.
  - Abhängigkeit von P7 (Maße, Strukturfinder). Gegenmittel: Stufe 1 mit den V1-Maßen.
- **Abnahme:**
  1. Lauf von 60 s am Seepferdchen (1e6) und an Burning Ship (1e10): ≥ 50 % der 20 Projektionsfelder gefüllt, keine zwei Eliten mit gleichem Bild.
  2. Die Oberfläche bleibt bei 60 Bildern/s. Abbruch wirkt nach < 200 ms.
  3. Abnahme A1 der Roadmap: Ein Testnutzer findet in 10 Minuten mindestens drei Stellen, die er speichern möchte.
  4. Einheitstests: Einsortieren, Merkmalsklassen, deterministisch bei festem Startwert.

## 7. Formel-Baukasten (Expertenmodus)

### 7.1 Umfang in Klassen

| Klasse | Inhalt | Weg | BLA |
|---|---|---|---|
| **P** (polynomial) | `+ − ·`, ganzzahlige Potenzen ≤ 8, `z`, `c`, `conj`, komponentenweise Beträge `absre`/`absim`/`absc`, reelle Parameter `p1…p4`, Konstanten | **Deep:** Referenz in Festkomma (`fz-num`), Perturbation automatisch hergeleitet, GPU über die vorhandene IR | holomorph: generische BLA (7.4); Beträge: nur, wenn die Jacobi-Matrix eine Ähnlichkeit ist (Test 7.4), sonst ohne |
| **R** (rational) | zusätzlich `/` | Standardweg (f32 GPU, f64 CPU). Deep, sobald P4 eine Festkomma-Division bereitstellt (Herleitung bei P2) | – |
| **T** (transzendent) | zusätzlich `exp`, `log`, `sin`, `cos`, `sinh`, `cosh`, `tan`, `pow` mit reellem Exponenten | Standardweg. Deep nach P2/P4 („tiefzoom-alle-formeln“) | – |

- Klasse P deckt alle 15 heutigen Deep-Formeln ab. Die Abnahme prüft, dass der Baukasten sie nachbildet.
- **Ausbau: Hybride.** Eine Folge von Formeln je Iteration, etwa „A, A, B“ [Q2]. Das braucht je Phase eine BLA-Tabelle. Nicht in der ersten Stufe.

### 7.2 Sprache und Parser

```
formel     := zuweisung { ";" zuweisung }            # letzte Zuweisung an z ist der Schritt
zuweisung  := name "=" ausdruck                       # Zwischengrößen erlaubt: "w = z^2; z = w*w + c"
ausdruck   := term { ("+" | "-") term }
term       := faktor { ("*" | "/") faktor }
faktor     := ["-"] potenz
potenz     := atom [ "^" (ganzzahl | atom) ]
atom       := zahl | "i" | "z" | "c" | "p1".."p4" | name | funktion "(" ausdruck ")" | "(" ausdruck ")"
funktion   := conj | re | im | absre | absim | absc | abs | sqr | exp | log | sin | cos | sinh | cosh | tan
```

- **Beispiele:**
  - Burning Ship in der Programm-Konvention: `z = conj(absc(z))^2 + c`.
  - Celtic: `w = z^2; z = absre(w) + c`.
- **Parser:** ein eigener rekursiver Abstieg mit Pratt-Vorrang, etwa 400 Zeilen. Es kommt **keine neue Abhängigkeit** dazu.
  - Rust-Crates wie `meval` (MIT/Unlicense) oder `fasteval` (MIT) rechnen nur in f64 und passen nicht zur IR.
  - `evalexpr` steht seit Version 12 unter **AGPL** und ist damit ausgeschlossen (crates.io, abgefragt 2026-12-04).
- **Sicherheit:** Der Text wird nie als Code ausgeführt. In den WGSL-Text kommen nur Zahlen und Bezeichner, die das Programm selbst erzeugt.
  - Grenzen: höchstens 256 Knoten, Verschachtelung ≤ 32, Potenz ≤ 8 (Deep) bzw. ≤ 16 (Standard).
  - Zahlen müssen endlich sein. Alles prüft eine Positivliste.
  - Fehler erscheinen auf Deutsch mit Position, z. B. „Spalte 14: unbekannte Funktion ‚sni‘ – meinten Sie ‚sin‘?“.
  - Ein Fuzz-Test füttert 10⁵ Zufallseingaben ohne Absturz.
- **Startwert und Flucht:**
  - Kritischer Punkt `z₀`: automatisch 0, wenn `∂f/∂z(0) = 0` symbolisch gilt, sonst vom Nutzer anzugeben.
  - Fluchtradius: Standard 2, bei höherem Grad 10.
  - Glättung: führender Grad `d` in `z`.
  - Julia-Modus wie bei den eingebauten Formeln.

### 7.3 Automatische Perturbation

**Regeln aus [Q17] („Perturbation algebra“).** Jeder Knoten liefert ein Paar `(B, P)`: `B` = Wert an der Referenz, `P` = Differenz zur Pixelbahn, `W = B + P`.

| Knoten | P |
|---|---|
| Konstante, Parameter | 0 |
| `z`, `c` | `δz`, `δc` (Julia: `P(c) = 0`) |
| `f ± g` | `P(f) ± P(g)` |
| `f · g` | `P(f)·W(g) + B(f)·P(g)` |
| `f^n` | `P(f)·Σ_{k=0}^{n−1} W(f)^k·B(f)^{n−1−k}`, für kleine n ausmultipliziert, sonst Horner wie bei Multibrot |
| `conj f`, `re f`, `im f` | `conj P(f)`, `re P(f)`, `im P(f)` |
| `absre f` | `(diffabs(Re B, Re P), Im P)` (entsprechend `absim`, `absc`) |
| `1/f` (Klasse R) | `−P(f) / (B(f)·W(f))` |
| `exp f` (Klasse T) | `2·sinh(P/2)·exp((W + B)/2)` |
| `sin f` (Klasse T) | `2·sin(P/2)·cos((W + B)/2)` |

- **Umsetzung:** Die Regeln laufen bottom-up über den AST, wie Vorwärts-Automatik-Differentiation. Ein Computeralgebra-System ist nicht nötig.
- **Ausgabe:** Ausdrücke über die reellen Blätter `X, Y, x, y, a, b`. Das ist genau die Schnittstelle von `fz_gpu::ir::Expr` (add, sub, mul, neg, abs, diffabs, Konstante).
  - Klasse P braucht **keine neuen IR-Knoten**.
  - Die Grade für die umskalierten Modi (f32r, dfexp) rechnet die IR selbst.
  - Polynome bis Grad 8 brauchen Skalenfaktoren bis `SC8`. Heute gibt es `SC1…SC4`. Die Erweiterung gehört in `deep_scaled.wgsl`, vermutlich ändert P4 das ohnehin.
- **Für Klasse R und T** werden neue Knoten nötig (Div, Exp, Sin, …, dazu `expm1`/`log1p`-Reihen für kleine Argumente, die WGSL nicht hat). Sie kommen, wenn P4 sie für die eingebauten Formeln einführt. Der Baukasten nutzt dann dieselben Knoten.
- **Auslöschung:** Die Regeln schreiben jede Differenz als „kleines `P` × beschränkter Faktor“. Es gelten dieselben Bedingungen wie in [herleitung/perturbation-rebasing.md §1](../herleitung/perturbation-rebasing.md).
- **Prüfung je Formel beim Übernehmen:** Der Baukasten vergleicht die Delta-Formel mit der Differenz zweier direkter Auswertungen in Hochpräzision (dashu, 512 Bit) an 64 Zufallspunkten und für `|δz|` von 1e-3 bis 1e-300. Abweichung > 2⁻⁴⁰ relativ wird als Fehler gemeldet. So fällt ein fehlerhafter Regelzweig sofort auf.

### 7.4 Generische BLA (holomorphe Polynome)

Für `z' = f(z, c)` mit `f` holomorph (eigene Herleitung, verallgemeinert [herleitung/bla.md §1](../herleitung/bla.md)):

```
A = ∂f/∂z(Z_m, C),  B = ∂f/∂c(Z_m, C)                         (Vorwärts-AD auf dem AST, floatexp)
Rest ≈ ½|f_zz||δz|² + |f_zc||δz||δc| + ½|f_cc||δc|²
R = max{0, min( 2ε|A|/|f_zz| ,  (6ε|A|/|f_zzz|)^{1/2} ) − |B|·|δc|_max/|A|}
```

- Für `z^d + c` ergibt das `2ε|Z|/(d−1)` wie bisher.
- Die Wurzel mit `f_zzz` schützt dort, wo `f_zz` zufällig klein ist.
- Mischterme mit `c`, also Formeln wie `c·z²`, verkleinern `R` um den Anteil von `|δc|`. Die Engine prüft das mit dem Einheitstest `jumps_match_perturbation_steps` für jede neue Formel beim Übernehmen.
- **Beträge:** Bei Formeln mit Beträgen wertet der Baukasten die Jacobi-Matrix symbolisch an zufälligen Punkten aus.
  - Ist sie überall eine Ähnlichkeit (Test: `J·Jᵀ = σ²·I` bis auf Rundung), gilt die BLA aus Abschnitt 2. Die Kappen kommen aus den Argumenten der `abs`-Knoten: `Kappe = min_k |u_k(Z)|/L_k`, wobei `L_k` eine Lipschitz-Schranke von `P(u_k)` ist.
  - Sonst gibt es keine BLA.

### 7.5 Referenz in Hochpräzision

- **Bytecode-Interpreter über `fz_num::Fixed`:** Register, Operationen `add`, `sub`, `mul_mag`/`sqr_mag`, `make_abs`, `negate`, `mul_small`.
  - Klasse P braucht keine Division.
  - Kosten: etwa das 1,5- bis 3-Fache des handoptimierten `quad_orbit`, weil V3 mit 3 Quadraten fehlt.
- **Mehrere Threads:** Unabhängige Produkte einer Iteration laufen parallel, wenn es mehr als 2 gibt (wie `quad_orbit_mt`, aber aus dem Abhängigkeitsgraphen). Gilt ab der Schwelle aus Abschnitt 9.
- **Ball-Periode und Newton:** Für holomorphe Formeln mit `f_c ≠ 0` gilt die Ableitung nach `c` über Vorwärts-AD. Damit laufen Periodensuche und Newton generisch.

### 7.6 Einbau, Speicherung, Oberfläche

- **Neue Crate `fz-formula`:** Parser, AST, Klassen, Regeln (B, P), AD, Bytecode, Absenkung in `fz_gpu::ir::Expr`, Selbstprüfung.
  - Abhängigkeiten: `fz-num`, dashu (Prüfung), `fz-gpu` (nur die IR).
  - Ein eigenes Crate vermeidet Konflikte mit `fz-core`.
- **`FormulaId::Custom(u16)`** plus Register `Arc<CustomFormula>` (Text, Parameter, Klasse, Hash).
  - **Vertragsänderung** (`formula.rs`, alle `match` über `FormulaId`). Deshalb erst **nach P4**.
  - `KernelKey` bekommt den Hash.
- **GPU:** Delta-Funktionen aus der IR wie heute (`ir::delta_fn`). Der Shader wird im Hintergrund übersetzt (FXC 1–3 s). Vor dem Pipeline-Bau prüft naga, das über wgpu schon da ist. Bei einem Fehler erscheint eine Meldung, und die CPU rechnet weiter.
- **CPU:** Delta-Auswertung über den Bytecode in f64 bzw. floatexp. Das ist langsamer als die statischen `Delta`-Typen, aber korrekt. Mit SIMD (Abschnitt 10) halb so schnell wie eingebaut.
- **Speicherung:**
  - `LocationDto` bekommt ein optionales `custom_formula: { text, params }` (additiv). Orte-Dateien und PNG-Metadaten tragen den Text.
  - Beim Laden wird neu geparst. Ist der Text ungültig, erscheint eine Meldung und die Standardansicht.
- **Oberfläche „Expertenmodus“:**
  - Editor mit Syntaxfärbung und Fehlermarke;
  - Anzeige der Klasse („tief zoombar ✓ / nur bis 10¹³“);
  - Vorschaubild 320 × 180 live, Schieberegler `p1…p4`, Vorlagen (die 15 Deep-Formeln als Text);
  - „Übernehmen“ und „Als Formel speichern“.

### 7.7 Aufwand, Risiken, Abnahme

- **Aufwand:** L. Parser und Regeln M, BLA/AD S, Bytecode-Referenz S, Einbau in Engine und GPU M, Oberfläche M.
- **Risiken:**
  - Umfang;
  - Vertragsänderung `FormulaId`;
  - schlecht konditionierte Nutzerformeln, die in der Tiefe falsch rechnen (Gegenmittel: Selbstprüfung 7.3, Klasse P zuerst, „nur Standardweg“ als sicherer Rückfall).
- **Abnahme:**
  1. Alle 15 Deep-Formeln als Baukasten-Text: CPU-Rohbilder an 1e30 und 1e300 mit ≤ 0,05 % Abweichung zu den eingebauten Formeln. Die GPU-Kernel übersetzen.
  2. 5 neue Polynome (z. B. `z^3 + p1·z + c`, `conj(z)^2·z + c`) gegen Hochpräzision: 0 echte Fehler bei 1e30 und 1e100.
  3. Fuzz-Test des Parsers: 10⁵ Eingaben, kein Absturz. Jeder Fehler hat eine deutsche Meldung mit Position.
  4. Klassen R und T laufen im Standardweg, GPU gegen CPU wie formeln.md §5.

## 8. GPU parallel zum Referenzorbit

### 8.1 Idee

- **Ein Pixel mit Referenzindex `m` liest nur `Z₀ … Z_{m+1}`.** Das Rebasing setzt `m` nur auf 0 zurück (bzw. auf `n₀` bei der Zyklus-Schleife, 1.7).
- **Folge:** Pixel können rechnen, solange der fertige **Präfix** des Orbits reicht. An der Grenze **parken** sie: Der Zustand bleibt im Puffer, und es geht weiter, wenn mehr Orbit da ist. Das Ergebnis ist **bitgleich** zur Rechnung nacheinander. Es ist dieselbe Arithmetik, nur in anderen Submits.
- **BLA:** Ein Knoten (Ebene `k`, Start `m`) braucht nur `Z_m … Z_{m+2^k}`. Die Radien hängen nur von `|δc|_max` der Ansicht ab. Die Tabelle wächst also mit dem Präfix: Unterbäume werden fertig, sobald ihr Bereich vollständig ist.
- Für diese Kopplung wurde keine Literatur gefunden. Bekannt ist nur die Aufteilung „CPU-Referenz, GPU-Pixel“. Der Entwurf ist eigene Herleitung.

### 8.2 Datenfluss und Synchronisation

```
Referenz-Thread(s)                       Engine-Thread (zwischen Submits)              GPU
──────────────────                       ──────────────────────────────                ───
Orbit rechnen ─► OrbitStream.push()      alle ≥ 16 ms: neue Länge lesen (Acquire)
  (Blöcke zu 2^14, Release-Länge)        ├─ neue Werte → queue.write_buffer(orbit)
                                         ├─ BLA-Unterbäume der neuen Blöcke bauen (rayon)
                                         │   und anhängen → write_buffer(bla)
                                         └─ Uniform avail_orbit, avail_bla, levels ─► Kernel: parken an der Grenze
Ende: final = true (Länge, Periode, Flucht, Schleife)  ─► Uniform last, final ─►       normales Rebasing am Ende
```

- **`fz_core::reference::OrbitStream`** (neu): blockweise Ablage (`Vec<Box<[OrbitZ; 16384]>>`) hinter einem `RwLock` für die Blockliste. Dazu `AtomicUsize len` (Release beim Schreiben, Acquire beim Lesen) und ein Endzustand hinter einem `Mutex` (`Option<OrbitEnd>`).
  - Der Besucher des Orbits (Abschnitt 9.3, Besucher-Thread) schreibt hinein.
  - Am Ende entsteht daraus der fertige `ReferenceOrbit` ohne Kopie (die Blöcke werden übernommen).
- **GPU-Puffer:**
  - Der Orbit-Puffer wird mit `min(max_iter + 2, Schätzung)` Einträgen angelegt.
  - Reicht er nicht, verdoppelt ihn die Engine (`copy_buffer_to_buffer` in einen neuen Puffer, neue Bindgruppe beim nächsten Submit).
  - BLA-Ebenen bekommen feste Kapazität `cap >> k` je Ebene und ihre Zählwerte im Uniform (`P.bla`, wie heute).
- **Kernel** (`deep_scaled.wgsl`, `deep_f32.wgsl`):
  - Neues Uniform `avail` (gültige Orbiteinträge) und `final`.
  - Gilt `m + 1 ≥ avail` und nicht `final`, endet die Schleife mit `keep(p)` und zählt `parked` hoch.
  - BLA-Sprünge nur mit `m + len ≤ avail_bla`.
  - Das Rebasing „am Ende“ (`m ≥ last`) nur bei `final`.
  - Ohne Strom gilt `avail = last + 1`, `final = true`: Der Kernel ist dann unverändert.
- **Engine** (`view.rs`, `refs.rs`):
  - Neue Ansichtsphase `Streaming`.
  - Dispatches nur, wenn `avail` seit dem letzten Dispatch um mindestens `max(2^16, 10 %)` gewachsen ist oder die Referenz fertig ist. Sonst drehen geparkte Pixel leer.
  - Die Kompaktierung behält geparkte Pixel in der aktiven Liste.
  - Fortschritt und Anzeige laufen wie bisher: fertige Pixel erscheinen sofort.
- **Gestoppter Orbit:** Endet der Orbit per Ball-Periode, Kern oder Schleife früher, werden `final`, `last` und die Schleifendaten gesetzt. Geparkte Pixel rebasen dann normal.
- **Ersetzt die Engine die Referenz** (Newton zum Kern, tiefstes Pixel), wird der Auftrag verworfen wie heute. Gestreamt wird nur die Referenz, die bleibt:
  - der Kern-Orbit nach Newton;
  - die Mitte, wenn kein Kern gesucht wird;
  - die Mitte mit Schleife.
- **TDR-Sicherheit:** unverändert. Parken verkürzt Submits nur.

### 8.3 Erwarteter Gewinn

Beispiel des Nutzers: 720p, 1e290, Referenz 19,5 Mio. Iterationen (8 s), Pixel 3,7 s, nacheinander also 11,7 s.

- **Nur Strom:**
  - Außenpixel entkommen meist früh, also während der Referenz.
  - Innenpixel folgen der Referenz: Sie rechnen immer am Präfixende und sind fertig, kurz nachdem die Referenz fertig ist.
  - Gesamtzeit ≈ `max(8 s, 3,7 s) + Rest des letzten Blocks` ≈ **8,1–8,5 s (−27 bis −30 %)**.
  - Die ersten Außenpixel erscheinen nach < 1 s.
- **Mit Innenerkennung** (Abschnitt 1): Die Pixelzeit sinkt stark. Es bleibt die Referenz.
- **Mit Zyklus-Schleife** (1.7): Die Referenz endet bei `n₀ + q`.
  - Gesamt grob 1–4 s, je nach `|μ|` der Mitte. Das ist eine Schätzung, die Abnahme misst es.
- **Mit Threads** (Abschnitt 9): bei 1e290 (17 Limbs) +25–40 % auf die Referenz, nicht mehr.

### 8.4 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-core/src/reference.rs` (+ `stream.rs` neu) | `OrbitStream`, `compute_streaming(...)`; BLA: `bla::build_incremental` (Unterbäume je Block, Binärzähler für höhere Ebenen) |
| `fz-gpu/src/reference.rs`, `job.rs` | wachsende Puffer, Uniform `avail`/`final`, Parkzähler im Zählerpuffer |
| `fz-gpu/src/wgsl/deep_scaled.wgsl`, `deep_f32.wgsl` | Parkbedingung, BLA-Grenze |
| `fz-engine/src/view.rs`, `refs.rs`, `worker.rs` | Phase `Streaming`, Takt, Wiederverwendung |
| CPU-Weg (`deep.rs`) | optional: Zeilen parken (Ausbau, gleiche Logik) |

- **Aufwand:** M–L.
- **Risiken:**
  - Nebenläufigkeit (Gegenmittel: nur Atomics mit Acquire/Release, Blöcke nach dem Veröffentlichen unveränderlich);
  - wachsende GPU-Puffer bei Geräten mit kleinem `max_storage_buffer_binding_size` (Gegenmittel: Kapazität vorab aus der Orbitschätzung, Rückfall auf „nacheinander“);
  - mehr Leerlauf-Dispatches.
- **Abnahme:**
  1. Rohdaten mit Strom und nacheinander **bitgleich** (GPU f32r und dfexp, CPU).
  2. Beispiel 1e290 (oder ein Ersatzort mit Referenz ≥ 10 Mio. Iterationen): Gesamtzeit ≤ Referenzzeit + 10 %; erste fertige Pixel nach ≤ 1 s.
  3. Kein Submit über 20 ms; Abbruch und Weiterzoomen wie heute (Tests in `fz-engine/tests/engine.rs`).

**Umsetzung (P5 Welle 2, 2026-12-06)** → [herleitung/strom.md](../herleitung/strom.md). Abweichungen vom Entwurf:

- Puffer einmal mit voller Kapazität statt wachsend; BLA-Tabelle schrittweise (`IncrementalBla`, Binärzähler, bitgleich zu `bla::build`).
- Bitgleichheit braucht zusätzlich: Parken, wenn ein BLA-Knoten der Suche noch nicht gebaut ist.
- Nur GPU, Parameterebene K1/K2, ohne Stripe und ohne integrierte GPU; `FZ_STREAM=0` schaltet ab.
- Ergebnis: bitgleich (GPU dfexp+bla, f32r+bla, f32r; mit und ohne Innenerkennung und Schleife); längster Submit 10,6 ms. Abnahme 2 nur teilweise: Gesamtzeit Referenz + 0,8 s statt + 2,75 s (Ziel + 10 % erreicht), erste Pixel aber nur früh, wenn Pixel vor dem Ende der Referenz fertig werden ([messungen/v2-bench.md](../messungen/v2-bench.md)).

## 9. Mehr Threads für den Referenzorbit

### 9.1 Ist-Stand und Messung E3

- **V1:** 1 Thread unter 24 Nachkomma-Limbs, darüber 3 Threads. Jeder Thread rechnet eines der drei Quadrate `x²`, `y²`, `(|x|+|y|)²` (K1, „V3“). Der Hauptthread setzt zusammen und ruft den Besucher auf. P1 senkt die Schwelle auf etwa 1 kBit.
- **E3** (Ryzen 7 5700G, 8 Kerne/16 Threads, Rust, `fz-num`, Laufzeitweiche ADX; die Maschine war nicht ganz ruhig):

| Synchronisation je Runde (aktives Warten, Epochenzähler) | T = 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---:|---:|---:|---:|---:|---:|---:|
| ohne Arbeit (ns) | 79 | 78 | 97 | 99 | 139 | 151 | 175 |

| Kurzes Quadrat (1 Thread) | 17 Limbs (1e290) | 24 | 53 (1e1000) | 80 | 157 (1e3000) | 250 | 521 (1e10000) |
|---|---:|---:|---:|---:|---:|---:|---:|
| ns | 158 | 253 | 715 | 1.230 | 4.755 | 8.784 | 35.784 |

- **Folgerung:** Unter etwa 40 Limbs (≈ 2,5 kBit, Zoom ≈ 1e700) kostet ein Quadrat kaum mehr als eine Synchronisation. Mehr als 3 Threads lohnen dort nicht.
- **Das Beispiel 1e290 (17 Limbs)** gewinnt durch Threads höchstens ≈ 1,3× (3 Threads, K1) und ≈ 10–15 % durch den Besucher-Thread (9.3). Der große Hebel dort sind Abschnitt 1.7 und 8.

### 9.2 Zerlegung eines Quadrats auf k Threads

**Unter der Mulders-Schwelle** (400 Limbs bei ADX, also bis etwa 1e7700) ist das kurze Quadrat ein **gekürztes Schulbuchquadrat** (`sqr_short_basecase`):

```
a² = Σ_i a_i² B^{2i} + 2·Σ_{i<j} a_i a_j B^{i+j},   nur Spalten ≥ n − g
```

- **Aufteilung nach Zeilen `i`:** k Blöcke mit gleich vielen Teilprodukten im gekürzten Dreieck (Präfixsummen der Zeilenlängen). Jeder Thread summiert seine Zeilen mit dem vorhandenen `addmul_1`-Kern (ADX) in einen eigenen Puffer mit `n + g` Limbs.
- **Der Hauptthread** addiert die k Puffer (k·n Limb-Additionen), verdoppelt und addiert die Diagonale.
- **Bitgleich zu einem Thread:** Ganzzahlige Additionen sind assoziativ, die Teilprodukte sind dieselben.

**Über der Mulders-Schwelle** sind die Teilaufgaben des kurzen Produkts ohnehin unabhängig:

- das volle Quadrat der oberen `k` Limbs, per Karatsuba in 3 Teilquadrate, per Toom-3 in 5;
- das kurze Produkt der Randstreifen.

Sie werden auf Threads verteilt; Kronenburg [Q21] beschreibt die Unabhängigkeit der Teilprodukte, Brent/Zimmermann [Q20] die kurzen Produkte; die GMP-Schwellen [Q22] dienen nur zur Einordnung.

**Gesamt:** 3 Quadrate × k Teile = `T = 3k` Threads (Hauptthread eingeschlossen).

**Modell** aus E3 (Zeit je Iteration, ohne Besucher):

```
t(k) ≈ t_sq(n)/k · 1,15  +  Sync(3k)  +  k·n·0,4 ns       (1,15 = Ungleichgewicht der Blöcke)
```

| Limbs (Zoom) | 3 Threads heute | 6 Threads (k = 2) | 9 (k = 3) | 12 (k = 4) | 15 (k = 5) |
|---|---:|---:|---:|---:|---:|
| 24 (1e440) | 0,34 µs | 0,30 µs (1,1×) | – | – | – |
| 53 (1e1000) | 0,82 µs | 0,59 µs (1,4×) | 0,54 µs (1,5×) | – | – |
| 157 (1e3000) | 4,9 µs | 3,0 µs (1,6×) | 2,2 µs (2,2×) | 1,9 µs (2,6×) | 1,7 µs (2,9×) |
| 521 (1e10000) | 36 µs | 21 µs (1,7×) | 14,5 µs (2,5×) | 11,4 µs (3,2×) | 9,6 µs (3,8×) |

Für T > 8 ist die Synchronisation aus E3 fortgeschrieben (200–300 ns). Das sind Schätzungen; die Abnahme misst. SMT-Geschwister teilen sich das Multiplizierwerk. Zählen sollten deshalb **physische Kerne**.

### 9.3 Besucher-Thread

- **Heute** läuft der Besucher (floatexp-Umwandlung, Ablage, Ball-Test, Ableitung, Fortschritt, Abbruch) im Hauptthread **zwischen** den Epochen. Die Arbeiter warten so lange. Das sind ≈ 50–100 ns je Iteration im kritischen Pfad.
- **Neu:** Der Hauptthread schreibt nur `(X_n, Y_n)` als floatexp-Paar (32 Byte) in einen SPSC-Ringpuffer (4096 Einträge). Ein eigener Thread arbeitet den Besucher ab. Gewinn: 10–15 % unter 2 kBit.
- **Stopps:**
  - **Flucht** prüft der Hauptthread selbst. Das ist billig (oberstes Limb), und der Festkomma-Ganzteil darf nicht überlaufen.
  - **Stopps, die den Festkomma-Wert brauchen** (Kernperiode `p`, Schleifenstart `n₀` aus 1.7), kündigt der Besucher als **künftigen** Index an, mindestens Ringgröße + 1 voraus. Der Hauptthread hält genau dort. `OrbitEnd::last` stimmt dann.
  - **Ball-Stopp und Abbruch** werden bis zu 4096 Iterationen verspätet bemerkt. Überschüssige Werte verwirft der Besucher. Diese Stopps brauchen keinen Festkomma-Wert.
- **Derselbe Thread** speist den `OrbitStream` aus Abschnitt 8.

### 9.4 Wahl der Threadzahl

- **Physische Kerne:** `P` über `GetLogicalProcessorInformationEx`. Die Crate `windows` ist schon da (MIT/Apache), keine neue Abhängigkeit. Rückfall: logische Prozessoren / 2.
- **Regel (Startwerte, per Kalibrierung prüfen):**

  | Nachkomma-Limbs n | Threads im Orbit |
  |---|---|
  | n < 16 (≈ 1 kBit) | 1 + Besucher |
  | 16 ≤ n < 40 | 3 + Besucher (P1-Schwelle) |
  | 40 ≤ n < 100 | 6 (k = 2) |
  | 100 ≤ n < 250 | 9 (k = 3) |
  | n ≥ 250 | 3·min(⌊n/60⌋, 10) |
  | immer | höchstens P − 1 (ein Kern bleibt für Oberfläche, GPU-Treiber, Besucher) |

- **Kalibrierung:** einmal je Programmstart im Hintergrund, 50 ms je Größenklasse. Sie misst `t(k)` für k = 1, 2, 3 und speichert die Schwellen in den Einstellungen. Das gleicht CPUs mit mehreren CCDs aus, auf denen Synchronisation über die CCD-Grenze 2–3× teurer ist.
- **Aktives Warten belegt Kerne.**
  - Arbeiter warten höchstens 20 µs aktiv und parken dann (`thread::park`). Gilt nur, wenn eine Iteration länger als 20 µs dauert, also sehr hohe Präzision.
  - Während des Orbits verkleinert die Engine den rayon-Pool für CPU-Pixel um die Orbit-Threads (N7: alle Kerne nutzen, aber nicht überbuchen).
- **Was die übrigen Kerne bei kleiner Präzision tun:**
  - CPU-Pixel (Streaming auf der CPU, Abschnitt 8);
  - BLA-Bau (rayon);
  - parallele Kandidaten der Kernsuche (Abschnitt 11);
  - Vorausrechnen der nächsten Referenz beim Video.

  Der Orbit selbst bleibt dort bei 1–3 Threads. Mehr gibt die Mathematik nicht her.

### 9.5 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-num/src/par.rs` (neu) | Zeilenaufteilung des gekürzten Quadrats, Aufgabenteilung über Mulders, Thread-Team mit Epochen |
| `fz-num/src/orbit.rs` | `quad_orbit_mt` mit k Teilen je Quadrat und Ringpuffer-Besucher; `Threads::Count(n)`; Stopp an angekündigtem Index |
| `fz-num/src/limbs.rs` | nur lesen (`addmul_1`) |
| `fz-core/src/hp.rs` | Threadwahl, Besucher im eigenen Thread |
| `fz-engine/src/refs.rs`, `worker.rs` | Kalibrierung, Pool-Verkleinerung während des Orbits |

- **Aufwand:** M.
- **Risiken:**
  - P4 ändert vermutlich `fz-num` (Division, Funktionen). Die Dateien `orbit.rs` und `par.rs` gehören deshalb dieser Arbeit, P4 bestätigt das (Abschnitt 13).
  - Unsicherer Code mit rohen Zeigern (Gegenmittel: dieselbe Struktur wie `quad_orbit_mt`, Tests mit Miri, soweit möglich).
- **Abnahme:**
  1. Orbit bitgleich für T = 1, 3, 6, 9 an 10 Orten (`vs_dashu.rs` erweitert).
  2. Auf dem Testrechner (8 Kerne) bei 10 kBit mit 6 Threads ≥ 1,5× gegenüber 3 Threads, bei 33 kBit mit 6 Threads ≥ 1,6×.
  3. Unter 1,5 kBit kein Rückschritt (±3 %).
  4. Besucher-Thread: ≥ 8 % schneller bei 1 kBit (1 Thread).

## 10. CPU-SIMD

### 10.1 Ziel und Zuschnitt

- **Wann die CPU rechnet:**
  - Rückfall ohne passende GPU, bei Geräteverlust oder während Kernel übersetzen;
  - der Standardweg unter der f32-Grenze der GPU (Zoom ≳ 10⁵);
  - Bildaufträge bei „Nur CPU“.

  In V1 brauchen 720p bei 2e333 auf der CPU etwa 10 s (4 Threads).
- **Pflicht:**
  1. Deep-Weg im f64-Modus (Pixelabstand ≥ 2⁻⁴⁴⁰);
  2. die f64-Schritte des gemischten Pfads (`|δz| > 2^-480`). Laut K5 liegen 79 % der Schritte im Auslauf nach dem letzten Sprung, wo `|δz|` groß ist;
  3. der Standardweg für polynomiale und rationale Formeln.
- **Ausbau:** floatexp-Spuren, transzendente Standardformeln (eigene Polynom-Näherungen oder Aufruf je Spur).

### 10.2 Spuren mit Nachfüllen

- **Datenlayout SoA:** `N` Pixel (Spuren) gleichzeitig, N = 4 (AVX2, `f64x4`) bzw. 8 (AVX-512).
  - Je Spur `δz` (re, im), `δc`, `m`, `n`, Ableitungen.
  - Endet eine Spur (Flucht, `max_iter`, innen), lädt sie das nächste Pixel der Zeile.
- **Referenzwerte:** Die Spuren haben nach dem Rebasing verschiedene `m`. `Z_m` wird je Spur geladen, mit 4 bzw. 8 skalaren Ladevorgängen oder `vgatherdpd`; die Werte liegen meist im L1.
- **BLA-Sprünge:** je Spur skalar (Suche plus Sprung). Sie sind selten (≈ 300 je Pixel gegen ≈ 2.500 Schritte) und unterbrechen die Spuren kaum.
- **Betragsformeln:** `diffabs` mit Masken (`blendv`) statt Verzweigung.
- **Bitgleich zur skalaren Rechnung:**
  - Rust kontrahiert `a*b + c` nie selbstständig zu FMA.
  - Mit derselben Operationsreihenfolge rechnen die Spuren deshalb **bitgleich** zum skalaren Weg.
  - Das ist die Abnahme. FMA nur, wo der skalare Weg es auch nutzt.
- **Generischer Code:**
  - Ein Spurtyp `Lanes<const N: usize>([f64; N])` implementiert ein Trait `Arith` (add, sub, mul, neg, mul2, scale, abs, `diffabs` als Methode).
  - `Delta::step` wird auf `Arith` verallgemeinert. `Real` erbt von `Arith`, so werden die Formeln nicht doppelt geschrieben.
  - LLVM vektorisiert `[f64; N]`-Schleifen in Funktionen mit `#[target_feature]` verlässlich. Damit sind **keine Intrinsics** und **keine neue Abhängigkeit** nötig.
  - `std::simd` ist in Rust 1.99 noch nicht stabil [Q24]. Fallweise sind `core::arch`-Intrinsics erlaubt.
- **Alternativen** (nur falls die Autovektorisierung nicht reicht, alle mit erlaubter Lizenz): `pulp` (MIT), `wide` (Zlib/MIT/Apache), `multiversion` (MIT/Apache). Neue Abhängigkeiten nur mit `cargo deny`.

### 10.3 Laufzeitweiche

```rust
if is_x86_feature_detected!("avx512f") { unsafe { run_avx512(...) } }      // N = 8
else if is_x86_feature_detected!("avx2") { unsafe { run_avx2(...) } }      // N = 4
else { run_scalar(...) }
```

- `#[target_feature(enable = "avx512f")]` ist seit Rust 1.89 stabil [Q23].
- `FZ_NO_SIMD=1` erzwingt den skalaren Weg (wie `FZ_NO_ASM`).
- **AVX-512 fehlt auf dem Testrechner.** Der Code für N = 8 wird trotzdem getestet: dieselbe generische Funktion ohne `target_feature`, LLVM erzeugt dann AVX2-Code. Ungeprüft bleibt nur die Codeerzeugung, das Risiko ist gering.
- Ein Test mit Intel SDE ist optional, falls verfügbar.

### 10.4 Erwarteter Gewinn

| Weg | AVX2 (4 Spuren) | AVX-512 (8 Spuren) |
|---|---|---|
| Deep f64 (≤ 1e130) | 2–3× | 3,5–5× |
| Deep gemischt (tiefer) | 1,6–2,2× (floatexp-Schritte bleiben skalar) | 2–3× |
| Standardweg, Polynome | 3–3,5× | 5–7× |

Grundlage: 4 bzw. 8 Spuren, abzüglich Nachfüllen, Ladevorgängen und skalarer Sprünge. Schätzung, die Abnahme misst.

### 10.5 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-num/src/floatexp.rs` | Trait `Arith` als Basis von `Real` (klein, nach P4) |
| `fz-num/src/lanes.rs` (neu) | `Lanes<N>`, `Arith`-Implementierung, Masken |
| `fz-core/src/render/simd.rs` (neu) | Spurschleife Deep und Standard, Weiche |
| `fz-core/src/render/deep.rs`, `standard.rs`, `delta.rs` | Einstieg: `deep_tile` ruft die Spurschleife; `Delta::step` über `Arith` |

- **Aufwand:** M.
- **Risiken:**
  - Konflikt mit P4 in `delta.rs`/`deep.rs`/`standard.rs` (deshalb Welle 2);
  - `unsafe` für `target_feature`-Aufrufe (nur in der Weiche).
- **Abnahme:**
  1. Rohbilder SIMD gegen skalar **bitgleich** für alle Deep-Formeln und die polynomialen Standardformeln, an je 3 Orten.
  2. 720p Mandelbrot 1e100 auf der CPU (8 Threads) mit AVX2 ≥ 2× schneller als skalar; Standardweg Phoenix ≥ 2,5×.
  3. `FZ_NO_SIMD=1` funktioniert. Die Statuszeile nennt „CPU (AVX2)“.

## 11. Minibrot-Kernsuche für große Perioden

### 11.1 Problem

- **V1** (`nucleus::newton_nucleus`): Jeder Newton-Schritt rechnet `Z_p(c)` in Festkomma mit voller Präzision, dazu `Z_p'` in floatexp. Das sind `p` Iterationen.
  - Von einem Startpunkt im Abstand der Bildgröße braucht Newton 10–30 Schritte.
  - Beispiel des Nutzers: p = 8.375.548 bei 1e123 (≈ 9 Limbs, ≈ 0,25–0,3 µs je Iteration nach E3). Ein Schritt dauert ≈ 2–2,5 s, die Schätzung lag bei ≈ 35 s, also etwa 15 Schritte.
- **Fast alle diese Schritte** dienen nur dazu, sich dem Kern bis auf die Bildgenauigkeit zu nähern. Dafür ist keine volle Präzision nötig.

### 11.2 Newton per Perturbation (eigene Herleitung aus [Q5], [Q19], [Q1])

**Gegeben:** eine Referenz `Z` an `C`, typisch die der Ansicht, Ball-Periode `p` oder länger; dank Rebasing taugt **jede** Länge. Kandidat `c = C + δc`.

```
δz_0 = 0,  D_0 = 0
Schritt:   D ← f'(Z_m + δz)·D + 1          (Ableitung nach c, floatexp)
           δz ← Delta(Z_m, δz, δc)  bzw. BLA-Sprung: δz ← A·δz + B·δc,  D ← A·D + B
           Rebasing wie im Pixel
nach p Iterationen:  z_p = Z_m + δz,  δc ← δc − z_p / D
```

- **Ein Newton-Schritt** kostet ohne BLA `p` f64-Schritte: 8,4 Mio. × ≈ 3 ns ≈ 25 ms. Mit BLA (Tabelle für `|δc|_max` = Suchradius) sind es nur einige tausend Schritte, also ≈ 1 ms.
- **Genauigkeit:**
  - `δc` steht in floatexp relativ zu `C`. Newton landet bis auf `≈ 2⁻⁵⁰·|δc|` am Kern, plus der Fehler der Perturbation.
  - Liegt der Kern im Bild, ist das ≈ 1e-15 Bildhöhen.
- **Ende der Perturbationsphase:** wenn der Schritt nicht mehr kleiner wird oder unter `2⁻⁴⁸·|δc|` fällt.
- **Rückverfolgung bei Flucht vor `p`:** Schritt halbieren, wie V1.

### 11.3 Abschluss in Hochpräzision

- **Ziel:** das Minibrot der Größe `s` mit dem Zielzoom `≈ 1/s`. Nötig sind `b = log2(Bildgröße/s) + 20` Bit Genauigkeit relativ zum Bild.
- **Reicht `b ≤ 48`,** genügt **ein** Schritt in Hochpräzision an `C₁ = C + δc`. Er liefert `Z_p(C₁)`, `Z_p'`, die Größe `s` sowie `λ` und `β` [Q19]. Dieser Orbit ist zugleich die Referenz mit Periodenstopp für das Bild danach, also keine Extraarbeit.
- **Sonst** konvergiert Newton quadratisch weiter (53 → 106 → 212 Bit). Das sind `⌈log2(b/48)⌉` Hochpräzisionsschritte, typisch 1–3.
- **Gesamt für das Beispiel:** Perturbationsphase < 1 s, dazu 1–3 × ≈ 2–2,5 s; mit mehr Threads (Abschnitt 9) bei 9 Limbs kaum schneller. Ergebnis **≈ 3–8 s statt ≈ 35 s**. Der erste Hochpräzisionsorbit ist zugleich die Bildreferenz am Ziel, er wäre also ohnehin nötig.

### 11.4 Mehr Threads und bessere Schätzungen

- **Kandidaten parallel:** „Zum nächsten Minibrot“ sucht heute bei Bedarf auf zwei Ringen um die Mitte (`fz-engine/src/minibrot.rs`).
  - Neu: Ball-Periode **und** Newton je Kandidat per Perturbation an derselben Referenz. Der Ball-Test braucht nur `δz` und `D`: `|Z_m + δz| < r·|D|`.
  - Die Kandidaten laufen parallel (rayon, alle Kerne). Nur der beste geht in die Hochpräzision.
- **Fortschritt und Restzeit** (N5, ohne harte Zeitgrenze):
  - Perturbationsphase: Schritt k von höchstens 40.
  - Hochpräzision: Iterationen/p je Schritt. Die Zahl der Schritte kommt aus `b`.
  - Die Restzeit stützt sich auf die gemessene Iterationsrate der ersten 1 % des Orbits, nicht nur auf das K1-Modell.
  - Abbruch prüft alle 1024 Iterationen (wie heute).
- **Der Schutz `TooExpensive`** entfällt für die Perturbationsphase. In der Hochpräzisionsphase meldet die Engine die Restzeit statt eines Fehlers. Das ist N5, die Oberfläche macht P1.

### 11.5 Einbau, Aufwand, Risiken, Abnahme

| Ort | Änderung |
|---|---|
| `fz-core/src/nucleus_pert.rs` (neu) | Ball-Periode und Newton per Perturbation (f64/floatexp, optional BLA). Nutzt `Delta` und `PreparedOrbit` nur lesend. |
| `fz-core/src/nucleus.rs` | `refine_from(C₁, p)`: Hochpräzisionsschritte ab Startwert (vorhandener Code, neuer Einstieg) |
| `fz-engine/src/minibrot.rs` | Ablauf: Perturbation → Hochpräzision; Kandidaten parallel; Phasen und Restzeit |
| `fz-app/src/discover.rs` | unverändert (Ereignisse wie heute) |

- **Aufwand:** M.
- **Risiken:**
  - Newton per Perturbation konvergiert zu einem anderen Kern (wie V1). Gegenmittel: Periode prüfen (Ball-Test am Ergebnis), Größe plausibel.
  - Die Referenz ist weit vom Kandidaten entfernt. Gegenmittel: Rebasing macht das korrekt, nur langsamer; bei mehr als 4 Bildgrößen Abstand eine Zwischenreferenz.
  - `Delta` ist heute `pub(crate)`. Die neue Datei liegt in `fz-core`, braucht also keine Sichtbarkeitsänderung.
- **Abnahme:**
  1. **Gleiches Ergebnis wie V1:** An 5 Orten (Perioden 5.060 bis 1,3 Mio., K5-Kette) findet der neue Weg denselben Kern (Abstand < 2^-(bits−16)) und dieselbe Größe (±1 %).
  2. **Beispiel p = 8.375.548 bei 1e123** (oder ein K5-artiger Ersatzort mit p ≥ 5 Mio.): ≤ 8 s auf dem Testrechner, davon höchstens 1 s Perturbationsphase. Abbruch wirkt nach ≤ 0,5 s. Die Restzeit trifft auf ±50 %.
  3. Ring-Suche mit 8 Kandidaten: Gesamtzeit ≤ 1,5× eines einzelnen Kandidaten.

## 12. Vertragsänderungen im Überblick

Die Verträge aus [architektur.md §2](../architektur.md) ändern sich nur in Absprache. Die meisten Änderungen sind additiv.

| Vertrag | Änderung | Thema | Art |
|---|---|---|---|
| `fz-core::types` | `OrbitZ` (Exponent je Komponente), `ReferenceOrbit::z: Vec<OrbitZ>` | 3 | **ändernd** (alle Leser des Orbits) |
| `fz-core::types` | `ReferenceOrbit::cycle: Option<CycleLoop { start, delta }>` | 1.7 | additiv |
| `fz-core::types` | `BlaEntry::q: CFexp`, `BlaEntry::flip: bool` (Standard 0/false) | 2 | additiv |
| `fz-core::types` | `flags::INTERIOR_EARLY` (Bit 7); mit diesem Flag: `n` = Iteration der Erkennung, `de` = Periode (optional) | 1 | additiv |
| `fz-core::types` | `RawAux { stripe, extra }` (8 Byte, CPU = GPU), `RawImage::aux: Option<Vec<RawAux>>` | 5 | additiv |
| `fz-core::frame` | `FrameSpec::map: PixelMap` (Standard `Raster`) | 4 | additiv |
| `fz-core::formula` | `FormulaId::Custom(u16)` und Register | 7 | **ändernd** (alle `match`) |
| `fz-core::location` | `LocationDto::custom_formula` (optional) | 7 | additiv |
| `fz-engine` (API) | `EngineSettings::interior_detection`; `ImageJob`: Ring-Kacheln, `map`, `want_aux`, Stripe-Parameter | 1, 4, 5 | additiv |
| `fz-color` | `Coloring::stripe` (Modus, s, α, Gewicht, Dichte, Phase), `#[serde(default)]` | 5 | additiv, nach P8 |
| `RawPixel` (16 Byte) | **unverändert** | – | – |

## 13. Reihenfolge und Arbeitspakete für P5

### 13.1 Grundsätze

1. **P4 hat Vorrang** in seinen Dateien: `fz-core/src/render/*`, `delta.rs`, `reference.rs`, `hp.rs`, `bla.rs`, `formula.rs`, `fz-gpu/src/codegen.rs`, `ir.rs`, `wgsl/*`, `fz-num/*`.
   - Welle 1 berührt diese Dateien nicht.
   - Ausnahmen sind nur `fz-num/src/orbit.rs` und `par.rs` (P5-2), wenn P4 bestätigt, dass es sie nicht ändert. Sonst wandert P5-2 in Welle 2.
2. **P1 (Oberfläche)** ändert gerade `fz-app`, `fz-engine/src/{view,jobs,worker,minibrot,lib}.rs`, `fz-video/src/{job,plan,colors,lib}.rs` und `fz-core/src/nucleus.rs`.
   - Pakete mit diesen Dateien beginnen, wenn P1 sie freigibt.
   - Bis dahin arbeiten sie in neuen Dateien.
3. **P8 (Färbung V2)** besitzt `fz-color` und `fz-gpu/src/wgsl/color.wgsl`. Die Stripe-Färbung (5.4) macht P8 oder ein Nachfolger nach P8.
4. **Welle 2 ist nach Schichten geteilt, nicht nach Themen.**
   - Fünf Themen (1, 2, 3, 5, 8) ändern dieselben Kerndateien.
   - Je Schicht (Kern-CPU, Kern-GPU, Engine) arbeitet ein Agent die Themen in derselben Reihenfolge ab.
   - Eine Vertragsänderung macht immer zuerst Kern-CPU, die anderen bauen darauf.
5. **P7 (Entdecken)** plant eigene Dateien ([entdecken-v2.md §6](entdecken-v2.md)).
   - `nucleus.rs` gehört laut P7 P3/P5; P7 fügt dort nur Funktionen hinzu.
   - P7 E-D benennt `fz-engine/src/minibrot.rs` in `navigate.rs` um. P5-1 ändert die Engine-Seite **vor** diesem Umbau, oder E-D übernimmt die Aufrufe der neuen `fz-core`-Funktionen.
   - P7 E-E baut `discover.rs` zu `discover/` um. P5-3 legt seine Dateien dort an.
   - P7 E-J (Strukturkarte) und 1.8 teilen sich `RawAux::extra`.
6. **Je Paket:**
   - Herleitung nach `docs/herleitung/` (Clean Room);
   - Tests nach Abschnitt 14;
   - keine Messung über 2 Minuten;
   - höchstens 8 Threads in Tests (4, solange mehrere Agenten laufen);
   - keine Commits.

### 13.2 Welle 1: sofort, parallel zu P4

| Paket | Thema | besitzt (schreibt) | liest | wartet auf |
|---|---|---|---|---|
| **P5-1 Kernsuche** | 11 | `fz-core/src/nucleus_pert.rs` (neu), neue Funktion in `nucleus.rs`, Ablauf in `fz-engine/src/minibrot.rs` | `render/delta.rs`, `render/deep.rs` (`PreparedOrbit`), `bla.rs` | P1-Freigabe von `minibrot.rs`/`nucleus.rs`; vor P7 E-D (Umbenennung); bis dahin nur die neue Datei |
| **P5-2 Referenz-Threads** | 9 | `fz-num/src/par.rs` (neu), `fz-num/src/orbit.rs`, Threadwahl in `fz-engine/src/refs.rs` | `limbs.rs`, `mul.rs` | P4-Bestätigung (`orbit.rs` frei); `hp.rs`-Anschluss erst in Welle 2 |
| **P5-3 Vielfalt-Galerie** | 6 | `fz-app/src/discover/vielfalt.rs`, `vielfalt_ui.rs` (neu) | `discover/metrics.rs` (P7 E-E), Engine-API | P7 E-E (Ordner `discover/`, Maße; Stufe 1 geht ohne), P1 für Menü/Werkzeugleiste |
| **P5-4 Ring-Schlüsselbilder** | 4.4 | `fz-video/src/assemble.rs`, Ringplanung in `fz-video`, Rechenrechtecke in `fz-engine/src/jobs.rs` | `fz-gpu::Tile` | P1-Freigabe von `fz-video/src/job.rs` und `fz-engine/src/jobs.rs` |

### 13.3 Welle 2: nach P4, nach Schichten

Reihenfolge der Themen in jeder Schicht: **3 → 2 → 1 → 8 → 5**.

| Paket | Schicht | besitzt (schreibt) | Aufgaben je Thema |
|---|---|---|---|
| **P5-5 Kern-CPU** | `fz-core` | `types.rs`, `hp.rs`, `reference.rs`, `stream.rs` (neu), `bla.rs`, `render/deep.rs`, `render/delta.rs`, `render/standard.rs`, `formula.rs`, Tests in `fz-core/tests` | 3: `OrbitZ` · 2: Betrags-BLA · 1: `D`, Test, `INTERIOR_EARLY`, Zyklus-Schleife · 8: `OrbitStream`, inkrementelle BLA · 5: Stripe-Summen, `RawAux` · 10: `Arith`-Einstieg für P5-8 |
| **P5-6 Kern-GPU** | `fz-gpu` | `reference.rs`, `codegen.rs`, `ir.rs`, `numtype.rs`, `job.rs`, `wgsl/deep_scaled.wgsl`, `wgsl/deep_f32.wgsl`, `wgsl/standard.wgsl`, `wgsl/util.wgsl`, GPU-Tests | 3: Packen je Komponente · 2: `BLE`-Layout, Sprung · 1: Merkmal `INTERIOR`, Schleife · 8: `avail`/`final`, Parken, wachsende Puffer · 5: Merkmal `STRIPE`, Aux-Puffer |
| **P5-7 Engine** | `fz-engine` | `view.rs`, `refs.rs`, `jobs.rs`, `worker.rs`, `lib.rs`, `render.rs`, `bench.rs`, Engine-Tests | 2: Leiter für Betragsformeln · 1: Automatik, Einstellung, Status · 8: Phase `Streaming` · 5: `want_aux`, Weitergabe · Bench-Szenen aus 14 |
| **P5-8 CPU-SIMD** | `fz-num`, `fz-core` | `fz-num/src/lanes.rs` (neu), `fz-core/src/render/simd.rs` (neu); Einstieg in `deep.rs`/`standard.rs` über P5-5 | nach Thema 3 von P5-5 |

**Integration:** Ein Thema gilt als fertig, wenn alle drei Schichten es tragen und die Abnahme aus Abschnitt 14 grün ist.

### 13.4 Welle 3: Ergänzungen

| Paket | Thema | besitzt | wartet auf |
|---|---|---|---|
| **P5-9 Exponential Map** | 4 | `fz-video/src/expmap.rs` (neu); `PixelMap` in `frame.rs` und `deep.rs` (über P5-5), `pixel_c` (über P5-6), Engine-Auftrag (über P5-7) | Welle 2, Nutzerentscheidung 15.1 |
| **P5-10 Formel-Baukasten** | 7 | neue Crate `fz-formula`; `FormulaId::Custom` (mit P5-5); `KernelKey` (mit P5-6); Expertenmodus in `fz-app` | P4, Welle 2, P1 |

### 13.5 Zeitplan (grob, bei Arbeit mit Agenten)

1. **Welle 1:** 1–2 Wochen, 4 Agenten parallel.
2. **Welle 2:** 3–4 Wochen, 3 Schicht-Agenten und der SIMD-Agent.
3. **Welle 3:** je 2–4 Wochen.

## 14. Abnahme und Tests im Überblick

**Gemeinsam für alle Pakete:**

- alle bestehenden Tests grün;
- `cargo clippy` mit 0 Warnungen;
- `cargo deny check licenses bans sources` grün;
- `fractalzoom --bench` ohne Rückschritt über 5 % an den bestehenden Szenen.

**Neue Bench-Szenen** (720p, je < 20 s):

| Szene | prüft |
|---|---|
| Mandelbrot, Mitte im Inneren, ≈ 1e290, `max_iter` 2·10⁷ (Ort des Nutzers oder Ersatz) | 1, 8 |
| Burning Ship 1e100 abseits der Achse, `max_iter` 10⁶ | 2 |
| Burning Ship ≈ 1e400 an der Achse | 3 |
| Minibrot-Suche mit p ≥ 5 Mio. | 11 |
| Referenzorbit 10 kBit und 33 kBit, 10⁵ Iterationen | 9 |
| CPU-Weg Mandelbrot 1e100 und Phoenix (Standard) | 10 |

**Je Thema** (Einzelheiten in den Abschnitten):

| Thema | Kern der Abnahme |
|---|---|
| 1 | 0 falsch-positive Pixel (E1-Orte + 3 Deep-Orte); ≥ 5× schneller bei ≥ 50 % Innenfläche; ≤ 15 % langsamer bei reinem Außenbild mit „Ein“ |
| 2 | 0 echte Fehler gegen Hochpräzision bei 1e30/1e100/1e300; GPU ≤ 0,05 % stabile Fehler; ≥ 10× bei 1e100 |
| 3 | Regressionstest an der Achse bei 1e360: 0 echte Fehler (vorher Fehler) |
| 4 | Ring: PSNR ≥ 50 dB, −15…−22 % Zeit. Exp-Map: PSNR ≥ 38 dB gegen Schlüsselbilder, ≤ 0,7× Zeit je Oktave, Drehung ohne Mehrkosten |
| 5 | BLA ein/aus: mittleres `\|Δ\| < 1e-3`; GPU = CPU ±1 je Kanal |
| 6 | 60 s füllen ≥ 50 % der 20 Projektionsfelder; Oberfläche 60 Bilder/s; Abbruch < 200 ms |
| 7 | 15 Deep-Formeln nachgebildet (≤ 0,05 %); 5 neue Polynome gegen Hochpräzision; Fuzz 10⁵ |
| 8 | bitgleich zu nacheinander; Gesamtzeit ≤ Referenzzeit + 10 %; erste Pixel ≤ 1 s |
| 9 | bitgleich für alle T; ≥ 1,5× bei 10 kBit mit 6 Threads; kein Rückschritt unter 1,5 kBit |
| 10 | bitgleich zu skalar; ≥ 2× (AVX2) |
| 11 | gleicher Kern wie V1; p ≥ 5 Mio. in ≤ 8 s; Abbruch ≤ 0,5 s |

## 15. Entscheidungen beim Nutzer

1. **Exponential Map:** Die Rechnung ergibt nur ≈ 1,6× weniger Pixel als die Schlüsselbilder, nicht 4–6× wie in ADR 003 geschätzt.
   - **Vorschlag:** jetzt Ring-Schlüsselbilder (S, −20 %).
   - Die Exponential Map (L) nur, wenn **Drehung während der Fahrt** oder **Neuschnitt ohne Neurechnung** gewünscht sind.
2. **Innenerkennung:** Standard „Automatisch“ mit fester Schwelle 2⁻¹⁰, Schalter Ein/Aus in den Einstellungen. Einverstanden?
3. **Stripe-Färbung:**
   - Standardmodus „gleitend“ (wirkt in jeder Tiefe), „klassisch“ wählbar.
   - Eine Änderung der Streifendichte `s` rechnet die Pixel neu; Farben, Gewicht und Phase sind live.
4. **Formel-Baukasten, erste Stufe:** Tiefzoom nur für polynomiale Formeln mit Beträgen und `conj`. Rationale und transzendente Formeln zunächst nur bis etwa 10¹³ (Standardweg), tiefer erst mit den Ergebnissen von P2/P4.
5. **Alle Kerne nutzen (N7):** Orbit-Threads warten aktiv und belegen bis zu P − 1 Kerne, solange ein Orbit läuft (Lüfter, Energie). Gewünscht ist das so, auf Wunsch zusätzlich ein Modus „Leise“ (höchstens halbe Kerne).
6. **Vielfalt-Galerie:** Budget 60 s bzw. 150 Bewertungen je Lauf. Gezeigt wird Strukturtyp × Tiefe (20 Felder) mit Filtern für Symmetrie und Dimension, nach den Merkmalen von P7.
7. **Vertragsänderungen:** `OrbitZ` (Thema 3) und `FormulaId::Custom` (Thema 7) ändern Verträge. Zu klären ist, ob `OrbitZ` P4 in seinem Umbau mitnimmt oder P5-5 zu Beginn von Welle 2.
8. **Start von Welle 1** sofort, parallel zu P4?
9. **Stripe-Färbung und US-Patente:** Stripe Average ist winkelbasiert (5.5). Bauen wie geplant, mit dem Vorbehalt aus K4 (U8), oder bis zu einer Anspruchsprüfung zurückstellen?

## 16. Quellen

Alle abgerufen 2026-12-04. Nur Mathematik und Prosa, kein Code von GPL/AGPL-Fraktalprogrammen.

| # | Quelle |
|---|---|
| Q1 | C. Heiland-Allen (mathr): *Deep Zoom* (Webseite, Stand 2024-05-31), <https://mathr.co.uk/web/deep-zoom.html>. Innenerkennung über `dz/dz₁`, nicht konforme BLA mit `inf/sup`-Normen, Kappe `\|X\|`, `\|Y\|` bei Betragsformeln. |
| Q2 | C. Heiland-Allen: *Deep zoom theory and practice (again)*, 2022-02-21, <https://mathr.co.uk/blog/2022-02-21_deep_zoom_theory_and_practice_again.html>. BLA-Radius und Verschmelzen, Burning Ship mit `min(\|X\|, \|Y\|)`, Operatornorm 2×2, Hybride. |
| Q3 | C. Heiland-Allen: *Deep zoom theory and practice*, 2021-05-14, <https://mathr.co.uk/blog/2021-05-14_deep_zoom_theory_and_practice.html>. Umskalierte Iteration, `diffabs` mit festen Vorzeichen. |
| Q4 | A. Chéritat: *Mandelbrot set* (Wiki „draw“), <https://www.math.univ-toulouse.fr/~cheritat/wiki-draw/index.php/Mandelbrot_set>. Ableitungstest für Innenpunkte, Fehler an parabolischen Punkten. |
| Q5 | C. Heiland-Allen: *Perturbation techniques applied to the Mandelbrot set*, 2013-10-21, <https://mathr.co.uk/mandelbrot/perturbation.pdf>. Gestörte Ableitungen, Newton auf Deltas. |
| Q6 | C. Heiland-Allen: *Practical interior distance rendering*, 2014-11-02, <https://mathr.co.uk/blog/2014-11-02_practical_interior_distance_rendering.html>. Partials, Atom-Domäne, Periodenkandidaten. |
| Q7 | Wikipedia: *Plotting algorithms for the Mandelbrot set*, <https://en.wikipedia.org/wiki/Plotting_algorithms_for_the_Mandelbrot_set>. Periodizitätsprüfung, Innendistanz. |
| Q8 | R. Munafo: *Bivariate Linear Approximation* (Mu-Ency, Stand 2023-07-03), <https://mrob.com/pub/muency/bivariatelinearapproximati.html>. Rekursion für A und B. |
| Q9 | R. Munafo: *Exponential Map* (Mu-Ency, Stand 2023-08-08), <https://mrob.com/pub/muency/exponentialmap.html>. Log-polare Abbildung. |
| Q10 | Wikibooks: *Fractals/emndl*, <https://en.wikibooks.org/wiki/Fractals/emndl>. Exponential Map als `c₀ + exp(x + iy)`. |
| Q11 | zoomasm, Dokumentation in Prosa (Programm GPL, Code nicht geöffnet), <https://mathr.co.uk/zoomasm/>. Streifengrößen, Schichten, Jitter, DE-Ausgleich. |
| Q12 | Kalles Fraktaler 2+, Handbuch und Änderungsliste in Prosa (Programm GPL/AGPL, Code nicht geöffnet), <https://mathr.co.uk/kf/manual.html>. „Exponential map DE scaling“. |
| Q13 | Wikibooks: *Fractals/Iterations in the complex plane/stripeAC*, <https://en.wikibooks.org/wiki/Fractals/Iterations_in_the_complex_plane/stripeAC>, nach J. Härkönen: *On smooth fractal coloring techniques*, Masterarbeit, Åbo Akademi, 2007 (Titel nicht geprüft, Arbeit nicht abrufbar). |
| Q14 | J.-B. Mouret, J. Clune: *Illuminating search spaces by mapping elites*, arXiv:1504.04909, 2015, <https://arxiv.org/abs/1504.04909>. |
| Q15 | V. Vassiliades, K. Chatzilygeroudis, J.-B. Mouret: *Using Centroidal Voronoi Tessellations to Scale Up the Multidimensional Archive of Phenotypic Elites Algorithm*, arXiv:1610.05729, 2016, <https://arxiv.org/abs/1610.05729>. |
| Q16 | A. Nguyen, J. Yosinski, J. Clune: *Innovation Engines: Automated Creativity and Improved Stochastic Optimization via Deep Learning*, GECCO 2015, doi:10.1145/2739480.2754703. |
| Q17 | C. Heiland-Allen: *Perturbation algebra*, 2018-03-12 (ergänzt bis 2021), <https://mathr.co.uk/blog/2018-03-12_perturbation_algebra.html>. Regeln für P, auch transzendent und `diffabs`. |
| Q18 | C. Heiland-Allen: *At the Helm of the Burning Ship*, EVA London 2019, doi:10.14236/ewic/EVA2019.74, <https://mathr.co.uk/helm/AtTheHelmOfTheBurningShip-Paper.pdf>. Jacobi-Matrix ohne Perturbation, Periodensuche und Größe bei Burning Ship. |
| Q19 | C. Heiland-Allen: *Nucleus* <https://mathr.co.uk/web/m-nucleus.html>, *Domain Size* <https://mathr.co.uk/web/m-domain-size.html>, *Deriving the size estimate* (2016-12-24) <https://mathr.co.uk/blog/2016-12-24_deriving_the_size_estimate.html>. Newton, Atomgröße, eingebettete Julia-Mengen. |
| Q20 | R. Brent, P. Zimmermann: *Modern Computer Arithmetic*, Cambridge University Press 2010, arXiv:1004.4710. Kurze Produkte, Karatsuba, Toom-Cook. |
| Q21 | M. Kronenburg: *Toom-Cook Multiplication: Some Theoretical and Practical Aspects*, arXiv:1602.02740. Unabhängige Teilprodukte. |
| Q22 | GMP-Handbuch: *Multiplication Algorithms* (Prosa), <https://gmplib.org/manual/Multiplication-Algorithms>. Schwellen zur Einordnung. |
| Q23 | Rust-Blog: *Announcing Rust 1.89.0*, 2025-08-07, <https://blog.rust-lang.org/2025/08/07/Rust-1.89.0/>. AVX-512-Zielmerkmale stabil. |
| Q24 | Rust-Dokumentation `std::simd` (stabile Doku, nur nightly), <https://doc.rust-lang.org/stable/std/simd/>. |
| Q25 | Zhuoran: *Another solution to perturbation glitches*, fractalforums.org, 2021, <https://fractalforums.org/fractal-mathematics-and-new-theories/28/another-solution-to-perturbation-glitches/4360>. Rebasing. Am 2026-12-04 nicht erreichbar (HTTP 503); zitiert wie in V1. |

**Lizenzen möglicher Abhängigkeiten** (keine ist nötig, nur zur Einordnung):

- erlaubt: `pulp` (MIT), `wide` (Zlib/MIT/Apache), `multiversion` (MIT/Apache), `meval` (MIT/Unlicense), `fasteval` (MIT), `kiddo` (MIT/Apache);
- ausgeschlossen: `evalexpr` ab Version 12 (**AGPL**), `rug`/`malachite` (LGPL).

## Anhang A: Experimente

Ordner: `<Arbeitsordner>\p3-experimente\` (temporär, nicht im Repo). Das ist ein Zwischenordner und kann verschwinden; die Ergebnisse stehen hier vollständig. Python über `examples/python-perturbation/.venv` (numpy) mit `-I`.

### E1: Innenerkennung (`e1_innen.py`)

- **Aufbau:** Mandelbrot direkt in f64 (numpy), 160 × 90 Pixel, `max_iter = 10⁵`.
  - `D` ab `z₁ = c` mit `D₁ = 1`, `D ← 2z·D` vor `z ← z² + c`.
  - Erkennung = erste Iteration mit `|D| < ε`. Wahrheit = Flucht (`|z|² > 10⁶`) innerhalb von `max_iter`.
  - Falsch-positiv = erkannt **vor** der Flucht eines entkommenden Pixels.
- **Ergebnisse:** Tabelle in 1.3.
  - Volle Ausgabe Seepferdchen: ε = 1e-1 ergab 47 falsch-positive (1,2 % der entkommenen), ab 1e-2 keine mehr.
  - Laufzeiten 24–49 s je Ort.

### E2: BLA für Betragsformeln (`e2_abs_bla.py`, `e2_find.py`, `e2_find2.py`)

- **Aufbau:**
  - Referenz in f64 (tiefstes Pixel eines groben Rasters).
  - Tabelle nach 2.1–2.3 (Einzelschritte ab m = 1, Ebenen ab 1).
  - Pixel 40 × 24 mit und ohne BLA.
  - Jeder Sprung wird gegen die exakten Perturbationsschritte geprüft (relativer Fehler).
  - Chaos-Test: dasselbe Pixel ohne BLA um 1e-6 Pixel verschoben.
- **Ergebnisse** (Iterationen = Summe über die Pixel ohne BLA):

| Formel, Ort, Halbhöhe | ε | Pixel mit anderem n (davon nicht chaotisch) | Schritte + Sprünge mit / ohne BLA | größter rel. Sprungfehler |
|---|---|---:|---:|---:|
| Mandelbrot, Seepferdchen, 2e-9 | 2⁻²⁴ | 81 (29) | 0,88 / 1,04 Mio. | 1,7e-7 |
| Mandelbrot, Seepferdchen, 2e-13 | 2⁻⁴⁰ | 0 | 2,18 / 2,19 Mio. | 7,8e-13 |
| Mandelbrot, Seepferdchen, 2e-14 | 2⁻³² | 34 (1) | 2,02 / 3,05 Mio. | 1,2e-9 |
| Burning Ship, −1,74451358 + 0,01700699i, 2e-14 | 2⁻²⁴ | 333 (84) | 2,14 / 5,87 Mio. | 1,8e-6 |
| dito | 2⁻³² | 210 (6) | 4,07 / 5,87 Mio. | 8,2e-10 |
| dito | 2⁻³⁶ | 183 (3) | 5,19 / 5,87 Mio. | 1,8e-11 |
| dito, Kappe κ = ½ statt 1 | 2⁻²⁴, 2⁻³² | wie κ = 1 | wie κ = 1 | wie κ = 1 |
| Burning Ship, −1,75504619 + 0,02171137i, 1e-13 | 2⁻⁴⁰ | 932 (0) | 5,07 / 4,78 Mio. | 9,2e-13 |
| Burning Ship, −1,62145832 + 0,01056368i, 1e-13 | 2⁻⁴⁰ | 874 (0) | 2,82 / 2,83 Mio. | 8,0e-13 |

- **Lesart:**
  - Die Sprungfehler liegen in der Größenordnung von ε, wie bei Mandelbrot. Die Herleitung ist damit bestätigt.
  - An den beiden letzten Orten sind fast alle Pixel chaotisch (präzisionschaotisches Inneres): Abweichungen dort sind kein BLA-Fehler.
  - Die Kappe band an diesen Orten (|Y| ≈ 0,01–0,02) nie. Das zeigt sie erst an Achsen.
  - Python/f64 erlaubt keine größere Tiefe. Die Abnahme in der Tiefe macht P5 mit `validate.rs`.

### E3: Synchronisation und Quadrate (`e3_sync/`, Rust, `fz-num` als Pfadabhängigkeit)

- **Aufbau:**
  - Hauptthread plus T−1 Arbeiter warten aktiv auf Epochenzähler auf eigenen Cache-Zeilen, wie `quad_orbit_mt`. Gemessen über 200.000 Runden, bester von 3 Läufen.
  - Kurzes und volles Quadrat aus `fz_num::mul` mit der Laufzeitweiche (ADX).
- **Ergebnisse:** Tabellen in 9.1.
  - Volles Quadrat zum Vergleich: 214 ns (17 Limbs), 1.156 ns (53), 7.654 ns (157), 48.733 ns (521).
  - Mit 300 ns Arbeit je Thread stieg die Synchronisation bei T = 7–8 auf 250–400 ns, weil andere Prozesse liefen. Auf einem ruhigen Rechner nachmessen.
