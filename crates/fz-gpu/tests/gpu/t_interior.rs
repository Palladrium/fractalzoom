//! P5 (docs/entwurf/v2-funktionen.md §1.9): Innenerkennung und Zyklus-Schleife auf der GPU.
//!
//! - GPU = CPU bei der Einstufung innen/außen (≥ 99,9 % der Pixel, Abnahme 2);
//! - entkommene Pixel mit und ohne Merkmal bitgleich (das Merkmal ändert die Arithmetik nicht);
//! - Zyklus-Schleife: gleiche Ergebnisse wie mit der vollen Referenz.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fz_core::bla::{self, BlaOptions};
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::reference::{self, OrbitOptions, PeriodStop};
use fz_core::render::{DeepContext, DeepOptions, deep_tile};
use fz_core::types::{RawImage, flags};
use fz_core::{FormulaId, Location, RefPoint};
use fz_gpu::{DeepFx, DeepMapDesc, FrameDesc, NumType, PathSpec};

use crate::common::gpu;

/// Testfall: Name, Ort, optional Kern-Referenz (Ort, Periode), Zahlentypen.
type Case<'a> = (&'a str, &'a Location, Option<(&'a Location, u32)>, Vec<NumType>);

fn k5(text: &str, zoom_log10: f64, max_iter: u64) -> Location {
    let coord = |which: &str| {
        text.lines().find_map(|l| l.trim().strip_prefix(&format!("{which}=")).map(str::to_string)).unwrap_or_default()
    };
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, &coord("re"), &coord("im"), zoom_log10 * 10f64.log2()).unwrap();
    l.max_iter = max_iter;
    l
}

fn gpu_render(loc: &Location, w: u32, h: u32, r: &reference::Reference, ty: NumType, interior: bool) -> RawImage {
    let (g, _l) = gpu().expect("GPU");
    let frame = FrameSpec::new(loc, w, h);
    let table = if ty.has_bla() {
        bla::build(&r.orbit, bla::dc_max_for(&frame, r), &BlaOptions { epsilon_log2: ty.bla_epsilon_log2(), min_level: 3 }).map(Arc::new)
    } else {
        None
    };
    let dref = g.r.upload_reference_set(&r.set(), &[table]).expect("Upload");
    let mut d = FrameDesc::deep(loc, w, h, dref);
    if let PathSpec::Deep { number_type, .. } = &mut d.path {
        *number_type = Some(ty);
    }
    let plan = fz_core::paramap::deep_capability(loc).expect("Deep-Weg");
    let mut dm = DeepMapDesc::new(&plan, loc, loc);
    dm.fx = DeepFx { interior, stripe: false };
    d.deep = Some(dm);
    g.render(&d).0
}

fn cpu_render(loc: &Location, w: u32, h: u32, r: &reference::Reference, interior: bool) -> RawImage {
    let frame = FrameSpec::new(loc, w, h);
    let table = bla::build(&r.orbit, bla::dc_max_for(&frame, r), &BlaOptions::CPU_F64);
    let ctx = DeepContext::with_options(&frame, r, DeepOptions { bla: vec![table.as_ref()], interior, ..Default::default() });
    deep_tile(&ctx, &frame.full_tile(), &AtomicBool::new(false), &no_progress).expect("CPU").0
}

fn reference_of(loc: &Location, h: u32, nucleus: Option<(&Location, u32)>, cycle: bool) -> reference::Reference {
    let cancel = AtomicBool::new(false);
    let mut l = loc.clone();
    l.ensure_precision(h);
    let bits = fz_core::location::bits_for_zoom(l.zoom_log2, h) + 40;
    match nucleus {
        Some((nl, p)) => {
            let pt = RefPoint::center_of(nl).with_frac_bits(bits.max(nl.frac_bits));
            let o = OrbitOptions { stop: PeriodStop::Nucleus { period: p }, ..OrbitOptions::new(loc.max_iter) };
            reference::compute(loc.formula, &pt, &l, &o, &cancel, &no_progress).expect("Referenz")
        }
        None => {
            let pt = RefPoint::center_of(&l).with_frac_bits(bits);
            let sp = FrameSpec::new(&l, (h * 16).div_ceil(9), h).spacing_log2();
            let o = OrbitOptions { cycle_spacing_log2: cycle.then_some(sp), ..OrbitOptions::new(loc.max_iter) };
            reference::compute(loc.formula, &pt, &l, &o, &cancel, &no_progress).expect("Referenz")
        }
    }
}

fn esc(f: u32) -> bool {
    f & flags::ESCAPED != 0
}

#[test]
fn interior_gpu_matches_cpu_and_keeps_escaped_pixels() {
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96u32, 54u32);
    let mut sea = Location::from_decimal(FormulaId::Mandelbrot, "-0.7436438870371587", "0.1318259042053120", (2.0f64 / 2e-7).log2()).unwrap();
    sea.max_iter = 20_000;
    let n97 = k5(include_str!("../../../fz-engine/bench/m1e97.txt"), (2.0 / (1.5 * 3.745e-98f64)).log10(), 2_000_000);
    let mut m97 = n97.clone();
    m97.center_on_pixel(56.0, 24.0, w, h);
    let n333 = k5(include_str!("../../../fz-engine/bench/m2e333.txt"), 334.0 + (2.0 / (1.5 * 1.636f64)).log10(), 6_000_000);
    let mut m333 = n333.clone();
    m333.center_on_pixel(56.0, 24.0, w, h);
    let cases: Vec<Case> = vec![
        ("Seepferdchental 2e-7", &sea, None, vec![NumType::F32, NumType::F32r]),
        ("m1e97 Rand", &m97, Some((&n97, 20353)), vec![NumType::DfexpBla, NumType::F32r]),
        ("m2e333 Rand", &m333, Some((&n333, 162952)), vec![NumType::DfexpBla]),
    ];
    for (name, loc, nuc, types) in cases {
        let r = reference_of(loc, h, nuc, false);
        let cpu = cpu_render(loc, w, h, &r, true);
        let cpu_off = cpu_render(loc, w, h, &r, false);
        for ty in types {
            let on = gpu_render(loc, w, h, &r, ty, true);
            let off = gpu_render(loc, w, h, &r, ty, false);
            let (mut class_diff, mut base_diff, mut esc_changed, mut det, mut det_cpu) = (0usize, 0usize, 0usize, 0usize, 0usize);
            for (((g, o), c), co) in on.pixels.iter().zip(&off.pixels).zip(&cpu.pixels).zip(&cpu_off.pixels) {
                if esc(g.flags) != esc(c.flags) {
                    class_diff += 1;
                }
                // Grundlinie: dieselbe Rechnung ohne Merkmal (f32 gegen f64 unterscheidet sich am Rand)
                if esc(o.flags) != esc(co.flags) {
                    base_diff += 1;
                }
                if esc(g.flags) && g != o {
                    esc_changed += 1;
                }
                if !esc(g.flags) && esc(o.flags) {
                    esc_changed += 1; // auf der GPU früh innen, ohne Merkmal entkommen: falsch-positiv
                }
                det += usize::from(g.flags & flags::INTERIOR_EARLY != 0);
                det_cpu += usize::from(c.flags & flags::INTERIOR_EARLY != 0);
            }
            let n = on.pixels.len();
            eprintln!(
                "[innen] {name} {}: erkannt GPU {det}, CPU {det_cpu}; Einstufung anders als CPU {class_diff} von {n} (ohne Merkmal {base_diff}); entkommene Pixel verändert {esc_changed}",
                ty.key()
            );
            assert_eq!(esc_changed, 0, "{name} {}: Merkmal verändert Pixel", ty.key());
            assert!(class_diff.saturating_sub(base_diff) * 1000 <= n, "{name} {}: Einstufung GPU ≠ CPU", ty.key());
            assert!(det > 0, "{name} {}: nichts erkannt", ty.key());
        }
    }
}

#[test]
fn cycle_loop_gpu_matches_full_reference() {
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96u32, 54u32);
    let size = 3.745e-98f64;
    let mut l = k5(include_str!("../../../fz-engine/bench/m1e97.txt"), (2.0 / (0.35 * size)).log10(), 2_000_000);
    l.ensure_precision(h);
    l.add_offset(fz_core::CFexp::new(0.2 * size, 0.0, 0));
    let with = reference_of(&l, h, None, true);
    let plain = reference_of(&l, h, None, false);
    let c = with.orbit.cycle.expect("Zyklus-Schleife");
    for ty in [NumType::DfexpBla, NumType::F32r] {
        for interior in [false, true] {
            let a = gpu_render(&l, w, h, &with, ty, interior);
            let b = gpu_render(&l, w, h, &plain, ty, interior);
            let mut diff = 0;
            for (p, q) in a.pixels.iter().zip(&b.pixels) {
                if esc(p.flags) != esc(q.flags) || (esc(p.flags) && p.n != q.n) {
                    diff += 1;
                }
            }
            eprintln!(
                "[schleife] {} innen {interior}: Referenz {} statt {} Werte (n₀ = {}), {diff} Pixel anders",
                ty.key(),
                with.orbit.z.len(),
                plain.orbit.z.len(),
                c.start
            );
            assert_eq!(diff, 0, "{}: Schleife ändert Ergebnisse", ty.key());
        }
    }
}

/// P5 §2.6, Abnahme 3 (ADR 004): BLA der Betragsformeln auf der GPU gegen die CPU (dieselbe
/// Referenz). Gezählt werden **stabile Fehler**: Pixel, deren CPU-Ergebnis sich bei einer Verschiebung
/// um 10⁻⁶ Pixel nicht ändert (sonst präzisionschaotisch), und bei denen die GPU ein anderes `n` bzw.
/// eine andere Einstufung liefert. Grundlinie: GPU ohne BLA.
///
/// Stabil heißt zusätzlich: auf der CPU entkommen. An der Perpendicular-Burning-Ship-Stelle waren
/// sonst ≈ 44 % der „stabilen“ Pixel schon ohne BLA auf der GPU anders – präzisionschaotische
/// Innenpunkte (v1-stand.md §4), deren Menge mit jeder Rundung wechselt (AMD-iGPU: 698 ohne, 727
/// mit BLA). Geprüft wird, was die BLA **zusätzlich** ändert: Pixel, die die GPU ohne BLA richtig hat
/// und mit BLA nicht.
#[test]
fn abs_bla_gpu_matches_cpu() {
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96u32, 54u32);
    let spots = [
        (FormulaId::BurningShip, "-0.56759908218844517493882741691077512780561601315056", "0.732886649364843138806465244495755716789130133737624"),
        (FormulaId::Celtic, "-0.671893360912371522777300956808351883463651821607667", "1.189486556184535276020324617569188514463127675086756"),
        (FormulaId::Buffalo, "-1.116632639438358497585668470506635052570782078923276", "0.962462107976720860564200828810621195895861267493361"),
        (FormulaId::PerpendicularBurningShip, "-0.716239968486662594115218562437904530052052408347172", "-0.576101886552580566998572731520438084864689910982458"),
        (FormulaId::Tricorn, "0.64769204266104133392625641632130585146910277289454", "1.048398733375144690290209600807161800745651330165064"),
    ];
    let same = |a: &fz_core::RawPixel, b: &fz_core::RawPixel| esc(a.flags) == esc(b.flags) && (!esc(a.flags) || a.n == b.n);
    for (f, re, im) in spots {
        for zoom in [100.0, 332.0] {
            let mut loc = Location::from_decimal(f, re, im, zoom).unwrap();
            loc.max_iter = 16_000;
            let r = reference_of(&loc, h, None, false);
            let cpu = cpu_render(&loc, w, h, &r, false);
            let mut shifted = loc.clone();
            let s = loc.spacing(h);
            shifted.add_offset(fz_core::CFexp::new(s.m * 1e-6, 0.0, s.e));
            let cpu2 = cpu_render(&shifted, w, h, &r, false);
            // stabil = auf der CPU entkommen, mit gleichem `n` auch nach der Verschiebung (Innenpunkte der
            // Betragsformeln sind oft präzisionschaotisch, v1-stand.md §4, und zählen nicht)
            let stable: Vec<bool> = cpu.pixels.iter().zip(&cpu2.pixels).map(|(a, b)| esc(a.flags) && same(a, b)).collect();
            let ns = stable.iter().filter(|&&b| b).count();
            let errors = |img: &RawImage| {
                img.pixels.iter().zip(&cpu.pixels).zip(&stable).filter(|((g, c), st)| **st && !same(g, c)).count()
            };
            let plain = gpu_render(&loc, w, h, &r, NumType::Dfexp, false);
            let base = errors(&plain);
            // stabil und von der GPU ohne BLA richtig gerechnet
            let base_ok: Vec<bool> = plain.pixels.iter().zip(&cpu.pixels).zip(&stable).map(|((g, c), st)| *st && same(g, c)).collect();
            let nok = base_ok.iter().filter(|&&b| b).count();
            for ty in [NumType::DfexpBla, NumType::F32rBla] {
                let img = gpu_render(&loc, w, h, &r, ty, false);
                let d = errors(&img);
                let extra = img.pixels.iter().zip(&cpu.pixels).zip(&base_ok).filter(|((g, c), ok)| **ok && !same(g, c)).count();
                eprintln!(
                    "[betrag-bla] {} 2^{zoom:.0} {}: stabile Fehler {d} von {ns} stabilen ({} Pixel; GPU ohne BLA: {base}); durch die BLA neu: {extra} von {nok}",
                    f.key(),
                    ty.key(),
                    cpu.pixels.len()
                );
                if ty == NumType::DfexpBla {
                    assert!(extra * 2000 <= nok.max(1) + 2000, "{}: GPU-BLA weicht ab ({extra} von {nok})", f.key());
                }
            }
        }
    }
}

/// P5 §8, Abnahme 1: Rechnung aus dem Präfix-Strom (Orbit und BLA-Tabelle wachsen blockweise,
/// während der Auftrag schon rechnet) liefert **bitgleich** dieselben Rohdaten wie nacheinander.
#[test]
fn stream_matches_sequential_bitwise() {
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96u32, 54u32);
    let size = 3.745e-98f64;
    // Mitte im Minibrot m1e97 (Kern außerhalb): langer Orbit mit Zyklus-Schleife bzw. ohne
    let mut l = k5(include_str!("../../../fz-engine/bench/m1e97.txt"), (2.0 / (0.35 * size)).log10(), 1_000_000);
    l.ensure_precision(h);
    l.add_offset(fz_core::CFexp::new(0.2 * size, 0.0, 0));
    for cycle in [false, true] {
        let r = reference_of(&l, h, None, cycle);
        let frame = FrameSpec::new(&l, w, h);
        let dcm = bla::dc_max_for(&frame, &r);
        for ty in [NumType::DfexpBla, NumType::F32rBla, NumType::F32r] {
            for interior in [false, true] {
                let (g, _lk) = gpu().expect("GPU");
                let opts = BlaOptions { epsilon_log2: ty.bla_epsilon_log2(), min_level: 3 };
                let table = if ty.has_bla() { bla::build(&r.orbit, dcm, &opts).map(Arc::new) } else { None };
                let plan = fz_core::paramap::deep_capability(&l).expect("Deep-Weg");
                let mk_desc = |dref: Arc<fz_gpu::DeepReference>| {
                    let mut d = FrameDesc::deep(&l, w, h, dref);
                    if let PathSpec::Deep { number_type, .. } = &mut d.path {
                        *number_type = Some(ty);
                    }
                    let mut dm = DeepMapDesc::new(&plan, &l, &l);
                    dm.fx = DeepFx { interior, stripe: false };
                    d.deep = Some(dm);
                    d.ref_offset = Some(r.orbit.ref_offset);
                    d
                };
                // nacheinander
                let seq = g.render(&mk_desc(g.r.upload_reference_set(&r.set(), std::slice::from_ref(&table)).unwrap())).0;
                // Strom: Orbit in Blöcken zu 2^14, Tabelle schrittweise, Auftrag rechnet dazwischen
                let z = &r.orbit.z;
                let stream = g.r.create_stream(l.formula, ty.orbit_format(), z.len() as u64 + 2, ty.has_bla().then_some(3)).unwrap();
                let stub = Arc::new(fz_core::ReferenceOrbit { z: z[..2].to_vec(), cycle: None, ..(*r.orbit).clone() });
                let dref = g.r.stream_reference(&stream, stub).unwrap();
                let mut job = g.r.create_job(&mk_desc(dref), None).unwrap();
                let mut inc = ty.has_bla().then(|| bla::IncrementalBla::new(l.formula, dcm, &opts).unwrap());
                let mut sent = 0usize;
                let mut steps = 0u32;
                let mut parked_steps = 0u32;
                while sent < z.len() {
                    let n = (z.len() - sent).min(1 << 14);
                    stream.append(&g.r, sent, &z[sent..sent + n]).unwrap();
                    if let Some(inc) = inc.as_mut() {
                        inc.push(sent, &z[sent..sent + n]);
                        for (lv, first, e) in inc.take_new() {
                            stream.append_bla(&g.r, lv, first, e).unwrap();
                        }
                    }
                    sent += n;
                    let p = g.r.step(&mut job, g.target()).unwrap();
                    steps += 1;
                    parked_steps += u32::from(!p.finished);
                }
                stream.finish(z.len(), r.orbit.cycle);
                let p = g.r.run_to_end(&mut job, g.target()).unwrap();
                let st = g.r.read_raw(&job).unwrap();
                let diff = seq.pixels.iter().zip(&st.pixels).filter(|(a, b)| a != b).count();
                eprintln!(
                    "[strom] Schleife {cycle} {} innen {interior}: {} Werte in {steps} Schritten ({parked_steps} vor dem Ende offen), {} Submits; bitgleich: {}",
                    ty.key(),
                    z.len(),
                    p.submits,
                    if diff == 0 { "ja".to_string() } else { format!("NEIN, {diff} Pixel") }
                );
                assert_eq!(diff, 0, "Strom ≠ nacheinander");
            }
        }
    }
}

/// P5 §5: Stripe auf der GPU gegen die CPU (Zusatzkanal), dazu Färbung CPU = GPU (±1 je Kanal).
#[test]
fn stripe_gpu_matches_cpu() {
    if gpu().is_none() {
        return;
    }
    let (w, h) = (96u32, 54u32);
    let sp = fz_core::stripe::StripeParams { density: 5, alpha_log2: 4 };
    let mut sea = Location::from_decimal(FormulaId::Mandelbrot, "-0.7436438870371587", "0.1318259042053120", (2.0f64 / 2e-5).log2()).unwrap();
    sea.max_iter = 5_000;
    let n97 = k5(include_str!("../../../fz-engine/bench/m1e97.txt"), (2.0 / (1.5 * 3.745e-98f64)).log10(), 200_000);
    let mut m97 = n97.clone();
    m97.center_on_pixel(56.0, 24.0, w, h);
    let mut bs = Location::from_decimal(FormulaId::BurningShip, "-0.56759908218844517493882741691077512780561601315056", "0.732886649364843138806465244495755716789130133737624", 100.0).unwrap();
    bs.max_iter = 16_000;
    let cases: Vec<Case> = vec![
        ("Seepferdchental 2e-5", &sea, None, vec![NumType::F32, NumType::F32r]),
        ("m1e97 Rand", &m97, Some((&n97, 20353)), vec![NumType::DfexpBla]),
        ("Burning Ship 1e30", &bs, None, vec![NumType::DfexpBla]),
    ];
    for (name, loc, nuc, types) in cases {
        let r = reference_of(loc, h, nuc, false);
        let frame = FrameSpec::new(loc, w, h);
        let table = bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions::CPU_F64);
        let ctx = DeepContext::with_options(&frame, &r, DeepOptions { bla: vec![table.as_ref()], stripe: Some(sp), ..Default::default() });
        let (cpu, caux, _) = fz_core::render::deep_tile_aux(&ctx, &frame.full_tile(), &AtomicBool::new(false), &no_progress).unwrap();
        for ty in types {
            let (g, _lk) = gpu().expect("GPU");
            let t = if ty.has_bla() {
                bla::build(&r.orbit, bla::dc_max_for(&frame, &r), &BlaOptions { epsilon_log2: ty.bla_epsilon_log2(), min_level: 3 }).map(Arc::new)
            } else {
                None
            };
            let dref = g.r.upload_reference_set(&r.set(), &[t]).unwrap();
            let mut d = FrameDesc::deep(loc, w, h, dref);
            if let PathSpec::Deep { number_type, .. } = &mut d.path {
                *number_type = Some(ty);
            }
            let plan = fz_core::paramap::deep_capability(loc).unwrap();
            let mut dm = DeepMapDesc::new(&plan, loc, loc);
            dm.fx = DeepFx { interior: false, stripe: true };
            dm.stripe = sp;
            d.deep = Some(dm);
            let mut job = g.r.create_job(&d, None).unwrap();
            g.r.run_to_end(&mut job, g.target()).unwrap();
            let raw = g.r.read_raw(&job).unwrap();
            let aux = g.r.read_aux(&job).unwrap().expect("Zusatzkanal");
            let (mut sum, mut max, mut cnt) = (0.0f64, 0.0f64, 0usize);
            for i in 0..raw.pixels.len() {
                let (p, c) = (raw.pixels[i], cpu.pixels[i]);
                if esc(p.flags) && esc(c.flags) && p.n == c.n && (p.frac - c.frac).abs() < 1e-3 {
                    let dlt = (aux[i].stripe - caux[i].stripe).abs() as f64;
                    sum += dlt;
                    max = max.max(dlt);
                    cnt += 1;
                }
            }
            eprintln!("[stripe-gpu] {name} {}: {cnt} vergleichbare Pixel, |Δ stripe| mittel {:.2e}, größtes {max:.2e}", ty.key(), sum / cnt.max(1) as f64);
            assert!(cnt > 30 && sum / (cnt as f64) < 2e-3, "{name} {}: Stripe GPU ≠ CPU", ty.key());
        }
        // Färbung mit Stripe: CPU gegen GPU auf denselben Rohdaten (±1 je Kanal)
        let (g, _lk) = gpu().expect("GPU");
        let mut col = fz_color::Coloring::default();
        col.stripe.weight = 0.7;
        let mut base4 = 0usize;
        for (k, mode) in [None, Some(fz_color::StripeMix::Gradient), Some(fz_color::StripeMix::Brightness)].into_iter().enumerate() {
            col.stripe.enabled = mode.is_some();
            col.stripe.mode = mode.unwrap_or_default();
            let want = fz_color::colorize_aux(&cpu, Some(&caux), &col);
            let tex = g.ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            g.r.colorize_raw_aux(&cpu, Some(&caux), &col, &tex, fz_gpu::ColorizeOptions { preview_fill: false }).unwrap();
            let got = g.r.read_rgba8(&tex).unwrap();
            let worst = want.iter().zip(&got).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0);
            // Toleranz wie t_color.rs (faerbung.md §4): ±1, gekippter LUT-Index an harten Kanten selten mehr
            let count = |t: u8| want.iter().zip(&got).filter(|(a, b)| a.abs_diff(**b) > t).count();
            let n = want.len();
            eprintln!("[stripe-farbe] {name} {mode:?}: größte Abweichung je Kanal {worst}, > 1: {}, > 4: {} von {n}", count(1), count(4));
            // gegen die Grundlinie ohne Stripe (dieselben Kippstellen der LUT; verrauschte Bilder haben mehr)
            if k == 0 {
                base4 = count(4);
            }
            assert!(count(1) * 100 <= n && count(4).saturating_sub(base4) * 5000 <= n, "{name}: Färbung GPU ≠ CPU ({worst})");
        }
    }
}
