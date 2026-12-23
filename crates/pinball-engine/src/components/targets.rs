//! Target- und Spinner-Komponenten (`TSoloTarget`, `TPopupTarget`, `TFlagSpinner`).
//!
//! 1:1-Port von `components_targets.c` (Schritt F8), vollständig ohne `unsafe`.

use crate::components::base::{CollisionBase, ComponentId};
use crate::gfx::render::Renderer;
use crate::math::Vec3;
use crate::physics::edges::{Edge, EdgeId, EdgeManager, LineEdge};
use crate::physics::helpers::basic_collision;
use crate::timer::TimerQueue;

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

/// `TSoloTarget` (`components_targets.c:15-100`).
#[derive(Debug, Clone)]
pub struct SoloTarget {
    pub coll: CollisionBase,
    pub timer: i32,
    pub timer_time: f32,
    pub sound_index4: i32,
    pub scores: [i32; 1],
}

impl SoloTarget {
    /// `0x0101961F`: `pb_tsolotarget_ctor`
    pub fn new(
        coll: CollisionBase,
        sound_index4: i32,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
    ) -> Self {
        let mut s = Self {
            coll,
            timer: 0,
            timer_time: 0.1,
            sound_index4,
            scores: [0; 1],
        };
        s.message(timers, renderer, x_offset, y_offset, 50, 0.0);
        s
    }

    /// `0x01016230`: `pb_tsolotarget_message`
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        code: i32,
        _value: f32,
    ) -> i32 {
        if code != 49 && code != 50 && code != 1024 {
            return 0;
        }
        if code == 1024 {
            if self.timer != 0 {
                timers.kill(self.timer);
            }
            self.timer = 0;
        }
        self.coll.base.active_flag = code == 50 || code == 1024;
        if !self.coll.base.bitmaps.is_empty() {
            let idx = 1 - usize::from(self.coll.base.active_flag);
            set_indexed_sprite(&self.coll, renderer, x_offset, y_offset, idx);
        }
        0
    }

    /// `0x0101620B`: `pb_tsolotarget_timer_expired`
    pub fn timer_expired(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
    ) {
        self.message(timers, renderer, x_offset, y_offset, 50, 0.0);
        self.timer = 0;
    }

    /// `0x01018295`: `pb_tsolotarget_collision`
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
            self.message(timers, renderer, x_offset, y_offset, 49, 0.0);
            self.timer = timers.set(time_ticks, self.timer_time, self_id.0 as u32, timer_cb_id);
            return (sound_id, Some(63));
        }
        (sound_id, None)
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

/// `TPopupTarget` (`components_targets.c:107-212`).
#[derive(Debug, Clone)]
pub struct PopupTarget {
    pub coll: CollisionBase,
    pub timer: i32,
    pub timer_time: f32,
    pub player_messagefield_backup: [i32; 4],
    pub scores: [i32; 3],
}

impl PopupTarget {
    /// `0x010195E0`: `pb_tpopuptarget_ctor`
    pub fn new(coll: CollisionBase, timer_time: f32) -> Self {
        Self {
            coll,
            timer: 0,
            timer_time,
            player_messagefield_backup: [0; 4],
            scores: [0; 3],
        }
    }

    /// `0x010160B3`: `pb_tpopuptarget_timer_expired`
    pub fn timer_expired(&mut self, timer_id: i32, renderer: &mut Renderer) -> Option<i32> {
        self.timer = 0;
        self.coll.base.active_flag = true;
        if let (Some(sp), Some(&bmp0)) = (self.coll.base.render_sprite, self.coll.base.bitmaps.first()) {
            renderer.render_sprite_set_bitmap(sp, Some(bmp0));
        }
        if timer_id != 0 && self.coll.soft_hit_sound_id != 0 {
            Some(self.coll.soft_hit_sound_id)
        } else {
            None
        }
    }

    /// `0x010160F4`: `pb_tpopuptarget_message`
    #[allow(clippy::too_many_arguments)]
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        current_player: usize,
        player_count: usize,
        code: i32,
        value: f32,
    ) -> i32 {
        match code {
            49 => {
                self.coll.base.active_flag = false;
                if let Some(sp) = self.coll.base.render_sprite {
                    renderer.render_sprite_set_bitmap(sp, None);
                }
            }
            50 => {
                self.timer = timers.set(time_ticks, self.timer_time, self_id.0 as u32, timer_cb_id);
            }
            1020 => {
                if current_player < 4 {
                    self.player_messagefield_backup[current_player] = self.coll.base.message_field;
                }
                let next_player = f64::from(value).floor() as i32;
                if (0..4).contains(&next_player) {
                    self.coll.base.message_field =
                        self.player_messagefield_backup[next_player as usize];
                }
                let sub = if self.coll.base.message_field != 0 { 49 } else { 50 };
                self.message(timers, renderer, time_ticks, self_id, timer_cb_id, current_player, player_count, sub, 0.0);
            }
            1024 => {
                self.coll.base.message_field = 0;
                for slot in self.player_messagefield_backup.iter_mut().take(player_count.min(4)) {
                    *slot = 0;
                }
                if self.timer != 0 {
                    timers.kill(self.timer);
                }
                self.timer_expired(0, renderer);
            }
            _ => {}
        }
        0
    }

    /// `0x010181ED`: `pb_tpopuptarget_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        next_pos: Vec3,
        dir: Vec3,
    ) -> (Option<i32>, Option<i32>) {
        if tilt_lock {
            basic_collision(
                ball_pos,
                ball_dir,
                ball_speed,
                next_pos,
                dir,
                self.coll.elasticity,
                self.coll.smoothness,
                1_000_000_000.0,
                0.0,
            );
            return (None, None);
        }
        let speed = basic_collision(
            ball_pos,
            ball_dir,
            ball_speed,
            next_pos,
            dir,
            self.coll.elasticity,
            self.coll.smoothness,
            self.coll.threshold,
            self.coll.boost,
        );
        if speed > self.coll.threshold {
            let sid = (self.coll.hard_hit_sound_id != 0).then_some(self.coll.hard_hit_sound_id);
            self.message(timers, renderer, time_ticks, self_id, timer_cb_id, 0, 1, 49, 0.0);
            return (sid, Some(63));
        }
        (None, None)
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

/// `TFlagSpinner` (`components_targets.c:219-389`).
#[derive(Debug, Clone)]
pub struct FlagSpinner {
    pub coll: CollisionBase,
    pub timer: i32,
    pub prev_line: Option<EdgeId>,
    pub bmp_index: i32,
    pub spin_direction: i32,
    pub speed: f32,
    pub speed_decel: f32,
    pub max_speed: f32,
    pub min_speed: f32,
    pub scores: [i32; 2],
}

impl FlagSpinner {
    /// `0x010194B0`: `pb_tflagspinner_ctor`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mut coll: CollisionBase,
        wall_obj: usize,
        collision_group: u32,
        pts: &[f32],
        decel: Option<f32>,
        max_speed: Option<f32>,
        min_speed: Option<f32>,
        edges: &mut Vec<Edge>,
        mgr: &mut EdgeManager,
    ) -> Self {
        let mut prev_line = None;
        if pts.len() >= 4 {
            let pt1 = Vec3 { x: pts[0], y: pts[1], z: 0.0 };
            let pt2 = Vec3 { x: pts[2], y: pts[3], z: 0.0 };
            let l1 = LineEdge::from_vec(wall_obj, true, collision_group, pt2, pt1);
            let e1 = EdgeId(edges.len());
            l1.place_in_grid(mgr, e1);
            edges.push(Edge::Line(l1));
            coll.edge_list.push(e1);

            let l2 = LineEdge::from_vec(wall_obj, true, collision_group, pt1, pt2);
            let e2 = EdgeId(edges.len());
            l2.place_in_grid(mgr, e2);
            edges.push(Edge::Line(l2));
            coll.edge_list.push(e2);
            prev_line = Some(e2);
        }
        Self {
            coll,
            timer: 0,
            prev_line,
            bmp_index: 0,
            spin_direction: 0,
            speed: 0.0,
            speed_decel: decel.unwrap_or(0.65),
            max_speed: max_speed.unwrap_or(50_000.0),
            min_speed: min_speed.unwrap_or(5.0),
            scores: [0; 2],
        }
    }

    /// `0x01015F4E`: `pb_tflagspinner_next_frame`
    /// Liefert `(ctrl_63, sound_id, ctrl_62)`.
    #[allow(clippy::too_many_arguments)]
    pub fn next_frame(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        spin_cb_id: u32,
    ) -> (bool, Option<i32>, bool) {
        self.bmp_index += self.spin_direction;
        let count = self.coll.base.bitmaps.len() as i32;
        if count > 0 {
            if self.bmp_index >= count {
                self.bmp_index = 0;
            } else if self.bmp_index < 0 {
                self.bmp_index = count - 1;
            }
        }
        let mut c63 = false;
        let mut sid = None;
        let mut c62 = false;
        if !tilt_lock {
            c63 = true;
            if self.coll.soft_hit_sound_id != 0 {
                sid = Some(self.coll.soft_hit_sound_id);
            }
            if self.bmp_index == 0 {
                c62 = true;
            }
        }
        if count > 0 {
            set_indexed_sprite(&self.coll, renderer, x_offset, y_offset, self.bmp_index as usize);
        }
        let d_speed = f64::from(self.speed_decel) * f64::from(self.speed);
        self.speed = d_speed as f32;
        if d_speed >= f64::from(self.min_speed) {
            let _ = timers.set(time_ticks, (1.0 / d_speed) as f32, self_id.0 as u32, spin_cb_id);
        }
        (c63, sid, c62)
    }

    /// `0x01015F34`: `pb_tflagspinner_spin_timer`
    #[allow(clippy::too_many_arguments)]
    pub fn spin_timer(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        spin_cb_id: u32,
    ) -> (bool, Option<i32>, bool) {
        self.timer = 0;
        self.next_frame(tilt_lock, timers, renderer, x_offset, y_offset, time_ticks, self_id, spin_cb_id)
    }

    /// `0x01018150`: `pb_tflagspinner_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        edge_id: EdgeId,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        spin_cb_id: u32,
        ball_pos: &mut Vec3,
        ball_accel: &mut f32,
        ball_speed: f32,
        next_pos: Vec3,
        coef: f32,
    ) -> (bool, Option<i32>, bool) {
        ball_pos.x = next_pos.x;
        ball_pos.y = next_pos.y;
        *ball_accel -= coef;
        self.spin_direction = if self.prev_line == Some(edge_id) { -1 } else { 1 };
        if ball_speed == 0.0 {
            self.speed = self.min_speed;
        } else {
            self.speed = (f64::from(ball_speed) * 20.0) as f32;
        }
        if self.speed < self.min_speed {
            self.speed = self.min_speed;
        }
        if self.speed > self.max_speed {
            self.speed = self.max_speed;
        }
        self.next_frame(tilt_lock, timers, renderer, x_offset, y_offset, time_ticks, self_id, spin_cb_id)
    }

    /// `0x01016014`: `pb_tflagspinner_message`
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        code: i32,
        _value: f32,
    ) -> i32 {
        if code == 1024 {
            if self.timer != 0 {
                timers.kill(self.timer);
                self.timer = 0;
            }
            self.bmp_index = 0;
            if !self.coll.base.bitmaps.is_empty() {
                set_indexed_sprite(&self.coll, renderer, x_offset, y_offset, 0);
            }
        }
        0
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
    fn targets_and_spinner_cross_target() {
        let mut renderer = Renderer::render_init(None, 0.0, 100.0, 32, 32);
        let mut bmps = Vec::new();
        let mut zms = Vec::new();
        for _ in 0..3 {
            bmps.push(renderer.add_bitmap(crate::gfx::bitmap::Bitmap8 {
                width: 2,
                height: 2,
                stride: 4,
                x_pos: 0,
                y_pos: 0,
                bitmap_type: 1,
                resolution: 0,
                pixels: vec![1; 8],
            }));
            zms.push(renderer.add_zmap(crate::gfx::bitmap::ZMap {
                width: 2,
                height: 2,
                stride: 2,
                resolution: 0,
                data: vec![0; 8],
            }));
        }
        let sp = renderer.render_create_sprite(1, Some(bmps[0]), Some(zms[0]), 0, 0, None);
        let mut tq = TimerQueue::new(64);

        // SoloTarget
        let mut sc = CollisionBase::new(Some(1), None, 2.0, 0.5, 0.9, 0.0, 81, 82);
        sc.base.bitmaps = bmps[..2].to_vec();
        sc.base.zmaps = zms[..2].to_vec();
        sc.base.render_sprite = Some(sp);
        let mut solo = SoloTarget::new(sc, 81, &mut tq, &mut renderer, 0, 0);
        assert!(solo.coll.base.active_flag);
        let mut pos = Vec3::default();
        let mut dir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut spd = 10.0;
        assert_eq!(solo.collision(false, &mut tq, &mut renderer, 0, 0, 0, ComponentId(1), 1, &mut pos, &mut dir, &mut spd, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 }), (Some(81), Some(63)));
        assert!(!solo.coll.base.active_flag);
        solo.timer_expired(&mut tq, &mut renderer, 0, 0);
        assert!(solo.coll.base.active_flag);

        // PopupTarget
        let mut pc = CollisionBase::new(Some(2), None, 2.0, 0.5, 0.9, 0.0, 91, 92);
        pc.base.bitmaps = bmps[..1].to_vec();
        pc.base.render_sprite = Some(sp);
        let mut pop = PopupTarget::new(pc, 0.5);
        assert_eq!(pop.timer_expired(0, &mut renderer), None);
        assert_eq!(pop.timer_expired(1, &mut renderer), Some(92));

        // FlagSpinner
        let mut mgr = EdgeManager::new(-10.0, -10.0, 20.0, 20.0);
        let mut edges = Vec::new();
        let mut fc = CollisionBase::new(Some(3), None, 0.0, 0.5, 0.9, 0.0, 0, 71);
        fc.base.bitmaps = bmps;
        fc.base.zmaps = zms;
        fc.base.render_sprite = Some(sp);
        let mut spinner = FlagSpinner::new(fc, 0, 1, &[-1.0, 0.0, 1.0, 0.0], Some(0.5), Some(100.0), Some(5.0), &mut edges, &mut mgr);
        let mut acc = 1.0;
        let (c63, sid, c62) = spinner.collision(false, spinner.prev_line.unwrap(), &mut tq, &mut renderer, 0, 0, 0, ComponentId(3), 2, &mut pos, &mut acc, 4.0, Vec3::default(), 0.25);
        assert_eq!((c63, sid, c62), (true, Some(71), false));
        assert_eq!(spinner.bmp_index, 2); // 0 + (-1) wrapped to 2
        assert_eq!(spinner.speed.to_bits(), 40.0_f32.to_bits()); // min(4*20, 100) * 0.5
    }

}
