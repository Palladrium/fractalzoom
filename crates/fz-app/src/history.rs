//! Verlauf (Zurück/Vor) der besuchten Orte.
//!
//! Zusammenhängende Gesten (Mausrad-Folgen, Ziehen) ergeben **einen** Eintrag: Vor einer Änderung ruft
//! die Oberfläche [`History::before_change`] mit dem aktuellen Ort und der Zeit auf; ein Eintrag entsteht
//! nur, wenn seit der letzten Änderung mehr als [`History::GESTURE_GAP`] vergangen ist (oder bei Sprüngen).

use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct History<T> {
    back: Vec<T>,
    forward: Vec<T>,
    capacity: usize,
    last_change: Option<Instant>,
}

impl<T: Clone + PartialEq> History<T> {
    /// Pause, nach der eine neue Änderung als neue Geste zählt.
    pub const GESTURE_GAP: Duration = Duration::from_millis(700);

    pub fn new(capacity: usize) -> Self {
        History { back: Vec::new(), forward: Vec::new(), capacity: capacity.max(1), last_change: None }
    }

    /// Vor einer schrittweisen Änderung (Zoomen, Verschieben). `current` = Ort vor der Änderung.
    pub fn before_change(&mut self, current: &T, now: Instant) {
        let new_gesture = self.last_change.is_none_or(|t| now.saturating_duration_since(t) > Self::GESTURE_GAP);
        if new_gesture {
            self.push(current.clone());
        }
        self.last_change = Some(now);
    }

    /// Vor einem Sprung (Formelwechsel, Lesezeichen, Start): immer ein Eintrag.
    pub fn before_jump(&mut self, current: &T, _now: Instant) {
        self.push(current.clone());
        // Der Sprung beendet die Geste: die nächste kleine Änderung beginnt eine neue.
        self.last_change = None;
    }

    fn push(&mut self, item: T) {
        if self.back.last() != Some(&item) {
            self.back.push(item);
            if self.back.len() > self.capacity {
                let excess = self.back.len() - self.capacity;
                self.back.drain(..excess);
            }
        }
        self.forward.clear();
    }

    /// Zurück: liefert den vorigen Ort; `current` wandert in die Vor-Liste.
    pub fn back(&mut self, current: &T) -> Option<T> {
        let mut prev = self.back.pop()?;
        // Gleiche Einträge überspringen (falls der aktuelle Ort schon gespeichert war).
        while prev == *current {
            prev = self.back.pop()?;
        }
        self.forward.push(current.clone());
        self.last_change = None;
        Some(prev)
    }

    /// Vor: liefert den nächsten Ort; `current` wandert in die Zurück-Liste.
    pub fn forward(&mut self, current: &T) -> Option<T> {
        let next = self.forward.pop()?;
        self.back.push(current.clone());
        self.last_change = None;
        Some(next)
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    #[cfg(test)]
    pub fn len_back(&self) -> usize {
        self.back.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gestures_are_coalesced() {
        let mut h = History::new(100);
        let t0 = Instant::now();
        // Zoom-Geste: 5 Mausrad-Schritte kurz hintereinander
        for i in 0..5 {
            h.before_change(&i, t0 + Duration::from_millis(50 * i as u64));
        }
        assert_eq!(h.len_back(), 1);
        // Nach einer Pause: neue Geste
        h.before_change(&5, t0 + Duration::from_secs(5));
        assert_eq!(h.len_back(), 2);
        assert_eq!(h.back(&6), Some(5));
        assert_eq!(h.back(&5), Some(0));
        assert_eq!(h.back(&0), None);
        assert_eq!(h.forward(&0), Some(5));
        assert_eq!(h.forward(&5), Some(6));
        assert_eq!(h.forward(&6), None);
    }

    #[test]
    fn new_change_clears_forward_and_jumps_always_record() {
        let mut h = History::new(100);
        let t = Instant::now();
        h.before_jump(&1, t);
        h.before_jump(&2, t);
        assert_eq!(h.back(&3), Some(2));
        assert!(h.can_forward());
        h.before_jump(&2, t + Duration::from_millis(10));
        assert!(!h.can_forward());
        // Gleicher Ort wird nicht doppelt gespeichert
        assert_eq!(h.len_back(), 2);
    }

    #[test]
    fn capacity_is_respected() {
        let mut h = History::new(3);
        let t = Instant::now();
        for i in 0..10 {
            h.before_jump(&i, t);
        }
        assert_eq!(h.len_back(), 3);
        assert_eq!(h.back(&10), Some(9));
        assert_eq!(h.back(&9), Some(8));
        assert_eq!(h.back(&8), Some(7));
        assert_eq!(h.back(&7), None);
    }

    #[test]
    fn back_skips_identical_current() {
        let mut h = History::new(10);
        let t = Instant::now();
        h.before_jump(&1, t);
        h.before_jump(&2, t);
        // Aktueller Ort ist 2 (wurde schon gespeichert): Zurück soll zu 1 gehen.
        assert_eq!(h.back(&2), Some(1));
    }
}
