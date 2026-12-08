//! Stretch: BLA auf der GPU (Typ `fexp+bla`, Shader `fexp_bla.wgsl`).
//!
//! Die Tabelle wird wie in k5 (bla.rs, Radiusform mit c-Term) auf der CPU in FloatExp gebaut
//! und danach pro Eintrag in f32-Mantisse + i32-Exponent gepackt (32 Byte: A, B, R²).
//! Messung: `bla [--backends vulkan,dx12] [--scenes …] [--eps -24,-32] [--w 800 --h 450]`.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Instant;

use crate::bench::{k2_scene, SceneCfg};
use crate::bla::{BlaParams, BlaTable};
use crate::gpu::{self, Gpu, Vendor};
use crate::kernels::{fix_f32, shared_exp, NumType, ZE};
use crate::num::{FloatExp, Real};
use crate::scenes::Prepared;
use crate::truth::Method;
use crate::Args;

/// ε der GPU-Tabelle als Zweierexponent (Vorgabe 2^-24, passend zur f32-Mantisse)
pub static EPS_LOG2: AtomicI32 = AtomicI32::new(-24);

pub struct Packed {
    pub bytes: Vec<u8>,
    pub entries: usize,
    pub levels: usize,
    pub build_s: f64,
    pub eps_log2: i32,
}

fn push_f32(v: &mut Vec<u8>, x: f32) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn push_i32(v: &mut Vec<u8>, x: i32) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// Tabelle für den Orbit der Szene bauen und packen (Ebenen 1, 2, … hintereinander).
pub fn pack_table(prep: &Prepared) -> Packed {
    let eps_log2 = EPS_LOG2.load(Ordering::Relaxed);
    let t0 = Instant::now();
    let orb = prep.orbit.convert::<FloatExp>();
    let view = prep.view_as::<FloatExp>();
    let t = BlaTable::build(&orb, view.c_max(), &BlaParams::new(eps_log2));
    let mut bytes = Vec::with_capacity(t.entries() * 32);
    for k in 1..t.num_levels() {
        for e in t.level(k) {
            let (ax, ay, ae) = shared_exp(e.a);
            let (ax, ay, ae) = fix_f32(ax as f32, ay as f32, ae);
            let (bx, by, be) = shared_exp(e.b);
            let (bx, by, be) = fix_f32(bx as f32, by as f32, be);
            let (rm, re) = e.r2.to_mant_exp();
            let (rm, re) = if rm <= 0.0 {
                (0f32, ZE)
            } else {
                let f = rm as f32;
                if f >= 1.0 { (0.5, re as i32 + 1) } else { (f, re as i32) }
            };
            push_f32(&mut bytes, ax);
            push_f32(&mut bytes, ay);
            push_i32(&mut bytes, ae);
            push_i32(&mut bytes, be);
            push_f32(&mut bytes, bx);
            push_f32(&mut bytes, by);
            push_f32(&mut bytes, rm);
            push_i32(&mut bytes, re);
        }
    }
    let entries = bytes.len() / 32;
    if bytes.is_empty() {
        bytes = vec![0u8; 32];
    }
    Packed { bytes, entries, levels: t.num_levels(), build_s: t0.elapsed().as_secs_f64(), eps_log2 }
}

/// Stretch-Messung: fexp+bla auf den tiefen Szenen, Vergleich mit der CPU-Wahrheit.
pub fn cmd_bla(a: &Args) {
    let backends = a.list("--backends").unwrap_or_else(|| vec!["vulkan".into(), "dx12".into()]);
    let scenes = a
        .list("--scenes")
        .unwrap_or_else(|| ["m4e40", "m1e97", "m2e333", "m4e755", "m1e1135"].iter().map(|s| s.to_string()).collect());
    let eps_list: Vec<i32> = a.list("--eps").map(|v| v.iter().map(|s| s.parse().unwrap()).collect()).unwrap_or_else(|| vec![-24]);
    let (w, h) = (a.num("--w", 800usize), a.num("--h", 450usize));
    let png = !a.flag("--no-png");
    let vendor = Vendor::parse(&a.get("--gpu").unwrap_or_else(|| "nvidia".into()));
    if a.flag("--timing") {
        timing(&backends, &scenes, &eps_list, w, h, vendor, a.num("--reps", 5usize));
        return;
    }
    for b in backends {
        let Some(g) = Gpu::open(vendor, gpu::parse_backend(&b)) else {
            eprintln!("kein Adapter für {b}: übersprungen");
            continue;
        };
        let mut md = String::new();
        let _ = writeln!(md, "# GPU-BLA (fexp+bla) {} (Stand 2026-12-03)\n", g.label());
        let _ = writeln!(
            md,
            "| Szene | Zoom | Bild | ε | Tabelle | GPU-Zeit | Wand | Submits | Mrd. It/s (logisch) | Sprünge/Pixel | anderes n | fein / grob / **stabil** | \\|Δμ\\| p50 / p99 | CPU-Wahrheit (k5, 8 Threads) |\n|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|"
        );
        for key in &scenes {
            let method = if matches!(key.as_str(), "s1e12" | "m1e30" | "m4e40") { Method::Plain } else { Method::Bla };
            let key: &'static str = Box::leak(key.clone().into_boxed_str());
            for &eps in &eps_list {
                EPS_LOG2.store(eps, Ordering::Relaxed);
                let cfg = SceneCfg { key, w, h, stride: 1, method, zoom: None, maxiter: None };
                let (rows, _note) = k2_scene(&g, &cfg, &[NumType::FexpBla], png && eps == eps_list[0], 16.0);
                for r in &rows {
                    let a = r.acc.clone().unwrap_or_default();
                    let s = r.split.unwrap_or_default();
                    let _ = writeln!(
                        md,
                        "| {} | {} | {} | 2^{} | {} | **{:.0} ms** | {:.0} ms | {} | {:.1} | {:.0} | {:.2} % | {} / {} / **{}** | {:.1e} / {:.1e} | {} |",
                        r.scene,
                        r.zoom,
                        r.size,
                        eps,
                        r.note,
                        r.gpu_ms,
                        r.wall_ms,
                        r.submits,
                        r.rate / 1e9,
                        r.slow as f64 / (w * h) as f64,
                        100.0 * a.diff_share(),
                        s.fine,
                        s.coarse,
                        s.stable,
                        a.dmu_p50,
                        a.dmu_p99,
                        format!("{} {:.2} s", r.method.key(), r.cpu_s)
                    );
                }
                if g.is_lost() {
                    let _ = writeln!(md, "\n**GERÄTEVERLUST** – abgebrochen.");
                    break;
                }
            }
            if g.is_lost() {
                break;
            }
        }
        EPS_LOG2.store(-24, Ordering::Relaxed);
        let file = format!("output/bla_{}.md", g.label());
        std::fs::write(&file, &md).unwrap();
        println!("{md}");
        eprintln!("[bla] geschrieben: {file}");
    }
}

/// Reine Zeitmessung ohne Wahrheit und Chaos-Test (die CPU-Arbeit dazwischen lässt die GPU-Takte
/// fallen und verrauscht kurze Läufe): pro Szene ein Aufwärmlauf, dann `reps` Runden, in jeder
/// Runde jedes ε einmal (verschränkt). Ziel 16 ms, 2 Submits in der Schlange.
fn timing(backends: &[String], scenes: &[String], eps_list: &[i32], w: usize, h: usize, vendor: Vendor, reps: usize) {
    use crate::k2::{gpu_render, prepare, probe};
    use crate::kernels::pack_orbit;
    use crate::run::RunOpts;
    let ctxs: Vec<_> = scenes.iter().map(|k| prepare(k, w, h, None, None)).collect();
    for b in backends {
        let Some(g) = Gpu::open(vendor, gpu::parse_backend(b)) else {
            eprintln!("kein Adapter für {b}: übersprungen");
            continue;
        };
        let mut md = String::new();
        let _ = writeln!(md, "# GPU-BLA Zeitmessung {} ({w}×{h}, Ziel 16 ms, 2 Submits in der Schlange, {reps} Wiederholungen)\n", g.label());
        let _ = writeln!(md, "| Szene | ε | GPU min / Median | Wand min / Median | Submits | Sprünge/Pixel | Mrd. It/s (logisch, Median) |\n|---|---|---:|---:|---:|---:|---:|");
        let k = match g.kernel(NumType::FexpBla, None) {
            Ok(k) => k,
            Err(e) => {
                eprintln!("Kernel: {e}");
                continue;
            }
        };
        'scenes: for ctx in &ctxs {
            let orbit = pack_orbit(NumType::FexpBla, &ctx.prep.orbit, &ctx.sp);
            let o = RunOpts { target_ms: 16.0, inflight: 2, ..Default::default() };
            EPS_LOG2.store(eps_list[0], Ordering::Relaxed);
            if let Err(e) = probe(&g, &k, ctx, &orbit, 16.0) {
                eprintln!("Probe {}: {e}", ctx.scene.key);
                break;
            }
            let _ = gpu_render(&g, &k, ctx, &orbit, None, &o); // Aufwärmen
            let mut res: Vec<Vec<(f64, f64, usize, f64, f64)>> = vec![Vec::new(); eps_list.len()];
            for _ in 0..reps {
                for (i, &eps) in eps_list.iter().enumerate() {
                    EPS_LOG2.store(eps, Ordering::Relaxed);
                    let r = gpu_render(&g, &k, ctx, &orbit, None, &o);
                    if g.is_lost() || r.res.aborted.is_some() {
                        let _ = writeln!(md, "\n**Abbruch:** {:?}", r.res.aborted);
                        break 'scenes;
                    }
                    res[i].push((r.res.gpu_ms_total, r.res.wall_s * 1e3, r.res.submits, r.res.slow_steps as f64 / (w * h) as f64, r.rate()));
                }
            }
            for (i, &eps) in eps_list.iter().enumerate() {
                let v = &mut res[i];
                let med = |f: &dyn Fn(&(f64, f64, usize, f64, f64)) -> f64| {
                    let mut x: Vec<f64> = v.iter().map(f).collect();
                    x.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    (x[0], x[x.len() / 2])
                };
                let (gmin, gmed) = med(&|t| t.0);
                let (wmin, wmed) = med(&|t| t.1);
                let (_, rmed) = med(&|t| t.4);
                let _ = writeln!(
                    md,
                    "| {} | 2^{eps} | {gmin:.0} / **{gmed:.0} ms** | {wmin:.0} / {wmed:.0} ms | {} | {:.0} | {:.0} |",
                    ctx.scene.key,
                    v[0].2,
                    v[0].3,
                    rmed / 1e9
                );
            }
            eprintln!("[bla-zeit] {} fertig", ctx.scene.key);
        }
        EPS_LOG2.store(-24, Ordering::Relaxed);
        let file = format!("output/bla_zeit_{}.md", g.label());
        std::fs::write(&file, &md).unwrap();
        println!("{md}");
        eprintln!("[bla] geschrieben: {file}");
    }
}
