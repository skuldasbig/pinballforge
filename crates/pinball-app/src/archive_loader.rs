//! Plattformneutrales Entpacken, Filtern und Validieren von `.7z`/`.zip`-Archiven (Schritt J3).
//!
//! Laeuft nativ und auf `wasm32-unknown-unknown` komplett im Speicher (ohne Server-Upload).

use pinball_assets::archive::unpack_archive;
use pinball_assets::select::select_asset_files;
use pinball_assets::validate::validate_assets;
use pinball_platform::{AssetSource as _, MemAssets};

/// Entpackt ein `.7z`- oder `.zip`-Archiv, normalisiert die Dateinamen ueber
/// [`select_asset_files`] (inkl. `Pinball_org.exe` → `Pinball.exe`) und prueft
/// Pflichtdateien/Groesse/Header ueber [`validate_assets`].
pub fn unpack_and_validate_archive(bytes: &[u8]) -> Result<MemAssets, String> {
    let raw = unpack_archive(bytes).map_err(|e| e.to_string())?;
    let raw_names = raw.list();
    let selected = select_asset_files(&raw_names);
    if selected.is_empty() {
        return Err("Archiv enthaelt keine gueltigen Spiel-Dateien.".to_string());
    }

    let mut filtered = MemAssets::new();
    for (orig_name, asset_name) in selected {
        let data = raw
            .read(&orig_name)
            .map_err(|e| format!("Datei {orig_name} im Archiv nicht lesbar: {e}"))?;
        filtered.insert(asset_name, data);
    }

    validate_assets(&filtered, None).map_err(|e| e.to_string())?;
    Ok(filtered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_assets::crc::crc32;
    use pinball_assets::validate::PINBALL_DAT_SIZE;

    /// Minimales gueltiges Store-ZIP (Methode 0) ohne zusaetzliche Dev-Abhaengigkeiten.
    fn make_store_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();

        for &(name, data) in files {
            let offset = out.len() as u32;
            let crc = crc32(data);
            let len = data.len() as u32;
            let name_bytes = name.as_bytes();
            let name_len = name_bytes.len() as u16;

            // Local file header
            out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // compression: store
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            // Central directory entry
            central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes()); // version made by
            central.extend_from_slice(&20u16.to_le_bytes()); // version needed
            central.extend_from_slice(&0u16.to_le_bytes()); // flags
            central.extend_from_slice(&0u16.to_le_bytes()); // compression: store
            central.extend_from_slice(&0u16.to_le_bytes()); // time
            central.extend_from_slice(&0u16.to_le_bytes()); // date
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&name_len.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra len
            central.extend_from_slice(&0u16.to_le_bytes()); // comment len
            central.extend_from_slice(&0u16.to_le_bytes()); // disk start
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        let count = files.len() as u16;
        out.extend_from_slice(&central);

        // End of central directory
        out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn synthetic_valid_dat() -> Vec<u8> {
        let mut buf = vec![0u8; PINBALL_DAT_SIZE];
        buf[..20].copy_from_slice(b"PARTOUT(4.0)RESOURCE");
        buf
    }

    #[test]
    fn valid_zip_unpacks_filters_and_validates() {
        let dat = synthetic_valid_dat();
        let zip_bytes = make_store_zip(&[
            ("sub/pinball.dat", &dat),
            ("sub/font.dat", b"FONT"),
            ("sub/pinball.exe", b"FAKE"),
            ("sub/Pinball_org.exe", b"ORIG_PE"),
            ("sub/sound1.wav", b"RIFF"),
            ("sub/readme.txt", b"ignore me"),
        ]);

        let assets = unpack_and_validate_archive(&zip_bytes).expect("ZIP muss gueltig sein");
        assert_eq!(assets.list().len(), 4);
        assert_eq!(assets.read("Pinball.exe").unwrap(), b"ORIG_PE");
        assert!(assets.read("PINBALL.DAT").is_ok());
        assert!(assets.read("FONT.DAT").is_ok());
        assert!(assets.read("SOUND1.WAV").is_ok());
        assert!(assets.read("readme.txt").is_err());
    }

    #[test]
    fn invalid_or_incomplete_archive_reports_clear_error() {
        let err_fmt = unpack_and_validate_archive(b"not an archive").unwrap_err();
        assert!(err_fmt.contains(".7z"), "{err_fmt}");

        let zip_missing = make_store_zip(&[("Pinball.exe", b"MZ"), ("FONT.DAT", b"F")]);
        let err_missing = unpack_and_validate_archive(&zip_missing).unwrap_err();
        assert!(err_missing.contains("PINBALL.DAT"), "{err_missing}");

        let zip_junk = make_store_zip(&[("notes.txt", b"hello")]);
        let err_empty = unpack_and_validate_archive(&zip_junk).unwrap_err();
        assert!(err_empty.contains("keine gueltigen Spiel-Dateien"), "{err_empty}");
    }
}
