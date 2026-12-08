//! Zyklus-Schleife einer innen liegenden Referenz (P5, Entwurf `docs/entwurf/v2-funktionen.md`
//! §1.7; Herleitung `docs/herleitung/innenerkennung.md` §3).
//!
//! Liegt der Referenzpunkt im Inneren einer hyperbolischen Komponente, deren Kern nicht im Bild
//! liegt, läuft der Orbit bisher bis `max_iter` gegen einen anziehenden Zyklus. Hier endet er
//! stattdessen nach `n₀ + L` Werten: Am Endindex `E = n₀ + L` springen die Pixel exakt zurück
//! (`δz ← δz + Δ`, `m ← n₀` mit `Δ = Z_E − Z_{n₀}` aus dem Festkomma).
//!
//! Ablauf (im Besucher des Orbits, [`CycleTracker::visit`]):
//! 1. `D = ∂Z_n/∂Z_1` (nur `|D|²`) und `|dZ_n/dc|` mitführen, dazu die Rekorde von `min |Z_n|`.
//! 2. **Erkennen:** `|D| < 2^-20`. Kandidat für die Periode: der Index des letzten Rekords
//!    (Atom-Domäne, eigene Herleitung §3.2); Schleifenlänge `L` = Vielfaches davon, mindestens 4096.
//! 3. Gemessen wird in der **Phase des Rekords** (`n ≡ Rekordindex mod L`): Dort ist `|Z_n|` klein
//!    (die Bahn läuft nahe an 0 vorbei), der Abstand `|Z_n − Z_{n−L}|` ist in floatexp relativ zu
//!    `|Z_n|` auflösbar (an einem beliebigen Index läge er unter `2^-53·|Z_n|`). Zusammenziehen je
//!    Schleife `|μ_L| = |D_n|/|D_{n−L}|` (gleiche Phase) → Zahl der Schleifen, bis der Abstand unter
//!    `τ = 2^-8 · Pixelabstand · |dZ_n/dc|` liegt (das Verhältnis Abstand/τ ist entlang der Bahn
//!    nahezu gleich, beide wachsen mit derselben Ableitung); `n₀` aufgerundet auf `≡ 1 (mod 1024)`
//!    (BLA-Sprünge bleiben ausgerichtet).
//! 4. Bei `n₀` endet der (mehrthreadige) Orbit; [`continue_loop`] rechnet einthreadig im
//!    Festkomma `L` weitere Werte und prüft `|Δ| ≤ τ` **exakt**. Sonst noch eine Schleife (höchstens
//!    acht, solange `|Δ|` fällt), sonst ohne Schleife bis `max_iter` weiter.
//!
//! Warum `τ` vom Pixelabstand abhängt: Nach dem Rücksprung ist `δz' = δz + Δ`; `δz'` wird auf 53 Bit
//! gerundet. Ist `|Δ|` viel größer als die Pixelabweichung `|δz| ≈ |dZ/dc|·Pixelabstand`, geht die
//! Lage des Pixels verloren. Mit `|Δ| ≤ 2^-8·|dZ/dc|·Abstand` kostet der Rücksprung kein Bit.

// `!(a < b)` ist Absicht: NaN und ±inf gelten als ungültig.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::atomic::AtomicBool;

use fz_num::Cx;
use fz_num::fixed::{Fixed, MulMode};
use fz_num::floatexp::{FloatExp, Real};
use fz_num::mul::Params;

use crate::formula::FormulaId;
use crate::frame::{Cancelled, Progress, is_cancelled};
use crate::hp::{self, HpFamily, orbit_z_from};
use crate::types::{CycleLoop, OrbitZ};

/// Erkennung der Referenz: `|D|² < 2^REF_D2_LOG2`, also `|D| < 2^-20` (strenger als bei Pixeln).
const REF_D2_LOG2: i64 = -40;
/// `τ = 2^TAU_MARGIN_LOG2 · Pixelabstand · |dZ/dc|`.
pub const TAU_MARGIN_LOG2: f64 = -8.0;
/// Ausrichtung von `n₀` (`n₀ ≡ 1 mod ALIGN`).
const ALIGN: u64 = 1024;
/// Mindestlänge der Schleife (BLA-Sprünge über ganze Schleifen).
const MIN_LOOP: u64 = 4096;
/// Unter dieser Iterationszahl lohnt die Schleife nicht (der Orbit ist ohnehin kurz).
pub const CYCLE_MIN_ITER: u64 = 50_000;
/// Untere Schranke für messbare floatexp-Abstände relativ zu `|Z|`.
const RESOLVE_LOG2: f64 = -45.0;
/// Höchstens so viele exakte Nachschleifen in [`continue_loop`].
const MAX_ROUNDS: u32 = 8;

#[derive(Clone, Copy, Debug)]
enum State {
    Watch,
    /// Erkannt bei `n_d`; Schleifenlänge `l`, Messphase `phase` (= Rekordindex mod `l`),
    /// `|D|²` am vorigen Index der Phase.
    Detected { n_d: u64, l: u64, phase: u64, d2_prev: Option<FloatExp> },
    Stop { n0: u64, l: u64 },
    Off,
}

/// Besucher-Zustand der Zyklus-Erkennung (einmal je Referenzorbit).
pub(crate) struct CycleTracker {
    d: i32,
    power: bool,
    spacing_log2: f64,
    limit: u64,
    /// `|D|²`, `D = ∂Z_n/∂Z_1`
    d2: FloatExp,
    /// `dZ_n/dc` (Potenzformeln komplex) bzw. Schranke `|dZ_n/dc|` (übrige Formeln)
    dzc: Cx<FloatExp>,
    tc: FloatExp,
    prev: Cx<FloatExp>,
    rec: f64,
    rec_n: u64,
    state: State,
    /// `|dZ/dc|` am Stopp (für `τ`)
    pub dzc_stop: FloatExp,
}

impl CycleTracker {
    /// `spacing_log2`: Pixelabstand der Ansicht (log2); `limit`: höchster Index, bei dem die
    /// Schleife enden darf (`min(max_iter, max_len − 1)`).
    pub fn new(formula: FormulaId, spacing_log2: f64, limit: u64) -> CycleTracker {
        CycleTracker {
            d: hp::power_degree(formula) as i32,
            power: hp::is_power_formula(formula),
            spacing_log2,
            limit,
            d2: FloatExp::one(),
            dzc: Cx::zero(),
            tc: FloatExp::zero(),
            prev: Cx::zero(),
            rec: f64::INFINITY,
            rec_n: 0,
            state: State::Watch,
            dzc_stop: FloatExp::zero(),
        }
    }

    /// `|f'(Z)|² = d²·|Z|^{2(d−1)}` für alle Deep-Formeln (lokal Ähnlichkeiten).
    fn fp2(&self, zn2: FloatExp) -> FloatExp {
        let mut p = zn2;
        for _ in 2..self.d {
            p = p * zn2;
        }
        p.scale((self.d * self.d) as f64)
    }

    /// `|dZ_n/dc|`.
    fn dzc_abs(&self) -> FloatExp {
        if self.power { self.dzc.abs() } else { self.tc }
    }

    /// `τ` am aktuellen Index.
    fn tau(&self) -> FloatExp {
        self.dzc_abs() * FloatExp::from_mant_exp(1.0, (self.spacing_log2 + TAU_MARGIN_LOG2).floor() as i64)
    }

    /// Nach dem Ablegen von `Z_n = (x, y)` (`z` enthält `Z_0 … Z_n`): `true`, wenn der Orbit hier
    /// (`n = n₀`) enden soll.
    pub fn visit(&mut self, n: u64, x: FloatExp, y: FloatExp, z_all: &[OrbitZ]) -> bool {
        let z = Cx::new(x, y);
        if n > 0 {
            // dZ_n/dc aus Z_{n−1}
            if self.power {
                self.dzc = crate::reference::deriv_step(self.prev, self.dzc, self.d);
            } else {
                let za2 = self.prev.norm();
                self.tc = self.fp2(za2).sqrt() * self.tc + FloatExp::one();
            }
        }
        self.prev = z;
        if n == 0 || matches!(self.state, State::Off) {
            return false;
        }
        let zn2 = z.norm();
        let zf = zn2.log2_abs();
        if zf < self.rec {
            self.rec = zf;
            self.rec_n = n;
        }
        let stop = match self.state {
            State::Watch => {
                if n >= 2 && self.d2.log2_abs() < REF_D2_LOG2 as f64 && self.rec_n > 0 {
                    let l0 = self.rec_n;
                    let l = l0 * MIN_LOOP.div_ceil(l0).max(1);
                    self.state = State::Detected { n_d: n, l, phase: self.rec_n % l, d2_prev: None };
                }
                false
            }
            State::Detected { n_d, l, phase, d2_prev } => {
                if n >= n_d && n % l == phase {
                    match d2_prev {
                        None => self.state = State::Detected { n_d, l, phase, d2_prev: Some(self.d2) },
                        Some(p) => {
                            let zp = crate::hp::cx_fe(z_all[(n - l) as usize]);
                            self.plan(n, l, p, zp, z);
                        }
                    }
                }
                false
            }
            State::Stop { n0, .. } => {
                if n >= n0 {
                    self.dzc_stop = self.dzc_abs();
                    true
                } else {
                    false
                }
            }
            State::Off => false,
        };
        // D_{n+1} = f'(Z_n)·D_n
        self.d2 = self.d2 * self.fp2(zn2);
        stop
    }

    /// Eine Schleife nach der Erkennung, in der Phase des Rekords: Stoppindex `n₀` vorhersagen.
    fn plan(&mut self, n: u64, l: u64, d2_prev: FloatExp, z_prev: Cx<FloatExp>, z: Cx<FloatExp>) {
        let mu2 = (self.d2 / d2_prev).log2_abs();
        let za = z.abs().log2_abs();
        let diff = (z - z_prev).abs().log2_abs();
        // Der Kandidat muss wirklich zusammenziehen, und die Bahn muss sich nach einer Schleife
        // fast wiederholen (sonst ist L kein Vielfaches der Periode).
        if !(mu2 < -0.01) || !(diff < za - 20.0) {
            self.state = State::Off;
            return;
        }
        let d0 = diff.max(za + RESOLVE_LOG2);
        let tau = self.tau().log2_abs();
        let loops = if d0 <= tau { 0.0 } else { (tau - d0) / (0.5 * mu2) };
        if !loops.is_finite() || loops > 1e9 {
            self.state = State::Off;
            return;
        }
        // eine Schleife Reserve, dann auf n₀ ≡ 1 (mod ALIGN) aufrunden
        let raw = n + (loops.ceil() as u64 + 1) * l;
        let n0 = (raw.saturating_sub(1)).div_ceil(ALIGN) * ALIGN + 1;
        if n0.saturating_add(l) >= self.limit {
            self.state = State::Off;
            return;
        }
        self.state = State::Stop { n0, l };
    }

    /// Schleifenlänge, falls der Orbit bei `n₀` gestoppt wurde.
    pub fn stop_len(&self) -> Option<(u64, u64)> {
        match self.state {
            State::Stop { n0, l } => Some((n0, l)),
            _ => None,
        }
    }

    pub fn spacing_log2(&self) -> f64 {
        self.spacing_log2
    }
}

/// Einthreadiger Schrittmacher ab einem gegebenen Festkomma-Wert.
enum Stepper<'c> {
    Quad(fz_num::orbit::QuadStepper<'c>),
    Gen(hp::GenericStepper),
}

impl Stepper<'_> {
    fn step(&mut self) {
        match self {
            Stepper::Quad(s) => s.step(),
            Stepper::Gen(s) => s.step(),
        }
    }
    fn xy(&self) -> (&Fixed, &Fixed) {
        match self {
            Stepper::Quad(s) => (&s.x, &s.y),
            Stepper::Gen(s) => (&s.x, &s.y),
        }
    }
}

/// Ergebnis von [`continue_loop`].
pub(crate) struct LoopEnd {
    pub cycle: Option<CycleLoop>,
    pub escaped_at: Option<u32>,
}

/// Nach dem Stopp bei `n₀` (`last = Z_{n₀}` im Festkomma, `z` enthält `Z_0 … Z_{n₀}`): `L` weitere
/// Werte einthreadig rechnen und `Δ = Z_{n₀+L} − Z_{n₀}` exakt prüfen. Hält `|Δ| ≤ τ` nicht, folgen
/// weitere Schleifen, solange `|Δ|` fällt; sonst läuft der Orbit ohne Schleife bis `max_iter`
/// (bzw. `max_len`) weiter.
#[allow(clippy::too_many_arguments)]
pub(crate) fn continue_loop(
    formula: FormulaId,
    cx: &Fixed,
    cy: &Fixed,
    last: (Fixed, Fixed),
    tracker: &CycleTracker,
    z: &mut Vec<OrbitZ>,
    max_iter: u64,
    max_len: u64,
    escape_r2: f64,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<LoopEnd, Cancelled> {
    let (n0, l) = tracker.stop_len().expect("Stopp");
    let fam = hp::family(formula).expect("Deep-Formel");
    let mut st = match fam {
        HpFamily::Quad(rule) => {
            let mut s = fz_num::orbit::QuadStepper::new(cx, cy, rule, MulMode::Short, Params::default());
            s.x = last.0.clone();
            s.y = last.1.clone();
            Stepper::Quad(s)
        }
        _ => {
            let mut s = hp::GenericStepper::new(cx, cy, fam);
            s.x = last.0.clone();
            s.y = last.1.clone();
            Stepper::Gen(s)
        }
    };
    let tau = tracker.dzc_stop * FloatExp::from_mant_exp(1.0, (tracker.spacing_log2() + TAU_MARGIN_LOG2).floor() as i64);
    let mut start = n0;
    let (mut sx, mut sy) = (last.0, last.1);
    let mut n = n0;
    let mut prev_delta: Option<FloatExp> = None;
    let mut looping = true;
    let mut rounds = 0u32;
    let mut dx = Fixed::zero(cx.frac());
    let mut dy = Fixed::zero(cx.frac());
    loop {
        if n >= max_iter || z.len() as u64 >= max_len {
            return Ok(LoopEnd { cycle: None, escaped_at: None });
        }
        st.step();
        n += 1;
        let (x, y) = st.xy();
        let (xf, yf) = (x.to_floatexp(), y.to_floatexp());
        z.push(orbit_z_from(xf, yf));
        if Cx::new(xf, yf).norm().to_f64() > escape_r2 {
            return Ok(LoopEnd { cycle: None, escaped_at: Some(n as u32) });
        }
        if n & 1023 == 0 {
            if is_cancelled(cancel) {
                return Err(Cancelled);
            }
            if n & 4095 == 0 {
                progress((n as f64 / max_iter.max(1) as f64).min(1.0) as f32);
            }
        }
        if !looping || n != start + l {
            continue;
        }
        // Δ = Z_n − Z_start exakt
        dx.set_sub(x, &sx);
        dy.set_sub(y, &sy);
        let (fx, fy) = (dx.to_floatexp(), dy.to_floatexp());
        let delta = Cx::new(fx, fy).abs();
        if delta <= tau {
            return Ok(LoopEnd {
                cycle: Some(CycleLoop {
                    start: start as u32,
                    len: l as u32,
                    delta: orbit_z_from(fx, fy),
                    spacing_log2: tracker.spacing_log2(),
                }),
                escaped_at: None,
            });
        }
        rounds += 1;
        if prev_delta.is_some_and(|p| !(delta < p)) || rounds >= MAX_ROUNDS {
            // zieht nicht zusammen (falscher Kandidat) oder zu langsam: ohne Schleife weiter
            looping = false;
            continue;
        }
        prev_delta = Some(delta);
        start = n;
        sx = x.clone();
        sy = y.clone();
        if start + l >= max_iter.min(max_len) {
            looping = false;
        }
    }
}
