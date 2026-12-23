//! Spielkern: reines Rust, keine Plattformabhaengigkeit (laeuft nativ und auf wasm32).
//!
//! Darf NICHT verwenden: `std::fs`, `std::thread`, `std::time::Instant`, Blockieren.

pub mod components;
pub mod framebuffer;
pub mod game;
pub mod gfx;
pub mod highscore;
pub mod input;
pub mod loader;
pub mod math;
pub mod objlist;
pub mod options;
pub mod physics;
pub mod physics_dispatch;
pub mod rng;
pub mod sound;
pub mod control;
pub mod table;
pub mod table_dispatch;
pub mod timer;
#[cfg(test)]
mod testutil;

pub use framebuffer::Framebuffer;
pub use input::{Action, InputState};
