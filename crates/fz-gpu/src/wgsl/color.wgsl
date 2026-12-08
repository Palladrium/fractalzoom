// ---------------------------------------------------------------------------------------------
// Färbung nach docs/spec/faerbung.md, Gegenstück zu fz_color::colorize (±1 je Kanal).
//
// Ablauf je Bild: stats_clear → stats_minmax (n_min, n_max über ESCAPED|CONVERGED) →
// [stats_hist → stats_cdf, nur Histogramm-Transfer] → colorize (schreibt die Speichertextur).
// Danach optional downsample (Supersampling, Mittelung in linearem Licht).
//
// Färbung V2 (faerbung.md §3, fz_color::shade): 3×3-Nachbarschaft → Gradient der glatten
// Iterationszahl; gefilterter Verlauf (Präfixsummen), Iterationsregeln, Relief, Leuchten,
// Nachbearbeitung. Jede Funktion entspricht der gleichnamigen in fz-color/src/shade.rs, mit
// denselben f32-Schritten in derselben Reihenfolge.
// ---------------------------------------------------------------------------------------------

struct RawPixel {
    n: u32,
    frac: f32,
    de: f32,
    flags: u32,
}

struct CParams {
    w: u32,
    h: u32,
    transfer: u32,   // 0 Linear, 1 Wurzel, 2 Log, 3 Histogramm
    flags: u32,      // Bit 0: grobe Vorschau für PENDING-Pixel (Block 4×4)
    density: f32,
    offset: f32,
    edge_width: f32,
    newton_shading: f32,
    interior: u32,   // sRGB gepackt (r | g<<8 | b<<16 | a<<24)
    factor: u32,     // downsample: Faktor
    n_rules: u32,
    opts: u32,       // fz_color::shade::OPT_*
    cyc_s_int: u32,
    cyc_s_frac: f32,
    cyc_c16: f32,
    cyc_c8: f32,
    cyc_inv_p: f32,
    relief_strength: f32,
    relief_height: f32,
    relief_expo: f32,
    light_x: f32,
    light_y: f32,
    light_z: f32,
    gloss: f32,
    half_x: f32,
    half_y: f32,
    half_z: f32,
    shininess: f32,
    metal: f32,
    glow_strength: f32,
    glow_inv_width: f32,
    glow_core: f32,
    exposure: f32,
    contrast: f32,
    saturation: f32,
    inv_gamma: f32,
    // P5 §5: Stripe (fz_color::shade::Consts)
    stripe_w: f32,
    stripe_density: f32,
    stripe_offset: f32,
    stripe_mode: u32,
    // Video (Färbung je Videobild): Ausschnitt, feste Statistik, Quantil-Abbildung.
    // colorize schreibt das Band [0, out_w) × [tyo, tyo + out_h) der Zieltextur aus den Rohpixeln
    // (ox, oy) + Texturposition; ohne Ausschnitt out = w × h, ox = oy = tyo = 0.
    out_w: u32,
    out_h: u32,
    ox: u32,
    oy: u32,
    tyo: u32,
    fixed_n_min: u32, // flags Bit 1: n_min und u_max fest vorgegeben (keine Statistik-Durchgänge)
    fixed_u_max: f32,
    map_n: u32,       // > 0: Quantil-Abbildung st.qmap mit map_n Punkten (fz-video „Gleichmäßig“)
    map_top: f32,     // Verlaufsposition oberhalb des letzten Quantils: frac(scale)
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

// Quantilpunkt k der Video-Abbildung: q_k = qi + qf (v-Wert); für den Abschnitt [q_{k−1}, q_k):
// base = frac((k − 1) · step · scale), kslope = step · scale / (q_k − q_{k−1}) (0 bei leerem Abschnitt).
struct QEntry {
    qi: u32,
    qf: f32,
    base: f32,
    kslope: f32,
}

struct Rule {
    kind: u32,
    a_int: u32,
    a_frac: f32,
    b_int: u32,
    b_frac: f32,
    every: u32,
    width: f32,
    half_soft: f32,
    opacity: f32,
    r: f32,
    g: f32,
    b: f32,
}

struct Stats {
    n_min: atomic<u32>,
    n_max: atomic<u32>,
    total: atomic<u32>,
    pad: u32,
    hist: array<atomic<u32>, 4096>,
    // Video: Quantil-Abbildung (fz_gpu::VideoTransfer) im eigenen, größeren Puffer des
    // VideoColorizer; im Puffer der Ansicht hat sie die Länge 0 und wird nie gelesen.
    qmap: array<QEntry>,
}

@group(0) @binding(0) var<uniform> C: CParams;
@group(0) @binding(1) var<storage, read> raw: array<RawPixel>;
@group(0) @binding(2) var<storage, read_write> st: Stats;
@group(0) @binding(3) var<storage, read_write> cdf: array<vec2<f32>, 4096>;
@group(0) @binding(4) var<storage, read> lut: array<u32, 1024>;
@group(0) @binding(5) var<storage, read> lin: array<f32, 256>;
@group(0) @binding(6) var outtex: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(7) var<storage, read> rules: array<Rule, 16>;
@group(0) @binding(8) var<storage, read> prefix: array<vec4<f32>, 1025>;
// P5 §5: Zusatzkanal (RawAux: stripe, extra) je Pixel; ohne Stripe ein Platzhalter
@group(0) @binding(9) var<storage, read> auxv: array<vec2<f32>>;

const FL_FIXED: u32 = 2u;

const OPT_STRIPE: u32 = 64u;
// fz_color::shade::{OPT_LYAP_CHAOS, LYAP_CHAOS_GAIN, LYAP_CHAOS_SHIFT, CONV_SCALE_N} (V2-QA)
const OPT_LYAP_CHAOS: u32 = 128u;
const LYAP_CHAOS_GAIN: f32 = 0.45;
const LYAP_CHAOS_SHIFT: f32 = 0.5;
const CONV_SCALE_N: f32 = 32.0;

const F_ESCAPED: u32 = 1u;
const F_INTERIOR: u32 = 2u;
const F_CONVERGED: u32 = 4u;
const F_DE_VALID: u32 = 8u;
const F_LYAPUNOV: u32 = 16u;
const F_PENDING: u32 = 64u;

const OPT_CYCLE: u32 = 1u;
const OPT_FILTER: u32 = 2u;
const OPT_RELIEF: u32 = 4u;
const OPT_GLOW: u32 = 8u;
const OPT_POST: u32 = 16u;

// fz_color::shade::DE_FROM_GRADIENT (= log2(e))
const DE_FROM_GRADIENT: f32 = 1.4426950408889634;

var<workgroup> partial: array<u32, 256>;

@compute @workgroup_size(256)
fn stats_clear(@builtin(local_invocation_index) li: u32) {
    for (var i = 0u; i < 16u; i = i + 1u) {
        atomicStore(&st.hist[li * 16u + i], 0u);
    }
    if (li == 0u) {
        atomicStore(&st.n_min, 0xffffffffu);
        atomicStore(&st.n_max, 0u);
        atomicStore(&st.total, 0u);
    }
}

fn pix_index(gid: vec3<u32>) -> u32 {
    return gid.y * C.w + gid.x;
}

@compute @workgroup_size(8, 8)
fn stats_minmax(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= C.w || gid.y >= C.h) {
        return;
    }
    let p = raw[pix_index(gid)];
    if ((p.flags & F_INTERIOR) == 0u && (p.flags & (F_ESCAPED | F_CONVERGED)) != 0u) {
        atomicMin(&st.n_min, p.n);
        atomicMax(&st.n_max, p.n);
    }
}

fn n_min() -> u32 {
    if ((C.flags & FL_FIXED) != 0u) {
        return C.fixed_n_min;
    }
    let v = atomicLoad(&st.n_min);
    return select(v, 0u, v == 0xffffffffu);
}

fn u_max() -> f32 {
    if ((C.flags & FL_FIXED) != 0u) {
        return C.fixed_u_max;
    }
    let mn = n_min();
    let mx = atomicLoad(&st.n_max);
    let vmax = f32(select(0u, mx - mn, mx > mn)) + 1.0;
    return max(log(1.0 + vmax), 1e-6);
}

fn value_v(p: RawPixel, mn: u32) -> f32 {
    return max(f32(select(0u, p.n - mn, p.n > mn)) + p.frac, 0.0);
}

@compute @workgroup_size(8, 8)
fn stats_hist(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= C.w || gid.y >= C.h) {
        return;
    }
    let p = raw[pix_index(gid)];
    if ((p.flags & F_ESCAPED) != 0u) {
        let v = value_v(p, n_min());
        let u = log(1.0 + v);
        let k = min(u32(u / u_max() * 4096.0), 4095u);
        atomicAdd(&st.hist[k], 1u);
        atomicAdd(&st.total, 1u);
    }
}

@compute @workgroup_size(256)
fn stats_cdf(@builtin(local_invocation_index) li: u32) {
    var s = 0u;
    for (var i = 0u; i < 16u; i = i + 1u) {
        s = s + atomicLoad(&st.hist[li * 16u + i]);
    }
    partial[li] = s;
    workgroupBarrier();
    if (li == 0u) {
        var acc = 0u;
        for (var i = 0u; i < 256u; i = i + 1u) {
            let v = partial[i];
            partial[i] = acc;
            acc = acc + v;
        }
    }
    workgroupBarrier();
    let total = atomicLoad(&st.total);
    var acc = partial[li];
    for (var i = 0u; i < 16u; i = i + 1u) {
        let k = li * 16u + i;
        let cnt = atomicLoad(&st.hist[k]);
        if (total > 0u) {
            cdf[k] = vec2<f32>(f32(acc) / f32(total), f32(cnt) / f32(total));
        } else {
            cdf[k] = vec2<f32>(0.0);
        }
        acc = acc + cnt;
    }
}

fn unpack(c: u32) -> vec4<u32> {
    return vec4<u32>(c & 255u, (c >> 8u) & 255u, (c >> 16u) & 255u, c >> 24u);
}

fn lut_index(t: f32) -> u32 {
    var tt = t - floor(t);
    if (!(tt >= 0.0)) {
        tt = 0.0; // NaN
    }
    return min(u32(tt * 1024.0), 1023u);
}

fn lin_entry(i: u32) -> vec3<f32> {
    let c = unpack(lut[i]);
    return vec3<f32>(lin[c.x], lin[c.y], lin[c.z]);
}

fn lin3(c: vec4<u32>) -> vec3<f32> {
    return vec3<f32>(lin[c.x], lin[c.y], lin[c.z]);
}

fn lin_to_srgb_f(l: f32) -> f32 {
    if (l <= 0.0031308) {
        return l * 12.92;
    }
    return 1.055 * pow(l, 1.0 / 2.4) - 0.055;
}

fn srgb_to_lin_f(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn lin_to_srgb8(l: f32) -> u32 {
    let v = lin_to_srgb_f(clamp(l, 0.0, 1.0)) * 255.0 + 0.5;
    return min(u32(max(v, 0.0)), 255u);
}

fn transfer_t(v: f32) -> f32 {
    switch (C.transfer) {
        case 0u: {
            return v * C.density / 64.0;
        }
        case 1u: {
            return sqrt(v) * C.density / 8.0;
        }
        case 2u: {
            return log(1.0 + v) * C.density / 2.0;
        }
        default: {
            let u = log(1.0 + v);
            let x = u / u_max() * 4096.0;
            let k = min(u32(x), 4095u);
            let within = clamp(x - f32(k), 0.0, 1.0);
            let e = cdf[k];
            return (e.x + e.y * within) * C.density;
        }
    }
}

// fz_color::transfer_dt_dv
fn transfer_dt_dv(v: f32) -> f32 {
    switch (C.transfer) {
        case 0u: {
            return C.density / 64.0;
        }
        case 1u: {
            return C.density / (16.0 * sqrt(max(v, 0.25)));
        }
        case 2u: {
            return C.density / (2.0 * (1.0 + v));
        }
        default: {
            // Anteil der Klasse, linear zwischen den Klassenmitten (wie fz_color::transfer_dt_dv)
            let u = log(1.0 + v);
            let x = u / u_max() * 4096.0 - 0.5;
            let xc = clamp(x, 0.0, 4095.0);
            let j = min(u32(xc), 4094u);
            let w = xc - f32(j);
            let pdf = cdf[j].y + (cdf[j + 1u].y - cdf[j].y) * w;
            return pdf * C.density * 4096.0 / (u_max() * (1.0 + v));
        }
    }
}

// fz_color::shade::cycle_t
fn cycle_t(p: RawPixel) -> f32 {
    let d = bitcast<i32>(p.n - C.cyc_s_int);
    let hi = d >> 16u;
    let mid = (d >> 8u) & 255;
    let lo = d & 255;
    let a = fract(f32(hi) * C.cyc_c16);
    let b = fract(f32(mid) * C.cyc_c8);
    let r = (f32(lo) + (p.frac - C.cyc_s_frac)) * C.cyc_inv_p;
    return a + b + r;
}

// fz_color::shade::class_of
fn class_of(f: u32) -> u32 {
    if ((f & (F_PENDING | F_LYAPUNOV | F_INTERIOR)) != 0u) {
        return 0u;
    }
    if ((f & F_CONVERGED) != 0u) {
        return 2u + ((f >> 8u) & 255u);
    }
    if ((f & F_ESCAPED) != 0u) {
        return 1u;
    }
    return 0u;
}

// Differenz einer Zeile/Spalte (a, Mitte, b): (Wert, 1 = gültig)
fn diff3(a: f32, oa: bool, m: f32, om: bool, b: f32, ob: bool) -> vec2<f32> {
    if (oa && ob) {
        return vec2<f32>((b - a) * 0.5, 1.0);
    }
    if (ob && om) {
        return vec2<f32>(b - m, 1.0);
    }
    if (oa && om) {
        return vec2<f32>(m - a, 1.0);
    }
    return vec2<f32>(0.0, 0.0);
}

// fz_color::shade::gradient_at
fn gradient_at(x: i32, y: i32) -> vec2<f32> {
    let c = raw[u32(y) * C.w + u32(x)];
    let cls = class_of(c.flags);
    if (cls == 0u) {
        return vec2<f32>(0.0);
    }
    var v: array<f32, 9>;
    var ok: array<bool, 9>;
    for (var r = 0; r < 3; r = r + 1) {
        for (var s = 0; s < 3; s = s + 1) {
            let i = r * 3 + s;
            let xx = x + s - 1;
            let yy = y + r - 1;
            ok[i] = false;
            v[i] = 0.0;
            if (xx >= 0 && yy >= 0 && xx < i32(C.w) && yy < i32(C.h)) {
                let q = raw[u32(yy) * C.w + u32(xx)];
                if (class_of(q.flags) == cls) {
                    ok[i] = true;
                    v[i] = f32(bitcast<i32>(q.n - c.n)) + (q.frac - c.frac);
                }
            }
        }
    }
    var sx = 0.0;
    var wx = 0.0;
    var sy = 0.0;
    var wy = 0.0;
    for (var i = 0; i < 3; i = i + 1) {
        let wt = select(1.0, 2.0, i == 1);
        let d = diff3(v[i * 3], ok[i * 3], v[i * 3 + 1], ok[i * 3 + 1], v[i * 3 + 2], ok[i * 3 + 2]);
        if (d.y > 0.0) {
            sx = sx + wt * d.x;
            wx = wx + wt;
        }
        let e = diff3(v[i], ok[i], v[3 + i], ok[3 + i], v[6 + i], ok[6 + i]);
        if (e.y > 0.0) {
            sy = sy + wt * e.x;
            wy = wy + wt;
        }
    }
    return vec2<f32>(select(0.0, sx / wx, wx > 0.0), select(0.0, sy / wy, wy > 0.0));
}

// fz_color::shade::lut_integral
fn lut_integral(u: f32) -> vec3<f32> {
    let n = 1024.0;
    var uu = u;
    var base = 0.0;
    if (u < 0.0) {
        uu = u + n;
        base = -1.0;
    } else if (u >= n) {
        uu = u - n;
        base = 1.0;
    }
    let i = min(u32(max(uu, 0.0)), 1023u);
    let f = uu - f32(i);
    let e = lin_entry(i);
    let tot = prefix[1024].xyz;
    let pi = prefix[i].xyz;
    return base * tot + pi + f * e;
}

// fz_color::shade::palette
fn palette(t: f32, fw: f32) -> vec3<f32> {
    let idx = lut_index(t);
    let n = 1024.0;
    let span = fw * n;
    if (!(span > 1.0)) {
        return lin_entry(idx);
    }
    if (span >= n) {
        return prefix[1024].xyz / n;
    }
    var tt = t - floor(t);
    if (!(tt >= 0.0)) {
        tt = 0.0;
    }
    let a = tt * n - span * 0.5;
    let b = tt * n + span * 0.5;
    let sa = lut_integral(a);
    let sb = lut_integral(b);
    let inv = 1.0 / (b - a);
    return (sb - sa) * inv;
}

fn above(x: f32, h: f32) -> f32 {
    if (h > 0.0) {
        return clamp((x + h) / (h + h), 0.0, 1.0);
    }
    return select(0.0, 1.0, x >= 0.0);
}

fn band_integral(u: f32, k: f32, w: f32) -> f32 {
    let q = floor(u / k);
    return q * w + min(u - q * k, w);
}

// fz_color::shade::rule_cover
fn rule_cover(r: Rule, p: RawPixel, h: f32) -> f32 {
    let da = bitcast<i32>(p.n - r.a_int);
    let xa = f32(da) + (p.frac - r.a_frac);
    // Ein Rückgabewert am Ende statt return in jedem Fall: FXC (DX12) erkennt sonst nicht, dass alle
    // Pfade zurückkehren (V2-QA: „Not all control paths return a value“, GPU unter DX12 unbenutzbar).
    var c = 0.0;
    switch (r.kind) {
        case 0u: {
            let xb = f32(bitcast<i32>(p.n - r.b_int)) + (p.frac - r.b_frac);
            c = clamp(above(xa, h) - above(xb, h), 0.0, 1.0);
        }
        case 1u: {
            c = 1.0 - above(xa, h);
        }
        case 2u: {
            c = above(xa, h);
        }
        default: {
            let k = i32(r.every);
            let rem = ((da % k) + k) % k;
            let y = f32(rem) + (p.frac - r.a_frac);
            let kf = f32(k);
            if (h > 0.0) {
                c = clamp((band_integral(y + h, kf, r.width) - band_integral(y - h, kf, r.width)) / (h + h), 0.0, 1.0);
            } else {
                let ym = y - floor(y / kf) * kf;
                c = select(0.0, 1.0, ym < r.width);
            }
        }
    }
    return c;
}

fn apply_rules(lin_in: vec3<f32>, p: RawPixel, foot: f32) -> vec3<f32> {
    var l = lin_in;
    for (var i = 0u; i < C.n_rules; i = i + 1u) {
        let r = rules[i];
        let a = rule_cover(r, p, foot + r.half_soft) * r.opacity;
        l = l + (vec3<f32>(r.r, r.g, r.b) - l) * a;
    }
    return l;
}

// fz_color::shade::relief
fn relief(l: vec3<f32>, g: vec2<f32>, m: f32) -> vec3<f32> {
    let s = C.relief_height * pow(m, C.relief_expo);
    let ux = g.x / m;
    let uy = -g.y / m;
    let inv = 1.0 / sqrt(1.0 + s * s);
    let ndl = (C.light_z - s * (ux * C.light_x + uy * C.light_y)) * inv;
    let diff = max(ndl, 0.0) / C.light_z;
    let shade = 1.0 + C.relief_strength * (diff - 1.0);
    let ndh = (C.half_z - s * (ux * C.half_x + uy * C.half_y)) * inv;
    let spec = C.gloss * select(0.0, pow(ndh, C.shininess), ndh > 0.0);
    let mx = max(max(max(l.x, l.y), l.z), 1e-4);
    let tint = vec3<f32>(1.0 - C.metal) + C.metal * (l / mx);
    return l * shade + spec * tint;
}

// fz_color::shade::glow
fn glow(l: vec3<f32>, d: f32) -> vec3<f32> {
    let q = max(d, 0.0) * C.glow_inv_width;
    let i = 1.0 / ((1.0 + q) * (1.0 + q));
    let f = (1.0 - C.glow_strength) + C.glow_strength * i;
    let core = C.glow_core * i * i;
    return l * f + vec3<f32>(core);
}

fn contrast_ch(l: f32) -> f32 {
    let x = lin_to_srgb_f(clamp(l, 0.0, 1.0));
    if (x <= 0.0) {
        return 0.0;
    }
    if (x >= 1.0) {
        return 1.0;
    }
    let a = pow(x, C.contrast);
    let b = pow(1.0 - x, C.contrast);
    return srgb_to_lin_f(a / (a + b));
}

fn gamma_ch(l: f32) -> f32 {
    return select(0.0, pow(l, C.inv_gamma), l > 0.0);
}

// fz_color::shade::post
fn post(l_in: vec3<f32>) -> vec3<f32> {
    var l = l_in * C.exposure;
    if (C.contrast != 1.0) {
        l = vec3<f32>(contrast_ch(l.x), contrast_ch(l.y), contrast_ch(l.z));
    }
    if (C.saturation != 1.0) {
        let y = 0.2126 * l.x + 0.7152 * l.y + 0.0722 * l.z;
        l = max(vec3<f32>(y) + (l - vec3<f32>(y)) * C.saturation, vec3<f32>(0.0));
    }
    if (C.inv_gamma != 1.0) {
        l = vec3<f32>(gamma_ch(l.x), gamma_ch(l.y), gamma_ch(l.z));
    }
    return l;
}

// v − q in f32 mit v = (n − n_min) + frac (ganzzahliger Teil exakt), q = qi + qf
fn vdiff(d: u32, fr: f32, qi: u32, qf: f32) -> f32 {
    return f32(bitcast<i32>(d - qi)) + (fr - qf);
}

// Video „Gleichmäßig“ (fz_video::colors::QuantileMap::t_and_slope mit scale): (t, dt/dv).
// t = frac(t_quantil · scale): t_quantil stückweise linear zwischen den Quantilpunkten.
fn mapped_t(p: RawPixel) -> vec2<f32> {
    let mn = n_min();
    let d = select(0u, p.n - mn, p.n > mn);
    var fr = p.frac;
    if (d == 0u && fr < 0.0) {
        fr = 0.0; // v = max(v, 0)
    }
    let n = C.map_n;
    let e0 = st.qmap[0];
    if (vdiff(d, fr, e0.qi, e0.qf) <= 0.0) {
        return vec2<f32>(0.0, 0.0);
    }
    let el = st.qmap[n - 1u];
    if (vdiff(d, fr, el.qi, el.qf) >= 0.0) {
        return vec2<f32>(C.map_top, 0.0);
    }
    // i = Anzahl der Quantilpunkte ≤ v (partition_point), in [1, n − 1]
    var lo = 0u;
    var hi = n;
    loop {
        if (lo >= hi) {
            break;
        }
        let mid = (lo + hi) / 2u;
        let e = st.qmap[mid];
        if (vdiff(d, fr, e.qi, e.qf) >= 0.0) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    let i = clamp(lo, 1u, n - 1u);
    let a = st.qmap[i - 1u];
    let b = st.qmap[i];
    let x = b.base + vdiff(d, fr, a.qi, a.qf) * b.kslope;
    return vec2<f32>(x - floor(x), b.kslope);
}

// fz_color::shade::color_core
fn color_pixel(p: RawPixel, g: vec2<f32>, sv: f32) -> vec4<u32> {
    let m = sqrt(g.x * g.x + g.y * g.y);
    let interior = lin3(unpack(C.interior));
    var surface = false;
    var l: vec3<f32>;
    if ((p.flags & F_LYAPUNOV) != 0u) {
        let lam = p.de;
        if (lam < 0.0) {
            l = lin_entry(lut_index(sqrt(-lam) * C.density * 0.5 + C.offset));
        } else if ((C.opts & OPT_LYAP_CHAOS) != 0u) {
            let f = clamp(1.0 - lam, 0.25, 1.0);
            let g = lin_entry(lut_index(sqrt(lam) * C.density * 0.25 + C.offset + LYAP_CHAOS_SHIFT));
            l = interior * f + g * (LYAP_CHAOS_GAIN * f);
        } else {
            l = interior * clamp(1.0 - lam, 0.25, 1.0);
        }
    } else if ((p.flags & F_CONVERGED) != 0u) {
        let root = f32((p.flags >> 8u) & 255u);
        let v = value_v(p, n_min()); // relativ zu n_min wie bei entkommenen Pixeln (faerbung.md §2.4)
        // Farbton wandert mit der Schrittzahl (faerbung.md, Änderung 2026-12-04b)
        let hue = C.density * log(1.0 + v) / u_max();
        let base = lin_entry(lut_index(C.offset + root * 0.618034 + hue));
        let vs = v * min(CONV_SCALE_N / f32(max(n_min(), 1u)), 1.0);
        let shade = clamp(exp(-C.newton_shading * vs * 0.05), 0.0, 1.0);
        surface = true;
        l = base * shade;
    } else if ((p.flags & F_ESCAPED) != 0u) {
        var t0: f32;
        var dtdv: f32;
        if (C.map_n > 0u) {
            // Video: gemeinsame Abbildung hat Vorrang (wie `map` in fz_color::color_at_mapped)
            let tm = mapped_t(p);
            t0 = tm.x;
            dtdv = tm.y;
        } else if ((C.opts & OPT_CYCLE) != 0u) {
            t0 = cycle_t(p);
            dtdv = C.cyc_inv_p;
        } else {
            let v = value_v(p, n_min());
            t0 = transfer_t(v);
            dtdv = transfer_dt_dv(v);
        }
        let fw = select(0.0, abs(dtdv) * m, (C.opts & OPT_FILTER) != 0u);
        surface = true;
        if ((C.opts & OPT_STRIPE) != 0u) {
            // P5 §5 (fz_color::shade::color_core_aux)
            if (C.stripe_mode == 0u) {
                let w = C.stripe_w;
                let ts = sv * C.stripe_density + C.stripe_offset;
                l = palette((1.0 - w) * t0 + w * ts + C.offset, fw * (1.0 - w));
            } else {
                l = palette(t0 + C.offset, fw) * (1.0 - C.stripe_w + C.stripe_w * sv);
            }
        } else {
            l = palette(t0 + C.offset, fw);
        }
    } else {
        l = interior;
    }
    if (surface) {
        l = apply_rules(l, p, m * 0.5);
        if ((C.opts & OPT_RELIEF) != 0u && m > 0.0) {
            l = relief(l, g, m);
        }
    }
    if (C.edge_width > 0.0 && (p.flags & F_DE_VALID) != 0u && (p.flags & F_INTERIOR) == 0u) {
        l = l * sqrt(clamp(p.de / C.edge_width, 0.0, 1.0));
    }
    if (surface && (C.opts & OPT_GLOW) != 0u) {
        var d = 1e30;
        if ((p.flags & F_DE_VALID) != 0u) {
            d = p.de;
        } else if (m > 0.0) {
            d = DE_FROM_GRADIENT / m;
        }
        l = glow(l, d);
    }
    if ((C.opts & OPT_POST) != 0u) {
        l = post(l);
    }
    return vec4<u32>(lin_to_srgb8(l.x), lin_to_srgb8(l.y), lin_to_srgb8(l.z), 255u);
}

fn needs_gradient() -> bool {
    return (C.opts & (OPT_FILTER | OPT_RELIEF | OPT_GLOW)) != 0u || C.n_rules > 0u;
}

@compute @workgroup_size(8, 8)
fn colorize(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= C.out_w || gid.y >= C.out_h) {
        return;
    }
    // Rohpixel = Ausschnitt-Ursprung + Texturposition (ohne Ausschnitt: dieselbe Stelle)
    let rx = gid.x + C.ox;
    let ry = gid.y + C.tyo + C.oy;
    var p = raw[ry * C.w + rx];
    let pos = vec2<i32>(i32(gid.x), i32(gid.y + C.tyo));
    var at = vec2<i32>(i32(rx), i32(ry));
    if ((p.flags & F_PENDING) != 0u) {
        if ((C.flags & 1u) == 0u) {
            textureStore(outtex, pos, vec4<f32>(0.0));
            return;
        }
        at = vec2<i32>(i32(rx & ~3u), i32(ry & ~3u));
        let q = raw[u32(at.y) * C.w + u32(at.x)];
        if ((q.flags & F_PENDING) != 0u) {
            textureStore(outtex, pos, vec4<f32>(0.0));
            return;
        }
        p = q;
    }
    var g = vec2<f32>(0.0);
    if (needs_gradient()) {
        g = gradient_at(at.x, at.y);
    }
    let c = color_pixel(p, g, auxv[min(u32(at.y) * C.w + u32(at.x), arrayLength(&auxv) - 1u)].x);
    textureStore(outtex, pos, vec4<f32>(c) / 255.0);
}
