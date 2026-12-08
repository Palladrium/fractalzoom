//! GPU-Mathebibliothek (P4-C2, `wgsl/trans.wgsl`): Quelltext und Prüfkernel.
//!
//! Die Funktionen stehen allen Kernels zur Verfügung (nach `common.wgsl` und `arith.wgsl`
//! einbinden). [`run_probe`] wertet eine Funktion für viele Argumente auf dem Gerät aus (Tests
//! der Genauigkeit gegen die CPU, `tests/gpu/t_trans.rs`; Herleitung
//! `docs/herleitung/gpu-mathebibliothek.md`).

use wgpu::util::DeviceExt;

use crate::{GpuError, GpuRenderer};

/// Quelltext der Bibliothek.
pub const TRANS: &str = include_str!("wgsl/trans.wgsl");

/// Kennungen der Prüffunktionen für [`run_probe`]. Eingabe je Element `v = (a, b, c, d)` und ein
/// Exponent `e`:
/// - f32 (`TF_*`): `x = a` (zweites Argument `y = c`), Ergebnis in `out[0]`;
/// - double-float (`TD_*`): `x = (a, b)`, `y = (c, d)`, Ergebnis `(out[0], out[1])`;
/// - komplex (`TC_*`): `z = (a, b) + i·(c, d)`, Ergebnis `re = (out[0], out[1])`, `im = (out[2], out[3])`;
/// - mit Exponent (`TCD_*`): `d = ((a, b) + i·(c, d))·2^e`, Ergebnis wie komplex.
pub mod fid {
    pub const TF_SIN: u32 = 0;
    pub const TF_COS: u32 = 1;
    pub const TF_EXP: u32 = 2;
    pub const TF_EXPM1: u32 = 3;
    pub const TF_LOG: u32 = 4;
    pub const TF_LOG1P: u32 = 5;
    /// `atan2(y = c, x = a)`
    pub const TF_ATAN2: u32 = 6;
    pub const TF_SINH: u32 = 7;
    pub const TF_COSH: u32 = 8;
    pub const TF_SINC: u32 = 9;
    pub const TF_EXPM1C: u32 = 10;
    pub const TF_COSM1: u32 = 11;
    pub const TF_LOG1PC: u32 = 12;
    pub const TD_SIN: u32 = 20;
    pub const TD_COS: u32 = 21;
    pub const TD_EXP: u32 = 22;
    pub const TD_EXPM1: u32 = 23;
    pub const TD_LOG: u32 = 24;
    pub const TD_LOG1P: u32 = 25;
    /// `atan2(y = (c, d), x = (a, b))`
    pub const TD_ATAN2: u32 = 26;
    pub const TD_SINH: u32 = 27;
    pub const TD_COSH: u32 = 28;
    pub const TD_SINC: u32 = 29;
    pub const TD_EXPM1C: u32 = 30;
    pub const TD_COSM1: u32 = 31;
    pub const TD_LOG1PC: u32 = 32;
    pub const TC_SIN: u32 = 40;
    pub const TC_COS: u32 = 41;
    pub const TC_EXP: u32 = 42;
    pub const TC_EXPM1: u32 = 43;
    pub const TC_LOG: u32 = 44;
    pub const TC_LOG1P: u32 = 45;
    pub const TC_SINH: u32 = 46;
    pub const TC_COSH: u32 = 47;
    pub const TC_SINC: u32 = 48;
    pub const TC_EXPM1C: u32 = 49;
    pub const TC_LOG1PC: u32 = 50;
    pub const TC_COSM1C: u32 = 51;
    pub const TC_SHC: u32 = 52;
    pub const TCD_SINC: u32 = 60;
    pub const TCD_EXPM1C: u32 = 61;
    pub const TCD_LOG1PC: u32 = 62;
    pub const TCD_COSM1C: u32 = 63;
    pub const TCD_SHC: u32 = 64;
    pub const TCD_COSHM1C: u32 = 65;
}

/// Rahmen für Kernel ohne `common.wgsl` (öffentlich für eigene Prüfkernel, `run_kernel`) (Prüfkernel): `ONE` und die Zweierpotenzen.
pub const PRELUDE: &str = r#"
var<private> ONE: f32;
fn p2(k: i32) -> f32 { return bitcast<f32>(u32(k + 127) << 23u); }
fn p2n(k: i32) -> f32 { return bitcast<f32>(u32(127 - k) << 23u); }
fn p2c(k: i32) -> f32 {
    if (k < -126) { return 0.0; }
    return p2(min(k, 127));
}
fn exp_of(x: f32) -> i32 { return i32((bitcast<u32>(x) >> 23u) & 0xffu) - 126; }
"#;

const PROBE_MAIN: &str = r#"
struct TP { one: f32, fid: u32, n: u32, pad: u32 }
@group(0) @binding(0) var<uniform> tp: TP;
@group(0) @binding(1) var<storage, read> tin: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> tex: array<i32>;
@group(0) @binding(3) var<storage, read_write> tout: array<vec4<f32>>;

fn pc(a: TC2) -> vec4<f32> { return vec4<f32>(a.re, a.im); }

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= tp.n) { return; }
    ONE = tp.one;
    let v = tin[i];
    let x = v.xy;
    let y = v.zw;
    let z = TC2(v.xy, v.zw);
    let d = CD(v.xy, v.zw, tex[i]);
    var o = vec4<f32>(0.0);
    switch tp.fid {
        case 0u: { o.x = tf_sin(v.x); }
        case 1u: { o.x = tf_cos(v.x); }
        case 2u: { o.x = tf_exp(v.x); }
        case 3u: { o.x = tf_expm1(v.x); }
        case 4u: { o.x = tf_log(v.x); }
        case 5u: { o.x = tf_log1p(v.x); }
        case 6u: { o.x = tf_atan2(v.z, v.x); }
        case 7u: { o.x = tf_sinh(v.x); }
        case 8u: { o.x = tf_cosh(v.x); }
        case 9u: { o.x = tf_sinc(v.x); }
        case 10u: { o.x = tf_expm1c(v.x); }
        case 11u: { o.x = tf_cosm1(v.x); }
        case 12u: { o.x = tf_log1pc(v.x); }
        case 20u: { o = vec4<f32>(td_sin(x), 0.0, 0.0); }
        case 21u: { o = vec4<f32>(td_cos(x), 0.0, 0.0); }
        case 22u: { o = vec4<f32>(td_exp(x), 0.0, 0.0); }
        case 23u: { o = vec4<f32>(td_expm1(x), 0.0, 0.0); }
        case 24u: { o = vec4<f32>(td_log(x), 0.0, 0.0); }
        case 25u: { o = vec4<f32>(td_log1p(x), 0.0, 0.0); }
        case 26u: { o = vec4<f32>(td_atan2(y, x), 0.0, 0.0); }
        case 27u: { o = vec4<f32>(td_sinh(x), 0.0, 0.0); }
        case 28u: { o = vec4<f32>(td_cosh(x), 0.0, 0.0); }
        case 29u: { o = vec4<f32>(td_sinc(x), 0.0, 0.0); }
        case 30u: { o = vec4<f32>(td_expm1c(x), 0.0, 0.0); }
        case 31u: { o = vec4<f32>(td_cosm1(x), 0.0, 0.0); }
        case 32u: { o = vec4<f32>(td_log1pc(x), 0.0, 0.0); }
        case 40u: { o = pc(tc_sin(z)); }
        case 41u: { o = pc(tc_cos(z)); }
        case 42u: { o = pc(tc_exp(z)); }
        case 43u: { o = pc(tc_expm1(z)); }
        case 44u: { o = pc(tc_log(z)); }
        case 45u: { o = pc(tc_log1p(z)); }
        case 46u: { o = pc(tc_sinh(z)); }
        case 47u: { o = pc(tc_cosh(z)); }
        case 48u: { o = pc(tc_sinc(z)); }
        case 49u: { o = pc(tc_expm1c(z)); }
        case 50u: { o = pc(tc_log1pc(z)); }
        case 51u: { o = pc(tc_cosm1c(z)); }
        case 52u: { o = pc(tc_shc(z)); }
        case 60u: { o = pc(tcd_sinc(d)); }
        case 61u: { o = pc(tcd_expm1c(d)); }
        case 62u: { o = pc(tcd_log1pc(d)); }
        case 63u: { o = pc(tcd_cosm1c(d)); }
        case 64u: { o = pc(tcd_shc(d)); }
        case 65u: { o = pc(tcd_coshm1c(d)); }
        default: {}
    }
    tout[i] = o;
}
"#;

/// Quelltext des Prüfkernels.
pub fn probe_source(use_fma: bool) -> String {
    let mut s = String::with_capacity(64 * 1024);
    s.push_str(PRELUDE);
    s.push_str(&crate::codegen::ARITH.replace("USE_FMA_VALUE", if use_fma { "true" } else { "false" }));
    s.push_str(TRANS);
    s.push_str(PROBE_MAIN);
    s
}

/// Wertet die Funktion `fid` (siehe [`fid`]) für alle Eingaben auf dem Gerät aus (ein Submit,
/// höchstens 2^20 Elemente). `exps` gilt nur für die `TCD_*`-Funktionen (sonst leer oder 0).
pub fn run_probe(r: &GpuRenderer, fid: u32, vals: &[[f32; 4]], exps: &[i32]) -> Result<Vec<[f32; 4]>, GpuError> {
    run_kernel(r, &probe_source(r.selftest().use_fma), fid, vals, exps)
}

/// Wie [`run_probe`] mit eigenem Quelltext (Bindungen wie der Prüfkernel: `tp` Uniform
/// `(one, fid, n, 0)`, `tin`, `tex`, `tout`; Einstieg `main`).
pub fn run_kernel(r: &GpuRenderer, src: &str, fid: u32, vals: &[[f32; 4]], exps: &[i32]) -> Result<Vec<[f32; 4]>, GpuError> {
    let n = vals.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    if n > 1 << 20 {
        return Err(GpuError::Invalid("höchstens 2^20 Prüfwerte".into()));
    }
    let ctx = r.context();
    let dev = &ctx.device;
    let scope_i = dev.push_error_scope(wgpu::ErrorFilter::Internal);
    let scope = dev.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("fz-trans-probe"),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("fz-trans-probe"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let err = pollster::block_on(scope.pop()).or(pollster::block_on(scope_i.pop()));
    if let Some(e) = err {
        return Err(GpuError::Compile(format!("trans.wgsl: {e}")));
    }
    let mut ex: Vec<i32> = exps.to_vec();
    ex.resize(n, 0);
    let ub = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("fz-trans-probe-p"),
        contents: bytemuck::cast_slice(&[1.0f32.to_bits(), fid, n as u32, 0u32]),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let ib = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("fz-trans-probe-in"),
        contents: bytemuck::cast_slice(vals),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let eb = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("fz-trans-probe-ex"),
        contents: bytemuck::cast_slice(&ex),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let size = (n * 16) as u64;
    let ob = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("fz-trans-probe-out"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("fz-trans-probe"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: ib.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: eb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: ob.as_entire_binding() },
        ],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut p = enc.begin_compute_pass(&Default::default());
        p.set_pipeline(&pipe);
        p.set_bind_group(0, &bg, &[]);
        p.dispatch_workgroups(n.div_ceil(64) as u32, 1, 1);
    }
    ctx.queue.submit([enc.finish()]);
    let bytes = r.read_buffer(&ob, 0, size)?;
    let f: &[[f32; 4]] = bytemuck::cast_slice(&bytes);
    Ok(f.to_vec())
}

// ---- K7-Kernel (deep_trans.wgsl) --------------------------------------------------------------

/// Quelltext des K7-Kernels.
pub const DEEP_TRANS: &str = include_str!("wgsl/deep_trans.wgsl");

/// Hat die Formel den K7-Kernel?
pub fn supported(f: fz_core::FormulaId) -> bool {
    fz_core::hp_trans::supported(f)
}

const EXIT_NONE: &str = "    return EX(0u, 0.0, 0u);\n";

/// Formelfunktionen des K7-Kernels (gleiche Formeln wie `fz_core::render::delta_trans`).
fn formula_wgsl(f: fz_core::FormulaId) -> Option<String> {
    use fz_core::FormulaId as F;
    let fold_dummy = "fn k_fold(g: u32, d: CD) -> FD {\n    return FD(d, CRIT0);\n}\n";
    Some(match f {
        F::Sine => format!(
            r#"
// Sinus z' = c·sin z: Δs = cos Z·sin δ + sin Z·(cos δ − 1), δ' = C·Δs + δc·(sin Z + Δs)
fn k_delta(g: u32, Z: CD, d: CD, dc: CD, cf: CD, zn: CD) -> CD {{
    let s = auxv(g, 0u);
    let co = auxv(g, 1u);
    let ds = cd_add(cd_mul(co, k_sin(d)), cd_mul(s, k_cosm1(d)));
    return cd_add(cd_mul(k_c(), ds), cd_mul(dc, cd_add(s, ds)));
}}
// makroskopisches δ: C = Z_{{m+1}}/sin Z (Rundung je Schritt), sin z direkt
fn k_macro(g: u32, Z: CD, d: CD, dc: CD, zn: CD) -> CD {{
    let s = auxv(g, 0u);
    let sz = cd_of_tc2(tc_sin(tc2_of_cd(cd_add(Z, d))));
    var cm = k_c();
    if (k_l2n(s) > -40.0) {{
        cm = cd_div(zn, s);
    }}
    return cd_add(cd_mul(cm, k_sub(sz, s)), cd_mul(dc, sz));
}}
fn k_direct(z: TC2, c: TC2) -> TC2 {{
    return tc2_mul(c, tc_sin(z));
}}
fn k_exit(z: TC2, n: u32, step: f32, cf: CD) -> EX {{
    if (!(abs(z.im.x) <= 50.0)) {{
        return EX(1u, 0.0, 0u);
    }}
{EXIT_NONE}}}
// Faltung auf den Orbit von π/2: w = W + δ modulo π
fn k_fold(g: u32, d: CD) -> FD {{
    let w0 = cd_add(auxv(g, 2u), d);
    let j = round(k_re_f32(w0) * TR_INV_PI);
    var w = w0;
    if (j != 0.0) {{
        w = k_sub(w0, cd_norm(df_mulk(k_pi(), j), vec2<f32>(0.0), 0));
    }}
    return FD(w, CRIT0);
}}
"#
        ),
        F::Cosh => format!(
            r#"
// cosh z' = cosh z + c: δ' = sinh Z·sinh δ + cosh Z·(cosh δ − 1) + δc
fn k_delta(g: u32, Z: CD, d: CD, dc: CD, cf: CD, zn: CD) -> CD {{
    return cd_add(cd_add(cd_mul(auxv(g, 0u), k_sinh(d)), cd_mul(auxv(g, 1u), k_coshm1(d))), dc);
}}
fn k_macro(g: u32, Z: CD, d: CD, dc: CD, zn: CD) -> CD {{
    return cd_add(k_sub(cd_of_tc2(tc_cosh(tc2_of_cd(cd_add(Z, d)))), auxv(g, 1u)), dc);
}}
fn k_direct(z: TC2, c: TC2) -> TC2 {{
    return tc2_add(tc_cosh(z), c);
}}
fn k_exit(z: TC2, n: u32, step: f32, cf: CD) -> EX {{
    if (!(abs(z.re.x) <= 50.0) || !is_finite(z.im.x)) {{
        return EX(1u, 0.0, 0u);
    }}
{EXIT_NONE}}}
// Faltung: w = W + δ modulo iπ; gerades k → Orbit von 0, ungerades → Orbit von iπ
fn k_fold(g: u32, d: CD) -> FD {{
    let w0 = cd_add(auxv(g, 2u), d);
    let j = round(k_im_f32(w0) * TR_INV_PI);
    var w = w0;
    if (j != 0.0) {{
        w = k_sub(w0, cd_norm(vec2<f32>(0.0), df_mulk(k_pi(), j), 0));
    }}
    let kk = i32(round(k_re_f32(auxv(g, 3u)) + j));
    return FD(w, select(CRIT0, CRIT1, (kk & 1) != 0));
}}
"#
        ),
        F::Exp | F::Tetration => {
            let exit = if f == F::Exp {
                format!(
                    "fn k_exit(z: TC2, n: u32, step: f32, cf: CD) -> EX {{\n    if (!(z.re.x <= 50.0) || !is_finite(z.im.x)) {{\n        return EX(1u, 0.0, 0u);\n    }}\n{EXIT_NONE}}}\n"
                )
            } else {
                // Potenzturm: Exponential-Index n, Potenzturm-Schritt n − 1 (root = 1 kennzeichnet n − 1)
                format!(
                    r#"fn k_exit(z: TC2, n: u32, step: f32, cf: CD) -> EX {{
    if (n == 0u) {{
        return EX(0u, 0.0, 0u);
    }}
    let lr = k_re_f32(cf);
    let li = k_im_f32(cf);
    let q = z.re.x * z.re.x + z.im.x * z.im.x;
    if (!(q <= 1e20 * (lr * lr + li * li))) {{
        return EX(1u, 0.0, 1u);
    }}
    if (n > P.maxiter) {{
        return EX(2u, 0.0, 0u);
    }}
    if (!(z.re.x <= 50.0)) {{
        return EX(1u, 0.0, 0u);
    }}
{EXIT_NONE}}}
"#
                )
            };
            format!(
                r#"
// Exponential z' = c·e^z: δ' = e^Z·(c·expm1 δ + δc), c = C + δc (Potenzturm im λ-Raum)
fn k_delta(g: u32, Z: CD, d: CD, dc: CD, cf: CD, zn: CD) -> CD {{
    // c·e^Z = Z_{{m+1}} aus dem Bignum: δ' = Z_{{m+1}}·expm1 δ + δc·e^Z·e^δ
    let em = k_expm1(d);
    return cd_add(cd_mul(zn, em), cd_mul(cd_mul(dc, auxv(g, 0u)), cd_add(k_const(1.0, 0.0, 0.0, 0.0), em)));
}}
fn k_macro(g: u32, Z: CD, d: CD, dc: CD, zn: CD) -> CD {{
    return k_delta(g, Z, d, dc, k_zero(), zn);
}}
fn k_direct(z: TC2, c: TC2) -> TC2 {{
    return tc2_mul(c, tc_exp(z));
}}
{exit}{fold_dummy}"#
            )
        }
        F::Glynn => format!(
            r#"
// Glynn z' = z^e + c: Δ = Z^e·expm1(e·(log1p(δ/Z) + 2πik)); bei Z = 0: δ^e
fn k_delta(g: u32, Z: CD, d: CD, dc: CD, cf: CD, zn: CD) -> CD {{
    let ex = k_ex();
    if (Z.x.x == 0.0 && Z.y.x == 0.0) {{
        if (d.x.x == 0.0 && d.y.x == 0.0) {{
            return d;
        }}
        let l = tcd_log(d);
        return tcd_exp(TC2(df_mul(l.re, ex), df_mul(l.im, ex)));
    }}
    var l = k_log1p(cd_div(d, Z));
    let fz = cd_add(Z, d);
    let af = tf_atan2(fz.y.x, fz.x.x);
    let az = tf_atan2(Z.y.x, Z.x.x);
    let kk = round((af - az - k_im_f32(l)) / 6.2831855);
    if (kk != 0.0) {{
        l = cd_add(l, cd_norm(vec2<f32>(0.0), df_mulk(k_pi(), 2.0 * kk), 0));
    }}
    return cd_mul(auxv(g, 0u), k_expm1(k_mulr(l, ex)));
}}
fn k_macro(g: u32, Z: CD, d: CD, dc: CD, zn: CD) -> CD {{
    let zf = cd_add(Z, d);
    if (zf.x.x == 0.0 && zf.y.x == 0.0) {{
        return cd_neg(auxv(g, 0u));
    }}
    let l = tc_log(tc2_of_cd(zf));
    let ex = k_ex();
    return k_sub(cd_of_tc2(tc_exp(TC2(df_mul(l.re, ex), df_mul(l.im, ex)))), auxv(g, 0u));
}}
fn k_direct(z: TC2, c: TC2) -> TC2 {{
    if (z.re.x == 0.0 && z.im.x == 0.0) {{
        return c;
    }}
    let l = tc_log(z);
    let ex = k_ex();
    return tc2_add(tc_exp(TC2(df_mul(l.re, ex), df_mul(l.im, ex))), c);
}}
fn k_exit(z: TC2, n: u32, step: f32, cf: CD) -> EX {{
    let q = z.re.x * z.re.x + z.im.x * z.im.x;
    if (!(q <= P.esc.x)) {{
        return EX(1u, smooth_frac(log(q)), 0u);
    }}
{EXIT_NONE}}}
{fold_dummy}"#
        ),
        F::NewtonSin => format!(
            r#"
// Newton sin z' = z − tan z: δ' = δ − sin δ·(1/cos²Z)/(1 − tan Z·sin δ + (cos δ − 1))
fn k_delta(g: u32, Z: CD, d: CD, dc: CD, cf: CD, zn: CD) -> CD {{
    let tz = auxv(g, 0u);
    let q = auxv(g, 1u);
    let sd = k_sin(d);
    let den = cd_add(k_sub(k_const(1.0, 0.0, 0.0, 0.0), cd_mul(tz, sd)), k_cosm1(d));
    return k_sub(d, cd_div(cd_mul(sd, q), den));
}}
fn k_macro(g: u32, Z: CD, d: CD, dc: CD, zn: CD) -> CD {{
    let z = tc2_of_cd(cd_add(Z, d));
    return k_sub(cd_of_tc2(tc2_sub(z, k_tan(z))), zn);
}}
fn k_direct(z: TC2, c: TC2) -> TC2 {{
    return tc2_sub(z, k_tan(z));
}}
fn k_exit(z: TC2, n: u32, step: f32, cf: CD) -> EX {{
    if (n == 0u) {{
        return EX(0u, 0.0, 0u);
    }}
    if (step < 1e-9) {{
        let kk = i32(round(z.re.x * TR_INV_PI));
        return EX(3u, k_conv_frac(step), u32(((kk % 8) + 8) % 8));
    }}
    let q = z.re.x * z.re.x + z.im.x * z.im.x;
    if (!is_finite(z.re.x) || !is_finite(z.im.x) || q > 1e20) {{
        return EX(1u, 0.0, 0u);
    }}
{EXIT_NONE}}}
{fold_dummy}"#
        ),
        F::Collatz => format!(
            r#"
// Collatz: δ' = (7δ − 5δ·cos πz − (2 + 5Z)·Δc)/4, Δc = cos πZ·(cos πδ − 1) − sin πZ·sin πδ
fn k_delta(g: u32, Z: CD, d: CD, dc: CD, cf: CD, zn: CD) -> CD {{
    let s = auxv(g, 0u);
    let co = auxv(g, 1u);
    let pd = k_mulr(d, k_pi());
    let dcos = k_sub(cd_mul(co, k_cosm1(pd)), cd_mul(s, k_sin(pd)));
    let cosf = cd_add(co, dcos);
    let a = k_sub(k_mulk(d, 7.0), cd_mul(k_mulk(d, 5.0), cosf));
    let b = cd_mul(cd_add(k_const(2.0, 0.0, 0.0, 0.0), k_mulk(Z, 5.0)), dcos);
    return k_mulk(k_sub(a, b), 0.25);
}}
fn k_macro(g: u32, Z: CD, d: CD, dc: CD, zn: CD) -> CD {{
    return k_sub(cd_of_tc2(k_direct(tc2_of_cd(cd_add(Z, d)), tc2_one())), zn);
}}
fn k_direct(z: TC2, c: TC2) -> TC2 {{
    let two = TC2(vec2<f32>(2.0, 0.0), vec2<f32>(0.0));
    let pz = tc2_scale(z, k_pi());
    let t = tc2_mul(tc2_add(two, tc2_scale(z, vec2<f32>(5.0, 0.0))), tc_cos(pz));
    let r = tc2_sub(tc2_add(two, tc2_scale(z, vec2<f32>(7.0, 0.0))), t);
    return TC2(r.re * 0.25, r.im * 0.25);
}}
fn k_exit(z: TC2, n: u32, step: f32, cf: CD) -> EX {{
    let q = z.re.x * z.re.x + z.im.x * z.im.x;
    if (!(abs(z.im.x) <= 20.0) || !(q <= 1e8) || !is_finite(z.re.x)) {{
        return EX(1u, 0.0, 0u);
    }}
{EXIT_NONE}}}
{fold_dummy}"#
        ),
        _ => return None,
    })
}

/// Kann die Formel diese Abbildung? (Pixelebene: nur Julia-Abbildung; Parameterebene nicht für
/// Glynn, Newton sin, Collatz; Julia-Modus nur für Sinus, cosh, Exponential.)
pub fn supports_map(f: fz_core::FormulaId, map: crate::GpuMap) -> bool {
    let info = f.info();
    match map {
        crate::GpuMap::Julia => info.pixel_is_z0 || info.julia_capable,
        crate::GpuMap::Param => !info.pixel_is_z0,
        _ => false,
    }
}

/// Kernel-Quelltext des K7-Wegs (nur `dfexp`, ohne Distanzschätzung).
pub fn trans_source(f: fz_core::FormulaId, ty: crate::NumType, de: bool, map: crate::GpuMap, use_fma: bool) -> Option<String> {
    use fz_core::FormulaId as F;
    if !supported(f) || ty != crate::NumType::Dfexp || de || !supports_map(f, map) {
        return None;
    }
    let julia = map == crate::GpuMap::Julia;
    let (crit0, crit1) = match f {
        F::Cosh => {
            if julia {
                (1, 2)
            } else {
                (0, 1)
            }
        }
        F::Glynn => (1, 1),
        _ => {
            let c = u32::from(julia && f.info().julia_capable);
            (c, c)
        }
    };
    let body = formula_wgsl(f)?;
    let mut s = String::with_capacity(96 * 1024);
    s.push_str(crate::codegen::COMMON);
    s.push_str(&crate::codegen::ARITH.replace("USE_FMA_VALUE", if use_fma { "true" } else { "false" }));
    s.push_str(TRANS);
    s.push_str(&format!(
        "const JULIA: bool = {julia};\nconst NA: u32 = {}u;\nconst CRIT0: u32 = {crit0}u;\nconst CRIT1: u32 = {crit1}u;\nconst TETRA: bool = {};\nconst KIND_FOLD: bool = {};\nconst KIND_ZERO: bool = {};\nconst KIND_EXP: bool = {};\n",
        fz_core::hp_trans::aux_count(f),
        f == F::Tetration,
        matches!(f, F::Sine | F::Cosh),
        matches!(f, F::Exp | F::Tetration | F::Glynn),
        matches!(f, F::Exp | F::Tetration),
    ));
    s.push_str(&DEEP_TRANS.replace("//@FORMULA", &body));
    // unbenutzte Funktionen der Mathebibliothek weglassen (Übersetzungszeit)
    Some(prune(&s, "iterate"))
}


// ---- Entfernen unbenutzter Funktionen (kürzere Übersetzung) -----------------------------------

/// Enthält `text` einen Aufruf `name(` (mit Wortgrenze davor)?
fn calls(text: &str, name: &str) -> bool {
    let pat = format!("{name}(");
    let b = text.as_bytes();
    let mut from = 0;
    while let Some(p) = text[from..].find(&pat) {
        let i = from + p;
        let ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
        if ok {
            return true;
        }
        from = i + pat.len();
    }
    false
}

/// Entfernt Funktionen, die vom Einstieg `entry` aus nicht erreichbar sind. Erkennt Funktionen am
/// Zeilenanfang `fn name(` bis zur schließenden `}` am Zeilenanfang (Schreibweise aller
/// `wgsl/*.wgsl`); alles andere (Strukturen, Konstanten, Variablen, Attribute) bleibt.
pub(crate) fn prune(src: &str, entry: &str) -> String {
    struct Item {
        name: Option<String>,
        text: String,
    }
    let mut items: Vec<Item> = Vec::new();
    let mut cur = String::new();
    let mut in_fn: Option<String> = None;
    for line in src.split_inclusive('\n') {
        if in_fn.is_none() && line.starts_with("fn ") {
            if !cur.is_empty() {
                items.push(Item { name: None, text: std::mem::take(&mut cur) });
            }
            let name = line[3..].split('(').next().unwrap_or("").trim().to_string();
            in_fn = Some(name);
            cur.push_str(line);
            if line.trim_end().ends_with('}') && line.starts_with("fn ") && line.matches('{').count() == line.matches('}').count() {
                items.push(Item { name: in_fn.take(), text: std::mem::take(&mut cur) });
            }
            continue;
        }
        cur.push_str(line);
        if in_fn.is_some() && line.starts_with('}') {
            items.push(Item { name: in_fn.take(), text: std::mem::take(&mut cur) });
        }
    }
    if !cur.is_empty() {
        items.push(Item { name: in_fn.take(), text: cur });
    }
    let n = items.len();
    let mut keep = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        if it.name.is_none() || it.name.as_deref() == Some(entry) {
            keep[i] = true;
            stack.push(i);
        }
    }
    while let Some(i) = stack.pop() {
        for j in 0..n {
            if keep[j] {
                continue;
            }
            if let Some(name) = &items[j].name
                && calls(&items[i].text, name)
            {
                keep[j] = true;
                stack.push(j);
            }
        }
    }
    items.iter().zip(&keep).filter(|(_, k)| **k).map(|(it, _)| it.text.as_str()).collect()
}
