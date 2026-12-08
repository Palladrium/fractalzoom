// ---------------------------------------------------------------------------------------------
// Allgemeiner Deep-Kernel (P4 Welle C, C1): Referenzsatz mit Hilfswerten, Spuren und Sonderpunkten
// (fz_core::hpstep::GenSet), Klassen K4 (Newton, Halley) und K5 (Nova, Magnet I/II).
//
// Zustand je Pixel: δ als CD (komplexes double-float mit gemeinsamem Exponenten, ~48 Bit), globaler
// Schrittindex g im Orbitpuffer, Spur t, Iteration n. Keine Umskalierung: jeder Schritt in CD.
//
// Orbitpuffer (Bindung 1): je Schritt R = NA + 3 Datensätze GR (double-float-Mantissen, Exponent je
// Komponente): [Z, Hilfswert 0 … NA−1, W = Z − q (nächster Sonderpunkt), Meta (hx.x = Index des
// Sonderpunkts als Bits, 0xffffffff = keiner)]. Spuren hintereinander.
// Tabelle (Bindung 7, array<vec4<u32>>): [0] (T, S, R, NC), [1] Offsets (Spuren, Sonderpunkte,
// Kandidaten, Wurzeln), [2] (Wurzeln, –), [3] C als double-float (re hi, re lo, im hi, im lo),
// [4] R/3 (Nova) als double-float; Spuren (Basis, Länge, Ende | Ziel-Spur << 8, Ziel-g),
// Sonderpunkte (Ziel-g, Ziel-Spur, q re f32, q im f32), Kandidaten (g, Spur, z re, z im),
// Wurzeln (re, im).
//
// Ein Schritt (wie fz_core::render::pixel_generic): Ausgang vor dem Schritt (Magnet), δ ← Δf,
// Nachfolger (Spurende: konstant, Fortsetzung, Zyklus), Ausgang nach dem Schritt, Rebasing
// (Sonderpunkt |W + δ| < |δ|; bei makroskopischem δ alle Sonderpunkte; offenes Spurende → nächster
// Spurstart).
//
// Vom Generator (generic.rs) davor gesetzt: NA, JULIA, die Formelfunktionen g_delta, g_exit_before,
// g_exit_after und ihre Konstanten.
// ---------------------------------------------------------------------------------------------

struct GR {
    hx: vec2<f32>,
    hy: vec2<f32>,
    ex: i32,
    ey: i32,
}

// voller Wert in double-float ohne Exponent (Ausgänge, Abstände)
struct ZD {
    x: vec2<f32>,
    y: vec2<f32>,
}

struct ST {
    dx: vec2<f32>,
    dy: vec2<f32>,
    e: i32,
    n: u32,
    g: u32,
    t: u32,
}

// Ausgang: fin 0 = weiter, 1 = entkommen, 2 = innen, 3 = konvergiert
struct EX {
    fin: u32,
    frac: f32,
    root: u32,
}

@group(0) @binding(1) var<storage, read> orbit: array<GR>;
@group(0) @binding(7) var<storage, read> tab: array<vec4<u32>>;

const MACRO_L2: f32 = -48.0; // |δ|² > 2^-48: makroskopisch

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

fn gd_zero() -> CD {
    return CD(vec2<f32>(0.0), vec2<f32>(0.0), ZE);
}

fn gd_sub(a: CD, b: CD) -> CD {
    return cd_add(a, cd_neg(b));
}

// a · k (k reell, double-float)
fn gd_mulr(a: CD, k: vec2<f32>) -> CD {
    return cd_norm(df_mul(a.x, k), df_mul(a.y, k), a.e);
}

// a · k (k kleine ganze Zahl oder Zweierpotenz, exakt)
fn gd_mulk(a: CD, k: f32) -> CD {
    return cd_norm(df_mulk(a.x, k), df_mulk(a.y, k), a.e);
}

// Konstante (double-float)
fn gd_k(rh: f32, rl: f32, ih: f32, il: f32) -> CD {
    return cd_norm(vec2<f32>(rh, rl), vec2<f32>(ih, il), 0);
}

// log2 |a|² (−1e30 für 0)
fn gd_l2n(a: CD) -> f32 {
    let q = a.x.x * a.x.x + a.y.x * a.y.x;
    if (q == 0.0) {
        return -1e30;
    }
    return log2(q) + f32(2 * a.e);
}

fn gd_finite(a: CD) -> bool {
    return is_finite(a.x.x) && is_finite(a.y.x) && is_finite(a.x.y) && is_finite(a.y.y);
}

// CD → voller Wert ohne Exponent (Unterlauf unter 2^-126 → 0, Überlauf → groß)
fn gd_zd(a: CD) -> ZD {
    if (a.e < -126 || (a.x.x == 0.0 && a.y.x == 0.0)) {
        return ZD(vec2<f32>(0.0), vec2<f32>(0.0));
    }
    let s = p2(min(a.e, 127));
    return ZD(a.x * s, a.y * s);
}

fn zd_f32(z: ZD) -> vec2<f32> {
    return vec2<f32>(z.x.x, z.y.x);
}

// Konstante C (Referenzparameter) und R/3 aus der Tabelle
fn const_c() -> CD {
    let v = tab[3];
    return gd_k(bitcast<f32>(v.x), bitcast<f32>(v.y), bitcast<f32>(v.z), bitcast<f32>(v.w));
}

fn const_r3() -> CD {
    let v = tab[4];
    return gd_k(bitcast<f32>(v.x), bitcast<f32>(v.y), bitcast<f32>(v.z), bitcast<f32>(v.w));
}

// nächste Wurzel (Wurzelindex, formeln.md §1.3)
fn nearest_root_tab(z: vec2<f32>) -> u32 {
    let nr = tab[2].x;
    let off = tab[1].w;
    var best = 0u;
    var bd = 3.4e38;
    for (var i = 0u; i < nr; i = i + 1u) {
        let r = vec2<f32>(bitcast<f32>(tab[off + i].x), bitcast<f32>(tab[off + i].y));
        let q = z - r;
        let d = dot(q, q);
        if (d < bd) {
            bd = d;
            best = i;
        }
    }
    return best;
}

// Glättung der konvergenten Formeln: 1 − clamp(log2(ln d / ln ε), 0, 1)
fn conv_frac_g(d: f32, ln_eps: f32) -> f32 {
    let f = 1.0 - clamp(log2(log(max(d, 1e-37)) / ln_eps), 0.0, 1.0);
    return select(0.0, f, is_finite(f));
}

//@FORMULA

// δc (Parameterebene) bzw. δz₀ (Julia, Newton): rot(Versatz)·Abstand − (Referenzpunkt − Mitte), DF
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

// voller Wert Z_g + δ
fn full(g: u32, d: CD) -> ZD {
    return gd_zd(cd_add(zr(g), d));
}

// Nachfolger (g, t) → (g', t')
fn next_gt(g: u32, t: u32) -> vec2<u32> {
    let tr = tab[tab[1].x + t];
    if (g + 1u < tr.x + tr.y) {
        return vec2<u32>(g + 1u, t);
    }
    let kind = tr.z & 0xffu;
    if (kind == 3u) {
        return vec2<u32>(tr.w, tr.z >> 8u); // Fortsetzung
    }
    if (kind == 4u) {
        return vec2<u32>(tr.x, t); // Zyklus
    }
    return vec2<u32>(g, t); // konvergiert (konstant) bzw. offen (Rebasing folgt)
}

fn at_open_end(g: u32, t: u32) -> bool {
    let tr = tab[tab[1].x + t];
    let kind = tr.z & 0xffu;
    return (kind == 1u || kind == 2u) && g + 1u >= tr.x + tr.y;
}

// Rebasing (Sonderpunkt, makroskopisch, offenes Spurende); Zustand in gs = (g, t)
struct RB {
    d: CD,
    g: u32,
    t: u32,
}

fn rebase(d0: CD, g0: u32, t0: u32, z: ZD) -> RB {
    var d = d0;
    var g = g0;
    var t = t0;
    var changed = false;
    let rr = tab[0].z;
    let mt = orbit[g * rr + rr - 1u];
    let si = bitcast<u32>(mt.hx.x);
    let ls = tab[1].y;
    if (si != 0xffffffffu && si < tab[0].y) {
        let sp = tab[ls + si];
        if (sp.x != g) {
            let w = cd_add(gr_cd(orbit[g * rr + rr - 2u]), d);
            if (gd_l2n(w) < gd_l2n(d)) {
                d = w;
                g = sp.x;
                t = sp.y;
                changed = true;
            }
        }
    }
    let dl = gd_l2n(d);
    if (!changed && dl > MACRO_L2) {
        let zf = zd_f32(z);
        let dn = exp2(min(dl, 120.0));
        var best = 0xffffffffu;
        var be = dn;
        for (var i = 0u; i < tab[0].y; i = i + 1u) {
            let sp = tab[ls + i];
            let q = vec2<f32>(bitcast<f32>(sp.z), bitcast<f32>(sp.w));
            let v = zf - q;
            let e = dot(v, v);
            if (e < be && sp.x != g) {
                be = e;
                best = i;
            }
        }
        if (best != 0xffffffffu) {
            let sp = tab[ls + best];
            d = cd_add(gd_sub(zr(g), zr(sp.x)), d);
            g = sp.x;
            t = sp.y;
            changed = true;
        }
    }
    if (at_open_end(g, t)) {
        let zf = zd_f32(z);
        let lc = tab[1].z;
        var best = 0xffffffffu;
        var be = 3.4e38;
        for (var i = 0u; i < tab[0].w; i = i + 1u) {
            let c = tab[lc + i];
            let v = zf - vec2<f32>(bitcast<f32>(c.z), bitcast<f32>(c.w));
            let e = dot(v, v);
            if (e < be) {
                be = e;
                best = i;
            }
        }
        if (best != 0xffffffffu) {
            let c = tab[lc + best];
            d = cd_add(gd_sub(zr(g), zr(c.x)), d);
            g = c.x;
            t = c.y;
        }
    }
    return RB(d, g, t);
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
        dc = gd_zero();
    }
    let budget = P.budget;
    let maxit = P.maxiter;
    var n = s.n;
    var d: CD;
    var g: u32;
    var t: u32;
    if (n == 0u) {
        // Start: Spur 0 bei Index 0; Julia/Newton: δz₀ = Pixelversatz
        g = 0u;
        t = 0u;
        d = gd_zero();
        if (JULIA) {
            d = pc;
        }
        let rb = rebase(d, g, t, full(g, d));
        d = rb.d;
        g = rb.g;
        t = rb.t;
    } else {
        d = CD(s.dx, s.dy, s.e);
        g = s.g;
        t = s.t;
    }
    var z = full(g, d);
    var ex = EX(0u, 0.0, 0u);
    var it = 0u;
    loop {
        ex = g_exit_before(z, n);
        if (ex.fin != 0u) {
            break;
        }
        if (n >= maxit) {
            ex = EX(2u, 0.0, 0u);
            break;
        }
        if (it >= budget) {
            break;
        }
        let nx = next_gt(g, t);
        let d1 = g_delta(zr(g), d, dc, g);
        n = n + 1u;
        it = it + 1u;
        if (!gd_finite(d1)) {
            // Division durch 0 (Pixel genau auf einem Pol): innen wie V1
            ex = EX(2u, 0.0, 0u);
            break;
        }
        let z1 = full(nx.x, d1);
        let dx = df_sub(z1.x, z.x);
        let dy = df_sub(z1.y, z.y);
        let step = sqrt(dx.x * dx.x + dy.x * dy.x);
        d = d1;
        g = nx.x;
        t = nx.y;
        z = z1;
        ex = g_exit_after(z, step, n);
        if (ex.fin != 0u) {
            break;
        }
        let rb = rebase(d, g, t, z);
        if (rb.g != g || rb.t != t) {
            d = rb.d;
            g = rb.g;
            t = rb.t;
            z = full(g, d);
        }
    }
    if (ex.fin == 1u) {
        finish(p, n, ex.frac, 0.0, F_ESCAPED);
    } else if (ex.fin == 2u) {
        finish(p, maxit, 0.0, 0.0, F_INTERIOR);
    } else if (ex.fin == 3u) {
        finish(p, n, ex.frac, 0.0, F_CONVERGED | (min(ex.root, 255u) << ROOT_SHIFT));
    } else {
        keep(p);
        s.dx = d.x;
        s.dy = d.y;
        s.e = d.e;
        s.n = n;
        s.g = g;
        s.t = t;
        state[p] = s;
    }
}
