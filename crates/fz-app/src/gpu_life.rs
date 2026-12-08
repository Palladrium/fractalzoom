//! Lebensdauer des GPU-Geräts beim Beenden (B10, docs/messungen/v1-qa.md).
//!
//! **Ursache des seltenen Absturzes beim Beenden** (etwa 1 von 40 Läufen, Exit-Code 0xC0000005 ohne
//! Eintrag des Ausnahmefilters): eframe baut beim Schließen die Oberfläche ab, und
//! `wgpu::Surface` gibt dabei erst die Surface im Kern frei – mit ihr die letzten Verweise auf
//! Gerät und Instanz, also `vkDestroyDevice`/`vkDestroyInstance`, wobei der Vulkan-Loader die
//! Treiber-DLLs entlädt – und **danach** das Fenster (`_handle_source`, ein `Arc<Window>`). Der
//! Vulkan-Treiber hängt sich für seine Swapchain in das Fenster ein (naheliegende Erklärung, nicht mit
//! Debugger belegt); Nachrichten an das Fenster während `DestroyWindow` landen dann in entladenem Code. Ein Zugriffsfehler in einem
//! Fensterprozedur-Rückruf beendet den Prozess am Ausnahmefilter vorbei (darum stand nichts im
//! Protokoll).
//!
//! **Abhilfe:** Die Oberfläche hält Klone von Instanz, Adapter, Gerät und Warteschlange bis
//! nach `eframe::run_native`. Dann sind Fenster und Surface schon weg; erst danach wird gewartet,
//! bis die GPU fertig ist, und das Gerät in fester Reihenfolge freigegeben (Warteschlange, Gerät,
//! Adapter, Instanz). Messung: vorher 5 Abstürze in 210 Läufen, danach 0 in 250
//! (v1-qa.md, Abschnitt 9.1).
//!
//! **Nachtrag V2-QA (2026-12-06):** Unter GPU-Last durch ein anderes Programm stürzte der Prozess noch
//! 1-mal in 25 Läufen **2 ms nach** dem Freigeben ab (0xC0000005 in einem entladenen Modul): Mit der
//! Instanz entlädt der Vulkan-Loader die Treiber-DLL, deren Thread-/Prozessende-Rückrufe aber noch
//! ausstehen. Deshalb werden jetzt nur Warteschlange und Gerät freigegeben (der Grafikspeicher kommt
//! sofort zurück); Adapter und Instanz bleiben bis zum Prozessende bestehen, der Treiber bleibt geladen
//! und wird vom System beim Beenden in fester Reihenfolge entladen.

use std::sync::Mutex;
use std::time::Duration;

struct Keep {
    queue: wgpu::Queue,
    device: wgpu::Device,
    adapter: wgpu::Adapter,
    instance: wgpu::Instance,
}

static KEEP: Mutex<Option<Keep>> = Mutex::new(None);

/// Hält Gerät und Instanz der Oberfläche über das Schließen des Fensters hinaus fest.
pub fn keep_until_window_closed(rs: &egui_wgpu::RenderState) {
    if let Ok(mut g) = KEEP.lock() {
        *g = Some(Keep {
            queue: rs.queue.clone(),
            device: rs.device.clone(),
            adapter: rs.adapter.clone(),
            instance: rs.instance.clone(),
        });
    }
}

/// Nach `run_native` (Fenster zerstört): GPU fertig werden lassen, dann freigeben.
pub fn release() {
    let keep = KEEP.lock().ok().and_then(|mut g| g.take());
    let Some(k) = keep else { return };
    if let Err(e) = k.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(2)) }) {
        log::warn!("GPU beim Beenden nicht leer: {e}");
    }
    let Keep { queue, device, adapter, instance } = k;
    drop(queue);
    drop(device);
    // Absichtlich nicht freigeben (siehe oben): Der Prozess endet gleich, der Treiber bleibt bis dahin geladen.
    std::mem::forget(adapter);
    std::mem::forget(instance);
    log::info!("GPU freigegeben");
    log::logger().flush();
}
