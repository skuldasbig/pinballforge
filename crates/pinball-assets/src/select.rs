// Auswahl der Asset-Dateien eines entpackten Spiel-Ordners.
// Wird von `build.rs` (per `include!`) und von `lib.rs` (als Modul) benutzt - Regel steht nur hier.

/// Welche Dateien eines Ordners gehoeren zum Spiel, und unter welchem Namen werden sie angeboten?
///
/// Regeln:
/// - Endungen `dat`, `wav`, `mid`, `inf`, `bmp` werden unveraendert uebernommen (alles andere, z. B. `.ini`, nicht).
/// - Das Original-Programm heisst im Archiv `Pinball.exe`. Liegt daneben ein Build des C-Nachbaus
///   (`pinball.exe`), heisst das Original im Referenzordner `Pinball_org.exe` und wird als `Pinball.exe` angeboten;
///   eine gleichzeitig vorhandene `pinball.exe` wird dann ignoriert.
///
/// Rueckgabe: `(Dateiname im Ordner, Name im Asset-Satz)`, nach Asset-Name sortiert (deterministisch).
pub fn select_asset_files(dir_names: &[String]) -> Vec<(String, String)> {
    let has_org = dir_names.iter().any(|n| n.eq_ignore_ascii_case("pinball_org.exe"));
    let mut out: Vec<(String, String)> = Vec::new();
    for n in dir_names {
        let lower = n.to_ascii_lowercase();
        let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
        let asset = match (lower.as_str(), ext) {
            ("pinball_org.exe", _) => "Pinball.exe".to_string(),
            ("pinball.exe", _) if has_org => continue,
            ("pinball.exe", _) => "Pinball.exe".to_string(),
            (_, "dat" | "wav" | "mid" | "inf" | "bmp") => n.clone(),
            _ => continue,
        };
        out.push((n.clone(), asset));
    }
    out.sort_by_cached_key(|e| e.1.to_ascii_lowercase());
    out
}
