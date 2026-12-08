//! K5: CPU-Referenzpfad Perturbation + Rebasing + BLA (Clean-Room-Prototyp).
//!
//! Befehle (alle mit --threads N, Standard 8):
//!   bench                         Messungen (Markdown auf stdout)
//!   validate [--scenes a,b] [--w 48 --h 32] [--eps -24,-32,...]
//!   render --scene KEY [--w 800 --h 450] [--type auto|f64|fe] [--eps -40] [--no-bla]
//!          [--min-level 1] [--no-period] [--stride k] [--png datei] [--zoom Z] [--maxiter N]

mod bench;
mod bla;
mod hp;
mod image;
mod num;
mod render;
mod scenes;
mod validate;

use std::path::PathBuf;

use bla::{BlaParams, BlaTable};
use num::{FloatExp, Real};
use render::{render_rows, Opts};

pub struct Args(Vec<String>);

impl Args {
    pub fn flag(&self, name: &str) -> bool {
        self.0.iter().any(|a| a == name)
    }
    pub fn get(&self, name: &str) -> Option<String> {
        self.0.iter().position(|a| a == name).and_then(|i| self.0.get(i + 1).cloned())
    }
    pub fn num<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.get(name).map(|v| v.parse().unwrap_or_else(|_| panic!("{name}: Zahl erwartet"))).unwrap_or(default)
    }
    pub fn list(&self, name: &str) -> Option<Vec<String>> {
        self.get(name).map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
    }
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let cmd = raw.first().cloned().unwrap_or_default();
    let args = Args(raw);
    // Standard 8 Threads: Unter Volllast aller 16 Threads stürzt der iGPU-Treiber des
    // Ryzen 5700G ab. Für den finalen seriellen Lauf: --threads 16.
    let threads = args.num("--threads", 8usize);
    rayon::ThreadPoolBuilder::new().num_threads(threads).build_global().expect("Thread-Pool");
    match cmd.as_str() {
        "bench" => bench::run(&args),
        "validate" => {
            let keys = args.list("--scenes").unwrap_or_else(|| vec!["v1e28".into(), "m4e40".into()]);
            let eps: Vec<i32> = args
                .list("--eps")
                .map(|v| v.iter().map(|s| s.parse().unwrap()).collect())
                .unwrap_or_else(|| vec![-24, -32, -40, -48, -53]);
            validate::run(&keys, args.num("--w", 48), args.num("--h", 32), &eps);
        }
        "render" => render_cmd(&args),
        _ => {
            eprintln!("Aufruf: k5-bla bench | validate [...] | render --scene KEY [...]");
            std::process::exit(2);
        }
    }
}

fn render_cmd(a: &Args) {
    let mut sc = *scenes::find(&a.get("--scene").expect("--scene fehlt"));
    // Zoom und maxiter überschreibbar (für Zwischentiefen am selben Ort)
    if let Some(z) = a.get("--zoom") {
        sc.zoom = Box::leak(z.into_boxed_str());
    }
    sc.maxiter = a.num("--maxiter", sc.maxiter);
    let s = &sc;
    let (w, h) = (a.num("--w", 800usize), a.num("--h", 450usize));
    let prep = scenes::prepare(s, w, h, !a.flag("--no-period"));
    println!(
        "{}: {} Bit, Referenz {} Iterationen ({:?}) in {:.2} s, Pixelabstand 2^{:.1}",
        s.key,
        prep.bits,
        prep.orbit.len_iters(),
        prep.orbit.stop,
        prep.orbit.seconds,
        prep.view.spacing.log2_abs()
    );
    let ty = a.get("--type").unwrap_or_else(|| "auto".into());
    let use_f64 = match ty.as_str() {
        "f64" => true,
        "fe" => false,
        _ => scenes::f64_ok(prep.view.spacing),
    };
    if use_f64 {
        render_typed::<f64>(a, s, &prep);
    } else {
        render_typed::<FloatExp>(a, s, &prep);
    }
}

fn render_typed<T: Real>(a: &Args, s: &scenes::Scene, prep: &scenes::Prepared) {
    let orb = prep.orbit.convert::<T>();
    let view = prep.view_as::<T>();
    let stride = a.num("--stride", 1usize);
    let rows: Vec<usize> = (0..view.height).step_by(stride).collect();
    let table = if a.flag("--no-bla") {
        None
    } else {
        let mut p = BlaParams::new(a.num("--eps", -40));
        p.min_level = a.num("--min-level", 1);
        let t = BlaTable::build(&orb, view.c_max(), &p);
        println!(
            "BLA {}: {} Ebenen, {} Einträge, {:.1} MB, Aufbau {:.3} s",
            T::NAME,
            t.num_levels(),
            t.entries(),
            t.bytes() as f64 / 1e6,
            t.build_seconds
        );
        Some(t)
    };
    let r = render_rows(&orb, table.as_ref(), &view, &rows, Opts { maxiter: s.maxiter, rebase: true });
    let st = r.stats;
    let px = st.pixels as f64;
    println!(
        "{} Pixel in {:.3} s ({}): Iter/Pixel {:.0}, BLA-Sprünge/Pixel {:.1}, Perturbation/Pixel {:.1}, Rebases/Pixel {:.2}, innen {:.1} %, {:.2} Mrd. Pixel-Iter/s",
        st.pixels,
        r.seconds,
        T::NAME,
        st.iters as f64 / px,
        st.bla as f64 / px,
        st.pert as f64 / px,
        st.rebases as f64 / px,
        100.0 * st.interior as f64 / px,
        st.iters as f64 / r.seconds / 1e9
    );
    if let Some(path) = a.get("--png") {
        if stride == 1 {
            image::write_png(&PathBuf::from(path), &r.px, view.width, view.height, 0.6).unwrap();
        }
    }
}
