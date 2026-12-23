//! Browser-`localStorage`-Implementierung fuer [`Storage`] (Schritt J1).
//!
//! - Speichert UTF-8-Werte (z. B. `pinball_recomp.ini`) lesbar mit Praefix `u:`,
//!   beliebige Binaerdaten verlustfrei mit `x:` (Hex).
//! - Faellt automatisch auf [`MemStorage`] zurueck, wenn `window` oder `localStorage`
//!   nicht verfuegbar ist (z. B. Node-Testlauf oder strikter Privatmodus).

use pinball_platform::{MemStorage, Storage};

/// Standard-Schluesselpraefix in `window.localStorage`.
pub const DEFAULT_STORAGE_PREFIX: &str = "pinball_rs:";

/// Kodiert beliebige Bytes verlustfrei fuer `window.localStorage` (UTF-8 lesbar, sonst Hex).
pub fn encode_value(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        let mut out = String::with_capacity(2 + text.len());
        out.push_str("u:");
        out.push_str(text);
        return out;
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("x:");
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

/// Dekodiert einen gespeicherten `localStorage`-String zurueck in Bytes.
/// Ungueltige Hex-Daten liefern `None` (Caller faellt auf Defaults zurueck).
pub fn decode_value(raw: &str) -> Option<Vec<u8>> {
    if let Some(rest) = raw.strip_prefix("u:") {
        return Some(rest.as_bytes().to_vec());
    }
    if let Some(hex) = raw.strip_prefix("x:") {
        let (pairs, rem) = hex.as_bytes().as_chunks::<2>();
        if !rem.is_empty() {
            return None;
        }
        let mut out = Vec::with_capacity(pairs.len());
        for &[hi_b, lo_b] in pairs {
            let hi = hex_nibble(hi_b)?;
            let lo = hex_nibble(lo_b)?;
            out.push((hi << 4) | lo);
        }
        return Some(out);
    }
    // Unpraefixierte Altdaten / manuell bearbeitete Strings als UTF-8 uebernehmen
    Some(raw.as_bytes().to_vec())
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Browser-Storage ueber `web_sys::window().local_storage()` mit sicherem [`MemStorage`]-Fallback.
#[derive(Debug, Clone)]
pub struct LocalStorage {
    prefix: String,
    fallback: MemStorage,
}

impl Default for LocalStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalStorage {
    pub fn new() -> Self {
        Self::with_prefix(DEFAULT_STORAGE_PREFIX)
    }

    pub fn with_prefix(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
            fallback: MemStorage::new(),
        }
    }

    /// Vollstaendiger Schluesselname im `localStorage`.
    pub fn full_key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    #[cfg(target_arch = "wasm32")]
    fn browser_storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    /// `true`, wenn echtes `window.localStorage` im Browser erreichbar ist.
    pub fn is_persistent(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            Self::browser_storage().is_some()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            false
        }
    }
}

impl Storage for LocalStorage {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        #[cfg(target_arch = "wasm32")]
        if let Some(store) = Self::browser_storage() {
            let full = self.full_key(key);
            if let Ok(Some(raw)) = store.get_item(&full) {
                return decode_value(&raw);
            }
            return None;
        }
        self.fallback.get(key)
    }

    fn set(&mut self, key: &str, value: &[u8]) {
        #[cfg(target_arch = "wasm32")]
        if let Some(store) = Self::browser_storage() {
            let full = self.full_key(key);
            let encoded = encode_value(value);
            if store.set_item(&full, &encoded).is_ok() {
                return;
            }
        }
        self.fallback.set(key, value);
    }

    fn remove(&mut self, key: &str) {
        #[cfg(target_arch = "wasm32")]
        if let Some(store) = Self::browser_storage() {
            let full = self.full_key(key);
            if store.remove_item(&full).is_ok() {
                return;
            }
        }
        self.fallback.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn encode_decode_roundtrip_utf8_binary_and_corrupt() {
        // Normale INI (UTF-8 lesbar)
        let ini = b"[Pinball]\nSounds=1\nMusic=0\n";
        let enc = encode_value(ini);
        assert!(enc.starts_with("u:"));
        assert_eq!(decode_value(&enc).as_deref(), Some(ini.as_slice()));

        // Leer + Werte, die selbst mit "u:" oder "x:" beginnen
        for sample in [b"".as_slice(), b"u:literal", b"x:deadbeef"] {
            let e = encode_value(sample);
            assert_eq!(decode_value(&e).as_deref(), Some(sample));
        }

        // Beliebige Binaerbytes (alle 256 Bytewerte)
        let all_bytes: Vec<u8> = (0u8..=255).collect();
        let enc_bin = encode_value(&all_bytes);
        assert!(enc_bin.starts_with("x:"));
        assert_eq!(decode_value(&enc_bin).as_deref(), Some(all_bytes.as_slice()));

        // Kaputte Hex-Daten -> None (Caller nutzt Defaults)
        assert_eq!(decode_value("x:abc"), None);
        assert_eq!(decode_value("x:zz"), None);

        // Unpraefixierte Altdaten -> direkt uebernommen
        assert_eq!(decode_value("Players=2").as_deref(), Some(b"Players=2".as_slice()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn local_storage_roundtrip_and_remove() {
        let mut s = LocalStorage::with_prefix("pinball_rs_test:");
        assert_eq!(s.full_key("pinball_recomp.ini"), "pinball_rs_test:pinball_recomp.ini");
        s.remove("pinball_recomp.ini");
        assert_eq!(s.get("pinball_recomp.ini"), None);

        s.set("pinball_recomp.ini", b"[Pinball]\nSounds=1\nMusic=1\n");
        assert_eq!(
            s.get("pinball_recomp.ini").as_deref(),
            Some(b"[Pinball]\nSounds=1\nMusic=1\n".as_slice())
        );

        let bin = [0x00u8, 0xFF, 0x80, 0x42];
        s.set("bin_key", &bin);
        assert_eq!(s.get("bin_key").as_deref(), Some(bin.as_slice()));

        s.remove("pinball_recomp.ini");
        s.remove("bin_key");
        assert_eq!(s.get("pinball_recomp.ini"), None);
        assert_eq!(s.get("bin_key"), None);
    }
}
