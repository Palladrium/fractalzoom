//! sRGB ↔ linear ↔ Oklab (Björn Ottosson, 2020, öffentliche Formeln).

/// sRGB-Wert (0..1) → linear (0..1), exakte sRGB-Kurve.
#[inline]
pub fn srgb_to_linear_f(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear (0..1) → sRGB (0..1).
#[inline]
pub fn linear_to_srgb_f(l: f32) -> f32 {
    if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}

/// Lineares RGB → Oklab `[L, a, b]`.
pub fn linear_to_oklab(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c;
    let l = 0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l_, m_, s_) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    ]
}

/// Oklab → lineares RGB (nicht geklemmt).
pub fn oklab_to_linear(c: [f32; 3]) -> [f32; 3] {
    let [l, a, b] = c;
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3,
        -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3,
        -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3,
    ]
}

/// sRGB8 → Oklab.
pub fn srgb8_to_oklab(c: [u8; 3]) -> [f32; 3] {
    linear_to_oklab([
        srgb_to_linear_f(c[0] as f32 / 255.0),
        srgb_to_linear_f(c[1] as f32 / 255.0),
        srgb_to_linear_f(c[2] as f32 / 255.0),
    ])
}

/// Oklab → sRGB8 (geklemmt).
pub fn oklab_to_srgb8(c: [f32; 3]) -> [u8; 3] {
    let l = oklab_to_linear(c);
    let f = |x: f32| (linear_to_srgb_f(x.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8;
    [f(l[0]), f(l[1]), f(l[2])]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        for c in [[0u8, 0, 0], [255, 255, 255], [255, 0, 0], [12, 200, 77], [128, 128, 128]] {
            let back = oklab_to_srgb8(srgb8_to_oklab(c));
            for i in 0..3 {
                assert!((back[i] as i32 - c[i] as i32).abs() <= 1, "{c:?} -> {back:?}");
            }
        }
    }
}
