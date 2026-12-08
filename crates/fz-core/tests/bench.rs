//! Performance at the K5 scenes (800×450 like K5): reference (incl. period/Newton), BLA build,
//! deep render. Run with
//! `RAYON_NUM_THREADS=4 cargo test -p fz-core --release --test bench -- --ignored --nocapture`.
//! Optional `FZ_BENCH=m1e97,m2e333` selects scenes, `FZ_BENCH_SIZE=1280x720`.

mod common;

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fz_core::bla::{self, BlaOptions};
use fz_core::formula::FormulaId;
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::location::Location;
use fz_core::reference::{self, AutoOptions};
use fz_core::render::{DeepContext, deep_tile};
use fz_core::types::IterStats;

fn coord(file: &str, key: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../prototypes/k5-bla/coords").join(file);
    let text = std::fs::read_to_string(&p).unwrap();
    text.lines().find_map(|l| l.trim().strip_prefix(&format!("{key}=")).map(str::to_string)).unwrap()
}

fn scenes() -> Vec<(&'static str, String, String, f64, u64)> {
    let f = |n: &str, k: &str| coord(n, k);
    vec![
        ("s1e12", "-0.743643887037151".into(), "0.131825904205330".into(), 12.0, 5_000),
        (
            "m1e30",
            "-0.7436438870371510000452395290768390361".into(),
            "0.1318259042053301551780591644892843100".into(),
            30.0,
            100_000,
        ),
        (
            "m4e40",
            "-0.74364388703715077917733712764865123365606512961".into(),
            "0.13182590420532975019885386611159802085296335374".into(),
            40.0 + 4f64.log10(),
            200_000,
        ),
        ("m1e97", f("m1e97.txt", "re"), f("m1e97.txt", "im"), 97.0, 1_000_000),
        ("m2e333", f("m2e333.txt", "re"), f("m2e333.txt", "im"), 333.0 + 2f64.log10(), 5_000_000),
        ("m4e755", f("m4e755.txt", "re"), f("m4e755.txt", "im"), 755.0 + 4f64.log10(), 20_000_000),
        ("m1e1135", f("m1e1135.txt", "re"), f("m1e1135.txt", "im"), 1135.0, 50_000_000),
    ]
}

#[test]
#[ignore]
fn bench_k5_scenes() {
    let sel = std::env::var("FZ_BENCH").unwrap_or_default();
    let (w, h) = std::env::var("FZ_BENCH_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
        .unwrap_or((800u32, 450u32));
    eprintln!("threads: {}, {w}×{h}", rayon::current_num_threads());
    for (name, re, im, z10, max_iter) in scenes() {
        if !sel.is_empty() && !sel.split(',').any(|s| s == name) {
            continue;
        }
        let mut loc = Location::from_decimal(FormulaId::Mandelbrot, &re, &im, z10 * std::f64::consts::LOG2_10).unwrap();
        loc.max_iter = max_iter;
        let frame = FrameSpec::new(&loc, w, h);
        let cancel = AtomicBool::new(false);
        let t0 = Instant::now();
        let r = reference::auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).unwrap();
        let t_ref = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let table = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions::CPU_F64);
        let t_bla = t1.elapsed().as_secs_f64();
        let t2 = Instant::now();
        let ctx = DeepContext::new(&frame, &r, table.as_ref());
        let t_ctx = t2.elapsed().as_secs_f64();
        let (img, st) = deep_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).unwrap();
        let s = IterStats::from_raw(&img);
        let px = st.pixels as f64;
        eprintln!(
            "{name:8} bits {:5} ref {:?} len {:8} ({:.2}s, {} thr, orbit {:.2}s) | BLA {:.3}s {} levels | ctx {:.3}s | render {:6.2}s {:?} | it/px {:9.0} steps/px {:6.0} jumps/px {:5.0} rebases/px {:5.1} interior {:.1}%",
            r.point.frac_bits,
            r.kind,
            r.orbit.z.len(),
            t_ref,
            r.threads,
            r.seconds,
            t_bla,
            table.as_ref().map_or(0, |t| t.levels.len()),
            t_ctx,
            st.seconds,
            ctx.mode(),
            st.iterations as f64 / px,
            st.steps as f64 / px,
            st.bla_jumps as f64 / px,
            st.rebases as f64 / px,
            s.interior_fraction * 100.0
        );
        let dir = common::out_dir("fz-core-bench");
        common::write_png(&dir.join(format!("{name}.png")), img.width, img.height, &common::colorize(&img));
    }
}
