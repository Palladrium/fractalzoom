//! WGSL-Erzeugung je Kernel: (Formel, Rechenweg, Zahlentyp, Merkmale) → Quelltext.
//!
//! Bausteine liegen in `src/wgsl/`. Die Delta-Formeln kommen aus [`crate::ir`], die
//! Standard-Formeln stehen unten als kurze WGSL-Stücke (formeln.md, Abschnitt 3).

use std::fmt::Write as _;

use fz_core::FormulaId;

use crate::ir::{self, Mode};
use crate::numtype::NumType;

pub const COMMON: &str = include_str!("wgsl/common.wgsl");
pub const ARITH: &str = include_str!("wgsl/arith.wgsl");
pub const DE: &str = include_str!("wgsl/de.wgsl");
pub const DEEP_F32: &str = include_str!("wgsl/deep_f32.wgsl");
pub const DEEP_SCALED: &str = include_str!("wgsl/deep_scaled.wgsl");
pub const STANDARD: &str = include_str!("wgsl/standard.wgsl");
pub const UTIL: &str = include_str!("wgsl/util.wgsl");
pub const SELFTEST: &str = include_str!("wgsl/selftest.wgsl");
pub const COLOR: &str = include_str!("wgsl/color.wgsl");

/// Pixelabbildung eines Deep-Kernels (ADR 005, `fz_core::paramap`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GpuMap {
    /// Parameterebene: `δc = rot(Versatz)·s − (C_ref − Mitte)`, `δz₀ = 0`.
    Param,
    /// Julia-Modus: `δz₀ = rot(Versatz)·s − (Z₀_ref − Mitte)`, `δc = 0`, Rebasing auf den
    /// kritischen Orbit (zweite Spur).
    Julia,
    /// Kehrwert-Mandelbrot: `δc = −δp/(P(P + δp)) − (C_ref − 1/P)` (Mandelbrot-Kernel).
    Inverse,
    /// Lambda: `δμ = (δc/4)(2 − 2C − δc) − (μ_ref − μ(C))`, Flucht über `z = ½ − w/c`.
    Lambda,
    /// Lambda-Julia: Julia-Modus des Mandelbrot-Kernels im Raum `w = k(½ − z)`, Flucht über
    /// `z = ½ − w/k`.
    LambdaJulia,
}

impl GpuMap {
    /// Abbildung eines Plans des CPU-Kerns.
    pub fn of(plan: &fz_core::DeepPlan) -> GpuMap {
        use fz_core::PixelMap as M;
        match (plan.map, plan.lambda_escape) {
            (M::Param, _) => GpuMap::Param,
            (M::Julia, false) => GpuMap::Julia,
            (M::Julia, true) => GpuMap::LambdaJulia,
            (M::Inverse, _) => GpuMap::Inverse,
            (M::Lambda, _) => GpuMap::Lambda,
        }
    }

    pub fn is_julia(self) -> bool {
        matches!(self, GpuMap::Julia | GpuMap::LambdaJulia)
    }

    pub fn lambda_escape(self) -> bool {
        matches!(self, GpuMap::Lambda | GpuMap::LambdaJulia)
    }

    fn key(self) -> &'static str {
        match self {
            GpuMap::Param => "",
            GpuMap::Julia => "/julia",
            GpuMap::Inverse => "/kehrwert",
            GpuMap::Lambda => "/lambda",
            GpuMap::LambdaJulia => "/lambda-julia",
        }
    }

    pub const ALL: [GpuMap; 5] = [GpuMap::Param, GpuMap::Julia, GpuMap::Inverse, GpuMap::Lambda, GpuMap::LambdaJulia];
}

/// Unterstützt der GPU-Kern den Plan des CPU-Kerns? (Welle B: K1/K2 Parameter und Julia,
/// Kehrwert-Mandelbrot, Lambda.)
pub fn supports_deep_plan(plan: &fz_core::DeepPlan) -> bool {
    plan.formula.info().path == fz_core::ComputePath::Deep
        // P4-C1: allgemeiner Deep-Weg (K4/K5, `generic.rs`)
        || (crate::generic::supported(plan.formula) && crate::generic::supports_map(plan.formula, GpuMap::of(plan)))
}

/// Zusatzmerkmale eines Deep-Kernels (P5, `docs/entwurf/v2-funktionen.md` §1.5, §5.3). Ohne
/// Merkmale ist der Kernel unverändert ([`KernelKey::Deep`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DeepFx {
    /// Innenerkennung: `|∂z/∂z₁| < 2^-10` → `INTERIOR | INTERIOR_EARLY`; +8 Byte Zustand.
    pub interior: bool,
    /// Stripe-Färbung: Zusatzkanal `RawAux` (Bindung 8) und Stripe-Summen (Bindung 9); +8 Byte Zustand.
    pub stripe: bool,
}

impl DeepFx {
    pub fn is_empty(self) -> bool {
        !self.interior && !self.stripe
    }

    /// Zusätzliche Zustandsbytes je Pixel.
    pub fn state_bytes(self) -> u64 {
        8 * (u64::from(self.interior) + u64::from(self.stripe))
    }

    fn key(self) -> String {
        format!("{}{}", if self.interior { "+innen" } else { "" }, if self.stripe { "+stripe" } else { "" })
    }
}

/// Kennung eines Iterations-Kernels (Schlüssel des Pipeline-Caches).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KernelKey {
    /// Perturbation + Rebasing (+ BLA) für die Deep-Formeln; `map`: Parameterebene, Julia-Modus,
    /// Parametertransformation (ADR 005). `formula` ist die Formel des Rechenwegs (K3: Mandelbrot).
    Deep { formula: FormulaId, ty: NumType, de: bool, map: GpuMap },
    /// Direkte Iteration in f32 (alle Formeln; Julia-Modus nur für `julia_capable`).
    Standard { formula: FormulaId, julia: bool, de: bool },
    /// P5: wie [`KernelKey::Deep`] mit Zusatzmerkmalen (`fx` nie leer; sonst `Deep`, siehe
    /// [`KernelKey::deep_fx`]).
    DeepFx { formula: FormulaId, ty: NumType, de: bool, map: GpuMap, fx: DeepFx },
}

impl KernelKey {
    /// Deep-Kernel mit Zusatzmerkmalen: ohne Merkmale [`KernelKey::Deep`] (gleicher Kernel wie bisher).
    pub fn deep_fx(formula: FormulaId, ty: NumType, de: bool, map: GpuMap, fx: DeepFx) -> KernelKey {
        if fx.is_empty() { KernelKey::Deep { formula, ty, de, map } } else { KernelKey::DeepFx { formula, ty, de, map, fx } }
    }

    /// P5 §5: Stripe-Kernel (eigenes Bind-Group-Layout mit Zusatzkanal).
    pub fn has_stripe(&self) -> bool {
        matches!(self, KernelKey::DeepFx { fx, .. } if fx.stripe)
    }

    pub fn label(&self) -> String {
        match self {
            KernelKey::Deep { formula, ty, de, map } => {
                format!("deep/{}{}/{}{}", formula.key(), map.key(), ty.key(), if *de { "+de" } else { "" })
            }
            KernelKey::DeepFx { formula, ty, de, map, fx } => {
                format!("deep/{}{}/{}{}{}", formula.key(), map.key(), ty.key(), if *de { "+de" } else { "" }, fx.key())
            }
            KernelKey::Standard { formula, julia, de } => format!(
                "std/{}{}{}",
                formula.key(),
                if *julia { "/julia" } else { "" },
                if *de { "+de" } else { "" }
            ),
        }
    }
}

fn arith(use_fma: bool) -> String {
    ARITH.replace("USE_FMA_VALUE", if use_fma { "true" } else { "false" })
}

/// Abs-Formeln: Vorzeichen kleiner Referenzkomponenten zählen (diffabs) → Schwelle je Komponente.
fn is_abs_formula(f: FormulaId) -> bool {
    use FormulaId as F;
    !matches!(f, F::Mandelbrot | F::Multibrot3 | F::Multibrot4 | F::Multibrot5 | F::Tricorn | F::Tricorn3)
}

/// Erzeugt den WGSL-Quelltext eines Iterations-Kernels. `None`, wenn die Kombination nicht
/// existiert (z. B. Deep-Weg für eine Standard-Formel, BLA ohne Unterstützung).
pub fn kernel_source(key: KernelKey, use_fma: bool) -> Option<String> {
    match key {
        KernelKey::Deep { formula, ty, de, map } => deep_source(formula, ty, de, map, use_fma),
        KernelKey::Standard { formula, julia, de } => standard_source(formula, julia, de, use_fma),
        KernelKey::DeepFx { formula, ty, de, map, fx } => deep_source_fx(formula, ty, de, map, fx, use_fma),
    }
}

fn de_parts(de: bool, deg: Option<u32>) -> Option<(String, &'static str, &'static str)> {
    if !de {
        return Some((String::new(), "", ""));
    }
    let d = deg?;
    Some((
        format!("const DE_DEG: i32 = {d};\n{DE}\n"),
        "if (de_on) { dd = de_step(dd, DE_ZFULL); }",
        "if (de_on) { de = de_value(lnx, dd); fl = fl | F_DE_VALID; }",
    ))
}

fn deep_source(f: FormulaId, ty: NumType, de: bool, map: GpuMap, use_fma: bool) -> Option<String> {
    // P4-C1: allgemeiner Deep-Weg (K4/K5)
    if crate::generic::supported(f) {
        return crate::generic::generic_source(f, ty, de, map, use_fma);
    }
    deep_source_fx(f, ty, de, map, DeepFx::default(), use_fma)
}

/// P5: Zustandsfelder, Laden und Speichern der Zusatzmerkmale (Platzhalter in deep_scaled.wgsl und
/// deep_f32.wgsl).
fn fx_parts(fx: DeepFx) -> (String, String, String) {
    let (mut extra, mut load, mut save) = (String::new(), String::new(), String::new());
    if fx.interior {
        extra.push_str("    ii: f32,\n    ie: i32,\n");
        load.push_str("    di = ZL(s.ii, s.ie);\n");
        save.push_str("        s.ii = di.m;\n        s.ie = di.e;\n");
    }
    if fx.stripe {
        extra.push_str("    sa: f32,\n    sb: f32,\n");
        load.push_str("    ss = s.sa;\n    tl = s.sb;\n");
        save.push_str("        s.sa = ss;\n        s.sb = tl;\n");
    }
    (extra, load, save)
}

/// P5 §5: Stripe-Hilfen (Zusatzkanal, `t(z)` ohne atan2, Ausgabe wie `fz_core::stripe`). Ohne Stripe
/// leere Stellvertreter, damit der Kernel unverändert übersetzt.
fn stripe_wgsl(on: bool) -> &'static str {
    if on {
        r#"
@group(0) @binding(8) var<storage, read_write> auxo: array<vec2<f32>>;
fn aux_write(p: u32, v: f32) { auxo[p] = vec2<f32>(v, 0.0); }
// t(z) = ½ + ½·Im((z/|z|)^s), s = P.sx.x (ganzzahlig 1–16)
fn stripe_t(v: vec2<f32>) -> f32 {
    let r = length(v);
    if (!(r > 0.0) || !is_finite(r)) {
        return 0.5;
    }
    var u = v / r;
    var e = u32(P.sx.x);
    var acc = vec2<f32>(1.0, 0.0);
    loop {
        if (e == 0u) {
            break;
        }
        if ((e & 1u) == 1u) {
            acc = vec2<f32>(acc.x * u.x - acc.y * u.y, acc.x * u.y + acc.y * u.x);
        }
        e = e >> 1u;
        if (e > 0u) {
            u = vec2<f32>(u.x * u.x - u.y * u.y, 2.0 * u.x * u.y);
        }
    }
    return 0.5 + 0.5 * acc.y;
}
// Ausgabe (fz_core::stripe::StripeParams::finish): gleitend normiert, geglättet mit frac
fn stripe_finish(ss: f32, tl: f32, n: u32, frac: f32) -> f32 {
    if (n == 0u) {
        return 0.0;
    }
    let d = clamp(frac, 0.0, 1.0);
    var v: f32;
    if (P.sx.y == 1.0) {
        if (n <= 1u) {
            v = tl;
        } else {
            v = d * (ss / f32(n)) + (1.0 - d) * ((ss - tl) / f32(n - 1u));
        }
    } else {
        let a = P.sx.z;
        let dc = P.sx.y;
        let an = ss / max(1.0 - pow(dc, f32(n)), 1e-30);
        var an1 = an;
        if (n > 1u) {
            an1 = ((ss - a * tl) / dc) / max(1.0 - pow(dc, f32(n - 1u)), 1e-30);
        }
        v = d * an + (1.0 - d) * an1;
    }
    return select(0.0, clamp(v, 0.0, 1.0), v == v);
}
"#
    } else {
        "fn aux_write(p: u32, v: f32) {}\nfn stripe_t(v: vec2<f32>) -> f32 { return 0.5; }\nfn stripe_finish(ss: f32, tl: f32, n: u32, frac: f32) -> f32 { return 0.0; }\n"
    }
}

/// P5 §5: Orbit-Eintrag mit Stripe-Präfixsumme (Layout wie `fz_gpu::reference::upload_with`).
const ORB_F32: &str = "struct ORB {
    m: vec2<f32>,
    ex: i32,
    ey: i32,
}";
const ORB_F32_STRIPE: &str = "struct ORB {
    m: vec2<f32>,
    ex: i32,
    ey: i32,
    sp: f32,
    spad: f32,
}";
const ORB_DF: &str = "struct ORB {
    hx: vec2<f32>,
    hy: vec2<f32>,
    ex: i32,
    ey: i32,
}";
const ORB_DF_STRIPE: &str = "struct ORB {
    hx: vec2<f32>,
    hy: vec2<f32>,
    ex: i32,
    ey: i32,
    sp: f32,
    spad: f32,
}";

/// Δ der Zyklus-Schleife aus dem Uniform (P5 §1.7), je Zahlentyp.
const LOOP_F32: &str = "fn loop_dx() -> RF { return rf_norm(P.lpm.x, P.lpe.x); }
fn loop_dy() -> RF { return rf_norm(P.lpm.y, P.lpe.y); }
";
const LOOP_DF: &str = "fn loop_dx() -> RD { return rd_norm(vec2<f32>(P.lpm.x, P.lpm.z), P.lpe.x); }
fn loop_dy() -> RD { return rd_norm(vec2<f32>(P.lpm.y, P.lpm.w), P.lpe.y); }
";

/// P5 §2: BLA-Eintrag der Betragsformeln (mit `q` und Spiegelbit) statt des holomorphen Eintrags
/// in den Präfixen; Layout wie `fz_gpu::reference::bla_stride`.
const BLE_F32: &str = "struct BLE {
    am: vec2<f32>,
    bm: vec2<f32>,
    ae: i32,
    be: i32,
    rm: f32,
    re: i32,
}";
const BLE_F32_ABS: &str = "struct BLE {
    am: vec2<f32>,
    bm: vec2<f32>,
    qm: vec2<f32>,
    ae: i32,
    be: i32,
    qe: i32,
    fl: u32,
    rm: f32,
    re: i32,
}
fn bla_q(q: u32) -> CF { return CF(bla[q].qm, bla[q].qe); }
fn bla_flip(q: u32) -> bool { return bla[q].fl != 0u; }
fn cx_conj(a: CF) -> CF { return CF(vec2<f32>(a.m.x, -a.m.y), a.e); }";
const BLE_DF: &str = "struct BLE {
    ax: vec2<f32>,
    ay: vec2<f32>,
    bx: vec2<f32>,
    by: vec2<f32>,
    ae: i32,
    be: i32,
    rm: f32,
    re: i32,
}";
const BLE_DF_ABS: &str = "struct BLE {
    ax: vec2<f32>,
    ay: vec2<f32>,
    bx: vec2<f32>,
    by: vec2<f32>,
    qx: vec2<f32>,
    qy: vec2<f32>,
    ae: i32,
    be: i32,
    qe: i32,
    fl: u32,
    rm: f32,
    re: i32,
}
fn bla_q(q: u32) -> CD { return CD(bla[q].qx, bla[q].qy, bla[q].qe); }
fn bla_flip(q: u32) -> bool { return bla[q].fl != 0u; }
fn cx_conj(a: CD) -> CD { return CD(a.x, -a.y, a.e); }";

/// P5 §2: Sprung der Betragsformeln `δz ← a·F(δz) + p·δc + q·conj(δc)` (F = conj bei Spiegelbit).
const BLA_JUMP_ABS: &str = "            var zj = cx_from_w(w, ep);
            if (bla_flip(bq)) {
                zj = cx_conj(zj);
            }
            let r = cx_add(cx_add(cx_mul(bla_a(bq), zj), cx_mul(bla_b(bq), cxc)), cx_mul(bla_q(bq), cx_conj(cxc)));
            let we = w_from_cx(r);
            w = we.w;
            ep = we.ep;
";

/// BLA-Sprung `δz ← A·δz + B·δc` (holomorphe Formeln).
const BLA_JUMP_CONF: &str = "            let r = cx_add(cx_mul(bla_a(bq), cx_from_w(w, ep)), cx_mul(bla_b(bq), cxc));
            let we = w_from_cx(r);
            w = we.w;
            ep = we.ep;
";

fn deep_source_fx(f: FormulaId, ty: NumType, de: bool, map: GpuMap, fx: DeepFx, use_fma: bool) -> Option<String> {
    if crate::generic::supported(f) {
        return if fx.is_empty() { crate::generic::generic_source(f, ty, de, map, use_fma) } else { None };
    }

    let info = f.info();
    if info.path != fz_core::ComputePath::Deep {
        return None;
    }
    if ty.has_bla() && !info.bla {
        return None;
    }
    // K3 läuft über den Mandelbrot-Kernel; DE nur in der Parameterebene
    if (matches!(map, GpuMap::Inverse | GpuMap::Lambda | GpuMap::LambdaJulia) && f != FormulaId::Mandelbrot)
        || (de && map != GpuMap::Param)
    {
        return None;
    }
    let consts = format!(
        "const JULIA: bool = {};
const LAMBDA_ESC: bool = {};
const INTERIOR: bool = {};
const STRIPE: bool = {};
const DEG: i32 = {};
",
        map.is_julia(),
        map.lambda_escape(),
        fx.interior,
        fx.stripe,
        ir::poly_degree(f)
    );
    let (st_extra, st_load, st_save) = fx_parts(fx);
    let (de_code, de_step, de_out) = de_parts(de, ir::de_degree(f))?;
    let mut s = String::with_capacity(32 * 1024);
    s.push_str(COMMON);
    s.push_str(&arith(use_fma));
    s.push_str(&de_code);
    s.push_str(&consts);
    match ty {
        NumType::F32 => {
            s.push_str(map_plain(map));
            let delta = ir::delta_fn(f, Mode::Plain, false, "delta")?;
            let body = DEEP_F32
                .replace(
                    "struct ORB {\n    z: vec2<f32>,\n}",
                    if fx.stripe { "struct ORB {\n    z: vec2<f32>,\n    sp: f32,\n    spad: f32,\n}" } else { "struct ORB {\n    z: vec2<f32>,\n}" },
                )
                .replace("//@STRIPE_FNS\n", stripe_wgsl(fx.stripe))
                .replace("//@DELTA", &delta)
                .replace("//@DE_STEP", &de_step.replace("DE_ZFULL", "cf_norm(zc + z, 0)"))
                .replace("//@DE_OUT", de_out)
                .replace("//@ST_EXTRA\n", &st_extra)
                .replace("//@ST_LOAD\n", &st_load)
                .replace("//@ST_SAVE\n", &st_save);
            s.push_str(&body);
        }
        _ => {
            let df = ty.is_df();
            let d = ir::poly_degree(f) as i32;
            // Schwellen des langsamen Wegs (siehe deep_scaled.wgsl)
            let (zmin, zcomp, sig) = if df {
                (-70 / (d - 1), -70 / d, 64)
            } else {
                (-100 / (d - 1), -120 / d, 50)
            };
            // P5 §2: Betragsformeln mit BLA brauchen den erweiterten Eintrag
            let abs_bla = ty.has_bla() && !fz_core::hp::is_power_formula(f);
            let mut prefix = match (df, abs_bla) {
                (false, false) => PREFIX_F32.to_string(),
                (true, false) => PREFIX_DF.to_string(),
                (false, true) => PREFIX_F32.replacen(BLE_F32, BLE_F32_ABS, 1),
                (true, true) => PREFIX_DF.replacen(BLE_DF, BLE_DF_ABS, 1),
            };
            if fx.stripe {
                prefix = if df { prefix.replacen(ORB_DF, ORB_DF_STRIPE, 1) } else { prefix.replacen(ORB_F32, ORB_F32_STRIPE, 1) };
                if !prefix.contains("spad: f32") {
                    return None;
                }
                prefix.push_str("fn orb_sp(o: ORB) -> f32 { return o.sp; }\n");
            } else {
                prefix.push_str("fn orb_sp(o: ORB) -> f32 { return 0.0; }\n");
            }
            if abs_bla && !prefix.contains("fn bla_flip") {
                return None; // Präfix verändert: Eintrag nicht gefunden
            }
            s.push_str(&prefix);
            s.push_str(if df { LOOP_DF } else { LOOP_F32 });
            s.push_str(match (df, map) {
                (false, GpuMap::Inverse) => MAP_INV_F32,
                (false, GpuMap::Lambda) => MAP_LAMBDA_F32,
                (false, _) => MAP_ID_F32,
                (true, GpuMap::Inverse) => MAP_INV_DF,
                (true, GpuMap::Lambda) => MAP_LAMBDA_DF,
                (true, _) => MAP_ID_DF,
            });
            let _ = writeln!(
                s,
                "const ZMIN_E: i32 = {zmin};\nconst ZMIN_COMP: i32 = {zcomp};\nconst ABS_FORMULA: bool = {};\nconst SIG: i32 = {sig};\nconst FORCE_SLOW: bool = {};\nconst HAS_BLA: bool = {};",
                is_abs_formula(f),
                ty.force_slow(),
                ty.has_bla()
            );
            let fast = ir::delta_fn(f, if df { Mode::ScaledDf } else { Mode::ScaledF32 }, false, "delta_fast")?;
            let slow = ir::delta_fn(f, if df { Mode::Rd } else { Mode::Rf }, false, "delta_slow")?;
            let zfull = "cf_add(cf_norm(orb_hi(zo), orb_e(zo)), cf_norm(vec2<f32>(a_hi(w.x), a_hi(w.y)), ep))";
            let body = DEEP_SCALED
                .replace("//@STRIPE_FNS\n", stripe_wgsl(fx.stripe))
                .replace("//@DELTA_FAST", &fast)
                .replace("//@DELTA_SLOW", &slow)
                .replace("//@DE_STEP", &de_step.replace("DE_ZFULL", zfull))
                .replace("//@DE_OUT", de_out)
                .replace("//@BLA_JUMP\n", if abs_bla { BLA_JUMP_ABS } else { BLA_JUMP_CONF })
                .replace("//@ST_EXTRA\n", &st_extra)
                .replace("//@ST_LOAD\n", &st_load)
                .replace("//@ST_SAVE\n", &st_save);
            s.push_str(&body);
        }
    }
    Some(s)
}

const PREFIX_F32: &str = r#"
// ---- Zahlentyp: f32-Mantisse (f32r, fexp) ---------------------------------------------------
alias A = f32;
alias FE = RF;
alias CX = CF;

// Referenz Z_m mit eigenem Exponenten je Komponente (Null: Mantisse 0, Exponent ZE)
struct ORB {
    m: vec2<f32>,
    ex: i32,
    ey: i32,
}

// BLA-Eintrag: A, B komplex (gemeinsamer Exponent), r² als (Mantisse, Exponent)
struct BLE {
    am: vec2<f32>,
    bm: vec2<f32>,
    ae: i32,
    be: i32,
    rm: f32,
    re: i32,
}

@group(0) @binding(1) var<storage, read> orbit: array<ORB>;
@group(0) @binding(7) var<storage, read> bla: array<BLE>;

fn a_hi(v: f32) -> f32 { return v; }
fn a_zero() -> f32 { return 0.0; }
fn fe_from_a(v: f32, e: i32) -> RF { return rf_norm(v, e); }
fn a_from_fe(v: RF, e: i32) -> f32 {
    let d = v.e - e;
    if (d < -126) { return 0.0; }
    return v.m * p2(min(d, 127));
}
fn fe_add_(a: RF, b: RF) -> RF { return rf_add(a, b); }
fn orb_ex(o: ORB) -> i32 { return o.ex; }
fn orb_ey(o: ORB) -> i32 { return o.ey; }
fn orb_nzx(o: ORB) -> bool { return o.m.x != 0.0; }
fn orb_nzy(o: ORB) -> bool { return o.m.y != 0.0; }
fn orb_e(o: ORB) -> i32 { return max(o.ex, o.ey); }
fn orb_hi(o: ORB) -> vec2<f32> {
    let e = max(o.ex, o.ey);
    return vec2<f32>(o.m.x * p2(max(o.ex - e, -126)), o.m.y * p2(max(o.ey - e, -126)));
}
fn orb_x_fe(o: ORB) -> RF { return RF(o.m.x, o.ex); }
fn orb_y_fe(o: ORB) -> RF { return RF(o.m.y, o.ey); }
fn orb_x_a(o: ORB) -> f32 { return o.m.x * p2c(o.ex); }
fn orb_y_a(o: ORB) -> f32 { return o.m.y * p2c(o.ey); }
fn cx_split(c: CF) -> FE2 { return FE2(rf_norm(c.m.x, c.e), rf_norm(c.m.y, c.e)); }
fn cx_from_w(w: W2, e: i32) -> CF { return cf_norm(vec2<f32>(w.x, w.y), e); }
fn cx_add(a: CF, b: CF) -> CF { return cf_add(a, b); }
fn cx_mul(a: CF, b: CF) -> CF { return cf_mul(a, b); }
fn w_from_cx(r: CF) -> WE { return WE(W2(r.m.x, r.m.y), r.e); }
fn bla_a(q: u32) -> CF { return CF(bla[q].am, bla[q].ae); }
fn bla_b(q: u32) -> CF { return CF(bla[q].bm, bla[q].be); }
fn bla_a_cf(q: u32) -> CF { return bla_a(q); }
fn bla_b_cf(q: u32) -> CF { return bla_b(q); }
fn bla_rm(q: u32) -> f32 { return bla[q].rm; }
fn bla_re(q: u32) -> i32 { return bla[q].re; }

// δc (Julia: δz₀) = map(rot(Versatz)·Abstand) − (Referenzpunkt − Mitte); map aus MAP_*
fn pixel_c(p: u32) -> CF {
    let r = rotate_f32(pixel_delta(p));
    return cf_add(map_c(cf_norm(r * P.sp.x, P.ie.x)), cf_norm(-P.roff.xy, P.ie.y));
}

// Lambda: voller Pixelparameter c = C + rot(Versatz)·Abstand (f32, für den Fluchttest)
fn pixel_cfull(p: u32) -> vec2<f32> {
    let r = rotate_f32(pixel_delta(p));
    return vec2<f32>(P.center.x, P.center.y) + r * (P.sp.x * p2c(P.ie.x));
}

fn cx_zero() -> CF { return CF(vec2<f32>(0.0), ZE); }
fn orb_cx(o: ORB) -> CF { return cf_from_rf(orb_x_fe(o), orb_y_fe(o)); }
fn cx_log2_norm(a: CF) -> f32 { return cf_log2_norm(a); }
fn cx_f32(a: CF) -> vec2<f32> { return a.m * p2c(a.e); }
"#;

/// Pixelabbildungen (ADR 005) für die Typen mit f32-Mantisse: Identität, Kehrwert, Lambda.
const MAP_ID_F32: &str = "fn map_c(d: CF) -> CF { return d; }
";
const MAP_INV_F32: &str = r#"
// Kehrwert: −δp / (P·(P + δp)), P = Mitte (P.center)
fn map_c(d: CF) -> CF {
    let pc = cf_norm(vec2<f32>(P.center.x, P.center.y), 0);
    return cf_neg(cf_div(d, cf_mul(pc, cf_add(pc, d))));
}
"#;
const MAP_LAMBDA_F32: &str = r#"
// Lambda: (δc/4)·(2 − 2C − δc), C = Mitte (P.center)
fn map_c(d: CF) -> CF {
    let k = cf_norm(vec2<f32>(2.0 - 2.0 * P.center.x, -2.0 * P.center.y), 0);
    return cf_mulk(cf_mul(d, cf_add(k, cf_neg(d))), 0.25);
}
"#;
/// Pixelabbildungen in double-float.
const MAP_ID_DF: &str = "fn map_c(d: CD) -> CD { return d; }
";
const MAP_INV_DF: &str = r#"
fn map_c(d: CD) -> CD {
    let pc = cd_norm(vec2<f32>(P.center.x, P.center.z), vec2<f32>(P.center.y, P.center.w), 0);
    return cd_neg(cd_div(d, cd_mul(pc, cd_add(pc, d))));
}
"#;
const MAP_LAMBDA_DF: &str = r#"
fn map_c(d: CD) -> CD {
    let kx = df_sub(vec2<f32>(2.0, 0.0), df_mulk(vec2<f32>(P.center.x, P.center.z), 2.0));
    let ky = -df_mulk(vec2<f32>(P.center.y, P.center.w), 2.0);
    var r = cd_mul(d, cd_add(cd_norm(kx, ky, 0), cd_neg(d)));
    r.e = r.e - 2;
    return r;
}
"#;

/// Pixelabbildung für den einfachen f32-Kernel (deep_f32.wgsl).
fn map_plain(map: GpuMap) -> &'static str {
    match map {
        GpuMap::Inverse => {
            r#"
fn map_c32(d: vec2<f32>) -> vec2<f32> {
    let pc = vec2<f32>(P.center.x, P.center.y);
    let q = pc + d;
    let den = vec2<f32>(pc.x * q.x - pc.y * q.y, pc.x * q.y + pc.y * q.x);
    return -vec2<f32>(d.x * den.x + d.y * den.y, d.y * den.x - d.x * den.y) / dot(den, den);
}
"#
        }
        GpuMap::Lambda => {
            r#"
fn map_c32(d: vec2<f32>) -> vec2<f32> {
    let k = vec2<f32>(2.0 - 2.0 * P.center.x - d.x, -2.0 * P.center.y - d.y);
    return 0.25 * vec2<f32>(d.x * k.x - d.y * k.y, d.x * k.y + d.y * k.x);
}
"#
        }
        _ => "fn map_c32(d: vec2<f32>) -> vec2<f32> { return d; }
",
    }
}

const PREFIX_DF: &str = r#"
// ---- Zahlentyp: double-float (dfexp) --------------------------------------------------------
alias A = vec2<f32>;
alias FE = RD;
alias CX = CD;

// Referenz Z_m: Mantissen als double-float (hi, lo), eigener Exponent je Komponente
struct ORB {
    hx: vec2<f32>,
    hy: vec2<f32>,
    ex: i32,
    ey: i32,
}

struct BLE {
    ax: vec2<f32>,
    ay: vec2<f32>,
    bx: vec2<f32>,
    by: vec2<f32>,
    ae: i32,
    be: i32,
    rm: f32,
    re: i32,
}

@group(0) @binding(1) var<storage, read> orbit: array<ORB>;
@group(0) @binding(7) var<storage, read> bla: array<BLE>;

fn a_hi(v: vec2<f32>) -> f32 { return v.x; }
fn a_zero() -> vec2<f32> { return vec2<f32>(0.0); }
fn fe_from_a(v: vec2<f32>, e: i32) -> RD { return rd_norm(v, e); }
fn a_from_fe(v: RD, e: i32) -> vec2<f32> {
    let d = v.e - e;
    if (d < -126) { return vec2<f32>(0.0); }
    return v.v * p2(min(d, 127));
}
fn fe_add_(a: RD, b: RD) -> RD { return rd_add(a, b); }
fn orb_ex(o: ORB) -> i32 { return o.ex; }
fn orb_ey(o: ORB) -> i32 { return o.ey; }
fn orb_nzx(o: ORB) -> bool { return o.hx.x != 0.0; }
fn orb_nzy(o: ORB) -> bool { return o.hy.x != 0.0; }
fn orb_e(o: ORB) -> i32 { return max(o.ex, o.ey); }
fn orb_hi(o: ORB) -> vec2<f32> {
    let e = max(o.ex, o.ey);
    return vec2<f32>(o.hx.x * p2(max(o.ex - e, -126)), o.hy.x * p2(max(o.ey - e, -126)));
}
fn orb_x_fe(o: ORB) -> RD { return RD(o.hx, o.ex); }
fn orb_y_fe(o: ORB) -> RD { return RD(o.hy, o.ey); }
fn orb_x_a(o: ORB) -> vec2<f32> { return o.hx * p2c(o.ex); }
fn orb_y_a(o: ORB) -> vec2<f32> { return o.hy * p2c(o.ey); }
fn cx_split(c: CD) -> FE2 { return FE2(rd_norm(c.x, c.e), rd_norm(c.y, c.e)); }
fn cx_from_w(w: W2, e: i32) -> CD { return cd_norm(w.x, w.y, e); }
fn cx_add(a: CD, b: CD) -> CD { return cd_add(a, b); }
fn cx_mul(a: CD, b: CD) -> CD { return cd_mul(a, b); }
fn w_from_cx(r: CD) -> WE { return WE(W2(r.x, r.y), r.e); }
fn bla_a(q: u32) -> CD { return CD(bla[q].ax, bla[q].ay, bla[q].ae); }
fn bla_b(q: u32) -> CD { return CD(bla[q].bx, bla[q].by, bla[q].be); }
fn bla_a_cf(q: u32) -> CF { return cf_norm(vec2<f32>(bla[q].ax.x, bla[q].ay.x), bla[q].ae); }
fn bla_b_cf(q: u32) -> CF { return cf_norm(vec2<f32>(bla[q].bx.x, bla[q].by.x), bla[q].be); }
fn bla_rm(q: u32) -> f32 { return bla[q].rm; }
fn bla_re(q: u32) -> i32 { return bla[q].re; }

// δc (Julia: δz₀) = map(rot(Versatz)·Abstand) − (Referenzpunkt − Mitte), in double-float
fn pixel_c(p: u32) -> CD {
    let d = pixel_delta(p);
    let ch = vec2<f32>(P.rot.x, P.rot.z);
    let sh = vec2<f32>(P.rot.y, P.rot.w);
    let dx = vec2<f32>(d.x, 0.0);
    let dy = vec2<f32>(d.y, 0.0);
    let rx = df_sub(df_mul(dx, ch), df_mul(dy, sh));
    let ry = df_add(df_mul(dx, sh), df_mul(dy, ch));
    let spd = vec2<f32>(P.sp.x, P.sp.y);
    let off = cd_norm(df_mul(rx, spd), df_mul(ry, spd), P.ie.x);
    let ro = cd_norm(-vec2<f32>(P.roff.x, P.roff.z), -vec2<f32>(P.roff.y, P.roff.w), P.ie.y);
    return cd_add(map_c(off), ro);
}

// Lambda: voller Pixelparameter c = C + rot(Versatz)·Abstand (f32, für den Fluchttest)
fn pixel_cfull(p: u32) -> vec2<f32> {
    let r = rotate_f32(pixel_delta(p));
    return vec2<f32>(P.center.x, P.center.y) + r * (P.sp.x * p2c(P.ie.x));
}

fn cx_zero() -> CD { return CD(vec2<f32>(0.0), vec2<f32>(0.0), ZE); }
fn orb_cx(o: ORB) -> CD {
    let e = max(o.ex, o.ey);
    return cd_norm(o.hx * p2(max(o.ex - e, -126)), o.hy * p2(max(o.ey - e, -126)), e);
}
fn cx_log2_norm(a: CD) -> f32 {
    let q = a.x.x * a.x.x + a.y.x * a.y.x;
    if (q == 0.0) {
        return -1e30;
    }
    return log2(q) + f32(2 * a.e);
}
fn cx_f32(a: CD) -> vec2<f32> { return vec2<f32>(a.x.x, a.y.x) * p2c(a.e); }
"#;

// ---------------------------------------------------------------------------------------------
// Standard-Weg
// ---------------------------------------------------------------------------------------------

/// Stücke einer Standard-Formel.
struct StdCode {
    helpers: String,
    setup: String,
    body: String,
}

const ESC_BODY: &str = r#"
        if (ESC) {
            fin = 1u;
            frac = FRAC;
            break;
        }
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        DESTEP
        STEP
        n = n + 1u;
        it = it + 1u;
"#;

const CONV_BODY: &str = r#"
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        STEP
        let dd = length(zn - z);
        z = zn;
        n = n + 1u;
        it = it + 1u;
        if (dd < 1e-5) {
            fin = 3u;
            frac = conv_frac(dd);
            root = ROOT;
            break;
        }
        if (!cfinite(z) || dot(z, z) > LIM2) {
            fin = 1u;
            frac = 0.0;
            break;
        }
"#;

const MAGNET_BODY: &str = r#"
        if (dot(z, z) > P.esc.x) {
            fin = 1u;
            frac = smooth_frac(log(dot(z, z)));
            break;
        }
        let zm1 = z - vec2<f32>(1.0, 0.0);
        if (dot(zm1, zm1) < 1e-6) {
            fin = 3u;
            frac = 0.0;
            root = 0u;
            break;
        }
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        STEP
        n = n + 1u;
        it = it + 1u;
"#;

const LYAP_BODY: &str = r#"
        if (kk < 50u) {
            let r0 = select(px.x, px.y, seq_is_b(kk));
            a.x = r0 * a.x * (1.0 - a.x);
            kk = kk + 1u;
            it = it + 1u;
            continue;
        }
        let j = kk - 50u;
        if (j >= maxit) {
            fin = 4u;
            lam = a.y / f32(maxit);
            break;
        }
        let r = select(px.x, px.y, seq_is_b(j));
        a.x = r * a.x * (1.0 - a.x);
        a.y = a.y + log(max(abs(r * (1.0 - 2.0 * a.x)), 1e-30));
        kk = kk + 1u;
        it = it + 1u;
        if (!is_finite(a.x) || abs(a.x) > 1e10) {
            fin = 4u;
            lam = 10.0;
            break;
        }
"#;

/// P4-C4: Hilfen der Formel-Labor-Formeln im Standard-Weg (f32): Startpunkt des Pol-Mandelbrots
/// (Newton für `2z(z − p)² − ε` ab `p + √(ε/(2p))`, wie `fz_core::render::standard_labor`),
/// reelle Potenz (ganzzahlig über Produkte), Fahrplan und Newton-Schritt des Newton-Hybrids.
const C4_STD_HELPERS: &str = r#"
fn c4_csqrt(a: vec2<f32>) -> vec2<f32> {
    let r = length(a);
    let x = sqrt(max(0.5 * (r + a.x), 0.0));
    let y = sqrt(max(0.5 * (r - a.x), 0.0));
    return vec2<f32>(x, select(y, -y, a.y < 0.0));
}
fn c4_pole_start() -> vec2<f32> {
    let eps = P.prm.x;
    let p = vec2<f32>(P.prm.y, P.prm.z);
    var z = vec2<f32>(pow(abs(0.5 * eps), 1.0 / 3.0), 0.0);
    if (dot(p, p) > 1e-12) {
        z = p + c4_csqrt(cdiv(vec2<f32>(eps, 0.0), 2.0 * p));
    }
    for (var k = 0; k < 40; k = k + 1) {
        let w = z - p;
        let h = 2.0 * cmul(z, csqr(w)) - vec2<f32>(eps, 0.0);
        let dh = 2.0 * cmul(w, 3.0 * z - p);
        if (dot(dh, dh) == 0.0) {
            break;
        }
        z = z - cdiv(h, dh);
    }
    return z;
}
fn c4_powr(g: vec2<f32>, b: f32) -> vec2<f32> {
    if (b == round(b) && b >= 1.0 && b <= 64.0) {
        var r = g;
        for (var k = 1; k < i32(b); k = k + 1) {
            r = cmul(r, g);
        }
        return r;
    }
    if (g.x == 0.0 && g.y == 0.0) {
        return vec2<f32>(0.0);
    }
    return cexp(b * clog(g));
}
fn c4_hyb_is_b(n: u32) -> bool {
    let s = i32(round(P.prm.y));
    if (s == 1) {
        return (n % 3u) != 0u;
    }
    if (s == 2) {
        return (n % 3u) == 2u;
    }
    return (n % 2u) == 1u;
}
fn c4_newton(z: vec2<f32>) -> vec2<f32> {
    let m = clamp(i32(round(P.prm.x)), 3, 5);
    let iz = cdiv(vec2<f32>(1.0, 0.0), z);
    var q = iz;
    for (var k = 2; k < m; k = k + 1) {
        q = cmul(q, iz);
    }
    let mf = f32(m);
    return z * ((mf - 1.0) / mf) + q * (1.0 / mf);
}
"#;

fn roots_expr(roots: &[(f64, f64)]) -> String {
    let mut v: Vec<String> = roots.iter().map(|&(x, y)| format!("vec2<f32>({}, {})", ir::f32_lit(x), ir::f32_lit(y))).collect();
    while v.len() < 8 {
        v.push("vec2<f32>(0.0, 0.0)".into());
    }
    format!("nearest_root(z, array<vec2<f32>, 8>({}), {}u)", v.join(", "), roots.len())
}

fn conv(step: &str, root: String, lim2: &str) -> String {
    CONV_BODY.replace("STEP", step).replace("ROOT", &root).replace("LIM2", lim2)
}

fn esc(step: &str, test: &str, frac: &str, destep: &str) -> String {
    ESC_BODY.replace("ESC", test).replace("FRAC", frac).replace("DESTEP", destep).replace("STEP", step)
}

const SMOOTH: &str = "smooth_frac(log(dot(z, z)))";
const NORM_ESC: &str = "dot(z, z) > P.esc.x";

fn standard_code(f: FormulaId, julia: bool, de: bool) -> Option<StdCode> {
    use FormulaId as F;
    let info = f.info();
    let julia = julia && info.julia_capable;
    // Parameter c und Startwerte (z, Zusatzregister a)
    let setup_std = |z0: &str, a0: &str| -> String {
        if julia {
            format!("c = P.jc.xy;\n    if (fresh) {{ z = px; a = {a0}; dz = vec2<f32>(0.0); }}")
        } else {
            format!("c = px;\n    if (fresh) {{ z = {z0}; a = {a0}; dz = vec2<f32>(0.0); }}")
        }
    };
    let zero = "vec2<f32>(0.0)";
    let mut helpers = String::new();
    let (setup, body) = match f {
        _ if info.path == fz_core::ComputePath::Deep => {
            helpers = ir::delta_fn(f, Mode::Plain, true, "delta")?;
            let destep = match (de && !julia, ir::de_degree(f)) {
                (true, Some(d)) => {
                    let mut zp = "z".to_string();
                    for _ in 2..d {
                        zp = format!("cmul({zp}, z)");
                    }
                    format!("if (de_on) {{ dz = {}.0 * cmul({zp}, dz) + vec2<f32>(1.0, 0.0); }}", d)
                }
                (true, None) => return None,
                _ => String::new(),
            };
            // P4-C4: Drehwinkel φ (`params[0]`, Grad) der Betrags-/Tricorn-Formeln; φ = 0 rechnet
            // genau den bisherigen Ausdruck
            let step = if fz_core::rotfold::formula_has_rotation(f) {
                "if (P.prm.x == 0.0) {
            z = delta(0.0, 0.0, z.x, z.y, c.x, c.y);
        } else {
            let rr = radians(P.prm.x);
            z = cmul(vec2<f32>(cos(rr), sin(rr)), delta(0.0, 0.0, z.x, z.y, 0.0, 0.0)) + c;
        }"
            } else {
                "z = delta(0.0, 0.0, z.x, z.y, c.x, c.y);"
            };
            (setup_std(zero, zero), esc(step, NORM_ESC, SMOOTH, &destep))
        }
        F::Newton3 | F::Newton4 | F::Newton5 | F::NewtonCycle | F::Newton8 | F::NewtonSin | F::Halley3 => {
            let s3 = 3f64.sqrt() / 2.0;
            let (step, roots): (&str, String) = match f {
                F::Newton3 => (
                    // (2z³ + 1)/(3z²) = (2/3)z + 1/(3z²), ohne Überlauf
                    "if (dot(z, z) == 0.0) { fin = 2u; break; }\n        let iz = cdiv(vec2<f32>(1.0, 0.0), z);\n        let zn = (2.0 / 3.0) * z + cmul(iz, iz) / 3.0;",
                    roots_expr(&[(1.0, 0.0), (-0.5, s3), (-0.5, -s3)]),
                ),
                F::Newton4 => (
                    // z − (z⁴ − 1)/(4z³) = (3/4)z + 1/(4z³), ohne Überlauf
                    "if (dot(z, z) == 0.0) { fin = 2u; break; }\n        let iz = cdiv(vec2<f32>(1.0, 0.0), z);\n        let zn = 0.75 * z + 0.25 * cmul(csqr(iz), iz);",
                    roots_expr(&[(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]),
                ),
                F::Newton5 => (
                    // z − (z⁵ − 1)/(5z⁴) = (4/5)z + 1/(5z⁴), ohne Überlauf
                    "if (dot(z, z) == 0.0) { fin = 2u; break; }\n        let iz = cdiv(vec2<f32>(1.0, 0.0), z);\n        let zn = 0.8 * z + 0.2 * csqr(csqr(iz));",
                    roots_expr(
                        &(0..5)
                            .map(|k| {
                                let t = 2.0 * std::f64::consts::PI * k as f64 / 5.0;
                                (t.cos(), t.sin())
                            })
                            .collect::<Vec<_>>(),
                    ),
                ),
                F::NewtonCycle => (
                    "let z2 = csqr(z);\n        let den = 3.0 * z2 - vec2<f32>(2.0, 0.0);\n        if (dot(den, den) == 0.0) { fin = 2u; break; }\n        let zn = z - cdiv(cmul(z2, z) - 2.0 * z + vec2<f32>(2.0, 0.0), den);",
                    roots_expr(&[
                        (-1.769292354238631, 0.0),
                        (0.884646177119316, 0.589742805022206),
                        (0.884646177119316, -0.589742805022206),
                    ]),
                ),
                F::Newton8 => (
                    // p/p' mit p = z⁸ + 15z⁴ − 16, p' = 8z⁷ + 60z³; für |z| ≥ 1 mit w = 1/z⁴ als
                    // z·(1 + 15w − 16w²)/(8 + 60w) (gleiche Mathematik, ohne Überlauf in f32)
                    "var zn: vec2<f32>;\n        if (dot(z, z) >= 1.0) {\n            let iz = cdiv(vec2<f32>(1.0, 0.0), z);\n            let w = csqr(csqr(iz));\n            let den = vec2<f32>(8.0, 0.0) + 60.0 * w;\n            if (dot(den, den) == 0.0) { fin = 2u; break; }\n            zn = z - cmul(z, cdiv(vec2<f32>(1.0, 0.0) + 15.0 * w - 16.0 * csqr(w), den));\n        } else {\n            let z2 = csqr(z);\n            let z3 = cmul(z2, z);\n            let z4 = csqr(z2);\n            let pz = csqr(z4) + 15.0 * z4 - vec2<f32>(16.0, 0.0);\n            let den = 8.0 * cmul(z4, z3) + 60.0 * z3;\n            if (dot(den, den) == 0.0) { fin = 2u; break; }\n            zn = z - cdiv(pz, den);\n        }",
                    {
                        let r = std::f64::consts::SQRT_2;
                        roots_expr(&[(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (r, r), (-r, r), (-r, -r), (r, -r)])
                    },
                ),
                F::NewtonSin => (
                    // tan z = (sin 2x + i sinh 2y)/(cos 2x + cosh 2y); für |y| > 20 gleich ±i (ohne Überlauf)
                    "var tz: vec2<f32>;\n        if (abs(z.y) > 20.0) {\n            tz = vec2<f32>(0.0, sign(z.y));\n        } else {\n            let den = cos(2.0 * z.x) + cosh(2.0 * z.y);\n            if (den == 0.0) { fin = 2u; break; }\n            tz = vec2<f32>(sin(2.0 * z.x), sinh(2.0 * z.y)) / den;\n        }\n        let zn = z - tz;",
                    "u32(((i32(round(z.x / PI)) % 8) + 8) % 8)".to_string(),
                ),
                _ => (
                    // Halley z³ − 1: z' = z·(z³ + 2)/(2z³ + 1)
                    "let z3 = cmul(csqr(z), z);\n        let den = 2.0 * z3 + vec2<f32>(1.0, 0.0);\n        if (dot(den, den) == 0.0) { fin = 2u; break; }\n        let zn = cdiv(cmul(z, z3 + vec2<f32>(2.0, 0.0)), den);",
                    roots_expr(&[(1.0, 0.0), (-0.5, s3), (-0.5, -s3)]),
                ),
            };
            ("if (fresh) { z = px; }".to_string(), conv(step, roots, "1e20"))
        }
        F::Nova => {
            let setup = if julia {
                "c = P.jc.xy;\n    if (fresh) { z = px; }".to_string()
            } else {
                "c = px;\n    if (fresh) { z = vec2<f32>(1.0, 0.0); }".to_string()
            };
            // z − R(z³ − 1)/(3z²) + c = z − R(z/3 − 1/(3z²)) + c, ohne Überlauf
            let step = "if (dot(z, z) == 0.0) { fin = 2u; break; }\n        let iz = cdiv(vec2<f32>(1.0, 0.0), z);\n        let zn = z - cmul(vec2<f32>(P.prm.x, P.prm.y), (z - cmul(iz, iz)) / 3.0) + c;";
            (setup, conv(step, "0u".into(), "1e12"))
        }
        F::Magnet1 | F::Magnet2 => {
            let step = if f == F::Magnet1 {
                "let num = csqr(z) + c - vec2<f32>(1.0, 0.0);\n        let den = 2.0 * z + c - vec2<f32>(2.0, 0.0);\n        if (dot(den, den) == 0.0) { fin = 2u; break; }\n        z = csqr(cdiv(num, den));"
            } else {
                "let c1 = c - vec2<f32>(1.0, 0.0);\n        let c2 = c - vec2<f32>(2.0, 0.0);\n        let c12 = cmul(c1, c2);\n        let num = cmul(csqr(z), z) + 3.0 * cmul(c1, z) + c12;\n        let den = 3.0 * csqr(z) + 3.0 * cmul(c2, z) + c12 + vec2<f32>(1.0, 0.0);\n        if (dot(den, den) == 0.0) { fin = 2u; break; }\n        z = csqr(cdiv(num, den));"
            };
            (setup_std(zero, zero), MAGNET_BODY.replace("STEP", step))
        }
        F::Phoenix => (
            setup_std(zero, zero),
            esc("let zn = csqr(z) + c + cmul(vec2<f32>(P.prm.x, P.prm.y), a);\n        a = z;\n        z = zn;", NORM_ESC, SMOOTH, ""),
        ),
        F::Lambda => (
            setup_std("vec2<f32>(0.5, 0.0)", zero),
            esc("z = cmul(c, cmul(z, vec2<f32>(1.0, 0.0) - z));", NORM_ESC, SMOOTH, ""),
        ),
        F::Sine => (setup_std("vec2<f32>(PI * 0.5, 0.0)", zero), esc("z = cmul(c, csin(z));", "abs(z.y) > 50.0", "0.0", "")),
        F::Exp => (setup_std(zero, zero), esc("z = cmul(c, cexp(z));", "z.x > 50.0", "0.0", "")),
        F::Cosh => (setup_std(zero, zero), esc("z = ccosh(z) + c;", "abs(z.x) > 50.0", "0.0", "")),
        F::Tetration => (
            "c = px;\n    let lc = clog(c);\n    if (dot(c, c) == 0.0) { fin = 2u; }\n    if (fresh) { z = vec2<f32>(1.0, 0.0); }".to_string(),
            esc("z = cexp(cmul(z, lc));", "dot(z, z) > 1e20 || cmul(z, lc).x > 50.0", "0.0", ""),
        ),
        F::Manowar => (
            setup_std(zero, zero),
            esc("let zn = csqr(z) + a + c;\n        a = z;\n        z = zn;", NORM_ESC, SMOOTH, ""),
        ),
        F::Spider => (
            "if (fresh) { z = vec2<f32>(0.0); a = px; }".to_string(),
            esc("z = csqr(z) + a;\n        a = 0.5 * a + z;", NORM_ESC, SMOOTH, ""),
        ),
        F::Glynn => (
            "c = P.jc.xy;\n    if (fresh) { z = px; }".to_string(),
            esc(
                "if (dot(z, z) == 0.0) { z = c; } else { z = cexp(P.prm.x * clog(z)) + c; }",
                NORM_ESC,
                SMOOTH,
                "",
            ),
        ),
        F::Collatz => (
            "if (fresh) { z = px; }".to_string(),
            esc(
                "z = 0.25 * (vec2<f32>(2.0, 0.0) + 7.0 * z - cmul(vec2<f32>(2.0, 0.0) + 5.0 * z, ccos(PI * z)));",
                "abs(z.y) > 20.0 || dot(z, z) > 1e8",
                "0.0",
                "",
            ),
        ),
        F::Barnsley1 | F::Barnsley2 | F::Barnsley3 => {
            let step = match f {
                F::Barnsley1 => {
                    "if (z.x >= 0.0) { z = cmul(z - vec2<f32>(1.0, 0.0), c); } else { z = cmul(z + vec2<f32>(1.0, 0.0), c); }"
                }
                F::Barnsley2 => {
                    "if (z.x * c.y + c.x * z.y >= 0.0) { z = cmul(z - vec2<f32>(1.0, 0.0), c); } else { z = cmul(z + vec2<f32>(1.0, 0.0), c); }"
                }
                _ => "let zx = z.x;\n        var zn = csqr(z) - vec2<f32>(1.0, 0.0);\n        if (zx <= 0.0) { zn = zn + c * zx; }\n        z = zn;",
            };
            let setup = if julia {
                "c = P.jc.xy;\n    if (fresh) { z = px; }".to_string()
            } else {
                "c = px;\n    if (fresh) { z = px; }".to_string()
            };
            (setup, esc(step, NORM_ESC, SMOOTH, ""))
        }
        F::Sierpinski => (
            "if (fresh) { z = px; }".to_string(),
            esc(
                "if (z.y > 0.5) { z = vec2<f32>(2.0 * z.x, 2.0 * z.y - 1.0); } else if (z.x > 0.5) { z = vec2<f32>(2.0 * z.x - 1.0, 2.0 * z.y); } else { z = 2.0 * z; }",
                NORM_ESC,
                "0.0",
                "",
            ),
        ),
        F::Lyapunov => ("if (fresh) { a = vec2<f32>(0.5, 0.0); }".to_string(), LYAP_BODY.to_string()),
        F::InverseMandelbrot => (
            "if (dot(px, px) == 0.0) { fin = 1u; frac = 0.0; n = 0u; } else { c = cdiv(vec2<f32>(1.0, 0.0), px); }\n    if (fresh) { z = vec2<f32>(0.0); }".to_string(),
            esc("z = csqr(z) + c;", NORM_ESC, SMOOTH, ""),
        ),
        // P4-C3: Fibonacci-Formeln, a = z_{n−1}; Start (z₀, z₋₁) = (params[0], params[1]) reell,
        // Julia: beide Register = Pixel
        F::FibonacciMandelbrot | F::FibonacciCeltic => {
            let setup = if julia {
                "c = P.jc.xy;\n    if (fresh) { z = px; a = px; dz = vec2<f32>(0.0); }".to_string()
            } else {
                "c = px;\n    if (fresh) { z = vec2<f32>(P.prm.x, 0.0); a = vec2<f32>(P.prm.y, 0.0); dz = vec2<f32>(0.0); }".to_string()
            };
            let step = if f == F::FibonacciCeltic {
                "var pr = cmul(z, a);\n        pr.x = abs(pr.x);\n        a = z;\n        z = pr + c;"
            } else {
                "let pr = cmul(z, a);\n        a = z;\n        z = pr + c;"
            };
            (setup, esc(step, NORM_ESC, SMOOTH, ""))
        }
        // P4-C4: Formel-Labor (Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, Twist); Hilfen in
        // `C4_STD_HELPERS`, Glättungsgrad aus `FormulaId::effective_degree` (`job.rs`)
        F::PoleMandelbrot => {
            helpers = C4_STD_HELPERS.to_string();
            let setup = if julia {
                "c = P.jc.xy;\n    if (fresh) { z = px; }".to_string()
            } else {
                "c = px;\n    if (fresh) { z = c4_pole_start(); }".to_string()
            };
            (setup, esc("z = csqr(z) + c + cdiv(vec2<f32>(P.prm.x, 0.0), z - vec2<f32>(P.prm.y, P.prm.z));", "!(dot(z, z) <= P.esc.x)", SMOOTH, ""))
        }
        F::MagnetPower => {
            helpers = C4_STD_HELPERS.to_string();
            let setup = if julia { "c = P.jc.xy;\n    if (fresh) { z = px; }" } else { "c = px;\n    if (fresh) { z = vec2<f32>(0.0); }" };
            let step = "let den = 2.0 * z + c - vec2<f32>(2.0, 0.0);\n        if (den.x == 0.0 && den.y == 0.0) { fin = 2u; break; }\n        z = c4_powr(cdiv(csqr(z) + c - vec2<f32>(1.0, 0.0), den), P.prm.x);";
            (setup.to_string(), MAGNET_BODY.replace("STEP", step))
        }
        F::NewtonHybrid => {
            helpers = C4_STD_HELPERS.to_string();
            let setup = if julia { "c = P.jc.xy;\n    if (fresh) { z = px; }" } else { "c = px;\n    if (fresh) { z = vec2<f32>(0.0); }" };
            let step = "if (c4_hyb_is_b(n)) {\n            if (z.x == 0.0 && z.y == 0.0) { fin = 1u; frac = 0.0; break; }\n            z = c4_newton(z);\n        } else {\n            z = csqr(z) + c;\n        }";
            (setup.to_string(), esc(step, "!(dot(z, z) <= P.esc.x)", SMOOTH, ""))
        }
        F::TwistMandelbrot => {
            let setup = if julia { "c = P.jc.xy;\n    if (fresh) { z = px; }" } else { "c = px;\n    if (fresh) { z = vec2<f32>(0.0); }" };
            let step = "let q = dot(z, z);\n        let ph = select(P.prm.x * q, P.prm.x / (1.0 + q), P.prm.y >= 0.5);\n        z = cmul(csqr(z), vec2<f32>(cos(ph), sin(ph))) + c;";
            (setup.to_string(), esc(step, NORM_ESC, SMOOTH, ""))
        }
        _ => return None,
    };
    Some(StdCode { helpers, setup, body })
}

fn standard_source(f: FormulaId, julia: bool, de: bool, use_fma: bool) -> Option<String> {
    let info = f.info();
    if julia && !info.julia_capable {
        return None;
    }
    if de && (julia || ir::de_degree(f).is_none()) {
        return None;
    }
    let code = standard_code(f, julia, de)?;
    let mut s = String::with_capacity(24 * 1024);
    s.push_str(COMMON);
    s.push_str(&arith(use_fma));
    let body = STANDARD.replace("//@HELPERS", &code.helpers).replace("//@SETUP", &code.setup).replace("//@BODY", &code.body);
    s.push_str(&body);
    Some(s)
}

/// Alle existierenden Kernel-Schlüssel (für Tests und das Vorkompilieren).
pub fn all_keys() -> Vec<KernelKey> {
    let mut v = Vec::new();
    for f in FormulaId::all() {
        let info = f.info();
        if info.path == fz_core::ComputePath::Deep {
            for ty in NumType::ALL {
                if ty.has_bla() && !info.bla {
                    continue;
                }
                v.push(KernelKey::Deep { formula: f, ty, de: false, map: GpuMap::Param });
                if ir::de_degree(f).is_some() {
                    v.push(KernelKey::Deep { formula: f, ty, de: true, map: GpuMap::Param });
                }
                v.push(KernelKey::Deep { formula: f, ty, de: false, map: GpuMap::Julia });
                if f == FormulaId::Mandelbrot {
                    for map in [GpuMap::Inverse, GpuMap::Lambda, GpuMap::LambdaJulia] {
                        v.push(KernelKey::Deep { formula: f, ty, de: false, map });
                    }
                }
                // P5: Innenerkennung (Parameterebene, Julia-Modus; Mandelbrot auch mit DE)
                let fx = DeepFx { interior: true, stripe: false };
                v.push(KernelKey::DeepFx { formula: f, ty, de: false, map: GpuMap::Param, fx });
                v.push(KernelKey::DeepFx { formula: f, ty, de: false, map: GpuMap::Julia, fx });
                if f == FormulaId::Mandelbrot {
                    v.push(KernelKey::DeepFx { formula: f, ty, de: true, map: GpuMap::Param, fx });
                }
                // P5 §5: Stripe (Parameterebene; Mandelbrot auch mit Innenerkennung und im Julia-Modus)
                let sx = DeepFx { interior: false, stripe: true };
                v.push(KernelKey::DeepFx { formula: f, ty, de: false, map: GpuMap::Param, fx: sx });
                if f == FormulaId::Mandelbrot {
                    v.push(KernelKey::DeepFx { formula: f, ty, de: false, map: GpuMap::Param, fx: DeepFx { interior: true, stripe: true } });
                    v.push(KernelKey::DeepFx { formula: f, ty, de: false, map: GpuMap::Julia, fx: sx });
                }
            }
        }
        if crate::generic::supported(f) {
            v.extend(crate::generic::keys().into_iter().filter(|k| matches!(k, KernelKey::Deep { formula, .. } if *formula == f)));
        }
        v.push(KernelKey::Standard { formula: f, julia: false, de: false });
        if info.julia_capable {
            v.push(KernelKey::Standard { formula: f, julia: true, de: false });
        }
        if ir::de_degree(f).is_some() {
            v.push(KernelKey::Standard { formula: f, julia: false, de: true });
        }
    }
    v
}
