//! P4-C3 (Welle C): Grundwahrheit, Prüfling und Orte der Klassen K6 (zwei Zustandsregister:
//! Phoenix, Manowar, Spider, Fibonacci-Mandelbrot, Fibonacci-Celtic) und K8 (Barnsley I/II/III,
//! Sierpiński) für `deepcheck`.
//!
//! - [`TwoTruth`]: direkte Iteration nach `docs/spec/formeln.md` §3 in Festkomma (`fz_num::CFixed`,
//!   zwei Register), unabhängig von `fz_core::hp_two`; mit Rauschen je Schritt (Test
//!   „f64-begrenzt“). Sierpiński: Festkomma-Iteration der Spezifikation (Verdoppeln, −1).
//! - [`render_two`]: Deep-Weg K6/K8 (`fz_core::render::delta_two`) mit Detektor Σ und
//!   Nachreferenzen; [`render_two_fast`]: wie in der App (Detektor nur, wo die Formel ihn braucht);
//!   [`render_two_plain`]: ohne Detektor und ohne Nachreferenzen (eine Referenz, Plan §10 E4);
//!   [`render_sierpinski`]: Bitalgorithmus.
//! - [`autozoom_two`]: Auto-Zoom (§9 Punkt 1) auf das entkommene Pixel mit dem größten `n + frac`
//!   am Rand zum Inneren.

// `!(a <= b)` ist Absicht: NaN gilt als entkommen.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use super::*;
use fz_core::render::{SierpinskiContext, TwoContext, TwoOptions, sierpinski_tile, two_tile};
use fz_num::{CFixed, Elem};

/// Formeln dieses Teils.
pub fn handles(f: FormulaId) -> bool {
    use FormulaId as F;
    matches!(
        f,
        F::Phoenix | F::Manowar | F::Spider | F::FibonacciMandelbrot | F::FibonacciCeltic | F::Barnsley1 | F::Barnsley2 | F::Barnsley3 | F::Sierpinski
    )
}

/// Grundwahrheit K6/K8.
pub struct TwoTruth {
    f: FormulaId,
    params: [f64; 4],
    loc: Location,
    julia: bool,
}

impl TwoTruth {
    pub fn for_location(loc: &Location) -> Option<TwoTruth> {
        let f = loc.formula;
        if !handles(f) {
            return None;
        }
        let julia = loc.julia.is_some() && f.info().julia_capable;
        Some(TwoTruth { f, params: loc.params, loc: loc.clone(), julia })
    }

    /// Sierpiński in Festkomma (Spezifikation, exakt).
    fn sierpinski(&self, cx: &Fixed, cy: &Fixed, max_iter: u64) -> Outcome {
        let bits = 64 * cx.frac() as u32;
        let (mut x, mut y) = (cx.to_ibig(bits), cy.to_ibig(bits));
        let one = IBig::ONE << bits as usize;
        let half = IBig::ONE << (bits as usize - 1);
        for n in 0..=max_iter {
            // |z|² > 127: f64-Näherung, nahe der Grenze exakt
            let (a, b) = (fz_core::location::fixed_to_f64(&x, bits), fz_core::location::fixed_to_f64(&y, bits));
            let q = a * a + b * b;
            let esc = if (q - 127.0).abs() < 1e-6 {
                &x * &x + &y * &y > (IBig::from(127) << (2 * bits as usize))
            } else {
                !(q <= 127.0)
            };
            if esc {
                return Outcome::Escaped(n);
            }
            if n == max_iter {
                break;
            }
            if y > half {
                x = &x << 1usize;
                y = (&y << 1usize) - &one;
            } else if x > half {
                x = (&x << 1usize) - &one;
                y = &y << 1usize;
            } else {
                x = &x << 1usize;
                y = &y << 1usize;
            }
        }
        Outcome::Interior
    }
}

fn mag2(z: &CFixed) -> f64 {
    let (a, b) = z.to_f64();
    a * a + b * b
}

impl Truth for TwoTruth {
    fn run_noisy(&self, cx: &Fixed, cy: &Fixed, max_iter: u64, noise: Option<Noise>) -> Option<Outcome> {
        use FormulaId as F;
        if self.f == F::Sierpinski {
            return if noise.is_some() { None } else { Some(self.sierpinski(cx, cy, max_iter)) };
        }
        let fr = cx.frac();
        let bits = 64 * fr as u32;
        let mut e = Elem::new(fr);
        let p = CFixed::new(cx.clone(), cy.clone());
        let zero = CFixed::zero(fr);
        let one = CFixed::from_f64(1.0, 0.0, fr);
        let (mut z, mut w, c) = if self.julia {
            let (re, im) = self.loc.julia_fixed(bits).expect("Julia-Parameter");
            let c = CFixed::new(Fixed::from_ibig(&re, bits, fr), Fixed::from_ibig(&im, bits, fr));
            let w = if matches!(self.f, F::FibonacciMandelbrot | F::FibonacciCeltic) { p.clone() } else { zero.clone() };
            (p, w, c)
        } else {
            match self.f {
                F::Spider => (zero.clone(), p.clone(), p),
                F::Barnsley1 | F::Barnsley2 | F::Barnsley3 => (p.clone(), zero.clone(), p),
                F::FibonacciMandelbrot | F::FibonacciCeltic => {
                    (CFixed::from_f64(self.params[0], 0.0, fr), CFixed::from_f64(self.params[1], 0.0, fr), p)
                }
                _ => (zero.clone(), zero.clone(), p),
            }
        };
        let pp = match self.f {
            F::Manowar => CFixed::from_f64(1.0, 0.0, fr),
            _ => CFixed::from_f64(self.params[0], self.params[1], fr),
        };
        let r = self.f.info().bailout;
        let r2 = r * r;
        let mut state = noise.map_or(0, |nz| nz.seed);
        let mut tmp = Fixed::zero(fr);
        let mut n = 0u64;
        loop {
            if !(mag2(&z) <= r2) {
                return Some(Outcome::Escaped(n));
            }
            if n >= max_iter {
                return Some(Outcome::Interior);
            }
            let (zn, wn) = match self.f {
                F::Phoenix | F::Manowar => (e.csqr(&z).add(&c).add(&e.cmul(&pp, &w)), z.clone()),
                F::Spider => {
                    let zn = e.csqr(&z).add(&w);
                    let mut h = w.clone();
                    h.scale2(-1);
                    let wn = h.add(&zn);
                    (zn, wn)
                }
                F::FibonacciMandelbrot => (e.cmul(&z, &w).add(&c), z.clone()),
                F::FibonacciCeltic => {
                    let q = e.cmul(&z, &w);
                    let mut re = q.re.clone();
                    re.make_abs();
                    (CFixed::new(re, q.im).add(&c), z.clone())
                }
                F::Barnsley1 => {
                    let s = if z.re.is_negative() { z.add(&one) } else { z.sub(&one) };
                    (e.cmul(&s, &c), w.clone())
                }
                F::Barnsley2 => {
                    // Re z·Im c + Re c·Im z ≥ 0
                    let im = e.mul(&z.re, &c.im).add(&e.mul(&c.re, &z.im));
                    let s = if im.is_negative() { z.add(&one) } else { z.sub(&one) };
                    (e.cmul(&s, &c), w.clone())
                }
                F::Barnsley3 => {
                    let mut t = e.csqr(&z).sub(&one);
                    if z.re.is_negative() || z.re.is_zero() {
                        t = t.add(&CFixed::new(e.mul(&c.re, &z.re), e.mul(&c.im, &z.re)));
                    }
                    (t, w.clone())
                }
                _ => unreachable!(),
            };
            z = zn;
            w = wn;
            if let Some(nz) = noise {
                add_noise(&mut z.re, &mut tmp, &mut state, nz.shift);
                add_noise(&mut z.im, &mut tmp, &mut state, nz.shift);
                add_noise(&mut w.re, &mut tmp, &mut state, nz.shift);
                add_noise(&mut w.im, &mut tmp, &mut state, nz.shift);
            }
            n += 1;
        }
    }
}

fn two_frame_render(loc: &Location, w: u32, h: u32, opts: TwoOptions, label: &str) -> (RawImage, String, usize) {
    let cancel = AtomicBool::new(false);
    let frame = FrameSpec::new(loc, w, h);
    let r = reference::auto_reference(&frame, &AutoOptions::default(), &cancel, &no_progress).expect("Referenz");
    let set = r.generic.clone().expect("Referenzsatz");
    let len = set.tracks[0].z.len();
    let ctx = TwoContext::new(&frame, set, opts);
    let (img, _) = two_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    let (refs, rep) = ctx.reference_stats();
    (img, format!("{}{label} ({refs} Ref., {rep} nachger.)", ctx.number_label()), len)
}

/// Prüfling: Deep-Weg K6/K8 mit Detektor und Nachreferenzen.
pub fn render_two(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    if loc.formula == FormulaId::Sierpinski {
        return render_sierpinski(loc, w, h);
    }
    two_frame_render(loc, w, h, TwoOptions { detect: Some(true), ..Default::default() }, "")
}

/// Prüfling: wie in der App (Detektor und Nachreferenzen nur, wo die Formel sie braucht).
pub fn render_two_fast(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    if loc.formula == FormulaId::Sierpinski {
        return render_sierpinski(loc, w, h);
    }
    two_frame_render(loc, w, h, TwoOptions::default(), " App")
}

/// Prüfling: eine Referenz, ohne Detektor und Nachreferenzen (wie E4).
pub fn render_two_plain(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    if loc.formula == FormulaId::Sierpinski {
        return render_sierpinski(loc, w, h);
    }
    two_frame_render(loc, w, h, TwoOptions { detect: Some(false), rereference: false, ..Default::default() }, " 1 Ref.")
}

/// Prüfling: Sierpiński-Bitalgorithmus.
pub fn render_sierpinski(loc: &Location, w: u32, h: u32) -> (RawImage, String, usize) {
    let cancel = AtomicBool::new(false);
    let frame = FrameSpec::new(loc, w, h);
    let ctx = SierpinskiContext::new(&frame);
    let (img, _) = sierpinski_tile(&ctx, &frame.full_tile(), &cancel, &no_progress).expect("Kachel");
    (img, ctx.number_label().to_string(), 0)
}

/// Auto-Zoom für K6/K8 (wie [`super::autozoom`], mit dem eigenen Prüfling): auf das entkommene Pixel
/// mit dem größten `n + frac` am Rand zum Inneren zentrieren, je Stufe × 2^`step`; `max_iter`
/// verdoppeln (bis `cap`), wenn mehr als die Hälfte innen liegt oder das beste Pixel nahe der Grenze
/// entkommt.
pub fn autozoom_two(start: &Location, targets: &[f64], cap: u64, step: f64) -> Vec<Location> {
    let mut loc = start.clone();
    let (w, h) = (48u32, 27u32);
    let mut out = Vec::new();
    for &target in targets {
        let mut guard = 0;
        let mut flat_moves = 0u32;
        while loc.zoom_log2 < target - 1e-9 && guard < 800 {
            guard += 1;
            let (img, _, _) = render_two_plain(&loc, w, h);
            let st = IterStats::from_raw(&img);
            if st.interior_fraction > 0.5 && loc.max_iter < cap {
                loc.max_iter = (loc.max_iter * 2).min(cap);
                continue;
            }
            let interior = |x: i64, y: i64| {
                x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && img.get(x as u32, y as u32).flags & flags::INTERIOR != 0
            };
            let at_boundary = |x: u32, y: u32| {
                let (x, y) = (x as i64, y as i64);
                interior(x - 1, y) || interior(x + 1, y) || interior(x, y - 1) || interior(x, y + 1)
            };
            let capped = |p: &RawPixel| loc.max_iter >= cap && p.n as u64 * 2 >= loc.max_iter;
            let any_b = (0..h).any(|y| (0..w).any(|x| {
                let p = img.get(x, y);
                p.flags & flags::ESCAPED != 0 && !capped(&p) && at_boundary(x, y)
            }));
            let mut best: Option<(f64, f64, u32, u32, u32)> = None;
            let mut cands: Vec<(f64, f64, u32, u32, u32)> = Vec::new();
            let (mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY);
            for y in 0..h {
                for x in 0..w {
                    let p = img.get(x, y);
                    if p.flags & flags::ESCAPED == 0 {
                        continue;
                    }
                    let v = p.n as f64 + p.frac as f64;
                    vmin = vmin.min(v);
                    vmax = vmax.max(v);
                    if capped(&p) || (any_b && !at_boundary(x, y)) {
                        continue;
                    }
                    let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0);
                    if best.is_none_or(|(bv, bd, _, _, _)| v > bv || (v == bv && d < bd)) {
                        best = Some((v, d, p.n, x, y));
                    }
                    cands.push((v, d, p.n, x, y));
                }
            }
            // FZ_PICK=q (0..1): statt des tiefsten Pixels das Quantil q der Randpixel (meidet die
            // langsam entkommenden, entarteten Gebiete)
            if let Some(q) = std::env::var("FZ_PICK").ok().and_then(|v| v.parse::<f64>().ok())
                && !cands.is_empty()
            {
                cands.sort_by(|a, b| a.0.total_cmp(&b.0));
                let i = ((cands.len() - 1) as f64 * q.clamp(0.0, 1.0)).round() as usize;
                best = Some(cands[i]);
            }
            // FZ_ISLANDS=1: kleine Inseln (Minibrots, ganz im Bild) bevorzugen
            if std::env::var("FZ_ISLANDS").is_ok_and(|v| v == "1")
                && let Some((ix, iy)) = smallest_island(&img, w, h)
            {
                loc.center_on_pixel(ix, iy, w, h);
                let s = (target - loc.zoom_log2).min(step);
                loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, s.exp2(), w, h);
                continue;
            }
            let Some((_, _, bn, x, y)) = best else {
                if loc.max_iter < cap {
                    loc.max_iter = (loc.max_iter * 2).min(cap);
                } else {
                    loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 1.0 / 16.0, w, h);
                }
                continue;
            };
            if bn as u64 * 20 >= loc.max_iter * 19 && loc.max_iter < cap {
                loc.max_iter = (loc.max_iter * 2).min(cap);
                continue;
            }
            loc.center_on_pixel(x as f64 + 0.5, y as f64 + 0.5, w, h);
            let flat = st.interior_fraction == 0.0 && vmax - vmin < 3.0;
            if flat {
                flat_moves += 1;
                if flat_moves.is_multiple_of(24) {
                    loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, 1.0 / 16.0, w, h);
                }
                continue;
            }
            flat_moves = 0;
            let s = (target - loc.zoom_log2).min(step);
            loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, s.exp2(), w, h);
        }
        out.push(loc.clone());
    }
    out
}

/// Ort als Textzeile (Formel, Mitte, Zoom, Iterationen, Julia-Parameter, Formelparameter).
pub fn two_spot_line(loc: &Location) -> String {
    let (re, im) = loc.center_decimal();
    let (jr, ji) = loc.julia.map_or(("-".to_string(), "-".to_string()), |(a, b)| (format!("{a}"), format!("{b}")));
    format!("{} {re} {im} {:.1} {} {jr} {ji} {} {}", loc.formula.key(), loc.zoom_log2, loc.max_iter, loc.params[0], loc.params[1])
}

/// Ort aus Kommandozeilenargumenten `<formel> <re> <im> <zoom_log2> <max_iter> [jre jim] [p0 p1]`.
pub fn location_from_args(a: &[String]) -> Location {
    let f = FormulaId::all().find(|f| f.key() == a[0]).expect("Formel");
    let mut loc = Location::from_decimal(f, &a[1], &a[2], a[3].parse().expect("zoom_log2")).expect("Ort");
    loc.max_iter = a[4].parse().expect("max_iter");
    loc.julia = None;
    if let (Some(x), Some(y)) = (a.get(5), a.get(6))
        && x != "-"
    {
        loc.julia = Some((x.parse().expect("Julia re"), y.parse().expect("Julia im")));
    }
    if let (Some(x), Some(y)) = (a.get(7), a.get(8)) {
        loc.params[0] = x.parse().expect("p0");
        loc.params[1] = y.parse().expect("p1");
    }
    loc
}

/// Vorschaubild (PNG, einfache Färbung nach `n + frac`, innen schwarz) eines Orts über den
/// K6/K8-Weg wie in der App; zum Suchen von Orten.
pub fn write_png(loc: &Location, w: u32, h: u32, path: &str) {
    let (img, mode, _) = render_two_fast(loc, w, h);
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in &img.pixels {
        if p.flags & flags::ESCAPED == 0 {
            rgb.extend_from_slice(&[0, 0, 0]);
            continue;
        }
        let v = (p.n as f64 + p.frac as f64 + 1.0).ln() * 1.7;
        let c = |o: f64| ((0.5 + 0.5 * (v + o).cos()) * 255.0) as u8;
        let mut px = [c(0.0), c(2.1), c(4.2)];
        if p.flags & flags::APPROX != 0 {
            px = [255, 0, 255];
        }
        rgb.extend_from_slice(&px);
    }
    let file = std::fs::File::create(path).expect("Datei");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().expect("PNG").write_image_data(&rgb).expect("PNG");
    let st = IterStats::from_raw(&img);
    eprintln!("{path}: {mode}, innen {:.1} %", st.interior_fraction * 100.0);
}

/// Schwerpunkt (Pixelkoordinaten) der kleinsten Innen-Insel, die den Bildrand nicht berührt und
/// höchstens 1/8 des Bildes einnimmt (Minibrot-Kette).
fn smallest_island(img: &RawImage, w: u32, h: u32) -> Option<(f64, f64)> {
    let inside = |x: u32, y: u32| img.get(x, y).flags & flags::INTERIOR != 0;
    let mut seen = vec![false; (w * h) as usize];
    let mut best: Option<(usize, f64, f64)> = None;
    for y0 in 0..h {
        for x0 in 0..w {
            if seen[(y0 * w + x0) as usize] || !inside(x0, y0) {
                continue;
            }
            let mut stack = vec![(x0, y0)];
            seen[(y0 * w + x0) as usize] = true;
            let (mut cnt, mut sx, mut sy, mut border) = (0usize, 0.0, 0.0, false);
            while let Some((x, y)) = stack.pop() {
                cnt += 1;
                sx += x as f64 + 0.5;
                sy += y as f64 + 0.5;
                if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                    border = true;
                }
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let (nx, ny) = (nx as u32, ny as u32);
                    let k = (ny * w + nx) as usize;
                    if !seen[k] && inside(nx, ny) {
                        seen[k] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            if !border && cnt * 8 <= (w * h) as usize && best.is_none_or(|b| cnt < b.0) {
                best = Some((cnt, sx / cnt as f64, sy / cnt as f64));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}
