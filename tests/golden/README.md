# Golden-Traces

19 aufgezeichnete Spielverläufe, die die Rust-Version byteidentisch reproduzieren muss
(Test `all_golden_traces_are_byte_identical` in `crates/pinball-sim`).

Sie stammen aus der C-Referenz des Projekts und wurden dort gegen die originale `Pinball.exe` verifiziert.

| Szenario | Skript | Seed |
|---|---|---|
| Start, Flipper, Nudge | `launch_and_flip.sim` | 1337 |
| Voller Tisch (3000 Frames, Demo) | `demo_full_table.sim` | 4242 |
| Pause, Nudge/Tilt, Reset | `modes_and_reset.sim` | 9001 |
| Plunger: kurze Züge | `plunger_short.sim` | 5150 |
| Plunger: sehr langer Zug | `plunger_long.sim` | 777 |
| Pause mitten im Spiel | `play_pause_resume.sim` | 8086 |
| Tilt bis zur Sperre | `tilt_lock.sim` | 31 |
| Spielende (3 Verluste per Tilt) | `game_over.sim` | 2024 |
| Demo, 30 000 Frames | `demo_seed_3/14/23.sim` | 3, 14, 23 |
| 2 / 3 / 4 Spieler | `players_2/3/4.sim` | 2024 |
| Echtes Spiel, 1 Spieler | `gameplay_1p_s11.sim`, `gameplay_1p_s7.sim` | 11, 7 |
| Echtes Spiel, 2 / 3 / 4 Spieler | `gameplay_2p_s9.sim`, `gameplay_3p_s13.sim`, `gameplay_4p_s12.sim` | 9, 13, 12 |

Ein Trace enthält nur Zahlen (Frame, Zeit, Punkte, Ball, Zufallszähler, CRC32 des Bildes) – keine Originaldaten.
Die Bild-Prüfsumme setzt voraus, dass dieselben Originaldateien geladen sind; der Test läuft daher nur mit `PB_ASSETS`.

Fehlersuche: `PB_GOLDEN_ONLY=<name>` prüft ein Szenario, `PB_SIM_OUT=<Ordner>` schreibt die Rust-Traces heraus.
