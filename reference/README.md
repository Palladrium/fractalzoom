# Referenzmaterial: nur lesen, nie Code kopieren

Während der Entwicklung lagen hier zwei Vorgängerprogramme als Archive, um Bilder und Iterationszahlen als Blackbox zu vergleichen. Sie gehören **nicht** zum Repository (fremde Lizenzen, `.gitignore`); wer vergleichen will, lädt sie von den Originalseiten.

| Datei (nicht im Repository) | Inhalt | Lizenz |
|---|---|---|
| `vorgaenger/fraktal_sft64.zip` | Kalles Fraktaler 2.11.1 (Karl Runmo, 2016), Windows-x64-Binary + `ldbl64.dll` | Binary, Quellcode nicht enthalten |
| `vorgaenger/fraktaler-3-3.1-windows.7z` | Fraktaler 3 v3.1 (Claude Heiland-Allen, 2025), Binaries für x86/x64/ARM + Handbuch-PDF | **AGPL-3.0** |

## Clean-Room-Regel

Fraktaler 3 steht unter AGPL-3.0. Übernehmen wir auch nur Teile seines Codes, muss das *ganze* Projekt unter AGPL stehen. Deshalb gilt:

- **Erlaubt:** Konzepte, Mathematik, veröffentlichte Algorithmen (Perturbation, Rebasing, BLA, floatexp, Newton-Zoom) verstehen und selbst implementieren. Ebenso Ergebnisse vergleichen (Bilder, Iterationszahlen) und Dateiformate nach Handbuch und Beispieldateien lesen.
- **Nicht erlaubt:** Quellcode, Shader oder Kernel lesen, abschreiben, übersetzen oder umstrukturiert übernehmen.

Eine frühe Analyse der Vorgänger wurde nach dem AGPL-Quellcode von Fraktaler 3 geschrieben und ist deshalb nicht Teil des öffentlichen Repositorys. Die vollständigen Regeln stehen in [docs/messungen/k4-lizenzen.md](../docs/messungen/k4-lizenzen.md) §9.
