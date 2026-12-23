//! INI-basierte Optionen (1:1-Semantik zu `clean/config.c` + `hal/hal_config.c`, Schritt B6).
//!
//! Persistenz läuft außerhalb der Engine über `pinball-platform::Storage` (Bytes rein/raus);
//! die Engine selbst bleibt frei von Dateisystem- und Web-APIs.

/// Standardsektion aus `hal_config.c`.
pub const DEFAULT_SECTION: &str = "Pinball";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    section: String,
    key: String,
    value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    entries: Vec<Entry>,
}

fn norm_section(section: &str) -> &str {
    if section.is_empty() { DEFAULT_SECTION } else { section }
}

/// Parst eine führende Dezimalzahl wie C `strtol(s, &end, 10)` (mit `int32_t`-Kappung).
fn parse_c_int(raw: &str) -> Option<i32> {
    let s = raw.trim_start();
    let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = s.strip_prefix('+') {
        (false, r)
    } else {
        (false, s)
    };
    let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 {
        return None;
    }
    let digits = &rest[..digits_len];
    let mut acc: u64 = 0;
    for b in digits.bytes() {
        acc = acc.saturating_mul(10).saturating_add(u64::from(b - b'0'));
    }
    let val = if neg {
        if acc > i32::MAX as u64 { i32::MIN } else { -(acc as i32) }
    } else {
        acc.min(i32::MAX as u64) as i32
    };
    Some(val)
}

impl Options {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parst eine INI-Datei im Format von `hal_config.c` (toleriert CRLF/LF, `;`- und `#`-Kommentare).
    pub fn from_ini(text: &str) -> Self {
        let mut opts = Self::new();
        let mut cur_sec = DEFAULT_SECTION.to_string();
        for line in text.lines() {
            let s = line.trim();
            if s.is_empty() || s.starts_with(';') || s.starts_with('#') {
                continue;
            }
            if let Some(rest) = s.strip_prefix('[') {
                if let Some((sec, _)) = rest.split_once(']') {
                    cur_sec = norm_section(sec.trim()).to_string();
                }
                continue;
            }
            if let Some((k, v)) = s.split_once('=') {
                opts.set_string(&cur_sec, k.trim(), v.trim());
            }
        }
        opts
    }

    /// Serialisiert im Format von `hal_config.c` (Sektionen in erster Reihenfolge gruppiert).
    pub fn to_ini(&self) -> String {
        let mut out = String::new();
        for (i, entry) in self.entries.iter().enumerate() {
            let seen_before = self.entries[..i]
                .iter()
                .any(|e| e.section.eq_ignore_ascii_case(&entry.section));
            if seen_before {
                continue;
            }
            out.push('[');
            out.push_str(&entry.section);
            out.push_str("]\n");
            for e in &self.entries[i..] {
                if e.section.eq_ignore_ascii_case(&entry.section) {
                    out.push_str(&e.key);
                    out.push('=');
                    out.push_str(&e.value);
                    out.push('\n');
                }
            }
            out.push('\n');
        }
        out
    }

    fn find_index(&self, section: &str, key: &str) -> Option<usize> {
        let sec = norm_section(section);
        self.entries
            .iter()
            .position(|e| e.section.eq_ignore_ascii_case(sec) && e.key.eq_ignore_ascii_case(key))
    }

    pub fn get_int(&self, section: &str, key: &str, default_val: i32) -> i32 {
        let Some(idx) = self.find_index(section, key) else {
            return default_val;
        };
        let v = &self.entries[idx].value;
        if v.is_empty() {
            return default_val;
        }
        parse_c_int(v).unwrap_or(default_val)
    }

    pub fn get_string(&self, section: &str, key: &str, default_val: &str) -> String {
        match self.find_index(section, key) {
            Some(idx) => self.entries[idx].value.clone(),
            None => default_val.to_string(),
        }
    }

    pub fn set_int(&mut self, section: &str, key: &str, value: i32) {
        self.set_string(section, key, &value.to_string());
    }

    pub fn set_string(&mut self, section: &str, key: &str, value: &str) {
        if key.is_empty() {
            return;
        }
        let sec = norm_section(section);
        if let Some(idx) = self.find_index(sec, key) {
            self.entries[idx].value = value.to_string();
        } else {
            self.entries.push(Entry {
                section: sec.to_string(),
                key: key.to_string(),
                value: value.to_string(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn get_set_defaults_and_case_insensitivity() {
        let mut opt = Options::new();
        assert_eq!(opt.get_int("", "Sounds", 7), 7);
        assert_eq!(opt.get_string("Pinball", "Table0", "def"), "def");

        opt.set_int("", "Sounds", 1);
        opt.set_string("pinball", "table0", "SpaceCadet");
        opt.set_string("SpaceCadet", "Table Name", "Space Cadet");

        assert_eq!(opt.get_int("PINBALL", "sounds", 0), 1);
        assert_eq!(opt.get_string("", "TABLE0", ""), "SpaceCadet");
        assert_eq!(opt.get_string("spacecadet", "table name", ""), "Space Cadet");

        // Überschreiben behält Reihenfolge und Sektionsgruppierung (wie hal_config.c).
        opt.set_int("Pinball", "Sounds", 0);
        let ini = opt.to_ini();
        let reloaded = Options::from_ini(&ini);
        assert_eq!(reloaded.to_ini(), ini);
        assert_eq!(reloaded.get_int("Pinball", "Sounds", 99), 0);
        assert_eq!(reloaded.get_string("Pinball", "table0", ""), "SpaceCadet");
        assert_eq!(reloaded.get_string("SpaceCadet", "Table Name", ""), "Space Cadet");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn parses_c_style_ini_with_comments_and_crlf() {
        let sample = "\
; Kommentar\r\n\
# FakeKey=123\r\n\
[SpaceCadet]\r\n\
Table Version = 1\r\n\
0.Score=-999\r\n\
Verification=-4995\r\n\
BadInt=abc\r\n\
\r\n\
[Pinball]\r\n\
Players=2\r\n\
Left Flippper key=81\r\n\
";
        let opt = Options::from_ini(sample);
        assert_eq!(opt.get_int("SpaceCadet", "Table Version", 0), 1);
        assert_eq!(opt.get_int("SpaceCadet", "0.Score", 0), -999);
        assert_eq!(opt.get_int("SpaceCadet", "Verification", 0), -4995);
        assert_eq!(opt.get_int("SpaceCadet", "BadInt", 42), 42);
        assert_eq!(opt.get_int("Pinball", "Players", 1), 2);
        assert_eq!(opt.get_int("Pinball", "Left Flippper key", 0), 81);
        assert!(!opt.to_ini().contains("FakeKey"), "#-Kommentar mit '=' muss ignoriert werden");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn options_roundtrip_via_storage_trait() {
        use pinball_platform::{MemStorage, Storage};
        let mut store = MemStorage::new();
        let mut opt = Options::new();
        opt.set_int("Pinball", "Players", 3);
        opt.set_string("SpaceCadet", "Table Name", "Space Cadet");
        store.set("pinball_recomp.ini", opt.to_ini().as_bytes());

        let bytes = store.get("pinball_recomp.ini").unwrap();
        let loaded = Options::from_ini(std::str::from_utf8(&bytes).unwrap());
        assert_eq!(loaded.get_int("Pinball", "Players", 1), 3);
        assert_eq!(loaded.get_string("SpaceCadet", "Table Name", ""), "Space Cadet");
    }

}
