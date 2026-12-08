//! PNG-Galerie aller Formeln in der Standardansicht (320×180) nach `target/fz-core-gallery/`,
//! dazu `all.png` (Übersicht). Sichtprüfung der Mathematik und der Standardansichten.
//!
//! `cargo test -p fz-core --release --test gallery -- --ignored --nocapture`

mod common;

use fz_core::formula::{FORMULAS, FormulaId};
use fz_core::frame::FrameSpec;
use fz_core::location::Location;
use fz_core::types::{IterStats, flags};

#[test]
#[ignore]
fn gallery() {
    let (w, h) = (320u32, 180u32);
    let dir = common::out_dir("fz-core-gallery");
    let cols = 6u32;
    let rows = (FORMULAS.len() as u32).div_ceil(cols);
    let mut all = vec![40u8; (cols * w * rows * h * 3) as usize];
    for (k, info) in FORMULAS.iter().enumerate() {
        let loc = Location::default_for(info.id);
        let mut frame = FrameSpec::new(&loc, w, h);
        frame.want_de = matches!(info.id, FormulaId::Mandelbrot | FormulaId::Multibrot3);
        let t0 = std::time::Instant::now();
        let (img, st, r) = common::render(&frame, &frame.full_tile());
        let stats = IterStats::from_raw(&img);
        let conv = img.pixels.iter().filter(|p| p.flags & flags::CONVERGED != 0).count();
        eprintln!(
            "{:28} {:>7.3}s interior {:5.1}% conv {:5} min_n {:5} max_n {:6} mean {:8.1} steps/px {:8.1}{}",
            info.id.key(),
            t0.elapsed().as_secs_f64(),
            stats.interior_fraction * 100.0,
            conv,
            stats.min_n,
            stats.max_n,
            stats.mean,
            st.steps as f64 / st.pixels.max(1) as f64,
            r.map(|r| format!(" ref {:?} len {}", r.kind, r.orbit.z.len())).unwrap_or_default()
        );
        let rgb = common::colorize(&img);
        common::write_png(&dir.join(format!("{:02}_{}.png", k, info.id.key())), w, h, &rgb);
        let (cx, cy) = ((k as u32 % cols) * w, (k as u32 / cols) * h);
        for y in 0..h {
            let src = &rgb[(y * w * 3) as usize..((y + 1) * w * 3) as usize];
            let dst = (((cy + y) * cols * w + cx) * 3) as usize;
            all[dst..dst + src.len()].copy_from_slice(src);
        }
    }
    common::write_png(&dir.join("all.png"), cols * w, rows * h, &all);
    eprintln!("Galerie: {}", dir.display());
}
