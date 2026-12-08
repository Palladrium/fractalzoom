# Herleitung: GPU parallel zum Referenzorbit (Präfix-Strom, P5 Welle 2, Thema 8)

- **Stand:** 2026-12-06
- **Entwurf:** [v2-funktionen.md §8](../entwurf/v2-funktionen.md#8-gpu-parallel-zum-referenzorbit)
- **Code:** `fz-core/src/stream.rs` (`OrbitStream`, `Publisher`, Registratur), `fz-core/src/bla.rs` (`IncrementalBla`), `fz-core/src/reference.rs` (Veröffentlichen im Besucher), `fz-gpu/src/stream.rs` (`GpuStream`), `fz-gpu/src/job.rs` (Uniform vor jedem Submit, Regler), `deep_scaled.wgsl`/`deep_f32.wgsl` (Parken), `fz-engine/src/stream.rs` (Ablauf), `refs.rs` (`spawn_with`)
- **Tests:** `fz-core` `bla::tests_incremental`, `stream::tests`; `fz-gpu/tests/gpu/t_interior.rs::stream_matches_sequential_bitwise`

## 1. Idee und Bitgleichheit

Ein Pixel am Referenzindex `m` liest nur `Z_0 … Z_{m+1}`; ein BLA-Knoten (Ebene `k`, Start `m`) nur `Z_m … Z_{m+2^k−1}`. Der Kernel rechnet daher, solange der fertige Präfix reicht, und **parkt** sonst (Zustand bleibt im Puffer, `keep`). Parken ist dasselbe wie das Ende des Iterationsbudgets: dieselbe Arithmetik, nur auf mehr Submits verteilt.

Für **Bitgleichheit** genügt das nicht: Fehlte an der Präfixgrenze ein höherer BLA-Knoten, nähme das Pixel einen kürzeren Sprung oder einen Einzelschritt – andere Rundung, anderes Ergebnis. Deshalb parkt das Pixel auch, wenn die Suche bei einer Ebene ankommt, deren Knoten noch nicht gebaut ist (`idx ≥ Anzahl` bei offenem Strom). Am Ende des Stroms gelten die endgültigen Zahlen; ein nie entstehender Knoten führt dann wie bei der Rechnung nacheinander zum Abbruch der Suche.

**Tabelle schrittweise (eigene Herleitung):** Einzelschritte `m = 1 … avail − 2` (der letzte Wert könnte der Endindex sein, dort wird nicht gesprungen – genau die Einzelschritte von `bla::build`, `count0 = E − 1`). Fertige Knoten der Ebene `k` mit geradem Index warten, mit ungeradem Index werden sie mit dem wartenden linken Nachbarn zu Ebene `k + 1` verschmolzen (Binärzähler). Dieselben Paare, dieselbe deterministische Merge-Regel: `IncrementalBla` ist **bitgleich** zu `build` (Test mit Blöcken von 1, 7, 1000 und 2¹⁴ Werten).

## 2. Datenfluss

```
Referenz-Thread                    Engine-Thread (je Schritt)                     GPU
Orbit → z.push → je 2^14 Werte     Blöcke holen → write_buffer(Orbit)
Kopie in OrbitStream               IncrementalBla.push → neue Knoten → write_buffer(BLA)
Ende: Rest + StreamEnd             Uniform: avail, final, last, BLA-Zahlen, Schleife   Kernel parkt an der Grenze
```

- **Puffer:** einmal mit voller Kapazität (`max_iter + 2` Werte; BLA je Ebene `cap >> k` Einträge). Kein Umkopieren, keine neuen Bindungen. Reicht `max_storage_buffer_binding_size` nicht, wird nicht gestreamt.
- **Uniform** (`Params` + 64 Byte, für alle Kernel; ohne Strom `avail = ∞`, `final = 1`): vor jedem Submit, nur bei neuer Version.
- **Ersetzte Referenz:** `auto_reference` streamt nur den Orbit der Mitte. Findet sie danach per Newton einen Kern, ist der Strom nicht das Ergebnis (`OrbitStream::is_result`); der Auftrag wird verworfen und normal neu aufgesetzt.
- **Vorschau:** Parken auch Vorschaupixel (z. B. Innenpixel), endet die Vorschau nie. Nach drei Auswertungen ohne neue fertige Pixel bei offenem Strom hängt der Auftrag den Hauptdurchgang trotzdem an (die geparkten Pixel bleiben aktiv).
- **Regler:** Geparkte Submits sind sehr kurz; der Regler erhöhte das Budget dann je Submit bis zum Vierfachen, und der erste Submit mit neuem Orbit dauerte 79 ms (Ziel 16 ms). Jetzt wächst das Budget nicht, wenn ein Submit bei offenem Strom kurz war und kein Pixel fertig hatte (danach höchstens 10,6 ms).
- **Takt:** Die Engine rechnet erst wieder, wenn `avail` um `max(2^16, 10 %)` gewachsen ist, der Orbit fertig ist oder der letzte Schritt Pixel fertig hatte; sonst 2 ms Pause.
- **Wann:** Parameterebene der Formeln K1/K2, GPU vorhanden, keine integrierte GPU (Bänder), `max_iter ≥ 2^17`, geschätzte Referenzzeit ≥ 0,25 s, keine Stripe-Färbung (der Orbit mit Präfixsummen wird erst am Ende gebaut). `FZ_STREAM=0` schaltet ab.
- **Threads (P5-2):** Solange ein Orbit läuft, nutzt die Engine für CPU-Pixel einen kleineren Pool (logische Prozessoren − Orbit-Budget).

## 3. Grenzen

- Der CPU-Weg streamt nicht (er wartet wie bisher).
- Julia-Modus (zwei Spuren) streamt nicht.
- Läuft der Orbit bis zum Ende, ohne dass ein Pixel vorher fertig wird (Mitte am Komponentenrand, alle Pixel bis `max_iter`), gewinnt der Strom nur die Zeit für Tabelle und Upload (≈ 1–2,5 s bei 2·10⁷ Werten); die ersten Pixel kommen dann erst mit dem Ende.
- Gemessen ([v2-bench.md](../messungen/v2-bench.md) §3, 720p, RTX 3060): Gesamtzeit −6 … −33 % gegenüber nacheinander (`m6e339r` 15,4 → 14,4 s, „Orions Gürtel“ 14,9 → 10,0 s), Gesamtzeit Referenz + 6–8 %; die ersten fertigen Pixel kamen an allen vier gemessenen Orten erst mit dem Ende der Referenz (Kern-Referenzen bzw. Pixel bis `max_iter`).
