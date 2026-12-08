//! P4 WP5: GPU = CPU im Julia-Modus der Deep-Formeln (K1/K2) und bei der Parametertransformation
//! (Kehrwert-Mandelbrot, Lambda, Lambda-Julia), Abnahme nach ADR 004: höchstens 0,05 % **stabile**
//! Fehler gegen die CPU (fz-core, BLA mit ε = 2^-40), keine Ringe.
//!
//! Zwei Lesarten wie in ADR 004:
//! - **μ-Lesart** („stabil“): Das GPU-Ergebnis eines abweichenden Pixels taucht bei der CPU auch nach
//!   Verschiebung um 1e-2 Pixel (8 Richtungen) nicht auf.
//! - **K5-Lesart**: abweichende Pixel, deren CPU-Ergebnis sich bei Verschiebung um 1e-8 Pixel nicht
//!   ändert (an chaotischen Orten – Minibrot weit unter Pixelgröße, präzisionschaotisches Inneres der
//!   Betragsformeln – ist nur diese Lesart aussagekräftig).
//!
//! Abnahme der Double-Float-Typen: eine der beiden Lesarten ≤ 0,05 %; f32-Typen informativ.
//!
//! Orte: z² + c mit Mitte auf J (Rückwärtsiteration in Festkomma) beim Fall des Nutzers
//! (c ≈ 0,0642 + 0,2550i, 10¹⁴ und 10⁵⁰) und c = i bei 10³⁰⁰; Julia-Orte von Multibrot 3, Celtic,
//! Herz, Perpendicular Mandelbrot, Buffalo (10²⁹), Lambda-Julia und zwei chaotische K3-Orte aus dem
//! Auto-Zoom von `fz-core/tests/julia_deep.rs` (`data/julia_k3_spots.jsonl`); dazu die K5-Orte 1e30
//! und 1e60 (Seahorse Valley) als Kehrwert-Mandelbrot (p = 1/c) und Lambda (c = 1 − √(1 − 4μ)).
//! (Burning-Ship-Julia ist an den gefundenen Orten präzisionschaotisch, siehe p4-tiefzoom.md.)

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dashu_base::SquareRoot;
use dashu_int::{IBig, UBig};

use fz_core::frame::{FrameSpec, no_progress};
use fz_core::location::f64_scaled_to_fixed;
use fz_core::paramap;
use fz_core::reference::{self, AutoOptions, Reference};
use fz_core::render::{DeepContext, DeepOptions, prepare_tracks};
use fz_core::types::flags;
use fz_core::{BlaTable, FormulaId, Location, LocationDto, RawImage};
use fz_gpu::{DeepMapDesc, FrameDesc, NumType, PathSpec};

use crate::common::{gpu, par_map};

const SPOTS: &str = include_str!("data/julia_k3_spots.jsonl");

/// Punkt auf J von z² + c per Rückwärtsiteration `z ← ±√(z − c)` in Festkomma.
fn julia_point(c: (f64, f64), bits: u32, seed: u64) -> (IBig, IBig) {
    let cr = f64_scaled_to_fixed(c.0, 0, bits);
    let ci = f64_scaled_to_fixed(c.1, 0, bits);
    let (mut zr, mut zi) = (f64_scaled_to_fixed(1.7, 0, bits), f64_scaled_to_fixed(0.3, 0, bits));
    let isqrt = |v: &IBig| -> IBig {
        let a: UBig = v.clone().into_parts().1;
        IBig::from((a << bits as usize).sqrt())
    };
    let mut rng = seed;
    for _ in 0..bits as usize + 200 {
        let (wr, wi) = (&zr - &cr, &zi - &ci);
        let r = isqrt(&((&wr * &wr + &wi * &wi) >> bits as usize));
        let a = isqrt(&((&r + &wr) >> 1usize).max(IBig::ZERO));
        let mut b = isqrt(&((&r - &wr) >> 1usize).max(IBig::ZERO));
        if wi < IBig::ZERO {
            b = -b;
        }
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (zr, zi) = if (rng >> 33) & 1 == 1 { (-a, -b) } else { (a, b) };
    }
    (zr, zi)
}

fn mandel_julia(c: (f64, f64), zoom10: f64, max_iter: u64, h: u32) -> Location {
    let zoom_log2 = zoom10 / std::f64::consts::LOG10_2;
    let mut loc = Location::default_for(FormulaId::Mandelbrot);
    let bits = fz_core::location::bits_for_zoom(zoom_log2, h.max(4320)) + 64;
    let (zr, zi) = julia_point(c, bits, 4711);
    loc.center_re = zr;
    loc.center_im = zi;
    loc.frac_bits = bits;
    loc.zoom_log2 = zoom_log2;
    loc.julia = Some(c);
    loc.max_iter = max_iter;
    loc.pan_pixels(-0.37, 0.22, h);
    loc
}

/// Festkomma-Quadratwurzel einer komplexen Zahl (Hauptzweig), `bits` Nachkommabits.
fn csqrt(re: &IBig, im: &IBig, bits: u32) -> (IBig, IBig) {
    let isqrt = |v: &IBig| -> IBig {
        let a: UBig = v.clone().into_parts().1;
        IBig::from((a << bits as usize).sqrt())
    };
    let r = isqrt(&((re * re + im * im) >> bits as usize));
    let a = isqrt(&((&r + re) >> 1usize).max(IBig::ZERO));
    let mut b = isqrt(&((&r - re) >> 1usize).max(IBig::ZERO));
    if *im < IBig::ZERO {
        b = -b;
    }
    (a, b)
}

/// K5-Ort (Mandelbrot, c-Ebene) als Ort des Kehrwert-Mandelbrots (`p = 1/c`) bzw. von Lambda
/// (`c_λ = 1 − √(1 − 4μ)` mit `μ = c`): gleiches Bild bis auf die (lokal ähnliche) Abbildung.
fn k3_from_k5(key: &str, lambda: bool) -> Location {
    let s = crate::t_k5::scene_by_key(key);
    let m = s.location();
    let bits = m.frac_bits + 64;
    let sh = (bits - m.frac_bits) as usize;
    let (cr, ci) = (&m.center_re << sh, &m.center_im << sh);
    let (cf_r, cf_i) = m.center_f64();
    let mut loc = Location::default_for(if lambda { FormulaId::Lambda } else { FormulaId::InverseMandelbrot });
    loc.max_iter = s.max_iter.min(100_000);
    if lambda {
        // c = 1 − √(1 − 4μ)
        let one = IBig::ONE << bits as usize;
        let (sr, si) = csqrt(&(&one - (&cr << 2usize)), &(-(&ci << 2usize)), bits);
        loc.center_re = &one - sr;
        loc.center_im = -si;
        loc.frac_bits = bits;
        let (lr, li) = loc.center_f64();
        let d = (0.5 * (1.0 - lr)).hypot(-0.5 * li);
        loc.zoom_log2 = m.zoom_log2 + d.log2();
        loc.rotation_deg = (-(-li).atan2(1.0 - lr).to_degrees()).rem_euclid(360.0);
    } else {
        // p = 1/c = conj(c)/|c|²
        let n = &cr * &cr + &ci * &ci;
        let s2 = 2 * bits as usize;
        loc.center_re = (&cr << s2) / &n;
        loc.center_im = -((&ci << s2) / &n);
        loc.frac_bits = bits;
        loc.zoom_log2 = m.zoom_log2 + (cf_r * cf_r + cf_i * cf_i).log2();
        loc.rotation_deg = (-180.0 - 2.0 * cf_i.atan2(cf_r).to_degrees()).rem_euclid(360.0);
    }
    loc
}

fn places(h: u32) -> Vec<(String, Location)> {
    let user = (0.0642142269, 0.2550177642);
    let mut v = vec![
        ("Julia z²+c, c ≈ 0,0642+0,2550i, 1e14".to_string(), mandel_julia(user, 14.0, 3000, h)),
        ("Julia z²+c, c ≈ 0,0642+0,2550i, 1e50".to_string(), mandel_julia(user, 50.0, 6000, h)),
        ("Julia z²+c, c = i, 1e300".to_string(), mandel_julia((0.0, 1.0), 300.0, 6000, h)),
    ];
    for (key, lam) in [("m1e30", false), ("m1e60", false), ("m1e30", true), ("m1e60", true)] {
        let loc = k3_from_k5(key, lam);
        v.push((format!("{} aus K5 {key}", loc.formula.info().name), loc));
    }
    for line in SPOTS.lines().filter(|l| !l.trim().is_empty()) {
        let dto: LocationDto = serde_json::from_str(line).expect("Ort");
        let mut loc = Location::from_dto(&dto).expect("Ort");
        loc.max_iter = loc.max_iter.min(20_000);
        // Auto-Zoom-Orte, die nur Innenpixel zeigen (Minibrot-Inneres), prüfen nichts
        if loc.zoom_log10() > 90.0 {
            continue;
        }
        let name = format!(
            "{}{} 1e{:.0}",
            loc.formula.info().name,
            if loc.julia.is_some() { " (Julia)" } else { "" },
            loc.zoom_log10()
        );
        v.push((name, loc));
    }
    v
}

struct Setup {
    plan: fz_core::DeepPlan,
    work: Location,
    r: Reference,
}

fn setup(loc: &Location, w: u32, h: u32) -> Setup {
    let plan = paramap::deep_capability(loc).expect("Deep-Weg");
    let work = paramap::work_location(&plan, loc, w, h);
    let cancel = AtomicBool::new(false);
    let r = reference::auto_reference(&FrameSpec::new(&work, w, h), &AutoOptions::default(), &cancel, &no_progress).expect("Referenz");
    Setup { plan, work, r }
}

fn tables(s: &Setup, loc: &Location, w: u32, h: u32, eps: i32) -> Vec<Option<Arc<BlaTable>>> {
    let dc = if s.plan.is_julia() {
        fz_core::Fexp::ZERO
    } else {
        let off = fz_core::hp::cx_fe(s.r.offset_from(&s.work)).abs();
        fz_core::hp::fexp_of(off + fz_core::hp::fe_of(paramap::mapped_radius(&s.plan, loc, w, h)))
    };
    let opts = fz_core::bla::BlaOptions { epsilon_log2: eps, min_level: 3 };
    s.r.set().tracks.iter().map(|t| fz_core::bla::build(&t.orbit, dc, &opts).map(Arc::new)).collect()
}

fn cpu_ctx(s: &Setup, loc: &Location, w: u32, h: u32, t: &[Option<Arc<BlaTable>>]) -> DeepContext {
    let work = paramap::work_location(&s.plan, loc, w, h);
    DeepContext::with_options(
        &FrameSpec::new(loc, w, h),
        &s.r,
        DeepOptions { work: Some(&work), prepared: Some(prepare_tracks(&s.r)), bla: t.iter().map(|t| t.as_deref()).collect(), ..Default::default() },
    )
}

fn key_of(p: &fz_core::RawPixel) -> (u32, u32) {
    let k = p.flags & (flags::ESCAPED | flags::INTERIOR);
    (k, if k == flags::ESCAPED { p.n } else { 0 })
}

#[test]
fn julia_and_k3_gpu_matches_cpu() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (192u32, 108u32);
    let cancel = AtomicBool::new(false);
    let mut rep = String::from("| Ort | Typ | Pixel | GPU ≠ CPU | stabil (1e-2 px) | K5-Lesart (CPU fest bei 1e-8 px) |\n|---|---|---:|---:|---:|---:|\n");
    let mut fails = Vec::new();
    for (name, loc) in places(h) {
        let s = setup(&loc, w, h);
        let t_cpu = tables(&s, &loc, w, h, fz_core::bla::BlaOptions::CPU_F64.epsilon_log2);
        let ctx = cpu_ctx(&s, &loc, w, h, &t_cpu);
        let pts: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
        let cpu: Vec<(u32, u32)> = par_map(pts.clone(), |(x, y)| key_of(&ctx.pixel(x, y, &cancel)));
        let spacing = loc.spacing(h).log2_abs().min(s.work.spacing(h).log2_abs());
        let mut tys = vec![NumType::F32r, NumType::Dfexp];
        if spacing >= NumType::F32.min_spacing_log2_for(s.plan.is_julia()) {
            tys.insert(0, NumType::F32);
        }
        if fz_core::bla::supports_bla(s.plan.formula) {
            tys.push(NumType::DfexpBla);
        }
        for ty in tys {
            let t_gpu = if ty.has_bla() { tables(&s, &loc, w, h, ty.bla_epsilon_log2()) } else { vec![None; s.r.set().tracks.len()] };
            let raw: RawImage = {
                let (g, _lk) = gpu().unwrap();
                let dref = g.r.upload_reference_set(&s.r.set(), &t_gpu).expect("Upload");
                let desc = FrameDesc {
                    location: loc.clone(),
                    width: w,
                    height: h,
                    tile: None,
                    path: PathSpec::Deep { reference: dref, number_type: Some(ty), iters_hint: None, quality: false },
                    distance_estimation: false,
                    progressive: true,
                    ref_offset: Some(s.r.offset_from(&s.work)),
                    deep: Some(DeepMapDesc::new(&s.plan, &loc, &s.work)),
                };
                g.render(&desc).0
            };
            let mism: Vec<usize> = (0..pts.len()).filter(|&i| key_of(&raw.pixels[i]) != cpu[i]).collect();
            // (stabil nach μ-Lesart, Fehler nach K5-Lesart)
            let verdict = par_map(mism.clone(), |i| {
                let (x, y) = pts[i];
                let want = key_of(&raw.pixels[i]);
                let close = |got: (u32, u32)| got == want || (got.0 == want.0 && got.1.abs_diff(want.1) <= 1 && want.0 == flags::ESCAPED);
                let shifted = |r: f64, k: u32| {
                    let a = k as f64 * std::f64::consts::FRAC_PI_4;
                    let mut l2 = loc.clone();
                    l2.pan_pixels(r * a.cos(), r * a.sin(), h);
                    key_of(&cpu_ctx(&s, &l2, w, h, &t_cpu).pixel(x, y, &cancel))
                };
                let stable = !(0..8).any(|k| close(shifted(1e-2, k)));
                let k5 = stable && (0..8).all(|k| shifted(1e-8, k) == cpu[i]);
                (stable, k5)
            });
            let stable = verdict.iter().filter(|v| v.0).count();
            let k5 = verdict.iter().filter(|v| v.1).count();
            let n = pts.len() as f64;
            let frac = 100.0 * stable as f64 / n;
            let frac5 = 100.0 * k5 as f64 / n;
            let _ = writeln!(rep, "| {name} | {} | {} | {} | {stable} ({frac:.3} %) | {k5} ({frac5:.3} %) |", ty.key(), pts.len(), mism.len());
            // Abnahme ADR 004 für die Genauigkeitsstufen (Double-Float); die f32-Mantisse ist nur
            // informativ (speichert δc auf ≈ 1e-5 Pixel genau; an chaotischen Orten wie in der
            // Parameterebene, ADR 004: f32r+bla bei 1e30 10,9 % nach K5-Lesart)
            let lim = if ty.is_df() { 0.05 } else { f64::INFINITY };
            if frac.min(frac5) > lim {
                fails.push(format!("{name} {}: {frac:.3} % stabil, K5-Lesart {frac5:.3} %", ty.key()));
            }
        }
    }
    eprintln!("[julia/k3] GPU gegen CPU, {w}×{h}:\n{rep}");
    assert!(fails.is_empty(), "GPU ≠ CPU: {fails:?}");
}

/// Komplexe Division in double-float (arith.wgsl `cd_div`, für den Kehrwert) gegen f64.
#[test]
fn wgsl_complex_division_is_accurate() {
    let _serial = crate::common::serial();
    let Some((g, _lk)) = gpu() else { return };
    use wgpu::util::DeviceExt;
    let header = r#"
var<private> ONE: f32;
fn p2(k: i32) -> f32 { return bitcast<f32>(u32(k + 127) << 23u); }
fn p2n(k: i32) -> f32 { return bitcast<f32>(u32(127 - k) << 23u); }
fn exp_of(x: f32) -> i32 { return i32((bitcast<u32>(x) >> 23u) & 0xffu) - 126; }
"#;
    let arith = include_str!("../../src/wgsl/arith.wgsl").replace("USE_FMA_VALUE", if g.r.selftest().use_fma { "true" } else { "false" });
    let main = r#"
@group(0) @binding(0) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> res: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> onebuf: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (2u * i + 1u >= arrayLength(&inp)) { return; }
    ONE = onebuf[0];
    let a = inp[2u * i];
    let b = inp[2u * i + 1u];
    let q = cd_div(cd_norm(a.xy, a.zw, 0), cd_norm(b.xy, b.zw, 0));
    res[2u * i] = vec4<f32>(q.x, q.y);
    res[2u * i + 1u] = vec4<f32>(f32(q.e), 0.0, 0.0, 0.0);
}
"#;
    let src = format!("{header}{arith}{main}");
    let dev = &g.ctx.device;
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("t-div"), source: wgpu::ShaderSource::Wgsl(src.into()) });
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("t-div"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let n = 4096usize;
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let split = |v: f64| {
        let h = v as f32;
        (h, (v - h as f64) as f32)
    };
    let mut inp: Vec<f32> = Vec::new();
    let mut want = Vec::new();
    for _ in 0..n {
        let (ar, ai, br, bi) = (next(), next(), next() + 1.5, next());
        let (a1, a2) = split(ar);
        let (a3, a4) = split(ai);
        let (b1, b2) = split(br);
        let (b3, b4) = split(bi);
        inp.extend_from_slice(&[a1, a2, a3, a4, b1, b2, b3, b4]);
        // Wert der DF-Eingaben exakt in f64
        let (ar, ai, br, bi) = (a1 as f64 + a2 as f64, a3 as f64 + a4 as f64, b1 as f64 + b2 as f64, b3 as f64 + b4 as f64);
        let d = br * br + bi * bi;
        want.push(((ar * br + ai * bi) / d, (ai * br - ar * bi) / d));
    }
    let ib = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&inp), usage: wgpu::BufferUsages::STORAGE });
    let one = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[1.0f32, 0.0, 0.0, 0.0]), usage: wgpu::BufferUsages::STORAGE });
    let size = (n * 32) as u64;
    let ob = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rb = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ib.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: ob.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: one.as_entire_binding() },
        ],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut p = enc.begin_compute_pass(&Default::default());
        p.set_pipeline(&pipe);
        p.set_bind_group(0, &bg, &[]);
        p.dispatch_workgroups((n / 64) as u32, 1, 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, size);
    g.ctx.queue.submit([enc.finish()]);
    let slice = rb.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    let data = slice.get_mapped_range().expect("lesen");
    let r: &[f32] = bytemuck::cast_slice(&data);
    let mut worst = 0.0f64;
    for i in 0..n {
        let e = r[8 * i + 4] as i32;
        let s = 2f64.powi(e);
        let qr = (r[8 * i] as f64 + r[8 * i + 1] as f64) * s;
        let qi = (r[8 * i + 2] as f64 + r[8 * i + 3] as f64) * s;
        let (wr, wi) = want[i];
        let err = ((qr - wr).powi(2) + (qi - wi).powi(2)).sqrt() / (wr * wr + wi * wi).sqrt();
        worst = worst.max(err);
    }
    eprintln!("[cd_div] größter relativer Fehler {worst:.3e} (2^{:.1})", worst.log2());
    assert!(worst < 2f64.powi(-44), "cd_div ungenau: {worst:e}");
}

/// GPU gegen CPU an einem Ort aus einer JSON-Datei (`FZ_DTO`, LocationDto), `FZ_SIZE` (Standard 96x54).
#[test]
#[ignore]
fn compare_dto() {
    let _serial = crate::common::serial();
    let Ok(path) = std::env::var("FZ_DTO") else { return };
    if gpu().is_none() {
        return;
    }
    let dto: LocationDto = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let loc = Location::from_dto(&dto).unwrap();
    let (w, h) = std::env::var("FZ_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
        .unwrap_or((96u32, 54u32));
    let cancel = AtomicBool::new(false);
    let s = setup(&loc, w, h);
    eprintln!("Referenz {} Werte, kritisch {:?} Werte, Bits {}", s.r.orbit.z.len(), s.r.julia.as_ref().map(|j| j.critical.z.len()), s.r.point.frac_bits);
    let t_cpu = tables(&s, &loc, w, h, fz_core::bla::BlaOptions::CPU_F64.epsilon_log2);
    let ctx = cpu_ctx(&s, &loc, w, h, &t_cpu);
    let pts: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
    let cpu: Vec<(u32, u32)> = par_map(pts.clone(), |(x, y)| key_of(&ctx.pixel(x, y, &cancel)));
    for ty in [NumType::F32r, NumType::Dfexp, NumType::DfexpBla] {
        let t_gpu = if ty.has_bla() { tables(&s, &loc, w, h, ty.bla_epsilon_log2()) } else { vec![None; s.r.set().tracks.len()] };
        let raw = {
            let (g, _lk) = gpu().unwrap();
            let dref = g.r.upload_reference_set(&s.r.set(), &t_gpu).expect("Upload");
            let desc = FrameDesc {
                location: loc.clone(),
                width: w,
                height: h,
                tile: None,
                path: PathSpec::Deep { reference: dref, number_type: Some(ty), iters_hint: None, quality: false },
                distance_estimation: false,
                progressive: true,
                ref_offset: Some(s.r.offset_from(&s.work)),
                deep: Some(DeepMapDesc::new(&s.plan, &loc, &s.work)),
            };
            g.render(&desc).0
        };
        let g: Vec<(u32, u32)> = raw.pixels.iter().map(key_of).collect();
        let diff = g.iter().zip(&cpu).filter(|(a, b)| a != b).count();
        let gi = g.iter().filter(|k| k.0 == flags::INTERIOR).count();
        let ci = cpu.iter().filter(|k| k.0 == flags::INTERIOR).count();
        eprintln!("{}: GPU≠CPU {diff} von {}; innen GPU {gi}, CPU {ci}; Beispiel GPU {:?} CPU {:?}", ty.key(), pts.len(), g[pts.len() / 2], cpu[pts.len() / 2]);
    }
}
