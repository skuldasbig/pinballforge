//! Headless-Runner fuer Golden-Traces (Nachfolger von `sim_runner.c`).
//! - `trace`: Parser, Ausgabe und Diff des Trace-Formats (A4).
//! - `runner`: der Simulator selbst (H1); Langlauf-Test (H3) in `longrun_tests`.

pub mod runner;
pub mod trace;

#[cfg(test)]
mod golden_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod longrun_tests;
