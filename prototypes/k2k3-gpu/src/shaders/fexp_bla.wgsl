// Typ fexp+bla: floatexp wie fexp.wgsl, dazu BLA-Sprünge (bilineare Approximation) aus einer
// Tabelle in Binding 8. Tabelle wie k5 (bla.rs): Binärbaum, Ebene k springt 2^k Iterationen,
// Starts bei m = 1 + j·2^k, Ebenen 1, 2, ... hintereinander, Ebene k hat cnt_k = cnt_{k-1}/2
// Einträge (cnt_1 = (last-1)/2). Pro Eintrag A, B (komplex, floatexp) und R² (floatexp).
// Sprung: z ← A·z + B·c, gültig solange |z|² < R².
//
// Ein Sprung zählt wie ein Perturbationsschritt einmal gegen P.budget. Die Suche über die
// Ebenen ist zusätzlich durch 30 Ebenen begrenzt.

struct ORB {
    m: vec2<f32>,
    e: i32,
    pad: i32,
}

struct ST {
    m: vec2<f32>,
    e: i32,
    n: u32,
    mi: u32,
    fl: u32,
}

struct BLE {
    a: vec2<f32>,
    ae: i32,
    be: i32,
    b: vec2<f32>,
    rm: f32,  // R² Mantisse in [0.5, 1) oder 0
    re: i32,  // R² Exponent
}

@group(0) @binding(8) var<storage, read> bla: array<BLE>;

// |z|² < R², |z|² = zm2·2^ze2 mit zm2 in [0.25, 2) oder 0
fn below(zm2: f32, ze2: i32, rm: f32, re: i32) -> bool {
    if (rm == 0.0) {
        return false;
    }
    if (zm2 == 0.0) {
        return true;
    }
    let d = clamp(ze2 - re, -8, 8);
    return zm2 * p2(d) < rm;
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
    let c = fe_norm(pixel_offset(pix[slot]) * P.sp_f.x, P.sp_i.x);
    var z = fe_norm(s.m, s.e);
    var n = s.n;
    var m = s.mi;
    let budget = P.budget;
    let maxit = P.maxiter;
    let last = P.last;
    let cnt1 = (last - 1u) / 2u;
    var zc = orbit[m];
    var it = 0u;
    var fin = 0u;
    var lnx = 0.0;
    var jumps = 0u;
    loop {
        if (it >= budget) {
            break;
        }
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        var blen = 0u;
        var best = 0u;
        if (m > 0u) {
            let zm2 = dot(z.m, z.m);
            let ze2 = 2 * z.e;
            let j0 = m - 1u;
            let rest = maxit - n;
            var off = 0u;
            var cnt = cnt1;
            var lv = 1u;
            loop {
                if (lv > 30u || cnt == 0u) {
                    break;
                }
                let len = 1u << lv;
                if ((j0 & (len - 1u)) != 0u || len > rest) {
                    break;
                }
                let idx = j0 >> lv;
                if (idx >= cnt) {
                    break;
                }
                let q = off + idx;
                if (!below(zm2, ze2, bla[q].rm, bla[q].re)) {
                    break;
                }
                best = q;
                blen = len;
                off = off + cnt;
                cnt = cnt / 2u;
                lv = lv + 1u;
            }
        }
        if (blen > 0u) {
            let e = bla[best];
            z = fe_add(fe_mul(FE(e.a, e.ae), z), fe_mul(FE(e.b, e.be), c));
            m = m + blen;
            n = n + blen;
            jumps = jumps + 1u;
        } else {
            let t = fe_add(FE(zc.m, zc.e + 1), z);
            z = fe_add(fe_mul(t, z), c);
            m = m + 1u;
            n = n + 1u;
        }
        it = it + 1u;
        zc = orbit[m];
        let x = fe_add(FE(zc.m, zc.e), z);
        if (fe_escaped(x)) {
            fin = 1u;
            lnx = fe_ln2(x);
            break;
        }
        if (m == last || fe_less(x, z)) {
            z = x;
            m = 0u;
            zc = ORB(vec2<f32>(0.0), ZE, 0);
        }
    }
    if (jumps > 0u) {
        atomicAdd(&ctr.slow, jumps);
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
    s.m = z.m;
    s.e = z.e;
    s.n = n;
    s.mi = m;
    state[slot] = s;
}
