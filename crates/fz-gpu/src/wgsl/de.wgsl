// Distanzschätzung (formeln.md 2.4): D' = d·z^(d−1)·D + 1 mit voller Bahn z, D₀ = 0.
// Ausgabe de = |z|·ln|z| / |D| / Pixelabstand (in Pixeln). D als komplexes floatexp (CF).

fn de_step(d: CF, z: CF) -> CF {
    var zp = z;
    for (var i = 2; i < DE_DEG; i = i + 1) {
        zp = cf_mul(zp, z);
    }
    let t = cf_mulk(cf_mul(zp, d), f32(DE_DEG));
    return cf_add(t, CF(vec2<f32>(0.5, 0.0), 1));
}

// ln_z2 = ln|z|² beim Entkommen
fn de_value(ln_z2: f32, d: CF) -> f32 {
    let l2z = 0.5 * ln_z2 / LN2;            // log2 |z|
    let lnz = max(0.5 * ln_z2, 1e-30);      // ln |z|
    let l2d = 0.5 * cf_log2_norm(d);        // log2 |D|
    let v = l2z + log2(lnz) - l2d - P.sp.w;
    return exp2(clamp(v, -126.0, 127.0));
}
