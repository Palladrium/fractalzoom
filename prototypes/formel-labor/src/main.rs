#![allow(dead_code)]
//! P9 Formel-Labor: neue Fraktalformeln erzeugen, im Look des Programms rendern, bewerten.
//!
//! Befehle (alle Ausgaben unter einem Arbeitsordner DIR):
//!   list [FILTER]                         Kandidaten auflisten
//!   screen DIR [FILTER]                   bewerten → DIR/results.tsv, DIR/thumbs/*.png
//!   evolve DIR SEEDS KIDS [FAMFILTER]     Mutanten der besten Fluchtzeit-Kandidaten bewerten
//!   sheet DIR NAME [--top N] [--ids a,b] [--fam F] [--per N]   Kontaktbögen aus Vorschaustreifen
//!   final DIR ID [Optionen]               Galeriebilder (siehe `parse_final`)
//!   contact DIR OUT.png ID[,ID...]        Kontaktbogen aus Finalbildern

mod cand;
mod color;
mod cx;
mod eval;
mod expr;
mod families;
mod img;
mod metrics;
mod num;
mod render;

use cand::*;
use color::*;
use eval::*;
use img::Rgb;
use render::*;
use std::io::Write;
use std::path::{Path, PathBuf};

fn main() {
    rayon::ThreadPoolBuilder::new().num_threads(8).build_global().expect("Thread-Pool");
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Befehle: list | screen | evolve | sheet | final | contact");
        return;
    }
    match args[1].as_str() {
        "list" => {
            let filt = args.get(2).cloned().unwrap_or_default();
            let all = families::all();
            let mut n = 0;
            for c in all.iter().filter(|c| c.id.contains(&filt) || c.fam == filt) {
                println!("{}\t{}\t{}", c.id, c.formula(), c.note);
                n += 1;
            }
            eprintln!("{n} Kandidaten (gesamt {})", all.len());
        }
        "screen" => {
            let dir = PathBuf::from(&args[2]);
            let filt = args.get(3).cloned().unwrap_or_default();
            let all = families::all();
            let list: Vec<Cand> = all.into_iter().filter(|c| filt.is_empty() || filt.split(',').any(|f| c.id.starts_with(f) || c.fam == f)).collect();
            screen(&dir, &list);
        }
        "evolve" => {
            let dir = PathBuf::from(&args[2]);
            let seeds: usize = args[3].parse().unwrap();
            let kids: u64 = args[4].parse().unwrap();
            let famf = args.get(5).cloned().unwrap_or_default();
            let base = families::all();
            let mut rows = read_tsv(&dir.join("results.tsv"));
            rows.sort_by(|a, b| b.score.total_cmp(&a.score));
            let mut list = Vec::new();
            let mut taken = 0;
            for r in rows.iter() {
                if taken >= seeds {
                    break;
                }
                if !famf.is_empty() && !famf.split(',').any(|f| r.fam.contains(f)) {
                    continue;
                }
                let Some(c) = families::by_id(&r.id, &base) else { continue };
                if !matches!(c.spec, Spec::Esc(_)) || c.fam == "HYB" {
                    continue;
                }
                taken += 1;
                for k in 1..=kids {
                    if let Some(m) = families::mutant(&c, k, &r.id) {
                        if !rows.iter().any(|x| x.id == m.id) {
                            list.push(m);
                        }
                    }
                }
            }
            eprintln!("{} Mutanten", list.len());
            screen(&dir, &list);
        }
        "sheet" => sheet_cmd(&args),
        "final" => final_cmd(&args),
        "contact" => contact_cmd(&args),
        "chain" => {
            // Zoomkette ab einer Ansicht: chain DIR ID cx,cy,h SCHRITTE [FAKTOR]
            let base = families::all();
            let c = families::by_id(&args[3], &base).expect("ID unbekannt");
            let mut v = View::parse(&args[4]).expect("Ansicht");
            let steps: usize = args[5].parse().unwrap();
            let fac: f64 = args.get(6).and_then(|s| s.parse().ok()).unwrap_or(10.0);
            let rows = read_tsv(&PathBuf::from(&args[2]).join("results.tsv"));
            let h0 = rows.iter().find(|r| r.id == c.id).and_then(|r| r.views[0]).map(|v| v.h).unwrap_or(v.h);
            let cc = c.compile();
            for s in 1..=steps {
                let raw = render(&cc, &v, 240, 136, mi_for(&c, h0 / v.h), false);
                let Some((sx, sy)) = find_spot(&raw) else {
                    eprintln!("keine Stelle");
                    break;
                };
                let p = v.point(240, 136, sx, sy);
                v = View::new(p.re, p.im, v.h / fac);
                println!("{s}\t{:.3e}\t{}", h0 / v.h, v.fmt());
            }
        }
        "probe" => {
            // schnelle Einzelprobe: probe DIR ID
            let dir = PathBuf::from(&args[2]);
            let base = families::all();
            let c = families::by_id(&args[3], &base).expect("ID unbekannt");
            let r = evaluate(&c, &dir);
            println!("{}", tsv_line(&r));
        }
        other => eprintln!("unbekannter Befehl {other}"),
    }
}

fn screen(dir: &Path, list: &[Cand]) {
    std::fs::create_dir_all(dir.join("thumbs")).unwrap();
    let path = dir.join("results.tsv");
    let new = !path.exists();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    if new {
        writeln!(f, "{}", tsv_header()).unwrap();
    }
    let t0 = std::time::Instant::now();
    for (i, c) in list.iter().enumerate() {
        let r = evaluate(c, dir);
        writeln!(f, "{}", tsv_line(&r)).unwrap();
        f.flush().ok();
        eprintln!("[{}/{}] {} S={:.1} {} {:.1}s  ({:.0}s gesamt)", i + 1, list.len(), r.id, r.score, r.status, r.secs, t0.elapsed().as_secs_f64());
    }
}

fn opt(args: &[String], key: &str) -> Option<String> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1).cloned())
}

fn sheet_cmd(args: &[String]) {
    let dir = PathBuf::from(&args[2]);
    let name = args[3].clone();
    let top: usize = opt(args, "--top").and_then(|s| s.parse().ok()).unwrap_or(40);
    let per: usize = opt(args, "--per").and_then(|s| s.parse().ok()).unwrap_or(8);
    let skip: usize = opt(args, "--skip").and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut rows = read_tsv(&dir.join("results.tsv"));
    rows.sort_by(|a, b| b.score.total_cmp(&a.score));
    let ids: Vec<String> = if let Some(l) = opt(args, "--ids") {
        l.split(',').map(|s| s.to_string()).collect()
    } else {
        let fam = opt(args, "--fam");
        rows.iter()
            .filter(|r| fam.as_ref().is_none_or(|f| f.split(',').any(|ff| r.fam == ff || r.fam.contains(ff))))
            .skip(skip)
            .take(top)
            .map(|r| r.id.clone())
            .collect()
    };
    let strips: Vec<Rgb> = ids.iter().filter_map(|id| Rgb::load(&dir.join("thumbs").join(format!("{}.png", sanitize(id))))).collect();
    for (si, chunk) in strips.chunks(per).enumerate() {
        let w = chunk.iter().map(|s| s.w).max().unwrap_or(0);
        let h: usize = chunk.iter().map(|s| s.h + 4).sum();
        let mut sh = Rgb::new(w, h, [0, 0, 0]);
        let mut y = 0;
        for s in chunk {
            sh.blit(s, 0, y);
            y += s.h + 4;
        }
        let p = dir.join("sheets").join(format!("{name}_{si:02}.png"));
        sh.save(&p);
        println!("{}", p.display());
    }
}

/// final DIR ID [--w 854 --h 480 --ss 2 --preset NAME --transfer hist|log|sqrt|lin --density D --offset O
///               --edge E --levels 0,1,2,3 --julia --jlevel K --view cx,cy,h --mi N --tag T --out SUBDIR]
fn final_cmd(args: &[String]) {
    let dir = PathBuf::from(&args[2]);
    let id = args[3].clone();
    let base = families::all();
    let mut c = families::by_id(&id, &base).expect("ID unbekannt");
    let rows = read_tsv(&dir.join("results.tsv"));
    let row = rows.iter().find(|r| r.id == id);
    let w: usize = opt(args, "--w").and_then(|s| s.parse().ok()).unwrap_or(854);
    let h: usize = opt(args, "--h").and_then(|s| s.parse().ok()).unwrap_or(480);
    let ss: usize = opt(args, "--ss").and_then(|s| s.parse().ok()).unwrap_or(2);
    let tag = opt(args, "--tag").unwrap_or_default();
    let outdir = dir.join(opt(args, "--out").unwrap_or_else(|| "final".into()));
    let mut col = Coloring::default();
    if let Some(p) = opt(args, "--preset") {
        col.gradient = preset(&p);
    }
    col.transfer = match opt(args, "--transfer").as_deref() {
        Some("log") => Transfer::Log,
        Some("sqrt") => Transfer::Sqrt,
        Some("lin") => Transfer::Linear,
        _ => Transfer::Histogram,
    };
    if let Some(d) = opt(args, "--density").and_then(|s| s.parse().ok()) {
        col.density = d;
    }
    if let Some(o) = opt(args, "--offset").and_then(|s| s.parse().ok()) {
        col.offset = o;
    }
    if let Some(e) = opt(args, "--edge").and_then(|s| s.parse().ok()) {
        col.edge_width = e;
    }
    if let Some(ic) = opt(args, "--interior") {
        let p: Vec<u8> = ic.split(',').filter_map(|x| x.parse().ok()).collect();
        if p.len() == 3 {
            col.interior = [p[0], p[1], p[2]];
        }
    }
    let mi_mul: f64 = opt(args, "--mimul").and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let mut views: Vec<(usize, View)> = Vec::new();
    if let Some(vs) = opt(args, "--view") {
        views.push((9, View::parse(&vs).expect("--view cx,cy,h")));
    } else {
        let levels: Vec<usize> = opt(args, "--levels").map(|l| l.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or(vec![0, 1, 2, 3]);
        let rv = row.map(|r| r.views).unwrap_or([None; 4]);
        for l in levels {
            if let Some(v) = rv.get(l).copied().flatten() {
                views.push((l, v));
            }
        }
    }
    if opt(args, "--julia").is_some() || args.iter().any(|a| a == "--julia") {
        let jl: usize = opt(args, "--jlevel").and_then(|s| s.parse().ok()).unwrap_or(2);
        let k = if let Some(ks) = opt(args, "--jc") {
            let p: Vec<f64> = ks.split(',').filter_map(|x| x.parse().ok()).collect();
            cx::cx(p[0], p[1])
        } else {
            let v = row.and_then(|r| r.views[jl]).expect("keine Ansicht für Julia-Parameter");
            cx::cx(v.cx, v.cy)
        };
        eprintln!("Julia-Parameter c = {:.15} {:+.15}i", k.re, k.im);
        c = c.julia(k);
        let cc = c.compile();
        let v0 = autoframe(&cc, &c).expect("Julia leer");
        views = vec![(0, v0)];
        // eine Detailstufe (×100) über die Spot-Suche
        let raw = render(&cc, &v0, 240, 136, mi_for(&c, 1.0), false);
        if let Some((sx, sy)) = find_spot(&raw) {
            let p = v0.point(240, 136, sx, sy);
            views.push((1, View::new(p.re, p.im, v0.h / 30.0)));
        }
    }
    let cc = c.compile();
    let mut roots = Vec::new();
    let v0h = views.first().map(|v| v.1.h).unwrap_or(1.0);
    let base_h = row.and_then(|r| r.views[0]).map(|v| v.h).unwrap_or(v0h);
    for (l, v) in views {
        let zrel = if c.id.ends_with("-J") { v0h / v.h } else { base_h / v.h };
        let mi = (mi_for(&c, zrel) as f64 * mi_mul) as u32;
        let t0 = std::time::Instant::now();
        let mut raw = render(&cc, &v, w * ss, h * ss, mi, col.edge_width > 0.0);
        assign_roots(&mut raw, &mut roots);
        let rgb = colorize(&raw, &col);
        let small = if ss > 1 { downsample(&rgb, w * ss, h * ss, ss) } else { rgb };
        let name = format!("{}{}_L{}.png", sanitize(&c.id), if tag.is_empty() { String::new() } else { format!("_{tag}") }, l);
        let p = outdir.join(&name);
        Rgb { w, h, d: small }.save(&p);
        println!("{}\tzoom={:.3e}\tview={}\tmi={}\t{:.1}s", p.display(), zrel, v.fmt(), mi, t0.elapsed().as_secs_f64());
    }
}

/// contact DIR OUT.png SPEC[,SPEC...] mit SPEC = Dateiname ohne .png (aus DIR) und optional ":Beschriftung"
fn contact_cmd(args: &[String]) {
    let dir = PathBuf::from(&args[2]);
    let out = PathBuf::from(&args[3]);
    let cols: usize = opt(args, "--cols").and_then(|s| s.parse().ok()).unwrap_or(4);
    let tw: usize = opt(args, "--tw").and_then(|s| s.parse().ok()).unwrap_or(320);
    let items: Vec<(String, String)> = args[4]
        .split(';')
        .map(|s| {
            let mut it = s.splitn(2, ':');
            let f = it.next().unwrap().to_string();
            let l = it.next().unwrap_or(&f).to_string();
            (f, l)
        })
        .collect();
    let th = tw * 9 / 16;
    let lab = 20;
    let rows = items.len().div_ceil(cols);
    let mut sh = Rgb::new(cols * (tw + 4), rows * (th + lab + 4), [12, 12, 16]);
    for (i, (f, l)) in items.iter().enumerate() {
        let Some(im) = Rgb::load(&dir.join(format!("{f}.png"))) else {
            eprintln!("fehlt: {f}");
            continue;
        };
        let fct = im.w.div_ceil(tw).max(1);
        let sm = im.shrink(fct);
        let (x, y) = ((i % cols) * (tw + 4), (i / cols) * (th + lab + 4));
        sh.blit(&sm, x, y + lab);
        sh.text(x + 3, y + 4, 2, l, [240, 240, 240]);
    }
    sh.save(&out);
    println!("{}", out.display());
}
