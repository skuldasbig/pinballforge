//! Plattform-Implementierung fuer Desktop (Windows/Linux/macOS).

pub mod audio;
pub mod storage;
pub use audio::NativeAudioSink;
pub use storage::FileStorage;

use pinball_platform::{AssetError, AssetSource, Clock};
use std::path::PathBuf;
use std::time::Instant;

pub struct NativeClock(Instant);

impl NativeClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for NativeClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for NativeClock {
    fn now_us(&self) -> u64 {
        self.0.elapsed().as_micros() as u64
    }
}

/// Assets aus einem Ordner (case-insensitiver Dateiname).
pub struct DirAssets {
    dir: PathBuf,
}

impl DirAssets {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        let want = name.to_ascii_lowercase();
        std::fs::read_dir(&self.dir)
            .ok()?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().to_ascii_lowercase() == want)
            .map(|e| e.path())
    }
}

impl AssetSource for DirAssets {
    fn read(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let p = self.find(name).ok_or_else(|| AssetError::NotFound(name.to_string()))?;
        std::fs::read(p).map_err(|e| AssetError::Io(e.to_string()))
    }

    fn list(&self) -> Vec<String> {
        std::fs::read_dir(&self.dir)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default()
    }
}
