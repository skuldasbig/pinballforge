//! Plunger-Komponente (`TPlunger`).
//!
//! 1:1-Port von `components_plunger.c` (Schritt F5), vollständig ohne `unsafe`.

use crate::components::base::{CollisionBase, ComponentId};
use crate::gfx::render::Renderer;
use crate::math::Vec3;
use crate::physics::helpers::basic_collision;
use crate::rng::MsvcRng;
use crate::timer::TimerQueue;

pub const PLUNGER_BOOST: f32 = 1_000_000_000.0;
const INV_RAND_MAX: f64 = 1.0 / 32767.0;

/// `TPlunger` (`components_plunger.c:31-200`).
#[derive(Debug, Clone)]
pub struct Plunger {
    pub coll: CollisionBase,
    pub ball_feed_timer: i32,
    pub pullback_timer: i32,
    pub sound_index_p1: i32,
    pub sound_index_p2: i32,
    pub max_pullback: i32,
    pub pullback_increment: i32,
    pub unknown_5e: f32,
    pub plunger_pos: Vec3,
}

impl Plunger {
    /// `0x0101A4F3`: `pb_tplunger_ctor`
    pub fn new(
        mut coll: CollisionBase,
        sound_index4: i32,
        sound_index3: i32,
        kicker_hard_hit_sound_id: i32,
        plunger_pos_x: f32,
        plunger_pos_y: f32,
    ) -> Self {
        coll.boost = 0.0;
        coll.hard_hit_sound_id = kicker_hard_hit_sound_id;
        coll.threshold = PLUNGER_BOOST;
        let bmp_count = coll.base.bitmaps.len() as f64;
        let pullback_increment = if bmp_count > 0.0 {
            (100.0 / (bmp_count * 8.0)) as i32
        } else {
            0
        };
        coll.elasticity = 0.5;
        coll.smoothness = 0.5;
        Self {
            coll,
            ball_feed_timer: 0,
            pullback_timer: 0,
            sound_index_p1: sound_index4,
            sound_index_p2: sound_index3,
            max_pullback: 100,
            pullback_increment,
            unknown_5e: 0.025,
            plunger_pos: Vec3 {
                x: plunger_pos_x,
                y: plunger_pos_y,
                z: 0.0,
            },
        }
    }

    pub fn set_sprite_frame(&self, renderer: &mut Renderer, x_offset: i32, y_offset: i32, frame_idx: usize) {
        if let (Some(sp), Some(&bmp_id), Some(&zm_id)) = (
            self.coll.base.render_sprite,
            self.coll.base.bitmaps.get(frame_idx),
            self.coll.base.zmaps.get(frame_idx),
        ) && let Some((bx, by)) = renderer.bitmap(bmp_id).map(|b| (b.x_pos, b.y_pos))
        {
            renderer.render_sprite_set(sp, Some(bmp_id), Some(zm_id), bx - x_offset, by - y_offset);
        }
    }

    /// `0x010172F0`: `pb_tplunger_ball_feed_timer` — gibt `(1015)` zurück (Aufrufer ruft `message(1015, 0.0)`).
    pub fn ball_feed_timer_expired(&mut self) -> i32 {
        self.pullback_timer = 0;
        1015
    }

    /// `0x01017314`: `pb_tplunger_pullback_timer`
    /// Exakter x87-Vergleich: ungerundetes `next_boost: f64 <= max_pb as f64`.
    #[allow(clippy::too_many_arguments)]
    pub fn pullback_timer_expired(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        pullback_cb_id: u32,
    ) -> usize {
        let next_boost = f64::from(self.pullback_increment) + f64::from(self.coll.boost);
        self.coll.boost = next_boost as f32;
        let max_pb = self.max_pullback as f32;
        if next_boost <= f64::from(max_pb) {
            self.pullback_timer =
                timers.set(time_ticks, self.unknown_5e, self_id.0 as u32, pullback_cb_id);
        } else {
            self.pullback_timer = 0;
            self.coll.boost = max_pb;
        }

        let ratio = f64::from(self.coll.boost) / f64::from(self.max_pullback);
        let max_idx = self.coll.base.bitmaps.len().saturating_sub(1);
        let frame_idx = (max_idx as f64 * ratio).floor().max(0.0) as usize;
        self.set_sprite_frame(renderer, x_offset, y_offset, frame_idx);
        frame_idx
    }

    /// `0x010173C8`: `pb_tplunger_released_timer`
    pub fn released_timer_expired(&mut self) {
        self.coll.threshold = PLUNGER_BOOST;
        self.coll.boost = 0.0;
    }

    /// `0x010185AD`: `pb_tplunger_message`
    /// Liefert `(played_sound_id, control_code, did_ball_feed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        x_offset: i32,
        y_offset: i32,
        time_ticks: i32,
        self_id: ComponentId,
        feed_cb_id: u32,
        pullback_cb_id: u32,
        release_cb_id: u32,
        code: i32,
        _value: f32,
    ) -> (Option<i32>, Option<i32>, bool) {
        match code {
            1004 => {
                if self.pullback_timer == 0 {
                    self.coll.boost = 0.0;
                    self.coll.threshold = PLUNGER_BOOST;
                    let snd = self.coll.hard_hit_sound_id;
                    self.pullback_timer_expired(
                        timers,
                        renderer,
                        x_offset,
                        y_offset,
                        time_ticks,
                        self_id,
                        pullback_cb_id,
                    );
                    return (Some(snd), None, false);
                }
                (None, None, false)
            }
            1015 => (None, Some(1015), true),
            1016 => {
                if self.ball_feed_timer != 0 {
                    timers.kill(self.ball_feed_timer);
                }
                self.ball_feed_timer = timers.set(time_ticks, 0.96, self_id.0 as u32, feed_cb_id);
                (Some(self.sound_index_p1), Some(1016), false)
            }
            1017 => {
                self.coll.threshold = 0.0;
                self.coll.boost = self.max_pullback as f32;
                let _ = timers.set(time_ticks, 0.2, self_id.0 as u32, release_cb_id);
                (None, None, false)
            }
            1024 | 1005 | 1009 | 1010 => {
                if code == 1024 {
                    if self.ball_feed_timer != 0 {
                        timers.kill(self.ball_feed_timer);
                    }
                    self.ball_feed_timer = 0;
                }
                self.coll.threshold = 0.0;
                if self.pullback_timer != 0 {
                    timers.kill(self.pullback_timer);
                }
                self.pullback_timer = 0;
                let snd = (code == 1005).then_some(self.sound_index_p2);
                self.set_sprite_frame(renderer, x_offset, y_offset, 0);
                let _ = timers.set(time_ticks, self.unknown_5e, self_id.0 as u32, release_cb_id);
                (snd, None, false)
            }
            _ => (None, None, false),
        }
    }

    /// `0x0101875F`: `pb_tplunger_collision`
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        release_cb_id: u32,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        next_pos: Vec3,
        dir: Vec3,
    ) -> f32 {
        if tilt_lock {
            self.coll.threshold = 0.0;
            self.coll.boost = self.max_pullback as f32;
            let _ = timers.set(time_ticks, 0.2, self_id.0 as u32, release_cb_id);
        }
        let r = rng.next_i32();
        let mut jitter = f64::from(r) * INV_RAND_MAX;
        jitter *= f64::from(self.coll.boost);
        jitter *= 0.1;
        jitter += f64::from(self.coll.boost);

        basic_collision(
            ball_pos,
            ball_dir,
            ball_speed,
            next_pos,
            dir,
            self.coll.elasticity,
            self.coll.smoothness,
            self.coll.threshold,
            jitter as f32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn plunger_pullback_release_and_jitter_cross_target() {
        let mut renderer = Renderer::render_init(None, 0.0, 100.0, 32, 32);
        let mut coll = CollisionBase::new(Some(1), None, 0.0, 0.5, 0.9, 0.0, 0, 0);
        for _ in 0..8 {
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
            let zm = renderer.add_zmap(crate::gfx::bitmap::ZMap {
                width: 2,
                height: 2,
                stride: 2,
                resolution: 0,
                data: vec![0; 8],
            });
            coll.base.bitmaps.push(bmp);
            coll.base.zmaps.push(zm);
        }
        let sp = renderer.render_create_sprite(1, Some(coll.base.bitmaps[0]), Some(coll.base.zmaps[0]), 0, 0, None);
        coll.base.render_sprite = Some(sp);

        let mut p = Plunger::new(coll, 10, 11, 12, 1.0, 2.0);
        assert_eq!(p.pullback_increment, 1); // floor(100 / (8*8)) = 1
        assert_eq!(p.max_pullback, 100);
        assert_eq!(p.coll.threshold.to_bits(), PLUNGER_BOOST.to_bits());

        let mut tq = TimerQueue::new(64);
        // Pullback 1004 triggers first pullback step
        let (snd, ctrl, _) = p.message(&mut tq, &mut renderer, 0, 0, 0, ComponentId(1), 1, 2, 3, 1004, 0.0);
        assert_eq!((snd, ctrl), (Some(12), None));
        assert_eq!(p.coll.boost.to_bits(), 1.0_f32.to_bits());
        assert_ne!(p.pullback_timer, 0);

        // Release 1005 sets threshold to 0 and clears pullback timer
        let (snd2, _, _) = p.message(&mut tq, &mut renderer, 0, 0, 50, ComponentId(1), 1, 2, 3, 1005, 0.0);
        assert_eq!(snd2, Some(11));
        assert_eq!(p.coll.threshold.to_bits(), 0.0_f32.to_bits());
        assert_eq!(p.pullback_timer, 0);

        // Collision uses MsvcRng once
        let mut rng = MsvcRng::new(1337);
        let mut pos = Vec3::default();
        let mut dir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut spd = 0.0;
        p.coll.boost = 50.0;
        p.collision(false, &mut rng, &mut tq, 60, ComponentId(1), 3, &mut pos, &mut dir, &mut spd, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 });
        assert_eq!(rng.calls(), 1);
        assert!(spd > 50.0 && spd < 55.0);

        // Released timer resets boost and threshold
        p.released_timer_expired();
        assert_eq!(p.coll.boost.to_bits(), 0.0_f32.to_bits());
        assert_eq!(p.coll.threshold.to_bits(), PLUNGER_BOOST.to_bits());

        // Exact boundary: next_boost == max_pb (100.0 <= 100.0) MUST still schedule pullback_timer.
        let mut tq2 = TimerQueue::new(64);
        p.coll.boost = 99.0;
        p.pullback_timer_expired(&mut tq2, &mut renderer, 0, 0, 0, ComponentId(1), 2);
        assert_eq!(p.coll.boost.to_bits(), 100.0_f32.to_bits());
        assert_ne!(p.pullback_timer, 0);
        // One step past max_pb stops timer and clamps boost to max_pb.
        p.pullback_timer_expired(&mut tq2, &mut renderer, 0, 0, 25, ComponentId(1), 2);
        assert_eq!(p.coll.boost.to_bits(), 100.0_f32.to_bits());
        assert_eq!(p.pullback_timer, 0);
    }

}
