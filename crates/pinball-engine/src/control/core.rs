//! Kern der Regel-Engine (`control_core.c`): Tag-Verknüpfung, Tisch-Helfer, Dispatcher, Rang, Cheats.
//!
//! 1:1-Port von `control_core.c` (Schritt G2). Die Spielfeld-Handler (G3) und die
//! Missions-Controller (G4) hängen über [`Handler`] bzw. [`TableHooks::mission_controller`] ein.

use super::data::{CONTROL_INFO, CONTROL_INFO_COUNT, CONTROL_SIMPLE_TAGS};
use super::tags::{Handler, TAG_COUNT, TagId};
use crate::components::base::{ComponentId, ControlHandlerId};
use crate::table::{Comp, Table};
use crate::table_dispatch::TableHooks;

// Light- / Lichtgruppen- / Sound-Nachrichten
const LIGHT_TURN_OFF: i32 = 19;
const LIGHT_FLASH_TIMED: i32 = 9;
const LIGHT_TILT_OFF: i32 = 7;
const LIGHTGROUP_SET_ON_COUNT: i32 = 23;
const LIGHTGROUP_SET_OFF_COUNT: i32 = 11;
const MSG_TILT: i32 = 1011;
const MSG_PLUNGER_RESET: i32 = 1016;

// rc-String-IDs
const RC_REPLAY: i32 = 0;
const RC_BALL_LOCKED: i32 = 1;
const RC_BONUS: i32 = 4;
const RC_EXTRA_BALL: i32 = 9;
const RC_JACKPOT: i32 = 15;
const RC_MULTIBALL: i32 = 16;
const RC_FLAGS: i32 = 51;
const RC_BONUS_HOLD: i32 = 52;

/// `MESSAGE_TIME` (`0x40000000`): Standard-Anzeigedauer des Info-Textes.
pub const MESSAGE_TIME: f32 = 2.0;
const TIMED_LIGHT_SECONDS: f32 = 60.0;

// `lite198`-Modi, in denen das Wurmloch-Ziel eingefroren ist
const WORMHOLE_FROZEN_MODE_A: i32 = 16;
const WORMHOLE_FROZEN_MODE_B: i32 = 22;
const WORMHOLE_FROZEN_MODE_C: i32 = 23;
const WORMHOLE_DESTINATIONS: i32 = 3;

const MSG_SCORING_CHANGED: i32 = 1019;
const MSG_MISSION_TEXT_EXPIRED: i32 = 67;
const MSG_MISSION_UNSELECT: i32 = 66;
const MSG_FUEL_EMPTY: i32 = 47;
const MSG_FUEL_CHANGED: i32 = 60;
const MSG_TEXTBOX_EXPIRED: i32 = 1009;

const LIGHTGROUP_RESET_ALL: i32 = 34;
const LIGHTGROUP_ALL_OFF: i32 = 20;
const LIGHTGROUP_FLASH_ALL: i32 = 16;
const LIGHTGROUP_GET_ON_COUNT: i32 = 37;
const LIGHTGROUP_GET_LIGHT_COUNT: i32 = 38;
const LIGHTGROUP_LIGHT_NEXT: i32 = 41;
const LIGHTGROUP_FLASH_LAST: i32 = 27;
const BARGRAPH_GET_LEVEL: i32 = 37;

const RC_RANK_PROMOTION_FMT: i32 = 83;
const RC_FUEL_EMPTY: i32 = 109;
const RC_FUEL_LOW: i32 = 116;
/// `g_pb_rank_name_ids`: rc-Strings der neun Ränge.
pub(super) const RANK_NAME_IDS: [i32; 9] = [84, 85, 86, 87, 88, 89, 90, 91, 92];

const RANK_COUNT: i32 = 9;
const RANK_TEXT_SECONDS: f32 = 8.0;
const FUEL_TEXT_SECONDS: f32 = 4.0;
const RANK_FLASH_SECONDS: f32 = 5.0;
/// `MODE_NO_MISSION`.
pub const MODE_NO_MISSION: i32 = 1;

/// Anzahl der Mission-Controller (`PB_MC_COUNT`); `PB_MC_UNSELECT_MISSION` (19) ist ungenutzt.
pub const MC_COUNT: i32 = 33;
pub const MC_UNSELECT_MISSION: i32 = 19;

/// Das eine Argument eines `snprintf`-Aufrufs der Regel-Engine.
pub enum FormatArg<'a> {
    None,
    Int(i32),
    Str(&'a str),
}

/// `snprintf(buf, 64, fmt, arg)`: unterstützt `%d`/`%i`/`%u`/`%s`/`%%` mit Flags `-`/`0`, Breite und `l`/`h`;
/// schneidet bei 63 Bytes ab.
pub fn c_format(fmt: &str, arg: FormatArg<'_>) -> String {
    c_format_sized(fmt, arg, 64)
}

/// Wie [`c_format`] für einen Puffer von `size` Bytes (Ergebnis höchstens `size - 1` Bytes).
pub fn c_format_sized(fmt: &str, arg: FormatArg<'_>, size: usize) -> String {
    let mut out = String::new();
    let b: Vec<char> = fmt.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] != '%' {
            out.push(b[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i < b.len() && b[i] == '%' {
            out.push('%');
            i += 1;
            continue;
        }
        let (mut left, mut zero) = (false, false);
        while i < b.len() && matches!(b[i], '-' | '0' | '+' | ' ' | '#') {
            match b[i] {
                '-' => left = true,
                '0' => zero = true,
                _ => {}
            }
            i += 1;
        }
        let mut width = 0usize;
        while i < b.len() && b[i].is_ascii_digit() {
            width = width * 10 + b[i].to_digit(10).unwrap() as usize;
            i += 1;
        }
        while i < b.len() && matches!(b[i], 'l' | 'h') {
            i += 1;
        }
        let Some(&conv) = b.get(i) else { break };
        i += 1;
        let text = match (conv, &arg) {
            ('d' | 'i', FormatArg::Int(v)) => v.to_string(),
            ('u', FormatArg::Int(v)) => (*v as u32).to_string(),
            ('s', FormatArg::Str(s)) => (*s).to_string(),
            _ => String::new(),
        };
        let pad = width.saturating_sub(text.chars().count());
        if left {
            out.push_str(&text);
            out.extend(std::iter::repeat_n(' ', pad));
        } else if zero && conv != 's' {
            let (sign, digits) = text.strip_prefix('-').map_or(("", text.as_str()), |d| ("-", d));
            out.push_str(sign);
            out.extend(std::iter::repeat_n('0', pad));
            out.push_str(digits);
        } else {
            out.extend(std::iter::repeat_n(' ', pad));
            out.push_str(&text);
        }
    }
    truncate_c_buffer(out, size)
}

/// Schneidet wie `snprintf` mit Puffergröße `size` auf `size - 1` Bytes ab.
pub(crate) fn truncate_c_buffer(mut s: String, size: usize) -> String {
    let max = size - 1;
    if s.len() > max {
        let mut cut = max;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
    }
    s
}

impl Table {
    // ------------------------------------------------------------------ Tag-Zugriff (control_internal.h)

    /// `tag_comp`.
    pub fn tag_comp(&self, tag: TagId) -> Option<ComponentId> {
        self.control.tag(tag)
    }

    /// `tag_component`: die Komponente hinter dem Tag (im vollständigen Tisch immer vorhanden).
    fn tag_component(&self, tag: TagId) -> &Comp {
        let id = self.control.tag(tag).unwrap_or_else(|| panic!("Tag {} nicht verknüpft", tag.name()));
        &self.comps[id.0]
    }

    /// `*tag_state(tag)`: der Zähler/Zustand (`MessageField`) der Komponente hinter dem Tag.
    pub fn tag_state(&self, tag: TagId) -> i32 {
        self.tag_component(tag).base().message_field
    }

    /// Setzt `MessageField` der Komponente hinter dem Tag.
    pub fn set_tag_state(&mut self, tag: TagId, value: i32) {
        let id = self.control.tag(tag).unwrap_or_else(|| panic!("Tag {} nicht verknüpft", tag.name()));
        self.comps[id.0].base_mut().message_field = value;
    }

    /// `tag_msg`: Nachricht an die Komponente hinter dem Tag (0, wenn der Tag nicht verknüpft ist).
    pub fn tag_msg(&mut self, hooks: &mut dyn TableHooks, tag: TagId, code: i32, value: f32) -> i32 {
        match self.control.tag(tag) {
            Some(id) => self.comp_message(hooks, id, code, value),
            None => 0,
        }
    }

    /// `show_info`: rc-String `id` in der Info-Textbox.
    pub fn show_info(&mut self, hooks: &mut dyn TableHooks, id: i32, seconds: f32) {
        let tb = self.control.tag(TagId::info_text_box);
        self.textbox_display(hooks, tb, id, seconds);
    }

    /// `show_info_int`: `sprintf(rc-String, wert)` in der Info-Textbox.
    pub fn show_info_int(&mut self, hooks: &mut dyn TableHooks, id: i32, value: i32, seconds: f32) {
        let text = c_format(&hooks.rc_string(id), FormatArg::Int(value));
        let tb = self.control.tag(TagId::info_text_box);
        self.textbox_display_text(tb, &text, seconds);
    }

    /// `show_mission`: rc-String `id` in der Missions-Textbox.
    pub fn show_mission(&mut self, hooks: &mut dyn TableHooks, id: i32, seconds: f32) {
        let tb = self.control.tag(TagId::mission_text_box);
        self.textbox_display(hooks, tb, id, seconds);
    }

    /// `sound_play(tag)`: spielt den Sound der `TSound`-Komponente hinter dem Tag; liefert die Dauer.
    pub fn tag_sound_play(&mut self, hooks: &mut dyn TableHooks, tag: TagId) -> f32 {
        let Some(id) = self.control.tag(tag) else { return 0.0 };
        let idx = match &self.comps[id.0] {
            Comp::Sound(s) => s.sound_index,
            _ => return 0.0,
        };
        self.play_sound(hooks, idx)
    }

    // ------------------------------------------------------------------ 3.10.3: Verknüpfung & Tisch-Helfer

    /// `0x0100BF8E`: `make_component_link` – löst den Tag einmalig über den `GroupName` auf.
    pub fn make_component_link(&mut self, tag: TagId) -> Option<ComponentId> {
        if let Some(linked) = self.control.tags[tag.index()] {
            return Some(linked);
        }
        let name = tag.name();
        let found = self.comps.iter().position(|c| c.base().name.as_deref() == Some(name))?;
        let id = ComponentId(found);
        self.control.tags[tag.index()] = Some(id);
        Some(id)
    }

    /// `0x0100C01D`: `control_make_links` (am Ende des Tisch-Konstruktors).
    pub fn make_links(&mut self) {
        self.control.tags = [None; TAG_COUNT];
        for (i, info) in CONTROL_INFO.iter().enumerate() {
            let Some(comp) = self.make_component_link(info.tag) else { continue };
            self.comps[comp.0].base_mut().control_handler_id = Some(ControlHandlerId(i));
            for (s, &score) in info.scores.iter().enumerate() {
                self.comps[comp.0].put_scoring(s, score);
            }
        }
        for &tag in &CONTROL_SIMPLE_TAGS {
            let _ = self.make_component_link(tag);
        }
    }

    /// `0x0100C092`: `light_on` – leuchtet, blinkt oder ist gehalten.
    pub fn light_on(&self, tag: TagId) -> bool {
        match self.control.tag(tag).map(|id| &self.comps[id.0]) {
            Some(Comp::Light(l)) => l.bmp_index != 0 || l.second_flag || l.flasher_active,
            _ => false,
        }
    }

    /// `0x0100C0BE`: `table_control_handler(code)`.
    pub fn control_table_handler(&mut self, hooks: &mut dyn TableHooks, code: i32) {
        if code != MSG_TILT {
            return;
        }
        self.control.tilt_flag = 0;
        self.tag_msg(hooks, TagId::lite77, LIGHT_TILT_OFF, 0.0);
    }

    /// `0x0100C0EE`: `table_set_replay`.
    pub fn control_set_replay(&mut self, hooks: &mut dyn TableHooks, seconds: f32) {
        self.tag_msg(hooks, TagId::lite199, LIGHT_TURN_OFF, 0.0);
        self.show_info(hooks, RC_REPLAY, seconds);
    }

    /// `0x0100C12A`: `table_set_multiball`.
    pub fn control_set_multiball(&mut self, hooks: &mut dyn TableHooks) {
        self.show_info(hooks, RC_MULTIBALL, MESSAGE_TIME);
    }

    /// `0x0100C14F`: `table_set_jackpot`.
    pub fn control_set_jackpot(&mut self, hooks: &mut dyn TableHooks) {
        self.score_special3_flag = true;
        self.tag_msg(hooks, TagId::lite60, LIGHT_FLASH_TIMED, TIMED_LIGHT_SECONDS);
        self.show_info(hooks, RC_JACKPOT, MESSAGE_TIME);
    }

    /// `0x0100C199`: `table_set_bonus`.
    pub fn control_set_bonus(&mut self, hooks: &mut dyn TableHooks) {
        self.score_special2_flag = true;
        self.tag_msg(hooks, TagId::lite59, LIGHT_FLASH_TIMED, TIMED_LIGHT_SECONDS);
        self.show_info(hooks, RC_BONUS, MESSAGE_TIME);
    }

    /// `0x0100C1E3`: `table_set_flag_lights`.
    pub fn control_set_flag_lights(&mut self, hooks: &mut dyn TableHooks) {
        self.tag_msg(hooks, TagId::lite20, LIGHT_FLASH_TIMED, TIMED_LIGHT_SECONDS);
        self.tag_msg(hooks, TagId::lite19, LIGHT_FLASH_TIMED, TIMED_LIGHT_SECONDS);
        self.tag_msg(hooks, TagId::lite61, LIGHT_FLASH_TIMED, TIMED_LIGHT_SECONDS);
        self.show_info(hooks, RC_FLAGS, MESSAGE_TIME);
    }

    /// `0x0100C24A`: `table_set_bonus_hold`.
    pub fn control_set_bonus_hold(&mut self, hooks: &mut dyn TableHooks) {
        self.tag_msg(hooks, TagId::lite58, LIGHT_TURN_OFF, 0.0);
        self.show_info(hooks, RC_BONUS_HOLD, MESSAGE_TIME);
    }

    /// `0x0100C281`: `table_bump_ball_sink_lock` – die dritte gesperrte Kugel startet Multiball.
    pub fn control_bump_ball_sink_lock(&mut self, hooks: &mut dyn TableHooks) {
        if self.ball_locked_counter == 2 {
            self.control_set_multiball(hooks);
            self.ball_locked_counter = 0;
            return;
        }
        self.ball_locked_counter += 1;
        self.tag_sound_play(hooks, TagId::soundwave44);
        self.show_info(hooks, RC_BALL_LOCKED, MESSAGE_TIME);
        if let Some(plunger) = self.plunger {
            self.comp_message(hooks, plunger, MSG_PLUNGER_RESET, 0.0);
        }
    }

    /// `0x0100C2F3`: `table_add_extra_ball`.
    pub fn control_add_extra_ball(&mut self, hooks: &mut dyn TableHooks, seconds: f32) {
        self.extra_balls += 1;
        self.tag_sound_play(hooks, TagId::soundwave28);
        self.show_info(hooks, RC_EXTRA_BALL, seconds);
    }

    /// `0x0100C335`: `SpecialAddScore` – `AddScore` ohne Multiplikator, Bonus und Jackpot.
    pub fn control_special_add_score(&mut self, score: i32) -> i32 {
        let jackpot_flag = self.score_special3_flag;
        self.score_special3_flag = false;
        let bonus_flag = self.score_special2_flag;
        self.score_special2_flag = false;
        let multiplier = self.score_multiplier;
        self.score_multiplier = 0;

        let added = self.add_score(score);

        self.score_special2_flag = bonus_flag;
        self.score_multiplier = multiplier;
        self.score_special3_flag = jackpot_flag;
        added
    }

    /// `0x0100C397`: `AdvanceWormHoleDestination` – dreht die Sink-Pfeile 1 -> 2 -> 3 -> 1.
    pub fn control_advance_worm_hole_destination(&mut self, hooks: &mut dyn TableHooks, force: i32) {
        let mode = self.tag_state(TagId::lite198);
        if mode == WORMHOLE_FROZEN_MODE_A || mode == WORMHOLE_FROZEN_MODE_B || mode == WORMHOLE_FROZEN_MODE_C {
            return;
        }
        let mut dest = self.tag_state(TagId::lite4);
        if force == 0 && dest == 0 {
            return;
        }
        dest += 1;
        if dest == WORMHOLE_DESTINATIONS + 1 {
            dest = 1;
        }
        self.tag_msg(hooks, TagId::bsink_arrow_lights, LIGHTGROUP_SET_ON_COUNT, dest as f32);
        self.tag_msg(hooks, TagId::bsink_arrow_lights, LIGHTGROUP_SET_OFF_COUNT, (WORMHOLE_DESTINATIONS - dest) as f32);
        if !self.light_on(TagId::lite4) {
            self.tag_msg(hooks, TagId::worm_hole_lights, LIGHT_TURN_OFF, 0.0);
            self.tag_msg(hooks, TagId::bsink_arrow_lights, LIGHT_TURN_OFF, 0.0);
        }
    }

    // ------------------------------------------------------------------ 3.10.4: Dispatcher, Rang & Cheats

    /// `0x01011EC9`: `control_handler(code, comp)` – führt die Regel der Komponente aus, danach die Mission.
    pub fn control_handler(&mut self, hooks: &mut dyn TableHooks, code: i32, comp: ComponentId) {
        if let Some(ControlHandlerId(i)) = self.comps[comp.0].base().control_handler_id
            && i < CONTROL_INFO_COUNT
        {
            let info = &CONTROL_INFO[i];
            if code == MSG_SCORING_CHANGED {
                for (s, &score) in info.scores.iter().enumerate() {
                    self.comps[comp.0].put_scoring(s, score);
                }
            }
            self.run_handler(hooks, info.handler, code, Some(comp));
        }
        self.control_mission_control(hooks, code, Some(comp));
    }

    /// Ruft die Regel-Funktion `handler` auf (Spielfeld-Handler: Schritt G3, Missionen: G4).
    fn run_handler(&mut self, hooks: &mut dyn TableHooks, handler: Handler, code: i32, caller: Option<ComponentId>) {
        self.run_field_handler(hooks, handler, code, caller);
    }

    /// `dispatch_mission`: Controller zum `lite198`-Modus; alles hinter der Tabelle wählt die Mission ab.
    fn dispatch_mission(&mut self, hooks: &mut dyn TableHooks, mode: i32, code: i32, comp: Option<ComponentId>) {
        if !(0..MC_COUNT).contains(&mode) || mode == MC_UNSELECT_MISSION {
            self.control_unselect_mission_controller(hooks, code, comp);
            return;
        }
        hooks.mission_controller(self, mode, code, comp);
    }

    /// `0x01011BB5`: `MissionControl(code, comp)`.
    pub fn control_mission_control(&mut self, hooks: &mut dyn TableHooks, mut code: i32, comp: Option<ComponentId>) {
        let Some(mode_light) = self.control.tag(TagId::lite198) else { return };
        let mode = self.comps[mode_light.0].base().message_field;

        if code == MSG_FUEL_EMPTY {
            // Treibstoff leer während einer Mission: abbrechen
            if self.control.tag(TagId::fuel_bargraph) == comp && mode > MODE_NO_MISSION {
                self.tag_msg(hooks, TagId::l_trek_lights, LIGHTGROUP_RESET_ALL, 0.0);
                self.tag_msg(hooks, TagId::l_trek_lights, LIGHTGROUP_ALL_OFF, 0.0);
                self.tag_msg(hooks, TagId::r_trek_lights, LIGHTGROUP_RESET_ALL, 0.0);
                self.tag_msg(hooks, TagId::r_trek_lights, LIGHTGROUP_ALL_OFF, 0.0);
                self.show_mission(hooks, RC_FUEL_EMPTY, FUEL_TEXT_SECONDS);
                self.set_tag_state(TagId::lite198, MODE_NO_MISSION);
                self.control_mission_control(hooks, MSG_MISSION_UNSELECT, None);
            }
        } else if code == MSG_FUEL_CHANGED {
            let fuel = self.control.tag(TagId::fuel_bargraph);
            if fuel == comp && mode != 0 {
                if let Some(fuel) = fuel
                    && self.comp_message(hooks, fuel, BARGRAPH_GET_LEVEL, 0.0) == 1
                {
                    self.show_mission(hooks, RC_FUEL_LOW, FUEL_TEXT_SECONDS);
                }
            } else if self.control.tag(TagId::mission_text_box) == comp {
                code = MSG_MISSION_TEXT_EXPIRED;
            }
        } else if code == MSG_TEXTBOX_EXPIRED {
            code = MSG_MISSION_TEXT_EXPIRED;
        }

        // der beim Eintritt gelesene Modus, auch wenn der Abbruch oben ihn geändert hat
        self.dispatch_mission(hooks, mode, code, comp);
    }

    /// `0x01011B98`: `UnselectMissionController`.
    pub fn control_unselect_mission_controller(&mut self, hooks: &mut dyn TableHooks, _code: i32, _comp: Option<ComponentId>) {
        self.set_tag_state(TagId::lite198, MODE_NO_MISSION);
        self.control_mission_control(hooks, MSG_MISSION_UNSELECT, None);
    }

    /// "Promoted to <rank>" in der Missions-Textbox samt Beförderungs-Sound.
    fn announce_rank(&mut self, hooks: &mut dyn TableHooks, rank: i32) {
        let name = hooks.rc_string(RANK_NAME_IDS[rank as usize]);
        let format = hooks.rc_string(RC_RANK_PROMOTION_FMT);
        let text = c_format(&format, FormatArg::Str(&name));
        let tb = self.control.tag(TagId::mission_text_box);
        self.textbox_display_text(tb, &text, RANK_TEXT_SECONDS);
        self.tag_sound_play(hooks, TagId::soundwave10);
    }

    /// `0x0100E111`: `cheat_bump_rank`.
    pub fn control_cheat_bump_rank(&mut self, hooks: &mut dyn TableHooks) {
        let rank = self.tag_msg(hooks, TagId::middle_circle, LIGHTGROUP_GET_ON_COUNT, 0.0);
        if rank >= RANK_COUNT {
            return;
        }
        self.tag_msg(hooks, TagId::middle_circle, LIGHTGROUP_LIGHT_NEXT, MESSAGE_TIME);
        self.announce_rank(hooks, rank);
    }

    /// `0x0100E50B`: `AddRankProgress` – liefert 1, wenn der äußere Kreis einen Rang vollendet hat.
    pub fn control_add_rank_progress(&mut self, hooks: &mut dyn TableHooks, steps: i32) -> i32 {
        self.tag_msg(hooks, TagId::lite16, LIGHT_TURN_OFF, 0.0);
        let mut i = steps;
        while i > 0 {
            self.tag_msg(hooks, TagId::outer_circle, LIGHTGROUP_LIGHT_NEXT, MESSAGE_TIME);
            i -= 1;
        }
        let lit = self.tag_msg(hooks, TagId::outer_circle, LIGHTGROUP_GET_ON_COUNT, 0.0);
        let total = self.tag_msg(hooks, TagId::outer_circle, LIGHTGROUP_GET_LIGHT_COUNT, 0.0);
        if lit != total {
            if lit >= total.wrapping_mul(3) / 4 {
                self.tag_msg(hooks, TagId::middle_circle, LIGHTGROUP_FLASH_LAST, -1.0);
            }
            return 0;
        }

        self.tag_msg(hooks, TagId::outer_circle, LIGHTGROUP_FLASH_ALL, RANK_FLASH_SECONDS);
        self.tag_msg(hooks, TagId::middle_circle, LIGHTGROUP_RESET_ALL, 0.0);
        let rank = self.tag_msg(hooks, TagId::middle_circle, LIGHTGROUP_GET_ON_COUNT, 0.0);
        if rank < RANK_COUNT {
            self.tag_msg(hooks, TagId::middle_circle, LIGHTGROUP_LIGHT_NEXT, RANK_FLASH_SECONDS);
            self.announce_rank(hooks, rank);
        }
        1
    }

    /// Das letzte `X` von "1max" / "bmax" / "gmax" / "rmax".
    fn bdoor_execute(&mut self, hooks: &mut dyn TableHooks, state: i32) {
        match state {
            0x3F => self.control_add_extra_ball(hooks, MESSAGE_TIME), // 1max: Extraball
            0x53 => self.control.tilt_flag = 1,                       // bmax
            0x67 => hooks.gravity_well_kickout_control(self, 64, None), // gmax: Gravitationsbrunnen öffnen
            0x7B => self.control_cheat_bump_rank(hooks),              // rmax: nächster Rang
            _ => return,
        }
        self.cheats_used = 1;
    }

    /// `0x0100E1B0`: `pbctrl_bdoor_controller(key)` – getippte Tastenfolgen, solange keine Mission gewählt ist.
    pub fn control_bdoor_controller(&mut self, hooks: &mut dyn TableHooks, key: i32) {
        if self.tag_state(TagId::lite198) != 0 {
            return;
        }
        const AFTER_SPACE: &[i32] = &[0x1A];
        const AFTER_A: &[i32] = &[0x05, 0x3E, 0x52, 0x66, 0x7A];
        const AFTER_D: &[i32] = &[0x16, 0x17];
        const AFTER_E: &[i32] = &[0x03, 0x18, 0x1C, 0x2C];
        const AFTER_I: &[i32] = &[0x01, 0x0A, 0x15];
        const AFTER_M: &[i32] = &[0x04, 0x3D, 0x51, 0x65, 0x79];
        const AFTER_N: &[i32] = &[0x02, 0x09, 0x19];
        const AFTER_O: &[i32] = &[0x08, 0x2A];
        const AFTER_S: &[i32] = &[0x0C, 0x1D, 0x2D];
        const AFTER_T: &[i32] = &[0x1B, 0x06, 0x2B];
        const AFTER_U: &[i32] = &[0x29];
        let advance = |state: i32, states: &[i32]| if states.contains(&state) { state + 1 } else { 0 };
        let start = |state: i32, first: i32| if state == 0 { first } else { 0 };

        let state = self.control.bdoor_state;
        let next = match u8::try_from(key).map(char::from) {
            Ok(' ') => advance(state, AFTER_SPACE),
            Ok('1') => start(state, 0x3D),
            Ok('A') => advance(state, AFTER_A),
            Ok('B') => start(state, 0x51),
            Ok('C') => match state {
                0 => 0x01,
                0x0B => 0x0C,
                _ => 0,
            },
            Ok('D') => advance(state, AFTER_D),
            Ok('E') => advance(state, AFTER_E),
            Ok('G') => start(state, 0x65),
            Ok('H') => start(state, 0x15),
            Ok('I') => advance(state, AFTER_I),
            Ok('M') => advance(state, AFTER_M),
            Ok('N') => advance(state, AFTER_N),
            Ok('O') => advance(state, AFTER_O),
            Ok('Q') => start(state, 0x29),
            Ok('R') => match state {
                0 => 0x79,
                0x07 => 0x08,
                _ => 0,
            },
            Ok('S') => advance(state, AFTER_S),
            Ok('T') => {
                if state == 0x1E {
                    // "hidden test"
                    self.control.cheat_mode = 1;
                    self.cheats_used = 1;
                    0
                } else {
                    advance(state, AFTER_T)
                }
            }
            Ok('U') => advance(state, AFTER_U),
            Ok('X') => {
                self.bdoor_execute(hooks, state);
                0
            }
            _ => 0,
        };
        self.control.bdoor_state = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::data::{CONTROL_INFO, CONTROL_SIMPLE_TAGS};
    use crate::control::tags::TAG_NAMES;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tag_tables_are_consistent() {
        for (i, tag) in TagId::ALL.iter().enumerate() {
            assert_eq!(tag.index(), i);
            assert_eq!(tag.name(), TAG_NAMES[i]);
        }
        // jeder Regel-Eintrag hat einen eigenen Tag; einfache Tags sind nicht zugleich Regel-Tags mit Handler
        let mut seen = [false; TAG_COUNT];
        for info in &CONTROL_INFO {
            assert!(!seen[info.tag.index()], "{} doppelt", info.tag.name());
            seen[info.tag.index()] = true;
        }
        assert_eq!(CONTROL_SIMPLE_TAGS.len(), 142);
        assert_eq!(CONTROL_INFO.len(), CONTROL_INFO_COUNT);
        assert_eq!(TagId::lite198.name(), "lite198");
        assert_eq!(TagId::goal_lights.index(), TAG_COUNT - 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn snprintf_emulation_replaces_s_and_truncates_to_63_bytes() {
        assert_eq!(c_format("Promoted to %s!", FormatArg::Str("Ace")), "Promoted to Ace!");
        assert_eq!(c_format("Score %d pts", FormatArg::Int(-42)), "Score -42 pts");
        assert_eq!(c_format("[%5d][%-5d][%05d]", FormatArg::Int(7)), "[    7][7    ][00007]");
        assert_eq!(c_format("%ld", FormatArg::Int(1_000_000)), "1000000");
        assert_eq!(c_format("100%% %s", FormatArg::Str("x")), "100% x");
        assert_eq!(c_format("a%db", FormatArg::None), "ab");
        let long = c_format("%s", FormatArg::Str(&"a".repeat(100)));
        assert_eq!(long.len(), 63);
        assert_eq!(truncate_c_buffer("abc".to_string(), 4), "abc");
        assert_eq!(truncate_c_buffer("abcd".to_string(), 4), "abc");
    }
}
