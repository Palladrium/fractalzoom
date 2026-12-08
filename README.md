# Fractalzoom

A deep-zoom fractal explorer for Windows. Zoom into dozens of fractal types down to extreme depths, find beautiful places, colour them and save images and zoom videos — on the GPU, with a CPU fallback.

![Deep minibrot with copper relief colouring](docs/bilder/kupfer-relief-minibrot.jpg)

| | |
|---|---|
| ![Sapphire double spiral](docs/bilder/saphir-doppelspirale.jpg) | ![Contour lines in Seahorse Valley](docs/bilder/hoehenlinien-seepferdchental.jpg) |
| ![Neon filament colouring](docs/bilder/neon-filament-seepferdchental.jpg) | ![Fibonacci-Celtic "comet" at 10^6](docs/bilder/fibonacci-celtic-komet.jpg) |

![The program with the colour panel](docs/bilder/oberflaeche-farben.jpg)

## Highlights

- **47 fractal formulas, 45 of them deep-zoomable** to a soft limit of about 10^315652 — Mandelbrot and Multibrot, Burning Ship and the abs-formula family, Tricorn, Newton/Halley/Nova, Magnet, Phoenix, Lambda, transcendental formulas (sine, cosh, exp, power tower), Lyapunov and new formulas from our own formula lab (Fibonacci-Mandelbrot, Pole-Mandelbrot, Magnet-Power, Newton-Hybrid, Twist).
- **GPU deep zoom** via perturbation with rebasing and bilinear approximation (BLA), own fixed-point bignum for the reference orbit, floatexp/double-float number types on the GPU (wgpu: Vulkan, DX12 fallback), CPU fallback on any machine.
- **Julia mode, also deep:** every suitable formula as a Julia set (J or Alt+click), with the Julia parameter in full precision.
- **Colouring:** gradient editor, 25 presets and 7 styles (copper relief, sapphire, neon filament, contour bands, contour lines, black rings, silk stripes): relief and gloss, glowing filaments, bands, iteration rules, stripe average, smoothing, exposure/contrast, Oklab gradients. Recolouring is instant, without recomputing.
- **Discovery tools:** suggestions nearby, minibrot search with target choice (Julia shape, shape doubling, minibrot), "What is here?" (minibrots and spiral centres), spiral flight, interest map, live hint, diversity gallery (MAP-Elites), autopilot, symmetry builder.
- **Places:** 221 places, 141 of them checked community locations with sources, plus your own saved places with colours and settings; KF `.kfr` import.
- **Images and videos:** PNG from 240p to 4K with 1–4× anti-aliasing in linear light and 8 or 16 bit; zoom videos in or out with colour animation, ring keyframes and calm glow, H.264 via Windows Media Foundation, PNG sequence or your own ffmpeg — rendered in the background while you keep exploring.

**User interface:** English and German (follows the Windows display language, switchable in settings); documentation and code comments are in German.

## How it was made

Fractalzoom was developed with **Claude Opus 5.5** (Anthropic's model) in Claude Code: research, design, implementation and QA were done by AI agents, several of them working in parallel, directed by the project owner, who made all product decisions. Every decision, derivation, measurement and QA report is kept in [`docs/`](docs/README.md) (in German), so the process is transparent and others can continue the work.

## Download

Get the latest version from the [GitHub Releases](https://github.com/Palladrium/fractalzoom/releases) page:

- **`Fractalzoom-2.0.0.exe`** — a single self-contained program: no installer, no Visual C++ redistributable, the licence notices are built in. Download and double-click.
- **`Fractalzoom-2.0.0-windows-x64.zip`** — the same program as a portable folder with the user guide (German), readme files and licence texts.

The program is not code-signed. If Windows SmartScreen shows "Windows protected your PC" (unknown publisher), click **More info** → **Run anyway**. Settings and saved places are stored in `%APPDATA%\Fractalzoom`; to uninstall, delete the exe (and that folder).

**System requirements:** Windows 10 or 11, 64-bit. A GPU with Vulkan or DirectX 12 is recommended (common graphics cards and integrated GPUs from about 2016 on); without one, the CPU renders (works, but much slower). 4 GB RAM, 8 GB for 4K images with anti-aliasing.

## Build from source

Requirements: Rust (stable, MSVC toolchain, see `rust-version` in [`Cargo.toml`](Cargo.toml)) on Windows.

```
cargo run --release -p fz-app                 # start Fractalzoom (binary: fractalzoom.exe)
cargo test --workspace --release              # all tests (GPU tests skip without a GPU)
cargo clippy --workspace --all-targets        # lints, expected: 0 warnings
cargo deny check licenses bans sources        # dependency licence rules (MIT/Apache/BSD-style only)
powershell -ExecutionPolicy Bypass -File tools\dist.ps1   # release exe + zip in dist\
```

`tools/dist.ps1` builds the anonymous, self-contained release binary (static CRT, path remapping, no debug info) and checks it. The command line also offers `fractalzoom --bench` and a scripting mode for automated UI tests (`--script`, see [`docs/benutzung.md`](docs/benutzung.md) §11).

## No support — provided as is

This project is published as is, **without warranty and without support**. Issues are disabled. Forks are welcome, and pull requests are welcome too — see [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Fractalzoom is dual-licensed under **MIT OR Apache-2.0**, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE). Copyright © 2026 Palladrium.

All dependencies use permissive licences (MIT, Apache-2.0, BSD, ISC, Zlib and similar, checked with `cargo deny`); their notices are listed in [THIRD-PARTY-NOTICES.html](THIRD-PARTY-NOTICES.html) and embedded in the program (About → licence notices). Video encoding uses the H.264 encoder that ships with Windows (Media Foundation); Fractalzoom itself contains no video codec.

**Patent note (no legal advice):** A US patent family on *field-line / final-angle colouring* of Mandelbrot and Julia sets exists (expiring 2027/2029, not verified by a lawyer); Fractalzoom does not implement field lines. The *stripe average* colouring it does offer is a separate, published technique (J. Härkönen, 2007). See [docs/herleitung/stripe.md](docs/herleitung/stripe.md) §5 and [docs/messungen/k4-lizenzen.md](docs/messungen/k4-lizenzen.md) §9.4. No warranty is given in this respect either.

## Clean room

Fractalzoom is an independent implementation. **No code from GPL/AGPL fractal programs** (such as Kalles Fraktaler 2+, Fraktaler 3, FractalShark, Imagina or zoomasm) was read or used; the rules are in [docs/messungen/k4-lizenzen.md](docs/messungen/k4-lizenzen.md) §9. Everything is derived from published mathematics, documented with sources in [`docs/herleitung/`](docs/herleitung/), for example:

- perturbation — K. I. Martin (2013); rebasing — Zhuoran (2021): [perturbation-rebasing.md](docs/herleitung/perturbation-rebasing.md)
- bilinear approximation (BLA) — Zhuoran (2021): [bla.md](docs/herleitung/bla.md); glitch detection — Pauldelbrot (2014) and deep zoom for all formulas: [tiefzoom-alle-formeln.md](docs/herleitung/tiefzoom-alle-formeln.md)
- deep-zoom theory, perturbation algebra, periods, minibrot size and Misiurewicz points — articles by C. Heiland-Allen (prose and formulas only): [referenzorbit-perioden-newton.md](docs/herleitung/referenzorbit-perioden-newton.md), [betragsformeln.md](docs/herleitung/betragsformeln.md), [entdecken-misiurewicz-ziele.md](docs/herleitung/entdecken-misiurewicz-ziele.md)
- double-float arithmetic — T. J. Dekker (1971): [gpu-zahlentypen.md](docs/herleitung/gpu-zahlentypen.md); own fixed-point bignum: [bignum.md](docs/herleitung/bignum.md), [elementarfunktionen.md](docs/herleitung/elementarfunktionen.md)
- Oklab colour space — B. Ottosson (2020); stripe average — J. Härkönen (2007): [stripe.md](docs/herleitung/stripe.md), [spec/faerbung.md](docs/spec/faerbung.md)

## Continuing the project

All knowledge of the project lives in [`docs/`](docs/README.md) — **in German**. Good starting points:

- [docs/README.md](docs/README.md) — index of all documents
- [docs/v2-stand.md](docs/v2-stand.md) — current state: features, quality, performance, known limits, proposals and **open decisions** (§5–§7)
- [docs/roadmap-v2.md](docs/roadmap-v2.md) — wishes, work packages and the decisions taken along the way
- [docs/architektur.md](docs/architektur.md) — crates, contracts, threads, rules; [docs/spec/](docs/spec/) — binding specifications of formulas and colouring
- [docs/entscheidungen/](docs/entscheidungen/README.md) — architecture decision records (ADRs)
- [docs/herleitung/](docs/herleitung/) — derivations of the core modules (clean-room record)
- [docs/messungen/](docs/messungen/) — measurements and QA reports, e.g. [v2-qa.md](docs/messungen/v2-qa.md) with the open findings
- [docs/benutzung.md](docs/benutzung.md) — user guide

```
Fractalzoom/
├── crates/
│   ├── fz-num/       own fixed-point bignum, floatexp
│   ├── fz-core/      locations, formulas, reference orbit, BLA, CPU renderer
│   ├── fz-color/     gradients (Oklab), colouring, presets
│   ├── fz-gpu/       GPU compute kernels (wgpu/WGSL)
│   ├── fz-engine/    compute orchestration (the only interface for the UI)
│   ├── fz-video/     zoom videos: keyframes, rings, per-frame colouring, encoders
│   └── fz-app/       user interface (egui), program "fractalzoom", places, UI scripts
├── docs/             all project knowledge (German)
├── prototypes/       measurement prototypes K1, K2/K3, K5 and the formula lab
├── examples/         learning and test examples (Python, gallery, 3D, places)
└── tools/            dist script, licence notice generator, window capture
```

---

## Deutsch

Fractalzoom ist ein Deep-Zoom-Fraktal-Explorer für Windows: 47 Fraktalarten, davon 45 tief zoombar (auch im Julia-Modus), Färbung mit Relief, Leuchtfäden und Iterationsregeln, Entdecken-Werkzeuge, 221 Orte, Bilder bis 4K und Zoomvideos im Hintergrund. Die Oberfläche gibt es auf Deutsch und Englisch (richtet sich nach der Windows-Anzeigesprache, umschaltbar in den Einstellungen); **Dokumentation und Code-Kommentare sind deutsch**. Entwickelt wurde das Programm mit Claude Opus 5.5 (Anthropic) in Claude Code – Recherche, Entwurf, Umsetzung und QA durch KI-Agenten, gelenkt vom Projektinhaber; alle Entscheidungen, Herleitungen, Messungen und QA-Berichte stehen in [`docs/`](docs/README.md).

Download: einzelne exe oder ZIP unter [Releases](https://github.com/Palladrium/fractalzoom/releases). Das Programm ist nicht signiert; bei der SmartScreen-Warnung „Weitere Informationen“ → „Trotzdem ausführen“. Lizenz: MIT OR Apache-2.0. Bereitgestellt wie besehen, **ohne Gewähr und ohne Support**; Forks und Pull Requests sind willkommen. Einstieg zum Weiterentwickeln: [docs/README.md](docs/README.md), Stand und offene Entscheidungen: [docs/v2-stand.md](docs/v2-stand.md), Bedienung: [docs/benutzung.md](docs/benutzung.md).
