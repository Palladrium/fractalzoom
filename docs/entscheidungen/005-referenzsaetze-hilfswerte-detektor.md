# ADR 005: Referenzsätze, Hilfswerte, Detektor (Tiefzoom für alle Formeln, P4)

- **Status:** angenommen
- **Datum:** 2026-12-05
- **Grundlage:** Plan [tiefzoom-alle-formeln.md](../herleitung/tiefzoom-alle-formeln.md) §11.2 (WP0), §12 (Entscheidungen des Nutzers); Herleitung [paramap.md](../herleitung/paramap.md); Messung [p4-tiefzoom.md](../messungen/p4-tiefzoom.md) §5.
- **Ergänzt:** ADR 001 (zwei Rechenwege), ADR 002/004 (Zahlentyp-Leiter, gilt unverändert auch für die neuen Wege).

## Kontext

V1 rechnet nur die 15 Deep-Formeln in der Parameterebene tief. Der Julia-Modus lief direkt in f64 und endete um Zoom 10¹³–10¹⁴ („f64 (Grenze)“, Pixelbrei; Rückmeldung des Nutzers bei 2,65·10¹⁴). Der Nutzer will jedes Fraktal „so tief wie technisch möglich“. Der Plan (P2) zeigt, dass alle 41 Formeln mit vier Bausteinen tief gehen: Perturbation mit Delta-Algebra, Rebasing auf die Orbits der singulären Werte, Umschalten auf direkte Rechnung, Detektor mit Nachreferenzen. Dafür brauchen die Verträge mehr als einen Referenzorbit je Bild, relativ genaue Hilfswerte je Schritt, Orbitwerte ohne Unterlauf der kleinen Komponente und einen Julia-Parameter in Hochpräzision.

Entscheidungen des Nutzers (§12, „so tief wie technisch möglich“): Julia-Parameter in Hochpräzision; weiche Zoomgrenze 2²⁰ mit Zeitschätzung ab ≈ 10⁵⁰⁰⁰; nicht reparierbare Pixel wählbar „markiert“ (Standard) oder „exakt“; Reihenfolge Julia → Kehrwert/Lambda → Potenzturm.

## Optionen

1. **Mehrere unabhängige Referenzen** je Bild (eine je Spur, eigene Uploads, eigene Kernel-Bindungen): kein neuer Vertrag, aber jede Spur bräuchte eigene Puffer, eigene Tabellen-Bindings und eine Spur-Variable im Pixelzustand; der Kernel müsste zwischen Puffern wechseln.
2. **Referenzsatz** (`ReferenceSet`) mit Spuren in einem gemeinsamen Format, auf der GPU hintereinander in einem Puffer: ein Binding, der globale Index `m` bestimmt die Spur, Rebasing setzt `m` auf den Anfang der Ziel-Spur.
3. **Hochpräzision pro Pixel** für den Julia-Modus: einfach, aber 10- bis 100-mal langsamer (Plan §7).

## Entscheidung

**Option 2.** Verträge (alle additiv außer `OrbitZ`):

| Vertrag | Änderung |
|---|---|
| `fz-core::types::OrbitZ` | Orbitwert mit Exponent **je Komponente** (P3 §3); `ReferenceOrbit::z: Vec<OrbitZ>` (ändernd). Behebt den Burning-Ship-Achsenfehler ab 1e320 im Orbit; `CFexp` bleibt für BLA und Versätze. |
| `fz-core::types::{ReferenceSet, Track, TrackKind, TrackAux, SpecialRef}` | Referenzsatz: Spur 0 = Startspur, `rebase_track` = Rebasing-Ziel; Art `Center`, `Critical(j)`, `Phase(j)`, `Constant`; Hilfswerte `aux` (Werte mit `stride`, nächster Sonderpunkt `special`, zweites Register `z2`) für K4–K9, in Welle B leer. BLA-Tabellen je Spur (Liste parallel zu den Spuren). |
| `fz-core::reference::Reference` | `julia: Option<JuliaTracks>` (Parameter `c` und kritischer Orbit), `set()` liefert den Referenzsatz. `formula` ist die Formel des **Rechenwegs** (K3: Mandelbrot), `point` liegt im Arbeitsraum. |
| `fz-core::formula::DeepClass` | Klasse K1–K9 je Formel (`FormulaId::deep_class`), Metadaten. `ComputePath` bleibt die Kennzeichnung „hat eigene Delta-Formel“; ob ein Ort tief rechnet, sagt `paramap::deep_plan`. |
| `fz-core::paramap` (neu) | `DeepPlan` (Abbildung `Param`/`Julia`/`Inverse`/`Lambda`, Rechenformel, Lambda-Fluchttest), `deep_plan(loc, w, h)` (Wegwahl), `work_location` (Arbeitsort), `MapParams` (exakte Pixelabbildung). |
| `fz-core::location` | `Location::julia_hp: Option<JuliaHp>` (gilt, solange `julia` seine f64-Rundung ist), `LocationDto::julia_hp` (Dezimalstrings, optional); `MAX_ZOOM_LOG2 = 2²⁰`, `SOFT_ZOOM_WARN_LOG2 ≈ 10⁵⁰⁰⁰`, Dezimalexponent bis 400.000. |
| `fz-core::types::flags::APPROX` | Bedeutung festgelegt: „markiert, nicht repariert“ (Detektor Σ > τ). |
| `fz-core::render::DeepOptions` | Arbeitsort, vorbereitete Spuren, BLA je Spur, Zahlentyp, Detektor. |
| `fz-gpu` | `KernelKey::Deep { map: GpuMap }`, `FrameDesc::deep: Option<DeepMapDesc>`, `GpuRenderer::upload_reference_set`, `DeepReference::tracks`; Uniform um Spur-Grenzen und Tabellen der zweiten Spur erweitert (784 Byte). |
| `fz-engine` | `reference_estimate_seconds(loc, h)` (Hinweis an der weichen Grenze); `precision_limited` meldet für alle Orte mit Deep-Weg keine Grenze. |
| `RawPixel` | **unverändert** |

**Detektor:** Die laufende Fehlerschranke `Σ = Σ ε|δ_k|/σ_k` (Plan §2.3) ist im CPU-Kern umgesetzt (`DeepOptions::detect`, `pixel_checked`) und dient in Welle B der Validierung. Entkommene Pixel mit `Σ > 10⁻³` Pixel bekommen `APPROX`; Innenpixel gelten als Fangbereich. Die App rechnet ohne Detektor (doppelte Kosten), weil der Julia-Modus der Klassen K1/K2 mit Rebasing auf den kritischen Orbit keine reparaturbedürftigen Pixel hat (gemessen an 63 Prüforten bis 10⁻³⁰⁰: kein markiertes Pixel, außer an einem entarteten Ort, an dem die Referenz zusammen mit allen Pixeln entkommt – dort schlägt der Detektor wie vorgesehen an, p4-tiefzoom.md §5.6).

**Kritischer Orbit:** Er muss `max_iter` abdecken oder entkommen sein (`reference::critical_covers`); kürzere werden nicht wiederverwendet. Anders als bei der Startspur ist sein Ende nicht harmlos: Danach läuft das Pixel mit makroskopischem δ weiter, und eine spätere Annäherung an den kritischen Punkt aus makroskopischem Abstand löscht seine Lage aus (gemessen, p4-tiefzoom.md §5.6).

**Rückfall für nicht reparierbare Pixel** (Nutzerentscheidung 3, für die Klassen mit Nachreferenzen, Welle C): Einstellung `EngineSettings::unrepaired: Unrepaired { Marked, Exact }` mit Standard `Marked` (Pixel behält das Perturbationsergebnis und `APPROX`, die Färbung zeigt es normal); `Exact` rechnet markierte Pixel in Hochpräzision pro Pixel nach (Plan §7, Kosten bei 480p/10¹⁰⁰⁰ Minuten). Die Einstellung kommt mit der Nachreferenz-Schleife (`fz-engine/src/glitch.rs`, WP7 Welle C); bis dahin gibt es nichts zu reparieren.

## Begründung

- Ein Puffer je Format und ein globaler Index halten die GPU-Änderung klein (Plan §5 Punkt 6: „die kleinste GPU-Änderung im ganzen Plan“): Der Pixelzustand wächst nicht, die Kernel bleiben generiert, die Parameterebene ist der Sonderfall „eine Spur, Rebasing auf 0“.
- Das Rebasing auf den Orbit des kritischen Punkts ist exakt (er beginnt bei 0) und 3–4 Größenordnungen genauer als „Perturbation bis makroskopisch, dann direkt“ (Plan E2). Gemessen in Welle B: 0 echte Fehler bis 10⁻³⁰⁰, GPU = CPU (p4-tiefzoom.md §5).
- Die Parametertransformationen (Kehrwert, Lambda) brauchen keine neue Rechenformel: Der Arbeitsort macht Referenzwahl, Kernsuche, Wiederverwendung und BLA-Radius zu denen des Mandelbrot-Wegs; nur die Pixelabbildung ist neu und exakt.
- `OrbitZ` kommt jetzt (statt in P5-5), weil P4 alle Leser des Orbits ohnehin anfasst (Plan §11.1).
- Die weiche Zoomgrenze folgt Plan §8: Die Zahlentypen tragen bis ≈ 10^(10⁷), die Grenze ist die Rechenzeit der Referenz; deshalb ein Hinweis mit Zeitschätzung statt einer festen Sperre.

## Folgen

- Neue Klassen (K4–K9) bekommen ihre Hilfswerte über `TrackAux` und weitere Spuren (`Critical(j)`, `Phase(j)`); der GPU-Kern unterstützt bisher höchstens zwei Spuren (`DeepReference::new_set`), mehr erfordert einen Index je Spur im Uniform (Plan WP6).
- `Reference::formula` ist nicht mehr immer die Formel des Orts (K3); Vergleiche laufen über `DeepPlan::formula` bzw. den Arbeitsort.
- Die BLA-Tabellen im Julia-Modus gelten unabhängig vom Bildradius (`|δc|_max = 0`), sie werden je Referenz nur einmal gebaut.
- **Nachtrag Welle C/C1 (2026-12-05):** Die rationalen Klassen K4/K5 nutzen statt `TrackAux` einen eigenen Referenzsatz `fz_core::hpstep::GenSet` (Spuren mit Hilfswerten, Sonderpunkt je Schritt, Spurende Konstante/Fortsetzung/Zyklus), angehängt als `Reference::generic`; auf der GPU liegen beliebig viele Spuren als Datensätze in einem Puffer mit einer Spurtabelle in Bindung 7 (`fz_gpu` `generic.rs`, `deep_generic.wgsl`), Zustand mit globalem Schrittindex und Spurnummer. Die Uniform-Struktur blieb unverändert. Begründung und Herleitung: [k4k5-rational.md](../herleitung/k4k5-rational.md).
- **Nachtrag Welle C/C4 (2026-12-06):** `TrackKind::Phase(j)` wird jetzt benutzt: Lyapunov (`hp_lyap`, ein Orbit von `u = 0` je Phase, dazu Vorlauf-Spuren) und die Formel-Labor-Formeln mit Fahrplan (`hp_labor`, Spur beginnt in Phase j, Sonderpunkte je Phase). Format weiter `hpstep::GenSet`; die Folge der Raten steht als Kennung in `GenSet::params[3]` (`hp_lyap::seq_key`). Herleitung: [k9-lyapunov-labor.md](../herleitung/k9-lyapunov-labor.md).
- Beobachten: der Rechenaufwand des kritischen Orbits bei `c` im Inneren tiefer Minibrots (Länge `max_iter`); er wird über Ansichten mit gleichem `c` wiederverwendet. Und die Compiler-Empfindlichkeit der double-float-Arithmetik auf NVIDIA (neue Divisionsroutine braucht den `ONE`-Schutz, paramap.md §4).
