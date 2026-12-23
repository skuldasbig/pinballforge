//! Wand-Komponenten (`TWall`, `TOneway`).
//!
//! 1:1-Port von `components_wall.c` (Schritt F3), vollständig ohne `unsafe`.

use crate::components::base::{CollisionBase, ComponentId};
use crate::gfx::render::{BitmapId, Renderer};
use crate::math::Vec3;
use crate::physics::edges::{Edge, EdgeId, EdgeManager, LineEdge};
use crate::physics::helpers::basic_collision;
use crate::timer::TimerQueue;

/// `TWall` (`components_wall.c:10-73`).
#[derive(Debug, Clone)]
pub struct Wall {
    pub coll: CollisionBase,
    pub bmp_ptr: Option<BitmapId>,
    pub timer: i32,
    pub scores: [i32; 1],
}

impl Wall {
    /// `0x010191BA`: `pb_twall_ctor`
    pub fn new(mut coll: CollisionBase, renderer: &mut Renderer) -> Self {
        if let Some(sp) = coll.base.render_sprite {
            renderer.render_sprite_set_bitmap(sp, None);
        }
        let bmp_ptr = coll.base.bitmaps.first().copied();
        coll.base.active_flag = true;
        Self {
            coll,
            bmp_ptr,
            timer: 0,
            scores: [0; 1],
        }
    }

    /// `0x01015ACE`: `pb_twall_timer_expired`
    pub fn timer_expired(&mut self, renderer: &mut Renderer) {
        if let Some(sp) = self.coll.base.render_sprite {
            renderer.render_sprite_set_bitmap(sp, None);
        }
        self.timer = 0;
        self.coll.base.message_field = 0;
    }

    /// `0x01015AF3`: `pb_twall_message`
    pub fn message(&mut self, timers: &mut TimerQueue, renderer: &mut Renderer, code: i32, _value: f32) -> i32 {
        if code == 1024 && self.timer != 0 {
            timers.kill(self.timer);
            self.timer_expired(renderer);
        }
        0
    }

    /// `0x01017FDE`: `pb_twall_collision`
    /// Liefert `(sound_id, triggered_control_code)`.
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
        normal: Vec3,
    ) -> (Option<i32>, Option<i32>) {
        let (hard_hit, sound_id) =
            self.coll
                .default_collision(tilt_lock, ball_pos, ball_dir, ball_speed, next_pos, normal);
        if hard_hit {
            if let (Some(sp), Some(bmp)) = (self.coll.base.render_sprite, self.bmp_ptr) {
                renderer.render_sprite_set_bitmap(sp, Some(bmp));
                self.timer = timers.set(time_ticks, 0.1, self_id.0 as u32, timer_cb_id);
            }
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

/// `TOneway` (`components_wall.c:76-173`).
#[derive(Debug, Clone)]
pub struct Oneway {
    pub coll: CollisionBase,
    /// Durchlass-Seite (`pt2 -> pt1`, Offset `-(offset * 0.8)`).
    pub pass_line: Option<EdgeId>,
    pub scores: [i32; 6],
}

impl Oneway {
    /// `0x01019204`: `pb_toneway_ctor`
    pub fn new(
        mut coll: CollisionBase,
        wall_obj: usize,
        collision_group: u32,
        comp_offset: f32,
        pts: &[f32],
        edges: &mut Vec<Edge>,
        mgr: &mut EdgeManager,
    ) -> Self {
        let mut pass_line = None;
        if pts.len() >= 4 {
            let pt1 = Vec3 { x: pts[0], y: pts[1], z: 0.0 };
            let pt2 = Vec3 { x: pts[2], y: pts[3], z: 0.0 };

            // Blockierende Seite: pt1 -> pt2, Offset = +comp_offset
            let mut l1 = LineEdge::from_vec(wall_obj, true, collision_group, pt1, pt2);
            l1.offset(comp_offset);
            let e1 = EdgeId(edges.len());
            l1.place_in_grid(mgr, e1);
            edges.push(Edge::Line(l1));
            coll.edge_list.push(e1);

            // Durchlass-Seite: pt2 -> pt1, Offset = -(comp_offset * 0.8)
            let mut l2 = LineEdge::from_vec(wall_obj, true, collision_group, pt2, pt1);
            let neg_off = (-(f64::from(comp_offset) * 0.8)) as f32;
            l2.offset(neg_off);
            let e2 = EdgeId(edges.len());
            l2.place_in_grid(mgr, e2);
            edges.push(Edge::Line(l2));
            coll.edge_list.push(e2);
            pass_line = Some(e2);
        }
        Self {
            coll,
            pass_line,
            scores: [0; 6],
        }
    }

    /// `0x01018032`: `pb_toneway_collision`
    /// Liefert `(passed_through, sound_id, control_code)`.
    /// Hinweis für Phase G: Bei `passed_through == true` muss der Aufrufer `ball.not_again(edge_id)` aufrufen.
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &self,
        tilt_lock: bool,
        edge_id: EdgeId,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        ball_accel: &mut f32,
        next_pos: Vec3,
        normal: Vec3,
        coef: f32,
    ) -> (bool, Option<i32>, Option<i32>) {
        if self.pass_line == Some(edge_id) {
            ball_pos.x = next_pos.x;
            ball_pos.y = next_pos.y;
            *ball_accel -= coef;
            if !tilt_lock {
                let sid = (self.coll.hard_hit_sound_id != 0).then_some(self.coll.hard_hit_sound_id);
                return (true, sid, Some(63));
            }
            return (true, None, None);
        }

        if tilt_lock {
            basic_collision(
                ball_pos,
                ball_dir,
                ball_speed,
                next_pos,
                normal,
                self.coll.elasticity,
                self.coll.smoothness,
                1_000_000_000.0,
                0.0,
            );
            return (false, None, None);
        }
        let speed = basic_collision(
            ball_pos,
            ball_dir,
            ball_speed,
            next_pos,
            normal,
            self.coll.elasticity,
            self.coll.smoothness,
            self.coll.threshold,
            self.coll.boost,
        );
        let sid = if f64::from(speed) > 0.2 && self.coll.soft_hit_sound_id != 0 {
            Some(self.coll.soft_hit_sound_id)
        } else {
            None
        };
        (false, sid, None)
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
    fn oneway_blocks_one_side_and_passes_other_cross_target() {
        let mut mgr = EdgeManager::new(-10.0, -10.0, 20.0, 20.0);
        let mut edges = Vec::new();
        let coll = CollisionBase::new(Some(1), Some("ow".into()), 5.0, 0.6, 0.9, 0.0, 11, 22);
        let ow = Oneway::new(coll, 0, 1, 0.3, &[-2.0, 0.0, 2.0, 0.0], &mut edges, &mut mgr);
        assert_eq!(ow.coll.edge_list.len(), 2);
        let block_edge = ow.coll.edge_list[0];
        let pass_edge = ow.pass_line.unwrap();
        assert_ne!(block_edge, pass_edge);

        // Offset-Prüfung: block = +0.3, pass = -0.24
        let (Edge::Line(lb), Edge::Line(lp)) = (&edges[block_edge.0], &edges[pass_edge.0]) else {
            panic!("expected lines");
        };
        assert_eq!(lb.y0.to_bits(), (-0.3_f32).to_bits());
        assert_eq!(lp.y0.to_bits(), (-(f64::from(0.3_f32) * 0.8) as f32).to_bits());

        // Durchlass-Seite
        let mut pos = Vec3::default();
        let mut dir = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
        let mut spd = 5.0;
        let mut acc = 1.0;
        let (passed, sid, ctrl) = ow.collision(
            false,
            pass_edge,
            &mut pos,
            &mut dir,
            &mut spd,
            &mut acc,
            Vec3 { x: 0.5, y: 0.2, z: 0.0 },
            Vec3 { x: 0.0, y: 1.0, z: 0.0 },
            0.25,
        );
        assert!(passed);
        assert_eq!(sid, Some(11));
        assert_eq!(ctrl, Some(63));
        assert_eq!(acc.to_bits(), 0.75_f32.to_bits());

        // Blockierende Seite
        let mut dir2 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
        let mut spd2 = 5.0;
        let (passed2, sid2, ctrl2) = ow.collision(
            false,
            block_edge,
            &mut pos,
            &mut dir2,
            &mut spd2,
            &mut acc,
            Vec3 { x: 0.5, y: -0.3, z: 0.0 },
            Vec3 { x: 0.0, y: -1.0, z: 0.0 },
            0.25,
        );
        assert!(!passed2);
        assert_eq!(sid2, Some(22));
        assert_eq!(ctrl2, None);
        assert!(dir2.y < 0.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn wall_flash_timer_and_reset_cross_target() {
        let mut renderer = Renderer::render_init(None, 0.0, 100.0, 64, 64);
        let bmp = crate::gfx::bitmap::Bitmap8 {
            width: 4,
            height: 4,
            stride: 4,
            x_pos: 0,
            y_pos: 0,
            bitmap_type: 1,
            resolution: 0,
            pixels: vec![1; 16],
        };
        let bid = renderer.add_bitmap(bmp);
        let sp = renderer.render_create_sprite(1, Some(bid), None, 0, 0, None);
        let mut coll = CollisionBase::new(Some(2), Some("w".into()), 2.0, 0.6, 0.9, 5.0, 99, 5);
        coll.base.bitmaps.push(bid);
        coll.base.render_sprite = Some(sp);

        let mut wall = Wall::new(coll, &mut renderer);
        assert_eq!(renderer.sprite(sp).unwrap().bmp, None);
        let mut tq = TimerQueue::new(64);
        let mut pos = Vec3::default();
        let mut dir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut spd = 10.0;
        let (sid, ctrl) = wall.collision(
            false,
            &mut tq,
            &mut renderer,
            0,
            ComponentId(2),
            1,
            &mut pos,
            &mut dir,
            &mut spd,
            Vec3::default(),
            Vec3 { x: 0.0, y: 1.0, z: 0.0 },
        );
        assert_eq!(sid, Some(99));
        assert_eq!(ctrl, Some(63));
        assert_eq!(renderer.sprite(sp).unwrap().bmp, Some(bid));
        assert_ne!(wall.timer, 0);

        // Reset (1024) kills timer and hides sprite
        wall.message(&mut tq, &mut renderer, 1024, 0.0);
        assert_eq!(wall.timer, 0);
        assert_eq!(renderer.sprite(sp).unwrap().bmp, None);
        assert_eq!(tq.active_count(), 0);
    }

}
