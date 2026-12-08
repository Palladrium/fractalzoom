//! Lyapunov (Klasse K9, P4-C4): hochpräziser Referenzsatz mit **Phasen-Spuren**.
//!
//! Herleitung: `docs/herleitung/k9-lyapunov-labor.md` §1 (Plan `tiefzoom-alle-formeln.md` §4.8).
//!
//! Die logistische Abbildung `x' = r·x(1 − x)` lautet in `u = x − ½`
//! ```text
//! u' = r·(¼ − u²) − ½        (kritischer Punkt u = 0, Start x₀ = ½ ⇔ u₀ = 0)
//! ```
//! Die Rate `r` wechselt nach der Folge `S` (Länge `L`) zwischen `A = Re p` und `B = Im p`. Nach der
//! Spezifikation (`formeln.md` §3.1) laufen zuerst [`WARMUP`] Schritte mit Phase `n mod L`, danach
//! beginnt die Summe wieder bei Phase 0: Schritt `n` hat die Phase
//! `n mod L` (n < 50) bzw. `(n − 50) mod L` (n ≥ 50).
//!
//! **Spuren** (alle beim Referenzparameter `(A₀, B₀)`, jeweils Orbit des kritischen Punkts `u = 0`,
//! „ein Orbit je Phase“ nach Heiland-Allen):
//! - `P_j`: Start in Phase `j` mit periodischem Fahrplan (`j, j+1, …`) – Ziel des Rebasings ab
//!   Schritt 50;
//! - `Q_n` (nur wenn `L` die 50 nicht teilt): Start bei Schritt `n < 50` mit dem echten Fahrplan
//!   (Phasensprung bei Schritt 50) – Ziel des Rebasings im Vorlauf. `Q_0` ist die Hauptspur.
//!
//! Teilt `L` die 50, fallen beide Arten zusammen: `L` Spuren, Spur 0 = `P_0` = Hauptspur.
//! Werte als `OrbitZ` (Realteil, Exponent je Komponente) in [`crate::hpstep::GenSet`], damit
//! Engine, Wiederverwendung und GPU-Upload wie bei den anderen Klassen laufen.

// `!(a <= b)` ist Absicht: NaN gilt als „nicht kleiner“ (entkommen).
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fz_num::Elem;
use fz_num::fixed::Fixed;
use fz_num::floatexp::{FloatExp, Real};

use crate::formula::FormulaId;
use crate::frame::{Cancelled, FrameSpec, Progress, is_cancelled};
use crate::hp::{RefPoint, orbit_z_from};
use crate::hpstep::{GenSet, GenTrack, TrackEnd};
use crate::location::Location;
use crate::reference::{RefKind, Reference, ReuseRefusal};
use crate::types::{OrbitZ, ReferenceOrbit, TrackKind};

/// Vorlauf ohne Summe (Spezifikation `formeln.md` §3.1).
pub const WARMUP: u64 = 50;
/// Eine Spur endet, wenn `|u|` diese Schranke übersteigt (Festkomma-Bereich; die Pixel prüfen ihre
/// Flucht `|x| > 10¹⁰` selbst).
pub const TRACK_ESCAPE: f64 = 1048576.0;

/// Folge als Bits (`true` = Rate B); leere oder ungültige Folge = „AB“ (wie `standard.rs`).
pub fn seq_of(s: &str) -> Vec<bool> {
    let v: Vec<bool> = s
        .chars()
        .filter_map(|ch| match ch {
            'A' | 'a' => Some(false),
            'B' | 'b' => Some(true),
            _ => None,
        })
        .collect();
    if v.is_empty() { vec![false, true] } else { v }
}

/// Kennung der Folge für die Wiederverwendung (FNV-1a, 32 Bit, exakt als f64).
pub fn seq_key(s: &str) -> f64 {
    let mut h: u32 = 0x811C_9DC5;
    for b in seq_of(s) {
        h ^= if b { 0x42 } else { 0x41 };
        h = h.wrapping_mul(0x0100_0193);
    }
    h as f64
}

/// Formelparameter als Identität einer Referenz (Engine: laufende Referenzaufträge): bei Lyapunov
/// mit der Kennung der Folge in `params[3]`, sonst die Parameter selbst.
pub fn identity_params(loc: &Location) -> [f64; 4] {
    let mut p = loc.params;
    if loc.formula == FormulaId::Lyapunov {
        p[3] = seq_key(&loc.lyapunov_seq);
    }
    p
}

/// Phase des globalen Schritts `n` bei Folgenlänge `l`.
#[inline(always)]
pub fn phase(n: u64, l: usize) -> usize {
    let l = l.max(1) as u64;
    (if n < WARMUP { n % l } else { (n - WARMUP) % l }) as usize
}

/// Fahrplan einer Spur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sched {
    /// Start bei globalem Schritt `n0` mit dem echten Fahrplan.
    Global(u64),
    /// Start in Phase `j`, danach periodisch.
    Periodic(usize),
}

/// Spurplan der Lyapunov-Referenz (nur von der Folgenlänge abhängig).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub l: usize,
    /// `L` teilt den Vorlauf: keine Vorlauf-Spuren nötig.
    pub aligned: bool,
}

impl Layout {
    pub fn new(l: usize) -> Layout {
        let l = l.max(1);
        Layout { l, aligned: WARMUP.is_multiple_of(l as u64) }
    }

    /// Zahl der Spuren.
    pub fn tracks(&self) -> usize {
        if self.aligned { self.l } else { 1 + self.l + (WARMUP as usize - 1) }
    }

    /// Fahrplan der Spur `t`.
    pub fn sched(&self, t: usize) -> Sched {
        if self.aligned {
            return Sched::Periodic(t);
        }
        if t == 0 {
            Sched::Global(0)
        } else if t <= self.l {
            Sched::Periodic(t - 1)
        } else {
            Sched::Global((t - self.l) as u64)
        }
    }

    /// Rebasing-Ziel für ein Pixel, das als Nächstes den globalen Schritt `n` rechnet: Spur mit
    /// Start `u = 0` und demselben Fahrplan ab hier.
    #[inline(always)]
    pub fn target(&self, n: u64) -> usize {
        if self.aligned {
            return phase(n, self.l);
        }
        if n >= WARMUP {
            1 + phase(n, self.l)
        } else if n == 0 {
            0
        } else {
            self.l + n as usize
        }
    }

    /// Ist Spur `t` Rate B an ihrem Index `i`?
    pub fn letter(&self, seq: &[bool], t: usize, i: u64) -> bool {
        match self.sched(t) {
            Sched::Global(n0) => seq[phase(n0 + i, self.l)],
            Sched::Periodic(j) => seq[(j + (i % self.l as u64) as usize) % self.l],
        }
    }

    /// Nötige Länge der Spur `t` für `n` Summenschritte (Werte `U_0 … U_last`).
    pub fn len(&self, t: usize, n: u64) -> u64 {
        match self.sched(t) {
            Sched::Global(n0) => WARMUP + n - n0 + 1,
            Sched::Periodic(_) if self.aligned => WARMUP + n + 1,
            Sched::Periodic(_) => n + 1,
        }
    }
}

/// Anfrage für [`compute_set`].
#[derive(Clone, Debug)]
pub struct LyapRequest {
    /// Referenzparameter `(A₀, B₀)` als Punkt der Ebene.
    pub point: RefPoint,
    pub seq: String,
    /// Summenschritte `N` (`max_iter`).
    pub max_iter: u64,
    pub params: [f64; 4],
}

/// Ein Festkomma-Schritt `u' = r(¼ − u²) − ½`.
#[inline]
fn step(e: &mut Elem, u: &Fixed, r: &Fixed, quarter: &Fixed, half: &Fixed) -> Fixed {
    let sq = e.sqr(u);
    let t = quarter.sub(&sq);
    e.mul(r, &t).sub(half)
}

fn oz_real(v: &Fixed) -> OrbitZ {
    orbit_z_from(v.to_floatexp(), FloatExp::zero())
}

/// Rechnet alle Spuren (parallel).
pub fn compute_set(req: &LyapRequest, cancel: &AtomicBool, progress: Progress<'_>) -> Result<GenSet, Cancelled> {
    use rayon::prelude::*;
    let t0 = Instant::now();
    let bits = req.point.frac_bits.max(64);
    let frac = fz_num::fixed::limbs_for_bits(bits);
    let (a0, b0) = req.point.with_frac_bits(bits).to_fixed(frac);
    let seq = seq_of(&req.seq);
    let lay = Layout::new(seq.len());
    let n = req.max_iter.max(1);
    let quarter = Fixed::from_f64(0.25, frac);
    let half = Fixed::from_f64(0.5, frac);
    let results: Vec<Result<GenTrack, Cancelled>> = (0..lay.tracks())
        .into_par_iter()
        .map(|t| {
            let mut e = Elem::new(frac);
            let len = lay.len(t, n).min(crate::reference::DEFAULT_MAX_ORBIT_LEN);
            let kind = if t == 0 { TrackKind::Center } else { TrackKind::Phase(t.min(255) as u8) };
            let mut tr = GenTrack { kind, z: Vec::with_capacity(len as usize), aux: Vec::new(), special: Vec::new(), end: TrackEnd::Length };
            let mut u = Fixed::zero(frac);
            for i in 0..len {
                if i & 1023 == 0 && i > 0 {
                    if is_cancelled(cancel) {
                        return Err(Cancelled);
                    }
                    if t == 0 && i & 4095 == 0 {
                        progress((i as f64 / len as f64) as f32);
                    }
                }
                tr.z.push(oz_real(&u));
                if !(u.to_f64().abs() <= TRACK_ESCAPE) {
                    tr.end = TrackEnd::Escaped;
                    break;
                }
                if i + 1 == len {
                    break;
                }
                let r = if lay.letter(&seq, t, i) { &b0 } else { &a0 };
                u = step(&mut e, &u, r, &quarter, &half);
            }
            Ok(tr)
        })
        .collect();
    let mut tracks = Vec::with_capacity(results.len());
    for r in results {
        tracks.push(r?);
    }
    progress(1.0);
    let mut params = req.params;
    params[3] = seq_key(&req.seq);
    Ok(GenSet {
        formula: FormulaId::Lyapunov,
        params,
        julia: false,
        start: RefPoint { re: dashu_int::IBig::ZERO, im: dashu_int::IBig::ZERO, frac_bits: bits },
        c: Some(req.point.with_frac_bits(bits)),
        tracks,
        specials: Vec::new(),
        aux_count: 0,
        frac_bits: bits,
        max_iter: n,
        seconds: t0.elapsed().as_secs_f64(),
    })
}

/// Bits der Referenz: `log2(Zoom) + log2(H) + 64 + 40` (wie K6/K8), mindestens die des Punkts.
pub fn reference_bits(loc: &Location, point: &RefPoint, height: u32) -> u32 {
    (crate::location::bits_for_zoom(loc.zoom_log2, height) + 40).max(point.frac_bits)
}

/// Referenz eines Lyapunov-Orts am Referenzparameter `point` (Bildmitte oder Pixel).
pub fn compute_reference(loc: &Location, point: &RefPoint, height: u32, cancel: &AtomicBool, progress: Progress<'_>) -> Result<Reference, Cancelled> {
    let t0 = Instant::now();
    let bits = reference_bits(loc, point, height);
    let point = point.with_frac_bits(bits);
    let req = LyapRequest { point: point.clone(), seq: loc.lyapunov_seq.clone(), max_iter: loc.max_iter, params: loc.params };
    let set = compute_set(&req, cancel, progress)?;
    let t = &set.tracks[0];
    let (mut max_log2, mut min_log2) = (f64::NEG_INFINITY, f64::INFINITY);
    for v in t.z.iter().skip(1) {
        let l = v.log2_abs();
        if l.is_finite() {
            max_log2 = max_log2.max(l);
            min_log2 = min_log2.min(l);
        }
    }
    let orbit = ReferenceOrbit {
        formula: FormulaId::Lyapunov,
        z: t.z.clone(),
        period: None,
        escaped_at: (t.end == TrackEnd::Escaped).then(|| (t.z.len() - 1) as u32),
        ref_offset: point.offset_from(loc),
        max_log2,
        min_log2: if min_log2.is_finite() { min_log2 } else { f64::NEG_INFINITY },
        cycle: None,
    };
    Ok(Reference {
        formula: FormulaId::Lyapunov,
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

/// Wiederverwendung: gleiche Folge und Parameter, Spuren lang genug, Präzision, Abstand ≤ 4 halbe
/// Diagonalen (wie `reference::check_reuse`).
pub fn check_reuse(r: &Reference, g: &GenSet, frame: &FrameSpec) -> Result<(), ReuseRefusal> {
    let loc = frame.location;
    if g.formula != FormulaId::Lyapunov || loc.formula != FormulaId::Lyapunov {
        return Err(ReuseRefusal::Formula);
    }
    if g.params[3] != seq_key(&loc.lyapunov_seq) || g.params[..3] != loc.params[..3] {
        return Err(ReuseRefusal::Formula);
    }
    if g.max_iter < loc.max_iter.max(1) {
        return Err(ReuseRefusal::CriticalTooShort);
    }
    if r.point.frac_bits < reference_bits(loc, &r.point, frame.height) {
        return Err(ReuseRefusal::Precision);
    }
    let off = r.point.offset_from(loc);
    let lim = frame.half_diagonal().log2_abs() + crate::reference::REUSE_MAX_DISTANCE.log2();
    if off.log2_abs() > lim + 0.5 {
        return Err(ReuseRefusal::TooFar);
    }
    Ok(())
}

/// Geschätzte Rechenzeit (s, einthreadig) der Hauptspur: `(50 + N)` Schritte × 2 Produkte × M(n)
/// (die übrigen Spuren laufen parallel).
pub fn estimate_seconds(steps: u64, bits: u32) -> f64 {
    let kb = bits as f64 / 1024.0;
    let mn = 0.17e-6 * kb.max(0.25).powf(1.6);
    (steps + WARMUP) as f64 * 2.0 * mn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;

    #[test]
    fn layout_targets_match_schedules() {
        for s in ["AB", "AABAB", "BBBBBBAAAAAA", "ABA", "A", "AAB"] {
            let seq = seq_of(s);
            let lay = Layout::new(seq.len());
            // Ein Pixel, das bei Schritt n auf das Ziel wechselt, hat ab dort denselben Fahrplan
            for n in 0..200u64 {
                let t = lay.target(n);
                assert!(t < lay.tracks(), "{s} n={n}");
                for i in 0..120u64 {
                    assert_eq!(lay.letter(&seq, t, i), seq[phase(n + i, seq.len())], "{s} n={n} i={i}");
                }
                assert!(lay.len(t, 1000) > WARMUP + 1000 - n, "{s}");
            }
        }
    }

    #[test]
    fn tracks_follow_f64_orbit() {
        let bits = 192u32;
        let fx = |v: f64| crate::location::f64_scaled_to_fixed(v, 0, bits);
        let (a, b) = (3.4, 2.9);
        let req = LyapRequest {
            point: RefPoint { re: fx(a), im: fx(b), frac_bits: bits },
            seq: "AAB".into(),
            max_iter: 60,
            params: [0.0; 4],
        };
        let s = compute_set(&req, &AtomicBool::new(false), &no_progress).unwrap();
        let seq = seq_of("AAB");
        let lay = Layout::new(3);
        assert_eq!(s.tracks.len(), lay.tracks());
        // Hauptspur gegen die f64-Iteration (stabile Raten: kein Chaos über 30 Schritte)
        let mut x = 0.5f64;
        for n in 0..30u64 {
            let (u, _) = s.tracks[0].z[n as usize].to_f64();
            assert!((u - (x - 0.5)).abs() < 1e-9, "n={n}: {u} vs {}", x - 0.5);
            let r = if seq[phase(n, 3)] { b } else { a };
            x = r * x * (1.0 - x);
        }
    }
}
