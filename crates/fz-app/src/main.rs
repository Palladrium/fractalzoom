//! Fractalzoom – Oberfläche (egui/eframe mit wgpu).
//!
//! Aufruf:
//! - `fractalzoom` – normaler Start.
//! - `fractalzoom --script <datei.json> --out <ordner> [--data-dir <ordner>]` – Automatik für UI-Tests
//!   (siehe [`script`]). Ohne `--data-dir` nutzt die Automatik einen frischen Datenordner `<out>/appdata`,
//!   damit Einstellungen und Lesezeichen des Nutzers unberührt bleiben.
//! - `fractalzoom <datei.fzl|bild.png>` – öffnet einen gespeicherten Ort.
//! - `fractalzoom --bench [--out <datei.md>]` – Leistungstest ohne Fenster (Markdown nach stdout und
//!   `docs/messungen/v1-bench.md`). GPU-Wahl für Tests: `FZ_ADAPTER=nvidia|amd|<Name>`,
//!   `FZ_BACKEND=vulkan|dx12` (siehe [`gpu_select`]).
//! - `fractalzoom --vielfalt <formel | ort | liste.json#n> --out <ordner> [--sekunden N] [--bewertungen N]
//!   [--samen N] [--tief]` – Vielfalt-Galerie ohne Fenster (Ortssuche, `discover::vielfalt::run_cli`).
//! - `fractalzoom --bilder <liste.json> --out <ordner>` – Orte (Schema `orte.json`) als PNG prüfen.

#![windows_subsystem = "windows"]

mod anim;
mod appicon;
mod app;
mod autoiter;
mod bookmarks;
mod discover;
mod export;
mod gpu_life;
mod gpu_select;
mod gradient_edit;
mod history;
mod inject;
mod landmarks;
mod locfile;
mod logging;
mod paths;
mod pngio;
mod script;
mod settings;
mod tasks;
mod theme;
mod thumbs;
mod toast;
mod ui_canvas;
mod ui_colors;
mod ui_dialogs;
mod ui_main;
mod ui_menu;
mod ui_side;
mod ui_toolbar;
mod video;
mod view;
mod win;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

struct Cli {
    script: Option<PathBuf>,
    out: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    open: Option<PathBuf>,
    bench: bool,
    /// Entdecken Welle 2: Vielfalt-Galerie ohne Fenster (Ortssuche), Startort bzw. Formel.
    vielfalt: Option<String>,
    seconds: Option<f64>,
    evaluations: Option<u32>,
    seed: Option<u64>,
    /// Galerie ohne Fenster: tiefe Stellen bevorzugen.
    deep: bool,
    /// Orte (Schema wie `orte.json`) ohne Fenster als PNG rendern.
    bilder: Option<PathBuf>,
}

fn parse_cli() -> Result<Cli, String> {
    let mut cli = Cli {
        script: None,
        out: None,
        data_dir: None,
        open: None,
        bench: false,
        vielfalt: None,
        seconds: None,
        evaluations: None,
        seed: None,
        deep: false,
        bilder: None,
    };
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        let s = a.to_string_lossy().to_string();
        let mut val = |name: &str| args.next().map(PathBuf::from).ok_or_else(|| format!("{name} braucht einen Wert"));
        match s.as_str() {
            "--script" => cli.script = Some(val("--script")?),
            "--out" => cli.out = Some(val("--out")?),
            "--data-dir" => cli.data_dir = Some(val("--data-dir")?),
            "--bench" => cli.bench = true,
            "--vielfalt" => cli.vielfalt = Some(val("--vielfalt")?.to_string_lossy().to_string()),
            "--sekunden" => cli.seconds = val("--sekunden")?.to_string_lossy().parse().ok(),
            "--bewertungen" => cli.evaluations = val("--bewertungen")?.to_string_lossy().parse().ok(),
            "--samen" => cli.seed = val("--samen")?.to_string_lossy().parse().ok(),
            "--tief" => cli.deep = true,
            "--bilder" => cli.bilder = Some(val("--bilder")?),
            _ if !s.starts_with("--") => cli.open = Some(PathBuf::from(a)),
            other => return Err(format!("Unbekannte Option {other}")),
        }
    }
    Ok(cli)
}

fn main() -> eframe::Result<()> {
    // Sprache vorläufig (FZ_LANG bzw. Windows); App::new übernimmt danach die Einstellung
    fz_i18n::set_lang(fz_i18n::auto_lang());
    let cli = match parse_cli() {
        Ok(c) => c,
        Err(e) => {
            eprintln!(
                "{e}\nAufruf: fractalzoom [--script <datei.json> --out <ordner> [--data-dir <ordner>]] [ort.fzl]"
            );
            std::process::exit(2);
        }
    };
    if cli.bench {
        std::process::exit(gpu_select::run_bench(cli.out.clone()));
    }
    // Entdecken Welle 2: Werkzeuge ohne Fenster (Ortssuche, Prüfbilder)
    if cli.vielfalt.is_some() || cli.bilder.is_some() {
        let out = cli.out.clone().unwrap_or_else(|| PathBuf::from("vielfalt-ausgabe"));
        let _ = std::fs::create_dir_all(&out);
        logging::init(&out, false);
        let code = match (&cli.vielfalt, &cli.bilder) {
            (Some(start), _) => discover::vielfalt::run_cli(&discover::vielfalt::CliOptions {
                start: start.clone(),
                out: out.clone(),
                budget: discover::vielfalt::Budget {
                    seconds: cli.seconds.unwrap_or(60.0),
                    evaluations: cli.evaluations.unwrap_or(150),
                },
                seed: cli.seed.unwrap_or(1),
                prefer_deep: cli.deep,
            }),
            (None, Some(list)) => discover::vielfalt::render_places_cli(list, &out),
            _ => 2,
        };
        log::logger().flush();
        std::process::exit(code);
    }
    let mut window = [1440.0f32, 900.0];
    let mut script_runner = None;
    let mut paths = paths::Paths::from_env();
    if let Some(sp) = &cli.script {
        let out = cli.out.clone().unwrap_or_else(|| PathBuf::from("ui-test-ausgabe"));
        match script::Script::load(sp) {
            Ok(s) => {
                if let Some(w) = s.window {
                    window = w;
                }
                paths = paths::Paths::with_root(cli.data_dir.clone().unwrap_or_else(|| out.join("appdata")));
                script_runner = Some(script::ScriptRunner::new(s, out));
            }
            Err(e) => {
                eprintln!("{e}");
                let _ = std::fs::create_dir_all(&out);
                let _ = std::fs::write(out.join("script-log.txt"), format!("FEHLER: {e}\n"));
                std::process::exit(2);
            }
        }
    } else if let Some(d) = &cli.data_dir {
        paths = paths::Paths::with_root(d.clone());
    }

    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = gpu_select::backends_from_env();
    setup.native_adapter_selector = gpu_select::native_selector();
    setup.power_preference = wgpu::PowerPreference::HighPerformance;
    setup.device_descriptor = Arc::new(|adapter: &wgpu::Adapter| {
        let wanted = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::SHADER_F64;
        let mut limits = wgpu::Limits::default();
        let al = adapter.limits();
        limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
        limits.max_buffer_size = al.max_buffer_size;
        limits.max_texture_dimension_2d = al.max_texture_dimension_2d.max(limits.max_texture_dimension_2d);
        wgpu::DeviceDescriptor {
            label: Some("fractalzoom"),
            required_features: adapter.features() & wanted,
            required_limits: limits,
            ..Default::default()
        }
    });
    let wgpu_setup = egui_wgpu::WgpuSetup::CreateNew(setup);
    // Automatik (`--script`) läuft im Hintergrund: Fenster ohne Aktivierung, hinter den anderen
    // Fenstern (siehe `win::send_script_window_to_back`); der normale Start bleibt im Vordergrund.
    let background = script_runner.is_some();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("Fractalzoom {}", env!("CARGO_PKG_VERSION")))
            .with_icon(Arc::new(appicon::icon_data()))
            .with_inner_size(window)
            .with_min_inner_size([760.0, 480.0])
            .with_active(!background)
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup,
            on_surface_status: gpu_select::surface_status_handler(),
            ..Default::default()
        },
        ..Default::default()
    };
    logging::init(&paths.root, script_runner.is_none());
    let open = cli.open.clone();
    let res = eframe::run_native(
        "Fractalzoom",
        options,
        Box::new(move |cc| {
            let mut a = app::App::new(cc, app::StartOptions { paths, script: script_runner });
            if let Some(p) = open {
                a.open_location_file(&p);
            }
            Ok(Box::new(a))
        }),
    );
    log::info!("Fenster geschlossen ({})", if res.is_ok() { "ok" } else { "Fehler" });
    log::logger().flush();
    gpu_life::release();
    res
}
