//! Headless-Simulator (Schritt H1): 1:1-Port von `sim_runner.c`.
//!
//! Liest ein `.sim`-Skript, steuert damit ein echtes [`Game`] (mit den echten Regel-Hooks aus G2–G4) und schreibt den
//! Trace im Format von `sim_runner.c` (CRLF wie der Windows-C-Build im Textmodus). Der Simulator liest keine Dateien:
//! die Assets kommen als [`SimAssets`] (Bytes), das Skript als Text.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use pinball_assets::crc::crc32;
use pinball_assets::pe::PeResources;
use pinball_engine::game::{Game, GameAssets, GameEvent, GameOptions, c_atoi};
use pinball_engine::options::Options;
use pinball_engine::table::Comp;

/// Startwert des Zufallsgenerators vor dem ersten `seed`-Befehl (`standalone_main.c`: `sim_cfg.seed = 1337`).
pub const DEFAULT_SEED: u32 = 1337;

/// Zeilenende des C-Traces (`fprintf` im Textmodus unter Windows).
const EOL: &str = "\r\n";

// Windows-Tastencodes (`parse_vk_name`).
const VK_SPACE: i32 = 0x20;
const VK_UP: i32 = 0x26;
const VK_F2: i32 = 0x71;
const VK_F3: i32 = 0x72;
const VK_OEM_PERIOD: i32 = 0xBE;
const VK_OEM_2: i32 = 0xBF;

/// `init_default_options` des Simulators: Tasten in der Reihenfolge von `g_pb_opt.keys`.
///
/// Achtung: weicht bewusst von [`GameOptions::default`] ab. Das echte Spiel belegt `keys[3] = 'X'`, `keys[4] = '.'`
/// (`options_hsdlg.c:74`), der C-Simulator dagegen `keys[3] = VK_OEM_PERIOD`, `keys[4] = 'X'` (`sim_runner.c:247`).
/// Die Golden-Traces sind mit der Simulator-Belegung erzeugt.
pub const SIM_KEYS: [i32; 6] = [b'Z' as i32, VK_OEM_2, VK_SPACE, VK_OEM_PERIOD, b'X' as i32, VK_UP];

/// Die Original-Assets, die der Simulator braucht (rohe Bytes).
pub struct SimAssets {
    /// `PINBALL.DAT`.
    pub dat: Vec<u8>,
    /// Original-`Pinball.exe` (Stringtabelle, Nachrichten-Font).
    pub exe: Vec<u8>,
    /// Dateigroessen der WAV-Dateien, Schluessel in Kleinbuchstaben.
    pub wav_sizes: BTreeMap<String, i32>,
}

impl SimAssets {
    /// Baut die Assets aus einer Liste `(Dateiname, Bytes)`; Namen werden ohne Gross-/Kleinschreibung verglichen.
    pub fn from_files<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Result<Self, String> {
        let mut dat = None;
        let mut exe = None;
        let mut wav_sizes = BTreeMap::new();
        for (name, bytes) in files {
            let lower = name.to_ascii_lowercase();
            match lower.as_str() {
                "pinball.dat" => dat = Some(bytes.to_vec()),
                "pinball.exe" => exe = Some(bytes.to_vec()),
                _ if lower.ends_with(".wav") => {
                    wav_sizes.insert(lower, i32::try_from(bytes.len()).unwrap_or(i32::MAX));
                }
                _ => {}
            }
        }
        Ok(Self {
            dat: dat.ok_or("PINBALL.DAT fehlt")?,
            exe: exe.ok_or("Pinball.exe fehlt")?,
            wav_sizes,
        })
    }

    /// `pb_init` + `pb_reset_table` + `pb_firsttime_setup` wie `sim_runner_execute` (ohne Fenster, Ton und Musik).
    pub fn build_game(&self) -> Result<Game, String> {
        self.build_game_with_music(false)
    }

    /// Wie [`Self::build_game`], aber mit waehlbarer Musik-Option (`g_pb_opt.music`).
    pub fn build_game_with_music(&self, music: bool) -> Result<Game, String> {
        let pe = PeResources::parse(&self.exe).map_err(|e| format!("Pinball.exe: {e:?}"))?;
        let strings: Vec<(i32, String)> =
            (0..400).filter_map(|id| pe.get_string(id as u32).map(|s| (id, s.to_string()))).collect();
        let use_font = pe.get_string(0x9E).map_or(0, c_atoi) != 0;
        let wav_size = |name: &str| self.wav_sizes.get(&name.to_ascii_lowercase()).copied();
        let assets = GameAssets {
            dat: &self.dat,
            wav_size: &wav_size,
            strings,
            msg_font: if use_font { pe.get_rcdata("PBMSG_FT") } else { None },
        };
        let opt = GameOptions { keys: SIM_KEYS, music, players: 1, cheat_mode: false, quick: false };
        let mut game = Game::new_with(&assets, &Options::new(), opt)?;
        game.reset_table();
        // `pb_firsttime_setup`: einmal `render_update` ohne Bildschirmausgabe.
        game.table.renderer.render_update();
        game.take_events();
        Ok(game)
    }
}

/// Zustand der letzten geschriebenen Frame-Zeile (`sim_prev_state_t`).
#[derive(Default)]
struct PrevState {
    valid: bool,
    score: i32,
    mode: i32,
    paused: bool,
    tilt: bool,
    mult: i32,
    active_balls: i32,
    player: i32,
}

/// `strtoul(s, NULL, 0)`: Dezimal, `0x`-Hex oder `0`-Oktal; bricht am ersten ungueltigen Zeichen ab.
fn c_strtoul_auto(s: &str) -> u32 {
    let s = s.trim_start();
    let (neg, s) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let (radix, digits) = if s.len() >= 2 && (s.starts_with("0x") || s.starts_with("0X")) {
        (16, &s[2..])
    } else if s.starts_with('0') {
        (8, s)
    } else {
        (10, s)
    };
    let mut v: u64 = 0;
    let mut overflow = false;
    for c in digits.chars() {
        let Some(d) = c.to_digit(radix) else { break };
        v = v * u64::from(radix) + u64::from(d);
        if v > u64::from(u32::MAX) {
            overflow = true;
        }
    }
    let v = if overflow { u32::MAX } else { v as u32 };
    if neg { v.wrapping_neg() } else { v }
}

/// `parse_vk_name`.
pub fn parse_vk_name(tok: &str) -> i32 {
    if tok.is_empty() {
        return 0;
    }
    let is = |a: &str| tok.eq_ignore_ascii_case(a);
    if is("LEFT_FLIPPER") || is("Z") {
        return b'Z' as i32;
    }
    if is("RIGHT_FLIPPER") || is("SLASH") {
        return VK_OEM_2;
    }
    if is("PLUNGER") || is("SPACE") {
        return VK_SPACE;
    }
    if is("NUDGE_LEFT") || is("X") {
        return b'X' as i32;
    }
    if is("NUDGE_RIGHT") || is("PERIOD") {
        return VK_OEM_PERIOD;
    }
    if is("NUDGE_UP") || is("UP") {
        return VK_UP;
    }
    if is("F2") {
        return VK_F2;
    }
    if is("F3") {
        return VK_F3;
    }
    let b = tok.as_bytes();
    if b[0] == b'0' && b.len() > 1 && (b[1] == b'x' || b[1] == b'X') {
        // `strtoul(tok, NULL, 16)`: Basis 16 mit `0x`-Praefix = automatische Basis
        return c_strtoul_auto(tok) as i32;
    }
    if b[0].is_ascii_digit() {
        return c_atoi(tok);
    }
    if b.len() == 1 {
        return i32::from(b[0].to_ascii_uppercase());
    }
    0
}

/// `%.Nf` einer `float`-Variable (in C als `double` uebergeben).
fn ff(v: f32, prec: usize) -> String {
    format!("{:.prec$}", f64::from(v))
}

/// `compute_vscreen_crc`: CRC32 ueber `Height * Stride` Bytes des virtuellen Bildschirms.
pub fn vscreen_crc(game: &Game) -> u32 {
    let vs = game.vscreen();
    if vs.pixels.is_empty() || vs.width <= 0 || vs.height == 0 || vs.stride <= 0 {
        return 0;
    }
    let total = (vs.height.unsigned_abs() as usize * vs.stride as usize).min(vs.pixels.len());
    crc32(&vs.pixels[..total])
}

/// Der Simulator: ein Spiel, das ein Skript abarbeitet und den Trace schreibt.
pub struct Simulator {
    pub game: Game,
    out: String,
    frame: i32,
    log_interval: i32,
    crc_interval: i32,
    prev: PrevState,
    /// Debug wie `PB_SIM_BITS=1` im C-Runner: haengt je Ball die Float-Bits an (nicht im Golden-Format).
    pub bits: bool,
}

impl Simulator {
    /// `sim_runner_install_redirects(DEFAULT_SEED)` + Start bis zur `INIT`-Zeile.
    ///
    /// Der Startwert ist fest [`DEFAULT_SEED`] (wie `standalone_main.c` ohne `--sim-seed`, so sind alle Golden-Traces
    /// erzeugt); er stimmt mit dem Startwert des Tisch-Zufallsgenerators ueberein. Andere Werte setzt das Skript mit
    /// `seed` (setzt auch den Zaehler zurueck).
    pub fn new(assets: &SimAssets) -> Result<Self, String> {
        Self::new_with_music(assets, false)
    }

    /// Wie [`Self::new`], aber mit waehlbarer Musik-Option (`g_pb_opt.music`).
    pub fn new_with_music(assets: &SimAssets, music: bool) -> Result<Self, String> {
        let mut game = assets.build_game_with_music(music)?;
        let mut out = String::new();
        out.push_str("# pinball_recomp deterministic sim trace");
        out.push_str(EOL);
        let vs = game.vscreen();
        let _ = write!(out, "INIT seed={DEFAULT_SEED} vscreen={}x{} table_ok=1{EOL}", vs.width, vs.height.abs());
        game.take_events();
        Ok(Self { game, out, frame: 0, log_interval: 20, crc_interval: 100, prev: PrevState::default(), bits: false })
    }

    /// `log_frame_state`.
    fn log_frame_state(&mut self, force_full: bool, include_crc: bool) {
        let t = &self.game.table;
        let s = &self.game.state;
        let score = t.cur_score;
        let score_e9 = t.cur_score_e9;
        let mult = t.score_multiplier;
        let tilt = t.tilt_lock_flag;
        let pcount = t.player_count;
        let pcur = t.current_player;
        let active_balls = t
            .ball_list
            .iter()
            .filter(|id| matches!(&t.comps[id.0], Comp::Ball(b) if b.base.active_flag))
            .count() as i32;
        let mode = s.game_mode;
        let paused = s.demo_flag;

        let p = &self.prev;
        let changed = !p.valid
            || p.score != score
            || p.mode != mode
            || p.paused != paused
            || p.tilt != tilt
            || p.mult != mult
            || p.active_balls != active_balls
            || p.player != pcur;
        if !force_full && !changed && !include_crc {
            return;
        }
        self.prev = PrevState { valid: true, score, mode, paused, tilt, mult, active_balls, player: pcur };

        let out = &mut self.out;
        let _ = write!(
            out,
            "F={:05} t={}({:08X}) ticks={} mode={} pause={} score={} e9={} mult={} tilt={} nudge={} timers={} rng={}",
            self.frame,
            ff(t.time_now, 4),
            t.time_now.to_bits(),
            t.time_ticks,
            mode,
            i32::from(paused),
            score,
            score_e9,
            mult,
            i32::from(tilt),
            ff(s.nudge_count, 3),
            t.timers.active_count(),
            t.rng.calls(),
        );
        if pcount > 1 {
            let _ = write!(out, " pl={pcur}/{pcount} ps=");
            for i in 0..pcount.min(4) {
                let v = if i == pcur { t.cur_score } else { t.players[i as usize].score };
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{v}");
            }
        }
        for (i, id) in t.ball_list.iter().enumerate() {
            let Comp::Ball(bc) = &t.comps[id.0] else { continue };
            let b = &bc.ball;
            let col_id: i32 = if b.collision_flag {
                b.collision_owner
                    .map_or(-2, |o| t.comps[o.0].base().group_index.map_or(-1, |g| g as i32))
            } else {
                -1
            };
            let _ = write!(
                out,
                " | B{i} a={} pos=({},{},{}) dir=({},{},{}) spd={} col={col_id} fld={}",
                u32::from(bc.base.active_flag),
                ff(b.position.x, 5),
                ff(b.position.y, 5),
                ff(b.position.z, 5),
                ff(b.direction.x, 5),
                ff(b.direction.y, 5),
                ff(b.direction.z, 5),
                ff(b.speed, 5),
                b.field_flag,
            );
            if self.bits {
                let _ = write!(
                    out,
                    " bits={:08X},{:08X},{:08X},{:08X},{:08X}",
                    b.position.x.to_bits(),
                    b.position.y.to_bits(),
                    b.direction.x.to_bits(),
                    b.direction.y.to_bits(),
                    b.speed.to_bits()
                );
            }
        }
        if include_crc {
            let _ = write!(out, " | vscreen_crc={:08X}", vscreen_crc(&self.game));
        }
        out.push_str(EOL);
    }

    fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push_str(EOL);
    }

    /// Anzahl der bisher gerechneten Frames.
    pub fn frame(&self) -> i32 {
        self.frame
    }

    /// Fuehrt eine Skriptzeile aus (Kommentare ab `#` werden ignoriert).
    pub fn exec_line(&mut self, raw: &str) {
        self.exec_line_with_events(raw, &mut |_, _| {});
    }

    /// Wie [`Self::exec_line`], meldet aber jedes [`GameEvent`] samt zugehoerigem Frame an `on_event`.
    pub fn exec_line_with_events(&mut self, raw: &str, on_event: &mut dyn FnMut(i32, GameEvent)) {
        let code = raw.split('#').next().unwrap_or("");
        let mut toks = code.split_ascii_whitespace();
        let Some(cmd) = toks.next() else { return };
        let a1 = toks.next();
        let a2 = toks.next();
        let is = |c: &str| cmd.eq_ignore_ascii_case(c);
        if is("seed") && a1.is_some() {
            let seed = c_strtoul_auto(a1.unwrap_or(""));
            self.game.table.rng.reseed(seed);
            self.line(&format!("CMD seed {seed}"));
        } else if is("log_interval") && a1.is_some() {
            self.log_interval = c_atoi(a1.unwrap_or("")).max(1);
        } else if is("crc_interval") && a1.is_some() {
            self.crc_interval = c_atoi(a1.unwrap_or("")).max(1);
        } else if is("players") && a1.is_some() {
            let n = c_atoi(a1.unwrap_or("")).clamp(1, 4);
            self.game.set_player_count(n);
            self.line(&format!("CMD players {n}"));
            self.log_frame_state(true, false);
        } else if is("start") {
            self.game.replay_level(false);
            self.line("CMD start");
            self.log_frame_state(true, true);
        } else if is("reset") {
            self.game.reset_table();
            self.line("CMD reset");
            self.log_frame_state(true, true);
        } else if is("demo") {
            self.game.toggle_demo();
            self.line("CMD demo");
            self.log_frame_state(true, true);
        } else if is("pause") {
            self.game.pause_continue();
            self.line("CMD pause");
            self.log_frame_state(true, false);
        } else if is("mode") && a1.is_some() {
            let m = c_atoi(a1.unwrap_or(""));
            self.game.mode_change(m);
            self.line(&format!("CMD mode {}", m as u32));
            self.log_frame_state(true, false);
        } else if (is("keydown") || is("keyup")) && a1.is_some() {
            let tok = a1.unwrap_or("");
            let vk = parse_vk_name(tok);
            let down = is("keydown");
            if down {
                self.game.keydown_vk(vk);
            } else {
                self.game.keyup_vk(vk);
            }
            self.line(&format!("CMD {} {tok}(0x{vk:X})", if down { "keydown" } else { "keyup" }));
            self.log_frame_state(true, false);
        } else if is("step") && a1.is_some() {
            let count = c_atoi(a1.unwrap_or(""));
            let mut dt_ms = a2.map_or(16, c_atoi);
            if dt_ms < 1 {
                dt_ms = 16;
            }
            for _ in 0..count {
                self.game.frame(dt_ms);
                let frame_before_inc = self.frame;
                for ev in self.game.take_events() {
                    on_event(frame_before_inc, ev);
                }
                self.frame += 1;
                let (f, li, ci) = (self.frame, self.log_interval, self.crc_interval);
                self.log_frame_state(f % li == 0, f % ci == 0);
            }
        } else if is("checkpoint") {
            self.line(&format!("CHECKPOINT {}", a1.unwrap_or("")));
            self.log_frame_state(true, true);
        }
        // unbekannte Befehle: C meldet sie auf stderr und macht weiter.
        let f = self.frame;
        for ev in self.game.take_events() {
            on_event(f, ev);
        }
    }

    /// `FINAL` + `SHUTDOWN`; liefert den kompletten Trace.
    pub fn finish(mut self) -> String {
        self.line("FINAL");
        self.log_frame_state(true, true);
        let (frames, calls) = (self.frame, self.game.table.rng.calls());
        self.line(&format!("SHUTDOWN frames={frames} rand_calls={calls}"));
        self.out
    }
}

/// Fuehrt ein komplettes `.sim`-Skript aus und liefert den Trace (wie `sim_runner_execute`).
pub fn run_script(assets: &SimAssets, script: &str) -> Result<String, String> {
    let mut sim = Simulator::new(assets)?;
    for line in script.lines() {
        sim.exec_line(line);
    }
    Ok(sim.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vk_names_match_sim_runner() {
        assert_eq!(parse_vk_name("LEFT_FLIPPER"), 0x5A);
        assert_eq!(parse_vk_name("slash"), 0xBF);
        assert_eq!(parse_vk_name("PLUNGER"), 0x20);
        assert_eq!(parse_vk_name("NUDGE_LEFT"), 0x58);
        assert_eq!(parse_vk_name("NUDGE_RIGHT"), 0xBE);
        assert_eq!(parse_vk_name("NUDGE_UP"), 0x26);
        assert_eq!(parse_vk_name("F2"), 0x71);
        assert_eq!(parse_vk_name("0x41"), 0x41);
        assert_eq!(parse_vk_name("66"), 66);
        assert_eq!(parse_vk_name("q"), 0x51);
        assert_eq!(parse_vk_name("bogus"), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn strtoul_auto_base() {
        assert_eq!(c_strtoul_auto("1337"), 1337);
        assert_eq!(c_strtoul_auto("0x10"), 16);
        assert_eq!(c_strtoul_auto("010"), 8);
        assert_eq!(c_strtoul_auto("12abc"), 12);
        assert_eq!(c_strtoul_auto("99999999999"), u32::MAX);
    }

    /// Jede Groesse aus `sim_prev_state_t` loest fuer sich allein eine Frame-Zeile aus (in den Golden-Szenarien
    /// faellt der Spielerwechsel immer mit einem Ballverlust zusammen und waere sonst ungetestet).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_tracked_field_alone_triggers_a_frame_line() {
        let Some(a) = pinball_assets::testing::test_assets_or_skip("each_tracked_field_alone_triggers_a_frame_line") else {
            return;
        };
        use pinball_platform::AssetSource;
        let files: Vec<(String, Vec<u8>)> = a.list().into_iter().map(|n| (n.clone(), a.read(&n).unwrap())).collect();
        let assets = SimAssets::from_files(files.iter().map(|(n, b)| (n.as_str(), b.as_slice()))).unwrap();
        let mut sim = Simulator::new(&assets).unwrap();
        sim.exec_line("players 2");
        sim.exec_line("start");
        let lines = |s: &Simulator| s.out.lines().count();
        type Change = (&'static str, fn(&mut Simulator));
        let changes: [Change; 6] = [
            ("player", |s| s.game.table.current_player = 1),
            ("score", |s| s.game.table.cur_score += 1),
            ("mode", |s| s.game.state.game_mode = 2),
            ("pause", |s| s.game.state.demo_flag = !s.game.state.demo_flag),
            ("tilt", |s| s.game.table.tilt_lock_flag = !s.game.table.tilt_lock_flag),
            ("mult", |s| s.game.table.score_multiplier += 1),
        ];
        for (name, change) in changes {
            let n = lines(&sim);
            sim.log_frame_state(false, false);
            assert_eq!(lines(&sim), n, "{name}: ohne Aenderung keine Zeile");
            change(&mut sim);
            sim.log_frame_state(false, false);
            assert_eq!(lines(&sim), n + 1, "{name}: Aenderung muss eine Zeile ausloesen");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn float_format_like_printf() {
        assert_eq!(ff(0.0, 4), "0.0000");
        assert_eq!(ff(-0.8, 5), "-0.80000");
        assert_eq!(ff(-2.0, 3), "-2.000");
    }
}
