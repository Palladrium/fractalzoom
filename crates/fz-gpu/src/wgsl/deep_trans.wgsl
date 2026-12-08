// ---------------------------------------------------------------------------------------------
// Deep-Kernel der transzendenten Klasse K7 (P4-C2): Sinus, cosh, Exponential, Potenzturm, Glynn,
// Newton sin, Collatz. Spiegelt fz_core::render::delta_trans (gleiche Delta-Formeln, Faltung auf
// die kritischen Orbits, multiplikativer Schritt, direkter Schritt bei makroskopischem δ, Ausgänge).
// Herleitung: docs/herleitung/k7-transzendent.md; Mathebibliothek: trans.wgsl.
//
// Zustand je Pixel wie deep_generic.wgsl (C1): δ als CD, globaler Schrittindex g, Spur t, n.
// Direkter Modus (Spurende ohne Rebasing-Ziel): Bit 31 von t gesetzt, δ hält dann den Vollwert.
// Orbitpuffer und Tabelle im Format von generic.rs (pack): je Schritt [Z, Hilfswerte, W, Meta].
//
// Vom Generator (trans.rs) gesetzt: JULIA, NA, CRIT0, CRIT1, TETRA und die Formelfunktionen
// k_delta, k_direct, k_exit, k_fold.
// ---------------------------------------------------------------------------------------------

struct GR {
    hx: vec2<f32>,
    hy: vec2<f32>,
    ex: i32,
    ey: i32,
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

// Ergebnis einer Faltung: Abstand w zum kritischen Punkt (modulo π bzw. iπ) und Ziel-Spur
struct FD {
    w: CD,
    t: u32,
}

@group(0) @binding(1) var<storage, read> orbit: array<GR>;
@group(0) @binding(7) var<storage, read> tab: array<vec4<u32>>;

const DIRECT_BIT: u32 = 0x80000000u;
const MACRO_L2: f32 = -20.0; // |δ|² > 2^-20·max(1, |Z|²): direkter Schritt

fn gr_cd(r: GR) -> CD {
    let e = max(r.ex, r.ey);
    return cd_norm(r.hx * p2(max(r.ex - e, -126)), r.hy * p2(max(r.ey - e, -126)), e);
}

fn zr(g: u32) -> CD {
    return gr_cd(orbit[g * tab[0].z]);
}

fn auxv(g: u32, i: u32) -> CD {
    return gr_cd(orbit[g * tab[0].z + 1u + i]);
}

fn k_zero() -> CD {
    return CD(vec2<f32>(0.0), vec2<f32>(0.0), ZE);
}

fn k_sub(a: CD, b: CD) -> CD {
    return cd_add(a, cd_neg(b));
}

fn k_mulk(a: CD, k: f32) -> CD {
    return cd_norm(df_mulk(a.x, k), df_mulk(a.y, k), a.e);
}

fn k_mulr(a: CD, k: vec2<f32>) -> CD {
    return cd_norm(df_mul(a.x, k), df_mul(a.y, k), a.e);
}

fn k_const(rh: f32, rl: f32, ih: f32, il: f32) -> CD {
    return cd_norm(vec2<f32>(rh, rl), vec2<f32>(ih, il), 0);
}

// log2 |a|² (−1e30 für 0)
fn k_l2n(a: CD) -> f32 {
    let q = a.x.x * a.x.x + a.y.x * a.y.x;
    if (q == 0.0) {
        return -1e30;
    }
    return log2(q) + f32(2 * a.e);
}

fn k_finite(a: CD) -> bool {
    return is_finite(a.x.x) && is_finite(a.y.x) && is_finite(a.x.y) && is_finite(a.y.y);
}

// Realteil als f32 (Betrag begrenzt; für Rundungen auf ganze Vielfache)
fn k_re_f32(a: CD) -> f32 {
    return a.x.x * p2c(min(a.e, 127));
}

fn k_im_f32(a: CD) -> f32 {
    return a.y.x * p2c(min(a.e, 127));
}

// Referenzparameter (Parameterebene C, Julia k, Potenzturm Λ) aus der Tabelle
fn k_c() -> CD {
    let v = tab[3];
    return k_const(bitcast<f32>(v.x), bitcast<f32>(v.y), bitcast<f32>(v.z), bitcast<f32>(v.w));
}

// Glynn-Exponent e (Tabelle: e/3 als double-float)
fn k_ex() -> vec2<f32> {
    let v = tab[4];
    return df_mulk(vec2<f32>(bitcast<f32>(v.x), bitcast<f32>(v.y)), 3.0);
}

fn k_pi() -> vec2<f32> {
    return vec2<f32>(TR_PI_0, TR_PI_1);
}

// relative Bausteine der Delta-Formeln (trans.wgsl)
fn k_sin(d: CD) -> CD {
    return cd_mul(d, cd_of_tc2(tcd_sinc(d)));
}

fn k_cosm1(d: CD) -> CD {
    return cd_mul(cd_mul(d, d), cd_of_tc2(tcd_cosm1c(d)));
}

fn k_sinh(d: CD) -> CD {
    return cd_mul(d, cd_of_tc2(tcd_shc(d)));
}

fn k_coshm1(d: CD) -> CD {
    return cd_mul(cd_mul(d, d), cd_of_tc2(tcd_coshm1c(d)));
}

fn k_expm1(d: CD) -> CD {
    if (d.e < 0) {
        return cd_mul(d, cd_of_tc2(tcd_expm1c(d)));
    }
    if (k_re_f32(d) > 30.0) {
        // e^δ über Mantisse und Exponent (kein Überlauf bei Re δ > 88)
        return k_sub(tcd_exp(tc2_of_cd(d)), k_const(1.0, 0.0, 0.0, 0.0));
    }
    return cd_of_tc2(tc_expm1(tc2_of_cd(d)));
}

fn k_log1p(q: CD) -> CD {
    return cd_mul(q, cd_of_tc2(tcd_log1pc(q)));
}

// tan z robust (große |Im z| über u = e^{±2iz})
fn k_tan(z: TC2) -> TC2 {
    let yi = z.im.x;
    if (abs(yi) <= 20.0) {
        let sc = tc_sincos(z);
        return tc2_div(sc.a, sc.b);
    }
    let one = tc2_one();
    if (yi > 0.0) {
        // tan z = −i(u − 1)/(u + 1), u = e^{2iz}
        let u = tc_exp(TC2(-z.im * 2.0, z.re * 2.0));
        let r = tc2_div(tc2_sub(u, one), tc2_add(u, one));
        return TC2(r.im, -r.re);
    }
    // tan z = i(u − 1)/(u + 1), u = e^{−2iz}
    let u = tc_exp(TC2(z.im * 2.0, -z.re * 2.0));
    let r = tc2_div(tc2_sub(u, one), tc2_add(u, one));
    return TC2(-r.im, r.re);
}

// Schrittlänge |z − z_vorher| in double-float (Konvergenztest 10⁻⁹)
fn k_step(z: TC2, zp: TC2) -> f32 {
    let sx = df_sub(z.re, zp.re);
    let sy = df_sub(z.im, zp.im);
    return sqrt(sx.x * sx.x + sy.x * sy.x);
}

// Glättung der konvergenten Formeln: 1 − clamp(log2(ln d / ln ε), 0, 1)
fn k_conv_frac(d: f32) -> f32 {
    let f = 1.0 - clamp(log2(log(max(d, 1e-37)) / -20.723267), 0.0, 1.0);
    return select(0.0, f, is_finite(f));
}

//@FORMULA

// δc (Parameterebene) bzw. δz₀ (Julia, Pixelebene): rot(Versatz)·Abstand − (Referenzpunkt − Mitte)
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

// Potenzturm: δλ = log1p(e/C_ref) + 2πik, e = p − C_ref (Pixelversatz zur Referenz), C_ref = Mitte +
// (Referenz − Mitte); k aus den Argumenten (Hauptzweig, Schnitt auf der negativen reellen Achse)
fn tetra_dl(e: CD) -> CD {
    let cr = cd_add(cd_norm(vec2<f32>(P.center.x, P.center.z), vec2<f32>(P.center.y, P.center.w), 0),
                    cd_norm(vec2<f32>(P.roff.x, P.roff.z), vec2<f32>(P.roff.y, P.roff.w), P.ie.y));
    let l = k_log1p(cd_div(e, cr));
    let pf = cd_add(cr, e);
    let ap = tf_atan2(pf.y.x, pf.x.x);
    let ar = tf_atan2(cr.y.x, cr.x.x);
    let k = round((ap - ar - k_im_f32(l)) / 6.2831855);
    if (k == 0.0) {
        return l;
    }
    let tk = df_mulk(vec2<f32>(TR_PI_0, TR_PI_1), 2.0 * k);
    return cd_add(l, cd_norm(vec2<f32>(0.0), tk, 0));
}

// Nachfolger (g, t) → (g', t')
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

fn k_track_base(t: u32) -> u32 {
    return tab[tab[1].x + t].x;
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
        dc = k_zero();
    }
    if (TETRA) {
        let pf = cd_add(cd_add(cd_norm(vec2<f32>(P.center.x, P.center.z), vec2<f32>(P.center.y, P.center.w), 0),
                               cd_norm(vec2<f32>(P.roff.x, P.roff.z), vec2<f32>(P.roff.y, P.roff.w), P.ie.y)), pc);
        if (pf.x.x == 0.0 && pf.y.x == 0.0) {
            finish(p, P.maxiter, 0.0, 0.0, F_INTERIOR);
            return;
        }
        dc = tetra_dl(pc);
    }
    let cf = cd_add(k_c(), dc);
    let budget = P.budget;
    let maxit = P.maxiter;
    var n = s.n;
    var d: CD;
    var g: u32;
    var t: u32;
    if (n == 0u) {
        g = 0u;
        t = 0u;
        d = k_zero();
        if (JULIA) {
            d = pc;
        }
    } else {
        d = CD(s.dx, s.dy, s.e);
        g = s.g;
        t = s.t;
    }
    var direct = (t & DIRECT_BIT) != 0u;
    t = t & ~DIRECT_BIT;
    var z = tc2_of_cd(cd_add(zr(g), d));
    if (direct) {
        z = tc2_of_cd(d);
    }
    var zprev = z;
    var ex = EX(0u, 0.0, 0u);
    var it = 0u;
    if (n == 0u) {
        // Start: z₀ kann schon entkommen sein (Julia-Modus, Pixelebene)
        ex = k_exit(z, 0u, 3.0e38, cf);
    }
    loop {
        if (ex.fin != 0u) {
            break;
        }
        if (n >= maxit + select(0u, 1u, TETRA)) {
            ex = EX(2u, 0.0, 0u);
            break;
        }
        if (it >= budget) {
            break;
        }
        zprev = z;
        if (direct) {
            let zn = k_direct(z, tc2_of_cd(cf));
            n = n + 1u;
            it = it + 1u;
            if (!is_finite(zn.re.x) || !is_finite(zn.im.x)) {
                ex = EX(2u, 0.0, 0u);
                break;
            }
            d = cd_of_tc2(zn);
            z = zn;
            ex = k_exit(z, n, k_step(z, zprev), cf);
            continue;
        }
        // Rebasing bzw. Spurende vor dem Schritt
        if (at_open_end(g, t)) {
            if (KIND_FOLD) {
                let f = k_fold(g, d);
                d = f.w;
                t = f.t;
                g = k_track_base(t);
            } else if (KIND_ZERO) {
                d = cd_add(zr(g), d);
                t = CRIT0;
                g = k_track_base(t);
            } else {
                d = cd_add(zr(g), d);
                direct = true;
                continue;
            }
            if (at_open_end(g, t)) {
                d = cd_add(zr(g), d);
                direct = true;
                continue;
            }
        } else if (KIND_FOLD) {
            let f = k_fold(g, d);
            if (k_l2n(f.w) < k_l2n(d) && !(t == f.t && g == k_track_base(f.t))) {
                d = f.w;
                t = f.t;
                g = k_track_base(t);
            }
        } else if (KIND_ZERO) {
            let zf = cd_add(zr(g), d);
            if (k_l2n(zf) < k_l2n(d) && !(t == CRIT0 && g == k_track_base(CRIT0))) {
                d = zf;
                t = CRIT0;
                g = k_track_base(t);
            }
        }
        // Schritt
        let Z = zr(g);
        if (KIND_EXP && k_re_f32(d) < -0.7) {
            // multiplikativ: z' = c·e^Z·e^δ, danach Rebasing auf den Orbit von 0
            // c·e^Z = Z_{m+1} aus dem Bignum (keine systematische Rundung von C): z' = e^δ·(Z_{m+1} + δc·e^Z)
            let nx = next_gt(g, t);
            d = cd_mul(tcd_exp(tc2_of_cd(d)), cd_add(zr(nx.x), cd_mul(dc, auxv(g, 0u))));
            t = CRIT0;
            g = k_track_base(t);
        } else {
            let nx = next_gt(g, t);
            let zl = k_l2n(Z);
            if (!KIND_EXP && k_l2n(d) > min(MACRO_L2 + max(zl, 0.0), 10.0)) {
                d = k_macro(g, Z, d, dc, zr(nx.x));
            } else {
                d = k_delta(g, Z, d, dc, cf, zr(nx.x));
            }
            g = nx.x;
            t = nx.y;
        }
        n = n + 1u;
        it = it + 1u;
        if (!k_finite(d)) {
            ex = EX(2u, 0.0, 0u);
            break;
        }
        z = tc2_of_cd(cd_add(zr(g), d));
        ex = k_exit(z, n, k_step(z, zprev), cf);
    }
    if (ex.fin == 1u) {
        finish(p, n - select(0u, 1u, TETRA && ex.root == 1u), ex.frac, 0.0, F_ESCAPED);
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
        s.t = t | select(0u, DIRECT_BIT, direct);
        state[p] = s;
    }
}
