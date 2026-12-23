//! Plattform-Implementierung fuer den Browser (wasm32): Uhr, WebAudio, `localStorage`, IndexedDB.

pub mod audio;
pub mod idb;
pub mod storage;
#[cfg(target_arch = "wasm32")]
pub use audio::WebAudioSink;
pub use storage::LocalStorage;

use pinball_platform::Clock;
use web_time::Instant;

/// `web_time::Instant` funktioniert nativ und im Browser (`performance.now`).
pub struct WebClock(Instant);

impl WebClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for WebClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for WebClock {
    fn now_us(&self) -> u64 {
        self.0.elapsed().as_micros() as u64
    }
}
