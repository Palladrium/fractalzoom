// ---------------------------------------------------------------------------
// floatexp, komplex mit gemeinsamem Exponenten: Wert = (m.x + i m.y) · 2^e,
// normalisiert: max(|m.x|, |m.y|) in [0.5, 1) oder m = 0 mit e = ZE.
// Normalisierung über die Exponentbits (kein frexp/ldexp, keine Division), verzweigungsfrei.
// ---------------------------------------------------------------------------

const ZE: i32 = -268435456; // Exponent der Null (2·ZE und ZE + e laufen nicht über)

struct FE {
    m: vec2<f32>,
    e: i32,
}

fn fe_norm(m: vec2<f32>, e: i32) -> FE {
    let mx = max(abs(m.x), abs(m.y));
    let ok = mx != 0.0;
    let be = i32((bitcast<u32>(mx) >> 23u) & 0xffu) - 126; // mx in [2^(be-1), 2^be)
    return FE(select(vec2<f32>(0.0), m * p2(-be), ok), select(ZE, e + be, ok));
}

fn fe_add(a: FE, b: FE) -> FE {
    let ge = a.e >= b.e;
    let mh = select(b.m, a.m, ge);
    let ml = select(a.m, b.m, ge);
    let eh = select(b.e, a.e, ge);
    let d = max(-abs(a.e - b.e), -126);
    return fe_norm(mh + ml * p2(d), eh);
}

fn fe_mul(a: FE, b: FE) -> FE {
    let r = vec2<f32>(a.m.x * b.m.x - a.m.y * b.m.y, a.m.x * b.m.y + a.m.y * b.m.x);
    return fe_norm(r, a.e + b.e);
}

fn fe_dbl(a: FE) -> FE {
    return FE(a.m, a.e + 1);
}

// |a| < |b| (beide normalisiert)
fn fe_less(a: FE, b: FE) -> bool {
    let am = dot(a.m, a.m);
    let bm = dot(b.m, b.m);
    if (bm == 0.0) {
        return false;
    }
    if (am == 0.0) {
        return true;
    }
    let d = clamp(2 * (a.e - b.e), -8, 8);
    return am * p2(d) < bm;
}

// |x|² > R² für normalisiertes x (|x| >= 2^11 sicher draußen, < 2^7.5 sicher drinnen)
fn fe_escaped(x: FE) -> bool {
    if (x.e > 11) {
        return true;
    }
    if (x.e < 8) {
        return false;
    }
    return dot(x.m, x.m) * p2(2 * x.e) > R2;
}

// ln |x|² (für die Glättung)
fn fe_ln2(x: FE) -> f32 {
    return log(dot(x.m, x.m)) + f32(2 * x.e) * LN2;
}
