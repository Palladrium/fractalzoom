//! Elementarfunktionen in Festkomma-Hochpräzision (P4, WP1).
//!
//! Alle Funktionen arbeiten auf [`Fixed`] (Vorzeichen-Betrag, Wert = ±mag/2^(64F), |x| < 2^64)
//! und benutzen die schnellen Produkte aus [`crate::mul`] (ADX-Kern, Karatsuba, Toom-3,
//! Mulders' kurzes Produkt). Ein Arbeitsbereich [`Elem`] gehört zu einer Zielpräzision F und
//! hält Zwischenspeicher, Konstanten und Puffer; er ist nicht `Sync` gedacht (je Thread einer).
//!
//! Verfahren (Herleitung: `docs/herleitung/elementarfunktionen.md`, Messung:
//! `docs/messungen/p4-elementar.md`):
//! - **Kehrwert, Division, √, 1/√:** Newton mit Präzisionsverdopplung ab einem f64-Startwert;
//!   Division und Wurzel mit dem Schlussschritt nach Karp–Markstein.
//! - **exp:** Reduktion `x = k·ln 2 + r`, Halbierung `r/2^J`, Taylorreihe mit Rechteckzerlegung
//!   (Paterson–Stockmeyer) und ganzzahligen Koeffizienten je Gruppe, abnehmende Präzision der
//!   hohen Gruppen, danach J Quadrate.
//! - **sin/cos:** Reduktion mod π/2, Halbierung, beide Reihen in `v = u²` mit gemeinsamen
//!   Potenzen, J Verdopplungen mit zwei Quadraten (`sin 2t = (s + c)² − 1`, `cos 2t = 1 − 2s²`).
//! - **ln:** Newton auf exp (`y ← y + x·e^(−y) − 1`) mit Präzisionsverdopplung.
//! - **atan2:** Newton auf sin/cos (`θ ← θ + (y cos θ − x sin θ)/r`).
//! - **sinh/cosh:** über exp und Kehrwert.
//! - **π, ln 2:** Machin-artige Reihen mit Division durch kleine Ganzzahlen, global
//!   zwischengespeichert (die höchste bisher berechnete Präzision, kürzere durch Abschneiden).
//!
//! Genauigkeit (Abnahme WP1): Fehler ≤ 2^(−64F+8)·max(1, |Ergebnis|). Intern wird mit einem
//! Schutz-Limb gerechnet (w = F + 1); Festkomma kann für Ergebnisse < 1 nur absolute
//! Genauigkeit liefern, für große Ergebnisse (exp, sinh, cosh, Kehrwert kleiner Zahlen) ist der
//! Fehler relativ.

use crate::fixed::Fixed;
use crate::floatexp::Real;
use crate::limbs;
use crate::mul::{self, Params};
use core::cmp::Ordering;
use std::sync::Mutex;

// ---------------------------------------------------------------------------
// Grundkerne auf Limb-Feldern

/// Anzahl der Bits bis einschließlich des höchsten gesetzten Bits (0 für 0).
#[inline]
pub(crate) fn bit_len(v: &[u64]) -> usize {
    match v.iter().rposition(|&x| x != 0) {
        None => 0,
        Some(i) => 64 * i + 64 - v[i].leading_zeros() as usize,
    }
}

/// `v >>= k` Bits (schneidet ab).
pub(crate) fn shr_bits(v: &mut [u64], k: usize) {
    let n = v.len();
    let (q, r) = (k / 64, (k % 64) as u32);
    if q >= n {
        v.fill(0);
        return;
    }
    for i in 0..n {
        let lo = if i + q < n { v[i + q] } else { 0 };
        let hi = if i + q + 1 < n { v[i + q + 1] } else { 0 };
        v[i] = if r == 0 { lo } else { (lo >> r) | (hi << (64 - r)) };
    }
}

/// `v <<= k` Bits; `false` (und `v` unverändert) bei Überlauf.
pub(crate) fn shl_bits(v: &mut [u64], k: usize) -> bool {
    if k == 0 {
        return true;
    }
    let n = v.len();
    if bit_len(v) + k > 64 * n {
        return bit_len(v) == 0;
    }
    let (q, r) = (k / 64, (k % 64) as u32);
    for i in (0..n).rev() {
        let hi = if i >= q { v[i - q] } else { 0 };
        let lo = if i > q { v[i - q - 1] } else { 0 };
        v[i] = if r == 0 { hi } else { (hi << r) | (lo >> (64 - r)) };
    }
    true
}

/// (hi·2^64 + lo) / d mit hi < d: (Quotient, Rest).
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn div_2by1(hi: u64, lo: u64, d: u64) -> (u64, u64) {
    debug_assert!(hi < d);
    let q: u64;
    let r: u64;
    // SAFETY: hi < d, also passt der Quotient in 64 Bit (kein #DE); keine Speicherzugriffe.
    unsafe {
        core::arch::asm!("div {d}", d = in(reg) d, inout("rax") lo => q, inout("rdx") hi => r,
            options(pure, nomem, nostack));
    }
    (q, r)
}

#[cfg(not(target_arch = "x86_64"))]
#[inline(always)]
fn div_2by1(hi: u64, lo: u64, d: u64) -> (u64, u64) {
    let n = ((hi as u128) << 64) | lo as u128;
    ((n / d as u128) as u64, (n % d as u128) as u64)
}

/// `v /= d` (d > 0), abgeschnitten; Rückgabe: Rest. Beginnt beim höchsten Limb ≠ 0.
pub(crate) fn div_1(v: &mut [u64], d: u64) -> u64 {
    debug_assert!(d > 0);
    let Some(top) = v.iter().rposition(|&x| x != 0) else { return 0 };
    let mut r = 0u64;
    for x in v[..=top].iter_mut().rev() {
        let (q, rr) = div_2by1(r, *x, d);
        *x = q;
        r = rr;
    }
    r
}

/// `v += c` mit Übertrag (kein Überlauf erwartet).
#[inline]
fn add_carry(v: &mut [u64], c: u64) {
    if c != 0 {
        let o = limbs::add_assign(v, &[c]);
        debug_assert!(!o, "elem: Überlauf");
    }
}

/// `acc += c·v` mit `c < 2^128`, `acc.len() ≥ v.len() + 2`.
#[inline]
fn addmul_u128(acc: &mut [u64], v: &[u64], c: u128) {
    let n = v.len();
    let lo = c as u64;
    let hi = (c >> 64) as u64;
    let cy = limbs::addmul_1(&mut acc[..n], v, lo);
    add_carry(&mut acc[n..], cy);
    if hi != 0 {
        let cy = limbs::addmul_1(&mut acc[1..n + 1], v, hi);
        add_carry(&mut acc[n + 1..], cy);
    }
}

/// log2(x) nach unten abgeschätzt (Sehne in [1, 2)): Fehler ≤ 0,09 Bit, nie zu groß.
#[inline]
fn flog2(x: u64) -> f64 {
    let lz = x.leading_zeros();
    let m = (x << lz) as f64 * (1.0 / 9223372036854775808.0); // [1, 2)
    (63 - lz) as f64 + (m - 1.0)
}

// ---------------------------------------------------------------------------
// Festkomma-Hilfen

/// `dst ← src` am Komma ausgerichtet (Verlängern exakt, Kürzen schneidet ab).
pub(crate) fn load(dst: &mut Fixed, src: &Fixed) {
    let (fd, fs) = (dst.frac(), src.frac());
    if fd >= fs {
        dst.mag[..fd - fs].fill(0);
        dst.mag[fd - fs..].copy_from_slice(&src.mag);
    } else {
        dst.mag.copy_from_slice(&src.mag[fs - fd..]);
    }
    dst.neg = src.neg && !dst.is_zero();
}

/// `x ← x·2^s`; `false` bei Überlauf (Rechtsschieben schneidet ab).
pub(crate) fn scale2(x: &mut Fixed, s: i64) -> bool {
    if s > 0 {
        if !shl_bits(&mut x.mag, s as usize) {
            return false;
        }
    } else if s < 0 {
        shr_bits(&mut x.mag, s.unsigned_abs().min(1 << 40) as usize);
        if x.is_zero() {
            x.neg = false;
        }
    }
    true
}

/// Exponent `s` mit |x| ∈ [2^(s−1), 2^s) (für x ≠ 0).
#[inline]
pub(crate) fn mag_exp(x: &Fixed) -> i64 {
    bit_len(&x.mag) as i64 - 64 * x.frac() as i64
}

/// `x ← v` (f64, abgeschnitten unter 2^(−64F)).
pub(crate) fn set_f64(x: &mut Fixed, v: f64) {
    x.mag.fill(0);
    x.neg = false;
    if v == 0.0 || !v.is_finite() {
        return;
    }
    let (m, e) = crate::floatexp::frexp(v);
    let mut mant = (m.abs() * 9007199254740992.0) as u64; // < 2^53
    let mut pos = e as i64 - 53 + 64 * x.frac() as i64;
    if pos < 0 {
        if pos <= -64 {
            return;
        }
        mant >>= -pos;
        pos = 0;
    }
    let (i, sh) = ((pos / 64) as usize, (pos % 64) as u32);
    assert!(i < x.mag.len(), "elem::set_f64: Ganzzahlteil zu groß");
    x.mag[i] |= mant << sh;
    if sh > 11 && i + 1 < x.mag.len() {
        x.mag[i + 1] |= mant >> (64 - sh);
    }
    x.neg = v < 0.0 && !x.is_zero();
}

/// Präzisionsfolge (aufsteigend, Nachkomma-Limbs) für Newton mit Verdopplung bis `w`, wenn der
/// Startwert `start_bits` richtige Bits hat. Jeder Schritt bei F Limbs liefert ≈ 64F − 8 Bit.
pub(crate) fn schedule(w: usize, start_bits: f64) -> Vec<usize> {
    let mut v = Vec::with_capacity(12);
    let mut b = 64.0 * w as f64 - 8.0;
    loop {
        let f = (((b + 8.0) / 64.0).ceil() as usize).clamp(1, w);
        v.push(f);
        let need = b / 2.0 + 4.0;
        if need <= start_bits {
            break;
        }
        b = need;
    }
    v.reverse();
    v
}

// ---------------------------------------------------------------------------
// Produkte beliebiger Länge

/// Arbeitsbereich für kurze Festkomma-Produkte mit wechselnder Länge (wie `Mul::mul_mag`).
struct Ws {
    p: Params,
    scratch: Vec<u64>,
    wide: Vec<u64>,
    ea: Vec<u64>,
    eb: Vec<u64>,
}

impl Ws {
    fn new() -> Ws {
        Ws { p: Params::default(), scratch: Vec::new(), wide: Vec::new(), ea: Vec::new(), eb: Vec::new() }
    }

    #[inline]
    fn ensure(&mut self, n: usize) {
        if self.ea.len() < n + 1 {
            let n2 = n + 8;
            self.scratch.resize(mul::scratch_len(n2 + 2), 0);
            self.wide.resize(2 * n2 + 8, 0);
            self.ea.resize(n2 + 1, 0);
            self.eb.resize(n2 + 1, 0);
        }
    }

    /// `out = ⌊a·b / B^(n−1)⌋` auf Beträgen mit je n Limbs (n − 1 Nachkomma-Limbs).
    fn mul(&mut self, out: &mut [u64], a: &[u64], b: &[u64]) {
        let n = a.len();
        debug_assert!(n >= 2 && b.len() == n && out.len() == n);
        self.ensure(n);
        let f = n - 1;
        if n < self.p.mulders_mul.max(4) {
            let g = 2.min(f);
            let t = &mut self.wide[..n + 1 + g];
            limbs::mul_short_basecase(t, a, b, f - g);
            debug_assert_eq!(t[g + n], 0, "elem: Festkomma-Überlauf");
            out.copy_from_slice(&t[g..g + n]);
        } else {
            self.ea[0] = 0;
            self.ea[1..n + 1].copy_from_slice(a);
            self.eb[0] = 0;
            self.eb[1..n + 1].copy_from_slice(b);
            let w = &mut self.wide[..n + 1];
            mul::mulhi_n(w, &self.ea[..n + 1], &self.eb[..n + 1], &mut self.scratch, &self.p);
            debug_assert_eq!(w[n], 0, "elem: Festkomma-Überlauf");
            out.copy_from_slice(&w[..n]);
        }
    }

    /// `out = ⌊a² / B^(n−1)⌋`.
    fn sqr(&mut self, out: &mut [u64], a: &[u64]) {
        let n = a.len();
        debug_assert!(n >= 2 && out.len() == n);
        self.ensure(n);
        let f = n - 1;
        if n < self.p.mulders_sqr.max(4) {
            let g = 2.min(f);
            let t = &mut self.wide[..n + 1 + g];
            limbs::sqr_short_basecase(t, a, f - g);
            debug_assert_eq!(t[g + n], 0, "elem: Festkomma-Überlauf");
            out.copy_from_slice(&t[g..g + n]);
        } else {
            self.ea[0] = 0;
            self.ea[1..n + 1].copy_from_slice(a);
            let w = &mut self.wide[..n + 1];
            mul::sqrhi_n(w, &self.ea[..n + 1], &mut self.scratch, &self.p);
            debug_assert_eq!(w[n], 0, "elem: Festkomma-Überlauf");
            out.copy_from_slice(&w[..n]);
        }
    }
}

// ---------------------------------------------------------------------------
// Konstanten π und ln 2 (global zwischengespeichert)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Const {
    Pi,
    Ln2,
}

static PI_CACHE: Mutex<Option<Fixed>> = Mutex::new(None);
static LN2_CACHE: Mutex<Option<Fixed>> = Mutex::new(None);

/// Σ_k s^k / ((2k+1)·m^(2k+1)) mit s = −1 (arctan) bzw. +1 (artanh), bei `f` Nachkomma-Limbs.
fn atan_like_inv(m: u64, alternating: bool, f: usize) -> Fixed {
    let mut p = Fixed::zero(f);
    p.mag[f] = 1;
    div_1(&mut p.mag, m);
    let m2 = m * m;
    let mut sum = Fixed::zero(f);
    let mut t = vec![0u64; f + 1];
    let mut k = 0u64;
    while !p.is_zero() {
        t.copy_from_slice(&p.mag);
        div_1(&mut t, 2 * k + 1);
        if alternating && k % 2 == 1 {
            limbs::sub_assign(&mut sum.mag, &t);
        } else {
            limbs::add_assign(&mut sum.mag, &t);
        }
        div_1(&mut p.mag, m2);
        k += 1;
    }
    sum
}

/// Konstante bei `f` Nachkomma-Limbs (intern ein Schutz-Limb mehr, dann abgeschnitten).
fn compute_const(which: Const, f: usize) -> Fixed {
    let g = f + 1;
    let mut acc = Fixed::zero(g);
    match which {
        Const::Pi => {
            // Machin: π = 16·arctan(1/5) − 4·arctan(1/239)
            let mut a = atan_like_inv(5, true, g);
            a.mul_small(16);
            let mut b = atan_like_inv(239, true, g);
            b.mul_small(4);
            acc.set_sub(&a, &b);
        }
        Const::Ln2 => {
            // ln 2 = 18·artanh(1/26) − 2·artanh(1/4801) + 8·artanh(1/8749)
            let mut a = atan_like_inv(26, false, g);
            a.mul_small(18);
            let mut b = atan_like_inv(4801, false, g);
            b.mul_small(2);
            let mut c = atan_like_inv(8749, false, g);
            c.mul_small(8);
            acc.set_sub(&a, &b);
            acc.add_assign(&c);
        }
    }
    acc.with_frac(f)
}

/// π bzw. ln 2 bei `f` Nachkomma-Limbs aus dem globalen Zwischenspeicher (abgeschnitten).
fn global_const(which: Const, f: usize) -> Fixed {
    let cache = match which {
        Const::Pi => &PI_CACHE,
        Const::Ln2 => &LN2_CACHE,
    };
    let mut g = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = g.as_ref()
        && c.frac() >= f
    {
        return c.with_frac(f);
    }
    // etwas Vorrat, damit wachsende Präzisionen nicht jedes Mal neu rechnen
    let have = g.as_ref().map_or(0, |c| c.frac());
    let target = f.max(have + have / 4);
    let c = compute_const(which, target);
    let r = c.with_frac(f);
    *g = Some(c);
    r
}

/// π mit `frac` Nachkomma-Limbs (abgeschnitten, Fehler < 2 ulp).
pub fn pi_fixed(frac: usize) -> Fixed {
    global_const(Const::Pi, frac)
}

/// ln 2 mit `frac` Nachkomma-Limbs (abgeschnitten, Fehler < 2 ulp).
pub fn ln2_fixed(frac: usize) -> Fixed {
    global_const(Const::Ln2, frac)
}

// ---------------------------------------------------------------------------
// Abstimmung

/// Parameter der Reihen und Tabellen (aus der Messung `docs/messungen/p4-elementar.md`).
///
/// Bei p Bit Arbeitspräzision wird das Argument auf ≈ 2^(−j) reduziert mit
/// `j = c_j·p^(1/3)`; die Rechteckzerlegung nutzt `m = √(c_m·N)` Potenzen (N = Reihenglieder).
/// `*_jt` gilt für den Rest nach der Tabellenreduktion. Die Tabellen (e^(k/2^8), e^(k/2^16),
/// (cos, sin)(k/2^8), (cos, sin)(k/2^16)) werden nach `tab_after` Aufrufen bei voller
/// Präzision angelegt (0 = sofort, `u32::MAX` = nie).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    pub exp_j: f64,
    pub exp_m: f64,
    pub sin_j: f64,
    pub sin_m: f64,
    pub exp_jt: f64,
    pub sin_jt: f64,
    pub tab_after: u32,
}

impl Default for Tune {
    fn default() -> Self {
        Tune { exp_j: 1.1, exp_m: 0.6, sin_j: 0.5, sin_m: 0.5, exp_jt: 1.0, sin_jt: 0.9, tab_after: 16 }
    }
}

/// Größter Index der ersten exp-Tabelle (|r| ≤ ln 2/2 < 90/256).
const EXP_T1: usize = 90;

/// Tabellen für exp bei der vollen Arbeitspräzision.
struct ExpTab {
    /// e^(k/2^8), k = −90 … 90
    t1: Vec<Fixed>,
    /// e^(k/2^16), k = −128 … 128
    t2: Vec<Fixed>,
}

/// Tabellen für sin/cos bei der vollen Arbeitspräzision.
struct SinTab {
    c1: Vec<Fixed>,
    s1: Vec<Fixed>,
    c2: Vec<Fixed>,
    s2: Vec<Fixed>,
}

fn q_exp(t: u64) -> u64 {
    t
}
fn q_sin(t: u64) -> u64 {
    (2 * t) * (2 * t + 1)
}

/// Zahl der Reihenglieder: kleinstes N mit Gewicht(N) ≥ 64w + 24 Bit.
fn count_terms(w: usize, lv: f64, q: fn(u64) -> u64) -> usize {
    let target = 64.0 * w as f64 + 24.0;
    let mut acc = 0.0;
    let mut i = 0u64;
    while acc < target {
        i += 1;
        acc += lv + flog2(q(i));
    }
    i as usize
}

// ---------------------------------------------------------------------------
// Arbeitsbereich

/// Arbeitsbereich für Elementarfunktionen bei der Zielpräzision `F` (Nachkomma-Limbs).
///
/// Eingaben dürfen beliebig viele Nachkomma-Limbs haben (sie werden auf F + 1 gebracht);
/// Ergebnisse haben genau F Nachkomma-Limbs. `None` bedeutet Überlauf (|Ergebnis| ≥ 2^63)
/// oder ein Argument außerhalb des Definitionsbereichs.
pub struct Elem {
    frac: usize,
    ws: Ws,
    pool: Vec<Vec<u64>>,
    pi: Fixed,
    ln2: Fixed,
    wts: Vec<f64>,
    groups: Vec<(usize, usize)>,
    pwbuf: Vec<Fixed>,
    n_exp: u32,
    n_sin: u32,
    tab_exp: Option<ExpTab>,
    tab_sin: Option<SinTab>,
    /// Reihenparameter (für Messungen änderbar).
    pub tune: Tune,
}

impl Elem {
    /// Arbeitsbereich für `frac` Nachkomma-Limbs (≥ 1).
    pub fn new(frac: usize) -> Elem {
        assert!(frac >= 1, "Elem::new: mindestens ein Nachkomma-Limb");
        let w = frac + 1;
        Elem {
            frac,
            ws: Ws::new(),
            pool: Vec::new(),
            pi: global_const(Const::Pi, w + 1),
            ln2: global_const(Const::Ln2, w + 1),
            wts: Vec::new(),
            groups: Vec::new(),
            pwbuf: Vec::new(),
            n_exp: 0,
            n_sin: 0,
            tab_exp: None,
            tab_sin: None,
            tune: Tune::default(),
        }
    }

    /// Legt die Reduktionstabellen für exp und sin/cos sofort an (sonst nach
    /// `tune.tab_after` Aufrufen bei voller Präzision). Kosten ≈ 440 + 1000 M(n), Speicher
    /// ≈ 1100·(F + 2)·8 Byte.
    pub fn prepare_tables(&mut self) {
        let w = self.wp();
        if self.tab_exp.is_none() {
            self.build_exp_tab(w);
        }
        if self.tab_sin.is_none() {
            self.build_sin_tab(w);
        }
    }

    /// Verwirft die Tabellen (z. B. für Messungen ohne Tabellen).
    pub fn drop_tables(&mut self) {
        self.tab_exp = None;
        self.tab_sin = None;
        self.n_exp = 0;
        self.n_sin = 0;
    }

    /// Zielpräzision F (Nachkomma-Limbs).
    pub fn frac(&self) -> usize {
        self.frac
    }

    /// Arbeitspräzision (ein Schutz-Limb).
    #[inline]
    pub(crate) fn wp(&self) -> usize {
        self.frac + 1
    }

    // -- Puffer ---------------------------------------------------------------

    #[inline]
    pub(crate) fn take(&mut self, f: usize) -> Fixed {
        let mut mag = self.pool.pop().unwrap_or_default();
        mag.clear();
        mag.resize(f + 1, 0);
        Fixed { neg: false, mag }
    }

    #[inline]
    pub(crate) fn give(&mut self, x: Fixed) {
        self.pool.push(x.mag);
    }

    /// Wert `x` bei `f` Nachkomma-Limbs als Puffer.
    #[inline]
    pub(crate) fn take_load(&mut self, f: usize, x: &Fixed) -> Fixed {
        let mut t = self.take(f);
        load(&mut t, x);
        t
    }

    /// Ergebnis bei Zielpräzision F (neu angelegt), Puffer zurück.
    pub(crate) fn finish(&mut self, x: Fixed) -> Fixed {
        let mut out = Fixed::zero(self.frac);
        load(&mut out, &x);
        self.give(x);
        out
    }

    pub(crate) fn load_pi(&self, dst: &mut Fixed) {
        load(dst, &self.pi);
    }

    pub(crate) fn load_ln2(&self, dst: &mut Fixed) {
        load(dst, &self.ln2);
    }

    // -- Produkte -------------------------------------------------------------

    /// `out = a·b` (gleiche Nachkommazahl).
    #[inline]
    pub(crate) fn mulf(&mut self, out: &mut Fixed, a: &Fixed, b: &Fixed) {
        self.ws.mul(&mut out.mag, &a.mag, &b.mag);
        out.neg = (a.neg != b.neg) && !out.is_zero();
    }

    /// `out = a²`.
    #[inline]
    pub(crate) fn sqrf(&mut self, out: &mut Fixed, a: &Fixed) {
        self.ws.sqr(&mut out.mag, &a.mag);
        out.neg = false;
    }

    /// `out = big·tiny`; nutzt die führenden Null-Limbs von `tiny` (Produkt bei geringerer
    /// Länge, Fehler gleich wie beim vollen kurzen Produkt).
    pub(crate) fn mul_tiny(&mut self, out: &mut Fixed, big: &Fixed, tiny: &Fixed) {
        let f = out.frac();
        let t = &tiny.mag;
        let mut c0 = 0;
        while c0 < f && t[f - c0] == 0 {
            c0 += 1;
        }
        let z = if c0 >= 2 { (c0 - 1).min(f - 1) } else { 0 };
        if z == 0 {
            self.mulf(out, big, tiny);
            return;
        }
        let fp = f - z;
        out.mag.fill(0);
        self.ws.mul(&mut out.mag[..fp + 1], &big.mag[z..], &t[..fp + 1]);
        out.neg = (big.neg != tiny.neg) && !out.is_zero();
    }

    /// Kurzes Festkomma-Produkt bei Zielpräzision F (Bequemlichkeit für Aufrufer).
    pub fn mul(&mut self, a: &Fixed, b: &Fixed) -> Fixed {
        let f = self.frac;
        let aa = self.take_load(f, a);
        let bb = self.take_load(f, b);
        let mut out = Fixed::zero(f);
        self.mulf(&mut out, &aa, &bb);
        self.give(aa);
        self.give(bb);
        out
    }

    /// Kurzes Festkomma-Quadrat bei Zielpräzision F.
    pub fn sqr(&mut self, a: &Fixed) -> Fixed {
        let f = self.frac;
        let aa = self.take_load(f, a);
        let mut out = Fixed::zero(f);
        self.sqrf(&mut out, &aa);
        self.give(aa);
        out
    }

    /// π bei Zielpräzision F.
    pub fn pi(&mut self) -> Fixed {
        self.pi.with_frac(self.frac)
    }

    /// ln 2 bei Zielpräzision F.
    pub fn ln2(&mut self) -> Fixed {
        self.ln2.with_frac(self.frac)
    }

    // -- Reihen ---------------------------------------------------------------

    /// Potenzen `v, v², …, v^m` (Beträge) bei der Präzision von `v`.
    fn powers(&mut self, v: &Fixed, m: usize, pw: &mut Vec<Fixed>) {
        let w = v.frac();
        let mut a = self.take_load(w, v);
        a.neg = false;
        pw.push(a);
        for j in 2..=m {
            let mut t = self.take(w);
            if j % 2 == 0 {
                self.ws.sqr(&mut t.mag, &pw[j / 2 - 1].mag);
            } else {
                self.ws.mul(&mut t.mag, &pw[j - 2].mag, &pw[0].mag);
            }
            pw.push(t);
        }
    }

    fn give_all(&mut self, pw: &mut Vec<Fixed>) {
        while let Some(x) = pw.pop() {
            self.give(x);
        }
    }

    /// Reihe `S = Σ_{i<N} σ^i·v^i/d_i`, `d_i = Π_{t≤i} q(t)`, σ = −1 falls `alt`.
    ///
    /// `pw[j−1] = v^j` (Beträge, Präzision w), `log2v = log2 v`. Auswertung nach Horner über
    /// Gruppen von höchstens `m = pw.len()` Gliedern, deren Nenner-Produkt in zwei Limbs passt:
    /// `R_s·D = Σ_j v^j·c_j + v^g·R_e` mit ganzzahligen `c_j`, danach Division durch die
    /// (höchstens zwei) Faktoren von D. Gruppen mit kleinem Gewicht laufen mit weniger Limbs.
    fn series(&mut self, pw: &[Fixed], log2v: f64, alt: bool, q: fn(u64) -> u64, out: &mut Fixed) {
        let w = out.frac();
        let m = pw.len();
        debug_assert!(m >= 1 && pw[0].frac() == w);
        let mut wts = std::mem::take(&mut self.wts);
        let mut groups = std::mem::take(&mut self.groups);
        wts.clear();
        groups.clear();
        let target = 64.0 * w as f64 + 24.0;
        let lv = -log2v;
        wts.push(0.0);
        while wts[wts.len() - 1] < target {
            let i = wts.len() as u64;
            let x = wts[wts.len() - 1] + lv + flog2(q(i));
            wts.push(x);
        }
        let n = wts.len() - 1;
        // Gruppen von unten: höchstens m Glieder, Nenner in höchstens zwei Faktoren < 2^62
        let mut s = 0;
        while s < n {
            let (mut e, mut chunks, mut cur) = (s, 0, 1u64);
            while e < n && e - s < m {
                let qt = q(e as u64 + 1);
                if chunks > 0 && (cur as u128) * (qt as u128) < (1u128 << 62) {
                    cur *= qt;
                } else if chunks < 2 {
                    chunks += 1;
                    cur = qt;
                } else {
                    break;
                }
                e += 1;
            }
            groups.push((s, e));
            s = e;
        }
        let mut prev: Option<Fixed> = None;
        for gi in (0..groups.len()).rev() {
            let (s, e) = groups[gi];
            let g = e - s;
            let drop = ((wts[s] - 24.0).max(0.0) / 64.0) as usize;
            let f = w.saturating_sub(drop).max(1);
            let o = w - f;
            let mut ap = self.take(f + 2);
            let mut an = self.take(f + 2);
            let mut c: u128 = 1;
            for j in (0..g).rev() {
                c *= q((s + j + 1) as u64) as u128;
                if j == 0 {
                    let lo = c as u64;
                    let hi = (c >> 64) as u64;
                    add_carry(&mut ap.mag[f..], lo);
                    add_carry(&mut ap.mag[f + 1..], hi);
                } else {
                    let acc = if alt && j % 2 == 1 { &mut an.mag } else { &mut ap.mag };
                    addmul_u128(acc, &pw[j - 1].mag[o..], c);
                }
            }
            if let Some(r) = prev.take() {
                // Schwanz v^g·R_e: v^g hat führende Null-Limbs, R_e braucht nur so viele Limbs
                let v = &pw[g - 1].mag[o..];
                let mut c0 = 0;
                while c0 < f && v[f - c0] == 0 {
                    c0 += 1;
                }
                let z = if c0 >= 2 { (c0 - 1).min(f - 1) } else { 0 };
                let fp = f - z;
                let rv = self.take_load(fp, &r);
                let mut p = self.take(fp);
                self.ws.mul(&mut p.mag, &rv.mag, &v[..fp + 1]);
                let neg = (alt && g % 2 == 1) != r.neg;
                let acc = if neg { &mut an.mag } else { &mut ap.mag };
                let o2 = limbs::add_assign(acc, &p.mag);
                debug_assert!(!o2);
                self.give(p);
                self.give(rv);
                self.give(r);
            }
            let neg = limbs::cmp_n(&ap.mag, &an.mag) == Ordering::Less;
            let mut res = self.take(f + 2);
            if neg {
                limbs::sub_n(&mut res.mag, &an.mag, &ap.mag);
            } else {
                limbs::sub_n(&mut res.mag, &ap.mag, &an.mag);
            }
            self.give(ap);
            self.give(an);
            // durch D teilen (dieselbe Zerlegung wie oben): ⌊⌊a/d1⌋/d2⌋ = ⌊a/(d1·d2)⌋
            let mut cur = 0u64;
            for t in s + 1..=e {
                let qt = q(t as u64);
                if cur != 0 && (cur as u128) * (qt as u128) < (1u128 << 62) {
                    cur *= qt;
                } else {
                    if cur != 0 {
                        div_1(&mut res.mag, cur);
                    }
                    cur = qt;
                }
            }
            div_1(&mut res.mag, cur);
            debug_assert!(res.mag[f + 1] == 0 && res.mag[f + 2] == 0, "elem::series: Gruppe zu groß");
            res.mag.truncate(f + 1);
            res.neg = neg && !res.is_zero();
            prev = Some(res);
        }
        let r = prev.expect("mindestens eine Gruppe");
        load(out, &r);
        self.give(r);
        self.wts = wts;
        self.groups = groups;
    }

    /// Zahl der Potenzen: `m = √(c·N)`, `c` mit der Präzision leicht fallend (Messung: bei
    /// 0,5 kBit lohnen mehr Potenzen, bei 33 kBit weniger, weil die Gruppen verjüngt laufen).
    fn pick_m(n: usize, c: f64, w: usize) -> usize {
        let c = c * (3456.0 / (64.0 * w as f64)).powf(0.35);
        ((c * n as f64).sqrt().round() as usize).clamp(1, 40)
    }

    // -- exp ------------------------------------------------------------------

    /// `x −= k·2^(−bits)` (|k| < 2^bits, bits ≤ 64; exakt).
    fn sub_dyadic(&mut self, x: &mut Fixed, k: i64, bits: u32) {
        if k == 0 {
            return;
        }
        let w = x.frac();
        let mut c = self.take(w);
        c.mag[w - 1] = k.unsigned_abs() << (64 - bits);
        c.neg = k < 0;
        x.sub_assign(&c);
        self.give(c);
    }

    /// `out = e^r` für |r| ≤ ≈ 0,36 bei der Präzision von `r` (mit Tabellen, sobald sich der
    /// Aufbau lohnt).
    fn exp_reduced(&mut self, out: &mut Fixed, r: &Fixed) {
        let w = r.frac();
        if w == self.wp() {
            self.n_exp = self.n_exp.saturating_add(1);
            if self.tab_exp.is_none() && self.n_exp > self.tune.tab_after {
                self.build_exp_tab(w);
            }
            if let Some(tab) = self.tab_exp.take() {
                let ok = self.exp_tab(out, r, &tab);
                self.tab_exp = Some(tab);
                if ok {
                    return;
                }
            }
        }
        let cj = self.tune.exp_j;
        self.exp_series(out, r, cj);
    }

    /// `e^r` über die Tabellen: r = a/2^8 + b/2^16 + t, |t| ≤ 2^(−17).
    fn exp_tab(&mut self, out: &mut Fixed, r: &Fixed, tab: &ExpTab) -> bool {
        let w = r.frac();
        let k1 = (r.to_f64() * 256.0).round() as i64;
        if k1.unsigned_abs() > EXP_T1 as u64 {
            return false;
        }
        let mut t = self.take_load(w, r);
        self.sub_dyadic(&mut t, k1, 8);
        let k2 = (t.to_f64() * 65536.0).round() as i64;
        self.sub_dyadic(&mut t, k2, 16);
        let mut et = self.take(w);
        let cj = self.tune.exp_jt;
        self.exp_series(&mut et, &t, cj);
        let mut p = self.take(w);
        self.mulf(&mut p, &tab.t1[(k1 + EXP_T1 as i64) as usize], &tab.t2[(k2 + 128) as usize]);
        self.mulf(out, &p, &et);
        self.give(t);
        self.give(et);
        self.give(p);
        true
    }

    /// Tabellen e^(k/2^8), |k| ≤ 90, und e^(k/2^16), |k| ≤ 128, bei `w` Limbs.
    fn build_exp_tab(&mut self, w: usize) {
        let cj = self.tune.exp_j;
        let level = |this: &mut Elem, bits: u32, kmax: usize| -> Vec<Fixed> {
            let mut d = this.take(w);
            d.mag[w - 1] = 1 << (64 - bits);
            let mut ep = this.take(w);
            this.exp_series(&mut ep, &d, cj);
            d.neg = true;
            let mut en = this.take(w);
            this.exp_series(&mut en, &d, cj);
            let mut t = vec![Fixed::zero(w); 2 * kmax + 1];
            t[kmax].mag[w] = 1;
            for k in 1..=kmax {
                let (lo, hi) = t.split_at_mut(kmax + k);
                this.mulf(&mut hi[0], &lo[kmax + k - 1], &ep);
                let (lo, hi) = t.split_at_mut(kmax - k + 1);
                this.mulf(&mut lo[kmax - k], &hi[0], &en);
            }
            this.give(d);
            this.give(ep);
            this.give(en);
            t
        };
        let t1 = level(self, 8, EXP_T1);
        let t2 = level(self, 16, 128);
        self.tab_exp = Some(ExpTab { t1, t2 });
    }

    /// `out = e^r` (|r| ≤ ≈ 0,36) über Halbierung `r/2^J`, Reihe, J Quadrate;
    /// `cj` bestimmt J ≈ cj·p^(1/3) + log2|r|.
    fn exp_series(&mut self, out: &mut Fixed, r: &Fixed, cj: f64) {
        let w = r.frac();
        out.mag.fill(0);
        out.neg = false;
        if r.is_zero() {
            out.mag[w] = 1;
            return;
        }
        let lr = r.to_floatexp().log2_abs();
        let jt = cj * (64.0 * w as f64).cbrt();
        let j = (jt + lr).ceil().clamp(0.0, 48.0) as usize;
        let mut u = self.take_load(w, r);
        shr_bits(&mut u.mag, j);
        if u.is_zero() {
            out.mag[w] = 1;
        } else {
            let lu = u.to_floatexp().log2_abs();
            let n = count_terms(w, -lu, q_exp);
            let m = Self::pick_m(n, self.tune.exp_m, w);
            let mut pw = std::mem::take(&mut self.pwbuf);
            self.powers(&u, m, &mut pw);
            self.series(&pw, lu, r.neg, q_exp, out);
            self.give_all(&mut pw);
            self.pwbuf = pw;
        }
        self.give(u);
        let mut t = self.take(w);
        for _ in 0..j {
            self.sqrf(&mut t, out);
            std::mem::swap(&mut t, out);
        }
        self.give(t);
    }

    /// `e^x = m·2^k` mit m ∈ [0,7; 1,42] bei der Präzision von `x`; `None` für |x| ≥ 4·10^18.
    pub(crate) fn exp_w(&mut self, x: &Fixed) -> Option<(Fixed, i64)> {
        let w = x.frac();
        let xf = x.to_f64();
        if xf.is_nan() || xf.abs() >= 4.0e18 {
            return None;
        }
        let k = (xf * std::f64::consts::LOG2_E).round() as i64;
        let mut r = self.take(w);
        if k != 0 {
            let mut t = self.take(w + 1);
            self.load_ln2(&mut t);
            t.mul_small(k.unsigned_abs());
            t.neg = k < 0;
            let tw = self.take_load(w, &t);
            r.set_sub(x, &tw);
            self.give(t);
            self.give(tw);
        } else {
            r.set(x);
        }
        let mut m = self.take(w);
        self.exp_reduced(&mut m, &r);
        self.give(r);
        Some((m, k))
    }

    // -- sin/cos --------------------------------------------------------------

    /// `(sin r, cos r)` für |r| ≤ ≈ π/4 bei der Präzision von `r` (mit Tabellen, sobald sich
    /// der Aufbau lohnt).
    fn sincos_reduced(&mut self, r: &Fixed) -> (Fixed, Fixed) {
        let w = r.frac();
        if w == self.wp() {
            self.n_sin = self.n_sin.saturating_add(1);
            if self.tab_sin.is_none() && self.n_sin > self.tune.tab_after {
                self.build_sin_tab(w);
            }
            if let Some(tab) = self.tab_sin.take() {
                let res = self.sincos_tab(r, &tab);
                self.tab_sin = Some(tab);
                if let Some(v) = res {
                    return v;
                }
            }
        }
        let cj = self.tune.sin_j;
        self.sincos_series(r, cj)
    }

    /// Über die Tabellen: r = a/2^8 + b/2^16 + t, Winkeladdition als komplexes Produkt.
    fn sincos_tab(&mut self, r: &Fixed, tab: &SinTab) -> Option<(Fixed, Fixed)> {
        let w = r.frac();
        let k1 = (r.to_f64() * 256.0).round() as i64;
        if k1.unsigned_abs() as usize >= tab.c1.len() {
            return None;
        }
        let mut t = self.take_load(w, r);
        self.sub_dyadic(&mut t, k1, 8);
        let k2 = (t.to_f64() * 65536.0).round() as i64;
        self.sub_dyadic(&mut t, k2, 16);
        let cj = self.tune.sin_jt;
        let (st, ct) = self.sincos_series(&t, cj);
        self.give(t);
        let i1 = k1.unsigned_abs() as usize;
        let i2 = k2.unsigned_abs() as usize;
        let mut s1 = self.take_load(w, &tab.s1[i1]);
        if k1 < 0 {
            s1.negate();
        }
        let mut s2 = self.take_load(w, &tab.s2[i2]);
        if k2 < 0 {
            s2.negate();
        }
        let (cab, sab) = self.cmul_w((&tab.c1[i1], &s1), (&tab.c2[i2], &s2));
        let (c, s) = self.cmul_w((&cab, &sab), (&ct, &st));
        for v in [s1, s2, cab, sab, st, ct] {
            self.give(v);
        }
        Some((s, c))
    }

    /// Tabellen (cos, sin)(k/2^8), 0 ≤ k ≤ 202, und (k/2^16), 0 ≤ k ≤ 128, bei `w` Limbs.
    fn build_sin_tab(&mut self, w: usize) {
        let cj = self.tune.sin_j;
        let level = |this: &mut Elem, bits: u32, kmax: usize| -> (Vec<Fixed>, Vec<Fixed>) {
            let mut d = this.take(w);
            d.mag[w - 1] = 1 << (64 - bits);
            let (sd, cd) = this.sincos_series(&d, cj);
            let mut c = vec![Fixed::zero(w); kmax + 1];
            let mut s = vec![Fixed::zero(w); kmax + 1];
            c[0].mag[w] = 1;
            for k in 1..=kmax {
                let (nc, ns) = this.cmul_w((&c[k - 1], &s[k - 1]), (&cd, &sd));
                c[k].set(&nc);
                s[k].set(&ns);
                this.give(nc);
                this.give(ns);
            }
            this.give(d);
            this.give(sd);
            this.give(cd);
            (c, s)
        };
        let (c1, s1) = level(self, 8, 202);
        let (c2, s2) = level(self, 16, 128);
        self.tab_sin = Some(SinTab { c1, s1, c2, s2 });
    }

    /// `(sin r, cos r)` über Halbierung, Reihe für sin, `cos = √(1 − sin²)`, J Verdopplungen.
    fn sincos_series(&mut self, r: &Fixed, cj: f64) -> (Fixed, Fixed) {
        let w = r.frac();
        let mut s = self.take(w);
        let mut c = self.take(w);
        if r.is_zero() {
            c.mag[w] = 1;
            return (s, c);
        }
        let lr = r.to_floatexp().log2_abs();
        let jt = cj * (64.0 * w as f64).cbrt();
        let j = (jt + lr).ceil().clamp(0.0, 48.0) as usize;
        let mut u = self.take_load(w, r);
        shr_bits(&mut u.mag, j);
        if u.is_zero() {
            u.neg = false;
        }
        let mut v = self.take(w);
        self.sqrf(&mut v, &u);
        let mut one = self.take(w);
        one.mag[w] = 1;
        if v.is_zero() {
            s.set(&u);
            c.set(&one);
        } else {
            let lv = v.to_floatexp().log2_abs();
            let n = count_terms(w, -lv, q_sin);
            let m = Self::pick_m(n, self.tune.sin_m, w);
            let mut pw = std::mem::take(&mut self.pwbuf);
            self.powers(&v, m, &mut pw);
            let mut ss = self.take(w);
            self.series(&pw, lv, true, q_sin, &mut ss);
            self.mulf(&mut s, &u, &ss);
            self.give(ss);
            self.give_all(&mut pw);
            self.pwbuf = pw;
            // cos u = √(1 − sin² u) (u klein: cos u ≈ 1, absolut gut konditioniert)
            let mut a = self.take(w);
            self.sqrf(&mut a, &s);
            let mut b = self.take(w);
            b.set_sub(&one, &a);
            self.give(a);
            let cc = self.sqrt_w(&b).expect("1 − s² ≥ 0");
            self.give(b);
            c.set(&cc);
            self.give(cc);
        }
        self.give(u);
        self.give(v);
        if j > 0 {
            let mut a = self.take(w);
            let mut a2 = self.take(w);
            let mut s2 = self.take(w);
            for _ in 0..j {
                a.set_add(&s, &c);
                self.sqrf(&mut a2, &a);
                self.sqrf(&mut s2, &s);
                s.set_sub(&a2, &one); // sin 2t = (s + c)² − 1
                s2.shl1();
                c.set_sub(&one, &s2); // cos 2t = 1 − 2 s²
            }
            self.give(a);
            self.give(a2);
            self.give(s2);
        }
        self.give(one);
        (s, c)
    }

    /// `(sin x, cos x)` bei der Präzision von `x`; `None` für |x| ≥ 4·10^18.
    pub(crate) fn sincos_w(&mut self, x: &Fixed) -> Option<(Fixed, Fixed)> {
        let w = x.frac();
        let xf = x.to_f64();
        if xf.is_nan() || xf.abs() >= 4.0e18 {
            return None;
        }
        let k = (xf / std::f64::consts::FRAC_PI_2).round() as i64;
        let mut r = self.take(w);
        if k != 0 {
            let mut t = self.take(w + 1);
            self.load_pi(&mut t);
            shr_bits(&mut t.mag, 1);
            t.mul_small(k.unsigned_abs());
            t.neg = k < 0;
            let tw = self.take_load(w, &t);
            r.set_sub(x, &tw);
            self.give(t);
            self.give(tw);
        } else {
            r.set(x);
        }
        let (mut s, mut c) = self.sincos_reduced(&r);
        self.give(r);
        match k.rem_euclid(4) {
            0 => {}
            1 => {
                std::mem::swap(&mut s, &mut c);
                c.negate();
            }
            2 => {
                s.negate();
                c.negate();
            }
            _ => {
                std::mem::swap(&mut s, &mut c);
                s.negate();
            }
        }
        Some((s, c))
    }

    // -- Newton: Kehrwert, Wurzeln --------------------------------------------

    /// `1/m` für m ∈ [1/2, 1) bei `wf` Nachkomma-Limbs (m mit ≥ wf Limbs).
    fn recip_norm(&mut self, m: &Fixed, wf: usize) -> Fixed {
        let sched = schedule(wf, 48.0);
        let mut y = self.take(sched[0]);
        set_f64(&mut y, 1.0 / m.to_f64());
        for &f in &sched {
            let mut yf = self.take_load(f, &y);
            self.give(y);
            let mf = self.take_load(f, m);
            let mut t = self.take(f);
            self.mulf(&mut t, &mf, &yf);
            let mut e = self.take(f);
            e.mag[f] = 1;
            e.sub_assign(&t); // e = 1 − m·y
            let mut d = self.take(f);
            self.mul_tiny(&mut d, &yf, &e);
            yf.add_assign(&d);
            self.give(mf);
            self.give(t);
            self.give(e);
            self.give(d);
            y = yf;
        }
        y
    }

    /// `1/√m` für m ∈ [1/4, 1) bei `wf` Nachkomma-Limbs.
    fn rsqrt_norm(&mut self, m: &Fixed, wf: usize) -> Fixed {
        let sched = schedule(wf, 48.0);
        let mut y = self.take(sched[0]);
        set_f64(&mut y, 1.0 / m.to_f64().sqrt());
        for &f in &sched {
            let mut yf = self.take_load(f, &y);
            self.give(y);
            let mf = self.take_load(f, m);
            let mut y2 = self.take(f);
            self.sqrf(&mut y2, &yf);
            let mut t = self.take(f);
            self.mulf(&mut t, &mf, &y2);
            let mut e = self.take(f);
            e.mag[f] = 1;
            e.sub_assign(&t); // e = 1 − m·y²
            let mut d = self.take(f);
            self.mul_tiny(&mut d, &yf, &e);
            scale2(&mut d, -1);
            yf.add_assign(&d); // y ← y + y·e/2
            self.give(mf);
            self.give(y2);
            self.give(t);
            self.give(e);
            self.give(d);
            y = yf;
        }
        y
    }

    /// Normiert `a ≠ 0`: (m, s) mit |a| = m·2^s, m ∈ [1/2, 1) bei `w` Limbs (Betrag).
    fn normalize(&mut self, a: &Fixed, w: usize) -> (Fixed, i64) {
        let mut m = self.take_load(w, a);
        m.neg = false;
        let s = mag_exp(&m);
        scale2(&mut m, -s);
        (m, s)
    }

    /// `1/a` bei der Präzision von `a`.
    pub(crate) fn recip_w(&mut self, a: &Fixed) -> Option<Fixed> {
        if a.is_zero() {
            return None;
        }
        let w = a.frac();
        let (m, s) = self.normalize(a, w);
        let mut y = self.recip_norm(&m, w);
        self.give(m);
        if !scale2(&mut y, -s) {
            self.give(y);
            return None;
        }
        y.neg = a.neg && !y.is_zero();
        Some(y)
    }

    /// `a/b` bei der Präzision von `a` (Karp–Markstein im letzten Schritt).
    pub(crate) fn div_w(&mut self, a: &Fixed, b: &Fixed) -> Option<Fixed> {
        let w = a.frac();
        if b.is_zero() {
            return None;
        }
        if a.is_zero() {
            return Some(self.take(w));
        }
        let (ma, sa) = self.normalize(a, w);
        let (mb, sb) = self.normalize(b, w);
        let sched = schedule(w, 48.0);
        let mut q = self.take(w);
        if sched.len() < 2 {
            let y = self.recip_norm(&mb, w);
            self.mulf(&mut q, &ma, &y);
            self.give(y);
        } else {
            let yh = self.recip_norm(&mb, sched[sched.len() - 2]);
            let y = self.take_load(w, &yh);
            self.give(yh);
            self.mulf(&mut q, &ma, &y); // q0
            let mut t = self.take(w);
            self.mulf(&mut t, &mb, &q);
            let mut r = self.take(w);
            r.set_sub(&ma, &t); // r = a − b·q0 (klein)
            self.mul_tiny(&mut t, &y, &r);
            q.add_assign(&t);
            self.give(y);
            self.give(t);
            self.give(r);
        }
        self.give(ma);
        self.give(mb);
        if !scale2(&mut q, sa - sb) {
            self.give(q);
            return None;
        }
        q.neg = (a.neg != b.neg) && !q.is_zero();
        Some(q)
    }

    /// Normiert `a > 0` für Wurzeln: (m, s) mit a = m·2^s, s gerade, m ∈ [1/4, 1).
    fn normalize_even(&mut self, a: &Fixed, w: usize) -> (Fixed, i64) {
        let mut m = self.take_load(w, a);
        m.neg = false;
        let mut s = mag_exp(&m);
        if s.rem_euclid(2) == 1 {
            s += 1;
        }
        scale2(&mut m, -s);
        (m, s)
    }

    /// `√a` (a ≥ 0) bei der Präzision von `a`.
    pub(crate) fn sqrt_w(&mut self, a: &Fixed) -> Option<Fixed> {
        let w = a.frac();
        if a.is_negative() {
            return None;
        }
        if a.is_zero() {
            return Some(self.take(w));
        }
        let (m, s) = self.normalize_even(a, w);
        let sched = schedule(w, 48.0);
        let mut out = self.take(w);
        if sched.len() < 2 {
            let y = self.rsqrt_norm(&m, w);
            self.mulf(&mut out, &m, &y);
            self.give(y);
        } else {
            let yh = self.rsqrt_norm(&m, sched[sched.len() - 2]);
            let y = self.take_load(w, &yh);
            self.give(yh);
            self.mulf(&mut out, &m, &y); // s0 = m·y
            let mut t = self.take(w);
            self.sqrf(&mut t, &out);
            let mut e = self.take(w);
            e.set_sub(&m, &t); // m − s0²
            self.mul_tiny(&mut t, &y, &e);
            scale2(&mut t, -1);
            out.add_assign(&t);
            self.give(y);
            self.give(t);
            self.give(e);
        }
        self.give(m);
        scale2(&mut out, s / 2);
        Some(out)
    }

    /// `1/√a` (a > 0) bei der Präzision von `a`.
    pub(crate) fn rsqrt_w(&mut self, a: &Fixed) -> Option<Fixed> {
        let w = a.frac();
        if a.is_negative() || a.is_zero() {
            return None;
        }
        let (m, s) = self.normalize_even(a, w);
        let mut y = self.rsqrt_norm(&m, w);
        self.give(m);
        if !scale2(&mut y, -s / 2) {
            self.give(y);
            return None;
        }
        Some(y)
    }

    // -- ln, atan2, sinh/cosh -------------------------------------------------

    /// `ln x` (x > 0) bei der Präzision von `x`.
    pub(crate) fn ln_w(&mut self, x: &Fixed) -> Option<Fixed> {
        let w = x.frac();
        if x.is_negative() || x.is_zero() {
            return None;
        }
        let (mut m, mut s) = self.normalize(x, w);
        // m ∈ [1/√2, √2)
        if m.mag[w - 1] < 0xB504_F333_F9DE_6484 {
            scale2(&mut m, 1);
            s -= 1;
        }
        let sched = schedule(w, 48.0);
        let mut y = self.take(sched[0]);
        set_f64(&mut y, m.to_f64().ln());
        for &f in &sched {
            let mut yf = self.take_load(f, &y);
            self.give(y);
            let mf = self.take_load(f, &m);
            let mut ny = self.take_load(f, &yf);
            ny.negate();
            let (mut e, k) = self.exp_w(&ny).expect("ln: |y| klein");
            scale2(&mut e, k);
            let mut t = self.take(f);
            self.mulf(&mut t, &mf, &e);
            let mut one = self.take(f);
            one.mag[f] = 1;
            t.sub_assign(&one);
            yf.add_assign(&t); // y ← y + m·e^(−y) − 1
            self.give(mf);
            self.give(ny);
            self.give(e);
            self.give(t);
            self.give(one);
            y = yf;
        }
        self.give(m);
        if s != 0 {
            let mut t = self.take(w + 1);
            self.load_ln2(&mut t);
            t.mul_small(s.unsigned_abs());
            t.neg = s < 0;
            let tw = self.take_load(w, &t);
            y.add_assign(&tw);
            self.give(t);
            self.give(tw);
        }
        Some(y)
    }

    /// `atan2(y, x)` ∈ (−π, π] (Hauptwert; atan2(0, x < 0) = π, atan2(0, 0) = 0) bei der
    /// Präzision von `y`.
    pub(crate) fn atan2_w(&mut self, y: &Fixed, x: &Fixed) -> Fixed {
        let w = y.frac();
        let mut out = self.take(w);
        if y.is_zero() {
            if x.is_negative() {
                self.load_pi(&mut out);
            }
            return out;
        }
        if x.is_zero() {
            self.load_pi(&mut out);
            scale2(&mut out, -1);
            out.neg = y.neg;
            return out;
        }
        // gemeinsame Normierung (atan2 ist skaleninvariant)
        let mut xs = self.take_load(w, x);
        let mut ys = self.take_load(w, y);
        let s = mag_exp(&xs).max(mag_exp(&ys));
        scale2(&mut xs, -s);
        scale2(&mut ys, -s);
        // 1/r mit halber Präzision (die Korrektur ist klein)
        let fh = (w / 2 + 2).min(w);
        let mut r2 = self.take(fh);
        let xh = self.take_load(fh, &xs);
        let yh = self.take_load(fh, &ys);
        let mut t = self.take(fh);
        self.sqrf(&mut r2, &xh);
        self.sqrf(&mut t, &yh);
        r2.add_assign(&t);
        let rinv = self.rsqrt_w(&r2).expect("atan2: r > 0");
        self.give(r2);
        self.give(xh);
        self.give(yh);
        self.give(t);
        let sched = schedule(w, 48.0);
        let mut th = self.take(sched[0]);
        set_f64(&mut th, ys.to_f64().atan2(xs.to_f64()));
        for &f in &sched {
            let mut tf = self.take_load(f, &th);
            self.give(th);
            let (s, c) = self.sincos_w(&tf).expect("atan2: |θ| ≤ π");
            let yf = self.take_load(f, &ys);
            let xf = self.take_load(f, &xs);
            let mut a = self.take(f);
            let mut b = self.take(f);
            self.mulf(&mut a, &yf, &c);
            self.mulf(&mut b, &xf, &s);
            a.sub_assign(&b); // y cos θ − x sin θ = r sin(θ* − θ)
            let rf = self.take_load(f, &rinv);
            self.mul_tiny(&mut b, &rf, &a);
            tf.add_assign(&b);
            for v in [s, c, yf, xf, a, b, rf] {
                self.give(v);
            }
            th = tf;
        }
        self.give(xs);
        self.give(ys);
        self.give(rinv);
        // Hauptwert: höchstens π
        let mut pi = self.take(w);
        self.load_pi(&mut pi);
        if !th.neg && th.cmp_abs(&pi) == Ordering::Greater {
            th.set(&pi);
        }
        self.give(pi);
        self.give(out);
        th
    }

    /// `(sinh x, cosh x)` bei der Präzision von `x`; `None` bei |x| > ≈ 43.
    pub(crate) fn sinh_cosh_w(&mut self, x: &Fixed) -> Option<(Fixed, Fixed)> {
        let w = x.frac();
        let mut ax = self.take_load(w, x);
        ax.neg = false;
        let r = self.exp_w(&ax);
        self.give(ax);
        let (m, k) = r?;
        if k > 62 {
            self.give(m);
            return None;
        }
        let inv = self.recip_w(&m).expect("exp > 0");
        let mut e = m;
        scale2(&mut e, k);
        let mut ei = inv;
        scale2(&mut ei, -k);
        let mut ch = self.take(w);
        ch.set_add(&e, &ei);
        scale2(&mut ch, -1);
        let mut sh = self.take(w);
        sh.set_sub(&e, &ei);
        scale2(&mut sh, -1);
        sh.neg = x.neg && !sh.is_zero();
        self.give(e);
        self.give(ei);
        Some((sh, ch))
    }

    // -- öffentliche Schnittstelle (Zielpräzision F) --------------------------

    fn arg(&mut self, x: &Fixed) -> Fixed {
        let w = self.wp();
        self.take_load(w, x)
    }

    /// `1/a`; `None` für a = 0 oder Überlauf.
    pub fn recip(&mut self, a: &Fixed) -> Option<Fixed> {
        let aw = self.arg(a);
        let r = self.recip_w(&aw);
        self.give(aw);
        r.map(|v| self.finish(v))
    }

    /// `a/b`; `None` für b = 0 oder Überlauf.
    pub fn div(&mut self, a: &Fixed, b: &Fixed) -> Option<Fixed> {
        let aw = self.arg(a);
        let bw = self.arg(b);
        let r = self.div_w(&aw, &bw);
        self.give(aw);
        self.give(bw);
        r.map(|v| self.finish(v))
    }

    /// `√a`; `None` für a < 0.
    pub fn sqrt(&mut self, a: &Fixed) -> Option<Fixed> {
        let aw = self.arg(a);
        let r = self.sqrt_w(&aw);
        self.give(aw);
        r.map(|v| self.finish(v))
    }

    /// `1/√a`; `None` für a ≤ 0 oder Überlauf.
    pub fn rsqrt(&mut self, a: &Fixed) -> Option<Fixed> {
        let aw = self.arg(a);
        let r = self.rsqrt_w(&aw);
        self.give(aw);
        r.map(|v| self.finish(v))
    }

    /// `e^x`; `None` bei Überlauf (x ≥ ≈ 44,3).
    pub fn exp(&mut self, x: &Fixed) -> Option<Fixed> {
        let (mut m, k) = self.exp_parts_w(x)?;
        if !scale2(&mut m, k) {
            self.give(m);
            return None;
        }
        Some(self.finish(m))
    }

    fn exp_parts_w(&mut self, x: &Fixed) -> Option<(Fixed, i64)> {
        let xw = self.arg(x);
        let r = self.exp_w(&xw);
        self.give(xw);
        r
    }

    /// `e^x = m·2^k` mit m ∈ [0,7; 1,42] (F Nachkomma-Limbs, volle relative Genauigkeit auch
    /// für sehr große oder kleine Ergebnisse); `None` für |x| ≥ 4·10^18.
    pub fn exp_parts(&mut self, x: &Fixed) -> Option<(Fixed, i64)> {
        let (m, k) = self.exp_parts_w(x)?;
        Some((self.finish(m), k))
    }

    /// `ln x`; `None` für x ≤ 0.
    pub fn ln(&mut self, x: &Fixed) -> Option<Fixed> {
        let xw = self.arg(x);
        let r = self.ln_w(&xw);
        self.give(xw);
        r.map(|v| self.finish(v))
    }

    /// `(sin x, cos x)`; `None` für |x| ≥ 4·10^18.
    pub fn sin_cos(&mut self, x: &Fixed) -> Option<(Fixed, Fixed)> {
        let xw = self.arg(x);
        let r = self.sincos_w(&xw);
        self.give(xw);
        let (s, c) = r?;
        Some((self.finish(s), self.finish(c)))
    }

    /// `sin x`.
    pub fn sin(&mut self, x: &Fixed) -> Option<Fixed> {
        self.sin_cos(x).map(|v| v.0)
    }

    /// `cos x`.
    pub fn cos(&mut self, x: &Fixed) -> Option<Fixed> {
        self.sin_cos(x).map(|v| v.1)
    }

    /// `(sinh x, cosh x)`; `None` bei Überlauf (|x| > ≈ 43).
    pub fn sinh_cosh(&mut self, x: &Fixed) -> Option<(Fixed, Fixed)> {
        let xw = self.arg(x);
        let r = self.sinh_cosh_w(&xw);
        self.give(xw);
        let (s, c) = r?;
        Some((self.finish(s), self.finish(c)))
    }

    /// `atan2(y, x)` ∈ (−π, π] (Hauptwert, atan2(0, 0) = 0).
    pub fn atan2(&mut self, y: &Fixed, x: &Fixed) -> Fixed {
        let yw = self.arg(y);
        let xw = self.arg(x);
        let r = self.atan2_w(&yw, &xw);
        self.give(yw);
        self.give(xw);
        self.finish(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_and_division() {
        let mut v = vec![0x8000_0000_0000_0001u64, 3, 0];
        assert!(shl_bits(&mut v, 65));
        assert_eq!(v, vec![0, 2, 7]);
        shr_bits(&mut v, 65);
        assert_eq!(v, vec![0x8000_0000_0000_0001, 3, 0]);
        let mut w = vec![u64::MAX, u64::MAX];
        assert!(!shl_bits(&mut w, 1));
        let mut d = vec![0u64, 0, 10];
        let r = div_1(&mut d, 3);
        assert_eq!(r, 1);
        assert_eq!(d[2], 3);
        assert_eq!(bit_len(&[0, 1]), 65);
        let s = schedule(55, 48.0);
        assert_eq!(*s.last().unwrap(), 55);
        assert!(s.windows(2).all(|p| p[0] <= p[1]));
        assert_eq!(schedule(1, 48.0), vec![1]);
    }

    #[test]
    fn set_f64_matches_from_f64() {
        for &v in &[1.0, -0.75, 3.25, 1e-30, -2.5e10, 0.1] {
            let mut x = Fixed::zero(3);
            set_f64(&mut x, v);
            assert_eq!(x, Fixed::from_f64(v, 3), "{v}");
        }
    }

    #[test]
    fn constants_small() {
        let pi = pi_fixed(2);
        assert!((pi.to_f64() - std::f64::consts::PI).abs() < 1e-15);
        let l = ln2_fixed(2);
        assert!((l.to_f64() - std::f64::consts::LN_2).abs() < 1e-15);
    }

    #[test]
    fn quick_values() {
        let mut e = Elem::new(3);
        let x = Fixed::from_f64(0.7, 3);
        assert!((e.exp(&x).unwrap().to_f64() - 0.7f64.exp()).abs() < 1e-15);
        let (s, c) = e.sin_cos(&x).unwrap();
        assert!((s.to_f64() - 0.7f64.sin()).abs() < 1e-15);
        assert!((c.to_f64() - 0.7f64.cos()).abs() < 1e-15);
        assert!((e.ln(&x).unwrap().to_f64() - 0.7f64.ln()).abs() < 1e-15);
        assert!((e.recip(&x).unwrap().to_f64() - 1.0 / 0.7).abs() < 1e-15);
        assert!((e.sqrt(&x).unwrap().to_f64() - 0.7f64.sqrt()).abs() < 1e-15);
        let y = Fixed::from_f64(-1.3, 3);
        assert!((e.atan2(&y, &x).to_f64() - (-1.3f64).atan2(0.7)).abs() < 1e-15);
        assert!((e.div(&y, &x).unwrap().to_f64() - (-1.3 / 0.7)).abs() < 1e-15);
    }
}
