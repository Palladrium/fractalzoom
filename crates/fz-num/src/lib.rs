//! Zahlentypen für Fractalzoom.
//!
//! Übernommen aus den eigenen Prototypen `prototypes/k1-bignum` (Festkomma-Bignum) und
//! `prototypes/k5-bla` (floatexp). Herleitung: `docs/herleitung/bignum.md`.
//!
//! - [`limbs`]: Grundkerne auf u64-Limbs; BMI2/ADX-Assemblerkern mit Laufzeitweiche
//!   (`FZ_NO_ASM=1` erzwingt den portablen u128-Code).
//! - [`mul`]: Karatsuba, Toom-3, Mulders' kurzes Produkt; Schwellen aus K1 (Abschnitt 4).
//! - [`fixed`]: Festkomma-Zahl [`Fixed`] (Vorzeichen-Betrag, Wert = ±mag/2^(64F)),
//!   Produkt-Arbeitsbereich [`Mul`], Umwandlungen von/nach `dashu_int::IBig`-Festkomma und
//!   floatexp.
//! - [`orbit`]: Referenzorbit der quadratischen Formelfamilie (Mandelbrot, Tricorn, Burning
//!   Ship, Celtic …) mit 1 oder mehr Threads (K1, Formel V3; P5-2: beliebig viele, kalibriert).
//! - [`par`] (P5-2): zeilenweise Aufteilung der drei Quadrate auf T Threads (bitgleich), dauerhaftes
//!   Thread-Team (kurz aktiv warten, dann parken), physische Kerne, Threadbudget, Kalibrierung.
//! - [`floatexp`]: [`FloatExp`] (f64-Mantisse + i64-Exponent), Trait [`Real`] für f64 und
//!   floatexp, komplexer Typ [`Cx`], `diffabs`.
//! - [`elem`] (P4, WP1): Elementarfunktionen in Festkomma (Kehrwert, Division, √, exp, ln,
//!   sin/cos, sinh/cosh, atan2, π, ln 2) über den Arbeitsbereich [`Elem`].
//! - [`cfixed`] (P4, WP1): komplexe Festkomma-Zahl [`CFixed`] mit mul, div, sqrt, exp, log,
//!   sin, cos, pow (Hauptzweige) und Polynom-Nullstellen per Newton.
//! - [`floatexp_fn`] (P4, WP2): Trait [`RealFn`] mit sin, cos, exp, ln, expm1, log1p, sinc,
//!   expm1c, log1pc, cosm1, atan2 für f64 und floatexp, komplexe Hilfen.
//!
//! Austausch mit `fz_core::types::{Fexp, CFexp}`: [`FloatExp::to_parts`] /
//! [`FloatExp::from_parts`] liefern bzw. nehmen `(m, e)` mit |m| in [0.5, 1) und `i32`-Exponent.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod cfixed;
pub mod elem;
pub mod fixed;
pub mod floatexp;
pub mod floatexp_fn;
pub mod limbs;
pub mod mul;
pub mod orbit;
pub mod par;

pub use cfixed::{CFixed, poly_roots_f64};
pub use elem::{Elem, Tune, ln2_fixed, pi_fixed};
pub use fixed::{Fixed, Mul, MulMode, limbs_for_bits};
pub use floatexp::{Cx, FloatExp, Real, diffabs};
pub use floatexp_fn::RealFn;
pub use orbit::{OrbitConfig, OrbitEnd, QuadRule, Threads, auto_threads, quad_orbit, warm_up_threads};
pub use par::{CpuTopology, cpu_topology, orbit_thread_budget};
