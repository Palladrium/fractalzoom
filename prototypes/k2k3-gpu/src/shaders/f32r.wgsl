// Typ f32r: "skaliertes f32". z = w · 2^ep mit einem Exponenten ep PRO PIXEL, der nur selten
// angepasst wird (wenn |w| den Bereich [2^-20, 2^20] verlässt). Der normale Schritt ist reine
// f32-Arithmetik auf w:
//     w' = (2 Z_m + w·2^ep) · w + c·2^-ep
// mit den zwischengespeicherten Faktoren sc = 2^ep (0 bei Unterlauf) und cs = c·2^-ep.
// Exakt als floatexp (langsamer Weg) wird nur gerechnet, wenn f32 einen Term nicht darstellen
// kann:
//   - |Z_m| liegt unter 2^-100 (z. B. Z_0 = 0 direkt nach dem Rebasing), oder
//   - ep < -100 (z² unterläuft) und Z_m ist nicht mindestens 2^50-mal größer als z, oder
//   - c ist mehr als 2^100-mal größer als z.
// Flucht- und Rebasing-Test laufen im skalierten Raum (Z_m · 2^-ep + w).
// Referenz Z als floatexp (Mantisse + Exponent), damit auch winzige Z_m darstellbar sind.

struct ORB {
    m: vec2<f32>,
    e: i32,
    pad: i32,
}

struct ST {
    w: vec2<f32>,
    ep: i32,
    n: u32,
    m: u32,
    fl: u32,
}

const W_HI: f32 = 1099511627776.0;   // 2^40 (Grenze für |w|²)
const W_LO: f32 = 9.094947017729282e-13; // 2^-40

// Fluchtschwelle im skalierten Raum: R² · 2^(-2 ep), endlich gekappt
fn esc_th(ep: i32) -> f32 {
    let k = -2 * ep;
    if (k > 100) {
        return 3.0e38;
    }
    return R2 * p2c(k);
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
    let cf = fe_norm(pixel_offset(pix[slot]) * P.sp_f.x, P.sp_i.x);
    var w = s.w;
    var ep = s.ep;
    var n = s.n;
    var m = s.m;
    if (n == 0u && m == 0u && w.x == 0.0 && w.y == 0.0) {
        ep = cf.e;
    }
    var sc = p2c(ep);
    var cs = cf.m * p2c(min(cf.e - ep, 127));
    var th = esc_th(ep);
    let budget = P.budget;
    let maxit = P.maxiter;
    let last = P.last;
    var zo = orbit[m]; // Z_m, über die Schleife mitgeführt
    var it = 0u;
    var fin = 0u;
    var lnx = 0.0;
    var nslow = 0u;
    loop {
        if (it >= budget) {
            break;
        }
        if (n >= maxit) {
            fin = 2u;
            break;
        }
        if (zo.e < -100 || (ep < -100 && zo.e < ep + 50) || cf.e - ep > 100) {
            // langsamer Weg: exakter Schritt in floatexp
            let z = fe_norm(w, ep);
            let t = fe_add(FE(zo.m, zo.e + 1), z);
            let zz = fe_add(fe_mul(t, z), cf);
            w = zz.m;
            ep = zz.e;
            sc = p2c(ep);
            cs = cf.m * p2c(min(cf.e - ep, 127));
            th = esc_th(ep);
            nslow = nslow + 1u;
        } else {
            let zf = zo.m * p2(min(zo.e, 127)); // zo.e >= -100 im schnellen Weg
            let t = 2.0 * zf + w * sc;
            w = vec2<f32>(t.x * w.x - t.y * w.y, t.x * w.y + t.y * w.x) + cs;
        }
        m = m + 1u;
        n = n + 1u;
        it = it + 1u;
        zo = orbit[m];
        let z1 = zo;
        let d = z1.e - ep;
        let wn = dot(w, w);
        var reb = m == last;
        if (d > 60) {
            // |Z| >> |z|: Fluchttest mit Z allein, kein Rebasing möglich
            let zf1 = z1.m * p2(clamp(z1.e, -126, 127));
            let xn = dot(zf1, zf1);
            if (xn > R2) {
                fin = 1u;
                lnx = log(xn);
                break;
            }
        } else {
            let xs = z1.m * p2(max(d, -126)) + w; // d <= 60; unter -126 vernachlässigbar
            let xns = dot(xs, xs);
            if (xns > th) {
                fin = 1u;
                lnx = log(xns) + f32(2 * ep) * LN2;
                break;
            }
            if (xns < wn) {
                reb = true;
            }
        }
        if (reb) {
            let x = fe_add(FE(z1.m, z1.e), fe_norm(w, ep));
            w = x.m;
            ep = x.e;
            m = 0u;
            zo = ORB(vec2<f32>(0.0), ZE, 0);
            sc = p2c(ep);
            cs = cf.m * p2c(min(cf.e - ep, 127));
            th = esc_th(ep);
        } else if (wn > W_HI || wn < W_LO) {
            let z = fe_norm(w, ep);
            w = z.m;
            ep = z.e;
            sc = p2c(ep);
            cs = cf.m * p2c(min(cf.e - ep, 127));
            th = esc_th(ep);
        }
    }
    if (nslow > 0u) {
        atomicAdd(&ctr.slow, nslow);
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
    s.w = w;
    s.ep = ep;
    s.n = n;
    s.m = m;
    state[slot] = s;
}
