//! Plattformgrenze (Nachfolger von `hal.h`): nur Traits, keine Implementierung.

pub mod audio;
pub use audio::{
    AudioRingBuffer, AudioSink, DEFAULT_RING_CAPACITY, DEFAULT_TARGET_BUFFER, LinearResampler,
    MIXER_SAMPLE_RATE, MusicSink, NullAudioSink, NullMusicSink,
    OUTPUT_SAMPLE_RATE,
};

use std::fmt;

/// Monotone Zeit. Kein `sleep`: die Hauptschleife gehoert der UI.
pub trait Clock {
    fn now_us(&self) -> u64;
    fn now_ms(&self) -> u32 {
        (self.now_us() / 1000) as u32
    }
}

/// Key/Value-Speicher (Config, Highscores). Nativ: Datei, Web: localStorage/IndexedDB.
pub trait Storage {
    fn get(&self, key: &str) -> Option<Vec<u8>>;
    fn set(&mut self, key: &str, value: &[u8]);
    fn remove(&mut self, key: &str);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetError {
    NotFound(String),
    Io(String),
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::NotFound(n) => write!(f, "Asset nicht gefunden: {n}"),
            AssetError::Io(e) => write!(f, "Asset-Fehler: {e}"),
        }
    }
}

impl std::error::Error for AssetError {}

/// Zugriff auf die Original-Dateien. Namen sind case-insensitiv.
pub trait AssetSource {
    fn read(&self, name: &str) -> Result<Vec<u8>, AssetError>;
    fn list(&self) -> Vec<String>;
}

/// Assets im Speicher (Web-Upload, Tests).
#[derive(Default, Debug, Clone)]
pub struct MemAssets {
    files: Vec<(String, Vec<u8>)>,
}

impl MemAssets {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: impl Into<String>, data: Vec<u8>) {
        let name = name.into();
        let key = name.to_ascii_lowercase();
        self.files.retain(|(n, _)| n.to_ascii_lowercase() != key);
        self.files.push((name, data));
    }
}

impl AssetSource for MemAssets {
    fn read(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let key = name.to_ascii_lowercase();
        self.files
            .iter()
            .find(|(n, _)| n.to_ascii_lowercase() == key)
            .map(|(_, d)| d.clone())
            .ok_or_else(|| AssetError::NotFound(name.to_string()))
    }

    fn list(&self) -> Vec<String> {
        self.files.iter().map(|(n, _)| n.clone()).collect()
    }
}

/// In-Memory-Speicher fuer Tests und als Fallback (z. B. wasm32 ohne localStorage).
#[derive(Default, Debug, Clone)]
pub struct MemStorage {
    entries: Vec<(String, Vec<u8>)>,
}

impl MemStorage {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Storage for MemStorage {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    fn set(&mut self, key: &str, value: &[u8]) {
        if let Some((_, v)) = self.entries.iter_mut().find(|(k, _)| k == key) {
            v.clear();
            v.extend_from_slice(value);
        } else {
            self.entries.push((key.to_string(), value.to_vec()));
        }
    }

    fn remove(&mut self, key: &str) {
        self.entries.retain(|(k, _)| k != key);
    }
}

/// Manuell gesteuerte Uhr fuer Tests.
#[derive(Default, Debug, Clone, Copy)]
pub struct ManualClock {
    pub us: u64,
}

impl Clock for ManualClock {
    fn now_us(&self) -> u64 {
        self.us
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn mem_assets_case_insensitive() {
        let mut a = MemAssets::new();
        a.insert("PINBALL.DAT", vec![1, 2, 3]);
        assert_eq!(a.read("pinball.dat").unwrap(), vec![1, 2, 3]);
        assert!(matches!(a.read("x"), Err(AssetError::NotFound(_))));
        a.insert("pinball.dat", vec![9]);
        assert_eq!(a.list().len(), 1);
        assert_eq!(a.read("PINBALL.DAT").unwrap(), vec![9]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn manual_clock_ms() {
        let c = ManualClock { us: 2_500 };
        assert_eq!(c.now_ms(), 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn mem_storage_roundtrip() {
        let mut s = MemStorage::new();
        assert_eq!(s.get("cfg"), None);
        s.set("cfg", b"Players=2");
        assert_eq!(s.get("cfg").as_deref(), Some(b"Players=2".as_slice()));
        s.set("cfg", b"Players=3");
        assert_eq!(s.get("cfg").as_deref(), Some(b"Players=3".as_slice()));
        s.remove("cfg");
        assert_eq!(s.get("cfg"), None);
    }
}
