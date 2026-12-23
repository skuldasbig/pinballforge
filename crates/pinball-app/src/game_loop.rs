//! Spielschleife mit festem Zeitschritt und lebender `Game`-Sitzung (Schritt J4).
//!
//! - [`FixedTimestep`] entkoppelt die Simulationsrate (`16 ms` = 62,5 Hz) von der Bildwiederholrate
//!   (30 / 60 / 144 Hz) und begrenzt grosse Spruenge gegen Spiral-of-Death (`MAX_FRAME_DELTA_US`).
//! - [`GameSession`] kapselt [`Game`], laedt alle Sound-Handles aus der `Loader`-Liste in den
//!   [`SoundMixer`], rendert `vscreen` **mit Bällen** (`render_paint_balls` → `blit_to_rgba` →
//!   `render_unpaint_balls`) und behandelt Fokusverlust (`release_all` + Pause).

use crate::input_map::default_vks_from_pe;
use pinball_assets::dat::DatFile;
use pinball_assets::pe::PeResources;
use pinball_engine::game::{Game, GameAssets, GameEvent, c_atoi};
use pinball_engine::gfx::palette::blit_to_rgba;
use pinball_engine::highscore::HighScoreTable;
use pinball_engine::loader::Loader;
use pinball_engine::options::Options;
use pinball_engine::sound::{SoundMixer, WaveHandle};
use pinball_engine::{Action, InputState};
use pinball_platform::{AssetSource, MusicSink};
use std::collections::BTreeMap;

/// Aufforderung der Engine zur Namenseingabe in die Bestenliste (`GameEvent::HighScoreEntry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighScorePrompt {
    pub score: i32,
    pub position: i32,
    pub default_name: String,
}

/// Fester Simulationsschritt in Millisekunden (wie in allen Golden-Traces: `step N 16`).
pub const STEP_MS: i32 = 16;
/// Fester Simulationsschritt in Mikrosekunden (`16 ms` = 62,5 Schritte/s).
pub const STEP_US: u64 = 16_000;
/// Maximal verarbeitetes Frame-Delta gegen Spiral-of-Death (`100 ms`, analog `FRAME_MAX_MS`).
pub const MAX_FRAME_DELTA_US: u64 = 100_000;

/// Fester Zeitschritt-Akkumulator (unabhaengig von der Display-Bildwiederholrate).
#[derive(Debug, Clone)]
pub struct FixedTimestep {
    step_us: u64,
    max_delta_us: u64,
    accum_us: u64,
    last_us: Option<u64>,
}

impl Default for FixedTimestep {
    fn default() -> Self {
        Self::new()
    }
}

impl FixedTimestep {
    pub fn new() -> Self {
        Self::with_params(STEP_US, MAX_FRAME_DELTA_US)
    }

    pub fn with_params(step_us: u64, max_delta_us: u64) -> Self {
        Self {
            step_us: step_us.max(1),
            max_delta_us: max_delta_us.max(step_us.max(1)),
            accum_us: 0,
            last_us: None,
        }
    }

    /// Setzt Zeitbasis und Restakkumulator zurueck (z. B. bei Pause oder Fokusverlust).
    pub fn reset(&mut self) {
        self.accum_us = 0;
        self.last_us = None;
    }

    /// Rueckt die Uhr auf `now_us` vor und liefert die Anzahl auszufuehrender 16-ms-Schritte.
    pub fn advance(&mut self, now_us: u64) -> u32 {
        let Some(prev) = self.last_us else {
            self.last_us = Some(now_us);
            return 0;
        };
        let raw_dt = now_us.saturating_sub(prev);
        let clamped = raw_dt.min(self.max_delta_us);
        self.last_us = Some(now_us);
        self.accum_us += clamped;
        let steps = (self.accum_us / self.step_us) as u32;
        self.accum_us %= self.step_us;
        steps
    }

    pub fn remainder_us(&self) -> u64 {
        self.accum_us
    }
}

/// Liest alle WAV-Dateinamen aus der 1-basierten `Loader::sound_list` einer `PINBALL.DAT`.
pub fn dat_sound_filenames(dat: &DatFile) -> Vec<Option<String>> {
    let loader = Loader::from_dat(dat);
    let mut names = vec![None; loader.sound_list.len()];
    for (idx, entry) in loader.sound_list.iter().enumerate().skip(1) {
        if entry.group_index <= 0 {
            continue;
        }
        if let Some(raw) = dat.field(entry.group_index as usize, 9) {
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            if let Ok(s) = std::str::from_utf8(&raw[..end])
                && !s.is_empty()
            {
                names[idx] = Some(s.to_string());
            }
        }
    }
    names
}

/// Laufende Space-Cadet-Spielsitzung inkl. Sound-Zuordnung, RGBA-Puffer und Zeitschritt.
pub struct GameSession {
    message: Option<(String, String)>,
    data_bytes: usize,
    pub game: Game,
    default_vks: [i32; 6],
    sound_handles: Vec<WaveHandle>,
    loaded_sound_count: usize,
    rgba_buf: Vec<u8>,
    width: usize,
    height: usize,
    last_crc: u32,
    timestep: FixedTimestep,
}

impl GameSession {
    /// Baut ein vollstaendiges [`Game`] aus einer validierten [`AssetSource`] (wie `SimAssets::build_game`)
    /// und laedt alle referenzierten Spiel-Sounds in `mixer`.
    pub fn from_assets(
        assets: &dyn AssetSource,
        options: &Options,
        mixer: &mut SoundMixer,
        start_demo: bool,
    ) -> Result<Self, String> {
        let dat_bytes = assets
            .read("PINBALL.DAT")
            .map_err(|e| format!("PINBALL.DAT fehlt: {e}"))?;
        let exe_bytes = assets
            .read("Pinball.exe")
            .map_err(|e| format!("Pinball.exe fehlt: {e}"))?;

        let dat = DatFile::parse(&dat_bytes).map_err(|e| format!("PINBALL.DAT ungueltig: {e}"))?;
        let pe = PeResources::parse(&exe_bytes).map_err(|e| format!("Pinball.exe ungueltig: {e:?}"))?;
        let default_vks = default_vks_from_pe(&pe);

        let strings: Vec<(i32, String)> = (0..400)
            .filter_map(|id| pe.get_string(id as u32).map(|s| (id, s.to_string())))
            .collect();
        let use_font = pe.get_string(0x9E).map_or(0, c_atoi) != 0;

        let mut wav_sizes = BTreeMap::new();
        for name in assets.list() {
            if name.to_ascii_lowercase().ends_with(".wav")
                && let Ok(bytes) = assets.read(&name)
            {
                wav_sizes.insert(name.to_ascii_lowercase(), bytes.len() as i32);
            }
        }
        let wav_size = |name: &str| wav_sizes.get(&name.to_ascii_lowercase()).copied();

        let game_assets = GameAssets {
            dat: &dat_bytes,
            wav_size: &wav_size,
            strings,
            msg_font: if use_font { pe.get_rcdata("PBMSG_FT") } else { None },
        };

        let mut game = Game::new(&game_assets, options)?;
        game.reset_table();
        game.table.renderer.render_update();
        let _ = game.take_events();
        if start_demo {
            game.toggle_demo();
        } else {
            game.replay_level(false);
        }

        // Alle Sounds der Loader-Liste (1-basiert) in den Software-Mixer laden
        let sound_names = dat_sound_filenames(&dat);
        let mut sound_handles = vec![0u32; sound_names.len()];
        let mut loaded_sound_count = 0usize;
        for (idx, maybe_name) in sound_names.iter().enumerate().skip(1) {
            if let Some(name) = maybe_name
                && let Ok(wav_bytes) = assets.read(name)
            {
                let h = mixer.load_wave(&wav_bytes);
                if h != 0 {
                    sound_handles[idx] = h;
                    loaded_sound_count += 1;
                }
            }
        }

        let vs = game.vscreen();
        let width = vs.width.max(0) as usize;
        let height = vs.height.unsigned_abs() as usize;
        let rgba_buf = vec![0u8; width * height * 4];

        let data_bytes = assets.list().iter().filter_map(|n| assets.read(n).ok()).map(|d| d.len()).sum();

        let mut session = Self {
            message: None,
            data_bytes,
            game,
            default_vks,
            sound_handles,
            loaded_sound_count,
            rgba_buf,
            width,
            height,
            last_crc: 0,
            timestep: FixedTimestep::new(),
        };
        session.render_rgba();
        Ok(session)
    }

    pub fn default_vks(&self) -> [i32; 6] {
        self.default_vks
    }

    pub fn set_keys(&mut self, vks: [i32; 6]) {
        self.game.state.opt.keys = vks;
    }

    pub fn player_count(&self) -> i32 {
        self.game.state.opt.players
    }

    pub fn set_player_count(&mut self, players: i32) {
        self.game.set_player_count(players);
    }

    pub fn high_scores(&self) -> &HighScoreTable {
        &self.game.state.high_scores
    }

    pub fn submit_high_score(&mut self, score: i32, name: &str, position: i32, options: &mut Options) -> i32 {
        let place = self.game.submit_high_score(score, name, position);
        self.game.write_high_scores(options);
        place
    }

    pub fn clear_high_scores(&mut self, options: &mut Options) {
        self.game.state.high_scores.clear();
        for (i, e) in self.game.state.high_scores.entries.iter().enumerate() {
            self.game.table.control.high_scores[i] = e.score;
        }
        self.game.write_high_scores(options);
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba_buf
    }

    pub fn last_crc(&self) -> u32 {
        self.last_crc
    }

    pub fn loaded_sound_count(&self) -> usize {
        self.loaded_sound_count
    }

    pub fn is_paused(&self) -> bool {
        self.game.state.single_step
    }

    pub fn is_demo(&self) -> bool {
        self.game.state.demo_flag
    }

    pub fn score(&self) -> i32 {
        self.game.table.cur_score
    }

    pub fn set_music_option(&mut self, enabled: bool) {
        self.game.state.opt.music = enabled;
    }

    pub fn reset_timestep(&mut self) {
        self.timestep.reset();
    }

    /// Holt die offene Meldung (Titel, Text) des Spiels ab.
    pub fn take_message(&mut self) -> Option<(String, String)> {
        self.message.take()
    }

    /// Gibt alle von dieser Sitzung geladenen Wave-Handles wieder frei.
    pub fn free_sounds(&mut self, mixer: &mut SoundMixer) {
        for h in self.sound_handles.drain(..) {
            if h != 0 {
                mixer.free_sound(h);
            }
        }
        self.loaded_sound_count = 0;
    }

    /// Uebertraegt Flankenwechsel aus `prev -> curr` an [`Game::keydown`] / [`Game::keyup`].
    pub fn apply_input(&mut self, prev: InputState, curr: InputState) {
        for action in Action::ALL {
            let was = prev.is_down(action);
            let now = curr.is_down(action);
            if now && !was {
                self.game.keydown(action);
            } else if !now && was {
                self.game.keyup(action);
            }
        }
    }

    /// Reicht getippte Zeichen (A-Z, 0-9, Leertaste) an den Tisch weiter, damit die Cheat-Codes ankommen.
    /// Belegte Spieltasten kommen schon ueber [`Self::apply_input`] an und werden hier ausgelassen.
    pub fn type_key(&mut self, vk: i32) {
        let typed = vk == 0x20 || (0x30..=0x39).contains(&vk) || (0x41..=0x5A).contains(&vk);
        if typed && !self.game.state.opt.keys.contains(&vk) {
            self.game.keydown_vk(vk);
        }
    }

    /// Behandelt Fokusverlust: laesst alle gedrueckten Aktionen los (`input.release_all()`),
    /// meldet `loose_focus`, pausiert das laufende Spiel und setzt den Zeitschritt zurueck.
    pub fn on_focus_lost(&mut self, input: &mut InputState) {
        for action in Action::ALL {
            if input.is_down(action) {
                self.game.keyup(action);
            }
        }
        input.release_all();
        self.game.loose_focus();
        if !self.game.state.single_step {
            self.game.pause_continue();
        }
        self.timestep.reset();
    }

    /// Fuehrt alle faelligen 16-ms-Simulationsschritte bis `now_us` aus (pausiert: 0 Schritte).
    /// Gibt die Anzahl gerechneter Schritte zurueck.
    pub fn step_to(&mut self, now_us: u64) -> u32 {
        if self.game.state.single_step {
            self.timestep.reset();
            return 0;
        }
        let steps = self.timestep.advance(now_us);
        for _ in 0..steps {
            self.game.frame(STEP_MS);
        }
        steps
    }

    /// Leitet alle angesammelten [`GameEvent`]s an `SoundMixer` und `MusicSink` weiter
    /// und liefert eventuelle Highscore-Namenseingaben zurueck.
    pub fn drain_events(
        &mut self,
        mixer: &mut SoundMixer,
        music: &mut dyn MusicSink,
        now_ms: u32,
    ) -> Vec<HighScorePrompt> {
        let mut prompts = Vec::new();
        for ev in self.game.take_events() {
            match ev {
                GameEvent::Sound(idx) if idx > 0 => {
                    if let Some(&handle) = self.sound_handles.get(idx as usize)
                        && handle != 0
                    {
                        mixer.play_sound(handle, 0, 7, 5, 0, now_ms);
                    }
                }
                GameEvent::MusicPlay => music.play_theme(),
                GameEvent::MusicStop => music.stop(),
                // Cheat `H` oeffnet denselben Namensdialog wie das Spielende.
                GameEvent::HighScoreEntry {
                    score,
                    position,
                    name,
                }
                | GameEvent::CheatHighScoreEntry {
                    score,
                    position,
                    name,
                } => {
                    prompts.push(HighScorePrompt {
                        score,
                        position,
                        default_name: name,
                    });
                }
                // Cheat `M`: Die Engine hat keinen Speicherzaehler wie das Original, gezeigt wird die Datenmenge.
                GameEvent::MessageBox { caption, .. } => {
                    self.message = Some((caption, format!("{} Bytes Spieldaten geladen", self.data_bytes)));
                }
                _ => {}
            }
        }
        prompts
    }

    /// Malt Bälle auf `vscreen`, konvertiert nach RGBA und stellt den Hintergrund wieder her
    /// (ohne CRC-Berechnung fuer maximale Bildrate im normalen Betrieb).
    pub fn render_rgba_fast(&mut self) {
        let palette = *self.game.palette();
        self.game.table.renderer.render_paint_balls();
        let vs = &self.game.table.renderer.vscreen;
        blit_to_rgba(vs, &palette, &mut self.rgba_buf);
        self.game.table.renderer.render_unpaint_balls();
    }

    /// Wie [`Self::render_rgba_fast`], berechnet aber zusaetzlich die `vscreen`-CRC32 (fuer Tests/Diagnose).
    pub fn render_rgba(&mut self) -> u32 {
        let palette = *self.game.palette();
        self.game.table.renderer.render_paint_balls();
        let vs = &self.game.table.renderer.vscreen;
        blit_to_rgba(vs, &palette, &mut self.rgba_buf);
        let crc = pinball_assets::crc::crc32(&vs.pixels);
        self.game.table.renderer.render_unpaint_balls();
        self.last_crc = crc;
        crc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulate_steps_at_hz(hz: u64, seconds: u64) -> u32 {
        let mut ts = FixedTimestep::new();
        let total_frames = hz * seconds;
        let mut steps = 0u32;
        ts.advance(0);
        for f in 1..=total_frames {
            // Exakte ganzzahlige Zeitstempel in Mikrosekunden (rundungsfrei ueber `seconds`)
            let t_us = (f * 1_000_000 + hz / 2) / hz;
            steps += ts.advance(t_us);
        }
        steps
    }

    #[test]
    fn fixed_timestep_produces_identical_step_count_at_30_60_and_144_hz() {
        // 1 Sekunde = 1 000 000 us / 16 000 us = 62 Schritte (+ 8 000 us Rest)
        let s30_1 = simulate_steps_at_hz(30, 1);
        let s60_1 = simulate_steps_at_hz(60, 1);
        let s144_1 = simulate_steps_at_hz(144, 1);
        assert_eq!(s30_1, 62);
        assert_eq!(s60_1, 62);
        assert_eq!(s144_1, 62);

        // 10 Sekunden = 10 000 000 us / 16 000 us = exakt 625 Schritte (62,5 Hz)
        let s30_10 = simulate_steps_at_hz(30, 10);
        let s60_10 = simulate_steps_at_hz(60, 10);
        let s144_10 = simulate_steps_at_hz(144, 10);
        assert_eq!(s30_10, 625);
        assert_eq!(s60_10, 625);
        assert_eq!(s144_10, 625);
    }

    #[test]
    fn fixed_timestep_clamps_spiral_of_death_and_resets_cleanly() {
        let mut ts = FixedTimestep::new();
        assert_eq!(ts.advance(1_000), 0);

        // 5-Sekunden-Haenger wird auf MAX_FRAME_DELTA_US (100 ms -> max. 6 Schritte) geklemmt
        let steps = ts.advance(5_001_000);
        assert_eq!(steps, (MAX_FRAME_DELTA_US / STEP_US) as u32);
        assert_eq!(steps, 6);
        assert_eq!(ts.remainder_us(), MAX_FRAME_DELTA_US % STEP_US);

        // Reset loescht Zeitbasis und Rest; erster Tick danach zaehlt 0 Schritte
        ts.reset();
        assert_eq!(ts.remainder_us(), 0);
        assert_eq!(ts.advance(9_000_000), 0);
        assert_eq!(ts.advance(9_032_000), 2);
    }

    /// Tippt `text` wie die App: belegte Tasten ueber die Aktionen, der Rest ueber `type_key`.
    #[cfg(not(target_arch = "wasm32"))]
    fn type_text(session: &mut GameSession, text: &str) {
        for c in text.bytes() {
            let vk = i32::from(c.to_ascii_uppercase());
            session.type_key(vk);
            let keys = session.game.state.opt.keys;
            if let Some(slot) = keys.iter().position(|&k| k == vk) {
                let action = crate::input_map::KEY_ACTIONS[slot];
                let mut down = InputState::default();
                down.set(action, true);
                session.apply_input(InputState::default(), down);
                session.apply_input(down, InputState::default());
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn vl_typed_cheat_codes_reach_the_table() {
        let Ok(dir) = std::env::var("PB_ASSETS") else {
            println!("SKIPPED (keine Assets): vl_typed_cheat_codes_reach_the_table");
            return;
        };
        let loaded = crate::native_assets::load_assets_from_dir(std::path::Path::new(&dir))
            .expect("PB_ASSETS laden");
        let mut mixer = SoundMixer::new();
        mixer.init(8);
        mixer.activate();
        let mut session = GameSession::from_assets(&loaded.assets, &Options::new(), &mut mixer, false)
            .expect("GameSession starten");
        session.game.replay_level(false);
        for i in 0..300u64 {
            session.step_to(i * STEP_US);
        }
        assert_eq!(session.game.table.cheats_used, 0);

        type_text(&mut session, "bmax");
        assert_eq!(session.game.table.control.tilt_flag, 1, "bmax: Endlos-Kugeln");
        assert_eq!(session.game.table.cheats_used, 1);

        type_text(&mut session, "hidden test");
        assert_eq!(session.game.table.control.cheat_mode, 1);

        let balls = session.game.table.ball_list.len();
        type_text(&mut session, "bbb");
        assert!(session.game.table.ball_list.len() > balls, "B: weitere Kugeln");
        for i in 300..900u64 {
            session.step_to(i * STEP_US);
            session.render_rgba_fast();
        }
        for _ in 0..40 {
            type_text(&mut session, "b");
        }
        assert!(session.game.table.ball_list.len() <= 20, "Renderer-Grenze");
        session.render_rgba_fast();

        let mut music = pinball_platform::NullMusicSink::new();
        let _ = session.drain_events(&mut mixer, &mut music, 0);
        type_text(&mut session, "h");
        let prompts = session.drain_events(&mut mixer, &mut music, 0);
        assert_eq!((prompts[0].score, prompts[0].position), (1_000_000_000, 1), "H: Highscore-Dialog");
        type_text(&mut session, "m");
        let _ = session.drain_events(&mut mixer, &mut music, 0);
        let (caption, text) = session.take_message().expect("M: Meldung");
        assert_eq!(caption, "Mem:");
        assert!(!text.starts_with("0 "), "{text}");

        session.game.replay_level(false);
        for i in 900..1200u64 {
            session.step_to(i * STEP_US);
        }
        session.render_rgba_fast();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn vl_focus_loss_releases_all_inputs_and_pauses_game() {
        let Ok(dir) = std::env::var("PB_ASSETS") else {
            println!("SKIPPED (keine Assets): vl_focus_loss_releases_all_inputs_and_pauses_game");
            return;
        };
        let loaded = crate::native_assets::load_assets_from_dir(std::path::Path::new(&dir))
            .expect("PB_ASSETS laden");
        let mut mixer = SoundMixer::new();
        mixer.init(8);
        mixer.activate();
        let mut session = GameSession::from_assets(&loaded.assets, &Options::new(), &mut mixer, false)
            .expect("GameSession starten");
        assert!(!session.is_paused());
        assert_eq!(
            session.loaded_sound_count(),
            41,
            "alle 41 vorhandenen Tisch-Sounds aus Loader::sound_list (48 Eintraege) geladen"
        );

        // Eingaben druecken und ein paar Frames laufen lassen
        let mut input = InputState::default();
        let prev = input;
        input.set(Action::FlipperLeft, true);
        input.set(Action::Plunger, true);
        session.apply_input(prev, input);
        assert_eq!(session.step_to(0), 0);
        assert_eq!(session.step_to(64_000), 4);

        // Fokusverlust: alle Tasten loslassen + Spiel pausieren + keine weiteren Schritte
        session.on_focus_lost(&mut input);
        assert!(!input.is_down(Action::FlipperLeft));
        assert!(!input.is_down(Action::Plunger));
        assert!(session.is_paused());
        assert_eq!(session.step_to(200_000), 0);
        assert_eq!(session.step_to(264_000), 0, "pausiertes Spiel darf keine Schritte rechnen");

        // Zweiter Fokusverlust waehrend Pause darf nicht wieder entpausieren!
        session.on_focus_lost(&mut input);
        assert!(session.is_paused());

        // Ball-Rendering-Check: Demo starten und 150 Frames laufen lassen -> Ball ist im Bild
        // (CRC mit Ball != CRC ohne Ball, und nach render_rgba ist vscreen wieder ohne Ball).
        session.game.pause_continue();
        assert!(!session.is_paused());
        session.game.toggle_demo();
        let crc_start = session.render_rgba();
        for i in 1..=150u64 {
            session.step_to(264_000 + i * STEP_US);
        }
        let crc_without_balls = pinball_assets::crc::crc32(&session.game.vscreen().pixels);
        let crc_later = session.render_rgba();
        let crc_after_unpaint = pinball_assets::crc::crc32(&session.game.vscreen().pixels);
        assert_ne!(crc_start, crc_later, "Spielbild muss sich in der Demo veraendern");
        assert_ne!(crc_later, crc_without_balls, "render_rgba muss die Kugel einzeichnen");
        assert_eq!(crc_after_unpaint, crc_without_balls, "render_unpaint_balls muss vscreen wiederherstellen");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "K2 Performance-Messung: ausdruecklich im Release-Build (--release -- --ignored --nocapture k2_)"]
    fn k2_release_frame_performance() {
        use pinball_platform::NullMusicSink;
        use std::time::Instant;

        let Ok(dir) = std::env::var("PB_ASSETS") else {
            println!("SKIPPED (keine Assets): k2_release_frame_performance");
            return;
        };
        let loaded = crate::native_assets::load_assets_from_dir(std::path::Path::new(&dir))
            .expect("PB_ASSETS laden");
        let mut mixer = SoundMixer::new();
        mixer.init(8);
        mixer.activate();
        mixer.enable(0, 7, true);
        let mut music = NullMusicSink::new();
        let mut session = GameSession::from_assets(&loaded.assets, &Options::new(), &mut mixer, true)
            .expect("GameSession starten");
        session.game.table.rng.reseed(3);

        let frames: usize = std::env::var("PB_PERF_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(10_000);
        // Warmup (Ball aus Plunger starten lassen)
        let mut mix_buf = vec![0i16; 176];
        for i in 0..200u32 {
            session.game.frame(STEP_MS);
            let _ = session.drain_events(&mut mixer, &mut music, i * STEP_MS as u32);
            mixer.idle();
            let _ = mixer.take_events();
            mixer.mix_i16(&mut mix_buf);
            session.render_rgba_fast();
        }

        let mut sim_us = Vec::with_capacity(frames);
        let mut audio_us = Vec::with_capacity(frames);
        let mut render_us = Vec::with_capacity(frames);
        let mut total_us = Vec::with_capacity(frames);

        for i in 0..frames {
            let t0 = Instant::now();
            session.game.frame(STEP_MS);
            let t1 = Instant::now();
            let _ = session.drain_events(&mut mixer, &mut music, ((i + 200) as u32) * STEP_MS as u32);
            mixer.idle();
            let _ = mixer.take_events();
            mixer.mix_i16(&mut mix_buf);
            let t2 = Instant::now();
            session.render_rgba_fast();
            let t3 = Instant::now();

            sim_us.push((t1 - t0).as_nanos() as f64 / 1_000.0);
            audio_us.push((t2 - t1).as_nanos() as f64 / 1_000.0);
            render_us.push((t3 - t2).as_nanos() as f64 / 1_000.0);
            total_us.push((t3 - t0).as_nanos() as f64 / 1_000.0);
        }

        let stats = |v: &mut [f64]| -> (f64, f64, f64, f64) {
            v.sort_by(|a, b| a.total_cmp(b));
            let avg = v.iter().sum::<f64>() / v.len() as f64;
            let p95 = v[(v.len() * 95 / 100).min(v.len() - 1)];
            let p99 = v[(v.len() * 99 / 100).min(v.len() - 1)];
            let max = *v.last().unwrap_or(&0.0);
            (avg, p95, p99, max)
        };

        let (s_avg, s_p95, s_p99, s_max) = stats(&mut sim_us);
        let (a_avg, a_p95, a_p99, a_max) = stats(&mut audio_us);
        let (r_avg, r_p95, r_p99, r_max) = stats(&mut render_us);
        let (t_avg, t_p95, t_p99, t_max) = stats(&mut total_us);

        println!("K2 ({frames} Frames, Demo Seed 3, Release={}):", !cfg!(debug_assertions));
        println!("  Sim-Schritt : avg={s_avg:.1} us, p95={s_p95:.1} us, p99={s_p99:.1} us, max={s_max:.1} us");
        println!("  Audio-Mix   : avg={a_avg:.1} us, p95={a_p95:.1} us, p99={a_p99:.1} us, max={a_max:.1} us");
        println!("  Render+Blit : avg={r_avg:.1} us, p95={r_p95:.1} us, p99={r_p99:.1} us, max={r_max:.1} us");
        println!("  Gesamt-Frame: avg={t_avg:.1} us ({:.3} ms), p95={t_p95:.1} us, p99={t_p99:.1} us, max={t_max:.1} us", t_avg / 1_000.0);
        println!("  End-Score   : {}", session.score());

        assert!(session.score() > 0, "Demo muss waehrend des Benchmarks Punkte erzielen");
        if !cfg!(debug_assertions) {
            assert!(s_avg < 1_000.0, "Simulationsschritt {s_avg:.1} us >= 1 ms");
            assert!(t_avg < 4_000.0, "Gesamt-Frame {t_avg:.1} us >= 4 ms");
            assert!(t_p99 < 4_000.0, "Gesamt-Frame p99 {t_p99:.1} us >= 4 ms");
        }
    }
}
