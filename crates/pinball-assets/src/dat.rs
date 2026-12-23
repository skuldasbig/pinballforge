//! Parser für `PARTOUT(4.0)RESOURCE`-Dateien (`PINBALL.DAT`, `FONT.DAT`) – Schritt C3.
//!
//! 1:1-Semantik zu `partman.c`, vollständig ohne `unsafe` und ohne Dateisystem.

/// Größe der festen Felder je `FieldType` (aus `g_pb_partman_field_size` in `pb_runtime.c`).
/// Negativer Wert bedeutet: 4-Byte-Längenfeld (`u32 LE`) vor dem Payload.
pub const PB_PARTMAN_FIELD_SIZE: [i16; 14] = [2, -1, 2, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 0];

const DAT_SIGNATURE: &[u8] = b"PARTOUT(4.0)RESOURCE";
const DAT_HEADER_LEN: usize = 0xB7; // 183 Bytes

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatError {
    TooShort,
    BadSignature,
    InvalidFieldType(u8),
    InvalidSize,
}

impl std::fmt::Display for DatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DatError::TooShort => write!(f, "DAT-Datei ist abgeschnitten"),
            DatError::BadSignature => write!(f, "Ungültige DAT-Signatur (erwartet PARTOUT(4.0)RESOURCE)"),
            DatError::InvalidFieldType(t) => write!(f, "Unbekannter DAT-Feldtyp: {t}"),
            DatError::InvalidSize => write!(f, "Ungültige Feldgröße in DAT-Datei"),
        }
    }
}

impl std::error::Error for DatError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatEntry {
    pub field_type: u8,
    /// Roh-Bytes des Feldes (bei Typ 1 inkl. 14-Byte `dat_bitmap_header`, bei Typ 12 inkl. 14-Byte ZMap-Header).
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatGroup {
    pub entries: Vec<DatEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatFile {
    pub app_name: String,
    pub description: String,
    pub groups: Vec<DatGroup>,
}

fn cstr_from_slice(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

impl DatFile {
    /// Parst `PINBALL.DAT` oder `FONT.DAT` mit der Standard-Feldgrößentabelle [`PB_PARTMAN_FIELD_SIZE`].
    pub fn parse(data: &[u8]) -> Result<Self, DatError> {
        Self::parse_with_table(data, &PB_PARTMAN_FIELD_SIZE)
    }

    /// Entspricht `pb_partman_load_records`.
    pub fn parse_with_table(data: &[u8], field_size_table: &[i16]) -> Result<Self, DatError> {
        if data.len() < DAT_HEADER_LEN {
            return Err(DatError::TooShort);
        }
        let sig_end = data[..21].iter().position(|&b| b == 0).unwrap_or(21);
        if &data[..sig_end] != DAT_SIGNATURE {
            return Err(DatError::BadSignature);
        }
        let app_name = cstr_from_slice(&data[0x15..0x47]);
        let description = cstr_from_slice(&data[0x47..0xAB]);
        let num_groups = u16::from_le_bytes([data[0xAF], data[0xB0]]) as usize;
        let skip = u16::from_le_bytes([data[0xB5], data[0xB6]]) as usize;

        let mut pos = DAT_HEADER_LEN.checked_add(skip).ok_or(DatError::TooShort)?;
        if pos > data.len() {
            return Err(DatError::TooShort);
        }

        let mut groups = Vec::with_capacity(num_groups);
        for _ in 0..num_groups {
            let num_fields = *data.get(pos).ok_or(DatError::TooShort)? as i8;
            pos += 1;
            if num_fields < 0 {
                return Err(DatError::InvalidSize);
            }
            let n = num_fields as usize;
            let mut entries = Vec::with_capacity(n);
            for _ in 0..n {
                let ftype = *data.get(pos).ok_or(DatError::TooShort)?;
                pos += 1;
                let table_sz = *field_size_table
                    .get(ftype as usize)
                    .ok_or(DatError::InvalidFieldType(ftype))?;
                let fsize = if table_sz < 0 {
                    let end = pos.checked_add(4).ok_or(DatError::TooShort)?;
                    let len_bytes = data.get(pos..end).ok_or(DatError::TooShort)?;
                    pos = end;
                    u32::from_le_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]) as usize
                } else {
                    table_sz as usize
                };
                let end = pos.checked_add(fsize).ok_or(DatError::TooShort)?;
                let payload = data.get(pos..end).ok_or(DatError::TooShort)?;
                pos = end;
                entries.push(DatEntry { field_type: ftype, data: payload.to_vec() });
            }
            groups.push(DatGroup { entries });
        }

        Ok(Self { app_name, description, groups })
    }

    /// Entspricht `pb_partman_field(db, group_idx, field_type)`.
    pub fn field(&self, group_idx: usize, field_type: u8) -> Option<&[u8]> {
        self.field_nth(group_idx, field_type, 0)
    }

    /// Entspricht `pb_partman_field_nth(db, group_idx, field_type, nth)`.
    pub fn field_nth(&self, group_idx: usize, field_type: u8, nth: usize) -> Option<&[u8]> {
        let grp = self.groups.get(group_idx)?;
        let mut seen = 0usize;
        for entry in &grp.entries {
            if entry.field_type == field_type {
                if seen == nth {
                    return Some(entry.data.as_slice());
                }
                seen += 1;
            } else if entry.field_type > field_type {
                break;
            }
        }
        None
    }

    /// Entspricht `pb_partman_field_size(db, group_idx, field_type)`.
    pub fn field_size(&self, group_idx: usize, field_type: u8) -> usize {
        self.field_size_nth(group_idx, field_type, 0)
    }

    /// Entspricht `pb_partman_field_size_nth(db, group_idx, field_type, nth)`.
    pub fn field_size_nth(&self, group_idx: usize, field_type: u8, nth: usize) -> usize {
        self.field_nth(group_idx, field_type, nth).map_or(0, |b| b.len())
    }

    /// Entspricht `pb_partman_record_labeled(db, label)` (sucht rückwärts).
    pub fn record_labeled(&self, label: &str) -> Option<usize> {
        let want = label.as_bytes();
        for idx in (0..self.groups.len()).rev() {
            let Some(raw) = self.field(idx, 3) else { continue };
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            if &raw[..end] == want {
                return Some(idx);
            }
        }
        None
    }

    /// Entspricht `pb_partman_field_labeled(db, label, field_type)`.
    pub fn field_labeled(&self, label: &str, field_type: u8) -> Option<&[u8]> {
        self.field(self.record_labeled(label)?, field_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn invalid_or_truncated_dat_returns_error() {
        assert!(matches!(DatFile::parse(b""), Err(DatError::TooShort)));
        assert!(matches!(DatFile::parse(&[0u8; 200]), Err(DatError::BadSignature)));
        let mut hdr = vec![0u8; DAT_HEADER_LEN];
        hdr[..DAT_SIGNATURE.len()].copy_from_slice(DAT_SIGNATURE);
        hdr[0xAF] = 1; // 1 Gruppe, aber keine Bytes danach
        assert!(matches!(DatFile::parse(&hdr), Err(DatError::TooShort)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn record_labeled_searches_backwards() {
        let dat = DatFile {
            app_name: String::new(),
            description: String::new(),
            groups: vec![
                DatGroup { entries: vec![DatEntry { field_type: 3, data: b"dup\0".to_vec() }] },
                DatGroup { entries: vec![DatEntry { field_type: 3, data: b"dup\0".to_vec() }] },
            ],
        };
        assert_eq!(dat.record_labeled("dup"), Some(1));
    }

}
