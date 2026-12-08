//! Diagnose B14 (v1-qa.md): körnige Farbbandkanten in großer Tiefe. Vergleicht den geglätteten Wert
//! `v = n + frac` mit und ohne BLA (CPU, ε = 2^-40) bei 1e97 und misst die Körnigkeit (Abweichung vom
//! Median der 8 Nachbarn). Nur gezielt: `cargo test --release -p fz-core --test grain -- --ignored --nocapture`.

use std::sync::atomic::AtomicBool;

use fz_core::bla::{self, BlaOptions};
use fz_core::formula::FormulaId;
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::location::Location;
use fz_core::reference::{self, AutoOptions};
use fz_core::render::{DeepContext, deep_tile};
use fz_core::types::{RawImage, flags};

fn coord(text: &str, which: &str) -> String {
    text.lines().find_map(|l| l.trim().strip_prefix(&format!("{which}=")).map(str::to_string)).unwrap_or_default()
}

fn v(p: &fz_core::types::RawPixel) -> Option<f64> {
    (p.flags & flags::ESCAPED != 0).then_some(p.n as f64 + p.frac as f64)
}

/// Anteil der entkommenen Pixel, deren v um mehr als `t` vom Median der Nachbarn abweicht.
fn roughness(img: &RawImage, t: f64) -> f64 {
    let (w, h) = (img.width as i64, img.height as i64);
    let (mut bad, mut cnt) = (0usize, 0usize);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let Some(c) = v(&img.pixels[(y * w + x) as usize]) else { continue };
            let mut nb: Vec<f64> = Vec::new();
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                if let Some(q) = v(&img.pixels[((y + dy) * w + x + dx) as usize]) {
                    nb.push(q);
                }
            }
            if nb.len() < 8 {
                continue;
            }
            nb.sort_by(f64::total_cmp);
            let med = 0.5 * (nb[3] + nb[4]);
            cnt += 1;
            if (c - med).abs() > t {
                bad += 1;
            }
        }
    }
    bad as f64 / cnt.max(1) as f64
}

#[test]
#[ignore]
fn b14_grain_bla_vs_plain() {
    let text = include_str!("../../fz-engine/bench/m1e97.txt");
    let mut loc = Location::from_decimal(
        FormulaId::Mandelbrot,
        &coord(text, "re"),
        &coord(text, "im"),
        97.0 * std::f64::consts::LOG2_10,
    )
    .unwrap();
    loc.max_iter = 1_000_000;
    let (w, h) = (320u32, 180u32);
    let frame = FrameSpec::new(&loc, w, h);
    let cancel = AtomicBool::new(false);
    let r = reference::auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).unwrap();
    let table = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions::CPU_F64);
    let with = deep_tile(&DeepContext::new(&frame, &r, table.as_ref()), &frame.full_tile(), &cancel, &no_progress).unwrap().0;
    let plain = deep_tile(&DeepContext::new(&frame, &r, None), &frame.full_tile(), &cancel, &no_progress).unwrap().0;
    let mut dv = Vec::new();
    let mut frac_out = 0usize;
    for (a, b) in with.pixels.iter().zip(&plain.pixels) {
        if let (Some(x), Some(y)) = (v(a), v(b)) {
            dv.push((x - y).abs());
        }
        if a.flags & flags::ESCAPED != 0 && !(0.0..=1.0).contains(&a.frac) {
            frac_out += 1;
        }
    }
    dv.sort_by(f64::total_cmp);
    let q = |f: f64| dv[((dv.len() as f64 - 1.0) * f) as usize];
    let st = fz_core::types::IterStats::from_raw(&plain);
    eprintln!(
        "[b14] {} entkommen, n {}..{}; |Δv| BLA gegen ohne: Median {:.2e}, 99 % {:.2e}, max {:.2e}; frac außerhalb [0,1]: {frac_out}",
        dv.len(),
        st.min_n,
        st.max_n,
        q(0.5),
        q(0.99),
        q(1.0)
    );
    // Gradient: |Δv| zwischen waagrechten Nachbarn (Iterationen je Pixel)
    let mut grad = Vec::new();
    for y in 0..h as usize {
        for x in 0..w as usize - 1 {
            if let (Some(a), Some(b)) = (v(&plain.pixels[y * w as usize + x]), v(&plain.pixels[y * w as usize + x + 1])) {
                grad.push((a - b).abs());
            }
        }
    }
    grad.sort_by(f64::total_cmp);
    let gq = |f: f64| grad[((grad.len() as f64 - 1.0) * f) as usize];
    eprintln!("[b14] Iterationen je Pixel (waagrecht): Median {:.1}, 90 % {:.0}, 99 % {:.0}", gq(0.5), gq(0.9), gq(0.99));
    // Farbweg in f32 (fz-color: v = (n − n_min) as f32 + frac) gegen f64: Abweichung der Verlaufsposition
    let mut worst = 0.0f64;
    for p in plain.pixels.iter().filter(|p| p.flags & flags::ESCAPED != 0) {
        let v32 = (p.n - st.min_n) as f32 + p.frac;
        let v64 = (p.n - st.min_n) as f64 + p.frac as f64;
        let t32 = (1.0 + v32).ln() as f64 / 2.0;
        let t64 = (1.0 + v64).ln() / 2.0;
        worst = worst.max((t32 - t64).abs());
    }
    eprintln!("[b14] Farbweg f32 gegen f64 (Logarithmisch): größte Abweichung der Verlaufsposition {worst:.2e} (1 LUT-Eintrag = 9.8e-4)");
    for t in [0.05, 0.25, 1.0] {
        eprintln!(
            "[b14] Körnigkeit (|v − Median der Nachbarn| > {t}): mit BLA {:.2} %, ohne BLA {:.2} %",
            100.0 * roughness(&with, t),
            100.0 * roughness(&plain, t)
        );
    }
}
