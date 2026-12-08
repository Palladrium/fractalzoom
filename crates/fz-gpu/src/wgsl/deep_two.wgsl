// ---------------------------------------------------------------------------------------------
// Deep-Kernel der Klassen K6 (zwei Zustandsregister: Phoenix, Manowar, Spider, Fibonacci-Mandelbrot,
// Fibonacci-Celtic) und K8 (Barnsley III) – P4-C3. Gegenstück zu fz_core::render::delta_two
// (gleiche Delta-Formeln, gleiches Rebasing), ohne Detektor und Nachreferenzen.
//
// Zustand je Pixel: δz, δw als CD (komplexes double-float mit gemeinsamem Exponenten), globaler
// Schrittindex g im Orbitpuffer, Spur t, Iteration n (56 Byte).
//
// Orbitpuffer (Bindung 1, aus fz_gpu::generic::pack): je Schritt R = NA + 3 Datensätze GR
// [Z, Hilfswert 0 … NA−1, W (unbenutzt), Meta]; Hilfswert 0 = W (zweites Register) bzw. bei
// Fibonacci-Celtic Hilfswert 1 = P = Z·W. Tabelle (Bindung 7): [0] (T, S, R, NC), [1] Offsets,
// [3] C als double-float, [4] Formelkonstante (Phoenix-P) als double-float, Spuren ab tab[1].x
// (Basis, Länge, Ende, Ziel).
//
// Rebasing (immer auf die Nullspur, Index 0, Zustand exakt 0): kritischer Punkt (Fibonacci,
// Barnsley III: |z| < |δz|) bzw. offenes Spurende: (δz, δw) ← (z, w).
//
// Vom Generator (two.rs) davor gesetzt: NA, JULIA, KIND (0 Phoenix, 1 Spider, 2 Fibonacci-Mandelbrot,
// 3 Fibonacci-Celtic, 5 Barnsley III), CRIT (Rebasing am kritischen Punkt), ZERO_T (Index der Nullspur).
// ---------------------------------------------------------------------------------------------

struct GR {
    hx: vec2<f32>,
    hy: vec2<f32>,
    ex: i32,
    ey: i32,
}

struct ZD {
    x: vec2<f32>,
    y: vec2<f32>,
}

struct ST {
    zx: vec2<f32>,
    zy: vec2<f32>,
    wx: vec2<f32>,
    wy: vec2<f32>,
    ze: i32,
    we: i32,
    n: u32,
    g: u32,
    t: u32,
    pad: u32,
}

@group(0) @binding(1) var<storage, read> orbit: array<GR>;
@group(0) @binding(7) var<storage, read> tab: array<vec4<u32>>;

fn gr_cd(r: GR) -> CD {
    let e = max(r.ex, r.ey);
    return cd_norm(r.hx * p2(max(r.ex - e, -126)), r.hy * p2(max(r.ey - e, -126)), e);
}

fn zr(g: u32) -> CD {
    return gr_cd(orbit[g * tab[0].z]);
}

fn aux(g: u32, i: u32) -> CD {
    return gr_cd(orbit[g * tab[0].z + 1u + i]);
}

fn t_zero() -> CD {
    return CD(vec2<f32>(0.0), vec2<f32>(0.0), ZE);
}

fn t_sub(a: CD, b: CD) -> CD {
    return cd_add(a, cd_neg(b));
}

fn t_mulk(a: CD, k: f32) -> CD {
    return cd_norm(df_mulk(a.x, k), df_mulk(a.y, k), a.e);
}

fn t_k(rh: f32, rl: f32, ih: f32, il: f32) -> CD {
    return cd_norm(vec2<f32>(rh, rl), vec2<f32>(ih, il), 0);
}

fn t_const(i: u32) -> CD {
    let v = tab[i];
    return t_k(bitcast<f32>(v.x), bitcast<f32>(v.y), bitcast<f32>(v.z), bitcast<f32>(v.w));
}

// log2 |a|² (−1e30 für 0)
fn t_l2n(a: CD) -> f32 {
    let q = a.x.x * a.x.x + a.y.x * a.y.x;
    if (q == 0.0) {
        return -1e30;
    }
    return log2(q) + f32(2 * a.e);
}

fn t_zd(a: CD) -> ZD {
    if (a.e < -126 || (a.x.x == 0.0 && a.y.x == 0.0)) {
        return ZD(vec2<f32>(0.0), vec2<f32>(0.0));
    }
    let s = p2(min(a.e, 127));
    return ZD(a.x * s, a.y * s);
}

// Realteil bzw. Imaginärteil als eigene CD (reell)
fn t_re(a: CD) -> CD {
    return cd_norm(a.x, vec2<f32>(0.0), a.e);
}

fn t_im(a: CD) -> CD {
    return cd_norm(a.y, vec2<f32>(0.0), a.e);
}

// re + i·im aus zwei reellen CD (Realteil jeweils in .x)
fn t_parts(re: CD, im: CD) -> CD {
    let e = max(re.e, im.e);
    let sa = p2n(min(e - re.e, 126));
    let sb = p2n(min(e - im.e, 126));
    return cd_norm(re.x * sa, im.x * sb, e);
}

// |A + a| − |A| (reelle CD)
fn t_diffabs(a0: CD, a: CD) -> CD {
    let s = cd_add(a0, a);
    if (a0.x.x >= 0.0) {
        if (s.x.x >= 0.0) {
            return a;
        }
        return cd_neg(cd_add(a0, s));
    }
    if (s.x.x > 0.0) {
        return cd_add(a0, s);
    }
    return cd_neg(a);
}

// min(A + a, 0) − min(A, 0) (reelle CD)
fn t_diffmin(a0: CD, a: CD) -> CD {
    let s = cd_add(a0, a);
    let s_pos = s.x.x > 0.0;
    if (a0.x.x <= 0.0) {
        if (s_pos) {
            return cd_neg(a0);
        }
        return a;
    }
    if (s_pos) {
        return t_zero();
    }
    return s;
}

// δc (Parameterebene) bzw. δz₀ (Julia): rot(Versatz)·Abstand − (Referenzpunkt − Mitte), DF
fn pixel_off(p: u32) -> CD {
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
    return cd_add(off, ro);
}

// Nachfolger (g, t) → (g', t'); am Spurende konstant bzw. offen (Rebasing folgt)
fn next_gt(g: u32, t: u32) -> vec2<u32> {
    let tr = tab[tab[1].x + t];
    if (g + 1u < tr.x + tr.y) {
        return vec2<u32>(g + 1u, t);
    }
    let kind = tr.z & 0xffu;
    if (kind == 3u) {
        return vec2<u32>(tr.w, tr.z >> 8u);
    }
    if (kind == 4u) {
        return vec2<u32>(tr.x, t);
    }
    return vec2<u32>(g, t);
}

fn at_open_end(g: u32, t: u32) -> bool {
    let tr = tab[tab[1].x + t];
    let kind = tr.z & 0xffu;
    return (kind == 1u || kind == 2u) && g + 1u >= tr.x + tr.y;
}

struct D2 {
    z: CD,
    w: CD,
}

// Ein Delta-Schritt (fz_core::render::delta_two)
fn t_delta(g: u32, dz: CD, dw: CD, dc: CD) -> D2 {
    let Z = zr(g);
    if (KIND == 0u) {
        // Phoenix: (2Z + δz)·δz + δc + P·δw
        let pp = t_const(4u);
        let a = cd_mul(cd_add(t_mulk(Z, 2.0), dz), dz);
        return D2(cd_add(cd_add(a, dc), cd_mul(pp, dw)), dz);
    }
    if (KIND == 1u) {
        // Spider: (2Z + δz)·δz + δk, δk' = δk/2 + δz'
        let a = cd_add(cd_mul(cd_add(t_mulk(Z, 2.0), dz), dz), dw);
        return D2(a, cd_add(t_mulk(dw, 0.5), a));
    }
    if (KIND == 2u || KIND == 3u) {
        let W = aux(g, 0u);
        let dp = cd_add(cd_add(cd_mul(W, dz), cd_mul(Z, dw)), cd_mul(dz, dw));
        if (KIND == 2u) {
            return D2(cd_add(dp, dc), dz);
        }
        // Fibonacci-Celtic: diffabs(Re P, Re δP) + i·Im δP + δc
        let pr = aux(g, 1u);
        let re = t_diffabs(t_re(pr), t_re(dp));
        return D2(cd_add(t_parts(re, t_im(dp)), dc), dz);
    }
    // Barnsley III: (2Z + δ)·δ + C·diffmin(X, δx) + δc·min(x, 0)
    let c = t_const(3u);
    let X = t_re(Z);
    let dx = t_re(dz);
    let s = cd_add(X, dx);
    var mn = t_zero();
    if (s.x.x <= 0.0) {
        mn = s;
    }
    let dm = t_diffmin(X, dx);
    let a = cd_mul(cd_add(t_mulk(Z, 2.0), dz), dz);
    return D2(cd_add(cd_add(a, cd_mul(c, dm)), cd_mul(dc, mn)), t_zero());
}

@compute @workgroup_size(64)
fn iterate(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>,
           @builtin(local_invocation_index) li: u32) {
    ONE = P.sp.z;
    let k = slot_index(wid, nwg, li);
    if (k >= ctr.cur) {
        return;
    }
    let p = list_cur[k];
    var s = state[p];
    let pc = pixel_off(p);
    var dc = pc;
    if (JULIA) {
        dc = t_zero();
    }
    let budget = P.budget;
    let maxit = P.maxiter;
    var n = s.n;
    var dz: CD;
    var dw: CD;
    var g: u32;
    var t: u32;
    if (n == 0u) {
        g = 0u;
        t = 0u;
        dz = t_zero();
        dw = t_zero();
        if (JULIA) {
            dz = pc;
            if (KIND == 2u || KIND == 3u) {
                dw = pc;
            }
        } else if (KIND == 1u) {
            dw = pc;
        } else if (KIND == 5u) {
            dz = pc;
        }
    } else {
        dz = CD(s.zx, s.zy, s.ze);
        dw = CD(s.wx, s.wy, s.we);
        g = s.g;
        t = s.t;
    }
    var zc = cd_add(zr(g), dz);
    var fin = 0u;
    var frac = 0.0;
    var it = 0u;
    loop {
        let z = t_zd(zc);
        let q = z.x.x * z.x.x + z.y.x * z.y.x;
        if (!(q <= P.esc.x)) {
            fin = 1u;
            frac = smooth_frac(log(q));
            break;
        }
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        if (it >= budget) {
            break;
        }
        let nx = next_gt(g, t);
        let d2 = t_delta(g, dz, dw, dc);
        n = n + 1u;
        it = it + 1u;
        dz = d2.z;
        dw = d2.w;
        g = nx.x;
        t = nx.y;
        zc = cd_add(zr(g), dz);
        // Rebasing auf die Nullspur: kritischer Punkt bzw. offenes Spurende
        if ((CRIT && t_l2n(zc) < t_l2n(dz)) || at_open_end(g, t)) {
            var wc = t_zero();
            if (KIND <= 3u) {
                wc = cd_add(aux(g, 0u), dw);
            }
            dz = zc;
            dw = wc;
            let tr = tab[tab[1].x + ZERO_T];
            g = tr.x;
            t = ZERO_T;
            zc = cd_add(zr(g), dz);
        }
    }
    if (fin == 1u) {
        finish(p, n, frac, 0.0, F_ESCAPED);
    } else if (fin == 2u) {
        finish(p, maxit, 0.0, 0.0, F_INTERIOR);
    } else {
        keep(p);
        s.zx = dz.x;
        s.zy = dz.y;
        s.ze = dz.e;
        s.wx = dw.x;
        s.wy = dw.y;
        s.we = dw.e;
        s.n = n;
        s.g = g;
        s.t = t;
        state[p] = s;
    }
}
