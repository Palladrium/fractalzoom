//! Komplexe Festkomma-Zahlen [`CFixed`] und ihre Funktionen (P4, WP1).
//!
//! Die Funktionen hängen am Arbeitsbereich [`Elem`] (Zielpräzision F, intern ein Schutz-Limb).
//! Hauptzweige wie in `docs/spec/formeln.md`: `Log z = ln|z| + i·Arg z` mit Arg ∈ (−π, π]
//! (Schnitt auf der negativen reellen Achse, dort Arg = +π), `√z = exp(½·Log z)` mit Re ≥ 0,
//! `z^e = exp(e·Log z)` und `0^e = 0` (wie Glynn).
//!
//! Herleitung: `docs/herleitung/elementarfunktionen.md` §6.

use crate::elem::{Elem, mag_exp, scale2, schedule, set_f64};
use crate::fixed::Fixed;
use crate::floatexp::Real;

/// Komplexe Festkomma-Zahl (beide Teile mit derselben Nachkommazahl).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CFixed {
    pub re: Fixed,
    pub im: Fixed,
}

impl CFixed {
    pub fn new(re: Fixed, im: Fixed) -> CFixed {
        assert_eq!(re.frac(), im.frac(), "CFixed: verschiedene Präzisionen");
        CFixed { re, im }
    }

    pub fn zero(frac: usize) -> CFixed {
        CFixed { re: Fixed::zero(frac), im: Fixed::zero(frac) }
    }

    /// Exakt aus zwei f64 (Bits unter 2^(−64F) abgeschnitten).
    pub fn from_f64(re: f64, im: f64, frac: usize) -> CFixed {
        CFixed { re: Fixed::from_f64(re, frac), im: Fixed::from_f64(im, frac) }
    }

    pub fn to_f64(&self) -> (f64, f64) {
        (self.re.to_f64(), self.im.to_f64())
    }

    pub fn frac(&self) -> usize {
        self.re.frac()
    }

    pub fn is_zero(&self) -> bool {
        self.re.is_zero() && self.im.is_zero()
    }

    /// Gleicher Wert mit anderer Nachkommazahl (verlängert exakt, kürzt durch Abschneiden).
    pub fn with_frac(&self, frac: usize) -> CFixed {
        CFixed { re: self.re.with_frac(frac), im: self.im.with_frac(frac) }
    }

    pub fn add(&self, o: &CFixed) -> CFixed {
        CFixed { re: self.re.add(&o.re), im: self.im.add(&o.im) }
    }

    pub fn sub(&self, o: &CFixed) -> CFixed {
        CFixed { re: self.re.sub(&o.re), im: self.im.sub(&o.im) }
    }

    pub fn neg(&self) -> CFixed {
        let mut r = self.clone();
        r.re.negate();
        r.im.negate();
        r
    }

    pub fn conj(&self) -> CFixed {
        let mut r = self.clone();
        r.im.negate();
        r
    }

    /// `self ·= k` (kleine Ganzzahl, exakt).
    pub fn mul_small(&mut self, k: u64) {
        self.re.mul_small(k);
        self.im.mul_small(k);
    }

    /// `self ·= 2^s` (exakt bzw. abgeschnitten); `false` bei Überlauf.
    pub fn scale2(&mut self, s: i64) -> bool {
        scale2(&mut self.re, s) && scale2(&mut self.im, s)
    }
}

/// Paar aus Arbeitspuffern.
type P = (Fixed, Fixed);

/// Gemeinsamer Exponent `s` mit max(|re|, |im|) ∈ [2^(s−1), 2^s) (z ≠ 0).
fn cexp2(re: &Fixed, im: &Fixed) -> i64 {
    let a = if re.is_zero() { i64::MIN } else { mag_exp(re) };
    let b = if im.is_zero() { i64::MIN } else { mag_exp(im) };
    a.max(b)
}

impl Elem {
    fn cload(&mut self, z: &CFixed) -> P {
        let w = self.wp();
        (self.take_load(w, &z.re), self.take_load(w, &z.im))
    }

    fn cfinish(&mut self, p: P) -> CFixed {
        CFixed { re: self.finish(p.0), im: self.finish(p.1) }
    }

    fn cgive(&mut self, p: P) {
        self.give(p.0);
        self.give(p.1);
    }

    /// `(a + ib)(c + id)` mit drei Produkten: k1 = c(a+b), k2 = a(d−c), k3 = b(c+d).
    pub(crate) fn cmul_w(&mut self, a: (&Fixed, &Fixed), b: (&Fixed, &Fixed)) -> P {
        let w = a.0.frac();
        let mut t = self.take(w);
        let mut k1 = self.take(w);
        let mut k2 = self.take(w);
        let mut k3 = self.take(w);
        t.set_add(a.0, a.1);
        self.mulf(&mut k1, b.0, &t);
        t.set_sub(b.1, b.0);
        self.mulf(&mut k2, a.0, &t);
        t.set_add(b.0, b.1);
        self.mulf(&mut k3, a.1, &t);
        let mut re = self.take(w);
        re.set_sub(&k1, &k3);
        k1.add_assign(&k2);
        self.give(t);
        self.give(k2);
        self.give(k3);
        (re, k1)
    }

    /// `(a + ib)²` mit zwei Produkten.
    pub(crate) fn csqr_w(&mut self, a: (&Fixed, &Fixed)) -> P {
        let w = a.0.frac();
        let mut s = self.take(w);
        let mut d = self.take(w);
        s.set_add(a.0, a.1);
        d.set_sub(a.0, a.1);
        let mut re = self.take(w);
        self.mulf(&mut re, &s, &d);
        let mut im = self.take(w);
        self.mulf(&mut im, a.0, a.1);
        im.shl1();
        self.give(s);
        self.give(d);
        (re, im)
    }

    /// `|z|²` bei der Präzision von z.
    fn cnorm_w(&mut self, re: &Fixed, im: &Fixed) -> Fixed {
        let w = re.frac();
        let mut a = self.take(w);
        let mut b = self.take(w);
        self.sqrf(&mut a, re);
        self.sqrf(&mut b, im);
        a.add_assign(&b);
        self.give(b);
        a
    }

    /// `a/b` (b ≠ 0) mit Normierung beider Operanden (volle relative Genauigkeit).
    pub(crate) fn cdiv_w(&mut self, a: (&Fixed, &Fixed), b: (&Fixed, &Fixed)) -> Option<P> {
        let w = a.0.frac();
        if b.0.is_zero() && b.1.is_zero() {
            return None;
        }
        if a.0.is_zero() && a.1.is_zero() {
            return Some((self.take(w), self.take(w)));
        }
        let sa = cexp2(a.0, a.1);
        let sb = cexp2(b.0, b.1);
        let mut ar = self.take_load(w, a.0);
        let mut ai = self.take_load(w, a.1);
        let mut br = self.take_load(w, b.0);
        let mut bi = self.take_load(w, b.1);
        scale2(&mut ar, -sa);
        scale2(&mut ai, -sa);
        scale2(&mut br, -sb);
        scale2(&mut bi, -sb);
        let n = self.cnorm_w(&br, &bi);
        let ni = self.recip_w(&n).expect("|b| > 0");
        self.give(n);
        bi.negate();
        let (nr, nim) = self.cmul_w((&ar, &ai), (&br, &bi));
        let mut qr = self.take(w);
        let mut qi = self.take(w);
        self.mulf(&mut qr, &nr, &ni);
        self.mulf(&mut qi, &nim, &ni);
        for v in [ar, ai, br, bi, ni, nr, nim] {
            self.give(v);
        }
        if !(scale2(&mut qr, sa - sb) && scale2(&mut qi, sa - sb)) {
            self.give(qr);
            self.give(qi);
            return None;
        }
        Some((qr, qi))
    }

    /// Hauptwert `√z` (Re ≥ 0; auf der negativen reellen Achse +i·√|z|).
    pub(crate) fn csqrt_w(&mut self, re: &Fixed, im: &Fixed) -> P {
        let w = re.frac();
        if re.is_zero() && im.is_zero() {
            return (self.take(w), self.take(w));
        }
        let mut s = cexp2(re, im);
        if s.rem_euclid(2) == 1 {
            s += 1;
        }
        let mut x = self.take_load(w, re);
        let mut y = self.take_load(w, im);
        scale2(&mut x, -s);
        scale2(&mut y, -s);
        let n = self.cnorm_w(&x, &y);
        let r = self.sqrt_w(&n).expect("|z|² ≥ 0");
        self.give(n);
        // a = (r + |x|)/2 > 0, t = √a, 1/t = rsqrt(a)
        let mut a = self.take(w);
        let mut ax = self.take_load(w, &x);
        ax.neg = false;
        a.set_add(&r, &ax);
        scale2(&mut a, -1);
        let ri = self.rsqrt_w(&a).expect("a > 0");
        let mut t = self.take(w);
        self.mulf(&mut t, &a, &ri);
        let mut u = self.take(w);
        self.mulf(&mut u, &y, &ri);
        scale2(&mut u, -1); // y/(2t)
        let (mut or, mut oi) = if !x.neg {
            (t, u)
        } else {
            u.neg = false;
            t.neg = y.neg && !t.is_zero();
            (u, t)
        };
        for v in [x, y, r, a, ax, ri] {
            self.give(v);
        }
        scale2(&mut or, s / 2);
        scale2(&mut oi, s / 2);
        (or, oi)
    }

    /// `e^z = (re + i·im)·2^k`.
    pub(crate) fn cexp_parts_w(&mut self, re: &Fixed, im: &Fixed) -> Option<(P, i64)> {
        let w = re.frac();
        let (m, k) = self.exp_w(re)?;
        let Some((s, c)) = self.sincos_w(im) else {
            self.give(m);
            return None;
        };
        let mut a = self.take(w);
        let mut b = self.take(w);
        self.mulf(&mut a, &m, &c);
        self.mulf(&mut b, &m, &s);
        self.give(m);
        self.give(s);
        self.give(c);
        Some(((a, b), k))
    }

    pub(crate) fn cexp_w(&mut self, re: &Fixed, im: &Fixed) -> Option<P> {
        let ((mut a, mut b), k) = self.cexp_parts_w(re, im)?;
        if !(scale2(&mut a, k) && scale2(&mut b, k)) {
            self.give(a);
            self.give(b);
            return None;
        }
        Some((a, b))
    }

    /// Hauptwert `Log z` (z ≠ 0).
    pub(crate) fn clog_w(&mut self, re: &Fixed, im: &Fixed) -> Option<P> {
        let w = re.frac();
        if re.is_zero() && im.is_zero() {
            return None;
        }
        let s = cexp2(re, im);
        let mut x = self.take_load(w, re);
        let mut y = self.take_load(w, im);
        scale2(&mut x, -s);
        scale2(&mut y, -s);
        let n = self.cnorm_w(&x, &y);
        let mut l = self.ln_w(&n).expect("|z|² > 0");
        self.give(n);
        scale2(&mut l, -1);
        if s != 0 {
            let mut t = self.take(w + 1);
            self.load_ln2(&mut t);
            t.mul_small(s.unsigned_abs());
            t.neg = s < 0;
            let tw = self.take_load(w, &t);
            l.add_assign(&tw);
            self.give(t);
            self.give(tw);
        }
        let arg = self.atan2_w(&y, &x);
        self.give(x);
        self.give(y);
        Some((l, arg))
    }

    /// `(sin z, cos z)`.
    pub(crate) fn csin_cos_w(&mut self, re: &Fixed, im: &Fixed) -> Option<(P, P)> {
        let w = re.frac();
        let (s, c) = self.sincos_w(re)?;
        let Some((sh, ch)) = self.sinh_cosh_w(im) else {
            self.give(s);
            self.give(c);
            return None;
        };
        let mut v: [Fixed; 4] = std::array::from_fn(|_| Fixed::default());
        for x in v.iter_mut() {
            *x = self.take(w);
        }
        let [a, b, cc, d] = &mut v;
        self.mulf(a, &s, &ch); // Re sin = sin x cosh y
        self.mulf(b, &c, &sh); // Im sin = cos x sinh y
        self.mulf(cc, &c, &ch); // Re cos = cos x cosh y
        self.mulf(d, &s, &sh); // Im cos = −sin x sinh y
        d.negate();
        for x in [s, c, sh, ch] {
            self.give(x);
        }
        let [a, b, cc, d] = v;
        Some(((a, b), (cc, d)))
    }

    /// `(sinh z, cosh z)`.
    pub(crate) fn csinh_cosh_w(&mut self, re: &Fixed, im: &Fixed) -> Option<(P, P)> {
        let w = re.frac();
        let (sh, ch) = self.sinh_cosh_w(re)?;
        let Some((s, c)) = self.sincos_w(im) else {
            self.give(sh);
            self.give(ch);
            return None;
        };
        let mut v: [Fixed; 4] = std::array::from_fn(|_| Fixed::default());
        for x in v.iter_mut() {
            *x = self.take(w);
        }
        let [a, b, cc, d] = &mut v;
        self.mulf(a, &sh, &c); // Re sinh = sinh x cos y
        self.mulf(b, &ch, &s); // Im sinh = cosh x sin y
        self.mulf(cc, &ch, &c); // Re cosh = cosh x cos y
        self.mulf(d, &sh, &s); // Im cosh = sinh x sin y
        for x in [s, c, sh, ch] {
            self.give(x);
        }
        let [a, b, cc, d] = v;
        Some(((a, b), (cc, d)))
    }

    // -- öffentliche Schnittstelle --------------------------------------------

    /// `a·b` (drei kurze Produkte, bei Zielpräzision F).
    pub fn cmul(&mut self, a: &CFixed, b: &CFixed) -> CFixed {
        let f = self.frac();
        let (ar, ai) = (self.take_load(f, &a.re), self.take_load(f, &a.im));
        let (br, bi) = (self.take_load(f, &b.re), self.take_load(f, &b.im));
        let (re, im) = self.cmul_w((&ar, &ai), (&br, &bi));
        for v in [ar, ai, br, bi] {
            self.give(v);
        }
        self.cfinish((re, im))
    }

    /// `a²` (zwei kurze Produkte).
    pub fn csqr(&mut self, a: &CFixed) -> CFixed {
        let f = self.frac();
        let (ar, ai) = (self.take_load(f, &a.re), self.take_load(f, &a.im));
        let p = self.csqr_w((&ar, &ai));
        self.give(ar);
        self.give(ai);
        self.cfinish(p)
    }

    /// `|a|²`.
    pub fn cnorm(&mut self, a: &CFixed) -> Fixed {
        let p = self.cload(a);
        let n = self.cnorm_w(&p.0, &p.1);
        self.cgive(p);
        self.finish(n)
    }

    /// `a/b`; `None` für b = 0 oder Überlauf.
    pub fn cdiv(&mut self, a: &CFixed, b: &CFixed) -> Option<CFixed> {
        let pa = self.cload(a);
        let pb = self.cload(b);
        let r = self.cdiv_w((&pa.0, &pa.1), (&pb.0, &pb.1));
        self.cgive(pa);
        self.cgive(pb);
        r.map(|p| self.cfinish(p))
    }

    /// `1/b`; `None` für b = 0 oder Überlauf.
    pub fn crecip(&mut self, b: &CFixed) -> Option<CFixed> {
        let w = self.wp();
        let mut one = self.take(w);
        one.mag[w] = 1;
        let zero = self.take(w);
        let pb = self.cload(b);
        let r = self.cdiv_w((&one, &zero), (&pb.0, &pb.1));
        self.give(one);
        self.give(zero);
        self.cgive(pb);
        r.map(|p| self.cfinish(p))
    }

    /// Hauptwert `√z`.
    pub fn csqrt(&mut self, z: &CFixed) -> CFixed {
        let p = self.cload(z);
        let r = self.csqrt_w(&p.0, &p.1);
        self.cgive(p);
        self.cfinish(r)
    }

    /// `e^z`; `None` bei Überlauf (Re z > ≈ 44).
    pub fn cexp(&mut self, z: &CFixed) -> Option<CFixed> {
        let p = self.cload(z);
        let r = self.cexp_w(&p.0, &p.1);
        self.cgive(p);
        r.map(|p| self.cfinish(p))
    }

    /// `e^z = m·2^k` (m komplex, |m| ∈ [0,7; 1,42]); für große Re z ohne Überlauf.
    pub fn cexp_parts(&mut self, z: &CFixed) -> Option<(CFixed, i64)> {
        let p = self.cload(z);
        let r = self.cexp_parts_w(&p.0, &p.1);
        self.cgive(p);
        r.map(|(p, k)| (self.cfinish(p), k))
    }

    /// Hauptwert `Log z`; `None` für z = 0.
    pub fn clog(&mut self, z: &CFixed) -> Option<CFixed> {
        let p = self.cload(z);
        let r = self.clog_w(&p.0, &p.1);
        self.cgive(p);
        r.map(|p| self.cfinish(p))
    }

    /// `(sin z, cos z)`; `None` bei Überlauf (|Im z| > ≈ 43).
    pub fn csin_cos(&mut self, z: &CFixed) -> Option<(CFixed, CFixed)> {
        let p = self.cload(z);
        let r = self.csin_cos_w(&p.0, &p.1);
        self.cgive(p);
        r.map(|(s, c)| (self.cfinish(s), self.cfinish(c)))
    }

    /// `sin z`.
    pub fn csin(&mut self, z: &CFixed) -> Option<CFixed> {
        self.csin_cos(z).map(|v| v.0)
    }

    /// `cos z`.
    pub fn ccos(&mut self, z: &CFixed) -> Option<CFixed> {
        self.csin_cos(z).map(|v| v.1)
    }

    /// `(sinh z, cosh z)`; `None` bei Überlauf (|Re z| > ≈ 43).
    pub fn csinh_cosh(&mut self, z: &CFixed) -> Option<(CFixed, CFixed)> {
        let p = self.cload(z);
        let r = self.csinh_cosh_w(&p.0, &p.1);
        self.cgive(p);
        r.map(|(s, c)| (self.cfinish(s), self.cfinish(c)))
    }

    /// `z^e = exp(e·Log z)` mit reellem e (Hauptzweig), `0^e = 0`; `None` bei Überlauf.
    pub fn cpow_real(&mut self, z: &CFixed, e: &Fixed) -> Option<CFixed> {
        let w = self.wp();
        if z.is_zero() {
            return Some(CFixed::zero(self.frac()));
        }
        let p = self.cload(z);
        let lg = self.clog_w(&p.0, &p.1);
        self.cgive(p);
        let (lr, li) = lg?;
        let ew = self.take_load(w, e);
        let mut a = self.take(w);
        let mut b = self.take(w);
        self.mulf(&mut a, &lr, &ew);
        self.mulf(&mut b, &li, &ew);
        for v in [lr, li, ew] {
            self.give(v);
        }
        let r = self.cexp_w(&a, &b);
        self.give(a);
        self.give(b);
        r.map(|p| self.cfinish(p))
    }

    /// `z^e` für ein f64-Exponenten; e = 1,5 über `z·√z` (gleicher Hauptzweig, ≈ 4× billiger).
    pub fn cpow_f64(&mut self, z: &CFixed, e: f64) -> Option<CFixed> {
        if e == 1.5 {
            let s = self.csqrt(z);
            return Some(self.cmul(z, &s));
        }
        let ef = Fixed::from_f64(e, self.wp());
        self.cpow_real(z, &ef)
    }

    /// `z^u = exp(u·Log z)` mit komplexem u (Hauptzweig), `0^u = 0`.
    pub fn cpow(&mut self, z: &CFixed, u: &CFixed) -> Option<CFixed> {
        if z.is_zero() {
            return Some(CFixed::zero(self.frac()));
        }
        let p = self.cload(z);
        let lg = self.clog_w(&p.0, &p.1);
        self.cgive(p);
        let (lr, li) = lg?;
        let pu = self.cload(u);
        let (a, b) = self.cmul_w((&pu.0, &pu.1), (&lr, &li));
        self.cgive(pu);
        self.give(lr);
        self.give(li);
        let r = self.cexp_w(&a, &b);
        self.give(a);
        self.give(b);
        r.map(|p| self.cfinish(p))
    }

    /// Einfache Nullstelle des Polynoms `Σ coeffs[k]·z^k` (komplexe Koeffizienten, beliebige
    /// Präzision; sie werden auf F + 1 Limbs gebracht) per Newton mit Präzisionsverdopplung
    /// ab einem f64-Startwert (z. B. aus [`poly_roots_f64`]).
    ///
    /// `None`, wenn die Ableitung verschwindet oder Newton nicht auf 2^(−64F+32) konvergiert
    /// (mehrfache Nullstelle, schlechter Startwert). Beträge aller Zwischenwerte müssen unter
    /// 2^63 bleiben.
    pub fn poly_root(&mut self, coeffs: &[CFixed], start: (f64, f64)) -> Option<CFixed> {
        let w = self.wp();
        let d = coeffs.len().checked_sub(1)?;
        if d == 0 {
            return None;
        }
        let sched = schedule(w, 44.0);
        let mut zr = self.take(sched[0]);
        let mut zi = self.take(sched[0]);
        set_f64(&mut zr, start.0);
        set_f64(&mut zi, start.1);
        let extra = 3;
        let mut ok = false;
        for (it, f) in sched.iter().copied().chain(std::iter::repeat_n(w, extra)).enumerate() {
            let a = self.take_load(f, &zr);
            let b = self.take_load(f, &zi);
            self.give(zr);
            self.give(zi);
            (zr, zi) = (a, b);
            // Horner für p und p'
            let mut pr = self.take_load(f, &coeffs[d].re);
            let mut pi = self.take_load(f, &coeffs[d].im);
            let mut dr = self.take(f);
            let mut di = self.take(f);
            for k in (0..d).rev() {
                let (tr, ti) = self.cmul_w((&dr, &di), (&zr, &zi));
                dr.set_add(&tr, &pr);
                di.set_add(&ti, &pi);
                self.give(tr);
                self.give(ti);
                let (tr, ti) = self.cmul_w((&pr, &pi), (&zr, &zi));
                let cr = self.take_load(f, &coeffs[k].re);
                let ci = self.take_load(f, &coeffs[k].im);
                pr.set_add(&tr, &cr);
                pi.set_add(&ti, &ci);
                for v in [tr, ti, cr, ci] {
                    self.give(v);
                }
            }
            let q = self.cdiv_w((&pr, &pi), (&dr, &di));
            for v in [pr, pi, dr, di] {
                self.give(v);
            }
            let Some((qr, qi)) = q else {
                self.give(zr);
                self.give(zi);
                return None;
            };
            zr.sub_assign(&qr);
            zi.sub_assign(&qi);
            let step_bits = qr.to_floatexp().log2_abs().max(qi.to_floatexp().log2_abs());
            self.give(qr);
            self.give(qi);
            if it >= sched.len() - 1 && step_bits < -(64.0 * self.frac() as f64) + 32.0 {
                ok = true;
                if it >= sched.len() {
                    break;
                }
            }
        }
        if !ok {
            self.give(zr);
            self.give(zi);
            return None;
        }
        Some(self.cfinish((zr, zi)))
    }
}

/// Alle Nullstellen von `Σ coeffs[k]·z^k` in f64 (Weierstraß/Durand–Kerner, danach je zwei
/// Newton-Schritte). Startwerte für [`Elem::poly_root`].
pub fn poly_roots_f64(coeffs: &[(f64, f64)]) -> Vec<(f64, f64)> {
    #[derive(Clone, Copy)]
    struct C(f64, f64);
    let mul = |a: C, b: C| C(a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
    let div = |a: C, b: C| {
        let n = b.0 * b.0 + b.1 * b.1;
        C((a.0 * b.0 + a.1 * b.1) / n, (a.1 * b.0 - a.0 * b.1) / n)
    };
    let mut d = coeffs.len().saturating_sub(1);
    while d > 0 && coeffs[d] == (0.0, 0.0) {
        d -= 1;
    }
    if d == 0 {
        return Vec::new();
    }
    let lead = C(coeffs[d].0, coeffs[d].1);
    let a: Vec<C> = coeffs[..=d].iter().map(|&(r, i)| div(C(r, i), lead)).collect();
    let eval = |z: C| {
        let mut p = C(1.0, 0.0);
        let mut dp = C(0.0, 0.0);
        for k in (0..d).rev() {
            dp = mul(dp, z);
            dp = C(dp.0 + p.0, dp.1 + p.1);
            p = mul(p, z);
            p = C(p.0 + a[k].0, p.1 + a[k].1);
        }
        (p, dp)
    };
    // Cauchy-Schranke für den Startkreis
    let rad = 1.0 + a[..d].iter().map(|c| c.0.hypot(c.1)).fold(0.0, f64::max);
    let mut z: Vec<C> = (0..d)
        .map(|k| {
            let t = 0.4 + std::f64::consts::TAU * k as f64 / d as f64;
            C(rad * t.cos(), rad * t.sin())
        })
        .collect();
    for _ in 0..1000 {
        let mut change = 0.0f64;
        for i in 0..d {
            let (p, _) = eval(z[i]);
            let mut den = C(1.0, 0.0);
            for j in 0..d {
                if j != i {
                    den = mul(den, C(z[i].0 - z[j].0, z[i].1 - z[j].1));
                }
            }
            let dz = div(p, den);
            if dz.0.is_finite() && dz.1.is_finite() {
                z[i] = C(z[i].0 - dz.0, z[i].1 - dz.1);
                change = change.max(dz.0.hypot(dz.1) / (1.0 + z[i].0.hypot(z[i].1)));
            }
        }
        if change < 1e-15 {
            break;
        }
    }
    for zi in z.iter_mut() {
        for _ in 0..2 {
            let (p, dp) = eval(*zi);
            let dz = div(p, dp);
            if dz.0.is_finite() && dz.1.is_finite() {
                *zi = C(zi.0 - dz.0, zi.1 - dz.1);
            }
        }
    }
    z.into_iter().map(|c| (c.0, c.1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complex_basics() {
        let f = 3;
        let mut e = Elem::new(f);
        let a = CFixed::from_f64(0.3, -1.25, f);
        let b = CFixed::from_f64(-0.7, 0.4, f);
        let (pr, pi) = e.cmul(&a, &b).to_f64();
        assert!((pr - (0.3 * -0.7 + 1.25 * 0.4)).abs() < 1e-15 && (pi - (0.3 * 0.4 + 1.25 * 0.7)).abs() < 1e-15);
        let q = e.cdiv(&a, &b).unwrap();
        let back = e.cmul(&q, &b).to_f64();
        assert!((back.0 - 0.3).abs() < 1e-15 && (back.1 + 1.25).abs() < 1e-15);
        let s = e.csqrt(&CFixed::from_f64(-4.0, 0.0, f)).to_f64();
        assert!(s.0.abs() < 1e-15 && (s.1 - 2.0).abs() < 1e-15);
        let l = e.clog(&CFixed::from_f64(-1.0, 0.0, f)).unwrap().to_f64();
        assert!(l.0.abs() < 1e-15 && (l.1 - std::f64::consts::PI).abs() < 1e-15);
        let roots = poly_roots_f64(&[(-1.0, 0.0), (0.0, 0.0), (0.0, 0.0), (1.0, 0.0)]);
        assert_eq!(roots.len(), 3);
        let c: Vec<CFixed> = [(-1.0, 0.0), (0.0, 0.0), (0.0, 0.0), (1.0, 0.0)].iter().map(|&(r, i)| CFixed::from_f64(r, i, f)).collect();
        for r in roots {
            let z = e.poly_root(&c, r).unwrap();
            let z2 = e.csqr(&z);
            let z3 = e.cmul(&z2, &z).to_f64();
            assert!((z3.0 - 1.0).abs() < 1e-15 && z3.1.abs() < 1e-15);
        }
    }
}
