//! Anzeigebild (zwei Texturen im Wechsel) und Färbung auf CPU und GPU.
//!
//! **Zwei Texturen:** Eine neue Ansicht wird in die Textur gefärbt, die gerade *nicht* angezeigt
//! wird, und erst danach veröffentlicht. So zeigt die Oberfläche nie einen Inhalt an der Lage einer
//! anderen Ansicht (sie liest `DisplayImage` und zeichnet im selben Frame). Jeder Wechsel der
//! Textur erhöht `DisplayImage::generation`.
//!
//! Noch nicht berechnete Pixel: GPU mit `preview_fill` (Farbe des Vorschaupixels im 4×4-Block),
//! CPU füllt die Blöcke direkt in den Rohdaten (siehe `render.rs`). Vor der Vorschau gibt es kein
//! neues Bild; die Oberfläche zeigt bis dahin ihre skalierte Unterlage.

use fz_color::{Coloring, ImageColorStats};
use fz_core::RawImage;
use fz_gpu::FrameJob;
use rayon::prelude::*;

/// Verwendungen der Anzeigetextur: egui (`TEXTURE_BINDING`), GPU-Färbung (`STORAGE_BINDING`),
/// Kopie der Unterlage durch die Oberfläche (`COPY_SRC`), CPU-Upload (`COPY_DST`).
pub(crate) const DISPLAY_USAGE: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING
    .union(wgpu::TextureUsages::STORAGE_BINDING)
    .union(wgpu::TextureUsages::COPY_SRC)
    .union(wgpu::TextureUsages::COPY_DST);

/// Eine der beiden Anzeigeflächen.
pub(crate) struct Slot {
    pub tex: wgpu::Texture,
    /// Zählt bei jeder neu angelegten Textur hoch.
    pub version: u64,
    /// GPU-Auftrag, dessen Rohdaten in dieser Textur zu sehen sind (Umfärben, Wiederverwendung).
    pub job: Option<FrameJob>,
}

pub(crate) struct Display {
    pub slots: Vec<Slot>,
    pub w: u32,
    pub h: u32,
    /// Zuletzt veröffentlichte Fläche und ihre Version.
    pub front: Option<(usize, u64)>,
    pub generation: u64,
    versions: u64,
}

impl Display {
    pub fn new() -> Display {
        Display {
            slots: Vec::new(),
            w: 0,
            h: 0,
            front: None,
            generation: 0,
            versions: 0,
        }
    }

    /// Stellt zwei Texturen der Größe `w × h` bereit (legt sie bei Größenänderung neu an).
    pub fn ensure(&mut self, dev: &wgpu::Device, w: u32, h: u32) {
        if self.w == w && self.h == h && self.slots.len() == 2 {
            return;
        }
        self.slots.clear();
        for i in 0..2 {
            self.versions += 1;
            let tex = dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(if i == 0 {
                    "fz-display-a"
                } else {
                    "fz-display-b"
                }),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: DISPLAY_USAGE,
                view_formats: &[],
            });
            self.slots.push(Slot {
                tex,
                version: self.versions,
                job: None,
            });
        }
        self.w = w;
        self.h = h;
        self.front = None;
    }

    /// Die Fläche, die gerade nicht angezeigt wird.
    pub fn back(&self) -> usize {
        match self.front {
            Some((i, _)) => 1 - i,
            None => 0,
        }
    }

    /// Veröffentlicht Fläche `i`; Rückgabe: Generation (neu, wenn die Textur wechselt).
    pub fn publish(&mut self, i: usize) -> u64 {
        let v = self.slots[i].version;
        if self.front != Some((i, v)) {
            self.generation += 1;
            self.front = Some((i, v));
        }
        self.generation
    }
}

/// Färbt ein Rohbild auf der CPU mit gegebener Statistik (parallel im Pool). Jedes Pixel sieht
/// seine 3×3-Nachbarschaft (Relief, Farbglättung, faerbung.md §3); am Rand des Rohbilds (auch an
/// Kachelrändern) einseitig.
/// Mit Zusatzkanal `aux` (Stripe, P5 §5; parallel zu `raw.pixels`, sonst ohne Stripe).
pub(crate) fn colorize_cpu_aux(
    raw: &RawImage,
    aux: Option<&[fz_core::RawAux]>,
    c: &Coloring,
    st: &ImageColorStats,
    pool: &rayon::ThreadPool,
) -> Vec<u8> {
    let tables = c.tables();
    let w = raw.width.max(1) as usize;
    let aux = aux.filter(|a| a.len() == raw.pixels.len());
    let mut out = vec![0u8; raw.pixels.len() * 4];
    pool.install(|| {
        out.par_chunks_mut(w * 4).enumerate().for_each(|(y, o)| {
            for (x, dst) in o.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                dst.copy_from_slice(&fz_color::color_at_aux(raw, aux, x as u32, y as u32, c, &tables, st, &|_: &fz_core::RawPixel| None));
            }
        });
    });
    out
}

/// Statistik eines Rohbilds (wie `fz_color::colorize`).
pub(crate) fn stats_of(raw: &RawImage) -> ImageColorStats {
    ImageColorStats::from_raw(raw)
}

/// Lädt RGBA8 in eine Textur (CPU-Modus).
pub(crate) fn upload(queue: &wgpu::Queue, tex: &wgpu::Texture, rgba: &[u8], w: u32, h: u32) {
    if rgba.len() < (w as usize) * (h as usize) * 4 || w == 0 || h == 0 {
        return;
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::empty());
}

/// Supersampling nach RGBA8 (lineares Licht), parallel über Ausgabezeilen.
pub(crate) fn downsample8(src: &[u8], w: u32, h: u32, f: u32, pool: &rayon::ThreadPool) -> Vec<u8> {
    if f <= 1 {
        return src.to_vec();
    }
    let lin: Vec<f32> = (0..=255u8).map(fz_color::srgb_to_linear).collect();
    let (ow, oh) = ((w / f) as usize, (h / f) as usize);
    let mut out = vec![0u8; ow * oh * 4];
    let inv = 1.0 / (f * f) as f32;
    let (w, f) = (w as usize, f as usize);
    pool.install(|| {
        out.par_chunks_mut(ow * 4)
            .enumerate()
            .for_each(|(oy, row)| {
                for ox in 0..ow {
                    let mut acc = [0f32; 4];
                    for sy in 0..f {
                        let base = ((oy * f + sy) * w + ox * f) * 4;
                        for sx in 0..f {
                            let i = base + sx * 4;
                            for ch in 0..3 {
                                acc[ch] += lin[src[i + ch] as usize];
                            }
                            acc[3] += src[i + 3] as f32;
                        }
                    }
                    let o = ox * 4;
                    for ch in 0..3 {
                        row[o + ch] = fz_color::linear_to_srgb(acc[ch] * inv);
                    }
                    row[o + 3] = (acc[3] * inv + 0.5) as u8;
                }
            });
    });
    out
}

/// Supersampling nach RGBA16 (sRGB-kodiert, Mittelung in linearem Licht).
pub(crate) fn downsample16(
    src: &[u8],
    w: u32,
    h: u32,
    f: u32,
    pool: &rayon::ThreadPool,
) -> Vec<u16> {
    let f = f.max(1);
    let lin: Vec<f32> = (0..=255u8).map(fz_color::srgb_to_linear).collect();
    let (ow, oh) = ((w / f) as usize, (h / f) as usize);
    let mut out = vec![0u16; ow * oh * 4];
    let inv = 1.0 / (f * f) as f32;
    let (w, f) = (w as usize, f as usize);
    let to16 = |l: f32| -> u16 {
        (fz_color::oklab::linear_to_srgb_f(l.clamp(0.0, 1.0)) * 65535.0 + 0.5) as u16
    };
    pool.install(|| {
        out.par_chunks_mut(ow * 4)
            .enumerate()
            .for_each(|(oy, row)| {
                for ox in 0..ow {
                    let mut acc = [0f32; 4];
                    for sy in 0..f {
                        let base = ((oy * f + sy) * w + ox * f) * 4;
                        for sx in 0..f {
                            let i = base + sx * 4;
                            for ch in 0..3 {
                                acc[ch] += lin[src[i + ch] as usize];
                            }
                            acc[3] += src[i + 3] as f32;
                        }
                    }
                    let o = ox * 4;
                    if f == 1 {
                        // ohne Supersampling: exakt die 8-Bit-Werte (×257)
                        let i = (oy * w + ox) * 4;
                        for ch in 0..4 {
                            row[o + ch] = src[i + ch] as u16 * 257;
                        }
                    } else {
                        for ch in 0..3 {
                            row[o + ch] = to16(acc[ch] * inv);
                        }
                        row[o + 3] = ((acc[3] * inv) * 257.0 + 0.5) as u16;
                    }
                }
            });
    });
    let _ = oh;
    out
}

/// Färbung für Kacheln mit Supersampling: Distanzschätzung und Nachbarschaft sind in Teilpixeln
/// gemessen; alle in Bildpixeln angegebenen Größen (Kantenbreite, Leuchtweite, Reliefhöhe) werden
/// deshalb umgerechnet (`Coloring::scaled_for_pixels`). Gefärbt wird je Teilpixel, gemittelt danach
/// in linearem Licht.
pub(crate) fn coloring_for_supersample(c: &Coloring, ss: u32) -> Coloring {
    c.scaled_for_pixels(ss.max(1) as f32)
}
