//! wgpu-Gerät: Adapter auflisten, Gerät NUR auf der gewünschten GPU öffnen (Name enthält
//! "NVIDIA" bzw. "AMD"/"Radeon"), Fehler und Geräteverlust überwachen, Pipelines bauen.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::kernels::NumType;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    Nvidia,
    Amd,
}

impl Vendor {
    pub fn parse(s: &str) -> Vendor {
        match s.to_ascii_lowercase().as_str() {
            "nvidia" | "nv" | "rtx" => Vendor::Nvidia,
            "amd" | "igpu" | "radeon" => Vendor::Amd,
            _ => panic!("--gpu {s}: erwartet nvidia oder amd"),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Vendor::Nvidia => "nvidia",
            Vendor::Amd => "amd",
        }
    }
    pub fn matches(self, info: &wgpu::AdapterInfo) -> bool {
        let n = info.name.to_ascii_uppercase();
        match self {
            Vendor::Nvidia => n.contains("NVIDIA"),
            Vendor::Amd => n.contains("AMD") || n.contains("RADEON"),
        }
    }
}

pub fn parse_backend(s: &str) -> wgpu::Backends {
    match s.to_ascii_lowercase().as_str() {
        "vulkan" | "vk" => wgpu::Backends::VULKAN,
        "dx12" | "d3d12" => wgpu::Backends::DX12,
        _ => panic!("--backend {s}: erwartet vulkan oder dx12"),
    }
}

pub fn backend_key(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Vulkan => "vulkan",
        wgpu::Backend::Dx12 => "dx12",
        _ => "other",
    }
}

fn instance(b: wgpu::Backends) -> wgpu::Instance {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    d.backends = b;
    d.flags = wgpu::InstanceFlags::empty();
    wgpu::Instance::new(d)
}

fn feature_list(f: wgpu::Features) -> String {
    let mut v = Vec::new();
    for (name, flag) in [
        ("SHADER_F64", wgpu::Features::SHADER_F64),
        ("SHADER_INT64", wgpu::Features::SHADER_INT64),
        ("TIMESTAMP_QUERY", wgpu::Features::TIMESTAMP_QUERY),
        ("SUBGROUP", wgpu::Features::SUBGROUP),
        ("SHADER_F16", wgpu::Features::SHADER_F16),
    ] {
        if f.contains(flag) {
            v.push(name);
        }
    }
    v.join(", ")
}

/// Alle Adapter von Vulkan und DX12 auflisten (ohne ein Gerät zu öffnen).
pub fn list_adapters() {
    for b in [wgpu::Backends::VULKAN, wgpu::Backends::DX12] {
        let inst = instance(b);
        let adapters = pollster::block_on(inst.enumerate_adapters(b));
        println!("## Backend {b:?}: {} Adapter", adapters.len());
        for a in adapters {
            let i = a.get_info();
            let l = a.limits();
            println!(
                "- {} | Typ {:?} | Vendor 0x{:04x} Device 0x{:04x} | Treiber '{}' '{}'\n  Features: {}\n  max_storage_buffer_binding_size {} MiB, max_buffer_size {} MiB, max_compute_workgroups_per_dimension {}",
                i.name,
                i.device_type,
                i.vendor,
                i.device,
                i.driver,
                i.driver_info,
                feature_list(a.features()),
                l.max_storage_buffer_binding_size as u64 >> 20,
                l.max_buffer_size >> 20,
                l.max_compute_workgroups_per_dimension
            );
        }
    }
}

/// Irgendein Gerät dieses Prozesses verloren (nicht durch normales Schließen): Exit-Code 4.
pub static LOST_ANY: AtomicBool = AtomicBool::new(false);

pub struct Gpu {
    pub vendor: Vendor,
    pub backend: wgpu::Backend,
    pub info: wgpu::AdapterInfo,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub has_f64: bool,
    pub has_ts: bool,
    pub ts_period_ns: f64,
    pub lost: Arc<AtomicBool>,
    pub errors: Arc<Mutex<Vec<String>>>,
    pub bgl: wgpu::BindGroupLayout,
    pub layout: wgpu::PipelineLayout,
    /// Selbsttest: fma ist fused (sonst Dekker-Produkt in dfexp)
    pub fma_fused: bool,
}

pub struct Kernel {
    pub ty: NumType,
    pub iterate: wgpu::ComputePipeline,
    pub finalize: wgpu::ComputePipeline,
    pub compile_s: f64,
}

impl Gpu {
    pub fn label(&self) -> String {
        format!("{}-{}", self.vendor.key(), backend_key(self.backend))
    }

    /// Öffnet ein Gerät auf der GPU des Herstellers `vendor` mit dem Backend `backend`.
    /// Andere Adapter werden nur aufgelistet, nie geöffnet. None, wenn keiner passt.
    pub fn open(vendor: Vendor, backend: wgpu::Backends) -> Option<Gpu> {
        let inst = instance(backend);
        let adapters = pollster::block_on(inst.enumerate_adapters(backend));
        let names: Vec<String> = adapters.iter().map(|a| a.get_info().name).collect();
        eprintln!("[gpu] {backend:?}: Adapter {names:?}");
        let a = adapters.into_iter().find(|a| vendor.matches(&a.get_info()))?;
        let info = a.get_info();
        eprintln!("[gpu] öffne Gerät auf '{}' ({:?}, Treiber {} {})", info.name, info.backend, info.driver, info.driver_info);
        let feats = a.features();
        let mut req = wgpu::Features::empty();
        for f in [wgpu::Features::TIMESTAMP_QUERY, wgpu::Features::SHADER_F64] {
            if feats.contains(f) {
                req |= f;
            }
        }
        let desc = wgpu::DeviceDescriptor {
            label: Some("k2k3"),
            required_features: req,
            required_limits: a.limits(),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: Default::default(),
        };
        let (device, queue) = match pollster::block_on(a.request_device(&desc)) {
            Ok(dq) => dq,
            Err(e) => {
                eprintln!("[gpu] request_device fehlgeschlagen: {e}");
                return None;
            }
        };
        let lost = Arc::new(AtomicBool::new(false));
        let l2 = lost.clone();
        let name = info.name.clone();
        device.set_device_lost_callback(move |reason, msg| {
            l2.store(true, Ordering::SeqCst);
            if !matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                LOST_ANY.store(true, Ordering::SeqCst);
            }
            eprintln!("[gpu] !!! GERÄTEVERLUST auf '{name}': {reason:?} {msg}");
        });
        let errors = Arc::new(Mutex::new(Vec::new()));
        let e2 = errors.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let s = e.to_string();
            eprintln!("[gpu] Fehler: {s}");
            e2.lock().unwrap().push(s);
        }));
        let has_ts = req.contains(wgpu::Features::TIMESTAMP_QUERY);
        let ts_period_ns = if has_ts { queue.get_timestamp_period() as f64 } else { 0.0 };
        let storage = |b: u32, ro: bool| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: ro },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("k2k3-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage(1, true),
                storage(2, false),
                storage(3, false),
                storage(4, true),
                storage(5, false),
                storage(6, false),
                storage(7, true),
                storage(8, true),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("k2k3-layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let mut g = Gpu {
            vendor,
            backend: info.backend,
            info,
            device,
            queue,
            has_f64: req.contains(wgpu::Features::SHADER_F64),
            has_ts,
            ts_period_ns,
            lost,
            errors,
            bgl,
            layout,
            fma_fused: false,
        };
        let st = crate::k2::selftest(&g);
        g.fma_fused = st.fma == st.n;
        eprintln!(
            "[gpu] Selbsttest: fma fused {}/{} -> dfexp nutzt {}; two_sum geschützt {}/{}",
            st.fma,
            st.n,
            if g.fma_fused { "fma" } else { "Dekker-Produkt" },
            st.sum_one,
            st.n
        );
        Some(g)
    }

    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::SeqCst)
    }

    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut *self.errors.lock().unwrap())
    }

    /// Baut die beiden Pipelines (iterate, finalize) für einen Zahlentyp.
    /// Err mit Fehlermeldung, wenn der Shader nicht übersetzt oder das Feature fehlt.
    pub fn kernel(&self, ty: NumType, src_override: Option<String>) -> Result<Kernel, String> {
        if ty.needs_f64() && !self.has_f64 {
            return Err("SHADER_F64 fehlt".into());
        }
        let t0 = std::time::Instant::now();
        let src = src_override.unwrap_or_else(|| ty.wgsl(self.fma_fused));
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(ty.key()),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });
        let mk = |entry: &str| {
            self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&self.layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let iterate = mk("iterate");
        let finalize = mk("finalize");
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(format!("{e}"));
        }
        let errs = self.take_errors();
        if !errs.is_empty() {
            return Err(errs.join("; "));
        }
        Ok(Kernel { ty, iterate, finalize, compile_s: t0.elapsed().as_secs_f64() })
    }
}
