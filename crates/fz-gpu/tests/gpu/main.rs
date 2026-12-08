//! GPU-Tests von fz-gpu (ein Testprogramm, ein gemeinsames Gerät, seriell).
//!
//! Lange Validierungen und Messungen sind `#[ignore]` und werden gezielt gestartet.

mod common;
mod t_compile;
mod cpu_ref;
mod t_standard;
mod hp_ref;
mod t_deep;
mod t_color;
mod t_resume;
mod bench;
mod t_fzcore;
mod t_k5;
mod t_julia;
mod t_trans;
mod t_rational;
mod t_interior;
mod t_two;
