//! Dateibasierter Key/Value-Speicher fuer Desktop (Schritt J1).
//!
//! - Loest standardmaessig den Ordner neben der eigenen Binary auf (`FileStorage::beside_exe`),
//!   mit automatischem Fallback auf einen beschreibbaren Benutzer-/Arbeitsordner.
//! - Schreibt atomar ueber eine temporaere Datei + `rename` (mit Windows-Fallback),
//!   damit Abstuerze keine halb geschriebene INI hinterlassen.

use pinball_platform::Storage;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Bereinigt einen Key zu einem sicheren Dateinamen ohne Pfad-Ausbruch.
pub fn sanitize_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for ch in key.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().all(|c| c == '.') {
        return "_default".to_string();
    }
    while out.contains("..") {
        out = out.replace("..", "_");
    }
    out
}

/// Prueft, ob ein Ordner existiert (bzw. angelegt werden kann) und beschreibbar ist.
pub fn is_dir_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let probe = dir.join(format!(".pinball_probe_{}_{seq}.tmp", std::process::id()));
    let ok = File::create(&probe).is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// Waehlt den ersten beschreibbaren Ordner aus `candidates` (sonst `fallback`).
pub fn resolve_writable_dir(candidates: &[PathBuf], fallback: PathBuf) -> PathBuf {
    for dir in candidates {
        if is_dir_writable(dir) {
            return dir.clone();
        }
    }
    fallback
}

/// Standard-Benutzerordner als Fallback, falls der Binary-Ordner schreibgeschuetzt ist.
fn user_config_fallback_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(|base| PathBuf::from(base).join("3D-Pinball-Rust"))
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return Some(PathBuf::from(xdg).join("3d-pinball-rust"));
        }
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".config").join("3d-pinball-rust"))
    }
}

/// Dateibasierter Key/Value-Speicher (eine Datei pro Key in einem Basisordner).
#[derive(Debug, Clone)]
pub struct FileStorage {
    dir: PathBuf,
}

impl FileStorage {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Loest den Speicherordner neben der laufenden Binary auf; falls schreibgeschuetzt,
    /// Fallback auf Benutzer-Konfigurationsordner, aktuelles Arbeitsverzeichnis oder Temp.
    pub fn beside_exe() -> Self {
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe()
            && let Some(parent) = exe.parent()
        {
            candidates.push(parent.to_path_buf());
        }
        if let Some(cfg) = user_config_fallback_dir() {
            candidates.push(cfg);
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd);
        }
        let dir = resolve_writable_dir(&candidates, std::env::temp_dir().join("3d-pinball-rust"));
        Self { dir }
    }

    /// Gibt den aufgeloesten Basisordner zurueck.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn key_path(&self, key: &str) -> PathBuf {
        self.dir.join(sanitize_key(key))
    }

    /// Atomares Schreiben: Temp-Datei im selben Ordner + `sync_all` + `rename` (mit Fallback).
    fn write_atomic(&self, target: &Path, value: &[u8]) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "data".to_string());
        let tmp = self.dir.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));

        let write_res = (|| -> std::io::Result<()> {
            let mut f = File::create(&tmp)?;
            f.write_all(value)?;
            f.sync_all()?;
            Ok(())
        })();

        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }

        if fs::rename(&tmp, target).is_ok() {
            return Ok(());
        }

        // Windows-Fallback falls Ziel kurz gesperrt war: direkt schreiben und Temp aufraeumen.
        let fallback_res = fs::write(target, value);
        let _ = fs::remove_file(&tmp);
        fallback_res
    }
}

impl Storage for FileStorage {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let path = self.key_path(key);
        if !path.is_file() {
            return None;
        }
        fs::read(path).ok()
    }

    fn set(&mut self, key: &str, value: &[u8]) {
        let target = self.key_path(key);
        let _ = self.write_atomic(&target, value);
    }

    fn remove(&mut self, key: &str) {
        let _ = fs::remove_file(self.key_path(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_engine::highscore::HighScoreTable;
    use pinball_engine::options::Options;

    fn fresh_temp_dir(label: &str) -> PathBuf {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pb_j1_{label}_{}_{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn file_storage_atomic_roundtrip_and_no_leftover_tmp() {
        let dir = fresh_temp_dir("roundtrip");
        let mut s = FileStorage::new(&dir);
        assert_eq!(s.get("pinball_recomp.ini"), None);

        s.set("pinball_recomp.ini", b"[Pinball]\nSounds=1\nMusic=0\n");
        assert_eq!(
            s.get("pinball_recomp.ini").as_deref(),
            Some(b"[Pinball]\nSounds=1\nMusic=0\n".as_slice())
        );

        // Ueberschreiben + binaere Bytes (inkl. NUL und 0xFF)
        let bin = [0x00u8, 0x01, 0x7F, 0x80, 0xFE, 0xFF];
        s.set("pinball_recomp.ini", &bin);
        assert_eq!(s.get("pinball_recomp.ini").as_deref(), Some(bin.as_slice()));

        // Keine vergessenen .tmp-Dateien im Ordner
        let entries: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["pinball_recomp.ini".to_string()]);

        s.remove("pinball_recomp.ini");
        assert_eq!(s.get("pinball_recomp.ini"), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_corrupt_files_fall_back_to_defaults() {
        let dir = fresh_temp_dir("corrupt");
        let mut s = FileStorage::new(&dir);

        // Fehlende Datei -> Defaults
        assert_eq!(s.get("pinball_recomp.ini"), None);
        let opt_default = Options::new();
        assert_eq!(opt_default.get_int("Pinball", "Sounds", 1), 1);
        assert_eq!(opt_default.get_int("Pinball", "Music", 0), 0);

        // Kaputte Bytes (ungueltiges UTF-8 + kaputte INI/Highscore-Pruefsumme) -> Defaults
        s.set("pinball_recomp.ini", b"\xFF\xFE\x00[[[kaputt\n0.Score=999999\nVerification=123\n");
        let raw = s.get("pinball_recomp.ini").unwrap();
        let text = String::from_utf8_lossy(&raw);
        let opt = Options::from_ini(&text);
        assert_eq!(opt.get_int("Pinball", "Sounds", 1), 1);
        assert_eq!(opt.get_int("Pinball", "Players", 1), 1);

        let mut hs = HighScoreTable::new();
        hs.read_from_options(&opt, "Pinball");
        assert!(hs.entries.iter().all(|e| e.score == -999), "Manipulierte Highscores muessen verworfen werden");

        // Ordner statt Datei unter dem Key-Namen -> get liefert None statt Fehler/Panic
        fs::create_dir_all(dir.join("dir_key")).unwrap();
        assert_eq!(s.get("dir_key"), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_writable_dir_falls_back_when_primary_is_blocked() {
        let base = fresh_temp_dir("fallback");
        fs::create_dir_all(&base).unwrap();

        // Eine regulaere Datei als "Ordner"-Kandidat erzwingt fehlendes Schreibrecht/create_dir_all-Fehler
        let blocked = base.join("not_a_dir");
        fs::write(&blocked, b"block").unwrap();
        let good = base.join("writable_fallback");
        let last = base.join("last_resort");

        let chosen = resolve_writable_dir(&[blocked.clone(), good.clone()], last);
        assert_eq!(chosen, good);

        // beside_exe liefert immer einen real beschreibbaren Ordner
        let exe_storage = FileStorage::beside_exe();
        assert!(is_dir_writable(exe_storage.dir()));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sanitize_key_blocks_path_traversal() {
        assert_eq!(sanitize_key("pinball_recomp.ini"), "pinball_recomp.ini");
        assert_eq!(sanitize_key(".."), "_default");
        assert_eq!(sanitize_key(""), "_default");
        let escaped = sanitize_key("../evil/..\\out.ini");
        assert!(!escaped.contains('/'));
        assert!(!escaped.contains('\\'));
        assert!(!escaped.starts_with(".."));
    }
}
