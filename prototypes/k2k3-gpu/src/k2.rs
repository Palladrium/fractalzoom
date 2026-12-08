//! K2: GPU-Zahlentypen. Pro Typ: Probe 64×64, dann Bild (oder Stichprobe), Vergleich mit der
//! CPU-Wahrheit, Durchsatz aus den GPU-Zeitstempeln.

use std::path::PathBuf;
use std::time::Instant;

use crate::compare::{compare, split_by_chaos, Acc};
use crate::gpu::{self, Gpu, Kernel, Vendor};
use crate::image::{self, Px};
use crate::kernels::{pack_orbit, NumType, Spacing, ALL_TYPES};
use crate::num::Real;
use crate::run::{run, Job, RunOpts, RunResult};
use crate::scenes::{self, Prepared, Scene};
use crate::truth::{self, Method, Truth};
use crate::Args;

/// Szene mit Referenzorbit für ein Bild W×H.
pub struct Ctx {
    pub scene: Scene,
    pub prep: Prepared,
    pub w: usize,
    pub h: usize,
    pub sp: Spacing,
    /// GPU-BLA-Tabelle (nur fexp+bla), nach ε gecacht
    pub bla: std::cell::RefCell<Option<std::rc::Rc<crate::gpubla::Packed>>>,
}

pub fn prepare(key: &str, w: usize, h: usize, zoom: Option<String>, maxiter: Option<u64>) -> Ctx {
    let mut sc = *scenes::find(key);
    if let Some(z) = zoom {
        sc.zoom = Box::leak(z.into_boxed_str());
    }
    if let Some(m) = maxiter {
        sc.maxiter = m;
    }
    let prep = scenes::prepare(&sc, w, h, true);
    eprintln!(
        "[szene] {} Zoom {} {}×{}: {} Bit, Referenz {} It. ({:?}) in {:.2} s, Pixelabstand 2^{:.1}",
        sc.key,
        sc.zoom,
        w,
        h,
        prep.bits,
        prep.orbit.len_iters(),
        prep.orbit.stop,
        prep.orbit.seconds,
        prep.view.spacing.log2_abs()
    );
    let sp = Spacing::from(prep.view.spacing);
    Ctx { scene: sc, prep, w, h, sp, bla: Default::default() }
}

pub fn to_px(out: &[(i32, f32)]) -> Vec<Px> {
    out.iter().map(|&(n, f)| Px { n: n as i64, frac: f }).collect()
}

pub struct GpuRun {
    pub px: Vec<Px>,
    pub res: RunResult,
    /// logische Iterationen (innen = maxiter) aller fertigen Pixel
    pub iters: u64,
    /// Zusatzinfo (BLA-Tabelle)
    pub info: String,
}

impl GpuRun {
    /// Pixel-Iterationen pro Sekunde (GPU-Zeit)
    pub fn rate(&self) -> f64 {
        self.iters as f64 / (self.res.gpu_ms_total / 1e3)
    }
}

pub fn gpu_render(g: &Gpu, k: &Kernel, ctx: &Ctx, orbit: &[u8], idx: Option<&[u32]>, o: &RunOpts) -> GpuRun {
    let table = if k.ty == NumType::FexpBla {
        let eps = crate::gpubla::EPS_LOG2.load(std::sync::atomic::Ordering::Relaxed);
        let mut c = ctx.bla.borrow_mut();
        if c.as_ref().is_none_or(|p| p.eps_log2 != eps) {
            *c = Some(std::rc::Rc::new(crate::gpubla::pack_table(&ctx.prep)));
        }
        c.clone()
    } else {
        None
    };
    let info = table
        .as_ref()
        .map(|t| format!("{} Ebenen, {} Einträge, {:.1} MiB, Aufbau {:.0} ms", t.levels, t.entries, t.bytes.len() as f64 / 1048576.0, t.build_s * 1e3))
        .unwrap_or_default();
    let job = Job {
        width: ctx.w as u32,
        height: ctx.h as u32,
        maxiter: ctx.scene.maxiter as u32,
        orbit,
        orbit_len: ctx.prep.orbit.z.len(),
        spacing: &ctx.sp,
        pixels: idx,
        extra: table.as_ref().map(|t| t.bytes.as_slice()),
        flags: 0,
    };
    let res = run(g, k, &job, o);
    let px = to_px(&res.out);
    let iters = truth::count_iters(&px.iter().copied().filter(|p| p.n != -2).collect::<Vec<_>>(), ctx.scene.maxiter);
    GpuRun { px, res, iters, info }
}

/// Probe: 64×64 aus der Bildmitte, Startbudget <= 200. Gibt die Zeit pro Submit aus.
pub fn probe(g: &Gpu, k: &Kernel, ctx: &Ctx, orbit: &[u8], target_ms: f64) -> Result<GpuRun, String> {
    let crop = truth::center_crop(ctx.w, ctx.h, 64, 64);
    // Die Probe muss nicht fertig rechnen: höchstens 40 Submits (Ziel: Submit-Zeiten prüfen).
    let o = RunOpts { target_ms, init_budget: 200, max_submits: 40, ..Default::default() };
    let r = gpu_render(g, k, ctx, orbit, Some(&crop), &o);
    eprintln!(
        "[probe] {} {} 64×64: {} Submits, GPU {:.1} ms (max Submit {:.2} ms), {:.2} Mrd. It/s",
        g.label(),
        k.ty.key(),
        r.res.submits,
        r.res.gpu_ms_total,
        r.res.gpu_ms_max,
        r.rate() / 1e9
    );
    match &r.res.aborted {
        Some(a) if !a.starts_with("max_submits") => Err(a.clone()),
        _ => Ok(r),
    }
}

pub fn types_from(a: &Args) -> Vec<NumType> {
    match a.list("--type") {
        None => ALL_TYPES.to_vec(),
        Some(v) if v.len() == 1 && v[0] == "all" => ALL_TYPES.to_vec(),
        Some(v) => v.iter().map(|s| NumType::parse(s)).collect(),
    }
}

pub fn open_from(a: &Args) -> Gpu {
    let vendor = Vendor::parse(&a.get("--gpu").unwrap_or_else(|| "nvidia".into()));
    let backend = gpu::parse_backend(&a.get("--backend").unwrap_or_else(|| "vulkan".into()));
    match Gpu::open(vendor, backend) {
        Some(g) => g,
        None => {
            eprintln!("Kein passender Adapter ({vendor:?}, {backend:?}) - Backend übersprungen.");
            std::process::exit(3);
        }
    }
}

/// Wahrheit für die Auswahl (ganz oder Stichprobe); Stichprobe ab 1e97 automatisch.
pub fn truth_for(ctx: &Ctx, idx: &[u32], sel: &str, m: Method) -> Truth {
    let t = truth::truth(&ctx.scene, &ctx.prep, idx, sel, m);
    eprintln!(
        "[wahrheit] {} {} Pixel, Methode {}, {}",
        ctx.scene.key,
        idx.len(),
        m.key(),
        if t.cached { "aus Cache".to_string() } else { format!("{:.1} s", t.seconds) }
    );
    t
}

pub struct TypeResult {
    pub ty: NumType,
    pub run: Option<GpuRun>,
    pub acc: Option<Acc>,
    pub error: Option<String>,
    pub compile_s: f64,
}

/// Ein Typ auf einer Szene: Kernel bauen, Probe, Lauf, Vergleich.
pub fn run_type(g: &Gpu, ty: NumType, ctx: &Ctx, idx: &[u32], full: bool, tr: Option<&[Px]>, o: &RunOpts) -> TypeResult {
    let mut r = TypeResult { ty, run: None, acc: None, error: None, compile_s: 0.0 };
    if ctx.sp.log2() < ty.min_spacing_log2() {
        r.error = Some(format!("Pixelabstand 2^{:.0} unter dem Bereich von {}", ctx.sp.log2(), ty.key()));
        return r;
    }
    let k = match g.kernel(ty, None) {
        Ok(k) => k,
        Err(e) => {
            r.error = Some(e);
            return r;
        }
    };
    r.compile_s = k.compile_s;
    let orbit = pack_orbit(ty, &ctx.prep.orbit, &ctx.sp);
    if let Err(e) = probe(g, &k, ctx, &orbit, o.target_ms) {
        r.error = Some(format!("Probe: {e}"));
        return r;
    }
    let gr = gpu_render(g, &k, ctx, &orbit, if full { None } else { Some(idx) }, o);
    if let Some(e) = &gr.res.aborted {
        r.error = Some(e.clone());
    }
    if let Some(t) = tr {
        r.acc = Some(compare(&gr.px, t));
    }
    r.run = Some(gr);
    r
}

pub fn cmd_k2(a: &Args) {
    let key = a.get("--scene").unwrap_or_else(|| "s1e12".into());
    let (w, h) = (a.num("--w", 800usize), a.num("--h", 450usize));
    let ctx = prepare(&key, w, h, a.get("--zoom"), a.get("--maxiter").map(|s| s.parse().unwrap()));
    let stride = a.num("--stride", 1usize);
    let full = stride == 1;
    let idx = truth::strided(w, h, stride);
    let method = match a.get("--truth").as_deref() {
        Some("bla") => Method::Bla,
        _ => Method::Plain,
    };
    let sel = if full { "full".to_string() } else { format!("s{stride}") };
    let tr = if a.flag("--no-truth") { None } else { Some(truth_for(&ctx, &idx, &sel, method)) };
    if let (Some(n), Some(t)) = (a.get("--hpcheck").map(|s| s.parse::<usize>().unwrap()), &tr) {
        hp_check(&ctx, &idx, &t.px, n);
    }
    let cls = match (&tr, a.flag("--chaos")) {
        (Some(t), true) => Some(truth::chaos(&ctx.scene, &ctx.prep, &idx, &sel, method, &t.px)),
        _ => None,
    };
    let g = open_from(a);
    let o = RunOpts { target_ms: a.num("--target", 16.0), verbose: a.flag("--verbose"), ..Default::default() };
    let mmin = tr.as_ref().map(|t| image::mu_min(&t.px));
    if let (true, Some(t), Some(mm), true) = (full, &tr, mmin, a.flag("--png")) {
        let p = PathBuf::from(format!("output/{}_cpu.png", ctx.scene.key));
        image::write_png(&p, &t.px, w, h, 0.6, mm).unwrap();
    }
    println!("| Typ | Submits | GPU-Zeit | Wand | max Submit | Mrd. It/s | anderes n | |Δμ| p99 | |Δμ|>0,1 | davon fein/grob/stabil | Status |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---|");
    for ty in types_from(a) {
        let r = run_type(&g, ty, &ctx, &idx, full, tr.as_ref().map(|t| t.px.as_slice()), &o);
        if let Some(gr) = &r.run {
            let acc = r.acc.clone().unwrap_or_default();
            println!(
                "| {} | {} | {:.1} ms | {:.1} ms | {:.2} ms | {:.2} | {:.3} % | {:.2e} | {:.3} % | {} | {} |",
                ty.key(),
                gr.res.submits,
                gr.res.gpu_ms_total,
                gr.res.wall_s * 1e3,
                gr.res.gpu_ms_max,
                gr.rate() / 1e9,
                100.0 * acc.diff_share(),
                acc.dmu_p99,
                100.0 * acc.share_01,
                match (&cls, &tr) {
                    (Some(c), Some(t)) => {
                        let s = split_by_chaos(&gr.px, &t.px, c);
                        format!("{}/{}/{}", s.fine, s.coarse, s.stable)
                    }
                    _ => "–".into(),
                },
                r.error.clone().unwrap_or_else(|| "ok".into())
            );
            if let Some(acc) = &r.acc {
                eprintln!("[k2] {} {}: {}", ctx.scene.key, ty.key(), acc.summary());
            }
            if ty == NumType::F32r {
                eprintln!("[k2] f32r langsame Schritte (floatexp): {}", gr.res.slow_steps);
            }
            if full && a.flag("--png") {
                let mm = mmin.unwrap_or_else(|| image::mu_min(&gr.px));
                let base = format!("output/{}_{}_{}", ctx.scene.key, ty.key(), gpu::backend_key(g.backend));
                image::write_png(&PathBuf::from(format!("{base}.png")), &gr.px, w, h, 0.6, mm).unwrap();
                if let Some(t) = &tr {
                    image::write_diff_png(&PathBuf::from(format!("{base}_diff.png")), &gr.px, &t.px, w, h, cls.as_deref()).unwrap();
                }
            }
        } else {
            println!("| {} | – | – | – | – | – | – | – | – | {} |", ty.key(), r.error.clone().unwrap_or_default());
        }
        if g.is_lost() {
            eprintln!("[k2] Geräteverlust - GPU-Arbeit gestoppt.");
            break;
        }
    }
}

/// Stichprobe in Hochpräzision: CPU-Wahrheit gegen direkte dashu-Rechnung.
pub fn hp_check(ctx: &Ctx, idx: &[u32], truth_px: &[Px], n: usize) -> (usize, usize, f64) {
    let step = (idx.len() / n.max(1)).max(1);
    let pos: Vec<usize> = (step / 2..idx.len()).step_by(step).take(n).collect();
    let sel: Vec<u32> = pos.iter().map(|&q| idx[q]).collect();
    let t0 = Instant::now();
    let direct = truth::hp_direct(&ctx.prep, &sel, ctx.scene.maxiter);
    let secs = t0.elapsed().as_secs_f64();
    let bad = pos.iter().zip(&direct).filter(|&(&q, &d)| truth_px[q].n != d).count();
    eprintln!(
        "[hp] {}: {} Pixel direkt in dashu ({} Bit): {} weichen von der CPU-Wahrheit ab ({:.1} s)",
        ctx.scene.key,
        sel.len(),
        ctx.prep.bits + 64,
        bad,
        secs
    );
    (sel.len(), bad, secs)
}

/// Ergebnis des Selbsttests: Anzahl exakter Fälle von n.
pub struct SelfTest {
    pub n: usize,
    pub fma: usize,
    pub dekker: usize,
    pub sum_plain: usize,
    pub sum_one: usize,
    pub qts_plain: usize,
    pub qts_one: usize,
}

/// fma/two_sum-Selbsttest (ist fma fused? überlebt two_sum den Compiler?).
pub fn selftest(g: &Gpu) -> SelfTest {
    use wgpu::util::DeviceExt;
    let n = 1 << 16;
    let mut rng = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut inp = Vec::with_capacity(n * 2);
    for _ in 0..n {
        let a = f32::from_bits(0x3f00_0000 | (next() as u32 & 0x007f_ffff)) * if next() & 1 == 0 { 1.0 } else { -1.0 };
        let b = f32::from_bits(0x3f00_0000 | (next() as u32 & 0x007f_ffff)) * (2.0f32).powi((next() % 41) as i32 - 20) * if next() & 1 == 0 { 1.0 } else { -1.0 };
        inp.push(a);
        inp.push(b);
    }
    let dev = &g.device;
    let src = include_str!("shaders/selftest.wgsl");
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("selftest"), source: wgpu::ShaderSource::Wgsl(src.into()) });
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("selftest"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let ib = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&inp), usage: wgpu::BufferUsages::STORAGE });
    let one = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[1.0f32, 0.0, 0.0, 0.0]), usage: wgpu::BufferUsages::STORAGE });
    let size = (n * 32) as u64;
    let ob = dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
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
    g.queue.submit([enc.finish()]);
    let bytes = crate::run::read_buffer(g, &ob, size).expect("selftest readback");
    let res: &[f32] = bytemuck::cast_slice(&bytes);
    let mut st = SelfTest { n, fma: 0, dekker: 0, sum_plain: 0, sum_one: 0, qts_plain: 0, qts_one: 0 };
    for i in 0..n {
        let (a, b) = (inp[2 * i] as f64, inp[2 * i + 1] as f64);
        let r = &res[8 * i..8 * i + 8];
        let (p, e, ed, s, t, t1, q1) = (r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64, r[4] as f64, r[5] as f64, r[6] as f64);
        let pok = p == (a * b) as f32 as f64;
        let sok = s == (a + b) as f32 as f64;
        st.fma += usize::from(pok && p + e == a * b);
        st.dekker += usize::from(pok && p + ed == a * b);
        st.sum_plain += usize::from(sok && s + t == a + b);
        st.sum_one += usize::from(sok && s + t1 == a + b);
        st.qts_plain = 0;
        st.qts_one += usize::from(sok && s + q1 == a + b);
    }
    st
}

pub fn cmd_selftest(a: &Args) {
    let g = open_from(a);
    let s = selftest(&g);
    println!(
        "{}: two_prod über fma exakt {}/{n}, two_prod nach Dekker (mit `one`) exakt {}/{n}, two_sum ungeschützt exakt {}/{n}, two_sum mit `one` exakt {}/{n}, quick_two_sum ungeschützt {}/{n}, mit `one` {}/{n}",
        g.label(),
        s.fma,
        s.dekker,
        s.sum_plain,
        s.sum_one,
        s.qts_plain,
        s.qts_one,
        n = s.n
    );
}

/// Eigenrauschen der Wahrheit: Wahrheit gegen Wahrheit an c + 1e-4 px bzw. c + 1e-2 px
/// (gleiche Kennzahlen wie GPU gegen CPU). Nur CPU.
pub fn cmd_noise(a: &Args) {
    let key = a.get("--scene").unwrap_or_else(|| "m4e40".into());
    let (w, h) = (a.num("--w", 800usize), a.num("--h", 450usize));
    let method = match a.get("--truth").as_deref() {
        Some("bla") => Method::Bla,
        _ => Method::Plain,
    };
    let ctx = prepare(&key, w, h, None, None);
    let idx = truth::strided(w, h, 1);
    let tr = truth_for(&ctx, &idx, "full", method);
    for sh in [1e-4, 1e-2] {
        let px = truth::truth_shifted(&ctx.scene, &ctx.prep, &idx, "full", method, sh);
        let acc = compare(&px, &tr.px);
        println!("| {key} | {w}×{h} | +{sh:e} px | {:.2} % | {:.1e} / {:.1e} |", 100.0 * acc.diff_share(), acc.dmu_p50, acc.dmu_p99);
    }
}
