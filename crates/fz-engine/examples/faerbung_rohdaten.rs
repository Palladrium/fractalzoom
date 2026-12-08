//! Rohdaten für die Färbe-Vergleichsbilder (P8, `docs/entwurf/faerbung-v2.md`): rechnet einige
//! Szenen mit der echten Engine (GPU) und schreibt sie als Rohbild-Dateien (`*.fzraw`).
//! Gefärbt wird danach ohne Neuberechnung mit `cargo run -p fz-color --example faerbung_v2`.
//!
//! `cargo run -p fz-engine --release --example faerbung_rohdaten -- <Ordner> [Breite Höhe Faktor]`
//!
//! Dateiformat: `FZRAW001`, Breite, Höhe, Supersampling-Faktor (je u32, little endian), danach die
//! Pixel (`n`, `frac`, `de`, `flags`, je 4 Byte little endian).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fz_color::Coloring;
use fz_core::{FormulaId, Location, RawImage};
use fz_engine::{
    Engine, EngineSettings, GpuContext, ImageFormat, ImageJob, ImageJobOptions, JobEvent,
    JobPriority, MinibrotEvent,
};

fn save(path: &Path, raw: &RawImage, ss: u32) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).expect("Datei anlegen"));
    f.write_all(b"FZRAW001").unwrap();
    for v in [raw.width, raw.height, ss] {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    for p in &raw.pixels {
        f.write_all(&p.n.to_le_bytes()).unwrap();
        f.write_all(&p.frac.to_le_bytes()).unwrap();
        f.write_all(&p.de.to_le_bytes()).unwrap();
        f.write_all(&p.flags.to_le_bytes()).unwrap();
    }
}

fn render(e: &Engine, loc: &Location, w: u32, h: u32, de: bool) -> RawImage {
    // Distanzschätzung rechnet die Engine nur mit Kantenbetonung > 0 (jobs.rs)
    let coloring = Coloring {
        edge_width: if de { 1.0 } else { 0.0 },
        ..Coloring::default()
    };
    let job = ImageJob {
        location: loc.clone(),
        coloring,
        width: w,
        height: h,
        supersample: 1,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Background,
        want_raw: true,
    };
    let hd = e.submit_image_ext(
        job,
        ImageJobOptions {
            raw_only: true,
            color_stats: None,
            compute_rects: None,
        },
    );
    loop {
        match hd
            .events
            .recv_timeout(Duration::from_secs(600))
            .expect("Zeitüberschreitung")
        {
            JobEvent::Finished(r) => return r.raw.expect("Rohdaten"),
            JobEvent::Failed(m) => panic!("Bildauftrag fehlgeschlagen: {m}"),
            JobEvent::Cancelled => panic!("abgebrochen"),
            JobEvent::Progress(_) => {}
        }
    }
}

fn minibrot(e: &Engine, loc: &Location) -> Option<Location> {
    let hd = e.find_minibrot(loc.clone(), 1280, 720);
    loop {
        match hd.events.recv_timeout(Duration::from_secs(300)).ok()? {
            MinibrotEvent::Found(t) => {
                println!(
                    "  Minibrot: Periode {}, Zoom 2^{:.1}",
                    t.period, t.location.zoom_log2
                );
                return Some(t.location);
            }
            MinibrotEvent::Failed(m) => {
                println!("  kein Minibrot: {m}");
                return None;
            }
            MinibrotEvent::Cancelled => return None,
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(
        args.get(1)
            .cloned()
            .unwrap_or_else(|| "faerbung-rohdaten".into()),
    );
    let w: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1280);
    let h: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(720);
    let ss: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(2);
    std::fs::create_dir_all(&dir).unwrap();
    let b = wgpu::Backends::VULKAN | wgpu::Backends::DX12;
    let gpu = GpuContext::open_headless(b, "NVIDIA")
        .or_else(|| GpuContext::open_headless(b, ""))
        .expect("keine GPU");
    println!("GPU: {}", gpu.describe());
    let e = Engine::new(gpu, EngineSettings::default());

    let wiki = (
        "-0.743643887037158704752191506114774",
        "0.131825904205311970493132056385139",
    );
    let mk = |f: FormulaId, re: &str, im: &str, z: f64, it: u64| {
        let mut l = Location::from_decimal(f, re, im, z).unwrap();
        l.max_iter = it;
        l
    };
    let mut scenes: Vec<(&str, Location, bool)> = vec![
        (
            "seepferdchen_e10",
            mk(FormulaId::Mandelbrot, wiki.0, wiki.1, 33.2, 20_000),
            true,
        ),
        (
            "doppelspirale",
            mk(
                FormulaId::Mandelbrot,
                "-0.77568377",
                "0.13646737",
                11.0,
                6_000,
            ),
            true,
        ),
        (
            "seepferdchen_e25",
            mk(FormulaId::Mandelbrot, wiki.0, wiki.1, 83.0, 60_000),
            true,
        ),
        (
            "burning_ship_armada",
            mk(FormulaId::BurningShip, "-1.7620", "0.0280", 5.5, 4_000),
            false,
        ),
        (
            "newton_stern",
            mk(FormulaId::Newton3, "-0.5", "0.0", 2.0, 200),
            false,
        ),
        // Videoruhe: zwei aufeinanderfolgende Schlüsselbilder (Zoomfaktor 2, gleiche Mitte)
        (
            "ruhe_z33",
            mk(FormulaId::Mandelbrot, wiki.0, wiki.1, 33.2, 20_000),
            true,
        ),
        (
            "ruhe_z34",
            mk(FormulaId::Mandelbrot, wiki.0, wiki.1, 34.2, 20_000),
            true,
        ),
    ];
    // Tiefes Minibrot mit seiner Umgebung (typisches Bild einer Tiefzoom-Fahrt)
    if let Some(m) = minibrot(&e, &scenes[2].1) {
        let mut a = m.clone();
        a.zoom_log2 -= 1.5;
        let mut mid = m.clone();
        mid.zoom_log2 = (m.zoom_log2 + 83.0) * 0.5;
        scenes.push(("minibrot_tief", a, true));
        scenes.push(("muster_tief", mid, true));
    }
    for (name, loc, de) in &scenes {
        let t0 = Instant::now();
        let raw = render(&e, loc, w * ss, h * ss, *de);
        let path = dir.join(format!("{name}.fzraw"));
        save(&path, &raw, ss);
        let dto = serde_json_like(loc);
        std::fs::write(dir.join(format!("{name}.txt")), dto).unwrap();
        println!(
            "{name}: {}×{} in {:.1} s → {}",
            raw.width,
            raw.height,
            t0.elapsed().as_secs_f64(),
            path.display()
        );
    }
    e.shutdown();
}

/// Ort als lesbarer Text (Quelle der Szene).
fn serde_json_like(loc: &Location) -> String {
    let (re, im) = loc.center_decimal();
    format!(
        "Formel: {}\nRe: {re}\nIm: {im}\nZoom: 2^{:.3} (≈ 1e{:.1})\nIterationen: {}\n",
        loc.formula.key(),
        loc.zoom_log2,
        loc.zoom_log2 * std::f64::consts::LOG10_2,
        loc.max_iter
    )
}
