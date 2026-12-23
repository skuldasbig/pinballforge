//! Regel-Engine (`control_*.c`, Phase G): Tags, Daten, Kern. Spielfeld-Handler (G3) und Missionen (G4).
//!
//! C hält den Zustand in Globals (`g_pb_control_tags`, `g_pb_control_tilt_flag`, `g_pb_control_bdoor_state`,
//! `g_pb_cheat_mode`); hier liegt er in [`ControlState`] im [`Table`](crate::table::Table).

pub mod core;
pub mod data;
pub mod field;
pub mod missions;
pub mod tags;

use crate::components::base::ComponentId;
use tags::{TAG_COUNT, TagId};

/// Zustand der Regel-Engine (C: Globals in `pb_runtime.c` / `control_data.c`).
#[derive(Debug, Clone)]
pub struct ControlState {
    /// `g_pb_control_tags[i].comp`: aufgelöste Komponente je Tag.
    pub tags: [Option<ComponentId>; TAG_COUNT],
    /// `g_pb_control_tilt_flag`.
    pub tilt_flag: i32,
    /// `g_pb_control_bdoor_state`: Position in den Hintertür-Tastenfolgen.
    pub bdoor_state: i32,
    /// `g_pb_cheat_mode` ("hidden test").
    pub cheat_mode: i32,
    /// `g_pb_extra_ball_armed`: die Extraball-Lichter dürfen vom Kicker eingeschaltet werden.
    pub extra_ball_armed: i32,
    /// `g_pb_waiting_deploy`: der Ball wartet auf den Abschuss (von `pb.c` gelesen).
    pub waiting_deploy: i32,
    /// `g_pb_high_scores[i].Score`: die fünf Bestenlisten-Punkte (vom Spiel gesetzt).
    pub high_scores: [i32; 5],
}

impl Default for ControlState {
    fn default() -> Self {
        Self { tags: [None; TAG_COUNT], tilt_flag: 0, bdoor_state: 0, cheat_mode: 0, extra_ball_armed: 0, waiting_deploy: 0, high_scores: [0; 5] }
    }
}

impl ControlState {
    /// `tag_comp`: die zum Tag gehörende Komponente.
    pub fn tag(&self, tag: TagId) -> Option<ComponentId> {
        self.tags[tag.index()]
    }
}
