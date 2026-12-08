//! Gemeinsames Gerät für alle GPU-Tests (seriell über einen Mutex) und Hilfen.
//!
//! Gerät: Adapter mit "NVIDIA" im Namen über Vulkan (Entwicklungs-GPU). Andere Wahl über
//! `FZ_TEST_GPU=AMD` bzw. `FZ_TEST_BACKEND=dx12` (nur für die Kompatibilitätsprüfung).

use std::sync::{Mutex, MutexGuard, OnceLock};

use fz_core::RawImage;
use fz_core::types::flags;
use fz_gpu::{FrameDesc, GpuContext, GpuRenderer, Progress};

pub struct Gpu {
    pub ctx: GpuContext,
    pub r: GpuRenderer,
    /// iGPU, die den Desktop treibt: kleine Bilder, Ziel 8 ms
    pub small: bool,
}

static GPU: OnceLock<Option<Gpu>> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

pub fn backend() -> wgpu::Backends {
    match std::env::var("FZ_TEST_BACKEND").as_deref() {
        Ok("dx12") | Ok("DX12") => wgpu::Backends::DX12,
        _ => wgpu::Backends::VULKAN,
    }
}

/// Gerät und Testsperre. `None`, wenn kein passender Adapter da ist (Test wird übersprungen).
pub fn gpu() -> Option<(&'static Gpu, MutexGuard<'static, ()>)> {
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let g = GPU.get_or_init(|| {
        let name = std::env::var("FZ_TEST_GPU").unwrap_or_else(|_| "NVIDIA".into());
        let Some(ctx) = GpuContext::open_headless(backend(), &name) else {
            eprintln!("[test] kein Adapter '{name}' auf {:?}: GPU-Tests übersprungen", backend());
            return None;
        };
        eprintln!("[test] Gerät: {} (Treiber {} {})", ctx.describe(), ctx.adapter_info.driver, ctx.adapter_info.driver_info);
        let r = GpuRenderer::new(&ctx).expect("GpuRenderer::new");
        let small = !name.to_ascii_uppercase().contains("NVIDIA");
        Some(Gpu { ctx, r, small })
    });
    let g = g.as_ref()?;
    assert!(!g.r.is_lost(), "Gerät verloren - keine weiteren GPU-Tests");
    Some((g, guard))
}

impl Gpu {
    /// Zielzeit pro Submit für Tests
    pub fn target(&self) -> f32 {
        if self.small { 8.0 } else { 16.0 }
    }

    /// Rechnet einen Auftrag zu Ende und liest die Rohdaten.
    pub fn render(&self, desc: &FrameDesc) -> (RawImage, Progress) {
        let mut job = self.r.create_job(desc, None).unwrap_or_else(|e| panic!("create_job: {e}"));
        let p = self.r.run_to_end(&mut job, self.target()).unwrap_or_else(|e| panic!("run: {e}"));
        if std::env::var("FZ_PRINT_SUBMIT").is_ok() {
            eprintln!("[submit] max {:.2} ms, {} Submits, Zeitstempel {}", p.gpu_ms_max, p.submits, p.timestamps);
        }
        let raw = self.r.read_raw(&job).expect("read_raw");
        (raw, p)
    }
}

/// Kurzform eines Pixels für Vergleiche: (Art, n, frac, Wurzel)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Px {
    pub kind: u8, // 0 entkommen, 1 innen, 2 konvergiert, 3 Lyapunov, 9 offen
    pub n: u64,
    pub frac: f64,
    pub root: u32,
    pub de: f64,
}

pub fn px_of(p: &fz_core::RawPixel) -> Px {
    let kind = if p.flags & flags::PENDING != 0 {
        9
    } else if p.flags & flags::LYAPUNOV != 0 {
        3
    } else if p.flags & flags::CONVERGED != 0 {
        2
    } else if p.flags & flags::ESCAPED != 0 {
        0
    } else {
        1
    };
    Px { kind, n: p.n as u64, frac: p.frac as f64, root: flags::root_index(p.flags), de: p.de as f64 }
}

/// Höchstens 4 Threads für CPU-Arbeit in Tests (andere Agenten rechnen parallel).
pub fn par_map<T: Send, R: Send>(items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let n = items.len();
    let threads = 4.min(n.max(1));
    let chunks: Vec<Vec<(usize, T)>> = {
        let mut c: Vec<Vec<(usize, T)>> = (0..threads).map(|_| Vec::new()).collect();
        for (i, it) in items.into_iter().enumerate() {
            c[i % threads].push((i, it));
        }
        c
    };
    let mut out: Vec<Option<R>> = (0..n).map(|_| None).collect();
    std::thread::scope(|s| {
        let hs: Vec<_> = chunks.into_iter().map(|c| s.spawn(|| c.into_iter().map(|(i, t)| (i, f(t))).collect::<Vec<_>>())).collect();
        for h in hs {
            for (i, r) in h.join().expect("Thread") {
                out[i] = Some(r);
            }
        }
    });
    out.into_iter().map(|o| o.expect("Ergebnis")).collect()
}

static SERIAL: Mutex<()> = Mutex::new(());

/// Ganze Tests nacheinander (CPU-Arbeit der Tests höchstens 4 Threads gleichzeitig).
pub fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}
