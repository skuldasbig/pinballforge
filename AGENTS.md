# AGENTS.md — Arbeitsregeln für PinballForge

Rust-Reimplementierung von *3D Pinball for Windows – Space Cadet*.
Aufbau und Befehle: siehe [README.md](README.md).

## Harte Regeln

1. **Keine Originaldateien ins Repository** – weder Grafiken, Sounds, Musik noch `Pinball.exe`, auch nicht als Testdaten.
2. **Alles bleibt im Repository.** Code und Tests verweisen auf keine Ordner außerhalb. Daten von außen kommen nur über Umgebungsvariablen (`PB_ASSETS`, `PB_ARCHIVE`).
3. **Golden-Traces sind die Referenz.** Weicht ein Lauf ab, ist der Code falsch, nicht der Trace.
4. **Float-Determinismus.** Keine Umstellungen, die Rechenreihenfolge oder Genauigkeit in der Physik ändern.
5. **Keine erfundenen Konstanten.** Verhalten, das nicht belegt ist, wird im Code als Annahme markiert.

## Ablauf einer Änderung

1. Änderung umsetzen.
2. `cargo test --workspace` – bei Spiellogik, Rendering oder Audio zusätzlich mit `PB_ASSETS`.
3. Bei Oberfläche, Eingabe oder Audio: nativ **und** im Browser prüfen.

## Commits

`typ(bereich): Kurzbeschreibung` (`feat`, `fix`, `refactor`, `docs`, `chore`, `test`).
