# Contributing

Fractalzoom is provided **as is, without support**. Issues are disabled and there is no promise that pull requests will be reviewed or merged. That said, **forks and pull requests are welcome** — the documentation in [`docs/`](docs/README.md) (German) is written so that others can continue the project.

## Before you open a pull request

Please keep changes focused and run the checks locally (Windows, Rust stable with the MSVC toolchain):

```
cargo test --workspace --release              # all tests; GPU tests skip without a usable GPU
cargo clippy --workspace --all-targets        # must report 0 warnings
cargo deny check licenses bans sources        # dependency licence rules (see deny.toml)
```

Formatting is not enforced by `rustfmt` (the code uses lines of up to about 120 characters); please follow the style of the surrounding code.

- **Dependencies:** only permissive licences that require attribution at most (MIT, Apache-2.0, BSD, ISC, Zlib …). No GPL/LGPL/AGPL/MPL dependencies, no bundled video encoder. If dependencies change, regenerate the notices with `bash tools/licenses/generate-notices.sh` (requires `cargo-about` 0.9.3); the file is also embedded in the program.
- **Documentation:** larger technical decisions get an ADR in [`docs/entscheidungen/`](docs/entscheidungen/README.md); derivations of core algorithms go to [`docs/herleitung/`](docs/herleitung/) with sources. Docs and code comments are in German; English contributions are fine.
- **UI texts:** the interface is bilingual. Every user-visible string goes through `fz_i18n::tr("…")` / `trf!("… {} …", x)` with the German text as key, and gets an English entry in `crates/fz-i18n/src/en/`; terms and style are in [`docs/glossar-ui.md`](docs/glossar-ui.md). `cargo test -p fz-i18n` reports missing or orphaned entries.
- **UI tests:** the program can run scripted UI sessions in the background (`fractalzoom --script <file.json> --out <folder>`, see [`docs/benutzung.md`](docs/benutzung.md) §11 and `crates/fz-app/scripts/`).

## Clean-room rule (important)

Fractalzoom must stay free of GPL/AGPL code. **Do not read, copy, translate or paraphrase source code, shaders or kernels of GPL/AGPL fractal programs** (for example Kalles Fraktaler 2+, Fraktaler 3, FractalShark, Imagina, zoomasm, Mandelbulber, Fractal Zoomer) — not even via GitHub views, diffs or code snippets in issues. Allowed are papers, forum and blog posts (prose and formulas), manuals, screenshots, black-box comparisons of images and numbers, and permissively licensed code with attribution. Derive the mathematics yourself and document the sources. Details: [`docs/messungen/k4-lizenzen.md`](docs/messungen/k4-lizenzen.md) §9.

By submitting a pull request you agree that your contribution is licensed under the project's dual licence, MIT OR Apache-2.0.
