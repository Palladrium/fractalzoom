//! Bewertung eines Kandidaten: automatischer Bildausschnitt, Detailstellen in mehreren Tiefen,
//! Metriken, Gesamtpunktzahl, Vorschaustreifen.

use crate::cand::*;
use crate::color::*;
use crate::cx::*;
use crate::img::Rgb;
use crate::metrics::*;
use crate::render::*;
use std::path::Path;
use std::time::Instant;

pub const TW: usize = 240;
pub const TH: usize = 136;

#[derive(Clone, Debug, Default)]
pub struct Res {
    pub id: String,
    pub fam: String,
    pub formula: String,
    pub note: String,
    pub degree: f64,
    pub status: String,
    /// Übersicht, Zoom 10, 10³, 10⁶ (relativ zur Übersicht)
    pub views: [Option<View>; 4],
    pub m: [Metrics; 4],
    pub q: [f64; 4],
    pub stab: f64,
    pub mism: f64,
    pub score: f64,
    pub secs: f64,
}

pub const ZOOM_LEVELS: [f64; 4] = [1.0, 10.0, 1e3, 1e6];

/// Iterationen für eine relative Zoomstufe.
pub fn mi_for(c: &Cand, zoom_rel: f64) -> u32 {
    let l = zoom_rel.max(1.0).log10();
    match c.spec {
        Spec::Esc(_) => (c.mi as f64 * (1.0 + 0.6 * l)) as u32,
        Spec::Root(_) => (c.mi as f64 * (1.0 + 0.3 * l)) as u32,
        Spec::Lyap(_) => c.mi,
    }
}

/// Wählt einen Ausschnitt, der die Struktur umfasst.
pub fn autoframe(cc: &Compiled, c: &Cand) -> Option<View> {
    let mut v = View::new(c.center.0, c.center.1, c.base_h);
    if c.fixed_view {
        return Some(v);
    }
    let (w, h) = (192usize, 108usize);
    for attempt in 0..5 {
        let raw = render(cc, &v, w, h, mi_for(c, 1.0).min(400), false);
        let em = edge_map(&raw);
        let interesting = |i: usize| -> bool {
            let p = &raw.px[i];
            if p.flags & LYAP != 0 {
                return true;
            }
            em[i] || p.flags & (ESC | CONV) == 0
        };
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if interesting(y * w + x) {
                    xs.push(x);
                    ys.push(y);
                }
            }
        }
        if xs.is_empty() {
            if attempt == 0 {
                // vielleicht sehr klein: einmal hineinzoomen
                v.h /= 4.0;
                continue;
            }
            return None;
        }
        let frac = xs.len() as f64 / (w * h) as f64;
        xs.sort_unstable();
        ys.sort_unstable();
        let q = |a: &Vec<usize>, f: f64| a[((a.len() - 1) as f64 * f) as usize];
        let (x0, x1, y0, y1) = (q(&xs, 0.005), q(&xs, 0.995), q(&ys, 0.005), q(&ys, 0.995));
        let touches = x0 <= 1 || x1 >= w - 2 || y0 <= 1 || y1 >= h - 2;
        if touches && frac > 0.02 && attempt < 4 && v.h < 40.0 {
            v.h *= 2.5;
            continue;
        }
        if frac > 0.97 {
            // alles Innen: herauszoomen hat nicht geholfen
            return Some(v);
        }
        let p0 = v.point(w, h, x0 as f64, y1 as f64);
        let p1 = v.point(w, h, x1 as f64, y0 as f64);
        let bw = (p1.re - p0.re).abs() + 2.0 * v.h / h as f64;
        let bh = (p1.im - p0.im).abs() + 2.0 * v.h / h as f64;
        let nh = (bh.max(bw * 9.0 / 16.0) * 1.12).max(v.h * 0.02);
        return Some(View::new(0.5 * (p0.re + p1.re), 0.5 * (p0.im + p1.im), nh.min(v.h)));
    }
    Some(v)
}

/// Sucht eine Stelle mit viel Randstruktur (Fenstergröße = 1/10 der Breite, Zoomschritt 10).
pub fn find_spot(raw: &Raw) -> Option<(f64, f64)> {
    let (w, h) = (raw.w, raw.h);
    let e = edge_map(raw);
    let ws = (w / 10).max(5);
    // Integralbilder
    let mut ie = vec![0u32; (w + 1) * (h + 1)];
    let mut ii = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        for x in 0..w {
            let p = &raw.px[y * w + x];
            let a = (y + 1) * (w + 1) + x + 1;
            ie[a] = e[y * w + x] as u32 + ie[a - 1] + ie[a - (w + 1)] - ie[a - (w + 2)];
            ii[a] = (class(p) != 0) as u32 + ii[a - 1] + ii[a - (w + 1)] - ii[a - (w + 2)];
        }
    }
    // Strukturtensor (Streifen meiden)
    let g = grad_field(raw);
    let mut gxx = vec![0f64; (w + 1) * (h + 1)];
    let mut gyy = vec![0f64; (w + 1) * (h + 1)];
    let mut gxy = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        for x in 0..w {
            let (gx, gy) = g[y * w + x];
            let a = (y + 1) * (w + 1) + x + 1;
            gxx[a] = gx * gx + gxx[a - 1] + gxx[a - (w + 1)] - gxx[a - (w + 2)];
            gyy[a] = gy * gy + gyy[a - 1] + gyy[a - (w + 1)] - gyy[a - (w + 2)];
            gxy[a] = gx * gy + gxy[a - 1] + gxy[a - (w + 1)] - gxy[a - (w + 2)];
        }
    }
    let fsum = |t: &Vec<f64>, x0: usize, y0: usize, x1: usize, y1: usize| -> f64 {
        t[y1 * (w + 1) + x1] + t[y0 * (w + 1) + x0] - t[y0 * (w + 1) + x1] - t[y1 * (w + 1) + x0]
    };
    let sum = |t: &Vec<u32>, x0: usize, y0: usize, x1: usize, y1: usize| -> f64 {
        (t[y1 * (w + 1) + x1] + t[y0 * (w + 1) + x0]) as f64 - (t[y0 * (w + 1) + x1] + t[y1 * (w + 1) + x0]) as f64
    };
    let mut best: Option<(f64, usize, usize)> = None;
    let area = (ws * ws) as f64;
    for y0 in (h * 5 / 100)..=(h * 95 / 100).saturating_sub(ws) {
        for x0 in (w * 5 / 100)..=(w * 95 / 100).saturating_sub(ws) {
            let ec = sum(&ie, x0, y0, x0 + ws, y0 + ws);
            if ec < 3.0 {
                continue;
            }
            let f = sum(&ii, x0, y0, x0 + ws, y0 + ws) / area;
            let mix = 4.0 * f * (1.0 - f);
            let cxp = (x0 as f64 + ws as f64 / 2.0) / w as f64 - 0.5;
            let cyp = (y0 as f64 + ws as f64 / 2.0) / h as f64 - 0.5;
            let central = 1.0 - 0.4 * (cxp * cxp + cyp * cyp).sqrt();
            let (cx0, cy0) = (x0.saturating_sub(ws / 2), y0.saturating_sub(ws / 2));
            let (cx1, cy1) = ((x0 + ws + ws / 2).min(w), (y0 + ws + ws / 2).min(h));
            let k = coh(fsum(&gxx, cx0, cy0, cx1, cy1), fsum(&gyy, cx0, cy0, cx1, cy1), fsum(&gxy, cx0, cy0, cx1, cy1));
            let s = ec.min(area * 0.35) * (0.35 + mix) * central * (1.0 - 0.85 * k * k);
            if best.is_none_or(|b| s > b.0) {
                best = Some((s, x0, y0));
            }
        }
    }
    best.map(|(_, x0, y0)| (x0 as f64 + ws as f64 / 2.0 - 0.5, y0 as f64 + ws as f64 / 2.0 - 0.5))
}

pub fn default_coloring() -> Coloring {
    Coloring::default()
}

/// Bewertet einen Kandidaten; schreibt den Vorschaustreifen nach `thumbs/<id>.png`.
pub fn evaluate(c: &Cand, out: &Path) -> Res {
    let t0 = Instant::now();
    let mut r = Res { id: c.id.clone(), fam: c.fam.clone(), formula: c.formula(), note: c.note.clone(), ..Default::default() };
    let cc = c.compile();
    r.degree = cc.degree();
    let col = default_coloring();
    let Some(v0) = autoframe(&cc, c) else {
        r.status = "leer".into();
        r.secs = t0.elapsed().as_secs_f64();
        return r;
    };
    r.views[0] = Some(v0);
    let mut roots: Vec<Cx> = Vec::new();
    let mut r0 = render(&cc, &v0, TW, TH, mi_for(c, 1.0), false);
    assign_roots(&mut r0, &mut roots);
    let rgb0 = colorize(&r0, &col);
    r.m[0] = metrics(&r0, &rgb0);
    r.q[0] = img_q(&r.m[0]);
    let mut tiles: Vec<Rgb> = vec![Rgb { w: TW, h: TH, d: rgb0 }];
    // Stabilität: halbe Auflösung gegen volle
    let mut rh = render(&cc, &v0, TW / 2, TH / 2, mi_for(c, 1.0), false);
    assign_roots(&mut rh, &mut roots);
    r.mism = mismatch(&rh, &r0);
    let instab = r.mism / (r.m[0].edge + 0.002);
    r.stab = (1.6 - instab).clamp(0.15, 1.0);
    if r.m[0].edge < 0.002 {
        r.status = "flach".into();
    } else {
        // Zoomkette
        let mut v = v0;
        let mut cur = r0;
        let mut level = 1usize;
        for step in 1..=6 {
            let Some((sx, sy)) = find_spot(&cur) else { break };
            let p = v.point(cur.w, cur.h, sx, sy);
            v = View::new(p.re, p.im, v.h / 10.0);
            let zrel = v0.h / v.h;
            let record = matches!(step, 1 | 3 | 6);
            let (w, h) = if record { (TW, TH) } else { (128, 72) };
            let mut raw = render(&cc, &v, w, h, mi_for(c, zrel), false);
            assign_roots(&mut raw, &mut roots);
            if record {
                let rgb = colorize(&raw, &col);
                r.views[level] = Some(v);
                r.m[level] = metrics(&raw, &rgb);
                r.q[level] = img_q(&r.m[level]);
                tiles.push(Rgb { w: TW, h: TH, d: rgb });
                level += 1;
            }
            cur = raw;
        }
        r.status = if level == 4 { "ok".into() } else { format!("tiefe{}", level - 1) };
    }
    let ql = (r.q[1] + r.q[2] + r.q[3]) / 3.0;
    r.score = 100.0 * (0.4 * r.q[0] + 0.6 * ql) * r.stab;
    r.secs = t0.elapsed().as_secs_f64();
    // Vorschaustreifen
    let lab = 18;
    let mut strip = Rgb::new(TW * 4 + 6, TH + lab, [20, 20, 24]);
    for (i, t) in tiles.iter().enumerate() {
        strip.blit(t, i * (TW + 2), lab);
    }
    let txt = format!("{} S={:.1} Q={:.2}/{:.2}/{:.2}/{:.2} ST={:.2} D={}", r.id, r.score, r.q[0], r.q[1], r.q[2], r.q[3], r.stab, r.degree);
    strip.text(4, 4, 2, &txt, [235, 235, 235]);
    strip.save(&out.join("thumbs").join(format!("{}.png", sanitize(&r.id))));
    r
}

pub fn sanitize(id: &str) -> String {
    id.chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' { ch } else { '_' }).collect()
}

pub fn tsv_header() -> String {
    [
        "id", "fam", "score", "q0", "q1", "q2", "q3", "stab", "mism", "edge0", "dim0", "ent0", "spk0", "comp0", "sym0", "int0", "colr0",
        "edge3", "dim3", "spk3", "degree", "status", "secs", "view0", "view1", "view2", "view3", "formula", "note", "aniso0", "aniso3",
    ]
    .join("\t")
}

pub fn tsv_line(r: &Res) -> String {
    let vf = |v: &Option<View>| v.map(|v| v.fmt()).unwrap_or_else(|| "-".into());
    let m0 = &r.m[0];
    let m3 = &r.m[3];
    format!(
        "{}\t{}\t{:.2}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.4}\t{:.4}\t{:.3}\t{:.3}\t{:.4}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.4}\t{:.3}\t{:.4}\t{}\t{}\t{:.2}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}",
        r.id, r.fam, r.score, r.q[0], r.q[1], r.q[2], r.q[3], r.stab, r.mism, m0.edge, m0.dim, m0.ent, m0.speckle, m0.comp, m0.sym, m0.int, m0.colr,
        m3.edge, m3.dim, m3.speckle, r.degree, r.status, r.secs, vf(&r.views[0]), vf(&r.views[1]), vf(&r.views[2]), vf(&r.views[3]),
        r.formula.replace('\t', " "), r.note.replace('\t', " "), m0.aniso, m3.aniso
    )
}

/// Eine Zeile der Ergebnistabelle (geparst).
#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub fam: String,
    pub score: f64,
    pub cols: Vec<String>,
    pub views: [Option<View>; 4],
}

pub fn read_tsv(p: &Path) -> Vec<Row> {
    let s = std::fs::read_to_string(p).unwrap_or_default();
    let mut rows: Vec<Row> = Vec::new();
    for line in s.lines() {
        if line.starts_with("id\t") || line.trim().is_empty() {
            continue;
        }
        let cols: Vec<String> = line.split('\t').map(|x| x.to_string()).collect();
        if cols.len() < 27 {
            continue;
        }
        let v = |i: usize| View::parse(&cols[i]);
        let row = Row { id: cols[0].clone(), fam: cols[1].clone(), score: cols[2].parse().unwrap_or(0.0), views: [v(23), v(24), v(25), v(26)], cols };
        // spätere Zeilen ersetzen frühere (erneute Läufe)
        if let Some(pos) = rows.iter().position(|r| r.id == row.id) {
            rows[pos] = row;
        } else {
            rows.push(row);
        }
    }
    rows
}
