//! Messungen zum Video-Paket V2 (`docs/messungen/v2-video-qa.md`): Ring-Schlüsselbilder (P5-4),
//! Färbung je Videobild auf der GPU (Farbanimation), ruhiges Leuchten (faerbung-v2.md O2).
//! Mit der echten Engine (eigenes GPU-Gerät ohne Fenster); alle Läufe `#[ignore]`, je unter 2 min:
//!
//! `cargo test -p fz-video --release --test video_v2 -- --ignored --nocapture --test-threads 1`
//!
//! Ausgabe in `%TEMP%\fz-video2-test` (oder `FZ_VIDEO_TEST_OUT`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fz_color::{Coloring, Transfer, presets};
use fz_core::types::RawImage;
use fz_core::{FormulaId, Location};
use fz_engine::{Engine, EngineSettings, GpuContext, ImageJobOptions, JobEvent};
use fz_video::assemble::{Keyframe, Tables, compose};
use fz_video::colors::VideoColors;
use fz_video::ring::Ring;
use fz_video::{ColorMode, OutputKind, Quality, VideoJob, VideoOutput, VideoSettings};

fn engine() -> Option<Engine> {
    let b = wgpu::Backends::VULKAN | wgpu::Backends::DX12;
    let gpu = GpuContext::open_headless(b, "NVIDIA")
        .or_else(|| GpuContext::open_headless(b, "Radeon RX"))
        .or_else(|| GpuContext::open_headless(b, ""))?;
    println!("GPU: {}", gpu.describe());
    Some(Engine::new(gpu, EngineSettings::default()))
}

fn out_dir() -> PathBuf {
    let d = std::env::var_os("FZ_VIDEO_TEST_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("fz-video2-test"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

const RE97: &str = "-0.743643887037150779177337127648807378400682722189270727083180571481311637633691158306005104565326922943558";
const IM97: &str = "0.131825904205329750198853866111489757036538835279774556788926785293774963965434781170297142590181758088784";
const RE333: &str = "-0.743643887037150779177337127648807378400682722189270727083180571481311637601608602787202426003870010121588029051345947499450031845000899457906394567884076842956757859926814838953625486477522128042406676823423348026420920984396781818481189553937873769482208042374501613996295812863993285492663075725146156879006310457792506687851810533557551523";
const IM333: &str = "0.131825904205329750198853866111489757036538835279774556788926785293774963888421953953468781747997371620970879473687088697830041878273338207936966606357118010311459962976341260504749206677570119838214014982418860100570099014314605202901638648917262372396969122892486862211062587529165319176404296456594473556849943530118979430753463324364515753";

/// 10⁹⁷ (Ort der P1-Prüfung `v2-hintergrund.json`), 1 Mio. Iterationen.
fn loc_1e97() -> Location {
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, RE97, IM97, 322.2).unwrap();
    l.max_iter = 1_000_000;
    l
}

/// ≈ 10³⁰⁰: Mitte des Orts 10³³³ (`engine.json`) bei Zoom 2⁹⁹⁷, 2 Mio. Iterationen.
fn loc_1e300() -> Location {
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, RE333, IM333, 997.0).unwrap();
    l.max_iter = 2_000_000;
    l
}

/// Seepferdchental (wie `video_integration.rs`), Zoom 10⁸, 4000 Iterationen.
fn seahorse(zoom_log2: f64) -> Location {
    let mut l = Location::from_decimal(
        FormulaId::Mandelbrot,
        "-0.743643887037158704752191506114774",
        "0.131825904205311970493132056385139",
        zoom_log2,
    )
    .unwrap();
    l.max_iter = 4000;
    l
}

fn app_coloring() -> Coloring {
    Coloring {
        transfer: Transfer::Log,
        density: 1.0,
        ..Coloring::default()
    }
}

/// Video mit der Engine (der Video-Thread reicht selbst ein, GPU-Färbung je Videobild möglich).
fn run(eng: &Engine, s: VideoSettings) -> VideoOutput {
    let mut job = VideoJob::start_with_engine(s, eng.submitter()).unwrap();
    let t0 = Instant::now();
    loop {
        if let Some(r) = job.take_result() {
            return r.unwrap();
        }
        assert!(t0.elapsed() < Duration::from_secs(600), "Zeitüberschreitung");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Alle Bilder einer PNG-Folge (RGB8) in Abspielreihenfolge.
fn read_frames(dir: &Path) -> Vec<Vec<u8>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|p| {
            let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).unwrap()));
            let mut r = d.read_info().unwrap();
            let mut buf = vec![0u8; r.output_buffer_size().unwrap()];
            let info = r.next_frame(&mut buf).unwrap();
            buf.truncate(info.buffer_size());
            buf
        })
        .collect()
}

/// Vergleich zweier Videos (gleiche Fahrt): Anteil gleicher Pixel, PSNR und abweichende Pixel
/// außerhalb der gefüllten Zwischenringe des inneren Bilds (müssen 0 sein).
fn compare_videos(s: &VideoSettings, a: &[Vec<u8>], b: &[Vec<u8>]) -> (f64, f64, usize) {
    let plan = s.plan().unwrap();
    let k = plan.keyframe_count();
    let (kw, kh) = s.keyframe_size();
    let (w, h) = (s.width, s.height);
    let hole = Ring::new(kw, kh, 1, false).unwrap().rects[0];
    let (mut se, mut n, mut same, mut outside) = (0.0f64, 0usize, 0usize, 0usize);
    for (i, (fa, fb)) in a.iter().zip(b).enumerate() {
        let play = if s.reverse { plan.frames - 1 - i as u32 } else { i as u32 };
        let (j, f) = plan.segment(plan.frame_zoom(play));
        let allowed = (j + 2 < k).then(|| {
            let r_i = 2.0 * kh as f64 / h as f64 * (-f).exp2();
            let vx = |x: u32| w as f64 / 2.0 + (x as f64 - kw as f64 / 2.0) / r_i;
            let vy = |y: u32| h as f64 / 2.0 + (y as f64 - kh as f64 / 2.0) / r_i;
            (vx(hole[0]) - 3.0, vx(hole[1]) + 3.0, vy(hole[2]) - 3.0, vy(hole[3]) + 3.0)
        });
        let ch = fa.len() / (w * h) as usize;
        for (p, (ca, cb)) in fa.chunks(ch).zip(fb.chunks(ch)).enumerate() {
            let d: f64 = (0..3).map(|c| (ca[c] as f64 - cb[c] as f64).powi(2)).sum();
            se += d;
            n += 1;
            if d == 0.0 {
                same += 1;
                continue;
            }
            let (x, y) = ((p as u32 % w) as f64 + 0.5, (p as u32 / w) as f64 + 0.5);
            if !allowed.is_some_and(|(x0, x1, y0, y1)| x >= x0 && x <= x1 && y >= y0 && y <= y1) {
                outside += 1;
            }
        }
    }
    let psnr = 10.0 * (255.0f64 * 255.0 / (se / (3 * n) as f64).max(1e-12)).log10();
    (same as f64 / n as f64, psnr, outside)
}

fn ring_settings(loc: &Location, w: u32, h: u32, dir: PathBuf, ring: bool, reverse: bool) -> VideoSettings {
    let octaves = if h >= 1080 { 5.0 } else { 8.0 };
    let mut s = VideoSettings::new(loc.clone(), app_coloring(), dir);
    s.width = w;
    s.height = h;
    s.fps = 30;
    s.duration_s = 2.0;
    s.start_zoom_log2 = loc.zoom_log2 - octaves;
    s.output = OutputKind::PngSequence;
    s.quality = Quality::Good;
    s.ring_keyframes = ring;
    // Ringe auch unterhalb der Automatik-Grenze erzwingen (Messung)
    s.ring_levels = ring.then_some(2);
    s.reverse = reverse;
    s
}

/// Ring-Schlüsselbilder: Rechenzeit der Schlüsselbilder mit und ohne Ring (je zweimal, abwechselnd,
/// nach einem Aufwärmlauf für Referenz und Kernel), Vergleich der Videobilder.
fn ring_savings(w: u32, h: u32) {
    let Some(eng) = engine() else {
        println!("keine GPU – übersprungen");
        return;
    };
    let base = out_dir();
    for (name, loc) in [("1e97", loc_1e97()), ("1e300", loc_1e300())] {
        let dirs: &[bool] = if h >= 1080 { &[false] } else { &[false, true] };
        for &reverse in dirs {
            let dir_of = |ring: bool| base.join(format!("video2-ring-{name}-{h}p-{}-{}", if ring { "an" } else { "aus" }, if reverse { "rueck" } else { "vor" }));
            let t0 = Instant::now();
            if !reverse {
                // Aufwärmen: Referenz, BLA-Tabellen, Kernel
                let _ = run(&eng, ring_settings(&loc, w, h, dir_of(true), true, reverse));
                println!("[{name} {h}p] Aufwärmen {:.1} s", t0.elapsed().as_secs_f64());
            }
            let mut times: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
            let mut totals: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
            let reps = if reverse { 1 } else { 2 };
            for _ in 0..reps {
                for ring in [false, true] {
                    let _ = std::fs::remove_dir_all(dir_of(ring));
                    let o = run(&eng, ring_settings(&loc, w, h, dir_of(ring), ring, reverse));
                    times[ring as usize].push(o.timings.keyframe_render_s);
                    // Nach der Farbvorschau: Schlüsselbilder + Videobilder (die Engine-Zeit je Auftrag enthält
                    // die Wartezeit in der Warteschlange und taugt nicht zum Vergleich)
                    totals[ring as usize].push(o.timings.total_s - o.timings.prepass_s);
                    if ring {
                        println!(
                            "[{name} {h}p] Ring: {} Zwischenringe, {:.1} % weniger Pixel je Schlüsselbild (Mittel), {} Schlüsselbilder {}×{}",
                            o.timings.ring_levels,
                            o.timings.ring_saved * 100.0,
                            o.timings.keyframes,
                            o.timings.keyframe_size.0,
                            o.timings.keyframe_size.1
                        );
                    }
                }
            }
            let s = ring_settings(&loc, w, h, PathBuf::new(), true, reverse);
            let fa = read_frames(&dir_of(false));
            let fb = read_frames(&dir_of(true));
            let (same, psnr, outside) = compare_videos(&s, &fa, &fb);
            let best = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
            let (t_off, t_on) = (best(&times[0]), best(&times[1]));
            println!(
                "[{name} {h}p {}] Engine-Auftragszeit der Schlüsselbilder (mit Warteschlange): ohne Ring {:?} s, mit Ring {:?} s → bestes {:.2} → {:.2} s ({:+.1} %); nach der Farbvorschau (Schlüsselbilder + Videobilder) {:?} → {:?} s, bestes {:+.1} %",
                if reverse { "rückwärts" } else { "vorwärts" },
                times[0].iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(),
                times[1].iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(),
                t_off,
                t_on,
                (t_on / t_off - 1.0) * 100.0,
                totals[0].iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>(),
                totals[1].iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>(),
                (best(&totals[1]) / best(&totals[0]) - 1.0) * 100.0,
            );
            println!(
                "[{name} {h}p] Videobilder: {:.2} % der Pixel bitgleich, PSNR {psnr:.1} dB, abweichend außerhalb der Zwischenringe: {outside}",
                same * 100.0
            );
            assert_eq!(outside, 0, "Abweichung außerhalb der Zwischenringe");
        }
    }
    eng.shutdown();
}

#[test]
#[ignore]
fn ring_savings_240p() {
    ring_savings(426, 240);
}

#[test]
#[ignore]
fn ring_savings_480p() {
    ring_savings(854, 480);
}

/// 1080p (Schlüsselbilder 3840 × 2160: Ringe automatisch an), 5 Verdopplungen, nur vorwärts.
#[test]
#[ignore]
fn ring_savings_1080p() {
    ring_savings(1920, 1080);
}

/// Farbanimation: Färben je Videobild auf GPU und CPU (neu: nur sichtbarer Ausschnitt des äußeren
/// Bilds) gegen das alte Verfahren (P1: zwei ganze Schlüsselbilder je Videobild auf der CPU).
#[test]
#[ignore]
fn color_animation_speed_720p() {
    let Some(eng) = engine() else {
        println!("keine GPU – übersprungen");
        return;
    };
    let base = out_dir();
    let mk = |gpu: bool, anim: bool| {
        let mut s = VideoSettings::new(seahorse(26.575), app_coloring(), base.join("video2-anim.mp4"));
        s.width = 1280;
        s.height = 720;
        s.fps = 30;
        s.duration_s = 4.0;
        s.output = OutputKind::Mp4;
        s.color_animation = anim.then_some(0.25);
        s.gpu_color = gpu;
        s
    };
    let _ = run(&eng, mk(true, false)); // Aufwärmen
    for (label, gpu, anim) in [("ruhig", true, false), ("Animation GPU", true, true), ("Animation CPU", false, true)] {
        let o = run(&eng, mk(gpu, anim));
        let t = &o.timings;
        println!(
            "[720p {label}] gesamt {:.1} s, {} Bilder; Färben je Videobild {:.2} s = {:.1} ms/Bild ({}); Zusammensetzen {:.1} ms/Bild",
            t.total_s,
            t.frames,
            t.frame_color_s,
            t.frame_color_s * 1000.0 / t.frames as f64,
            if t.frame_color_backend.is_empty() { "–" } else { t.frame_color_backend.as_str() },
            t.assemble_s * 1000.0 / t.frames as f64
        );
    }
    // Altes Verfahren (P1): je Videobild zwei ganze Schlüsselbilder 2560 × 1440 färben + Mip-Stufen
    let raws: Vec<RawImage> = [24.575, 25.575].iter().map(|&z| raw_job(&eng, &seahorse(z), 2560, 1440)).collect();
    let vc = VideoColors::new(&raws, &app_coloring(), ColorMode::Uniform, 2.0);
    let tables = Tables::default();
    let pool = rayon::ThreadPoolBuilder::new().build().unwrap();
    let t0 = Instant::now();
    let n = 6;
    for i in 0..n {
        pool.install(|| {
            for r in &raws {
                let rgba = vc.colorize_offset(r, None, 0.1 * i as f32);
                let _ = Keyframe::new(0, 0.0, 2560, 1440, rgba, &tables);
            }
        });
    }
    println!(
        "[720p Animation, altes Verfahren P1] Färben zweier ganzer Schlüsselbilder: {:.1} ms/Bild",
        t0.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
    // Neu auf der CPU (ohne GPU): äußeres Bild nur im sichtbaren Ausschnitt ohne die verdeckte Mitte,
    // inneres ganz; Mittel über f = 0, 0,25, 0,5, 0,75 (alles in diesem Pool, nacheinander)
    let skip = Ring::new(2560, 1440, 1, false).map(|r| r.rects[0]);
    let t0 = Instant::now();
    let fs = [0.0, 0.25, 0.5, 0.75];
    for (i, &f) in fs.iter().enumerate() {
        let crop = fz_video::assemble::outer_crop(2560, 1440, 1280, 720, f);
        let c = vc.frame_coloring(2.0, 0.1 * i as f32);
        pool.install(|| {
            let o = vc.colorize_crop(&raws[0], None, &c, crop, skip);
            let _ = Keyframe::cropped(0, 0.0, (2560, 1440), crop[2], crop[3], o, &tables);
            let inner = vc.colorize_crop(&raws[1], None, &c, [0, 0, 2560, 1440], None);
            let _ = Keyframe::new(1, 1.0, 2560, 1440, inner, &tables);
        });
    }
    println!(
        "[720p Animation, neu auf der CPU] Ausschnitt außen + inneres Bild: {:.1} ms/Bild",
        t0.elapsed().as_secs_f64() * 1000.0 / fs.len() as f64
    );
    eng.shutdown();
}

/// Rohdaten eines Orts (`raw_only`).
fn raw_job(eng: &Engine, loc: &Location, w: u32, h: u32) -> RawImage {
    let mut loc = loc.clone();
    loc.ensure_precision(h);
    let hd = eng.submit_image_ext(
        fz_engine::ImageJob {
            location: loc,
            // mit Distanzschätzung (Kanten, Leuchten), wie ein Video mit solcher Färbung
            coloring: Coloring { edge_width: 1.0, ..app_coloring() },
            width: w,
            height: h,
            supersample: 1,
            format: fz_engine::ImageFormat::Rgba8,
            priority: fz_engine::JobPriority::Background,
            want_raw: true,
        },
        ImageJobOptions {
            raw_only: true,
            ..Default::default()
        },
    );
    loop {
        match hd.events.recv().unwrap() {
            JobEvent::Finished(r) => return r.raw.unwrap(),
            JobEvent::Failed(e) => panic!("{e}"),
            JobEvent::Cancelled => panic!("abgebrochen"),
            _ => {}
        }
    }
}

/// Helligkeitssprung zweier Bilder in Blöcken 8×8 (lineares Licht → sRGB, wie P8 `--videoruhe`):
/// Mittel und 95 %.
fn block_jump(a: &[u8], b: &[u8], w: u32, h: u32) -> (f64, f64) {
    let lin = |v: u8| fz_color::srgb_to_linear(v) as f64;
    let bl = |img: &[u8], x0: u32, y0: u32| -> f64 {
        let mut s = 0.0;
        for y in 0..8 {
            for x in 0..8 {
                let i = (((y0 + y) * w + x0 + x) * 4) as usize;
                s += 0.2126 * lin(img[i]) + 0.7152 * lin(img[i + 1]) + 0.0722 * lin(img[i + 2]);
            }
        }
        fz_color::linear_to_srgb((s / 64.0) as f32) as f64
    };
    let mut d = Vec::new();
    for by in 0..h / 8 {
        for bx in 0..w / 8 {
            d.push((bl(a, bx * 8, by * 8) - bl(b, bx * 8, by * 8)).abs());
        }
    }
    d.sort_by(|x, y| x.total_cmp(y));
    let n = d.len() as f64;
    (d.iter().sum::<f64>() / n, d[(n * 0.95) as usize])
}

/// Ruhiges Leuchten (faerbung-v2.md O2): dasselbe Videobild (gleicher Zoom) einmal kurz vor dem
/// Schlüsselbildwechsel (Schlüsselbilder j, j+1 bei f → 1) und einmal danach (j+1, j+2 bei f = 0).
/// Bisher: jedes Schlüsselbild einmal mit Maßstab 2 gefärbt; neu: je Videobild im Maßstab des
/// Schlüsselbilds. Der Unterschied ist der sichtbare Sprung („Pumpen“). Seepferdchental 2^33,2
/// wie P8.
#[test]
#[ignore]
fn calm_glow_at_keyframe_switch() {
    let Some(eng) = engine() else {
        println!("keine GPU – übersprungen");
        return;
    };
    let (w, h) = (1280u32, 720u32);
    let (kw, kh) = (2 * w, 2 * h);
    let z = 33.2;
    let raws: Vec<RawImage> = (0..3).map(|j| raw_job(&eng, &seahorse(z + j as f64), kw, kh)).collect();
    let tables = Tables::default();
    let kupfer = presets::looks().into_iter().find(|l| l.key == "kupfer-relief").unwrap().coloring;
    let mut cases: Vec<(String, Coloring)> = vec![(
        "Kupfer ohne Relief (Grundlinie)".into(),
        Coloring {
            relief: fz_color::Relief::default(),
            ..kupfer.clone()
        },
    )];
    cases.push(("Kupfer-Relief (Ausgleich 1)".into(), kupfer.clone()));
    cases.push((
        "Kupfer-Relief Ausgleich 0".into(),
        Coloring {
            relief: fz_color::Relief {
                balance: 0.0,
                ..kupfer.relief.clone()
            },
            ..kupfer.clone()
        },
    ));
    for key in ["neon-filament", "hoehenlinien"] {
        let l = presets::looks().into_iter().find(|l| l.key == key).unwrap();
        cases.push((l.name.to_string(), l.coloring));
    }
    cases.push((
        "Kantenbetonung 1,5 px".into(),
        Coloring {
            edge_width: 1.5,
            ..app_coloring()
        },
    ));
    let eps = 1e-6;
    for (name, c) in cases {
        let c = Coloring {
            transfer: Transfer::Log,
            ..c
        };
        let vc = VideoColors::new(&raws, &c, ColorMode::AsView, 2.0);
        let kf = |j: usize, scale: f32| -> Keyframe {
            let fc = vc.frame_coloring(scale, c.offset);
            let rgba = vc.colorize_crop(&raws[j], None, &fc, [0, 0, kw, kh], None);
            Keyframe::new(j, z + j as f64, kw, kh, rgba, &tables)
        };
        let frame = |o: &Keyframe, i: &Keyframe, f: f64| {
            let mut out = vec![0u8; (w * h * 4) as usize];
            compose(o, Some(i), f, w, h, &mut out, &tables);
            out
        };
        // Bisher: Maßstab 2 für jedes Schlüsselbild
        let (a0, a1, a2) = (kf(0, 2.0), kf(1, 2.0), kf(2, 2.0));
        let before = frame(&a0, &a1, 1.0 - eps);
        let after = frame(&a1, &a2, 0.0);
        let (m_old, p_old) = block_jump(&before, &after, w, h);
        // Neu: im Maßstab des Videobilds (außen r = 2·2^−f, innen 2r)
        let r = 2.0 * (-(1.0 - eps)).exp2();
        let before = frame(&kf(0, r as f32), &kf(1, (2.0 * r) as f32), 1.0 - eps);
        let after = frame(&kf(1, 2.0), &kf(2, 4.0), 0.0);
        let (m_new, p_new) = block_jump(&before, &after, w, h);
        println!(
            "{name:34}: Sprung am Schlüsselbildwechsel, Blöcke 8×8 Mittel / 95 %: bisher {m_old:5.2} / {p_old:5.1}, je Videobild {m_new:5.2} / {p_new:5.1}"
        );
    }
    eng.shutdown();
}

/// Engine allein: ein Schlüsselbild ganz bzw. als Ring (Rechenrechtecke), nacheinander, je dreimal.
#[test]
#[ignore]
fn ring_engine_microbench() {
    let Some(eng) = engine() else {
        println!("keine GPU – übersprungen");
        return;
    };
    // FZ_BENCH_CPU=1: Engine rechnet nur auf der CPU
    if std::env::var_os("FZ_BENCH_CPU").is_some() {
        eng.set_settings(EngineSettings { compute: fz_engine::ComputePreference::CpuOnly, ..EngineSettings::default() });
    }
    for (name, loc, iters) in [("1e97", loc_1e97(), 200_000u64), ("1e300", loc_1e300(), 400_000)] {
        let sizes: Vec<(u32, u32)> = std::env::var("FZ_BENCH_SIZES").ok().map(|v| v.split(',').map(|s| { let mut p = s.split('x'); (p.next().unwrap().parse().unwrap(), p.next().unwrap().parse().unwrap()) }).collect()).unwrap_or(vec![(852, 480), (1708, 960)]);
        for &(w, h) in &sizes {
            let ring = Ring::new(w, h, 2, false).unwrap();
            for dz in [-3.0, -1.0] {
                let mut l = loc.clone();
                l.zoom_log2 += dz;
                l.max_iter = iters;
                l.ensure_precision(h);
                let job = fz_engine::ImageJob {
                    location: l,
                    coloring: app_coloring(),
                    width: w,
                    height: h,
                    supersample: 1,
                    format: fz_engine::ImageFormat::Rgba8,
                    priority: fz_engine::JobPriority::Background,
                    want_raw: true,
                };
                let go = |rects: Option<Vec<[u32; 4]>>| -> f64 {
                    let hd = eng.submit_image_ext(job.clone(), ImageJobOptions { raw_only: true, compute_rects: rects, ..Default::default() });
                    loop {
                        match hd.events.recv().unwrap() {
                            JobEvent::Finished(r) => return r.render_ms as f64,
                            JobEvent::Failed(e) => panic!("{e}"),
                            JobEvent::Cancelled => panic!("abgebrochen"),
                            _ => {}
                        }
                    }
                };
                let _ = go(None);
                let mut full = Vec::new();
                let mut rr = Vec::new();
                for _ in 0..3 {
                    full.push(go(None));
                    rr.push(go(Some(ring.compute_rects())));
                }
                println!(
                    "[{name} {w}×{h} Zoom {dz:+}] ganz {full:.0?} ms, Ring {rr:.0?} ms ({:.1} % der Pixel)",
                    ring.computed_fraction() * 100.0
                );
            }
        }
    }
    eng.shutdown();
}
