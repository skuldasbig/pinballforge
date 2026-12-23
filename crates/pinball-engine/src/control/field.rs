//! Spielfeld-Regeln (`control_field.c`): Bumper, Kicker, Rollover, Rampen, Ziele, Wurmloch, Plunger, Drain.
//!
//! 1:1-Port von `control_field.c` (Schritt G3). Jede Regel ist die Rust-Entsprechung von
//! `void __stdcall Handler(long code, TPinballComponent* caller)`; `caller` ist die auslösende Komponente.

use super::core::MESSAGE_TIME;
use super::tags::{Handler, TagId};
use crate::components::base::ComponentId;
use crate::table::{Comp, Table};
use crate::table_dispatch::TableHooks;

// Codes, die die Spielfeld-Komponenten senden
const CODE_HIT: i32 = 63;
const CODE_FLIPPER_PRESSED: i32 = 1;
const CODE_GATE_OPEN: i32 = 53;
const CODE_GATE_CLOSE: i32 = 54;
const CODE_KICKER_FIRED: i32 = 60;
const CODE_GROUP_TIMER: i32 = 61;
const CODE_RAMP_HOLE: i32 = 58;
const CODE_BLOCKER_ON: i32 = 52;
const CODE_BLOCKER_TIMER: i32 = 60;
const CODE_LIGHT_TIMER_EXPIRED: i32 = 19;
const CODE_GROUP_RESET: i32 = 0;
const CODE_GROUP_ADVANCE: i32 = 41;
const CODE_FLAG_SPIN: i32 = 62;
const CODE_MULTIPLIER_MAX: i32 = 64;
const CODE_MULTIPLIER_CLEAR: i32 = 65;
const CODE_GRAVITY_WELL_READY: i32 = 64;
const CODE_PLUNGER_LAUNCHED: i32 = 1015;
const CODE_PLUNGER_RELAUNCH: i32 = 1016;
const CODE_GAME_RESET: i32 = 1024;

// Nachrichten, die die Regeln senden
const MSG_LIGHT_SET_ON: i32 = 4;
const MSG_LIGHT_ON_TIMED: i32 = 7;
const MSG_LIGHT_FLASH: i32 = 8;
const MSG_LIGHT_FLASH_TIMED: i32 = 9;
const MSG_LIGHT_SET_STATE: i32 = 11;
const MSG_LIGHT_FLASH_THEN_ON: i32 = 15;
const MSG_LIGHT_TURN_ON: i32 = 19;
const MSG_LIGHT_TURN_OFF: i32 = 20;
const MSG_LIGHTGROUP_STEP_LEFT: i32 = 24;
const MSG_LIGHTGROUP_STEP_RIGHT: i32 = 25;
const MSG_LIGHTGROUP_PULSE: i32 = 26;
const MSG_LIGHTGROUP_RESTART: i32 = 32;
const MSG_GROUP_DECREMENT: i32 = 33;
const MSG_LIGHTGROUP_RESET: i32 = 34;
const MSG_LIGHTGROUP_GET_ON: i32 = 37;
const MSG_LIGHTGROUP_GET_COUNT: i32 = 38;
const MSG_LIGHTGROUP_ANY_ON: i32 = 39;
const MSG_GROUP_ADVANCE: i32 = 41;
const MSG_GROUP_TIMEOUT: i32 = 43;
const MSG_LIGHTGROUP_STEP_DOWN: i32 = 44;
const MSG_BARGRAPH_ADD: i32 = 45;
const MSG_LIGHTGROUP_FLASH_ALL: i32 = 16;
const MSG_TARGET_RESET: i32 = 50;
const MSG_BLOCKER_OFF: i32 = 51;
const MSG_BLOCKER_ON: i32 = 52;
const MSG_GATE_OPEN: i32 = 53;
const MSG_GATE_CLOSE: i32 = 54;
const MSG_KICKOUT_EJECT: i32 = 55;
const MSG_SINK_EJECT: i32 = 56;
const MSG_BLOCKER_OFF_TIMED: i32 = 59;
const MSG_GROUP_RESET_TIMER: i32 = 48;
const MSG_GROUP_RESTART: i32 = 13;
const MSG_GROUP_RESET: i32 = 0;
const MSG_BUMPERS_INCREMENT: i32 = 12;
const MSG_BARGRAPH_GET_LEVEL: i32 = 37;
const MSG_MISSION_LAUNCHED: i32 = 67;
const MSG_MISSION_UNSELECT_CODE: i32 = 66;
const MSG_TABLE_GAME_OVER: i32 = 1022;
const MSG_TABLE_DRAIN_RESET: i32 = 1012;
const MSG_TABLE_PLUNGER_RESET: i32 = 1016;
const MSG_TABLE_SWITCH_PLAYER: i32 = 1021;
const MSG_RESET: i32 = 1024;

// rc-Strings
const RC_LANE_SCORE_FMT: i32 = 21;
const RC_RAMP_SCORE_FMT: i32 = 10;
const RC_BONUS_LANE_FMT: i32 = 3;
const RC_BONUS_LANE_MISSED: i32 = 44;
const RC_ATTACK_BUMPERS_UP: i32 = 5;
const RC_LAUNCH_BUMPERS_UP: i32 = 6;
const RC_FUEL_REFILLED: i32 = 44;
const RC_MEDAL_1: i32 = 53;
const RC_MEDAL_2: i32 = 54;
const RC_MEDAL_3: i32 = 55;
const RC_MULTIPLIER_2X: i32 = 56;
const RC_MULTIPLIER_MAX: i32 = 59;
const RC_WORMHOLE: i32 = 49;
const RC_WORMHOLE_DEST_LIT: i32 = 93;
const RC_BLACK_HOLE_FMT: i32 = 80;
const RC_GRAVITY_WELL_FMT: i32 = 81;
const RC_GRAVITY_JACKPOT_FMT: i32 = 82;
const RC_GRAVITY_WELL_READY: i32 = 45;
const RC_HYPERSPACE_FMT: i32 = 12;
const RC_HYPERSPACE_JACKPOT_FMT: i32 = 14;
const RC_HYPERSPACE_BLOCKER_FMT: i32 = 2;
const RC_HYPERSPACE_EB_FMT: i32 = 8;
const RC_DRAIN_BONUS_FMT: i32 = 94;
const RC_SHOOT_AGAIN: i32 = 95;
const RC_BALL_SAVED: i32 = 96;
const RC_PLAYER_1_SHOOT_AGAIN: i32 = 97;
const RC_HIGH_SCORE: i32 = 177;

const REBOUNDER_FLASH_SECONDS: f32 = 0.1;
const GATE_LIGHT_SECONDS: f32 = 5.0;
const GROUP_RESET_SECONDS: f32 = 60.0;
const BONUS_LANE_FUEL_SECONDS: f32 = 11.0;
const FUEL_ROLLOVER_FLASH: f32 = 0.05;
const SKILL_SHOT_FUEL_SECONDS: f32 = 11.0;
const EXTRA_BALL_FLASH_SECONDS: f32 = 55.0;
const MEDAL_EXTRA_BALL_SECONDS: f32 = 4.0;
const LIGHTGROUP_TIMEOUT_LONG: f32 = 60.0;
const LIGHTGROUP_TIMEOUT_SHORT: f32 = 30.0;
const TARGET_LIGHT_SECONDS: f32 = 2.0;
const WORMHOLE_REPLAY_SECONDS: f32 = 4.0;
const WORMHOLE_DEST_FLASH: f32 = 3.0;
const PLUNGER_PULSE_TREK: f32 = 0.2;
const PLUNGER_PULSE_SKILL: f32 = 0.25;
const HIGH_SCORE_FLASH: f32 = 3.0;
const TEXT_FOREVER: f32 = -1.0;

const BUMPER_MAX_LEVEL: i32 = 3;
const TARGET_BANK_SIZE: i32 = 3;
const MULTIPLIER_MAX: i32 = 4;
const MODE_FLAGS_BLOCKED_A: i32 = 15;
const MODE_FLAGS_BLOCKED_B: i32 = 29;
const WORMHOLE_LOCK_SCORE: i32 = 10_000;
const HYPERSPACE_JACKPOT_RESET: i32 = 20_000;
const HYPERSPACE_MIN_JACKPOT: i32 = 100_000;
const SPECIAL1_RESET: i32 = 25_000;
const SPECIAL2_RESET: i32 = 25_000;
const TRAINING_MODE: i32 = 0x20;

const BLOCKER_IDLE: i32 = 0;
const BLOCKER_UP: i32 = 1;
const BLOCKER_GOING_DOWN: i32 = 2;

/// Drei Rollover einer Bahn (`lane_bank`).
struct LaneBank {
    roll_a: TagId,
    light_a: TagId,
    roll_b: TagId,
    light_b: TagId,
    light_c: TagId,
    inc_lights: TagId,
    bumper: TagId,
    bumpers: TagId,
    level_up_rc: i32,
}

/// Drei Spotziele mit je einem Licht (`spot_bank`).
struct SpotBank {
    targ_a: TagId,
    light_a: TagId,
    targ_b: TagId,
    light_b: TagId,
    light_c: TagId,
}

const WORMHOLE_SINK_TAGS: [TagId; 3] = [TagId::v_sink1, TagId::v_sink2, TagId::v_sink3];
const WORMHOLE_LIGHT_TAGS: [TagId; 3] = [TagId::lite5, TagId::lite6, TagId::lite7];
const WORMHOLE_DEST_TAGS: [TagId; 3] = [TagId::lite4, TagId::lite2, TagId::lite3];

/// Alles, was ein verlorener Ball ausschaltet (Code 20), in der Original-Reihenfolge.
const DRAIN_LIGHTS_OFF: [TagId; 39] = [
    TagId::bmpr_inc_lights,
    TagId::ramp_bmpr_inc_lights,
    TagId::lite30,
    TagId::lite29,
    TagId::lite1,
    TagId::lite54,
    TagId::lite55,
    TagId::lite56,
    TagId::lite17,
    TagId::lite18,
    TagId::lite27,
    TagId::lite28,
    TagId::lite16,
    TagId::lite20,
    TagId::hyperspace_lights,
    TagId::lite25,
    TagId::lite26,
    TagId::lite130,
    TagId::lite19,
    TagId::worm_hole_lights,
    TagId::bsink_arrow_lights,
    TagId::l_trek_lights,
    TagId::r_trek_lights,
    TagId::lite60,
    TagId::lite59,
    TagId::lite61,
    TagId::bumper_target_lights,
    TagId::top_target_lights,
    TagId::top_circle_tgt_lights,
    TagId::ramp_tgt_lights,
    TagId::lchute_tgt_lights,
    TagId::bpr_solotgt_lights,
    TagId::lite110,
    TagId::skill_shot_lights,
    TagId::lite77,
    TagId::lite198,
    TagId::lite196,
    TagId::lite195,
    TagId::fuel_bargraph,
];

/// Alles, was ein verlorener Ball zurücksetzt (Code 1024), in der Original-Reihenfolge.
const DRAIN_RESET: [TagId; 14] = [
    TagId::attack_bumpers,
    TagId::launch_bumpers,
    TagId::v_gate1,
    TagId::v_gate2,
    TagId::v_bloc1,
    TagId::a_targ1,
    TagId::a_targ2,
    TagId::a_targ3,
    TagId::a_targ6,
    TagId::a_targ5,
    TagId::a_targ4,
    TagId::a_targ9,
    TagId::a_targ8,
    TagId::a_targ7,
];

impl Table {
    // ------------------------------------------------------------------ Hilfen

    /// `caller` als Komponente (jede Regel wird nur mit einer echten Komponente aufgerufen, wenn sie sie braucht).
    fn cid(caller: Option<ComponentId>) -> ComponentId {
        caller.expect("Regel braucht eine Komponente")
    }

    /// `scoring(ops, caller, index)`.
    fn scoring_of(&self, caller: ComponentId, index: i32) -> i32 {
        usize::try_from(index).map_or(0, |i| self.comps[caller.0].get_scoring(i))
    }

    /// `score_hit`: `AddScore(caller->get_scoring(index))`.
    fn score_hit(&mut self, caller: ComponentId, index: i32) -> i32 {
        let s = self.scoring_of(caller, index);
        self.add_score(s)
    }

    /// `TBumper::BmpIndex` der Komponente (0, falls kein Bumper).
    pub(super) fn bumper_level(&self, id: ComponentId) -> i32 {
        match &self.comps[id.0] {
            Comp::Bumper(b) => b.bmp_index,
            _ => 0,
        }
    }

    /// `(BmpIndex, FlasherActive)` des `TLight` hinter dem Tag.
    fn tag_light_state(&self, tag: TagId) -> (i32, bool) {
        let id = self.control.tag(tag).expect("Tag nicht verknüpft");
        match &self.comps[id.0] {
            Comp::Light(l) => (l.bmp_index, l.flasher_active),
            _ => (0, false),
        }
    }

    fn sink_timer_time(&self, id: ComponentId) -> f32 {
        match &self.comps[id.0] {
            Comp::Sink(s) => s.timer_time,
            _ => 0.0,
        }
    }

    fn comp_msg(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, code: i32, value: f32) -> i32 {
        self.comp_message(hooks, id, code, value)
    }

    /// Verzweigt auf die Regel-Funktion (`info->handler`).
    pub(crate) fn run_field_handler(&mut self, hooks: &mut dyn TableHooks, handler: Handler, code: i32, caller: Option<ComponentId>) {
        use Handler::*;
        match handler {
            FlipperRebounderControl1 => self.h_flipper_rebounder(hooks, code, caller, TagId::lite84),
            FlipperRebounderControl2 => self.h_flipper_rebounder(hooks, code, caller, TagId::lite85),
            RebounderControl => {
                if code == CODE_HIT {
                    self.score_hit(Self::cid(caller), 0);
                }
            }
            BumperControl => {
                if code == CODE_HIT {
                    let c = Self::cid(caller);
                    let level = self.bumper_level(c);
                    self.score_hit(c, level);
                }
            }
            BumperGroupControl => self.h_bumper_group(hooks, code, caller),
            LeftKickerControl => self.h_kicker(hooks, code, TagId::v_gate1),
            RightKickerControl => self.h_kicker(hooks, code, TagId::v_gate2),
            LeftKickerGateControl => self.h_kicker_gate(hooks, code, TagId::lite30, TagId::lite196),
            RightKickerGateControl => self.h_kicker_gate(hooks, code, TagId::lite29, TagId::lite195),
            LeftFlipperControl => self.h_flipper(hooks, code, MSG_LIGHTGROUP_STEP_LEFT),
            RightFlipperControl => self.h_flipper(hooks, code, MSG_LIGHTGROUP_STEP_RIGHT),
            DeploymentChuteToEscapeChuteOneWayControl => self.h_chute_to_escape(hooks, code, caller),
            DeploymentChuteToTableOneWayControl => {
                if code == CODE_HIT {
                    self.tag_msg(hooks, TagId::skill_shot_lights, MSG_LIGHT_TURN_OFF, 0.0);
                }
            }
            DrainBallBlockerControl => self.h_drain_blocker(hooks, code, caller),
            LaunchRampControl => self.h_launch_ramp(hooks, code, caller),
            LaunchRampHoleControl => {
                if code == CODE_RAMP_HOLE {
                    self.tag_msg(hooks, TagId::lite54, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
                }
            }
            SpaceWarpRolloverControl => {
                if code == CODE_HIT {
                    self.tag_msg(hooks, TagId::lite27, MSG_LIGHT_TURN_ON, 0.0);
                    self.tag_msg(hooks, TagId::lite28, MSG_LIGHT_TURN_ON, 0.0);
                }
            }
            ReentryLanesRolloverControl => self.h_reentry_lanes(hooks, code, caller),
            LaunchLanesRolloverControl => {
                if code == CODE_HIT {
                    let bank = LaneBank {
                        roll_a: TagId::a_roll112,
                        light_a: TagId::lite171,
                        roll_b: TagId::a_roll111,
                        light_b: TagId::lite170,
                        light_c: TagId::lite169,
                        inc_lights: TagId::ramp_bmpr_inc_lights,
                        bumper: TagId::a_bump5,
                        bumpers: TagId::launch_bumpers,
                        level_up_rc: RC_LAUNCH_BUMPERS_UP,
                    };
                    self.lane_rollover(hooks, Self::cid(caller), &bank);
                }
            }
            OutLaneRolloverControl => self.h_out_lane(hooks, code, caller),
            ReturnLaneRolloverControl => self.h_return_lane(hooks, code, caller),
            BonusLaneRolloverControl => self.h_bonus_lane(hooks, code, caller),
            FuelRollover1Control => self.fuel_rollover(hooks, code, caller, TagId::literoll179, 1),
            FuelRollover2Control => self.fuel_rollover(hooks, code, caller, TagId::literoll180, 3),
            FuelRollover3Control => self.fuel_rollover(hooks, code, caller, TagId::literoll181, 5),
            FuelRollover4Control => self.fuel_rollover(hooks, code, caller, TagId::literoll182, 7),
            FuelRollover5Control => self.fuel_rollover(hooks, code, caller, TagId::literoll183, 9),
            FuelRollover6Control => self.fuel_rollover(hooks, code, caller, TagId::literoll184, 11),
            SkillShotGate1Control => self.h_skill_gate1(hooks, code),
            SkillShotGate2Control => self.skill_shot_gate(hooks, code, TagId::lite68),
            SkillShotGate3Control => self.skill_shot_gate(hooks, code, TagId::lite69),
            SkillShotGate4Control => self.skill_shot_gate(hooks, code, TagId::lite131),
            SkillShotGate5Control => self.skill_shot_gate(hooks, code, TagId::lite132),
            SkillShotGate6Control => self.skill_shot_gate(hooks, code, TagId::lite133),
            ExtraBallLightControl => self.h_extra_ball_light(hooks, code),
            HyperspaceLightGroupControl => self.countdown_light_group(hooks, code, caller, LIGHTGROUP_TIMEOUT_LONG),
            JackpotLightControl => {
                if code == CODE_KICKER_FIRED {
                    self.score_special3_flag = false;
                }
            }
            BonusLightControl => {
                if code == CODE_KICKER_FIRED {
                    self.score_special2_flag = false;
                }
            }
            BoosterTargetControl => self.h_booster_target(hooks, code, caller),
            MedalLightGroupControl => self.countdown_light_group(hooks, code, caller, LIGHTGROUP_TIMEOUT_SHORT),
            MultiplierLightGroupControl => self.h_multiplier_light_group(hooks, code, caller),
            FuelSpotTargetControl => self.h_fuel_spot_target(hooks, code, caller),
            MissionSpotTargetControl => self.h_mission_spot_target(hooks, code, caller),
            LeftHazardSpotTargetControl => {
                let bank = SpotBank {
                    targ_a: TagId::a_targ16,
                    light_a: TagId::lite104,
                    targ_b: TagId::a_targ17,
                    light_b: TagId::lite105,
                    light_c: TagId::lite106,
                };
                self.hazard_spot_target(hooks, code, caller, &bank, TagId::lchute_tgt_lights, TagId::v_gate1);
            }
            RightHazardSpotTargetControl => {
                let bank = SpotBank {
                    targ_a: TagId::a_targ19,
                    light_a: TagId::lite107,
                    targ_b: TagId::a_targ20,
                    light_b: TagId::lite108,
                    light_c: TagId::lite109,
                };
                self.hazard_spot_target(hooks, code, caller, &bank, TagId::bpr_solotgt_lights, TagId::v_gate2);
            }
            FlagControl => {
                if code == CODE_FLAG_SPIN {
                    self.control_advance_worm_hole_destination(hooks, 0);
                } else if code == CODE_HIT {
                    let idx = i32::from(self.light_on(TagId::lite20));
                    self.score_hit(Self::cid(caller), idx);
                }
            }
            MedalTargetControl => self.h_medal_target(hooks, code, caller),
            MultiplierTargetControl => self.h_multiplier_target(hooks, code, caller),
            WormHoleControl => self.h_worm_hole(hooks, code, caller),
            WormHoleDestinationControl => self.h_worm_hole_destination(hooks, code, caller),
            BlackHoleKickoutControl => self.h_black_hole(hooks, code, caller),
            GravityWellKickoutControl => {
                let jackpot = caller.map_or(0, |c| c.0 as i32 + 1);
                self.gravity_well_kickout_control(hooks, code, caller, jackpot);
            }
            ShootAgainLightControl => self.h_shoot_again(hooks, code, caller),
            EscapeChuteSinkControl => {
                if code == CODE_HIT {
                    let c = Self::cid(caller);
                    let t = self.sink_timer_time(c);
                    self.comp_msg(hooks, c, MSG_SINK_EJECT, t);
                }
            }
            HyperspaceKickOutControl => self.h_hyperspace_kickout(hooks, code, caller),
            PlungerControl => self.h_plunger(hooks, code),
            BallDrainControl => self.h_ball_drain(hooks, code),
        }
    }

    // ------------------------------------------------------------------ 3.10.5a: Bumper, Kicker, Rebounder, Flipper

    fn h_flipper_rebounder(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>, light: TagId) {
        if code != CODE_HIT {
            return;
        }
        self.tag_msg(hooks, light, MSG_LIGHT_FLASH_TIMED, REBOUNDER_FLASH_SECONDS);
        self.score_hit(Self::cid(caller), 0);
    }

    fn h_bumper_group(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        let c = Self::cid(caller);
        let active = self.bumper_level(c);
        if code != CODE_GROUP_TIMER || active == 0 {
            return;
        }
        self.comp_msg(hooks, c, MSG_GROUP_RESET_TIMER, GROUP_RESET_SECONDS);
        self.comp_msg(hooks, c, MSG_GROUP_RESTART, 0.0);
    }

    fn h_kicker(&mut self, hooks: &mut dyn TableHooks, code: i32, gate: TagId) {
        if code == CODE_KICKER_FIRED {
            self.tag_msg(hooks, gate, MSG_GATE_CLOSE, 0.0);
        }
    }

    fn h_kicker_gate(&mut self, hooks: &mut dyn TableHooks, code: i32, gate_light: TagId, arrow_light: TagId) {
        if code == CODE_GATE_OPEN {
            self.tag_msg(hooks, gate_light, MSG_LIGHT_FLASH_THEN_ON, GATE_LIGHT_SECONDS);
            self.tag_msg(hooks, arrow_light, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
        } else if code == CODE_GATE_CLOSE {
            self.tag_msg(hooks, gate_light, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, arrow_light, MSG_LIGHT_TURN_OFF, 0.0);
        }
    }

    fn h_flipper(&mut self, hooks: &mut dyn TableHooks, code: i32, step_msg: i32) {
        if code == CODE_FLIPPER_PRESSED {
            self.tag_msg(hooks, TagId::bmpr_inc_lights, step_msg, 0.0);
            self.tag_msg(hooks, TagId::ramp_bmpr_inc_lights, step_msg, 0.0);
        }
    }

    // ------------------------------------------------------------------ 3.10.5b: Bahnen, Rollover, Rutschen, Rampen

    fn h_chute_to_escape(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        let lit = self.tag_msg(hooks, TagId::skill_shot_lights, MSG_LIGHTGROUP_GET_ON, 0.0);
        if lit == 0 {
            return;
        }
        self.tag_sound_play(hooks, TagId::soundwave3);
        let s = self.scoring_of(Self::cid(caller), lit - 1);
        let score = self.add_score(s);
        self.show_info_int(hooks, RC_LANE_SCORE_FMT, score, MESSAGE_TIME);
        if !self.light_on(TagId::lite56) {
            self.reset_trek_lights(hooks);
        }
        self.tag_msg(hooks, TagId::skill_shot_lights, MSG_LIGHTGROUP_STEP_DOWN, 1.0);
    }

    /// `reset_trek_lights` (`control_internal.h`).
    pub(super) fn reset_trek_lights(&mut self, hooks: &mut dyn TableHooks) {
        self.tag_msg(hooks, TagId::l_trek_lights, MSG_LIGHTGROUP_RESET, 0.0);
        self.tag_msg(hooks, TagId::l_trek_lights, MSG_LIGHT_TURN_OFF, 0.0);
        self.tag_msg(hooks, TagId::r_trek_lights, MSG_LIGHTGROUP_RESET, 0.0);
        self.tag_msg(hooks, TagId::r_trek_lights, MSG_LIGHT_TURN_OFF, 0.0);
    }

    fn h_drain_blocker(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        let c = Self::cid(caller);
        let (on, off) = match &self.comps[c.0] {
            Comp::Blocker(b) => (b.turn_on_time, b.turn_off_time),
            _ => (0, 0),
        };
        if code == CODE_BLOCKER_ON {
            self.comps[c.0].base_mut().message_field = BLOCKER_UP;
            self.comp_msg(hooks, c, MSG_BLOCKER_ON, on as f32);
            self.tag_msg(hooks, TagId::lite1, MSG_LIGHT_FLASH_TIMED, on as f32);
        } else if code == CODE_BLOCKER_TIMER {
            if self.comps[c.0].base().message_field == BLOCKER_UP {
                self.comps[c.0].base_mut().message_field = BLOCKER_GOING_DOWN;
                self.comp_msg(hooks, c, MSG_BLOCKER_OFF_TIMED, off as f32);
                self.tag_msg(hooks, TagId::lite1, MSG_LIGHT_ON_TIMED, off as f32);
            } else {
                self.comps[c.0].base_mut().message_field = BLOCKER_IDLE;
                self.comp_msg(hooks, c, MSG_BLOCKER_OFF, 0.0);
            }
        }
    }

    fn h_launch_ramp(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        let mut lit = 0u32;
        if self.light_on(TagId::lite54) {
            lit = 1;
            let s1 = self.score_special1;
            let score = self.control_special_add_score(s1);
            self.show_info_int(hooks, RC_RAMP_SCORE_FMT, score, MESSAGE_TIME);
        }
        if self.light_on(TagId::lite55) {
            lit |= 2;
        }
        if self.light_on(TagId::lite56) {
            lit |= 4;
        }
        let sound = if lit == 0 {
            self.score_hit(Self::cid(caller), 0);
            TagId::soundwave30
        } else if lit == 1 {
            TagId::soundwave21
        } else if lit <= 3 {
            TagId::soundwave23
        } else {
            TagId::soundwave24
        };
        self.tag_sound_play(hooks, sound);
    }

    fn lane_rollover(&mut self, hooks: &mut dyn TableHooks, caller: ComponentId, bank: &LaneBank) {
        let light_tag = if self.control.tag(bank.roll_a) == Some(caller) {
            bank.light_a
        } else if self.control.tag(bank.roll_b) == Some(caller) {
            bank.light_b
        } else {
            bank.light_c
        };
        let (bmp, flasher) = self.tag_light_state(light_tag);
        if !flasher {
            if bmp != 0 {
                self.tag_msg(hooks, light_tag, MSG_LIGHT_TURN_OFF, 0.0);
            } else {
                self.tag_msg(hooks, light_tag, MSG_LIGHT_TURN_ON, 0.0);
                let on = self.tag_msg(hooks, bank.inc_lights, MSG_LIGHTGROUP_GET_ON, 0.0);
                let count = self.tag_msg(hooks, bank.inc_lights, MSG_LIGHTGROUP_GET_COUNT, 0.0);
                if on == count {
                    self.tag_msg(hooks, bank.inc_lights, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
                    self.tag_msg(hooks, bank.inc_lights, MSG_GROUP_RESET, 0.0);
                    let bumper = self.control.tag(bank.bumper).expect("Bumper-Tag");
                    if self.bumper_level(bumper) < BUMPER_MAX_LEVEL {
                        self.tag_msg(hooks, bank.bumpers, MSG_BUMPERS_INCREMENT, 0.0);
                        self.show_info(hooks, bank.level_up_rc, MESSAGE_TIME);
                    }
                    self.tag_msg(hooks, bank.bumpers, MSG_GROUP_RESET_TIMER, GROUP_RESET_SECONDS);
                }
            }
        }
        self.score_hit(caller, 0);
    }

    fn h_reentry_lanes(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        let bank = LaneBank {
            roll_a: TagId::a_roll3,
            light_a: TagId::lite8,
            roll_b: TagId::a_roll2,
            light_b: TagId::lite9,
            light_c: TagId::lite10,
            inc_lights: TagId::bmpr_inc_lights,
            bumper: TagId::a_bump1,
            bumpers: TagId::attack_bumpers,
            level_up_rc: RC_ATTACK_BUMPERS_UP,
        };
        if code != CODE_HIT {
            return;
        }
        if !self.light_on(TagId::lite56) && self.tag_msg(hooks, TagId::l_trek_lights, MSG_LIGHTGROUP_ANY_ON, 0.0) != 0 {
            self.reset_trek_lights(hooks);
        }
        self.lane_rollover(hooks, Self::cid(caller), &bank);
    }

    fn h_out_lane(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        if self.light_on(TagId::lite17) || self.light_on(TagId::lite18) {
            self.control_add_extra_ball(hooks, MESSAGE_TIME);
            self.tag_msg(hooks, TagId::lite17, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, TagId::lite18, MSG_LIGHT_TURN_OFF, 0.0);
        } else {
            self.tag_sound_play(hooks, TagId::soundwave26);
        }
        let (gate_light, arrow_light) =
            if self.control.tag(TagId::a_roll4) == Some(c) { (TagId::lite30, TagId::lite196) } else { (TagId::lite29, TagId::lite195) };
        if self.light_on(gate_light) {
            self.tag_msg(hooks, gate_light, MSG_LIGHT_SET_ON, 0.0);
            self.tag_msg(hooks, arrow_light, MSG_LIGHT_SET_ON, 0.0);
        }
        self.score_hit(c, 0);
    }

    fn h_return_lane(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        let light = if self.control.tag(TagId::a_roll6) == Some(c) {
            TagId::lite27
        } else if self.control.tag(TagId::a_roll7) == Some(c) {
            TagId::lite28
        } else {
            return;
        };
        let mut index = 0;
        if self.light_on(light) {
            self.tag_msg(hooks, TagId::lite59, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, light, MSG_LIGHT_TURN_OFF, 0.0);
            index = 1;
        }
        self.score_hit(c, index);
    }

    fn h_bonus_lane(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        if self.light_on(TagId::lite16) {
            let s2 = self.score_special2;
            let score = self.control_special_add_score(s2);
            self.show_info_int(hooks, RC_BONUS_LANE_FMT, score, MESSAGE_TIME);
            self.tag_msg(hooks, TagId::lite16, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_sound_play(hooks, TagId::soundwave50);
        } else {
            self.score_hit(Self::cid(caller), 0);
            self.tag_sound_play(hooks, TagId::soundwave25);
            self.show_info(hooks, RC_BONUS_LANE_MISSED, MESSAGE_TIME);
        }
        self.tag_msg(hooks, TagId::fuel_bargraph, MSG_BARGRAPH_ADD, BONUS_LANE_FUEL_SECONDS);
    }

    // ------------------------------------------------------------------ 3.10.5c: Treibstoff-Rollover & Skill-Shot-Tore

    fn fuel_rollover(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>, light: TagId, level: i32) {
        if code != CODE_HIT {
            return;
        }
        if self.tag_msg(hooks, TagId::fuel_bargraph, MSG_BARGRAPH_GET_LEVEL, 0.0) > level {
            self.tag_msg(hooks, light, MSG_LIGHT_FLASH, FUEL_ROLLOVER_FLASH);
        } else {
            self.tag_msg(hooks, TagId::fuel_bargraph, MSG_BARGRAPH_ADD, level as f32);
            self.show_info(hooks, RC_FUEL_REFILLED, MESSAGE_TIME);
        }
        self.score_hit(Self::cid(caller), 0);
    }

    fn h_skill_gate1(&mut self, hooks: &mut dyn TableHooks, code: i32) {
        if code != CODE_HIT {
            return;
        }
        self.tag_msg(hooks, TagId::lite200, MSG_LIGHT_FLASH_TIMED, GATE_LIGHT_SECONDS);
        if !self.light_on(TagId::lite67) {
            return;
        }
        self.tag_msg(hooks, TagId::skill_shot_lights, MSG_LIGHTGROUP_RESET, 0.0);
        self.tag_msg(hooks, TagId::skill_shot_lights, MSG_LIGHT_TURN_OFF, 0.0);
        self.tag_msg(hooks, TagId::lite67, MSG_LIGHT_TURN_ON, 0.0);
        self.tag_msg(hooks, TagId::lite54, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
        self.tag_msg(hooks, TagId::lite25, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
        self.tag_msg(hooks, TagId::fuel_bargraph, MSG_BARGRAPH_ADD, SKILL_SHOT_FUEL_SECONDS);
        self.tag_sound_play(hooks, TagId::soundwave14_2);
    }

    fn skill_shot_gate(&mut self, hooks: &mut dyn TableHooks, code: i32, light: TagId) {
        if code == CODE_HIT && self.light_on(TagId::lite67) {
            self.tag_msg(hooks, light, MSG_LIGHT_TURN_ON, 0.0);
            self.tag_sound_play(hooks, TagId::soundwave14_2);
        }
    }

    // ------------------------------------------------------------------ 3.10.5d: Ziele, Flaggen, Lichtgruppen

    fn h_extra_ball_light(&mut self, hooks: &mut dyn TableHooks, code: i32) {
        if code == CODE_LIGHT_TIMER_EXPIRED {
            self.tag_msg(hooks, TagId::lite17, MSG_LIGHT_FLASH_TIMED, EXTRA_BALL_FLASH_SECONDS);
            self.tag_msg(hooks, TagId::lite18, MSG_LIGHT_FLASH_TIMED, EXTRA_BALL_FLASH_SECONDS);
            self.control.extra_ball_armed = 1;
        } else if code == CODE_KICKER_FIRED && self.control.extra_ball_armed != 0 {
            self.tag_msg(hooks, TagId::lite17, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
            self.tag_msg(hooks, TagId::lite18, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
            self.control.extra_ball_armed = 0;
        }
    }

    /// Lichtgruppe, die herunterzählt: jeder Timer-Tick nimmt ein Licht weg.
    fn countdown_light_group(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>, timeout: f32) {
        let c = Self::cid(caller);
        if code == CODE_GROUP_RESET {
            self.comp_msg(hooks, c, MSG_GROUP_RESET, 0.0);
        } else if code == CODE_GROUP_ADVANCE {
            self.comp_msg(hooks, c, MSG_GROUP_ADVANCE, TARGET_LIGHT_SECONDS);
            self.comp_msg(hooks, c, MSG_GROUP_TIMEOUT, timeout);
        } else if code == CODE_GROUP_TIMER {
            self.comp_msg(hooks, c, MSG_GROUP_DECREMENT, 0.0);
            if self.comp_msg(hooks, c, MSG_LIGHTGROUP_GET_ON, 0.0) != 0 {
                self.comp_msg(hooks, c, MSG_GROUP_TIMEOUT, timeout);
            }
        }
    }

    /// Markiert das Ziel des Aufrufers als getroffen; `true`, sobald alle drei der Bank getroffen sind.
    fn target_bank_hit(&mut self, caller: ComponentId, bank: &[TagId; 3]) -> bool {
        self.comps[caller.0].base_mut().message_field = 1;
        let hit: i32 = bank.iter().map(|&t| self.tag_state(t)).sum();
        hit == TARGET_BANK_SIZE
    }

    /// Stellt die Ziele der Bank wieder auf, in der angegebenen Reihenfolge.
    fn target_bank_reset(&mut self, hooks: &mut dyn TableHooks, order: &[TagId; 3]) {
        for &t in order {
            self.set_tag_state(t, 0);
            self.tag_msg(hooks, t, MSG_TARGET_RESET, 0.0);
        }
    }

    fn h_booster_target(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        const BANK: [TagId; 3] = [TagId::a_targ1, TagId::a_targ2, TagId::a_targ3];
        let c = Self::cid(caller);
        if code != CODE_HIT || self.comps[c.0].base().message_field != 0 {
            return;
        }
        if !self.target_bank_hit(c, &BANK) {
            self.score_hit(c, 0);
            return;
        }
        let mut sound = TagId::soundwave48;
        let mut award = true;
        if !self.light_on(TagId::lite61) {
            let mode = self.tag_state(TagId::lite198);
            if mode == MODE_FLAGS_BLOCKED_A || mode == MODE_FLAGS_BLOCKED_B {
                award = false;
            } else {
                self.control_set_flag_lights(hooks);
                sound = TagId::soundwave47;
            }
        } else if !self.light_on(TagId::lite60) {
            self.control_set_jackpot(hooks);
            sound = TagId::soundwave45;
        } else if !self.light_on(TagId::lite59) {
            self.control_set_bonus(hooks);
            sound = TagId::soundwave46;
        } else if !self.light_on(TagId::lite58) {
            self.control_set_bonus_hold(hooks);
        } else {
            self.score_hit(c, 1);
        }
        if award {
            self.tag_sound_play(hooks, sound);
        }
        self.target_bank_reset(hooks, &BANK);
        self.score_hit(c, 1);
    }

    fn h_multiplier_light_group(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        let c = Self::cid(caller);
        match code {
            CODE_GROUP_TIMER => {
                if self.score_multiplier != 0 {
                    self.score_multiplier -= 1;
                }
                self.comp_msg(hooks, c, MSG_GROUP_DECREMENT, 0.0);
                if self.comp_msg(hooks, c, MSG_LIGHTGROUP_GET_ON, 0.0) != 0 {
                    self.comp_msg(hooks, c, MSG_GROUP_TIMEOUT, LIGHTGROUP_TIMEOUT_SHORT);
                }
            }
            CODE_MULTIPLIER_MAX => {
                self.score_multiplier = MULTIPLIER_MAX;
                self.comp_msg(hooks, c, MSG_LIGHT_TURN_ON, 0.0);
                self.comp_msg(hooks, c, MSG_GROUP_TIMEOUT, LIGHTGROUP_TIMEOUT_SHORT);
                self.show_info(hooks, RC_MULTIPLIER_MAX, MESSAGE_TIME);
            }
            CODE_MULTIPLIER_CLEAR => {
                self.score_multiplier = 0;
                self.comp_msg(hooks, c, MSG_LIGHT_TURN_OFF, 0.0);
                self.comp_msg(hooks, c, MSG_GROUP_TIMEOUT, -1.0);
            }
            _ => self.countdown_light_group(hooks, code, caller, LIGHTGROUP_TIMEOUT_SHORT),
        }
    }

    /// `spot_light`: Licht und Bit des getroffenen Ziels der Bank.
    fn spot_light(&self, caller: ComponentId, bank: &SpotBank) -> (TagId, i32) {
        if self.control.tag(bank.targ_a) == Some(caller) {
            (bank.light_a, 1)
        } else if self.control.tag(bank.targ_b) == Some(caller) {
            (bank.light_b, 2)
        } else {
            (bank.light_c, 4)
        }
    }

    fn h_fuel_spot_target(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        let bank = SpotBank {
            targ_a: TagId::a_targ10,
            light_a: TagId::lite70,
            targ_b: TagId::a_targ11,
            light_b: TagId::lite71,
            light_c: TagId::lite72,
        };
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        let (light, _) = self.spot_light(c, &bank);
        self.tag_msg(hooks, light, MSG_LIGHT_FLASH_THEN_ON, TARGET_LIGHT_SECONDS);
        self.score_hit(c, 0);
        if self.tag_msg(hooks, TagId::top_circle_tgt_lights, MSG_LIGHTGROUP_GET_ON, 0.0) == TARGET_BANK_SIZE {
            self.tag_msg(hooks, TagId::top_circle_tgt_lights, MSG_LIGHTGROUP_FLASH_ALL, TARGET_LIGHT_SECONDS);
            self.tag_msg(hooks, TagId::fuel_bargraph, MSG_BARGRAPH_ADD, SKILL_SHOT_FUEL_SECONDS);
            self.tag_sound_play(hooks, TagId::soundwave25);
            self.show_info(hooks, RC_FUEL_REFILLED, MESSAGE_TIME);
        } else {
            self.tag_sound_play(hooks, TagId::soundwave49D);
        }
    }

    /// `spot_hit`: merkt das getroffene Ziel als Bit im ersten Licht der Bank.
    fn spot_hit(&mut self, hooks: &mut dyn TableHooks, caller: ComponentId, bank: &SpotBank) {
        let (light, bit) = self.spot_light(caller, bank);
        let s = self.tag_state(bank.light_a);
        self.set_tag_state(bank.light_a, s | bit);
        self.tag_msg(hooks, light, MSG_LIGHT_FLASH_THEN_ON, TARGET_LIGHT_SECONDS);
    }

    fn h_mission_spot_target(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        let bank = SpotBank {
            targ_a: TagId::a_targ13,
            light_a: TagId::lite101,
            targ_b: TagId::a_targ14,
            light_b: TagId::lite102,
            light_c: TagId::lite103,
        };
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        self.spot_hit(hooks, c, &bank);
        let steady = self.light_on(TagId::lite198) && !self.tag_light_state(TagId::lite198).1;
        self.tag_sound_play(hooks, if steady { TagId::soundwave49D } else { TagId::soundwave52 });
        self.score_hit(c, 0);
        if self.tag_msg(hooks, TagId::ramp_tgt_lights, MSG_LIGHTGROUP_GET_ON, 0.0) == TARGET_BANK_SIZE {
            self.tag_msg(hooks, TagId::ramp_tgt_lights, MSG_LIGHTGROUP_FLASH_ALL, TARGET_LIGHT_SECONDS);
        }
    }

    fn hazard_spot_target(
        &mut self,
        hooks: &mut dyn TableHooks,
        code: i32,
        caller: Option<ComponentId>,
        bank: &SpotBank,
        lights: TagId,
        gate: TagId,
    ) {
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        self.spot_hit(hooks, c, bank);
        self.score_hit(c, 0);
        if self.tag_msg(hooks, lights, MSG_LIGHTGROUP_GET_ON, 0.0) == TARGET_BANK_SIZE {
            self.tag_sound_play(hooks, TagId::soundwave14);
            self.tag_msg(hooks, gate, MSG_GATE_OPEN, 0.0);
            self.tag_msg(hooks, lights, MSG_LIGHTGROUP_FLASH_ALL, TARGET_LIGHT_SECONDS);
        } else {
            self.tag_sound_play(hooks, TagId::soundwave49D);
        }
    }

    fn h_medal_target(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        const BANK: [TagId; 3] = [TagId::a_targ6, TagId::a_targ5, TagId::a_targ4];
        let c = Self::cid(caller);
        if code != CODE_HIT || self.comps[c.0].base().message_field != 0 {
            return;
        }
        if !self.target_bank_hit(c, &BANK) {
            self.score_hit(c, 0);
            return;
        }
        let group = self.control.tag(TagId::bumper_target_lights);
        self.run_field_handler(hooks, Handler::MedalLightGroupControl, CODE_GROUP_ADVANCE, group);
        match self.tag_msg(hooks, TagId::bumper_target_lights, MSG_LIGHTGROUP_GET_ON, 0.0) {
            1 => {
                self.score_hit(c, 1);
                self.show_info(hooks, RC_MEDAL_1, MESSAGE_TIME);
            }
            2 => {
                self.score_hit(c, 2);
                self.show_info(hooks, RC_MEDAL_2, MESSAGE_TIME);
            }
            _ => {
                self.show_info(hooks, RC_MEDAL_3, MESSAGE_TIME);
                self.control_add_extra_ball(hooks, MEDAL_EXTRA_BALL_SECONDS);
            }
        }
        self.target_bank_reset(hooks, &BANK);
    }

    fn h_multiplier_target(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        const BANK: [TagId; 3] = [TagId::a_targ9, TagId::a_targ8, TagId::a_targ7];
        let c = Self::cid(caller);
        if code != CODE_HIT || self.comps[c.0].base().message_field != 0 {
            return;
        }
        if !self.target_bank_hit(c, &BANK) {
            self.score_hit(c, 0);
            return;
        }
        self.score_hit(c, 1);
        let group = self.control.tag(TagId::top_target_lights);
        self.run_field_handler(hooks, Handler::MultiplierLightGroupControl, CODE_GROUP_ADVANCE, group);
        let mut lit = self.tag_msg(hooks, TagId::top_target_lights, MSG_LIGHTGROUP_GET_ON, 0.0);
        if !(1..=MULTIPLIER_MAX - 1).contains(&lit) {
            lit = MULTIPLIER_MAX;
        }
        self.score_multiplier = lit;
        self.show_info(hooks, RC_MULTIPLIER_2X + lit - 1, MESSAGE_TIME);
        self.target_bank_reset(hooks, &BANK);
    }

    // ------------------------------------------------------------------ 3.10.5e: Wurmloch, Kickouts, Plunger, Drain

    /// Beleuchtet den Weg ab Wurmloch `index` und wirft die Kugel dort aus.
    fn wormhole_eject(&mut self, hooks: &mut dyn TableHooks, sink: ComponentId, index: usize) {
        let t = self.sink_timer_time(sink);
        self.tag_msg(hooks, WORMHOLE_LIGHT_TAGS[index], MSG_LIGHTGROUP_FLASH_ALL, t);
        self.tag_msg(hooks, WORMHOLE_DEST_TAGS[index], MSG_LIGHT_SET_STATE, (2 - index as i32) as f32);
        self.tag_msg(hooks, WORMHOLE_DEST_TAGS[index], MSG_LIGHTGROUP_FLASH_ALL, t);
        self.tag_msg(hooks, WORMHOLE_SINK_TAGS[index], MSG_SINK_EJECT, t);
    }

    fn h_worm_hole(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        let hole: i32 = if self.control.tag(TagId::v_sink1) == Some(c) {
            1
        } else if self.control.tag(TagId::v_sink2) == Some(c) {
            2
        } else {
            3
        };
        let dest = self.tag_state(TagId::lite4);
        if dest == 0 {
            self.score_hit(c, 0);
            self.wormhole_eject(hooks, c, (hole - 1) as usize);
            self.show_info(hooks, RC_WORMHOLE, MESSAGE_TIME);
            return;
        }
        self.set_tag_state(TagId::lite4, 0);
        self.tag_msg(hooks, TagId::worm_hole_lights, MSG_LIGHT_TURN_OFF, 0.0);
        self.tag_msg(hooks, TagId::bsink_arrow_lights, MSG_LIGHT_TURN_OFF, 0.0);
        self.tag_msg(hooks, TagId::lite110, MSG_LIGHT_TURN_OFF, 0.0);
        if dest != hole {
            self.score_hit(c, 2);
            self.wormhole_eject(hooks, c, (dest - 1) as usize);
            self.show_info(hooks, RC_WORMHOLE, MESSAGE_TIME);
        } else if self.multiball_flag {
            self.control_bump_ball_sink_lock(hooks);
            self.add_score(WORMHOLE_LOCK_SCORE);
        } else {
            self.show_info(hooks, RC_WORMHOLE, MESSAGE_TIME);
            self.control_set_replay(hooks, WORMHOLE_REPLAY_SECONDS);
            self.score_hit(c, 1);
            self.wormhole_eject(hooks, c, (hole - 1) as usize);
        }
    }

    fn h_worm_hole_destination(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        if !self.light_on(TagId::lite110) {
            self.tag_msg(hooks, TagId::lite110, MSG_LIGHT_FLASH_THEN_ON, WORMHOLE_DEST_FLASH);
            self.show_info(hooks, RC_WORMHOLE_DEST_LIT, MESSAGE_TIME);
        }
        self.score_hit(Self::cid(caller), 0);
        self.control_advance_worm_hole_destination(hooks, 1);
    }

    fn h_black_hole(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        let score = self.score_hit(c, 0);
        self.show_info_int(hooks, RC_BLACK_HOLE_FMT, score, MESSAGE_TIME);
        self.comp_msg(hooks, c, MSG_KICKOUT_EJECT, TEXT_FOREVER);
    }

    /// `0x0100DD7A`: der Gravitationsbrunnen (`a_kout1`); Code 64 ("bereit") trägt den Jackpot in `jackpot`
    /// (im Original steht er statt des Zeigers in `caller`).
    pub fn gravity_well_kickout_control(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>, jackpot: i32) {
        if code == CODE_HIT {
            let c = Self::cid(caller);
            let score = self.score_hit(c, 0);
            self.show_info_int(hooks, RC_GRAVITY_WELL_FMT, score, MESSAGE_TIME);
            self.tag_msg(hooks, TagId::lite62, MSG_LIGHT_TURN_OFF, 0.0);
            self.comps[c.0].base_mut().active_flag = false;
            let eject = self.tag_sound_play(hooks, TagId::soundwave7);
            self.comp_msg(hooks, c, MSG_KICKOUT_EJECT, eject);
        } else if code == CODE_GRAVITY_WELL_READY {
            if jackpot == 0 {
                let format = hooks.rc_string(RC_GRAVITY_WELL_READY);
                let text = super::core::c_format(&format, super::core::FormatArg::None);
                let tb = self.control.tag(TagId::info_text_box);
                self.textbox_display_text(tb, &text, MESSAGE_TIME);
            } else {
                self.show_info_int(hooks, RC_GRAVITY_JACKPOT_FMT, jackpot, MESSAGE_TIME);
            }
            self.tag_msg(hooks, TagId::lite62, MSG_LIGHT_SET_ON, 0.0);
            let kout = self.control.tag(TagId::a_kout1).expect("a_kout1");
            self.comps[kout.0].base_mut().active_flag = true;
        } else if code == CODE_GAME_RESET {
            let kout = self.control.tag(TagId::a_kout1).expect("a_kout1");
            self.comps[kout.0].base_mut().active_flag = false;
        }
    }

    fn h_shoot_again(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_KICKER_FIRED {
            return;
        }
        let c = Self::cid(caller);
        if self.comps[c.0].base().message_field == 0 {
            self.comp_msg(hooks, c, MSG_LIGHTGROUP_FLASH_ALL, GATE_LIGHT_SECONDS);
            self.comps[c.0].base_mut().message_field = 1;
        } else {
            self.comps[c.0].base_mut().message_field = 0;
        }
    }

    fn h_hyperspace_kickout(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code != CODE_HIT {
            return;
        }
        let c = Self::cid(caller);
        let lit = self.tag_msg(hooks, TagId::hyperspace_lights, MSG_LIGHTGROUP_GET_ON, 0.0);
        let hl = self.control.tag(TagId::hyperspace_lights);
        self.run_field_handler(hooks, Handler::HyperspaceLightGroupControl, CODE_GROUP_ADVANCE, hl);
        match lit {
            0 => {
                let score = self.score_hit(c, 0);
                self.show_info_int(hooks, RC_HYPERSPACE_FMT, score, MESSAGE_TIME);
            }
            1 => {
                let s3 = self.score_special3;
                let score = self.control_special_add_score(s3);
                self.show_info_int(hooks, RC_HYPERSPACE_JACKPOT_FMT, score, MESSAGE_TIME);
                self.score_special3 = HYPERSPACE_JACKPOT_RESET;
            }
            2 => {
                let blocker = self.control.tag(TagId::v_bloc1);
                self.run_field_handler(hooks, Handler::DrainBallBlockerControl, CODE_BLOCKER_ON, blocker);
                let score = self.score_hit(c, 2);
                self.show_info_int(hooks, RC_HYPERSPACE_BLOCKER_FMT, score, MESSAGE_TIME);
            }
            3 => {
                self.run_field_handler(hooks, Handler::ExtraBallLightControl, CODE_LIGHT_TIMER_EXPIRED, None);
                let score = self.score_hit(c, 3);
                self.show_info_int(hooks, RC_HYPERSPACE_EB_FMT, score, MESSAGE_TIME);
            }
            4 => {
                self.tag_msg(hooks, TagId::hyperspace_lights, MSG_GROUP_RESET, 0.0);
                let score = self.score_hit(c, 4);
                self.gravity_well_kickout_control(hooks, CODE_GRAVITY_WELL_READY, None, score);
            }
            _ => {}
        }

        let mut specials = 0u32;
        if self.light_on(TagId::lite25) {
            specials = 1;
            let s1 = self.score_special1;
            let score = self.control_special_add_score(s1);
            self.show_info_int(hooks, RC_RAMP_SCORE_FMT, score, MESSAGE_TIME);
        }
        if self.light_on(TagId::lite26) {
            specials |= 2;
        }
        if self.light_on(TagId::lite130) {
            // der große: alle Tisch-Specials auf einmal
            specials |= 4;
            self.tag_msg(hooks, TagId::lite130, MSG_LIGHT_TURN_OFF, 0.0);
            let top = self.control.tag(TagId::top_target_lights);
            self.run_field_handler(hooks, Handler::MultiplierLightGroupControl, CODE_MULTIPLIER_MAX, top);
            self.tag_msg(hooks, TagId::bumper_target_lights, MSG_LIGHT_TURN_ON, 0.0);
            self.control_set_jackpot(hooks);
            self.control_set_bonus(hooks);
            self.control_set_flag_lights(hooks);
            self.control_set_bonus_hold(hooks);
            self.tag_msg(hooks, TagId::lite27, MSG_LIGHT_TURN_ON, 0.0);
            self.tag_msg(hooks, TagId::lite28, MSG_LIGHT_TURN_ON, 0.0);
            self.run_field_handler(hooks, Handler::ExtraBallLightControl, CODE_LIGHT_TIMER_EXPIRED, None);
            let blocker = self.control.tag(TagId::v_bloc1);
            self.run_field_handler(hooks, Handler::DrainBallBlockerControl, CODE_BLOCKER_ON, blocker);
            if self.multiball_flag {
                self.control_set_multiball(hooks);
            }
            if self.score_special3 < HYPERSPACE_MIN_JACKPOT {
                self.score_special3 = HYPERSPACE_MIN_JACKPOT;
            }
            if self.score_special2 < HYPERSPACE_MIN_JACKPOT {
                self.score_special2 = HYPERSPACE_MIN_JACKPOT;
            }
            self.gravity_well_kickout_control(hooks, CODE_GRAVITY_WELL_READY, None, 0);
        }

        let eject = if specials == 0 {
            const BY_LIT: [TagId; 5] =
                [TagId::soundwave35, TagId::soundwave36_2, TagId::soundwave35_2, TagId::soundwave38, TagId::soundwave39];
            let sound = if (1..=4).contains(&lit) { BY_LIT[lit as usize] } else { TagId::soundwave35 };
            self.tag_sound_play(hooks, sound)
        } else if specials == 1 {
            self.tag_sound_play(hooks, TagId::soundwave21)
        } else if specials <= 3 {
            self.tag_sound_play(hooks, TagId::soundwave40)
        } else {
            let e = self.tag_sound_play(hooks, TagId::soundwave41);
            self.tag_sound_play(hooks, TagId::soundwave36);
            self.tag_sound_play(hooks, TagId::soundwave50_2);
            e
        };
        self.tag_msg(hooks, TagId::lite25, MSG_LIGHT_ON_TIMED, GATE_LIGHT_SECONDS);
        self.comp_msg(hooks, c, MSG_KICKOUT_EJECT, eject);
    }

    fn h_plunger(&mut self, hooks: &mut dyn TableHooks, code: i32) {
        if code == CODE_PLUNGER_LAUNCHED {
            self.control_mission_control(hooks, MSG_MISSION_LAUNCHED, None);
            return;
        }
        if code != CODE_PLUNGER_RELAUNCH {
            return;
        }
        self.control.tilt_flag = 0;
        if self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_GET_ON, 0.0) == 0 {
            self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_RESTART, 0.0);
        }
        if !self.light_on(TagId::lite200) {
            // ein neuer Ball: Skill-Shot- und Trek-Lichter beginnen von vorn
            self.tag_msg(hooks, TagId::skill_shot_lights, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, TagId::lite67, MSG_LIGHT_TURN_ON, 0.0);
            self.tag_msg(hooks, TagId::skill_shot_lights, MSG_LIGHTGROUP_PULSE, PLUNGER_PULSE_SKILL);
            for trek in [TagId::l_trek_lights, TagId::r_trek_lights] {
                self.tag_msg(hooks, trek, MSG_LIGHT_TURN_OFF, 0.0);
                self.tag_msg(hooks, trek, MSG_LIGHTGROUP_RESTART, PLUNGER_PULSE_TREK);
                self.tag_msg(hooks, trek, MSG_LIGHTGROUP_PULSE, PLUNGER_PULSE_TREK);
            }
            self.score_special1 = SPECIAL1_RESET;
            let top = self.control.tag(TagId::top_target_lights);
            self.run_field_handler(hooks, Handler::MultiplierLightGroupControl, CODE_MULTIPLIER_CLEAR, top);
            self.tag_msg(hooks, TagId::fuel_bargraph, MSG_LIGHT_TURN_ON, 0.0);
            self.tag_msg(hooks, TagId::lite200, MSG_LIGHT_TURN_ON, 0.0);
            self.tag_msg(hooks, TagId::v_gate1, MSG_GATE_OPEN, 0.0);
            self.tag_msg(hooks, TagId::v_gate2, MSG_GATE_OPEN, 0.0);
        }
        self.set_tag_state(TagId::lite200, 0);
    }

    fn h_ball_drain(&mut self, hooks: &mut dyn TableHooks, code: i32) {
        if code == CODE_KICKER_FIRED {
            if self.tag_state(TagId::lite199) != 0 {
                self.message(hooks, MSG_TABLE_GAME_OVER, 0.0);
                if hooks.check_highscore(self) {
                    self.tag_sound_play(hooks, TagId::soundwave3);
                    if let Some(lg) = self.light_group {
                        self.comp_msg(hooks, lg, MSG_LIGHTGROUP_FLASH_ALL, HIGH_SCORE_FLASH);
                    }
                    self.show_mission(hooks, RC_HIGH_SCORE, TEXT_FOREVER);
                }
            } else {
                self.tag_msg(hooks, TagId::plunger, MSG_TABLE_PLUNGER_RESET, 0.0);
            }
            return;
        }
        if code != CODE_HIT {
            return;
        }
        if self.control.tilt_flag != 0 {
            self.tag_msg(hooks, TagId::drain, MSG_RESET, 0.0);
            self.tag_msg(hooks, TagId::v_sink3, MSG_SINK_EJECT, 0.0);
            return;
        }
        if self.tilt_lock_flag {
            self.tag_msg(hooks, TagId::lite200, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, TagId::lite199, MSG_LIGHT_TURN_OFF, 0.0);
        }
        if self.light_on(TagId::lite200) {
            // Ballrettung
            self.tag_sound_play(hooks, TagId::soundwave27);
            self.tag_msg(hooks, TagId::lite200, MSG_LIGHT_TURN_ON, 0.0);
            self.show_info(hooks, RC_BALL_SAVED, TEXT_FOREVER);
            self.tag_sound_play(hooks, TagId::soundwave59);
            return;
        }
        if self.light_on(TagId::lite199) {
            // nochmal schießen
            self.tag_sound_play(hooks, TagId::soundwave27);
            self.tag_msg(hooks, TagId::lite199, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, TagId::lite200, MSG_LIGHT_TURN_ON, 0.0);
            self.show_info(hooks, RC_SHOOT_AGAIN, MESSAGE_TIME);
            self.tag_sound_play(hooks, TagId::soundwave59);
            self.unknown_p78 -= 1;
            return;
        }
        if self.unknown_p75 != 0 {
            self.tag_sound_play(hooks, TagId::soundwave27);
            self.unknown_p75 -= 1;
            return;
        }

        if !self.tilt_lock_flag {
            let s2 = self.score_special2;
            let score = self.control_special_add_score(s2);
            self.show_info_int(hooks, RC_DRAIN_BONUS_FMT, score, MESSAGE_TIME);
        }
        if self.extra_balls != 0 {
            self.extra_balls -= 1;
            self.tag_sound_play(hooks, TagId::soundwave59);
            let player = self.current_player;
            let rc = if (0..=2).contains(&player) { RC_PLAYER_1_SHOOT_AGAIN + player } else { RC_PLAYER_1_SHOOT_AGAIN + 3 };
            self.show_info(hooks, rc, TEXT_FOREVER);
        } else {
            let count = self.ball_count - 1;
            self.change_ball_count(count);
            if self.current_player + 1 == self.player_count && self.ball_count == 0 {
                self.set_tag_state(TagId::lite199, 1);
            } else {
                self.message(hooks, MSG_TABLE_SWITCH_PLAYER, 0.0);
                self.set_tag_state(TagId::lite199, 0);
            }
            self.tag_sound_play(hooks, TagId::soundwave27);
        }

        for &t in &DRAIN_LIGHTS_OFF {
            self.tag_msg(hooks, t, MSG_LIGHT_TURN_OFF, 0.0);
        }
        self.tag_msg(hooks, TagId::fuel_bargraph, MSG_RESET, 0.0);
        self.gravity_well_kickout_control(hooks, CODE_GAME_RESET, None, 0);
        self.tag_msg(hooks, TagId::lite62, MSG_LIGHT_TURN_OFF, 0.0);
        self.set_tag_state(TagId::lite4, 0);
        self.set_tag_state(TagId::lite101, 0);
        self.set_tag_state(TagId::lite102, 0);
        self.set_tag_state(TagId::lite103, 0);
        self.set_tag_state(TagId::ramp_tgt_lights, 0);
        self.tag_msg(hooks, TagId::outer_circle, MSG_LIGHTGROUP_RESET, 0.0);
        self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_RESET, 0.0);
        for &t in &DRAIN_RESET {
            self.tag_msg(hooks, t, MSG_RESET, 0.0);
        }
        let mode = if self.tag_state(TagId::lite199) != 0 { TRAINING_MODE } else { 0 };
        self.set_tag_state(TagId::lite198, mode);
        self.control_mission_control(hooks, MSG_MISSION_UNSELECT_CODE, None);
        self.message(hooks, MSG_TABLE_DRAIN_RESET, 0.0);
        if self.light_on(TagId::lite58) {
            self.tag_msg(hooks, TagId::lite58, MSG_LIGHT_TURN_OFF, 0.0);
        } else {
            self.score_special2 = SPECIAL2_RESET;
        }
    }
}

#[cfg(test)]
mod tests {
}
