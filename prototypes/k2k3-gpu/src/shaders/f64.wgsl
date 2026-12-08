// Typ f64 (braucht wgpu::Features::SHADER_F64). Der Pixelabstand (f64) steht im Orbit-Puffer
// hinter dem letzten Eintrag: orbit[last + 1].z.x.

struct ORB {
    z: vec2<f64>,
}

struct ST {
    z: vec2<f64>,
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
    let last = P.last;
    let sp = orbit[last + 1u].z.x;
    let off = pixel_offset(pix[slot]);
    let c = vec2<f64>(f64(off.x) * sp, f64(off.y) * sp);
    var z = s.z;
    var n = s.n;
    var m = s.m;
    let budget = P.budget;
    let maxit = P.maxiter;
    let r2 = f64(R2);
    var zc = orbit[m].z;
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
        let t = 2.0 * zc + z;
        z = vec2<f64>(t.x * z.x - t.y * z.y, t.x * z.y + t.y * z.x) + c;
        m = m + 1u;
        n = n + 1u;
        it = it + 1u;
        zc = orbit[m].z;
        let x = zc + z;
        let xn = dot(x, x);
        if (xn > r2) {
            fin = 1u;
            lnx = log(f32(xn));
            break;
        }
        if (m == last || xn < dot(z, z)) {
            z = x;
            m = 0u;
            zc = vec2<f64>(0.0);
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
