//! Dev tool: renders candidate views to `target/fz-core-gallery/explore_all.png` (montage,
//! 4 columns, in the given order).
//! `FZ_EXPLORE="nova:-0.4:0:1.5;collatz:0:0:1"` (formula key:re:im:zoom_log2[:max_iter[:julia_re:julia_im]]).
//! `cargo test -p fz-core --release --test explore -- --ignored --nocapture`

mod common;

use fz_core::formula::FormulaId;
use fz_core::frame::FrameSpec;
use fz_core::location::Location;
use fz_core::types::IterStats;

#[test]
#[ignore]
fn explore() {
    let spec = std::env::var("FZ_EXPLORE").unwrap_or_default();
    let dir = common::out_dir("fz-core-gallery");
    let items: Vec<&str> = spec.split(';').filter(|s| !s.trim().is_empty()).collect();
    let (w, h, cols) = (320u32, 180u32, 4u32);
    let rows = (items.len() as u32).div_ceil(cols).max(1);
    let mut all = vec![40u8; (cols * w * rows * h * 3) as usize];
    for (k, item) in items.iter().enumerate() {
        let parts: Vec<&str> = item.trim().split(':').collect();
        let f = FormulaId::all().find(|f| f.key() == parts[0]).unwrap_or_else(|| panic!("unknown formula {}", parts[0]));
        let zoom: f64 = parts[3].parse().unwrap();
        let mut loc = Location::from_decimal(f, parts[1], parts[2], zoom).unwrap();
        if let Some(it) = parts.get(4) {
            loc.max_iter = it.parse().unwrap();
        }
        if let (Some(a), Some(b)) = (parts.get(5), parts.get(6)) {
            loc.julia = Some((a.parse().unwrap(), b.parse().unwrap()));
        }
        let frame = FrameSpec::new(&loc, w, h);
        let (img, _, _) = common::render(&frame, &frame.full_tile());
        let s = IterStats::from_raw(&img);
        eprintln!("{k}: {item} interior {:.1}% min {} max {} mean {:.1}", s.interior_fraction * 100.0, s.min_n, s.max_n, s.mean);
        let rgb = common::colorize(&img);
        let (cx, cy) = ((k as u32 % cols) * w, (k as u32 / cols) * h);
        for y in 0..h {
            let src = &rgb[(y * w * 3) as usize..((y + 1) * w * 3) as usize];
            let dst = (((cy + y) * cols * w + cx) * 3) as usize;
            all[dst..dst + src.len()].copy_from_slice(src);
        }
    }
    common::write_png(&dir.join("explore_all.png"), cols * w, rows * h, &all);
}
