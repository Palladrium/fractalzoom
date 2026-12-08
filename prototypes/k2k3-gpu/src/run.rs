//! K3: fortsetzbare Dispatches mit Iterationsbudget und adaptivem Regler.
//!
//! Ein Submit = ein Compute-Pass mit zwei Dispatches:
//!   1. `iterate` (indirekt, eine Invocation pro aktivem Slot, höchstens `budget` Schritte),
//!   2. `finalize` (1 Thread: Größe des nächsten Dispatches aus dem Kompaktierungszähler).
//! Danach: Zähler (4 Byte aktiv, 4 Byte fertig, ...) und Zeitstempel in einen Staging-Puffer.
//! Die CPU liest den Staging-Puffer, regelt das Budget nach und hört auf, wenn nichts mehr aktiv ist.
//!
//! Sicherheit: Startbudget klein (<= 200 und <= 819.200 Pixelschritte), Wachstum höchstens ×2
//! (×4 unter einem Viertel des Ziels), Halbierung ab `halve_ms`, Abbruch ab `hard_ms`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use wgpu::util::DeviceExt;

use crate::gpu::{Gpu, Kernel};
use crate::kernels::{Params, Spacing};

pub struct Job<'a> {
    pub width: u32,
    pub height: u32,
    pub maxiter: u32,
    /// Orbit im Format des Typs (kernels::pack_orbit)
    pub orbit: &'a [u8],
    /// Anzahl Orbit-Einträge (Z_0..Z_N), last = N
    pub orbit_len: usize,
    pub spacing: &'a Spacing,
    /// Teilmenge der Pixel (Index j·W + i); None = ganzes Bild
    pub pixels: Option<&'a [u32]>,
    /// zusätzlicher Puffer für Binding 8 (BLA-Tabelle), sonst Dummy
    pub extra: Option<&'a [u8]>,
    /// zusätzliche Params-Werte (BLA): flags
    pub flags: u32,
}

#[derive(Clone, Debug)]
pub struct RunOpts {
    pub target_ms: f64,
    pub init_budget: u32,
    pub max_budget: u32,
    pub compact: bool,
    /// Submits gleichzeitig in der Warteschlange (1 = nach jedem Submit warten)
    pub inflight: usize,
    /// Ein einziger Dispatch mit budget = maxiter (nur für gemessen kleine Arbeit!)
    pub one_shot: bool,
    /// fester Budgetwert ohne Regler (für Messreihen), 0 = Regler
    pub fixed_budget: u32,
    pub halve_ms: f64,
    pub hard_ms: f64,
    pub max_submits: usize,
    pub verbose: bool,
    /// Zwischenstände der Ergebnisse nach diesen Submits zurücklesen (progressive Anzeige)
    pub snapshots_at: Vec<usize>,
}

impl Default for RunOpts {
    fn default() -> Self {
        RunOpts {
            target_ms: 16.0,
            init_budget: 200,
            max_budget: u32::MAX,
            compact: true,
            inflight: 1,
            one_shot: false,
            fixed_budget: 0,
            halve_ms: 150.0,
            hard_ms: 500.0,
            max_submits: 200_000,
            verbose: false,
            snapshots_at: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SubmitRec {
    pub budget: u32,
    /// aktive Slots nach diesem Submit
    pub active_after: u32,
    pub gpu_ms: f64,
    /// Wandzeit Submit -> fertig (nur bei inflight = 1 aussagekräftig)
    pub wall_ms: f64,
}

pub struct Snapshot {
    pub after_submit: usize,
    pub out: Vec<(i32, f32)>,
}

pub struct RunResult {
    /// pro Slot: (n, frac), n = -1 innen, -2 nicht fertig
    pub out: Vec<(i32, f32)>,
    pub submits: usize,
    pub gpu_ms_total: f64,
    pub gpu_ms_max: f64,
    /// Wandzeit vom ersten Submit bis "alles fertig" erkannt
    pub wall_s: f64,
    pub setup_s: f64,
    pub readback_s: f64,
    pub recs: Vec<SubmitRec>,
    pub slow_steps: u32,
    pub aborted: Option<String>,
    pub snapshots: Vec<Snapshot>,
    pub halvings: usize,
}

impl RunResult {
    pub fn wall_ms_max(&self) -> f64 {
        self.recs.iter().map(|r| r.wall_ms).fold(0.0, f64::max)
    }
}

const STAGE: u64 = 64; // 32 Byte Zähler + 16 Byte Zeitstempel (+ Reserve)

fn read_staging(gpu: &Gpu, buf: &wgpu::Buffer, idx: wgpu::SubmissionIndex) -> Result<Vec<u8>, String> {
    let ok = Arc::new(AtomicBool::new(false));
    let ok2 = ok.clone();
    buf.map_async(wgpu::MapMode::Read, .., move |r| {
        ok2.store(r.is_ok(), Ordering::SeqCst);
    });
    match gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(idx), timeout: Some(Duration::from_secs(5)) }) {
        Ok(_) => {}
        Err(e) => return Err(format!("poll: {e:?}")),
    }
    if !ok.load(Ordering::SeqCst) {
        // Callback evtl. erst beim nächsten poll
        let _ = gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(5)) });
        if !ok.load(Ordering::SeqCst) {
            return Err("map_async nicht fertig".into());
        }
    }
    let v = buf.get_mapped_range(..).map_err(|e| format!("{e:?}"))?.to_vec();
    buf.unmap();
    Ok(v)
}

pub fn read_buffer(gpu: &Gpu, src: &wgpu::Buffer, size: u64) -> Result<Vec<u8>, String> {
    let st = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_buffer_to_buffer(src, 0, &st, 0, size);
    let idx = gpu.queue.submit([enc.finish()]);
    read_staging(gpu, &st, idx)
}

fn decode_out(bytes: &[u8]) -> Vec<(i32, f32)> {
    bytes
        .chunks_exact(8)
        .map(|c| (i32::from_le_bytes(c[0..4].try_into().unwrap()), f32::from_le_bytes(c[4..8].try_into().unwrap())))
        .collect()
}

fn groups(n: u32) -> [u32; 3] {
    let g = n.div_ceil(64);
    if g == 0 {
        [0, 1, 1]
    } else {
        let gx = g.min(32768);
        [gx, g.div_ceil(gx), 1]
    }
}

/// Rechnet einen Job vollständig (fortsetzbar, mit Regler). Bricht bei Geräteverlust,
/// Fehlern oder einem Submit über `hard_ms` ab (`aborted`).
pub fn run(gpu: &Gpu, k: &Kernel, job: &Job, o: &RunOpts) -> RunResult {
    let t_setup = Instant::now();
    let dev = &gpu.device;
    let npts = job.pixels.map_or((job.width * job.height) as usize, |p| p.len());
    let n32 = npts as u32;
    let mut params = Params::new(k.ty, job.width, job.height, job.maxiter, (job.orbit_len - 1) as u32, n32, job.spacing);
    params.compact = u32::from(o.compact && !o.one_shot);
    params.flags = job.flags;
    let init_cap = (4096u64 * 200 / npts.max(1) as u64).max(1) as u32;
    let mut budget = if o.one_shot {
        job.maxiter
    } else if o.fixed_budget > 0 {
        o.fixed_budget
    } else {
        o.init_budget.min(init_cap).max(1)
    };
    params.budget = budget;
    let usage_s = wgpu::BufferUsages::STORAGE;
    let params_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("params"),
        contents: bytemuck::bytes_of(&params),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let orbit_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("orbit"), contents: job.orbit, usage: usage_s });
    let state_buf = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("state"),
        size: (npts as u64 * 32).max(32),
        usage: usage_s,
        mapped_at_creation: false,
    });
    let init_out: Vec<u8> = (0..npts).flat_map(|_| [(-2i32).to_le_bytes(), 0f32.to_le_bytes()].concat()).collect();
    let out_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("out"),
        contents: &init_out,
        usage: usage_s | wgpu::BufferUsages::COPY_SRC,
    });
    let ident: Vec<u32> = (0..n32).collect();
    let list_a = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("listA"), contents: bytemuck::cast_slice(&ident), usage: usage_s });
    let list_b = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("listB"), size: (npts as u64 * 4).max(4), usage: usage_s, mapped_at_creation: false });
    let g0 = groups(n32);
    let ctr_init: [u32; 8] = [n32, 0, 0, 0, g0[0], g0[1], g0[2], 0];
    let ctr_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ctr"),
        contents: bytemuck::cast_slice(&ctr_init),
        usage: usage_s | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
    });
    let ind_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("indirect"),
        contents: bytemuck::cast_slice(&g0),
        usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
    });
    let pix: Vec<u32> = match job.pixels {
        Some(p) => p.to_vec(),
        None => (0..n32).collect(),
    };
    let pix_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("pix"), contents: bytemuck::cast_slice(&pix), usage: usage_s });
    let extra_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("extra"),
        contents: job.extra.unwrap_or(&[0u8; 16]),
        usage: usage_s,
    });
    let bg = |cur: &wgpu::Buffer, next: &wgpu::Buffer| {
        dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg"),
            layout: &gpu.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: params_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: orbit_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: state_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: out_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: cur.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: next.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: ctr_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: pix_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: extra_buf.as_entire_binding() },
            ],
        })
    };
    let bgs = [bg(&list_a, &list_b), bg(&list_b, &list_a)];
    let ring = o.inflight.max(1);
    let qs = if gpu.has_ts {
        Some(dev.create_query_set(&wgpu::QuerySetDescriptor { label: Some("ts"), ty: wgpu::QueryType::Timestamp, count: 2 * ring as u32 }))
    } else {
        None
    };
    let resolve = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("resolve"),
        size: 256 * ring as u64,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let staging: Vec<wgpu::Buffer> = (0..ring)
        .map(|_| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("staging"),
                size: STAGE,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        })
        .collect();
    // Uploads abschließen, bevor die Zeit läuft
    let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    let setup_s = t_setup.elapsed().as_secs_f64();

    let mut res = RunResult {
        out: Vec::new(),
        submits: 0,
        gpu_ms_total: 0.0,
        gpu_ms_max: 0.0,
        wall_s: 0.0,
        setup_s,
        readback_s: 0.0,
        recs: Vec::new(),
        slow_steps: 0,
        aborted: None,
        snapshots: Vec::new(),
        halvings: 0,
    };
    let t0 = Instant::now();
    let mut parity = 0usize;
    let mut pending: std::collections::VecDeque<(usize, wgpu::SubmissionIndex, Instant, u32)> = Default::default();
    let mut finished = false;
    let mut issued = 0usize;
    let mut last_budget_written = u32::MAX;
    loop {
        // Submits nachschieben
        while !finished && pending.len() < ring && issued < o.max_submits && res.aborted.is_none() {
            let r = issued % ring;
            if budget != last_budget_written {
                gpu.queue.write_buffer(&params_buf, 12, &budget.to_le_bytes());
                last_budget_written = budget;
            }
            let mut enc = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("iter") });
            {
                let tsw = qs.as_ref().map(|q| wgpu::ComputePassTimestampWrites {
                    query_set: q,
                    beginning_of_pass_write_index: Some(2 * r as u32),
                    end_of_pass_write_index: Some(2 * r as u32 + 1),
                });
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("iter"), timestamp_writes: tsw });
                pass.set_pipeline(&k.iterate);
                pass.set_bind_group(0, &bgs[parity], &[]);
                pass.dispatch_workgroups_indirect(&ind_buf, 0);
                pass.set_pipeline(&k.finalize);
                pass.dispatch_workgroups(1, 1, 1);
            }
            enc.copy_buffer_to_buffer(&ctr_buf, 16, &ind_buf, 0, 12);
            if let Some(q) = &qs {
                enc.resolve_query_set(q, (2 * r as u32)..(2 * r as u32 + 2), &resolve, 256 * r as u64);
                enc.copy_buffer_to_buffer(&resolve, 256 * r as u64, &staging[r], 32, 16);
            }
            enc.copy_buffer_to_buffer(&ctr_buf, 0, &staging[r], 0, 32);
            let ts = Instant::now();
            let idx = gpu.queue.submit([enc.finish()]);
            pending.push_back((r, idx, ts, budget));
            issued += 1;
            if params.compact == 1 {
                parity ^= 1;
            }
        }
        let Some((r, idx, ts, b_used)) = pending.pop_front() else { break };
        let bytes = match read_staging(gpu, &staging[r], idx) {
            Ok(b) => b,
            Err(e) => {
                res.aborted = Some(format!("Readback: {e}"));
                break;
            }
        };
        let wall_ms = ts.elapsed().as_secs_f64() * 1e3;
        if gpu.is_lost() {
            res.aborted = Some(format!("GERÄTEVERLUST nach Submit {} (Budget {b_used})", res.submits + 1));
            break;
        }
        let errs = gpu.take_errors();
        if !errs.is_empty() {
            res.aborted = Some(format!("wgpu-Fehler: {}", errs.join("; ")));
            break;
        }
        let w = |i: usize| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap());
        // aktive Pixel: mit Kompaktierung die Listenlänge, ohne über den Fertig-Zähler
        let done = w(2);
        let active = if params.compact == 1 { w(0) } else { n32.saturating_sub(done) };
        res.slow_steps = w(7);
        let gpu_ms = if qs.is_some() {
            let a = u64::from_le_bytes(bytes[32..40].try_into().unwrap());
            let b = u64::from_le_bytes(bytes[40..48].try_into().unwrap());
            b.saturating_sub(a) as f64 * gpu.ts_period_ns / 1e6
        } else {
            wall_ms
        };
        res.submits += 1;
        res.gpu_ms_total += gpu_ms;
        res.gpu_ms_max = res.gpu_ms_max.max(gpu_ms);
        res.recs.push(SubmitRec { budget: b_used, active_after: active, gpu_ms, wall_ms });
        if o.verbose {
            eprintln!(
                "  submit {:5}: budget {:9} aktiv danach {:8} gpu {:8.3} ms wall {:8.3} ms",
                res.submits, b_used, active, gpu_ms, wall_ms
            );
        }
        let t_check = if ring == 1 { gpu_ms.max(wall_ms) } else { gpu_ms };
        if t_check > o.hard_ms {
            res.aborted = Some(format!(
                "Submit {} dauerte {:.1} ms (> {} ms), Budget {b_used}, aktiv {active}: Abbruch",
                res.submits, t_check, o.hard_ms
            ));
            eprintln!("[run] !!! {}", res.aborted.as_ref().unwrap());
            break;
        }
        if o.snapshots_at.contains(&res.submits) {
            if let Ok(b) = read_buffer(gpu, &out_buf, npts as u64 * 8) {
                res.snapshots.push(Snapshot { after_submit: res.submits, out: decode_out(&b) });
            }
        }
        if active == 0 {
            finished = true;
            res.wall_s = t0.elapsed().as_secs_f64();
        }
        // Regler
        if !o.one_shot && o.fixed_budget == 0 {
            if t_check > o.halve_ms {
                budget = (b_used / 2).max(1);
                res.halvings += 1;
                eprintln!("[run] Submit {:.1} ms > {} ms: Budget halbiert auf {budget}", t_check, o.halve_ms);
            } else {
                let up = if t_check < o.target_ms / 4.0 { 4.0 } else { 2.0 };
                let f = (o.target_ms / t_check.max(0.02)).clamp(0.5, up);
                let nb = (b_used as f64 * f).round().clamp(1.0, o.max_budget.min(job.maxiter) as f64) as u32;
                budget = nb;
            }
        }
        if o.one_shot && !finished {
            res.aborted = Some("one-shot nicht fertig".into());
            break;
        }
        if issued >= o.max_submits && pending.is_empty() && !finished {
            res.aborted = Some(format!("max_submits {} erreicht", o.max_submits));
            break;
        }
    }
    if res.wall_s == 0.0 {
        res.wall_s = t0.elapsed().as_secs_f64();
    }
    // restliche Submits abwarten (leere Dispatches)
    let _ = dev.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(5)) });
    let t_rb = Instant::now();
    match read_buffer(gpu, &out_buf, npts as u64 * 8) {
        Ok(b) => res.out = decode_out(&b),
        Err(e) => {
            if res.aborted.is_none() {
                res.aborted = Some(format!("Ergebnis-Readback: {e}"));
            }
            res.out = vec![(-2, 0.0); npts];
        }
    }
    res.readback_s = t_rb.elapsed().as_secs_f64();
    res
}
