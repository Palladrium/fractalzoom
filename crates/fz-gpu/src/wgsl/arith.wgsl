// ---------------------------------------------------------------------------------------------
// Zahlentypen für die Deep-Kernel (siehe docs/herleitung/gpu-zahlentypen.md).
//
//   f32  : einfaches f32 (in skalierten Kerneln: Wert = v · 2^(Grad·ep))
//   DF   : double-float als vec2<f32> (x = hi, y = lo), ~48 Bit, ohne Exponent
//   RF   : reelles floatexp (f32-Mantisse + i32-Exponent)
//   RD   : reelles double-float + i32-Exponent
//   CF   : komplexes floatexp, gemeinsamer Exponent (BLA-Sprünge, Distanzschätzung)
//   CD   : komplexes double-float + gemeinsamer Exponent (BLA-Sprünge im dfexp-Kernel)
//
// Normalisiert: |Mantisse| (bzw. max der beiden Komponenten, bzw. hi-Teil) in [0.5, 1) oder
// Mantisse 0 mit Exponent ZE. ONE = 1.0 aus dem Uniform-Puffer schützt die fehlerfreien
// Transformationen vor algebraischer Vereinfachung durch den Shader-Compiler (ADR 002).
// ---------------------------------------------------------------------------------------------

const ZE: i32 = -268435456; // Exponent der Null (ZE + ZE und ZE + e laufen nicht über)
const USE_FMA: bool = USE_FMA_VALUE;

// ---- f32 -------------------------------------------------------------------------------------

fn diffabs_f(a0: f32, a: f32) -> f32 {
    // |A + a| − |A| ohne Auslöschung (formeln.md 2.1)
    let s = a0 + a;
    if (a0 >= 0.0) {
        return select(-(2.0 * a0 + a), a, s >= 0.0);
    }
    return select(-a, 2.0 * a0 + a, s > 0.0);
}

// ---- DF (double-float ohne Exponent) ---------------------------------------------------------

fn two_sum(a: f32, b: f32) -> vec2<f32> {
    let s = a + b;
    let bb = s * ONE - a;
    let e = (a - (s - bb)) + (b - bb);
    return vec2<f32>(s, e);
}

// |a| >= |b|
fn quick_two_sum(a: f32, b: f32) -> vec2<f32> {
    let s = a + b;
    let e = b - (s * ONE - a);
    return vec2<f32>(s, e);
}

fn split_f(a: f32) -> vec2<f32> {
    let c = 4097.0 * a;
    let h = c * ONE - (c - a * ONE);
    return vec2<f32>(h, a - h * ONE);
}

fn two_prod(a: f32, b: f32) -> vec2<f32> {
    let p = a * b;
    var e: f32;
    if (USE_FMA) {
        e = fma(a, b, -p);
    } else {
        let sa = split_f(a);
        let sb = split_f(b);
        e = ((sa.x * sb.x - p) + sa.x * sb.y + sa.y * sb.x) + sa.y * sb.y;
    }
    return vec2<f32>(p, e);
}

fn df_add(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let s = two_sum(a.x, b.x);
    let t = two_sum(a.y, b.y);
    let u = quick_two_sum(s.x, s.y + t.x);
    return quick_two_sum(u.x, u.y + t.y);
}

fn df_sub(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return df_add(a, -b);
}

fn df_mul(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let p = two_prod(a.x, b.x);
    let e = p.y + (a.x * b.y + a.y * b.x);
    return quick_two_sum(p.x, e);
}

// Produkt mit einer kleinen ganzen Konstante (exakt dargestellt)
fn df_mulk(a: vec2<f32>, k: f32) -> vec2<f32> {
    let p = two_prod(a.x, k);
    return quick_two_sum(p.x, p.y + a.y * k);
}

fn df_abs(a: vec2<f32>) -> vec2<f32> {
    return select(a, -a, a.x < 0.0);
}

fn diffabs_d(a0: vec2<f32>, a: vec2<f32>) -> vec2<f32> {
    let s = df_add(a0, a);
    let t = df_add(a0 * 2.0, a);
    if (a0.x >= 0.0) {
        return select(-t, a, s.x >= 0.0);
    }
    return select(-a, t, s.x > 0.0);
}

// ---- RF (reelles floatexp, f32) --------------------------------------------------------------

struct RF {
    m: f32,
    e: i32,
}

fn rf_norm(m: f32, e: i32) -> RF {
    let ok = m != 0.0;
    let be = exp_of(m);
    return RF(select(0.0, m * p2n(clamp(be, -127, 126)), ok), select(ZE, e + be, ok));
}

fn rf_add(a: RF, b: RF) -> RF {
    // Beide Summanden auf den größeren Exponenten skalieren (einer der Faktoren ist 1). Bewusst ohne
    // Vertauschen per select-Paar und ohne abs() auf Ganzzahlen: FXC (DX12) erzeugt daraus mit
    // negierten Eingaben ungültigen Bytecode (swapc mit Negation, Messung K10).
    let eh = max(a.e, b.e);
    return rf_norm(a.m * p2n(min(eh - a.e, 126)) + b.m * p2n(min(eh - b.e, 126)), eh);
}

fn rf_neg(a: RF) -> RF {
    return RF(-a.m, a.e);
}

fn rf_sub(a: RF, b: RF) -> RF {
    return rf_add(a, rf_neg(b));
}

fn rf_mul(a: RF, b: RF) -> RF {
    return rf_norm(a.m * b.m, a.e + b.e);
}

fn rf_mulk(a: RF, k: f32) -> RF {
    return rf_norm(a.m * k, a.e);
}

fn rf_abs(a: RF) -> RF {
    return RF(abs(a.m), a.e);
}

fn rf_c(k: f32) -> RF {
    return rf_norm(k, 0);
}

fn rf_diffabs(a0: RF, a: RF) -> RF {
    let s = rf_add(a0, a);
    let t = rf_add(RF(a0.m, a0.e + 1), a);
    if (a0.m >= 0.0) {
        if (s.m >= 0.0) {
            return a;
        }
        return rf_neg(t);
    }
    if (s.m > 0.0) {
        return t;
    }
    return rf_neg(a);
}

// ---- RD (reelles double-float + Exponent) ----------------------------------------------------

struct RD {
    v: vec2<f32>,
    e: i32,
}

fn rd_norm(v: vec2<f32>, e: i32) -> RD {
    let ok = v.x != 0.0;
    let be = exp_of(v.x);
    return RD(select(vec2<f32>(0.0), v * p2n(clamp(be, -127, 126)), ok), select(ZE, e + be, ok));
}

fn rd_add(a: RD, b: RD) -> RD {
    let eh = max(a.e, b.e);
    return rd_norm(df_add(a.v * p2n(min(eh - a.e, 126)), b.v * p2n(min(eh - b.e, 126))), eh);
}

fn rd_neg(a: RD) -> RD {
    return RD(-a.v, a.e);
}

fn rd_sub(a: RD, b: RD) -> RD {
    return rd_add(a, rd_neg(b));
}

fn rd_mul(a: RD, b: RD) -> RD {
    return rd_norm(df_mul(a.v, b.v), a.e + b.e);
}

fn rd_mulk(a: RD, k: f32) -> RD {
    return rd_norm(df_mulk(a.v, k), a.e);
}

fn rd_abs(a: RD) -> RD {
    return RD(df_abs(a.v), a.e);
}

fn rd_c(k: f32) -> RD {
    return rd_norm(vec2<f32>(k, 0.0), 0);
}

fn rd_diffabs(a0: RD, a: RD) -> RD {
    let s = rd_add(a0, a);
    let t = rd_add(RD(a0.v, a0.e + 1), a);
    if (a0.v.x >= 0.0) {
        if (s.v.x >= 0.0) {
            return a;
        }
        return rd_neg(t);
    }
    if (s.v.x > 0.0) {
        return t;
    }
    return rd_neg(a);
}

// ---- CF (komplexes floatexp, gemeinsamer Exponent) -------------------------------------------

struct CF {
    m: vec2<f32>,
    e: i32,
}

fn cf_norm(m: vec2<f32>, e: i32) -> CF {
    let mx = max(abs(m.x), abs(m.y));
    let ok = mx != 0.0;
    let be = exp_of(mx);
    return CF(select(vec2<f32>(0.0), m * p2n(clamp(be, -127, 126)), ok), select(ZE, e + be, ok));
}

fn cf_add(a: CF, b: CF) -> CF {
    let eh = max(a.e, b.e);
    return cf_norm(a.m * p2n(min(eh - a.e, 126)) + b.m * p2n(min(eh - b.e, 126)), eh);
}

fn cf_mul(a: CF, b: CF) -> CF {
    let r = vec2<f32>(a.m.x * b.m.x - a.m.y * b.m.y, a.m.x * b.m.y + a.m.y * b.m.x);
    return cf_norm(r, a.e + b.e);
}

fn cf_mulk(a: CF, k: f32) -> CF {
    return cf_norm(a.m * k, a.e);
}

// log2 |a|² (−1e30 für 0)
fn cf_log2_norm(a: CF) -> f32 {
    let q = dot(a.m, a.m);
    if (q == 0.0) {
        return -1e30;
    }
    return log2(q) + f32(2 * a.e);
}

fn cf_from_rf(x: RF, y: RF) -> CF {
    let e = max(x.e, y.e);
    return cf_norm(vec2<f32>(x.m * p2(max(x.e - e, -126)), y.m * p2(max(y.e - e, -126))), e);
}

// ---- CD (komplexes double-float + gemeinsamer Exponent) --------------------------------------

struct CD {
    x: vec2<f32>,
    y: vec2<f32>,
    e: i32,
}

fn cd_norm(x: vec2<f32>, y: vec2<f32>, e: i32) -> CD {
    let mx = max(abs(x.x), abs(y.x));
    let ok = mx != 0.0;
    let be = exp_of(mx);
    let s = p2n(clamp(be, -127, 126));
    return CD(select(vec2<f32>(0.0), x * s, ok), select(vec2<f32>(0.0), y * s, ok), select(ZE, e + be, ok));
}

fn cd_add(a: CD, b: CD) -> CD {
    let eh = max(a.e, b.e);
    let sa = p2n(min(eh - a.e, 126));
    let sb = p2n(min(eh - b.e, 126));
    return cd_norm(df_add(a.x * sa, b.x * sb), df_add(a.y * sa, b.y * sb), eh);
}

fn cd_mul(a: CD, b: CD) -> CD {
    let re = df_sub(df_mul(a.x, b.x), df_mul(a.y, b.y));
    let im = df_add(df_mul(a.x, b.y), df_mul(a.y, b.x));
    return cd_norm(re, im, a.e + b.e);
}

// ---- Division (Parametertransformation Kehrwert-Mandelbrot, ADR 005) --------------------------

fn cf_neg(a: CF) -> CF {
    return CF(-a.m, a.e);
}

// a / b, b ≠ 0 normiert (max |m| in [0.5, 1), also |m|² in [0.25, 2)): a·conj(b) / |b|²
fn cf_div(a: CF, b: CF) -> CF {
    let q = dot(b.m, b.m);
    let r = vec2<f32>(a.m.x * b.m.x + a.m.y * b.m.y, a.m.y * b.m.x - a.m.x * b.m.y) / q;
    return cf_norm(r, a.e - b.e);
}

// double-float a / b (b.x ≠ 0): Quotient der hi-Teile, zwei Korrekturschritte gegen die
// Divisionsgenauigkeit von WGSL (2,5 ULP). Die Teilquotienten laufen über ONE: Sonst vereinfacht der
// NVIDIA-Compiler b·(a/b) zu a, und der Rest r = a − b·q verliert genau den Rundungsfehler, den die
// Korrektur ausgleichen soll (gemessen: nur 2^-24 statt 2^-44 relativ, t_julia.rs).
fn df_div(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let q1 = (a.x / b.x) * ONE;
    let r1 = df_sub(a, df_mul(b, vec2<f32>(q1, 0.0)));
    let q2 = (r1.x / b.x) * ONE;
    let r2 = df_sub(r1, df_mul(b, vec2<f32>(q2, 0.0)));
    let q3 = (r2.x / b.x) * ONE;
    return df_add(quick_two_sum(q1, q2), vec2<f32>(q3, 0.0));
}

fn cd_neg(a: CD) -> CD {
    return CD(-a.x, -a.y, a.e);
}

// a / b, b ≠ 0 normiert: a·conj(b) / |b|² in double-float
fn cd_div(a: CD, b: CD) -> CD {
    let q = df_add(df_mul(b.x, b.x), df_mul(b.y, b.y));
    let re = df_add(df_mul(a.x, b.x), df_mul(a.y, b.y));
    let im = df_sub(df_mul(a.y, b.x), df_mul(a.x, b.y));
    return cd_norm(df_div(re, q), df_div(im, q), a.e - b.e);
}
