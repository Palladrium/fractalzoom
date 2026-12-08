//! Rendern eines Ausschnitts (parallel über Zeilen, rayon-Pool mit 8 Threads).

use crate::cand::*;
use crate::cx::*;
use crate::expr::STACK;
use crate::num::Jx;
use rayon::prelude::*;

/// Ausschnitt: Mitte und Bildhöhe in der Ebene (Zoom Z ⇔ Höhe 4/Z, wie im Programm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub cx: f64,
    pub cy: f64,
    pub h: f64,
}

impl View {
    pub fn new(cx_: f64, cy: f64, h: f64) -> View {
        View { cx: cx_, cy, h }
    }
    #[inline]
    pub fn point(&self, w: usize, h: usize, x: f64, y: f64) -> Cx {
        let s = self.h / h as f64;
        cx(self.cx + (x + 0.5 - w as f64 / 2.0) * s, self.cy + (h as f64 / 2.0 - (y + 0.5)) * s)
    }
    pub fn zoom(&self) -> f64 {
        4.0 / self.h
    }
    pub fn fmt(&self) -> String {
        format!("{:.17e},{:.17e},{:.6e}", self.cx, self.cy, self.h)
    }
    pub fn parse(s: &str) -> Option<View> {
        let p: Vec<f64> = s.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        if p.len() == 3 { Some(View::new(p[0], p[1], p[2])) } else { None }
    }
}

pub struct Raw {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Px>,
}

pub fn render(cc: &Compiled, view: &View, w: usize, h: usize, mi: u32, de: bool) -> Raw {
    let s = view.h / h as f64;
    let rows: Vec<Vec<Px>> = (0..h)
        .into_par_iter()
        .map(|y| {
            let mut stc = [ZERO; STACK];
            let mut stj = [Jx::default(); STACK];
            (0..w)
                .map(|x| {
                    let p = view.point(w, h, x as f64, y as f64);
                    match cc {
                        Compiled::Esc(e) => {
                            if de {
                                esc_pixel::<Jx>(e, Jx { v: p, j: [s, 0.0, 0.0, s] }, mi, &mut stj)
                            } else {
                                esc_pixel::<Cx>(e, p, mi, &mut stc)
                            }
                        }
                        Compiled::Root(r) => root_pixel(r, p, mi),
                        Compiled::Lyap(l) => lyap_pixel(l, p, mi),
                    }
                })
                .collect()
        })
        .collect();
    Raw { w, h, px: rows.concat() }
}

/// Ordnet konvergierten Pixeln einen Wurzelindex zu (Clusterung der End-z). `roots` wird über
/// Zoomstufen weitergegeben, damit gleiche Wurzeln gleiche Farben behalten.
pub fn assign_roots(raw: &mut Raw, roots: &mut Vec<Cx>) {
    for p in raw.px.iter_mut() {
        if p.flags & CONV == 0 {
            continue;
        }
        let z = cx(p.zf[0] as f64, p.zf[1] as f64);
        let tol = 1e-3 * z.abs().max(1.0);
        let mut found = None;
        for (i, r) in roots.iter().enumerate() {
            if (*r - z).abs() < tol {
                found = Some(i);
                break;
            }
        }
        let idx = match found {
            Some(i) => i,
            None => {
                if roots.len() < 64 {
                    roots.push(z);
                    roots.len() - 1
                } else {
                    63
                }
            }
        };
        p.root = idx as u8;
    }
}
