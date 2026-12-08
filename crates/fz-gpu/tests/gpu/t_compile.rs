//! Selbsttest und Übersetzung aller Kernel (Formel × Weg × Zahlentyp × Merkmale), mit Zeiten (K10).

use std::fmt::Write as _;

use fz_gpu::internals::{all_keys, kernel_source};

use crate::common::gpu;

#[test]
fn selftest_double_float_ok() {
    let _serial = crate::common::serial();
    let Some((g, _l)) = gpu() else { return };
    let st = g.r.selftest();
    eprintln!("[selftest] {st:?}");
    assert!(st.two_sum_protected == st.n, "two_sum mit Schutz nicht exakt: {st:?}");
    assert!(st.quick_two_sum_protected == st.n, "quick_two_sum mit Schutz nicht exakt: {st:?}");
    assert!(st.double_float_ok(), "double-float unzuverlässig: {st:?}");
}

#[test]
fn every_kernel_generates_and_compiles() {
    let _serial = crate::common::serial();
    let Some((g, _l)) = gpu() else { return };
    let keys = all_keys();
    let mut errors = Vec::new();
    let t0 = std::time::Instant::now();
    for &k in &keys {
        assert!(kernel_source(k, true).is_some(), "kein Quelltext für {}", k.label());
        if let Err(e) = g.r.precompile(&[k]) {
            errors.push(format!("{}: {e}", k.label()));
        }
    }
    let total = t0.elapsed().as_secs_f64();
    let stats = g.r.compile_stats();
    let mut ms: Vec<f64> = stats.iter().map(|s| s.ms).collect();
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut rep = String::new();
    let _ = writeln!(
        rep,
        "[compile] {} Kernel auf {} in {:.1} s; Median {:.0} ms, max {:.0} ms",
        keys.len(),
        g.ctx.describe(),
        total,
        ms.get(ms.len() / 2).copied().unwrap_or(0.0),
        ms.last().copied().unwrap_or(0.0)
    );
    for s in stats.iter().filter(|s| s.ms > 300.0) {
        let _ = writeln!(rep, "  langsam: {} {:.0} ms ({} Byte)", s.key, s.ms, s.source_bytes);
    }
    eprintln!("{rep}");
    assert!(errors.is_empty(), "Übersetzungsfehler:\n{}", errors.join("\n"));
}

/// V2-QA: Unter DX12 übersetzt FXC die WGSL-Shader (über HLSL) strenger als Vulkan. Der Färbe-Shader
/// scheiterte dort an `rule_cover` („Not all control paths return a value“) – die ganze App rechnete
/// unter DX12 unbemerkt auf der CPU. Dieser Test baut auf dem DX12-Adapter (falls vorhanden) den
/// Renderer mit allen Färbe- und Hilfspipelines und je einen Kernel jeder Kernel-Familie.
#[test]
fn dx12_builds_color_pipelines_and_kernel_families() {
    use fz_core::FormulaId as F;
    use fz_gpu::{GpuContext, GpuMap, GpuRenderer, KernelKey, NumType};
    let _serial = crate::common::serial();
    let name = std::env::var("FZ_TEST_GPU").unwrap_or_else(|_| "NVIDIA".into());
    let Some(ctx) = GpuContext::open_headless(wgpu::Backends::DX12, &name).or_else(|| GpuContext::open_headless(wgpu::Backends::DX12, "")) else {
        eprintln!("[dx12] kein DX12-Adapter – übersprungen");
        return;
    };
    eprintln!("[dx12] Gerät: {}", ctx.describe());
    let r = GpuRenderer::new(&ctx).unwrap_or_else(|e| panic!("Renderer unter DX12: {e}"));
    let keys = [
        KernelKey::Deep { formula: F::Mandelbrot, ty: NumType::DfexpBla, de: false, map: GpuMap::Param },
        KernelKey::Deep { formula: F::BurningShip, ty: NumType::F32r, de: false, map: GpuMap::Param },
        KernelKey::Standard { formula: F::Newton3, julia: false, de: false },
        KernelKey::Standard { formula: F::Lyapunov, julia: false, de: false },
        KernelKey::Deep { formula: F::Nova, ty: NumType::Dfexp, de: false, map: GpuMap::Param },
        KernelKey::Deep { formula: F::Cosh, ty: NumType::Dfexp, de: false, map: GpuMap::Param },
        KernelKey::Deep { formula: F::Phoenix, ty: NumType::Dfexp, de: false, map: GpuMap::Param },
    ];
    let mut errors = Vec::new();
    for k in keys {
        if fz_gpu::internals::kernel_source(k, true).is_none() {
            continue;
        }
        let t0 = std::time::Instant::now();
        match r.precompile(&[k]) {
            Ok(()) => eprintln!("[dx12] {} übersetzt ({:.1} s)", k.label(), t0.elapsed().as_secs_f64()),
            Err(e) => {
                let first = e.to_string().lines().find(|l| l.contains("error X")).unwrap_or("").trim().to_string();
                eprintln!("[dx12] {} FEHLER: {first}", k.label());
                errors.push(k.label());
            }
        }
    }
    eprintln!("[dx12] Fehler: {errors:?}");
    // Bekannt (V2-QA, docs/messungen/v2-qa.md Q23): Der K7-Kernel (transzendent) löst in FXC einen internen
    // Compilerfehler aus („Abs/Negate modifier not allowed“: FXC faltet abs/−x in den Ganzzahlbefehl von
    // exp_of); unter DX12 rechnen diese Formeln in der Tiefe auf der CPU. Alle anderen Familien müssen gehen.
    let known = ["deep/cosh/dfexp"];
    let unexpected: Vec<_> = errors.iter().filter(|e| !known.contains(&e.as_str())).collect();
    assert!(unexpected.is_empty(), "DX12-Übersetzungsfehler: {unexpected:?}");
}
