// Typ dfexp: 2×f32 (double-float, ~48 Bit Mantisse) pro Komponente + gemeinsamer i32-Exponent.
// Wert = ((h.x + l.x) + i (h.y + l.y)) · 2^e, normalisiert über max(|h.x|, |h.y|) in [0.5, 1).
//
// Fehlerfreie Transformationen. Der Selbsttest (`selftest`) hat gezeigt:
//  - NVIDIA Vulkan und DX12 vereinfachen two_sum algebraisch (bb = (a+b)-a -> b), der
//    Fehlerterm wird 0. Abhilfe: Der gemeinsam genutzte Zwischenwert läuft über `one` = 1.0
//    aus dem Uniform-Puffer (P.sp_f.w), den der Compiler nicht kennt: bb = s·one − a.
//  - Unter DX12 (FXC) ist fma nicht fused. Dort wird two_prod nach Dekker (Split mit 4097)
//    gerechnet. USE_FMA wird beim Bau des Kernels pro Gerät aus dem Selbsttest gesetzt.

const USE_FMA: bool = USE_FMA_VALUE;

struct ORB {
    h: vec2<f32>,
    l: vec2<f32>,
    e: i32,
    p0: i32,
    p1: i32,
    p2: i32,
}

struct ST {
    h: vec2<f32>,
    l: vec2<f32>,
    e: i32,
    n: u32,
    m: u32,
    fl: u32,
}

// zwei unabhängige double-float-Zahlen (Real- und Imaginärteil) als Vektorpaar
struct DD2 {
    h: vec2<f32>,
    l: vec2<f32>,
}

struct CD {
    h: vec2<f32>,
    l: vec2<f32>,
    e: i32,
}

fn two_sum2(a: vec2<f32>, b: vec2<f32>, one: f32) -> DD2 {
    let s = a + b;
    let bb = s * one - a;
    let e = (a - (s - bb)) + (b - bb);
    return DD2(s, e);
}

// |a| >= |b| komponentenweise
fn qts2(a: vec2<f32>, b: vec2<f32>, one: f32) -> DD2 {
    let s = a + b;
    let e = b - (s * one - a);
    return DD2(s, e);
}

fn dd_add2(a: DD2, b: DD2, one: f32) -> DD2 {
    let s = two_sum2(a.h, b.h, one);
    let t = two_sum2(a.l, b.l, one);
    let u = qts2(s.h, s.l + t.h, one);
    return qts2(u.h, u.l + t.l, one);
}

fn split2(a: vec2<f32>, one: f32) -> DD2 {
    let c = 4097.0 * a;
    let h = c * one - (c - a * one);
    return DD2(h, a - h * one);
}

// komponentenweises Produkt zweier double-float-Paare
fn dd_mul2(ah: vec2<f32>, al: vec2<f32>, bh: vec2<f32>, bl: vec2<f32>, one: f32) -> DD2 {
    let p = ah * bh;
    var e: vec2<f32>;
    if (USE_FMA) {
        e = fma(ah, bh, -p);
    } else {
        let sa = split2(ah, one);
        let sb = split2(bh, one);
        e = ((sa.h * sb.h - p) + sa.h * sb.l + sa.l * sb.h) + sa.l * sb.l;
    }
    e = e + (ah * bl + al * bh);
    return qts2(p, e, one);
}

fn cd_norm(v: DD2, e: i32) -> CD {
    let mx = max(abs(v.h.x), abs(v.h.y));
    let ok = mx != 0.0;
    let be = i32((bitcast<u32>(mx) >> 23u) & 0xffu) - 126;
    let sc = p2(-be);
    return CD(select(vec2<f32>(0.0), v.h * sc, ok), select(vec2<f32>(0.0), v.l * sc, ok), select(ZE, e + be, ok));
}

fn cd_add(a: CD, b: CD, one: f32) -> CD {
    let ge = a.e >= b.e;
    let sc = p2(max(-abs(a.e - b.e), -126));
    let big = DD2(select(b.h, a.h, ge), select(b.l, a.l, ge));
    let sml = DD2(select(a.h, b.h, ge) * sc, select(a.l, b.l, ge) * sc);
    return cd_norm(dd_add2(big, sml, one), select(b.e, a.e, ge));
}

fn cd_mul(a: CD, b: CD, one: f32) -> CD {
    // (ar + i ai)(br + i bi): p = (ar·br, ar·bi), q = (ai·bi, ai·br)
    let p = dd_mul2(a.h.xx, a.l.xx, b.h, b.l, one);
    let q = dd_mul2(a.h.yy, a.l.yy, b.h.yx, b.l.yx, one);
    let r = dd_add2(p, DD2(vec2<f32>(-q.h.x, q.h.y), vec2<f32>(-q.l.x, q.l.y)), one);
    return cd_norm(r, a.e + b.e);
}
fn cd_less(a: CD, b: CD) -> bool {
    let am = dot(a.h, a.h);
    let bm = dot(b.h, b.h);
    if (bm == 0.0) {
        return false;
    }
    if (am == 0.0) {
        return true;
    }
    let d = clamp(2 * (a.e - b.e), -8, 8);
    return am * p2(d) < bm;
}

@compute @workgroup_size(64)
fn iterate(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>,
           @builtin(local_invocation_index) li: u32) {
    let k = slot_of(wid, nwg, li);
    if (k >= ctr.cur) {
        return;
    }
    let slot = list_cur[k];
    var s = state[slot];
    if (s.fl != 0u) {
        return;
    }
    let off = pixel_offset(pix[slot]);
    let one = P.sp_f.w;
    let c = cd_norm(dd_mul2(off, vec2<f32>(0.0), P.sp_f.xx, P.sp_f.yy, one), P.sp_i.x);
    var z = cd_norm(DD2(s.h, s.l), s.e);
    var n = s.n;
    var m = s.m;
    let budget = P.budget;
    let maxit = P.maxiter;
    let last = P.last;
    var zc = orbit[m];
    var it = 0u;
    var fin = 0u;
    var lnx = 0.0;
    loop {
        if (it >= budget) {
            break;
        }
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        let t = cd_add(CD(zc.h, zc.l, zc.e + 1), z, one);
        z = cd_add(cd_mul(t, z, one), c, one);
        m = m + 1u;
        n = n + 1u;
        it = it + 1u;
        zc = orbit[m];
        let x = cd_add(CD(zc.h, zc.l, zc.e), z, one);
        let xf = FE(x.h, x.e);
        if (fe_escaped(xf)) {
            fin = 1u;
            lnx = fe_ln2(xf);
            break;
        }
        if (m == last || cd_less(x, z)) {
            z = x;
            m = 0u;
            zc = ORB(vec2<f32>(0.0), vec2<f32>(0.0), ZE, 0, 0, 0);
        }
    }
    if (fin == 1u) {
        finish(slot, i32(n), frac_from_ln2(lnx));
        s.fl = 1u;
    } else if (fin == 2u) {
        finish(slot, -1, 0.0);
        s.fl = 1u;
    } else {
        keep(slot);
    }
    s.h = z.h;
    s.l = z.l;
    s.e = z.e;
    s.n = n;
    s.m = m;
    state[slot] = s;
}
