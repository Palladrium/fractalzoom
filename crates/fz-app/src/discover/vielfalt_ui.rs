//! Oberfläche der Vielfalt-Galerie (Entdecken Welle 2, P5-3; Entwurf `v2-funktionen.md` §6.4).
//!
//! - Großes Fenster über dem Bild: Gitter **Strukturtyp (Zeilen) × Tiefe (Spalten)**, 5 × 4 Felder, je
//!   Feld die beste Stelle über die übrigen Merkmale; darüber Filter für Symmetrie und Feinheit
//!   (Box-Dimension) sowie Suchzeit und Bilderzahl (Budget, einstellbar).
//! - Karte: Mausüber zeigt Zoom, Wert, Symmetrie, Feinheit und Weg; Klick fliegt hin; ☆ speichert
//!   unter „Meine Fundorte“; Rechtsklick zeigt alle Varianten des Felds.
//! - Vorschaubilder in der Färbung des Laufs; nach einer Farbänderung neu gefärbt aus den Rohdaten
//!   (halbe Größe), ohne neu zu rechnen.
//! - Der Lauf läuft im Hintergrund weiter (Aufgaben-Kasten), auch wenn das Fenster zu ist.

use std::collections::HashMap;

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use fz_color::Coloring;
use fz_core::Location;
use fz_i18n::{dec, tr, trc, trf};

use super::vielfalt::{self, Budget, DEPTH_BOUNDS_DEC, Elite, GalleryRun, RunConfig, RunStatus, SYMMETRIES, Structure};
use crate::app::App;
use crate::theme::{self, icon};

/// Zustand der Galerie (ein Feld in [`super::DiscoverState`]).
#[derive(Default)]
pub struct GalleryState {
    /// Fenster sichtbar.
    pub open: bool,
    /// Letzter Lauf (läuft oder fertig) mit seinem Archiv.
    pub run: Option<GalleryRun>,
    pub budget: Budget,
    /// Filter: Symmetrieklasse (Index in [`SYMMETRIES`]) bzw. Dimensionsklasse.
    pub sym_filter: Option<u8>,
    pub dim_filter: Option<u8>,
    /// Varianten-Liste eines Felds (Rechtsklick).
    pub variants: Option<(Structure, u8)>,
    /// Färbung, mit der der Lauf seine Bilder gefärbt hat.
    run_coloring: Option<Coloring>,
    /// Vorschaubilder je Elite: (Farbstand der App, Textur).
    textures: HashMap<u64, (u64, egui::TextureHandle)>,
    /// Ende des Laufs schon gemeldet.
    done_announced: bool,
    runs: u64,
}

impl GalleryState {
    pub fn is_running(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.is_running())
    }

    /// Stand des Laufs, Phase und Ende in der Sprache der Oberfläche (Fenster, Aufgaben-Kasten).
    pub fn status(&self) -> Option<RunStatus> {
        self.run.as_ref().map(|r| {
            let mut st = r.status();
            st.phase = tr(&st.phase).to_string();
            st.end_reason = tr(&st.end_reason).to_string();
            st
        })
    }

    /// Kopie des Archivs (Automatik, Protokoll).
    pub fn archive(&self) -> Option<vielfalt::Archive> {
        self.run.as_ref().and_then(|r| r.archive.lock().ok().map(|a| a.clone()))
    }
}

/// Spaltenköpfe: absolute Zoomwerte der relativen Tiefenklassen.
pub fn depth_labels(start_log10: f64) -> [String; 4] {
    let z = |d: f64| theme::zoom_label(start_log10 + d);
    let b = DEPTH_BOUNDS_DEC;
    [
        trf!("bis Zoom {}", z(b[0])),
        format!("Zoom {} – {}", z(b[0]), z(b[1])),
        format!("Zoom {} – {}", z(b[1]), z(b[2])),
        trf!("tiefer als {}", z(b[2])),
    ]
}

/// Text zu einer Stelle (Mausüber).
pub fn elite_text(e: &Elite) -> String {
    let (m, v) = e.metrics.symmetry;
    let sym = if v >= vielfalt::SYM_MIN { trf!("{}-fach (Wert {})", m, dec(v as f64, 2)) } else { tr("keine deutliche").to_string() };
    let dim = e
        .metrics
        .dimension
        .map(|d| format!("{} ({})", dec(d as f64, 2), vielfalt::dimension_name(e.cell.dimension)))
        .unwrap_or_else(|| "–".into());
    trf!(
        "{} · Zoom {}\nWert {} · Symmetrie {}\nFeinheit (Dimension) {} · Innenfläche {} %\nWeg: {}\n\nKlick: hinfliegen · Stern: merken · Rechtsklick: Varianten",
        tr(e.cell.structure.name_de()),
        theme::zoom_label(e.loc.zoom_log10()),
        dec(e.score as f64, 2),
        sym,
        dim,
        dec(e.metrics.interior as f64 * 100.0, 0),
        e.path_label()
    )
}

impl App {
    /// Galerie öffnen/schließen (Taste G, Menü, Werkzeugleiste). Beim ersten Öffnen startet die
    /// Suche an der aktuellen Ansicht.
    pub fn toggle_gallery(&mut self) {
        let g = &mut self.discover.gallery;
        if g.open {
            g.open = false;
            g.variants = None;
            return;
        }
        g.open = true;
        if g.run.is_none() {
            self.start_gallery(false);
        }
    }

    /// Startet einen Lauf: neu an der Ansicht oder (`resume`) mit dem vorhandenen Archiv.
    pub fn start_gallery(&mut self, resume: bool) {
        let archive = if resume { self.discover.gallery.archive() } else { None };
        let mut start = self.loc.clone();
        let [_, h] = self.explore_size();
        start.ensure_precision(h);
        self.discover.gallery.runs += 1;
        let cfg = RunConfig {
            start,
            coloring: self.coloring.clone(),
            budget: self.discover.gallery.budget,
            seed: self.frame_no.wrapping_mul(0x9E37_79B9) ^ self.discover.gallery.runs,
            prefer_deep: false,
        };
        let sub = self.engine().submitter();
        let g = &mut self.discover.gallery;
        g.run_coloring = Some(cfg.coloring.clone());
        if !resume {
            g.textures.clear();
            g.variants = None;
        }
        g.run = Some(GalleryRun::start(cfg, sub, archive));
        g.done_announced = false;
        g.open = true;
    }

    /// Laufende Suche anhalten (das Archiv bleibt).
    pub fn stop_gallery(&mut self) {
        if let Some(r) = &self.discover.gallery.run {
            r.cancel();
        }
    }

    /// Je Frame: Ende melden, Vorschaubilder aufräumen.
    pub fn poll_gallery(&mut self, ctx: &egui::Context) {
        let g = &mut self.discover.gallery;
        let Some(r) = &g.run else { return };
        if r.is_running() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        if !g.done_announced {
            g.done_announced = true;
            let st = r.status();
            let (n, fields) = r.archive.lock().map(|a| (a.len(), a.filled_fields())).unwrap_or((0, 0));
            let msg = if n == 0 {
                trf!("Vielfalt-Galerie: keine Stellen gefunden ({}).", tr(&st.end_reason))
            } else {
                trf!(
                    "Vielfalt-Galerie fertig: {} Stellen in {} von 20 Feldern ({} Bilder, {} s).",
                    n,
                    fields,
                    st.evaluations,
                    dec(st.elapsed_s, 0)
                )
            };
            self.toasts.info(msg);
        }
    }

    /// Stelle unter „Meine Fundorte“ speichern (mit der aktuellen Färbung). `label`: Strukturtyp
    /// (deutscher Name, hier übersetzt).
    pub fn save_found_place(&mut self, loc: &Location, label: &str) {
        let id = self.bookmarks.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let name = format!("{} · {}", tr(label), crate::bookmarks::suggest_name(loc));
        self.bookmarks.insert(
            0,
            crate::bookmarks::Bookmark {
                id,
                name: name.clone(),
                created: crate::bookmarks::now_unix(),
                location: loc.to_dto(),
                coloring: self.coloring.clone(),
            },
        );
        self.save_bookmarks();
        self.toasts.success(trf!("„{}“ unter „Meine Fundorte“ gespeichert.", name));
    }

    /// Vorschaubild einer Stelle (gefärbt wie der Lauf; nach Farbänderung neu aus den Rohdaten).
    fn gallery_texture(&mut self, ctx: &egui::Context, e: &Elite) -> egui::TextureId {
        let ver = self.coloring_version;
        let g = &mut self.discover.gallery;
        if let Some((v, t)) = g.textures.get(&e.id)
            && *v == ver
        {
            return t.id();
        }
        let same = g.run_coloring.as_ref() == Some(&self.coloring);
        let (w, h, rgba) = if same && e.rgba.len() == (vielfalt::THUMB_SIZE.0 * vielfalt::THUMB_SIZE.1 * 4) as usize {
            (vielfalt::THUMB_SIZE.0, vielfalt::THUMB_SIZE.1, e.rgba.as_ref().clone())
        } else {
            (e.raw.width, e.raw.height, fz_color::colorize(&e.raw, &self.coloring))
        };
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let tex = ctx.load_texture(format!("vielfalt-{}", e.id), img, egui::TextureOptions::LINEAR);
        let id = tex.id();
        g.textures.insert(e.id, (ver, tex));
        id
    }

    /// Das Galerie-Fenster über dem Bild.
    pub fn gallery_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        // Stand unter der Sperre lesen, dann ohne Sperre zeichnen
        let (sym_f, dim_f) = (self.discover.gallery.sym_filter, self.discover.gallery.dim_filter);
        let status = self.discover.gallery.status();
        let running = self.discover.gallery.is_running();
        let (grid, start_log10, n_elites, ids, start_loc) = match &self.discover.gallery.run {
            Some(r) => {
                let a = r.archive.lock().unwrap_or_else(|e| e.into_inner());
                let grid: Vec<Vec<Option<Elite>>> =
                    a.projection(sym_f, dim_f).into_iter().map(|row| row.into_iter().map(|e| e.cloned()).collect()).collect();
                let ids: Vec<u64> = a.cells.values().map(|e| e.id).collect();
                (grid, a.start_zoom_log10(), a.len(), ids, a.start.clone())
            }
            None => (vec![vec![None; 4]; 5], self.loc.zoom_log10(), 0, Vec::new(), None),
        };
        // Zeilen, die es für diese Formel nicht geben kann (Spiralen nur mit den Strukturwerkzeugen,
        // Beckengrenzen nur bei Konvergenz-Fraktalen), entfallen, solange sie leer sind
        let start_loc = start_loc.unwrap_or_else(|| self.loc.clone());
        let show_row: Vec<bool> = Structure::ALL
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let possible = match s {
                    Structure::Spiral => super::structure_availability(&start_loc).0,
                    Structure::Basin => start_loc.formula.info().kind != fz_core::formula::FormulaKind::Escape,
                    _ => true,
                };
                possible || grid[i].iter().any(|e| e.is_some())
            })
            .collect();
        // Vorschaubilder, die es nicht mehr gibt, freigeben
        self.discover.gallery.textures.retain(|id, _| ids.contains(id));
        let mut tex: HashMap<u64, egui::TextureId> = HashMap::new();
        for e in grid.iter().flatten().flatten() {
            let t = self.gallery_texture(ctx, e);
            tex.insert(e.id, t);
        }
        let labels = depth_labels(start_log10);
        let mut budget = self.discover.gallery.budget;
        let (mut sym, mut dim) = (sym_f, dim_f);
        let mut fly: Option<(Location, String)> = None;
        let mut save: Option<(Location, String)> = None;
        let mut variants: Option<(Structure, u8)> = None;
        let (mut close, mut start_new, mut resume, mut stop) = (false, false, false, false);
        let panel_w = (rect.width() - 24.0).clamp(420.0, 1240.0);
        let panel_h = (rect.height() - 24.0).max(300.0);
        egui::Area::new(egui::Id::unique("vielfalt-galerie"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(rect.center())
            .show(ctx, |ui| {
                let p = theme::pal(ui);
                super::ui::panel_frame(p).show(ui, |ui| {
                    ui.set_width(panel_w - 24.0);
                    ui.set_max_height(panel_h - 24.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}  {}", icon::SQUARES_FOUR, tr("Vielfalt-Galerie"))).heading());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, icon::X, tr("Schließen (Esc, G) – die Suche läuft weiter"), true).clicked() {
                                close = true;
                            }
                        });
                    });
                    theme::hint(
                        ui,
                        tr("Verschiedene schöne Stellen ab der Ansicht beim Start – nach Art (Zeilen) und Tiefe (Spalten). Klick auf ein Bild fliegt hin, der Stern (oben rechts auf dem Bild) speichert es unter „Meine Fundorte“."),
                    );
                    ui.add_space(4.0);
                    // Budget und Knöpfe
                    ui.horizontal_wrapped(|ui| {
                        ui.add_enabled_ui(!running, |ui| {
                            ui.label(tr("Suchzeit"));
                            ui.add(egui::Slider::new(&mut budget.seconds, 20.0..=600.0).logarithmic(true).suffix(" s").max_decimals(0))
                                .on_hover_text(tr("Höchstens so lange sucht die Galerie (Standard 60 s)."));
                            ui.label(trc("galerie", "Bilder"));
                            ui.add(egui::Slider::new(&mut budget.evaluations, 50..=2000).logarithmic(true))
                                .on_hover_text(tr("Höchstens so viele Probebilder (240p) rechnet die Galerie (Standard 150)."));
                        });
                        if running {
                            if theme::button(ui, format!("{}  {}", icon::STOP, tr("Anhalten")))
                                .on_hover_text(tr("Suche beenden – die gefundenen Stellen bleiben"))
                                .clicked()
                            {
                                stop = true;
                            }
                        } else {
                            if theme::primary_button(ui, format!("{}  {}", icon::PLAY, tr("Hier neu suchen")))
                                .on_hover_text(tr("Neue Suche ab der jetzigen Ansicht (die bisherigen Stellen werden verworfen)"))
                                .clicked()
                            {
                                start_new = true;
                            }
                            if n_elites > 0
                                && theme::button(ui, format!("{}  {}", icon::ARROWS_CLOCKWISE, tr("Weitersuchen")))
                                    .on_hover_text(tr("Mit den gefundenen Stellen weitersuchen (gleicher Start)"))
                                    .clicked()
                            {
                                resume = true;
                            }
                        }
                    });
                    if let Some(st) = &status {
                        let text = trf!(
                            "{} von {} Bildern · {} s · {} Stellen",
                            st.evaluations,
                            st.budget.evaluations,
                            dec(st.elapsed_s, 0),
                            n_elites
                        );
                        theme::big_progress(ui, if running { st.fraction() } else { 1.0 }, &text, false);
                        let phase = if running { st.phase.clone() } else { trf!("Fertig: {}", st.end_reason) };
                        ui.label(RichText::new(phase).size(12.0).color(p.text_weak));
                    }
                    // Filter
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Symmetrie:")).color(p.text_weak));
                        let mut s_opt: Vec<(Option<u8>, String)> = vec![(None, trc("filter", "alle").into()), (Some(0), trc("filter", "keine").into())];
                        s_opt.extend((1..SYMMETRIES.len()).map(|i| (Some(i as u8), trf!("{}-fach", SYMMETRIES[i]))));
                        for (v, l) in s_opt {
                            if ui.selectable_label(sym == v, l).clicked() {
                                sym = v;
                            }
                        }
                        ui.add_space(12.0);
                        ui.label(RichText::new(tr("Feinheit:")).color(p.text_weak))
                            .on_hover_text(tr("Box-Dimension der Ränder: ruhig (1,2) bis sehr fein (1,8)"));
                        let mut d_opt: Vec<(Option<u8>, String)> = vec![(None, trc("filter", "alle").into())];
                        d_opt.extend((0..4u8).map(|i| (Some(i), vielfalt::dimension_name(i).to_string())));
                        for (v, l) in d_opt {
                            if ui.selectable_label(dim == v, l).clicked() {
                                dim = v;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    // Gitter
                    let label_w = 96.0;
                    let gap = 8.0;
                    let avail = ui.available_width();
                    // Karten so groß, dass alle fünf Zeilen ohne Rollen passen (wenn möglich)
                    let avail_h = ui.available_height();
                    let grid_h = if avail_h.is_finite() && avail_h > 150.0 { avail_h } else { panel_h - 240.0 };
                    let n_rows = show_row.iter().filter(|b| **b).count().max(1) as f32;
                    let cw_h = ((grid_h - 24.0) / n_rows - 4.0 - 18.0 - 6.0) * 16.0 / 9.0;
                    let cw = ((avail - label_w - 4.0 * gap - 16.0) / 4.0).min(cw_h).clamp(90.0, 260.0);
                    // Gitter waagerecht mittig
                    let indent = ((avail - (label_w + gap + 4.0 * (cw + gap))) / 2.0).max(0.0);
                    egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(indent + label_w + gap);
                            for l in &labels {
                                ui.add_sized(Vec2::new(cw, 18.0), egui::Label::new(RichText::new(l).size(12.0).color(p.text_weak)).truncate());
                                ui.add_space(gap - ui.spacing().item_spacing.x);
                            }
                        });
                        for (row, s) in Structure::ALL.iter().enumerate() {
                            if !show_row[row] {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                ui.add_space(indent);
                                ui.add_sized(Vec2::new(label_w, cw * 9.0 / 16.0), egui::Label::new(RichText::new(tr(s.name_de())).strong()))
                                    .on_hover_text(s.tip());
                                ui.add_space(gap - ui.spacing().item_spacing.x);
                                for (col, cell) in grid[row].iter().enumerate() {
                                    match cell {
                                        Some(e) => {
                                            let (r, star) = gallery_card(ui, p, cw, tex.get(&e.id).copied(), &card_caption(e));
                                            if star {
                                                save = Some((e.loc.clone(), e.cell.structure.name_de().to_string()));
                                            } else if r.clicked() {
                                                fly = Some((e.loc.clone(), trf!("Vielfalt: {}", tr(e.cell.structure.name_de()))));
                                            }
                                            if r.secondary_clicked() {
                                                variants = Some((*s, col as u8));
                                            }
                                            r.on_hover_text(elite_text(e));
                                        }
                                        None => empty_card(ui, p, cw, running),
                                    }
                                    ui.add_space(gap - ui.spacing().item_spacing.x);
                                }
                            });
                            ui.add_space(4.0);
                        }
                    });
                });
            });
        // Varianten eines Felds
        if let Some((s, d)) = self.discover.gallery.variants {
            let list: Vec<Elite> = self
                .discover
                .gallery
                .run
                .as_ref()
                .and_then(|r| r.archive.lock().ok().map(|a| a.variants(s, d).into_iter().take(12).cloned().collect()))
                .unwrap_or_default();
            let mut tex2: Vec<Option<egui::TextureId>> = Vec::new();
            for e in &list {
                tex2.push(Some(self.gallery_texture(ctx, e)));
            }
            let mut close_v = false;
            egui::Area::new(egui::Id::unique("vielfalt-varianten"))
                .order(egui::Order::Tooltip)
                .pivot(Align2::CENTER_CENTER)
                .fixed_pos(rect.center())
                .show(ctx, |ui| {
                    let p = theme::pal(ui);
                    super::ui::panel_frame(p).show(ui, |ui| {
                        ui.set_max_width((rect.width() - 80.0).min(900.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(trf!("{} – alle Varianten ({})", tr(s.name_de()), labels[d.min(3) as usize])).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::icon_button(ui, icon::X, tr("Schließen"), true).clicked() {
                                    close_v = true;
                                }
                            });
                        });
                        theme::hint(ui, tr("Gleiche Art und Tiefe, verschiedene Symmetrie und Feinheit."));
                        ui.horizontal_wrapped(|ui| {
                            for (e, t) in list.iter().zip(&tex2) {
                                let (r, star) = gallery_card(ui, p, 180.0, *t, &card_caption(e));
                                if star {
                                    save = Some((e.loc.clone(), e.cell.structure.name_de().to_string()));
                                } else if r.clicked() {
                                    fly = Some((e.loc.clone(), trf!("Vielfalt: {}", tr(e.cell.structure.name_de()))));
                                    close_v = true;
                                }
                                r.on_hover_text(elite_text(e));
                            }
                        });
                    });
                });
            if close_v {
                self.discover.gallery.variants = None;
            }
        }
        let g = &mut self.discover.gallery;
        g.budget = budget;
        g.sym_filter = sym;
        g.dim_filter = dim;
        if variants.is_some() {
            g.variants = variants;
        }
        if close {
            g.open = false;
            g.variants = None;
        }
        if stop {
            self.stop_gallery();
        }
        if start_new {
            self.start_gallery(false);
        } else if resume {
            self.start_gallery(true);
        }
        if let Some((loc, name)) = save {
            self.save_found_place(&loc, &name);
        }
        if let Some((loc, label)) = fly {
            self.discover.gallery.open = false;
            self.discover.gallery.variants = None;
            self.fly_to(loc, &label);
        }
    }
}

/// Bildunterschrift einer Karte: Zoom und Wert.
fn card_caption(e: &Elite) -> String {
    trf!("{} · Wert {}", theme::zoom_label(e.loc.zoom_log10()), dec(e.score as f64, 2))
}

/// Karte einer Stelle mit Stern (☆ = merken). Rückgabe: Antwort der Karte, Stern geklickt.
fn gallery_card(ui: &mut egui::Ui, p: &theme::Palette, w: f32, tex: Option<egui::TextureId>, caption: &str) -> (egui::Response, bool) {
    let img_h = (w * 9.0 / 16.0).round();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, img_h + 18.0), Sense::click());
    let img = Rect::from_min_size(rect.min, Vec2::new(w, img_h));
    let star_rect = Rect::from_min_size(Pos2::new(img.right() - 30.0, img.top() + 4.0), Vec2::new(26.0, 26.0));
    let star = ui.interact(star_rect, resp.id.with("stern"), Sense::click());
    if ui.is_rect_visible(rect) {
        match tex {
            Some(t) => theme::paint_texture_rounded(ui.painter(), img, t, theme::RADIUS),
            None => theme::paint_placeholder(ui, img, theme::RADIUS),
        }
        let stroke = if resp.hovered() { Stroke::new(2.0, p.accent) } else { Stroke::new(1.0, p.border) };
        ui.painter().rect_stroke(img, CornerRadius::same(theme::RADIUS), stroke, egui::StrokeKind::Outside);
        if resp.hovered() || star.hovered() {
            ui.painter().circle_filled(star_rect.center(), 12.0, Color32::from_black_alpha(if star.hovered() { 220 } else { 150 }));
            ui.painter().text(
                star_rect.center(),
                Align2::CENTER_CENTER,
                icon::STAR,
                FontId::proportional(16.0),
                if star.hovered() { Color32::from_rgb(255, 210, 80) } else { Color32::WHITE },
            );
        }
        // Unterschrift auf Kartenbreite kürzen (sonst überlappen Nachbarkarten; voller Text im Tooltip)
        let mut job = egui::text::LayoutJob::simple_singleline(caption.to_string(), FontId::proportional(12.0), p.text_weak);
        job.wrap = egui::text::TextWrapping {
            max_width: (w - 4.0).max(8.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(img.left() + 2.0, img.bottom() + 3.0), galley, p.text_weak);
    }
    if star.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let star_clicked = star.on_hover_text(tr("Unter „Meine Fundorte“ speichern")).clicked();
    (resp, star_clicked)
}

/// Leeres Feld (grau).
fn empty_card(ui: &mut egui::Ui, p: &theme::Palette, w: f32, running: bool) {
    let img_h = (w * 9.0 / 16.0).round();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, img_h + 18.0), Sense::hover());
    let img = Rect::from_min_size(rect.min, Vec2::new(w, img_h));
    ui.painter().rect_filled(img, CornerRadius::same(theme::RADIUS), p.surface.gamma_multiply(0.7));
    ui.painter().rect_stroke(img, CornerRadius::same(theme::RADIUS), Stroke::new(1.0, p.border), egui::StrokeKind::Outside);
    ui.painter().text(
        img.center(),
        Align2::CENTER_CENTER,
        if running { tr("wird gesucht …") } else { tr("noch leer") },
        FontId::proportional(12.0),
        p.text_weak,
    );
}
