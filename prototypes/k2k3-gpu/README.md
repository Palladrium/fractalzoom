# k2k3-gpu: GPU-Zahlentypen (K2) und TDR-sichere, fortsetzbare Dispatches (K3)

Prototyp für die GPU-Seite des Deep-Zoom-Programms: Perturbation mit Rebasing (wie
`prototypes/k5-bla`) als WGSL-Compute-Shader auf wgpu 30. Gemessen wird

- **K2:** welche Zahlendarstellung auf der GPU bis zu welcher Tiefe reicht und wie schnell sie ist
  (f32, f32 mit Skalierung pro Pixel, floatexp, double-float + Exponent, f64), jeweils gegen
  die CPU-Wahrheit aus k5;
- **K3:** fortsetzbare Dispatches mit Budget pro Pixel, Zielzeit-Regler, Kompaktierung der
  aktiven Pixel, Fertig-Erkennung und Zwischenstände für die progressive Anzeige;
- **Stretch:** BLA-Sprünge auf der GPU (Typ `fexp+bla`).

Ergebnisse und Empfehlung: `docs/messungen/k2k3-gpu.md`.

## Bauen und starten

Rust (MSVC) und ein Vulkan- oder DX12-fähiger Treiber. `.cargo/config.toml` begrenzt den Build
auf 8 Jobs, die CPU-Wahrheit läuft mit höchstens 8 Threads (`--threads` kann nur verkleinern).

```
cargo build --release
target/release/k2k3-gpu adapters
target/release/k2k3-gpu selftest --backend vulkan
target/release/k2k3-gpu k2 --scene m4e40 --type f32r,dfexp --png --chaos
target/release/k2k3-gpu k3 --scene m4e40 --type f32r --targets 8,16,33,100
target/release/k2k3-gpu bench --backends vulkan,dx12        # -> output/bench_<gerät>.md
target/release/k2k3-gpu bla --backends vulkan,dx12 --eps -24,-20,-32   # -> output/bla_<gerät>.md (mit Wahrheit und Chaos-Test)
target/release/k2k3-gpu bla --timing --eps -24,-20 --reps 5           # -> output/bla_zeit_<gerät>.md (nur Zeit, warm)
target/release/k2k3-gpu noise --scene m4e40                          # Eigenrauschen der Wahrheit bei +1e-4 / +1e-2 px (nur CPU)
target/release/k2k3-gpu compat --gpu amd                    # -> output/compat_amd.md
```

Wichtige Schalter: `--gpu nvidia|amd` (Vorgabe nvidia), `--backend vulkan|dx12`,
`--type f32,f32r,fexp,dfexp,f64,fexp+bla`, `--w/--h`, `--stride k` (nur jedes k-te Pixel),
`--truth plain|bla`, `--target ms`, `--zoom`, `--maxiter`, `--png`, `--chaos`, `--verbose`.

Szenen (`coords/`, aus k5): `s1e12`, `m1e30`, `m4e40`, `m1e97`, `m2e333`, `m4e755`, `m1e1135`.

Ausgaben in `output/` (jeder Lauf überschreibt seine Markdown-Datei; `bench --suffix X` hängt einen Namen an): Markdown-Tabellen, PNGs (`<szene>_cpu.png`, `<szene>_<typ>_<backend>.png`,
Differenzbilder `…_diff.png`, Zwischenstände `progress_<backend>_NN.png`) und der Cache der
CPU-Wahrheit (`output/cache/`, darf gelöscht werden).

## Aufbau

| Datei | Inhalt |
|---|---|
| `src/shaders/prelude.wgsl` | Bindings, Parameter, Kompaktierung (`keep`), `finalize` (setzt die indirekten Dispatch-Argumente) |
| `src/shaders/fe.wgsl` | floatexp (f32-Mantisse, gemeinsamer i32-Exponent), verzweigungsfrei normalisiert |
| `src/shaders/{f32,f32r,fexp,dfexp,f64,fexp_bla}.wgsl` | ein `iterate`-Kernel pro Zahlentyp |
| `src/shaders/selftest.wgsl` | prüft fma und two_sum auf dem Gerät (Compiler-Vereinfachungen) |
| `src/gpu.rs` | Adapterwahl (NVIDIA/AMD, Vulkan/DX12), Gerät, Geräteverlust-Callback, Kernel-Bau |
| `src/run.rs` | fortsetzbarer Lauf: Submit-Schleife, Budget-Regler, Zeitstempel, Abbruchregeln |
| `src/kernels.rs` | Zahlentypen, Orbit-Packung, Uniform-Parameter |
| `src/k2.rs`, `src/k3.rs`, `src/bench.rs`, `src/gpubla.rs` | Messbefehle |
| `src/cpu.rs`, `src/num.rs`, `src/hp.rs`, `src/bla.rs`, `src/scenes.rs` | CPU-Pfad aus k5 (Wahrheit) |
| `src/truth.rs`, `src/compare.rs`, `src/image.rs` | Wahrheit mit Cache, Chaos-Test, Vergleich, PNG |

Ein Submit besteht aus einem Compute-Pass mit `iterate` (indirekt, nur aktive Pixel) und
`finalize` (1 Thread), danach werden Zähler und Zeitstempel in einen Staging-Puffer kopiert.
Der Regler passt das Budget (Perturbationsschritte pro Pixel und Dispatch) an die gemessene
GPU-Zeit an.

## Sicherheitsregeln (gelten für jede Messung)

- **TDR:** Registry-Schlüssel (TdrDelay usw.) und Treibereinstellungen werden nie angefasst.
  Ein TDR wird nie absichtlich ausgelöst.
- **Jede Shader-Schleife ist durch das Budget-Uniform begrenzt**, die Suche über die
  BLA-Ebenen zusätzlich durch höchstens 30 Ebenen. Es gibt keine unbegrenzten Schleifen.
- **Harte Grenze 500 ms pro Submit.** Der Regler zielt auf 8–100 ms, halbiert das Budget über
  150 ms und bricht den Lauf über 500 ms ab (`aborted`). Das Startbudget ist ≤ 200 Schritte und
  ≤ 819.200 Pixel-Schritte pro Dispatch.
- **Neue Shader, Typen und Geräte starten mit einer Probe 64×64** aus der Bildmitte
  (Startbudget ≤ 200, höchstens 40 Submits), erst danach läuft das ganze Bild.
- **Geräteverlust:** Callback und Fehler-Handler setzen ein Flag. Danach wird auf diesem Gerät
  nichts mehr gestartet. Der Lauf bricht ab, die Ausgabe vermerkt `GERÄTEVERLUST`. Es gibt
  keine Wiederholungsschleife.
- **Messungen nur auf der NVIDIA RTX 3060** (Vulkan und DX12). Die AMD-iGPU wird nur auf
  Kompatibilität geprüft (`compat --gpu amd`: kleine Bilder, jeder Typ auf beiden Backends,
  Vergleich mit der CPU), ohne Messreihen. Keine Multi-GPU-Aufteilung.
- **CPU:** höchstens 8 Threads (Build-Jobs und CPU-Wahrheit). Keine einzelne CPU-Wahrheit über
  rund 2 Minuten. In der Tiefe wird mit BLA (ε = 2^-53) oder auf jedem k-ten Pixel gerechnet.
- GPU-Messungen laufen seriell, ohne andere schwere Arbeit nebenher und ohne
  Hintergrundprozesse, die den Lauf überdauern.

## Lizenzen und Clean Room

Abhängigkeiten: wgpu, pollster, bytemuck, dashu, rayon, png. Alle MIT, Apache-2.0 oder
zlib-artig. Kein GPL/LGPL/AGPL/MPL. PNGs schreibt die `png`-Crate direkt (kein `image`-Crate).
Der Code ist eine eigene Herleitung aus unseren k5-Quellen, unseren Forschungsnotizen und
öffentlichen Formeln und API-Dokumentationen (wgpu, WGSL). Quelltext anderer Fraktal-Renderer
wurde nicht gelesen.
