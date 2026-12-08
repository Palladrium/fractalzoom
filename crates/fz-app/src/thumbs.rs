//! Vorschaubilder (Galerie, Sehenswürdigkeiten, Lesezeichen, Entdecken): rendern über
//! `Engine::submit_image` mit [`JobPriority::Thumbnail`], im Speicher halten und optional als PNG auf der
//! Platte zwischenspeichern.
//!
//! Der Plattencache-Schlüssel enthält Größe und Änderungszeit der exe: Eine neue Programmversion (z. B. die
//! echte Engine statt des Platzhalters) erzeugt automatisch neue Vorschaubilder.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use eframe::egui;
use fz_color::Coloring;
use fz_core::Location;
use fz_engine::{Engine, ImageFormat, ImageJob, JobEvent, JobHandle, JobPriority};

pub const THUMB_W: u32 = 240;
pub const THUMB_H: u32 = 135;

enum State {
    Queued,
    Running,
    Ready(egui::TextureHandle),
    Failed,
}

struct Request {
    key: String,
    job: ImageJob,
    disk: Option<PathBuf>,
}

pub struct ThumbService {
    entries: HashMap<String, State>,
    queue: VecDeque<Request>,
    running: Vec<(String, JobHandle, Option<PathBuf>)>,
    cache_dir: PathBuf,
    salt: u64,
    max_running: usize,
}

/// FNV-1a 64 Bit (stabil über Programmläufe, im Gegensatz zu `DefaultHasher`).
pub fn fnv64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn exe_salt() -> u64 {
    let mut s = String::from(env!("CARGO_PKG_VERSION"));
    if let Ok(exe) = std::env::current_exe()
        && let Ok(m) = std::fs::metadata(exe)
    {
        s.push_str(&format!(":{}", m.len()));
        if let Ok(t) = m.modified()
            && let Ok(d) = t.duration_since(std::time::UNIX_EPOCH)
        {
            s.push_str(&format!(":{}", d.as_secs()));
        }
    }
    fnv64(s.as_bytes())
}

/// Bildauftrag für ein Vorschaubild.
pub fn thumb_job(location: Location, coloring: Coloring) -> ImageJob {
    ImageJob {
        location,
        coloring,
        width: THUMB_W,
        height: THUMB_H,
        supersample: 1,
        format: ImageFormat::Rgba8,
        priority: JobPriority::Thumbnail,
        want_raw: false,
    }
}

impl ThumbService {
    pub fn new(cache_dir: PathBuf) -> ThumbService {
        ThumbService {
            entries: HashMap::new(),
            queue: VecDeque::new(),
            running: Vec::new(),
            cache_dir,
            salt: exe_salt(),
            max_running: 2,
        }
    }

    pub fn disk_path(&self, key: &str) -> PathBuf {
        let h = fnv64(format!("{}|{key}", self.salt).as_bytes());
        self.cache_dir.join(format!("vorschau-{h:016x}.png"))
    }

    /// Liefert das Vorschaubild, falls fertig; sonst wird es (einmal) beauftragt. `persist`: Plattencache.
    pub fn get(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        persist: bool,
        make_job: impl FnOnce() -> ImageJob,
    ) -> Option<egui::TextureHandle> {
        let disk = persist.then(|| self.disk_path(key));
        self.get_with_path(ctx, key, disk, make_job)
    }

    /// Wie [`Self::get`], aber mit festem Dateipfad (Lesezeichen).
    pub fn get_with_path(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        disk: Option<PathBuf>,
        make_job: impl FnOnce() -> ImageJob,
    ) -> Option<egui::TextureHandle> {
        match self.entries.get(key) {
            Some(State::Ready(t)) => return Some(t.clone()),
            Some(_) => return None,
            None => {}
        }
        if let Some(p) = &disk
            && let Some((w, h, rgba)) = crate::pngio::read_rgba8(p)
        {
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            let t = ctx.load_texture(key, img, egui::TextureOptions::LINEAR);
            self.entries.insert(key.to_string(), State::Ready(t.clone()));
            return Some(t);
        }
        self.entries.insert(key.to_string(), State::Queued);
        self.queue.push_back(Request { key: key.to_string(), job: make_job(), disk });
        None
    }

    /// Vergessen (z. B. Lesezeichen gelöscht). Laufende Aufträge werden abgebrochen.
    pub fn forget(&mut self, key: &str) {
        self.entries.remove(key);
        self.queue.retain(|r| r.key != key);
        self.running.retain(|(k, h, _)| {
            if k == key {
                h.cancel();
                false
            } else {
                true
            }
        });
    }

    /// Alle Einträge mit Präfix vergessen (z. B. Entdecken-Vorschläge).
    pub fn forget_prefix(&mut self, prefix: &str) {
        let keys: Vec<String> = self.entries.keys().filter(|k| k.starts_with(prefix)).cloned().collect();
        for k in keys {
            self.forget(&k);
        }
    }

    /// Ist ein Auftrag noch offen?
    pub fn busy(&self) -> bool {
        !self.queue.is_empty() || !self.running.is_empty()
    }

    /// Aufträge starten und Ergebnisse abholen (einmal pro Frame).
    pub fn poll(&mut self, ctx: &egui::Context, engine: &Engine) {
        while self.running.len() < self.max_running {
            let Some(r) = self.queue.pop_front() else { break };
            let h = engine.submit_image(r.job);
            self.entries.insert(r.key.clone(), State::Running);
            self.running.push((r.key, h, r.disk));
        }
        let mut done = Vec::new();
        for (i, (key, h, disk)) in self.running.iter().enumerate() {
            while let Ok(ev) = h.events.try_recv() {
                match ev {
                    JobEvent::Progress(_) => {}
                    JobEvent::Finished(res) => {
                        if let Some(rgba) = &res.rgba8 {
                            let img = egui::ColorImage::from_rgba_unmultiplied(
                                [res.width as usize, res.height as usize],
                                rgba,
                            );
                            let t = ctx.load_texture(key.as_str(), img, egui::TextureOptions::LINEAR);
                            self.entries.insert(key.clone(), State::Ready(t));
                            if let Some(p) = disk {
                                let _ = crate::pngio::write_rgba8_simple(p, res.width, res.height, rgba);
                            }
                        } else {
                            self.entries.insert(key.clone(), State::Failed);
                        }
                        done.push(i);
                    }
                    JobEvent::Failed(e) => {
                        log::warn!("Vorschaubild {key}: {e}");
                        self.entries.insert(key.clone(), State::Failed);
                        done.push(i);
                    }
                    JobEvent::Cancelled => {
                        self.entries.remove(key);
                        done.push(i);
                    }
                }
            }
        }
        done.sort_unstable();
        done.dedup();
        for i in done.into_iter().rev() {
            self.running.remove(i);
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// Alles abbrechen (beim Beenden).
    pub fn cancel_all(&mut self) {
        for (_, h, _) in &self.running {
            h.cancel();
        }
        self.running.clear();
        self.queue.clear();
    }

    pub fn is_failed(&self, key: &str) -> bool {
        matches!(self.entries.get(key), Some(State::Failed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_is_stable() {
        assert_eq!(fnv64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
