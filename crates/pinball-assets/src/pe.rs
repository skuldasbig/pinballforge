//! Minimaler, reiner Rust-PE32-Resource-Parser (Schritt C2).
//!
//! Liest ohne `unsafe` und ohne Fremd-Crates direkt aus der Original-`Pinball.exe`:
//! - `RT_STRING` (Typ 6): alle Stringtable-Einträge (`id -> String`)
//! - `RT_RCDATA` (Typ 10): benannte Rohdaten, insbesondere `PBMSG_FT` (Meldungs-Font, 21 702 B)

use std::collections::BTreeMap;

const RT_STRING: u32 = 6;
const RT_RCDATA: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeError {
    TooShort,
    BadSignature(&'static str),
    NoResourceSection,
    InvalidOffset,
}

impl std::fmt::Display for PeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PeError::TooShort => write!(f, "PE-Datei ist zu kurz oder abgeschnitten"),
            PeError::BadSignature(s) => write!(f, "Ungültige PE-Signatur: {s}"),
            PeError::NoResourceSection => write!(f, "Keine Resource-Sektion (.rsrc) gefunden"),
            PeError::InvalidOffset => write!(f, "Ungültiger Offset in PE-Resource-Tabelle"),
        }
    }
}

impl std::error::Error for PeError {}

#[derive(Debug, Clone, Default)]
pub struct PeResources {
    strings: BTreeMap<u32, String>,
    rcdata: BTreeMap<String, Vec<u8>>,
}

impl PeResources {
    /// Parst `RT_STRING` und `RT_RCDATA` aus den Bytes einer PE32-Datei (`Pinball.exe`).
    pub fn parse(pe: &[u8]) -> Result<Self, PeError> {
        if pe.len() < 0x40 {
            return Err(PeError::TooShort);
        }
        if pe.get(0..2) != Some(b"MZ") {
            return Err(PeError::BadSignature("MZ"));
        }
        let pe_off = rd_u32(pe, 0x3C)? as usize;
        if pe_off.checked_add(4).is_none_or(|end| end > pe.len()) {
            return Err(PeError::TooShort);
        }
        if pe.get(pe_off..pe_off + 4) != Some(b"PE\0\0") {
            return Err(PeError::BadSignature("PE\\0\\0"));
        }

        let num_sections = rd_u16(pe, pe_off + 6)? as usize;
        let opt_size = rd_u16(pe, pe_off + 20)? as usize;
        let opt_off = pe_off + 24;
        let magic = rd_u16(pe, opt_off)?;
        let data_dir_off = match magic {
            0x010B => opt_off + 96,  // PE32
            0x020B => opt_off + 112, // PE32+
            _ => return Err(PeError::BadSignature("OptionalHeader.Magic")),
        };

        // Resource Data Directory ist Index 2 (je 8 Byte: VirtualAddress, Size).
        let rsrc_rva = rd_u32(pe, data_dir_off + 2 * 8)?;
        let rsrc_size = rd_u32(pe, data_dir_off + 2 * 8 + 4)?;
        if rsrc_rva == 0 || rsrc_size == 0 {
            return Err(PeError::NoResourceSection);
        }

        let sec_table_off = opt_off + opt_size;
        let mut sections = Vec::with_capacity(num_sections);
        for i in 0..num_sections {
            let so = sec_table_off + i * 40;
            let vsize = rd_u32(pe, so + 8)?;
            let vaddr = rd_u32(pe, so + 12)?;
            let raw_size = rd_u32(pe, so + 16)?;
            let raw_ptr = rd_u32(pe, so + 20)?;
            sections.push((vaddr, vsize.max(raw_size), raw_ptr, raw_size));
        }

        let rva_to_off = |rva: u32| -> Result<usize, PeError> {
            for &(vaddr, span, raw_ptr, raw_size) in &sections {
                if rva >= vaddr && rva < vaddr.saturating_add(span) {
                    let delta = rva - vaddr;
                    if delta < raw_size {
                        let off = raw_ptr.checked_add(delta).ok_or(PeError::InvalidOffset)? as usize;
                        if off < pe.len() {
                            return Ok(off);
                        }
                    }
                }
            }
            Err(PeError::InvalidOffset)
        };

        let rsrc_base = rva_to_off(rsrc_rva)?;
        let mut out = Self::default();

        // Ebene 1: Typ
        for e1 in read_dir_entries(pe, rsrc_base, rsrc_base)? {
            if !e1.is_subdir {
                continue;
            }
            let DirKey::Id(res_type) = e1.key else { continue };
            if res_type != RT_STRING && res_type != RT_RCDATA {
                continue;
            }

            // Ebene 2: Name / ID (bei RT_STRING ist es die Block-ID: (id >> 4) + 1)
            for e2 in read_dir_entries(pe, rsrc_base, e1.offset)? {
                if !e2.is_subdir {
                    continue;
                }
                // Ebene 3: Sprache (erste verfügbare nehmen, wie LoadString/FindResource ohne explizite Sprache)
                let lang_entries = read_dir_entries(pe, rsrc_base, e2.offset)?;
                let Some(e3) = lang_entries.into_iter().find(|e| !e.is_subdir) else {
                    continue;
                };
                let data_entry_off = e3.offset;
                let data_rva = rd_u32(pe, data_entry_off)?;
                let data_size = rd_u32(pe, data_entry_off + 4)? as usize;
                let data_off = rva_to_off(data_rva)?;
                let data_end = data_off.checked_add(data_size).ok_or(PeError::InvalidOffset)?;
                let payload = pe.get(data_off..data_end).ok_or(PeError::InvalidOffset)?;

                match (res_type, e2.key) {
                    (RT_STRING, DirKey::Id(block_id)) if block_id >= 1 => {
                        let base_id = (block_id - 1) * 16;
                        parse_string_block(payload, base_id, &mut out.strings)?;
                    }
                    (RT_RCDATA, DirKey::Name(name)) => {
                        out.rcdata.insert(name.to_ascii_uppercase(), payload.to_vec());
                    }
                    _ => {}
                }
            }
        }

        Ok(out)
    }

    /// Liefert den Text zur Stringtable-ID (entspricht `hal_load_string`).
    pub fn get_string(&self, id: u32) -> Option<&str> {
        self.strings.get(&id).map(String::as_str)
    }

    /// Alle vorhandenen String-IDs in aufsteigender Reihenfolge.
    pub fn string_ids(&self) -> impl Iterator<Item = (u32, &str)> {
        self.strings.iter().map(|(&id, s)| (id, s.as_str()))
    }

    /// Liefert RCDATA-Bytes (case-insensitiv, z. B. `"PBMSG_FT"`).
    pub fn get_rcdata(&self, name: &str) -> Option<&[u8]> {
        self.rcdata.get(&name.to_ascii_uppercase()).map(Vec::as_slice)
    }
}

enum DirKey {
    Id(u32),
    Name(String),
}

struct DirEntry {
    key: DirKey,
    is_subdir: bool,
    offset: usize,
}

fn read_dir_entries(
    pe: &[u8],
    rsrc_base: usize,
    dir_off: usize,
) -> Result<Vec<DirEntry>, PeError> {
    let n_named = rd_u16(pe, dir_off + 12)? as usize;
    let n_id = rd_u16(pe, dir_off + 14)? as usize;
    let total = n_named + n_id;
    let mut entries = Vec::with_capacity(total);

    for i in 0..total {
        let eo = dir_off + 16 + i * 8;
        let name_field = rd_u32(pe, eo)?;
        let data_field = rd_u32(pe, eo + 4)?;

        let key = if name_field & 0x8000_0000 != 0 {
            let str_off = rsrc_base
                .checked_add((name_field & 0x7FFF_FFFF) as usize)
                .ok_or(PeError::InvalidOffset)?;
            let char_len = rd_u16(pe, str_off)? as usize;
            let mut units = Vec::with_capacity(char_len);
            for j in 0..char_len {
                units.push(rd_u16(pe, str_off + 2 + j * 2)?);
            }
            DirKey::Name(String::from_utf16_lossy(&units))
        } else {
            DirKey::Id(name_field)
        };

        let is_subdir = data_field & 0x8000_0000 != 0;
        let target_off = rsrc_base
            .checked_add((data_field & 0x7FFF_FFFF) as usize)
            .ok_or(PeError::InvalidOffset)?;
        entries.push(DirEntry { key, is_subdir, offset: target_off });
    }
    Ok(entries)
}

fn parse_string_block(
    payload: &[u8],
    base_id: u32,
    out: &mut BTreeMap<u32, String>,
) -> Result<(), PeError> {
    let mut pos = 0usize;
    for i in 0..16u32 {
        let len = rd_u16(payload, pos)? as usize;
        pos += 2;
        if len == 0 {
            continue;
        }
        let byte_len = len.checked_mul(2).ok_or(PeError::InvalidOffset)?;
        let end = pos.checked_add(byte_len).ok_or(PeError::InvalidOffset)?;
        if end > payload.len() {
            return Err(PeError::TooShort);
        }
        let mut units = Vec::with_capacity(len);
        for j in 0..len {
            units.push(rd_u16(payload, pos + j * 2)?);
        }
        pos = end;
        out.insert(base_id + i, String::from_utf16_lossy(&units));
    }
    Ok(())
}

fn rd_u16(data: &[u8], off: usize) -> Result<u16, PeError> {
    let end = off.checked_add(2).ok_or(PeError::TooShort)?;
    let bytes = data.get(off..end).ok_or(PeError::TooShort)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn rd_u32(data: &[u8], off: usize) -> Result<u32, PeError> {
    let end = off.checked_add(4).ok_or(PeError::TooShort)?;
    let bytes = data.get(off..end).ok_or(PeError::TooShort)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn corrupt_or_short_pe_returns_error_not_panic() {
        assert!(matches!(PeResources::parse(b""), Err(PeError::TooShort)));
        assert!(matches!(PeResources::parse(&[0u8; 64]), Err(PeError::BadSignature("MZ"))));
        let mut bad_mz = vec![0u8; 256];
        bad_mz[0x3C] = 0x80;
        bad_mz[0x80..0x84].copy_from_slice(b"PE\0\0");
        assert!(matches!(PeResources::parse(&bad_mz), Err(PeError::BadSignature("MZ"))));

        // Gültiger MZ+PE32-Header, aber abgeschnittene .rsrc-Sektion -> Fehler statt Panik.
        let mut trunc_rsrc = vec![0u8; 0x200];
        trunc_rsrc[0..2].copy_from_slice(b"MZ");
        trunc_rsrc[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        trunc_rsrc[0x80..0x84].copy_from_slice(b"PE\0\0");
        trunc_rsrc[0x86..0x88].copy_from_slice(&1u16.to_le_bytes()); // 1 Sektion
        trunc_rsrc[0x94..0x96].copy_from_slice(&0xE0u16.to_le_bytes()); // OptionalHeader-Größe
        trunc_rsrc[0x98..0x9A].copy_from_slice(&0x010Bu16.to_le_bytes()); // PE32
        // DataDirectory[2] (rsrc) bei 0x98 + 96 + 16 = 0x108: RVA=0x2000, Size=0x100
        trunc_rsrc[0x108..0x10C].copy_from_slice(&0x2000u32.to_le_bytes());
        trunc_rsrc[0x10C..0x110].copy_from_slice(&0x100u32.to_le_bytes());
        // Sektion 0 bei 0x98 + 0xE0 = 0x178: VSize=0x100, VAddr=0x2000, RawSize=0x100, RawPtr=0x1F8 (abgeschnitten!)
        trunc_rsrc[0x178 + 8..0x178 + 12].copy_from_slice(&0x100u32.to_le_bytes());
        trunc_rsrc[0x178 + 12..0x178 + 16].copy_from_slice(&0x2000u32.to_le_bytes());
        trunc_rsrc[0x178 + 16..0x178 + 20].copy_from_slice(&0x100u32.to_le_bytes());
        trunc_rsrc[0x178 + 20..0x178 + 24].copy_from_slice(&0x1F8u32.to_le_bytes());
        assert!(matches!(PeResources::parse(&trunc_rsrc), Err(PeError::TooShort)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vl_pinball_exe_has_pbmsg_ft_and_strings() {
        use pinball_platform::AssetSource;
        let Some(a) = crate::testing::test_assets_or_skip("vl_pinball_exe_has_pbmsg_ft_and_strings") else {
            return;
        };
        let exe = a.read("Pinball.exe").unwrap();
        let res = PeResources::parse(&exe).unwrap();
        let font = res.get_rcdata("PBMSG_FT").expect("PBMSG_FT muss vorhanden sein");
        assert_eq!(font.len(), 21_702, "PBMSG_FT Groesse");
        assert_eq!(crate::crc::crc32(font), 0x1F92_F85F, "PBMSG_FT CRC32 (nativ + wasm32)");
        assert_eq!(res.string_ids().count(), 189, "189 Strings in Pinball.exe");
        assert!(res.get_string(0x9F).is_some(), "Standard-Tastenbelegung (0x9F)");
    }

}
