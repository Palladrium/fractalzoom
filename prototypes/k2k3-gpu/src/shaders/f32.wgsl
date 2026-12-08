// Typ f32: Abweichung z und Referenz Z als f32 (ohne Exponenterweiterung).
// Gleiche Schleife wie k5 render::pixel (ohne BLA).

struct ORB {
    z: vec2<f32>,
}

struct ST {
    z: vec2<f32>,
    n: u32,
    m: u32,
    fl: u32,
    pad: u32,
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
    let c = pixel_offset(pix[slot]) * P.sp_f.x;
    var z = s.z;
    var n = s.n;
    var m = s.m;
    let budget = P.budget;
    let maxit = P.maxiter;
    let last = P.last;
    var zc = orbit[m].z; // Z_m, wird über die Schleife mitgeführt (eine Ladeoperation pro Schritt)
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
        // z <- (2 Z_m + z) z + c
        let t = 2.0 * zc + z;
        z = vec2<f32>(t.x * z.x - t.y * z.y, t.x * z.y + t.y * z.x) + c;
        m = m + 1u;
        n = n + 1u;
        it = it + 1u;
        zc = orbit[m].z;
        let x = zc + z;
        let xn = dot(x, x);
        if (xn > R2) {
            fin = 1u;
            lnx = log(xn);
            break;
        }
        // Rebasing: näher an 0 als an der Referenz, oder Orbit zu Ende
        if (m == last || xn < dot(z, z)) {
            z = x;
            m = 0u;
            zc = vec2<f32>(0.0); // Z_0 = 0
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
    s.z = z;
    s.n = n;
    s.m = m;
    state[slot] = s;
}
