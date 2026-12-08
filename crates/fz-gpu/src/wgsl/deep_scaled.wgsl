// ---------------------------------------------------------------------------------------------
// Deep-Kernel mit umskalierter Abweichung (Typen f32r, fexp, dfexp; optional BLA und DE).
//
// δz = w · 2^ep mit einem Exponenten ep pro Pixel, der nur selten nachgeführt wird. Der
// schnelle Schritt `delta_fast` rechnet in der Arithmetik A (f32 oder double-float) ohne
// Exponenten; Größen vom Grad g sind als v·2^(g·ep) gespeichert (ir.rs). Der langsame Schritt
// `delta_slow` rechnet exakt in floatexp (FE = RF oder RD), wenn A einen Term nicht darstellen
// kann:
//   - die Referenz ist klein (Exponent < ZMIN_E; bei Betragsformeln je Komponente ZMIN_COMP),
//   - ep < -100 (Terme höheren Grades unterlaufen) und Z ist nicht viel größer als δz,
//   - δc ist mehr als 2^100-mal größer als δz.
// BLA-Sprünge (z ← A·z + B·c) und Rebasing laufen in komplexem bzw. reellem floatexp.
// Flucht- und Rebasing-Test im skalierten Raum über die hi-Teile.
//
// Vom Generator (codegen.rs) davor gesetzt: alias A/FE/CX, struct ORB/BLE, Bindings 1 und 7,
// die Zugriffsfunktionen (orb_*, bla_*, a_*, fe_*, cx_*), pixel_c, Konstanten ZMIN_E,
// ZMIN_COMP, ABS_FORMULA, SIG, FORCE_SLOW, HAS_BLA, JULIA, LAMBDA_ESC, und delta_fast/delta_slow.
//
// Referenzsatz (ADR 005): m ist der globale Index im Orbitpuffer; Spurende über track_last(m),
// Rebasing auf P.rb.x (Julia: Anfang des kritischen Orbits). Julia-Modus: pixel_c liefert δz₀,
// δc = 0; vor dem ersten Schritt Flucht- und Rebasing-Test für z₀. Lambda (LAMBDA_ESC): Flucht über
// z = ½ − w/c mit 1/c je Pixel (Parameterebene) bzw. 1/k (Julia, P.lam).
//
// P5 (docs/entwurf/v2-funktionen.md §1, §8):
// - Innenerkennung (Merkmal INTERIOR): |D|² = dim·2^die mit D = ∂z_n/∂z_1, Schritt
//   |D|² ← d²·|z|^{2(d−1)}·|D|² (aus |z|² der vollen Bahn, wie im Flucht-Test), Sprung |D|² ← |A|²·|D|²;
//   innen, sobald |D|² < 2^-20 (F_INTERIOR | F_INTERIOR_EARLY, n = Iteration der Erkennung).
// - Zyklus-Schleife (P.st.z ≠ 0xffffffff): am Ende der Startspur δz ← δz + Δ, m ← n₀ statt Rebasing.
// - Strom (P.st.y = 0): nur Z_0 … Z_{avail−1} liegen vor (avail = P.st.x). Ein Schritt bei m braucht
//   Z_{m+1}; sonst parkt das Pixel (Zustand bleibt, keep). Ein BLA-Knoten, der noch nicht gebaut ist,
//   parkt ebenfalls (sonst wiche der Sprung von der Rechnung nacheinander ab: bitgleich).
//   Ohne Strom ist P.st.y = 1 und P.last der wahre Endindex.
// ---------------------------------------------------------------------------------------------

struct W2 {
    x: A,
    y: A,
}

struct FE2 {
    x: FE,
    y: FE,
}

struct WE {
    w: W2,
    ep: i32,
}

struct ST {
    dm: vec2<f32>, // Ableitung D (Mantisse, DE)
    wx: A,
    wy: A,
    ep: i32,
    n: u32,
    m: u32,
    de: i32,       // Ableitung D (Exponent)
//@ST_EXTRA
}

// |z|² der vollen Bahn als Mantisse in [0.5, 1) und Exponent (Innenerkennung)
struct ZL {
    m: f32,
    e: i32,
}

fn zl_norm(v: f32, e: i32) -> ZL {
    if (v == 0.0) {
        return ZL(0.0, ZE);
    }
    let k = exp_of(v);
    return ZL(v * p2n(clamp(k, -127, 126)), e + k);
}

// |D|² ← |D|²·f (f = Mantisse eines Faktors), normiert; e2 = Zweierexponent des Faktors
fn di_mul(di: ZL, f: f32, e2: i32) -> ZL {
    let v = di.m * f;
    if (v == 0.0) {
        return ZL(0.0, ZE);
    }
    let k = exp_of(v);
    return ZL(v * p2n(clamp(k, -127, 126)), di.e + e2 + k);
}

// Schritt der Innenerkennung: |f'(z)|² = d²·(|z|²)^{d−1}
fn di_step(di: ZL, zl: ZL) -> ZL {
    var f = zl.m;
    for (var i = 2; i < DEG; i = i + 1) {
        f = f * zl.m;
    }
    return di_mul(di, f * f32(DEG * DEG), (DEG - 1) * zl.e);
}

fn has_loop(m: u32) -> bool {
    return P.st.z != 0xffffffffu && !on_track1(m);
}

//@STRIPE_FNS


var<private> SC1: f32;
var<private> SC2: f32;
var<private> SC3: f32;
var<private> SC4: f32;
var<private> EPV: i32;

const UP_MAX: f32 = 1.2676506002282294e30; // 2^100
const W_HI: f32 = 1048576.0;                // 2^20 (Grenze für |w|, größere Komponente)
const W_LO: f32 = 9.5367431640625e-7;       // 2^-20

fn set_scale(ep: i32) {
    SC1 = p2c(ep);
    SC2 = p2c(2 * ep);
    SC3 = p2c(3 * ep);
    SC4 = p2c(4 * ep);
    EPV = ep;
}

// Referenzwert (Grad 0) in Grad 1 umrechnen: v · 2^-ep, gekappt bei ±2^100
fn up_f(v: f32) -> f32 {
    if (v == 0.0) {
        return 0.0;
    }
    let k = exp_of(v) - EPV;
    if (k > 100) {
        return select(-UP_MAX, UP_MAX, v > 0.0);
    }
    if (k < -120) {
        return 0.0;
    }
    // 2^-EPV in zwei Faktoren (EPV kann kleiner als -127 sein), ohne Negation (FXC)
    let s1 = clamp(EPV, -127, 126);
    return v * p2n(s1) * p2n(clamp(EPV - s1, -127, 126));
}

fn up_d(v: vec2<f32>) -> vec2<f32> {
    if (v.x == 0.0) {
        return vec2<f32>(0.0);
    }
    let k = exp_of(v.x) - EPV;
    if (k > 100) {
        return vec2<f32>(select(-UP_MAX, UP_MAX, v.x > 0.0), 0.0);
    }
    if (k < -120) {
        return vec2<f32>(0.0);
    }
    // 2^-EPV in zwei Faktoren (EPV kann kleiner als -127 sein), ohne Negation (FXC)
    let s1 = clamp(EPV, -127, 126);
    return v * p2n(s1) * p2n(clamp(EPV - s1, -127, 126));
}

fn w_from(rx: FE, ry: FE) -> WE {
    let e = max(rx.e, ry.e);
    return WE(W2(a_from_fe(rx, e), a_from_fe(ry, e)), e);
}

// |δz|² < r² mit |δz|² = wn · 2^(2 ep), r² = rm · 2^re
fn bla_below(wn: f32, ep: i32, rm: f32, re: i32) -> bool {
    if (rm <= 0.0) {
        return false;
    }
    if (wn == 0.0) {
        return true;
    }
    let d = 2 * ep - re;
    if (d > 64) {
        return false;
    }
    if (d < -64) {
        return true;
    }
    return wn * p2(d) < rm;
}

//@DELTA_FAST

//@DELTA_SLOW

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
    let pc = pixel_c(p);
    // Julia-Modus: pixel_c ist δz₀, der Parameter ist fest (δc = 0)
    var cxc = pc;
    if (JULIA) {
        cxc = cx_zero();
    }
    let cfa = cx_split(cxc);
    let cfe = cxc.e;
    let budget = P.budget;
    let maxit = P.maxiter;
    let de_on = (P.flags & PF_DE) != 0u;
    // Lambda: 1/c für den Fluchttest
    var ic = P.lam.xy;
    if (LAMBDA_ESC && !JULIA) {
        let cp = pixel_cfull(p);
        ic = vec2<f32>(cp.x, -cp.y) / dot(cp, cp);
    }
    var w = W2(s.wx, s.wy);
    var ep = s.ep;
    var n = s.n;
    var m = s.m;
    var dd = cf_norm(s.dm, s.de);
    var fin = 0u;
    var lnx = 0.0;
    // Innenerkennung: |D|² und |z|² der vollen Bahn vor dem nächsten Schritt
    var di = ZL(0.5, 1);
    var zl = ZL(0.0, ZE);
    // Stripe (P5 §5): gleitender Wert bzw. Summe und letztes t
    var ss = 0.0;
    var tl = 0.5;
//@ST_LOAD
    // Strom: Orbit erst bis avail − 1 da, Tabelle unvollständig (parken statt abweichen)
    let streaming = P.st.y == 0u;
    let avail = P.st.x;
    if (n == 0u) {
        m = 0u;
        dd = CF(vec2<f32>(0.0), ZE);
        di = ZL(0.5, 1);
        ss = 0.0;
        tl = 0.5;
        if (JULIA) {
            let we = w_from_cx(pc);
            w = we.w;
            ep = we.ep;
            // Start: z₀ = Z_0 + δz₀ kann schon entkommen sein (wie V1); Rebasing, wenn |z₀| < |δz₀|
            // oder die Startspur sofort endet
            let z0 = cx_add(orb_cx(orbit[0]), pc);
            let l2 = cx_log2_norm(z0);
            if (LAMBDA_ESC) {
                let zf = cx_f32(z0);
                let zl = lambda_norm(zf, ic);
                if (zl > P.esc.x) {
                    fin = 1u;
                    lnx = log(zl);
                }
            } else if (l2 > log2(P.esc.x)) {
                fin = 1u;
                lnx = l2 * LN2;
            }
            if (fin == 0u && (track_last(0u) == 0u || l2 < cx_log2_norm(pc))) {
                let wz = w_from_cx(z0);
                w = wz.w;
                ep = wz.ep;
                m = P.rb.x;
            }
        } else {
            w = W2(a_zero(), a_zero());
            ep = cfe;
        }
    }
    set_scale(ep);
    var cs = W2(a_from_fe(cfa.x, ep), a_from_fe(cfa.y, ep));
    var lastk = track_last(m);
    var zo = orbit[min(m, lastk)];
    if (INTERIOR) {
        // |z|² der vollen Bahn am aktuellen Index (wie im Flucht-Test unten)
        let zh0 = orb_hi(zo);
        let d0 = orb_e(zo) - ep;
        if (d0 > 60) {
            zl = zl_norm(dot(zh0, zh0), 2 * orb_e(zo));
        } else {
            let xs0 = zh0 * p2(max(d0, -126)) + vec2<f32>(a_hi(w.x), a_hi(w.y));
            zl = zl_norm(dot(xs0, xs0), 2 * ep);
        }
    }
    var it = 0u;
    var nslow = 0u;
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
        var blen = 0u;
        var bq = 0u;
        var park = false;
        let t1 = on_track1(m);
        let tb = track_base(m);
        let nlev = select(P.nlevels, P.tr.z, t1);
        if (HAS_BLA && nlev > 0u && m > tb) {
            // Tabelle (fz_core::BlaTable) der Spur: Ebene k springt 2^(min_level+k), Eintrag i
            // beginnt bei m = 1 + i·2^(min_level+k) (relativ zum Spuranfang). Suche von unten bis
            // zum ersten ungültigen Radius.
            let wh0 = vec2<f32>(a_hi(w.x), a_hi(w.y));
            let wn0 = dot(wh0, wh0);
            let rest = maxit - n;
            let j0 = m - tb - 1u;
            let minl = select(P.min_level, P.tr.w, t1);
            var lv = 0u;
            loop {
                if (lv >= nlev) {
                    break;
                }
                let lg = minl + lv;
                if (lg > 30u) {
                    break;
                }
                let len = 1u << lg;
                if ((j0 & (len - 1u)) != 0u || len > rest || m + len > lastk) {
                    break;
                }
                var hdr = P.bla[lv / 2u];
                if (t1) {
                    hdr = P.bla1[lv / 2u];
                }
                let odd = (lv & 1u) == 1u;
                let off = select(hdr.x, hdr.z, odd);
                let cnt = select(hdr.y, hdr.w, odd);
                let idx = j0 >> lg;
                if (idx >= cnt) {
                    // Strom: Knoten noch nicht gebaut → parken (bitgleich zur Rechnung nacheinander)
                    park = streaming && !t1;
                    break;
                }
                let q = off + idx;
                if (!bla_below(wn0, ep, bla_rm(q), bla_re(q))) {
                    break;
                }
                bq = q;
                blen = len;
                lv = lv + 1u;
            }
        }
        if (park) {
            break;
        }
        let jumped = blen > 0u;
        if (blen > 0u) {
            if (STRIPE) {
                // Sprung: P_{m+l} − (1 − α)^l·P_m aus dem Orbit (im Sprung folgt das Pixel der Referenz)
                let dl = pow(P.sx.y, f32(blen));
                ss = dl * ss + (orb_sp(orbit[m + blen]) - dl * orb_sp(orbit[m]));
            }
//@BLA_JUMP
            if (de_on) {
                dd = cf_add(cf_mul(bla_a_cf(bq), dd), bla_b_cf(bq));
            }
            if (INTERIOR) {
                let ia = bla_a_cf(bq);
                di = di_mul(di, dot(ia.m, ia.m), 2 * ia.e);
            }
            m = m + blen;
            n = n + blen;
        } else {
            // Strom: der Schritt braucht Z_{m+1}
            if (streaming && !t1 && m + 1u >= avail) {
                break;
            }
            if (INTERIOR && (n > 0u || JULIA)) {
                di = di_step(di, zl);
            }
            //@DE_STEP
            let zx = orb_ex(zo);
            let zy = orb_ey(zo);
            let ze = max(zx, zy);
            // Z = 0 exakt (m = 0 nach dem Rebasing): der schnelle Schritt ist exakt, solange die
            // Faktoren 2^(k·ep) nicht unterlaufen
            let zero = !orb_nzx(zo) && !orb_nzy(zo);
            var small = ze < ZMIN_E && !(zero && ep >= ZMIN_E);
            if (ABS_FORMULA) {
                small = small || (orb_nzx(zo) && zx < ZMIN_COMP) || (orb_nzy(zo) && zy < ZMIN_COMP);
            }
            if (FORCE_SLOW || small || (ep < -100 && ze < ep + SIG) || cfe - ep > 100) {
                let r = delta_slow(orb_x_fe(zo), orb_y_fe(zo), fe_from_a(w.x, ep), fe_from_a(w.y, ep), cfa.x, cfa.y);
                let we = w_from(r.x, r.y);
                w = we.w;
                ep = we.ep;
                nslow = nslow + 1u;
            } else {
                w = delta_fast(orb_x_a(zo), orb_y_a(zo), w.x, w.y, cs.x, cs.y);
            }
            m = m + 1u;
            n = n + 1u;
        }
        it = it + 1u;
        // Umskalieren, sobald |w| (größere Komponente) [2^-20, 2^20] verlässt – vor Flucht-,
        // Rebasing- und BLA-Test. Nicht über |w|²: Das läuft für |w| < 2^-63 in f32 unter (etwa nach
        // dem schnellen Schritt bei Z = 0: w' = w²·2^ep) und galt dann als δz = 0, womit jeder
        // BLA-Sprung gültig war (Ringfehler in der Tiefe, docs/messungen/gpu-kern.md).
        let wa = max(abs(a_hi(w.x)), abs(a_hi(w.y)));
        if (wa > W_HI || (wa < W_LO && wa > 0.0)) {
            let we = w_from(fe_from_a(w.x, ep), fe_from_a(w.y, ep));
            w = we.w;
            ep = we.ep;
        }
        if (ep != EPV) {
            set_scale(ep);
            cs = W2(a_from_fe(cfa.x, ep), a_from_fe(cfa.y, ep));
        }
        zo = orbit[min(m, lastk)];
        let zh = orb_hi(zo);
        let ze = orb_e(zo);
        let d = ze - ep;
        let wh = vec2<f32>(a_hi(w.x), a_hi(w.y));
        let wn = dot(wh, wh);
        if (STRIPE) {
            // Richtung der vollen Bahn (wie im Flucht-Test): skaliert xs bzw. Z allein
            var dir = zh;
            if (d <= 60) {
                dir = zh * p2(max(d, -126)) + wh;
            }
            tl = stripe_t(dir);
            if (!jumped) {
                ss = ss * P.sx.y + P.sx.z * tl;
            }
        }
        let at_end = m >= lastk;
        var reb = false;
        if (LAMBDA_ESC) {
            // Flucht über z = ½ − w/c (volle Bahn in f32), Rebasing-Test wie sonst
            let wf = zh * p2c(ze) + wh * p2c(ep);
            let zl = lambda_norm(wf, ic);
            if (zl > P.esc.x) {
                fin = 1u;
                lnx = log(zl);
                break;
            }
            if (d <= 60) {
                let xs = zh * p2(max(d, -126)) + wh;
                if (dot(xs, xs) < wn) {
                    reb = true;
                }
            }
        } else if (d > 60) {
            // |Z| ≫ |δz|: Fluchttest mit Z allein, kein Rebasing möglich
            let zf = zh * p2(clamp(ze, -126, 127));
            let xn = dot(zf, zf);
            if (xn > P.esc.x) {
                fin = 1u;
                lnx = log(xn);
                break;
            }
        } else {
            let xs = zh * p2(max(d, -126)) + wh;
            let xns = dot(xs, xs);
            // |z|² = xns · 2^(2 ep) > R² (SC2 = 2^(2 ep) exakt; früher Schwelle R²·2^(-2 ep), die bei
            // ep < -50 gekappt war und |Z| in (R, 2^10) um einen Schritt zu spät entkommen ließ)
            if (xns * SC2 > P.esc.x) {
                fin = 1u;
                lnx = log(xns) + f32(2 * ep) * LN2;
                break;
            }
            if (xns < wn) {
                reb = true;
            }
        }
        if (INTERIOR) {
            // innen, sobald |D|² < 2^-20 (di.m in [0.5, 1))
            if (di.e <= -20) {
                fin = 3u;
                break;
            }
            if (d > 60) {
                zl = zl_norm(dot(zh, zh), 2 * ze);
            } else {
                let xs1 = zh * p2(max(d, -126)) + wh;
                zl = zl_norm(dot(xs1, xs1), 2 * ep);
            }
        }
        if (at_end && !reb && has_loop(m)) {
            // Zyklus-Schleife: z = Z_E + δz = Z_{n₀} + (δz + Δ), exakt in floatexp
            let we = w_from(fe_add_(fe_from_a(w.x, ep), loop_dx()), fe_add_(fe_from_a(w.y, ep), loop_dy()));
            w = we.w;
            ep = we.ep;
            m = P.st.z;
            lastk = track_last(m);
            zo = orbit[m];
            set_scale(ep);
            cs = W2(a_from_fe(cfa.x, ep), a_from_fe(cfa.y, ep));
        } else if (reb || at_end) {
            // δz ← Z_m + δz (exakt), m ← 0
            let we = w_from(fe_add_(orb_x_fe(zo), fe_from_a(w.x, ep)), fe_add_(orb_y_fe(zo), fe_from_a(w.y, ep)));
            w = we.w;
            ep = we.ep;
            m = P.rb.x;
            lastk = track_last(m);
            zo = orbit[m];
            set_scale(ep);
            cs = W2(a_from_fe(cfa.x, ep), a_from_fe(cfa.y, ep));
        }
    }
    if (nslow > 0u) {
        atomicAdd(&ctr.stat, nslow);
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
        s.wx = w.x;
        s.wy = w.y;
        s.ep = ep;
        s.n = n;
        s.m = m;
        s.dm = dd.m;
        s.de = dd.e;
        state[p] = s;
    }
}
