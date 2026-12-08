//! Referenzorbit und BLA-Tabelle aus `fz-core` im GPU-Format (einmal hochladen, wiederverwenden).
//!
//! Formate (siehe `codegen.rs`):
//! - Orbit `Plain`: `vec2<f32>` je Eintrag (nur Typ f32).
//! - Orbit `Fe`: f32-Mantissen `(mx, my)` in [0.5, 1) mit eigenem Exponenten je Komponente.
//! - Orbit `Df`: double-float-Mantissen `(hx, lx), (hy, ly)` mit eigenem Exponenten je Komponente.
//! - BLA `Fe`: A, B als komplexes floatexp (f32-Mantissen, gemeinsamer Exponent), r² als
//!   (Mantisse, Exponent). 32 Byte.
//! - BLA `Df`: A, B mit double-float-Mantissen. 48 Byte.
//!
//! Mit Periode (`period = Some(p)`) wird `Z_p = Z_0` angehängt; das Pixel rebased bei
//! `m == last` (formeln.md 2.3, `fz_core::reference::end_index`).
//!
//! **Referenzsatz** (ADR 005, Julia-Modus): Die Spuren liegen hintereinander im Orbitpuffer, die
//! BLA-Tabellen hintereinander im BLA-Puffer. Der Pixelzustand trägt den globalen Index `m`; die
//! Spur folgt aus `m ≥ base1`. Rebasing setzt `m` auf den Anfang der Rebasing-Spur.

use std::collections::HashMap;
use std::sync::Arc;

use fz_core::{BlaTable, CFexp, Fexp, FormulaId, OrbitZ, ReferenceOrbit, ReferenceSet};
use parking_lot::Mutex;
use wgpu::util::DeviceExt;

use crate::numtype::OrbitFormat;
use crate::{GpuError, GpuRenderer};

/// Exponent der Null in den GPU-Formaten (wie `ZE` in arith.wgsl).
pub(crate) const ZE: i32 = -268_435_456;

/// Referenzorbit (+ BLA-Tabelle) für den Deep-Weg. Wird je Zahlenformat beim ersten Gebrauch
/// hochgeladen und danach von allen Aufträgen mit dieser Referenz geteilt.
///
/// `orbit`/`bla` sind die Startspur; im Julia-Modus folgt die kritische Spur in `tracks[1]`
/// (Rebasing-Ziel).
pub struct DeepReference {
    pub orbit: Arc<ReferenceOrbit>,
    pub bla: Option<Arc<BlaTable>>,
    /// Alle Spuren (Orbit, Tabelle); `tracks[0]` = (`orbit`, `bla`).
    pub tracks: Vec<(Arc<ReferenceOrbit>, Option<Arc<BlaTable>>)>,
    /// Spur, auf die Pixel rebasen (Parameterebene 0, Julia-Modus 1).
    pub rebase_track: usize,
    /// Eindeutige Kennung (Durchsatz-Gedächtnis des Reglers je Referenz)
    pub(crate) id: u64,
    gpu: Mutex<HashMap<OrbitFormat, Arc<GpuOrbit>>>,
    /// P4-C1: allgemeiner Referenzsatz (K4/K5, `generic.rs`); dann sind `tracks`/`bla` nur die
    /// Startspur ohne Tabelle.
    pub(crate) generic: Option<crate::generic::GenericRef>,
    /// P5 §8: Präfix-Strom (Orbit und Tabelle wachsen während der Rechnung, `crate::stream`).
    pub(crate) stream: Option<Arc<crate::stream::GpuStream>>,
    /// P5 §5: Orbit mit Stripe-Präfixsummen je Eintrag (je Format und Parametern).
    gpu_stripe: Mutex<HashMap<(OrbitFormat, fz_core::stripe::StripeParams), Arc<GpuOrbit>>>,
}

pub(crate) struct GpuOrbit {
    pub orbit_buf: wgpu::Buffer,
    pub bla_buf: Option<wgpu::Buffer>,
    /// Rebasing-Index (letzter gültiger Index der Startspur im Puffer)
    pub last: u32,
    pub min_level: u32,
    /// (Offset, Anzahl) je BLA-Ebene der Startspur
    pub levels: Vec<(u32, u32)>,
    /// Zweite Spur (Julia: kritischer Orbit): Startindex, letzter Index, unterste Ebene, Ebenen.
    /// Ohne zweite Spur `base1 = u32::MAX`.
    pub base1: u32,
    pub last1: u32,
    pub min_level1: u32,
    pub levels1: Vec<(u32, u32)>,
    /// Startindex der Rebasing-Spur (0 oder `base1`).
    pub rebase: u32,
    pub bytes: u64,
}

impl std::fmt::Debug for DeepReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeepReference")
            .field("formula", &self.orbit.formula)
            .field("len", &self.orbit.z.len())
            .field("period", &self.orbit.period)
            .field("bla_levels", &self.bla.as_ref().map(|b| b.levels.len()))
            .finish()
    }
}

impl DeepReference {
    pub fn formula(&self) -> FormulaId {
        self.orbit.formula
    }

    /// Liegt eine BLA-Tabelle mit mindestens einer Ebene vor (irgendeine Spur)? Strom: wenn er eine
    /// Tabelle aufbaut.
    pub fn has_bla(&self) -> bool {
        self.tracks.iter().any(|(_, t)| t.as_ref().is_some_and(|b| b.levels.iter().any(|l| !l.is_empty())))
            || self.stream.as_ref().is_some_and(|s| s.has_bla())
    }

    /// P5 §8: Präfix-Strom dieser Referenz (falls gestreamt).
    pub fn stream(&self) -> Option<&Arc<crate::stream::GpuStream>> {
        self.stream.as_ref()
    }

    /// P5 §8: GPU-Puffer eines Formats vorgeben (Strom).
    pub(crate) fn preset_gpu(&self, fmt: OrbitFormat, g: Arc<GpuOrbit>) {
        self.gpu.lock().insert(fmt, g);
    }

    /// GPU-Speicher der bisher hochgeladenen Formate in Byte.
    pub fn gpu_bytes(&self) -> u64 {
        self.gpu.lock().values().map(|g| g.bytes).sum()
    }

    pub(crate) fn new(orbit: Arc<ReferenceOrbit>, bla: Option<Arc<BlaTable>>) -> Result<DeepReference, GpuError> {
        DeepReference::new_set(vec![(orbit, bla)], 0)
    }

    pub(crate) fn new_set(tracks: Vec<(Arc<ReferenceOrbit>, Option<Arc<BlaTable>>)>, rebase_track: usize) -> Result<DeepReference, GpuError> {
        if tracks.is_empty() || tracks.len() > 2 {
            return Err(GpuError::Unsupported(format!("Referenzsatz mit {} Spuren", tracks.len())));
        }
        let mut total = 0usize;
        for (k, (orbit, _)) in tracks.iter().enumerate() {
            let n = orbit.z.len() + usize::from(orbit.period.is_some());
            // Startspur im Julia-Modus darf kurz sein (Mitte entkommt sofort): dann rebased das Pixel
            if n < 2 && k == rebase_track {
                return Err(GpuError::Invalid(format!("Referenzorbit zu kurz ({} Einträge)", orbit.z.len())));
            }
            total += n.max(1);
        }
        if total > u32::MAX as usize / 2 {
            return Err(GpuError::Invalid("Referenzorbit zu lang".into()));
        }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (orbit, bla) = tracks[0].clone();
        Ok(DeepReference {
            orbit,
            bla,
            tracks,
            rebase_track: rebase_track.min(1),
            id,
            gpu: Mutex::new(HashMap::new()),
            generic: None,
            stream: None,
            gpu_stripe: Mutex::new(HashMap::new()),
        })
    }

    /// Zahl der Spuren (1 oder 2).
    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    /// Puffer für ein Format (lädt beim ersten Mal hoch).
    pub(crate) fn gpu(&self, r: &GpuRenderer, fmt: OrbitFormat) -> Result<Arc<GpuOrbit>, GpuError> {
        if let Some(g) = self.gpu.lock().get(&fmt) {
            return Ok(g.clone());
        }
        let g = Arc::new(self.upload(r, fmt)?);
        self.gpu.lock().insert(fmt, g.clone());
        Ok(g)
    }

    /// P5 §5: Puffer mit Stripe-Präfixsummen (Eintrag + `sp: f32` + Füllung; Fe 24, Df 32, Plain 16
    /// Byte), lädt beim ersten Mal hoch.
    pub(crate) fn gpu_stripe(&self, r: &GpuRenderer, fmt: OrbitFormat, sp: fz_core::stripe::StripeParams) -> Result<Arc<GpuOrbit>, GpuError> {
        if let Some(g) = self.gpu_stripe.lock().get(&(fmt, sp)) {
            return Ok(g.clone());
        }
        let g = Arc::new(self.upload_with(r, fmt, Some(sp))?);
        self.gpu_stripe.lock().insert((fmt, sp), g.clone());
        Ok(g)
    }

    fn upload(&self, r: &GpuRenderer, fmt: OrbitFormat) -> Result<GpuOrbit, GpuError> {
        self.upload_with(r, fmt, None)
    }

    fn upload_with(&self, r: &GpuRenderer, fmt: OrbitFormat, stripe: Option<fz_core::stripe::StripeParams>) -> Result<GpuOrbit, GpuError> {
        let dev = &r.ctx.device;
        let total_len: usize = self.tracks.iter().map(|(o, _)| o.z.len() + 1).sum();
        let mut bytes: Vec<u8> = Vec::with_capacity(total_len * fmt.stride());
        let mut stripe_bytes: Vec<(f32, usize)> = Vec::new();
        let mut push = |z: OrbitZ| match fmt {
            OrbitFormat::Plain => {
                let (x, y) = z.to_f64();
                bytes.extend_from_slice(&(x as f32).to_le_bytes());
                bytes.extend_from_slice(&(y as f32).to_le_bytes());
            }
            OrbitFormat::Fe => {
                let (mx, ex) = comp_f32(z.re, z.exp_re);
                let (my, ey) = comp_f32(z.im, z.exp_im);
                bytes.extend_from_slice(&mx.to_le_bytes());
                bytes.extend_from_slice(&my.to_le_bytes());
                bytes.extend_from_slice(&ex.to_le_bytes());
                bytes.extend_from_slice(&ey.to_le_bytes());
            }
            OrbitFormat::Df => {
                let (hx, lx, ex) = comp_df(z.re, z.exp_re);
                let (hy, ly, ey) = comp_df(z.im, z.exp_im);
                for v in [hx, lx, hy, ly] {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
                bytes.extend_from_slice(&ex.to_le_bytes());
                bytes.extend_from_slice(&ey.to_le_bytes());
            }
        };
        // Spuren hintereinander; je Spur (Start, letzter Index)
        let mut bounds = Vec::new();
        let mut n = 0u32;
        for (orb, _) in &self.tracks {
            let start = n;
            let mut vals: Vec<OrbitZ> = orb.z.clone();
            if orb.period.is_some() || orb.z.is_empty() {
                vals.push(orb.z.first().copied().unwrap_or(OrbitZ::ZERO));
            }
            // P5 §5: Stripe-Präfixsummen wie auf der CPU (`fz_core::stripe`), als f32 + Füllung
            let pre = stripe.map(|sp| sp.prefix(&vals));
            for (i, &z) in vals.iter().enumerate() {
                push(z);
                if let Some(p) = &pre {
                    stripe_bytes.push((p[i] as f32, i));
                }
                n += 1;
            }
            bounds.push((start, n - 1));
        }
        if stripe.is_some() {
            // Einträge mit Präfixsumme neu verschränken: Wert, sp, Füllung
            let st = fmt.stride();
            let mut out = Vec::with_capacity(bytes.len() / st * (st + 8));
            for (k, chunk) in bytes.chunks(st).enumerate() {
                out.extend_from_slice(chunk);
                out.extend_from_slice(&stripe_bytes[k].0.to_le_bytes());
                out.extend_from_slice(&0f32.to_le_bytes());
            }
            bytes = out;
        }
        let scope = dev.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let orbit_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-orbit"),
            contents: &bytes,
            usage: wgpu::BufferUsages::STORAGE,
        });
        let mut total = bytes.len() as u64;
        // BLA-Tabellen hintereinander; Ebenen-Offsets global im Puffer
        let mut blab: Vec<u8> = Vec::new();
        let mut lv: Vec<(u32, Vec<(u32, u32)>)> = Vec::new();
        for (_, bla) in &self.tracks {
            match (bla.as_ref(), fmt != OrbitFormat::Plain) {
                (Some(t), true) => {
                    // P5 §2: Betragsformeln mit erweitertem Eintrag (q, Spiegelbit)
                    let abs = bla_abs(self.orbit.formula);
                    let base = (blab.len() / bla_stride(fmt, abs).max(1)) as u32;
                    let (b, levels) = pack_bla(t, fmt, abs);
                    blab.extend_from_slice(&b);
                    lv.push((t.min_level, levels.into_iter().map(|(o, c)| (o + base, c)).collect()));
                }
                _ => lv.push((0, Vec::new())),
            }
        }
        let mut bla_buf = None;
        if !blab.is_empty() {
            total += blab.len() as u64;
            bla_buf = Some(dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fz-bla"),
                contents: &blab,
                usage: wgpu::BufferUsages::STORAGE,
            }));
        }
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(GpuError::OutOfMemory(format!("Referenz: {e}")));
        }
        let (min_level, levels) = lv[0].clone();
        let (base1, last1, min_level1, levels1) = match (bounds.get(1), lv.get(1)) {
            (Some(&(b, l)), Some((ml, lvs))) => (b, l, *ml, lvs.clone()),
            _ => (u32::MAX, u32::MAX, 0, Vec::new()),
        };
        let rebase = if self.rebase_track == 1 && base1 != u32::MAX { base1 } else { 0 };
        Ok(GpuOrbit {
            orbit_buf,
            bla_buf,
            last: bounds[0].1,
            min_level,
            levels,
            base1,
            last1,
            min_level1,
            levels1,
            rebase,
            bytes: total,
        })
    }
}

impl DeepReference {
    /// Allgemeiner Referenzsatz (K4/K5)?
    pub fn is_generic(&self) -> bool {
        self.generic.is_some()
    }
}

impl GpuRenderer {
    /// P4-C1: Lädt einen allgemeinen Referenzsatz (`fz_core::hpstep::GenSet`, K4/K5) hoch; die
    /// Puffer entstehen beim ersten Auftrag. `ref_offset` der Startspur: Referenzpunkt − Mitte.
    pub fn upload_generic_set(&self, set: Arc<fz_core::hpstep::GenSet>, ref_offset: CFexp) -> Result<Arc<DeepReference>, GpuError> {
        self.check_lost()?;
        let t0 = &set.tracks[0];
        // nur zur Auskunft (Länge, Versatz); mindestens zwei Werte für `new_set`
        let mut z = t0.z.clone();
        while z.len() < 2 {
            z.push(z.last().copied().unwrap_or(OrbitZ::ZERO));
        }
        let orbit = Arc::new(ReferenceOrbit {
            formula: set.formula,
            z,
            period: None,
            escaped_at: None,
            ref_offset,
            max_log2: 0.0,
            min_log2: 0.0,
            cycle: None,
        });
        let mut d = DeepReference::new_set(vec![(orbit, None)], 0)?;
        d.generic = Some(crate::generic::GenericRef::new(set));
        Ok(Arc::new(d))
    }

    /// Lädt einen Referenzsatz hoch (ADR 005): Spuren und je Spur eine optionale BLA-Tabelle
    /// (`tables` parallel zu `set.tracks`). Höchstens zwei Spuren (Parameterebene, Julia-Modus).
    pub fn upload_reference_set(&self, set: &ReferenceSet, tables: &[Option<Arc<BlaTable>>]) -> Result<Arc<DeepReference>, GpuError> {
        self.check_lost()?;
        let tracks = set.tracks.iter().enumerate().map(|(k, t)| (t.orbit.clone(), tables.get(k).cloned().flatten())).collect();
        Ok(Arc::new(DeepReference::new_set(tracks, set.rebase_track as usize)?))
    }
}

/// Ein Orbitwert im GPU-Format (wie in [`DeepReference::upload`]); auch für den Strom.
pub(crate) fn pack_orbit_value(z: OrbitZ, fmt: OrbitFormat, bytes: &mut Vec<u8>) {
    match fmt {
        OrbitFormat::Plain => {
            let (x, y) = z.to_f64();
            bytes.extend_from_slice(&(x as f32).to_le_bytes());
            bytes.extend_from_slice(&(y as f32).to_le_bytes());
        }
        OrbitFormat::Fe => {
            let (mx, ex) = comp_f32(z.re, z.exp_re);
            let (my, ey) = comp_f32(z.im, z.exp_im);
            bytes.extend_from_slice(&mx.to_le_bytes());
            bytes.extend_from_slice(&my.to_le_bytes());
            bytes.extend_from_slice(&ex.to_le_bytes());
            bytes.extend_from_slice(&ey.to_le_bytes());
        }
        OrbitFormat::Df => {
            let (hx, lx, ex) = comp_df(z.re, z.exp_re);
            let (hy, ly, ey) = comp_df(z.im, z.exp_im);
            for v in [hx, lx, hy, ly] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            bytes.extend_from_slice(&ex.to_le_bytes());
            bytes.extend_from_slice(&ey.to_le_bytes());
        }
    }
}

/// Komponente `v·2^e` (v aus einer normierten CFexp-Mantisse) → (f32-Mantisse in [0.5,1), Exponent).
fn comp_f32(v: f64, e: i32) -> (f32, i32) {
    if v == 0.0 || !v.is_finite() {
        return (0.0, ZE);
    }
    let (m, k) = fz_core::types::frexp(v);
    let mf = m as f32;
    if mf.abs() >= 1.0 { (mf * 0.5, e + k + 1) } else { (mf, e + k) }
}

/// Komponente → (hi, lo, Exponent) mit |hi| in [0.5, 1).
pub(crate) fn comp_df(v: f64, e: i32) -> (f32, f32, i32) {
    if v == 0.0 || !v.is_finite() {
        return (0.0, 0.0, ZE);
    }
    let (m, k) = fz_core::types::frexp(v);
    let h = m as f32;
    let l = (m - h as f64) as f32;
    if h.abs() >= 1.0 { (h * 0.5, l * 0.5, e + k + 1) } else { (h, l, e + k) }
}

/// Komplexe floatexp-Zahl → f32-Mantissen mit gemeinsamem Exponenten (max in [0.5,1)).
fn cfexp_f32(z: CFexp) -> ([f32; 2], i32) {
    if z.is_zero() {
        return ([0.0, 0.0], ZE);
    }
    let z = CFexp::new(z.re, z.im, z.exp);
    let (x, y) = (z.re as f32, z.im as f32);
    if x.abs().max(y.abs()) >= 1.0 { ([x * 0.5, y * 0.5], z.exp + 1) } else { ([x, y], z.exp) }
}

fn cfexp_df(z: CFexp) -> ([f32; 4], i32) {
    if z.is_zero() {
        return ([0.0; 4], ZE);
    }
    let z = CFexp::new(z.re, z.im, z.exp);
    let (hx, hy) = (z.re as f32, z.im as f32);
    let (lx, ly) = ((z.re - hx as f64) as f32, (z.im - hy as f64) as f32);
    if hx.abs().max(hy.abs()) >= 1.0 {
        ([hx * 0.5, lx * 0.5, hy * 0.5, ly * 0.5], z.exp + 1)
    } else {
        ([hx, lx, hy, ly], z.exp)
    }
}

/// r² als (Mantisse in [0.5,1), Exponent); 0 → (0, ZE)
fn r2_of(r: Fexp) -> (f32, i32) {
    if r.m <= 0.0 || !r.m.is_finite() {
        return (0.0, ZE);
    }
    let (m, k) = fz_core::types::frexp(r.m * r.m);
    let e = 2 * r.e + k;
    // Abrunden auf f32 (konservativ: nie größer als der wahre Radius)
    let mut mf = m as f32;
    if mf as f64 > m {
        mf = f32::from_bits(mf.to_bits() - 1);
    }
    if mf >= 1.0 { (0.5, e + 1) } else { (mf, e) }
}

/// P5 §2: Tabelle mit Betrags-Eintrag (`q`, Spiegelbit)? (alle BLA-Formeln außer den holomorphen
/// Potenzformeln)
pub(crate) fn bla_abs(f: FormulaId) -> bool {
    !fz_core::hp::is_power_formula(f)
}

/// Bytes je BLA-Eintrag: holomorph wie [`OrbitFormat::bla_stride`] (Fe 32, Df 48), Betragsformeln
/// Fe 48 (`am, bm, qm, ae, be, qe, fl, rm, re`), Df 72.
pub(crate) fn bla_stride(fmt: OrbitFormat, abs: bool) -> usize {
    match (fmt, abs) {
        (OrbitFormat::Fe, true) => 48,
        (OrbitFormat::Df, true) => 72,
        _ => fmt.bla_stride(),
    }
}

/// Packt die Tabelle. Einträge mit `len ≠ 2^(min_level+k)` bekommen r = 0 (nie benutzt).
/// `abs`: Eintrag mit `q` und Spiegelbit (P5 §2, Layout siehe [`bla_stride`]).
fn pack_bla(t: &BlaTable, fmt: OrbitFormat, abs: bool) -> (Vec<u8>, Vec<(u32, u32)>) {
    let mut out = Vec::new();
    let mut levels = Vec::new();
    let mut off = 0u32;
    for (k, lv) in t.levels.iter().enumerate().take(32) {
        let full = 1u64 << (t.min_level as u64 + k as u64).min(63);
        for e in lv {
            pack_bla_entry(e, full, fmt, abs, &mut out);
        }
        levels.push((off, lv.len() as u32));
        off += lv.len() as u32;
    }
    (out, levels)
}

/// Ein BLA-Eintrag im GPU-Format (`full` = volle Sprunglänge der Ebene; andere Längen bekommen
/// r = 0). Gemeinsam für [`pack_bla`] und den Strom (`crate::stream`).
pub(crate) fn pack_bla_entry(e: &fz_core::BlaEntry, full: u64, fmt: OrbitFormat, abs: bool, out: &mut Vec<u8>) {
    let (rm, re) = if e.len as u64 == full { r2_of(e.r) } else { (0.0, ZE) };
    match fmt {
        OrbitFormat::Fe if abs => {
            let (a, ae) = cfexp_f32(e.a);
            let (b, be) = cfexp_f32(e.b);
            let (q, qe) = cfexp_f32(e.q);
            for v in [a[0], a[1], b[0], b[1], q[0], q[1]] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for v in [ae, be, qe] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&u32::from(e.flip).to_le_bytes());
            out.extend_from_slice(&rm.to_le_bytes());
            out.extend_from_slice(&re.to_le_bytes());
        }
        OrbitFormat::Df if abs => {
            let (a, ae) = cfexp_df(e.a);
            let (b, be) = cfexp_df(e.b);
            let (q, qe) = cfexp_df(e.q);
            for v in a.iter().chain(b.iter()).chain(q.iter()) {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for v in [ae, be, qe] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&u32::from(e.flip).to_le_bytes());
            out.extend_from_slice(&rm.to_le_bytes());
            out.extend_from_slice(&re.to_le_bytes());
        }
        OrbitFormat::Fe => {
            let (a, ae) = cfexp_f32(e.a);
            let (b, be) = cfexp_f32(e.b);
            for v in [a[0], a[1], b[0], b[1]] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&ae.to_le_bytes());
            out.extend_from_slice(&be.to_le_bytes());
            out.extend_from_slice(&rm.to_le_bytes());
            out.extend_from_slice(&re.to_le_bytes());
        }
        OrbitFormat::Df => {
            let (a, ae) = cfexp_df(e.a);
            let (b, be) = cfexp_df(e.b);
            for v in a.iter().chain(b.iter()) {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&ae.to_le_bytes());
            out.extend_from_slice(&be.to_le_bytes());
            out.extend_from_slice(&rm.to_le_bytes());
            out.extend_from_slice(&re.to_le_bytes());
        }
        OrbitFormat::Plain => {}
    }
}
