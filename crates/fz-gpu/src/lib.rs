//! GPU-Rechenkern von Fractalzoom (wgpu/WGSL).
//!
//! # Überblick
//!
//! - [`GpuRenderer`]: einmal pro Gerät. Führt beim Start den Selbsttest aus (fma oder
//!   Dekker-Produkt, Schutz von `two_sum`, ADR 002) und baut Pipelines bei Bedarf (Cache).
//! - [`DeepReference`]: Referenzorbit (+ BLA-Tabelle) aus `fz-core`, einmal hochgeladen und über
//!   viele Bilder wiederverwendbar, solange die Referenz gleich bleibt.
//! - [`FrameJob`]: ein Bild (oder eine Kachel davon). Pixelzustand 32 Byte (dfexp 40 Byte) pro
//!   Pixel im GPU-Speicher, fortsetzbar.
//! - [`GpuRenderer::step`]: höchstens zwei Submits in der Schlange, Budget-Regler auf
//!   GPU-Zeitstempeln (sonst Wanduhr), Kompaktierung, Fertig-Erkennung über 32 Byte Zähler,
//!   progressiv (erst jedes 16. Pixel, dann der Rest). Blockiert höchstens etwa einen Submit.
//! - [`GpuRenderer::colorize`]: Färbung nach `docs/spec/faerbung.md` in eine
//!   `Rgba8Unorm`-Textur (sRGB-kodierte Werte); [`GpuRenderer::downsample`] für Supersampling.
//! - Auslesen: [`GpuRenderer::read_raw`], [`GpuRenderer::read_rgba8`],
//!   [`GpuRenderer::downsample_rgba16`].
//! - Geräteverlust: [`GpuRenderer::is_lost`]. Danach liefert jede Methode
//!   [`GpuError::DeviceLost`]; die Engine rechnet auf der CPU weiter. Keine Wiederholung.
//!
//! # So treibt die Engine den Kern (eigener Thread)
//!
//! ```ignore
//! let r = GpuRenderer::new(&ctx)?;                        // einmal
//! let reference = r.upload_reference(orbit, bla)?;        // pro Referenz (Deep-Weg)
//! let mut job = r.create_job(&FrameDesc::deep(&loc, w, h, reference.clone()), None)?;
//! loop {
//!     let pr = r.step(&mut job, 16.0)?;                   // ≈ ein Submit (16 ms beim Bedienen)
//!     r.colorize(&job, &coloring, &display_texture, true)?; // nach Bedarf (billig)
//!     if pr.finished { break; }
//!     // zwischen den Aufrufen: neue Befehle prüfen, ggf. Auftrag verwerfen
//! }
//! let raw = r.read_raw(&job)?;                            // optional (Statistik, Entdecken)
//! ```
//!
//! # Texturen
//!
//! Zielflächen von [`GpuRenderer::colorize`] und [`GpuRenderer::downsample`] müssen
//! `Rgba8Unorm` sein und `STORAGE_BINDING` haben (Schreibzugriff im Compute-Shader); für das
//! Anzeigebild zusätzlich `TEXTURE_BINDING` (egui), für [`GpuRenderer::read_rgba8`] `COPY_SRC`.
//! Quelle von [`GpuRenderer::downsample`] braucht `TEXTURE_BINDING`.
//! Empfehlung: `TEXTURE_BINDING | STORAGE_BINDING | COPY_SRC | COPY_DST`.
//!
//! # Hinweise für die Engine
//!
//! - **Übersetzen dauert:** Vulkan 30–170 ms je Kernel, DX12/FXC bis 1,9 s (gemessen bis 3,6 s).
//!   Kernel entstehen beim ersten `create_job`; die wahrscheinlich gebrauchten (Formel ×
//!   Leiterstufen) nach dem Start mit [`GpuRenderer::precompile`] vorbereiten (eigener Thread möglich,
//!   der Renderer ist `Clone + Send + Sync`).
//! - **Puffer wiederverwenden:** `create_job(desc, Some(alter_auftrag))` spart beim Bedienen das
//!   Anlegen (2 Mio. Pixel: ~9 ms).
//! - **Referenz wiederverwenden:** Bei gleicher Referenz und neuer Ansicht `FrameDesc::ref_offset`
//!   auf `C_ref − neue Mitte` setzen. BLA-Tabelle je Typ ([`NumType::bla_epsilon_log2`]): ε = 2^-24
//!   für die f32-Mantisse, 2^-36 für dfexp (eigene [`DeepReference`]).
//! - **Leiter:** [`choose_number_type`] (ADR 002, BLA-Stufe `dfexp+bla` nach ADR 004); `iters_hint`
//!   aus dem vorigen Bild. Diagnose: `FZ_NUMTYPE=f32r+bla` usw. erzwingt einen Typ ([`forced_number_type`]).
//! - **Geräteverlust:** `GpuRenderer::new` setzt den Device-Lost-Callback des Geräts. Danach liefert
//!   jede Methode [`GpuError::DeviceLost`]; nicht wiederholen, auf die CPU wechseln.
//! - **Julia-Modus der Deep-Formeln, Kehrwert-Mandelbrot, Lambda** (ADR 005): Deep-Weg mit
//!   Referenzsatz ([`GpuRenderer::upload_reference_set`], Julia: Startspur + kritischer Orbit) und
//!   Pixelabbildung ([`FrameDesc::deep`] = [`DeepMapDesc`]); flach rechnet die Engine wie V1 über
//!   den Standard-Weg.
//!
//! # Grenzen
//!
//! - Ein Auftrag braucht pro Pixel 32–40 Byte Zustand, 16 Byte Rohdaten und 8 Byte Listen. Große
//!   Exporte (4K mit Supersampling) rechnet die Engine in Kacheln ([`FrameDesc::tile`]).
//! - `max_iter` wird auf `u32::MAX − 1` begrenzt.
//! - Die Lyapunov-Folge wird auf 256 Zeichen gekürzt.

mod codegen;
mod color;
mod generic;
mod stream;
mod ir;
mod job;
mod numtype;
mod reference;
mod renderer;
mod selftest;
mod trans;
/// P4-C3: Kernel der Klassen K6/K8 (zwei Register, Barnsley III).
mod two;

pub use codegen::{DeepFx, GpuMap, KernelKey, supports_deep_plan};
pub use stream::GpuStream;
pub use color::{ColorizeOptions, CropJob, GpuRawImage, VideoColorizer, VideoTransfer};
pub use job::{DeepMapDesc, FrameDesc, FrameJob, JobPhase, PathSpec, Progress, Tile};
pub use numtype::{BLA_MIN_ITERS, BLA_TIER, F32_MIN_SPACING_LOG2, LadderInput, NumType, OrbitFormat, choose_number_type, forced_number_type};
pub use reference::DeepReference;
pub use renderer::{CompileStat, GpuRenderer, SelfTestResult};

/// GPU-Zugang, den die Oberfläche (eframe) mit dem Rechenkern teilt.
///
/// `wgpu::Device` und `wgpu::Queue` sind intern referenzgezählt und dürfen geklont werden.
#[derive(Clone, Debug)]
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    /// Tatsächlich aktivierte Features des Geräts (z. B. `TIMESTAMP_QUERY`, `SHADER_F64`).
    pub features: wgpu::Features,
    pub limits: wgpu::Limits,
}

impl GpuContext {
    /// Kurzbeschreibung für die Statuszeile, z. B. „NVIDIA GeForce RTX 3060 (Vulkan)“.
    pub fn describe(&self) -> String {
        format!("{} ({:?})", self.adapter_info.name, self.adapter_info.backend)
    }

    /// Öffnet ein eigenes Gerät ohne Fenster (Tests, Kommandozeile, Benchmarks).
    ///
    /// Nur Adapter, deren Name `name_filter` enthält (ohne Groß-/Kleinschreibung; leer = erster),
    /// auf den angegebenen Backends. Fordert `TIMESTAMP_QUERY` an, wenn vorhanden, und die
    /// Speichergrenzen des Adapters. Andere Adapter werden nicht geöffnet.
    pub fn open_headless(backends: wgpu::Backends, name_filter: &str) -> Option<GpuContext> {
        let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
        d.backends = backends;
        d.flags = wgpu::InstanceFlags::empty();
        let inst = wgpu::Instance::new(d);
        let adapters = pollster::block_on(inst.enumerate_adapters(backends));
        let filter = name_filter.to_ascii_uppercase();
        let a = adapters.into_iter().find(|a| filter.is_empty() || a.get_info().name.to_ascii_uppercase().contains(&filter))?;
        let feats = a.features() & wgpu::Features::TIMESTAMP_QUERY;
        let al = a.limits();
        let limits = wgpu::Limits {
            max_storage_buffer_binding_size: al.max_storage_buffer_binding_size,
            max_buffer_size: al.max_buffer_size,
            ..Default::default()
        };
        let desc = wgpu::DeviceDescriptor {
            label: Some("fz-gpu"),
            required_features: feats,
            required_limits: limits,
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(a.request_device(&desc)).ok()?;
        Some(GpuContext {
            adapter_info: a.get_info(),
            features: device.features(),
            limits: device.limits(),
            device,
            queue,
        })
    }
}

/// Fehler des GPU-Kerns.
#[derive(Clone, Debug, PartialEq)]
pub enum GpuError {
    /// Gerät verloren (Treiber-Reset, TDR). Nichts mehr auf diesem Gerät starten.
    DeviceLost(String),
    /// Shader oder Pipeline ließ sich nicht bauen.
    Compile(String),
    /// Kombination nicht unterstützt (Formel/Weg/Zahlentyp, Größe).
    Unsupported(String),
    /// Ungültige Eingabe (z. B. Referenz zu kurz).
    Invalid(String),
    /// Speicher reicht nicht.
    OutOfMemory(String),
    /// Ein Submit dauerte länger als die harte Grenze (500 ms); Auftrag abgebrochen.
    SubmitTooLong { ms: f64, budget: u32 },
    /// Selbsttest fehlgeschlagen (double-float auf diesem Gerät unzuverlässig).
    SelfTest(String),
    /// Sonstiger wgpu-Fehler.
    Wgpu(String),
    /// Vorübergehend: Ein Ergebnis kam nicht innerhalb der Frist (z. B. während die Oberfläche die
    /// Surface neu einrichtet). Kein Geräteproblem; der Auftrag darf erneut auf der GPU laufen.
    Busy(String),
}

impl GpuError {
    /// Vorübergehender Fehler ohne Hinweis auf ein Geräteproblem ([`GpuError::Busy`]).
    pub fn is_transient(&self) -> bool {
        matches!(self, GpuError::Busy(_))
    }
}

/// Sprache der Oberfläche: Die Meldung erscheint in der Statuszeile („GPU: …“) und in Fehlermeldungen;
/// die Einzelheiten (`s`) sind technisch und bleiben, wie sie erzeugt wurden.
impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use fz_i18n::trf;
        let text = match self {
            GpuError::DeviceLost(s) => trf!("GPU-Gerät verloren: {}", s),
            GpuError::Compile(s) => trf!("Shader-Fehler: {}", s),
            GpuError::Unsupported(s) => trf!("nicht unterstützt: {}", s),
            GpuError::Invalid(s) => trf!("ungültige Eingabe: {}", s),
            GpuError::OutOfMemory(s) => trf!("GPU-Speicher reicht nicht: {}", s),
            GpuError::SubmitTooLong { ms, budget } => trf!(
                "GPU-Submit dauerte {} ms (Budget {}), Auftrag abgebrochen",
                fz_i18n::dec(*ms, 0),
                budget
            ),
            GpuError::SelfTest(s) => trf!("GPU-Selbsttest: {}", s),
            GpuError::Wgpu(s) => return write!(f, "wgpu: {s}"),
            GpuError::Busy(s) => trf!("GPU vorübergehend nicht bereit: {}", s),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for GpuError {}

/// Nur für Tests und Messungen: Zugriff auf erzeugten WGSL-Quelltext.
#[doc(hidden)]
pub mod internals {
    // P4-C3: K6/K8-Kernel
    pub use crate::two::supported as two_supported;
    pub use crate::codegen::{all_keys, kernel_source};
    pub use crate::ir::{IrNum, delta_fn, eval_delta};
    /// GPU-Mathebibliothek (P4-C2): Prüfkernel und Kennungen.
    pub use crate::trans::{PRELUDE, TRANS, fid, probe_source, run_kernel, run_probe};
    pub use crate::ir::{C as IrC, Expr, Leaf, Mode, RelFn};
    pub use crate::codegen::ARITH as ARITH_FOR_TESTS;
}

// Die Engine treibt den Kern aus einem eigenen Thread.
const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    const fn send<T: Send>() {}
    send_sync::<GpuRenderer>();
    send_sync::<DeepReference>();
    send::<FrameJob>();
};

/// V2-QA: Alle Bind-Group-Layouts und Shader bleiben in den Grenzen von `wgpu::Limits::default()`
/// (WebGPU-Mindestwerte). Das Gerät fordert nur größere Puffer an, nicht mehr Bindungen; so baut jede
/// GPU (RTX, AMD-iGPU, DX12) dieselben Pipelines. Vorher fiel die Engine während der Arbeit an der
/// Videofärbung einmal auf die CPU zurück, weil der Färbe-Shader neun Speicherpuffer hatte (Grenze 8).
/// Dieser Test läuft ohne GPU.
#[cfg(test)]
mod limits {
    fn count(entries: &[wgpu::BindGroupLayoutEntry]) -> (u32, u32, u32) {
        let mut storage = 0;
        let mut uniform = 0;
        let mut storage_tex = 0;
        for e in entries {
            match e.ty {
                wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { .. }, .. } => storage += 1,
                wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, .. } => uniform += 1,
                wgpu::BindingType::StorageTexture { .. } => storage_tex += 1,
                _ => {}
            }
        }
        (storage, uniform, storage_tex)
    }

    /// Speicherpuffer im Quelltext eines Moduls (alle Bindungen, auch ungenutzte: die Layouts sind
    /// fest und spiegeln die Bindungen des Moduls).
    fn storage_in_source(src: &str) -> u32 {
        src.lines().filter(|l| !l.trim_start().starts_with("//") && l.contains("var<storage")).count() as u32
    }

    #[test]
    fn layouts_fit_default_limits() {
        let l = wgpu::Limits::default();
        let layouts = [
            ("fz-iter", crate::renderer::iter_layout_entries(false)),
            ("fz-iter-stripe", crate::renderer::iter_layout_entries(true)),
            ("fz-util", crate::renderer::util_layout_entries()),
            ("fz-color", crate::color::color_layout_entries()),
            ("fz-ds8", crate::color::downsample_layout_entries(false)),
            ("fz-ds16", crate::color::downsample_layout_entries(true)),
        ];
        for (name, e) in &layouts {
            let (s, u, t) = count(e);
            assert!(s <= l.max_storage_buffers_per_shader_stage, "{name}: {s} Speicherpuffer, Grenze {}", l.max_storage_buffers_per_shader_stage);
            assert!(u <= l.max_uniform_buffers_per_shader_stage, "{name}: {u} Uniform-Puffer");
            assert!(t <= l.max_storage_textures_per_shader_stage, "{name}: {t} Speichertexturen");
            assert!(e.len() as u32 <= l.max_bindings_per_bind_group, "{name}: zu viele Bindungen");
        }
    }

    #[test]
    fn shaders_fit_default_limits() {
        let max = wgpu::Limits::default().max_storage_buffers_per_shader_stage;
        let mut fixed = vec![
            ("color.wgsl", crate::codegen::COLOR.to_string()),
            ("util.wgsl", crate::codegen::UTIL.to_string()),
            ("selftest.wgsl", crate::codegen::SELFTEST.to_string()),
            ("downsample.wgsl", include_str!("wgsl/downsample.wgsl").to_string()),
        ];
        fixed.push(("trans probe", crate::trans::probe_source(true)));
        for (name, src) in &fixed {
            let n = storage_in_source(src);
            assert!(n <= max, "{name}: {n} Speicherpuffer, Grenze {max}");
        }
        let mut keys = crate::codegen::all_keys();
        keys.extend(crate::generic::keys());
        let mut checked = 0;
        for k in keys {
            let Some(src) = crate::codegen::kernel_source(k, true) else { continue };
            let n = storage_in_source(&src);
            let layout = crate::renderer::iter_layout_entries(k.has_stripe());
            assert!(n <= max, "{}: {n} Speicherpuffer, Grenze {max}", k.label());
            assert!(n <= count(&layout).0, "{}: {n} Speicherpuffer im Shader, das Layout hat nur {}", k.label(), count(&layout).0);
            checked += 1;
        }
        assert!(checked > 100, "nur {checked} Kernel geprüft");
    }
}
