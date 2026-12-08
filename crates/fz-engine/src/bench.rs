//! Leistungstest `fractalzoom --bench` (engine.md §6): feste Szenen bei 1280×720, jeweils GPU und
//! CPU, Zeit bis zur Vorschau, Gesamtzeit, Zahlentyp; dazu die Abnahme von M2 (1080p bei 1e97 und
//! 1e1135 ohne Referenzorbit, längster Submit). Ausgabe als Markdown.
//!
//! Gemessen wird über die öffentliche Schnittstelle der Engine (`set_view` → `Phase::Done`), also
//! genau wie beim Bedienen. „kalt“ = ohne gespeicherte Referenz und Iterationsschätzung,
//! „warm“ = dieselbe Ansicht noch einmal (Referenz wird wiederverwendet).

use std::time::{Duration, Instant};

use fz_core::{FormulaId, Location};

use crate::{
    ComputePreference, Engine, EngineSettings, GpuContext, Phase, ViewRequest, ViewTimings,
};

/// Eine Messszene.
pub struct Scene {
    pub key: &'static str,
    pub label: &'static str,
    pub location: Location,
    /// Auf der CPU messen (sehr tiefe Szenen nur auf der GPU).
    pub cpu: bool,
}

fn coord(text: &str, which: &str) -> String {
    text.lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix(&format!("{which}="))
                .map(str::to_string)
        })
        .unwrap_or_default()
}

fn k5(text: &str, zoom_log10: f64, max_iter: u64) -> Location {
    let mut l = Location::from_decimal(
        FormulaId::Mandelbrot,
        &coord(text, "re"),
        &coord(text, "im"),
        zoom_log10 * 10f64.log2(),
    )
    .expect("K5-Koordinaten");
    l.max_iter = max_iter;
    l
}

/// Burning Ship bei 1e20: Randpunkt, gefunden durch wiederholtes Zoomen (×16) auf das Pixel am
/// 90-%-Quantil der Iterationen nahe der Mitte, ab der „Armada“ (−1,762 + 0,028i).
pub const BS_RE: &str = "-1.76170742569372360356099582448795934300165";
pub const BS_IM: &str = "0.02774002625178478183292767587598768780959";
pub const BS_ZOOM_LOG10: f64 = 20.0;

/// P5 (Welle 2): Punkte am Minibrot m2e333 (Periode 162.952, Größe 2^-1108,8, Drehung −1,1296;
/// berechnet mit `tests/p5_measure.rs::scene_points`). `INNEN`: Kern + 0,2·s (im Inneren der
/// Hauptkardioide des Minibrots); `RAND`: Randpunkt der Kardioide bei t = 1 rad, 10⁻⁶ nach innen.
const P5_INNEN_RE: &str = "-0.7436438870371507791773371276488073784006827221892707270831805714813116376016086027872024260038700101215880290513459474994500318450008994579063945678840768429567578599268148389536254864775221280424066768234233480264209209843967818184811895539378737694822080423745016139962958128639932854926630757251461568790063104577925066878518105335435784733045202647775";
const P5_INNEN_IM: &str = "0.1318259042053297501988538661114897570365388352797745567889267852937749638884219539534687817479973716209708794736870886978300418782733382079369666063571180103114599629763412605047492066775701198382140149824188601005700990143146052029016386489172623723969691228924868622110625875291653191764042964565944735568499435301189794307534633243349232858174026216112";
const P5_RAND_RE: &str = "-0.7436438870371507791773371276488073784006827221892707270831805714813116376016086027872024260038700101215880290513459474994500318450008994579063945678840768429567578599268148389536254864775221280424066768234233480264209209843967818184811895539378737694822080423745016139962958128639932854926630757251461568790063104577925066878518105335027912863700945874301";
const P5_RAND_IM: &str = "0.1318259042053297501988538661114897570365388352797745567889267852937749638884219539534687817479973716209708794736870886978300418782733382079369666063571180103114599629763412605047492066775701198382140149824188601005700990143146052029016386489172623723969691228924868622110625875291653191764042964565944735568499435301189794307534633243226628017645064226639";
// P5-1: Minibrot-Suche mit Periode ≥ 5·10⁶ (crates/fz-app/data/orte.json, docs/messungen/p5-kernsuche.md)
const P5_STAUB_RE: &str = "-1.74988559040963485443944686582995694937130235561098497990550037719259432557673867717046118999046853437367639782809409775662839611817549802792545321597056609219989432913162181516817788476779596679695471659497975296869672732194212911810235437564570007450948832364021352957246331778603759698200403233931427691545916100678805144832880605250903170025142275370327042738244828381649241648541845345546962471562593626874067587";
const P5_STAUB_IM: &str = "0.00000000000000000000000000000000000000000000000000000000000000000000000035344390454444069590824504849223415356885915786559212260865334088553613526302012764890729013712084425999281737218927320933599712101664371975228442864642470255793491312314987234594466120292789622691870390897381818336174839369136148550993266867133751433873991351915273055827643804032909346004661882953387833537157796739462956888378551693688684803";
const P5_ORION_RE: &str = "-0.7499999873508774818641088880200138028379692586262304199725878238287343384712284770797505887095515103617144636954617455286457486076812796742733553843342702083622117873873517928780737794497672901267230430626297336988810230734399361344818375773549399347875427428347264988553944011302460192928350281876904124203104238715822950990748008617950706353815706458979765197961555377834051564401967392434897239319";
const P5_ORION_IM: &str = "0.0010000386882368320131245812300498491327594258633788948830032110112780682295512747123479550447409333975897601945458727890870123312735863649144845225759863368461995227265072054422040603035949595533881367262322728165337116691191170116264549163097731201190091878205909302494936965023533854506636169170005449301928128392733712616089780239330345939551040094373518357099774818911598783954917116723235106496";

fn p5(re: &str, im: &str, zoom_log10: f64, max_iter: u64) -> Location {
    let mut l = Location::from_decimal(FormulaId::Mandelbrot, re, im, zoom_log10 * 10f64.log2()).expect("P5-Koordinaten");
    l.max_iter = max_iter;
    l
}

/// Die festen Szenen.
pub fn scenes() -> Vec<Scene> {
    let mut v = Vec::new();
    let mut s1 = Location::from_decimal(
        FormulaId::Mandelbrot,
        "-0.743643887037151",
        "0.131825904205330",
        12.0 * 10f64.log2(),
    )
    .expect("s1e12");
    s1.max_iter = 5000;
    v.push(Scene {
        key: "m-flach",
        label: "Mandelbrot Gesamtansicht",
        location: Location::default_for(FormulaId::Mandelbrot),
        cpu: true,
    });
    v.push(Scene {
        key: "s1e12",
        label: "Mandelbrot 1e12 (K5 s1e12)",
        location: s1,
        cpu: true,
    });
    v.push(Scene {
        key: "m1e97",
        label: "Mandelbrot 1e97 (K5 m1e97)",
        location: k5(include_str!("../bench/m1e97.txt"), 97.0, 1_000_000),
        cpu: true,
    });
    v.push(Scene {
        key: "m2e333",
        label: "Mandelbrot 2e333 (K5 m2e333)",
        location: k5(
            include_str!("../bench/m2e333.txt"),
            333.0 + 2f64.log10(),
            5_000_000,
        ),
        cpu: true,
    });
    v.push(Scene {
        key: "m1e1135",
        label: "Mandelbrot 1e1135 (K5 m1e1135)",
        location: k5(include_str!("../bench/m1e1135.txt"), 1135.0, 50_000_000),
        cpu: false,
    });
    let mut bs = Location::from_decimal(
        FormulaId::BurningShip,
        BS_RE,
        BS_IM,
        BS_ZOOM_LOG10 * 10f64.log2(),
    )
    .expect("Burning Ship");
    bs.max_iter = 20_000;
    v.push(Scene {
        key: "bs1e20",
        label: "Burning Ship 1e20",
        location: bs,
        cpu: true,
    });
    // P5 Welle 2 (Entwurf v2-funktionen.md §14): Innenfläche, Zyklus-Schleife, lange Referenz
    v.push(Scene {
        key: "m4e334i",
        label: "Mandelbrot 4e334 im Minibrot (Innenfläche, 2·10⁷)",
        location: k5(include_str!("../bench/m2e333.txt"), 334.0 + (2.0f64 / (0.3 * 1.636)).log10(), 20_000_000),
        cpu: false,
    });
    v.push(Scene {
        key: "m2e335z",
        label: "Mandelbrot 2e335 innen, Kern außerhalb (Zyklus-Schleife, 2·10⁷)",
        location: p5(P5_INNEN_RE, P5_INNEN_IM, 335.0 + (2.0f64 / (0.05 * 1.636)).log10(), 20_000_000),
        cpu: false,
    });
    v.push(Scene {
        key: "m6e339r",
        label: "Mandelbrot 6e339 Kardioidenrand (lange Referenz, 2·10⁷)",
        location: p5(P5_RAND_RE, P5_RAND_IM, 339.0 + (2.0f64 / (2e-6 * 1.636)).log10(), 20_000_000),
        cpu: false,
    });
    // P5 §8: lange Referenz, deren Pixel vor ihrem Ende entkommen (Zeit bis zu den ersten Pixeln)
    v.push(Scene {
        key: "m2e407s",
        label: "Mandelbrot 2e407 „Staubinsel“ (lange Referenz, 1,7·10⁷)",
        location: p5(P5_STAUB_RE, P5_STAUB_IM, 407.0 + 1.97f64.log10(), 16_777_216),
        cpu: false,
    });
    // P5 §2: Betrags-BLA an tiefen Burning-Ship-Orten (docs/orte/orte-spaeter.json, P6)
    let mut bs76 = Location::from_decimal(
        FormulaId::BurningShip,
        "-1.9420255804598433534866527487830146967293184856420195758133981524667377013524770529209970637195365",
        "0.0066219012366626209831566947681529885440792081927401354681390240183571026157372304924758380845185",
        (2.89e76f64).log2(),
    )
    .expect("Burning Ship 2013");
    bs76.max_iter = 2_097_152;
    v.push(Scene {
        key: "bs3e76",
        label: "Burning Ship 2,9e76 (schwerster Zoom 2013, 2·10⁶)",
        location: bs76,
        cpu: false,
    });
    let mut vul = Location::from_decimal(
        FormulaId::BurningShip,
        "-1.997962797843471943868949661613955536641160915350568094402653357976897262769562676829826352273331694148705746856378476626693267036278527133663429856882195143340760266659834426237501358431254336284362584802511067471539911717999719",
        "0.000000377198084246772204511904986705229168031368484930068428106371532649908606374785238385617791448549554204932375411409215398148029904018219169943882434474061048262264521442534181795807009869681550193747999497871930177331",
        197.0 * 10f64.log2() + 5.98f64.log2(),
    )
    .expect("Vulkan");
    vul.max_iter = 100_000;
    v.push(Scene {
        key: "bs6e197",
        label: "Burning Ship 6e197 (Der Vulkan, 10⁵)",
        location: vul,
        cpu: false,
    });
    v.push(Scene {
        key: "newton3",
        label: "Newton z³ − 1",
        location: Location::default_for(FormulaId::Newton3),
        cpu: true,
    });
    v.push(Scene {
        key: "lyapunov",
        label: "Lyapunov (AB)",
        location: Location::default_for(FormulaId::Lyapunov),
        cpu: true,
    });
    v
}

/// Optionen des Leistungstests.
#[derive(Clone, Debug)]
pub struct BenchOptions {
    pub cpu_threads: usize,
    /// Höchstzeit je CPU-Messung; darüber wird aus dem Fortschritt hochgerechnet.
    pub cpu_limit: Duration,
    pub width: u32,
    pub height: u32,
}

impl Default for BenchOptions {
    fn default() -> Self {
        BenchOptions {
            cpu_threads: 4,
            cpu_limit: Duration::from_secs(8),
            width: 1280,
            height: 720,
        }
    }
}

enum Outcome {
    Done(ViewTimings),
    /// Zeitgrenze erreicht: (vergangene ms, Fortschritt, Zahlentyp)
    Partial(f32, f32, String),
}

fn measure(engine: &Engine, loc: &Location, w: u32, h: u32, limit: Duration) -> Outcome {
    let vgen = engine.set_view(ViewRequest {
        location: loc.clone(),
        width: w,
        height: h,
    });
    let t0 = Instant::now();
    loop {
        let st = engine.status();
        if st.view_generation == vgen
            && st.phase == Phase::Done
            && let Some(t) = engine
                .last_view_timings()
                .filter(|t| t.view_generation == vgen)
        {
            return Outcome::Done(t);
        }
        if t0.elapsed() > limit {
            let p = if st.view_generation == vgen && st.phase == Phase::Pixels {
                st.progress
            } else {
                0.0
            };
            return Outcome::Partial(t0.elapsed().as_secs_f32() * 1e3, p, st.number_type.clone());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Orte der Minibrot-Suche (P5-1, `docs/messungen/p5-kernsuche.md`): Periode 5.293.337 bzw.
/// 7.789.078, Kern 2^465 bzw. ähnlich tief unter der Ansicht.
pub fn minibrot_scenes() -> Vec<(&'static str, Location)> {
    let staub = p5(P5_STAUB_RE, P5_STAUB_IM, 407.0 + 1.97f64.log10(), 16_777_216);
    let orion = p5(P5_ORION_RE, P5_ORION_IM, 394.0 + 1.07f64.log10(), 20_000_000);
    vec![("„Staubinsel“ 2e407 (p ≈ 5,3·10⁶)", staub), ("„Orions Gürtel“ 1e394 (p ≈ 7,8·10⁶)", orion)]
}

/// Misst „Zum nächsten Minibrot“ bis zum Fund (höchstens 120 s): Zeit, Periode, Phasen.
pub fn minibrot_search(engine: &Engine, loc: &Location, w: u32, h: u32) -> String {
    let t0 = Instant::now();
    let job = engine.find_minibrot(loc.clone(), w, h);
    let mut phases = 0u32;
    loop {
        let left = Duration::from_secs(120).saturating_sub(t0.elapsed());
        if left.is_zero() {
            job.cancel();
            return format!("Zeitüberschreitung nach {}", ms(t0.elapsed().as_secs_f32() * 1e3));
        }
        match job.events.recv_timeout(left) {
            Ok(crate::MinibrotEvent::Found(t)) => {
                return format!(
                    "**{}**, Periode {}, Größe 2^{:.1} ({phases} Phasen)",
                    ms(t0.elapsed().as_secs_f32() * 1e3),
                    t.period,
                    t.size_log2
                );
            }
            Ok(crate::MinibrotEvent::Failed(e)) => return format!("fehlgeschlagen: {e}"),
            Ok(crate::MinibrotEvent::Cancelled) => return "abgebrochen".into(),
            Ok(crate::MinibrotEvent::Phase(_)) => phases += 1,
            Ok(crate::MinibrotEvent::Progress(_)) => {}
            Err(_) => continue,
        }
    }
}

/// Bricht eine laufende Messung ab (billige Ansicht abwarten).
fn settle(engine: &Engine) {
    let mut l = Location::default_for(FormulaId::Mandelbrot);
    l.max_iter = 50;
    let _ = measure(engine, &l, 64, 36, Duration::from_secs(20));
}

fn ms(v: f32) -> String {
    let s = if v >= 10_000.0 {
        format!("{:.1} s", v / 1000.0)
    } else if v >= 100.0 {
        format!("{v:.0} ms")
    } else {
        format!("{v:.1} ms")
    };
    s.replace('.', ",") // deutsche Schreibweise
}

/// Führt den Leistungstest aus. `log` erhält Fortschrittszeilen. Rückgabe: Markdown (Deutsch).
pub fn run(ctx: GpuContext, opts: &BenchOptions, log: &mut dyn FnMut(&str)) -> String {
    let t_all = Instant::now();
    let gpu_name = ctx.describe();
    let settings = EngineSettings {
        cpu_threads: opts.cpu_threads.max(1),
        compute: ComputePreference::Auto,
        interactive_submit_ms: 16.0,
        fast_deep_zoom: false,
        // Vergleichsmessungen: `FZ_BENCH_INNEN=aus|ein` (Standard: Automatik wie in der App)
        interior_detection: match std::env::var("FZ_BENCH_INNEN").as_deref() {
            Ok("aus") => crate::InteriorDetection::Off,
            Ok("ein") => crate::InteriorDetection::On,
            _ => crate::InteriorDetection::Auto,
        },
    };
    let integrated = ctx.adapter_info.device_type == wgpu::DeviceType::IntegratedGpu;
    let target = if integrated { 8.0 } else { 16.0 };
    let engine = Engine::new(ctx, settings.clone());
    let (w, h) = (opts.width, opts.height);
    let mut rows = Vec::new();
    let mut accept = Vec::new();
    let scenes = scenes();
    let mut worst_submit = 0.0f32;
    for s in &scenes {
        log(&format!("GPU: {} …", s.label));
        engine.set_settings(settings.clone());
        let warm_ok = engine.warm_up(&s.location, Duration::from_secs(60));
        engine.clear_caches();
        let cold = measure(&engine, &s.location, w, h, Duration::from_secs(60));
        let warm = measure(&engine, &s.location, w, h, Duration::from_secs(60));
        let (c, wm) = match (cold, warm) {
            (Outcome::Done(c), Outcome::Done(wm)) => (c, wm),
            _ => {
                rows.push(format!(
                    "| {} | GPU | – | Zeitüberschreitung | | | | |",
                    s.label
                ));
                settle(&engine);
                continue;
            }
        };
        if c.on_gpu {
            worst_submit = worst_submit.max(c.max_submit_ms).max(wm.max_submit_ms);
        }
        rows.push(format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            s.label,
            if c.on_gpu {
                "GPU"
            } else {
                "CPU (GPU-Kernel fehlte)"
            },
            c.number_type,
            if c.reference_reused {
                "wiederverwendet".into()
            } else {
                ms(c.reference_ms)
            },
            ms(c.preview_ms),
            ms(c.total_ms),
            ms(wm.total_ms),
            if c.on_gpu {
                format!(
                    "{} / {}",
                    ms(c.max_submit_ms.max(wm.max_submit_ms)),
                    c.submits
                )
            } else {
                "–".into()
            },
        ));
        if !warm_ok {
            log("  (Kernel nicht rechtzeitig übersetzt)");
        }
        if s.key == "m-flach" || s.key == "newton3" || s.key == "lyapunov" {
            accept.push(format!(
                "- Erste Vorschau {} (warm): {} (Ziel < 50 ms)",
                s.label,
                ms(wm.preview_ms)
            ));
        }
    }
    // Abnahme M2: 1080p ohne Referenzorbit
    for s in scenes
        .iter()
        .filter(|s| s.key == "m1e97" || s.key == "m1e1135")
    {
        log(&format!("GPU 1080p: {} …", s.label));
        engine.set_settings(settings.clone());
        engine.warm_up(&s.location, Duration::from_secs(60));
        let _ = measure(&engine, &s.location, 1920, 1080, Duration::from_secs(60)); // Referenz + Schätzung
        match measure(&engine, &s.location, 1920, 1080, Duration::from_secs(60)) {
            Outcome::Done(t) => {
                worst_submit = worst_submit.max(t.max_submit_ms);
                let goal = if s.key == "m1e97" { 300.0 } else { 1000.0 };
                accept.push(format!(
                    "- 1080p {}: **{} Pixel** (ohne Referenz, {}; GPU-Zeit {}), gesamt {}, längster Submit {} (Ziel < {})",
                    s.label,
                    ms(t.pixels_ms),
                    t.number_type,
                    ms(t.gpu_ms),
                    ms(t.total_ms),
                    ms(t.max_submit_ms),
                    ms(goal)
                ));
            }
            Outcome::Partial(..) => accept.push(format!("- 1080p {}: Zeitüberschreitung", s.label)),
        }
    }
    // P5-1: „Zum nächsten Minibrot“ mit Periode ≥ 5·10⁶ (Kernsuche, nur CPU)
    for (label, loc) in minibrot_scenes() {
        log(&format!("Minibrot-Suche: {label} …"));
        accept.push(format!("- Minibrot-Suche {label}: {}", minibrot_search(&engine, &loc, w, h)));
    }
    accept.push(format!(
        "- Längster GPU-Submit aller Messungen: {} (Ziel {} ms, Grenze + 25 % = {} ms)",
        ms(worst_submit),
        target,
        target * 1.25
    ));
    // CPU
    let cpu_settings = EngineSettings {
        compute: ComputePreference::CpuOnly,
        ..settings.clone()
    };
    for s in scenes.iter().filter(|s| s.cpu) {
        log(&format!("CPU: {} …", s.label));
        engine.set_settings(cpu_settings.clone());
        engine.clear_caches();
        match measure(&engine, &s.location, w, h, opts.cpu_limit) {
            Outcome::Done(c) => rows.push(format!(
                "| {} | CPU ({} Threads) | {} | {} | {} | {} | | |",
                s.label,
                opts.cpu_threads,
                c.number_type,
                if c.reference_reused {
                    "wiederverwendet".into()
                } else {
                    ms(c.reference_ms)
                },
                ms(c.preview_ms),
                ms(c.total_ms)
            )),
            Outcome::Partial(el, p, nt) => {
                let est = if p > 0.02 {
                    format!("≈ {} (hochgerechnet aus {:.0} %)", ms(el / p), p * 100.0)
                } else {
                    format!("> {}", ms(el))
                };
                rows.push(format!(
                    "| {} | CPU ({} Threads) | {} | | | {est} | | |",
                    s.label, opts.cpu_threads, nt
                ));
                engine.set_settings(settings.clone());
                settle(&engine);
            }
        }
    }
    engine.set_settings(settings);
    engine.shutdown();
    let mut md = String::new();
    md.push_str("| Szene | Rechenweg | Zahlentyp | Referenz | Vorschau | Gesamt (kalt) | Gesamt (warm) | Submit max / Anzahl |\n");
    md.push_str("|---|---|---|---:|---:|---:|---:|---:|\n");
    for r in rows {
        md.push_str(&r);
        md.push('\n');
    }
    md.push_str("\n**Abnahme (Roadmap M2):**\n\n");
    for a in accept {
        md.push_str(&a);
        md.push('\n');
    }
    md.push_str(&format!(
        "\nGPU: {gpu_name}. Bild {w}×{h} (Abnahme 1920×1080). CPU-Messungen höchstens {} s, darüber hochgerechnet. Dauer des Tests: {:.0} s.\n",
        opts.cpu_limit.as_secs(),
        t_all.elapsed().as_secs_f64()
    ));
    md
}
