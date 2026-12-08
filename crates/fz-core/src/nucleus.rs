//! Periodensuche (Ball-Methode), Newton zum Minibrot-Kern und Größenschätzung.
//! Für Mandelbrot und Multibrot (holomorphe Potenzformeln `z^d + c`).
//!
//! - [`find_period`]: Die Scheibe `|c − C| < r` wird von `c ↦ Z_n(c)` näherungsweise auf die
//!   Scheibe um `Z_n` mit Radius `r·|dZ_n/dc|` abgebildet. Enthält sie die 0, liegt ein Kern der
//!   Periode `n` in der Startscheibe.
//! - [`newton_nucleus`]: löst `Z_p(c) = 0` mit `c ← c − Z_p/Z_p'`. `Z_p` kommt aus dem Festkomma-
//!   Orbit, `Z_p'` läuft in floatexp mit; der Quotient ist floatexp und wird auf den Festkomma-
//!   Punkt addiert (keine Bignum-Division).
//! - Größe: `size = 1 / (β·λ^{d/(d−1)})` mit `λ = Π_{i=1}^{p−1} f'(Z_i)` und
//!   `β = 1 + Σ_{i=1}^{p−1} 1/λ_i` (für d = 2 die bekannte Formel `1/(β·λ²)`).
//!
//! Herleitung: `docs/herleitung/referenzorbit-perioden-newton.md`.

use std::sync::atomic::AtomicBool;

use fz_num::Cx;
use fz_num::fixed::{Fixed, limbs_for_bits};
use fz_num::floatexp::{FloatExp, Real};
use fz_num::orbit::Threads;

use crate::formula::FormulaId;
use crate::frame::{Cancelled, Progress, is_cancelled};
use crate::hp::{self, RefPoint};
use crate::reference::deriv_step;
use crate::types::Fexp;

/// Fluchtgrenze für Periodensuche und Newton (|Z|² > 1e6, wie `find_minibrot.py`): das Kriterium
/// ist eine lineare Näherung und darf kurz nach dem Entkommen noch greifen; klein genug, dass das
/// Festkomma-Limb beim nächsten Schritt nie überläuft (|Z|^5 ≤ 1e15 < 2^64 für Multibrot 5).
const SEARCH_ESCAPE_NORM: f64 = 1e6;

/// Ball-Periode am Punkt `center` für den Radius `radius`: das erste `n ≤ max_iter` mit
/// `|Z_n| < r·|dZ_n/dc|`, oder `None` (entkommen oder `max_iter`).
pub fn find_period(
    formula: FormulaId,
    center: &RefPoint,
    radius: Fexp,
    max_iter: u64,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Option<u32>, Cancelled> {
    if !hp::is_power_formula(formula) || crate::reference::is_far_point(center) {
        return Ok(None);
    }
    let frac = hp::frac_limbs(center);
    let (cx, cy) = center.to_fixed(frac);
    let d = hp::power_degree(formula) as i32;
    let r2 = hp::fe_of(radius) * hp::fe_of(radius);
    let mut dz = Cx::<FloatExp>::zero();
    let mut prev = Cx::<FloatExp>::zero();
    let mut found = None;
    let mut cancelled = false;
    hp::run_orbit(formula, &cx, &cy, max_iter, Threads::Auto, |n, x, y| {
        if n & 1023 == 0 && n > 0 {
            if is_cancelled(cancel) {
                cancelled = true;
                return false;
            }
            progress((n as f64 / max_iter.max(1) as f64) as f32);
        }
        let z = Cx::new(x, y);
        if n > 0 {
            dz = deriv_step(prev, dz, d);
            let norm = z.norm();
            if norm.to_f64() > SEARCH_ESCAPE_NORM {
                return false;
            }
            if norm < r2 * dz.norm() {
                found = Some(n as u32);
                return false;
            }
        }
        prev = z;
        true
    });
    if cancelled { Err(Cancelled) } else { Ok(found) }
}

/// Ergebnis von [`newton_nucleus`].
#[derive(Clone, Debug)]
pub struct Nucleus {
    /// Kern (Nachkommabits mindestens wie der Startpunkt, bei `refine_for_zoom` passend zur Größe).
    pub point: RefPoint,
    pub period: u32,
    /// Größenschätzung |size| (etwa halbe Breite des Minibrots in der komplexen Ebene).
    pub size: Fexp,
    /// Winkel der komplexen Größe (Drehung des Minibrots), nur für d = 2 aussagekräftig.
    pub size_arg: f64,
    /// Newton-Schritte insgesamt.
    pub steps: u32,
}

/// Optionen für [`newton_nucleus`].
#[derive(Clone, Copy, Debug)]
pub struct NewtonOptions {
    pub max_steps: u32,
    /// Höchstzeit laut Schätzung ([`estimate_seconds`] × erwartete Schritte). Darüber: Fehler
    /// [`NucleusError::TooExpensive`] ohne zu rechnen.
    pub budget_seconds: f64,
    /// Präzision nach der Konvergenz so erhöhen, dass der Kern auch beim Zoom auf das Minibrot
    /// (Zoom ≈ 1/size, Bildhöhe bis 4320) genau genug ist.
    pub refine_for_zoom: bool,
}

impl Default for NewtonOptions {
    fn default() -> Self {
        NewtonOptions { max_steps: 64, budget_seconds: 10.0, refine_for_zoom: false }
    }
}

/// Fehler von [`newton_nucleus`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NucleusError {
    Cancelled,
    /// Formel ohne Newton (nur Mandelbrot/Multibrot).
    Unsupported,
    /// Geschätzte Laufzeit über dem Budget.
    TooExpensive { estimate_seconds: f64 },
    /// Der Orbit entkommt vor der Periode (Startpunkt zu weit weg).
    Escaped,
    /// Keine Konvergenz in `max_steps` Schritten.
    NotConverged,
}

impl From<Cancelled> for NucleusError {
    fn from(_: Cancelled) -> Self {
        NucleusError::Cancelled
    }
}

/// Geschätzte Sekunden für `iterations` Orbit-Iterationen bei `frac_bits` Nachkommabits
/// (einthreadig, ADX-Kern; Modell aus K1: 1,7 µs bei 54 Limbs, Exponent 1,6, Formelfaktor =
/// Produkte/3).
pub fn estimate_seconds(formula: FormulaId, iterations: u64, frac_bits: u32) -> f64 {
    let l = (limbs_for_bits(frac_bits) + 1) as f64;
    let per_iter = 0.05e-6 + 1.7e-6 * (l / 54.0).powf(1.6) * hp::products_per_iter(formula) as f64 / 3.0;
    // dZ, λ, β in floatexp: ~0.1 µs pro Iteration
    iterations as f64 * (per_iter + 0.1e-6)
}

/// Auswertung am Punkt c: `Z_p`, `dZ_p/dc` und die Größe (aus λ, β). `None`, wenn der Orbit
/// vorher entkommt.
struct Eval {
    zp: Cx<FloatExp>,
    dzp: Cx<FloatExp>,
    lambda: Cx<FloatExp>,
    beta: Cx<FloatExp>,
}

/// `progress`: Anteil der schon gerechneten Iterationen (alle 4096 Schritte).
fn eval(
    formula: FormulaId,
    cx: &Fixed,
    cy: &Fixed,
    p: u32,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Option<Eval>, Cancelled> {
    let d = hp::power_degree(formula) as i32;
    let mut dz = Cx::<FloatExp>::zero();
    let mut prev = Cx::<FloatExp>::zero();
    let mut lambda = Cx::<FloatExp>::one();
    let mut beta = Cx::<FloatExp>::one();
    let mut zp = None;
    let mut cancelled = false;
    hp::run_orbit(formula, cx, cy, p as u64, Threads::Auto, |n, x, y| {
        if n & 4095 == 0 && n > 0 {
            if is_cancelled(cancel) {
                cancelled = true;
                return false;
            }
            progress((n as f64 / p.max(1) as f64) as f32);
        }
        let z = Cx::new(x, y);
        if n > 0 {
            dz = deriv_step(prev, dz, d);
            if (n as u32) < p {
                // λ_n = λ_{n−1}·f'(Z_n), β += 1/λ_n
                lambda = lambda * fprime(z, d);
                beta = beta + Cx::one() / lambda;
            }
            if n as u32 == p {
                zp = Some(z);
                return false;
            }
            if z.norm().to_f64() > SEARCH_ESCAPE_NORM {
                return false;
            }
        }
        prev = z;
        true
    });
    if cancelled {
        return Err(Cancelled);
    }
    Ok(zp.map(|zp| Eval { zp, dzp: dz, lambda, beta }))
}

/// f'(z) = d·z^{d−1}
#[inline]
fn fprime(z: Cx<FloatExp>, d: i32) -> Cx<FloatExp> {
    let mut p = z;
    for _ in 2..d {
        p = p * z;
    }
    p.scale(d as f64)
}

/// |size| und Winkel aus λ, β: size = 1/(β·λ^{d/(d−1)}).
fn size_of(e: &Eval, d: i32) -> (FloatExp, f64) {
    let lam_abs = e.lambda.abs();
    let beta_abs = e.beta.abs();
    let k = d as f64 / (d as f64 - 1.0);
    // |λ|^k über log2
    let l2 = lam_abs.log2_abs() * k + beta_abs.log2_abs();
    let size = FloatExp::from_mant_exp(1.0, 0) / FloatExp::from_mant_exp((l2 - l2.floor()).exp2(), l2.floor() as i64);
    // Winkel über die auf Betrag 1 normierten Werte (λ kann in f64 überlaufen)
    let arg = |c: Cx<FloatExp>, a: FloatExp| {
        if a.is_zero() {
            return 0.0;
        }
        let u = c.scale_by(FloatExp::one() / a);
        u.im.to_f64().atan2(u.re.to_f64())
    };
    (size, -(arg(e.beta, beta_abs) + k * arg(e.lambda, lam_abs)))
}

/// Newton zum Kern der Periode `period` ab `start`.
pub fn newton_nucleus(
    formula: FormulaId,
    start: &RefPoint,
    period: u32,
    opts: &NewtonOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Nucleus, NucleusError> {
    if !hp::is_power_formula(formula) {
        return Err(NucleusError::Unsupported);
    }
    if crate::reference::is_far_point(start) {
        return Err(NucleusError::Escaped);
    }
    if period == 0 {
        return Err(NucleusError::NotConverged);
    }
    let d = hp::power_degree(formula) as i32;
    let mut bits = start.frac_bits.max(128);
    let est = estimate_seconds(formula, period as u64, bits) * 16.0;
    if est > opts.budget_seconds {
        return Err(NucleusError::TooExpensive { estimate_seconds: est });
    }
    let mut frac = limbs_for_bits(bits);
    let (mut cx, mut cy) = start.with_frac_bits(64 * frac as u32).to_fixed(frac);
    let mut steps = 0u32;
    let mut refinements = 0;
    // Fortschritt: Newton braucht meist um die 10 Schritte (einige mehr nach einer Erhöhung der
    // Präzision). Geschätzte Gesamtzahl `max(12, Schritte + 4)`; innerhalb eines Schritts zählt der
    // Anteil der Iterationen (für die Restzeit bei großen Perioden, ein Schritt kann Minuten dauern).
    let report = |steps: u32, f: f32| {
        let expected = (steps + 4).max(12) as f32;
        progress(((steps as f32 + f.clamp(0.0, 1.0)) / expected).min(0.99));
    };
    loop {
        // Newton bei der aktuellen Präzision bis zur Konvergenz
        let ulp_log2 = -(64.0 * frac as f64);
        let mut prev_step_log2 = f64::INFINITY;
        let mut stagnant = 0;
        let mut last_eval: Option<Eval> = None;
        let mut last_good: Option<(Fixed, Fixed, Cx<FloatExp>)> = None;
        let mut converged = false;
        while steps < opts.max_steps {
            if is_cancelled(cancel) {
                return Err(NucleusError::Cancelled);
            }
            report(steps, 0.0);
            let ev = match eval(formula, &cx, &cy, period, cancel, &|f| report(steps, f))? {
                Some(ev) => ev,
                None => {
                    // entkommen: Schritt halbieren (Rückverfolgung), sonst aufgeben
                    let Some((px, py, st)) = last_good.as_mut() else { return Err(NucleusError::Escaped) };
                    *st = st.scale(0.5);
                    if st.abs().log2_abs() < ulp_log2 {
                        return Err(NucleusError::Escaped);
                    }
                    cx = px.sub(&Fixed::from_floatexp(st.re, frac));
                    cy = py.sub(&Fixed::from_floatexp(st.im, frac));
                    steps += 1;
                    continue;
                }
            };
            steps += 1;
            if ev.dzp.norm().is_zero() {
                return Err(NucleusError::NotConverged);
            }
            let step = ev.zp / ev.dzp;
            let sl = step.abs().log2_abs();
            last_eval = Some(ev);
            if !sl.is_finite() || sl < ulp_log2 + 4.0 {
                converged = true;
                break;
            }
            if sl >= prev_step_log2 - 0.5 && sl < ulp_log2 + 24.0 {
                // Schrittweite sinkt nicht mehr: Rundungsrauschen erreicht
                stagnant += 1;
                if stagnant >= 2 {
                    converged = true;
                    break;
                }
            }
            prev_step_log2 = sl;
            last_good = Some((cx.clone(), cy.clone(), step));
            cx = cx.sub(&Fixed::from_floatexp(step.re, frac));
            cy = cy.sub(&Fixed::from_floatexp(step.im, frac));
        }
        let Some(ev) = last_eval.filter(|_| converged) else { return Err(NucleusError::NotConverged) };
        let (size, size_arg) = size_of(&ev, d);
        // Präzision für den Zoom auf das Minibrot: log2(1/size) + log2(4320) + 64 (+ Reserve)
        let want = if opts.refine_for_zoom { (-size.log2_abs()).max(0.0) as u32 + 13 + 64 + 16 } else { 0 };
        if want > bits && refinements < 4 {
            refinements += 1;
            bits = want;
            let est = estimate_seconds(formula, period as u64, bits) * 8.0;
            if est > opts.budget_seconds {
                return Err(NucleusError::TooExpensive { estimate_seconds: est });
            }
            frac = limbs_for_bits(bits);
            cx = cx.with_frac(frac);
            cy = cy.with_frac(frac);
            continue;
        }
        progress(1.0);
        return Ok(Nucleus {
            point: RefPoint::from_fixed(&cx, &cy),
            period,
            size: hp::fexp_of(size),
            size_arg,
            steps,
        });
    }
}

/// Größenschätzung am (bereits gefundenen) Kern.
pub fn minibrot_size(formula: FormulaId, nucleus: &RefPoint, period: u32, cancel: &AtomicBool) -> Result<Option<(Fexp, f64)>, Cancelled> {
    if !hp::is_power_formula(formula) || period == 0 {
        return Ok(None);
    }
    let frac = hp::frac_limbs(nucleus);
    let (cx, cy) = nucleus.to_fixed(frac);
    Ok(eval(formula, &cx, &cy, period, cancel, &|_| {})?.map(|e| {
        let (s, a) = size_of(&e, hp::power_degree(formula) as i32);
        (hp::fexp_of(s), a)
    }))
}

/// Kenndaten eines gefundenen Kerns für die Ziel-Tiefen (Entdecken V2, `navigate.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NucleusDetails {
    /// |size| (wie [`Nucleus::size`]).
    pub size: Fexp,
    /// Winkel der komplexen Größe `s = 1/(β·λ^{d/(d−1)})` (wie [`Nucleus::size_arg`]).
    pub size_arg: f64,
    /// Atom-Domänen-Größe `|Z_q| / |dZ_p/dc|` mit `q = argmin_{1 ≤ q < p} |Z_q|` (Heiland-Allen 2013,
    /// „Atom domain size estimation“); etwa die Größe der eingebetteten Julia-Menge um das Minibrot.
    /// `None` für p = 1.
    pub atom_size: Option<Fexp>,
    /// Das `q` dazu (Periode der umgebenden Struktur).
    pub atom_period: Option<u32>,
}

/// Komplexe Größe und Atom-Domänen-Größe am (bereits gefundenen) Kern, in einem Orbit-Durchlauf.
/// Neu in P7 (additiv; `newton_nucleus` bleibt unverändert).
pub fn nucleus_details(
    formula: FormulaId,
    nucleus: &RefPoint,
    period: u32,
    cancel: &AtomicBool,
) -> Result<Option<NucleusDetails>, Cancelled> {
    if !hp::is_power_formula(formula) || period == 0 {
        return Ok(None);
    }
    let d = hp::power_degree(formula) as i32;
    let frac = hp::frac_limbs(nucleus);
    let (cx, cy) = nucleus.to_fixed(frac);
    let mut dz = Cx::<FloatExp>::zero();
    let mut prev = Cx::<FloatExp>::zero();
    let mut lambda = Cx::<FloatExp>::one();
    let mut beta = Cx::<FloatExp>::one();
    let mut best: Option<(f64, u32, Cx<FloatExp>, Cx<FloatExp>)> = None;
    let mut done = false;
    let mut cancelled = false;
    hp::run_orbit(formula, &cx, &cy, period as u64, Threads::Auto, |n, x, y| {
        if n & 4095 == 0 && n > 0 && is_cancelled(cancel) {
            cancelled = true;
            return false;
        }
        let z = Cx::new(x, y);
        if n > 0 {
            dz = deriv_step(prev, dz, d);
            if (n as u32) < period {
                lambda = lambda * fprime(z, d);
                beta = beta + Cx::one() / lambda;
                let l = z.norm().log2_abs();
                if best.is_none_or(|b| l < b.0) {
                    best = Some((l, n as u32, z, dz));
                }
            }
            if n as u32 == period {
                done = true;
                return false;
            }
            if z.norm().to_f64() > SEARCH_ESCAPE_NORM {
                return false;
            }
        }
        prev = z;
        true
    });
    if cancelled {
        return Err(Cancelled);
    }
    if !done {
        return Ok(None);
    }
    let ev = Eval { zp: Cx::zero(), dzp: dz, lambda, beta };
    let (s, a) = size_of(&ev, d);
    // Rand der Atom-Domäne: |Z_p(c)| ≈ |dZ_p/dc|·|c − c_p| erreicht |Z_q(c_p)| (Z_q ändert sich dort kaum)
    let atom = best.and_then(|(_, q, z, _)| (!dz.norm().is_zero()).then(|| (hp::fexp_of(z.abs() / dz.abs()), q)));
    Ok(Some(NucleusDetails { size: hp::fexp_of(s), size_arg: a, atom_size: atom.map(|a| a.0), atom_period: atom.map(|a| a.1) }))
}

/// Zoom (log2), bei dem ein Minibrot der Größe `size` etwa den Anteil `fill` der Bildhöhe füllt.
/// Gemessen (find_minibrot.py): ein Minibrot ist etwa 2,35 × size hoch; Bildhöhe = 4/Zoom.
pub fn zoom_log2_for_size(size: Fexp, fill: f64) -> f64 {
    // 4 / zoom = 2.35 · size / fill  →  zoom = 4·fill / (2.35·size)
    (4.0 * fill / 2.35).log2() - size.log2_abs()
}

// ------------------------------------------------------------------------------------------------
// P5-1: Hochpräzisionsschritte ab einem Startwert (nach der Perturbationsphase in
// `nucleus_pert.rs`; Herleitung `docs/herleitung/referenzorbit-perioden-newton.md` §6). Additiv:
// `newton_nucleus` bleibt unverändert.

/// Abbruch der Hochpräzisionsschritte: Der zuletzt ausgewertete Punkt liegt höchstens
/// `Größe · 2^REFINE_TOL_LOG2` neben dem Kern. Dann stimmen Größe, Drehung und Atom-Domäne aus
/// dieser Auswertung, und der Kern nach dem letzten Schritt liegt noch `2^-40`-mal näher.
pub const REFINE_TOL_LOG2: f64 = -20.0;

/// Nachkommabits für den Zoom auf ein Minibrot der Größe `2^size_log2` (wie `refine_for_zoom`:
/// `log2(1/size) + log2(4320) + 64 + 16`).
pub fn bits_for_size(size_log2: f64) -> u32 {
    (-size_log2).max(0.0) as u32 + 13 + 64 + 16
}

/// Erwartete Zahl der Hochpräzisionsauswertungen von [`refine_from`] (für die Restzeit): Start mit
/// dem Abstand `2^err_log2` (und, falls bekannt, dem Abstand `2^prev_log2` des vorigen Punkts, dann
/// ist gleich eine Sekante möglich), Newton mit relativem Ableitungsfehler `2^eta_log2` (lineare
/// Konvergenz) bzw. quadratisch mit dem Maßstab `2^scale_log2 = |2·dZ_p/dc / d²Z_p/dc²|`, ab der
/// zweiten Auswertung exakte Sekante (`e'' = e'·e/Maßstab`, nicht unter `2^floor_log2`, der Präzision
/// der Auswertung). Ende wie in [`refine_from`]: Der ausgewertete Punkt liegt höchstens
/// `Größe · 2^REFINE_TOL_LOG2` vom Kern, oder sein Schritt bringt ihn sicher dorthin.
pub fn expected_refine_evals(
    err_log2: f64,
    prev_log2: Option<f64>,
    size_log2: f64,
    eta_log2: f64,
    scale_log2: f64,
    floor_log2: f64,
) -> u32 {
    let target = size_log2 + REFINE_TOL_LOG2;
    let mut prev = prev_log2;
    let mut e = err_log2;
    let mut n = 1u32;
    while n < 24 && e > target {
        let newton = e + eta_log2.max(e - scale_log2);
        // Sekante: Krümmung, mindestens die Rundungsgrenze ulp/|Δc|·2^8 (wie in `refine_from`)
        let secant = prev.map_or(f64::INFINITY, |p| e + (p - scale_log2 + 1.0).max(floor_log2 - p));
        let (next, margin) = if secant < newton { (secant, 4.0) } else { (newton, 8.0) };
        let next = next.max(floor_log2).min(e - 1.0);
        // Ende nach dieser Auswertung, wenn ihr Schritt sicher genügt (wie `refine_from`)
        if next <= target - margin && e - scale_log2 <= -30.0 {
            break;
        }
        prev = Some(e);
        e = next;
        n += 1;
    }
    n
}

/// Optionen für [`refine_from`].
#[derive(Clone, Copy, Debug)]
pub struct RefineOptions {
    /// Höchstzahl der Hochpräzisionsauswertungen.
    pub max_evals: u32,
    /// Größenschätzung (log2) aus der Perturbationsphase: Präzision von Anfang an passend.
    pub size_log2_hint: Option<f64>,
    /// log2 des größten erlaubten Abstands vom Start: läuft Newton mehr als 2^8-mal so weit, bricht
    /// es ab (die genaue Prüfung macht der Aufrufer).
    pub max_dist_log2: Option<f64>,
}

impl Default for RefineOptions {
    fn default() -> Self {
        RefineOptions { max_evals: 16, size_log2_hint: None, max_dist_log2: None }
    }
}

/// Stand von [`refine_from`] (Fortschritt, Restzeit).
#[derive(Clone, Copy, Debug)]
pub struct RefineStatus {
    /// Laufende Auswertung (ab 0).
    pub eval: u32,
    /// Anteil der Iterationen dieser Auswertung.
    pub frac: f32,
    /// Erwartete Zahl der Auswertungen insgesamt.
    pub expected_evals: u32,
    /// Nachkommabits dieser Auswertung.
    pub bits: u32,
}

/// Ergebnis von [`refine_from`].
#[derive(Clone, Debug)]
pub struct Refined {
    /// Kern (Nachkommabits mindestens [`bits_for_size`]), Größe, Drehung, `steps` = Auswertungen.
    pub nucleus: Nucleus,
    /// Größe und Atom-Domäne aus der letzten Auswertung (wie [`nucleus_details`]).
    pub details: NucleusDetails,
    /// Hochpräzisionsorbit `Z_0 … Z_p` am zuletzt ausgewerteten Punkt: eine fertige Referenz für die
    /// Ansicht am Ziel (Ball-Stopp mit `ball_quotient_log2`, oder als Kern-Orbit `period = Some(p)`,
    /// wenn der Punkt höchstens `Größe · 2^-50` neben dem Kern liegt).
    pub reference: crate::reference::Reference,
    /// log2 |letzter Newton-Schritt| (≈ Abstand des Referenzpunkts vom Kern).
    pub last_step_log2: f64,
    /// Geschätzter Fehler des Kerns (log2).
    pub err_log2: f64,
    /// Rechenzeit je Auswertung (Sekunden).
    pub eval_seconds: Vec<f64>,
    /// Verlauf je Auswertung (Diagnose, Messungen).
    pub trace: Vec<RefineTrace>,
}

/// Eine Hochpräzisionsauswertung von [`refine_from`].
#[derive(Clone, Copy, Debug)]
pub struct RefineTrace {
    /// Nachkommabits.
    pub bits: u32,
    /// log2 |Schritt| (≈ Abstand des ausgewerteten Punkts vom Kern).
    pub step_log2: f64,
    /// Sekante statt Newton.
    pub secant: bool,
    /// log2 |Z_p(c_k) / Z_p(c_{k−1})| (gemessene Konvergenz), NaN bei der ersten Auswertung.
    pub rho_log2: f64,
    /// log2 des Maßstabs der quadratischen Konvergenz `|2·dZ_p/dc / d²Z_p/dc²|`.
    pub scale_log2: f64,
    pub seconds: f64,
}

/// Eine Hochpräzisionsauswertung am Punkt `c`: Orbit `Z_0 … Z_p` (gespeichert, als [`Reference`]
/// verpackt) und `Z_p` in voller Präzision (`None`, wenn der Orbit vorher entkommt). Die
/// Referenz entsteht aus einer trivialen Rechnung von `reference::compute` (ein Wert), deren Orbit
/// ersetzt wird: So bleiben neue Felder der Vertragstypen automatisch richtig belegt.
///
/// [`Reference`]: crate::reference::Reference
fn hp_eval(
    formula: FormulaId,
    c: &RefPoint,
    period: u32,
    view: &crate::location::Location,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(crate::reference::Reference, Option<(dashu_int::IBig, dashu_int::IBig)>), Cancelled> {
    use crate::reference::{OrbitOptions, PeriodStop};
    let t0 = std::time::Instant::now();
    let frac = hp::frac_limbs(c);
    let (cx, cy) = c.to_fixed(frac);
    let p = period as u64;
    let mut z: Vec<crate::types::OrbitZ> = Vec::with_capacity(period as usize + 1);
    let mut cancelled = false;
    let mut escaped = None;
    let end = hp::run_orbit(formula, &cx, &cy, p, Threads::Auto, |n, x, y| {
        if n & 1023 == 0 && n > 0 {
            if is_cancelled(cancel) {
                cancelled = true;
                return false;
            }
            if n & 4095 == 0 {
                progress((n as f64 / p.max(1) as f64) as f32);
            }
        }
        z.push(hp::orbit_z_from(x, y));
        if Cx::new(x, y).norm().to_f64() > SEARCH_ESCAPE_NORM {
            escaped = Some(n as u32);
            return false;
        }
        true
    });
    if cancelled {
        return Err(Cancelled);
    }
    let o = OrbitOptions { stop: PeriodStop::None, threads: Threads::One, max_len: 2, ..OrbitOptions::new(0) };
    let mut r = crate::reference::compute(formula, c, view, &o, cancel, &|_| {})?;
    let mut orbit = (*r.orbit).clone();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in z.iter().skip(1) {
        let l = v.log2_abs();
        if l.is_finite() {
            lo = lo.min(l);
            hi = hi.max(l);
        }
    }
    orbit.z = z;
    orbit.period = None;
    orbit.escaped_at = escaped;
    orbit.min_log2 = if lo.is_finite() { lo } else { f64::NEG_INFINITY };
    orbit.max_log2 = hi;
    let exact = (escaped.is_none() && end.last_n == p && orbit.z.len() == period as usize + 1)
        // in Einheiten von 2^-frac_bits des Punkts (wie die Punkte selbst; die Sekante rechnet in diesen)
        .then(|| (end.last.0.to_ibig(c.frac_bits), end.last.1.to_ibig(c.frac_bits)));
    r.orbit = std::sync::Arc::new(orbit);
    r.max_iter = p;
    r.seconds = t0.elapsed().as_secs_f64();
    r.threads = end.threads;
    Ok((r, exact))
}

/// Newton zum Kern der Periode `period` in Hochpräzision ab `start` (z. B. dem Ergebnis der
/// Perturbationsphase): Jede Auswertung rechnet den Orbit `Z_0 … Z_p` (gespeichert, als Referenz
/// weiterverwendbar) und daraus parallel `dZ_p/dc`, `λ`, `β`, Atom-Domäne
/// (`nucleus_pert::orbit_derivs`). Schritt: Newton mit `dZ_p/dc` (relativer Fehler η ≈ 2⁻³⁵…2⁻⁴⁵,
/// also lineare Konvergenz), sobald es sich lohnt **exakte Sekante** durch die beiden letzten
/// `Z_p` in voller Präzision (Ganzzahl-Arithmetik, Ordnung 1,6; Herleitung §6.3). `first`: schon
/// gerechneter Orbit an genau `start` (mindestens `p + 1` Werte), spart die erste Auswertung.
/// `view`: Ort für `ref_offset`.
#[allow(clippy::too_many_arguments)]
pub fn refine_from(
    formula: FormulaId,
    start: &RefPoint,
    period: u32,
    view: &crate::location::Location,
    first: Option<crate::reference::Reference>,
    opts: &RefineOptions,
    cancel: &AtomicBool,
    progress: &(dyn Fn(RefineStatus) + Sync),
) -> Result<Refined, NucleusError> {
    use crate::nucleus_pert::{fexp_log2, orbit_derivs, pert_noise_log2, point_diff, size_from};
    use crate::reference::RefKind;
    use dashu_int::IBig;
    if !hp::is_power_formula(formula) {
        return Err(NucleusError::Unsupported);
    }
    if crate::reference::is_far_point(start) || period == 0 {
        return Err(NucleusError::Escaped);
    }
    let d = hp::power_degree(formula);
    let p = period as usize;
    let eta = pert_noise_log2(period);
    let mut bits = start.frac_bits.max(128);
    if let Some(s) = opts.size_log2_hint {
        bits = bits.max(bits_for_size(s));
    }
    let mut c = start.with_frac_bits(bits);
    let mut first = first.filter(|r| r.formula == formula && r.julia.is_none() && r.orbit.z.len() > p && r.point == *start);
    /// Verlauf je Auswertung.
    struct Hist {
        c: RefPoint,
        /// Z_p als floatexp und exakt (Ganzzahl mit `c.frac_bits` Nachkommabits)
        f: Cx<FloatExp>,
        fx: Option<(IBig, IBig)>,
        s: Cx<FloatExp>,
        sl: f64,
        secant: bool,
        /// erwarteter Faktor (log2) des Schritts
        factor: f64,
    }
    let mut hist: Vec<Hist> = Vec::new();
    let mut expected = 1u32;
    let mut eval_seconds = Vec::new();
    let mut trace = Vec::new();
    let mut eta_eff = eta;
    let mut distrust_secant = false;
    let to_fe = |re: &IBig, im: &IBig, b: u32| hp::cx_fe(crate::location::fixed_pair_to_cfexp(re, im, b));
    for k in 0..opts.max_evals {
        if is_cancelled(cancel) {
            return Err(NucleusError::Cancelled);
        }
        let t = std::time::Instant::now();
        let ebits = first.as_ref().map_or(c.frac_bits, |r| r.point.frac_bits);
        progress(RefineStatus { eval: k, frac: 0.0, expected_evals: expected, bits: ebits });
        let (mut r, zx) = match first.take() {
            Some(r) => (r, None),
            None => {
                let pr = |x: f32| progress(RefineStatus { eval: k, frac: x, expected_evals: expected, bits: ebits });
                hp_eval(formula, &c, period, view, cancel, &pr)?
            }
        };
        eval_seconds.push(t.elapsed().as_secs_f64());
        let b = r.point.frac_bits;
        if r.orbit.z.len() <= p {
            // entkommen vor p: letzten Schritt halbieren (Rückverfolgung)
            let Some(h) = hist.last_mut() else { return Err(NucleusError::Escaped) };
            h.s = h.s.scale(0.5);
            h.sl -= 1.0;
            if h.s.norm().is_zero() || h.sl < -(bits as f64) {
                return Err(NucleusError::Escaped);
            }
            c = sub_fe(&h.c, h.s, bits);
            continue;
        }
        let dv = orbit_derivs(formula, &r.orbit.z, period).ok_or(NucleusError::NotConverged)?;
        if dv.dzp.norm().is_zero() || !dv.dzp.re.is_finite() {
            return Err(NucleusError::NotConverged);
        }
        let (size_l, size_arg) = size_from(dv.dzp, dv.lambda, d);
        let need = bits_for_size(size_l);
        // Maßstab der quadratischen Konvergenz |2·dZ_p/dc / d²Z_p/dc²| (sonst die Atom-Domäne)
        let atom_l = dv.atom.map_or(size_l + 8.0, |(_, zq)| zq.abs().log2_abs() - dv.dzp.abs().log2_abs()).max(size_l);
        let curv_l = (dv.dzp.abs().log2_abs() + 1.0) - dv.d2zp.abs().log2_abs();
        let scale_l = if curv_l.is_finite() { curv_l } else { atom_l };
        let fk = zx.as_ref().map_or(dv.zp, |(re, im)| to_fe(re, im, b));
        // Schritt: Newton mit dZ_p/dc (relativer Fehler η: Rundung über p Schritte, gemessen an
        // der Konvergenz) oder Sekante durch die beiden letzten Werte Z_p. Exakt (beide Z_p in voller
        // Präzision): relativer Fehler ≈ |c_k − c_{k−1}|/Atom-Domäne + ulp/|c_k − c_{k−1}|; sonst
        // mindestens 2^-50 (Rundung der floatexp-Werte).
        let newton = fk / dv.dzp;
        let newton_sl = newton.abs().log2_abs();
        let mut rho = f64::NAN;
        if let Some(h) = hist.last() {
            rho = fk.abs().log2_abs() - h.f.abs().log2_abs();
            // Nach einem Newton-Schritt ist |Z_p(c_k)/Z_p(c_{k−1})| ≈ max(η, K·|s|): liegt das
            // deutlich über dem quadratischen Anteil, ist es der wirkliche Ableitungsfehler η.
            if !h.secant && rho.is_finite() && rho > h.sl - scale_l + 4.0 {
                eta_eff = eta_eff.max(rho);
            }
            // Hat eine Sekante viel weniger gebracht als erwartet: Maßstab falsch, ab jetzt Newton.
            if h.secant && rho.is_finite() && rho > h.factor + 12.0 {
                distrust_secant = true;
            }
        }
        let mut s = newton;
        let mut s_exact: Option<(IBig, IBig)> = None;
        let mut secant = false;
        let mut factor = eta_eff.max(newton_sl - scale_l);
        if let Some(h) = hist.last()
            && !distrust_secant
        {
            let dcv = point_diff(&r.point, &h.c);
            let dcl = dcv.abs().log2_abs();
            if dcl.is_finite() {
                match (&zx, &h.fx) {
                    (Some((fr, fi)), Some((hr, hi))) if h.c.frac_bits <= b => {
                        let eps = (dcl - scale_l + 1.0).max(-(b as f64) - dcl + 8.0);
                        if eps < factor - 2.0 {
                            // s = F_k·Δc/ΔF in Ganzzahlen mit b Nachkommabits
                            let sh = (b - h.c.frac_bits) as usize;
                            let (hr, hi) = (hr << sh, hi << sh);
                            let ck = &r.point;
                            let cp = h.c.with_frac_bits(b);
                            let (dr, di) = (&ck.re - &cp.re, &ck.im - &cp.im);
                            let (gr, gi) = (fr - &hr, fi - &hi);
                            let den = &gr * &gr + &gi * &gi;
                            if den != IBig::ZERO {
                                let nr = fr * &dr - fi * &di;
                                let ni = fr * &di + fi * &dr;
                                let qr = &nr * &gr + &ni * &gi;
                                let qi = &ni * &gr - &nr * &gi;
                                let (sr, si) = (qr / &den, qi / &den);
                                s = to_fe(&sr, &si, b);
                                s_exact = Some((sr, si));
                                secant = true;
                                factor = eps;
                            }
                        }
                    }
                    _ => {
                        let eps = (dcl - scale_l + 1.0).max(-50.0);
                        let slope = (fk - h.f) / dcv;
                        if eps < factor - 2.0 && !slope.norm().is_zero() && slope.re.is_finite() {
                            s = fk / slope;
                            secant = true;
                            factor = eps;
                        }
                    }
                }
            }
        }
        let sl = s.abs().log2_abs();
        trace.push(RefineTrace { bits: b, step_log2: sl, secant, rho_log2: rho, scale_log2: scale_l, seconds: eval_seconds[eval_seconds.len() - 1] });
        // Schritt anwenden (exakt oder floatexp an der richtigen Bitposition)
        let apply = |to_bits: u32| -> RefPoint {
            match &s_exact {
                Some((sr, si)) => {
                    let sh = (to_bits.max(b) - b) as usize;
                    let base = r.point.with_frac_bits(to_bits.max(b));
                    RefPoint { re: &base.re - (sr << sh), im: &base.im - (si << sh), frac_bits: base.frac_bits }
                }
                None if sl.is_finite() => sub_fe(&r.point, s, to_bits),
                None => r.point.with_frac_bits(to_bits),
            }
        };
        let precise = b as f64 >= -size_l + 48.0;
        // Ende: Der ausgewertete Punkt liegt schon nahe genug, oder der Schritt bringt ihn sicher dorthin
        // (vorhergesagter Fehler mit Reserve: Newton 2^8, weil η nur geschätzt ist, Sekante 2^4) und
        // Größe, Drehung, Atom-Domäne dieser Auswertung stimmen (|s|·K ≤ 2^-30). Dann spart die Kernsuche
        // die Abschlussauswertung; die Referenz für die Ansicht am Ziel ist dann ein Ball-Stopp-Orbit
        // mit großem Rest, den die Ansicht nicht übernimmt.
        let margin = if secant { 4.0 } else { 8.0 };
        let predicted = sl + factor <= size_l + REFINE_TOL_LOG2 - margin && sl - scale_l <= -30.0;
        if (sl <= size_l + REFINE_TOL_LOG2 || !sl.is_finite() || predicted) && precise {
            let point = apply(bits.max(need));
            if let Some(m) = opts.max_dist_log2
                && point_diff(&point, start).abs().log2_abs() > m + 8.0
            {
                return Err(NucleusError::NotConverged);
            }
            let size = fexp_log2(size_l);
            let details = NucleusDetails {
                size,
                size_arg,
                atom_size: dv.atom.map(|(_, zq)| hp::fexp_of(zq.abs() / dv.dzp.abs())),
                atom_period: dv.atom.map(|(q, _)| q),
            };
            // Referenz für die Ansicht am Ziel
            let quot = fk.abs().log2_abs() - dv.dzp.abs().log2_abs();
            r.ball_period = Some(period);
            r.ball_quotient_log2 = quot.is_finite().then_some(quot);
            if (sl <= size_l - 50.0 || !sl.is_finite())
                && let Some(o) = std::sync::Arc::get_mut(&mut r.orbit)
            {
                // Z_p ≈ 0 bis auf Größe·2^-50: als Kern-Orbit (Rebasing an Z_p = Z_0, keine Glitches)
                o.z.truncate(p);
                o.period = Some(period);
                o.escaped_at = None;
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for v in o.z.iter().skip(1) {
                    let l = v.log2_abs();
                    if l.is_finite() {
                        lo = lo.min(l);
                        hi = hi.max(l);
                    }
                }
                o.min_log2 = if lo.is_finite() { lo } else { f64::NEG_INFINITY };
                o.max_log2 = hi;
                r.kind = RefKind::Nucleus { period, size };
                r.ball_quotient_log2 = None;
            }
            progress(RefineStatus { eval: k, frac: 1.0, expected_evals: k + 1, bits: b });
            return Ok(Refined {
                nucleus: Nucleus { point, period, size, size_arg, steps: k + 1 },
                details,
                reference: r,
                last_step_log2: sl,
                err_log2: sl + factor,
                eval_seconds,
                trace,
            });
        }
        bits = bits.max(need);
        let next = apply(bits);
        if let Some(m) = opts.max_dist_log2
            && point_diff(&next, start).abs().log2_abs() > m + 8.0
        {
            return Err(NucleusError::NotConverged);
        }
        // erwartete weitere Auswertungen (für die Restzeit)
        expected = k + 1 + expected_refine_evals(sl + factor, Some(sl), size_l, eta_eff, scale_l, -(bits as f64) + 8.0).max(1);
        hist.push(Hist { c: r.point.clone(), f: fk, fx: zx, s, sl, secant, factor });
        c = next;
    }
    Err(NucleusError::NotConverged)
}

/// `pt − s` mit `s` als floatexp an der richtigen Bitposition (`bits` Nachkommabits, auf Limbs
/// aufgerundet).
fn sub_fe(pt: &RefPoint, s: Cx<FloatExp>, bits: u32) -> RefPoint {
    let frac = limbs_for_bits(bits);
    let (x, y) = pt.with_frac_bits(64 * frac as u32).to_fixed(frac);
    RefPoint::from_fixed(&x.sub(&Fixed::from_floatexp(s.re, frac)), &y.sub(&Fixed::from_floatexp(s.im, frac)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;
    use crate::location::parse_decimal_fixed;

    fn pt(re: &str, im: &str, bits: u32) -> RefPoint {
        RefPoint { re: parse_decimal_fixed(re, bits).unwrap(), im: parse_decimal_fixed(im, bits).unwrap(), frac_bits: bits }
    }

    #[test]
    fn newton_finds_p5060_minibrot() {
        // K5 m4e40: nucleus of period 5060, size 1.1e-41 (examples/python-perturbation)
        let nuc = "-0.74364388703715077917733712764865123365606512961";
        let nim = "0.13182590420532975019885386611159802085296335374";
        let cancel = AtomicBool::new(false);
        // start 1e-43 away, 256 bits
        let start = pt("-0.7436438870371507791773371276486512336560651286", "0.1318259042053297501988538661115980208529633538", 256);
        let p = find_period(FormulaId::Mandelbrot, &start, Fexp::from_f64(1e-42), 20_000, &cancel, &no_progress).unwrap();
        assert_eq!(p, Some(5060));
        let n = newton_nucleus(FormulaId::Mandelbrot, &start, 5060, &NewtonOptions::default(), &cancel, &no_progress).unwrap();
        let want = pt(nuc, nim, 256);
        let off = crate::location::fixed_pair_to_cfexp(
            &(&n.point.with_frac_bits(256).re - &want.re),
            &(&n.point.with_frac_bits(256).im - &want.im),
            256,
        );
        // the decimal nucleus has ~48 digits: agreement to ~1e-48
        assert!(off.log2_abs() < -150.0, "offset {off:?}");
        let s = n.size.to_f64();
        assert!((s / 1.1e-41 - 1.0).abs() < 0.1, "size {s:e}");
        assert!(estimate_seconds(FormulaId::Mandelbrot, 5060, 256) < 0.1);
    }

    #[test]
    fn multibrot3_nucleus_and_refinement() {
        // z^3 + c: period-2 nucleus solves c^3 + c = 0 -> c = ±i
        let cancel = AtomicBool::new(false);
        let start = pt("0.03", "0.97", 128);
        let p = find_period(FormulaId::Multibrot3, &start, Fexp::from_f64(0.05), 100, &cancel, &no_progress).unwrap();
        assert_eq!(p, Some(2));
        let opts = NewtonOptions { refine_for_zoom: true, ..Default::default() };
        let n = newton_nucleus(FormulaId::Multibrot3, &start, 2, &opts, &cancel, &no_progress).unwrap();
        let (re, im) = n.point.to_f64();
        assert!(re.abs() < 1e-30 && (im - 1.0).abs() < 1e-15, "{re} {im}");
        assert!(n.size.to_f64() > 1e-3 && n.size.to_f64() < 1.0);
        let (s2, _) = minibrot_size(FormulaId::Multibrot3, &n.point, 2, &cancel).unwrap().unwrap();
        assert!((s2.to_f64() / n.size.to_f64() - 1.0).abs() < 1e-9);
        assert!(zoom_log2_for_size(n.size, 0.25).is_finite());
        assert_eq!(
            newton_nucleus(FormulaId::BurningShip, &start, 2, &opts, &cancel, &no_progress).unwrap_err(),
            NucleusError::Unsupported
        );
    }

    #[test]
    fn details_match_newton_and_give_atom_domain() {
        // Insel p39 im Seepferdchental (Entwurf E1): Größe ≈ 2,17e-6
        let cancel = AtomicBool::new(false);
        let start = pt("-0.7436423016578859", "0.1318265198125947", 128);
        let n = newton_nucleus(FormulaId::Mandelbrot, &start, 39, &NewtonOptions::default(), &cancel, &no_progress).unwrap();
        let d = nucleus_details(FormulaId::Mandelbrot, &n.point, 39, &cancel).unwrap().unwrap();
        assert!((d.size.to_f64() / n.size.to_f64() - 1.0).abs() < 1e-9);
        assert!((d.size_arg - n.size_arg).abs() < 1e-9);
        assert!((d.size.to_f64() / 2.17e-6 - 1.0).abs() < 0.02, "{:e}", d.size.to_f64());
        // Atom-Domäne zwischen Minibrot und Bildmaßstab 1
        let a = d.atom_size.unwrap().to_f64();
        assert!(a > d.size.to_f64() && a < 1e-2, "{a:e}");
        assert!(d.atom_period.unwrap() < 39);
    }
}
