//! Färbe-Shader gegen fz_color::colorize (±1 je Kanal) und Supersampling gegen
//! fz_color::downsample_rgba8.

use fz_color::{Bands, Coloring, Glow, IterCycle, IterRule, Post, Relief, RuleKind, Transfer, presets};
use fz_core::types::flags;
use fz_core::{FormulaId, Location, RawImage, RawPixel};
use fz_gpu::{ColorizeOptions, FrameDesc};

use crate::common::gpu;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Rohbild mit allen Pixelarten (zufällig).
fn synthetic(w: u32, h: u32, seed: u64) -> RawImage {
    let mut r = Rng(seed);
    let mut img = RawImage::new(w, h);
    for p in img.pixels.iter_mut() {
        let k = r.next() % 10;
        *p = match k {
            0 => RawPixel { n: 5000, frac: 0.0, de: 0.0, flags: flags::INTERIOR },
            1 => RawPixel { n: (r.next() % 60) as u32, frac: r.f(), de: 0.0, flags: flags::CONVERGED | (((r.next() % 8) as u32) << flags::ROOT_SHIFT) },
            2 => RawPixel { n: 1000, frac: 0.0, de: (r.f() - 0.6) * 3.0, flags: flags::LYAPUNOV },
            3 => RawPixel { n: 0, frac: 0.0, de: 0.0, flags: flags::PENDING },
            4 => RawPixel { n: 100 + (r.next() % 3000) as u32, frac: r.f(), de: r.f() * 4.0, flags: flags::ESCAPED | flags::DE_VALID },
            _ => RawPixel { n: 100 + (r.next() % 3000) as u32, frac: r.f(), de: 0.0, flags: flags::ESCAPED },
        };
    }
    img
}

fn colorings() -> Vec<(String, Coloring)> {
    let mut v = Vec::new();
    let grads = presets::all();
    for (i, t) in Transfer::ALL.iter().enumerate() {
        let c = Coloring {
            transfer: *t,
            gradient: grads[i % grads.len()].clone(),
            density: [1.0, 2.5, 0.7, 3.0][i],
            offset: [0.0, 0.3, 0.77, 0.5][i],
            ..Coloring::default()
        };
        v.push((format!("{t:?}"), c));
    }
    let c = Coloring { edge_width: 1.5, interior: [20, 40, 60], newton_shading: 0.6, ..Coloring::default() };
    v.push(("Kanten+Innen".into(), c));
    // Färbung V2 (faerbung.md §3): jede Stufe mindestens einmal
    v.push((
        "Relief+Glanz".into(),
        Coloring {
            relief: Relief { strength: 0.85, height: 1.3, balance: 0.4, azimuth: 120.0, elevation: 35.0, gloss: 0.6, shininess: 30.0, metal: 0.6 },
            ..Coloring::default()
        },
    ));
    v.push((
        "Höhenfeld+Stufen+Linien".into(),
        Coloring {
            transfer: Transfer::Log,
            density: 2.0,
            bands: Bands { hardness: 0.7, steps: 9, lines: 0.8, line_width: 0.02 },
            relief: Relief { strength: 0.6, height: 0.7, balance: 0.0, ..Relief::default() },
            ..Coloring::default()
        },
    ));
    v.push((
        "Iterationen+Regeln".into(),
        Coloring {
            cycle: IterCycle { enabled: true, period: 37.5, start: 112.25 },
            rules: vec![
                IterRule { kind: RuleKind::Range, from: 300.0, to: 900.5, color: [255, 0, 0], opacity: 0.7, ..IterRule::default() },
                IterRule { kind: RuleKind::Periodic, from: 3.5, every: 11, width: 2.5, color: [0, 0, 0], soft: 0.5, ..IterRule::default() },
                IterRule { kind: RuleKind::Below, from: 150.0, color: [0, 255, 0], ..IterRule::default() },
                IterRule { kind: RuleKind::Above, from: 2500.0, color: [255, 255, 255], soft: 40.0, ..IterRule::default() },
                IterRule { enabled: false, kind: RuleKind::Above, from: 0.0, ..IterRule::default() },
            ],
            ..Coloring::default()
        },
    ));
    v.push((
        "Leuchten+Nachbearbeitung".into(),
        Coloring {
            transfer: Transfer::Sqrt,
            glow: Glow { strength: 0.9, width: 2.5, core: 0.4 },
            post: Post { exposure: 0.4, contrast: 1.4, saturation: 1.3, gamma: 1.2 },
            ..Coloring::default()
        },
    ));
    let mut sprung = presets::looks()[0].coloring.clone();
    sprung.gradient.stops.push(fz_color::ColorStop { pos: sprung.gradient.stops[2].pos, color: [0, 200, 255] });
    v.push(("Stil Kupfer+Sprung".into(), sprung));
    for l in presets::looks().into_iter().skip(1) {
        v.push((format!("Stil {}", l.key), l.coloring));
    }
    v
}

fn max_diff(a: &[u8], b: &[u8]) -> (u8, usize) {
    let mut m = 0u8;
    let mut cnt = 0;
    for (x, y) in a.iter().zip(b) {
        let d = x.abs_diff(*y);
        if d > 0 {
            cnt += 1;
        }
        m = m.max(d);
    }
    (m, cnt)
}

fn check(raw: &RawImage, label: &str) -> Vec<String> {
    let (g, _l) = gpu().unwrap();
    let tex = g.r.create_color_texture(raw.width, raw.height, "test-color");
    let mut fails = Vec::new();
    for (name, c) in colorings() {
        g.r.colorize_raw(raw, &c, &tex, ColorizeOptions::default()).expect("colorize");
        let gpu_rgba = g.r.read_rgba8(&tex).expect("read");
        let cpu_rgba = fz_color::colorize(raw, &c);
        let (m, cnt) = max_diff(&gpu_rgba, &cpu_rgba);
        eprintln!("[color] {label} {name}: max |Δ| = {m}, Kanäle mit Abweichung {cnt} von {}", cpu_rgba.len());
        if m > 1 {
            for (i, (a, b)) in gpu_rgba.chunks(4).zip(cpu_rgba.chunks(4)).enumerate() {
                if a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > 1) {
                    eprintln!("  Pixel {i}: {:?} GPU {a:?} CPU {b:?}", raw.pixels[i]);
                }
            }
        }
        // ±1 je Kanal (faerbung.md §4); Ausnahme: Kippen des LUT-Index um einen Eintrag an einer Klassengrenze
        // (f32-ln/sqrt auf GPU und CPU nicht bitgleich) gibt bei steilen Verläufen bis 2, höchstens 0,05 % der
        // Kanäle. Bei harten Kanten in der LUT (Stufen, Linien, Sprünge) reagiert der geglättete Wert an der
        // Kante empfindlich auf das letzte Bit von ln (Histogramm): dort höchstens 1 % der Kanäle über 1 und
        // 0,02 % über 4 (gekippter Index ohne Glättung = Nachbarfarbe).
        let count = |t: u8| gpu_rgba.iter().zip(&cpu_rgba).filter(|(a, b)| a.abs_diff(**b) > t).count();
        let lut = c.lut();
        let hard = lut.windows(2).any(|w| (0..3).any(|i| w[0][i].abs_diff(w[1][i]) > 8));
        let n = cpu_rgba.len();
        let ok = if hard { count(1) * 100 <= n && count(4) * 5000 <= n } else { m <= 2 && count(1) * 2000 <= n };
        if !ok {
            fails.push(format!("{label} {name}: max {m}"));
        }
    }
    fails
}

#[test]
fn colorize_matches_cpu_reference() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let mut fails = check(&synthetic(97, 61, 0x1234_5678), "synthetisch");
    // Nova-artig: nur konvergierte Pixel mit vielen Schritten (n_min > 0, faerbung.md §2.4)
    let mut nova = synthetic(64, 40, 0x9e37_79b9);
    let mut r = Rng(7);
    for p in nova.pixels.iter_mut().filter(|p| p.flags & flags::PENDING == 0) {
        *p = RawPixel {
            n: 80 + (r.next() % 150) as u32,
            frac: r.f(),
            de: 0.0,
            flags: flags::CONVERGED | (((r.next() % 3) as u32) << flags::ROOT_SHIFT),
        };
    }
    fails.extend(check(&nova, "nova-artig"));
    // echtes Rohbild (Standard-Weg)
    for f in [FormulaId::Mandelbrot, FormulaId::Newton5, FormulaId::Nova, FormulaId::Lyapunov, FormulaId::Magnet1] {
        let loc = Location::default_for(f);
        let raw = {
            let (g, _l) = gpu().unwrap();
            let mut d = FrameDesc::standard(&loc, 160, 90);
            d.distance_estimation = f == FormulaId::Mandelbrot;
            g.render(&d).0
        };
        fails.extend(check(&raw, f.key().as_str()));
    }
    assert!(fails.is_empty(), "Färbung weicht ab: {fails:?}");
}


#[test]
fn preview_fill_uses_block_representative() {
    let _serial = crate::common::serial();
    let Some((g, _l)) = gpu() else { return };
    let mut raw = RawImage::new(8, 8);
    for p in raw.pixels.iter_mut() {
        *p = RawPixel { n: 0, frac: 0.0, de: 0.0, flags: flags::PENDING };
    }
    raw.pixels[0] = RawPixel { n: 10, frac: 0.5, de: 0.0, flags: flags::ESCAPED };
    let tex = g.r.create_color_texture(8, 8, "t");
    let c = Coloring::default();
    g.r.colorize_raw(&raw, &c, &tex, ColorizeOptions { preview_fill: true }).unwrap();
    let px = g.r.read_rgba8(&tex).unwrap();
    // Block (0..4, 0..4) wie Pixel 0, Block rechts daneben transparent
    assert_eq!(&px[0..4], &px[(3 * 8 + 3) * 4..(3 * 8 + 3) * 4 + 4]);
    assert_eq!(px[3], 255);
    assert_eq!(&px[4 * 4..4 * 4 + 4], &[0, 0, 0, 0]);
}

#[test]
fn downsample_matches_cpu_reference() {
    let _serial = crate::common::serial();
    let Some((g, _l)) = gpu() else { return };
    for f in [2u32, 3, 4] {
        let (w, h) = (40 * f, 22 * f);
        let mut r = Rng(0x9e37_79b9 + f as u64);
        let src: Vec<u8> = (0..w * h * 4).map(|i| if i % 4 == 3 { if r.next().is_multiple_of(7) { 0 } else { 255 } } else { (r.next() & 255) as u8 }).collect();
        let tex = g.r.create_color_texture(w, h, "ds-src");
        g.ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &src,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let dst = g.r.create_color_texture(w / f, h / f, "ds-dst");
        g.r.downsample(&tex, &dst, f).unwrap();
        let gpu_out = g.r.read_rgba8(&dst).unwrap();
        let cpu_out = fz_color::downsample_rgba8(&src, w, h, f);
        let (m, cnt) = max_diff(&gpu_out, &cpu_out);
        eprintln!("[downsample] Faktor {f}: max |Δ| = {m}, {cnt} Kanäle abweichend");
        assert!(m <= 1, "downsample f={f}: max {m}");
        // 16 Bit: auf 8 Bit gerundet höchstens ±1 vom 8-Bit-Ergebnis
        let o16 = g.r.downsample_rgba16(&tex, f).unwrap();
        let m16 = o16.iter().zip(&cpu_out).map(|(a, b)| ((*a as f64 / 257.0).round() as i32 - *b as i32).abs()).max().unwrap();
        assert!(m16 <= 1, "downsample16 f={f}: max {m16}");
    }
}

/// Zeit der Färbung (Rohdaten bleiben auf der GPU, wie in der Ansicht), 1080p, je Stil.
/// `cargo test -p fz-gpu --release --test gpu bench_colorize -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_colorize_1080p() {
    let _serial = crate::common::serial();
    let Some((g, _l)) = gpu() else { return };
    let mut loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.743643887037158704752191506114774", "0.131825904205311970493132056385139", 20.0).unwrap();
    loc.max_iter = 5000;
    let (w, h) = (1920u32, 1080u32);
    let mut d = FrameDesc::standard(&loc, w, h);
    d.distance_estimation = true;
    let mut job = g.r.create_job(&d, None).expect("create_job");
    g.r.run_to_end(&mut job, g.target()).expect("run");
    let tex = g.r.create_color_texture(w, h, "bench-color");
    let tiny = g.r.create_color_texture(1, 1, "bench-sync");
    let mut cases: Vec<(String, Coloring)> = vec![
        ("V1 (ohne Effekte)".into(), Coloring { palette_filter: false, ..Coloring::default() }),
        ("Farbglättung".into(), Coloring::default()),
    ];
    for l in presets::looks() {
        cases.push((l.name.to_string(), l.coloring));
    }
    for (name, c) in &cases {
        for _ in 0..3 {
            g.r.colorize(&job, c, &tex, ColorizeOptions::default()).unwrap();
        }
        g.r.read_rgba8(&tiny).unwrap();
        let n = 30;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            g.r.colorize(&job, c, &tex, ColorizeOptions::default()).unwrap();
        }
        g.r.read_rgba8(&tiny).unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1e3 / n as f64;
        let t1 = std::time::Instant::now();
        let _ = c.tables();
        let tab_ms = t1.elapsed().as_secs_f64() * 1e3;
        eprintln!("[bench-color] 1920×1080 {name:28}: {ms:6.2} ms je Färbung (davon Tabellen auf der CPU {tab_ms:.2} ms)");
    }
}
