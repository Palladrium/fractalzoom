//! CPU-Wahrheit (k5-Pfad) mit Cache auf der Platte, dazu die Stichprobe in Hochpräzision.
//!
//! - `plain`: Perturbation + Rebasing ohne BLA, f64 solange der Pixelabstand > 1e-290, sonst
//!   FloatExp (in k5 gegen dashu validiert).
//! - `bla`: k5 mit BLA ε = 2^-53 (für tiefe Orte, wo "plain" zu teuer ist; in k5 gegen "plain"
//!   geprüft: nur fein chaotische Abweichungen).

use std::path::PathBuf;
use std::time::Instant;

use rayon::prelude::*;

use crate::bla::{BlaParams, BlaTable};
use crate::cpu::{render_points, Opts};
use crate::hp;
use crate::image::Px;
use crate::num::{Cx, FloatExp, Real};
use crate::scenes::{self, Prepared, Scene};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    Plain,
    Bla,
}

impl Method {
    pub fn key(self) -> &'static str {
        match self {
            Method::Plain => "plain",
            Method::Bla => "bla53",
        }
    }
}

pub struct Truth {
    pub px: Vec<Px>,
    pub method: Method,
    pub seconds: f64,
    pub cached: bool,
    /// Summe der logischen Iterationen (innen = maxiter)
    pub iters: u64,
}

fn cache_path(s: &Scene, w: usize, h: usize, sel: &str, m: Method) -> PathBuf {
    // abweichender Zoom oder maxiter (z. B. Bereichsreihe) bekommt einen eigenen Cache-Namen
    let d = scenes::find(s.key);
    let tag = if d.zoom != s.zoom || d.maxiter != s.maxiter { format!("_z{}_m{}", s.zoom, s.maxiter) } else { String::new() };
    PathBuf::from(format!("output/cache/truth_{}{}_{}x{}_{}_{}.bin", s.key, tag, w, h, sel, m.key()))
}

fn load(p: &PathBuf, n: usize) -> Option<Vec<Px>> {
    let b = std::fs::read(p).ok()?;
    if b.len() != n * 12 {
        return None;
    }
    Some(
        b.chunks_exact(12)
            .map(|c| Px { n: i64::from_le_bytes(c[0..8].try_into().unwrap()), frac: f32::from_le_bytes(c[8..12].try_into().unwrap()) })
            .collect(),
    )
}

fn store(p: &PathBuf, px: &[Px]) {
    let mut b = Vec::with_capacity(px.len() * 12);
    for x in px {
        b.extend_from_slice(&x.n.to_le_bytes());
        b.extend_from_slice(&x.frac.to_le_bytes());
    }
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let _ = std::fs::write(p, b);
}

pub fn count_iters(px: &[Px], maxiter: u64) -> u64 {
    px.iter().map(|p| if p.n >= 0 { p.n as u64 } else { maxiter }).sum()
}

/// Wahrheit für die Pixel `idx` (Index j·W + i) des Bilds W×H. `sel` benennt die Auswahl im Cache.
pub fn truth(s: &Scene, prep: &Prepared, idx: &[u32], sel: &str, m: Method) -> Truth {
    let (w, h) = (prep.view.width, prep.view.height);
    let path = cache_path(s, w, h, sel, m);
    if let Some(px) = load(&path, idx.len()) {
        let iters = count_iters(&px, s.maxiter);
        let seconds = std::fs::read_to_string(path.with_extension("time")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0.0);
        return Truth { px, method: m, seconds, cached: true, iters };
    }
    let t0 = Instant::now();
    let use_f64 = scenes::f64_ok(prep.view.spacing);
    let px = if use_f64 { run_typed::<f64>(prep, idx, s.maxiter, m) } else { run_typed::<FloatExp>(prep, idx, s.maxiter, m) };
    let seconds = t0.elapsed().as_secs_f64();
    store(&path, &px);
    let _ = std::fs::write(path.with_extension("time"), format!("{seconds}"));
    let iters = count_iters(&px, s.maxiter);
    Truth { px, method: m, seconds, cached: false, iters }
}

fn run_typed<T: Real>(prep: &Prepared, idx: &[u32], maxiter: u64, m: Method) -> Vec<Px> {
    let orb = prep.orbit.convert::<T>();
    let view = prep.view_as::<T>();
    let w = view.width;
    let dcs: Vec<Cx<T>> = idx.iter().map(|&k| view.dc(k as usize % w, k as usize / w)).collect();
    let table = match m {
        Method::Plain => None,
        Method::Bla => Some(BlaTable::build(&orb, view.c_max(), &BlaParams::new(-53))),
    };
    let r = render_points(&orb, table.as_ref(), &dcs, Opts { maxiter, rebase: true });
    r.px.iter().map(|p| Px { n: p.n, frac: p.frac }).collect()
}

/// Direkte Hochpräzisionsrechnung (dashu, bits + 64) für einige Pixel: Rückgabe n (-1 innen).
pub fn hp_direct(prep: &Prepared, idx: &[u32], maxiter: u64) -> Vec<i64> {
    let view = prep.view;
    idx.par_iter()
        .with_max_len(1)
        .map(|&k| {
            let dc = view.dc(k as usize % view.width, k as usize / view.width);
            let (re, im) = hp::exact_point(&prep.cre, &prep.cim, dc, prep.bits + 64);
            hp::direct_escape(&re, &im, maxiter)
        })
        .collect()
}

/// Gleichmäßig verteilte Auswahl: jedes `stride`-te Pixel (stride prim → keine Muster).
pub fn strided(w: usize, h: usize, stride: usize) -> Vec<u32> {
    let s = stride.max(1);
    (s / 2..w * h).step_by(s).map(|k| k as u32).collect()
}

/// Ausschnitt `cw×ch` aus der Bildmitte (für Proben 64×64 mit gleichem Pixelabstand).
pub fn center_crop(w: usize, h: usize, cw: usize, ch: usize) -> Vec<u32> {
    let (x0, y0) = ((w - cw.min(w)) / 2, (h - ch.min(h)) / 2);
    let mut v = Vec::with_capacity(cw * ch);
    for j in y0..y0 + ch.min(h) {
        for i in x0..x0 + cw.min(w) {
            v.push((j * w + i) as u32);
        }
    }
    v
}

/// Wahrheit an c + (shift_px · Pixelabstand, 0) (für den Chaos-Test), mit Cache.
pub fn truth_shifted(s: &Scene, prep: &Prepared, idx: &[u32], sel: &str, m: Method, shift_px: f64) -> Vec<Px> {
    let (w, h) = (prep.view.width, prep.view.height);
    let path = cache_path(s, w, h, &format!("{sel}_sh{shift_px:e}"), m);
    if let Some(px) = load(&path, idx.len()) {
        return px;
    }
    let use_f64 = scenes::f64_ok(prep.view.spacing);
    let px = if use_f64 {
        run_shifted::<f64>(prep, idx, s.maxiter, m, shift_px)
    } else {
        run_shifted::<FloatExp>(prep, idx, s.maxiter, m, shift_px)
    };
    store(&path, &px);
    px
}

fn run_shifted<T: Real>(prep: &Prepared, idx: &[u32], maxiter: u64, m: Method, shift_px: f64) -> Vec<Px> {
    let orb = prep.orbit.convert::<T>();
    let view = prep.view_as::<T>();
    let w = view.width;
    let sh = T::from_f64(shift_px) * view.spacing;
    let dcs: Vec<Cx<T>> = idx
        .iter()
        .map(|&k| {
            let c = view.dc(k as usize % w, k as usize / w);
            Cx::new(c.re + sh, c.im)
        })
        .collect();
    let table = match m {
        Method::Plain => None,
        Method::Bla => Some(BlaTable::build(&orb, view.c_max(), &BlaParams::new(-53))),
    };
    let r = render_points(&orb, table.as_ref(), &dcs, Opts { maxiter, rebase: true });
    r.px.iter().map(|p| Px { n: p.n, frac: p.frac }).collect()
}

/// Chaos-Klasse pro Pixel (wie k5, aber mit größeren Verschiebungen, passend zur f32-Rundung):
/// 2 = n ändert sich schon bei ±1e-4 Pixel, 1 = erst bei ±1e-2 Pixel, 0 = stabil bei ±1e-2 Pixel.
pub fn chaos(s: &Scene, prep: &Prepared, idx: &[u32], sel: &str, m: Method, base: &[Px]) -> Vec<u8> {
    let t0 = Instant::now();
    let mut cls = vec![0u8; idx.len()];
    for (lvl, sh) in [(1u8, 1e-2), (2u8, 1e-4)] {
        for sign in [1.0, -1.0] {
            let px = truth_shifted(s, prep, idx, sel, m, sign * sh);
            for (k, (a, b)) in px.iter().zip(base).enumerate() {
                if a.n != b.n {
                    cls[k] = cls[k].max(lvl);
                }
            }
        }
    }
    eprintln!(
        "[chaos] {}: {} Pixel, bei ±1e-4 px instabil {:.2} %, nur bei ±1e-2 px {:.2} % ({:.1} s)",
        s.key,
        idx.len(),
        100.0 * cls.iter().filter(|&&c| c == 2).count() as f64 / idx.len() as f64,
        100.0 * cls.iter().filter(|&&c| c == 1).count() as f64 / idx.len() as f64,
        t0.elapsed().as_secs_f64()
    );
    cls
}

/// Chaos-Klasse (siehe `chaos`) nur für ausgewählte Pixel, ohne Cache.
/// `pos` = Positionen in `idx`, `base` = Wahrheit an diesen Positionen.
pub fn chaos_points(s: &Scene, prep: &Prepared, idx: &[u32], m: Method) -> Vec<u8> {
    let base = {
        let use_f64 = scenes::f64_ok(prep.view.spacing);
        if use_f64 { run_shifted::<f64>(prep, idx, s.maxiter, m, 0.0) } else { run_shifted::<FloatExp>(prep, idx, s.maxiter, m, 0.0) }
    };
    let mut cls = vec![0u8; idx.len()];
    for (lvl, sh) in [(1u8, 1e-2), (2u8, 1e-4)] {
        for sign in [1.0, -1.0] {
            let use_f64 = scenes::f64_ok(prep.view.spacing);
            let px = if use_f64 {
                run_shifted::<f64>(prep, idx, s.maxiter, m, sign * sh)
            } else {
                run_shifted::<FloatExp>(prep, idx, s.maxiter, m, sign * sh)
            };
            for (k, (a, b)) in px.iter().zip(&base).enumerate() {
                if a.n != b.n {
                    cls[k] = cls[k].max(lvl);
                }
            }
        }
    }
    cls
}
