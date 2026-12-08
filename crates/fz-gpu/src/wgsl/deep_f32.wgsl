// ---------------------------------------------------------------------------------------------
// Deep-Typ f32: Abweichung δz und Referenz Z als einfaches f32 (Pixelabstand ≥ 2^-120).
// Perturbation mit Rebasing (formeln.md 2.3). Die Delta-Formel `delta` erzeugt ir.rs.
// Referenzsatz, Julia-Modus und Lambda wie deep_scaled.wgsl (ADR 005); vom Generator davor:
// JULIA, LAMBDA_ESC und map_c32 (Abbildung des Pixelversatzes, K3).
// P5: Innenerkennung (INTERIOR), Zyklus-Schleife und Strom wie deep_scaled.wgsl; |D|² als
// Mantisse in [0.5, 1) mit eigenem Exponenten (die Werte überstreichen weit mehr als f32).
// ---------------------------------------------------------------------------------------------

struct ORB {
    z: vec2<f32>,
}

struct ST {
    dm: vec2<f32>, // Ableitung D (Mantisse, für DE)
    z: vec2<f32>,
    n: u32,
    m: u32,
    de: i32,       // Ableitung D (Exponent)
    pad: u32,
//@ST_EXTRA
}

// |D|² der Innenerkennung: Mantisse in [0.5, 1), Exponent
struct ZL {
    m: f32,
    e: i32,
}

// |D|² ← |D|²·d²·xn^{d−1} (xn = |z|² der vollen Bahn, f32), normiert
fn di_step32(di: ZL, xn: f32) -> ZL {
    var f = xn;
    for (var i = 2; i < DEG; i = i + 1) {
        f = f * xn;
    }
    let v = di.m * f * f32(DEG * DEG);
    if (v == 0.0) {
        return ZL(0.0, ZE);
    }
    if (!is_finite(v)) {
        return ZL(0.5, di.e + 120);
    }
    let k = exp_of(v);
    return ZL(v * p2n(clamp(k, -127, 126)), di.e + k);
}

fn has_loop(m: u32) -> bool {
    return P.st.z != 0xffffffffu && !on_track1(m);
}

//@STRIPE_FNS


@group(0) @binding(1) var<storage, read> orbit: array<ORB>;

//@DELTA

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
    let r = rotate_f32(pixel_delta(p));
    let dp = r * (P.sp.x * p2c(P.ie.x));
    let c0 = map_c32(dp) - P.roff.xy * p2c(P.ie.y);
    // Julia-Modus: c0 ist δz₀, δc = 0
    let c = select(c0, vec2<f32>(0.0), JULIA);
    var ic = P.lam.xy;
    if (LAMBDA_ESC && !JULIA) {
        let cp = vec2<f32>(P.center.x, P.center.y) + dp;
        ic = vec2<f32>(cp.x, -cp.y) / dot(cp, cp);
    }
    let budget = P.budget;
    let maxit = P.maxiter;
    let de_on = (P.flags & PF_DE) != 0u;
    var z = s.z;
    var n = s.n;
    var m = s.m;
    var dd = cf_norm(s.dm, s.de);
    var fin = 0u;
    var lnx = 0.0;
    var di = ZL(0.5, 1);
    var ss = 0.0;
    var tl = 0.5;
//@ST_LOAD
    let streaming = P.st.y == 0u;
    let avail = P.st.x;
    if (n == 0u) {
        z = vec2<f32>(0.0);
        m = 0u;
        dd = CF(vec2<f32>(0.0), ZE);
        di = ZL(0.5, 1);
        ss = 0.0;
        tl = 0.5;
        if (JULIA) {
            z = c0;
            let x0 = orbit[0].z + z;
            let xn0 = dot(x0, x0);
            if (LAMBDA_ESC) {
                let zl = lambda_norm(x0, ic);
                if (zl > P.esc.x) {
                    fin = 1u;
                    lnx = log(zl);
                }
            } else if (xn0 > P.esc.x) {
                fin = 1u;
                lnx = log(xn0);
            }
            if (fin == 0u && (track_last(0u) == 0u || xn0 < dot(z, z))) {
                z = x0;
                m = P.rb.x;
            }
        }
    }
    var last = track_last(m);
    var zc = orbit[min(m, last)].z;
    var it = 0u;
    loop {
        if (fin != 0u) {
            break;
        }
        if (it >= budget) {
            break;
        }
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        // Strom: der Schritt braucht Z_{m+1}
        if (streaming && !on_track1(m) && m + 1u >= avail) {
            break;
        }
        if (INTERIOR && (n > 0u || JULIA)) {
            let xc = zc + z;
            di = di_step32(di, dot(xc, xc));
        }
        //@DE_STEP
        z = delta(zc.x, zc.y, z.x, z.y, c.x, c.y);
        m = m + 1u;
        n = n + 1u;
        it = it + 1u;
        zc = orbit[min(m, last)].z;
        let x = zc + z;
        let xn = dot(x, x);
        if (STRIPE) {
            tl = stripe_t(x);
            ss = ss * P.sx.y + P.sx.z * tl;
        }
        if (LAMBDA_ESC) {
            let zl = lambda_norm(x, ic);
            if (zl > P.esc.x) {
                fin = 1u;
                lnx = log(zl);
                break;
            }
        } else if (xn > P.esc.x) {
            fin = 1u;
            lnx = log(xn);
            break;
        }
        if (INTERIOR && di.e <= -20) {
            fin = 3u;
            break;
        }
        let reb = xn < dot(z, z);
        if (m >= last && !reb && has_loop(m)) {
            // Zyklus-Schleife: δz ← δz + Δ, m ← n₀
            z = z + vec2<f32>(P.lpm.x * p2c(P.lpe.x), P.lpm.y * p2c(P.lpe.y));
            m = P.st.z;
            last = track_last(m);
            zc = orbit[m].z;
        } else if (m >= last || reb) {
            z = x;
            m = P.rb.x;
            last = track_last(m);
            zc = orbit[m].z;
        }
    }
    if (fin == 1u) {
        var fl = F_ESCAPED;
        var de = 0.0;
        //@DE_OUT
        let fr = smooth_frac(lnx);
        if (STRIPE) {
            aux_write(p, stripe_finish(ss, tl, n, fr));
        }
        finish(p, n, fr, de, fl);
    } else if (fin == 2u) {
        finish(p, maxit, 0.0, 0.0, F_INTERIOR);
    } else if (fin == 3u) {
        finish(p, n, 0.0, 0.0, F_INTERIOR | F_INTERIOR_EARLY);
    } else {
        keep(p);
//@ST_SAVE
        s.z = z;
        s.n = n;
        s.m = m;
        s.dm = dd.m;
        s.de = dd.e;
        state[p] = s;
    }
}
