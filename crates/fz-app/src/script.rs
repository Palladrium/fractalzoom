//! Automatik für UI-Tests: `fractalzoom --script <datei.json> --out <ordner>`.
//!
//! Die Skriptdatei enthält eine Liste von Aktionen, die nacheinander (je Frame höchstens eine) ausgeführt
//! werden. Nach jeder Aktion wartet die Automatik zwei Frames, damit das Layout steht. Ein Protokoll landet in
//! `<ordner>/script-log.txt`. Am Ende (oder bei `quit`) beendet sich das Programm.
//!
//! Beispiel:
//! ```json
//! { "window": [1280, 800],
//!   "actions": [
//!     {"do": "formula", "id": "burning_ship"},
//!     {"do": "wait_done", "timeout_ms": 20000},
//!     {"do": "screenshot", "file": "burning_ship.png"}
//!   ] }
//! ```

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fz_color::Coloring;
use fz_core::LocationDto;
use serde::Deserialize;

/// Eine Aktion. Koordinaten `x`, `y` beziehen sich auf das gerenderte Bild als Bruchteil (0…1).
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    /// Fraktal wählen (Schlüssel wie in Dateien, z. B. `"burning_ship"`).
    Formula {
        id: String,
    },
    /// Ort setzen (Location-DTO wie in .fzl-Dateien).
    Location {
        dto: LocationDto,
    },
    /// Zoomen um `factor` an Bildstelle (`x`, `y` als Bruchteil des Bildes).
    ZoomAt {
        x: f64,
        y: f64,
        factor: f64,
    },
    /// Verschieben um Bildpixel (Inhalt folgt der Maus: dx > 0 = nach rechts ziehen).
    Pan {
        dx: f64,
        dy: f64,
    },
    /// Wie ein Doppelklick an Bildstelle (`x`, `y` als Bruchteil): 4× hinein, zentriert, animiert.
    DoubleClick {
        x: f64,
        y: f64,
    },
    /// Wie ein Rechtsklick an Bildstelle: 4× heraus, animiert.
    RightClick {
        x: f64,
        y: f64,
    },
    /// Echtes Mausrad über die Eingabeschicht (`lines` > 0 = hinein) an Bildstelle `x`, `y` (Bruchteil).
    MouseWheel {
        x: f32,
        y: f32,
        lines: f32,
    },
    /// Ziehen mit der linken Maustaste von (`x0`,`y0`) nach (`x1`,`y1`); `shift` = Rahmen-Zoom.
    MouseDrag {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        #[serde(default)]
        shift: bool,
    },
    /// Mausklick (`button`: `left`, `right`, `middle`), optional mit Alt.
    MouseClick {
        x: f32,
        y: f32,
        #[serde(default = "left")]
        button: String,
        #[serde(default)]
        alt: bool,
    },
    /// Klick an eine Fensterstelle (Punkte ab der linken oberen Ecke), z. B. auf Knöpfe und Menüs.
    ScreenClick {
        x: f32,
        y: f32,
    },
    /// Zeiger an eine Fensterstelle bewegen (Untermenüs öffnen, Tooltips).
    ScreenHover {
        x: f32,
        y: f32,
    },
    /// Mausrad an einer Fensterstelle (Punkte), z. B. um die Seitenleiste zu scrollen (`lines` > 0 = nach oben).
    ScreenWheel {
        x: f32,
        y: f32,
        lines: f32,
    },
    /// Doppelklick über die Eingabeschicht.
    MouseDoubleClick {
        x: f32,
        y: f32,
    },
    /// Viele schnelle Zoomschritte (Belastungstest).
    RapidZoom {
        count: u32,
    },
    /// Reiter der Seitenleiste: `fraktale`, `farben`, `orte`, `ansicht`.
    Tab {
        name: String,
    },
    /// Seitenleiste ein/aus.
    Panel {
        open: bool,
    },
    /// Dialog öffnen: `export`, `settings`, `help`, `about`, `fractal_menu`, `none`.
    Dialog {
        name: String,
    },
    /// Verlaufsvorlage nach Namen.
    Preset {
        name: String,
    },
    /// Komplette Färbung.
    Coloring {
        value: Coloring,
    },
    /// Erkundungsauflösung: `720p`, `1080p`, `1440p`, `4K`.
    Resolution {
        value: String,
    },
    /// Darstellung: `dark` / `light`.
    Theme {
        value: String,
    },
    /// Fenstergröße (logische Punkte).
    WindowSize {
        w: f32,
        h: f32,
    },
    /// Fenster minimieren/wiederherstellen.
    Minimize {
        value: bool,
    },
    /// Julia-Modus mit Parameter.
    Julia {
        re: f64,
        im: f64,
    },
    /// Sehenswürdigkeit nach Namen.
    Landmark {
        name: String,
    },
    /// Entdecken-Vorschläge öffnen.
    Discover,
    /// Entdecken-Leiste ein- (`true`) bzw. ausklappen.
    DiscoverCollapse {
        collapsed: bool,
    },
    /// „Zum nächsten Minibrot“ (Taste M); `wait_done` wartet auch auf die Suche.
    /// Seit V2 öffnet die Suche die Zielwahl; `choose` wählt danach automatisch (`minibrot` = Standard
    /// wie V1, `julia`, `double`, `4`, `8`; `none` = Zielwahl offen lassen).
    Minibrot {
        #[serde(default)]
        choose: Option<String>,
    },
    /// Ersthinweis zeigen/verbergen.
    Hint {
        show: bool,
    },
    /// Automatische Iterationen ein/aus.
    AutoIterations {
        on: bool,
    },
    /// Lesezeichen für den aktuellen Ort anlegen.
    BookmarkAdd {
        name: String,
    },
    /// Zurück/Vor im Verlauf.
    Back,
    Forward,
    /// Bild exportieren (wartet bis fertig, wenn `wait`). Größe und Kantenglättung kommen nur aus der
    /// Aktion (`resolution` bzw. `width` × `height`, `supersample`), nie aus den gespeicherten Werten
    /// des Dialogs; der Dialog bleibt zu. `timeout_ms`: Frist für `wait` (Standard 110 s).
    Export {
        file: String,
        #[serde(default = "default_res")]
        resolution: String,
        /// Eigene Größe statt `resolution` (beide nötig).
        #[serde(default)]
        width: Option<u32>,
        #[serde(default)]
        height: Option<u32>,
        #[serde(default = "one")]
        supersample: u32,
        #[serde(default)]
        sixteen_bit: bool,
        #[serde(default = "yes")]
        wait: bool,
        #[serde(default)]
        timeout_ms: Option<u64>,
    },
    /// Laufenden Export abbrechen.
    CancelExport,
    /// Zoomvideo von der Übersicht (oder `start_zoom_log10`) bis zur aktuellen Stelle nach `<out>/<file>`
    /// (`format`: `mp4`, `png` = Ordner, `ffmpeg`; `colors`: `uniform`, `view`). Wartet, wenn `wait`.
    Video {
        file: String,
        #[serde(default = "default_res")]
        resolution: String,
        #[serde(default = "default_fps")]
        fps: u32,
        #[serde(default = "default_video_s")]
        duration_s: f64,
        #[serde(default)]
        start_zoom_log10: Option<f64>,
        #[serde(default = "default_video_format")]
        format: String,
        #[serde(default)]
        quality: String,
        #[serde(default)]
        colors: String,
        /// Richtung: `"in"` (Standard, hineinzoomen) oder `"out"`/`"heraus"` (herauszoomen).
        #[serde(default)]
        direction: String,
        /// Farbanimation mitrendern: Verschiebung des Verlaufs je Sekunde (z. B. 0.05); fehlt = aus.
        #[serde(default)]
        color_animation: Option<f64>,
        #[serde(default = "yes")]
        wait: bool,
    },
    /// Laufendes Video abbrechen.
    CancelVideo,
    /// Warten, bis das laufende Video fertig ist (oder `timeout_ms` vergangen sind).
    WaitVideo {
        #[serde(default = "default_video_timeout")]
        timeout_ms: u64,
    },
    /// Stand aller Hintergrundaufträge (Video, Bild, Minibrot-Suche) ins Protokoll.
    TaskStatus,
    /// Reiter „Orte“: Orte aller Fraktale zeigen (`true`) oder nur die des aktuellen.
    PlacesAll {
        on: bool,
    },
    /// Julia-Ort: den Punkt c in der Parameterebene zeigen („c im Mandelbrot zeigen“).
    ShowC,
    /// Aktuellen Ort (Formel, Zoom, Iterationen, Julia, Drehung, Parameter) und Verlauf ins Protokoll.
    LogLocation,
    /// Eine Menü-Aktion ausführen (Name wie in `ui_menu::MenuAction`, z. B. `"ZoomIn"`, `"BoxZoom"`).
    Menu {
        name: String,
    },
    /// Fertige Aufträge im Aufgaben-Kasten schließen.
    TaskDismissAll,
    /// Laufende Minibrot-Suche abbrechen.
    CancelMinibrot,
    /// Warten, bis die Ansicht fertig ist (und Vorschaubilder geladen sind).
    WaitDone {
        #[serde(default = "default_timeout")]
        timeout_ms: u64,
    },
    /// Feste Wartezeit.
    WaitMs {
        ms: u64,
    },
    /// Bildschirmfoto des Fensters als PNG nach `<out>/<file>`.
    Screenshot {
        file: String,
    },
    /// Taste über die Eingabeschicht (egui-Name, z. B. `"J"`, `"F1"`, `"Escape"`, `"ArrowLeft"`), optional
    /// mit Strg/Umschalt/Alt.
    Key {
        name: String,
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        alt: bool,
    },
    /// Ort aus Datei öffnen (.fzl, .json, .png) wie per Drag & Drop; relativ zu `<out>` oder absolut.
    OpenFile {
        path: String,
    },
    /// Ort als .fzl nach `<out>/<file>` speichern (wie „Speichern…“ ohne Dateidialog).
    SaveLocation {
        file: String,
    },
    /// Ort als Text kopieren und gleich wieder einfügen (Zwischenablage-Weg ohne Systemzwischenablage).
    CopyPasteLocation,
    /// Lesezeichen Nr. `index` (0 = neuestes) öffnen, umbenennen oder löschen.
    BookmarkOpen {
        index: usize,
    },
    BookmarkRename {
        index: usize,
        name: String,
    },
    BookmarkDelete {
        index: usize,
    },
    /// Einstellungen ändern (nur angegebene Felder) und an die Engine geben.
    Settings {
        #[serde(default)]
        ui_scale: Option<f32>,
        /// `auto` oder `cpu`
        #[serde(default)]
        compute: Option<String>,
        #[serde(default)]
        cpu_threads: Option<usize>,
        #[serde(default)]
        submit_ms: Option<f32>,
        /// „Tiefzoom: Schnell“
        #[serde(default)]
        fast_deep_zoom: Option<bool>,
        /// Sprache der Oberfläche: `auto`, `de`, `en` (wirkt sofort)
        #[serde(default)]
        language: Option<String>,
    },
    /// Reiter „Farben“: alle einklappbaren Gruppen öffnen (`true`) oder schließen.
    ColorGroups {
        open: bool,
    },
    /// „Farben laufen lassen“ ein/aus.
    ColorCycle {
        on: bool,
    },
    /// Bildzeiten seit dem letzten Aufruf ins Protokoll (Abstand zwischen Frames und Rechenzeit des
    /// UI-Threads je Frame) und neu beginnen.
    FrameStats,
    /// Text ins Protokoll.
    Log {
        text: String,
    },
    /// Entdecken V2: „Was ist hier?“ starten (`wait_done` wartet auf das Ende der Suche).
    WhatIsHere,
    /// Zielwahl: Karte wählen (`kind`: `julia`, `double`, `4`, `8`, `minibrot`).
    ChooseTarget {
        kind: String,
    },
    /// Zielwahl zur ersten Minibrot-Markierung von „Was ist hier?“ öffnen (`index` = n-te Markierung).
    OpenFeature {
        #[serde(default)]
        index: usize,
        /// `minibrot` oder `spiral`
        #[serde(default = "mini")]
        kind: String,
    },
    /// „Form verdoppeln“ an Bildstelle (`x`, `y` als Bruchteil des Bildes), ohne Mausweg.
    DoubleAt {
        x: f64,
        y: f64,
    },
    /// Stufe der Vorschau (1 = doppelt, 2 = vierfach, 3 = achtfach).
    DoubleStage {
        k: u32,
    },
    /// „Form verdoppeln“: Los.
    DoubleGo,
    /// „Zum Spiralzentrum“.
    Spiral,
    /// Spiralflug an/aus.
    SpiralFlight {
        on: bool,
    },
    /// Interessant-Karte an/aus.
    InterestMap {
        on: bool,
    },
    /// Expertenmodus an/aus.
    Expert {
        on: bool,
    },
    /// Live-Hinweis anklicken (Zielwahl zum Minibrot).
    HintFollow,
    /// Zeiger über die n-te Markierung von „Was ist hier?“ bewegen (Tooltip-Bildschirmfotos).
    HoverFeature {
        #[serde(default)]
        index: usize,
        #[serde(default = "mini")]
        kind: String,
    },
    /// Stand der Entdecken-Werkzeuge ins Protokoll.
    DiscoverStatus,
    /// Text wie aus der Zwischenablage einfügen (z. B. KFR-Ort).
    PasteText {
        text: String,
    },
    /// Entdecken Welle 2: Vielfalt-Galerie an der Ansicht neu starten (Budget optional), Fenster
    /// öffnen; `wait` wartet bis zum Ende des Laufs.
    Vielfalt {
        #[serde(default)]
        seconds: Option<f64>,
        #[serde(default)]
        evaluations: Option<u32>,
        #[serde(default)]
        wait: bool,
    },
    /// Galerie: mit dem vorhandenen Archiv weitersuchen.
    VielfaltResume {
        #[serde(default)]
        wait: bool,
    },
    /// Galerie-Fenster öffnen/schließen (die Suche läuft weiter).
    VielfaltOpen {
        open: bool,
    },
    /// Galerie-Filter: Symmetrie-Ordnung (1 = keine, 2, 3, 4, 6, 8; fehlt = alle) und Feinheit (0–3).
    VielfaltFilter {
        #[serde(default)]
        symmetry: Option<u32>,
        #[serde(default)]
        dimension: Option<u8>,
    },
    /// Galerie: zur Karte in Zeile `row` (Strukturtyp 0–4) und Spalte `col` (Tiefe 0–3) fliegen.
    VielfaltFly {
        row: usize,
        col: usize,
    },
    /// Galerie: Karte unter „Meine Fundorte“ speichern.
    VielfaltSave {
        row: usize,
        col: usize,
    },
    /// Galerie: Varianten eines Felds zeigen.
    VielfaltVariants {
        row: usize,
        col: usize,
    },
    /// Galerie: jede Elite als PNG und alle als JSON nach `<out>/<dir>` (Prüfung, Ortssuche).
    VielfaltExport {
        dir: String,
    },
    /// Autopilot an/aus.
    Autopilot {
        on: bool,
    },
    /// Autopilot: „Gefällt mir“, „Zurück“, Pause, Abenteuerlust (0–1), „Als Video speichern“.
    AutopilotLike,
    AutopilotBack,
    AutopilotPause {
        on: bool,
    },
    AutopilotAdventure {
        value: f32,
    },
    AutopilotVideo,
    /// Warten, bis der Autopilot `stations` Stationen hat (oder `timeout_ms`).
    WaitAutopilot {
        stations: usize,
        #[serde(default = "default_timeout")]
        timeout_ms: u64,
    },
    /// „Symmetrie aufbauen“ an/aus; `wait_done` wartet auf die Vorschläge.
    Morph {
        on: bool,
    },
    /// Vorschlag Nr. `index` (0 = bester) wählen.
    MorphChoose {
        #[serde(default)]
        index: usize,
    },
    /// „n Schritte automatisch“.
    MorphAuto {
        n: u32,
    },
    /// Warten, bis die Galerie fertig ist (`timeout_ms`).
    WaitVielfalt {
        #[serde(default = "default_video_timeout")]
        timeout_ms: u64,
    },
    /// Programm beenden.
    Quit,
}

fn mini() -> String {
    "minibrot".into()
}
fn left() -> String {
    "left".into()
}
fn default_res() -> String {
    "720p".into()
}
fn one() -> u32 {
    1
}
fn yes() -> bool {
    true
}
fn default_fps() -> u32 {
    30
}
fn default_video_s() -> f64 {
    4.0
}
fn default_video_format() -> String {
    "mp4".into()
}
fn default_video_timeout() -> u64 {
    300_000
}

fn default_timeout() -> u64 {
    30_000
}

#[derive(Clone, Debug, Deserialize)]
pub struct Script {
    /// Fenstergröße beim Start (logische Punkte).
    #[serde(default)]
    pub window: Option<[f32; 2]>,
    pub actions: Vec<Action>,
}

impl Script {
    pub fn load(path: &Path) -> Result<Script, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Skript {}: {e}", path.display()))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("Skript {}: {e}", path.display()))
    }
}

/// Worauf die Automatik gerade wartet.
pub enum Wait {
    None,
    Frames(u32),
    Until(Instant),
    Done {
        deadline: Instant,
        started: Instant,
    },
    Screenshot {
        rx: crossbeam_channel::Receiver<std::sync::Arc<egui::ColorImage>>,
        /// Für erneute Anforderungen: Ein Bild, das ausfällt (Bildfläche gerade nicht verfügbar, GPU
        /// belegt), liefert keinen Rückruf; dann wird nach `retry` noch einmal angefordert.
        tx: crossbeam_channel::Sender<std::sync::Arc<egui::ColorImage>>,
        file: PathBuf,
        deadline: Instant,
        retry: Instant,
    },
    Export {
        deadline: Instant,
    },
    /// Bis das Zoomvideo fertig ist.
    Video {
        deadline: Instant,
    },
    /// Bis alle künstlichen Eingaben verarbeitet sind.
    Inject {
        deadline: Instant,
    },
    /// Entdecken Welle 2: bis die Vielfalt-Galerie fertig ist.
    Gallery {
        deadline: Instant,
    },
    /// Entdecken Welle 2: bis der Autopilot so viele Stationen hat.
    Autopilot {
        stations: usize,
        deadline: Instant,
    },
}

pub struct ScriptRunner {
    pub actions: Vec<Action>,
    pub next: usize,
    pub wait: Wait,
    pub out_dir: PathBuf,
    log: Option<std::fs::File>,
    t0: Instant,
    pub failures: u32,
}

impl ScriptRunner {
    pub fn new(script: Script, out_dir: PathBuf) -> ScriptRunner {
        let _ = std::fs::create_dir_all(&out_dir);
        let log = std::fs::File::create(out_dir.join("script-log.txt")).ok();
        let mut r = ScriptRunner {
            actions: script.actions,
            next: 0,
            wait: Wait::Frames(5),
            out_dir,
            log,
            t0: Instant::now(),
            failures: 0,
        };
        r.log(&format!("Skript mit {} Aktionen gestartet", r.actions.len()));
        r
    }

    pub fn log(&mut self, msg: &str) {
        let line = format!("[{:8.3} s] {msg}\n", self.t0.elapsed().as_secs_f64());
        log::info!("{}", line.trim_end());
        if let Some(f) = &mut self.log {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
    }

    pub fn fail(&mut self, msg: &str) {
        self.failures += 1;
        self.log(&format!("FEHLER: {msg}"));
    }

    pub fn take_next(&mut self) -> Option<Action> {
        let a = self.actions.get(self.next).cloned();
        if a.is_some() {
            self.next += 1;
        }
        a
    }

    pub fn wait_done(&mut self, timeout_ms: u64) {
        let now = Instant::now();
        self.wait = Wait::Done { deadline: now + Duration::from_millis(timeout_ms), started: now };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_scripts_parse() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts");
        let mut n = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "json") {
                Script::load(&p).unwrap_or_else(|e| panic!("{e}"));
                n += 1;
            }
        }
        assert!(n >= 3, "zu wenige Beispielskripte");
    }

    #[test]
    fn parse_actions() {
        let s: Script = serde_json::from_str(
            r#"{"window":[1280,800],"actions":[{"do":"formula","id":"mandelbrot"},{"do":"zoom_at","x":0.5,"y":0.5,"factor":4},
            {"do":"wait_done"},{"do":"screenshot","file":"a.png"},{"do":"export","file":"b.png"},{"do":"quit"}]}"#,
        )
        .unwrap();
        assert_eq!(s.actions.len(), 6);
        assert!(matches!(s.actions[2], Action::WaitDone { timeout_ms: 30_000 }));
        assert!(serde_json::from_str::<Script>(r#"{"actions":[{"do":"fliegen"}]}"#).is_err());
    }
}
