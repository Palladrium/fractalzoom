//! Misiurewicz-Punkte (Spiralzentren) für Mandelbrot und Multibrot (`z^d + c`).
//!
//! Ein Punkt `c_M` hat die **Präperiode q** und die **Periode p**, wenn `Z_{q+p}(c_M) = Z_q(c_M)`
//! (Zählung ab `Z_0 = 0`; q ≥ 1, sonst wäre es ein Kern). Misiurewicz-Punkte liegen an Spitzen von
//! Filamenten und in den Zentren von Spiralen.
//!
//! - [`domains`]: **Misiurewicz-Domänen** (Heiland-Allen 2015): Für jede Periode p der Liste liefert der
//!   Orbit des Startpunkts `q*(p) = argmin_{q ≥ 2} |Z_{q+p} − Z_q|` (q = 1 hieße `Z_p = 0`: ein Kern). Die Domänen sind viel größer als
//!   die Punkte selbst und geben gute Startwerte für Newton. Dazu die **Atom-Perioden** (Teilperioden:
//!   jedes n, bei dem `|Z_n|` ein neues Minimum erreicht) als Kandidaten für tiefe Orte.
//! - [`newton`]: **voller Newton** auf `f = g/h` mit `g = Z_{q+p} − Z_q` und
//!   `h = Π_{j<q} (Z_{j+p} − Z_j)`. Das Teilen durch h (Deflation der kleineren Präperioden) verhindert,
//!   dass Newton zu Punkten kleinerer Präperiode läuft (sie sind Nullstellen von g, aber auch von h); die
//!   Einzugsgebiete werden größer. Schritt `f/f'` mit `f'/f = g'/g − Σ_j h_j'/h_j`.
//!   `g` wird **im Festkomma** gebildet (es wird bei der Konvergenz beliebig klein), `g'`, `h_j`, `h_j'`
//!   in floatexp. Der Schritt wird wie beim Kern exakt auf den Festkomma-Punkt addiert.
//! - Typprüfung: kleinstes `(q', p')` mit `p' | p` am Ergebnis, Multiplikator
//!   `D = Π_{i=q'}^{q'+p'−1} f'(Z_i)` des Zyklus.
//! - [`Spiral`]: Selbstähnlichkeit (Tan Lei 1990): `M − c_M ≈ D·(M − c_M)`; Vergrößerung um `|D|`
//!   und Drehung um `arg D` zeigen wieder dasselbe Bild. Daraus die Spirale: Drehung `arg D / ln|D|`
//!   je e-facher Vergrößerung.
//!
//! Herleitung und Quellen: `docs/entwurf/entdecken-v2.md` §3.4 (Heiland-Allen: „Newton's method for
//! Misiurewicz points“, „Misiurewicz domains“; Devaney/Demidov; Tan Lei).

use std::sync::atomic::AtomicBool;

use fz_num::Cx;
use fz_num::fixed::{Fixed, MulMode, limbs_for_bits};
use fz_num::floatexp::{FloatExp, Real};
use fz_num::mul::Params;
use fz_num::orbit::{QuadStepper, Threads};

use crate::formula::FormulaId;
use crate::frame::{Cancelled, Progress, is_cancelled};
use crate::hp::{self, GenericStepper, HpFamily, RefPoint};
use crate::reference::deriv_step;

/// Frühe Domänen ([`DomainScan::early`]): geschätzter Abstand unter dem halben Bildradius (log2 −1;
/// mit +1 trafen in 10^75 fast nur Startwerte am Rand, deren Newton nicht konvergierte).
pub const EARLY_MARGIN_LOG2: f64 = -1.0;

/// Fluchtgrenze wie bei der Periodensuche (`nucleus.rs`): |Z|² > 1e6.
const ESCAPE_NORM: f64 = 1e6;

/// Orbit `Z_0 = 0, Z_{n+1} = Z_n^d + c` im Festkomma, Schritt für Schritt (einthreadig). Für
/// Rechnungen, die einzelne Werte exakt brauchen (`Z_{q+p} − Z_q`).
pub(crate) struct FixedOrbit<'c> {
    inner: Stepper<'c>,
}

enum Stepper<'c> {
    Quad(QuadStepper<'c>),
    Generic(GenericStepper),
}

impl<'c> FixedOrbit<'c> {
    /// `None` für Formeln ohne Hochpräzisions-Orbit.
    pub fn new(formula: FormulaId, cx: &'c Fixed, cy: &'c Fixed) -> Option<FixedOrbit<'c>> {
        let inner = match hp::family(formula)? {
            HpFamily::Quad(rule) => Stepper::Quad(QuadStepper::new(cx, cy, rule, MulMode::Short, Params::default())),
            fam => Stepper::Generic(GenericStepper::new(cx, cy, fam)),
        };
        Some(FixedOrbit { inner })
    }

    pub fn step(&mut self) {
        match &mut self.inner {
            Stepper::Quad(s) => s.step(),
            Stepper::Generic(s) => s.step(),
        }
    }

    pub fn x(&self) -> &Fixed {
        match &self.inner {
            Stepper::Quad(s) => &s.x,
            Stepper::Generic(s) => &s.x,
        }
    }

    pub fn y(&self) -> &Fixed {
        match &self.inner {
            Stepper::Quad(s) => &s.y,
            Stepper::Generic(s) => &s.y,
        }
    }

    /// Aktueller Wert als komplexe floatexp-Zahl.
    pub fn z(&self) -> Cx<FloatExp> {
        Cx::new(self.x().to_floatexp(), self.y().to_floatexp())
    }
}

/// `f'(z) = d·z^{d−1}`.
#[inline]
pub(crate) fn fprime(z: Cx<FloatExp>, d: i32) -> Cx<FloatExp> {
    let mut p = z;
    for _ in 2..d {
        p = p * z;
    }
    p.scale(d as f64)
}

// ------------------------------------------------------------------------------------------------
// Domänen

/// Treffer der Domänensuche für eine Periode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomainHit {
    pub period: u32,
    /// `q*` mit minimalem `|Z_{q+p} − Z_q|` (q ≥ 2; q = 1 wäre `Z_p = 0`, also ein Kern).
    pub preperiod: u32,
    /// `log2 |Z_{q+p} − Z_q|` am Minimum.
    pub value_log2: f64,
    /// Geschätzter Abstand (log2) zum Misiurewicz-Punkt: ein Newton-Schritt
    /// `|Z_{q+p} − Z_q| / |Z'_{q+p} − Z'_q|` am Minimum (Welle 2). Anders als der Domänenwert ist er
    /// über verschiedene Perioden vergleichbar und sagt, ob Newton im Bild landet.
    pub dist_log2: f64,
}

/// Ergebnis von [`domains`].
#[derive(Clone, Debug, Default)]
pub struct DomainScan {
    /// Je Periode der Kandidatenliste das Minimum (Perioden, für die der Orbit zu kurz war, fehlen).
    pub hits: Vec<DomainHit>,
    /// Atom-Perioden (Teilperioden): `n ≥ 1`, bei denen `|Z_n|` ein neues Minimum erreicht, aufsteigend.
    /// Das sind die Perioden der Minibrots, in deren Atom-Domänen der Punkt liegt.
    pub partials: Vec<u32>,
    /// Zahl der gerechneten Iterationen (Flucht oder `max_iter`).
    pub iterations: u64,
    /// Je Periode die **früheste** Präperiode, bei der der geschätzte Abstand (ein Newton-Schritt) zu
    /// einem Misiurewicz-Punkt unter dem doppelten Bildradius liegt (nur mit `scale_log2`; Welle 2).
    /// Früh heißt: große Struktur. Das globale Minimum ([`Self::hits`]) liegt in der Tiefe meist bei
    /// winzigen Verzierungen kurz vor der Flucht (gemessen in 10^75, QA Welle 2); die großen Spiralen
    /// des äußeren Musters findet erst diese Liste.
    pub early: Vec<DomainHit>,
}

/// Misiurewicz-Domänen am Punkt `c` für die Perioden `periods` (Orbit bis `max_iter`, Festkomma, die
/// Differenzen in floatexp). Ein Ringpuffer hält die letzten `max(periods)` Werte.
///
/// 53 Bit für die Differenz genügen: Zeigt die Ansicht eine Spirale in sichtbarer Größe, bildet der
/// Orbit die Ansicht bei `q*` auf ein Gebiet ab, das nicht viel kleiner als der Zyklus ist; die
/// Differenz ist dann nicht von Rundungsrauschen bedeckt. (Steht man schon auf dem Punkt, ist die
/// Domäne trotzdem richtig: das erste q des Minimums.)
///
/// `scale_log2` (log2 des Bildradius, optional): Nur Präperioden zählen, ab denen der Orbit Strukturen
/// dieser Größe auflöst (`|dZ_q/dc| · Radius > 2⁻¹⁰`). Sonst gewinnen in der Tiefe die Domänen der
/// äußeren Spiralen, in denen der Ort liegt, deren Zentren aber weit außerhalb des Bildes sind
/// (gemessen in 10^75: Abstand 2^-90 … 2^-161 bei halber Bildhöhe 2^-249).
pub fn domains(
    formula: FormulaId,
    c: &RefPoint,
    periods: &[u32],
    max_iter: u64,
    scale_log2: Option<f64>,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<DomainScan, Cancelled> {
    let mut scan = DomainScan::default();
    if !hp::is_power_formula(formula) || crate::reference::is_far_point(c) {
        return Ok(scan);
    }
    let mut ps: Vec<u32> = periods.iter().copied().filter(|&p| p > 0).collect();
    ps.sort_unstable();
    ps.dedup();
    let pmax = ps.last().copied().unwrap_or(0) as usize;
    let frac = hp::frac_limbs(c);
    let (cx, cy) = c.to_fixed(frac);
    let mut ring: Vec<(Cx<FloatExp>, Cx<FloatExp>)> = vec![(Cx::zero(), Cx::zero()); pmax + 1];
    let mut best: Vec<(u32, f64, f64)> = vec![(0, f64::INFINITY, f64::INFINITY); ps.len()];
    // Erst zählen, wenn der Orbit das Muster der Periode p einmal verlassen hat (relative Differenz
    // über 1/16): Nahe einem Minibrot der Periode P folgt der Orbit lange dem Zyklus des Kerns, dort
    // ist |Z_{q+P} − Z_q| winzig, ohne dass ein Misiurewicz-Punkt in der Nähe ist.
    let mut diverged: Vec<bool> = vec![false; ps.len()];
    let mut early: Vec<Option<DomainHit>> = vec![None; ps.len()];
    let mut min_norm = f64::INFINITY;
    let mut cancelled = false;
    let mut last_n = 0u64;
    let d = hp::power_degree(formula) as i32;
    let (mut dz, mut prev) = (Cx::<FloatExp>::zero(), Cx::<FloatExp>::zero());
    let mut resolved_from: Option<u64> = if scale_log2.is_none() { Some(0) } else { None };
    hp::run_orbit(formula, &cx, &cy, max_iter, Threads::Auto, |n, x, y| {
        if n & 4095 == 0 && n > 0 {
            if is_cancelled(cancel) {
                cancelled = true;
                return false;
            }
            progress((n as f64 / max_iter.max(1) as f64) as f32);
        }
        let z = Cx::new(x, y);
        last_n = n;
        if n > 0 {
            dz = deriv_step(prev, dz, d);
            if resolved_from.is_none() && scale_log2.is_some_and(|s| dz.abs().log2_abs() + s > -10.0) {
                resolved_from = Some(n);
            }
            let nz = z.norm();
            let l = nz.log2_abs();
            if l < min_norm {
                min_norm = l;
                scan.partials.push(n as u32);
            }
            if nz.to_f64() > ESCAPE_NORM {
                return false;
            }
        }
        let slot = |k: u64| (k % (pmax as u64 + 1)) as usize;
        for (i, &p) in ps.iter().enumerate() {
            // q = n − p ≥ 2 (q = 1 hieße Z_p = 0: ein Kern, kein Misiurewicz-Punkt)
            if n > p as u64 + 1 {
                let q = n - p as u64;
                if resolved_from.is_none_or(|r| q < r) {
                    continue;
                }
                let (zq, dzq) = ring[slot(q)];
                let v = (z - zq).abs().log2_abs();
                if !diverged[i] {
                    diverged[i] = v > zq.abs().log2_abs().max(z.abs().log2_abs()) - 4.0;
                } else {
                    if v < best[i].1 {
                        best[i] = (q as u32, v, v - (dz - dzq).abs().log2_abs());
                    }
                    if early[i].is_none()
                        && let Some(s) = scale_log2
                    {
                        let dl = v - (dz - dzq).abs().log2_abs();
                        if dl < s + EARLY_MARGIN_LOG2 {
                            early[i] = Some(DomainHit { period: p, preperiod: q as u32, value_log2: v, dist_log2: dl });
                        }
                    }
                }
            }
        }
        if pmax > 0 {
            ring[slot(n)] = (z, dz);
        }
        prev = z;
        true
    });
    if cancelled {
        return Err(Cancelled);
    }
    scan.iterations = last_n;
    scan.hits = ps
        .iter()
        .zip(best)
        .filter(|(_, (q, _, _))| *q > 0)
        .map(|(&p, (q, v, dl))| DomainHit { period: p, preperiod: q, value_log2: v, dist_log2: dl })
        .collect();
    scan.early = early.into_iter().flatten().collect();
    Ok(scan)
}

// ------------------------------------------------------------------------------------------------
// Newton

/// Ergebnis von [`newton`].
#[derive(Clone, Debug)]
pub struct Misiurewicz {
    pub point: RefPoint,
    /// Kleinste Präperiode q' ≥ 1 (Zählung ab `Z_0 = 0`).
    pub preperiod: u32,
    /// Kleinste Periode p' (Teiler der gesuchten Periode).
    pub period: u32,
    /// Multiplikator `D` des Zyklus: `log2 |D|`.
    pub multiplier_log2: f64,
    /// `arg D` im Bogenmaß, in `(−π, π]`.
    pub multiplier_arg: f64,
    /// Newton-Schritte.
    pub steps: u32,
}

impl Misiurewicz {
    pub fn spiral(&self) -> Spiral {
        Spiral::from_multiplier(self.multiplier_log2, self.multiplier_arg)
    }
}

/// Optionen für [`newton`].
#[derive(Clone, Copy, Debug)]
pub struct MisiOptions {
    pub max_steps: u32,
    /// Nachkommabits des Ergebnisses (mindestens die des Startpunkts).
    pub bits: u32,
    /// Höchstzeit laut [`crate::nucleus::estimate_seconds`] je Schritt × 16; darüber
    /// [`MisiError::TooExpensive`] ohne zu rechnen.
    pub budget_seconds: f64,
}

impl Default for MisiOptions {
    fn default() -> Self {
        MisiOptions { max_steps: 64, bits: 0, budget_seconds: f64::INFINITY }
    }
}

/// Fehler von [`newton`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MisiError {
    Cancelled,
    /// Nur Mandelbrot und Multibrot.
    Unsupported,
    TooExpensive { estimate_seconds: f64 },
    /// Der Orbit entkommt vor `q + p`.
    Escaped,
    NotConverged,
}

impl From<Cancelled> for MisiError {
    fn from(_: Cancelled) -> Self {
        MisiError::Cancelled
    }
}

/// Auswertung eines Newton-Schritts: `f/f'` (oder `None`, wenn der Orbit entkommt).
fn newton_step(
    formula: FormulaId,
    cx: &Fixed,
    cy: &Fixed,
    q: u32,
    p: u32,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Option<Cx<FloatExp>>, Cancelled> {
    let d = hp::power_degree(formula) as i32;
    let Some(mut orb) = FixedOrbit::new(formula, cx, cy) else { return Ok(None) };
    let (q, p) = (q as usize, p as usize);
    let n_end = q + p;
    // Ringpuffer (Z_n, dZ_n) der letzten p + 1 Werte für h_j = Z_{j+p} − Z_j
    let mut ring: Vec<(Cx<FloatExp>, Cx<FloatExp>)> = vec![(Cx::zero(), Cx::zero()); p + 1];
    let mut dz = Cx::<FloatExp>::zero();
    let mut sum_h = Cx::<FloatExp>::zero();
    let mut zq: Option<(Fixed, Fixed, Cx<FloatExp>)> = None;
    for n in 0..=n_end {
        if n & 4095 == 0 && n > 0 {
            if is_cancelled(cancel) {
                return Err(Cancelled);
            }
            progress(n as f32 / n_end as f32);
        }
        if n > 0 {
            let prev = ring[(n - 1) % (p + 1)].0;
            orb.step();
            dz = deriv_step(prev, dz, d);
        }
        let z = orb.z();
        if z.norm().to_f64() > ESCAPE_NORM {
            return Ok(None);
        }
        if n >= p {
            let j = n - p;
            if j < q {
                let (zj, dzj) = ring[j % (p + 1)];
                let h = z - zj;
                // Nicht auflösbare Differenzen (Rundungsrauschen) zählen nicht
                if !h.norm().is_zero() && h.abs().log2_abs() > z.abs().log2_abs().max(zj.abs().log2_abs()) - 45.0 {
                    sum_h = sum_h + (dz - dzj) / h;
                }
            }
        }
        if n == q {
            zq = Some((orb.x().clone(), orb.y().clone(), dz));
        }
        if n == n_end {
            let (qx, qy, dzq) = zq.take().expect("q < q + p");
            let g = Cx::new(orb.x().sub(&qx).to_floatexp(), orb.y().sub(&qy).to_floatexp());
            if g.norm().is_zero() {
                return Ok(Some(Cx::zero()));
            }
            let ratio = (dz - dzq) / g - sum_h;
            if ratio.norm().is_zero() {
                return Ok(None);
            }
            return Ok(Some(Cx::one() / ratio));
        }
        ring[n % (p + 1)] = (z, dz);
    }
    Ok(None)
}

/// Kleinster Typ `(q', p')` mit `p' | p`, `q' ≤ q` am Punkt und der Multiplikator dazu.
/// Vergleich in floatexp mit relativer Toleranz 2⁻⁴⁰.
pub fn classify(formula: FormulaId, point: &RefPoint, q: u32, p: u32) -> Option<(u32, u32, Cx<FloatExp>)> {
    if !hp::is_power_formula(formula) || q == 0 || p == 0 {
        return None;
    }
    let d = hp::power_degree(formula) as i32;
    let frac = hp::frac_limbs(point);
    let (cx, cy) = point.to_fixed(frac);
    let mut orb = FixedOrbit::new(formula, &cx, &cy)?;
    let divisors: Vec<u32> = (1..=p).filter(|k| p.is_multiple_of(*k)).collect();
    let (qs, ps) = (q as usize, p as usize);
    let mut ring: Vec<Cx<FloatExp>> = vec![Cx::zero(); ps + 1];
    // Je Teiler: kleinstes q', ab dem die Wiederholung bis q durchgehend gilt; Multiplikator ab q
    let mut first_ok: Vec<Option<usize>> = vec![None; divisors.len()];
    let mut mult: Vec<Cx<FloatExp>> = vec![Cx::one(); divisors.len()];
    for n in 0..=qs + ps {
        if n > 0 {
            orb.step();
        }
        let z = orb.z();
        if z.norm().to_f64() > ESCAPE_NORM {
            return None;
        }
        for (i, &pd) in divisors.iter().enumerate() {
            let pd = pd as usize;
            if n > pd && n - pd <= qs {
                let k = n - pd; // q' = k ≥ 1
                let zk = ring[k % (ps + 1)];
                let diff = (z - zk).abs().log2_abs();
                let scale = z.abs().log2_abs().max(zk.abs().log2_abs()).max(-1000.0);
                if diff < scale - 40.0 {
                    first_ok[i].get_or_insert(k);
                } else {
                    first_ok[i] = None;
                }
            }
            // Multiplikator über Z_q … Z_{q+pd−1} (auf dem Zyklus)
            if n >= qs && n < qs + pd {
                mult[i] = mult[i] * fprime(z, d);
            }
        }
        ring[n % (ps + 1)] = z;
    }
    divisors
        .iter()
        .zip(first_ok.iter().zip(mult))
        .find_map(|(&pd, (ok, m))| ok.map(|k| (k as u32, pd, m)))
}

/// Voller Newton zum Misiurewicz-Punkt mit Präperiode `q` und Periode `p` ab `start`.
pub fn newton(
    formula: FormulaId,
    start: &RefPoint,
    q: u32,
    p: u32,
    opts: &MisiOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Misiurewicz, MisiError> {
    if !hp::is_power_formula(formula) {
        return Err(MisiError::Unsupported);
    }
    if crate::reference::is_far_point(start) {
        return Err(MisiError::Escaped);
    }
    if q == 0 || p == 0 {
        return Err(MisiError::NotConverged);
    }
    let bits = opts.bits.max(start.frac_bits).max(128);
    let est = crate::nucleus::estimate_seconds(formula, (q + p) as u64, bits) * 16.0;
    if est > opts.budget_seconds {
        return Err(MisiError::TooExpensive { estimate_seconds: est });
    }
    let frac = limbs_for_bits(bits);
    let (mut cx, mut cy) = start.with_frac_bits(64 * frac as u32).to_fixed(frac);
    let ulp_log2 = -(64.0 * frac as f64);
    let mut steps = 0u32;
    let mut prev_step_log2 = f64::INFINITY;
    let mut stagnant = 0;
    let mut last_good: Option<(Fixed, Fixed, Cx<FloatExp>)> = None;
    let report = |steps: u32, f: f32| {
        let expected = (steps + 4).max(12) as f32;
        progress(((steps as f32 + f.clamp(0.0, 1.0)) / expected).min(0.99));
    };
    let mut converged = false;
    while steps < opts.max_steps {
        if is_cancelled(cancel) {
            return Err(MisiError::Cancelled);
        }
        let st = match newton_step(formula, &cx, &cy, q, p, cancel, &|f| report(steps, f))? {
            Some(s) => s,
            None => {
                // entkommen: letzten Schritt halbieren
                let Some((px, py, st)) = last_good.as_mut() else { return Err(MisiError::Escaped) };
                *st = st.scale(0.5);
                if st.abs().log2_abs() < ulp_log2 {
                    return Err(MisiError::Escaped);
                }
                cx = px.sub(&Fixed::from_floatexp(st.re, frac));
                cy = py.sub(&Fixed::from_floatexp(st.im, frac));
                steps += 1;
                continue;
            }
        };
        steps += 1;
        let sl = st.abs().log2_abs();
        if !sl.is_finite() || sl < ulp_log2 + 4.0 {
            converged = true;
            break;
        }
        if sl >= prev_step_log2 - 0.5 && sl < ulp_log2 + 24.0 {
            stagnant += 1;
            if stagnant >= 2 {
                converged = true;
                break;
            }
        }
        prev_step_log2 = sl;
        last_good = Some((cx.clone(), cy.clone(), st));
        cx = cx.sub(&Fixed::from_floatexp(st.re, frac));
        cy = cy.sub(&Fixed::from_floatexp(st.im, frac));
    }
    if !converged {
        return Err(MisiError::NotConverged);
    }
    let point = RefPoint::from_fixed(&cx, &cy);
    let (pq, pp, m) = classify(formula, &point, q, p).ok_or(MisiError::NotConverged)?;
    progress(1.0);
    let arg = {
        let a = m.abs();
        if a.is_zero() {
            0.0
        } else {
            let u = m.scale_by(FloatExp::one() / a);
            u.im.to_f64().atan2(u.re.to_f64())
        }
    };
    Ok(Misiurewicz {
        point,
        preperiod: pq,
        period: pp,
        multiplier_log2: m.abs().log2_abs(),
        multiplier_arg: arg,
        steps,
    })
}

// ------------------------------------------------------------------------------------------------
// Spirale

/// Spiral-Kennzahlen aus dem Multiplikator `D` (Selbstähnlichkeit `M − c_M ≈ D·(M − c_M)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spiral {
    /// `log2 |D|`: Nach einer Vergrößerung um `|D|` wiederholt sich das Bild (gedreht).
    pub repeat_zoom_log2: f64,
    /// `arg D` (Bogenmaß, `(−π, π]`).
    pub turn: f64,
}

impl Spiral {
    pub fn from_multiplier(log2_abs: f64, arg: f64) -> Spiral {
        Spiral { repeat_zoom_log2: log2_abs, turn: arg }
    }

    /// Drehung des Bildinhalts je Verdopplung des Zooms (Bogenmaß). Für ein Bild, das beim Zoomen
    /// gleich aussieht, muss die **Ansicht** um das Negative davon gedreht werden.
    pub fn turn_per_zoom_doubling(&self) -> f64 {
        if self.repeat_zoom_log2.abs() < 1e-9 { 0.0 } else { self.turn / self.repeat_zoom_log2 }
    }

    /// Drehung in Grad je Zoom × 10 (Anzeige für Experten).
    pub fn degrees_per_zoom10(&self) -> f64 {
        self.turn_per_zoom_doubling().to_degrees() * std::f64::consts::LOG2_10
    }

    /// Abstoßend genug für eine sichtbare Spirale (|D| > 1; bei |D| ≈ 1 dreht sie „durch“).
    pub fn is_repelling(&self) -> bool {
        self.repeat_zoom_log2 > 0.05
    }

    /// Als Spirale sichtbar: abstoßend und mindestens 45° Drehung je Zoom × 10, also eine ganze
    /// Umdrehung innerhalb von höchstens 8 Zehnerpotenzen. Flachere Punkte zeigen im Bild nur eine
    /// Verzweigung von Fäden (gemessen im Seepferdchental, QA-Bericht).
    pub fn is_visible(&self) -> bool {
        self.is_repelling() && self.degrees_per_zoom10().abs() >= 45.0
    }

    /// Gut sichtbare Spirale (45° … 500° je Zoom × 10): nicht zu flach, nicht zu eng.
    pub fn is_pleasant(&self) -> bool {
        self.is_visible() && self.degrees_per_zoom10().abs() <= 500.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;
    use crate::location::parse_decimal_fixed;

    fn pt(re: &str, im: &str, bits: u32) -> RefPoint {
        RefPoint { re: parse_decimal_fixed(re, bits).unwrap(), im: parse_decimal_fixed(im, bits).unwrap(), frac_bits: bits }
    }

    fn deg(m: &Misiurewicz) -> f64 {
        m.multiplier_arg.to_degrees()
    }

    #[test]
    fn newton_finds_c_equals_i() {
        // c = i: 0, i, −1+i, −i, −1+i, … → (q, p) = (2, 2), D = 2(−1+i)·2(−i) = 4 + 4i
        let cancel = AtomicBool::new(false);
        let m = newton(FormulaId::Mandelbrot, &pt("0.05", "0.95", 128), 2, 2, &MisiOptions::default(), &cancel, &no_progress)
            .unwrap();
        let (re, im) = m.point.to_f64();
        assert!(re.abs() < 1e-30 && (im - 1.0).abs() < 1e-30, "{re} {im}");
        assert_eq!((m.preperiod, m.period), (2, 2));
        let d = (m.multiplier_log2.exp2() * m.multiplier_arg.cos(), m.multiplier_log2.exp2() * m.multiplier_arg.sin());
        assert!((d.0 - 4.0).abs() < 1e-9 && (d.1 - 4.0).abs() < 1e-9, "{d:?}");
        assert!(m.steps < 12, "{} Schritte", m.steps);
        let s = m.spiral();
        assert!((s.degrees_per_zoom10() - 45.0 * std::f64::consts::LOG2_10 / 32f64.sqrt().log2()).abs() < 1e-6);
    }

    #[test]
    fn newton_is_exact_beyond_f64() {
        // Start 1e-50 neben i, 320 Bit: Konvergenz weit unter f64
        let cancel = AtomicBool::new(false);
        let start = pt("0.00000000000000000000000000000000000000000000000001", "1.00000000000000000000000000000000000000000000000001", 320);
        let m = newton(FormulaId::Mandelbrot, &start, 2, 2, &MisiOptions { bits: 320, ..Default::default() }, &cancel, &no_progress)
            .unwrap();
        let want = pt("0", "1", m.point.frac_bits);
        let off = crate::location::fixed_pair_to_cfexp(&(&m.point.re - &want.re), &(&m.point.im - &want.im), m.point.frac_bits);
        assert!(off.log2_abs() < -300.0, "Abstand 2^{}", off.log2_abs());
    }

    #[test]
    fn devaney_point_m41() {
        // Devaney: Spiralzentrum mit arg D ≈ 119,553°
        let cancel = AtomicBool::new(false);
        let scan = domains(FormulaId::Mandelbrot, &pt("-0.10109636", "0.95628651", 128), &[1, 2, 3], 2000, None, &cancel, &no_progress)
            .unwrap();
        let h = scan.hits.iter().find(|h| h.period == 1).unwrap();
        let m = newton(
            FormulaId::Mandelbrot,
            &pt("-0.10109636", "0.95628651", 128),
            h.preperiod,
            1,
            &MisiOptions::default(),
            &cancel,
            &no_progress,
        )
        .unwrap();
        assert_eq!((m.preperiod, m.period), (4, 1));
        assert!((deg(&m) - 119.55).abs() < 0.01, "arg D = {}", deg(&m));
        let (re, im) = m.point.to_f64();
        assert!((re + 0.101096363845622).abs() < 1e-12 && (im - 0.956286510809142).abs() < 1e-12);
    }

    #[test]
    fn seahorse_domains_find_m_30_33() {
        let t0 = std::time::Instant::now();
        let cancel = AtomicBool::new(false);
        let c = pt("-0.7436", "0.1318", 128);
        let periods: Vec<u32> = (1..=40).collect();
        let scan = domains(FormulaId::Mandelbrot, &c, &periods, 20_000, None, &cancel, &no_progress).unwrap();
        let mut found = Vec::new();
        for h in &scan.hits {
            if let Ok(m) = newton(FormulaId::Mandelbrot, &c, h.preperiod, h.period, &MisiOptions::default(), &cancel, &no_progress)
            {
                found.push(m);
            }
        }
        let want = (-0.743608256744596, 0.131787411550946);
        let hit = found
            .iter()
            .find(|m| {
                let (re, im) = m.point.to_f64();
                (re - want.0).abs() < 1e-12 && (im - want.1).abs() < 1e-12
            })
            .expect("M_{30,33}");
        assert_eq!((hit.preperiod, hit.period), (30, 33));
        assert!((hit.multiplier_log2.exp2() - 18.2287).abs() < 1e-3);
        assert!(t0.elapsed().as_secs_f64() < 5.0, "{:?}", t0.elapsed());
        assert!(!scan.partials.is_empty() && scan.partials[0] == 1);
    }

    /// Ringwerte um c in f64 (log(1 + Fluchtzeit)); innen = großer Wert.
    fn ring(c: (f64, f64), rho: f64, n: usize) -> Vec<f64> {
        (0..n)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                let (a, b) = (c.0 + rho * t.cos(), c.1 + rho * t.sin());
                let (mut x, mut y) = (0.0f64, 0.0f64);
                let mut v = 3000.0;
                for k in 0..3000 {
                    let xx = x * x - y * y + a;
                    y = 2.0 * x * y + b;
                    x = xx;
                    if x * x + y * y > 1e8 {
                        v = k as f64;
                        break;
                    }
                }
                (1.0 + v).ln()
            })
            .collect()
    }

    fn corr_shift(v: &[f64], w: &[f64], shift: usize) -> f64 {
        let n = v.len();
        let mv = v.iter().sum::<f64>() / n as f64;
        let mw = w.iter().sum::<f64>() / n as f64;
        let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
        for i in 0..n {
            let a = v[i] - mv;
            let b = w[(i + shift) % n] - mw;
            sxy += a * b;
            sxx += a * a;
            syy += b * b;
        }
        sxy / (sxx * syy).sqrt()
    }

    #[test]
    fn self_similarity_at_c_equals_i() {
        // Das Ringbild bei ρ/|D| gleicht dem bei ρ, um arg D gedreht (Tan Lei)
        let cancel = AtomicBool::new(false);
        let m = newton(FormulaId::Mandelbrot, &pt("0.05", "0.95", 128), 2, 2, &MisiOptions::default(), &cancel, &no_progress)
            .unwrap();
        let c = m.point.to_f64();
        let n = 4096;
        let rho = 1e-3;
        let v1 = ring(c, rho, n);
        let v2 = ring(c, rho / m.multiplier_log2.exp2(), n);
        let sh = ((m.multiplier_arg / std::f64::consts::TAU).rem_euclid(1.0) * n as f64).round() as usize;
        let with = corr_shift(&v2, &v1, sh);
        let without = corr_shift(&v2, &v1, 0);
        assert!(with > 0.95, "mit Drehung {with}");
        assert!(without < 0.8, "ohne Drehung {without}");
    }

    #[test]
    fn multibrot_and_errors() {
        let cancel = AtomicBool::new(false);
        // z³ + c: Z_3 = Z_2 mit Z_2 = ωc (ω = e^{2πi/3}) ⇒ c² = ω − 1, Typ (2, 1), D = 3(1 − ω²), |D| = 3√3
        let start = pt("0.34", "1.27", 128);
        let m = newton(FormulaId::Multibrot3, &start, 2, 1, &MisiOptions::default(), &cancel, &no_progress).unwrap();
        let (re, im) = m.point.to_f64();
        let w = (-0.5f64, 3f64.sqrt() / 2.0);
        // c² = ω − 1
        let c2 = (re * re - im * im, 2.0 * re * im);
        assert!((c2.0 - (w.0 - 1.0)).abs() < 1e-12 && (c2.1 - w.1).abs() < 1e-12, "{re} {im}");
        assert_eq!((m.preperiod, m.period), (2, 1));
        assert!((m.multiplier_log2.exp2() - 27f64.sqrt()).abs() < 1e-9);
        let start = pt("0.0", "1.1", 128);
        assert_eq!(
            newton(FormulaId::BurningShip, &start, 2, 2, &MisiOptions::default(), &cancel, &no_progress).unwrap_err(),
            MisiError::Unsupported
        );
        assert!(matches!(
            newton(FormulaId::Mandelbrot, &start, 2, 2, &MisiOptions { budget_seconds: 0.0, ..Default::default() }, &cancel, &no_progress),
            Err(MisiError::TooExpensive { .. })
        ));
    }
}
