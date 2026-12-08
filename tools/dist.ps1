# Ausgabe von Fractalzoom für Windows (64 Bit): eine einzelne exe und ein portables ZIP.
#
# Baut fractalzoom.exe im Profil "dist" (ohne Debug-Informationen, ohne PDB) und stellt zusammen:
#   dist\Fractalzoom-<version>.exe                einzelne exe (enthält alles, auch die Lizenzhinweise)
#   dist\Fractalzoom-<version>\                   fractalzoom.exe, LIESMICH.txt, README.txt, Benutzung.md,
#                                                 THIRD-PARTY-NOTICES.html, LICENSE-MIT, LICENSE-APACHE
#   dist\Fractalzoom-<version>-windows-x64.zip    derselbe Ordner als ZIP
#   dist\SHA256SUMS.txt                           Prüfsummen der beiden Downloads
#
# Der Build ist anonym und eigenständig:
#   - statische C-Laufzeit (+crt-static): kein Visual-C++-Redistributable nötig;
#   - --remap-path-prefix für Projektordner, CARGO_HOME und RUSTUP_HOME: keine Pfade des
#     Build-Rechners (Benutzername) in der exe;
#   - eigener Zielordner target\dist-build, damit die Flags normale Builds nicht berühren.
# Am Ende prüft das Skript die exe: keine Zeichenketten mit Benutzername, Rechnername oder
# Benutzerordner, keine Abhängigkeit von VCRUNTIME140.dll/MSVCP140.dll.
#
# Aufruf aus dem Projektordner:
#   powershell -ExecutionPolicy Bypass -File tools\dist.ps1            (mit Build)
#   powershell -ExecutionPolicy Bypass -File tools\dist.ps1 -NoBuild   (vorhandene dist-exe verwenden)
#
# Die Lizenzhinweise (THIRD-PARTY-NOTICES.html) erzeugt tools\licenses\generate-notices.sh; nach
# Änderungen an den Abhängigkeiten vorher neu erzeugen (sie werden auch in die exe eingebettet).
param([switch]$NoBuild)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Version aus [workspace.package] in Cargo.toml (erste Zeile, die mit "version =" beginnt)
$m = Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $m) { throw 'Version in Cargo.toml nicht gefunden' }
$version = $m.Matches[0].Groups[1].Value

$triple = 'x86_64-pc-windows-msvc'
$targetDir = Join-Path $root 'target\dist-build'
$exe = Join-Path $targetDir "$triple\dist\fractalzoom.exe"

if (-not $NoBuild) {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
    $flags = @(
        '-Ctarget-feature=+crt-static',
        "--remap-path-prefix=$root=/fractalzoom",
        "--remap-path-prefix=$cargoHome=/cargo",
        "--remap-path-prefix=$rustupHome=/rustup"
    )
    # CARGO_ENCODED_RUSTFLAGS: Trennzeichen 0x1F, damit Pfade mit Leerzeichen funktionieren; hat
    # Vorrang vor RUSTFLAGS und build.rustflags. Mit --target gelten die Flags nur für das Ziel
    # (nicht für Build-Skripte und Proc-Makros, die nicht in der exe landen).
    $oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1F
    try {
        Write-Host "Baue Fractalzoom $version (Profil dist, $triple, statische C-Laufzeit) ..."
        & cargo build --profile dist -p fz-app --target $triple --target-dir $targetDir
        if ($LASTEXITCODE -ne 0) { throw 'cargo build fehlgeschlagen' }
    } finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    }
}

$notices = Join-Path $root 'THIRD-PARTY-NOTICES.html'
$guide = Join-Path $root 'docs\benutzung.md'
$licMit = Join-Path $root 'LICENSE-MIT'
$licApache = Join-Path $root 'LICENSE-APACHE'
foreach ($f in @($exe, $notices, $guide, $licMit, $licApache)) {
    if (-not (Test-Path $f)) { throw "Fehlt: $f" }
}

# ---- Prüfung der exe ------------------------------------------------------------------------------
$bytes = [System.IO.File]::ReadAllBytes($exe)
$ascii = [System.Text.Encoding]::GetEncoding(28591).GetString($bytes)   # Latin-1: 1 Byte = 1 Zeichen
$utf16 = [System.Text.Encoding]::Unicode.GetString($bytes)
$private = @($env:USERNAME, $env:COMPUTERNAME, $env:USERPROFILE, $root) | Where-Object { $_ -and $_.Length -ge 3 }
$bad = @()
foreach ($s in $private) {
    foreach ($t in @($ascii, $utf16)) {
        if ($t.IndexOf($s, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { $bad += $s }
    }
}
foreach ($pat in @('\\Users\\', '/Users/', '\.cargo\\registry', '\.rustup\\toolchains')) {
    if ($ascii -match $pat) { $bad += $pat }
}
if ($bad.Count -gt 0) { throw ("Die exe enthält private Zeichenketten: " + (($bad | Select-Object -Unique) -join ', ')) }
foreach ($dll in @('VCRUNTIME140', 'MSVCP140', 'api-ms-win-crt-')) {
    if ($ascii.IndexOf($dll, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "Die exe hängt von $dll ab (statische C-Laufzeit fehlt?)" }
}
Write-Host 'Prüfung der exe: keine privaten Zeichenketten, keine VC++-Laufzeit-DLLs.'

# ---- Zusammenstellen ------------------------------------------------------------------------------
$name = "Fractalzoom-$version"
$dist = Join-Path $root 'dist'
$dir = Join-Path $dist $name
$zip = Join-Path $dist "$name-windows-x64.zip"
$single = Join-Path $dist "$name.exe"
$sums = Join-Path $dist 'SHA256SUMS.txt'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
foreach ($f in @($zip, $single, $sums)) { if (Test-Path $f) { Remove-Item -Force $f } }
New-Item -ItemType Directory -Force -Path $dir | Out-Null

Copy-Item $exe (Join-Path $dir 'fractalzoom.exe')
Copy-Item $exe $single
Copy-Item $notices (Join-Path $dir 'THIRD-PARTY-NOTICES.html')
Copy-Item $guide (Join-Path $dir 'Benutzung.md')
Copy-Item $licMit (Join-Path $dir 'LICENSE-MIT')
Copy-Item $licApache (Join-Path $dir 'LICENSE-APACHE')

$liesmich = @"
Fractalzoom $version - Windows (64 Bit)
=========================================

Was ist das?
  Fractalzoom ist ein Programm zum Erkunden von Fraktalen: Mandelbrot-Menge, Burning Ship,
  Newton-Fraktale, Julia-Mengen und viele mehr. Mit der Maus zoomt man hinein, bis in extreme
  Tiefen (Zoom über 10^1000), färbt die Bilder nach Geschmack, merkt sich schöne Stellen,
  speichert Bilder bis 4K und erstellt Zoomvideos. Mathematikkenntnisse sind nicht nötig.

Systemvoraussetzungen
  - Windows 10 oder Windows 11, 64 Bit
  - Grafikkarte mit Vulkan oder DirectX 12 (übliche Grafikkarten und Grafikchips ab etwa 2016).
    Ohne geeignete Grafikkarte rechnet der Prozessor; das geht, ist aber deutlich langsamer.
  - 4 GB Arbeitsspeicher; für 4K-Bilder mit Kantenglättung 8 GB
  - Keine Installation und kein Visual-C++-Paket nötig: fractalzoom.exe enthält alles.

Starten
  - Den Ordner an einen beliebigen Ort entpacken und fractalzoom.exe doppelt anklicken.
  - Das Programm ist nicht signiert. Zeigt Windows SmartScreen beim ersten Start
    "Der Computer wurde durch Windows geschützt" (Unbekannter Herausgeber):
    "Weitere Informationen" und dann "Trotzdem ausführen" anklicken.
  - Entfernen: den Ordner löschen, bei Bedarf auch den Datenordner (siehe unten).

Wo liegen Einstellungen, Bilder und Protokolle?
  - Einstellungen, Meine Fundorte, Vorschaubilder und das Protokoll fractalzoom.log:
      %APPDATA%\Fractalzoom
    (in die Adresszeile des Explorers eingeben, oder im Programm: Menü, Datei,
    "Datenordner öffnen")
  - Gespeicherte Bilder: Bilder\Fractalzoom
  - Zoomvideos: Videos\Fractalzoom

Anleitung
  - Benutzung.md in diesem Ordner (mit jedem Texteditor lesbar)
  - Im Programm: F1 zeigt Hilfe und Tastenkürzel; das i-Symbol oben rechts öffnet
    "Über Fractalzoom" (Version, Quellen, Lizenzhinweise).

Lizenz und Gewähr
  - Fractalzoom steht wahlweise unter der MIT-Lizenz oder der Apache-Lizenz 2.0
    (LICENSE-MIT, LICENSE-APACHE).
  - Bereitgestellt wie besehen, ohne Gewähr und ohne Support.
  - Verwendete freie Bibliotheken und ihre Lizenztexte: THIRD-PARTY-NOTICES.html
    (auch im Programm enthalten: Über Fractalzoom, Lizenzhinweise öffnen).
  - Quellcode, Dokumentation und Hinweise zum Weiterentwickeln:
    https://github.com/Palladrium/fractalzoom
"@

$readme = @"
Fractalzoom $version - Windows (64-bit)
=========================================

What is it?
  Fractalzoom is a deep-zoom fractal explorer: Mandelbrot set, Burning Ship, Newton fractals,
  Julia sets and many more. Zoom in with the mouse to extreme depths (beyond 10^1000), colour
  the images, keep your favourite places, save images up to 4K and render zoom videos.

Requirements
  - Windows 10 or 11, 64-bit
  - A GPU with Vulkan or DirectX 12 is recommended; without one the CPU renders (slower).
  - No installation and no Visual C++ redistributable needed: fractalzoom.exe is self-contained.

Start
  - Unpack the folder anywhere and double-click fractalzoom.exe.
  - The program is not code-signed. If Windows SmartScreen says "Windows protected your PC"
    (unknown publisher), click "More info" and then "Run anyway".

Data
  - Settings, saved places and the log: %APPDATA%\Fractalzoom
  - Images: Pictures\Fractalzoom, videos: Videos\Fractalzoom

Licence
  - Fractalzoom is dual-licensed under MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE).
  - Provided as is, without warranty and without support.
  - Third-party licences: THIRD-PARTY-NOTICES.html (also embedded in the program).
  - Source code and documentation: https://github.com/Palladrium/fractalzoom
"@

# Windows-Zeilenenden, UTF-8 mit BOM (Editor zeigt Umlaute auch auf älterem Windows 10 richtig)
$utf8bom = New-Object System.Text.UTF8Encoding $true
[System.IO.File]::WriteAllText((Join-Path $dir 'LIESMICH.txt'), ($liesmich -replace "`r?`n", "`r`n"), $utf8bom)
[System.IO.File]::WriteAllText((Join-Path $dir 'README.txt'), ($readme -replace "`r?`n", "`r`n"), $utf8bom)

# ZIP mit "/" in den Eintragsnamen (Compress-Archive unter PowerShell 5.1 schreibt "\", was andere
# Entpacker als Teil des Dateinamens lesen)
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::Open($zip, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    Get-ChildItem -Path $dir -File -Recurse | Sort-Object FullName | ForEach-Object {
        $rel = $_.FullName.Substring($dist.Length + 1).Replace('\', '/')
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $_.FullName, $rel, [System.IO.Compression.CompressionLevel]::Optimal)
    }
} finally {
    $archive.Dispose()
}

# Prüfsummen (Format von sha256sum: "<hash>  <datei>")
$lines = foreach ($f in @($single, $zip)) {
    $h = (Get-FileHash -Algorithm SHA256 $f).Hash.ToLowerInvariant()
    "$h  $(Split-Path -Leaf $f)"
}
[System.IO.File]::WriteAllText($sums, (($lines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))

Write-Host ("Fertig: {0} ({1:N1} MB), {2} ({3:N1} MB)" -f $single, ((Get-Item $single).Length / 1MB), $zip, ((Get-Item $zip).Length / 1MB))
Get-ChildItem $dir | ForEach-Object { Write-Host ("  {0,-28} {1,12:N0} Byte" -f $_.Name, $_.Length) }
Get-Content $sums | ForEach-Object { Write-Host "  $_" }
