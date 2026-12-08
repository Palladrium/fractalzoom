//! MP4 über ein vom Nutzer installiertes `ffmpeg.exe` (K4, Abschnitt 6.5).
//!
//! Wir liefern ffmpeg nicht mit und laden es nicht herunter. Gefunden wird es nur im `PATH`. Die Rohbilder
//! (RGBA) gehen über stdin; ffmpeg wählt seinen Standard-Encoder für MP4 (meist libx264). Die Umrechnung
//! nach Y'CbCr erfolgt in ffmpeg mit BT.709 (begrenzter Bereich), passend getaggt.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;

use parking_lot::Mutex;

use super::{OutputSpec, Sink};

/// Sucht `ffmpeg.exe` (bzw. `ffmpeg`) in den Ordnern des `PATH`.
pub fn find_ffmpeg() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["ffmpeg.exe"]
    } else {
        &["ffmpeg"]
    };
    std::env::split_paths(&path)
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// Kommandozeile (ohne Programmnamen).
pub(crate) fn arguments(spec: &OutputSpec) -> Vec<String> {
    let mut a: Vec<String> = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &format!("{}x{}", spec.width, spec.height),
        "-framerate",
        &spec.fps.to_string(),
        "-i",
        "pipe:0",
        "-an",
        "-vf",
        "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
        "-colorspace",
        "bt709",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-color_range",
        "tv",
        "-crf",
        &spec.quality.crf().to_string(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    a.extend(spec.ffmpeg_args.split_whitespace().map(|s| s.to_string()));
    a.extend(["-movflags".to_string(), "+faststart".to_string()]);
    a.push(spec.path.display().to_string());
    a
}

pub(crate) struct FfmpegSink {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    stderr_tail: Arc<Mutex<Vec<String>>>,
    reader: Option<std::thread::JoinHandle<()>>,
    path: PathBuf,
    exe: PathBuf,
}

impl FfmpegSink {
    pub fn open(spec: &OutputSpec) -> Result<FfmpegSink, String> {
        let exe = spec
            .ffmpeg_exe
            .clone()
            .ok_or(fz_i18n::tr("ffmpeg.exe wurde nicht gefunden"))?;
        let _ = std::fs::remove_file(&spec.path);
        let mut cmd = Command::new(&exe);
        cmd.args(arguments(spec))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| fz_i18n::trf!("ffmpeg lässt sich nicht starten ({}): {}", exe.display(), e))?;
        let stdin = child.stdin.take();
        let tail = Arc::new(Mutex::new(Vec::<String>::new()));
        let reader = child.stderr.take().map(|mut err| {
            let tail = tail.clone();
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = err.read_to_end(&mut buf);
                let text = String::from_utf8_lossy(&buf);
                let mut t = tail.lock();
                for l in text.lines().filter(|l| !l.trim().is_empty()) {
                    t.push(l.to_string());
                }
                let n = t.len();
                if n > 12 {
                    t.drain(..n - 12);
                }
            })
        });
        Ok(FfmpegSink {
            child: Some(child),
            stdin,
            stderr_tail: tail,
            reader,
            path: spec.path.clone(),
            exe,
        })
    }

    pub fn describe(&self) -> String {
        format!("ffmpeg ({})", self.exe.display())
    }

    fn error_text(&mut self, what: &str) -> String {
        // Prozessende abwarten, damit die Fehlermeldung vollständig ist
        if let Some(c) = &mut self.child {
            let _ = c.wait();
        }
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
        let tail = self.stderr_tail.lock().join(" | ");
        if tail.is_empty() {
            format!("ffmpeg: {what}")
        } else {
            format!("ffmpeg: {what}: {tail}")
        }
    }
}

impl Sink for FfmpegSink {
    fn write(&mut self, _index: u32, rgba: &[u8]) -> Result<(), String> {
        let Some(stdin) = &mut self.stdin else {
            return Err(fz_i18n::tr("ffmpeg: Eingabe geschlossen").into());
        };
        if let Err(e) = stdin.write_all(rgba) {
            self.stdin = None;
            return Err(self.error_text(&fz_i18n::trf!("Bild konnte nicht übergeben werden ({})", e)));
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        self.stdin = None; // EOF
        let status = self.child.as_mut().map(|c| c.wait());
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
        match status {
            Some(Ok(s)) if s.success() && self.path.is_file() => Ok(()),
            Some(Ok(s)) => {
                let tail = self.stderr_tail.lock().join(" | ");
                Err(fz_i18n::trf!("ffmpeg endete mit Fehler ({}): {}", s, tail))
            }
            Some(Err(e)) => Err(format!("ffmpeg: {e}")),
            None => Err(fz_i18n::tr("ffmpeg läuft nicht").into()),
        }
    }

    fn abort(&mut self) {
        self.stdin = None;
        if let Some(c) = &mut self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for FfmpegSink {
    fn drop(&mut self) {
        if let Some(c) = &mut self.child
            && matches!(c.try_wait(), Ok(None))
        {
            self.stdin = None;
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Prüft eine Datei mit `ffprobe` (falls neben ffmpeg vorhanden): `(Codec, Breite, Höhe, Bilder)`.
pub fn ffprobe(ffmpeg: &Path, file: &Path) -> Option<(String, u32, u32, u64)> {
    let probe = ffmpeg.with_file_name(if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    });
    if !probe.is_file() {
        return None;
    }
    let out = Command::new(probe)
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height,nb_read_frames",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let f: Vec<&str> = s.trim().split(',').collect();
    if f.len() < 4 {
        return None;
    }
    Some((
        f[0].to_string(),
        f[1].parse().ok()?,
        f[2].parse().ok()?,
        f[3].trim().parse().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{OutputKind, Quality};

    #[test]
    fn args_contain_size_rate_and_target() {
        let spec = OutputSpec {
            kind: OutputKind::Ffmpeg,
            path: PathBuf::from("C:/x/y.mp4"),
            width: 1280,
            height: 720,
            fps: 60,
            quality: Quality::Max,
            total_frames: 10,
            ffmpeg_exe: None,
            ffmpeg_args: " -preset  slow ".into(),
            threads: 2,
            info: String::new(),
            info_file: "LIESMICH.txt",
        };
        let a = arguments(&spec);
        let j = a.join(" ");
        assert!(j.contains("-s 1280x720"));
        assert!(j.contains("-framerate 60"));
        assert!(j.contains("-crf 14 -preset slow -movflags +faststart"));
        assert_eq!(a.last().unwrap(), "C:/x/y.mp4");
    }
}
