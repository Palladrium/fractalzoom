//! Präfix-Strom auf der GPU (P5, Entwurf `docs/entwurf/v2-funktionen.md` §8; Herleitung
//! `docs/herleitung/strom.md`).
//!
//! Orbit- und BLA-Puffer werden einmal mit voller Kapazität angelegt (`max_iter + 2` Werte bzw. je
//! Ebene `cap >> k` Einträge); die Engine schreibt neue Werte und Knoten nach, sobald der
//! Referenz-Thread sie veröffentlicht. Vor jedem Submit schreibt [`GpuStream::write_params`] den
//! Stand in das Uniform des Auftrags:
//!
//! - `P.st.x = avail` (gültige Orbitwerte), `P.st.y = 0` solange der Orbit läuft;
//! - `P.last` = sehr groß, bis das Ende feststeht (dann der wahre Endindex, `P.st.y = 1`);
//! - BLA-Ebenen mit fester Lage und wachsender Zahl (`P.bla`);
//! - am Ende die Zyklus-Schleife (`P.st.z`, `P.lpm`, `P.lpe`).
//!
//! Der Kernel parkt Pixel, deren nächster Schritt oder Sprung noch nicht vorliegt (bitgleich zur
//! Rechnung nacheinander, siehe `wgsl/deep_scaled.wgsl`). Ohne Strom gilt `avail = ∞`, `final`.

use std::sync::Arc;

use fz_core::{BlaEntry, CycleLoop, FormulaId, OrbitZ, ReferenceOrbit};
use parking_lot::Mutex;

use crate::numtype::OrbitFormat;
use crate::reference::{DeepReference, GpuOrbit, bla_abs, bla_stride, comp_df, pack_bla_entry, pack_orbit_value};
use crate::{GpuError, GpuRenderer};

/// Solange das Ende offen ist: `P.last` (kein Rebasing „am Ende“).
const OPEN_LAST: u32 = 0x7fff_ffff;

/// Uniform-Offsets in `job::Params` (Bytes).
const OFF_LAST: u64 = 32;
const OFF_NLEVELS: u64 = 44;
const OFF_BLA: u64 = 224;
const OFF_ST: u64 = 784;

struct BlaLayout {
    buf: wgpu::Buffer,
    min_level: u32,
    /// (Offset, Kapazität) je Ebene ab `min_level`
    levels: Vec<(u32, u32)>,
    stride: usize,
    abs: bool,
}

#[derive(Clone, Debug, Default)]
struct State {
    avail: u32,
    counts: Vec<u32>,
    /// Endindex und Schleife, sobald der Orbit fertig ist
    fin: Option<(u32, Option<CycleLoop>)>,
    version: u64,
}

/// Wachsender Referenzorbit (+ BLA-Tabelle) auf der GPU.
pub struct GpuStream {
    fmt: OrbitFormat,
    formula: FormulaId,
    cap: u32,
    orbit_buf: wgpu::Buffer,
    bla: Option<BlaLayout>,
    st: Mutex<State>,
}

impl std::fmt::Debug for GpuStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let st = self.st.lock();
        f.debug_struct("GpuStream").field("fmt", &self.fmt).field("cap", &self.cap).field("avail", &st.avail).field("final", &st.fin).finish()
    }
}

impl GpuStream {
    /// Mit BLA-Tabelle?
    pub fn has_bla(&self) -> bool {
        self.bla.is_some()
    }

    pub fn format(&self) -> OrbitFormat {
        self.fmt
    }

    /// Gültige Orbitwerte bisher.
    pub fn avail(&self) -> u32 {
        self.st.lock().avail
    }

    pub fn is_final(&self) -> bool {
        self.st.lock().fin.is_some()
    }

    /// Neue Orbitwerte ab `start` (lückenlos). Schreibt in den Puffer (vor dem nächsten Submit).
    pub fn append(&self, r: &GpuRenderer, start: usize, values: &[OrbitZ]) -> Result<(), GpuError> {
        if values.is_empty() {
            return Ok(());
        }
        let end = start + values.len();
        if end > self.cap as usize {
            return Err(GpuError::Unsupported(format!("Strom: {end} Werte > Kapazität {}", self.cap)));
        }
        let mut bytes = Vec::with_capacity(values.len() * self.fmt.stride());
        for &z in values {
            pack_orbit_value(z, self.fmt, &mut bytes);
        }
        r.ctx.queue.write_buffer(&self.orbit_buf, (start * self.fmt.stride()) as u64, &bytes);
        let mut st = self.st.lock();
        st.avail = st.avail.max(end as u32);
        st.version += 1;
        Ok(())
    }

    /// Neue BLA-Einträge der Ebene `level` (ab `min_level` gezählt) ab Index `first`.
    pub fn append_bla(&self, r: &GpuRenderer, level: usize, first: usize, entries: &[BlaEntry]) -> Result<(), GpuError> {
        let Some(b) = &self.bla else { return Ok(()) };
        let Some(&(off, cap)) = b.levels.get(level) else { return Ok(()) };
        let n = (first + entries.len()).min(cap as usize);
        if n <= first {
            return Ok(());
        }
        let full = 1u64 << (b.min_level as u64 + level as u64).min(63);
        let mut bytes = Vec::with_capacity((n - first) * b.stride);
        for e in &entries[..n - first] {
            pack_bla_entry(e, full, self.fmt, b.abs, &mut bytes);
        }
        r.ctx.queue.write_buffer(&b.buf, ((off as usize + first) * b.stride) as u64, &bytes);
        let mut st = self.st.lock();
        if st.counts.len() <= level {
            st.counts.resize(level + 1, 0);
        }
        st.counts[level] = st.counts[level].max(n as u32);
        st.version += 1;
        Ok(())
    }

    /// Ende des Orbits: `len` Werte (Endindex `len − 1`), optionale Zyklus-Schleife.
    pub fn finish(&self, len: usize, cycle: Option<CycleLoop>) {
        let mut st = self.st.lock();
        st.fin = Some((len.saturating_sub(1) as u32, cycle));
        st.version += 1;
    }

    /// Stand ins Uniform eines Auftrags schreiben (vor dem nächsten Submit). Rückgabe: Version.
    pub(crate) fn write_params(&self, r: &GpuRenderer, params: &wgpu::Buffer, written: u64) -> u64 {
        let st = self.st.lock().clone();
        if st.version == written {
            return written;
        }
        let q = &r.ctx.queue;
        let (last, fin) = match st.fin {
            Some((l, _)) => (l, 1u32),
            None => (OPEN_LAST, 0u32),
        };
        q.write_buffer(params, OFF_LAST, &last.to_le_bytes());
        if let Some(b) = &self.bla {
            // Ebenen: offen alle mit Kapazität (Zahl wächst); am Ende nur die nicht leeren (wie `build`)
            let nl = if fin == 1 { st.counts.iter().take_while(|&&c| c > 0).count() } else { b.levels.len() };
            q.write_buffer(params, OFF_NLEVELS, &(nl.min(32) as u32).to_le_bytes());
            let mut w = [0u32; 64];
            for (k, &(off, _)) in b.levels.iter().take(32).enumerate() {
                w[2 * k] = off;
                w[2 * k + 1] = st.counts.get(k).copied().unwrap_or(0);
            }
            q.write_buffer(params, OFF_BLA, bytemuck::cast_slice(&w));
        }
        // st (avail, final, Schleifenstart), lpm, lpe
        let mut stv = [st.avail, fin, u32::MAX, 0u32];
        let mut lpm = [0f32; 4];
        let mut lpe = [0i32; 4];
        if let Some((_, Some(c))) = st.fin
            && c.start < st.avail
        {
            let (hx, lx, ex) = comp_df(c.delta.re, c.delta.exp_re);
            let (hy, ly, ey) = comp_df(c.delta.im, c.delta.exp_im);
            stv[2] = c.start;
            lpm = [hx, hy, lx, ly];
            lpe = [ex, ey, 0, 0];
        }
        let mut bytes = Vec::with_capacity(48);
        bytes.extend_from_slice(bytemuck::cast_slice(&stv));
        bytes.extend_from_slice(bytemuck::cast_slice(&lpm));
        bytes.extend_from_slice(bytemuck::cast_slice(&lpe));
        q.write_buffer(params, OFF_ST, &bytes);
        st.version
    }
}

impl GpuRenderer {
    /// P5 §8: Legt einen Strom für einen Orbit mit höchstens `cap_values` Werten an (Format nach dem
    /// Zahlentyp des Auftrags). `bla_min_level`: mit BLA-Tabelle (unterste gespeicherte Ebene).
    pub fn create_stream(
        &self,
        formula: FormulaId,
        fmt: OrbitFormat,
        cap_values: u64,
        bla_min_level: Option<u32>,
    ) -> Result<Arc<GpuStream>, GpuError> {
        self.check_lost()?;
        let dev = &self.ctx.device;
        let cap = cap_values.clamp(2, (u32::MAX / 2) as u64) as u32;
        let limit = self.ctx.limits.max_storage_buffer_binding_size.min(self.ctx.limits.max_buffer_size);
        let osize = cap as u64 * fmt.stride() as u64;
        if osize > limit {
            return Err(GpuError::Unsupported(format!("Strom: Orbitpuffer {osize} Byte > {limit}")));
        }
        let scope = dev.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let mk = |label: &str, size: u64| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(16),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let orbit_buf = mk("fz-stream-orbit", osize);
        let bla = match (bla_min_level, fmt != OrbitFormat::Plain) {
            (Some(ml), true) => {
                let abs = bla_abs(formula);
                let stride = bla_stride(fmt, abs);
                let mut levels = Vec::new();
                let mut off = 0u32;
                let mut k = ml.max(1);
                while k < 31 && levels.len() < 32 {
                    let c = (cap >> k) + 1;
                    if c <= 1 && (cap >> k) == 0 {
                        break;
                    }
                    levels.push((off, c));
                    off += c;
                    k += 1;
                }
                let bsize = off as u64 * stride as u64;
                if bsize > limit {
                    return Err(GpuError::Unsupported(format!("Strom: BLA-Puffer {bsize} Byte > {limit}")));
                }
                Some(BlaLayout { buf: mk("fz-stream-bla", bsize), min_level: ml.max(1), levels, stride, abs })
            }
            _ => None,
        };
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(GpuError::OutOfMemory(format!("Strom: {e}")));
        }
        Ok(Arc::new(GpuStream { fmt, formula, cap, orbit_buf, bla, st: Mutex::new(State::default()) }))
    }

    /// P5 §8: Referenz für Aufträge, die aus dem Strom rechnen (`stub`: Formel und
    /// `ref_offset` des Orbits; die Werte kommen aus dem Strom).
    pub fn stream_reference(&self, stream: &Arc<GpuStream>, stub: Arc<ReferenceOrbit>) -> Result<Arc<DeepReference>, GpuError> {
        if stub.formula != stream.formula {
            return Err(GpuError::Invalid("Strom gehört zu einer anderen Formel".into()));
        }
        let mut d = DeepReference::new_set(vec![(stub, None)], 0)?;
        d.stream = Some(stream.clone());
        let (min_level, levels) = match &stream.bla {
            Some(b) => (b.min_level, b.levels.iter().map(|&(o, _)| (o, 0)).collect()),
            None => (0, Vec::new()),
        };
        let g = GpuOrbit {
            orbit_buf: stream.orbit_buf.clone(),
            bla_buf: stream.bla.as_ref().map(|b| b.buf.clone()),
            last: OPEN_LAST,
            min_level,
            levels,
            base1: u32::MAX,
            last1: u32::MAX,
            min_level1: 0,
            levels1: Vec::new(),
            rebase: 0,
            bytes: stream.orbit_buf.size() + stream.bla.as_ref().map_or(0, |b| b.buf.size()),
        };
        d.preset_gpu(stream.fmt, Arc::new(g));
        Ok(Arc::new(d))
    }
}
