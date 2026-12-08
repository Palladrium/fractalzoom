# Prototypen (Messungen vor der Roadmap)

Wegwerf-Prototypen, die offene Fragen aus dem [Recherchebericht](<../docs/reports/Fraktal Deep Zoom Grundlagen.md>) (K1–K17) **messen** statt schätzen. Jeder Prototyp ist ein eigenes Cargo-Projekt mit eigenem `target/`. Die Ergebnisse stehen in [docs/messungen/](../docs/messungen/).

| Ordner | Frage | Entscheidet |
|---|---|---|
| `k1-bignum/` | Eigener Festkomma-Bignum gegen dashu und GMP (über gmpy2): Quadrat/Multiplikation 1k–100k Bit, Referenzorbit-Zeiten | E3 |
| `k2k3-gpu/` | GPU-Zahlentypen (f32, f32+exp, 2×f32+exp, f64) auf RTX 3060 und Radeon-iGPU: Durchsatz und Fehler. Dazu TDR-sichere, fortsetzbare Dispatches mit Iterationsbudget | E1, E2 |
| `k5-bla/` | CPU-Referenzpfad: Perturbation + Rebasing + BLA in Rust, validiert gegen Hochpräzision; Tabellengröße, Aufbauzeit, Speedup | E5 |
| `formel-labor/` | P9: neue Fraktalformeln erzeugen, im Look des Programms rendern, mit Metriken und Zoomkette bewerten (Bericht: [docs/formel-labor/bericht.md](../docs/formel-labor/bericht.md)) | P9 |

## Regeln
- **Clean Room:** Kein Code aus Fraktaler 3, FractalShark, Imagina oder anderen GPL/AGPL-Projekten lesen oder übernehmen. Grundlage sind nur veröffentlichte Mathematik und unsere Recherche-Notizen.
- **Abhängigkeiten:** nur MIT/Apache/BSD/zlib. Ausnahme: reine Vergleichsmessungen über nicht ausgelieferte Werkzeuge, etwa gmpy2 als GMP-Messlatte.
- **Messungen:** Jeder Prototyp hat einen `bench`-Befehl. Die finalen Zeitmessungen laufen **nacheinander auf einem ruhigen System**, nicht parallel zu anderen Builds.
- **GPU-Sicherheit:** Kein Dispatch darf absichtlich in die 2-Sekunden-Grenze von Windows (TDR) laufen.
- **Vorfall 2026-12-03:** Der AMD-iGPU-Treiber ist abgestürzt („AMD Crash Defender“), während vier Agenten parallel liefen. Viel CPU-Last durch Rust-Builds und Python lag auf demselben APU-Chip. Der GPU-Prototyp hatte zu diesem Zeitpunkt noch keinen GPU-Code ausgeführt (kein `target/`). Die Ursache ist unklar. **Seitdem gilt:**
  - GPU-Experimente nur einzeln und nicht parallel zu schweren CPU-Jobs.
  - Zuerst auf der RTX 3060.
  - Die iGPU nur mit sehr kleinen Dispatches und nach Rücksprache.
- **Freigabe 2026-12-03 (Nutzer):**
  - Die RTX 3060 darf voll ausgelastet werden. Alle Messungen laufen dort.
  - Die AMD-iGPU wird nur auf Kompatibilität geprüft: Läuft jeder Shader, und stimmen die Ergebnisse? Es gibt keine Messreihen und keine Aufteilung auf zwei GPUs.
  - CPU-Jobs nutzen höchstens 8 Threads.
  - Weiterhin gilt: keine absichtlichen TDRs, keine Änderung der TDR-Registry. Kein Submit dauert länger als 500 ms. Bei Geräteverlust wird nicht erneut versucht, sondern protokolliert und gemeldet.
