//! Vergleichsbilder der Färbung V2 (P8, `docs/entwurf/faerbung-v2.md`) aus Rohdaten-Dateien
//! (`*.fzraw`, erzeugt mit `cargo run -p fz-engine --release --example faerbung_rohdaten`).
//!
//! `cargo run -p fz-color --release --example faerbung_v2 -- <Rohdaten> <Ausgabe> [Szene] [Stil]`
//!
//! Gefärbt wird je Rechenpixel mit `fz_color::color_at` (Nachbarschaft) und danach in linearem Licht
//! verkleinert (Supersampling-Faktor steht in der Datei). Stil `v1` = Färbung der App vor P8.
//! `--kalibrieren` misst das Verhältnis Distanzschätzung × |∇ν| (Konstante `DE_FROM_GRADIENT`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use fz_color::{Coloring, ImageColorStats, Transfer, color_at, downsample_rgba8, gradient_at, presets};
use fz_core::types::{RawImage, RawPixel, flags};
use rayon::prelude::*;

fn load(path: &Path) -> (RawImage, u32) {
    let mut b = Vec::new();
    std::fs::File::open(path).unwrap().read_to_end(&mut b).unwrap();
    assert_eq!(&b[..8], b"FZRAW001", "{}", path.display());
    let u = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let (w, h, ss) = (u(8), u(12), u(16));
    let mut img = RawImage::new(w, h);
    for (k, p) in img.pixels.iter_mut().enumerate() {
        let o = 20 + k * 16;
        *p = RawPixel { n: u(o), frac: f32::from_le_bytes(b[o + 4..o + 8].try_into().unwrap()), de: f32::from_le_bytes(b[o + 8..o + 12].try_into().unwrap()), flags: u(o + 12) };
    }
    (img, ss)
}

fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut e = png::Encoder::new(f, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let rgb: Vec<u8> = rgba.chunks(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}

/// Färbt parallel (Zeilen) mit der Nachbarschaft und verkleinert um `ss`.
fn render(img: &RawImage, ss: u32, c: &Coloring) -> (Vec<u8>, f64) {
    let c = c.scaled_for_pixels(ss as f32);
    let t0 = Instant::now();
    let tables = c.tables();
    let st = ImageColorStats::from_raw(img);
    let w = img.width as usize;
    let mut big = vec![0u8; img.pixels.len() * 4];
    big.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            row[x * 4..x * 4 + 4].copy_from_slice(&color_at(img, x as u32, y as u32, &c, &tables, &st));
        }
    });
    let ms = t0.elapsed().as_secs_f64() * 1e3;
    (downsample_rgba8(&big, img.width, img.height, ss), ms)
}

/// Färbung der App vor P8 (`app_default_coloring`: logarithmisch, Dichte 1).
fn v1() -> Coloring {
    Coloring { transfer: Transfer::Log, density: 1.0, palette_filter: false, ..Coloring::default() }
}

/// Varianten zum Vergleichen (Namen beginnen mit `x-`).
fn experiments() -> Vec<(String, Coloring)> {
    use fz_color::{Glow, IterRule, Relief, RuleKind};
    let neon = presets::looks().into_iter().find(|l| l.key == "neon-filament").unwrap().coloring;
    let ringe = presets::looks().into_iter().find(|l| l.key == "schwarze-ringe").unwrap().coloring;
    let kupfer = presets::looks().into_iter().find(|l| l.key == "kupfer-relief").unwrap().coloring;
    let kontur = presets::looks().into_iter().find(|l| l.key == "konturbaender").unwrap().coloring;
    vec![
        ("x-v1-glatt".into(), Coloring { palette_filter: true, ..v1() }),
        ("x-neon-a".into(), Coloring { density: 0.3, glow: Glow { strength: 1.0, width: 1.2, core: 0.3 }, ..neon.clone() }),
        ("x-neon-b".into(), Coloring { density: 0.3, glow: Glow { strength: 1.0, width: 0.6, core: 0.15 }, ..neon.clone() }),
        ("x-ringe-a".into(), Coloring { rules: vec![IterRule { kind: RuleKind::Periodic, every: 1, width: 0.12, ..IterRule::default() }], ..ringe.clone() }),
        ("x-ringe-b".into(), Coloring { rules: vec![IterRule { kind: RuleKind::Periodic, every: 6, width: 1.0, ..IterRule::default() }], ..ringe.clone() }),
        ("x-kupfer-b0".into(), Coloring { relief: Relief { balance: 0.0, height: 3.0, ..kupfer.relief.clone() }, ..kupfer.clone() }),
        ("x-kupfer-b1".into(), Coloring { relief: Relief { balance: 1.0, height: 1.0, ..kupfer.relief.clone() }, ..kupfer.clone() }),
        ("x-kontur-h".into(), Coloring { transfer: fz_color::Transfer::Histogram, density: 4.0, ..kontur.clone() }),
        ("x-kontur-h2".into(), Coloring { transfer: fz_color::Transfer::Histogram, density: 2.0, bands: fz_color::Bands { steps: 12, lines: 0.9, line_width: 0.01, hardness: 0.0 }, ..kontur.clone() }),
    ]
}

/// Videoruhe: Schlüsselbild A (Zoom Z) und B (Zoom Z+1, gleiche Mitte, gleiche Auflösung). Im Video
/// wird die Bildmitte beim Wechsel von A auf B (2× verkleinert) umgeschaltet. Gemessen wird der
/// Helligkeitsunterschied zwischen der Mitte von A und B↓2, beide wie im Video gefärbt
/// (gemeinsame Statistik): „Maßstab fest 2“ wie bis V2 (jedes Schlüsselbild einmal mit
/// `scaled_for_pixels(2)`), „je Videobild 2 / 4“ wie seit dem Video-Paket V2 (A am Wechsel mit 2,
/// B danach mit 4 Schlüsselbildpixeln je Videopixel, faerbung-v2.md §12 O2).
fn video_calm(raw_dir: &Path) {
    let (a, _) = load(&raw_dir.join("ruhe_z33.fzraw"));
    let (b, _) = load(&raw_dir.join("ruhe_z34.fzraw"));
    let st = ImageColorStats::from_raw(&a);
    let paint = |img: &RawImage, c: &Coloring| -> Vec<u8> {
        let tables = c.tables();
        let w = img.width as usize;
        let mut out = vec![0u8; img.pixels.len() * 4];
        out.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
            for x in 0..w {
                row[x * 4..x * 4 + 4].copy_from_slice(&color_at(img, x as u32, y as u32, c, &tables, &st));
            }
        });
        out
    };
    let kupfer = presets::looks().into_iter().find(|l| l.key == "kupfer-relief").unwrap().coloring;
    let mut cases: Vec<(String, Coloring)> = vec![("ohne Relief (Kupfer)".into(), Coloring { relief: fz_color::Relief::default(), ..kupfer.clone() })];
    for bal in [0.0f32, 0.3, 0.6, 1.0] {
        cases.push((format!("Kupfer-Relief Ausgleich {bal}"), Coloring { relief: fz_color::Relief { balance: bal, ..kupfer.relief.clone() }, ..kupfer.clone() }));
    }
    for key in ["neon-filament", "hoehenlinien"] {
        let l = presets::looks().into_iter().find(|l| l.key == key).unwrap();
        cases.push((l.name.to_string(), l.coloring));
    }
    let (w, h) = (a.width, a.height);
    // Bisher: beide Schlüsselbilder mit Maßstab 2. Video V2 (Färbung je Videobild, faerbung-v2.md O2):
    // am Wechsel ist A das innere Bild bei 2 Schlüsselbildpixeln je Videopixel, B danach bei 4.
    let variants: [(&str, f32, f32); 2] = [("Maßstab fest 2", 2.0, 2.0), ("je Videobild 2 / 4", 2.0, 4.0)];
    for (name, c, sa, sb) in cases.iter().flat_map(|(n, c)| variants.iter().map(move |v| (format!("{n} – {}", v.0), c.clone(), v.1, v.2))) {
        let base = Coloring { transfer: Transfer::Log, ..c };
        let (ca, cb) = (base.scaled_for_pixels(sa), base.scaled_for_pixels(sb));
        let ra = paint(&a, &ca);
        let rb = paint(&b, &cb);
        let bd = downsample_rgba8(&rb, w, h, 2);
        let (cw, ch) = (w / 2, h / 2);
        let luma = |p: &[u8]| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
        let mut d: Vec<f64> = Vec::with_capacity((cw * ch) as usize);
        let (mut la, mut lb) = (0.0, 0.0);
        for y in 0..ch {
            for x in 0..cw {
                let ia = (((y + h / 4) * w + x + w / 4) * 4) as usize;
                let ib = ((y * cw + x) * 4) as usize;
                let (ya, yb) = (luma(&ra[ia..ia + 3]), luma(&bd[ib..ib + 3]));
                la += ya;
                lb += yb;
                d.push((ya - yb).abs());
            }
        }
        let n = d.len() as f64;
        d.sort_by(|x, y| x.total_cmp(y));
        let mean = d.iter().sum::<f64>() / n;
        // Blöcke 8×8 (lineares Licht): sichtbarer „Sprung“ ohne das Abtastrauschen einzelner Pixel
        let lin = |v: u8| fz_color::srgb_to_linear(v) as f64;
        let bl = |img: &[u8], stride: u32, x0: u32, y0: u32| -> f64 {
            let mut s = 0.0;
            for y in 0..8 {
                for x in 0..8 {
                    let i = (((y0 + y) * stride + x0 + x) * 4) as usize;
                    s += 0.2126 * lin(img[i]) + 0.7152 * lin(img[i + 1]) + 0.0722 * lin(img[i + 2]);
                }
            }
            fz_color::linear_to_srgb((s / 64.0) as f32) as f64
        };
        let mut db: Vec<f64> = Vec::new();
        for by in 0..ch / 8 {
            for bx in 0..cw / 8 {
                let va = bl(&ra, w, w / 4 + bx * 8, h / 4 + by * 8);
                let vb = bl(&bd, cw, bx * 8, by * 8);
                db.push((va - vb).abs());
            }
        }
        db.sort_by(|x, y| x.total_cmp(y));
        let nb = db.len() as f64;
        println!(
            "{name:54}: |ΔHelligkeit| Pixel Mittel {mean:5.2} / 95 % {:5.1}; Blöcke 8×8 Mittel {:5.2} / 95 % {:5.1}; Helligkeit A {:5.1}, B {:5.1}",
            d[(n * 0.95) as usize],
            db.iter().sum::<f64>() / nb,
            db[(nb * 0.95) as usize],
            la / n,
            lb / n
        );
    }
}

fn calibrate(img: &RawImage) {
    let mut r: Vec<f64> = Vec::new();
    for y in (1..img.height - 1).step_by(3) {
        for x in (1..img.width - 1).step_by(3) {
            let p = img.get(x, y);
            if p.flags & flags::DE_VALID == 0 || p.flags & flags::ESCAPED == 0 || p.de < 2.0 || p.de > 200.0 {
                continue;
            }
            let g = gradient_at(img, x, y);
            let m = (g[0] * g[0] + g[1] * g[1]).sqrt() as f64;
            if m > 0.0 {
                r.push(p.de as f64 * m);
            }
        }
    }
    r.sort_by(|a, b| a.total_cmp(b));
    if r.is_empty() {
        println!("  keine DE-Pixel");
        return;
    }
    let q = |f: f64| r[((r.len() - 1) as f64 * f) as usize];
    println!("  de·|∇ν|: Median {:.4}, 10 % {:.4}, 90 % {:.4} (n = {})", q(0.5), q(0.1), q(0.9), r.len());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let raw_dir = PathBuf::from(&args[1]);
    let out_dir = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| ".".into()));
    let calib = args.iter().any(|a| a == "--kalibrieren");
    let rest: Vec<&String> = args.iter().skip(3).filter(|a| !a.starts_with("--")).collect();
    let scene_f = rest.first().map(|s| s.as_str()).unwrap_or("all");
    let look_f = rest.get(1).map(|s| s.as_str()).unwrap_or("all");
    std::fs::create_dir_all(&out_dir).unwrap();
    if args.iter().any(|a| a == "--videoruhe") {
        video_calm(&raw_dir);
        return;
    }
    let mut looks: Vec<(String, Coloring)> = vec![("v1".into(), v1())];
    looks.extend(presets::looks().into_iter().map(|l| (l.key.to_string(), l.coloring)));
    looks.extend(experiments());
    let mut files: Vec<PathBuf> = std::fs::read_dir(&raw_dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "fzraw")).collect();
    files.sort();
    // Übersicht: Zeilen = Szenen, Spalten = Stile (Vorschaubilder 1/4 der Ausgabegröße)
    let sheet = args.iter().any(|a| a == "--uebersicht");
    let mut thumbs: Vec<Vec<(u32, u32, Vec<u8>)>> = Vec::new();
    for f in files {
        let scene = f.file_stem().unwrap().to_string_lossy().to_string();
        if scene_f != "all" && !scene.contains(scene_f) {
            continue;
        }
        let (img, ss) = load(&f);
        println!("{scene}: {}×{} (Faktor {ss})", img.width, img.height);
        if calib {
            calibrate(&img);
            continue;
        }
        let mut row = Vec::new();
        for (name, c) in &looks {
            if look_f != "all" && !look_f.split(',').any(|l| l == name) {
                continue;
            }
            let (rgba, ms) = render(&img, ss, c);
            let out = out_dir.join(format!("{scene}__{name}.png"));
            let (ow, oh) = (img.width / ss, img.height / ss);
            if sheet {
                row.push((ow / 4, oh / 4, downsample_rgba8(&rgba, ow, oh, 4)));
                continue;
            }
            write_png(&out, ow, oh, &rgba);
            if args.iter().any(|a| a == "--ausschnitt") {
                // Mitte 1:1 (Rauschen, Treppen, Bänder prüfen)
                let (cw, ch) = (ow / 3, oh / 3);
                let (x0, y0) = ((ow - cw) / 2, (oh - ch) / 2);
                let mut crop = Vec::with_capacity((cw * ch * 4) as usize);
                for y in y0..y0 + ch {
                    let i = ((y * ow + x0) * 4) as usize;
                    crop.extend_from_slice(&rgba[i..i + (cw * 4) as usize]);
                }
                write_png(&out_dir.join(format!("{scene}__{name}__mitte.png")), cw, ch, &crop);
            }
            println!("  {name}: Färben {ms:.0} ms (CPU, {} Mpx)", img.pixels.len() / 1_000_000);
        }
        if !row.is_empty() {
            thumbs.push(row);
        }
    }
    if sheet && !thumbs.is_empty() {
        let (tw, th) = (thumbs[0][0].0, thumbs[0][0].1);
        let cols = thumbs.iter().map(|r| r.len()).max().unwrap() as u32;
        let rows = thumbs.len() as u32;
        let gap = 4u32;
        let (sw, sh) = (cols * (tw + gap) - gap, rows * (th + gap) - gap);
        let mut out = vec![255u8; (sw * sh * 4) as usize];
        for (r, row) in thumbs.iter().enumerate() {
            for (c, (w, h, px)) in row.iter().enumerate() {
                let (x0, y0) = (c as u32 * (tw + gap), r as u32 * (th + gap));
                for y in 0..*h {
                    let d = (((y0 + y) * sw + x0) * 4) as usize;
                    let s = (y * w * 4) as usize;
                    out[d..d + (w * 4) as usize].copy_from_slice(&px[s..s + (w * 4) as usize]);
                }
            }
        }
        write_png(&out_dir.join("uebersicht.png"), sw, sh, &out);
        println!("Übersicht: {sw}×{sh}");
    }
}
