//! Die Anwendung: Zustand, Navigation, Verbindung zur Engine. Die Oberflächenteile liegen in `ui_*.rs`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use fz_color::Coloring;
use fz_core::{FormulaId, Location};
use fz_engine::{ComputePreference, Engine, EngineSettings, EngineStatus, GpuContext, Phase, ViewRequest};
use fz_i18n::{tr, trf};

use crate::autoiter::{AutoIter, Feedback, ViewIterStats};
use crate::bookmarks::Bookmark;
use crate::export::ExportState;
use crate::gradient_edit::GradientEditState;
use crate::history::History;
use crate::paths::Paths;
use crate::script::ScriptRunner;
use crate::settings::{ComputeChoice, Settings, Tab};
use crate::thumbs::ThumbService;
use crate::toast::Toasts;
use crate::view::{DisplayManager, Shown};

/// Welcher Dialog offen ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    None,
    Export,
    Settings,
    Help,
    /// „Zoomvideo erstellen“ (`video.rs`)
    Video,
    /// „Über Fractalzoom“
    About,
}

/// Entdecken-Vorschläge (Leiste über dem Bild).
pub struct Suggestions {
    pub items: Vec<(Location, String)>,
    pub seed: u64,
    /// Leiste eingeklappt (nur Kopfzeile): Die Rahmen im unteren Bilddrittel bleiben sichtbar.
    pub collapsed: bool,
}

/// Kennung der Meldung „Der Ring markiert c …“ ([`crate::toast::Toasts::push_tagged`]).
const TOAST_RING: &str = "ring-c";

/// Markierung eines Punkts `c` in der Parameterebene („c im Mandelbrot zeigen“).
#[derive(Clone, Copy, Debug)]
pub struct Marker {
    pub formula: FormulaId,
    pub c: (f64, f64),
    pub until: Instant,
}

/// Sondermodus der Bildfläche, eingeschaltet über das Menü (Mausgesten ohne Tasten).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasMode {
    #[default]
    Normal,
    /// Der nächste Zug mit der linken Maustaste zieht einen Rahmen auf (wie Umschalt + Ziehen).
    BoxZoom,
    /// Der nächste Klick wählt den Punkt für die Julia-Menge (wie Alt + Klick).
    PickJulia,
    /// Der nächste Klick übernimmt die glatte Iterationszahl des Pixels in ein Feld der Färbung.
    PickIteration(IterTarget),
    /// „Form verdoppeln“: Der nächste Klick wählt die Form (Entdecken V2).
    PickDouble,
}

/// Ziel von [`CanvasMode::PickIteration`] (Reiter „Farben“).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IterTarget {
    /// Start-Iteration des exakten Iterationsmodus.
    CycleStart,
    /// „von“ der Regel mit diesem Index.
    RuleFrom(usize),
    /// „bis“ der Regel mit diesem Index.
    RuleTo(usize),
}

/// Zustand der Bildfläche zwischen Frames.
#[derive(Default)]
pub struct CanvasState {
    /// Sondermodus aus dem Menü (Rahmen-Zoom, Julia-Punkt wählen).
    pub mode: CanvasMode,
    /// Bildfläche (16:9) im letzten Frame.
    pub image_rect: Option<egui::Rect>,
    /// Startpunkt eines Rahmen-Zooms (Umschalt + Ziehen).
    pub box_start: Option<egui::Pos2>,
    pub dragging: bool,
    /// Text unter dem Mauszeiger (Statuszeile).
    pub hover_info: Option<String>,
}

pub struct App {
    pub engine: Option<Engine>,
    pub paths: Paths,
    pub settings: Settings,
    pub settings_saved: Settings,
    pub settings_check: Instant,

    // --- Ort, Farben, Ansicht ---
    pub loc: Location,
    pub coloring: Coloring,
    pub coloring_version: u64,
    pub coloring_sent_version: u64,
    pub last_coloring_change: Instant,
    pub view_dirty: bool,
    pub last_loc_change: Instant,
    pub last_submit: Instant,
    /// Zuletzt beauftragte Ansichten: (view_generation, Ort).
    pub submitted: VecDeque<(u64, Location)>,
    pub current_gen: u64,
    pub last_done_gen: u64,
    pub status: EngineStatus,
    pub display: DisplayManager,
    /// Engine-Bild dieses Frames (registriert bei egui).
    pub shown: Option<Shown>,
    pub backdrop_coloring_version: u64,
    pub autoiter: AutoIter,
    pub history: History<Location>,

    // --- Oberfläche ---
    pub toasts: Toasts,
    pub dialog: Dialog,
    pub export: ExportState,
    /// Zoomvideo: Dialog-Optionen und laufender Auftrag (`video.rs`).
    pub video: crate::video::VideoUi,
    pub grad_edit: GradientEditState,
    pub color_cycle: bool,
    pub canvas: CanvasState,
    pub thumbs: ThumbService,
    pub gallery_coloring: Coloring,
    pub bookmarks: Vec<Bookmark>,
    pub bookmark_rename: Option<(u64, String)>,
    pub suggestions: Option<Suggestions>,
    /// Laufende Suche „Zum nächsten Minibrot“ (`discover.rs`).
    pub minibrot: Option<crate::discover::MinibrotSearch>,
    /// Entdecken-Werkzeuge V2 (Zielwahl, Was ist hier?, Form verdoppeln, Spirale, Hinweise; `discover/`).
    pub discover: crate::discover::DiscoverState,
    /// Fertige Hintergrundaufträge für den Aufgaben-Kasten (`tasks.rs`).
    pub tasks: crate::tasks::TaskBoard,
    /// Markierter Punkt c (Julia-Orte, „c im Mandelbrot zeigen“).
    pub marker: Option<Marker>,
    pub paste_pending: bool,
    pub fractal_menu_open: bool,
    pub script: Option<ScriptRunner>,
    pub quit_requested: bool,
    pub frame_no: u64,
    pub started: Instant,
    pub style_applied: Option<(crate::settings::ThemeChoice, f32)>,
    /// Zuletzt angewandte Sprachwahl (Umschalten in den Einstellungen wirkt sofort).
    pub language_applied: crate::settings::LanguageChoice,
    pub grad_tex_cache: std::collections::HashMap<String, (fz_color::Gradient, egui::TextureHandle)>,
    /// Vorschau der Farbtabelle mit Bändern (Reiter „Farben“): Verlauf, Bänder, Textur.
    pub bands_preview: Option<(fz_color::Gradient, fz_color::Bands, egui::TextureHandle)>,
    /// Reiter „Farben“: alle Gruppen einmalig öffnen (`Some(true)`) oder schließen.
    pub color_groups_force: Option<bool>,
    /// Programmsymbol für „Über Fractalzoom“ (bei Bedarf erzeugt).
    pub about_icon: Option<egui::TextureHandle>,
    /// Laufende Zoom-Animation der Anzeige (Ziel = `loc`).
    pub anim: Option<crate::anim::ZoomAnim>,
    /// Künstliche Mausereignisse der Automatik.
    pub injector: crate::inject::Injector,
    /// Bildzeiten (für die Automatik-Aktion `frame_stats` und das Protokoll langsamer Frames).
    pub frame_stats: FrameStats,
}

/// Bildzeiten des UI-Threads: Abstand zwischen zwei Frames und eigene Rechenzeit je Frame.
#[derive(Default)]
pub struct FrameStats {
    last: Option<Instant>,
    start: Option<Instant>,
    frames: u32,
    gap_max_ms: f64,
    gaps_over_50: u32,
    work_sum_ms: f64,
    work_max_ms: f64,
}

impl FrameStats {
    pub fn begin_frame(&mut self) {
        let now = Instant::now();
        if let Some(l) = self.last {
            let gap = now.duration_since(l).as_secs_f64() * 1000.0;
            self.gap_max_ms = self.gap_max_ms.max(gap);
            if gap > 50.0 {
                self.gaps_over_50 += 1;
            }
        }
        self.last = Some(now);
        self.start = Some(now);
    }

    pub fn end_frame(&mut self) {
        if let Some(s) = self.start.take() {
            let w = s.elapsed().as_secs_f64() * 1000.0;
            if w > 100.0 {
                log::warn!("Langsamer Frame: {w:.0} ms im UI-Thread");
            }
            self.frames += 1;
            self.work_sum_ms += w;
            self.work_max_ms = self.work_max_ms.max(w);
        }
    }

    pub fn report_and_reset(&mut self) -> String {
        let n = self.frames.max(1) as f64;
        let s = format!(
            "  Frames: {}, UI-Thread je Frame: Mittel {:.1} ms, max {:.1} ms; Abstand max {:.0} ms, {} Abstände > 50 ms",
            self.frames,
            self.work_sum_ms / n,
            self.work_max_ms,
            self.gap_max_ms,
            self.gaps_over_50
        );
        *self = FrameStats { last: self.last, ..Default::default() };
        s
    }
}

pub struct StartOptions {
    pub paths: Paths,
    pub script: Option<ScriptRunner>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: StartOptions) -> App {
        if opts.script.is_some() {
            crate::win::remember_script_window(cc);
            crate::win::send_script_window_to_back();
        }
        let rs = cc.wgpu_render_state.as_ref().expect("wgpu-Renderer");
        crate::gpu_select::install_error_handler(&rs.device);
        crate::gpu_life::keep_until_window_closed(rs);
        let gpu = GpuContext {
            device: rs.device.clone(),
            queue: rs.queue.clone(),
            adapter_info: rs.adapter.get_info(),
            features: rs.device.features(),
            limits: rs.device.limits(),
        };
        crate::theme::install_fonts(&cc.egui_ctx);
        let paths = opts.paths;
        paths.ensure();
        let mut toasts = Toasts::default();
        let (settings, warn) = Settings::load(&paths.settings_file());
        // Sprache: FZ_LANG (Tests) vor der Einstellung vor der Windows-Anzeigesprache
        fz_i18n::set_lang(fz_i18n::env_lang().unwrap_or_else(|| settings.language.resolve()));
        if let Some(w) = warn {
            toasts.warn(w);
        }
        let (bookmarks, warn) = crate::bookmarks::load(&paths.bookmarks_file());
        if let Some(w) = warn {
            toasts.warn(w);
        }
        let engine = Engine::new(gpu, engine_settings(&settings));
        let loc = settings
            .last_location
            .as_ref()
            .and_then(|d| Location::from_dto(d).ok())
            .unwrap_or_else(|| Location::default_for(FormulaId::Mandelbrot));
        let coloring = settings.last_coloring.clone().unwrap_or_else(app_default_coloring);
        let now = Instant::now();
        let settings_language = settings.language;
        let mut app = App {
            engine: Some(engine),
            paths: paths.clone(),
            settings_saved: settings.clone(),
            settings,
            settings_check: now,
            loc,
            coloring,
            coloring_version: 1,
            coloring_sent_version: 0,
            last_coloring_change: now,
            view_dirty: true,
            last_loc_change: now,
            last_submit: now - Duration::from_secs(1),
            submitted: VecDeque::new(),
            current_gen: 0,
            last_done_gen: 0,
            status: EngineStatus::default(),
            display: DisplayManager::default(),
            shown: None,
            backdrop_coloring_version: 0,
            autoiter: AutoIter::default(),
            history: History::new(200),
            toasts,
            dialog: Dialog::None,
            export: ExportState::default(),
            video: Default::default(),
            grad_edit: GradientEditState::default(),
            color_cycle: false,
            canvas: CanvasState::default(),
            thumbs: ThumbService::new(paths.cache()),
            gallery_coloring: app_default_coloring(),
            bookmarks,
            bookmark_rename: None,
            suggestions: None,
            minibrot: None,
            discover: Default::default(),
            tasks: Default::default(),
            marker: None,
            paste_pending: false,
            fractal_menu_open: false,
            script: opts.script,
            quit_requested: false,
            frame_no: 0,
            started: now,
            style_applied: None,
            language_applied: settings_language,
            grad_tex_cache: Default::default(),
            bands_preview: None,
            color_groups_force: None,
            about_icon: None,
            anim: None,
            injector: Default::default(),
            frame_stats: FrameStats::default(),
        };
        app.apply_style_if_needed(&cc.egui_ctx);
        app
    }

    pub fn engine(&self) -> &Engine {
        self.engine.as_ref().expect("Engine läuft")
    }

    pub fn explore_size(&self) -> [u32; 2] {
        self.settings.explore_resolution.size()
    }

    pub fn apply_style_if_needed(&mut self, ctx: &egui::Context) {
        let want = (self.settings.theme, self.settings.ui_scale);
        if self.style_applied != Some(want) {
            crate::theme::apply_style(ctx, self.settings.theme);
            ctx.set_zoom_factor(self.settings.ui_scale);
            self.style_applied = Some(want);
        }
        if self.settings.language != self.language_applied {
            fz_i18n::set_lang(self.settings.language.resolve());
            self.language_applied = self.settings.language;
        }
    }

    // --------------------------------------------------------------------------------------------
    // Navigation

    /// Vor einer schrittweisen Änderung (Zoomen, Verschieben, Drehen).
    pub fn begin_change(&mut self) {
        let now = Instant::now();
        self.history.before_change(&self.loc, now);
        self.anim = None;
        self.discover.flight = None;
        self.autoiter.user_moved();
        self.last_loc_change = now;
        self.view_dirty = true;
        self.suggestions = None;
    }

    /// Sprung an einen anderen Ort (Formelwechsel, Lesezeichen, Datei …).
    pub fn jump_to(&mut self, mut loc: Location) {
        let now = Instant::now();
        self.discover.flight = None;
        // V2-QA: Eine offene Zielwahl gehört zur alten Stelle (Pos1, anderer Ort, andere Formel); das
        // Anfliegen eines Ziels hat die Zielwahl vorher schon geschlossen.
        self.close_chooser();
        // V2-QA Q19: Die Meldung zum Ring um c gilt nur für die Formel, zu der der Ring gehört.
        if loc.formula != self.loc.formula {
            self.toasts.dismiss(TOAST_RING);
        }
        if loc != self.loc {
            self.history.before_jump(&self.loc, now);
        }
        if !crate::view::same_content(&loc, &self.loc) || (loc.zoom_log2 - self.loc.zoom_log2).abs() > 8.0 {
            self.autoiter.reset();
        }
        if self.settings.auto_iterations {
            // Gespeicherte Orte bringen ihre Iterationen mit (sonst wäre z. B. ein tiefes Minibrot schwarz)
            self.autoiter.adopt(loc.formula.info().default_max_iter, loc.zoom_log10(), loc.max_iter);
            loc.max_iter = self.auto_max_iter(&loc);
        }
        self.loc = loc;
        self.anim = None;
        self.last_loc_change = now;
        self.view_dirty = true;
        self.suggestions = None;
    }

    /// Sprung an einen gespeicherten Ort (eigener Fundort, Ort aus der Liste, Datei, Zwischenablage):
    /// wie [`Self::jump_to`], aber die Iterationen bleiben genau wie gespeichert, auch mit
    /// automatischen Iterationen ([`crate::autoiter::AutoIter::pin`]).
    pub fn jump_to_saved(&mut self, loc: Location) {
        let (z, it) = (loc.zoom_log10(), loc.max_iter);
        self.jump_to(loc);
        if self.settings.auto_iterations {
            self.autoiter.pin(z, it);
            self.loc.max_iter = it;
        }
    }

    pub fn auto_max_iter(&self, loc: &Location) -> u64 {
        self.autoiter.value(loc.formula.info().default_max_iter, loc.zoom_log10())
    }

    pub fn set_formula(&mut self, f: FormulaId) {
        let loc = Location::default_for(f);
        self.jump_to(loc);
    }

    /// Standardansicht der aktuellen Formel (Julia-Modus bleibt erhalten).
    pub fn go_home(&mut self) {
        let mut loc = Location::default_for(self.loc.formula);
        if let Some(c) = self.loc.julia
            && self.loc.formula.info().julia_capable
            && !self.loc.formula.info().pixel_is_z0
        {
            loc = julia_view(self.loc.formula, c);
        }
        loc.params = self.loc.params;
        loc.lyapunov_seq = self.loc.lyapunov_seq.clone();
        self.jump_to(loc);
    }

    pub fn go_back(&mut self) {
        if let Some(l) = self.history.back(&self.loc) {
            self.set_loc_from_history(l);
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(l) = self.history.forward(&self.loc) {
            self.set_loc_from_history(l);
        }
    }

    fn set_loc_from_history(&mut self, l: Location) {
        self.loc = l;
        self.anim = None;
        self.discover.flight = None;
        self.last_loc_change = Instant::now();
        self.view_dirty = true;
        self.suggestions = None;
    }

    /// Zoomt um `factor` an Bildpixel (`px`, `py`) der Erkundungsauflösung.
    pub fn zoom_at(&mut self, px: f64, py: f64, factor: f64) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let [w, h] = self.explore_size();
        self.begin_change();
        self.loc.zoom_at(px, py, factor, w, h);
    }

    /// Verschiebt den Bildinhalt um Bildpixel (dx > 0: Inhalt wandert nach rechts).
    pub fn pan_content(&mut self, dx: f64, dy: f64) {
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        let [_, h] = self.explore_size();
        self.begin_change();
        self.loc.pan_pixels(-dx, -dy, h);
    }

    /// Mittelpunkt auf Bildpixel setzen und hineinzoomen.
    pub fn center_and_zoom(&mut self, px: f64, py: f64, factor: f64) {
        let from = self.view_loc().into_owned();
        let [w, h] = self.explore_size();
        self.begin_change();
        self.loc.center_on_pixel(px, py, w, h);
        self.loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, factor, w, h);
        self.anim = Some(crate::anim::ZoomAnim::new(from));
    }

    /// Wie [`Self::zoom_at`], aber mit kurzer Animation der Anzeige (Rechtsklick, Tasten).
    pub fn zoom_at_animated(&mut self, px: f64, py: f64, factor: f64) {
        let from = self.view_loc().into_owned();
        self.zoom_at(px, py, factor);
        self.anim = Some(crate::anim::ZoomAnim::new(from));
    }

    /// Ort, den die Anzeige gerade zeigt (während einer Animation zwischen Start und Ziel).
    pub fn view_loc(&self) -> std::borrow::Cow<'_, Location> {
        if let Some(a) = &self.anim {
            let t = a.progress(Instant::now());
            if t < 1.0 {
                return std::borrow::Cow::Owned(crate::anim::interpolate(&a.from, &self.loc, t));
            }
        }
        std::borrow::Cow::Borrowed(&self.loc)
    }

    /// Parameter für „Julia-Modus einschalten“ (Schalter, Taste J): in der Übersicht die Vorgabe der Formel
    /// (die Bildmitte liegt dort meist im Inneren, das ergäbe einen einfarbigen Klecks), sonst die Bildmitte.
    pub fn julia_param_for_toggle(&self) -> (f64, f64) {
        let info = self.loc.formula.info();
        if self.loc.zoom_log2 < info.default_zoom_log2 + 2.0 { info.default_julia } else { self.loc.center_f64() }
    }

    /// Julia-Modus mit Parameter `c` einschalten (Ansicht: ganze Julia-Menge). Ist `c` die Bildmitte
    /// (Schalter, Taste J an einem tiefen Ort), gilt die Mitte in voller Präzision (ADR 005).
    pub fn enter_julia(&mut self, c: (f64, f64)) {
        if c == self.loc.center_f64() && self.loc.zoom_log2 > 40.0 {
            let (re, im, bits) = (self.loc.center_re.clone(), self.loc.center_im.clone(), self.loc.frac_bits);
            self.enter_julia_hp(re, im, bits);
            return;
        }
        let info = self.loc.formula.info();
        if !info.julia_capable || info.pixel_is_z0 {
            return;
        }
        let mut loc = julia_view(self.loc.formula, c);
        loc.params = self.loc.params;
        self.jump_to(loc);
    }

    /// Julia-Modus mit hochgenauem Parameter `c = (re + i·im)/2^bits` (ADR 005: Alt+Klick an tiefen
    /// Orten nimmt c in voller Präzision).
    pub fn enter_julia_hp(&mut self, re: dashu_int::IBig, im: dashu_int::IBig, bits: u32) {
        let info = self.loc.formula.info();
        if !info.julia_capable || info.pixel_is_z0 {
            return;
        }
        let mut loc = julia_view(self.loc.formula, (0.0, 0.0));
        loc.set_julia_hp(re, im, bits);
        loc.params = self.loc.params;
        self.jump_to(loc);
    }

    /// Julia-Modus zum Punkt unter einem Bildpixel (Alt+Klick), `c` in voller Präzision.
    pub fn enter_julia_at(&mut self, px: f64, py: f64) -> (f64, f64) {
        let [w, h] = self.explore_size();
        let mut l = self.loc.clone();
        l.ensure_precision(h);
        let (re, im) = l.pixel_point(px - 0.5, py - 0.5, w, h);
        let bits = l.frac_bits;
        let c = (fz_core::location::fixed_to_f64(&re, bits), fz_core::location::fixed_to_f64(&im, bits));
        self.enter_julia_hp(re, im, bits);
        c
    }

    /// Julia-Modus verlassen: zurück in die Parameterebene, mit Blick auf den Punkt `c` (in voller
    /// Präzision, falls bekannt).
    ///
    /// V2-QA Q17: Ist schon die Standardansicht der Formel eine Julia-Menge (Phoenix), liegt c
    /// meist im Inneren der Parameterebene – Zoom 8 um c wäre fast schwarz. Dann zeigt Fractalzoom
    /// die Übersicht der Parameterebene und markiert c mit dem Ring (wie „c im Mandelbrot zeigen“).
    pub fn leave_julia(&mut self) {
        let Some(c) = self.loc.julia else { return };
        let f = self.loc.formula;
        if Location::default_for(f).julia.is_some() {
            let info = f.info();
            let mut loc =
                Location::from_decimal(f, info.default_center.0, info.default_center.1, info.default_zoom_log2)
                    .unwrap_or_else(|_| Location::default_for(f));
            loc.julia = None;
            loc.julia_hp = None;
            loc.params = self.loc.params;
            self.jump_to(loc);
            self.marker = Some(Marker { formula: f, c, until: Instant::now() + Duration::from_secs(30) });
            self.toasts.push_tagged(
                crate::toast::Kind::Info,
                TOAST_RING,
                trf!(
                    "Der Ring markiert c = {}. Die Julia-Menge zu diesem Punkt ist ein eigenes Bild, kein Ausschnitt von hier.",
                    crate::theme::complex_text(c)
                ),
            );
            return;
        }
        let mut loc = Location::from_decimal(f, &format!("{}", c.0), &format!("{}", c.1), 3.0)
            .unwrap_or_else(|_| Location::default_for(f));
        if let Some(hp) = self.loc.julia_hp_valid() {
            loc.center_re = hp.re.clone();
            loc.center_im = hp.im.clone();
            loc.frac_bits = hp.frac_bits;
        }
        loc.julia = None;
        loc.julia_hp = None;
        loc.params = self.loc.params;
        self.jump_to(loc);
    }

    /// Weiche Zoomgrenze (ADR 005): Beim Überschreiten von etwa 10⁵⁰⁰⁰ einmal ein Hinweis mit der
    /// geschätzten Rechenzeit der Referenz. Weiterzoomen bleibt möglich (bis 2^20 ≈ 10³¹⁵⁶⁵²).
    fn soft_zoom_hint(&mut self, h: u32) {
        let lim = fz_core::location::SOFT_ZOOM_WARN_LOG2;
        let prev = self.submitted.back().map_or(0.0, |(_, l)| l.zoom_log2);
        if self.loc.zoom_log2 >= lim && prev < lim {
            let s = fz_engine::reference_estimate_seconds(&self.loc, h);
            let t = if s < 120.0 {
                format!("{s:.0} s")
            } else if s < 7200.0 {
                format!("{:.0} min", s / 60.0)
            } else {
                format!("{} h", fz_i18n::dec(s / 3600.0, 1))
            };
            self.toasts.warn(trf!(
                "Sehr tiefer Zoom (über 10^5000): Ein Referenzpunkt kostet hier etwa {} Rechenzeit, jeder weitere Faktor 10^1000 mehr. Weiterzoomen ist möglich.",
                t
            ));
        }
    }

    /// Komplexer Punkt unter einem Bildpixel (für Julia-Parameter, Anzeige).
    pub fn point_at(&self, px: f64, py: f64) -> (f64, f64) {
        let [w, h] = self.explore_size();
        let off = self.loc.pixel_offset(px - 0.5, py - 0.5, w, h);
        let (dx, dy) = off.to_f64();
        let (cx, cy) = self.loc.center_f64();
        (cx + dx, cy + dy)
    }

    pub fn set_coloring(&mut self, c: Coloring) {
        if c != self.coloring {
            self.coloring = c;
            self.coloring_changed();
        }
    }

    pub fn coloring_changed(&mut self) {
        self.coloring_version += 1;
        self.last_coloring_change = Instant::now();
    }

    // --------------------------------------------------------------------------------------------
    // Engine

    /// Status abholen, fertige Ansichten auswerten (Auto-Iterationen, Unterlage), Texturen registrieren.
    pub fn poll_engine(&mut self, frame: &eframe::Frame) {
        let st = self.engine().status();
        if let Some(e) = &st.error
            && self.status.error.as_ref() != Some(e)
        {
            self.toasts.error(e.clone());
        }
        let done_now = st.view_generation == self.current_gen
            && st.phase == Phase::Done
            && self.last_done_gen != st.view_generation;
        self.status = st;
        if done_now {
            self.last_done_gen = self.current_gen;
            if self.settings.auto_iterations
                && !self.view_dirty
                && let Some(raw) = self.engine().last_raw()
            {
                let max_iter = self.loc_of_gen(self.current_gen).map(|l| l.max_iter).unwrap_or(self.loc.max_iter);
                let s = ViewIterStats::from_raw(&raw, max_iter);
                if self.autoiter.observe(self.current_gen, &s, max_iter) == Feedback::Raise {
                    self.loc.max_iter = self.auto_max_iter(&self.loc);
                    if self.loc.max_iter > max_iter {
                        self.view_dirty = true;
                        self.last_loc_change = Instant::now() - Duration::from_secs(1);
                    }
                }
            }
        }
        // Engine-Bild registrieren
        self.shown = None;
        let Some(rs) = frame.wgpu_render_state() else { return };
        if let Some(img) = self.engine().display() {
            let tex = self.display.sync_engine_texture(rs, &img);
            if let Some(loc) = self.loc_of_gen(img.view_generation) {
                let loc = loc.clone();
                // Unterlage: fertiges, aktuelles Bild kopieren (auch nach dem Umfärben)
                let is_done_current = img.view_generation == self.last_done_gen
                    && img.view_generation == self.current_gen
                    && !self.view_dirty;
                let new_image = self.display.backdrop_generation() != Some(img.view_generation);
                let recolored = self.backdrop_coloring_version != self.coloring_version
                    && self.coloring_sent_version == self.coloring_version
                    && self.last_coloring_change.elapsed() > Duration::from_millis(400);
                if is_done_current && (new_image || recolored) {
                    self.display.capture_backdrop(rs, &img, &loc);
                    self.backdrop_coloring_version = self.coloring_version;
                }
                self.shown =
                    Some(Shown { tex, size: [img.width, img.height], loc, view_generation: img.view_generation });
            }
        }
    }

    pub fn loc_of_gen(&self, g: u64) -> Option<&Location> {
        self.submitted.iter().rev().find(|(gg, _)| *gg == g).map(|(_, l)| l)
    }

    /// Ansicht an die Engine geben (gedrosselt: höchstens alle 110 ms während einer Geste, sonst sofort
    /// nach 35 ms Ruhe). Färbung senden, wenn geändert.
    pub fn pump_engine(&mut self) {
        let now = Instant::now();
        if self.view_dirty {
            let quiet = now.duration_since(self.last_loc_change) >= Duration::from_millis(35);
            let overdue = now.duration_since(self.last_submit) >= Duration::from_millis(110);
            if quiet || overdue {
                if self.settings.auto_iterations {
                    self.loc.max_iter = self.auto_max_iter(&self.loc);
                }
                let [w, h] = self.explore_size();
                self.loc.ensure_precision(h);
                self.soft_zoom_hint(h);
                let generation =
                    self.engine().set_view(ViewRequest { location: self.loc.clone(), width: w, height: h });
                self.submitted.push_back((generation, self.loc.clone()));
                while self.submitted.len() > 64 {
                    self.submitted.pop_front();
                }
                self.current_gen = generation;
                self.view_dirty = false;
                self.last_submit = now;
            }
        }
        if self.coloring_sent_version != self.coloring_version {
            self.engine().set_coloring(self.coloring.clone());
            self.coloring_sent_version = self.coloring_version;
        }
    }

    /// Engine-Einstellungen übernehmen (nach dem Einstellungsdialog).
    pub fn apply_engine_settings(&mut self) {
        let s = engine_settings(&self.settings);
        self.engine().set_settings(s);
    }

    /// Rechnet die Ansicht gerade?
    pub fn is_computing(&self) -> bool {
        self.view_dirty
            || (self.status.view_generation == self.current_gen && self.status.phase != Phase::Done)
            || self.status.view_generation < self.current_gen
    }

    // --------------------------------------------------------------------------------------------
    // Speichern

    pub fn persist(&mut self, force: bool) {
        self.settings.last_location = Some(self.loc.to_dto());
        self.settings.last_coloring = Some(self.coloring.clone());
        if !force && self.settings == self.settings_saved {
            return;
        }
        match self.settings.save(&self.paths.settings_file()) {
            Ok(()) => self.settings_saved = self.settings.clone(),
            Err(e) => {
                if force {
                    log::error!("{e}");
                } else {
                    self.toasts.error(e);
                }
            }
        }
    }

    pub fn save_bookmarks(&mut self) {
        if let Err(e) = crate::bookmarks::save(&self.paths.bookmarks_file(), &self.bookmarks) {
            self.toasts.error(e);
        }
    }

    /// Aktuellen Ort als eigenen Fundort speichern („Merken“; Datei `bookmarks.json`, Vorschaubild wird gerendert).
    pub fn add_bookmark(&mut self, name: Option<String>) {
        let id = self.bookmarks.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let name = name.unwrap_or_else(|| crate::bookmarks::suggest_name(&self.loc));
        self.bookmarks.insert(
            0,
            Bookmark {
                id,
                name: name.clone(),
                created: crate::bookmarks::now_unix(),
                location: self.loc.to_dto(),
                coloring: self.coloring.clone(),
            },
        );
        self.save_bookmarks();
        self.toasts.success(trf!("Fundort „{}“ gespeichert (mit Farben und Einstellungen).", name));
    }

    pub fn bookmark_thumb_path(&self, id: u64) -> PathBuf {
        self.paths.bookmark_thumbs().join(format!("{id}.png"))
    }

    /// Eigenen Fundort anwenden (Ort mit Iterationen, Julia, Drehung, Parametern + Farben).
    pub fn open_bookmark(&mut self, id: u64) {
        let Some(b) = self.bookmarks.iter().find(|b| b.id == id).cloned() else { return };
        match Location::from_dto(&b.location) {
            Ok(loc) => {
                self.jump_to_saved(loc);
                let mut c = b.coloring.clone();
                crate::settings::sanitize_coloring(&mut c);
                self.set_coloring(c);
            }
            Err(e) => self.toasts.error(trf!("Fundort defekt: {}", e)),
        }
    }

    /// Ort aus der Liste der Sehenswürdigkeiten öffnen (Iterationen wie gespeichert; eine
    /// mitgelieferte Farbvorlage ersetzt nur den Verlauf).
    pub fn open_landmark(&mut self, l: &crate::landmarks::Landmark) {
        self.jump_to_saved(l.location());
        if let Some(g) = l.gradient.as_deref().and_then(fz_color::presets::by_name) {
            let mut c = self.coloring.clone();
            c.gradient = g;
            self.set_coloring(c);
        }
    }

    /// Julia-Ort: den Punkt `c` in der Parameterebene seiner Formel zeigen (mit Markierung).
    pub fn show_julia_parameter(&mut self, formula: FormulaId, c: (f64, f64)) {
        let mut loc = Location::from_decimal(formula, &format!("{}", c.0), &format!("{}", c.1), 3.0)
            .unwrap_or_else(|_| Location::default_for(formula));
        loc.julia = None;
        self.jump_to(loc);
        self.marker = Some(Marker { formula, c, until: Instant::now() + Duration::from_secs(30) });
        self.toasts.push_tagged(
            crate::toast::Kind::Info,
            TOAST_RING,
            trf!(
                "Der Ring markiert c = {}. Die Julia-Menge zu diesem Punkt ist ein eigenes Bild, kein Ausschnitt von hier.",
                crate::theme::complex_text(c)
            ),
        );
    }

    pub fn delete_bookmark(&mut self, id: u64) {
        self.bookmarks.retain(|b| b.id != id);
        let _ = std::fs::remove_file(self.bookmark_thumb_path(id));
        self.thumbs.forget(&format!("bm:{id}"));
        self.save_bookmarks();
    }

    /// Ort aus Text (Zwischenablage) übernehmen.
    pub fn apply_location_text(&mut self, text: &str) {
        match crate::locfile::parse_with_note(text) {
            Ok((loc, col, note)) => {
                self.jump_to_saved(loc);
                if let Some(c) = col {
                    self.set_coloring(c);
                }
                self.toasts.success(note.unwrap_or_else(|| tr("Ort aus der Zwischenablage übernommen.").into()));
            }
            Err(e) => self.toasts.warn(trf!("Die Zwischenablage enthält keinen Ort. ({})", e)),
        }
    }

    pub fn open_location_file(&mut self, path: &std::path::Path) {
        match crate::locfile::load_with_note(path) {
            Ok((loc, col, note)) => {
                self.jump_to_saved(loc);
                if let Some(c) = col {
                    self.set_coloring(c);
                }
                let name = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                self.toasts.success(match note {
                    Some(n) => format!("{name}: {n}"),
                    None => trf!("Ort geladen: {}", name),
                });
            }
            Err(e) => self.toasts.error(e),
        }
    }

    /// Beenden: Aufträge abbrechen, Export-Schreiben abwarten, Engine stoppen, Zustand speichern.
    pub fn shutdown(&mut self) {
        if self.engine.is_none() {
            return;
        }
        // Zuerst speichern: Selbst wenn die Engine hängt, ist der Zustand gesichert.
        log::info!("Beenden: Zustand speichern, Aufträge abbrechen");
        self.persist(true);
        self.thumbs.cancel_all();
        self.export.shutdown();
        self.video.shutdown();
        if let Some(e) = self.engine.take() {
            e.cancel_all_jobs();
            // Höchstens 3 s auf den Rechenthread warten; sonst endet das Programm trotzdem (main kehrt zurück).
            let (tx, rx) = crossbeam_channel::bounded::<()>(1);
            let spawned = std::thread::Builder::new().name("fz-ende".into()).spawn(move || {
                e.shutdown();
                let _ = tx.send(());
            });
            if spawned.is_ok() && rx.recv_timeout(Duration::from_secs(3)).is_err() {
                log::warn!("Engine hat sich nicht rechtzeitig beendet – Programm endet trotzdem.");
            } else {
                log::info!("Engine beendet");
            }
        }
    }
}

/// Engine-Einstellungen aus den App-Einstellungen.
pub fn engine_settings(s: &Settings) -> EngineSettings {
    let mut es = EngineSettings::default();
    if s.cpu_threads > 0 {
        es.cpu_threads = s.cpu_threads;
    }
    es.compute = match s.compute {
        ComputeChoice::Auto => ComputePreference::Auto,
        ComputeChoice::Cpu => ComputePreference::CpuOnly,
    };
    es.interactive_submit_ms = s.interactive_submit_ms;
    es.fast_deep_zoom = s.fast_deep_zoom;
    es.interior_detection = match s.interior_detection {
        crate::settings::InteriorChoice::Auto => fz_engine::InteriorDetection::Auto,
        crate::settings::InteriorChoice::On => fz_engine::InteriorDetection::On,
        crate::settings::InteriorChoice::Off => fz_engine::InteriorDetection::Off,
    };
    es
}

/// Übersicht einer Julia-Menge mit Parameter `c`.
pub fn julia_view(f: FormulaId, c: (f64, f64)) -> Location {
    let mut loc = Location::default_for(f);
    loc.center_re = Default::default();
    loc.center_im = Default::default();
    // Julia-Mengen von z^d + c & Co. passen in |z| < 2: etwas näher heran; andere (Magnet, Sinus …) sind größer
    loc.zoom_log2 = if f.info().path == fz_core::ComputePath::Deep { 0.2 } else { -0.3 };
    loc.rotation_deg = 0.0;
    loc.julia = Some(c);
    loc
}

/// Reiter-Namen aus Skripten.
pub fn tab_from_name(s: &str) -> Option<Tab> {
    match s.trim().to_lowercase().as_str() {
        "fraktale" | "fractals" => Some(Tab::Fractals),
        "farben" | "colors" => Some(Tab::Colors),
        "orte" | "places" => Some(Tab::Places),
        "ansicht" | "view" => Some(Tab::View),
        _ => None,
    }
}

impl App {
    /// Textur eines Verlaufs (zwischengespeichert, nur bei Änderung neu).
    pub fn gradient_texture_cached(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        g: &fz_color::Gradient,
    ) -> egui::TextureId {
        if let Some((cg, t)) = self.grad_tex_cache.get(key)
            && cg == g
        {
            return t.id();
        }
        let t = crate::gradient_edit::gradient_texture(ctx, key, g);
        let id = t.id();
        self.grad_tex_cache.insert(key.to_string(), (g.clone(), t));
        id
    }
}

/// Färbung beim ersten Start und für Vorschaubilder: logarithmische Verteilung (wirkt in jeder Tiefe
/// ausgewogen: klassisch in der Gesamtansicht, farbig an den Rändern).
pub fn app_default_coloring() -> Coloring {
    Coloring { transfer: fz_color::Transfer::Log, density: 1.0, ..Coloring::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn julia_view_is_centered() {
        let l = julia_view(FormulaId::Mandelbrot, (-0.8, 0.156));
        assert_eq!(l.center_f64(), (0.0, 0.0));
        assert_eq!(l.julia, Some((-0.8, 0.156)));
    }

    #[test]
    fn tab_names() {
        assert_eq!(tab_from_name("Farben"), Some(Tab::Colors));
        assert_eq!(tab_from_name("x"), None);
    }

    #[test]
    fn engine_settings_mapping() {
        let s = Settings { cpu_threads: 3, compute: ComputeChoice::Cpu, ..Default::default() };
        let e = engine_settings(&s);
        assert_eq!(e.cpu_threads, 3);
        assert_eq!(e.compute, ComputePreference::CpuOnly);
        assert!(!e.fast_deep_zoom, "Standard: genau");
        assert!(engine_settings(&Settings { fast_deep_zoom: true, ..Default::default() }).fast_deep_zoom);
    }
}
