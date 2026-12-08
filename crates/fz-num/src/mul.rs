//! Multiplication algorithms on equal-length natural numbers:
//! - Karatsuba (subtractive variant) for full products and squares,
//! - Toom-3 (evaluation points 0, 1, -1, -2, inf; interpolation sequence after
//!   Bodrato 2007) for full products and squares,
//! - Mulders' short product (high half) for products and squares.
//!
//! Sources: Knuth TAOCP 4.3.3, Brent/Zimmermann "Modern Computer Arithmetic"
//! (Alg. 1.2/1.3, Sec. 3.3 short products), Bodrato "Towards Optimal Toom-Cook
//! Multiplication ..." (WAIFI 2007), Mulders "On Short Multiplications and
//! Divisions" (AAECC 2000).

use crate::limbs::*;
use core::cmp::Ordering;

/// Tunable thresholds (in limbs). `n < kara_mul` -> schoolbook etc.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub kara_mul: usize,
    pub kara_sqr: usize,
    pub toom3_mul: usize,
    pub toom3_sqr: usize,
    /// below this size the high short product uses the truncated schoolbook,
    /// above it Mulders' recursion
    pub mulders_mul: usize,
    pub mulders_sqr: usize,
    /// Mulders split: k = ceil(beta * n) limbs go into the full product
    pub beta: f64,
}

impl Default for Params {
    /// Thresholds for the kernel that is actually used (ADX or portable).
    fn default() -> Self {
        if crate::limbs::asm_enabled() { PARAMS_ADX } else { PARAMS_PORTABLE }
    }
}

/// Thresholds for the portable u128 kernels (K1 `tune`, measured on a loaded machine,
/// not re-measured; only used on CPUs without BMI2/ADX or with `FZ_NO_ASM=1`).
pub const PARAMS_PORTABLE: Params = Params {
    kara_mul: 24,
    kara_sqr: 32,
    toom3_mul: 160,
    toom3_sqr: 200,
    mulders_mul: 64,
    mulders_sqr: 100,
    beta: 0.70,
};

/// Thresholds for the BMI2/ADX kernel: final K1 values (`docs/messungen/k1-bignum.md`, section 4).
/// - Karatsuba square from 96 limbs (K1: schoolbook still ~10 % faster at 64 limbs; the fz-num
///   sweep `tune_thresholds` (ignored test) puts the crossover at 96–112 limbs).
/// - Mulders square from ~400 limbs (at 301 limbs the truncated schoolbook square still wins).
pub const PARAMS_ADX: Params = Params {
    kara_mul: 48,
    kara_sqr: 96,
    toom3_mul: 200,
    toom3_sqr: 256,
    mulders_mul: 200,
    mulders_sqr: 400,
    beta: 0.65,
};

/// Alias used by tests: the portable thresholds.
pub const DEFAULT_PARAMS: Params = PARAMS_PORTABLE;

/// Generous scratch size for any routine in this module on n-limb inputs.
pub fn scratch_len(n: usize) -> usize {
    16 * n + 512
}

// ---------------------------------------------------------------------------
// helpers

/// r = |x - y| where x.len() == r.len() >= y.len(); returns true if x < y.
fn abs_diff_padded(r: &mut [u64], x: &[u64], y: &[u64]) -> bool {
    let h = y.len();
    let x_hi_zero = x[h..].iter().all(|&v| v == 0);
    if x_hi_zero && cmp_n(&x[..h], y) == Ordering::Less {
        sub_n(&mut r[..h], y, &x[..h]);
        r[h..].fill(0);
        true
    } else {
        let borrow = sub_n(&mut r[..h], &x[..h], y);
        r[h..].copy_from_slice(&x[h..]);
        if borrow {
            dec(&mut r[h..]);
        }
        false
    }
}

// ---------------------------------------------------------------------------
// full products

/// r = a * b, a.len() == b.len() == n, r.len() == 2n.
pub fn mul_n(r: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    debug_assert_eq!(b.len(), n);
    debug_assert_eq!(r.len(), 2 * n);
    if n < p.kara_mul.max(8) {
        mul_basecase(r, a, b);
    } else if n >= p.toom3_mul.max(24) {
        toom3_mul(r, a, b, s, p);
    } else {
        kara_mul(r, a, b, s, p);
    }
}

/// r = a^2, r.len() == 2 * a.len().
pub fn sqr_n(r: &mut [u64], a: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    debug_assert_eq!(r.len(), 2 * n);
    if n < p.kara_sqr.max(8) {
        sqr_basecase(r, a);
    } else if n >= p.toom3_sqr.max(24) {
        toom3_sqr(r, a, s, p);
    } else {
        kara_sqr(r, a, s, p);
    }
}

fn kara_mul(r: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    let m = n.div_ceil(2);
    let (a0, a1) = a.split_at(m);
    let (b0, b1) = b.split_at(m);
    {
        let (r0, r2) = r.split_at_mut(2 * m);
        mul_n(r0, a0, b0, s, p);
        mul_n(r2, a1, b1, s, p);
    }
    let (da, s) = s.split_at_mut(m);
    let (db, s) = s.split_at_mut(m);
    let (prod, s) = s.split_at_mut(2 * m);
    let (t, s) = s.split_at_mut(2 * m + 1);
    let sa = abs_diff_padded(da, a0, a1);
    let sb = abs_diff_padded(db, b0, b1);
    mul_n(prod, da, db, s, p);
    // middle = a0 b1 + a1 b0 = a0 b0 + a1 b1 - (a0 - a1)(b0 - b1)
    t[..2 * m].copy_from_slice(&r[..2 * m]);
    t[2 * m] = 0;
    add_assign(t, &r[2 * m..]);
    if sa == sb {
        sub_assign(t, prod);
    } else {
        add_assign(t, prod);
    }
    add_assign(&mut r[m..], t);
}

fn kara_sqr(r: &mut [u64], a: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    let m = n.div_ceil(2);
    let (a0, a1) = a.split_at(m);
    {
        let (r0, r2) = r.split_at_mut(2 * m);
        sqr_n(r0, a0, s, p);
        sqr_n(r2, a1, s, p);
    }
    let (da, s) = s.split_at_mut(m);
    let (prod, s) = s.split_at_mut(2 * m);
    let (t, s) = s.split_at_mut(2 * m + 1);
    abs_diff_padded(da, a0, a1);
    sqr_n(prod, da, s, p);
    t[..2 * m].copy_from_slice(&r[..2 * m]);
    t[2 * m] = 0;
    add_assign(t, &r[2 * m..]);
    sub_assign(t, prod);
    add_assign(&mut r[m..], t);
}

// ---------------------------------------------------------------------------
// Toom-3 with signed (sign-magnitude) intermediates.

/// A signed magnitude stored in a fixed-length slice.
struct SVal<'a> {
    neg: bool,
    m: &'a mut [u64],
}

/// r = x + y (signed), all slices of equal length, no overflow assumed.
fn s_add(r: &mut [u64], rn: &mut bool, x: &[u64], xn: bool, y: &[u64], yn: bool) {
    if xn == yn {
        let c = add_n(r, x, y);
        debug_assert!(!c);
        *rn = xn;
    } else if cmp_n(x, y) != Ordering::Less {
        sub_n(r, x, y);
        *rn = xn;
    } else {
        sub_n(r, y, x);
        *rn = yn;
    }
    if r.iter().all(|&v| v == 0) {
        *rn = false;
    }
}

/// x += sign*y in place (x, y equal length).
fn s_add_assign(x: &mut SVal<'_>, y: &[u64], yn: bool) {
    if x.neg == yn {
        let c = add_assign(x.m, y);
        debug_assert!(!c);
    } else if cmp_n(x.m, y) != Ordering::Less {
        sub_assign(x.m, y);
    } else {
        // x = y - x
        let mut borrow = false;
        for i in 0..y.len() {
            let (d1, b1) = y[i].overflowing_sub(x.m[i]);
            let (d2, b2) = d1.overflowing_sub(borrow as u64);
            x.m[i] = d2;
            borrow = b1 | b2;
        }
        debug_assert!(!borrow);
        x.neg = yn;
    }
    if x.m.iter().all(|&v| v == 0) {
        x.neg = false;
    }
}

/// exact division by 3 in place (Jebelean / Hensel style: multiply by 3^-1 mod 2^64)
fn divexact_3(x: &mut [u64]) {
    const INV3: u64 = 0xAAAA_AAAA_AAAA_AAAB; // 3 * INV3 == 1 mod 2^64
    let mut borrow = 0u64;
    for v in x.iter_mut() {
        let (t, b) = v.overflowing_sub(borrow);
        let q = t.wrapping_mul(INV3);
        *v = q;
        // borrow for next limb = high part of q*3 plus b
        let hi = ((q as u128 * 3) >> 64) as u64;
        borrow = hi + b as u64;
    }
    debug_assert_eq!(borrow, 0);
}

fn shr1(x: &mut [u64]) {
    let mut c = 0u64;
    for v in x.iter_mut().rev() {
        let nc = *v & 1;
        *v = (*v >> 1) | (c << 63);
        c = nc;
    }
    debug_assert_eq!(c, 0, "shr1 of odd value in exact Toom interpolation");
}

/// write value (len <= dst.len()) into dst, zero-padded
fn put(dst: &mut [u64], src: &[u64]) {
    dst[..src.len()].copy_from_slice(src);
    dst[src.len()..].fill(0);
}

/// Evaluate a = a0 + a1 x + a2 x^2 at 1, -1, -2 into k+1-limb buffers.
/// Returns signs (p1 >= 0 always, pm1, pm2).
fn toom3_eval(a: &[u64], k: usize, p1: &mut [u64], pm1: &mut [u64], pm2: &mut [u64], tmp: &mut [u64]) -> (bool, bool) {
    let a0 = &a[..k];
    let a1 = &a[k..2 * k];
    let a2 = &a[2 * k..];
    // tmp = a0 + a2 (k+1 limbs)
    put(tmp, a0);
    add_assign(tmp, a2);
    // p1 = tmp + a1
    p1.copy_from_slice(tmp);
    add_assign(p1, a1);
    // pm1 = tmp - a1 (signed): start with -a1, add tmp
    put(pm1, a1);
    let neg1 = {
        let mut v = SVal { neg: true, m: pm1 };
        s_add_assign(&mut v, tmp, false);
        v.neg
    };
    // pm2 = 2*(pm1 + a2) - a0
    put(pm2, a2);
    let mut v = SVal { neg: false, m: pm2 };
    s_add_assign(&mut v, pm1, neg1);
    let c = shl1_in_place(v.m);
    debug_assert_eq!(c, 0);
    put(tmp, a0);
    s_add_assign(&mut v, tmp, true);
    (neg1, v.neg)
}

fn toom3_interp(r: &mut [u64], k: usize, n: usize, r0: &[u64], r1: &mut [u64], rm1: &mut [u64], rm2: &mut [u64], rinf: &[u64], sm1: bool, sm2: bool, w: &mut [u64]) {
    // all of r1, rm1, rm2 have length L = 2k+2; signs: r1 >= 0
    let l = 2 * k + 2;
    // r3 = (rm2 - r1) / 3
    let (r3, w) = w.split_at_mut(l);
    let (r2, w) = w.split_at_mut(l);
    let (tmp, _) = w.split_at_mut(l);
    let mut s3 = false;
    s_add(r3, &mut s3, rm2, sm2, r1, true);
    divexact_3(r3);
    // r1 = (r1 - rm1) / 2
    let mut s1 = false;
    s_add(tmp, &mut s1, r1, false, rm1, !sm1);
    shr1(tmp);
    r1.copy_from_slice(tmp);
    // r2 = rm1 - r0
    put(tmp, r0);
    let mut s2 = false;
    s_add(r2, &mut s2, rm1, sm1, tmp, true);
    // r3 = (r2 - r3)/2 + 2 rinf
    let neg_r3 = !s3;
    s_add(tmp, &mut s3, r2, s2, r3, neg_r3);
    shr1(tmp);
    r3.copy_from_slice(tmp);
    put(tmp, rinf);
    shl1_in_place(tmp);
    {
        let mut v = SVal { neg: s3, m: r3 };
        s_add_assign(&mut v, tmp, false);
        s3 = v.neg;
    }
    // r2 = r2 + r1 - rinf
    {
        let mut v = SVal { neg: s2, m: r2 };
        s_add_assign(&mut v, r1, s1);
        put(tmp, rinf);
        s_add_assign(&mut v, tmp, true);
        s2 = v.neg;
    }
    // r1 = r1 - r3
    {
        let mut v = SVal { neg: s1, m: r1 };
        s_add_assign(&mut v, r3, !s3);
        s1 = v.neg;
    }
    debug_assert!(!s1 && !s2 && !s3, "Toom-3 coefficients must be nonnegative");
    // result = r0 + r1 B^k + r2 B^2k + r3 B^3k + rinf B^4k
    r[..2 * k].copy_from_slice(r0);
    r[4 * k..].copy_from_slice(&rinf[..2 * n - 4 * k]);
    r[2 * k..4 * k].fill(0);
    let rl = r.len();
    add_assign(&mut r[k..], &r1[..l.min(rl - k)]);
    add_assign_trunc(&mut r[2 * k..], r2);
    add_assign_trunc(&mut r[3 * k..], r3);
}

/// r += a where a may be longer than r, provided the extra limbs are zero.
fn add_assign_trunc(r: &mut [u64], a: &[u64]) {
    let len = a.len().min(r.len());
    debug_assert!(a[len..].iter().all(|&v| v == 0));
    add_assign(r, &a[..len]);
}

fn toom3_mul(r: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    let k = n.div_ceil(3);
    let h = n - 2 * k; // size of top part (1..=k)
    debug_assert!(h >= 1);
    let l = 2 * k + 2;
    let (pa1, s) = s.split_at_mut(k + 1);
    let (pam1, s) = s.split_at_mut(k + 1);
    let (pam2, s) = s.split_at_mut(k + 1);
    let (pb1, s) = s.split_at_mut(k + 1);
    let (pbm1, s) = s.split_at_mut(k + 1);
    let (pbm2, s) = s.split_at_mut(k + 1);
    let (tmp, s) = s.split_at_mut(k + 1);
    let (r1, s) = s.split_at_mut(l);
    let (rm1, s) = s.split_at_mut(l);
    let (rm2, s) = s.split_at_mut(l);
    let (r0, s) = s.split_at_mut(2 * k);
    let (rinf, s) = s.split_at_mut(2 * k);
    let (sa1, sa2) = toom3_eval(a, k, pa1, pam1, pam2, tmp);
    let (sb1, sb2) = toom3_eval(b, k, pb1, pbm1, pbm2, tmp);
    mul_n(r0, &a[..k], &b[..k], s, p);
    mul_n(&mut rinf[..2 * h], &a[2 * k..], &b[2 * k..], s, p);
    rinf[2 * h..].fill(0);
    mul_n(r1, pa1, pb1, s, p);
    mul_n(rm1, pam1, pbm1, s, p);
    mul_n(rm2, pam2, pbm2, s, p);
    toom3_interp(r, k, n, r0, r1, rm1, rm2, rinf, sa1 != sb1, sa2 != sb2, s);
}

fn toom3_sqr(r: &mut [u64], a: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    let k = n.div_ceil(3);
    let h = n - 2 * k;
    debug_assert!(h >= 1);
    let l = 2 * k + 2;
    let (pa1, s) = s.split_at_mut(k + 1);
    let (pam1, s) = s.split_at_mut(k + 1);
    let (pam2, s) = s.split_at_mut(k + 1);
    let (tmp, s) = s.split_at_mut(k + 1);
    let (r1, s) = s.split_at_mut(l);
    let (rm1, s) = s.split_at_mut(l);
    let (rm2, s) = s.split_at_mut(l);
    let (r0, s) = s.split_at_mut(2 * k);
    let (rinf, s) = s.split_at_mut(2 * k);
    toom3_eval(a, k, pa1, pam1, pam2, tmp);
    sqr_n(r0, &a[..k], s, p);
    sqr_n(&mut rinf[..2 * h], &a[2 * k..], s, p);
    rinf[2 * h..].fill(0);
    sqr_n(r1, pa1, s, p);
    sqr_n(rm1, pam1, s, p);
    sqr_n(rm2, pam2, s, p);
    toom3_interp(r, k, n, r0, r1, rm1, rm2, rinf, false, false, s);
}

// ---------------------------------------------------------------------------
// short (high-half) products after Mulders

fn mulders_split(n: usize, beta: f64) -> (usize, usize) {
    let k = ((n as f64 * beta).ceil() as usize).max(n.div_ceil(2)).min(n - 1);
    (k, n - k)
}

/// out (n limbs) ~ floor(a*b / B^n), never larger than the exact value.
/// Error (in units of the last limb) grows slowly with n, see tests.
pub fn mulhi_n(out: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    debug_assert_eq!(b.len(), n);
    debug_assert_eq!(out.len(), n);
    if n < p.mulders_mul.max(4) {
        let g = 2.min(n);
        let (t, _) = s.split_at_mut(n + g);
        mul_short_basecase(t, a, b, n - g);
        out.copy_from_slice(&t[g..g + n]);
        return;
    }
    let (k, l) = mulders_split(n, p.beta);
    let (full, s) = s.split_at_mut(2 * k);
    mul_n(full, &a[l..], &b[l..], s, p);
    out.copy_from_slice(&full[k - l..]);
    let (t, s) = s.split_at_mut(l);
    mulhi_n(t, &a[n - l..], &b[..l], s, p);
    let c1 = add_assign(out, t);
    mulhi_n(t, &a[..l], &b[n - l..], s, p);
    let c2 = add_assign(out, t);
    debug_assert!(!c1 && !c2);
}

/// out (n limbs) ~ floor(a^2 / B^n), never larger than the exact value.
pub fn sqrhi_n(out: &mut [u64], a: &[u64], s: &mut [u64], p: &Params) {
    let n = a.len();
    debug_assert_eq!(out.len(), n);
    if n < p.mulders_sqr.max(4) {
        let g = 2.min(n);
        let (t, _) = s.split_at_mut(n + g);
        sqr_short_basecase(t, a, n - g);
        out.copy_from_slice(&t[g..g + n]);
        return;
    }
    let (k, l) = mulders_split(n, p.beta);
    let (full, s) = s.split_at_mut(2 * k);
    sqr_n(full, &a[l..], s, p);
    out.copy_from_slice(&full[k - l..]);
    let (t, s) = s.split_at_mut(l);
    mulhi_n(t, &a[n - l..], &a[..l], s, p);
    let c1 = add_assign(out, t);
    let c2 = add_assign(out, t);
    debug_assert!(!c1 && !c2);
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn rnd(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    fn params_small() -> Params {
        Params { kara_mul: 8, kara_sqr: 8, toom3_mul: 30, toom3_sqr: 30, mulders_mul: 6, mulders_sqr: 6, beta: 0.7 }
    }

    #[test]
    fn karatsuba_toom_match_basecase() {
        let mut st = 3u64;
        for &p in &[params_small(), Params { toom3_mul: usize::MAX, toom3_sqr: usize::MAX, ..params_small() }, DEFAULT_PARAMS] {
            for n in (1..140).chain([200, 333, 500]) {
                for rep in 0..3 {
                    let a: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut st) }).collect();
                    let b: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut st) }).collect();
                    let mut s = vec![0; scratch_len(n)];
                    let mut r1 = vec![0; 2 * n];
                    let mut r2 = vec![0; 2 * n];
                    mul_basecase(&mut r1, &a, &b);
                    mul_n(&mut r2, &a, &b, &mut s, &p);
                    assert_eq!(r1, r2, "mul n={n} {p:?}");
                    sqr_basecase(&mut r1, &a);
                    sqr_n(&mut r2, &a, &mut s, &p);
                    assert_eq!(r1, r2, "sqr n={n} {p:?}");
                }
            }
        }
    }

    #[test]
    fn mulders_error_bound() {
        let mut st = 5u64;
        let p = params_small();
        let mut worst = 0u64;
        for n in (2..120).chain([257, 400]) {
            for rep in 0..3 {
                let a: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut st) }).collect();
                let b: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut st) }).collect();
                let mut s = vec![0; scratch_len(n)];
                let mut full = vec![0; 2 * n];
                let mut hi = vec![0; n];
                let mut d = vec![0; n];
                for sq in [false, true] {
                    if sq {
                        sqr_basecase(&mut full, &a);
                        sqrhi_n(&mut hi, &a, &mut s, &p);
                    } else {
                        mul_basecase(&mut full, &a, &b);
                        mulhi_n(&mut hi, &a, &b, &mut s, &p);
                    }
                    assert!(!sub_n(&mut d, &full[n..], &hi), "short product too large n={n}");
                    assert!(d[1..].iter().all(|&v| v == 0), "error >= 2^64 ulps n={n}");
                    worst = worst.max(d[0]);
                    assert!(d[0] <= 4 * n as u64, "n={n} err={}", d[0]);
                }
            }
        }
        eprintln!("worst Mulders error: {worst} ulps");
    }
}
