//! Aktive Komponenten (`TBumper`, `TKickback`, `THole`, `TKickout`).
//!
//! 1:1-Port von `components_active.c` (Schritt F9), vollständig ohne `unsafe`.

use crate::components::base::{CollisionBase, ComponentId};
use crate::gfx::render::Renderer;
use crate::math::{Circle, Vec2, Vec3, normalize_2d};
use crate::physics::edges::{CircleEdge, Edge, EdgeId, EdgeManager};
use crate::physics::helpers::{basic_collision, throw_ball};
use crate::rng::MsvcRng;
use crate::timer::TimerQueue;

pub const BUMPER_HOLD_THRESHOLD: f32 = 1_000_000_000.0;

fn set_indexed_sprite(coll: &CollisionBase, renderer: &mut Renderer, x_offset: i32, y_offset: i32, idx: usize) {
    if let (Some(sp), Some(&bmp_id), Some(&zm_id)) = (
        coll.base.render_sprite,
        coll.base.bitmaps.get(idx),
        coll.base.zmaps.get(idx),
    ) && let Some((bx, by)) = renderer.bitmap(bmp_id).map(|b| (b.x_pos, b.y_pos))
    {
        renderer.render_sprite_set(sp, Some(bmp_id), Some(zm_id), bx - x_offset, by - y_offset);
    }
}

/// Gemeinsame kreisförmige Anziehungskraft für `THole` und `TKickout` (`components_active.c:383-403`).
pub fn active_circle_field_pull(
    circle: &Circle,
    field_force: f32,
    ball_pos: Vec3,
    ball_dir: Vec3,
    ball_speed: f32,
) -> Option<Vec2> {
    let dx = f64::from(circle.center.x) - f64::from(ball_pos.x);
    let dy = f64::from(circle.center.y) - f64::from(ball_pos.y);
    let mut delta = Vec3 {
        x: dx as f32,
        y: dy as f32,
        z: 0.0,
    };
    let dist_sq = dy * dy + dx * dx;
    if dist_sq > f64::from(circle.radius_sq) {
        return None;
    }
    normalize_2d(&mut delta);
    Some(Vec2 {
        x: (f64::from(delta.x) * f64::from(field_force)
            - f64::from(ball_dir.x) * f64::from(ball_speed)) as f32,
        y: (f64::from(delta.y) * f64::from(field_force)
            - f64::from(ball_dir.y) * f64::from(ball_speed)) as f32,
    })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BumperBackup {
    pub bmp_index: i32,
    pub message_field: i32,
}

/// `TBumper` (`components_active.c:35-183`).
#[derive(Debug, Clone)]
pub struct Bumper {
    pub coll: CollisionBase,
    pub bmp_index: i32,
    pub timer: i32,
    pub timer_time: f32,
    pub sound_index4: i32,
    pub sound_index3: i32,
    pub threshold_backup: f32,
    pub player_backup: [BumperBackup; 4],
    pub scores: [i32; 4],
}

impl Bumper {
    /// `0x0101944A`: `pb_tbumper_ctor`
    pub fn new(coll: CollisionBase, timer_time: f32, sound_index4: i32, sound_index3: i32) -> Self {
        let threshold_backup = coll.threshold;
        Self {
            coll,
            bmp_index: 0,
            timer: 0,
            timer_time,
            sound_index4,
            sound_index3,
            threshold_backup,
            player_backup: [BumperBackup::default(); 4],
            scores: [0; 4],
        }
    }

    /// `0x01015D0F`: `pb_tbumper_fire`
    // 1:1-Parameter von pb_tbumper_fire aus C plus explizite Rust-Referenzen.
    #[allow(clippy::too_many_arguments)]
    pub fn fire(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
    ) {
        let frame_idx = (self.bmp_index * 2 + 1) as usize;
        self.coll.threshold = BUMPER_HOLD_THRESHOLD;
        set_indexed_sprite(&self.coll, renderer, x_offset, y_offset, frame_idx);
        self.timer = timers.set(time_ticks, self.timer_time, self_id.0 as u32, timer_cb_id);
    }

    /// `0x01015CB2`: `pb_tbumper_timer_expired`
    pub fn timer_expired(&mut self, renderer: &mut Renderer, x_offset: i32, y_offset: i32) {
        let frame_idx = (self.bmp_index * 2) as usize;
        self.timer = 0;
        set_indexed_sprite(&self.coll, renderer, x_offset, y_offset, frame_idx);
        self.coll.threshold = self.threshold_backup;
    }

    /// `0x0101811D`: `pb_tbumper_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        next_pos: Vec3,
        normal: Vec3,
    ) -> (Option<i32>, Option<i32>) {
        let (hard_hit, sound_id) =
            self.coll
                .default_collision(tilt_lock, ball_pos, ball_dir, ball_speed, next_pos, normal);
        if hard_hit {
            self.fire(timers, renderer, x_offset, y_offset, time_ticks, self_id, timer_cb_id);
            return (sound_id, Some(63));
        }
        (sound_id, None)
    }

    /// `0x01015D79`: `pb_tbumper_message`
    /// Liefert `(played_sound_id, control_code)`.
    #[allow(clippy::too_many_arguments)]
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        current_player: usize,
        player_count: usize,
        code: i32,
        value: f32,
    ) -> (Option<i32>, Option<i32>) {
        match code {
            11 => {
                let mut idx = f64::from(value).floor() as i32;
                let max_m1 = self.coll.base.bitmaps.len() as i32 - 1;
                if 2 * idx > max_m1 {
                    idx = max_m1 / 2;
                }
                if idx < 0 {
                    idx = 0;
                }
                if idx != self.bmp_index {
                    let sid = if idx > self.bmp_index {
                        Some(self.sound_index4)
                    } else {
                        Some(self.sound_index3)
                    };
                    self.bmp_index = idx;
                    self.fire(timers, renderer, x_offset, y_offset, time_ticks, self_id, timer_cb_id);
                    return (sid, Some(11));
                }
                (None, None)
            }
            12 => {
                let max_m1 = self.coll.base.bitmaps.len() as i32 - 1;
                let mut idx = self.bmp_index + 1;
                if 2 * idx > max_m1 {
                    idx = max_m1 / 2;
                }
                self.message(timers, renderer, x_offset, y_offset, time_ticks, self_id, timer_cb_id, current_player, player_count, 11, idx as f32)
            }
            13 => {
                let mut idx = self.bmp_index - 1;
                if idx < 0 {
                    idx = 0;
                }
                self.message(timers, renderer, x_offset, y_offset, time_ticks, self_id, timer_cb_id, current_player, player_count, 11, idx as f32)
            }
            1020 => {
                if current_player < 4 {
                    self.player_backup[current_player] = BumperBackup {
                        bmp_index: self.bmp_index,
                        message_field: self.coll.base.message_field,
                    };
                }
                let next_player = f64::from(value).floor() as i32;
                if (0..4).contains(&next_player) {
                    let b = self.player_backup[next_player as usize];
                    self.bmp_index = b.bmp_index;
                    self.coll.base.message_field = b.message_field;
                }
                let cur_idx = self.bmp_index;
                self.message(timers, renderer, x_offset, y_offset, time_ticks, self_id, timer_cb_id, current_player, player_count, 11, cur_idx as f32)
            }
            1024 => {
                if self.timer != 0 {
                    timers.kill(self.timer);
                    self.timer_expired(renderer, x_offset, y_offset);
                }
                self.bmp_index = 0;
                self.coll.base.message_field = 0;
                for slot in self.player_backup.iter_mut().take(player_count.min(4)) {
                    *slot = BumperBackup::default();
                }
                self.timer_expired(renderer, x_offset, y_offset);
                (None, None)
            }
            _ => (None, None),
        }
    }

    pub fn get_scoring(&self, index: usize) -> i32 {
        self.scores.get(index).copied().unwrap_or(0)
    }

    pub fn put_scoring(&mut self, index: usize, value: i32) {
        if let Some(s) = self.scores.get_mut(index) {
            *s = value;
        }
    }
}

/// `TKickback` (`components_active.c:210-284`).
#[derive(Debug, Clone)]
pub struct Kickback {
    pub coll: CollisionBase,
    pub timer: i32,
    pub kick_active_flag: bool,
    pub timer_time: f32,
    pub timer_time2: f32,
}

impl Kickback {
    /// `0x0101983D`: `pb_tkickback_ctor`
    pub fn new(mut coll: CollisionBase) -> Self {
        coll.base.message_field = 0;
        coll.threshold = BUMPER_HOLD_THRESHOLD;
        Self {
            coll,
            timer: 0,
            kick_active_flag: false,
            timer_time: 0.7,
            timer_time2: 0.1,
        }
    }

    /// `0x010183E8`: `pb_tkickback_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        next_pos: Vec3,
        dir: Vec3,
    ) -> Option<i32> {
        if tilt_lock {
            basic_collision(
                ball_pos,
                ball_dir,
                ball_speed,
                next_pos,
                dir,
                self.coll.elasticity,
                self.coll.smoothness,
                0.0,
                self.coll.boost,
            );
            return None;
        }
        if !self.kick_active_flag {
            self.coll.threshold = BUMPER_HOLD_THRESHOLD;
            self.kick_active_flag = true;
            self.timer = timers.set(time_ticks, self.timer_time, self_id.0 as u32, timer_cb_id);
        }
        let (hard_hit, sound_id) =
            self.coll
                .default_collision(tilt_lock, ball_pos, ball_dir, ball_speed, next_pos, dir);
        if hard_hit {
            self.kick_active_flag = false;
        }
        sound_id
    }

    /// `0x0101663F`: `pb_tkickback_timer_expired`
    /// Liefert `(played_sound_id, control_code)`.
    #[allow(clippy::too_many_arguments)]
    pub fn timer_expired(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
    ) -> (Option<i32>, Option<i32>) {
        if self.kick_active_flag {
            self.coll.threshold = 0.0;
            self.timer = timers.set(time_ticks, self.timer_time2, self_id.0 as u32, timer_cb_id);
            if !self.coll.base.bitmaps.is_empty() {
                set_indexed_sprite(&self.coll, renderer, x_offset, y_offset, 1);
            }
            (Some(self.coll.hard_hit_sound_id), None)
        } else {
            if !self.coll.base.bitmaps.is_empty() {
                set_indexed_sprite(&self.coll, renderer, x_offset, y_offset, 0);
            }
            self.timer = 0;
            (None, Some(60))
        }
    }

    /// `0x010166F6`: `pb_tkickback_message`
    pub fn message(&mut self, timers: &mut TimerQueue, renderer: &mut Renderer, code: i32, _value: f32) -> i32 {
        if (code == 1011 || code == 1024) && self.timer != 0 {
            timers.kill(self.timer);
            if !self.coll.base.bitmaps.is_empty()
                && let Some(sp) = self.coll.base.render_sprite
            {
                renderer.render_sprite_set_bitmap(sp, None);
            }
            self.timer = 0;
            self.kick_active_flag = false;
            self.coll.threshold = BUMPER_HOLD_THRESHOLD;
        }
        0
    }
}

/// `THole` (`components_active.c:287-461`).
#[derive(Debug, Clone)]
pub struct Hole {
    pub coll: CollisionBase,
    pub timer: i32,
    pub timer_time: f32,
    pub unknown_5e: f32,
    pub z_gravity_mult: f32,
    pub field_force: f32,
    pub circle: Circle,
    pub min_z: f32,
    pub collision_mask: i32,
    pub ball_in_hole: bool,
    pub enabled: bool,
}

impl Hole {
    /// `0x01019A1C`: `pb_thole_ctor`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mut coll: CollisionBase,
        wall_obj: usize,
        collision_group: u32,
        attr_407: Option<f32>,
        attr_701: Option<f32>,
        rad_mult: f32,
        field_force: f32,
        circle_fa: &[f32],
        min_z: f32,
        attr_1304: f32,
        edges: &mut Vec<Edge>,
        mgr: &mut EdgeManager,
    ) -> Self {
        coll.base.message_field = 0;
        let center = Vec3 {
            x: circle_fa[0],
            y: circle_fa[1],
            z: 0.0,
        };
        let mut circ_rad = (f64::from(rad_mult) * f64::from(circle_fa[2])) as f32;
        if circ_rad == 0.0 {
            circ_rad = 0.001;
        }
        let ce = CircleEdge::new(wall_obj, true, collision_group, center, circ_rad);
        let eid = EdgeId(edges.len());
        ce.place_in_grid(mgr, eid);
        edges.push(Edge::Circle(ce));
        coll.edge_list.push(eid);

        let r_sq = (f64::from(circle_fa[2]) * f64::from(circle_fa[2])) as f32;
        Self {
            coll,
            timer: 0,
            timer_time: attr_407.unwrap_or(0.25),
            unknown_5e: 0.05,
            z_gravity_mult: attr_701.unwrap_or(0.5),
            field_force,
            circle: Circle { center, radius_sq: r_sq },
            min_z,
            collision_mask: f64::from(attr_1304).floor() as i32,
            ball_in_hole: false,
            enabled: false,
        }
    }

    /// `0x01018476`: `pb_thole_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        ball_collision_flag: &mut bool,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
    ) -> (Option<i32>, Option<i32>) {
        if self.ball_in_hole {
            return (None, None);
        }
        self.enabled = false;
        self.coll.threshold = BUMPER_HOLD_THRESHOLD;
        self.ball_in_hole = true;
        *ball_collision_flag = true;
        ball_pos.x = self.circle.center.x;
        ball_pos.y = self.circle.center.y;
        ball_dir.z = 0.0;
        self.timer = timers.set(time_ticks, 0.5, self_id.0 as u32, timer_cb_id);
        if !tilt_lock {
            return (Some(self.coll.hard_hit_sound_id), Some(57));
        }
        (None, None)
    }

    /// `0x010169C0`: `pb_thole_field_effect`
    /// Liefert `(pull_vec, dropped_sound_id, control_58)`.
    #[allow(clippy::too_many_arguments)]
    pub fn field_effect(
        &mut self,
        gravity: f32,
        ball_radius: f32,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        ball_field_flag: &mut i32,
        ball_collision_flag: &mut bool,
    ) -> (Option<Vec2>, Option<i32>, bool) {
        if self.ball_in_hole {
            if self.enabled {
                let dz = f64::from(gravity) * f64::from(ball_radius) * f64::from(self.z_gravity_mult);
                let dir_z = f64::from(ball_dir.z) - dz;
                ball_dir.z = dir_z as f32;
                let pos_z = dir_z + f64::from(ball_pos.z);
                ball_pos.z = pos_z as f32;

                if pos_z <= f64::from(self.min_z) {
                    self.ball_in_hole = false;
                    self.enabled = false;
                    ball_pos.z = self.min_z;
                    ball_dir.z = 0.0;
                    *ball_field_flag = self.collision_mask;
                    ball_dir.y = 0.0;
                    *ball_collision_flag = false;
                    ball_dir.x = 0.0;
                    *ball_speed = 0.0;
                    return (None, Some(self.coll.hard_hit_sound_id), true);
                }
            }
            return (None, None, false);
        }
        (
            active_circle_field_pull(&self.circle, self.field_force, *ball_pos, *ball_dir, *ball_speed),
            None,
            false,
        )
    }

    /// `0x010169A4`: `pb_thole_timer_expired`
    pub fn timer_expired(&mut self) {
        self.timer = 0;
        self.enabled = true;
    }

    /// `0x01016AB1`: `pb_thole_message`
    pub fn message(&mut self, timers: &mut TimerQueue, code: i32, _value: f32) -> i32 {
        if code == 1024 && self.ball_in_hole {
            if self.timer != 0 {
                timers.kill(self.timer);
            }
            self.timer = 0;
            self.enabled = true;
        }
        0
    }
}

/// `TKickout` (`components_active.c:468-658`).
#[derive(Debug, Clone)]
pub struct Kickout {
    pub coll: CollisionBase,
    pub not_used_flag: bool,
    pub timer: i32,
    pub timer_time: f32,
    pub timer_time2: f32,
    pub kick_flag1: bool,
    pub field_force: f32,
    pub circle: Circle,
    pub ball_pos_z: f32,
    pub orig_ball_z: f32,
    pub captured_ball: Option<usize>,
    pub throw_direction: Vec3,
    pub throw_angle_mult: f32,
    pub throw_speed_mult1: f32,
    pub throw_speed_mult2: f32,
    pub scores: [i32; 5],
}

impl Kickout {
    /// `0x01019884`: `pb_tkickout_ctor`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mut coll: CollisionBase,
        wall_obj: usize,
        collision_group: u32,
        not_used_arg: i32,
        rad_mult: f32,
        field_force: f32,
        circle_fa: &[f32],
        ball_pos_z: f32,
        throw_ball_mult: f32,
        throw_direction: Vec3,
        throw_angle_mult: f32,
        throw_speed_mult1: f32,
        edges: &mut Vec<Edge>,
        mgr: &mut EdgeManager,
    ) -> Self {
        let not_used_flag = not_used_arg == 0;
        if not_used_flag {
            coll.base.active_flag = false;
        }
        coll.base.message_field = 0;
        let center = Vec3 {
            x: circle_fa[0],
            y: circle_fa[1],
            z: 0.0,
        };
        let mut circ_rad = (f64::from(rad_mult) * f64::from(circle_fa[2])) as f32;
        if circ_rad == 0.0 {
            circ_rad = 0.001;
        }
        let ce = CircleEdge::new(wall_obj, coll.base.active_flag, collision_group, center, circ_rad);
        let eid = EdgeId(edges.len());
        ce.place_in_grid(mgr, eid);
        edges.push(Edge::Circle(ce));
        coll.edge_list.push(eid);

        let r_sq = (f64::from(circle_fa[2]) * f64::from(circle_fa[2])) as f32;
        Self {
            coll,
            not_used_flag,
            timer: 0,
            timer_time: 1.5,
            timer_time2: 0.05,
            kick_flag1: false,
            field_force,
            circle: Circle { center, radius_sq: r_sq },
            ball_pos_z,
            orig_ball_z: 0.0,
            captured_ball: None,
            throw_direction,
            throw_angle_mult,
            throw_speed_mult1,
            throw_speed_mult2: (f64::from(throw_ball_mult) * 0.01) as f32,
            scores: [0; 5],
        }
    }

    /// `0x01016745`: `pb_tkickout_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        ball_idx: usize,
        ball_collision_flag: &mut bool,
        ball_pos: &mut Vec3,
    ) -> (Option<i32>, Option<i32>) {
        if self.kick_flag1 {
            return (None, None);
        }
        self.captured_ball = Some(ball_idx);
        self.coll.threshold = BUMPER_HOLD_THRESHOLD;
        self.kick_flag1 = true;
        *ball_collision_flag = true;
        ball_pos.x = self.circle.center.x;
        ball_pos.y = self.circle.center.y;
        self.orig_ball_z = ball_pos.z;
        ball_pos.z = self.ball_pos_z;

        if tilt_lock {
            self.timer = timers.set(time_ticks, 0.1, self_id.0 as u32, timer_cb_id);
            (None, None)
        } else {
            (Some(self.coll.soft_hit_sound_id), Some(63))
        }
    }

    /// `0x010167BE`: `pb_tkickout_reset_timer_expired`
    pub fn reset_timer_expired(&mut self) {
        if !self.not_used_flag {
            self.coll.base.active_flag = true;
        }
        self.timer = 0;
    }

    /// `0x010167DD`: `pb_tkickout_timer_expired`
    #[allow(clippy::too_many_arguments)]
    pub fn timer_expired(
        &mut self,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        reset_cb_id: u32,
        ball_collision_flag: &mut bool,
        ball_pos_z: &mut f32,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
    ) -> Option<i32> {
        if !self.kick_flag1 {
            return None;
        }
        self.kick_flag1 = false;
        self.timer = timers.set(time_ticks, self.timer_time2, self_id.0 as u32, reset_cb_id);

        if self.captured_ball.take().is_some() {
            *ball_pos_z = self.orig_ball_z;
            throw_ball(
                ball_collision_flag,
                ball_dir,
                ball_speed,
                self.throw_direction,
                self.throw_angle_mult,
                self.throw_speed_mult1,
                self.throw_speed_mult2,
                rng,
            );
            self.coll.base.active_flag = false;
            return Some(self.coll.hard_hit_sound_id);
        }
        None
    }

    /// `0x0101685B`: `pb_tkickout_field_effect`
    pub fn field_effect(&self, ball_pos: Vec3, ball_dir: Vec3, ball_speed: f32) -> Option<Vec2> {
        if self.kick_flag1 {
            return None;
        }
        active_circle_field_pull(&self.circle, self.field_force, ball_pos, ball_dir, ball_speed)
    }

    /// `0x010168E3`: `pb_tkickout_message`
    #[allow(clippy::too_many_arguments)]
    pub fn message(
        &mut self,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        reset_cb_id: u32,
        ball_collision_flag: &mut bool,
        ball_pos_z: &mut f32,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        code: i32,
        value: f32,
    ) -> Option<i32> {
        match code {
            55 => {
                if self.kick_flag1 {
                    let secs = if value < 0.0 { self.timer_time } else { value };
                    self.timer = timers.set(time_ticks, secs, self_id.0 as u32, timer_cb_id);
                }
                None
            }
            1024 => {
                let mut sid = None;
                if self.kick_flag1 {
                    if self.timer != 0 {
                        timers.kill(self.timer);
                    }
                    sid = self.timer_expired(
                        rng,
                        timers,
                        time_ticks,
                        self_id,
                        reset_cb_id,
                        ball_collision_flag,
                        ball_pos_z,
                        ball_dir,
                        ball_speed,
                    );
                }
                if self.not_used_flag {
                    self.coll.base.active_flag = false;
                }
                sid
            }
            1011 => {
                if self.not_used_flag {
                    self.coll.base.active_flag = false;
                }
                None
            }
            _ => None,
        }
    }

    pub fn get_scoring(&self, index: usize) -> i32 {
        self.scores.get(index).copied().unwrap_or(0)
    }

    pub fn put_scoring(&mut self, index: usize, value: i32) {
        if let Some(s) = self.scores.get_mut(index) {
            *s = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn active_components_and_kickout_rng_cross_target() {
        let mut mgr = EdgeManager::new(-10.0, -10.0, 20.0, 20.0);
        let mut edges = Vec::new();
        let mut tq = TimerQueue::new(64);
        let mut rng = MsvcRng::new(4242);

        // Kickout captures ball, ejects via throw_ball (exactly 2 RNG calls)
        let kc = CollisionBase::new(Some(1), None, 0.0, 0.5, 0.9, 0.0, 91, 92);
        let mut ko = Kickout::new(
            kc,
            0,
            1,
            1,
            1.0,
            2.0,
            &[0.0, 0.0, 2.0],
            -1.0,
            150.0,
            Vec3 { x: 0.0, y: 1.0, z: 0.0 },
            0.2,
            3.0,
            &mut edges,
            &mut mgr,
        );
        let mut cflag = false;
        let mut pos = Vec3 { x: 0.5, y: 0.0, z: 0.25 };
        let mut dir = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
        let mut spd = 1.0;

        assert!(ko.field_effect(pos, dir, spd).is_some());
        assert_eq!(ko.collision(false, &mut tq, 0, ComponentId(1), 1, 0, &mut cflag, &mut pos), (Some(92), Some(63)));
        assert!(ko.kick_flag1 && ko.field_effect(pos, dir, spd).is_none());
        assert_eq!(pos.z.to_bits(), (-1.0_f32).to_bits());
        assert_eq!(
            ko.timer_expired(&mut rng, &mut tq, 10, ComponentId(1), 2, &mut cflag, &mut pos.z, &mut dir, &mut spd),
            Some(91)
        );
        assert_eq!(rng.calls(), 2);
        assert_eq!(pos.z.to_bits(), 0.25_f32.to_bits());
        assert!(!ko.coll.base.active_flag && !cflag);
        ko.reset_timer_expired();
        assert!(ko.coll.base.active_flag);

        // Hole z-drop reaches min_z and triggers code 58
        let hc = CollisionBase::new(Some(2), None, 0.0, 0.5, 0.9, 0.0, 88, 0);
        let mut hole = Hole::new(hc, 0, 1, Some(0.25), Some(0.5), 1.0, 3.0, &[1.0, 1.0, 2.0], -2.0, 4.0, &mut edges, &mut mgr);
        let mut hpos = Vec3 { x: 0.0, y: 0.0, z: -1.0 };
        let mut hdir = Vec3::default();
        let mut hspd = 0.0;
        let mut ff = 0;
        assert_eq!(hole.collision(false, &mut tq, 0, ComponentId(2), 3, &mut cflag, &mut hpos, &mut hdir), (Some(88), Some(57)));
        hole.timer_expired();
        let (_, sid, c58) = hole.field_effect(25.0, 0.3, &mut hpos, &mut hdir, &mut hspd, &mut ff, &mut cflag);
        assert!(c58);
        assert_eq!(sid, Some(88));
        assert_eq!(ff, 4);
        assert!(!hole.ball_in_hole && !cflag);

        // Kickback: arm -> timer_expired (threshold=0) -> hard hit -> timer_expired (ctrl 60) -> reset 1011
        let mut renderer = Renderer::render_init(None, 0.0, 100.0, 16, 16);
        let mut bmps = Vec::new();
        let mut zms = Vec::new();
        for _ in 0..8 {
            bmps.push(renderer.add_bitmap(crate::gfx::bitmap::Bitmap8 { width: 2, height: 2, stride: 4, x_pos: 0, y_pos: 0, bitmap_type: 1, resolution: 0, pixels: vec![1; 8] }));
            zms.push(renderer.add_zmap(crate::gfx::bitmap::ZMap { width: 2, height: 2, stride: 2, resolution: 0, data: vec![0; 8] }));
        }
        let sp = renderer.render_create_sprite(1, Some(bmps[0]), Some(zms[0]), 0, 0, None);
        let mut kbc = CollisionBase::new(Some(3), None, 2.0, 0.5, 0.9, 50.0, 13, 0);
        kbc.base.bitmaps = bmps.clone();
        kbc.base.zmaps = zms.clone();
        kbc.base.render_sprite = Some(sp);
        let mut kb = Kickback::new(kbc);
        assert_eq!(kb.coll.threshold.to_bits(), BUMPER_HOLD_THRESHOLD.to_bits());
        let mut kpos = Vec3::default();
        let mut kdir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut kspd = 5.0;
        kb.collision(false, &mut tq, 0, ComponentId(3), 1, &mut kpos, &mut kdir, &mut kspd, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 });
        assert!(kb.kick_active_flag && kb.timer != 0);
        assert_eq!(kb.timer_expired(&mut tq, &mut renderer, 0, 0, 700, ComponentId(3), 1), (Some(13), None));
        assert_eq!(kb.coll.threshold.to_bits(), 0.0_f32.to_bits());
        kdir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        kspd = 5.0;
        kb.collision(false, &mut tq, 710, ComponentId(3), 1, &mut kpos, &mut kdir, &mut kspd, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 });
        assert!(!kb.kick_active_flag && kspd > 50.0);
        assert_eq!(kb.timer_expired(&mut tq, &mut renderer, 0, 0, 800, ComponentId(3), 1), (None, Some(60)));
        assert_eq!(kb.timer, 0);

        // Bumper: collision -> fire -> timer_expired -> upgrade (12) -> downgrade (13) -> reset (1024)
        let mut bc = CollisionBase::new(Some(4), None, 2.5, 0.6, 0.9, 10.0, 77, 0);
        bc.base.bitmaps = bmps;
        bc.base.zmaps = zms;
        bc.base.render_sprite = Some(sp);
        let mut bmp = Bumper::new(bc, 0.1, 10, 11);
        let mut bdir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut bspd = 10.0;
        assert_eq!(bmp.collision(false, &mut tq, &mut renderer, 0, 0, 0, ComponentId(4), 1, &mut kpos, &mut bdir, &mut bspd, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 }), (Some(77), Some(63)));
        assert_eq!(bmp.coll.threshold.to_bits(), BUMPER_HOLD_THRESHOLD.to_bits());
        bmp.timer_expired(&mut renderer, 0, 0);
        assert_eq!(bmp.coll.threshold.to_bits(), 2.5_f32.to_bits());
        assert_eq!(bmp.message(&mut tq, &mut renderer, 0, 0, 100, ComponentId(4), 1, 0, 2, 12, 0.0), (Some(10), Some(11)));
        assert_eq!(bmp.bmp_index, 1);
        assert_eq!(bmp.message(&mut tq, &mut renderer, 0, 0, 200, ComponentId(4), 1, 0, 2, 13, 0.0), (Some(11), Some(11)));
        assert_eq!(bmp.bmp_index, 0);
    }

}
