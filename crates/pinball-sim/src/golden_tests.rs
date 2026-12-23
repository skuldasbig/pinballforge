//! H1/H2: alle Golden-Traces mit dem Rust-Simulator nachfahren (byteidentisch zum C-Build und zum Original).
use crate::runner::{SimAssets, run_script};
use crate::trace::{Trace, diff};
use pinball_platform::AssetSource;

/// (Name, Skript, erwarteter Trace) aller Szenarien in `tests/golden/`.
const GOLDEN: &[(&str, &str, &str)] = &[
    ("demo_full_table", include_str!("../../../tests/golden/demo_full_table.sim"), include_str!("../../../tests/golden/demo_full_table.trace")),
    ("demo_seed_14", include_str!("../../../tests/golden/demo_seed_14.sim"), include_str!("../../../tests/golden/demo_seed_14.trace")),
    ("demo_seed_23", include_str!("../../../tests/golden/demo_seed_23.sim"), include_str!("../../../tests/golden/demo_seed_23.trace")),
    ("demo_seed_3", include_str!("../../../tests/golden/demo_seed_3.sim"), include_str!("../../../tests/golden/demo_seed_3.trace")),
    ("gameplay_1p_s11", include_str!("../../../tests/golden/gameplay_1p_s11.sim"), include_str!("../../../tests/golden/gameplay_1p_s11.trace")),
    ("gameplay_1p_s7", include_str!("../../../tests/golden/gameplay_1p_s7.sim"), include_str!("../../../tests/golden/gameplay_1p_s7.trace")),
    ("gameplay_2p_s9", include_str!("../../../tests/golden/gameplay_2p_s9.sim"), include_str!("../../../tests/golden/gameplay_2p_s9.trace")),
    ("gameplay_3p_s13", include_str!("../../../tests/golden/gameplay_3p_s13.sim"), include_str!("../../../tests/golden/gameplay_3p_s13.trace")),
    ("gameplay_4p_s12", include_str!("../../../tests/golden/gameplay_4p_s12.sim"), include_str!("../../../tests/golden/gameplay_4p_s12.trace")),
    ("game_over", include_str!("../../../tests/golden/game_over.sim"), include_str!("../../../tests/golden/game_over.trace")),
    ("launch_and_flip", include_str!("../../../tests/golden/launch_and_flip.sim"), include_str!("../../../tests/golden/launch_and_flip.trace")),
    ("modes_and_reset", include_str!("../../../tests/golden/modes_and_reset.sim"), include_str!("../../../tests/golden/modes_and_reset.trace")),
    ("players_2", include_str!("../../../tests/golden/players_2.sim"), include_str!("../../../tests/golden/players_2.trace")),
    ("players_3", include_str!("../../../tests/golden/players_3.sim"), include_str!("../../../tests/golden/players_3.trace")),
    ("players_4", include_str!("../../../tests/golden/players_4.sim"), include_str!("../../../tests/golden/players_4.trace")),
    ("play_pause_resume", include_str!("../../../tests/golden/play_pause_resume.sim"), include_str!("../../../tests/golden/play_pause_resume.trace")),
    ("plunger_long", include_str!("../../../tests/golden/plunger_long.sim"), include_str!("../../../tests/golden/plunger_long.trace")),
    ("plunger_short", include_str!("../../../tests/golden/plunger_short.sim"), include_str!("../../../tests/golden/plunger_short.trace")),
    ("tilt_lock", include_str!("../../../tests/golden/tilt_lock.sim"), include_str!("../../../tests/golden/tilt_lock.trace")),
];

fn sim_assets(test: &str) -> Option<SimAssets> {
    let a = pinball_assets::testing::test_assets_or_skip(test)?;
    let names = a.list();
    let files: Vec<(String, Vec<u8>)> = names.iter().map(|n| (n.clone(), a.read(n).expect("Asset lesen"))).collect();
    Some(SimAssets::from_files(files.iter().map(|(n, b)| (n.as_str(), b.as_slice()))).expect("Assets"))
}

/// Vergleicht einen Lauf mit dem Golden-Trace; liefert `None` bei Byte-Gleichheit, sonst eine Beschreibung.
fn check(name: &str, script: &str, expected: &str, assets: &SimAssets) -> Option<String> {
    let actual = match run_script(assets, script) {
        Ok(t) => t,
        Err(e) => return Some(format!("{name}: Start fehlgeschlagen: {e}")),
    };
    // Fehlersuche (nur nativ): `PB_SIM_OUT=<Ordner>` schreibt jeden Rust-Trace als `<name>.trace` dorthin.
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(dir) = std::env::var("PB_SIM_OUT") {
        let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{name}.trace")), &actual);
    }
    let exp = expected.replace("\r\n", "\n").replace('\n', "\r\n");
    if actual == exp {
        return None;
    }
    let msg = match (Trace::parse(&exp), Trace::parse(&actual)) {
        (Ok(e), Ok(a)) => match diff(&e, &a) {
            Some(d) => format!("{name}: {d}"),
            None => format!("{name}: Traces inhaltlich gleich, aber Bytes verschieden"),
        },
        (_, Err(e)) => format!("{name}: Rust-Trace nicht lesbar: {e}"),
        (Err(e), _) => format!("{name}: Golden-Trace nicht lesbar: {e}"),
    };
    Some(msg)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn all_golden_traces_are_byte_identical() {
    let assets = sim_assets("all_golden_traces_are_byte_identical");
    // wasm32: der Runner verschluckt die SKIPPED-Zeile. War `PB_ASSETS` beim Bau gesetzt, muessen die Assets
    // eingebettet sein, sonst gilt der Lauf faelschlich als gruen.
    if cfg!(target_arch = "wasm32") && option_env!("PB_ASSETS").is_some() {
        assert!(assets.is_some(), "PB_ASSETS war beim Bau gesetzt, aber keine Assets eingebettet");
    }
    let Some(assets) = assets else { return };
    assert_eq!(GOLDEN.len(), 19, "19 Golden-Szenarien");
    // Fehlersuche: `PB_GOLDEN_ONLY=<name>` prueft nur dieses Szenario (nativ; auf wasm32 gibt es keine Umgebung).
    let only = if cfg!(target_arch = "wasm32") { None } else { std::env::var("PB_GOLDEN_ONLY").ok() };
    let mut fails = Vec::new();
    for (name, script, expected) in GOLDEN {
        if only.as_deref().is_some_and(|o| o != *name) {
            continue;
        }
        if let Some(m) = check(name, script, expected, &assets) {
            fails.push(m);
        }
    }
    assert!(fails.is_empty(), "{} von {} Golden-Traces weichen ab:\n{}", fails.len(), GOLDEN.len(), fails.join("\n"));
}

/// Fehlersuche nach 1.5 (nur nativ): `PB_SIM_DEBUG=<name> PB_SIM_OUT=<Ordner>` schreibt `<name>.bits.trace` mit
/// Float-Bits je Ball (Gegenstueck: C-Runner mit `PB_SIM_BITS=1`); mit `PB_SIM_DETAIL=1` zusaetzlich jede Frame-Zeile mit CRC.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn debug_bits_trace() {
    let (Ok(name), Ok(dir)) = (std::env::var("PB_SIM_DEBUG"), std::env::var("PB_SIM_OUT")) else { return };
    let Some(assets) = sim_assets("debug_bits_trace") else { return };
    let (_, script, _) = GOLDEN.iter().find(|(n, _, _)| *n == name).expect("Szenario");
    let mut sim = crate::runner::Simulator::new(&assets).unwrap();
    sim.bits = true;
    // `PB_SIM_DETAIL=1`: wie `export_c_traces.ps1 -Detail` jede Frame-Zeile mit CRC.
    let detail = std::env::var("PB_SIM_DETAIL").is_ok();
    if detail {
        sim.exec_line("log_interval 1");
        sim.exec_line("crc_interval 1");
    }
    for line in script.lines() {
        let l = line.trim_start().to_ascii_lowercase();
        if detail && (l.starts_with("log_interval") || l.starts_with("crc_interval")) {
            continue;
        }
        sim.exec_line(line);
    }
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.bits.trace")), sim.finish()).unwrap();
}

/// I3: Mock-`MusicSink` protokolliert Start/Stopp-Reihenfolge aus den Golden-Szenarien
/// und vergleicht 1:1 mit der Aufruffolge von `midi_play_pb_theme` / `midi_music_stop` der C-Referenz.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn i3_music_sink_sequence_matches_c_in_golden_scenarios() {
    use pinball_engine::game::GameEvent;
    use pinball_platform::MusicSink;
    use std::fmt::Write as _;

    struct MockMusicSink {
        cur_frame: i32,
        log: Vec<String>,
    }

    impl MusicSink for MockMusicSink {
        fn play_theme(&mut self) {
            self.log.push(format!("F={:05} play(0)", self.cur_frame));
        }

        fn stop(&mut self) {
            self.log.push(format!("F={:05} stop", self.cur_frame));
        }
    }

    let assets = sim_assets("i3_music_sink_sequence_matches_c_in_golden_scenarios");
    if cfg!(target_arch = "wasm32") && option_env!("PB_ASSETS").is_some() {
        assert!(assets.is_some(), "PB_ASSETS war beim Bau gesetzt, aber keine Assets eingebettet");
    }
    let Some(assets) = assets else { return };

    let cases: &[(&str, bool)] = &[
        ("play_pause_resume", true),
        ("play_pause_resume", false),
        ("modes_and_reset", true),
        ("demo_seed_3", true),
    ];

    let mut actual = String::from("# VL-Referenz I3: midi_play_pb_theme / midi_music_stop\n");
    for &(name, music) in cases {
        let (_, script, _) = GOLDEN.iter().find(|(n, _, _)| *n == name).expect("Szenario");
        let mut sim = crate::runner::Simulator::new_with_music(&assets, music).expect("Sim-Start");
        let mut sink = MockMusicSink { cur_frame: 0, log: Vec::new() };
        for line in script.lines() {
            sim.exec_line_with_events(line, &mut |frame, ev| {
                sink.cur_frame = frame;
                match ev {
                    GameEvent::MusicPlay => sink.play_theme(),
                    GameEvent::MusicStop => sink.stop(),
                    _ => {}
                }
            });
        }
        let _ = writeln!(actual, "SCENARIO {name} music={}", i32::from(music));
        for entry in &sink.log {
            let _ = writeln!(actual, "{entry}");
        }
    }

    let expected_ref = "\
# VL-Referenz I3: midi_play_pb_theme / midi_music_stop
SCENARIO play_pause_resume music=1
F=00000 play(0)
F=00696 stop
F=00786 play(0)
F=01416 stop
F=01516 play(0)
SCENARIO play_pause_resume music=0
F=00696 stop
F=01416 stop
SCENARIO modes_and_reset music=1
F=00000 play(0)
F=00135 stop
F=00165 play(0)
F=00367 play(0)
SCENARIO demo_seed_3 music=1
F=00000 play(0)
F=13329 play(0)
";
    assert_eq!(actual, expected_ref, "Musik-Aufruffolge weicht von C-Referenz ab");

}

/// I3: Option „Musik“ bleibt ueber `Options` + `Storage` speicherbar und lesbar.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn i3_music_option_roundtrips_through_storage() {
    use pinball_engine::game::GameOptions;
    use pinball_engine::options::Options;
    use pinball_platform::{MemStorage, Storage as _};

    let mut storage = MemStorage::new();
    let mut opt = Options::new();
    assert!(!GameOptions::from_options(&opt).music);

    opt.set_int("Pinball", "Music", 1);
    storage.set("pinball_recomp.ini", opt.to_ini().as_bytes());
    let loaded = Options::from_ini(std::str::from_utf8(&storage.get("pinball_recomp.ini").unwrap()).unwrap());
    assert!(GameOptions::from_options(&loaded).music);

    let mut opt2 = loaded;
    opt2.set_int("Pinball", "Music", 0);
    storage.set("pinball_recomp.ini", opt2.to_ini().as_bytes());
    let loaded2 = Options::from_ini(std::str::from_utf8(&storage.get("pinball_recomp.ini").unwrap()).unwrap());
    assert!(!GameOptions::from_options(&loaded2).music);
}
