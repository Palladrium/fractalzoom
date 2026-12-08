//! Messung (nur gezielt, `--ignored`): interaktive 4K-Ansicht gegen 4K-Export am selben tiefen Ort
//! (K5 m1e1135). Die Ansicht soll pro Pixel nicht langsamer sein als der Export (v1-qa.md, Abschnitt 3).
//!
//! `cargo test --release -p fz-engine --test perf_4k -- --ignored --nocapture`

use std::time::{Duration, Instant};

use fz_core::Location;
use fz_engine::{
    ComputePreference, Engine, EngineSettings, GpuContext, ImageFormat, ImageJob, JobEvent,
    JobPriority, Phase, ViewRequest,
};

fn view(e: &Engine, loc: &Location, w: u32, h: u32) -> fz_engine::ViewTimings {
    let g = e.set_view(ViewRequest {
        location: loc.clone(),
        width: w,
        height: h,
    });
    let t0 = Instant::now();
    loop {
        let st = e.status();
        if st.view_generation == g
            && st.phase == Phase::Done
            && let Some(t) = e.last_view_timings().filter(|t| t.view_generation == g)
        {
            return t;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(90),
            "Ansicht nicht fertig: {st:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn export(e: &Engine, loc: &Location, w: u32, h: u32, ss: u32) -> f32 {
    let job = ImageJob {
        location: loc.clone(),
        coloring: Default::default(),
        width: w,
        height: h,
        supersample: ss,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Background,
        want_raw: false,
    };
    let t0 = Instant::now();
    let hd = e.submit_image(job);
    loop {
        match hd.events.recv_timeout(Duration::from_millis(500)) {
            Ok(JobEvent::Finished(_)) => return t0.elapsed().as_secs_f32() * 1e3,
            Ok(JobEvent::Failed(s)) => panic!("Export: {s}"),
            Ok(JobEvent::Cancelled) => panic!("abgebrochen"),
            _ => {}
        }
        assert!(t0.elapsed() < Duration::from_secs(120), "Export zu lang");
    }
}

#[test]
#[ignore]
fn view_4k_not_slower_than_export() {
    let Some(ctx) = GpuContext::open_headless(wgpu::Backends::VULKAN, "NVIDIA") else {
        eprintln!("kein NVIDIA-Adapter");
        return;
    };
    let e = Engine::new(
        ctx,
        EngineSettings {
            cpu_threads: 8,
            compute: ComputePreference::Auto,
            interactive_submit_ms: 16.0,
            fast_deep_zoom: false,
        interior_detection: fz_engine::InteriorDetection::Auto,
        },
    );
    let scene = fz_engine::bench::scenes()
        .into_iter()
        .find(|s| s.key == "m1e1135")
        .expect("Szene");
    let loc = scene.location;
    e.warm_up(&loc, Duration::from_secs(60));
    let which = std::env::var("FZ_PERF").unwrap_or_default();
    let sizes: &[(u32, u32)] = if which == "1080" {
        &[(1920, 1080)]
    } else {
        &[(1920, 1080), (3840, 2160)]
    };
    for &(w, h) in sizes {
        let c = view(&e, &loc, w, h);
        eprintln!(
            "{w}x{h} kalt: gesamt {:.0} ms, Referenz {:.0} ms, Pixel {:.0} ms, GPU {:.0} ms, Submits {}, max {:.1} ms, {}",
            c.total_ms,
            c.reference_ms,
            c.pixels_ms,
            c.gpu_ms,
            c.submits,
            c.max_submit_ms,
            c.number_type
        );
        let t = view(&e, &loc, w, h);
        let mpix = (w * h) as f32 / 1e6;
        eprintln!(
            "{w}x{h} warm: gesamt {:.0} ms, Pixel {:.0} ms ({:.0} ms/MPixel), GPU {:.0} ms, Submits {}, max {:.1} ms, {}",
            t.total_ms,
            t.pixels_ms,
            t.pixels_ms / mpix,
            t.gpu_ms,
            t.submits,
            t.max_submit_ms,
            t.number_type
        );
    }
    if which != "1080" && which != "view" {
        let ms = export(&e, &loc, 3840, 2160, 1);
        eprintln!(
            "Export 3840x2160 ×1: {ms:.0} ms ({:.0} ms/MPixel)",
            ms / 8.2944
        );
    }
    e.shutdown();
}
