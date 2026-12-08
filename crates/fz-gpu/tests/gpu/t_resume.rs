//! Fortsetzbare Dispatches: viele kleine Submits ergeben bitgleich dasselbe Bild wie ein einziger
//! Dispatch; progressiv gleich nicht progressiv; der Regler hält die Zielzeit (+25 %).

use std::sync::Arc;

use fz_core::{FormulaId, Location, RawImage};
use fz_gpu::{FrameDesc, NumType};

use crate::common::gpu;
use crate::hp_ref;
use crate::t_deep::{LOCATIONS, deep_desc};

fn loc_1e30(f: FormulaId, maxiter: u64) -> Location {
    let l = LOCATIONS.iter().find(|l| l.0 == f && l.3 > 90.0).unwrap();
    let mut loc = Location::from_decimal(f, l.1, l.2, l.3).unwrap();
    loc.ensure_precision(4320);
    loc.max_iter = maxiter;
    loc
}

fn same(a: &RawImage, b: &RawImage) -> usize {
    a.pixels.iter().zip(&b.pixels).filter(|(x, y)| x != y).count()
}

fn run(desc: &FrameDesc, budget: Option<u32>) -> (RawImage, fz_gpu::Progress) {
    let (g, _l) = gpu().unwrap();
    let mut job = g.r.create_job(desc, None).unwrap();
    job.force_budget(budget);
    let p = g.r.run_to_end(&mut job, g.target()).unwrap();
    (g.r.read_raw(&job).unwrap(), p)
}

/// Hauptdurchgang in Teilen (an die laufende Liste angehängt, `pass_mode` 3): gleich wie in einem Stück,
/// auch bei Bildhöhen, die kein Vielfaches von 4 sind, und mehr Teilen als in jedem Streifen-Rest.
#[test]
fn sub_passes_equal_one_shot() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let mut fails = Vec::new();
    let f = FormulaId::Mandelbrot;
    let loc = loc_1e30(f, 3000);
    for (w, h) in [(131u32, 75u32), (64, 36)] {
        let orbit = Arc::new(hp_ref::reference_orbit(f, &loc, loc.max_iter, None));
        let r = gpu().unwrap().0.r.upload_reference(orbit, None).unwrap();
        let mut d = deep_desc(&loc, w, h, r, NumType::F32r);
        d.progressive = false;
        let (one, _) = run(&d, Some(loc.max_iter as u32));
        d.progressive = true;
        for nb in [1u32, 2, 3, 7, 19] {
            let (g, _l) = gpu().unwrap();
            let mut job = g.r.create_job(&d, None).unwrap();
            job.force_budget(Some(5));
            job.force_sub_passes(nb);
            let p = g.r.run_to_end(&mut job, g.target()).unwrap();
            let img = g.r.read_raw(&job).unwrap();
            let diff = same(&img, &one);
            eprintln!("[resume] {w}×{h} in {nb} Teilen: {} Submits, {diff} Pixel verschieden, fertig {}", p.submits, p.done_pixels);
            if diff > 0 || p.done_pixels != (w * h) as u64 {
                fails.push(format!("{w}×{h}, {nb} Teile: {diff} verschieden, {} fertig", p.done_pixels));
            }
        }
    }
    assert!(fails.is_empty(), "Teile ≠ in einem Stück: {fails:?}");
}

#[test]
fn resumable_equals_one_shot() {
    let _serial = crate::common::serial();
    let Some((g0, l0)) = gpu() else { return };
    // iGPU (treibt den Desktop): kleines Bild, damit auch der Dispatch in einem Stück kurz bleibt
    let (w, h) = if g0.small { (48, 27) } else { (128, 72) };
    drop(l0);
    let mut fails = Vec::new();
    for f in [FormulaId::Mandelbrot, FormulaId::BurningShip] {
        let loc = loc_1e30(f, if w < 100 { 3000 } else { 6000 });
        let orbit = Arc::new(hp_ref::reference_orbit(f, &loc, loc.max_iter, None));
        let dc = fz_core::Fexp::new(loc.spacing(h).m * 80.0, loc.spacing(h).e);
        let bla = if f.info().bla { fz_core::bla::build(&orbit, dc, &fz_core::bla::BlaOptions::GPU_F32).map(Arc::new) } else { None };
        for ty in [NumType::F32, NumType::F32r, NumType::Dfexp, NumType::F32rBla] {
            if ty.has_bla() && bla.is_none() {
                continue;
            }
            let r = gpu().unwrap().0.r.upload_reference(orbit.clone(), bla.clone()).unwrap();
            let mut d = deep_desc(&loc, w, h, r, ty);
            // viele kleine Submits, progressiv
            let (a, pa) = run(&d, Some(7));
            // ein einziger Dispatch (klein genug: ≤ 9216 Pixel × 6000 Schritte)
            d.progressive = false;
            let (b, pb) = run(&d, Some(loc.max_iter as u32));
            let diff = same(&a, &b);
            eprintln!("[resume] {} {}: {} Submits gegen {} Submits, {diff} Pixel verschieden", f.key(), ty.key(), pa.submits, pb.submits);
            if diff > 0 {
                fails.push(format!("{} {}: {diff}", f.key(), ty.key()));
            }
        }
    }
    // Standard-Weg (mit Zusatzregistern und Lyapunov-Vorlauf)
    for f in [FormulaId::Phoenix, FormulaId::Lyapunov, FormulaId::Newton8] {
        let loc = Location::default_for(f);
        let mut d = FrameDesc::standard(&loc, w, h);
        let (a, pa) = run(&d, Some(3));
        d.progressive = false;
        let (b, pb) = run(&d, Some(loc.max_iter as u32 + 100));
        let diff = same(&a, &b);
        eprintln!("[resume] {}: {} Submits gegen {} Submits, {diff} Pixel verschieden", f.key(), pa.submits, pb.submits);
        if diff > 0 {
            fails.push(format!("{}: {diff}", f.key()));
        }
    }
    assert!(fails.is_empty(), "fortsetzbar ≠ in einem Stück: {fails:?}");
}

#[test]
fn submit_time_stays_near_target() {
    let _serial = crate::common::serial();
    let Some((g, l)) = gpu() else { return };
    if !g.r.has_timestamps() || g.small {
        return;
    }
    drop(l);
    let (w, h) = (1280, 720);
    let f = FormulaId::Mandelbrot;
    let loc = loc_1e30(f, 20000);
    let orbit = Arc::new(hp_ref::reference_orbit(f, &loc, loc.max_iter, None));
    let dc = fz_core::Fexp::new(loc.spacing(h).m * 735.0, loc.spacing(h).e);
    let bla = fz_core::bla::build(&orbit, dc, &fz_core::bla::BlaOptions::GPU_F32).map(Arc::new);
    let mut fails = Vec::new();
    for (ty, target) in [(NumType::F32r, 16.0f32), (NumType::F32rBla, 16.0), (NumType::Dfexp, 16.0), (NumType::F32r, 33.0)] {
        let (g, _l) = gpu().unwrap();
        let r = g.r.upload_reference(orbit.clone(), bla.clone()).unwrap();
        let mut job = g.r.create_job(&deep_desc(&loc, w, h, r, ty), None).unwrap();
        let t0 = std::time::Instant::now();
        let p = g.r.run_to_end(&mut job, target).unwrap();
        eprintln!(
            "[ziel] {} {}×{} Ziel {target} ms: {} Submits, längster {:.2} ms, GPU {:.1} ms, Wand {:.1} ms",
            ty.key(),
            w,
            h,
            p.submits,
            p.gpu_ms_max,
            p.gpu_ms_total,
            t0.elapsed().as_secs_f64() * 1e3
        );
        if std::env::var("FZ_DEBUG_LOG").is_ok() {
            eprintln!("  {:?}", job.submit_log().iter().map(|&(b, a, ms)| format!("{b}/{a}/{ms:.1}")).collect::<Vec<_>>());
        }
        if p.gpu_ms_max > 1.25 * target as f64 {
            fails.push(format!("{} Ziel {target}: {:.2} ms", ty.key(), p.gpu_ms_max));
        }
    }
    assert!(fails.is_empty(), "Submit über Ziel + 25 %: {fails:?}");
}

/// Nach `Device::destroy` (wie im Engine-Test zum Geräteverlust) meldet der Kern `DeviceLost`, nicht
/// einen gewöhnlichen wgpu-Fehler: wgpu 30 ruft den Device-Lost-Rückruf dabei nicht auf, und die
/// Engine versuchte es sonst endlos weiter auf der GPU. Eigenes Gerät, das gemeinsame bleibt heil.
#[test]
fn destroyed_device_reports_lost() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let name = std::env::var("FZ_TEST_GPU").unwrap_or_else(|_| "NVIDIA".into());
    let Some(ctx) = fz_gpu::GpuContext::open_headless(crate::common::backend(), &name) else {
        return;
    };
    ctx.device.on_uncaptured_error(Arc::new(|e: wgpu::Error| eprintln!("[wgpu, erwartet] {}", e.to_string().lines().next().unwrap_or(""))));
    let r = fz_gpu::GpuRenderer::new(&ctx).expect("Renderer");
    let loc = Location::default_for(FormulaId::Mandelbrot);
    let mut job = r.create_job(&FrameDesc::standard(&loc, 64, 36), None).expect("Auftrag");
    r.run_to_end(&mut job, 8.0).expect("vor dem Zerstören");
    ctx.device.destroy();
    let mut job = r.create_job(&FrameDesc::standard(&loc, 64, 36), None).expect("Auftrag nach destroy");
    let e = r.step(&mut job, 8.0).expect_err("Schritt nach destroy");
    assert!(matches!(e, fz_gpu::GpuError::DeviceLost(_)), "{e:?}");
    assert!(r.is_lost());
    assert!(matches!(r.create_job(&FrameDesc::standard(&loc, 64, 36), None), Err(fz_gpu::GpuError::DeviceLost(_))));
}
