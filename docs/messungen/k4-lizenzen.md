# K4: Lizenz- und Patentprüfung nach R4

- **Stand:** 2026-12-03
- **Frage:** Kann Fractalzoom später ohne Urheberrechtsprobleme und ohne Lizenzzahlungen veröffentlicht werden, auch kommerziell? Welche Pflichten bringen die in [ADR 001](../entscheidungen/001-grundarchitektur.md) geplanten Bausteine mit?
- **Regel:** [R4](../entscheidungen/README.md). Erlaubt sind Abhängigkeiten, die nur eine Namensnennung verlangen. Copyleft und Kostenpflichtiges sind im ausgelieferten Programm verboten. Nicht ausgelieferte Werkzeuge und vom Nutzer selbst installierte Programme fallen nicht unter R4.
- **Keine Rechtsberatung.** Dieses Dokument ist eine technische Bestandsaufnahme. Unsicherheiten sind markiert und in [Abschnitt 10](#10-offene-unsicherheiten) gesammelt. Vor einem kommerziellen Verkauf sollte ein Fachanwalt die Abschnitte 6 (Codec-Patente) und 9 (Clean Room) gegenlesen.

## Methode

1. **Echter Abhängigkeitsbaum statt Vorwissen.** Drei Probe-Crates (in einem temporären Arbeitsordner, nicht im Repo) wurden mit den aktuellen Versionen aufgelöst: `cargo metadata --filter-platform x86_64-pc-windows-msvc`, cargo 1.99.1.
   - **Voll:** alle Kandidaten mit Standard-Features, also wgpu, egui, egui-wgpu, egui-winit, eframe, winit, raw-window-handle, dashu, rayon, fearless_simd, pulp, png, image, serde, toml, bytemuck und pollster. Ergebnis: **257 Crates**.
   - **Minimal:** die empfohlene Feature-Auswahl aus [8.5](#85-empfohlene-feature-auswahl), dazu `windows` (Media Foundation), `exr` und `rav1e`. Ergebnis: **209 Crates**.
   - **eframe:** eframe mit Standard-Features. Ergebnis: **193 Crates**.
2. Lizenzangaben aus den `Cargo.toml` der Crates ausgewertet. Zusätzlich wurden die Quellen nach `NOTICE`, `PATENTS` und `THIRD-PARTY`-Dateien und nach gebündelten Schriften durchsucht.
3. `cargo-deny` 0.22.3 und `cargo-about` 0.9.3 gebaut. Die Konfigurationen aus [Abschnitt 8](#8-werkzeuge-cargo-deny-und-cargo-about) wurden **gegen alle drei Bäume getestet**.
4. Auf dem Testrechner (Windows 10 Enterprise 19045, RTX 3060 und Radeon Vega) wurde ausgelesen, welche Media-Foundation-Encoder registriert sind.
5. Webquellen: crates.io, Repositories, Microsoft-Dokumentation, AOMedia, Via LA, Sisvel, Access Advance, FFmpeg und GNU. Alle Links stehen in [Abschnitt 11](#11-quellen).

## Ergebnis in Kürze

1. **Der geplante Stack erfüllt R4.** Im Baum steckt kein GPL-, LGPL-, AGPL- oder MPL-Code. Jede Komponente ist kostenlos. Fast alles steht unter MIT oder Apache-2.0, der Rest unter ähnlich freizügigen Lizenzen: BSD, ISC, Zlib, BSL-1.0 und Unicode-3.0.
2. **Fünf Sonderfälle**, alle lösbar:
   - Die egui-Standardschriften tragen Font-Lizenzen (Ubuntu Font Licence, OFL, Bitstream Vera).
   - `self_cell` steht unter Apache-2.0 **oder** GPL-2.0. Wir wählen Apache-2.0.
   - `dashu-int` enthält einen MIT-Hinweis seines Vorgängers `ibig`.
   - `rav1e` hat eine AV1-Patentlizenz, die mitgeliefert werden muss.
   - `image` zieht mit Standard-Features einen AV1-Encoder mit.
3. **Namensnennung lässt sich automatisieren.** `cargo-about` erzeugt eine `THIRD-PARTY-NOTICES.html`. Fünf Hinweise muss man von Hand ergänzen, weil das Werkzeug sie nicht findet (siehe [8.3](#83-was-cargo-about-nicht-findet)).
4. **DX12:** FXC (`d3dcompiler_47.dll`) gehört zu Windows, es muss also nichts mitgeliefert werden. DXC braucht seit Version 1.8.2502 nur noch `dxcompiler.dll` (NCSA-Lizenz, Hinweis beilegen). Die proprietäre `dxil.dll` wird nicht mehr gebraucht, und wgpu 30 lädt sie auch nicht. Welcher Compiler es wird, entscheidet K10. Lizenzrechtlich sind beide in Ordnung.
5. **Vulkan:** Es wird nichts mitgeliefert. `vulkan-1.dll` kommt mit dem Grafiktreiber, und `ash` lädt sie zur Laufzeit.
6. **Video:** Standardweg ist **H.264 über Media Foundation**: Hardware-Encoder von NVIDIA, AMD oder Intel, sonst der Software-Encoder von Windows. Wir liefern dabei keinen Encoder aus, also zahlen wir keine Gebühren. Optional kommen HEVC über den GPU-Encoder und ein vom Nutzer installiertes `ffmpeg.exe` als Expertenweg dazu. Eine PNG-Bildfolge geht immer. **AV1 gibt es auf dem Testrechner nicht in Hardware**: Weder die RTX 3060 noch die Vega können AV1 kodieren. AV1 geht dort nur in Software über `rav1e` (BSD-2-Clause + AOM-Patentlizenz) und gehört deshalb in eine spätere Version.
7. **Clean Room:** Die frühe Vorgänger-Analyse (nicht veröffentlicht) beruht auf dem **gelesenen AGPL-Quellcode** von Fraktaler 3. Sie gilt deshalb als „schmutziges“ Dokument und darf nicht als Bauplan dienen. Regeln dazu stehen in [Abschnitt 9](#9-clean-room).
8. **Patente:** Auf Perturbation, Series Approximation, BLA oder Rebasing wurde kein Patent gefunden. Gefunden wurde eine **US-Patentfamilie zu Feldlinien** bei Mandelbrot und Julia (Everest, nur USA, läuft je nach Patent 2027 bzw. 2029 aus). Das betrifft nur eine mögliche Feldlinien-Färbung.

---

## 1. Auslegung von R4

K4 fragte, was „im Programm“ bedeutet. Vorschlag zur Bestätigung durch den Projektinhaber:

| Kategorie | Beispiele | Unter R4? | Begründung |
|---|---|---|---|
| In die exe gelinkte Crates (normal-dependencies) | wgpu, egui, dashu … | **ja** | Wir verbreiten diesen Code. |
| Proc-Macro- und Build-Crates | serde_derive, syn, autocfg | ja, praktisch egal | Sie landen nicht in der exe, sind aber ohnehin alle freizügig. cargo-deny prüft sie mit. |
| Mitgelieferte DLLs | `dxcompiler.dll` (nur falls DXC) | **ja** | Wir verbreiten die Datei. |
| Eingebettete Schriften und Icons | egui-Fonts, Icon-Fonts | **ja** | Sie stecken in der exe. Font-Lizenzen siehe [Abschnitt 7](#7-schriften-und-icons). |
| Betriebssystem-Komponenten | Media Foundation, WIC, D3D12/DXGI, `d3dcompiler_47.dll`, UCRT | nein | Teil von Windows. Wir rufen sie nur auf und verbreiten nichts. |
| Treiber-Komponenten | `vulkan-1.dll`, NVIDIA- und AMD-Encoder-MFTs | nein | Kommen mit dem Grafiktreiber. |
| Vom Nutzer installierte Programme | `ffmpeg.exe` | nein | Eigenständiges Programm, angesprochen über Pipe und Kommandozeile ([6.5](#65-ffmpegexe-vom-nutzer)). |
| Entwicklerwerkzeuge | gmpy2/GMP/MPFR in Prüfskripten, `validate.py`, nasm, cargo-deny, cargo-about, Python | nein | Werden nicht ausgeliefert. **Bedingung:** Sie dürfen nie im Release-Paket landen. |
| dev-dependencies | etwa `rug` für Vergleichsmessungen | nein | Werden nicht gelinkt. cargo-deny ignoriert sie mit `include-dev = false`. |
| Rust-Standardbibliothek und MSVC-Laufzeit | `std`, `vcruntime` | **ja** | Sie werden statisch gelinkt bzw. mitgeliefert. Siehe [2.4](#24-laufzeit-video-und-betriebssystem). |

**Eigene Lizenz:** Weil alle Abhängigkeiten freizügig sind, bleibt die Wahl für Fractalzoom selbst offen: proprietär und kostenpflichtig ebenso wie Open Source (etwa MIT/Apache-2.0).

---

## 2. Komponenten, Lizenzen, Pflichten

**Urteil:** **ok** = nur Lizenztext und Copyright in die Third-Party-Notices (läuft automatisch über cargo-about) · **ok mit Hinweis** = zusätzlich etwas von Hand beachten · **vermeiden**.
Versionen: Stand der Auflösung am 2026-12-03.

### 2.1 Grafik: wgpu, Vulkan, DX12

| Komponente | Version | Lizenz | Pflichten | R4 |
|---|---|---|---|---|
| wgpu, wgpu-core, wgpu-hal, wgpu-types, naga | 30.0.2 | MIT OR Apache-2.0 | Lizenztext | ok |
| ash (Vulkan-Bindings) | 0.38.0 | MIT OR Apache-2.0 | Lizenztext. Lädt `vulkan-1.dll` zur Laufzeit (`libloading`), nichts wird mitgeliefert | ok |
| gpu-allocator, range-alloc, presser | 0.28 / 0.1 / 0.3 | MIT OR Apache-2.0 | Lizenztext | ok |
| windows, windows-core, windows-sys (Microsoft) | 0.62 / 0.61 | MIT OR Apache-2.0 | Lizenztext | ok |
| libloading | 0.8.9 | ISC | Copyright und Erlaubnistext | ok |
| spirv, codespan-reporting (über naga) | 0.4 / 0.13 | Apache-2.0 | Lizenztext. Keine NOTICE-Datei vorhanden | ok |
| renderdoc-sys, profiling | 1.1 / 1.0 | MIT OR Apache-2.0 | Lizenztext | ok |
| glow, khronos-egl, glutin_wgl_sys (GLES-Backend) | – | MIT/Apache/Zlib, Apache-2.0 | nur mit wgpu-Feature `gles`; abschalten (8.5) | ok |
| `dxcompiler.dll` (DXC ≥ 1.8.2502) | – | University of Illinois/NCSA (LLVM) + ThirdPartyNotices | `LICENSE-LLVM.txt` und ThirdPartyNotices aus dem Release beilegen; Namen von LLVM und Microsoft nicht zur Werbung nutzen | ok mit Hinweis (nur falls DXC, siehe [4](#4-dx12-shaderkompiler-dxc-oder-fxc)) |
| `dxil.dll` | – | proprietär (Microsoft, LICENSE-MS) | wird seit DXC 1.8.2502 nicht mehr gebraucht | **vermeiden** |
| wgpu-Feature `static-dxc` (`mach-dxcompiler-rs`) | 0.1.4 | Metadaten sagen MIT, die gelinkte Binärdatei ist aber NCSA-DXC; sie wird beim Build von GitHub geladen; Stand 2024-11 | ungenaue Lizenzangabe, fremde Binärdatei im Build | **vermeiden** |
| `d3dcompiler_47.dll` (FXC) | – | Teil von Windows (ab 8.1) | keine, wird nicht mitgeliefert | ok |
| `vulkan-1.dll` (Vulkan-Loader) | – | Apache-2.0 (Khronos), kommt mit dem Treiber | keine, wird nicht mitgeliefert | ok |

### 2.2 Oberfläche: egui, winit

| Komponente | Version | Lizenz | Pflichten | R4 |
|---|---|---|---|---|
| egui, epaint, emath, ecolor, egui-wgpu, egui-winit, eframe | 0.38.0 | MIT OR Apache-2.0 | Lizenztext | ok |
| **epaint_default_fonts** (Feature `default_fonts`) | 0.38.0 | (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0; Hack steht zusätzlich unter der Bitstream-Vera-Lizenz, die nicht deklariert ist | Schrift-Lizenztexte und Copyright-Zeilen beilegen; Schriften nicht einzeln verkaufen; bei Änderung umbenennen | **ok mit Hinweis** ([7](#7-schriften-und-icons)) |
| vello_cpu, vello_common, peniko, kurbo, color, glifo (Linebender, Textrendering von egui 0.38) | 0.4 … | Apache-2.0 OR MIT | Lizenztext | ok |
| skrifa, read-fonts, font-types (Google Fontations) | 0.49 / 0.46 / 0.12 | MIT OR Apache-2.0 | Lizenztext | ok |
| harfrust (HarfBuzz-Port) | 0.15.0 | MIT | Lizenztext | ok |
| **self_cell** (über epaint) | 1.3.0 | Apache-2.0 **OR** GPL-2.0-only | Apache-2.0 wählen; cargo-deny und cargo-about tun das automatisch | **ok mit Hinweis** |
| unicode-properties, unicode-ident | 0.1 / 1.0 | (MIT OR Apache-2.0) AND Unicode-3.0 | Unicode-Hinweis in die Doku | ok |
| yoke, zerofrom (über harfrust) | 0.8 / 0.1 | Unicode-3.0 | Unicode-Hinweis in die Doku | ok |
| icu_*, idna, url, webbrowser (nur mit egui-winit-Feature `links`) | 2.4 … | Unicode-3.0 bzw. MIT/Apache | wie oben; `links` lässt sich abschalten | ok |
| winit | 0.30.13 | Apache-2.0 | Lizenztext. Keine NOTICE-Datei | ok |
| accesskit, accesskit_windows, accesskit_winit | 0.25 / 0.35 / 0.34 | MIT OR Apache-2.0 bzw. Apache-2.0 | Lizenztext | ok |
| dpi (über winit) | 0.1.2 | Apache-2.0 **AND** MIT | beide Texte (macht cargo-about) | ok |
| raw-window-handle, cursor-icon | 0.6.2 / 1.2 | MIT OR Apache-2.0 OR Zlib | Lizenztext | ok |
| arboard (Zwischenablage) | 3.7.0 | MIT OR Apache-2.0 | zieht `image` mit tiff und jpeg nach; alles freizügig | ok |
| clipboard-win, error-code | 5.4 / 3.4 | BSL-1.0 | für reine Binärverteilung **keine Pflicht** (BSL-Ausnahme für Objektcode); trotzdem in die Notices | ok |
| egui_system_font_provider, fontique (nur eframe-Standard `system_fonts`) | 0.38 / 0.13 | MIT OR Apache-2.0 | Lizenztext | ok |

### 2.3 Rechnen und Dateien

| Komponente | Version | Lizenz | Pflichten | R4 |
|---|---|---|---|---|
| **dashu** (dashu-int, -float, -base …) | 0.6.2 | MIT OR Apache-2.0 | `dashu-int` stammt von `ibig` ab: `NOTICE.md` mit dem MIT-Text von ibig (© 2020 Tomek Czajka) **von Hand** beilegen | **ok mit Hinweis** |
| num-modular, num-order (über dashu) | 0.6 / 1.2 | Apache-2.0 | Lizenztext | ok |
| rayon, rayon-core, crossbeam-* | 1.12 / 1.13 / 0.8 | MIT OR Apache-2.0 | Lizenztext | ok |
| fearless_simd | 1.3.0 | Apache-2.0 OR MIT | Lizenztext | ok |
| pulp | 0.22.3 | MIT | Lizenztext | ok |
| `core::arch` (eigene SIMD) | – | Teil von Rust std | siehe Rust std | ok |
| png, fdeflate, flate2, crc32fast, simd-adler32, miniz_oxide | 0.18 … | MIT/Apache, teils MIT oder Zlib | Lizenztext | ok |
| zlib-rs, foldhash | 0.6 / 0.2 | Zlib | Zlib verlangt in Binärdateien keine Nennung; trotzdem in die Notices | ok |
| **image** | 0.25.10 | MIT OR Apache-2.0 | Standard-Features ziehen **rav1e (AV1-Encoder)**, exr, gif, tiff, webp usw. nach → `default-features = false` (8.5) | ok mit Hinweis |
| exr, lebe (EXR schreiben) | 1.74 / 0.5 | BSD-3-Clause | Copyright und Lizenz in die Doku; kein Werben mit den Autorennamen | ok |
| serde, serde_derive | 1.0.229 | MIT OR Apache-2.0 | Lizenztext | ok |
| toml, toml_parser, toml_writer, winnow | 1.2 / 1.1 / 1.2 / 1.0 | MIT OR Apache-2.0 bzw. MIT | Lizenztext | ok |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | Lizenztext | ok |
| pollster | 1.0.3 | MIT OR Apache-2.0 | Lizenztext | ok |
| imgref (nur über image/avif) | 1.12 | CC0-1.0 OR Apache-2.0 | Apache-2.0 wählen, da CC0 ausdrücklich keine Patentrechte gewährt | ok |
| memchr, byteorder-lite | 2.8 / 0.1 | Unlicense OR MIT | MIT wählen | ok |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | keine | ok |
| `dirs` / `directories` (Konfigurationspfade) | 6.x | MIT/Apache, zieht aber `option-ext` (**MPL-2.0**) nach | MPL ist Datei-Copyleft und verlangt Quellcode-Angebot. Ersatz: `SHGetKnownFolderPath` über das `windows`-Crate oder `%APPDATA%` | **vermeiden** (von cargo-deny im Test abgelehnt) |

### 2.4 Laufzeit, Video und Betriebssystem

| Komponente | Lizenz | Pflichten | R4 |
|---|---|---|---|
| Rust-Standardbibliothek (statisch gelinkt) | MIT OR Apache-2.0; Teile (compiler_builtins) unter Apache-2.0 WITH LLVM-exception | Rust-Lizenztext **von Hand** in die Notices, da cargo-about std nicht erfasst. Für den LLVM-Teil gilt keine Nennungspflicht | ok mit Hinweis |
| MSVC-Laufzeit (`vcruntime140.dll` bzw. statische CRT) | Microsoft Visual-Studio-Lizenz, „Distributable Code“ | **Empfehlung:** statisch linken (`-C target-feature=+crt-static`), dann muss keine DLL mitgeliefert werden. UCRT ist Teil von Windows 10/11 | ok mit Hinweis |
| MSVC-Toolchain (Build Tools / VS Community) | Microsoft, für Einzelentwickler kostenlos, auch für Bezahl-Apps | nur Bauen, nicht ausgeliefert. **Achtung**, falls Fractalzoom einmal eine Firma wird, siehe [10](#10-offene-unsicherheiten) | ok mit Hinweis |
| Media Foundation (H.264- und HEVC-Encoder, Sink Writer), WIC | Windows | keine Verbreitung, keine Pflicht. Patentfrage siehe [6](#6-videoexport-ohne-gebühren) | ok |
| NVIDIA- und AMD-Encoder-MFTs | Treiber | über Media Foundation angesprochen, nichts wird mitgeliefert | ok |
| **rav1e** (AV1-Software-Encoder, optional) | BSD-2-Clause **+ AOMedia Patent License 1.0** (`PATENTS`) | BSD-Hinweis **und** den Text der AOM-Patentlizenz in die Doku (Bedingung 1.2.1b). Die Patentlizenz erlischt, wenn wir selbst AV1-Patentklagen führen (1.3) | ok mit Hinweis |
| av1-grain, v_frame, av-scenechange, y4m (über rav1e) | BSD-2-Clause bzw. MIT | Lizenztext | ok |

### 2.5 Ausdrücklich vermeiden

| Komponente | Lizenz ok? | Problem | Ersatz |
|---|---|---|---|
| `openh264` / `openh264-sys2` (selbst gebaut) | BSD-2-Clause | Wir würden einen **H.264-Encoder verbreiten**. Ciscos Patentdeckung gilt nur für Ciscos eigene Binärdatei, und auch nur, wenn sie separat heruntergeladen wird | Media Foundation |
| `ffmpeg-next` / `ffmpeg-sys-next` (FFmpeg linken) | Bindings unter WTFPL, FFmpeg unter LGPL/GPL | Copyleft-Pflichten und Codec-Patente landen bei uns | externes `ffmpeg.exe` vom Nutzer |
| `x264`-Bindings | GPL-2.0 | Copyleft | Media Foundation |
| `rug`, `gmp-mpfr-sys` im Programm | LGPL/GPL | Copyleft (als dev-dependency für Messungen erlaubt) | eigener Bignum, dashu |
| `dxil.dll`, `static-dxc` | – | siehe 2.1 | `dxcompiler.dll` oder FXC |
| `dirs`, `directories` | MPL-2.0 im Baum | siehe 2.3 | `windows`-Crate |

---

## 3. Was die Lizenzen bei einer Binärverteilung (.exe/.zip) verlangen

| Lizenz | Pflicht, wenn wir nur die exe verbreiten | Im Baum bei |
|---|---|---|
| MIT, ISC | Copyright-Zeile und Erlaubnistext in alle Kopien oder die Doku | sehr viele, libloading |
| Apache-2.0 | Lizenztext beilegen; Inhalt einer `NOTICE`-Datei übernehmen, falls vorhanden; eigene Änderungen an deren Quellcode kennzeichnen. Liefert eine Patentlizenz der Beitragenden mit | winit, accesskit_winit, spirv … (keine NOTICE-Datei im aktuellen Baum) |
| BSD-2-Clause, BSD-3-Clause | Copyright, Bedingungen und Haftungsausschluss in die Doku; bei BSD-3 kein Werben mit den Namen | exr, lebe, rav1e |
| Zlib | im Binärfall **keine** Nennungspflicht („appreciated but not required“); veränderte Quellen kennzeichnen | zlib-rs, foldhash |
| BSL-1.0 | für reinen Objektcode **keine** Pflicht | clipboard-win, error-code |
| Unicode-3.0 | Copyright- und Erlaubnistext bei den Kopien **oder** in der Doku | yoke, zerofrom, icu_* |
| 0BSD, MIT-0, Unlicense | keine | adler2 (Alternative) |
| CC0-1.0 | keine, gibt aber **ausdrücklich keine Patentrechte** | imgref (nur als Alternative; Apache wird gewählt) |
| OFL-1.1, Ubuntu Font Licence 1.0, Bitstream Vera | Copyright und Lizenztext der Schrift beilegen; Schrift nicht einzeln verkaufen; bei Änderung umbenennen; die Schrift selbst bleibt unter ihrer Lizenz. **Das Programm wird davon nicht berührt** | epaint_default_fonts |
| NCSA (LLVM/DXC) | Copyright, Bedingungen und Haftungsausschluss in die Doku; kein Werben mit den Namen | `dxcompiler.dll` |
| AOMedia Patent License 1.0 | Lizenztext in Doku oder rechtliche Hinweise; Defensivklausel | rav1e |

Fazit: Eine einzige Datei `THIRD-PARTY-NOTICES.html` neben der exe und im „Über“-Dialog deckt alles ab.

---

## 4. DX12-Shaderkompiler: DXC oder FXC

Vulkan ist der Hauptweg, DX12 nur der Rückfall. Beide Compiler sind lizenzrechtlich in Ordnung.

| | FXC (`d3dcompiler_47.dll`) | DXC (`dxcompiler.dll`) |
|---|---|---|
| Herkunft | Teil von Windows seit 8.1 (System32) | GitHub-Release oder NuGet `Microsoft.Direct3D.DXC` |
| Mitliefern? | **nein** | ja, eine DLL neben die exe |
| Lizenz | Windows | NCSA (LLVM) für alle Dateien außer `d3d12shader.h` (MIT) und `dxil.dll` (LICENSE-MS) |
| Pflichten | keine | `LICENSE-LLVM.txt` und ThirdPartyNotices beilegen (miniz, Henry Spencer regex, ConvertUTF u. a.) |
| `dxil.dll` | – | **Nicht nötig**: Seit DXC 1.8.2502 (Feb. 2025) ist der Validator-Hash Open Source, und signierte Shader entstehen ohne `dxil.dll`. Seit 1.8.2505 nutzt DXC immer den internen Validator. wgpu 30 lädt nur `dxcompiler.dll` (geprüft im Quellcode von wgpu-hal) |
| Technik | alt, langsam, nur bis Shader Model 5.1 | schnell, SM 6.x. wgpu verlangt mindestens v1.8.2502 und WDDM 2.1 |

**Verhalten von wgpu 30:** Standard ist `Dx12Compiler::Auto`. wgpu nimmt statisches DXC, falls einkompiliert, sonst eine `dxcompiler.dll` aus dem Suchpfad (der exe-Ordner kommt zuerst), sonst FXC. Wer keine DLL beilegt, bekommt also automatisch FXC, ganz ohne Pflichten.

**Empfehlung:** Zuerst ohne DLL arbeiten (FXC). `dxcompiler.dll` erst beilegen, wenn K10 zeigt, dass FXC zu langsam ist oder Funktionen fehlen. Dann wird DXC ≥ 1.8.2502 aus dem offiziellen Release genommen, **ohne** `dxil.dll`, und Lizenz plus ThirdPartyNotices kommen in die Notices. Das Feature `static-dxc` wird nicht verwendet.

---

## 5. Vulkan

- Den Vulkan-Loader `vulkan-1.dll` installiert der Grafiktreiber. Laut LunarG wird er „mit dem Treiberpaket des Herstellers“ ausgeliefert. `ash` lädt ihn zur Laufzeit per `libloading` (Feature `loaded`, Pfad `vulkan-1.dll`).
- **Wir liefern nichts mit** und haben deshalb keine Pflichten aus der Loader-Lizenz (Apache-2.0, Khronos).
- Die Vulkan-Header (vk.xml) stecken in ash bereits als generierter Rust-Code. Es gilt nur ash' Lizenz (MIT OR Apache-2.0).
- Vulkan SDK und Validation Layers sind reine Entwicklerwerkzeuge.

---

## 6. Videoexport ohne Gebühren

### 6.1 Wer zahlt Codec-Patentgebühren?

Patentpools kassieren pro **Produkt, das einen Encoder oder Decoder enthält**, bei Streaming außerdem pro Dienst oder Titel. Wer den Codec **nicht selbst mitliefert**, sondern die Version des Betriebssystems oder der Hardware aufruft, verbreitet kein lizenzpflichtiges Encoder-Produkt:

- **Windows:** Der Via-LA-AVC-Pool rechnet Codecs, die beim Verkauf in ein PC-Betriebssystem eingebaut sind, als PC-Produkt des Betriebssystem-Herstellers ab. Die Windows-11-Lizenzbedingungen enthalten den AVC-Hinweis „licensed … for the personal use of a consumer or other uses in which it does not receive remuneration“.
- **Präzedenzfall Firefox:** Mozilla nutzt unter Windows bewusst die Media-Foundation-Decoder für H.264, damit die Patentlast beim Betriebssystem- bzw. Hardwarehersteller bleibt und nicht bei Mozilla (Mozilla-Bugs 799315 und 1737116).
- **Grenze:** Die GPU-Hersteller **garantieren nichts**. Die Lizenz des NVIDIA Video Codec SDK sagt ausdrücklich, dass NVIDIA keine Patentrechte an den Codecs einräumt. Wir verbreiten trotzdem keinen Encoder, denn der Hardware-MFT kommt mit dem Treiber. Das Restrisiko ist sehr klein: Bekannte Klagen richten sich gegen Streamingdienste und Gerätehersteller (Broadcom gegen Netflix, Nokia gegen Amazon/HP), nicht gegen Anwendungen, die Systemcodecs aufrufen. **(Unsicher, keine Garantie.)**

### 6.2 H.264/AVC

- **Verfügbar:** Der Software-Encoder von Microsoft (`mfh264enc.dll`) ist in jedem Windows 10/11 enthalten, außer in N-Editionen ohne Media Feature Pack. Dazu kommen die Hardware-MFTs der Treiber. Ist ein zertifizierter Hardware-Encoder vorhanden, nutzt Media Foundation ihn bevorzugt.
- **Gebühren für uns:** keine, solange wir nur Media Foundation aufrufen.
- **Gebühren für Nutzer-Videos:** Via LA (früher MPEG LA) erhebt seit 2010 dauerhaft keine Gebühren für „Internet Broadcast AVC Video“, das für Endnutzer kostenlos ist (YouTube und Ähnliches). Gebührenpflichtig sind nur Bezahl-Inhalte über Abo oder pro Titel. Titel bis 12 Minuten sind auch dort frei. Das betrifft den Nutzer, nicht uns. Ein Satz in der Hilfe genügt.
- **Selbst einbauen (openh264 aus Quellen, x264): vermeiden.** Dann wären wir Lizenznehmer. Der Pool hat zwar eine Freimenge von 100 000 Einheiten pro Jahr, verlangt aber trotzdem einen Lizenzvertrag.

### 6.3 HEVC/H.265

- Es gibt mehrere Pools (Access Advance, Via LA) und zusätzlich Einzelrechteinhaber. Das ist unübersichtlich, aber über Betriebssystem oder Hardware bleibt es ebenfalls nicht unser Problem.
- **Verfügbarkeit:** Den Software-HEVC-Encoder von Microsoft gibt es nur mit der Store-Erweiterung „HEVC Video Extensions“ (0,99 USD). Ohne sie bleiben nur die Hardware-MFTs der Treiber. Auch das **Abspielen** von HEVC braucht unter Windows diese Erweiterung, darum taugt HEVC schlecht zum Weitergeben.
- **Empfehlung:** optional anbieten, wenn ein Hardware-MFT da ist, aber nie als Standard.

### 6.4 AV1

- **Lizenz:** Die AOMedia Patent License 1.0 ist gebührenfrei. Bedingungen: Wer selbst eine AV1-Implementierung verbreitet, legt den Lizenztext in die Doku (1.2.1b), und die Lizenz erlischt bei eigenen AV1-Patentklagen (1.3). Text liegt im Crate `rav1e` als `PATENTS`.
- **Sisvel-AV1-Pool (seit 2019):** Lizenzen pro **Endgerät**: 0,32 € für Geräte mit Anzeige, 0,11 € für Geräte ohne. Chips und Komponenten sind nicht erfasst. Für **Inhalte** will Sisvel nichts verlangen. 2019 schloss Sisvel nicht aus, später auch Software einzubeziehen. Nach eigenen Angaben ist heute rund die Hälfte des AV1-Gerätemarkts lizenziert (Stand Juli 2025).
- **Access Advance „Video Distribution Pool“ (seit 2025) und Avanci Video:** Sie zielen auf **Streamingdienste** (HEVC, VVC, AV1, VP9). Das betrifft weder uns noch Nutzer, die Videos privat hochladen.
- **Praktisches Risiko für eine kleine Desktop-App:** gering. Über einen Hardware-Encoder ist es wie bei H.264. Mit `rav1e` greift die AOM-Lizenz. Sisvel zielt auf Gerätehersteller. **(Unsicher: Sisvel könnte das Programm ausweiten.)**
- **Verfügbarkeit:** AV1-Hardware-Encoder gibt es ab NVIDIA RTX 40, AMD RX 7000 und Intel Arc. Angesprochen werden sie über einen Treiber-MFT, falls der Hersteller einen registriert, oder ab Windows 11 24H2 über D3D12 Video Encode. Das ist je nach Gerät unterschiedlich: Ein Nutzerbericht zeigt eine Intel-GPU, deren AV1-Encoder nicht in Media Foundation auftaucht. **Auf dem Testrechner gibt es keinen** (siehe 6.7). Der Software-Weg wäre `rav1e`: reines Rust, langsam, für Offline-Export aber brauchbar. Für Assembler-Beschleunigung braucht der Build `nasm`, ein reines Entwicklerwerkzeug.

### 6.5 `ffmpeg.exe` vom Nutzer

- Wir **liefern ffmpeg nicht mit und laden es nicht herunter**. Der Nutzer gibt den Pfad zu seiner eigenen `ffmpeg.exe` an. Wir schreiben Rohbilder (etwa Y4M oder rgb24) in dessen stdin und übergeben Kommandozeilen-Argumente.
- Laut GNU-FAQ sind „pipes, sockets and command-line arguments“ Kommunikationswege zwischen **getrennten Programmen**. Selbst bei einem GPL-Build entsteht also kein kombiniertes Werk. Da wir ffmpeg ohnehin nicht verbreiten, entstehen für uns **keine Pflichten** aus LGPL oder GPL.
- Die FFmpeg-Seite „Legal“ gewährt keine Patentlizenz. Welche Codecs der Nutzer mit seinem ffmpeg nutzt, ist seine Sache. Wir liefern nur Vorlagen für Kommandozeilen.
- **Bedingungen:** kein Bündeln im Installer, kein automatischer Download durch uns, und die Anleitung verlinkt nur auf ffmpeg.org.

### 6.6 PNG und EXR

- **PNG** wurde als patentfreier GIF-Nachfolger entworfen (W3C und ISO/IEC 15948). Die Crates `png` und `fdeflate` stehen unter MIT/Apache. Es gibt keine Bedenken. Eine PNG-Bildfolge ist immer der verlustfreie Grundweg.
- **EXR:** Das Format OpenEXR steht unter BSD-3-Clause (ASWF), das Crate `exr` ebenfalls. Patentprobleme sind nicht bekannt.
- **Container:** MP4 schreibt der Media-Foundation-Sink-Writer, also das Betriebssystem. Für eigene AV1-Dateien (rav1e) eignet sich WebM/Matroska (offen) oder IVF.
- **Audio:** keines geplant, deshalb stellt sich die AAC-Frage nicht.

### 6.7 Was auf dem Testrechner registriert ist

Ausgelesen aus `HKLM\SOFTWARE\Classes\MediaFoundation\Transforms` (Windows 10 Enterprise 19045, NVIDIA-Treiber 32.0.15.6094, AMD 31.0.21925.1001):

| Encoder-MFT | Codec | Herkunft |
|---|---|---|
| H264 Encoder MFT | H.264 | Microsoft (Software, Windows) |
| NVIDIA H.264 Encoder MFT | H.264 | RTX 3060 (NVENC) |
| NVIDIA HEVC Encoder MFT | HEVC | RTX 3060 (NVENC) |
| AMDh264Encoder | H.264 | Radeon Vega (VCN) |
| AMDh265Encoder | HEVC | Radeon Vega (VCN) |
| – | AV1 | **keiner** (Ampere und Vega haben keinen AV1-Encoder) |
| – | HEVC Software | keiner (HEVC Video Extensions nicht installiert) |

### 6.8 Empfohlener Weg

| Rang | Weg | Lizenz und Patente für uns | Wann |
|---|---|---|---|
| 1 | **PNG-Bildfolge** (verlustfrei) | keine | V1, immer |
| 2 | **H.264 über Media Foundation** (Sink Writer → MP4, Hardware-MFT bevorzugt, sonst Microsoft-Software-MFT) | keine Gebühr, nichts mitgeliefert | V1, Standard |
| 3 | **Eigenes `ffmpeg.exe`** über Pipe (Expertenoption, beliebige Codecs) | keine | V1 oder V1.x |
| 4 | HEVC über Hardware-MFT, falls vorhanden | keine Gebühr; Abspielbarkeit beim Empfänger eingeschränkt | optional |
| 5 | AV1 über Hardware-MFT (RTX 40+, RX 7000+, Arc, Win 11) | keine Gebühr | später |
| 6 | AV1 über `rav1e` (Software) | BSD-2 + AOM-Patentlizenz beilegen | später, wenn AV1 ohne Hardware gewünscht |

Offen für K11: Schafft der Microsoft-Software-MFT 4K in H.264 bei passendem Level, und wie verhalten sich NVENC- und AMF-MFT bei 1440p/4K?

---

## 7. Schriften und Icons

### 7.1 Was egui 0.38 mit `default_fonts` einbettet (aus den Crate-Dateien geprüft)

| Datei | Schrift | Lizenz | Copyright (aus der Schriftdatei) | aktiv |
|---|---|---|---|---|
| `Ubuntu-Light.ttf` | Ubuntu Light (Text) | Ubuntu Font Licence 1.0 | „Copyright 2011 Canonical Ltd.“; „Ubuntu“ ist eine Marke | immer |
| `Hack-Regular.ttf` | Hack (Monospace) | MIT (Source Foundry) + Bitstream-Vera-Lizenz + Public Domain (DejaVu-Anteile) | „© 2018 Source Foundry Authors / © 2003 Bitstream, Inc.“ | immer |
| `egui-icons.ttf` | 5 Logos (Android, Apple, GitHub, git, Windows) | MIT (emoji-icon-font, © 2014 John Slegers) | – | immer |
| `NotoEmoji-Regular.ttf`, `emoji-icon-font.ttf` | Emoji | OFL-1.1 (© 2013 Google) bzw. MIT | – | nur mit Feature `monochrome_emoji_fonts` |

**Pflichten:** Copyright-Zeilen und Lizenztexte beilegen (UFL, Bitstream Vera, MIT, ggf. OFL). Die Schriften nicht einzeln verkaufen. Wer sie ändert, etwa durch Subsetting, muss sie umbenennen (Regeln von UFL und Bitstream: „Bitstream“ und „Vera“ dürfen dann nicht im Namen stehen). Das Programm selbst bleibt unberührt, auch beim Verkauf.

**R4-Einordnung:** OFL und UFL sind „Copyleft nur für die Schrift“. Abgeleitete Schriften müssen unter derselben Lizenz bleiben, die Software, die sie nutzt, aber nicht. Das widerspricht R4 nicht, solange wir die Schriften nicht verändert weitergeben. **Der Projektinhaber sollte das bestätigen.** In der deny.toml ist es deshalb als eng begrenzte Ausnahme nur für `epaint_default_fonts` eingetragen.

### 7.2 Optionen, die einfachste zuerst

1. **egui-Standardschriften behalten** und die Hinweise aus 8.3 beilegen. Kein Aufwand, sieht wie jede egui-App aus.
2. **Windows-Systemschrift (Segoe UI) zur Laufzeit laden**, etwa über das eframe-Feature `system_fonts` (fontique, MIT/Apache) oder `egui::FontDefinitions` aus `C:\Windows\Fonts`. Damit wird keine Schrift verbreitet und es gibt keine Pflichten. Achtung: Segoe UI darf **nicht** mitgeliefert werden. Sie bleibt nur auf dem System.
3. **Eigene Schrift einbetten:** Inter oder Noto Sans (beide OFL-1.1), Hack für Zahlen. Die Pflichten sind dieselben wie bei Option 1.

**Icons:** egui-phosphor (MIT OR Apache-2.0, die Phosphor-Icons selbst stehen unter MIT) oder Material Symbols über `egui_material_icons`. Das Crate ist MIT, die Schrift Apache-2.0, im Crate aber nicht deklariert. Bei beiden muss der Font-Hinweis **von Hand** in die Notices. Eigene SVG-Icons machen am wenigsten Arbeit mit Lizenzen.

---

## 8. Werkzeuge: cargo-deny und cargo-about

Installation (reine Entwicklerwerkzeuge, getestet 2026-12-03):

```text
cargo install cargo-deny  --locked          # 0.22.3
cargo install cargo-about --locked --features cli   # 0.9.3; ohne "--features cli" entsteht keine exe!
```

### 8.1 `deny.toml` für R4 (gegen alle drei Probebäume getestet)

Ergebnis: „bans ok, licenses ok, sources ok“ für den vollen Baum, die Minimal- und die eframe-Variante. Gegenproben: `dirs` (MPL-2.0 über `option-ext`) wurde abgelehnt, `openh264` per Bann ebenfalls.

```toml
# deny.toml – Lizenzregel R4 (siehe docs/messungen/k4-lizenzen.md)
# Prüfen mit:  cargo deny check licenses bans sources

[graph]
targets = ["x86_64-pc-windows-msvc"]   # nur was unter Windows wirklich gebaut wird

[licenses]
version = 2
confidence-threshold = 0.93
include-dev = false                    # dev-dependencies werden nicht ausgeliefert (R4)
unused-allowed-license = "allow"       # Liste darf breiter sein als der aktuelle Baum
# Alles, was hier fehlt, ist verboten: GPL, LGPL, AGPL, MPL, EPL, EUPL, CDDL, OSL,
# CC-BY-SA, SSPL, BUSL, "Commons Clause", proprietär, ohne Lizenzangabe ...
allow = [
    "MIT",
    "MIT-0",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "Zlib",
    "0BSD",
    "BSL-1.0",
    "Unicode-3.0",
    "Unicode-DFS-2016",
]
exceptions = [
    # egui-Standardschriften (Ubuntu Light, Hack, egui-icons; Noto Emoji nur mit Feature
    # monochrome_emoji_fonts). Font-Lizenzen binden nur die Schriftdatei -> nur hier erlaubt.
    { crate = "epaint_default_fonts", allow = ["OFL-1.1", "Ubuntu-font-1.0"] },
]

[licenses.private]
ignore = true                          # eigene Crates mit publish = false nicht prüfen

[bans]
multiple-versions = "allow"
# Lizenz ok, aber Patent-/Copyleft-Falle: eigener H.264/HEVC-Encoder oder FFmpeg im Programm
deny = [
    { crate = "openh264", reason = "selbst gebauter H.264-Encoder: AVC-Patentlizenz waere unsere Pflicht (K4)" },
    { crate = "openh264-sys2", reason = "siehe openh264" },
    { crate = "ffmpeg-sys-next", reason = "FFmpeg linken: LGPL/GPL + Codec-Patente; nur externes ffmpeg.exe (K4)" },
    { crate = "ffmpeg-next", reason = "siehe ffmpeg-sys-next" },
    { crate = "x264", reason = "GPL-2.0 + H.264-Patente" },
    { crate = "mach-dxcompiler-rs", reason = "static-dxc: Metadaten MIT, Binaerdatei ist NCSA-DXC, Download beim Build (K4)" },
]

[sources]
unknown-registry = "deny"
unknown-git = "deny"
```

Bewusst **nicht** in `allow`:
- **CC0-1.0:** keine Patentgewährung. Kommt nur als ODER-Alternative vor.
- **MPL-2.0:** Datei-Copyleft.
- **OFL und UFL global:** nur als Ausnahme für das Font-Crate.

Neue Lizenzen kommen nur nach Prüfung und mit Eintrag in diesem Dokument dazu.

### 8.2 `about.toml` und Vorlage (getestet, erzeugt 54 Lizenzabschnitte für 209 Crates)

```toml
# about.toml – erzeugt THIRD-PARTY-NOTICES aus dem Abhängigkeitsbaum
accepted = [   # Reihenfolge = Vorrang bei "A OR B"; Apache-2.0 zuerst wegen Patentklausel
    "Apache-2.0", "MIT", "BSD-3-Clause", "BSD-2-Clause", "ISC", "Zlib",
    "BSL-1.0", "Unicode-3.0", "Unicode-DFS-2016", "MIT-0", "0BSD",
    "Apache-2.0 WITH LLVM-exception", "OFL-1.1", "Ubuntu-font-1.0",
]
targets = ["x86_64-pc-windows-msvc"]
ignore-build-dependencies = true
ignore-dev-dependencies = true
private = { ignore = true }       # eigenes Crate nicht auflisten
```

`about.hbs` (minimal):

```handlebars
<!DOCTYPE html>
<html lang="de"><head><meta charset="utf-8"><title>Third-Party Notices</title></head>
<body>
<h1>Third-Party Notices</h1>
<p>Dieses Programm enthält Software Dritter. Die folgenden Lizenzen und Hinweise gelten für diese Teile.</p>
<ul>{{#each overview}}<li><a href="#{{id}}">{{name}}</a> ({{count}})</li>{{/each}}</ul>
{{#each licenses}}
<h3 id="{{id}}">{{name}}</h3>
<ul>{{#each used_by}}<li><a href="{{#if crate.repository}}{{crate.repository}}{{else}}https://crates.io/crates/{{crate.name}}{{/if}}">{{crate.name}} {{crate.version}}</a></li>{{/each}}</ul>
<pre>{{text}}</pre>
{{/each}}
</body></html>
```

Aufruf: `cargo about generate about.hbs -o THIRD-PARTY-NOTICES.html`. **Mit Netz ausführen.** Einige Crates, etwa egui oder accesskit, packen keine Lizenzdatei ins Crate. cargo-about holt sie dann aus dem Repository. Offline nimmt es Standardtexte ohne Copyright-Zeile.

### 8.3 Was cargo-about nicht findet

Geprüft im erzeugten HTML. Diese Abschnitte gehören von Hand in eine Datei `docs/lizenzen/zusatz-hinweise.md` (anlegen, sobald es das App-Crate gibt) und werden an die Notices angehängt:

| # | Was | Woher | Nur wenn |
|---|---|---|---|
| 1 | Rust-Standardbibliothek: MIT OR Apache-2.0, © The Rust Project Developers | `COPYRIGHT` und `LICENSE-*` aus rust-lang/rust | immer |
| 2 | egui-Schriften: Copyright-Zeilen (Canonical, Source Foundry/Bitstream, John Slegers) + `Hack-Regular.txt` (MIT + Bitstream Vera) + `emoji-icon-font-mit-license.txt`. Der UFL-Text selbst wird erfasst | `epaint_default_fonts/fonts/` | `default_fonts` |
| 3 | `dashu-int/NOTICE.md`: MIT-Hinweis von ibig (© 2020 Tomek Czajka) | Crate-Quellen | dashu genutzt |
| 4 | AOMedia Patent License 1.0 (`rav1e/PATENTS`) | Crate-Quellen | rav1e genutzt |
| 5 | DXC: `LICENSE-LLVM.txt` + ThirdPartyNotices | DXC-Release | `dxcompiler.dll` beigelegt |
| 6 | Icon-Fonts: Phosphor (MIT) bzw. Material Symbols (Apache-2.0) | Projekt-Websites | Icon-Crate genutzt |

Prüfskript vor jedem Release. Es findet `NOTICE`-, `PATENTS`- und Third-Party-Dateien im ganzen Baum. Stand heute meldet es: `dashu-int` (NOTICE.md), `rav1e` (PATENTS), `simd_helpers` (nur Erklärung, keine Pflicht) und `cfg_aliases` (nur Build, nicht ausgeliefert).

```python
# notice_scan.py – im Projektordner mit "py -I notice_scan.py" ausführen
import json, os, re, subprocess
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"]))
pat = re.compile(r"NOTICE|PATENTS|THIRD.?PARTY", re.I)
for p in meta["packages"]:
    d = os.path.dirname(p["manifest_path"])
    for root, dirs, files in os.walk(d):
        dirs[:] = [x for x in dirs if x not in ("target", ".git", "tests")]
        for f in files:
            if pat.search(f):
                print(p["name"], p["version"], os.path.relpath(os.path.join(root, f), d))
```

### 8.4 Ablauf für die Namensnennung

1. **Ab dem ersten App-Crate** liegen `deny.toml`, `about.toml` und `about.hbs` im Repo-Wurzelordner.
2. **Bei jeder neuen Abhängigkeit und vor jedem Commit, der `Cargo.lock` ändert:** `cargo deny check licenses bans sources`. Schlägt die Prüfung fehl, kommt die Abhängigkeit nicht ins Projekt, oder sie wird hier geprüft und dokumentiert.
3. **Beim Release:**
   1. `cargo about generate about.hbs -o dist/THIRD-PARTY-NOTICES.html` ausführen.
   2. Die Zusatzhinweise aus 8.3 anhängen.
   3. `notice_scan.py` laufen lassen und neue Funde einarbeiten.
4. **Ausliefern:** `THIRD-PARTY-NOTICES.html` liegt neben der exe im ZIP oder Installer. Im „Über“-Dialog öffnet der Knopf „Lizenzen Dritter“ die Datei. Alternativ wird sie per `include_str!` eingebettet und in einem egui-Fenster angezeigt.
5. Ändern wir den Quellcode eines Apache-Crates (Fork oder Patch), kennzeichnen wir die geänderten Dateien (Apache-2.0 §4b).

### 8.5 Empfohlene Feature-Auswahl

Weniger Crates bedeuten weniger Lizenzen und weniger Notices. Die Auswahl wurde aufgelöst und mit cargo-deny geprüft.

```toml
wgpu       = { version = "30",   default-features = false, features = ["std", "parking_lot", "vulkan", "dx12", "wgsl"] }  # ohne gles/metal/webgpu
egui       = { version = "0.38", features = ["default_fonts"] }      # oder ohne, siehe 7.2
egui-wgpu  = { version = "0.38", default-features = false, features = ["winit"] }
egui-winit = { version = "0.38", default-features = false, features = ["clipboard", "accesskit"] }  # ohne "links" (url/idna/ICU)
png        = "0.18"                                                 # statt image mit allen Formaten
image      = { version = "0.25", default-features = false, features = ["png"] }  # nur falls image nötig: sonst rav1e, gif, webp …
windows    = { version = "0.62", features = ["Win32_Media_MediaFoundation", "Win32_System_Com"] }
```

---

## 9. Clean Room

### 9.1 Rechtlicher Rahmen (kurz)

- **Urheberrecht schützt Ausdruck, nicht Ideen.** EU-Richtlinie 2009/24/EG Art. 1 Abs. 2 und § 69a Abs. 2 UrhG: „Ideen und Grundsätze“, die einem Programm zugrunde liegen, sind nicht geschützt. Nach dem EuGH-Urteil C-406/10 (SAS Institute, 2012) gilt das auch für Funktionalität, Programmiersprache und Dateiformate.
- **Geschützt** sind Quellcode, Shader und Kernel, auch ihre Struktur, sofern schöpferisch. Eine **Übersetzung in eine andere Sprache** gilt als Bearbeitung (§ 69c Nr. 2 UrhG). Fraktaler-3-C++ nach Rust zu portieren, würde also AGPL auslösen.
- Perturbation, Rebasing, BLA, floatexp, Newton-Zoom und Exp-Map sind **veröffentlichte Mathematik**. Selbst umgesetzt, sind sie frei nutzbar.

### 9.2 Befund: Die Vorgänger-Analyse ist „schmutzig“

Für die frühe Vorgänger-Analyse (nicht veröffentlicht) wurde der eingebettete **AGPL-Quellcode von Fraktaler 3 entpackt und gelesen**. Das Dokument nennt Dateinamen, Bezeichner, Shader-Funktionen und Datenaufbau. Es enthält keine Code-Auszüge. Inhaltlich bewegt es sich auf der Ebene von Ideen, die rechtlich frei sind. Die Herkunft ist aber AGPL-Code. Der entpackte Quellcode liegt nicht mehr im Arbeitsordner (geprüft).

**Folgen:**
1. Das Dokument oben als „aus AGPL-Quellcode abgeleitet, kein Bauplan“ kennzeichnen.
2. Für die Umsetzung nur **öffentliche Primärquellen** nutzen:
   - K. I. Martin 2013 (SuperFractalThing, Perturbation und Series Approximation)
   - Pauldelbrot 2014 (Glitch-Kriterium)
   - Zhuoran 2021 (fractalforums: Rebasing, BLA)
   - mathr-Blog „Deep zoom theory and practice“ (2021)
   - fractalshades-Dokumentation und -Code (MIT, Übernahme mit Namensnennung erlaubt)
3. **Keine F3-Bezeichner und keine F3-Struktur übernehmen.** Eigene Opcode-Namen, eigene Modulaufteilung, eigene Shader-Schnittstelle. Dateiformate lesen (etwa F3-TOML-Parameter) ist erlaubt, aber nur nach Beispieldateien und Handbuch, nicht nach dem Parser-Code.
4. Eine KI-Sitzung oder Person, die F3-Code gelesen hat, schreibt nicht den entsprechenden Kernteil. Für KI-Agenten heißt das: neue Sitzung ohne diesen Kontext.

### 9.3 Regeln für die weitere Arbeit

1. **Kein Blick in den Code von GPL- oder AGPL-Projekten:** Fraktaler 3, FractalShark, Imagina, Kalles Fraktaler 2+ (AGPL-Fork) und zoomasm. Das gilt auch für GitHub-Ansichten, Diffs, Code in Issues, Shader und Kernel. `--export-source` wird nicht mehr benutzt.
2. **Erlaubt:**
   - Papers, Forenbeiträge und Blogtexte (Prosa und Formeln)
   - Handbücher und Screenshots
   - Bild- und Zahlenvergleiche als Blackbox-Tests
   - freizügig lizenzierter Code (MIT/Apache/BSD) mit Namensnennung
3. **Herkunft festhalten:** Jedes Kernmodul (Bignum, Referenzorbit, BLA, Rebasing, Newton, Exp-Map) bekommt eine kurze Herleitung unter `docs/herleitung/` mit Quellenliste (Link, Datum) und eigener Mathematik. Kleine Commits mit Tests machen die unabhängige Entwicklung im Git-Verlauf nachvollziehbar.
4. **KI-Assistenten** fragen nach der Herleitung aus der Mathematik, nie „wie macht es Fraktaler 3 / Imagina“. Erzeugter Code, der auffällig nach einem bekannten GPL-Projekt aussieht (Namen, Kommentare, Struktur), wird verworfen.
5. **Lücken ohne öffentliche Beschreibung** (etwa die LA-Schnitt- und Merge-Regeln aus Imagina, siehe K5) werden selbst hergeleitet oder weggelassen, nie aus Code „abgeschaut“.
6. Code-Schnipsel in Blogposts haben eine eigene Lizenz. Ohne klare freizügige Lizenz übernehmen wir nur die Formel und schreiben den Code selbst.

### 9.4 Patente auf die Algorithmen

- **Rechtslage:**
  - **EU:** Mathematische Methoden „als solche“ sind nicht patentierbar (Art. 52 Abs. 2a und 3 EPÜ). Computerimplementierte Erfindungen mit technischem Effekt sind es schon.
  - **USA:** Abstrakte Ideen sind nach *Alice v. CLS Bank* (2014) ausgeschlossen. Konkrete Implementierungen können trotzdem patentiert sein.
- **Kurzrecherche** (Websuche und Google Patents, nicht erschöpfend): **kein Patent** auf Perturbation, Series Approximation, BLA oder Rebasing gefunden. Alle Verfahren sind seit 2013/2014/2021 öffentlich in Foren und Papers beschrieben. Das ist neuheitsschädlicher Stand der Technik gegen spätere Anmeldungen.
- **Gefunden:** **US 7,805,481** und **US 8,484,264** (Michael T. Everest, Priorität 2006-01-19): „Exploitation of topological categorization of chaotic and fractal functions, including field line calculations“. Es geht um Feldlinien und Potentiallinien bei Mandelbrot und Julia. Nur USA. Laut Google Patents laufen sie voraussichtlich 2029-05-20 bzw. 2027-01-03 aus. **Die Ansprüche wurden nicht geprüft.** Relevant ist das nur, falls wir Feldlinien-Färbung bauen **und** vor 2029 in den USA verkaufen. Feldlinien und Winkelzerlegung sind seit Peitgen/Richter (1986) und Fractint (1990er) veröffentlicht.

---

## 10. Offene Unsicherheiten

| # | Punkt | Einschätzung | Nächster Schritt |
|---|---|---|---|
| U1 | Keine Rechtsberatung | Bestandsaufnahme nach öffentlichen Quellen | vor kommerziellem Verkauf Abschnitte 6 und 9 anwaltlich prüfen lassen |
| U2 | Codec-Patente über Betriebssystem- und GPU-Encoder | gängige Praxis (Firefox), sehr geringes Risiko, keine Garantie; GPU-Hersteller schließen Patentgewähr in ihren SDKs aus | H.264 über Media Foundation als Standard; keine eigenen Encoder |
| U3 | Sisvel könnte AV1-Lizenzen auf Software ausweiten | 2019 nicht ausgeschlossen, heute nur Geräte | AV1 erst später; Lage vor einem AV1-Release erneut prüfen |
| U4 | Font-Lizenzen (OFL/UFL) als „Copyleft nur für die Schrift“ | widerspricht R4 nach dieser Auslegung nicht | **Projektinhaber bestätigt**, sonst Systemschrift (7.2, Option 2) |
| U5 | DXC ohne `dxil.dll` in der Praxis | laut Release-Notes 1.8.2502 und wgpu-30-Quellcode ja | in K10 auf RTX 3060 und Vega testen |
| U6 | Crate-Metadaten können unvollständig sein (Beispiele: Hack/Bitstream in epaint_default_fonts, Font in egui_material_icons, NCSA-Binärdatei in mach-dxcompiler-rs) | cargo-deny sieht nur die Metadaten | `notice_scan.py` und Sichtprüfung gebündelter Binärdateien und Schriften bei neuen Abhängigkeiten |
| U7 | MSVC-Lizenz, falls aus dem Hobbyprojekt eine Firma wird | VS Community und Build Tools sind für Einzelentwickler frei, auch für Bezahl-Apps. In Organisationen nur bis 5 Nutzer, Großunternehmen ausgeschlossen | dann VS-Lizenz kaufen (verstößt gegen R4) oder auf `x86_64-pc-windows-gnullvm` (LLVM-MinGW, frei) wechseln |
| U8 | Everest-Patente (Feldlinien, USA) | Ansprüche ungeprüft; laufen 2027/2029 aus | Feldlinien-Färbung erst nach 2029 oder nach Anspruchsprüfung, falls US-Verkauf |
| U9 | Clean-Room-Status der Vorgänger-Analyse | Inhalt ideenhaft, Herkunft AGPL-Code | Projektinhaber entscheidet über Kennzeichnung bzw. Umschreiben aus Primärquellen |
| U10 | HEVC- und AV1-MFTs auf fremden Rechnern | stark abhängig von Treiber, Windows-Version und Store-Erweiterung | Encoder zur Laufzeit per `MFTEnumEx` ermitteln, H.264 als sicheren Rückfall |
| U11 | Patentrecherche nicht erschöpfend | Google Patents war nur eingeschränkt abrufbar | bei Bedarf professionelle Freedom-to-Operate-Recherche |

---

## 11. Quellen

**Crates und Repositories** (Lizenzen aus `cargo metadata`, Stand 2026-12-03)
- wgpu, naga: <https://github.com/gfx-rs/wgpu> · ash: <https://github.com/ash-rs/ash> · gpu-allocator: <https://github.com/Traverse-Research/gpu-allocator> · windows-rs: <https://github.com/microsoft/windows-rs> · libloading: <https://github.com/nagisa/rust_libloading>
- egui, eframe, epaint_default_fonts: <https://github.com/emilk/egui> · winit, dpi: <https://github.com/rust-windowing/winit> · raw-window-handle: <https://github.com/rust-windowing/raw-window-handle> · self_cell: <https://github.com/Voultapher/self_cell> · arboard: <https://github.com/1Password/arboard> · clipboard-win: <https://github.com/DoumanAsh/clipboard-win> · vello: <https://github.com/linebender/vello> · fontations (skrifa): <https://github.com/googlefonts/fontations> · harfrust: <https://github.com/harfbuzz/harfrust>
- dashu: <https://github.com/cmpute/dashu> · rayon: <https://github.com/rayon-rs/rayon> · fearless_simd: <https://github.com/linebender/fearless_simd> · pulp: <https://github.com/sarah-quinones/pulp> · png: <https://github.com/image-rs/image-png> · image: <https://github.com/image-rs/image> · exr: <https://github.com/johannesvollmer/exrs> · serde: <https://github.com/serde-rs/serde> · toml: <https://github.com/toml-rs/toml> · bytemuck: <https://github.com/Lokathor/bytemuck> · pollster: <https://github.com/zesterer/pollster> · rav1e: <https://github.com/xiph/rav1e>
- egui-phosphor: <https://github.com/amPerl/egui-phosphor> · egui_material_icons: <https://github.com/lucasmerlin/hello_egui> · fractalshades (MIT): <https://github.com/GBillotey/Fractalshades>
- mach-dxcompiler-rs: <https://lib.rs/crates/mach-dxcompiler-rs>

**DXC, FXC, Vulkan, MSVC**
- DXC-Lizenz (NCSA + Third Party): <https://github.com/microsoft/DirectXShaderCompiler/blob/main/LICENSE.TXT>
- DXC-Releases (1.8.2502: Validator-Hash Open Source, `dxil.dll` nicht mehr nötig; 1.8.2505: interner Validator): <https://github.com/microsoft/DirectXShaderCompiler/releases> · <https://github.com/microsoft/DirectXShaderCompiler/releases/tag/v1.8.2505>
- Lizenzzuordnung im NuGet-Paket: <https://www.nuget.org/packages/Microsoft.Direct3D.DXC>
- Microsoft-Blog zum Validator-Hash: <https://devblogs.microsoft.com/directx/open-sourcing-dxil-validator-hash/> · Hash-Bypass Agility SDK 1.615: <https://devblogs.microsoft.com/directx/agility-sdk-1-716-0-preview-1-615-retail-shader-hash-bypass/>
- FXC/D3DCompile #47 als Teil von Windows: <https://walbourn.github.io/hlsl-fxc-and-d3dcompile>
- Vulkan-Loader kommt mit dem Treiber: <https://vulkan.lunarg.com/doc/view/latest/windows/getting_started.html> · Loader-Repository: <https://github.com/KhronosGroup/Vulkan-Loader>
- VC++-Weitergabe: <https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files> · VS Community: <https://visualstudio.microsoft.com/vs/community/> · Build-Tools-Lizenz: <https://devblogs.microsoft.com/cppblog/updates-to-visual-studio-build-tools-license-for-c-and-cpp-open-source-projects/>

**Video und Codec-Patente**
- Media Foundation H.264-Encoder: <https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder> · H.265-Encoder: <https://learn.microsoft.com/en-us/windows/win32/medfound/h-265---hevc-video-encoder>
- D3D12 Video Encode (AV1 ab Windows 11 24H2): <https://learn.microsoft.com/windows-hardware/drivers/display/video-encoding-d3d12-av1>
- HEVC Video Extensions (Store): <https://apps.microsoft.com/detail/9NMZLZ57R3T7>
- Via LA AVC/H.264: <https://via-la.com/licensing-programs/avc-h-264/>
- MPEG LA 2010, freies Internet-Video: <https://us.design-reuse.com/news/24238/internet-broadcast-avc-video.html>
- Windows-Lizenzbedingungen mit AVC-Hinweis: <https://support.microsoft.com/en-us/help/5006907>
- Mozilla nutzt System-Decoder (Patentlast beim Betriebssystem): <https://bugzilla.mozilla.org/show_bug.cgi?id=799315> · <https://bugzilla.mozilla.org/show_bug.cgi?id=1737116>
- NVIDIA Video Codec SDK, keine Patentrechte: <https://docs.nvidia.com/video-technologies/video-codec-sdk/13.1/license/index.html>
- Cisco OpenH264, Bedingungen der Binärlizenz: <https://www.openh264.org/BINARY_LICENSE.txt>
- AOMedia Legal und Patentlizenz: <https://aomedia.org/about/legal/> (Volltext auch in `rav1e/PATENTS`)
- Sisvel AV1: <https://sisvel.com/licensing-programmes/audio-and-video-coding-decoding/video-coding-platform-av1> · Marktanteil 2025: <https://www.sisvel.com/insights/sisvel-has-licensed-half-the-av1-market-while-bringing-much-needed/> · keine Gebühren für Inhalte: <https://streamingmedia.com/Articles/News/Online-Video-News/No-Content-Royalties-in-Sisvel-VP9-AV1-Patent-Pools-130849.aspx>
- Access Advance VDP-Pool: <https://accessadvance.com/2025/01/16/access-advance-announces-video-distribution-patent-pool-in-response-to-market-demand/> · Q&A: <https://accessadvance.com/video-distribution-patent-pool-qa/>
- Überblick Lizenzlage 2024 (Avanci Video, Klagen): <https://www.streamingmedia.com/articles/editorial/featured-articles/decoding-the-landscape-recent-developments-in-video-codec-licensing-163913.aspx>
- FFmpeg Legal: <https://ffmpeg.org/legal.html> · GNU GPL-FAQ (Pipes und Kommandozeile = getrennte Programme): <https://www.gnu.org/licenses/gpl-faq.html#MereAggregation>

**Werkzeuge**
- cargo-deny, Lizenz-Konfiguration: <https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html>
- cargo-about, Konfiguration: <https://embarkstudios.github.io/cargo-about/cli/generate/config.html>

**Clean Room und Patente**
- EU-Richtlinie 2009/24/EG: <https://eur-lex.europa.eu/eli/dir/2009/24/oj> · § 69a UrhG: <https://www.gesetze-im-internet.de/urhg/__69a.html> · EuGH C-406/10 (SAS Institute): <https://curia.europa.eu/juris/liste.jsf?num=C-406/10>
- Perturbation, Überblick und Herkunft: <https://www.mrob.com/pub/muency/perturbationmethods.html> · mathr „Deep zoom theory and practice“: <https://mathr.co.uk/blog/2021-05-14_deep_zoom_theory_and_practice.html> · fractalshades Mathematik: <https://gbillotey.github.io/Fractalshades-doc/math.html>
- US 8,484,264: <https://patents.google.com/patent/US8484264B2/en> · US 7,805,481: <https://patents.google.com/patent/US7805481>
