//! Färbung je Videobild auf der GPU (`fz_gpu::VideoColorizer`) gegen die CPU (`VideoColors`):
//! gleiche Farben nach `docs/spec/faerbung.md` §4 (±1 je Kanal; Kippstellen an Klassengrenzen und
//! harten LUT-Kanten in kleinen Anteilen). Ohne GPU wird der Test übersprungen.
//!
//! `cargo test -p fz-video --release --test gpu_color -- --nocapture`

use fz_color::{Coloring, Transfer, presets};
use fz_core::types::{RawImage, RawPixel, flags};
use fz_engine::GpuContext;
use fz_video::ColorMode;
use fz_video::colors::VideoColors;

fn gpu() -> Option<GpuContext> {
    let b = wgpu::Backends::VULKAN | wgpu::Backends::DX12;
    GpuContext::open_headless(b, "NVIDIA")
        .or_else(|| GpuContext::open_headless(b, "Radeon RX"))
        .or_else(|| GpuContext::open_headless(b, ""))
}

/// Mandelbrot in f64 mit Distanzschätzung (Fluchtradius 10³) als Rohbild (wie ein Schlüsselbild).
fn mandel(cx: f64, cy: f64, half_h: f64, w: u32, h: u32, maxit: u32) -> RawImage {
    let mut img = RawImage::new(w, h);
    let s = 2.0 * half_h / h as f64;
    for y in 0..h {
        for x in 0..w {
            let cr = cx + (x as f64 + 0.5 - w as f64 / 2.0) * s;
            let ci = cy - (y as f64 + 0.5 - h as f64 / 2.0) * s;
            let (mut zr, mut zi, mut dr, mut di) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            let mut p = RawPixel {
                n: maxit,
                flags: flags::INTERIOR,
                ..Default::default()
            };
            for n in 0..maxit {
                let r2 = zr * zr + zi * zi;
                if r2 > 1e6 {
                    let nu = (r2.ln() * 0.5 / 1e3f64.ln()).ln() / std::f64::consts::LN_2;
                    let r = r2.sqrt();
                    let dz = (dr * dr + di * di).sqrt();
                    p = RawPixel {
                        n,
                        frac: (1.0 - nu) as f32,
                        de: (r * r.ln() / dz / s) as f32,
                        flags: flags::ESCAPED | flags::DE_VALID,
                    };
                    break;
                }
                let (ndr, ndi) = (2.0 * (zr * dr - zi * di) + 1.0, 2.0 * (zr * di + zi * dr));
                dr = ndr;
                di = ndi;
                let t = zr * zr - zi * zi + cr;
                zi = 2.0 * zr * zi + ci;
                zr = t;
            }
            img.pixels[(y * w + x) as usize] = p;
        }
    }
    img
}

/// Abweichung GPU ↔ CPU: (Anteil Kanäle > 1, Anteil > 4, größte).
fn compare(a: &[u8], b: &[u8]) -> (f64, f64, u8) {
    let (mut g1, mut g4, mut mx, mut n) = (0usize, 0usize, 0u8, 0usize);
    for (pa, pb) in a.chunks(4).zip(b.chunks(4)) {
        for c in 0..3 {
            let d = pa[c].abs_diff(pb[c]);
            mx = mx.max(d);
            g1 += (d > 1) as usize;
            g4 += (d > 4) as usize;
            n += 1;
        }
    }
    (g1 as f64 / n as f64, g4 as f64 / n as f64, mx)
}

#[test]
fn gpu_video_colors_match_cpu() {
    let Some(ctx) = gpu() else {
        eprintln!("keine GPU – übersprungen");
        return;
    };
    println!("GPU: {}", ctx.describe());
    let (w, h) = (512u32, 288u32);
    // Vorschau einer kleinen Fahrt (flach → tief) und ein Schlüsselbild in der Mitte
    let (cx, cy) = (-0.743643887037151, 0.131825904205330);
    let previews: Vec<RawImage> = (0..8)
        .map(|k| mandel(cx, cy, 1.5 / (1u64 << (2 * k)) as f64, 128, 72, 4000))
        .collect();
    let raw = mandel(cx, cy, 1.5 / 64.0, w, h, 4000);
    let mut looks: Vec<(String, Coloring)> = vec![
        ("Standard".into(), Coloring::default()),
        (
            "Histogramm".into(),
            Coloring {
                transfer: Transfer::Histogram,
                ..Coloring::default()
            },
        ),
    ];
    for l in presets::looks() {
        looks.push((l.key.to_string(), l.coloring));
    }
    // V2-QA: Stripe-Färbung im Video (Zusatzkanal hochgeladen, GPU = CPU)
    let mut stripe = Coloring::default();
    stripe.stripe.enabled = true;
    stripe.stripe.weight = 0.8;
    looks.push(("Stripe".into(), stripe));
    let aux: Vec<fz_core::RawAux> = raw
        .pixels
        .iter()
        .enumerate()
        .map(|(i, p)| fz_core::RawAux {
            stripe: if p.flags & fz_core::types::flags::ESCAPED != 0 { ((i as f32 * 0.013).sin() * 0.5 + 0.5).clamp(0.0, 1.0) } else { 0.0 },
            extra: 0.0,
        })
        .collect();
    let mut col = fz_gpu::VideoColorizer::new(&ctx).expect("GPU-Färbung");
    let up_plain = col.upload_raw(&raw).expect("Hochladen");
    let up_aux = col.upload_raw_aux(&raw, Some(&aux)).expect("Hochladen mit Zusatzkanal");
    for (name, c) in &looks {
        let (up, ax) = if c.stripe.raw_params().is_some() { (&up_aux, Some(&aux[..])) } else { (&up_plain, None) };
        for mode in [ColorMode::Uniform, ColorMode::AsView] {
            let vc = VideoColors::new(&previews, c, mode, 2.0);
            col.set_stats(vc.stats(), vc.gpu_transfer().as_ref());
            // ganzes Bild und ein mittiger Ausschnitt; zwei Maßstäbe und Phasen
            for (scale, offset, rect) in [
                (2.0f32, c.offset, [0, 0, w, h]),
                (1.37, 0.31, [64, 36, w - 128, h - 72]),
                (3.6, 0.9, [0, 0, w, h]),
            ] {
                let fc = vc.frame_coloring(scale, offset);
                let cpu = vc.colorize_crop(&raw, ax, &fc, rect, None);
                let gpu = col
                    .colorize_crops(&[fz_gpu::CropJob {
                        raw: up,
                        coloring: &fc,
                        rect,
                    }])
                    .expect("GPU-Färbung")
                    .remove(0);
                assert_eq!(gpu.len(), cpu.len());
                let (g1, g4, mx) = compare(&cpu, &gpu);
                println!(
                    "{name:16} {:12} Maßstab {scale:4.2}: > 1: {:.4} %, > 4: {:.4} %, größte {mx}",
                    mode.name_de(),
                    g1 * 100.0,
                    g4 * 100.0
                );
                // faerbung.md §4: ±1; Kippstellen (harte Kanten, Klassengrenzen) in kleinen Anteilen
                assert!(g1 <= 0.01, "{name} {mode:?} {scale}: {:.3} % der Kanäle > 1", g1 * 100.0);
                assert!(g4 <= 0.0002, "{name} {mode:?} {scale}: {:.4} % der Kanäle > 4", g4 * 100.0);
            }
        }
    }
}
