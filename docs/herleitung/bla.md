# Herleitung: BLA (bilineare Approximation) für Mandelbrot und Multibrot

- **Stand:** 2026-12-04
- **Code:** [`fz-core/src/bla.rs`](../../crates/fz-core/src/bla.rs) (Port aus dem eigenen Prototyp [K5](../messungen/k5-bla.md))
- **Vertrag:** `types::BlaTable` / `BlaEntry` (Radius `r` schon um `|B|·|δc|_max` verkleinert).

## 1. Einzelschritt

Für `z^d + c` ist (formeln.md §2.2)

```
δz' = A·δz + δc + N(δz),   A = d·Z^{d−1},   N = Σ_{k=2}^{d} C(d,k) Z^{d−k} δz^k.
```

Die lineare Näherung `δz' ≈ A·δz + B·δc` (`B = 1`) ist gut, solange `|N| ≤ ε·|A·δz + δc|`.
Hinreichend ist mit `|A·δz + δc| ≥ |A||δz| − |δc|` und `|N| ≈ κ|δz|²`, `κ = C(d,2)|Z|^{d−2}` (für
`|δz| ≪ |Z|`; die höheren Glieder ändern den Faktor nur um `1 + O(|δz|/|Z|)`):

```
κ|δz|² < ε(|A||δz| − |δc|)  ⇐  |δz| < ε|A|/κ − |δc|/|A|   (größere Wurzel, genähert)
```

Mit `ε|A|/κ = ε·d|Z|^{d−1} / (d(d−1)/2·|Z|^{d−2}) = 2ε|Z|/(d−1)`:

```
R = max{0, 2ε|Z|/(d−1) − |δc|_max/|A|}       (d = 2: R = ε|A| − |δc|/|A| wie K5)
```

`|δc|_max` ist das größte `|δc|` des Bildes: `|C_ref − Mitte| + halbe Diagonale`. Bei `Z = 0` ist
`R = 0` (dort wird nie gesprungen). Damit ist der Weg für Multibrot ohne weitere Annahmen frei; `bla =
true` bleibt in `formula.rs` für Multibrot 3–5 gesetzt.

## 2. Verschmelzen

Zwei aufeinanderfolgende Sprünge x (zuerst), y:
`δz_mid = A_x δz + B_x δc`, `δz_end = A_y δz_mid + B_y δc = A_y A_x δz + (A_y B_x + B_y) δc`.
y ist gültig, wenn `|δz_mid| ≤ |A_x||δz| + |B_x||δc| < R_y`, also

```
A = A_y·A_x,  B = A_y·B_x + B_y,  R = max{0, min{R_x, (R_y − |B_x|·|δc|_max)/|A_x|}}.
```

Ist `A_x = 0`, hängt `δz_mid` nicht von `δz` ab: gültig, falls `|B_x||δc| < R_y` (dann `R = R_x`).
Wegen des `min` gilt `R_k ≤ R_{k−1}` entlang einer Kette.

## 3. Tabelle und Suche

- Binärbaum: Ebene k überspringt `2^k` Iterationen, Einträge beginnen bei `m = 1 + j·2^k` (der Index 0
  hat `Z_0 = 0`, `R = 0`). Einzelschritte für `m = 1 … E−1` (E = Endindex; der Sprung darf auf E landen,
  dort greift das Rebasing). Ebenen unter `min_level` (Standard 3) werden nicht gespeichert: K5 maß
  ¼ des Speichers ohne Zeitverlust. Jede Ebene wird parallel aus der darunter gebaut (rayon).
- Pixel: bei `m ≥ 1` von der untersten gespeicherten Ebene aufwärts suchen, solange
  `(m − 1) mod 2^k = 0`, der Sprung nicht über `max_iter` hinausreicht und `|δz|² < R²`; den letzten
  gültigen nehmen (wegen `R_k ≤ R_{k−1}` darf beim ersten ungültigen abgebrochen werden).
- ε: 2^-24 für GPU mit f32-Mantisse, 2^-36 für GPU mit double-float-Mantisse (dfexp, BLA-Stufe der
  Leiter, ADR 004), 2^-40 für die CPU (f64-Mantisse), siehe K5 §3.4 und gpu-kern.md 3.6.
- Die CPU rechnet mit `R²` im Pixel-Zahlentyp; im f64-Modus werden Einträge mit nicht darstellbaren
  Koeffizienten ungültig (`R² = 0`).

## 4. Prüfung

- `bla::tests::jumps_match_perturbation_steps`: Ein Sprung trifft `len` exakte Perturbationsschritte auf
  2^-20 relativ (ε = 2^-40), für Mandelbrot und Multibrot 3.
- Validierung des ganzen Deep-Wegs mit BLA gegen Hochpräzision: [perturbation-rebasing.md](perturbation-rebasing.md) §5.

## Quellen

- C. Heiland-Allen: *Deep zoom theory and practice (again)* (BLA nach Zhuoran), <https://mathr.co.uk/blog/2022-02-21_deep_zoom_theory_and_practice_again.html>
- C. Heiland-Allen: *Deep zoom* (Radiusform mit `|c|`-Term), <https://mathr.co.uk/web/deep-zoom.html>
- Eigener Prototyp K5 (`prototypes/k5-bla/src/bla.rs`), Messung [k5-bla.md](../messungen/k5-bla.md).

## 5. Betragsformeln und Tricorn (P5 Welle 2, eigene Herleitung)

Entwurf: [v2-funktionen.md §2](../entwurf/v2-funktionen.md#2-bla-für-betragsformeln). Code: `fz-core/src/bla.rs` (`linear_step`, `single_abs`, `merge_abs`, `FastEntry::apply`), GPU `fz-gpu/src/codegen.rs` (`BLE_*_ABS`, `BLA_JUMP_ABS`), Packen `fz-gpu/src/reference.rs` (`bla_abs`, `bla_stride`).

**Einzelschritt.** Bei festen Vorzeichen ist der lineare Teil `L(v) = (σ_x·Re(B·v), σ_y·Im(B·v))` mit `B = 2Z` (Grad 3: `3Z²`). Das ist eine Ähnlichkeit: `L(v) = a·v` (σ = (+,+): `a = B`; (−,−): `a = −B`) oder `L(v) = a·conj(v)` (Spiegelbit; (+,−): `a = conj(B)`; (−,+): `a = −conj(B)`). Die Vorzeichen je Formel stehen im Entwurf §2.1; sie folgen direkt aus den Delta-Formeln (`diffabs(A, a) = sgn(A)·a` bei festem Vorzeichen, `sgn(0) = +1`). `B` (Faktor von `δc`) ist zunächst 1.

**Radius.** Wie §1: `R_lin = max{0, 2ε|Z|/(d−1) − |δc|_max/|a|}`, dazu `R ≤ κ·Kappe(Z)` mit `κ = ½` und der Kappe = Abstand zur nächsten Faltung (`min(|X|, |Y|)` für Burning Ship, `||X| − |Y||/√2` für Celtic, …). Innerhalb des Radius kippt kein Vorzeichen; der Rest ist dann exakt der quadratische Term.

**Verschmelzen** (x zuerst, dann y; `F_y = conj` bei Spiegelbit von y):

```
a = a_y·F_y(a_x),  Spiegelbit s = s_x ⊕ s_y
s_y = 0:  p = a_y·p_x + p_y,          q = a_y·q_x + q_y
s_y = 1:  p = a_y·conj(q_x) + p_y,    q = a_y·conj(p_x) + q_y
R = max{0, min{R_x, (R_y − (|p_x| + |q_x|)·|δc|_max)/|a_x|}}
```

`B·δc = p·δc + q·conj(δc)` ist die allgemeine reell-lineare Abbildung; ihr größter Singulärwert ist `|p| + |q|`. Da `|A_x| = |a_x|` exakt (Produkt von Ähnlichkeiten), überträgt sich die Regel aus §2 unverändert.

**Sprung:** `δz ← a·F(δz) + p·δc + q·conj(δc)`. Für holomorphe Formeln (`q = 0`, kein Spiegelbit) wird wie bisher `a·δz + b·δc` gerechnet (bitgleich; die alte Merge-Regel bleibt für Mandelbrot/Multibrot in Kraft).

**Prüfung:**
- `bla::tests_abs::abs_jumps_match_perturbation_steps`: Jeder Sprung der 11 Formeln trifft die exakten Perturbationsschritte auf 2⁻²⁰ relativ (ε = 2⁻⁴⁰).
- `no_jump_across_the_axis`: Referenz auf der reellen Achse (Burning Ship, `Y_m = 0`): kein Eintrag mit Radius > 0.
- Validierung gegen Hochpräzision (`deepcheck`, `deep_all`): 0 echte Fehler bei 1e30, 1e100, 1e300 für alle Betragsformeln; die P6-Orte (Vulkan 6e197, Schwerster Zoom 2013 mit 2,1·10⁶ Iterationen, Koordinatenpunkte 5e98, Zirkuszelt) ohne echte Fehler.
- GPU (`t_interior.rs::abs_bla_gpu_matches_cpu`, RTX 3060 und AMD-iGPU): Unter den stabilen Pixeln (auf der CPU entkommen, `n` unverändert bei 10⁻⁶ Pixel Verschiebung), die die GPU ohne BLA richtig rechnet, ändert `dfexp+bla` **keines** (Burning Ship, Celtic, Buffalo, Perpendicular Burning Ship, Tricorn bei 2¹⁰⁰ und 2³³²). `f32r+bla` (nur „Tiefzoom: Schnell“) ändert bis zu 45 von 143 (Celtic), wie bei Mandelbrot (ADR 004). Präzisionschaotische Innenpunkte (Perpendicular Burning Ship: ≈ 44 % der Innenpixel kippen schon ohne BLA mit jeder Rundung) zählen nicht.
- Tempo (Engine, 1280×720, RTX 3060, [v2-bench.md](../messungen/v2-bench.md) §2): Burning Ship 2,9e76 mit 2,1·10⁶ Iterationen 1,2 s statt 31,8 s (dfexp) bzw. 18,1 s (f32r) ohne BLA; „Der Vulkan“ 6e197 0,13 s statt 7,9 s bzw. 4,4 s (26–62×).
