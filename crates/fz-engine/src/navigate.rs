//! Entdecken: Hintergrund-Jobs der Navigation (früher `minibrot.rs`; Entdecken V2, Paket E-D).
//!
//! - **„Zum nächsten Minibrot“** ([`spawn_minibrot`], Roadmap M5): Ball-Periode um die Bildmitte,
//!   Kern, Größe → Zoom. Seit V2 dazu die **Ziel-Tiefen** (Julia-Form, Formstufen, Minibrot) nach der
//!   Halbierungsregel (`fz_core::navigate`), für die Zielwahl mit Bildkarten.
//! - **„Struktur suchen“** ([`spawn_structures`], „Was ist hier?“): Minibrots und Spiralzentren in der
//!   Ansicht (`fz_core::structure`), jeder Fund sofort als Ereignis.
//! - **„Ziel berechnen“** ([`spawn_target`]): Minibrot nahe einem Klickpunkt („Form verdoppeln“),
//!   Spiralzentrum nahe einem Punkt („Spirale“) oder die Ziele zu einem bekannten Kern (Live-Hinweis).
//! - **Live-Hinweise** ([`finding_of`]): Fund der automatischen Referenzwahl der Ansicht (Kern oder
//!   Ball-Periode) für die Plakette „Minibrot in der Nähe“ (kostet nichts, die Ansicht rechnet ihn
//!   ohnehin).
//!
//! **Kernsuche (P5-1, Entwurf `v2-funktionen.md` §11):** Ein Hochpräzisionsorbit am Startpunkt (Mitte,
//! Klickpunkt, bekannter Kern) liefert die Ball-Periode und dient als Perturbationsbezug
//! (`fz_core::nucleus_pert`). Newton läuft per Perturbation (f64/floatexp, BLA) bis zur
//! f64-Genauigkeit, danach nur wenige Hochpräzisionsauswertungen (`nucleus::refine_from`: Newton,
//! dann exakte Sekante). Ring-Kandidaten (kleinere Minibrots um die Mitte) laufen parallel an
//! derselben Referenz (Ball-Periode und Newton), nur der beste geht in die Hochpräzision. Liegt die letzte
//! Auswertung nahe genug am Kern, ist sie eine fertige Referenz für die Ansicht am Ziel ([`handover_for`]).
//!
//! **Fortschritt und Restzeit:** Gemeldet wird der Zeitanteil `t / (t + Rest)`; die Oberfläche
//! rechnet daraus `t·(1 − x)/x` = Rest. Der Rest stützt sich auf gemessene Zeiten (Rate des ersten
//! Hochpräzisionsorbits, Dauer der Newton-Schritte), solange die erste Referenz läuft, bleibt der
//! Anteil unter 3 % (keine Restzeit).
//!
//! Alle Jobs laufen in eigenen Threads (nur CPU, `fz-core`), **ohne Zeitgrenze** (Roadmap V2, N5),
//! melden Phase und Fortschritt und lassen sich jederzeit abbrechen (Verwerfen des Griffs).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crossbeam_channel::{Sender, unbounded};
use fz_core::frame::FrameSpec;
use fz_core::location::bits_for_zoom;
use fz_core::navigate::{self as nav, ComplexSize, TargetKind};
use fz_core::nucleus::{self, NucleusError, RefineOptions, RefineStatus};
use fz_core::nucleus_pert::{self as np, PertNewtonOptions, PertNucleus, PertRef};
use fz_core::reference::{self, OrbitOptions, PeriodStop, RefKind, Reference};
use fz_core::structure::{self, FinderOptions};
use fz_core::{CFexp, Fexp, Location, RefPoint};
use fz_i18n::{tr, trf};
use parking_lot::Mutex;
use rayon::prelude::*;

use crate::{
    MinibrotEvent, MinibrotHandle, MinibrotTarget, NavEvent, NavHandle, NavTarget, SpiralTarget, TargetRequest,
    ViewFinding,
};

/// Anteil der Bildhöhe, den das Minibrot am Ziel füllt.
const FILL: f64 = nav::MINIBROT_FILL;

/// Startet einen Thread, der `work` ausführt und das Ergebnis meldet (Panik → Fehler). `lower`: Priorität
/// „unter normal“ (wie der CPU-Pool). Die Kernsuche läuft dagegen normal wie der Referenz-Thread der
/// Ansicht (`refs.rs`): Ihr Hochpräzisionsorbit nutzt höchstens Kerne − 1 Threads (P5-2) und erbt die
/// Priorität; „unter normal“ bricht er unter Fremdlast ein (gemessen 40 s statt 8 s je Auswertung).
fn spawn_thread<E: Send + 'static>(
    name: &str,
    lower: bool,
    cancel: Arc<AtomicBool>,
    tx: Sender<E>,
    work: impl FnOnce(&AtomicBool, &Sender<E>) -> E + Send + 'static,
    on_panic: impl FnOnce() -> E + Send + 'static,
) {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
        if lower {
            crate::lower_thread_priority();
        }
        let ev = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&cancel, &tx))).unwrap_or_else(|_| on_panic());
        let _ = tx.send(ev);
    });
    if let Err(e) = spawned {
        log::error!("Thread {name}: {e}");
    }
}

/// Rechen-Pool der Kernsuche (alle logischen Prozessoren, Priorität „unter normal“): Kandidaten,
/// BLA-Tabelle, Ableitungen über den Orbit.
fn pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(crate::default_cpu_threads())
            .thread_name(|i| format!("fz-kern-{i}"))
            .start_handler(|_| crate::lower_thread_priority())
            .build()
            .expect("Thread-Pool der Kernsuche")
    })
}

pub(crate) fn spawn_minibrot(location: Location, width: u32, height: u32) -> MinibrotHandle {
    let (tx, rx) = unbounded();
    let cancel = Arc::new(AtomicBool::new(false));
    spawn_thread(
        "fz-minibrot",
        false,
        cancel.clone(),
        tx,
        move |cancel, tx| {
            let res = search(&location, width, height, cancel, tx);
            match res {
                Ok(t) => MinibrotEvent::Found(Box::new(t)),
                Err(_) if cancel.load(Ordering::Relaxed) => MinibrotEvent::Cancelled,
                Err(e) => MinibrotEvent::Failed(e),
            }
        },
        || MinibrotEvent::Failed(tr("interner Fehler").into()),
    );
    MinibrotHandle { events: rx, cancel }
}

/// Fehler eines Versuchs: `stop` = weitere Versuche sinnlos (abgebrochen, nicht möglich).
#[derive(Debug)]
struct Miss {
    stop: bool,
    msg: String,
}

impl Miss {
    fn cancelled() -> Miss {
        Miss { stop: true, msg: "abgebrochen".into() }
    }
}

/// Rückmeldungen an den Aufrufer (Fortschritt, Phase), unabhängig vom Ereignistyp.
trait Report: Sync {
    fn progress(&self, x: f32);
    fn phase(&self, s: String);
}

impl Report for Sender<MinibrotEvent> {
    fn progress(&self, x: f32) {
        let _ = self.send(MinibrotEvent::Progress(x.clamp(0.0, 0.99)));
    }
    fn phase(&self, s: String) {
        let _ = self.send(MinibrotEvent::Phase(s));
    }
}

impl Report for Sender<NavEvent> {
    fn progress(&self, x: f32) {
        let _ = self.send(NavEvent::Progress(x.clamp(0.0, 0.99)));
    }
    fn phase(&self, s: String) {
        let _ = self.send(NavEvent::Phase(s));
    }
}

/// Uhr für Fortschritt und Restzeit (siehe Moduldoku): meldet `t / (t + Rest)`, nie rückwärts.
struct Clock<'a> {
    t0: Instant,
    rep: &'a dyn Report,
    /// größter gemeldeter Anteil (Bits eines nicht negativen f32: Reihenfolge wie die Zahl)
    sent: AtomicU32,
}

impl<'a> Clock<'a> {
    fn new(rep: &'a dyn Report) -> Clock<'a> {
        Clock { t0: Instant::now(), rep, sent: AtomicU32::new(0) }
    }

    fn send(&self, x: f32) {
        let x = x.clamp(0.0, 0.99);
        let prev = self.sent.fetch_max(x.to_bits(), Ordering::Relaxed);
        if x.to_bits() > prev {
            self.rep.progress(x);
        }
    }

    /// Restzeit noch unbekannt (erste Referenz, Länge des Orbits offen): Anteil unter 3 %, die
    /// Oberfläche zeigt dann noch keine Restzeit.
    fn early(&self, x: f32) {
        self.send(0.025 * x.clamp(0.0, 1.0));
    }

    /// Geschätzte Restzeit in Sekunden.
    fn remaining(&self, rem_s: f64) {
        if !rem_s.is_finite() {
            return;
        }
        let el = self.t0.elapsed().as_secs_f64();
        let tot = el + rem_s.max(0.0);
        if tot > 0.0 {
            self.send((el / tot) as f32);
        }
    }
}

/// Gemessene Rate des Hochpräzisionsorbits: Sekunden je Iteration bei `bits` Nachkommabits.
#[derive(Clone, Copy, Debug)]
struct Rate {
    s_per_iter: f64,
    bits: u32,
}

/// Wie der Hochpräzisionsorbit am Startpunkt endet.
#[derive(Clone, Copy, Debug)]
enum Stop {
    /// Ball-Periode mit diesem Radius (oder `max_iter`).
    Ball(Fexp),
    /// Genau `p + 1` Werte (bekannter Kern).
    Exact(u32),
}

struct Ctx<'a> {
    loc: &'a Location,
    h: u32,
    hd: Fexp,
    cancel: &'a AtomicBool,
    rep: &'a dyn Report,
    clock: Clock<'a>,
    rate: Mutex<Option<Rate>>,
}

impl<'a> Ctx<'a> {
    fn new(loc: &'a Location, h: u32, hd: Fexp, cancel: &'a AtomicBool, rep: &'a dyn Report) -> Ctx<'a> {
        Ctx { loc, h, hd, cancel, rep, clock: Clock::new(rep), rate: Mutex::new(None) }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Geschätzte Sekunden für `iters` Hochpräzisionsiterationen bei `bits` (gemessene Rate, nach
    /// dem K1-Modell auf andere Präzisionen umgerechnet; ohne Messung das Modell allein).
    fn hp_seconds(&self, iters: u64, bits: u32) -> f64 {
        let f = self.loc.formula;
        match *self.rate.lock() {
            Some(r) => {
                iters as f64 * r.s_per_iter * nucleus::estimate_seconds(f, 1000, bits) / nucleus::estimate_seconds(f, 1000, r.bits)
            }
            None => nucleus::estimate_seconds(f, iters, bits),
        }
    }

    fn measured(&self, seconds: f64, iters: usize, bits: u32) {
        if iters > 1000 && seconds > 0.0 {
            *self.rate.lock() = Some(Rate { s_per_iter: seconds / iters as f64, bits });
        }
    }

    /// Hochpräzisionsorbit am Punkt `pt` als Perturbationsbezug (mit BLA für `|δc| ≤ dc_max`).
    fn reference(&self, pt: &RefPoint, stop: Stop, max_iter: u64, dc_max: Option<Fexp>) -> Result<PertRef, Miss> {
        let o = match stop {
            Stop::Ball(radius) => OrbitOptions { stop: PeriodStop::Ball { radius }, ..OrbitOptions::new(max_iter) },
            Stop::Exact(p) => OrbitOptions { stop: PeriodStop::None, max_len: p as u64 + 1, ..OrbitOptions::new(p as u64) },
        };
        // Restzeit: bei Ball-Stopp ist die Länge offen (kein Rest, Anteil < 3 %); bei bekannter Periode
        // aus dem eigenen Fortschritt, dazu etwa eine weitere Auswertung
        let t = Instant::now();
        let progress = |x: f32| match stop {
            Stop::Exact(_) if x >= 0.02 => {
                let per = t.elapsed().as_secs_f64() / x as f64;
                self.clock.remaining((1.0 - x as f64) * per + per);
            }
            _ => self.clock.early(x),
        };
        let r = reference::compute(self.loc.formula, pt, self.loc, &o, self.cancel, &progress)
            .map_err(|_| Miss::cancelled())?;
        self.measured(r.seconds, r.orbit.z.len(), pt.frac_bits);
        // Kurze Orbits ohne BLA und ohne Pool (ein Pool-Auftrag wartet unter Last länger, als er dauert)
        let pref = if PertRef::worth_bla(&r) { pool().install(|| PertRef::new(r, dc_max)) } else { PertRef::new(r, None) };
        pref.ok_or_else(|| Miss { stop: true, msg: tr("Für diese Formel gibt es keine Kernsuche.").into() })
    }

    /// Erste Phase: Newton per Perturbation ab `start` (Versatz zum Bezugspunkt). `later_s`: Zeit
    /// der Phasen danach (für die Restzeit). Prüft den Abstand nicht.
    fn approach(&self, pref: &PertRef, start: CFexp, p: u32, max_dist_log2: f64, later_s: f64) -> Result<PertNucleus, Miss> {
        self.rep.phase(trf!("Kern der Periode {} annähern", structure::thousands(p)));
        let t = Instant::now();
        let hp = 2.0 * self.hp_seconds(p as u64, pref.point().frac_bits);
        // Erst ab dem dritten Newton-Schritt melden (die Phase dauert meist Millisekunden; vorher wäre die
        // Restzeit fast nur die geschätzte Hochpräzision)
        let on_step = |k: u32| {
            if k >= 3 {
                let per = t.elapsed().as_secs_f64() / k as f64;
                self.clock.remaining((12.0 - k as f64).max(2.0) * per + hp + later_s);
            }
        };
        let opts = PertNewtonOptions { max_dist_log2: Some(max_dist_log2), ..Default::default() };
        pref.newton(np::fe(start), p, &opts, self.cancel, &on_step).map_err(|e| match e {
            NucleusError::Cancelled => Miss::cancelled(),
            e => Miss { stop: false, msg: trf!("Newton fand keinen Kern (Periode {}): {}", p, format!("{e:?}")) },
        })
    }

    /// Zweite Phase: Hochpräzision ab dem Ergebnis der Perturbation, dann die Ziel-Orte.
    /// `start`: Startversatz (für die Abstandsprüfung `max_dist_log2`).
    fn finish(&self, pref: &PertRef, start: CFexp, pn: &PertNucleus, max_dist_log2: f64, later_s: f64) -> Result<MinibrotTarget, Miss> {
        let f = self.loc.formula;
        let p = pn.period;
        let bits = pref.point().frac_bits.max(nucleus::bits_for_size(pn.size_log2));
        let start_pt = np::offset_point(pref.point(), np::fe(start), pref.point().frac_bits);
        // Liegt der Kern schon (auf die Toleranz) am Bezugspunkt, ist dessen Orbit die erste Auswertung.
        let at_ref = pref.reference().orbit.z.len() > p as usize
            && np::abs_log2(pn.offset) <= pn.size_log2 + nucleus::REFINE_TOL_LOG2
            && pref.point().frac_bits as f64 >= -pn.size_log2 + 48.0;
        let (c0, first) = if at_ref {
            (pref.point().clone(), Some(pref.reference().clone()))
        } else {
            (np::offset_point(pref.point(), pn.offset, bits), None)
        };
        // Erwartete Auswertungen vor der ersten: Krümmungsmaßstab noch unbekannt, gemessen liegt er bei
        // etwa der halben Tiefe der Ansicht (2^-164 bei Zoom 2^306, 2^-558 bei 2^1090, 2^-919 bei 2^1353)
        let expected0 = nucleus::expected_refine_evals(
            pn.err_log2,
            None,
            pn.size_log2,
            np::pert_noise_log2(p),
            0.6 * self.hd.log2_abs(),
            -(bits as f64) + 8.0,
        )
        .max(1);
        // Fortschritt: je Auswertung gemessene Zeit (die erste aus der Rate des Startorbits)
        struct EvalClock {
            index: u32,
            started: Instant,
            phase_sent: u32,
        }
        let ec = Mutex::new(EvalClock { index: u32::MAX, started: Instant::now(), phase_sent: u32::MAX });
        let on_status = |st: RefineStatus| {
            let expected = if st.eval == 0 { expected0 } else { st.expected_evals.max(st.eval + 1) };
            {
                let mut g = ec.lock();
                if g.index != st.eval {
                    if g.index != u32::MAX && st.eval > g.index {
                        self.measured(g.started.elapsed().as_secs_f64(), p as usize + 1, st.bits);
                    }
                    g.index = st.eval;
                    g.started = Instant::now();
                }
                let key = st.eval * 1000 + expected;
                if g.phase_sent != key {
                    g.phase_sent = key;
                    self.rep.phase(trf!(
                        "Kern der Periode {} genau berechnen ({} von {})",
                        structure::thousands(p),
                        st.eval + 1,
                        expected
                    ));
                }
            }
            // Dauer einer Auswertung: ab 2 % der laufenden aus ihrem eigenen Fortschritt (folgt Fremdlast
            // sofort), sonst aus der gemessenen Dauer der vorigen. Vor den ersten 2 % der ersten Auswertung
            // keine Meldung: Die Rate des Startorbits kann unter Last um ein Mehrfaches daneben liegen
            // (gemessen bis 3,8×), der Balken springt sonst kurz falsch.
            let since = ec.lock().started.elapsed().as_secs_f64();
            let per = match (st.frac >= 0.02, st.eval) {
                (true, _) => since / st.frac as f64,
                (false, 0) => return,
                (false, _) => self.hp_seconds(p as u64, st.bits),
            };
            let left = (expected as f64 - st.eval as f64 - st.frac as f64).max(0.0);
            self.clock.remaining(left * per + later_s);
        };
        let opts = RefineOptions { max_evals: 16, size_log2_hint: Some(pn.size_log2), max_dist_log2: Some(max_dist_log2) };
        // im eigenen Thread (Priorität normal, siehe `spawn_thread`); die Ableitungen laufen im rayon-Pool
        let rf = nucleus::refine_from(f, &c0, p, self.loc, first, &opts, self.cancel, &on_status)
            .map_err(|e| match e {
                NucleusError::Cancelled => Miss::cancelled(),
                e => Miss { stop: false, msg: trf!("Kern der Periode {} nicht gefunden: {}", p, format!("{e:?}")) },
            })?;
        // Kern muss in der Nähe liegen (Newton kann zu einem anderen Kern gleicher Periode laufen)
        if dist_log2(&rf.nucleus.point, &start_pt) > max_dist_log2 {
            return Err(Miss { stop: false, msg: trf!("Kern der Periode {} liegt zu weit weg.", p) });
        }
        log::info!(
            "Kernsuche p{p}: Perturbation {} Schritte ({:.2} s), Hochpräzision {} Auswertungen {:?} s, Größe 2^{:.1}",
            pn.steps,
            pn.seconds,
            rf.nucleus.steps,
            rf.eval_seconds.iter().map(|s| (s * 100.0).round() / 100.0).collect::<Vec<_>>(),
            rf.details.size.log2_abs()
        );
        let size = ComplexSize::new(rf.details.size, rf.details.size_arg);
        let atom = rf.details.atom_size.map(|a| a.log2_abs());
        let t = build_target(self.loc, self.h, &rf.nucleus.point, p, size, atom);
        offer_reference(rf.reference, &t.location);
        Ok(t)
    }

    /// Beide Phasen; der Kern darf höchstens `2^max_dist_log2` vom Start entfernt liegen.
    fn locate(&self, pref: &PertRef, start: CFexp, p: u32, max_dist_log2: f64) -> Result<MinibrotTarget, Miss> {
        let pn = self.approach(pref, start, p, max_dist_log2, 0.0)?;
        self.check_dist(&pn, start, max_dist_log2)?;
        self.finish(pref, start, &pn, max_dist_log2, 0.0)
    }

    fn check_dist(&self, pn: &PertNucleus, start: CFexp, max_dist_log2: f64) -> Result<(), Miss> {
        let d = np::abs_log2(pn.offset - np::fe(start));
        if d > max_dist_log2 {
            return Err(Miss { stop: false, msg: trf!("Kern der Periode {} liegt zu weit weg.", pn.period) });
        }
        Ok(())
    }

    fn deeper(&self, t: &MinibrotTarget) -> bool {
        t.location.zoom_log2 > self.loc.zoom_log2 + 1.0
    }

    /// Wäre ein Minibrot dieser (geschätzten) Größe tiefer als die Ansicht?
    fn deeper_size(&self, size_log2: f64) -> bool {
        nucleus::zoom_log2_for_size(np::fexp_log2(size_log2), FILL) > self.loc.zoom_log2 + 1.0
    }
}

/// log2 |a − b|.
fn dist_log2(a: &RefPoint, b: &RefPoint) -> f64 {
    let bits = a.frac_bits.max(b.frac_bits);
    let (a, b) = (a.with_frac_bits(bits), b.with_frac_bits(bits));
    fz_core::location::fixed_pair_to_cfexp(&(&a.re - &b.re), &(&a.im - &b.im), bits).log2_abs()
}

/// Ziel-Orte zu einem Kern relativ zur Ansicht `loc` (Julia-Form, Formstufen, Minibrot).
pub(crate) fn build_target(
    loc: &Location,
    h: u32,
    point: &RefPoint,
    p: u32,
    size: ComplexSize,
    atom: Option<f64>,
) -> MinibrotTarget {
    let d = fz_core::hp::power_degree(loc.formula);
    let mut base = loc.clone();
    base.julia = None;
    base.max_iter = loc.max_iter.max((p as u64).saturating_mul(20)).min(100_000_000);
    let targets: Vec<NavTarget> = nav::depth_targets(loc.zoom_log2, size.log2, atom, d, nav::MAX_STAGE)
        .into_iter()
        .map(|t| NavTarget {
            kind: t.kind,
            symmetry: t.kind.symmetry(d),
            location: nav::target_location(&base, point, size, d, &t, h),
        })
        .collect();
    let mut location = base.clone();
    let zoom = nucleus::zoom_log2_for_size(size.abs(), FILL)
        .clamp(fz_core::location::MIN_ZOOM_LOG2, fz_core::location::MAX_ZOOM_LOG2);
    let t = nav::DepthTarget { kind: TargetKind::Minibrot, zoom_log2: zoom };
    location = nav::target_location(&location, point, size, d, &t, h);
    MinibrotTarget {
        location,
        period: p,
        size_log2: size.log2,
        nucleus: point.clone(),
        size,
        atom_log2: atom,
        targets,
    }
}

fn scale(r: Fexp, k: f64) -> Fexp {
    Fexp::new(r.m * k, r.e)
}

/// Ansicht mit ausreichender Präzision für Punkte in der Ansicht.
fn precise_base(loc: &Location, h: u32) -> Location {
    let bits = (bits_for_zoom(loc.zoom_log2, h) + 40).max(loc.frac_bits);
    let mut base = loc.clone();
    base.ensure_precision(h);
    if base.frac_bits < bits {
        let sh = (bits - base.frac_bits) as usize;
        base.center_re = &base.center_re << sh;
        base.center_im = &base.center_im << sh;
        base.frac_bits = bits;
    }
    base
}

fn unsupported(loc: &Location) -> Option<String> {
    (!fz_core::hp::is_power_formula(loc.formula) || loc.julia.is_some())
        .then(|| tr("Minibrots und Spiralen gibt es nur bei Mandelbrot und Multibrot (ohne Julia-Modus).").to_string())
}

/// Punkte auf zwei Ringen um die Mitte (Radius 0,25 und 0,5 halbe Diagonalen, je 8 Winkel).
fn ring_offsets(hd: Fexp) -> Vec<CFexp> {
    [0.25f64, 0.5]
        .iter()
        .flat_map(|&r| (0..8).map(move |i| (r, i as f64 * std::f64::consts::FRAC_PI_4 + r)))
        .map(|(r, a)| CFexp::new(r * a.cos() * hd.m, r * a.sin() * hd.m, hd.e))
        .collect()
}

fn search(loc: &Location, w: u32, h: u32, cancel: &AtomicBool, rep: &dyn Report) -> Result<MinibrotTarget, String> {
    if let Some(e) = unsupported(loc) {
        return Err(e);
    }
    let (w, h) = (w.max(1), h.max(1));
    let frame = FrameSpec::new(loc, w, h);
    let hd = frame.half_diagonal();
    let base = precise_base(loc, h);
    let center = RefPoint::center_of(&base);
    let max_iter = loc.max_iter.saturating_mul(4).clamp(10_000, 20_000_000);
    let c = Ctx::new(loc, h, hd, cancel, rep);
    let stopped = |e: Miss| if cancel.load(Ordering::Relaxed) { "abgebrochen".to_string() } else { e.msg };
    let mut last_err = String::from(tr("Kein Minibrot in der Nähe gefunden."));
    let near = hd.log2_abs() + 1.0;
    let zero = CFexp::ZERO;

    // 1) Hochpräzisionsorbit der Mitte: Ball-Periode mit der halben Diagonale (nächstes Minibrot nahe
    //    der Mitte), sonst mit dem ganzen Bild (aus dem gespeicherten Orbit). Er ist zugleich der
    //    Perturbationsbezug für alle Kandidaten (BLA bis 4 halbe Diagonalen).
    rep.phase(tr("Periode des nächsten Minibrots suchen").into());
    let pref = c.reference(&center, Stop::Ball(scale(hd, 0.5)), max_iter, Some(scale(hd, 4.0))).map_err(stopped)?;
    let p_center = match pref.reference().ball_period {
        Some(p) => Some(p),
        None => pref.ball_period(np::fe(zero), scale(hd, 2.0), max_iter, cancel).map_err(|_| "abgebrochen".to_string())?,
    };
    // Kern der Mitte per Perturbation; die Hochpräzision nur, wenn er tiefer liegt (sonst erst als
    // Rückfall nach der Ring-Suche)
    let mut center_pn: Option<PertNucleus> = None;
    let mut center_done: Option<MinibrotTarget> = None;
    if let Some(p) = p_center {
        match c.approach(&pref, zero, p, near, 0.0).and_then(|pn| c.check_dist(&pn, zero, near).map(|_| pn)) {
            Ok(pn) if c.deeper_size(pn.size_log2) => match c.finish(&pref, zero, &pn, near, 0.0) {
                Ok(t) if c.deeper(&t) => return Ok(t),
                Ok(t) => {
                    center_pn = Some(pn);
                    center_done = Some(t);
                }
                Err(e) if e.stop => return Err(stopped(e)),
                Err(e) => last_err = e.msg,
            },
            Ok(pn) => center_pn = Some(pn),
            Err(e) if e.stop => return Err(stopped(e)),
            Err(e) => last_err = e.msg,
        }
    }

    // 2) Ring um die Mitte: kleinere (tiefere) Minibrots in den Verzierungen des aktuellen.
    //    Perioden k·p sind Satelliten-Knospen des aktuellen Minibrots (keine Inseln) und zählen nicht.
    //    Ball-Periode und Newton je Punkt per Perturbation, alle Punkte parallel.
    let p_here = center_pn.as_ref().map(|pn| pn.period);
    rep.phase(tr("Kleinere Minibrots in der Umgebung suchen").into());
    let ring = ring_offsets(hd);
    let t_ring = Instant::now();
    let done = AtomicU32::new(0);
    let periods: Vec<Option<u32>> = if pref.escaped_early() {
        // Kurzer Bezug (Mitte entkommen): Rebasing am Ende verliert Genauigkeit, daher Ball-Periode je
        // Punkt in Hochpräzision (wie V1)
        let mut v = Vec::new();
        for (i, off) in ring.iter().enumerate() {
            if c.cancelled() {
                return Err("abgebrochen".into());
            }
            let mut l = base.clone();
            l.add_offset(*off);
            let pt = RefPoint::center_of(&l);
            let p = nucleus::find_period(loc.formula, &pt, scale(hd, 0.15), max_iter, cancel, &|_| {}).map_err(|_| "abgebrochen".to_string())?;
            v.push(p);
            let el = t_ring.elapsed().as_secs_f64();
            c.clock.remaining(el / (i + 1) as f64 * (ring.len() - i - 1) as f64 + 2.0 * c.hp_seconds(max_iter / 4, base.frac_bits));
        }
        v
    } else {
        pool().install(|| {
            ring.par_iter()
                .map(|off| {
                    let r = pref.ball_period(np::fe(*off), scale(hd, 0.15), max_iter, cancel).ok().flatten();
                    let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let el = t_ring.elapsed().as_secs_f64();
                    let hp = 2.0 * c.hp_seconds(p_here.unwrap_or(1000) as u64, base.frac_bits);
                    c.clock.remaining(el / k as f64 * (ring.len() as f64 - k as f64) / 4.0 + hp);
                    r
                })
                .collect()
        })
    };
    if c.cancelled() {
        return Err("abgebrochen".into());
    }
    let mut cands: Vec<(u32, CFexp)> = Vec::new();
    for (p, off) in periods.iter().zip(&ring) {
        if let Some(p) = *p
            && p_here.is_none_or(|q| p > q && p % q != 0)
            && !cands.iter().any(|(q, _)| *q == p)
        {
            cands.push((p, *off));
        }
    }
    cands.sort_by_key(|(p, _)| *p);
    cands.truncate(4);
    if !cands.is_empty() && !pref.escaped_early() {
        // Newton per Perturbation für alle Kandidaten parallel, dann Hochpräzision nur für den
        // kleinsten tieferen (wie V1: kleinste Periode zuerst)
        rep.phase(trf!("{} kleinere Minibrots annähern", cands.len()));
        let opts = PertNewtonOptions { max_dist_log2: Some(near), ..Default::default() };
        let t = Instant::now();
        let hp = 2.0 * c.hp_seconds(cands[0].0 as u64, base.frac_bits);
        let res: Vec<Result<PertNucleus, NucleusError>> = pool().install(|| {
            cands
                .par_iter()
                .map(|(p, off)| {
                    pref.newton(np::fe(*off), *p, &opts, cancel, &|k| {
                        let per = if k > 0 { t.elapsed().as_secs_f64() / k as f64 } else { *p as f64 * 30e-9 };
                        c.clock.remaining((12.0 - k as f64).max(2.0) * per + hp);
                    })
                })
                .collect()
        });
        if c.cancelled() {
            return Err("abgebrochen".into());
        }
        for ((_, off), r) in cands.iter().zip(res) {
            match r {
                Ok(pn) if c.check_dist(&pn, *off, near).is_ok() && c.deeper_size(pn.size_log2) => {
                    match c.finish(&pref, *off, &pn, near, 0.0) {
                        Ok(t) if c.deeper(&t) => return Ok(t),
                        Ok(_) => {}
                        Err(e) if e.stop => return Err(stopped(e)),
                        Err(e) => last_err = e.msg,
                    }
                }
                Ok(pn) if c.check_dist(&pn, *off, near).is_err() => {
                    last_err = trf!("Kern der Periode {} liegt zu weit weg.", pn.period)
                }
                Ok(_) => {}
                Err(NucleusError::Cancelled) => return Err("abgebrochen".into()),
                Err(e) => last_err = trf!("Newton fand keinen Kern: {}", format!("{e:?}")),
            }
        }
    } else if !cands.is_empty() {
        // kurzer Bezug: je Kandidat ein eigener Hochpräzisionsorbit
        for (p, off) in &cands {
            let mut l = base.clone();
            l.add_offset(*off);
            let pt = RefPoint::center_of(&l);
            let local = c.reference(&pt, Stop::Ball(scale(hd, 0.15)), max_iter, Some(scale(hd, 4.0))).map_err(stopped)?;
            match c.locate(&local, zero, *p, near) {
                Ok(t) if c.deeper(&t) => return Ok(t),
                Ok(_) => {}
                Err(e) if e.stop => return Err(stopped(e)),
                Err(e) => last_err = e.msg,
            }
        }
    }
    // 3) Rückfall: das Minibrot der Mitte (schon da, nicht tiefer)
    if let Some(t) = center_done {
        return Ok(t);
    }
    match center_pn {
        Some(pn) => c.finish(&pref, zero, &pn, near, 0.0).map_err(stopped),
        None => Err(last_err),
    }
}

// ------------------------------------------------------------------------------------------------
// Übergabe der Referenz an die Ansicht am Ziel (P5-1)

/// Letzte Hochpräzisionsauswertung einer Kernsuche: ein fertiger Orbit am (oder sehr nahe am) Kern.
struct Handover {
    at: Instant,
    r: Reference,
}

static HANDOVER: std::sync::Mutex<Option<Handover>> = std::sync::Mutex::new(None);
/// So lange bleibt eine Übergabe liegen (die Zielwahl kann dauern).
const HANDOVER_TTL: Duration = Duration::from_secs(600);
/// Längere Orbits werden nicht aufbewahrt (Speicher, wie `reference::DEFAULT_MAX_ORBIT_LEN`).
const HANDOVER_MAX_LEN: usize = 1 << 25;

/// Legt die Referenz der letzten Kernsuche ab (ersetzt eine ältere). `target`: Ort des Minibrots
/// (für `ref_offset`).
fn offer_reference(mut r: Reference, target: &Location) {
    if r.orbit.z.len() > HANDOVER_MAX_LEN {
        return;
    }
    let off = r.point.offset_from(target);
    if let Some(o) = Arc::get_mut(&mut r.orbit) {
        o.ref_offset = off;
    }
    if let Ok(mut g) = HANDOVER.lock() {
        *g = Some(Handover { at: Instant::now(), r });
    }
}

/// **Haken für `refs.rs`** (Absprache in `docs/messungen/p4-welle-c-absprachen.md`, Abschnitt P5-1):
/// die Referenz der letzten Kernsuche, falls sie für dieses Bild taugt (`reference::check_reuse`,
/// `frame` mit dem Arbeitsort). Sie ist der Orbit der letzten Hochpräzisionsauswertung (Ball-Stopp
/// mit `ball_quotient_log2`, oder Kern-Orbit `RefKind::Nucleus`), spart am Ziel die Referenz der
/// Ansicht. Ältere als 10 Minuten verfallen.
// Eingebunden in `refs::compute` (Zweig `RefGoal::Auto`, P5 Welle 2).
pub(crate) fn handover_for(frame: &FrameSpec) -> Option<Reference> {
    let mut g = HANDOVER.lock().ok()?;
    if g.as_ref().is_some_and(|h| h.at.elapsed() > HANDOVER_TTL) {
        *g = None;
    }
    let h = g.as_ref()?;
    reference::check_reuse(&h.r, frame).is_ok().then(|| h.r.clone())
}

// ------------------------------------------------------------------------------------------------
// „Struktur suchen“ und „Ziel berechnen“

pub(crate) fn spawn_structures(location: Location, width: u32, height: u32) -> NavHandle {
    let (tx, rx) = unbounded();
    let cancel = Arc::new(AtomicBool::new(false));
    spawn_thread(
        "fz-struktur",
        true,
        cancel.clone(),
        tx,
        move |cancel, tx| {
            if let Some(e) = unsupported(&location) {
                return NavEvent::Failed(e);
            }
            let max_iter = location.max_iter.saturating_mul(2).clamp(5_000, 4_000_000);
            let opts = FinderOptions { max_iter, ..Default::default() };
            let rep: &dyn Report = tx;
            let res = structure::find_features(
                location.formula,
                &location,
                width,
                height,
                &opts,
                cancel,
                &|x| rep.progress(x),
                &|s| rep.phase(s.to_string()),
                &mut |f| {
                    let _ = tx.send(NavEvent::Feature(Box::new(f.clone())));
                },
            );
            match res {
                Ok(_) => NavEvent::Done,
                Err(_) => NavEvent::Cancelled,
            }
        },
        || NavEvent::Failed(tr("interner Fehler").into()),
    );
    NavHandle { events: rx, cancel }
}

pub(crate) fn spawn_target(location: Location, width: u32, height: u32, req: TargetRequest) -> NavHandle {
    let (tx, rx) = unbounded();
    let cancel = Arc::new(AtomicBool::new(false));
    spawn_thread(
        "fz-ziel",
        false,
        cancel.clone(),
        tx,
        move |cancel, tx| {
            let res = target(&location, width.max(1), height.max(1), &req, cancel, tx);
            match res {
                Ok(ev) => ev,
                Err(_) if cancel.load(Ordering::Relaxed) => NavEvent::Cancelled,
                Err(e) => NavEvent::Failed(e),
            }
        },
        || NavEvent::Failed(tr("interner Fehler").into()),
    );
    NavHandle { events: rx, cancel }
}

fn target(
    loc: &Location,
    w: u32,
    h: u32,
    req: &TargetRequest,
    cancel: &AtomicBool,
    tx: &Sender<NavEvent>,
) -> Result<NavEvent, String> {
    if let Some(e) = unsupported(loc) {
        return Err(e);
    }
    let f = loc.formula;
    let rep: &dyn Report = tx;
    let base = precise_base(loc, h);
    let hd = FrameSpec::new(loc, w, h).half_diagonal();
    let max_iter = loc.max_iter.saturating_mul(4).clamp(10_000, 20_000_000);
    let c = Ctx::new(loc, h, hd, cancel, rep);
    let point_at = |x: f64, y: f64| {
        let mut l = base.clone();
        l.add_offset(base.pixel_offset(x - 0.5, y - 0.5, w, h));
        RefPoint::center_of(&l)
    };
    let zero = CFexp::ZERO;
    match req {
        TargetRequest::MinibrotAt { x, y, radius_frac } => {
            // Ball-Periode um den Klickpunkt mit kleinem Radius (Anteil der Bildhöhe), dann der Kern.
            // Liegt er zu weit weg, mit doppeltem Radius erneut (höchstens dreimal). Ein
            // Hochpräzisionsorbit am Klickpunkt reicht für alle Runden: Die Ball-Periode mit größerem
            // Radius feuert früher und steht im gespeicherten Orbit.
            let at = point_at(*x, *y);
            let sp = loc.spacing(h);
            let r = Fexp::new(sp.m * radius_frac.max(0.005) * h as f64, sp.e);
            let mut last = String::from(tr("Hier ist keine Form mit Minibrot zu finden. Klicke näher an eine Verzierung."));
            rep.phase(tr("Mitte der Form suchen").into());
            let pref = c.reference(&at, Stop::Ball(r), max_iter, Some(scale(r, 16.0))).map_err(|e| e.msg)?;
            let mut tried: Vec<(u32, Option<PertNucleus>)> = Vec::new();
            for round in 0..3 {
                let rr = scale(r, (1u32 << round) as f64);
                let p = if round == 0 {
                    pref.reference().ball_period
                } else {
                    pref.ball_period(np::fe(zero), rr, max_iter, cancel).map_err(|_| "abgebrochen".to_string())?
                };
                let Some(p) = p else { continue };
                let max_dist = rr.log2_abs() + 1.5;
                let pn = match tried.iter().find(|(q, _)| *q == p) {
                    Some((_, pn)) => *pn,
                    None => {
                        let pn = match c.approach(&pref, zero, p, scale(r, 4.0).log2_abs() + 1.5, 0.0) {
                            Ok(pn) => Some(pn),
                            Err(e) if e.stop => return Err(e.msg),
                            Err(e) => {
                                last = e.msg;
                                None
                            }
                        };
                        tried.push((p, pn));
                        pn
                    }
                };
                let Some(pn) = pn else { continue };
                if let Err(e) = c.check_dist(&pn, zero, max_dist) {
                    last = e.msg;
                    continue;
                }
                match c.finish(&pref, zero, &pn, max_dist, 0.0) {
                    Ok(t) => return Ok(NavEvent::Minibrot(Box::new(t))),
                    Err(e) if e.stop => return Err(e.msg),
                    Err(e) => {
                        last = e.msg;
                        // derselbe Kern scheitert in jeder Runde gleich
                        if let Some(x) = tried.iter_mut().find(|(q, _)| *q == p) {
                            x.1 = None;
                        }
                    }
                }
            }
            Err(last)
        }
        TargetRequest::SpiralAt { x, y } => {
            rep.phase(tr("Spiralzentrum suchen").into());
            let at = point_at(*x, *y);
            // Reserve von 2^200 für den Spiralflug (Newton im Festkomma, mehr Bits kosten wenig)
            let bits = base.frac_bits.max(bits_for_zoom(loc.zoom_log2 + structure::SPIRAL_ZOOM_STEP_LOG2 + 200.0, h) + 40);
            let radius = hd.log2_abs() + 0.5;
            let m = structure::spiral_near(f, &at, radius, 24, max_iter, bits, cancel, &|x| rep.progress(x))
                .map_err(|_| "abgebrochen".to_string())?
                .ok_or_else(|| tr("Hier ist kein Spiralzentrum zu finden. Versuche es an einer anderen Stelle.").to_string())?;
            let zoom = loc.zoom_log2 + structure::SPIRAL_ZOOM_STEP_LOG2;
            let mut l = structure::spiral_location(loc, &m.point, zoom, h);
            l.max_iter = loc.max_iter;
            Ok(NavEvent::Spiral(Box::new(SpiralTarget {
                location: l,
                point: m.point.clone(),
                preperiod: m.preperiod,
                period: m.period,
                spiral: m.spiral(),
            })))
        }
        TargetRequest::Nucleus { point, period } => {
            // Bekannter Kern (z. B. Live-Hinweis): Orbit über genau eine Periode am Punkt, dann wie oben
            rep.phase(trf!("Kern der Periode {} berechnen", structure::thousands(*period)));
            let pref = c.reference(point, Stop::Exact(*period), *period as u64, None).map_err(|e| e.msg)?;
            let t = c.locate(&pref, zero, *period, f64::INFINITY).map_err(|e| e.msg)?;
            Ok(NavEvent::Minibrot(Box::new(t)))
        }
        TargetRequest::MinibrotsAt { points, radius_frac, max_results } => {
            let offs: Vec<CFexp> = points.iter().map(|&(x, y)| base.pixel_offset(x - 0.5, y - 0.5, w, h)).collect();
            many_minibrots(&c, &base, &offs, *radius_frac, (*max_results).max(1) as usize, max_iter, tx)?;
            Ok(NavEvent::Done)
        }
    }
}

/// „Mehrere Minibrots“ ([`TargetRequest::MinibrotsAt`]): ein Hochpräzisionsorbit an der Mitte als
/// Bezug, Ball-Periode und Newton je Punkt per Perturbation (parallel), Hochpräzision je
/// verschiedenem Kern; jeder Fund sofort als Ereignis. Doppelte Perioden zählen einmal (symmetrische
/// Formen liefern an symmetrischen Punkten gleich gute Kerne).
fn many_minibrots(
    c: &Ctx<'_>,
    base: &Location,
    offs: &[CFexp],
    radius_frac: f64,
    max_results: usize,
    max_iter: u64,
    tx: &Sender<NavEvent>,
) -> Result<(), String> {
    let (loc, h, hd, cancel) = (c.loc, c.h, c.hd, c.cancel);
    let sp = loc.spacing(h);
    let r = Fexp::new(sp.m * radius_frac.clamp(0.005, 0.5) * h as f64, sp.e);
    let max_dist = scale(r, 2.0).log2_abs() + 1.5;
    let zero = CFexp::ZERO;
    c.rep.phase(tr("Minibrots in der Form suchen").into());
    let center = RefPoint::center_of(base);
    let pref = c.reference(&center, Stop::Ball(scale(hd, 0.5)), max_iter, Some(scale(hd, 4.0))).map_err(|e| e.msg)?;
    // Perioden je Punkt (bei kurzem Bezug je Punkt ein eigener Hochpräzisionsorbit, wie V1)
    let t0 = Instant::now();
    let done = AtomicU32::new(0);
    let periods: Vec<Option<u32>> = if pref.escaped_early() {
        let mut v = Vec::with_capacity(offs.len());
        for off in offs {
            if c.cancelled() {
                return Err("abgebrochen".into());
            }
            let mut l = base.clone();
            l.add_offset(*off);
            let pt = RefPoint::center_of(&l);
            v.push(nucleus::find_period(loc.formula, &pt, r, max_iter, cancel, &|_| {}).map_err(|_| "abgebrochen".to_string())?);
        }
        v
    } else {
        pool().install(|| {
            offs.par_iter()
                .map(|off| {
                    let p = pref.ball_period(np::fe(*off), r, max_iter, cancel).ok().flatten();
                    let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                    let el = t0.elapsed().as_secs_f64();
                    c.clock.remaining(el / k as f64 * (offs.len() as f64 - k as f64) / 4.0 + 1.0);
                    p
                })
                .collect()
        })
    };
    if c.cancelled() {
        return Err("abgebrochen".into());
    }
    let mut cands: Vec<(u32, CFexp)> = Vec::new();
    for (p, off) in periods.iter().zip(offs) {
        if let Some(p) = *p
            && p >= 2
            && !cands.iter().any(|(q, _)| *q == p)
        {
            cands.push((p, *off));
        }
    }
    cands.sort_by_key(|(p, _)| *p);
    cands.truncate(2 * max_results);
    if cands.is_empty() {
        return Err(tr("Hier sind keine Minibrots zu finden.").into());
    }
    c.rep.phase(trf!("{} Minibrots annähern", cands.len()));
    // Newton per Perturbation (parallel), bei kurzem Bezug je Kandidat eigener Orbit
    let approached: Vec<Option<PertNucleus>> = if pref.escaped_early() {
        cands.iter().map(|_| None).collect()
    } else {
        let opts = PertNewtonOptions { max_dist_log2: Some(max_dist + 2.0), ..Default::default() };
        pool().install(|| {
            cands
                .par_iter()
                .map(|(p, off)| pref.newton(np::fe(*off), *p, &opts, cancel, &|_| {}).ok())
                .collect()
        })
    };
    if c.cancelled() {
        return Err("abgebrochen".into());
    }
    let mut found: Vec<MinibrotTarget> = Vec::new();
    let n = cands.len();
    for (i, ((p, off), pn)) in cands.iter().zip(approached).enumerate() {
        if found.len() >= max_results {
            break;
        }
        if c.cancelled() {
            return Err("abgebrochen".into());
        }
        c.rep.phase(trf!("Minibrot {} von {} genau berechnen (Periode {})", i + 1, n, structure::thousands(*p)));
        let res = match pn {
            Some(pn) => c.check_dist(&pn, *off, max_dist).and_then(|_| c.finish(&pref, *off, &pn, max_dist, 0.0)),
            None if pref.escaped_early() => {
                let mut l = base.clone();
                l.add_offset(*off);
                let pt = RefPoint::center_of(&l);
                c.reference(&pt, Stop::Ball(r), max_iter, Some(scale(r, 16.0))).and_then(|local| c.locate(&local, zero, *p, max_dist))
            }
            None => continue,
        };
        match res {
            Ok(t) => {
                let dup = found.iter().any(|f| f.period == t.period && dist_log2(&f.nucleus, &t.nucleus) < t.size_log2 + 2.0);
                if !dup {
                    let _ = tx.send(NavEvent::Minibrot(Box::new(t.clone())));
                    found.push(t);
                }
            }
            Err(e) if e.stop => return Err(e.msg),
            Err(_) => {}
        }
        c.clock.send((i + 1) as f32 / n as f32);
    }
    if found.is_empty() {
        return Err(tr("Hier sind keine Minibrots zu finden.").into());
    }
    Ok(())
}

/// Live-Hinweis aus der Referenz einer Ansicht: Minibrot-Kern (mit Größe) oder nur die Ball-Periode.
/// Nur für Mandelbrot und Multibrot in der Parameterebene.
pub(crate) fn finding_of(req: &crate::ViewRequest, view_generation: u64, r: &Reference) -> Option<ViewFinding> {
    let loc = &req.location;
    if !fz_core::hp::is_power_formula(loc.formula) || loc.julia.is_some() || r.formula != loc.formula {
        return None;
    }
    match r.kind {
        RefKind::Nucleus { period, size } => Some(ViewFinding {
            view_generation,
            period,
            nucleus: Some(r.point.clone()),
            size_log2: Some(size.log2_abs()),
        }),
        _ => r.ball_period.map(|period| ViewFinding { view_generation, period, nucleus: None, size_log2: None }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minibrot_targets_follow_the_halving_rule() {
        // p39-Insel aus einer Ansicht mit halber Höhe s^0,5: Formstufe 1 bei s^0,75
        let loc = Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.7436423", "0.1318265", 10.4).unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, _rx) = unbounded::<NavEvent>();
        let h = target(&loc, 426, 240, &TargetRequest::MinibrotAt { x: 213.0, y: 120.0, radius_frac: 0.05 }, &cancel, &tx)
            .unwrap();
        let NavEvent::Minibrot(t) = h else { panic!("kein Minibrot") };
        assert_eq!(t.period, 39);
        let kinds: Vec<TargetKind> = t.targets.iter().map(|x| x.kind).collect();
        assert_eq!(kinds.first(), Some(&TargetKind::JuliaForm));
        assert_eq!(kinds.last(), Some(&TargetKind::Minibrot));
        let s1 = t.targets.iter().find(|x| x.kind == TargetKind::Shape(1)).unwrap();
        assert_eq!(s1.symmetry, 2);
        let z_s = nav::zoom_log2_for_half_height(t.size.log2);
        let want = loc.zoom_log2 + 0.5 * (z_s - loc.zoom_log2);
        assert!((s1.location.zoom_log2 - want).abs() < 1e-9);
        // Spirale nahe der Mitte
        let ev = target(&loc, 426, 240, &TargetRequest::SpiralAt { x: 213.0, y: 120.0 }, &cancel, &tx).unwrap();
        assert!(matches!(ev, NavEvent::Spiral(_)));
    }

    #[test]
    fn live_hint_comes_from_the_view_reference() {
        // Die automatische Referenzwahl findet den Kern der p39-Insel; der Live-Hinweis übernimmt ihn.
        let mut loc = Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.7436423016578859", "0.1318265198125947", 16.0)
            .unwrap();
        loc.max_iter = 5000;
        let cancel = AtomicBool::new(false);
        let frame = FrameSpec::new(&loc, 426, 240);
        let r = fz_core::reference::auto_reference(&frame, &Default::default(), &cancel, &|_| {}).unwrap();
        let req = crate::ViewRequest { location: loc.clone(), width: 426, height: 240 };
        let f = finding_of(&req, 7, &r).expect("Fund");
        assert_eq!((f.view_generation, f.period), (7, 39));
        assert!(f.nucleus.is_some() && f.size_log2.is_some_and(|s| (s + 18.82).abs() < 0.1));
        // Julia-Modus und andere Formeln: kein Hinweis
        let mut j = req.clone();
        j.location.julia = Some((-0.8, 0.156));
        assert!(finding_of(&j, 7, &r).is_none());
    }

    /// Kernsuche per Perturbation (P5-1) findet denselben Kern wie der Hochpräzisions-Newton (V1),
    /// meldet steigenden Fortschritt, und die letzte Auswertung taugt als Referenz am Ziel.
    #[test]
    fn search_matches_v1_and_hands_over_the_reference() {
        // 1e-36 neben dem Kern der Periode 5060 (Größe 1,1e-41), Zoom 1e35 (wie der Engine-Test)
        let loc = Location::from_decimal(
            fz_core::FormulaId::Mandelbrot,
            "-0.74364388703715077917733712764865123365606512961",
            "0.13182590420532975019885386611159802085296335374",
            35.0 * 10f64.log2(),
        )
        .unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, rx) = unbounded::<MinibrotEvent>();
        let t = search(&loc, 1280, 720, &cancel, &tx).unwrap();
        assert!(t.location.zoom_log2 > loc.zoom_log2 + 1.0);
        // gleicher Kern wie V1 (Newton in voller Präzision mit Verfeinerung für den Zoom)
        let opts = nucleus::NewtonOptions { refine_for_zoom: true, budget_seconds: f64::INFINITY, ..Default::default() };
        let old = nucleus::newton_nucleus(loc.formula, &t.nucleus, t.period, &opts, &cancel, &|_| {}).unwrap();
        assert!(dist_log2(&old.point, &t.nucleus) < t.size_log2 - 40.0);
        assert!((old.size.log2_abs() - t.size_log2).abs() < 1e-6);
        // Fortschritt steigt, Phasen kommen
        let evs: Vec<MinibrotEvent> = rx.try_iter().collect();
        let prog: Vec<f32> = evs.iter().filter_map(|e| if let MinibrotEvent::Progress(x) = e { Some(*x) } else { None }).collect();
        assert!(prog.windows(2).all(|w| w[1] >= w[0]), "{prog:?}");
        assert!(evs.iter().any(|e| matches!(e, MinibrotEvent::Phase(s) if s.contains("genau berechnen"))));
        // Übergabe: taugt für das Bild am Ziel
        let frame = FrameSpec::new(&t.location, 1280, 720);
        let r = handover_for(&frame).expect("Referenz am Ziel");
        assert_eq!(r.ball_period, Some(t.period));
        assert!(reference::check_reuse(&r, &frame).is_ok());
    }

    /// Messung (P5-1): Gesamtzeit, Phasen und Treffsicherheit der Restzeit von „Zum nächsten
    /// Minibrot“ an einem Ort aus Umgebungsvariablen (`FZ_RE`, `FZ_IM`, `FZ_ZOOM_LOG2`,
    /// `FZ_MAXITER`; 1280 × 720):
    /// `cargo test -p fz-engine --release --lib -- --ignored --nocapture measure_search`.
    #[test]
    #[ignore]
    fn measure_search() {
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} fehlt"));
        let mut loc = Location::from_decimal(fz_core::FormulaId::Mandelbrot, &var("FZ_RE"), &var("FZ_IM"), var("FZ_ZOOM_LOG2").parse().unwrap())
            .unwrap();
        loc.max_iter = var("FZ_MAXITER").parse().unwrap();
        // FZ_SHIFT=a,b: Mitte um (a, b) halbe Diagonalen verschieben
        if let Ok(s) = std::env::var("FZ_SHIFT") {
            let (a, b) = s.split_once(',').map(|(a, b)| (a.parse::<f64>().unwrap(), b.parse::<f64>().unwrap())).unwrap();
            let hd = FrameSpec::new(&loc, 1280, 720).half_diagonal();
            loc.ensure_precision(720);
            loc.add_offset(CFexp::new(a * hd.m, b * hd.m, hd.e));
        }
        let cancel = AtomicBool::new(false);
        let (tx, rx) = unbounded::<MinibrotEvent>();
        let t0 = Instant::now();
        let res = std::thread::scope(|s| {
            let h = s.spawn(|| search(&loc, 1280, 720, &cancel, &tx));
            let mut log: Vec<(f64, MinibrotEvent)> = Vec::new();
            // FZ_CANCEL_AFTER=<s>: nach so vielen Sekunden abbrechen und die Zeit bis zum Ende messen
            let cancel_after: Option<f64> = std::env::var("FZ_CANCEL_AFTER").ok().and_then(|s| s.parse().ok());
            let mut cancelled_at = None;
            while !h.is_finished() || !rx.is_empty() {
                if let Ok(ev) = rx.recv_timeout(Duration::from_millis(5)) {
                    log.push((t0.elapsed().as_secs_f64(), ev));
                }
                if cancelled_at.is_none() && cancel_after.is_some_and(|c| t0.elapsed().as_secs_f64() >= c) {
                    cancel.store(true, Ordering::Relaxed);
                    cancelled_at = Some(Instant::now());
                }
            }
            if let Some(c) = cancelled_at {
                eprintln!("abgebrochen: Ende {:.0} ms nach dem Abbruch", c.elapsed().as_secs_f64() * 1e3);
            }
            (h.join().unwrap(), log)
        });
        let total = t0.elapsed().as_secs_f64();
        let (t, log) = res;
        if std::env::var("FZ_CANCEL_AFTER").is_ok() {
            assert!(t.is_err(), "nicht abgebrochen");
            return;
        }
        let t = t.expect("Minibrot");
        eprintln!("Periode {}, Größe 2^{:.1}, Ziel-Zoom 2^{:.1}, gesamt {total:.2} s", t.period, t.size_log2, t.location.zoom_log2);
        // Restzeit wie die Oberfläche (ab 3 %): t·(1 − x)/x gegen die wirkliche Restzeit
        let mut last_print = -1.0;
        let mut worst: f64 = 0.0;
        for (at, ev) in &log {
            match ev {
                MinibrotEvent::Phase(s) => eprintln!("{at:7.2} s  Phase: {s}"),
                MinibrotEvent::Progress(x) if *x > 0.03 => {
                    let eta = at * (1.0 - *x as f64) / *x as f64;
                    let real = total - at;
                    if real > 0.5 {
                        worst = worst.max((eta / real).ln().abs());
                    }
                    if *at - last_print >= 0.5 {
                        last_print = *at;
                        eprintln!("{at:7.2} s  {:4.1} %  Restzeit {eta:6.2} s, wirklich {real:6.2} s", x * 100.0);
                    }
                }
                _ => {}
            }
        }
        eprintln!("größte Abweichung der Restzeit (Rest > 0,5 s): Faktor {:.2}", worst.exp());
    }

    /// „Mehrere Minibrots“ (Welle 2, „Symmetrie aufbauen“): Punkte auf einem Ring um die p39-Insel
    /// liefern verschiedene Kerne, jeder mit Formstufe 1 tiefer als die Ansicht.
    #[test]
    fn many_minibrots_on_a_ring() {
        let loc = Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.7436423", "0.1318265", 10.4).unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, rx) = unbounded::<NavEvent>();
        let pts: Vec<(f64, f64)> = (0..12)
            .map(|k| {
                let a = k as f64 * std::f64::consts::PI / 6.0;
                let r = if k % 2 == 0 { 40.0 } else { 70.0 };
                (213.0 + r * a.cos(), 120.0 - r * a.sin())
            })
            .collect();
        let req = TargetRequest::MinibrotsAt { points: pts, radius_frac: 0.05, max_results: 4 };
        let ev = target(&loc, 426, 240, &req, &cancel, &tx).unwrap();
        assert!(matches!(ev, NavEvent::Done));
        let found: Vec<MinibrotTarget> =
            rx.try_iter().filter_map(|e| if let NavEvent::Minibrot(t) = e { Some(*t) } else { None }).collect();
        assert!(!found.is_empty() && found.len() <= 4, "{}", found.len());
        for (i, a) in found.iter().enumerate() {
            assert!(a.targets.iter().any(|t| t.kind == TargetKind::Shape(1) && t.location.zoom_log2 > loc.zoom_log2));
            for b in &found[i + 1..] {
                assert!(a.period != b.period || dist_log2(&a.nucleus, &b.nucleus) > a.size_log2 + 2.0);
            }
        }
    }

    /// „Ziele zu einem bekannten Kern“: der Orbit am Kern ist die einzige Hochpräzisionsrechnung.
    #[test]
    fn known_nucleus_needs_one_orbit() {
        let loc = Location::from_decimal(fz_core::FormulaId::Mandelbrot, "-0.7436423", "0.1318265", 10.4).unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, _rx) = unbounded::<NavEvent>();
        let ev = target(&loc, 426, 240, &TargetRequest::MinibrotAt { x: 213.0, y: 120.0, radius_frac: 0.05 }, &cancel, &tx)
            .unwrap();
        let NavEvent::Minibrot(t) = ev else { panic!() };
        let ev = target(&loc, 426, 240, &TargetRequest::Nucleus { point: t.nucleus.clone(), period: t.period }, &cancel, &tx)
            .unwrap();
        let NavEvent::Minibrot(t2) = ev else { panic!() };
        assert_eq!(t2.period, 39);
        assert!(dist_log2(&t2.nucleus, &t.nucleus) < t.size_log2 - 40.0);
        assert!((t2.size_log2 - t.size_log2).abs() < 1e-9);
    }
}
