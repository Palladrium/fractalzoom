//! Low-level kernels on little-endian u64 limb slices (natural numbers).
//!
//! All routines are written from textbook descriptions (Knuth TAOCP Vol. 2,
//! Brent/Zimmermann "Modern Computer Arithmetic"). Products use u128.

pub type Limb = u64;

#[inline(always)]
pub fn mac(a: u64, b: u64, c: u64, carry: u64) -> (u64, u64) {
    // a*b + c + carry <= (2^64-1)^2 + 2*(2^64-1) = 2^128 - 1 -> no overflow
    let t = (a as u128) * (b as u128) + (c as u128) + (carry as u128);
    (t as u64, (t >> 64) as u64)
}

#[inline(always)]
fn adc(a: u64, b: u64, c: bool) -> (u64, bool) {
    let (s1, c1) = a.overflowing_add(b);
    let (s2, c2) = s1.overflowing_add(c as u64);
    (s2, c1 | c2)
}

#[inline(always)]
fn sbb(a: u64, b: u64, c: bool) -> (u64, bool) {
    let (s1, c1) = a.overflowing_sub(b);
    let (s2, c2) = s1.overflowing_sub(c as u64);
    (s2, c1 | c2)
}

/// r = a + b (equal lengths), returns carry.
#[inline]
pub fn add_n(r: &mut [u64], a: &[u64], b: &[u64]) -> bool {
    debug_assert!(r.len() == a.len() && a.len() == b.len());
    let mut c = false;
    for i in 0..r.len() {
        let (s, c2) = adc(a[i], b[i], c);
        r[i] = s;
        c = c2;
    }
    c
}

/// r = a - b (equal lengths), returns borrow.
#[inline]
pub fn sub_n(r: &mut [u64], a: &[u64], b: &[u64]) -> bool {
    debug_assert!(r.len() == a.len() && a.len() == b.len());
    let mut c = false;
    for i in 0..r.len() {
        let (s, c2) = sbb(a[i], b[i], c);
        r[i] = s;
        c = c2;
    }
    c
}

/// r += a where a.len() <= r.len(); carry propagates through r. Returns final carry.
#[inline]
pub fn add_assign(r: &mut [u64], a: &[u64]) -> bool {
    debug_assert!(a.len() <= r.len());
    let mut c = false;
    for i in 0..a.len() {
        let (s, c2) = adc(r[i], a[i], c);
        r[i] = s;
        c = c2;
    }
    if c { inc(&mut r[a.len()..]) } else { false }
}

/// r -= a where a.len() <= r.len(); returns final borrow.
#[inline]
pub fn sub_assign(r: &mut [u64], a: &[u64]) -> bool {
    debug_assert!(a.len() <= r.len());
    let mut c = false;
    for i in 0..a.len() {
        let (s, c2) = sbb(r[i], a[i], c);
        r[i] = s;
        c = c2;
    }
    if c { dec(&mut r[a.len()..]) } else { false }
}

/// r += 1, returns carry out.
#[inline]
pub fn inc(r: &mut [u64]) -> bool {
    for x in r.iter_mut() {
        let (s, c) = x.overflowing_add(1);
        *x = s;
        if !c {
            return false;
        }
    }
    true
}

/// r -= 1, returns borrow out.
#[inline]
pub fn dec(r: &mut [u64]) -> bool {
    for x in r.iter_mut() {
        let (s, c) = x.overflowing_sub(1);
        *x = s;
        if !c {
            return false;
        }
    }
    true
}

/// Compare equal-length numbers.
#[inline]
pub fn cmp_n(a: &[u64], b: &[u64]) -> core::cmp::Ordering {
    debug_assert_eq!(a.len(), b.len());
    for i in (0..a.len()).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    core::cmp::Ordering::Equal
}

/// r = |a - b| for equal lengths; returns true if a < b.
#[inline]
pub fn abs_diff_n(r: &mut [u64], a: &[u64], b: &[u64]) -> bool {
    if cmp_n(a, b) == core::cmp::Ordering::Less {
        sub_n(r, b, a);
        true
    } else {
        sub_n(r, a, b);
        false
    }
}

/// r = a << 1 (in place allowed via separate call), returns bit shifted out.
#[inline]
pub fn shl1_in_place(r: &mut [u64]) -> u64 {
    let mut c = 0u64;
    for x in r.iter_mut() {
        let nc = *x >> 63;
        *x = (*x << 1) | c;
        c = nc;
    }
    c
}

/// r[..a.len()] = a * b, returns carry limb.
#[inline]
pub fn mul_1(r: &mut [u64], a: &[u64], b: u64) -> u64 {
    let mut carry = 0u64;
    for (ri, &ai) in r.iter_mut().zip(a) {
        let t = (ai as u128) * (b as u128) + carry as u128;
        *ri = t as u64;
        carry = (t >> 64) as u64;
    }
    carry
}

/// r[..a.len()] += a * b, returns carry limb. Uses the BMI2/ADX kernel when
/// available and enabled (runtime dispatch), otherwise portable u128 code.
#[inline]
pub fn addmul_1(r: &mut [u64], a: &[u64], b: u64) -> u64 {
    let n = a.len();
    let r = &mut r[..n];
    #[cfg(target_arch = "x86_64")]
    if n > 0 && asm_enabled() {
        // SAFETY: CPU supports BMI2+ADX (checked), r and a have n valid limbs.
        return unsafe { adx::addmul_1(r.as_mut_ptr(), a.as_ptr(), n, b) };
    }
    addmul_1_rust(r, a, b)
}

/// Portable version of `addmul_1`.
#[inline]
pub fn addmul_1_rust(r: &mut [u64], a: &[u64], b: u64) -> u64 {
    let n = a.len();
    let r = &mut r[..n];
    let mut carry = 0u64;
    for i in 0..n {
        let (lo, hi) = mac(a[i], b, r[i], carry);
        r[i] = lo;
        carry = hi;
    }
    carry
}

// --- runtime dispatch -------------------------------------------------------

use core::sync::atomic::{AtomicU8, Ordering as AO};
/// 0 = not yet detected, 1 = portable code, 2 = BMI2/ADX assembly
static ASM_STATE: AtomicU8 = AtomicU8::new(0);

/// True if the BMI2/ADX kernels are used. Detected once; the environment
/// variable `FZ_NO_ASM=1` forces the portable code (used by the benchmark).
#[inline]
pub fn asm_enabled() -> bool {
    match ASM_STATE.load(AO::Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let on = detect_asm();
            ASM_STATE.store(if on { 2 } else { 1 }, AO::Relaxed);
            on
        }
    }
}

#[cold]
fn detect_asm() -> bool {
    if std::env::var("FZ_NO_ASM").is_ok_and(|v| v == "1") {
        return false;
    }
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("bmi2") && std::arch::is_x86_feature_detected!("adx")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// Force the kernel choice (tests/benchmarks). `true` is ignored if the CPU lacks BMI2/ADX.
pub fn set_asm_enabled(on: bool) {
    let on = on && {
        ASM_STATE.store(0, AO::Relaxed);
        // SAFETY: env var is only consulted in detect_asm; temporarily ignore it
        #[cfg(target_arch = "x86_64")]
        {
            std::arch::is_x86_feature_detected!("bmi2") && std::arch::is_x86_feature_detected!("adx")
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            false
        }
    };
    ASM_STATE.store(if on { 2 } else { 1 }, AO::Relaxed);
}

#[cfg(target_arch = "x86_64")]
pub mod adx {
    //! BMI2/ADX kernel: `mulx` produces the 128-bit product without touching the
    //! flags, `adcx` (carry flag) and `adox` (overflow flag) run two independent
    //! carry chains (Intel white paper "New Instructions Supporting Large Integer
    //! Arithmetic on Intel Architecture Processors", 2012). Loop control uses only
    //! `lea`/`jrcxz`/`jmp`, which leave CF and OF intact.
    use core::arch::asm;

    /// r[0..n] += a[0..n] * b, returns the carry limb. n >= 1.
    /// # Safety
    /// CPU must support BMI2 and ADX; r and a must be valid for n limbs.
    #[inline]
    pub unsafe fn addmul_1(r: *mut u64, a: *const u64, n: usize, b: u64) -> u64 {
        let carry: u64;
        let rem = n & 3;
        let q4 = n - rem;
        unsafe {
            asm!(
                "xor {hi:e}, {hi:e}",               // hi = 0, CF = OF = 0
                "jrcxz 3f",
                "2:",
                "mulx {t1}, {t0}, qword ptr [{ap}]",
                "adcx {t0}, {hi}",
                "adox {t0}, qword ptr [{rp}]",
                "mov qword ptr [{rp}], {t0}",
                "mov {hi}, {t1}",
                "lea {ap}, [{ap} + 8]",
                "lea {rp}, [{rp} + 8]",
                "lea rcx, [rcx - 1]",
                "jrcxz 3f",
                "jmp 2b",
                "3:",
                "mov rcx, {q}",
                "jrcxz 5f",
                "4:",
                "mulx {t1}, {t0}, qword ptr [{ap}]",
                "adcx {t0}, {hi}",
                "adox {t0}, qword ptr [{rp}]",
                "mov qword ptr [{rp}], {t0}",
                "mulx {hi}, {t2}, qword ptr [{ap} + 8]",
                "adcx {t2}, {t1}",
                "adox {t2}, qword ptr [{rp} + 8]",
                "mov qword ptr [{rp} + 8], {t2}",
                "mulx {t1}, {t0}, qword ptr [{ap} + 16]",
                "adcx {t0}, {hi}",
                "adox {t0}, qword ptr [{rp} + 16]",
                "mov qword ptr [{rp} + 16], {t0}",
                "mulx {hi}, {t2}, qword ptr [{ap} + 24]",
                "adcx {t2}, {t1}",
                "adox {t2}, qword ptr [{rp} + 24]",
                "mov qword ptr [{rp} + 24], {t2}",
                "lea {ap}, [{ap} + 32]",
                "lea {rp}, [{rp} + 32]",
                "lea rcx, [rcx - 4]",
                "jrcxz 5f",
                "jmp 4b",
                "5:",
                "mov {t0:e}, 0",                    // mov keeps the flags
                "adcx {hi}, {t0}",
                "adox {hi}, {t0}",
                hi = out(reg) carry,
                t0 = out(reg) _,
                t1 = out(reg) _,
                t2 = out(reg) _,
                ap = inout(reg) a => _,
                rp = inout(reg) r => _,
                q = in(reg) q4,
                in("rdx") b,
                inout("rcx") rem => _,
                options(nostack),
            );
        }
        carry
    }
}

/// Two rows at once: (r[..n+2]) = r[..n] + a * b0 + (a * b1) * 2^64.
/// r[n] is overwritten (not read); the returned limb belongs at r[n+1].
/// Halves the loads/stores of r compared to two addmul_1 calls.
#[inline]
pub fn addmul_2(r: &mut [u64], a: &[u64], b0: u64, b1: u64) -> u64 {
    let n = a.len();
    let r = &mut r[..n + 1];
    // Column i receives lo(a[i]*b0), hi(a[i-1]*b0), lo(a[i-1]*b1), hi(a[i-2]*b1).
    // acc: pending sum for column i (carry, hi(p0), lo(p1) of the previous step)
    // c1: hi(a[i-2]*b1) for column i, c0: hi(a[i-1]*b1) for column i+1
    let mut c0 = 0u64;
    let mut c1 = 0u64;
    let mut acc: u128 = 0;
    for i in 0..n {
        let p0 = (a[i] as u128) * (b0 as u128);
        // row b1 contributes a[i-1]*b1 to column i; we keep its product split
        let t = acc + r[i] as u128 + (p0 as u64) as u128 + c1 as u128;
        // high parts that go to the next column
        let p1 = (a[i] as u128) * (b1 as u128); // goes to column i+1 (lo) and i+2 (hi)
        r[i] = t as u64;
        // next column gets: carry of t, hi(p0), lo(p1); column after gets hi(p1)
        acc = (t >> 64) + (p0 >> 64) + ((p1 as u64) as u128);
        c1 = c0;
        c0 = (p1 >> 64) as u64;
    }
    // column n: acc + r[n] + c1 ; column n+1: c0 + carry
    let t = acc + c1 as u128; // r[n] is not read: it is a fresh limb
    r[n] = t as u64;
    let hi = (t >> 64) as u64;
    c0.wrapping_add(hi)
}

/// Schoolbook product: r = a * b, r.len() == a.len() + b.len(). r must not alias.
pub fn mul_basecase(r: &mut [u64], a: &[u64], b: &[u64]) {
    let (na, nb) = (a.len(), b.len());
    debug_assert_eq!(r.len(), na + nb);
    if nb == 0 || na == 0 {
        r.fill(0);
        return;
    }
    r[na] = mul_1(&mut r[..na], a, b[0]);
    if asm_enabled() {
        // the ADX row kernel is faster than the portable two-row kernel
        for j in 1..nb {
            r[j + na] = addmul_1(&mut r[j..j + na], a, b[j]);
        }
        return;
    }
    let mut j = 1;
    while j + 1 < nb {
        let c = addmul_2(&mut r[j..], a, b[j], b[j + 1]);
        r[j + na + 1] = c;
        j += 2;
    }
    if j < nb {
        r[j + na] = addmul_1(&mut r[j..j + na], a, b[j]);
    }
}

/// Schoolbook square: r = a^2, r.len() == 2 * a.len().
/// Computes the off-diagonal products once, doubles, adds the diagonal.
pub fn sqr_basecase(r: &mut [u64], a: &[u64]) {
    let n = a.len();
    debug_assert_eq!(r.len(), 2 * n);
    if n == 0 {
        return;
    }
    if n == 1 {
        let t = (a[0] as u128) * (a[0] as u128);
        r[0] = t as u64;
        r[1] = (t >> 64) as u64;
        return;
    }
    // off-diagonal: sum_{i<j} a_i a_j B^(i+j)
    r[0] = 0;
    r[n] = mul_1(&mut r[1..n], &a[1..], a[0]);
    for i in 1..n - 1 {
        r[i + n] = addmul_1(&mut r[2 * i + 1..i + n], &a[i + 1..], a[i]);
    }
    r[2 * n - 1] = 0;
    shl1_in_place(r);
    add_diagonal(r, a, 0);
}

/// Adds sum_i a_i^2 B^(2i - c0) into t for all i with 2i+1 >= c0 (the half
/// column 2i = c0-1 contributes its high limb only).
#[inline]
fn add_diagonal(t: &mut [u64], a: &[u64], c0: usize) {
    let n = a.len();
    let mut carry = false;
    let mut i = c0 / 2;
    if c0 % 2 == 1 {
        // 2i = c0 - 1: only the high limb lands at column c0 (position 0)
        let sq = (a[i] as u128) * (a[i] as u128);
        let (s, c) = t[0].overflowing_add((sq >> 64) as u64);
        t[0] = s;
        carry = c;
        i += 1;
    }
    while i < n {
        let p = 2 * i - c0;
        let sq = (a[i] as u128) * (a[i] as u128);
        let (s0, c1) = adc(t[p], sq as u64, carry);
        let (s1, c2) = adc(t[p + 1], (sq >> 64) as u64, c1);
        t[p] = s0;
        t[p + 1] = s1;
        carry = c2;
        i += 1;
    }
    debug_assert!(!carry);
}

/// Truncated schoolbook product: t = sum_{i+j >= c0} a_i b_j B^(i+j-c0).
/// a.len() == b.len() == n, t.len() == 2n - c0. Dropped partial products are
/// nonnegative, so the result is a lower bound of floor(a*b / B^c0).
pub fn mul_short_basecase(t: &mut [u64], a: &[u64], b: &[u64], c0: usize) {
    let n = a.len();
    debug_assert_eq!(b.len(), n);
    debug_assert_eq!(t.len(), 2 * n - c0);
    debug_assert!(c0 < n);
    t.fill(0);
    let mut i = 0;
    // rows i (multiplier a[i]) cover b[jstart..n] with jstart = c0 - i
    while i < n {
        let js = c0.saturating_sub(i);
        // pair rows where possible (same jstart semantics need care) -> use
        // single rows while js > 0, pairs afterwards
        if js > 0 || i + 1 >= n || asm_enabled() {
            let len = n - js;
            let off = i + js - c0;
            let c = addmul_1(&mut t[off..off + len], &b[js..], a[i]);
            t[i + n - c0] = c;
            i += 1;
        } else {
            // js == 0 for both rows i and i+1
            let off = i - c0;
            let c = addmul_2(&mut t[off..], b, a[i], a[i + 1]);
            t[i + n + 1 - c0] = c;
            i += 2;
        }
    }
}

/// Truncated schoolbook square: t ~ sum_{i+j >= c0} a_i a_j B^(i+j-c0)
/// (plus the high half of a diagonal term in column c0-1). t.len() == 2n - c0.
pub fn sqr_short_basecase(t: &mut [u64], a: &[u64], c0: usize) {
    let n = a.len();
    debug_assert_eq!(t.len(), 2 * n - c0);
    debug_assert!(c0 < n);
    t.fill(0);
    // off-diagonal rows: i < j, i + j >= c0  => j >= max(i+1, c0-i)
    for i in 0..n.saturating_sub(1) {
        let js = (i + 1).max(c0.saturating_sub(i));
        if js >= n {
            continue;
        }
        let off = i + js - c0;
        let len = n - js;
        let c = addmul_1(&mut t[off..off + len], &a[js..], a[i]);
        t[i + n - c0] = c;
    }
    shl1_in_place(t);
    add_diagonal(t, a, c0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rnd(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    fn naive(a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut r = vec![0u64; a.len() + b.len()];
        for j in 0..b.len() {
            let c = addmul_1(&mut r[j..j + a.len()], a, b[j]);
            r[j + a.len()] = c;
        }
        r
    }

    #[test]
    fn basecase_matches_naive() {
        let mut s = 1u64;
        for na in 1..12 {
            for nb in 1..12 {
                for rep in 0..5 {
                    let a: Vec<u64> = (0..na).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut s) }).collect();
                    let b: Vec<u64> = (0..nb).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut s) }).collect();
                    let mut r = vec![0; na + nb];
                    mul_basecase(&mut r, &a, &b);
                    assert_eq!(r, naive(&a, &b), "na={na} nb={nb}");
                }
            }
            let a: Vec<u64> = (0..na).map(|_| rnd(&mut s)).collect();
            let mut r = vec![0; 2 * na];
            sqr_basecase(&mut r, &a);
            assert_eq!(r, naive(&a, &a));
            let a = vec![u64::MAX; na];
            sqr_basecase(&mut r, &a);
            assert_eq!(r, naive(&a, &a));
        }
    }

    #[test]
    fn short_basecase_lower_bound() {
        let mut s = 7u64;
        for n in 2..20 {
            for c0 in 0..n {
                for rep in 0..4 {
                    let a: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut s) }).collect();
                    let b: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { rnd(&mut s) }).collect();
                    let full = naive(&a, &b);
                    let mut t = vec![0; 2 * n - c0];
                    mul_short_basecase(&mut t, &a, &b, c0);
                    // t <= full >> c0; the dropped columns c < c0 sum to < (c0+1) * B
                    // in units of B^c0 (so two guard columns give < 1 unit of B^(c0+2))
                    let hi = &full[c0..];
                    let mut d = vec![0; hi.len()];
                    assert!(!sub_n(&mut d, hi, &t), "short product exceeds exact");
                    assert!(d.len() < 3 || d[2..].iter().all(|&x| x == 0));
                    assert!(d.len() < 2 || d[1] <= c0 as u64 + 1);
                    let fs = naive(&a, &a);
                    sqr_short_basecase(&mut t, &a, c0);
                    let hi = &fs[c0..];
                    assert!(!sub_n(&mut d, hi, &t), "short square exceeds exact");
                    assert!(d.len() < 3 || d[2..].iter().all(|&x| x == 0), "n={n} c0={c0} d={d:?}");
                    assert!(d.len() < 2 || d[1] <= c0 as u64 + 1);
                }
            }
        }
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod adx_tests {
    use super::*;

    #[test]
    fn adx_addmul_matches_portable() {
        if !(std::arch::is_x86_feature_detected!("bmi2") && std::arch::is_x86_feature_detected!("adx")) {
            eprintln!("BMI2/ADX not available, skipped");
            return;
        }
        let mut s = 11u64;
        let mut next = || {
            s = s.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^ (z >> 31)
        };
        for n in 1..70 {
            for rep in 0..20 {
                let a: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { next() }).collect();
                let r0: Vec<u64> = (0..n).map(|_| if rep == 0 { u64::MAX } else { next() }).collect();
                let b = if rep == 0 { u64::MAX } else { next() };
                let mut r1 = r0.clone();
                let mut r2 = r0.clone();
                let c1 = addmul_1_rust(&mut r1, &a, b);
                let c2 = unsafe { adx::addmul_1(r2.as_mut_ptr(), a.as_ptr(), n, b) };
                assert_eq!((c1, &r1), (c2, &r2), "n={n}");
            }
        }
    }
}
