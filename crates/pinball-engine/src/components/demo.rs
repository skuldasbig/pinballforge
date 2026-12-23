//! Demo-Steuerungskomponente (`TDemo`).
//!
//! 1:1-Port von `demo.c` (Schritt F11), vollständig ohne `unsafe`.

use crate::components::base::{CollisionBase, ComponentId, install_wall};
use crate::math::Vec3;
use crate::physics::edges::{Edge, EdgeId, EdgeManager};
use crate::rng::MsvcRng;
use crate::timer::TimerQueue;

pub const PB_RAND_SCALE: f64 = f64::from_bits(0x3F00_0020_0040_0080);

pub const DEMO_WALL_LEFT_ZONE: i32 = 1400;
pub const DEMO_WALL_LEFT_FLIP: i32 = 1401;
pub const DEMO_WALL_RIGHT_ZONE: i32 = 1402;
pub const DEMO_WALL_RIGHT_FLIP: i32 = 1403;
pub const DEMO_WALL_PLUNGER: i32 = 1404;

pub const MSG_LEFT_FLIPPER_DOWN: i32 = 1000;
pub const MSG_LEFT_FLIPPER_UP: i32 = 1001;
pub const MSG_RIGHT_FLIPPER_DOWN: i32 = 1002;
pub const MSG_RIGHT_FLIPPER_UP: i32 = 1003;
pub const MSG_PLUNGER_PULL: i32 = 1004;
pub const MSG_PLUNGER_RELEASE: i32 = 1005;
pub const MSG_NEW_GAME: i32 = 1014;
pub const MSG_GAME_OVER: i32 = 1022;
pub const MSG_RESET: i32 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoCb {
    PlungerRelease,
    UnFlipLeft,
    UnFlipRight,
    FlipLeft,
    FlipRight,
    NewGameRestart,
}

pub(crate) fn jittered_delay(rng: &mut MsvcRng, base: f32, spread: f32) -> f32 {
    let sum = f64::from(base) + f64::from(spread);
    let r = rng.next_i32();
    (sum - (f64::from(r) * PB_RAND_SCALE) * (f64::from(spread) + f64::from(spread))) as f32
}

/// `TDemo` (`demo.c:49-266`).
#[derive(Debug, Clone)]
pub struct Demo {
    pub coll: CollisionBase,
    pub restart_game_timer: i32,
    pub plunger_timer: i32,
    pub flip_left_timer: i32,
    pub flip_right_timer: i32,
    pub flip_left_flag: bool,
    pub flip_right_flag: bool,
    pub flip_timer_time: f32,
    pub flip_timer_random: f32,
    pub unflip_timer_time: f32,
    pub unflip_timer_random: f32,
    pub edge1: Option<EdgeId>,
    pub edge2: Option<EdgeId>,
    pub edge3: Option<EdgeId>,
    /// Zuordnung `EdgeId -> wall_id` (1400..=1404).
    pub wall_ids: Vec<(EdgeId, i32)>,
}

impl Demo {
    /// `0x0101A2B5`: `pb_tdemo_ctor`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mut coll: CollisionBase,
        wall_obj: usize,
        collision_group: u32,
        comp_offset: f32,
        timings: Option<[f32; 4]>,
        wall_pts: [&[f32]; 5],
        edges: &mut Vec<Edge>,
        mgr: &mut EdgeManager,
    ) -> Self {
        coll.base.message_field = 0;
        coll.base.unused_base_flag = false;
        coll.base.active_flag = false;
        let [ft, fr, uft, ufr] = timings.unwrap_or([0.2, 0.1, 0.2, 0.1]);

        let ids = [
            DEMO_WALL_LEFT_ZONE,
            DEMO_WALL_LEFT_FLIP,
            DEMO_WALL_RIGHT_ZONE,
            DEMO_WALL_RIGHT_FLIP,
            DEMO_WALL_PLUNGER,
        ];
        let mut wall_ids = Vec::new();
        let mut last_edges: [Option<EdgeId>; 5] = [None; 5];
        for i in 0..5 {
            let off = if ids[i] == DEMO_WALL_PLUNGER { comp_offset } else { 0.0 };
            let start = coll.edge_list.len();
            let last = install_wall(
                wall_pts[i],
                wall_obj,
                false,
                collision_group,
                off,
                edges,
                mgr,
                &mut coll.edge_list,
            );
            last_edges[i] = last;
            for &eid in &coll.edge_list[start..] {
                wall_ids.push((eid, ids[i]));
            }
        }

        Self {
            coll,
            restart_game_timer: 0,
            plunger_timer: 0,
            flip_left_timer: 0,
            flip_right_timer: 0,
            flip_left_flag: false,
            flip_right_flag: false,
            flip_timer_time: ft,
            flip_timer_random: fr,
            unflip_timer_time: uft,
            unflip_timer_random: ufr,
            edge1: last_edges[0],
            edge2: last_edges[2],
            edge3: last_edges[4],
            wall_ids,
        }
    }

    pub fn wall_id_for_edge(&self, edge_id: EdgeId) -> Option<i32> {
        self.wall_ids.iter().find(|(e, _)| *e == edge_id).map(|(_, w)| *w)
    }

    /// `0x01016F21`: `pb_tdemo_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision<F>(
        &mut self,
        edge_id: EdgeId,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        time_next: f32,
        self_id: ComponentId,
        cb_map: &impl Fn(DemoCb) -> u32,
        ball_pos: &mut Vec3,
        ball_accel: &mut f32,
        ball_inv_radius: f32,
        next_pos: Vec3,
        coef: f32,
        mut send_table: F,
    ) where
        F: FnMut(i32, f32),
    {
        let Some(wall) = self.wall_id_for_edge(edge_id) else {
            return;
        };
        *ball_accel = (f64::from(*ball_accel) - f64::from(coef)) as f32;
        ball_pos.x = next_pos.x;
        ball_pos.y = next_pos.y;

        match wall {
            DEMO_WALL_LEFT_ZONE => {
                if self.flip_left_timer == 0 && !self.flip_left_flag {
                    let delay = jittered_delay(rng, self.flip_timer_time, self.flip_timer_random);
                    self.flip_left_timer =
                        timers.set(time_ticks, delay, self_id.0 as u32, cb_map(DemoCb::FlipLeft));
                }
            }
            DEMO_WALL_LEFT_FLIP => {
                self.flip_left(rng, timers, time_ticks, time_next, self_id, cb_map, &mut send_table);
            }
            DEMO_WALL_RIGHT_ZONE => {
                if self.flip_right_timer == 0 && !self.flip_right_flag {
                    let delay = jittered_delay(rng, self.flip_timer_time, self.flip_timer_random);
                    self.flip_right_timer =
                        timers.set(time_ticks, delay, self_id.0 as u32, cb_map(DemoCb::FlipRight));
                }
            }
            DEMO_WALL_RIGHT_FLIP => {
                self.flip_right(rng, timers, time_ticks, time_next, self_id, cb_map, &mut send_table);
            }
            DEMO_WALL_PLUNGER if self.plunger_timer == 0 => {
                send_table(MSG_PLUNGER_PULL, ball_inv_radius);
                let r = rng.next_i32();
                let delay = (f64::from(r) * PB_RAND_SCALE + 2.0) as f32;
                self.plunger_timer = timers.set(
                    time_ticks,
                    delay,
                    self_id.0 as u32,
                    cb_map(DemoCb::PlungerRelease),
                );
            }
            _ => {}
        }
    }

    /// `0x01016D62`: `pb_tdemo_plunger_release`
    pub fn plunger_release<F: FnMut(i32, f32)>(&mut self, time_next: f32, mut send_table: F) {
        self.plunger_timer = 0;
        send_table(MSG_PLUNGER_RELEASE, time_next);
    }

    /// `0x01016DC0`: `pb_tdemo_unflip_left`
    pub fn unflip_left<F: FnMut(i32, f32)>(&mut self, time_next: f32, mut send_table: F) {
        if self.flip_left_flag {
            send_table(MSG_LEFT_FLIPPER_UP, time_next);
        }
        self.flip_left_flag = false;
    }

    /// `0x01016D8D`: `pb_tdemo_unflip_right`
    pub fn unflip_right<F: FnMut(i32, f32)>(&mut self, time_next: f32, mut send_table: F) {
        if self.flip_right_flag {
            send_table(MSG_RIGHT_FLIPPER_UP, time_next);
        }
        self.flip_right_flag = false;
    }

    /// `0x01016E70`: `pb_tdemo_flip_left`
    #[allow(clippy::too_many_arguments)]
    pub fn flip_left<F: FnMut(i32, f32)>(
        &mut self,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        time_next: f32,
        self_id: ComponentId,
        cb_map: &impl Fn(DemoCb) -> u32,
        mut send_table: F,
    ) {
        if self.flip_left_flag {
            return;
        }
        if self.flip_left_timer != 0 {
            timers.kill(self.flip_left_timer);
            self.flip_left_timer = 0;
        }
        send_table(MSG_LEFT_FLIPPER_DOWN, time_next);
        self.flip_left_flag = true;
        let hold = jittered_delay(rng, self.unflip_timer_time, self.unflip_timer_random);
        let _ = timers.set(time_ticks, hold, self_id.0 as u32, cb_map(DemoCb::UnFlipLeft));
    }

    /// `0x01016DF3`: `pb_tdemo_flip_right`
    #[allow(clippy::too_many_arguments)]
    pub fn flip_right<F: FnMut(i32, f32)>(
        &mut self,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        time_next: f32,
        self_id: ComponentId,
        cb_map: &impl Fn(DemoCb) -> u32,
        mut send_table: F,
    ) {
        if self.flip_right_flag {
            return;
        }
        if self.flip_right_timer != 0 {
            timers.kill(self.flip_right_timer);
            self.flip_right_timer = 0;
        }
        send_table(MSG_RIGHT_FLIPPER_DOWN, time_next);
        self.flip_right_flag = true;
        let hold = jittered_delay(rng, self.unflip_timer_time, self.unflip_timer_random);
        let _ = timers.set(time_ticks, hold, self_id.0 as u32, cb_map(DemoCb::UnFlipRight));
    }

    /// `0x01016EED`: `pb_tdemo_new_game_restart_timer`
    pub fn new_game_restart_timer<F: FnMut(i32, f32)>(
        &mut self,
        player_count: i32,
        mut send_table: F,
    ) {
        send_table(MSG_NEW_GAME, player_count as f32);
        self.restart_game_timer = 0;
    }

    /// `0x01017074`: `pb_tdemo_message`
    #[allow(clippy::too_many_arguments)]
    pub fn message<F: FnMut(i32, f32)>(
        &mut self,
        timers: &mut TimerQueue,
        time_ticks: i32,
        time_next: f32,
        self_id: ComponentId,
        cb_map: &impl Fn(DemoCb) -> u32,
        code: i32,
        _value: f32,
        mut send_table: F,
    ) -> i32 {
        match code {
            MSG_NEW_GAME => {
                if self.restart_game_timer != 0 {
                    timers.kill(self.restart_game_timer);
                }
                self.restart_game_timer = 0;
            }
            MSG_GAME_OVER => {
                if self.restart_game_timer != 0 {
                    timers.kill(self.restart_game_timer);
                }
                self.restart_game_timer = 0;
                if self.coll.base.active_flag {
                    self.restart_game_timer = timers.set(
                        time_ticks,
                        5.0,
                        self_id.0 as u32,
                        cb_map(DemoCb::NewGameRestart),
                    );
                }
            }
            MSG_RESET => {
                if self.flip_left_timer != 0 {
                    timers.kill(self.flip_left_timer);
                }
                self.flip_left_timer = 0;
                if self.flip_right_timer != 0 {
                    timers.kill(self.flip_right_timer);
                }
                self.flip_right_timer = 0;
                if self.flip_left_flag {
                    self.unflip_left(time_next, &mut send_table);
                }
                if self.flip_right_flag {
                    self.unflip_right(time_next, &mut send_table);
                }
                if self.plunger_timer != 0 {
                    self.plunger_release(time_next, &mut send_table);
                }
            }
            _ => {}
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn demo_actions_and_rng_cross_target() {
        let mut mgr = EdgeManager::new(-10.0, -10.0, 20.0, 20.0);
        let mut edges = Vec::new();
        let line = [2.0f32, -1.0, 0.0, 1.0, 0.0];
        let mut demo = Demo::new(
            CollisionBase::new(Some(1), None, 0.0, 0.5, 0.9, 0.0, 0, 0),
            0,
            1,
            0.3,
            None,
            [&line, &line, &line, &line, &line],
            &mut edges,
            &mut mgr,
        );
        assert_eq!(demo.wall_ids.len(), 5);
        let cb = |c: DemoCb| match c {
            DemoCb::PlungerRelease => 1,
            DemoCb::UnFlipLeft => 2,
            DemoCb::UnFlipRight => 3,
            DemoCb::FlipLeft => 4,
            DemoCb::FlipRight => 5,
            DemoCb::NewGameRestart => 6,
        };
        let mut tq = TimerQueue::new(64);
        let mut rng = MsvcRng::new(1337);
        let mut log = Vec::new();
        let mut pos = Vec3::default();
        let mut acc = 1.0;

        // Plunger zone triggers MSG_PLUNGER_PULL with ball_inv_radius and schedules release in [2.0, 3.0]s
        demo.collision(demo.edge3.unwrap(), &mut rng, &mut tq, 0, 0.016, ComponentId(1), &cb, &mut pos, &mut acc, 3.33, Vec3::default(), 0.0, |c, v| log.push((c, v.to_bits())));
        assert_eq!(rng.calls(), 1);
        assert_eq!(log, vec![(MSG_PLUNGER_PULL, 3.33_f32.to_bits())]);
        assert_ne!(demo.plunger_timer, 0);
        let mut fired = Vec::new();
        tq.check(1999, |_, cb, id, caller| fired.push((id, caller, cb)));
        assert!(fired.is_empty(), "plunger release must be >= 2.0s");
        tq.check(3001, |_, cb, id, caller| fired.push((id, caller, cb)));
        assert_eq!(fired.len(), 1, "plunger release must fire by 3.0s");
        assert_eq!(fired[0].2, 1);

        // Left zone schedules FlipLeft timer (1 RNG call)
        demo.collision(demo.edge1.unwrap(), &mut rng, &mut tq, 10, 0.016, ComponentId(1), &cb, &mut pos, &mut acc, 3.33, Vec3::default(), 0.0, |c, v| log.push((c, v.to_bits())));
        assert_eq!(rng.calls(), 2);
        assert_ne!(demo.flip_left_timer, 0);

        // Left flip kills pending timer, emits DOWN, schedules unflip (1 RNG call)
        demo.flip_left(&mut rng, &mut tq, 20, 0.032, ComponentId(1), &cb, |c, v| log.push((c, v.to_bits())));
        assert_eq!(rng.calls(), 3);
        assert!(demo.flip_left_flag && demo.flip_left_timer == 0);
        assert_eq!(log.last().copied(), Some((MSG_LEFT_FLIPPER_DOWN, 0.032_f32.to_bits())));

        // Reset releases left flipper and plunger
        demo.message(&mut tq, 30, 0.048, ComponentId(1), &cb, MSG_RESET, 0.0, |c, v| log.push((c, v.to_bits())));
        assert!(!demo.flip_left_flag && demo.plunger_timer == 0);
        assert!(log.contains(&(MSG_LEFT_FLIPPER_UP, 0.048_f32.to_bits())));
        assert!(log.contains(&(MSG_PLUNGER_RELEASE, 0.048_f32.to_bits())));
    }

}
