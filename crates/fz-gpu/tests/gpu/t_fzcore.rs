//! Vergleich mit den CPU-Renderern aus `fz-core` (Agent „Rechenkern CPU“): Standard-Weg
//! (`render::standard::standard_pixel`) und Deep-Weg (`reference::compute` + `render::deep`).
//! Zugleich ein Abgleich der beiden unabhängigen Lesarten der Spezifikation (Test-Referenz
//! `cpu_ref` gegen `fz-core`, beide f64).

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fz_core::frame::FrameSpec;
use fz_core::{FormulaId, FormulaKind, Location};
use fz_gpu::{FrameDesc, NumType};

use crate::common::{Px, gpu, par_map, px_of};
use crate::cpu_ref;
use crate::t_standard::differs;

#[test]
fn standard_matches_fz_core() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (64, 36);
    let mut rep = String::from("| Formel | GPU ≠ fz-core | Test-Referenz ≠ fz-core |\n|---|---:|---:|\n");
    let mut fails = Vec::new();
    for f in FormulaId::all() {
        let mut locs = vec![Location::default_for(f)];
        if f.info().julia_capable && locs[0].julia.is_none() {
            let mut l = Location::default_for(f);
            l.julia = Some(f.info().default_julia);
            locs.push(l);
        }
        for loc in locs {
            let (raw, _) = {
                let (g, _l) = gpu().unwrap();
                g.render(&FrameDesc::standard(&loc, w, h))
            };
            let frame = FrameSpec::new(&loc, w, h);
            let pts: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
            let core: Vec<Px> = par_map(pts.clone(), |(x, y)| px_of(&fz_core::render::standard::standard_pixel(&frame, x, y)));
            let mine: Vec<Px> = par_map(pts.clone(), |(x, y)| cpu_ref::pixel(&loc, cpu_ref::pixel_point(&loc, x, y, w, h)));
            let kind = f.info().kind;
            let tol = |a: &Px, b: &Px| differs(kind, a, b) && !((a.kind == 2 && b.kind == 1) || (a.kind == 1 && b.kind == 2));
            let g_c = raw.pixels.iter().zip(&core).filter(|(a, b)| tol(&px_of(a), b)).count();
            let m_c = mine.iter().zip(&core).filter(|(a, b)| differs(kind, a, b)).count();
            let name = format!("{}{}", f.key(), if loc.julia.is_some() && f.info().julia_capable { "/julia" } else { "" });
            let n = pts.len() as f64;
            let _ = writeln!(rep, "| {name} | {:.2} % | {:.2} % |", 100.0 * g_c as f64 / n, 100.0 * m_c as f64 / n);
            // grobe Grenze (Chaos und f32-Grenzen siehe t_standard); deutet auf eine andere Lesart hin
            if g_c as f64 > 0.08 * n || (m_c as f64 > 0.02 * n && kind != FormulaKind::Lyapunov) {
                fails.push(name);
            }
        }
    }
    eprintln!("[fz-core] Standard-Weg 64×36:\n{rep}");
    assert!(fails.is_empty(), "Abweichung zu fz-core: {fails:?}");
}

#[test]
fn deep_matches_fz_core() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    // Referenz aus fz_core::reference::compute (wie in der Engine); GPU und CPU-Renderer (fz-core,
    // ohne BLA) jeweils gegen die dashu-Wahrheit an jedem 3. Pixel. Die GPU darf nicht deutlich
    // schlechter sein als der CPU-Renderer.
    let (w, h) = (96, 54);
    let mut rep = String::from("| Formel | Typ | Stichproben | GPU ≠ Wahrheit | fz-core CPU ≠ Wahrheit | GPU ≠ CPU |\n|---|---|---:|---:|---:|---:|\n");
    let mut fails = Vec::new();
    for f in [FormulaId::Mandelbrot, FormulaId::Multibrot3, FormulaId::BurningShip] {
        let l = crate::t_deep::LOCATIONS.iter().find(|l| l.0 == f && l.3 > 90.0).unwrap();
        let mut loc = Location::from_decimal(f, l.1, l.2, l.3).unwrap();
        loc.ensure_precision(4320);
        loc.max_iter = 10_000;
        let frame = FrameSpec::new(&loc, w, h);
        let cancel = AtomicBool::new(false);
        let point = fz_core::hp::RefPoint::center_of(&loc);
        let reference = fz_core::reference::compute(f, &point, &loc, &fz_core::reference::OrbitOptions::new(loc.max_iter), &cancel, &fz_core::frame::no_progress)
            .expect("Referenz");
        let ctx = fz_core::render::deep::DeepContext::new(&frame, &reference, None);
        let truth = crate::t_deep::truth_samples(&loc, w, h, 3);
        let core: Vec<Option<u64>> = par_map(truth.clone(), |(x, y, _)| {
            let p = ctx.pixel(x, y, &cancel);
            (p.flags & fz_core::types::flags::ESCAPED != 0).then_some(p.n as u64)
        });
        let c_t = core.iter().zip(&truth).filter(|(c, t)| **c != t.2).count();
        let bla = if f.info().bla {
            fz_core::bla::build(&reference.orbit, fz_core::bla::dc_max_for(&frame, &reference), &fz_core::bla::BlaOptions::GPU_F32).map(Arc::new)
        } else {
            None
        };
        for ty in [NumType::F32r, NumType::Dfexp, NumType::F32rBla] {
            if ty.has_bla() && bla.is_none() {
                continue;
            }
            let (g, lk) = gpu().unwrap();
            let r = g.r.upload_reference(reference.orbit.clone(), bla.clone()).unwrap();
            let mut d = crate::t_deep::deep_desc(&loc, w, h, r, ty);
            d.ref_offset = Some(reference.offset_from(&loc));
            let (raw, _) = g.render(&d);
            drop(lk);
            let gpu_n: Vec<Option<u64>> = truth
                .iter()
                .map(|&(x, y, _)| {
                    let p = raw.get(x, y);
                    (p.flags & fz_core::types::flags::ESCAPED != 0).then_some(p.n as u64)
                })
                .collect();
            let g_t = gpu_n.iter().zip(&truth).filter(|(g, t)| **g != t.2).count();
            let g_c = gpu_n.iter().zip(&core).filter(|(g, c)| g != c).count();
            let _ = writeln!(rep, "| {} | {} | {} | {g_t} | {c_t} | {g_c} |", f.key(), ty.key(), truth.len());
            // dfexp (48 Bit) ≈ CPU f64 (53 Bit); f32-Mantisse darf mehr abweichen (Chaos, K2/K3)
            let factor = if ty.is_df() { 2.0 } else { 6.0 };
            if g_t as f64 > factor * c_t as f64 + 0.05 * truth.len() as f64 {
                fails.push(format!("{} {}: GPU {g_t} / CPU {c_t}", f.key(), ty.key()));
            }
        }
    }
    eprintln!("[fz-core] Deep-Weg 1e30, {w}×{h}, Referenz aus fz_core::reference::compute:\n{rep}");
    assert!(fails.is_empty(), "GPU deutlich schlechter als fz-core: {fails:?}");
}

#[test]
#[ignore]
fn debug_deep_vs_fz_core() {
    let f = FormulaId::Mandelbrot;
    let (w, h) = (96, 54);
    let l = crate::t_deep::LOCATIONS.iter().find(|l| l.0 == f && l.3 > 90.0).unwrap();
    let mut loc = Location::from_decimal(f, l.1, l.2, l.3).unwrap();
    loc.ensure_precision(4320);
    loc.max_iter = 10_000;
    let frame = FrameSpec::new(&loc, w, h);
    let cancel = AtomicBool::new(false);
    let point = fz_core::hp::RefPoint::center_of(&loc);
    let reference = fz_core::reference::compute(f, &point, &loc, &fz_core::reference::OrbitOptions::new(loc.max_iter), &cancel, &fz_core::frame::no_progress).unwrap();
    let mine = Arc::new(crate::hp_ref::reference_orbit(f, &loc, loc.max_iter, None));
    eprintln!("fz-core Orbit: {} Einträge, Periode {:?}, entkommen {:?}, Versatz {:?}", reference.orbit.z.len(), reference.orbit.period, reference.orbit.escaped_at, reference.offset_from(&loc));
    eprintln!("Test-Orbit:    {} Einträge, entkommen {:?}", mine.z.len(), mine.escaped_at);
    for i in [1usize, 2, 100, 1000] {
        if i < mine.z.len() && i < reference.orbit.z.len() {
            eprintln!("  Z_{i}: fz-core {:?} / Test {:?}", reference.orbit.z[i].to_f64(), mine.z[i].to_f64());
        }
    }
    let ctx = fz_core::render::deep::DeepContext::new(&frame, &reference, None);
    let (g, _lk) = gpu().unwrap();
    let r1 = g.r.upload_reference(reference.orbit.clone(), None).unwrap();
    let r2 = g.r.upload_reference(mine.clone(), None).unwrap();
    let a = g.render(&crate::t_deep::deep_desc(&loc, w, h, r1, NumType::Dfexp)).0;
    let b = g.render(&crate::t_deep::deep_desc(&loc, w, h, r2, NumType::Dfexp)).0;
    let prec = loc.frac_bits as usize + 64;
    let mut shown = 0;
    let mut ab = 0;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            ab += usize::from(a.pixels[i].n != b.pixels[i].n);
            let c = ctx.pixel(x, y, &cancel);
            if c.n != a.pixels[i].n && shown < 8 && x % 7 == 3 {
                shown += 1;
                let (re, im) = crate::hp_ref::pixel_hp(&loc, x as f64, y as f64, w, h, prec);
                let t = crate::hp_ref::direct_n(f, &re, &im, loc.max_iter);
                eprintln!("({x},{y}) Wahrheit {t:?} | fz-core CPU {} | GPU dfexp (fz-core-Orbit) {} | GPU dfexp (Test-Orbit) {}", c.n, a.pixels[i].n, b.pixels[i].n);
            }
        }
    }
    eprintln!("GPU mit fz-core-Orbit ≠ GPU mit Test-Orbit: {ab} Pixel");
}

#[test]
#[ignore]
fn debug_deep_truth_counts() {
    let f = FormulaId::Mandelbrot;
    let (w, h) = (96, 54);
    let l = crate::t_deep::LOCATIONS.iter().find(|l| l.0 == f && l.3 > 90.0).unwrap();
    let mut loc = Location::from_decimal(f, l.1, l.2, l.3).unwrap();
    loc.ensure_precision(4320);
    loc.max_iter = 10_000;
    let frame = FrameSpec::new(&loc, w, h);
    let cancel = AtomicBool::new(false);
    let point = fz_core::hp::RefPoint::center_of(&loc);
    let reference = fz_core::reference::compute(f, &point, &loc, &fz_core::reference::OrbitOptions::new(loc.max_iter), &cancel, &fz_core::frame::no_progress).unwrap();
    let ctx = fz_core::render::deep::DeepContext::new(&frame, &reference, None);
    eprintln!("fz-core Zahlentyp: {:?}", ctx.mode());
    let (g, lk) = gpu().unwrap();
    let r1 = g.r.upload_reference(reference.orbit.clone(), None).unwrap();
    let a = g.render(&crate::t_deep::deep_desc(&loc, w, h, r1, NumType::Dfexp)).0;
    drop(lk);
    let truth = crate::t_deep::truth_samples(&loc, w, h, 3);
    let (mut g_t, mut c_t, mut g_c) = (0, 0, 0);
    for &(x, y, t) in &truth {
        let gp = a.get(x, y);
        let gn = if gp.flags & 1 != 0 { Some(gp.n as u64) } else { None };
        let cp = ctx.pixel(x, y, &cancel);
        let cn = if cp.flags & 1 != 0 { Some(cp.n as u64) } else { None };
        g_t += usize::from(gn != t);
        c_t += usize::from(cn != t);
        g_c += usize::from(gn != cn);
    }
    eprintln!("{} Stichproben: GPU dfexp ≠ Wahrheit {g_t}, fz-core CPU ≠ Wahrheit {c_t}, GPU ≠ CPU {g_c}", truth.len());
}
