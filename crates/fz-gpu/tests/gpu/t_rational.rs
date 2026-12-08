//! P4-C1: GPU = CPU für die rationalen Klassen K4 (Newton, Halley) und K5 (Nova, Magnet) im
//! allgemeinen Deep-Weg (`fz_gpu` `generic.rs` / `deep_generic.wgsl` gegen
//! `fz_core::render::pixel_generic`). Abnahme wie ADR 004: höchstens 0,05 % stabile Fehler nach
//! K5-Lesart (GPU-Ergebnis bei der CPU auch um 10⁻² Pixel verschoben nicht zu finden, CPU-Ergebnis
//! bei 10⁻⁸ Pixel Verschiebung fest). Orte: Auto-Zoom von `deepcheck rational-find`
//! (`docs/messungen/p4-tiefzoom.md` §6).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fz_core::frame::{FrameSpec, no_progress};
use fz_core::render::{GenericContext, GenericOptions, generic_tile};
use fz_core::types::flags;
use fz_core::{FormulaId, Location, RawImage};
use fz_gpu::{DeepMapDesc, FrameDesc, PathSpec};

use crate::common::{gpu, par_map};

/// (Formel, Mitte re, im, Zoom log2, max_iter, Julia-Parameter)
#[allow(clippy::type_complexity)]
fn places() -> Vec<(&'static str, &'static str, &'static str, f64, u64, Option<(f64, f64)>)> {
    vec![
        ("newton3", "1.739585144377846940018065025777659838199373508443587", "2.353914613533563490479732174079778566740880909869765", 100.0, 400, None),
        ("newton3", "1.739585144377846940018065025779855420097225946641301329880751504504026036533145304621219107586443707275393168568225140457659200396037897148705146337169656492711270839001826481303419549164610450534898909437034427444917045252812771310742236733861142724119975346392738739031477299493767517519880576197196851808826140522033792", "2.353914613533563490479732174078991353874722878484170800204945215378169996564922575769151822825482718153304105713750244115753512425095707415958928400075760220369086409312904863741599465565317700259604956138138500455742039365645779127777116099315772192699017386867100950096285238538265324641946613359279912637298181886485441", 997.0, 3200, None),
        ("newton4", "-1.199665970989415376923589898341495626026344778756808464317840774203343039266361323241154090716456732268519711709123175331", "1.29283478719934738168967526243527640568776020494833796843161280217880353162234821392725916335583096215690890950693811907", 332.0, 1600, None),
        ("newton5", "-4.532487263738736498745035970500140206701981843682908", "0.006500794707592288722664675931491776689834387202663", 100.0, 800, None),
        ("newton_cycle", "2.381084299534377977212310143446384649409133252978338567196476353812830646735642640435172554232314248095441196090920431131", "0", 332.0, 800, None),
        ("newton8", "-1.089425634051538927419235031813128440570330107331644869975411921534999587143904069759605930500153152507475294612378320057", "0.861264478694659493635208293158469920774853669181838863114875188053019737768651546483504886321447830714793237796346589588", 332.0, 3200, None),
        ("halley3", "-1.956043427137143540559215730708261201192561441808443704598759244806597327505289433035589827333050468145474369223789581611771600885312874721435227374556274609460333163738665046520132123231482966971373374011788910952116601358084468784251448682669383659370566175666127167148043146252216042026670242138899789310881792702549572", "0", 997.0, 1600, None),
        ("magnet2", "1.605462197016569176863514985924571928549719391922531", "0.619766636262417001147887807850136516600721274388308", 100.0, 500, None),
        ("nova", "-0.867586555511883300998699124130385652340685390709517282653346530927429934680520856308129137054336857175465001861962661387", "0.024935242005841636200885021370047333903389756433969362566475520538461635522359876586515180815091233028604210491690024973", 332.0, 200, Some((-0.5, 0.0))),
        ("magnet1", "-1.553693488180341719838291049498201949850458731593670825581644644967008164835443346516766069806591967437696717443238631896", "-1.406883315297287041461960051433389443652003452915810506512236596251027107703650797773434786460758002283808501917716380902", 332.0, 1000, Some((1.5, 0.5))),
    ]
}

fn location(p: &(&str, &str, &str, f64, u64, Option<(f64, f64)>)) -> Location {
    let f = FormulaId::all().find(|f| f.key() == p.0).expect("Formel");
    let mut l = Location::from_decimal(f, p.1, p.2, p.3).expect("Ort");
    l.max_iter = p.4;
    l.julia = p.5;
    l
}

/// (Art, n, Wurzel)
fn key_of(p: &fz_core::RawPixel) -> (u32, u32, u32) {
    (p.flags & (flags::ESCAPED | flags::INTERIOR | flags::CONVERGED), p.n, flags::root_index(p.flags))
}

fn close(a: (u32, u32, u32), b: (u32, u32, u32)) -> bool {
    a.0 == b.0 && a.2 == b.2 && a.1.abs_diff(b.1) <= 1
}

fn cpu_render(loc: &Location, set: &Arc<fz_core::hpstep::GenSet>, w: u32, h: u32) -> RawImage {
    let frame = FrameSpec::new(loc, w, h);
    let ctx = GenericContext::new(&frame, set.clone(), GenericOptions::default());
    generic_tile(&ctx, &frame.full_tile(), &AtomicBool::new(false), &no_progress).expect("Kachel").0
}

#[test]
fn rational_gpu_matches_cpu() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96u32, 54u32);
    let mut rep = String::from("| Formel | Zoom | Pixel | GPU ≠ CPU | stabil (1e-2 px) | K5-Lesart | Zeit GPU |\n|---|---|---:|---:|---:|---:|---:|\n");
    let mut fails = Vec::new();
    for p in places() {
        let loc = location(&p);
        let frame = FrameSpec::new(&loc, w, h);
        let r = fz_core::reference::auto_reference(&frame, &Default::default(), &AtomicBool::new(false), &no_progress).expect("Referenz");
        let set = r.generic.clone().expect("allgemeiner Satz");
        let cpu = cpu_render(&loc, &set, w, h);
        let plan = fz_core::paramap::deep_capability(&loc).expect("Plan");
        let t0 = std::time::Instant::now();
        let raw = {
            let (g, _lk) = gpu().unwrap();
            let dref = g.r.upload_generic_set(set.clone(), r.orbit.ref_offset).expect("Upload");
            let desc = FrameDesc {
                location: loc.clone(),
                width: w,
                height: h,
                tile: None,
                path: PathSpec::Deep { reference: dref, number_type: None, iters_hint: None, quality: false },
                distance_estimation: false,
                progressive: true,
                ref_offset: Some(r.offset_from(&loc)),
                deep: Some(DeepMapDesc::new(&plan, &loc, &loc)),
            };
            let (raw, pr) = g.render(&desc);
            assert!(pr.gpu_ms_max < 400.0, "Submit {} ms", pr.gpu_ms_max);
            raw
        };
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let n = (w * h) as usize;
        let mism: Vec<usize> = (0..n).filter(|&i| !close(key_of(&raw.pixels[i]), key_of(&cpu.pixels[i]))).collect();
        let verdict = par_map(mism.clone(), |i| {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let want = key_of(&raw.pixels[i]);
            let shifted = |r: f64, k: u32| {
                let a = k as f64 * std::f64::consts::FRAC_PI_4;
                let mut l2 = loc.clone();
                l2.pan_pixels(r * a.cos(), r * a.sin(), h);
                let frame = FrameSpec::new(&l2, w, h);
                let ctx = GenericContext::new(&frame, set.clone(), GenericOptions::default());
                key_of(&ctx.pixel(x, y))
            };
            let stable = !(0..8).any(|k| close(shifted(1e-2, k), want));
            let k5 = stable && (0..8).all(|k| close(shifted(1e-8, k), key_of(&cpu.pixels[i])));
            (stable, k5)
        });
        let stable = verdict.iter().filter(|v| v.0).count();
        let k5 = verdict.iter().filter(|v| v.1).count();
        rep.push_str(&format!("| {} | 2^{:.0} | {n} | {} | {stable} | {k5} | {ms:.0} ms |\n", p.0, p.3, mism.len()));
        if k5 as f64 > 0.0005 * n as f64 {
            fails.push(format!("{} 2^{:.0}: {k5} stabile Fehler", p.0, p.3));
        }
    }
    eprintln!("{rep}");
    assert!(fails.is_empty(), "{fails:?}");
}

/// Langsam (`--ignored`): GPU gegen CPU nahe den tiefen Minibrots der Validierung (Nova p = 61.416 mit
/// 200.000 Iterationen, Magnet I p = 24.808 mit 50.000), 48×27. Die Orte sind transient-chaotisch:
/// Schon CPU und Festkomma-Wahrheit unterscheiden sich dort bei bis zu 70 % der Pixel, alle erklärt
/// (präzisionschaotisch bzw. unbestimmt auf 10⁻¹² Pixel, `docs/messungen/p4-tiefzoom.md` §6.3). Pixelweise
/// Gleichheit ist deshalb kein Maßstab; verglichen werden Innenanteil und mittleres n.
#[test]
#[ignore]
fn rational_gpu_matches_cpu_minibrot() {
    let _serial = crate::common::serial();
    if gpu().is_none() {
        return;
    }
    let (w, h) = (48u32, 27u32);
    #[allow(clippy::type_complexity)]
    let spots: [(&str, &str, &str, f64, u64, Option<(f64, f64)>); 2] = [
        ("nova", "-0.365345048154601639720572348452456692991943067507363", "0.050694267913858332758202967371425736947988000721797", 100.0, 200_000, None),
        ("magnet1", "-0.026623473490255679824403027763293117046469155213072", "1.11286686614237434476340105112007740799326996908", 100.0, 50_000, None),
    ];
    for p in spots {
        let loc = location(&p);
        let frame = FrameSpec::new(&loc, w, h);
        let r = fz_core::reference::auto_reference(&frame, &Default::default(), &AtomicBool::new(false), &no_progress).expect("Referenz");
        let set = r.generic.clone().expect("allgemeiner Satz");
        let cpu = cpu_render(&loc, &set, w, h);
        let plan = fz_core::paramap::deep_capability(&loc).expect("Plan");
        let raw = {
            let (g, _lk) = gpu().unwrap();
            let dref = g.r.upload_generic_set(set.clone(), r.orbit.ref_offset).expect("Upload");
            let desc = FrameDesc {
                location: loc.clone(),
                width: w,
                height: h,
                tile: None,
                path: PathSpec::Deep { reference: dref, number_type: None, iters_hint: None, quality: false },
                distance_estimation: false,
                progressive: true,
                ref_offset: Some(r.offset_from(&loc)),
                deep: Some(DeepMapDesc::new(&plan, &loc, &loc)),
            };
            g.render(&desc).0
        };
        let inner = |img: &RawImage| img.pixels.iter().filter(|p| p.flags & flags::INTERIOR != 0).count();
        let mean_n = |img: &RawImage| {
            let v: Vec<f64> = img.pixels.iter().filter(|p| p.flags & flags::INTERIOR == 0).map(|p| p.n as f64).collect();
            v.iter().sum::<f64>() / v.len().max(1) as f64
        };
        let n = (w * h) as usize;
        let mism = (0..n).filter(|&i| !close(key_of(&raw.pixels[i]), key_of(&cpu.pixels[i]))).count();
        let (ic, ig) = (inner(&cpu), inner(&raw));
        let (mc, mg) = (mean_n(&cpu), mean_n(&raw));
        eprintln!("{} 2^{}: innen CPU {ic} / GPU {ig}, mittleres n {mc:.0} / {mg:.0}, pixelweise abweichend {mism} von {n}", p.0, p.3);
        assert!(ic.abs_diff(ig) * 20 <= n, "Innenanteil weicht ab");
        assert!((mc - mg).abs() <= 0.1 * mc, "mittleres n weicht ab");
    }
}
