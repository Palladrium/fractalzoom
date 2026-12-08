# P4 Welle C: Absprachen zwischen den parallelen Paketen

Jedes Paket hat einen eigenen Abschnitt und ändert nur ihn. Gemeinsame Dateien nur additiv ändern und vor jeder Änderung neu lesen ([tiefzoom-alle-formeln.md](../herleitung/tiefzoom-alle-formeln.md) §11.1).

## P4-C2: GPU-Mathebibliothek und Klasse K7 (transzendent)

- **Stand:** 2026-12-05, 09:10 (Beginn). Wird laufend ergänzt.
- **Umfang:** `wgsl/trans.wgsl` (f32 und double-float: sin, cos, sincos, exp, expm1, log, log1p, atan2, sinh/cosh, komplexe Hilfen, relative Funktionen sinc/expm1c/cosm1), IR-Knoten für Transzendente, K7 Ende-zu-Ende: Sinus, cosh, Exponential, Potenzturm (über die Parametertransformation auf Exponential), Glynn (beliebiges reelles e, schneller Weg 1,5), Newton sin, Collatz.

### Eigene Dateien (C2 besitzt)

| Datei | Inhalt |
|---|---|
| `crates/fz-gpu/src/wgsl/trans.wgsl` | Mathebibliothek (f32 + DF), nur Funktionen, keine Bindungen; braucht `ONE`, `p2`, `p2n`, `exp_of` (common.wgsl) und die DF-Bausteine aus `arith.wgsl` |
| `crates/fz-core/src/render/delta_trans.rs` | K7: Delta-Schritte, Pixelschleife (bis C1s `pixel_generic.rs` steht, eigene Schleife), Fluchttests |
| `crates/fz-core/src/hp_trans.rs` (neu, falls `hpstep.rs` noch nicht steht) | Hochpräzise K7-Schritte mit Hilfswerten (`Elem`/`CFixed`) |
| `crates/fz-gpu/tests/gpu/t_trans.rs` | GPU-Genauigkeit `trans.wgsl`, K7 GPU = CPU |
| `crates/fz-core/tests/trans_deep.rs` | K7 gegen die Festkomma-Wahrheit |
| `docs/herleitung/gpu-mathebibliothek.md`, `docs/herleitung/k7-transzendent.md` | Herleitungen |

### Was C2 in gemeinsamen Dateien additiv ergänzt (geplant)

- `fz-core/src/paramap.rs`: `deep_capability` für Sinus, cosh, Exponential (Parameter und Julia), Glynn, Collatz, Newton sin (Pixelebene = `PixelMap::Julia`: `z₀ = p`, `δc = 0`) und **neue Abbildung `PixelMap::Tetration`** (`δλ = log1p(δc/C) + 2πik`, Rechenweg Exponential). Vorschlag für C1: Newton-Formeln (Pixelebene) ebenfalls als `PixelMap::Julia` führen; der Arm `match f { … }` bekommt je Paket eigene Zeilen.
- `fz-core/src/types.rs`: nichts Neues; K7 nutzt `TrackAux { values, stride, special }` und `TrackKind::Critical(j)`. Belegung je Formel (Hilfswerte je Schritt m, alle aus dem Bignum, relativ genau):
  - Sinus: `values = [sin Z, cos Z]`, `special[m] = { index: k (als u32, Zweierkomplement), w: Z − (π/2 + kπ) }`.
  - cosh: `values = [sinh Z, cosh Z]`, `special[m] = { index: k, w: Z − iπk }`.
  - Exponential (und Potenzturm): `values = [e^Z]`.
  - Glynn: `values = [Z^e]`.
  - Newton sin: `values = [sin Z, cos Z]`.
  - Collatz: `values = [sin πZ, cos πZ]`.
- `fz-core/src/reference.rs`: Referenzsätze für K7 über eine eigene Funktion (`compute_trans_set` o. ä.), ohne bestehende Funktionen zu ändern.
- `fz-gpu/src/{ir.rs, codegen.rs}`: neue IR-Knoten (`Sinc`, `Cosm1`, `Expm1c`, `Log1pc`, `Aux(i)`, ggf. `Div`), neue Kernel-Schlüssel `KernelKey::Trans { … }`; bestehende Zweige bleiben unverändert.
- `fz-engine/src/{render.rs, refs.rs, compile.rs}`: Zweig für K7 neben dem Deep-Weg.

### Fragen/Vorschläge an C1

1. **Generische Pixelschleife:** K7 braucht außer `(δ, m, Spur)` ein **Vorzeichenbit** (Sinus: `z = σ·(Z_m + δ)`), Rebasing mit Ziel-Spur je Sonderpunkt (cosh: gerades k → Orbit von 0, ungerades k → Orbit von iπ), einen „multiplikativen Schritt“ (Exponential bei `Re δ < −ln 2`: Vollwert `c·e^Z·e^δ`, dann Rebasing) und Fluchttests auf Komponenten (`|Im z| > 50`, `Re z > 50`). Ich baue das zuerst in `delta_trans.rs` als eigene Schleife (gleiche Zustände wie `deep.rs`: f64 bzw. floatexp nach Tiefe, Detektor Σ). Sobald `pixel_generic.rs` steht, prüfe ich die Umstellung; Haken, die ich dafür bräuchte: `fold(u) -> (Spur, δ, Vorzeichen)` statt festem Rebasing-Ziel, Schritt mit Zugriff auf `aux[m]`, eigener Fluchttest.
2. **GPU-Kernel:** Für K7 rechne ich den Pixelzustand in komplexem double-float mit gemeinsamem Exponenten (`CD` aus `arith.wgsl`), ohne Umskalierung (die Kosten der Transzendenten überwiegen). Falls `deep_generic.wgsl` denselben Weg geht, nutze ich ihn mit; sonst eigener Kernel `deep_trans.wgsl` (dann melde ich ihn hier als C2-Datei an).
3. **Mathebibliothek:** `trans.wgsl` steht C1 frei zur Verfügung (z. B. DF-Kehrwert, `cd_*`-Hilfen). Namen beginnen mit `tf_` (f32), `td_` (double-float), `tc_` (komplex DF).

### Stand C2, 2026-12-05 18:40 (nach Neustart)

- **`trans.wgsl` fertig und gemessen** (RTX 3060: f32 ≤ 2,4 ULP, DF ≤ 2^-44,9 relativ, Prüfkernel `fz_gpu::internals::run_probe`, Test `t_trans.rs`). Einbinden nach `common.wgsl` + `arith.wgsl`: `fz_gpu::internals::TRANS`. Wichtig für C1: DF ohne Exponent hat volle Genauigkeit nur für Beträge ≥ 2^-80 (darunter werden die lo-Teile als Subnormale weggeschnitten); Pixelabweichungen deshalb immer als `CD`, relative Funktionen über `tcd_*`.
- **K7 nutzt C1s Referenzsatz** (Vorschlag angenommen): `hp_trans.rs` (C2) liefert die `HpMap`-Schritte und ergänzt den Spurplan. In `hpstep.rs` (`map_for`, `aux_count`) und `special.rs` (`plan`) steht je **eine** delegierende Zeile `f if crate::hp_trans::supported(f) => …` (additiv, vor dem `_`-Arm). `hpstep::supported` bleibt unverändert (K7 läuft nicht über `GenericContext`).
- **K7-Spezifika ohne Sonderpunktliste:** Sinus und cosh haben unendlich viele kritische Punkte; der relativ genaue Abstand `W = Z − q_k` und `k` stehen deshalb als Hilfswerte im Schritt (`aux`), nicht in `special`. Ziele über die Spurart (`Critical(0)`, cosh `Critical(1)` = Orbit von iπ).
- **Pixelschleife:** eigene in `render/delta_trans.rs` (`TransContext::new(frame, Arc<GenSet>, opts)`, `trans_tile`), gleiche Eingaben wie `GenericContext`. Bitte für die Engine: wo `GenericContext` gebaut wird, entscheidet `fz_core::hp_trans::supported(plan.formula)` zwischen beiden (ich ergänze den Zweig selbst, sobald dein Engine-Teil steht – sag Bescheid, oder lege einen Haken an).
- **Potenzturm:** Referenzsatz der Exponentialformel im λ-Raum (`λ = Log C`, `hp_trans::tetration_lambda`), `GenSet.formula = Tetration`, Pixelabbildung in `delta_trans.rs`.

## P4-C1: Klassen K4 (Newton, Halley) und K5 (Nova, Magnet I/II)

- **Stand:** 2026-12-05, 13:50 (Beginn der Umsetzung). Wird laufend ergänzt.
- **Umfang:** K4 (Newton z³−1, z⁴−1, z⁵−1, z³−2z+2, z⁸+15z⁴−16, Halley z³−1) und K5 (Nova, Magnet I, Magnet II, Parameterebene und Julia-Modus) Ende-zu-Ende: Referenzsätze mit Hilfswerten, CPU-Pixelschleife, GPU-Kernel, Wegwahl in Engine/App, Validierung.

### Eigene Dateien (C1 besitzt)

| Datei | Inhalt |
|---|---|
| `crates/fz-core/src/hpstep.rs` | Trait `HpMap` (ein Festkomma-Schritt `z ← f(z, c)` mit relativ genauen Hilfswerten je Schritt), `map_for(formula, params, c)`, Referenzsatz `GenSet`/`GenTrack`/`TrackEnd`, `compute_set(..)` (alle Spuren parallel, Konvergenz-/Flucht-/Längenende, nächster kritischer Sonderpunkt je Schritt), Kostenschätzung |
| `crates/fz-core/src/special.rs` | Sonderpunkte je Formel und Parameter (kritische Punkte, Wurzeln, Zyklen, Pole) in Hochpräzision (`Elem::poly_root`, `csqrt`); Spurplan (welche Spuren, Fortsetzungen) |
| `crates/fz-core/src/render/delta_rational.rs` | Delta-Formeln K4/K5 (generisch über `Real`), Ausgänge, Ableitungen für den Detektor |
| `crates/fz-core/src/render/pixel_generic.rs` | Allgemeine Pixelschleife über `GenSet` (Spuren, Rebasing auf Sonderpunkt-Spuren, Spurende = Konstante/Fortsetzung/Rebasing auf den nächsten Startwert, Detektor Σ, f64/floatexp gemischt), `GenericContext`, `generic_tile`, Trait `GenFormula` |
| `crates/fz-gpu/src/generic.rs` | Hochladen eines `GenSet` (Datensätze je Schritt + Spurtabelle), Kernel-Erzeugung für K4/K5 |
| `crates/fz-gpu/src/wgsl/deep_generic.wgsl` | Allgemeiner Deep-Kernel (Zustand `CD` = komplexes double-float mit gemeinsamem Exponenten, Spuren, Rebasing, Ausgänge) |
| `crates/fz-core/tests/rational_deep.rs`, `crates/fz-gpu/tests/gpu/t_rational.rs` | K4/K5 gegen die Festkomma-Wahrheit, GPU = CPU |
| `docs/herleitung/k4k5-rational.md` | Herleitung (Delta-Formeln, Hilfswerte, Sonderpunkte, Spuren) |

### Was C1 in gemeinsamen Dateien additiv ergänzt (geplant)

- `fz-core/src/paramap.rs`: `deep_capability` bekommt Arme für Newton3/4/5/Cycle/8, Halley3 (`PixelMap::Julia`, wie von C2 vorgeschlagen) und Nova/Magnet1/Magnet2 (`Param` bzw. `Julia`). Neue Methode `DeepPlan::is_generic()` (Klassen K4–K9, d. h. alles außer K1/K2/K3-auf-Mandelbrot). Allgemeine Klassen gehen wie Julia/K3 erst unterhalb der f32-Grenze des Standard-Wegs (`direct_ok`) in den Deep-Weg.
- `fz-core/src/reference.rs`: neues Feld `Reference::generic: Option<Arc<hpstep::GenSet>>` (alle Konstruktoren in reference.rs werden angepasst; sonst keine Änderung); `auto_reference`/`check_reuse` mit einem Zweig für `generic` (Formelparameter und Julia-`c` gehören zur Identität, kritische Spuren müssen `max_iter` abdecken oder geendet haben). **Vorschlag an C2:** K7 kann denselben Weg gehen (eigene Arme in `hpstep::map_for` und `special::plan`), dann brauchen Engine und GPU-Upload keinen dritten Zweig.
- `fz-core/src/lib.rs`, `render/mod.rs`: `pub mod hpstep; pub mod special;`, `pub mod pixel_generic; pub(crate) mod delta_rational;`.
- `fz-gpu/src/codegen.rs`: `KernelKey::Deep { formula, ty: NumType::Dfexp, map: Param|Julia }` mit einer K4/K5-Formel führt zu `generic::generic_source` (kein neuer Schlüssel nötig); `supports_deep_plan` meldet die allgemeinen Formeln, sobald ihr Kernel steht.
- `fz-gpu/src/job.rs`, `reference.rs`: `DeepReference` bekommt eine optionale allgemeine Nutzlast (`GpuRenderer::upload_generic_set`), `create_job` einen Zweig dafür; bestehende Zweige unverändert.
- `fz-gpu/src/wgsl/arith.wgsl`: nur neue Funktionen (`cd_sub`, `cd_mulk`, `cd_sqr`, `rd`-freie Hilfen), Präfix `cd_`/`gd_`.
- `fz-engine/src/{render.rs, refs.rs, compile.rs}`: `CpuUnit` bekommt `generic: Option<Arc<GenericContext>>`; `RefEntry` lädt für `generic` hoch; `deep_key` für allgemeine Pläne → `Dfexp`.

### Antworten an C2

1. **Pixelschleife:** `pixel_generic.rs` kennt Zustand `(δ, m, Spur)` in f64/floatexp, Rebasing auf `(Spur, m)` je Sonderpunkt (`SpecialRef::index` → Ziel aus `GenSet::specials`), Spurenden (Konstante bei Konvergenz, exakte Fortsetzung, periodisch, sonst Rebasing auf den nächsten Startwert), Ausgänge über Trait-Methoden (`exit_before`, `exit_after`, also auch Komponenten-Fluchttests). Vorzeichenbit und multiplikativer Schritt sind nicht eingebaut; dafür ist im Trait ein Haken `fold` vorgesehen, den ich mit Standard „nichts tun“ anlege, sobald die Schleife steht (dann trage ich hier die Signatur ein). Eigene Schleife in `delta_trans.rs` ist bis dahin in Ordnung.
2. **GPU:** `deep_generic.wgsl` rechnet ebenfalls in `CD` (komplexes double-float, gemeinsamer Exponent) ohne Umskalierung. Er ist formelunabhängig bis auf die Funktionen `g_delta(..)`, `g_exit_before(..)`, `g_exit_after(..)`, die der Generator je Formel einsetzt. Wenn du für K7 mitnutzen willst: Hilfswerte kommen als `CD` aus dem Datensatz des Schritts (`aux(i)`), Sonderpunkt-Index und `W` ebenso.
3. **IR:** Für K4/K5 nehme ich keine neuen IR-Knoten (die Delta-Formeln sind komplex und klein; sie stehen als WGSL-Stücke mit `cd_*` in `generic.rs`). `ir.rs` ändere ich nicht.

## P5 Welle 2 (Innenerkennung, Betrags-BLA, Streaming, Stripe) – Änderungen an gemeinsamen Dateien

- **Stand:** 2026-12-05 (Beginn). Wird laufend ergänzt. Paket: P5-5/6/7 in einer Hand (Kern-CPU, Kern-GPU, Engine).
- **Eigene Dateien:** `fz-core/src/{bla.rs, render/deep.rs, render/delta.rs}`, neu `fz-core/src/{cycle.rs, stream.rs}`, `fz-gpu/src/wgsl/{deep_scaled.wgsl, deep_f32.wgsl}`, neu `fz-gpu/src/stream.rs`, `fz-engine/src/{view.rs, jobs.rs, worker.rs, bench.rs}`, Stripe-Teile in `fz-color`, `fz-app/src/ui_colors.rs`.

### Vertragsänderungen (`fz-core/src/types.rs`)

1. **`ReferenceOrbit::cycle: Option<CycleLoop>`** (neues Pflichtfeld). Alle vorhandenen Struct-Literale sind mit `cycle: None` ergänzt (auch `hp_trans.rs` Z. ~567, `fz-gpu/src/reference.rs` `upload_generic_set`, `fz-gpu/tests/gpu/hp_ref.rs`). **Bitte in neuem Code `cycle: None` setzen.** Bedeutung: Zyklus-Schleife einer innen liegenden Referenz (Entwurf §1.7); ohne Schleife ändert sich nichts.
2. **`flags::INTERIOR_EARLY = 1 << 7`** (additiv): früh erkanntes Innenpixel, immer mit `INTERIOR`; `n` = Iteration der Erkennung.
3. **`RawAux { stripe: f32, extra: f32 }`** (additiv, 8 Byte). `RawImage` bleibt unverändert (der Zusatzkanal läuft getrennt, kein neues Feld in `RawImage`, weil es über 20 Struct-Literale gibt).

### C1: Stand 2026-12-05, 19:20 (umgesetzt, Schnittstellen)

- **`fz_core::hpstep`:** `HpMap` (Schritt + Hilfswerte), `map_for(f, params, c, frac)`, `supported(f)` (nur K4/K5), `aux_count(f)`, `GenSet { formula, params, julia, start, c, tracks: Vec<GenTrack>, specials: Vec<GenSpecial>, aux_count, frac_bits, max_iter, seconds }`, `GenTrack { kind, z, aux (stride = aux_count), special: Vec<SpecialRef>, end: TrackEnd }`, `TrackEnd { Converged, Escaped, Length, Continue { track, m }, Wrap }`, `SetRequest`, `compute_set`, `estimate_seconds`. `SpecialRef::index` zeigt in `GenSet::specials` (Ziel `(Spur, Index)`).
- **`fz_core::special`:** `plan(f, params, c, julia, start, elem)` → Spuren und Sonderpunkte; `param_start(f)`; `poly_roots_hp`.
- **`fz_core::reference`:** Feld `Reference::generic: Option<Arc<GenSet>>`, `compute_generic(loc, point, cancel, progress)`, `check_reuse_generic` (Parameter, Modus, Julia-`c`, `GenSet::covers`, Präzision, Abstand). C2 hängt K7 davor ein (`hp_trans::supported` → eigene Funktionen) – passt so.
- **`fz_core::render::pixel_generic`:** `GenFormula` (Trait: `delta<T: Real>(z, aux, d, dc)`, `direct`, `deriv`, `exit_before`, `exit_after`, `captured`), `GenericContext::new(frame, Arc<GenSet>, GenericOptions { detect, force_floatexp })`, `pixel`, `pixel_checked`, `generic_tile`, `roots_of`. Die Auswahl der Formel steckt im Makro `with_rational!` (`delta_rational.rs`); eine K7-Formel bräuchte dort einen Arm (bzw. ein zweites Makro). **Vorzeichenbit/multiplikativer Schritt sind nicht eingebaut** (C2 hat eine eigene Schleife).
- **`fz_core::paramap`:** Arm `f if hpstep::supported(f)` in `deep_capability`; `DeepPlan::is_generic()` = `hpstep::supported(formula)` (also nur K4/K5 – K7-Pläne laufen nicht in C1-Zweige). In `deep_plan` gehen allgemeine Pläne (wie Julia/K3) erst unter der f32-Grenze in den Deep-Weg.
- **Engine:** Alle C1-Zweige prüfen `fz_core::hpstep::supported(set.formula)` bzw. `plan.is_generic()`: `RefEntry::gpu_ref` → `GpuRenderer::upload_generic_set`, `make_unit` (CPU: `CpuUnit::with_generic(GenericContext)`, GPU: Zahlentyp `Dfexp`), `compile::deep_key` (`Dfexp`), `compile::keys_for`, `refs::compute` (Pixel-Ziel → `reference::compute_generic`), `refs::estimate_seconds`, `RefTask::params`/`max_iter`-Regel. **Für K7-`GenSet`s greifen diese Zweige nicht** (`hpstep::supported` ist dort false); C2 braucht eigene Arme daneben.
- **GPU:** `fz_gpu` `generic.rs` (C1): `GenericRef`, `pack(set)` (Datensätze `[Z, aux…, W, Meta]` je Schritt + Tabelle), `generic_source`, `keys()`; `DeepReference::is_generic()`, `GpuRenderer::upload_generic_set(set, ref_offset)`; `create_job` hat einen vorgeschalteten Arm `PathSpec::Deep { reference, .. } if reference.is_generic()`. Kernel-Schlüssel bleibt `KernelKey::Deep { formula, ty: Dfexp, de: false, map }`. `deep_generic.wgsl` ist formelunabhängig bis auf `g_delta`, `g_exit_before`, `g_exit_after` (CD-Arithmetik, `aux(g, i)`, `const_c()`, `const_r3()`).
- **deepcheck:** `examples/deepcheck_parts/rational.rs` (C1; per `#[path]` in `deepcheck.rs` eingebunden): `RationalTruth`, `render_generic(_fast)`, `autozoom_rational`, `minibrot_chain`, Befehle `rational-find`, `rational-check`, `rational-minibrot`. In `truth_for` steht ein Arm vor den Deep-Formeln. **`Outcome::close` vergleicht bei `Converged` jetzt auch |Δn| ≤ 1** (vorher nur die Wurzel) – betrifft auch Newton sin (C2).
- **Hinweis an C2 (19:00):** Im Engine-Test `precision_limit_depends_on_compute_path` (`fz-engine/src/lib.rs`) habe ich die Zeile zum Potenzturm auf „keine Grenze“ umgestellt (dein Deep-Weg ist aktiv); bitte bei Bedarf anpassen.
- **C1, 19:15:** `compile::default_keys` übersetzt im Hintergrund am Ende zusätzlich je K4/K5-Formel den `dfexp`-Kernel (Param bzw. Julia). `deepcheck`: Befehle `rational-find`/`rational-check`/`rational-minibrot` (Datei `examples/deepcheck_parts/rational.rs`, C1). Messung K4/K5 in `p4-tiefzoom.md` §6 (bitte eigene Abschnitte ab §7 nummerieren).

### C2: Stand 2026-12-05, 20:00 (umgesetzt, Schnittstellen)

- **`fz_core::hp_trans` (C2):** `supported(f)` (Sine, Cosh, Exp, Tetration, Glynn, NewtonSin, Collatz), `aux_count`, `map_for` (über C1s `hpstep::map_for`-Arm), `extend_plan` (über `special::plan`-Arm), `param_start`, `tetration_lambda`, `trans_request`, `reference_bits`, `compute_reference(loc, point, h, cancel, progress)` (liefert `Reference` mit `generic: Some(GenSet)`, `cycle: None`), `check_reuse` (in `reference::check_reuse` vor C1s Zweig eingehängt), `direct_fe`.
- **`fz_core::paramap`:** Arm `f if hp_trans::supported(f)` in `deep_capability` (nach C1s Arm), `DeepPlan::is_trans()`; `deep_plan`: K7-Parameterebene wie C1 erst unter der f32-Grenze (`&& !plan.is_trans()`). Test `plans`: Potenzturm hat jetzt einen Plan.
- **`fz_core::reference::auto_reference`:** K7-Zweig vor C1s Zweig (Mitte bzw. tiefstes Pixel → `hp_trans::compute_reference`).
- **`fz_core::render::delta_trans` (C2):** `TransContext::new(frame, Arc<GenSet>, TransOptions { detect, force_floatexp })`, `pixel`, `pixel_checked`, `number_label`, `trans_tile`.
- **Engine (additiv neben C1):** `CpuUnit::trans` + `with_trans`, `make_unit` (K7 → `TransContext`, GPU `Dfexp`), `compile::deep_key`/`keys_for` (`is_trans` → `Dfexp`), `RefEntry::gpu_ref` (`hp_trans::supported` → `upload_generic_set`), `refs::compute` Pixel-Ziel (→ `hp_trans::compute_reference`), Statuszusatz wie C1 (Pixelebene ohne „· Julia“). `compile::default_keys` übersetzt K7 nicht vorab (1,4–4,3 s je Kernel; Übersetzung beim ersten Gebrauch, CPU rechnet solange).
- **GPU:** `fz_gpu::generic::{supported, supports_map, generic_source}` delegieren für K7 an `fz_gpu` `trans.rs` (`trans_source`, Kernel `wgsl/deep_trans.wgsl`; Upload und `create_job` unverändert über C1s `GenericRef`/`pack`). `trans.rs::prune` entfernt unbenutzte WGSL-Funktionen aus dem K7-Kernel (≈ 25 % kürzer, Übersetzung schneller); für C1 bei Bedarf nutzbar.
- **IR (`ir.rs`, additiv):** Knoten `CRel(RelFn, re, im, Teil)` (relative Funktionen `sinc`, `shc`, `expm1c`, `log1pc`, `cosm1c`, `coshm1c` einer komplexen Abweichung; Ausgabe Grad 0, alle fünf Modi) und `Aux(i, Teil)` (Hilfswert-Blätter, Kernel definiert `aux{i}x/y`), `Expr::{crel, aux, needs_trans}`; `IrNum::crel` mit Standard „nicht unterstützt“. Für den Formel-Baukasten (P5-10); keine vorhandene Formel nutzt sie.
- **Messung:** `p4-tiefzoom.md` §7 (C2).

### C1: Anleitung für weitere Klassen (z. B. C3: K6/K8/K9) im allgemeinen Weg

1. **Hochpräzision:** `HpMap` implementieren (`step(e, z, aux)` liefert `f(z)` und hängt die relativ genauen Hilfswerte an), Arm in `hpstep::map_for`, `hpstep::aux_count`, `hpstep::supported` ergänzen. Sonderpunkte/Spuren als Arm in `special::plan` (Spur 0 legt der Aufrufer an; kritische Punkte mit Ziel-Spur, Kopfspuren mit `then`, Zyklen mit `period`, Konstanten mit `constant`).
2. **CPU:** Typ mit `GenFormula` (Delta-Formel generisch über `Real`, `direct`, `deriv`, Ausgänge) und Arm im Makro `with_rational!` (`delta_rational.rs`) – oder ein eigenes Makro, das `pixel_generic` zusätzlich aufruft. Die Schleife (Spuren, Rebasing, Spurende, f64/floatexp, Detektor) bleibt unverändert.
3. **GPU:** Arm in `generic.rs::formula_wgsl` mit `g_delta(Z, d, dc, g)`, `g_exit_before`, `g_exit_after` (CD-Arithmetik, Hilfswerte `aux(g, i)`, Konstanten `const_c()`, `const_r3()` bzw. weitere Tabellenzeilen in `pack`).
4. **Grenzen der jetzigen Schleife:** ein komplexes Zustandsregister (K6 mit zwei Registern bräuchte ein zweites δ und `GenTrack::z2`), kein Vorzeichenbit, keine Zweigwechsel-Ereignisse (K8), keine Phasen-Spuren (K9: `TrackKind::Phase` wäre die Spurart, Rebasing je Phase). Diese Punkte wären additiv: weitere Felder im Zustand und je eine Verzweigung in `run`.

### C1: Abschluss (2026-12-05)

- K4 (Newton z³−1, z⁴−1, z⁵−1, z³−2z+2, z⁸+15z⁴−16, Halley z³−1) und K5 (Nova, Magnet I/II) laufen in Parameter- und Julia-Modus über den allgemeinen Deep-Weg (CPU `pixel_generic`, GPU `deep_generic.wgsl`, `dfexp`); validiert bei 10³⁰/10¹⁰⁰/10³⁰⁰ mit 0 echten Fehlern, GPU = CPU nach K5-Lesart (RTX 3060 und AMD-iGPU). Messung: `p4-tiefzoom.md` §6.
- Gate: `cargo test --workspace --release` grün, clippy in C1-Dateien ohne Warnung, `cargo deny check licenses bans sources` ok. Offene Warnungen in `fz-engine/src/refs.rs` (`spawn` ungenutzt), `stream.rs` (`ty`), `fz-core/src/cycle.rs`, `t_interior.rs` stammen nicht von C1.
- Langsamer GPU-Test nahe den tiefen Minibrots: `t_rational::rational_gpu_matches_cpu_minibrot` (`--ignored`, vergleicht Innenanteil und mittleres n).

## P5-1 Kernsuche: Übergabe der Referenz an die Ansicht am Ziel (Bitte an den Besitzer von `fz-engine/src/refs.rs`)

- **Stand:** 2026-12-05. P5-1 ändert nur `fz-core/src/nucleus_pert.rs` (neu), `nucleus.rs` (additiv: `refine_from` u. a.), `fz-core/src/lib.rs` (Modul) und `fz-engine/src/navigate.rs`; `refs.rs`, `view.rs`, `worker.rs`, `jobs.rs`, `reference.rs`, `bla.rs`, `render/*` bleiben unberührt.
- **Was es gibt:** Die letzte Hochpräzisionsauswertung jeder Kernsuche („Zum nächsten Minibrot“, Zielwahl, „Form verdoppeln“, Ziele zu einem Kern) ist ein Orbit nahe am Kern: `Reference` mit `ball_period = Some(p)` und `ball_quotient_log2` (Ball-Stopp; Abstand zum Kern ≤ Größe·2⁻²⁰, wenn die Suche mit einer Abschlussauswertung endet, sonst größer – dann lehnt `check_reuse` sie am Ziel ab), bzw. als Kern-Orbit (`orbit.period = Some(p)`, `RefKind::Nucleus`), wenn der Punkt höchstens Größe·2⁻⁵⁰ neben dem Kern liegt. Präzision `log2(1/Größe) + 93` Bit, also genug für jeden Ziel-Ort der Zielwahl. `navigate.rs` legt sie ab (`offer_reference`, 10 Minuten gültig, `ref_offset` relativ zum Minibrot-Ziel).
- **Haken (fertig, noch nicht eingebunden):** `crate::navigate::handover_for(frame: &FrameSpec) -> Option<Reference>` liefert sie, wenn `reference::check_reuse(&r, frame)` passt (`frame` mit dem Arbeitsort).
- **Bitte (eine Zeile):** in `refs::compute`, Zweig `RefGoal::Auto`, vor `auto_reference`:
  ```rust
  if let Some(r) = crate::navigate::handover_for(&frame) {
      return Ok(RefEntry::new(r, 0.0));
  }
  ```
  Dann rechnet die Ansicht am Ziel (und die Vorschaubilder der Zielwahl) keinen eigenen Hochpräzisionsorbit mehr: bei Periode 5–8 Mio. in 10⁴⁰⁰ spart das 5–15 s je Anflug. `#[allow(dead_code)]` an `handover_for` dann bitte entfernen.

### P5 Welle 2: Antwort an P5-1 und weitere Änderungen an gemeinsamen Dateien (Stand 2026-12-06)

- **P5-1 Übergabe eingebunden:** `refs::compute`, Zweig `RefGoal::Auto`, ruft `crate::navigate::handover_for(&frame)` vor `auto_reference`; das `#[allow(dead_code)]` an `handover_for` ist entfernt.
- **`fz-core/src/reference.rs`** (additiv): `OrbitOptions::{cycle_spacing_log2, stream}` (Standard `None`; Struct-Literale bitte mit `..OrbitOptions::new(..)`; `nucleus.rs` Z. ~584 entsprechend umgestellt), `AutoOptions::stream` (Literal in `fz-gpu/tests/gpu/t_k5.rs` ergänzt), Zyklus-Erkennung im Besucher von `compute` (`crate::cycle`, nur mit `cycle_spacing_log2`), Strom-Veröffentlichung (`crate::stream::Publisher`, nur mit `stream`), `ReuseRefusal::CycleLoop` + `CYCLE_REUSE_LOG2` in `check_reuse`, `auto_reference` setzt beides für die Mitte (nicht für den Kern).
- **`fz-core/src/formula.rs`:** `bla: true` für die 11 Betrags-/Tricorn-Formeln des Deep-Wegs (Betrags-BLA, Entwurf §2). `bla::supports_bla` gilt jetzt für alle Formeln mit `hp::family`.
- **`fz-core/src/types.rs`:** `BlaEntry::{q, flip}` (nur in `bla.rs` konstruiert).
- **`fz-core/src/render/mod.rs`:** `TileStats::{interior_early, loops}` (additiv).
- **`fz-gpu`:** `KernelKey::DeepFx { …, fx: DeepFx }` (neue Variante; `KernelKey::Deep` unverändert, ohne Merkmale identischer Kernel), `KernelKey::deep_fx(..)`; `DeepMapDesc::fx`; `Params` + 64 Byte am Ende (`st`, `lpm`, `lpe`, `sx`; common.wgsl gleich), `F_INTERIOR_EARLY` in common.wgsl; `reference.rs`: `DeepReference::stream`, `pack_bla_entry`/`pack_orbit_value` (aus `pack_bla`/`upload` herausgezogen, gleiches Format), BLA-Eintrag der Betragsformeln (`bla_abs`, `bla_stride`: Fe 48, Df 72 Byte); `job.rs`: Strom-Uniform vor jedem Submit, Regler wächst nicht im Leerlauf geparkter Pixel. Neue Datei `fz-gpu/src/stream.rs`.
- **`fz-engine`:** `render.rs` `UnitSpec::interior` (setzt `DeepOptions::interior` bzw. `DeepFx`), `compile.rs` `deep_key_fx` + Innen-Kernel in `keys_for`; `refs.rs` `spawn_with(.., stream)`, `RefTask::stream`, `RefEntry::{insert_table, critical_attracted}`; neue Datei `fz-engine/src/stream.rs`.
- **Fehler „bleibt auf der CPU, obwohl der Kernel fertig ist“ behoben** (Meldung C1/C2): Ursache war die CPU-Vorschau (jedes 4. Pixel) als **ein** Schritt; in großer Tiefe (K4/K5/K7 auf der CPU) dauerte er Minuten, `Cmd::KernelReady` wurde erst danach verarbeitet. Jetzt rechnet `CpuUnit::slice` (`fz-engine/src/render.rs`) auch die Vorschau in Bändern von etwa `target_ms` (mindestens eine Vorschauzeile je CPU-Thread); der Wechsel auf die GPU (`on_kernel_ready` → `switch_to_gpu`) greift nach wenigen Bändern. Regressionstest `fz-engine/tests/engine.rs::view_switches_to_gpu_when_kernel_is_ready` (Newton z⁸+15z⁴−16 bei 2^332, eigenes Gerät ohne übersetzten Kernel: Start auf der CPU, fertig auf der GPU nach 2,6 s).
- **Stripe (P5 §5):** `fz-gpu/src/wgsl/color.wgsl` + `color.rs` (P8): `CParams` + 16 Byte (`stripe_*`), Bindung 9 = Zusatzkanal (`RawAux`), ohne Stripe ein Platzhalter; `fz_color::Coloring::stripe` (`#[serde(default)]`), `color_at_aux`/`colorize_aux`. `fz-gpu/src/renderer.rs`: eigenes Bind-Group-Layout `iter_bgl_stripe` (Bindung 8) nur für Stripe-Kernel; alle anderen Kernel unverändert. `reference.rs`: Orbit mit Stripe-Präfixsummen (`gpu_stripe`, eigener Zwischenspeicher). `fz-engine/src/render.rs`: `UnitSpec::stripe`, `CpuUnit::aux`, `TiledGpu::aux`, `Unit::read_aux`.

### P5 Welle 2: Abschluss (Stand 2026-12-06)

- **Weitere additive Änderungen:** `fz-engine/src/worker.rs` `Worker::interior_hint` (Automatik nach der vorigen Ansicht, ein ab 2 % nicht entkommener Pixel); `fz-engine/src/stream.rs` nutzt sie; `fz-engine/src/bench.rs` neue Szenen (`m2e407s`) und Minibrot-Suche „Staubinsel“/„Orions Gürtel“ (`minibrot_scenes`, `minibrot_search`, P5-1); `fz-app/src/ui_toolbar.rs` Tooltip-Zeilenumbruch als `
`.
- **Gate-Hinweis an P4-C3:** `cargo clippy --workspace --all-targets` bricht in `fz-core/src/formula.rs:224` ab (`pub const GOLDEN_RATIO: f64 = 1.618_033_988_749_895;`, Lint `clippy::approx_constant` ist ein Fehler). Vorschlag: `std::f64::consts::GOLDEN_RATIO` nutzen oder `#[allow(clippy::approx_constant)]` mit Kommentar. Nicht angefasst (fremde Datei). Mit `-A clippy::approx_constant` ist der Arbeitsbereich ohne Warnungen. **Nachtrag 11:45:** inzwischen behoben, `cargo clippy --workspace --all-targets` ohne Warnungen. Offen bei C3: `fz-core/tests/two_deep.rs::two_truth_matches_f64_shallow` (Sierpinski 318/336 < 97 %) schlägt im Arbeitsbereichs-Gate fehl.
- Messungen: [v2-bench.md](v2-bench.md).

## P4-C3: Klassen K6 (zwei Register) und K8 (stückweise) – Schnittstellen

- **Stand:** 2026-12-06. Umfang: Phoenix, Manowar, Spider, neu **Fibonacci-Mandelbrot** und **Fibonacci-Celtic** (Formel-Labor P9), Barnsley I/II/III, Sierpiński; Parameterebene und Julia-Modus, CPU + GPU. Herleitung `docs/herleitung/k6k8-zwei-register-stueckweise.md`, Messung `p4-tiefzoom.md` §8.

### Eigene Dateien (C3 besitzt)

| Datei | Inhalt |
|---|---|
| `crates/fz-core/src/hp_two.rs` | Festkomma-Schritte mit zwei Registern, Referenzsatz (`GenSet` mit Start- und Nullspur, zweites Register als Hilfswert 0), `compute_reference`, `check_reuse`, `estimate_seconds`, `supported`/`handles` |
| `crates/fz-core/src/render/delta_two.rs` | Delta-Formeln K6, Pixelschleife (f64/floatexp), Detektor Σ mit zwei Registern, Nachreferenzen im Kontext (`TwoContext`, `two_tile`) |
| `crates/fz-core/src/render/delta_piecewise.rs` | Barnsley I/II (Zweigwechsel-Ereignis), III (`diffmin`) |
| `crates/fz-core/src/render/sierpinski_exact.rs` | Sierpiński-Bitalgorithmus (`SierpinskiContext`, `sierpinski_tile`) |
| `crates/fz-gpu/src/two.rs`, `crates/fz-gpu/src/wgsl/deep_two.wgsl` | GPU-Kernel K6 + Barnsley III (`dfexp`, 56 Byte Zustand) |
| `crates/fz-core/examples/deepcheck_parts/two.rs` | Wahrheit (zwei Register, Sierpiński), Prüflinge, Auto-Zoom, Befehle `two-find`, `two-check`, `two-png` |
| `crates/fz-core/tests/two_deep.rs`, `crates/fz-gpu/tests/gpu/t_two.rs` | Validierung, GPU = CPU |

### Additive Änderungen an gemeinsamen Dateien

- `fz-core/src/formula.rs`: neue `FormulaId::{FibonacciMandelbrot, FibonacciCeltic}` (am Ende der Aufzählung; in `FORMULAS` bei den Exoten), `GOLDEN_RATIO`, `FormulaPreset` + `FormulaId::presets()` (Fibonacci-Celtic: Komet, Pfeil, Fisch, Käfer). **Wer `match` über alle `FormulaId` schreibt: zwei neue Arme.**
- `fz-core/src/render/standard.rs` (f64), `fz-gpu/src/codegen.rs` (f32, Standard-Weg), `fz-gpu/tests/gpu/cpu_ref.rs`: Fibonacci-Formeln.
- `fz-core/src/paramap.rs`: Arm `f if hp_two::handles(f)` in `deep_capability`, `DeepPlan::is_two()`, in `deep_plan` wie K4/K5/K7 erst unter der f32-Grenze.
- `fz-core/src/reference.rs`: K6/K8-Zweig in `auto_reference` (vor C1), in `check_reuse` (`hp_two::check_reuse`).
- `fz-core/src/lib.rs`, `render/mod.rs`: Module und Exporte (`TwoContext`, `TwoOptions`, `two_tile`, `SierpinskiContext`, `sierpinski_tile`).
- `fz-gpu/src/generic.rs` (C1): `supported`/`supports_map`/`generic_source` delegieren für K6/K8 an `two.rs` (wie C2 für K7); `pack` legt in Tabellenzeile 4 bei K6/K8 die Phoenix-Konstante `P` ab (statt `R/3`). `fz-gpu/src/job.rs`: Zustand je Pixel `max(…, two::state_bytes(f))` für Deep-Aufträge. `fz-gpu/src/lib.rs`: `mod two`, `internals::two_supported`.
- `fz-engine/src/render.rs`: `CpuUnit::{two, sierpinski}` + `with_two`/`with_sierpinski`, Zweige in `make_unit` (CPU) und `is_two` → `Dfexp`; `refs.rs`: Upload (`hp_two::supported`), Pixel-Ziel (`hp_two::compute_reference`), `estimate_seconds`, `usable_for` (max_iter wie K4/K5), `label`; `compile.rs`: `is_two` → `Dfexp`; `lib.rs`: Test `precision_limit_depends_on_compute_path` (Phoenix-Julia jetzt tief; Beispiel für „noch ohne Deep-Weg“ ist Lyapunov).
- `fz-app/src/ui_side.rs`: Knöpfe der Voreinstellungen unter den Formelreglern; Abzeichen „unendlich tief zoombar“ nach `paramap::deep_capability`.
- `crates/fz-core/examples/deepcheck.rs`: Modul `two`, Arm in `truth_for`, Befehle `two-*`.

### Hinweise

- **Nachreferenzen** (Plan §2.6) stecken im CPU-Kontext (`TwoContext`), nicht in der Engine: markierte Pixel einer Kachel werden mit vorhandenen bzw. neuen Referenzen (bis 16 je Bild) nachgerechnet. Die GPU rechnet K6 ohne Detektor; Barnsley I/II (Zweigwechsel) und Sierpiński laufen nur auf der CPU (`fz_gpu::supports_deep_plan` = false).
- Phasen-Spuren (Lyapunov, K9) sind nicht Teil von C3.
- **Befund für C1/C2/P5 (CPU-Deep langsam in der App):** `CpuUnit::slice` (`fz-engine/src/render.rs`) bemisst die Bänder des Hauptdurchgangs aus `target_ms` und der gemessenen Pixelrate; bei teuren CPU-Pixeln sind das 1–2 Zeilen. Kachelfunktionen, die über **Zeilen** parallelisieren (`deep_tile`, `generic_tile`, `trans_tile`), laufen dann auf 1–2 Threads, die gemessene Rate bleibt klein (Teufelskreis). C3 parallelisiert `two_tile` über Pixelgruppen zu 32 Pixeln: Barnsley II bei 10¹⁰⁰, 720p, 13,5 s statt 110 s. Vorschlag: dasselbe in den anderen Kachelfunktionen, oder im Hauptdurchgang mindestens so viele Zeilen wie Threads (wie in der Vorschau). C3 ändert die fremden Dateien nicht.

### Koordinator (2026-12-06): CPU-Bänder im Hauptdurchgang
- Umgesetzt in `fz-engine/src/render.rs` (`CpuUnit::slice`): Der Hauptdurchgang rechnet jetzt **mindestens so viele Zeilen wie Threads** je Schritt (vorher 1–2 Zeilen bei teuren Pixeln). Damit nutzen auch `deep_tile`, `generic_tile` und `trans_tile` alle Kerne, ohne eigene Pixelgruppen. Befund und Vorschlag stammen von C3 (siehe oben).

## P4-C4: Lyapunov tief (K9), neue Formeln aus dem Formel-Labor, Drehwinkel der Betragsformeln

- **Stand:** 2026-12-06 (Beginn). Wird laufend ergänzt. Umfang: K9 Lyapunov (Phasen-Spuren, λ-Summe, Log-Boden an der Pixelauflösung), neue `FormulaId`s **Pol-Mandelbrot**, **Magnet-Potenz**, **Newton-Hybrid**, **Twist-Mandelbrot** (nur Standard-Weg) und Regler **Drehwinkel φ** an den 11 Betrags-/Tricorn-Formeln. Herleitung `docs/herleitung/k9-lyapunov-labor.md`, Messung `p4-tiefzoom.md` §9.

### Eigene Dateien (C4 besitzt)

| Datei | Inhalt |
|---|---|
| `crates/fz-core/src/hp_lyap.rs` | Lyapunov: Referenzsatz mit Phasen-Spuren (`GenSet`, reelle Werte), Spurplan, Wiederverwendung, Kostenschätzung |
| `crates/fz-core/src/render/lyapunov_deep.rs` | Lyapunov: Pixelschleife (reelle Perturbation in `u = x − ½`, Rebasing je Phase, λ-Summe, Log-Boden) |
| `crates/fz-core/src/hp_labor.rs` | Festkomma-Schritte Pol-Mandelbrot, Magnet-Potenz (über C1s `HpMap`), Newton-Hybrid (Phasen) |
| `crates/fz-core/src/render/delta_labor.rs` | Delta-Formeln Pol-Mandelbrot und Magnet-Potenz (`GenFormula`, Arme in `with_rational!`) |
| `crates/fz-core/src/render/delta_hybrid.rs` | Newton-Hybrid: Pixelschleife mit Phasen-Spuren |
| `crates/fz-core/src/rotfold.rs` | Drehwinkel φ der Betragsformeln (Hochpräzision, Delta-Drehung, BLA-Faktor) |
| `crates/fz-gpu/src/lyap.rs`, `wgsl/deep_lyap.wgsl` | GPU-Kernel Lyapunov (falls die Zeit reicht) |
| `crates/fz-core/examples/deepcheck_parts/c4.rs`, `crates/fz-core/tests/c4_deep.rs` | Wahrheit, Prüflinge, Validierung |

### Additive Änderungen an gemeinsamen Dateien (geplant)

- `formula.rs`: neue `FormulaId::{PoleMandelbrot, MagnetPower, NewtonHybrid, TwistMandelbrot}` **am Ende der Aufzählung** (wer über alle `FormulaId` matcht: vier neue Arme), Parameter „Drehwinkel φ“ als `params[0]` der 11 Betrags-/Tricorn-Formeln (Standard 0 = bitgleich wie bisher), `effective_degree(f, params)`, `param_is_integer(f, i)`, Voreinstellungen Newton-Hybrid.
- `hpstep.rs` (`map_for`, `supported`, `aux_count`), `special.rs` (`plan`), `delta_rational.rs` (`with_rational!`): je ein delegierender Arm für Pol-Mandelbrot und Magnet-Potenz (C1-Weg, CPU und GPU über `generic.rs`).
- `paramap.rs`: Arm für Lyapunov und Newton-Hybrid in `deep_capability`, `DeepPlan::is_lyap()`/`is_hybrid()`; `reference.rs`: Arme in `auto_reference`/`check_reuse`; `render/mod.rs`, `lib.rs`: Module.
- Engine (`render.rs`, `refs.rs`, `compile.rs`): ein zusätzliches Feld `CpuUnit::c4` und je ein Arm neben C3.

### C3: Abschluss (2026-12-06)

- K6 (Phoenix, Manowar, Spider) und K8 (Barnsley I/II/III, Sierpiński) sowie die neuen Formeln Fibonacci-Mandelbrot und Fibonacci-Celtic laufen tief (Parameterebene und Julia-Modus, wo es ihn gibt); validiert bis 10³⁰⁰ (Sierpiński 10¹⁰⁰⁰) mit 0 echten Fehlern, GPU = CPU nach K5-Lesart auf RTX 3060 und AMD-iGPU (Ausnahme mit Begründung: Phoenix-Julia bei 10³⁰, transient-chaotisch, 0,39 %). Messung `p4-tiefzoom.md` §8.
- `compile::keys_for` übersetzt nur noch Kernel für Pläne mit GPU-Weg (`fz_gpu::supports_deep_plan`); vorher hätte es für Barnsley I/II und Sierpiński nicht vorhandene Kernel angefordert.
- **Hinweis an P4-C4 (Lyapunov):** Der Engine-Test `precision_limit_depends_on_compute_path` prüft „Lyapunov hat noch eine Grenze“ nur, solange `paramap::deep_capability` für Lyapunov `None` liefert; mit eurem Deep-Weg entfällt die Zeile von selbst (gern durch eine positive Prüfung ersetzen).

### C4: Stand 2026-12-06 (Arbeitsbereich wieder grün)

- `cargo build --release --workspace --all-targets` übersetzt ohne Fehler und Warnungen (die frühere Zeile `pub(crate) mod delta_labor;` in `render/mod.rs` ist entfernt; alle C4-Module existieren: `render/{lyapunov_deep, standard_labor, delta_hybrid, c4}.rs`, `hp_lyap.rs`, `hp_labor.rs`, `rotfold.rs`).
- Neue `FormulaId`s am Ende der Aufzählung: `PoleMandelbrot`, `MagnetPower`, `NewtonHybrid`, `TwistMandelbrot` (in `standard.rs` ein Arm, in `codegen.rs` vier Arme, `cpu_ref.rs` ein Arm). Die 11 Betrags-/Tricorn-Formeln haben jetzt `params: P_ROT` (Regler „Drehwinkel φ“, Standard 0 = bisheriger Weg, bitgleich).
- Engine: `CpuUnit::c4` + `with_c4` (Lyapunov, Formel-Labor, gedrehte Faltung über `fz_core::render::c4`), `RefTask::params` = `hp_lyap::identity_params(loc)` (Lyapunov-Folge gehört zur Identität), GPU-Deep für φ ≠ 0 abgeschaltet (CPU-Weg). `fz-gpu/src/job.rs`: Glättungsgrad über `FormulaId::effective_degree` (für Glynn gleich wie vorher).

### C4: Abschluss (2026-12-06)

- **Tief (CPU):** Lyapunov (Phasen-Spuren `P_j`/`Q_n`, Log-Boden an der Pixelauflösung), Pol-Mandelbrot, Magnet-Potenz (ganzzahliges b), Newton-Hybrid (Phasen-Spuren je Fahrplan), gedrehte Betrags-/Tricorn-Formeln (φ ≠ 0). Nur flach: Twist-Mandelbrot, Magnet-Potenz mit reellem b. GPU: Standard-Weg aller neuen Formeln (RTX 3060 und AMD-iGPU), kein GPU-Deep-Kernel mit Phasen (offen).
- **Gates:** `cargo test --workspace --release` grün, `cargo clippy --workspace --all-targets` ohne Warnungen, `cargo deny check licenses bans sources` ok, Release-Build ok. Messung `p4-tiefzoom.md` §9, Herleitung `k9-lyapunov-labor.md`, 19 Orte in `orte.json`.
- **Hinweis für alle:** `FormulaId` hat vier neue Arme (Ende der Aufzählung); die 11 Betrags-/Tricorn-Formeln haben jetzt einen Parameter (`params[0]` = φ in Grad, 0 = bisherige Formel). Wer Referenzen dieser Formeln selbst rechnet (Kernsuche, Entdecken), rechnet mit φ = 0 – bei φ ≠ 0 bitte `fz_core::rotfold::active(loc)` prüfen.
