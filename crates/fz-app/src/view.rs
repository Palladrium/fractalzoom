//! Anzeige der interaktiven Ansicht mit **sofortiger Rückmeldung**.
//!
//! Die Engine rechnet asynchron. Damit Zoomen und Verschieben sofort sichtbar sind, zeichnet die
//! Oberfläche vorhandene Bilder (das aktuelle Engine-Bild und eine Kopie des letzten guten Bildes, die
//! „Unterlage“) so verschoben, skaliert und gedreht, wie es dem neuen Ort entspricht. Die Lage wird
//! hochgenau aus den Festkomma-Mitten berechnet und funktioniert deshalb in jeder Tiefe.

use dashu_int::IBig;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use fz_core::location::fixed_pair_to_cfexp;
use fz_core::{CFexp, Location};
use fz_engine::DisplayImage;

/// `a.mitte − b.mitte` als floatexp (gleiche Nachkommabits werden hergestellt).
pub fn center_delta(a: &Location, b: &Location) -> CFexp {
    let bits = a.frac_bits.max(b.frac_bits);
    let sh = |v: &IBig, fb: u32| -> IBig { v << (bits - fb) as usize };
    let dre = sh(&a.center_re, a.frac_bits) - sh(&b.center_re, b.frac_bits);
    let dim = sh(&a.center_im, a.frac_bits) - sh(&b.center_im, b.frac_bits);
    fixed_pair_to_cfexp(&dre, &dim, bits)
}

/// Gleicher Bildinhalt (Formel, Julia-Parameter, Formelparameter)? Nur dann darf ein altes Bild als
/// Vorschau für einen neuen Ort dienen.
pub fn same_content(a: &Location, b: &Location) -> bool {
    a.formula == b.formula && a.julia == b.julia && a.params == b.params && a.lyapunov_seq == b.lyapunov_seq
}

/// Ecken (oben links, oben rechts, unten rechts, unten links) eines Bildes, das den Ort `img` mit
/// Seitenverhältnis `img_aspect` zeigt, in **normierten Koordinaten der Ansicht `cur`**: Einheit =
/// Bildhöhe der Ansicht, Ursprung = Bildmitte, x nach rechts, y nach unten. `None`, wenn das Bild
/// unbrauchbar weit weg oder extrem anders skaliert ist.
pub fn image_corners(img: &Location, img_aspect: f64, cur: &Location) -> Option<[[f64; 2]; 4]> {
    let ratio_log2 = cur.zoom_log2 - img.zoom_log2;
    if !ratio_log2.is_finite() || ratio_log2.abs() > 18.0 {
        return None;
    }
    let ratio = ratio_log2.exp2();
    // Mittenversatz in Bildhöhen der Ansicht: d / S_cur, S_cur = 4·2^-zoom = 2^(2 − zoom)
    let d = center_delta(img, cur);
    let (dx, dy) = if d.is_zero() {
        (0.0, 0.0)
    } else {
        let k = d.exp as f64 - 2.0 + cur.zoom_log2;
        if k > 30.0 {
            return None;
        }
        let s = k.exp2();
        (d.re * s, d.im * s)
    };
    let (c, s) = cur.rotation_cos_sin();
    // rot(−θc)·d
    let (ox, oy) = (dx * c + dy * s, -dx * s + dy * c);
    let rel = (img.rotation_deg - cur.rotation_deg).to_radians();
    let (rc, rs) = (rel.cos(), rel.sin());
    let a = img_aspect / 2.0;
    // Ecken des Bildes in seinen eigenen Höhen-Einheiten, Imaginärteil nach oben
    let corners = [(-a, 0.5), (a, 0.5), (a, -0.5), (-a, -0.5)];
    let mut out = [[0.0; 2]; 4];
    for (i, (ux, uy)) in corners.iter().enumerate() {
        let wx = (ux * rc - uy * rs) * ratio;
        let wy = (ux * rs + uy * rc) * ratio;
        let px = ox + wx;
        let py = oy + wy;
        if !(px.is_finite() && py.is_finite()) {
            return None;
        }
        out[i] = [px, -py];
    }
    Some(out)
}

/// Vergrößerung eines Bildes gegenüber der Ansicht (> 1: Bild wird hochskaliert, also unscharf).
pub fn magnification(img: &Location, cur: &Location) -> f64 {
    (cur.zoom_log2 - img.zoom_log2).exp2()
}

/// Zeichnet ein Bild mit Textur `tex` an die durch `corners` (normiert) gegebene Lage in `rect`.
pub fn paint_image(painter: &egui::Painter, rect: Rect, tex: egui::TextureId, corners: &[[f64; 2]; 4]) {
    let h = rect.height() as f64;
    let c = rect.center();
    let to_screen = |p: [f64; 2]| -> Pos2 {
        let x = c.x as f64 + p[0] * h;
        let y = c.y as f64 + p[1] * h;
        Pos2::new(x.clamp(-1e6, 1e6) as f32, y.clamp(-1e6, 1e6) as f32)
    };
    let mut mesh = egui::Mesh::with_texture(tex);
    let uvs = [Pos2::new(0.0, 0.0), Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)];
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex { pos: to_screen(corners[i]), uv: uvs[i], color: Color32::WHITE });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.with_clip_rect(rect).add(egui::Shape::mesh(mesh));
}

/// Größtes 16:9-Rechteck in `avail` (zentriert).
pub fn fit_16_9(avail: Rect, aspect: f32) -> Rect {
    let w = avail.width().max(0.0);
    let h = avail.height().max(0.0);
    let (fw, fh) = if w / h.max(1e-3) > aspect { (h * aspect, h) } else { (w, w / aspect) };
    Rect::from_center_size(avail.center(), Vec2::new(fw.floor(), fh.floor()))
}

// ------------------------------------------------------------------------------------------------
// GPU-Texturen: Engine-Bild registrieren, Unterlage kopieren

/// Eine bei egui registrierte Textur mit dem Ort, den sie zeigt.
#[derive(Clone)]
pub struct Shown {
    pub tex: egui::TextureId,
    pub size: [u32; 2],
    pub loc: Location,
    pub view_generation: u64,
}

struct Backdrop {
    texture: wgpu::Texture,
    tex: egui::TextureId,
    size: [u32; 2],
    loc: Location,
    view_generation: u64,
}

#[derive(Default)]
pub struct DisplayManager {
    engine_tex: Option<(egui::TextureId, u64)>,
    backdrop: Option<Backdrop>,
}

impl DisplayManager {
    /// Registriert (oder aktualisiert) die Engine-Textur bei egui. Rückgabe: Textur-ID.
    pub fn sync_engine_texture(&mut self, rs: &egui_wgpu::RenderState, img: &DisplayImage) -> egui::TextureId {
        match self.engine_tex {
            Some((id, g)) if g == img.generation => id,
            Some((id, _)) => {
                let view = img.texture.create_view(&wgpu::TextureViewDescriptor::default());
                rs.renderer.write().update_egui_texture_from_wgpu_texture(
                    &rs.device,
                    &view,
                    wgpu::FilterMode::Linear,
                    id,
                );
                self.engine_tex = Some((id, img.generation));
                id
            }
            None => {
                let view = img.texture.create_view(&wgpu::TextureViewDescriptor::default());
                let id = rs.renderer.write().register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear);
                self.engine_tex = Some((id, img.generation));
                id
            }
        }
    }

    /// Kopiert das aktuelle Engine-Bild als Unterlage (GPU-Kopie, kostet fast nichts).
    pub fn capture_backdrop(&mut self, rs: &egui_wgpu::RenderState, img: &DisplayImage, loc: &Location) {
        if !img.texture.usage().contains(wgpu::TextureUsages::COPY_SRC) || img.width == 0 || img.height == 0 {
            return;
        }
        let size = [img.width, img.height];
        let reuse = matches!(&self.backdrop, Some(b) if b.size == size);
        if !reuse {
            self.drop_backdrop(rs);
            let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("fz-app-unterlage"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: img.texture.format(),
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let tex = rs.renderer.write().register_native_texture(&rs.device, &view, wgpu::FilterMode::Linear);
            self.backdrop = Some(Backdrop { texture, tex, size, loc: loc.clone(), view_generation: 0 });
        }
        let b = self.backdrop.as_mut().expect("eben angelegt");
        let mut enc = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("fz-app-kopie") });
        enc.copy_texture_to_texture(
            img.texture.as_image_copy(),
            b.texture.as_image_copy(),
            wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        );
        rs.queue.submit([enc.finish()]);
        b.loc = loc.clone();
        b.view_generation = img.view_generation;
    }

    pub fn drop_backdrop(&mut self, rs: &egui_wgpu::RenderState) {
        if let Some(b) = self.backdrop.take() {
            rs.renderer.write().free_texture(&b.tex);
        }
    }

    pub fn backdrop(&self) -> Option<Shown> {
        self.backdrop.as_ref().map(|b| Shown {
            tex: b.tex,
            size: b.size,
            loc: b.loc.clone(),
            view_generation: b.view_generation,
        })
    }

    pub fn backdrop_generation(&self) -> Option<u64> {
        self.backdrop.as_ref().map(|b| b.view_generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fz_core::FormulaId;

    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn identity_transform() {
        let loc = Location::default_for(FormulaId::Mandelbrot);
        let c = image_corners(&loc, 16.0 / 9.0, &loc).unwrap();
        let a = 8.0 / 9.0;
        assert!(close(c[0], [-a, -0.5]));
        assert!(close(c[2], [a, 0.5]));
    }

    #[test]
    fn zoom_at_keeps_cursor_point_in_preview() {
        // Nach zoom_at muss der Punkt unter dem Cursor im alten Bild an derselben Bildschirmstelle liegen.
        let (w, h) = (1280u32, 720u32);
        for zoom in [0.0, 40.0, 400.0, 3000.0] {
            let old = Location::from_decimal(
                FormulaId::Mandelbrot,
                "-0.743643887037158704752191506114774",
                "0.131825904205311970493132056385139",
                zoom,
            )
            .unwrap();
            let mut cur = old.clone();
            let (px, py) = (300.0, 200.0);
            cur.zoom_at(px, py, 2.0, w, h);
            let c = image_corners(&old, w as f64 / h as f64, &cur).unwrap();
            // Bildschirmpunkt des Cursors (normiert) und seine Lage im alten Bild
            let sx = (px - w as f64 / 2.0) / h as f64;
            let sy = (py - h as f64 / 2.0) / h as f64;
            // Im alten Bild liegt der Cursor bei normiert (sx, sy); im Vorschaubild (2× vergrößert) muss er bei
            // TL + (sx + a/2, sy + 0.5) · 2 liegen.
            let a = w as f64 / h as f64 / 2.0;
            let mapped = [c[0][0] + (sx + a) * 2.0, c[0][1] + (sy + 0.5) * 2.0];
            assert!(close(mapped, [sx, sy]), "zoom {zoom}: {mapped:?} vs {:?}", [sx, sy]);
        }
    }

    #[test]
    fn pan_shifts_by_pixels_at_any_depth() {
        let (w, h) = (1280u32, 720u32);
        for zoom in [0.0, 100.0, 5000.0] {
            let old = Location::from_decimal(FormulaId::Mandelbrot, "-1.25", "0.02", zoom).unwrap();
            let mut cur = old.clone();
            cur.pan_pixels(72.0, -36.0, h); // Inhalt wandert 72 px nach links, 36 px nach unten
            let c = image_corners(&old, w as f64 / h as f64, &cur).unwrap();
            let a = w as f64 / h as f64 / 2.0;
            assert!(close(c[0], [-a - 0.1, -0.5 + 0.05]), "zoom {zoom}: {:?}", c[0]);
        }
    }

    #[test]
    fn rotation_is_respected() {
        let old = Location::default_for(FormulaId::Mandelbrot);
        let mut cur = old.clone();
        cur.rotation_deg = 90.0;
        let c = image_corners(&old, 16.0 / 9.0, &cur).unwrap();
        // Ansicht um 90° gegen den Uhrzeigersinn gedreht → altes Bild erscheint im Uhrzeigersinn gedreht
        let a = 8.0 / 9.0;
        // Ecke oben links (−a, +0.5 komplex) → rot(−90°) = (0.5, a) → Bildschirm (0.5, −a)
        assert!(close(c[0], [0.5, -a]), "{:?}", c[0]);
    }

    #[test]
    fn far_or_extreme_is_rejected() {
        let old = Location::default_for(FormulaId::Mandelbrot);
        let mut cur = old.clone();
        cur.zoom_log2 = 40.0;
        assert!(image_corners(&old, 1.0, &cur).is_none());
    }

    #[test]
    fn fit() {
        let r = fit_16_9(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 1000.0)), 16.0 / 9.0);
        assert_eq!(r.width(), 1000.0);
        assert_eq!(r.height(), 562.0);
        let z = fit_16_9(Rect::from_min_size(Pos2::ZERO, Vec2::ZERO), 16.0 / 9.0);
        assert_eq!(z.width(), 0.0);
    }
}
