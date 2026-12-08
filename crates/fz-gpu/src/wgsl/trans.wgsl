// ---------------------------------------------------------------------------------------------
// Mathebibliothek der Deep-Kernel (P4-C2): Elementarfunktionen ohne WGSL-Builtins.
// Herleitung und Quellen: docs/herleitung/gpu-mathebibliothek.md. Messung: t_trans.rs.
//
//   tf_*  : f32                    (Ziel ≤ 4 ULP)
//   td_*  : double-float vec2<f32> (Ziel ≤ 2^-44 relativ)
//   tc_*  : komplexes double-float TC2 (ohne Exponent, für makroskopische Werte)
//   tcd_* : relative Funktionen eines komplexen double-float mit Exponent (CD aus arith.wgsl),
//           für Pixelabweichungen beliebiger Größe (Unterlauf liefert den Grenzwert exakt)
//
// Braucht: ONE, p2, p2n, exp_of (common.wgsl bzw. Testrahmen) und two_sum, quick_two_sum,
// two_prod, df_add, df_sub, df_mul, df_mulk, df_div, df_abs, CD, cd_norm, cd_mul (arith.wgsl).
//
// Verfahren: Reduktion nach Cody–Waite mit exakten Produkten (two_prod) und mehrteiligen
// Konstanten (π/2 in 4 Teilen, ln 2 in 3 Teilen), danach Taylorreihen mit nach |x| gewählter
// Gliederzahl (Horner in DF); log über 2·atanh((m−1)/(m+1)), atan über eine Tabelle atan(j/8).
// ---------------------------------------------------------------------------------------------

const TR_PIO2_0: f32 = 1.57079637050628662e+00;
const TR_PIO2_1: f32 = -4.37113882867379289e-08;
const TR_PIO2_2: f32 = -1.71512451000588187e-15;
const TR_PIO2_3: f32 = 1.05629989822031505e-23;
const TR_PI_0: f32 = 3.14159274101257324e+00;
const TR_PI_1: f32 = -8.74227765734758577e-08;
const TR_PI_2: f32 = -3.43024902001176375e-15;
const TR_LN2_0: f32 = 6.93147182464599609e-01;
const TR_LN2_1: f32 = -1.90465421212593355e-09;
const TR_LN2_2: f32 = -8.78318373858933939e-17;
const TR_INV_PIO2: f32 = 0.63661977;
const TR_INV_LN2: f32 = 1.4426950;
const TR_INV_PI: f32 = 0.31830989;
// Ersatz für ±inf bei Überlauf (WGSL-Konstanten dürfen nicht unendlich sein)
const TR_BIG: f32 = 3.4028235e38;

// ---- Hilfen ----------------------------------------------------------------------------------

// v · 2^k für k in [−252, 252] (zwei Faktoren im Normalbereich; darüber ±inf bzw. 0)
fn tr_ldexp(v: vec2<f32>, k: i32) -> vec2<f32> {
    let kk = clamp(k, -252, 252);
    let k1 = kk / 2;
    return v * p2(k1) * p2(kk - k1);
}

fn tr_ldexpf(v: f32, k: i32) -> f32 {
    let kk = clamp(k, -252, 252);
    let k1 = kk / 2;
    return v * p2(k1) * p2(kk - k1);
}

// a / b in f32 mit einem Korrekturschritt (WGSL garantiert nur 2,5 ULP). ONE verhindert, dass der
// Compiler b·(a/b) zu a vereinfacht (vgl. df_div).
fn tf_div(a: f32, b: f32) -> f32 {
    let q = (a / b) * ONE;
    let p = two_prod(q, b);
    let r = (a - p.x) - p.y;
    return q + r / b;
}

struct TRed {
    r: vec2<f32>,
    q: i32,
}

// x = k·π/2 + r, |r| ≤ π/4 (+ Rundung), q = k mod 4. Exakte Teilprodukte k·c_i (two_prod) und
// 4-teiliges π/2 (≈ 100 Bit): genau für |x| < 2^20 (darüber wächst der Fehler mit k).
fn td_red_pio2(x: vec2<f32>) -> TRed {
    let k = round(x.x * TR_INV_PIO2);
    var r = df_sub(x, two_prod(k, TR_PIO2_0));
    r = df_sub(r, two_prod(k, TR_PIO2_1));
    r = df_sub(r, two_prod(k, TR_PIO2_2));
    r = df_sub(r, vec2<f32>(k * TR_PIO2_3, 0.0));
    return TRed(r, i32(k) & 3);
}

// x = k·ln 2 + r, |r| ≤ ln2/2 (+ Rundung)
fn td_red_ln2(x: vec2<f32>) -> TRed {
    let k = round(x.x * TR_INV_LN2);
    var r = df_sub(x, two_prod(k, TR_LN2_0));
    r = df_sub(r, two_prod(k, TR_LN2_1));
    r = df_sub(r, vec2<f32>(k * TR_LN2_2, 0.0));
    return TRed(r, i32(k));
}

// ---- Reihen (Gliederzahl nach |Argument|, Rest < 2^-56) ---------------------------------------

// Glieder c_n = 1/(2n+off)! einer Reihe in t = x²: Anteil |t|^(n+1)·c_n am Ergebnis (≈ 1)
fn tr_fcount(ta: f32, off: i32, nmax: i32) -> i32 {
    var w = ta * tr_ifact(off).x;
    var n = 0;
    loop {
        if (n >= nmax || !(w >= 1.4e-17)) {
            break;
        }
        let k = f32(2 * n + off);
        w = w * ta / ((k + 1.0) * (k + 2.0));
        n = n + 1;
    }
    return n;
}

// Glieder c_n = 1/(n+1)! der Reihe expm1(r)/r: Anteil |r|^n·c_n
fn tr_ecount(ra: f32, nmax: i32) -> i32 {
    var w = 1.0;
    var n = 0;
    loop {
        if (n >= nmax || !(w >= 1.4e-17)) {
            break;
        }
        w = w * ra / f32(n + 2);
        n = n + 1;
    }
    return n;
}

// Glieder c_n = 1/(2n+3) der Reihe (atanh(s)/s − 1)/t bzw. atan: Anteil |t|^(n+1)·c_n
fn tr_lcount(ta: f32, nmax: i32) -> i32 {
    var w = ta;
    var n = 0;
    loop {
        if (n >= nmax || !(w * tr_iodd(n + 1).x >= 1.4e-17)) {
            break;
        }
        w = w * ta;
        n = n + 1;
    }
    return n;
}

// Σ_{n<cnt} s_n·t^n/(2n+off)!, s_n = −1 für gerade n, wenn alt (sin, cos), sonst +1 (sinh, cosh)
fn td_fser(t: vec2<f32>, cnt: i32, off: i32, alt: bool) -> vec2<f32> {
    var acc = vec2<f32>(0.0);
    for (var n = cnt - 1; n >= 0; n = n - 1) {
        var c = tr_ifact(2 * n + off);
        if (alt && (n & 1) == 0) {
            c = -c;
        }
        acc = df_add(c, df_mul(acc, t));
    }
    return acc;
}

// Σ_{n<cnt} r^n/(n+1)! = expm1(r)/r (abgeschnitten)
fn td_eser(r: vec2<f32>, cnt: i32) -> vec2<f32> {
    var acc = vec2<f32>(0.0);
    for (var n = cnt - 1; n >= 0; n = n - 1) {
        acc = df_add(tr_ifact(n + 1), df_mul(acc, r));
    }
    return acc;
}

// Σ_{n<cnt} s_n·t^n/(2n+3), s_n = (−1)^(n+1) wenn alt (atan), sonst 1 (atanh)
fn td_lser(t: vec2<f32>, cnt: i32, alt: bool) -> vec2<f32> {
    var acc = vec2<f32>(0.0);
    for (var n = cnt - 1; n >= 0; n = n - 1) {
        var c = tr_iodd(n + 1);
        if (alt && (n & 1) == 0) {
            c = -c;
        }
        acc = df_add(c, df_mul(acc, t));
    }
    return acc;
}

// ---- double-float: sin, cos ------------------------------------------------------------------

// sin r, cos r für |r| ≤ π/4 (DF), als (sin.hi, sin.lo, cos.hi, cos.lo)
fn td_sincos_red(r: vec2<f32>) -> vec4<f32> {
    let t = df_mul(r, r);
    let ta = abs(t.x);
    let s = df_add(r, df_mul(df_mul(r, t), td_fser(t, tr_fcount(ta, 3, 10), 3, true)));
    let c = df_add(vec2<f32>(1.0, 0.0), df_mul(t, td_fser(t, tr_fcount(ta, 2, 10), 2, true)));
    return vec4<f32>(s, c);
}

// (sin x, cos x) in DF
fn td_sincos(x: vec2<f32>) -> vec4<f32> {
    let red = td_red_pio2(x);
    let sc = td_sincos_red(red.r);
    let s = sc.xy;
    let c = sc.zw;
    switch red.q {
        case 0: {
            return vec4<f32>(s, c);
        }
        case 1: {
            return vec4<f32>(c, -s);
        }
        case 2: {
            return vec4<f32>(-s, -c);
        }
        default: {
            return vec4<f32>(-c, s);
        }
    }
}

fn td_sin(x: vec2<f32>) -> vec2<f32> {
    return td_sincos(x).xy;
}

fn td_cos(x: vec2<f32>) -> vec2<f32> {
    return td_sincos(x).zw;
}

// sin(x)/x (1 bei x = 0), relativ genau
fn td_sinc(x: vec2<f32>) -> vec2<f32> {
    if (abs(x.x) < 0.5) {
        let t = df_mul(x, x);
        return df_add(vec2<f32>(1.0, 0.0), df_mul(t, td_fser(t, tr_fcount(abs(t.x), 3, 10), 3, true)));
    }
    return df_div(td_sin(x), x);
}

// cos x − 1 = −2·sin²(x/2), relativ genau (auch nahe x = 2πk)
fn td_cosm1(x: vec2<f32>) -> vec2<f32> {
    let s = td_sin(x * 0.5);
    return df_mul(s, s) * -2.0;
}

// ---- double-float: exp, expm1 ----------------------------------------------------------------

struct TExp {
    m: vec2<f32>,
    k: i32,
}

// e^x = m·2^k, m ∈ [0,7; 1,42] (ohne Über-/Unterlauf für |x| < 2^24)
fn td_exp_parts(x: vec2<f32>) -> TExp {
    let red = td_red_ln2(x);
    let r = red.r;
    let e = df_add(vec2<f32>(1.0, 0.0), df_mul(r, td_eser(r, tr_ecount(abs(r.x), 16))));
    return TExp(e, red.q);
}

fn td_exp(x: vec2<f32>) -> vec2<f32> {
    let p = td_exp_parts(x);
    return tr_ldexp(p.m, p.k);
}

// e^x − 1, relativ genau: 2^k·expm1(r) + (2^k − 1)
fn td_expm1(x: vec2<f32>) -> vec2<f32> {
    let red = td_red_ln2(x);
    let r = red.r;
    let em = df_mul(r, td_eser(r, tr_ecount(abs(r.x), 16)));
    if (red.q == 0) {
        return em;
    }
    let pk = tr_ldexp(vec2<f32>(1.0, 0.0), red.q);
    return df_add(tr_ldexp(em, red.q), df_add(pk, vec2<f32>(-1.0, 0.0)));
}

// expm1(x)/x (1 bei x = 0)
fn td_expm1c(x: vec2<f32>) -> vec2<f32> {
    if (abs(x.x) < 0.34) {
        return td_eser(x, tr_ecount(abs(x.x), 16));
    }
    return df_div(td_expm1(x), x);
}

// ---- double-float: log, log1p ----------------------------------------------------------------

// 2·atanh(s) = 2s·(1 + t·Σ t^n/(2n+3)), t = s²
fn td_atanh2(s: vec2<f32>) -> vec2<f32> {
    let t = df_mul(s, s);
    let l = df_mul(t, td_lser(t, tr_lcount(abs(t.x), 16), false));
    return df_add(s, df_mul(s, l)) * 2.0;
}

// ln x, x > 0 (DF)
fn td_log(x: vec2<f32>) -> vec2<f32> {
    var v = x;
    var e = 0;
    if (v.x < 1.1754944e-38) {
        v = v * 16777216.0;
        e = -24;
    }
    let be = exp_of(v.x);
    var m = v * p2n(be - 1); // [1, 2)
    e = e + be - 1;
    if (m.x > 1.4142135) {
        m = m * 0.5;
        e = e + 1;
    }
    let s = df_div(df_sub(m, vec2<f32>(1.0, 0.0)), df_add(m, vec2<f32>(1.0, 0.0)));
    let l = td_atanh2(s);
    let ef = f32(e);
    var r = df_add(two_prod(ef, TR_LN2_0), two_prod(ef, TR_LN2_1));
    r = df_add(r, vec2<f32>(ef * TR_LN2_2, 0.0));
    return df_add(r, l);
}

// ln(1 + x), x > −1, relativ genau
fn td_log1p(x: vec2<f32>) -> vec2<f32> {
    if (x.x > -0.29289322 && x.x < 0.41421356) {
        let s = df_div(x, df_add(vec2<f32>(2.0, 0.0), x));
        return td_atanh2(s);
    }
    return td_log(df_add(vec2<f32>(1.0, 0.0), x));
}

// ln(1 + x)/x (1 bei x = 0)
fn td_log1pc(x: vec2<f32>) -> vec2<f32> {
    if (x.x > -0.29289322 && x.x < 0.41421356) {
        // 2·atanh(s)/x = (2/(2+x))·(1 + t·Σ), s = x/(2+x)
        let d = df_add(vec2<f32>(2.0, 0.0), x);
        let s = df_div(x, d);
        let t = df_mul(s, s);
        let l = df_add(vec2<f32>(1.0, 0.0), df_mul(t, td_lser(t, tr_lcount(abs(t.x), 16), false)));
        return df_div(l * 2.0, d);
    }
    return df_div(td_log1p(x), x);
}

// ---- double-float: atan2 ---------------------------------------------------------------------

// atan2(y, x) ∈ (−π, π]; atan2(0, x < 0) = π, atan2(0, 0) = 0
fn td_atan2(y: vec2<f32>, x: vec2<f32>) -> vec2<f32> {
    let ax = df_abs(x);
    let ay = df_abs(y);
    if (ay.x == 0.0) {
        return select(vec2<f32>(0.0), vec2<f32>(TR_PI_0, TR_PI_1), x.x < 0.0);
    }
    let sw = ay.x > ax.x;
    let num = select(ay, ax, sw);
    let den = select(ax, ay, sw);
    let t = df_div(num, den); // [0, 1]
    let j = round(t.x * 8.0);
    let c = j * 0.125;
    let u = df_div(df_sub(t, vec2<f32>(c, 0.0)), df_add(vec2<f32>(1.0, 0.0), df_mulk(t, c)));
    let v = df_mul(u, u);
    let au = df_add(u, df_mul(df_mul(u, v), td_lser(v, tr_lcount(abs(v.x), 12), true)));
    var a = df_add(tr_atan_tab(i32(j)), au);
    if (sw) {
        a = df_sub(vec2<f32>(TR_PIO2_0, TR_PIO2_1), a);
    }
    if (x.x < 0.0) {
        a = df_sub(vec2<f32>(TR_PI_0, TR_PI_1), a);
    }
    if (y.x < 0.0) {
        a = -a;
    }
    return a;
}

// ---- double-float: sinh, cosh ----------------------------------------------------------------

// (sinh x, cosh x); sinh relativ genau über expm1: sinh|x| = (em + em/(em+1))/2
fn td_sinhcosh(x: vec2<f32>) -> vec4<f32> {
    let ax = df_abs(x);
    let em = td_expm1(ax);
    let e = df_add(em, vec2<f32>(1.0, 0.0));
    var sh = df_add(em, df_div(em, e)) * 0.5;
    let ch = df_add(e, df_div(vec2<f32>(1.0, 0.0), e)) * 0.5;
    if (x.x < 0.0) {
        sh = -sh;
    }
    return vec4<f32>(sh, ch);
}

fn td_sinh(x: vec2<f32>) -> vec2<f32> {
    return td_sinhcosh(x).xy;
}

fn td_cosh(x: vec2<f32>) -> vec2<f32> {
    return td_sinhcosh(x).zw;
}

// ---- f32 -------------------------------------------------------------------------------------

fn tf_sincos(x: f32) -> vec2<f32> {
    let red = td_red_pio2(vec2<f32>(x, 0.0));
    let rh = red.r.x;
    let rl = red.r.y;
    let t = rh * rh;
    let s = rh + (rl + rh * t * (-0.16666667 + t * (0.008333334 + t * (-0.0001984127 + t * 2.7557319e-6))));
    let c = 1.0 + (t * (-0.5 + t * (0.041666668 + t * (-0.0013888889 + t * (2.4801588e-5 + t * -2.7557319e-7)))) - rh * rl);
    switch red.q {
        case 0: {
            return vec2<f32>(s, c);
        }
        case 1: {
            return vec2<f32>(c, -s);
        }
        case 2: {
            return vec2<f32>(-s, -c);
        }
        default: {
            return vec2<f32>(-c, s);
        }
    }
}

fn tf_sin(x: f32) -> f32 {
    return tf_sincos(x).x;
}

fn tf_cos(x: f32) -> f32 {
    return tf_sincos(x).y;
}

fn tf_sinc(x: f32) -> f32 {
    if (abs(x) < 0.5) {
        let t = x * x;
        return 1.0 + t * (-0.16666667 + t * (0.008333334 + t * (-0.0001984127 + t * 2.7557319e-6)));
    }
    return tf_div(tf_sin(x), x);
}

fn tf_cosm1(x: f32) -> f32 {
    let s = tf_sin(0.5 * x);
    return -2.0 * s * s;
}

// expm1(r)/r für |r| ≤ 0,35 (Grad 8, Rest < 2^-30)
fn tf_eser(r: f32) -> f32 {
    return 1.0 + r * (0.5 + r * (0.16666667 + r * (0.041666668 + r * (0.008333334 + r * (0.0013888889
        + r * (0.0001984127 + r * (2.4801588e-5 + r * 2.7557319e-6)))))));
}

fn tf_exp(x: f32) -> f32 {
    if (x > 88.72284) {
        return TR_BIG;
    }
    if (x < -104.0) {
        return 0.0;
    }
    let red = td_red_ln2(vec2<f32>(x, 0.0));
    let rh = red.r.x;
    let e = 1.0 + (rh * tf_eser(rh) + red.r.y);
    return tr_ldexpf(e, red.q);
}

fn tf_expm1(x: f32) -> f32 {
    if (x > 88.72284) {
        return TR_BIG;
    }
    if (x < -30.0) {
        return -1.0;
    }
    let red = td_red_ln2(vec2<f32>(x, 0.0));
    let rh = red.r.x;
    let em = rh * tf_eser(rh);
    let emr = em + red.r.y * (1.0 + em);
    if (red.q == 0) {
        return emr;
    }
    let pk = tr_ldexpf(1.0, red.q);
    return pk * emr + (pk - 1.0);
}

fn tf_expm1c(x: f32) -> f32 {
    if (abs(x) < 0.34) {
        return tf_eser(x);
    }
    return tf_div(tf_expm1(x), x);
}

// 2·atanh(s) für |s| ≤ 0,172 (Rest < 2^-29)
fn tf_atanh2(s: f32) -> f32 {
    let t = s * s;
    return 2.0 * s + 2.0 * s * t * (0.33333334 + t * (0.2 + t * (0.14285715 + t * (0.11111111 + t * 0.09090909))));
}

fn tf_log(x: f32) -> f32 {
    if (!(x > 0.0)) {
        return -TR_BIG; // ln 0 bzw. außerhalb des Bereichs
    }
    if (x > 3.0e38) {
        return x;
    }
    var v = x;
    var e = 0;
    if (v < 1.1754944e-38) {
        v = v * 16777216.0;
        e = -24;
    }
    let be = exp_of(v);
    var m = v * p2n(be - 1);
    e = e + be - 1;
    if (m > 1.4142135) {
        m = m * 0.5;
        e = e + 1;
    }
    let s = tf_div(m - 1.0, m + 1.0);
    let t = s * s;
    let tail = 2.0 * s * t * (0.33333334 + t * (0.2 + t * (0.14285715 + t * (0.11111111 + t * 0.09090909))));
    let ef = f32(e);
    var r = df_add(two_prod(ef, TR_LN2_0), vec2<f32>(ef * TR_LN2_1, 0.0));
    r = df_add(r, two_sum(2.0 * s, tail));
    return r.x + r.y;
}

fn tf_log1p(x: f32) -> f32 {
    if (x > -0.29289322 && x < 0.41421356) {
        return tf_atanh2(tf_div(x, 2.0 + x));
    }
    let u = two_sum(1.0, x);
    return tf_log(u.x) + tf_div(u.y, u.x);
}

fn tf_log1pc(x: f32) -> f32 {
    if (x > -0.29289322 && x < 0.41421356) {
        let d = 2.0 + x;
        let s = tf_div(x, d);
        let t = s * s;
        let l = 1.0 + t * (0.33333334 + t * (0.2 + t * (0.14285715 + t * (0.11111111 + t * 0.09090909))));
        return tf_div(2.0 * l, d);
    }
    return tf_div(tf_log1p(x), x);
}

fn tf_atan2(y: f32, x: f32) -> f32 {
    let ax = abs(x);
    let ay = abs(y);
    if (ay == 0.0) {
        return select(0.0, TR_PI_0, x < 0.0);
    }
    let sw = ay > ax;
    let t = tf_div(select(ay, ax, sw), select(ax, ay, sw));
    let j = round(t * 8.0);
    let c = j * 0.125;
    let u = tf_div(t - c, 1.0 + t * c);
    let v = u * u;
    let au = u + u * v * (-0.33333334 + v * (0.2 + v * (-0.14285715 + v * 0.11111111)));
    let tab = tr_atan_tab(i32(j));
    var a = two_sum(tab.x, tab.y + au);
    if (sw) {
        a = df_sub(vec2<f32>(TR_PIO2_0, TR_PIO2_1), a);
    }
    if (x < 0.0) {
        a = df_sub(vec2<f32>(TR_PI_0, TR_PI_1), a);
    }
    var r = a.x + a.y;
    if (y < 0.0) {
        r = -r;
    }
    return r;
}

fn tf_sinh(x: f32) -> f32 {
    let em = tf_expm1(abs(x));
    var r = 0.5 * (em + tf_div(em, em + 1.0));
    if (em > 3.0e38) {
        r = TR_BIG;
    }
    return select(r, -r, x < 0.0);
}

fn tf_cosh(x: f32) -> f32 {
    let e = tf_exp(abs(x));
    if (e > 3.0e38) {
        return TR_BIG;
    }
    return 0.5 * (e + tf_div(1.0, e));
}

// ---- komplexes double-float (TC2) ------------------------------------------------------------

struct TC2 {
    re: vec2<f32>,
    im: vec2<f32>,
}

fn tc2_add(a: TC2, b: TC2) -> TC2 {
    return TC2(df_add(a.re, b.re), df_add(a.im, b.im));
}

fn tc2_sub(a: TC2, b: TC2) -> TC2 {
    return TC2(df_sub(a.re, b.re), df_sub(a.im, b.im));
}

fn tc2_neg(a: TC2) -> TC2 {
    return TC2(-a.re, -a.im);
}

fn tc2_mul(a: TC2, b: TC2) -> TC2 {
    return TC2(df_sub(df_mul(a.re, b.re), df_mul(a.im, b.im)), df_add(df_mul(a.re, b.im), df_mul(a.im, b.re)));
}

fn tc2_sqr(a: TC2) -> TC2 {
    return TC2(df_mul(df_add(a.re, a.im), df_sub(a.re, a.im)), df_mul(a.re, a.im) * 2.0);
}

// a · k (k reell, DF)
fn tc2_scale(a: TC2, k: vec2<f32>) -> TC2 {
    return TC2(df_mul(a.re, k), df_mul(a.im, k));
}

// i·a
fn tc2_muli(a: TC2) -> TC2 {
    return TC2(-a.im, a.re);
}

fn tc2_one() -> TC2 {
    return TC2(vec2<f32>(1.0, 0.0), vec2<f32>(0.0));
}

// |a| grob (f32, für Fallunterscheidungen)
fn tc2_absf(a: TC2) -> f32 {
    return length(vec2<f32>(a.re.x, a.im.x));
}

// a / b (b ≠ 0), b vorher mit einer Zweierpotenz normiert (kein Über-/Unterlauf von |b|²)
fn tc2_div(a: TC2, b: TC2) -> TC2 {
    let e = exp_of(max(abs(b.re.x), abs(b.im.x)));
    let s = p2n(e);
    let br = b.re * s;
    let bi = b.im * s;
    let q = df_add(df_mul(br, br), df_mul(bi, bi));
    let nr = df_add(df_mul(a.re, br), df_mul(a.im, bi));
    let ni = df_sub(df_mul(a.im, br), df_mul(a.re, bi));
    return TC2(df_div(nr, q) * s, df_div(ni, q) * s);
}

// Σ_{n<cnt} s_n·t^n/(2n+off)! (komplexes t, Vorzeichen wie td_fser)
fn tc_fser(t: TC2, cnt: i32, off: i32, alt: bool) -> TC2 {
    var acc = TC2(vec2<f32>(0.0), vec2<f32>(0.0));
    for (var n = cnt - 1; n >= 0; n = n - 1) {
        var c = tr_ifact(2 * n + off);
        if (alt && (n & 1) == 0) {
            c = -c;
        }
        let p = tc2_mul(acc, t);
        acc = TC2(df_add(c, p.re), p.im);
    }
    return acc;
}

fn tc_eser(z: TC2, cnt: i32) -> TC2 {
    var acc = TC2(vec2<f32>(0.0), vec2<f32>(0.0));
    for (var n = cnt - 1; n >= 0; n = n - 1) {
        let p = tc2_mul(acc, z);
        acc = TC2(df_add(tr_ifact(n + 1), p.re), p.im);
    }
    return acc;
}

fn tc_lser(t: TC2, cnt: i32) -> TC2 {
    var acc = TC2(vec2<f32>(0.0), vec2<f32>(0.0));
    for (var n = cnt - 1; n >= 0; n = n - 1) {
        let p = tc2_mul(acc, t);
        acc = TC2(df_add(tr_iodd(n + 1), p.re), p.im);
    }
    return acc;
}

// sin z, cos z: (sin a cosh b, cos a sinh b), (cos a cosh b, −sin a sinh b)
struct TC2P {
    a: TC2,
    b: TC2,
}

fn tc_sincos(z: TC2) -> TC2P {
    let sc = td_sincos(z.re);
    let hc = td_sinhcosh(z.im);
    let s = TC2(df_mul(sc.xy, hc.zw), df_mul(sc.zw, hc.xy));
    let c = TC2(df_mul(sc.zw, hc.zw), -df_mul(sc.xy, hc.xy));
    return TC2P(s, c);
}

fn tc_sin(z: TC2) -> TC2 {
    return tc_sincos(z).a;
}

fn tc_cos(z: TC2) -> TC2 {
    return tc_sincos(z).b;
}

// sinh z = −i·sin(iz), cosh z = cos(iz): (sinh a cos b, cosh a sin b), (cosh a cos b, sinh a sin b)
fn tc_sinhcosh(z: TC2) -> TC2P {
    let hc = td_sinhcosh(z.re);
    let sc = td_sincos(z.im);
    let sh = TC2(df_mul(hc.xy, sc.zw), df_mul(hc.zw, sc.xy));
    let ch = TC2(df_mul(hc.zw, sc.zw), df_mul(hc.xy, sc.xy));
    return TC2P(sh, ch);
}

fn tc_sinh(z: TC2) -> TC2 {
    return tc_sinhcosh(z).a;
}

fn tc_cosh(z: TC2) -> TC2 {
    return tc_sinhcosh(z).b;
}

struct TCExp {
    m: TC2,
    k: i32,
}

// e^z = m·2^k (ohne Über-/Unterlauf)
fn tc_exp_parts(z: TC2) -> TCExp {
    let p = td_exp_parts(z.re);
    let sc = td_sincos(z.im);
    return TCExp(TC2(df_mul(p.m, sc.zw), df_mul(p.m, sc.xy)), p.k);
}

fn tc_exp(z: TC2) -> TC2 {
    let p = tc_exp_parts(z);
    return TC2(tr_ldexp(p.m.re, p.k), tr_ldexp(p.m.im, p.k));
}

// e^z − 1 = (expm1(a)·cos b + cosm1(b)) + i·e^a·sin b
fn tc_expm1(z: TC2) -> TC2 {
    let sc = td_sincos(z.im);
    let em = td_expm1(z.re);
    let re = df_add(df_mul(em, sc.zw), td_cosm1(z.im));
    let im = df_mul(df_add(em, vec2<f32>(1.0, 0.0)), sc.xy);
    return TC2(re, im);
}

// Hauptwert Log z = ln|z| + i·Arg z (z ≠ 0)
fn tc_log(z: TC2) -> TC2 {
    let e = exp_of(max(abs(z.re.x), abs(z.im.x)));
    let s = p2n(e);
    let a = z.re * s;
    let b = z.im * s;
    let n = df_add(df_mul(a, a), df_mul(b, b));
    let ef = f32(e);
    var l = df_add(two_prod(ef, TR_LN2_0), two_prod(ef, TR_LN2_1));
    l = df_add(l, td_log(n) * 0.5);
    return TC2(l, td_atan2(z.im, z.re));
}

// Log(1 + z) = ½·log1p(2a + a² + b²) + i·atan2(b, 1 + a), relativ genau für kleine z
fn tc_log1p(z: TC2) -> TC2 {
    let t = df_add(df_mul(z.re, df_add(vec2<f32>(2.0, 0.0), z.re)), df_mul(z.im, z.im));
    if (t.x < -0.5) {
        // |1 + z| klein: 1 + z ist in DF exakt, ln|1 + z|² direkt (sonst Auslöschung in 1 + t)
        return tc_log(TC2(df_add(vec2<f32>(1.0, 0.0), z.re), z.im));
    }
    let re = td_log1p(t) * 0.5;
    let im = td_atan2(z.im, df_add(vec2<f32>(1.0, 0.0), z.re));
    return TC2(re, im);
}

// sin(z)/z (1 bei z = 0), relativ genau
fn tc_sinc(z: TC2) -> TC2 {
    if (tc2_absf(z) < 0.5) {
        let t = tc2_sqr(z);
        let s = tc_fser(t, tr_fcount(tc2_absf(t), 3, 10), 3, true);
        let p = tc2_mul(t, s);
        return TC2(df_add(vec2<f32>(1.0, 0.0), p.re), p.im);
    }
    return tc2_div(tc_sin(z), z);
}

// sinh(z)/z = sinc(iz)
fn tc_shc(z: TC2) -> TC2 {
    return tc_sinc(tc2_muli(z));
}

// expm1(z)/z (1 bei z = 0)
fn tc_expm1c(z: TC2) -> TC2 {
    if (tc2_absf(z) < 0.5) {
        return tc_eser(z, tr_ecount(tc2_absf(z), 18));
    }
    return tc2_div(tc_expm1(z), z);
}

// log1p(z)/z (1 bei z = 0): (2/(2+z))·(1 + t·Σ t^n/(2n+3)), s = z/(2+z), t = s²
fn tc_log1pc(z: TC2) -> TC2 {
    if (tc2_absf(z) < 0.5) {
        let d = TC2(df_add(vec2<f32>(2.0, 0.0), z.re), z.im);
        let s = tc2_div(z, d);
        let t = tc2_sqr(s);
        let p = tc2_mul(t, tc_lser(t, tr_lcount(tc2_absf(t), 20)));
        let l = TC2(df_add(vec2<f32>(2.0, 0.0), p.re * 2.0), p.im * 2.0);
        return tc2_div(l, d);
    }
    return tc2_div(tc_log1p(z), z);
}

// (cos z − 1)/z² = −½·sinc²(z/2) (−½ bei z = 0)
fn tc_cosm1c(z: TC2) -> TC2 {
    let s = tc_sinc(TC2(z.re * 0.5, z.im * 0.5));
    let q = tc2_sqr(s);
    return TC2(q.re * -0.5, q.im * -0.5);
}

// (cosh z − 1)/z² = ½·shc²(z/2)
fn tc_coshm1c(z: TC2) -> TC2 {
    let s = tc_shc(TC2(z.re * 0.5, z.im * 0.5));
    let q = tc2_sqr(s);
    return TC2(q.re * 0.5, q.im * 0.5);
}

// ---- komplexes double-float mit Exponent (CD): relative Funktionen der Pixelabweichung --------
// Für |d| < 2^-24 reichen die ersten Reihenglieder (Rest < 2^-96); d² darf dabei unterlaufen
// (sein Beitrag ist dann kleiner als jede Rundung). Sonst Auswertung in TC2.

// floatexp-Paare (arith.wgsl) → CD (für IR-Knoten `CRel` im langsamen Weg)
fn tcd_of_rf(x: RF, y: RF) -> CD {
    let e = max(x.e, y.e);
    return cd_norm(vec2<f32>(x.m * p2(max(x.e - e, -126)), 0.0), vec2<f32>(y.m * p2(max(y.e - e, -126)), 0.0), e);
}

fn tcd_of_rd(x: RD, y: RD) -> CD {
    let e = max(x.e, y.e);
    return cd_norm(x.v * p2(max(x.e - e, -126)), y.v * p2(max(y.e - e, -126)), e);
}

// CD → TC2 (Wert ausmultipliziert; nur für Exponenten über −120 sinnvoll, darunter → 0)
fn tc2_of_cd(a: CD) -> TC2 {
    let s = p2c(a.e);
    let ok = a.e >= -120;
    let s2 = select(0.0, s, ok);
    return TC2(a.x * s2, a.y * s2);
}

fn cd_of_tc2(a: TC2) -> CD {
    return cd_norm(a.re, a.im, 0);
}

// sin(d)/d
fn tcd_sinc(d: CD) -> TC2 {
    if (d.e < -24) {
        let t = tc2_of_cd(cd_mul(d, d));
        return TC2(df_add(vec2<f32>(1.0, 0.0), df_mulk(t.re, -0.16666667)), df_mulk(t.im, -0.16666667));
    }
    return tc_sinc(tc2_of_cd(d));
}

// sinh(d)/d
fn tcd_shc(d: CD) -> TC2 {
    if (d.e < -24) {
        let t = tc2_of_cd(cd_mul(d, d));
        return TC2(df_add(vec2<f32>(1.0, 0.0), df_mulk(t.re, 0.16666667)), df_mulk(t.im, 0.16666667));
    }
    return tc_shc(tc2_of_cd(d));
}

// expm1(d)/d
fn tcd_expm1c(d: CD) -> TC2 {
    if (d.e < -24) {
        let h = tc2_of_cd(d);
        let t = tc2_of_cd(cd_mul(d, d));
        let re = df_add(vec2<f32>(1.0, 0.0), df_add(h.re * 0.5, df_mulk(t.re, 0.16666667)));
        return TC2(re, df_add(h.im * 0.5, df_mulk(t.im, 0.16666667)));
    }
    return tc_expm1c(tc2_of_cd(d));
}

// log1p(d)/d
fn tcd_log1pc(d: CD) -> TC2 {
    if (d.e < -24) {
        let h = tc2_of_cd(d);
        let t = tc2_of_cd(cd_mul(d, d));
        let re = df_add(vec2<f32>(1.0, 0.0), df_add(h.re * -0.5, df_mulk(t.re, 0.33333334)));
        return TC2(re, df_add(h.im * -0.5, df_mulk(t.im, 0.33333334)));
    }
    return tc_log1pc(tc2_of_cd(d));
}

// (cos d − 1)/d²
fn tcd_cosm1c(d: CD) -> TC2 {
    if (d.e < -24) {
        let t = tc2_of_cd(cd_mul(d, d));
        return TC2(df_add(vec2<f32>(-0.5, 0.0), df_mulk(t.re, 0.041666668)), df_mulk(t.im, 0.041666668));
    }
    return tc_cosm1c(tc2_of_cd(d));
}

// (cosh d − 1)/d²
fn tcd_coshm1c(d: CD) -> TC2 {
    if (d.e < -24) {
        let t = tc2_of_cd(cd_mul(d, d));
        return TC2(df_add(vec2<f32>(0.5, 0.0), df_mulk(t.re, 0.041666668)), df_mulk(t.im, 0.041666668));
    }
    return tc_coshm1c(tc2_of_cd(d));
}

// Log d für d mit Exponent (d ≠ 0): ln|m| + e·ln 2 + i·Arg m
fn tcd_log(d: CD) -> TC2 {
    let l = tc_log(TC2(d.x, d.y));
    let ef = f32(d.e);
    var re = df_add(two_prod(ef, TR_LN2_0), two_prod(ef, TR_LN2_1));
    re = df_add(re, l.re);
    return TC2(re, l.im);
}

// e^z als CD (Exponent statt Über-/Unterlauf)
fn tcd_exp(z: TC2) -> CD {
    let p = tc_exp_parts(z);
    return cd_norm(p.m.re, p.m.im, p.k);
}

// ---- Tabellen (erzeugt aus Festkomma mit 256 Bit: 1/n!, 1/(2n+1), atan(j/8) als DF) ----------
fn tr_ifact(n: i32) -> vec2<f32> {
    switch n {
        case 0: { return vec2<f32>(1.00000000000000000e+00, 0.00000000000000000e+00); }
        case 1: { return vec2<f32>(1.00000000000000000e+00, 0.00000000000000000e+00); }
        case 2: { return vec2<f32>(5.00000000000000000e-01, 0.00000000000000000e+00); }
        case 3: { return vec2<f32>(1.66666671633720398e-01, -4.96705387931228870e-09); }
        case 4: { return vec2<f32>(4.16666679084300995e-02, -1.24176346982807218e-09); }
        case 5: { return vec2<f32>(8.33333376795053482e-03, -4.34617203337595015e-10); }
        case 6: { return vec2<f32>(1.38888892251998186e-03, -3.36310944371032150e-11); }
        case 7: { return vec2<f32>(1.98412701138295233e-04, -2.72559687493345582e-12); }
        case 8: { return vec2<f32>(2.48015876422869042e-05, -3.40699609366681977e-13); }
        case 9: { return vec2<f32>(2.75573188446287531e-06, 3.79357122429722915e-14); }
        case 10: { return vec2<f32>(2.75573199814971304e-07, -7.57511220905119492e-15); }
        case 11: { return vec2<f32>(2.50521079436794025e-08, 4.41762304464836646e-16); }
        case 12: { return vec2<f32>(2.08767558795841524e-09, 1.10828398092043424e-16); }
        case 13: { return vec2<f32>(1.60590443720742826e-10, -5.35252651156272563e-18); }
        case 14: { return vec2<f32>(1.14707453605089604e-11, 2.37220768923123805e-19); }
        case 15: { return vec2<f32>(7.64716360981271270e-13, 1.22007104711782877e-20); }
        case 16: { return vec2<f32>(4.77947725613294544e-14, 7.62544404448642983e-22); }
        case 17: { return vec2<f32>(2.81145735896637036e-15, -1.04620847397636578e-22); }
        case 18: { return vec2<f32>(1.56192068145415131e-16, 1.54044714659419928e-24); }
        case 19: { return vec2<f32>(8.22063507847652135e-18, 1.68147809685589804e-25); }
        case 20: { return vec2<f32>(4.11031759093704896e-19, 3.23751173286026499e-27); }
        case 21: { return vec2<f32>(7.04351658666233616e-20, -2.04858202252355921e-27); }
        default: { return vec2<f32>(0.0); }
    }
}
fn tr_iodd(n: i32) -> vec2<f32> {
    switch n {
        case 0: { return vec2<f32>(1.00000000000000000e+00, 0.00000000000000000e+00); }
        case 1: { return vec2<f32>(3.33333343267440796e-01, -9.93410775862457740e-09); }
        case 2: { return vec2<f32>(2.00000002980232239e-01, -2.98023228317845224e-09); }
        case 3: { return vec2<f32>(1.42857149243354797e-01, -6.38621200366173980e-09); }
        case 4: { return vec2<f32>(1.11111111938953400e-01, -8.27842294714997706e-10); }
        case 5: { return vec2<f32>(9.09090936183929443e-02, -2.70930211598852111e-09); }
        case 6: { return vec2<f32>(7.69230797886848450e-02, -2.86560797313484272e-09); }
        case 7: { return vec2<f32>(6.66666701436042786e-02, -3.47693762670076012e-09); }
        case 8: { return vec2<f32>(5.88235296308994293e-02, -2.19134724255276581e-10); }
        case 9: { return vec2<f32>(5.26315793395042419e-02, -3.92135823812367335e-10); }
        case 10: { return vec2<f32>(4.76190485060214996e-02, -8.86973883229558169e-10); }
        case 11: { return vec2<f32>(4.34782616794109344e-02, -8.09845746019277613e-10); }
        case 12: { return vec2<f32>(3.99999991059303284e-02, 8.94069651646844932e-10); }
        case 13: { return vec2<f32>(3.70370373129844666e-02, -2.75947431571665902e-10); }
        case 14: { return vec2<f32>(3.44827584922313690e-02, 1.28458285675314698e-10); }
        case 15: { return vec2<f32>(3.22580635547637939e-02, 9.61365209661835252e-10); }
        case 16: { return vec2<f32>(3.03030312061309814e-02, -9.03100705329507036e-10); }
        case 17: { return vec2<f32>(2.85714287310838699e-02, -1.59655302867101057e-10); }
        case 18: { return vec2<f32>(2.70270276814699173e-02, -6.54442888770034870e-10); }
        case 19: { return vec2<f32>(2.56410259753465652e-02, -3.34320932049436692e-10); }
        case 20: { return vec2<f32>(2.43902429938316345e-02, 9.08607411531647813e-10); }
        case 21: { return vec2<f32>(2.32558138668537140e-02, 8.66346577810261920e-11); }
        case 22: { return vec2<f32>(2.22222227603197098e-02, -5.38097510993651440e-10); }
        case 23: { return vec2<f32>(2.12765950709581375e-02, 6.73722688748767951e-10); }
        case 24: { return vec2<f32>(2.04081628471612930e-02, 4.18144824321231567e-10); }
        default: { return vec2<f32>(0.0); }
    }
}
fn tr_atan_tab(j: i32) -> vec2<f32> {
    switch j {
        case 0: { return vec2<f32>(0.0); }
        case 1: { return vec2<f32>(1.24354995787143707e-01, -1.24038224136313602e-09); }
        case 2: { return vec2<f32>(2.44978666305541992e-01, -3.17867776544744629e-09); }
        case 3: { return vec2<f32>(3.58770668506622314e-01, 1.76394987505545942e-09); }
        case 4: { return vec2<f32>(4.63647603988647461e-01, 5.01215868808913001e-09); }
        case 5: { return vec2<f32>(5.58599293231964111e-01, 2.21115978860098039e-08); }
        case 6: { return vec2<f32>(6.43501102924346924e-01, 5.86893733611759671e-09); }
        case 7: { return vec2<f32>(7.18829989433288574e-01, 1.01883355085874427e-08); }
        case 8: { return vec2<f32>(7.85398185253143311e-01, -2.18556941433689644e-08); }
        default: { return vec2<f32>(0.0); }
    }
}
