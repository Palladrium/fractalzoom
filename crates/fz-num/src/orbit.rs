//! Reference orbits of the "quadratic family" in fixed point (port and generalization of
//! `prototypes/k1-bignum/src/orbit.rs`, formula V3).
//!
//! One step maps `(x, y)` to
//! ```text
//! x' = A(x² − y²) + a          A = identity or |·|
//! y' = σ(sign x, sign y) · 2|x||y| + b
//! ```
//! With `2|x||y| = (|x| + |y|)² − x² − y²` every step needs three squares of equal cost
//! (K1 "V3"). The sign table σ covers Mandelbrot (σ = sign(xy)), Tricorn (−sign(xy)),
//! Burning Ship (−1), Perpendicular (−sign y), Heart (+sign y) … and `A = |·|` the
//! Celtic variants (see [`QuadRule`]).
//!
//! Single-threaded and a 3-thread variant (main thread + 2 spinning workers, one square
//! each per iteration, synchronized with atomics, bit-identical results). The orbit calls a
//! visitor with every `Z_n` as floatexp; the visitor decides when to stop (escape, period,
//! cancellation) and stores whatever it needs.
//!
//! P5-2: [`quad_orbit_par`] verteilt die Zeilen der drei Quadrate auf beliebig viele Threads
//! (`crate::par`, bitgleich zu einem Thread). [`Threads::Auto`] wählt die Zahl je Präzision aus
//! einer Kalibrierung beim ersten Gebrauch ([`auto_threads`]); `Threads::Fixed(n)` setzt sie fest.
//! Der Besucher von `Z_n` läuft im Hauptthread, während die Arbeiter schon `Z_{n+1}` quadrieren
//! (spekulativ: stoppt der Besucher, wird diese Epoche verworfen; `x`, `y` bleiben `Z_n`).

use crate::fixed::*;
use crate::floatexp::{FloatExp, Real};
use crate::limbs;
use crate::mul::Params;
use crate::par;
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::time::Instant;
#[cfg(test)]
use std::time::Duration;

/// Sign rules of a quadratic-family formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuadRule {
    /// `x' = |x² − y²| + a` instead of `x² − y² + a`.
    pub abs_re: bool,
    /// `im_neg[2·[x<0] + [y<0]]`: true → `y' = −2|x||y| + b`, false → `+2|x||y| + b`.
    pub im_neg: [bool; 4],
}

impl QuadRule {
    /// z² + c
    pub const MANDELBROT: QuadRule = QuadRule { abs_re: false, im_neg: [false, true, true, false] };
    /// conj(z)² + c
    pub const TRICORN: QuadRule = QuadRule { abs_re: false, im_neg: [true, false, false, true] };
    /// y' = −2|xy| + b
    pub const BURNING_SHIP: QuadRule = QuadRule { abs_re: false, im_neg: [true; 4] };
    /// x' = |x² − y²| + a, y' = 2xy + b
    pub const CELTIC: QuadRule = QuadRule { abs_re: true, im_neg: [false, true, true, false] };
    /// x' = |x² − y²| + a, y' = −2|xy| + b
    pub const BUFFALO: QuadRule = QuadRule { abs_re: true, im_neg: [true; 4] };
    /// y' = −2|x|y + b
    pub const PERPENDICULAR_MANDELBROT: QuadRule = QuadRule { abs_re: false, im_neg: [true, false, true, false] };
    /// y' = −2x|y| + b
    pub const PERPENDICULAR_BURNING_SHIP: QuadRule = QuadRule { abs_re: false, im_neg: [true, true, false, false] };
    /// y' = 2|x|y + b
    pub const HEART: QuadRule = QuadRule { abs_re: false, im_neg: [false, true, false, true] };
    /// x' = |x² − y²| + a, y' = −2xy + b
    pub const CELTIC_MANDELBAR: QuadRule = QuadRule { abs_re: true, im_neg: [true, false, false, true] };
    /// x' = |x² − y²| + a, y' = −2|x|y + b
    pub const PERPENDICULAR_CELTIC: QuadRule = QuadRule { abs_re: true, im_neg: [true, false, true, false] };

    #[inline]
    fn im_negative(self, xn: bool, yn: bool) -> bool {
        self.im_neg[2 * (xn as usize) + yn as usize]
    }
}

/// How many threads the orbit uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Threads {
    /// Automatisch: 1 Thread unter [`MT_MIN_FRAC_LIMBS`] Nachkomma-Limbs, darüber die beim ersten
    /// Gebrauch je Größenklasse gemessene beste Zahl, höchstens [`par::orbit_thread_budget`]
    /// (physische Kerne − 1) abzüglich der Threads gleichzeitig laufender Orbits ([`auto_threads`]).
    Auto,
    One,
    /// Genau 3 Threads (ein Quadrat je Thread, bisheriger Standard ab 1 kBit).
    Three,
    /// Genau n Threads (Hauptthread eingeschlossen; 1 = einthreadig), höchstens [`par::MAX_THREADS`].
    Fixed(usize),
}

/// From this many fraction limbs on, 3 threads pay off. K1 (section 3.5) measured 1.28× at 1024 bit;
/// V2 re-measurement on the Ryzen 7 5700G (`tests/mt_crossover.rs`, docs/messungen/v2-p1-qa.md):
/// 1.17–1.20× at 1024 bit, 1.3–1.6× from 1280 bit, break-even ≈ 900 bit. Hence F ≥ 16 (1 kBit).
pub const MT_MIN_FRAC_LIMBS: usize = 16;

#[derive(Clone, Copy, Debug)]
pub struct OrbitConfig {
    /// Highest n for which `Z_n` is computed and visited.
    pub max_iter: u64,
    pub threads: Threads,
    pub mode: MulMode,
    pub params: Params,
}

impl OrbitConfig {
    pub fn new(max_iter: u64) -> Self {
        OrbitConfig { max_iter, threads: Threads::Auto, mode: MulMode::Short, params: Params::default() }
    }

    /// Threadzahl für `frac` Nachkomma-Limbs (bei `Auto` evtl. mit Kalibrierung beim ersten Gebrauch).
    pub fn thread_count(&self, frac: usize) -> usize {
        match self.threads {
            Threads::One => 1,
            Threads::Three => 3,
            Threads::Fixed(n) => n.clamp(1, par::MAX_THREADS),
            Threads::Auto => auto_threads(frac, self.mode, &self.params),
        }
    }
}

/// Last des Besuchers im Hauptthread in Gewichtseinheiten von `par` (≈ 1 Limb `addmul_1`): Der
/// Hauptthread bekommt so viel weniger Zeilen, weil er während der Epoche den Besucher aufruft.
/// Grob der Besucher der Engine (floatexp, Ablage, Ableitung, Ball-Test ≈ 50–80 ns).
const VISIT_WEIGHT: f64 = 60.0;

/// Kalibrierpunkt: Seepferdchental, bleibt viele tausend Iterationen beschränkt.
const CAL_RE: &str = "-0.74364388703715077917733712764865123365606512961";
const CAL_IM: &str = "0.13182590420532975019885386611159802085296335374";
/// Messdauer je Wiederholung der Kalibrierung.
const CAL_TARGET_S: f64 = 1.5e-3;

/// Automatische Threadzahl für `frac` Nachkomma-Limbs.
///
/// - unter [`MT_MIN_FRAC_LIMBS`]: 1 (Synchronisation teurer als ein Quadrat, K1/P1);
/// - `FZ_ORBIT_THREADS=n` setzt die Zahl fest (Messungen, Notbremse);
/// - sonst die beim ersten Gebrauch je Größenklasse (Viertel-Oktave der Limbzahl) gemessene
///   beste Zahl zwischen 1 und [`par::orbit_thread_budget`] (≈ 10–50 ms einmalig, siehe
///   [`warm_up_threads`]), begrenzt durch die gerade freien Threads.
pub fn auto_threads(frac: usize, mode: MulMode, params: &Params) -> usize {
    auto_choice(frac, mode, params).0
}

/// Ab so vielen Nachkomma-Limbs (≈ 4 kBit) probiert `Auto` während des Orbits auch das volle Budget,
/// selbst wenn die Kalibrierung 3 Threads ergab (sie kann unter Fremdlast gelaufen sein).
const ADAPT_MIN_FRAC_LIMBS: usize = 64;
/// Länge eines Messabschnitts der Anpassung während des Orbits.
const ADAPT_INTERVAL_S: f64 = 0.01;

/// `Auto`: (Start-Threadzahl, zweiter Zweig für die Anpassung während des Orbits).
fn auto_choice(frac: usize, mode: MulMode, params: &Params) -> (usize, Option<usize>) {
    if frac < MT_MIN_FRAC_LIMBS {
        return (1, None);
    }
    if let Some(t) = par::env_usize("FZ_ORBIT_THREADS") {
        return (t.min(par::MAX_THREADS), None);
    }
    let budget = par::orbit_thread_budget();
    if budget <= 1 {
        return (1, None);
    }
    let best = par::calibrated(frac + 1, mode, params, budget, || calibrate(frac, mode, params, budget));
    let avail = par::available_orbit_threads();
    let start = best.min(avail);
    // zweiter Zweig: 3 (sicher) bzw. das volle Budget (hohe Präzision)
    let alt = if start > 3 {
        Some(3)
    } else if start == 3 && frac >= ADAPT_MIN_FRAC_LIMBS && budget.min(avail) > 3 {
        Some(budget.min(avail))
    } else {
        None
    };
    (start, alt)
}

/// Anpassung der Threadzahl während des Orbits zwischen zwei Zweigen `hi > lo` (Ergebnis bitgleich,
/// nur das Tempo ändert sich). Alle ≈ [`ADAPT_INTERVAL_S`] (10 ms) wird µs/Iteration gemessen:
/// - Läuft `hi` um mehr als 30 % langsamer als sein bisher bestes Stück, sind die Kerne nicht mehr
///   frei (Fremdlast, Überbuchung): sofort auf `lo`. Ein aktiv wartendes Team mit verdrängten
///   Beteiligten wird sonst um ein Vielfaches langsamer.
/// - Sonst probiert sie nach 1 (erstes Mal), dann 16 (auf `hi`) bzw. 8 Stücken (auf `lo`) ein Stück
///   lang den anderen Zweig und bleibt dort, wenn er mindestens 5 % schneller ist.
struct Adapt {
    interval: f64,
    hi: usize,
    lo: usize,
    cur: usize,
    r_hi: f64,
    r_lo: f64,
    best_hi: f64,
    probing: bool,
    since: u32,
    /// Erste Probe schon nach dem ersten Stück (eine falsche Startwahl kostet so höchstens ≈ 10 ms).
    first: bool,
    t_last: Instant,
    it_last: u64,
    next: u64,
}

impl Adapt {
    fn new(start: usize, alt: usize, it: u64, interval: f64) -> Adapt {
        Adapt {
            interval,
            hi: start.max(alt),
            lo: start.min(alt),
            cur: start,
            r_hi: f64::INFINITY,
            r_lo: f64::INFINITY,
            best_hi: f64::INFINITY,
            probing: false,
            since: 0,
            first: true,
            t_last: Instant::now(),
            it_last: it,
            next: it + 64,
        }
    }

    /// Nach Iteration `it`: neue Threadzahl, falls umgeschaltet werden soll.
    #[inline]
    fn tick(&mut self, it: u64) -> Option<usize> {
        if it < self.next {
            return None;
        }
        let now = Instant::now();
        let r = (now - self.t_last).as_secs_f64() / (it - self.it_last).max(1) as f64;
        if r * ((it - self.it_last) as f64) < 0.5 * self.interval {
            // erstes, grob geschätztes Stück zu kurz: nur die Länge anpassen
            self.next = it + ((self.interval / r.max(1e-9)) as u64).clamp(16, 1 << 22);
            return None;
        }
        self.t_last = now;
        self.it_last = it;
        self.next = it + ((self.interval / r.max(1e-9)) as u64).clamp(16, 1 << 22);
        let at_hi = self.cur == self.hi;
        if at_hi {
            self.r_hi = r;
            self.best_hi = self.best_hi.min(r);
        } else {
            self.r_lo = r;
        }
        let other = if at_hi { self.lo } else { self.hi };
        let target = if self.probing {
            self.probing = false;
            self.since = 0;
            let (mine, theirs) = if at_hi { (self.r_hi, self.r_lo) } else { (self.r_lo, self.r_hi) };
            if mine < 0.95 * theirs { self.cur } else { other }
        } else {
            self.since += 1;
            if at_hi && r > 1.3 * self.best_hi {
                self.since = 0;
                self.lo
            } else if self.since >= if self.first { 1 } else if at_hi { 16 } else { 8 } {
                self.first = false;
                self.probing = true;
                other
            } else {
                self.cur
            }
        };
        if target == self.cur {
            return None;
        }
        self.cur = target;
        Some(target)
    }
}

/// Kalibriert die Threadzahlen für typische Präzisionen vorab (z. B. beim Programmstart in einem
/// Hintergrund-Thread), damit der erste tiefe Referenzorbit nicht darauf warten muss.
pub fn warm_up_threads(fracs: &[usize]) {
    for &f in fracs {
        auto_threads(f, MulMode::Short, &Params::default());
    }
}

/// Misst µs/Iteration für T = 1 … budget, je ≈ 1,5 ms, in drei **verschränkten** Runden (jede Runde
/// alle noch aussichtsreichen Zahlen nacheinander, so trifft kurzzeitige Fremdlast alle gleich),
/// bestes Ergebnis je Zahl. Wahl: 3, wenn 3 höchstens 8 % langsamer als die beste ist (bewährter
/// Stand; Messrauschen soll ihn nicht kippen), sonst die kleinste Zahl innerhalb von 4 % der besten.
/// Fehlentscheidungen fängt die Anpassung während des Orbits (`Adapt`) ab.
fn calibrate(frac: usize, mode: MulMode, params: &Params, budget: usize) -> usize {
    let (Ok(cx), Ok(cy)) = (Fixed::parse(CAL_RE, frac), Fixed::parse(CAL_IM, frac)) else {
        return 3.min(budget);
    };
    let run = |t: usize, iters: u64| -> f64 {
        let cfg = OrbitConfig { max_iter: iters, threads: Threads::Fixed(t), mode, params: *params };
        let mut acc = 0.0f64;
        let t0 = Instant::now();
        let end = quad_orbit_par(&cx, &cy, QuadRule::MANDELBROT, &cfg, t, |_, x, y| {
            acc += x.to_f64() - y.to_f64();
            true
        });
        std::hint::black_box(acc);
        t0.elapsed().as_secs_f64() / end.last_n.max(1) as f64
    };
    let est1 = run(1, 4).max(1e-8);
    let ts: Vec<usize> = (1..=budget).collect();
    let mut m = vec![f64::INFINITY; ts.len()];
    for round in 0..3 {
        let best = m.iter().copied().fold(f64::INFINITY, f64::min);
        for (i, &t) in ts.iter().enumerate() {
            if round > 0 && m[i] > 1.3 * best && t != 3 {
                continue; // klar unterlegen
            }
            let iters = ((CAL_TARGET_S * t.min(3) as f64 / est1) as u64).clamp(16, 20_000);
            m[i] = m[i].min(run(t, iters));
        }
    }
    let best = m.iter().copied().fold(f64::INFINITY, f64::min);
    if let Some(i3) = ts.iter().position(|&t| t == 3)
        && m[i3] <= 1.08 * best
    {
        return 3;
    }
    ts.iter().zip(&m).find(|&(_, &x)| x <= 1.04 * best).map_or(3.min(budget), |(&t, _)| t)
}

/// Result of an orbit run.
#[derive(Clone, Debug)]
pub struct OrbitEnd {
    /// Last n visited (the visitor returned false here, or n == max_iter).
    pub last_n: u64,
    /// True if the visitor stopped the orbit (false: max_iter reached).
    pub stopped: bool,
    /// `Z_{last_n}` in full precision.
    pub last: (Fixed, Fixed),
    /// Threads used.
    pub threads: usize,
}

/// Combines the three squares into the next Z.
/// `pa = x²`, `pb = y²`, `pc = (|x| + |y|)²` (all magnitudes); `t` scratch.
#[inline]
#[allow(clippy::too_many_arguments)]
fn combine(
    rule: QuadRule,
    x: &mut [u64],
    xn: &mut bool,
    y: &mut [u64],
    yn: &mut bool,
    pa: &[u64],
    pb: &[u64],
    pc: &mut [u64],
    t: &mut [u64],
    cx: &Fixed,
    cy: &Fixed,
) {
    let neg_im = rule.im_negative(*xn, *yn);
    // re: t = pa − pb (signed), optionally |t|
    let mut tn = add_signed(t, pa, false, pb, true);
    if rule.abs_re {
        tn = false;
    }
    *xn = add_signed(x, t, tn, &cx.mag, cx.neg);
    // im: u = pc − (pa + pb) = 2|x||y| (up to rounding), y = ±u + cy
    let c = limbs::add_n(t, pa, pb);
    debug_assert!(!c);
    let un = add_signed_assign(pc, false, t, true);
    *yn = add_signed(y, pc, un != neg_im, &cy.mag, cy.neg);
}

/// Single-threaded orbit state; `step` performs one iteration.
pub struct QuadStepper<'c> {
    pub x: Fixed,
    pub y: Fixed,
    cx: &'c Fixed,
    cy: &'c Fixed,
    rule: QuadRule,
    m: Mul,
    pa: Vec<u64>,
    pb: Vec<u64>,
    pc: Vec<u64>,
    s: Vec<u64>,
    t: Vec<u64>,
}

impl<'c> QuadStepper<'c> {
    pub fn new(cx: &'c Fixed, cy: &'c Fixed, rule: QuadRule, mode: MulMode, params: Params) -> Self {
        let f = cx.frac();
        assert_eq!(cy.frac(), f);
        let n = f + 1;
        QuadStepper {
            x: Fixed::zero(f),
            y: Fixed::zero(f),
            cx,
            cy,
            rule,
            m: Mul::new(f, params, mode),
            pa: vec![0; n],
            pb: vec![0; n],
            pc: vec![0; n],
            s: vec![0; n],
            t: vec![0; n],
        }
    }

    #[inline]
    pub fn step(&mut self) {
        let (x, y) = (&mut self.x, &mut self.y);
        let c = limbs::add_n(&mut self.s, &x.mag, &y.mag);
        debug_assert!(!c);
        self.m.sqr_mag(&mut self.pa, &x.mag);
        self.m.sqr_mag(&mut self.pb, &y.mag);
        self.m.sqr_mag(&mut self.pc, &self.s);
        combine(
            self.rule,
            &mut x.mag,
            &mut x.neg,
            &mut y.mag,
            &mut y.neg,
            &self.pa,
            &self.pb,
            &mut self.pc,
            &mut self.t,
            self.cx,
            self.cy,
        );
    }
}

/// Orbit `Z_0 = 0, Z_{n+1} = step(Z_n)`. Calls `visit(n, X_n, Y_n)` for n = 0, 1, …;
/// stops when `visit` returns false or after visiting `n = max_iter`.
///
/// `Threads::Auto` (P5-2): kalibrierte Threadzahl, während des Orbits angepasst (siehe `Adapt`).
pub fn quad_orbit(
    cx: &Fixed,
    cy: &Fixed,
    rule: QuadRule,
    cfg: &OrbitConfig,
    visit: impl FnMut(u64, FloatExp, FloatExp) -> bool,
) -> OrbitEnd {
    let (t, alt) = match cfg.threads {
        Threads::Auto => auto_choice(cx.frac(), cfg.mode, &cfg.params),
        _ => (cfg.thread_count(cx.frac()), None),
    };
    if t <= 1 { quad_orbit_st(cx, cy, rule, cfg, visit) } else { par_orbit(cx, cy, rule, cfg, t, alt, ADAPT_INTERVAL_S, visit) }
}

/// Paralleler Orbit mit `threads` Threads (Hauptthread eingeschlossen, P5-2): Die Zeilen der drei
/// Quadrate sind auf alle Threads verteilt (`crate::par`), der Hauptthread setzt zusammen und
/// besucht. Bitgleich zu [`quad_orbit_st`] für jede Threadzahl. `OrbitEnd::threads` meldet die
/// tatsächlich genutzte Zahl (höchstens so viele, wie es Zeilen gibt).
pub fn quad_orbit_par(
    cx: &Fixed,
    cy: &Fixed,
    rule: QuadRule,
    cfg: &OrbitConfig,
    threads: usize,
    visit: impl FnMut(u64, FloatExp, FloatExp) -> bool,
) -> OrbitEnd {
    par_orbit(cx, cy, rule, cfg, threads, None, ADAPT_INTERVAL_S, visit)
}

/// Wie [`quad_orbit_par`]; mit `alt` wechselt der Orbit zwischen `threads` und `alt` (`Adapt`,
/// Messstücke von `interval` Sekunden).
fn par_orbit(
    cx: &Fixed,
    cy: &Fixed,
    rule: QuadRule,
    cfg: &OrbitConfig,
    threads: usize,
    alt: Option<usize>,
    interval: f64,
    mut visit: impl FnMut(u64, FloatExp, FloatExp) -> bool,
) -> OrbitEnd {
    let f = cx.frac();
    assert_eq!(cy.frac(), f);
    let n = f + 1;
    let mut plan = Some(par::SqrPlan::new(n, cfg.mode, &cfg.params));
    let clamp = |t: usize| plan.as_ref().map_or(t, |p| p.clamp_threads(t));
    let t = clamp(threads);
    let alt = alt.map(clamp).filter(|&a| a > 1 && a != t);
    if t <= 1 {
        return quad_orbit_st(cx, cy, rule, cfg, visit);
    }
    let zero = || (Fixed::zero(f), Fixed::zero(f));
    // Z_0 = 0
    if !visit(0, FloatExp::ZERO, FloatExp::ZERO) {
        return OrbitEnd { last_n: 0, stopped: true, last: zero(), threads: 1 };
    }
    if cfg.max_iter == 0 {
        return OrbitEnd { last_n: 0, stopped: false, last: zero(), threads: 1 };
    }
    // x, y mit führender Null (siehe par::SqrPlan), je mit Abstand zu Nachbarn im Speicher
    // (der Hauptthread schreibt sie, alle Arbeiter lesen sie: kein falsches Teilen von Cache-Zeilen)
    const PAD: usize = 16;
    let mut xe = vec![0u64; n + 1 + 2 * PAD];
    let mut ye = vec![0u64; n + 1 + 2 * PAD];
    let mut tt = vec![0u64; n + 2 * PAD];
    // SAFETY: PAD + n + 1 ≤ Länge.
    let (xp, yp) = unsafe { (xe.as_mut_ptr().add(PAD), ye.as_mut_ptr().add(PAD)) };
    let (mut xn, mut yn) = (false, false);
    let mut it = 0u64;
    let mut stopped = false;
    let mut used = 0;
    let mut cur = t;
    let mut adapt = alt.map(|a| Adapt::new(t, a, 0, interval));
    'team: loop {
        let plan = plan.take().unwrap_or_else(|| par::SqrPlan::new(n, cfg.mode, &cfg.params));
        // SAFETY: xe, ye leben länger als `sq` (Drop am Ende dieses Blocks). Zwischen `start` und
        // `finish` liest der Hauptthread x, y höchstens und fasst die Ergebnisse nicht an.
        let mut sq = unsafe { par::Squarer::new(plan, cur, [xp, yp], VISIT_WEIGHT) };
        used = used.max(sq.threads());
        let [pap, pbp, pcp] = sq.outputs();
        sq.start(); // Quadrate von Z_it
        loop {
            sq.finish();
            // SAFETY: zwischen finish und start gehören x, y und die Ergebnisse dem Hauptthread.
            let (fx, fy) = unsafe {
                let x = core::slice::from_raw_parts_mut(xp.add(1), n);
                let y = core::slice::from_raw_parts_mut(yp.add(1), n);
                let pa = core::slice::from_raw_parts(pap, n);
                let pb = core::slice::from_raw_parts(pbp, n);
                let pc = core::slice::from_raw_parts_mut(pcp, n);
                combine(rule, x, &mut xn, y, &mut yn, pa, pb, &mut *pc, &mut tt[PAD..PAD + n], cx, cy);
                (mag_to_floatexp(x, xn), mag_to_floatexp(y, yn))
            };
            it += 1;
            let more = it < cfg.max_iter;
            let switch = if more { adapt.as_mut().and_then(|a| a.tick(it)) } else { None };
            if more && switch.is_none() {
                // spekulativ: Z_{it+1} beginnt schon, während der Besucher Z_it prüft
                sq.start();
            }
            if !visit(it, fx, fy) {
                stopped = true;
                break 'team; // Drop von `sq` schließt die spekulative Epoche ab (x, y bleiben Z_it)
            }
            if !more {
                break 'team;
            }
            if let Some(nt) = switch {
                // neues Team mit anderer Threadzahl (keine Epoche offen)
                cur = nt;
                continue 'team;
            }
        }
    }
    let (x0, y0) = (PAD + 1, PAD + 1 + n);
    OrbitEnd {
        last_n: it,
        stopped,
        last: (Fixed { neg: xn, mag: xe[x0..y0].to_vec() }, Fixed { neg: yn, mag: ye[x0..y0].to_vec() }),
        threads: used,
    }
}

/// Single-threaded variant of [`quad_orbit`].
pub fn quad_orbit_st(
    cx: &Fixed,
    cy: &Fixed,
    rule: QuadRule,
    cfg: &OrbitConfig,
    mut visit: impl FnMut(u64, FloatExp, FloatExp) -> bool,
) -> OrbitEnd {
    let mut st = QuadStepper::new(cx, cy, rule, cfg.mode, cfg.params);
    let mut n = 0u64;
    let stopped = loop {
        if !visit(n, st.x.to_floatexp(), st.y.to_floatexp()) {
            break true;
        }
        if n >= cfg.max_iter {
            break false;
        }
        st.step();
        n += 1;
    };
    OrbitEnd { last_n: n, stopped, last: (st.x, st.y), threads: 1 }
}

// ---------------------------------------------------------------------------
// 3-thread variant

#[derive(Clone, Copy)]
struct P(*mut u64);
unsafe impl Send for P {}
unsafe impl Sync for P {}

#[repr(align(128))]
struct Flag(AtomicU64);

const STOP: u64 = u64::MAX;

/// Stops the workers even if the visitor panics (otherwise the scope would wait forever).
struct StopGuard<'a>(&'a [Flag]);
impl Drop for StopGuard<'_> {
    fn drop(&mut self) {
        for g in self.0 {
            g.0.store(STOP, Release);
        }
    }
}

/// 3-thread variant of [`quad_orbit`]: two workers square x and y, the main thread squares
/// |x| + |y|, combines and visits. Workers spin on an atomic epoch counter (no OS sleep in
/// the hot loop). Bit-identical to the single-threaded variant.
///
/// Stand vor P5-2 (Threads je Aufruf neu, immer aktiv wartend). [`quad_orbit`] nutzt jetzt
/// [`quad_orbit_par`]; diese Funktion bleibt als Vergleich für Tests und Messungen.
pub fn quad_orbit_mt(
    cx: &Fixed,
    cy: &Fixed,
    rule: QuadRule,
    cfg: &OrbitConfig,
    mut visit: impl FnMut(u64, FloatExp, FloatExp) -> bool,
) -> OrbitEnd {
    let f = cx.frac();
    assert_eq!(cy.frac(), f);
    let n = f + 1;
    let mut x = vec![0u64; n];
    let mut y = vec![0u64; n];
    let mut pa = vec![0u64; n];
    let mut pb = vec![0u64; n];
    let (xp, yp, pap, pbp) = (P(x.as_mut_ptr()), P(y.as_mut_ptr()), P(pa.as_mut_ptr()), P(pb.as_mut_ptr()));
    // workers: 0 squares x into pa, 1 squares y into pb
    let jobs: [(P, P); 2] = [(xp, pap), (yp, pbp)];
    let go: Vec<Flag> = (0..2).map(|_| Flag(AtomicU64::new(0))).collect();
    let done: Vec<Flag> = (0..2).map(|_| Flag(AtomicU64::new(0))).collect();
    let (mut xn, mut yn) = (false, false);
    let mut it = 0u64;
    let mut stopped = false;

    std::thread::scope(|sc| {
        for (w, &(inp, outp)) in jobs.iter().enumerate() {
            let go = &go[w];
            let done = &done[w];
            let params = cfg.params;
            let mode = cfg.mode;
            sc.spawn(move || {
                let (inp, outp) = (inp, outp);
                let mut m = Mul::new(f, params, mode);
                let mut last = 0u64;
                loop {
                    let e = loop {
                        let e = go.0.load(Acquire);
                        if e != last {
                            break e;
                        }
                        std::hint::spin_loop();
                    };
                    if e == STOP {
                        break;
                    }
                    // SAFETY: the main thread does not write the input or this output
                    // between go.store(e) and our done.store(e).
                    unsafe {
                        let xs = core::slice::from_raw_parts(inp.0, n);
                        let o = core::slice::from_raw_parts_mut(outp.0, n);
                        m.sqr_mag(o, xs);
                    }
                    done.0.store(e, Release);
                    last = e;
                }
            });
        }

        let _guard = StopGuard(&go);
        let mut m = Mul::new(f, cfg.params, cfg.mode);
        let mut s = vec![0u64; n];
        let mut t = vec![0u64; n];
        let mut own = vec![0u64; n];
        let mut epoch = 0u64;
        loop {
            // workers are idle here: exclusive access to x, y, pa, pb
            let (xs, ys) = unsafe { (core::slice::from_raw_parts(xp.0, n), core::slice::from_raw_parts(yp.0, n)) };
            if !visit(it, mag_to_floatexp(xs, xn), mag_to_floatexp(ys, yn)) {
                stopped = true;
                break;
            }
            if it >= cfg.max_iter {
                break;
            }
            epoch += 1;
            for g in go.iter() {
                g.0.store(epoch, Release);
            }
            // own square (reads x, y concurrently with the workers)
            let c = limbs::add_n(&mut s, xs, ys);
            debug_assert!(!c);
            m.sqr_mag(&mut own, &s);
            for d in done.iter() {
                while d.0.load(Acquire) != epoch {
                    std::hint::spin_loop();
                }
            }
            // all workers done: exclusive access again
            unsafe {
                let x = core::slice::from_raw_parts_mut(xp.0, n);
                let y = core::slice::from_raw_parts_mut(yp.0, n);
                let pa = core::slice::from_raw_parts(pap.0, n);
                let pb = core::slice::from_raw_parts(pbp.0, n);
                combine(rule, x, &mut xn, y, &mut yn, pa, pb, &mut own, &mut t, cx, cy);
            }
            it += 1;
        }
    });
    OrbitEnd {
        last_n: it,
        stopped,
        last: (Fixed { neg: xn, mag: x }, Fixed { neg: yn, mag: y }),
        threads: 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wechsel der Threadzahl mitten im Orbit (sehr kurze Messstücke): bitgleich zu einem Thread.
    #[test]
    fn adaptive_switching_is_bit_identical() {
        let frac = 20;
        let cx = Fixed::parse(CAL_RE, frac).unwrap();
        let cy = Fixed::parse(CAL_IM, frac).unwrap();
        let cfg = OrbitConfig::new(4000);
        let mut want = Vec::new();
        let ea = quad_orbit_st(&cx, &cy, QuadRule::MANDELBROT, &cfg, |n, x, y| {
            want.push((n, x.to_mant_exp(), y.to_mant_exp()));
            true
        });
        for (t, alt) in [(3usize, 5usize), (6, 3), (2, 4)] {
            let mut got = Vec::new();
            let eb = par_orbit(&cx, &cy, QuadRule::MANDELBROT, &cfg, t, Some(alt), 2e-5, |n, x, y| {
                got.push((n, x.to_mant_exp(), y.to_mant_exp()));
                true
            });
            assert_eq!(want, got, "t={t} alt={alt}");
            assert_eq!((ea.last_n, ea.stopped, &ea.last), (eb.last_n, eb.stopped, &eb.last));
            assert_eq!(eb.threads, t.max(alt), "Wechsel auf den größeren Zweig fand nicht statt");
        }
    }

    #[test]
    fn adapt_probes_and_switches_down_on_slowdown() {
        let mut a = Adapt::new(7, 3, 0, 1e-3);
        // erstes Stück auf hi (2 ms für 64 Iterationen), dann sofort eine Probe auf lo
        a.t_last = Instant::now() - Duration::from_millis(2);
        assert_eq!(a.tick(64), Some(3));
        // Probe auf lo deutlich langsamer (8 ms für 64 Iterationen) → zurück auf hi
        a.next = 0;
        a.t_last = Instant::now() - Duration::from_millis(8);
        assert_eq!(a.tick(128), Some(7));
        // gleiches Tempo auf hi: kein Wechsel
        a.next = 0;
        a.t_last = Instant::now() - Duration::from_millis(2);
        assert_eq!(a.tick(192), None);
        // simulierte Fremdlast: Stück viel langsamer als das beste → sofort auf lo
        a.best_hi = 1e-9;
        a.next = 0;
        a.t_last = Instant::now() - Duration::from_millis(2);
        assert_eq!(a.tick(256), Some(3));
        assert_eq!(a.cur, 3);
    }
}
