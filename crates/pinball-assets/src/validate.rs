//! Asset-Prüfung (Schritt C7): Pflichtdateien, Größe und Prüfsumme von `PINBALL.DAT`.

use crate::crc::crc32;
use pinball_platform::AssetSource;

pub const PINBALL_DAT_SIZE: usize = 928_700;
pub const PINBALL_EXE_SIZE: usize = 281_088;
pub const REQUIRED_FILES: &[&str] = &["Pinball.exe", "PINBALL.DAT", "FONT.DAT"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    MissingFile(String),
    WrongSize { file: String, expected: usize, actual: usize },
    BadChecksum { file: String, expected: u32, actual: u32 },
    InvalidDat(String),
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ValidationError::MissingFile(name) => write!(f, "Pflichtdatei fehlt: {name}"),
            ValidationError::WrongSize { file, expected, actual } => {
                write!(f, "Falsche Dateigröße bei {file}: erwartet {expected} B, ist {actual} B")
            }
            ValidationError::BadChecksum { file, expected, actual } => {
                write!(f, "Falsche Prüfsumme (Version?) bei {file}: erwartet {expected:08X}, ist {actual:08X}")
            }
            ValidationError::InvalidDat(e) => write!(f, "PINBALL.DAT ungültig: {e}"),
        }
    }
}

impl std::error::Error for ValidationError {}

/// Prüft ein Asset-Paket auf Pflichtdateien, Größe von `PINBALL.DAT`, optional erwarteten CRC32
/// und gültigen `PARTOUT(4.0)RESOURCE`-Header.
pub fn validate_assets(assets: &dyn AssetSource, expected_dat_crc: Option<u32>) -> Result<(), ValidationError> {
    for &name in REQUIRED_FILES {
        if assets.read(name).is_err() {
            return Err(ValidationError::MissingFile(name.to_string()));
        }
    }

    let dat = assets
        .read("PINBALL.DAT")
        .map_err(|_| ValidationError::MissingFile("PINBALL.DAT".to_string()))?;
    if dat.len() != PINBALL_DAT_SIZE {
        return Err(ValidationError::WrongSize {
            file: "PINBALL.DAT".to_string(),
            expected: PINBALL_DAT_SIZE,
            actual: dat.len(),
        });
    }
    if let Some(want_crc) = expected_dat_crc {
        let got_crc = crc32(&dat);
        if got_crc != want_crc {
            return Err(ValidationError::BadChecksum {
                file: "PINBALL.DAT".to_string(),
                expected: want_crc,
                actual: got_crc,
            });
        }
    }
    crate::dat::DatFile::parse(&dat).map_err(|e| ValidationError::InvalidDat(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_platform::MemAssets;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn missing_file_and_wrong_size_give_clear_messages() {
        let mut a = MemAssets::new();
        a.insert("Pinball.exe", vec![0]);
        let err = validate_assets(&a, None).unwrap_err();
        assert!(err.to_string().contains("PINBALL.DAT"), "{err}");

        a.insert("PINBALL.DAT", vec![1, 2, 3]);
        a.insert("FONT.DAT", vec![4, 5, 6]);
        let err = validate_assets(&a, None).unwrap_err();
        assert!(err.to_string().contains("928700"), "{err}");

        // Richtige Größe (928 700 B), aber kaputter Header -> InvalidDat.
        a.insert("PINBALL.DAT", vec![0u8; PINBALL_DAT_SIZE]);
        let err = validate_assets(&a, None).unwrap_err();
        assert!(matches!(err, ValidationError::InvalidDat(_)), "{err}");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vl_complete_assets_pass_and_wrong_checksum_fails() {
        let Some(a) = crate::testing::test_assets_or_skip("vl_complete_assets_pass_and_wrong_checksum_fails") else {
            return;
        };
        let dat_crc = crc32(&a.read("PINBALL.DAT").unwrap());
        validate_assets(&a, Some(dat_crc)).unwrap();
        let err = validate_assets(&a, Some(dat_crc ^ 1)).unwrap_err();
        assert!(matches!(err, ValidationError::BadChecksum { .. }));
    }
}
