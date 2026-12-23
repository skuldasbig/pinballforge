//! Archiv-Entpacker für `.7z` und `.zip` vollständig im Speicher (Schritt C1).
//!
//! Nativ und auf `wasm32-unknown-unknown` nutzbar (kein Dateisystem, kein Server-Upload).
//! Unterordner im Archiv werden auf den Basisnamen reduziert und Groß-/Kleinschreibung
//! wird über `MemAssets` normalisiert.

use pinball_platform::MemAssets;
use std::io::{Cursor, Read};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    UnsupportedFormat,
    Decode(String),
    Empty,
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ArchiveError::UnsupportedFormat => write!(f, "unbekanntes Archivformat (erwartet .7z oder .zip)"),
            ArchiveError::Decode(e) => write!(f, "Archiv konnte nicht entpackt werden: {e}"),
            ArchiveError::Empty => write!(f, "Archiv enthält keine Dateien"),
        }
    }
}

impl std::error::Error for ArchiveError {}

/// Liefert den Dateinamen ohne Unterordner (akzeptiert `/` und `\`).
fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn is_7z(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C])
}

fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") || bytes.starts_with(b"PK\x07\x08")
}

/// Erkennt das Archivformat anhand der Signatur (`.7z` oder `.zip`) und entpackt alle Dateien
/// flach in ein [`MemAssets`].
pub fn unpack_archive(bytes: &[u8]) -> Result<MemAssets, ArchiveError> {
    if is_7z(bytes) {
        unpack_7z(bytes)
    } else if is_zip(bytes) {
        unpack_zip(bytes)
    } else {
        Err(ArchiveError::UnsupportedFormat)
    }
}

/// Entpackt ein `.7z`-Archiv (inkl. LZMA, LZMA2, Delta, BCJ2) im Speicher.
pub fn unpack_7z(bytes: &[u8]) -> Result<MemAssets, ArchiveError> {
    let mut assets = MemAssets::new();
    let mut count = 0usize;
    let cursor = Cursor::new(bytes);
    let mut reader = sevenz_rust2::ArchiveReader::new(cursor, sevenz_rust2::Password::empty())
        .map_err(|e| ArchiveError::Decode(e.to_string()))?;

    reader
        .for_each_entries(|entry, reader| {
            if entry.is_directory() {
                return Ok(true);
            }
            let name = basename(entry.name());
            if name.is_empty() {
                return Ok(true);
            }
            let mut buf = Vec::with_capacity(entry.size() as usize);
            reader.read_to_end(&mut buf)?;
            assets.insert(name, buf);
            count += 1;
            Ok(true)
        })
        .map_err(|e| ArchiveError::Decode(e.to_string()))?;

    if count == 0 {
        return Err(ArchiveError::Empty);
    }
    Ok(assets)
}

/// Entpackt ein `.zip`-Archiv (Store / Deflate) im Speicher.
pub fn unpack_zip(bytes: &[u8]) -> Result<MemAssets, ArchiveError> {
    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|e| ArchiveError::Decode(e.to_string()))?;
    let mut assets = MemAssets::new();
    let mut count = 0usize;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| ArchiveError::Decode(e.to_string()))?;
        if file.is_dir() {
            continue;
        }
        let raw_name = file.name().map_err(|e| ArchiveError::Decode(e.to_string()))?;
        let name = basename(&raw_name).to_string();
        if name.is_empty() {
            continue;
        }
        let mut buf = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut buf).map_err(|e| ArchiveError::Decode(e.to_string()))?;
        assets.insert(name, buf);
        count += 1;
    }

    if count == 0 {
        return Err(ArchiveError::Empty);
    }
    Ok(assets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_platform::AssetSource;
    use std::io::Write;

    fn make_synthetic_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, data) in files {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buf
    }

    fn make_synthetic_7z(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = sevenz_rust2::ArchiveWriter::new(Cursor::new(&mut buf)).unwrap();
            for (name, data) in files {
                let entry = sevenz_rust2::ArchiveEntry::new_file(name);
                writer.push_archive_entry(entry, Some(Cursor::new(*data))).unwrap();
            }
            writer.finish().unwrap();
        }
        buf
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn synthetic_zip_and_7z_roundtrip_with_subdirs_and_case() {
        let f1: &[u8] = b"hello space cadet pinball!";
        let f2: Vec<u8> = (0..1024u32).map(|i| (i * 37 % 256) as u8).collect();
        let files = [("sub/folder/Test.DAT", f1), ("UPPER\\DATA.BIN", f2.as_slice())];

        for bytes in [make_synthetic_zip(&files), make_synthetic_7z(&files)] {
            let unpacked = unpack_archive(&bytes).unwrap();
            assert_eq!(unpacked.list().len(), 2);
            assert_eq!(unpacked.read("test.dat").unwrap(), f1);
            assert_eq!(unpacked.read("DATA.BIN").unwrap(), f2);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn corrupt_or_unknown_archive_returns_error_not_panic() {
        assert!(matches!(unpack_archive(b""), Err(ArchiveError::UnsupportedFormat)));
        assert!(matches!(unpack_archive(b"not an archive"), Err(ArchiveError::UnsupportedFormat)));
        assert!(matches!(unpack_archive(b"PK\x03\x04truncated"), Err(ArchiveError::Decode(_))));
        assert!(matches!(
            unpack_archive(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0, 0]),
            Err(ArchiveError::Decode(_))
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn vl_real_7z_archive_matches_org_sha256() {
        let Some(org) = crate::testing::test_assets_or_skip("vl_real_7z_archive_matches_org_sha256") else {
            return;
        };
        let Some(archive_path) = std::env::var_os("PB_ARCHIVE") else {
            println!("SKIPPED (PB_ARCHIVE nicht gesetzt): vl_real_7z_archive_matches_org_sha256");
            return;
        };
        let data = std::fs::read(&archive_path).unwrap();
        let unpacked = unpack_archive(&data).unwrap();
        assert_eq!(unpacked.list().len(), 67, "67 Dateien im echten Archiv");
        for name in unpacked.list() {
            let a = unpacked.read(&name).unwrap();
            let b = org.read(&name).unwrap_or_else(|e| panic!("fehlt in PB_ASSETS: {name}: {e}"));
            assert_eq!(crate::crc::crc32(&a), crate::crc::crc32(&b), "CRC-Differenz bei {name}");
            assert_eq!(a.len(), b.len(), "Groessendifferenz bei {name}");
            assert_eq!(a, b, "Bytes verschieden bei {name}");
        }
    }
}
