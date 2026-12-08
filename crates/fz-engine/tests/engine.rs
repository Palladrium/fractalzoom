//! Integrationstests der Engine mit einem eigenen Gerät ohne Fenster (Adapter mit „NVIDIA“ im
//! Namen über Vulkan; andere Wahl über `FZ_TEST_GPU=AMD`, `FZ_TEST_BACKEND=dx12`).
//!
//! Alle Tests teilen sich eine Engine (Kernel werden nur einmal übersetzt) und laufen seriell.
//! Ohne passenden Adapter werden sie übersprungen.

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use fz_core::types::flags;
use fz_core::{FormulaId, Location, RawImage, RawPixel};
use fz_engine::{
    ComputePreference, Engine, EngineSettings, EngineStatus, GpuContext, ImageFormat, ImageJob,
    JobEvent, JobPriority, MinibrotEvent, Phase, ViewRequest,
};

static ENGINE: OnceLock<Option<Mutex<Engine>>> = OnceLock::new();

fn settings(compute: ComputePreference) -> EngineSettings {
    EngineSettings {
        cpu_threads: 4,
        compute,
        interactive_submit_ms: 16.0,
        fast_deep_zoom: false,
        interior_detection: fz_engine::InteriorDetection::Auto,
    }
}

fn engine() -> Option<MutexGuard<'static, Engine>> {
    let e = ENGINE.get_or_init(|| {
        let backends = match std::env::var("FZ_TEST_BACKEND").as_deref() {
            Ok("dx12") | Ok("DX12") => wgpu::Backends::DX12,
            _ => wgpu::Backends::VULKAN,
        };
        let name = std::env::var("FZ_TEST_GPU").unwrap_or_else(|_| "NVIDIA".into());
        let Some(ctx) = GpuContext::open_headless(backends, &name) else {
            eprintln!("[test] kein Adapter '{name}': Engine-Tests übersprungen");
            return None;
        };
        eprintln!("[test] Gerät: {}", ctx.describe());
        Some(Mutex::new(Engine::new(
            ctx,
            settings(ComputePreference::Auto),
        )))
    });
    let m = e.as_ref()?;
    let g = m.lock().unwrap_or_else(|p| p.into_inner());
    g.set_settings(settings(ComputePreference::Auto));
    Some(g)
}

fn wait_done(e: &Engine, vgen: u64, timeout: Duration) -> EngineStatus {
    let t0 = Instant::now();
    loop {
        let st = e.status();
        if st.view_generation == vgen && st.phase == Phase::Done {
            return st;
        }
        assert!(
            t0.elapsed() < timeout,
            "Ansicht {vgen} nicht fertig nach {timeout:?}: {st:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn render(e: &Engine, loc: &Location, w: u32, h: u32) -> (RawImage, fz_engine::ViewTimings) {
    let g = e.set_view(ViewRequest {
        location: loc.clone(),
        width: w,
        height: h,
    });
    wait_done(e, g, Duration::from_secs(60));
    let raw = e.last_raw().expect("Rohdaten");
    assert_eq!((raw.width, raw.height), (w, h));
    let t = e.last_view_timings().expect("Zeiten");
    assert_eq!(t.view_generation, g);
    ((*raw).clone(), t)
}

fn kind(p: &RawPixel) -> u32 {
    if p.flags & flags::PENDING != 0 {
        9
    } else if p.flags & flags::LYAPUNOV != 0 {
        if p.de < 0.0 { 4 } else { 5 }
    } else if p.flags & flags::CONVERGED != 0 {
        10 + flags::root_index(p.flags)
    } else if p.flags & flags::ESCAPED != 0 {
        0
    } else {
        1
    }
}

fn differs(a: &RawPixel, b: &RawPixel) -> bool {
    let (ka, kb) = (kind(a), kind(b));
    ka != kb || (ka == 0 && (a.n as i64 - b.n as i64).abs() > 1)
}

/// Vergleich wie die Kreuztests von fz-gpu: abweichende Pixel, deren CPU-Nachbarschaft glatt ist,
/// zählen als „stabil“ (echte Fehler); Grenze 0,5 %. Konvergent ↔ innen zählt als Toleranz.
fn compare(gpu: &RawImage, cpu: &RawImage) -> (usize, usize, usize) {
    let (w, h) = (cpu.width, cpu.height);
    let (mut bad, mut stable, mut pending) = (0, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let (g, c) = (gpu.get(x, y), cpu.get(x, y));
            if kind(&g) == 9 {
                pending += 1;
                continue;
            }
            if !differs(&g, &c) {
                continue;
            }
            bad += 1;
            let tol = (kind(&g) >= 10 && kind(&c) == 1) || (kind(&g) == 1 && kind(&c) >= 10);
            if tol {
                continue;
            }
            let mut chaotic = false;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    if differs(&cpu.get(nx as u32, ny as u32), &c) {
                        chaotic = true;
                    }
                }
            }
            if !chaotic {
                stable += 1;
            }
        }
    }
    (bad, stable, pending)
}

fn seahorse_1e12() -> Location {
    let mut l = Location::from_decimal(
        FormulaId::Mandelbrot,
        "-0.743643887037151",
        "0.131825904205330",
        12.0 * 10f64.log2(),
    )
    .unwrap();
    l.max_iter = 5000;
    l
}

#[test]
fn deep_and_standard_views_finish() {
    let Some(e) = engine() else { return };
    for loc in [
        seahorse_1e12(),
        Location::default_for(FormulaId::Newton3),
        Location::default_for(FormulaId::Phoenix),
    ] {
        assert!(
            e.warm_up(&loc, Duration::from_secs(60)),
            "Kernel {:?}",
            loc.formula
        );
        let (raw, t) = render(&e, &loc, 320, 180);
        assert!(t.on_gpu, "{:?} lief nicht auf der GPU: {t:?}", loc.formula);
        let st = e.status();
        assert!(st.backend.starts_with("GPU:"), "{}", st.backend);
        assert!(!st.number_type.is_empty());
        assert!(st.iter_stats.is_some());
        assert_eq!(
            raw.pixels
                .iter()
                .filter(|p| p.flags & flags::PENDING != 0)
                .count(),
            0
        );
        let d = e.display().expect("Anzeigebild");
        assert_eq!(
            (d.width, d.height, d.view_generation),
            (320, 180, st.view_generation)
        );
        assert!(e.pick(10, 10).is_some() && e.pick(320, 0).is_none());
        eprintln!(
            "{:?}: {:.1} ms ({}), Vorschau {:.1} ms",
            loc.formula, t.total_ms, t.number_type, t.preview_ms
        );
    }
}

#[test]
fn gpu_matches_cpu() {
    let Some(e) = engine() else { return };
    let mut bs = Location::from_decimal(FormulaId::BurningShip, "-1.762", "0.028", 8.0).unwrap();
    bs.max_iter = 500;
    let mut julia = Location::default_for(FormulaId::Mandelbrot);
    julia.julia = Some((-0.8, 0.156));
    julia.zoom_log2 = -0.3;
    julia.center_re = Default::default();
    julia.center_im = Default::default();
    let mut m3 = Location::from_decimal(FormulaId::Multibrot3, "0.38", "0.45", 10.0).unwrap();
    m3.max_iter = 2000;
    let locs = [
        seahorse_1e12(),
        m3,
        bs,
        julia,
        deep_julia_user(),
        inverse_seahorse(),
        Location::default_for(FormulaId::Newton3),
        Location::default_for(FormulaId::Lyapunov),
        Location::default_for(FormulaId::Magnet1),
    ];
    for loc in locs {
        let (w, h) = (192, 108);
        e.set_settings(settings(ComputePreference::Auto));
        assert!(e.warm_up(&loc, Duration::from_secs(60)));
        e.clear_caches();
        let (g, tg) = render(&e, &loc, w, h);
        assert!(tg.on_gpu, "{:?}: {tg:?}", loc.formula);
        e.set_settings(settings(ComputePreference::CpuOnly));
        e.clear_caches();
        let (c, tc) = render(&e, &loc, w, h);
        assert!(!tc.on_gpu);
        assert!(e.status().backend.starts_with("CPU"));
        let (bad, stable, pending) = compare(&g, &c);
        let total = (w * h) as usize;
        eprintln!(
            "{:?}{}: GPU {} / CPU {}: abweichend {bad} ({:.2} %), stabil {stable}",
            loc.formula,
            if loc.julia.is_some() { "/Julia" } else { "" },
            tg.number_type,
            tc.number_type,
            100.0 * bad as f64 / total as f64
        );
        assert_eq!(pending, 0);
        assert!(
            stable as f64 <= 0.005 * total as f64,
            "{:?}: {stable} stabile Fehler",
            loc.formula
        );
    }
    e.set_settings(settings(ComputePreference::Auto));
}

#[test]
fn view_storm_ends_with_last_view() {
    let Some(e) = engine() else { return };
    let mut loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.7470", "0.1080", 7.0).unwrap();
    loc.max_iter = 2000;
    e.warm_up(&loc, Duration::from_secs(60));
    let (w, h) = (640, 360);
    let mut last = 0;
    let t0 = Instant::now();
    for i in 0..50 {
        let f = if i % 3 == 2 { 0.8 } else { 1.3 };
        loc.zoom_at(w as f64 * 0.4, h as f64 * 0.45, f, w, h);
        last = e.set_view(ViewRequest {
            location: loc.clone(),
            width: w,
            height: h,
        });
        if i % 7 == 0 {
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    let st = wait_done(&e, last, Duration::from_secs(30));
    eprintln!("50 Ansichten: fertig nach {:?}", t0.elapsed());
    assert_eq!(st.view_generation, last);
    let d = e.display().expect("Bild");
    assert_eq!(d.view_generation, last);
    let t = e.last_view_timings().unwrap();
    assert_eq!(t.view_generation, last);
    assert!(
        t.max_submit_ms <= 16.0 * 1.25 + 5.0,
        "Submit {} ms",
        t.max_submit_ms
    );
    // Auch ein Sturm mit CPU-Ansichten endet
    e.set_settings(settings(ComputePreference::CpuOnly));
    for _ in 0..20 {
        loc.zoom_at(w as f64 * 0.5, h as f64 * 0.5, 1.1, w, h);
        last = e.set_view(ViewRequest {
            location: loc.clone(),
            width: w,
            height: h,
        });
    }
    let st = wait_done(&e, last, Duration::from_secs(60));
    assert_eq!(st.view_generation, last);
    e.set_settings(settings(ComputePreference::Auto));
}

fn run_job(e: &Engine, job: ImageJob, timeout: Duration) -> fz_engine::ImageResult {
    let h = e.submit_image(job);
    let t0 = Instant::now();
    let mut last_p = -1.0f32;
    loop {
        match h.events.recv_timeout(Duration::from_millis(200)) {
            Ok(JobEvent::Progress(p)) => {
                assert!(
                    p >= last_p - 1e-6 && (0.0..=1.0).contains(&p),
                    "Fortschritt {last_p} → {p}"
                );
                last_p = p;
            }
            Ok(JobEvent::Finished(r)) => return *r,
            Ok(JobEvent::Failed(s)) => panic!("Auftrag fehlgeschlagen: {s}"),
            Ok(JobEvent::Cancelled) => panic!("abgebrochen"),
            Err(_) => {}
        }
        assert!(
            t0.elapsed() < timeout,
            "Auftrag nicht fertig nach {timeout:?}"
        );
    }
}

#[test]
fn tiled_export_matches_single() {
    let Some(e) = engine() else { return };
    let mut loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.7463", "0.1102", 8.0).unwrap();
    loc.max_iter = 1000;
    e.warm_up(&loc, Duration::from_secs(60));
    let job = |format| ImageJob {
        location: loc.clone(),
        coloring: fz_color::Coloring::default(),
        width: 2560,
        height: 1440,
        supersample: 2,
        format,
        priority: JobPriority::Background,
        want_raw: true,
    };
    let t0 = Instant::now();
    let tiled = run_job(&e, job(ImageFormat::Rgba8), Duration::from_secs(90));
    let t_tiled = t0.elapsed();
    e.set_export_tile_size(8192);
    let t0 = Instant::now();
    let single = run_job(&e, job(ImageFormat::Rgba8), Duration::from_secs(90));
    let t_single = t0.elapsed();
    e.set_export_tile_size(1024);
    let a = tiled.rgba8.as_ref().unwrap();
    let b = single.rgba8.as_ref().unwrap();
    assert_eq!(a.len(), 2560 * 1440 * 4);
    assert_eq!(a.len(), b.len());
    let mut sum = 0u64;
    let mut big = 0usize;
    for (x, y) in a.iter().zip(b) {
        let d = (*x as i32 - *y as i32).unsigned_abs();
        sum += d as u64;
        if d > 12 {
            big += 1;
        }
    }
    let mean = sum as f64 / a.len() as f64;
    eprintln!(
        "Export 1440p ×2: Kacheln {t_tiled:?} ({}), ein Stück {t_single:?}; mittl. |Δ| {mean:.3}, > 12: {:.3} %",
        tiled.backend,
        100.0 * big as f64 / a.len() as f64
    );
    assert!(mean < 2.0 && (big as f64) < 0.02 * a.len() as f64);
    let raw = tiled.raw.as_ref().expect("Rohdaten");
    assert_eq!((raw.width, raw.height), (2560, 1440));
    // 16 Bit
    let r16 = run_job(
        &e,
        ImageJob {
            width: 640,
            height: 360,
            ..job(ImageFormat::Rgba16)
        },
        Duration::from_secs(30),
    );
    assert_eq!(r16.rgba16.as_ref().unwrap().len(), 640 * 360 * 4);
}

#[test]
fn jobs_cancel_and_thumbnails() {
    let Some(e) = engine() else { return };
    let loc = seahorse_1e12();
    let big = ImageJob {
        location: loc.clone(),
        coloring: fz_color::Coloring::default(),
        width: 3840,
        height: 2160,
        supersample: 2,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Background,
        want_raw: false,
    };
    let h = e.submit_image(big.clone());
    // warten auf den ersten Fortschritt, dann abbrechen
    let t0 = Instant::now();
    loop {
        if let Ok(JobEvent::Progress(_)) = h.events.recv_timeout(Duration::from_millis(50)) {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(30));
    }
    h.cancel();
    let t1 = Instant::now();
    loop {
        match h.events.recv_timeout(Duration::from_secs(10)) {
            Ok(JobEvent::Cancelled) => break,
            Ok(JobEvent::Progress(_)) => {}
            other => panic!("erwartet Cancelled, bekam {other:?}"),
        }
    }
    eprintln!("Abbruch nach {:?}", t1.elapsed());
    assert!(t1.elapsed() < Duration::from_secs(3));
    // cancel_all_jobs
    let h1 = e.submit_image(big.clone());
    let h2 = e.submit_image(big);
    e.cancel_all_jobs();
    for h in [h1, h2] {
        let ev = loop {
            match h.events.recv_timeout(Duration::from_secs(10)) {
                Ok(JobEvent::Progress(_)) => continue,
                other => break other,
            }
        };
        assert!(matches!(ev, Ok(JobEvent::Cancelled)), "{ev:?}");
    }
    // Vorschaubilder aller Formeln
    let t0 = Instant::now();
    let handles: Vec<_> = FormulaId::all()
        .map(|f| {
            e.submit_image(ImageJob {
                location: Location::default_for(f),
                coloring: fz_color::Coloring::default(),
                width: 240,
                height: 135,
                supersample: 1,
                format: ImageFormat::Rgba8,
                priority: JobPriority::Thumbnail,
                want_raw: false,
            })
        })
        .collect();
    let n = handles.len();
    for h in handles {
        loop {
            match h
                .events
                .recv_timeout(Duration::from_secs(30))
                .expect("Vorschaubild")
            {
                JobEvent::Finished(r) => {
                    assert_eq!(r.rgba8.as_ref().unwrap().len(), 240 * 135 * 4);
                    break;
                }
                JobEvent::Progress(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }
    eprintln!("{n} Vorschaubilder in {:?}", t0.elapsed());
    // Leere Größe → Fehler, kein Absturz
    let h = e.submit_image(ImageJob {
        location: loc,
        coloring: fz_color::Coloring::default(),
        width: 0,
        height: 10,
        supersample: 1,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Thumbnail,
        want_raw: false,
    });
    assert!(matches!(
        h.events.recv_timeout(Duration::from_secs(10)),
        Ok(JobEvent::Failed(_))
    ));
}

#[test]
fn find_minibrot_near_p5060() {
    let Some(e) = engine() else { return };
    // 1e-36 neben dem Kern der Periode 5060 (Größe 1,1e-41), Zoom 1e35
    let loc = Location::from_decimal(
        FormulaId::Mandelbrot,
        "-0.74364388703715077917733712764865123365606512961",
        "0.13182590420532975019885386611159802085296335374",
        35.0 * 10f64.log2(),
    )
    .unwrap();
    let h = e.find_minibrot(loc.clone(), 1280, 720);
    let t0 = Instant::now();
    let target = loop {
        match h
            .events
            .recv_timeout(Duration::from_secs(60))
            .expect("Ergebnis")
        {
            MinibrotEvent::Found(t) => break t,
            MinibrotEvent::Progress(_) | MinibrotEvent::Phase(_) => {}
            other => panic!("{other:?}"),
        }
    };
    eprintln!(
        "Minibrot: Periode {}, Zoom 2^{:.1}, nach {:?}",
        target.period,
        target.location.zoom_log2,
        t0.elapsed()
    );
    assert!(target.location.zoom_log2 > loc.zoom_log2 + 1.0);
    assert!(target.period >= 2);
    // Julia-Modus: nicht möglich
    let mut j = Location::default_for(FormulaId::Mandelbrot);
    j.julia = Some((0.0, 0.0));
    let h = e.find_minibrot(j, 320, 180);
    let ev = loop {
        match h.events.recv_timeout(Duration::from_secs(10)).unwrap() {
            MinibrotEvent::Progress(_) | MinibrotEvent::Phase(_) => {}
            other => break other,
        }
    };
    assert!(matches!(ev, MinibrotEvent::Failed(_)));
}

#[test]
fn recolor_and_extremes() {
    let Some(e) = engine() else { return };
    let loc = Location::default_for(FormulaId::Mandelbrot);
    e.warm_up(&loc, Duration::from_secs(60));
    let (_, _) = render(&e, &loc, 640, 360);
    let d0 = e.display().unwrap();
    let mut c = fz_color::Coloring {
        offset: 0.5,
        ..Default::default()
    };
    e.set_coloring(c.clone());
    c.edge_width = 2.0; // Kanten → Distanzschätzung nötig → neu rechnen
    e.set_coloring(c);
    let t0 = Instant::now();
    loop {
        let raw = e.last_raw().unwrap();
        if raw.pixels.iter().any(|p| p.flags & flags::DE_VALID != 0) {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(30), "DE fehlt");
        std::thread::sleep(Duration::from_millis(10));
    }
    let st = wait_done(&e, d0.view_generation, Duration::from_secs(30));
    assert!(st.error.is_none(), "{st:?}");
    // Extreme Orte und Größen
    let mut far = Location::default_for(FormulaId::Mandelbrot);
    far.zoom_log2 = fz_core::location::MIN_ZOOM_LOG2;
    far.max_iter = 1;
    render(&e, &far, 1, 1);
    let deep = Location::from_decimal(
        FormulaId::Mandelbrot,
        "-1.99999999913827011875827476",
        "0",
        30_000.0,
    )
    .unwrap();
    let mut deep = deep;
    deep.max_iter = 100;
    render(&e, &deep, 64, 36);
    e.set_coloring(fz_color::Coloring::default());
}

/// Regression (Bericht des Video-Agenten): Aufträge und Ansichten von flach nach tief an derselben
/// Mitte nutzten eine per Ball-Periode gestoppte Referenz eines viel größeren Bildes weiter –
/// das tiefe Bild wurde blockig (≈ 50 % der Farbkanäle falsch). Jetzt wie ein frischer Start.
#[test]
fn zoom_sequence_matches_fresh() {
    let Some(e) = engine() else { return };
    let z = 26.575424759098897;
    let loc = |zl: f64| {
        let mut l = Location::from_decimal(
            FormulaId::Mandelbrot,
            "-0.743643887037158704752191506114774",
            "0.131825904205311970493132056385139",
            zl,
        )
        .unwrap();
        l.max_iter = 4000;
        l.ensure_precision(180);
        l
    };
    let job = |zl: f64| ImageJob {
        location: loc(zl),
        coloring: fz_color::Coloring {
            transfer: fz_color::Transfer::Log,
            ..Default::default()
        },
        width: 320,
        height: 180,
        supersample: 1,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Background,
        want_raw: true,
    };
    let differs = |a: &[u8], b: &[u8]| {
        a.iter()
            .zip(b)
            .filter(|(x, y)| (**x as i32 - **y as i32).abs() > 24)
            .count() as f64
            / a.len() as f64
    };
    e.clear_caches();
    let fresh = run_job(&e, job(z), Duration::from_secs(30)).rgba8.unwrap();
    e.clear_caches();
    for k in 0..27 {
        run_job(&e, job(z - (27 - k) as f64), Duration::from_secs(30));
    }
    let seq = run_job(&e, job(z), Duration::from_secs(30)).rgba8.unwrap();
    let d = differs(&fresh, &seq);
    eprintln!(
        "Aufträge flach → tief: {:.1} % der Kanäle anders",
        d * 100.0
    );
    assert!(d < 0.10, "{:.1} %", d * 100.0);
    // Interaktiv: Zoomfolge mit set_view
    e.clear_caches();
    let (fresh_raw, _) = render(&e, &loc(z), 320, 180);
    e.clear_caches();
    for k in 0..27 {
        render(&e, &loc(z - (27 - k) as f64), 320, 180);
    }
    let (seq_raw, t) = render(&e, &loc(z), 320, 180);
    let nd = fresh_raw
        .pixels
        .iter()
        .zip(&seq_raw.pixels)
        .filter(|(a, b)| differs_px(a, b))
        .count() as f64
        / seq_raw.pixels.len() as f64;
    eprintln!(
        "Ansichten flach → tief: {:.1} % der Pixel anders (Referenz {})",
        nd * 100.0,
        t.reference
    );
    assert!(nd < 0.30, "{:.1} %", nd * 100.0);
}

fn differs_px(a: &RawPixel, b: &RawPixel) -> bool {
    differs(a, b)
}

#[test]
fn job_options_raw_only_and_fixed_stats() {
    let Some(e) = engine() else { return };
    let loc = seahorse_1e12();
    let job = ImageJob {
        location: loc.clone(),
        coloring: fz_color::Coloring::default(),
        width: 320,
        height: 180,
        supersample: 2,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Background,
        want_raw: false,
    };
    let wait = |h: fz_engine::JobHandle| loop {
        match h
            .events
            .recv_timeout(Duration::from_secs(30))
            .expect("Ergebnis")
        {
            JobEvent::Finished(r) => break *r,
            JobEvent::Progress(_) => {}
            other => panic!("{other:?}"),
        }
    };
    // nur Rohdaten (Supersampling wird ignoriert)
    let r = wait(e.submit_image_ext(
        job.clone(),
        fz_engine::ImageJobOptions {
            raw_only: true,
            color_stats: None,
            compute_rects: None,
        },
    ));
    assert!(r.rgba8.is_none() && r.rgba16.is_none());
    let raw = r.raw.expect("Rohdaten");
    assert_eq!((raw.width, raw.height), (320, 180));
    assert!(raw.pixels.iter().all(|p| p.flags & flags::PENDING == 0));
    // vorgegebene Statistik = Statistik des Bildes → gleiches Ergebnis wie ohne Vorgabe
    let st = fz_color::ImageColorStats::from_raw(&raw);
    let plain = wait(e.submit_image(ImageJob {
        supersample: 1,
        ..job.clone()
    }));
    let fixed = wait(e.submit_image_ext(
        ImageJob {
            supersample: 1,
            ..job.clone()
        },
        fz_engine::ImageJobOptions {
            raw_only: false,
            color_stats: Some(st.clone()),
            compute_rects: None,
        },
    ));
    assert_eq!(plain.rgba8, fixed.rgba8);
    // gekachelt mit vorgegebener Statistik (kein Vorlauf)
    e.set_export_tile_size(128);
    let tiled = wait(e.submit_image_ext(
        ImageJob {
            supersample: 1,
            ..job
        },
        fz_engine::ImageJobOptions {
            raw_only: false,
            color_stats: Some(st),
            compute_rects: None,
        },
    ));
    e.set_export_tile_size(1024);
    assert_eq!(plain.rgba8, tiled.rgba8);
}

/// Geräteverlust (hier: `Device::destroy` auf einem eigenen Gerät): Die Engine rechnet auf der CPU
/// weiter, meldet einen Fehlertext und stürzt nicht ab.
#[test]
fn device_loss_falls_back_to_cpu() {
    let Some(_serial) = engine() else { return };
    let Some(ctx) = GpuContext::open_headless(wgpu::Backends::VULKAN, "NVIDIA") else {
        return;
    };
    let dev = ctx.device.clone();
    // wie die App: nicht abgefangene wgpu-Fehler protokollieren statt abbrechen
    dev.on_uncaptured_error(std::sync::Arc::new(|e: wgpu::Error| {
        eprintln!("[wgpu] {e}")
    }));
    let e = Engine::new(ctx, settings(ComputePreference::Auto));
    let mut loc = Location::default_for(FormulaId::Mandelbrot);
    assert!(e.warm_up(&loc, Duration::from_secs(60)));
    let (_, t) = render(&e, &loc, 320, 180);
    assert!(t.on_gpu);
    dev.destroy();
    loc.zoom_log2 += 1.0;
    let (raw, t) = render(&e, &loc, 320, 180);
    assert!(!t.on_gpu, "{t:?}");
    assert!(raw.pixels.iter().all(|p| p.flags & flags::PENDING == 0));
    let st = e.status();
    assert!(
        st.error.is_some() && st.backend.starts_with("CPU"),
        "{st:?}"
    );
    eprintln!(
        "Nach Geräteverlust: {} – {}",
        st.backend,
        st.error.unwrap_or_default()
    );
    // Aufträge laufen weiter (CPU)
    let r = run_job(
        &e,
        ImageJob {
            location: seahorse_1e12(),
            coloring: fz_color::Coloring::default(),
            width: 160,
            height: 90,
            supersample: 2,
            format: ImageFormat::Rgba8,
            priority: JobPriority::Thumbnail,
            want_raw: false,
        },
        Duration::from_secs(60),
    );
    assert!(r.backend.starts_with("CPU"), "{}", r.backend);
    e.shutdown();
}

/// V2/P1: Ein Hintergrundauftrag kommt voran, während die Ansicht ununterbrochen neu rechnet
/// (Mindestanteil `JOB_SHARE`), und lässt sich aus einem anderen Thread einreichen (`JobSubmitter`).
#[test]
fn background_job_progresses_while_view_is_busy() {
    let Some(e) = engine() else { return };
    let base = seahorse_1e12();
    let job = ImageJob {
        location: base.clone(),
        coloring: fz_color::Coloring::default(),
        width: 1280,
        height: 720,
        supersample: 1,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Background,
        want_raw: false,
    };
    // Einreichen aus einem fremden Thread
    let sub = e.submitter();
    let h = std::thread::spawn(move || sub.submit_image(job))
        .join()
        .unwrap();
    // Dauer-Zoomen: alle 15 ms eine neue Ansicht (jede braucht länger, die Ansicht ist nie fertig)
    let t0 = Instant::now();
    let mut k = 0u32;
    let finished_during_storm = loop {
        let mut l = base.clone();
        l.zoom_log2 += 0.01 * (k % 50) as f64;
        l.max_iter = 20_000 + k as u64;
        e.set_view(ViewRequest {
            location: l,
            width: 1280,
            height: 720,
        });
        k += 1;
        std::thread::sleep(Duration::from_millis(15));
        match h.events.try_recv() {
            Ok(JobEvent::Finished(r)) => {
                assert_eq!(r.rgba8.as_ref().map(|v| v.len()), Some(1280 * 720 * 4));
                break true;
            }
            Ok(JobEvent::Failed(s)) => panic!("Auftrag fehlgeschlagen: {s}"),
            Ok(JobEvent::Cancelled) => panic!("abgebrochen"),
            _ => {}
        }
        if t0.elapsed() > Duration::from_secs(40) {
            break false;
        }
    };
    eprintln!(
        "Auftrag während {k} Ansichten fertig nach {:?}",
        t0.elapsed()
    );
    assert!(
        finished_during_storm,
        "Auftrag stand still, solange die Ansicht rechnete"
    );
    // Die letzte Ansicht wird trotzdem fertig
    let g = e.set_view(ViewRequest {
        location: base,
        width: 1280,
        height: 720,
    });
    wait_done(&e, g, Duration::from_secs(30));
}

/// Julia-Modus tief (P4, ADR 005): z² + c mit c ≈ 0,0642 + 0,2550i (Fall des Nutzers, Grenze von
/// V1 bei 10¹⁴), Mitte auf J (Rückwärtsiteration in f64), Zoom ≈ 10¹⁴.
fn deep_julia_user() -> Location {
    let c = (0.0642142269f64, 0.2550177642f64);
    let (mut x, mut y) = (1.7f64, 0.3f64);
    let mut rng = 12345u64;
    for _ in 0..80 {
        // z ← ±√(z − c)
        let (wr, wi) = (x - c.0, y - c.1);
        let r = wr.hypot(wi);
        let a = ((r + wr) * 0.5).max(0.0).sqrt();
        let b = ((r - wr) * 0.5).max(0.0).sqrt() * if wi < 0.0 { -1.0 } else { 1.0 };
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x, y) = if (rng >> 33) & 1 == 1 { (-a, -b) } else { (a, b) };
    }
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, &format!("{x:.17}"), &format!("{y:.17}"), 46.0).unwrap();
    l.julia = Some(c);
    l.max_iter = 3000;
    l
}

/// Kehrwert-Mandelbrot (P4, ADR 005) bei p = 1/c mit c im Seahorse Valley, Zoom 2^40.
fn inverse_seahorse() -> Location {
    let (cr, ci) = (-0.743643887037151f64, 0.131825904205330f64);
    let q = cr * cr + ci * ci;
    let mut l = Location::from_decimal(FormulaId::InverseMandelbrot, &format!("{:.17}", cr / q), &format!("{:.17}", -ci / q), 40.0).unwrap();
    l.max_iter = 3000;
    l
}

/// Regression (P5 Welle 2, Meldung von P4-C1/C2): Springt die Ansicht direkt an einen tiefen Ort einer
/// Formel, deren GPU-Kernel noch nicht übersetzt ist (allgemeiner Weg K4/K5, K7), rechnet sie
/// vorerst auf der CPU – und muss auf die GPU wechseln, sobald der Kernel fertig ist. Früher war die
/// CPU-Vorschau ein einziger Schritt von Minuten; der Wechsel kam erst danach. Eigene Engine (frisches
/// Gerät), damit der Kernel sicher noch fehlt.
#[test]
fn view_switches_to_gpu_when_kernel_is_ready() {
    let backends = match std::env::var("FZ_TEST_BACKEND").as_deref() {
        Ok("dx12") | Ok("DX12") => wgpu::Backends::DX12,
        _ => wgpu::Backends::VULKAN,
    };
    let Some(ctx) = GpuContext::open_headless(backends, &std::env::var("FZ_TEST_GPU").unwrap_or_else(|_| "NVIDIA".into())) else {
        return;
    };
    let e = Engine::new(ctx, settings(ComputePreference::Auto));
    let mut loc = Location::from_decimal(
        FormulaId::Newton8,
        "-1.089425634051538927419235031813128440570330107331644869975411921534999587143904069759605930500153152507475294612378320057",
        "0.861264478694659493635208293158469920774853669181838863114875188053019737768651546483504886321447830714793237796346589588",
        332.0,
    )
    .unwrap();
    loc.max_iter = 3200;
    let t0 = Instant::now();
    let g = e.set_view(ViewRequest { location: loc, width: 1280, height: 720 });
    let mut saw_cpu = false;
    loop {
        let st = e.status();
        if st.view_generation == g {
            saw_cpu |= st.message.contains("vorerst CPU") || st.backend.starts_with("CPU");
            if st.phase == Phase::Done {
                break;
            }
        }
        assert!(t0.elapsed() < Duration::from_secs(120), "Ansicht nach 120 s nicht fertig (Wechsel auf die GPU ausgeblieben?): {st:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    let t = e.last_view_timings().expect("Zeiten");
    eprintln!("[kernel-wechsel] {:.0} ms, auf der GPU: {}, vorher CPU gesehen: {saw_cpu}, {}", t.total_ms, t.on_gpu, t.number_type);
    assert!(t.on_gpu, "Ansicht nicht auf der GPU beendet ({})", t.number_type);
    e.shutdown();
}
