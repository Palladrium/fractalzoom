# K5: CPU-Referenzpfad Perturbation + Rebasing + BLA

Wegwerf-Prototyp für die offene Prüfung K5 zu **E5** ([ADR 001](../../docs/entscheidungen/001-grundarchitektur.md)):
Perturbation mit Rebasing und bilinearer Approximation (BLA) in Rust, auf der CPU,
validiert gegen direkte Hochpräzisionsrechnung. Gemessen werden BLA-Tabellengröße,
Aufbauzeit und Speedup bis Zoom 1e1135.

**Ergebnisse:** [docs/messungen/k5-bla.md](../../docs/messungen/k5-bla.md)

Clean Room: Eigene Implementierung nach den Formeln in
den Recherche-Notizen zu den veröffentlichten Algorithmen (nicht veröffentlicht; siehe `docs/herleitung/bla.md`) und dem
Python-Beispiel `examples/python-perturbation/`. Kein Code aus Fraktaler 3, FractalShark,
Imagina, Kalles Fraktaler, fractalshades oder anderen GPL/AGPL-Renderern gelesen.

## Abhängigkeiten

| Crate | Lizenz | Zweck |
|---|---|---|
| `dashu-float`, `dashu-int` 0.6 | MIT OR Apache-2.0 | Referenzorbit und direkte Rechnung in hoher Präzision |
| `rayon` 1.12 | MIT OR Apache-2.0 | Parallelisierung (Pixel, Tabellenaufbau) |
| `png` 0.18 | MIT OR Apache-2.0 | Bildausgabe |

## Befehle

```powershell
cd <Projektordner>\prototypes\k5-bla
cargo run --release -- bench > output\bench.md          # Messungen, ca. 4–5 min mit 8 Threads
cargo run --release -- validate                          # 1e28 und 4e40, 48×32, ca. 2 min
cargo run --release -- validate --scenes s1e12,m1e97     # weitere Orte
cargo run --release -- validate --scenes m2e333 --w 24 --h 16   # ca. 10 min
cargo run --release -- render --scene m4e40 --png output\m4e40.png [--no-bla] [--eps -40] [--type f64|fe]
```

Alle Befehle nehmen `--threads N` (Standard **8**). Der iGPU-Treiber des Ryzen 5700G ist unter
Volllast aller 16 Threads abgestürzt. Für den finalen seriellen Messlauf `--threads 16`.
`.cargo/config.toml` begrenzt außerdem den Build auf 8 Jobs.

Weitere Schalter: `bench --scenes a,b --no-sweeps --eps -40`, `render --min-level k`
(untere Tabellenebenen weglassen), `--no-period` (Referenz ohne Periodenstopp),
`--stride k` (nur jede k-te Zeile), `--zoom Z --maxiter N` (Ort einer Szene mit anderem Zoom),
`validate --eps -24,-40 --w 48 --h 32`.

## Aufbau

| Datei | Inhalt |
|---|---|
| `src/num.rs` | Trait `Real` mit `f64` und `FloatExp` (f64-Mantisse in [1,2) + i64-Exponent, Normalisierung über die Exponentbits), komplexer Typ `Cx<T>` |
| `src/hp.rs` | dashu: Dezimalstring einlesen, Pixelabstand, Referenzorbit mit Ball-Periodenstopp, direkte Iteration ("Wahrheit") |
| `src/bla.rs` | BLA-Tabelle (Binärbaum, paralleler Aufbau), Suche des größten gültigen Sprungs |
| `src/render.rs` | Pixelschleife (BLA-Sprung oder Perturbationsschritt, danach Flucht- und Rebasing-Test), Statistik, parallele Ausführung; `pixel_mixed`: FloatExp nur für Sprünge und kleine \|z\|, sonst f64 |
| `src/validate.rs` | Validierung wie `validate.py`, mit mehrstufigem Chaos-Test |
| `src/bench.rs` | Messreihen, Markdown-Ausgabe |
| `src/scenes.rs`, `coords/` | Testorte |
| `tools/minibrot_chain.py` | erzeugt die tiefen Koordinaten (nutzt `find_minibrot.py`) |
| `output/` | Bilder (`<szene>.png`), Rohausgaben von bench/validate |

## Die Mathematik in Kurzform

- **Perturbation:** `z_{n+1} = (2·Z_m + z_n)·z_n + c`, Pixel = `Z_m + z_n`, jedes Pixel mit eigenem
  Referenzindex m.
- **Rebasing:** nach jedem Schritt: Ist `|Z_m + z| < |z|` oder ist m am Orbitende, dann
  `z := Z_m + z`, `m := 0`.
- **Referenz:** `Z_{n+1} = Z_n² + C` in `log2(zoom) + 64` Bit (dashu), gespeichert im Pixeltyp.
  Endet bei Flucht, bei maxiter oder beim **Ball-Periodentest** `|Z_n| < r·|dZ_n/dc|`
  mit r = halbe Bilddiagonale (dZ/dc läuft in FloatExp mit). Dann liegt ein Kern der Periode n
  im Bild, und der Orbit wird nur für eine Periode gespeichert. Mit Rebasing ist jedes
  Orbitende exakt: Das Pixel behält seinen Wert und folgt ab Z_0 = 0 weiter.
- **BLA** (Formeln aus `algorithmen.md`, Abschnitt 5):
  - Einzelschritt: `A = 2·Z_m`, `B = 1`, Radius `R = max{0, ε·|A| − |c|/|A|}`
    (konforme Form der Seite mathr.co.uk/web/deep-zoom.html, |c| = halbe Bilddiagonale).
  - Verschmelzen (x zuerst, dann y): `A = A_y·A_x`, `B = A_y·B_x + B_y`,
    `R = max{0, min{R_x, (R_y − |B_x|·|c|)/|A_x|}}`.
  - Tabelle: Ebene k überspringt 2^k Iterationen, Einträge starten bei `m = 1 + j·2^k`
    (nicht überlappend). Ebene 0 wird nicht gespeichert, weil ein linearer Einzelschritt so viel
    kostet wie ein exakter Perturbationsschritt. Rund N Einträge für N Referenziterationen.
    Jede Ebene wird parallel aus der darunter gebaut.
  - Pro Pixel: ab Index m den größten gültigen Sprung nehmen (`|z|² < R²`, Ausrichtung
    `(m−1) mod 2^k = 0`, nicht über maxiter hinaus). Weil `R_k ≤ R_{k−1}` gilt, wird von unten
    gesucht und beim ersten ungültigen abgebrochen. Gibt es keinen, folgt ein
    Perturbationsschritt. Danach kommen Flucht- und Rebasing-Test.
- **ε** ist ein Parameter (`--eps -40` = 2^-40). Validiert für 2^-24 bis 2^-53.

## Testorte

Alle tiefen Orte liegen im Seahorse Valley bei `-0.7436438870371… + 0.1318259042053… i`.

| Szene | Zoom | Herkunft |
|---|---|---|
| `s1e12` | 1e12 | Seahorse-Punkt aus dem Python-Beispiel (Wolfgang Beyer, Wikimedia Commons) |
| `v1e28` | 1e28 | Validierungsort aus `validate.py`: 3e-28 neben dem Minibrot p3038 |
| `m1e30` | 1e30 | Minibrot p3087, Größe 1,45e-31: `find_minibrot.py --re -0.743643887037151 --im 0.131825904205330 --radius 3e-17` |
| `m4e40` | 4e40 | Minibrot p5060, Größe 1,1e-41, aus dem Python-Beispiel |
| `m1e97` | 1e97 | Minibrot p20353, Größe 3,7e-98: Kette Schritt 2 |
| `m2e333` | 2e333 | Minibrot p162952, Größe 1,6e-334: Kette Schritt 5 |
| `m4e755` | 4e755 | Minibrot p651855, Größe 9,3e-757: Kette Schritt 7 |
| `m1e1135` | 1e1135 | Minibrot p1303804, Größe 3,0e-1136: Kette Schritt 8 |

Die **Kette** startet am Minibrot p5060 und wurde so erzeugt (Ausgabe in `output/chain_p5060.txt`,
Koordinaten in `coords/`; `coords/m8e502.txt`, Schritt 6 mit p325925 und Größe 5,1e-504, ist nur
aufgehoben und nicht im Benchmark):

```powershell
..\..\examples\python-perturbation\.venv\Scripts\python -I tools\minibrot_chain.py `
  --re -0.74364388703715077917733712764865123365606512961 `
  --im 0.13182590420532975019885386611159802085296335374 --period 5060 --steps 8 --alpha 0.75
```

Jeder Schritt startet im Abstand `d = |size|^0.75` vom letzten Kern. Die Richtung ist
`arg(size) + θ` mit θ = 1,047, bei Misserfolg in 30°-Schritten gedreht. Gesucht wird im
Radius d/100: erst die Ball-Periode, dann der Kern per Newton, dann die Größe nach
`1/(b·l²)`, alles aus `find_minibrot.py`. Ergebnis: Die Periode verdoppelt sich etwa pro
Schritt, die Größe geht ungefähr auf size^1,5. Die vier tiefsten Schritte brauchten
16 s, 49 s, 141 s und 518 s.

## Grenzen des Prototyps

- Nur Mandelbrot (z² + c). Kein Burning Ship, keine Ableitung (DE), keine Innenerkennung.
- Skalar, ein Pixel pro Schleife, kein SIMD. FloatExp ist ein einfacher skalarer Typ mit
  Normalisierung nach jeder Operation (7–8× langsamer als f64). Der gemischte Pfad
  (`pixel_mixed`) holt bei tiefen Zooms den Faktor 2,2–2,7 zurück. Er wird in `bench`
  gemessen und in `validate` geprüft, `render` nutzt ihn nicht.
- Die BLA-Tabelle hängt über |c| an der Bildgröße. Für jedes Bild wird neu gebaut (das kostet
  höchstens 40 ms).
- Alle tiefen Testorte liegen in derselben "äußeren" Gegend (Seahorse Valley). Der
  Auslauf nach dem letzten BLA-Sprung (siehe Messbericht) ist ortsabhängig.
