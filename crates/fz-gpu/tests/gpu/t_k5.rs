//! Deep-Regression GPU gegen CPU an den K5-Orten (Minibrot-Kette im Seahorse Valley, 1e97 … 1e1135).
//!
//! Aufbau wie in der Engine: Referenz aus `fz_core::reference::auto_reference` (Präzision
//! `bits_for_zoom + 40`; bei 4e755/1e1135 der Kern der K5-Datei direkt), BLA-Tabellen mit
//! `dc_max_for · 1,25`, ε = 2^-24 für die f32-Mantisse und 2^-40 für dfexp und die CPU.
//! Vergleich: `μ = n + frac` je Pixel gegen den CPU-Deep-Renderer aus `fz-core` (gleiche Referenz,
//! ε = 2^-40, f64/floatexp). Abweichende Pixel (|Δμ| > [`TOL`] oder andere Art) bekommen einen
//! Chaos-Test: Die CPU rechnet das Pixel um ±s Pixelabstände verschoben (x und y) nach. Liegt das
//! GPU-μ im Bereich dieser CPU-Werte (± [`TOL`]), entspricht der Fehler einer Verschiebung um
//! höchstens s. Stufen s = 1e-8, 1e-4, 1e-2 px; was auch bei 1e-2 px nicht erklärt ist, ist ein
//! **stabiler** Fehler.
//!
//! Ausgabe (`target/tmp/k5/`): je Ort das CPU-Bild, je Typ das GPU-Bild (Standardfärbung) und eine
//! Abweichungskarte: grau = gleich, gelb = erklärt durch 1e-8 px, orange = 1e-4 px,
//! braun = 1e-2 px, **rot = stabil**, magenta = Art verschieden (innen/entkommen) und stabil.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use fz_core::frame::{FrameSpec, no_progress};
use fz_core::reference::{AutoOptions, OrbitOptions, PeriodStop, Reference};
use fz_core::render::deep::{DeepContext, PreparedOrbit};
use fz_core::types::flags;
use fz_core::{BlaTable, FormulaId, Location, RawImage, RawPixel, RefPoint};
use fz_gpu::NumType;

use crate::common::{gpu, par_map};
use crate::t_deep::deep_desc;

/// Grenze für „gleich“ in μ = n + frac.
pub const TOL: f64 = 0.05;
/// Stufen des Chaos-Tests (Pixelabstände).
pub const SHIFTS: [f64; 3] = [1e-8, 1e-4, 1e-2];

pub struct K5Scene {
    pub key: &'static str,
    text: &'static str,
    zoom_log10: f64,
    pub max_iter: u64,
    /// Referenz = Kern aus der Datei (sonst `auto_reference` wie die Engine)
    nucleus_from_file: bool,
}

pub const SCENES: [K5Scene; 4] = [
    K5Scene {
        key: "m1e97",
        text: include_str!("../../../../prototypes/k5-bla/coords/m1e97.txt"),
        zoom_log10: 97.0,
        max_iter: 1_000_000,
        nucleus_from_file: false,
    },
    K5Scene {
        key: "m2e333",
        text: include_str!("../../../../prototypes/k5-bla/coords/m2e333.txt"),
        zoom_log10: 333.301_029_995_663_9,
        max_iter: 5_000_000,
        nucleus_from_file: false,
    },
    K5Scene {
        key: "m4e755",
        text: include_str!("../../../../prototypes/k5-bla/coords/m4e755.txt"),
        zoom_log10: 755.602_059_991_327_9,
        max_iter: 20_000_000,
        nucleus_from_file: true,
    },
    K5Scene {
        key: "m1e1135",
        text: include_str!("../../../../prototypes/k5-bla/coords/m1e1135.txt"),
        zoom_log10: 1135.0,
        max_iter: 50_000_000,
        nucleus_from_file: true,
    },
];

/// Flachere Orte derselben Kette (nur Diagnose: Wo trägt die f32-Mantisse?).
pub const EXTRA_SCENES: [K5Scene; 2] = [
    K5Scene {
        key: "m1e30",
        text: "re=-0.7436438870371510000452395290768390361\nim=0.1318259042053301551780591644892843100\nperiod=0",
        zoom_log10: 30.0,
        max_iter: 100_000,
        nucleus_from_file: false,
    },
    K5Scene {
        key: "m1e60",
        text: include_str!("../../../../prototypes/k5-bla/coords/m1e97.txt"),
        zoom_log10: 60.0,
        max_iter: 1_000_000,
        nucleus_from_file: false,
    },
];

pub fn scene_by_key(key: &str) -> &'static K5Scene {
    SCENES.iter().chain(EXTRA_SCENES.iter()).find(|s| s.key == key).expect("Ort")
}

fn coord(text: &str, which: &str) -> String {
    text.lines().find_map(|l| l.trim().strip_prefix(&format!("{which}=")).map(str::to_string)).unwrap_or_default()
}

impl K5Scene {
    pub fn location(&self) -> Location {
        let mut l = Location::from_decimal(FormulaId::Mandelbrot, &coord(self.text, "re"), &coord(self.text, "im"), self.zoom_log10 * 10f64.log2())
            .expect("K5-Koordinaten");
        l.max_iter = self.max_iter;
        l
    }

    fn file_period(&self) -> u32 {
        coord(self.text, "period").parse().expect("period")
    }
}

/// Referenz wie in der Engine (`refs::compute`, Ziel „Auto“): Präzision `bits_for_zoom + 40`,
/// `auto_reference` mit Kernsuche. Zwischengespeichert je Ort und Bildgröße.
pub fn reference(s: &K5Scene, w: u32, h: u32) -> Arc<Reference> {
    type Cache = Mutex<HashMap<(String, u32, u32), Arc<Reference>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let k = (s.key.to_string(), w, h);
    if let Some(r) = cache.lock().unwrap().get(&k) {
        return r.clone();
    }
    let t0 = Instant::now();
    let loc = s.location();
    let need = fz_core::location::bits_for_zoom(loc.zoom_log2, h) + 40;
    let mut l = loc.clone();
    if need > l.frac_bits {
        let sh = (need - l.frac_bits) as usize;
        l.center_re = &l.center_re << sh;
        l.center_im = &l.center_im << sh;
        l.frac_bits = need;
    }
    let frame = FrameSpec::new(&l, w, h);
    let cancel = AtomicBool::new(false);
    let r = if s.nucleus_from_file {
        let o = OrbitOptions { stop: PeriodStop::Nucleus { period: s.file_period() }, ..OrbitOptions::new(loc.max_iter) };
        fz_core::reference::compute(FormulaId::Mandelbrot, &RefPoint::center_of(&l), &l, &o, &cancel, &no_progress).expect("Referenz")
    } else {
        let opts = AutoOptions { try_nucleus: true, newton_budget_seconds: 1.0, previous: None, critical: None, stream: None };
        fz_core::reference::auto_reference(&frame, &opts, &cancel, &no_progress).expect("Referenz")
    };
    eprintln!(
        "[k5] {}: Referenz {:?}, {} Werte, Periode {:?}, {} Bit, {:.1} s",
        s.key,
        r.kind,
        r.orbit.z.len(),
        r.orbit.period,
        r.point.frac_bits,
        t0.elapsed().as_secs_f64()
    );
    let r = Arc::new(r);
    cache.lock().unwrap().insert(k, r.clone());
    r
}

/// BLA-Tabelle wie in der Engine (`refs::RefEntry::table`): `dc_max_for · 1,25`, Ebene 3.
pub fn table(r: &Reference, loc: &Location, w: u32, h: u32, eps_log2: i32) -> Option<Arc<BlaTable>> {
    let frame = FrameSpec::new(loc, w, h);
    let dc = fz_core::bla::dc_max_for(&frame, r);
    let dc = fz_core::Fexp::new(dc.m * 1.25, dc.e);
    let ml = std::env::var("FZ_K5_MINLVL").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    fz_core::bla::build(&r.orbit, dc, &fz_core::bla::BlaOptions { epsilon_log2: eps_log2, min_level: ml }).map(Arc::new)
}

fn mu(p: &RawPixel) -> Option<f64> {
    (p.flags & flags::ESCAPED != 0).then_some(p.n as f64 + p.frac as f64)
}

/// CPU-Renderer (fz-core, ε = 2^-40) für ein um `(dx, dy)` Pixel (dy nach oben) verschobenes Bild.
pub struct Cpu {
    pub loc: Location,
    pub w: u32,
    pub h: u32,
    pub r: Arc<Reference>,
    pub prepared: Arc<PreparedOrbit>,
    pub table: Option<Arc<BlaTable>>,
}

impl Cpu {
    pub fn new(loc: &Location, w: u32, h: u32, r: Arc<Reference>) -> Cpu {
        let prepared = Arc::new(PreparedOrbit::new(r.orbit.clone()));
        let table = table(&r, loc, w, h, -40);
        Cpu { loc: loc.clone(), w, h, r, prepared, table }
    }

    /// Pixel `pts` im um `(dx, dy)` verschobenen Bild (höchstens 4 Threads).
    pub fn pixels(&self, pts: &[(u32, u32)], dx: f64, dy: f64) -> Vec<RawPixel> {
        let mut l = self.loc.clone();
        if dx != 0.0 || dy != 0.0 {
            l.add_offset(l.delta_offset(dx, dy, self.h));
        }
        let frame = FrameSpec::new(&l, self.w, self.h);
        let ctx = DeepContext::with_prepared(&frame, &self.r, self.prepared.clone(), self.table.as_deref());
        let cancel = AtomicBool::new(false);
        par_map(pts.to_vec(), |(x, y)| ctx.pixel(x, y, &cancel))
    }
}

/// Klasse eines Pixels im Vergleich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Same,
    /// erklärt durch eine Verschiebung um höchstens `SHIFTS[i]`
    Shift(usize),
    Stable,
    StableKind,
}

#[derive(Default, Debug)]
pub struct Cmp {
    pub pixels: usize,
    /// μ-Vergleich: |Δμ| > TOL oder andere Art
    pub differ: usize,
    /// davon erklärt durch eine Verschiebung um höchstens `SHIFTS[k]`
    pub by_shift: [usize; 3],
    /// nicht erklärt (auch nicht durch 1e-2 px)
    pub stable: usize,
    /// Klassifikation wie K5/K2K3 (ganzzahliges n): n oder Art verschieden
    pub differ_n: usize,
    /// davon ändert die CPU ihr n schon bei `SHIFTS[k]` (kleinstes k)
    pub chaotic_n: [usize; 3],
    pub dmu: Vec<f64>,
    pub classes: Vec<Class>,
    pub examples: Vec<String>,
}

impl Cmp {
    pub fn quantile(&self, q: f64) -> f64 {
        if self.dmu.is_empty() {
            return 0.0;
        }
        let mut v = self.dmu.clone();
        v.sort_by(|a, b| a.total_cmp(b));
        v[((v.len() - 1) as f64 * q).round() as usize]
    }
}

/// Erklärt eine Verschiebung um s die Abweichung? `refs`: CPU an den 4 verschobenen Stellen, zuletzt
/// die CPU an der Stelle selbst. Ja, wenn das GPU-μ im Bereich der CPU-Werte liegt oder die CPU
/// selbst innerhalb von s mindestens so stark schwankt wie der Fehler (Chaos wie K5).
fn consistent(g: &RawPixel, refs: &[RawPixel]) -> bool {
    match mu(g) {
        None => refs.iter().any(|p| mu(p).is_none()),
        Some(m) => {
            let v: Vec<f64> = refs.iter().filter_map(mu).collect();
            if v.is_empty() {
                return false;
            }
            let center = refs.last().and_then(mu);
            if center.is_none() || v.len() < refs.len() {
                // Grenze innen/außen innerhalb von s
                return true;
            }
            let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let err = (m - center.unwrap_or(m)).abs();
            (m >= lo - TOL && m <= hi + TOL) || hi - lo >= err - TOL
        }
    }
}

fn kind_n(p: &RawPixel) -> (bool, u32) {
    (p.flags & flags::ESCAPED != 0, if p.flags & flags::ESCAPED != 0 { p.n } else { 0 })
}

/// Vergleicht ein GPU-Bild mit dem CPU-Bild an den Stichproben `pts` (Bildpixel; `cpu_img`
/// enthält die CPU-Werte in derselben Reihenfolge), Chaos-Test für Abweichungen.
///
/// Zwei Lesarten:
/// - **μ** (streng): |Δμ| > [`TOL`] ist eine Abweichung; erklärt bei s, wenn das GPU-μ im Bereich
///   der CPU-Werte an den 4 um s verschobenen Stellen liegt oder diese mindestens so stark schwanken
///   wie der Fehler. „stabil“ = auch bei 1e-2 px nicht erklärt.
/// - **n wie K5/K2K3** (`t_deep`): n oder Art verschieden; chaotisch bei s, wenn die CPU ihr n bei
///   einer Verschiebung um s ändert.
pub fn compare(cpu: &Cpu, pts: &[(u32, u32)], cpu_img: &[RawPixel], gpu_img: &RawImage) -> Cmp {
    let mut c = Cmp { pixels: pts.len(), classes: vec![Class::Same; pts.len()], ..Default::default() };
    // (Index in pts, μ offen, n offen)
    let mut open: Vec<(usize, bool, bool)> = Vec::new();
    for (j, &(x, y)) in pts.iter().enumerate() {
        let (g, p) = (gpu_img.get(x, y), cpu_img[j]);
        let same = match (mu(&g), mu(&p)) {
            (Some(a), Some(b)) => {
                c.dmu.push((a - b).abs());
                (a - b).abs() <= TOL
            }
            (None, None) => true,
            _ => false,
        };
        let same_n = kind_n(&g) == kind_n(&p);
        c.differ += usize::from(!same);
        c.differ_n += usize::from(!same_n);
        if !same || !same_n {
            open.push((j, !same, !same_n));
        }
    }
    for (k, &s) in SHIFTS.iter().enumerate() {
        if open.is_empty() {
            break;
        }
        let at: Vec<(u32, u32)> = open.iter().map(|o| pts[o.0]).collect();
        let shifted: Vec<Vec<RawPixel>> = [(s, 0.0), (-s, 0.0), (0.0, s), (0.0, -s)].iter().map(|&(dx, dy)| cpu.pixels(&at, dx, dy)).collect();
        let mut rest = Vec::new();
        for (q, &(j, mut mu_open, mut n_open)) in open.iter().enumerate() {
            let (x, y) = pts[j];
            let mut refs: Vec<RawPixel> = shifted.iter().map(|v| v[q]).collect();
            refs.push(cpu_img[j]);
            if mu_open && consistent(&gpu_img.get(x, y), &refs) {
                c.classes[j] = Class::Shift(k);
                c.by_shift[k] += 1;
                mu_open = false;
            }
            if n_open && refs.iter().any(|r| kind_n(r) != kind_n(&cpu_img[j])) {
                c.chaotic_n[k] += 1;
                n_open = false;
            }
            if mu_open || n_open {
                rest.push((j, mu_open, n_open));
            }
        }
        open = rest;
    }
    for &(j, mu_open, _) in &open {
        if !mu_open {
            continue;
        }
        let (x, y) = pts[j];
        let (g, p) = (gpu_img.get(x, y), cpu_img[j]);
        c.classes[j] = if mu(&g).is_some() != mu(&p).is_some() { Class::StableKind } else { Class::Stable };
        c.stable += 1;
        if c.examples.len() < 4 {
            c.examples.push(format!("({x},{y}) GPU {:?} CPU {:?}", mu(&g).map(|v| v.round()), mu(&p).map(|v| v.round())));
        }
    }
    c
}

impl Cmp {
    /// K5-Lesart: n verschieden und bei Verschiebung bis `SHIFTS[k]` stabil (k = 0: 1e-8 px).
    pub fn stable_n(&self, k: usize) -> usize {
        self.differ_n - self.chaotic_n[..=k].iter().sum::<usize>()
    }
    pub fn pct(&self, v: usize) -> f64 {
        100.0 * v as f64 / self.pixels.max(1) as f64
    }
    /// Höchster Anteil stabiler Fehler (μ-Lesart) in einem der 16 Ringe gleicher Pixelzahl (nach
    /// CPU-μ geordnet): Ringfehler wie vor der Korrektur ballen sich dort.
    pub fn worst_ring(&self, cpu_img: &[RawPixel]) -> f64 {
        let mut idx: Vec<(f64, usize)> = cpu_img.iter().enumerate().filter_map(|(j, p)| mu(p).map(|m| (m, j))).collect();
        idx.sort_by(|a, b| a.0.total_cmp(&b.0));
        let k = 16;
        let per = (idx.len() / k).max(1);
        idx.chunks(per)
            .filter(|ch| ch.len() * 2 >= per)
            .map(|ch| ch.iter().filter(|(_, j)| matches!(self.classes[*j], Class::Stable | Class::StableKind)).count() as f64 / ch.len() as f64)
            .fold(0.0, f64::max)
    }
}

pub fn out_dir() -> std::path::PathBuf {
    let d = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("k5");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn write_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let f = std::fs::File::create(path).expect("PNG-Datei");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().expect("PNG-Kopf").write_image_data(rgba).expect("PNG-Daten");
}

/// Abweichungskarte der Stichproben (`sw × sh`, Raster): grau = gleich (Helligkeit nach Ring der
/// CPU), gelb/hellorange/braun = durch 1e-8/1e-4/1e-2 px erklärt, rot = stabil, magenta = Art
/// verschieden und stabil.
pub fn heat_map(c: &Cmp, cpu_img: &[RawPixel]) -> Vec<u8> {
    let mut out = Vec::with_capacity(c.classes.len() * 4);
    for (i, cl) in c.classes.iter().enumerate() {
        let rgb = match cl {
            Class::Same => {
                let g = match mu(&cpu_img[i]) {
                    Some(m) => 70 + ((m.ln() * 40.0) as i64).rem_euclid(60) as u8,
                    None => 20,
                };
                [g, g, g]
            }
            Class::Shift(0) => [200, 200, 40],
            Class::Shift(1) => [235, 170, 90],
            Class::Shift(_) => [150, 80, 20],
            Class::Stable => [255, 0, 0],
            Class::StableKind => [255, 0, 255],
        };
        out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    out
}

/// Ergebnis eines Typs an einem Ort.
pub struct TypeResult {
    pub ty: NumType,
    pub cmp: Cmp,
    pub gpu_ms: f64,
    pub submits: u32,
    pub worst_ring: f64,
}

/// Ein Ort (Bild `w × h`, Stichproben jedes `stride`-te Pixel in x und y), mehrere Typen.
pub fn run_scene(s: &K5Scene, w: u32, h: u32, stride: u32, types: &[NumType], write: bool) -> Vec<TypeResult> {
    let loc = s.location();
    let r = reference(s, w, h);
    let t0 = Instant::now();
    let cpu = Cpu::new(&loc, w, h, r.clone());
    let (sw, sh) = (w.div_ceil(stride), h.div_ceil(stride));
    let pts: Vec<(u32, u32)> = (0..sh).flat_map(|j| (0..sw).map(move |i| (i * stride, j * stride))).collect();
    let cpu_img = cpu.pixels(&pts, 0.0, 0.0);
    let t_cpu = t0.elapsed().as_secs_f64();
    let eps_f32 = std::env::var("FZ_K5_EPS_F32").ok().and_then(|v| v.parse().ok()).unwrap_or(-24);
    let t24 = table(&r, &loc, w, h, eps_f32);
    let coloring = fz_color::Coloring::default();
    let tag = format!("{}_{w}x{h}{}", s.key, if stride > 1 { format!("_s{stride}") } else { String::new() });
    if write {
        let img = RawImage { width: sw, height: sh, pixels: cpu_img.clone() };
        write_png(&out_dir().join(format!("{tag}_cpu.png")), sw, sh, &fz_color::colorize(&img, &coloring));
    }
    let mut res = Vec::new();
    for &ty in types {
        let bla = if !ty.has_bla() {
            None
        } else if ty.is_df() {
            match std::env::var("FZ_K5_EPS_DF").ok().and_then(|v| v.parse().ok()) {
                Some(e) => table(&r, &loc, w, h, e),
                None => cpu.table.clone(),
            }
        } else {
            t24.clone()
        };
        let (g, lk) = gpu().unwrap();
        let dref = g.r.upload_reference(r.orbit.clone(), bla).expect("Referenz hochladen");
        let mut d = deep_desc(&loc, w, h, dref, ty);
        d.ref_offset = Some(r.offset_from(&loc));
        d.progressive = false;
        let (raw, prog) = g.render(&d);
        drop(lk);
        let t1 = Instant::now();
        let c = compare(&cpu, &pts, &cpu_img, &raw);
        let worst_ring = c.worst_ring(&cpu_img);
        if write {
            let tk = ty.key().replace('+', "_");
            let img = RawImage { width: sw, height: sh, pixels: pts.iter().map(|&(x, y)| raw.get(x, y)).collect() };
            write_png(&out_dir().join(format!("{tag}_{tk}.png")), sw, sh, &fz_color::colorize(&img, &coloring));
            write_png(&out_dir().join(format!("{tag}_{tk}_diff.png")), sw, sh, &heat_map(&c, &cpu_img));
        }
        eprintln!(
            "[k5] {} {}: μ anders {:.2} %, erklärt 1e-8/1e-4/1e-2 px {}/{}/{}, stabil {} ({:.3} %, schlimmster Ring {:.2} %) | n anders {:.2} %, stabil bei 1e-8/1e-4/1e-2 px {:.3}/{:.3}/{:.3} % | |Δμ| p50 {:.3} p99 {:.1} | GPU {:.0} ms, Chaos-Test {:.1} s {}",
            s.key,
            ty.key(),
            c.pct(c.differ),
            c.by_shift[0],
            c.by_shift[1],
            c.by_shift[2],
            c.stable,
            c.pct(c.stable),
            100.0 * worst_ring,
            c.pct(c.differ_n),
            c.pct(c.stable_n(0)),
            c.pct(c.stable_n(1)),
            c.pct(c.stable_n(2)),
            c.quantile(0.5),
            c.quantile(0.99),
            prog.gpu_ms_total,
            t1.elapsed().as_secs_f64(),
            c.examples.join("; ")
        );
        res.push(TypeResult { ty, cmp: c, gpu_ms: prog.gpu_ms_total, submits: prog.submits, worst_ring });
    }
    eprintln!("[k5] {}: CPU {} Stichproben in {t_cpu:.1} s", s.key, pts.len());
    res
}

/// Diagnose: Typen an einem Ort (`FZ_K5_SCENE=m2e333`, `FZ_K5_SIZE=320x180`, `FZ_K5_STRIDE=1`,
/// `FZ_K5_TYPES=f32r+bla,dfexp+bla`). Bilder nach `target/…/tmp/k5/`.
#[test]
#[ignore]
fn k5_debug_scene() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let key = std::env::var("FZ_K5_SCENE").unwrap_or_else(|_| "m2e333".into());
    let (w, h) = std::env::var("FZ_K5_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((320, 180));
    let stride = std::env::var("FZ_K5_STRIDE").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let s = scene_by_key(&key);
    let types: Vec<NumType> = match std::env::var("FZ_K5_TYPES") {
        Ok(t) => t.split(',').filter_map(|k| NumType::ALL.into_iter().find(|n| n.key() == k)).collect(),
        Err(_) => vec![NumType::F32rBla, NumType::FexpBla, NumType::DfexpBla],
    };
    let mut rep = String::new();
    for t in run_scene(s, w, h, stride, &types, true) {
        let c = &t.cmp;
        let _ = writeln!(
            rep,
            "| {key} | {} | {:.3} % | {:.3} % | {:.3} / {:.3} / {:.3} % | {:.3} | {:.0} ms ({}) |",
            t.ty.key(),
            c.pct(c.stable),
            100.0 * t.worst_ring,
            c.pct(c.stable_n(0)),
            c.pct(c.stable_n(1)),
            c.pct(c.stable_n(2)),
            c.quantile(0.5),
            t.gpu_ms,
            t.submits
        );
    }
    eprintln!("{rep}\nBilder: {}", out_dir().display());
}

/// Diagnose: CPU-μ eines Pixels bei Verschiebungen 1e-7 … 0,3 px (`FZ_K5_SCENE`, `FZ_K5_PX=x,y`).
#[test]
#[ignore]
fn k5_probe_pixel() {
    let key = std::env::var("FZ_K5_SCENE").unwrap_or_else(|_| "m1e30".into());
    let s = scene_by_key(&key);
    let (w, h) = (320u32, 180u32);
    let (px, py): (u32, u32) = std::env::var("FZ_K5_PX").ok().and_then(|v| v.split_once(',').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((115, 0));
    let loc = s.location();
    let r = reference(s, w, h);
    let cpu = Cpu::new(&loc, w, h, r);
    for sh in [0.0, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2, 3e-2, 0.1, 0.3] {
        let v: Vec<String> = [(sh, 0.0), (-sh, 0.0), (0.0, sh), (0.0, -sh)].iter().map(|&(dx, dy)| format!("{:.2}", mu(&cpu.pixels(&[(px, py)], dx, dy)[0]).unwrap_or(-1.0))).collect();
        eprintln!("±{sh:e} px: {}", v.join("  "));
    }
}

/// Messung: GPU-Zeit 1920×1080 (nicht progressiv, warm, Median aus 3, Ziel 33 ms) je Typ und ε an
/// den K5-Orten (`FZ_K5_BENCH=f32r+bla:-24,dfexp+bla:-40,dfexp+bla:-32`).
#[test]
#[ignore]
fn k5_bench() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (1920u32, 1080u32);
    let spec = std::env::var("FZ_K5_BENCH").unwrap_or_else(|_| "f32r+bla:-24,fexp+bla:-24,dfexp+bla:-40,dfexp+bla:-32".into());
    let variants: Vec<(NumType, i32)> = spec
        .split(',')
        .filter_map(|v| {
            let (t, e) = v.split_once(':')?;
            Some((NumType::ALL.into_iter().find(|n| n.key() == t)?, e.parse().ok()?))
        })
        .collect();
    let scenes = std::env::var("FZ_K5_SCENES").unwrap_or_else(|_| "m1e97,m2e333,m1e1135".into());
    let mut md = String::from("| Ort | Typ | ε | GPU-Zeit | Submits | längster |\n|---|---|---:|---:|---:|---:|\n");
    for key in scenes.split(',') {
        let s = scene_by_key(key);
        let loc = s.location();
        let r = reference(s, w, h);
        for &(ty, eps) in &variants {
            let bla = if ty.has_bla() { table(&r, &loc, w, h, eps) } else { None };
            let (g, _lk) = gpu().unwrap();
            let dref = g.r.upload_reference(r.orbit.clone(), bla).unwrap();
            let mut d = deep_desc(&loc, w, h, dref, ty);
            d.ref_offset = Some(r.offset_from(&loc));
            d.progressive = false;
            let mut runs = Vec::new();
            for k in 0..4 {
                let mut job = g.r.create_job(&d, None).unwrap();
                let p = g.r.run_to_end(&mut job, 33.0).unwrap();
                if k > 0 {
                    runs.push((p.gpu_ms_total, p.submits, p.gpu_ms_max));
                }
            }
            runs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (ms, subs, mx) = runs[1];
            let _ = writeln!(md, "| {key} | {} | 2^{eps} | {ms:.0} ms | {subs} | {mx:.1} ms |", ty.key());
        }
    }
    eprintln!("{md}");
}

/// Abnahme (ADR 004): GPU gegen CPU an den K5-Orten 1e97, 2e333, 4e755, 1e1135 (320×180, jedes
/// 2. Pixel in x und y, Chaos-Test wie oben). Abweichungskarten in `target/…/tmp/k5/`.
///
/// - BLA-Stufe der Leiter ([`fz_gpu::BLA_TIER`], `dfexp+bla`): stabile Fehler ≤ 0,05 % in beiden
///   Lesarten (μ bis 1e-2 px; n wie K5 schon bei 1e-8 px), kein Ring mit mehr als 0,5 %.
/// - `f32r+bla` (wählbar): keine Ringfehler mehr (vor der Korrektur 33 % stabile Fehler, ganze
///   Ringe falsch); f32-Rauschen bis 2 %, je Ring höchstens 5 %; wie K5 bei 1e-4 px ≤ 0,05 %.
#[test]
fn k5_gpu_matches_cpu() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let keys = std::env::var("FZ_K5_SCENES").unwrap_or_else(|_| "m1e97,m2e333,m4e755,m1e1135".into());
    let (w, h, stride) = (320, 180, 2);
    let mut rep = String::from(
        "| Ort | Typ | μ: stabil (1e-2 px) | schlimmster Ring | n wie K5: stabil bei 1e-8 / 1e-4 / 1e-2 px | Δμ p50 | GPU |\n|---|---|---:|---:|---:|---:|---:|\n",
    );
    let mut fails = Vec::new();
    for key in keys.split(',') {
        let t0 = Instant::now();
        let s = scene_by_key(key);
        for t in run_scene(s, w, h, stride, &[fz_gpu::BLA_TIER, NumType::F32rBla], true) {
            let c = &t.cmp;
            let line = format!(
                "| {key} | {} | {:.3} % | {:.2} % | {:.3} / {:.3} / {:.3} % | {:.3} | {:.0} ms |",
                t.ty.key(),
                c.pct(c.stable),
                100.0 * t.worst_ring,
                c.pct(c.stable_n(0)),
                c.pct(c.stable_n(1)),
                c.pct(c.stable_n(2)),
                c.quantile(0.5),
                t.gpu_ms
            );
            let _ = writeln!(rep, "{line}");
            let ok = if t.ty == fz_gpu::BLA_TIER {
                c.pct(c.stable) <= 0.05 && c.pct(c.stable_n(0)) <= 0.05 && t.worst_ring <= 0.005
            } else {
                c.pct(c.stable) <= 2.0 && t.worst_ring <= 0.05 && c.pct(c.stable_n(1)) <= 0.05
            };
            if !ok {
                fails.push(format!("{line} {}", c.examples.join("; ")));
            }
        }
        eprintln!("[k5] {key}: {:.1} s", t0.elapsed().as_secs_f64());
    }
    eprintln!("[k5] GPU gegen CPU (fz-core, ε = 2^-40), {w}×{h}, jedes {stride}. Pixel:\n{rep}Karten: {}", out_dir().display());
    assert!(fails.is_empty(), "K5-Abnahme verfehlt:\n{}", fails.join("\n"));
}

/// Regler: Das Startbudget eines Auftrags stammt nur aus Aufträgen mit derselben Referenz. Früher
/// übernahm ein Auftrag bei 1e1135 den Durchsatz desselben Kernels bei 2e333 (dort je Schritt bis
/// 7× billiger): erster Submit 27 ms bei 16 ms Ziel. Jetzt bleibt jeder Submit unter Ziel + 25 %, und
/// ein zweiter Auftrag mit derselben Referenz startet mit dem gemessenen Durchsatz.
#[test]
fn k5_budget_per_reference() {
    let _serial = crate::common::serial();
    let Some((g0, lk)) = gpu() else {
        return;
    };
    let target = g0.target() as f64;
    drop(lk);
    let (w, h) = if g0.small { (320, 180) } else { (1280, 720) };
    let mut rep = String::new();
    let mut fails = Vec::new();
    let scene = |key: &str| {
        let s = scene_by_key(key);
        let loc = s.location();
        let r = reference(s, 320, 180);
        (loc, r)
    };
    let (loc_a, r_a) = scene("m2e333");
    let (loc_b, r_b) = scene("m1e1135");
    for ty in [fz_gpu::BLA_TIER, NumType::F32rBla] {
        let eps = ty.bla_epsilon_log2();
        let (g, _lk) = gpu().unwrap();
        let ref_a = g.r.upload_reference(r_a.orbit.clone(), table(&r_a, &loc_a, w, h, eps)).unwrap();
        let ref_b = g.r.upload_reference(r_b.orbit.clone(), table(&r_b, &loc_b, w, h, eps)).unwrap();
        let desc = |loc: &Location, r: &Arc<Reference>, dref: &Arc<fz_gpu::DeepReference>| {
            let mut d = deep_desc(loc, w, h, dref.clone(), ty);
            d.ref_offset = Some(r.offset_from(loc));
            d
        };
        let run = |d: &fz_gpu::FrameDesc| {
            let mut job = g.r.create_job(d, None).unwrap();
            g.r.run_to_end(&mut job, target as f32).unwrap();
            job.submit_log().to_vec()
        };
        let a = run(&desc(&loc_a, &r_a, &ref_a));
        let b = run(&desc(&loc_b, &r_b, &ref_b));
        let b2 = run(&desc(&loc_b, &r_b, &ref_b));
        let max = |l: &[(u32, u32, f64)]| l.iter().map(|e| e.2).fold(0.0, f64::max);
        let _ = writeln!(
            rep,
            "{}: 2e333 {} Submits (max {:.1} ms) → 1e1135 erster Submit {:.1} ms (Budget {}), max {:.1} ms, {} Submits; nochmal 1e1135: erstes Budget {}, {} Submits, max {:.1} ms",
            ty.key(),
            a.len(),
            max(&a),
            b[0].2,
            b[0].0,
            max(&b),
            b.len(),
            b2[0].0,
            b2.len(),
            max(&b2)
        );
        if max(&b) > 1.25 * target || max(&b2) > 1.25 * target {
            fails.push(format!("{}: Submit über Ziel + 25 %", ty.key()));
        }
        if b[0].0 > 200 {
            fails.push(format!("{}: neue Referenz startet nicht mit der Anlaufregel (Budget {})", ty.key(), b[0].0));
        }
        if b2[0].0 <= b[0].0 {
            fails.push(format!("{}: gleiche Referenz übernimmt den Durchsatz nicht", ty.key()));
        }
    }
    eprintln!("[k5] Regler (Ziel {target} ms, {w}×{h}):\n{rep}");
    assert!(fails.is_empty(), "{fails:?}");
}

/// Diagnose: zwei PNG-Bilder (z. B. Exporte der Anwendung, GPU gegen CPU) vergleichen
/// (`FZ_CMP_A`, `FZ_CMP_B`, Karte nach `FZ_CMP_OUT`): Anteil der Pixel mit größter
/// Kanalabweichung > 8 / > 32 und eine Karte (grau = gleich, gelb ≤ 32, rot > 32).
#[test]
#[ignore]
fn k5_png_diff() {
    let load = |p: &str| {
        let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).expect("PNG")));
        let mut r = d.read_info().expect("PNG-Kopf");
        let mut buf = vec![0; r.output_buffer_size().expect("Größe")];
        let info = r.next_frame(&mut buf).expect("PNG-Daten");
        let ch = info.color_type.samples();
        buf.truncate(info.buffer_size());
        (info.width, info.height, ch, buf)
    };
    let (Ok(a), Ok(b)) = (std::env::var("FZ_CMP_A"), std::env::var("FZ_CMP_B")) else {
        return;
    };
    let (wa, ha, ca, pa) = load(&a);
    let (wb, hb, cb, pb) = load(&b);
    assert_eq!((wa, ha), (wb, hb), "Bildgrößen");
    let n = (wa * ha) as usize;
    let (mut d8, mut d32) = (0usize, 0usize);
    let mut map = Vec::with_capacity(n * 4);
    for i in 0..n {
        let d = (0..3).map(|k| pa[i * ca + k].abs_diff(pb[i * cb + k])).max().unwrap_or(0);
        d8 += usize::from(d > 8);
        d32 += usize::from(d > 32);
        let g = pa[i * ca] / 3 + 40;
        map.extend_from_slice(&match d {
            0..=8 => [g, g, g, 255],
            9..=32 => [230, 200, 40, 255],
            _ => [255, 0, 0, 255],
        });
    }
    eprintln!("[png] {a} gegen {b}: {wa}×{ha}, Kanal > 8: {:.3} %, > 32: {:.3} %", 100.0 * d8 as f64 / n as f64, 100.0 * d32 as f64 / n as f64);
    if let Ok(out) = std::env::var("FZ_CMP_OUT") {
        write_png(std::path::Path::new(&out), wa, ha, &map);
    }
}


/// Diagnose (v1-qa.md 3): Regler-Verlauf einer großen interaktiven Ansicht (progressiv, Ziel 16 ms
/// · 0,9 wie die Engine) bei 1e1135, `FZ_PROFILE_SIZE=3840x2160` (Standard) oder `1920x1080`.
#[test]
#[ignore]
fn k5_submit_profile() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let size = std::env::var("FZ_PROFILE_SIZE").unwrap_or_else(|_| "3840x2160".into());
    let (w, h) = size.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).unwrap_or((3840, 2160));
    let s = scene_by_key("m1e1135");
    let loc = s.location();
    let r = reference(s, w, h);
    let ty = fz_gpu::BLA_TIER;
    let bla = table(&r, &loc, w, h, ty.bla_epsilon_log2());
    let (g, _lk) = gpu().unwrap();
    let dref = g.r.upload_reference(r.orbit.clone(), bla).unwrap();
    let mut d = deep_desc(&loc, w, h, dref, ty);
    d.ref_offset = Some(r.offset_from(&loc));
    for rep in 0..2 {
        let mut job = g.r.create_job(&d, None).unwrap();
        let t0 = Instant::now();
        let p = g.r.run_to_end(&mut job, 16.0 * 0.9).unwrap();
        let log = job.submit_log();
        eprintln!(
            "[profil] {w}x{h} Lauf {rep}: {} Submits, GPU {:.0} ms, Wand {:.0} ms",
            p.submits,
            p.gpu_ms_total,
            t0.elapsed().as_secs_f64() * 1e3
        );
        if rep == 1 {
            let step = (log.len() / 40).max(1);
            for (i, &(b, a, ms)) in log.iter().enumerate() {
                if i % step == 0 || i + 1 == log.len() {
                    eprintln!("  #{i:5}: Budget {b:6}, aktiv {a:8}, {ms:6.2} ms, {:.0} Pixel-Schritte/µs", a as f64 * b as f64 / ms / 1e3);
                }
            }
        }
    }
}
