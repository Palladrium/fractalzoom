// ---------------------------------------------------------------------------------------------
// Standard-Weg: direkte Iteration in f32 (formeln.md 1 und 3). Fortsetzbar wie die Deep-Kernel.
// Der Generator setzt je Formel SETUP (Parameter c, Startwerte) und BODY (ein Schleifendurchlauf)
// je Formel ein. Ausgänge: fin = 1 entkommen (frac), 2 innen, 3 konvergiert (frac, root),
// 4 Lyapunov (lam).
// ---------------------------------------------------------------------------------------------

struct ST {
    z: vec2<f32>,
    a: vec2<f32>,  // Zusatzregister: z_{n-1} (Phoenix, Manowar), c_n (Spider), (x, Summe) Lyapunov
    dz: vec2<f32>, // Ableitung nach c (DE)
    n: u32,
    k: u32,        // Lyapunov: Schrittzähler mit Vorlauf
}

const PI: f32 = 3.14159265358979;

fn cmul(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

fn csqr(a: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(a.x * a.x - a.y * a.y, 2.0 * a.x * a.y);
}

fn cdiv(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let d = dot(b, b);
    return vec2<f32>(a.x * b.x + a.y * b.y, a.y * b.x - a.x * b.y) / d;
}

fn cexp(a: vec2<f32>) -> vec2<f32> {
    let e = exp(a.x);
    return vec2<f32>(e * cos(a.y), e * sin(a.y));
}

fn clog(a: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(0.5 * log(dot(a, a)), atan2(a.y, a.x));
}

fn csin(a: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(sin(a.x) * cosh(a.y), cos(a.x) * sinh(a.y));
}

fn ccos(a: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(cos(a.x) * cosh(a.y), -sin(a.x) * sinh(a.y));
}

fn ccosh(a: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(cosh(a.x) * cos(a.y), sinh(a.x) * sin(a.y));
}

fn cfinite(a: vec2<f32>) -> bool {
    return is_finite(a.x) && is_finite(a.y);
}

// Index der nächsten Wurzel aus einer Liste
fn nearest_root(z: vec2<f32>, roots: array<vec2<f32>, 8>, count: u32) -> u32 {
    var rs = roots;
    var best = 0u;
    var bd = 3.0e38;
    for (var i = 0u; i < count; i = i + 1u) {
        let d = dot(z - rs[i], z - rs[i]);
        if (d < bd) {
            bd = d;
            best = i;
        }
    }
    return best;
}

// Glättung konvergenter Formeln: 1 − clamp(log2(ln d / ln ε), 0, 1), ε = 1e-5
fn conv_frac(d: f32) -> f32 {
    let r = log(max(d, 1e-37)) / log(1e-5);
    return 1.0 - clamp(log2(max(r, 1e-30)), 0.0, 1.0);
}

fn pixel_point(p: u32) -> vec2<f32> {
    let r = rotate_f32(pixel_delta(p));
    let off = r * (P.sp.x * p2c(P.ie.x));
    return P.center.xy + (P.center.zw + off);
}

// Lyapunov: Bit k der Folge (1 = 'B')
fn seq_is_b(j: u32) -> bool {
    let i = j % max(P.seq_len, 1u);
    let v = P.seq[i / 128u];
    let w = i % 128u;
    var word = v.x;
    if (w >= 96u) {
        word = v.w;
    } else if (w >= 64u) {
        word = v.z;
    } else if (w >= 32u) {
        word = v.y;
    }
    return ((word >> (w % 32u)) & 1u) == 1u;
}

//@HELPERS

@compute @workgroup_size(64)
fn iterate(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>,
           @builtin(local_invocation_index) li: u32) {
    ONE = P.sp.z;
    let kslot = slot_index(wid, nwg, li);
    if (kslot >= ctr.cur) {
        return;
    }
    let p = list_cur[kslot];
    var s = state[p];
    let px = pixel_point(p);
    let budget = P.budget;
    let maxit = P.maxiter;
    let de_on = (P.flags & PF_DE) != 0u;
    var z = s.z;
    var a = s.a;
    var dz = s.dz;
    var n = s.n;
    var kk = s.k;
    let fresh = n == 0u && kk == 0u;
    var c = vec2<f32>(0.0);
    var it = 0u;
    var fin = 0u;
    var frac = 0.0;
    var lam = 0.0;
    var root = 0u;
    //@SETUP
    loop {
        if (fin != 0u || it >= budget) {
            break;
        }
        //@BODY
    }
    if (fin == 0u) {
        keep(p);
        s.z = z;
        s.a = a;
        s.dz = dz;
        s.n = n;
        s.k = kk;
        state[p] = s;
    } else if (fin == 1u) {
        var fl = F_ESCAPED;
        var de = 0.0;
        if (de_on) {
            // de = |z|·ln|z| / |D| / Pixelabstand
            let az = length(z);
            let ad = length(dz);
            let sp = P.sp.x * p2c(P.ie.x);
            if (ad > 0.0 && sp > 0.0 && is_finite(az)) {
                de = az * log(az) / ad / sp;
                fl = fl | F_DE_VALID;
            }
        }
        finish(p, n, frac, de, fl);
    } else if (fin == 2u) {
        finish(p, maxit, 0.0, 0.0, F_INTERIOR);
    } else if (fin == 3u) {
        finish(p, n, frac, 0.0, F_CONVERGED | ((root & 255u) << ROOT_SHIFT));
    } else {
        finish(p, maxit, 0.0, lam, F_LYAPUNOV);
    }
}
