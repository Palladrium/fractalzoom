//! GPU-Wahl über Umgebungsvariablen (Tests auf der AMD-iGPU) und der Leistungstest `--bench`.
//!
//! - `FZ_ADAPTER=nvidia|amd|<Teil des Namens>`: nur Adapter, deren Name das enthält
//!   (ohne Groß-/Kleinschreibung). Ohne Variable: wie bisher (leistungsstärkste GPU).
//! - `FZ_BACKEND=vulkan|dx12`: nur dieses Backend (sonst Vulkan und DX12, Vulkan zuerst).

use std::path::PathBuf;
use std::sync::Arc;

/// Backends laut `FZ_BACKEND`.
pub fn backends_from_env() -> wgpu::Backends {
    match std::env::var("FZ_BACKEND").map(|s| s.to_ascii_lowercase()).as_deref() {
        Ok("vulkan") | Ok("vk") => wgpu::Backends::VULKAN,
        Ok("dx12") | Ok("d3d12") => wgpu::Backends::DX12,
        _ => wgpu::Backends::VULKAN | wgpu::Backends::DX12,
    }
}

/// Namensfilter laut `FZ_ADAPTER` (Großbuchstaben), falls gesetzt.
pub fn adapter_filter_from_env() -> Option<String> {
    std::env::var("FZ_ADAPTER").ok().map(|s| s.trim().to_ascii_uppercase()).filter(|s| !s.is_empty())
}

fn rank(a: &wgpu::Adapter) -> (u8, u8) {
    let info = a.get_info();
    let dev = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        _ => 3,
    };
    let be = match info.backend {
        wgpu::Backend::Vulkan => 0,
        wgpu::Backend::Dx12 => 1,
        _ => 2,
    };
    (dev, be)
}

/// Wählt einen Adapter: Namensfilter (falls gesetzt), dann diskrete GPU vor iGPU, Vulkan vor DX12.
pub fn pick<'a>(adapters: &'a [wgpu::Adapter], filter: Option<&str>) -> Option<&'a wgpu::Adapter> {
    adapters
        .iter()
        .filter(|a| filter.is_none_or(|f| a.get_info().name.to_ascii_uppercase().contains(f)))
        .filter(|a| !matches!(a.get_info().device_type, wgpu::DeviceType::Cpu))
        .min_by_key(|a| rank(a))
}

/// Auswahl für eframe (nur wenn `FZ_ADAPTER` gesetzt ist; sonst bleibt die Voreinstellung).
pub fn native_selector() -> Option<egui_wgpu::NativeAdapterSelectorMethod> {
    let filter = adapter_filter_from_env()?;
    Some(Arc::new(move |adapters: &[wgpu::Adapter], _surface: Option<&wgpu::Surface<'_>>| {
        pick(adapters, Some(&filter)).cloned().ok_or_else(|| {
            let names: Vec<String> = adapters.iter().map(|a| a.get_info().name).collect();
            format!("Kein Adapter passt zu FZ_ADAPTER={filter} (vorhanden: {names:?})")
        })
    }))
}

/// Konsole des Aufrufers anhängen (die exe ist eine Fensteranwendung), damit `--bench` auf
/// stdout schreiben kann.
fn attach_console() {
    #[cfg(windows)]
    // SAFETY: einfacher Win32-Aufruf ohne Zeiger; scheitert harmlos, wenn es keine Konsole gibt.
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
}

/// `fractalzoom --bench [--out <datei.md>]`: Leistungstest ohne Fenster. Rückgabe: Exit-Code.
pub fn run_bench(out: Option<PathBuf>) -> i32 {
    attach_console();
    let backends = backends_from_env();
    let filter = adapter_filter_from_env();
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    d.backends = backends;
    d.flags = wgpu::InstanceFlags::empty();
    let inst = wgpu::Instance::new(d);
    let adapters = pollster::block_on(inst.enumerate_adapters(backends));
    let Some(a) = pick(&adapters, filter.as_deref()) else {
        eprintln!("Kein passender GPU-Adapter gefunden.");
        return 1;
    };
    let info = a.get_info();
    let only = match info.backend {
        wgpu::Backend::Vulkan => wgpu::Backends::VULKAN,
        wgpu::Backend::Dx12 => wgpu::Backends::DX12,
        _ => backends,
    };
    let Some(ctx) = fz_engine::GpuContext::open_headless(only, &info.name) else {
        eprintln!("GPU {} ließ sich nicht öffnen.", info.name);
        return 1;
    };
    eprintln!("Leistungstest auf {} …", ctx.describe());
    let opts = fz_engine::bench::BenchOptions::default();
    let md = fz_engine::bench::run(ctx, &opts, &mut |s| eprintln!("{s}"));
    let doc = format!(
        "# V1-Leistungstest (`fractalzoom --bench`)\n\n\
         - **Stand:** {}\n\
         - **Szenen und Messweise:** [`crates/fz-engine/src/bench.rs`](../../crates/fz-engine/src/bench.rs), \
         Spezifikation [engine.md §6](../spec/engine.md)\n\
         - Erzeugt mit `fractalzoom --bench`; „kalt“ ohne gespeicherte Referenz, „warm“ dieselbe Ansicht noch einmal.\n\n{md}",
        crate::win::local_timestamp()
    );
    println!("{doc}");
    let path = out.unwrap_or_else(|| {
        let p = PathBuf::from("docs/messungen");
        if p.is_dir() { p.join("v1-bench.md") } else { PathBuf::from("v1-bench.md") }
    });
    // Handgeschriebene Ergänzungen (ab der Markierung) bleiben erhalten
    const MARK: &str = "<!-- Ergänzungen -->";
    let keep = std::fs::read_to_string(&path).ok().and_then(|old| old.find(MARK).map(|i| old[i..].to_string()));
    let doc = match keep {
        Some(k) => format!("{doc}\n{k}"),
        None => doc,
    };
    match std::fs::write(&path, &doc) {
        Ok(()) => eprintln!("Ergebnis: {}", path.display()),
        Err(e) => eprintln!("Konnte {} nicht schreiben: {e}", path.display()),
    }
    0
}

/// Fehler-Handler für nicht abgefangene wgpu-Fehler: protokollieren statt abbrechen.
///
/// Grund: `Surface::configure` (Fenstergröße, Start) wartet, bis die Queue leer ist, und meldet
/// einen Validierungsfehler („Failed to wait for GPU to come idle“), wenn ein anderer Thread
/// gleichzeitig einreicht – die Engine tut das ständig. Ohne Handler bricht wgpu dann das ganze
/// Programm ab (gesehen auf der AMD-iGPU beim Start). Die Oberfläche konfiguriert beim nächsten
/// Frame einfach neu ([`surface_status_handler`]).
pub fn install_error_handler(device: &wgpu::Device) {
    device.on_uncaptured_error(Arc::new(|e: wgpu::Error| {
        let text = e.to_string();
        if text.contains("Surface::configure") && text.contains("come idle") {
            // Bekanntes, harmloses Zusammentreffen: Die Oberfläche richtet die Bildfläche neu ein (Fenster
            // vergrößert, minimiert, wiederhergestellt), während die Engine gerade rechnet. wgpu bricht das
            // Einrichten dann ab; das nächste Bild richtet die Fläche neu ein (`surface_status_handler`),
            // und die Engine findet ihre Ergebnisse trotzdem (`fz_gpu`, `wait_mapped`). Rechnungen, Videos
            // und Exporte laufen weiter.
            log::warn!("Bildfläche: Neu-Einrichten verschoben, weil die GPU gerade rechnet (harmlos)");
            return;
        }
        log::error!("wgpu-Fehler (abgefangen, Programm läuft weiter): {e}");
    }));
}

/// Wie die Voreinstellung von egui-wgpu, aber ein Validierungsfehler beim Holen des Bildes (z. B.
/// nach einem gescheiterten `configure`, siehe [`install_error_handler`]) führt zu einem neuen
/// `configure` statt zum Auslassen.
pub fn surface_status_handler()
-> Arc<dyn Fn(&wgpu::CurrentSurfaceTexture) -> egui_wgpu::SurfaceErrorAction + Send + Sync> {
    Arc::new(|status| match status {
        wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Validation => {
            log::debug!("Bildfläche neu konfigurieren: {status:?}");
            egui_wgpu::SurfaceErrorAction::Reconfigure
        }
        wgpu::CurrentSurfaceTexture::Lost => egui_wgpu::SurfaceErrorAction::RecreateSurface,
        _ => egui_wgpu::SurfaceErrorAction::SkipFrame,
    })
}
