use k1_bignum::bench::{self, Emit};
use k1_bignum::fixed::*;
use k1_bignum::orbit::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

fn usage() -> ! {
    eprintln!(
        "usage:
  k1-bignum bench [--quick] [--no-native] [--no-gmp]   full benchmark, markdown tables on stdout
  k1-bignum bench-raw --tag T [--quick] [--no-dashu] [--cross]   measurements of this build only (R lines)
  k1-bignum tune [--quick]                             threshold sweeps for the active kernel
  k1-bignum report RAW1 [RAW2 ...]                     tables from raw files (minimum per key)
  k1-bignum orbit [--zoom 1000] [--iters 100000] [--mt] [--formula v1|v2|v3] [--mode short|full]
environment: K1_NO_ASM=1 disables the BMI2/ADX kernel (portable u128 code)"
    );
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    match args.first().map(|s| s.as_str()) {
        Some("bench-raw") => {
            let tag = val("--tag").unwrap_or_else(|| "own".into());
            bench::bench_raw(&Emit { quick: has("--quick") }, &tag, !has("--no-dashu"), has("--cross"))
        }
        Some("bench") => run_bench(has("--quick"), !has("--no-native"), !has("--no-gmp")),
        Some("tune") => bench::tune(has("--quick")),
        Some("report") => {
            // merge raw files (minimum per key) and print the tables
            let mut m = M::new();
            for p in args.iter().skip(1) {
                let txt = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}"));
                for (k, v) in bench::parse_raw(&txt) {
                    let e = m.entry(k).or_insert(v);
                    *e = e.min(v);
                }
            }
            report(&m);
        }
        Some("orbit") => {
            let zoom: f64 = val("--zoom").map(|s| s.parse().unwrap()).unwrap_or(1000.0);
            let iters: usize = val("--iters").map(|s| s.parse().unwrap()).unwrap_or(100_000);
            let formula = match val("--formula").as_deref() {
                Some("v1") => Formula::SqrSqrMul,
                Some("v2") => Formula::MulMul,
                _ => Formula::SqrSqrSqr,
            };
            let mode = if val("--mode").as_deref() == Some("full") { MulMode::Full } else { MulMode::Short };
            run_orbit(zoom, iters, has("--mt"), formula, mode);
        }
        _ => usage(),
    }
}

fn run_orbit(zoom: f64, iters: usize, mt: bool, formula: Formula, mode: MulMode) {
    let f = frac_limbs_for_zoom_log10(zoom);
    let cx = Fixed::parse(bench::CX, f).unwrap();
    let cy = Fixed::parse(bench::CY, f).unwrap();
    let cfg = OrbitConfig { max_iter: iters, formula, mode, ..Default::default() };
    let t = Instant::now();
    let o = if mt { reference_orbit_mt(&cx, &cy, &cfg) } else { reference_orbit(&cx, &cy, &cfg) };
    let el = t.elapsed().as_secs_f64();
    println!(
        "zoom 1e{zoom}: {} fraction limbs ({} bits), {} iterations in {el:.3} s = {:.0} it/s ({}, {}, {:?}, kernel {}), escaped: {:?}",
        f,
        64 * f,
        o.iters,
        o.iters as f64 / el,
        if mt { "multi-thread" } else { "1 thread" },
        formula.name(),
        mode,
        if k1_bignum::limbs::asm_enabled() { "BMI2/ADX" } else { "portable" },
        o.escaped_at
    );
    for k in [1usize, 10, 100, 1000, 10000, 100000, 1000000] {
        if k < o.points.len() {
            let (x, y) = o.points[k];
            println!("Z_{k} = {:.17e} + {:.17e} i", x.to_f64(), y.to_f64());
        }
    }
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Run `bench-raw` of the given executable as a child process.
fn run_raw(exe: &PathBuf, tag: &str, no_asm: bool, dashu: bool, cross: bool, quick: bool) -> String {
    eprintln!("[bench] {tag}: {} {}", exe.display(), if no_asm { "(K1_NO_ASM=1)" } else { "" });
    let mut cmd = Command::new(exe);
    cmd.args(["bench-raw", "--tag", tag]);
    if !dashu {
        cmd.arg("--no-dashu");
    }
    if cross {
        cmd.arg("--cross");
    }
    if quick {
        cmd.arg("--quick");
    }
    if no_asm {
        cmd.env("K1_NO_ASM", "1");
    } else {
        cmd.env_remove("K1_NO_ASM");
    }
    match cmd.output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(e) => {
            eprintln!("[bench] {tag} failed: {e}");
            String::new()
        }
    }
}

fn build_native() -> Option<PathBuf> {
    let dir = manifest_dir();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    eprintln!("[bench] building native variant (RUSTFLAGS=-C target-cpu=native, target/native, -j 8) ...");
    let st = Command::new(&cargo)
        .current_dir(&dir)
        .env("RUSTFLAGS", "-C target-cpu=native")
        .args(["build", "--release", "--quiet", "-j", "8", "--target-dir", "target/native"])
        .status()
        .ok()?;
    if !st.success() {
        eprintln!("[bench] native build failed");
        return None;
    }
    Some(dir.join("target/native/release").join(if cfg!(windows) { "k1-bignum.exe" } else { "k1-bignum" }))
}

fn venv_python() -> Option<PathBuf> {
    let p = manifest_dir().join("../../examples/python-perturbation/.venv/Scripts/python.exe");
    if p.exists() { Some(p) } else { None }
}

fn run_gmp(quick: bool) -> String {
    let Some(py) = venv_python() else {
        eprintln!("[bench] venv python not found, GMP columns stay empty");
        return String::new();
    };
    eprintln!("[bench] gmp: {} -I bench_gmp.py", py.display());
    let mut cmd = Command::new(py);
    cmd.arg("-I").arg(manifest_dir().join("bench_gmp.py")).arg("--raw");
    if quick {
        cmd.arg("--quick");
    }
    match cmd.output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => {
            eprintln!("[bench] bench_gmp.py failed: {}", String::from_utf8_lossy(&o.stderr));
            String::new()
        }
        Err(e) => {
            eprintln!("[bench] bench_gmp.py failed: {e}");
            String::new()
        }
    }
}

fn run_bench(quick: bool, native: bool, gmp: bool) {
    let t0 = Instant::now();
    if bench::build_label() != "generic x86-64" {
        eprintln!("[bench] note: this binary is not a generic build ({})", bench::build_label());
    }
    let exe = std::env::current_exe().unwrap();
    let mut raw = String::new();
    // (a) portable Rust, generic x86-64 (+ dashu)
    raw += &run_raw(&exe, "rust", true, true, false, quick);
    // (c) BMI2/ADX kernel via runtime dispatch (same generic binary) + crossover table
    raw += &run_raw(&exe, "adx", false, false, true, quick);
    // (b) portable Rust compiled with target-cpu=native
    if native
        && let Some(nexe) = build_native() {
            raw += &run_raw(&nexe, "native", true, false, false, quick);
        }
    if gmp {
        raw += &run_gmp(quick);
    }
    let m = bench::parse_raw(&raw);
    report(&m);
    eprintln!("[bench] total {:.0} s", t0.elapsed().as_secs_f64());
    let _ = std::fs::write(manifest_dir().join("target").join("bench_raw.txt"), &raw);
    eprintln!("[bench] raw values: target/bench_raw.txt");
}

type M = BTreeMap<String, f64>;

fn g(m: &M, k: &str) -> Option<f64> {
    m.get(k).copied()
}

fn us(v: Option<f64>) -> String {
    match v {
        Some(t) if t < 1e-5 => format!("{:.3}", t * 1e6),
        Some(t) if t < 1e-3 => format!("{:.2}", t * 1e6),
        Some(t) => format!("{:.0}", t * 1e6),
        None => "–".into(),
    }
}

fn fac(a: Option<f64>, b: Option<f64>) -> String {
    match (a, b) {
        (Some(a), Some(b)) => format!("{:.2}", a / b),
        _ => "–".into(),
    }
}

fn minopt(v: &[Option<f64>]) -> Option<f64> {
    v.iter().flatten().copied().reduce(f64::min)
}

const VARIANTS: [&str; 6] = ["V1/short", "V1/full", "V2/short", "V2/full", "V3/short", "V3/full"];

fn best_orbit(m: &M, tag: &str, th: &str, zname: &str) -> (Option<f64>, &'static str) {
    let mut best: (Option<f64>, &'static str) = (None, "–");
    for vn in VARIANTS {
        if let Some(t) = g(m, &format!("orbit/{tag}/{th}/{vn}/{zname}"))
            && best.0.is_none_or(|b| t < b) {
                best = (Some(t), vn);
            }
    }
    best
}

fn report(m: &M) {
    println!("# K1 Benchmark (vorläufig)\n");
    println!(
        "Varianten: **Rust gen.** = portabler u128-Code, generisches x86-64; **Rust nat.** = derselbe Code mit `-C target-cpu=native`; **ADX** = BMI2/ADX-Assemblerkern (mulx/adcx/adox) per Laufzeitweiche im generischen Build. Zeiten: Bestwert von 5 Messblöcken. GMP über gmpy2 (Python-Overhead abgezogen).\n"
    );
    for (op, title) in [("sqr", "Quadrat"), ("mul", "Multiplikation")] {
        println!("## {title}: µs pro Festkomma-Operation\n");
        println!("„kurz“ = nur obere Hälfte (Schulbuch-kurz bzw. Mulders), „voll“ = volles Produkt (Karatsuba/Toom-3) und Abschneiden. dashu und GMP mpz: volles Produkt + Shift; MPFR: Gleitkomma mit gleicher Mantissenlänge.\n");
        println!("| Bits | Rust gen. kurz | Rust gen. voll | Rust nat. kurz | Rust nat. voll | ADX kurz | ADX voll | dashu | GMP mpz | MPFR | Faktor ADX / GMP | Faktor Rust gen. / GMP |");
        println!("|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
        for &bits in bench::OP_BITS {
            let k = |tag: &str, mode: &str| g(m, &format!("op/{tag}/{op}/{mode}/{bits}"));
            let (rs, rf, ns, nf, as_, af) = (k("rust", "short"), k("rust", "full"), k("native", "short"), k("native", "full"), k("adx", "short"), k("adx", "full"));
            let d = k("dashu", "full");
            let gmpz = g(m, &format!("op/gmp/{op}/{bits}"));
            let mpfr = g(m, &format!("op/mpfr/{op}/{bits}"));
            let gmp_best = minopt(&[gmpz, mpfr]);
            println!(
                "| {bits} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                us(rs),
                us(rf),
                us(ns),
                us(nf),
                us(as_),
                us(af),
                us(d),
                us(gmpz),
                us(mpfr),
                fac(minopt(&[as_, af]), gmp_best),
                fac(minopt(&[rs, rf]), gmp_best)
            );
        }
        println!();
    }

    println!("## Referenzorbit: Iterationen pro Sekunde\n");
    println!("Bestes Verfahren je Spalte (in Klammern; V1 = x², y², xy; V2 = (x+y)(x−y), xy; V3 = x², y², (x+y)²; kurz/voll wie oben). 3T = Hauptthread + 2 Worker (bei V2: 2 Threads). Der Orbit wird als floatexp gespeichert, Fluchttest jede Iteration. GMP: mpz-Festkomma (V1).\n");
    println!("| Zoom | Bits | Rust gen. 1T | Rust nat. 1T | ADX 1T | ADX 3T | dashu 1T | GMP Python-Schleife | GMP nur Ops | Faktor ADX 1T / GMP | Faktor ADX 3T / GMP | 1 Mio. It. ADX 1T | 1 Mio. It. ADX 3T | 1 Mio. It. GMP |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for &(z, zname) in bench::ZOOMS {
        let f = frac_limbs_for_zoom_log10(z as f64);
        let (r1, r1n) = best_orbit(m, "rust", "st", zname);
        let (n1, n1n) = best_orbit(m, "native", "st", zname);
        let (a1, a1n) = best_orbit(m, "adx", "st", zname);
        let (a3, a3n) = best_orbit(m, "adx", "mt", zname);
        let d = g(m, &format!("orbit/dashu/st/V1/full/{zname}"));
        let gp = g(m, &format!("orbit/gmp/py/{zname}"));
        let go = g(m, &format!("orbit/gmp/ops/{zname}"));
        let ips = |t: Option<f64>, name: &str| match t {
            Some(t) => format!("{:.0} ({name})", 1.0 / t),
            None => "–".into(),
        };
        let ips0 = |t: Option<f64>| t.map(|t| format!("{:.0}", 1.0 / t)).unwrap_or("–".into());
        let mio = |t: Option<f64>| t.map(|t| format!("{:.1} s", t * 1e6)).unwrap_or("–".into());
        println!(
            "| {zname} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            64 * f,
            ips(r1, r1n),
            ips(n1, n1n),
            ips(a1, a1n),
            ips(a3, a3n),
            ips0(d),
            ips0(gp),
            ips0(go),
            fac(a1, go),
            fac(a3, go),
            mio(a1),
            mio(a3),
            mio(go)
        );
    }
    println!();

    for (tag, label) in [("rust", "Rust generisch"), ("native", "Rust native"), ("adx", "ADX")] {
        if !m.keys().any(|k| k.starts_with(&format!("orbit/{tag}/"))) {
            continue;
        }
        println!("## Referenzorbit, alle Varianten, {label}: µs pro Iteration\n");
        println!("| Zoom | V1 kurz | V1 voll | V2 kurz | V2 voll | V3 kurz | V3 voll | V1 kurz 3T | V1 voll 3T | V2 kurz 2T | V2 voll 2T | V3 kurz 3T | V3 voll 3T |");
        println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
        for &(_, zname) in bench::ZOOMS {
            let mut row = vec![];
            for th in ["st", "mt"] {
                for vn in VARIANTS {
                    row.push(us(g(m, &format!("orbit/{tag}/{th}/{vn}/{zname}"))));
                }
            }
            println!("| {zname} | {} |", row.join(" | "));
        }
        println!();
    }
    for (tag, label) in [("adx", "ADX"), ("rust", "Rust generisch")] {
        if !m.keys().any(|k| k.starts_with(&format!("cross/{tag}/"))) {
            continue;
        }
        println!("## Crossover 1 Thread gegen 3 Threads, {label} (µs pro Iteration, kurzes Produkt)\n");
        println!("| Bits | V1 1T | V1 3T | V2 1T | V2 2T | V3 1T | V3 3T | Speedup V3 3T/1T | Speedup bestes MT / bestes 1T |");
        println!("|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
        for &f in bench::CROSS_FRAC {
            let get = |th: &str, v: &str| g(m, &format!("cross/{tag}/{th}/{v}/{f}"));
            let st = [get("st", "V1"), get("st", "V2"), get("st", "V3")];
            let mt = [get("mt", "V1"), get("mt", "V2"), get("mt", "V3")];
            println!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                64 * f,
                us(st[0]),
                us(mt[0]),
                us(st[1]),
                us(mt[1]),
                us(st[2]),
                us(mt[2]),
                fac(st[2], mt[2]),
                fac(minopt(&st), minopt(&mt))
            );
        }
        println!();
    }
    if let Some(o) = g(m, "overhead/py") {
        println!(
            "GMP: Python-Overhead pro Ausdruck ({:.0} ns, gemessen mit 1-Limb-Operanden) ist von den Op-Zeiten abgezogen. „GMP nur Ops“ = 2·(x·x)>>s + (x·y)>>(s−1) + 5 Additionen, ohne Schleifen- und Speicher-Overhead.\n",
            o * 1e9
        );
    }
}
