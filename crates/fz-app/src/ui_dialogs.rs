//! Dialoge: „Bild speichern“, Einstellungen, Hilfe; Dateidialoge für Orte.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Margin, RichText};
use fz_i18n::{tr, trf};

use crate::app::{App, Dialog};
use crate::export::{self, Phase as ExportPhase};
use crate::settings::{ComputeChoice, LanguageChoice, Resolution, ThemeChoice};
use crate::theme::{self, icon};

impl App {
    pub fn ui_dialogs(&mut self, ctx: &egui::Context) {
        match self.dialog {
            Dialog::None => {}
            Dialog::Export => self.export_dialog(ctx),
            Dialog::Settings => self.settings_dialog(ctx),
            Dialog::Help => self.help_dialog(ctx),
            Dialog::Video => self.video_dialog(ctx),
            Dialog::About => self.about_dialog(ctx),
        }
    }

    // --------------------------------------------------------------------------------------------
    // Bild speichern

    pub fn open_export_dialog(&mut self) {
        if !self.export.is_busy() {
            self.export.file_name = export::default_file_name(&self.loc);
            if matches!(self.export.phase, ExportPhase::Done(..) | ExportPhase::Failed(_)) {
                self.export.phase = ExportPhase::Idle;
            }
        }
        self.dialog = Dialog::Export;
    }

    fn export_folder(&self) -> PathBuf {
        self.settings
            .export
            .folder
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(crate::paths::pictures_dir)
    }

    /// Zielpfad; vorhandene Dateien werden nicht überschrieben („Name (2).png“).
    fn export_path(&self) -> PathBuf {
        let mut name = crate::paths::sanitize_file_name(self.export.file_name.trim());
        if !name.to_ascii_lowercase().ends_with(".png") {
            name.push_str(".png");
        }
        let folder = self.export_folder();
        let mut p = folder.join(&name);
        let stem = name.trim_end_matches(".png").trim_end_matches(".PNG").to_string();
        let mut i = 2;
        while p.exists() && i < 1000 {
            p = folder.join(format!("{stem} ({i}).png"));
            i += 1;
        }
        p
    }

    fn export_dialog(&mut self, ctx: &egui::Context) {
        let busy = self.export.is_busy();
        let modal = egui::Modal::new(egui::Id::unique("export-dialog")).frame(dialog_frame(ctx)).show(ctx, |ui| {
            let p = theme::pal(ui);
            ui.set_width(540.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::DOWNLOAD_SIMPLE).size(22.0).color(p.accent));
                ui.label(RichText::new(tr("Bild speichern")).heading());
            });
            theme::hint(ui, tr("Speichert genau diese Stelle in hoher Qualität als PNG-Bild. Der Ort steckt mit im Bild – du kannst es später wieder öffnen."));
            ui.add_space(8.0);
            let folder = self.export_folder();
            let es = &mut self.settings.export;
            let file_name = &mut self.export.file_name;
            let mut new_folder: Option<String> = None;
            ui.add_enabled_ui(!busy, |ui| {
                egui::Grid::new("export-grid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                    ui.label(tr("Auflösung"));
                    ui.vertical(|ui| {
                        let opts: Vec<(Resolution, &str, &str)> = Resolution::ALL.iter().map(|r| (*r, r.label(), r.long_label())).collect();
                        theme::segmented(ui, &mut es.resolution, &opts);
                        let [w, h] = es.resolution.size();
                        theme::hint(ui, &trf!("{} × {} Bildpunkte", w, h));
                    });
                    ui.end_row();
                    ui.label(tr("Kantenglättung")).on_hover_text(tr("Rechnet intern mit mehr Bildpunkten und mittelt sie: weichere, ruhigere Kanten."));
                    ui.vertical(|ui| {
                        theme::segmented(
                            ui,
                            &mut es.supersample,
                            &[
                                (1, tr("Aus"), tr("Schnell, keine Glättung")),
                                (2, "2×", tr("4-fache Rechenarbeit – meist ausreichend")),
                                (3, "3×", tr("9-fache Rechenarbeit")),
                                (4, "4×", tr("16-fache Rechenarbeit – beste Qualität")),
                            ],
                        );
                    });
                    ui.end_row();
                    ui.label(tr("Farbtiefe"));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut es.sixteen_bit, false, tr("8 Bit (normal)"));
                        ui.radio_value(&mut es.sixteen_bit, true, tr("16 Bit (Bildbearbeitung)"))
                            .on_hover_text(tr("Größere Datei; nützlich, wenn du das Bild nachbearbeiten willst."));
                    });
                    ui.end_row();
                    ui.label(tr("Dateiname"));
                    ui.add(egui::TextEdit::singleline(file_name).desired_width(360.0));
                    ui.end_row();
                    ui.label(tr("Ordner"));
                    ui.horizontal(|ui| {
                        let s = folder.display().to_string();
                        let short = if s.chars().count() > 44 { format!("…{}", s.chars().rev().take(43).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { s.clone() };
                        ui.label(RichText::new(short).color(p.text_weak)).on_hover_text(&s);
                        if ui.button(tr("Ändern…")).clicked()
                            && let Some(d) = rfd::FileDialog::new().set_title(tr("Ordner für Bilder wählen")).set_directory(&folder).pick_folder()
                        {
                            new_folder = Some(d.display().to_string());
                        }
                    });
                    ui.end_row();
                });
            });
            ui.add_space(8.0);
            if let Some(f) = new_folder {
                self.settings.export.folder = Some(f);
            }
            // Schätzung
            let es = &self.settings.export;
            let [vw, vh] = self.explore_size();
            let est = export::estimate(es.resolution, es.supersample, es.sixteen_bit, (vw * vh) as f64, self.status.last_render_ms);
            theme::card_frame(ui).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} {}", icon::GRID_FOUR, trf!("{} Mio. Bildpunkte", fz_i18n::dec(est.megapixels, 1))));
                    ui.label(RichText::new("·").color(p.text_weak));
                    let t = est.millis.map(|ms| trf!("ca. {}", theme::duration_text(ms))).unwrap_or_else(|| tr("Dauer unbekannt").into());
                    ui.label(format!("{} {t}", icon::TIMER)).on_hover_text(tr("Grobe Schätzung aus der Rechenzeit der aktuellen Ansicht."));
                    ui.label(RichText::new("·").color(p.text_weak));
                    ui.label(format!("{} {}", icon::MEMORY, trf!("bis {}", theme::bytes_text(est.bytes)))).on_hover_text(tr("Höchster Arbeitsspeicherbedarf während des Rechnens."));
                });
                if let Some((_, avail)) = crate::win::memory_status()
                    && est.bytes > avail as f64 * 0.7
                {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            icon::WARNING,
                            trf!(
                                "Das braucht mehr Arbeitsspeicher, als frei ist ({}). Wähle weniger Kantenglättung oder eine kleinere Auflösung.",
                                theme::bytes_text(avail as f64)
                            )
                        ))
                        .color(p.warn),
                    );
                }
            });
            ui.add_space(10.0);
            // Fortschritt / Ergebnis / Knöpfe
            let mut start = false;
            let mut close = false;
            match &self.export.phase {
                ExportPhase::Rendering(r) if r.writing => {
                    let name = r.path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                    theme::big_progress(ui, 1.0, &trf!("{} wird geschrieben …", name), true);
                }
                ExportPhase::Rendering(r) => {
                    let rest = r.eta_s().map(|s| format!(" · {}", trf!("noch ca. {}", theme::duration_text(s * 1000.0)))).unwrap_or_default();
                    let pct = trf!("Rechne {} %", fz_i18n::dec(r.progress as f64 * 100.0, 0));
                    theme::big_progress(ui, r.progress, &format!("{pct}{rest}"), false);
                    let [w, h] = r.size;
                    theme::hint(ui, &format!("{} · {w} × {h} · Zoom {}", tr(r.location.formula.info().name), theme::zoom_label(r.location.zoom_log10())));
                    ui.horizontal(|ui| {
                        if theme::button(ui, format!("{}  {}", icon::STOP, tr("Abbrechen"))).clicked() {
                            self.export.cancel();
                        }
                        if theme::button(ui, tr("Im Hintergrund weiter")).clicked() {
                            close = true;
                        }
                        theme::hint(ui, tr("Du kannst währenddessen weiter erkunden."));
                    });
                }
                ExportPhase::Done(path, secs) => {
                    let path = path.clone();
                    ui.label(RichText::new(format!("{}  {}", icon::CHECK_CIRCLE, trf!("Gespeichert in {}", theme::duration_text(*secs as f64 * 1000.0)))).color(p.ok));
                    ui.label(RichText::new(path.display().to_string()).size(12.5).color(p.text_weak));
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, format!("{}  {}", icon::FOLDER_OPEN, tr("Ordner öffnen"))).clicked() {
                            crate::paths::reveal_in_explorer(&path);
                        }
                        if theme::button(ui, tr("Noch ein Bild")).clicked() {
                            self.export.phase = ExportPhase::Idle;
                            self.export.file_name = export::default_file_name(&self.loc);
                        }
                        if theme::button(ui, tr("Schließen")).clicked() {
                            close = true;
                        }
                    });
                }
                ExportPhase::Failed(e) => {
                    // „Abgebrochen.“ ist die Kennung des Exports für einen Abbruch (wird verglichen), daher erst hier übersetzt
                    let cancelled = e == "Abgebrochen.";
                    let e = if cancelled { tr("Abgebrochen.").to_string() } else { e.clone() };
                    ui.label(RichText::new(format!("{}  {e}", icon::WARNING)).color(if cancelled { p.text_weak } else { p.error }));
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, tr("Erneut versuchen")).clicked() {
                            start = true;
                        }
                        if theme::button(ui, tr("Schließen")).clicked() {
                            close = true;
                        }
                    });
                }
                ExportPhase::Idle => {
                    ui.horizontal(|ui| {
                        if theme::primary_button(ui, format!("{}  {}", icon::DOWNLOAD_SIMPLE, tr("Speichern"))).clicked() {
                            start = true;
                        }
                        if theme::button(ui, tr("Abbrechen")).clicked() {
                            close = true;
                        }
                    });
                }
            }
            (start, close)
        });
        let (start, close) = modal.inner;
        if start {
            let path = self.export_path();
            let es = self.settings.export.clone();
            let sub = self.engine().submitter();
            self.export.start(sub, path, self.loc.clone(), self.coloring.clone(), &es);
        }
        if close || (modal.should_close() && !self.export.is_writing()) {
            self.dialog = Dialog::None;
        }
    }

    // --------------------------------------------------------------------------------------------
    // Einstellungen

    fn settings_dialog(&mut self, ctx: &egui::Context) {
        let before = self.settings.clone();
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("einstellungen")).frame(dialog_frame(ctx)).show(ctx, |ui| {
            let p = theme::pal(ui);
            ui.set_width(520.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::GEAR_SIX).size(22.0).color(p.accent));
                ui.label(RichText::new(tr("Einstellungen")).heading());
            });
            ui.add_space(4.0);
            // Kleines Fenster oder große Bedienelemente: Inhalt scrollen, „Fertig“ bleibt sichtbar
            let max_h = (ctx.content_rect().height() - 150.0).max(160.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
            theme::section(ui, tr("Darstellung"));
            egui::Grid::new("einst-darst").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Farbschema"));
                theme::segmented(ui, &mut self.settings.theme, &[(ThemeChoice::Dark, tr("Dunkel"), ""), (ThemeChoice::Light, tr("Hell"), "")]);
                ui.end_row();
                ui.label(tr("Größe der Bedienelemente"));
                let mut scale = self.settings.ui_scale;
                theme::segmented(
                    ui,
                    &mut scale,
                    &[(0.9, "90 %", ""), (1.0, "100 %", ""), (1.15, "115 %", ""), (1.3, "130 %", ""), (1.5, "150 %", ""), (1.75, "175 %", "")],
                );
                self.settings.ui_scale = scale;
                ui.end_row();
                ui.label(fz_i18n::tr("Sprache"));
                ui.vertical(|ui| {
                    let auto_tip = fz_i18n::trf!(
                        "Wie die Anzeigesprache von Windows: Deutsch für Deutsch, sonst Englisch (jetzt: {})",
                        fz_i18n::system_lang().native_name()
                    );
                    theme::segmented(
                        ui,
                        &mut self.settings.language,
                        &[
                            (LanguageChoice::Auto, fz_i18n::tr("Automatisch"), &auto_tip),
                            (LanguageChoice::De, fz_i18n::Lang::De.native_name(), ""),
                            (LanguageChoice::En, fz_i18n::Lang::En.native_name(), ""),
                        ],
                    );
                });
                ui.end_row();
            });
            theme::section(ui, tr("Rechnen"));
            egui::Grid::new("einst-rechnen").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Rechenweg"));
                theme::segmented(
                    ui,
                    &mut self.settings.compute,
                    &[
                        (ComputeChoice::Auto, tr("Automatisch"), tr("Grafikkarte, wenn möglich – sonst Prozessor")),
                        (ComputeChoice::Cpu, tr("Nur Prozessor"), tr("Langsamer; zum Vergleich oder bei Grafikproblemen")),
                    ],
                );
                ui.end_row();
                let max = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
                ui.label(tr("Tiefzoom"));
                ui.vertical(|ui| {
                    theme::segmented(
                        ui,
                        &mut self.settings.fast_deep_zoom,
                        &[
                            (false, tr("Genau (Standard)"), tr("Jeder Bildpunkt wird exakt berechnet")),
                            (true, tr("Schnell (kleine Fehler möglich)"), tr("Etwa 2,5× schneller in großer Tiefe, vereinzelt falsche Bildpunkte")),
                        ],
                    );
                    theme::hint(ui, tr("Wirkt nur in großer Tiefe mit vielen Rechenschritten (Mandelbrot & Potenzen). Gilt auch für gespeicherte Bilder und Videos."));
                });
                ui.end_row();
                ui.label(tr("Innenerkennung"));
                ui.vertical(|ui| {
                    theme::segmented(
                        ui,
                        &mut self.settings.interior_detection,
                        &[
                            (crate::settings::InteriorChoice::Auto, tr("Automatisch"), tr("Ein, sobald das Bild schwarze Innenflächen oder viele Rechenschritte hat")),
                            (crate::settings::InteriorChoice::On, tr("Ein"), tr("Innenpunkte immer früh erkennen")),
                            (crate::settings::InteriorChoice::Off, tr("Aus"), tr("Innenpunkte rechnen bis zur Höchstzahl der Iterationen (wie früher)")),
                        ],
                    );
                    theme::hint(ui, tr("Schwarze Innenflächen werden früh erkannt statt bis zur Höchstzahl der Iterationen gerechnet – in der Tiefe oft vielfach schneller. Das Bild bleibt gleich."));
                });
                ui.end_row();
                ui.label(tr("Prozessor-Threads"));
                ui.vertical(|ui| {
                    let mut t = self.settings.cpu_threads as u32;
                    ui.add(egui::Slider::new(&mut t, 0..=max as u32).custom_formatter(|v, _| if v < 0.5 { tr("automatisch").into() } else { format!("{v:.0}") }));
                    self.settings.cpu_threads = t as usize;
                    theme::hint(ui, &trf!("Automatisch = alle {} logischen Prozessoren dieses Rechners. Die Rechnung läuft mit etwas niedrigerer Priorität, die Oberfläche bleibt flüssig.", max));
                });
                ui.end_row();
                ui.label(tr("GPU-Zeitscheibe"));
                ui.vertical(|ui| {
                    ui.add(egui::Slider::new(&mut self.settings.interactive_submit_ms, 4.0..=50.0).suffix(" ms").max_decimals(0));
                    theme::hint(ui, tr("Kleiner = Bildschirm bleibt flüssiger, größer = Bild schneller fertig. Für integrierte Grafik: 8 ms."));
                });
                ui.end_row();
            });
            theme::section(ui, tr("Entdecken"));
            egui::Grid::new("einst-entdecken").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Expertenmodus"));
                ui.vertical(|ui| {
                    theme::toggle_switch(ui, &mut self.settings.expert_mode, tr("Fachangaben zeigen"));
                    theme::hint(ui, tr("Zeigt bei Minibrots und Spiralen Periode, Präperiode, Größe und Multiplikator (Drehung je Zoomstufe). Für das Entdecken nicht nötig."));
                });
                ui.end_row();
                ui.label(tr("Interessant-Karte"));
                ui.vertical(|ui| {
                    theme::toggle_switch(ui, &mut self.settings.interest_map, tr("Wärmefarben über dem Bild (H)"));
                    theme::hint(ui, tr("Je wärmer die Farbe, desto mehr Details gibt es an dieser Stelle."));
                });
                ui.end_row();
            });
            theme::section(ui, tr("Allgemein"));
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, format!("{}  {}", icon::HAND_WAVING, tr("Willkommenshinweis zeigen"))).clicked() {
                    self.settings.show_start_hint = true;
                    close = true;
                }
                if theme::button(ui, format!("{}  {}", icon::FOLDER_OPEN, tr("Datenordner öffnen"))).on_hover_text(self.paths.root.display().to_string()).clicked() {
                    crate::paths::reveal_in_explorer(&self.paths.root);
                }
                if theme::button(ui, format!("{}  {}", icon::BROOM, tr("Vorschaubilder neu erzeugen"))).clicked() {
                    if let Ok(rd) = std::fs::read_dir(self.paths.cache()) {
                        for e in rd.flatten() {
                            let _ = std::fs::remove_file(e.path());
                        }
                    }
                    self.thumbs.forget_prefix("");
                    self.toasts.info(tr("Vorschaubilder werden neu berechnet."));
                }
            });
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, tr("Fertig")).clicked() {
                    close = true;
                }
                theme::hint(ui, tr("Änderungen gelten sofort und werden gespeichert."));
            });
        });
        if close || modal.should_close() {
            self.dialog = Dialog::None;
        }
        let s = &self.settings;
        if s.cpu_threads != before.cpu_threads
            || s.compute != before.compute
            || s.interactive_submit_ms != before.interactive_submit_ms
            || s.fast_deep_zoom != before.fast_deep_zoom
            || s.interior_detection != before.interior_detection
        {
            self.apply_engine_settings();
        }
    }

    // --------------------------------------------------------------------------------------------
    // Hilfe

    fn help_dialog(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut about = false;
        let modal = egui::Modal::new(egui::Id::unique("hilfe")).frame(dialog_frame(ctx)).show(ctx, |ui| {
            let p = theme::pal(ui);
            ui.set_width(780.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::QUESTION).size(22.0).color(p.accent));
                ui.label(RichText::new(tr("Hilfe: So erkundest du Fraktale")).heading());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, icon::X, tr("Schließen (Esc oder F1)"), true).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(6.0);
            let max_h = (ctx.content_rect().height() - 170.0).max(160.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
            theme::hint(
                ui,
                // Symbol aus der Icon-Schrift (☰ fehlt in Segoe UI)
                &fz_i18n::trf!(
                    "Alle Funktionen findest du auch im Menü oben links ({} Menü) – dort steht neben jedem Eintrag sein Tastenkürzel.",
                    icon::LIST
                ),
            );
            // Tastenkürzel und Mausgesten: dieselbe Liste wie im Menü (ui_menu.rs); Gruppen deutsch vergleichen, übersetzt zeigen
            let groups = ["Navigation", "Datei", "Ansicht", "Entdecken", "Farben", "Allgemein", "Hilfe"];
            ui.columns(2, |cols| {
                for (i, g) in groups.iter().enumerate() {
                    let ui = &mut cols[if i == 0 { 0 } else { 1 }];
                    theme::section(ui, tr(g));
                    egui::Grid::new(("hilfe-kuerzel", *g)).num_columns(2).spacing([14.0, 3.0]).show(ui, |ui| {
                        for (_, f, k) in crate::ui_menu::SHORTCUTS.iter().filter(|(gg, _, _)| gg == g) {
                            ui.label(RichText::new(tr(k)).strong().color(p.accent));
                            ui.add(egui::Label::new(tr(f)).wrap());
                            ui.end_row();
                        }
                    });
                }
            });
            theme::section(ui, tr("Was es sonst noch gibt"));
            for (k, t) in [
                (tr("Minibrot"), tr("Knopf oben neben „Entdecken“ (M): sucht die nächste kleine Kopie des Apfelmännchens und zeigt drei Ziele als Bilder – „Julia-Form“ (die Form um das Minibrot, zweifach), „Form verdoppeln“ (was du jetzt siehst, doppelt) und „Minibrot“. Ohne Zeitgrenze, mit Restzeit, jederzeit abbrechbar.")),
                (tr("Was ist hier?"), tr("Taste I oder ▾ neben „Entdecken“: markiert Minibrots (Ring) und Spiralzentren (Spirale) im Bild. Fahre über eine Markierung für eine Erklärung, klicke zum Hinfliegen.")),
                (tr("Form verdoppeln"), tr("Taste F, dann in eine Form klicken: Eine Vorschau zeigt sofort, wie die Form doppelt (oder vier-, achtfach) um die Mitte aussieht. „Los“ fliegt hin. Wiederholen baut immer neue symmetrische Formen.")),
                (tr("Spirale"), tr("Taste S fliegt zum nächsten Spiralzentrum. Umschalt+S startet den Spiralflug: endloser Zoom, das Bild dreht sich mit.")),
                (tr("Hinweise"), tr("Unten links erscheint manchmal „Minibrot … in der Nähe“: Ein Klick (oder M) zeigt die Ziele dazu. Die Interessant-Karte (H) färbt Stellen mit vielen Details warm. Die Leiste am rechten Bildrand zeigt den Weg durch die angeflogenen Formen.")),
                (tr("Vielfalt-Galerie"), tr("Taste G: sucht in der Umgebung viele verschiedene Stellen (Minibrots, Spiralen, Symmetrien, flach bis tief) und zeigt sie als Bildkarten. Klick fliegt hin, der Stern speichert unter „Meine Fundorte“.")),
                (tr("Autopilot"), tr("Taste A: fliegt selbst immer tiefer zu sehenswerten Stellen. „Gefällt mir“ (L) lenkt ihn, Rücktaste geht eine Station zurück, die Leertaste hält an. „Als Video speichern“ übergibt den Flug an den Video-Dialog.")),
                (tr("Symmetrie aufbauen"), tr("Taste B: schlägt Stellen vor, an denen die Form um die Mitte doppelt so oft erscheint (Tasten 1–6 wählen); „n Schritte automatisch“ baut immer feinere Symmetrien.")),
                (tr("Stile"), tr("Menü → Farben → Stile: fertige Looks wie Kupfer-Relief, Neon-Filament oder Seidenstreifen. Alles lässt sich im Reiter „Farben“ weiter anpassen (Relief, Leuchten, Streifen, Iterationsregeln) – ohne Neuberechnung, außer bei den Streifen.")),
                (tr("KF-Orte"), tr("Ortstexte aus Kalles Fraktaler (.kfr mit Re, Im, Zoom, Iterations) lassen sich einfügen (Strg+V) oder öffnen.")),
                (tr("Orte"), tr("Reiter „Orte“: berühmte Stellen des aktuellen Fraktals (Schalter „Alle Fraktale“) und deine eigenen Fundorte mit Farben und Einstellungen.")),
                (tr("Aufgaben"), tr("Video und Bild speichern laufen im Hintergrund weiter – auch wenn du weiter erkundest oder das Fenster minimierst. Rechts unten zeigt ein Kasten den Stand.")),
                (tr("Video"), tr("Zoomflug hinein oder heraus, auf Wunsch mit laufenden Farben.")),
                (tr("Dateien"), tr(".fzl-Orte oder mit Fractalzoom gespeicherte Bilder ins Fenster ziehen, um sie zu öffnen.")),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(k).strong().color(p.accent));
                    ui.add(egui::Label::new(t).wrap());
                });
            }
            theme::section(ui, tr("Tipps"));
            for t in [
                tr("Die schönsten Stellen liegen am Rand des Fraktals – dort, wo es am unruhigsten ist."),
                tr("Wirkt das Bild an den Rändern ausgefranst oder flächig, erhöhe im Reiter „Ansicht“ die Iterationen (oder lass sie automatisch)."),
                tr("Im Reiter „Farben“ änderst du die Farben sofort, ohne neu zu rechnen. Probier „Zufall“ und die Vorlagen!"),
                tr("Erkunde in 720p oder kleiner (flüssig) und speichere fertige Bilder über „Bild speichern“ in 4K mit Kantenglättung."),
                tr("Fast alle Fraktale lassen sich beliebig tief zoomen. Nur Twist-Mandelbrot und Magnet-Potenz mit gebrochener Potenz b (z. B. 2,5) haben eine Grenze: Erscheint dort der Hinweis „Grenze der Rechengenauigkeit“, geht es nicht tiefer – zoome heraus."),
            ] {
                ui.label(format!("•  {t}"));
            }
            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(trf!(
                        "Fractalzoom {} · Icons: Phosphor (MIT) · Schriften: Segoe UI (System) bzw. egui-Standardschriften",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .size(12.0)
                    .color(p.text_weak),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::button(ui, format!("{}  {}", icon::INFO, tr("Über Fractalzoom"))).clicked() {
                        about = true;
                    }
                });
            });
            });
        });
        if about {
            self.dialog = Dialog::About;
        } else if close || modal.should_close() {
            self.dialog = Dialog::None;
        }
    }

    // --------------------------------------------------------------------------------------------
    // Über Fractalzoom

    fn about_dialog(&mut self, ctx: &egui::Context) {
        let icon_tex = self
            .about_icon
            .get_or_insert_with(|| {
                let n = crate::appicon::SIZE as usize;
                let img = egui::ColorImage::from_rgba_unmultiplied([n, n], &crate::appicon::rgba(crate::appicon::SIZE));
                ctx.load_texture("programmsymbol", img, egui::TextureOptions::LINEAR)
            })
            .clone();
        let mut close = false;
        let mut open_notices = false;
        let modal = egui::Modal::new(egui::Id::unique("ueber")).frame(dialog_frame(ctx)).show(ctx, |ui| {
            let p = theme::pal(ui);
            ui.set_width(520.0);
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(&icon_tex).fit_to_exact_size(egui::Vec2::splat(56.0)));
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Fractalzoom").heading().size(24.0));
                    ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).color(p.text_weak));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if theme::icon_button(ui, icon::X, tr("Schließen (Esc)"), true).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            ui.add(
                egui::Label::new(tr(
                    "Fraktale erkunden – vom Überblick bis in extreme Tiefen (Zoom bis über 10¹⁰⁰⁰), \
                     auf der Grafikkarte oder dem Prozessor, mit Farben, eigenen Fundorten, Bildern in 4K und Zoomvideos.",
                ))
                .wrap(),
            );
            theme::section(ui, tr("Mitwirkende und Quellen"));
            ui.add(
                egui::Label::new(tr(
                    "Eigene Implementierung. Mathematik nach öffentlichen Quellen: K. I. Martin 2013 \
                     (Perturbation), Zhuoran 2021 (Rebasing, bilineare Näherung), C. Heiland-Allen (Sprungtabellen, \
                     Perioden und Minibrot-Größe), T. J. Dekker 1971 (Double-Float), B. Ottosson 2020 (Oklab-Farbraum).",
                ))
                .wrap(),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr("Icons: Phosphor (MIT). Schrift: Segoe UI (Windows) bzw. egui-Standardschriften."))
                    .size(12.5)
                    .color(p.text_weak),
            );
            theme::section(ui, tr("Lizenzen"));
            ui.add(
                egui::Label::new(tr(
                    "Fractalzoom steht unter MIT OR Apache-2.0 (frei wählbar) und wird ohne Gewähr \
                     bereitgestellt. Es nutzt freie Bibliotheken (MIT, Apache-2.0, BSD, ISC, Zlib u. a.); \
                     ihre Lizenztexte sind im Programm enthalten.",
                ))
                .wrap(),
            );
            ui.add_space(6.0);
            if theme::primary_button(ui, format!("{}  {}", icon::FILE_HTML, tr("Lizenzhinweise öffnen"))).clicked() {
                open_notices = true;
            }
        });
        if open_notices {
            self.open_notices();
        }
        if close || modal.should_close() {
            self.dialog = Dialog::None;
        }
    }

    // --------------------------------------------------------------------------------------------
    // Dateidialoge für Orte

    pub fn save_location_dialog(&mut self) {
        let name = crate::paths::sanitize_file_name(&format!(
            "{} {}.fzl",
            tr(self.loc.formula.info().name),
            crate::win::local_timestamp()
        ));
        let dlg = rfd::FileDialog::new()
            .set_title(tr("Ort speichern"))
            .add_filter(tr("Fractalzoom-Ort"), &["fzl"])
            .set_file_name(name)
            .set_directory(crate::paths::pictures_dir().parent().map(|p| p.to_path_buf()).unwrap_or_default());
        if let Some(path) = dlg.save_file() {
            match crate::locfile::save(&path, &self.loc, &self.coloring) {
                Ok(()) => self.toasts.success(trf!("Ort gespeichert: {}", path.display())),
                Err(e) => self.toasts.error(e),
            }
        }
    }

    pub fn open_location_dialog(&mut self) {
        let dlg = rfd::FileDialog::new()
            .set_title(tr("Ort öffnen"))
            .add_filter(tr("Fractalzoom-Ort oder -Bild, KF-Ort"), &["fzl", "json", "png", "kfr"])
            .add_filter(tr("Alle Dateien"), &["*"]);
        if let Some(path) = dlg.pick_file() {
            self.open_location_file(&path);
        }
    }
}

/// Lizenzhinweise aller mitgelieferten Bibliotheken, ins Programm eingebettet: Die exe allein
/// erfüllt die Hinweispflichten (erzeugt mit `tools/licenses/generate-notices.sh`).
pub(crate) const NOTICES_HTML: &str = include_str!("../../../THIRD-PARTY-NOTICES.html");

/// Schreibt die eingebetteten Lizenzhinweise als `THIRD-PARTY-NOTICES.html` in den Datenordner
/// (nur wenn sie dort fehlen oder veraltet sind) und gibt den Pfad zurück.
pub(crate) fn write_notices(data_root: &Path) -> Result<PathBuf, String> {
    let path = data_root.join("THIRD-PARTY-NOTICES.html");
    if std::fs::read(&path).is_ok_and(|b| b == NOTICES_HTML.as_bytes()) {
        return Ok(path);
    }
    std::fs::create_dir_all(data_root).map_err(|e| format!("{}: {e}", data_root.display()))?;
    std::fs::write(&path, NOTICES_HTML).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

impl App {
    /// „Lizenzhinweise öffnen“ (Über-Dialog, Menü Hilfe): eingebettete Fassung im Browser zeigen.
    pub fn open_notices(&mut self) {
        match write_notices(&self.paths.root) {
            Ok(path) if crate::win::open_with_default_app(&path) => {
                log::info!("Lizenzhinweise geöffnet: {}", path.display());
            }
            Ok(path) => {
                self.toasts.error(trf!("Die Lizenzhinweise ließen sich nicht öffnen: {}", path.display()))
            }
            Err(e) => self.toasts.error(trf!("Die Lizenzhinweise ließen sich nicht schreiben: {}", e)),
        }
    }
}

pub(crate) fn dialog_frame(ctx: &egui::Context) -> egui::Frame {
    let dark = ctx.global_style().visuals.dark_mode;
    let p = if dark { &theme::DARK } else { &theme::LIGHT };
    egui::Frame::new()
        .fill(p.panel)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_BIG))
        .inner_margin(Margin::same(20))
        .shadow(egui::Shadow { offset: [0, 10], blur: 36, spread: 0, color: egui::Color32::from_black_alpha(160) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_embedded_and_written_once() {
        assert!(NOTICES_HTML.contains("Third-Party Notices") && NOTICES_HTML.contains("wgpu"));
        let dir = std::env::temp_dir().join(format!("fz-notices-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = write_notices(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), NOTICES_HTML);
        let t1 = std::fs::metadata(&p).unwrap().modified().unwrap();
        assert_eq!(write_notices(&dir).unwrap(), p);
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), t1, "unverändert: nicht neu schreiben");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
