//! Kreuztest Standard-Weg: GPU f32 gegen CPU f64 (formeln.md 5) bei 64×36 in der Standardansicht,
//! jede Formel, Julia-Modus wo möglich. Dazu die Distanzschätzung für Mandelbrot/Multibrot.
//!
//! Wie K5/K2K3 mit Chaos-Test: Jedes abweichende Pixel wird auf der CPU an vier um
//! `2^-20 · max(|p|, 1)` verschobenen Punkten neu gerechnet. Ändert sich dabei das CPU-Ergebnis
//! selbst (andere Art, |Δn| > 1, andere Wurzel), ist das Pixel „chaotisch“ (f32 kann es nicht
//! auflösen); sonst ist es ein „stabiler“ Fehler. Konvergent gegen innen (unterschiedliches ε von
//! f32 und f64, formeln.md 1.3) zählt als „Toleranz“.

use std::fmt::Write as _;

use fz_core::{FormulaId, FormulaKind, Location};
use fz_gpu::FrameDesc;

use crate::common::{Px, gpu, par_map, px_of};
use crate::cpu_ref::{self, C};

#[derive(Default)]
pub struct Cmp {
    pub total: usize,
    pub bad: usize,
    pub chaotic: usize,
    pub tolerance: usize,
    pub stable: usize,
    pub pending: usize,
    pub mean_dn_clamped: f64,
    pub stable_examples: Vec<String>,
}

/// Unterschied zweier Pixel nach formeln.md 5.
pub fn differs(kind: FormulaKind, a: &Px, b: &Px) -> bool {
    if a.kind != b.kind {
        return true;
    }
    match kind {
        FormulaKind::Convergent => a.kind == 2 && a.root != b.root,
        FormulaKind::Lyapunov => (a.de < 0.0) != (b.de < 0.0),
        _ => (a.kind == 2 && a.root != b.root) || ((a.kind == 0 || a.kind == 2) && (a.n as f64 - b.n as f64).abs() > 1.0),
    }
}

fn run_one(loc: &Location, w: u32, h: u32) -> (Cmp, String) {
    let (g, l) = gpu().expect("Gerät");
    let (raw, prog) = g.render(&FrameDesc::standard(loc, w, h));
    drop(l);
    let gp: Vec<Px> = raw.pixels.iter().map(px_of).collect();
    let pts: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
    let cp: Vec<Px> = par_map(pts.clone(), |(x, y)| cpu_ref::pixel(loc, cpu_ref::pixel_point(loc, x, y, w, h)));
    let kind = loc.formula.info().kind;
    let mut c = Cmp { total: gp.len(), ..Default::default() };
    let mut sum = 0.0;
    let mut cnt = 0usize;
    let mut suspects = Vec::new();
    for (i, (g, r)) in gp.iter().zip(&cp).enumerate() {
        if g.kind == 9 {
            c.pending += 1;
            continue;
        }
        if g.kind == r.kind && g.kind == 0 {
            sum += (g.n as f64 - r.n as f64).clamp(-2.0, 2.0);
            cnt += 1;
        }
        if differs(kind, g, r) {
            c.bad += 1;
            if (g.kind == 2 && r.kind == 1) || (g.kind == 1 && r.kind == 2) {
                c.tolerance += 1;
            } else {
                suspects.push(i);
            }
        }
    }
    c.mean_dn_clamped = if cnt > 0 { sum / cnt as f64 } else { 0.0 };
    // Chaos-Test für die übrigen Abweichungen
    let res: Vec<(usize, bool)> = par_map(suspects, |i| {
        let (x, y) = pts[i];
        let p = cpu_ref::pixel_point(loc, x, y, w, h);
        let d = (p.re.abs().max(p.im.abs()).max(1.0)) * 2f64.powi(-20);
        let base = cp[i];
        let chaotic = [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)]
            .iter()
            .any(|&(dx, dy)| differs(kind, &cpu_ref::pixel(loc, C::new(p.re + dx, p.im + dy)), &base));
        (i, chaotic)
    });
    for (i, ch) in res {
        if ch {
            c.chaotic += 1;
        } else {
            c.stable += 1;
            if c.stable_examples.len() < 3 {
                c.stable_examples.push(format!("({},{}) GPU {:?} CPU {:?}", pts[i].0, pts[i].1, gp[i], cp[i]));
            }
        }
    }
    let name = format!("{}{}", loc.formula.key(), if loc.julia.is_some() && loc.formula.info().julia_capable { "/julia" } else { "" });
    let line = format!(
        "| {name} | {:.2} % | {} | {} | {} | {:+.3} | {} |",
        100.0 * c.bad as f64 / c.total as f64,
        c.chaotic,
        c.tolerance,
        c.stable,
        c.mean_dn_clamped,
        prog.submits,
    );
    (c, line)
}

#[test]
fn standard_all_formulas_match_cpu() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (64, 36);
    let mut rep = String::from(
        "| Formel | abweichend | chaotisch | Toleranz | **stabil** | mittl. Δn (geklemmt ±2) | Submits |\n|---|---:|---:|---:|---:|---:|---:|\n",
    );
    let mut fails = Vec::new();
    for f in FormulaId::all() {
        let info = f.info();
        let mut locs = vec![Location::default_for(f)];
        if info.julia_capable {
            let mut l = Location::default_for(f);
            l.julia = Some(info.default_julia);
            if l != locs[0] {
                locs.push(l);
            }
            let mut l2 = Location::default_for(f);
            l2.julia = None;
            if !locs.contains(&l2) {
                locs.push(l2);
            }
        }
        for loc in locs {
            let (c, line) = run_one(&loc, w, h);
            let _ = writeln!(rep, "{line}");
            // Grenzen: keine offenen Pixel, stabile Fehler ≤ 0,5 %, keine systematische Abweichung
            let ok = c.pending == 0 && c.stable as f64 <= 0.005 * c.total as f64 && c.mean_dn_clamped.abs() < 0.25;
            if !ok {
                fails.push(format!("{line} {}", c.stable_examples.join("; ")));
            }
        }
    }
    eprintln!("[standard] GPU f32 gegen CPU f64, {w}×{h}:\n{rep}");
    assert!(fails.is_empty(), "Abweichungen über der Grenze:\n{}", fails.join("\n"));
}

#[test]
fn standard_distance_estimation_matches_cpu() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (64, 36);
    for f in [FormulaId::Mandelbrot, FormulaId::Multibrot3] {
        let loc = Location::default_for(f);
        let (g, l) = gpu().unwrap();
        let mut d = FrameDesc::standard(&loc, w, h);
        d.distance_estimation = true;
        let (raw, _) = g.render(&d);
        drop(l);
        let sp = loc.spacing(h).to_f64();
        let mut cnt = 0;
        let mut close = 0;
        for y in 0..h {
            for x in 0..w {
                let p = raw.get(x, y);
                if p.flags & fz_core::types::flags::DE_VALID == 0 {
                    continue;
                }
                let Some(r) = cpu_ref::de_pixel(&loc, cpu_ref::pixel_point(&loc, x, y, w, h), sp) else { continue };
                cnt += 1;
                if ((p.de as f64) / r - 1.0).abs() < 0.05 {
                    close += 1;
                }
            }
        }
        eprintln!("[de] {}: {close}/{cnt} innerhalb 5 %", f.key());
        assert!(cnt > 100 && close as f64 >= 0.95 * cnt as f64, "DE {}: {close}/{cnt}", f.key());
    }
}

/// Ausgabe einzelner Abweichungen: `FZ_DEBUG_FORMULAS=newton4,magnet1/julia`.
#[test]
#[ignore]
fn debug_dump() {
    let _serial = crate::common::serial();
    let names = std::env::var("FZ_DEBUG_FORMULAS").unwrap_or_default();
    let (w, h) = (64, 36);
    for f in FormulaId::all().filter(|f| names.split(',').any(|n| n == f.key() || n == format!("{}/julia", f.key()))) {
        let mut loc = Location::default_for(f);
        if names.split(',').any(|n| n == format!("{}/julia", f.key())) {
            loc.julia = Some(f.info().default_julia);
        }
        let (g, l) = gpu().unwrap();
        let (raw, _) = g.render(&FrameDesc::standard(&loc, w, h));
        drop(l);
        let mut shown = 0;
        for y in 0..h {
            for x in 0..w {
                let gp = px_of(&raw.get(x, y));
                let p = cpu_ref::pixel_point(&loc, x, y, w, h);
                let cp = cpu_ref::pixel(&loc, p);
                if differs(f.info().kind, &gp, &cp) && shown < 16 {
                    eprintln!("{} ({x},{y}) p=({:.9},{:.9}) GPU {:?} CPU {:?}", f.key(), p.re, p.im, gp, cp);
                    shown += 1;
                }
            }
        }
    }
}
