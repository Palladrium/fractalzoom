//! bench: ganze Messreihe pro Backend (NVIDIA), Markdown nach output/bench_<gerät>.md.
//! compat: Kompatibilitätsprüfung (AMD-iGPU): läuft jeder Typ, stimmt er mit der CPU überein.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use crate::compare::{compare, split_by_chaos, Acc, ChaosSplit};
use crate::gpu::{self, Gpu, Vendor};
use crate::image::{self, Px};
use crate::k2::{prepare, run_type, Ctx};
use crate::kernels::{NumType, ALL_TYPES};
use crate::run::RunOpts;
use crate::truth::{self, Method};
use crate::Args;

pub struct SceneCfg {
    pub key: &'static str,
    pub w: usize,
    pub h: usize,
    pub stride: usize,
    pub method: Method,
    pub zoom: Option<&'static str>,
    pub maxiter: Option<u64>,
}

const fn sc(key: &'static str, w: usize, h: usize, stride: usize, method: Method) -> SceneCfg {
    SceneCfg { key, w, h, stride, method, zoom: None, maxiter: None }
}

pub fn k2_scenes(quick: bool) -> Vec<SceneCfg> {
    if quick {
        return vec![sc("s1e12", 800, 450, 1, Method::Plain), sc("m4e40", 800, 450, 1, Method::Plain)];
    }
    vec![
        sc("s1e12", 800, 450, 1, Method::Plain),
        sc("m1e30", 800, 450, 1, Method::Plain),
        sc("m4e40", 800, 450, 1, Method::Plain),
        sc("m1e97", 800, 450, 3, Method::Plain),
        sc("m2e333", 800, 450, 1, Method::Bla),
        sc("m4e755", 400, 225, 1, Method::Bla),
        sc("m1e1135", 400, 225, 1, Method::Bla),
    ]
}

/// Ergebnis eines Typs auf einer Szene (für Tabellen und die Leiter).
pub struct Row {
    pub scene: String,
    pub zoom: String,
    pub size: String,
    pub ty: NumType,
    pub rate: f64,
    pub gpu_ms: f64,
    pub wall_ms: f64,
    pub submits: usize,
    pub acc: Option<Acc>,
    pub split: Option<ChaosSplit>,
    pub error: Option<String>,
    pub cpu_rate: f64,
    /// CPU-Zeit der Wahrheit (k5, 8 Threads) und Methode
    pub cpu_s: f64,
    pub method: Method,
    /// Zähler ctr.slow (f32r: langsame Schritte, fexp+bla: Sprünge)
    pub slow: u64,
    /// Zusatzinfo (BLA-Tabelle)
    pub note: String,
}

/// K2 für eine Szene: alle Typen, Wahrheit, Chaos-Klassen für die Pixel, an denen ein Typ abweicht.
pub fn k2_scene(g: &Gpu, cfg: &SceneCfg, types: &[NumType], png: bool, target_ms: f64) -> (Vec<Row>, String) {
    let mut md = String::new();
    let ctx: Ctx = prepare(cfg.key, cfg.w, cfg.h, cfg.zoom.map(String::from), cfg.maxiter);
    let full = cfg.stride == 1;
    let idx = truth::strided(cfg.w, cfg.h, cfg.stride);
    let sel = if full { "full".to_string() } else { format!("s{}", cfg.stride) };
    let tr = crate::k2::truth_for(&ctx, &idx, &sel, cfg.method);
    let cpu_rate = if tr.seconds > 0.0 { tr.iters as f64 / tr.seconds } else { 0.0 };
    let o = RunOpts { target_ms, ..Default::default() };
    let mut results = Vec::new();
    for &ty in types {
        let r = run_type(g, ty, &ctx, &idx, full, Some(&tr.px), &o);
        if let Some(gr) = &r.run {
            eprintln!(
                "[bench] {} {} {}: {:.2} Mrd. It/s, GPU {:.0} ms, {} Submits; {}",
                g.label(),
                cfg.key,
                ty.key(),
                gr.rate() / 1e9,
                gr.res.gpu_ms_total,
                gr.res.submits,
                r.acc.as_ref().map(|a| a.summary()).unwrap_or_default()
            );
        } else {
            eprintln!("[bench] {} {} {}: {}", g.label(), cfg.key, ty.key(), r.error.clone().unwrap_or_default());
        }
        let lost = g.is_lost();
        results.push(r);
        if lost {
            break;
        }
    }
    // Chaos-Klassen nur für Pixel, an denen irgendein Typ abweicht
    let union: Vec<usize> = (0..idx.len())
        .filter(|&q| results.iter().any(|r| r.run.as_ref().is_some_and(|gr| gr.px[q].n != -2 && gr.px[q].n != tr.px[q].n)))
        .collect();
    let t0 = Instant::now();
    let sub: Vec<u32> = union.iter().map(|&q| idx[q]).collect();
    let cls_sub = if sub.is_empty() { Vec::new() } else { truth::chaos_points(&ctx.scene, &ctx.prep, &sub, cfg.method) };
    let mut cls = vec![0u8; idx.len()];
    for (j, &q) in union.iter().enumerate() {
        cls[q] = cls_sub[j];
    }
    eprintln!("[bench] Chaos-Test für {} Pixel: {:.1} s", sub.len(), t0.elapsed().as_secs_f64());
    let mmin = image::mu_min(&tr.px);
    if png && full {
        let p = PathBuf::from(format!("output/{}_cpu.png", cfg.key));
        image::write_png(&p, &tr.px, cfg.w, cfg.h, 0.6, mmin).unwrap();
    }
    let mut rows = Vec::new();
    for r in results {
        let mut row = Row {
            scene: cfg.key.to_string(),
            zoom: ctx.scene.zoom.to_string(),
            size: if full { format!("{}×{}", cfg.w, cfg.h) } else { format!("{}×{} (jedes {}. Pixel)", cfg.w, cfg.h, cfg.stride) },
            ty: r.ty,
            rate: 0.0,
            gpu_ms: 0.0,
            wall_ms: 0.0,
            submits: 0,
            acc: r.acc.clone(),
            split: None,
            error: r.error.clone(),
            cpu_rate,
            cpu_s: tr.seconds,
            method: cfg.method,
            slow: 0,
            note: String::new(),
        };
        if let Some(gr) = &r.run {
            row.rate = gr.rate();
            row.gpu_ms = gr.res.gpu_ms_total;
            row.wall_ms = gr.res.wall_s * 1e3;
            row.submits = gr.res.submits;
            row.slow = gr.res.slow_steps as u64;
            row.note = gr.info.clone();
            row.split = Some(split_by_chaos(&gr.px, &tr.px, &cls));
            if png && full {
                let base = format!("output/{}_{}_{}", cfg.key, r.ty.key(), gpu::backend_key(g.backend));
                image::write_png(&PathBuf::from(format!("{base}.png")), &gr.px, cfg.w, cfg.h, 0.6, mmin).unwrap();
                image::write_diff_png(&PathBuf::from(format!("{base}_diff.png")), &gr.px, &tr.px, cfg.w, cfg.h, Some(&cls)).unwrap();
            }
        }
        rows.push(row);
    }
    let _ = writeln!(
        md,
        "Szene {} (Zoom {}, {}, maxiter {}, Referenz {} It.), Wahrheit {} ({}), CPU k5 8 Threads: {:.2} Mrd. It/s{}",
        cfg.key,
        ctx.scene.zoom,
        rows.first().map(|r| r.size.clone()).unwrap_or_default(),
        ctx.scene.maxiter,
        ctx.prep.orbit.len_iters(),
        cfg.method.key(),
        if tr.cached { "Cache" } else { "neu gerechnet" },
        cpu_rate / 1e9,
        if cfg.method == Method::Bla { " (mit BLA, logische Iterationen)" } else { "" }
    );
    (rows, md)
}

pub fn row_md(r: &Row) -> String {
    match (&r.error, &r.acc) {
        (Some(e), _) if r.submits == 0 => format!("| {} | {} | {} | {} | – | – | – | – | – | – | {} |", r.scene, r.zoom, r.size, r.ty.key(), e),
        _ => {
            let a = r.acc.clone().unwrap_or_default();
            let s = r.split.unwrap_or_default();
            format!(
                "| {} | {} | {} | {} | **{:.2}** | {:.0} ms | {} | {:.2} % | {} / {} / **{}** | {:.1e} / {:.1e} | {} |",
                r.scene,
                r.zoom,
                r.size,
                r.ty.key(),
                r.rate / 1e9,
                r.gpu_ms,
                r.submits,
                100.0 * a.diff_share(),
                s.fine,
                s.coarse,
                s.stable,
                a.dmu_p50,
                a.dmu_p99,
                r.error.clone().unwrap_or_else(|| "ok".into())
            )
        }
    }
}

pub const ROW_HEAD: &str = "| Szene | Zoom | Bild | Typ | Mrd. Pixel-It/s | GPU-Zeit | Submits | anderes n | davon fein / grob / **stabil** | \\|Δμ\\| p50 / p99 | Status |\n|---|---|---|---|---:|---:|---:|---:|---:|---:|---|";

/// f32-Bereich: Ort von m4e40, flacher gezoomt (bei m1e30 tiefer liegt nur das Innere des Minibrots).
pub fn f32_range(g: &Gpu) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "{ROW_HEAD}");
    for z in ["1e33", "1e35", "5e35", "1e36", "1.4e36", "3e36"] {
        let cfg = SceneCfg { key: "m4e40", w: 400, h: 225, stride: 1, method: Method::Plain, zoom: Some(z), maxiter: None };
        let (rows, _) = k2_scene(g, &cfg, &[NumType::F32, NumType::F32r], false, 16.0);
        for r in &rows {
            let _ = writeln!(md, "{}", row_md(r));
        }
    }
    md
}

fn header(g: &Gpu) -> String {
    format!(
        "GPU: {} | Backend: {:?} | Treiber: {} {} | wgpu 30.0.2 | SHADER_F64: {} | Zeitstempel: {} (Periode {:.3} ns) | fma fused: {}",
        g.info.name,
        g.backend,
        g.info.driver,
        g.info.driver_info,
        g.has_f64,
        g.has_ts,
        g.ts_period_ns,
        g.fma_fused
    )
}

pub fn cmd_bench(a: &Args) {
    let backends = a.list("--backends").unwrap_or_else(|| vec!["vulkan".into(), "dx12".into()]);
    let quick = a.flag("--quick");
    let parts: Vec<String> = a.list("--parts").unwrap_or_else(|| vec!["k2".into(), "range".into(), "k3".into()]);
    let types: Vec<NumType> = a.list("--type").map(|v| v.iter().map(|s| NumType::parse(s)).collect()).unwrap_or_else(|| ALL_TYPES.to_vec());
    let scenes_sel = a.list("--scenes");
    for b in backends {
        let Some(g) = Gpu::open(Vendor::Nvidia, gpu::parse_backend(&b)) else {
            eprintln!("Kein NVIDIA-Adapter für {b}: übersprungen");
            continue;
        };
        let t0 = Instant::now();
        let mut md = String::new();
        let _ = writeln!(md, "# K2/K3-Messung {} (Stand {})\n\n{}\n", g.label(), "2026-12-03", header(&g));
        if parts.iter().any(|p| p == "k2") {
            let _ = writeln!(md, "## K2: Zahlentypen (Ziel 16 ms pro Submit)\n");
            let mut all_rows = Vec::new();
            let mut notes = String::new();
            for cfg in k2_scenes(quick) {
                if let Some(sel) = &scenes_sel {
                    if !sel.iter().any(|s| s == cfg.key) {
                        continue;
                    }
                }
                let (rows, note) = k2_scene(&g, &cfg, &types, !a.flag("--no-png"), 16.0);
                notes.push_str(&format!("- {note}\n"));
                all_rows.extend(rows);
                if g.is_lost() {
                    break;
                }
            }
            let _ = writeln!(md, "{ROW_HEAD}");
            for r in &all_rows {
                let _ = writeln!(md, "{}", row_md(r));
            }
            let _ = writeln!(md, "\n{notes}");
        }
        if parts.iter().any(|p| p == "range") && !g.is_lost() {
            let _ = writeln!(md, "## K2: Bereichsgrenze von f32 (Ort m4e40, flacher gezoomt, 400×225, maxiter 200.000)\n");
            md.push_str(&f32_range(&g));
            md.push('\n');
        }
        if parts.iter().any(|p| p == "k3") && !g.is_lost() {
            let _ = writeln!(md, "## K3: fortsetzbare Dispatches\n");
            md.push_str(&crate::k3::k3_series(&g, quick));
        }
        let _ = writeln!(md, "\nLaufzeit dieses Teils: {:.0} s", t0.elapsed().as_secs_f64());
        if g.is_lost() {
            let _ = writeln!(md, "\n**GERÄTEVERLUST** – Messung abgebrochen.");
        }
        let file = format!("output/bench_{}{}.md", g.label(), a.get("--suffix").map(|s| format!("_{s}")).unwrap_or_default());
        std::fs::write(&file, &md).unwrap();
        println!("{md}");
        eprintln!("[bench] geschrieben: {file}");
    }
}

/// Kompatibilitätsprüfung: jeder Typ und jedes Backend auf kleinen Bildern gegen die CPU.
pub fn cmd_compat(a: &Args) {
    let vendor = Vendor::parse(&a.get("--gpu").unwrap_or_else(|| "amd".into()));
    let mut md = String::new();
    let _ = writeln!(md, "# Kompatibilität {}\n", vendor.key());
    let _ = writeln!(md, "| Backend | Typ | Szene | Status | anderes n | davon stabil | \\|Δμ\\| p99 | GPU-Zeit | Wandzeit |\n|---|---|---|---|---:|---:|---:|---:|---:|");
    let types: Vec<NumType> = ALL_TYPES.iter().copied().chain([NumType::FexpBla]).collect();
    for b in ["vulkan", "dx12"] {
        if gpu::LOST_ANY.load(std::sync::atomic::Ordering::SeqCst) {
            let _ = writeln!(md, "
**Nach dem Geräteverlust keine weiteren Läufe auf diesem Gerät.**");
            break;
        }
        let Some(g) = Gpu::open(vendor, gpu::parse_backend(b)) else {
            let _ = writeln!(md, "| {b} | – | – | kein Adapter | | | | | |");
            continue;
        };
        let _ = writeln!(md, "\n{}\n", header(&g));
        for (key, w, h, m) in [("s1e12", 160, 90, Method::Plain), ("m4e40", 160, 90, Method::Plain), ("m2e333", 96, 54, Method::Bla)] {
            let cfg = SceneCfg { key, w, h, stride: 1, method: m, zoom: None, maxiter: None };
            let t0 = Instant::now();
            let (rows, _) = k2_scene(&g, &cfg, &types, false, 16.0);
            let wall = t0.elapsed().as_secs_f64();
            for r in rows {
                let a = r.acc.clone().unwrap_or_default();
                let s = r.split.unwrap_or_default();
                let status = match &r.error {
                    Some(e) => e.clone(),
                    None => "läuft".into(),
                };
                let _ = writeln!(
                    md,
                    "| {b} | {} | {key} {w}×{h} | {} | {} | {} | {:.1e} | {:.1} ms | ({:.1} s für alle Typen dieser Szene) |",
                    r.ty.key(),
                    status,
                    if r.submits > 0 { format!("{:.2} %", 100.0 * a.diff_share()) } else { "–".into() },
                    if r.submits > 0 { s.stable.to_string() } else { "–".into() },
                    a.dmu_p99,
                    r.gpu_ms,
                    wall
                );
            }
            if g.is_lost() {
                let _ = writeln!(md, "\n**GERÄTEVERLUST auf {b}** – abgebrochen.");
                break;
            }
        }
    }
    std::fs::write(format!("output/compat_{}.md", vendor.key()), &md).unwrap();
    println!("{md}");
}

#[allow(dead_code)]
pub fn px_of(v: &[(i32, f32)]) -> Vec<Px> {
    crate::k2::to_px(v)
}

#[allow(dead_code)]
pub fn acc_of(g: &[Px], c: &[Px]) -> Acc {
    compare(g, c)
}
