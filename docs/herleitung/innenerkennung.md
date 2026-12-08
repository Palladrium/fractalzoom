# Herleitung: Innenerkennung und Zyklus-Schleife (P5 Welle 2, Thema 1)

- **Stand:** 2026-12-06
- **Entwurf:** [v2-funktionen.md §1](../entwurf/v2-funktionen.md#1-innenerkennung)
- **Code:** `fz-core/src/render/deep.rs` (`DAcc`, Pixelpfade), `fz-core/src/cycle.rs` (Zyklus-Schleife der Referenz), `fz-core/src/reference.rs` (Anschluss), `fz-gpu/src/wgsl/deep_scaled.wgsl`, `deep_f32.wgsl` (Merkmal `INTERIOR`), `fz-engine/src/worker.rs` (`interior_for`, Automatik)
- **Tests:** `fz-core/tests/interior.rs`, `fz-gpu/tests/gpu/t_interior.rs`
- **Quellen:** [Q1], [Q4], [Q6] des Entwurfs (nur Mathematik/Prosa); Rest eigene Herleitung.

## 1. Kriterium

Für ein Pixel mit Bahn `z_0, z_1, …` (Parameterebene `z_0 = 0`, `z_1 = c`) führen wir `D_n = ∂z_n/∂z_1` mit (`D_1 = 1`, `D_{n+1} = J(z_n)·D_n`). Innen, sobald `|D_n| < 2^-10`.

- **Nur der Betrag zählt.** Für alle Formeln der Klassen K1/K2 ist `J(z)` in jedem Punkt eine Ähnlichkeitsabbildung (bei Betragsformeln und Tricorn mit Spiegelung, [betragsformeln.md](betragsformeln.md), [bla.md §5](bla.md)). Beide Singulärwerte sind `d·|z|^{d−1}`. Also `|D_{n+1}|² = d²·(|z_n|²)^{d−1}·|D_n|²`. `|z_n|²` wird für den Flucht- und Rebasing-Test ohnehin gebildet: Ein Schritt kostet eine Multiplikation mit Bereichsprüfung.
- **Zahlformat (CPU):** f64-Mantisse mit eigenem Exponenten (`DAcc`), nur normiert, wenn die Mantisse `[2^-500, 2^500]` verlässt; der Test ist ein Vergleich mit `2^(-20 − e)`. Sehr kleine `|z|²` (< `2^-200`) gehen über floatexp, damit `|z|^{2(d−1)}` nicht unterläuft.
- **Zahlformat (GPU):** Mantisse in `[0,5; 1)` (f32) und `i32`-Exponent, nach jedem Schritt normiert; Test `e ≤ −20`. Zustand +8 Byte (nicht +12 wie im Entwurf: Die komplexe Phase von `D` wird nicht gebraucht).
- **Erster Schritt:** In der Parameterebene ist `z_0 = 0`, `J(z_0) = 0`; der Schritt `n = 0 → 1` multipliziert nicht. Im Julia-Modus ist `D = ∂z_n/∂z_0` und jeder Schritt zählt.
- **BLA-Sprung:** `|D|² ← |A|²·|D|²`. Für die Spiegel-Sprünge der Betragsformeln gilt dasselbe (`|A|` ist der gemeinsame Singulärwert).
- **Rebasing und Zyklus-Schleife:** `D` bleibt (der Wert `z` ändert sich nicht, nur seine Zerlegung).

## 2. Warum die Schwelle in jeder Tiefe passt (Renormierung)

Nahe einem Minibrot der Periode `p` mit `λ = Π_{k=1}^{p−1} J(Z_k)` gilt nach der ersten Periode `D_{p+1} = λ·2z_p = 2w_1` (renormiert `w = λz`): Das große `λ` wird durch das kleine `z_p` aufgehoben. Danach ist `D_{jp+1} = Π_{i≤j} 2w_i`, also genau die Ableitung der renormierten Abbildung `w ↦ w² + c'`. Innerhalb einer Periode ist `|D|` vorübergehend `λ`-fach größer; die Minima liegen direkt nach dem Durchgang nahe 0. Da nach jedem Schritt und Sprung geprüft wird, feuert der Test dort. Die Schwelle `2^-10` hat damit in jeder Tiefe dieselbe Bedeutung wie in der Gesamtansicht (Entwurf §1.2).

**Falsch-positive Fälle** entstehen, wenn eine entkommende Bahn einmal sehr nahe am kritischen Punkt vorbeiläuft (`|D|` fällt um `2|z_k|`). In der Parameterebene verlangt das `|w| < 2^-11` in renormierten Koordinaten, also eine Lage tief in der Komponente um den Kern – dort ist das Pixel innen. **Im Julia-Modus** ist das anders: Für `c` außerhalb von M oder auf dem Rand (Misiurewicz) liegt 0 im Julia-Set bzw. entkommt; Pixel nahe 0 hätten sofort `|D_1| = 2|z_0| < 2^-10`. Die Automatik der Engine schaltet die Erkennung deshalb im Julia-Modus nur ein, wenn der **kritische Orbit selbst** gegen einen Zyklus läuft (`RefEntry::critical_attracted`: `Σ log2(d·|K_k|^{d−1}) < −10`).

## 3. Zyklus-Schleife der Referenz

### 3.1 Rücksprung

Für jeden Index `n₀` mit bekanntem `Z_{n₀}` ist `δz' = z − Z_{n₀} = (Z_E − Z_{n₀}) + δz` eine exakte Umschreibung (wie Rebasing auf `Z_0 = 0`). Mit `Δ = Z_E − Z_{n₀}` aus dem Festkomma (exakt, erst dann gerundet) springt das Pixel am Endindex `E` nach `n₀` zurück: `δz ← δz + Δ`, `m ← n₀`.

**Bedingung an `|Δ|` (eigene Herleitung, schärfer als im Entwurf):** `δz + Δ` wird auf 53 Bit gerundet. Die Lage eines Pixels steckt in `δz ≈ (dZ/dc)·δc`; ist `|Δ| ≫ |δz|`, geht sie verloren. Der Entwurf schlug `|Z_n − Z_{n−q}| < 2^-32·|Z_n|` vor – in der Tiefe (δz ≈ 10⁻²⁹⁰) zerstört das jedes Pixel. Richtig ist

```
|Δ| ≤ τ = 2^-8 · Pixelabstand · |dZ_{n₀}/dc|
```

Dann kostet der Rücksprung kein Bit (Pixel mit mindestens ½ Pixel Abstand zur Referenz haben `|δz| ≳ |dZ/dc|·½·Abstand`). In renormierten Koordinaten heißt das: Die Bahn muss sich bis auf `2^-8` des **renormierten** Pixelabstands an den Zyklus angenähert haben – bei einem Minibrot, das das Bild füllt, sind das nur einige Perioden (Messung §5: 16 Perioden bei |μ| ≈ 0,27). Die Referenz trägt deshalb nur bis zu einem `2^6`-fach kleineren Pixelabstand (`reference::CYCLE_REUSE_LOG2`, `ReuseRefusal::CycleLoop`).

### 3.2 Erkennung im Besucher (`cycle.rs`)

1. `|D|²` des Orbits (`∂Z_n/∂Z_1`) und `dZ_n/dc` (Potenzformeln komplex, sonst die Schranke `T ← |J|·T + 1`) laufen mit; dazu Rekorde von `min |Z_n|` (Atom-Domäne [Q6]).
2. **Erkannt** bei `|D| < 2^-20`. Kandidat für die Schleifenlänge: der Index des letzten Rekords. Die Bahn nähert sich 0 einmal je Periode `q` des Zyklus, also ist der Rekordindex ein Vielfaches von `q` (Messung: Kandidat `2p` bei Periode `p` – auch ein Vielfaches genügt). Schleifenlänge `L` = kleinstes Vielfaches ≥ 4096 (BLA kann ganze Schleifen überspringen).
3. **Messen in der Phase des Rekords.** An einem beliebigen Index liegt `|Z_n − Z_{n−L}|` in der Tiefe unter `2^-53·|Z_n|` und ist in floatexp nicht messbar. Am Rekordindex ist `|Z_n| ≈ |w|/|λ|` klein und der Abstand relativ dazu auflösbar. Das Verhältnis Abstand/τ ist entlang der Bahn nahezu gleich (beide wachsen mit derselben lokalen Ableitung). Aus zwei Messungen derselben Phase: Zusammenziehen `|μ_L| = |D_n|/|D_{n−L}|` und Zahl der Schleifen bis `Abstand ≤ τ`; `n₀` auf `≡ 1 (mod 1024)` aufgerundet (BLA-Sprünge bleiben ausgerichtet) plus eine Schleife Reserve.
4. **Exakte Prüfung:** Der mehrthreadige Orbit endet bei `n₀` (`OrbitEnd::last = Z_{n₀}` im Festkomma); `continue_loop` rechnet `L` Werte einthreadig weiter und prüft `|Δ| ≤ τ` exakt. Sonst bis zu acht weitere Schleifen, solange `|Δ|` fällt; sonst ohne Schleife weiter bis `max_iter` (Rückfall, einthreadig).

### 3.3 GPU

Uniform `P.st.z = n₀` (0xffffffff: keine Schleife), `P.lpm`/`P.lpe` = Δ (double-float-Mantissen, Exponent je Komponente). Am Spurende ohne Rebasing-Bedingung: `δz ← δz + Δ` in floatexp (`fe_add_`), `m ← n₀`.

## 4. Automatik (Engine, `Worker::interior_for`)

Ein: Einstellung „Ein“; bei „Automatisch“:

1. Referenz ist ein Minibrot-Kern, der mindestens `2^-5` der halben Bilddiagonale groß ist → ein.
2. Sonst entscheidet, falls vorhanden, die vorige Ansicht derselben Formel in der Nähe (Zoom ±2²⁴): ein ab **2 %** nicht entkommener Pixel (`Worker::interior_hint`; zählt auch, wenn sie ohne Erkennung gerechnet wurde). Begründung (Messung [v2-bench.md](../messungen/v2-bench.md) §1): Bei 0,3–0,5 % Innenpixeln kostet die Erkennung +8–9 % GPU-Zeit, bei 93 % spart sie 64 %; Gleichstand bei etwa 3 %.
3. Ohne passende vorige Ansicht: Referenz nicht entkommen (ein im Bild winziger Kern zählt nicht – sonst +11–15 % ohne Nutzen, Messung s1e12) oder `max_iter ≥ 50.000`.

Julia-Modus zusätzlich nur mit anziehendem kritischem Orbit. Nur K1/K2 (nicht der allgemeine Weg K4–K7). Der Strom ([strom.md](strom.md)) entscheidet vor der fertigen Referenz nach 2., sonst nach `max_iter`.

## 5. Ergebnisse (Tests)

| Ort | innen | erkannt | falsch-positiv | Schritte gegenüber „aus“ |
|---|---:|---:|---:|---:|
| Seepferdchental 2e-7 (96×54, 2·10⁴) | 72,6 % | 3401/3764 | **0** | 32,7 % |
| Kardioidenspitze 2e-3 | 95,9 % | 4962/4972 | **0** | 1,7 % |
| Kardioidenrand 1e-4 | 76,1 % | 1237/3944 | **0** | 76,2 % |
| Ansatz ⅓-Knospe 1e-4 | 100 % | 5184/5184 | **0** | 8,1 % |
| m1e97-Minibrot (Rand, 2·10⁶, Wahrheit 2·10⁷ mit Kern-Referenz) | 9,4 % | 379/486 | **0** | – |
| m2e333-Minibrot (Rand, 6·10⁶, Wahrheit 6·10⁷) | 9,5 % | 115/219 | **0** | – |

- Wahrheit = derselbe Deep-Weg ohne Erkennung mit `10 × max_iter` und **derselben Referenz**. Wichtig: Eine Mitten-Referenz über 2^25 Werte (Speichergrenze) taugt nicht als Wahrheit – am Ende des gekürzten Orbits rebasen die Pixel mit makroskopischem `δz`, verlieren `δc` und „entkommen“ gemeinsam (zuerst als 30 scheinbar falsch-positive Pixel gemessen). Mit Kern-Referenz: 0.
- Ohne Erkennung entkommene Pixel sind mit Erkennung bitgleich (CPU und GPU).
- GPU = CPU: gleiche Zahl erkannter Pixel bei gleicher BLA-Einstellung, keine zusätzliche Abweichung der Einstufung (`t_interior.rs`).
- **Zyklus-Schleife** (Referenz bei Kern + 0,2·Größe im Minibrot m1e97, `max_iter` 2·10⁶): Orbit 407.300 statt 2.000.001 Werte, 0,2 s statt 0,8–1,3 s; alle Pixel, die über das Schleifenende laufen, mit gleichem `n` und gleicher Einstufung (CPU und GPU; `|Δfrac| ≤ 1,1·10⁻⁴`).
