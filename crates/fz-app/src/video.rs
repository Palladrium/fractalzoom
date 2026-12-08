//! „Zoomvideo erstellen“: Dialog, laufender Auftrag, Automatik (Roadmap M6, ADR 003).
//!
//! Die Arbeit macht `fz-video` in einem eigenen Thread. Die Oberfläche reicht dessen Bildaufträge bei der
//! Engine ein ([`VideoJob::pump`], einmal pro Frame) und zeigt Phase, Fortschritt und Restzeit.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use fz_i18n::{tr, trf};
use fz_video::{ColorMode, OutputKind, Quality, VideoJob, VideoOutput, VideoPhase, VideoSettings};

use crate::app::{App, Dialog};
use crate::settings::Resolution;
use crate::theme::{self, icon};

/// Startpunkt der Fahrt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartChoice {
    /// Gesamtansicht des Fraktals.
    Overview,
    /// Eigener Startzoom (`start_zoom_log10`).
    Custom,
}

/// Einstellungen im Dialog (nur für diese Sitzung).
#[derive(Clone, Debug)]
pub struct VideoOptions {
    pub resolution: Resolution,
    pub fps: u32,
    pub duration_s: f64,
    pub output: OutputKind,
    pub quality: Quality,
    pub color_mode: ColorMode,
    pub smooth: bool,
    pub start: StartChoice,
    pub start_zoom_log10: f64,
    pub file_name: String,
    pub folder: Option<PathBuf>,
    pub ffmpeg_args: String,
    /// Herauszoomen (Ziel → Start) statt hineinzoomen.
    pub reverse: bool,
    /// Farbanimation („Farben laufen lassen“) mitrendern.
    pub animate_colors: bool,
    /// Tempo der Farbanimation: Verschiebung des Verlaufs je Sekunde.
    pub anim_speed: f64,
}

impl Default for VideoOptions {
    fn default() -> Self {
        VideoOptions {
            resolution: Resolution::R1080,
            fps: 30,
            duration_s: 30.0,
            output: OutputKind::Mp4,
            quality: Quality::VeryGood,
            color_mode: ColorMode::Uniform,
            smooth: true,
            start: StartChoice::Overview,
            start_zoom_log10: 0.0,
            file_name: String::new(),
            folder: None,
            ffmpeg_args: String::new(),
            reverse: false,
            animate_colors: false,
            anim_speed: 0.05,
        }
    }
}

/// Zustand: Optionen, laufender Auftrag, letztes Ergebnis.
#[derive(Default)]
pub struct VideoUi {
    pub opts: VideoOptions,
    pub job: Option<VideoJob>,
    /// Letzter Fortschritt (bleibt nach dem Ende für die Anzeige).
    pub last_progress: Option<fz_video::VideoProgress>,
    pub result: Option<Result<VideoOutput, String>>,
    /// `ffmpeg.exe` im PATH (beim Öffnen des Dialogs gesucht).
    pub ffmpeg: Option<PathBuf>,
    pub started: Option<Instant>,
}

impl VideoUi {
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    /// Fortschritt des laufenden Videos (für die Statuszeile).
    pub fn running(&self) -> Option<fz_video::VideoProgress> {
        self.job.as_ref().map(|j| j.progress())
    }

    /// Beim Beenden: abbrechen und auf den Video-Thread warten (löscht angefangene Dateien).
    pub fn shutdown(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel();
            drop(j);
        }
    }
}

/// Standardordner: `Videos\Fractalzoom` (Known Folder, folgt OneDrive-Umleitungen).
pub fn videos_dir() -> PathBuf {
    if let Some(p) = known_videos_dir() {
        return p.join("Fractalzoom");
    }
    if let Some(up) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(up).join("Videos").join("Fractalzoom");
    }
    std::env::temp_dir().join("Fractalzoom")
}

#[cfg(windows)]
fn known_videos_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Videos, SHGetKnownFolderPath};
    let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: gültige GUID, Ausgabezeiger auf lokale Variable; Speicher wird mit CoTaskMemFree freigegeben.
    unsafe {
        let hr = SHGetKnownFolderPath(&FOLDERID_Videos, 0, std::ptr::null_mut(), &mut p);
        if hr < 0 || p.is_null() {
            if !p.is_null() {
                CoTaskMemFree(p as *const _);
            }
            return None;
        }
        let mut len = 0usize;
        while *p.add(len) != 0 {
            len += 1;
        }
        let s = std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, len));
        CoTaskMemFree(p as *const _);
        let path = PathBuf::from(s);
        path.is_dir().then_some(path)
    }
}

#[cfg(not(windows))]
fn known_videos_dir() -> Option<PathBuf> {
    None
}

/// Name ohne Endung, z. B. „Fractalzoom Mandelbrot 2026-12-04 15-30-12“.
pub fn default_file_name(loc: &fz_core::Location) -> String {
    crate::paths::sanitize_file_name(&format!(
        "Fractalzoom {} {}",
        tr(loc.formula.info().name),
        crate::win::local_timestamp()
    ))
}

/// Ziel ohne Überschreiben: `Name.mp4` bzw. Ordner `Name` (sonst „Name (2)“ …).
pub fn unique_target(folder: &Path, name: &str, kind: OutputKind) -> PathBuf {
    let mut stem = crate::paths::sanitize_file_name(name.trim());
    for ext in [".mp4", ".MP4"] {
        if let Some(s) = stem.strip_suffix(ext) {
            stem = s.to_string();
        }
    }
    let make = |s: &str| match kind {
        OutputKind::PngSequence => folder.join(s),
        _ => folder.join(format!("{s}.mp4")),
    };
    let mut p = make(&stem);
    let mut i = 2;
    while p.exists() && i < 1000 {
        p = make(&format!("{stem} ({i})"));
        i += 1;
    }
    p
}

/// Dauer als Text für die Längenwahl („45 s“, „2 min“, „1 min 30 s“).
fn length_text(s: f64) -> String {
    let s = s.round() as u64;
    match (s / 60, s % 60) {
        (0, r) => format!("{r} s"),
        (m, 0) => format!("{m} min"),
        (m, r) => format!("{m} min {r} s"),
    }
}

impl App {
    pub fn open_video_dialog(&mut self) {
        if self.video.job.is_none() {
            self.video.opts.file_name = default_file_name(&self.loc);
            self.video.result = None;
            self.video.last_progress = None;
            // Startzoom „eigener Wert“ vorbelegen: Mitte zwischen Übersicht und Ziel
            let ov = fz_video::overview_zoom(&self.loc) * std::f64::consts::LOG10_2;
            let end = self.loc.zoom_log10();
            if self.video.opts.start_zoom_log10 >= end - 0.31
                || self.video.opts.start_zoom_log10 < ov
            {
                self.video.opts.start_zoom_log10 = ((ov + end) / 2.0).max(ov).floor();
            }
            // Farbanimation: an, wenn sie in der Ansicht läuft; Tempo wie dort
            self.video.opts.animate_colors = self.color_cycle;
            self.video.opts.anim_speed = self.settings.color_cycle_speed as f64;
        }
        self.video.ffmpeg = fz_video::find_ffmpeg();
        if self.video.opts.output == OutputKind::Ffmpeg && self.video.ffmpeg.is_none() {
            self.video.opts.output = OutputKind::Mp4;
        }
        self.dialog = Dialog::Video;
    }

    fn video_folder(&self) -> PathBuf {
        self.video
            .opts
            .folder
            .clone()
            .filter(|p| p.is_dir())
            .unwrap_or_else(videos_dir)
    }

    /// Einstellungen für `fz-video` aus dem Dialog und der aktuellen Stelle.
    pub fn video_settings(&self, path: PathBuf) -> VideoSettings {
        let o = &self.video.opts;
        let mut end = self.loc.clone();
        let [w, h] = o.resolution.size();
        end.ensure_precision(h * 2);
        let mut s = VideoSettings::new(end, self.coloring.clone(), path);
        s.width = w;
        s.height = h;
        s.fps = o.fps;
        s.duration_s = o.duration_s;
        s.smooth = o.smooth;
        s.output = o.output;
        s.quality = o.quality;
        s.color_mode = o.color_mode;
        if o.start == StartChoice::Custom {
            s.start_zoom_log2 = o.start_zoom_log10 / std::f64::consts::LOG10_2;
        }
        s.ffmpeg_exe = self.video.ffmpeg.clone();
        s.ffmpeg_extra_args = o.ffmpeg_args.clone();
        s.reverse = o.reverse;
        s.color_animation = (o.animate_colors && o.anim_speed != 0.0).then_some(o.anim_speed);
        // Färbung je Videobild (Farbanimation, ruhiges Leuchten) auf der Grafikkarte, außer im CPU-Modus
        s.gpu_color = self.settings.compute != crate::settings::ComputeChoice::Cpu;
        s
    }

    /// Startet das Video. Fehler (ungültige Einstellungen) als Text.
    pub fn start_video(&mut self, path: PathBuf) -> Result<(), String> {
        if self.video.job.is_some() {
            return Err(tr("Es läuft bereits ein Video.").into());
        }
        let s = self.video_settings(path);
        // Der Video-Thread reicht seine Bildaufträge selbst ein: läuft auch bei minimiertem Fenster weiter.
        let job = VideoJob::start_with_engine(s, self.engine().submitter())?;
        self.video.job = Some(job);
        self.video.result = None;
        self.video.last_progress = None;
        self.video.started = Some(Instant::now());
        Ok(())
    }

    pub fn cancel_video(&mut self) {
        if let Some(j) = &self.video.job {
            j.cancel();
        }
    }

    /// Jeden Frame: Aufträge an die Engine geben, Ende erkennen, Meldungen zeigen.
    pub fn poll_video(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.video.job else {
            return;
        };
        if let Some(engine) = &self.engine {
            job.pump(engine);
        }
        self.video.last_progress = Some(job.progress());
        if let Some(r) = job.take_result() {
            self.video.job = None;
            match &r {
                Ok(o) => {
                    for w in &o.warnings {
                        self.toasts.warn(w.clone());
                    }
                    let text = if o.kind == OutputKind::PngSequence {
                        trf!("PNG-Bildfolge gespeichert: {}", o.path.display())
                    } else {
                        trf!("Video gespeichert: {}", o.path.display())
                    };
                    self.toasts.success(text);
                    let o = o.clone();
                    self.task_video_finished(&o);
                    let t = &o.timings;
                    log::info!(
                        "Video fertig: {} Bilder, {} Schlüsselbilder {}×{}, gesamt {:.1} s (Vorschau {:.1} s, Engine {:.1} s, Warten {:.1} s, Färben {:.1} s, je Videobild {:.1} s {}, Ringe {} ({:.0} %), Zusammensetzen {:.1} s, Kodieren {:.1} s), {}",
                        t.frames,
                        t.keyframes,
                        t.keyframe_size.0,
                        t.keyframe_size.1,
                        t.total_s,
                        t.prepass_s,
                        t.keyframe_render_s,
                        t.keyframe_wait_s,
                        t.colorize_s,
                        t.frame_color_s,
                        t.frame_color_backend,
                        t.ring_levels,
                        t.ring_saved * 100.0,
                        t.assemble_s,
                        t.encode_s,
                        o.encoder
                    );
                }
                Err(e) if e == "Abgebrochen." => {}
                Err(e) => self.toasts.error(format!("Video: {e}")),
            }
            self.video.result = Some(r);
        } else {
            // Etwa 30 Hz: Bildaufträge des Videos werden ohne lange Wartezeit eingereicht.
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    // --------------------------------------------------------------------------------------------
    // Dialog

    pub fn video_dialog(&mut self, ctx: &egui::Context) {
        let busy = self.video.job.is_some();
        let mut start = false;
        let mut close = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("video-dialog")).frame(crate::ui_dialogs::dialog_frame(ctx)).show(ctx, |ui| {
            let p = theme::pal(ui);
            ui.set_width(600.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::FILM_STRIP).size(22.0).color(p.accent));
                ui.label(RichText::new(tr("Zoomvideo erstellen")).heading());
            });
            // Läuft ein Video, zeigt der Dialog dessen Einstellungen (nicht die der aktuellen Ansicht).
            let running: Option<VideoSettings> = self.video.job.as_ref().map(|j| j.settings.clone());
            let intro = match &running {
                Some(s) => trf!(
                    "Dieses Video wird gerade erstellt: {}, Ziel-Zoom {}. Du kannst weiter erkunden – es läuft im Hintergrund weiter.",
                    tr(s.end.formula.info().name),
                    theme::zoom_label(s.end.zoom_log10())
                ),
                None => tr("Fährt von weit draußen bis genau zu dieser Stelle hinein (oder heraus). Die Farben bleiben während der ganzen Fahrt ruhig.").to_string(),
            };
            theme::hint(ui, &intro);
            ui.add_space(8.0);
            let target = running.as_ref().map(|s| s.end.clone()).unwrap_or_else(|| self.loc.clone());
            let end_l10 = target.zoom_log10();
            let ov_l10 = fz_video::overview_zoom(&target) * std::f64::consts::LOG10_2;
            let run_start_l10 = running.as_ref().map(|s| s.start_zoom_log2 * std::f64::consts::LOG10_2);
            let folder = self.video_folder();
            let ffmpeg = self.video.ffmpeg.clone();
            let mut new_folder: Option<PathBuf> = None;
            let o = &mut self.video.opts;
            // Bei großer Oberflächenskalierung oder kleinem Fenster: Optionen scrollen, Knöpfe bleiben sichtbar
            let max_h = (ui.ctx().content_rect().height() - 330.0).max(140.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                egui::Grid::new("video-grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                    ui.label(tr("Start"));
                    ui.vertical(|ui| {
                        theme::segmented(
                            ui,
                            &mut o.start,
                            &[
                                (StartChoice::Overview, tr("Gesamtansicht"), tr("Beginnt mit dem ganzen Fraktal")),
                                (StartChoice::Custom, tr("Eigener Zoom"), tr("Beginnt bei einer Vergrößerung deiner Wahl")),
                            ],
                        );
                        let from = if let Some(f) = run_start_l10 {
                            f
                        } else if o.start == StartChoice::Custom {
                            ui.horizontal(|ui| {
                                ui.label("Zoom 10^");
                                ui.add(
                                    egui::DragValue::new(&mut o.start_zoom_log10)
                                        .range(ov_l10.floor()..=(end_l10 - 0.31).max(ov_l10))
                                        .speed(0.05)
                                        .max_decimals(1),
                                );
                            });
                            o.start_zoom_log10
                        } else {
                            ov_l10
                        };
                        let ziel = if running.is_some() {
                            tr("Ziel = Ort beim Start des Videos")
                        } else {
                            tr("Ziel = aktuelle Ansicht")
                        };
                        theme::hint(
                            ui,
                            &trf!("von Zoom {} bis {} ({})", theme::zoom_label(from), theme::zoom_label(end_l10), ziel),
                        );
                    });
                    ui.end_row();

                    ui.label(tr("Richtung"));
                    theme::segmented(
                        ui,
                        &mut o.reverse,
                        &[
                            (false, tr("Hineinzoomen"), tr("Von der Übersicht bis zum Ziel hinein")),
                            (true, tr("Herauszoomen"), tr("Vom Ziel aus heraus bis zur Übersicht (dieselben Bilder rückwärts)")),
                        ],
                    );
                    ui.end_row();

                    ui.label(tr("Länge"));
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Slider::new(&mut o.duration_s, 2.0..=600.0)
                                    .logarithmic(true)
                                    .custom_formatter(|v, _| length_text(v))
                                    .custom_parser(|s| {
                                        let t = s.trim().trim_end_matches('s').trim().replace(',', ".");
                                        t.parse::<f64>().ok()
                                    }),
                            );
                            for (v, l) in [(10.0, "10 s"), (30.0, "30 s"), (60.0, "1 min"), (120.0, "2 min")] {
                                if ui.add(egui::Button::new(l).frame_when_inactive(false)).clicked() {
                                    o.duration_s = v;
                                }
                            }
                        });
                        theme::toggle_switch(ui, &mut o.smooth, tr("Sanft anfahren und abbremsen"));
                    });
                    ui.end_row();

                    ui.label(tr("Farbanimation"));
                    ui.vertical(|ui| {
                        theme::toggle_switch(ui, &mut o.animate_colors, tr("Farben laufen lassen (mitrendern)"))
                            .on_hover_text(tr("Die Farben wandern während des Videos durch den Verlauf – wie „Farben laufen lassen“ im Reiter „Farben“."));
                        if o.animate_colors {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(tr("Tempo")).color(p.text_weak));
                                ui.add(
                                    egui::Slider::new(&mut o.anim_speed, 0.005..=0.5)
                                        .logarithmic(true)
                                        .custom_formatter(|v, _| trf!("{} je Sekunde", fz_i18n::dec(v, 3)))
                                        // Komma und Punkt als Dezimaltrennzeichen
                                        .custom_parser(|s| s.split_whitespace().next()?.replace(',', ".").parse().ok()),
                                )
                                .on_hover_text(tr("Wie weit sich die Farben je Sekunde Video verschieben (1 = einmal durch den ganzen Verlauf)."));
                            });
                            theme::hint(ui, tr("Jedes Videobild wird neu gefärbt (auf der Grafikkarte, im CPU-Modus deutlich langsamer)."));
                        }
                        if fz_video::colors::scale_dependent(&self.coloring) {
                            theme::hint(ui, tr("Leuchten, Kanten und Relief werden für jedes Videobild im passenden Maßstab gefärbt – sie bleiben im Video ruhig."));
                        }
                    });
                    ui.end_row();

                    ui.label(tr("Bildrate"));
                    theme::segmented(
                        ui,
                        &mut o.fps,
                        &[
                            (30, tr("30 Bilder/s"), tr("Üblich, kleinere Datei")),
                            (60, tr("60 Bilder/s"), tr("Flüssiger, doppelte Arbeit")),
                        ],
                    );
                    ui.end_row();

                    ui.label(tr("Auflösung"));
                    ui.vertical(|ui| {
                        let opts: Vec<(Resolution, &str, &str)> =
                            Resolution::ALL.iter().map(|r| (*r, r.label(), r.long_label())).collect();
                        theme::segmented(ui, &mut o.resolution, &opts);
                    });
                    ui.end_row();

                    ui.label(tr("Format"));
                    ui.vertical(|ui| {
                        let mut formats = vec![
                            (OutputKind::Mp4, "MP4 (H.264)", tr("Video-Datei über Windows Media Foundation – spielt überall")),
                            (OutputKind::PngSequence, tr("PNG-Bildfolge"), tr("Ein verlustfreies Bild pro Videobild, zum Weiterverarbeiten")),
                        ];
                        if ffmpeg.is_some() {
                            formats.push((OutputKind::Ffmpeg, tr("MP4 über ffmpeg"), tr("Nutzt dein installiertes ffmpeg.exe")));
                        }
                        theme::segmented(ui, &mut o.output, &formats);
                        if o.output != OutputKind::PngSequence {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(tr("Qualität")).color(p.text_weak));
                                let [w, h] = o.resolution.size();
                                let mb = |q| format!("{:.0} Mbit/s", fz_video::encode::bitrate(w, h, o.fps, q) as f64 / 1e6);
                                let (g, v, m) = (mb(Quality::Good), mb(Quality::VeryGood), mb(Quality::Max));
                                // Anzeige übersetzt; die Kennungen der Automatik (`gut`, `sehr gut`, `maximal`) bleiben
                                theme::segmented(
                                    ui,
                                    &mut o.quality,
                                    &[
                                        (Quality::Good, tr("gut"), g.as_str()),
                                        (Quality::VeryGood, tr("sehr gut"), v.as_str()),
                                        (Quality::Max, tr("maximal"), m.as_str()),
                                    ],
                                );
                            });
                        }
                        if o.output == OutputKind::Ffmpeg {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(tr("Zusätzliche Optionen")).color(p.text_weak))
                                    .on_hover_text(tr("Für Fortgeschrittene, z. B. „-c:v libx265 -preset slow“. Leer = ffmpeg wählt den Encoder."));
                                ui.add(egui::TextEdit::singleline(&mut o.ffmpeg_args).desired_width(260.0).hint_text(tr("z. B. -preset slow")));
                            });
                        }
                    });
                    ui.end_row();

                    ui.label(tr("Farben"));
                    ui.vertical(|ui| {
                        theme::segmented(
                            ui,
                            &mut o.color_mode,
                            &[
                                (ColorMode::Uniform, fz_i18n::trc("video", "Gleichmäßig"), tr("Jede Tiefe etwa so farbig wie die aktuelle Ansicht; Farben bleiben ruhig (empfohlen)")),
                                (ColorMode::AsView, tr("Wie in der Ansicht"), tr("Genau die Verteilung der Ansicht mit festem Startwert; tiefe Stellen können eintönig werden")),
                            ],
                        );
                        theme::hint(ui, tr("Verlauf, Phase und Innenfarbe kommen aus dem Reiter „Farben“."));
                    });
                    ui.end_row();

                    ui.label(tr("Dateiname"));
                    match &running {
                        // Laufendes Video: sein Ziel (nicht der Vorschlag für das nächste)
                        Some(r) => {
                            let name = r.path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                            ui.label(name).on_hover_text(r.path.display().to_string());
                        }
                        None => {
                            ui.add(egui::TextEdit::singleline(&mut o.file_name).desired_width(380.0));
                        }
                    }
                    ui.end_row();
                    ui.label(tr("Ordner"));
                    ui.horizontal(|ui| {
                        let s = folder.display().to_string();
                        let short = if s.chars().count() > 48 {
                            format!("…{}", s.chars().rev().take(47).collect::<Vec<_>>().into_iter().rev().collect::<String>())
                        } else {
                            s.clone()
                        };
                        ui.label(RichText::new(short).color(p.text_weak)).on_hover_text(&s);
                        if ui.button(tr("Ändern…")).clicked() {
                            let _ = std::fs::create_dir_all(&folder);
                            if let Some(d) = rfd::FileDialog::new().set_title(tr("Ordner für Videos wählen")).set_directory(&folder).pick_folder() {
                                new_folder = Some(d);
                            }
                        }
                    });
                    ui.end_row();
                });
            });
            });
            if let Some(f) = new_folder {
                self.video.opts.folder = Some(f);
            }
            ui.add_space(8.0);

            // Schätzung (für ein laufendes Video: dessen Einstellungen, ohne Dauer – die Restzeit steht unten)
            let probe = running.clone().unwrap_or_else(|| self.video_settings(PathBuf::from("schaetzung.mp4")));
            let [vw, vh] = self.explore_size();
            let view_ms_per_mpx = (self.status.last_render_ms > 0.0 && running.is_none())
                .then(|| self.status.last_render_ms as f64 / ((vw * vh) as f64 / 1e6));
            let est = fz_video::estimate(&probe, view_ms_per_mpx);
            theme::card_frame(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &est {
                    Ok(e) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{} {}",
                                icon::FILM_STRIP,
                                trf!("{} Videobilder", theme::thousands(e.frames as u64))
                            ));
                            ui.label(RichText::new("·").color(p.text_weak));
                            ui.label(format!(
                                "{} {}",
                                icon::GRID_FOUR,
                                trf!(
                                    "{} Schlüsselbilder à {} × {}",
                                    theme::thousands(e.keyframes as u64),
                                    e.keyframe_size.0,
                                    e.keyframe_size.1
                                )
                            ))
                            .on_hover_text(tr("Je Verdopplung des Zooms wird ein Bild in doppelter Auflösung gerechnet; die Videobilder entstehen daraus."));
                            ui.label(RichText::new("·").color(p.text_weak));
                            if running.is_none() {
                                let t = e
                                    .seconds
                                    .map(|s| trf!("ca. {}", theme::duration_text(s * 1000.0)))
                                    .unwrap_or_else(|| tr("Dauer unbekannt").into());
                                ui.label(format!("{} {t}", icon::TIMER))
                                    .on_hover_text(tr("Grobe Schätzung aus der Rechenzeit der aktuellen Ansicht."));
                                ui.label(RichText::new("·").color(p.text_weak));
                            }
                            ui.label(format!("{} {}", icon::HARD_DRIVES, trf!("ca. {}", theme::bytes_text(e.bytes))));
                        });
                        let speed = e.octaves_per_second * std::f64::consts::LOG10_2;
                        let speed_text = if speed > 0.0 {
                            trf!("Tempo: Faktor 10 alle {} s", fz_i18n::dec(1.0 / speed, 1))
                        } else {
                            String::new()
                        };
                        theme::hint(ui, &speed_text);
                        if e.octaves_per_second > 4.0 && running.is_none() {
                            ui.label(
                                RichText::new(format!(
                                    "{} {}",
                                    icon::WARNING,
                                    tr("Sehr schneller Zoom – wähle eine längere Dauer, damit man den Flug verfolgen kann.")
                                ))
                                .color(p.warn),
                            );
                        }
                        if let Some((_, avail)) = crate::win::memory_status()
                            && running.is_none()
                            && e.ram_bytes > avail as f64 * 0.6
                        {
                            ui.label(
                                RichText::new(format!(
                                    "{} {}",
                                    icon::WARNING,
                                    trf!(
                                        "Das braucht viel Arbeitsspeicher (ca. {}, frei: {}). Wähle eine kleinere Auflösung.",
                                        theme::bytes_text(e.ram_bytes),
                                        theme::bytes_text(avail as f64)
                                    )
                                ))
                                .color(p.warn),
                            );
                        }
                    }
                    Err(err) => {
                        ui.label(RichText::new(format!("{} {err}", icon::WARNING)).color(p.warn));
                    }
                }
            });
            ui.add_space(10.0);

            // Fortschritt / Ergebnis / Knöpfe
            let progress = self.video.job.as_ref().map(|j| j.progress()).or_else(|| self.video.last_progress.clone());
            if busy {
                let pr = progress.clone().unwrap_or_default();
                let phase = tr(pr.phase.name_de());
                let rest = pr.eta_s.map(|s| trf!(" · noch ca. {}", theme::duration_text(s * 1000.0))).unwrap_or_default();
                theme::big_progress(
                    ui,
                    pr.fraction,
                    &format!("{phase} · {:.0} %{rest}", pr.fraction * 100.0),
                    pr.phase == VideoPhase::Starting || pr.phase == VideoPhase::Finishing,
                );
                let detail = match pr.phase {
                    VideoPhase::Rendering => trf!(
                        "{} (dieses Bild {} %)",
                        crate::tasks::video_phase_text(&pr),
                        fz_i18n::dec(pr.keyframe_progress as f64 * 100.0, 0)
                    ),
                    _ => crate::tasks::video_phase_text(&pr),
                };
                ui.horizontal_wrapped(|ui| {
                    theme::hint(ui, &detail);
                    if !pr.encoder.is_empty() {
                        theme::hint(ui, &format!("· {}", pr.encoder));
                    }
                });
                for w in &pr.warnings {
                    ui.label(RichText::new(format!("{} {w}", icon::WARNING)).color(p.warn));
                }
                ui.horizontal(|ui| {
                    if theme::button(ui, format!("{}  {}", icon::STOP, tr("Abbrechen"))).clicked() {
                        cancel = true;
                    }
                    if theme::button(ui, tr("Im Hintergrund weiter")).clicked() {
                        close = true;
                    }
                    theme::hint(ui, tr("Du kannst währenddessen weiter erkunden – das Video bremst die Ansicht nicht aus."));
                });
            } else {
                match &self.video.result {
                    Some(Ok(out)) => {
                        let out = out.clone();
                        let took = theme::duration_text(out.timings.total_s * 1000.0);
                        let size = theme::bytes_text(out.bytes as f64);
                        let saved = if out.kind == OutputKind::PngSequence {
                            trf!("PNG-Bildfolge gespeichert in {} ({})", took, size)
                        } else {
                            trf!("Video gespeichert in {} ({})", took, size)
                        };
                        ui.label(RichText::new(format!("{}  {saved}", icon::CHECK_CIRCLE)).color(p.ok));
                        ui.label(RichText::new(out.path.display().to_string()).size(12.5).color(p.text_weak));
                        if !out.encoder.is_empty() {
                            theme::hint(ui, &out.encoder);
                        }
                        for w in &out.warnings {
                            ui.label(RichText::new(format!("{} {w}", icon::WARNING)).color(p.warn));
                        }
                        ui.horizontal(|ui| {
                            if theme::primary_button(ui, format!("{}  {}", icon::FOLDER_OPEN, tr("Ordner öffnen"))).clicked() {
                                crate::paths::reveal_in_explorer(&out.path);
                            }
                            if out.kind != OutputKind::PngSequence
                                && theme::button(ui, format!("{}  {}", icon::PLAY, tr("Abspielen"))).clicked()
                                && let Err(e) = std::process::Command::new("explorer").arg(&out.path).spawn()
                            {
                                log::warn!("Abspielen: {e}");
                            }
                            if theme::button(ui, tr("Noch ein Video")).clicked() {
                                self.video.result = None;
                                self.video.opts.file_name = default_file_name(&self.loc);
                            }
                            if theme::button(ui, tr("Schließen")).clicked() {
                                close = true;
                            }
                        });
                    }
                    Some(Err(e)) => {
                        let e = e.clone();
                        // Kennung des Abbruchs aus fz-video (`CANCELLED`, nicht übersetzt)
                        let cancelled = e == "Abgebrochen.";
                        let text = if cancelled { tr("Abgebrochen – angefangene Dateien wurden gelöscht.").to_string() } else { e };
                        ui.label(RichText::new(format!("{}  {text}", icon::WARNING)).color(if cancelled { p.text_weak } else { p.error }));
                        ui.horizontal(|ui| {
                            if theme::primary_button(ui, tr("Erneut versuchen")).clicked() {
                                start = true;
                            }
                            if theme::button(ui, tr("Schließen")).clicked() {
                                close = true;
                            }
                        });
                    }
                    None => {
                        ui.horizontal(|ui| {
                            let ok = est.is_ok();
                            if ui
                                .add_enabled_ui(ok, |ui| theme::primary_button(ui, format!("{}  {}", icon::FILM_STRIP, tr("Video erstellen"))))
                                .inner
                                .clicked()
                            {
                                start = true;
                            }
                            if theme::button(ui, tr("Abbrechen")).clicked() {
                                close = true;
                            }
                        });
                    }
                }
            }
        });
        if cancel {
            self.cancel_video();
        }
        if start {
            let folder = self.video_folder();
            let path = unique_target(&folder, &self.video.opts.file_name, self.video.opts.output);
            if let Err(e) = self.start_video(path) {
                self.video.result = Some(Err(e));
            }
        }
        if close || modal.should_close() {
            self.dialog = Dialog::None;
        }
    }

    // --------------------------------------------------------------------------------------------
    // Automatik

    /// Skript-Aktion „video“: startet ein Video nach `<out>/<file>` (ohne Dialog-Eingaben).
    #[allow(clippy::too_many_arguments)]
    pub fn script_video(
        &mut self,
        r: &mut crate::script::ScriptRunner,
        file: &str,
        resolution: &str,
        fps: u32,
        duration_s: f64,
        start_zoom_log10: Option<f64>,
        format: &str,
        quality: &str,
        colors: &str,
    ) -> bool {
        let o = &mut self.video.opts;
        o.resolution = Resolution::from_label(resolution).unwrap_or(Resolution::R720);
        o.fps = fps;
        o.duration_s = duration_s;
        o.output = match format {
            "png" => OutputKind::PngSequence,
            "ffmpeg" => OutputKind::Ffmpeg,
            _ => OutputKind::Mp4,
        };
        o.quality = match quality {
            "gut" | "good" => Quality::Good,
            "maximal" | "max" => Quality::Max,
            _ => Quality::VeryGood,
        };
        o.color_mode = if colors == "view" || colors == "ansicht" {
            ColorMode::AsView
        } else {
            ColorMode::Uniform
        };
        match start_zoom_log10 {
            Some(z) => {
                o.start = StartChoice::Custom;
                o.start_zoom_log10 = z;
            }
            None => o.start = StartChoice::Overview,
        }
        self.video.ffmpeg = fz_video::find_ffmpeg();
        let path = r.out_dir.join(file);
        if path.exists() {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
        }
        self.dialog = Dialog::Video;
        match self.start_video(path) {
            Ok(()) => true,
            Err(e) => {
                r.fail(&format!("Video: {e}"));
                false
            }
        }
    }

    /// Warten auf das Ende eines Skript-Videos. `true` = weiter mit der nächsten Aktion.
    pub fn script_video_wait(
        &mut self,
        r: &mut crate::script::ScriptRunner,
        deadline: Instant,
    ) -> bool {
        if self.video.job.is_some() {
            if Instant::now() > deadline {
                r.fail("Zeitüberschreitung beim Video");
                self.cancel_video();
                return true;
            }
            return false;
        }
        match &self.video.result {
            Some(Ok(o)) => {
                let t = &o.timings;
                r.log(&format!(
                    "  Video fertig: {} ({} Bilder, {}, {:.1} MB) in {:.1} s – Vorschau {:.1} s, Engine {:.1} s, Warten {:.1} s, Färben {:.1} s, je Videobild {:.1} s {}, Ringe {} ({:.0} %), Zusammensetzen {:.1} s, Kodieren {:.1} s",
                    o.path.display(),
                    o.frames,
                    o.encoder,
                    o.bytes as f64 / 1e6,
                    t.total_s,
                    t.prepass_s,
                    t.keyframe_render_s,
                    t.keyframe_wait_s,
                    t.colorize_s,
                    t.frame_color_s,
                    t.frame_color_backend,
                    t.ring_levels,
                    t.ring_saved * 100.0,
                    t.assemble_s,
                    t.encode_s
                ));
                for w in &o.warnings {
                    r.log(&format!("  Hinweis: {w}"));
                }
            }
            Some(Err(e)) => r.log(&format!("  Video beendet: {e}")),
            None => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_do_not_overwrite() {
        let dir = std::env::temp_dir().join(format!("fz-app-video-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let a = unique_target(&dir, "Zoom:1.mp4", OutputKind::Mp4);
        assert_eq!(a.file_name().unwrap().to_string_lossy(), "Zoom_1.mp4");
        std::fs::write(&a, b"x").unwrap();
        let b = unique_target(&dir, "Zoom:1", OutputKind::Mp4);
        assert_eq!(b.file_name().unwrap().to_string_lossy(), "Zoom_1 (2).mp4");
        let c = unique_target(&dir, "Zoom", OutputKind::PngSequence);
        assert_eq!(c.file_name().unwrap().to_string_lossy(), "Zoom");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lengths() {
        assert_eq!(length_text(45.0), "45 s");
        assert_eq!(length_text(120.0), "2 min");
        assert_eq!(length_text(90.0), "1 min 30 s");
    }

    #[test]
    fn videos_dir_is_named() {
        assert!(videos_dir().ends_with("Fractalzoom"));
    }
}
