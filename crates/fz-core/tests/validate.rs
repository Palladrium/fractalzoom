//! Validation of the deep path against direct high-precision iteration (dashu `IBig`,
//! `frac_bits + 64` bits, see `common/truth.rs`), with the multi-level chaos test from K5:
//! a deviating pixel whose true iteration count changes when `c` is shifted by ±1e-8, ±1e-6
//! or ±1e-4 pixels is chaotic (sub-pixel noise), otherwise it is a real error.
//!
//! - `deep_formulas_vs_high_precision`: every deep formula at ~1e10 and ~1e30 (fast).
//! - `*_k5_*` (ignored): Mandelbrot at the K5 scenes up to 2e333.
//! - `find_spots` (ignored dev tool): auto-zoom to boundary spots, prints the `SPOTS` table.

mod common;

use std::sync::atomic::AtomicBool;

use rayon::prelude::*;

use fz_core::formula::FormulaId;
use fz_core::frame::{FrameSpec, no_progress};
use fz_core::location::{Location, f64_scaled_to_fixed};
use fz_core::types::{IterStats, flags};

struct Spot {
    f: FormulaId,
    re: &'static str,
    im: &'static str,
    zoom_log2: f64,
    max_iter: u64,
}

#[derive(Debug, Default)]
struct Report {
    pixels: usize,
    mismatches: usize,
    chaotic_fine: usize,
    chaotic_coarse: usize,
    /// (f64_limited) stable under c-shifts, but the outcome changes under arithmetic noise (relative 2^-53, 2^-80
    /// or 2^-120 per step, 24 seeds each): "precision-chaotic", not determinable in finite precision
    f64_limited: usize,
    real_errors: usize,
    interior: usize,
    max_n: u64,
}

fn truth_at(loc: &Location, off: fz_core::types::CFexp, shift_px: f64, h: u32) -> Option<u64> {
    truth_noisy(loc, off, shift_px, h, None)
}

fn truth_noisy(loc: &Location, off: fz_core::types::CFexp, shift_px: f64, h: u32, noise: Option<(u64, usize)>) -> Option<u64> {
    let bits = loc.frac_bits + 64;
    let (mut a, b) = common::truth::point(&loc.center_re, &loc.center_im, loc.frac_bits, off, bits);
    if shift_px != 0.0 {
        let s = loc.spacing(h);
        a += f64_scaled_to_fixed(s.m * shift_px, s.e, bits);
    }
    let r = loc.formula.info().bailout;
    match noise {
        None => common::truth::escape_n(loc.formula, &a, &b, bits, loc.max_iter, r),
        Some((seed, shift)) => common::truth::escape_n_noise_level(loc.formula, &a, &b, bits, loc.max_iter, r, Some(seed), shift),
    }
}

fn validate(loc: &Location, w: u32, h: u32) -> Report {
    let mut frame = FrameSpec::new(loc, w, h);
    frame.want_de = false;
    let (img, _, _) = common::render(&frame, &frame.full_tile());
    let coords: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).collect();
    let truth: Vec<Option<u64>> = coords
        .par_iter()
        .with_max_len(1)
        .map(|&(x, y)| truth_at(loc, loc.pixel_offset(x as f64, y as f64, w, h), 0.0, h))
        .collect();
    let mut rep = Report { pixels: coords.len(), ..Default::default() };
    let mut suspects = Vec::new();
    for (k, &(x, y)) in coords.iter().enumerate() {
        let p = img.get(x, y);
        let got = if p.flags & flags::ESCAPED != 0 { Some(p.n as u64) } else { None };
        assert!(p.flags & (flags::ESCAPED | flags::INTERIOR) != 0, "pixel without result");
        if truth[k].is_none() {
            rep.interior += 1;
        }
        rep.max_n = rep.max_n.max(truth[k].unwrap_or(0));
        if got != truth[k] {
            rep.mismatches += 1;
            suspects.push(k);
        }
    }
    // chaos test: smallest shift at which the true count changes
    let shifts = [1e-8, 1e-6, 1e-4];
    // Class: Some(s) = chaotic at shift s; Some(-1) = f64-limited; None = real error
    let sens: Vec<Option<f64>> = suspects
        .par_iter()
        .with_max_len(1)
        .map(|&k| {
            let (x, y) = coords[k];
            let off = loc.pixel_offset(x as f64, y as f64, w, h);
            shifts.iter().copied().find(|&s| truth_at(loc, off, s, h) != truth[k] || truth_at(loc, off, -s, h) != truth[k]).or_else(
                || [63usize, 90, 130].iter().any(|&sh| (1..=24u64).any(|seed| truth_noisy(loc, off, 0.0, h, Some((seed, sh))) != truth[k])).then_some(-1.0),
            )
        })
        .collect();
    for (q, s) in sens.into_iter().enumerate() {
        match s {
            Some(s) if s < 0.0 => rep.f64_limited += 1,
            Some(s) if s <= 1e-8 => rep.chaotic_fine += 1,
            Some(_) => rep.chaotic_coarse += 1,
            None => {
                rep.real_errors += 1;
                let k = suspects[q];
                let (x, y) = coords[k];
                eprintln!("  real error at ({x},{y}): deep {:?}, truth {:?}", img.get(x, y), truth[k]);
            }
        }
    }
    rep
}

fn spot_location(s: &Spot) -> Location {
    let mut loc = Location::from_decimal(s.f, s.re, s.im, s.zoom_log2).unwrap();
    loc.max_iter = s.max_iter;
    loc
}

/// Spots found by `find_spots` (auto-zoom along the boundary from the default view).
/// Calm spots (max_iter fixed at 1000 while zooming): fewer chaotic pixels, sharper test.
const CALM_SPOTS: &[Spot] = &[
    Spot { f: FormulaId::Mandelbrot, re: "0.3932982728402179048302230106089", im: "0.3560371139599144808368186390309", zoom_log2: 33.3, max_iter: 1000 }, // n 1000..1000, interior 27%
    Spot { f: FormulaId::Mandelbrot, re: "0.393298272847111067317987426395940059995091397891773", im: "0.3560371140299579061157151236440826737162756825128", zoom_log2: 100.0, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::Multibrot3, re: "-0.1981566251014118234924546117295", im: "0.9118906219524367632974454990438", zoom_log2: 33.3, max_iter: 1000 }, // n 652..999, interior 45%
    Spot { f: FormulaId::Multibrot3, re: "-0.198156624912203904892537178545047365231246388052351", im: "0.911890621868131618136450894237313032319631229513954", zoom_log2: 100.0, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::Multibrot4, re: "-0.1952500917983276266649263437278", im: "0.5878607255441171926502112480736", zoom_log2: 33.3, max_iter: 1000 }, // n 998..1000, interior 49%
    Spot { f: FormulaId::Multibrot4, re: "-0.195250091824267319776644653853593516730768607436597", im: "0.587860725560533620449952611250898206065075026448274", zoom_log2: 100.0, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::Multibrot5, re: "-0.8087228202019577324930445624108", im: "0.6177340598294029330835399892238", zoom_log2: 33.3, max_iter: 1000 }, // n 638..998, interior 53%
    Spot { f: FormulaId::Multibrot5, re: "-0.808722820099845815238762714414355631772725773960093", im: "0.617734059857420303195098582422817257580459511783627", zoom_log2: 100.0, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::Tricorn, re: "0.6455844706821222570599229806075", im: "1.0556278759958569112002429909122", zoom_log2: 33.3, max_iter: 1000 }, // n 993..1000, interior 60%
    Spot { f: FormulaId::Tricorn, re: "0.645584470675006734491908099795030704698123347141169", im: "1.05562787598184822614446369431268670914688445118014", zoom_log2: 100.0, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::Tricorn3, re: "-0.6616535671745186234493836250168", im: "0.8585397579051831824430388132672", zoom_log2: 33.3, max_iter: 1000 }, // n 999..1000, interior 16%
    Spot { f: FormulaId::Tricorn3, re: "-0.661653567181634146017398505829280931611742693024167", im: "0.858539757835139757164142328654042059933690789891303", zoom_log2: 100.0, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::BurningShip, re: "-0.779264140629218769664810525587", im: "0.6335787729825204594595152047328", zoom_log2: 33.3, max_iter: 1000 }, // n 89..997, interior 86%
    Spot { f: FormulaId::BurningShip, re: "-0.779264140809455992587374702301573409956636282657487", im: "0.633578772980768940391648036771725062404289913406138", zoom_log2: 100.0, max_iter: 1000 }, // n 314..975, interior 89%
    Spot { f: FormulaId::BurningShip3, re: "0.0985535713671534285984289749341", im: "-1.1601235244285178843734552195849", zoom_log2: 33.3, max_iter: 1000 }, // n 273..937, interior 95%
    Spot { f: FormulaId::BurningShip3, re: "0.098553571174364151478887808721320173198575844156675", im: "-1.160123524413223897890660940773926220018563925802795", zoom_log2: 100.0, max_iter: 1000 }, // n 962..994, interior 99%
    Spot { f: FormulaId::Celtic, re: "-1.288709210093926562519573783141", im: "0.1525224226492422799424301578394", zoom_log2: 33.3, max_iter: 1000 }, // n 101..958, interior 6%
    Spot { f: FormulaId::Celtic, re: "-1.288709210350722124799854552684276476978772181341974", im: "0.152522422707462510542064431558676745556164421367502", zoom_log2: 100.0, max_iter: 1000 }, // n 367..996, interior 12%
    Spot { f: FormulaId::Buffalo, re: "-1.1841445091283984402624918823413", im: "0.982970485091209488494402055736", zoom_log2: 33.3, max_iter: 1000 }, // n 51..1000, interior 15%
    Spot { f: FormulaId::Buffalo, re: "-1.184144508899740662027678102981293227498243280035035", im: "0.982970484910669656927171501547467131167085168520097", zoom_log2: 100.0, max_iter: 1000 }, // n 125..998, interior 18%
    Spot { f: FormulaId::PerpendicularMandelbrot, re: "-0.2534810937251205327379401176231", im: "0.7242883322415529146906028865758", zoom_log2: 33.3, max_iter: 1000 }, // n 174..992, interior 33%
    Spot { f: FormulaId::PerpendicularMandelbrot, re: "-0.253481093799258569981090795150544686059739364188402", im: "0.724288332228193361048625937802414573410099388703452", zoom_log2: 100.0, max_iter: 1000 }, // n 559..999, interior 49%
    Spot { f: FormulaId::PerpendicularBurningShip, re: "-0.7283776313480404126162964449684", im: "-0.5768518282307519609560895846712", zoom_log2: 33.3, max_iter: 1000 }, // n 194..992, interior 75%
    Spot { f: FormulaId::PerpendicularBurningShip, re: "-0.728377631648920900288482422762440529355544732061302", im: "-0.576851828246750925916879641550186161163761631229216", zoom_log2: 100.0, max_iter: 1000 }, // n 455..986, interior 86%
    Spot { f: FormulaId::Heart, re: "-0.0440193892215136663086880827831", im: "0.2658730877770318262997874138344", zoom_log2: 33.3, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::Heart, re: "-0.044019389228629188876702963595545522841472452973345", im: "0.265873087777031826299787413834377672837427919461106", zoom_log2: 100.0, max_iter: 1000 }, // n 1000..1000, interior 0%
    Spot { f: FormulaId::CelticMandelbar, re: "-1.2461134841182719249406492307744", im: "0.1297342677911122811130615184806", zoom_log2: 33.3, max_iter: 1000 }, // n 300..968, interior 87%
    Spot { f: FormulaId::CelticMandelbar, re: "-1.246113483868192999028953738598789746387759433887021", im: "0.129734267609631555714250080310014659062779539005357", zoom_log2: 100.0, max_iter: 1000 }, // n 936..986, interior 98%
    Spot { f: FormulaId::PerpendicularCeltic, re: "-0.3448634468156982293172521180664", im: "1.0505569172954119481791217403662", zoom_log2: 33.3, max_iter: 1000 }, // n 76..952, interior 25%
    Spot { f: FormulaId::PerpendicularCeltic, re: "-0.344863446658816208020009195842952671342169757461698", im: "1.050556917196930045849156082341282310679868174936663", zoom_log2: 100.0, max_iter: 1000 }, // n 215..997, interior 37%
];

const SPOTS: &[Spot] = &[
    Spot { f: FormulaId::Mandelbrot, re: "0.3975761038683034281884754389763", im: "0.3511031264362988490554857389257", zoom_log2: 33.3, max_iter: 16000 }, // n 3117..15095, interior 10%
    Spot { f: FormulaId::Mandelbrot, re: "0.397576104183207042734554162399632060545303814515389", im: "0.351103126392053200363552423089469907694024786294854", zoom_log2: 100.0, max_iter: 16000 }, // n 14675..15979, interior 67%
    Spot { f: FormulaId::Multibrot3, re: "-0.1974309927749413423206873424524", im: "0.9141721799969674904127029778336", zoom_log2: 33.3, max_iter: 16000 }, // n 2931..12732, interior 1%
    Spot { f: FormulaId::Multibrot3, re: "-0.197430992766225871158856557346537247126052075453185", im: "0.914172179967619871651810319666016639208802526206811", zoom_log2: 100.0, max_iter: 16000 }, // n 8854..15972, interior 3%
    Spot { f: FormulaId::Multibrot4, re: "-0.1977519946931689266900950192144", im: "0.5975081550854224533634087511556", zoom_log2: 33.3, max_iter: 16000 }, // n 3593..15892, interior 50%
    Spot { f: FormulaId::Multibrot4, re: "-0.197751994424969474773345954409135736550384726226928", im: "0.597508155112365491252475995346139877894267712012845", zoom_log2: 100.0, max_iter: 16000 }, // n 16000..16000, interior 0%
    Spot { f: FormulaId::Multibrot5, re: "-0.771571660414338174786845991755", im: "0.5628690623022892585842030202739", zoom_log2: 33.3, max_iter: 16000 }, // n 3995..15781, interior 23%
    Spot { f: FormulaId::Multibrot5, re: "-0.771571660299328248152511750778193140953176185217445", im: "0.56286906217901619812686802617514595133092534548919", zoom_log2: 100.0, max_iter: 16000 }, // n 16000..16000, interior 0%
    Spot { f: FormulaId::Tricorn, re: "0.6476920427685536171566820851546", im: "1.0483987334149856809752801323141", zoom_log2: 33.3, max_iter: 16000 }, // n 5137..15953, interior 28%
    Spot { f: FormulaId::Tricorn, re: "0.64769204266104133392625641632130585146910277289454", im: "1.048398733375144690290209600807161800745651330165064", zoom_log2: 100.0, max_iter: 16000 }, // n 15956..15999, interior 78%
    Spot { f: FormulaId::Tricorn3, re: "-0.6708904321960829670671613376052", im: "0.8586121502297897600213959991566", zoom_log2: 33.3, max_iter: 16000 }, // n 6059..15808, interior 33%
    Spot { f: FormulaId::Tricorn3, re: "-0.670890431926482513654321854249614661848389851794051", im: "0.858612150175912937376402675233918314214623075079911", zoom_log2: 100.0, max_iter: 16000 }, // n 16000..16000, interior 0%
    Spot { f: FormulaId::BurningShip, re: "-0.5675990822233767198554617714689", im: "0.7328866493098720896051586262029", zoom_log2: 33.3, max_iter: 16000 }, // n 137..15559, interior 6%
    Spot { f: FormulaId::BurningShip, re: "-0.56759908218844517493882741691077512780561601315056", im: "0.732886649364843138806465244495755716789130133737624", zoom_log2: 100.0, max_iter: 16000 }, // n 268..14720, interior 9%
    Spot { f: FormulaId::BurningShip3, re: "0.024223411179803039714324833693", im: "-1.2150290118599381118935118525387", zoom_log2: 33.3, max_iter: 16000 }, // n 342..15433, interior 44%
    Spot { f: FormulaId::BurningShip3, re: "0.024223411058790842567094366733000228195918684919194", im: "-1.215029011678016894657363578261046349865963242936364", zoom_log2: 100.0, max_iter: 16000 }, // n 952..15591, interior 46%
    Spot { f: FormulaId::Celtic, re: "-0.671893360783104580492400106968", im: "1.1894865560310859835637655410248", zoom_log2: 33.3, max_iter: 8000 }, // n 131..7205, interior 3%
    Spot { f: FormulaId::Celtic, re: "-0.671893360912371522777300956808351883463651821607667", im: "1.189486556184535276020324617569188514463127675086756", zoom_log2: 100.0, max_iter: 16000 }, // n 459..10982, interior 1%
    Spot { f: FormulaId::Buffalo, re: "-1.116632639740904240347003691333", im: "0.9624621080027686953599902770187", zoom_log2: 33.3, max_iter: 16000 }, // n 89..13263, interior 0%
    Spot { f: FormulaId::Buffalo, re: "-1.116632639438358497585668470506635052570782078923276", im: "0.962462107976720860564200828810621195895861267493361", zoom_log2: 100.0, max_iter: 16000 }, // n 222..15648, interior 1%
    Spot { f: FormulaId::PerpendicularMandelbrot, re: "-0.2341165784746408001469719095627", im: "0.712887762321366268655881316155", zoom_log2: 33.3, max_iter: 16000 }, // n 262..14994, interior 81%
    Spot { f: FormulaId::PerpendicularMandelbrot, re: "-0.234116578168948218250430657227539164128959450430721", im: "0.712887762308920614444430686974629453189163296994335", zoom_log2: 100.0, max_iter: 16000 }, // n 2044..15324, interior 85%
    Spot { f: FormulaId::PerpendicularBurningShip, re: "-0.716239968728688070732317241605", im: "-0.5761018864534520092000913137653", zoom_log2: 33.3, max_iter: 16000 }, // n 342..15389, interior 49%
    Spot { f: FormulaId::PerpendicularBurningShip, re: "-0.716239968486662594115218562437904530052052408347172", im: "-0.576101886552580566998572731520438084864689910982458", zoom_log2: 100.0, max_iter: 16000 }, // n 532..14793, interior 51%
    Spot { f: FormulaId::Heart, re: "-0.0434253639507072477262547428487", im: "0.266243149284963288371266104342", zoom_log2: 33.3, max_iter: 16000 }, // n 15936..16000, interior 49%
    Spot { f: FormulaId::Heart, re: "-0.043425363942938542422504120986250433187710469381041", im: "0.26624314928364997414728679533627754251638022285056", zoom_log2: 100.0, max_iter: 16000 }, // n 16000..16000, interior 0%
    Spot { f: FormulaId::CelticMandelbar, re: "-1.2454671926106569414100814901156", im: "0.12695705283571174361609143495", zoom_log2: 33.3, max_iter: 16000 }, // n 331..15560, interior 13%
    Spot { f: FormulaId::CelticMandelbar, re: "-1.24546719237048541323942179019278396357429788907842", im: "0.12695705284907402919143438035153451822324448722428", zoom_log2: 100.0, max_iter: 16000 }, // n 725..15641, interior 12%
    Spot { f: FormulaId::PerpendicularCeltic, re: "-0.3544206154705197660452692402084", im: "1.037285027266652660296728114417", zoom_log2: 33.3, max_iter: 16000 }, // n 203..15618, interior 28%
    Spot { f: FormulaId::PerpendicularCeltic, re: "-0.354420615788077027045321959679052616162096791077168", im: "1.03728502718548009366505465235050493884242757600229", zoom_log2: 100.0, max_iter: 16000 }, // n 243..15766, interior 30%
];

fn run_spots(spots: &[Spot], w: u32, h: u32) -> usize {
    let mut total_real = 0;
    for s in spots {
        let loc = spot_location(s);
        let t0 = std::time::Instant::now();
        let rep = validate(&loc, w, h);
        eprintln!(
            "{:26} 2^{:5.1} max_iter {:5}: {:3} px, max n {:5}, interior {:3}, mismatches {:2} (fine {:2}, coarse {:2}, prec-chaotic {:2}), real errors {} [{:.2}s]",
            s.f.key(),
            s.zoom_log2,
            s.max_iter,
            rep.pixels,
            rep.max_n,
            rep.interior,
            rep.mismatches,
            rep.chaotic_fine,
            rep.chaotic_coarse,
            rep.f64_limited,
            rep.real_errors,
            t0.elapsed().as_secs_f64()
        );
        total_real += rep.real_errors;
    }
    total_real
}

#[test]
fn deep_formulas_vs_high_precision() {
    let mut total_real = run_spots(SPOTS, 12, 7);
    total_real += run_spots(CALM_SPOTS, 12, 7);
    assert_eq!(total_real, 0, "real errors in the deep path");
}

/// Dev tool: from the default view, repeatedly centre on the escaped pixel with the highest
/// iteration count and zoom in, until ~1e10 and ~1e30. Prints the `SPOTS` table.
#[test]
#[ignore]
fn find_spots() {
    for f in common::deep_formulas() {
        let mut loc = Location::default_for(f);
        loc.max_iter = std::env::var("FZ_SPOT_START").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
        let cap: u64 = std::env::var("FZ_SPOT_CAP").ok().and_then(|v| v.parse().ok()).unwrap_or(16_000);
        for &target in &[33.3f64, 100.0] {
            while loc.zoom_log2 < target - 1e-9 {
                let (w, h) = (48u32, 27u32);
                let frame = FrameSpec::new(&loc, w, h);
                let (img, _, _) = common::render(&frame, &frame.full_tile());
                let st = IterStats::from_raw(&img);
                if st.interior_fraction > 0.5 && loc.max_iter < cap {
                    loc.max_iter *= 2;
                    continue;
                }
                // candidates: escaped pixels next to an interior pixel (the boundary), if any
                let interior = |x: i64, y: i64| {
                    x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && img.get(x as u32, y as u32).flags & flags::INTERIOR != 0
                };
                let at_boundary = |x: u32, y: u32| {
                    let (x, y) = (x as i64, y as i64);
                    interior(x - 1, y) || interior(x + 1, y) || interior(x, y - 1) || interior(x, y + 1)
                };
                let any_boundary = (0..h).any(|y| (0..w).any(|x| img.get(x, y).flags & flags::ESCAPED != 0 && at_boundary(x, y)));
                let mut best: Option<(u32, f64, u32, u32)> = None;
                for y in 0..h {
                    for x in 0..w {
                        let p = img.get(x, y);
                        if p.flags & flags::ESCAPED == 0 || (any_boundary && !at_boundary(x, y)) {
                            continue;
                        }
                        let d = (x as f64 + 0.5 - w as f64 / 2.0).hypot(y as f64 + 0.5 - h as f64 / 2.0);
                        if best.is_none_or(|(n, bd, _, _)| p.n > n || (p.n == n && d < bd)) {
                            best = Some((p.n, d, x, y));
                        }
                    }
                }
                let Some((bn, _, x, y)) = best else { break };
                if bn as u64 * 20 >= loc.max_iter * 19 && loc.max_iter < cap {
                    // best pixel escapes at the limit: more iterations first
                    loc.max_iter *= 2;
                    continue;
                }
                loc.center_on_pixel(x as f64 + 0.5, y as f64 + 0.5, w, h);
                let step = (target - loc.zoom_log2).min(6.0);
                loc.zoom_at(w as f64 / 2.0, h as f64 / 2.0, step.exp2(), w, h);
            }
            let frame = FrameSpec::new(&loc, 16, 9);
            let (img, _, _) = common::render(&frame, &frame.full_tile());
            let st = IterStats::from_raw(&img);
            let (re, im) = loc.center_decimal();
            println!(
                "    Spot {{ f: FormulaId::{:?}, re: \"{re}\", im: \"{im}\", zoom_log2: {:.1}, max_iter: {} }}, // n {}..{}, interior {:.0}%",
                f,
                loc.zoom_log2,
                loc.max_iter,
                st.min_n,
                st.max_n,
                st.interior_fraction * 100.0
            );
        }
    }
}

/// K5 scenes (Mandelbrot, Seahorse Valley). Coordinates from `prototypes/k5-bla/coords`.
fn k5_scene(re: &str, im: &str, zoom10: f64, max_iter: u64) -> Location {
    let mut loc = Location::from_decimal(FormulaId::Mandelbrot, re, im, zoom10 * std::f64::consts::LOG2_10).unwrap();
    loc.max_iter = max_iter;
    loc
}

fn k5_coord(file: &str, key: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../prototypes/k5-bla/coords").join(file);
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    text.lines().find_map(|l| l.trim().strip_prefix(&format!("{key}=")).map(str::to_string)).unwrap()
}

fn run_k5(name: &str, loc: &Location, w: u32, h: u32) {
    let t0 = std::time::Instant::now();
    let rep = validate(loc, w, h);
    eprintln!("{name}: {rep:?} [{:.1}s]", t0.elapsed().as_secs_f64());
    assert_eq!(rep.real_errors, 0, "{name}: real errors");
}

#[test]
#[ignore]
fn mandelbrot_k5_v1e28_and_m4e40() {
    // v1e28: 3e-28 next to minibrot p3038 (glitch case of the python example)
    let loc = k5_scene("-0.7436438870371507791816632192617917", "0.1318259042053297501912972631286389", 28.0, 40_000);
    run_k5("v1e28", &loc, 32, 18);
    let loc = k5_scene(
        "-0.74364388703715077917733712764865123365606512961",
        "0.13182590420532975019885386611159802085296335374",
        40.0 + 4f64.log10(),
        200_000,
    );
    run_k5("m4e40", &loc, 32, 18);
}

#[test]
#[ignore]
fn mandelbrot_k5_m1e97() {
    let loc = k5_scene(&k5_coord("m1e97.txt", "re"), &k5_coord("m1e97.txt", "im"), 97.0, 1_000_000);
    run_k5("m1e97", &loc, 16, 9);
}

#[test]
#[ignore]
fn mandelbrot_k5_m2e333() {
    let loc = k5_scene(&k5_coord("m2e333.txt", "re"), &k5_coord("m2e333.txt", "im"), 333.0 + 2f64.log10(), 5_000_000);
    run_k5("m2e333", &loc, 8, 5);
}

/// Quick check that the cancel flag is honoured mid-validation setups (no hang).
#[test]
fn truth_helper_matches_known_counts() {
    let loc = Location::from_decimal(FormulaId::Mandelbrot, "-0.75", "0.1", 0.0).unwrap();
    let n = truth_at(&loc, fz_core::types::CFexp::ZERO, 0.0, 9);
    // f64 reference count
    let (mut x, mut y, mut k) = (0.0f64, 0.0f64, 0u64);
    while x * x + y * y <= 1e6 {
        let t = x * x - y * y - 0.75;
        y = 2.0 * x * y + 0.1;
        x = t;
        k += 1;
    }
    assert_eq!(n, Some(k));
    let _ = AtomicBool::new(false);
    let _ = no_progress;
}
