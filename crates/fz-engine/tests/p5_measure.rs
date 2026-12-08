//! Messungen P5 Welle 2 (nur gezielt, `--ignored`): Innenerkennung, Betrags-BLA, Strom, Stripe an
//! Szenen aus `fz_engine::bench` (720p, RTX 3060). Bericht: `docs/messungen/v2-bench.md`.
//!
//! `cargo test --release -p fz-engine --test p5_measure -- --ignored --nocapture --test-threads 1 <name>`

use std::time::{Duration, Instant};

use fz_core::Location;
use fz_engine::{
    ComputePreference, Engine, EngineSettings, GpuContext, InteriorDetection, Phase, ViewRequest, ViewTimings,
};

fn engine(compute: ComputePreference) -> Option<Engine> {
    let ctx = GpuContext::open_headless(wgpu::Backends::VULKAN, &std::env::var("FZ_TEST_GPU").unwrap_or_else(|_| "NVIDIA".into()))?;
    eprintln!("Gerät: {}", ctx.describe());
    Some(Engine::new(ctx, EngineSettings { compute, ..EngineSettings::default() }))
}

fn view(e: &Engine, loc: &Location, w: u32, h: u32, limit: Duration) -> Option<ViewTimings> {
    let g = e.set_view(ViewRequest { location: loc.clone(), width: w, height: h });
    let t0 = Instant::now();
    loop {
        let st = e.status();
        if st.view_generation == g
            && st.phase == Phase::Done
            && let Some(t) = e.last_view_timings().filter(|t| t.view_generation == g)
        {
            return Some(t);
        }
        if t0.elapsed() > limit {
            eprintln!("  Zeitgrenze: {st:?}");
            return None;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn settle(e: &Engine) {
    let mut l = Location::default_for(fz_core::FormulaId::Mandelbrot);
    l.max_iter = 50;
    let _ = view(e, &l, 64, 36, Duration::from_secs(30));
}

fn row(name: &str, mode: &str, t: &ViewTimings) {
    eprintln!(
        "| {name} | {mode} | {} | {:.0} | {:.0} (Tabelle {:.0}, Vorschau bei {:.0}, GPU {:.0} in {} Submits, max {:.1}) | {:.0} | {} | {} |",
        t.number_type,
        t.reference_ms,
        t.pixels_ms,
        t.table_ms,
        t.preview_ms,
        t.gpu_ms,
        t.submits,
        t.max_submit_ms,
        t.total_ms,
        t.interior.map_or("aus".to_string(), |f| format!("{:.1} %", 100.0 * f)),
        t.reference
    );
}

/// Innenerkennung: Aus gegen Automatisch an den P5-Szenen (kalt: ohne gespeicherte Referenz).
#[test]
#[ignore]
fn interior_scenes() {
    let Some(e) = engine(ComputePreference::Auto) else { return };
    let (w, h) = (1280, 720);
    let keys: Vec<String> = std::env::var("FZ_SCENES").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default();
    eprintln!("| Szene | Innenerkennung | Zahlentyp | Referenz ms | Pixel ms | Gesamt ms | erkannt | Referenz |");
    eprintln!("|---|---|---|---:|---:|---:|---:|---|");
    for s in fz_engine::bench::scenes().into_iter().filter(|s| keys.is_empty() || keys.iter().any(|k| k == s.key)) {
        for mode in [InteriorDetection::Off, InteriorDetection::Auto] {
            e.set_settings(EngineSettings { interior_detection: mode, ..EngineSettings::default() });
            e.warm_up(&s.location, Duration::from_secs(120));
            e.clear_caches();
            settle(&e);
            match view(&e, &s.location, w, h, Duration::from_secs(120)) {
                Some(t) => row(s.label, mode.name_de(), &t),
                None => eprintln!("| {} | {} | Zeitgrenze |", s.label, mode.name_de()),
            }
        }
    }
    e.shutdown();
}

/// Hilfsrechnung für die Szenen in `bench.rs`: Punkte relativ zum Minibrot m2e333 (Größe, Drehung).
#[test]
#[ignore]
fn scene_points() {
    use std::sync::atomic::AtomicBool;
    let text = include_str!("../bench/m2e333.txt");
    let coord = |which: &str| text.lines().find_map(|l| l.trim().strip_prefix(&format!("{which}=")).map(str::to_string)).unwrap();
    let mut loc = Location::from_decimal(fz_core::FormulaId::Mandelbrot, &coord("re"), &coord("im"), 1110.0).unwrap();
    loc.ensure_precision(720);
    let c0 = fz_core::RefPoint::center_of(&loc);
    let (size, arg) = fz_core::nucleus::minibrot_size(fz_core::FormulaId::Mandelbrot, &c0, 162952, &AtomicBool::new(false))
        .unwrap()
        .unwrap();
    eprintln!("Größe 2^{:.3}, Drehung {arg:.6}", size.log2_abs());
    let s = size.m;
    let rot = |x: f64, y: f64| (x * arg.cos() - y * arg.sin(), x * arg.sin() + y * arg.cos());
    // c' auf dem Rand der Hauptkardioide bei t = 1 rad, etwas nach innen
    let t = 1.0f64;
    let (bx, by) = (0.5 * t.cos() - 0.25 * (2.0 * t).cos(), 0.5 * t.sin() - 0.25 * (2.0 * t).sin());
    for (name, cx, cy) in [("innen 0.2", 0.2, 0.0), ("Rand innen 1e-6", bx * (1.0 - 1e-6), by * (1.0 - 1e-6))] {
        let (dx, dy) = rot(cx * s, cy * s);
        let mut l = loc.clone();
        l.add_offset(fz_core::CFexp::new(dx, dy, size.e));
        let (re, im) = l.center_decimal();
        eprintln!("{name}:\n  re={re}\n  im={im}");
    }
}

/// Strom (P5 §8): dieselbe Ansicht mit und ohne Rechnung parallel zur Referenz (kalt).
#[test]
#[ignore]
fn stream_scenes() {
    let Some(e) = engine(ComputePreference::Auto) else { return };
    let (w, h) = (1280, 720);
    let keys: Vec<String> = std::env::var("FZ_SCENES").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_else(|_| vec!["m6e339r".into()]);
    eprintln!("| Szene | Strom | Zahlentyp | Referenz ms | Pixel ms (Details) | Gesamt ms | erste Pixel ms | erkannt | Referenz |");
    eprintln!("|---|---|---|---:|---|---:|---:|---:|---|");
    // dazu die Orte der Minibrot-Suche (Schlüssel `kern0`, `kern1`)
    let mut all = fz_engine::bench::scenes();
    for (i, (label, location)) in fz_engine::bench::minibrot_scenes().into_iter().enumerate() {
        all.push(fz_engine::bench::Scene { key: ["kern0", "kern1"][i.min(1)], label, location, cpu: false });
    }
    for s in all.into_iter().filter(|s| keys.iter().any(|k| k == s.key)) {
        for stream in ["0", "1"] {
            // SAFETY: Test ohne weitere Threads, die die Umgebung lesen, außer der Engine (liest nur)
            unsafe { std::env::set_var("FZ_STREAM", stream) };
            e.set_settings(EngineSettings::default());
            e.warm_up(&s.location, Duration::from_secs(120));
            e.clear_caches();
            settle(&e);
            match view(&e, &s.location, w, h, Duration::from_secs(150)) {
                Some(t) => {
                    eprintln!(
                        "| {} | {} | {} | {:.0} | {:.0} (Tabelle {:.0}, Vorschau bei {:.0}, GPU {:.0} in {} Submits, max {:.1}) | {:.0} | {} | {} | {} |",
                        s.label,
                        if stream == "1" { "ja" } else { "nein" },
                        t.number_type,
                        t.reference_ms,
                        t.pixels_ms,
                        t.table_ms,
                        t.preview_ms,
                        t.gpu_ms,
                        t.submits,
                        t.max_submit_ms,
                        t.total_ms,
                        t.first_pixels_ms.map_or("–".into(), |v| format!("{v:.0}")),
                        t.interior.map_or("aus".to_string(), |f| format!("{:.1} %", 100.0 * f)),
                        t.reference
                    );
                }
                None => eprintln!("| {} | {stream} | Zeitgrenze |", s.label),
            }
        }
    }
    e.shutdown();
}

/// Betrags-BLA (P5 §2): jede Szene einmal (Innenerkennung automatisch, kalt). Vergleich ohne BLA in
/// einem eigenen Lauf mit `FZ_NUMTYPE=dfexp` bzw. `f32r` (die Leiter liest die Variable einmal je Prozess).
#[test]
#[ignore]
fn bla_scenes() {
    let Some(e) = engine(ComputePreference::Auto) else { return };
    let (w, h) = (1280, 720);
    let keys: Vec<String> = std::env::var("FZ_SCENES").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_else(|_| vec!["bs3e76".into(), "bs6e197".into()]);
    let limit = Duration::from_secs(std::env::var("FZ_LIMIT_S").ok().and_then(|v| v.parse().ok()).unwrap_or(120));
    eprintln!("| Szene | Lauf | Zahlentyp | Referenz ms | Pixel ms (Details) | Gesamt ms | erkannt | Referenz |");
    eprintln!("|---|---|---|---:|---|---:|---:|---|");
    let run = std::env::var("FZ_NUMTYPE").unwrap_or_else(|_| "Leiter".into());
    for s in fz_engine::bench::scenes().into_iter().filter(|s| keys.iter().any(|k| k == s.key)) {
        e.set_settings(EngineSettings::default());
        e.warm_up(&s.location, Duration::from_secs(120));
        e.clear_caches();
        settle(&e);
        match view(&e, &s.location, w, h, limit) {
            Some(t) => row(s.label, &run, &t),
            None => {
                eprintln!("| {} | {run} | Zeitgrenze {} s |", s.label, limit.as_secs());
                settle(&e);
            }
        }
    }
    e.shutdown();
}

/// P5-1: „Zum nächsten Minibrot“ an den Orten mit Periode ≥ 5·10⁶ (wie im Leistungstest).
#[test]
#[ignore]
fn minibrot_search_scenes() {
    let Some(e) = engine(ComputePreference::Auto) else { return };
    for (label, loc) in fz_engine::bench::minibrot_scenes() {
        eprintln!("| {label} | {} |", fz_engine::bench::minibrot_search(&e, &loc, 1280, 720));
    }
    e.shutdown();
}

/// Stripe (P5 §5): Kosten des Zusatzkanals – dieselbe Ansicht ohne und mit Stripe-Färbung (kalt).
#[test]
#[ignore]
fn stripe_scenes() {
    let Some(e) = engine(ComputePreference::Auto) else { return };
    let (w, h) = (1280, 720);
    let keys: Vec<String> = std::env::var("FZ_SCENES")
        .map(|s| s.split(',').map(str::to_string).collect())
        .unwrap_or_else(|_| ["m-flach", "s1e12", "m1e97", "m2e333", "bs1e20", "bs6e197"].map(str::to_string).to_vec());
    eprintln!("| Szene | Stripe | Zahlentyp | Referenz ms | Pixel ms (Details) | Gesamt ms | erkannt | Referenz |");
    eprintln!("|---|---|---|---:|---|---:|---:|---|");
    for s in fz_engine::bench::scenes().into_iter().filter(|s| keys.iter().any(|k| k == s.key)) {
        for stripe in [false, true] {
            let mut c = fz_color::Coloring::default();
            c.stripe.enabled = stripe;
            e.set_coloring(c);
            e.set_settings(EngineSettings::default());
            e.warm_up(&s.location, Duration::from_secs(120));
            // Stripe-Kernel übersetzen (warm_up kennt die Färbung nicht), dann kalt messen
            let _ = view(&e, &s.location, w, h, Duration::from_secs(120));
            e.clear_caches();
            settle(&e);
            match view(&e, &s.location, w, h, Duration::from_secs(120)) {
                Some(t) => row(s.label, if stripe { "ein" } else { "aus" }, &t),
                None => eprintln!("| {} | {stripe} | Zeitgrenze |", s.label),
            }
        }
    }
    e.shutdown();
}
