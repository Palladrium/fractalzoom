// Typ fexp: floatexp (f32-Mantisse, gemeinsamer i32-Exponent für Real- und Imaginärteil),
// nach jeder Operation normalisiert. Referenz Z ebenfalls als floatexp.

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
    var z = fe_norm(s.m, s.e); // Startzustand (0, 0) wird zur normalisierten Null
    var n = s.n;
    var m = s.mi;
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
        let t = fe_add(FE(zc.m, zc.e + 1), z);
        z = fe_add(fe_mul(t, z), c);
        m = m + 1u;
        n = n + 1u;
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
