//! Formel-Ausdrücke: Baum (zum Erzeugen, Mutieren, Anzeigen) und kompilierte Postfix-Programme
//! (zum schnellen Auswerten pro Pixel, generisch über den Zahlentyp).

use crate::cx::*;
use crate::num::Num;
use std::fmt;

/// Einstellige Operationen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum U {
    Neg,
    Conj,
    Sqr,
    Cube,
    PowI(i32),
    Recip,
    Exp,
    Ln,
    Sin,
    Cos,
    Sinh,
    Cosh,
    Tan,
    Tanh,
    Sqrt,
    PowR(f64),
    Gamma,
    /// |Re z| + i·Im z
    AbsRe,
    /// Re z + i·|Im z|
    AbsIm,
    /// |Re z| + i·|Im z|
    AbsBoth,
    /// Im z + i·Re z
    Swap,
    /// Re z (als reelle Zahl)
    Re,
    /// Im z (als reelle Zahl)
    Im,
    /// |z|
    Mag,
    /// |z|²
    Norm,
    MulI,
    /// glatter Betrag beider Komponenten: s(x) = x²/√(x²+ε²)
    SoftAbs(f64),
    /// Runden beider Komponenten (Gauß-Gitter)
    Round,
}

/// Zweistellige Operationen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum B {
    Add,
    Sub,
    Mul,
    Div,
    /// Algebra-Multiplikation mit u² = −s
    MulS(f64),
    /// Re a + i·Re b
    Make,
    /// a^b = exp(b·ln a)
    Pow,
}

/// Ausdrucksbaum.
#[derive(Clone, Debug, PartialEq)]
pub enum E {
    /// aktueller Wert z_n
    Z,
    /// Gedächtnis z_{n−1} (bzw. zweites Register)
    W,
    /// z_{n−2}
    V,
    /// Parameter c
    C,
    /// Pixel p
    Pix,
    /// Iterationszähler n (reell)
    N,
    K(Cx),
    Un(U, Box<E>),
    Bin(B, Box<E>, Box<E>),
    /// Re(cond) > 0 ? a : b
    Sel(Box<E>, Box<E>, Box<E>),
}

#[derive(Clone, Copy, Debug)]
pub enum Op {
    Z,
    W,
    V,
    C,
    Pix,
    N,
    K(Cx),
    Un(U),
    Bin(B),
    Sel,
}

// ---------- Bausteine ----------------------------------------------------------------------------
pub fn z() -> E {
    E::Z
}
pub fn w() -> E {
    E::W
}
pub fn v() -> E {
    E::V
}
pub fn c() -> E {
    E::C
}
pub fn pix() -> E {
    E::Pix
}
pub fn nn() -> E {
    E::N
}
pub fn k(re: f64, im: f64) -> E {
    E::K(cx(re, im))
}
pub fn kr(re: f64) -> E {
    E::K(cx(re, 0.0))
}
pub fn kc(v: Cx) -> E {
    E::K(v)
}
/// e^{iθ} (θ in Grad)
pub fn cis_deg(deg: f64) -> E {
    E::K(Cx::cis(deg.to_radians()))
}
pub fn un(u: U, a: E) -> E {
    E::Un(u, Box::new(a))
}
pub fn bin(b: B, l: E, r: E) -> E {
    E::Bin(b, Box::new(l), Box::new(r))
}
pub fn sqr(a: E) -> E {
    un(U::Sqr, a)
}
pub fn cube(a: E) -> E {
    un(U::Cube, a)
}
pub fn powi(a: E, n: i32) -> E {
    match n {
        2 => sqr(a),
        3 => cube(a),
        _ => un(U::PowI(n), a),
    }
}
pub fn powr(a: E, r: f64) -> E {
    un(U::PowR(r), a)
}
pub fn conj(a: E) -> E {
    un(U::Conj, a)
}
pub fn absb(a: E) -> E {
    un(U::AbsBoth, a)
}
pub fn absre(a: E) -> E {
    un(U::AbsRe, a)
}
pub fn absim(a: E) -> E {
    un(U::AbsIm, a)
}
pub fn sabs(a: E, eps: f64) -> E {
    un(U::SoftAbs(eps), a)
}
pub fn re(a: E) -> E {
    un(U::Re, a)
}
pub fn im(a: E) -> E {
    un(U::Im, a)
}
pub fn mag(a: E) -> E {
    un(U::Mag, a)
}
pub fn norm(a: E) -> E {
    un(U::Norm, a)
}
pub fn exp(a: E) -> E {
    un(U::Exp, a)
}
pub fn ln(a: E) -> E {
    un(U::Ln, a)
}
pub fn sin(a: E) -> E {
    un(U::Sin, a)
}
pub fn cos(a: E) -> E {
    un(U::Cos, a)
}
pub fn sinh(a: E) -> E {
    un(U::Sinh, a)
}
pub fn cosh(a: E) -> E {
    un(U::Cosh, a)
}
pub fn tan(a: E) -> E {
    un(U::Tan, a)
}
pub fn tanh(a: E) -> E {
    un(U::Tanh, a)
}
pub fn recip(a: E) -> E {
    un(U::Recip, a)
}
pub fn sqrt(a: E) -> E {
    un(U::Sqrt, a)
}
pub fn gamma_e(a: E) -> E {
    un(U::Gamma, a)
}
pub fn muli(a: E) -> E {
    un(U::MulI, a)
}
pub fn swap(a: E) -> E {
    un(U::Swap, a)
}
pub fn round(a: E) -> E {
    un(U::Round, a)
}
pub fn muls(a: E, b: E, s: f64) -> E {
    bin(B::MulS(s), a, b)
}
pub fn make(a: E, b: E) -> E {
    bin(B::Make, a, b)
}
pub fn pow(a: E, b: E) -> E {
    bin(B::Pow, a, b)
}
pub fn sel(cond: E, a: E, b: E) -> E {
    E::Sel(Box::new(cond), Box::new(a), Box::new(b))
}

impl std::ops::Add for E {
    type Output = E;
    fn add(self, o: E) -> E {
        bin(B::Add, self, o)
    }
}
impl std::ops::Sub for E {
    type Output = E;
    fn sub(self, o: E) -> E {
        bin(B::Sub, self, o)
    }
}
impl std::ops::Mul for E {
    type Output = E;
    fn mul(self, o: E) -> E {
        bin(B::Mul, self, o)
    }
}
impl std::ops::Div for E {
    type Output = E;
    fn div(self, o: E) -> E {
        bin(B::Div, self, o)
    }
}
impl std::ops::Neg for E {
    type Output = E;
    fn neg(self) -> E {
        un(U::Neg, self)
    }
}

// ---------- Anzeige ------------------------------------------------------------------------------
pub fn fnum(x: f64) -> String {
    if x == x.round() && x.abs() < 1e6 {
        format!("{}", x as i64)
    } else {
        let s = format!("{:.4}", x);
        let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        if s == "-0" { "0".into() } else { s }
    }
}
pub fn fcx(c: Cx) -> String {
    if c.im == 0.0 {
        fnum(c.re)
    } else if c.re == 0.0 {
        if c.im == 1.0 { "i".into() } else if c.im == -1.0 { "-i".into() } else { format!("{}i", fnum(c.im)) }
    } else {
        let sign = if c.im < 0.0 { "-" } else { "+" };
        format!("({}{}{}i)", fnum(c.re), sign, fnum(c.im.abs()))
    }
}

impl E {
    fn prec(&self) -> u8 {
        match self {
            E::Bin(B::Add, ..) | E::Bin(B::Sub, ..) => 1,
            E::Bin(B::Mul, ..) | E::Bin(B::Div, ..) => 2,
            E::Un(U::Neg, _) => 3,
            E::Un(U::Sqr, _) | E::Un(U::Cube, _) | E::Un(U::PowI(_), _) | E::Un(U::PowR(_), _) | E::Bin(B::Pow, ..) => 4,
            E::K(c) if c.re != 0.0 && c.im != 0.0 => 5,
            E::K(c) if c.re < 0.0 || c.im < 0.0 => 3,
            _ => 5,
        }
    }
    fn p(&self, min: u8) -> String {
        let s = self.to_string();
        if self.prec() < min { format!("({s})") } else { s }
    }
    pub fn size(&self) -> usize {
        match self {
            E::Un(_, a) => 1 + a.size(),
            E::Bin(_, a, b) => 1 + a.size() + b.size(),
            E::Sel(c, a, b) => 1 + c.size() + a.size() + b.size(),
            _ => 1,
        }
    }
    pub fn uses(&self, leaf: &E) -> bool {
        if self == leaf {
            return true;
        }
        match self {
            E::Un(_, a) => a.uses(leaf),
            E::Bin(_, a, b) => a.uses(leaf) || b.uses(leaf),
            E::Sel(c, a, b) => c.uses(leaf) || a.uses(leaf) || b.uses(leaf),
            _ => false,
        }
    }
    /// Ersetzt ein Blatt durch einen Ausdruck.
    pub fn subst(&self, leaf: &E, by: &E) -> E {
        if self == leaf {
            return by.clone();
        }
        match self {
            E::Un(u, a) => un(*u, a.subst(leaf, by)),
            E::Bin(b, l, r) => bin(*b, l.subst(leaf, by), r.subst(leaf, by)),
            E::Sel(cn, a, b) => sel(cn.subst(leaf, by), a.subst(leaf, by), b.subst(leaf, by)),
            o => o.clone(),
        }
    }
    /// Enthält nur holomorphe Operationen (für Nullstellenverfahren und Jet-Ableitung).
    pub fn holomorphic(&self) -> bool {
        match self {
            E::Un(u, a) => {
                !matches!(
                    u,
                    U::Conj | U::AbsRe | U::AbsIm | U::AbsBoth | U::Swap | U::Re | U::Im | U::Mag | U::Norm | U::SoftAbs(_) | U::Round
                ) && a.holomorphic()
            }
            E::Bin(b, l, r) => !matches!(b, B::MulS(_) | B::Make) && l.holomorphic() && r.holomorphic(),
            E::Sel(..) => false,
            _ => true,
        }
    }
    pub fn compile(&self) -> Vec<Op> {
        let mut v = Vec::with_capacity(self.size());
        self.emit(&mut v);
        assert!(self.depth() <= 30, "Ausdruck zu tief: {self}");
        v
    }
    fn depth(&self) -> usize {
        match self {
            E::Un(_, a) => a.depth(),
            E::Bin(_, l, r) => l.depth().max(r.depth() + 1),
            E::Sel(c, a, b) => c.depth().max(a.depth() + 1).max(b.depth() + 2),
            _ => 1,
        }
    }
    fn emit(&self, out: &mut Vec<Op>) {
        match self {
            E::Z => out.push(Op::Z),
            E::W => out.push(Op::W),
            E::V => out.push(Op::V),
            E::C => out.push(Op::C),
            E::Pix => out.push(Op::Pix),
            E::N => out.push(Op::N),
            E::K(c) => out.push(Op::K(*c)),
            E::Un(u, a) => {
                a.emit(out);
                out.push(Op::Un(*u));
            }
            E::Bin(b, l, r) => {
                l.emit(out);
                r.emit(out);
                out.push(Op::Bin(*b));
            }
            E::Sel(c, a, b) => {
                c.emit(out);
                a.emit(out);
                b.emit(out);
                out.push(Op::Sel);
            }
        }
    }
}

impl fmt::Display for E {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            E::Z => "z".into(),
            E::W => "w".into(),
            E::V => "v".into(),
            E::C => "c".into(),
            E::Pix => "p".into(),
            E::N => "n".into(),
            E::K(c) => fcx(*c),
            E::Un(u, a) => {
                let a0 = a.to_string();
                match u {
                    U::Neg => format!("-{}", a.p(3)),
                    U::Conj => format!("conj({a0})"),
                    U::Sqr => format!("{}^2", a.p(5)),
                    U::Cube => format!("{}^3", a.p(5)),
                    U::PowI(n) => format!("{}^{n}", a.p(5)),
                    U::PowR(r) => format!("{}^{}", a.p(5), fnum(*r)),
                    U::Recip => format!("1/{}", a.p(5)),
                    U::Exp => format!("exp({a0})"),
                    U::Ln => format!("ln({a0})"),
                    U::Sin => format!("sin({a0})"),
                    U::Cos => format!("cos({a0})"),
                    U::Sinh => format!("sinh({a0})"),
                    U::Cosh => format!("cosh({a0})"),
                    U::Tan => format!("tan({a0})"),
                    U::Tanh => format!("tanh({a0})"),
                    U::Sqrt => format!("sqrt({a0})"),
                    U::Gamma => format!("Gamma({a0})"),
                    U::AbsRe => format!("absre({a0})"),
                    U::AbsIm => format!("absim({a0})"),
                    U::AbsBoth => format!("absb({a0})"),
                    U::Swap => format!("swap({a0})"),
                    U::Re => format!("re({a0})"),
                    U::Im => format!("im({a0})"),
                    U::Mag => format!("|{a0}|"),
                    U::Norm => format!("|{a0}|^2"),
                    U::MulI => format!("i*{}", a.p(3)),
                    U::SoftAbs(e) => format!("sabs[{}]({a0})", fnum(*e)),
                    U::Round => format!("round({a0})"),
                }
            }
            E::Bin(b, l, r) => match b {
                B::Add => {
                    let rs = r.to_string();
                    if let Some(st) = rs.strip_prefix('-') { format!("{} - {}", l, st) } else { format!("{} + {}", l, rs) }
                }
                B::Sub => format!("{} - {}", l, r.p(2)),
                B::Mul => format!("{}*{}", l.p(2), r.p(3)),
                B::Div => format!("{}/{}", l.p(2), r.p(3)),
                B::MulS(s) => format!("mul[u²={}]({}, {})", fnum(-s), l, r),
                B::Make => format!("[{} ; {}]", l, r),
                B::Pow => format!("{}^{}", l.p(5), r.p(5)),
            },
            E::Sel(cn, a, b) => format!("({cn} > 0 ? {a} : {b})"),
        };
        f.write_str(&s)
    }
}

// ---------- Auswertung ---------------------------------------------------------------------------

/// Umgebung einer Auswertung.
#[derive(Clone, Copy)]
pub struct Env<T> {
    pub z: T,
    pub w: T,
    pub v: T,
    pub c: T,
    pub pix: T,
    pub n: f64,
}

pub const STACK: usize = 32;

#[inline]
fn sgn(x: f64) -> f64 {
    if x < 0.0 { -1.0 } else { 1.0 }
}

#[inline(always)]
pub fn un_eval<T: Num>(u: U, a: T) -> T {
    let z = a.v();
    let d = T::DERIV;
    match u {
        U::Neg => a.neg(),
        U::Conj => a.lin(z.conj(), [1.0, 0.0, 0.0, -1.0]),
        U::Sqr => a.hol(z.sqr(), z.scale(2.0), cx(2.0, 0.0), ZERO),
        U::Cube => {
            let z2 = z.sqr();
            a.hol(z2 * z, z2.scale(3.0), z.scale(6.0), cx(6.0, 0.0))
        }
        U::PowI(n) => {
            let f = z.powi(n);
            if !d {
                return a.hol(f, ZERO, ZERO, ZERO);
            }
            let nf = n as f64;
            let pw = |e: i32, k: f64| if k == 0.0 { ZERO } else { z.powi(e).scale(k) };
            a.hol(f, pw(n - 1, nf), pw(n - 2, nf * (nf - 1.0)), pw(n - 3, nf * (nf - 1.0) * (nf - 2.0)))
        }
        U::Recip => {
            let r = z.recip();
            if !d {
                return a.hol(r, ZERO, ZERO, ZERO);
            }
            let r2 = r * r;
            a.hol(r, -r2, (r2 * r).scale(2.0), (r2 * r2).scale(-6.0))
        }
        U::Exp => {
            let e = z.exp();
            a.hol(e, e, e, e)
        }
        U::Ln => {
            let l = z.ln();
            if !d {
                return a.hol(l, ZERO, ZERO, ZERO);
            }
            let r = z.recip();
            a.hol(l, r, -(r * r), (r * r * r).scale(2.0))
        }
        U::Sin => {
            let s = z.sin();
            if !d {
                return a.hol(s, ZERO, ZERO, ZERO);
            }
            let c = z.cos();
            a.hol(s, c, -s, -c)
        }
        U::Cos => {
            let c = z.cos();
            if !d {
                return a.hol(c, ZERO, ZERO, ZERO);
            }
            let s = z.sin();
            a.hol(c, -s, -c, s)
        }
        U::Sinh => {
            let s = z.sinh();
            if !d {
                return a.hol(s, ZERO, ZERO, ZERO);
            }
            let c = z.cosh();
            a.hol(s, c, s, c)
        }
        U::Cosh => {
            let c = z.cosh();
            if !d {
                return a.hol(c, ZERO, ZERO, ZERO);
            }
            let s = z.sinh();
            a.hol(c, s, c, s)
        }
        U::Tan => {
            let t = z.tan();
            let s = ONE + t * t;
            a.hol(t, s, (t * s).scale(2.0), s * (cx(2.0, 0.0) + (t * t).scale(6.0)))
        }
        U::Tanh => {
            let t = z.tanh();
            let s = ONE - t * t;
            a.hol(t, s, (t * s).scale(-2.0), s * ((t * t).scale(6.0) - cx(2.0, 0.0)))
        }
        U::Sqrt => un_eval(U::PowR(0.5), a),
        U::PowR(r) => {
            if z.re == 0.0 && z.im == 0.0 {
                return a.hol(ZERO, ZERO, ZERO, ZERO);
            }
            let wv = z.powf(r);
            if !d {
                return a.hol(wv, ZERO, ZERO, ZERO);
            }
            let iz = z.recip();
            let d1 = wv * iz.scale(r);
            let d2 = d1 * iz.scale(r - 1.0);
            let d3 = d2 * iz.scale(r - 2.0);
            a.hol(wv, d1, d2, d3)
        }
        U::Gamma => {
            let g = crate::cx::gamma(z);
            if !d {
                return a.hol(g, ZERO, ZERO, ZERO);
            }
            let h = 1e-4 * z.abs().max(1.0);
            let gp = crate::cx::gamma(z + cx(h, 0.0));
            let gm = crate::cx::gamma(z - cx(h, 0.0));
            let d1 = (gp - gm).scale(0.5 / h);
            let d2 = (gp - g.scale(2.0) + gm).scale(1.0 / (h * h));
            a.hol(g, d1, d2, ZERO)
        }
        U::AbsRe => a.lin(cx(z.re.abs(), z.im), [sgn(z.re), 0.0, 0.0, 1.0]),
        U::AbsIm => a.lin(cx(z.re, z.im.abs()), [1.0, 0.0, 0.0, sgn(z.im)]),
        U::AbsBoth => a.lin(cx(z.re.abs(), z.im.abs()), [sgn(z.re), 0.0, 0.0, sgn(z.im)]),
        U::Swap => a.lin(cx(z.im, z.re), [0.0, 1.0, 1.0, 0.0]),
        U::Re => a.lin(cx(z.re, 0.0), [1.0, 0.0, 0.0, 0.0]),
        U::Im => a.lin(cx(z.im, 0.0), [0.0, 1.0, 0.0, 0.0]),
        U::Mag => {
            let r = z.abs();
            a.lin(cx(r, 0.0), if r > 0.0 { [z.re / r, z.im / r, 0.0, 0.0] } else { [0.0; 4] })
        }
        U::Norm => a.lin(cx(z.norm(), 0.0), [2.0 * z.re, 2.0 * z.im, 0.0, 0.0]),
        U::MulI => a.hol(z.mul_i(), I, ZERO, ZERO),
        U::SoftAbs(e) => {
            let e2 = e * e;
            let sx = (z.re * z.re + e2).sqrt();
            let sy = (z.im * z.im + e2).sqrt();
            let out = cx(z.re * z.re / sx, z.im * z.im / sy);
            let dx = z.re * (z.re * z.re + 2.0 * e2) / (sx * sx * sx);
            let dy = z.im * (z.im * z.im + 2.0 * e2) / (sy * sy * sy);
            a.lin(out, [dx, 0.0, 0.0, dy])
        }
        U::Round => a.lin(cx(z.re.round(), z.im.round()), [0.0; 4]),
    }
}

#[inline(always)]
pub fn bin_eval<T: Num>(b: B, l: T, r: T) -> T {
    match b {
        B::Add => l.add(r),
        B::Sub => l.sub(r),
        B::Mul => l.mul(r),
        B::Div => l.div(r),
        B::MulS(s) => l.muls(r, s),
        B::Make => l.make(r),
        B::Pow => {
            let lz = l.v();
            if lz.re == 0.0 && lz.im == 0.0 {
                return T::k(ZERO);
            }
            un_eval(U::Exp, un_eval(U::Ln, l).mul(r))
        }
    }
}

/// Wertet ein kompiliertes Programm aus.
#[inline]
pub fn eval<T: Num>(ops: &[Op], e: &Env<T>, st: &mut [T; STACK]) -> T {
    let mut sp = 0usize;
    for op in ops {
        match *op {
            Op::Z => {
                st[sp] = e.z;
                sp += 1;
            }
            Op::W => {
                st[sp] = e.w;
                sp += 1;
            }
            Op::V => {
                st[sp] = e.v;
                sp += 1;
            }
            Op::C => {
                st[sp] = e.c;
                sp += 1;
            }
            Op::Pix => {
                st[sp] = e.pix;
                sp += 1;
            }
            Op::N => {
                st[sp] = T::k(cx(e.n, 0.0));
                sp += 1;
            }
            Op::K(c) => {
                st[sp] = T::k(c);
                sp += 1;
            }
            Op::Un(u) => {
                st[sp - 1] = un_eval(u, st[sp - 1]);
            }
            Op::Bin(b) => {
                let r = st[sp - 1];
                let l = st[sp - 2];
                st[sp - 2] = bin_eval(b, l, r);
                sp -= 1;
            }
            Op::Sel => {
                let b = st[sp - 1];
                let a = st[sp - 2];
                let cnd = st[sp - 3];
                st[sp - 3] = if cnd.v().re > 0.0 { a } else { b };
                sp -= 2;
            }
        }
    }
    st[0]
}

// ---------- Zufall und Mutation ------------------------------------------------------------------

/// SplitMix64 (deterministisch).
#[derive(Clone, Debug)]
pub struct Rng(pub u64);
impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn f(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
    pub fn pick(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
    pub fn normal(&mut self) -> f64 {
        let u1 = self.f().max(1e-12);
        let u2 = self.f();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Mutiert einen zufälligen Knoten (für die Evolution).
pub fn mutate(e: &E, rng: &mut Rng) -> E {
    let n = e.size();
    let target = rng.pick(n);
    let mut idx = 0usize;
    mutate_at(e, target, &mut idx, rng)
}

fn mutate_at(e: &E, target: usize, idx: &mut usize, rng: &mut Rng) -> E {
    let me = *idx;
    *idx += 1;
    if me == target {
        return mutate_node(e, rng);
    }
    match e {
        E::Un(u, a) => un(*u, mutate_at(a, target, idx, rng)),
        E::Bin(b, l, r) => {
            let l2 = mutate_at(l, target, idx, rng);
            let r2 = mutate_at(r, target, idx, rng);
            bin(*b, l2, r2)
        }
        E::Sel(cn, a, b) => {
            let c2 = mutate_at(cn, target, idx, rng);
            let a2 = mutate_at(a, target, idx, rng);
            let b2 = mutate_at(b, target, idx, rng);
            sel(c2, a2, b2)
        }
        o => o.clone(),
    }
}

fn mutate_node(e: &E, rng: &mut Rng) -> E {
    match e {
        E::K(c) => {
            let f = 1.0 + 0.35 * rng.normal();
            let k2 = cx(round3(c.re * f + 0.1 * rng.normal()), round3(c.im * f + if rng.f() < 0.3 { 0.1 * rng.normal() } else { 0.0 }));
            E::K(k2)
        }
        E::Un(u, a) => {
            let alt: &[U] = match u {
                U::Sqr => &[U::Cube, U::AbsBoth, U::Conj],
                U::Cube => &[U::Sqr, U::PowI(4)],
                U::AbsBoth | U::AbsRe | U::AbsIm | U::Conj => &[U::AbsBoth, U::AbsRe, U::AbsIm, U::Conj, U::Swap],
                U::Sin | U::Cos | U::Sinh | U::Cosh => &[U::Sin, U::Cos, U::Sinh, U::Cosh],
                U::SoftAbs(_) => &[U::SoftAbs(rng.range(0.02, 0.6)), U::AbsBoth],
                _ => &[U::Conj, U::AbsBoth],
            };
            let nu = alt[rng.pick(alt.len())];
            if rng.f() < 0.25 { un(nu, e.clone()) } else { un(nu, (**a).clone()) }
        }
        E::Bin(b, l, r) => {
            let r0 = rng.f();
            if r0 < 0.3 {
                let nb = match b {
                    B::Add => B::Sub,
                    B::Sub => B::Add,
                    o => *o,
                };
                bin(nb, (**l).clone(), (**r).clone())
            } else if r0 < 0.6 {
                // Term hinzufügen
                let t = small_term(rng);
                e.clone() + t
            } else {
                // Drehung davor
                cis_deg(round3(rng.range(-60.0, 60.0))) * e.clone()
            }
        }
        _ => {
            let opts = rng.pick(5);
            match opts {
                0 => conj(e.clone()),
                1 => absb(e.clone()),
                2 => absre(e.clone()),
                3 => e.clone() + small_term(rng),
                _ => cis_deg(round3(rng.range(-90.0, 90.0))) * e.clone(),
            }
        }
    }
}

fn small_term(rng: &mut Rng) -> E {
    let kk = k(round3(rng.range(-0.6, 0.6)), round3(if rng.f() < 0.5 { 0.0 } else { rng.range(-0.6, 0.6) }));
    match rng.pick(6) {
        0 => kk * conj(z()),
        1 => kk * w(),
        2 => kk * z(),
        3 => kk * conj(sqr(z())),
        4 => kk * absb(z()),
        _ => kk * cube(z()),
    }
}
