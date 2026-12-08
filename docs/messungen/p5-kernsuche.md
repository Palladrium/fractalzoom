# P5-1: Kernsuche per Perturbation

- **Stand:** 2026-12-06
- **Auftrag:** Entwurf [v2-funktionen.md](../entwurf/v2-funktionen.md) §11, Arbeitspaket P5-1 (§13.2). Anlass: „Das nächste Minibrot (Periode 8.375.548) wäre zu aufwendig (geschätzt 35 s)“; P1 hob die Zeitgrenze auf, die Suche blieb langsam (≈ 15 s bei 10¹¹³⁰, Periode 1,3 Mio.).
- **Code:** [`fz-core/src/nucleus_pert.rs`](../../crates/fz-core/src/nucleus_pert.rs) (neu), [`nucleus.rs`](../../crates/fz-core/src/nucleus.rs) (additiv: `refine_from`, `expected_refine_evals`, `bits_for_size`), Ablauf in [`fz-engine/src/navigate.rs`](../../crates/fz-engine/src/navigate.rs). Herleitung: [referenzorbit-perioden-newton.md](../herleitung/referenzorbit-perioden-newton.md) §6.
- **Tests:** [`fz-core/tests/nucleus_pert.rs`](../../crates/fz-core/tests/nucleus_pert.rs) (schnell: p5060 wie V1, Multibrot 3, Ableitungen gegen die Reihe, Perturbation gegen den Hochpräzisionsorbit in 2^732, exakte Sekante über wechselnde Präzision bei p20353; Messung `compare_old_and_new`, `#[ignore]`), `fz-engine` `navigate::tests` (Suche = V1-Kern, Fortschritt steigt, Übergabe; bekannter Kern; Messung `measure_search`, `#[ignore]`).
- **Rechner:** AMD Ryzen 7 5700G (8 Kerne/16 Threads), RTX 3060, Windows 10, Release.
- **Bedingungen:** Während aller Messungen liefen Tests und Builds anderer Agenten (CPU-Last 85–100 %, ein fremder Testprozess mit über 6.000 s CPU-Zeit). Die Zeiten schwanken deshalb um bis zu 2×; verglichen wird möglichst im selben Lauf (alt und neu direkt nacheinander). Ansicht 1280 × 720, Mitte um (0,3; 0,2) halbe Diagonalen neben dem Ort verschoben (der Kern liegt also nicht in der Mitte), Ball-Radius 0,5 halbe Diagonalen wie „Zum nächsten Minibrot“.

## Ergebnis in Kürze

1. **Gleicher Kern wie V1** an sechs Orten (Periode 998 bis 5,3 Mio.): Abstand höchstens Größe·2⁻⁶² (gefordert für die Bildmitte am Ziel: Größe·2⁻²⁰), Größe und Atom-Domäne bis auf 2·10⁻¹³ gleich.
2. **Zeiten:** 1,3 Mio. bei 10¹¹³⁰: **4,5 s statt 15,7 s**; 5,3 Mio. bei 10⁴⁰⁷: **11,8 s statt 74 s** (im ersten Lauf unter höherer Last 114 s); 7,8 Mio. bei 10³⁹⁴: **≈ 20 s statt ≈ 100 s** (alt hochgerechnet). Im Engine-Ablauf (Abschnitt 4): 4,6 s, 10,7–13,0 s, 15,4–15,9 s. Kleine Perioden (998, 20.353): Millisekunden wie bisher.
3. **Perturbationsphase:** Millisekunden (BLA mit ε = 2⁻⁵⁰ springt über eine ganze Periode von 5–8 Mio. in 7–11 Sprüngen); Ziel ≤ 1 s erfüllt.
4. **Hochpräzision:** 1 Auswertung, wenn das Minibrot nicht viel tiefer liegt als die Ansicht; sonst 2 (Newton, dann **exakte Sekante**) statt 5–18 Newton-Schritten. Die Zahl der Schritte hängt nicht mehr von der Tiefe des Minibrots ab.
5. **Restzeit:** ab 2 % der ersten Hochpräzisionsauswertung aus gemessenen Raten; solange mehr als 2 s übrig sind −30 … +10 % (Ziel ±50 %), am Ende weniger als 1 s daneben. Während des Startorbits (Periode noch offen) keine Restzeit (Anteil < 3 %).
6. **Abbruch** wirkt nach 9–31 ms (Prüfung alle 1.024 Iterationen im Orbit, alle 65.536 Schritte in der Perturbation).
7. **Nicht erreicht:** ≤ 8 s für p ≥ 5 Mio. gilt nur bei mäßiger Tiefe; bei 10⁴⁰⁰ kostet jede Hochpräzisionsauswertung von 5–8 Mio. Iterationen mit 1.900 Bit 4–7 s, die Suche braucht Startorbit + 2 Auswertungen ≈ 11–16 s. Der Fall des Nutzers (8,4 Mio. bei 10¹²³, ≈ 9–14 Limbs, ≈ 0,25–0,35 µs je Iteration) liegt nach diesem Modell bei 5–8 s (Startorbit ≈ 2 s, 1–2 Auswertungen à ≈ 3 s); der Ort selbst ist nicht nachgemessen.

## 1. Verfahren (kurz)

Herleitung in [referenzorbit-perioden-newton.md §6](../herleitung/referenzorbit-perioden-newton.md).

1. **Startorbit** in Hochpräzision am Startpunkt mit Ball-Stopp (wie früher `find_period`, jetzt gespeichert) → Periode `p` und Perturbationsbezug.
2. **Newton per Perturbation** (`PertRef::newton`): `δc ← δc − z_p/D_p` mit `D = dz/dc` (skaliert), BLA (`D ← A·D + B`), Rebasing; Zustände floatexp, f64 und „winzig-linear“ (`|δz| ≤ 2⁻⁴⁸⁰`: `δz ← f'(Z_m)·δz + δc` in skalierter f64-Arithmetik). Ende an der Rauschgrenze `≈ √p·2⁻⁵³·|δc|`. Größe aus `D_p` und `L = Π f'` (`size = 1/(D_p·λ^{1/(d−1)})`).
3. **Hochpräzision** (`nucleus::refine_from`) mit `log2(1/Größe) + 93` Bit: Orbit `Z_0 … Z_p` gespeichert, Ableitungen `dZ_p/dc`, `d²Z_p/dc²`, `λ`, `β`, Atom-Domäne parallel aus dem Orbit; Schritt Newton bzw. exakte Sekante (Ganzzahlen, `Z_p` in voller Präzision); Ende, wenn der Punkt oder sein Schritt sicher auf Größe·2⁻²⁰ am Kern liegt.
4. **Ring** (Minibrot der Mitte schon da): Ball-Periode an 16 Punkten und Newton je Kandidat parallel per Perturbation an derselben Referenz; Hochpräzision nur für den gewählten.

## 2. Gleicher Kern wie V1

V1 = `nucleus::newton_nucleus` mit `refine_for_zoom` (Newton in voller Präzision bis zum Rundungsrauschen) und `nucleus_details`. Test `compare_old_and_new` (Lauf mit Zwischenspeicher `FZ_OLD_CACHE`).

| Ort | Periode | Zoom | Größe | Abstand neu–alt | Größe neu/alt − 1 | Atom neu/alt − 1 |
|---|---:|---:|---:|---:|---:|---:|
| Seepferdchental 10¹² | 998 | 2^39,9 | 2^-50,5 | Größe·2⁻⁸⁶ | 0 | 0 |
| K5 m1e97 bei 10⁹² | 20.353 | 2^305,6 | 2^-323,6 | Größe·2⁻⁷³ | 0 | −2·10⁻¹⁴ |
| K5 m2e333 bei 10³²⁸ | 162.952 | 2^1089,6 | 2^-1108,8 | Größe·2⁻⁶⁸ | 0 | 8·10⁻¹⁴ |
| K5 m1e1135 bei 10¹¹³⁰ | 1.303.804 | 2^3753,8 | 2^-3772,1 | Größe·2⁻⁶³ | 0 | 0 |
| „Staubinsel“ 10⁴⁰⁷ | 5.293.337 | 2^1353,0 | 2^-1816,3 | Größe·2⁻⁸⁴ | 1,6·10⁻¹³ | −1,6·10⁻¹³ |
| „Orions Gürtel“ 10³⁹⁴ | 7.789.078 | 2^1308,9 | 2^-1711,9 | (alt nicht gerechnet) | – | – |

- Der Entwurf verlangte „Abstand < 2^-(Bits−16)“, also die volle Präzision des Punkts (Größe·2⁻⁷⁷). Das erfüllen p998, p5,3 Mio. und knapp p20353; p162952 und p1,3 Mio. liegen bei Größe·2⁻⁶⁸ bzw. 2⁻⁶³. Grund: Die neue Suche hört auf, sobald der Kern sicher auf Größe·2⁻²⁰ stimmt (Bildmitte am Ziel auf 2⁻¹⁰ Pixel bei 4.320 Zeilen), und rechnet nicht bis zum Rundungsrauschen weiter. Die Ziel-Orte sind damit um 40–60 Bit genauer als nötig.
- Ist die letzte Auswertung höchstens Größe·2⁻⁵⁰ vom Kern entfernt, wird ihr Orbit zum Kern-Orbit (`period = Some(p)`) für die Ansicht am Ziel (siehe 6).
- Die Perturbation selbst (Test `pert_eval_matches_hp_orbit_deep`, p = 10.319 bei 2^732, alle drei Zustände, mit und ohne BLA): `z_p` relativ 2⁻⁴⁴, `dz_p/dc` 2⁻⁴⁵ … 2⁻⁵¹, `λ` 2⁻⁴⁵ bzw. exakt gegen den Hochpräzisionsorbit am selben Punkt.

## 3. Zeiten alt und neu (fz-core, je Ort direkt nacheinander)

Alt = Ball-Periode (`find_period`) + `newton_nucleus` (Verfeinerung für den Zoom) + `nucleus_details`, wie `navigate.rs` vor P5-1. Neu = Startorbit + BLA + Perturbation + Hochpräzision. Normale Priorität (Test-Thread).

| Periode | Zoom | alt | Newton-Schritte alt | neu | Startorbit | BLA | Perturbation | Hochpräzision |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 998 | 2^39,9 | < 0,01 s | 6 | < 0,01 s | – | – | 8 Schritte, < 1 ms | 1 Auswertung |
| 20.353 | 2^305,6 | 0,06 s | 5 | 0,02 s | 0,01 s | – | 2 Schritte, < 1 ms | 1 × 0,01 s |
| 162.952 | 2^1089,6 | 0,96 s | 4 | 0,30 s | 0,13 s | 0,04 s | 2 Schritte, < 1 ms | 1 × 0,12 s |
| 1.303.804 | 2^3753,8 | 15,7 s | 5 | **4,5 s** | 2,41 s | 0,05 s | 2 Schritte, < 1 ms | 1 × 2,03 s |
| 5.293.337 | 2^1353,0 | 74,0 s (Lauf 1: 113,7 s) | 18 | **11,8 s** | 3,23 s | 0,19 s | 2 Schritte, < 1 ms | 2 × 4,1 s |
| 7.789.078 | 2^1308,9 | ≈ 100 s (hochgerechnet) | ≈ 18 | **20,5 s** | 6,44 s | 0,35 s | 2 Schritte, < 1 ms | 2 × 6,8 s |

- „Alt“ bei 7,8 Mio. ist hochgerechnet (Auftrag: höchstens ein langer Vergleichslauf): Schrittzahl wie bei 5,3 Mio. (gleiche Lage: Minibrot 2^405 bzw. 2^465 unter der Ansicht), Zeit je Schritt aus den neuen Auswertungen bei 7,8 Mio. (≈ 1,3 × die bei 5,3 Mio.) → 18 × 1,3 × 3,9 s + Startorbit ≈ 100 s.
- Die 7,8-Mio.-Zeile stammt aus einem Lauf unter höherer Last (Startorbit 6,4 s statt der zu erwartenden ≈ 4,5 s).
- Bei 10¹¹³⁰ maß P1 in der Oberfläche ≈ 15 s (alter Weg); in der Oberfläche jetzt ≈ 6 s (Abschnitt 7).

### 3.1 Hochpräzisionsphase: warum 2 statt 18 Schritte

Am Ort „Staubinsel“ (Minibrot 2^465 unter der Ansicht, nach der Perturbation noch 2^-1390 vom Kern, nötig ≤ 2^-1836):

| Schritt in Hochpräzision | Auswertungen | Konvergenz je Auswertung |
|---|---:|---|
| V1: Newton, `dZ_p/dc` in floatexp | 18 (ab der Mitte) | linear, Faktor `η_D` = 2⁻³⁸ (Rundung von `Z_n` auf 53 Bit über 5,3 Mio. Schritte) |
| Newton ab dem Ergebnis der Perturbation | 12 | wie oben, 2⁻³⁸ |
| Sekante durch die floatexp-Werte `Z_p` | 10 | 2⁻⁵³ (Rundung der Werte begrenzt die Steigung) |
| **exakte Sekante** (Ganzzahl, `Z_p` in voller Präzision) | **3** | erste Sekante: `|Z_p|` sinkt um 2⁻⁴⁷¹ bis zur Präzisionsgrenze |
| exakte Sekante + Ende nach Vorhersage | **2** | Abschlussauswertung entfällt, wenn der Schritt sicher genügt |

Krümmungsmaßstab `|2·dZ_p/dc / d²Z_p/dc²|` (gemessen aus dem Orbit): 2⁻²⁷ (Zoom 2^40), 2⁻¹⁶⁴ (2^306), 2⁻⁵⁵⁸ (2^1090), 2⁻⁹⁰⁴ … 2⁻⁹¹⁹ (2^1309 … 2^1353), 2⁻¹⁸⁸⁹ (2^3754): etwa die halbe Tiefe der Ansicht, weit größer als Bild und Atom-Domäne. Deshalb erreicht die erste Sekante die Präzisionsgrenze.

### 3.2 Perturbationsphase

| Variante | 5,3 Mio. bei 10⁴⁰⁷ |
|---|---|
| BLA mit ε = 2⁻⁴⁰ (wie die Bilder), danach 2 Schritte ohne BLA | 6 Newton-Schritte, 21,2 Mio. Einzelschritte, 14 Sprünge, 0,9–1,9 s |
| **BLA mit ε = 2⁻⁵⁰**, ohne Schritte ohne BLA | 2 Newton-Schritte, 18 Einzelschritte, 14 Sprünge, < 1 ms |

- Mit ε = 2⁻⁵⁰ liegt der Fehler der Sprünge unter der Rauschgrenze `√p·2⁻⁵³`; Newton braucht keinen Abschluss ohne BLA. Die Tabelle (Ebene ≥ 4) kostet 0,05–0,35 s für 1,3–7,8 Mio. Werte (parallel, unter Last). Unter 2¹⁶ Werten entfällt sie (ein Newton-Schritt ohne Sprünge kostet dort Zehntelmillisekunden).
- Ball-Periode eines Ring-Punkts (ohne BLA, jede Iteration geprüft): 3,9 Mio. Schritte 0,08 s, 9,3 Mio. 0,18–0,26 s, 13,7 Mio. 0,37 s (≈ 20–28 ns je Schritt; der Zustand „winzig-linear“ ersetzt am Orbitanfang tiefer Orte die floatexp-Schritte, vorher ≈ 50 ns).

## 4. Ablauf in der Engine, Restzeit

Test `navigate::tests::measure_search` (Engine-Ablauf ohne Oberfläche, Thread mit normaler Priorität wie im Programm, Mitte verschoben, 1280 × 720). Restzeit wie die Oberfläche: `t·(1 − x)/x` aus dem gemeldeten Fortschritt `x`, verglichen mit der wirklichen Restzeit.

| Ort | Periode | gesamt | Startorbit | Hochpräzision | Restzeit gegen wirklich |
|---|---:|---:|---:|---:|---|
| K5 bei 10⁹² | 20.353 | 0,02 s | 0,01 s | 1 Auswertung | – (zu kurz) |
| K5 bei 10¹¹³⁰ | 1.303.804 | **4,6 s** | 2,4 s | 1 × 2,2 s | ab 2,4 s: −11 % … −3 % (1,95 statt 2,17 s; 0,63 statt 0,66 s) |
| „Staubinsel“ | 5.293.337 | **13,0 s** (Lauf davor 10,7 s) | 3,5 s | 2 × 4,1/5,4 s | −12 % beim Phasenwechsel, −20 … −30 % solange > 2 s übrig, am Ende < 1 s daneben |
| „Orions Gürtel“ | 7.789.078 | **15,9 s** (Lauf davor 15,4 s) | 5,0 s | 2 × 5,4/5,5 s | +9 % beim Phasenwechsel, danach −5 … −9 %, am Ende < 0,3 s daneben |
| K5 bei 10¹¹³⁵ (Ansicht am Minibrot, Ring) | 1.303.804 | **2,9 s** | 2,7 s | 0 (Startorbit = Auswertung) | – |

- **Ring** (Ansicht am Minibrot selbst, 10¹¹³⁵): 16 Ball-Tests per Perturbation parallel in 0,24 s, kein tieferer Kandidat; Rückfall auf das Minibrot der Mitte ohne weiteren Orbit (der Startorbit liegt auf Größe·2⁻²⁰ am Kern und ist die Auswertung). V1 rechnete hier je Ring-Punkt einen Hochpräzisionsorbit bis 20 Mio. Iterationen.
- **Abbruch** während des Startorbits (nach 2 s) und während der ersten Hochpräzisionsauswertung (nach 8 s): Ende 9 bzw. 31 ms nach dem Abbruch.
- **Restzeit vor der ersten Messung:** Solange der Startorbit läuft (Länge = Periode offen), bleibt der Anteil unter 3 %; die Oberfläche zeigt dann keine Restzeit. Die erste Restzeit kommt nach 2 % der ersten Hochpräzisionsauswertung (aus deren eigener Rate). In einer früheren Fassung zählte sie gleich ab dem Phasenwechsel mit der Rate des Startorbits; unter Fremdlast lag diese einmal 3,8× daneben (Startorbit 15,8 s statt ≈ 2,5 s), die Anzeige war für Sekundenbruchteile entsprechend zu hoch.
- **Restzeit zu niedrig bei „Staubinsel“:** Die zweite Auswertung dauerte 5,4 statt 4,1 s (Fremdlast stieg während des Laufs); die Schätzung folgt der laufenden Rate, nicht künftiger Last. Ziel ±50 % eingehalten, solange mehr als 1 s übrig ist.
- Zum Vergleich mit Abschnitt 3: In der Engine zählen Ring-Vorbereitung, Zielorte und Ereignisse mit; die Zeiten entsprechen sonst dem Kernvergleich.

## 5. Priorität

Die Jobs liefen bis P5-1 mit Priorität „unter normal“. Der Hochpräzisionsorbit (P5-2-Team, erbt die Priorität) brach darunter unter Fremdlast ein: Engine-Lauf „Orions Gürtel“ 190,7 s, eine einzelne Auswertung 56 s statt ≈ 7 s; „Staubinsel“ 72,5 s, erste Auswertung 40 s. Mit normaler Priorität (wie der Referenz-Thread der Ansicht, höchstens Kerne − 1 Orbit-Threads) im selben Umfeld 24,5 s bzw. 18,6 s (mit 3 Auswertungen; mit der Vorhersage-Regel jetzt 2). Parallele Kandidaten und BLA-Bau bleiben im eigenen Pool „unter normal“ (`fz-kern-*`), „Struktur suchen“ bleibt „unter normal“.

## 6. Übergabe der Referenz

Die letzte Hochpräzisionsauswertung ist ein Orbit nahe am Kern. Endet die Suche mit einer Abschlussauswertung (Punkt ≤ Größe·2⁻²⁰ am Kern), taugt er für die Ansicht am Ziel und die Vorschaubilder der Zielwahl (Test `search_matches_v1_and_hands_over_the_reference`: `check_reuse` am Ziel-Ort ok). `navigate::handover_for` liefert ihn; eingebunden wird er in `refs.rs` (gehört P5 Welle 2, Bitte in [p4-welle-c-absprachen.md](p4-welle-c-absprachen.md), Abschnitt P5-1). Bis dahin rechnet die Ansicht am Ziel ihren Orbit selbst (gemessen 10¹¹³⁵: „Mitte, 1.303.805 Werte, 3.867 Bit, 2.964 ms“).

## 7. Prüfung in der Oberfläche

Skripte und Bilder im Arbeitsordner (`p51-ui/`, nicht im Repository): `p51-verdoppeln-1e92.json`, `p51-minibrot-1130.json`, `p51-minibrot-orion.json`.

| Skript | Ablauf | Beobachtung |
|---|---|---|
| `p51-verdoppeln-1e92.json` (10⁹², p20353) | Taste M → Zielwahl → Julia-Form → „Form verdoppeln“ an (0,62; 0,42) → Los | Suche samt Vorschaubildern 3,8 s; Zielwahl mit drei Karten (Julia-Form 10⁶⁹, Form verdoppeln 10⁹⁴, Minibrot 10⁹⁷, Bild `p51-22`); „Form verdoppeln“ fand p33.553 und flog auf die verdoppelte Form bei 10⁹⁸ (Bild `p51-25`). |
| `p51-minibrot-1130.json` (10¹¹³⁰, Mitte verschoben) | M → Zielwahl → Minibrot | Aufgaben-Kasten: „0 % (Periode des nächsten Minibrots suchen)“ ohne Restzeit, dann „67 % · noch ca. 1,9 s (Kern der Periode 1.303.804 genau berechnen (1 von 1))“, „93 % · noch ca. 404 ms“; fertig nach ≈ 6 s (P1 mit V1: ≈ 15 s, Restzeit damals 32 → 23 s). Minibrot bei 10¹¹³⁵ mittig (Bild `p51-05`); die Ansicht rechnete ihren Orbit dort selbst (2,96 s, Übergabe noch nicht eingebunden). |
| `p51-minibrot-orion.json` (10³⁹⁴, 7,8 Mio., Mitte verschoben) | M → Zielwahl | Die Ansicht selbst (20 Mio. Iterationen, 480p) wurde in 240 s nicht fertig, Bildschirmfotos kamen in der Zeit nicht an (nicht P5-1). Die Suche lief parallel zur Ansicht: „35 % · noch ca. 13 s (… genau berechnen (1 von 2))“, „58 % · noch ca. 9,1 s“, fertig nach ≈ 22 s (Protokoll: 2 Auswertungen 7,9 + 8,1 s). Im selben Lauf erschien ein Auftrag „Spiralzentrum suchen“, den das Skript nicht auslöst (vermutlich ein Tastendruck ins Fenster); er lief 20 % mit „noch ca. 17 min“ und hat mit P5-1 nichts zu tun. |

Der erste Start des Orion-Skripts endete sofort mit einer Panik in `egui-wgpu` („Failed to create staging buffer for index data“) beim ersten Bild, der zweite Start lief; vermutlich ein vorübergehender GPU-Engpass durch parallel laufende GPU-Tests anderer Agenten (nicht P5-1).

## 8. Offen

- **Übergabe an `refs.rs`** (eine Zeile, Absprache): spart am Ziel einen Hochpräzisionsorbit, wenn die Suche mit Abschlussauswertung endet.
- **Startorbit der Ansicht wiederverwenden:** Die Ansicht hat ihren Ball-Stopp-Orbit (= unser Startorbit) meist schon im Zwischenspeicher; ein Zugriff aus `navigate.rs` brauchte eine Änderung in `worker.rs`/`refs.rs`. Spart bei 5–8 Mio. weitere 3–6 s.
- **Tiefe Orte mit großen Perioden** bleiben bei ≈ 3 Orbits (Startorbit + 2); weniger ginge nur mit genaueren Orbitwerten (106 Bit statt 53, `fz-num`) oder ohne Startorbit (siehe oben).
- **Bench-Szene** „Minibrot-Suche mit p ≥ 5 Mio.“ (Entwurf §14) gehört in `fz-engine/src/bench.rs` (P5 Welle 2); Messung hier über `measure_search`.
- **Ring mit 8 Kandidaten ≤ 1,5 × ein Kandidat** (Abnahme 3): nicht mit echten Kandidaten gemessen (an den Messorten fand der Ring keinen tieferen Kandidaten); Ball-Tests und Newton der Kandidaten laufen parallel (16 Ball-Tests 0,24 s bei 10¹¹³⁵), Hochpräzision nur für einen.
