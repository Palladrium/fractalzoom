//! [`GpuRenderer`]: Selbsttest, Bind-Group-Layouts, Pipeline-Cache, Auslesen, Geräteverlust.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use fz_core::{BlaTable, ReferenceOrbit};
use parking_lot::Mutex;

pub use crate::selftest::SelfTestResult;
use crate::codegen::{self, KernelKey};
use crate::color::ColorPipes;
use crate::reference::DeepReference;
use crate::{GpuContext, GpuError};

/// Übersetzungszeit eines Kernels (K10).
#[derive(Clone, Debug)]
pub struct CompileStat {
    pub key: String,
    pub ms: f64,
    pub source_bytes: usize,
}

/// GPU-Rechenkern auf einem Gerät. Billig zu klonen (gemeinsamer Zustand).
///
/// Installiert beim Erzeugen den Geräteverlust-Callback des Geräts (`set_device_lost_callback`);
/// pro Gerät soll es nur einen `GpuRenderer` geben.
#[derive(Clone)]
pub struct GpuRenderer {
    pub(crate) ctx: GpuContext,
    pub(crate) inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub lost: Arc<AtomicBool>,
    pub lost_msg: Arc<Mutex<String>>,
    pub selftest: SelfTestResult,
    pub has_ts: bool,
    pub ts_period_ns: f64,
    pub iter_bgl: wgpu::BindGroupLayout,
    pub iter_layout: wgpu::PipelineLayout,
    /// P5 §5: wie `iter_bgl`, dazu Bindung 8 (Zusatzkanal `RawAux`, schreibbar) für Stripe-Kernel.
    pub iter_bgl_stripe: wgpu::BindGroupLayout,
    pub iter_layout_stripe: wgpu::PipelineLayout,
    pub util_bgl: wgpu::BindGroupLayout,
    pub init_pipe: wgpu::ComputePipeline,
    pub finalize_pipe: wgpu::ComputePipeline,
    pub append_pipe: wgpu::ComputePipeline,
    pub dummy: wgpu::Buffer,
    pub color: ColorPipes,
    pub kernels: Mutex<HashMap<KernelKey, Arc<wgpu::ComputePipeline>>>,
    pub compile_stats: Mutex<Vec<CompileStat>>,
    /// Durchsatz-Gedächtnis je Kernel **und Referenz** (Deep-Weg: [`crate::DeepReference`]-Kennung,
    /// Standard-Weg: 0): Pixel-Schritte pro ms (konservativ), für das Startbudget. Nicht über Orte
    /// hinweg: Derselbe Kernel ist an einem anderen Ort bis 7× teurer je Schritt (1e1135 gegen 2e333).
    pub rates: Mutex<HashMap<crate::job::RateKey, f64>>,
}

fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

pub(crate) fn storage(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    storage_entry(binding, read_only)
}

/// Bindungen der Iterations-Kernel (mit Stripe: Zusatzkanal als Bindung 8). Höchstens so viele
/// Speicherpuffer wie `wgpu::Limits::default()` erlaubt (8): Das Gerät fordert keine höheren Grenzen
/// an, damit jede GPU (auch die AMD-iGPU, DX12) dieselben Pipelines bauen kann. Geprüft im Test
/// `limits::layouts_fit_default_limits` (V2-QA: ein neunter Puffer ließ die Engine auf die CPU fallen).
pub(crate) fn iter_layout_entries(stripe: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut v = vec![
        uniform_entry(0),
        storage_entry(1, true),
        storage_entry(2, false),
        storage_entry(3, false),
        storage_entry(4, true),
        storage_entry(5, false),
        storage_entry(6, false),
        storage_entry(7, true),
    ];
    if stripe {
        v.push(storage_entry(8, false));
    }
    v
}

/// Bindungen der Hilfs-Kernel (`util.wgsl`).
pub(crate) fn util_layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    vec![uniform_entry(0), storage_entry(1, false), storage_entry(2, false), storage_entry(3, false)]
}

impl GpuRenderer {
    /// Startet den Kern auf dem geteilten Gerät: Selbsttest (fma/Dekker, two_sum-Schutz),
    /// Hilfs- und Färbe-Pipelines. Die Iterations-Kernel entstehen bei Bedarf.
    pub fn new(ctx: &GpuContext) -> Result<GpuRenderer, GpuError> {
        let dev = &ctx.device;
        let lost = Arc::new(AtomicBool::new(false));
        let lost_msg = Arc::new(Mutex::new(String::new()));
        {
            let l2 = lost.clone();
            let m2 = lost_msg.clone();
            let name = ctx.adapter_info.name.clone();
            dev.set_device_lost_callback(move |reason, msg| {
                l2.store(true, Ordering::SeqCst);
                log::error!("GPU-Gerät verloren auf '{name}': {reason:?} {msg}");
                *m2.lock() = format!("{reason:?}: {msg}");
            });
        }
        let has_ts = ctx.features.contains(wgpu::Features::TIMESTAMP_QUERY);
        let ts_period_ns = if has_ts { ctx.queue.get_timestamp_period() as f64 } else { 0.0 };
        let iter_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fz-iter"),
            entries: &iter_layout_entries(false),
        });
        let iter_layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fz-iter"),
            bind_group_layouts: &[Some(&iter_bgl)],
            immediate_size: 0,
        });
        let iter_bgl_stripe = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fz-iter-stripe"),
            entries: &iter_layout_entries(true),
        });
        let iter_layout_stripe = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fz-iter-stripe"),
            bind_group_layouts: &[Some(&iter_bgl_stripe)],
            immediate_size: 0,
        });
        let util_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fz-util"),
            entries: &util_layout_entries(),
        });
        let util_layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fz-util"),
            bind_group_layouts: &[Some(&util_bgl)],
            immediate_size: 0,
        });
        let scope_i = dev.push_error_scope(wgpu::ErrorFilter::Internal);
        let scope = dev.push_error_scope(wgpu::ErrorFilter::Validation);
        let util = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fz-util"),
            source: wgpu::ShaderSource::Wgsl(codegen::UTIL.into()),
        });
        let mk = |entry: &str| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&util_layout),
                module: &util,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let init_pipe = mk("init_list");
        let finalize_pipe = mk("finalize");
        let append_pipe = mk("append_commit");
        let color = ColorPipes::new(dev)?;
        let err = pollster::block_on(scope.pop()).or(pollster::block_on(scope_i.pop()));
        if let Some(e) = err {
            return Err(GpuError::Compile(format!("Hilfskernel: {e}")));
        }
        let dummy = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fz-dummy"),
            size: 64,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let mut r = GpuRenderer {
            ctx: ctx.clone(),
            inner: Arc::new(Inner {
                lost,
                lost_msg,
                selftest: SelfTestResult::default(),
                has_ts,
                ts_period_ns,
                iter_bgl,
                iter_layout,
                iter_bgl_stripe,
                iter_layout_stripe,
                util_bgl,
                init_pipe,
                finalize_pipe,
                append_pipe,
                dummy,
                color,
                kernels: Mutex::new(HashMap::new()),
                compile_stats: Mutex::new(Vec::new()),
                rates: Mutex::new(HashMap::new()),
            }),
        };
        let st = crate::selftest::run(ctx, |b, s| r.read_buffer(b, 0, s))?;
        log::info!(
            "GPU-Selbsttest auf {}: fma exakt {}/{} → {}; two_sum ungeschützt {}, geschützt {}/{}",
            ctx.describe(),
            st.fma_exact,
            st.n,
            if st.use_fma { "fma" } else { "Dekker-Produkt" },
            st.two_sum_plain,
            st.two_sum_protected,
            st.n
        );
        Arc::get_mut(&mut r.inner).expect("frisch erzeugt").selftest = st;
        Ok(r)
    }

    pub fn context(&self) -> &GpuContext {
        &self.ctx
    }

    /// Ergebnis des Selbsttests.
    pub fn selftest(&self) -> SelfTestResult {
        self.inner.selftest
    }

    /// GPU-Zeitstempel verfügbar (sonst regelt der Scheduler nach Wanduhr).
    pub fn has_timestamps(&self) -> bool {
        self.inner.has_ts
    }

    /// Gerät verloren? Danach nichts mehr auf diesem Gerät starten (die Engine rechnet auf der CPU).
    pub fn is_lost(&self) -> bool {
        self.inner.lost.load(Ordering::SeqCst)
    }

    /// Geteiltes Flag für den Geräteverlust (z. B. für die Oberfläche).
    pub fn lost_flag(&self) -> Arc<AtomicBool> {
        self.inner.lost.clone()
    }

    pub(crate) fn check_lost(&self) -> Result<(), GpuError> {
        if self.is_lost() {
            return Err(GpuError::DeviceLost(self.inner.lost_msg.lock().clone()));
        }
        Ok(())
    }

    pub(crate) fn mark_lost(&self, why: &str) {
        if !self.inner.lost.swap(true, Ordering::SeqCst) {
            log::error!("GPU als verloren markiert: {why}");
            *self.inner.lost_msg.lock() = why.to_string();
        }
    }

    /// Lädt Referenzorbit und (optional) BLA-Tabelle hoch (je Zahlenformat beim ersten Gebrauch).
    /// Das Ergebnis kann für viele Bilder wiederverwendet werden, solange die Referenz gleich bleibt.
    pub fn upload_reference(&self, orbit: Arc<ReferenceOrbit>, bla: Option<Arc<BlaTable>>) -> Result<Arc<DeepReference>, GpuError> {
        self.check_lost()?;
        Ok(Arc::new(DeepReference::new(orbit, bla)?))
    }

    /// Pipeline eines Iterations-Kernels (aus dem Cache oder neu übersetzt).
    pub(crate) fn pipeline(&self, key: KernelKey) -> Result<Arc<wgpu::ComputePipeline>, GpuError> {
        if let Some(p) = self.inner.kernels.lock().get(&key) {
            return Ok(p.clone());
        }
        self.check_lost()?;
        let src = codegen::kernel_source(key, self.inner.selftest.use_fma)
            .ok_or_else(|| GpuError::Unsupported(format!("Kernel {}", key.label())))?;
        let dev = &self.ctx.device;
        let t0 = Instant::now();
        let scope_i = dev.push_error_scope(wgpu::ErrorFilter::Internal);
        let scope = dev.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(&key.label()),
            source: wgpu::ShaderSource::Wgsl(src.as_str().into()),
        });
        let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(&key.label()),
            layout: Some(if key.has_stripe() { &self.inner.iter_layout_stripe } else { &self.inner.iter_layout }),
            module: &module,
            entry_point: Some("iterate"),
            compilation_options: Default::default(),
            cache: None,
        });
        let err = pollster::block_on(scope.pop()).or(pollster::block_on(scope_i.pop()));
        if let Some(e) = err {
            return Err(GpuError::Compile(format!("{}: {e}", key.label())));
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        self.inner.compile_stats.lock().push(CompileStat { key: key.label(), ms, source_bytes: src.len() });
        let p = Arc::new(pipe);
        self.inner.kernels.lock().insert(key, p.clone());
        Ok(p)
    }

    /// Übersetzt Kernel im Voraus (z. B. beim Start oder vor einem Formelwechsel).
    pub fn precompile(&self, keys: &[KernelKey]) -> Result<(), GpuError> {
        for &k in keys {
            self.pipeline(k)?;
        }
        Ok(())
    }

    /// Alle bisherigen Übersetzungszeiten.
    pub fn compile_stats(&self) -> Vec<CompileStat> {
        self.inner.compile_stats.lock().clone()
    }

    /// Kopiert `size` Byte ab `offset` aus `src` (braucht `COPY_SRC`) und wartet darauf.
    pub(crate) fn read_buffer(&self, src: &wgpu::Buffer, offset: u64, size: u64) -> Result<Vec<u8>, GpuError> {
        self.check_lost()?;
        let dev = &self.ctx.device;
        let sz = size.div_ceil(4) * 4;
        let st = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fz-readback"),
            size: sz.max(4),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, offset, &st, 0, sz);
        let idx = self.ctx.queue.submit([enc.finish()]);
        let flag = map_read(&st);
        self.wait_mapped(&st, &flag, Some(idx), Duration::from_secs(20))?;
        let mut v = st.get_mapped_range(..).map_err(|e| GpuError::Wgpu(format!("{e:?}")))?.to_vec();
        st.unmap();
        v.truncate(size as usize);
        Ok(v)
    }

    /// Wartet, bis der Puffer `buf` (mit `flag` aus [`map_read`]) gemappt ist, höchstens `timeout`.
    ///
    /// - Erst `poll(Wait)` auf den Submit; scheitert das (Zeitüberschreitung, Gerät weg), gilt das
    ///   Gerät als verloren (keine Wiederholung).
    /// - Danach kommt der Rückruf normalerweise sofort. Richtet aber gleichzeitig die Oberfläche die
    ///   Surface neu ein (`Surface::configure` beim Start und beim Ändern der Fenstergröße), wartet
    ///   wgpu dort selbst auf die GPU und sammelt dabei auch **unsere** Map-Rückrufe ein: Sie kommen
    ///   dann etwas später aus dem UI-Thread – oder nie, wenn wgpu das Einrichten mit
    ///   `GpuWaitTimeout` abbricht (dann verwirft wgpu 30 die eingesammelten Rückrufe, der Puffer ist
    ///   aber gemappt). Darum bis zur Frist mit kurzer, wachsender Pause weiter pollen und dabei
    ///   prüfen, ob der Puffer schon gemappt ist (`get_mapped_range` gelingt nur dann).
    /// - Läuft die Frist ab, ohne dass der Puffer gemappt ist: [`GpuError::Busy`] (vorübergehend).
    pub(crate) fn wait_mapped(
        &self,
        buf: &wgpu::Buffer,
        flag: &Arc<AtomicU8>,
        idx: Option<wgpu::SubmissionIndex>,
        timeout: Duration,
    ) -> Result<(), GpuError> {
        let dev = &self.ctx.device;
        let deadline = Instant::now() + timeout;
        if flag.load(Ordering::Acquire) == 0
            && let Err(e) = dev.poll(wgpu::PollType::Wait { submission_index: idx, timeout: Some(timeout) })
        {
            self.mark_lost(&format!("poll: {e}"));
            return Err(GpuError::DeviceLost(format!("poll: {e}")));
        }
        let mut pause = Duration::from_micros(20);
        let mut probes = 0u32;
        loop {
            match flag.load(Ordering::Acquire) {
                1 => return Ok(()),
                2 => {
                    self.check_lost()?;
                    // Eigene Staging-Puffer (MAP_READ, nie doppelt gemappt): Scheitert das Mappen,
                    // ist das Gerät unbrauchbar. Nach `Device::destroy` kommt der Device-Lost-Rückruf
                    // in wgpu 30 nicht, die Engine würde sonst endlos neu versuchen.
                    let why = "map_async fehlgeschlagen (Gerät zerstört oder verloren)";
                    self.mark_lost(why);
                    return Err(GpuError::DeviceLost(why.into()));
                }
                _ => {}
            }
            self.check_lost()?;
            // Gemappt, aber der Rückruf ging an einen anderen Thread bzw. verloren?
            if buf.slice(..).get_mapped_range().is_ok() {
                if probes > 0 {
                    log::debug!("map_async: Puffer gemappt ohne Rückruf (nach {probes} Versuchen)");
                }
                return Ok(());
            }
            probes += 1;
            let now = Instant::now();
            if now >= deadline {
                return Err(GpuError::Busy(format!(
                    "Auslesen nach {} ms nicht fertig",
                    timeout.as_millis()
                )));
            }
            let _ = dev.poll(wgpu::PollType::Poll);
            std::thread::sleep(pause.min(deadline - now));
            pause = (pause * 2).min(Duration::from_millis(2));
        }
    }
}

/// Startet `map_async(Read)` für den ganzen Puffer. Flag: 0 offen, 1 ok, 2 Fehler.
pub(crate) fn map_read(buf: &wgpu::Buffer) -> Arc<AtomicU8> {
    let flag = Arc::new(AtomicU8::new(0));
    let f2 = flag.clone();
    buf.map_async(wgpu::MapMode::Read, .., move |r| {
        f2.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release);
    });
    flag
}
