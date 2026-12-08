//! K3: Messreihen zum fortsetzbaren Dispatch (Zielzeit, One-shot, Kompaktierung,
//! Fertig-Erkennung, Zwischenstände für die progressive Anzeige).

use std::fmt::Write as _;
use std::path::PathBuf;

use crate::gpu::{self, Gpu};
use crate::image;
use crate::k2::{gpu_render, open_from, prepare, Ctx, GpuRun};
use crate::kernels::{pack_orbit, NumType};
use crate::run::RunOpts;
use crate::truth;
use crate::Args;

fn line(label: &str, r: &GpuRun) -> String {
    let res = &r.res;
    let n = res.recs.len().max(1) as f64;
    let mean = res.gpu_ms_total / n;
    let wall_ms = res.wall_s * 1e3;
    let over = wall_ms - res.gpu_ms_total;
    let bmax = res.recs.iter().map(|x| x.budget).max().unwrap_or(0);
    format!(
        "| {label} | {} | {:.1} ms | {:.1} ms | {:+.1} ms ({:+.1} %) | {:.2} / {:.2} ms | {:.3} ms | {} | {} | {:.2} |{}",
        res.submits,
        res.gpu_ms_total,
        wall_ms,
        over,
        100.0 * over / res.gpu_ms_total.max(1e-9),
        mean,
        res.gpu_ms_max,
        if res.recs.is_empty() { 0.0 } else { (wall_ms - res.gpu_ms_total) / n },
        bmax,
        res.halvings,
        r.rate() / 1e9,
        res.aborted.as_ref().map(|a| format!(" ABBRUCH: {a}")).unwrap_or_default()
    )
}

const HEAD: &str = "| Variante | Submits | GPU-Summe | Wand | Wand − GPU | Ø / max Submit (GPU) | Overhead/Submit | max Budget | Halbierungen | Mrd. It/s |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|";

/// Alle K3-Reihen für ein Gerät; Ergebnis als Markdown.
pub fn k3_series(g: &Gpu, quick: bool) -> String {
    let mut md = String::new();
    let label = g.label();
    // --- A: Zielzeit-Reihe ---
    let (w, h) = (800, 450);
    let ctx = prepare("m4e40", w, h, None, None);
    let _ = writeln!(md, "### K3-A Zielzeit pro Submit ({label}, m4e40 800×450, Kompaktierung an, 1 Submit in der Schlange)\n");
    let _ = writeln!(md, "{HEAD}");
    for ty in [NumType::F32r, NumType::Dfexp] {
        let k = match g.kernel(ty, None) {
            Ok(k) => k,
            Err(e) => {
                let _ = writeln!(md, "| {} | Fehler: {e} |", ty.key());
                continue;
            }
        };
        let orbit = pack_orbit(ty, &ctx.prep.orbit, &ctx.sp);
        let _ = crate::k2::probe(g, &k, &ctx, &orbit, 16.0);
        let targets: &[f64] = if quick { &[16.0] } else { &[8.0, 16.0, 33.0, 100.0] };
        for &t in targets {
            let o = RunOpts { target_ms: t, ..Default::default() };
            let r = gpu_render(g, &k, &ctx, &orbit, None, &o);
            let _ = writeln!(md, "{}", line(&format!("{} Ziel {t} ms", ty.key()), &r));
            if g.is_lost() {
                return md;
            }
        }
    }
    // --- B: One-shot gegen fortsetzbar (nur kleine, gemessene Arbeit) ---
    let _ = writeln!(md, "\n### K3-B One-shot (ein Dispatch, Budget = maxiter) gegen fortsetzbar (Ziel 16 ms), {label}\n");
    let _ = writeln!(md, "Nur Fälle, deren fortsetzbare GPU-Summe unter 120 ms liegt (Sicherheitsregel).\n");
    let _ = writeln!(md, "| Fall | fortsetzbar: Submits | GPU-Summe | Wand | One-shot: GPU | Wand | GPU-Mehrzeit fortsetzbar | Wand-Mehrzeit |\n|---|---:|---:|---:|---:|---:|---:|---:|");
    for (key, ty, w, h) in [
        ("s1e12", NumType::F32, 800, 450),
        ("s1e12", NumType::F32r, 800, 450),
        ("s1e12", NumType::Fexp, 800, 450),
        ("m1e30", NumType::F32, 800, 450),
        ("m1e30", NumType::F32r, 800, 450),
        ("m1e30", NumType::F32, 400, 225),
        ("m4e40", NumType::F32r, 400, 225),
    ] {
        let c = prepare(key, w, h, None, None);
        let Ok(k) = g.kernel(ty, None) else { continue };
        let orbit = pack_orbit(ty, &c.prep.orbit, &c.sp);
        let _ = crate::k2::probe(g, &k, &c, &orbit, 16.0);
        let rs = gpu_render(g, &k, &c, &orbit, None, &RunOpts { target_ms: 16.0, ..Default::default() });
        if rs.res.gpu_ms_total > 120.0 || rs.res.aborted.is_some() {
            let _ = writeln!(md, "| {key} {} {w}×{h} | {} | {:.1} ms | – | (zu groß für One-shot) | | | |", ty.key(), rs.res.submits, rs.res.gpu_ms_total);
            continue;
        }
        let r1 = gpu_render(g, &k, &c, &orbit, None, &RunOpts { one_shot: true, ..Default::default() });
        let _ = writeln!(
            md,
            "| {key} {} {w}×{h} | {} | {:.1} ms | {:.1} ms | {:.1} ms | {:.1} ms | {:+.1} % | {:+.1} % |",
            ty.key(),
            rs.res.submits,
            rs.res.gpu_ms_total,
            rs.res.wall_s * 1e3,
            r1.res.gpu_ms_total,
            r1.res.wall_s * 1e3,
            100.0 * (rs.res.gpu_ms_total / r1.res.gpu_ms_total - 1.0),
            100.0 * (rs.res.wall_s / r1.res.wall_s - 1.0)
        );
    }
    // --- C/D: Kompaktierung und Fertig-Erkennung ---
    let _ = writeln!(md, "\n### K3-C/D Kompaktierung und Fertig-Erkennung ({label}, m4e40 800×450, f32r, Ziel 16 ms)\n");
    let _ = writeln!(md, "{HEAD}");
    if let Ok(k) = g.kernel(NumType::F32r, None) {
        let orbit = pack_orbit(NumType::F32r, &ctx.prep.orbit, &ctx.sp);
        let variants: Vec<(&str, RunOpts)> = vec![
            ("kompaktiert, Readback nach jedem Submit", RunOpts { target_ms: 16.0, ..Default::default() }),
            ("ohne Kompaktierung (alle Pixel pro Dispatch)", RunOpts { target_ms: 16.0, compact: false, ..Default::default() }),
            ("kompaktiert, 2 Submits in der Schlange", RunOpts { target_ms: 16.0, inflight: 2, ..Default::default() }),
            ("kompaktiert, 3 Submits in der Schlange", RunOpts { target_ms: 16.0, inflight: 3, ..Default::default() }),
            ("kompaktiert, 2 in der Schlange, Ziel 33 ms", RunOpts { target_ms: 33.0, inflight: 2, ..Default::default() }),
        ];
        for (name, o) in variants {
            let r = gpu_render(g, &k, &ctx, &orbit, None, &o);
            let _ = writeln!(md, "{}", line(name, &r));
        }
        // --- F: Zwischenstände (progressive Anzeige) ---
        let o = RunOpts { target_ms: 16.0, snapshots_at: vec![3, 6, 10, 15], ..Default::default() };
        let r = gpu_render(g, &k, &ctx, &orbit, None, &o);
        let tr = truth::truth(&ctx.scene, &ctx.prep, &truth::strided(w, h, 1), "full", truth::Method::Plain);
        let mm = image::mu_min(&tr.px);
        let _ = writeln!(md, "\n### K3-F Zwischenstände für die progressive Anzeige ({label}, m4e40, f32r, Ziel 16 ms)\n");
        let _ = writeln!(md, "| nach Submit | fertige Pixel | Bild |\n|---:|---:|---|");
        for s in &r.res.snapshots {
            let px = crate::k2::to_px(&s.out);
            let done = px.iter().filter(|p| p.n != -2).count();
            let file = format!("output/progress_{}_{:02}.png", gpu::backend_key(g.backend), s.after_submit);
            image::write_png(&PathBuf::from(&file), &px, w, h, 0.6, mm).unwrap();
            let _ = writeln!(md, "| {} | {:.1} % | `{}` |", s.after_submit, 100.0 * done as f64 / px.len() as f64, file);
        }
        let _ = writeln!(md, "| {} (fertig) | 100 % | |", r.res.submits);
        // Verlauf des Budgets (erste Submits)
        let _ = writeln!(md, "\nBudget-Verlauf (Submit: Budget, aktive Pixel danach, GPU-ms):\n");
        let mut s = String::new();
        for (i, x) in r.res.recs.iter().enumerate() {
            let _ = write!(s, "{}: {}, {}, {:.1}; ", i + 1, x.budget, x.active_after, x.gpu_ms);
        }
        let _ = writeln!(md, "`{s}`");
        // --- G: grobe Vorschau zuerst (jedes 4. Pixel in x und y), danach der Rest ---
        let grid: Vec<u32> = (0..h).step_by(4).flat_map(|j| (0..w).step_by(4).map(move |i| (j * w + i) as u32)).collect();
        let rest: Vec<u32> = (0..(w * h) as u32).filter(|&q| (q as usize % w) % 4 != 0 || (q as usize / w) % 4 != 0).collect();
        let _ = writeln!(md, "\n### K3-G Grobe Vorschau zuerst ({label}, m4e40 800×450, f32r, Ziel 16 ms, 2 Submits in der Schlange)\n");
        let _ = writeln!(md, "| Phase | Pixel | Submits | GPU-Summe | Wand (ohne Puffer-Aufbau) | Puffer-Aufbau |\n|---|---:|---:|---:|---:|---:|");
        let o2 = RunOpts { target_ms: 16.0, inflight: 2, ..Default::default() };
        let mut tot = 0.0;
        for (name, sel) in [("1: jedes 4. Pixel in x und y (1/16)", &grid), ("2: übrige Pixel", &rest)] {
            let r = gpu_render(g, &k, &ctx, &orbit, Some(sel), &o2);
            tot += r.res.wall_s + r.res.setup_s;
            let _ = writeln!(
                md,
                "| {name} | {} | {} | {:.1} ms | {:.1} ms | {:.1} ms |",
                sel.len(),
                r.res.submits,
                r.res.gpu_ms_total,
                r.res.wall_s * 1e3,
                r.res.setup_s * 1e3
            );
        }
        let _ = writeln!(md, "\nSumme beider Phasen (Wand + Aufbau): {:.1} ms\n", tot * 1e3);
    }
    md
}

fn with_ctx<F: FnOnce(&Ctx)>(key: &str, w: usize, h: usize, f: F) {
    let c = prepare(key, w, h, None, None);
    f(&c);
}

/// Einzelner K3-Lauf mit ausführlicher Ausgabe (zum Ausprobieren).
pub fn cmd_k3(a: &Args) {
    let g = open_from(a);
    if a.flag("--series") {
        println!("{}", k3_series(&g, a.flag("--quick")));
        return;
    }
    let key = a.get("--scene").unwrap_or_else(|| "m4e40".into());
    let ty = NumType::parse(&a.get("--type").unwrap_or_else(|| "f32r".into()));
    let (w, h) = (a.num("--w", 800usize), a.num("--h", 450usize));
    with_ctx(&key, w, h, |ctx| {
        let k = g.kernel(ty, None).expect("Kernel");
        let orbit = pack_orbit(ty, &ctx.prep.orbit, &ctx.sp);
        crate::k2::probe(&g, &k, ctx, &orbit, 16.0).expect("Probe");
        println!("{HEAD}");
        for t in a.list("--targets").unwrap_or_else(|| vec!["16".into()]) {
            let o = RunOpts {
                target_ms: t.parse().unwrap(),
                inflight: a.num("--inflight", 1usize),
                compact: !a.flag("--no-compact"),
                verbose: a.flag("--verbose"),
                ..Default::default()
            };
            let r = gpu_render(&g, &k, ctx, &orbit, None, &o);
            println!("{}", line(&format!("{} Ziel {t} ms", ty.key()), &r));
        }
    });
}
