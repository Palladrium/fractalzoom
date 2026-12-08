//! Deep-Weg: GPU (alle Zahlentypen) gegen direkte Hochpräzision (dashu) an Stichproben, alle 15
//! Deep-Formeln bei Zoom 1e10 und 1e30, mit Chaos-Test wie K5/K2K3:
//! jedes abweichende Pixel wird bei ±1e-2 Pixelabstand neu gerechnet. Ändert sich die Wahrheit dort
//! nicht, ist die Abweichung ein „echter“ (stabiler) Fehler.

use std::fmt::Write as _;
use std::sync::Arc;

use fz_core::{FormulaId, Location};
use fz_gpu::{FrameDesc, NumType, PathSpec};

use crate::common::{gpu, par_map};
use crate::hp_ref;

/// Randorte (gefunden mit `find_deep_locations`, Gitter 7×7, Zoom ×16 je Stufe).
pub const LOCATIONS: &[(FormulaId, &str, &str, f64)] = &[
    (FormulaId::Mandelbrot, "0.0223145642381229494473237120869", "0.632923395478135935180559982678", 33.22),
    (FormulaId::Mandelbrot, "0.022314564190912225812829362092207638487935264595031", "0.632923395450028497263333357245647270868269154943151", 99.66),
    (FormulaId::Multibrot3, "-0.5312772414811127087191262353905", "0.4150320265356380028006739728708", 33.22),
    (FormulaId::Multibrot3, "-0.531277241581223177846804663674501265963647539339737", "0.415032026716596857650021288849100590443411167000238", 99.66),
    (FormulaId::Multibrot4, "-0.0889722311808660020887098849612", "0.7915562705563332032953716787344", 33.22),
    (FormulaId::Multibrot4, "-0.088972231097490694668064787874653503332188575516332", "0.791556270545892316303039205308111977835118146823398", 99.66),
    (FormulaId::Multibrot5, "-0.1683904594401019102475952933392", "0.6848064131651159731772027914073", 33.22),
    (FormulaId::Multibrot5, "-0.168390459363066814131594597431940894107582592496566", "0.684806413045038989010652685505890958772955069120071", 99.66),
    (FormulaId::Tricorn, "0.2552641681377744405071023154184", "0.5221670855366678901489992996993", 33.22),
    (FormulaId::Tricorn, "0.255264168304885977835214663526024848759218734499015", "0.522167085648413886444698158588798180717655601613743", 99.66),
    (FormulaId::Tricorn3, "-0.3296661676309018198920926755984", "0.4426337512770289826793367096868", 33.22),
    (FormulaId::Tricorn3, "-0.329666167682236922611876659085219984460003830058734", "0.442633751431934771726591564592989427797035509390207", 99.66),
    (FormulaId::BurningShip, "-0.9621682350163463308228484720368", "0.5416853635941678900717681678729", 33.22),
    (FormulaId::BurningShip, "-0.962168234949718382601447307731681191990343884327539", "0.541685363618922270164413148549234401693027049322294", 99.66),
    (FormulaId::BurningShip3, "-0.7556289881467819738190125446729", "0.4568145244662461159849271559478", 33.22),
    (FormulaId::BurningShip3, "-0.755628988135893678101998474258514436216514991174763", "0.456814524527475233877787963613919122370862761725232", 99.66),
    (FormulaId::Celtic, "-0.0953758379207217216448567316599", "0.364356643948852475149245869013", 33.22),
    (FormulaId::Celtic, "-0.095375838157640646900878519733614236203063526342962", "0.364356644185771400405267657086779191767087404317918", 99.66),
    (FormulaId::Buffalo, "-0.9413318319750999876643663315521", "1.5466767021437144524328919215069", 33.22),
    (FormulaId::Buffalo, "-0.941331831805908168507993388533038805416410844137591", "1.546676702284315582592536134960763694679300908414607", 99.66),
    (FormulaId::PerpendicularMandelbrot, "0.3902588817808363788322185869775", "0.9980524173596995936170911781504", 33.22),
    (FormulaId::PerpendicularMandelbrot, "0.390258881732798304013706376733551622724555999385121", "0.998052417359569662374064604442438381411837765025034", 99.66),
    (FormulaId::PerpendicularBurningShip, "-0.4810061158082394144402314059365", "-0.6809625409482911043092560548623", 33.22),
    (FormulaId::PerpendicularBurningShip, "-0.481006115665613465494426606829231952863511915923587", "-0.680962541042536680979032106096487747549907182389484", 99.66),
    (FormulaId::Heart, "0.2500027073754205023434335939668", "0.0000000069478148556792744357936", 33.22),
    (FormulaId::Heart, "0.250002707378686215479618846100588359662577292833764", "0.000000007062157793637730519217921612135801783274576", 99.66),
    (FormulaId::CelticMandelbar, "-1.2673085431197280695689473256465", "0.0903549740267624879466541755101", 33.22),
    (FormulaId::CelticMandelbar, "-1.267308543152907037209969426250471105764579226110201", "0.090354974201804237306686899908640291282297818490968", 99.66),
    (FormulaId::PerpendicularCeltic, "-0.776740455449752235630678519566", "0.3402625984171526999541240845424", 33.22),
    (FormulaId::PerpendicularCeltic, "-0.776740455625448693232425204322533718596887016445425", "0.340262598461213671275705854822515641804234040761238", 99.66),
];

#[test]
#[ignore]
fn find_deep_locations() {
    let _serial = crate::common::serial();
    let deep: Vec<FormulaId> = FormulaId::all().filter(|f| f.info().path == fz_core::ComputePath::Deep).collect();
    let zooms = [33.22, 99.66];
    let res = par_map(deep, |f| {
        let t0 = std::time::Instant::now();
        let r = hp_ref::find_boundary(f, &zooms, 9, |z| (1000.0 + 40.0 * z) as u64);
        (f, r, t0.elapsed().as_secs_f64())
    });
    let mut s = String::new();
    for (f, r, secs) in res {
        for (loc, n) in r {
            let (re, im) = loc.center_decimal();
            let _ = writeln!(s, "    (FormulaId::{f:?}, \"{re}\", \"{im}\", {:.2}), // n={n}, {secs:.1} s", loc.zoom_log2);
        }
    }
    eprintln!("{s}");
}

/// Ergebnis eines Vergleichs.
#[derive(Default, Debug)]
pub struct DeepCmp {
    pub samples: usize,
    pub differ: usize,
    pub stable: usize,
    /// Wahrheit innen, GPU entkommt spät (n ≥ maxiter/3): Austritt aus einer chaotischen Menge
    pub late_escape: usize,
    pub examples: Vec<String>,
}

/// Vergleicht ein GPU-Rohbild (w×h) an Stichproben (jedes `stride`-te Pixel) mit der Wahrheit.
pub fn compare_deep(loc: &Location, w: u32, h: u32, raw: &fz_core::RawImage, _stride: u32, truth: &[(u32, u32, Option<u64>)]) -> DeepCmp {
    compare_deep_eps(loc, w, h, raw, truth, 0.01, None)
}

/// Wie [`compare_deep`] mit Verschiebung `eps` (Pixel) für den Chaos-Test. `lowprec = Some(p)`:
/// zusätzlich Präzisions-Chaos-Test (nur bei flachem Zoom sinnvoll): Die direkte Iteration mit
/// p bzw. 53 Bit Mantisse liefert etwas anderes als die Wahrheit → das Pixel hängt vom Runden ab
/// (chaotischer Attraktor), kein Fehler des Typs. Mit `lowprec` zählt |Δn| ≤ 1 bei p < 48 nicht
/// (Rundung am Fluchtradius, formeln.md 5).
pub fn compare_deep_eps(
    loc: &Location,
    w: u32,
    h: u32,
    raw: &fz_core::RawImage,
    truth: &[(u32, u32, Option<u64>)],
    eps: f64,
    lowprec: Option<usize>,
) -> DeepCmp {
    let prec = loc.frac_bits as usize + 64;
    let mut c = DeepCmp { samples: truth.len(), ..Default::default() };
    let mut suspects = Vec::new();
    for &(x, y, t) in truth {
        let p = raw.get(x, y);
        let gn = if p.flags & fz_core::types::flags::ESCAPED != 0 { Some(p.n as u64) } else { None };
        if gn != t {
            c.differ += 1;
            let tol = matches!((lowprec, gn, t), (Some(p), Some(a), Some(b)) if p < 48 && a.abs_diff(b) <= 1);
            if !tol {
                suspects.push((x, y, t, gn));
            }
        }
    }
    let f = loc.formula;
    let mi = loc.max_iter;
    let orb = lowprec.map(|_| hp_ref::orbit_hp(f, loc, mi));
    let cre = hp_ref::hp_fixed(&loc.center_re, loc.frac_bits, prec);
    let cim = hp_ref::hp_fixed(&loc.center_im, loc.frac_bits, prec);
    let res = par_map(suspects, |(x, y, t, gn)| {
        // Wahrheit bei ±eps px in x und y: bleibt sie überall gleich, ist der Fehler stabil
        let mut stable = [(eps, 0.0), (-eps, 0.0), (0.0, eps), (0.0, -eps)].iter().all(|&(dx, dy)| {
            let (a, b) = hp_ref::pixel_hp(loc, x as f64 + dx, y as f64 + dy, w, h, prec);
            hp_ref::direct_n(f, &a, &b, mi) == t
        });
        // Präzisions-Chaos: Perturbation mit derselben Mathematik in p ± 8 Bit
        if let (true, Some(p), Some(orb)) = (stable, lowprec, orb.as_ref()) {
            let (a, b) = hp_ref::pixel_hp(loc, x as f64, y as f64, w, h, prec);
            let (da, db) = (&a - &cre, &b - &cim);
            stable = [p - 8, p - 4, p, p + 4, p + 8]
                .iter()
                .all(|&bits| hp_ref::perturbed_n_bits(f, orb, &da, &db, mi, bits) == t)
                && (1..=8u64).all(|s| hp_ref::perturbed_n_noisy(f, orb, &da, &db, mi, p, s * 0x9e37_79b9) == t);
        }
        (x, y, t, gn, stable)
    });
    for (x, y, t, gn, stable) in res {
        if stable && t.is_none() && gn.is_some_and(|n| n * 3 >= mi) {
            c.late_escape += 1;
        } else if stable {
            c.stable += 1;
            if c.examples.len() < 4 {
                c.examples.push(format!("({x},{y}) Wahrheit {t:?} GPU {gn:?}"));
            }
        }
    }
    c
}

/// Wahrheit an jedem `stride`-ten Pixel (Mitte versetzt).
pub fn truth_samples(loc: &Location, w: u32, h: u32, stride: u32) -> Vec<(u32, u32, Option<u64>)> {
    let prec = loc.frac_bits as usize + 64;
    let pts: Vec<(u32, u32)> =
        (0..h).filter(|y| y % stride == stride / 2).flat_map(|y| (0..w).filter(move |x| x % stride == stride / 2).map(move |x| (x, y))).collect();
    let f = loc.formula;
    let mi = loc.max_iter;
    par_map(pts, |(x, y)| {
        let (a, b) = hp_ref::pixel_hp(loc, x as f64, y as f64, w, h, prec);
        (x, y, hp_ref::direct_n(f, &a, &b, mi))
    })
}

pub fn deep_desc(loc: &Location, w: u32, h: u32, r: Arc<fz_gpu::DeepReference>, ty: NumType) -> FrameDesc {
    let mut d = FrameDesc::deep(loc, w, h, r);
    if let PathSpec::Deep { number_type, .. } = &mut d.path {
        *number_type = Some(ty);
    }
    d
}

fn location(f: FormulaId, zoom_log2: f64) -> Option<Location> {
    LOCATIONS.iter().find(|l| l.0 == f && (l.3 - zoom_log2).abs() < 1.0).map(|l| {
        let mut loc = Location::from_decimal(f, l.1, l.2, l.3).expect("Ort");
        loc.ensure_precision(4320);
        loc
    })
}

fn deep_check(zoom_log2: f64, maxiter: u64, types: &[NumType], stride: u32) {
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96, 54);
    let mut rep = String::from(
        "| Formel | Zoom | Typ | Stichproben | anders | chaotisch innen | **stabil** | Submits |\n|---|---|---|---:|---:|---:|---:|---:|\n",
    );
    let mut fails = Vec::new();
    for f in FormulaId::all().filter(|f| f.info().path == fz_core::ComputePath::Deep) {
        let Some(mut loc) = location(f, zoom_log2) else {
            fails.push(format!("{}: kein Testort", f.key()));
            continue;
        };
        loc.max_iter = maxiter;
        let orbit = Arc::new(hp_ref::reference_orbit(f, &loc, maxiter, None));
        let truth = truth_samples(&loc, w, h, stride);
        let bla = if f.info().bla {
            let dc = fz_core::Fexp::new(loc.spacing(h).m * ((w * w + h * h) as f64).sqrt() * 0.5, loc.spacing(h).e);
            [-24, -40].map(|e| fz_core::bla::build(&orbit, dc, &fz_core::bla::BlaOptions { epsilon_log2: e, min_level: 3 }).map(Arc::new))
        } else {
            [None, None]
        };
        for &ty in types {
            if ty.has_bla() && !f.info().bla {
                continue;
            }
            if loc.spacing(h).log2_abs() < ty.min_spacing_log2() {
                continue;
            }
            let (g, l) = gpu().unwrap();
            let r = g.r.upload_reference(orbit.clone(), bla[usize::from(ty.is_df())].clone()).expect("Referenz");
            let (raw, prog) = g.render(&deep_desc(&loc, w, h, r, ty));
            drop(l);
            let c = compare_deep(&loc, w, h, &raw, stride, &truth);
            let esc: Vec<u64> = truth.iter().filter_map(|t| t.2).collect();
            let line = format!(
                "| {} | 2^{:.0} | {} | {} ({} innen, n {}–{}) | {} | {} | {} | {} |",
                f.key(),
                zoom_log2,
                ty.key(),
                c.samples,
                c.samples - esc.len(),
                esc.iter().min().copied().unwrap_or(0),
                esc.iter().max().copied().unwrap_or(0),
                c.differ,
                c.late_escape,
                c.stable,
                prog.submits
            );
            let _ = writeln!(rep, "{line}");
            // dfexp: 0 echte Fehler; f32-Mantisse: höchstens 1 % der Stichproben (K2/K3: ≤ 0,1 %)
            let limit = if ty.is_df() { 0 } else { (c.samples / 100).max(1) };
            if c.stable > limit || c.late_escape * 50 > c.samples {
                fails.push(format!("{line} {}", c.examples.join("; ")));
            }
        }
    }
    eprintln!("[deep] GPU gegen dashu (direkt), {w}×{h}, jedes {stride}. Pixel:\n{rep}");
    assert!(fails.is_empty(), "Echte Fehler:\n{}", fails.join("\n"));
}

#[test]
fn deep_all_formulas_1e10() {
    let _serial = crate::common::serial();
    deep_check(33.22, 4000, &[NumType::F32, NumType::F32r, NumType::Fexp, NumType::Dfexp, NumType::F32rBla, NumType::DfexpBla], 3);
}

#[test]
#[ignore]
fn deep_all_formulas_1e30() {
    let _serial = crate::common::serial();
    deep_check(99.66, 10000, &[NumType::F32, NumType::F32r, NumType::Dfexp, NumType::F32rBla, NumType::FexpBla, NumType::DfexpBla], 3);
}

/// Empfindlichkeit der Wahrheit an abweichenden Pixeln: `FZ_DEBUG_FORMULA=burning_ship`.
#[test]
#[ignore]
fn debug_deep_sensitivity() {
    let _serial = crate::common::serial();
    let name = std::env::var("FZ_DEBUG_FORMULA").unwrap_or_else(|_| "burning_ship".into());
    let zl: f64 = std::env::var("FZ_DEBUG_ZOOM").ok().and_then(|s| s.parse().ok()).unwrap_or(33.22);
    let f = FormulaId::all().find(|f| f.key() == name).unwrap();
    let mut loc = location(f, zl).unwrap();
    loc.max_iter = 4000;
    let (w, h) = (96, 54);
    let orbit = Arc::new(hp_ref::reference_orbit(f, &loc, loc.max_iter, None));
    eprintln!("Referenz: {} Einträge, entkommen {:?}", orbit.z.len(), orbit.escaped_at);
    let truth = truth_samples(&loc, w, h, 3);
    let mut raws = Vec::new();
    for ty in [NumType::F32r, NumType::Dfexp] {
        let (g, _l) = gpu().unwrap();
        let r = g.r.upload_reference(orbit.clone(), None).unwrap();
        raws.push((ty, g.render(&deep_desc(&loc, w, h, r, ty)).0));
    }
    let prec = loc.frac_bits as usize + 64;
    let mut shown = 0;
    let mut hist = std::collections::BTreeMap::new();
    for &(x, y, t) in &truth {
        let pd = raws[1].1.get(x, y);
        let gd = if pd.flags & fz_core::types::flags::ESCAPED != 0 { Some(pd.n as u64) } else { None };
        if let (Some(a), Some(b)) = (gd, t) {
            *hist.entry((a as i64 - b as i64).clamp(-50, 50)).or_insert(0) += 1;
        }
        if gd != t && shown < 8 {
            shown += 1;
            let pf = raws[0].1.get(x, y);
            let mut s = format!("({x},{y}) Wahrheit {t:?} dfexp {gd:?} f32r {}", pf.n);
            for d in [1e-9, 1e-6, 1e-3] {
                let (a, b) = hp_ref::pixel_hp(&loc, x as f64 + d, y as f64, w, h, prec);
                let (a2, b2) = hp_ref::pixel_hp(&loc, x as f64 - d, y as f64, w, h, prec);
                s += &format!(" | ±{d:e}: {:?} {:?}", hp_ref::direct_n(f, &a, &b, loc.max_iter), hp_ref::direct_n(f, &a2, &b2, loc.max_iter));
            }
            eprintln!("{s}");
        }
    }
    eprintln!("Δn dfexp − Wahrheit: {hist:?}");
}

/// Starker Test der Delta-Formeln: flacher Zoom (2^8) an den Testorten, höchstens 300 Iterationen,
/// alle Deep-Formeln und Typen gegen die direkte Hochpräzision (dashu; f64 reicht hier nicht: die
/// Betragsformeln haben chaotische Attraktoren im Inneren, f64 verliert dort nach ~200 Schritten
/// die Spur). Chaos-Test bei ±1e-6 Pixel: Ändert sich die Wahrheit dort nicht, muss die GPU sie
/// treffen.
#[test]
fn deep_shallow_matches_truth() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96, 54);
    let mut rep = String::from("| Formel | Typ | Stichproben (innen) | anders | chaotisch innen | **stabil** |\n|---|---|---:|---:|---:|---:|\n");
    let mut fails = Vec::new();
    for f in FormulaId::all().filter(|f| f.info().path == fz_core::ComputePath::Deep) {
        let mut loc = location(f, 33.22).unwrap();
        loc.zoom_log2 = 8.0;
        loc.max_iter = 300;
        let orbit = Arc::new(hp_ref::reference_orbit(f, &loc, loc.max_iter, None));
        let truth = truth_samples(&loc, w, h, 2);
        let inner = truth.iter().filter(|t| t.2.is_none()).count();
        let dc = fz_core::Fexp::new(loc.spacing(h).m * 60.0, loc.spacing(h).e);
        let bla = if f.info().bla { fz_core::bla::build(&orbit, dc, &fz_core::bla::BlaOptions::GPU_F32).map(Arc::new) } else { None };
        for ty in [NumType::F32, NumType::F32r, NumType::Fexp, NumType::Dfexp, NumType::F32rBla, NumType::DfexpBla] {
            if ty.has_bla() && !f.info().bla {
                continue;
            }
            let (g, l) = gpu().unwrap();
            let r = g.r.upload_reference(orbit.clone(), bla.clone()).unwrap();
            let (raw, _) = g.render(&deep_desc(&loc, w, h, r, ty));
            drop(l);
            let c = compare_deep_eps(&loc, w, h, &raw, &truth, 1e-6, Some(if ty.is_df() { 48 } else { 24 }));
            let _ = writeln!(rep, "| {} | {} | {} ({inner}) | {} | {} | {} |", f.key(), ty.key(), c.samples, c.differ, c.late_escape, c.stable);
            // dfexp: keine echten Fehler, f32-Mantisse ≤ 0,5 %; spätes Entkommen aus chaotischen Inneren
            // (Betragsformeln) ≤ 2 %
            let limit = if ty.is_df() { 0 } else { c.samples / 200 };
            if c.stable > limit || c.late_escape * 50 > c.samples {
                fails.push(format!("{} {}: {} stabile Fehler, {} chaotisch innen {}", f.key(), ty.key(), c.stable, c.late_escape, c.examples.join("; ")));
            }
        }
    }
    eprintln!("[deep-flach] Zoom 2^8, max. 300 It., {w}×{h} (jedes 2. Pixel), gegen dashu:\n{rep}");
    assert!(fails.is_empty(), "{fails:?}");
}

#[test]
#[ignore]
fn debug_shallow_abs() {
    let _serial = crate::common::serial();
    let name = std::env::var("FZ_DEBUG_FORMULA").unwrap_or_else(|_| "burning_ship".into());
    let f = FormulaId::all().find(|f| f.key() == name).unwrap();
    let mut loc = location(f, 33.22).unwrap();
    loc.zoom_log2 = std::env::var("FZ_DEBUG_ZOOM").ok().and_then(|s| s.parse().ok()).unwrap_or(12.0);
    loc.max_iter = 3000;
    let (w, h) = (96, 54);
    let orbit = Arc::new(hp_ref::reference_orbit(f, &loc, loc.max_iter, None));
    eprintln!("Referenz: {} Einträge, entkommen {:?}", orbit.z.len(), orbit.escaped_at);
    let (g, _l) = gpu().unwrap();
    let r = g.r.upload_reference(orbit.clone(), None).unwrap();
    let deep = g.render(&deep_desc(&loc, w, h, r, NumType::Dfexp)).0;
    let std = g.render(&FrameDesc::standard(&loc, w, h)).0;
    for (x, y) in [(10u32, 10u32), (48, 27), (80, 40), (5, 50), (60, 5), (30, 30)] {
        let c = crate::cpu_ref::pixel(&loc, crate::cpu_ref::pixel_point(&loc, x, y, w, h));
        let d = deep.get(x, y);
        let s = std.get(x, y);
        let prec = loc.frac_bits as usize + 64;
        let (a, b) = hp_ref::pixel_hp(&loc, x as f64, y as f64, w, h, prec);
        eprintln!("({x},{y}) cpu f64 n={} kind={} | hp {:?} | gpu deep n={} fl={} | gpu std n={} fl={}", c.n, c.kind, hp_ref::direct_n(f, &a, &b, loc.max_iter), d.n, d.flags, s.n, s.flags);
    }
}

#[test]
#[ignore]
fn debug_perturbation_hp() {
    let _serial = crate::common::serial();
    for (f, pts) in [(FormulaId::PerpendicularMandelbrot, [(77u32, 1u32), (87, 1), (27, 7), (39, 7)]), (FormulaId::BurningShip, [(41, 1), (13, 5), (29, 7), (65, 9)])] {
        let mut loc = location(f, 33.22).unwrap();
        loc.zoom_log2 = 8.0;
        loc.max_iter = 300;
        let (w, h) = (96, 54);
        let orb = hp_ref::orbit_hp(f, &loc, 300);
        let prec = loc.frac_bits as usize + 64;
        for (x, y) in pts {
            let (a, b) = hp_ref::pixel_hp(&loc, x as f64, y as f64, w, h, prec);
            let direct = hp_ref::direct_n(f, &a, &b, 300);
            let ca = &a - &orb[0].0.clone();
            let ca = ca - hp_ref::hp_fixed(&loc.center_re, loc.frac_bits, prec);
            let cb = &b - &hp_ref::hp_fixed(&loc.center_im, loc.frac_bits, prec);
            let pert = hp_ref::perturbed_n(f, &orb, &ca, &cb, 300);
            eprintln!("{} ({x},{y}): direkt {direct:?} Perturbation (dashu) {pert:?}  [Orbit {} Einträge]", f.key(), orb.len());
        }
    }
}

#[test]
#[ignore]
fn debug_perturbation_lowprec() {
    let _serial = crate::common::serial();
    for (f, pts) in [(FormulaId::PerpendicularMandelbrot, [(77u32, 1u32), (87, 1), (27, 7), (39, 7)]), (FormulaId::BurningShip, [(41, 1), (13, 5), (29, 7), (65, 9)])] {
        let mut loc = location(f, 33.22).unwrap();
        loc.zoom_log2 = 8.0;
        loc.max_iter = 300;
        let (w, h) = (96, 54);
        let orb = hp_ref::orbit_hp(f, &loc, 300);
        let prec = loc.frac_bits as usize + 64;
        for (x, y) in pts {
            let (a, b) = hp_ref::pixel_hp(&loc, x as f64, y as f64, w, h, prec);
            let ca = &a - &hp_ref::hp_fixed(&loc.center_re, loc.frac_bits, prec);
            let cb = &b - &hp_ref::hp_fixed(&loc.center_im, loc.frac_bits, prec);
            let mut s = format!("{} ({x},{y}):", f.key());
            for p in [24usize, 40, 48, 53, 64, 100] {
                let o: Vec<_> = orb.iter().map(|(u, v)| (u.clone().with_precision(p).value(), v.clone().with_precision(p).value())).collect();
                let r = hp_ref::perturbed_n(f, &o, &ca.clone().with_precision(p).value(), &cb.clone().with_precision(p).value(), 300);
                s += &format!(" {p} Bit: {r:?}");
            }
            eprintln!("{s}");
        }
    }
}
