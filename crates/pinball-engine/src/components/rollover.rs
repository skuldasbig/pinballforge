//! Rollover- und Tripwire-Komponenten (`TRollover`, `TLightRollover`, `TTripwire`).
//!
//! 1:1-Port von `components_rollover.c` (Schritt F7), vollständig ohne `unsafe`.

use crate::components::base::{CollisionBase, ComponentId, install_wall};
use crate::gfx::render::Renderer;
use crate::math::Vec3;
use crate::physics::edges::{Edge, EdgeId, EdgeManager};
use crate::timer::TimerQueue;

/// `TRollover` (`components_rollover.c:21-132`).
#[derive(Debug, Clone)]
pub struct Rollover {
    pub coll: CollisionBase,
    pub rollover_flag: bool,
    /// Kanten aus Attribut `600` (gesteuert durch `coll.base.active_flag`).
    pub active_edges: Vec<EdgeId>,
    /// Kanten aus Attribut `603` (gesteuert durch `rollover_flag`).
    pub rollover_edges: Vec<EdgeId>,
    pub scores: [i32; 2],
}

impl Rollover {
    /// `0x01019771`: `pb_trollover_ctor2`
    pub fn new(coll: CollisionBase, renderer: &mut Renderer) -> Self {
        if let (Some(sp), Some(&bmp0)) = (coll.base.render_sprite, coll.base.bitmaps.first()) {
            renderer.render_sprite_set_bitmap(sp, Some(bmp0));
        }
        Self {
            coll,
            rollover_flag: false,
            active_edges: Vec::new(),
            rollover_edges: Vec::new(),
            scores: [0; 2],
        }
    }

    /// `0x010182E4`: `pb_trollover_build_walls`
    /// Installiert Eintrittskanten (`attr_600`, `active_flag`) und Austrittskanten (`attr_603`, `rollover_flag`)
    /// mit Offset `0.0`.
    pub fn build_walls(
        &mut self,
        wall_obj: usize,
        collision_group: u32,
        attr_600: &[f32],
        attr_603: &[f32],
        edges: &mut Vec<Edge>,
        mgr: &mut EdgeManager,
    ) {
        let start1 = self.coll.edge_list.len();
        install_wall(
            attr_600,
            wall_obj,
            self.coll.base.active_flag,
            collision_group,
            0.0,
            edges,
            mgr,
            &mut self.coll.edge_list,
        );
        self.active_edges
            .extend_from_slice(&self.coll.edge_list[start1..]);

        let start2 = self.coll.edge_list.len();
        install_wall(
            attr_603,
            wall_obj,
            self.rollover_flag,
            collision_group,
            0.0,
            edges,
            mgr,
            &mut self.coll.edge_list,
        );
        self.rollover_edges
            .extend_from_slice(&self.coll.edge_list[start2..]);
    }

    /// `0x0101644B`: `pb_trollover_timer_expired`
    pub fn timer_expired(&mut self) {
        self.coll.base.active_flag = true;
    }

    /// `0x01016460`: `pb_trollover_message`
    pub fn message(&mut self, renderer: &mut Renderer, code: i32, _value: f32) -> i32 {
        if code == 1024 {
            self.coll.base.active_flag = true;
            self.rollover_flag = false;
            if let (Some(sp), Some(&bmp0)) = (self.coll.base.render_sprite, self.coll.base.bitmaps.first()) {
                renderer.render_sprite_set_bitmap(sp, Some(bmp0));
            }
        }
        0
    }

    /// `0x01018351`: `pb_trollover_collision`
    /// Liefert `(sound_id, control_code)`.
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
        ball_accel: &mut f32,
        next_pos: Vec3,
        coef: f32,
    ) -> (Option<i32>, Option<i32>) {
        ball_pos.x = next_pos.x;
        ball_pos.y = next_pos.y;
        *ball_accel -= coef;

        if tilt_lock {
            return (None, None);
        }

        let res = if self.rollover_flag {
            let _ = timers.set(time_ticks, 0.1, self_id.0 as u32, timer_cb_id);
            self.coll.base.active_flag = false;
            (None, None)
        } else {
            (Some(self.coll.soft_hit_sound_id), Some(63))
        };

        self.rollover_flag = !self.rollover_flag;

        if !self.coll.base.bitmaps.is_empty()
            && let Some(sp) = self.coll.base.render_sprite
        {
            let bmp = if !self.rollover_flag {
                self.coll.base.bitmaps.first().copied()
            } else {
                None
            };
            renderer.render_sprite_set_bitmap(sp, bmp);
        }
        res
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

/// `TLightRollover` (`components_rollover.c:153-231`).
#[derive(Debug, Clone)]
pub struct LightRollover {
    pub base: Rollover,
    pub timer: i32,
    pub delay_time: f32,
}

impl LightRollover {
    /// `0x010197BB`: `pb_tlightrollover_ctor`
    pub fn new(coll: CollisionBase, delay_time: f32, renderer: &mut Renderer) -> Self {
        if !coll.base.bitmaps.is_empty()
            && let Some(sp) = coll.base.render_sprite
        {
            renderer.render_sprite_set_bitmap(sp, None);
        }
        Self {
            base: Rollover {
                coll,
                rollover_flag: false,
                active_edges: Vec::new(),
                rollover_edges: Vec::new(),
                scores: [0; 2],
            },
            timer: 0,
            delay_time,
        }
    }

    /// `0x010164D1`: `pb_tlightrollover_delay_expired`
    pub fn delay_expired(&mut self, renderer: &mut Renderer) {
        if let Some(sp) = self.base.coll.base.render_sprite {
            renderer.render_sprite_set_bitmap(sp, None);
        }
        self.timer = 0;
    }

    /// `0x010164F2`: `pb_tlightrollover_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        self_id: ComponentId,
        rollover_timer_cb_id: u32,
        delay_cb_id: u32,
        ball_pos: &mut Vec3,
        ball_accel: &mut f32,
        next_pos: Vec3,
        coef: f32,
    ) -> (Option<i32>, Option<i32>) {
        ball_pos.x = next_pos.x;
        ball_pos.y = next_pos.y;
        *ball_accel -= coef;

        if tilt_lock {
            return (None, None);
        }

        if self.base.rollover_flag {
            let _ = timers.set(time_ticks, 0.1, self_id.0 as u32, rollover_timer_cb_id);
            self.base.coll.base.active_flag = false;
            self.base.rollover_flag = false;
            if self.timer == 0 {
                self.timer = timers.set(time_ticks, self.delay_time, self_id.0 as u32, delay_cb_id);
            }
            (None, None)
        } else {
            self.base.rollover_flag = true;
            if let (Some(sp), Some(&bmp0)) = (
                self.base.coll.base.render_sprite,
                self.base.coll.base.bitmaps.first(),
            ) {
                renderer.render_sprite_set_bitmap(sp, Some(bmp0));
            }
            (Some(self.base.coll.soft_hit_sound_id), Some(63))
        }
    }

    /// `0x010165A7`: `pb_tlightrollover_message`
    pub fn message(&mut self, timers: &mut TimerQueue, renderer: &mut Renderer, code: i32, _value: f32) -> i32 {
        if code == 1024 {
            self.base.coll.base.active_flag = true;
            self.base.rollover_flag = false;
            if self.timer != 0 {
                timers.kill(self.timer);
            }
            self.timer = 0;
            if !self.base.coll.base.bitmaps.is_empty()
                && let Some(sp) = self.base.coll.base.render_sprite
            {
                renderer.render_sprite_set_bitmap(sp, None);
            }
        }
        0
    }
}

/// `TTripwire` (`components_rollover.c:238-257`).
#[derive(Debug, Clone)]
pub struct Tripwire {
    pub base: Rollover,
}

impl Tripwire {
    /// `0x01019816`: `pb_ttripwire_ctor`
    pub fn new(coll: CollisionBase) -> Self {
        Self {
            base: Rollover {
                coll,
                rollover_flag: false,
                active_edges: Vec::new(),
                rollover_edges: Vec::new(),
                scores: [0; 2],
            },
        }
    }

    /// `0x010165ED`: `pb_ttripwire_collision`
    pub fn collision(
        &self,
        tilt_lock: bool,
        ball_pos: &mut Vec3,
        ball_accel: &mut f32,
        next_pos: Vec3,
        coef: f32,
    ) -> (Option<i32>, Option<i32>) {
        ball_pos.x = next_pos.x;
        ball_pos.y = next_pos.y;
        *ball_accel -= coef;
        if tilt_lock {
            return (None, None);
        }
        (Some(self.base.coll.soft_hit_sound_id), Some(63))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn rollover_light_rollover_and_tripwire_cross_target() {
        let mut renderer = Renderer::render_init(None, 0.0, 100.0, 16, 16);
        let bmp = renderer.add_bitmap(crate::gfx::bitmap::Bitmap8 {
            width: 2,
            height: 2,
            stride: 4,
            x_pos: 0,
            y_pos: 0,
            bitmap_type: 1,
            resolution: 0,
            pixels: vec![1; 8],
        });
        let sp = renderer.render_create_sprite(1, Some(bmp), None, 0, 0, None);
        let mut tq = TimerQueue::new(64);

        let mut c1 = CollisionBase::new(Some(1), None, 0.0, 0.5, 0.9, 0.0, 0, 33);
        c1.base.bitmaps.push(bmp);
        c1.base.render_sprite = Some(sp);
        let mut r = Rollover::new(c1, &mut renderer);
        assert_eq!(renderer.sprite(sp).unwrap().bmp, Some(bmp));
        let mut pos = Vec3::default();
        let mut acc = 1.0;
        assert_eq!(r.collision(false, &mut tq, &mut renderer, 0, ComponentId(1), 1, &mut pos, &mut acc, Vec3 { x: 2.0, y: 3.0, z: 0.0 }, 0.25), (Some(33), Some(63)));
        assert!(r.rollover_flag);
        assert_eq!(renderer.sprite(sp).unwrap().bmp, None);
        assert_eq!(r.collision(false, &mut tq, &mut renderer, 10, ComponentId(1), 1, &mut pos, &mut acc, Vec3 { x: 4.0, y: 5.0, z: 0.0 }, 0.25), (None, None));
        assert!(!r.rollover_flag && !r.coll.base.active_flag);
        r.timer_expired();
        assert!(r.coll.base.active_flag);

        let mut c2 = CollisionBase::new(Some(2), None, 0.0, 0.5, 0.9, 0.0, 0, 44);
        c2.base.bitmaps.push(bmp);
        c2.base.render_sprite = Some(sp);
        let mut lr = LightRollover::new(c2, 0.5, &mut renderer);
        assert_eq!(renderer.sprite(sp).unwrap().bmp, None);
        assert_eq!(lr.collision(false, &mut tq, &mut renderer, 0, ComponentId(2), 1, 2, &mut pos, &mut acc, Vec3::default(), 0.0), (Some(44), Some(63)));
        assert_eq!(renderer.sprite(sp).unwrap().bmp, Some(bmp));
        assert_eq!(lr.collision(false, &mut tq, &mut renderer, 10, ComponentId(2), 1, 2, &mut pos, &mut acc, Vec3::default(), 0.0), (None, None));
        assert_ne!(lr.timer, 0);
        lr.message(&mut tq, &mut renderer, 1024, 0.0);
        assert_eq!(lr.timer, 0);

        let tw = Tripwire::new(CollisionBase::new(Some(3), None, 0.0, 0.5, 0.9, 0.0, 0, 55));
        assert_eq!(tw.collision(false, &mut pos, &mut acc, Vec3 { x: 9.0, y: 8.0, z: 0.0 }, 0.5), (Some(55), Some(63)));
        assert_eq!(tw.collision(true, &mut pos, &mut acc, Vec3::default(), 0.0), (None, None));
    }

}
