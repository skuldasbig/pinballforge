//! Tisch-Funktionen mit Komponenten-Dispatch (`table.c`: `tilt`, Timeouts, `table_message`, `port_draw`)
//! samt einheitlichem `comp_message` (Gegenstueck zu `eng_comp_message` in `pb_engine.c`).
//!
//! Alles, was im Original ueber `ops->control_handler`, `loader_play_sound`, `get_rc_string`,
//! `pb_end_game`, ... nach aussen geht, laeuft hier ueber [`TableHooks`] (die Regel-Logik G2–G4 und
//! das Spiel G5 haengen sich dort ein).

use std::cell::RefCell;

use crate::components::base::ComponentId;
use crate::components::basic::TimerComponent;
use crate::components::demo::{DemoCb, MSG_GAME_OVER, MSG_NEW_GAME, MSG_RESET};
use crate::components::light::Light;
use crate::gfx::textbox::TIMER_CB_TEXTBOX_EXPIRED;
use crate::table::{Comp, FlipperComp, SCORE_PLAYER_NUMBER, Table};

/// Timer-Callback-Kennungen (`timer.h`, `pb_timer_cb_id`), gleiche Zaehlung wie im C-Original.
pub mod cb {
    pub const NONE: u32 = 0;
    pub const DEMO_PLUNGER_RELEASE: u32 = 1;
    pub const DEMO_UNFLIP_RIGHT: u32 = 2;
    pub const DEMO_UNFLIP_LEFT: u32 = 3;
    pub const DEMO_FLIP_RIGHT: u32 = 4;
    pub const DEMO_FLIP_LEFT: u32 = 5;
    pub const DEMO_NEW_GAME_RESTART: u32 = 6;
    pub const FLASHER: u32 = 7;
    pub const LIGHT_EXPIRED: u32 = 8;
    pub const LIGHTGROUP_EXPIRED: u32 = 9;
    pub const LIGHTGROUP_NOTIFY: u32 = 10;
    pub const LIGHTBARGRAPH_EXPIRED: u32 = 11;
    pub const UN_NUDGE_LEFT: u32 = 12;
    pub const UN_NUDGE_RIGHT: u32 = 13;
    pub const UN_NUDGE_UP: u32 = 14;
    pub const TABLE_LIGHTSHOW_TIMEOUT: u32 = 15;
    pub const TABLE_ENDGAME_TIMEOUT: u32 = 16;
    pub const TABLE_REPLAY_TIMER: u32 = 17;
    pub const TABLE_TILT_TIMEOUT: u32 = 18;
    pub const TEXTBOX_EXPIRED: u32 = 19;
    pub const TTIMER_EXPIRED: u32 = 20;
    pub const COMPONENTGROUP_NOTIFY: u32 = 21;
    pub const WALL_EXPIRED: u32 = 22;
    pub const BLOCKER_EXPIRED: u32 = 23;
    pub const DRAIN_CALLBACK: u32 = 24;
    pub const SINK_EXPIRED: u32 = 25;
    pub const SOLOTARGET_EXPIRED: u32 = 26;
    pub const POPUPTARGET_EXPIRED: u32 = 27;
    pub const FLAGSPINNER_SPIN: u32 = 28;
    pub const ROLLOVER_EXPIRED: u32 = 29;
    pub const LIGHTROLLOVER_DELAY: u32 = 30;
    pub const BUMPER_EXPIRED: u32 = 31;
    pub const KICKBACK_EXPIRED: u32 = 32;
    pub const HOLE_EXPIRED: u32 = 33;
    pub const KICKOUT_RESET_EXPIRED: u32 = 34;
    pub const KICKOUT_EXPIRED: u32 = 35;
    pub const PLUNGER_BALL_FEED: u32 = 36;
    pub const PLUNGER_RELEASED: u32 = 37;
    pub const PLUNGER_PULLBACK: u32 = 38;
    pub const FLIPPER_EXPIRED: u32 = 39;

    /// Callback-Kennung des Textbox-Timers (`gfx/textbox.rs` nutzt die Original-Adresse) auf die Zaehlung abbilden.
    pub fn normalize(cb: u32) -> u32 {
        if cb == super::TIMER_CB_TEXTBOX_EXPIRED { TEXTBOX_EXPIRED } else { cb }
    }
}

/// `caller` der Tisch-eigenen Timer (im Original `self_va` des `TPinballTable`).
pub const TABLE_CALLER: u32 = u32::MAX;

/// `caller` ohne Bauteil (im Original `0`, z. B. die Anstoss-Timer von `pb.c`); der C-Harness zaehlt ihn als `-1`.
pub const NO_CALLER: u32 = u32::MAX - 1;

// Tisch-Nachrichten (`table.c`)
pub const MSG_FLIPPER_L_EXTEND: i32 = 1000;
pub const MSG_FLIPPER_L_RETRACT: i32 = 1001;
pub const MSG_FLIPPER_R_EXTEND: i32 = 1002;
pub const MSG_FLIPPER_R_RETRACT: i32 = 1003;
pub const MSG_PLUNGER_PULL: i32 = 1004;
pub const MSG_PLUNGER_RELEASE: i32 = 1005;
pub const MSG_BROADCAST_FIRST: i32 = 1008;
pub const MSG_BROADCAST_LAST: i32 = 1010;
pub const MSG_TILT: i32 = 1011;
pub const MSG_CLEAR_TILT: i32 = 1012;
pub const MSG_START_LIGHT_SHOW: i32 = 1013;
pub const MSG_PLUNGER_RESET: i32 = 1016;
pub const MSG_REPLAY: i32 = 1018;
pub const MSG_PLAYER_CHANGED: i32 = 1020;
pub const MSG_SWITCH_PLAYER: i32 = 1021;
const CTRL_MISSION_TEXT_EXPIRED: i32 = 67;
const LIGHTGROUP_ALL_OFF_TILT: i32 = 8;
const LIGHTGROUP_RESET_ALL: i32 = 14;
const LIGHTGROUP_LIGHT_SHOW: i32 = 28;
const LIGHTGROUP_START_GAME_1: i32 = 34;
const LIGHTGROUP_START_GAME_2: i32 = 20;
const FLIPPER_EXTEND: i32 = 1;
const FLIPPER_RETRACT: i32 = 2;
const RC_TILT: i32 = 35;
const RC_GAME_OVER: i32 = 24;
const RC_PLAYER1_DEMO: i32 = 30;
const RC_PLAYER1: i32 = 26;
const RC_GAME_OVER_TEXT: i32 = 34;
const SCORE_SPECIAL2_DEFAULT: i32 = 10_000;
const SCORE_SPECIAL3_DEFAULT: i32 = 20_000;
const BALL_START_Z: f32 = -0.8;
const LIGHT_SHOW_ANIM_TIME: f32 = 0.2;
const END_GAME_DELAY: f32 = 3.0;
const TILT_TIMEOUT_SECONDS: f32 = 30.0;

/// Schnittstelle zur Aussenwelt des Tisches (Regeln, Ton, Strings, Spielablauf).
pub trait TableHooks {
    /// `ops->control_handler(code, comp)` (Regel-Logik, G2–G4).
    fn control_handler(&mut self, table: &mut Table, code: i32, comp: ComponentId);
    /// `ops->table_control_handler(code)`.
    fn table_control_handler(&mut self, table: &mut Table, code: i32);
    /// `loader_play_sound(idx)` (die Dauer liefert [`Table::play_sound`]).
    fn play_sound(&mut self, idx: i32);
    /// `get_rc_string(id)`: Text aus den Pinball.exe-Resources.
    fn rc_string(&mut self, id: i32) -> String;
    /// `pb_end_game`.
    fn end_game(&mut self, table: &mut Table);
    /// `pb_mode_change(mode)`.
    fn mode_change(&mut self, table: &mut Table, mode: i32);
    /// `sound_idle()`.
    fn sound_idle(&mut self);
    /// `pb_tilt_no_more()` (Plunger-Ballzufuhr).
    fn tilt_no_more(&mut self, table: &mut Table);
    /// `ops->mission_controller(which, code, comp)`: Controller zum `lite198`-Modus (G4).
    fn mission_controller(&mut self, table: &mut Table, which: i32, code: i32, comp: Option<ComponentId>);
    /// `ops->gravity_well_kickout_control(code, comp)` (G3).
    fn gravity_well_kickout_control(&mut self, table: &mut Table, code: i32, comp: Option<ComponentId>);
    /// `ops->pb_chk_highscore()`: `true`, wenn ein Highscore eingetragen wurde.
    fn check_highscore(&mut self, table: &mut Table) -> bool;
    /// Timer-Callbacks des Spiels (`pb.c`: Anstossen zuruecknehmen); `cb` ist die `cb::UN_NUDGE_*`-Kennung.
    fn game_timer(&mut self, table: &mut Table, cb: u32);
    /// `ops->pb_replay_level(demo)`: neues Spiel (die Demo startet sich nach dem Spielende so neu, `demo.c:261`).
    fn replay_level(&mut self, table: &mut Table, demo: bool);
}

/// `table_ftol` (`table.c`): `_ftol` schneidet auf 64 Bit ab, behalten wird das untere Dword.
fn table_ftol(v: f64) -> i32 {
    if !(v > -9_223_372_036_854_775_809.0 && v < 9_223_372_036_854_775_808.0) {
        return 0;
    }
    (v as i64) as u64 as u32 as i32
}

/// Ergebnis einer Komponenten-Nachricht (Rueckgabe, Sound, Control-Code).
#[derive(Default)]
struct MsgOut {
    ret: i32,
    sound: Option<i32>,
    ctrl: Option<i32>,
}

impl Table {
    /// `eng_loader_play_sound`: Dauer des Sounds (`0` fuer `idx <= 0`).
    pub fn play_sound(&mut self, hooks: &mut dyn TableHooks, idx: i32) -> f32 {
        hooks.play_sound(idx);
        if idx <= 0 {
            return 0.0;
        }
        self.sound_durations.get(idx as usize).copied().unwrap_or(0.0)
    }

    fn play_opt(&mut self, hooks: &mut dyn TableHooks, sound: Option<i32>) {
        if let Some(s) = sound {
            self.play_sound(hooks, s);
        }
    }

    pub(crate) fn textbox_clear(&mut self, which: Option<ComponentId>) {
        let Some(id) = which else { return };
        let r = &mut self.renderer;
        let bg = r.bg_bitmap.map(|b| &r.bitmaps[b.0]);
        if let Comp::TextBox(tb) = &mut self.comps[id.0] {
            let rect = tb.text_box.clear(&mut r.vscreen, bg, &mut self.timers);
            self.pending_blits.push(rect);
        }
    }

    pub(crate) fn textbox_display(&mut self, hooks: &mut dyn TableHooks, which: Option<ComponentId>, rc: i32, seconds: f32) {
        let text = hooks.rc_string(rc);
        self.textbox_display_text(which, &text, seconds);
    }

    /// `textbox_display_text`: Text (schon formatiert) in einer Textbox anzeigen.
    pub(crate) fn textbox_display_text(&mut self, which: Option<ComponentId>, text: &str, seconds: f32) {
        let Some(id) = which else { return };
        let r = &mut self.renderer;
        let bg = r.bg_bitmap.map(|b| &r.bitmaps[b.0]);
        let has_bg = bg.is_some();
        if let Comp::TextBox(tb) = &mut self.comps[id.0] {
            tb.text_box.display(
                text,
                seconds,
                &mut r.vscreen,
                bg,
                self.msg_font.as_ref(),
                has_bg,
                &mut self.timers,
                self.time_ticks,
            );
        }
    }

    // ------------------------------------------------------------------ Komponenten-Nachrichten

    /// `eng_comp_message`: Nachricht an eine Komponente (virtuelles `Message`). Liefert den Rueckgabewert.
    pub fn comp_message(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        match self.comps[id.0].kind() {
            crate::table::Kind::LightGroup | crate::table::Kind::LightBargraph => {
                return self.light_group_message(hooks, id, code, value);
            }
            crate::table::Kind::ComponentGroup => return self.component_group_message(hooks, id, code, value),
            crate::table::Kind::Demo => return self.demo_message(hooks, id, code, value),
            crate::table::Kind::Flipper => return self.flipper_message(hooks, id, code, value),
            crate::table::Kind::Kickout => return self.kickout_message(hooks, id, code, value),
            crate::table::Kind::Plunger => return self.plunger_message(hooks, id, code, value),
            _ => {}
        }
        let ticks = self.time_ticks;
        let (xo, yo) = (self.x_offset, self.y_offset);
        let (curp, pc) = (self.current_player.max(0) as usize, self.player_count.max(0) as usize);
        let timers = &mut self.timers;
        let renderer = &mut self.renderer;
        let mut out = MsgOut::default();
        match &mut self.comps[id.0] {
            Comp::Ball(b) => {
                b.ball.message(code, renderer);
                if code == 1024 {
                    b.base.active_flag = b.ball.active_flag;
                }
            }
            Comp::TableLayer(c) => out.ret = c.coll.base.message(code, value),
            Comp::Oneway(c) => out.ret = c.coll.base.message(code, value),
            Comp::Ramp(c) => out.ret = c.coll.base.message(code, value),
            Comp::Sound(c) => out.ret = c.base.message(code, value),
            Comp::TextBox(_) => {}
            Comp::Light(l) => {
                out.ret = l.message(timers, renderer, ticks, id, cb::FLASHER, cb::LIGHT_EXPIRED, curp, pc, code, value);
            }
            Comp::Wall(w) => out.ret = w.message(timers, renderer, code, value),
            Comp::Bumper(b) => {
                let (s, c) = b.message(timers, renderer, xo, yo, ticks, id, cb::BUMPER_EXPIRED, curp, pc, code, value);
                out.sound = s;
                out.ctrl = c;
            }
            Comp::PopupTarget(p) => {
                out.ret = p.message(timers, renderer, ticks, id, cb::POPUPTARGET_EXPIRED, curp, pc, code, value);
            }
            Comp::SoloTarget(s) => out.ret = s.message(timers, renderer, xo, yo, code, value),
            Comp::FlagSpinner(f) => out.ret = f.message(timers, renderer, xo, yo, code, value),
            Comp::Drain(d) => out.ret = d.message(timers, &mut self.ball_in_sink, code, value),
            Comp::Blocker(b) => {
                out.sound = b.message(timers, renderer, ticks, id, cb::BLOCKER_EXPIRED, code, value);
            }
            Comp::Gate(g) => {
                let (s, c) = g.message(renderer, code, value);
                out.sound = s;
                out.ctrl = c;
            }
            Comp::Kickback(k) => out.ret = k.message(timers, renderer, code, value),
            Comp::Rollover(r) => out.ret = r.message(renderer, code, value),
            Comp::Tripwire(r) => out.ret = r.base.message(renderer, code, value),
            Comp::LightRollover(r) => out.ret = r.message(timers, renderer, code, value),
            Comp::Sink(s) => {
                out.ret = s.message(timers, ticks, id, cb::SINK_EXPIRED, curp, pc, code, value);
            }
            Comp::Hole(h) => out.ret = h.message(timers, code, value),
            Comp::Timer(t) => out.ret = t.message(timers, ticks, id, code, value, cb::TTIMER_EXPIRED),
            // Behandelt in den fruehen Zweigen oben.
            Comp::LightGroup(_)
            | Comp::LightBargraph(_)
            | Comp::ComponentGroup(_)
            | Comp::Demo(_)
            | Comp::Flipper(_)
            | Comp::Kickout(_)
            | Comp::Plunger(_) => unreachable!(),
        }
        self.play_opt(hooks, out.sound);
        if let Some(c) = out.ctrl {
            hooks.control_handler(self, c, id);
        }
        out.ret
    }

    /// `pb_tplunger_message` samt Ballzufuhr (`1015`).
    fn plunger_message(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        let ticks = self.time_ticks;
        let (xo, yo) = (self.x_offset, self.y_offset);
        let Comp::Plunger(p) = &mut self.comps[id.0] else { unreachable!() };
        let (sound, ctrl, feed) = p.message(
            &mut self.timers,
            &mut self.renderer,
            xo,
            yo,
            ticks,
            id,
            cb::PLUNGER_BALL_FEED,
            cb::PLUNGER_PULLBACK,
            cb::PLUNGER_RELEASED,
            code,
            value,
        );
        self.play_opt(hooks, sound);
        if feed {
            // `ComponentList[0]` ist der Ball.
            self.comp_message(hooks, ComponentId(0), 1024, 0.0);
            let (px, py) = self.plunger_pos;
            if let Comp::Ball(b) = &mut self.comps[0] {
                b.ball.position.x = px;
                b.ball.position.y = py;
                b.ball.active_flag = true;
                b.base.active_flag = true;
            }
            self.ball_in_sink = false;
            hooks.tilt_no_more(self);
        }
        if let Some(c) = ctrl {
            hooks.control_handler(self, c, id);
        }
        0
    }

    /// `pb_tkickout_message` (Ball des gefangenen Kickouts wird mitgegeben).
    fn kickout_message(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        let ticks = self.time_ticks;
        let captured = match &self.comps[id.0] {
            Comp::Kickout(k) => k.captured_ball,
            _ => unreachable!(),
        };
        // Ball-Felder ausleihen (ohne gefangenen Ball: Dummy).
        let (mut coll, mut pos_z, mut dir, mut speed) = (false, 0.0f32, crate::math::Vec3::default(), 0.0f32);
        if let Some(b) = captured
            && let Comp::Ball(bc) = &self.comps[b]
        {
            coll = bc.ball.collision_flag;
            pos_z = bc.ball.position.z;
            dir = bc.ball.direction;
            speed = bc.ball.speed;
        }
        let Comp::Kickout(k) = &mut self.comps[id.0] else { unreachable!() };
        let sound = k.message(
            &mut self.rng,
            &mut self.timers,
            ticks,
            id,
            cb::KICKOUT_EXPIRED,
            cb::KICKOUT_RESET_EXPIRED,
            &mut coll,
            &mut pos_z,
            &mut dir,
            &mut speed,
            code,
            value,
        );
        if let Some(b) = captured
            && let Comp::Ball(bc) = &mut self.comps[b]
        {
            bc.ball.collision_flag = coll;
            bc.ball.position.z = pos_z;
            bc.ball.direction = dir;
            bc.ball.speed = speed;
        }
        self.play_opt(hooks, sound);
        0
    }

    /// `TComponentGroup::Message`: leitet an die Mitglieder (rueckwaerts) weiter.
    fn component_group_message(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        let ticks = self.time_ticks;
        let mut sends: Vec<(ComponentId, i32, f32)> = Vec::new();
        let Comp::ComponentGroup(g) = &mut self.comps[id.0] else { unreachable!() };
        let ret = g.message(&mut self.timers, ticks, id, code, value, cb::COMPONENTGROUP_NOTIFY, |m, c, v| {
            sends.push((m, c, v));
        });
        for (m, c, v) in sends {
            self.comp_message(hooks, m, c, v);
        }
        ret
    }

    /// `TDemo::Message`.
    fn demo_message(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        let ticks = self.time_ticks;
        let next = self.time_next;
        let mut sends: Vec<(i32, f32)> = Vec::new();
        let Comp::Demo(d) = &mut self.comps[id.0] else { unreachable!() };
        let map = |c: DemoCb| match c {
            DemoCb::PlungerRelease => cb::DEMO_PLUNGER_RELEASE,
            DemoCb::UnFlipRight => cb::DEMO_UNFLIP_RIGHT,
            DemoCb::UnFlipLeft => cb::DEMO_UNFLIP_LEFT,
            DemoCb::FlipRight => cb::DEMO_FLIP_RIGHT,
            DemoCb::FlipLeft => cb::DEMO_FLIP_LEFT,
            DemoCb::NewGameRestart => cb::DEMO_NEW_GAME_RESTART,
        };
        let ret = d.message(&mut self.timers, ticks, next, id, &map, code, value, |c, v| sends.push((c, v)));
        for (c, v) in sends {
            self.message(hooks, c, v);
        }
        ret
    }

    /// `TLightGroup::Message` / `TLightBargraph::Message`: Lichter werden waehrenddessen ueber eine `RefCell` erreicht.
    fn light_group_message(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        let ticks = self.time_ticks;
        let (curp, pc) = (self.current_player.max(0) as usize, self.player_count.max(0) as usize);
        // `control_handler(0x2D)` ist in C die erste Anweisung von `TLightGroup::Message(0x2D)` (`light.c:1043`) und
        // sieht den Zustand davor (Lichter nicht gefuellt, Bargraph-`CurrentValue` alt). Er laeuft deshalb hier vorab;
        // der Bargraph fuehrt vorher genau die Schritte aus, die C bis dahin macht (`pre_control`).
        let (mut code, mut value) = (code, value);
        let mut pre_2d = 0usize;
        match &mut self.comps[id.0] {
            Comp::LightGroup(_) if code == 0x2D => pre_2d = 1,
            Comp::LightBargraph(b) => match b.pre_control(&mut self.timers, curp, code, value) {
                None => return 0,
                Some((c, v, ctrl)) => {
                    (code, value) = (c, v);
                    pre_2d = usize::from(ctrl);
                }
            },
            _ => {}
        }
        if pre_2d > 0 {
            hooks.control_handler(self, 0x2D, id);
        }
        let comps = RefCell::new(std::mem::take(&mut self.comps));
        let mut me = std::mem::replace(
            &mut comps.borrow_mut()[id.0],
            Comp::Timer(TimerComponent::new(None, None)),
        );
        let mut ctrl_log: Vec<i32> = Vec::new();
        let get = |lid: ComponentId| match &comps.borrow()[lid.0] {
            Comp::Light(l) => (l.bmp_index, l.base.message_field, l.flasher_active, l.second_flag, l.blink_flag),
            _ => (0, 0, false, false, false),
        };
        let mut set = |lid: ComponentId, msg: i32| {
            if let Comp::Light(l) = &mut comps.borrow_mut()[lid.0] {
                l.base.message_field = msg;
            }
        };
        let renderer = &mut self.renderer;
        let mut send = |timers: &mut crate::timer::TimerQueue, lid: ComponentId, c: i32, v: f32| {
            if let Comp::Light(l) = &mut comps.borrow_mut()[lid.0] {
                let l: &mut Light = l;
                l.message(timers, renderer, ticks, lid, cb::FLASHER, cb::LIGHT_EXPIRED, curp, pc, c, v);
            }
        };
        let ret = match &mut me {
            Comp::LightGroup(g) => g.message(
                &mut self.rng,
                &mut self.timers,
                ticks,
                id,
                cb::LIGHTGROUP_EXPIRED,
                cb::LIGHTGROUP_NOTIFY,
                curp,
                pc,
                code,
                value,
                &get,
                &mut set,
                &mut send,
                &mut ctrl_log,
            ),
            Comp::LightBargraph(b) => b.message(
                &mut self.rng,
                &mut self.timers,
                ticks,
                id,
                cb::LIGHTGROUP_EXPIRED,
                cb::LIGHTGROUP_NOTIFY,
                cb::LIGHTBARGRAPH_EXPIRED,
                curp,
                pc,
                code,
                value,
                &get,
                &mut set,
                &mut send,
                &mut ctrl_log,
            ),
            _ => unreachable!(),
        };
        comps.borrow_mut()[id.0] = me;
        self.comps = comps.into_inner();
        for c in ctrl_log {
            // schon vorab gelaufen (s. o.)
            if c == 0x2D && pre_2d > 0 {
                pre_2d -= 1;
                continue;
            }
            hooks.control_handler(self, c, id);
        }
        ret
    }

    // ------------------------------------------------------------------ TFlipper (flipper.c:597-815)

    fn flipper_show_frame(&mut self, id: ComponentId) {
        let (xo, yo) = (self.x_offset, self.y_offset);
        let Comp::Flipper(f) = &self.comps[id.0] else { unreachable!() };
        let cf = f.flipper.current_frame;
        let (Some(&bmp), zmap, Some(sp)) =
            (f.coll.base.bitmaps.get(cf.max(0) as usize), f.coll.base.zmaps.get(cf.max(0) as usize).copied(), f.coll.base.render_sprite)
        else {
            return;
        };
        let (bx, by) = {
            let b = &self.renderer.bitmaps[bmp.0];
            (b.x_pos, b.y_pos)
        };
        self.renderer.render_sprite_set(sp, Some(bmp), zmap, bx - xo, by - yo);
    }

    /// `0x0101C070`: `TFlipper::TimerExpired` (Animationsschritt).
    pub fn flipper_timer_expired(&mut self, id: ComponentId) {
        let now = self.time_now;
        let ticks = self.time_ticks;
        let Comp::Flipper(f) = &mut self.comps[id.0] else { unreachable!() };
        let (finished, delay) = f.flipper.advance_animation(now);
        f.coll.base.message_field = f.flipper.message_field;
        if !finished {
            f.flipper.timer_id = self.timers.set(ticks, delay, id.0 as u32, cb::FLIPPER_EXPIRED);
        }
        self.flipper_show_frame(id);
    }

    /// `0x0101C178`: `TFlipper::Message`.
    fn flipper_message(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        let ticks = self.time_ticks;
        let mut new_state = code;
        let mut sound = 0;
        let mut skip_to_motion = false;
        {
            let Comp::Flipper(f) = &mut self.comps[id.0] else { unreachable!() };
            if code == 1 {
                // Control-Handler zuerst (siehe unten), Zeiten setzen
                f.flipper.frame_time = f.flipper.extend_frame_time;
                sound = f.flipper.hard_hit_sound_id;
            } else if code == 2 {
                f.flipper.frame_time = f.flipper.retract_frame_time;
                sound = f.flipper.soft_hit_sound_id;
            } else if code <= 0x3F0 {
                return 0;
            } else if code <= 0x3F3 || code == 0x3FE {
                f.flipper.frame_time = f.flipper.retract_frame_time;
                new_state = 2;
            } else if code == 0x3FC || code == 0x400 {
                if f.flipper.message_field == 0 {
                    return 0;
                }
                skip_to_motion = true;
            } else {
                return 0;
            }
        }
        if code == 1 {
            hooks.control_handler(self, 1, id);
        }
        if skip_to_motion {
            let Comp::Flipper(f) = &mut self.comps[id.0] else { unreachable!() };
            if f.flipper.timer_id != 0 {
                self.timers.kill(f.flipper.timer_id);
            }
            f.flipper.current_frame = -1;
            f.flipper.message_field = 2;
            f.coll.base.message_field = 2;
            self.flipper_timer_expired(id);
        } else {
            if sound != 0 {
                self.play_sound(hooks, sound);
            }
            let Comp::Flipper(f) = &mut self.comps[id.0] else { unreachable!() };
            if f.flipper.timer_id != 0 {
                self.timers.kill(f.flipper.timer_id);
                f.flipper.timer_id = 0;
            }
            let delay = if f.flipper.message_field == 0 {
                f64::from(f.flipper.frame_time)
            } else {
                let since = f64::from(value) - f64::from(f.flipper.edge.start_time);
                let whole = (since / f64::from(f.flipper.frame_time)).floor();
                let d = since - whole * f64::from(f.flipper.frame_time);
                if d < 0.0 { 0.0 } else { d }
            };
            f.flipper.message_field = new_state;
            f.coll.base.message_field = new_state;
            f.flipper.timer_start_time = value;
            f.flipper.timer_id = self.timers.set(ticks, delay as f32, id.0 as u32, cb::FLIPPER_EXPIRED);
        }
        let Comp::Flipper(f) = &mut self.comps[id.0] else { unreachable!() };
        f.flipper.edge.set_motion(new_state, value);
        0
    }

    // ------------------------------------------------------------------ table.c: port_draw, tilt, Timeouts

    /// `0x0101760E`: `TPinballTable::port_draw()` – jede Komponente neu zeichnen, letzte zuerst.
    pub fn port_draw(&mut self) {
        for c in self.comps.iter_mut().rev() {
            if let Comp::Flipper(FlipperComp { flipper, .. }) = c {
                flipper.edge.port_draw();
            }
        }
    }

    /// `0x01017791`: `TPinballTable::tilt(float)`.
    pub fn tilt(&mut self, hooks: &mut dyn TableHooks, time: f32) {
        if self.tilt_lock_flag || self.ball_in_sink {
            return;
        }
        self.textbox_clear(self.info_text_box);
        self.textbox_clear(self.miss_text_box);
        self.textbox_display(hooks, self.info_text_box, RC_TILT, -1.0);
        let s3 = self.sound_index3;
        self.play_sound(hooks, s3);
        self.tilt_timeout_timer = self.timers.set(self.time_ticks, TILT_TIMEOUT_SECONDS, TABLE_CALLER, cb::TABLE_TILT_TIMEOUT);

        let count = self.comps.len();
        self.message(hooks, MSG_TILT, -1.0);
        for i in 0..count {
            self.comp_message(hooks, ComponentId(i), MSG_TILT, time);
        }
        if let Some(lg) = self.light_group {
            self.comp_message(hooks, lg, LIGHTGROUP_ALL_OFF_TILT, 0.0);
        }
        self.tilt_lock_flag = true;
        hooks.table_control_handler(self, MSG_TILT);
    }

    /// `0x01017738`: `TPinballTable::tilt_timeout` – alle Baelle in den Drain.
    pub fn tilt_timeout(&mut self, hooks: &mut dyn TableHooks) {
        self.tilt_timeout_timer = 0;
        if !self.tilt_lock_flag {
            return;
        }
        let balls = self.ball_list.clone();
        for ball in balls {
            self.drain_collision(hooks, ball);
        }
    }

    /// `TDrain::Collision` (Ball faellt in den Drain): Ball zuruecksetzen, Timer, Control 63.
    fn drain_collision(&mut self, hooks: &mut dyn TableHooks, ball: ComponentId) {
        let Some(drain) = self.drain else { return };
        self.comp_message(hooks, ball, 1024, 0.0);
        let ticks = self.time_ticks;
        let Comp::Drain(d) = &mut self.comps[drain.0] else { return };
        let code = d.collision(&mut self.timers, &mut self.ball_in_sink, ticks, drain, cb::DRAIN_CALLBACK);
        hooks.control_handler(self, code, drain);
    }

    /// `0x01017467`: `TPinballTable::LightShow_timeout`.
    pub fn light_show_timeout(&mut self, hooks: &mut dyn TableHooks) {
        self.light_show_timer = 0;
        self.message(hooks, MSG_START_LIGHT_SHOW, 0.0);
    }

    /// `0x0101748B`: `TPinballTable::EndGame_timeout`.
    pub fn end_game_timeout(&mut self, hooks: &mut dyn TableHooks) {
        self.end_game_timeout_timer = 0;
        hooks.end_game(self);
        for i in (0..self.comps.len()).rev() {
            self.comp_message(hooks, ComponentId(i), MSG_GAME_OVER, 0.0);
        }
        if let Some(demo) = self.demo {
            self.comp_message(hooks, demo, MSG_GAME_OVER, 0.0);
        }
        if let Some(miss) = self.miss_text_box {
            hooks.control_handler(self, CTRL_MISSION_TEXT_EXPIRED, miss);
        }
        self.textbox_display(hooks, self.info_text_box, RC_GAME_OVER, -1.0);
    }

    /// `0x010175EF`: `TPinballTable::replay_timer_callback`.
    pub fn replay_timer_callback(&mut self) {
        self.replay_active_flag = false;
        self.replay_timer = 0;
    }

    // ------------------------------------------------------------------ table_message (table.c:560-770)

    fn broadcast_reverse(&mut self, hooks: &mut dyn TableHooks, code: i32, value: f32) {
        for i in (0..self.comps.len()).rev() {
            self.comp_message(hooks, ComponentId(i), code, value);
        }
    }

    fn display_player_banner(&mut self, hooks: &mut dyn TableHooks, player: i32) {
        let demo_active = self.demo.is_some_and(|d| self.comps[d.0].base().active_flag);
        let rc = (if demo_active { RC_PLAYER1_DEMO } else { RC_PLAYER1 }) + player;
        self.textbox_display(hooks, self.info_text_box, rc, -1.0);
    }

    fn table_reset(&mut self, hooks: &mut dyn TableHooks) {
        self.broadcast_reverse(hooks, MSG_RESET, 0.0);
        if self.replay_timer != 0 {
            self.timers.kill(self.replay_timer);
        }
        self.replay_timer = 0;
        if self.light_show_timer != 0 {
            self.timers.kill(self.light_show_timer);
            if let Some(lg) = self.light_group {
                self.comp_message(hooks, lg, LIGHTGROUP_START_GAME_1, 0.0);
            }
        }
        self.light_show_timer = 0;
        self.score_multiplier = 0;
        self.score_added = 0;
        self.score_special1 = 0;
        self.score_special2 = SCORE_SPECIAL2_DEFAULT;
        self.score_special2_flag = false;
        self.score_special3 = SCORE_SPECIAL3_DEFAULT;
        self.score_special3_flag = false;
        self.unknown_p71 = 0;
        self.extra_balls = 0;
        self.unknown_p75 = 0;
        self.ball_locked_counter = 0;
        self.multiball_flag = false;
        self.unknown_p78 = 0;
        self.replay_active_flag = false;
        self.replay_timer = 0;
        self.tilt_lock_flag = false;
    }

    fn table_clear_tilt(&mut self, hooks: &mut dyn TableHooks) {
        if let Some(lg) = self.light_group {
            self.comp_message(hooks, lg, LIGHTGROUP_RESET_ALL, 0.0);
        }
        if !self.tilt_lock_flag {
            return;
        }
        self.tilt_lock_flag = false;
        if self.tilt_timeout_timer != 0 {
            self.timers.kill(self.tilt_timeout_timer);
        }
        self.tilt_timeout_timer = 0;
    }

    fn table_start_game(&mut self, hooks: &mut dyn TableHooks) {
        if let Some(lg) = self.light_group {
            self.comp_message(hooks, lg, LIGHTGROUP_START_GAME_1, 0.0);
            self.comp_message(hooks, lg, LIGHTGROUP_START_GAME_2, 0.0);
        }
        if let Some(p) = self.plunger {
            self.comp_message(hooks, p, MSG_PLUNGER_RESET, 0.0);
        }
        self.display_player_banner(hooks, 0);
        if let Some(demo) = self.demo {
            self.comp_message(hooks, demo, MSG_NEW_GAME, 0.0);
        }
    }

    fn table_new_game(&mut self, hooks: &mut dyn TableHooks, value: f32) {
        if self.end_game_timeout_timer != 0 {
            self.timers.kill(self.end_game_timeout_timer);
            self.end_game_timeout(hooks);
            hooks.mode_change(self, 1);
        }
        if self.light_show_timer != 0 {
            // Noch in der Attract-Lichtshow: ueberspringen und sofort starten.
            self.timers.kill(self.light_show_timer);
            self.light_show_timer = 0;
            self.message(hooks, MSG_START_LIGHT_SHOW, 0.0);
            return;
        }

        self.cheats_used = 0;
        self.message(hooks, crate::components::demo::MSG_RESET, 0.0);

        if let Some(Comp::Ball(b)) = self.ball_list.first().map(|id| &mut self.comps[id.0]) {
            b.ball.position.y = 0.0;
            b.ball.position.x = 0.0;
            b.ball.position.z = BALL_START_Z;
        }

        let players = table_ftol(f64::from(value).floor()).clamp(1, 4);
        self.player_count = players;
        self.current_player = 0;
        self.cur_score_struct = self.players[0].score_struct;
        self.cur_score = 0;
        if let Some(s) = self.players[0].score_struct {
            self.scores[s].set(0);
        }

        self.score_multiplier = 0;
        for i in 1..self.player_count as usize {
            if let Some(s) = self.players[i].score_struct {
                self.scores[s].set(0);
            }
            let (maxb, eb, blc, sp3) = (self.max_ball_count, self.extra_balls, self.ball_locked_counter, self.score_special3);
            let ps = &mut self.players[i];
            ps.score = 0;
            ps.score_e9_part = 0;
            ps.ball_count = maxb;
            ps.extra_balls = eb;
            ps.ball_locked_counter = blc;
            ps.jackpot_score = sp3;
        }

        self.ball_count = self.max_ball_count;
        hooks.sound_idle();
        self.change_ball_count(self.ball_count);
        self.scores[SCORE_PLAYER_NUMBER].set(self.current_player + 1);
        self.score_update(SCORE_PLAYER_NUMBER);
        hooks.sound_idle();

        for i in self.player_count as usize..4 {
            if let Some(s) = self.players[i].score_struct {
                self.scores[s].set(-1);
            }
        }
        hooks.sound_idle();

        self.score_special3_flag = false;
        self.score_special2_flag = false;
        self.unknown_p71 = 0;
        self.textbox_clear(self.info_text_box);
        hooks.sound_idle();
        self.textbox_clear(self.miss_text_box);
        hooks.sound_idle();

        if let Some(lg) = self.light_group {
            self.comp_message(hooks, lg, LIGHTGROUP_LIGHT_SHOW, LIGHT_SHOW_ANIM_TIME);
        }
        let s1 = self.sound_index1;
        let show_time = self.play_sound(hooks, s1);
        self.light_show_timer = self.timers.set(self.time_ticks, show_time, TABLE_CALLER, cb::TABLE_LIGHTSHOW_TIMEOUT);
    }

    fn table_replay(&mut self, value: f32) {
        if self.replay_timer != 0 {
            self.timers.kill(self.replay_timer);
        }
        let secs = f64::from(value).floor() as f32;
        self.replay_timer = self.timers.set(self.time_ticks, secs, TABLE_CALLER, cb::TABLE_REPLAY_TIMER);
        self.replay_active_flag = true;
    }

    fn table_switch_player(&mut self, hooks: &mut dyn TableHooks) {
        let players = self.player_count;
        if players <= 1 {
            self.display_player_banner(hooks, 0);
            return;
        }
        let cur = self.current_player;
        let next = (cur + 1) % players;
        let np = self.players[next as usize];
        if np.ball_count <= 0 {
            return;
        }

        // aktuellen Spieler parken ...
        let cp = &mut self.players[cur as usize];
        cp.score = self.cur_score;
        cp.score_e9_part = self.cur_score_e9;
        cp.ball_count = self.ball_count;
        cp.extra_balls = self.extra_balls;
        cp.ball_locked_counter = self.ball_locked_counter;
        cp.jackpot_score = self.score_special3;

        // ... und den naechsten laden
        self.cur_score = np.score;
        self.cur_score_e9 = np.score_e9_part;
        self.ball_count = np.ball_count;
        self.extra_balls = np.extra_balls;
        self.ball_locked_counter = np.ball_locked_counter;
        self.score_special3 = np.jackpot_score;
        self.cur_score_struct = np.score_struct;
        if let Some(s) = np.score_struct {
            self.scores[s].set(self.cur_score);
            self.scores[s].dirty_flag = true;
        }

        self.change_ball_count(self.ball_count);
        self.scores[SCORE_PLAYER_NUMBER].set(next + 1);
        self.score_update(SCORE_PLAYER_NUMBER);

        for i in 0..self.comps.len() {
            self.comp_message(hooks, ComponentId(i), MSG_PLAYER_CHANGED, next as f32);
        }

        if (0..4).contains(&next) {
            self.display_player_banner(hooks, next);
        }
        self.score_special3_flag = false;
        self.score_special2_flag = false;
        self.unknown_p71 = 0;
        self.current_player = next;
    }

    fn table_game_over(&mut self, hooks: &mut dyn TableHooks) {
        let s2 = self.sound_index2;
        self.play_sound(hooks, s2);
        self.textbox_clear(self.miss_text_box);
        self.textbox_display(hooks, self.info_text_box, RC_GAME_OVER_TEXT, -1.0);
        self.end_game_timeout_timer = self.timers.set(self.time_ticks, END_GAME_DELAY, TABLE_CALLER, cb::TABLE_ENDGAME_TIMEOUT);
    }

    /// `0x010187D6`: `TPinballTable::Message(long, float)` – liefert immer `0`.
    pub fn message(&mut self, hooks: &mut dyn TableHooks, code: i32, value: f32) -> i32 {
        match code {
            MSG_FLIPPER_L_EXTEND | MSG_FLIPPER_L_RETRACT | MSG_FLIPPER_R_EXTEND | MSG_FLIPPER_R_RETRACT => {
                if !self.tilt_lock_flag {
                    let left = code == MSG_FLIPPER_L_EXTEND || code == MSG_FLIPPER_L_RETRACT;
                    let extend = code == MSG_FLIPPER_L_EXTEND || code == MSG_FLIPPER_R_EXTEND;
                    let target = if left { self.flipper_l } else { self.flipper_r };
                    if let Some(f) = target {
                        self.comp_message(hooks, f, if extend { FLIPPER_EXTEND } else { FLIPPER_RETRACT }, value);
                    }
                }
            }
            MSG_PLUNGER_PULL | MSG_PLUNGER_RELEASE => {
                if let Some(p) = self.plunger {
                    self.comp_message(hooks, p, code, value);
                }
            }
            MSG_BROADCAST_FIRST | 1009 | MSG_BROADCAST_LAST => self.broadcast_reverse(hooks, code, value),
            MSG_CLEAR_TILT => self.table_clear_tilt(hooks),
            MSG_START_LIGHT_SHOW => self.table_start_game(hooks),
            1014 => self.table_new_game(hooks, value),
            MSG_REPLAY => self.table_replay(value),
            MSG_SWITCH_PLAYER => self.table_switch_player(hooks),
            MSG_GAME_OVER => self.table_game_over(hooks),
            MSG_RESET => self.table_reset(hooks),
            _ => {}
        }
        hooks.table_control_handler(self, code);
        0
    }

    /// Ruft den Tisch-Timer-Callback `cb` (`eng_invoke_timer_cb`, nur Tisch-eigene Callbacks).
    pub fn invoke_table_timer(&mut self, hooks: &mut dyn TableHooks, callback: u32) {
        match callback {
            cb::TABLE_LIGHTSHOW_TIMEOUT => self.light_show_timeout(hooks),
            cb::TABLE_ENDGAME_TIMEOUT => self.end_game_timeout(hooks),
            cb::TABLE_REPLAY_TIMER => self.replay_timer_callback(),
            cb::TABLE_TILT_TIMEOUT => self.tilt_timeout(hooks),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn table_ftol_keeps_low_dword_and_maps_overflow_to_zero() {
        assert_eq!(table_ftol(2.7), 2);
        assert_eq!(table_ftol(-3.0), -3);
        assert_eq!(table_ftol(1e10), 0x540B_E400);
        assert_eq!(table_ftol(f64::NAN), 0);
        assert_eq!(table_ftol(1e30), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn timer_callback_ids_follow_original_enum_order() {
        assert_eq!(cb::DEMO_PLUNGER_RELEASE, 1);
        assert_eq!(cb::TABLE_LIGHTSHOW_TIMEOUT, 15);
        assert_eq!(cb::TABLE_TILT_TIMEOUT, 18);
        assert_eq!(cb::PLUNGER_BALL_FEED, 36);
        assert_eq!(cb::FLIPPER_EXPIRED, 39);
        assert_eq!(cb::normalize(TIMER_CB_TEXTBOX_EXPIRED), cb::TEXTBOX_EXPIRED);
        assert_eq!(cb::normalize(cb::BUMPER_EXPIRED), cb::BUMPER_EXPIRED);
    }
}
