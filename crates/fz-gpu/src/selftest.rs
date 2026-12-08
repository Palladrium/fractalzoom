//! Selbsttest beim Gerätestart (ADR 002): fusioniert der Compiler `fma`? Bleibt `two_sum` mit dem
//! `one`-Schutz exakt? (K2/K3: Beide NVIDIA-Compiler vereinfachen `(a+b)−a` zu `b`; FXC fusioniert
//! `fma` nicht.)

use wgpu::util::DeviceExt;

use crate::{GpuContext, GpuError};

/// Ergebnis des Selbsttests (Zahl der exakten Fälle von `n`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelfTestResult {
    pub n: usize,
    /// `fma(a, b, −a·b)` liefert den exakten Produktfehler
    pub fma_exact: usize,
    /// Dekker-Produkt (Aufteilung mit 4097, geschützt) exakt
    pub dekker_exact: usize,
    /// two_sum ohne Schutz exakt (zeigt die Compiler-Vereinfachung)
    pub two_sum_plain: usize,
    /// two_sum mit `one`-Schutz exakt
    pub two_sum_protected: usize,
    /// quick_two_sum mit Schutz exakt
    pub quick_two_sum_protected: usize,
    /// Gewählt: fma (sonst Dekker-Produkt)
    pub use_fma: bool,
}

impl SelfTestResult {
    /// double-float ist auf diesem Gerät verlässlich.
    pub fn double_float_ok(&self) -> bool {
        self.two_sum_protected == self.n
            && self.quick_two_sum_protected == self.n
            && (self.use_fma || self.dekker_exact * 1000 >= self.n * 999)
    }
}

pub(crate) fn run(ctx: &GpuContext, read: impl Fn(&wgpu::Buffer, u64) -> Result<Vec<u8>, GpuError>) -> Result<SelfTestResult, GpuError> {
    let n = 1usize << 16;
    let mut rng = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut inp = Vec::with_capacity(n * 2);
    for _ in 0..n {
        let sa = if next() & 1 == 0 { 1.0 } else { -1.0 };
        let a = f32::from_bits(0x3f00_0000 | (next() as u32 & 0x007f_ffff)) * sa;
        let sb = if next() & 1 == 0 { 1.0 } else { -1.0 };
        let b = f32::from_bits(0x3f00_0000 | (next() as u32 & 0x007f_ffff)) * 2f32.powi((next() % 41) as i32 - 20) * sb;
        inp.push(a);
        inp.push(b);
    }
    let dev = &ctx.device;
    let scope_i = dev.push_error_scope(wgpu::ErrorFilter::Internal);
    let scope = dev.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("fz-selftest"),
        source: wgpu::ShaderSource::Wgsl(crate::codegen::SELFTEST.into()),
    });
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("fz-selftest"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let err = pollster::block_on(scope.pop()).or(pollster::block_on(scope_i.pop()));
    if let Some(e) = err {
        return Err(GpuError::Compile(format!("Selbsttest: {e}")));
    }
    let ib = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("fz-selftest-in"),
        contents: bytemuck::cast_slice(&inp),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let one = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("fz-selftest-one"),
        contents: bytemuck::cast_slice(&[1.0f32, 0.0, 0.0, 0.0]),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let size = (n * 32) as u64;
    let ob = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("fz-selftest-out"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("fz-selftest"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ib.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: ob.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: one.as_entire_binding() },
        ],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut p = enc.begin_compute_pass(&Default::default());
        p.set_pipeline(&pipe);
        p.set_bind_group(0, &bg, &[]);
        p.dispatch_workgroups((n / 64) as u32, 1, 1);
    }
    ctx.queue.submit([enc.finish()]);
    let bytes = read(&ob, size)?;
    let res: &[f32] = bytemuck::cast_slice(&bytes);
    let mut st = SelfTestResult { n, ..Default::default() };
    for i in 0..n {
        let (a, b) = (inp[2 * i] as f64, inp[2 * i + 1] as f64);
        let r = &res[8 * i..8 * i + 8];
        let (p, e, ed, s, t, t1, q1) = (r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64, r[4] as f64, r[5] as f64, r[6] as f64);
        let pok = p == (a * b) as f32 as f64;
        let sok = s == (a + b) as f32 as f64;
        st.fma_exact += usize::from(pok && p + e == a * b);
        st.dekker_exact += usize::from(pok && p + ed == a * b);
        st.two_sum_plain += usize::from(sok && s + t == a + b);
        st.two_sum_protected += usize::from(sok && s + t1 == a + b);
        st.quick_two_sum_protected += usize::from(sok && s + q1 == a + b);
    }
    st.use_fma = st.fma_exact == n;
    Ok(st)
}
