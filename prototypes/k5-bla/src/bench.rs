//! `bench`: Messungen für docs/messungen/k5-bla.md (Markdown auf stdout, Fortschritt auf stderr).
//!
//! Pro Szene: Referenzorbit, BLA-Tabelle (Einträge, MB, Aufbauzeit), 800×450 mit BLA (ganzes
//! Bild) und ohne BLA (ganzes Bild oder jedes k-te Pixel, dann hochgerechnet über die
//! Pixel-Iterationen pro Sekunde), Speedup, Schritte pro Pixel, Abweichung BLA gegen ohne BLA.
//! Danach Zusatzreihen: ε-Reihe, weggelassene Tabellenebenen, f64 gegen floatexp, Periodenstopp.

use std::path::PathBuf;
use std::time::Instant;

use crate::bla::{BlaParams, BlaTable};
use crate::image;
use crate::num::{Cx, FloatExp, Real};
use crate::render::{render, render_mixed, render_points, Opts, PixelOut, RenderResult, Stats};
use crate::scenes::{self, Prepared, Scene};
use crate::Args;

const W: usize = 800;
const H: usize = 450;
const EPS_SWEEP: [i32; 5] = [-24, -32, -40, -48, -53];

/// Ergebnis ohne BLA (ganz oder Stichprobe).
struct Plain {
    idx: Vec<usize>,
    px: Vec<PixelOut>,
    stats: Stats,
    seconds: f64,
}

impl Plain {
    fn rate(&self) -> f64 {
        self.stats.iters as f64 / self.seconds
    }
}

fn sample_indices(stride: usize) -> Vec<usize> {
    (stride / 2..W * H).step_by(stride.max(1)).collect()
}

fn plain_run<T: Real>(orb: &[Cx<T>], prep: &Prepared, stride: usize, maxiter: u64) -> Plain {
    let view = prep.view_as::<T>();
    let idx = sample_indices(stride);
    let dcs: Vec<Cx<T>> = idx.iter().map(|&k| view.dc(k % W, k / W)).collect();
    let r = render_points(orb, None, &dcs, Opts { maxiter, rebase: true });
    Plain { idx, px: r.px, stats: r.stats, seconds: r.seconds }
}

/// Anteil Pixel mit anderer Fluchtiteration und mittleres |Δμ| der geglätteten Iterationszahl
/// über die entkommenen Pixel mit GLEICHEM n (der stetige Fehler, ohne chaotische Ausreißer).
fn compare(bla: &[PixelOut], plain: &Plain) -> (f64, f64) {
    let c = compare_full(bla, plain);
    (c.diff.len() as f64 / plain.idx.len() as f64, c.dmu_mean)
}

struct Cmp {
    /// Positionen (in plain.idx) mit anderem n
    diff: Vec<usize>,
    dmu_mean: f64,
    dmu_median: f64,
}

fn compare_full(bla: &[PixelOut], plain: &Plain) -> Cmp {
    let mut diff = Vec::new();
    let mut dmu = Vec::new();
    for (q, &k) in plain.idx.iter().enumerate() {
        let (a, b) = (bla[k], plain.px[q]);
        if a.n != b.n {
            diff.push(q);
        } else if a.n >= 0 {
            dmu.push((a.mu as f64 - b.mu as f64).abs());
        }
    }
    let mean = dmu.iter().sum::<f64>() / dmu.len().max(1) as f64;
    dmu.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = dmu.get(dmu.len() / 2).copied().unwrap_or(0.0);
    Cmp { diff, dmu_mean: mean, dmu_median: median }
}

/// Chaos-Test ohne Hochpräzision (für tiefe Orte, wo die direkte Rechnung zu teuer ist):
/// Für Pixel, deren n mit und ohne BLA verschieden ist, wird OHNE BLA an c ± s Pixel neu
/// gerechnet. Ändert sich n schon bei s = 1e-8, ist das Pixel "fein chaotisch"; erst bei 1e-4
/// "grob chaotisch"; sonst "stabil" (dann wäre die Abweichung ein Verdachtsfall).
fn chaos_proxy<T: Real>(orb: &[Cx<T>], prep: &Prepared, plain: &Plain, diff: &[usize], maxiter: u64) -> (usize, usize, usize) {
    let view = prep.view_as::<T>();
    let o = Opts { maxiter, rebase: true };
    let mut level = vec![0u8; diff.len()]; // 0 stabil, 1 grob, 2 fein
    for (lv, s_px) in [(1u8, 1e-4), (2u8, 1e-8)] {
        let sh = T::from_f64(s_px) * view.spacing;
        let pts: Vec<Cx<T>> = diff
            .iter()
            .flat_map(|&q| {
                let k = plain.idx[q];
                let c = view.dc(k % W, k / W);
                [Cx::new(c.re + sh, c.im), Cx::new(c.re - sh, c.im)]
            })
            .collect();
        let r = render_points(orb, None, &pts, o);
        for (j, &q) in diff.iter().enumerate() {
            let n0 = plain.px[q].n;
            if r.px[2 * j].n != n0 || r.px[2 * j + 1].n != n0 {
                level[j] = lv;
            }
        }
    }
    let fine = level.iter().filter(|&&l| l == 2).count();
    let coarse = level.iter().filter(|&&l| l == 1).count();
    (fine, coarse, diff.len() - fine - coarse)
}

fn per_px(x: u64, st: &Stats) -> f64 {
    x as f64 / st.pixels as f64
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / 1e6
}

fn fmt_time(s: f64) -> String {
    if s < 1.0 { format!("{:.0} ms", s * 1e3) } else { format!("{:.2} s", s) }
}

fn giga(x: f64) -> String {
    if x >= 1e12 { format!("{:.1} Bio.", x / 1e12) } else { format!("{:.2} Mrd.", x / 1e9) }
}

struct SceneOut {
    main_row: String,
    table_row: String,
    render_row: String,
    err_row: String,
    steps_row: String,
    extra: Vec<String>,
}

fn bench_scene<T: Real>(s: &Scene, prep: &Prepared, eps: i32, sweeps: bool) -> SceneOut {
    let orb = prep.orbit.convert::<T>();
    let view = prep.view_as::<T>();
    let o = Opts { maxiter: s.maxiter, rebase: true };
    let mut extra = Vec::new();

    let table = BlaTable::build(&orb, view.c_max(), &BlaParams::new(eps));
    eprintln!("  {}: BLA-Tabelle {} Einträge in {:.3} s", s.key, table.entries(), table.build_seconds);
    let r = render(&orb, Some(&table), &view, o);
    eprintln!("  {}: mit BLA {:.2} s", s.key, r.seconds);
    image::write_png(&PathBuf::from(format!("output/{}.png", s.key)), &r.px, W, H, 0.6).ok();
    let plain = plain_run(&orb, prep, s.ref_stride, s.maxiter);
    eprintln!("  {}: ohne BLA {} Pixel in {:.2} s", s.key, plain.idx.len(), plain.seconds);
    let t_plain = if plain.idx.len() == W * H { plain.seconds } else { r.stats.iters as f64 / plain.rate() };
    let cmp = compare_full(&r.px, &plain);
    let (fine, coarse, stable) = chaos_proxy(&orb, prep, &plain, &cmp.diff, s.maxiter);
    eprintln!("  {}: Chaos-Test {} Pixel: fein {fine}, grob {coarse}, stabil {stable}", s.key, cmp.diff.len());
    let st = &r.stats;

    let main_row = format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} ({:?}) | {} | {:.1} |",
        s.key,
        s.zoom,
        s.label,
        s.maxiter,
        T::NAME,
        prep.bits,
        prep.view.spacing.log2_abs().round(),
        prep.orbit.len_iters(),
        prep.orbit.stop,
        fmt_time(prep.orbit.seconds),
        mb(orb.len() * std::mem::size_of::<Cx<T>>())
    );
    let table_row = format!(
        "| {} | {} | {} | {} | {:.1} | {} | {} |",
        s.key,
        T::NAME,
        table.num_levels() - 1,
        table.entries(),
        mb(table.bytes()),
        std::mem::size_of::<crate::bla::BlaEntry<T>>(),
        fmt_time(table.build_seconds)
    );
    let sample = if plain.idx.len() == W * H {
        "ganzes Bild".to_string()
    } else {
        format!("jedes {}. Pixel ({} Px), hochgerechnet", s.ref_stride, plain.idx.len())
    };
    let render_row = format!(
        "| {} | {} | {} | {} | **{:.0}×** | {} | {} |",
        s.key,
        fmt_time(r.seconds),
        fmt_time(t_plain),
        sample,
        t_plain / r.seconds,
        giga(st.iters as f64 / r.seconds),
        giga(plain.rate()),
    );
    let err_row = format!(
        "| {} | {} | {} ({:.2} %) | {} | {} | {} | {:.1e} | {:.1e} |",
        s.key,
        plain.idx.len(),
        cmp.diff.len(),
        100.0 * cmp.diff.len() as f64 / plain.idx.len() as f64,
        fine,
        coarse,
        stable,
        cmp.dmu_mean,
        cmp.dmu_median
    );
    let steps_row = format!(
        "| {} | {:.0} | {:.1} | {:.0} | {:.1} | {:.0} % | {} | {:.2} | {:.2} % |",
        s.key,
        per_px(st.iters, st),
        per_px(st.bla, st),
        st.skipped as f64 / st.bla.max(1) as f64,
        per_px(st.pert, st),
        100.0 * st.tail as f64 / st.pert.max(1) as f64,
        if T::NAME == "f64" { "–".to_string() } else { format!("{:.0} %", 100.0 * st.wide as f64 / st.pert.max(1) as f64) },
        per_px(st.rebases, st),
        100.0 * st.interior as f64 / st.pixels as f64
    );

    if T::NAME == "floatexp" {
        // gemischter Pfad: Perturbationsschritte mit großem |z| in f64
        let orb_fe = prep.orbit.convert::<FloatExp>();
        let t = BlaTable::build(&orb_fe, prep.view.c_max(), &BlaParams::new(eps));
        let rm = render_mixed(&orb_fe, Some(&t), &prep.view, o);
        let same = r.px.iter().zip(&rm.px).filter(|(a, b)| a.n == b.n).count();
        let dmu = r
            .px
            .iter()
            .zip(&rm.px)
            .filter(|(a, b)| a.n == b.n && a.n >= 0)
            .map(|(a, b)| (a.mu as f64 - b.mu as f64).abs())
            .fold(0.0f64, f64::max);
        extra.push(format!(
            "mix| {} | {} | {} | **{:.1}×** | {:.0} % | {} | {:.1e} | **{:.0}×** |",
            s.key,
            fmt_time(r.seconds),
            fmt_time(rm.seconds),
            r.seconds / rm.seconds,
            100.0 * rm.stats.wide as f64 / rm.stats.pert.max(1) as f64,
            W * H - same,
            dmu,
            t_plain / rm.seconds
        ));
        eprintln!("  {}: gemischt {:.2} s", s.key, rm.seconds);
    }
    if sweeps && matches!(s.key, "m4e40" | "m1e97" | "m2e333") {
        // ε-Reihe
        for &e in &EPS_SWEEP {
            let t = BlaTable::build(&orb, view.c_max(), &BlaParams::new(e));
            let rr: RenderResult = render(&orb, Some(&t), &view, o);
            let (d, dm) = compare(&rr.px, &plain);
            extra.push(format!(
                "eps| {} | {} | 2^{} | {} | {} | **{:.0}×** | {:.1} | {:.1} | {:.2} % | {:.1e} |",
                s.key,
                T::NAME,
                e,
                fmt_time(t.build_seconds),
                fmt_time(rr.seconds),
                t_plain / rr.seconds,
                per_px(rr.stats.bla, &rr.stats),
                per_px(rr.stats.pert, &rr.stats),
                d * 100.0,
                dm
            ));
            eprintln!("  {}: ε=2^{e} {:.2} s", s.key, rr.seconds);
        }
    }
    if sweeps && s.key == "m1e1135" {
        // untere Ebenen weglassen: Speicher gegen Zeit
        for &lvl in &[1usize, 3, 5, 8] {
            let mut p = BlaParams::new(eps);
            p.min_level = lvl;
            let t = BlaTable::build(&orb, view.c_max(), &p);
            let rr = render(&orb, Some(&t), &view, o);
            extra.push(format!(
                "lvl| {} | {} (Sprünge ab {}) | {} | {:.1} | {} | {:.1} | {:.1} |",
                s.key,
                lvl,
                1usize << lvl,
                t.entries(),
                mb(t.bytes()),
                fmt_time(rr.seconds),
                per_px(rr.stats.bla, &rr.stats),
                per_px(rr.stats.pert, &rr.stats)
            ));
            eprintln!("  {}: min_level {lvl} {:.2} s", s.key, rr.seconds);
        }
    }
    if sweeps && matches!(s.key, "m4e40" | "m1e97") {
        // derselbe Ort in floatexp (Kosten des Exponententyps)
        let orb_fe = prep.orbit.convert::<FloatExp>();
        let view_fe = prep.view;
        let t = BlaTable::build(&orb_fe, view_fe.c_max(), &BlaParams::new(eps));
        let rr = render(&orb_fe, Some(&t), &view_fe, o);
        let stride = if s.key == "m4e40" { 31 } else { 101 };
        let pl = plain_run(&orb_fe, prep, stride, s.maxiter);
        extra.push(format!(
            "type| {} | {} | {} | {} | {} | {:.1}× / {:.1}× |",
            s.key,
            fmt_time(r.seconds),
            fmt_time(rr.seconds),
            giga(plain.rate()),
            giga(pl.rate()),
            rr.seconds / r.seconds,
            plain.rate() / pl.rate()
        ));
        eprintln!("  {}: floatexp {:.2} s", s.key, rr.seconds);
        // Referenz ohne Periodenstopp (läuft bis maxiter)
        let full = crate::hp::reference_orbit(&prep.cre, &prep.cim, s.maxiter as usize, None);
        let orb_full = full.convert::<T>();
        let t = BlaTable::build(&orb_full, view.c_max(), &BlaParams::new(eps));
        let rr = render(&orb_full, Some(&t), &view, o);
        extra.push(format!(
            "per| {} | {} / {} | {:.1} / {:.1} MB | {} / {} | {} / {} | {:.1} / {:.1} |",
            s.key,
            prep.orbit.len_iters(),
            full.len_iters(),
            mb(table.bytes()),
            mb(t.bytes()),
            fmt_time(prep.orbit.seconds),
            fmt_time(full.seconds),
            fmt_time(r.seconds),
            fmt_time(rr.seconds),
            per_px(r.stats.pert, &r.stats),
            per_px(rr.stats.pert, &rr.stats)
        ));
        eprintln!("  {}: ohne Periodenstopp {:.2} s", s.key, rr.seconds);
    }
    SceneOut { main_row, table_row, render_row, err_row, steps_row, extra }
}

pub fn run(a: &Args) {
    let keys = a
        .list("--scenes")
        .unwrap_or_else(|| ["s1e12", "m1e30", "m4e40", "m1e97", "m2e333", "m4e755", "m1e1135"].iter().map(|s| s.to_string()).collect());
    let eps = a.num("--eps", -40i32);
    let sweeps = !a.flag("--no-sweeps");
    let t0 = Instant::now();
    let threads = rayon::current_num_threads();
    let mut outs = Vec::new();
    for key in &keys {
        let s = scenes::find(key);
        eprintln!("{} ...", s.key);
        let prep = scenes::prepare(s, W, H, true);
        let out = if scenes::f64_ok(prep.view.spacing) {
            bench_scene::<f64>(s, &prep, eps, sweeps)
        } else {
            bench_scene::<FloatExp>(s, &prep, eps, sweeps)
        };
        outs.push(out);
    }

    println!("# K5 Benchmark (vorläufig)\n");
    println!(
        "Ryzen 7 5700G, {threads} Rayon-Threads, Bild {W}×{H}, Standard-ε = 2^{eps}, Fluchtradius 1000. \
         Referenz mit Ball-Periodenstopp. Zeiten vorläufig (Rechner nicht exklusiv).\n"
    );
    println!("## Szenen und Referenzorbit\n");
    println!("| Szene | Zoom | Ort | maxiter | Pixeltyp | Präzision (Bit) | log2 Pixelabstand | Referenz-Iterationen (Ende) | Zeit Referenz | Orbit-Speicher (MB) |");
    println!("|---|---|---|---:|---|---:|---:|---:|---:|---:|");
    outs.iter().for_each(|o| println!("{}", o.main_row));
    println!("\n## BLA-Tabelle (ε = 2^{eps})\n");
    println!("| Szene | Typ | Ebenen | Einträge | Speicher (MB) | Byte/Eintrag | Aufbauzeit |");
    println!("|---|---|---:|---:|---:|---:|---:|");
    outs.iter().for_each(|o| println!("{}", o.table_row));
    println!("\n## Rendern 800×450\n");
    println!("| Szene | mit BLA | ohne BLA | Messung ohne BLA | Speedup | Pixel-Iter/s mit BLA | Pixel-Iter/s ohne BLA |");
    println!("|---|---:|---:|---|---:|---:|---:|");
    outs.iter().for_each(|o| println!("{}", o.render_row));
    println!("\n## BLA gegen ohne BLA (dieselben Pixel; Chaos-Test per Perturbation ohne BLA an c ± s Pixel)\n");
    println!("| Szene | verglichene Pixel | anderes n | davon chaotisch ≤ 1e-8 px | chaotisch nur bei 1e-4 px | stabil (Verdacht) | mittl. \\|Δμ\\| bei gleichem n | Median \\|Δμ\\| |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|");
    outs.iter().for_each(|o| println!("{}", o.err_row));
    println!("\n## Schritte pro Pixel (mit BLA)\n");
    println!("| Szene | Iterationen/Pixel | BLA-Sprünge/Pixel | Ø Sprunglänge | Perturbationsschritte/Pixel | davon nach letztem Sprung | davon mit \\|z\\| > 1e-290 | Rebases/Pixel | innen |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|");
    outs.iter().for_each(|o| println!("{}", o.steps_row));

    let extra: Vec<&String> = outs.iter().flat_map(|o| o.extra.iter()).collect();
    let section = |tag: &str| -> Vec<String> {
        extra.iter().filter_map(|l| l.strip_prefix(&format!("{tag}|"))).map(|l| format!("|{l}")).collect()
    };
    let eps_rows = section("eps");
    if !eps_rows.is_empty() {
        println!("\n## ε-Reihe (Vergleich jeweils gegen dieselbe Rechnung ohne BLA)\n");
        println!("| Szene | Typ | ε | Aufbau | mit BLA | Speedup | BLA-Sprünge/Pixel | Perturbation/Pixel | Pixel mit anderem n | mittl. \\|Δμ\\| bei gleichem n |");
        println!("|---|---|---|---:|---:|---:|---:|---:|---:|---:|");
        eps_rows.iter().for_each(|l| println!("{l}"));
    }
    let mix_rows = section("mix");
    if !mix_rows.is_empty() {
        println!("\n## floatexp gemischt: Perturbationsschritte mit |z| > 2^-480 in f64 (ε = 2^-{})\n", -eps);
        println!("| Szene | floatexp mit BLA | gemischt mit BLA | Gewinn | Perturbationsschritte in f64 | Pixel mit anderem n als floatexp | max \\|Δμ\\| bei gleichem n | Speedup gegen ohne BLA |");
        println!("|---|---:|---:|---:|---:|---:|---:|---:|");
        mix_rows.iter().for_each(|l| println!("{l}"));
    }
    let lvl_rows = section("lvl");
    if !lvl_rows.is_empty() {
        println!("\n## Untere Tabellenebenen weglassen (Speicher gegen Zeit, ε = 2^{eps})\n");
        println!("| Szene | unterste Ebene | Einträge | Speicher (MB) | mit BLA | BLA-Sprünge/Pixel | Perturbation/Pixel |");
        println!("|---|---|---:|---:|---:|---:|---:|");
        lvl_rows.iter().for_each(|l| println!("{l}"));
    }
    let type_rows = section("type");
    if !type_rows.is_empty() {
        println!("\n## f64 gegen floatexp am selben Ort\n");
        println!("| Szene | mit BLA f64 | mit BLA floatexp | Pixel-Iter/s ohne BLA f64 | ohne BLA floatexp | Faktor mit / ohne BLA |");
        println!("|---|---:|---:|---:|---:|---:|");
        type_rows.iter().for_each(|l| println!("{l}"));
    }
    let per_rows = section("per");
    if !per_rows.is_empty() {
        println!("\n## Periodenstopp an / aus\n");
        println!("| Szene | Referenz-Iterationen | BLA-Speicher | Zeit Referenz | mit BLA | Perturbation/Pixel |");
        println!("|---|---:|---:|---:|---:|---:|");
        per_rows.iter().for_each(|l| println!("{l}"));
    }
    println!("\nGesamtlaufzeit bench: {:.0} s", t0.elapsed().as_secs_f64());
}
