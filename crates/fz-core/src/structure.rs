//! Strukturfinder („Was ist hier?“, Entdecken V2, Paket E-C): Minibrots (Kerne) und Spiralzentren
//! (Misiurewicz-Punkte) in einer Ansicht, mit Typ und Zielen.
//!
//! Ablauf ([`find_features`]):
//! 1. **Minibrots:** Ball-Periode an der Bildmitte (halbe Diagonale) und auf einem Raster (je Zelle
//!    deren halbe Diagonale), Newton je verschiedener Periode (kleine zuerst: billiger und größer).
//!    Kerne außerhalb der Ansicht, doppelte und **Satelliten-Knospen** (Periode `k·q` dicht an einem
//!    gefundenen Kern der Periode q) zählen nicht. Je Kern: komplexe Größe, Atom-Domäne, Ziel-Tiefen.
//! 2. **Spiralen:** Misiurewicz-Domänen an der Mitte und den vier Viertelpunkten für die Perioden
//!    `1 … P` und die Atom-Perioden des Orbits, Newton (voll) je Treffer (stärkste Domänen zuerst),
//!    Typprüfung, Multiplikator. Nur abstoßende Punkte (|D| > 1) in der Ansicht.
//!
//! Jeder Fund wird sofort über `emit` gemeldet (die Oberfläche zeigt Markierungen nach und nach).
//! Abbrechbar; der Fortschritt ist grob (Anteil der abgearbeiteten Schritte).

use std::sync::atomic::AtomicBool;

use crate::formula::FormulaId;
use crate::frame::{Cancelled, FrameSpec, Progress, is_cancelled};
use crate::hp::{self, RefPoint};
use crate::location::Location;
use crate::misiurewicz::{self, MisiError, MisiOptions, Spiral};
use crate::navigate::{self, ComplexSize, DepthTarget};
use crate::nucleus::{self, NewtonOptions, NucleusError};
use crate::types::{CFexp, Fexp};

/// Art einer Struktur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureKind {
    /// Kleine Kopie der ganzen Menge (Kern einer Insel).
    Minibrot,
    /// Spiralzentrum (Misiurewicz-Punkt).
    Spiral,
}

/// Eine gefundene Struktur.
#[derive(Clone, Debug)]
pub struct Feature {
    pub kind: FeatureKind,
    /// Kern bzw. Misiurewicz-Punkt (hochgenau).
    pub point: RefPoint,
    /// Periode (Minibrot) bzw. Periode des Zyklus (Spirale).
    pub period: u32,
    /// Präperiode (nur Spirale; Zählung ab `Z_0 = 0`), sonst 0.
    pub preperiod: u32,
    /// Komplexe Größe (nur Minibrot).
    pub size: Option<ComplexSize>,
    /// Atom-Domänen-Größe (log2, nur Minibrot) und ihre Periode.
    pub atom_log2: Option<f64>,
    /// Multiplikator des Zyklus (nur Spirale).
    pub multiplier: Option<Spiral>,
    /// Ziele (Minibrot: Julia-Form, Formstufen, Minibrot; Spirale: Ansicht um das Zentrum).
    pub targets: Vec<DepthTarget>,
}

impl Feature {
    /// Kurzbeschreibung für Laien.
    pub fn title_de(&self) -> String {
        match self.kind {
            FeatureKind::Minibrot => "Minibrot".into(),
            FeatureKind::Spiral => "Spiralzentrum".into(),
        }
    }
}

/// Optionen für [`find_features`].
#[derive(Clone, Debug)]
pub struct FinderOptions {
    /// Raster für die Minibrot-Suche (Zellen je Achse).
    pub grid: (u32, u32),
    /// Höchstzahl gemeldeter Minibrots bzw. Spiralen.
    pub max_minibrots: usize,
    pub max_spirals: usize,
    /// Kleine Perioden `1 … spiral_periods` für die Domänensuche (dazu die Atom-Perioden).
    pub spiral_periods: u32,
    /// Höchstzahl der Newton-Versuche für Spiralen.
    pub max_spiral_newtons: usize,
    /// Iterationen für Ball-Test und Domänen.
    pub max_iter: u64,
    /// Höchstzeit je Newton laut Schätzung (s); teurere Kandidaten werden übersprungen.
    pub newton_budget_s: f64,
    /// Spiralen suchen.
    pub spirals: bool,
}

impl Default for FinderOptions {
    fn default() -> Self {
        FinderOptions {
            grid: (6, 4),
            max_minibrots: 10,
            max_spirals: 10,
            spiral_periods: 40,
            max_spiral_newtons: 40,
            max_iter: 100_000,
            newton_budget_s: 60.0,
            spirals: true,
        }
    }
}

/// Liegt der Punkt in der Ansicht (mit Rand `margin` als Anteil der halben Bildgröße)?
fn in_view(view: &Location, w: u32, h: u32, p: &RefPoint, margin: f64) -> bool {
    let (x, y) = navigate_pixel(view, w, h, p);
    let (mx, my) = (margin * w as f64 / 2.0, margin * h as f64 / 2.0);
    x >= -mx && y >= -my && x <= w as f64 + mx && y <= h as f64 + my
}

/// Pixel (mit Bruchteil, Mittelpunktkonvention wie `Location::pixel_offset`) eines Punkts.
pub fn navigate_pixel(view: &Location, w: u32, h: u32, p: &RefPoint) -> (f64, f64) {
    let off = p.offset_from(view);
    let sp = view.spacing(h);
    let (c, s) = view.rotation_cos_sin();
    // in Pixel: off / sp (floatexp-sicher: gemeinsamer Exponent)
    let k = off.exp - sp.e;
    let scale = if k > 1000 { f64::INFINITY } else if k < -1000 { 0.0 } else { (k as f64).exp2() / sp.m };
    let (ox, oy) = (off.re * scale, off.im * scale);
    let (rx, ry) = (ox * c + oy * s, oy * c - ox * s);
    (rx + w as f64 / 2.0 - 0.5, h as f64 / 2.0 - ry - 0.5)
}

fn close(a: &RefPoint, b: &RefPoint, tol_log2: f64) -> bool {
    let bits = a.frac_bits.max(b.frac_bits);
    let (a, b) = (a.with_frac_bits(bits), b.with_frac_bits(bits));
    crate::location::fixed_pair_to_cfexp(&(&a.re - &b.re), &(&a.im - &b.im), bits).log2_abs() < tol_log2
}

fn dist_log2(a: &RefPoint, b: &RefPoint) -> f64 {
    let bits = a.frac_bits.max(b.frac_bits);
    let (a, b) = (a.with_frac_bits(bits), b.with_frac_bits(bits));
    crate::location::fixed_pair_to_cfexp(&(&a.re - &b.re), &(&a.im - &b.im), bits).log2_abs()
}

/// Ziel „Spiralzentrum“: Mitte auf dem Punkt, 8× tiefer als die Ansicht.
pub const SPIRAL_ZOOM_STEP_LOG2: f64 = 3.0;

/// Ziele eines Minibrots relativ zur Ansicht.
pub fn minibrot_targets(view_zoom_log2: f64, size: ComplexSize, atom_log2: Option<f64>, d: u32) -> Vec<DepthTarget> {
    navigate::depth_targets(view_zoom_log2, size.log2, atom_log2, d, navigate::MAX_STAGE)
}

/// Sucht Minibrots und Spiralzentren in der Ansicht `view` (`w × h` Pixel).
#[allow(clippy::too_many_arguments)]
pub fn find_features(
    formula: FormulaId,
    view: &Location,
    w: u32,
    h: u32,
    opts: &FinderOptions,
    cancel: &AtomicBool,
    progress: Progress<'_>,
    phase: &(dyn Fn(&str) + Sync),
    emit: &mut dyn FnMut(&Feature),
) -> Result<Vec<Feature>, Cancelled> {
    let mut out: Vec<Feature> = Vec::new();
    if !hp::is_power_formula(formula) || view.julia.is_some() {
        return Ok(out);
    }
    let (w, h) = (w.max(1), h.max(1));
    let d = hp::power_degree(formula);
    let frame = FrameSpec::new(view, w, h);
    let hd = frame.half_diagonal();
    let mut base = view.clone();
    base.ensure_precision(h);
    let bits = base.frac_bits.max(crate::location::bits_for_zoom(view.zoom_log2, h) + 40);
    let point_at = |dx: f64, dy: f64| -> RefPoint {
        // (dx, dy) in Pixeln von der Mitte (dy nach oben)
        let mut l = base.clone();
        l.add_offset(base.delta_offset(dx, dy, h));
        RefPoint::center_of(&l).with_frac_bits(bits)
    };
    let scale = |r: Fexp, k: f64| Fexp::new(r.m * k, r.e);
    let max_iter = opts.max_iter.max(1000);

    // ---- 1. Minibrots -------------------------------------------------------------------------
    phase("Minibrots suchen");
    let (gx, gy) = (opts.grid.0.max(1), opts.grid.1.max(1));
    let cell_hd = {
        let (cw, ch) = (w as f64 / gx as f64, h as f64 / gy as f64);
        let sp = view.spacing(h);
        Fexp::new(sp.m * 0.5 * (cw * cw + ch * ch).sqrt(), sp.e)
    };
    // Mitte mit drei Radien (verschachtelte Minibrots), dazu das Raster
    let mut probes: Vec<(RefPoint, Fexp)> =
        [1.0, 0.25, 0.0625].iter().map(|&k| (point_at(0.0, 0.0), scale(hd, k))).collect();
    for iy in 0..gy {
        for ix in 0..gx {
            let dx = (ix as f64 + 0.5) / gx as f64 * w as f64 - w as f64 / 2.0;
            let dy = h as f64 / 2.0 - (iy as f64 + 0.5) / gy as f64 * h as f64;
            probes.push((point_at(dx, dy), cell_hd));
        }
    }
    let total_steps =
        (probes.len() + 2 * opts.max_minibrots + if opts.spirals { probes.len() + opts.max_spiral_newtons } else { 0 }) as f32;
    let mut done_steps = 0f32;
    let mut tick = |n: f32| {
        done_steps += n;
        progress((done_steps / total_steps).min(0.99));
    };
    let mut cands: Vec<(u32, RefPoint)> = Vec::new();
    for (pt, r) in &probes {
        if is_cancelled(cancel) {
            return Err(Cancelled);
        }
        if let Some(p) = nucleus::find_period(formula, pt, *r, max_iter, cancel, &|_| {})?
            && !cands.iter().any(|(q, _)| *q == p)
        {
            cands.push((p, pt.clone()));
        }
        tick(1.0);
    }
    cands.sort_by_key(|(p, _)| *p);
    let mut minis: Vec<Feature> = Vec::new();
    for (p, start) in cands.iter().take(2 * opts.max_minibrots) {
        if minis.len() >= opts.max_minibrots {
            break;
        }
        phase(&format!("Minibrot der Periode {} prüfen", thousands(*p)));
        let est = nucleus::estimate_seconds(formula, *p as u64, bits) * 12.0;
        if est > opts.newton_budget_s && !minis.is_empty() {
            tick(2.0);
            continue;
        }
        let nopts = NewtonOptions { max_steps: 64, budget_seconds: f64::INFINITY, refine_for_zoom: true };
        let nuc = match nucleus::newton_nucleus(formula, start, *p, &nopts, cancel, &|_| {}) {
            Ok(n) => n,
            Err(NucleusError::Cancelled) => return Err(Cancelled),
            Err(_) => {
                tick(2.0);
                continue;
            }
        };
        tick(1.0);
        let fine = nuc.size.log2_abs() - 20.0;
        let dup = minis.iter().any(|m| m.period == *p && close(&m.point, &nuc.point, fine));
        // Satelliten-Knospe eines gefundenen Kerns (Periode k·q, Abstand < 4·|s_q|)?
        let bulb = minis.iter().any(|m| {
            p.is_multiple_of(m.period)
                && *p != m.period
                && m.size.is_some_and(|s| dist_log2(&m.point, &nuc.point) < s.log2 + 2.0)
        });
        if dup || bulb || !in_view(view, w, h, &nuc.point, 0.1) {
            tick(1.0);
            continue;
        }
        let det = nucleus::nucleus_details(formula, &nuc.point, *p, cancel)?;
        tick(1.0);
        let (size, atom) = match det {
            Some(dd) => (ComplexSize::new(dd.size, dd.size_arg), dd.atom_size.map(|a| a.log2_abs())),
            None => (ComplexSize::new(nuc.size, nuc.size_arg), None),
        };
        let f = Feature {
            kind: FeatureKind::Minibrot,
            point: nuc.point,
            period: *p,
            preperiod: 0,
            size: Some(size),
            atom_log2: atom,
            multiplier: None,
            targets: minibrot_targets(view.zoom_log2, size, atom, d),
        };
        emit(&f);
        minis.push(f);
    }
    out.extend(minis);

    // ---- 2. Spiralen ------------------------------------------------------------------------
    if opts.spirals {
        phase("Spiralen suchen");
        // Mitte und Raster wie bei den Minibrots: Jede sichtbare Spirale hat eine Domäne, die eine Zelle
        // überdeckt. Je Messpunkt (Welle 2): die drei **frühesten** Domänen mit Newton-Abstand im Bild
        // (große Spiralen des äußeren Musters, `DomainScan::early`) und die zwei stärksten Minima
        // (lokale Spiralen). Gemessen in 10^75: Die globalen Minima lagen fast nur bei winzigen
        // Verzierungen kurz vor der Flucht (Newton konvergierte selten); die frühe Domäne der Periode 39
        // traf das Zentrum der großen Spirale auf 6 Pixel.
        let mut early: Vec<(RefPoint, misiurewicz::DomainHit)> = Vec::new();
        let mut hits: Vec<(RefPoint, misiurewicz::DomainHit)> = Vec::new();
        let view_scale = navigate::half_height_log2(view.zoom_log2);
        let spiral_probes: Vec<RefPoint> = probes.iter().skip(2).map(|(p, _)| p.clone()).collect();
        for pt in spiral_probes {
            if is_cancelled(cancel) {
                return Err(Cancelled);
            }
            // Atom-Perioden (Teilperioden) des Orbits an der Mitte: Perioden der umgebenden Minibrots
            let partials = misiurewicz::domains(formula, &pt, &[], max_iter, None, cancel, &|_| {})?.partials;
            let periods = spiral_periods(opts.spiral_periods, &partials);
            let mut scan = misiurewicz::domains(formula, &pt, &periods, max_iter, Some(view_scale), cancel, &|_| {})?;
            scan.early.sort_by_key(|hh| hh.preperiod);
            early.extend(scan.early.into_iter().take(3).map(|hh| (pt.clone(), hh)));
            scan.hits.retain(|hh| hh.dist_log2 < view_scale + 1.0);
            scan.hits.sort_by(|a, b| a.value_log2.total_cmp(&b.value_log2));
            hits.extend(scan.hits.into_iter().take(2).map(|hh| (pt.clone(), hh)));
            tick(1.0);
        }
        // Frühe (große) zuerst, kleinste Präperiode vorn; dann die stärksten Minima. Gleiches (q, p)
        // höchstens zweimal (symmetrische Formen haben zwei gleichartige Zentren).
        early.sort_by_key(|(_, hh)| hh.preperiod);
        hits.sort_by(|a, b| a.1.value_log2.total_cmp(&b.1.value_log2));
        // abwechselnd früh und stark: In flachen Ansichten führen die starken Minima zu den sichtbaren
        // Spiralen (Seepferdchental), in der Tiefe die frühen
        let mut cands: Vec<(bool, RefPoint, misiurewicz::DomainHit)> = Vec::with_capacity(early.len() + hits.len());
        let (mut ei, mut hi) = (early.into_iter(), hits.into_iter());
        loop {
            let (a, b) = (ei.next(), hi.next());
            if a.is_none() && b.is_none() {
                break;
            }
            cands.extend(a.map(|(p, hh)| (true, p, hh)));
            cands.extend(b.map(|(p, hh)| (false, p, hh)));
        }
        let mut tried: Vec<(u32, u32)> = Vec::new();
        let mut spirals: Vec<Feature> = Vec::new();
        let mut newtons = 0;
        // Versuche seit dem letzten Fund: Nach drei Funden beenden zehn erfolglose Versuche die Suche
        // (Newton ohne Konvergenz kostet in der Tiefe je 0,3–0,6 s)
        let mut misses = 0;
        for (is_early, pt, hh) in &cands {
            if spirals.len() >= opts.max_spirals || newtons >= opts.max_spiral_newtons || (spirals.len() >= 3 && misses >= 10) {
                break;
            }
            misses += 1;
            if tried.iter().filter(|t| **t == (hh.preperiod, hh.period)).count() >= 2 {
                continue;
            }
            tried.push((hh.preperiod, hh.period));
            let est = nucleus::estimate_seconds(formula, (hh.preperiod + hh.period) as u64, bits) * 12.0;
            if est > opts.newton_budget_s {
                continue;
            }
            newtons += 1;
            phase(&format!("Spirale prüfen ({}/{})", newtons, opts.max_spiral_newtons));
            let mopts = MisiOptions { bits, max_steps: 24, ..Default::default() };
            let m = match misiurewicz::newton(formula, pt, hh.preperiod, hh.period, &mopts, cancel, &|_| {}) {
                Ok(m) => m,
                Err(MisiError::Cancelled) => return Err(Cancelled),
                Err(_) => {
                    tick(1.0);
                    continue;
                }
            };
            tick(1.0);
            let sp = m.spiral();
            let tol = view.spacing(h).log2_abs() - 8.0;
            // Große (frühe) Spiralen: auch wenn sie in der Tiefe „durchdrehen“ (|D| nahe 1), sind sie im
            // Bild deutliche Spiralen; lokale nur im gut sichtbaren Bereich
            let visible = if *is_early { sp.repeat_zoom_log2 > 0.02 && sp.degrees_per_zoom10().abs() >= 45.0 } else { sp.is_visible() };
            if !visible
                || !in_view(view, w, h, &m.point, 0.0)
                || spirals.iter().any(|s| close(&s.point, &m.point, tol))
                || out.iter().any(|s| close(&s.point, &m.point, tol))
            {
                continue;
            }
            let f = Feature {
                kind: FeatureKind::Spiral,
                point: m.point,
                period: m.period,
                preperiod: m.preperiod,
                size: None,
                atom_log2: None,
                multiplier: Some(sp),
                targets: vec![DepthTarget {
                    kind: navigate::TargetKind::Spiral,
                    zoom_log2: view.zoom_log2 + SPIRAL_ZOOM_STEP_LOG2,
                }],
            };
            emit(&f);
            spirals.push(f);
            misses = 0;
        }
        out.extend(spirals);
    }
    progress(1.0);
    Ok(out)
}

/// Spiralzentrum nahe einem Punkt suchen: Domänen am Punkt (Perioden `1 … periods` und
/// Atom-Perioden), Newton für die stärksten Treffer; das nächstgelegene abstoßende Zentrum innerhalb
/// von `radius` (log2) gewinnt, gut sichtbare Spiralen bevorzugt ([`Spiral::is_pleasant`]).
#[allow(clippy::too_many_arguments)]
pub fn spiral_near(
    formula: FormulaId,
    at: &RefPoint,
    radius_log2: f64,
    periods: u32,
    max_iter: u64,
    bits: u32,
    cancel: &AtomicBool,
    progress: Progress<'_>,
) -> Result<Option<misiurewicz::Misiurewicz>, Cancelled> {
    // Messpunkte: der Punkt selbst und vier Punkte im Abstand radius/4 (liegt der Punkt im Inneren eines
    // Minibrots, entkommt sein Orbit nie und löst keine Spirale auf)
    // (zwei Ringe: radius/4 diagonal, radius/2 auf den Achsen; symmetrische Formen liefern an
    // symmetrischen Messpunkten dieselben (q, p), die Newton aber zu verschiedenen Punkten führen)
    let mut probes = vec![at.clone()];
    let e = radius_log2.floor() - 2.0;
    let k = (radius_log2 - 2.0 - e).exp2();
    for (dx, dy) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let s = k * std::f64::consts::FRAC_1_SQRT_2;
        probes.push(offset_point(at, CFexp::new(dx * s, dy * s, e as i32)));
    }
    for (dx, dy) in [(2.0, 0.0), (0.0, 2.0), (-2.0, 0.0), (0.0, -2.0)] {
        probes.push(offset_point(at, CFexp::new(dx * k, dy * k, e as i32)));
    }
    // Welle 2: zuerst die frühen Domänen (große Spiralen, siehe `find_features`), dann die stärksten
    let mut early: Vec<(bool, RefPoint, misiurewicz::DomainHit)> = Vec::new();
    let mut hits: Vec<(bool, RefPoint, misiurewicz::DomainHit)> = Vec::new();
    for (i, pt) in probes.iter().enumerate() {
        let partials = misiurewicz::domains(formula, pt, &[], max_iter, None, cancel, &|_| {})?.partials;
        let ps = spiral_periods(periods, &partials);
        let mut scan = misiurewicz::domains(formula, pt, &ps, max_iter, Some(radius_log2 - 1.0), cancel, &|_| {})?;
        scan.early.sort_by_key(|h| h.preperiod);
        early.extend(scan.early.into_iter().take(if i == 0 { 3 } else { 2 }).map(|h| (true, pt.clone(), h)));
        scan.hits.sort_by(|a, b| a.value_log2.total_cmp(&b.value_log2));
        hits.extend(scan.hits.into_iter().take(if i == 0 { 8 } else { 4 }).map(|h| (false, pt.clone(), h)));
        progress(0.2 * (i + 1) as f32 / probes.len() as f32);
    }
    early.sort_by_key(|(_, _, h)| h.preperiod);
    early.truncate(8);
    let hits: Vec<(bool, RefPoint, misiurewicz::DomainHit)> = hits.into_iter().take(16).chain(early).collect();
    let mut best: Option<(f64, misiurewicz::Misiurewicz)> = None;
    let n = hits.len().min(28);
    for (i, (_, pt, hh)) in hits.iter().take(n).enumerate() {
        if is_cancelled(cancel) {
            return Err(Cancelled);
        }
        progress(0.2 + 0.8 * i as f32 / n as f32);
        // Eine gut sichtbare Spirale ist gefunden und einige Kandidaten sind geprüft: genug
        if i >= 6 && best.as_ref().is_some_and(|(_, m)| m.spiral().is_pleasant()) {
            break;
        }
        let mopts = MisiOptions { bits, max_steps: 24, ..Default::default() };
        let res = misiurewicz::newton(formula, pt, hh.preperiod, hh.period, &mopts, cancel, &|_| {});
        match res {
            Ok(m) if m.spiral().is_repelling() => {
                // Nähe zählt, gut sichtbare Spiralen (45° … 500° je Zoom × 10) werden bevorzugt
                let dl = dist_log2(&m.point, at);
                let sp = m.spiral();
                let penalty = if sp.is_pleasant() { 0.0 } else if sp.is_visible() { 2.0 } else { 6.0 };
                let score = dl + penalty;
                if dl <= radius_log2 && best.as_ref().is_none_or(|(b, _)| score < *b) {
                    best = Some((score, m));
                }
            }
            Err(MisiError::Cancelled) => return Err(Cancelled),
            _ => {}
        }
    }
    progress(1.0);
    Ok(best.map(|b| b.1))
}

/// Punkt um einen (kleinen) Versatz verschieben.
fn offset_point(p: &RefPoint, off: CFexp) -> RefPoint {
    RefPoint {
        re: &p.re + crate::location::f64_scaled_to_fixed(off.re, off.exp, p.frac_bits),
        im: &p.im + crate::location::f64_scaled_to_fixed(off.im, off.exp, p.frac_bits),
        frac_bits: p.frac_bits,
    }
}

/// Perioden für die Spiralsuche: `1 … small`, die letzten 12 Atom-Perioden des Orbits und das 2- und
/// 3-Fache der beiden größten. Grund (Renormierung): Nahe einem Minibrot der Periode P verhält sich die
/// Rechnung nach je P Schritten wie `z² + c'`; die Spiralen seiner eingebetteten Julia-Menge haben
/// deshalb Perioden k·P mit kleinem k (gemessen in 10^75 nahe p20353, QA-Bericht).
pub fn spiral_periods(small: u32, partials: &[u32]) -> Vec<u32> {
    let mut ps: Vec<u32> = (1..=small.max(1)).collect();
    ps.extend(partials.iter().rev().take(12).copied());
    for &p in partials.iter().rev().take(2).filter(|&&p| p >= 2) {
        ps.extend([p.saturating_mul(2), p.saturating_mul(3)]);
    }
    ps.sort_unstable();
    ps.dedup();
    ps
}

/// Zahl mit Tausenderpunkten (Meldungen).
pub fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Ort für ein Spiralzentrum: Mitte auf dem Punkt, Zoom wie angegeben.
pub fn spiral_location(base: &Location, point: &RefPoint, zoom_log2: f64, height: u32) -> Location {
    let mut l = base.clone();
    l.julia = None;
    l.julia_hp = None;
    l.zoom_log2 = zoom_log2.clamp(crate::location::MIN_ZOOM_LOG2, crate::location::MAX_ZOOM_LOG2);
    let bits = point.frac_bits.max(crate::location::bits_for_zoom(l.zoom_log2, height.max(1)));
    let p = point.with_frac_bits(bits);
    l.center_re = p.re;
    l.center_im = p.im;
    l.frac_bits = bits;
    l.ensure_precision(height.max(1));
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::no_progress;

    #[test]
    fn finds_island_and_spirals_in_seahorse_view() {
        // Ansicht um die p39-Insel mit halber Höhe ≈ 4e-4 (Seepferdchental, Spiralen ringsum)
        let view = Location::from_decimal(FormulaId::Mandelbrot, "-0.7436", "0.1318", 12.3).unwrap();
        let cancel = AtomicBool::new(false);
        let t0 = std::time::Instant::now();
        let mut emitted = 0;
        let feats = find_features(
            FormulaId::Mandelbrot,
            &view,
            426,
            240,
            &FinderOptions { max_iter: 20_000, ..Default::default() },
            &cancel,
            &no_progress,
            &|_| {},
            &mut |_| emitted += 1,
        )
        .unwrap();
        assert_eq!(emitted, feats.len());
        for f in &feats {
            eprintln!("{:?} p={} q={} {:?} {:?} {:?}", f.kind, f.period, f.preperiod, f.point.to_f64(), f.size.map(|s| s.log2), f.multiplier);
        }
        eprintln!("Zeit {:?}", t0.elapsed());
        let minis: Vec<_> = feats.iter().filter(|f| f.kind == FeatureKind::Minibrot).collect();
        let spirals: Vec<_> = feats.iter().filter(|f| f.kind == FeatureKind::Spiral).collect();
        assert!(!minis.is_empty(), "keine Minibrots");
        assert!(!spirals.is_empty(), "keine Spiralen");
        for f in &feats {
            let (x, y) = navigate_pixel(&view, 426, 240, &f.point);
            assert!(x > -50.0 && x < 476.0 && y > -30.0 && y < 270.0, "{:?} bei {x},{y}", f.kind);
        }
        for m in &minis {
            assert!(m.targets.iter().any(|t| t.kind == navigate::TargetKind::Minibrot));
        }
        for s in &spirals {
            assert!(s.multiplier.unwrap().is_repelling() && s.preperiod >= 1);
        }
        assert!(t0.elapsed().as_secs_f64() < 20.0, "{:?}", t0.elapsed());
    }

    #[test]
    fn spiral_near_finds_m_30_33() {
        let cancel = AtomicBool::new(false);
        let at = RefPoint {
            re: crate::location::parse_decimal_fixed("-0.7436", 128).unwrap(),
            im: crate::location::parse_decimal_fixed("0.1318", 128).unwrap(),
            frac_bits: 128,
        };
        let m = spiral_near(FormulaId::Mandelbrot, &at, -10.0, 40, 20_000, 128, &cancel, &no_progress).unwrap().unwrap();
        let (re, im) = m.point.to_f64();
        assert!((re + 0.743608256744596).abs() < 1e-12 && (im - 0.131787411550946).abs() < 1e-12, "{re} {im}");
    }

    #[test]
    fn pixel_mapping_inverts_pixel_offset() {
        let mut view = Location::from_decimal(FormulaId::Mandelbrot, "-0.75", "0.1", 200.0).unwrap();
        view.rotation_deg = 33.0;
        view.ensure_precision(720);
        let (re, im) = view.pixel_point(100.25, 600.5, 1280, 720);
        let p = RefPoint { re, im, frac_bits: view.frac_bits };
        let (x, y) = navigate_pixel(&view, 1280, 720, &p);
        assert!((x - 100.25).abs() < 1e-6 && (y - 600.5).abs() < 1e-6, "{x} {y}");
        assert_eq!(thousands(1234567), "1.234.567");
    }
}

#[cfg(test)]
mod deep_debug {
    use super::*;
    use crate::frame::no_progress;

    /// Diagnose (von Hand): Spiralen in 10^75 nahe dem Minibrot p20353.
    #[test]
    #[ignore]
    fn deep_spiral_debug() {
        let re = "-0.743643887037150779177337127648807378400682722189270727083180571481311637633691158306005104565326922943558";
        let im = "0.131825904205329750198853866111489757036538835279774556788926785293774963965434781170297142590181758088784";
        let mut view = Location::from_decimal(FormulaId::Mandelbrot, re, im, 250.0).unwrap();
        view.max_iter = 400_000;
        view.ensure_precision(720);
        let cancel = AtomicBool::new(false);
        let t0 = std::time::Instant::now();
        let c0 = RefPoint::center_of(&view);
        let sn = spiral_near(FormulaId::Mandelbrot, &c0, -247.5, 24, 1_600_000, view.frac_bits + 60, &cancel, &no_progress).unwrap();
        eprintln!("spiral_near: {:?} in {:?}", sn.map(|m| (m.preperiod, m.period, dist_log2(&m.point, &c0), m.spiral().degrees_per_zoom10())), t0.elapsed());
        let (px, py) = std::env::var("FZ_PROBE")
            .ok()
            .and_then(|s| s.split_once(',').map(|(a, b)| (a.parse().unwrap_or(300.0), b.parse().unwrap_or(150.0))))
            .unwrap_or((300.0, 150.0));
        let mut pv = view.clone();
        pv.add_offset(view.delta_offset(px, py, 720));
        let at = RefPoint::center_of(&pv);
        let partials = misiurewicz::domains(FormulaId::Mandelbrot, &at, &[], 800_000, None, &cancel, &no_progress).unwrap();
        eprintln!("Iterationen {}, Teilperioden {:?}", partials.iterations, partials.partials);
        let np: u32 = std::env::var("FZ_PERIODS").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
        let ps = spiral_periods(np, &partials.partials);
        let scan = misiurewicz::domains(FormulaId::Mandelbrot, &at, &ps, 800_000, Some(-249.0), &cancel, &no_progress).unwrap();
        let mut hits = if std::env::var("FZ_EARLY").is_ok() { scan.early.clone() } else { scan.hits.clone() };
        if std::env::var("FZ_EARLY").is_ok() {
            hits.sort_by_key(|h| h.preperiod);
        } else {
            hits.sort_by(|a, b| a.dist_log2.total_cmp(&b.dist_log2));
            hits.retain(|h| h.dist_log2 < -249.0);
        }
        for h in hits.iter().take(60) {
            let t0 = std::time::Instant::now();
            let r = misiurewicz::newton(FormulaId::Mandelbrot, &at, h.preperiod, h.period, &MisiOptions { bits: view.frac_bits + 40, max_steps: 24, ..Default::default() }, &cancel, &no_progress);
            match r {
                Ok(m) => eprintln!(
                    "p={} q={} v=2^{:.1} d=2^{:.1}: M({},{}) Abstand 2^{:.1} Pixel {:?} |D|=2^{:.2} {:.1}°/×10 in {:?}",
                    h.period, h.preperiod, h.value_log2, h.dist_log2, m.preperiod, m.period, dist_log2(&m.point, &at), { let (x, y) = navigate_pixel(&view, 1280, 720, &m.point); (x.round(), y.round()) },
                    m.multiplier_log2, m.spiral().degrees_per_zoom10(), t0.elapsed()
                ),
                Err(e) => eprintln!("p={} q={} v=2^{:.1} d=2^{:.1}: {e:?} in {:?}", h.period, h.preperiod, h.value_log2, h.dist_log2, t0.elapsed()),
            }
        }
    }
}

#[cfg(test)]
mod deep_features {
    use super::*;
    use crate::frame::no_progress;

    /// Diagnose (von Hand, Welle 2): „Was ist hier?“ in 10^75 – wo liegen die Spiralen im Bild?
    /// `cargo test -p fz-core --release --lib deep_find_features -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn deep_find_features() {
        let re = "-0.743643887037150779177337127648807378400682722189270727083180571481311637633691158306005104565326922943558";
        let im = "0.131825904205329750198853866111489757036538835279774556788926785293774963965434781170297142590181758088784";
        let mut view = Location::from_decimal(FormulaId::Mandelbrot, re, im, 250.0).unwrap();
        view.max_iter = 400_000;
        view.ensure_precision(720);
        let cancel = AtomicBool::new(false);
        let t0 = std::time::Instant::now();
        let opts = FinderOptions { max_iter: 800_000, ..Default::default() };
        let feats = find_features(FormulaId::Mandelbrot, &view, 1280, 720, &opts, &cancel, &no_progress, &|_| {}, &mut |f| {
            let (x, y) = navigate_pixel(&view, 1280, 720, &f.point);
            eprintln!(
                "{:7.2} s  {:?} p={} q={} Pixel ({:.0}, {:.0}) {}",
                t0.elapsed().as_secs_f64(),
                f.kind,
                f.period,
                f.preperiod,
                x,
                y,
                f.multiplier.map(|m| format!("|D|=2^{:.2} {:.1}°/×10", m.repeat_zoom_log2, m.degrees_per_zoom10())).unwrap_or_default()
            );
        })
        .unwrap();
        eprintln!("{} Funde in {:?}", feats.len(), t0.elapsed());
        let c0 = RefPoint::center_of(&view);
        let sn = spiral_near(FormulaId::Mandelbrot, &c0, -247.5, 40, 1_600_000, view.frac_bits + 60, &cancel, &no_progress).unwrap();
        eprintln!(
            "spiral_near: {:?} in {:?}",
            sn.map(|m| (m.preperiod, m.period, navigate_pixel(&view, 1280, 720, &m.point), m.spiral().degrees_per_zoom10())),
            t0.elapsed()
        );
    }
}
