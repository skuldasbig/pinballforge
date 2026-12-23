//! Bettet bei `PB_ASSETS=<ordner>` die Original-Dateien in wasm32-**Test**-Binaries ein
//!. Native Builds und Builds ohne `PB_ASSETS` bekommen eine leere Liste.
//! Diese Binaries werden nie verteilt (Original-Assets gehoeren nicht ins Repo / in Releases).

include!("src/select.rs");

use std::{env, fmt::Write as _, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=PB_ASSETS");
    println!("cargo:rerun-if-changed=src/select.rs");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("embedded_assets.rs");
    let wasm = env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "wasm32");
    let dir = env::var("PB_ASSETS").ok().filter(|d| !d.is_empty());

    let mut code = String::from("pub const EMBEDDED: &[(&str, &[u8])] = &[\n");
    if let (true, Some(dir)) = (wasm, dir) {
        let dir = PathBuf::from(dir);
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("PB_ASSETS={}: {e}", dir.display()))
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        for (file, asset) in select_asset_files(&names) {
            let path = fs::canonicalize(dir.join(&file)).expect("canonicalize");
            // `\\?\`-Praefix von canonicalize ist fuer include_bytes! unproblematisch; Debug-Format escaped Backslashes.
            println!("cargo:rerun-if-changed={}", path.display());
            writeln!(code, "    ({asset:?}, include_bytes!({:?})),", path.to_string_lossy()).unwrap();
        }
    }
    code.push_str("];\n");
    fs::write(out, code).expect("write embedded_assets.rs");
}
