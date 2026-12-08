//! Künstliche Maus-Eingaben für die Automatik (`--script`).
//!
//! Während eines Skripts werden echte Zeiger-Ereignisse verworfen und stattdessen diese Ereignisse
//! eingespeist (über `eframe::App::raw_input_hook`). So prüfen die Skripte genau den Weg, den echte
//! Mausbedienung nimmt (Mausrad, Ziehen, Doppelklick, Rechtsklick, Alt+Klick), ohne die Maus des Nutzers
//! zu bewegen.

use std::collections::VecDeque;

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Vec2};

/// Warteschlange: je Frame ein Bündel von Ereignissen.
#[derive(Default)]
pub struct Injector {
    frames: VecDeque<(Vec<Event>, Modifiers)>,
}

fn button(pos: Pos2, b: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button: b, pressed, modifiers }
}

impl Injector {
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Nächstes Bündel (für diesen Frame).
    pub fn next_frame(&mut self) -> Option<(Vec<Event>, Modifiers)> {
        self.frames.pop_front()
    }

    pub fn wheel(&mut self, pos: Pos2, lines: f32) {
        self.frames.push_back((vec![Event::PointerMoved(pos)], Modifiers::NONE));
        self.frames.push_back((
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, lines),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        ));
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2, steps: u32, modifiers: Modifiers) {
        self.frames.push_back((vec![Event::PointerMoved(from)], modifiers));
        self.frames.push_back((vec![button(from, PointerButton::Primary, true, modifiers)], modifiers));
        let steps = steps.max(2);
        for i in 1..=steps {
            let p = from + (to - from) * (i as f32 / steps as f32);
            self.frames.push_back((vec![Event::PointerMoved(p)], modifiers));
        }
        self.frames.push_back((vec![button(to, PointerButton::Primary, false, modifiers)], modifiers));
    }

    pub fn click(&mut self, pos: Pos2, b: PointerButton, modifiers: Modifiers) {
        self.frames.push_back((vec![Event::PointerMoved(pos)], modifiers));
        self.frames.push_back((vec![button(pos, b, true, modifiers)], modifiers));
        self.frames.push_back((vec![button(pos, b, false, modifiers)], modifiers));
    }

    /// Zeiger an eine Stelle bewegen (z. B. um ein Untermenü zu öffnen).
    pub fn hover(&mut self, pos: Pos2) {
        self.frames.push_back((vec![Event::PointerMoved(pos)], Modifiers::NONE));
        self.frames.push_back((vec![Event::PointerMoved(pos)], Modifiers::NONE));
    }

    /// Taste drücken und loslassen.
    pub fn key(&mut self, key: egui::Key, modifiers: Modifiers) {
        let ev = |pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers };
        self.frames.push_back((vec![ev(true)], modifiers));
        self.frames.push_back((vec![ev(false)], modifiers));
    }

    pub fn double_click(&mut self, pos: Pos2) {
        self.click(pos, PointerButton::Primary, Modifiers::NONE);
        self.frames.push_back((vec![button(pos, PointerButton::Primary, true, Modifiers::NONE)], Modifiers::NONE));
        self.frames.push_back((vec![button(pos, PointerButton::Primary, false, Modifiers::NONE)], Modifiers::NONE));
    }
}

/// Ist das ein echtes Zeiger-Ereignis (wird während eines Skripts verworfen)?
pub fn is_pointer_event(e: &Event) -> bool {
    matches!(
        e,
        Event::PointerMoved(_)
            | Event::MouseMoved(_)
            | Event::PointerButton { .. }
            | Event::PointerGone
            | Event::MouseWheel { .. }
            | Event::Zoom(_)
            | Event::Rotate(_)
            | Event::Touch { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences() {
        let mut i = Injector::default();
        i.double_click(Pos2::new(10.0, 10.0));
        let mut presses = 0;
        while let Some((f, _)) = i.next_frame() {
            presses += f.iter().filter(|e| matches!(e, Event::PointerButton { pressed: true, .. })).count();
        }
        assert_eq!(presses, 2);
        i.drag(Pos2::ZERO, Pos2::new(100.0, 0.0), 5, Modifiers::NONE);
        assert!(!i.is_empty());
        assert!(is_pointer_event(&Event::PointerGone));
        assert!(!is_pointer_event(&Event::Copy));
    }
}
