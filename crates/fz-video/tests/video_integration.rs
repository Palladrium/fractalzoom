//! Integration: kurze Zoomvideos mit der echten Engine (eigenes GPU-Gerät ohne Fenster).
//!
//! Lange Läufe sind mit `#[ignore]` markiert. Start (Release, damit die Zeiten stimmen):
//! `cargo test -p fz-video --release --test video_integration -- --ignored --nocapture --test-threads 1`
//!
//! Ausgabe in `%TEMP%\fz-video-test` (oder `FZ_VIDEO_TEST_OUT`). Beispielbilder aus den Videos werden mit
//! ffmpeg (falls installiert) als PNG daneben gelegt, damit man sie ansehen kann.

use std::path::{Path, PathBuf};
use std::time::Instant;

use fz_color::{Coloring, Transfer};
use fz_core::{FormulaId, Location};
use fz_engine::{Engine, EngineSettings, GpuContext};
use fz_video::{ColorMode, OutputKind, Quality, VideoJob, VideoOutput, VideoSettings};

fn engine() -> Option<Engine> {
    // Wie die App (HighPerformance): bevorzugt die dedizierte Karte, sonst die erste.
    let b = wgpu::Backends::VULKAN | wgpu::Backends::DX12;
    let filter = std::env::var("FZ_VIDEO_GPU").unwrap_or_default();
    let gpu = GpuContext::open_headless(b, &filter)
        .filter(|_| !filter.is_empty())
        .or_else(|| GpuContext::open_headless(b, "NVIDIA"))
        .or_else(|| GpuContext::open_headless(b, "Radeon RX"))
        .or_else(|| GpuContext::open_headless(b, ""))?;
    println!("GPU: {}", gpu.describe());
    let s = EngineSettings {
        cpu_threads: 4,
        ..EngineSettings::default()
    };
    Some(Engine::new(gpu, s))
}

/// Seepferdchental, Zoom 1e8.
fn target() -> Location {
    let mut l = Location::from_decimal(
        FormulaId::Mandelbrot,
        "-0.743643887037158704752191506114774",
        "0.131825904205311970493132056385139",
        8.0 / std::f64::consts::LOG10_2,
    )
    .unwrap();
    l.max_iter = 4000;
    l
}

fn out_dir() -> PathBuf {
    let d = std::env::var_os("FZ_VIDEO_TEST_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("fz-video-test"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn app_coloring() -> Coloring {
    // Wie die App beim ersten Start: logarithmische Verteilung
    Coloring {
        transfer: Transfer::Log,
        density: 1.0,
        ..Coloring::default()
    }
}

fn report(name: &str, o: &VideoOutput) {
    let t = &o.timings;
    let kf_mpx = t.keyframe_size.0 as f64 * t.keyframe_size.1 as f64 / 1e6;
    println!(
        "[{name}] {} Bilder, {} → {} ({:.2} MB), {}",
        o.frames,
        o.kind.name_de(),
        o.path.display(),
        o.bytes as f64 / 1e6,
        o.encoder
    );
    println!(
        "[{name}] gesamt {:.1} s | Farbvorschau {:.2} s | {} Schlüsselbilder {}×{}: Engine {:.1} s ({:.0} ms/Bild, {:.1} Mpx/s), gewartet {:.1} s | Färben+Mip {:.2} s ({:.0} ms/Bild) | Zusammensetzen {:.2} s ({:.1} ms/Bild, {:.0} Bilder/s) | Kodieren {:.2} s ({:.1} ms/Bild) | Encoder-Wartezeit {:.2} s",
        t.total_s,
        t.prepass_s,
        t.keyframes,
        t.keyframe_size.0,
        t.keyframe_size.1,
        t.keyframe_render_s,
        t.keyframe_render_s * 1000.0 / t.keyframes as f64,
        kf_mpx * t.keyframes as f64 / t.keyframe_render_s.max(1e-9),
        t.keyframe_wait_s,
        t.colorize_s,
        t.colorize_s * 1000.0 / t.keyframes as f64,
        t.assemble_s,
        t.assemble_s * 1000.0 / t.frames as f64,
        t.frames as f64 / t.assemble_s.max(1e-9),
        t.encode_s,
        t.encode_s * 1000.0 / t.frames as f64,
        t.send_wait_s
    );
    for w in &o.warnings {
        println!("[{name}] Hinweis: {w}");
    }
}

/// Einzelbilder mit ffmpeg herausziehen (zum Ansehen).
fn extract_frames(video: &Path, frames: &[u32], prefix: &str) {
    let Some(ff) = fz_video::find_ffmpeg() else {
        return;
    };
    for &n in frames {
        let out = video.with_file_name(format!("{prefix}_{n:04}.png"));
        let st = std::process::Command::new(&ff)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(video)
            .args(["-vf", &format!("select=eq(n\\,{n})"), "-frames:v", "1"])
            .arg(&out)
            .status();
        println!(
            "Bild {n}: {} ({:?})",
            out.display(),
            st.map(|s| s.success())
        );
    }
}

fn settings(path: PathBuf, kind: OutputKind) -> VideoSettings {
    let mut s = VideoSettings::new(target(), app_coloring(), path);
    s.width = 1280;
    s.height = 720;
    s.fps = 30;
    s.duration_s = 4.0;
    s.start_zoom_log2 = 0.0; // Zoom 1
    s.output = kind;
    s.quality = Quality::VeryGood;
    s.threads = 4;
    s
}

#[test]
#[ignore]
fn mp4_720p30_zoom_1_to_1e8_media_foundation() {
    let Some(eng) = engine() else {
        println!("keine GPU – übersprungen");
        return;
    };
    let dir = out_dir();
    let path = dir.join("zoom_720p30_mf.mp4");
    let s = settings(path.clone(), OutputKind::Mp4);
    let plan = s.validate().unwrap();
    assert_eq!(plan.keyframe_count(), 28);
    let t0 = Instant::now();
    let out = VideoJob::start(s).unwrap().run_to_end(&eng).unwrap();
    report("MP4 720p30 MF", &out);
    assert_eq!(
        out.kind,
        OutputKind::Mp4,
        "Rückfall auf PNG: {:?}",
        out.warnings
    );
    assert_eq!(out.path, path);
    assert!(out.bytes > 200_000, "MP4 zu klein: {} Byte", out.bytes);
    assert!(t0.elapsed().as_secs() < 240);
    #[cfg(windows)]
    {
        let info = fz_video::encode::mf::inspect_mp4(&path).unwrap();
        println!("Media Foundation liest: {info:?}");
        assert!(info.is_h264);
        assert_eq!((info.width, info.height), (1280, 720));
        assert_eq!(info.frames, 120);
        assert!((info.duration_s - 4.0).abs() < 0.1, "{}", info.duration_s);
    }
    if let Some(ff) = fz_video::find_ffmpeg() {
        let probe = fz_video::encode::ffprobe(&ff, &path);
        println!("ffprobe: {probe:?}");
        if let Some((codec, w, h, n)) = probe {
            assert_eq!(codec, "h264");
            assert_eq!((w, h, n), (1280, 720, 120));
        }
        extract_frames(&path, &[0, 40, 80, 119], "mf");
    }
    eng.shutdown();
}

#[test]
#[ignore]
fn png_sequence_and_ffmpeg_720p() {
    let Some(eng) = engine() else {
        println!("keine GPU – übersprungen");
        return;
    };
    let dir = out_dir();
    // PNG-Folge, 2 s, Farben wie in der Ansicht (zum Vergleich mit „Gleichmäßig“ im MP4-Test)
    let png_dir = dir.join("zoom_png");
    let _ = std::fs::remove_dir_all(&png_dir);
    let mut s = settings(png_dir.clone(), OutputKind::PngSequence);
    s.duration_s = 2.0;
    s.color_mode = ColorMode::AsView;
    let out = VideoJob::start(s).unwrap().run_to_end(&eng).unwrap();
    report("PNG 720p30", &out);
    assert_eq!(out.kind, OutputKind::PngSequence);
    let pngs = std::fs::read_dir(&png_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
        .count();
    assert_eq!(pngs, 60);
    assert!(png_dir.join("bild_00001.png").is_file() && png_dir.join("bild_00060.png").is_file());

    // ffmpeg (nur wenn installiert)
    if let Some(ff) = fz_video::find_ffmpeg() {
        let path = dir.join("zoom_720p30_ffmpeg.mp4");
        let mut s = settings(path.clone(), OutputKind::Ffmpeg);
        s.duration_s = 2.0;
        s.ffmpeg_exe = Some(ff.clone());
        let out = VideoJob::start(s).unwrap().run_to_end(&eng).unwrap();
        report("ffmpeg 720p30", &out);
        assert_eq!(out.kind, OutputKind::Ffmpeg);
        let probe = fz_video::encode::ffprobe(&ff, &path).expect("ffprobe");
        println!("ffprobe: {probe:?}");
        assert_eq!((probe.1, probe.2, probe.3), (1280, 720, 60));
    } else {
        println!("ffmpeg nicht installiert – Pipe-Weg übersprungen");
    }
    eng.shutdown();
}

/// K11: Schafft Media Foundation 4K60? Kurz und flach (Zoom 1 → 16), damit es schnell geht.
#[test]
#[ignore]
fn mp4_4k60_short() {
    let Some(eng) = engine() else {
        println!("keine GPU – übersprungen");
        return;
    };
    let dir = out_dir();
    let path = dir.join("zoom_4k60_mf.mp4");
    let mut loc = target();
    loc.zoom_log2 = 4.0;
    loc.max_iter = 1000;
    let mut s = VideoSettings::new(loc, app_coloring(), path.clone());
    s.width = 3840;
    s.height = 2160;
    s.fps = 60;
    s.duration_s = 1.0;
    s.start_zoom_log2 = 0.0;
    s.threads = 4;
    let out = VideoJob::start(s).unwrap().run_to_end(&eng).unwrap();
    report("MP4 4K60 MF", &out);
    assert_eq!(out.kind, OutputKind::Mp4, "{:?}", out.warnings);
    #[cfg(windows)]
    {
        let info = fz_video::encode::mf::inspect_mp4(&path).unwrap();
        println!("Media Foundation liest: {info:?}");
        assert_eq!((info.width, info.height, info.frames), (3840, 2160, 60));
    }
    extract_frames(&path, &[30], "mf4k");
    eng.shutdown();
}

/// Diagnose: das Ziel direkt über die Engine (ohne Video), um Engine- von Video-Fehlern zu trennen.
#[test]
#[ignore]
fn engine_target_frame_for_comparison() {
    let Some(eng) = engine() else { return };
    let dir = out_dir();
    for (name, w, h, raw) in [
        ("engine_ziel_720p.png", 1280u32, 720u32, false),
        ("engine_ziel_1440p_raw.png", 2560, 1440, true),
    ] {
        let mut loc = target();
        loc.ensure_precision(h);
        let job = fz_engine::ImageJob {
            location: loc,
            coloring: app_coloring(),
            width: w,
            height: h,
            supersample: 1,
            format: fz_engine::ImageFormat::Rgba8,
            priority: fz_engine::JobPriority::Background,
            want_raw: raw,
        };
        let hd = eng.submit_image(job);
        let res = loop {
            match hd.events.recv().unwrap() {
                fz_engine::JobEvent::Finished(r) => break r,
                fz_engine::JobEvent::Failed(e) => panic!("{e}"),
                fz_engine::JobEvent::Cancelled => panic!("abgebrochen"),
                _ => {}
            }
        };
        println!("{name}: {} ms, {}", res.render_ms, res.backend);
        let rgba = res.rgba8.unwrap();
        let f = std::fs::File::create(dir.join(name)).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&rgba).unwrap();
    }
    eng.shutdown();
}

/// Diagnose: Rohdaten (`want_raw`) des Ziels selbst färben und mit dem Engine-Farbbild vergleichen.
#[test]
#[ignore]
fn engine_raw_matches_engine_rgba() {
    let Some(eng) = engine() else { return };
    let dir = out_dir();
    for zl in [18.0, 22.0, 24.0, 26.575424759098897] {
        let (w, h) = (2560u32, 1440u32);
        let mut loc = target();
        loc.zoom_log2 = zl;
        loc.ensure_precision(h);
        let job = fz_engine::ImageJob {
            location: loc,
            coloring: app_coloring(),
            width: w,
            height: h,
            supersample: 1,
            format: fz_engine::ImageFormat::Rgba8,
            priority: fz_engine::JobPriority::Background,
            want_raw: true,
        };
        let hd = eng.submit_image(job);
        let res = loop {
            match hd.events.recv().unwrap() {
                fz_engine::JobEvent::Finished(r) => break r,
                fz_engine::JobEvent::Failed(e) => panic!("{e}"),
                fz_engine::JobEvent::Cancelled => panic!("abgebrochen"),
                _ => {}
            }
        };
        let raw = res.raw.as_ref().unwrap();
        let own = fz_color::colorize(raw, &app_coloring());
        let eng_rgba = res.rgba8.as_ref().unwrap();
        let diff = own
            .iter()
            .zip(eng_rgba)
            .filter(|(a, b)| (**a as i32 - **b as i32).abs() > 8)
            .count();
        println!(
            "Zoom 2^{zl}: {} ms, {} – {} von {} Kanälen weichen > 8 ab",
            res.render_ms,
            res.backend,
            diff,
            own.len()
        );
        let f =
            std::fs::File::create(dir.join(format!("raw_selbst_gefaerbt_{zl:.0}.png"))).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&own).unwrap();
    }
    eng.shutdown();
}

fn run_job(eng: &Engine, zl: f64, w: u32, h: u32) -> Vec<u8> {
    let mut loc = target();
    loc.zoom_log2 = zl;
    loc.ensure_precision(h);
    let hd = eng.submit_image(fz_engine::ImageJob {
        location: loc,
        coloring: app_coloring(),
        width: w,
        height: h,
        supersample: 1,
        format: fz_engine::ImageFormat::Rgba8,
        priority: fz_engine::JobPriority::Background,
        want_raw: true,
    });
    loop {
        match hd.events.recv().unwrap() {
            fz_engine::JobEvent::Finished(r) => return r.rgba8.unwrap(),
            fz_engine::JobEvent::Failed(e) => panic!("{e}"),
            fz_engine::JobEvent::Cancelled => panic!("abgebrochen"),
            _ => {}
        }
    }
}

fn differs(a: &[u8], b: &[u8]) -> f64 {
    a.iter()
        .zip(b)
        .filter(|(x, y)| (**x as i32 - **y as i32).abs() > 24)
        .count() as f64
        / a.len() as f64
}

/// Diagnose (Engine-Fehler 2026-12-04): Erst flache, dann tiefere Aufträge an derselben Mitte (wie beim
/// Hineinzoomen) liefern ein fehlerhaftes tiefes Bild (F, G ≈ 50 % abweichend); beginnt man mit dem tiefsten
/// (E), stimmt alles. `fz-video` rechnet die Farbvorschau deshalb tief → flach.
#[test]
#[ignore]
fn engine_shallow_to_deep_sequence() {
    let z = 26.575424759098897;
    let (w, h) = (2560u32, 1440u32);
    let ks: Vec<f64> = (0..28).map(|j| z - (27 - j) as f64).collect();
    let fresh = |f: &dyn Fn(&Engine)| {
        let eng = engine().unwrap();
        f(&eng);
        let r = run_job(&eng, z, w, h);
        eng.shutdown();
        r
    };
    let base = fresh(&|_| {});
    println!(
        "N (zweimal frisch): {:.1} %",
        differs(&fresh(&|_| {}), &base) * 100.0
    );
    println!(
        "F (Schlüsselbilder 0–26 der Reihe nach, ohne Vorschau): {:.1} %",
        differs(
            &fresh(&|e| {
                for k in &ks[..27] {
                    let _ = run_job(e, *k, w, h);
                }
            }),
            &base
        ) * 100.0
    );
    println!(
        "E (Vorschau tief→flach, dann 0–26): {:.1} %",
        differs(
            &fresh(&|e| {
                for k in ks.iter().rev() {
                    let _ = run_job(e, *k, 256, 144);
                }
                for k in &ks[..27] {
                    let _ = run_job(e, *k, w, h);
                }
            }),
            &base
        ) * 100.0
    );
    println!(
        "G (nur Vorschau flach→tief): {:.1} %",
        differs(
            &fresh(&|e| {
                for k in &ks {
                    let _ = run_job(e, *k, 256, 144);
                }
            }),
            &base
        ) * 100.0
    );
    println!(
        "H (nur Übersicht 256×144 bei Zoom 2^-0.42): {:.1} %",
        differs(
            &fresh(&|e| {
                let _ = run_job(e, ks[0], 256, 144);
            }),
            &base
        ) * 100.0
    );
    println!(
        "I (Übersicht 2560×1440 bei Zoom 2^-0.42): {:.1} %",
        differs(
            &fresh(&|e| {
                let _ = run_job(e, ks[0], w, h);
            }),
            &base
        ) * 100.0
    );
}
