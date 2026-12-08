# Herleitung: Stripe-Färbung mit BLA (P5 Welle 2, Thema 5)

- **Stand:** 2026-12-06
- **Entwurf:** [v2-funktionen.md §5](../entwurf/v2-funktionen.md#5-stripe-färbung-mit-bla-k6)
- **Code:** `fz-core/src/stripe.rs`, `fz-core/src/render/deep.rs` (`deep_tile_aux`), `fz-gpu/src/codegen.rs` (`stripe_wgsl`), `deep_scaled.wgsl`/`deep_f32.wgsl` (Merkmal `STRIPE`), `fz-gpu/src/reference.rs` (`gpu_stripe`), `fz-color` (`StripeColoring`, `color_at_aux`), `fz-gpu/src/wgsl/color.wgsl` (Bindung 9)
- **Tests:** `fz-core/tests/stripe.rs`, `fz-core` `stripe::tests`, `fz-gpu/tests/gpu/t_interior.rs::stripe_gpu_matches_cpu`
- **Quelle:** Stripe Average nach J. Härkönen (2007), über die Darstellung in Wikibooks [Q13]. Eigene Herleitung: Präfixsummen, Glättung, GPU-Weg.

## 1. Formel

`t(z) = ½ + ½·sin(s·arg z) = ½ + ½·Im((z/|z|)^s)` für ganzzahliges `s` (1–16): Normieren, dann binäres Potenzieren (≤ 4 Quadrate, ≤ 4 Produkte), kein `atan2`.

- **Gleitend** (Standard): `S_n = (1 − α)·S_{n−1} + α·t(z_n)`, `α = 2^-k`. Ausgabe `A_n = S_n/(1 − (1−α)^n)` (normiert, auch für kleine `n` unverzerrt).
- **Klassisch** (`k = 0`): Summe; `A_n = Σ/n`.
- **Glättung:** `A = d·A_n + (1 − d)·A_{n−1}` mit `d = frac`; `S_{n−1} = (S_n − α·t_n)/(1 − α)` bzw. `(Σ − t_n)/(n − 1)`. Innenpixel 0.

## 2. BLA-Sprünge: Präfixsummen statt Knotensummen

Im gültigen Sprung gilt `|δz_k| ≲ ε|Z_k|`, also `|t(z_k) − t(Z_k)| ≤ s·ε/2`; der Fehler des Mittels ist ≤ `s·ε`. Statt (wie im Entwurf) eine Summe je BLA-Knoten zu speichern, führen wir je **Orbitindex** eine Präfixsumme der Referenz:

```
gleitend:   P_k = (1 − α)·P_{k−1} + α·t(Z_k),   P_0 = 0
klassisch:  P_k = P_{k−1} + t(Z_k)
Sprung m → m + l:   S ← (1 − α)^l·S + (P_{m+l} − (1 − α)^l·P_m)     (klassisch: S ← S + P_{m+l} − P_m)
```

(Beweis durch Ausrollen der Rekursion.) Vorteile: ein Wert je Orbitindex statt je Knoten, unabhängig von ε und der Tabelle (dieselben Werte für CPU-ε 2⁻⁴⁰ und GPU-ε 2⁻³⁶), kein zusätzlicher Speicherpuffer auf der GPU: Die Präfixsumme steht als `f32` im Orbit-Eintrag eines Stripe-Kernels (Fe 24, Df 32, Plain 16 Byte). Damit bleibt der Iterationskernel bei 8 Speicherpuffern (Standardgrenze von WebGPU); neu ist nur der Ausgabepuffer `RawAux` (Bindung 8, eigenes Layout nur für Stripe-Kernel). Auslöschung: gleitend `P ∈ [0, 1]`, Fehler ≈ f32-ε; klassisch auf der GPU in f32 bis ≈ 2 bei 2·10⁷ Iterationen (klassisch ist in der Tiefe ohnehin blass).

## 3. Standard-Glättung `k = 4` (Messung)

Streuung des Stripe-Werts über das Bild (`s = 5`, `tests/stripe.rs`):

| Ort | k = 3 | **k = 4** | k = 6 | klassisch |
|---|---:|---:|---:|---:|
| m1e97-Minibrot (Rand) | 0,098 | **0,081** | 0,048 | 0,000 |
| Misiurewicz i, 1e300 | 0,105 | **0,077** | 0,028 | 0,003 |

`k = 6` (Entwurf) gibt in der Tiefe deutlich weniger Kontrast; `k = 4` (≈ 16 Iterationen) ist der Standard. Das absolute Ziel „Streuung > 0,1“ des Entwurfs hängt vom Ort ab (gleichförmige Ansichten haben 0); geprüft wird „gleitend ≥ 3 × klassisch und > 0,05“ an strukturreichen Orten.

## 4. Genauigkeit (Abnahme)

- BLA ein gegen aus (CPU, ε = 2⁻⁴⁰), Pixel mit gleichem `n` und `frac` (sonst präzisionschaotisch): mittleres `|Δ|` 0 (1e30), 1,7·10⁻⁶ (1e97), 5·10⁻¹⁰ (1e300); größtes ≤ 1,3·10⁻³ (Ziel 1e-3 / 1e-2).
- GPU gegen CPU (Rohwert): mittleres `|Δ|` 7,6·10⁻⁵ (f32, 2e-5), 1,3·10⁻⁵ (dfexp+bla, 1e97), 1,2·10⁻⁴ (Burning Ship 1e30).
- Färbung GPU gegen CPU mit denselben Rohdaten: ±1 je Kanal bis auf die bekannten LUT-Kippstellen (gleich viele wie ohne Stripe).

## 5. Patente (Bewertung für die Doku, keine Rechtsberatung)

Die Everest-Patente zu Feldlinien/Endwinkel-Färbung (US 7,805,481 / 8,484,264, [K4 §9.4](../messungen/k4-lizenzen.md)) beanspruchen nach den zugänglichen Zusammenfassungen die Färbung aus dem **Winkel des letzten Iterationswerts** bzw. Feldlinien. Stripe Average ist eine **andere, veröffentlichte Technik**: Mittelwert einer Winkelfunktion über **alle** (bzw. die letzten) Iterationen mit Glättung, beschrieben von J. Härkönen (Masterarbeit, Åbo Akademi, 2007) und seither in der Fraktal-Literatur verbreitet. Eine Verletzung ist danach nicht naheliegend; die Ansprüche selbst sind nicht geprüft. Der Nutzer hat dem Bau zugestimmt; **vor einer öffentlichen Veröffentlichung oder einem Verkauf in den USA vor 2029 sind die Ansprüche fachkundig prüfen zu lassen** (Entwurf §15.9).

## 6. Grenzen

- **Dichte Bereiche:** Ändert sich die Fluchtzeit schon innerhalb eines Pixels stark, ist auch der Stripe-Wert dort Rauschen – richtig gerechnet, aber unruhig. Beispiel: m2e333 bei 1e333 (Minibrot halb so groß wie das Bild, 2·10⁶ Iterationen): Zwischen Teilpixeln im Abstand 1/32 Pixel springt `n` um ≈ 1.000 (1.252.736 … 1.303.762 über 2 Pixel), der Stripe-Wert zwischen 0,35 und 0,67; mit und ohne BLA gleich (Test `stripe_smoothness_m2e333`, ignoriert). Die Iterationsfärbung (logarithmisch über `n`) bleibt dort ruhig, das Mittel der letzten ≈ 16 Iterationen nicht. Abhilfe: Kantenglättung beim Speichern oder weniger Gewicht. Glatte Beispiele: Seepferdchental 1e10, Misiurewicz-Punkt i bei 1e300 (Bildschirmfotos im Bericht der Welle).
- Nur K1/K2 auf dem Deep-Weg (Parameterebene immer, Julia-Modus unterhalb der f32-Grenze); der Strom (GPU parallel zur Referenz) ist mit Stripe aus.
