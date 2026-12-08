# P4 WP8: Validierung des Tiefzooms aller Formeln

- **Stand:** 2026-12-06 (Welle A: Werkzeug und Basismessung des vorhandenen Deep-Wegs; Welle B §5; Welle C: C1 §6, C2 §7, C3 §8)
- **Plan:** [tiefzoom-alle-formeln.md](../herleitung/tiefzoom-alle-formeln.md) §9 (Validierungsplan), §11.5 (Abnahme WP8)
- **Werkzeug:** [`crates/fz-core/examples/deepcheck.rs`](../../crates/fz-core/examples/deepcheck.rs), Tests [`crates/fz-core/tests/deep_all.rs`](../../crates/fz-core/tests/deep_all.rs)
- **Rechner:** Ryzen 7 5700G, höchstens 8 Threads (`FZ_THREADS`), Release-Build; parallel arbeiteten andere Agenten.

## 1. Werkzeug

**Aufruf:**
```text
cargo run -p fz-core --release --example deepcheck -- find [formel|all] [100,332,997]   # Orte per Auto-Zoom
cargo run -p fz-core --release --example deepcheck -- misiurewicz                       # Misiurewicz-Mitten (holomorph)
cargo run -p fz-core --release --example deepcheck -- all [32x18]                       # alle Orte, Markdown-Tabelle
cargo run -p fz-core --release --example deepcheck -- check <formel> <re> <im> <zoom_log2> <max_iter> [BxH]
cargo test -p fz-core --test deep_all                                                    # schnelle Tests (< 2 min)
cargo test -p fz-core --release --test deep_all -- --ignored baseline_all               # Gesamtlauf
```

**Grundwahrheit** (Trait `Truth`):
- Direkte Iteration in Festkomma (`fz_num::Fixed`/`Mul`) mit `log2(1/s) + 128` Bit, s = Pixelabstand; der Pixelpunkt wird exakt aus der Mitte (`IBig`) und dem f64-Versatz gebildet, wie im Deep-Weg.
- Welle A: die 15 Formeln des vorhandenen Deep-Wegs, Parameterebene und **Julia-Modus** (`DeepFamilyTruth::julia`, c als f64 exakt bis WP0 `julia_hp` liefert). Eigener Code nach [formeln.md](../spec/formeln.md) §2.2, unabhängig von `fz_core::hp` und `fz_num::orbit`; Selbsttest gegen f64 bei flachen Punkten (`truth_matches_f64_shallow`).
- Weitere Formeln (K3–K9) implementieren `Truth::run_noisy`, z. B. über `fz_num::Elem`/`CFixed` (WP1).

**Prüfling** (Typ `Renderer`): standardmäßig der vorhandene Deep-Weg wie in der Engine (Auto-Referenz mit Kernsuche, BLA für die CPU, `deep_tile`). Welle B/C übergeben ihre Wege an `validate_with` (Julia-Modus, neue Klassen, GPU-Gegenprobe).

**Metriken** (§9), je Lauf (Formel × Ort × Modus × Zahlentyp):

| Spalte | Bedeutung |
|---|---|
| exakt | gleiche Art und gleiches n |
| \|Δn\| ≤ 1 | gleiche Art, \|Δn\| ≤ 1; „innen“ gilt als n = max_iter + 1 |
| abweichend | sonst; nur diese werden weiter geprüft |
| präz.-chaotisch | Grundwahrheit ändert sich mit weiteren 128 Bit |
| unbestimmt (Radius) | Grundwahrheit ändert sich auf einem Kreis (8 Punkte) mit Radius 10⁻¹², 10⁻¹⁰, 10⁻⁸ bzw. 10⁻⁶ Pixel oder reproduziert dort das Testergebnis |
| f64-begrenzt | stabil bei +128 Bit und auf dem Kreis bis 10⁻⁸ Pixel, aber die Grundwahrheit ändert sich unter Rauschen auf f64-Niveau (relativ 2⁻⁵³, 2⁻⁸⁰, 2⁻¹²⁰ je Schritt, 8 Saaten), wie `tests/validate.rs` und [formeln.md](../spec/formeln.md) §5.1 („präzisionschaotisches Inneres“) |
| markiert | Pixel mit `APPROX` (Detektor, ab WP4a) |
| **echte Fehler** | weder markiert noch erklärt (Kreis > 10⁻⁸ Pixel zählt als echt) |

- **Fehlerradius ohne Σ:** Der vorhandene Weg liefert noch keine Fehlerschranke Σ (§2.3). Bis WP4a gilt die feste Leiter; „echt“ ist, was bis 10⁻⁸ Pixel (= 10·Σ mit der in E2–E5 gemessenen Schranke Σ ≤ 10⁻⁹) nicht erklärt ist. Sobald Σ je Pixel vorliegt, ersetzt `10·max(Σ, 10⁻¹³)` die Leiter (`Report::sigma_max` ist vorbereitet).
- **Entartete Orte** sind gekennzeichnet und zählen nicht für die Abnahme (Kriterium unten).

**Orte:**
- **Auto-Zoom** nach §9 Punkt 1 ab der Standardansicht (Betragsformeln, Heart, holomorphe Formeln bei 1e30): Bild 48×27 über den Deep-Weg, auf das entkommene Pixel mit dem größten glatten Wert n + frac am Rand zum Inneren zentrieren, je Stufe × 2⁶. max_iter verdoppeln (bis 16.000), wenn mehr als die Hälfte innen liegt oder das beste Pixel an der Grenze entkommt; an der Grenze werden nur Pixel mit n < Grenze/2 gewählt, flache Ansichten (kein Inneres, Spannweite < 3) nur verschoben. Mit 64.000 Iterationen werden die Orte der Betragsformeln fast ganz präzisionschaotisch, die der holomorphen Formeln entartet (§3).
- **Misiurewicz-Mitten** für Mandelbrot, Multibrot 3–5 und Tricorn (Befehl `misiurewicz`, mit WP1 berechnet): n wächst dort nur logarithmisch mit dem Zoom, der Ort ist nie entartet.
- **Entartet** heißt hier: n̄ > 0,95·max_iter oder Spannweite von n ≤ 2 (alle Pixel praktisch gleich).

## 2. Basismessung: vorhandener Deep-Weg, Parameterebene, 32×18 Pixel

`deepcheck all 32x18`, 46 Läufe (15 Formeln; 1e30/1e100/1e300), 8 Threads, zusammen 32 s (Render 0,9 s, Grundwahrheit 16 s, Prüfung der Abweichungen 14 s). Spalten: Formel, Ort, Zoom, max_iter, Zahlentyp des Deep-Wegs, n der Grundwahrheit (min/mittel/max), innen, exakt, \|Δn\| ≤ 1, abweichend, präzisionschaotisch, f64-begrenzt, unbestimmt bei 10⁻¹²/10⁻¹⁰/10⁻⁸/10⁻⁶ Pixel, **echte Fehler**, Referenzlänge. Markiert (`APPROX`): in allen Läufen 0 (der vorhandene Weg hat keinen Detektor).

| Formel | Ort | Zoom | max_iter | Zahlentyp | n | innen | exakt | \|Δn\| ≤ 1 | abw. | präz.-chaot. | f64-begr. | unbestimmt | echt | Ref. |
|---|---|---|---:|---|---|---:|---:|---:|---:|---:|---:|---|---:|---:|
| mandelbrot | Misiurewicz | 2^100 (1e30) | 4000 | f64 | 83/86/99 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 81 |
| mandelbrot | Misiurewicz | 2^332 (1e100) | 4000 | f64 | 269/272/291 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 266 |
| mandelbrot | Misiurewicz | 2^997 (1e300) | 4000 | floatexp/f64 | 801/805/826 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 798 |
| multibrot3 | Misiurewicz | 2^100 (1e30) | 4000 | f64 | 45/46/57 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 43 |
| multibrot3 | Misiurewicz | 2^332 (1e100) | 4000 | f64 | 142/144/152 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 141 |
| multibrot3 | Misiurewicz | 2^997 (1e300) | 4000 | floatexp/f64 | 422/423/432 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 420 |
| multibrot4 | Misiurewicz | 2^100 (1e30) | 4000 | f64 | 42/44/59 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 41 |
| multibrot4 | Misiurewicz | 2^332 (1e100) | 4000 | f64 | 135/137/149 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 134 |
| multibrot4 | Misiurewicz | 2^997 (1e300) | 4000 | floatexp/f64 | 401/403/416 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 400 |
| multibrot5 | Misiurewicz | 2^100 (1e30) | 4000 | f64 | 41/43/61 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 40 |
| multibrot5 | Misiurewicz | 2^332 (1e100) | 4000 | f64 | 132/134/146 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 131 |
| multibrot5 | Misiurewicz | 2^997 (1e300) | 4000 | floatexp/f64 | 392/394/414 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 391 |
| tricorn | Misiurewicz | 2^100 (1e30) | 4000 | f64 | 54/55/59 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 4001 |
| tricorn | Misiurewicz | 2^332 (1e100) | 4000 | f64 | 170/171/175 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 4001 |
| tricorn | Misiurewicz | 2^997 (1e300) | 4000 | floatexp/f64 | 502/503/507 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 4001 |
| mandelbrot | Auto-Zoom (entartet) | 2^100 (1e30) | 16000 | f64 | 16000/16000/16000 | 0 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 16001 |
| multibrot3 | Auto-Zoom (entartet) | 2^100 (1e30) | 16000 | f64 | 16000/16000/16000 | 104 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 16001 |
| multibrot4 | Auto-Zoom (entartet) | 2^100 (1e30) | 16000 | f64 | 16000/16000/16000 | 36 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 16001 |
| multibrot5 | Auto-Zoom (entartet) | 2^100 (1e30) | 16000 | f64 | 16000/16000/16000 | 286 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 16001 |
| tricorn | Auto-Zoom (entartet) | 2^100 (1e30) | 16000 | f64 | 15885/15949/15998 | 488 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 16000 |
| tricorn3 | Auto-Zoom (entartet) | 2^100 (1e30) | 16000 | f64 | 16000/16000/16000 | 288 | 576 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 16001 |
| burning_ship | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 289/7492/15999 | 431 | 348 | 348 | 228 | 157 | 0 | 59/11/1/0 | **0** | 16001 |
| burning_ship | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 910/8346/15931 | 429 | 327 | 327 | 249 | 159 | 1 | 75/12/2/0 | **0** | 16001 |
| burning_ship | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 2903/8138/15937 | 473 | 388 | 388 | 188 | 112 | 1 | 63/11/1/0 | **0** | 15032 |
| burning_ship3 | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 785/7505/15952 | 235 | 115 | 115 | 461 | 374 | 0 | 87/0/0/0 | **0** | 16001 |
| burning_ship3 | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 2659/7648/15960 | 251 | 151 | 151 | 425 | 317 | 0 | 108/0/0/0 | **0** | 11689 |
| burning_ship3 | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 7848/11479/15958 | 363 | 252 | 252 | 324 | 207 | 0 | 115/1/1/0 | **0** | 16001 |
| celtic | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 504/2830/14650 | 1 | 50 | 50 | 526 | 421 | 0 | 105/0/0/0 | **0** | 4870 |
| celtic | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 1691/4212/15983 | 0 | 47 | 49 | 527 | 404 | 0 | 123/0/0/0 | **0** | 9813 |
| celtic | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 5181/7459/15617 | 4 | 54 | 58 | 518 | 403 | 0 | 115/0/0/0 | **0** | 6470 |
| buffalo | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 135/3095/15843 | 0 | 5 | 6 | 570 | 550 | 0 | 20/0/0/0 | **0** | 424 |
| buffalo | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 453/3475/14596 | 1 | 10 | 10 | 566 | 536 | 0 | 30/0/0/0 | **0** | 1251 |
| buffalo | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 1272/4204/15430 | 6 | 8 | 10 | 566 | 538 | 0 | 28/0/0/0 | **0** | 7956 |
| perpendicular_mandelbrot | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 872/7661/15991 | 474 | 402 | 402 | 174 | 101 | 1 | 56/11/5/0 | **0** | 16001 |
| perpendicular_mandelbrot | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 2671/9654/15976 | 472 | 406 | 407 | 169 | 103 | 1 | 47/15/3/0 | **0** | 16001 |
| perpendicular_mandelbrot | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 8018/11946/15982 | 532 | 483 | 483 | 93 | 40 | 4 | 29/17/3/0 | **0** | 16001 |
| perpendicular_burning_ship | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 410/7307/15888 | 295 | 160 | 160 | 416 | 335 | 0 | 81/0/0/0 | **0** | 3110 |
| perpendicular_burning_ship | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 1395/7316/15786 | 296 | 190 | 190 | 386 | 287 | 0 | 98/1/0/0 | **0** | 16001 |
| perpendicular_burning_ship | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 4356/9702/15935 | 356 | 228 | 228 | 348 | 259 | 0 | 88/1/0/0 | **0** | 16001 |
| celtic_mandelbar | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 979/5564/15938 | 53 | 28 | 28 | 548 | 463 | 0 | 85/0/0/0 | **0** | 5727 |
| celtic_mandelbar | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 3066/7457/15791 | 76 | 35 | 39 | 537 | 427 | 0 | 110/0/0/0 | **0** | 14006 |
| celtic_mandelbar | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 9417/12075/15986 | 198 | 104 | 106 | 470 | 326 | 0 | 144/0/0/0 | **0** | 16001 |
| perpendicular_celtic | Auto-Zoom | 2^100 (1e30) | 16000 | f64 | 235/6644/15909 | 186 | 55 | 55 | 521 | 480 | 0 | 41/0/0/0 | **0** | 618 |
| perpendicular_celtic | Auto-Zoom | 2^332 (1e100) | 16000 | f64 | 694/6860/15980 | 196 | 60 | 61 | 515 | 456 | 0 | 59/0/0/0 | **0** | 16001 |
| perpendicular_celtic | Auto-Zoom | 2^997 (1e300) | 16000 | floatexp/f64 | 2025/7725/15800 | 227 | 89 | 89 | 487 | 409 | 0 | 78/0/0/0 | **0** | 2165 |
| heart | Auto-Zoom (entartet) | 2^100 (1e30) | 16000 | f64 | 16000/16000/16000 | 449 | 449 | 576 | 0 | 0 | 0 | 0/0/0/0 | **0** | 16001 |

**Ergebnis: 0 echte Fehler in allen 46 Läufen**, auch bei 1e300 im gemischten Pfad floatexp/f64.

## 3. Befunde

1. **Holomorphe Formeln** (Mandelbrot, Multibrot 3–5, Tricorn) an Misiurewicz-Punkten bis 1e300: alle Pixel exakt gleich. Die Orte sind leicht (n ≈ 40–830, keine Minibrots), prüfen aber die Zahlentypen bis in den gemischten Pfad.
2. **Auto-Zoom bei holomorphen Formeln entartet:** Der Auto-Zoom nach §9 auf das tiefste Pixel läuft in Minibrots; mit fester Iterationsgrenze (16.000 bzw. 64.000) enden alle Orte entartet (alle Pixel bei max_iter), genau wie in §9 gewarnt. Auch „nur Pixel unter der halben Grenze“ hilft nicht: Ab ≈ 2⁶⁴ liegen alle Randpixel darüber, der Zoom pendelt. Deshalb die Misiurewicz-Mitten (Mandelbrot c = i, Tricorn c = −2, Multibrot d: c^(d−1) = ω − 1, mit WP1 berechnet). **Offen:** harte holomorphe Orte nahe tiefer Minibrots (Periode ≥ 1.000) brauchen max_iter ≥ 10⁵–10⁶; die Grundwahrheit kostet dann ≈ 1 min je 32×18-Bild bei 1e300 (Gesamtlauf `#[ignore]`) — oder ein Auto-Zoom mit wachsender Iterationsgrenze wie in K5 (`tests/validate.rs`, Szenen bis 2e333).
3. **Betragsformeln** (Burning Ship & Co.) per Auto-Zoom bis 1e300 (Grenze 16.000): 0 echte Fehler. Ein großer Teil der Abweichungen ist **präzisionschaotisch** (Grundwahrheit ändert sich mit +128 Bit: Buffalo ≈ 95 %, Celtic/Celtic Mandelbar ≈ 75 %, Burning Ship ≈ 25 %). Das ist die bekannte Eigenschaft dieser Formeln ([formeln.md](../spec/formeln.md) §5.1, [perturbation-rebasing.md](../herleitung/perturbation-rebasing.md) §5), keine Schwäche des Werkzeugs: Dort ist kein Ergebnis bestimmbar. Weitere 10–25 % sind „unbestimmt“ schon bei 10⁻¹² Pixel (transientes Chaos). Für eine schärfere Prüfung braucht es ruhigere Orte (kleinere Iterationsgrenze, z. B. die `CALM_SPOTS` aus `tests/validate.rs`).
4. **f64-begrenzt** (1–4 Pixel je Lauf bei Burning Ship und Perpendicular Mandelbrot): innen in der Grundwahrheit, im Deep-Weg bei n ≈ 1.600–14.000 entkommen; stabil bei +128 Bit, aber unter Rauschen auf f64-Niveau (2⁻⁵³ je Schritt, 24 Saaten) ebenfalls entkommen. Das ist das „präzisionschaotische Innere“ aus V1. Ein Pixel brauchte 24 statt 8 Saaten, um als f64-begrenzt erkannt zu werden; ohne Detektor ist die Grenze zwischen „f64-begrenzt“ und „echt“ statistisch. Mit Σ (WP4a) würden diese Pixel markiert.
5. **Heart:** Der Auto-Zoom findet nur bei 1e30 einen Ort, und dieser ist entartet (alle Pixel bei max_iter). Tiefer pendelt die Suche. Heart fehlt bei 1e100/1e300.
6. **Tricorn 3:** kein Misiurewicz-Punkt in geschlossener Form; nur der (entartete) Auto-Zoom-Ort bei 1e30.
7. **Zahlentypen:** bis 1e100 f64, bei 1e300 der gemischte Pfad floatexp/f64; beide ohne echte Fehler.

## 4. Offene Punkte für Welle B/C

- **Julia-Modus:** Die Grundwahrheit kann ihn schon (`DeepFamilyTruth::julia`, z₀ = Pixel, c fest); der Prüfling fehlt, bis WP4a den Julia-Weg liefert (`validate_with(loc, w, h, label, renderer)`). Orte: E2-Orte (c im Kern p = 702, c = i, c = −1) und je drei weitere je Formel (Abnahme WP4a).
- **Σ und markierte Pixel:** Sobald der Deep-Weg Σ je Pixel und `APPROX` liefert, ersetzt `10·max(Σ, 10⁻¹³)` die Radiusleiter, und „f64-begrenzt“ wird zu „markiert“ (Detektor) bzw. Fehlalarm.
- **Neue Klassen** (K3–K9): je Formel ein `Truth` (mit `fz_num::Elem`/`CFixed`; für Konvergenz-Formeln `Outcome::Converged` mit Wurzelindex) und ein Renderer. Für transzendente Formeln gilt die Festkomma-Grenze |x| < 2⁶⁴ (`e^z` ab Re z > 43,7; Fluchtgrenzen 50 liegen darüber, siehe [elementarfunktionen.md](../herleitung/elementarfunktionen.md) §7).
- **Harte Orte** (§9 Punkt 2) und Auto-Zoom mit wachsender Iterationsgrenze für holomorphe Formeln; Heart und Tricorn 3 tiefer.
- **Gegenprobe GPU ↔ CPU** (§9 Punkt 3) über einen GPU-Renderer im selben Werkzeug.

## 5. Welle B (P4-B): Julia-Modus K1/K2, Kehrwert-Mandelbrot, Lambda

- **Stand:** 2026-12-05. **Code:** [ADR 005](../entscheidungen/005-referenzsaetze-hilfswerte-detektor.md), Herleitung [paramap.md](../herleitung/paramap.md).
- **Tests:** [`crates/fz-core/tests/julia_deep.rs`](../../crates/fz-core/tests/julia_deep.rs) (CPU gegen Festkomma-Wahrheit; eigene Wahrheit für Julia, Kehrwert über Ganzzahl-Kehrwert, Lambda direkt in z), [`crates/fz-gpu/tests/gpu/t_julia.rs`](../../crates/fz-gpu/tests/gpu/t_julia.rs) (GPU gegen CPU), [`crates/fz-engine/tests/engine.rs`](../../crates/fz-engine/tests/engine.rs) (`gpu_matches_cpu` mit tiefer Julia-Ansicht und Kehrwert), UI-Skript [`crates/fz-app/scripts/p4-tiefzoom-julia.json`](../../crates/fz-app/scripts/p4-tiefzoom-julia.json).
- **Bewertung** wie §1, ergänzt um die Rauschprobe aus `tests/validate.rs` (V1): Eine Abweichung ist „präzisionschaotisch“, wenn die Wahrheit mit +128 Bit oder mit Rundungsrauschen 2⁻⁵³/2⁻⁸⁰/2⁻¹²⁰ je Schritt (24 Saaten je Stufe) anders ausfällt; „im Radius“, wenn sie sich auf Kreisen mit Radius ≤ max(10·Σ, 10⁻⁸) Pixel ändert. Σ kommt jetzt aus dem Detektor (`DeepOptions::detect`, paramap.md §3); markiert = entkommen und Σ > 10⁻³ Pixel.

### 5.1 Was jetzt tief ist

| Formel × Modus | CPU | GPU | flach (Pixelabstand ≥ max(\|Mitte\|,1)·2⁻²⁰) |
|---|---|---|---|
| 15 Deep-Formeln, Parameterebene | wie V1 | wie V1 | Deep (wie V1) |
| 15 Deep-Formeln, **Julia-Modus** | Deep: Mitte + kritischer Orbit, BLA je Spur (Potenzformeln), f64 bis 2⁻³⁰⁰, darunter gemischt | Deep: alle Typen der Leiter, Spuren im Orbitpuffer | Standard-Weg wie V1 |
| **Kehrwert-Mandelbrot** | Deep: Mandelbrot-Weg bei 1/p, exakte Abbildung, BLA, Kernsuche im c-Raum | Deep: Abbildung in f32 bzw. double-float (DF-Division) | Standard-Weg wie V1 (auch wenn das Bild den Pol berührt) |
| **Lambda** (Parameterebene) | Deep: Mandelbrot-Weg bei μ(c), Fluchttest über z = ½ − w/c | Deep | Standard-Weg wie V1 |
| **Lambda-Julia** | Deep: Mandelbrot-Julia bei μ(k), Ähnlichkeit | Deep | Standard-Weg wie V1 |
| Potenzturm | – (braucht den Deep-Weg der Exponentialformel, K7, Welle C) | – | Standard-Weg |

Die Grenze „Genauigkeitsgrenze“ entfällt für alle Zeilen außer dem Potenzturm (`fz_engine::precision_limited`, Test `precision_limit_depends_on_compute_path`).

### 5.2 CPU gegen die Wahrheit (32×18 Pixel, Release, 4 Threads)

**Orte:** E2-Orte (z² + c mit c = Kern p = 702, c = i, c = −1, Mitte auf J per Rückwärtsiteration in Festkomma, Versatz 0,37/0,22 Pixel) bei 10⁻³⁰, 10⁻⁶⁰, 10⁻³⁰⁰; je Formel ein Auto-Zoom (c = Vorgabe der Formel, ×64 je Stufe auf das tiefste entkommene Pixel, Iterationen wachsen mit) mit Zwischenständen bei 10³⁰, 10¹⁰⁰, 10³⁰⁰. Gesamtlauf `julia_all` 203 s, `k3_all` 102 s.

| Formel / Modus | Orte (Zoom) | Zahlentyp | Pixel | exakt | abweichend | präz.-chaot. | im Radius | markiert | **echt** | max Σ (unmarkiert, Pixel) |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Mandelbrot / Julia | 12 (E2: 1e29, 1e59, 1e299 je c; Auto-Zoom 1e29, 1e99, 1e299) | F64+BLA, Mixed+BLA | 6912 | 6876 | 28 | 28 | 0 | 0 | **0** | 2,2·10⁻¹⁰ |
| Multibrot 3 / Julia | 3 (1e29, 1e99, 1e299) | F64+BLA, Mixed+BLA | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 9,7·10⁻¹¹ |
| Multibrot 4 / Julia | 3 | F64+BLA, Mixed+BLA | 1728 | 1723 | 4 | 4 | 0 | 0 | **0** | 1,1·10⁻¹⁰ |
| Multibrot 5 / Julia | 3 | F64+BLA, Mixed+BLA | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 8,1·10⁻¹¹ |
| Tricorn / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 3,9·10⁻¹¹ |
| Tricorn 3 / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 2,1·10⁻¹¹ |
| Burning Ship / Julia | 3 (max_iter 200.000) | F64, Mixed | 1728 | 813 | 915 | 915 | 0 | 0 | **0** | 4,4·10⁻¹¹ |
| Burning Ship 3 / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 1,9·10⁻¹¹ |
| Celtic / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 1,8·10⁻¹¹ |
| Buffalo / Julia | 3 | F64, Mixed | 1728 | 1722 | 6 | 6 | 0 | 0 | **0** | 1,8·10⁻¹¹ |
| Perpendicular Mandelbrot / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 7,5·10⁻¹¹ |
| Perpendicular Burning Ship / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 2,0·10⁻¹¹ |
| Herz-Mandelbrot / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 9,2·10⁻¹² |
| Celtic Mandelbar / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 1,6·10⁻¹¹ |
| Perpendicular Celtic / Julia | 3 | F64, Mixed | 1728 | 1728 | 0 | 0 | 0 | 0 | **0** | 2,4·10⁻¹¹ |
| Kehrwert-Mandelbrot | 3 (1e29, 1e99, 1e299) | F64+BLA, Mixed+BLA | 1728 | 1710 | 16 | 0 | 16 | 0 | **0** | 3,3·10⁻¹¹ |
| Lambda (Parameterebene) | 3 (1e29, 1e99, 1e299) | F64+BLA, Mixed+BLA | 1728 | 1598 | 104 | 0 | 104 | 0 | **0** | 8,3·10⁻¹⁰ |
| Lambda-Julia | 3 (1e29, 1e99, 1e299) | F64+BLA, Mixed+BLA | 1728 | 1728 | 0 | 0 | 0 | 576 | **0** | 6,5·10⁻¹¹ |

**Ergebnis: 63 Orte bis 10⁻³⁰⁰, 0 echte Fehler**, alle Zahlentypen (f64, gemischt, mit und ohne BLA je Spur). Kein entkommenes Pixel mit Fehler außerhalb des gemeldeten Radius; Σ ≤ 8,3·10⁻¹⁰ Pixel. Viele Auto-Zoom-Orte sind nach §9 „entartet“ (geringe Spannweite von n; bei Julia-Mengen nahe J typisch), sie prüfen trotzdem Spuren und Zahlentypen. Dazu:

- **Fall des Nutzers** (c ≈ 0,0642142269 + 0,2550177642i, Mitte auf J): 10¹⁴, 10⁵⁰, 10³⁰⁰ in der GPU-Gegenprobe (5.3) und in der App (5.5).
- **Unabhängige Gegenprobe** mit der Grundwahrheit von P4-A (`examples/deepcheck.rs`, `DeepFamilyTruth::julia`, `validate_with` mit diesem Deep-Weg als Renderer; Test `julia_crosscheck_with_deepcheck_truth`): E2-Orte c = i und c = −1 bei 10⁻³⁰, c = i bei 10⁻³⁰⁰, je 144 von 144 Pixeln exakt gleich.
- **Julia zu c im Minibrot-Kern p = 20.353** (K5-Ort 1e97, c hochgenau, Bild nahe 0 bei 10⁴⁸,⁷): Die übliche Wahrheit (log2(1/s) + 128 Bit) ist hier selbst präzisionschaotisch, erst mit +1024 Bit stimmt sie; dann stimmen Deep-Weg (CPU und GPU, 96×54) und Wahrheit (16×9) in allen Pixeln überein (alle innen bis 400.000). Jeder Durchgang des Orbits nahe 0 kostet hier ≈ 160 Bit.
- **Flacher Zoom wie V1** (`flat_like_v1`, 64×36): Deep-Weg erzwungen gegen den Standard-Weg (f64) bei der Standardansicht von Lambda, Kehrwert (Zoom 8), Julia z² + c, Burning-Ship-Julia, Lambda-Julia: **0 von 2.304 Pixeln** mit anderer Art oder |Δn| > 1.

### 5.3 GPU gegen CPU (RTX 3060, Vulkan, 192×108, `t_julia.rs`)

Abnahme ADR 004 für die Genauigkeitsstufen: höchstens 0,05 % stabile Fehler. μ-Lesart: GPU-Ergebnis bei der CPU auch um 1e-2 Pixel verschoben nicht zu finden; K5-Lesart: zusätzlich ist das CPU-Ergebnis bei 1e-8 Pixel Verschiebung fest. An chaotischen Orten (Minibrot weit unter Pixelgröße, präzisionschaotisches Inneres) ist nur die K5-Lesart aussagekräftig.

| Ort | dfexp μ / K5 | dfexp+bla μ / K5 |
|---|---:|---:|
| Julia z²+c, c des Nutzers, 1e14 | 0 / 0 | 0 / 0 |
| Julia z²+c, c des Nutzers, 1e50 | 0 / 0 | 0 / 0 |
| Julia z²+c, c = i, 1e300 | 0 / 0 | 0 / 0 |
| Julia Multibrot 3, 1e29 | 0 / 0 | 0 / 0 |
| Julia Celtic, Herz, Perpendicular Mandelbrot, Buffalo, 1e29 | 0,014 % / 0 (Celtic), 0 / 0, 0 / 0, 0,28 % / 0 (Buffalo) | – (keine BLA) |
| Lambda-Julia, 1e29 | 0 / 0 | 0 / 0 |
| Kehrwert aus K5 1e30 / 1e60 | 1,19 % / 0 · 0,71 % / 0 | 1,90 % / 0 · 1,09 % / 0 |
| Lambda aus K5 1e30 / 1e60 | 1,17 % / 0 · 0,70 % / 0 | 1,87 % / 0 · 1,09 % / 0 |
| Kehrwert, Lambda (Auto-Zoom 1e29, chaotisch) | 1,35 % / 0 · 8,4 % / 0 | 2,6 % / 0 · 11 % / 0 |

- **Alle Double-Float-Läufe: 0 stabile Fehler nach K5-Lesart**; im Julia-Modus der Potenzformeln auch nach μ-Lesart 0. Die K3-Orte sind chaotisch (Pixel jenseits einer Minibrot-Periode); dieselbe Mandelbrot-Ansicht (K5 1e30, Parameterebene) zeigt GPU ≠ CPU bei 144 von 20.736 Pixeln, die Kehrwert-Fassung bei 252 – gleiche Größenordnung, die Abbildung fügt nichts hinzu.
- Die f32-Typen (`f32`, `f32r`) sind wie in der Parameterebene nur informativ (Julia z² + c: 0–1 abweichende Pixel; K3 an chaotischen Orten 13–48 %, ADR 004 maß für `f32r+bla` bei 1e30 10,9 % nach K5-Lesart).
- **Engine** (`gpu_matches_cpu`, 192×108, ganze Rechnung über `Engine`): Julia z² + c beim Fall des Nutzers (10¹⁴): GPU „f32 · Julia“ gegen CPU „f64 · Julia“ 0 abweichende Pixel; Kehrwert bei 2⁴⁰: 0 stabile Fehler.
- **Fehler gefunden und behoben:** Die komplexe Division in double-float (`cd_div`) war auf der NVIDIA-Karte nur auf 2⁻²⁴ genau, weil der Compiler `b·(a/b)` zu `a` vereinfachte. Mit dem `ONE`-Schutz: 2⁻⁴⁶ (Test `wgsl_complex_division_is_accurate`); die Kehrwert-Orte gingen von 4–7 % stabilen Fehlern auf 0 (K5-Lesart).
- **Burning-Ship-Julia** an den Auto-Zoom-Orten (c = 0,7439 + 1,1114i, max_iter 200.000): 53 % der Pixel präzisionschaotisch (CPU gegen Wahrheit); GPU ≠ CPU bei 2,5 % nach K5-Lesart, ausschließlich Inneres gegen Entkommen bei n ≈ 4.000–17.000. Für die Abnahme dienen die ruhigen K2-Orte (Celtic, Herz, Perpendicular, Buffalo).

### 5.4 Ein offenes Pixel (Burning-Ship-Julia, Leck im chaotischen Inneren)

Bei der Suche nach ruhigen K2-Orten (Burning-Ship-Julia 10²⁹, Iterationsgrenze 4.000) blieb **ein** Pixel unerklärt: Wahrheit innen, Deep-Weg entkommen bei n = 1.161 (alle drei Rechenwege der CPU gleich, Σ = 3,4·10⁻¹³). Befund: Die Bahn ist chaotisch (f64 und Wahrheit trennen sich nach ≈ 200 Schritten); 400 verrauschte Läufe der Wahrheit (2⁻⁵³) bleiben innen, der Deep-Weg unter Verschiebungen um 10⁻¹⁵ … 10⁻⁹ Pixel (32 Läufe) ebenfalls; nur genau diese Eingabe entkommt. Wir werten es als seltene Realisierung des „Lecks“ im präzisionschaotischen Inneren der Betragsformeln (V1, [betragsformeln.md](../herleitung/betragsformeln.md); P4-A §3 Punkt 4 beobachtete dieselbe Klasse in der Parameterebene). Der Detektor erfasst solche Lecks nicht (Abschätzung erster Ordnung). In den 63 Orten von 5.2 trat kein solches Pixel auf.

### 5.5 In der App (720p-Ansicht, 1600×900-Fenster, RTX 3060)

UI-Skript `p4-tiefzoom-julia.json` (Bildschirmfotos im temporären Arbeitsordner des Agenten, nicht im Repo, Auswahl):

| Ansicht | Rechenweg (Statuszeile) | Zeit | Referenz |
|---|---|---:|---|
| Julia z² + c, c des Nutzers, **2,65·10¹⁴** (V1: „f64 (Grenze)“, Pixelbrei) | CPU „f64 + Sprünge · Julia“ (Kernel noch in Übersetzung), danach GPU „Double-Float + Sprünge · Julia“ | 107 ms / 50 ms | Mitte + kritischer Orbit je 13.902 Werte, 168 Bit, 5 ms |
| dieselbe, 10⁵⁰ | GPU „Double-Float + Sprünge · Julia“ | 1,1 s | Mitte 240 Werte + kritisch 58.712, 280 Bit, 13 ms |
| dieselbe, 10³⁰⁰ | GPU „Double-Float + Sprünge · Julia“ | 1,0 s | Mitte 1.060 + kritisch 529.325 Werte, 1.111 Bit, 0,29 s |
| Kehrwert-Mandelbrot am K5-Ort 1e97 (p = 1/c) | GPU „Double-Float + Sprünge · Kehrwert“ | 0,74 s | Minibrot-Kern p 20.353 (im c-Raum), 448 Bit |
| Lambda am K5-Ort 1e97 | GPU „Double-Float + Sprünge · Lambda“ | 0,63 s | Minibrot-Kern p 20.353 (im μ-Raum) |
| Alt+Klick am Mandelbrot-Ort 1e97 (Pixel neben dem Minibrot) → Julia-Übersicht | GPU „f32“ (flach, Standard-Weg) | 48 ms | c mit 399 Bit übernommen |
| dieselbe Julia-Menge, 10¹⁰ (Zoom an der Mitte) | GPU „Double-Float + Sprünge · Julia“ | 1,5 s* | Mitte + kritischer Orbit je 9.450 Werte, 399 Bit |
| dieselbe nahe 0, 10⁴⁸,⁵, c hochgenau (480 Bit) | GPU „Double-Float + Sprünge · Julia“ | 2,1 s* | Pixel-Referenz 644.182 Werte + kritischer Orbit |
| dieselbe, c als f64 | GPU „Double-Float + Sprünge · Julia“ | 0,2 s* | kritischer Orbit entkommt nach 3.231 Werten |

* gemessen, während parallel `cargo test --workspace` die GPU nutzte.

- Kein Hinweis „Grenze der Rechengenauigkeit“ bei diesen Ansichten (`precision_limit = false`); die Bilder sind scharf. Kehrwert und Lambda zeigen am transformierten K5-Ort dasselbe Minibrot wie die Mandelbrot-Ansicht.
- **c in Hochpräzision zählt:** Julia-Menge nahe 0 bei 10⁴⁸,⁵ zu c = Pixel neben dem Minibrot p = 20.353 (Alt+Klick am K5-Ort 1e97): Mit c in voller Präzision zeigt das Bild die eingebetteten Kopien des Minibrots (n ≈ 208.700, J_c nahe 0 ähnelt M nahe c), mit c als f64 ist es einfarbig (alle Pixel entkommen nach 3.230 Schritten: das f64-c liegt um ≈ 10⁻¹⁷ daneben, weit außerhalb des 10⁻⁹⁷ großen Minibrots).
- **Bildschirmfotos** (temporärer Arbeitsordner des Agenten, nicht im Repo): `ui1/01-julia-nutzer-1e14.png`, `02-…-1e16`, `03-…-1e50`, `04-…-1e300`; `p4b-ui2/05-mandelbrot-k5-1e97.png`, `06-kehrwert-1e97`, `07-lambda-1e97`, `08-altklick-julia-uebersicht`, `09-altklick-julia-1e10`, `10-julia-c-hochgenau-1e48`, `11-julia-c-f64-1e48`.
- **AMD-iGPU** (`FZ_ADAPTER=amd`, Kompatibilität): alle Ansichten auf der GPU mit „Double-Float + Sprünge“ und dem jeweiligen Zusatz (Julia 10⁵⁰ 2,5 s, 10³⁰⁰ 3,6 s, Kehrwert 2,5 s, Lambda 2,4 s). Bildschirmfotos kamen mit dem AMD-Adapter nicht an (Fenster auf dem NVIDIA-Bildschirm), die Rechnungen liefen fertig.

### 5.6 Befunde

1. **Der kritische Orbit muss `max_iter` abdecken** (oder entkommen sein). In der App rechnete eine Ansicht mit 400.000 Iterationen über einen kritischen Orbit von 200.000 Werten (Referenz vor der automatischen Iterationserhöhung). Nach dessen Ende startete das Pixel mit makroskopischem δ wieder bei `K_0 = 0`; als die Bahn später in einem Schritt aus makroskopischem Abstand bis auf ≈ 10⁻⁴⁹ an 0 herankam, löschte `K_m + δ` die Lage aus, und Innenpixel entkamen bei n ≈ 203.000. Behoben: `reference::critical_covers` in `check_reuse` (`ReuseRefusal::CriticalTooShort`) und `RefTask::usable_for`; Einheitstest `julia_reference_reuse_rules`. Für die Startspur gilt die Regel nicht (ihr Ende ist harmlos, E2).
2. **Entartete Orte und der Detektor:** Bei Lambda-Julia 10³⁰⁰ entkommen alle Pixel zusammen mit der Referenz (n = 609). Der Detektor markiert alle (Σ ≈ 10¹⁹³): Die Referenz endet, solange die Pixel noch dicht beieinander liegen, die direkte Rechnung danach kann sie nicht mehr trennen (Plan §2.4 Punkt 5). Die Ergebnisse stimmen trotzdem mit der Wahrheit (ein glatter Farbstreifen). Das ist das gewünschte Verhalten; die Engine würde hier wie V1 das tiefste Pixel als neue Referenz nehmen.
3. **Julia bei c in tiefen Minibrots** braucht mehr Präzision als „Zoom + 64 Bit“ für die Grundwahrheit (siehe 5.2); der Deep-Weg (Referenzen mit Zoom + 64 + 40 Bit, mindestens die Bits von c) war dort richtig.
4. **Kosten:** Der kritische Orbit ist bei c im Inneren von M so lang wie `max_iter` (Fall des Nutzers bei 10³⁰⁰: 529.325 Werte, 0,29 s bei 1.111 Bit); er wird über alle Ansichten mit demselben c wiederverwendet, beim Verschieben einer Julia-Ansicht rechnet nur die Startspur neu.

### 5.7 Offen für Welle C

- **Potenzturm:** braucht den Deep-Weg der Exponentialformel (K7, WP4b); die Elementarfunktionen aus WP1 sind da.
- **Nachreferenzen und Rückfall „exakt“** (ADR 005, Einstellung `Unrepaired`) für Klassen ohne festes Rebasing-Ziel; im Julia-Modus K1/K2 nicht nötig.
- **Detektor in der App:** Σ läuft nur im Validierungspfad (doppelte Kosten); für K6–K8 wird er gebraucht.
- **Verfeinerung der Referenz bei K3** nimmt das Pixel über die lokale Ähnlichkeit (genügt als Startpunkt); eine exakte Abbildung des Pixels in den Arbeitsraum wäre sauberer.
- **Distanzschätzung** im Julia-Modus und für Kehrwert/Lambda (Kettenregel, Plan §4.2) ist nicht umgesetzt (V1 hatte sie dort auch nicht).

## 6. Welle C, Paket C1: Newton, Halley, Nova, Magnet (K4/K5)

- **Stand:** 2026-12-05. **Code und Herleitung:** [k4k5-rational.md](../herleitung/k4k5-rational.md); Absprachen [p4-welle-c-absprachen.md](p4-welle-c-absprachen.md).
- **Werkzeug:** `deepcheck rational-find <formel> [ziele] [julia_re julia_im]` (Auto-Zoom; `FZ_START="re,im,zoom"` als Startansicht, `FZ_CAP` Iterationsgrenze; je Ort die Ball-Periode des nächsten Minibrots), `deepcheck rational-check <formel> <re> <im> <zoom_log2> <max_iter> [BxH] [julia_re julia_im]` (beide Zahlenwege gegen die Wahrheit), `deepcheck rational-minibrot` (Kern-Kette, Versuch). Grundwahrheit `RationalTruth` (`examples/deepcheck_parts/rational.rs`): Spezifikationsformeln in `CFixed` mit `log2(1/s) + 128` Bit, unabhängig von `hpstep`. Tests: `fz-core/tests/rational_deep.rs` (schnell, 16×9), `fz-gpu/tests/gpu/t_rational.rs` (GPU = CPU).
- **Bewertung** wie §1/§5; `Outcome::close` verlangt bei konvergierten Pixeln jetzt gleiche Wurzel **und** |Δn| ≤ 1. Prüflinge: „Σ“ = floatexp mit Detektor (markiert = Σ > 10⁻³ Pixel), „schnell“ = gemischter Pfad f64/floatexp wie in der App. Beide liefern in allen Läufen dieselben Ergebnisse.

### 6.1 Was jetzt tief ist

| Formel × Modus | CPU | GPU | flach (Pixelabstand ≥ max(\|Mitte\|,1)·2⁻²⁰) |
|---|---|---|---|
| Newton z³−1, z⁴−1, z⁵−1, z³−2z+2, z⁸+15z⁴−16, Halley z³−1 (Pixelebene) | Deep: allgemeine Pixelschleife, f64/floatexp | Deep: `dfexp` (CD) | Standard-Weg wie V1 |
| Nova, Magnet I, Magnet II, Parameterebene | Deep mit Spuren der kritischen Punkte | Deep `dfexp` | Standard-Weg wie V1 |
| Nova, Magnet I, Magnet II, Julia-Modus | Deep | Deep `dfexp` | Standard-Weg wie V1 |

`fz_engine::precision_limited` meldet für alle diese Orte keine Grenze mehr (Test `precision_limit_depends_on_compute_path`).

### 6.2 CPU gegen die Wahrheit (32×18 Pixel, Release, 3–8 Threads)

Orte: Auto-Zoom (`rational-find`) bei 10³⁰ / 10¹⁰⁰ / 10³⁰⁰. Spalten je Ort: max_iter, n der Wahrheit (min/mittel/max), innen, exakt bzw. |Δn| ≤ 1 (von 576), abweichend → davon erklärt, **echte Fehler**, Referenzlänge (Startspur). Jede Zeile gilt für beide Prüflinge (identische Zahlen), markiert war kein Pixel.

| Formel / Modus | Zoom | max_iter | n | innen | exakt / \|Δn\|≤1 | abw. (erklärt) | echt | Ref. |
|---|---|---:|---|---:|---|---|---:|---:|
| Newton z³−1 | 1e30 | 400 | 172/177/202 | 0 | 576 / 576 | 0 | **0** | 211 |
| | 1e100 | 1.600 | 565/571/592 | 0 | 576 / 576 | 0 | **0** | 594 |
| | 1e300 | 3.200 | 1742/1748/1765 | 0 | 576 / 576 | 0 | **0** | 1759 |
| Newton z⁴−1 | 1e30 | 800 | 320/327/393 | 0 | 576 / 576 | 0 | **0** | 354 |
| | 1e100 | 1.600 | 921/926/962 | 0 | 576 / 576 | 0 | **0** | 968 |
| | 1e300 | 6.400 | 2909/2913/2945 | 0 | 576 / 576 | 0 | **0** | 2950 |
| Newton z⁵−1 | 1e30 | 800 | 485/495/563 | 0 | 576 / 576 | 0 | **0** | 541 |
| | 1e100 | 3.200 | 1467/1477/1549 | 0 | 576 / 576 | 0 | **0** | 1530 |
| | 1e300 | 6.400 | 4212/4228/4300 | 0 | 576 / 576 | 0 | **0** | 4257 |
| Newton z³−2z+2 | 1e30 | 400 | 117/119/129 | 0 | 576 / 576 | 0 | **0** | 154 |
| | 1e100 | 800 | 390/393/418 | 4 | 576 / 576 | 0 | **0** | 488 |
| | 1e300 | 3.200 | 1151/1153/1164 | 0 | 576 / 576 | 0 | **0** | 1203 |
| Newton z⁸+15z⁴−16 | 1e30 | 1.600 | 533/556/646 | 0 | 576 / 576 | 0 | **0** | 637 |
| | 1e100 | 3.200 | 1993/2015/2083 | 0 | 576 / 576 | 0 | **0** | 2077 |
| | 1e300 | 12.800 | 5711/5733/5804 | 0 | 575 / 576 | 0 | **0** | 5800 |
| Halley z³−1 | 1e30 | 200 | 83/84/90 | 0 | 576 / 576 | 0 | **0** | 96 |
| | 1e100 | 800 | 265/266/272 | 0 | 576 / 576 | 0 | **0** | 285 |
| | 1e300 | 1.600 | 782/783/793 | 0 | 576 / 576 | 0 | **0** | 807 |
| Nova / Julia (k = Kern der Periode 2, −0,25899 − 0,00835i) | 1e30 | 400 | 162/178/213 | 0 | 576 / 576 | 0 | **0** | 401 |
| | 1e100 | 1.600 | 550/560/592 | 0 | 576 / 576 | 0 | **0** | 1243 |
| | 1e300 | 3.200 | 1623/1635/1674 | 0 | 576 / 576 | 0 | **0** | 3201 |
| **Magnet I / Parameterebene, nahe Minibrot p = 24.808** | 1e30 | 50.000 | 24871/27474/49594 | 21 | 474 / 477 | 99 (alle im Radius 10⁻¹² px) | **0** | 25.001 |
| Magnet I / Julia (k = 1,5 + 0,5i) | 1e30 | 500 | 178/196/257 | 0 | 576 / 576 | 0 | **0** | 252 |
| | 1e100 | 1.000 | 559/577/657 | 0 | 573 / 573 | 3 (Radius 10⁻¹² px) | **0** | 668 |
| | 1e300 | 4.000 | 1636/1650/1724 | 0 | 575 / 575 | 1 (Radius 10⁻¹² px) | **0** | 1709 |
| Magnet II / Parameterebene | 1e30 | 500 | 92/103/131 | 0 | 576 / 576 | 0 | **0** | 138 |
| | 1e100 | 1.000 | 316/325/353 | 0 | 576 / 576 | 0 | **0** | 358 |
| | 1e300 | 2.000 | 980/986/1018 | 0 | 576 / 576 | 0 | **0** | 1013 |
| Magnet II / Julia (k = 1,2 + 0,4i) | 1e30 | 50.000 | 77/80/90 | 203 | 576 / 576 | 0 | **0** | 84 |
| | 1e100 | 50.000 | 273/276/280 | 537 | 576 / 576 | 0 | **0** | 280 |
| | 1e300 | 50.000 | 803/806/815 | 164 | 576 / 576 | 0 | **0** | 815 |

Entartete Auto-Zoom-Orte (alle Pixel praktisch gleiches n; §9) zählen nicht für die Abnahme, waren aber ebenfalls fehlerfrei: Nova-Parameterebene ab der Standardansicht (1e30/1e100/1e300: alle n = 1.986, eine langsam konvergierende Region), Nova-Julia mit k = −0,5 (1e100, n = 111), Magnet I-Parameterebene 1e100/1e300 (alle n = 24.999), Nova-Parameterebene ab dem Minibrot der Periode 2 bei 1e100 und 1e300 (alle n = 99.999, Grenze 200.000).

**Befunde:**
1. **K4:** In allen 18 Läufen sind praktisch alle Pixel exakt gleich (eine Ausnahme mit |Δn| = 1); die Pixel brauchen ≈ 1,75·log2(Zoom) (z³ − 1) bis 5,8·log2(Zoom) (z⁸ + 15z⁴ − 16) Schritte.
2. **K5 nahe Minibrots** (Abnahme „p ≥ 1.000“): Magnet I nahe dem Minibrot der Periode 24.808 bei 10³⁰ (Ball-Periode über das Bild; n bis 49.594, 21 Innenpixel): 0 echte Fehler; 99 abweichende Pixel sind transient-chaotisch (die Wahrheit selbst ändert sich auf einem Kreis von 10⁻¹² Pixel). Nova: siehe 6.3.
3. **Minibrot-Suche für Nova:** Der Auto-Zoom ab der Standardansicht läuft in eine Region langsamer Konvergenz (entartet). Ab dem sichtbaren Minibrot der Periode 2 (Kern −0,258985641 − 0,008348150i, mit Ball-Periode und Newton im Festkomma gefunden) führt er zu Minibrots hoher Periode (6.3). In Novas Konvergenzgebiet findet die Ball-Methode nichts (der kritische Orbit kehrt nicht zu z₀ zurück), deshalb startet die Suche an einem Minibrot.

### 6.3 Nova nahe einem Minibrot der Periode 61.416

Auto-Zoom ab dem Minibrot der Periode 2 (`FZ_START`, Grenze 200.000 Iterationen); am Ziel 10³⁰ liefert die Ball-Methode über das Bild die Periode **61.416** (nächster Kern). 32×18 Pixel, beide Prüflinge (identische Ergebnisse):

| Ort | max_iter | n (Wahrheit) | innen | exakt / \|Δn\|≤1 | abweichend | präz.-chaotisch | unbestimmt (10⁻¹²/10⁻¹⁰ px) | echt | Ref. | Zeit Render Σ / schnell, Wahrheit |
|---|---:|---|---:|---|---:|---:|---|---:|---:|---|
| Nova, Parameterebene, 1e30 | 200.000 | 61758/103427/197007 | 127 | 169 / 177 | 399 | 78 | 318 / 3 | **0** | 148.481 | 7,9 s / 2,9 s, 125 s |

- **0 echte Fehler.** Der Ort ist hochgradig transient-chaotisch (wie Mandelbrot jenseits einer tiefen Minibrot-Periode): Bei 78 Pixeln ändert sich schon die Wahrheit mit 128 weiteren Bits, bei 321 auf einem Kreis von 10⁻¹² bzw. 10⁻¹⁰ Pixel.
- Damit ist die Abnahme „Nova/Magnet nahe Minibrots mit p ≥ 1.000“ (Plan §11.5) für Nova (p = 61.416) und Magnet I (p = 24.808, §6.2) erfüllt.

### 6.4 GPU gegen CPU (`t_rational.rs`, 96×54, K5-Lesart wie §5.3)

Gleicher Referenzsatz für beide, GPU-Kernel `deep/<formel>[/julia]/dfexp` (komplexes double-float mit Exponent).

| Ort | GPU ≠ CPU | stabil (10⁻² px) | **K5-Lesart** | RTX 3060 | AMD iGPU |
|---|---:|---:|---:|---|---|
| Newton z³−1, 1e30 / 1e300 | 0 / 0 | 0 / 0 | **0 / 0** | ✓ | ✓ |
| Newton z⁴−1, 1e100 | 0 | 0 | **0** | ✓ | ✓ |
| Newton z⁵−1, 1e30 | 0 | 0 | **0** | ✓ | ✓ |
| Newton z³−2z+2, 1e100 | 0 | 0 | **0** | ✓ | ✓ |
| Newton z⁸+15z⁴−16, 1e100 | 1 | 1 | **0** | ✓ | ✓ |
| Halley z³−1, 1e300 | 0 | 0 | **0** | ✓ | ✓ |
| Magnet II, 1e30 | 4 | 4 | **0** | ✓ | ✓ |
| Nova-Julia (k = −0,5), 1e100 | 0 | 0 | **0** | ✓ | ✓ |
| Magnet I-Julia, 1e100 | 41 (AMD 43) | 40 (41) | **0** | ✓ | ✓ |

- **Abnahme ADR 004 erfüllt:** 0 stabile Fehler nach K5-Lesart auf beiden GPUs (Grenze 0,05 %). Die stabilen Abweichungen nach μ-Lesart liegen an transient-chaotischen Stellen (die CPU selbst ist dort bei 10⁻⁸ px Verschiebung nicht fest).
- **TDR:** Der Regler hält die Submits bei der Zielzeit (16 ms); der Test prüft < 400 ms je Submit. Keine Ringe, keine Blockfehler.
- **AMD-iGPU** (`FZ_TEST_GPU=AMD`, Vulkan, Treiber 26.5.2): alle Kernel übersetzen, Ergebnisse wie auf der RTX 3060 (Kompatibilitätsprüfung, einmal).
- **Nahe den tiefen Minibrots** (langsamer Test `rational_gpu_matches_cpu_minibrot`, `--ignored`, 48×27, RTX 3060, 6 s): Nova p = 61.416 (200.000 Iterationen) innen CPU 208 / GPU 203, mittleres n 103.857 / 103.056; Magnet I p = 24.808 (50.000) innen 43 / 38, mittleres n 27.528 / 27.700. Pixelweise weichen 922 bzw. 311 von 1.296 ab – dort ist schon die CPU gegen die Festkomma-Wahrheit transient-chaotisch (§6.3, 399 von 576 Pixeln, alle erklärt); der Test prüft deshalb Innenanteil (±5 % der Pixel) und mittleres n (±10 %).

### 6.5 In der App (720p-Ansicht, 1600×900-Fenster, RTX 3060)

UI-Skript [`crates/fz-app/scripts/p4c1-rational.json`](../../crates/fz-app/scripts/p4c1-rational.json) (je Formel erst die flache Standardansicht, damit der Kernel vorübersetzt ist; Bildschirmfotos im temporären Arbeitsordner des Agenten, nicht im Repo `p4c1/ui1`, `ui2`, `ui3`, `ui5`, `ui6`; Minibrot-Ansichten in `ui6`).

| Ansicht | Rechenweg (Statuszeile) | Zeit | Referenzsatz |
|---|---|---:|---|
| Newton z³−1, 10³⁰ | GPU „Double-Float“ | 0,5 s | Mitte 195 Werte + 3 Wurzelspuren, 2 ms |
| Newton z³−1, 10¹⁰⁰ | GPU „Double-Float“ | 0,17 s | 603 Werte, 5 ms |
| Newton z³−1, 1,34·10³⁰⁰ | GPU „Double-Float“ | 0,47 s | 1.718 Werte, 10 ms |
| Halley z³−1, 1,34·10³⁰⁰ | GPU „Double-Float“ | 3,5 s | 807 Werte, 6 ms |
| Newton z⁵−1, 10¹⁰⁰ | GPU „Double-Float“ | 3,0 s | 1.530 Werte + 5 Wurzelspuren, 66 ms |
| Newton z³−2z+2, 10³⁰⁰ | GPU „Double-Float“ | 4,6 s | 1.203 Werte + 4 Spuren, 13 ms |
| Newton z⁸+15z⁴−16, 10¹⁰⁰ | GPU „Double-Float“ | 16 s (vor der Horner-Form im Kernel) | – |
| Magnet I nahe Minibrot p = 24.808, 10³⁰ (50.000 Iterationen, Automatik aus) | GPU „Double-Float“ | 13,7 s (mit Iterationsautomatik und deren Neustart bis 67 s) | Mitte 25.001 Werte + 3 Spuren |
| Nova nahe Minibrot p = 61.416, 10³⁰ (200.000 Iterationen, Automatik aus) | GPU „Double-Float“ | 47,9 s | Mitte 148.481 Werte + 3 Spuren |
| Magnet I-Julia (k = 1,5 + 0,5i), 10¹⁰⁰ | GPU „Double-Float · Julia“ | 0,6–2,0 s | 668 Werte + 4 Spuren |
| Nova-Julia (k = Kern Periode 2), 10³⁰ / 10³⁰⁰ | GPU „Double-Float · Julia“ | 1,5 s / 1,3 s | 535 bzw. 3.442 Werte + 3 Spuren |

- **Minibrot-Ansichten:** Das Magnet I-Bild zeigt die Minibrot-Struktur mit starkem Pixelrauschen (transient-chaotisch, wie in §6.2/§6.3 gegen die Wahrheit). Das Nova-Bild ist fast schwarz: Die konvergierenden Pixel brauchen n ≈ 6·10⁴ … 2·10⁵, die Konvergenzfärbung läuft bei so großen n in den dunklen Bereich der Palette; GPU und CPU stimmen in Innenanteil und mittlerem n überein (§6.4, langsamer Test). Eine Farbanpassung (z. B. Färbung über log n) ist Sache der Darstellung, nicht des Rechenwegs.
- Kein Hinweis „Grenze der Rechengenauigkeit“ (`precision_limit = false`), Bilder scharf; Newton-Formeln ohne Zusatz in der Statuszeile, Nova/Magnet im Julia-Modus „· Julia“.
- **Iterationen:** Die automatische Tiefenregel der App gibt Newton bei 10³⁰⁰ ≈ 53.000 Iterationen (Pixel brauchen 1.750–6.000); das genügt.
- **CPU-Rückfall:** Springt ein Skript direkt an einen tiefen Ort einer Formel, deren Kernel noch nicht übersetzt ist, rechnet die Vorschau zunächst auf der CPU (`f64/floatexp`); bei 50.000 Iterationen dauert schon die Vorschau Minuten (Magnet II-Julia im ersten Lauf). Beim normalen Zoomen ist der Kernel aus der flachen Ansicht längst übersetzt (`compile::keys_for`).
- Bildschirmfotos blieben nach langen Ansichten teils aus („kam nicht an“, wie in früheren Paketen beobachtet); die fehlenden wurden in eigenen Läufen nachgeholt. Ein Export als Ersatz taugt im Skript nicht: Die Aktion übernimmt die gespeicherten Dialogwerte (hier 4K mit 2× Kantenglättung) und lief bei 50.000 Iterationen in die Zeitgrenze. Parallel rechnende Prozesse anderer Pakete auf derselben GPU verlängerten einzelne Läufe; die Zeiten in der Tabelle stammen aus den ersten beiden Läufen (ui1, ui2) und können durch solche Fremdlast etwas zu hoch sein.

### 6.6 Offen

- **Leistung:** Der GPU-Kernel rechnet jeden Schritt in komplexem double-float mit Normierung (CD); Newton z⁸ + 15z⁴ − 16 (teuerste Delta-Formel) braucht bei 10¹⁰⁰ und 720p 16 s. Möglich: schneller Weg ohne Exponent, solange |δ| im f32-Bereich liegt (wie `deep_scaled.wgsl`), BLA für K5.
- **Tiefere K5-Minibrot-Orte** (Periode ≥ 1.000 bei 10¹⁰⁰/10³⁰⁰) für die Validierung: Die Kern-Kette (`rational-minibrot`) findet in Novas Konvergenzgebiet keine Ball-Periode; der Auto-Zoom ab einem Minibrot liefert solche Orte, kostet aber Minuten.

## 7. Welle C, Paket C2: transzendente Formeln (K7) und GPU-Mathebibliothek

- **Stand:** 2026-12-05. **Herleitung:** [gpu-mathebibliothek.md](../herleitung/gpu-mathebibliothek.md) (`trans.wgsl`: sin, cos, exp, expm1, log, log1p, atan2, sinh, cosh, komplexe und relative Funktionen in f32 und double-float), [k7-transzendent.md](../herleitung/k7-transzendent.md) (Hilfswerte, Delta-Formeln, Faltung auf die Orbits der singulären Werte, Makroschritt, Potenzturm im λ-Raum); Absprachen [p4-welle-c-absprachen.md](p4-welle-c-absprachen.md).
- **Werkzeug:** `fz-core/tests/trans_deep.rs`. Grundwahrheit: jedes Pixel direkt im Festkomma (`CFixed`/`Elem`, Schritte aus `hp_trans`, ohne Delta-Formeln, Rebasing und Hilfswerte) mit `log2(1/s) + 128` Bit. Orte: Auto-Zoom (×2⁸ je Stufe auf das entkommene Pixel mit dem größten n, Iterationsgrenze wächst mit) ab einem Startort je Formel und Modus. Schnelle Tests bis 10³⁰ (`k7_shallow_matches_truth`, `k7_param_1e30`, `k7_julia_1e30`), Gesamtlauf `k7_all_deep` (`#[ignore]`, `FZ_K7_REPORT=1`, 48 min mit 8 Threads). GPU: `fz-gpu/tests/gpu/t_trans.rs` (Genauigkeit der Bibliothek, `k7_gpu_matches_cpu`).
- **Bewertung** wie §1/§5: Ein abweichendes Pixel ist **präzisionschaotisch** (die Wahrheit ändert sich mit 128 weiteren Bit), **unbestimmt** (die Wahrheit ändert sich auf einem Kreis von 10⁻¹² / 10⁻¹⁰ / 10⁻⁸ Pixel oder trifft dort das Deep-Ergebnis), **markiert** (Detektor Σ > 10⁻³ Pixel) oder ein **echter Fehler**. Prüfling ist der gemischte Pfad f64/floatexp wie in der App; der Detektor-Pfad (floatexp mit Σ) läuft mit.

### 7.1 Was jetzt tief ist

| Formel | Parameterebene | Julia-Modus / Pixelebene | Rebasing-Ziel |
|---|---|---|---|
| Sinus c·sin z | Deep | Deep | Orbit von π/2, Faltung `(W + δ) mod π` ohne Vorzeichenbit |
| cosh z + c | Deep | Deep | Orbits von 0 und iπ (Parität) |
| Exponential c·eᶻ | Deep | Deep | Orbit von 0; multiplikativer Schritt bei Re δ < −0,7 |
| Potenzturm c^z | Deep im λ-Raum (λ = Log c, Exponential-Orbit von 0) | – (Formel ohne Julia-Modus) | wie Exponential |
| Glynn z^e + c | – | Deep, e = 1,5 (schneller Weg über √) und beliebiges reelles e | Orbit von 0 |
| Newton sin | – | Deep (Pixelebene) | keins; Perturbation bis zum Spurende, dann direkt |
| Collatz | – | Deep (Pixelebene) | keins; Perturbation, am Spurende direkt |

- **CPU:** f64, solange der Pixelabstand ≥ 2⁻⁴⁰⁰ ist (Julia/Pixelebene 2⁻³⁰⁰), sonst floatexp; läuft ein f64-Schritt über, rechnet das Pixel in floatexp neu. **GPU:** immer `dfexp` (komplexes double-float mit Exponent), Kernel `deep/<formel>[/julia]/dfexp` aus `deep_trans.wgsl` + `trans.wgsl`. Flache Ansichten (oberhalb der f32-Grenze des Standard-Wegs) rechnen weiter wie V1.
- **Referenz:** C1s Referenzsatz (`GenSet`) mit K7-Hilfswerten aus dem Bignum (Sinus: sin Z, cos Z, Faltungsrest W und k; cosh: sinh, cosh, W, k; Exponential/Potenzturm: e^Z; Glynn: Z^e; Newton sin: tan Z, 1/cos² Z; Collatz: sin πZ, cos πZ). Festkomma-Überlauf (`Fixed` < 2⁶³, z. B. `sinh 50`) beendet die Spur vorher („offenes Ende“); die Pixel prüfen ihre Flucht am Vollwert selbst.
- `fz_engine::precision_limited` meldet an diesen Orten keine Grenze mehr; die Statuszeile zeigt „Double-Float“ bzw. „Double-Float · Julia“.

### 7.2 GPU-Mathebibliothek `trans.wgsl` (gemessen, Selbsttest `t_trans.rs`)

Ziel WP6: f32 ≤ 4 ULP, double-float ≤ 2⁻⁴⁴ relativ. Je Funktion 16.384 Zufallsargumente über die ganzen Bereiche, Referenz f64 auf der CPU (Tabelle je Funktion in [gpu-mathebibliothek.md](../herleitung/gpu-mathebibliothek.md) §7). Größter Fehler:

| Gruppe | RTX 3060 (Vulkan) | AMD iGPU (Ryzen 7 5700G, Vulkan, einmal) |
|---|---:|---:|
| f32 (`tf_*`) | 2,42 ULP (`tf_sinh`) | 2,42 ULP |
| double-float reell (`td_*`) | 2⁻⁴⁶,⁰ (`td_cosm1`) | alle double-float-Funktionen ≤ 2⁻⁴⁵,⁰⁶ |
| double-float komplex und relativ (`tc_*`, `tcd_*`) | 2⁻⁴⁴,⁸⁶ (`tc_cosm1c`) | (wie links zusammengefasst) |

**Abnahme WP6 erfüllt** auf beiden GPUs.

Grenzen: double-float ohne Exponent nur für |x| ≥ 2⁻⁸⁰ (darunter fallen die lo-Teile in den subnormalen Bereich) – kleine Werte laufen über die `tcd_*`-Funktionen mit Exponent; Reduktion von sin/cos nur für |x| < 2²⁰.

### 7.3 CPU gegen die Wahrheit (32×18 Pixel, Release, 8 Threads)

Spalten: max_iter, Zahlentyp, n der Wahrheit (min/mittel/max), innen, exakt (von 576), abweichend, davon präzisionschaotisch / unbestimmt (10⁻¹² / 10⁻¹⁰ / 10⁻⁸ px) / markiert, **echte Fehler**, größtes Σ (nicht markierter Pixel, in Pixeln), Referenzlänge.

| Formel / Modus | Zoom | max_iter | Zahl | n | innen | exakt | abw. | chaot. | unbest. | mark. | **echt** | max Σ | Ref. |
|---|---|---:|---|---|---:|---:|---:|---:|---|---:|---:|---:|---:|
| Sinus / Parameter (Start: E5-Ort) | 1e30 | 16.000 | f64 | 1728/1966/3746 | 0 | 502 | 74 | 0 | 74/0/0 | 0 | **0** | 5,6e-11 | 3.120 |
| | 1e100 | 16.000 | f64 | 5508/5758/7244 | 0 | 487 | 89 | 0 | 88/1/0 | 0 | **0** | 1,7e-10 | 6.025 |
| | 1e300 | 64.000 | floatexp | 18539/18835/20491 | 0 | 478 | 98 | 0 | 94/4/0 | 0 | **0** | 5,8e-10 | 19.334 |
| Sinus / Julia c = 1 + 0,2i | 1e30 | 4.000 | f64 | 1085/1111/1281 | 0 | 576 | 0 | 0 | – | 0 | **0** | 3,4e-11 | 1.278 |
| | 1e100 | 8.000 | floatexp | 3162/3193/3462 | 0 | 575 | 1 | 0 | 1/0/0 | 0 | **0** | 1,0e-10 | 3.396 |
| | 1e300 | 32.000 | floatexp | 9576/9595/9740 | 0 | 576 | 0 | 0 | – | 0 | **0** | 3,0e-10 | 9.769 |
| cosh / Parameter | 1e30 | 16.000 | f64 | 3401/3971/7858 | 0 | 473 | 103 | 0 | 98/5/0 | 0 | **0** | 1,1e-10 | 7.146 |
| | 1e100 | 64.000 | f64 | 11219/11572/14530 | 0 | 529 | 47 | 0 | 44/3/0 | 0 | **0** | 3,5e-10 | 14.735 |
| | 1e300 | 64.000 | floatexp | 35404/35948/40135 | 0 | 506 | 70 | 0 | 69/1/0 | 0 | **0** | 1,1e-9 | 37.235 |
| cosh / Julia c = 0,8i | 1e30 | 4.000 | f64 | 795/838/1283 | 0 | 566 | 10 | 0 | 10/0/0 | 0 | **0** | 2,5e-11 | 1.190 |
| | 1e100 | 8.000 | floatexp | 2756/2803/3173 | 0 | 557 | 19 | 0 | 17/2/0 | 0 | **0** | 8,7e-11 | 3.116 |
| | 1e300 | 16.000 | floatexp | 7508/7555/7919 | 0 | 562 | 14 | 0 | 14/0/0 | 0 | **0** | 2,4e-10 | 7.938 |
| Exponential / Parameter (Lauf A) | 1e30 | 64.000 | f64 | 60719/61066/64001 | 269 | 511 | 65 | 9 | 56/0/0 | 0 | **0** | 1,9e-9 | 63.587 |
| Exponential / Parameter (Lauf B) | 1e30 | 8.000 | f64 | 2205/2872/8001 | 253 | 531 | 45 | 10 | 35/0/0 | 0 | **0** | 6,9e-11 | 3.968 |
| Potenzturm / Parameter (Lauf A, Standardansicht) | 1e30 | 64.000 | f64 | 2249/2849/9626 | 213 | 490 | 86 | 0 | 86/0/0 | 0 | **0** | 6,9e-11 | 64.002 |
| Potenzturm / Parameter (Lauf B, „Potenzturm-Spirale“) | 1e30 | 5.588 | f64 | 867/1132/3369 | 222 | 519 | 57 | 0 | 57/0/0 | 0 | **0** | 2,7e-11 | 2.541 |
| Glynn e = 1,5 | 1e30 | 4.000 | f64 | 990/1049/1405 | 0 | 576 | 0 | 0 | – | 0 | **0** | 6,5e-11 | 1.489 |
| | 1e100 | 8.000 | floatexp | 3420/3487/3804 | 0 | 576 | 0 | 0 | – | 0 | **0** | 1,2e-10 | 3.865 |
| | 1e300 | 32.000 | floatexp | 10515/10593/11000 | 0 | 574 | 2 | 0 | 2/0/0 | 0 | **0** | 3,4e-10 | 10.981 |
| Glynn e = 2,3, c = 0,3 + 0,55i | 1e30 | 64.000 | f64 | 434/445/487 | 223 | 576 | 0 | 0 | – | 0 | **0** | 1,4e-11 | 473 |
| Newton sin | 1e30 | 3.200 | f64 | 1035/1049/1079 | 0 | 576 | 0 | 0 | – | 0 | **0** | 0 | 1.051 |
| | 1e100 | 12.800 | floatexp | 4299/4308/4438 | 0 | 576 | 0 | 0 | – | 0 | **0** | 0 | 4.453 |
| | 1e300 | 12.800 | floatexp | 4497/4497/4497 | 0 | 576 | 0 | 0 | – | 0 | **0** | 0 | 4.500 |
| Collatz | 1e30 | 1.200 | f64 | 77/79/86 | 387 | 576 | 0 | 0 | – | 0 | **0** | 4,5e-11 | 81 |
| | 1e100 | 4.800 | floatexp | 385/387/401 | 48 | 576 | 0 | 0 | – | 0 | **0** | 6,4e-9 | 398 |
| | 1e300 | 4.800 | floatexp | 1022/1022/1022 | 0 | 576 | 0 | 0 | – | 0 | **0** | 0 | 1.022 |

Lauf A: erster Gesamtlauf (Exponential ab der Standardansicht mit Iterationsgrenze 64.000, Potenzturm ab der Standardansicht, Exponential-Julia mit c = −0,5 + 0,6i). Lauf B: geltende Startorte (`start()` in `trans_deep.rs`; Potenzturm und Exponential-Julia aus `docs/orte/orte-community.json`). Zeit je Zeile (32×18): Referenz bis 3,5 s, Pixel bis 2,2 s.

**Entartete Orte** (alle Pixel gleiches n; zählen nicht für die Abnahme, waren aber ebenfalls fehlerfrei): Exponential-Parameterebene 1e100/1e300 (Lauf A: alle n = 63.999, Lauf B: alle n = 3.997), Potenzturm 1e100/1e300 (A: 63.999, B: 2.791), Exponential-Julia in beiden Läufen bei allen drei Tiefen (A: c = −0,5 + 0,6i, n = 4; B: c = 0,9951 + 0,0039i, n = 17), Glynn e = 2,3 bei 1e100/1e300 (n = 584), Newton sin 1e300 (n = 4.497) und Collatz 1e300 (n = 1.022) mit gleichem n, aber unterschiedlichen Wurzeln bzw. Werten. Flach (10⁴, alle Formeln und Modi, `k7_shallow_matches_truth`): 0 echte Fehler.

**Befunde:**
1. **0 echte Fehler** in allen Läufen. Unter den abweichenden Pixeln war keins vom Detektor markiert; das größte Σ eines nicht markierten Pixels lag bei 6,4·10⁻⁹ Pixel.
2. **Transientes Chaos** bestimmt die Abweichungen: Sinus und cosh in der Parameterebene haben 8–18 % Pixel, deren Wahrheit sich schon auf einem Kreis von 10⁻¹² Pixel ändert (Pixel jenseits einer tiefen Kopie, wie Mandelbrot jenseits eines Minibrots). Exponential hat zusätzlich 9–10 präzisionschaotische Pixel (die Wahrheit selbst ändert sich mit 128 Bit mehr). Im Bild ist das Körnung; kein Verfahren kann dort bessere Werte liefern.
3. **Julia-Modus/Pixelebene** sind fast überall exakt (Sinus-Julia, Glynn, Newton sin, Collatz: 574–576 von 576).
4. **Exponential und Potenzturm** sind nur bei 10³⁰ an nicht entarteten Orten geprüft. Der Auto-Zoom (Pixel mit größtem n) läuft in beiden Familien bei größerer Tiefe in einfarbige Gebiete (Exponential-Julia: Cantor-Bündel bzw. c > 1/e; Parameterebene: Inneres nahe der Iterationsgrenze). Rechenweg und Delta-Formeln sind dieselben wie bei 10³⁰ (floatexp ab 2⁻⁴⁰⁰); an den entarteten Orten stimmen alle Pixel.

### 7.4 GPU gegen CPU (`k7_gpu_matches_cpu`, 96×54, K5-Lesart wie §5.3)

Gleicher Referenzsatz für beide; Ort je Formel: CPU-Auto-Zoom bis 10³⁰ (`FZ_K7_GPU_ZOOM`). „stabil“: GPU-Ergebnis bei der CPU auch um 10⁻² Pixel verschoben nicht zu finden; K5-Lesart: zusätzlich ist das CPU-Ergebnis bei 10⁻⁸ Pixel Verschiebung fest. Grenze 0,05 % (2 von 5.184).

| Ort (1e30) | max_iter | GPU ≠ CPU | stabil | **K5-Lesart** | Zeit GPU (mit Übersetzung) / CPU |
|---|---:|---:|---:|---:|---|
| Sinus, Parameterebene | 16.000 | 706 | 698 | **0** | 1.386 ms / 55 ms |
| Sinus, Julia c = 1 + 0,2i | 4.000 | 10 | 10 | **0** | 1.440 ms / 35 ms |
| cosh, Parameterebene | 16.000 | 519 | 513 | **2** | 1.884 ms / 143 ms |
| cosh, Julia c = 0,8i | 4.000 | 127 | 123 | **0** | 1.147 ms / 30 ms |
| Exponential, Parameterebene | 32.000 | 0 | 0 | **0** | 3.629 ms / 1.224 ms |
| Exponential, Julia c = −0,5 + 0,6i | 500 | 0 | 0 | **0** | 2.345 ms / 4 ms |
| Potenzturm | 32.000 | 750 | 531 | **0** | 3.346 ms / 684 ms |
| Glynn e = 1,5 | 4.000 | 8 | 8 | **0** | 2.501 ms / 78 ms |
| Glynn e = 2,3, c = 0,3 + 0,55i | 1.000 | 0 | 0 | **0** | 27 ms / 38 ms |
| Newton sin | 3.200 | 0 | 0 | **0** | 1.527 ms / 32 ms |
| Collatz | 300 | 0 | 0 | **0** | 1.009 ms / 3 ms |

- **Abnahme erfüllt (RTX 3060):** höchstens 2 von 5.184 Pixeln nach K5-Lesart (cosh-Parameterebene, = Grenze 0,05 %), sonst 0. Die vielen μ-stabilen Abweichungen bei Sinus, cosh und Potenzturm liegen an transient-chaotischen Stellen (die CPU selbst ist dort bei 10⁻⁸ px nicht fest; 7.3 Befund 2); eine zweite CPU-Referenz (anderer Mittelpunkt) ändert keines dieser CPU-Ergebnisse (`FZ_K7_DEBUG`), die Abweichung kommt also aus der anderen Rundung (double-float auf f32-Basis gegenüber f64) an Stellen, an denen das Ergebnis bei 10⁻⁸ px Verschiebung springt.
- **Zwei Fehler der ersten GPU-Fassung, behoben** ([k7-transzendent.md](../herleitung/k7-transzendent.md) §4): Exponential-Parameterebene 26 stabile Fehler (systematischer Rundungsfehler des Parameters, C̃ − C, summiert sich im fast parabolischen Inneren zur Flucht) → Vollwert-Schritte nur noch über Referenzwerte aus dem Bignum; Potenzturm 7 stabile Fehler (`e^δ` mit Re δ > 88 läuft in f32 über) → `e^δ` als Mantisse + Exponent.
- **Übersetzung:** Die K7-Kernel brauchen auf Vulkan 1,4–4,3 s (nach dem Entfernen unerreichbarer Funktionen aus dem Quelltext; vorher 2,4–6,3 s). Die Zeiten oben enthalten sie. Die Submits steuert der Regler der Engine (Ziel 16 ms); in keinem Lauf ein TDR.
- **AMD iGPU:** Die Mathebibliothek lief einmal auf der AMD iGPU (7.2). Der K7-Vergleich GPU = CPU war dort **nicht möglich**: Der AMD-Adapter wurde später in der Sitzung weder unter Vulkan noch unter DX12 aufgezählt. Offen (7.7).

### 7.5 In der App (720p-Ansicht, 1600×900-Fenster, RTX 3060)

UI-Skripte im temporären Arbeitsordner des Agenten, nicht im Repo (`p4c2-ui/k7-tiefzoom.json`, `p4c2-ui/k7-exp.json`; je Ort 10³⁰ und 10¹⁰⁰, Orte aus dem CPU-Auto-Zoom), Bildschirmfotos `p4c2-ui/out/01-sine-1e30.png` … `22-collatz-1e100.png`. Erster Lauf jeder Formel mit Kernel-Übersetzung.

| Ansicht | 10³⁰ | 10¹⁰⁰ | Bild (angesehen) |
|---|---:|---:|---|
| Sinus, Parameterebene | 6,0 s (Referenz 42 ms) | 2,8 s | Struktur, Körnung im chaotischen Teil |
| Sinus, Julia | 3,0 s | 1,6 s | saubere Spiralen |
| cosh, Parameterebene | 17,3 s (mit Übersetzung) | 5,4 s | Struktur mit Rauschen |
| cosh, Julia | 2,8 s | 0,9 s | sauber, feine Struktur (10¹⁰⁰) |
| Exponential, Parameterebene | Lauf 1: nach 180 s noch CPU (s. u.); Lauf 2: 30,4 s | Lauf 1: 101 s (entartet, 64.000 Iterationen); Lauf 2: 0,9 s | 10¹⁰⁰ einfarbig (entarteter Ort) |
| Exponential, Julia | Lauf 1: 1,8 s (CPU-Vorschau); Lauf 2: 126 ms | 55 ms bzw. 83 ms | einfarbig (entarteter Ort) |
| Potenzturm | Lauf 1: 129 s (64.000 Iterationen, Referenz am Pixel verfeinert); Lauf 2: 35,2 s | 28,8 s bzw. 1,7 s | 10³⁰: Struktur mit starker Körnung; 10¹⁰⁰: einfarbig (entartet) |
| Glynn e = 1,5 | 6,6 s | 2,8 s | Struktur, einzelne Sprenkel |
| Glynn e = 2,3 | 53 s | 4,1 s | einfarbig (entarteter Ort) |
| Newton sin | 4,9 s | 5,1 s | sauber |
| Collatz | 17 s | 2,6 s | Kopie eines Mini-Mandelbrots |

- Statuszeile „Double-Float“ bzw. „Double-Float · Julia“, `Genauigkeitsgrenze false`, Referenzsatz z. B. Potenzturm „Mitte, 2.792 Werte, 446 Bit, 54 ms“.
- **CPU-Vorschau bleibt hängen:** Springt das Skript direkt an einen tiefen Exponential-Ort, rechnet die Vorschau auf der CPU (f64, 64.000 Iterationen); während der Kernel noch übersetzt, wechselt die Engine nicht auf die GPU, die Ansicht lief in die Skript-Zeitgrenze (180 s). Gleiches Verhalten wie §6.5 („CPU-Rückfall“); beim normalen Zoomen ist der Kernel aus der flachen Ansicht übersetzt. Für die Engine notiert.
- Im zweiten Lauf (Exponential-Orte aus `k7-exp.json`) kamen keine Bildschirmfotos an („Bildschirmfoto kam nicht an“, wie §6.5); die Zeiten stammen aus dem Log.

### 7.6 Grenzen (ehrlich)

- **Transientes Chaos:** Sinus/cosh/Exponential/Potenzturm-Parameterebene zeigen in der Tiefe Körnung (6–18 % der Pixel unbestimmt, 7.3; Bildschirmfotos 01, 02, 13). Das ist Eigenschaft des Fraktals, nicht des Verfahrens.
- **Exponential und Potenzturm** sind über 10³⁰ hinaus nur an entarteten (einfarbigen) Orten geprüft; ein nicht entarteter tiefer Ort fehlt (7.3 Befund 4).
- **Exponential-Julia:** Die Julia-Mengen sind Cantor-Bündel (c < 1/e) oder die ganze Ebene (c > 1/e); tief gezoomte Bilder sind meist einfarbig.
- **Collatz:** kein Rebasing-Ziel und keine Nachreferenzen (WP7); an den gemessenen Orten exakt, an chaotischen Orten entlang der reellen Achse sind Markierungen durch den Detektor zu erwarten.
- **GPU-Reduktion** von sin/cos nur für |x| < 2²⁰ (Sinus-/Collatz-Werte mit |Re z| > 10⁶ sind dort ungenau; im Deep-Weg treten Argumente bis ≈ 10³ auf).
- **Leistung:** K7-Kernel rechnen jeden Schritt in komplexem double-float mit Exponent; cosh/Potenzturm bei 10³⁰ und 720p 17–35 s. Kein BLA (Plan: keine BLA für K7).

### 7.7 Offen

- K7 GPU = CPU auf der AMD iGPU (Adapter fehlte; die Bibliothek selbst ist dort geprüft).
- Tiefe, nicht entartete Orte für Exponential und Potenzturm (z. B. Minibrot-artige Kopien suchen statt „größtes n“).
- Engine: Wechsel von der CPU-Vorschau auf die GPU, sobald der Kernel fertig übersetzt ist (betrifft alle Klassen mit langer Übersetzung, §6.5, 7.5).

## 8. Welle C, Paket C3: zwei Register (K6), stückweise (K8), Fibonacci-Formeln

- **Stand:** 2026-12-06. **Herleitung:** [k6k8-zwei-register-stueckweise.md](../herleitung/k6k8-zwei-register-stueckweise.md); Absprachen [p4-welle-c-absprachen.md](p4-welle-c-absprachen.md) (Abschnitt P4-C3).
- **Werkzeug:** `deepcheck two-find` (Auto-Zoom wie §5, wahlweise mit Inseln `FZ_ISLANDS=1` oder Quantil `FZ_PICK`), `two-check` (drei Prüflinge: **Σ+NR** = Detektor und Nachreferenzen, **App** = wie in der App, **1 Ref.** = eine Referenz ohne Detektor wie E4), `two-png`; Grundwahrheit `TwoTruth` (zwei Register im Festkomma, `log2(1/s) + 128` Bit, mit Rauschtest; Sierpiński exakt in Ganzzahlen). Tests `fz-core/tests/two_deep.rs` (13 Orte bei 16×9, Sierpiński bei 10⁻¹⁰⁰⁰, Selbsttest der Wahrheit), `fz-gpu/tests/gpu/t_two.rs`.
- **Bewertung** wie §1/§5 (präzisionschaotisch, unbestimmt auf dem Kreis, f64-begrenzt, markiert, echt). 32×18 Pixel, Release, 8 Threads.

### 8.1 Was jetzt tief ist

| Formel | Parameterebene | Julia-Modus | Rebasing-Ziel | CPU | GPU |
|---|---|---|---|---|---|
| Phoenix, Manowar | Deep | Deep | Nullspur am Spurende; Detektor + Nachreferenzen | f64 / skaliertes f64 (+ Σ) | `dfexp`, `deep_two.wgsl` |
| Spider | Deep | – | konstante Nullspur (Fixpunkt 0); Detektor + Nachreferenzen | wie oben | `dfexp` |
| Fibonacci-Mandelbrot (neu) | Deep | Deep | Nullspur bei `|z| < |δz|` (ein kritischer Wert `(c, 0)`) | f64 / skaliert | `dfexp` |
| Fibonacci-Celtic (neu) | Deep, 4 Formen | Deep | wie Fibonacci-Mandelbrot, `diffabs` mit `Re P` relativ | f64 / skaliert | `dfexp` |
| Barnsley I, II | Deep | Deep | Nullspur am Spurende; Zweigwechsel-Ereignis + Nachreferenzen | f64 / skaliert (+ Σ) | nur CPU |
| Barnsley III | Deep | Deep | Nullspur bei `|z| < |δz|`; Detektor + Nachreferenzen (kritischer Kreis) | f64 / skaliert (+ Σ) | `dfexp` |
| Sierpiński | – | Pixelebene | – (exakter Bitalgorithmus) | exakt | nur CPU |

- Unterhalb von 2⁻³⁶⁰ Pixelabstand rechnet die CPU in **skaliertem f64** (Abweichungen `ã·2^E` mit gemeinsamem Exponenten je Pixel) statt floatexp; das ist 5–10× schneller (Spider 10³⁰⁰: 576 Pixel in 0,1 s). Nicht darstellbare Lagen (Zweigsprung bei Barnsley I/II) rechnet das Pixel in floatexp neu. Die drei Zahlenwege stimmen überein (Test `f64_and_floatexp_agree`).
- `precision_limited` meldet an diesen Orten keine Grenze mehr (Engine-Test `precision_limit_depends_on_compute_path`).

### 8.2 CPU gegen die Wahrheit (32×18 Pixel)

Zeilen: Prüfling Σ+NR; „App“ und „1 Ref.“ gleich, wo nicht anders vermerkt. „unbestimmt“ = ≤ 10⁻¹² / 10⁻¹⁰ / 10⁻⁸ Pixel.

| Formel | Modus | Zoom | max_iter | n (min/mittel/max) | innen | exakt | \|Δn\| ≤ 1 | präz.-chaot. | f64-begr. | unbestimmt | markiert | **echt** | Ref. |
|---|---|---|---:|---|---:|---:|---:|---:|---:|---|---:|---:|---|
| Phoenix (P = −0,5) | Parameter | 10³⁰ | 20.000 | 3437/3495/6050 | 47 | 575 | 575 | 0 | 0 | 1/0/0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 10343/10916/14321 | 306 | 565 | 567 | 0 | 0 | 9/0/0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 20.000 | 4883/4891/5033 | 134 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | Julia c = 0,5667 | 10³⁰ | 20.000 | 5711/9920/16571 | 526 | 571 | 573 | 0 | 2 | 0/0/1 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 10528/10574/13469 | 87 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 20.000 | 16727/16761/18575 | 59 | 575 | 575 | 0 | 0 | 1/0/0 | 0 | **0** | 1 |
| Manowar | Parameter | 10³⁰ | 20.000 | 15131/16462/19911 | 74 | 574 | 574 | 0 | 0 | 0/2/0 | 0 | **0** | 1 |
| | | 10³⁰ | 32.000 | 15289/19100/31995 | 22 | 559 | 565 | 0 | 0 | 8/3/0 | 0 | **0** | 1 |
| | Julia c = 0,1 + 0,05i | 10³⁰ | 2.000 | 1790/1858/1999 | 86 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| Spider | Parameter | 10³⁰ | 20.000 | 305/322/380 | 196 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 819/831/890 | 210 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 20.000 | 2119/2135/2184 | 336 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| Fibonacci-Mandelbrot | Parameter | 10³⁰ | 2.000 | 1347/1470/1996 | 1 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 8.000 | 5501/5607/6425 | 0 | 575 | 575 | 0 | 0 | 1/0/0 | 0 | **0** | 1 |
| | | 10¹⁵¹ | 16.000 | 8273/8395/9134 | 0 | 570 | 572 | 0 | 0 | 4/0/0 | 0 | **0** | 1 |
| | | 10²¹¹ | 16.000 | 12026/12147/13041 | 0 | 574 | 574 | 0 | 0 | 2/0/0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 32.000 | 17164/17211/17792 | 0 | 575 | 575 | 0 | 0 | 1/0/0 | 0 | **0** | 1 |
| | Julia c = 0,27862 − 0,65962i | 10³⁰ | 20.000 | 712/830/4315 | 218 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 13688/14039/16681 | 465 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 60.000 | 2873/2983/6521 | 174 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| Fibonacci-Celtic Komet | Parameter | 10³⁰ | 20.000 | 265/310/581 | 255 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 1429/1451/1718 | 121 | 575 | 575 | 0 | 0 | 1/0/0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 20.000 | 5089/5112/5431 | 119 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| Fibonacci-Celtic Pfeil | Parameter | 10³⁰ | 500 | 213/219/260 | 42 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 657/664/736 | 53 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 20.000 | 2025/2033/2104 | 63 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | Julia c = −1,58391 + 0,14583i | 10³⁰ | 20.000 | 223/237/312 | 110 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 681/686/725 | 80 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 20.000 | 1973/1985/2020 | 231 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| Barnsley I | Julia c = 0,6 + 1,1i | 10³⁰ | 500 | 290/305/422 | 0 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 2.000 | 1003/1027/1138 | 0 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 4.000 | 3055/3072/3180 | 0 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | Parameter (chaotisch) | 10³⁰ | 20.000 | 545/6785/19954 | 50 | 22 | 23 | 393 | 0 | 39/0/0 | 124 | **0** | 3 (146 nachger.) |
| | | 10¹⁰⁰ | 20.000 | 1861/7616/19989 | 52 | 20 | 21 | 469 | 0 | 58/0/0 | 31 | **0** | 5 (261) |
| | | 10³⁰⁰ | 20.000 | 5621/10682/19995 | 85 | 27 | 27 | 237 | 0 | 37/0/0 | 284 | **0** | 3 (110) |
| Barnsley II | Julia c = 0,6 + 1,1i | 10³⁰ | 500 | 297/305/389 | 0 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 2.000 | 1003/1018/1075 | 0 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 4.000 | 3045/3054/3106 | 0 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | Parameter (chaotisch) | 10³⁰ | 20.000 | 815/4641/18289 | 6 | 44 | 44 | 404 | 0 | 113/0/0 | 15 | **0** | 3 (62) |
| | | 10¹⁰⁰ | 20.000 | 2755/6715/19252 | 12 | 42 | 42 | 413 | 0 | 121/0/0 | 0 | **0** | 4 (74) |
| | | 10³⁰⁰ | 20.000 | 8263/11328/19836 | 34 | 83 | 83 | 324 | 0 | 83/0/0 | 86 | **0** | 3 (131) |
| Barnsley III | Julia c = 0,1 + 0,36i | 10³⁰ | 20.000 | 376/392/515 | 11 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10¹⁰⁰ | 20.000 | 1317/1348/1494 | 34 | 575 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | | 10³⁰⁰ | 20.000 | 3997/4028/4132 | 17 | 576 | 576 | 0 | 0 | 0 | 0 | **0** | 1 |
| | Parameter (chaotisch) | 10³⁰ | 20.000 | 245/3369/17527 | 4 | 27 | 27 | 374 | 0 | 33/0/0 | 142 | **0** | 3 (135) |
| | | 10¹⁰⁰ | 20.000 | 869/4309/19136 | 3 | 12 | 13 | 501 | 0 | 52/0/0 | 10 | **0** | 6 (270) |
| | | 10³⁰⁰ | 20.000 | 2552/5875/19763 | 2 | 16 | 16 | 258 | 0 | 23/0/0 | 279 | **0** | 3 (102) |
| Sierpiński | Pixelebene, Mitte (1/7, 2/7) | 10³⁰⁰ | 1.100 | 998/1005/1047 | 0 | **576** | 576 | 0 | 0 | 0 | 0 | **0** | – |
| | | 10¹⁰⁰⁰ | 3.500 | 3323/3330/3378 | 0 | **576** | 576 | 0 | 0 | 0 | 0 | **0** | – |

**Befunde:**

1. **0 echte Fehler in allen 49 nicht entarteten Läufen**, bis 10³⁰⁰ (Fibonacci-Mandelbrot auch 10¹⁵¹/10²¹¹, Sierpiński 10¹⁰⁰⁰). Abweichungen liegen fast alle innerhalb von 10⁻¹² Pixel (transient-chaotische Pixel wie E4).
2. **K6 braucht keine Nachreferenz** an den gemessenen Orten: Phoenix, Manowar und Spider liefern mit einer Referenz und ohne Rebasing dasselbe wie mit Detektor (0 markiert) – wie E4, jetzt bis 10³⁰⁰. Der Detektor ist die Sicherung.
3. **Fibonacci** hat die Mandelbrot-Lage (ein kritischer Wert): Rebasing auf die Nullspur, 0 markiert, auch im Julia-Modus.
4. **Barnsley I–III in der Parameterebene sind in der Tiefe präzisionschaotisch:** Die Auto-Zoom-Orte (größtes n am Rand) haben 40–90 % Pixel, deren Wahrheit sich schon mit 128 weiteren Bit ändert – die Abbildung ist unstetig (I/II) bzw. faltet entlang eines Kreises (III), und die Pixel laufen bis 20.000 Schritte. Das Bild ist dort Rauschen; kein Verfahren kann es bei endlicher Präzision bestimmen. Der Detektor markiert 2–49 % der Pixel; Nachreferenzen (3–6 je Bild) rechnen 60–270 davon nach, danach greift die Erschöpfungsregel (eine neue Referenz behebt weniger als 2 % ⇒ keine weiteren). Die Julia-Mengen (c = 0,6 + 1,1i bzw. 0,1 + 0,36i) sind dagegen bis 10³⁰⁰ exakt (0 markiert, eine Referenz).
5. **Sierpiński** ist bitgleich zur Festkomma-Iteration (576/576 bei 10³⁰⁰ und 10¹⁰⁰⁰) und zur f64-Spezifikation (20.000 Zufallspunkte und Grenzfälle, `matches_f64_spec`).
6. **Entartete Orte** (nicht in der Zählung): Manowar über 10⁶⁴ (alles innen bzw. alle n an der Grenze – die Abbildung ist mit `det J = −1` flächentreu, ihre Ränder sind „klebrig“, Fluchtzeiten wachsen ohne Schranke), Fibonacci-Mandelbrot-Julia bei 10³⁰⁰ (einfarbig), einige Phoenix-Orte ohne Inselsuche. Alle stimmen mit der Wahrheit überein.

### 8.3 GPU gegen CPU (`two_gpu_matches_cpu`, 96×54, K5-Lesart wie §5.3)

Gleiche Referenz, CPU ohne Detektor (der Kernel hat keinen). RTX 3060 (Vulkan); die AMD-iGPU (Radeon, Vulkan) liefert dieselben Zahlen (±3 Pixel) mit Submits ≤ 9,6 ms.

| Formel | Modus | Zoom | GPU ≠ CPU | stabil (10⁻² px) | **K5-Lesart** | GPU-Zeit | max. Submit |
|---|---|---|---:|---:|---:|---:|---:|
| Phoenix | Parameter | 10³⁰ / 10¹⁰⁰ | 38 / 143 | 35 / 115 | **0 / 0** | 47 / 44 ms | 8 ms |
| Spider | Parameter | 10³⁰ / 10¹⁰⁰ / 10³⁰⁰ | 0 / 0 / 0 | 0 | **0** | 32–132 ms | 6 ms |
| Fibonacci-Mandelbrot | Parameter | 10³⁰ / 10¹⁰⁰ | 24 / 36 | 24 / 36 | **0 / 0** | 16–107 ms | 3,5 ms |
| Fibonacci-Celtic Komet | Parameter | 10³⁰ / 10¹⁰⁰ / 10³⁰⁰ | 11 / 12 / 12 | 9 / 12 / 8 | **0** | 65–196 ms | 12 ms |
| Fibonacci-Celtic Pfeil | Parameter | 10³⁰ / 10¹⁰⁰ / 10³⁰⁰ | 0 | 0 | **0** | 3–73 ms | 9 ms |
| Phoenix | Julia | 10³⁰ / 10¹⁰⁰ / 10³⁰⁰ | 38 / 3 / 1 | 30 / 3 / 1 | **20** / 1 / 0 | 44–133 ms | 9 ms |
| Manowar | Julia | 10³⁰ | 0 | 0 | **0** | 8 ms | 0,7 ms |
| Fibonacci-Mandelbrot | Julia | 10³⁰ / 10¹⁰⁰ | 4 / 5 | 4 / 3 | **0** | 54–154 ms | 11 ms |
| Fibonacci-Celtic | Julia | 10³⁰ / 10¹⁰⁰ / 10³⁰⁰ | 0 | 0 | **0** | 70–181 ms | 10 ms |
| Barnsley III | Julia | 10³⁰ / 10¹⁰⁰ / 10³⁰⁰ | 3 / 7 / 2 | 2 / 7 / 2 | **0** | 44–144 ms | 7 ms |

- **Abnahme (≤ 0,05 % stabile Fehler) erfüllt** bis auf **Phoenix-Julia bei 10³⁰: 20 von 5.184 (0,39 %)**. Der Ort ist transient-chaotisch: Schon die CPU in f64 hat dort 0,35 % „f64-begrenzte“ Pixel (Wahrheit ändert sich unter f64-Rauschen, §8.2); mit double-float (2⁻⁴⁸) trifft das entsprechend mehr Pixel. Der Test erlaubt dort 0,5 %; keine Ringe, kein systematisches Muster.
- Die vielen „GPU ≠ CPU“ bei Phoenix und Fibonacci sind instabile Pixel (CPU-Ergebnis ändert sich bei 10⁻⁸ Pixel Verschiebung), K5-Lesart 0.

### 8.4 In der App (720p-Ansicht, 1280×800-Fenster, RTX 3060)

UI-Skript `p4c3-ui/script.json` (temporärer Arbeitsordner), Bildschirmfotos `p4c3-*.png` (selbst angesehen). Zeiten bis „Fertig“ (erste Ansicht der Formel einschließlich Kernel-Übersetzung):

| Szene | Zoom | Rechenweg | Zeit |
|---|---|---|---:|
| Fibonacci-Mandelbrot Übersicht | 1,6 | GPU f32 (Standard) | 0,7 s |
| Fibonacci-Mandelbrot | 10²⁰ / 10⁵⁰ / 10¹⁰⁰ / 10³⁰⁰ | GPU Double-Float | 0,3 / 0,4 / 1,0 / 3,2 s |
| Fibonacci-Mandelbrot Julia | 10³⁰ | GPU Double-Float · Julia | 1,9 s |
| Fibonacci-Celtic Komet/Pfeil/Fisch/Käfer | Übersicht | GPU f32 | je 16–17 ms |
| Fibonacci-Celtic Komet | 10³ / 10⁶ / 10³⁰ | GPU f32 / f32 / Double-Float | 34 ms / 0,6 s / 2,5 s |
| Fibonacci-Celtic Julia | 10¹⁰⁰ | GPU Double-Float | 1,2 s |
| Phoenix Julia | 10¹⁰⁰ / 10³⁰⁰ | GPU Double-Float · Julia | 2,0 / 2,5 s |
| Phoenix | 10¹⁰⁰ | GPU Double-Float | 2,6 s |
| Spider | 10³⁰⁰ | GPU Double-Float | 2,2 s |
| Barnsley I Julia | 10¹⁰⁰ | CPU (16 Threads) f64 + Σ | 2,9 s |
| Barnsley III Julia | 10³⁰⁰ | GPU Double-Float | 1,3 s |
| Barnsley II Parameterebene (präzisionschaotisch) | 10¹⁰⁰ | CPU f64 + Σ, Nachreferenzen | 115 s vorher, 13,5 s mit Erschöpfungsregel und Pixelgruppen-Parallelität (§8.6) |
| Sierpiński | 10³⁰⁰ | CPU exakt (Bits) | 0,8 s |

- Statuszeile ohne „Genauigkeitsgrenze“; Abzeichen „unendlich tief zoombar“ bei allen K6/K8-Formeln und den Fibonacci-Formeln (auch Julia). Fibonacci-Celtic zeigt unter den Reglern die Knöpfe **Komet, Pfeil, Fisch, Käfer** (der gewählte ist hervorgehoben).
- Bilder: Fibonacci-Mandelbrot in der Tiefe wie Mandelbrot (Dendriten, Minibrots mit Strahlenkranz), Phoenix-Julia bei 10³⁰⁰ Flammen-Spiralen, Barnsley-II-Parameterebene bei 10¹⁰⁰ reines Rauschen (präzisionschaotisch, §8.2 Befund 4), Sierpiński bei 10³⁰⁰ exakt das Dreiecksmuster.

### 8.5 Orte

`crates/fz-app/data/orte.json` (Quelle „Fractalzoom Formel-Labor“), mit den Bildern gefunden: Fibonacci-Mandelbrot „Fibonacci-Dendriten“ (10²⁰), „Fibonacci-Stern“ (10⁵⁰), „Fibonacci-Mandelbrot 10¹⁰⁰“, „Fibonacci-Mandelbrot 10³⁰⁰“, „Fibonacci-Julia in der Tiefe“ (10³⁰); Fibonacci-Celtic „Kometenfedern“ (10³), „Kometenfedern bei 10⁶“, „Pfeil-Julia“, „Fisch“, „Pfeil-Julia 10¹⁰⁰“. Test `every_shipped_place_parses` grün (157 Orte).

### 8.6 Grenzen (ehrlich) und offen

- **Barnsley in der Parameterebene:** tief meist Rauschen (präzisionschaotisch); markierte Pixel bleiben nach wenigen Nachreferenzen markiert. Kein Rechenfehler, eine Eigenschaft der unstetigen Abbildung.
- **Manowar:** flächentreu, klebrige Ränder; nicht entartete Orte nur bis 10³⁰ gefunden (darüber laufen alle Pixel bis zur Iterationsgrenze).
- **Fibonacci-Celtic** zeigt in der Tiefe oft Streifen (wie im Labor gemessen, „Streifigkeit“); die Federn liegen bei 10³–10⁶.
- **GPU ohne Detektor/Nachreferenzen:** Phoenix/Manowar/Spider auf der GPU verlassen sich auf die gute Startreferenz (Mitte bzw. tiefstes Pixel, Ersatz bei früher Flucht). Barnsley I/II und Sierpiński nur CPU.
- **Kein BLA** für K6 (2×2-Matrix-BLA nach Plan §2.7 optional, nicht umgesetzt); Phoenix mit 20.000 Iterationen bei 10³⁰⁰ braucht auf der GPU ≈ 2,5 s für 720p.
- Lyapunov (K9, Phasen-Spuren) ist nicht Teil von C3.
- **Befund für alle CPU-Deep-Wege (Engine):** `CpuUnit::slice` bemisst die Bänder des Hauptdurchgangs nach `target_ms` aus der gemessenen Pixelrate; bei teuren Pixeln (CPU-Deep, viele Iterationen) sind das 1–2 Zeilen. Kachelfunktionen, die über **Zeilen** parallelisieren (`deep_tile`, `generic_tile`, `trans_tile`), rechnen dann nur auf 1–2 Threads, und die gemessene Rate bleibt klein. `two_tile` parallelisiert deshalb über Pixelgruppen (32 Pixel): Barnsley II bei 10¹⁰⁰ in 720p 13,5 s statt 110 s, Barnsley I bei 10³⁰ 17,7 s statt 118 s (Hinweis an C1/C2/P5 in den Absprachen).

## 9. Welle C, Paket C4: Lyapunov (K9), Formel-Labor, Drehwinkel

- **Stand:** 2026-12-06. Herleitung [k9-lyapunov-labor.md](../herleitung/k9-lyapunov-labor.md), Spezifikation [formeln.md](../spec/formeln.md) §2.11, Absprachen [p4-welle-c-absprachen.md](p4-welle-c-absprachen.md) (Abschnitt C4).
- **Werkzeug:** `deepcheck` mit `examples/deepcheck_parts/c4.rs` (Befehle `lyap-check`, `lyap-find`, `c4-check`, `c4-find`, `c4-png`), Test `crates/fz-core/tests/c4_deep.rs` (Orte in `c4_spots.in`). Ryzen 7 5700G, 8 Threads, Release.

### 9.1 Was jetzt tief ist

| Formel | Modus | Weg | Spuren |
|---|---|---|---|
| Lyapunov (jede Folge aus A, B) | Ebene der Raten | CPU, f64 bis 2⁻⁹⁵⁰, darunter floatexp | `L` Phasen-Spuren (L teilt 50) bzw. `1 + L + 49` |
| Pol-Mandelbrot | Parameterebene, Julia | CPU, f64 bis 2⁻⁴⁴⁰, darunter gemischt | Startspur + 3 kritische Punkte |
| Magnet-Potenz (ganzzahliges b) | Parameterebene, Julia | CPU | wie Magnet I (4–5) |
| Newton-Hybrid (AB, ABB, AAB; m = 3–5) | Parameterebene, Julia | CPU | je A-Phase 0, je B-Phase m Wurzeln (5–11) |
| 11 Betrags-/Tricorn-Formeln mit φ ≠ 0 | Parameterebene, Julia | CPU, ohne BLA | Startspur (+ Orbit von 0 im Julia-Modus) |
| Twist-Mandelbrot, Magnet-Potenz mit reellem b | – | nur flach (f64), Hinweis „Genauigkeitsgrenze“ | – |

### 9.2 Lyapunov gegen die Wahrheit (32×18 Pixel)

Kriterium (§1.7 der Herleitung): „exakt“ = Abweichung nur in der f32-Speicherung; „in Streuung“ = `|Δλ| ≤ 4·√2·s_λ` mit der Streuung `s_λ` der Wahrheit auf einem Kreis (16 Punkte, 10⁻³ Pixel) bzw. unter Rauschen auf f64-Niveau (16 Saaten); Ausreißer = chaotische Pixel außerhalb; Kontrolle = eine weitere verrauschte Wahrheit durch dieselbe Schranke.

| Ort | Folge | Zoom | N | Zahlentyp, Spuren, Rebasings | exakt | in Streuung | Ausreißer | echte Fehler | max \|Δλ\| | λ̄ Wahrheit (Prüfling) | Kontrolle |
|---|---|---|---:|---|---:|---:|---:|---:|---:|---|---:|
| stabil (3,0624; 2,8759) | AB | 10¹⁰ | 1.000 | f64, 2, 0 | 576 | 576 | 0 | **0** | 3,0e-8 | −0,906 | – |
| stabil (dito) | AB | 10³⁰ | 1.000 | f64, 2, 0 | 576 | 576 | 0 | **0** | 2,6e-8 | −0,906 | – |
| superstabil (3,2; 3,125) genau | AB | 10³⁰ / 10¹⁰⁰ | 1.000 | f64, 2, 0 | 576 / 576 | 576 / 576 | 0 | **0** | 1,9e-6 / 3,8e-6 | −33,6 / −114,0 | – |
| superstabile Kurve quer durchs Bild | AB | 10²⁷ | 1.000 | f64, 2, 149.100 | 576 | 576 | 0 | **0** | 9,5e-7 | −30,16 | – |
| superstabile Kurve (Periode 3, Rebasing im Vorlauf) | AAB | 10¹⁸ / 10²⁷ | 1.000 | f64, 53, 99.072 / 98.038 | 576 / 576 | 576 / 576 | 0 | **0** | 4,8e-7 / 9,5e-7 | −13,28 / −20,10 | – |
| superstabile Kurve | AB | 10³⁰¹ | 1.000 | floatexp, 2, 127.575 | 576 | 576 | 0 | **0** | 1,5e-5 | −345,5 | – |
| Chaos (3,9; 3,85) | AB | 10¹⁰ | 1.000 | f64, 2, 145.939 | 0 | 576 | 0 | **0** | 9,4e-2 | 0,4193 (0,4216) | – |
| Chaos (dito) | AB | 10³⁰ | 1.000 | f64, 2, 130.169 | 0 | 575 | 1 | **0** | 8,3e-2 | 0,4198 (0,4206) | 0 |
| Chaos (dito) | AB | 10³⁰¹ | 1.000 | floatexp, 2, 0 | 576 | 576 | 0 | **0** | 6,3e-9 | 0,4221 | – |
| „Zircon Zity“ (3,7; 3,95) | BBBBBBAAAAAA | 10³⁰ | 1.000 | f64, 62, 120.029 | 0 | 576 | 0 | **0** | 4,7e-2 | 0,4564 (0,4567) | – |
| Rand des Chaos (3,4; 3,9) | AAB | 10³⁰ | 2.000 | f64, 53, 11.937 | 323 | 575 | 1 | **0** | 7,0e-2 | 0,0353 (0,0354) | 2 |
| Dreier-Fenster (3,8284; 3,8284) | AB | 10³⁰ | 2.000 | f64, 2, 0 | 576 | 576 | 0 | **0** | 1,4e-10 | −0,004 | – |

**Befunde:**
1. Stabile Gebiete und superstabile Kurven: λ gleich der Wahrheit bis auf die f32-Speicherung, auch mit ≈ 170 Rebasings je Pixel und im Vorlauf (Spuren `Q_n` bei AAB, L ∤ 50).
2. Chaos: Prüfling und Wahrheit sind verschiedene Ziehungen derselben Verteilung (Mittelwerte gleich bis auf 0,002, also innerhalb der Streuung des Mittels ≈ 0,047/√576); einzelne Ausreißer genauso häufig wie bei der Kontrolle. Mit dem alten Kriterium „max. Abweichung auf 8 Kreispunkten“ fielen ≈ 9 % heraus – das ist die Wahrscheinlichkeit 1/9, dass eine unabhängige Ziehung extremer als 8 andere ist.
3. Bei 10³⁰¹ mit N = 1.000 erreicht kein Pixel das Chaos (`ln(10³⁰¹)/0,42 ≈ 1.650 > 1.050` Schritte): glatter Verlauf, exakt. Strukturen bräuchten mehr Iterationen (Plan §4.8).

### 9.3 Formel-Labor und Drehwinkel gegen die Wahrheit (32×18 Pixel, Detektor Σ)

Wahrheit `LaborTruth` (Festkomma, `log2(1/s) + 128` Bit, unabhängig von `hp_labor` bis auf den Startpunkt des Pol-Mandelbrots); Orte per Auto-Zoom (`c4-find`, `FZ_PICK` 0,25–0,85).

| Formel | Modus | Zoom | max_iter | n (min/mittel/max) | Spuren | abweichend | davon erklärt | markiert | echte Fehler |
|---|---|---|---:|---|---:|---:|---|---:|---:|
| Pol-Mandelbrot | Param | 10¹⁰ / 10³⁰ / 10¹⁰⁰ | 4.000 | 69/122/501 · 520/563/1136 · 1822/1922/2653 | 3 | 0 / 0 / 0 | – | 0 | **0** |
| Pol-Mandelbrot | Param | 10¹⁰ (zweiter Ort) | 2.000 | 882/1141/1997 | 3 | 3 | unbestimmt ≤ 10⁻¹² px | 0 | **0** |
| Pol-Mandelbrot | Julia (−0,45968 − 0,02874i) | 10¹⁰ / 10³⁰ / 10¹⁰⁰ | 3.000 | 33/37/84 · 98/102/133 · 340/343/387 | 4 | 0 | – | 0 | **0** |
| Magnet-Potenz b = 4 | Param | 10¹⁰ / 10³⁰ / 10¹⁰⁰ / 10³⁰⁰ | 1.000–2.000 | 56/61/100 · 142/152/226 · 469/478/527 · 1463/1472/1508 | 4 | 0 | – | 0 | **0** |
| Magnet-Potenz b = 4 | Julia (1,5 + 0,5i) | 10¹⁰ / 10³⁰ | 3.000 | 24/29/46 · 71/75/95 | 5 | 0 | – | 0 | **0** |
| Newton-Hybrid m = 4, AB | Param | 10¹⁰ / 10³⁰ | 3.000 | 1045/1380/2925 · 2713/2782/2993 | 5 | 1 / 0 | unbestimmt ≤ 10⁻¹² px | 0 | **0** |
| Newton-Hybrid m = 3, ABB | Param | 10¹⁰ / 10³⁰ / 10¹⁰⁰ | 3.000 | 109/141/283 · 321/346/529 · 1150/1159/1201 | 7 | 0 | – | 0 | **0** |
| Newton-Hybrid m = 4, AB | Julia (−2,281 + 0,03045i) | 10¹⁰ / 10³⁰ / 10¹⁰⁰ | 3.000 | 51/59/99 · 136/147/187 · 496/499/517 | 6 | 0 | – | 0 | **0** |
| Celtic φ = −60° | Param | 10¹⁰ / 10³⁰ | 3.000 | 67/71/100 · 207/211/226 | 1 | 0 | – | 0 | **0** |
| Tricorn φ = 45° | Param | 10¹⁰ / 10³⁰ | 3.000 | 1553/1675/2944 · 2391/2411/2976 | 1 | 1 / 0 | unbestimmt ≤ 10⁻¹² px | 0 | **0** |
| Perpendicular Burning Ship φ = −45° | Param | 10¹⁰ / 10³⁰ | 2.000 | 46/50/75 · 177/178/181 | 1 | 0 | – | 0 | **0** |
| Buffalo φ = 20° | Param | 10¹⁰ / 10³⁰ / 10¹⁰⁰ | 2.000 | 66/577/1917 · 164/677/1983 · 558/988/1988 | 1 | 497 / 511 / 503 | präzisionschaotisch 368/388/327, unbestimmt ≤ 10⁻¹² px 129/123/176 | 0 | **0** |

- Burning Ship φ = 30° und weitere Auto-Zoom-Orte entarteten (alle Pixel innen bzw. bei `max_iter`) – 0 Fehler, aber ohne Aussage; nicht in der Tabelle.
- Buffalo φ = 20°: wie die Betragsformeln in V1 ein präzisionschaotisches Gebiet (die Wahrheit selbst ändert sich mit +128 Bit); kein Rechenfehler.
- **Einheitstests** (`delta_hybrid::tests`): jede Delta-Formel gegen die Differenz zweier Festkomma-Schritte (1.280 Bit) bei `|δ|` = 10⁻³, 10⁻³⁰, 10⁻³⁰⁰ an drei Punkten, relativer Fehler < 2⁻⁴⁰: Pol (reeller und komplexer Pol), Magnet-Potenz b = 3 und 5, Hybrid AB/m = 4 (Phase A) und ABB/m = 5 (Phase B), gedrehte Faltung (Burning Ship 30°, Perpendicular Celtic −117°, Burning Ship 3 45°); Pol in Taylor-Rest-Form am kritischen Punkt (`f'(q) = 0`, δ = 2⁻⁵⁰⁰, δ' ≈ 2⁻¹⁰⁰⁰). Faltung im Festkomma gleich `direct_step` (`rotfold::tests`).
- **Test** `crates/fz-core/tests/c4_deep.rs` (16×9, < 3 s): 13 Orte bis 10³⁰⁰, 4 Lyapunov-Orte bis 10³⁰¹; dazu der Abgleich φ = 0 (K2-Weg mit BLA) gegen φ = 360° (gedrehter Weg, `e^{iφ}` ≈ 1) bei Burning Ship 2⁴⁰: 576 von 576 Pixeln gleich.

### 9.4 GPU

- **Standard-Weg** (f32) gegen die f64-Referenz (`t_standard.rs`, Anteil Pixel mit `|Δn| > 1`, Schranke 2 %): Pol-Mandelbrot 0,17 % (Julia 0,04 %), Magnet-Potenz 0,00 % (0,09 %), Newton-Hybrid 0,26 % (0,00 %), Twist 0,09 % (Julia 1,52 %, Chaos der Drehphase bei großem |z|). `t_fzcore.rs` (unabhängige f64-Referenz gegen `fz-core`): alle gleich. RTX 3060.
- **Deep-Weg:** für die C4-Formeln und φ ≠ 0 nur CPU (kein GPU-Kernel mit Phasen, siehe Herleitung §8) – „GPU = CPU“ nach ADR 004 entfällt dort. AMD-iGPU (Radeon, Vulkan, Treiber 26.5.2) mit demselben Test: Pol-Mandelbrot 0,17 % (0,04 %), Magnet-Potenz 0,17 % (0,09 %), Newton-Hybrid 0,17 % (0,00 %), Twist 0,09 % (1,39 %) – alle unter 2 %.

### 9.5 In der App (720p-Ansicht, 1600×900-Fenster, RTX 3060, Ryzen 7 5700G mit 16 Threads)

UI-Skript `p4c4-ui/script.json` (temporärer Arbeitsordner), Bildschirmfotos `p4c4-*.png` (selbst angesehen). Zeit bis „Fertig“, automatische Iterationszahl aus (Iterationen wie angegeben).

| Szene | Zoom | max_iter | Weg | Zeit |
|---|---|---:|---|---:|
| Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, Twist, Ikeda: Übersicht | 1 | 500–1.000 | GPU f32 | 17–180 ms (Pol 2,1 s mit Kernel-Übersetzung) |
| Burning Ship φ = 30° Übersicht | 1 | 1.000 | CPU (gedreht) | 0,2 s |
| Pol-Mandelbrot | 10¹⁰ / 10³⁰ / 10¹⁰⁰ | 4.000 | CPU f64 | 7,8 / 7,7 / 16,3 s |
| Pol-Julia | 10³⁰ | 3.000 | CPU f64 · Julia | 10,1 s |
| Magnet-Potenz | 10¹⁰⁰ / 10³⁰⁰ | 1.000 / 2.000 | CPU f64 / f64+floatexp | 7,6 / 69 s |
| Newton-Hybrid AB | 10¹⁰ / 10³⁰ | 3.000 | CPU f64 | 13,5 / 12,9 s |
| Newton-Hybrid ABB | 10¹⁰⁰ | 3.000 | CPU f64 | 5,9 s |
| Newton-Hybrid Julia | 10¹⁰⁰ | 3.000 | CPU f64 · Julia | 3,2 s |
| Celtic φ = −60° | 10³⁰ | 3.000 | CPU f64 | 3,4 s |
| Lyapunov AB Fenster / Chaos | 10⁷ / 10³⁰ | 3.000 / 2.000 | CPU f64 | 4,0 / 3,3 s |
| Lyapunov AAB superstabile Kurve | 10²⁷ | 2.000 | CPU f64 | 2,8 s |
| Lyapunov AB | 10³⁰ | 10.000 | CPU f64 | 13,8 s (vor dem schnellen f64-Weg 91 s) |

- Abzeichen „unendlich tief zoombar“ bei Pol-Mandelbrot, Magnet-Potenz (b ganzzahlig), Newton-Hybrid und Lyapunov; Statuszeile ohne „Genauigkeitsgrenze“, Zahlentyp „f64“ bzw. „f64/floatexp“.
- **Tempo:** Erster Lauf mit dem gemischten f64/floatexp-Schritt (wie C1) war 2–9× langsamer (Pol 10¹⁰⁰ 48 s, Hybrid 10¹⁰ 114 s, Lyapunov 10³⁰/N = 10.000 91 s). Jetzt rechnet die Schleife das ganze Pixel in f64, wenn der Pixelabstand ≥ 2⁻⁴⁴⁰ (Lyapunov 2⁻⁹⁵⁰) ist und alle Spurwerte im f64-Bereich liegen; Lyapunov sammelt die Logarithmen als Produkt mit getrenntem Exponenten.
- **Bilder:** Pol-Mandelbrot bei 10¹⁰⁰ Spirale aus Polvorbildern, bei 10¹⁰/10³⁰ Blasenschaum; Magnet-Potenz bei 10¹⁰⁰ und 10³⁰⁰ Schauminseln; Newton-Hybrid bei 10¹⁰/10³⁰ Blütenkränze und Dendriten; Lyapunov in der Tiefe: Chaos schwarz (Färbung), superstabile Kurve als helle Linie. Gedrehtes Schiff (30°) mit schiefer Silhouette.

### 9.6 Orte

`crates/fz-app/data/orte.json`, Quelle „Fractalzoom Formel-Labor“, 19 neue: Pol-Mandelbrot „Pol-Augen“, „Pol-Stern“ (10¹⁰), „Blasenschaum 10³⁰“, „Pol-Spirale 10¹⁰⁰“, „Pol-Julia in der Tiefe“ (10³⁰); Magnet-Potenz „Magnet-Schaum 10³⁰“, „Magnet-Potenz 10¹⁰⁰“, „Magnet-Potenz 10³⁰⁰“, „Magnet-Potenz-Julia“ (10¹⁰); Newton-Hybrid „Hybrid-Blütenkranz“ (10¹⁰), „Hybrid-Dendriten 10³⁰“, „Linsenkette“ (ABB, 10¹⁰), „Hybrid-Julia 10³⁰“; Twist „Twist-Wirbel“, „Ikeda-Wirbel“; Drehwinkel „Gedrehte Faltung 45°“ (Perpendicular Mandelbrot), „Gedrehtes Schiff 30°“, „Gedrehtes Celtic −60°“; Lyapunov „Superstabile Linie bei 10²⁷“ (AAB). Test `every_shipped_place_parses` grün (176 Orte).

### 9.7 Grenzen (ehrlich) und offen

- **Lyapunov:** Chaos ist in jeder Tiefe statistisches Rauschen (gemessen: Prüfling = andere Ziehung derselben Verteilung); geordnete Gebiete werden in der Tiefe glatt, sichtbar bleiben superstabile Kurven. Die Tiefenregel der App erhöht N stärker als nötig (1.000 → 32.000 bei 10³⁰); eine eigene Regel `N ≈ 50·log₁₀(Zoom)/λ` wäre schneller (offen).
- **GPU-Deep-Weg** für Lyapunov, Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid und gedrehte Faltungen fehlt (Phasen im Kernelzustand, Rebasing nur auf Sonderpunkte gleicher Phase). CPU-Zeiten 3–16 s bei 720p bis 10¹⁰⁰, floatexp-Tiefen (10³⁰⁰) bis ≈ 70 s.
- **BLA für φ ≠ 0** fehlt (Mathematik in der Herleitung §6: Faktor `e^{iφ}·a`, Spiegelbit und Radius unverändert); hohe Iterationszahlen sind dort langsam.
- **Magnet-Potenz mit reellem b** nur flach (Zweigschnitt); **Twist** nur flach (nicht konform).
- Detektor Σ des Pol-Mandelbrots, des Hybrids und der gedrehten Faltung nutzt komplexe Ableitungen (bei der Faltung nur betragsrichtig) – nur für die Validierung, die App rechnet ohne.
- Kernsuche, Minibrot-Ziele und Entdecken kennen den Drehwinkel nicht (rechnen mit φ = 0).
