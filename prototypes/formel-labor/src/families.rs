//! Kandidaten-Generator: Familien mit Hypothesen (siehe Bericht `docs/formel-labor/bericht.md`).
//! Alles deterministisch (gleiche IDs bei jedem Lauf).

use crate::cand::*;
use crate::cx::*;
use crate::expr::*;

// ---------- bekannte Schritte (ohne + c) -----------------------------------------------------------
pub fn st_m() -> E {
    sqr(z())
}
pub fn st_bs() -> E {
    sqr(absb(z()))
}
pub fn st_tri() -> E {
    sqr(conj(z()))
}
pub fn st_cel() -> E {
    absre(sqr(z()))
}
pub fn st_buf() -> E {
    absb(sqr(z()))
}
pub fn st_perpm() -> E {
    conj(sqr(absre(z())))
}
pub fn st_perpbs() -> E {
    conj(sqr(absim(z())))
}
pub fn st_heart() -> E {
    sqr(absre(z()))
}
pub fn st_cub() -> E {
    cube(z())
}
pub fn st_bs3() -> E {
    cube(absb(z()))
}
pub fn st_tri3() -> E {
    cube(conj(z()))
}

pub fn known_steps() -> Vec<(&'static str, fn() -> E)> {
    vec![
        ("M", st_m as fn() -> E),
        ("BS", st_bs),
        ("Tri", st_tri),
        ("Cel", st_cel),
        ("Buf", st_buf),
        ("PerpM", st_perpm),
        ("PerpBS", st_perpbs),
        ("Heart", st_heart),
        ("Cub", st_cub),
        ("BS3", st_bs3),
        ("Tri3", st_tri3),
    ]
}

fn esc(step: E) -> EscSpec {
    EscSpec::simple(step)
}

fn cand(fam: &str, i: usize, note: impl Into<String>, spec: EscSpec) -> Cand {
    Cand::new(format!("{fam}-{i:03}"), fam, note, Spec::Esc(spec))
}

fn twist(kappa: f64, arg: E) -> E {
    exp(muli(kr(kappa) * arg))
}

// ---------- A: Produkt-Gedächtnis ("Fibonacci") ---------------------------------------------------
fn fam_fib(v: &mut Vec<Cand>) {
    let f = "FIB";
    let forms: Vec<(E, &str)> = vec![
        (z() * w() + c(), "z_n·z_{n-1}: Wachstum mit Goldenem Schnitt"),
        (sqr(z()) * w() + c(), "z_n²·z_{n-1}: Wachstum 1+√2"),
        (z() * w() * E::V + c(), "Tribonacci-Produkt: Wachstum 1,839"),
        (z() * conj(w()) + c(), "Produkt mit konjugiertem Gedächtnis"),
        (conj(z()) * w() + c(), "konjugiertes z mal Gedächtnis"),
        (absb(z()) * absb(w()) + c(), "Burning-Ship-Faltung im Produkt"),
        (sqr(z()) + z() * w() + c(), "z² + z·w"),
        (sqr(z()) - z() * w() + c(), "z² − z·w"),
        (kr(0.5) * (sqr(z()) + z() * w()) + c(), "Mittel aus Quadrat und Produkt"),
        (z() * sqr(w()) + c(), "z·w² (Wachstum 2)"),
        (sqr(z()) * conj(w()) + c(), "z²·conj(w)"),
        (absre(z() * w()) + c(), "Celtic-Faltung des Produkts"),
        (cube(z()) * w() + c(), "z³·w (Wachstum 3,30)"),
        (sqr(z() * w()) / z() + c(), "Kontrolle: z·w² über Umweg"),
        (z() * w() * kc(Cx::cis(0.6)) + c(), "gedrehtes Produkt"),
        (sqr(absb(z())) * absb(w()) / mag(z()) + c(), "BS-Produkt normiert"),
    ];
    let mut i = 0;
    for (e, note) in forms {
        for (z0, w0) in [(0.0, 0.0), (1.0, 1.0)] {
            let mut s = esc(e.clone());
            s.z0 = kr(z0);
            s.w0 = kr(w0);
            i += 1;
            v.push(cand(f, i, format!("{note}; Start ({z0},{w0})"), s));
        }
    }
}

// ---------- B: Radiusabhängige Drehung (Ikeda-artig) --------------------------------------------------
fn fam_twist(v: &mut Vec<Cand>) {
    let f = "TWIST";
    let mut i = 0;
    let mut add = |v: &mut Vec<Cand>, e: E, note: String| {
        i += 1;
        v.push(cand(f, i, note, esc(e)));
    };
    for k in [0.05, 0.1, 0.2, 0.35, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0] {
        add(v, sqr(z()) * twist(k, norm(z())) + c(), format!("z²·e^(iκ|z|²), κ={k}"));
    }
    for k in [0.5, 1.0, 2.0, 3.0, 5.0, 8.0] {
        add(v, sqr(z()) * twist(k, recip(kr(1.0) + norm(z()))) + c(), format!("Ikeda-Phase κ/(1+|z|²), κ={k}"));
    }
    for k in [0.2, 0.5, 1.0, 2.0] {
        add(v, sqr(z()) * twist(k, mag(z())) + c(), format!("z²·e^(iκ|z|), κ={k}"));
    }
    for k in [0.1, 0.3, 1.0] {
        add(v, sqr(absb(z())) * twist(k, norm(z())) + c(), format!("Burning Ship mit Twist κ={k}"));
    }
    for k in [0.1, 0.3, 1.0] {
        add(v, cube(z()) * twist(k, norm(z())) + c(), format!("z³ mit Twist κ={k}"));
    }
    for k in [0.5, 1.0, 2.0] {
        add(v, sqr(z()) * twist(k, re(z())) + c(), format!("Phase nach Re z, κ={k}"));
    }
    for k in [0.3, 1.0, 3.0] {
        add(v, sqr(z()) + c() * twist(k, norm(z())), format!("c gedreht nach |z|², κ={k}"));
    }
    for k in [0.1, 0.3, 1.0] {
        add(v, sqr(conj(z())) * twist(k, norm(z())) + c(), format!("Tricorn mit Twist κ={k}"));
    }
}

// ---------- C: Faltung + Drehung -------------------------------------------------------------------
fn fam_rot(v: &mut Vec<Cand>) {
    let f = "ROT";
    let folds: Vec<(&str, fn() -> E)> = vec![
        ("BS", st_bs as fn() -> E),
        ("Cel", st_cel),
        ("Buf", st_buf),
        ("PerpM", st_perpm),
        ("PerpBS", st_perpbs),
        ("Heart", st_heart),
        ("BS3", st_bs3),
    ];
    let mut i = 0;
    for (name, fe) in folds {
        for deg in [15.0, 30.0, 45.0, 60.0, 75.0, 90.0, 105.0, 120.0, 135.0, 150.0, 165.0, 180.0] {
            i += 1;
            v.push(cand(f, i, format!("e^(i{deg}°)·{name}(z) + c"), esc(cis_deg(deg) * fe() + c())));
        }
    }
}

// ---------- D: glatte Faltung --------------------------------------------------------------------
fn fam_soft(v: &mut Vec<Cand>) {
    let f = "SOFT";
    let mut i = 0;
    for eps in [0.02, 0.05, 0.1, 0.2, 0.4, 0.8] {
        let list: Vec<(E, &str)> = vec![
            (sqr(sabs(z(), eps)) + c(), "glattes Burning Ship"),
            (make(re(sabs(sqr(z()), eps)), im(sqr(z()))) + c(), "glattes Celtic"),
            (sabs(sqr(z()), eps) + c(), "glattes Buffalo"),
            (conj(sqr(make(re(sabs(z(), eps)), im(z())))) + c(), "glattes Perpendicular"),
        ];
        for (e, n) in list {
            i += 1;
            v.push(cand(f, i, format!("{n}, ε={eps}"), esc(e)));
        }
    }
    for eps in [0.05, 0.2, 0.5] {
        i += 1;
        v.push(cand(f, i, format!("glattes Burning Ship 3, ε={eps}"), esc(cube(sabs(z(), eps)) + c())));
    }
}

// ---------- E: Zahlensysteme (komplex / dual / split) im Wechsel ---------------------------------------
fn fam_alg(v: &mut Vec<Cand>) {
    let f = "ALG";
    let mut i = 0;
    for s in [-1.0, 0.0, -0.5] {
        i += 1;
        v.push(cand(f, i, format!("Quadrat in Algebra u²={}", -s), esc(muls(z(), z(), s) + c())));
    }
    let pairs = [(1.0, -1.0), (1.0, 0.0), (-1.0, 0.0), (1.0, -0.5), (1.0, -2.0), (0.5, -1.0), (1.0, 2.0), (1.0, 4.0)];
    let scheds: [(&str, Vec<u8>); 4] = [("AB", vec![0, 1]), ("AAB", vec![0, 0, 1]), ("ABB", vec![0, 1, 1]), ("AAAB", vec![0, 0, 0, 1])];
    for (sa, sb) in pairs {
        for (sn, sch) in scheds.iter() {
            i += 1;
            let mut s = esc(muls(z(), z(), sa) + c());
            s.steps.push(muls(z(), z(), sb) + c());
            s.schedule = sch.clone();
            v.push(cand(f, i, format!("u²={} / u²={} im Wechsel {sn}", -sa, -sb), s));
        }
    }
    // komplex und split-komplex des konjugierten z
    for (sn, sch) in scheds.iter().take(2) {
        i += 1;
        let mut s = esc(sqr(z()) + c());
        s.steps.push(muls(conj(z()), conj(z()), -1.0) + c());
        s.schedule = sch.clone();
        v.push(cand(f, i, format!("komplex / split(conj z) {sn}"), s));
    }
}

// ---------- F: Atlas der reellen quadratischen (und kubischen) Ebenenabbildungen ---------------------------
fn fam_quad(v: &mut Vec<Cand>) {
    let f = "QUAD";
    let mut rng = Rng(0x51AD_0001);
    let mut i = 0;
    for _ in 0..100 {
        let b = Cx::cis(rng.range(0.0, 6.2832)).scale(rng.range(0.0, 1.0));
        let g = Cx::cis(rng.range(0.0, 6.2832)).scale(rng.range(0.0, 1.2));
        let b = cx(r3(b.re), r3(b.im));
        let g = cx(r3(g.re), r3(g.im));
        i += 1;
        v.push(cand(f, i, format!("z² + β|z|² + γ·conj(z)², β={}, γ={}", fcx(b), fcx(g)), esc(sqr(z()) + kc(b) * norm(z()) + kc(g) * sqr(conj(z())) + c())));
    }
    for _ in 0..40 {
        let mut kk = [ZERO; 3];
        for k in kk.iter_mut() {
            let q = Cx::cis(rng.range(0.0, 6.2832)).scale(rng.range(0.0, 0.9));
            *k = cx(r3(q.re), r3(q.im));
        }
        i += 1;
        let e = cube(z()) + kc(kk[0]) * z() * norm(z()) + kc(kk[1]) * conj(z()) * norm(z()) + kc(kk[2]) * cube(conj(z())) + c();
        v.push(cand(f, i, format!("kubisch: z³ + a·z|z|² + b·conj(z)|z|² + d·conj(z)³, a={} b={} d={}", fcx(kk[0]), fcx(kk[1]), fcx(kk[2])), esc(e)));
    }
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

// ---------- G: holomorph + antiholomorph gemischt --------------------------------------------------
fn fam_mixc(v: &mut Vec<Cand>) {
    let f = "MIXC";
    let mut i = 0;
    let mut add = |v: &mut Vec<Cand>, e: E, n: String| {
        i += 1;
        v.push(cand(f, i, n, esc(e)));
    };
    for kk in [cx(0.25, 0.0), cx(0.5, 0.0), cx(0.75, 0.0), cx(1.0, 0.0), cx(0.0, 0.5), cx(-0.5, 0.0)] {
        add(v, sqr(z()) + kc(kk) * conj(z()) + c(), format!("z² + {}·conj(z)", fcx(kk)));
    }
    for kk in [cx(0.3, 0.0), cx(0.6, 0.0), cx(1.0, 0.0), cx(-0.6, 0.0), cx(0.0, 0.6), cx(1.5, 0.0)] {
        add(v, cube(z()) + kc(kk) * sqr(conj(z())) + c(), format!("z³ + {}·conj(z)²", fcx(kk)));
    }
    for kk in [0.5, 1.0, -1.0] {
        add(v, cube(z()) + kr(kk) * conj(z()) + c(), format!("z³ + {kk}·conj(z)"));
    }
    for kk in [cx(0.5, 0.0), cx(1.0, 0.0), cx(0.0, 1.0)] {
        add(v, powi(z(), 4) + kc(kk) * sqr(conj(z())) + c(), format!("z⁴ + {}·conj(z)²", fcx(kk)));
    }
    for kk in [0.3, 1.0] {
        add(v, sqr(z()) + kr(kk) * cube(conj(z())) + c(), format!("z² + {kk}·conj(z)³"));
    }
    for kk in [0.5, 1.0] {
        add(v, powi(z(), 4) + kr(kk) * cube(conj(z())) + c(), format!("z⁴ + {kk}·conj(z)³"));
    }
    add(v, powi(z(), 5) + kr(1.0) * cube(conj(z())) + c(), "z⁵ + conj(z)³".into());
}

// ---------- H: Überblendung zweier Schritte --------------------------------------------------------
fn fam_blend(v: &mut Vec<Cand>) {
    let f = "BLEND";
    let pairs: Vec<(&str, fn() -> E, &str, fn() -> E)> = vec![
        ("M", st_m as fn() -> E, "BS", st_bs as fn() -> E),
        ("M", st_m, "Tri", st_tri),
        ("M", st_m, "Cel", st_cel),
        ("BS", st_bs, "Tri", st_tri),
        ("M", st_m, "Cub", st_cub),
        ("BS", st_bs, "PerpM", st_perpm),
        ("Cel", st_cel, "Buf", st_buf),
        ("M", st_m, "Heart", st_heart),
    ];
    let mut i = 0;
    for (an, a, bn, b) in pairs {
        let ts: &[f64] = if an == "M" && bn == "BS" { &[0.1, 0.25, 0.5, 0.75, 0.9] } else { &[0.25, 0.5, 0.75] };
        for &t in ts {
            i += 1;
            v.push(cand(f, i, format!("(1−t)·{an} + t·{bn}, t={t}"), esc(kr(1.0 - t) * a() + kr(t) * b() + c())));
        }
    }
}

// ---------- I: periodische Hybride bekannter Schritte -------------------------------------------------
fn fam_hyb(v: &mut Vec<Cand>) {
    let f = "HYB";
    let ks = known_steps();
    let mut rng = Rng(0x4842_0002);
    let scheds: [(&str, Vec<u8>); 4] = [("AB", vec![0, 1]), ("AAB", vec![0, 0, 1]), ("ABB", vec![0, 1, 1]), ("AABB", vec![0, 0, 1, 1])];
    let mut i = 0;
    let mut seen = std::collections::HashSet::new();
    while i < 40 {
        let a = rng.pick(ks.len());
        let b = rng.pick(ks.len());
        let s = rng.pick(scheds.len());
        if a == b || !seen.insert((a, b, s)) {
            continue;
        }
        let mut sp = esc((ks[a].1)() + c());
        sp.steps.push((ks[b].1)() + c());
        sp.schedule = scheds[s].1.clone();
        i += 1;
        v.push(cand(f, i, format!("Hybrid {}/{} {}", ks[a].0, ks[b].0, scheds[s].0), sp));
    }
    let mut j = 0;
    while j < 10 {
        let a = rng.pick(ks.len());
        let b = rng.pick(ks.len());
        let d = rng.pick(ks.len());
        if a == b || b == d || a == d {
            continue;
        }
        let mut sp = esc((ks[a].1)() + c());
        sp.steps.push((ks[b].1)() + c());
        sp.steps.push((ks[d].1)() + c());
        sp.schedule = if j % 2 == 0 { vec![0, 1, 2] } else { vec![0, 0, 1, 2] };
        j += 1;
        i += 1;
        v.push(cand(f, i, format!("Hybrid {}/{}/{}", ks[a].0, ks[b].0, ks[d].0), sp));
    }
}

// ---------- J: zustandsabhängiges Umschalten ------------------------------------------------------
fn fam_switch(v: &mut Vec<Cand>) {
    let f = "SWITCH";
    let ks = known_steps();
    let conds: Vec<(&str, fn() -> E)> = vec![
        ("x>0", (|| re(z())) as fn() -> E),
        ("y>0", || im(z())),
        ("xy>0", || re(z()) * im(z())),
        ("|z|>1", || norm(z()) - kr(1.0)),
        ("x>y", || re(z()) - im(z())),
        ("|z|>0.5", || norm(z()) - kr(0.25)),
        ("x+y>0", || re(z()) + im(z())),
    ];
    let mut rng = Rng(0x5357_0003);
    let mut seen = std::collections::HashSet::new();
    let mut i = 0;
    while i < 40 {
        let a = rng.pick(ks.len());
        let b = rng.pick(ks.len());
        let cnd = rng.pick(conds.len());
        if a == b || !seen.insert((a, b, cnd)) {
            continue;
        }
        i += 1;
        v.push(cand(f, i, format!("{} ? {} : {}", conds[cnd].0, ks[a].0, ks[b].0), esc(sel((conds[cnd].1)(), (ks[a].1)(), (ks[b].1)()) + c())));
    }
}

// ---------- K: Gedächtnis-Varianten (Phoenix-artig) -------------------------------------------------
fn fam_mem(v: &mut Vec<Cand>) {
    let f = "MEM";
    let mut i = 0;
    let mut add = |v: &mut Vec<Cand>, s: EscSpec, n: String| {
        i += 1;
        v.push(cand(f, i, n, s));
    };
    for kk in [cx(0.3, 0.0), cx(-0.5, 0.0), cx(0.0, 0.5), cx(-0.3, 0.0)] {
        add(v, esc(sqr(z()) + c() + kc(kk) * conj(w())), format!("z² + c + {}·conj(w)", fcx(kk)));
    }
    for w0 in [1.0, 0.5] {
        let mut s = esc(sqr(z()) + c() * w());
        s.w0 = kr(w0);
        add(v, s, format!("z² + c·w, w0={w0}"));
    }
    for kk in [cx(-0.5, 0.0), cx(0.3, 0.0), cx(0.0, 0.5)] {
        add(v, esc(st_bs() + c() + kc(kk) * w()), format!("BS + c + {}·w", fcx(kk)));
    }
    for kk in [-0.5, 0.5] {
        add(v, esc(sqr(z()) + kr(kk) * absb(w()) + c()), format!("z² + {kk}·absb(w) + c"));
    }
    for kk in [cx(-0.5, 0.0), cx(0.3, 0.0), cx(0.0, 0.5)] {
        add(v, esc(sqr(z()) + c() + kc(kk) * sqr(w())), format!("z² + c + {}·w²", fcx(kk)));
    }
    for kk in [cx(-0.5, 0.0), cx(-0.25, 0.0), cx(0.25, 0.0), cx(0.5, 0.0), cx(0.0, 0.5)] {
        add(v, esc(sqr(z()) + c() + kc(kk) * (z() - w())), format!("Impuls: z² + c + {}·(z − w)", fcx(kk)));
    }
    for kk in [cx(-0.5, 0.0), cx(0.5, 0.0), cx(0.0, 0.5)] {
        add(v, esc(sqr(z()) + c() + kc(kk) * E::V), format!("z² + c + {}·z_(n−2)", fcx(kk)));
    }
    for kk in [-0.5, 0.5] {
        add(v, esc(sqr(conj(z())) + c() + kr(kk) * w()), format!("Tricorn + {kk}·w"));
    }
}

// ---------- L: Polstellen ------------------------------------------------------------------------
fn crit_offset_pole(eps: Cx, p: Cx) -> Vec<Cx> {
    // Nullstellen von 2z(z−p)² − ε (Newton von mehreren Startwerten)
    let g = |zz: Cx| (zz * (zz - p) * (zz - p)).scale(2.0) - eps;
    let dg = |zz: Cx| ((zz - p) * (zz - p)).scale(2.0) + (zz * (zz - p)).scale(4.0);
    let mut out: Vec<Cx> = Vec::new();
    let seeds = [eps / (p * p).scale(2.0), p + (eps / p.scale(2.0)).sqrt(), p - (eps / p.scale(2.0)).sqrt()];
    for s in seeds {
        let mut zz = s;
        for _ in 0..60 {
            zz = zz - g(zz) / dg(zz);
        }
        if g(zz).abs() < 1e-9 && !out.iter().any(|o| (*o - zz).abs() < 1e-6) {
            out.push(zz);
        }
    }
    out
}

fn fam_pole(v: &mut Vec<Cand>) {
    let f = "POLE";
    let mut i = 0;
    for eps in [0.01, 0.05, 0.15] {
        for p in [cx(0.5, 0.0), cx(0.0, 0.5), cx(-1.0, 0.0), cx(0.3, 0.6)] {
            let cr = crit_offset_pole(cx(eps, 0.0), p);
            let n_take = if eps == 0.05 && p == cx(0.5, 0.0) { cr.len() } else { 1 };
            for (ci, z0) in cr.iter().take(n_take).enumerate() {
                let mut s = esc(sqr(z()) + c() + kr(eps) / (z() - kc(p)));
                s.z0 = kc(cx(r6(z0.re), r6(z0.im)));
                i += 1;
                v.push(cand(f, i, format!("Pol bei {}, ε={eps}, kritischer Punkt {ci}", fcx(p)), s));
            }
        }
    }
    for eps in [0.05, 0.2, 0.5, -0.2] {
        i += 1;
        v.push(cand(f, i, format!("zwei Pole ±i: z² + c + {eps}/(z²+1)"), esc(sqr(z()) + c() + kr(eps) / (sqr(z()) + kr(1.0)))));
    }
    for eps in [0.02, 0.1] {
        i += 1;
        v.push(cand(f, i, format!("z³ + c + {eps}/(z − 0.5)"), esc(cube(z()) + c() + kr(eps) / (z() - kr(0.5)))));
    }
    for eps in [0.02, 0.1] {
        i += 1;
        v.push(cand(f, i, format!("antiholomorpher Pol: z² + c + {eps}·conj(1/(z − 0.5))"), esc(sqr(z()) + c() + kr(eps) * conj(recip(z() - kr(0.5))))));
    }
}

fn r6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

// ---------- M: Magnet-Verallgemeinerungen ----------------------------------------------------------
fn fam_mag(v: &mut Vec<Cand>) {
    let f = "MAG";
    let mut i = 0;
    let inner = || (sqr(z()) + c() - kr(1.0)) / (kr(2.0) * z() + c() - kr(2.0));
    let mk = |e: E| {
        let mut s = esc(e);
        s.bail = Bail::Norm(100.0);
        s.conv = true;
        s
    };
    for b in [3, 4] {
        i += 1;
        v.push(cand(f, i, format!("Magnet hoch {b} (Potts, Rautengitter mit Verzweigung {b})"), mk(powi(inner(), b))).view(1.5, 0.0, 6.0, false));
    }
    for (m, n) in [(2, 3), (3, 2), (3, 3), (4, 2)] {
        let a = powi(z() + c() - kr(1.0), m);
        let bb = powi(z() - kr(1.0), m);
        let e = powi((a.clone() + (c() - kr(1.0)) * bb.clone()) / (a - bb), n);
        i += 1;
        v.push(cand(f, i, format!("Yang–Zeng U(m={m}, n={n})"), mk(e)).view(1.5, 0.0, 6.0, false));
    }
    i += 1;
    v.push(cand(f, i, "Magnet mit conj(z)", mk(sqr((sqr(conj(z())) + c() - kr(1.0)) / (kr(2.0) * conj(z()) + c() - kr(2.0))))).view(1.5, 0.0, 6.0, false));
    i += 1;
    v.push(cand(f, i, "Magnet mit Burning-Ship-Faltung", mk(sqr((sqr(absb(z())) + c() - kr(1.0)) / (kr(2.0) * absb(z()) + c() - kr(2.0))))).view(1.5, 0.0, 6.0, false));
}

// ---------- N: Nova-Varianten -------------------------------------------------------------------
fn fam_nova(v: &mut Vec<Cand>) {
    let f = "NOVA";
    let fs: Vec<(&str, E, Cx)> = vec![
        ("z³−1", cube(z()) - kr(1.0), ONE),
        ("z⁴−1", powi(z(), 4) - kr(1.0), ONE),
        ("sin z", sin(z()), ZERO),
        ("e^z−1", exp(z()) - kr(1.0), ZERO),
        ("z·e^z−1", z() * exp(z()) - kr(1.0), cx(0.567_143_290_409_783_8, 0.0)),
        ("cosh z−1", cosh(z()) - kr(1.0), ZERO),
    ];
    let mut i = 0;
    for (fname, fe, root) in fs {
        for m in [Method::Newton, Method::Halley, Method::Chebyshev, Method::Householder3] {
            for r in [ONE, cx(0.7, 0.4)] {
                i += 1;
                let spec = RootSpec { f: fe.clone(), method: m, relax: r, add_c: true, cmap: pix(), z0: kc(root) };
                let note = format!("{}-Nova für {fname}, R={}", m.name(), fcx(r));
                v.push(Cand::new(format!("{f}-{i:03}"), f, note, Spec::Root(spec)).view(-0.3, 0.0, 4.0, false).iters(200));
            }
        }
    }
}

// ---------- O: Parameterebenen von Nullstellenverfahren ------------------------------------------------
fn fam_newtpar(v: &mut Vec<Cand>) {
    let f = "NPAR";
    let fs: Vec<(&str, E, E)> = vec![
        ("z³+(c−1)z−c", cube(z()) + (c() - kr(1.0)) * z() - c(), kr(0.0)),
        ("z⁴+(c−1)z²−c", powi(z(), 4) + (c() - kr(1.0)) * sqr(z()) - c(), sqrt((kr(1.0) - c()) / kr(6.0))),
        ("(z²−1)(z−c)", (sqr(z()) - kr(1.0)) * (z() - c()), c() / kr(3.0)),
        ("z³−3cz+1", cube(z()) - kr(3.0) * c() * z() + kr(1.0), kr(0.0)),
        ("cos z − c·z", cos(z()) - c() * z(), kr(std::f64::consts::FRAC_PI_2)),
        ("z⁴ − c·z + 1", powi(z(), 4) - c() * z() + kr(1.0), kr(0.0)),
    ];
    let mut i = 0;
    for (fname, fe, z0) in fs {
        for m in [Method::Newton, Method::Halley, Method::Chebyshev, Method::Householder3] {
            i += 1;
            let spec = RootSpec { f: fe.clone(), method: m, relax: ONE, add_c: false, cmap: pix(), z0: z0.clone() };
            v.push(Cand::new(format!("{f}-{i:03}"), f, format!("{} für {fname}, Start im Wendepunkt", m.name()), Spec::Root(spec)).view(0.0, 0.0, 4.0, false).iters(150));
        }
    }
}

// ---------- P: Sekante, Steffensen (Pixel = z0) ---------------------------------------------------------
fn fam_sec(v: &mut Vec<Cand>) {
    let f = "SEC";
    let list: Vec<(&str, E, Method)> = vec![
        ("z³−1", cube(z()) - kr(1.0), Method::Secant(cx(0.1, 0.0))),
        ("z³−1", cube(z()) - kr(1.0), Method::Secant(cx(0.0, 0.5))),
        ("z³−1", cube(z()) - kr(1.0), Method::Secant(cx(1.0, 1.0))),
        ("z⁴−1", powi(z(), 4) - kr(1.0), Method::Secant(cx(0.3, 0.0))),
        ("sin z", sin(z()), Method::Secant(cx(0.5, 0.0))),
        ("z³−1", cube(z()) - kr(1.0), Method::Steffensen),
        ("z⁴−1", powi(z(), 4) - kr(1.0), Method::Steffensen),
        ("sin z", sin(z()), Method::Steffensen),
    ];
    for (i, (fname, fe, m)) in list.into_iter().enumerate() {
        let spec = RootSpec { f: fe, method: m, relax: ONE, add_c: false, cmap: kr(0.0), z0: pix() };
        v.push(Cand::new(format!("{f}-{:03}", i + 1), f, format!("{} für {fname}, Pixel = z0", m.name()), Spec::Root(spec)).view(0.0, 0.0, 4.0, true).iters(100));
    }
}

// ---------- Q: transzendente Fluchtzeit ------------------------------------------------------------
fn fam_trans(v: &mut Vec<Cand>) {
    let f = "TRANS";
    let mut i = 0;
    let mut add = |v: &mut Vec<Cand>, s: EscSpec, n: String, ctr: (f64, f64), h: f64| {
        i += 1;
        v.push(cand(f, i, n, s).view(ctr.0, ctr.1, h, false));
    };
    {
        let mut s = esc(c() * z() * exp(z()));
        s.z0 = kr(-1.0);
        s.bail = Bail::Re(50.0);
        add(v, s, "c·z·e^z, z0 = −1".into(), (0.0, 0.0), 8.0);
    }
    for e in [0.5, 1.0, 2.0] {
        let mut s = esc(z() - kr(e) * sin(z()) + c());
        // kritischer Punkt: cos z = 1/e
        let z0 = if e >= 1.0 { cx((1.0f64 / e).acos(), 0.0) } else { cx(0.0, (1.0f64 / e).acosh()) };
        s.z0 = kc(z0);
        s.bail = Bail::Im(50.0);
        add(v, s, format!("Kepler: z − {e}·sin z + c"), (0.0, 0.0), 8.0);
    }
    {
        let mut s = esc(gamma_e(z()) + c());
        s.z0 = kr(1.461_632_144_968_362);
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "Γ(z) + c, z0 = Minimum von Γ".into(), (0.0, 0.0), 8.0);
    }
    {
        let mut s = esc(c() * gamma_e(z()));
        s.z0 = kr(1.461_632_144_968_362);
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "c·Γ(z)".into(), (0.0, 0.0), 8.0);
    }
    {
        let mut s = esc(c() * sin(z()) / z());
        s.z0 = kr(4.493_409_457_909_064);
        s.bail = Bail::Im(50.0);
        add(v, s, "c·sin(z)/z, z0 = kritischer Punkt".into(), (0.0, 0.0), 8.0);
    }
    {
        let mut s = esc(sqr(z()) + c() * exp(-sqr(z())));
        s.bail = Bail::Norm(1e8);
        add(v, s, "z² + c·e^(−z²)".into(), (0.0, 0.0), 5.0);
    }
    {
        let mut s = esc(exp(z()) / z() + c());
        s.z0 = kr(1.0);
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "e^z/z + c, z0 = 1".into(), (0.0, 0.0), 8.0);
    }
    {
        let mut s = esc(z() * exp(z()) + c());
        s.z0 = kr(-1.0);
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "z·e^z + c (Lambert-artig), z0 = −1".into(), (0.0, 0.0), 8.0);
    }
    {
        let mut s = esc(sin(sqr(z())) + c());
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "sin(z²) + c".into(), (0.0, 0.0), 5.0);
    }
    {
        let mut s = esc(pow(z(), z()) + c());
        s.z0 = kr(1.0 / std::f64::consts::E);
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "z^z + c (Pickover, Referenz)".into(), (0.0, 0.0), 6.0);
    }
    {
        let mut s = esc(exp(sqr(z())) + c());
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "exp(z²) + c".into(), (0.0, 0.0), 5.0);
    }
    {
        let mut s = esc(c() * z() * exp(-sqr(z())));
        s.z0 = kr(std::f64::consts::FRAC_1_SQRT_2);
        s.bail = Bail::Norm(1e8);
        s.degree = 0.0;
        add(v, s, "c·z·e^(−z²) (Gauß-Welle), z0 = 1/√2".into(), (0.0, 0.0), 8.0);
    }
    {
        let mut s = esc(sqr(z()) + c() * cos(z()));
        s.bail = Bail::Norm(1e8);
        add(v, s, "z² + c·cos z".into(), (0.0, 0.0), 5.0);
    }
    {
        let mut s = esc(sqr(z()) * exp(recip(z())) + c());
        s.z0 = kr(0.5);
        s.bail = Bail::Norm(1e8);
        add(v, s, "z²·e^(1/z) + c (Omnibrot-artig), z0 = 1/2".into(), (0.0, 0.0), 5.0);
    }
}

// ---------- R: Inversion und Gitter (Kontrollen) -------------------------------------------------------
fn fam_klein(v: &mut Vec<Cand>) {
    let f = "KLEIN";
    let mut s = esc(absb(z()) / norm(z()) + c());
    s.z0 = kr(0.5);
    v.push(cand(f, 1, "Kaliset (Referenz)", s));
    let mut s = esc(recip(z()) - round(recip(z())) + c());
    s.z0 = k(0.3, 0.2);
    v.push(cand(f, 2, "Hurwitz-Kettenbruch + c", s));
    let mut s = esc(sqr(z() - round(z())) + c());
    s.z0 = kr(0.0);
    v.push(cand(f, 3, "Gitter-Faltung: (z − round z)² + c", s));
}

// ---------- S: Lyapunov anderer Abbildungen ------------------------------------------------------------
fn fam_lyap(v: &mut Vec<Cand>) {
    let f = "LYAP";
    let seqs: [(&str, Vec<bool>); 3] =
        [("AB", vec![true, false]), ("AABAB", vec![true, true, false, true, false]), ("AAB", vec![true, true, false])];
    let maps: Vec<(LMap, (f64, f64), f64)> = vec![
        (LMap::Sine, (0.86, 0.86), 0.28),
        (LMap::Cubic, (2.3, 2.3), 0.6),
        (LMap::Gauss(6.0), (-0.3, -0.3), 1.2),
        (LMap::Circle(0.35), (2.5, 2.5), 3.0),
        (LMap::Ricker, (3.0, 3.0), 2.0),
    ];
    let mut i = 0;
    i += 1;
    v.push(Cand::new(format!("{f}-{i:03}"), f, "logistisch AB (Referenz)", Spec::Lyap(LyapSpec { map: LMap::Logistic, seq: vec![true, false] })).view(3.4, 3.4, 1.1, true).iters(400));
    for (m, ctr, h) in maps {
        for (sn, sq) in seqs.iter() {
            i += 1;
            v.push(Cand::new(format!("{f}-{i:03}"), f, format!("{m:?} {sn}"), Spec::Lyap(LyapSpec { map: m, seq: sq.clone() })).view(ctr.0, ctr.1, h, true).iters(400));
        }
    }
}

// ---------- T: Collatz-Verallgemeinerungen -----------------------------------------------------------
fn fam_coll(v: &mut Vec<Cand>) {
    let f = "COLL";
    let pi = std::f64::consts::PI;
    let coll = |a: E| -> E {
        let cs = cos(kr(pi) * z());
        (z() * (kr(1.0) + cs.clone()) + (a * z() + kr(1.0)) * (kr(1.0) - cs)) / kr(4.0)
    };
    let mut i = 0;
    for a in [cx(5.0, 0.0), cx(3.0, 0.5), cx(1.5, 0.0)] {
        let mut s = esc(coll(kc(a)));
        s.cmap = kr(0.0);
        s.z0 = pix();
        s.bail = Bail::Im(20.0);
        i += 1;
        v.push(cand(f, i, format!("Collatz mit a={}, Pixel = z0", fcx(a)), s).view(0.0, 0.0, 8.0, true));
    }
    for z0 in [1.0, 0.5] {
        let mut s = esc(coll(c()));
        s.z0 = kr(z0);
        s.bail = Bail::Im(20.0);
        i += 1;
        v.push(cand(f, i, format!("Collatz-Parameterebene in a, z0={z0}"), s).view(3.0, 0.0, 8.0, false));
    }
    // mod-3-Abbildung mit Einheitswurzel-Filter
    let wk = |kk: f64| (kr(1.0) + kr(2.0) * cos(kr(2.0 * pi / 3.0) * (z() - kr(kk)))) / kr(3.0);
    let e = wk(0.0) * z() / kr(3.0) + wk(1.0) * (kr(4.0) * z() - kr(1.0)) / kr(3.0) + wk(2.0) * (kr(4.0) * z() + kr(1.0)) / kr(3.0);
    let mut s = esc(e);
    s.cmap = kr(0.0);
    s.z0 = pix();
    s.bail = Bail::Im(20.0);
    i += 1;
    v.push(cand(f, i, "mod-3-Collatz (n/3, (4n∓1)/3), Pixel = z0", s).view(0.0, 0.0, 8.0, true));
}

// ---------- U: gekoppelte Abbildungen in C² ------------------------------------------------------------
fn fam_coup(v: &mut Vec<Cand>) {
    let f = "COUP";
    let mut i = 0;
    for kk in [cx(0.3, 0.0), cx(-0.5, 0.0), cx(0.0, 0.5)] {
        for w0 in [cx(1.0, 0.0), cx(0.0, 0.5)] {
            let mut s = esc(sqr(z()) + c() + kc(kk) * w());
            s.aux = Some(sqr(w()) + c() + kc(kk) * z());
            s.w0 = kc(w0);
            i += 1;
            v.push(cand(f, i, format!("gekoppelt k={}, w0={}", fcx(kk), fcx(w0)), s));
        }
    }
    for kk in [cx(0.3, 0.0), cx(-0.5, 0.0), cx(0.0, 0.5)] {
        let mut s = esc(sqr(z()) + c() + kc(kk) * w());
        s.aux = Some(sqr(w()) - c() + kc(kk) * z());
        i += 1;
        v.push(cand(f, i, format!("gekoppelt mit −c, k={}", fcx(kk)), s));
    }
    for kk in [cx(0.3, 0.0), cx(-0.5, 0.0), cx(0.0, 0.5)] {
        let mut s = esc(sqr(z()) + c() + kc(kk) * w());
        s.aux = Some(sqr(conj(w())) + c() + kc(kk) * z());
        i += 1;
        v.push(cand(f, i, format!("Mandelbrot gekoppelt mit Tricorn, k={}", fcx(kk)), s));
    }
}

// ---------- V: verallgemeinerte Spider -------------------------------------------------------------
fn fam_spid(v: &mut Vec<Cand>) {
    let f = "SPID";
    let mut i = 0;
    let ab = [
        (cx(0.5, 0.0), cx(1.0, 0.0)),
        (cx(0.25, 0.0), cx(1.0, 0.0)),
        (cx(0.75, 0.0), cx(1.0, 0.0)),
        (cx(0.9, 0.0), cx(1.0, 0.0)),
        (cx(-0.5, 0.0), cx(1.0, 0.0)),
        (cx(0.0, 0.5), cx(1.0, 0.0)),
        (cx(0.5, 0.0), cx(0.5, 0.0)),
        (cx(0.5, 0.0), cx(-1.0, 0.0)),
        (cx(0.5, 0.0), cx(0.0, 0.5)),
        (cx(0.5, 0.0), cx(2.0, 0.0)),
    ];
    for (a, b) in ab {
        let mut s = esc(sqr(z()) + c());
        s.cstep = Some(kc(a) * c() + kc(b) * z());
        i += 1;
        v.push(cand(f, i, format!("Spider c' = {}·c + {}·z", fcx(a), fcx(b)), s));
    }
    let mut s = esc(st_bs() + c());
    s.cstep = Some(kr(0.5) * c() + z());
    i += 1;
    v.push(cand(f, i, "Burning-Ship-Spider", s));
    let mut s = esc(cube(z()) + c());
    s.cstep = Some(kr(0.5) * c() + z());
    i += 1;
    v.push(cand(f, i, "Spider z³", s));
}

// ---------- W: nicht-autonome Iteration ------------------------------------------------------------
fn fam_nonauto(v: &mut Vec<Cand>) {
    let f = "NAUTO";
    let mut i = 0;
    let rotn = |om: f64| exp(muli(kr(om) * nn()));
    for om in [0.1, 0.5, 1.0, 2.399_963] {
        i += 1;
        v.push(cand(f, i, format!("e^(iωn)·z² + c, ω={om}"), esc(rotn(om) * sqr(z()) + c())));
    }
    for om in [0.5, 2.399_963] {
        i += 1;
        v.push(cand(f, i, format!("z² + c·e^(iωn), ω={om}"), esc(sqr(z()) + c() * rotn(om))));
    }
    for kk in [cx(0.25, 0.0), cx(0.0, 0.5)] {
        i += 1;
        v.push(cand(f, i, format!("z² + c ± {} im Wechsel", fcx(kk)), esc(sqr(z()) + c() + kc(kk) * cos(kr(std::f64::consts::PI) * nn()))));
    }
    for om in [0.5, 2.399_963] {
        i += 1;
        v.push(cand(f, i, format!("e^(iωn)·BS(z) + c, ω={om}"), esc(rotn(om) * st_bs() + c())));
    }
}

// ---------- X: Tippetts-Prinzip (y mit neuem x) -----------------------------------------------------
fn fam_tipp(v: &mut Vec<Cand>) {
    let f = "TIPP";
    let x = || re(z());
    let y = || im(z());
    let a = || re(c());
    let b = || im(c());
    let x_m = || x() * x() - y() * y() + a();
    let x_c = || mag(x() * x() - y() * y()) + a();
    let list: Vec<(&str, E)> = vec![
        ("Tippetts-Mandelbrot (Referenz)", make(x_m(), kr(2.0) * x_m() * y() + b())),
        ("Tippetts-Burning-Ship", make(x_m(), kr(2.0) * mag(x_m() * y()) + b())),
        ("Tippetts-Celtic", make(x_c(), kr(2.0) * x_c() * y() + b())),
        ("Tippetts-Tricorn", make(x_m(), kr(-2.0) * x_m() * y() + b())),
        ("Tippetts-Buffalo", make(x_c(), kr(2.0) * mag(x_c() * y()) + b())),
        ("Tippetts-Perpendicular", make(x_m(), kr(-2.0) * mag(x_m()) * y() + b())),
        ("Tippetts-Herz", make(x_m(), kr(2.0) * mag(x_m()) * y() + b())),
        (
            "Tippetts-z³",
            make(x() * x() * x() - kr(3.0) * x() * y() * y() + a(), {
                let xn = x() * x() * x() - kr(3.0) * x() * y() * y() + a();
                kr(3.0) * xn.clone() * xn * y() - y() * y() * y() + b()
            }),
        ),
        ("Tippetts rückwärts (y zuerst)", {
            let yn = kr(2.0) * x() * y() + b();
            make(x() * x() - yn.clone() * yn.clone() + a(), yn)
        }),
        ("Tippetts-BS rückwärts", {
            let yn = kr(2.0) * mag(x() * y()) + b();
            make(x() * x() - yn.clone() * yn.clone() + a(), yn)
        }),
    ];
    for (i, (n, e)) in list.into_iter().enumerate() {
        v.push(cand(f, i + 1, n, esc(e)));
    }
}

// ---------- Y/Z: Polarbrot-Kontrollen, andere Schnitte bekannter Formeln, rationale -------------------------
fn fam_misc(v: &mut Vec<Cand>) {
    let f = "MISC";
    let mut i = 0;
    i += 1;
    v.push(cand(f, i, "Winkel ×3, Betrag ² (Polarbrot-Kontrolle)", esc(cube(z()) / mag(z()) + c())));
    i += 1;
    v.push(cand(f, i, "z·|z| + c (Winkel ×1)", esc(z() * mag(z()) + c())));
    for kk in [cx(0.5667, 0.0), cx(-0.5, 0.0), cx(0.3, 0.5)] {
        let mut s = esc(sqr(z()) + kc(kk) + c() * w());
        s.z0 = kr(0.0);
        i += 1;
        v.push(cand(f, i, format!("Phoenix-p-Ebene (Pixel = p), c={}", fcx(kk)), s));
    }
    for kk in [cx(0.0, 0.0), cx(-0.3, 0.0)] {
        let mut s = esc(z() - c() * (cube(z()) - kr(1.0)) / (kr(3.0) * sqr(z())) + kc(kk));
        s.z0 = kr(1.0);
        s.conv = true;
        s.bail = Bail::Norm(1e6);
        s.degree = 0.0;
        i += 1;
        v.push(cand(f, i, format!("Nova-Relaxationsebene (Pixel = R), c={}", fcx(kk)), s).view(1.0, 0.0, 6.0, false));
    }
    for (n, e) in [("1/(z² + c)", recip(sqr(z()) + c())), ("(z² + c)/(z² − c)", (sqr(z()) + c()) / (sqr(z()) - c()))] {
        let mut s = esc(e);
        s.conv = true;
        s.bail = Bail::Norm(1e6);
        s.degree = 0.0;
        s.z0 = kr(0.0);
        i += 1;
        v.push(cand(f, i, format!("rational ohne Fluchtgebiet: {n}"), s));
    }
}

// ---------- Referenzen (bekannte Formeln zur Eichung der Metriken) -------------------------------------
fn fam_ref(v: &mut Vec<Cand>) {
    let f = "REF";
    v.push(cand(f, 1, "Mandelbrot (Referenz)", esc(sqr(z()) + c())));
    v.push(cand(f, 2, "Burning Ship (Referenz)", esc(st_bs() + c())));
    v.push(cand(f, 3, "Tricorn (Referenz)", esc(st_tri() + c())));
    v.push(cand(f, 4, "Celtic (Referenz)", esc(st_cel() + c())));
    let s = esc(sqr(z()) + c() + k(-0.5, 0.0) * w());
    v.push(cand(f, 5, "Phoenix p=-0.5 (Referenz)", s));
    let mut s = esc(sqr((sqr(z()) + c() - kr(1.0)) / (kr(2.0) * z() + c() - kr(2.0))));
    s.bail = Bail::Norm(100.0);
    s.conv = true;
    v.push(cand(f, 6, "Magnet I (Referenz)", s).view(1.5, 0.0, 6.0, false));
    let spec = RootSpec { f: cube(z()) - kr(1.0), method: Method::Newton, relax: ONE, add_c: false, cmap: kr(0.0), z0: pix() };
    v.push(Cand::new("REF-007", f, "Newton z³−1 (Referenz)", Spec::Root(spec)).view(0.0, 0.0, 4.0, true).iters(100));
    let spec = RootSpec { f: cube(z()) - kr(1.0), method: Method::Newton, relax: ONE, add_c: true, cmap: pix(), z0: kr(1.0) };
    v.push(Cand::new("REF-008", f, "Nova (Referenz)", Spec::Root(spec)).view(-0.45, 0.0, 0.8, true).iters(200));
    v.push(cand(f, 9, "Multibrot 3 (Referenz)", esc(cube(z()) + c())));
}

/// Alle Kandidaten der ersten Runde.
pub fn all() -> Vec<Cand> {
    let mut v = Vec::new();
    fam_ref(&mut v);
    fam_fib(&mut v);
    fam_twist(&mut v);
    fam_rot(&mut v);
    fam_soft(&mut v);
    fam_alg(&mut v);
    fam_quad(&mut v);
    fam_mixc(&mut v);
    fam_blend(&mut v);
    fam_hyb(&mut v);
    fam_switch(&mut v);
    fam_mem(&mut v);
    fam_pole(&mut v);
    fam_mag(&mut v);
    fam_nova(&mut v);
    fam_newtpar(&mut v);
    fam_sec(&mut v);
    fam_trans(&mut v);
    fam_klein(&mut v);
    fam_lyap(&mut v);
    fam_coll(&mut v);
    fam_coup(&mut v);
    fam_spid(&mut v);
    fam_nonauto(&mut v);
    fam_tipp(&mut v);
    fam_misc(&mut v);
    // Runde 3
    fam_fib2(&mut v);
    fam_twist2(&mut v);
    fam_newthyb(&mut v);
    fam_deriv(&mut v);
    fam_ema(&mut v);
    v
}

// ---------- Runde 3: Verfeinerung und neue exotische Richtungen ---------------------------------------

/// Produkt-Gedächtnis mit Faltungen und weiteren Startwerten.
fn fam_fib2(v: &mut Vec<Cand>) {
    let f = "FIB2";
    let mut i = 0;
    let starts: [(Cx, Cx); 6] = [
        (cx(0.0, 0.0), cx(0.0, 0.0)),
        (cx(1.0, 0.0), cx(1.0, 0.0)),
        (cx(0.5, 0.0), cx(0.5, 0.0)),
        (cx(0.0, 1.0), cx(0.0, 1.0)),
        (cx(-1.0, 0.0), cx(-1.0, 0.0)),
        (cx(1.0, 0.0), cx(0.0, 0.0)),
    ];
    let forms: Vec<(&str, fn() -> E)> = vec![
        ("absre(z·w)", || absre(z() * w()) + c()),
        ("absim(z·w)", || absim(z() * w()) + c()),
        ("absb(z·w)", || absb(z() * w()) + c()),
        ("conj(z·w)", || conj(z() * w()) + c()),
        ("z·w", || z() * w() + c()),
    ];
    for (n, fe) in forms {
        for (z0, w0) in starts {
            let mut s = esc(fe());
            s.z0 = kc(z0);
            s.w0 = kc(w0);
            i += 1;
            v.push(cand(f, i, format!("{n} + c, Start ({}, {})", fcx(z0), fcx(w0)), s));
        }
    }
    for t in [0.25, 0.5, 0.75, 0.9] {
        for st in [0usize, 1] {
            let mut s = esc(kr(1.0 - t) * sqr(z()) + kr(t) * z() * w() + c());
            s.z0 = kc(starts[st].0);
            s.w0 = kc(starts[st].1);
            i += 1;
            v.push(cand(f, i, format!("(1−t)z² + t·z·w + c, t={t}, Start {st}"), s));
        }
    }
}

/// Twist-Verfeinerung.
fn fam_twist2(v: &mut Vec<Cand>) {
    let f = "TWIST2";
    let mut i = 0;
    let mut add = |v: &mut Vec<Cand>, e: E, n: String| {
        i += 1;
        v.push(cand(f, i, n, esc(e)));
    };
    for k in [0.6, 0.85, 1.0, 1.25] {
        add(v, sqr(z()) * twist(k, norm(z())) + c(), format!("z²·e^(iκ|z|²), κ={k}"));
    }
    for k in [4.0, 6.0, 12.0, 16.0] {
        add(v, sqr(z()) * twist(k, recip(kr(1.0) + norm(z()))) + c(), format!("Ikeda-Phase κ/(1+|z|²), κ={k}"));
    }
    for k in [0.5, 1.0, 2.0, 4.0] {
        add(v, sqr(z()) * twist(k, ln(mag(z()) + kr(1e-300))) + c(), format!("log-Spirale: z²·e^(iκ ln|z|), κ={k}"));
    }
    for k in [0.3, 1.0, 3.0] {
        add(v, absb(sqr(z()) * twist(k, norm(z()))) + c(), format!("Twist dann Faltung (Buffalo-artig), κ={k}"));
    }
    for k in [0.5, 2.0] {
        add(v, sqr(absre(z())) * twist(k, norm(z())) + c(), format!("Herz-Mandelbrot mit Twist, κ={k}"));
    }
    for k in [0.5, 1.0] {
        add(v, sqr(z()) * twist(k, norm(z()) * recip(kr(1.0) + norm(z()))) + c(), format!("gesättigter Twist κ|z|²/(1+|z|²), κ={k}"));
    }
    for k in [1.0, 3.0] {
        add(v, cube(z()) * twist(k, recip(kr(1.0) + norm(z()))) + c(), format!("z³ mit Ikeda-Phase, κ={k}"));
    }
    for k in [0.5, 2.0] {
        add(v, sqr(z()) * twist(k, im(z())) + c(), format!("Phase nach Im z, κ={k}"));
    }
}

/// Hybrid aus Fluchtschritt und Newton-Schritt.
fn fam_newthyb(v: &mut Vec<Cand>) {
    let f = "NHYB";
    let newton3 = || z() - (cube(z()) - kr(1.0)) / (kr(3.0) * sqr(z()));
    let newton4 = || z() - (powi(z(), 4) - kr(1.0)) / (kr(4.0) * cube(z()));
    let mut i = 0;
    let combos: Vec<(&str, E, E, Vec<u8>)> = vec![
        ("z²+c / Newton(z³−1)", sqr(z()) + c(), newton3(), vec![0, 1]),
        ("z²+c / Newton(z³−1)+c", sqr(z()) + c(), newton3() + c(), vec![0, 1]),
        ("z²+c / Newton(z³−1) AAB", sqr(z()) + c(), newton3(), vec![0, 0, 1]),
        ("z²+c / Newton(z⁴−1)", sqr(z()) + c(), newton4(), vec![0, 1]),
        ("BS / Newton(z³−1)", st_bs() + c(), newton3(), vec![0, 1]),
        ("z³+c / Newton(z³−1)", cube(z()) + c(), newton3(), vec![0, 1]),
        ("z²+c / Newton(z³−1) ABB", sqr(z()) + c(), newton3(), vec![0, 1, 1]),
        ("Tricorn / Newton(z³−1)", st_tri() + c(), newton3(), vec![0, 1]),
    ];
    for (n, a, b, sch) in combos {
        let mut s = esc(a);
        s.steps.push(b);
        s.schedule = sch;
        i += 1;
        v.push(cand(f, i, format!("Hybrid {n}"), s));
    }
}

/// Rückkopplung der Ableitung: w = dz/dc wird Teil der Formel.
fn fam_deriv(v: &mut Vec<Cand>) {
    let f = "DERIV";
    let mut i = 0;
    for kk in [cx(-0.5, 0.0), cx(-0.2, 0.0), cx(0.1, 0.0), cx(0.2, 0.0), cx(0.5, 0.0), cx(0.0, 0.3), cx(-0.05, 0.0), cx(0.05, 0.05)] {
        let mut s = esc(sqr(z()) + c() + kc(kk) * w());
        s.aux = Some(kr(2.0) * z() * w() + kr(1.0));
        s.w0 = kr(0.0);
        i += 1;
        v.push(cand(f, i, format!("z² + c + {}·dz/dc (Ableitung rückgekoppelt)", fcx(kk)), s));
    }
    for kk in [cx(-0.2, 0.0), cx(0.2, 0.0)] {
        let mut s = esc(st_bs() + c() + kc(kk) * w());
        s.aux = Some(kr(2.0) * z() * w() + kr(1.0));
        i += 1;
        v.push(cand(f, i, format!("BS + c + {}·w, w' = 2zw + 1", fcx(kk)), s));
    }
    for kk in [cx(-0.3, 0.0), cx(0.3, 0.0)] {
        let mut s = esc(sqr(z()) + c() + kc(kk) * w() / (kr(1.0) + mag(w())));
        s.aux = Some(kr(2.0) * z() * w() + kr(1.0));
        i += 1;
        v.push(cand(f, i, format!("z² + c + {}·w/(1+|w|) (gesättigte Ableitung)", fcx(kk)), s));
    }
}

/// Exponentiell gleitendes Gedächtnis.
fn fam_ema(v: &mut Vec<Cand>) {
    let f = "EMA";
    let mut i = 0;
    for (al, kk) in [(0.5, -0.5), (0.5, 0.5), (0.2, -0.5), (0.2, 0.5), (0.8, -0.5), (0.5, -1.0)] {
        let mut s = esc(sqr(z()) + c() + kr(kk) * w());
        s.aux = Some(kr(1.0 - al) * w() + kr(al) * z());
        i += 1;
        v.push(cand(f, i, format!("z² + c + {kk}·m, m' = {}·m + {al}·z", 1.0 - al), s));
    }
}

/// Mutante aus einer ID der Form `BASIS~m3~m7` (deterministisch).
pub fn by_id(id: &str, base: &[Cand]) -> Option<Cand> {
    let mut parts = id.split("~m");
    let root = parts.next()?;
    let (root, jul) = match root.strip_suffix("-J") {
        Some(r) => (r, true),
        None => (root, false),
    };
    let mut c = base.iter().find(|c| c.id == root)?.clone();
    let mut path = root.to_string();
    for p in parts {
        let k: u64 = p.trim_end_matches("-J").parse().ok()?;
        c = mutant(&c, k, &path)?;
        path = format!("{path}~m{k}");
    }
    c.id = id.to_string();
    if jul || id.ends_with("-J") {
        let _ = jul;
    }
    Some(c)
}

fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Erzeugt die k-te Mutante eines Fluchtzeit-Kandidaten.
pub fn mutant(c: &Cand, k: u64, path: &str) -> Option<Cand> {
    let Spec::Esc(e) = &c.spec else { return None };
    let mut rng = Rng(hash(path) ^ k.wrapping_mul(0x9E37_79B9));
    let mut e2 = e.clone();
    let si = rng.pick(e2.steps.len());
    for _ in 0..8 {
        let m = mutate(&e2.steps[si], &mut rng);
        if m.size() <= 48 && m.uses(&E::C) && m != e2.steps[si] {
            e2.steps[si] = m;
            break;
        }
    }
    e2.degree = f64::NAN;
    let mut c2 = c.clone();
    c2.id = format!("{path}~m{k}");
    c2.fam = format!("EVO-{}", c.fam.trim_start_matches("EVO-"));
    c2.note = format!("Mutante von {path}");
    c2.spec = Spec::Esc(e2);
    Some(c2)
}
