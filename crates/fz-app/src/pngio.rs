//! PNG lesen und schreiben (8 und 16 Bit, Textmetadaten) mit dem `png`-Crate.

use std::io::BufWriter;
use std::path::Path;

use fz_i18n::trf;

/// Pixeldaten für [`write_png`].
pub enum Pixels<'a> {
    Rgba8(&'a [u8]),
    Rgba16(&'a [u16]),
}

/// Schreibt ein PNG mit Textmetadaten (`(Schlüsselwort, Text)`, als UTF-8 iTXt). Die Datei entsteht atomar
/// (erst `.tmp`, dann umbenennen), damit nie ein halbes Bild unter dem Zielnamen liegt.
pub fn write_png(
    path: &Path,
    width: u32,
    height: u32,
    pixels: Pixels<'_>,
    text: &[(&str, String)],
) -> Result<(), String> {
    let expected = width as usize * height as usize * 4;
    match &pixels {
        Pixels::Rgba8(d) if d.len() != expected => {
            return Err(trf!("Bilddaten passen nicht ({} statt {})", d.len(), expected));
        }
        Pixels::Rgba16(d) if d.len() != expected => {
            return Err(trf!("Bilddaten passen nicht ({} statt {})", d.len(), expected));
        }
        _ => {}
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| trf!("Ordner nicht anlegbar: {}", e))?;
    }
    let tmp = path.with_extension("png.tmp");
    let res = (|| -> Result<(), String> {
        let f = std::fs::File::create(&tmp).map_err(|e| trf!("Datei nicht anlegbar: {}", e))?;
        let w = BufWriter::with_capacity(1 << 20, f);
        let mut enc = png::Encoder::new(w, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(match pixels {
            Pixels::Rgba8(_) => png::BitDepth::Eight,
            Pixels::Rgba16(_) => png::BitDepth::Sixteen,
        });
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        enc.set_compression(png::Compression::Fast);
        for (k, v) in text {
            enc.add_itxt_chunk(k.to_string(), v.clone()).map_err(|e| e.to_string())?;
        }
        let mut wr = enc.write_header().map_err(|e| e.to_string())?;
        match pixels {
            Pixels::Rgba8(d) => wr.write_image_data(d).map_err(|e| e.to_string())?,
            Pixels::Rgba16(d) => {
                let mut be = Vec::with_capacity(d.len() * 2);
                for v in d {
                    be.extend_from_slice(&v.to_be_bytes());
                }
                wr.write_image_data(&be).map_err(|e| e.to_string())?
            }
        }
        wr.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    match res {
        Ok(()) => std::fs::rename(&tmp, path).map_err(|e| trf!("Umbenennen fehlgeschlagen: {}", e)),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Einfaches RGBA8-PNG ohne Metadaten (Vorschaubilder, Screenshots).
pub fn write_rgba8_simple(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    write_png(path, width, height, Pixels::Rgba8(rgba), &[])
}

/// Liest ein PNG als RGBA8 (8-Bit-RGB/RGBA; anderes → `None`). Für den Vorschaubild-Cache.
pub fn read_rgba8(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let f = std::fs::File::open(path).ok()?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(f));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width, info.height);
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let data = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => {
            data.as_chunks::<2>().0.iter().flat_map(|c| [c[0], c[0], c[0], c[1]]).collect()
        }
        _ => return None,
    };
    (rgba.len() == (w * h * 4) as usize).then_some((w, h, rgba))
}

/// Liest die Textmetadaten eines PNG (tEXt/zTXt/iTXt).
pub fn read_text_chunks(path: &Path) -> Vec<(String, String)> {
    let Ok(f) = std::fs::File::open(path) else { return Vec::new() };
    let dec = png::Decoder::new(std::io::BufReader::new(f));
    let Ok(reader) = dec.read_info() else { return Vec::new() };
    let info = reader.info();
    let mut out = Vec::new();
    for t in &info.uncompressed_latin1_text {
        out.push((t.keyword.clone(), t.text.clone()));
    }
    for t in &info.compressed_latin1_text {
        if let Ok(s) = t.get_text() {
            out.push((t.keyword.clone(), s));
        }
    }
    for t in &info.utf8_text {
        if let Ok(s) = t.get_text() {
            out.push((t.keyword.clone(), s));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_8_and_16_with_metadata() {
        let dir = std::env::temp_dir().join(format!("fz-png-test-{}", std::process::id()));
        let p8 = dir.join("a.png");
        let rgba: Vec<u8> = (0..4 * 3 * 2).map(|i| (i * 10) as u8).collect();
        write_png(&p8, 3, 2, Pixels::Rgba8(&rgba), &[("Software", "Fractalzoom".into()), ("Ort", "{\"ä\":1}".into())])
            .unwrap();
        let (w, h, back) = read_rgba8(&p8).unwrap();
        assert_eq!((w, h), (3, 2));
        assert_eq!(back, rgba);
        let text = read_text_chunks(&p8);
        assert!(text.iter().any(|(k, v)| k == "Software" && v == "Fractalzoom"));
        assert!(text.iter().any(|(k, v)| k == "Ort" && v.contains('ä')));

        let p16 = dir.join("b.png");
        let rgba16: Vec<u16> = rgba.iter().map(|&v| v as u16 * 257).collect();
        write_png(&p16, 3, 2, Pixels::Rgba16(&rgba16), &[]).unwrap();
        let (_, _, back8) = read_rgba8(&p16).unwrap();
        assert_eq!(back8, rgba, "16 Bit → 8 Bit beim Lesen");
        assert!(write_png(&p16, 4, 4, Pixels::Rgba8(&rgba), &[]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
