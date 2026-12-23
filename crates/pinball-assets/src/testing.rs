//! Original-Assets in Tests.
//!
//! - nativ: Ordner aus der Umgebungsvariable `PB_ASSETS` (zur Laufzeit gelesen).
//! - wasm32: zur **Build-Zeit** eingebettet (`build.rs`), nur wenn `PB_ASSETS` beim Build gesetzt war.
//!
//! Fehlen die Assets, liefern die Funktionen `None`; Tests melden das ausdruecklich als `SKIPPED`
//! (und gelten damit **nicht** als gruen im Sinne der Abnahme).

use pinball_platform::MemAssets;

#[cfg(target_arch = "wasm32")]
mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));
}

/// Assets fuer Tests, falls verfuegbar.
///
/// Panikt mit klarer Meldung, wenn `PB_ASSETS` gesetzt ist, aber nicht brauchbar (nativ) - ein
/// Tippfehler im Pfad darf Tests nicht stillschweigend ueberspringen lassen.
pub fn test_assets() -> Option<MemAssets> {
    #[cfg(target_arch = "wasm32")]
    {
        if embedded::EMBEDDED.is_empty() {
            return None;
        }
        let mut a = MemAssets::new();
        for (name, data) in embedded::EMBEDDED {
            a.insert(*name, data.to_vec());
        }
        Some(a)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = std::env::var("PB_ASSETS").ok().filter(|d| !d.is_empty())?;
        Some(load_dir(std::path::Path::new(&dir)).unwrap_or_else(|e| panic!("PB_ASSETS={dir}: {e}")))
    }
}

/// Wie [`test_assets`], meldet bei fehlenden Assets aber `SKIPPED` fuer den namentlich genannten Test.
pub fn test_assets_or_skip(test: &str) -> Option<MemAssets> {
    let a = test_assets();
    if a.is_none() {
        // stdout statt stderr: wird mit `cargo test -- --nocapture` bzw. im wasm-Runner sichtbar.
        println!("SKIPPED (keine Assets): {test}");
    }
    a
}

#[cfg(not(target_arch = "wasm32"))]
fn load_dir(dir: &std::path::Path) -> Result<MemAssets, String> {
    let names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let selected = crate::select::select_asset_files(&names);
    if selected.is_empty() {
        return Err("keine Asset-Dateien im Ordner (PINBALL.DAT, SOUND*.WAV, ...)".into());
    }
    let mut a = MemAssets::new();
    for (file, asset) in selected {
        a.insert(asset, std::fs::read(dir.join(&file)).map_err(|e| format!("{file}: {e}"))?);
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::select_asset_files;
    use pinball_platform::AssetSource;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn select_picks_game_files_and_renames_original_exe() {
        let sel = select_asset_files(&names(&[
            "PINBALL.DAT", "Sound1.wav", "pinball_recomp.ini", "Pinball_org.exe", "pinball.exe", "readme.txt", "PINBALL.MID",
        ]));
        let assets: Vec<&str> = sel.iter().map(|(_, a)| a.as_str()).collect();
        assert_eq!(assets, ["PINBALL.DAT", "Pinball.exe", "PINBALL.MID", "Sound1.wav"]);
        assert_eq!(sel[1].0, "Pinball_org.exe", "Original gewinnt gegen den C-Nachbau");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn select_plain_archive_layout() {
        let sel = select_asset_files(&names(&["Pinball.exe", "FONT.DAT", "table.bmp"]));
        assert_eq!(sel.len(), 3);
        assert!(sel.iter().any(|(f, a)| f == "Pinball.exe" && a == "Pinball.exe"));
    }

    /// A3-Abnahme: mit Assets hat `PINBALL.DAT` 928 700 Byte (nativ und wasm32); ohne: `SKIPPED`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn pinball_dat_has_expected_size() {
        let Some(a) = test_assets_or_skip("pinball_dat_has_expected_size") else { return };
        assert_eq!(a.read("PINBALL.DAT").unwrap().len(), 928_700);
        assert_eq!(a.read("pinball.exe").unwrap().len(), 281_088, "Original-Pinball.exe");
        assert_eq!(a.list().iter().filter(|n| n.to_ascii_lowercase().ends_with(".wav")).count(), 60, "67 Dateien im Archiv = 60 WAV + 7 sonstige");
    }
}
