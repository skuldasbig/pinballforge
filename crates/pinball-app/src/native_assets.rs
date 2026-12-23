//! Native Asset-Suche und -Validierung (Schritt J2).
//!
//! Suchreihenfolge:
//! 1. `--assets <pfad>` (explizite Angabe auf der Kommandozeile; bei Fehler kein stiller Fallback)
//! 2. `PB_ASSETS`-Umgebungsvariable (Entwicklung / Tests)
//! 3. Ordner der laufenden Binary (`current_exe().parent()`, damit `pinballforge.exe` neben `Pinball.exe` liegt)
//! 4. Aktuelles Arbeitsverzeichnis (`current_dir()`)
//!
//! Nutzt [`pinball_assets::select::select_asset_files`] (case-insensitiv, `Pinball_org.exe`-Bevorzugung)
//! und [`pinball_assets::validate::validate_assets`] (Pflichtdateien, Groesse, Header).

use crate::app::MissingAssetsInfo;
use pinball_assets::select::select_asset_files;
use pinball_assets::validate::{ValidationError, validate_assets};
use pinball_platform::MemAssets;
use std::fs;
use std::path::{Path, PathBuf};

/// Ergebnis einer erfolgreichen Asset-Suche.
#[derive(Debug, Clone)]
pub struct LoadedNativeAssets {
    pub dir: PathBuf,
    pub assets: MemAssets,
    pub file_count: usize,
}

/// Fehler beim Laden aus einem einzelnen Ordner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirLoadError {
    DirUnreadable(String),
    FileRead { file: String, err: String },
    Validation(ValidationError),
}

impl std::fmt::Display for DirLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DirLoadError::DirUnreadable(e) => write!(f, "Ordner nicht lesbar: {e}"),
            DirLoadError::FileRead { file, err } => write!(f, "Datei {file} nicht lesbar: {err}"),
            DirLoadError::Validation(v) => write!(f, "{v}"),
        }
    }
}

/// Parst `--assets <pfad>` bzw. `--assets=<pfad>` aus den Kommandozeilen-Argumenten.
pub fn parse_assets_arg<I, S>(args: I) -> Option<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        if s == "--assets" {
            return iter.next().map(|v| PathBuf::from(v.as_ref()));
        }
        if let Some(rest) = s.strip_prefix("--assets=")
            && !rest.is_empty()
        {
            return Some(PathBuf::from(rest));
        }
    }
    None
}

/// Baut die deduplizierte Kandidatenliste in der festgelegten Suchreihenfolge.
///
/// Ist `cli_assets` gesetzt, wird **nur** dieser Pfad geprueft (kein stiller Fallback auf andere Ordner).
pub fn build_search_candidates(
    cli_assets: Option<PathBuf>,
    env_assets: Option<PathBuf>,
    exe_dir: Option<PathBuf>,
    cwd: Option<PathBuf>,
) -> Vec<PathBuf> {
    if let Some(cli) = cli_assets {
        return vec![cli];
    }
    let mut out = Vec::new();
    for cand in [env_assets, exe_dir, cwd].into_iter().flatten() {
        if !cand.as_os_str().is_empty() && !out.contains(&cand) {
            out.push(cand);
        }
    }
    out
}

/// Laedt und validiert ein Asset-Paket aus einem konkreten Ordner.
pub fn load_assets_from_dir(dir: &Path) -> Result<LoadedNativeAssets, DirLoadError> {
    let entries = fs::read_dir(dir).map_err(|e| DirLoadError::DirUnreadable(e.to_string()))?;
    let mut file_names = Vec::new();
    for entry in entries.flatten() {
        if entry.path().is_file() {
            file_names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }

    let selected = select_asset_files(&file_names);
    let mut assets = MemAssets::new();
    for (disk_name, asset_name) in &selected {
        let bytes = fs::read(dir.join(disk_name)).map_err(|e| DirLoadError::FileRead {
            file: disk_name.clone(),
            err: e.to_string(),
        })?;
        assets.insert(asset_name.clone(), bytes);
    }

    validate_assets(&assets, None).map_err(DirLoadError::Validation)?;
    Ok(LoadedNativeAssets {
        dir: dir.to_path_buf(),
        assets,
        file_count: selected.len(),
    })
}

/// Durchsucht die Kandidaten der Reihe nach und liefert das erste gueltige Asset-Paket
/// oder einen strukturierten Fehlerbericht fuer die egui-Anzeige.
pub fn discover_assets_in(candidates: &[PathBuf]) -> Result<LoadedNativeAssets, MissingAssetsInfo> {
    let mut attempts: Vec<(String, String)> = Vec::new();
    let mut best_reason: Option<String> = None;

    for dir in candidates {
        match load_assets_from_dir(dir) {
            Ok(loaded) => return Ok(loaded),
            Err(err) => {
                let reason = err.to_string();
                let is_more_specific = matches!(
                    err,
                    DirLoadError::Validation(
                        ValidationError::WrongSize { .. }
                            | ValidationError::BadChecksum { .. }
                            | ValidationError::InvalidDat(_)
                    )
                );
                if best_reason.is_none() || is_more_specific {
                    best_reason = Some(reason.clone());
                }
                attempts.push((dir.display().to_string(), reason));
            }
        }
    }

    let primary_reason = best_reason
        .unwrap_or_else(|| "Keine Suchpfade fuer Original-Assets verfuegbar.".to_string());
    Err(MissingAssetsInfo {
        primary_reason,
        searched_dirs: attempts,
    })
}

/// Vollstaendige native Suche anhand von CLI (`--assets`), `PB_ASSETS`, Binary-Ordner und CWD.
pub fn discover_native_assets() -> Result<LoadedNativeAssets, MissingAssetsInfo> {
    let cli = parse_assets_arg(std::env::args().skip(1));
    let env_dir = std::env::var_os("PB_ASSETS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let cwd = std::env::current_dir().ok();
    let candidates = build_search_candidates(cli, env_dir, exe_dir, cwd);
    discover_assets_in(&candidates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_assets::validate::PINBALL_DAT_SIZE;
    use pinball_platform::AssetSource as _;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn fresh_dir(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pb_j2_{tag}_{}_{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Baut ein minimales synthethisches `PINBALL.DAT` exakt mit `PINBALL_DAT_SIZE` Bytes
    /// und gueltigem `PARTOUT(4.0)RESOURCE`-Header (0 Bytes Originaldaten).
    fn synthetic_valid_dat() -> Vec<u8> {
        let mut buf = vec![0u8; PINBALL_DAT_SIZE];
        buf[..20].copy_from_slice(b"PARTOUT(4.0)RESOURCE");
        // Header: 183 Bytes Mindestgroesse, 0 Gruppen (num_groups @ Offset 175 = 0u16)
        buf
    }

    #[test]
    fn parse_assets_arg_supports_both_forms() {
        assert_eq!(parse_assets_arg(["--foo", "--bar"]), None);
        assert_eq!(
            parse_assets_arg(["--assets", "C:\\Games\\Pinball"]),
            Some(PathBuf::from("C:\\Games\\Pinball"))
        );
        assert_eq!(
            parse_assets_arg(["--assets=D:/pinball"]),
            Some(PathBuf::from("D:/pinball"))
        );
        assert_eq!(parse_assets_arg(["--assets="]), None);
    }

    #[test]
    fn build_search_candidates_respects_priority_and_cli_override() {
        let cli = PathBuf::from("cli_dir");
        let env = PathBuf::from("env_dir");
        let exe = PathBuf::from("exe_dir");
        let cwd = PathBuf::from("cwd_dir");

        // Explizites --assets ueberschreibt alles andere
        assert_eq!(
            build_search_candidates(Some(cli.clone()), Some(env.clone()), Some(exe.clone()), Some(cwd.clone())),
            vec![cli]
        );

        // Ohne --assets: PB_ASSETS -> exe_dir -> cwd (dedupliziert)
        assert_eq!(
            build_search_candidates(None, Some(env.clone()), Some(exe.clone()), Some(cwd.clone())),
            vec![env.clone(), exe.clone(), cwd.clone()]
        );
        assert_eq!(
            build_search_candidates(None, None, Some(exe.clone()), Some(exe.clone())),
            vec![exe]
        );
    }

    #[test]
    fn load_assets_case_insensitive_and_prefers_pinball_org_exe() {
        let dir = fresh_dir("case_and_org");
        fs::write(dir.join("pinball.dat"), synthetic_valid_dat()).unwrap();
        fs::write(dir.join("font.Dat"), b"FONT").unwrap();
        fs::write(dir.join("pinball.exe"), b"C_REBUILD_FAKE").unwrap();
        fs::write(dir.join("Pinball_org.exe"), b"ORIGINAL_PE_BYTES").unwrap();
        fs::write(dir.join("sound1.wav"), b"RIFF").unwrap();
        fs::write(dir.join("pinballforge.exe"), b"RUST_BIN").unwrap();
        fs::write(dir.join("pinball_recomp.ini"), b"[Pinball]\n").unwrap();

        let loaded = load_assets_from_dir(&dir).expect("synthetischer Satz muss gueltig sein");
        assert_eq!(loaded.dir, dir);
        assert_eq!(loaded.file_count, 4); // PINBALL.DAT, FONT.DAT, Pinball.exe, sound1.wav
        assert_eq!(
            loaded.assets.read("Pinball.exe").unwrap(),
            b"ORIGINAL_PE_BYTES",
            "Pinball_org.exe muss Vorrang vor pinball.exe haben"
        );
        assert!(loaded.assets.read("PINBALL.DAT").is_ok());
        assert!(loaded.assets.read("FONT.DAT").is_ok());
        assert!(loaded.assets.read("SOUND1.WAV").is_ok());
        assert!(loaded.assets.read("pinballforge.exe").is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_or_incomplete_dirs_produce_clear_missing_report() {
        let empty = fresh_dir("empty");
        let partial = fresh_dir("partial");
        fs::write(partial.join("Pinball.exe"), b"MZ").unwrap();
        fs::write(partial.join("PINBALL.DAT"), b"too_short").unwrap();
        fs::write(partial.join("FONT.DAT"), b"F").unwrap();

        let err = discover_assets_in(&[empty.clone(), partial.clone()]).unwrap_err();
        assert_eq!(err.searched_dirs.len(), 2);
        // Der spezifischere Groessenfehler aus `partial` wird als Hauptgrund bevorzugt
        assert!(err.primary_reason.contains("928700"), "reason={}", err.primary_reason);
        assert!(err.searched_dirs[0].1.contains("Pinball.exe"));

        // Nur leerer Ordner -> meldet fehlende Pflichtdatei
        let err_empty = discover_assets_in(&[empty.clone()]).unwrap_err();
        assert!(err_empty.primary_reason.contains("Pflichtdatei fehlt"));

        let _ = fs::remove_dir_all(&empty);
        let _ = fs::remove_dir_all(&partial);
    }
}
