//! Übersetzen der GPU-Kernel im Hintergrund (eigener Thread).
//!
//! Unter DX12 (FXC) dauert ein Kernel 0,3–3,6 s, unter Vulkan 30–170 ms
//! (`docs/messungen/gpu-kern.md`, Abschnitt 5). Der Engine-Thread übersetzt deshalb **nie** selbst:
//! Er fragt mit [`Compiler::request`] nach einem Kernel. Ist er noch nicht fertig, rückt er an den
//! Anfang der Warteschlange, und die Engine rechnet so lange auf der CPU (Ansicht, Vorschaubilder)
//! oder wartet (Export). Ist der Kernel fertig, meldet der Thread das über `notify`.
//!
//! Startreihenfolge: Der Thread wartet bis zu 400 ms auf die erste Anfrage (die Formel der ersten
//! Ansicht), danach übersetzt er die wahrscheinlich gebrauchten Kernel aller Formeln
//! ([`default_keys`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use fz_core::{ComputePath, FormulaId};
use fz_gpu::{GpuRenderer, KernelKey, NumType};
use parking_lot::{Condvar, Mutex};

/// Zustand eines Kernels.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum KState {
    Ready,
    Pending,
    Failed(String),
}

#[derive(Default)]
struct Inner {
    queue: VecDeque<KernelKey>,
    ready: HashSet<KernelKey>,
    failed: HashMap<KernelKey, String>,
    busy: Option<KernelKey>,
    started: bool,
    stop: bool,
}

pub(crate) struct Compiler {
    inner: Mutex<Inner>,
    cv: Condvar,
    /// Der Übersetzungs-Thread (für [`Compiler::stop_and_wait`]).
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Compiler {
    /// Startet den Übersetzungs-Thread. `notify` wird nach jedem fertigen (oder gescheiterten)
    /// Kernel aufgerufen.
    pub fn start(r: GpuRenderer, notify: impl Fn(KernelKey) + Send + 'static) -> Arc<Compiler> {
        let c = Arc::new(Compiler {
            inner: Mutex::new(Inner::default()),
            cv: Condvar::new(),
            thread: Mutex::new(None),
        });
        let c2 = c.clone();
        let spawned = std::thread::Builder::new()
            .name("fz-shader".into())
            .spawn(move || c2.run(r, notify));
        match spawned {
            Ok(h) => *c.thread.lock() = Some(h),
            Err(e) => log::error!("Shader-Thread: {e}"),
        }
        c
    }

    fn run(&self, r: GpuRenderer, notify: impl Fn(KernelKey)) {
        let deadline = Instant::now() + Duration::from_millis(400);
        loop {
            let key = {
                let mut g = self.inner.lock();
                loop {
                    if g.stop {
                        return;
                    }
                    if let Some(k) = g.queue.pop_front() {
                        if g.ready.contains(&k) || g.failed.contains_key(&k) {
                            continue;
                        }
                        g.busy = Some(k);
                        break k;
                    }
                    let now = Instant::now();
                    if !g.started && now >= deadline {
                        g.started = true;
                        let keys = default_keys();
                        g.queue.extend(keys);
                        continue;
                    }
                    if g.started {
                        self.cv.wait(&mut g);
                    } else {
                        let _ = self.cv.wait_for(&mut g, deadline - now);
                    }
                }
            };
            if r.is_lost() {
                let mut g = self.inner.lock();
                g.busy = None;
                g.failed.insert(key, fz_i18n::tr("GPU verloren").into());
                g.stop = true;
                drop(g);
                self.cv.notify_all();
                notify(key);
                return;
            }
            let t0 = Instant::now();
            let res = r.precompile(&[key]);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            {
                let mut g = self.inner.lock();
                g.busy = None;
                match res {
                    Ok(()) => {
                        log::debug!("Kernel {} übersetzt ({ms:.0} ms)", key.label());
                        g.ready.insert(key);
                    }
                    Err(e) => {
                        log::warn!("Kernel {}: {e}", key.label());
                        g.failed.insert(key, e.to_string());
                    }
                }
            }
            self.cv.notify_all();
            notify(key);
        }
    }

    /// Ist der Kernel fertig? Sonst wird er an den Anfang der Warteschlange gestellt.
    pub fn request(&self, key: KernelKey) -> KState {
        self.request_many(&[key]);
        self.state(key)
    }

    /// Zustand ohne Anfrage.
    pub fn state(&self, key: KernelKey) -> KState {
        let g = self.inner.lock();
        if g.ready.contains(&key) {
            KState::Ready
        } else if let Some(e) = g.failed.get(&key) {
            KState::Failed(e.clone())
        } else {
            KState::Pending
        }
    }

    /// Stellt Kernel (in dieser Reihenfolge) an den Anfang der Warteschlange.
    pub fn request_many(&self, keys: &[KernelKey]) {
        let mut g = self.inner.lock();
        let mut any = false;
        for &k in keys.iter().rev() {
            if g.ready.contains(&k) || g.failed.contains_key(&k) || g.busy == Some(k) {
                continue;
            }
            g.queue.retain(|q| *q != k);
            g.queue.push_front(k);
            any = true;
        }
        drop(g);
        if any {
            self.cv.notify_all();
        }
    }

    /// Wartet, bis alle Kernel fertig (oder gescheitert) sind. `false` bei Zeitüberschreitung.
    pub fn wait_ready(&self, keys: &[KernelKey], timeout: Duration) -> bool {
        self.request_many(keys);
        let end = Instant::now() + timeout;
        let mut g = self.inner.lock();
        loop {
            if keys
                .iter()
                .all(|k| g.ready.contains(k) || g.failed.contains_key(k))
            {
                return true;
            }
            if g.stop {
                return false;
            }
            let now = Instant::now();
            if now >= end {
                return false;
            }
            let _ = self.cv.wait_for(&mut g, end - now);
        }
    }

    pub fn stop(&self) {
        self.inner.lock().stop = true;
        self.cv.notify_all();
    }

    /// Stoppt und wartet höchstens `timeout` auf den Thread. Beim Beenden nötig: Übersetzt er noch,
    /// während eframe das Gerät abbaut, stürzt der Treiber ab (beobachtet als Speicherzugriffsfehler
    /// beim Schließen, etwa jeder vierte Start mit kurzer Laufzeit).
    pub fn stop_and_wait(&self, timeout: Duration) {
        self.stop();
        let Some(h) = self.thread.lock().take() else {
            return;
        };
        let end = Instant::now() + timeout;
        while !h.is_finished() {
            if Instant::now() >= end {
                log::warn!("Shader-Thread übersetzt noch – Beenden ohne Warten");
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = h.join();
    }
}

/// Kernel-Schlüssel des Deep-Wegs (Formel des Rechenwegs, Pixelabbildung; ADR 005).
pub(crate) fn deep_key(plan: &fz_core::DeepPlan, ty: NumType, de: bool) -> KernelKey {
    let map = fz_gpu::GpuMap::of(plan);
    // P4-C1: allgemeiner Deep-Weg (K4/K5) nur in dfexp (fz_gpu `generic.rs`)
    // P4-C2: K7 (transzendent, `deep_trans.wgsl`) ebenso
    let ty = if plan.is_generic() || plan.is_trans() || plan.is_two() || plan.is_c4() { NumType::Dfexp } else { ty };
    KernelKey::Deep {
        formula: plan.formula,
        ty,
        de: de && map == fz_gpu::GpuMap::Param && fz_core::render::supports_de(plan.formula),
        map,
    }
}

/// P5: Kernel-Schlüssel des Deep-Wegs mit Zusatzmerkmalen (Innenerkennung, Stripe), wie
/// `create_job` ihn bildet (ohne Merkmale gleich [`deep_key`]).
pub(crate) fn deep_key_fx(plan: &fz_core::DeepPlan, ty: NumType, de: bool, fx: fz_gpu::DeepFx) -> KernelKey {
    match deep_key(plan, ty, de) {
        KernelKey::Deep { formula, ty, de, map } if fz_core::hp::family(formula).is_some() => KernelKey::deep_fx(formula, ty, de, map, fx),
        k => k,
    }
}

/// Kernel-Schlüssel des Standard-Wegs (wie `create_job` ihn bildet).
pub(crate) fn std_key(loc: &fz_core::Location, de: bool) -> KernelKey {
    let f = loc.formula;
    let julia = loc.julia.is_some() && f.info().julia_capable;
    KernelKey::Standard {
        formula: f,
        julia,
        de: de && fz_core::render::supports_de(f) && !julia,
    }
}

/// Die wahrscheinlich gebrauchten Kernel eines Orts (Leiterstufen des Deep-Wegs, Standard-Weg).
/// Julia-Modus und K3: flach Standard-Weg, tief Deep-Weg mit Abbildung (ADR 005) – beides.
pub(crate) fn keys_for(loc: &fz_core::Location) -> Vec<KernelKey> {
    let f = loc.formula;
    let info = f.info();
    let julia = loc.julia.is_some() && info.julia_capable;
    let mut v = Vec::new();
    // P4-C3: nur Pläne mit GPU-Kernel (Barnsley I/II und Sierpiński rechnen nur auf der CPU)
    if let Some(plan) = fz_core::paramap::deep_capability(loc).filter(fz_gpu::supports_deep_plan) {
        let cf = plan.formula;
        let map = fz_gpu::GpuMap::of(&plan);
        // P4-C2: K7 wie K4/K5 nur dfexp
        let dfexp_only = plan.is_generic() || plan.is_trans() || plan.is_two() || plan.is_c4();
        let mut tys = if dfexp_only { vec![NumType::Dfexp] } else { vec![NumType::F32, NumType::F32r] };
        if cf.info().bla && fz_core::bla::supports_bla(cf) && !dfexp_only {
            tys.push(fz_gpu::BLA_TIER);
        }
        for ty in tys {
            v.push(KernelKey::Deep {
                formula: cf,
                ty,
                de: false,
                map,
            });
            // P5: Innenerkennung (Automatik schaltet sie bei tiefen Ansichten meist ein)
            if fz_core::hp::family(cf).is_some() {
                v.push(KernelKey::DeepFx { formula: cf, ty, de: false, map, fx: fz_gpu::DeepFx { interior: true, stripe: false } });
            }
        }
    }
    if info.path != ComputePath::Deep || julia {
        v.push(KernelKey::Standard {
            formula: f,
            julia,
            de: false,
        });
    }
    v
}

/// Reihenfolge im Hintergrund: was Vorschaubilder und flache Ansichten brauchen zuerst
/// (Standard-Weg der Standard-Formeln, f32 der Deep-Formeln), dann Julia-Modus, dann die tiefen
/// Leiterstufen. Distanzschätzung nur bei Bedarf.
pub(crate) fn default_keys() -> Vec<KernelKey> {
    let mut v = Vec::new();
    for f in FormulaId::all() {
        let info = f.info();
        if info.path == ComputePath::Deep {
            v.push(KernelKey::Deep {
                formula: f,
                ty: NumType::F32,
                de: false,
                map: fz_gpu::GpuMap::Param,
            });
        } else {
            // Standardansicht (Phoenix startet im Julia-Modus)
            v.push(std_key(&fz_core::Location::default_for(f), false));
        }
    }
    for f in FormulaId::all() {
        let info = f.info();
        if info.julia_capable && !info.pixel_is_z0 {
            let k = KernelKey::Standard {
                formula: f,
                julia: true,
                de: false,
            };
            if !v.contains(&k) {
                v.push(k);
            }
        }
    }
    for f in FormulaId::all() {
        let info = f.info();
        if info.path == ComputePath::Deep {
            v.push(KernelKey::Deep {
                formula: f,
                ty: NumType::F32r,
                de: false,
                map: fz_gpu::GpuMap::Param,
            });
            if info.bla && fz_core::bla::supports_bla(f) {
                v.push(KernelKey::Deep {
                    formula: f,
                    ty: fz_gpu::BLA_TIER,
                    de: false,
                    map: fz_gpu::GpuMap::Param,
                });
            }
        }
    }
    // Zuletzt der tiefe Julia-Modus von Mandelbrot sowie Kehrwert und Lambda (ADR 005); die übrigen
    // Julia-Kernel entstehen bei Bedarf (bis dahin rechnet die CPU)
    for map in [fz_gpu::GpuMap::Julia, fz_gpu::GpuMap::Inverse, fz_gpu::GpuMap::Lambda, fz_gpu::GpuMap::LambdaJulia] {
        for ty in [NumType::F32, NumType::F32r, fz_gpu::BLA_TIER] {
            v.push(KernelKey::Deep {
                formula: FormulaId::Mandelbrot,
                ty,
                de: false,
                map,
            });
        }
    }
    // P4-C1: allgemeiner Deep-Weg (Newton, Halley, Nova, Magnet) – je ein dfexp-Kernel je Abbildung,
    // damit die erste tiefe Ansicht nicht auf der CPU beginnt
    for f in FormulaId::all().filter(|f| fz_core::hpstep::supported(*f)) {
        let info = f.info();
        if !info.pixel_is_z0 {
            v.push(KernelKey::Deep { formula: f, ty: NumType::Dfexp, de: false, map: fz_gpu::GpuMap::Param });
        }
        if info.pixel_is_z0 || info.julia_capable {
            v.push(KernelKey::Deep { formula: f, ty: NumType::Dfexp, de: false, map: fz_gpu::GpuMap::Julia });
        }
    }
    v
}
