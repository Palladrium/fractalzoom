//! Deep-Weg der Klassen K6 (zwei Zustandsregister: Phoenix, Manowar, Spider, Fibonacci-Mandelbrot,
//! Fibonacci-Celtic) und K8 (Barnsley III) auf der GPU (P4-C3).
//!
//! Referenzsatz, Upload und Auftrag wie der allgemeine Weg von C1 (`generic.rs`: `GenericRef`,
//! `pack`, Zweig in `create_job`); eigener Kernel `wgsl/deep_two.wgsl` (Zustand mit zwei Registern,
//! 56 Byte je Pixel). Zahlentyp immer `dfexp`. Barnsley I/II rechnen nur auf der CPU (Zweigwechsel
//! brauchen Nachreferenzen, `fz_core::render::delta_two`), ebenso Sierpiński (Bitalgorithmus).
//! Herleitung: `docs/herleitung/k6k8-zwei-register-stueckweise.md` §6.

use fz_core::FormulaId;
use fz_core::hpstep::GenSet;

use crate::codegen::GpuMap;
use crate::numtype::NumType;

/// Quelltext des Kernels.
pub const DEEP_TWO: &str = include_str!("wgsl/deep_two.wgsl");

/// Zustandsbytes je Pixel (`struct ST` in `deep_two.wgsl`).
pub const STATE_BYTES: u64 = 56;

/// Hat die Formel den K6/K8-Kernel?
pub fn supported(f: FormulaId) -> bool {
    matches!(
        f,
        FormulaId::Phoenix
            | FormulaId::Manowar
            | FormulaId::Spider
            | FormulaId::FibonacciMandelbrot
            | FormulaId::FibonacciCeltic
            | FormulaId::Barnsley3
    )
}

/// Abbildungen: Parameterebene, Julia-Modus (nicht Spider).
pub fn supports_map(f: FormulaId, map: GpuMap) -> bool {
    match map {
        GpuMap::Param => true,
        GpuMap::Julia => f.info().julia_capable,
        _ => false,
    }
}

/// Zustandsbytes je Pixel für diese Formel (0: kein K6/K8-Kernel).
pub fn state_bytes(f: FormulaId) -> u64 {
    if supported(f) { STATE_BYTES } else { 0 }
}

/// Formelkonstante für Tabellenzeile 4 (Phoenix-P, Manowar 1; sonst 0).
pub fn table_const(set: &GenSet) -> (f64, f64) {
    fz_core::hp_two::phoenix_p(set.formula, &set.params)
}

fn kind(f: FormulaId) -> u32 {
    match f {
        FormulaId::Phoenix | FormulaId::Manowar => 0,
        FormulaId::Spider => 1,
        FormulaId::FibonacciMandelbrot => 2,
        FormulaId::FibonacciCeltic => 3,
        _ => 5,
    }
}

/// Index der Nullspur: Die Parameterebene von Phoenix/Manowar und Fibonacci mit Startwerten 0
/// beginnt selbst bei 0 (Spur 0); sonst ist es Spur 1. Der Kernel bekommt ihn über die Spurzahl
/// in der Tabelle; hier als Konstante für beide Fälle: `ZERO_T = T − 1` (letzte Spur).
fn zero_track_expr() -> &'static str {
    "(tab[0].x - 1u)"
}

/// Kernel-Quelltext (nur `dfexp`, ohne Distanzschätzung).
pub fn two_source(f: FormulaId, ty: NumType, de: bool, map: GpuMap, use_fma: bool) -> Option<String> {
    if !supported(f) || ty != NumType::Dfexp || de || !supports_map(f, map) {
        return None;
    }
    let mut s = String::with_capacity(40 * 1024);
    s.push_str(crate::codegen::COMMON);
    s.push_str(&crate::codegen::ARITH.replace("USE_FMA_VALUE", if use_fma { "true" } else { "false" }));
    s.push_str(&format!(
        "const JULIA: bool = {};\nconst NA: u32 = {}u;\nconst KIND: u32 = {}u;\nconst CRIT: bool = {};\n",
        map.is_julia(),
        fz_core::hp_two::aux_count(f),
        kind(f),
        fz_core::hp_two::critical_rebase(f),
    ));
    s.push_str(&DEEP_TWO.replace("ZERO_T", zero_track_expr()));
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_for_all_kinds() {
        for f in FormulaId::all().filter(|f| supported(*f)) {
            assert!(two_source(f, NumType::Dfexp, false, GpuMap::Param, false).is_some(), "{f:?}");
            assert_eq!(two_source(f, NumType::Dfexp, false, GpuMap::Julia, false).is_some(), f != FormulaId::Spider, "{f:?}");
        }
    }
}
