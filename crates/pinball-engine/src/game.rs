//! Spielablauf (Schritt G5): 1:1-Port von `pb.c` und der Verdrahtung aus `pb_engine.c`.
//!
//! [`Game`] besitzt den [`Table`] und den Spielzustand ([`GameState`], die globalen `g_pb_*`-Variablen aus
//! `pb.c`). `GameState` ist zugleich die echte [`TableHooks`]-Implementierung: Regel-Logik (G2–G4), Spielende,
//! Moduswechsel und Anstossen laufen darueber. Alles, was nach aussen geht (Ton, Menues, Dialoge, Musik), landet
//! als [`GameEvent`] in einer Warteschlange, die die Plattform abholt (`Game::take_events`).

use std::collections::BTreeMap;

use pinball_assets::dat::DatFile;

use crate::components::base::ComponentId;
use crate::gfx::bitmap::Palette;
use crate::gfx::score::MsgFont;
use crate::highscore::HighScoreTable;
use crate::input::Action;
use crate::loader::Loader;
use crate::math::{Ray, Vec3, normalize_2d, vector_add};
use crate::options::{DEFAULT_SECTION, Options};
use crate::table::{Comp, Table};
use crate::table_dispatch::{NO_CALLER, TableHooks, cb};

// ---- Modus (`pb.c` 3.11.2)
pub const MODE_PLAYING: i32 = 1;
pub const MODE_GAME_OVER: i32 = 2;
pub const MODE_WAIT_A: i32 = 3;
pub const MODE_WAIT_B: i32 = 4;
const WAIT_TICKS: i32 = 5000;

// ---- Menues des Spielfensters
pub const MENU_ITEM_67: u32 = 0x67;
pub const MENU_ITEM_PAUSE: u32 = 0x191;
pub const MENU_ITEM_DEMO: u32 = 0x194;

// ---- Nachrichten
const MSG_LIGHTGROUP_RANDOM_FLASH: i32 = 29;
const GAME_OVER_FLASH_SECONDS: f32 = 1.4;
const MSG_TABLE_NEW_GAME: i32 = 1014;
const MSG_PLUNGER_LAUNCH_BALL: i32 = 1017;
const MSG_TABLE_RESET: i32 = 1024;
const MSG_LEFT_FLIPPER_DOWN: i32 = 0x3E8;
const MSG_LEFT_FLIPPER_UP: i32 = 0x3E9;
const MSG_RIGHT_FLIPPER_DOWN: i32 = 0x3EA;
const MSG_RIGHT_FLIPPER_UP: i32 = 0x3EB;
const MSG_PLUNGER_DOWN: i32 = 0x3EC;
const MSG_PLUNGER_UP: i32 = 0x3ED;
const MSG_PAUSE: i32 = 0x3F0;
const MSG_RESUME: i32 = 0x3F1;
const MSG_LOOSE_FOCUS: i32 = 0x3F2;
const TEXT_FOREVER: f32 = -1.0;
const RC_GAME_PAUSED: i32 = 0x16;
const RC_GAME_RESUMED: i32 = 0x17;
const RC_DEMO_STOPPED: i32 = 0x18;
const RC_DONT_NUDGE: i32 = 0x19;
const RC_PLAYER_NAME_FIRST: i32 = 0x1A;
const RC_HIGHSCORE_SECTION: i32 = 0xA6;
const RESUME_TEXT_SECONDS: f32 = 5.0;
const NAME_BUFFER_SIZE: usize = 200;

// ---- Anstossen
const NUDGE_BALL_SCALE: f64 = 0.5;
const NUDGE_RELEASE_SECONDS: f32 = 0.4;
const NUDGE_COUNT_START: f32 = -2.0;
const NUDGE_SIDE: f32 = 2.0;
const NO_DIVISOR_INVERSE: f64 = 1.0e9;
const NUDGE_RECOVERY_FACTOR: f64 = 4.0;
const NUDGE_WARNING_LEVEL: f64 = 0.5;
const NUDGE_TILT_LEVEL: f64 = 1.0;
const NUDGE_WARNING_SECONDS: f32 = 2.0;

// ---- Physik
const BALL_STEPS_MAX: i32 = 10;
const BALL_STEP_EPSILON: f64 = 1.0e-6;
const BALL_STOPPED_SPEED: f64 = 1.0e-9;
const RAY_MIN_DISTANCE: f32 = 0.002;
const NO_COLLISION_DISTANCE: f64 = 1.0e9;
const FRAME_MAX_MS: i32 = 100;
const FRAME_SECONDS_PER_MS: f64 = 0.001;
const BALL_SET_SPEED_SCALE: f64 = 30.0;
const BALL_SPEED_SCALE: f64 = 200.0;

/// Was das Spiel nach aussen meldet (Ton, Menues, Dialoge, Musik); die Plattform holt es mit `take_events` ab.
#[derive(Debug, Clone, PartialEq)]
pub enum GameEvent {
    Sound(i32),
    MenuEnable { id: u32, enabled: bool },
    MenuCheck { id: u32, checked: bool },
    MusicPlay,
    MusicStop,
    /// `show_and_set_high_score_dialog`: Spieler mit Bestenlisten-Platz (`position` ab 0) darf seinen Namen eintragen.
    HighScoreEntry { score: i32, position: i32, name: String },
    /// Cheat `H`: Bestenlisten-Eintrag mit 1 000 000 000 Punkten.
    CheatHighScoreEntry { score: i32, position: i32, name: String },
    ShowHighScores,
    /// Cheat `M`.
    MessageBox { text: String, caption: String },
}

/// Die Optionen, die der Spielablauf liest (`g_pb_opt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameOptions {
    /// Tasten (VK-Codes): links, rechts, Plunger, Stoss rechts, Stoss links, Stoss oben.
    pub keys: [i32; 6],
    pub music: bool,
    pub players: i32,
    pub cheat_mode: bool,
    /// `-quick`: kein Warte-Bildschirm vor dem ersten Spiel.
    pub quick: bool,
}

impl Default for GameOptions {
    fn default() -> Self {
        Self { keys: [0x5A, 0xBF, 0x20, 0x58, 0xBE, 0x26], music: false, players: 1, cheat_mode: false, quick: false }
    }
}

impl GameOptions {
    /// Liest die Optionen wie `config.c` (Standardwerte des Originals, wenn der Schluessel fehlt).
    pub fn from_options(opt: &Options) -> Self {
        let d = Self::default();
        let get = |key: &str, def: i32| opt.get_int(DEFAULT_SECTION, key, def);
        Self {
            keys: [
                get("Left Flippper key", d.keys[0]),
                get("Right Flipper key", d.keys[1]),
                get("Plunger key", d.keys[2]),
                get("Left Table Bump key", d.keys[3]),
                get("Right Table Bump key", d.keys[4]),
                get("Bottom Table Bump key", d.keys[5]),
            ],
            music: get("Music", 0) != 0,
            players: get("Players", 1),
            cheat_mode: false,
            quick: false,
        }
    }
}

/// Alles, was `Game::new` an Daten braucht (rohe Bytes; die Engine liest keine Dateien).
pub struct GameAssets<'a> {
    /// `PINBALL.DAT`.
    pub dat: &'a [u8],
    /// Dateigroesse einer WAV-Datei (fuer die Sound-Laufzeiten), `None` = nicht vorhanden.
    pub wav_size: &'a dyn Fn(&str) -> Option<i32>,
    /// Texte der Stringtabelle von `Pinball.exe` (ID, Text).
    pub strings: Vec<(i32, String)>,
    /// RCDATA `PBMSG_FT` (Nachrichten-Font), falls vorhanden.
    pub msg_font: Option<&'a [u8]>,
}

/// Der Spielzustand von `pb.c` (die `g_pb_*`-Variablen) und die echten Tisch-Hooks.
pub struct GameState {
    pub opt: GameOptions,
    pub game_mode: i32,
    pub mode_countdown: i32,
    pub demo_flag: bool,
    pub single_step: bool,
    pub nudge_count: f32,
    pub nudge_timer: i32,
    pub nudged_left: bool,
    pub nudged_right: bool,
    pub nudged_up: bool,
    pub ball_speed_limit: f32,
    pub high_scores: HighScoreTable,
    pub rc_strings: BTreeMap<i32, String>,
    pub events: Vec<GameEvent>,
}

/// Spiel = Tisch + Spielzustand.
pub struct Game {
    pub table: Table,
    pub state: GameState,
    palette: [[u8; 4]; 256],
    options: Options,
}

fn inverse_or_big(v: f32) -> f32 {
    (if v == 0.0 { NO_DIVISOR_INVERSE } else { 1.0 / f64::from(v) }) as f32
}

impl GameState {
    fn new(opt: GameOptions) -> Self {
        Self {
            opt,
            game_mode: 0,
            mode_countdown: 0,
            demo_flag: false,
            single_step: false,
            nudge_count: 0.0,
            nudge_timer: 0,
            nudged_left: false,
            nudged_right: false,
            nudged_up: false,
            ball_speed_limit: 0.0,
            high_scores: HighScoreTable::new(),
            rc_strings: BTreeMap::new(),
            events: Vec::new(),
        }
    }

    // ------------------------------------------------------------------ 3.11.1 Anstossen

    /// `0x01014D59` `pb_tilt_no_more`.
    pub fn tilt_no_more(&mut self, t: &mut Table) {
        if t.tilt_lock_flag {
            t.textbox_clear(t.info_text_box);
        }
        t.tilt_lock_flag = false;
        self.nudge_count = NUDGE_COUNT_START;
    }

    /// `0x01014DCF` `nudge(x, y)`: schubst die Baelle und das Bild.
    pub fn nudge(&mut self, t: &mut Table, x: f32, y: f32) {
        let shove = Vec3 { x: (f64::from(x) * NUDGE_BALL_SCALE) as f32, y: (f64::from(y) * NUDGE_BALL_SCALE) as f32, z: 0.0 };
        for &id in &t.ball_list {
            let Comp::Ball(bc) = &mut t.comps[id.0] else { continue };
            let ball = &mut bc.ball;
            if !bc.base.active_flag || ball.collision_flag {
                continue;
            }
            ball.direction.x = (f64::from(ball.direction.x) * f64::from(ball.speed)) as f32;
            ball.direction.y = (f64::from(ball.direction.y) * f64::from(ball.speed)) as f32;
            vector_add(&mut ball.direction, &shove);
            ball.speed = normalize_2d(&mut ball.direction);
            ball.collision_offset.x = inverse_or_big(ball.direction.x);
            ball.collision_offset.y = inverse_or_big(ball.direction.y);
        }
        let dy = (0.5 - f64::from(y)).floor() as i32;
        let dx = (f64::from(x) + 0.5).floor() as i32;
        let (w, h) = (t.width, t.height);
        t.renderer.render_shift(dx, dy, 0, 0, w, h);
    }

    fn nudge_side(&mut self, t: &mut Table, x: f32, y: f32, release_callback: u32) {
        self.nudge(t, x, y);
        if self.nudge_timer != 0 {
            t.timers.kill(self.nudge_timer);
        }
        self.nudge_timer = t.timers.set(t.time_ticks, NUDGE_RELEASE_SECONDS, NO_CALLER, release_callback);
    }

    fn un_nudge_side(&mut self, t: &mut Table, x: f32, y: f32, flag: fn(&mut GameState) -> &mut bool) {
        if *flag(self) {
            self.nudge(t, x, y);
        }
        *flag(self) = false;
    }

    /// `0x01014F52`.
    pub fn nudge_left(&mut self, t: &mut Table) {
        self.nudge_side(t, -NUDGE_SIDE, 1.0, cb::UN_NUDGE_LEFT);
        self.nudged_left = true;
    }
    /// `0x01014FA4`.
    pub fn nudge_right(&mut self, t: &mut Table) {
        self.nudge_side(t, NUDGE_SIDE, 1.0, cb::UN_NUDGE_RIGHT);
        self.nudged_right = true;
    }
    /// `0x01015024`.
    pub fn nudge_up(&mut self, t: &mut Table) {
        self.nudge_side(t, 0.0, 1.0, cb::UN_NUDGE_UP);
        self.nudged_up = true;
    }
    /// `0x01014EEE`.
    pub fn un_nudge_left(&mut self, t: &mut Table) {
        self.un_nudge_side(t, NUDGE_SIDE, -1.0, |s| &mut s.nudged_left);
    }
    /// `0x01014F20`.
    pub fn un_nudge_right(&mut self, t: &mut Table) {
        self.un_nudge_side(t, -NUDGE_SIDE, -1.0, |s| &mut s.nudged_right);
    }
    /// `0x01014FF6`.
    pub fn un_nudge_up(&mut self, t: &mut Table) {
        self.un_nudge_side(t, 0.0, -1.0, |s| &mut s.nudged_up);
    }

    // ------------------------------------------------------------------ 3.11.2 Spielzustand

    fn set_demo_component_active(t: &mut Table, active: bool) {
        if let Some(d) = t.demo {
            t.comps[d.0].base_mut().active_flag = active;
        }
    }

    /// `0x0101461A` `pb_mode_change`; `t` ist beim Start (vor dem Tischbau) noch nicht vorhanden.
    pub fn mode_change_with(&mut self, mut t: Option<&mut Table>, mode: i32) {
        match mode {
            MODE_PLAYING => {
                if !self.demo_flag {
                    self.menu_enable(MENU_ITEM_67, true);
                    self.menu_enable(MENU_ITEM_PAUSE, true);
                    self.menu_check(MENU_ITEM_DEMO, false);
                    if let Some(t) = t.as_deref_mut() {
                        Self::set_demo_component_active(t, false);
                    }
                } else {
                    self.menu_enable(MENU_ITEM_PAUSE, false);
                    self.menu_enable(MENU_ITEM_67, false);
                    self.menu_check(MENU_ITEM_DEMO, true);
                    if let Some(t) = t.as_deref_mut() {
                        Self::set_demo_component_active(t, true);
                    }
                }
            }
            MODE_GAME_OVER => {
                self.menu_enable(MENU_ITEM_PAUSE, false);
                if !self.demo_flag {
                    self.menu_enable(MENU_ITEM_67, true);
                    self.menu_check(MENU_ITEM_DEMO, false);
                }
                if let Some(t) = t
                    && let Some(lights) = t.light_group
                {
                    t.comp_message(self, lights, MSG_LIGHTGROUP_RANDOM_FLASH, GAME_OVER_FLASH_SECONDS);
                }
            }
            MODE_WAIT_A | MODE_WAIT_B => {
                self.menu_enable(MENU_ITEM_PAUSE, false);
                self.menu_enable(MENU_ITEM_67, false);
                self.mode_countdown = WAIT_TICKS;
            }
            _ => {}
        }
        self.game_mode = mode;
    }

    /// Meldet ein Ereignis nach aussen.
    fn emit(&mut self, event: GameEvent) {
        self.events.push(event);
    }

    fn menu_enable(&mut self, id: u32, enabled: bool) {
        self.emit(GameEvent::MenuEnable { id, enabled });
    }

    fn menu_check(&mut self, id: u32, checked: bool) {
        self.emit(GameEvent::MenuCheck { id, checked });
    }

    /// `0x01014743` `pb_mode_countdown`: `true`, solange das Bild uebersprungen wird (kein Spiel laeuft).
    pub fn mode_countdown_step(&mut self, t: &mut Table, ticks: i32) -> bool {
        let mode = self.game_mode;
        if mode <= 0 {
            return true;
        }
        if mode <= MODE_GAME_OVER {
            return false;
        }
        if mode != MODE_WAIT_A && mode != MODE_WAIT_B {
            return true;
        }
        let left = (self.mode_countdown as u32).wrapping_sub(ticks as u32) as i32;
        self.mode_countdown = left;
        if left < 0 || ticks < 0 {
            self.mode_change_with(Some(t), if mode == MODE_WAIT_A { MODE_WAIT_B } else { MODE_PLAYING });
        }
        true
    }

    fn player_score(t: &Table, player: usize) -> i32 {
        t.players[player].score_struct.map_or(0, |s| t.scores[s].score)
    }

    /// `0x0101479B` `pb_end_game`: Spieler mit Bestenlisten-Platz tragen sich ein, beste zuerst.
    pub fn end_game_impl(&mut self, t: &mut Table) {
        self.mode_change_with(Some(t), MODE_GAME_OVER);
        let players = t.player_count.clamp(0, 4) as usize;
        let mut score = [0u32; 4];
        let mut player = [0i32; 4];
        for i in 0..players {
            score[i] = Self::player_score(t, i) as u32;
            player[i] = i as i32;
        }
        for k in 0..players {
            for j in k..players {
                if score[j] > score[k] {
                    score.swap(j, k);
                    player.swap(j, k);
                }
            }
        }
        if self.demo_flag || t.cheats_used != 0 {
            return;
        }
        for k in 0..players {
            let position = self.high_scores.get_score_position(score[k] as i32);
            if position < 0 {
                continue;
            }
            let name = self.rc_text(RC_PLAYER_NAME_FIRST + player[k]);
            self.emit(GameEvent::HighScoreEntry { score: score[k] as i32, position, name: truncate_name(&name) });
        }
    }

    /// `0x01014908` `pb_chk_highscore`: schafft einer der Spieler (der letzte zuerst) die Bestenliste?
    pub fn chk_highscore(&mut self, t: &Table) -> bool {
        if self.demo_flag {
            return false;
        }
        for i in (0..t.player_count.max(0) as usize).rev() {
            if self.high_scores.get_score_position(Self::player_score(t, i)) >= 0 {
                return true;
            }
        }
        false
    }

    /// `0x010153AE` `pb_replay_level`: ein neues Spiel, als Demo oder echt.
    pub fn replay_level(&mut self, t: &mut Table, demo: bool) {
        self.demo_flag = demo;
        self.mode_change_with(Some(t), MODE_PLAYING);
        if self.opt.music {
            self.emit(GameEvent::MusicPlay);
        }
        let players = self.opt.players as f32;
        t.message(self, MSG_TABLE_NEW_GAME, players);
    }

    /// `0x010153F4` `pb_high_scores`.
    pub fn high_scores_dialog(&mut self) {
        self.emit(GameEvent::ShowHighScores);
    }

    /// `0x010157C3` `pb_launch_ball`.
    pub fn launch_ball(&mut self, t: &mut Table) {
        if let Some(p) = t.plunger {
            t.comp_message(self, p, MSG_PLUNGER_LAUNCH_BALL, 0.0);
        }
    }

    /// `0x010157E3` `pb_reset_table`.
    pub fn reset_table(&mut self, t: &mut Table) {
        t.message(self, MSG_TABLE_RESET, 0.0);
    }

    /// `0x01015802` `pb_toggle_demo`: stoppt eine laufende Demo, sonst startet sie eine.
    pub fn toggle_demo(&mut self, t: &mut Table) {
        if !self.demo_flag {
            self.replay_level(t, true);
            return;
        }
        self.demo_flag = false;
        t.message(self, MSG_TABLE_RESET, 0.0);
        self.mode_change_with(Some(t), MODE_GAME_OVER);
        t.textbox_clear(t.miss_text_box);
        t.textbox_display(self, t.info_text_box, RC_DEMO_STOPPED, TEXT_FOREVER);
    }

    // ------------------------------------------------------------------ 3.11.3 Physik

    /// `0x01014956` `pb_collide`: bewegt den Ball bis zu `time_delta` weit; liefert die verbrauchte Zeit.
    pub fn collide(&mut self, t: &mut Table, time_now: f32, time_delta: f32, ball_id: ComponentId) -> f64 {
        let ray = {
            let Comp::Ball(bc) = &mut t.comps[ball_id.0] else { return f64::from(time_delta) };
            let ball = &mut bc.ball;
            if !bc.base.active_flag || ball.collision_flag {
                return f64::from(time_delta);
            }
            if self.ball_speed_limit < ball.speed {
                ball.speed = self.ball_speed_limit;
            }
            let path = (f64::from(time_delta) * f64::from(ball.speed)) as f32;
            ball.radius = time_delta;
            ball.acceleration = path;
            ball.inv_radius = time_now;
            Ray {
                origin: ball.position,
                direction: ball.direction,
                max_distance: path,
                min_distance: RAY_MIN_DISTANCE,
                time_now,
                time_delta,
                field_flag: ball.field_flag as u32,
            }
        };
        let speed = match &t.comps[ball_id.0] {
            Comp::Ball(b) => b.ball.speed,
            _ => 0.0,
        };

        let (distance, edge) = t.edge_find_collision_distance(&ray, ball_id);
        if let Comp::Ball(b) = &mut t.comps[ball_id.0] {
            b.ball.edge_collision_count = 0;
        }

        if f64::from(distance) < NO_COLLISION_DISTANCE
            && let Some(edge) = edge
        {
            t.edge_collision(self, edge, ball_id, distance);
            if f64::from(speed) <= BALL_STOPPED_SPEED || speed.is_nan() {
                return f64::from(time_delta);
            }
            return (f64::from(distance) / f64::from(speed)).abs();
        }

        // Nichts im Weg: der ganze Schritt.
        let Comp::Ball(bc) = &mut t.comps[ball_id.0] else { return f64::from(time_delta) };
        let ball = &mut bc.ball;
        let step = f64::from(time_delta) * f64::from(ball.speed);
        ball.acceleration = step as f32;
        let mv = Vec3 { x: (step * f64::from(ball.direction.x)) as f32, y: (step * f64::from(ball.direction.y)) as f32, z: 0.0 };
        vector_add(&mut ball.position, &mv);
        f64::from(time_delta)
    }

    /// `0x01014A68` `pb_timed_frame`: ein Physik-Frame fuer jeden Ball (Felder, dann bis zu zehn Teilschritte).
    pub fn timed_frame(&mut self, t: &mut Table, time_now: f32, time_delta: f32, repaint: bool) {
        let balls = t.ball_list.clone();
        for &ball_id in &balls {
            let (active, held, owner) = match &t.comps[ball_id.0] {
                Comp::Ball(b) => (b.base.active_flag, b.ball.collision_flag, b.ball.collision_owner),
                _ => continue,
            };
            if !active {
                continue;
            }
            if held {
                // Ein Bauteil (Loch, Kickout) haelt den Ball und bewegt ihn.
                if let Comp::Ball(b) = &mut t.comps[ball_id.0] {
                    b.ball.radius = time_delta;
                }
                if let Some(owner) = owner {
                    t.comp_field_effect(self, owner, ball_id);
                }
                continue;
            }

            // Die Kraftfelder des Tisches beschleunigen den Ball.
            let mut push = t.edge_field_effects(self, ball_id);
            push.x = (f64::from(push.x) * f64::from(time_delta)) as f32;
            push.y = (f64::from(push.y) * f64::from(time_delta)) as f32;
            if let Comp::Ball(b) = &mut t.comps[ball_id.0] {
                let ball = &mut b.ball;
                ball.direction.x = (f64::from(ball.speed) * f64::from(ball.direction.x)) as f32;
                ball.direction.y = (f64::from(ball.speed) * f64::from(ball.direction.y)) as f32;
                vector_add(&mut ball.direction, &push);
                ball.speed = normalize_2d(&mut ball.direction);
                ball.collision_offset.x = inverse_or_big(ball.direction.x);
                ball.collision_offset.y = inverse_or_big(ball.direction.y);
            }

            let mut now = time_now;
            let mut left = time_delta;
            let mut step = BALL_STEPS_MAX;
            while f64::from(left) > BALL_STEP_EPSILON && step != 0 {
                let used = self.collide(t, now, left, ball_id);
                left = (f64::from(left) - used) as f32;
                now = (used + f64::from(now)) as f32;
                step -= 1;
            }
        }

        if repaint {
            for &ball_id in &balls {
                let active = matches!(&t.comps[ball_id.0], Comp::Ball(b) if b.base.active_flag);
                if active {
                    t.ball_repaint(ball_id);
                }
            }
        }
    }

    /// `0x01014BF9` `pb_frame`: ein Spiel-Frame von `ms` Millisekunden (hoechstens 100).
    pub fn frame(&mut self, t: &mut Table, ms: i32) {
        let ms = ms.min(FRAME_MAX_MS);
        let seconds = (f64::from(ms) * FRAME_SECONDS_PER_MS) as f32;
        if self.mode_countdown_step(t, ms) {
            return;
        }

        let time_now = t.time_now;
        t.time_next = (f64::from(time_now) + f64::from(seconds)) as f32;
        self.timed_frame(t, time_now, seconds, true);
        t.time_now = t.time_next;
        t.time_ticks = t.time_ticks.wrapping_add(ms);

        // Das Anstoss-Konto sinkt, solange der Tisch ruht, und fuellt sich beim Anstossen.
        if !self.nudged_left && !self.nudged_right && !self.nudged_up {
            let budget = f64::from(self.nudge_count) - f64::from(seconds);
            self.nudge_count = if budget > 0.0 { budget as f32 } else { 0.0 };
        } else {
            self.nudge_count = (f64::from(seconds) * NUDGE_RECOVERY_FACTOR + f64::from(self.nudge_count)) as f32;
        }

        t.timer_check(self);
        t.renderer.render_update();
        if let Some(cur) = t.cur_score_struct {
            t.score_update(cur);
        }

        if !t.tilt_lock_flag {
            if f64::from(self.nudge_count) > NUDGE_WARNING_LEVEL {
                t.textbox_display(self, t.info_text_box, RC_DONT_NUDGE, NUDGE_WARNING_SECONDS);
            }
            if f64::from(self.nudge_count) > NUDGE_TILT_LEVEL {
                let now = t.time_now;
                t.tilt(self, now);
            }
        }
    }

    /// `0x01014D8E` `pb_ballset`: Kurs des ersten Balls aus einem Bildschirm-Versatz.
    pub fn ballset(&mut self, t: &mut Table, x: i32, y: i32) {
        let Some(&first) = t.ball_list.first() else { return };
        let Comp::Ball(b) = &mut t.comps[first.0] else { return };
        b.ball.direction.x = (f64::from(x) * BALL_SET_SPEED_SCALE) as f32;
        b.ball.direction.y = (f64::from(y) * BALL_SET_SPEED_SCALE) as f32;
        b.ball.speed = normalize_2d(&mut b.ball.direction);
    }

    // ------------------------------------------------------------------ 3.11.4 Eingabe

    /// `0x010156C1` `pb_loose_focus`.
    pub fn loose_focus(&mut self, t: &mut Table) {
        let now = t.time_now;
        t.message(self, MSG_LOOSE_FOCUS, now);
    }

    /// `0x010156E4` `pb_pause_continue`.
    pub fn pause_continue(&mut self, t: &mut Table) {
        self.single_step = !self.single_step;
        t.textbox_clear(t.info_text_box);
        t.textbox_clear(t.miss_text_box);
        if self.single_step {
            let now = t.time_now;
            t.message(self, MSG_PAUSE, now);
            t.textbox_display(self, t.info_text_box, RC_GAME_PAUSED, TEXT_FOREVER);
            self.emit(GameEvent::MusicStop);
            return;
        }
        t.message(self, MSG_RESUME, 0.0);
        if !self.demo_flag {
            if self.game_mode != MODE_GAME_OVER {
                t.textbox_display(self, t.info_text_box, RC_GAME_RESUMED, RESUME_TEXT_SECONDS);
            } else {
                t.textbox_display(self, t.info_text_box, RC_DEMO_STOPPED, TEXT_FOREVER);
            }
        }
        if self.opt.music && !self.single_step {
            self.emit(GameEvent::MusicPlay);
        }
    }

    /// `0x01015072` `pb_keydown` (`vk` = Windows-Tastencode).
    pub fn keydown(&mut self, t: &mut Table, vk: i32) {
        if self.single_step || self.demo_flag {
            return;
        }
        if self.game_mode != MODE_PLAYING {
            self.mode_countdown_step(t, -1);
            return;
        }
        t.control_bdoor_controller(self, vk);

        let now = t.time_now;
        let keys = self.opt.keys;
        if vk == keys[0] {
            t.message(self, MSG_LEFT_FLIPPER_DOWN, now);
            return;
        }
        if vk == keys[1] {
            // Wie im Original: nach dem rechten Flipper geht es in den Cheat-Schalter weiter.
            t.message(self, MSG_RIGHT_FLIPPER_DOWN, now);
        } else if vk == keys[2] {
            t.message(self, MSG_PLUNGER_DOWN, now);
            return;
        } else if vk == keys[3] {
            if !t.tilt_lock_flag {
                self.nudge_right(t);
            }
            return;
        } else if vk == keys[4] {
            if !t.tilt_lock_flag {
                self.nudge_left(t);
            }
            return;
        } else if vk == keys[5] {
            if !t.tilt_lock_flag {
                self.nudge_up(t);
            }
            return;
        }

        // "hidden test" schaltet wie im Original denselben Cheat-Modus ein.
        if !self.opt.cheat_mode && t.control.cheat_mode == 0 {
            return;
        }
        match vk {
            // 'B': eine weitere Kugel ins Spiel bringen.
            0x42 => t.cheat_add_ball(),
            0x48 => {
                let name = self.rc_text(RC_PLAYER_NAME_FIRST);
                self.emit(GameEvent::CheatHighScoreEntry { score: 1_000_000_000, position: 1, name: truncate_name(&name) });
            }
            0x4D => self.emit(GameEvent::MessageBox { text: "0".to_string(), caption: "Mem:".to_string() }),
            0x52 => t.control_cheat_bump_rank(self),
            0x7B => t.port_draw(),
            _ => {}
        }
    }

    /// `0x010152E4` `pb_keyup`.
    pub fn keyup(&mut self, t: &mut Table, vk: i32) {
        if self.game_mode != MODE_PLAYING || self.single_step || self.demo_flag {
            return;
        }
        let now = t.time_now;
        let keys = self.opt.keys;
        if vk == keys[0] {
            t.message(self, MSG_LEFT_FLIPPER_UP, now);
        } else if vk == keys[1] {
            t.message(self, MSG_RIGHT_FLIPPER_UP, now);
        } else if vk == keys[2] {
            t.message(self, MSG_PLUNGER_UP, now);
        } else if vk == keys[3] {
            self.un_nudge_right(t);
        } else if vk == keys[4] {
            self.un_nudge_left(t);
        } else if vk == keys[5] {
            self.un_nudge_up(t);
        }
    }

    fn rc_text(&self, id: i32) -> String {
        self.rc_strings.get(&(id & 0xFFFF)).cloned().unwrap_or_default()
    }
}

/// C `atoi`: fuehrende Leerzeichen, Vorzeichen und Ziffern; der Rest wird ignoriert (`get_rc_int` liest so die Stringtabelle).
pub fn c_atoi(s: &str) -> i32 {
    let s = s.trim_start();
    let (neg, rest) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let mut v: i64 = 0;
    for b in rest.bytes().take_while(u8::is_ascii_digit) {
        v = (v * 10 + i64::from(b - b'0')).min(i64::from(i32::MAX) + 1);
    }
    (if neg { -v } else { v }).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `strncpy(text, name, 199)`: hoechstens 199 Bytes (an einer Zeichengrenze).
fn truncate_name(name: &str) -> String {
    let mut end = name.len().min(NAME_BUFFER_SIZE - 1);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_string()
}

impl TableHooks for GameState {
    fn control_handler(&mut self, t: &mut Table, code: i32, comp: ComponentId) {
        t.control_handler(self, code, comp);
    }
    fn table_control_handler(&mut self, t: &mut Table, code: i32) {
        t.control_table_handler(self, code);
    }
    fn play_sound(&mut self, idx: i32) {
        self.emit(GameEvent::Sound(idx));
    }
    fn rc_string(&mut self, id: i32) -> String {
        self.rc_text(id)
    }
    fn end_game(&mut self, t: &mut Table) {
        self.end_game_impl(t);
    }
    fn mode_change(&mut self, t: &mut Table, mode: i32) {
        self.mode_change_with(Some(t), mode);
    }
    fn sound_idle(&mut self) {}
    fn tilt_no_more(&mut self, t: &mut Table) {
        GameState::tilt_no_more(self, t);
    }
    fn mission_controller(&mut self, t: &mut Table, which: i32, code: i32, comp: Option<ComponentId>) {
        t.run_mission_controller(self, which, code, comp);
    }
    fn gravity_well_kickout_control(&mut self, t: &mut Table, code: i32, comp: Option<ComponentId>) {
        t.gravity_well_kickout_control(self, code, comp, 0);
    }
    fn check_highscore(&mut self, t: &mut Table) -> bool {
        self.chk_highscore(t)
    }
    fn game_timer(&mut self, t: &mut Table, callback: u32) {
        match callback {
            cb::UN_NUDGE_LEFT => self.un_nudge_left(t),
            cb::UN_NUDGE_RIGHT => self.un_nudge_right(t),
            cb::UN_NUDGE_UP => self.un_nudge_up(t),
            _ => {}
        }
    }
    fn replay_level(&mut self, t: &mut Table, demo: bool) {
        GameState::replay_level(self, t, demo);
    }
}

impl Game {
    /// `pb_init`: Tisch bauen, Bestenliste lesen, Ballgeschwindigkeits-Grenze setzen.
    pub fn new(assets: &GameAssets<'_>, options: &Options) -> Result<Game, String> {
        let mut opt = GameOptions::from_options(options);
        opt.quick = false;
        Self::new_with(assets, options, opt)
    }

    /// Wie [`Game::new`], mit ausdruecklichen Spieloptionen (`quick`, Cheat-Modus, Tasten).
    pub fn new_with(assets: &GameAssets<'_>, options: &Options, opt: GameOptions) -> Result<Game, String> {
        let dat = DatFile::parse(assets.dat).map_err(|e| format!("PINBALL.DAT: {e:?}"))?;
        let mut state = GameState::new(opt);
        for (id, text) in &assets.strings {
            state.rc_strings.insert(*id, text.clone());
        }
        let palette = dat
            .field_labeled("background", 5)
            .and_then(|raw| Palette::from_dat_field(raw).ok())
            .map_or([[0, 0, 0, 255]; 256], |p| p.to_rgba_lut());

        let mut loader = Loader::from_dat(&dat);
        let wav = assets.wav_size;
        let mut wav_cb = |name: &str| wav(name);
        let mut table = Table::build(&dat, &mut loader, &mut wav_cb)?;
        if let Some(font) = assets.msg_font {
            table.msg_font = MsgFont::from_rcdata(font).ok();
        }

        state.mode_change_with(None, if state.opt.quick { MODE_PLAYING } else { MODE_WAIT_A });
        table.time_ticks = 0;
        let section = state.rc_strings.get(&RC_HIGHSCORE_SECTION).cloned().unwrap_or_else(|| DEFAULT_SECTION.to_string());
        state.high_scores.read_from_options(options, &section);
        for (i, e) in state.high_scores.entries.iter().enumerate() {
            table.control.high_scores[i] = e.score;
        }
        let offset = match table.ball_list.first().map(|id| &table.comps[id.0]) {
            Some(Comp::Ball(b)) => b.ball.offset,
            _ => 0.0,
        };
        state.ball_speed_limit = (f64::from(offset) * BALL_SPEED_SCALE) as f32;
        Ok(Game { table, state, palette, options: options.clone() })
    }

    /// `pb_frame`.
    pub fn frame(&mut self, dt_ms: i32) {
        self.state.frame(&mut self.table, dt_ms);
    }

    /// `pb_keydown` mit Windows-Tastencode.
    pub fn keydown_vk(&mut self, vk: i32) {
        self.state.keydown(&mut self.table, vk);
    }

    /// `pb_keyup` mit Windows-Tastencode.
    pub fn keyup_vk(&mut self, vk: i32) {
        self.state.keyup(&mut self.table, vk);
    }

    fn action_key(&self, action: Action) -> Option<i32> {
        let k = &self.state.opt.keys;
        match action {
            Action::FlipperLeft => Some(k[0]),
            Action::FlipperRight => Some(k[1]),
            Action::Plunger => Some(k[2]),
            Action::NudgeRight => Some(k[3]),
            Action::NudgeLeft => Some(k[4]),
            Action::NudgeUp => Some(k[5]),
            Action::Pause | Action::NewGame | Action::Menu => None,
        }
    }

    /// Eine Aktion wird gedrueckt (`Pause` und `NewGame` loesen sofort aus).
    pub fn keydown(&mut self, action: Action) {
        match action {
            Action::Pause => self.pause_continue(),
            Action::NewGame => self.replay_level(false),
            Action::Menu => {}
            other => {
                if let Some(vk) = self.action_key(other) {
                    self.keydown_vk(vk);
                }
            }
        }
    }

    /// Eine Aktion wird losgelassen.
    pub fn keyup(&mut self, action: Action) {
        if let Some(vk) = self.action_key(action) {
            self.keyup_vk(vk);
        }
    }

    /// `nudge(x, y)`.
    pub fn nudge(&mut self, x: f32, y: f32) {
        self.state.nudge(&mut self.table, x, y);
    }

    /// `table_tilt(time_now)`.
    pub fn tilt(&mut self) {
        let now = self.table.time_now;
        self.table.tilt(&mut self.state, now);
    }

    pub fn mode_change(&mut self, mode: i32) {
        self.state.mode_change_with(Some(&mut self.table), mode);
    }

    pub fn end_game(&mut self) {
        self.state.end_game_impl(&mut self.table);
    }

    pub fn launch_ball(&mut self) {
        self.state.launch_ball(&mut self.table);
    }

    pub fn reset_table(&mut self) {
        self.state.reset_table(&mut self.table);
    }

    pub fn pause_continue(&mut self) {
        self.state.pause_continue(&mut self.table);
    }

    pub fn loose_focus(&mut self) {
        self.state.loose_focus(&mut self.table);
    }

    pub fn toggle_demo(&mut self) {
        self.state.toggle_demo(&mut self.table);
    }

    pub fn replay_level(&mut self, demo: bool) {
        self.state.replay_level(&mut self.table, demo);
    }

    /// Spielerzahl fuer das naechste Spiel (1..=4).
    pub fn set_player_count(&mut self, players: i32) {
        self.state.opt.players = players.clamp(1, 4);
    }

    pub fn check_highscore(&mut self) -> bool {
        self.state.chk_highscore(&self.table)
    }

    /// Traegt einen Namen in die Bestenliste ein (Antwort der Plattform auf `HighScoreEntry`) und liefert die Platzziffer.
    pub fn submit_high_score(&mut self, score: i32, name: &str, position: i32) -> i32 {
        let place = self.state.high_scores.place_new_score_into(score, name, position);
        for (i, e) in self.state.high_scores.entries.iter().enumerate() {
            self.table.control.high_scores[i] = e.score;
        }
        place
    }

    /// Schreibt die Bestenliste in `options` (`pb_uninit` -> `high_score_write`).
    pub fn write_high_scores(&self, options: &mut Options) {
        let section = self.state.rc_strings.get(&RC_HIGHSCORE_SECTION).cloned().unwrap_or_else(|| DEFAULT_SECTION.to_string());
        self.state.high_scores.write_to_options(options, &section);
    }

    /// Das virtuelle 600x416-Bild (Indexfarben).
    pub fn vscreen(&self) -> &crate::gfx::bitmap::Bitmap8 {
        &self.table.renderer.vscreen
    }

    /// Die 256 RGBA-Farben des Tisches.
    pub fn palette(&self) -> &[[u8; 4]; 256] {
        &self.palette
    }

    /// Holt die angesammelten Ereignisse ab.
    pub fn take_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.state.events)
    }

    /// Die Optionen, mit denen das Spiel gestartet wurde.
    pub fn options(&self) -> &Options {
        &self.options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn default_options_use_the_original_keys() {
        let o = GameOptions::default();
        assert_eq!(o.keys, [0x5A, 0xBF, 0x20, 0x58, 0xBE, 0x26]);
        assert_eq!(GameOptions::from_options(&Options::new()).keys, o.keys);
        let ini = Options::from_ini("[Pinball]\nLeft Flippper key=65\nPlayers=3\nMusic=1\n");
        let o = GameOptions::from_options(&ini);
        assert_eq!((o.keys[0], o.players, o.music), (65, 3, true));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn c_atoi_reads_the_leading_number() {
        assert_eq!(c_atoi("1 UseBitmapFont"), 1);
        assert_eq!(c_atoi("  -42x"), -42);
        assert_eq!(c_atoi("+7"), 7);
        assert_eq!(c_atoi("abc"), 0);
        assert_eq!(c_atoi("99999999999"), i32::MAX);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn names_are_cut_like_strncpy_to_199_bytes() {
        assert_eq!(truncate_name("Anna").len(), 4);
        assert_eq!(truncate_name(&"x".repeat(300)).len(), 199);
        let umlauts = "\u{e4}".repeat(150); // 300 Bytes
        let cut = truncate_name(&umlauts);
        assert!(cut.len() <= 199 && cut.chars().all(|c| c == '\u{e4}'));
    }
}
