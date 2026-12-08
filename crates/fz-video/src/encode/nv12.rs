//! RGBA8 (sRGB) → NV12 (Y'CbCr 4:2:0, BT.709, begrenzter Bereich 16–235/16–240).
//!
//! Videos ab 720p werden von Abspielprogrammen als BT.709 gelesen. Die sRGB-Werte werden wie üblich
//! direkt als R'G'B' verwendet; Chroma ist der Mittelwert der vier R'G'B'-Werte eines 2×2-Blocks.

const KR: f32 = 0.2126;
const KB: f32 = 0.0722;
const KG: f32 = 1.0 - KR - KB;

/// Größe eines NV12-Bildes in Byte.
pub fn nv12_len(w: u32, h: u32) -> usize {
    (w as usize) * (h as usize) * 3 / 2
}

/// Wandelt um. `w`, `h` gerade; `out.len() == nv12_len(w, h)` (Y-Ebene, dann UV verschränkt).
pub fn rgba_to_nv12(rgba: &[u8], w: u32, h: u32, out: &mut [u8]) {
    let (w, h) = (w as usize, h as usize);
    assert!(w.is_multiple_of(2) && h.is_multiple_of(2));
    assert_eq!(rgba.len(), w * h * 4);
    assert_eq!(out.len(), w * h * 3 / 2);
    let (y_plane, uv_plane) = out.split_at_mut(w * h);
    let ys = 219.0 / 255.0;
    for (y_row, src) in y_plane.chunks_exact_mut(w).zip(rgba.chunks_exact(w * 4)) {
        for (yv, px) in y_row.iter_mut().zip(src.as_chunks::<4>().0) {
            let l = KR * px[0] as f32 + KG * px[1] as f32 + KB * px[2] as f32;
            *yv = (16.0 + l * ys + 0.5) as u8;
        }
    }
    let cs = 224.0 / 255.0;
    for (by, uv_row) in uv_plane.chunks_exact_mut(w).enumerate() {
        let r0 = &rgba[(2 * by) * w * 4..(2 * by + 1) * w * 4];
        let r1 = &rgba[(2 * by + 1) * w * 4..(2 * by + 2) * w * 4];
        for bx in 0..w / 2 {
            let i = bx * 8;
            let avg = |c: usize| {
                (r0[i + c] as f32 + r0[i + 4 + c] as f32 + r1[i + c] as f32 + r1[i + 4 + c] as f32)
                    * 0.25
            };
            let (r, g, b) = (avg(0), avg(1), avg(2));
            let l = KR * r + KG * g + KB * b;
            let cb = (b - l) / (2.0 * (1.0 - KB));
            let cr = (r - l) / (2.0 * (1.0 - KR));
            uv_row[2 * bx] = (128.0 + cb * cs + 0.5).clamp(16.0, 240.0) as u8;
            uv_row[2 * bx + 1] = (128.0 + cr * cs + 0.5).clamp(16.0, 240.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(c: [u8; 3]) -> (u8, u8, u8) {
        let rgba: Vec<u8> = (0..4).flat_map(|_| [c[0], c[1], c[2], 255]).collect();
        let mut out = vec![0u8; nv12_len(2, 2)];
        rgba_to_nv12(&rgba, 2, 2, &mut out);
        assert!(out[..4].iter().all(|&v| v == out[0]));
        (out[0], out[4], out[5])
    }

    #[test]
    fn reference_colors() {
        assert_eq!(conv([0, 0, 0]), (16, 128, 128));
        assert_eq!(conv([255, 255, 255]), (235, 128, 128));
        // BT.709: Rot → Y 63, Cb 102, Cr 240; Blau → Y 32, Cb 240, Cr 118
        assert_eq!(conv([255, 0, 0]), (63, 102, 240));
        assert_eq!(conv([0, 0, 255]), (32, 240, 118));
    }
}
