//! Messungen (nur gezielt: `cargo test -p fz-gpu --release --test gpu bench_ -- --ignored --nocapture`).
//! Ergebnisse stehen in docs/messungen/gpu-kern.md.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

use fz_core::{FormulaId, Location, RawImage};
use fz_gpu::internals::kernel_source;
use fz_gpu::{FrameDesc, GpuContext, KernelKey, NumType};

use crate::common::gpu;
use crate::hp_ref;
use crate::t_deep::deep_desc;

/// Testorte aus K5/K2K3 (Minibrot-Kette im Seahorse Valley).
fn scene(key: &str) -> (Location, u64) {
    let (re, im, zoom, maxiter): (String, String, f64, u64) = match key {
        "m1e30" => (
            "-0.7436438870371510000452395290768390361".into(),
            "0.1318259042053301551780591644892843100".into(),
            1e30f64.log2(),
            100_000,
        ),
        "m1e97" | "m2e333" => {
            let txt = if key == "m1e97" {
                include_str!("../../../../prototypes/k2k3-gpu/coords/m1e97.txt")
            } else {
                include_str!("../../../../prototypes/k2k3-gpu/coords/m2e333.txt")
            };
            let get = |p: &str| txt.lines().find_map(|l| l.strip_prefix(p)).unwrap().trim().to_string();
            let z = if key == "m1e97" { 97.0 * 10f64.log2() } else { 1.0 + 333.0 * 10f64.log2() };
            (get("re="), get("im="), z, if key == "m1e97" { 1_000_000 } else { 5_000_000 })
        }
        _ => unreachable!(),
    };
    let mut loc = Location::from_decimal(FormulaId::Mandelbrot, &re, &im, zoom).unwrap();
    loc.max_iter = maxiter;
    (loc, maxiter)
}

fn logical_iters(raw: &RawImage, maxiter: u64) -> f64 {
    raw.pixels
        .iter()
        .map(|p| if p.flags & (fz_core::types::flags::ESCAPED | fz_core::types::flags::CONVERGED) != 0 { p.n as f64 + 1.0 } else { maxiter as f64 })
        .sum()
}

struct Run {
    gpu_ms: f64,
    wall_ms: f64,
    submits: u32,
    max_ms: f64,
    iters: f64,
}

fn measure(desc: &FrameDesc, target: f32, reps: usize, maxiter: u64) -> Run {
    let (g, _l) = gpu().unwrap();
    // Aufwärmen (Takt, Pipeline)
    let mut job = g.r.create_job(desc, None).unwrap();
    g.r.run_to_end(&mut job, target).unwrap();
    let mut runs = Vec::new();
    for _ in 0..reps {
        let t0 = Instant::now();
        let mut job = g.r.create_job(desc, None).unwrap();
        let p = g.r.run_to_end(&mut job, target).unwrap();
        let wall = t0.elapsed().as_secs_f64() * 1e3;
        let raw = g.r.read_raw(&job).unwrap();
        runs.push(Run { gpu_ms: p.gpu_ms_total, wall_ms: wall, submits: p.submits, max_ms: p.gpu_ms_max, iters: logical_iters(&raw, maxiter) });
    }
    runs.sort_by(|a, b| a.gpu_ms.partial_cmp(&b.gpu_ms).unwrap());
    runs.swap_remove(runs.len() / 2)
}

#[test]
#[ignore]
fn bench_throughput() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let mut md = String::new();
    let _ = writeln!(md, "| Ort | Bild | Typ | GPU-Zeit | Wand (ohne Referenz) | Submits | längster | Mrd. It/s (logisch) | Referenz / Tabelle |");
    let _ = writeln!(md, "|---|---|---|---:|---:|---:|---:|---:|---|");
    let only_std = std::env::var("FZ_BENCH_ONLY").is_ok_and(|v| v == "std");
    for key in ["m1e30", "m1e97", "m2e333"].into_iter().filter(|_| !only_std) {
        let (loc, maxiter) = scene(key);
        // Referenz einmal je Ort (Ball-Radius = halbe Bilddiagonale, bei 16:9 unabhängig von der Pixelzahl)
        let t0 = Instant::now();
        let r_log2 = loc.spacing(450).log2_abs() + ((800.0f64 * 800.0 + 450.0 * 450.0).sqrt() * 0.5).log2();
        let orbit = Arc::new(hp_ref::reference_orbit(FormulaId::Mandelbrot, &loc, maxiter, Some(r_log2)));
        let t_ref = t0.elapsed().as_secs_f64();
        for (w, h) in [(800u32, 450u32), (1920, 1080)] {
            let sp = loc.spacing(h);
            let half = ((w * w + h * h) as f64).sqrt() * 0.5;
            let dc = fz_core::Fexp::new(sp.m * half, sp.e);
            let t1 = Instant::now();
            let bla24 = fz_core::bla::build(&orbit, dc, &fz_core::bla::BlaOptions::GPU_F32).map(Arc::new);
            let bla40 = fz_core::bla::build(&orbit, dc, &fz_core::bla::BlaOptions::CPU_F64).map(Arc::new);
            let t_bla = t1.elapsed().as_secs_f64();
            let note = format!("{} It. in {:.2} s, Tabelle {:.0} ms", orbit.z.len(), t_ref, t_bla * 1e3);
            let mut types = vec![NumType::F32rBla, NumType::FexpBla, NumType::DfexpBla];
            if key == "m1e30" && w == 800 {
                types.extend([NumType::F32, NumType::F32r]);
            }
            for ty in types {
                let bla = if ty.is_df() { bla40.clone() } else { bla24.clone() };
                let r = gpu().unwrap().0.r.upload_reference(orbit.clone(), if ty.has_bla() { bla } else { None }).unwrap();
                let mut d = deep_desc(&loc, w, h, r, ty);
                d.progressive = false;
                let m = measure(&d, 33.0, 3, maxiter);
                let line = format!(
                    "| {key} | {w}×{h} | {} | {:.0} ms | {:.0} ms | {} | {:.1} ms | {:.0} | {note} |",
                    ty.key(),
                    m.gpu_ms,
                    m.wall_ms,
                    m.submits,
                    m.max_ms,
                    m.iters / (m.gpu_ms * 1e-3) / 1e9
                );
                eprintln!("{line}");
                let _ = writeln!(md, "{line}");
            }
        }
    }
    // Standard-Weg (direkt f32), Standardansicht, 1920×1080
    for (f, mi) in [(FormulaId::Mandelbrot, 5000u64), (FormulaId::BurningShip, 5000), (FormulaId::Newton5, 200), (FormulaId::Magnet1, 2000)] {
        let mut loc = Location::default_for(f);
        loc.max_iter = mi;
        let mut d = FrameDesc::standard(&loc, 1920, 1080);
        d.progressive = false;
        let m = measure(&d, 33.0, 3, mi);
        let line = format!(
            "| {} (Standard) | 1920×1080 | f32 | {:.1} ms | {:.1} ms | {} | {:.1} ms | {:.0} | max_iter {mi} |",
            f.key(),
            m.gpu_ms,
            m.wall_ms,
            m.submits,
            m.max_ms,
            m.iters / (m.gpu_ms * 1e-3) / 1e9
        );
        eprintln!("{line}");
        let _ = writeln!(md, "{line}");
    }
    eprintln!("\n{md}");
}

/// Kalte Übersetzungszeiten (K10): Quelltext mit Zufallskommentar, damit kein Treiber-Cache greift.
fn compile_sample(ctx: &GpuContext, use_fma: bool, keys: &[KernelKey]) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    for (i, &k) in keys.iter().enumerate() {
        // Nonce im Code (Kommentare entfernt naga; gleiche SPIR-V träfe den Treiber-Cache)
        let tag = (nonce as u32).wrapping_add(i as u32) | 1;
        let src = kernel_source(k, use_fma).unwrap().replace("ONE = P.sp.z;", &format!("ONE = P.sp.z;\n    if (P.pad0 == {tag}u) {{ return; }}"));
        let t0 = Instant::now();
        let scope_i = ctx.device.push_error_scope(wgpu::ErrorFilter::Internal);
        let scope = ctx.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let m = ctx.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(src.into()) });
        let _p = ctx.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &m,
            entry_point: Some("iterate"),
            compilation_options: Default::default(),
            cache: None,
        });
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let err = pollster::block_on(scope.pop()).or(pollster::block_on(scope_i.pop()));
        if let Some(e) = err {
            let s = e.to_string();
            let line = s.lines().filter(|l| l.contains("error")).collect::<Vec<_>>().join(" / ");
            eprintln!("[compile] FEHLER {}: {line}", k.label());
            out.push((k.label(), -1.0));
            continue;
        }
        out.push((k.label(), ms));
    }
    out
}

#[test]
#[ignore]
fn bench_compile_times() {
    let _serial = crate::common::serial();
    let keys: Vec<KernelKey> = {
        use FormulaId as F;
        let mut v = Vec::new();
        for ty in [NumType::F32, NumType::F32r, NumType::F32rBla, NumType::Dfexp, NumType::DfexpBla] {
            v.push(KernelKey::Deep { formula: F::Mandelbrot, ty, de: false, map: fz_gpu::GpuMap::Param });
        }
        v.push(KernelKey::Deep { formula: F::Multibrot5, ty: NumType::F32rBla, de: true, map: fz_gpu::GpuMap::Param });
        v.push(KernelKey::Deep { formula: F::BurningShip3, ty: NumType::F32r, de: false, map: fz_gpu::GpuMap::Param });
        v.push(KernelKey::Deep { formula: F::BurningShip3, ty: NumType::Dfexp, de: false, map: fz_gpu::GpuMap::Param });
        for f in [F::Mandelbrot, F::Newton8, F::Magnet2, F::Lyapunov, F::Collatz] {
            v.push(KernelKey::Standard { formula: f, julia: false, de: false });
        }
        v
    };
    let mut md = String::from("| Kernel | Quelltext | Vulkan (NVIDIA) | DX12/FXC (NVIDIA) |\n|---|---:|---:|---:|\n");
    let vk = GpuContext::open_headless(wgpu::Backends::VULKAN, "NVIDIA");
    let dx = GpuContext::open_headless(wgpu::Backends::DX12, "NVIDIA");
    let a = vk.as_ref().map(|c| compile_sample(c, true, &keys)).unwrap_or_default();
    let b = dx.as_ref().map(|c| compile_sample(c, false, &keys)).unwrap_or_default();
    for (i, k) in keys.iter().enumerate() {
        let _ = writeln!(
            md,
            "| {} | {} KB | {} | {} |",
            k.label(),
            kernel_source(*k, true).unwrap().len() / 1024,
            a.get(i).map_or("–".into(), |x| format!("{:.0} ms", x.1)),
            b.get(i).map_or("–".into(), |x| format!("{:.0} ms", x.1)),
        );
    }
    eprintln!("{md}");
}

/// HLSL eines Kernels ausgeben (naga, wie wgpu für DX12): `FZ_HLSL_LINES=370-380`.
#[test]
#[ignore]
fn debug_hlsl() {
    use wgpu::naga;
    let key = KernelKey::Deep { formula: FormulaId::Mandelbrot, ty: NumType::F32r, de: false, map: fz_gpu::GpuMap::Param };
    let src = kernel_source(key, false).unwrap();
    let module = naga::front::wgsl::parse_str(&src).unwrap();
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap();
    let mut out = String::new();
    let opts = naga::back::hlsl::Options::default();
    let popts = naga::back::hlsl::PipelineOptions { entry_point: Some((naga::ShaderStage::Compute, "iterate".into())) };
    naga::back::hlsl::Writer::new(&mut out, &opts, &popts).write(&module, &info, None).unwrap();
    let range = std::env::var("FZ_HLSL_LINES").unwrap_or_else(|_| "370-380".into());
    let (a, b) = range.split_once('-').unwrap();
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    for (i, l) in out.lines().enumerate().skip(a - 1).take(b - a + 1) {
        eprintln!("{:4}: {l}", i + 1);
    }
}

