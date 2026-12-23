//! Tor-, Blocker-, Drain- und Sink-Komponenten (`TGate`, `TBlocker`, `TDrain`, `TSink`).
//!
//! 1:1-Port von `components_gates.c` (Schritt F4), vollständig ohne `unsafe`.

use crate::components::base::{CollisionBase, ComponentId};
use crate::gfx::render::Renderer;
use crate::math::Vec3;
use crate::physics::helpers::{basic_collision, throw_ball};
use crate::rng::MsvcRng;
use crate::timer::TimerQueue;

/// `TGate` (`components_gates.c:19-63`).
#[derive(Debug, Clone)]
pub struct Gate {
    pub coll: CollisionBase,
    pub sound_index1: i32,
    pub sound_index2: i32,
}

impl Gate {
    /// `0x010196E5`: `pb_tgate_ctor` — gibt Control-Code `1024` zurück.
    pub fn new(
        mut coll: CollisionBase,
        sound_index4: i32,
        sound_index3: i32,
        renderer: &mut Renderer,
    ) -> (Self, i32) {
        coll.base.active_flag = true;
        if let (Some(sp), Some(&bmp0)) = (coll.base.render_sprite, coll.base.bitmaps.first()) {
            renderer.render_sprite_set_bitmap(sp, Some(bmp0));
        }
        let g = Self {
            coll,
            sound_index1: sound_index4,
            sound_index2: sound_index3,
        };
        (g, 1024)
    }

    /// `0x010163DB`: `pb_tgate_message`
    /// Liefert `(played_sound_id, control_code)`.
    pub fn message(&mut self, renderer: &mut Renderer, code: i32, _value: f32) -> (Option<i32>, Option<i32>) {
        if code == 1020 {
            return (None, None);
        }
        let mut played = None;
        if code == 53 {
            self.coll.base.active_flag = false;
            if let Some(sp) = self.coll.base.render_sprite {
                renderer.render_sprite_set_bitmap(sp, None);
            }
            played = Some(self.sound_index2);
        } else if code == 54 || code == 1024 {
            self.coll.base.active_flag = true;
            if let (Some(sp), Some(&bmp0)) = (self.coll.base.render_sprite, self.coll.base.bitmaps.first()) {
                renderer.render_sprite_set_bitmap(sp, Some(bmp0));
            }
            if code == 54 {
                played = Some(self.sound_index1);
            }
        }
        (played, Some(code))
    }
}

/// `TBlocker` (`components_gates.c:69-135`).
#[derive(Debug, Clone)]
pub struct Blocker {
    pub coll: CollisionBase,
    pub sound_index4: i32,
    pub sound_index3: i32,
    pub turn_on_time: i32,
    pub turn_off_time: i32,
    pub timer: i32,
}

impl Blocker {
    /// `0x01019677`: `pb_tblocker_ctor`
    pub fn new(
        mut coll: CollisionBase,
        sound_index4: i32,
        sound_index3: i32,
        renderer: &mut Renderer,
    ) -> Self {
        coll.threshold = 1_000_000_000.0;
        coll.base.message_field = 0;
        coll.base.active_flag = false;
        if let Some(sp) = coll.base.render_sprite {
            renderer.render_sprite_set_bitmap(sp, None);
        }
        Self {
            coll,
            sound_index4,
            sound_index3,
            turn_on_time: 55,
            turn_off_time: 5,
            timer: 0,
        }
    }

    /// `0x010162FF`: `pb_tblocker_timer_expired` — gibt Control-Code `60` zurück.
    pub fn timer_expired(&mut self) -> i32 {
        self.timer = 0;
        60
    }

    /// `0x0101631C`: `pb_tblocker_message`
    /// Liefert optionale abzuspielende Sound-ID.
    #[allow(clippy::too_many_arguments)]
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        code: i32,
        value: f32,
    ) -> Option<i32> {
        let mut played = None;
        match code {
            51 | 1011 | 1020 | 1024 => {
                if self.timer != 0 {
                    timers.kill(self.timer);
                    self.timer = 0;
                }
                self.coll.base.message_field = 0;
                self.coll.base.active_flag = false;
                if let Some(sp) = self.coll.base.render_sprite {
                    renderer.render_sprite_set_bitmap(sp, None);
                }
                if code == 51 {
                    played = Some(self.sound_index3);
                }
            }
            52 | 59 => {
                if code == 52 {
                    self.coll.base.active_flag = true;
                    played = Some(self.sound_index4);
                    if let (Some(sp), Some(&bmp0)) =
                        (self.coll.base.render_sprite, self.coll.base.bitmaps.first())
                    {
                        renderer.render_sprite_set_bitmap(sp, Some(bmp0));
                    }
                }
                if self.timer != 0 {
                    timers.kill(self.timer);
                }
                let secs = if value > 0.0 { value } else { 0.0 };
                self.timer = timers.set(time_ticks, secs, self_id.0 as u32, timer_cb_id);
            }
            _ => {}
        }
        played
    }
}

/// `TDrain` (`components_gates.c:141-184`).
#[derive(Debug, Clone)]
pub struct Drain {
    pub coll: CollisionBase,
    pub timer: i32,
    pub timer_time: f32,
}

impl Drain {
    /// `0x0101A4B4`: `pb_tdrain_ctor`
    pub fn new(coll: CollisionBase, timer_time: f32) -> Self {
        Self {
            coll,
            timer: 0,
            timer_time,
        }
    }

    /// `0x010172A3`: `pb_tdrain_message`
    pub fn message(&mut self, timers: &mut TimerQueue, ball_in_sink: &mut bool, code: i32, _value: f32) -> i32 {
        if code == 1024 {
            if self.timer != 0 {
                timers.kill(self.timer);
                self.timer = 0;
            }
            *ball_in_sink = false;
        }
        0
    }

    /// `0x010172D8`: `pb_tdrain_timer_callback` — gibt Control-Code `60` zurück.
    pub fn timer_callback(&self) -> i32 {
        60
    }

    /// `0x01018562`: `pb_tdrain_collision`
    /// Hinweis für Phase G: Aufrufer muss zuvor/danach `ball.message(1024, 0.0)` aufrufen.
    pub fn collision(
        &mut self,
        timers: &mut TimerQueue,
        ball_in_sink: &mut bool,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
    ) -> i32 {
        *ball_in_sink = true;
        self.timer = timers.set(time_ticks, self.timer_time, self_id.0 as u32, timer_cb_id);
        63
    }
}

/// `TSink` (`components_gates.c:190-310`).
#[derive(Debug, Clone)]
pub struct Sink {
    pub coll: CollisionBase,
    pub timer: i32,
    pub timer_time: f32,
    pub ball_position: Vec3,
    pub throw_direction: Vec3,
    pub throw_angle_mult: f32,
    pub throw_speed_mult1: f32,
    pub throw_speed_mult2: f32,
    pub sound_index4: i32,
    pub sound_index3: i32,
    pub player_messagefield_backup: [i32; 4],
    pub scores: [i32; 3],
}

impl Sink {
    /// `0x0101A416`: `pb_tsink_ctor`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mut coll: CollisionBase,
        throw_ball_mult: f32,
        throw_direction: Vec3,
        throw_angle_mult: f32,
        throw_speed_mult1: f32,
        sound_index4: i32,
        sound_index3: i32,
        ball_pos_x: f32,
        ball_pos_y: f32,
        timer_time: f32,
    ) -> Self {
        coll.base.message_field = 0;
        Self {
            coll,
            timer: 0,
            timer_time,
            ball_position: Vec3 {
                x: ball_pos_x,
                y: ball_pos_y,
                z: 0.0,
            },
            throw_direction,
            throw_angle_mult,
            throw_speed_mult1,
            throw_speed_mult2: (f64::from(throw_ball_mult) * 0.01) as f32,
            sound_index4,
            sound_index3,
            player_messagefield_backup: [0; 4],
            scores: [0; 3],
        }
    }

    /// `0x010184ED`: `pb_tsink_collision`
    /// Liefert `(captured, sound_id, control_code)`.
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &mut self,
        tilt_lock: bool,
        ball_active: &mut bool,
        ball_sprite: Option<crate::gfx::render::SpriteId>,
        renderer: &mut Renderer,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        next_pos: Vec3,
        dir: Vec3,
    ) -> (bool, Option<i32>, Option<i32>) {
        self.timer = 0;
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
            (false, None, None)
        } else {
            *ball_active = false;
            if let Some(sp) = ball_sprite {
                renderer.render_sprite_set_bitmap(sp, None);
            }
            (true, Some(self.sound_index4), Some(63))
        }
    }

    /// `0x01017130`: `pb_tsink_timer_expired`
    /// Liefert optionale abzuspielende Sound-ID.
    #[allow(clippy::too_many_arguments)]
    pub fn timer_expired(
        &mut self,
        rng: &mut MsvcRng,
        ball_collision_flag: &mut bool,
        ball_active: &mut bool,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
    ) -> Option<i32> {
        *ball_collision_flag = false;
        *ball_active = true;
        ball_pos.x = self.ball_position.x;
        ball_pos.y = self.ball_position.y;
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
        self.timer = 0;
        (self.sound_index3 != 0).then_some(self.sound_index3)
    }

    /// `0x01017197`: `pb_tsink_message`
    #[allow(clippy::too_many_arguments)]
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        timer_cb_id: u32,
        current_player: usize,
        player_count: usize,
        code: i32,
        value: f32,
    ) -> i32 {
        match code {
            56 => {
                let secs = if f64::from(value) < 0.0 {
                    self.timer_time
                } else {
                    value
                };
                self.timer = timers.set(time_ticks, secs, self_id.0 as u32, timer_cb_id);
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
            }
            1024 => {
                if self.timer != 0 {
                    timers.kill(self.timer);
                }
                self.timer = 0;
                self.coll.base.message_field = 0;
                for slot in self.player_messagefield_backup.iter_mut().take(player_count.min(4)) {
                    *slot = 0;
                }
            }
            _ => {}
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
    fn gates_blocker_drain_sink_cross_target() {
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

        // Gate
        let mut gcoll = CollisionBase::new(Some(1), None, 0.0, 0.5, 0.9, 0.0, 0, 0);
        gcoll.base.bitmaps.push(bmp);
        gcoll.base.render_sprite = Some(sp);
        let (mut gate, init_ctrl) = Gate::new(gcoll, 14, 13, &mut renderer);
        assert_eq!(init_ctrl, 1024);
        assert!(gate.coll.base.active_flag);
        assert_eq!(gate.message(&mut renderer, 1020, 0.0), (None, None));
        assert_eq!(gate.message(&mut renderer, 53, 0.0), (Some(13), Some(53)));
        assert!(!gate.coll.base.active_flag);
        assert_eq!(renderer.sprite(sp).unwrap().bmp, None);
        assert_eq!(gate.message(&mut renderer, 54, 0.0), (Some(14), Some(54)));
        assert!(gate.coll.base.active_flag);
        assert_eq!(gate.message(&mut renderer, 1024, 0.0), (None, Some(1024)));

        // Blocker
        let mut bcoll = CollisionBase::new(Some(2), None, 0.0, 0.5, 0.9, 0.0, 0, 0);
        bcoll.base.bitmaps.push(bmp);
        bcoll.base.render_sprite = Some(sp);
        let mut blocker = Blocker::new(bcoll, 24, 23, &mut renderer);
        assert!(!blocker.coll.base.active_flag);
        assert_eq!(blocker.coll.threshold.to_bits(), 1_000_000_000.0_f32.to_bits());
        assert_eq!(blocker.message(&mut tq, &mut renderer, 0, ComponentId(2), 1, 52, 5.0), Some(24));
        assert!(blocker.coll.base.active_flag);
        assert_ne!(blocker.timer, 0);
        assert_eq!(blocker.message(&mut tq, &mut renderer, 0, ComponentId(2), 1, 51, 0.0), Some(23));
        assert!(!blocker.coll.base.active_flag);
        assert_eq!(blocker.timer, 0);
        assert_eq!(blocker.timer_expired(), 60);

        // Drain
        let mut drain = Drain::new(CollisionBase::new(Some(3), None, 0.0, 0.5, 0.9, 0.0, 0, 0), 1.5);
        let mut in_sink = false;
        assert_eq!(drain.collision(&mut tq, &mut in_sink, 0, ComponentId(3), 2), 63);
        assert!(in_sink);
        assert_ne!(drain.timer, 0);
        assert_eq!(drain.timer_callback(), 60);
        drain.message(&mut tq, &mut in_sink, 1024, 0.0);
        assert!(!in_sink);
        assert_eq!(drain.timer, 0);

        // Sink
        let mut sink = Sink::new(
            CollisionBase::new(Some(4), None, 0.0, 0.6, 0.9, 0.0, 0, 0),
            250.0,
            Vec3 { x: 0.0, y: 1.0, z: 0.0 },
            0.1,
            1.5,
            44,
            43,
            3.0,
            4.0,
            2.0,
        );
        let mut rng = MsvcRng::new(1337);
        let mut active = true;
        let mut cflag = true;
        let mut pos = Vec3::default();
        let mut dir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut spd = 5.0;
        let (cap, sid, ctrl) = sink.collision(false, &mut active, Some(sp), &mut renderer, &mut pos, &mut dir, &mut spd, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 });
        assert_eq!((cap, sid, ctrl), (true, Some(44), Some(63)));
        assert!(!active);
        assert_eq!(sink.timer_expired(&mut rng, &mut cflag, &mut active, &mut pos, &mut dir, &mut spd), Some(43));
        assert!(active && !cflag);
        assert_eq!(pos.x.to_bits(), 3.0_f32.to_bits());
        assert_eq!(rng.calls(), 2);
    }

}
