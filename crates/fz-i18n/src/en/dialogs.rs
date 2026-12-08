//! Englische Texte – Dialoge: Bild speichern, Einstellungen, Hilfe (F1), Über Fractalzoom, Orts- und PNG-Dateien.
//!
//! Eintrag: (deutscher Schlüssel, englischer Text). Glossar: `docs/glossar-ui.md`.

/// Texte für `tr`, `trf!` und `n_`.
pub(crate) const T: &[(&str, &str)] = &[
    // --- ui_dialogs.rs: Bild speichern ---
    ("Bild speichern", "Save image"),
    (
        "Speichert genau diese Stelle in hoher Qualität als PNG-Bild. Der Ort steckt mit im Bild – du kannst es später wieder öffnen.",
        "Saves exactly this spot as a high-quality PNG image. The location is stored in the image – you can open it again later.",
    ),
    ("Auflösung", "Resolution"),
    ("{} × {} Bildpunkte", "{} × {} pixels"),
    ("Kantenglättung", "Anti-aliasing"),
    (
        "Rechnet intern mit mehr Bildpunkten und mittelt sie: weichere, ruhigere Kanten.",
        "Computes more pixels internally and averages them: softer, calmer edges.",
    ),
    ("Aus", "Off"),
    ("Schnell, keine Glättung", "Fast, no smoothing"),
    ("4-fache Rechenarbeit – meist ausreichend", "4× the work – usually enough"),
    ("9-fache Rechenarbeit", "9× the work"),
    ("16-fache Rechenarbeit – beste Qualität", "16× the work – best quality"),
    ("Farbtiefe", "Colour depth"),
    ("8 Bit (normal)", "8-bit (normal)"),
    ("16 Bit (Bildbearbeitung)", "16-bit (image editing)"),
    (
        "Größere Datei; nützlich, wenn du das Bild nachbearbeiten willst.",
        "Larger file; useful if you want to edit the image afterwards.",
    ),
    ("Dateiname", "File name"),
    ("Ordner", "Folder"),
    ("Ändern…", "Change…"),
    ("Ordner für Bilder wählen", "Choose folder for images"),
    ("{} Mio. Bildpunkte", "{} M pixels"),
    ("ca. {}", "about {}"),
    ("Dauer unbekannt", "Duration unknown"),
    ("Grobe Schätzung aus der Rechenzeit der aktuellen Ansicht.", "Rough estimate from the render time of the current view."),
    ("bis {}", "up to {}"),
    ("Höchster Arbeitsspeicherbedarf während des Rechnens.", "Peak memory use while computing."),
    (
        "Das braucht mehr Arbeitsspeicher, als frei ist ({}). Wähle weniger Kantenglättung oder eine kleinere Auflösung.",
        "This needs more memory than is free ({}). Choose less anti-aliasing or a lower resolution.",
    ),
    ("{} wird geschrieben …", "Writing {} …"),
    ("noch ca. {}", "about {} left"),
    ("Rechne {} %", "Computing {} %"),
    ("Abbrechen", "Cancel"),
    ("Im Hintergrund weiter", "Continue in background"),
    ("Du kannst währenddessen weiter erkunden.", "You can keep exploring in the meantime."),
    ("Gespeichert in {}", "Saved in {}"),
    ("Ordner öffnen", "Open folder"),
    ("Noch ein Bild", "Another image"),
    ("Schließen", "Close"),
    ("Abgebrochen.", "Cancelled."),
    ("Erneut versuchen", "Try again"),
    ("Speichern", "Save"),
    // --- ui_dialogs.rs: Einstellungen ---
    ("Einstellungen", "Settings"),
    ("Darstellung", "Appearance"),
    ("Farbschema", "Colour scheme"),
    ("Dunkel", "Dark"),
    ("Hell", "Light"),
    ("Größe der Bedienelemente", "UI size"),
    ("Rechnen", "Computing"),
    ("Rechenweg", "Renderer"),
    ("Grafikkarte, wenn möglich – sonst Prozessor", "GPU if possible – otherwise CPU"),
    ("Nur Prozessor", "CPU only"),
    ("Langsamer; zum Vergleich oder bei Grafikproblemen", "Slower; for comparison or with graphics problems"),
    ("Tiefzoom", "Deep zoom"),
    ("Genau (Standard)", "Exact (default)"),
    ("Jeder Bildpunkt wird exakt berechnet", "Every pixel is computed exactly"),
    ("Schnell (kleine Fehler möglich)", "Fast (small errors possible)"),
    (
        "Etwa 2,5× schneller in großer Tiefe, vereinzelt falsche Bildpunkte",
        "About 2.5× faster at great depth, occasional wrong pixels",
    ),
    (
        "Wirkt nur in großer Tiefe mit vielen Rechenschritten (Mandelbrot & Potenzen). Gilt auch für gespeicherte Bilder und Videos.",
        "Only has an effect at great depth with many iterations (Mandelbrot & powers). Also applies to saved images and videos.",
    ),
    ("Innenerkennung", "Interior detection"),
    (
        "Ein, sobald das Bild schwarze Innenflächen oder viele Rechenschritte hat",
        "On as soon as the image has black interior areas or many iterations",
    ),
    ("Ein", "On"),
    ("Innenpunkte immer früh erkennen", "Always detect interior points early"),
    (
        "Innenpunkte rechnen bis zur Höchstzahl der Iterationen (wie früher)",
        "Interior points run up to the maximum iterations (as before)",
    ),
    (
        "Schwarze Innenflächen werden früh erkannt statt bis zur Höchstzahl der Iterationen gerechnet – in der Tiefe oft vielfach schneller. Das Bild bleibt gleich.",
        "Black interior areas are detected early instead of being computed up to the maximum iterations – often many times faster at depth. The image stays the same.",
    ),
    ("Prozessor-Threads", "CPU threads"),
    ("automatisch", "auto"),
    (
        "Automatisch = alle {} logischen Prozessoren dieses Rechners. Die Rechnung läuft mit etwas niedrigerer Priorität, die Oberfläche bleibt flüssig.",
        "Auto = all {} logical processors of this computer. Computing runs at slightly lower priority, so the interface stays smooth.",
    ),
    ("GPU-Zeitscheibe", "GPU time slice"),
    (
        "Kleiner = Bildschirm bleibt flüssiger, größer = Bild schneller fertig. Für integrierte Grafik: 8 ms.",
        "Smaller = smoother screen, larger = image finishes sooner. For integrated graphics: 8 ms.",
    ),
    ("Entdecken", "Explore"),
    ("Expertenmodus", "Expert mode"),
    ("Fachangaben zeigen", "Show technical details"),
    (
        "Zeigt bei Minibrots und Spiralen Periode, Präperiode, Größe und Multiplikator (Drehung je Zoomstufe). Für das Entdecken nicht nötig.",
        "Shows period, preperiod, size and multiplier (rotation per zoom level) for minibrots and spirals. Not needed for exploring.",
    ),
    ("Interessant-Karte", "Interest map"),
    ("Wärmefarben über dem Bild (H)", "Heat colours over the image (H)"),
    (
        "Je wärmer die Farbe, desto mehr Details gibt es an dieser Stelle.",
        "The warmer the colour, the more detail there is at that spot.",
    ),
    ("Allgemein", "General"),
    ("Willkommenshinweis zeigen", "Show welcome hint"),
    ("Datenordner öffnen", "Open data folder"),
    ("Vorschaubilder neu erzeugen", "Regenerate thumbnails"),
    ("Vorschaubilder werden neu berechnet.", "Thumbnails are being regenerated."),
    ("Fertig", "Done"),
    ("Änderungen gelten sofort und werden gespeichert.", "Changes take effect immediately and are saved."),
    // --- ui_dialogs.rs: Hilfe ---
    ("Hilfe: So erkundest du Fraktale", "Help: how to explore fractals"),
    ("Schließen (Esc oder F1)", "Close (Esc or F1)"),
    (
        "Alle Funktionen findest du auch im Menü oben links ({} Menü) – dort steht neben jedem Eintrag sein Tastenkürzel.",
        "You'll also find every function in the menu at the top left ({} Menu) – each entry shows its keyboard shortcut.",
    ),
    ("Was es sonst noch gibt", "More features"),
    ("Minibrot", "Minibrot"),
    (
        "Knopf oben neben „Entdecken“ (M): sucht die nächste kleine Kopie des Apfelmännchens und zeigt drei Ziele als Bilder – „Julia-Form“ (die Form um das Minibrot, zweifach), „Form verdoppeln“ (was du jetzt siehst, doppelt) und „Minibrot“. Ohne Zeitgrenze, mit Restzeit, jederzeit abbrechbar.",
        "Button at the top next to “Explore” (M): finds the nearest small copy of the Mandelbrot set and shows three targets as pictures – “Julia shape” (the shape around the minibrot, twofold), “Double the shape” (what you see now, doubled) and “Minibrot”. No time limit, shows the time left, can be cancelled at any time.",
    ),
    ("Was ist hier?", "What is here?"),
    (
        "Taste I oder ▾ neben „Entdecken“: markiert Minibrots (Ring) und Spiralzentren (Spirale) im Bild. Fahre über eine Markierung für eine Erklärung, klicke zum Hinfliegen.",
        "Key I or ▾ next to “Explore”: marks minibrots (ring) and spiral centres (spiral) in the image. Hover over a marker for an explanation, click to fly there.",
    ),
    ("Form verdoppeln", "Double the shape"),
    (
        "Taste F, dann in eine Form klicken: Eine Vorschau zeigt sofort, wie die Form doppelt (oder vier-, achtfach) um die Mitte aussieht. „Los“ fliegt hin. Wiederholen baut immer neue symmetrische Formen.",
        "Key F, then click into a shape: a preview immediately shows how the shape looks doubled (or fourfold, eightfold) around the centre. “Go” flies there. Repeating builds ever new symmetric shapes.",
    ),
    ("Spirale", "Spiral"),
    (
        "Taste S fliegt zum nächsten Spiralzentrum. Umschalt+S startet den Spiralflug: endloser Zoom, das Bild dreht sich mit.",
        "Key S flies to the nearest spiral centre. Shift+S starts the spiral flight: endless zoom, with the image rotating along.",
    ),
    ("Hinweise", "Hints"),
    (
        "Unten links erscheint manchmal „Minibrot … in der Nähe“: Ein Klick (oder M) zeigt die Ziele dazu. Die Interessant-Karte (H) färbt Stellen mit vielen Details warm. Die Leiste am rechten Bildrand zeigt den Weg durch die angeflogenen Formen.",
        "At the bottom left, “Minibrot … nearby” sometimes appears: a click (or M) shows its targets. The interest map (H) colours spots with lots of detail warm. The bar at the right edge of the image shows the path through the shapes you have flown to.",
    ),
    ("Vielfalt-Galerie", "Diversity gallery"),
    (
        "Taste G: sucht in der Umgebung viele verschiedene Stellen (Minibrots, Spiralen, Symmetrien, flach bis tief) und zeigt sie als Bildkarten. Klick fliegt hin, der Stern speichert unter „Meine Fundorte“.",
        "Key G: searches the surroundings for many different spots (minibrots, spirals, symmetries, shallow to deep) and shows them as picture cards. A click flies there, the star saves to “My places”.",
    ),
    ("Autopilot", "Autopilot"),
    (
        "Taste A: fliegt selbst immer tiefer zu sehenswerten Stellen. „Gefällt mir“ (L) lenkt ihn, Rücktaste geht eine Station zurück, die Leertaste hält an. „Als Video speichern“ übergibt den Flug an den Video-Dialog.",
        "Key A: flies by itself ever deeper to spots worth seeing. “I like this” (L) steers it, Backspace goes back one station, Space pauses. “Save as video” hands the flight over to the video dialog.",
    ),
    ("Symmetrie aufbauen", "Build symmetry"),
    (
        "Taste B: schlägt Stellen vor, an denen die Form um die Mitte doppelt so oft erscheint (Tasten 1–6 wählen); „n Schritte automatisch“ baut immer feinere Symmetrien.",
        "Key B: suggests spots where the shape appears twice as often around the centre (keys 1–6 choose); “n steps automatically” builds ever finer symmetries.",
    ),
    ("Stile", "Styles"),
    (
        "Menü → Farben → Stile: fertige Looks wie Kupfer-Relief, Neon-Filament oder Seidenstreifen. Alles lässt sich im Reiter „Farben“ weiter anpassen (Relief, Leuchten, Streifen, Iterationsregeln) – ohne Neuberechnung, außer bei den Streifen.",
        "Menu → Colours → Styles: ready-made looks such as Copper relief, Neon filament or Silk stripes. Everything can be fine-tuned in the “Colours” tab (relief, glow, stripes, iteration rules) – without recomputing, except for the stripes.",
    ),
    ("KF-Orte", "KF locations"),
    (
        "Ortstexte aus Kalles Fraktaler (.kfr mit Re, Im, Zoom, Iterations) lassen sich einfügen (Strg+V) oder öffnen.",
        "Location texts from Kalles Fraktaler (.kfr with Re, Im, Zoom, Iterations) can be pasted (Ctrl+V) or opened.",
    ),
    ("Orte", "Places"),
    (
        "Reiter „Orte“: berühmte Stellen des aktuellen Fraktals (Schalter „Alle Fraktale“) und deine eigenen Fundorte mit Farben und Einstellungen.",
        "“Places” tab: famous spots of the current fractal (switch “All fractals”) and your own places with colours and settings.",
    ),
    ("Aufgaben", "Tasks"),
    (
        "Video und Bild speichern laufen im Hintergrund weiter – auch wenn du weiter erkundest oder das Fenster minimierst. Rechts unten zeigt ein Kasten den Stand.",
        "Saving videos and images continues in the background – even while you keep exploring or minimise the window. A box at the bottom right shows the progress.",
    ),
    ("Video", "Video"),
    ("Zoomflug hinein oder heraus, auf Wunsch mit laufenden Farben.", "Zoom flight in or out, optionally with cycling colours."),
    ("Dateien", "Files"),
    (
        ".fzl-Orte oder mit Fractalzoom gespeicherte Bilder ins Fenster ziehen, um sie zu öffnen.",
        "Drag .fzl locations or images saved with Fractalzoom into the window to open them.",
    ),
    ("Tipps", "Tips"),
    (
        "Die schönsten Stellen liegen am Rand des Fraktals – dort, wo es am unruhigsten ist.",
        "The most beautiful spots lie on the edge of the fractal – where it is most restless.",
    ),
    (
        "Wirkt das Bild an den Rändern ausgefranst oder flächig, erhöhe im Reiter „Ansicht“ die Iterationen (oder lass sie automatisch).",
        "If the image looks frayed or flat at the edges, raise the iterations in the “View” tab (or leave them on automatic).",
    ),
    (
        "Im Reiter „Farben“ änderst du die Farben sofort, ohne neu zu rechnen. Probier „Zufall“ und die Vorlagen!",
        "In the “Colours” tab you change the colours instantly, without recomputing. Try “Random” and the presets!",
    ),
    (
        "Erkunde in 720p oder kleiner (flüssig) und speichere fertige Bilder über „Bild speichern“ in 4K mit Kantenglättung.",
        "Explore in 720p or smaller (smooth) and save finished images in 4K with anti-aliasing via “Save image”.",
    ),
    (
        "Fast alle Fraktale lassen sich beliebig tief zoomen. Nur Twist-Mandelbrot und Magnet-Potenz mit gebrochener Potenz b (z. B. 2,5) haben eine Grenze: Erscheint dort der Hinweis „Grenze der Rechengenauigkeit“, geht es nicht tiefer – zoome heraus.",
        "Almost all fractals can be zoomed arbitrarily deep. Only Twist-Mandelbrot and Magnet-Power with a fractional power b (e.g. 2.5) have a limit: if the “Precision limit” notice appears there, you can't go any deeper – zoom out.",
    ),
    (
        "Fractalzoom {} · Icons: Phosphor (MIT) · Schriften: Segoe UI (System) bzw. egui-Standardschriften",
        "Fractalzoom {} · Icons: Phosphor (MIT) · Fonts: Segoe UI (system) or egui default fonts",
    ),
    ("Über Fractalzoom", "About Fractalzoom"),
    // --- ui_dialogs.rs: Über Fractalzoom ---
    ("Schließen (Esc)", "Close (Esc)"),
    (
        "Fraktale erkunden – vom Überblick bis in extreme Tiefen (Zoom bis über 10¹⁰⁰⁰), auf der Grafikkarte oder dem Prozessor, mit Farben, eigenen Fundorten, Bildern in 4K und Zoomvideos.",
        "Explore fractals – from the overview down to extreme depths (zoom beyond 10¹⁰⁰⁰), on the GPU or the CPU, with colours, your own places, 4K images and zoom videos.",
    ),
    ("Mitwirkende und Quellen", "Credits and sources"),
    (
        "Eigene Implementierung. Mathematik nach öffentlichen Quellen: K. I. Martin 2013 (Perturbation), Zhuoran 2021 (Rebasing, bilineare Näherung), C. Heiland-Allen (Sprungtabellen, Perioden und Minibrot-Größe), T. J. Dekker 1971 (Double-Float), B. Ottosson 2020 (Oklab-Farbraum).",
        "Original implementation. Mathematics based on public sources: K. I. Martin 2013 (perturbation), Zhuoran 2021 (rebasing, bilinear approximation), C. Heiland-Allen (skip tables, periods and minibrot size), T. J. Dekker 1971 (double-float), B. Ottosson 2020 (Oklab colour space).",
    ),
    (
        "Icons: Phosphor (MIT). Schrift: Segoe UI (Windows) bzw. egui-Standardschriften.",
        "Icons: Phosphor (MIT). Font: Segoe UI (Windows) or egui default fonts.",
    ),
    ("Lizenzen", "Licences"),
    (
        "Fractalzoom steht unter MIT OR Apache-2.0 (frei wählbar) und wird ohne Gewähr bereitgestellt. Es nutzt freie Bibliotheken (MIT, Apache-2.0, BSD, ISC, Zlib u. a.); ihre Lizenztexte sind im Programm enthalten.",
        "Fractalzoom is dual-licensed under MIT OR Apache-2.0, at your option, and is provided as is, without warranty and without support. It uses free libraries (MIT, Apache-2.0, BSD, ISC, Zlib and similar); their licence texts are included in the program.",
    ),
    ("Lizenzhinweise öffnen", "Open licence notices"),
    ("Die Lizenzhinweise ließen sich nicht öffnen: {}", "Could not open the licence notices: {}"),
    ("Die Lizenzhinweise ließen sich nicht schreiben: {}", "Could not write the licence notices: {}"),
    // --- ui_dialogs.rs: Dateidialoge für Orte ---
    ("Ort speichern", "Save location"),
    ("Fractalzoom-Ort", "Fractalzoom location"),
    ("Ort gespeichert: {}", "Location saved: {}"),
    ("Ort öffnen", "Open location"),
    ("Fractalzoom-Ort oder -Bild, KF-Ort", "Fractalzoom location or image, KF location"),
    ("Alle Dateien", "All files"),
    // --- export.rs ---
    ("Der Export konnte nicht gestartet werden.", "The export could not be started."),
    ("Schreiben abgestürzt", "Writing crashed"),
    ("Bild konnte nicht berechnet werden: {}", "Could not compute the image: {}"),
    ("Die Rechen-Engine wurde beendet.", "The render engine has stopped."),
    ("Die Engine hat kein Bild geliefert.", "The engine returned no image."),
    // --- settings.rs ---
    ("240p (426 × 240): sehr klein, am schnellsten", "240p (426 × 240): very small, fastest"),
    ("Einstellungen nicht lesbar: {}", "Could not read the settings: {}"),
    (
        "Die Einstellungen waren beschädigt und wurden auf Standardwerte zurückgesetzt.",
        "The settings were damaged and have been reset to defaults.",
    ),
    ("Einstellungen nicht gespeichert: {}", "Settings not saved: {}"),
    // --- locfile.rs ---
    ("Kein Text", "No text"),
    ("KF-Ort ohne „Re“", "KF location without “Re”"),
    ("KF-Ort ohne „Im“", "KF location without “Im”"),
    ("KF-Ort: „Zoom“ ist keine Zahl", "KF location: “Zoom” is not a number"),
    (
        "Fraktaltyp {} (Potenz {}) aus KF ist unbekannt – als Mandelbrot geöffnet",
        "Fractal type {} (power {}) from KF is unknown – opened as Mandelbrot",
    ),
    ("KF-Ort nicht lesbar: {}", "Could not read the KF location: {}"),
    ("Drehung und Scherung aus KF werden nicht übernommen", "Rotation and skew from KF are not imported"),
    (
        "Ort aus Kalles Fraktaler übernommen ({}, Zoom {}, {} Iterationen)",
        "Location imported from Kalles Fraktaler ({}, zoom {}, {} iterations)",
    ),
    ("Kein Fractalzoom-Ort: Der Inhalt ist unvollständig.", "Not a Fractalzoom location: the content is incomplete."),
    (
        "Kein Fractalzoom-Ort: Der Inhalt hat nicht das erwartete Format.",
        "Not a Fractalzoom location: the content is not in the expected format.",
    ),
    (
        "Kein Fractalzoom-Ort: Angaben fehlen oder sind ungültig (z. B. unbekanntes Fraktal).",
        "Not a Fractalzoom location: details are missing or invalid (e.g. unknown fractal).",
    ),
    (
        "Kein Fractalzoom-Ort: Der Inhalt konnte nicht gelesen werden.",
        "Not a Fractalzoom location: the content could not be read.",
    ),
    ("Die Datei wurde nicht gefunden.", "The file was not found."),
    ("Kein Zugriff auf die Datei.", "No access to the file."),
    ("Die Datei ist nicht lesbar ({}).", "The file cannot be read ({})."),
    ("Speichern fehlgeschlagen: {}", "Saving failed: {}"),
    ("„{}“: {}", "“{}”: {}"),
    (
        "Das Bild enthält keinen Fractalzoom-Ort. Nur mit Fractalzoom gespeicherte Bilder lassen sich öffnen.",
        "The image contains no Fractalzoom location. Only images saved with Fractalzoom can be opened.",
    ),
    ("Die Datei ist zu groß für eine Ortsdatei.", "The file is too large for a location file."),
    (
        "Fractalzoom öffnet nur Ortsdateien (.fzl, .kfr) und mit Fractalzoom gespeicherte PNG-Bilder.",
        "Fractalzoom only opens location files (.fzl, .kfr) and PNG images saved with Fractalzoom.",
    ),
    // --- pngio.rs ---
    ("Bilddaten passen nicht ({} statt {})", "Image data does not match ({} instead of {})"),
    ("Ordner nicht anlegbar: {}", "Could not create the folder: {}"),
    ("Datei nicht anlegbar: {}", "Could not create the file: {}"),
    ("Umbenennen fehlgeschlagen: {}", "Renaming failed: {}"),
    // --- bookmarks.rs ---
    ("Meine Fundorte nicht lesbar: {}", "Could not read My places: {}"),
    (
        "Die Datei mit deinen Fundorten ist beschädigt und konnte nicht geladen werden. Eine Kopie liegt unter {}.",
        "The file with your places is damaged and could not be loaded. A copy is at {}.",
    ),
    ("Ohne Namen", "Untitled"),
    ("Ein beschädigter Fundort wurde übersprungen.", "One damaged place was skipped."),
    ("{} beschädigte Fundorte wurden übersprungen.", "{} damaged places were skipped."),
    ("Fundorte nicht gespeichert: {}", "Places not saved: {}"),
];

/// Texte für `trc` (Kontext, deutscher Schlüssel, englischer Text).
pub(crate) const C: &[(&str, &str, &str)] = &[
];
