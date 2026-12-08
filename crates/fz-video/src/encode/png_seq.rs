//! PNG-Bildfolge: `bild_00001.png`, `bild_00002.png`, … (RGB, 8 Bit, sRGB, schnelle Kompression).

use std::io::BufWriter;
use std::path::{Path, PathBuf};

use super::Sink;

/// Dateiname des Bildes `index` (0-basiert; Dateien zählen ab 1).
pub(crate) fn frame_name(index: u32, total: u32) -> String {
    let digits = total.max(1).to_string().len().max(5);
    format!("bild_{:0digits$}.png", index + 1)
}

pub(crate) struct PngSink {
    dir: PathBuf,
    w: u32,
    h: u32,
    total: u32,
    written: Vec<PathBuf>,
    rgb: Vec<u8>,
}

impl PngSink {
    pub fn new(dir: &Path, w: u32, h: u32, total: u32) -> PngSink {
        PngSink {
            dir: dir.to_path_buf(),
            w,
            h,
            total,
            written: Vec::new(),
            rgb: Vec::new(),
        }
    }
}

impl Sink for PngSink {
    fn write(&mut self, index: u32, rgba: &[u8]) -> Result<(), String> {
        let path = self.dir.join(frame_name(index, self.total));
        self.rgb.clear();
        self.rgb.reserve((self.w * self.h * 3) as usize);
        for px in rgba.as_chunks::<4>().0 {
            self.rgb.extend_from_slice(&px[..3]);
        }
        let f = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.written.push(path.clone());
        let mut enc = png::Encoder::new(BufWriter::with_capacity(1 << 20, f), self.w, self.h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        enc.set_compression(png::Compression::Fast);
        let mut wr = enc
            .write_header()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        wr.write_image_data(&self.rgb)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        wr.finish()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn abort(&mut self) {
        for p in self.written.drain(..) {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(frame_name(0, 120), "bild_00001.png");
        assert_eq!(frame_name(119, 120), "bild_00120.png");
        assert_eq!(frame_name(5, 250_000), "bild_000006.png");
    }
}
