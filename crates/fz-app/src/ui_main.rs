//! Frame-Ablauf (`eframe::App`), Tastenkürzel, Dateien per Drag & Drop, Automatik-Schritte.

use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use fz_core::{FormulaId, Location};
use fz_i18n::{tr, trf};

use crate::app::{App, Dialog, tab_from_name};
use crate::script::{Action, Wait};
use crate::settings::{Resolution, ThemeChoice};

impl eframe::App for App {
    /// Alles ohne Zeichnen (läuft auch bei minimiertem Fenster): Engine abfragen und beauftragen,
    /// Vorschaubilder, Export, Farbanimation, Automatik.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.engine.is_none() {
            return;
        }
        self.frame_no += 1;
        // Automatik im Hintergrund: Das Fenster wird erst nach dem ersten Bild sichtbar (eframe); in den
        // ersten Frames hinter die anderen Fenster legen, ohne es zu aktivieren.
        if self.frame_no <= 12 && self.script.is_some() {
            crate::win::send_script_window_to_back();
        }
        self.frame_stats.begin_frame();
        self.apply_style_if_needed(ctx);
        self.poll_engine(frame);
        self.poll_minibrot();
        self.poll_discover(ctx);
        {
            let engine = self.engine.as_ref().expect("Engine");
            self.thumbs.poll(ctx, engine);
        }
        if let Some(r) = self.export.poll() {
            match r {
                Ok(p) => {
                    self.toasts.success(trf!("Bild gespeichert: {}", p.display()));
                    if let crate::export::Phase::Done(_, secs) = &self.export.phase {
                        let secs = *secs;
                        self.task_image_finished(p, secs);
                    }
                }
                Err(e) => {
                    if e != "Abgebrochen." {
                        self.toasts.error(e)
                    }
                }
            }
        }
        self.poll_video(ctx);
        self.animate_colors(ctx);
        if self.anim.as_ref().is_some_and(|a| a.progress(Instant::now()) >= 1.0) {
            self.anim = None;
        }
        self.script_step(ctx);
        self.pump_engine();
        if self.settings_check.elapsed() > Duration::from_secs(3) {
            self.settings_check = Instant::now();
            self.persist(false);
        }
        if self.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.request_repaint_if_busy(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.engine.is_none() {
            return;
        }
        self.handle_input_events(&ctx);
        self.handle_shortcuts(&ctx);

        self.ui_toolbar(ui);
        self.ui_statusbar(ui);
        self.ui_side_panel(ui);
        self.ui_canvas(ui);
        self.ui_task_box(&ctx);
        self.ui_dialogs(&ctx);
        let toast_area = self.canvas.image_rect.unwrap_or_else(|| ctx.content_rect());
        self.toasts.show(&ctx, toast_area);

        // Änderungen dieses Frames sofort weitergeben (gedrosselt in pump_engine)
        self.pump_engine();
        self.request_repaint_if_busy(&ctx);
        self.frame_stats.end_frame();
    }

    /// Automatik: echte Zeiger-Ereignisse verwerfen, künstliche einspeisen.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.script.is_some() {
            raw.events
                .retain(|e| !crate::inject::is_pointer_event(e) && !matches!(e, egui::Event::ModifiersChanged(_)));
            if let Some((batch, mods)) = self.injector.next_frame() {
                raw.events.push(egui::Event::ModifiersChanged(mods));
                raw.events.extend(batch);
            }
        }
    }

    fn on_exit(&mut self) {
        self.shutdown();
    }
}

impl App {
    fn request_repaint_if_busy(&self, ctx: &egui::Context) {
        let busy = self.is_computing()
            || self.thumbs.busy()
            || self.export.is_busy()
            || self.color_cycle
            || self.script.is_some()
            || self.anim.is_some()
            || self.minibrot.is_some()
            || self.discover.busy()
            || self.discover.flight.is_some();
        if busy {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    /// „Farben laufen lassen“: Phase langsam verschieben (≈ 30 Mal pro Sekunde neu färben).
    fn animate_colors(&mut self, ctx: &egui::Context) {
        if !self.color_cycle {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.coloring.offset = (self.coloring.offset + dt * self.settings.color_cycle_speed).rem_euclid(1.0);
        if self.last_coloring_change.elapsed() > Duration::from_millis(30) {
            self.coloring_changed();
        }
    }

    /// Zwischenablage (Einfügen) und Dateien per Drag & Drop.
    fn handle_input_events(&mut self, ctx: &egui::Context) {
        let (pastes, dropped): (Vec<String>, Vec<std::path::PathBuf>) = ctx.input(|i| {
            let p = i
                .events
                .iter()
                .filter_map(|e| if let egui::Event::Paste(s) = e { Some(s.clone()) } else { None })
                .collect();
            let d = i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect();
            (p, d)
        });
        let text_focus = ctx.text_edit_focused();
        for s in pastes {
            if self.paste_pending || (!text_focus && self.dialog == Dialog::None) {
                self.apply_location_text(&s);
            }
            self.paste_pending = false;
        }
        for p in dropped {
            self.open_location_file(&p);
        }
        // Kopieren (Strg+C ohne aktives Textfeld) → Ort als JSON
        let copy = !text_focus
            && self.dialog == Dialog::None
            && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        if copy {
            self.copy_location(ctx);
        }
    }

    pub fn copy_location(&mut self, ctx: &egui::Context) {
        ctx.copy_text(crate::locfile::to_text(&self.loc, None));
        self.toasts.info(tr("Ort in die Zwischenablage kopiert."));
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let k = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let kc = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if k(Key::F1) {
            self.dialog = if self.dialog == Dialog::Help { Dialog::None } else { Dialog::Help };
        }
        if k(Key::Escape) {
            if self.dialog != Dialog::None && !self.export.is_busy() {
                self.dialog = Dialog::None;
            } else if self.suggestions.is_some() {
                self.suggestions = None;
            } else if self.canvas.box_start.is_some() || self.canvas.mode != crate::app::CanvasMode::Normal {
                self.canvas.box_start = None;
                self.canvas.mode = crate::app::CanvasMode::Normal;
            } else if self.close_discover_overlays() {
                // Entdecken: Spiralflug, Vorschau, Zielwahl oder Markierungen geschlossen
            } else if self.color_cycle {
                self.color_cycle = false;
            }
        }
        if k(Key::F11) {
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
        if self.dialog != Dialog::None || ctx.text_edit_focused() {
            return;
        }
        let [w, h] = self.explore_size();
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        if kc(Key::S) {
            self.open_export_dialog();
        }
        if kc(Key::B) || kc(Key::D) {
            self.add_bookmark(None);
        }
        if kc(Key::O) {
            self.open_location_dialog();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
            self.save_location_dialog();
        }
        if kc(Key::V) {
            self.paste_pending = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        // Entdecken Welle 2: Autopilot-Tasten (Rücktaste = „Zurück“ des Autopiloten statt Verlauf)
        if self.discover.autopilot.is_some() {
            if k(Key::Backspace) {
                self.autopilot_back();
            }
            if k(Key::Space) {
                let paused = self.discover.autopilot.as_ref().is_some_and(|a| a.paused);
                self.autopilot_pause(!paused);
            }
            if k(Key::L) {
                self.autopilot_like();
            }
        }
        if kc(Key::Z) || k(Key::Backspace) || ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowLeft)) {
            self.go_back();
        }
        if kc(Key::Y) || ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowRight)) {
            self.go_forward();
        }
        if k(Key::Plus) || k(Key::Equals) || ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Plus)) {
            self.zoom_at_animated(cx, cy, 2.0);
        }
        if k(Key::Minus) {
            self.zoom_at_animated(cx, cy, 0.5);
        }
        if k(Key::Home) {
            self.go_home();
        }
        let step = |fine: bool| if fine { 0.02 } else { 0.1 };
        for (key, dx, dy) in [
            (Key::ArrowLeft, 1.0, 0.0),
            (Key::ArrowRight, -1.0, 0.0),
            (Key::ArrowUp, 0.0, 1.0),
            (Key::ArrowDown, 0.0, -1.0),
        ] {
            for (mods, fine) in [(Modifiers::NONE, false), (Modifiers::SHIFT, true)] {
                if ctx.input_mut(|i| i.consume_key(mods, key)) {
                    let s = step(fine) * h as f64;
                    self.pan_content(dx * s, dy * s);
                }
            }
        }
        if k(Key::E) {
            self.open_suggestions();
        }
        if k(Key::M) {
            if self.discover.hint.as_ref().is_some_and(|h| h.finding.nucleus.is_some()) && self.discover.chooser.is_none() {
                self.follow_hint();
            } else {
                self.start_minibrot();
            }
        }
        // Entdecken V2: Was ist hier? (I), Form verdoppeln (F), Spirale (S), Spiralflug (Umschalt+S),
        // Interessant-Karte (H)
        if k(Key::I) {
            self.toggle_structures();
        }
        if k(Key::F) {
            self.start_double_pick();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::S)) {
            self.toggle_spiral_flight();
        }
        if k(Key::S) {
            self.start_spiral();
        }
        if k(Key::H) {
            self.toggle_heat_map();
        }
        // Welle 2: Vielfalt-Galerie (G), Autopilot (A), Symmetrie aufbauen (B)
        if k(Key::G) {
            self.toggle_gallery();
        }
        if k(Key::A) {
            self.toggle_autopilot();
        }
        if k(Key::B) {
            self.toggle_morph();
        }
        if k(Key::R) {
            self.random_colors();
        }
        if k(Key::P) {
            self.settings.side_panel_open = !self.settings.side_panel_open;
        }
        if k(Key::J) {
            self.toggle_julia();
        }
        // Drehen in 15°-Schritten (Q links, W rechts)
        for (key, d) in [(Key::Q, 15.0), (Key::W, -15.0)] {
            if k(key) {
                self.rotate_by(d);
            }
        }
    }

    pub fn random_colors(&mut self) {
        let seed =
            Instant::now().duration_since(self.started).as_nanos() as u64 ^ self.frame_no.wrapping_mul(0x9E37_79B9);
        let mut c = self.coloring.clone();
        c.gradient = fz_color::presets::random(seed);
        self.set_coloring(c);
    }

    /// Entdecken: Vorschläge aus dem letzten fertigen Bild.
    pub fn open_suggestions(&mut self) {
        let Some(raw) = self.engine().last_raw() else {
            self.toasts.info(tr("Einen Moment – das Bild wird noch berechnet."));
            return;
        };
        let Some(base) = self.loc_of_gen(self.last_done_gen).cloned() else { return };
        let seed = self.suggestions.as_ref().map(|s| s.seed + 1).unwrap_or(self.frame_no);
        let spots = crate::discover::suggestions(&raw, 6, seed);
        if spots.is_empty() {
            self.toasts.info(tr("Hier gibt es wenig Details – zoome etwas heraus oder wähle eine andere Stelle."));
            return;
        }
        self.thumbs.forget_prefix("sug:");
        self.close_chooser();
        let [w, h] = [raw.width, raw.height];
        let items = spots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut l = base.clone();
                l.center_on_pixel(s.x as f64, s.y as f64, w, h);
                l.zoom_at(w as f64 / 2.0, h as f64 / 2.0, s.zoom_factor, w, h);
                if self.settings.auto_iterations {
                    l.max_iter = self.autoiter.value(l.formula.info().default_max_iter, l.zoom_log10());
                }
                (l, format!("sug:{seed}:{i}"))
            })
            .collect();
        let collapsed = self.suggestions.as_ref().is_some_and(|s| s.collapsed);
        self.suggestions = Some(crate::app::Suggestions { items, seed, collapsed });
    }

    // --------------------------------------------------------------------------------------------
    // Automatik

    fn script_step(&mut self, ctx: &egui::Context) {
        let Some(mut r) = self.script.take() else { return };
        let now = Instant::now();
        let ready = match &mut r.wait {
            Wait::None => true,
            Wait::Frames(n) => {
                if *n == 0 {
                    true
                } else {
                    *n -= 1;
                    false
                }
            }
            Wait::Until(t) => now >= *t,
            Wait::Done { deadline, started } => {
                let done = !self.is_computing()
                    && !self.thumbs.busy()
                    && self.anim.is_none()
                    && self.minibrot.is_none()
                    && !self.discover.busy()
                    && self.status.view_generation == self.current_gen;
                if done {
                    let ms = started.elapsed().as_secs_f64() * 1000.0;
                    let msg = format!("  fertig nach {ms:.0} ms ({}, {})", self.status.backend, self.status.message);
                    r.log(&msg);
                    true
                } else if now > *deadline {
                    r.fail("Zeitüberschreitung beim Warten auf die Ansicht");
                    true
                } else {
                    false
                }
            }
            Wait::Screenshot { rx, tx, file, deadline, retry } => match rx.try_recv() {
                Ok(img) => {
                    let file = file.clone();
                    let [w, h] = [img.width(), img.height()];
                    let mut rgba = img.as_raw().to_vec();
                    for px in rgba.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                    match crate::pngio::write_rgba8_simple(&file, w as u32, h as u32, &rgba) {
                        Ok(()) => r.log(&format!("  Bildschirmfoto {} ({w}×{h})", file.display())),
                        Err(e) => r.fail(&format!("Bildschirmfoto {}: {e}", file.display())),
                    }
                    true
                }
                Err(_) => {
                    if now > *deadline {
                        r.fail("Bildschirmfoto kam nicht an");
                        true
                    } else {
                        if now >= *retry {
                            // Das Bild wird aus dem eigenen gerechneten Frame gelesen (auch hinter anderen
                            // Fenstern); ging die Anforderung mit einem ausgelassenen Frame verloren, neu anfordern.
                            *retry = now + Duration::from_millis(1500);
                            let tx2 = tx.clone();
                            ctx.request_screenshot(move |img| {
                                let _ = tx2.send(img);
                            });
                            r.log("  Bildschirmfoto erneut angefordert");
                        }
                        ctx.request_repaint();
                        false
                    }
                }
            },
            Wait::Inject { deadline } => {
                if self.injector.is_empty() {
                    true
                } else if now > *deadline {
                    r.fail("Künstliche Eingaben wurden nicht verarbeitet");
                    true
                } else {
                    false
                }
            }
            Wait::Video { deadline } => {
                let d = *deadline;
                self.script_video_wait(&mut r, d)
            }
            Wait::Gallery { deadline } => {
                let d = *deadline;
                if !self.discover.gallery.is_running() {
                    let msg = self.discover_status_text();
                    r.log(&msg);
                    true
                } else if now > d {
                    r.fail("Zeitüberschreitung beim Warten auf die Vielfalt-Galerie");
                    self.stop_gallery();
                    true
                } else {
                    false
                }
            }
            Wait::Autopilot { stations, deadline } => {
                let (want, d) = (*stations, *deadline);
                let n = self.discover.autopilot.as_ref().map(|a| a.flight.stations.len()).unwrap_or(usize::MAX);
                if n >= want {
                    let msg = self.autopilot_status_text();
                    r.log(&format!("  {msg}"));
                    true
                } else if now > d {
                    r.fail(&format!("Autopilot: nach der Wartezeit erst {n} Stationen"));
                    true
                } else {
                    false
                }
            }
            Wait::Export { deadline } => {
                if !self.export.is_busy() {
                    match &self.export.phase {
                        crate::export::Phase::Done(p, s) => {
                            r.log(&format!("  Export fertig: {} ({s:.1} s)", p.display()))
                        }
                        crate::export::Phase::Failed(e) => r.log(&format!("  Export beendet: {e}")),
                        _ => {}
                    }
                    true
                } else if now > *deadline {
                    r.fail("Zeitüberschreitung beim Export");
                    self.export.cancel();
                    true
                } else {
                    false
                }
            }
        };
        if !ready {
            self.script = Some(r);
            return;
        }
        r.wait = Wait::None;
        let Some(action) = r.take_next() else {
            let msg = format!("Skript beendet, {} Fehler", r.failures);
            r.log(&msg);
            self.quit_requested = true;
            return;
        };
        r.log(&format!("{action:?}").chars().take(200).collect::<String>());
        r.wait = Wait::Frames(2);
        self.run_action(ctx, &mut r, action);
        self.script = Some(r);
    }

    fn run_action(&mut self, ctx: &egui::Context, r: &mut crate::script::ScriptRunner, action: Action) {
        let [w, h] = self.explore_size();
        match action {
            Action::Formula { id } => {
                match serde_json::from_value::<FormulaId>(serde_json::Value::String(id.clone())) {
                    Ok(f) => self.set_formula(f),
                    Err(_) => r.fail(&format!("unbekannte Formel {id}")),
                }
            }
            Action::Location { dto } => match Location::from_dto(&dto) {
                Ok(l) => self.jump_to(l),
                Err(e) => r.fail(&format!("Ort ungültig: {e}")),
            },
            Action::ZoomAt { x, y, factor } => self.zoom_at(x * w as f64, y * h as f64, factor),
            Action::Pan { dx, dy } => self.pan_content(dx, dy),
            Action::DoubleClick { x, y } => self.center_and_zoom(x * w as f64, y * h as f64, 4.0),
            Action::RightClick { x, y } => self.zoom_at_animated(x * w as f64, y * h as f64, 0.25),
            Action::MouseWheel { x, y, lines } => {
                let p = self.image_point(x, y);
                self.injector.wheel(p, lines);
                r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
            }
            Action::MouseDrag { x0, y0, x1, y1, shift } => {
                let (a, b) = (self.image_point(x0, y0), self.image_point(x1, y1));
                let mods = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
                self.injector.drag(a, b, 12, mods);
                r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
            }
            Action::MouseClick { x, y, button, alt } => {
                let p = self.image_point(x, y);
                let b = match button.as_str() {
                    "right" => egui::PointerButton::Secondary,
                    "middle" => egui::PointerButton::Middle,
                    _ => egui::PointerButton::Primary,
                };
                self.injector.click(p, b, if alt { Modifiers::ALT } else { Modifiers::NONE });
                r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
            }
            Action::ScreenClick { x, y } => {
                self.injector.click(egui::pos2(x, y), egui::PointerButton::Primary, Modifiers::NONE);
                r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
            }
            Action::ScreenWheel { x, y, lines } => {
                self.injector.wheel(egui::pos2(x, y), lines);
                r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
            }
            Action::ScreenHover { x, y } => {
                self.injector.hover(egui::pos2(x, y));
                r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
            }
            Action::MouseDoubleClick { x, y } => {
                let p = self.image_point(x, y);
                self.injector.double_click(p);
                r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
            }
            Action::RapidZoom { count } => {
                for i in 0..count {
                    let f = if i % 3 == 2 { 0.8 } else { 1.3 };
                    self.zoom_at(w as f64 * 0.4, h as f64 * 0.45, f);
                    self.last_loc_change = Instant::now() - Duration::from_secs(1);
                    self.pump_engine();
                }
            }
            Action::Tab { name } => match tab_from_name(&name) {
                Some(t) => {
                    self.settings.tab = t;
                    self.settings.side_panel_open = true;
                }
                None => r.fail(&format!("unbekannter Reiter {name}")),
            },
            Action::Panel { open } => self.settings.side_panel_open = open,
            Action::Dialog { name } => {
                match name.as_str() {
                    "export" => self.open_export_dialog(),
                    "video" => self.open_video_dialog(),
                    "settings" => self.dialog = Dialog::Settings,
                    "help" => self.dialog = Dialog::Help,
                    "about" => self.dialog = Dialog::About,
                    "fractal_menu" => self.fractal_menu_open = true,
                    "none" => {
                        self.dialog = Dialog::None;
                        self.fractal_menu_open = false;
                        egui::Popup::close_all(ctx);
                    }
                    other => r.fail(&format!("unbekannter Dialog {other}")),
                }
                r.wait = Wait::Until(Instant::now() + Duration::from_millis(350));
            }
            Action::Preset { name } => match fz_color::presets::by_name(&name) {
                Some(g) => {
                    let mut c = self.coloring.clone();
                    c.gradient = g;
                    self.set_coloring(c);
                }
                None => r.fail(&format!("unbekannte Vorlage {name}")),
            },
            Action::Coloring { value } => {
                let mut c = value;
                crate::settings::sanitize_coloring(&mut c);
                self.set_coloring(c);
            }
            Action::Resolution { value } => match Resolution::from_label(&value) {
                Some(res) => self.set_explore_resolution(res),
                None => r.fail(&format!("unbekannte Auflösung {value}")),
            },
            Action::Theme { value } => {
                self.settings.theme = if value == "light" { ThemeChoice::Light } else { ThemeChoice::Dark }
            }
            Action::WindowSize { w, h } => {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                r.wait = Wait::Until(Instant::now() + Duration::from_millis(400));
            }
            Action::Minimize { value } => {
                // Automatik läuft im Hintergrund: ohne das Fenster zu aktivieren (Wiederherstellen über
                // winit würde es nach vorn holen); ohne Fenstergriff wie bisher.
                if !crate::win::minimize_no_activate(value) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(value));
                }
                r.wait = Wait::Until(Instant::now() + Duration::from_millis(600));
            }
            Action::Julia { re, im } => {
                if self.loc.formula.info().julia_capable {
                    self.enter_julia((re, im));
                } else {
                    r.fail("Formel hat keinen Julia-Modus");
                }
            }
            Action::Landmark { name } => match crate::landmarks::landmarks().iter().find(|l| l.name == name) {
                Some(l) => self.open_landmark(l),
                None => r.fail(&format!("unbekannte Sehenswürdigkeit {name}")),
            },
            Action::Discover => self.open_suggestions(),
            Action::DiscoverCollapse { collapsed } => {
                if let Some(s) = self.suggestions.as_mut() {
                    s.collapsed = collapsed;
                }
            }
            Action::Minibrot { choose } => {
                let c = choose.unwrap_or_else(|| "minibrot".into());
                self.discover.auto_choose = if c == "none" { None } else { crate::discover::target_kind_by_name(&c) };
                self.start_minibrot();
            }
            Action::Hint { show } => self.settings.show_start_hint = show,
            Action::AutoIterations { on } => self.settings.auto_iterations = on,
            Action::BookmarkAdd { name } => self.add_bookmark(Some(name)),
            Action::Back => self.go_back(),
            Action::Forward => self.go_forward(),
            Action::Export { file, resolution, width, height, supersample, sixteen_bit, wait, timeout_ms } => {
                // Größe und Glättung nur aus der Aktion (nicht aus den gespeicherten Dialogwerten, P4-C1:
                // dort standen 4K mit 2× Glättung); der Dialog bleibt zu.
                let size = match (width, height) {
                    (Some(w), Some(h)) => [w, h],
                    _ => Resolution::from_label(&resolution).unwrap_or(Resolution::R720).size(),
                };
                let ss = supersample.clamp(1, 4);
                r.log(&format!("  Export {} × {}, Kantenglättung {ss}×{}", size[0], size[1], if sixteen_bit { ", 16 Bit" } else { "" }));
                let path = r.out_dir.join(file);
                let sub = self.engine().submitter();
                self.export.start_sized(sub, path, self.loc.clone(), self.coloring.clone(), size, ss, sixteen_bit);
                if self.dialog == Dialog::Export {
                    self.dialog = Dialog::None;
                }
                if wait {
                    r.wait = Wait::Export { deadline: Instant::now() + Duration::from_millis(timeout_ms.unwrap_or(110_000)) };
                }
            }
            Action::CancelExport => self.export.cancel(),
            Action::Video {
                file,
                resolution,
                fps,
                duration_s,
                start_zoom_log10,
                format,
                quality,
                colors,
                direction,
                color_animation,
                wait,
            } => {
                let o = &mut self.video.opts;
                o.reverse = matches!(direction.as_str(), "out" | "heraus" | "herauszoomen" | "reverse");
                o.animate_colors = color_animation.is_some();
                if let Some(v) = color_animation {
                    o.anim_speed = v;
                }
                let ok = self.script_video(r, &file, &resolution, fps, duration_s, start_zoom_log10, &format, &quality, &colors);
                if ok && wait {
                    r.wait = Wait::Video { deadline: Instant::now() + Duration::from_secs(300) };
                }
            }
            Action::CancelVideo => self.cancel_video(),
            Action::WaitVideo { timeout_ms } => {
                r.wait = Wait::Video { deadline: Instant::now() + Duration::from_millis(timeout_ms) };
            }
            Action::TaskStatus => {
                let msg = self.task_status_text();
                r.log(&msg);
            }
            Action::TaskDismissAll => self.tasks.finished.clear(),
            Action::CancelMinibrot => self.cancel_minibrot(),
            Action::PlacesAll { on } => self.settings.places_all_formulas = on,
            Action::ShowC => match self.loc.julia {
                Some(c) => {
                    let f = self.loc.formula;
                    self.show_julia_parameter(f, c);
                }
                None => r.fail("kein Julia-Ort"),
            },
            Action::LogLocation => {
                let l = &self.loc;
                let msg = format!(
                    "  Ort: {} · Zoom 2^{:.4} · {} Iterationen{} · Julia {:?} · Drehung {:.1}° · Parameter {:?} · Verlauf „{}“ · Phase {:.3}",
                    l.formula.info().name,
                    l.zoom_log2,
                    l.max_iter,
                    if self.autoiter.is_pinned_at(l.zoom_log10()) { " (wie gespeichert)" } else { "" },
                    l.julia,
                    l.rotation_deg,
                    l.params,
                    self.coloring.gradient.name,
                    self.coloring.offset
                );
                r.log(&msg);
                // Tiefzoom (P4): c hochgenau? Rechenweg, Zahlentyp, Genauigkeitsgrenze
                let st = self.engine().status();
                let t = self.engine().last_view_timings();
                r.log(&format!(
                    "  Tiefzoom: c hochgenau {} · {} · {} · Genauigkeitsgrenze {} · {}",
                    l.julia_hp_valid().map_or("nein".to_string(), |j| format!("{} Bit", j.frac_bits)),
                    st.backend,
                    st.number_type,
                    st.precision_limit,
                    t.map_or(String::new(), |t| format!("{:.0} ms (Referenz {:.0} ms, Pixel {:.0} ms) · {}", t.total_ms, t.reference_ms, t.pixels_ms, t.reference))
                ));
            }
            Action::Menu { name } => match crate::ui_menu::action_by_name(&name) {
                Some(a) => self.run_menu_action(ctx, a),
                None => r.fail(&format!("unbekannte Menü-Aktion {name}")),
            },
            Action::WaitDone { timeout_ms } => {
                // Erst die gedrosselte Übergabe abwarten
                self.last_loc_change = Instant::now() - Duration::from_secs(1);
                r.wait_done(timeout_ms);
            }
            Action::WaitMs { ms } => r.wait = Wait::Until(Instant::now() + Duration::from_millis(ms)),
            Action::Screenshot { file } => {
                let (tx, rx) = crossbeam_channel::bounded(4);
                let tx2 = tx.clone();
                ctx.request_screenshot(move |img| {
                    let _ = tx2.send(img);
                });
                r.wait = Wait::Screenshot {
                    rx,
                    tx,
                    file: r.out_dir.join(file),
                    deadline: Instant::now() + Duration::from_secs(15),
                    retry: Instant::now() + Duration::from_millis(1500),
                };
            }
            Action::Key { name, ctrl, shift, alt } => match egui::Key::from_name(&name) {
                Some(key) => {
                    let mut m = Modifiers::NONE;
                    if ctrl {
                        m |= Modifiers::COMMAND;
                    }
                    if shift {
                        m |= Modifiers::SHIFT;
                    }
                    if alt {
                        m |= Modifiers::ALT;
                    }
                    self.injector.key(key, m);
                    r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
                }
                None => r.fail(&format!("unbekannte Taste {name}")),
            },
            Action::OpenFile { path } => {
                let p = std::path::PathBuf::from(&path);
                let p = if p.is_absolute() { p } else { r.out_dir.join(p) };
                self.open_location_file(&p);
            }
            Action::SaveLocation { file } => {
                let p = r.out_dir.join(file);
                if let Err(e) = crate::locfile::save(&p, &self.loc, &self.coloring) {
                    r.fail(&e);
                }
            }
            Action::CopyPasteLocation => {
                let text = crate::locfile::to_text(&self.loc, Some(&self.coloring));
                self.apply_location_text(&text);
            }
            Action::BookmarkOpen { index } => match self.bookmarks.get(index).map(|b| b.id) {
                Some(id) => self.open_bookmark(id),
                None => r.fail(&format!("kein Lesezeichen {index}")),
            },
            Action::BookmarkRename { index, name } => match self.bookmarks.get_mut(index) {
                Some(b) => {
                    b.name = name;
                    self.save_bookmarks();
                }
                None => r.fail(&format!("kein Lesezeichen {index}")),
            },
            Action::BookmarkDelete { index } => match self.bookmarks.get(index).map(|b| b.id) {
                Some(id) => self.delete_bookmark(id),
                None => r.fail(&format!("kein Lesezeichen {index}")),
            },
            Action::Settings { ui_scale, compute, cpu_threads, submit_ms, fast_deep_zoom, language } => {
                if let Some(l) = language {
                    match crate::settings::LanguageChoice::from_code(&l) {
                        Some(c) => self.settings.language = c,
                        None => r.fail(&format!("unbekannte Sprache {l}")),
                    }
                }
                if let Some(f) = fast_deep_zoom {
                    self.settings.fast_deep_zoom = f;
                }
                if let Some(s) = ui_scale {
                    self.settings.ui_scale = s.clamp(0.75, 2.0);
                }
                if let Some(c) = compute {
                    self.settings.compute = if c.eq_ignore_ascii_case("cpu") {
                        crate::settings::ComputeChoice::Cpu
                    } else {
                        crate::settings::ComputeChoice::Auto
                    };
                }
                if let Some(t) = cpu_threads {
                    self.settings.cpu_threads = t;
                }
                if let Some(ms) = submit_ms {
                    self.settings.interactive_submit_ms = ms;
                }
                self.apply_engine_settings();
            }
            Action::ColorCycle { on } => self.color_cycle = on,
            Action::ColorGroups { open } => self.color_groups_force = Some(open),
            Action::FrameStats => {
                let msg = self.frame_stats.report_and_reset();
                r.log(&msg);
            }
            Action::Log { text } => r.log(&text),
            Action::WhatIsHere => self.start_structures(),
            Action::ChooseTarget { kind } => {
                let k = crate::discover::target_kind_by_name(&kind);
                match (k, self.discover.chooser.is_some()) {
                    (Some(k), true) => self.choose_target(k),
                    (None, _) => r.fail(&format!("unbekanntes Ziel {kind}")),
                    (_, false) => r.fail("keine Zielwahl offen"),
                }
            }
            Action::OpenFeature { index, kind } => {
                let want = if kind == "spiral" {
                    fz_core::structure::FeatureKind::Spiral
                } else {
                    fz_core::structure::FeatureKind::Minibrot
                };
                let f = self
                    .discover
                    .structures
                    .as_ref()
                    .and_then(|s| s.features.iter().filter(|f| f.kind == want).nth(index).cloned());
                match f {
                    Some(f) => self.open_feature(&f),
                    None => r.fail(&format!("keine Markierung {kind} Nr. {index}")),
                }
            }
            Action::HoverFeature { index, kind } => {
                let want = if kind == "spiral" {
                    fz_core::structure::FeatureKind::Spiral
                } else {
                    fz_core::structure::FeatureKind::Minibrot
                };
                let f = self
                    .discover
                    .structures
                    .as_ref()
                    .and_then(|s| s.features.iter().filter(|f| f.kind == want).nth(index).cloned());
                match f {
                    Some(f) => {
                        let (px, py) = fz_core::structure::navigate_pixel(&self.loc, w, h, &f.point);
                        let p = self.image_point(((px + 0.5) / w as f64) as f32, ((py + 0.5) / h as f64) as f32);
                        self.injector.hover(p);
                        r.wait = Wait::Inject { deadline: Instant::now() + Duration::from_secs(5) };
                    }
                    None => r.fail(&format!("keine Markierung {kind} Nr. {index}")),
                }
            }
            Action::DoubleAt { x, y } => self.double_at(x * w as f64, y * h as f64),
            Action::DoubleStage { k } => self.set_double_stage(k),
            Action::DoubleGo => self.double_go(),
            Action::Spiral => self.start_spiral(),
            Action::SpiralFlight { on } => {
                if on != self.discover.flight.is_some() {
                    self.toggle_spiral_flight();
                }
            }
            Action::InterestMap { on } => self.settings.interest_map = on,
            Action::Expert { on } => self.settings.expert_mode = on,
            Action::HintFollow => {
                if self.discover.hint.is_some() {
                    self.follow_hint();
                } else {
                    r.fail("kein Live-Hinweis");
                }
            }
            Action::DiscoverStatus => {
                let msg = self.discover_status_text();
                r.log(&msg);
            }
            Action::PasteText { text } => self.apply_location_text(&text),
            // Entdecken Welle 2
            Action::Vielfalt { seconds, evaluations, wait } => {
                if let Some(s) = seconds {
                    self.discover.gallery.budget.seconds = s.clamp(5.0, 3600.0);
                }
                if let Some(n) = evaluations {
                    self.discover.gallery.budget.evaluations = n.clamp(4, 10_000);
                }
                self.start_gallery(false);
                if wait {
                    r.wait = Wait::Gallery { deadline: Instant::now() + Duration::from_secs_f64(self.discover.gallery.budget.seconds + 60.0) };
                }
            }
            Action::VielfaltResume { wait } => {
                self.start_gallery(true);
                if wait {
                    r.wait = Wait::Gallery { deadline: Instant::now() + Duration::from_secs_f64(self.discover.gallery.budget.seconds + 60.0) };
                }
            }
            Action::VielfaltOpen { open } => {
                if open != self.discover.gallery.open {
                    if open && self.discover.gallery.run.is_some() {
                        self.discover.gallery.open = true;
                    } else {
                        self.toggle_gallery();
                    }
                }
            }
            Action::VielfaltFilter { symmetry, dimension } => {
                self.discover.gallery.sym_filter =
                    symmetry.and_then(|s| crate::discover::vielfalt::SYMMETRIES.iter().position(|x| *x == s).map(|i| i as u8));
                self.discover.gallery.dim_filter = dimension.map(|d| d.min(3));
            }
            Action::VielfaltFly { row, col } => self.script_gallery_cell(r, row, col, 0),
            Action::VielfaltSave { row, col } => self.script_gallery_cell(r, row, col, 1),
            Action::VielfaltVariants { row, col } => self.script_gallery_cell(r, row, col, 2),
            Action::VielfaltExport { dir } => {
                let out = r.out_dir.join(dir);
                match self.discover.gallery.archive() {
                    Some(a) => {
                        let n = crate::discover::vielfalt::export_archive(&a, &out);
                        r.log(&format!("  Galerie: {n} Stellen nach {}", out.display()));
                    }
                    None => r.fail("Galerie: noch kein Lauf"),
                }
            }
            Action::Autopilot { on } => {
                if on != self.discover.autopilot.is_some() {
                    self.toggle_autopilot();
                }
            }
            Action::AutopilotLike => self.autopilot_like(),
            Action::AutopilotBack => self.autopilot_back(),
            Action::AutopilotPause { on } => self.autopilot_pause(on),
            Action::AutopilotAdventure { value } => {
                if let Some(ap) = self.discover.autopilot.as_mut() {
                    ap.adventure = value.clamp(0.0, 1.0);
                }
            }
            Action::AutopilotVideo => self.flight_to_video(),
            Action::WaitAutopilot { stations, timeout_ms } => {
                r.wait = Wait::Autopilot { stations, deadline: Instant::now() + Duration::from_millis(timeout_ms) };
            }
            Action::Morph { on } => {
                if on != self.discover.morph.is_some() {
                    self.toggle_morph();
                }
            }
            Action::MorphChoose { index } => {
                if self.discover.morph.as_ref().is_some_and(|m| index < m.candidates.len()) {
                    self.morph_choose(index);
                } else {
                    r.fail(&format!("Symmetrie aufbauen: kein Vorschlag {index}"));
                }
            }
            Action::MorphAuto { n } => self.morph_auto(n),
            Action::WaitVielfalt { timeout_ms } => {
                r.wait = Wait::Gallery { deadline: Instant::now() + Duration::from_millis(timeout_ms) };
            }
            Action::Quit => {
                let msg = format!("Beenden, {} Fehler", r.failures);
                r.log(&msg);
                self.quit_requested = true;
            }
        }
    }

    /// Automatik: Galerie-Feld (Zeile, Spalte) anfliegen (0), speichern (1) oder Varianten zeigen (2).
    fn script_gallery_cell(&mut self, r: &mut crate::script::ScriptRunner, row: usize, col: usize, what: u8) {
        let (sf, df) = (self.discover.gallery.sym_filter, self.discover.gallery.dim_filter);
        let e = self
            .discover
            .gallery
            .archive()
            .and_then(|a| a.projection(sf, df).get(row).and_then(|line| line.get(col).copied().flatten()).cloned());
        match (e, what) {
            (Some(e), 0) => {
                self.discover.gallery.open = false;
                self.fly_to(e.loc.clone(), &trf!("Vielfalt: {}", tr(e.cell.structure.name_de())));
            }
            (Some(e), 1) => self.save_found_place(&e.loc, e.cell.structure.name_de()),
            (Some(e), _) => self.discover.gallery.variants = Some((e.cell.structure, e.cell.depth)),
            (None, _) => r.fail(&format!("Galerie: Feld ({row}, {col}) ist leer")),
        }
    }

    pub fn set_explore_resolution(&mut self, res: Resolution) {
        if self.settings.explore_resolution != res {
            self.settings.explore_resolution = res;
            self.last_loc_change = Instant::now();
            self.view_dirty = true;
        }
    }
}

impl App {
    /// Bildschirmpunkt zu einer Bildstelle (`x`, `y` als Bruchteil des 16:9-Bildes).
    fn image_point(&self, x: f32, y: f32) -> egui::Pos2 {
        let r =
            self.canvas.image_rect.unwrap_or(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0)));
        egui::pos2(r.left() + x * r.width(), r.top() + y * r.height())
    }
}
