# Herleitung: Delta-Formeln der Betragsformeln (Burning Ship & Co.)

- **Stand:** 2026-12-04
- **Code:** [`fz-core/src/render/delta.rs`](../../crates/fz-core/src/render/delta.rs), Spezifikation [formeln.md](../spec/formeln.md) §2.1–2.2
- **Prüfung:** `render::delta::tests` (Delta = Differenz zweier direkter Schritte, auch über
  Vorzeichenwechsel), `tests/crosscheck.rs` (Deep gegen direkte f64-Iteration), `tests/validate.rs`
  (gegen Hochpräzision bei 1e10 und 1e30).

Schreibweise: Referenz `Z = X + iY`, Abweichung `δz = x + iy`, `δc = a + ib`; volle Bahn `X + x`, `Y + y`.

## 1. diffabs

`|A + a| − |A|` ist für kleines `a` klein, wird aber direkt mit Auslöschung berechnet. Fallweise:

| A | A + a | \|A + a\| − \|A\| |
|---|---|---|
| ≥ 0 | ≥ 0 | `a` |
| ≥ 0 | < 0 | `−(A + a) − A = −(2A + a)` |
| < 0 | > 0 | `(A + a) + A = 2A + a` |
| < 0 | ≤ 0 | `−(A + a) + A = −a` |

Die Funktion ist stetig (an `A + a = 0` stimmen die Fälle überein); ein durch Rundung falsch
gewählter Fall kostet nur `≈ 2|A + a|`, also Rundungsniveau. Die vollen Beträge `|X + x|` dürfen in
niedriger Genauigkeit stehen, weil sie nur mit kleinen Größen multipliziert werden.

## 2. Bausteine

- Differenz von `x² − y²`: `(X + x)² − X² − ((Y + y)² − Y²) = (2X + x)x − (2Y + y)y`.
- Differenz von `xy`: `(X + x)(Y + y) − XY = Xy + x(Y + y)`.
- Differenz von `|x|·y`: `|X + x|(Y + y) − |X|Y = |X + x|·y + diffabs(X, x)·Y`.
- Differenz von `x·|y|`: `(X + x)|Y + y| − X|Y| = (X + x)·diffabs(Y, y) + x·|Y|`.
- Differenz von `|u|` mit `u = U + v`: `diffabs(U, v)`.

## 3. Formeln (y nach oben, Schiff aufrecht)

| Formel | δx' − a | δy' − b |
|---|---|---|
| Burning Ship | `(2X + x)x − (2Y + y)y` | `−2·diffabs(XY, Xy + x(Y + y))` |
| Celtic | `diffabs(X² − Y², (2X + x)x − (2Y + y)y)` | `2(Xy + x(Y + y))` |
| Buffalo | wie Celtic | wie Burning Ship |
| Perpendicular Mandelbrot | wie Burning Ship | `−2(|X + x|·y + diffabs(X, x)·Y)` |
| Perpendicular Burning Ship | wie Burning Ship | `−2((X + x)·diffabs(Y, y) + x·|Y|)` |
| Herz | wie Burning Ship | `+2(|X + x|·y + diffabs(X, x)·Y)` |
| Celtic Mandelbar | wie Celtic | `−2(Xy + x(Y + y))` |
| Perpendicular Celtic | wie Celtic | wie Perpendicular Mandelbrot |
| Tricorn | `Re` von `conj((2Z + δz)δz)` | `Im` davon |
| Tricorn 3 | `conj(δz(3Z² + δz(3Z + δz)))` | |

**Burning Ship 3** (`x' = |x|³ − 3|x|y² + a`, `y' = −(3x²|y| − |y|³) + b`), mit `P = |X + x|`,
`AX = |X|`, `ax = diffabs(X, x)`, `Q = |Y + y|`, `AY = |Y|`, `ay = diffabs(Y, y)`:

- `P³ − AX³ = ax·(P² + P·AX + AX²)` (dritte binomische Formel),
- `P(Y + y)² − AX·Y² = P(2Yy + y²) + ax·Y²`,

also `δx' = ax(P² + P·AX + AX²) − 3(P(2Yy + y²) + ax·Y²) + a`, und analog
`δy' = −(3((2Xx + x²)Q + X²·ay) − ay(Q² + Q·AY + AY²)) + b`.

## 4. Rebasing, Präzision, Grenzen

- Rebasing (`δz ← z`, `m ← 0`) gilt unverändert: Mit `Z = 0` werden die Formeln zur direkten Iteration
  (`diffabs(0, a) = |a|`).
- Die Vorzeichen von `X`, `Y` sind in der gespeicherten Referenz exakt (korrekt gerundet). `X² − Y²`
  (Celtic) steht in f64; liegt es im relativen Rundungsrauschen um 0, kann der Fall von `diffabs`
  kippen, was nach §1 nur Rundungsniveau kostet.
- `CFexp` speichert `X`, `Y` mit gemeinsamem Exponenten. Ist `|Y|/|X| < 2^-1074`, wird `Y` zu 0 und das
  Vorzeichen geht verloren. Das tritt erst ab Zoom ≈ 1e320 auf und nur bei Referenzen dicht an einer
  Achse (z. B. Burning-Ship-Antenne); dort kann `diffabs(Y, y)` falsch verzweigen. Bekannte Grenze des
  Vertragstyps.
- Die Betragsformeln haben beschränkte chaotische Bereiche mit „Lecks“; dort ist das Ergebnis eines
  Innenpixels in keiner endlichen Präzision festgelegt (siehe [perturbation-rebasing.md](perturbation-rebasing.md) §5).
- Keine BLA für die Betragsformeln (die Linearisierung wäre eine 2×2-Matrix mit Fallunterscheidung;
  offen für später), keine Periodensuche/Newton (keine holomorphe Ableitung).

## Quellen

- C. Heiland-Allen: *Perturbation algebra* (Betragsfunktionen in der Perturbation), <https://mathr.co.uk/blog/2018-03-12_perturbation_algebra.html>
- Wikipedia: *Burning Ship fractal*, <https://en.wikipedia.org/wiki/Burning_Ship_fractal>
- Spezifikation [formeln.md](../spec/formeln.md) §2.1–2.2 (Projekt).
