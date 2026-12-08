# Dokumentation

Alles Wissen des Projekts, auf Deutsch. Einstieg zum Weiterentwickeln: [v2-stand.md](v2-stand.md) (Stand, Grenzen, offene Entscheidungen), [roadmap-v2.md](roadmap-v2.md), [architektur.md](architektur.md), [entscheidungen/](entscheidungen/README.md) und [herleitung/](herleitung/). Bilder für die Startseite: [bilder/](bilder/).

**Nicht veröffentlicht** (Clean Room, siehe [messungen/k4-lizenzen.md](messungen/k4-lizenzen.md) §9): die frühe Vorgänger-Analyse (nach dem AGPL-Quellcode von Fraktaler 3 geschrieben), die Recherche-Rohnotizen und der Katalog-Bericht (fasst Formeln aus GPL-Quellcode zusammen). Verweise darauf sind im Text als „nicht veröffentlicht“ markiert. Bildschirmfotos mit persönlichen Ordnerpfaden sind geschwärzt.

| Dokument | Inhalt | Stand |
|---|---|---|
| [anforderungen.md](anforderungen.md) | Produktziele A1–A5 (Entdecken, Fraktalwahl, Farbeditor, verständliches UI) | laufend |
| [reports/Fraktal Deep Zoom Grundlagen.md](<reports/Fraktal Deep Zoom Grundlagen.md>) | Recherchebericht: CPU/GPU, Fraktalarten, Algorithmen, Sprache/API, Bilder/Videos, Publikationen; offene Messungen K1–K17; Empfehlungen E1–E7 | 2026-12-03 |
| [messungen/k1-bignum.md](messungen/k1-bignum.md) | K1: eigener Bignum vs. GMP/dashu (Ergebnis: Referenzorbit einthreadig gleich schnell bis 1,5× schneller als GMP, mit 3 Threads 2,6–3×) | final, 2026-12-03 |
| [messungen/k4-lizenzen.md](messungen/k4-lizenzen.md) | K4: Lizenz- und Gebührenprüfung, Videocodecs, cargo-deny-Konfiguration, Clean-Room-Regeln | 2026-12-03 |
| [messungen/k5-bla.md](messungen/k5-bla.md) | K5: Perturbation + Rebasing + BLA in Rust, validiert bis 2e333, Speedups bis ~3200× (gemischt ~6400×) | final, 2026-12-03 |
| [messungen/k2k3-gpu.md](messungen/k2k3-gpu.md) | K2/K3: GPU-Zahlentypen (f32 bis 2×f32+Exponent, f64), fortsetzbare TDR-sichere Dispatches, BLA auf der GPU (1e1135 in 88 ms), AMD-Kompatibilität | 2026-12-03 |
| [v2-stand.md](v2-stand.md) | **Stand der V2:** Funktionsumfang, Wünsche N1–N19 und Pakete, Qualität, Leistung, Grenzen, Vorschläge, Entscheidungen des Nutzers | 2026-12-06 |
| [messungen/v2-qa.md](messungen/v2-qa.md) | **Gesamt-QA V2:** 23 Befunde (Funktion aller 47 Formeln, Leistung, Robustheit, Plattformen, Bedienbarkeit), Bilder in [messungen/v2-qa/](messungen/v2-qa/) | 2026-12-06 |
| [roadmap-v2.md](roadmap-v2.md) | Wünsche N1–N19, Pakete P1–P9 und Video-Paket mit Stand und Entscheidungen | 2026-12-06 |
| [v1-stand.md](v1-stand.md) | **Stand der V1:** Funktionsumfang, Meilensteine, Qualität, Grenzen, nächste Schritte | 2026-12-04 |
| [roadmap.md](roadmap.md) | Meilensteine M0–M7 mit Abnahmekriterien | freigegeben, 2026-12-03 |
| [entwurf/v2-funktionen.md](entwurf/v2-funktionen.md) | P3: Entwurf der V2-Funktionen – Innenerkennung, BLA für Betragsformeln, Burning-Ship-Achsenfehler, Exponential Map (mit Ring-Schlüsselbildern), Stripe-Färbung mit BLA, Vielfalt-Galerie (MAP-Elites), Formel-Baukasten, GPU parallel zur Referenz, mehr Referenz-Threads, CPU-SIMD, schnellere Kernsuche; Experimente E1–E3; Arbeitspakete für P5 | Entwurf, 2026-12-04 |
| [herleitung/tiefzoom-alle-formeln.md](herleitung/tiefzoom-alle-formeln.md) | P2: Tiefzoom für alle 41 Formeln und den Julia-Modus – Delta-Algebra (Division, exp, sin, log, Potenzen), Rebasing auf kritische Orbits, Umschalten auf direkte Rechnung, Glitch-Detektor, Nachreferenzen, Bignum-Elementarfunktionen, Grenzen je Formel, Experimente E1–E5, Arbeitspakete für P4 | Herleitung, 2026-12-04 |
| [herleitung/elementarfunktionen.md](herleitung/elementarfunktionen.md) | P4 WP1/WP2: Elementarfunktionen in Festkomma (Newton mit Präzisionsverdopplung, Karp–Markstein, Rechteckzerlegung mit ganzzahligen Gruppenkoeffizienten und verjüngter Präzision, Tabellenreduktion, cos aus √(1 − sin²)), komplexe Hauptzweige, Polynom-Nullstellen, floatexp-Funktionen mit exakten Unterlauf-Grenzwerten | Herleitung, 2026-12-05 |
| [messungen/p4-elementar.md](messungen/p4-elementar.md) | P4 WP1/WP2: Genauigkeit (≤ 1 ulp gegen dashu-float bei 0,5–33 kBit) und Kosten der Elementarfunktionen in M(n), Parameterwahl, Tabellen | Messung, 2026-12-05 |
| [messungen/p4-tiefzoom.md](messungen/p4-tiefzoom.md) | P4 WP8: Validierungswerkzeug (Grundwahrheit in Festkomma, Metriken nach §9, Auto-Zoom-Orte) und Basismessung des vorhandenen Deep-Wegs (15 Formeln × 1e30/1e100/1e300) | Messung, laufend, 2026-12-05 |
| [formel-labor/bericht.md](formel-labor/bericht.md) | P9: Formel-Labor – 960 neue Formelkandidaten (Produkt-Gedächtnis „Fibonacci“, Newton-Hybrid, Polstelle, Twist/Ikeda, Magnet-Potenz …) gerendert, automatisch und per Sicht bewertet, Neuheitsprüfung, Tiefzoom-Eignung, Spezifikationsentwurf; Galerie in [formel-labor/galerie/](formel-labor/galerie/) | Bericht, 2026-12-05 |
| [entwurf/entdecken-v2.md](entwurf/entdecken-v2.md) | P7: Entdecken-Werkzeuge – KF-Navigation, Pfadplanung der Video-Macher, Mathematik (Halbierungsregel, Misiurewicz-Spiralen, Entzerren, Bewertung, Autopilot), Werkzeugkasten, Tests, Arbeitspakete | Entwurf, 2026-12-04 |
| [entwurf/kf-funktionsvergleich.md](entwurf/kf-funktionsvergleich.md) | P7: Vollständiger Funktionsvergleich Kalles Fraktaler ↔ Fractalzoom (alle Menüs und Dialoge), Empfehlungen, Prioritätenliste | Entwurf, 2026-12-04 |
| [architektur.md](architektur.md) | Aufbau der V1: Crates, Verträge, Konventionen, Threads, Regeln, Tests | 2026-12-04 |
| [spec/formeln.md](spec/formeln.md) | Verbindliche Mathematik der Formeln (direkt und Perturbation), Rebasing, Lyapunov, Genauigkeitswahl | 2026-12-04 |
| [entwurf/faerbung-v2.md](entwurf/faerbung-v2.md) | P8: Färbung V2 (Bildschirmfotos des Reiters „Farben“: [messungen/v2-p8-ui/](messungen/v2-p8-ui/)) – wie der Maths-Town-Look entsteht, Relief/Glanz, Leuchtfäden, Bänder, Farbglättung, Iterationsmodus und -regeln, Videoruhe (Messung), Stile, Bedienelemente, 3D-Höhenfeld (Entwurf), Vergleichsbilder in [entwurf/faerbung-v2/](entwurf/faerbung-v2/) | umgesetzt, 2026-12-05 |
| [spec/faerbung.md](spec/faerbung.md) | Verbindliche Färberegeln (Oklab-Verlauf, Transfer, Histogramm, Newton, Lyapunov, Supersampling; V2: Nachbarschaft, Bänder, Farbglättung, Iterationsregeln, Relief, Leuchten, Nachbearbeitung, Stripe, Lyapunov-Chaos) | 2026-12-06 |
| [benutzung.md](benutzung.md) | Benutzerhandbuch (Bedienung, Tastenkürzel, Dateien, Sprache, Automatik, bekannte Grenzen) | 2026-12-08 |
| [glossar-ui.md](glossar-ui.md) | Zweisprachige Oberfläche: Glossar Deutsch → Englisch, Stil der englischen Texte, Mechanismus (`fz-i18n`); Bildschirmfotos der englischen Oberfläche in [messungen/v2-i18n/](messungen/v2-i18n/) | 2026-12-08 |
| [messungen/v1-qa.md](messungen/v1-qa.md) | V1-QA: Funktion aller Formeln (GPU ↔ CPU), Leistung, Robustheit, Bedienbarkeit, Fehlerliste | 2026-12-04 |
| [messungen/v1-bench.md](messungen/v1-bench.md) | `fractalzoom --bench` | 2026-12-04 |
| [messungen/v2-p1-qa.md](messungen/v2-p1-qa.md) | P1: Oberfläche und Robustheit (Video im Hintergrund, Aufgaben-Kasten, 240p/480p, Menü, Orte) | 2026-12-05 |
| [messungen/v2-entdecken-qa.md](messungen/v2-entdecken-qa.md), [messungen/v2-entdecken2-qa.md](messungen/v2-entdecken2-qa.md) | P7: Entdecken-Werkzeuge Welle 1 und 2 (Zielwahl, Spiralen, Vielfalt-Galerie, Autopilot, Symmetrie) | 2026-12-05/06 |
| [messungen/v2-video-qa.md](messungen/v2-video-qa.md) | Video V2: Ring-Schlüsselbilder, Farbanimation auf der GPU, ruhiges Leuchten | 2026-12-06 |
| [messungen/v2-bench.md](messungen/v2-bench.md) | P5: Innenerkennung, Betrags-BLA, Strom, Stripe, Threads, Kernsuche | 2026-12-06 |
| [messungen/p4-elementar.md](messungen/p4-elementar.md), [messungen/p4-welle-c-absprachen.md](messungen/p4-welle-c-absprachen.md) | P4: Elementarfunktionen; Absprachen der parallelen Pakete der Welle C | 2026-12-05/06 |
| [messungen/p5-kernsuche.md](messungen/p5-kernsuche.md), [messungen/p5-referenz-threads.md](messungen/p5-referenz-threads.md) | P5-1 Kernsuche per Perturbation; P5-2 Referenzorbit mit vielen Threads | 2026-12-05/06 |
| [herleitung/](herleitung/) (V2) | u. a. [paramap.md](herleitung/paramap.md), [k4k5-rational.md](herleitung/k4k5-rational.md), [k7-transzendent.md](herleitung/k7-transzendent.md), [gpu-mathebibliothek.md](herleitung/gpu-mathebibliothek.md), [k6k8-zwei-register-stueckweise.md](herleitung/k6k8-zwei-register-stueckweise.md), [k9-lyapunov-labor.md](herleitung/k9-lyapunov-labor.md), [innenerkennung.md](herleitung/innenerkennung.md), [bla.md](herleitung/bla.md), [strom.md](herleitung/strom.md), [stripe.md](herleitung/stripe.md), [referenzorbit-perioden-newton.md](herleitung/referenzorbit-perioden-newton.md), [entdecken-misiurewicz-ziele.md](herleitung/entdecken-misiurewicz-ziele.md) | 2026-12-04 … 06 |
| [orte/quellen.md](orte/quellen.md) | P6: Community-Orte mit Quellen, Prüfung und Prüfbildern | 2026-12-05 |
| [entscheidungen/005-referenzsaetze-hilfswerte-detektor.md](entscheidungen/005-referenzsaetze-hilfswerte-detektor.md) | ADR 005: Referenzsätze mit Hilfswerten, Glitch-Detektor, weiche Zoomgrenze | 2026-12-05 |
| [herleitung/](herleitung/) | Herleitungen der Kernmodule (Clean-Room-Nachweis) | laufend |
| [entscheidungen/](entscheidungen/README.md) | Architekturentscheidungen (ADRs) und offene Fragen | laufend |
