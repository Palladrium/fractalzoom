//! Aufgaben-Kasten unten rechts über dem Bild: laufende Hintergrundaufträge (Zoomvideo, Bild speichern,
//! Minibrot-Suche, Entdecken-Jobs „Was ist hier?“ und Zielberechnung) mit dickem Fortschrittsbalken, Phase, Restzeit, „Details“ und „Abbrechen“; fertige
//! Aufträge mit „Öffnen“ und „Ordner zeigen“, bis man sie schließt.
//!
//! Die Aufträge selbst laufen unabhängig von der Oberfläche (eigene Threads, siehe `video.rs`,
//! `export.rs`); der Kasten zeigt nur ihren Stand.

use std::path::PathBuf;

use eframe::egui::{self, Align2, Color32, CornerRadius, Margin, RichText, Stroke};
use fz_i18n::{tr, trc, trf};
use fz_video::{OutputKind, VideoPhase, VideoProgress};

use crate::app::{App, Dialog};
use crate::theme::{self, icon};

/// Art eines Auftrags (für Symbol und Titel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Video,
    Image,
    Minibrot,
    /// „Was ist hier?“ (Strukturfinder)
    Structure,
    /// „Form verdoppeln“, „Spirale“, Zielwahl aus dem Live-Hinweis
    Target,
    /// Vielfalt-Galerie (Entdecken Welle 2)
    Gallery,
}

impl TaskKind {
    fn glyph(self) -> &'static str {
        match self {
            TaskKind::Video => icon::FILM_STRIP,
            TaskKind::Image => icon::DOWNLOAD_SIMPLE,
            TaskKind::Minibrot => icon::CROSSHAIR,
            TaskKind::Structure => icon::MAGNIFYING_GLASS,
            TaskKind::Target => icon::COPY,
            TaskKind::Gallery => icon::SQUARES_FOUR,
        }
    }
}

/// Ein fertiger Auftrag (bleibt sichtbar, bis man ihn schließt).
#[derive(Clone, Debug)]
pub struct FinishedTask {
    pub id: u64,
    pub kind: TaskKind,
    pub title: String,
    /// Datei (Video, Bild) bzw. Ordner (PNG-Folge).
    pub path: PathBuf,
    /// Zweite Zeile (Dauer, Größe).
    pub detail: String,
}

/// Fertige Aufträge.
#[derive(Default)]
pub struct TaskBoard {
    pub finished: Vec<FinishedTask>,
    next_id: u64,
}

impl TaskBoard {
    pub fn push_finished(&mut self, kind: TaskKind, title: String, path: PathBuf, detail: String) {
        self.next_id += 1;
        self.finished.insert(0, FinishedTask { id: self.next_id, kind, title, path, detail });
        self.finished.truncate(4);
    }

    pub fn dismiss(&mut self, id: u64) {
        self.finished.retain(|t| t.id != id);
    }
}

/// Text zu einem laufenden Video: (Phase, Prozenttext).
pub fn video_phase_text(p: &VideoProgress) -> String {
    match p.phase {
        VideoPhase::Starting => tr("Vorbereitung").to_string(),
        VideoPhase::Colors => {
            trf!("Farbvorschau {}/{}", theme::thousands(p.prepass_done as u64), theme::thousands(p.keyframes_total as u64))
        }
        VideoPhase::Rendering => trf!(
            "Schlüsselbild {}/{} · Videobild {}/{}",
            theme::thousands((p.keyframes_done + 1).min(p.keyframes_total) as u64),
            theme::thousands(p.keyframes_total as u64),
            theme::thousands(p.frames_done as u64),
            theme::thousands(p.frames_total as u64)
        ),
        VideoPhase::Finishing => tr("Video abschließen").to_string(),
        VideoPhase::Done => tr("Fertig").to_string(),
        VideoPhase::Failed => tr("Fehler").to_string(),
        VideoPhase::Cancelled => tr("Abgebrochen").to_string(),
    }
}

/// Restzeit als Text („noch ca. 3 min“), leer wenn unbekannt.
fn eta_text(eta_s: Option<f64>) -> String {
    eta_s
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| trf!(" · noch ca. {}", theme::duration_text(s * 1000.0)))
        .unwrap_or_default()
}

/// Was der Kasten für einen laufenden Auftrag zeigt.
struct RunningView {
    kind: TaskKind,
    title: String,
    subtitle: String,
    fraction: f32,
    bar_text: String,
    phase: String,
    unknown: bool,
    details: bool,
}

enum Click {
    Details(TaskKind),
    Cancel(TaskKind),
    Open(PathBuf),
    Reveal(PathBuf),
    Dismiss(u64),
}

impl App {
    /// Laufende Aufträge für den Kasten.
    fn running_tasks(&self) -> Vec<RunningView> {
        let mut v = Vec::new();
        if let Some(job) = &self.video.job {
            let p = job.progress();
            let name = job.settings.path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
            let unknown = matches!(p.phase, VideoPhase::Starting | VideoPhase::Finishing);
            v.push(RunningView {
                kind: TaskKind::Video,
                title: if job.settings.reverse { tr("Zoomvideo (heraus)").into() } else { tr("Zoomvideo").into() },
                subtitle: name,
                fraction: p.fraction,
                bar_text: format!("{:.0} %{}", p.fraction * 100.0, eta_text(p.eta_s)),
                phase: video_phase_text(&p),
                unknown,
                details: true,
            });
        }
        if let crate::export::Phase::Rendering(r) = &self.export.phase {
            let name = r.path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
            let (text, phase) = if r.writing {
                (tr("Datei wird geschrieben").to_string(), trc("aufgabe", "Speichern").to_string())
            } else {
                (format!("{:.0} %{}", r.progress * 100.0, eta_text(r.eta_s())), trf!("{} × {} Bildpunkte", r.size[0], r.size[1]))
            };
            v.push(RunningView {
                kind: TaskKind::Image,
                title: tr("Bild speichern").into(),
                subtitle: name,
                fraction: r.progress,
                bar_text: text,
                phase,
                unknown: r.writing,
                details: true,
            });
        }
        if let Some(s) = &self.minibrot {
            let el = s.started.elapsed().as_secs_f64();
            let eta = (s.progress > 0.03).then(|| el * (1.0 - s.progress as f64) / s.progress as f64);
            v.push(RunningView {
                kind: TaskKind::Minibrot,
                title: tr("Minibrot-Suche").into(),
                subtitle: trf!("nahe Zoom {}", theme::zoom_label(s.from_zoom_log10)),
                fraction: s.progress,
                bar_text: format!("{:.0} %{}", s.progress * 100.0, eta_text(eta)),
                phase: s.phase_text(),
                unknown: false,
                details: false,
            });
        }
        if let Some(s) = &self.discover.structures
            && s.handle.is_some()
        {
            let el = s.started.elapsed().as_secs_f64();
            let eta = (s.progress > 0.05).then(|| el * (1.0 - s.progress as f64) / s.progress as f64);
            v.push(RunningView {
                kind: TaskKind::Structure,
                title: tr("Was ist hier?").into(),
                subtitle: trf!("{} gefunden", s.features.len()),
                fraction: s.progress,
                bar_text: format!("{:.0} %{}", s.progress * 100.0, eta_text(eta)),
                phase: if s.phase.is_empty() { tr("Suche startet").into() } else { s.phase.clone() },
                unknown: false,
                details: false,
            });
        }
        if let Some(j) = &self.discover.target_job {
            let el = j.started.elapsed().as_secs_f64();
            let eta = (j.progress > 0.05).then(|| el * (1.0 - j.progress as f64) / j.progress as f64);
            let title = match j.purpose {
                crate::discover::TargetPurpose::Double => tr("Form verdoppeln"),
                crate::discover::TargetPurpose::Spiral => tr("Spiralzentrum suchen"),
                crate::discover::TargetPurpose::Chooser => tr("Minibrot-Ziele"),
            };
            v.push(RunningView {
                kind: TaskKind::Target,
                title: title.into(),
                subtitle: String::new(),
                fraction: j.progress,
                bar_text: format!("{:.0} %{}", j.progress * 100.0, eta_text(eta)),
                phase: if j.phase.is_empty() { tr("Suche startet").into() } else { j.phase.clone() },
                unknown: false,
                details: false,
            });
        }
        // Entdecken Welle 2: Vielfalt-Galerie im Hintergrund
        if self.discover.gallery.is_running()
            && let Some(st) = self.discover.gallery.status()
        {
            let n = self.discover.gallery.archive().map(|a| a.len()).unwrap_or(0);
            let left = (st.budget.seconds - st.elapsed_s).max(0.0);
            v.push(RunningView {
                kind: TaskKind::Gallery,
                title: tr("Vielfalt-Galerie").into(),
                subtitle: if n == 1 { tr("1 Stelle gefunden").into() } else { trf!("{} Stellen gefunden", n) },
                fraction: st.fraction(),
                bar_text: trf!("{} von {} Bildern{}", st.evaluations, st.budget.evaluations, eta_text(Some(left))),
                phase: st.phase.clone(),
                unknown: false,
                details: true,
            });
        }
        v
    }

    /// Zeichnet den Aufgaben-Kasten (rechts unten über dem Bild, über der Statuszeile).
    pub fn ui_task_box(&mut self, ctx: &egui::Context) {
        if self.dialog != Dialog::None {
            return;
        }
        let running = self.running_tasks();
        if running.is_empty() && self.tasks.finished.is_empty() {
            return;
        }
        let Some(img) = self.canvas.image_rect else { return };
        let content = ctx.content_rect();
        // Über der Vorschlagsleiste bleiben (sie liegt unten in der Mitte)
        let lift = match &self.suggestions {
            Some(s) if s.collapsed => 70.0,
            Some(_) => 230.0,
            None => 0.0,
        };
        let right = content.right().min(img.right() + 1.0) - 14.0;
        let bottom = img.bottom().min(content.bottom() - 28.0) - 14.0 - lift;
        let mut click = None;
        egui::Area::new(egui::Id::unique("aufgaben-kasten"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(egui::pos2(right, bottom))
            .show(ctx, |ui| {
                let p = theme::pal(ui);
                ui.set_width(330.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                for t in &running {
                    task_frame(p).show(ui, |ui| {
                        ui.set_width(306.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t.kind.glyph()).size(18.0).color(p.accent));
                            ui.label(RichText::new(&t.title).strong());
                        });
                        if !t.subtitle.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&t.subtitle).size(12.0).color(p.text_weak)).truncate());
                        }
                        theme::big_progress(ui, t.fraction, &t.bar_text, t.unknown);
                        ui.label(RichText::new(&t.phase).size(12.5));
                        ui.horizontal(|ui| {
                            if t.details && theme::button(ui, format!("{}  Details", icon::INFO)).clicked() {
                                click = Some(Click::Details(t.kind));
                            }
                            if theme::button(ui, format!("{}  {}", icon::STOP, tr("Abbrechen"))).clicked() {
                                click = Some(Click::Cancel(t.kind));
                            }
                        });
                    });
                }
                for f in &self.tasks.finished {
                    task_frame(p).show(ui, |ui| {
                        ui.set_width(306.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon::CHECK_CIRCLE).size(18.0).color(p.ok));
                            ui.label(RichText::new(&f.title).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::icon_button(ui, icon::X, tr("Schließen"), true).clicked() {
                                    click = Some(Click::Dismiss(f.id));
                                }
                            });
                        });
                        let name = f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        ui.add(egui::Label::new(RichText::new(name).size(12.0).color(p.text_weak)).truncate())
                            .on_hover_text(f.path.display().to_string());
                        if !f.detail.is_empty() {
                            ui.label(RichText::new(&f.detail).size(12.0).color(p.text_weak));
                        }
                        ui.horizontal(|ui| {
                            let glyph = if f.kind == TaskKind::Video && !f.path.is_dir() { icon::PLAY } else { icon::IMAGE };
                            if theme::primary_button(ui, format!("{glyph}  {}", tr("Öffnen"))).clicked() {
                                click = Some(Click::Open(f.path.clone()));
                            }
                            if theme::button(ui, format!("{}  {}", icon::FOLDER_OPEN, tr("Ordner zeigen"))).clicked() {
                                click = Some(Click::Reveal(f.path.clone()));
                            }
                        });
                    });
                }
            });
        match click {
            Some(Click::Details(TaskKind::Video)) => self.open_video_dialog(),
            Some(Click::Details(TaskKind::Image)) => self.dialog = Dialog::Export,
            Some(Click::Details(TaskKind::Gallery)) => self.discover.gallery.open = true,
            Some(Click::Details(TaskKind::Minibrot | TaskKind::Structure | TaskKind::Target)) => {}
            Some(Click::Cancel(TaskKind::Video)) => self.cancel_video(),
            Some(Click::Cancel(TaskKind::Image)) => self.export.cancel(),
            Some(Click::Cancel(TaskKind::Minibrot)) => self.cancel_minibrot(),
            Some(Click::Cancel(TaskKind::Structure)) => self.close_structures(),
            Some(Click::Cancel(TaskKind::Target)) => self.cancel_target_job(),
            Some(Click::Cancel(TaskKind::Gallery)) => self.stop_gallery(),
            Some(Click::Open(p)) => open_path(&p),
            Some(Click::Reveal(p)) => crate::paths::reveal_in_explorer(&p),
            Some(Click::Dismiss(id)) => self.tasks.dismiss(id),
            None => {}
        }
    }

    /// Stand aller Aufträge als Text (Automatik, Protokoll).
    pub fn task_status_text(&self) -> String {
        let mut parts: Vec<String> = self
            .running_tasks()
            .iter()
            .map(|t| format!("{}: {} ({}; {})", t.title, t.bar_text, t.phase, t.subtitle))
            .collect();
        parts.extend(self.tasks.finished.iter().map(|f| format!("fertig: {} ({})", f.title, f.detail)));
        if parts.is_empty() {
            "  Aufträge: keine".to_string()
        } else {
            format!("  Aufträge: {}", parts.join(" | "))
        }
    }

    /// Fertiges Video in die Liste der fertigen Aufträge.
    pub fn task_video_finished(&mut self, o: &fz_video::VideoOutput) {
        let title = if o.kind == OutputKind::PngSequence { tr("PNG-Bildfolge fertig") } else { tr("Video fertig") };
        let detail = trf!(
            "{} Bilder · {} · {}",
            theme::thousands(o.frames as u64),
            theme::duration_text(o.timings.total_s * 1000.0),
            theme::bytes_text(o.bytes as f64)
        );
        self.tasks.push_finished(TaskKind::Video, title.into(), o.path.clone(), detail);
    }

    /// Gespeichertes Bild in die Liste der fertigen Aufträge.
    pub fn task_image_finished(&mut self, path: PathBuf, secs: f32) {
        let detail = trf!("gespeichert in {}", theme::duration_text(secs as f64 * 1000.0));
        self.tasks.push_finished(TaskKind::Image, tr("Bild gespeichert").into(), path, detail);
    }
}

/// Öffnet eine Datei mit dem zugehörigen Programm (Video, Bild) bzw. einen Ordner im Explorer.
fn open_path(p: &std::path::Path) {
    if let Err(e) = std::process::Command::new("explorer").arg(p).spawn() {
        log::warn!("Öffnen: {e}");
    }
}

fn task_frame(p: &theme::Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.panel.gamma_multiply(0.97))
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(theme::RADIUS_BIG))
        .inner_margin(Margin::same(12))
        .shadow(egui::Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha(110) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_phase_texts() {
        let p = VideoProgress {
            phase: VideoPhase::Rendering,
            keyframes_done: 11,
            keyframes_total: 466,
            frames_done: 300,
            frames_total: 3600,
            ..Default::default()
        };
        assert_eq!(video_phase_text(&p), "Schlüsselbild 12/466 · Videobild 300/3.600");
        let c = VideoProgress { phase: VideoPhase::Colors, prepass_done: 5, keyframes_total: 466, ..Default::default() };
        assert_eq!(video_phase_text(&c), "Farbvorschau 5/466");
        assert_eq!(eta_text(Some(90.0)), " · noch ca. 1 min 30 s");
        assert_eq!(eta_text(None), "");
    }

    #[test]
    fn finished_list_is_bounded_and_dismissable() {
        let mut b = TaskBoard::default();
        for i in 0..6 {
            b.push_finished(TaskKind::Image, format!("Bild {i}"), PathBuf::from("x.png"), String::new());
        }
        assert_eq!(b.finished.len(), 4);
        assert_eq!(b.finished[0].title, "Bild 5");
        let id = b.finished[1].id;
        b.dismiss(id);
        assert_eq!(b.finished.len(), 3);
        assert!(b.finished.iter().all(|t| t.id != id));
    }
}
