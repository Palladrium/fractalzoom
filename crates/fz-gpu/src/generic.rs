//! Allgemeiner Deep-Weg auf der GPU (P4 Welle C, C1): Klassen K4 (Newton, Halley) und K5 (Nova,
//! Magnet I/II) mit Referenzsätzen aus `fz_core::hpstep` (Spuren, Hilfswerte, Sonderpunkte).
//!
//! - [`GenericRef`]: Referenzsatz im GPU-Format (Datensätze je Schritt + Tabelle), einmal
//!   hochgeladen; hängt an [`crate::DeepReference`] (`GpuRenderer::upload_generic_set`).
//! - [`generic_source`]: Kernel `wgsl/deep_generic.wgsl` mit den Formelfunktionen in komplexem
//!   double-float mit Exponent (`CD`, `arith.wgsl`): Zahlentyp immer `dfexp` (ADR 004: nur eine
//!   double-float-Mantisse erfüllt die Abnahme in der Tiefe; Herleitung `k4k5-rational.md` §6).
//!
//! Die Formelfunktionen spiegeln `fz_core::render::delta_rational` (gleiche Delta-Formeln, gleiche
//! Ausgänge); der Abgleich GPU = CPU steht in `tests/gpu/t_rational.rs`.

use std::sync::Arc;

use fz_core::hpstep::{GenSet, TrackEnd};
use fz_core::{FormulaId, OrbitZ};
use parking_lot::Mutex;
use wgpu::util::DeviceExt;

use crate::codegen::GpuMap;
use crate::numtype::NumType;
use crate::reference::GpuOrbit;
use crate::{GpuError, GpuRenderer};

/// Quelltext des allgemeinen Kernels.
pub const DEEP_GENERIC: &str = include_str!("wgsl/deep_generic.wgsl");

/// Hat die Formel den allgemeinen Deep-Weg (Kernel und Upload)?
pub fn supported(f: FormulaId) -> bool {
    // K7 (P4-C2): gleicher Referenzsatz und Upload, eigener Kernel (`trans.rs`)
    // P4-C3: K6/K8 ebenso (`two.rs`, Kernel `deep_two.wgsl`)
    fz_core::hpstep::supported(f) || crate::trans::supported(f) || crate::two::supported(f)
}

/// Kann die Formel diese Abbildung? (Newton-Formeln: nur Pixelebene = Julia-Abbildung.)
pub fn supports_map(f: FormulaId, map: GpuMap) -> bool {
    if crate::two::supported(f) {
        return crate::two::supports_map(f, map);
    }
    if crate::trans::supported(f) {
        return crate::trans::supports_map(f, map);
    }
    let info = f.info();
    match map {
        GpuMap::Julia => true,
        GpuMap::Param => !info.pixel_is_z0,
        _ => false,
    }
}

/// Referenzsatz im GPU-Format.
pub struct GenericRef {
    pub set: Arc<GenSet>,
    gpu: Mutex<Option<Arc<GpuOrbit>>>,
}

impl GenericRef {
    pub fn new(set: Arc<GenSet>) -> GenericRef {
        GenericRef { set, gpu: Mutex::new(None) }
    }

    /// Puffer (beim ersten Gebrauch hochgeladen).
    pub(crate) fn gpu(&self, r: &GpuRenderer) -> Result<Arc<GpuOrbit>, GpuError> {
        if let Some(g) = self.gpu.lock().as_ref() {
            return Ok(g.clone());
        }
        let g = Arc::new(self.upload(r)?);
        *self.gpu.lock() = Some(g.clone());
        Ok(g)
    }

    fn upload(&self, r: &GpuRenderer) -> Result<GpuOrbit, GpuError> {
        let dev = &r.ctx.device;
        let (rec, tab) = pack(&self.set);
        let scope = dev.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let orbit_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-generic-orbit"),
            contents: &rec,
            usage: wgpu::BufferUsages::STORAGE,
        });
        let bla_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("fz-generic-tab"),
            contents: bytemuck::cast_slice(&tab),
            usage: wgpu::BufferUsages::STORAGE,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(GpuError::OutOfMemory(format!("Referenzsatz: {e}")));
        }
        Ok(GpuOrbit {
            orbit_buf,
            bla_buf: Some(bla_buf),
            last: 0,
            min_level: 0,
            levels: Vec::new(),
            base1: u32::MAX,
            last1: u32::MAX,
            min_level1: 0,
            levels1: Vec::new(),
            rebase: 0,
            bytes: (rec.len() + tab.len() * 16) as u64,
        })
    }
}

/// Komponente `v·2^e` → (hi, lo, Exponent) mit |hi| in [0.5, 1).
fn comp_df(v: f64, e: i32) -> (f32, f32, i32) {
    if v == 0.0 || !v.is_finite() {
        return (0.0, 0.0, crate::reference::ZE);
    }
    let (m, k) = fz_core::types::frexp(v);
    let h = m as f32;
    let l = (m - h as f64) as f32;
    if h.abs() >= 1.0 { (h * 0.5, l * 0.5, e + k + 1) } else { (h, l, e + k) }
}

fn push_gr(out: &mut Vec<u8>, z: OrbitZ) {
    let (hx, lx, ex) = comp_df(z.re, z.exp_re);
    let (hy, ly, ey) = comp_df(z.im, z.exp_im);
    for v in [hx, lx, hy, ly] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&ex.to_le_bytes());
    out.extend_from_slice(&ey.to_le_bytes());
}

fn push_meta(out: &mut Vec<u8>, index: u32) {
    out.extend_from_slice(&index.to_le_bytes());
    out.extend_from_slice(&[0u8; 20]);
}

fn df(v: f64) -> (f32, f32) {
    let h = v as f32;
    (h, (v - h as f64) as f32)
}

fn f2u(v: f32) -> u32 {
    v.to_bits()
}

/// Datensätze (je Schritt `[Z, aux…, W, Meta]`) und Tabelle (siehe `deep_generic.wgsl`).
pub fn pack(set: &GenSet) -> (Vec<u8>, Vec<[u32; 4]>) {
    let na = set.aux_count;
    let r = na + 3;
    let total: usize = set.tracks.iter().map(|t| t.z.len()).sum();
    let mut rec = Vec::with_capacity(total * r * 24);
    let mut bases = Vec::with_capacity(set.tracks.len());
    let mut g = 0u32;
    for t in &set.tracks {
        bases.push(g);
        for m in 0..t.z.len() {
            push_gr(&mut rec, t.z[m]);
            for i in 0..na {
                push_gr(&mut rec, t.aux[m * na + i]);
            }
            match t.special.get(m) {
                Some(s) => {
                    push_gr(&mut rec, s.w);
                    push_meta(&mut rec, s.index);
                }
                None => {
                    push_gr(&mut rec, OrbitZ::ZERO);
                    push_meta(&mut rec, u32::MAX);
                }
            }
        }
        g += t.z.len() as u32;
    }
    let roots = fz_core::render::pixel_generic::roots_of(set.formula);
    let nt = set.tracks.len() as u32;
    let ns = set.specials.len() as u32;
    let cands: Vec<(u32, u32, OrbitZ)> = set
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.z.is_empty() && !(t.z.len() == 1 && t.end.is_open()))
        .map(|(i, t)| (bases[i], i as u32, t.z[0]))
        .collect();
    let off_t = 5u32;
    let off_s = off_t + nt;
    let off_c = off_s + ns;
    let off_r = off_c + cands.len() as u32;
    let mut tab: Vec<[u32; 4]> = Vec::new();
    tab.push([nt, ns, r as u32, cands.len() as u32]);
    tab.push([off_t, off_s, off_c, off_r]);
    tab.push([roots.len() as u32, 0, 0, 0]);
    let c = set.c.as_ref().map_or((0.0, 0.0), |c| c.to_f64());
    let (crh, crl) = df(c.0);
    let (cih, cil) = df(c.1);
    tab.push([f2u(crh), f2u(crl), f2u(cih), f2u(cil)]);
    // P4-C3: K6/K8 legen hier ihre Formelkonstante ab (Phoenix-P)
    let (r3, i3) = if crate::two::supported(set.formula) { crate::two::table_const(set) } else { (set.params[0] / 3.0, set.params[1] / 3.0) };
    let (rrh, rrl) = df(r3);
    let (rih, ril) = df(i3);
    tab.push([f2u(rrh), f2u(rrl), f2u(rih), f2u(ril)]);
    for (i, t) in set.tracks.iter().enumerate() {
        let (kind, cont) = match t.end {
            TrackEnd::Converged => (0u32, 0u32),
            TrackEnd::Escaped => (1, 0),
            TrackEnd::Length => (2, 0),
            TrackEnd::Continue { track, m } => (3 | (track << 8), bases[track as usize] + m),
            TrackEnd::Wrap => (4, bases[i]),
        };
        tab.push([bases[i], t.z.len() as u32, kind, cont]);
    }
    for s in &set.specials {
        let (x, y) = s.value.to_f64();
        tab.push([bases[s.target.0 as usize] + s.target.1, s.target.0, f2u(x as f32), f2u(y as f32)]);
    }
    for (gb, t, z) in cands {
        let (x, y) = z.to_f64();
        tab.push([gb, t, f2u(x as f32), f2u(y as f32)]);
    }
    for (x, y) in roots {
        tab.push([f2u(x as f32), f2u(y as f32), 0, 0]);
    }
    (rec, tab)
}

/// WGSL-Literal (f32).
fn lit(v: f64) -> String {
    crate::ir::f32_lit(v)
}

/// Reelle double-float-Konstante als WGSL-Ausdruck.
fn dfk(v: f64) -> String {
    let (h, l) = df(v);
    format!("vec2<f32>({}, {})", lit(h as f64), lit(l as f64))
}

/// Ausgänge der konvergenten Formeln (formeln.md §1.3): Schritt < 10⁻⁹ → konvergiert (Wurzelindex
/// aus der Tabelle), Flucht bei |z| > `esc`.
fn exits_convergent(esc: f64, roots: bool) -> String {
    let root = if roots { "nearest_root_tab(zd_f32(z))" } else { "0u" };
    format!(
        r#"
fn g_exit_before(z: ZD, n: u32) -> EX {{
    return EX(0u, 0.0, 0u);
}}

fn g_exit_after(z: ZD, step: f32, n: u32) -> EX {{
    if (step < 1e-9) {{
        return EX(3u, conv_frac_g(step, {ln_eps}), {root});
    }}
    let zf = zd_f32(z);
    if (!is_finite(zf.x) || !is_finite(zf.y) || dot(zf, zf) > {esc2}) {{
        return EX(1u, 0.0, 0u);
    }}
    return EX(0u, 0.0, 0u);
}}
"#,
        ln_eps = lit(1e-9f64.ln()),
        esc2 = lit(esc * esc),
    )
}

const EXITS_MAGNET: &str = r#"
fn g_exit_before(z: ZD, n: u32) -> EX {
    let zf = zd_f32(z);
    let q = dot(zf, zf);
    if (!(q <= 1e4)) {
        return EX(1u, smooth_frac(log(q)), 0u);
    }
    // |z − 1|² in double-float (Konvergenz bei 10⁻⁸ braucht mehr als f32)
    let ux = df_sub(z.x, vec2<f32>(1.0, 0.0));
    let d1 = ux.x * ux.x + z.y.x * z.y.x;
    if (d1 < 1e-8) {
        return EX(3u, conv_frac_g(sqrt(d1), -9.2103404), 0u);
    }
    return EX(0u, 0.0, 0u);
}

fn g_exit_after(z: ZD, step: f32, n: u32) -> EX {
    return EX(0u, 0.0, 0u);
}
"#;

/// Formelfunktionen (`g_delta`, Ausgänge) in CD-Arithmetik, gleiche Formeln wie
/// `fz_core::render::delta_rational`.
fn formula_wgsl(f: FormulaId) -> Option<String> {
    use FormulaId as F;
    let s = match f {
        F::Newton3 | F::Newton4 | F::Newton5 => {
            let d = match f {
                F::Newton3 => 3.0,
                F::Newton4 => 4.0,
                _ => 5.0,
            };
            let parts = match f {
                F::Newton3 => "let s = cd_add(zz, Z);\n    let zp = cd_mul(Z, Z);\n    let wp = cd_mul(zz, zz);",
                F::Newton4 => {
                    "let z2 = cd_mul(Z, Z);\n    let w2 = cd_mul(zz, zz);\n    let s = cd_add(cd_add(w2, cd_mul(zz, Z)), z2);\n    let zp = cd_mul(z2, Z);\n    let wp = cd_mul(w2, zz);"
                }
                _ => {
                    "let z2 = cd_mul(Z, Z);\n    let w2 = cd_mul(zz, zz);\n    let s = cd_mul(cd_add(zz, Z), cd_add(w2, z2));\n    let zp = cd_mul(z2, z2);\n    let wp = cd_mul(w2, w2);"
                }
            };
            format!(
                r#"
// Newton z^{d} − 1: Δ = ((d−1)/d)δ − (1/d)·δ·S/(Z^(d−1)·z^(d−1))
fn g_delta(Z: CD, d: CD, dc: CD, g: u32) -> CD {{
    let zz = cd_add(Z, d);
    {parts}
    let q = cd_div(cd_mul(d, s), cd_mul(zp, wp));
    return gd_sub(gd_mulr(d, {ka}), gd_mulr(q, {kb}));
}}
{exits}"#,
                d = d as u32,
                ka = dfk((d - 1.0) / d),
                kb = dfk(1.0 / d),
                exits = exits_convergent(1e10, true)
            )
        }
        F::NewtonCycle => format!(
            r#"
// Newton z³ − 2z + 2: Δ = (2/3)δ + δ·[6(z+Z) − 4Zz − 8/3]/[(3z²−2)·Q], Q = 3Z² − 2 (Hilfswert)
fn g_delta(Z: CD, d: CD, dc: CD, g: u32) -> CD {{
    let zz = cd_add(Z, d);
    let q = aux(g, 0u);
    let qz = cd_add(q, gd_mulk(cd_mul(cd_add(gd_mulk(Z, 2.0), d), d), 3.0));
    let num = gd_sub(gd_sub(gd_mulk(cd_add(zz, Z), 6.0), gd_mulk(cd_mul(Z, zz), 4.0)), gd_k({a}, {b}, 0.0, 0.0));
    return cd_add(gd_mulr(d, {k23}), cd_div(cd_mul(d, num), cd_mul(qz, q)));
}}
{exits}"#,
            a = lit(df(8.0 / 3.0).0 as f64),
            b = lit(df(8.0 / 3.0).1 as f64),
            k23 = dfk(2.0 / 3.0),
            exits = exits_convergent(1e10, true)
        ),
        F::Newton8 => format!(
            r#"
// Newton z⁸ + 15z⁴ − 16: Δ = δ − (Δp·P' − P·Δp')/(P'·p'), P, P' Hilfswerte
fn g_delta(Z: CD, d: CD, dc: CD, g: u32) -> CD {{
    let zz = cd_add(Z, d);
    let p = aux(g, 0u);
    let dp = aux(g, 1u);
    let z2 = cd_mul(Z, Z);
    let w2 = cd_mul(zz, zz);
    let z4 = cd_mul(z2, z2);
    let w4 = cd_mul(w2, w2);
    let delta_p = cd_mul(cd_mul(cd_mul(d, cd_add(zz, Z)), cd_add(w2, z2)), cd_add(cd_add(w4, z4), gd_k(15.0, 0.0, 0.0, 0.0)));
    // Σ zⁱZ^(6−i) nach Horner in z: S_k = Z^k + z·S_(k−1), S_0 = 1
    let z3 = cd_mul(z2, Z);
    var s6 = gd_k(1.0, 0.0, 0.0, 0.0);
    s6 = cd_add(Z, cd_mul(zz, s6));
    s6 = cd_add(z2, cd_mul(zz, s6));
    s6 = cd_add(z3, cd_mul(zz, s6));
    s6 = cd_add(z4, cd_mul(zz, s6));
    s6 = cd_add(cd_mul(z4, Z), cd_mul(zz, s6));
    s6 = cd_add(cd_mul(z4, z2), cd_mul(zz, s6));
    let delta_dp = cd_mul(d, cd_add(gd_mulk(s6, 8.0), gd_mulk(cd_add(cd_add(w2, cd_mul(zz, Z)), z2), 60.0)));
    let dpz = cd_add(dp, delta_dp);
    return gd_sub(d, cd_div(gd_sub(cd_mul(delta_p, dp), cd_mul(p, delta_dp)), cd_mul(dp, dpz)));
}}
{exits}"#,
            exits = exits_convergent(1e10, true)
        ),
        F::Halley3 => format!(
            r#"
// Halley z³ − 1: Δ = δ/2 + (3/2)·δ[1 − 2zZ(z+Z)]/(D·D_r), D_r = 2Z³ + 1 (Hilfswert)
fn g_delta(Z: CD, d: CD, dc: CD, g: u32) -> CD {{
    let zz = cd_add(Z, d);
    let dr = aux(g, 0u);
    let dz = cd_add(dr, cd_mul(gd_mulk(d, 2.0), cd_add(cd_add(cd_mul(zz, zz), cd_mul(zz, Z)), cd_mul(Z, Z))));
    let num = gd_sub(gd_k(1.0, 0.0, 0.0, 0.0), cd_mul(gd_mulk(cd_mul(zz, Z), 2.0), cd_add(zz, Z)));
    return cd_add(gd_mulk(d, 0.5), gd_mulk(cd_div(cd_mul(d, num), cd_mul(dz, dr)), 1.5));
}}
{exits}"#,
            exits = exits_convergent(1e10, true)
        ),
        F::Nova => format!(
            r#"
// Nova: Δ = g'(Z)δ + (R/3)δ²(3Z + 2δ)/(Z³z²) + δc, g'(Z) Hilfswert (Taylor-Rest-Form)
fn g_delta(Z: CD, d: CD, dc: CD, g: u32) -> CD {{
    let zz = cd_add(Z, d);
    let r3 = const_r3();
    let rest = cd_div(cd_mul(cd_mul(r3, cd_mul(d, d)), cd_add(gd_mulk(Z, 3.0), gd_mulk(d, 2.0))), cd_mul(cd_mul(cd_mul(Z, Z), Z), cd_mul(zz, zz)));
    return cd_add(cd_add(cd_mul(aux(g, 0u), d), rest), dc);
}}
{exits}"#,
            exits = exits_convergent(1e6, false)
        ),
        F::Magnet1 => format!(
            r#"
// Magnet I: Δg·D·D_r = δW + δ²D_r − δc(Z−1)², Δf = Δg(2G + Δg); Hilfswerte G, W, D_r, Z − 1
fn g_delta(Z: CD, d: CD, dc: CD, g: u32) -> CD {{
    let gg = aux(g, 0u);
    let w = aux(g, 1u);
    let dr = aux(g, 2u);
    let zm1 = aux(g, 3u);
    let num = gd_sub(cd_add(cd_mul(d, w), cd_mul(cd_mul(d, d), dr)), cd_mul(dc, cd_mul(zm1, zm1)));
    let dz = cd_add(cd_add(dr, gd_mulk(d, 2.0)), dc);
    let dg = cd_div(num, cd_mul(dz, dr));
    return cd_mul(dg, cd_add(gd_mulk(gg, 2.0), dg));
}}
{EXITS_MAGNET}"#
        ),
        F::Magnet2 => format!(
            r#"
// Magnet II: Δg·D·D_r = δW + 3δ²D_r(Z − G) + δ³D_r − δc·E·(Z−1)³, E = 3z + c + C − 3,
// D = D_r + δ(6Z + 3(C − 2)) + 3δ² + δc·E; Hilfswerte G, W, D_r, Z − 1, Z − G
fn g_delta(Z: CD, d: CD, dc: CD, g: u32) -> CD {{
    let gg = aux(g, 0u);
    let w = aux(g, 1u);
    let dr = aux(g, 2u);
    let zm1 = aux(g, 3u);
    let zg = aux(g, 4u);
    let c = const_c();
    let zz = cd_add(Z, d);
    let e = gd_sub(cd_add(cd_add(gd_mulk(zz, 3.0), gd_mulk(c, 2.0)), dc), gd_k(3.0, 0.0, 0.0, 0.0));
    let d2 = cd_mul(d, d);
    var num = cd_add(cd_mul(d, w), cd_mul(cd_mul(d2, dr), gd_mulk(zg, 3.0)));
    num = cd_add(num, cd_mul(cd_mul(d2, d), dr));
    num = gd_sub(num, cd_mul(cd_mul(dc, e), cd_mul(cd_mul(zm1, zm1), zm1)));
    let lin = cd_add(gd_mulk(Z, 6.0), gd_mulk(gd_sub(c, gd_k(2.0, 0.0, 0.0, 0.0)), 3.0));
    let dz = cd_add(cd_add(cd_add(dr, cd_mul(d, lin)), gd_mulk(d2, 3.0)), cd_mul(dc, e));
    let dg = cd_div(num, cd_mul(dz, dr));
    return cd_mul(dg, cd_add(gd_mulk(gg, 2.0), dg));
}}
{EXITS_MAGNET}"#
        ),
        _ => return None,
    };
    Some(s)
}

/// Kernel-Quelltext des allgemeinen Deep-Wegs (nur `dfexp`, ohne Distanzschätzung).
pub fn generic_source(f: FormulaId, ty: NumType, de: bool, map: GpuMap, use_fma: bool) -> Option<String> {
    if crate::two::supported(f) {
        return crate::two::two_source(f, ty, de, map, use_fma);
    }
    if crate::trans::supported(f) {
        return crate::trans::trans_source(f, ty, de, map, use_fma);
    }
    if !supported(f) || ty != NumType::Dfexp || de || !supports_map(f, map) {
        return None;
    }
    let body = formula_wgsl(f)?;
    let mut s = String::with_capacity(48 * 1024);
    s.push_str(crate::codegen::COMMON);
    s.push_str(&crate::codegen::ARITH.replace("USE_FMA_VALUE", if use_fma { "true" } else { "false" }));
    s.push_str(&format!("const JULIA: bool = {};\nconst NA: u32 = {}u;\n", map.is_julia(), fz_core::hpstep::aux_count(f)));
    s.push_str(&DEEP_GENERIC.replace("//@FORMULA", &body));
    Some(s)
}

/// Alle Kernel-Schlüssel des allgemeinen Wegs (Tests, Vorübersetzen).
pub fn keys() -> Vec<crate::KernelKey> {
    let mut v = Vec::new();
    for f in FormulaId::all().filter(|f| supported(*f)) {
        for map in [GpuMap::Param, GpuMap::Julia] {
            if supports_map(f, map) && (map == GpuMap::Param || f.info().julia_capable || f.info().pixel_is_z0) {
                v.push(crate::KernelKey::Deep { formula: f, ty: NumType::Dfexp, de: false, map });
            }
        }
    }
    v
}
