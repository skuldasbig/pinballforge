use crate::controller::ControllerHost;
use crate::game_loop::{GameSession, HighScorePrompt};
use crate::input_map::{
    FALLBACK_DEFAULT_VKS, KEY_LABELS, KeyBindings, egui_key_to_vk, vk_display_name,
};
use eframe::egui;
use pinball_engine::framebuffer::{Framebuffer, TABLE_HEIGHT, TABLE_WIDTH};
use pinball_engine::game::GameEvent;
use pinball_engine::highscore::{
    EMPTY_SCORE, HighScoreTable, MAX_NAME_LEN, score_string_format,
};
use pinball_engine::options::Options;
use pinball_engine::sound::{MAX_CHANNELS, SoundMixer, WaveHandle};
use pinball_engine::{Action, InputState};
use pinball_platform::{
    AssetSource, AudioSink, Clock, MIXER_SAMPLE_RATE, MemAssets, MemStorage, MusicSink,
    NullMusicSink, Storage,
};

/// Schluesselname fuer gespeicherte Optionen und Highscores (kompatibel zur C-Referenz).
pub const CONFIG_STORAGE_KEY: &str = "pinball_recomp.ini";

/// Standard-Sektionsname fuer Highscores, wenn noch keine `Pinball.exe`-Strings geladen sind.
const FALLBACK_HIGHSCORE_SECTION: &str = "SpaceCadet";

/// Offizielle Archivseite fuer das Original-Asset-Paket (wird nie automatisch heruntergeladen).
pub const ARCHIVE_ORG_PAGE_URL: &str = "https://archive.org/details/3-d-pinball-for-windows.-7z";

/// Auswahl markanter Original-Sounds (Fallback fuer Tests ohne komplette `GameSession`).
pub const TEST_SOUND_NAMES: &[&str] = &[
    "SOUND1.WAV",
    "SOUND12.WAV",
    "SOUND16.WAV",
    "SOUND26.WAV",
    "SOUND49.WAV",
];

/// Hinweisdaten fuer die egui-Fehlermeldung, wenn Original-Assets fehlen oder unvollstaendig sind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingAssetsInfo {
    pub primary_reason: String,
    pub searched_dirs: Vec<(String, String)>,
}

/// Ergebnis eines asynchronen Web-Archiv-Uploads / IndexedDB-Ladevorgangs.
pub enum UploadOutcome {
    Loaded {
        assets: MemAssets,
        source: String,
        file_count: usize,
    },
    Error(String),
}

/// Plattform-Bruecke fuer den Browser-Upload (Dateidialog, Drag&Drop, asynchrones Entpacken + IndexedDB, Reset).
pub trait WebAssetBridge {
    /// Oeffnet den nativen Browser-Dateidialog (`<input type="file">`).
    fn trigger_file_picker(&mut self);
    /// Uebernimmt eine per Drag & Drop abgelegte Datei zum nicht-blockierenden Entpacken + Speichern.
    fn submit_dropped_file(&mut self, file: std::sync::Arc<dyn egui::DroppedFile + Send + Sync>);
    /// Loescht alle zwischengespeicherten Assets aus IndexedDB („Assets zuruecksetzen“).
    fn clear_cache(&mut self);
    /// Meldet den Dateinamen eines per Dateidialog gestarteten Uploads.
    fn poll_started_name(&mut self) -> Option<String>;
    /// Liefert ein fertiges Upload-/Validierungs-Ergebnis.
    fn poll_outcome(&mut self) -> Option<UploadOutcome>;
}

/// Berechnet die Zielgroesse fuer den Spielfeld-Ausschnitt (`table_w × table_h`,
/// i. d. R. `600 × 416`), sodass das exakte Seitenverhaeltnis erhalten bleibt (Schritt J8).
///
/// Bei `integer_only == true` wird auf ganzzahlige Faktoren (`1×, 2×, 3×, ...`) abgerundet,
/// solange mindestens `1×` in den verfuegbaren Platz passt; ist der Platz kleiner als `1×`,
/// wird proportional herunterskaliert, damit nichts abgeschnitten wird.
pub fn fit_table_size(
    avail: egui::Vec2,
    table_w: f32,
    table_h: f32,
    integer_only: bool,
) -> egui::Vec2 {
    let aw = avail.x.max(1.0);
    let ah = avail.y.max(1.0);
    let tw = table_w.max(1.0);
    let th = table_h.max(1.0);
    let raw_scale = (aw / tw).min(ah / th);
    let scale = if integer_only && raw_scale >= 1.0 {
        raw_scale.floor()
    } else {
        raw_scale
    };
    egui::vec2(tw * scale, th * scale)
}

#[cfg(target_arch = "wasm32")]
fn apply_web_fullscreen(enable: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    if enable {
        if let Some(el) = doc.document_element() {
            let _ = el.request_fullscreen();
        }
    } else if doc.fullscreen_element().is_some() {
        doc.exit_fullscreen();
    }
}

/// Liefert die SoundFont, sobald sie geladen ist (im Web asynchron).
pub type SoundFontSource = Box<dyn FnMut() -> Option<Vec<u8>>>;

pub struct PinballApp {
    clock: Box<dyn Clock>,
    audio: Box<dyn AudioSink>,
    music: Box<dyn MusicSink>,
    storage: Box<dyn Storage>,
    options: Options,
    mixer: SoundMixer,
    mix_buf: Vec<i16>,
    out_buf: Vec<i16>,
    last_sfx: i16,
    soundfont_source: Option<SoundFontSource>,
    fallback_sound: WaveHandle,
    sound_enabled: bool,
    music_enabled: bool,
    player_count: i32,
    fullscreen: bool,
    applied_fullscreen: bool,
    integer_scaling: bool,
    paused_fallback: bool,
    start_in_demo: bool,
    key_bindings: KeyBindings,
    controller: ControllerHost,
    fallback_high_scores: HighScoreTable,
    session: Option<GameSession>,
    asset_source_label: Option<String>,
    missing_assets: Option<MissingAssetsInfo>,
    web_bridge: Option<Box<dyn WebAssetBridge>>,
    upload_busy: Option<String>,
    upload_error: Option<String>,
    // J7 Dialog-Zustaende
    show_keymap_dialog: bool,
    capture_key_slot: Option<usize>,
    keymap_warning: Option<String>,
    show_highscores_dialog: bool,
    confirm_clear_highscores: bool,
    pending_highscore: Option<(HighScorePrompt, String)>,
    show_info_dialog: bool,
    message_box: Option<(String, String)>,
    // Darstellung & Eingabe
    fb: Framebuffer,
    texture: Option<egui::TextureHandle>,
    frame_dirty: bool,
    frame: u32,
    input: InputState,
    prev_input: InputState,
    was_focused: bool,
    last_us: u64,
    fps: f32,
}

fn log_music_error(err: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("Musik: {err}");
    #[cfg(target_arch = "wasm32")]
    web_sys::console::warn_1(&format!("Musik: {err}").into());
}

/// Erzeugt eine kurze synthetische 11 025-Hz-Mono-WAV (440 Hz + 660 Hz mit sanftem Ausklang),
/// damit der Audio-Pfad auch ohne Original-Assets pruefbar bleibt (0 Bytes Originaldaten).
fn synthesize_chime_wav() -> Vec<u8> {
    let sample_rate = MIXER_SAMPLE_RATE;
    let num_samples = (sample_rate / 4) as usize; // 250 ms
    let data_bytes = (num_samples * 2) as u32;
    let riff_size = 36 + data_bytes;

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    let tau = std::f64::consts::TAU;
    for i in 0..num_samples {
        let t = i as f64 / f64::from(sample_rate);
        let env = (1.0 - i as f64 / num_samples as f64).powi(2);
        let wave = 0.6 * (tau * 440.0 * t).sin() + 0.4 * (tau * 660.0 * t).sin();
        let sample = (wave * env * 18_000.0).round().clamp(-32_768.0, 32_767.0) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

impl PinballApp {
    pub fn new(clock: Box<dyn Clock>, audio: Box<dyn AudioSink>) -> Self {
        Self::with_platform(
            clock,
            audio,
            Box::new(NullMusicSink::new()),
            Box::new(MemStorage::new()),
        )
    }

    pub fn with_music(
        clock: Box<dyn Clock>,
        audio: Box<dyn AudioSink>,
        music: Box<dyn MusicSink>,
    ) -> Self {
        Self::with_platform(clock, audio, music, Box::new(MemStorage::new()))
    }

    pub fn with_platform(
        clock: Box<dyn Clock>,
        mut audio: Box<dyn AudioSink>,
        music: Box<dyn MusicSink>,
        storage: Box<dyn Storage>,
    ) -> Self {
        let options = storage
            .get(CONFIG_STORAGE_KEY)
            .map(|bytes| Options::from_ini(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        let sound_enabled = options.get_int("Pinball", "Sounds", 1) != 0;
        let music_enabled = options.get_int("Pinball", "Music", 0) != 0;
        let player_count = options.get_int("Pinball", "Players", 1).clamp(1, 4);
        #[cfg(not(target_arch = "wasm32"))]
        let fullscreen = options.get_int("Pinball", "FullScreen", 0) != 0;
        #[cfg(target_arch = "wasm32")]
        let fullscreen = false;
        let integer_scaling = options.get_int("Pinball", "IntegerScaling", 0) != 0;
        let key_bindings = KeyBindings::from_options(FALLBACK_DEFAULT_VKS, &options);
        let mut fallback_high_scores = HighScoreTable::new();
        fallback_high_scores.read_from_options(&options, FALLBACK_HIGHSCORE_SECTION);

        let mut mixer = SoundMixer::new();
        mixer.init(MAX_CHANNELS as i32);
        mixer.activate();
        mixer.enable(0, 7, sound_enabled);
        audio.set_enabled(sound_enabled || music_enabled);
        let fallback_sound = mixer.load_wave(&synthesize_chime_wav());
        let applied_fullscreen = fullscreen;

        Self {
            clock,
            audio,
            music,
            storage,
            options,
            mixer,
            mix_buf: Vec::with_capacity(1_024),
            out_buf: Vec::with_capacity(2_048),
            last_sfx: 0,
            soundfont_source: None,
            fallback_sound,
            sound_enabled,
            music_enabled,
            player_count,
            fullscreen,
            applied_fullscreen,
            integer_scaling,
            paused_fallback: false,
            start_in_demo: false,
            key_bindings,
            controller: ControllerHost::new(),
            fallback_high_scores,
            session: None,
            asset_source_label: None,
            missing_assets: None,
            web_bridge: None,
            upload_busy: None,
            upload_error: None,
            show_keymap_dialog: false,
            capture_key_slot: None,
            keymap_warning: None,
            show_highscores_dialog: false,
            confirm_clear_highscores: false,
            pending_highscore: None,
            show_info_dialog: false,
            message_box: None,
            fb: Framebuffer::new(TABLE_WIDTH, TABLE_HEIGHT),
            texture: None,
            frame_dirty: true,
            frame: 0,
            input: InputState::default(),
            prev_input: InputState::default(),
            was_focused: false,
            last_us: 0,
            fps: 0.0,
        }
    }

    /// Legt fest, ob eine neu geladene `GameSession` direkt im Demo-Modus startet (`-demo` / `?demo=1`).
    pub fn set_start_in_demo(&mut self, demo: bool) {
        self.start_in_demo = demo;
    }

    fn save_options(&mut self) {
        self.storage
            .set(CONFIG_STORAGE_KEY, self.options.to_ini().as_bytes());
    }

    fn drain_session_events(&mut self) {
        let now_ms = self.clock.now_ms();
        let prompts = if let Some(ref mut session) = self.session {
            session.drain_events(&mut self.mixer, self.music.as_mut(), now_ms)
        } else {
            Vec::new()
        };
        if let Some(message) = self.session.as_mut().and_then(GameSession::take_message) {
            self.message_box = Some(message);
        }
        if let Some(prompt) = prompts.into_iter().next() {
            self.open_highscore_entry(prompt);
        }
    }

    // ---- Spielaktionen (J7) ----

    pub fn new_game(&mut self) {
        self.audio.resume_on_user_gesture();
        self.paused_fallback = false;
        if let Some(ref mut s) = self.session {
            s.set_player_count(self.player_count);
            s.game.replay_level(false);
            s.reset_timestep();
            self.frame_dirty = true;
        }
        self.drain_session_events();
    }

    pub fn toggle_pause(&mut self) {
        self.audio.resume_on_user_gesture();
        if let Some(ref mut s) = self.session {
            s.game.pause_continue();
            s.reset_timestep();
            self.frame_dirty = true;
        } else {
            self.paused_fallback = !self.paused_fallback;
        }
        self.drain_session_events();
    }

    pub fn is_paused(&self) -> bool {
        self.session
            .as_ref()
            .map_or(self.paused_fallback, GameSession::is_paused)
    }

    pub fn toggle_demo(&mut self) {
        self.audio.resume_on_user_gesture();
        if let Some(ref mut s) = self.session {
            s.game.toggle_demo();
            s.reset_timestep();
            self.frame_dirty = true;
        }
        self.drain_session_events();
    }

    pub fn is_demo(&self) -> bool {
        self.session.as_ref().is_some_and(GameSession::is_demo)
    }

    // ---- Optionen (J5/J7/J8) ----

    /// Schaltet Sound ein oder aus (synchron fuer Mixer, Ausgabe-Sink und `Storage`).
    pub fn set_sound_enabled(&mut self, enabled: bool) {
        self.sound_enabled = enabled;
        self.mixer.enable(0, 7, enabled);
        self.audio.set_enabled(enabled || self.music_enabled);
        if !enabled {
            self.audio.clear();
        }
        self.options
            .set_int("Pinball", "Sounds", i32::from(enabled));
        self.save_options();
    }

    pub fn is_sound_enabled(&self) -> bool {
        self.sound_enabled
    }

    /// Schaltet die Musik-Option ein oder aus (`options_hsdlg.c:146-150`, speichert in `Storage`).
    pub fn set_music_enabled(&mut self, enabled: bool) {
        self.music_enabled = enabled;
        if let Some(ref mut session) = self.session {
            session.set_music_option(enabled);
        }
        self.audio.set_enabled(self.sound_enabled || enabled);
        if enabled {
            self.audio.resume_on_user_gesture();
            self.music.play_theme();
        } else {
            self.music.stop();
            self.audio.clear();
        }
        self.options
            .set_int("Pinball", "Music", i32::from(enabled));
        self.save_options();
    }

    pub fn is_music_enabled(&self) -> bool {
        self.music_enabled
    }

    pub fn player_count(&self) -> i32 {
        self.player_count
    }

    /// Aendert die Spieleranzahl (`1..=4`), aktualisiert die Sitzung und speichert in `Storage`.
    pub fn set_player_count(&mut self, players: i32) {
        let clamped = players.clamp(1, 4);
        self.player_count = clamped;
        if let Some(ref mut session) = self.session {
            session.set_player_count(clamped);
        }
        self.options.set_int("Pinball", "Players", clamped);
        self.save_options();
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }

    pub fn set_fullscreen(&mut self, enabled: bool) {
        self.fullscreen = enabled;
        self.options
            .set_int("Pinball", "FullScreen", i32::from(enabled));
        self.save_options();
    }

    pub fn toggle_fullscreen(&mut self) {
        self.set_fullscreen(!self.fullscreen);
    }

    pub fn is_integer_scaling(&self) -> bool {
        self.integer_scaling
    }

    pub fn set_integer_scaling(&mut self, enabled: bool) {
        self.integer_scaling = enabled;
        self.options
            .set_int("Pinball", "IntegerScaling", i32::from(enabled));
        self.save_options();
    }

    pub fn key_bindings(&self) -> &KeyBindings {
        &self.key_bindings
    }

    /// Belegt einen Tastenslot (`0..6`) neu, verhindert Doppelbelegung und speichert in `Storage`.
    pub fn rebind_key(&mut self, slot: usize, vk: i32) -> Result<(), usize> {
        self.key_bindings.set_key(slot, vk)?;
        self.key_bindings.save_to_options(&mut self.options);
        if let Some(ref mut session) = self.session {
            session.set_keys(*self.key_bindings.vks());
        }
        self.save_options();
        Ok(())
    }

    /// Stellt die Standard-Tastenbelegung aus `Pinball.exe` wieder her und speichert in `Storage`.
    pub fn reset_key_bindings(&mut self) {
        self.key_bindings.reset_defaults();
        self.key_bindings.save_to_options(&mut self.options);
        if let Some(ref mut session) = self.session {
            session.set_keys(*self.key_bindings.vks());
        }
        self.save_options();
    }

    // ---- Highscores (J7) ----

    pub fn high_scores(&self) -> &HighScoreTable {
        self.session
            .as_ref()
            .map_or(&self.fallback_high_scores, GameSession::high_scores)
    }

    /// Oeffnet den Namenseingabe-Dialog fuer einen neuen Highscore.
    pub fn open_highscore_entry(&mut self, prompt: HighScorePrompt) {
        let initial = prompt.default_name.clone();
        self.pending_highscore = Some((prompt, initial));
    }

    pub fn has_pending_highscore(&self) -> bool {
        self.pending_highscore.is_some()
    }

    /// Bestaetigt den offenen Highscore-Dialog, aktualisiert [`HighScoreTable`] + `Storage`
    /// und oeffnet anschliessend die Bestenliste.
    pub fn commit_highscore_entry(&mut self, name: &str) -> Option<i32> {
        let (prompt, _) = self.pending_highscore.take()?;
        let trimmed = name.trim();
        let final_name = if trimmed.is_empty() {
            prompt.default_name.as_str()
        } else {
            trimmed
        };
        let place = if let Some(ref mut session) = self.session {
            let p = session.submit_high_score(
                prompt.score,
                final_name,
                prompt.position,
                &mut self.options,
            );
            self.fallback_high_scores = session.high_scores().clone();
            p
        } else {
            let pos = if prompt.position >= 0 {
                prompt.position
            } else {
                self.fallback_high_scores.get_score_position(prompt.score)
            };
            let p = self
                .fallback_high_scores
                .place_new_score_into(prompt.score, final_name, pos);
            self.fallback_high_scores
                .write_to_options(&mut self.options, FALLBACK_HIGHSCORE_SECTION);
            p
        };
        self.save_options();
        self.show_highscores_dialog = true;
        Some(place)
    }

    /// Leert die Bestenliste dauerhaft in [`HighScoreTable`] und `Storage`.
    pub fn clear_high_scores(&mut self) {
        if let Some(ref mut session) = self.session {
            session.clear_high_scores(&mut self.options);
            self.fallback_high_scores = session.high_scores().clone();
        } else {
            self.fallback_high_scores.clear();
            self.fallback_high_scores
                .write_to_options(&mut self.options, FALLBACK_HIGHSCORE_SECTION);
        }
        self.confirm_clear_highscores = false;
        self.save_options();
    }

    pub fn has_open_modal(&self) -> bool {
        self.show_keymap_dialog
            || self.show_highscores_dialog
            || self.pending_highscore.is_some()
            || self.show_info_dialog
            || self.message_box.is_some()
    }

    pub fn controller_names(&self) -> Vec<&str> {
        self.controller.connected_names()
    }

    /// Leitet Musik-Ereignisse aus `Game::take_events()` an den [`MusicSink`] weiter.
    pub fn dispatch_music_events(&mut self, events: &[GameEvent]) {
        for ev in events {
            match ev {
                GameEvent::MusicPlay => self.music.play_theme(),
                GameEvent::MusicStop => self.music.stop(),
                _ => {}
            }
        }
    }

    /// Spielt den synthetischen Testton ueber den `SoundMixer` ab (wenn keine `GameSession` laeuft).
    pub fn play_test_sound(&mut self, _index: Option<usize>) {
        self.audio.resume_on_user_gesture();
        if !self.sound_enabled || self.fallback_sound == 0 {
            return;
        }
        let now_ms = self.clock.now_ms();
        self.mixer
            .play_sound(self.fallback_sound, 0, 7, 5, 0, now_ms);
        self.pump_audio();
    }

    /// Mischt genau so viele 11 025-Hz-Samples nach, wie der Audio-Sink benoetigt.
    pub fn pump_audio(&mut self) {
        self.mixer.idle();
        let _ = self.mixer.take_events();
        let need = self.audio.samples_needed() / 2;
        if need == 0 {
            return;
        }
        self.mix_buf.resize(need, 0);
        self.mixer.mix_i16(&mut self.mix_buf);
        if !self.sound_enabled {
            self.mix_buf.fill(0);
        }
        // Effekte (11 025 Hz) linear auf die doppelte Ausgaberate bringen, dann die Musik addieren.
        self.out_buf.clear();
        for &s in &self.mix_buf {
            let mid = ((i32::from(self.last_sfx) + i32::from(s)) / 2) as i16;
            self.out_buf.extend_from_slice(&[mid, s]);
            self.last_sfx = s;
        }
        if self.music_enabled {
            self.music.mix_into(&mut self.out_buf);
        }
        let _ = self.audio.push_samples(&self.out_buf);
    }

    /// Hinterlegt die Quelle der SoundFont; sie wird abgefragt, bis sie Daten liefert.
    pub fn set_soundfont_source(&mut self, source: SoundFontSource) {
        self.soundfont_source = Some(source);
    }

    fn poll_soundfont(&mut self) {
        let Some(data) = self.soundfont_source.as_mut().and_then(|f| f()) else {
            return;
        };
        self.soundfont_source = None;
        if let Err(err) = self.music.load_soundfont(&data) {
            log_music_error(&err);
        }
    }

    /// Hinterlegt die Web-Upload-/IndexedDB-Bruecke (nur im Browser genutzt).
    pub fn set_web_bridge(&mut self, bridge: Box<dyn WebAssetBridge>) {
        self.web_bridge = Some(bridge);
    }

    /// Setzt die kurze Herkunftsanzeige fuer geladene Assets (z. B. `IndexedDB (67)`).
    pub fn set_asset_source_label(&mut self, label: impl Into<String>) {
        self.asset_source_label = Some(label.into());
    }

    /// Loescht laufende Spielsitzung und IndexedDB-Cache und zeigt wieder den Upload-Dialog.
    pub fn reset_web_assets(&mut self) {
        if let Some(mut s) = self.session.take() {
            s.free_sounds(&mut self.mixer);
        }
        self.texture = None;
        self.frame_dirty = true;
        self.asset_source_label = None;
        self.upload_busy = None;
        self.upload_error = None;
        self.music.stop();
        if let Some(ref mut bridge) = self.web_bridge {
            bridge.clear_cache();
        }
    }

    /// Verarbeitet eingehende Web-Upload-Ergebnisse (und gestartete Dateiauswahlen).
    pub fn poll_web_bridge(&mut self) {
        let Some(mut bridge) = self.web_bridge.take() else {
            return;
        };
        if let Some(name) = bridge.poll_started_name() {
            self.upload_busy = Some(name);
            self.upload_error = None;
        }
        let outcome = bridge.poll_outcome();
        self.web_bridge = Some(bridge);

        if let Some(outcome) = outcome {
            self.upload_busy = None;
            match outcome {
                UploadOutcome::Loaded {
                    assets,
                    source,
                    file_count,
                } => {
                    if self.load_assets(&assets) {
                        self.asset_source_label = Some(format!("{source} ({file_count})"));
                        self.upload_error = None;
                    } else {
                        self.upload_error = Some(
                            "Spiel konnte aus den entpackten Assets nicht gestartet werden."
                                .to_string(),
                        );
                    }
                }
                UploadOutcome::Error(msg) => {
                    self.upload_error = Some(msg);
                }
            }
        }
    }

    /// Startet eine vollstaendige [`GameSession`] aus einer validierten [`AssetSource`].
    pub fn load_assets(&mut self, assets: &dyn AssetSource) -> bool {
        if let Some(mut old) = self.session.take() {
            old.free_sounds(&mut self.mixer);
        }
        match GameSession::from_assets(assets, &self.options, &mut self.mixer, self.start_in_demo) {
            Ok(mut session) => {
                // Standardtasten aus der Original-Pinball.exe mit gespeicherten Optionen zusammenfuehren
                let defaults = session.default_vks();
                self.key_bindings = KeyBindings::from_options(defaults, &self.options);
                session.set_keys(*self.key_bindings.vks());
                session.set_player_count(self.player_count);
                session.set_music_option(self.music_enabled);
                self.fallback_high_scores = session.high_scores().clone();
                self.session = Some(session);
                let midi = assets.read("PINBALL.MID").ok();
                if let Err(err) = self.music.load_song(midi.as_deref()) {
                    log_music_error(&err);
                }
                if self.music_enabled && !self.is_paused() {
                    self.music.play_theme();
                }
                self.drain_session_events();
                self.texture = None;
                self.frame_dirty = true;
                self.missing_assets = None;
                self.upload_error = None;
                true
            }
            Err(err) => {
                self.upload_error = Some(err);
                false
            }
        }
    }

    /// Hinterlegt eine strukturierte Fehlermeldung fuer fehlende/unvollstaendige Assets.
    pub fn set_missing_assets(&mut self, info: MissingAssetsInfo) {
        self.missing_assets = Some(info);
    }

    pub fn missing_assets(&self) -> Option<&MissingAssetsInfo> {
        self.missing_assets.as_ref()
    }

    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    /// Tastatur (J5) + Controller (`gilrs`, J6) → Aktionen + Vollbild-Kurztasten + Fokusverlust.
    fn poll_inputs(&mut self, ctx: &egui::Context) {
        self.prev_input = self.input;
        let pad_input = self.controller.poll();

        let (focused, had_gesture, toggle_fs_hotkey, esc_pressed) = ctx.input(|i| {
            let gesture = i.pointer.any_pressed() || !i.keys_down.is_empty();
            let f4 = i.key_pressed(egui::Key::F4);
            let alt_enter = i.modifiers.alt && i.key_pressed(egui::Key::Enter);
            let esc = i.key_pressed(egui::Key::Escape);
            (i.focused, gesture, f4 || alt_enter, esc)
        });
        let pad_active = Action::ALL.iter().any(|&a| pad_input.is_down(a));
        if (had_gesture || pad_active) && !self.audio.is_running() {
            self.audio.resume_on_user_gesture();
        }

        if !focused {
            if self.was_focused {
                self.controller.release_all();
                if let Some(ref mut session) = self.session {
                    session.on_focus_lost(&mut self.input);
                    self.frame_dirty = true;
                } else {
                    self.input.release_all();
                }
                self.drain_session_events();
            } else {
                self.input.release_all();
            }
            self.was_focused = false;
            return;
        }
        self.was_focused = true;

        // Globale Kurztasten (ausser waehrend einer Tastenaufnahme)
        if self.capture_key_slot.is_none() && toggle_fs_hotkey {
            self.toggle_fullscreen();
        }
        if esc_pressed && self.capture_key_slot.is_none() {
            if self.show_keymap_dialog {
                self.show_keymap_dialog = false;
                self.keymap_warning = None;
            } else if self.show_highscores_dialog {
                self.show_highscores_dialog = false;
                self.confirm_clear_highscores = false;
            } else if self.message_box.is_some() {
                self.message_box = None;
            } else if self.show_info_dialog {
                self.show_info_dialog = false;
            } else if self.fullscreen {
                self.set_fullscreen(false);
            }
        }

        // Waehrend ein modaler Dialog offen ist, gehen Spieltasten nicht an den Tisch.
        if self.has_open_modal() {
            self.input.release_all();
            if let Some(ref mut session) = self.session {
                session.apply_input(self.prev_input, self.input);
            }
            return;
        }

        // Getippte Zeichen fuer die Cheat-Codes, vor den Spieltasten ("1max" muss in Reihenfolge ankommen).
        if let Some(ref mut session) = self.session {
            ctx.input(|i| {
                for ev in &i.events {
                    if let egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } = ev
                        && !modifiers.alt
                        && !modifiers.command
                        && let Some(vk) = egui_key_to_vk(*key)
                    {
                        session.type_key(vk);
                    }
                }
            });
        }

        let mut kb_input = InputState::default();
        ctx.input(|i| self.key_bindings.poll_egui_input(i, &mut kb_input));

        self.input.release_all();
        for act in Action::ALL {
            if kb_input.is_down(act) || pad_input.is_down(act) {
                self.input.set(act, true);
            }
        }

        // Rising-Edge fuer Pause / Neu auch ohne Session sauber behandeln
        let pause_edge =
            self.input.is_down(Action::Pause) && !self.prev_input.is_down(Action::Pause);
        let new_edge =
            self.input.is_down(Action::NewGame) && !self.prev_input.is_down(Action::NewGame);

        if let Some(ref mut session) = self.session {
            session.apply_input(self.prev_input, self.input);
            if pause_edge || new_edge {
                session.reset_timestep();
                self.frame_dirty = true;
            }
        } else if pause_edge {
            self.paused_fallback = !self.paused_fallback;
        }
    }

    fn sync_fullscreen(&mut self, ctx: &egui::Context) {
        if self.fullscreen == self.applied_fullscreen {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            apply_web_fullscreen(self.fullscreen);
        }
        self.applied_fullscreen = self.fullscreen;
    }

    fn show_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, show_web_upload: bool) {
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
        let is_paused = self.is_paused();
        let is_demo = self.is_demo();
        let has_session = self.session.is_some();

        egui::Panel::top("menu_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("Spiel", |ui| {
                    if ui
                        .add_enabled(has_session, egui::Button::new("Neues Spiel (F2)"))
                        .clicked()
                    {
                        self.new_game();
                        ui.close();
                    }
                    let pause_lbl = if is_paused {
                        "Weiter (F3)"
                    } else {
                        "Pause (F3)"
                    };
                    if ui.button(pause_lbl).clicked() {
                        self.toggle_pause();
                        ui.close();
                    }
                    let mut demo = is_demo;
                    if ui
                        .add_enabled(has_session, egui::Checkbox::new(&mut demo, "Demo"))
                        .changed()
                    {
                        self.toggle_demo();
                        ui.close();
                    }
                    if has_session && self.web_bridge.is_some() {
                        ui.separator();
                        if ui.button("Assets zurücksetzen").clicked() {
                            self.reset_web_assets();
                            ui.close();
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        ui.separator();
                        if ui.button("Beenden").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Optionen", |ui| {
                    let mut sound = self.sound_enabled;
                    if ui.checkbox(&mut sound, "Ton").changed() {
                        self.audio.resume_on_user_gesture();
                        self.set_sound_enabled(sound);
                    }
                    let mut music = self.music_enabled;
                    if ui.checkbox(&mut music, "Musik").changed() {
                        self.set_music_enabled(music);
                    }
                    ui.separator();
                    ui.menu_button(format!("Spieleranzahl ({})", self.player_count), |ui| {
                        for n in 1..=4 {
                            let label = if n == 1 {
                                "1 Spieler".to_string()
                            } else {
                                format!("{n} Spieler")
                            };
                            if ui.selectable_label(self.player_count == n, label).clicked() {
                                self.set_player_count(n);
                                ui.close();
                            }
                        }
                    });
                    if ui.button("Tastenbelegung …").clicked() {
                        self.show_keymap_dialog = true;
                        self.capture_key_slot = None;
                        self.keymap_warning = None;
                        ui.close();
                    }
                    ui.separator();
                    let mut fs = self.fullscreen;
                    if ui.checkbox(&mut fs, "Vollbild (F4)").changed() {
                        self.set_fullscreen(fs);
                    }
                    let mut int_scale = self.integer_scaling;
                    if ui
                        .checkbox(&mut int_scale, "Ganzzahlige Skalierung")
                        .changed()
                    {
                        self.set_integer_scaling(int_scale);
                    }
                });

                ui.menu_button("Highscores", |ui| {
                    if ui.button("Bestenliste anzeigen …").clicked() {
                        self.show_highscores_dialog = true;
                        self.confirm_clear_highscores = false;
                        ui.close();
                    }
                    if ui.button("Bestenliste leeren").clicked() {
                        self.show_highscores_dialog = true;
                        self.confirm_clear_highscores = true;
                        ui.close();
                    }
                });

                ui.menu_button("Info", |ui| {
                    if ui.button("Über 3D Pinball …").clicked() {
                        self.show_info_dialog = true;
                        ui.close();
                    }
                });

                // Rechte Statusleiste (kompakt, ohne CRC-Kosten)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{:.0} fps", self.fps));
                    ui.separator();
                    let mode = if has_session {
                        if is_demo {
                            "Demo".to_string()
                        } else if is_paused {
                            "Pause".to_string()
                        } else {
                            format!("{}P", self.player_count)
                        }
                    } else if show_web_upload {
                        "Upload nötig".to_string()
                    } else if self.missing_assets.is_some() {
                        "Assets fehlen".to_string()
                    } else {
                        "Testbild".to_string()
                    };
                    ui.label(mode);
                    let pads = self.controller.connected_count();
                    if pads > 0 {
                        ui.separator();
                        ui.label(format!("Pad: {pads}"));
                    }
                    if !has_session && ui.button("Sound-Test").clicked() {
                        self.play_test_sound(None);
                    }
                });
            });
        });
    }

    fn show_dialogs(&mut self, ctx: &egui::Context) {
        // 1. Tastenbelegung (J5 + J7)
        if self.show_keymap_dialog {
            if let Some(slot) = self.capture_key_slot {
                let pressed_key = ctx.input(|i| {
                    i.events.iter().find_map(|ev| match ev {
                        egui::Event::Key {
                            key, pressed: true, ..
                        } => Some(*key),
                        _ => None,
                    })
                });
                if let Some(key) = pressed_key {
                    if key == egui::Key::Escape {
                        self.capture_key_slot = None;
                        self.keymap_warning = None;
                    } else if let Some(vk) = egui_key_to_vk(key) {
                        match self.rebind_key(slot, vk) {
                            Ok(()) => {
                                self.capture_key_slot = None;
                                self.keymap_warning = None;
                            }
                            Err(other) => {
                                self.keymap_warning = Some(format!(
                                    "Taste '{}' ist bereits für '{}' belegt.",
                                    vk_display_name(vk),
                                    KEY_LABELS[other]
                                ));
                            }
                        }
                    } else {
                        self.keymap_warning =
                            Some("Diese Taste wird nicht unterstützt.".to_string());
                    }
                }
            }

            let mut open = self.show_keymap_dialog;
            egui::Window::new("Tastenbelegung")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Klicke auf eine Taste und drücke die gewünschte neue Taste (Esc bricht ab):");
                    ui.add_space(8.0);
                    let vks = *self.key_bindings.vks();
                    egui::Grid::new("keymap_grid")
                        .num_columns(3)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            for (slot, label) in KEY_LABELS.iter().enumerate() {
                                ui.label(*label);
                                ui.monospace(vk_display_name(vks[slot]));
                                let btn_txt = if self.capture_key_slot == Some(slot) {
                                    "Taste drücken …"
                                } else {
                                    "Ändern"
                                };
                                if ui.button(btn_txt).clicked() {
                                    self.capture_key_slot = Some(slot);
                                    self.keymap_warning = None;
                                }
                                ui.end_row();
                            }
                        });
                    if let Some(ref warn) = self.keymap_warning {
                        ui.add_space(6.0);
                        ui.colored_label(egui::Color32::from_rgb(255, 130, 110), warn);
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Standard wiederherstellen").clicked() {
                            self.reset_key_bindings();
                            self.capture_key_slot = None;
                            self.keymap_warning = None;
                        }
                        if ui.button("Schließen").clicked() {
                            self.show_keymap_dialog = false;
                            self.capture_key_slot = None;
                            self.keymap_warning = None;
                        }
                    });
                });
            if !open {
                self.show_keymap_dialog = false;
                self.capture_key_slot = None;
                self.keymap_warning = None;
            }
        }

        // 2. Bestenliste anzeigen & leeren (J7)
        if self.show_highscores_dialog {
            let mut open = self.show_highscores_dialog;
            let entries = self.high_scores().entries.clone();
            egui::Window::new("Bestenliste")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    egui::Grid::new("highscores_grid")
                        .num_columns(3)
                        .spacing([18.0, 6.0])
                        .show(ui, |ui| {
                            ui.strong("Platz");
                            ui.strong("Name");
                            ui.strong("Punkte");
                            ui.end_row();
                            for (i, entry) in entries.iter().enumerate() {
                                ui.label(format!("{}.", i + 1));
                                if entry.score != EMPTY_SCORE && entry.score > 0 {
                                    let name = if entry.name.is_empty() {
                                        "---"
                                    } else {
                                        entry.name.as_str()
                                    };
                                    ui.label(name);
                                    ui.monospace(score_string_format(entry.score, ","));
                                } else {
                                    ui.label("---");
                                    ui.monospace("---");
                                }
                                ui.end_row();
                            }
                        });
                    ui.add_space(10.0);
                    if self.confirm_clear_highscores {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 190, 110),
                            "Alle Highscore-Einträge wirklich löschen?",
                        );
                        ui.horizontal(|ui| {
                            if ui.button("Ja, leeren").clicked() {
                                self.clear_high_scores();
                            }
                            if ui.button("Abbrechen").clicked() {
                                self.confirm_clear_highscores = false;
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            if ui.button("Bestenliste leeren").clicked() {
                                self.confirm_clear_highscores = true;
                            }
                            if ui.button("Schließen").clicked() {
                                self.show_highscores_dialog = false;
                            }
                        });
                    }
                });
            if !open {
                self.show_highscores_dialog = false;
                self.confirm_clear_highscores = false;
            }
        }

        // 3. Neuer Highscore – Namenseingabe (J7)
        if let Some((prompt, mut name)) = self.pending_highscore.take() {
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("Neuer Highscore!")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Glückwunsch! Platz {} mit {} Punkten.",
                        prompt.position + 1,
                        score_string_format(prompt.score, ",")
                    ));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut name)
                                .char_limit(MAX_NAME_LEN)
                                .desired_width(180.0),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            submit = true;
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Eintragen").clicked() {
                            submit = true;
                        }
                        if ui.button("Abbrechen").clicked() {
                            cancel = true;
                        }
                    });
                });
            if submit {
                self.pending_highscore = Some((prompt, name.clone()));
                self.commit_highscore_entry(&name);
            } else if !cancel {
                self.pending_highscore = Some((prompt, name));
            }
        }

        // 4. Info-Dialog (J7)
        if let Some((caption, text)) = self.message_box.clone() {
            egui::Window::new(caption)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(text);
                    if ui.button("OK").clicked() {
                        self.message_box = None;
                    }
                });
        }

        if self.show_info_dialog {
            let mut open = self.show_info_dialog;
            let vks = *self.key_bindings.vks();
            let pads: Vec<String> = self
                .controller
                .connected_names()
                .into_iter()
                .map(str::to_string)
                .collect();
            let sound_count = self
                .session
                .as_ref()
                .map_or(usize::from(self.fallback_sound != 0), GameSession::loaded_sound_count);
            egui::Window::new("Über 3D Pinball")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.heading("3D Pinball – Space Cadet");
                    ui.label("Plattformunabhängige Rust-Neuimplementierung (nativ & WebAssembly).");
                    ui.add_space(8.0);
                    ui.strong("Tastatursteuerung:");
                    ui.label(format!(
                        "Flipper: {} / {}  |  Plunger: {}",
                        vk_display_name(vks[0]),
                        vk_display_name(vks[1]),
                        vk_display_name(vks[2])
                    ));
                    ui.label(format!(
                        "Stoßen: {} / {} / {}  |  Neu: F2  |  Pause: F3  |  Vollbild: F4",
                        vk_display_name(vks[3]),
                        vk_display_name(vks[4]),
                        vk_display_name(vks[5])
                    ));
                    ui.add_space(6.0);
                    ui.strong("Controller (Xbox-Layout / gilrs):");
                    ui.label("LB/LT & RB/RT: Flipper  |  A / R-Stick ↓: Plunger  |  X/B/Y / L-Stick: Stoßen  |  Start: Pause  |  Back: Neu");
                    if pads.is_empty() {
                        ui.label("Verbundene Controller: keiner");
                    } else {
                        ui.label(format!("Verbundene Controller: {}", pads.join(", ")));
                    }
                    ui.add_space(6.0);
                    ui.label(format!(
                        "Audio: {} ({sound_count} WAV, Unterläufe: {})",
                        self.audio.status_text(),
                        self.audio.underrun_samples()
                    ));
                    if let Some(ref src) = self.asset_source_label {
                        ui.label(format!("Asset-Quelle: {src}"));
                    }
                    ui.add_space(6.0);
                    ui.hyperlink_to(
                        "Original-Paket auf archive.org (3D Pinball for Windows)",
                        ARCHIVE_ORG_PAGE_URL,
                    );
                    ui.add_space(8.0);
                    if ui.button("Schließen").clicked() {
                        self.show_info_dialog = false;
                    }
                });
            if !open {
                self.show_info_dialog = false;
            }
        }
    }
}

impl eframe::App for PinballApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = self.clock.now_us();
        let had_prev_frame = self.last_us != 0;
        if had_prev_frame && now > self.last_us {
            let inst = 1_000_000.0 / (now - self.last_us) as f32;
            self.fps = self.fps * 0.9 + inst * 0.1;
        }
        self.last_us = now;

        self.poll_inputs(&ctx);
        self.poll_web_bridge();
        self.sync_fullscreen(&ctx);

        // Drag & Drop im Browser direkt an die WebAssetBridge uebergeben
        if self.web_bridge.is_some() {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            if let Some(file) = dropped.into_iter().next() {
                let name = file
                    .path()
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Archiv".to_string());
                self.upload_busy = Some(name);
                self.upload_error = None;
                if let Some(ref mut bridge) = self.web_bridge {
                    bridge.submit_dropped_file(file);
                }
            }
        }

        // Fester 16-ms-Simulationsschritt + Ereignisse (Sounds/Musik/Highscore) weiterleiten
        let steps = if let Some(ref mut session) = self.session {
            session.step_to(now)
        } else {
            0
        };
        if self.session.is_some() {
            self.drain_session_events();
        }

        // Erst ab Frame 2 pumpen, damit der initiale GL-/Font-Upload keinen Start-Unterlauf zaehlt.
        self.poll_soundfont();
        if had_prev_frame {
            self.pump_audio();
        }

        let show_web_upload = self.session.is_none() && self.web_bridge.is_some();
        if let Some(ref mut session) = self.session {
            if steps > 0 || self.frame_dirty || self.texture.is_none() {
                session.render_rgba_fast();
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [session.width(), session.height()],
                    session.rgba(),
                );
                match &mut self.texture {
                    Some(t) => t.set(image, egui::TextureOptions::NEAREST),
                    None => {
                        self.texture = Some(ctx.load_texture(
                            "table",
                            image,
                            egui::TextureOptions::NEAREST,
                        ))
                    }
                }
                self.frame_dirty = false;
            }
        } else if self.missing_assets.is_none()
            && !show_web_upload
            && (!self.paused_fallback || self.texture.is_none())
        {
            self.fb.test_pattern(self.frame);
            self.frame = self.frame.wrapping_add(1);
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [self.fb.width, self.fb.height],
                &self.fb.pixels,
            );
            match &mut self.texture {
                Some(t) => t.set(image, egui::TextureOptions::NEAREST),
                None => {
                    self.texture = Some(ctx.load_texture(
                        "table",
                        image,
                        egui::TextureOptions::NEAREST,
                    ))
                }
            }
        }

        self.show_menu_bar(ui, &ctx, show_web_upload);
        self.show_dialogs(&ctx);

        let hovering_file = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let panel_frame = if self.session.is_some() {
            egui::Frame::new()
                .fill(egui::Color32::BLACK)
                .inner_margin(0.0)
        } else {
            egui::Frame::central_panel(ui.style())
        };
        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                if show_web_upload {
                    ui.vertical_centered(|ui| {
                        ui.add_space(28.0);
                        ui.heading("3D Pinball – Original-Assets im Browser laden");
                        ui.add_space(10.0);
                        ui.label("Das Spiel enthält keine Originaldaten. Alle Dateien werden ausschließlich lokal");
                        ui.label("im Browser entpackt und in IndexedDB gespeichert – nichts wird an einen Server gesendet.");
                        ui.add_space(16.0);

                        let border_color = if hovering_file {
                            egui::Color32::from_rgb(120, 210, 255)
                        } else {
                            egui::Color32::from_rgb(100, 110, 130)
                        };
                        egui::Frame::new()
                            .stroke(egui::Stroke::new(2.0, border_color))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::symmetric(28, 20))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    if let Some(ref busy) = self.upload_busy {
                                        ui.spinner();
                                        ui.add_space(6.0);
                                        ui.label(format!(
                                            "Entpacke und speichere '{busy}' in IndexedDB ..."
                                        ));
                                    } else {
                                        let prompt = if hovering_file {
                                            "Datei hier loslassen (.7z oder .zip)"
                                        } else {
                                            "Ziehe '3D Pinball for Windows.7z' oder eine .zip-Datei hierher"
                                        };
                                        ui.strong(prompt);
                                        ui.add_space(10.0);
                                        if ui.button("Archiv auswählen (.7z / .zip)").clicked()
                                            && let Some(ref mut bridge) = self.web_bridge
                                        {
                                            bridge.trigger_file_picker();
                                        }
                                    }
                                });
                            });

                        if let Some(ref err) = self.upload_error {
                            ui.add_space(12.0);
                            ui.colored_label(egui::Color32::from_rgb(255, 130, 110), err);
                        }

                        ui.add_space(16.0);
                        ui.hyperlink_to(
                            "Original-Paket auf archive.org (3D Pinball for Windows)",
                            ARCHIVE_ORG_PAGE_URL,
                        );
                    });
                } else if let Some(ref info) = self.missing_assets {
                    ui.vertical_centered(|ui| {
                        ui.add_space(28.0);
                        ui.heading("Original-Assets von 3D Pinball nicht gefunden");
                        ui.add_space(12.0);
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 130, 110),
                            &info.primary_reason,
                        );
                        ui.add_space(12.0);
                        ui.label("Benötigte Originaldateien: Pinball.exe, PINBALL.DAT, FONT.DAT (plus SOUND*.WAV).");
                        ui.label("Entpacke das Original-Paket in einen Ordner und lege pinballforge.exe daneben,");
                        ui.label("oder starte mit: pinballforge.exe --assets <Pfad-zum-Ordner>");
                        ui.add_space(10.0);
                        ui.hyperlink_to(
                            "Original-Paket auf archive.org (3D Pinball for Windows)",
                            ARCHIVE_ORG_PAGE_URL,
                        );
                        if !info.searched_dirs.is_empty() {
                            ui.add_space(16.0);
                            ui.strong("Geprüfte Ordner:");
                            for (dir, reason) in &info.searched_dirs {
                                ui.monospace(format!("{dir}  ->  {reason}"));
                            }
                        }
                    });
                } else if let Some(tex) = &self.texture {
                    let avail = ui.max_rect();
                    let size = fit_table_size(
                        avail.size(),
                        TABLE_WIDTH as f32,
                        TABLE_HEIGHT as f32,
                        self.integer_scaling,
                    );
                    let target = egui::Rect::from_center_size(avail.center(), size);
                    ui.put(target, egui::Image::new(tex).fit_to_exact_size(size));
                }
            });

        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_platform::{AudioRingBuffer, ManualClock};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct MockSink {
        ring: Rc<RefCell<AudioRingBuffer>>,
        enabled: bool,
        running: bool,
    }

    impl MockSink {
        fn new(ring: Rc<RefCell<AudioRingBuffer>>, running: bool) -> Self {
            Self {
                ring,
                enabled: true,
                running,
            }
        }
    }

    impl AudioSink for MockSink {
        fn push_samples(&mut self, samples: &[i16]) -> usize {
            if !self.enabled || !self.running {
                return 0;
            }
            self.ring.borrow_mut().push(samples)
        }

        fn queued_samples(&self) -> usize {
            self.ring.borrow().len()
        }

        fn clear(&mut self) {
            self.ring.borrow_mut().clear();
        }

        fn set_enabled(&mut self, enabled: bool) {
            self.enabled = enabled;
            if !enabled {
                self.ring.borrow_mut().clear();
            }
        }

        fn is_enabled(&self) -> bool {
            self.enabled
        }

        fn resume_on_user_gesture(&mut self) {
            self.running = true;
        }

        fn is_running(&self) -> bool {
            self.running
        }
    }

    struct SharedMem(Rc<RefCell<MemStorage>>);
    impl Storage for SharedMem {
        fn get(&self, key: &str) -> Option<Vec<u8>> {
            self.0.borrow().get(key)
        }
        fn set(&mut self, key: &str, value: &[u8]) {
            self.0.borrow_mut().set(key, value);
        }
        fn remove(&mut self, key: &str) {
            self.0.borrow_mut().remove(key);
        }
    }

    #[test]
    fn audio_pump_produces_nonzero_pcm_after_gesture_and_mutes_cleanly() {
        let ring = Rc::new(RefCell::new(AudioRingBuffer::new(4_096)));
        let sink = MockSink::new(Rc::clone(&ring), false);
        let mut app = PinballApp::new(Box::new(ManualClock { us: 10_000 }), Box::new(sink));

        // Vor Nutzergeste laeuft nichts
        app.pump_audio();
        assert!(ring.borrow().is_empty());

        // Nutzergeste + Test-Sound fuellt den Ringpuffer mit echten Samples
        app.play_test_sound(None);
        assert!(!ring.borrow().is_empty());
        let mut buf = vec![0i16; ring.borrow().len()];
        ring.borrow_mut().pop(&mut buf);
        assert!(
            buf.iter().any(|&s| s != 0),
            "Sound-Test muss hoerbares Signal liefern"
        );

        // Stummschalten leert den Puffer und liefert keine neuen Samples
        app.set_sound_enabled(false);
        app.pump_audio();
        assert!(ring.borrow().is_empty());
    }

    #[test]
    fn music_option_and_game_events_drive_music_sink() {
        #[derive(Default)]
        struct RecordingMusic {
            calls: Rc<RefCell<Vec<&'static str>>>,
        }
        impl MusicSink for RecordingMusic {
            fn play_theme(&mut self) {
                self.calls.borrow_mut().push("play");
            }
            fn stop(&mut self) {
                self.calls.borrow_mut().push("stop");
            }
        }

        let ring = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut app = PinballApp::with_music(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring, true)),
            Box::new(RecordingMusic {
                calls: Rc::clone(&calls),
            }),
        );
        assert!(!app.is_music_enabled());

        app.set_music_enabled(true);
        assert!(app.is_music_enabled());
        app.set_music_enabled(false);
        assert!(!app.is_music_enabled());
        app.dispatch_music_events(&[
            GameEvent::Sound(1),
            GameEvent::MusicPlay,
            GameEvent::MusicStop,
            GameEvent::MusicPlay,
        ]);

        assert_eq!(*calls.borrow(), vec!["play", "stop", "play", "stop", "play"]);
    }

    #[test]
    fn options_persist_through_storage_across_app_restarts() {
        let shared = Rc::new(RefCell::new(MemStorage::new()));
        {
            let ring = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
            let mut app = PinballApp::with_platform(
                Box::new(ManualClock { us: 0 }),
                Box::new(MockSink::new(ring, true)),
                Box::new(NullMusicSink::new()),
                Box::new(SharedMem(Rc::clone(&shared))),
            );
            assert!(app.is_sound_enabled());
            assert!(!app.is_music_enabled());
            app.set_sound_enabled(false);
            app.set_music_enabled(true);
        }

        let ring2 = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let app2 = PinballApp::with_platform(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring2, true)),
            Box::new(NullMusicSink::new()),
            Box::new(SharedMem(Rc::clone(&shared))),
        );
        assert!(!app2.is_sound_enabled());
        assert!(app2.is_music_enabled());
    }

    #[test]
    fn web_bridge_outcome_and_reset_cycle() {
        struct MockBridge {
            cleared: Rc<RefCell<usize>>,
            started: Option<String>,
            outcome: Option<UploadOutcome>,
        }
        impl WebAssetBridge for MockBridge {
            fn trigger_file_picker(&mut self) {}
            fn submit_dropped_file(
                &mut self,
                _file: std::sync::Arc<dyn egui::DroppedFile + Send + Sync>,
            ) {
            }
            fn clear_cache(&mut self) {
                *self.cleared.borrow_mut() += 1;
            }
            fn poll_started_name(&mut self) -> Option<String> {
                self.started.take()
            }
            fn poll_outcome(&mut self) -> Option<UploadOutcome> {
                self.outcome.take()
            }
        }

        let ring = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let cleared = Rc::new(RefCell::new(0usize));
        let mut app = PinballApp::new(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring, true)),
        );
        app.set_web_bridge(Box::new(MockBridge {
            cleared: Rc::clone(&cleared),
            started: Some("test.7z".to_string()),
            outcome: Some(UploadOutcome::Error("ungueltiges Archiv".to_string())),
        }));

        app.poll_web_bridge();
        assert_eq!(app.upload_busy, None);
        assert_eq!(app.upload_error.as_deref(), Some("ungueltiges Archiv"));

        app.reset_web_assets();
        assert_eq!(*cleared.borrow(), 1);
        assert_eq!(app.upload_error, None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dialog_state_highscore_entry_player_count_pause_and_key_rebind() {
        let shared = Rc::new(RefCell::new(MemStorage::new()));
        {
            let ring = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
            let mut app = PinballApp::with_platform(
                Box::new(ManualClock { us: 0 }),
                Box::new(MockSink::new(ring, true)),
                Box::new(NullMusicSink::new()),
                Box::new(SharedMem(Rc::clone(&shared))),
            );

            // Pause-Toggle
            assert!(!app.is_paused());
            app.toggle_pause();
            assert!(app.is_paused());
            app.toggle_pause();
            assert!(!app.is_paused());

            // Spieleranzahl-Wechsel (inkl. Clamping 1..=4) + Vollbild + Skalierung
            assert_eq!(app.player_count(), 1);
            app.set_player_count(3);
            assert_eq!(app.player_count(), 3);
            app.set_player_count(99);
            assert_eq!(app.player_count(), 4);
            app.set_player_count(0);
            assert_eq!(app.player_count(), 1);
            app.set_player_count(3);
            app.set_fullscreen(true);
            app.set_integer_scaling(true);

            // Tastenbelegung aendern + Duplikat ablehnen
            assert_eq!(app.rebind_key(0, 0xBF), Err(1));
            assert_eq!(app.rebind_key(0, 0x41), Ok(())); // 'A'

            // Highscore-Eintrag aktualisiert HighScoreTable + Storage
            app.open_highscore_entry(HighScorePrompt {
                score: 123_450,
                position: 0,
                default_name: "Player 1".to_string(),
            });
            assert!(app.has_pending_highscore());
            assert!(app.has_open_modal());
            let place = app.commit_highscore_entry("Cadet Ace");
            assert_eq!(place, Some(0));
            assert!(!app.has_pending_highscore());
            assert!(app.show_highscores_dialog);
            assert_eq!(app.high_scores().entries[0].name, "Cadet Ace");
            assert_eq!(app.high_scores().entries[0].score, 123_450);
        }

        // Neustart laedt Highscores, Spieleranzahl, Vollbild, Skalierung und Tasten aus Storage
        let ring2 = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let mut app2 = PinballApp::with_platform(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring2, true)),
            Box::new(NullMusicSink::new()),
            Box::new(SharedMem(Rc::clone(&shared))),
        );
        assert_eq!(app2.player_count(), 3);
        #[cfg(not(target_arch = "wasm32"))]
        assert!(app2.is_fullscreen());
        #[cfg(target_arch = "wasm32")]
        assert!(!app2.is_fullscreen());
        assert_eq!(app2.options.get_int("Pinball", "FullScreen", 0), 1);
        assert!(app2.is_integer_scaling());
        assert_eq!(app2.key_bindings().vks()[0], 0x41);
        assert_eq!(app2.high_scores().entries[0].name, "Cadet Ace");
        assert_eq!(app2.high_scores().entries[0].score, 123_450);

        // Bestenliste leeren persistiert ebenfalls
        app2.clear_high_scores();
        assert_eq!(app2.high_scores().entries[0].score, EMPTY_SCORE);

        let ring3 = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let app3 = PinballApp::with_platform(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring3, true)),
            Box::new(NullMusicSink::new()),
            Box::new(SharedMem(Rc::clone(&shared))),
        );
        assert_eq!(app3.high_scores().entries[0].score, EMPTY_SCORE);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn vl_app_session_integration_keys_players_pause_and_highscores() {
        let Ok(dir) = std::env::var("PB_ASSETS") else {
            println!("SKIPPED (keine Assets): vl_app_session_integration_keys_players_pause_and_highscores");
            return;
        };
        let loaded = crate::native_assets::load_assets_from_dir(std::path::Path::new(&dir))
            .expect("PB_ASSETS laden");
        let shared = Rc::new(RefCell::new(MemStorage::new()));
        let ring = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let mut app = PinballApp::with_platform(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring, true)),
            Box::new(NullMusicSink::new()),
            Box::new(SharedMem(Rc::clone(&shared))),
        );
        assert!(app.load_assets(&loaded.assets));
        assert_eq!(app.key_bindings().defaults(), &[90, 191, 32, 88, 190, 38]);

        app.set_player_count(2);
        assert_eq!(app.session.as_ref().unwrap().player_count(), 2);

        app.toggle_pause();
        assert!(app.is_paused());
        app.toggle_pause();
        assert!(!app.is_paused());

        app.open_highscore_entry(HighScorePrompt {
            score: 555_000,
            position: 0,
            default_name: "Player 1".to_string(),
        });
        assert_eq!(app.commit_highscore_entry("SpacePilot"), Some(0));
        assert_eq!(app.high_scores().entries[0].name, "SpacePilot");
        assert_eq!(app.high_scores().entries[0].score, 555_000);

        // Neustart mit echten Assets liest Highscores aus Storage
        let ring2 = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let mut app2 = PinballApp::with_platform(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring2, true)),
            Box::new(NullMusicSink::new()),
            Box::new(SharedMem(Rc::clone(&shared))),
        );
        assert!(app2.load_assets(&loaded.assets));
        assert_eq!(app2.player_count(), 2);
        assert_eq!(app2.high_scores().entries[0].name, "SpacePilot");
        assert_eq!(app2.high_scores().entries[0].score, 555_000);
    }

    /// K3: Vollstaendiger End-to-End-Spieltest gegen echte Assets:
    /// 3-Ball-Spiel mit Tastatur + Highscore-Eintrag + Persistenz, 3-Ball-Spiel mit simuliertem
    /// Xbox-Controller (inkl. Hot-Plug), Neustart, Optionen, Pause, Tilt-Sperre,
    /// Multiball-Lock/Extraball und 4 abgeschlossene Missionen (inkl. Rang-Aufstieg).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn vl_k3_full_gameplay_controller_tilt_multiball_and_missions() {
        use crate::controller::{ControllerMapper, PadButton, PadEvent};
        use crate::game_loop::STEP_MS;
        use pinball_engine::control::missions::mc;
        use pinball_engine::control::tags::TagId;
        use pinball_engine::game::MODE_GAME_OVER;

        let Ok(dir) = std::env::var("PB_ASSETS") else {
            println!("SKIPPED (keine Assets): vl_k3_full_gameplay_controller_tilt_multiball_and_missions");
            return;
        };
        let loaded = crate::native_assets::load_assets_from_dir(std::path::Path::new(&dir))
            .expect("PB_ASSETS laden");
        let shared = Rc::new(RefCell::new(MemStorage::new()));
        let ring = Rc::new(RefCell::new(AudioRingBuffer::new(4096)));
        let mut app = PinballApp::with_platform(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(Rc::clone(&ring), true)),
            Box::new(NullMusicSink::new()),
            Box::new(SharedMem(Rc::clone(&shared))),
        );
        assert!(app.load_assets(&loaded.assets));

        // 1. Komplettes 3-Ball-Spiel mit Tastatur (Plunger + Flipper) bis Game Over + Highscore
        {
            let s = app.session.as_mut().unwrap();
            s.game.table.rng.reseed(11);
            assert_eq!(s.game.table.ball_count, 3);
            let mut prev = InputState::default();
            let mut pull_countdown: u32 = 0;
            let mut balls_launched: u32 = 0;
            let mut still_frames: u32 = 0;
            for frame in 0..16_000u32 {
                if s.game.state.game_mode == MODE_GAME_OVER {
                    // Drain-Timer + EndGame_timeout (ca. 5 s) auslaufen lassen -> HighScoreEntry
                    for _ in 0..500 {
                        s.game.frame(STEP_MS);
                    }
                    break;
                }
                let ball_in_plunger = s
                    .game
                    .table
                    .ball_list
                    .first()
                    .and_then(|id| match &s.game.table.comps[id.0] {
                        pinball_engine::table::Comp::Ball(b) => Some(
                            b.base.active_flag
                                && b.ball.position.x < -6.5
                                && b.ball.position.y > 9.5
                                && b.ball.speed < 0.5,
                        ),
                        _ => None,
                    })
                    .unwrap_or(false);
                if ball_in_plunger {
                    still_frames += 1;
                } else {
                    still_frames = 0;
                }
                let mut curr = InputState::default();
                if pull_countdown > 0 {
                    pull_countdown -= 1;
                    if pull_countdown > 15 {
                        curr.set(Action::Plunger, true);
                    }
                } else if frame >= 400 && still_frames >= 20 && s.game.table.ball_count > 0 {
                    // Plunger voll (75 Frames) ziehen, dann loslassen
                    pull_countdown = 90;
                    still_frames = 0;
                    balls_launched += 1;
                }
                // Flipper bei Ball 1 aktiv fuer sicheren Punktestand > 0, danach auslaufen lassen
                if balls_launched == 1 && pull_countdown == 0 && frame < 2_500 {
                    if (frame / 18) % 2 == 0 {
                        curr.set(Action::FlipperLeft, true);
                    } else {
                        curr.set(Action::FlipperRight, true);
                    }
                }
                s.apply_input(prev, curr);
                prev = curr;
                s.game.frame(STEP_MS);
            }
            s.apply_input(prev, InputState::default());
            assert_eq!(
                s.game.state.game_mode, MODE_GAME_OVER,
                "3-Ball-Tastaturspiel muss Game Over erreichen (ball_count={}, score={}, balls_launched={})",
                s.game.table.ball_count,
                s.score(),
                balls_launched
            );
            assert!(s.score() > 0, "3-Ball-Spiel muss Punkte > 0 erzielen");
        }
        // Highscore-Ereignis einsammeln, Namen eintragen und Persistenz ueber Neustart pruefen
        app.drain_session_events();
        assert!(
            app.has_pending_highscore(),
            "Game Over mit Score > 0 muss Highscore-Eingabe ausloesen"
        );
        let kb_score = app.session.as_ref().unwrap().score();
        assert_eq!(app.commit_highscore_entry("K3Keyboard"), Some(0));
        assert_eq!(app.high_scores().entries[0].name, "K3Keyboard");
        assert_eq!(app.high_scores().entries[0].score, kb_score);

        // 2. Neustart, Optionen, Pause
        app.set_sound_enabled(false);
        app.set_sound_enabled(true);
        app.set_music_enabled(true);
        app.set_player_count(1);
        app.new_game();
        assert_eq!(app.session.as_ref().unwrap().game.table.ball_count, 3);
        assert_eq!(app.session.as_ref().unwrap().score(), 0);
        app.toggle_pause();
        assert!(app.is_paused());
        assert_eq!(app.session.as_mut().unwrap().step_to(100_000), 0);
        app.toggle_pause();
        assert!(!app.is_paused());

        // 3. Controller-Spiel (Xbox-Mapper + Hot-Plug) + Tilt bis Sperre
        {
            let s = app.session.as_mut().unwrap();
            s.game.table.rng.reseed(31);
            let mut pad = ControllerMapper::new();
            pad.handle_event(PadEvent::Connected {
                id: 1,
                name: "Xbox Controller".to_string(),
            });
            let mut prev = InputState::default();
            let mut saw_tilt = false;
            for frame in 0..1_200u32 {
                // Nach der Start-Lichtshow Plunger per Xbox A (South) ziehen und loslassen
                if frame == 400 {
                    pad.handle_event(PadEvent::ButtonChanged {
                        id: 1,
                        button: PadButton::South,
                        pressed: true,
                    });
                } else if frame == 440 {
                    pad.handle_event(PadEvent::ButtonChanged {
                        id: 1,
                        button: PadButton::South,
                        pressed: false,
                    });
                }
                // Flipper per LB/RB testen
                if frame == 490 {
                    pad.handle_event(PadEvent::ButtonChanged {
                        id: 1,
                        button: PadButton::LeftBumper,
                        pressed: true,
                    });
                } else if frame == 510 {
                    // Hot-Plug-Trennung waehrend gedruecktem Flipper -> muss sauber loslassen
                    pad.handle_event(PadEvent::Disconnected { id: 1 });
                    assert_eq!(pad.connected_count(), 0);
                    assert!(!pad.input_state().is_down(Action::FlipperLeft));
                    pad.handle_event(PadEvent::Connected {
                        id: 1,
                        name: "Xbox Controller".to_string(),
                    });
                }
                // Wiederholt stossen (X / B / Y) bis Tilt-Sperre greift
                if frame >= 550 && frame % 12 == 0 && !saw_tilt {
                    let btn = match (frame / 12) % 3 {
                        0 => PadButton::West,
                        1 => PadButton::East,
                        _ => PadButton::North,
                    };
                    pad.handle_event(PadEvent::ButtonChanged {
                        id: 1,
                        button: btn,
                        pressed: true,
                    });
                } else if frame >= 550 && frame % 12 == 4 {
                    for btn in [PadButton::West, PadButton::East, PadButton::North] {
                        pad.handle_event(PadEvent::ButtonChanged {
                            id: 1,
                            button: btn,
                            pressed: false,
                        });
                    }
                }
                let curr = pad.input_state();
                s.apply_input(prev, curr);
                prev = curr;
                s.game.frame(STEP_MS);
                if s.game.table.tilt_lock_flag {
                    saw_tilt = true;
                    break;
                }
            }
            s.apply_input(prev, InputState::default());
            assert!(saw_tilt, "Controller-Nudge muss Tilt-Sperre ausloesen");
        }

        // 4. Multiball-Lock-Pfad, Extraball und 4 abgeschlossene Missionen
        app.new_game();
        {
            let s = app.session.as_mut().unwrap();
            let game = &mut s.game;
            // Start-Lichtshow abwarten und Ball ins Spiel bringen
            for _ in 0..400 {
                game.frame(STEP_MS);
            }
            game.keydown(Action::Plunger);
            for _ in 0..35 {
                game.frame(STEP_MS);
            }
            game.keyup(Action::Plunger);
            for _ in 0..80 {
                game.frame(STEP_MS);
            }

            // Multiball-Pfad (Space Cadet Win32: 3. Lock ruft table_set_multiball / RC_MULTIBALL)
            // plus Extraball pruefen
            {
                let (table, state) = (&mut game.table, &mut game.state);
                table.control_bump_ball_sink_lock(state);
                assert_eq!(table.ball_locked_counter, 1);
                table.control_bump_ball_sink_lock(state);
                assert_eq!(table.ball_locked_counter, 2);
                table.control_bump_ball_sink_lock(state);
                assert_eq!(table.ball_locked_counter, 0, "3. Lock loest Multiball-Pfad aus");

                table.control_add_extra_ball(state, 4.0);
                assert_eq!(table.extra_balls, 1, "Extraball muss gezaehlt werden");

                // 4 Missionen starten und komplett abschliessen:
                // (a) Target Practice (8 Bumper-Treffer -> +500 000)
                // (b) Launch Training (3 Rampen-Treffer -> +500 000)
                // (c) Re-Entry Training (3 Rollover-Treffer -> +500 000)
                // (d) Science Mission (9 Ziel-Treffer -> +750 000)
                let missions: &[(i32, &[TagId], usize, i32)] = &[
                    (mc::PRACTICE_MISSION, &[TagId::a_bump1], 8, 500_000),
                    (mc::LAUNCH_TRAINING, &[TagId::ramp], 3, 500_000),
                    (mc::REENTRY_TRAINING, &[TagId::a_roll3, TagId::a_roll2, TagId::a_roll1], 3, 500_000),
                    (
                        mc::SCIENCE_MISSION,
                        &[
                            TagId::a_targ1,
                            TagId::a_targ2,
                            TagId::a_targ3,
                            TagId::a_targ6,
                            TagId::a_targ5,
                            TagId::a_targ4,
                            TagId::a_targ9,
                            TagId::a_targ8,
                            TagId::a_targ7,
                        ],
                        9,
                        750_000,
                    ),
                ];
                let mut completed = 0usize;
                for &(mission_id, targets, hits, expected_award) in missions {
                    let before = table.cur_score;
                    let lite198 = table.control.tag(TagId::lite198).expect("lite198");
                    table.comps[lite198.0].base_mut().message_field = mission_id;
                    table.control_mission_control(state, 66, None);
                    for i in 0..hits {
                        let tag = targets[i % targets.len()];
                        let comp = table.control.tag(tag).expect("Missionsziel");
                        table.control_mission_control(state, 63, Some(comp));
                    }
                    assert!(
                        table.cur_score >= before + expected_award,
                        "Mission {mission_id} muss mindestens {expected_award} Punkte vergeben"
                    );
                    completed += 1;
                }
                assert_eq!(completed, 4, "mindestens 3 Missionen muessen abgeschlossen sein");
            }
            // Frame rendern (inkl. Missions-Textbox & Punktestand)
            game.frame(STEP_MS);
            let crc = s.render_rgba();
            assert_ne!(crc, 0);
            assert!(s.score() >= 2_250_000, "4 Missionen muessen >= 2 250 000 Punkte bringen");
        }

        // 5. Persistenz der Highscores nach App-Neustart pruefen
        let ring2 = Rc::new(RefCell::new(AudioRingBuffer::new(256)));
        let mut app2 = PinballApp::with_platform(
            Box::new(ManualClock { us: 0 }),
            Box::new(MockSink::new(ring2, true)),
            Box::new(NullMusicSink::new()),
            Box::new(SharedMem(Rc::clone(&shared))),
        );
        assert!(app2.load_assets(&loaded.assets));
        assert_eq!(app2.high_scores().entries[0].name, "K3Keyboard");
        assert_eq!(app2.high_scores().entries[0].score, kb_score);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fit_table_size_preserves_600x416_aspect_ratio_and_integer_scaling() {
        let target_ratio = TABLE_WIDTH as f32 / TABLE_HEIGHT as f32;
        let cases = [
            egui::vec2(1920.0, 1080.0),
            egui::vec2(800.0, 570.0),
            egui::vec2(400.0, 900.0),
            egui::vec2(640.0, 480.0),
            egui::vec2(300.0, 200.0),
        ];
        for avail in cases {
            let s = fit_table_size(avail, TABLE_WIDTH as f32, TABLE_HEIGHT as f32, false);
            assert!(s.x <= avail.x + 0.01 && s.y <= avail.y + 0.01);
            assert!(
                ((s.x / s.y) - target_ratio).abs() < 1e-4,
                "Seitenverhaeltnis fuer {avail:?} verletzt: {s:?}"
            );
        }

        // Ganzzahlige Skalierung: 1920x1080 -> 2x (1200x832), 800x570 -> 1x (600x416)
        assert_eq!(
            fit_table_size(egui::vec2(1920.0, 1080.0), 600.0, 416.0, true),
            egui::vec2(1200.0, 832.0)
        );
        assert_eq!(
            fit_table_size(egui::vec2(800.0, 570.0), 600.0, 416.0, true),
            egui::vec2(600.0, 416.0)
        );
        // Kleiner als 1x: skaliert proportional herunter statt abzuschneiden
        let small = fit_table_size(egui::vec2(300.0, 300.0), 600.0, 416.0, true);
        assert!((small.x - 300.0).abs() < 0.01);
        assert!((small.y - 208.0).abs() < 0.01);
    }
}
