//! Färbung auf der GPU (faerbung.md), Supersampling und Auslesen von Bildern.

use fz_color::{Coloring, Transfer};
use fz_core::{RawImage, RawPixel};
use parking_lot::Mutex;
use wgpu::util::DeviceExt;

use crate::codegen;
use crate::job::FrameJob;
use crate::renderer::{map_read, storage, uniform_entry};
use crate::{GpuError, GpuRenderer};

/// Optionen der Färbung.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColorizeOptions {
    /// Noch nicht berechnete Pixel (`PENDING`) mit der Farbe ihres Vorschaupixels füllen
    /// (Block 4×4, oben links). Aus: transparent wie in `fz_color` (Spezifikation).
    pub preview_fill: bool,
}

/// Uniform des Färbe-Shaders (`CParams` in color.wgsl). Die Konstanten der Färbung V2 kommen
/// unverändert aus [`fz_color::Consts`], damit CPU und GPU mit denselben Zahlen rechnen.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct CParams {
    w: u32,
    h: u32,
    transfer: u32,
    flags: u32,
    density: f32,
    offset: f32,
    edge_width: f32,
    newton_shading: f32,
    interior: u32,
    factor: u32,
    n_rules: u32,
    opts: u32,
    cyc_s_int: u32,
    cyc_s_frac: f32,
    cyc_c16: f32,
    cyc_c8: f32,
    cyc_inv_p: f32,
    relief_strength: f32,
    relief_height: f32,
    relief_expo: f32,
    light: [f32; 3],
    gloss: f32,
    half: [f32; 3],
    shininess: f32,
    metal: f32,
    glow_strength: f32,
    glow_inv_width: f32,
    glow_core: f32,
    exposure: f32,
    contrast: f32,
    saturation: f32,
    inv_gamma: f32,
    /// P5 §5: Stripe
    stripe_w: f32,
    stripe_density: f32,
    stripe_offset: f32,
    stripe_mode: u32,
    /// Video: Ausschnitt (`colorize` schreibt `[0, out_w) × [tyo, tyo + out_h)` der Zieltextur aus den
    /// Rohpixeln `(ox, oy)` + Texturposition), feste Statistik, Quantil-Abbildung (color.wgsl).
    out_w: u32,
    out_h: u32,
    ox: u32,
    oy: u32,
    tyo: u32,
    fixed_n_min: u32,
    fixed_u_max: f32,
    map_n: u32,
    map_top: f32,
    pad: [u32; 3],
}

/// Iterationsregel im Speicherpuffer (`Rule` in color.wgsl, 48 Byte).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuRule {
    kind: u32,
    a_int: u32,
    a_frac: f32,
    b_int: u32,
    b_frac: f32,
    every: u32,
    width: f32,
    half_soft: f32,
    opacity: f32,
    color: [f32; 3],
}

impl From<&fz_color::RulePrep> for GpuRule {
    fn from(r: &fz_color::RulePrep) -> GpuRule {
        GpuRule {
            kind: r.kind,
            a_int: r.a_int,
            a_frac: r.a_frac,
            b_int: r.b_int,
            b_frac: r.b_frac,
            every: r.every,
            width: r.width,
            half_soft: r.half_soft,
            opacity: r.opacity,
            color: r.color,
        }
    }
}

/// Größe des Uniforms in Byte.
const CPARAMS_SIZE: u64 = std::mem::size_of::<CParams>() as u64;
/// Fester Teil von `Stats` in color.wgsl (n_min, n_max, total, pad, 4096 Klassen); danach folgt die
/// Quantil-Abbildung des Videos (`Stats::qmap`, Laufzeitlänge, mindestens ein Eintrag gebunden).
const STATS_FIXED: u64 = 16 + 4096 * 4;
const _: () = assert!(CPARAMS_SIZE == 208);
const _: () = assert!(std::mem::size_of::<GpuRule>() == 48);

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct DParams {
    w: u32,
    h: u32,
    f: u32,
    pad: u32,
}

struct ColorRes {
    params: wgpu::Buffer,
    stats: wgpu::Buffer,
    cdf: wgpu::Buffer,
    lut: wgpu::Buffer,
    /// Präfixsummen der LUT in linearem Licht (`LUT_SIZE + 1` × vec4).
    prefix: wgpu::Buffer,
    /// Iterationsregeln (`MAX_RULES` × 48 Byte).
    rules: wgpu::Buffer,
    last_lut: Vec<u32>,
    last_rules: Vec<GpuRule>,
}

pub(crate) struct ColorPipes {
    bgl: wgpu::BindGroupLayout,
    clear: wgpu::ComputePipeline,
    minmax: wgpu::ComputePipeline,
    hist: wgpu::ComputePipeline,
    cdf: wgpu::ComputePipeline,
    colorize: wgpu::ComputePipeline,
    ds8_bgl: wgpu::BindGroupLayout,
    ds16_bgl: wgpu::BindGroupLayout,
    ds8: wgpu::ComputePipeline,
    ds16: wgpu::ComputePipeline,
    lin: wgpu::Buffer,
    res: Mutex<ColorRes>,
    /// P5 §5: Platzhalter für den Zusatzkanal (ohne Stripe)
    aux_dummy: wgpu::Buffer,
}

fn storage_tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: wgpu::TextureFormat::Rgba8Unorm,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

fn tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

/// Bindungen des Färbe-Shaders `color.wgsl`: genau 8 Speicherpuffer, die Grenze von
/// `wgpu::Limits::default()` (siehe [`crate::renderer::iter_layout_entries`]); ein weiterer Kanal muss
/// in einen vorhandenen Puffer (Test `limits::layouts_fit_default_limits`).
pub(crate) fn color_layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    vec![
        uniform_entry(0),
        storage(1, true),
        storage(2, false),
        storage(3, false),
        storage(4, true),
        storage(5, true),
        storage_tex_entry(6),
        storage(7, true),
        storage(8, true),
        storage(9, true),
    ]
}

/// Bindungen der Verkleinerung (`downsample.wgsl`): 8 Bit bzw. 16 Bit.
pub(crate) fn downsample_layout_entries(sixteen: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    if sixteen {
        vec![uniform_entry(0), tex_entry(1), storage(2, true), storage(4, false)]
    } else {
        vec![uniform_entry(0), tex_entry(1), storage(2, true), storage_tex_entry(3)]
    }
}

impl ColorPipes {
    pub(crate) fn new(dev: &wgpu::Device) -> Result<ColorPipes, GpuError> {
        let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fz-color"),
            entries: &color_layout_entries(),
        });
        let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fz-color"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fz-color"),
            source: wgpu::ShaderSource::Wgsl(codegen::COLOR.into()),
        });
        let mk = |layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, e: &str| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(e),
                layout: Some(layout),
                module,
                entry_point: Some(e),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let ds8_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fz-ds8"),
            entries: &downsample_layout_entries(false),
        });
        let ds16_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fz-ds16"),
            entries: &downsample_layout_entries(true),
        });
        let ds_module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fz-downsample"),
            source: wgpu::ShaderSource::Wgsl(include_str!("wgsl/downsample.wgsl").into()),
        });
        let ds8_layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fz-ds8"),
            bind_group_layouts: &[Some(&ds8_bgl)],
            immediate_size: 0,
        });
        let ds16_layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fz-ds16"),
            bind_group_layouts: &[Some(&ds16_bgl)],
            immediate_size: 0,
        });
        let lin_table: Vec<f32> = (0..=255u8).map(fz_color::srgb_to_linear).collect();
        let lin = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-lin"),
            contents: bytemuck::cast_slice(&lin_table),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let mkbuf = |label: &str, size: u64, usage: wgpu::BufferUsages| {
            dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        let res = ColorRes {
            params: mkbuf("fz-cparams", CPARAMS_SIZE, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST),
            stats: mkbuf("fz-cstats", STATS_FIXED + 16, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC),
            cdf: mkbuf("fz-ccdf", 4096 * 8, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST),
            lut: mkbuf("fz-clut", 4096, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST),
            prefix: mkbuf("fz-cprefix", (fz_color::LUT_SIZE as u64 + 1) * 16, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST),
            rules: mkbuf("fz-crules", fz_color::MAX_RULES as u64 * 48, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST),
            last_lut: Vec::new(),
            last_rules: Vec::new(),
        };
        Ok(ColorPipes {
            clear: mk(&layout, &module, "stats_clear"),
            minmax: mk(&layout, &module, "stats_minmax"),
            hist: mk(&layout, &module, "stats_hist"),
            cdf: mk(&layout, &module, "stats_cdf"),
            colorize: mk(&layout, &module, "colorize"),
            ds8: mk(&ds8_layout, &ds_module, "ds_rgba8"),
            ds16: mk(&ds16_layout, &ds_module, "ds_rgba16"),
            bgl,
            ds8_bgl,
            ds16_bgl,
            lin,
            res: Mutex::new(res),
            aux_dummy: dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("fz-aux-dummy"),
                size: 16,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
        })
    }
}

fn pack_rgba(c: [u8; 4]) -> u32 {
    c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16 | (c[3] as u32) << 24
}

fn check_target(t: &wgpu::Texture, w: u32, h: u32) -> Result<(), GpuError> {
    if t.format() != wgpu::TextureFormat::Rgba8Unorm {
        return Err(GpuError::Invalid(format!("Zieltextur muss Rgba8Unorm sein, ist {:?}", t.format())));
    }
    if !t.usage().contains(wgpu::TextureUsages::STORAGE_BINDING) {
        return Err(GpuError::Invalid("Zieltextur braucht STORAGE_BINDING".into()));
    }
    if t.width() < w || t.height() < h {
        return Err(GpuError::Invalid(format!("Zieltextur {}×{} kleiner als {w}×{h}", t.width(), t.height())));
    }
    Ok(())
}

impl GpuRenderer {
    /// Legt eine Farbtextur mit den empfohlenen Verwendungen an
    /// (`TEXTURE_BINDING | STORAGE_BINDING | COPY_SRC | COPY_DST`, `Rgba8Unorm`).
    pub fn create_color_texture(&self, width: u32, height: u32, label: &str) -> wgpu::Texture {
        self.ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// Färbt die Rohdaten eines Auftrags (auch während er noch läuft) in `target`
    /// (`Rgba8Unorm`, sRGB-kodierte Werte, mindestens so groß wie der Auftrag).
    pub fn colorize(&self, job: &FrameJob, coloring: &Coloring, target: &wgpu::Texture, opts: ColorizeOptions) -> Result<(), GpuError> {
        self.colorize_buffer_aux(&job.out_buf, job.aux_buf.as_ref(), job.tile_w, job.tile_h, coloring, target, opts)
    }

    /// P5 §5: Wie [`Self::colorize_raw`], mit Zusatzkanal (Stripe) aus dem Hauptspeicher.
    pub fn colorize_raw_aux(
        &self,
        raw: &RawImage,
        aux: Option<&[fz_core::RawAux]>,
        coloring: &Coloring,
        target: &wgpu::Texture,
        opts: ColorizeOptions,
    ) -> Result<(), GpuError> {
        self.check_lost()?;
        if raw.pixels.len() != (raw.width as usize) * (raw.height as usize) || raw.pixels.is_empty() {
            return Err(GpuError::Invalid("Rohbild leer oder Größe falsch".into()));
        }
        let buf = self.ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-raw-upload"),
            contents: bytemuck::cast_slice::<RawPixel, u8>(&raw.pixels),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let abuf = aux.filter(|a| a.len() == raw.pixels.len()).map(|a| {
            self.ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fz-aux-upload"),
                contents: bytemuck::cast_slice::<fz_core::RawAux, u8>(a),
                usage: wgpu::BufferUsages::STORAGE,
            })
        });
        self.colorize_buffer_aux(&buf, abuf.as_ref(), raw.width, raw.height, coloring, target, opts)
    }

    /// Färbt ein Rohbild aus dem Hauptspeicher (z. B. vom CPU-Renderer) auf der GPU.
    pub fn colorize_raw(&self, raw: &RawImage, coloring: &Coloring, target: &wgpu::Texture, opts: ColorizeOptions) -> Result<(), GpuError> {
        self.check_lost()?;
        if raw.pixels.len() != (raw.width as usize) * (raw.height as usize) || raw.pixels.is_empty() {
            return Err(GpuError::Invalid("Rohbild leer oder Größe falsch".into()));
        }
        let buf = self.ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-raw-upload"),
            contents: bytemuck::cast_slice::<RawPixel, u8>(&raw.pixels),
            usage: wgpu::BufferUsages::STORAGE,
        });
        self.colorize_buffer(&buf, raw.width, raw.height, coloring, target, opts)
    }

    fn colorize_buffer(
        &self,
        raw: &wgpu::Buffer,
        w: u32,
        h: u32,
        c: &Coloring,
        target: &wgpu::Texture,
        opts: ColorizeOptions,
    ) -> Result<(), GpuError> {
        self.colorize_buffer_aux(raw, None, w, h, c, target, opts)
    }

    #[allow(clippy::too_many_arguments)]
    fn colorize_buffer_aux(
        &self,
        raw: &wgpu::Buffer,
        aux: Option<&wgpu::Buffer>,
        w: u32,
        h: u32,
        c: &Coloring,
        target: &wgpu::Texture,
        opts: ColorizeOptions,
    ) -> Result<(), GpuError> {
        self.check_lost()?;
        check_target(target, w, h)?;
        let dev = &self.ctx.device;
        let cp = &self.inner.color;
        let mut res = cp.res.lock();
        let tables = c.tables();
        let lut: Vec<u32> = tables.lut.iter().copied().map(pack_rgba).collect();
        if lut != res.last_lut {
            self.ctx.queue.write_buffer(&res.lut, 0, bytemuck::cast_slice(&lut));
            self.ctx.queue.write_buffer(&res.prefix, 0, bytemuck::cast_slice(&tables.prefix));
            res.last_lut = lut;
        }
        let rules: Vec<GpuRule> = tables.rules.iter().map(GpuRule::from).collect();
        if rules != res.last_rules && !rules.is_empty() {
            self.ctx.queue.write_buffer(&res.rules, 0, bytemuck::cast_slice(&rules));
            res.last_rules = rules.clone();
        }
        let mut params = color_params(c, &tables, w, h, u32::from(opts.preview_fill), rules.len() as u32);
        if aux.is_none() {
            params.opts &= !fz_color::OPT_STRIPE;
        }
        self.ctx.queue.write_buffer(&res.params, 0, bytemuck::bytes_of(&params));
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fz-color"),
            layout: &cp.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: res.params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: raw.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: res.stats.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: res.cdf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: res.lut.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: cp.lin.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 7, resource: res.rules.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: res.prefix.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 9, resource: aux.unwrap_or(&cp.aux_dummy).as_entire_binding() },
            ],
        });
        let (gx, gy) = (w.div_ceil(8), h.div_ceil(8));
        let mut enc = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("fz-colorize") });
        let pass = |enc: &mut wgpu::CommandEncoder, p: &wgpu::ComputePipeline, g: (u32, u32)| {
            let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("fz-color"), timestamp_writes: None });
            cpass.set_pipeline(p);
            cpass.set_bind_group(0, &bg, &[]);
            cpass.dispatch_workgroups(g.0, g.1, 1);
        };
        pass(&mut enc, &cp.clear, (1, 1));
        pass(&mut enc, &cp.minmax, (gx, gy));
        if c.transfer == Transfer::Histogram {
            pass(&mut enc, &cp.hist, (gx, gy));
            pass(&mut enc, &cp.cdf, (1, 1));
        }
        pass(&mut enc, &cp.colorize, (gx, gy));
        self.ctx.queue.submit([enc.finish()]);
        Ok(())
    }

    /// Supersampling: verkleinert `src` (Größe `dst · factor`) in linearem Licht nach `dst`
    /// (Rgba8Unorm mit `STORAGE_BINDING`). Gleiches Ergebnis wie `fz_color::downsample_rgba8` (±1).
    pub fn downsample(&self, src: &wgpu::Texture, dst: &wgpu::Texture, factor: u32) -> Result<(), GpuError> {
        self.check_lost()?;
        let f = factor.max(1);
        let (w, h) = (src.width() / f, src.height() / f);
        check_target(dst, w, h)?;
        let dev = &self.ctx.device;
        let cp = &self.inner.color;
        let pbuf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-dparams"),
            contents: bytemuck::bytes_of(&DParams { w, h, f, pad: 0 }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sv = src.create_view(&Default::default());
        let dv = dst.create_view(&Default::default());
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fz-ds8"),
            layout: &cp.ds8_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: pbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sv) },
                wgpu::BindGroupEntry { binding: 2, resource: cp.lin.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&dv) },
            ],
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut p = enc.begin_compute_pass(&Default::default());
            p.set_pipeline(&cp.ds8);
            p.set_bind_group(0, &bg, &[]);
            p.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        self.ctx.queue.submit([enc.finish()]);
        Ok(())
    }

    /// Supersampling nach 16 Bit je Kanal (sRGB-kodiert, Mittelung in linearem Licht), für Exporte.
    /// Rückgabe: RGBA16, Zeile für Zeile, Größe `src / factor`.
    pub fn downsample_rgba16(&self, src: &wgpu::Texture, factor: u32) -> Result<Vec<u16>, GpuError> {
        self.check_lost()?;
        let f = factor.max(1);
        let (w, h) = (src.width() / f, src.height() / f);
        let dev = &self.ctx.device;
        let cp = &self.inner.color;
        let pbuf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-dparams"),
            contents: bytemuck::bytes_of(&DParams { w, h, f, pad: 0 }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let size = (w as u64 * h as u64 * 8).max(8);
        let out = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fz-out16"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let sv = src.create_view(&Default::default());
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fz-ds16"),
            layout: &cp.ds16_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: pbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sv) },
                wgpu::BindGroupEntry { binding: 2, resource: cp.lin.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: out.as_entire_binding() },
            ],
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut p = enc.begin_compute_pass(&Default::default());
            p.set_pipeline(&cp.ds16);
            p.set_bind_group(0, &bg, &[]);
            p.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        self.ctx.queue.submit([enc.finish()]);
        let bytes = self.read_buffer(&out, 0, w as u64 * h as u64 * 8)?;
        Ok(bytemuck::cast_slice::<u8, u16>(&bytes).to_vec())
    }

    /// Liest eine Rgba8Unorm-Textur (braucht `COPY_SRC`) als RGBA8, Zeile für Zeile.
    pub fn read_rgba8(&self, tex: &wgpu::Texture) -> Result<Vec<u8>, GpuError> {
        self.check_lost()?;
        let (w, h) = (tex.width(), tex.height());
        let row = (w * 4).div_ceil(256) * 256;
        let dev = &self.ctx.device;
        let buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fz-tex-readback"),
            size: row as u64 * h as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let idx = self.ctx.queue.submit([enc.finish()]);
        let flag = map_read(&buf);
        self.wait_mapped(&buf, &flag, Some(idx), std::time::Duration::from_secs(20))?;
        let data = buf.get_mapped_range(..).map_err(|e| GpuError::Wgpu(format!("{e:?}")))?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            out.extend_from_slice(&data[y * row as usize..y * row as usize + (w * 4) as usize]);
        }
        drop(data);
        buf.unmap();
        Ok(out)
    }

    /// Färbt einen Auftrag (ggf. mit Supersampling `factor`) und liest RGBA8 zurück (Export,
    /// Vorschaubilder). Ergebnisgröße: Auftragsgröße / `factor`.
    pub fn render_rgba8(&self, job: &FrameJob, coloring: &Coloring, factor: u32) -> Result<Vec<u8>, GpuError> {
        let big = self.create_color_texture(job.tile_w, job.tile_h, "fz-export-big");
        self.colorize(job, coloring, &big, ColorizeOptions::default())?;
        if factor <= 1 {
            return self.read_rgba8(&big);
        }
        let small = self.create_color_texture(job.tile_w / factor, job.tile_h / factor, "fz-export-small");
        self.downsample(&big, &small, factor)?;
        self.read_rgba8(&small)
    }
}

/// Uniform des Färbe-Shaders für die Färbung `c` (Konstanten aus `tables`, unverändert wie die CPU),
/// ganzes Bild `w × h` ohne Ausschnitt, Statistik aus dem Bild.
fn color_params(c: &Coloring, tables: &fz_color::ColorTables, w: u32, h: u32, flags: u32, n_rules: u32) -> CParams {
    let transfer = match c.transfer {
        Transfer::Linear => 0,
        Transfer::Sqrt => 1,
        Transfer::Log => 2,
        Transfer::Histogram => 3,
    };
    let k = &tables.k;
    CParams {
        w,
        h,
        transfer,
        flags,
        density: c.density,
        offset: c.offset,
        edge_width: c.edge_width,
        newton_shading: c.newton_shading,
        interior: pack_rgba([c.interior[0], c.interior[1], c.interior[2], 255]),
        factor: 1,
        n_rules,
        opts: k.opts,
        cyc_s_int: k.cyc_s_int,
        cyc_s_frac: k.cyc_s_frac,
        cyc_c16: k.cyc_c16,
        cyc_c8: k.cyc_c8,
        cyc_inv_p: k.cyc_inv_p,
        relief_strength: k.relief_strength,
        relief_height: k.relief_height,
        relief_expo: k.relief_expo,
        light: k.light,
        gloss: k.gloss,
        half: k.half,
        shininess: k.shininess,
        metal: k.metal,
        glow_strength: k.glow_strength,
        glow_inv_width: k.glow_inv_width,
        glow_core: k.glow_core,
        exposure: k.exposure,
        contrast: k.contrast,
        saturation: k.saturation,
        inv_gamma: k.inv_gamma,
        // ohne Zusatzkanal wirkt Stripe nicht (wie die CPU mit `aux = None`)
        stripe_w: k.stripe_w,
        stripe_density: k.stripe_density,
        stripe_offset: k.stripe_offset,
        stripe_mode: k.stripe_mode,
        out_w: w,
        out_h: h,
        ox: 0,
        oy: 0,
        tyo: 0,
        fixed_n_min: 0,
        fixed_u_max: 0.0,
        map_n: 0,
        map_top: 0.0,
        pad: [0; 3],
    }
}

// ------------------------------------------------------------------------------------------------
// Video: Färbung der Schlüsselbilder je Videobild (Farbanimation, Leuchten im richtigen Maßstab)

/// Quantil-Abbildung der Videofarben („Gleichmäßig“, `fz_video::colors`) für die GPU.
///
/// Für die Quantilpunkte `q_k` (aufsteigend, `v`-Werte) und den Faktor `scale` gilt auf der CPU
/// `t = frac(t_q(v) · scale)` mit `t_q` stückweise linear (`t_q(q_k) = k · step`, `step = 1/(n − 1)`).
/// Die GPU rechnet je Abschnitt `[q_{k−1}, q_k)` mit vorab in f64 bestimmten Konstanten
/// `base_k = frac((k − 1) · step · scale)` und `kslope_k = step · scale / (q_k − q_{k−1})`:
/// `t = frac(base_k + (v − q_{k−1}) · kslope_k)`, `dt/dv = kslope_k`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoTransfer {
    /// Ganzzahliger Teil von `q_k`.
    pub q_int: Vec<u32>,
    /// Rest `q_k − q_int` (in `[0, 1)`).
    pub q_frac: Vec<f32>,
    /// `base_k` (Eintrag 0 ohne Bedeutung).
    pub base: Vec<f32>,
    /// `kslope_k` (Eintrag 0 ohne Bedeutung; 0 bei leerem Abschnitt).
    pub kslope: Vec<f32>,
    /// `frac(scale)`: Position oberhalb des letzten Quantils.
    pub top: f32,
}

/// GPU-Eintrag (`QEntry` in color.wgsl).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuQEntry {
    qi: u32,
    qf: f32,
    base: f32,
    kslope: f32,
}

/// Rohbild eines Schlüsselbilds auf der GPU (einmal hochgeladen, oft gefärbt).
pub struct GpuRawImage {
    buf: wgpu::Buffer,
    /// Zusatzkanal (Stripe, P5 §5) parallel zu den Rohpixeln, falls vorhanden.
    aux: Option<wgpu::Buffer>,
    pub width: u32,
    pub height: u32,
}

/// Ein Ausschnitt `[x, y, w, h]` eines hochgeladenen Rohbilds mit seiner Färbung.
pub struct CropJob<'a> {
    pub raw: &'a GpuRawImage,
    pub coloring: &'a Coloring,
    pub rect: [u32; 4],
}

/// Höchstens so viele Pixel je Submit (GPU-Sicherheit: kurze Submits, kein TDR auf der iGPU).
const VIDEO_BAND_PX: u32 = 1 << 21;

/// Färbt Video-Schlüsselbilder auf der GPU (faerbung.md, dieselbe Färbung wie `fz_color` ±1, §4):
/// gemeinsame Statistik und Quantil-Abbildung des Videos fest vorgegeben, nur Ausschnitte, mehrere
/// Färbungen je Aufruf mit **einem** Auslesen.
///
/// Eigene Pipelines und Puffer auf dem geteilten Gerät (kein Eingriff in die Engine, kein zweiter
/// Geräteverlust-Rückruf). Fehler (auch Geräteverlust) gibt es als [`GpuError`] zurück; der Aufrufer
/// färbt dann auf der CPU weiter.
pub struct VideoColorizer {
    ctx: crate::GpuContext,
    pipes: ColorPipes,
    /// Eigener Statistik-Puffer (Bindung 2) mit der Quantil-Abbildung am Ende (`set_stats`).
    map: Option<wgpu::Buffer>,
    map_n: u32,
    map_top: f32,
    stats: Option<(u32, f32)>,
    targets: Vec<wgpu::Texture>,
}

impl VideoColorizer {
    /// Legt die Färbe-Pipelines auf dem Gerät an (übersetzt color.wgsl).
    pub fn new(ctx: &crate::GpuContext) -> Result<VideoColorizer, GpuError> {
        let pipes = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ColorPipes::new(&ctx.device)))
            .map_err(|_| GpuError::Invalid("Färbe-Pipelines: Absturz beim Anlegen".into()))??;
        Ok(VideoColorizer { ctx: ctx.clone(), pipes, map: None, map_n: 0, map_top: 0.0, stats: None, targets: Vec::new() })
    }

    /// Passt ein Rohbild dieser Größe in einen Speicherpuffer des Geräts?
    pub fn fits(&self, width: u32, height: u32) -> bool {
        let bytes = width as u64 * height as u64 * std::mem::size_of::<RawPixel>() as u64;
        let l = &self.ctx.limits;
        bytes <= l.max_storage_buffer_binding_size.min(l.max_buffer_size) && width <= l.max_texture_dimension_2d && height <= l.max_texture_dimension_2d
    }

    /// Lädt ein Rohbild hoch.
    pub fn upload_raw(&self, raw: &RawImage) -> Result<GpuRawImage, GpuError> {
        self.upload_raw_aux(raw, None)
    }

    /// Lädt ein Rohbild mit Zusatzkanal (Stripe, parallel zu `raw.pixels`) hoch; ein Zusatzkanal
    /// falscher Länge wird weggelassen (dann wirkt Stripe nicht, wie auf der CPU).
    pub fn upload_raw_aux(&self, raw: &RawImage, aux: Option<&[fz_core::RawAux]>) -> Result<GpuRawImage, GpuError> {
        if raw.pixels.len() != (raw.width as usize) * (raw.height as usize) || raw.pixels.is_empty() {
            return Err(GpuError::Invalid("Rohbild leer oder Größe falsch".into()));
        }
        if !self.fits(raw.width, raw.height) {
            return Err(GpuError::Invalid(format!("Rohbild {}×{} zu groß für den Speicherpuffer", raw.width, raw.height)));
        }
        let buf = self.ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-video-raw"),
            contents: bytemuck::cast_slice::<RawPixel, u8>(&raw.pixels),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let aux = aux.filter(|a| a.len() == raw.pixels.len()).map(|a| {
            self.ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fz-video-aux"),
                contents: bytemuck::cast_slice::<fz_core::RawAux, u8>(a),
                usage: wgpu::BufferUsages::STORAGE,
            })
        });
        Ok(GpuRawImage { buf, aux, width: raw.width, height: raw.height })
    }

    /// Gemeinsame Statistik (`n_min`, `u_max`, Histogramm) und optional die Quantil-Abbildung des
    /// Videos für alle folgenden Färbungen.
    pub fn set_stats(&mut self, stats: &fz_color::ImageColorStats, map: Option<&VideoTransfer>) {
        let res = self.pipes.res.lock();
        let mut cdf = vec![0f32; fz_color::HIST_BINS * 2];
        for k in 0..fz_color::HIST_BINS.min(stats.cdf.len()).min(stats.pdf.len()) {
            cdf[2 * k] = stats.cdf[k];
            cdf[2 * k + 1] = stats.pdf[k];
        }
        self.ctx.queue.write_buffer(&res.cdf, 0, bytemuck::cast_slice(&cdf));
        drop(res);
        self.stats = Some((stats.n_min, stats.u_max));
        self.map_n = 0;
        // Statistik-Puffer (Bindung 2) mit der Quantil-Abbildung am Ende (`Stats::qmap`, color.wgsl);
        // die Statistik-Durchgänge laufen mit fester Statistik nie, der Kopf bleibt ungenutzt.
        let e: Vec<GpuQEntry> = match map.filter(|m| m.q_int.len() >= 2) {
            Some(m) => {
                let n = m.q_int.len().min(m.q_frac.len()).min(m.base.len()).min(m.kslope.len());
                self.map_n = n as u32;
                self.map_top = m.top;
                (0..n).map(|k| GpuQEntry { qi: m.q_int[k], qf: m.q_frac[k], base: m.base[k], kslope: m.kslope[k] }).collect()
            }
            None => vec![GpuQEntry { qi: 0, qf: 0.0, base: 0.0, kslope: 0.0 }],
        };
        let mut bytes = vec![0u8; STATS_FIXED as usize];
        bytes.extend_from_slice(bytemuck::cast_slice(&e));
        self.map = Some(self.ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-video-stats-qmap"),
            contents: &bytes,
            usage: wgpu::BufferUsages::STORAGE,
        }));
    }

    fn target(&mut self, i: usize, w: u32, h: u32) -> wgpu::Texture {
        let ok = self.targets.get(i).is_some_and(|t| t.width() >= w && t.height() >= h);
        if !ok {
            let (ow, oh) = self.targets.get(i).map_or((0, 0), |t| (t.width(), t.height()));
            let t = self.ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("fz-video-color"),
                size: wgpu::Extent3d { width: w.max(ow).max(1), height: h.max(oh).max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            if i < self.targets.len() {
                self.targets[i] = t;
            } else {
                self.targets.push(t);
            }
        }
        self.targets[i].clone()
    }

    /// Färbt die Ausschnitte und liest sie zurück (RGBA8, sRGB, Zeile für Zeile, je Ausschnitt `w × h`).
    /// Die Nachbarschaft (Relief, Glättung) sieht das ganze Rohbild, wie `fz_color::color_at_mapped`.
    pub fn colorize_crops(&mut self, jobs: &[CropJob<'_>]) -> Result<Vec<Vec<u8>>, GpuError> {
        let Some((n_min, u_max)) = self.stats else {
            return Err(GpuError::Invalid("Video-Färbung ohne Statistik".into()));
        };
        let dev = self.ctx.device.clone();
        let queue = self.ctx.queue.clone();
        let mut targets = Vec::with_capacity(jobs.len());
        for (i, j) in jobs.iter().enumerate() {
            let [x, y, w, h] = j.rect;
            if w == 0 || h == 0 || x + w > j.raw.width || y + h > j.raw.height {
                return Err(GpuError::Invalid(format!("Ausschnitt {:?} außerhalb {}×{}", j.rect, j.raw.width, j.raw.height)));
            }
            targets.push(self.target(i, w, h));
        }
        let cp = &self.pipes;
        let mut res = cp.res.lock();
        for (j, target) in jobs.iter().zip(&targets) {
            let [x, y, w, h] = j.rect;
            let c = j.coloring;
            let tables = c.tables();
            let lut: Vec<u32> = tables.lut.iter().copied().map(pack_rgba).collect();
            if lut != res.last_lut {
                queue.write_buffer(&res.lut, 0, bytemuck::cast_slice(&lut));
                queue.write_buffer(&res.prefix, 0, bytemuck::cast_slice(&tables.prefix));
                res.last_lut = lut;
            }
            let rules: Vec<GpuRule> = tables.rules.iter().map(GpuRule::from).collect();
            if rules != res.last_rules && !rules.is_empty() {
                queue.write_buffer(&res.rules, 0, bytemuck::cast_slice(&rules));
                res.last_rules = rules.clone();
            }
            let mut base = color_params(c, &tables, j.raw.width, j.raw.height, 2, rules.len() as u32);
            if j.raw.aux.is_none() {
                base.opts &= !fz_color::OPT_STRIPE;
            }
            base.ox = x;
            base.oy = y;
            base.out_w = w;
            base.fixed_n_min = n_min;
            base.fixed_u_max = u_max;
            base.map_n = self.map_n;
            base.map_top = self.map_top;
            let view = target.create_view(&wgpu::TextureViewDescriptor::default());
            let band = (VIDEO_BAND_PX / w.max(1)).max(8);
            let mut ty = 0;
            while ty < h {
                let bh = band.min(h - ty);
                let mut p = base;
                p.tyo = ty;
                p.out_h = bh;
                let pbuf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("fz-video-cparams"),
                    contents: bytemuck::bytes_of(&p),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("fz-video-color"),
                    layout: &cp.bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: pbuf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: j.raw.buf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: self.map.as_ref().unwrap_or(&res.stats).as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: res.cdf.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 4, resource: res.lut.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 5, resource: cp.lin.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 7, resource: res.rules.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 8, resource: res.prefix.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 9, resource: j.raw.aux.as_ref().unwrap_or(&cp.aux_dummy).as_entire_binding() },
                    ],
                });
                let mut enc = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("fz-video-colorize") });
                {
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("fz-video-color"), timestamp_writes: None });
                    pass.set_pipeline(&cp.colorize);
                    pass.set_bind_group(0, &bg, &[]);
                    pass.dispatch_workgroups(w.div_ceil(8), bh.div_ceil(8), 1);
                }
                queue.submit([enc.finish()]);
                ty += bh;
            }
        }
        drop(res);
        // Ein gemeinsames Auslesen aller Ausschnitte
        let rows: Vec<(u64, u32, u32, u32)> = {
            let mut off = 0u64;
            jobs.iter()
                .map(|j| {
                    let (w, h) = (j.rect[2], j.rect[3]);
                    let row = (w * 4).div_ceil(256) * 256;
                    let o = off;
                    off += row as u64 * h as u64;
                    (o, row, w, h)
                })
                .collect()
        };
        let total = rows.iter().map(|r| r.1 as u64 * r.3 as u64).sum::<u64>().max(4);
        let buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fz-video-readback"),
            size: total,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = dev.create_command_encoder(&Default::default());
        for (t, &(o, row, w, h)) in targets.iter().zip(&rows) {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: o, bytes_per_row: Some(row), rows_per_image: Some(h) } },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
        let idx = queue.submit([enc.finish()]);
        let flag = map_read(&buf);
        wait_mapped_plain(&dev, &buf, &flag, idx, std::time::Duration::from_secs(20))?;
        let data = buf.get_mapped_range(..).map_err(|e| GpuError::Wgpu(format!("{e:?}")))?;
        let out = rows
            .iter()
            .map(|&(o, row, w, h)| {
                let mut v = Vec::with_capacity((w * h * 4) as usize);
                for y in 0..h as usize {
                    let s = o as usize + y * row as usize;
                    v.extend_from_slice(&data[s..s + (w * 4) as usize]);
                }
                v
            })
            .collect();
        drop(data);
        buf.unmap();
        Ok(out)
    }
}

/// Wartet, bis `buf` gemappt ist (wie `GpuRenderer::wait_mapped`, ohne eigenen Verlust-Zustand):
/// Andere Threads, die auf demselben Gerät pollen, können den Rückruf einsammeln; deshalb wird bis
/// zur Frist auch geprüft, ob der Puffer schon gemappt ist.
fn wait_mapped_plain(
    dev: &wgpu::Device,
    buf: &wgpu::Buffer,
    flag: &std::sync::Arc<std::sync::atomic::AtomicU8>,
    idx: wgpu::SubmissionIndex,
    timeout: std::time::Duration,
) -> Result<(), GpuError> {
    use std::sync::atomic::Ordering;
    let deadline = std::time::Instant::now() + timeout;
    if flag.load(Ordering::Acquire) == 0
        && let Err(e) = dev.poll(wgpu::PollType::Wait { submission_index: Some(idx), timeout: Some(timeout) })
    {
        return Err(GpuError::DeviceLost(format!("poll: {e}")));
    }
    let mut pause = std::time::Duration::from_micros(20);
    loop {
        match flag.load(Ordering::Acquire) {
            1 => return Ok(()),
            2 => return Err(GpuError::DeviceLost("map_async fehlgeschlagen".into())),
            _ => {}
        }
        if buf.slice(..).get_mapped_range().is_ok() {
            return Ok(());
        }
        let now = std::time::Instant::now();
        if now >= deadline {
            return Err(GpuError::Busy(fz_i18n::trf!("Auslesen nach {} ms nicht fertig", timeout.as_millis())));
        }
        let _ = dev.poll(wgpu::PollType::Poll);
        std::thread::sleep(pause.min(deadline - now));
        pause = (pause * 2).min(std::time::Duration::from_millis(2));
    }
}
