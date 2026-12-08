//! Referenzorbit für den Deep-Weg, Wahl des Referenzpunkts und Regeln zur Wiederverwendung.
//!
//! - [`compute`] rechnet den Orbit einer Deep-Formel (Parameterebene, `Z_0 = 0`) in der
//!   Präzision des Referenzpunkts und liefert den Vertragstyp [`ReferenceOrbit`].
//! - [`auto_reference`] wählt den Punkt: Minibrot-Kern im Bild (Ball-Periode + Newton,
//!   nur Mandelbrot/Multibrot), sonst nach einem ersten Bild das „tiefste“ Pixel, sonst die
//!   Bildmitte.
//! - [`check_reuse`] sagt, ob eine vorhandene Referenz für ein neues Bild weiter taugt.
//!
//! **Ende der Referenz** (Vertrag, `docs/spec/formeln.md` §2.3): Mit `period = Some(p)` ist
//! `z.len() == p` und `Z_p = Z_0 = 0` (Kern); das Pixel rebased bei `m == len`. Sonst ist der
//! letzte gespeicherte Wert `Z_{len−1}` das Ende (entkommen, Ball-Stopp oder `max_iter`), das
//! Pixel rebased bei `m == len − 1`. Siehe [`end_index`].
//!
//! Herleitung: `docs/herleitung/referenzorbit-perioden-newton.md`.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fz_num::Cx;
use fz_num::floatexp::{FloatExp, Real};
use fz_num::orbit::Threads;

use crate::formula::FormulaId;
use crate::frame::{Cancelled, FrameSpec, Progress, is_cancelled};
use crate::hp::{self, RefPoint, orbit_z_from};
use crate::location::bits_for_zoom;
use crate::nucleus;
use crate::types::{CFexp, Fexp, OrbitZ, RawImage, ReferenceOrbit, ReferenceSet, Track, TrackKind, flags};

/// Wann der Orbit vorzeitig endet (außer bei Flucht und `max_iter`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PeriodStop {
    /// Kein Periodenstopp.
    None,
    /// Ball-Methode (K5): Stopp beim ersten `n` mit `|Z_n| < r·|dZ_n/dc|`. Dann liegt ein Kern der
    /// Periode `n` in der Scheibe vom Radius `r` um den Punkt. Nur Mandelbrot/Multibrot.
    /// Der Orbit wird bis einschließlich `Z_n` gespeichert, `period` bleibt `None`.
    Ball { radius: Fexp },
    /// Der Punkt ist ein Kern der Periode `p` (Newton): nur `Z_0 … Z_{p−1}` speichern, `period = Some(p)`.
    Nucleus { period: u32 },
}

/// Optionen für [`compute`].
#[derive(Clone, Copy, Debug)]
pub struct OrbitOptions {
    pub max_iter: u64,
    pub stop: PeriodStop,
    pub threads: Threads,
    /// Höchstzahl gespeicherter Werte (Speichergrenze, 24 Byte pro Wert). Ein gekürzter Orbit ist
    /// exakt verwendbar (die Pixel rebasen am Ende), kostet aber mehr Rebases. Standard 2^25.
    pub max_len: u64,
    /// Zyklus-Schleife (P5 §1.7, `crate::cycle`): log2 des Pixelabstands der Ansicht. Liegt die
    /// Referenz im Inneren, endet der Orbit nach Erkennung des anziehenden Zyklus mit einer
    /// Schleife. `None`: aus (Standard).
    pub cycle_spacing_log2: Option<f64>,
    /// P5 §8: Präfix-Strom (`crate::stream`): volle Blöcke werden schon während der Rechnung
    /// veröffentlicht. Nicht für Kern-Orbits (`PeriodStop::Nucleus`).
    pub stream: Option<crate::stream::StreamId>,
}

/// Standardgrenze für [`OrbitOptions::max_len`] (2^25 Werte ≈ 800 MB).
pub const DEFAULT_MAX_ORBIT_LEN: u64 = 1 << 25;

/// Punkte mit |Re| oder |Im| ≥ 2^40 entkommen sofort; sie werden nicht ins Festkomma gewandelt.
const FAR_POINT_LOG2: i64 = 40;

impl OrbitOptions {
    pub fn new(max_iter: u64) -> Self {
        OrbitOptions { max_iter, stop: PeriodStop::None, threads: Threads::Auto, max_len: DEFAULT_MAX_ORBIT_LEN, cycle_spacing_log2: None, stream: None }
    }
}

/// Liegt der Punkt so weit draußen, dass er nicht ins Festkomma passt (und sofort entkommt)?
pub(crate) fn is_far_point(p: &RefPoint) -> bool {
    let mag = |v: &dashu_int::IBig| crate::location::ibig_to_mant_exp(v).1 - p.frac_bits as i64;
    mag(&p.re) >= FAR_POINT_LOG2 || mag(&p.im) >= FAR_POINT_LOG2
}

/// Wie der Referenzpunkt gewählt wurde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RefKind {
    /// Bildmitte.
    Center,
    /// Minibrot-Kern (Newton) mit Periode und Größenschätzung.
    Nucleus { period: u32, size: Fexp },
    /// „Tiefstes“ Pixel eines vorigen Bildes.
    Pixel { x: u32, y: u32 },
    /// Vom Aufrufer vorgegeben.
    Given,
}

/// Julia-Modus (ADR 005): Parameter `c` und kritischer Orbit (Rebasing-Ziel).
#[derive(Clone, Debug)]
pub struct JuliaTracks {
    /// Parameter `c` (Festkomma mit den Nachkommabits des Referenzpunkts).
    pub c: RefPoint,
    /// Orbit von 0 bei `c` (kritischer Orbit, Spur 1 des Referenzsatzes).
    pub critical: Arc<ReferenceOrbit>,
}

/// Eine berechnete Referenz: Punkt, Orbit (Vertragstyp) und Metadaten.
///
/// `formula` ist die Formel des **Rechenwegs** (`crate::paramap::DeepPlan::formula`; beim
/// Kehrwert-Mandelbrot und Lambda also Mandelbrot), `point` liegt im Arbeitsraum
/// (`crate::paramap::work_location`).
#[derive(Clone, Debug)]
pub struct Reference {
    pub formula: FormulaId,
    /// Hochgenauer Referenzpunkt: `C_ref` (Parameterebene) bzw. `Z₀_ref` (Julia-Modus).
    pub point: RefPoint,
    /// Startspur (Spur 0 des Referenzsatzes).
    pub orbit: Arc<ReferenceOrbit>,
    /// Julia-Modus: Parameter und kritischer Orbit. `None` in der Parameterebene.
    pub julia: Option<JuliaTracks>,
    pub kind: RefKind,
    /// `max_iter`, mit dem der Orbit gerechnet wurde.
    pub max_iter: u64,
    /// Ball-Periode, falls der Orbit per [`PeriodStop::Ball`] gestoppt wurde.
    pub ball_period: Option<u32>,
    /// Nur bei Ball-Stopp ohne Kern (`period == None`): `log2(|Z_p| / |dZ_p/dc|)` am Stopp. Unterhalb
    /// dieses Radius verliert ein Bild mit dieser Referenz Präzision (siehe [`check_reuse`]).
    pub ball_quotient_log2: Option<f64>,
    /// Rechenzeit des Orbits (ohne Newton) und benutzte Threads.
    pub seconds: f64,
    pub threads: usize,
    /// Allgemeine Klassen (K4/K5, P4 Welle C): Referenzsatz mit Hilfswerten und Sonderpunkt-Spuren
    /// (`crate::hpstep`). `orbit` ist dann eine Kopie der Startspur (Länge, Flucht), `julia` leer.
    pub generic: Option<Arc<crate::hpstep::GenSet>>,
}

impl Reference {
    /// `C_ref − Mitte` für einen (evtl. neuen) Ort.
    pub fn offset_from(&self, loc: &crate::location::Location) -> CFexp {
        self.point.offset_from(loc)
    }

    /// Referenzsatz (ADR 005): Parameterebene eine Spur, Julia-Modus Startspur + kritischer Orbit.
    pub fn set(&self) -> ReferenceSet {
        match &self.julia {
            None => ReferenceSet::single(self.orbit.clone()),
            Some(j) => ReferenceSet {
                tracks: vec![
                    Track { kind: TrackKind::Center, orbit: self.orbit.clone(), aux: None },
                    Track { kind: TrackKind::Critical(0), orbit: j.critical.clone(), aux: None },
                ],
                rebase_track: 1,
            },
        }
    }

    /// Gespeicherte Orbitwerte aller Spuren (Speicher).
    pub fn values(&self) -> usize {
        self.orbit.z.len() + self.julia.as_ref().map_or(0, |j| j.critical.z.len())
    }
}

/// Index, an dem das Pixel spätestens rebased (`len` mit Periode, sonst `len − 1`).
pub fn end_index(orbit: &ReferenceOrbit) -> usize {
    if orbit.period.is_some() { orbit.z.len() } else { orbit.z.len().saturating_sub(1) }
}

/// `Z` am Endindex (mit Periode `Z_p = Z_0`; in der Parameterebene 0).
pub fn end_value(orbit: &ReferenceOrbit) -> OrbitZ {
    if orbit.period.is_some() {
        orbit.z.first().copied().unwrap_or(OrbitZ::ZERO)
    } else {
        orbit.z.last().copied().unwrap_or(OrbitZ::ZERO)
    }
}

/// Rechnet den Referenzorbit einer Deep-Formel am Punkt `point` (Parameterebene, `Z_0 = 0`).
///
/// - Präzision: die Nachkommabits des Punkts (aufgerundet auf 64er-Limbs). Der Aufrufer sorgt
///   für `frac_bits ≥ log2(Zoom) + log2(H) + 64` ([`crate::location::bits_for_zoom`]).
/// - `view`: Bildmitte für `ref_offset`.
/// - Abbruch wird alle 1024 Iterationen geprüft, Fortschritt alle 4096 gemeldet (Anteil von `max_iter`).
pub fn compute(
    formula: FormulaId,
    point: &RefPoint,
    view: &crate::location::Location,
    opts: &OrbitOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Reference, Cancelled> {
    let t0 = Instant::now();
    assert!(hp::family(formula).is_some(), "Referenzorbit nur für Deep-Formeln");
    if is_far_point(point) {
        // Z_0 = 0, Z_1 = C entkommt sofort
        let c = point.offset_from(&crate::location::Location {
            center_re: dashu_int::IBig::ZERO,
            center_im: dashu_int::IBig::ZERO,
            frac_bits: point.frac_bits,
            ..view.clone()
        });
        let orbit = ReferenceOrbit {
            formula,
            z: vec![OrbitZ::ZERO, c.into()],
            period: None,
            escaped_at: Some(1),
            ref_offset: point.offset_from(view),
            max_log2: c.log2_abs(),
            min_log2: c.log2_abs(),
            cycle: None,
        };
        return Ok(Reference {
            formula,
            point: point.clone(),
            orbit: Arc::new(orbit),
            julia: None,
            kind: RefKind::Given,
            max_iter: opts.max_iter,
            ball_period: None,
            ball_quotient_log2: None,
            seconds: t0.elapsed().as_secs_f64(),
            threads: 0,
            generic: None,
        });
    }
    let frac = hp::frac_limbs(point);
    let (cx, cy) = point.to_fixed(frac);
    let r = formula.info().bailout.max(2.0);
    let r2 = r * r;
    let d = hp::power_degree(formula) as i32;
    let ball = match opts.stop {
        PeriodStop::Ball { radius } if hp::is_power_formula(formula) => Some(hp::fe_of(radius)),
        _ => None,
    };
    let ball_r2 = ball.map(|r| r * r);
    let nucleus_p = match opts.stop {
        PeriodStop::Nucleus { period } if (period as u64) <= opts.max_iter && period > 0 => Some(period as u64),
        _ => None,
    };
    let cap = (opts.max_iter as usize).saturating_add(1).min(1 << 22);
    let mut z: Vec<OrbitZ> = Vec::with_capacity(nucleus_p.map_or(cap, |p| p as usize));
    let mut escaped_at = None;
    let mut ball_period = None;
    let mut ball_quotient_log2 = None;
    let mut cancelled = false;
    let mut dz = Cx::<FloatExp>::zero();
    let mut prev = Cx::<FloatExp>::zero();
    let mut period = None;
    let max_iter = opts.max_iter;
    let max_len = opts.max_len.max(2);
    // P5 §1.7: Zyklus-Schleife bei innen liegender Referenz (nicht für Kern-Orbits)
    let mut tracker = opts
        .cycle_spacing_log2
        .filter(|_| nucleus_p.is_none() && max_iter >= crate::cycle::CYCLE_MIN_ITER)
        .map(|s| crate::cycle::CycleTracker::new(formula, s, max_iter.min(max_len.saturating_sub(1))));
    let mut cycle_stop = false;
    // P5 §8: Strom (nicht für Kern-Orbits)
    let mut publisher = crate::stream::Publisher::new(opts.stream.filter(|_| nucleus_p.is_none()));
    let end = hp::run_orbit(formula, &cx, &cy, max_iter, opts.threads, |n, x, y| {
        if n & 1023 == 0 && n > 0 {
            if is_cancelled(cancel) {
                cancelled = true;
                return false;
            }
            if n & 4095 == 0 {
                progress((n as f64 / max_iter.max(1) as f64).min(1.0) as f32);
            }
        }
        if let Some(p) = nucleus_p
            && n == p
        {
            period = Some(p as u32);
            return false;
        }
        let zc = Cx::new(x, y);
        if ball.is_some() && n > 0 {
            dz = deriv_step(prev, dz, d);
        }
        z.push(orbit_z_from(x, y));
        if let Some(p) = publisher.as_mut() {
            p.after_push(&z);
        }
        let norm = zc.norm();
        if norm.to_f64() > r2 {
            escaped_at = Some(n as u32);
            return false;
        }
        if let Some(br2) = ball_r2
            && n > 0
            && norm < br2 * dz.norm()
        {
            ball_period = Some(n as u32);
            // |Z_p| / |dZ_p/dc| (≤ Ball-Radius; nahe einem Kern viel kleiner)
            let q = 0.5 * (norm.ln_abs() - dz.norm().ln_abs()) / std::f64::consts::LN_2;
            ball_quotient_log2 = q.is_finite().then_some(q);
            return false;
        }
        if z.len() as u64 >= max_len {
            return false; // Speichergrenze: Orbit endet hier (Rebasing am Ende ist exakt)
        }
        if let Some(t) = tracker.as_mut()
            && t.visit(n, x, y, &z)
        {
            cycle_stop = true;
            return false;
        }
        prev = zc;
        true
    });
    if cancelled {
        return Err(Cancelled);
    }
    let mut cycle = None;
    if cycle_stop && let Some(t) = &tracker {
        let le = crate::cycle::continue_loop(formula, &cx, &cy, end.last.clone(), t, &mut z, max_iter, max_len, r2, cancel, progress)?;
        cycle = le.cycle;
        escaped_at = le.escaped_at;
    }
    let (mut max_log2, mut min_log2) = (f64::NEG_INFINITY, f64::INFINITY);
    for c in z.iter().skip(1) {
        let l = c.log2_abs();
        if l.is_finite() {
            max_log2 = max_log2.max(l);
            min_log2 = min_log2.min(l);
        }
    }
    if !min_log2.is_finite() {
        min_log2 = f64::NEG_INFINITY;
    }
    progress(1.0);
    let orbit = ReferenceOrbit {
        formula,
        z,
        period,
        escaped_at,
        ref_offset: point.offset_from(view),
        max_log2,
        min_log2,
        cycle,
    };
    let orbit = Arc::new(orbit);
    if let Some(p) = publisher {
        let end = crate::stream::StreamEnd { len: orbit.z.len(), period: orbit.period, escaped_at: orbit.escaped_at, cycle: orbit.cycle };
        p.finish(&orbit.z, end).set_result(&orbit);
    }
    Ok(Reference {
        formula,
        point: point.clone(),
        orbit,
        julia: None,
        kind: RefKind::Given,
        max_iter: opts.max_iter,
        ball_period,
        ball_quotient_log2,
        seconds: t0.elapsed().as_secs_f64(),
        threads: end.threads,
        generic: None,
    })
}

/// `dZ_{n+1} = d·Z_n^{d−1}·dZ_n + 1` (Ableitung nach c, floatexp).
#[inline]
pub(crate) fn deriv_step(zn: Cx<FloatExp>, dz: Cx<FloatExp>, d: i32) -> Cx<FloatExp> {
    let mut p = zn; // Z^{d-1}
    for _ in 2..d {
        p = p * zn;
    }
    (p * dz).scale(d as f64) + Cx::one()
}

/// Orbit ohne Periodensuche: `Z_0 = start` (Julia-Mitte) bzw. 0 (kritischer Orbit), fester
/// Parameter `c`. Endet bei Flucht, `max_iter` oder `max_len`.
fn plain_orbit(
    formula: FormulaId,
    start: Option<&RefPoint>,
    c: &RefPoint,
    opts: &OrbitOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<(ReferenceOrbit, usize), Cancelled> {
    assert!(hp::family(formula).is_some(), "Referenzorbit nur für Deep-Formeln");
    let bits = start.map_or(c.frac_bits, |s| s.frac_bits.max(c.frac_bits));
    let c = c.with_frac_bits(bits);
    let r = formula.info().bailout.max(2.0);
    let r2 = r * r;
    // Startwert weit draußen (|Re| oder |Im| ≥ 2^40): entkommt sofort, nicht ins Festkomma wandeln
    if let Some(s) = start
        && is_far_point(s)
    {
        let (x, y) = s.to_f64();
        let orbit = ReferenceOrbit {
            formula,
            z: vec![OrbitZ::from_f64(x, y)],
            period: None,
            escaped_at: Some(0),
            ref_offset: CFexp::ZERO,
            max_log2: x.abs().max(y.abs()).log2(),
            min_log2: x.abs().max(y.abs()).log2(),
            cycle: None,
        };
        return Ok((orbit, 0));
    }
    let frac = limbs_for_bits_of(bits);
    let (cx, cy) = c.to_fixed(frac);
    let max_iter = opts.max_iter;
    let max_len = opts.max_len.max(2);
    let cap = (max_iter as usize).saturating_add(1).min(1 << 22);
    let mut z: Vec<OrbitZ> = Vec::with_capacity(cap);
    let mut escaped_at = None;
    let mut cancelled = false;
    let visit = |n: u64, x: FloatExp, y: FloatExp| {
        if n & 1023 == 0 && n > 0 {
            if is_cancelled(cancel) {
                cancelled = true;
                return false;
            }
            if n & 4095 == 0 {
                progress((n as f64 / max_iter.max(1) as f64).min(1.0) as f32);
            }
        }
        z.push(orbit_z_from(x, y));
        if Cx::new(x, y).norm().to_f64() > r2 {
            escaped_at = Some(n as u32);
            return false;
        }
        (z.len() as u64) < max_len
    };
    let end = match start {
        Some(s) => {
            let (x0, y0) = s.with_frac_bits(bits).to_fixed(frac);
            hp::run_orbit_from(formula, &x0, &y0, &cx, &cy, max_iter, visit)
        }
        None => hp::run_orbit(formula, &cx, &cy, max_iter, opts.threads, visit),
    };
    if cancelled {
        return Err(Cancelled);
    }
    let (mut max_log2, mut min_log2) = (f64::NEG_INFINITY, f64::INFINITY);
    for v in z.iter().skip(1) {
        let l = v.log2_abs();
        if l.is_finite() {
            max_log2 = max_log2.max(l);
            min_log2 = min_log2.min(l);
        }
    }
    if !min_log2.is_finite() {
        min_log2 = f64::NEG_INFINITY;
    }
    progress(1.0);
    let orbit = ReferenceOrbit { formula, z, period: None, escaped_at, ref_offset: CFexp::ZERO, max_log2, min_log2, cycle: None };
    Ok((orbit, end.threads))
}

fn limbs_for_bits_of(bits: u32) -> usize {
    fz_num::fixed::limbs_for_bits(bits)
}

/// Kritischer Orbit im Julia-Modus (ADR 005): Orbit von 0 beim festen Parameter `c` (gleich dem
/// Orbit der Parameterebene bei `C = c`), mehrthreadig (bis zu „physische Kerne − 1“, P5-2). Präzision: die Nachkommabits von `c`.
/// Er hängt nur von (Formel, `c`, Präzision, `max_iter`) ab und wird über Ansichten mit demselben
/// `c` wiederverwendet.
pub fn compute_critical(
    formula: FormulaId,
    c: &RefPoint,
    opts: &OrbitOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Arc<ReferenceOrbit>, Cancelled> {
    if is_far_point(c) {
        // Z_1 = c entkommt sofort
        let (x, y) = c.to_f64();
        return Ok(Arc::new(ReferenceOrbit {
            formula,
            z: vec![OrbitZ::ZERO, OrbitZ::from_f64(x, y)],
            period: None,
            escaped_at: Some(1),
            ref_offset: CFexp::ZERO,
            max_log2: x.abs().max(y.abs()).log2(),
            min_log2: x.abs().max(y.abs()).log2(),
            cycle: None,
        }));
    }
    plain_orbit(formula, None, c, opts, cancel, progress).map(|(o, _)| Arc::new(o))
}

/// Referenz im Julia-Modus (ADR 005): Startspur = Orbit des Referenzpunkts `z0` (meist die
/// Bildmitte) bei festem `c`, dazu der kritische Orbit `critical` (aus [`compute_critical`],
/// gleiche oder höhere Präzision). `view` (Arbeitsort): Bildmitte für `ref_offset`.
#[allow(clippy::too_many_arguments)]
pub fn compute_julia(
    formula: FormulaId,
    z0: &RefPoint,
    c: &RefPoint,
    critical: Arc<ReferenceOrbit>,
    view: &crate::location::Location,
    opts: &OrbitOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Reference, Cancelled> {
    let t0 = Instant::now();
    let bits = z0.frac_bits.max(c.frac_bits);
    let z0 = z0.with_frac_bits(bits);
    let c = c.with_frac_bits(bits);
    let (mut orbit, threads) = plain_orbit(formula, Some(&z0), &c, opts, cancel, progress)?;
    orbit.ref_offset = z0.offset_from(view);
    Ok(Reference {
        formula,
        point: z0,
        orbit: Arc::new(orbit),
        julia: Some(JuliaTracks { c, critical }),
        kind: RefKind::Given,
        max_iter: opts.max_iter,
        ball_period: None,
        ball_quotient_log2: None,
        seconds: t0.elapsed().as_secs_f64(),
        threads,
        generic: None,
    })
}

/// Julia-Parameter eines Orts als hochgenauer Punkt mit `bits` Nachkommabits.
pub fn julia_point(loc: &crate::location::Location, bits: u32) -> Option<RefPoint> {
    loc.julia_fixed(bits).map(|(re, im)| RefPoint { re, im, frac_bits: bits })
}

/// Grund, warum eine Referenz nicht wiederverwendet werden kann.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReuseRefusal {
    /// Andere Formel.
    Formula,
    /// Julia-Modus und Parameterebene gemischt, oder anderer Julia-Parameter.
    Julia,
    /// Präzision des Referenzpunkts reicht für die neue Tiefe nicht.
    Precision,
    /// Referenzpunkt liegt zu weit außerhalb des Bildes.
    TooFar,
    /// Der Orbit endet per Ball-Periode ohne Kern, und das Bild ist viel kleiner als sein Rest
    /// `|Z_p|/|dZ_p/dc|` (siehe [`BALL_REUSE_LOG2`]).
    BallStop,
    /// Julia-Modus: Der kritische Orbit ist kürzer als `max_iter` und nicht entkommen (siehe
    /// [`critical_covers`]).
    CriticalTooShort,
    /// Zyklus-Schleife (P5 §1.7): Das Bild ist viel feiner als die Ansicht, für die `Δ` klein
    /// genug war ([`CYCLE_REUSE_LOG2`]).
    CycleLoop,
}

/// Eine Referenz mit Zyklus-Schleife taugt bis zu einem `2^CYCLE_REUSE_LOG2`-fach kleineren
/// Pixelabstand als dem, für den sie gerechnet wurde (`|Δ| ≤ 2^-8 · Pixelmaß`, also danach noch
/// `≤ 2^-2`; der Rücksprung kostet dann höchstens Bruchteile eines Bits).
pub const CYCLE_REUSE_LOG2: f64 = 6.0;

/// Deckt der kritische Orbit `max_iter` Iterationen ab (oder ist er entkommen)? Pflicht im
/// Julia-Modus: Endet er vorher, startet ein Pixel mit makroskopischem `δ` wieder bei `K_0 = 0`.
/// Kehrt seine Bahn danach in einem Schritt aus makroskopischem Abstand bis auf `d ≪ ε` an den
/// kritischen Punkt heran (c nahe einem tiefen Minibrot: `d ≈ 10⁻⁴⁹` bei Größe 10⁻⁹⁷), löscht
/// `K_m + δ` die Lage des Pixels aus (gemessen: Pixel entkamen bei n ≈ 203.000 statt innen zu
/// bleiben, als die Ansicht eine Referenz mit 200.000 Werten für 400.000 Iterationen nutzte).
/// Anders als die Startspur ist der kritische Orbit deshalb nie „exakt kürzer verwendbar“.
pub fn critical_covers(critical: &ReferenceOrbit, max_iter: u64) -> bool {
    critical.escaped_at.is_some() || critical.z.len() as u64 > max_iter.min(DEFAULT_MAX_ORBIT_LEN - 1)
}

/// Ein per Ball-Periode (ohne Kern) gestoppter Orbit taugt nur für Bilder, deren halbe Diagonale
/// mindestens `2^-BALL_REUSE_LOG2` seines Rests `q = |Z_p|/|dZ_p/dc|` beträgt. Grund: Am Ende rebasen
/// die Pixel auf `δz ≈ Z_p`, ihre eigenen Abweichungen sind aber nur `≈ |dZ_p|·ρ` (Bildradius `ρ`).
/// Ist `ρ ≪ q`, gehen `log2(q/ρ)` Bit verloren – mit f32-Mantisse wurden tiefe Bilder blockig
/// (gemessen: Zoomfolge 2^5,6 → 2^26,6 mit derselben Referenz, 51 % der Farbkanäle falsch).
/// Mit 4 Bit Reserve bleibt der Verlust klein. Kern-Orbits (`period = Some`) sowie entkommene oder
/// bis `max_iter` gelaufene Orbits sind nicht betroffen.
pub const BALL_REUSE_LOG2: f64 = 4.0;

/// Faktor auf die halbe Bilddiagonale, bis zu dem eine Referenz außerhalb der Mitte liegen darf.
pub const REUSE_MAX_DISTANCE: f64 = 4.0;

/// Regeln zur Wiederverwendung (`frame` mit dem Arbeitsort, `crate::paramap::work_location`):
/// gleiche Formel, gleicher Modus (Julia-Modus: gleicher Parameter `c`), Präzision des Punkts
/// `≥ bits_for_zoom(Zoom, H)` (und ≥ Präzision des Julia-Parameters), Abstand zur Mitte `≤ 4 ×`
/// halbe Diagonale und – bei Ball-Stopp ohne Kern – halbe Diagonale `≥ 2^-4 · q`
/// ([`BALL_REUSE_LOG2`]). (Ein kürzerer Orbit als `max_iter` ist sonst kein Grund: Rebasing am Ende
/// ist exakt; siehe [`worth_replacing`].)
pub fn check_reuse(r: &Reference, frame: &FrameSpec) -> Result<(), ReuseRefusal> {
    let loc = frame.location;
    if r.formula != loc.formula {
        return Err(ReuseRefusal::Formula);
    }
    if let Some(g) = &r.generic {
        if crate::hp_trans::supported(g.formula) {
            return crate::hp_trans::check_reuse(r, g, frame);
        }
        // P4-C3: K6/K8
        if crate::hp_two::handles(g.formula) {
            return crate::hp_two::check_reuse(r, g, frame);
        }
        // P4-C4: K9 Lyapunov (Folge gehört zur Identität)
        if g.formula == FormulaId::Lyapunov {
            return crate::hp_lyap::check_reuse(r, g, frame);
        }
        // P4-C4: Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid
        if crate::hp_labor::set_handled(g.formula, &g.params) {
            return crate::hp_labor::check_reuse(r, g, frame);
        }
        return check_reuse_generic(r, g, frame);
    }
    // P4-C4: gedrehte Betragsformeln (φ ≠ 0) brauchen ihren eigenen Referenzsatz
    if crate::rotfold::active(loc) {
        return Err(ReuseRefusal::Formula);
    }
    match (&r.julia, loc.julia.is_some()) {
        (None, false) => {}
        (Some(j), true) => {
            if loc.julia_fixed(j.c.frac_bits) != Some((j.c.re.clone(), j.c.im.clone())) {
                return Err(ReuseRefusal::Julia);
            }
            if j.c.frac_bits < loc.julia_bits() {
                return Err(ReuseRefusal::Precision);
            }
            if !critical_covers(&j.critical, loc.max_iter) {
                return Err(ReuseRefusal::CriticalTooShort);
            }
        }
        _ => return Err(ReuseRefusal::Julia),
    }
    if r.point.frac_bits < bits_for_zoom(loc.zoom_log2, frame.height) {
        return Err(ReuseRefusal::Precision);
    }
    let off = r.point.offset_from(loc);
    let lim = frame.half_diagonal().log2_abs() + REUSE_MAX_DISTANCE.log2();
    if off.log2_abs() > lim + 0.5 {
        return Err(ReuseRefusal::TooFar);
    }
    if r.orbit.period.is_none()
        && let Some(q) = r.ball_quotient_log2
        && frame.half_diagonal().log2_abs() < q - BALL_REUSE_LOG2
    {
        return Err(ReuseRefusal::BallStop);
    }
    if let Some(c) = &r.orbit.cycle
        && frame.spacing_log2() < c.spacing_log2 - CYCLE_REUSE_LOG2
    {
        return Err(ReuseRefusal::CycleLoop);
    }
    Ok(())
}

/// Nach einem Bild: lohnt eine neue Referenz? Ja, wenn die Referenz früh entkommen ist,
/// die Pixel aber deutlich länger laufen (dann rebasen sie sehr oft).
pub fn worth_replacing(r: &Reference, img: &RawImage) -> bool {
    if r.orbit.period.is_some() {
        return false;
    }
    let Some(esc) = r.orbit.escaped_at else { return false };
    let deepest = img
        .pixels
        .iter()
        .filter(|p| p.flags & (flags::ESCAPED | flags::INTERIOR) != 0)
        .map(|p| p.n)
        .max()
        .unwrap_or(0);
    deepest as u64 > 2 * esc as u64 + 100
}

/// Das „tiefste“ Pixel eines Bildes `img`, das ein Bild der Größe `w × h` (evtl. mit Schrittweite)
/// abdeckt: ein Innenpixel möglichst nahe der Mitte, sonst das entkommene mit größtem `n + frac`.
/// Rückgabe in Bildpixeln des vollen Bildes.
pub fn deepest_pixel(img: &RawImage, w: u32, h: u32) -> Option<(u32, u32)> {
    if img.width == 0 || img.height == 0 {
        return None;
    }
    let sx = w as f64 / img.width as f64;
    let sy = h as f64 / img.height as f64;
    let (cx, cy) = (img.width as f64 / 2.0, img.height as f64 / 2.0);
    let mut best: Option<(f64, f64, u32, u32)> = None; // (score, -dist, i, j)
    for j in 0..img.height {
        for i in 0..img.width {
            let p = img.get(i, j);
            let score = if p.flags & flags::INTERIOR != 0 {
                f64::INFINITY
            } else if p.flags & flags::ESCAPED != 0 {
                p.n as f64 + p.frac as f64
            } else {
                continue;
            };
            let dist = (i as f64 + 0.5 - cx).hypot(j as f64 + 0.5 - cy);
            let better = match best {
                None => true,
                Some((s, nd, _, _)) => score > s || (score == s && -dist > nd),
            };
            if better {
                best = Some((score, -dist, i, j));
            }
        }
    }
    best.map(|(_, _, i, j)| (((i as f64 * sx) as u32).min(w - 1), ((j as f64 * sy) as u32).min(h - 1)))
}

/// Optionen für [`auto_reference`].
#[derive(Clone, Copy, Debug)]
pub struct AutoOptions<'a> {
    /// Minibrot-Kern im Bild suchen (nur Mandelbrot/Multibrot).
    pub try_nucleus: bool,
    /// Höchstzeit für Newton (Schätzung, in Sekunden). Teurere Suchen werden ausgelassen.
    pub newton_budget_seconds: f64,
    /// Rohbild eines vorigen Renders desselben Ausschnitts (für das „tiefste“ Pixel).
    pub previous: Option<&'a RawImage>,
    /// Julia-Modus: schon gerechneter kritischer Orbit (Zwischenspeicher), wird genommen, wenn er
    /// passt ([`critical_fits`]).
    pub critical: Option<&'a JuliaTracks>,
    /// P5 §8: Strom für den Orbit der Mitte (Parameterebene, nicht für den Kern nach Newton).
    pub stream: Option<crate::stream::StreamId>,
}

impl Default for AutoOptions<'_> {
    fn default() -> Self {
        AutoOptions { try_nucleus: true, newton_budget_seconds: 3.0, previous: None, critical: None, stream: None }
    }
}

/// Passt ein kritischer Orbit zum Julia-Parameter dieses Orts bei `bits` Nachkommabits und
/// `max_iter`? (Gleiches `c`, mindestens diese Präzision; kürzer als `max_iter` nur, wenn er
/// entkommen ist.)
pub fn critical_fits(j: &JuliaTracks, loc: &crate::location::Location, bits: u32) -> bool {
    j.critical.formula == loc.formula
        && j.c.frac_bits >= bits
        && loc.julia_fixed(j.c.frac_bits) == Some((j.c.re.clone(), j.c.im.clone()))
        && critical_covers(&j.critical, loc.max_iter)
}

/// Wählt einen Referenzpunkt für das Bild und rechnet seinen Orbit:
/// 1. Mandelbrot/Multibrot: Orbit der Mitte mit Ball-Periodentest. Findet er eine Periode `p`,
///    sucht Newton den Kern. Liegt der Kern höchstens eine halbe Diagonale neben der Mitte, wird
///    er die Referenz (Orbit nur über eine Periode, `period = Some(p)`). Sonst bleibt der
///    (bei `p` gestoppte, exakte) Orbit der Mitte.
/// 2. Sonst, falls ein voriges Bild da ist: dessen tiefstes Pixel.
/// 3. Sonst die Mitte.
pub fn auto_reference(
    frame: &FrameSpec,
    opts: &AutoOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Reference, Cancelled> {
    let loc = frame.location;
    let formula = loc.formula;
    let max_iter = loc.max_iter;
    let need_bits = bits_for_zoom(loc.zoom_log2, frame.height).max(loc.frac_bits);
    let center = RefPoint::center_of(loc).with_frac_bits(need_bits);
    if crate::hp_trans::supported(formula) {
        // K7 (P4-C2): Mitte bzw. tiefstes Pixel eines vorigen Bildes, Referenzsatz aus `hp_trans`
        let (pt, kind) = match opts.previous.and_then(|img| deepest_pixel(img, frame.width, frame.height)) {
            Some((x, y)) => (RefPoint::pixel_of(loc, x, y, frame.width, frame.height).with_frac_bits(need_bits), RefKind::Pixel { x, y }),
            None => (center, RefKind::Center),
        };
        let mut r = crate::hp_trans::compute_reference(loc, &pt, frame.height, cancel, progress)?;
        r.kind = kind;
        return Ok(r);
    }
    if crate::hp_two::handles(formula) {
        // P4-C3: K6/K8 – Mitte bzw. tiefstes Pixel eines vorigen Bildes, Referenzsatz aus `hp_two`
        let (pt, kind) = match opts.previous.and_then(|img| deepest_pixel(img, frame.width, frame.height)) {
            Some((x, y)) => (RefPoint::pixel_of(loc, x, y, frame.width, frame.height).with_frac_bits(need_bits), RefKind::Pixel { x, y }),
            None => (center, RefKind::Center),
        };
        let mut r = crate::hp_two::compute_reference(loc, &pt, frame.height, cancel, progress)?;
        r.kind = kind;
        return Ok(r);
    }
    if formula == FormulaId::Lyapunov {
        // P4-C4: K9 – Referenzparameter = Bildmitte (Phasen-Spuren aus `hp_lyap`)
        let mut r = crate::hp_lyap::compute_reference(loc, &center, frame.height, cancel, progress)?;
        r.kind = RefKind::Center;
        return Ok(r);
    }
    if crate::hp_labor::loc_handled(loc) {
        // P4-C4: Pol-Mandelbrot, Magnet-Potenz, Newton-Hybrid, gedrehte Betragsformeln – Mitte bzw. tiefstes Pixel
        let (pt, kind) = match opts.previous.and_then(|img| deepest_pixel(img, frame.width, frame.height)) {
            Some((x, y)) => (RefPoint::pixel_of(loc, x, y, frame.width, frame.height).with_frac_bits(need_bits), RefKind::Pixel { x, y }),
            None => (center, RefKind::Center),
        };
        let mut r = crate::hp_labor::compute_reference(loc, &pt, frame.height, cancel, progress)?;
        r.kind = kind;
        return Ok(r);
    }
    if crate::hpstep::supported(formula) {
        // allgemeine Klassen (K4/K5): Mitte bzw. tiefstes Pixel eines vorigen Bildes
        let (pt, kind) = match opts.previous.and_then(|img| deepest_pixel(img, frame.width, frame.height)) {
            Some((x, y)) => (RefPoint::pixel_of(loc, x, y, frame.width, frame.height).with_frac_bits(need_bits), RefKind::Pixel { x, y }),
            None => (center, RefKind::Center),
        };
        let mut r = compute_generic(loc, &pt, cancel, progress)?;
        r.kind = kind;
        return Ok(r);
    }
    if loc.julia.is_some() {
        // Julia-Modus (ADR 005): Startspur = Mitte (bzw. tiefstes Pixel), dazu der kritische Orbit
        let bits = need_bits.max(loc.julia_bits());
        let c = julia_point(loc, bits).expect("Julia-Parameter");
        let sub = |a: f32, b: f32| move |x: f32| progress(a + (b - a) * x);
        let critical = match opts.critical.filter(|j| critical_fits(j, loc, bits)) {
            Some(j) => j.critical.clone(),
            None => compute_critical(formula, &c, &OrbitOptions::new(max_iter), cancel, &sub(0.0, 0.5))?,
        };
        let (z0, kind) = match opts.previous.and_then(|img| deepest_pixel(img, frame.width, frame.height)) {
            Some((x, y)) => (RefPoint::pixel_of(loc, x, y, frame.width, frame.height).with_frac_bits(bits), RefKind::Pixel { x, y }),
            None => (center.with_frac_bits(bits), RefKind::Center),
        };
        let mut r = compute_julia(formula, &z0, &c, critical, loc, &OrbitOptions::new(max_iter), cancel, &sub(0.5, 1.0))?;
        r.kind = kind;
        return Ok(r);
    }
    if opts.try_nucleus && hp::is_power_formula(formula) {
        let radius = frame.half_diagonal();
        let o = OrbitOptions {
            stop: PeriodStop::Ball { radius },
            cycle_spacing_log2: Some(frame.spacing_log2()),
            stream: opts.stream,
            ..OrbitOptions::new(max_iter)
        };
        let sub = |a: f32, b: f32| move |x: f32| progress(a + (b - a) * x);
        let mut r = compute(formula, &center, loc, &o, cancel, &sub(0.0, 0.4))?;
        r.kind = RefKind::Center;
        let Some(p) = r.ball_period else { return Ok(r) };
        let nopts = nucleus::NewtonOptions {
            budget_seconds: opts.newton_budget_seconds.max(5.0 * r.seconds),
            ..Default::default()
        };
        match nucleus::newton_nucleus(formula, &center, p, &nopts, cancel, &sub(0.4, 0.8)) {
            Ok(nuc) => {
                let off = nuc.point.offset_from(loc);
                let within = off.log2_abs() <= radius.log2_abs();
                if within && (p as u64) <= max_iter {
                    let o = OrbitOptions { stop: PeriodStop::Nucleus { period: p }, ..OrbitOptions::new(max_iter) };
                    let mut rn = compute(formula, &nuc.point, loc, &o, cancel, &sub(0.8, 1.0))?;
                    if rn.orbit.period == Some(p) {
                        rn.kind = RefKind::Nucleus { period: p, size: nuc.size };
                        rn.ball_period = Some(p);
                        return Ok(rn);
                    }
                }
                Ok(r)
            }
            Err(nucleus::NucleusError::Cancelled) => Err(Cancelled),
            Err(_) => Ok(r),
        }
    } else if let Some((x, y)) = opts.previous.and_then(|img| deepest_pixel(img, frame.width, frame.height)) {
        let pt = RefPoint::pixel_of(loc, x, y, frame.width, frame.height).with_frac_bits(need_bits);
        let o = OrbitOptions { cycle_spacing_log2: Some(frame.spacing_log2()), stream: opts.stream, ..OrbitOptions::new(max_iter) };
        let mut r = compute(formula, &pt, loc, &o, cancel, progress)?;
        r.kind = RefKind::Pixel { x, y };
        Ok(r)
    } else {
        let o = OrbitOptions { cycle_spacing_log2: Some(frame.spacing_log2()), stream: opts.stream, ..OrbitOptions::new(max_iter) };
        let mut r = compute(formula, &center, loc, &o, cancel, progress)?;
        r.kind = RefKind::Center;
        Ok(r)
    }
}

/// Referenzsatz einer allgemeinen Formel (K4/K5, P4 Welle C; `crate::hpstep`) am Referenzpunkt
/// `point` (Parameterebene: `C`; Julia-Modus und Newton-Formeln: Startwert der Startspur) für den
/// Ort `loc` (Arbeitsort; Julia-Parameter, Formelparameter, `max_iter`). Präzision: die
/// Nachkommabits des Punkts (bzw. des Julia-Parameters, falls mehr).
pub fn compute_generic(
    loc: &crate::location::Location,
    point: &RefPoint,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Reference, Cancelled> {
    let t0 = Instant::now();
    let f = loc.formula;
    let info = f.info();
    let julia = info.pixel_is_z0 || (loc.julia.is_some() && info.julia_capable);
    let bits = point.frac_bits.max(if julia { loc.julia_bits() } else { 0 });
    let point = point.with_frac_bits(bits);
    let (start, c) = if julia {
        let c = if info.pixel_is_z0 { None } else { julia_point(loc, bits) };
        (point.clone(), c)
    } else {
        // Startwert der Formel (ganzzahlig: Nova 1, Magnet 0), exakt
        let (sr, si) = crate::special::param_start(f);
        let to_fx = |v: f64| -> dashu_int::IBig { dashu_int::IBig::from(v as i64) << bits as usize };
        (RefPoint { re: to_fx(sr), im: to_fx(si), frac_bits: bits }, Some(point.clone()))
    };
    let req = crate::hpstep::SetRequest {
        formula: f,
        params: loc.params,
        start,
        c,
        julia,
        max_iter: loc.max_iter,
        max_len: DEFAULT_MAX_ORBIT_LEN,
    };
    let set = crate::hpstep::compute_set(&req, cancel, progress)?;
    let t = &set.tracks[0];
    let (mut max_log2, mut min_log2) = (f64::NEG_INFINITY, f64::INFINITY);
    for v in t.z.iter().skip(1) {
        let l = v.log2_abs();
        if l.is_finite() {
            max_log2 = max_log2.max(l);
            min_log2 = min_log2.min(l);
        }
    }
    let escaped_at = (t.end == crate::hpstep::TrackEnd::Escaped).then(|| (t.z.len() - 1) as u32);
    let view_off = point.offset_from(loc);
    let orbit = ReferenceOrbit {
        formula: f,
        z: t.z.clone(),
        period: None,
        escaped_at,
        ref_offset: view_off,
        max_log2,
        min_log2: if min_log2.is_finite() { min_log2 } else { f64::NEG_INFINITY },
        cycle: None,
    };
    Ok(Reference {
        formula: f,
        point,
        orbit: Arc::new(orbit),
        julia: None,
        kind: RefKind::Given,
        max_iter: loc.max_iter,
        ball_period: None,
        ball_quotient_log2: None,
        seconds: t0.elapsed().as_secs_f64(),
        threads: 1,
        generic: Some(Arc::new(set)),
    })
}

/// Wiederverwendung eines allgemeinen Referenzsatzes: gleiche Formelparameter, gleicher Modus und
/// (Julia-Modus) gleiches `c`, Präzision, Abstand wie [`check_reuse`]; die Spuren der kritischen
/// Punkte müssen `max_iter` abdecken (`GenSet::covers`, wie [`critical_covers`]).
fn check_reuse_generic(r: &Reference, g: &crate::hpstep::GenSet, frame: &FrameSpec) -> Result<(), ReuseRefusal> {
    let loc = frame.location;
    let info = loc.formula.info();
    let julia = info.pixel_is_z0 || (loc.julia.is_some() && info.julia_capable);
    if g.params != loc.params {
        return Err(ReuseRefusal::Formula);
    }
    if g.julia != julia {
        return Err(ReuseRefusal::Julia);
    }
    if julia
        && !info.pixel_is_z0
        && let Some(c) = &g.c
    {
        if loc.julia_fixed(c.frac_bits) != Some((c.re.clone(), c.im.clone())) {
            return Err(ReuseRefusal::Julia);
        }
        if c.frac_bits < loc.julia_bits() {
            return Err(ReuseRefusal::Precision);
        }
    }
    if !g.covers(loc.max_iter) {
        return Err(ReuseRefusal::CriticalTooShort);
    }
    if r.point.frac_bits < bits_for_zoom(loc.zoom_log2, frame.height) {
        return Err(ReuseRefusal::Precision);
    }
    let off = r.point.offset_from(loc);
    let lim = frame.half_diagonal().log2_abs() + REUSE_MAX_DISTANCE.log2();
    if off.log2_abs() > lim + 0.5 {
        return Err(ReuseRefusal::TooFar);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;
    use crate::location::Location;
    use dashu_int::IBig;

    #[test]
    fn mandelbrot_orbit_escapes_and_matches_f64() {
        let loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.75", "0.1", 0.0).unwrap();
        let cancel = AtomicBool::new(false);
        let r = compute(FormulaId::Mandelbrot, &RefPoint::center_of(&loc), &loc, &OrbitOptions::new(1000), &cancel, &no_progress)
            .unwrap();
        // direct f64
        let (mut x, mut y) = (0.0f64, 0.0f64);
        let mut n = 0;
        while x * x + y * y <= 1e6 {
            let t = x * x - y * y - 0.75;
            y = 2.0 * x * y + 0.1;
            x = t;
            n += 1;
        }
        assert_eq!(r.orbit.escaped_at, Some(n));
        assert_eq!(r.orbit.z.len(), n as usize + 1);
        assert_eq!(end_index(&r.orbit), n as usize);
        let (a, b) = r.orbit.z[3].to_f64();
        let (mut x, mut y) = (0.0f64, 0.0f64);
        for _ in 0..3 {
            let t = x * x - y * y - 0.75;
            y = 2.0 * x * y + 0.1;
            x = t;
        }
        assert!((a - x).abs() < 1e-15 && (b - y).abs() < 1e-15);
        assert_eq!(r.orbit.ref_offset, CFexp::ZERO);
    }

    #[test]
    fn ball_period_finds_known_periods() {
        // view around the period-3 nucleus near -0.1226+0.7449i, radius 0.01 -> period 3
        let mut loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.12", "0.74", 8.0).unwrap();
        loc.max_iter = 10_000;
        let frame = FrameSpec::new(&loc, 160, 90);
        let cancel = AtomicBool::new(false);
        let o = OrbitOptions { stop: PeriodStop::Ball { radius: frame.half_diagonal() }, threads: Threads::One, ..OrbitOptions::new(10_000) };
        let r = compute(FormulaId::Mandelbrot, &RefPoint::center_of(&loc), &loc, &o, &cancel, &no_progress).unwrap();
        assert_eq!(r.ball_period, Some(3));
        assert_eq!(r.orbit.z.len(), 4);
        let auto = auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).unwrap();
        match auto.kind {
            RefKind::Nucleus { period, size } => {
                assert_eq!(period, 3);
                let (re, im) = auto.point.to_f64();
                assert!((re + 0.12256116687665).abs() < 1e-12 && (im - 0.74486176661974).abs() < 1e-12, "{re} {im}");
                assert!(size.log2_abs() < 0.0 && size.log2_abs() > -6.0, "{size:?}");
            }
            k => panic!("expected nucleus, got {k:?}"),
        }
        assert_eq!(auto.orbit.period, Some(3));
        assert_eq!(auto.orbit.z.len(), 3);
        assert_eq!(end_index(&auto.orbit), 3);
        assert!(check_reuse(&auto, &frame).is_ok());
        let mut far = loc.clone();
        far.zoom_at(0.0, 0.0, 64.0, 160, 90);
        assert_eq!(check_reuse(&auto, &FrameSpec::new(&far, 160, 90)), Err(ReuseRefusal::TooFar));
    }

    #[test]
    fn ball_stopped_orbit_is_not_reused_far_below_its_radius() {
        // Mitte nahe (nicht auf) dem Periode-3-Kern: Ball-Stopp bei p = 3 ohne Newton
        let mut loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.1225", "0.7448", 8.0).unwrap();
        loc.max_iter = 10_000;
        let frame = FrameSpec::new(&loc, 160, 90);
        let cancel = AtomicBool::new(false);
        let o = OrbitOptions {
            stop: PeriodStop::Ball { radius: frame.half_diagonal() },
            threads: Threads::One,
            ..OrbitOptions::new(10_000)
        };
        let r = compute(FormulaId::Mandelbrot, &RefPoint::center_of(&loc), &loc, &o, &cancel, &no_progress).unwrap();
        assert_eq!(r.ball_period, Some(3));
        assert_eq!(r.orbit.period, None);
        let q = r.ball_quotient_log2.expect("Rest am Ball-Stopp");
        let radius = frame.half_diagonal().log2_abs();
        assert!(q <= radius + 1e-9, "q {q} > Radius {radius}");
        // Rest unabhängig nachrechnen: |Z_p| / |dZ_p/dc| in f64
        let (cx, cy) = (-0.1225f64, 0.7448f64);
        let (mut x, mut y, mut dx, mut dy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for _ in 0..3 {
            let (ndx, ndy) = (2.0 * (x * dx - y * dy) + 1.0, 2.0 * (x * dy + y * dx));
            let t = x * x - y * y + cx;
            y = 2.0 * x * y + cy;
            x = t;
            (dx, dy) = (ndx, ndy);
        }
        let q64 = (x.hypot(y) / dx.hypot(dy)).log2();
        assert!((q - q64).abs() < 1e-6, "{q} vs {q64}");
        // Dasselbe Bild und ein wenig tiefer: wiederverwendbar
        assert!(check_reuse(&r, &frame).is_ok());
        let zoom_to = |half_diag_log2: f64| {
            let mut l = loc.clone();
            l.zoom_at(80.0, 45.0, (radius - half_diag_log2).exp2(), 160, 90);
            l
        };
        let ok = zoom_to(q - BALL_REUSE_LOG2 + 0.5);
        assert!(check_reuse(&r, &FrameSpec::new(&ok, 160, 90)).is_ok());
        // Viel tiefer: neue Referenz nötig (sonst Blöcke mit f32-Mantisse)
        let deep = zoom_to(q - BALL_REUSE_LOG2 - 0.5);
        assert_eq!(check_reuse(&r, &FrameSpec::new(&deep, 160, 90)), Err(ReuseRefusal::BallStop));
        // Ein Kern-Orbit trägt beliebig tief (solange die Präzision reicht)
        let auto = auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).unwrap();
        assert_eq!(auto.orbit.period, Some(3));
        assert_eq!(auto.ball_quotient_log2, None);
        let mut very_deep = auto_ref_loc(&auto, &loc);
        very_deep.zoom_at(80.0, 45.0, 2f64.powi(20), 160, 90);
        assert!(check_reuse(&auto, &FrameSpec::new(&very_deep, 160, 90)).is_ok());
    }

    /// Ort mit der Mitte auf dem Referenzpunkt (sonst gleiche Werte wie `loc`).
    fn auto_ref_loc(r: &Reference, loc: &Location) -> Location {
        let (re, im) = r.point.to_f64();
        let mut l = Location::from_decimal(loc.formula, &format!("{re:.17}"), &format!("{im:.17}"), loc.zoom_log2).unwrap();
        l.max_iter = loc.max_iter;
        l
    }

    #[test]
    fn julia_reference_reuse_rules() {
        // c = −1 (Basilika): kritischer Orbit beschränkt, also so lang wie max_iter
        let mut loc = Location::from_decimal(FormulaId::Mandelbrot, "0.3", "0.2", 50.0).unwrap();
        loc.julia = Some((-1.0, 0.0));
        loc.max_iter = 300;
        let frame = FrameSpec::new(&loc, 64, 36);
        let cancel = AtomicBool::new(false);
        let r = auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).unwrap();
        let j = r.julia.as_ref().expect("Julia-Referenz");
        assert_eq!(j.critical.z.len(), 301);
        assert!(j.critical.escaped_at.is_none());
        assert_eq!(r.set().tracks.len(), 2);
        assert_eq!(r.set().rebase_track, 1);
        assert!(check_reuse(&r, &frame).is_ok());
        // mehr Iterationen: kritischer Orbit zu kurz
        let mut more = loc.clone();
        more.max_iter = 600;
        assert_eq!(check_reuse(&r, &FrameSpec::new(&more, 64, 36)), Err(ReuseRefusal::CriticalTooShort));
        // anderes c, Parameterebene
        let mut other = loc.clone();
        other.julia = Some((-1.0, 1e-9));
        assert_eq!(check_reuse(&r, &FrameSpec::new(&other, 64, 36)), Err(ReuseRefusal::Julia));
        let mut param = loc.clone();
        param.julia = None;
        assert_eq!(check_reuse(&r, &FrameSpec::new(&param, 64, 36)), Err(ReuseRefusal::Julia));
        // hochgenaues c: gleiche f64-Rundung, aber mehr Stellen → andere Referenz nötig
        let mut hp = loc.clone();
        let bits = r.point.frac_bits + 64;
        let (re, im) = hp.julia_fixed(bits).unwrap();
        hp.set_julia_hp(re + IBig::ONE, im, bits);
        assert_eq!(hp.julia, loc.julia);
        assert!(check_reuse(&r, &FrameSpec::new(&hp, 64, 36)).is_err());
        // Startspur beginnt bei der Mitte, kritische Spur bei 0
        let (x, y) = r.orbit.z[0].to_f64();
        assert!((x - 0.3).abs() < 1e-15 && (y - 0.2).abs() < 1e-15);
        assert!(j.critical.z[0].is_zero());
        let (a, b) = j.critical.z[1].to_f64();
        assert_eq!((a, b), (-1.0, 0.0));
    }

    #[test]
    fn deepest_pixel_prefers_interior_near_center() {
        let mut img = RawImage::new(4, 2);
        for p in img.pixels.iter_mut() {
            p.flags = flags::ESCAPED;
            p.n = 5;
        }
        img.pixels[1].n = 9;
        assert_eq!(deepest_pixel(&img, 40, 20), Some((10, 0)));
        img.pixels[7].flags = flags::INTERIOR;
        img.pixels[5].flags = flags::INTERIOR;
        assert_eq!(deepest_pixel(&img, 4, 2), Some((1, 1)));
    }
}
