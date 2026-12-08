# K2/K3: GPU-Zahlentypen und TDR-sichere, fortsetzbare Dispatches

- **Stand:** 2026-12-03, gemessen auf ruhigem System (nur dieser Agent)
- **Frage K2:** Welche Zahlendarstellung trägt die Perturbations-Iteration auf der GPU bis zu welcher Tiefe, wie schnell ist sie, und wie genau gegen die CPU-Wahrheit aus K5?
- **Frage K3:** Wie rechnet man tiefe Bilder auf der GPU, ohne dass ein Dispatch in den Windows-TDR läuft (Grenze 2 s)? Was kostet das gegen einen einzigen Dispatch, und wie bleibt die Oberfläche bedienbar?
- **Prototyp:** [prototypes/k2k3-gpu](../../prototypes/k2k3-gpu/README.md) (Rust 1.99, wgpu 30.0.2, WGSL). Clean Room: eigene Herleitung aus K5 und den Notizen, dazu die wgpu/WGSL-Dokumentation. Code anderer Renderer wurde nicht gelesen.
- **Rohdaten:** `prototypes/k2k3-gpu/output/` (`bench_nvidia-vulkan.md`, `bench_nvidia-vulkan_teil2.md`, `bench_nvidia-dx12.md`, `bla_*.md`, `bla_zeit_*.md`, `compat_amd.md`, PNGs, Logs in `output/logs/`; im Repository nur die im Text verlinkten PNGs, die übrigen erzeugt der Prototyp neu). Kein Geräteverlust und kein Abbruch durch die Sicherheitsgrenzen. Bei Ziel 16 ms dauerte der längste Submit rund 20 ms, bei Ziel 100 ms 99,95 ms.

## Ergebnis in Kürze

1. **Durchsatz auf der RTX 3060** (Vulkan, Mrd. Pixel-Iterationen pro Sekunde, ohne BLA, 800×450):

   | f32 | f32r | fexp | dfexp | f64 | zum Vergleich: CPU K5, f64, 8 Threads |
   |---:|---:|---:|---:|---:|---:|
   | **103–106** | **54–63** | 25–27 | **11,5–12,3** | 5,1–5,4 | 1,4 |

   DX12 ist 10–25 % langsamer und hat kein f64. f64 ist auf dieser GPU (1/64 Rate) **langsamer als dfexp**, obwohl dfexp nur f32-Befehle nutzt.
2. **Genauigkeit:**
   - **f32, f32r und fexp** rechnen dieselbe Rundungsfolge und liefern bitgleiche Iterationszahlen. f32r ist dabei 1,9–2,3× schneller als fexp.
   - Bis 4e40 entspricht ihr Fehler einer **Verschiebung des Pixels um rund 1e-3 Pixelabstände**. Echte Fehler (stabil bei ±1e-2 px) haben 0,01–0,09 % der Pixel.
   - In der Tiefe ohne BLA wächst der Fehler mit der Zahl der Iterationen: 0,8 % echte Fehler bei 1e97, 2–7 % bei 2e333 bis 1e1135. Das entspricht einer Verschiebung um 1e-2 bis 5e-2 px (Δμ-Median 37–176 bei μ ≈ 10^6–10^7). Mit logarithmischer Färbung bleiben die Bilder optisch gleich.
   - **dfexp hat an allen sieben Orten 0 echte Fehler.** Sein Rauschen liegt unter dem einer Verschiebung um 1e-4 px. f64 ebenso (bis 1e97).
3. **BLA auf der GPU (Stretch, `fexp+bla`, ε = 2^-24) ist der große Hebel:**
   - Ein 800×450-Bild dauert **38–88 ms** von 1e30 bis 1e1135 (Vulkan, warm). DX12 braucht 5–20 % länger.
   - Gegen K5 auf der CPU (8 Threads, ε = 2^-40) ist das **25× bei 4e40** (f64), **140× bei 2e333** und **89× bei 1e1135** (floatexp). Gegen den gemischten CPU-Pfad (3,4 s bei 1e1135) sind es 39×.
   - BLA ist auch **genauer** als die Rechnung ohne BLA im selben Zahlentyp: Es bleiben rund 2.500 statt Millionen gerundeter Schritte. Echte Fehler: 1–10 von 360.000 Pixeln, auch bei 1e1135.
   - Bei 1e12 (2.000 Iterationen pro Pixel) lohnt BLA nicht. f32 ist dort 4× schneller.
4. **Leiter (Vorschlag, Abschnitt 6):**
   1. `f32` ohne BLA, solange der Pixelabstand ≥ 2^-120 ist und im Mittel < 5.000 Iterationen pro Pixel anfallen.
   2. `f32r` ohne BLA darunter.
   3. Ab rund 5.000 Iterationen pro Pixel BLA mit f32-Mantisse (`fexp+bla`, später `f32r+bla`), in jeder Tiefe.
   4. `dfexp` als Qualitäts- und Referenzstufe.
   5. f64 lohnt auf Consumer-GPUs nicht.
5. **K3, fortsetzbare Dispatches funktionieren:**
   - Der Regler hält das Ziel (8/16/33/100 ms): Der längste Submit lag höchstens 5 % darüber. Die Rechenleistung bleibt dabei gleich: 56,0–57,0 Mrd. It/s bei 8–33 ms Ziel.
   - Overhead gegen die reine GPU-Zeit: 2–6 % mit Readback nach jedem Submit, **unter 1 % mit 2 Submits in der Schlange**.
   - Ein einziger Dispatch ist bei kleinen Bildern nur 3–22 % schneller, absolut 0,4–14 ms. Bei tiefen Bildern ist er wegen des TDR ohnehin unmöglich.
   - Tiefe Bilder ohne BLA brauchen Tausende Submits (1e1135, 400×225, dfexp: 7.972 Submits, 124 s). Mit BLA sind es 18 für das ganze 800×450-Bild.
6. **Compiler-Fallen:**
   - Beide NVIDIA-Compiler (Vulkan und DX12) vereinfachen `(a+b)−a` zu `b` und zerstören so double-float. Abhilfe: eine `one` aus dem Uniform-Puffer in den gemeinsamen Zwischenwert multiplizieren.
   - FXC (DX12) fusioniert `fma` nicht. Ein Selbsttest beim Start wählt deshalb pro Gerät zwischen fma und dem Dekker-Produkt.
7. **AMD-iGPU (nur Kompatibilität):** Alle Typen laufen auf beiden Backends (f64 nur unter Vulkan). Die Genauigkeit zeigt dasselbe Muster wie auf NVIDIA. Es gab keine Fehler und keinen Geräteverlust.

## 1. Aufbau der Messung

### 1.1 System

| | |
|---|---|
| GPU (Messungen) | NVIDIA GeForce RTX 3060 (GA106, 12 GB), diskret |
| Treiber | 560.94 (Vulkan), 32.0.15.6094 (DX12) |
| GPU (nur Kompatibilität) | AMD Radeon Graphics (iGPU des Ryzen 7 5700G), Treiber 26.5.2 (Vulkan), 31.0.21925.1001 (DX12) |
| CPU | Ryzen 7 5700G, CPU-Wahrheit mit 8 Threads |
| System | Windows 10 Enterprise 22H2 (19045) |
| Software | Rust 1.99 (MSVC), wgpu 30.0.2, DX12-Shader über FXC (wgpu-Vorgabe, kein DXC installiert) |

Features laut wgpu: Unter Vulkan bieten beide GPUs `SHADER_F64`, `SHADER_INT64`, `TIMESTAMP_QUERY`, `SUBGROUP`, `SHADER_F16`. Unter DX12 bieten beide nur `TIMESTAMP_QUERY`, also **kein f64** (FXC/Shader Model 5.1 in wgpu). `max_storage_buffer_binding_size` ist überall 2 GiB.

### 1.2 Kernel

Ein Kernel pro Zahlentyp, alle mit demselben Rahmen (`prelude.wgsl`):

- **Iteration wie K5:** `z ← (2Z_m + z)·z + c`, Fluchttest `|Z_m + z|² > 10^6` (R = 1000), Rebasing bei `|Z_m + z| < |z|` oder am Orbitende. Referenzorbit mit Periodenstopp aus K5 (dashu), in das Format des Typs gerundet.
- **Glättung:** `μ = n + frac`, `frac = 1 − log2(ln|X| / ln R)`. n und frac werden getrennt gespeichert, weil ein f32-μ über 2^24 Iterationen ganzzahlig würde.
- **Pixelzustand** (z, n, m, fertig) liegt in einem Storage-Puffer. Jeder Dispatch rechnet pro Pixel höchstens `budget` Schritte. Das Budget kommt aus dem Uniform-Puffer, jede Schleife ist dadurch begrenzt.

| Typ | Darstellung von z | Referenz Z | Bereich |
|---|---|---|---|
| `f32` | f32 | f32 | Pixelabstand ≥ 2^-126 (darunter abgelehnt) |
| `f32r` | f32 mit Skalierung pro Pixel: z = w·2^e, e wird nur nachgeführt, wenn \|w\|² [2^-40, 2^40] verlässt; Schritte, in denen das nicht reicht (z ≪ Z, sehr kleines z), laufen einzeln in floatexp | floatexp | unbegrenzt |
| `fexp` | floatexp: f32-Mantisse, gemeinsamer i32-Exponent für Re/Im, nach jeder Operation über die Exponentbits normalisiert (ohne Verzweigung) | floatexp | unbegrenzt |
| `dfexp` | double-float (2×f32, rund 48 Bit) + gemeinsamer i32-Exponent | 2×f32 + Exponent | unbegrenzt |
| `f64` | natives f64 (`SHADER_F64`, nur Vulkan) | f64 | Pixelabstand ≥ 2^-1022 |
| `fexp+bla` | wie `fexp`, dazu BLA-Sprünge aus einer Tabelle (Abschnitt 4) | floatexp | unbegrenzt |

### 1.3 Ablauf eines Bildes (K3)

1. **Probe:** 64×64 aus der Bildmitte, Startbudget ≤ 200, höchstens 40 Submits. Erst danach läuft das Bild. Im ersten Vulkan-Lauf rechnete die Probe noch fertig; das kostete bei 1e1135 ohne BLA bis zu 35 s.
2. **Ein Submit** = ein Compute-Pass mit `iterate` (indirekter Dispatch über die aktiven Pixel) und `finalize` (1 Thread: setzt die Dispatch-Größe für den nächsten Pass). Danach werden 32 Byte Zähler und die zwei Zeitstempel in einen Staging-Puffer kopiert.
3. **Kompaktierung:** Pixel, die nicht fertig sind, hängen sich per `atomicAdd` an die Liste für den nächsten Dispatch (Ping-Pong zwischen zwei Listen). Fertige Pixel kosten danach nichts mehr.
4. **Fertig-Erkennung:** Die CPU liest die 32 Byte Zähler. Das Bild ist fertig, wenn die Liste leer ist.
5. **Regler:** Startbudget ≤ 200 Schritte und ≤ 819.200 Pixel-Schritte pro Dispatch. Danach wird das Budget mit `Ziel / gemessene GPU-Zeit` skaliert, um höchstens Faktor 2 (Faktor 4, solange der Submit unter einem Viertel des Ziels liegt) und mindestens Faktor 0,5. Über 150 ms wird das Budget halbiert, über 500 ms bricht der Lauf ab.
6. **Geräteverlust:** Callback und Fehler-Handler setzen ein Flag. Danach startet auf dem Gerät nichts mehr. Exit-Code 4, keine Wiederholung.

### 1.4 Genauigkeit

- **Wahrheit:** CPU-Pfad aus K5 (f64 bzw. FloatExp, Perturbation + Rebasing). Bis 1e97 ohne BLA. Ab 2e333 mit BLA ε = 2^-53 (in K5 gegen die Rechnung ohne BLA geprüft: nur fein chaotische Abweichungen). Bei 1e97 nur jedes 3. Pixel, bei 4e755 und 1e1135 400×225, damit jede Wahrheit unter 2 Minuten bleibt.
- **Stichprobe in Hochpräzision** (dashu, direkt iteriert, Bits + 64) gegen die Wahrheit:
  - 1e12: 256 Pixel, 2 Abweichungen;
  - 1e30: 128 Pixel, 1 Abweichung.

  An beiden Orten ändern schon 8–17 % der Pixel ihr n bei einer Verschiebung um 1e-4 px (Abschnitt 2.3).
- **Kennzahlen:** Anteil Pixel mit anderem n, Verteilung von |Δμ| (p50, p99).
- **Chaos-Test wie K5,** aber mit Verschiebungen passend zur f32-Rundung: Für jedes Pixel, das in irgendeinem Typ abweicht, wird die Wahrheit an c ± 1e-4 und c ± 1e-2 Pixelabständen neu gerechnet.
  - **fein:** Die wahre Iterationszahl ändert sich schon bei ±1e-4 px. Das ist Rauschen, das jede Rechnung hat.
  - **grob:** Sie ändert sich erst bei ±1e-2 px.
  - **stabil:** Sie ändert sich auch bei ±1e-2 px nicht. Das ist ein echter Fehler des Typs.
- **Differenzbilder** `output/<szene>_<typ>_<backend>_diff.png`: grau = gleich, dunkelgelb = fein, orange = grob, **rot = stabil**.

### 1.5 Szenen

Die sieben Orte aus K5 (Seahorse Valley, Minibrot-Kette). maxiter wie K5: 5.000 (1e12), 100.000 (1e30), 200.000 (4e40), 1 Mio. (1e97), 5 Mio. (2e333), 20 Mio. (4e755), 50 Mio. (1e1135). Iterationen pro Pixel im Mittel: 2.049 / 14.887 / 32.650 / 152.562 / 1,45 Mio. / 6,7 Mio. / 13,8 Mio.

## 2. K2: Zahlentypen

### 2.1 Durchsatz und Zeit pro Bild

Mrd. Pixel-Iterationen pro Sekunde (GPU-Zeit aus Zeitstempeln, innen = maxiter), Ziel 16 ms, Readback nach jedem Submit. In Klammern die GPU-Zeit für das Bild. Die Wandzeit liegt 2–6 % darüber.

| Szene | Bild | f32 | f32r | fexp | dfexp | f64 | CPU K5 ohne BLA |
|---|---|---:|---:|---:|---:|---:|---:|
| s1e12 | 800×450 | **106,3** (7 ms) | 54,6 (14 ms) | 24,7 (30 ms) | 11,5 (64 ms) | 5,3 (140 ms) | 1,4 (0,53 s) |
| m1e30 | 800×450 | **103,2** (52 ms) | 53,6 (100 ms) | 24,6 (218 ms) | 11,7 (460 ms) | 5,3 (1,02 s) | 1,4 (3,85 s) |
| m4e40 | 800×450 | – | **55,4** (212 ms) | 25,9 (454 ms) | 12,0 (979 ms) | 5,4 (2,19 s) | 1,4 (8,44 s) |
| m1e97 | jedes 3. Pixel | – | 38,8 | 20,7 | 10,0 | 5,1 | 1,8 |
| m2e333 | 800×450 | – | **62,8** (8,3 s) | 27,1 (19,3 s) | 12,3 (42,3 s) | – | floatexp 0,2 |
| m4e755 | 400×225 | – | 45,2 (13,3 s) | 22,5 (26,7 s) | 10,5 (56,9 s) | – | 0,2 |
| m1e1135 | 400×225 | – | 40,8 (30,5 s) | 21,1 (59,1 s) | 10,0 (124 s) | – | 0,2 |

- „–“: Typ lehnt ab, weil der Pixelabstand unter seinem Bereich liegt (f32 < 2^-126, f64 < 2^-1022).
- Werte unter 50 Mrd. bei f32r (1e97, 4e755, 1e1135) liegen an kleinen oder ausgedünnten Bildern: 90.000 bzw. 120.000 Pixel füllen die GPU am Ende nicht mehr. Das Bild endet mit wenigen tausend langen Pixeln.
- CPU-Spalte: K5 auf demselben Rechner, 8 Threads (aus k5-bla.md, ohne BLA).
- **Verhältnisse:** f32 ≈ 2× f32r ≈ 4× fexp ≈ 9× dfexp ≈ 20× f64. f32r schlägt die CPU ohne BLA um das 40-Fache, dfexp um das 8-Fache, und floatexp auf der GPU (fexp) die CPU-floatexp um das 120-Fache.
- **f32r** kostet in der Tiefe kaum mehr als bei 1e12: Der langsame floatexp-Schritt war bei 2e333 bei 3,9 Mio. von 130 Mrd. Schritten nötig (400×225).

### 2.2 Genauigkeit gegen die CPU

Anteil Pixel mit anderem n, davon **stabil** (echte Fehler, Chaos-Test 1.4), und der Median von |Δμ|. NVIDIA Vulkan, gleiche Bilder wie 2.1.

| Szene | Pixel | f32 / f32r / fexp | stabil | Δμ p50 | dfexp | stabil | f64 | stabil |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| s1e12 | 360.000 | 10,1 % | 29–33 (0,01 %) | 1,5e-4 | 0,31 % | **0** | 0,16 % | **0** |
| m1e30 | 360.000 | 25,5 % | 180–188 (0,05 %) | 9,9e-3 | 0,72 % | **0** | 0,36 % | **0** |
| m4e40 | 360.000 | 32,7 % | 336 (0,09 %) | 3,6e-2 | 0,98 % | **0** | 0,50 % | **0** |
| m1e97 | 120.000 | 52,2 % | 980 (0,8 %) | 0,47 | 1,50 % | **0** | 0,72 % | **0** |
| m2e333 | 360.000 | 90,7 % | 26.161 (7,3 %) | 37 | 3,19 % | **0** | – | |
| m4e755 | 90.000 | 98,4 % | 1.961 (2,2 %) | 94 | 5,74 % | **0** | – | |
| m1e1135 | 90.000 | 99,2 % | 1.551 (1,7 %) | 176 | 7,11 % | **0** | – | |

- **f32, f32r und fexp sind bitgleich** (f32 nur bis 1e30). Die Skalierung mit Zweierpotenzen ist exakt, die Rundungen liegen an denselben Stellen. Nur DX12 weicht bei f32r ab 2e333 in rund 0,03 % der Pixel ab (FXC fasst dort wohl Multiplikation und Addition zusammen).
- **Keine Glitch-Flecken.** Die stabilen Fehler liegen einzeln und gleichmäßig verteilt im Bild (`output/m2e333_f32r_vulkan_diff.png`). Sie sind nirgends gehäuft. Die Bilder sind in der Färbung von K5 (logarithmisch, Dichte 0,6) optisch nicht von der CPU zu unterscheiden, auch bei 4e755 (`m4e755_f32r_vulkan.png` gegen `m4e755_cpu.png`).
- **Δμ** bleibt relativ klein. Bei 1e1135 sind 176 Iterationen Abweichung bei μ ≈ 1,4·10^7 ein Anteil von 1e-5. Mit einer Palette, die alle paar Iterationen wiederholt, wäre die Abweichung als anderes Korn sichtbar.
- **dfexp** hat überall 0 stabile Fehler, aber einen langen Schwanz: Δμ p99 bis 150 bei 1e1135. Das sind die fein chaotischen Pixel, deren wahres n bei einer Verschiebung um 1e-4 px genauso springt.

### 2.3 Fehler als Verschiebung des Pixels

Wie stark ändert sich die Wahrheit selbst, wenn man c um einen Bruchteil des Pixelabstands verschiebt? Der Vergleich ordnet die GPU-Fehler ein (`k2k3-gpu noise`):

| Szene | Wahrheit bei +1e-4 px: anderes n / Δμ p50 | bei +1e-2 px | f32-Mantisse ohne BLA | ≈ Verschiebung | fexp+bla | ≈ Verschiebung |
|---|---|---|---|---|---|---|
| s1e12 | 8,3 % / 6e-5 | 21,8 % / 6e-3 | 10,1 % / 1,5e-4 | 1e-4 px | 9,7 % / 1,3e-4 | 1e-4 px |
| m1e30 | 17,4 % / 1,4e-3 | 42,7 % / 0,14 | 25,5 % / 9,9e-3 | 1e-3 px | 13,3 % / 4e-4 | < 1e-4 px |
| m4e40 | 21,6 % / 4,2e-3 | 51,4 % / 0,43 | 32,7 % / 3,6e-2 | 1e-3 px | 15,4 % / 8e-4 | < 1e-4 px |
| m2e333 | 43,5 % / 0,16 | 86,0 % / 29 | 90,7 % / 37 | 1e-2 px | 28,5 % / 1,7e-2 | < 1e-4 px |
| m4e755 | 54,1 % / 0,58 | 93,6 % / 56 | 98,4 % / 94 | 2e-2 px | 43,8 % / 0,17 | < 1e-4 px |
| m1e1135 | 58,0 % / 0,92 | 95,1 % / 65 | 99,2 % / 176 | 5e-2 px | 43,5 % / 0,16 | < 1e-4 px |

Die tiefen Minibrot-Orte sind so empfindlich, dass schon die exakte Rechnung bei einer Verschiebung um ein Zehntausendstel Pixel in jedem zweiten Pixel ein anderes n liefert. Ohne BLA verhält sich die f32-Mantisse dort wie eine Verschiebung um einige Hundertstel Pixel (grob geschätzt aus den beiden Stützstellen), mit BLA wie weniger als ein Zehntausendstel Pixel. Werte für 2e333 bis 1e1135 bei 400×225 (Wahrheit) bzw. 800×450 (fexp+bla).

### 2.4 Bereichsgrenze von f32

Ort von m4e40, flacher gezoomt (400×225, maxiter 200.000). f32 und f32r sind bis 1e35 bitgleich. Darunter kippt f32:

| Zoom | Pixelabstand | f32 anderes n / **stabil** | f32r anderes n / **stabil** |
|---|---|---:|---:|
| 1e33 | 2^-115,4 | 22,7 % / **18** | 22,8 % / **20** |
| 1e35 | 2^-122,1 | 18,0 % / **50** | 16,2 % / **21** |
| 5e35 | 2^-124,4 | 34,9 % / **1.839** | 22,2 % / **25** |
| 1e36 | 2^-125,4 | 44,1 % / **5.186** | 22,5 % / **21** |
| 1,4e36 | 2^-125,9 | 46,7 % / **7.537** | 21,3 % / **23** |
| 3e36 | 2^-127,0 | abgelehnt | 14,4 % / **13** |

- Die Fehler beginnen 2 Bit vor der harten Grenze. Pixel nahe der Bildmitte haben |c| von einem halben Pixelabstand. Kleine z nach dem Rebasing fallen in den Subnormalbereich bzw. werden auf null gesetzt.
- **Umschaltpunkt f32 → f32r: Pixelabstand 2^-120** (6 Bit Abstand). Das entspricht Zoom ≈ 5e33 bei 1080 Bildzeilen (Zoom = 4 / (Zeilen · Pixelabstand)).
- Die Raten dieser kleinen Bilder schwanken zwischen den Läufen um bis zu 10× (GPU-Takt nach CPU-Pausen, siehe 7) und sind hier nicht aussagekräftig.

### 2.5 Vulkan gegen DX12 (NVIDIA)

| Typ | Vulkan | DX12 | DX12/Vulkan | Genauigkeit DX12 |
|---|---:|---:|---:|---|
| f32 | 103–106 | 78–80 | 0,75 | bitgleich |
| f32r | 54–63 | 41–48 | 0,76–0,81 | bitgleich bis 1e97, ab 2e333 rund 0,03 % der Pixel anders |
| fexp | 25–27 | 22–24,5 | 0,90 | bitgleich |
| dfexp | 11,5–12,3 | 10,1–11,3 | 0,88–0,92 | 1,4–2× so viele fein abweichende Pixel (Dekker-Produkt statt fma), weiter **0 stabile Fehler** |
| f64 | 5,1–5,4 | fehlt | – | – |

- wgpu übersetzt WGSL für DX12 mit FXC (Shader Model 5.1). FXC kennt kein f64 in wgpu und fusioniert `fma` nicht: Im Selbsttest ist `fma(a, b, −a·b)` nur in 1 von 65.536 Fällen exakt. Das Dekker-Produkt (Aufteilung mit 4097, geschützt durch `one`) ist auf NVIDIA-DX12 in 65.499 von 65.536 Fällen exakt.
- DXC (Shader Model 6) würde f64 und vermutlich besseren Code bringen. Das braucht ein aktuelles `dxcompiler.dll`. Die DLL des installierten Windows-SDK (10.0.19041) ist zu alt. Nicht getestet.
- Overhead pro Submit (synchroner Readback): DX12 0,36–0,53 ms, Vulkan 0,25–0,45 ms. Mit 2 Submits in der Schlange liegen beide bei 0,06–0,08 ms.

### 2.6 Compiler-Fallen bei double-float

1. **two_sum wird wegvereinfacht.** `s = a + b; bb = s − a; e = (a − (s − bb)) + (b − bb)` wird von beiden NVIDIA-Compilern (Vulkan und DX12) zu `bb = b`, `e = 0` umgeformt. dfexp war dann so ungenau wie f32: 9,85 % statt 0,31 % abweichende Pixel bei 1e12.
   - Es reicht nicht, nur die Verwendung von `s` zu schützen. Der Compiler faltet den gemeinsamen Zwischenwert `bb`.
   - **Lösung:** `bb = s·one − a` mit `one = 1.0` aus dem Uniform-Puffer, ebenso in quick_two_sum und in der Dekker-Aufteilung.
   - Der Selbsttest beim Gerätestart prüft beides mit gemischten Größenordnungen (b = a·2^±20, zufälliges Vorzeichen): ungeschützt 0 exakt, geschützt 65.536/65.536.
2. **fma ist nicht überall fusioniert** (FXC, siehe oben). Der Selbsttest setzt `USE_FMA` pro Gerät als Konstante im Shader.

## 3. K3: Fortsetzbare Dispatches

### 3.1 Zielzeit pro Submit

m4e40, 800×450, Kompaktierung an, Readback nach jedem Submit.

| Typ | Ziel | Vulkan: Submits / längster Submit / Wand − GPU | DX12: Submits / längster Submit / Wand − GPU |
|---|---:|---|---|
| f32r | 8 ms | 35 / 8,1 ms / +4,7 % | 42 / 7,9 ms / +5,8 % |
| f32r | 16 ms | 22 / 15,8 ms / +3,2 % | 25 / 15,9 ms / +3,8 % |
| f32r | 33 ms | 15 / 32,9 ms / +2,2 % | 17 / 33,3 ms / +2,9 % |
| f32r | 100 ms | 11 / 84,7 ms / +1,3 % | 12 / 100,0 ms / +1,9 % |
| dfexp | 8 ms | 134 / 7,8 ms / +3,4 % | 148 / 7,8 ms / +4,9 % |
| dfexp | 16 ms | 71 / 15,8 ms / +2,1 % | 78 / 15,7 ms / +3,8 % |
| dfexp | 33 ms | 39 / 32,8 ms / +1,3 % | 42 / 32,7 ms / +2,0 % |
| dfexp | 100 ms | 19 / 99,7 ms / +0,8 % | 20 / 99,6 ms / +0,9 % |

- Die **Rechenleistung hängt kaum vom Ziel ab.** f32r läuft mit 55–57 Mrd. It/s bei jedem Ziel, dfexp mit 11,4–12,0. Kurze Submits kosten nur den festen Anteil von 0,25–0,5 ms pro Submit.
- **Budgetverlauf** (f32r, Ziel 16 ms, Vulkan):
  - Start mit 2 Schritten pro Pixel (Startgrenze 819.200 Pixel-Schritte bei 360.000 Pixeln).
  - ×4 pro Submit bis 2.048, dann rund 3.040 Schritte pro Submit bei 15,7 ms.
  - Wenn die Liste schrumpft (ab Submit 15), steigt das Budget auf 69.000.
  - Die Halbierung über 150 ms und der Abbruch über 500 ms wurden in keinem Lauf ausgelöst.

### 3.2 Overhead gegen einen einzigen Dispatch

Nur kleine Fälle, deren fortsetzbare GPU-Summe unter 120 ms liegt (Sicherheitsregel). One-shot = ein Dispatch mit Budget = maxiter.

| Fall | Vulkan: GPU fortsetzbar / One-shot | Mehrzeit GPU / Wand | DX12: Mehrzeit GPU / Wand |
|---|---|---|---|
| s1e12 f32 800×450 | 7,0 / 6,6 ms | +5 % / +17 % | +3 % / +17 % |
| s1e12 fexp 800×450 | 30,5 / 29,6 ms | +3 % / +8 % | +2 % / +9 % |
| m1e30 f32 800×450 | 52,8 / 47,0 ms | +12 % / +16 % | +8 % / +13 % |
| m1e30 f32r 800×450 | 101,7 / 87,4 ms | +16 % / +20 % | (über 120 ms) |
| m1e30 f32 400×225 | 19,7 / 16,8 ms | +18 % / +24 % | +22 % / +31 % |
| m4e40 f32r 400×225 | 83,4 / 75,1 ms | +11 % / +14 % | +7 % / +12 % |

Die Mehrzeit kommt aus drei Quellen:

- dem vorsichtigen Anlauf (6 Submits mit 2 bis 2.048 Schritten);
- dem Laden und Speichern des Pixelzustands pro Dispatch;
- dem Ende eines Dispatches, wenn nur noch wenige Pixel rechnen.

Absolut sind es 0,4–14 ms. Mit einem aus dem vorigen Bild übernommenen Budget fiele der Anlauf weg.

### 3.3 Kompaktierung, Fertig-Erkennung, Schlange

f32r, m4e40 800×450, Ziel 16 ms.

| Variante | Vulkan: GPU / Wand / Overhead pro Submit | DX12: GPU / Wand / Overhead pro Submit |
|---|---|---|
| kompaktiert, Readback nach jedem Submit | 209,6 / 215,1 ms / 0,25 ms | 269,4 / 279,4 ms / 0,40 ms |
| ohne Kompaktierung (fertige Pixel springen sofort zurück) | 231,5 / 237,2 ms / 0,26 ms | 294,7 / 307,2 ms / 0,46 ms |
| kompaktiert, 2 Submits in der Schlange | 210,0 / **211,7 ms** / 0,06 ms | 267,3 / **269,7 ms** / 0,07 ms |
| kompaktiert, 3 Submits in der Schlange | 208,9 / 211,7 ms / 0,08 ms | 267,9 / 270,6 ms / 0,07 ms |
| kompaktiert, 2 in der Schlange, Ziel 33 ms | 211,5 / 212,9 ms / 0,06 ms | 271,9 / 274,0 ms / 0,08 ms |

- **Kompaktierung spart 10 %** GPU-Zeit. Sie kostet ein `atomicAdd` pro aktivem Pixel und Dispatch und einen 1-Thread-Dispatch (`finalize`) für die indirekten Argumente.
- **Fertig-Erkennung:** Pro Submit werden 32 Byte Zähler (aktive Pixel, fertige Pixel, Dispatch-Zahl) und die zwei Zeitstempel kopiert und gelesen. Das ist billig. Teuer ist nur das Warten darauf. Mit 2 Submits in der Schlange liegt die Wandzeit 0,8 % über der GPU-Zeit. Die Regelung nutzt dann die Zeitstempel des vorletzten Submits, was reicht.
- **Ein Bug als Lehre:** Ohne Kompaktierung zählte die erste Fassung die aktiven Pixel über die Listenlänge, die konstant blieb. Das Bild wurde nie als fertig erkannt und lief bis zur Submit-Grenze (200.000 leere Submits, 36 s). Jetzt zählt `ctr.done`. Die Fertig-Erkennung muss an der Zahl der fertigen Pixel hängen, nicht an einer Liste.

### 3.4 Tiefe Bilder: Zahl der Submits

| Bild | Typ | Submits (Ziel 16 ms) | GPU-Zeit |
|---|---|---:|---:|
| m2e333 800×450 | f32r / dfexp | 536 / 2.698 | 8,3 / 42,3 s |
| m1e1135 400×225 | f32r / dfexp | 1.944 / 7.972 | 30,5 / 124,4 s |
| m1e1135 800×450 | fexp+bla | 18 | 88 ms |

Ohne BLA sind tiefe Bilder nur fortsetzbar überhaupt rechenbar (124 s > 2 s TDR). Alle Submits blieben unter 20 ms.

### 3.5 Progressive Anzeige und Bedienbarkeit

- **Fertige Pixel kommen von außen nach innen.** Pixel mit wenigen Iterationen entkommen zuerst. Bei 4e40 braucht jedes Pixel mindestens 27.000 Iterationen. Nach 10 von 22 Submits ist deshalb kein Pixel fertig, nach 15 sind es 53 % (`output/progress_vulkan_15.png`: Ringe außen fertig, Mitte grau).
- **Grobe Vorschau zuerst** (K3-G): zuerst jedes 4. Pixel in x und y (1/16 der Pixel), danach der Rest.

  | | Vulkan | DX12 |
  |---|---:|---:|
  | Vorschau über das ganze Bild fertig nach | **54 ms** | 65 ms |
  | ganzes Bild in zwei Phasen | 273 ms | 344 ms |
  | ganzes Bild in einem Durchgang | 215 ms | 279 ms |

  Davon sind 19 ms Pufferaufbau, den eine echte Anwendung wiederverwendet. Die erste Phase füllt mit 22.600 Pixeln die GPU nicht ganz aus.
- **Bedienbarkeit:**
  - Mit Ziel 16 ms belegt jeder Submit die GPU höchstens rund 16 ms. Dazwischen kommen der Desktop-Compositor und die eigene Darstellung an die Reihe.
  - Bei 8 ms kostet das 2–3 % mehr Gesamtzeit.
  - Gemessen wurde nur die Länge der Submits, nicht die Bildrate eines echten Fensters (offener Punkt).

## 4. BLA auf der GPU (Stretch)

**Umsetzung (`fexp_bla.wgsl`):**

- Tabelle wie K5 (Radiusform mit c-Term, Binärbaum ab Ebene 1). Auf der CPU in FloatExp gebaut, dann in f32-Mantisse + i32-Exponent gepackt: A, B komplex, R² skalar, **32 Byte pro Eintrag** (K5 floatexp: 80 Byte).
- Die Ebenen liegen hintereinander. Ebene k hat ⌊cnt_{k−1}/2⌋ Einträge, der Shader rechnet die Offsets selbst nach.
- **Suche:** von Ebene 1 aufwärts, solange m−1 durch 2^k teilbar ist, der Sprung vor maxiter endet und |z|² < R² gilt. Höchstens 30 Ebenen.
- **Sprung:** `z ← A·z + B·c`. Er zählt wie ein Perturbationsschritt einmal gegen das Budget.
- Fluchttest und Rebasing wie ohne BLA.

**Zeit** (warm, 5 Wiederholungen, verschränkt, Median, 800×450, Ziel 16 ms, 2 Submits in der Schlange). Daneben K5 auf der CPU, 8 Threads, ε = 2^-40 (k5-bla.md):

| Szene | It./Pixel | ε = 2^-24 Vulkan / DX12 | ε = 2^-20 Vulkan | ε = 2^-32 Vulkan | Sprünge/Pixel | CPU K5 mit BLA | Faktor GPU/CPU |
|---|---:|---:|---:|---:|---:|---:|---:|
| s1e12 | 2.049 | 28 / 33 ms | 27 ms | – | 108 | 0,65 s | 23× (aber f32 ohne BLA: 7 ms) |
| m1e30 | 14.887 | 38 / 44 ms | 31 ms | – | 147 | 0,87 s | 23× |
| m4e40 | 32.650 | **40** / 48 ms | 34 ms | 58 ms | 185 | 1,01 s (f64) | 25× |
| m1e97 | 152.562 | **40** / 48 ms | 35 ms | 57 ms | 187 | 0,93 s (f64) | 23× |
| m2e333 | 1,45 Mio. | **48** / 56 ms | 41 ms | 68 ms | 235 | 6,81 s (floatexp) | 142× |
| m4e755 | 6,67 Mio. | **78** / 81 ms | 61 ms | 122 ms | 276 | 7,21 s (floatexp) | 92× |
| m1e1135 | 13,8 Mio. | **88** / 93 ms | 69 ms | 140 ms | 302 | 7,86 s (floatexp), 3,4 s (gemischt) | 89× / 39× |

- **Tabelle:** 1e1135: 21 Ebenen, 1,30 Mio. Einträge, **39,8 MiB**, Aufbau 66–74 ms (CPU, 8 Threads). 2e333: 5,0 MiB, 9–10 ms.
- **Mehr als 70.000 Mrd. logische Iterationen pro Sekunde** bei 1e1135 (ε = 2^-20). Die Rechenarbeit sind rund 2.500 Schritte + 300 Sprünge pro Pixel, wie in K5.
- **Der Referenzorbit ist jetzt der Engpass:** 11 s (dashu) bei 1e1135 gegen 88 ms für das Bild. Siehe K1.
- **Kalter Start:** Läuft die GPU direkt nach CPU-Arbeit (Wahrheit, Chaos-Test) an, dauern dieselben Bilder bis zu 6× länger (z. B. 1e97: 235 statt 40 ms). Der GPU-Takt fährt erst hoch. Für die Bedienbarkeit heißt das: Das erste Bild nach einer Pause ist langsamer.

**Genauigkeit** (Vulkan und DX12 bitgleich, 800×450):

| Szene | ε = 2^-24: anderes n | fein / grob / **stabil** | ε = 2^-20 | ε = 2^-32 |
|---|---:|---|---|---|
| s1e12 | 9,7 % | 29.894 / 4.947 / **20** | – | – |
| m1e30 | 13,3 % | 47.324 / 606 / **3** | – | – |
| m4e40 | 15,4 % | 54.894 / 405 / **1** | 17,9 %, **6** stabil | 15,4 %, **1** |
| m1e97 | 19,6 % | 69.939 / 603 / **7** | 20,0 %, **6** | 19,6 %, **6** |
| m2e333 | 28,5 % | 101.739 / 817 / **3** | 28,5 %, **2** | 28,5 %, **3** |
| m4e755 | 43,8 % | 153.824 / 3.748 / **10** | 43,8 %, **10** | 43,8 %, **10** |
| m1e1135 | 43,5 % | 154.511 / 2.055 / **4** | 43,5 %, **4** | 43,5 %, **4** |

- ε = 2^-24 ist der Wert für die f32-Mantisse. 2^-20 ist 12–22 % schneller, bei 4e40 aber merklich verrauschter (6 statt 1 stabile Fehler, 17,9 statt 15,4 % abweichend). 2^-32 kostet 40–60 % mehr Zeit und bringt nichts, weil die f32-Rundung dominiert.
- Gegenüber f32r ohne BLA (2.2) sinken die stabilen Fehler bei 2e333 von 26.161 auf 3.
- **Wann lohnt BLA auf der GPU?** Bei 1e12 (2.049 Iterationen pro Pixel) ist f32 ohne BLA 4× schneller (7 gegen 28 ms). Bei 1e30 (14.887) ist BLA 1,4× schneller als f32 und 2,6× schneller als f32r. Bei 4e40 ist es 5,3× schneller als f32r. Schwelle: rund **5.000 Iterationen pro Pixel**, also ähnlich wie auf der CPU (K5: rund 3.000).
- Nicht gebaut: `f32r+bla` (Perturbationsschritte im schnellen f32r-Pfad, erwartet rund 2× schneller) und `dfexp+bla` (Qualitätsstufe mit BLA).

## 5. AMD-Kompatibilität (Radeon iGPU des Ryzen 7 5700G)

Nur Kompatibilität, keine Messreihe. Kleine Bilder (`compat --gpu amd`): s1e12 160×90 und m4e40 160×90 gegen die Wahrheit ohne BLA, m2e333 96×54 gegen die BLA-Wahrheit. Jeder Typ startet mit der Probe 64×64.

| Typ | Vulkan | DX12 | Genauigkeit (beide Backends gleich) |
|---|---|---|---|
| f32 | läuft | läuft | 1e12: 9,96 % anderes n, 0 stabil (4e40/2e333: außerhalb des Bereichs, wie NVIDIA) |
| f32r | läuft | läuft | 9,96 % / 33,98 % / 90,6 % anderes n; stabil 0 / 2 / 21 |
| fexp | läuft | läuft | bitgleich mit f32r |
| dfexp | läuft (fma) | läuft (Dekker-Produkt) | 0,34 % / 1,10 % / 2,95 %; **0 stabil**; Vulkan und DX12 bitgleich |
| f64 | läuft | **Feature fehlt** (`SHADER_F64`) | 0,14 % / 0,59 %; 0 stabil (2e333: außerhalb des Bereichs) |
| fexp+bla | läuft | läuft | 9,76 % / 16,45 % / 29,5 %; **0 stabil** |

- Selbsttest: Vulkan fma fusioniert (65.536/65.536), DX12 nicht (1/65.536). two_sum mit `one` geschützt auf beiden exakt.
- **Laufzeit der Prüfung:** Vulkan 20 s, DX12 22 s. Fast alles davon ist m2e333 ohne BLA, 3,4–7,7 s pro Typ.
- Raten nur nebenbei (kleine Bilder, kein Benchmark): f32 ≈ 11, f32r ≈ 3–6, dfexp ≈ 1–1,8, f64 ≈ 1,8–2,5 Mrd. It/s. Auf der iGPU ist f64 schneller als dfexp, umgekehrt als auf der RTX 3060.
- Kein Fehler, kein Geräteverlust. Der längste Submit der Proben lag bei 17 ms.

## 6. Empfehlung

### 6.1 Zahlentyp-Leiter mit Schwellen

| Stufe | Typ | Bedingung | RTX 3060 (Vulkan) | Fehler |
|---|---|---|---|---|
| 1 | `f32` | Pixelabstand ≥ 2^-120 **und** < 5.000 Iterationen pro Pixel | 103–106 Mrd. It/s | ≈ 1e-4…1e-3 px, ≤ 0,05 % stabil |
| 2 | `f32r` | Pixelabstand < 2^-120, < 5.000 Iterationen pro Pixel | 54–63 Mrd. It/s | wie f32, in jeder Tiefe |
| 3 | f32-Mantisse **mit BLA** (`fexp+bla`, Ziel: `f32r+bla`), ε = 2^-24 | ≥ 5.000 Iterationen pro Pixel, jede Tiefe | 800×450 in 38–88 ms bis 1e1135 | < 1e-4 px, ≤ 0,003 % stabil |
| Q | `dfexp` (später `dfexp+bla`) | Qualitäts- und Referenzstufe, wenn das Korn exakt stimmen soll oder zur Prüfung | 10–12 Mrd. It/s | 0 stabil, Rauschen < 1e-4 px |
| – | `f64` | nicht auf Consumer-GPUs: langsamer als dfexp, nur Vulkan, nur bis 2^-1022 | 5,3 Mrd. It/s | wie dfexp |

- **Iterationen pro Pixel** schätzt man aus dem vorigen Bild beim Zoomen oder aus einer groben Vorschau. Die Grenze ist weich: Zwischen 2.000 und 15.000 Iterationen kippt der Vorteil.
- **Ohne BLA in der Tiefe** (wenn BLA fehlt oder abgeschaltet ist): f32r für die Vorschau, dfexp ab etwa 1e100 für das fertige Bild. Darüber hat f32r 1–7 % stabile Fehler.
- Für 1920×1080 (7,2× die Pixel von 800×450) ergibt Stufe 3 hochgerechnet 0,3–0,65 s pro Bild bis 1e1135.

### 6.2 Dispatch-Design

1. **Pixelzustand im Puffer, Budget im Uniform,** jede Schleife durch das Budget begrenzt. Pixelzustand 32 Byte. Für 4K (8,3 Mio. Pixel) sind das 265 MB.
2. **Ziel 16 ms pro Submit beim Bedienen** (8 ms bei hoher Bildwiederholrate, +2–3 % Zeit). **33–100 ms für fertige Bilder und Videos.** Der Unterschied in der Gesamtzeit beträgt nur 1–4 %.
3. **Regler** auf GPU-Zeitstempel, Faktor 0,5–2 (4 im Anlauf). Als Sicherheitsnetz halbieren über 150 ms und abbrechen über 500 ms; beides wurde nie ausgelöst. Das Budget des vorigen Bildes übernehmen, das spart den Anlauf.
4. **Kompaktierung an** (−10 % GPU-Zeit), **2 Submits in der Schlange** (Overhead < 1 %), 32 Byte Zähler pro Submit lesen. Fertig ist das Bild, wenn der Zähler fertiger Pixel die Pixelzahl erreicht.
5. **Progressiv:** erst 1/16 der Pixel als grobe Vorschau, dann den Rest. Mit BLA ist das ganze Bild meist schneller fertig als eine Vorschau ohne BLA.
6. **Backend:** Vulkan zuerst (10–25 % schneller, f64 vorhanden, fma fusioniert). DX12 als Rückfall, es funktioniert vollständig. Den Selbsttest (fma, two_sum) bei jedem Gerätestart laufen lassen.
7. **Geräteverlust:** Callback setzen, danach nichts mehr auf dem Gerät starten, Benutzer informieren. Keine Wiederholungsschleife.

## 7. Offene Punkte

1. **`f32r+bla` und `dfexp+bla` bauen und messen.** Erwartet: Stufe 3 rund 2× schneller, Qualitätsstufe mit BLA in unter 0,5 s pro 800×450-Bild.
2. **Referenzorbit auf der CPU ist der Engpass** (11 s bei 1e1135 gegen 88 ms GPU), also K1 und der Periodenstopp. Dazu kommt das Hochladen von Orbit und Tabelle (40 MiB bei 1e1135, hier im Pufferaufbau enthalten, nicht getrennt gemessen).
3. **Bedienbarkeit im echten Fenster:** Bildrate und Eingabelatenz der Oberfläche während laufender Submits sind nicht gemessen. Dazu gehört auch der kalte GPU-Takt nach Pausen (erstes Bild 2–4× langsamer). Er spricht für kleine Aufwärm-Dispatches beim Beginn einer Interaktion.
4. **AMD-iGPU:** Hier wurde nur die Kompatibilität geprüft. Leistung, Verhalten unter Last und das in K5 beobachtete Absturzrisiko des iGPU-Treibers unter CPU-Volllast sind offen. Die iGPU treibt den Desktop: Lange Submits würden dort die Oberfläche direkt blockieren. Für sie wäre ein Ziel von 8 ms sinnvoll.
5. **DXC statt FXC** für DX12 (f64, fma, vermutlich schneller): ein aktuelles `dxcompiler.dll` testen.
6. **Innenerkennung** fehlt. Innenpixel rechnen bis maxiter. In den Testbildern sind das 0,1–1 %. Ohne BLA kosten sie bei großen Innenflächen das volle Budget.
7. **Die Schwelle „5.000 Iterationen pro Pixel“** stammt aus drei Orten (1e12, 1e30, 4e40) desselben Gebiets. Sie gilt nur für diese GPU und ist an weiteren Orten zu prüfen.
8. **Sehr kurze Paletten:** Die f32-Typen ohne BLA weichen in der Tiefe um bis zu Hunderte Iterationen ab. Mit Paletten, die alle paar Iterationen wiederholen, wäre das als anderes Korn sichtbar. Mit BLA nicht.
