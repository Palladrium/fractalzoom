//! Kleine Ausdrucks-IR für die Delta-Formeln der Deep-Zoom-Formeln (`docs/spec/formeln.md` 2.2).
//!
//! Jede Formel wird **einmal** als Ausdruck über reelle Komponenten geschrieben
//! (Referenz `X, Y`, Abweichung `x, y`, Pixelversatz `a, b`) und danach je Zahlentyp als WGSL
//! ausgegeben:
//!
//! - [`Mode::Plain`]: einfaches f32 (Deep-Typ `f32` und direkte Iteration im Standard-Weg).
//! - [`Mode::ScaledF32`] / [`Mode::ScaledDf`]: „umskaliert“ (f32r bzw. dfexp): Jede Größe hat einen
//!   *Grad* g (Referenz 0, Abweichung 1, Produkte addieren die Grade) und ist als `v · 2^(g·ep)`
//!   gespeichert, mit einem Exponenten `ep` pro Pixel. Bei Summen ungleicher Grade wird der höhere
//!   Grad mit `2^(Δg·ep)` (`SC1..SC4`) auf den niedrigeren gebracht; Unterlauf heißt dort
//!   „vernachlässigbar“. In `diffabs(A, a)` wird der Referenzwert `A` hochskaliert und gekappt.
//! - [`Mode::Rf`] / [`Mode::Rd`]: floatexp (f32 bzw. double-float mit eigenem Exponenten je Zahl),
//!   für den langsamen, exakten Schritt.
//!
//! Gleiche Teilausdrücke werden nur einmal ausgegeben (Hash-Consing).

use std::collections::HashMap;
use std::fmt::Write as _;

use fz_core::FormulaId;

/// Blätter der Ausdrücke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Leaf {
    /// Referenz `Z = X + iY` (Grad 0)
    RefX,
    RefY,
    /// Abweichung `δz = x + iy` (Grad 1)
    Dx,
    Dy,
    /// Pixelversatz `δc = a + ib` (Grad 1)
    Ca,
    Cb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Node {
    Leaf(Leaf),
    /// Konstante (Bits eines f64)
    Const(u64),
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
    Neg(usize),
    Abs(usize),
    /// `diffabs(A, a) = |A + a| − |A|`
    Diffabs(usize, usize),
    /// P4-C2: relative Funktion einer komplexen Abweichung `(re, im)` (Grad 1 bzw. Konstante),
    /// Real- (`false`) bzw. Imaginärteil (`true`) des Ergebnisses (Grad 0); braucht `trans.wgsl`.
    CRel(RelFn, usize, usize, bool),
    /// P4-C2: Hilfswert i der Referenz (Grad 0), Real- bzw. Imaginärteil; der Kernel definiert
    /// `aux{i}x`, `aux{i}y` (im Modus des Kernels).
    Aux(u8, bool),
}

/// Relative Funktionen der Delta-Algebra (Plan §2.1, §6): Ausgabe Grad 0, Argument unskaliert
/// gebraucht (beim Unterlauf ist der Grenzwert exakt). GPU-Gegenstücke `tcd_*` in `trans.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelFn {
    /// `sin z / z`
    Sinc,
    /// `sinh z / z`
    Shc,
    /// `expm1(z) / z`
    Expm1c,
    /// `log1p(z) / z`
    Log1pc,
    /// `(cos z − 1) / z²`
    Cosm1c,
    /// `(cosh z − 1) / z²`
    Coshm1c,
}

impl RelFn {
    fn wgsl(self) -> &'static str {
        match self {
            RelFn::Sinc => "sinc",
            RelFn::Shc => "shc",
            RelFn::Expm1c => "expm1c",
            RelFn::Log1pc => "log1pc",
            RelFn::Cosm1c => "cosm1c",
            RelFn::Coshm1c => "coshm1c",
        }
    }
}

/// Ausgabeform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Plain,
    ScaledF32,
    ScaledDf,
    Rf,
    Rd,
}

/// Ausdrucksgraph.
#[derive(Default)]
pub struct Expr {
    nodes: Vec<Node>,
    deg: Vec<i32>,
    map: HashMap<Node, usize>,
    /// Referenz als 0 einsetzen (direkte Iteration `z' = f(z) + c`).
    direct: bool,
}

pub type Id = usize;

#[derive(Clone, Copy, Debug)]
pub struct C {
    pub re: Id,
    pub im: Id,
}

impl Expr {
    pub fn new(direct: bool) -> Expr {
        Expr { direct, ..Default::default() }
    }

    fn push(&mut self, n: Node, d: i32) -> Id {
        if let Some(&i) = self.map.get(&n) {
            return i;
        }
        self.nodes.push(n);
        self.deg.push(d);
        let i = self.nodes.len() - 1;
        self.map.insert(n, i);
        i
    }

    fn konst(&self, i: Id) -> Option<f64> {
        match self.nodes[i] {
            Node::Const(b) => Some(f64::from_bits(b)),
            _ => None,
        }
    }

    pub fn leaf(&mut self, l: Leaf) -> Id {
        if self.direct && matches!(l, Leaf::RefX | Leaf::RefY) {
            return self.k(0.0);
        }
        let d = if matches!(l, Leaf::RefX | Leaf::RefY) { 0 } else { 1 };
        self.push(Node::Leaf(l), d)
    }

    pub fn k(&mut self, v: f64) -> Id {
        self.push(Node::Const(v.to_bits()), 0)
    }

    pub fn add(&mut self, a: Id, b: Id) -> Id {
        match (self.konst(a), self.konst(b)) {
            (Some(x), Some(y)) => return self.k(x + y),
            (Some(0.0), None) => return b,
            (None, Some(0.0)) => return a,
            _ => {}
        }
        let d = self.deg[a].min(self.deg[b]);
        self.push(Node::Add(a, b), d)
    }

    pub fn sub(&mut self, a: Id, b: Id) -> Id {
        match (self.konst(a), self.konst(b)) {
            (Some(x), Some(y)) => return self.k(x - y),
            (Some(0.0), None) => return self.neg(b),
            (None, Some(0.0)) => return a,
            _ => {}
        }
        let d = self.deg[a].min(self.deg[b]);
        self.push(Node::Sub(a, b), d)
    }

    pub fn mul(&mut self, a: Id, b: Id) -> Id {
        match (self.konst(a), self.konst(b)) {
            (Some(x), Some(y)) => return self.k(x * y),
            (Some(0.0), _) | (_, Some(0.0)) => return self.k(0.0),
            (Some(1.0), _) => return b,
            (_, Some(1.0)) => return a,
            _ => {}
        }
        // Konstante immer links (einheitliche Ausgabe als Skalierung)
        let (a, b) = if self.konst(b).is_some() { (b, a) } else { (a, b) };
        let d = self.deg[a] + self.deg[b];
        self.push(Node::Mul(a, b), d)
    }

    pub fn neg(&mut self, a: Id) -> Id {
        if let Some(x) = self.konst(a) {
            return self.k(-x);
        }
        if let Node::Neg(i) = self.nodes[a] {
            return i;
        }
        let d = self.deg[a];
        self.push(Node::Neg(a), d)
    }

    pub fn abs(&mut self, a: Id) -> Id {
        if let Some(x) = self.konst(a) {
            return self.k(x.abs());
        }
        let d = self.deg[a];
        self.push(Node::Abs(a), d)
    }

    /// `diffabs(A, a) = |A + a| − |A|` (A Referenzwert, a Delta).
    pub fn diffabs(&mut self, big: Id, a: Id) -> Id {
        if let Some(x) = self.konst(big)
            && x == 0.0 {
                return self.abs(a);
            }
        assert!(self.deg[big] <= self.deg[a], "diffabs: Referenzteil hat höheren Grad");
        let d = self.deg[a];
        self.push(Node::Diffabs(big, a), d)
    }

    /// P4-C2: relative Funktion `f` einer komplexen Abweichung `a` (Grad 1, bzw. Grad 0 für
    /// Referenzwerte); Ergebnis Grad 0. Braucht `trans.wgsl` im Kernel ([`Expr::needs_trans`]).
    pub fn crel(&mut self, f: RelFn, a: C) -> C {
        let (dr, di) = (self.deg[a.re], self.deg[a.im]);
        assert!(
            dr == di || self.konst(a.re) == Some(0.0) || self.konst(a.im) == Some(0.0),
            "crel: Real- und Imaginärteil mit verschiedenem Grad"
        );
        let re = self.push(Node::CRel(f, a.re, a.im, false), 0);
        let im = self.push(Node::CRel(f, a.re, a.im, true), 0);
        C { re, im }
    }

    /// P4-C2: Hilfswert `i` der Referenz (Grad 0); der Kernel definiert `aux{i}x`, `aux{i}y`.
    pub fn aux(&mut self, i: u8) -> C {
        let re = self.push(Node::Aux(i, false), 0);
        let im = self.push(Node::Aux(i, true), 0);
        C { re, im }
    }

    /// Braucht der Ausdruck die Mathebibliothek `trans.wgsl`?
    pub fn needs_trans(&self) -> bool {
        self.nodes.iter().any(|n| matches!(n, Node::CRel(..)))
    }

    // ---- komplexe Helfer ------------------------------------------------------------------

    pub fn cadd(&mut self, a: C, b: C) -> C {
        let re = self.add(a.re, b.re);
        let im = self.add(a.im, b.im);
        C { re, im }
    }
    pub fn cmul(&mut self, a: C, b: C) -> C {
        let t1 = self.mul(a.re, b.re);
        let t2 = self.mul(a.im, b.im);
        let t3 = self.mul(a.re, b.im);
        let t4 = self.mul(a.im, b.re);
        let re = self.sub(t1, t2);
        let im = self.add(t3, t4);
        C { re, im }
    }
    pub fn cscale(&mut self, k: f64, a: C) -> C {
        let kk = self.k(k);
        let re = self.mul(kk, a.re);
        let im = self.mul(kk, a.im);
        C { re, im }
    }
    pub fn cconj(&mut self, a: C) -> C {
        let im = self.neg(a.im);
        C { re: a.re, im }
    }
    pub fn cpow(&mut self, a: C, n: u32) -> C {
        let mut r = C { re: self.k(1.0), im: self.k(0.0) };
        for _ in 0..n {
            r = self.cmul(r, a);
        }
        r
    }

    /// Gibt die Knoten (nur die von `outs` erreichbaren) als WGSL aus. Rückgabe: Code (eine
    /// `let`-Zeile je Knoten) und die Ausdrücke der Ausgaben, bereits auf Grad `out_deg` gebracht
    /// (nur in den skalierten Modi von Bedeutung).
    pub fn emit(&self, outs: &[Id], mode: Mode, out_deg: i32) -> (String, Vec<String>) {
        let mut live = vec![false; self.nodes.len()];
        let mut stack: Vec<Id> = outs.to_vec();
        while let Some(i) = stack.pop() {
            if live[i] {
                continue;
            }
            live[i] = true;
            match self.nodes[i] {
                Node::Add(a, b) | Node::Sub(a, b) | Node::Mul(a, b) | Node::Diffabs(a, b) | Node::CRel(_, a, b, _) => {
                    stack.push(a);
                    stack.push(b);
                }
                Node::Neg(a) | Node::Abs(a) => stack.push(a),
                _ => {}
            }
        }
        let scaled = matches!(mode, Mode::ScaledF32 | Mode::ScaledDf);
        let mut code = String::new();
        let name = |i: Id| -> String {
            match self.nodes[i] {
                Node::Leaf(l) => leaf_name(l).to_string(),
                Node::Aux(i, im) => format!("aux{i}{}", if im { "y" } else { "x" }),
                Node::Const(b) => const_expr(f64::from_bits(b), mode),
                _ => format!("t{i}"),
            }
        };
        // Wert von Knoten i auf Grad `to` bringen (nur abwärts: Faktor 2^((g−to)·ep))
        let at = |i: Id, to: i32| -> String {
            let n = name(i);
            if !scaled {
                return n;
            }
            let g = self.deg[i];
            if g == to || self.konst(i).is_some() {
                n
            } else if g > to {
                let k = g - to;
                assert!(k <= 4, "Gradabstand {k} > 4");
                format!("({n} * SC{k})")
            } else {
                panic!("Aufwärtsskalierung nur in diffabs")
            }
        };
        for (i, &alive) in live.iter().enumerate().take(self.nodes.len()) {
            if !alive {
                continue;
            }
            let d = self.deg[i];
            let e = match self.nodes[i] {
                Node::Leaf(_) | Node::Const(_) | Node::Aux(..) => continue,
                Node::CRel(f, a, b, im) => {
                    let part = if im { "im" } else { "re" };
                    let fname = f.wgsl();
                    let (na, nb) = (name(a), name(b));
                    // Exponent des unskalierten Arguments: Grad · ep (umskalierte Modi)
                    let k = self.deg[a].max(self.deg[b]);
                    let ev = match k {
                        0 => "0".to_string(),
                        1 => "EPV".to_string(),
                        _ => format!("{k} * EPV"),
                    };
                    match mode {
                        Mode::Plain => format!("tc_{fname}(TC2(vec2<f32>({na}, 0.0), vec2<f32>({nb}, 0.0))).{part}.x"),
                        Mode::ScaledF32 => format!("tcd_{fname}(cd_norm(vec2<f32>({na}, 0.0), vec2<f32>({nb}, 0.0), {ev})).{part}.x"),
                        Mode::ScaledDf => format!("tcd_{fname}(cd_norm({na}, {nb}, {ev})).{part}"),
                        Mode::Rf => format!("rf_norm(tcd_{fname}(tcd_of_rf({na}, {nb})).{part}.x, 0)"),
                        Mode::Rd => format!("rd_norm(tcd_{fname}(tcd_of_rd({na}, {nb})).{part}, 0)"),
                    }
                }
                Node::Add(a, b) => binop(mode, "add", &at(a, d), &at(b, d)),
                Node::Sub(a, b) => binop(mode, "sub", &at(a, d), &at(b, d)),
                Node::Mul(a, b) => match self.konst(a) {
                    Some(k) => mulk(mode, &name(b), k),
                    None => binop(mode, "mul", &name(a), &name(b)),
                },
                Node::Neg(a) => match mode {
                    Mode::Plain | Mode::ScaledF32 | Mode::ScaledDf => format!("-({})", name(a)),
                    Mode::Rf => format!("rf_neg({})", name(a)),
                    Mode::Rd => format!("rd_neg({})", name(a)),
                },
                Node::Abs(a) => match mode {
                    Mode::Plain | Mode::ScaledF32 => format!("abs({})", name(a)),
                    Mode::ScaledDf => format!("df_abs({})", name(a)),
                    Mode::Rf => format!("rf_abs({})", name(a)),
                    Mode::Rd => format!("rd_abs({})", name(a)),
                },
                Node::Diffabs(big, a) => {
                    let bn = if scaled && self.deg[big] < self.deg[a] {
                        let k = self.deg[a] - self.deg[big];
                        assert!(k == 1, "diffabs: Gradabstand {k}");
                        match mode {
                            Mode::ScaledF32 => format!("up_f({})", name(big)),
                            _ => format!("up_d({})", name(big)),
                        }
                    } else {
                        name(big)
                    };
                    match mode {
                        Mode::Plain | Mode::ScaledF32 => format!("diffabs_f({bn}, {})", name(a)),
                        Mode::ScaledDf => format!("diffabs_d({bn}, {})", name(a)),
                        Mode::Rf => format!("rf_diffabs({bn}, {})", name(a)),
                        Mode::Rd => format!("rd_diffabs({bn}, {})", name(a)),
                    }
                }
            };
            let _ = writeln!(code, "    let t{i} = {e};");
        }
        let outs_s = outs
            .iter()
            .map(|&o| {
                if scaled {
                    assert!(self.deg[o] >= out_deg || self.konst(o).is_some(), "Ausgabe hat Grad {} < {out_deg}", self.deg[o]);
                    at(o, out_deg)
                } else {
                    name(o)
                }
            })
            .collect();
        (code, outs_s)
    }
}

fn leaf_name(l: Leaf) -> &'static str {
    match l {
        Leaf::RefX => "X",
        Leaf::RefY => "Y",
        Leaf::Dx => "x",
        Leaf::Dy => "y",
        Leaf::Ca => "a",
        Leaf::Cb => "b",
    }
}

/// WGSL-Literal für f32
pub fn f32_lit(v: f64) -> String {
    let f = v as f32;
    let s = format!("{f:?}");
    if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") { s } else { format!("{s}.0") }
}

fn const_expr(v: f64, mode: Mode) -> String {
    match mode {
        Mode::Plain | Mode::ScaledF32 => f32_lit(v),
        Mode::ScaledDf => format!("vec2<f32>({}, 0.0)", f32_lit(v)),
        Mode::Rf => format!("rf_c({})", f32_lit(v)),
        Mode::Rd => format!("rd_c({})", f32_lit(v)),
    }
}

fn binop(mode: Mode, op: &str, a: &str, b: &str) -> String {
    match mode {
        Mode::Plain | Mode::ScaledF32 => {
            let o = match op {
                "add" => "+",
                "sub" => "-",
                _ => "*",
            };
            format!("{a} {o} {b}")
        }
        Mode::ScaledDf => format!("df_{op}({a}, {b})"),
        Mode::Rf => format!("rf_{op}({a}, {b})"),
        Mode::Rd => format!("rd_{op}({a}, {b})"),
    }
}

fn mulk(mode: Mode, a: &str, k: f64) -> String {
    let lit = f32_lit(k);
    let pow2 = k != 0.0 && (k.abs().log2().fract() == 0.0);
    match mode {
        Mode::Plain | Mode::ScaledF32 => format!("{lit} * {a}"),
        Mode::ScaledDf => {
            if pow2 {
                format!("{lit} * {a}")
            } else {
                format!("df_mulk({a}, {lit})")
            }
        }
        Mode::Rf => format!("rf_mulk({a}, {lit})"),
        Mode::Rd => format!("rd_mulk({a}, {lit})"),
    }
}

/// Binomialkoeffizient.
fn binom(n: u32, k: u32) -> f64 {
    let mut r = 1.0;
    for i in 0..k {
        r = r * (n - i) as f64 / (i + 1) as f64;
    }
    r
}

/// Delta-Formel `δz' = Delta(Z, δz, δc)` (formeln.md 2.2). Mit `Expr::new(true)` (Z = 0) ist das
/// die direkte Iteration `z' = f(z) + c`.
pub fn delta(f: FormulaId, e: &mut Expr) -> Option<(Id, Id)> {
    use FormulaId as F;
    let xx = e.leaf(Leaf::RefX);
    let yy = e.leaf(Leaf::RefY);
    let x = e.leaf(Leaf::Dx);
    let y = e.leaf(Leaf::Dy);
    let a = e.leaf(Leaf::Ca);
    let b = e.leaf(Leaf::Cb);
    let z = C { re: xx, im: yy };
    let dz = C { re: x, im: y };
    // δx' der Mandelbrot-Familie: (2X + x)x − (2Y + y)y
    let mandel_re = |e: &mut Expr| {
        let two = e.k(2.0);
        let tx = e.mul(two, xx);
        let tx = e.add(tx, x);
        let ty = e.mul(two, yy);
        let ty = e.add(ty, y);
        let p = e.mul(tx, x);
        let q = e.mul(ty, y);
        e.sub(p, q)
    };
    // Xy + xY + xy = X·y + x·(Y + y)
    let cross = |e: &mut Expr| {
        let p = e.mul(xx, y);
        let yy_y = e.add(yy, y);
        let q = e.mul(x, yy_y);
        e.add(p, q)
    };
    // diffabs(X² − Y², 2Xx + x² − 2Yy − y²)  (Celtic δx' ohne + a)
    let celtic_re = |e: &mut Expr| {
        let x2 = e.mul(xx, xx);
        let y2 = e.mul(yy, yy);
        let big = e.sub(x2, y2);
        let small = mandel_re(e);
        e.diffabs(big, small)
    };
    // |X + x|·y + diffabs(X, x)·Y   (Perpendicular-Teil)
    let perp = |e: &mut Expr| {
        let xs = e.add(xx, x);
        let p = e.abs(xs);
        let t1 = e.mul(p, y);
        let dx = e.diffabs(xx, x);
        let t2 = e.mul(dx, yy);
        e.add(t1, t2)
    };
    // Horner für Σ_{k=1..n} C(n,k) Z^{n−k} δz^k
    let horner = |e: &mut Expr, n: u32| -> C {
        let mut h = C { re: e.k(1.0), im: e.k(0.0) };
        for k in (1..n).rev() {
            let zp = e.cpow(z, n - k);
            let coef = e.cscale(binom(n, k), zp);
            let t = e.cmul(dz, h);
            h = e.cadd(coef, t);
        }
        e.cmul(dz, h)
    };
    let r = match f {
        F::Mandelbrot | F::Multibrot3 | F::Multibrot4 | F::Multibrot5 => {
            let n = match f {
                F::Mandelbrot => 2,
                F::Multibrot3 => 3,
                F::Multibrot4 => 4,
                _ => 5,
            };
            let h = horner(e, n);
            let c = C { re: a, im: b };
            let r = e.cadd(h, c);
            (r.re, r.im)
        }
        F::Tricorn | F::Tricorn3 => {
            let n = if f == F::Tricorn { 2 } else { 3 };
            let h = horner(e, n);
            let h = e.cconj(h);
            let c = C { re: a, im: b };
            let r = e.cadd(h, c);
            (r.re, r.im)
        }
        F::BurningShip => {
            let re = mandel_re(e);
            let re = e.add(re, a);
            let xy = e.mul(xx, yy);
            let cr = cross(e);
            let d = e.diffabs(xy, cr);
            let m2 = e.k(-2.0);
            let im = e.mul(m2, d);
            let im = e.add(im, b);
            (re, im)
        }
        F::BurningShip3 => {
            // P = |X + x|, AX = |X|, ax = diffabs(X, x); Q, AY, ay analog
            let xs = e.add(xx, x);
            let pp = e.abs(xs);
            let ax_ = e.abs(xx);
            let ax = e.diffabs(xx, x);
            let ys = e.add(yy, y);
            let qq = e.abs(ys);
            let ay_ = e.abs(yy);
            let ay = e.diffabs(yy, y);
            let three = e.k(3.0);
            let two = e.k(2.0);
            // δx' = ax·(P² + P·AX + AX²) − 3·(P·(2Yy + y²) + ax·Y²) + a
            let p2 = e.mul(pp, pp);
            let pax = e.mul(pp, ax_);
            let ax2 = e.mul(ax_, ax_);
            let s1 = e.add(p2, pax);
            let s1 = e.add(s1, ax2);
            let t1 = e.mul(ax, s1);
            let ty = e.mul(two, yy);
            let ty = e.add(ty, y);
            let w = e.mul(ty, y); // 2Yy + y²
            let pw = e.mul(pp, w);
            let y2 = e.mul(yy, yy);
            let axy2 = e.mul(ax, y2);
            let s2 = e.add(pw, axy2);
            let t2 = e.mul(three, s2);
            let re = e.sub(t1, t2);
            let re = e.add(re, a);
            // δy' = −(3·((2Xx + x²)·Q + X²·ay) − ay·(Q² + Q·AY + AY²)) + b
            let tx = e.mul(two, xx);
            let tx = e.add(tx, x);
            let v = e.mul(tx, x); // 2Xx + x²
            let vq = e.mul(v, qq);
            let x2 = e.mul(xx, xx);
            let x2ay = e.mul(x2, ay);
            let s3 = e.add(vq, x2ay);
            let t3 = e.mul(three, s3);
            let q2 = e.mul(qq, qq);
            let qay = e.mul(qq, ay_);
            let ay2 = e.mul(ay_, ay_);
            let s4 = e.add(q2, qay);
            let s4 = e.add(s4, ay2);
            let t4 = e.mul(ay, s4);
            let inner = e.sub(t3, t4);
            let im = e.neg(inner);
            let im = e.add(im, b);
            (re, im)
        }
        F::Celtic => {
            let re = celtic_re(e);
            let re = e.add(re, a);
            let cr = cross(e);
            let two = e.k(2.0);
            let im = e.mul(two, cr);
            let im = e.add(im, b);
            (re, im)
        }
        F::Buffalo => {
            let re = celtic_re(e);
            let re = e.add(re, a);
            let xy = e.mul(xx, yy);
            let cr = cross(e);
            let d = e.diffabs(xy, cr);
            let m2 = e.k(-2.0);
            let im = e.mul(m2, d);
            let im = e.add(im, b);
            (re, im)
        }
        F::PerpendicularMandelbrot | F::Heart | F::PerpendicularCeltic => {
            let re = if f == F::PerpendicularCeltic { celtic_re(e) } else { mandel_re(e) };
            let re = e.add(re, a);
            let pr = perp(e);
            let k = e.k(if f == F::Heart { 2.0 } else { -2.0 });
            let im = e.mul(k, pr);
            let im = e.add(im, b);
            (re, im)
        }
        F::PerpendicularBurningShip => {
            let re = mandel_re(e);
            let re = e.add(re, a);
            // −2·((X + x)·diffabs(Y, y) + x·|Y|) + b
            let xs = e.add(xx, x);
            let dy = e.diffabs(yy, y);
            let t1 = e.mul(xs, dy);
            let ay = e.abs(yy);
            let t2 = e.mul(x, ay);
            let s = e.add(t1, t2);
            let m2 = e.k(-2.0);
            let im = e.mul(m2, s);
            let im = e.add(im, b);
            (re, im)
        }
        F::CelticMandelbar => {
            let re = celtic_re(e);
            let re = e.add(re, a);
            let cr = cross(e);
            let m2 = e.k(-2.0);
            let im = e.mul(m2, cr);
            let im = e.add(im, b);
            (re, im)
        }
        _ => return None,
    };
    Some(r)
}

/// Grad `d` der Deep-Formel für die Distanzschätzung (nur Mandelbrot/Multibrot).
pub fn de_degree(f: FormulaId) -> Option<u32> {
    match f {
        FormulaId::Mandelbrot => Some(2),
        FormulaId::Multibrot3 => Some(3),
        FormulaId::Multibrot4 => Some(4),
        FormulaId::Multibrot5 => Some(5),
        _ => None,
    }
}

/// Höchster Polynomgrad der Formel (für die Schwelle des langsamen Wegs).
pub fn poly_degree(f: FormulaId) -> u32 {
    match f {
        FormulaId::Multibrot3 | FormulaId::Tricorn3 | FormulaId::BurningShip3 => 3,
        FormulaId::Multibrot4 => 4,
        FormulaId::Multibrot5 => 5,
        _ => 2,
    }
}

/// WGSL-Funktion `fname(X, Y, x, y, a, b) -> RET` für die Delta-Formel im Modus `mode`.
pub fn delta_fn(f: FormulaId, mode: Mode, direct: bool, fname: &str) -> Option<String> {
    let mut e = Expr::new(direct);
    let (re, im) = delta(f, &mut e)?;
    let (code, outs) = e.emit(&[re, im], mode, 1);
    let (arg, ret, ctor) = match mode {
        Mode::Plain => ("f32", "vec2<f32>", "vec2<f32>"),
        Mode::ScaledF32 => ("f32", "W2", "W2"),
        Mode::ScaledDf => ("vec2<f32>", "W2", "W2"),
        Mode::Rf => ("RF", "FE2", "FE2"),
        Mode::Rd => ("RD", "FE2", "FE2"),
    };
    let mut s = String::new();
    let _ = writeln!(s, "fn {fname}(X: {arg}, Y: {arg}, x: {arg}, y: {arg}, a: {arg}, b: {arg}) -> {ret} {{");
    s.push_str(&code);
    // Ausgaben mit Konstanten (direkt, z. B. 0) als Typ des Modus
    let _ = writeln!(s, "    return {ctor}({}, {});", outs[0], outs[1]);
    let _ = writeln!(s, "}}");
    Some(s)
}

/// Zahl für [`eval_delta`] (nur Tests/Diagnose: dieselbe Formel-IR auf der CPU auswerten).
pub trait IrNum: Clone {
    fn konst(v: f64, like: &Self) -> Self;
    fn add(&self, o: &Self) -> Self;
    fn sub(&self, o: &Self) -> Self;
    fn mul(&self, o: &Self) -> Self;
    fn neg(&self) -> Self;
    fn abs(&self) -> Self;
    fn diffabs(&self, a: &Self) -> Self;
    /// Relative Funktion von `self + i·im` (P4-C2); Standard: nicht unterstützt.
    fn crel(&self, _f: RelFn, _im: &Self) -> (Self, Self) {
        unimplemented!("IrNum::crel")
    }
}

/// Wertet die Delta-Formel (dieselbe IR wie die Shader) für beliebige Zahlen aus.
pub fn eval_delta<T: IrNum>(f: FormulaId, xx: &T, yy: &T, x: &T, y: &T, a: &T, b: &T) -> Option<(T, T)> {
    let mut e = Expr::new(false);
    let (re, im) = delta(f, &mut e)?;
    let mut v: Vec<Option<T>> = vec![None; e.nodes.len()];
    for i in 0..e.nodes.len() {
        let g = |j: usize| v[j].clone().expect("topologisch");
        let r = match e.nodes[i] {
            Node::Leaf(Leaf::RefX) => xx.clone(),
            Node::Leaf(Leaf::RefY) => yy.clone(),
            Node::Leaf(Leaf::Dx) => x.clone(),
            Node::Leaf(Leaf::Dy) => y.clone(),
            Node::Leaf(Leaf::Ca) => a.clone(),
            Node::Leaf(Leaf::Cb) => b.clone(),
            Node::Const(bits) => T::konst(f64::from_bits(bits), x),
            Node::Add(p, q) => g(p).add(&g(q)),
            Node::Sub(p, q) => g(p).sub(&g(q)),
            Node::Mul(p, q) => g(p).mul(&g(q)),
            Node::Neg(p) => g(p).neg(),
            Node::Abs(p) => g(p).abs(),
            Node::Diffabs(p, q) => g(p).diffabs(&g(q)),
            Node::CRel(f, p, q, im) => {
                let (re, imv) = g(p).crel(f, &g(q));
                if im { imv } else { re }
            }
            Node::Aux(..) => panic!("eval_delta: Hilfswerte nicht unterstützt"),
        };
        v[i] = Some(r);
    }
    Some((v[re].clone()?, v[im].clone()?))
}
