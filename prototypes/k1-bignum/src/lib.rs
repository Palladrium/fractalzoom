//! K1 prototype: fixed-point bignum for Mandelbrot reference orbits.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]
pub mod bench;
pub mod dashu_ref;
pub mod fixed;
pub mod limbs;
pub mod mul;
pub mod orbit;
pub mod rng;
