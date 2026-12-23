//! Missions-Controller (`control_missions.c`, Schritt G4): Start, Auswahl, Training, alle Missionen, Rang, Spielende.
//!
//! Die laufende Mission ist `lite198`s `MessageField` (`control_mission_control` ruft den Controller); `lite56`
//! zählt, was von ihr übrig ist. Jeder Controller bekommt Code 66 beim Start, 67 zum erneuten Anzeigen und die
//! Codes der Komponenten, die er beobachtet (63 = Treffer).

use super::core::{FormatArg, MESSAGE_TIME, RANK_NAME_IDS, c_format, c_format_sized};
use super::tags::TagId;
use crate::components::base::ComponentId;
use crate::table::Table;
use crate::table_dispatch::TableHooks;

const MC_START: i32 = 66;
const MC_SHOW: i32 = 67;
const CODE_HIT: i32 = 63;
const MODE_SELECT_MISSION: i32 = 1;
const GAME_OVER_MODE: i32 = 2;

const CODE_BUMPER_LEVEL: i32 = 11;
const CODE_FUEL_EMPTY_45: i32 = 45;
const CODE_FUEL_EMPTY_47: i32 = 47;
const MSG_BUMPER_GROUP_LOWER: i32 = 11;
const MSG_LIGHTGROUP_SET_ON_COUNT: i32 = 23;

const MSG_LIGHT_SET_STATE: i32 = 11;
const MSG_LIGHT_ON_TIMED: i32 = 7;
const MSG_LIGHT_TURN_ON: i32 = 19;
const MSG_LIGHT_TURN_OFF: i32 = 20;
const MSG_LIGHT_FLASH_THEN_ON: i32 = 15;
const MSG_LIGHT_SET_ON: i32 = 4;
const MSG_LIGHTGROUP_PULSE: i32 = 26;
const MSG_LIGHTGROUP_RESTART: i32 = 32;
const MSG_GROUP_DECREMENT: i32 = 33;
const MSG_LIGHTGROUP_RESET: i32 = 34;
const MSG_LIGHTGROUP_GET_ON: i32 = 37;
const MSG_GROUP_ADVANCE: i32 = 41;
const MSG_TARGET_RESET: i32 = 50;
const MSG_TABLE_GAME_OVER: i32 = 1022;

const RC_WAITING_DEPLOYMENT: i32 = 50;
const RC_MISSION_START_FMT: i32 = 77;
const RC_MISSION_AWARD_FMT: i32 = 78;
const RC_SELECT_MISSION: i32 = 104;
const RC_SELECT_NO_FUEL: i32 = 105;
const RC_SELECTED_MISSION_FMT: i32 = 106;
const RC_GAME_OVER: i32 = 172;
const RC_PLAYER_SCORE_FMT: i32 = 180;
const RC_HIGH_SCORE_FMT: i32 = 184;

const MISSION_START_SECONDS: f32 = 4.0;
const MISSION_AWARD_SECONDS: f32 = 8.0;
const GAMEOVER_TEXT_SECONDS: f32 = 3.0;
const GAMEOVER_TITLE_SECONDS: f32 = 10.0;
const GAMEOVER_PLAYER_SCORES: u32 = 0x100;
const GAMEOVER_HIGH_SCORES: u32 = 0x200;
const TEXT_FOREVER: f32 = -1.0;
const PLUNGER_PULSE_TREK: f32 = 0.2;

const TRAINING_AWARD: i32 = 500_000;
const TRAINING_RANK_STEPS: i32 = 6;
const SPOT_BANK_ALL: i32 = 7;
const SPOT_BANK_DONE: i32 = 15;
const RANK_COUNT: i32 = 9;

const RC_TIME_WARP_BACK: i32 = 47;
const RC_TIME_WARP_FORWARD: i32 = 46;
const RC_RANK_DEMOTED_FMT: i32 = 174;
const RC_RANK_PROMOTED_FMT: i32 = 173;
const TIME_WARP_RANK_SECONDS: f32 = 5.0;
const TIME_WARP_RANK_STEPS: i32 = 12;
const TIME_WARP_AWARD: i32 = 2_000_000;

const RC_MAELSTROM_DONE: i32 = 48;
const MAELSTROM_AWARD: i32 = 5_000_000;
const MAELSTROM_RANK_STEPS: i32 = 18;

/// Mission-Controller-Nummern (`pb_mission_controller`).
pub mod mc {
    pub const WAITING_DEPLOYMENT: i32 = 0;
    pub const SELECT_MISSION: i32 = 1;
    pub const PRACTICE_MISSION: i32 = 2;
    pub const LAUNCH_TRAINING: i32 = 3;
    pub const REENTRY_TRAINING: i32 = 4;
    pub const SCIENCE_MISSION: i32 = 5;
    pub const STRAY_COMET: i32 = 6;
    pub const BLACK_HOLE_THREAT: i32 = 7;
    pub const SPACE_RADIATION: i32 = 8;
    pub const BUG_HUNT: i32 = 9;
    pub const ALIEN_MENACE: i32 = 10;
    pub const RESCUE_MISSION: i32 = 11;
    pub const SATELLITE: i32 = 12;
    pub const RECONNAISSANCE: i32 = 13;
    pub const DOOMSDAY_MACHINE: i32 = 14;
    pub const COSMIC_PLAGUE: i32 = 15;
    pub const SECRET_MISSION_YELLOW: i32 = 16;
    pub const TIME_WARP: i32 = 17;
    pub const MAELSTROM: i32 = 18;
    pub const UNSELECT_MISSION: i32 = 19;
    pub const ALIEN_MENACE_PART_TWO: i32 = 20;
    pub const COSMIC_PLAGUE_PART_TWO: i32 = 21;
    pub const SECRET_MISSION_RED: i32 = 22;
    pub const SECRET_MISSION_GREEN: i32 = 23;
    pub const TIME_WARP_PART_TWO: i32 = 24;
    pub const MAELSTROM_PART_TWO: i32 = 25;
    pub const MAELSTROM_PART_THREE: i32 = 26;
    pub const MAELSTROM_PART_FOUR: i32 = 27;
    pub const MAELSTROM_PART_FIVE: i32 = 28;
    pub const MAELSTROM_PART_SIX: i32 = 29;
    pub const MAELSTROM_PART_SEVEN: i32 = 30;
    pub const MAELSTROM_PART_EIGHT: i32 = 31;
    pub const GAMEOVER: i32 = 32;
}

/// `g_pb_mission_start_scores`.
const MISSION_START_SCORES: [i32; 19] = [
    0, 0, 10_000, 10_000, 10_000, 10_000, 20_000, 20_000, 20_000, 20_000, 20_000, 20_000, 20_000, 20_000, 20_000, 30_000,
    30_000, 30_000, 30_000,
];
/// `g_pb_mission_name_ids`.
const MISSION_NAME_IDS: [i32; 19] = [91, 92, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76];

/// Zusatzschritt vor den Lichtern / nach dem nächsten Teil einer Mission.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    None,
    ResetAllTargets,
    PulseTrekLights,
    ResetTrekLights,
    FlagLightsOn,
    FlagLightsOff,
    BugHuntStart,
    SecretYellowStart,
    SecretRedStart,
    SecretGreenStart,
    MaelstromFourStart,
    MaelstromSevenStart,
}

/// Wie eine Mission endet: nächste Stufe (`next != 0`) oder Abschluss mit Prämie.
struct MissionEnd {
    next: i32,
    after: Step,
    done_rc: i32,
    award: i32,
    rank_steps: i32,
}

const fn end_done(done_rc: i32, award: i32, rank_steps: i32) -> MissionEnd {
    MissionEnd { next: 0, after: Step::None, done_rc, award, rank_steps }
}

const fn end_next(next: i32, after: Step) -> MissionEnd {
    MissionEnd { next, after, done_rc: 0, award: 0, rank_steps: 0 }
}

/// Missionen, die Treffer bestimmter Komponenten bis null herunterzählen (`lite56` hält die Treffer).
struct CountMission {
    targets: &'static [TagId],
    lights: &'static [TagId],
    hits: i32,
    count_rc: i32,
    start: Step,
    end: MissionEnd,
}

/// Missionen (oder Stufen), die ein einzelner Treffer beendet.
struct GoalMission {
    targets: &'static [TagId],
    lights: &'static [TagId],
    rc: i32,
    start: Step,
    end: MissionEnd,
}

/// Die neun Fallziele der drei Bänke (1-3, 6-4, 9-7).
static ALL_TARGETS: [TagId; 9] = [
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
/// Die 11 Rollover der Aufklärungs- (und Malstrom-Teil-3-) Route.
static RECON_ROLLOVERS: [TagId; 11] = [
    TagId::a_roll3,
    TagId::a_roll2,
    TagId::a_roll1,
    TagId::a_roll112,
    TagId::a_roll111,
    TagId::a_roll110,
    TagId::a_roll4,
    TagId::a_roll8,
    TagId::a_roll6,
    TagId::a_roll7,
    TagId::a_roll5,
];
static RECON_LIGHTS: [TagId; 6] = [TagId::lite301, TagId::lite302, TagId::lite307, TagId::lite316, TagId::lite320, TagId::lite321];
static FLAGS: [TagId; 2] = [TagId::a_flag1, TagId::a_flag2];
static FLAG_LIGHTS: [TagId; 2] = [TagId::lite305, TagId::lite312];
static WORMHOLES: [TagId; 3] = [TagId::v_sink1, TagId::v_sink2, TagId::v_sink3];

static PRACTICE: CountMission = CountMission {
    targets: &[TagId::a_bump1, TagId::a_bump2, TagId::a_bump3, TagId::a_bump4],
    lights: &[TagId::lite308, TagId::lite311],
    hits: 8,
    count_rc: 107,
    start: Step::None,
    end: end_done(108, TRAINING_AWARD, TRAINING_RANK_STEPS),
};
static LAUNCH_TRAINING: CountMission = CountMission {
    targets: &[TagId::ramp],
    lights: &[TagId::lite317],
    hits: 3,
    count_rc: 110,
    start: Step::None,
    end: end_done(111, TRAINING_AWARD, TRAINING_RANK_STEPS),
};
static REENTRY_TRAINING: CountMission = CountMission {
    targets: &[TagId::a_roll3, TagId::a_roll2, TagId::a_roll1],
    lights: &[TagId::lite307],
    hits: 3,
    count_rc: 112,
    start: Step::PulseTrekLights,
    end: end_done(113, TRAINING_AWARD, TRAINING_RANK_STEPS),
};
static SCIENCE: CountMission = CountMission {
    targets: &ALL_TARGETS,
    lights: &[TagId::lite303, TagId::lite309, TagId::lite315],
    hits: 9,
    count_rc: 114,
    start: Step::ResetAllTargets,
    end: end_done(115, 750_000, 9),
};
static BUG_HUNT: CountMission = CountMission {
    targets: &[
        TagId::a_targ1,
        TagId::a_targ2,
        TagId::a_targ3,
        TagId::a_targ6,
        TagId::a_targ5,
        TagId::a_targ4,
        TagId::a_targ9,
        TagId::a_targ8,
        TagId::a_targ7,
        TagId::a_targ10,
        TagId::a_targ11,
        TagId::a_targ12,
        TagId::a_targ13,
        TagId::a_targ14,
        TagId::a_targ15,
        TagId::a_targ16,
        TagId::a_targ17,
        TagId::a_targ18,
        TagId::a_targ19,
        TagId::a_targ20,
        TagId::a_targ21,
        TagId::a_targ22,
    ],
    lights: &[TagId::lite306, TagId::lite308, TagId::lite310, TagId::lite313, TagId::lite319],
    hits: 15,
    count_rc: 125,
    start: Step::BugHuntStart,
    end: end_done(126, 750_000, 7),
};
static ALIEN_MENACE_PART_TWO: CountMission = CountMission {
    targets: &[TagId::a_bump1, TagId::a_bump2, TagId::a_bump3, TagId::a_bump4],
    lights: &[TagId::lite308, TagId::lite311],
    hits: 8,
    count_rc: 107,
    start: Step::ResetTrekLights,
    end: end_done(130, 750_000, 7),
};
static SATELLITE: CountMission = CountMission {
    targets: &[TagId::a_bump4],
    lights: &[TagId::lite308],
    hits: 3,
    count_rc: 132,
    start: Step::None,
    end: end_done(133, 1_250_000, 9),
};
static RECONNAISSANCE: CountMission = CountMission {
    targets: &RECON_ROLLOVERS,
    lights: &RECON_LIGHTS,
    hits: 15,
    count_rc: 134,
    start: Step::None,
    end: end_done(136, 1_250_000, 9),
};
static DOOMSDAY_MACHINE: CountMission = CountMission {
    targets: &[TagId::a_roll4, TagId::a_roll8],
    lights: &[TagId::lite301, TagId::lite320],
    hits: 3,
    count_rc: 137,
    start: Step::None,
    end: end_done(138, 1_250_000, 9),
};
static COSMIC_PLAGUE: CountMission = CountMission {
    targets: &FLAGS,
    lights: &FLAG_LIGHTS,
    hits: 75,
    count_rc: 139,
    start: Step::FlagLightsOn,
    end: end_next(mc::COSMIC_PLAGUE_PART_TWO, Step::FlagLightsOff),
};
static COSMIC_PLAGUE_PART_TWO: GoalMission = GoalMission {
    targets: &[TagId::a_roll9],
    lights: &[TagId::lite310],
    rc: 140,
    start: Step::None,
    end: end_done(141, 1_750_000, 11),
};
static SECRET_YELLOW: GoalMission = GoalMission {
    targets: &[TagId::v_sink3],
    lights: &[],
    rc: 142,
    start: Step::SecretYellowStart,
    end: end_next(mc::SECRET_MISSION_RED, Step::None),
};
static SECRET_RED: GoalMission = GoalMission {
    targets: &[TagId::v_sink1],
    lights: &[],
    rc: 143,
    start: Step::SecretRedStart,
    end: end_next(mc::SECRET_MISSION_GREEN, Step::None),
};
static SECRET_GREEN: GoalMission = GoalMission {
    targets: &[TagId::v_sink2],
    lights: &[],
    rc: 144,
    start: Step::SecretGreenStart,
    end: end_done(145, 1_500_000, 10),
};
static TIME_WARP: CountMission = CountMission {
    targets: &[TagId::v_rebo1, TagId::v_rebo2, TagId::v_rebo3, TagId::v_rebo4],
    lights: &[TagId::lite300, TagId::lite322],
    hits: 25,
    count_rc: 146,
    start: Step::None,
    end: end_next(mc::TIME_WARP_PART_TWO, Step::None),
};
static MAELSTROM: CountMission = CountMission {
    targets: &ALL_TARGETS,
    lights: &[TagId::lite303, TagId::lite309, TagId::lite315],
    hits: 3,
    count_rc: 148,
    start: Step::None,
    end: end_next(mc::MAELSTROM_PART_TWO, Step::None),
};
static MAELSTROM_PART_TWO: CountMission = CountMission {
    targets: &[
        TagId::a_targ10,
        TagId::a_targ11,
        TagId::a_targ12,
        TagId::a_targ13,
        TagId::a_targ14,
        TagId::a_targ15,
        TagId::a_targ16,
        TagId::a_targ17,
        TagId::a_targ18,
        TagId::a_targ19,
        TagId::a_targ20,
        TagId::a_targ21,
        TagId::a_targ22,
    ],
    lights: &[TagId::lite306, TagId::lite308, TagId::lite310, TagId::lite313, TagId::lite319],
    hits: 3,
    count_rc: 149,
    start: Step::None,
    end: end_next(mc::MAELSTROM_PART_THREE, Step::None),
};
static MAELSTROM_PART_THREE: CountMission = CountMission {
    targets: &RECON_ROLLOVERS,
    lights: &RECON_LIGHTS,
    hits: 5,
    count_rc: 150,
    start: Step::None,
    end: end_next(mc::MAELSTROM_PART_FOUR, Step::None),
};
static MAELSTROM_PART_FOUR: GoalMission = GoalMission {
    targets: &[TagId::a_roll184],
    lights: &[TagId::lite318],
    rc: 151,
    start: Step::MaelstromFourStart,
    end: end_next(mc::MAELSTROM_PART_FIVE, Step::None),
};
static MAELSTROM_PART_FIVE: GoalMission = GoalMission {
    targets: &[TagId::ramp],
    lights: &[TagId::lite317],
    rc: 152,
    start: Step::None,
    end: end_next(mc::MAELSTROM_PART_SIX, Step::None),
};
static MAELSTROM_PART_SIX: GoalMission = GoalMission {
    targets: &FLAGS,
    lights: &FLAG_LIGHTS,
    rc: 153,
    start: Step::FlagLightsOn,
    end: end_next(mc::MAELSTROM_PART_SEVEN, Step::FlagLightsOff),
};
static MAELSTROM_PART_SEVEN: GoalMission = GoalMission {
    targets: &WORMHOLES,
    lights: &[],
    rc: 154,
    start: Step::MaelstromSevenStart,
    end: end_next(mc::MAELSTROM_PART_EIGHT, Step::None),
};

impl Table {
    // ------------------------------------------------------------------ Helfer

    /// `show_mission_int`: `sprintf(rc-String, wert)` in der Missions-Textbox.
    fn show_mission_int(&mut self, hooks: &mut dyn TableHooks, id: i32, value: i32, seconds: f32) {
        let text = c_format(&hooks.rc_string(id), FormatArg::Int(value));
        let tb = self.control.tag(TagId::mission_text_box);
        self.textbox_display_text(tb, &text, seconds);
    }

    fn lights_msg(&mut self, hooks: &mut dyn TableHooks, lights: &[TagId], msg: i32) {
        for &t in lights {
            self.tag_msg(hooks, t, msg, 0.0);
        }
    }

    fn caller_in(&self, caller: Option<ComponentId>, tags: &[TagId]) -> bool {
        tags.iter().any(|&t| self.control.tag(t) == caller)
    }

    /// Der Text der Prämie einer Mission: `sprintf(rc 78, score)`.
    fn format_award(&self, hooks: &mut dyn TableHooks, score: i32) -> String {
        c_format(&hooks.rc_string(RC_MISSION_AWARD_FMT), FormatArg::Int(score))
    }

    /// Rangfortschritt; außer wenn er einen Rang vollendet (eigene Meldung) wird `text` mit `sound` gezeigt.
    fn award_rank(&mut self, hooks: &mut dyn TableHooks, text: &str, steps: i32, sound: TagId) {
        if self.control_add_rank_progress(hooks, steps) == 0 {
            let tb = self.control.tag(TagId::mission_text_box);
            self.textbox_display_text(tb, text, MISSION_AWARD_SECONDS);
            self.tag_sound_play(hooks, sound);
        }
    }

    /// Ende einer Mission: zurück zur Auswahl, Prämie, Rangfortschritt.
    fn mission_complete(&mut self, hooks: &mut dyn TableHooks, done_rc: i32, award: i32, rank_steps: i32) {
        self.set_tag_state(TagId::lite198, MODE_SELECT_MISSION);
        self.control_mission_control(hooks, MC_START, None);
        self.show_mission(hooks, done_rc, MISSION_START_SECONDS);
        let score = self.control_special_add_score(award);
        let text = self.format_award(hooks, score);
        self.award_rank(hooks, &text, rank_steps, TagId::soundwave9);
    }

    fn run_step(&mut self, hooks: &mut dyn TableHooks, step: Step) {
        match step {
            Step::None => {}
            Step::ResetAllTargets => self.reset_all_targets(hooks),
            Step::PulseTrekLights => self.pulse_trek_lights(hooks),
            Step::ResetTrekLights => self.reset_trek_lights(hooks),
            Step::FlagLightsOn => {
                self.tag_msg(hooks, TagId::lite20, MSG_LIGHT_TURN_ON, 0.0);
                self.tag_msg(hooks, TagId::lite19, MSG_LIGHT_TURN_ON, 0.0);
            }
            Step::FlagLightsOff => {
                self.tag_msg(hooks, TagId::lite20, MSG_LIGHT_TURN_OFF, 0.0);
                self.tag_msg(hooks, TagId::lite19, MSG_LIGHT_TURN_OFF, 0.0);
            }
            Step::BugHuntStart => {
                self.reset_all_targets(hooks);
                self.lights_msg(
                    hooks,
                    &[TagId::top_circle_tgt_lights, TagId::ramp_tgt_lights, TagId::lchute_tgt_lights, TagId::bpr_solotgt_lights],
                    MSG_LIGHT_TURN_OFF,
                );
            }
            Step::SecretYellowStart => {
                self.tag_msg(hooks, TagId::worm_hole_lights, MSG_LIGHT_TURN_OFF, 0.0);
                self.tag_msg(hooks, TagId::bsink_arrow_lights, MSG_LIGHT_TURN_OFF, 0.0);
                self.tag_msg(hooks, TagId::bsink_arrow_lights, MSG_LIGHTGROUP_SET_ON_COUNT, 0.0);
                self.tag_msg(hooks, TagId::lite110, MSG_LIGHT_TURN_OFF, 0.0);
                self.secret_sink_lights(hooks, TagId::lite7, TagId::lite3, 0.0);
            }
            Step::SecretRedStart => self.secret_sink_lights(hooks, TagId::lite5, TagId::lite4, 2.0),
            Step::SecretGreenStart => self.secret_sink_lights(hooks, TagId::lite6, TagId::lite2, 1.0),
            Step::MaelstromFourStart => self.set_tag_state(TagId::lite56, 0),
            Step::MaelstromSevenStart => {
                self.control_advance_worm_hole_destination(hooks, 1);
                // die Sinks bekommen die Licht-Nachricht auch (TSink ignoriert sie)
                self.lights_msg(hooks, &WORMHOLES, MSG_LIGHT_ON_TIMED);
            }
        }
    }

    /// Alle neun Fallziele wieder oben.
    fn reset_all_targets(&mut self, hooks: &mut dyn TableHooks) {
        for &t in &ALL_TARGETS {
            self.set_tag_state(t, 0);
            self.tag_msg(hooks, t, MSG_TARGET_RESET, 0.0);
        }
    }

    /// Die Trek-Lichter pulsieren wieder, wie bei einem neuen Ball.
    fn pulse_trek_lights(&mut self, hooks: &mut dyn TableHooks) {
        for trek in [TagId::l_trek_lights, TagId::r_trek_lights] {
            self.tag_msg(hooks, trek, MSG_LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, trek, MSG_LIGHTGROUP_RESTART, PLUNGER_PULSE_TREK);
            self.tag_msg(hooks, trek, MSG_LIGHTGROUP_PULSE, PLUNGER_PULSE_TREK);
        }
    }

    /// Die Geheimmissionen zünden ein Wurmloch-Licht und stellen das Ziel-Licht (Nachricht 11) auf die nächste Farbe.
    fn secret_sink_lights(&mut self, hooks: &mut dyn TableHooks, sink_light: TagId, destination_light: TagId, destination: f32) {
        self.tag_msg(hooks, sink_light, MSG_LIGHT_TURN_ON, 0.0);
        self.tag_msg(hooks, destination_light, MSG_LIGHT_SET_STATE, destination);
        self.tag_msg(hooks, destination_light, MSG_LIGHT_TURN_ON, 0.0);
        self.tag_msg(hooks, destination_light, MSG_LIGHT_ON_TIMED, 0.0);
    }

    /// Von `off` dunkel, `on` an (Nachricht 7).
    fn swap_lights(&mut self, hooks: &mut dyn TableHooks, off: TagId, on: TagId) {
        if self.light_on(off) {
            self.tag_msg(hooks, off, MSG_LIGHT_TURN_OFF, 0.0);
        }
        if !self.light_on(on) {
            self.tag_msg(hooks, on, MSG_LIGHT_ON_TIMED, 0.0);
        }
    }

    fn light_off_if_on(&mut self, hooks: &mut dyn TableHooks, tag: TagId) {
        if self.light_on(tag) {
            self.tag_msg(hooks, tag, MSG_LIGHT_TURN_OFF, 0.0);
        }
    }

    fn mission_end_run(&mut self, hooks: &mut dyn TableHooks, end: &MissionEnd) {
        if end.next == 0 {
            self.mission_complete(hooks, end.done_rc, end.award, end.rank_steps);
            return;
        }
        self.set_tag_state(TagId::lite198, end.next);
        self.control_mission_control(hooks, MC_START, None);
        self.run_step(hooks, end.after);
    }

    fn count_mission_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>, m: &CountMission) {
        match code {
            MC_START => {
                self.set_tag_state(TagId::lite56, m.hits);
                self.run_step(hooks, m.start);
                self.lights_msg(hooks, m.lights, MSG_LIGHT_ON_TIMED);
                let left = self.tag_state(TagId::lite56);
                self.show_mission_int(hooks, m.count_rc, left, TEXT_FOREVER);
                return;
            }
            MC_SHOW => {
                let left = self.tag_state(TagId::lite56);
                self.show_mission_int(hooks, m.count_rc, left, TEXT_FOREVER);
                return;
            }
            CODE_HIT => {}
            _ => return,
        }
        if !self.caller_in(caller, m.targets) {
            return;
        }
        let left = self.tag_state(TagId::lite56).wrapping_sub(1);
        self.set_tag_state(TagId::lite56, left);
        if left != 0 {
            // das Original übergibt hier den Aufrufer; der Missionstext ignoriert ihn
            self.control_mission_control(hooks, MC_SHOW, caller);
            return;
        }
        self.lights_msg(hooks, m.lights, MSG_LIGHT_TURN_OFF);
        self.mission_end_run(hooks, &m.end);
    }

    fn goal_mission_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>, m: &GoalMission) {
        match code {
            MC_START => {
                self.run_step(hooks, m.start);
                self.lights_msg(hooks, m.lights, MSG_LIGHT_ON_TIMED);
                self.show_mission(hooks, m.rc, TEXT_FOREVER);
            }
            MC_SHOW => self.show_mission(hooks, m.rc, TEXT_FOREVER),
            CODE_HIT if self.caller_in(caller, m.targets) => {
                self.lights_msg(hooks, m.lights, MSG_LIGHT_TURN_OFF);
                self.mission_end_run(hooks, &m.end);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ Verteiler

    /// `eng_mission_controller`: ruft den Controller `which` (`pb_mission_controller`) mit Code und Aufrufer.
    pub fn run_mission_controller(&mut self, hooks: &mut dyn TableHooks, which: i32, code: i32, caller: Option<ComponentId>) {
        match which {
            mc::WAITING_DEPLOYMENT => self.waiting_deployment_controller(hooks, code, caller),
            mc::SELECT_MISSION => self.select_mission_controller(hooks, code, caller),
            mc::PRACTICE_MISSION => self.count_mission_controller(hooks, code, caller, &PRACTICE),
            mc::LAUNCH_TRAINING => self.count_mission_controller(hooks, code, caller, &LAUNCH_TRAINING),
            mc::REENTRY_TRAINING => self.count_mission_controller(hooks, code, caller, &REENTRY_TRAINING),
            mc::SCIENCE_MISSION => self.count_mission_controller(hooks, code, caller, &SCIENCE),
            mc::STRAY_COMET => self.stray_comet_controller(hooks, code, caller),
            mc::BLACK_HOLE_THREAT => self.black_hole_threat_controller(hooks, code, caller),
            mc::SPACE_RADIATION => self.space_radiation_controller(hooks, code, caller),
            mc::BUG_HUNT => self.count_mission_controller(hooks, code, caller, &BUG_HUNT),
            mc::ALIEN_MENACE => self.alien_menace_controller(hooks, code, caller),
            mc::RESCUE_MISSION => self.rescue_mission_controller(hooks, code, caller),
            mc::SATELLITE => self.count_mission_controller(hooks, code, caller, &SATELLITE),
            mc::RECONNAISSANCE => self.count_mission_controller(hooks, code, caller, &RECONNAISSANCE),
            mc::DOOMSDAY_MACHINE => self.count_mission_controller(hooks, code, caller, &DOOMSDAY_MACHINE),
            mc::COSMIC_PLAGUE => self.count_mission_controller(hooks, code, caller, &COSMIC_PLAGUE),
            mc::SECRET_MISSION_YELLOW => self.goal_mission_controller(hooks, code, caller, &SECRET_YELLOW),
            mc::TIME_WARP => self.count_mission_controller(hooks, code, caller, &TIME_WARP),
            mc::MAELSTROM => self.count_mission_controller(hooks, code, caller, &MAELSTROM),
            mc::UNSELECT_MISSION => self.control_unselect_mission_controller(hooks, code, caller),
            mc::ALIEN_MENACE_PART_TWO => self.count_mission_controller(hooks, code, caller, &ALIEN_MENACE_PART_TWO),
            mc::COSMIC_PLAGUE_PART_TWO => self.goal_mission_controller(hooks, code, caller, &COSMIC_PLAGUE_PART_TWO),
            mc::SECRET_MISSION_RED => self.goal_mission_controller(hooks, code, caller, &SECRET_RED),
            mc::SECRET_MISSION_GREEN => self.goal_mission_controller(hooks, code, caller, &SECRET_GREEN),
            mc::TIME_WARP_PART_TWO => self.time_warp_part_two_controller(hooks, code, caller),
            mc::MAELSTROM_PART_TWO => self.count_mission_controller(hooks, code, caller, &MAELSTROM_PART_TWO),
            mc::MAELSTROM_PART_THREE => self.count_mission_controller(hooks, code, caller, &MAELSTROM_PART_THREE),
            mc::MAELSTROM_PART_FOUR => self.goal_mission_controller(hooks, code, caller, &MAELSTROM_PART_FOUR),
            mc::MAELSTROM_PART_FIVE => self.goal_mission_controller(hooks, code, caller, &MAELSTROM_PART_FIVE),
            mc::MAELSTROM_PART_SIX => self.goal_mission_controller(hooks, code, caller, &MAELSTROM_PART_SIX),
            mc::MAELSTROM_PART_SEVEN => self.goal_mission_controller(hooks, code, caller, &MAELSTROM_PART_SEVEN),
            mc::MAELSTROM_PART_EIGHT => self.maelstrom_part_eight_controller(hooks, code, caller),
            mc::GAMEOVER => self.gameover_controller(hooks, code),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ 3.10.6a: Start, Auswahl, Training, Spielende

    /// `0x0100E657`: wartet, bis die Kugel ein Abschuss-Einwegtor passiert.
    fn waiting_deployment_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        match code {
            CODE_HIT => {
                if self.control.tag(TagId::s_onewy4) == caller || self.control.tag(TagId::s_onewy10) == caller {
                    self.set_tag_state(TagId::lite198, MODE_SELECT_MISSION);
                    self.control_mission_control(hooks, MC_START, None);
                }
            }
            MC_START => {
                let tb = self.control.tag(TagId::mission_text_box);
                self.textbox_clear(tb);
                self.control.waiting_deploy = 0;
            }
            MC_SHOW => self.show_mission(hooks, RC_WAITING_DEPLOYMENT, TEXT_FOREVER),
            _ => {}
        }
    }

    /// Die drei Auswahl-Pfeile aus, außer `keep`, der (Nachricht 7) leuchtet, falls er noch nicht an ist.
    fn select_arrows(&mut self, hooks: &mut dyn TableHooks, off1: TagId, off2: TagId, keep: TagId) {
        if self.light_on(off1) {
            self.tag_msg(hooks, off1, MSG_LIGHT_TURN_OFF, 0.0);
        }
        if self.light_on(off2) {
            self.tag_msg(hooks, off2, MSG_LIGHT_TURN_OFF, 0.0);
        }
        if !self.light_on(keep) {
            self.tag_msg(hooks, keep, MSG_LIGHT_ON_TIMED, 0.0);
        }
    }

    /// Mission nach Ziel (1-3, 4 = alle drei) und Stufe des mittleren Kreises (1-9).
    fn select_mission_for(target: i32, level: i32) -> i32 {
        const MISSIONS: [[i32; 4]; 5] = [[3, 4, 2, 5], [9, 11, 10, 16], [6, 8, 7, 15], [12, 13, 14, 17], [15, 16, 17, 18]];
        MISSIONS[(level / 2) as usize][(target - 1) as usize]
    }

    /// `0x0100E6D2`
    fn select_mission_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        match code {
            CODE_FUEL_EMPTY_45 | CODE_FUEL_EMPTY_47 => {
                if self.control.tag(TagId::fuel_bargraph) == caller {
                    self.control_mission_control(hooks, MC_SHOW, caller);
                }
                return;
            }
            MC_START | MC_SHOW => {
                if code == MC_START {
                    self.tag_msg(hooks, TagId::lite198, MSG_LIGHT_TURN_OFF, 0.0);
                    self.tag_msg(hooks, TagId::outer_circle, MSG_LIGHTGROUP_RESET, 0.0);
                    self.tag_msg(hooks, TagId::ramp_tgt_lights, MSG_LIGHT_TURN_OFF, 0.0);
                    self.set_tag_state(TagId::lite56, 0);
                    self.set_tag_state(TagId::lite101, 0);
                    self.reset_trek_lights(hooks);
                    self.tag_msg(hooks, TagId::goal_lights, MSG_LIGHT_TURN_OFF, 0.0);
                }
                if self.tag_msg(hooks, TagId::fuel_bargraph, MSG_LIGHTGROUP_GET_ON, 0.0) == 0 {
                    self.show_mission(hooks, RC_SELECT_NO_FUEL, TEXT_FOREVER);
                    self.select_arrows(hooks, TagId::lite317, TagId::lite319, TagId::lite318);
                } else if !self.light_on(TagId::lite56) {
                    self.show_mission(hooks, RC_SELECT_MISSION, TEXT_FOREVER);
                    self.select_arrows(hooks, TagId::lite317, TagId::lite318, TagId::lite319);
                } else {
                    let mission = self.tag_state(TagId::lite56);
                    let name_id = usize::try_from(mission).ok().and_then(|i| MISSION_NAME_IDS.get(i)).copied().unwrap_or(0);
                    let name = hooks.rc_string(i32::from(name_id as i16));
                    let format = hooks.rc_string(RC_SELECTED_MISSION_FMT);
                    let text = c_format(&format, FormatArg::Str(&name));
                    let tb = self.control.tag(TagId::mission_text_box);
                    self.textbox_display_text(tb, &text, TEXT_FOREVER);
                    self.select_arrows(hooks, TagId::lite318, TagId::lite319, TagId::lite317);
                }
                return;
            }
            CODE_HIT => {}
            _ => return,
        }

        let mut target = 0;
        if self.control.tag(TagId::a_targ13) == caller {
            target = 1;
        }
        if self.control.tag(TagId::a_targ14) == caller {
            target = 2;
        }
        if self.control.tag(TagId::a_targ15) == caller {
            target = 3;
        }
        if target != 0 {
            if self.tag_state(TagId::lite101) == 7 {
                self.set_tag_state(TagId::lite101, 0);
                target = 4;
            }
            let level = self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_GET_ON, 0.0);
            if (level.wrapping_sub(1) as u32) > 8 {
                return;
            }
            self.set_tag_state(TagId::lite56, Self::select_mission_for(target, level));
            self.tag_msg(hooks, TagId::lite56, MSG_LIGHT_FLASH_THEN_ON, MESSAGE_TIME);
            self.tag_msg(hooks, TagId::lite198, MSG_LIGHT_SET_ON, 0.0);
            self.control_mission_control(hooks, MC_SHOW, caller);
            return;
        }

        // die Rampe startet die gewählte Mission
        if self.control.tag(TagId::ramp) != caller
            || !self.light_on(TagId::lite56)
            || self.tag_msg(hooks, TagId::fuel_bargraph, MSG_LIGHTGROUP_GET_ON, 0.0) == 0
        {
            return;
        }
        self.tag_msg(hooks, TagId::lite56, MSG_LIGHT_TURN_OFF, 0.0);
        self.tag_msg(hooks, TagId::lite198, MSG_LIGHT_TURN_ON, 0.0);
        self.tag_msg(hooks, TagId::outer_circle, MSG_LIGHTGROUP_PULSE, TEXT_FOREVER);
        for light in [TagId::lite317, TagId::lite318, TagId::lite319] {
            if self.light_on(light) {
                self.tag_msg(hooks, light, MSG_LIGHT_TURN_OFF, 0.0);
            }
        }
        let selected = self.tag_state(TagId::lite56);
        self.set_tag_state(TagId::lite198, selected);
        self.control_mission_control(hooks, MC_START, None);
        let bonus = usize::try_from(selected).ok().and_then(|i| MISSION_START_SCORES.get(i)).copied().unwrap_or(0);
        let score = self.control_special_add_score(bonus);
        self.show_mission_int(hooks, RC_MISSION_START_FMT, score, MISSION_START_SECONDS);
    }

    /// `0x01011985`: nach dem Spiel zeigt die Missions-Box die Punkte der Spieler (Zustand `0x100 | Spieler`) und die
    /// Bestenliste (`0x200 | Rang`).
    fn gameover_controller(&mut self, hooks: &mut dyn TableHooks, code: i32) {
        let Some(boxc) = self.control.tag(TagId::mission_text_box) else { return };
        if code == MC_START {
            self.tag_msg(hooks, TagId::goal_lights, MSG_LIGHT_TURN_OFF, 0.0);
            hooks.mode_change(self, GAME_OVER_MODE);
            self.tag_msg(hooks, TagId::a_flip1, MSG_TABLE_GAME_OVER, 0.0);
            self.tag_msg(hooks, TagId::a_flip2, MSG_TABLE_GAME_OVER, 0.0);
            self.comps[boxc.0].base_mut().message_field = 0;
            return;
        }
        if code != MC_SHOW {
            return;
        }
        let mut state = self.comps[boxc.0].base().message_field as u32;
        if state & GAMEOVER_PLAYER_SCORES != 0 {
            let player = (state & 0xF) as usize;
            let score = self
                .players
                .get(player)
                .and_then(|p| p.score_struct)
                .and_then(|s| self.scores.get(s))
                .map_or(0, |s| s.score);
            state = player as u32 + 1;
            if score >= 0 && (1..=4).contains(&state) {
                let format = hooks.rc_string(RC_PLAYER_SCORE_FMT + state as i32 - 1);
                let text = c_format_sized(&format, FormatArg::Int(score), 132);
                let tb = self.control.tag(TagId::mission_text_box);
                self.textbox_display_text(tb, &text, GAMEOVER_TEXT_SECONDS);
                self.comps[boxc.0].base_mut().message_field =
                    (if state as i32 == self.player_count { GAMEOVER_HIGH_SCORES } else { state | GAMEOVER_PLAYER_SCORES }) as i32;
                return;
            }
            self.comps[boxc.0].base_mut().message_field = GAMEOVER_HIGH_SCORES as i32;
        } else if state & GAMEOVER_HIGH_SCORES == 0 {
            self.comps[boxc.0].base_mut().message_field = GAMEOVER_PLAYER_SCORES as i32;
            self.show_mission(hooks, RC_GAME_OVER, GAMEOVER_TITLE_SECONDS);
            return;
        }
        // Bestenliste; ein früh endender Spielerpunkte-Lauf geht beim nächsten Eintrag weiter
        let rank = (state & 0xF) as usize;
        let high = self.control.high_scores.get(rank).copied().unwrap_or(0);
        let next = rank as u32 + 1;
        if high <= 0 || !(1..=5).contains(&next) {
            self.comps[boxc.0].base_mut().message_field = GAMEOVER_PLAYER_SCORES as i32;
            self.show_mission(hooks, RC_GAME_OVER, GAMEOVER_TITLE_SECONDS);
            return;
        }
        let format = hooks.rc_string(RC_HIGH_SCORE_FMT + next as i32 - 1);
        let text = c_format_sized(&format, FormatArg::Int(high), 132);
        let tb = self.control.tag(TagId::mission_text_box);
        self.textbox_display_text(tb, &text, GAMEOVER_TEXT_SECONDS);
        self.comps[boxc.0].base_mut().message_field = if next == 5 { 0 } else { (next | GAMEOVER_HIGH_SCORES) as i32 };
    }

    // ------------------------------------------------------------------ 3.10.6b: Basismissionen, Teil 1

    /// `0x0100F381`: die drei rechten Gefahrenziele, dann der Hyperspace-Kickout.
    fn stray_comet_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        const TARGETS: [TagId; 3] = [TagId::a_targ19, TagId::a_targ20, TagId::a_targ21];
        match code {
            MC_START | MC_SHOW => {
                if code == MC_START {
                    self.tag_msg(hooks, TagId::bpr_solotgt_lights, MSG_LIGHT_TURN_OFF, 0.0);
                    self.set_tag_state(TagId::lite107, 0);
                    self.tag_msg(hooks, TagId::lite306, MSG_LIGHT_ON_TIMED, 0.0);
                }
                let rc = if self.tag_state(TagId::lite107) == SPOT_BANK_DONE { 118 } else { 117 };
                self.show_mission(hooks, rc, TEXT_FOREVER);
                return;
            }
            CODE_HIT => {}
            _ => return,
        }
        if self.caller_in(caller, &TARGETS) {
            if self.tag_state(TagId::lite107) == SPOT_BANK_ALL {
                self.tag_msg(hooks, TagId::lite306, MSG_LIGHT_TURN_OFF, 0.0);
                self.tag_msg(hooks, TagId::lite304, MSG_LIGHT_ON_TIMED, 0.0);
                self.set_tag_state(TagId::lite107, SPOT_BANK_DONE);
                self.control_mission_control(hooks, MC_SHOW, caller);
            }
        } else if self.control.tag(TagId::a_kout2) == caller && self.tag_state(TagId::lite107) == SPOT_BANK_DONE {
            self.tag_msg(hooks, TagId::lite304, MSG_LIGHT_TURN_OFF, 0.0);
            self.mission_complete(hooks, 119, 1_000_000, 8);
        }
    }

    /// `0x0100F539`: die drei linken Gefahrenziele, dann irgendein Wurmloch.
    fn space_radiation_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        const TARGETS: [TagId; 3] = [TagId::a_targ16, TagId::a_targ17, TagId::a_targ18];
        match code {
            MC_START | MC_SHOW => {
                if code == MC_START {
                    self.tag_msg(hooks, TagId::lchute_tgt_lights, MSG_LIGHT_TURN_OFF, 0.0);
                    self.set_tag_state(TagId::lite104, 0);
                    self.tag_msg(hooks, TagId::lite313, MSG_LIGHT_ON_TIMED, 0.0);
                }
                let rc = if self.tag_state(TagId::lite104) == SPOT_BANK_DONE { 120 } else { 176 };
                self.show_mission(hooks, rc, TEXT_FOREVER);
                return;
            }
            CODE_HIT => {}
            _ => return,
        }
        if self.caller_in(caller, &TARGETS) {
            if self.tag_state(TagId::lite104) == SPOT_BANK_ALL {
                self.set_tag_state(TagId::lite104, SPOT_BANK_DONE);
                self.tag_msg(hooks, TagId::bsink_arrow_lights, MSG_LIGHT_ON_TIMED, 0.0);
                self.tag_msg(hooks, TagId::lite313, MSG_LIGHT_TURN_OFF, 0.0);
                self.control_mission_control(hooks, MC_SHOW, caller);
                self.control_advance_worm_hole_destination(hooks, 1);
            }
        } else if self.caller_in(caller, &WORMHOLES) && self.tag_state(TagId::lite104) == SPOT_BANK_DONE {
            self.mission_complete(hooks, 121, 1_000_000, 8);
        }
    }

    /// `BmpIndex != 0` des Bumpers hinter dem Tag.
    fn bumper_raised(&self, tag: TagId) -> bool {
        self.control.tag(tag).is_some_and(|id| self.bumper_level(id) != 0)
    }

    /// `0x0100F6F4`: die Start-Bumper anheben, dann der Schwarze-Loch-Kickout.
    fn black_hole_threat_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        let raised = self.bumper_raised(TagId::a_bump5);
        match code {
            CODE_BUMPER_LEVEL => {
                if self.control.tag(TagId::a_bump5) == caller {
                    self.control_mission_control(hooks, MC_SHOW, caller);
                }
            }
            MC_START | MC_SHOW => {
                if code == MC_START {
                    self.tag_msg(hooks, TagId::launch_bumpers, MSG_BUMPER_GROUP_LOWER, 0.0);
                }
                if !self.bumper_raised(TagId::a_bump5) {
                    self.show_mission(hooks, 122, TEXT_FOREVER);
                    self.swap_lights(hooks, TagId::lite314, TagId::lite316);
                } else {
                    self.show_mission(hooks, 123, TEXT_FOREVER);
                    self.swap_lights(hooks, TagId::lite316, TagId::lite314);
                }
            }
            CODE_HIT if self.control.tag(TagId::a_kout3) == caller && raised => {
                self.light_off_if_on(hooks, TagId::lite316);
                self.light_off_if_on(hooks, TagId::lite314);
                self.mission_complete(hooks, 124, 1_000_000, 8);
            }
            _ => {}
        }
    }

    /// `0x0100FCD9`: `lite20` mit der Flagge leuchten lassen, dann der Hyperspace-Kickout.
    fn rescue_mission_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        const TARGETS: [TagId; 3] = [TagId::a_targ1, TagId::a_targ2, TagId::a_targ3];
        match code {
            MC_START | MC_SHOW => {
                if code == MC_START {
                    self.tag_msg(hooks, TagId::lite20, MSG_LIGHT_TURN_OFF, 0.0);
                    self.tag_msg(hooks, TagId::lite19, MSG_LIGHT_TURN_OFF, 0.0);
                    self.set_tag_state(TagId::lite56, 1);
                }
                if !self.light_on(TagId::lite20) {
                    self.show_mission(hooks, 127, TEXT_FOREVER);
                    self.swap_lights(hooks, TagId::lite304, TagId::lite303);
                } else {
                    self.show_mission(hooks, 128, TEXT_FOREVER);
                    self.swap_lights(hooks, TagId::lite303, TagId::lite304);
                }
                return;
            }
            CODE_HIT => {}
            _ => return,
        }
        if self.caller_in(caller, &TARGETS) {
            self.control_mission_control(hooks, MC_SHOW, caller);
            return;
        }
        if self.control.tag(TagId::a_kout2) != caller || !self.light_on(TagId::lite20) {
            return;
        }
        let left = self.tag_state(TagId::lite56).wrapping_sub(1);
        self.set_tag_state(TagId::lite56, left);
        if left != 0 {
            self.control_mission_control(hooks, MC_SHOW, caller);
            return;
        }
        self.light_off_if_on(hooks, TagId::lite303);
        self.light_off_if_on(hooks, TagId::lite304);
        self.mission_complete(hooks, 129, 750_000, 7);
    }

    /// `0x0100FF35`: die Angriffs-Bumper anheben; Teil zwei folgt.
    fn alien_menace_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        if code == CODE_BUMPER_LEVEL {
            if self.control.tag(TagId::a_bump1) == caller && self.bumper_raised(TagId::a_bump1) {
                self.tag_msg(hooks, TagId::lite307, MSG_LIGHT_TURN_OFF, 0.0);
                self.set_tag_state(TagId::lite198, mc::ALIEN_MENACE_PART_TWO);
                self.control_mission_control(hooks, MC_START, None);
            }
            return;
        }
        if code == MC_START {
            self.tag_msg(hooks, TagId::attack_bumpers, MSG_BUMPER_GROUP_LOWER, 0.0);
            self.pulse_trek_lights(hooks);
            self.tag_msg(hooks, TagId::lite307, MSG_LIGHT_ON_TIMED, 0.0);
        }
        if code == MC_START || code == MC_SHOW {
            self.show_mission(hooks, 175, TEXT_FOREVER);
        }
    }

    // ------------------------------------------------------------------ 3.10.6c: Zeitsprung

    /// `0x01010DD3`: der Hyperspace-Kickout nimmt einen Rang weg, die Rampe gibt einen.
    fn time_warp_part_two_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        match code {
            MC_START | MC_SHOW => {
                if code == MC_START {
                    self.tag_msg(hooks, TagId::lite55, MSG_LIGHT_ON_TIMED, TEXT_FOREVER);
                    self.tag_msg(hooks, TagId::lite26, MSG_LIGHT_ON_TIMED, TEXT_FOREVER);
                    self.tag_msg(hooks, TagId::lite304, MSG_LIGHT_ON_TIMED, 0.0);
                    self.tag_msg(hooks, TagId::lite317, MSG_LIGHT_ON_TIMED, 0.0);
                }
                self.show_mission(hooks, 147, TEXT_FOREVER);
                return;
            }
            CODE_HIT => {}
            _ => return,
        }

        let mut text = String::new();
        if self.control.tag(TagId::a_kout2) == caller {
            self.show_mission(hooks, RC_TIME_WARP_BACK, MISSION_START_SECONDS);
            if self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_GET_ON, 0.0) > 1 {
                self.tag_msg(hooks, TagId::middle_circle, MSG_GROUP_DECREMENT, TIME_WARP_RANK_SECONDS);
                let rank = self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_GET_ON, 0.0);
                text = self.format_rank(hooks, RC_RANK_DEMOTED_FMT, Self::rank_name_id(rank - 1));
                let tb = self.control.tag(TagId::mission_text_box);
                self.textbox_display_text(tb, &text, MISSION_AWARD_SECONDS);
            }
        } else if self.control.tag(TagId::ramp) == caller {
            self.show_mission(hooks, RC_TIME_WARP_FORWARD, MISSION_START_SECONDS);
            if self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_GET_ON, 0.0) < RANK_COUNT {
                let rank = self.tag_msg(hooks, TagId::middle_circle, MSG_LIGHTGROUP_GET_ON, 0.0);
                self.tag_msg(hooks, TagId::middle_circle, MSG_GROUP_ADVANCE, TIME_WARP_RANK_SECONDS);
                text = self.format_rank(hooks, RC_RANK_PROMOTED_FMT, Self::rank_name_id(rank));
            }
            self.award_rank(hooks, &text, TIME_WARP_RANK_STEPS, TagId::soundwave10);
        } else {
            return;
        }

        self.control_special_add_score(TIME_WARP_AWARD);
        self.lights_msg(hooks, &[TagId::lite55, TagId::lite26, TagId::lite304, TagId::lite317], MSG_LIGHT_TURN_OFF);
        self.set_tag_state(TagId::lite198, MODE_SELECT_MISSION);
        self.control_mission_control(hooks, MC_START, None);
    }

    /// `g_pb_rank_name_ids[rank]` (rc-Id des Rangnamens).
    fn rank_name_id(rank: i32) -> i32 {
        usize::try_from(rank).ok().and_then(|i| RANK_NAME_IDS.get(i)).copied().unwrap_or(0)
    }

    /// `sprintf(text, rc-String fmt_rc, Rangname)`.
    fn format_rank(&self, hooks: &mut dyn TableHooks, fmt_rc: i32, name_id: i32) -> String {
        let name = hooks.rc_string(name_id);
        let format = hooks.rc_string(fmt_rc);
        c_format(&format, FormatArg::Str(&name))
    }

    // ------------------------------------------------------------------ 3.10.6d: Malstrom-Kampagne

    /// `0x0101184C`: der Hyperspace-Kickout beendet die Kampagne.
    fn maelstrom_part_eight_controller(&mut self, hooks: &mut dyn TableHooks, code: i32, caller: Option<ComponentId>) {
        match code {
            MC_START | MC_SHOW => {
                if code == MC_START {
                    self.tag_msg(hooks, TagId::lite130, MSG_LIGHT_TURN_ON, 0.0);
                    self.tag_msg(hooks, TagId::lite304, MSG_LIGHT_ON_TIMED, 0.0);
                }
                self.show_mission(hooks, 155, TEXT_FOREVER);
                return;
            }
            CODE_HIT => {}
            _ => return,
        }
        if self.control.tag(TagId::a_kout2) != caller {
            return;
        }
        self.tag_msg(hooks, TagId::lite304, MSG_LIGHT_TURN_OFF, 0.0);
        self.tag_msg(hooks, TagId::lite130, MSG_LIGHT_TURN_OFF, 0.0);
        self.set_tag_state(TagId::lite198, MODE_SELECT_MISSION);
        self.control_mission_control(hooks, MC_START, None);
        // anders als `mission_complete`: erst die Prämie, der Abschlusstext kommt in die Info-Box
        let score = self.control_special_add_score(MAELSTROM_AWARD);
        let text = self.format_award(hooks, score);
        self.show_info(hooks, RC_MAELSTROM_DONE, MISSION_START_SECONDS);
        self.award_rank(hooks, &text, MAELSTROM_RANK_STEPS, TagId::soundwave9);
    }
}

#[cfg(test)]
mod tests {
}
