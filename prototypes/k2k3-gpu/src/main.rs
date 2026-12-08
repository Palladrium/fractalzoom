//! K2+K3: GPU-Zahlentypen für die Perturbations-Iteration und TDR-sichere, fortsetzbare
//! Dispatches (wgpu 30, WGSL). Clean Room: eigene Herleitung, CPU-Wahrheit aus prototypes/k5-bla.
//!
//! Befehle (alle GPU-Befehle mit --gpu nvidia|amd, Standard nvidia, und --backend vulkan|dx12):
//!   adapters                              Adapter beider Backends auflisten (kein Gerät öffnen)
//!   selftest [--backend B]                fma/two_sum-Test auf dem Gerät
//!   k2 --scene KEY [--type f32,f32r,fexp,dfexp,f64|all] [--w 800 --h 450] [--stride k]
//!      [--truth plain|bla] [--target 16] [--png] [--verbose] [--hpcheck N] [--zoom Z --maxiter N]
//!   k3 --scene KEY [--type T] [--targets 8,16,33,100] ...  Budget-Regler, Overhead, One-shot
//!   bench [--backends vulkan,dx12] [--quick]   ganze Messreihe -> output/bench_<backend>.md
//!   compat --gpu amd                      Kompatibilitätsprüfung (kleine Bilder, gegen CPU)
//!   bla [--backends vulkan,dx12] [--scenes …] [--eps -24,-32]   GPU-BLA (fexp+bla), Stretch

mod bench;
mod bla;
mod compare;
mod cpu;
mod gpu;
mod gpubla;
mod hp;
mod image;
mod k2;
mod k3;
mod kernels;
mod num;
mod run;
mod scenes;
mod truth;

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
        self.get(name).map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
    }
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let cmd = raw.first().cloned().unwrap_or_default();
    let args = Args(raw);
    // CPU-Wahrheit mit höchstens 8 Threads (Vorgabe)
    let threads = args.num("--threads", 8usize).min(8);
    rayon::ThreadPoolBuilder::new().num_threads(threads).build_global().expect("Thread-Pool");
    match cmd.as_str() {
        "adapters" => gpu::list_adapters(),
        "selftest" => k2::cmd_selftest(&args),
        "k2" => k2::cmd_k2(&args),
        "noise" => k2::cmd_noise(&args),
        "k3" => k3::cmd_k3(&args),
        "bench" => bench::cmd_bench(&args),
        "compat" => bench::cmd_compat(&args),
        "bla" => gpubla::cmd_bla(&args),
        _ => {
            eprintln!("Aufruf: k2k3-gpu adapters | selftest | k2 --scene KEY [...] | k3 [...] | bench [...] | compat | bla [...]");
            std::process::exit(2);
        }
    }
    if gpu::LOST_ANY.load(std::sync::atomic::Ordering::SeqCst) {
        eprintln!("Geräteverlust in diesem Lauf: Exit-Code 4");
        std::process::exit(4);
    }
}
