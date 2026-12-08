# Formel-Labor (P9)

Prototyp zum **Erfinden, Rendern und Bewerten neuer Fraktalformeln**. Eigenständiges Cargo-Projekt (kein Workspace-Mitglied, eigenes `target/`), hängt **nicht** von den Workspace-Crates ab. Die Färbung ist ein Schnappschuss von `fz-color` (Oklab-Verläufe, Vorlagen, Histogramm-Transfer, Newton- und Lyapunov-Färbung, Supersampling in linearem Licht), damit die Bilder wie im Programm aussehen.

Ergebnisse und Bewertung: [`docs/formel-labor/bericht.md`](../../docs/formel-labor/bericht.md).

## Aufbau

| Datei | Inhalt |
|---|---|
| `src/cx.rs` | komplexe Zahlen (f64), Gammafunktion (Lanczos) |
| `src/num.rs` | Zahlentypen der Formel-VM: `Cx` (nur Wert), `Jx` (Wert + reelle 2×2-Jacobimatrix → Distanzschätzung auch für nicht-konforme Formeln), `Jet` (Taylor-Jet bis Ordnung 3 → f, f′, f″, f‴ für Nullstellenverfahren) |
| `src/expr.rs` | Formelbaum (Bausteine, Anzeige, Mutation) und Postfix-VM (`eval`) |
| `src/cand.rs` | Kandidat = Formel + Rolle von z₀/c + Abbruch; Pixelkerne für Fluchtzeit (mit Gedächtnis, zweitem Register, wanderndem c, Hybrid-Fahrplan, Konvergenz-Ausgang), Nullstellenverfahren (Newton, Halley, Schröder, Tschebyschow, Householder 3, Steffensen, Sekante; Nova-Modus), Lyapunov |
| `src/render.rs` | Ausschnitt (Zoom Z ⇔ Bildhöhe 4/Z), paralleles Rendern (rayon, **8 Threads**), Wurzelzuordnung |
| `src/color.rs` | Färbung (Schnappschuss `fz-color`) |
| `src/metrics.rs` | Metriken: Randdichte, Box-Dimension, Entropie, Sprenkel, Kompressibilität, Symmetrie, Farbreichtum, Streifigkeit, Auflösungsstabilität |
| `src/eval.rs` | automatischer Bildausschnitt, Detailstellen (Zoomkette ×10 bis 10⁶), Punktzahl, Vorschaustreifen, Ergebnistabelle |
| `src/families.rs` | Kandidaten-Generator (alle Familien, deterministisch) und Mutanten (`ID~mK`) |
| `src/img.rs` | PNG, 5×7-Pixelschrift, Kontaktbögen |

## Benutzung

```sh
cargo build --release
# alle Kandidaten auflisten (oder nur eine Familie)
target/release/formel-labor list FIB
# bewerten (Ergebnisse: DIR/results.tsv, Vorschaustreifen DIR/thumbs/ID.png)
target/release/formel-labor screen DIR                 # alle
target/release/formel-labor screen DIR FIB,TWIST       # Familien
# Evolution: 30 beste Fluchtzeit-Kandidaten, je 6 Mutanten
target/release/formel-labor evolve DIR 30 6
# Kontaktbögen der 40 besten (8 Streifen je Bogen)
target/release/formel-labor sheet DIR top --top 40 --per 8
# Galeriebild: Übersicht + Zoomstufen 10, 10³, 10⁶ aus results.tsv, 854×480, 2×2-Supersampling
target/release/formel-labor final DIR FIB2-002 --preset Feuer --edge 1.5 --levels 0,3
# Julia-Variante (c = Mitte der Zoomstufe 2 der Parameterebene oder --jc re,im)
target/release/formel-labor final DIR TWIST-007 --julia --jlevel 2
# Zoomkette ab einer Ansicht (je Schritt ×10, streifenmeidende Stellensuche) → Ansichten für --view
target/release/formel-labor chain DIR FIB2-002 "-2.0017166,0.0279228,2.7125e-3" 3
# Kontaktbogen aus fertigen Bildern
target/release/formel-labor contact DIR/final sheet.png "DATEI1:Beschriftung;DATEI2:..." --cols 4
```

Laufzeit (Ryzen 7 5700G, 8 Threads): Bewertung eines Kandidaten 0,2–2 s (Übersicht 240×136, Stabilitätsbild, sechs Zoomstufen), alle rund 800 Kandidaten der ersten Runde in etwa 6–10 Minuten.

## Regeln

- Clean Room: kein Code fremder Fraktalprogramme; Formeln sind eigene Ideen oder veröffentlichte Mathematik (Quellen im Bericht).
- Abhängigkeiten: `rayon`, `png` (MIT/Apache-2.0).
- Höchstens 8 Threads (gemeinsam genutzter Rechner).
