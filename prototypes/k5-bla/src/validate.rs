//! Validierung gegen direkte Hochpräzisionsrechnung (Ansatz von validate.py):
//! kleines Raster, jedes Pixel direkt in dashu (bits + 64), Vergleich der ganzzahligen
//! Fluchtiteration, mehrstufiger Chaos-Test (±1e-12 … ±1e-4 Pixel) für abweichende Pixel.

use std::time::Instant;

use rayon::prelude::*;

use crate::bla::{BlaParams, BlaTable, RadiusForm};
use crate::hp::{self, RefOrbit};
use crate::num::{Cx, FloatExp, Real};
use crate::render::{render_points, Opts, Stats};
use crate::scenes::{self, Prepared, Scene};

/// Verschiebungen für den Chaos-Test, in Pixeln.
const SHIFTS: [f64; 5] = [1e-12, 1e-10, 1e-8, 1e-6, 1e-4];

struct Variant {
    name: String,
    n: Vec<i64>,
    stats: Stats,
}

fn variants_for<T: Real>(
    prep: &Prepared,
    full: Option<&RefOrbit>,
    dcs: &[Cx<T>],
    maxiter: u64,
    eps_list: &[i32],
    extra: bool,
) -> Vec<Variant> {
    let orb = prep.orbit.convert::<T>();
    let view = prep.view_as::<T>();
    let c_max = view.c_max();
    let mut out = Vec::new();
    let mut run = |name: String, orb: &[Cx<T>], bla: Option<&BlaTable<T>>, rebase: bool| {
        let r = render_points(orb, bla, dcs, Opts { maxiter, rebase });
        out.push(Variant { name, n: r.px.iter().map(|p| p.n).collect(), stats: r.stats });
    };
    if let Some(full) = full {
        // Referenz ohne Periodenstopp (wie render.py): zeigt die Glitches ohne Rebasing
        let orb_full = full.convert::<T>();
        run(format!("{}, ohne BLA, ohne Rebasing, Referenz ohne Periodenstopp", T::NAME), &orb_full, None, false);
        run(format!("{}, ohne BLA, Referenz ohne Periodenstopp", T::NAME), &orb_full, None, true);
    }
    run(format!("{}, ohne BLA", T::NAME), &orb, None, true);
    for &e in eps_list {
        let t = BlaTable::build(&orb, c_max, &BlaParams::new(e));
        run(format!("{}, BLA ε=2^{e}", T::NAME), &orb, Some(&t), true);
    }
    if extra {
        for &e in &[-24, -53] {
            let mut p = BlaParams::new(e);
            p.form = RadiusForm::Simple;
            let t = BlaTable::build(&orb, c_max, &p);
            run(format!("{}, BLA ε=2^{e}, R = ε·\\|A\\| (ohne c-Term)", T::NAME), &orb, Some(&t), true);
        }
    }
    out
}

/// Wahrheit: direkte Iteration in hoher Präzision für die gegebenen Abstände.
fn truth(prep: &Prepared, dcs: &[Cx<FloatExp>], maxiter: u64) -> Vec<i64> {
    dcs.par_iter()
        .with_max_len(1)
        .map(|&dc| {
            let (re, im) = hp::exact_point(&prep.cre, &prep.cim, dc, prep.bits + 64);
            hp::direct_escape(&re, &im, maxiter)
        })
        .collect()
}

pub fn run(keys: &[String], w: usize, h: usize, eps_list: &[i32]) {
    println!("# K5 Validierung ({w}×{h} Pixel, Wahrheit = direkte Iteration in dashu mit bits+64)\n");
    for key in keys {
        let s = scenes::find(key);
        validate_scene(s, w, h, eps_list);
    }
}

fn validate_scene(s: &Scene, w: usize, h: usize, eps_list: &[i32]) {
    let t0 = Instant::now();
    let prep = scenes::prepare(s, w, h, true);
    let maxiter = s.maxiter;
    println!(
        "## {} ({}), Zoom {}, maxiter {}\n\nReferenz: {} Bit, {} Iterationen ({:?}), {:.2} s  ",
        s.key,
        s.label,
        s.zoom,
        maxiter,
        prep.bits,
        prep.orbit.len_iters(),
        prep.orbit.stop,
        prep.orbit.seconds
    );
    let view = prep.view;
    let mut dcs_fe = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            dcs_fe.push(view.dc(i, j));
        }
    }
    let full = hp::reference_orbit(&prep.cre, &prep.cim, maxiter as usize, None);
    println!(
        "Referenz ohne Periodenstopp: {} Iterationen ({:?}), {:.2} s  ",
        full.len_iters(),
        full.stop,
        full.seconds
    );
    let mut variants = Vec::new();
    let use_f64 = scenes::f64_ok(view.spacing);
    if use_f64 {
        let v64 = prep.view_as::<f64>();
        let dcs: Vec<Cx<f64>> = (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| v64.dc(i, j)).collect();
        // gleiche Abstände in beiden Typen (beide korrekt gerundete Produkte)
        for (a, b) in dcs.iter().zip(&dcs_fe) {
            assert_eq!(a.re, b.re.to_f64());
            assert_eq!(a.im, b.im.to_f64());
        }
        variants.extend(variants_for::<f64>(&prep, Some(&full), &dcs, maxiter, eps_list, true));
    }
    let fe_full = if use_f64 { None } else { Some(&full) };
    variants.extend(variants_for::<FloatExp>(&prep, fe_full, &dcs_fe, maxiter, eps_list, !use_f64));
    {
        // gemischter Pfad (FloatExp + f64-Schritte bei großem |z|)
        let orb = prep.orbit.convert::<FloatExp>();
        let orb64: Vec<Cx<f64>> = orb.iter().map(|z| Cx::new(z.re.to_f64(), z.im.to_f64())).collect();
        for &e in &[-24, -40] {
            let t = BlaTable::build(&orb, view.c_max(), &BlaParams::new(e));
            let mut st = Stats::default();
            let n: Vec<i64> = dcs_fe
                .iter()
                .map(|&c| crate::render::pixel_mixed(&orb, &orb64, Some(&t), c, Opts { maxiter, rebase: true }, &mut st).n)
                .collect();
            variants.push(Variant { name: format!("floatexp gemischt (f64-Schritte), BLA ε=2^{e}"), n, stats: st });
        }
    }
    let t1 = Instant::now();
    println!(
        "Perturbation ({} Varianten): {:.2} s  ",
        variants.len(),
        (t1 - t0).as_secs_f64() - prep.orbit.seconds - full.seconds
    );

    let tr = truth(&prep, &dcs_fe, maxiter);
    let t2 = Instant::now();
    println!("Direkte Rechnung ({} Bit): {:.2} s  ", prep.bits + 64, (t2 - t1).as_secs_f64());

    // Chaos-Test nur für Pixel, die in irgendeiner Variante abweichen: c um ±s Pixel (Realteil)
    // verschieben, für s = 1e-12 … 1e-4. sens[k] = kleinstes s, bei dem sich die WAHRE
    // Iterationszahl ändert (None = auch bei 1e-4 Pixel stabil => Abweichung ist ein echter Fehler).
    let suspect: Vec<usize> = (0..tr.len()).filter(|&k| variants.iter().any(|v| v.n[k] != tr[k])).collect();
    let mut sens: Vec<Option<f64>> = vec![None; tr.len()];
    for &s_px in SHIFTS.iter().rev() {
        let shift = view.spacing * FloatExp::from_f64(s_px);
        let pts: Vec<Cx<FloatExp>> = suspect
            .iter()
            .flat_map(|&k| [Cx::new(dcs_fe[k].re + shift, dcs_fe[k].im), Cx::new(dcs_fe[k].re - shift, dcs_fe[k].im)])
            .collect();
        let t = truth(&prep, &pts, maxiter);
        for (q, &k) in suspect.iter().enumerate() {
            if t[2 * q] != tr[k] || t[2 * q + 1] != tr[k] {
                sens[k] = Some(s_px);
            }
        }
    }
    println!(
        "Chaos-Test (±{:?} Pixel) für {} Pixel: {:.2} s  ",
        SHIFTS,
        suspect.len(),
        t2.elapsed().as_secs_f64()
    );
    let esc: Vec<i64> = tr.iter().copied().filter(|&n| n >= 0).collect();
    println!(
        "Iterationen (direkt): min {}, max {}, innen {} Pixel\n",
        esc.iter().min().map_or("-".into(), |v| v.to_string()),
        esc.iter().max().map_or("-".into(), |v| v.to_string()),
        tr.len() - esc.len()
    );
    println!(
        "| Variante | Abweichungen | chaotisch ≤ 1e-8 px | chaotisch 1e-6…1e-4 px | echte Fehler | max \\|Δn\\| echt | BLA-Sprünge/Pixel | Perturbationsschritte/Pixel |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|");
    for v in &variants {
        let bad: Vec<usize> = (0..tr.len()).filter(|&k| v.n[k] != tr[k]).collect();
        let fine = bad.iter().filter(|&&k| sens[k].is_some_and(|s| s <= 1e-8)).count();
        let coarse = bad.iter().filter(|&&k| sens[k].is_some_and(|s| s > 1e-8)).count();
        let real: Vec<usize> = bad.iter().copied().filter(|&k| sens[k].is_none()).collect();
        let max_d = real.iter().map(|&k| (v.n[k] - tr[k]).abs()).max().unwrap_or(0);
        let px = v.stats.pixels as f64;
        println!(
            "| {} | {} | {} | {} | {} | {} | {:.1} | {:.1} |",
            v.name,
            bad.len(),
            fine,
            coarse,
            real.len(),
            max_d,
            v.stats.bla as f64 / px,
            v.stats.pert as f64 / px
        );
    }
    // Fehlerkarte der ersten Variante mit echten Fehlern
    let chaotic: Vec<bool> = sens.iter().map(|s| s.is_some()).collect();
    if let Some(v) = variants.iter().find(|v| (0..tr.len()).any(|k| v.n[k] != tr[k] && !chaotic[k])) {
        println!("\nFehlerkarte für \"{}\" (X = echter Fehler, c = nur chaotisch):\n```", v.name);
        for j in 0..h {
            let line: String = (0..w)
                .map(|i| {
                    let k = j * w + i;
                    if v.n[k] != tr[k] && !chaotic[k] {
                        'X'
                    } else if v.n[k] != tr[k] {
                        'c'
                    } else {
                        '.'
                    }
                })
                .collect();
            println!("{line}");
        }
        println!("```");
    }
    println!("\nGesamtzeit {:.1} s\n", t0.elapsed().as_secs_f64());
}
