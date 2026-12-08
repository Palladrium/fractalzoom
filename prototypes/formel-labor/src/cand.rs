//! Kandidaten (Formel + Rolle von z₀/c + Abbruchregel) und die Pixel-Rechenkerne.

use crate::cx::*;
use crate::expr::*;
use crate::num::*;

pub const ESC: u8 = 1;
pub const INT: u8 = 2;
pub const CONV: u8 = 4;
pub const DEV: u8 = 8;
pub const LYAP: u8 = 16;

/// Rohpixel (wie `RawPixel` im Programm, plus End-z für die Wurzelzuordnung).
#[derive(Clone, Copy, Default, Debug)]
pub struct Px {
    pub n: u32,
    pub frac: f32,
    pub de: f32,
    pub flags: u8,
    pub root: u8,
    pub zf: [f32; 2],
}

impl Px {
    pub fn interior(mi: u32) -> Px {
        Px { n: mi, flags: INT, ..Default::default() }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Bail {
    /// |z| > R
    Norm(f64),
    /// |Im z| > R
    Im(f64),
    /// Re z > R
    Re(f64),
    /// |Re z| > R
    AbsRe(f64),
}

#[derive(Clone, Debug)]
pub struct EscSpec {
    /// Iterationsschritte (Hybrid: mehrere), Ausgabe = neues z
    pub steps: Vec<E>,
    /// Reihenfolge der Schritte (Index in `steps`), zyklisch
    pub schedule: Vec<u8>,
    /// c aus dem Pixel (Standard: p)
    pub cmap: E,
    pub z0: E,
    pub w0: E,
    /// zweites Register: neues w = aux(z, w, c); ohne: w = altes z (Gedächtnis)
    pub aux: Option<E>,
    /// wanderndes c: neues c = cstep(Z = neues z, W = altes z, C = altes c)
    pub cstep: Option<E>,
    pub bail: Bail,
    /// zusätzlich Konvergenz gegen Fixpunkt als Ausgang (Magnet-artig)
    pub conv: bool,
    /// Grad für die Glättung (NaN = automatisch messen, 0 = keine Glättung)
    pub degree: f64,
}

impl EscSpec {
    pub fn simple(step: E) -> EscSpec {
        EscSpec {
            steps: vec![step],
            schedule: vec![0],
            cmap: pix(),
            z0: kr(0.0),
            w0: kr(0.0),
            aux: None,
            cstep: None,
            bail: Bail::Norm(1.0e4),
            conv: false,
            degree: f64::NAN,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    Newton,
    Halley,
    Schroeder,
    Chebyshev,
    Householder3,
    Steffensen,
    Secant(Cx),
}

impl Method {
    pub fn name(self) -> String {
        match self {
            Method::Newton => "Newton".into(),
            Method::Halley => "Halley".into(),
            Method::Schroeder => "Schroeder".into(),
            Method::Chebyshev => "Tschebyschow".into(),
            Method::Householder3 => "Householder3".into(),
            Method::Steffensen => "Steffensen".into(),
            Method::Secant(h) => format!("Sekante(h={})", fcx(h)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RootSpec {
    pub f: E,
    pub method: Method,
    pub relax: Cx,
    pub add_c: bool,
    pub cmap: E,
    pub z0: E,
}

#[derive(Clone, Copy, Debug)]
pub enum LMap {
    Logistic,
    Sine,
    Cubic,
    Gauss(f64),
    Circle(f64),
    Ricker,
}

#[derive(Clone, Debug)]
pub struct LyapSpec {
    pub map: LMap,
    pub seq: Vec<bool>,
}

#[derive(Clone, Debug)]
pub enum Spec {
    Esc(EscSpec),
    Root(RootSpec),
    Lyap(LyapSpec),
}

#[derive(Clone, Debug)]
pub struct Cand {
    pub id: String,
    pub fam: String,
    /// Kurzbeschreibung / Hypothese
    pub note: String,
    pub spec: Spec,
    pub center: (f64, f64),
    pub base_h: f64,
    pub mi: u32,
    /// Ansicht nicht automatisch rahmen
    pub fixed_view: bool,
}

impl Cand {
    pub fn new(id: impl Into<String>, fam: &str, note: impl Into<String>, spec: Spec) -> Cand {
        Cand { id: id.into(), fam: fam.into(), note: note.into(), spec, center: (0.0, 0.0), base_h: 5.0, mi: 300, fixed_view: false }
    }
    pub fn view(mut self, cx_: f64, cy: f64, h: f64, fixed: bool) -> Cand {
        self.center = (cx_, cy);
        self.base_h = h;
        self.fixed_view = fixed;
        self
    }
    pub fn iters(mut self, mi: u32) -> Cand {
        self.mi = mi;
        self
    }

    /// Julia-Variante: c fest, Pixel = z₀.
    pub fn julia(&self, k: Cx) -> Cand {
        let mut c2 = self.clone();
        c2.id = format!("{}-J", self.id);
        match &mut c2.spec {
            Spec::Esc(e) => {
                e.cmap = kc(k);
                e.z0 = pix();
                // Gedächtnis-Formeln: z₋₁ = z₀ = p (sonst ginge das Pixel im ersten Schritt verloren)
                if e.aux.is_none() && e.steps.iter().any(|s| s.uses(&E::W) || s.uses(&E::V)) {
                    e.w0 = pix();
                }
            }
            Spec::Root(r) => {
                r.cmap = kc(k);
                r.z0 = pix();
            }
            Spec::Lyap(_) => {}
        }
        c2.center = (0.0, 0.0);
        c2.base_h = 4.0;
        c2.fixed_view = false;
        c2
    }

    /// Formeltext (für Bericht und Tabellen).
    pub fn formula(&self) -> String {
        match &self.spec {
            Spec::Esc(e) => {
                let mut s = String::new();
                if e.steps.len() == 1 {
                    s += &format!("z' = {}", e.steps[0]);
                } else {
                    let names = ["A", "B", "C", "D"];
                    for (i, st) in e.steps.iter().enumerate() {
                        s += &format!("{}: z' = {}; ", names[i], st);
                    }
                    let sch: String = e.schedule.iter().map(|&i| names[i as usize]).collect();
                    s += &format!("Folge {sch}");
                }
                if let Some(a) = &e.aux {
                    s += &format!("; w' = {a}");
                } else if e.steps.iter().any(|x| x.uses(&E::W) || x.uses(&E::V)) {
                    s += "; w = z_{n-1}, v = z_{n-2}";
                }
                if let Some(cs) = &e.cstep {
                    s += &format!("; c' = {cs} (Z = neues z)");
                }
                if e.cmap != E::Pix {
                    s += &format!("; c = {}", e.cmap);
                }
                s += &format!("; z0 = {}", e.z0);
                if e.steps.iter().any(|x| x.uses(&E::W)) || e.aux.is_some() {
                    s += &format!(", w0 = {}", e.w0);
                }
                s += &match e.bail {
                    Bail::Norm(r) => format!("; |z| > {}", fnum(r)),
                    Bail::Im(r) => format!("; |Im z| > {}", fnum(r)),
                    Bail::Re(r) => format!("; Re z > {}", fnum(r)),
                    Bail::AbsRe(r) => format!("; |Re z| > {}", fnum(r)),
                };
                if e.conv {
                    s += " oder Konvergenz";
                }
                s
            }
            Spec::Root(r) => {
                let mut s = format!("{}: f(z) = {}", r.method.name(), r.f);
                if r.relax != ONE {
                    s += &format!(", R = {}", fcx(r.relax));
                }
                if r.add_c {
                    s += ", + c (Nova)";
                }
                if r.cmap != E::Pix {
                    s += &format!("; c = {}", r.cmap);
                }
                s += &format!("; z0 = {}", r.z0);
                s
            }
            Spec::Lyap(l) => {
                let seq: String = l.seq.iter().map(|&b| if b { 'A' } else { 'B' }).collect();
                format!("Lyapunov {:?}, Folge {seq}", l.map)
            }
        }
    }

    pub fn compile(&self) -> Compiled {
        match &self.spec {
            Spec::Esc(e) => {
                let mut ec = EscC {
                    steps: e.steps.iter().map(|s| s.compile()).collect(),
                    schedule: e.schedule.iter().map(|&i| i as usize).collect(),
                    cmap: e.cmap.compile(),
                    z0: e.z0.compile(),
                    w0: e.w0.compile(),
                    aux: e.aux.as_ref().map(|a| a.compile()),
                    cstep: e.cstep.as_ref().map(|a| a.compile()),
                    bail: e.bail,
                    conv: e.conv,
                    degree: 0.0,
                    ln_r: 1.0,
                };
                ec.ln_r = match e.bail {
                    Bail::Norm(r) | Bail::Im(r) | Bail::Re(r) | Bail::AbsRe(r) => r.ln(),
                };
                ec.degree = if e.degree.is_nan() {
                    if matches!(e.bail, Bail::Norm(_)) { probe_degree(&ec) } else { 0.0 }
                } else {
                    e.degree
                };
                Compiled::Esc(ec)
            }
            Spec::Root(r) => {
                assert!(r.f.holomorphic(), "Nullstellenverfahren braucht holomorphes f: {}", r.f);
                Compiled::Root(RootC {
                    f: r.f.compile(),
                    method: r.method,
                    relax: r.relax,
                    add_c: r.add_c,
                    cmap: r.cmap.compile(),
                    z0: r.z0.compile(),
                })
            }
            Spec::Lyap(l) => Compiled::Lyap(l.clone()),
        }
    }
}

pub struct EscC {
    pub steps: Vec<Vec<Op>>,
    pub schedule: Vec<usize>,
    pub cmap: Vec<Op>,
    pub z0: Vec<Op>,
    pub w0: Vec<Op>,
    pub aux: Option<Vec<Op>>,
    pub cstep: Option<Vec<Op>>,
    pub bail: Bail,
    pub conv: bool,
    pub degree: f64,
    pub ln_r: f64,
}

pub struct RootC {
    pub f: Vec<Op>,
    pub method: Method,
    pub relax: Cx,
    pub add_c: bool,
    pub cmap: Vec<Op>,
    pub z0: Vec<Op>,
}

pub enum Compiled {
    Esc(EscC),
    Root(RootC),
    Lyap(LyapSpec),
}

impl Compiled {
    pub fn degree(&self) -> f64 {
        match self {
            Compiled::Esc(e) => e.degree,
            _ => 0.0,
        }
    }
}

/// Misst den Wachstumsexponenten d (|z_{n+1}| ≈ |z_n|^d) für die Glättung.
fn probe_degree(e: &EscC) -> f64 {
    let mut st = [ZERO; STACK];
    let mut ratios = Vec::new();
    let len = e.schedule.len();
    for kk in 0..8 {
        let th = 0.3 + kk as f64 * 0.785;
        for r0 in [3.0, 30.0] {
            let start = Cx::cis(th).scale(r0);
            let mut cc = cx(0.13, 0.07);
            let (mut z, mut w, mut v) = (start, start, start);
            let mut logs: Vec<f64> = vec![z.abs().ln()];
            for n in 0..120 {
                let env = Env { z, w, v, c: cc, pix: cc, n: n as f64 };
                let zn = eval(&e.steps[e.schedule[n % len]], &env, &mut st);
                let wn = match &e.aux {
                    Some(a) => eval(a, &env, &mut st),
                    None => z,
                };
                if let Some(cs) = &e.cstep {
                    cc = eval(cs, &Env { z: zn, w: z, v: w, c: cc, pix: cc, n: n as f64 }, &mut st);
                }
                v = w;
                w = wn;
                z = zn;
                let l = z.abs().ln();
                if !l.is_finite() || l > 600.0 {
                    break;
                }
                logs.push(l);
            }
            // Verhältnis über eine volle Periode des Fahrplans am Ende
            let m = logs.len();
            if m > len + 1 {
                let a = logs[m - 1 - len];
                let b = logs[m - 1];
                if a > 10.0 && b > a {
                    ratios.push((b / a).powf(1.0 / len as f64));
                }
            }
        }
    }
    if ratios.len() < 4 {
        return 0.0;
    }
    ratios.sort_by(|a, b| a.total_cmp(b));
    let med = ratios[ratios.len() / 2];
    if (1.05..=12.0).contains(&med) { (med * 1000.0).round() / 1000.0 } else { 0.0 }
}

#[inline]
fn bail_hit(b: Bail, z: Cx) -> bool {
    match b {
        Bail::Norm(r) => !(z.norm() <= r * r),
        Bail::Im(r) => !(z.im.abs() <= r) || !z.finite(),
        Bail::Re(r) => !(z.re <= r) || !z.finite(),
        Bail::AbsRe(r) => !(z.re.abs() <= r) || !z.finite(),
    }
}

/// Fluchtzeit-Pixel (generisch: mit `Jx` zusätzlich Distanzschätzung).
pub fn esc_pixel<T: Num>(e: &EscC, pix: T, mi: u32, st: &mut [T; STACK]) -> Px {
    let zero = T::k(ZERO);
    let env0 = Env { z: zero, w: zero, v: zero, c: zero, pix, n: 0.0 };
    let mut c = eval(&e.cmap, &env0, st);
    let env1 = Env { c, ..env0 };
    let mut z = eval(&e.z0, &env1, st);
    let mut w = eval(&e.w0, &env1, st);
    let mut v = w;
    let len = e.schedule.len();
    let mut n = 0u32;
    let mut saved = z.v();
    let mut save_at = 8u32;
    let period_check = e.cstep.is_none();
    loop {
        let zv = z.v();
        if bail_hit(e.bail, zv) {
            let mut px = Px { n, frac: 0.0, de: 0.0, flags: ESC, root: 0, zf: [zv.re as f32, zv.im as f32] };
            if e.degree > 1.0 && zv.finite() {
                let lz = 0.5 * zv.norm().ln();
                let f = 1.0 - (lz / e.ln_r).ln() / e.degree.ln();
                if f.is_finite() {
                    px.frac = f.clamp(-1.0, 2.0) as f32;
                }
                if T::DERIV {
                    let jn = z.jnorm();
                    let de = zv.abs() * lz / jn;
                    if de.is_finite() && de > 0.0 {
                        px.de = de as f32;
                        px.flags |= DEV;
                    }
                }
            }
            return px;
        }
        if n >= mi {
            return Px::interior(mi);
        }
        if e.conv && n > 1 {
            let d = (zv - w.v()).norm();
            if d < 1e-16 * (1.0 + zv.norm()) {
                return Px { n, frac: 0.0, de: 0.0, flags: CONV, root: 0, zf: [zv.re as f32, zv.im as f32] };
            }
        }
        if period_check {
            if n == save_at {
                saved = zv;
                save_at = save_at.saturating_mul(2);
            } else if n > 8 && (zv - saved).norm() < 1e-22 * (1.0 + zv.norm()) {
                return Px::interior(mi);
            }
        }
        let env = Env { z, w, v, c, pix, n: n as f64 };
        let zn = eval(&e.steps[e.schedule[n as usize % len]], &env, st);
        let wn = match &e.aux {
            Some(a) => eval(a, &env, st),
            None => z,
        };
        if let Some(cs) = &e.cstep {
            c = eval(cs, &Env { z: zn, w: z, v: w, c, pix, n: n as f64 }, st);
        }
        v = w;
        w = wn;
        z = zn;
        n += 1;
    }
}

/// Nullstellenverfahren (konvergent).
pub fn root_pixel(r: &RootC, p: Cx, mi: u32) -> Px {
    let mut st = [ZERO; STACK];
    let mut sj = [Jet::default(); STACK];
    let env0 = Env { z: ZERO, w: ZERO, v: ZERO, c: ZERO, pix: p, n: 0.0 };
    let c = eval(&r.cmap, &env0, &mut st);
    let mut z = eval(&r.z0, &Env { c, ..env0 }, &mut st);
    let eps = 1e-9f64;
    let fval = |zz: Cx, st: &mut [Cx; STACK]| eval(&r.f, &Env { z: zz, w: ZERO, v: ZERO, c, pix: p, n: 0.0 }, st);
    let mut prev = ZERO;
    let mut fprev = ZERO;
    for n in 0..mi {
        let step = match r.method {
            Method::Steffensen => {
                let f = fval(z, &mut st);
                let g = fval(z + f, &mut st);
                f * f / (g - f)
            }
            Method::Secant(h) => {
                if n == 0 {
                    prev = z + h;
                    fprev = fval(prev, &mut st);
                }
                let f = fval(z, &mut st);
                let s = f * (z - prev) / (f - fprev);
                prev = z;
                fprev = f;
                s
            }
            m => {
                let jz = Jet::var(z);
                let jk = Jet::k(ZERO);
                let jet = eval(&r.f, &Env { z: jz, w: jk, v: jk, c: Jet::k(c), pix: Jet::k(p), n: n as f64 }, &mut sj);
                let (f, f1, f2, f3) = jet.derivs();
                match m {
                    Method::Newton => f / f1,
                    Method::Halley => (f * f1).scale(2.0) / ((f1 * f1).scale(2.0) - f * f2),
                    Method::Schroeder => f * f1 / (f1 * f1 - f * f2),
                    Method::Chebyshev => (f / f1) * (ONE + f * f2 / (f1 * f1).scale(2.0)),
                    Method::Householder3 => {
                        let num = (f * ((f1 * f1).scale(2.0) - f * f2)).scale(3.0);
                        let den = (f1 * f1 * f1).scale(6.0) - (f * f1 * f2).scale(6.0) + f * f * f3;
                        num / den
                    }
                    _ => unreachable!(),
                }
            }
        };
        if !step.finite() {
            return Px::interior(mi);
        }
        let mut zn = z - r.relax * step;
        if r.add_c {
            zn = zn + c;
        }
        let d = (zn - z).abs();
        z = zn;
        if d < eps {
            let fr = 1.0 - ((d.max(1e-300)).ln() / eps.ln()).log2().clamp(0.0, 1.0);
            return Px { n: n + 1, frac: fr as f32, de: 0.0, flags: CONV, root: 0, zf: [z.re as f32, z.im as f32] };
        }
        if !z.finite() || z.norm() > 1e20 {
            return Px { n: n + 1, frac: 0.0, de: 0.0, flags: ESC, root: 0, zf: [0.0, 0.0] };
        }
    }
    Px::interior(mi)
}

/// Lyapunov-Exponent einer reellen Abbildung mit Ratenfolge (A = Re p, B = Im p).
pub fn lyap_pixel(l: &LyapSpec, p: Cx, mi: u32) -> Px {
    let (a, b) = (p.re, p.im);
    let seq = &l.seq;
    let len = seq.len();
    let pi = std::f64::consts::PI;
    let f = |r: f64, x: f64| -> (f64, f64) {
        match l.map {
            LMap::Logistic => (r * x * (1.0 - x), r * (1.0 - 2.0 * x)),
            LMap::Sine => (r * (pi * x).sin(), r * pi * (pi * x).cos()),
            LMap::Cubic => (r * x * (1.0 - x * x), r * (1.0 - 3.0 * x * x)),
            LMap::Gauss(al) => {
                let e = (-al * x * x).exp();
                (e + r, -2.0 * al * x * e)
            }
            LMap::Circle(om) => (x + om - r / (2.0 * pi) * (2.0 * pi * x).sin(), 1.0 - r * (2.0 * pi * x).cos()),
            LMap::Ricker => {
                let e = (r * (1.0 - x)).exp();
                (x * e, e * (1.0 - r * x))
            }
        }
    };
    let mut x = match l.map {
        LMap::Logistic | LMap::Sine => 0.5,
        LMap::Cubic => 1.0 / 3f64.sqrt(),
        LMap::Gauss(_) | LMap::Circle(_) => 0.0,
        LMap::Ricker => 0.5,
    };
    for kk in 0..50 {
        let r = if seq[kk % len] { a } else { b };
        x = f(r, x).0;
    }
    let mut sum = 0.0;
    let nn = mi.max(10);
    for kk in 0..nn as usize {
        let r = if seq[kk % len] { a } else { b };
        let (nx, d) = f(r, x);
        x = nx;
        sum += d.abs().max(1e-30).ln();
        if !x.is_finite() || x.abs() > 1e10 {
            return Px { n: nn, frac: 0.0, de: 10.0, flags: LYAP, root: 0, zf: [0.0; 2] };
        }
    }
    Px { n: nn, frac: 0.0, de: (sum / nn as f64) as f32, flags: LYAP, root: 0, zf: [0.0; 2] }
}
