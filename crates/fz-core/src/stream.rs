//! Präfix-Strom eines Referenzorbits (P5, Entwurf `docs/entwurf/v2-funktionen.md` §8; Herleitung
//! `docs/herleitung/strom.md`).
//!
//! Der Referenz-Thread ([`crate::reference::compute`]) legt den Orbit wie bisher in seinem eigenen
//! `Vec` ab und veröffentlicht zusätzlich alle [`CHUNK`] Werte eine **Kopie des Blocks** in einem
//! [`OrbitStream`]. Ein Verbraucher (die Engine) holt die Blöcke ab, lädt sie auf die GPU und baut
//! die BLA-Tabelle schrittweise ([`crate::bla::IncrementalBla`]). Pixel rechnen damit schon, während
//! der Orbit noch läuft; sie lesen nur `Z_0 … Z_{avail−1}` und parken an der Grenze (bitgleich zur
//! Rechnung nacheinander, weil dieselbe Arithmetik nur auf mehr Submits verteilt wird).
//!
//! - Ein Block ist nach dem Veröffentlichen unveränderlich; `len` wird mit Release geschrieben und
//!   mit Acquire gelesen.
//! - Am Ende ([`OrbitStream::finish`]) folgt der Rest und der Endzustand (Länge, Periode, Flucht,
//!   Zyklus-Schleife). Wird die Referenz danach ersetzt (Newton zum Kern), ist der Strom nicht das
//!   Ergebnis ([`OrbitStream::is_result`]); der Verbraucher verwirft seine Rechnung.
//! - [`OrbitOptions`](crate::reference::OrbitOptions) ist `Copy`; der Strom wird deshalb über eine
//!   Kennung ([`StreamId`]) aus einer kleinen Registratur gefunden.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::types::{CycleLoop, OrbitZ, ReferenceOrbit};

/// Blockgröße des Stroms (Werte).
pub const CHUNK: usize = 1 << 14;

/// Endzustand eines gestreamten Orbits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamEnd {
    /// Zahl der Werte `Z_0 … Z_{len−1}`.
    pub len: usize,
    pub period: Option<u32>,
    pub escaped_at: Option<u32>,
    pub cycle: Option<CycleLoop>,
}

#[derive(Default)]
struct Inner {
    chunks: VecDeque<(usize, Vec<OrbitZ>)>,
    end: Option<StreamEnd>,
    result: Option<Weak<ReferenceOrbit>>,
}

/// Strom eines Referenzorbits (ein Erzeuger, ein Verbraucher).
#[derive(Default)]
pub struct OrbitStream {
    inner: Mutex<Inner>,
    len: AtomicUsize,
}

impl OrbitStream {
    pub fn new() -> Arc<OrbitStream> {
        Arc::new(OrbitStream::default())
    }

    /// Erzeuger: Werte ab Index `start` veröffentlichen (Kopie).
    pub fn publish(&self, start: usize, values: &[OrbitZ]) {
        if values.is_empty() {
            return;
        }
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        g.chunks.push_back((start, values.to_vec()));
        self.len.store(start + values.len(), Ordering::Release);
    }

    /// Erzeuger: Endzustand setzen (nach dem letzten [`publish`](Self::publish)).
    pub fn finish(&self, end: StreamEnd) {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).end = Some(end);
    }

    /// Erzeuger: Der gestreamte Orbit ist das Ergebnis der Referenzrechnung.
    pub fn set_result(&self, orbit: &Arc<ReferenceOrbit>) {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).result = Some(Arc::downgrade(orbit));
    }

    /// Verbraucher: veröffentlichte Werte bisher.
    pub fn len(&self) -> usize {
        self.len.load(Ordering::Acquire)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Verbraucher: alle noch nicht abgeholten Blöcke `(Start, Werte)` in Reihenfolge.
    pub fn take(&self) -> Vec<(usize, Vec<OrbitZ>)> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).chunks.drain(..).collect()
    }

    /// Verbraucher: Endzustand (erst nach dem letzten Block gesetzt).
    pub fn end(&self) -> Option<StreamEnd> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).end
    }

    /// Ist `orbit` der gestreamte Orbit (und nicht eine später gerechnete Ersatzreferenz)?
    pub fn is_result(&self, orbit: &Arc<ReferenceOrbit>) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .result
            .as_ref()
            .and_then(|w| w.upgrade())
            .is_some_and(|o| Arc::ptr_eq(&o, orbit))
    }
}

/// Kennung eines registrierten Stroms (für `OrbitOptions`/`AutoOptions`, die `Copy` sind).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StreamId(u64);

static NEXT: AtomicU64 = AtomicU64::new(1);
static REGISTRY: Mutex<Vec<(u64, Weak<OrbitStream>)>> = Mutex::new(Vec::new());

/// Registriert einen Strom (schwach gehalten: endet der letzte Halter, verschwindet er).
pub fn register(s: &Arc<OrbitStream>) -> StreamId {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut g = REGISTRY.lock().unwrap_or_else(|p| p.into_inner());
    g.retain(|(_, w)| w.strong_count() > 0);
    g.push((id, Arc::downgrade(s)));
    StreamId(id)
}

/// Strom zur Kennung (falls er noch lebt).
pub fn lookup(id: StreamId) -> Option<Arc<OrbitStream>> {
    REGISTRY.lock().unwrap_or_else(|p| p.into_inner()).iter().find(|(k, _)| *k == id.0).and_then(|(_, w)| w.upgrade())
}

/// Erzeuger-Hilfe für den Besucher eines Orbits: veröffentlicht volle Blöcke aus `z`.
pub(crate) struct Publisher {
    s: Arc<OrbitStream>,
    done: usize,
}

impl Publisher {
    pub fn new(id: Option<StreamId>) -> Option<Publisher> {
        id.and_then(lookup).map(|s| Publisher { s, done: 0 })
    }

    /// Nach jedem `push`: einen vollen Block veröffentlichen.
    #[inline]
    pub fn after_push(&mut self, z: &[OrbitZ]) {
        if z.len() >= self.done + CHUNK {
            self.s.publish(self.done, &z[self.done..self.done + CHUNK]);
            self.done += CHUNK;
        }
    }

    /// Ende: Rest veröffentlichen und Endzustand setzen.
    pub fn finish(self, z: &[OrbitZ], end: StreamEnd) -> Arc<OrbitStream> {
        if z.len() > self.done {
            self.s.publish(self.done, &z[self.done..]);
        }
        self.s.finish(end);
        self.s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_take_finish() {
        let s = OrbitStream::new();
        let id = register(&s);
        let mut p = Publisher::new(Some(id)).expect("registriert");
        let mut z = Vec::new();
        for i in 0..(2 * CHUNK + 7) {
            z.push(OrbitZ::from_f64(i as f64, 0.0));
            p.after_push(&z);
        }
        assert_eq!(s.len(), 2 * CHUNK);
        let got = s.take();
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].0, CHUNK);
        let s2 = p.finish(&z, StreamEnd { len: z.len(), period: None, escaped_at: None, cycle: None });
        assert!(Arc::ptr_eq(&s, &s2));
        assert_eq!(s.take()[0].1.len(), 7);
        assert_eq!(s.end().unwrap().len, 2 * CHUNK + 7);
        drop(s2);
        drop(s);
        assert!(lookup(id).is_none());
    }
}
