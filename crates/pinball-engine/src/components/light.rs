//! Licht-Subsystem (`Flasher`, `TLight`, `TLightGroup`, `TLightBargraph`).
//!
//! 1:1-Port von `light.c` (Schritt F10), vollständig ohne `unsafe`.
//! Hinweis: Verwendet `ComponentId`-Indizes statt Rohzeiger (Arena-Architektur Phase F).

use crate::components::base::{ComponentBase, ComponentId};
use crate::gfx::render::{BitmapId, Renderer, SpriteId};
use crate::rng::MsvcRng;
use crate::timer::TimerQueue;

/// Exakte Konstanten aus `light.c:31-33`.
pub const PB_RAND_SCALE: f64 = f64::from_bits(0x3F00_0020_0040_0080);
pub const PB_BLINK_MULT: f64 = 3.0;
pub const PB_BLINK_BASE: f64 = 0.1;

/// `flasher_type` (`light.c:46-84`).
#[derive(Debug, Clone, Default)]
pub struct Flasher {
    pub sprite: Option<SpriteId>,
    pub bitmap: [Option<BitmapId>; 2],
    pub timer: i32,
    pub delay: [f32; 2],
    pub index: usize,
}

impl Flasher {
    /// `0x01009910`: `pb_flasher_callback`
    pub fn callback(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        owner_id: ComponentId,
        cb_id: u32,
    ) {
        self.index = 1 - self.index;
        if let Some(sp) = self.sprite {
            renderer.render_sprite_set_bitmap(sp, self.bitmap[self.index]);
        }
        let delay = self.delay[self.index];
        self.timer = timers.set(time_ticks, delay, owner_id.0 as u32, cb_id);
    }

    /// `0x01009950`: `pb_flasher_start`
    pub fn start(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        owner_id: ComponentId,
        cb_id: u32,
        index: usize,
    ) {
        self.index = index & 1;
        self.callback(timers, renderer, time_ticks, owner_id, cb_id);
    }

    /// `0x0100996F`: `pb_flasher_stop`
    pub fn stop(&mut self, timers: &mut TimerQueue, renderer: &mut Renderer, index: i32) {
        if self.timer != 0 {
            timers.kill(self.timer);
        }
        self.timer = 0;
        if index >= 0 {
            let idx = (index as usize) & 1;
            self.index = idx;
            if let Some(sp) = self.sprite {
                renderer.render_sprite_set_bitmap(sp, self.bitmap[idx]);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LightPlayerBackup {
    pub flasher_active: bool,
    pub float_index: i32,
    pub bmp_index: i32,
    pub message_field: i32,
}

/// `TLight` (`light.c:91-480`).
#[derive(Debug, Clone)]
pub struct Light {
    pub base: ComponentBase,
    pub flasher: Flasher,
    pub timer: i32,
    pub flash_timer: i32,
    pub timer_time0: f32,
    pub timer_time1: f32,
    pub unused_7a: f32,
    pub bmp_index: i32,
    pub float_index: i32,
    pub blink_flag: bool,
    pub second_flag: bool,
    pub flasher_active: bool,
    pub flash_timer_flag: bool,
    pub player_backup: [LightPlayerBackup; 4],
}

impl Light {
    /// `0x0100AD21`: `pb_tlight_ctor`
    pub fn new(
        base: ComponentBase,
        delay0: f32,
        delay1: f32,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
    ) -> Self {
        let mut l = Self {
            base,
            flasher: Flasher::default(),
            timer: 0,
            flash_timer: 0,
            timer_time0: delay0,
            timer_time1: delay1,
            unused_7a: 1.0,
            bmp_index: 0,
            float_index: 0,
            blink_flag: false,
            second_flag: false,
            flasher_active: false,
            flash_timer_flag: false,
            player_backup: [LightPlayerBackup::default(); 4],
        };
        l.reset(timers, renderer);
        l.flasher.delay = [delay0, delay1];
        l
    }

    /// `0x010099A8`: `pb_tlight_reset`
    pub fn reset(&mut self, timers: &mut TimerQueue, renderer: &mut Renderer) {
        if self.timer != 0 {
            timers.kill(self.timer);
        }
        if self.flash_timer != 0 {
            timers.kill(self.flash_timer);
        }
        if self.flasher_active {
            self.flasher.stop(timers, renderer, -1);
        }
        self.unused_7a = 1.0;
        self.timer = 0;
        self.flash_timer = 0;
        self.bmp_index = 0;
        self.float_index = 0;
        self.blink_flag = false;
        self.second_flag = false;
        self.flasher_active = false;
        self.flash_timer_flag = false;
        if let Some(sp) = self.base.render_sprite {
            renderer.render_sprite_set_bitmap(sp, None);
        }
        self.flasher.sprite = self.base.render_sprite;
        self.flasher.bitmap[0] = None;
        if let Some(&b0) = self.base.bitmaps.first() {
            self.flasher.bitmap[1] = Some(b0);
        }
        self.base.message_field = 0;
    }

    /// `0x01009A8F`: `pb_tlight_schedule_timeout`
    pub fn schedule_timeout(
        &mut self,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        expired_cb_id: u32,
        time: f32,
    ) {
        self.flasher.delay = [self.timer_time0, self.timer_time1];
        if self.timer != 0 {
            timers.kill(self.timer);
        }
        self.timer = 0;
        // Original nutzt `fcomp`: nur `time <= 0.0` überspringt den Timer (NaN plant ein).
        if matches!(time.partial_cmp(&0.0), Some(std::cmp::Ordering::Greater) | None) {
            self.timer = timers.set(time_ticks, time, self_id.0 as u32, expired_cb_id);
        }
    }

    /// `0x01009A2A`: `pb_tlight_timer_expired`
    /// Gibt `Some(60)` zurück, falls `control_handler_id.is_some()`.
    #[allow(clippy::too_many_arguments)]
    pub fn timer_expired(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        self_id: ComponentId,
        flasher_cb_id: u32,
        expired_cb_id: u32,
    ) -> Option<i32> {
        if self.flasher_active {
            self.flasher.stop(timers, renderer, -1);
        }
        if let Some(sp) = self.base.render_sprite {
            renderer.render_sprite_set_bitmap(sp, self.flasher.bitmap[self.bmp_index as usize & 1]);
        }
        let flash_pending = self.flash_timer_flag;
        self.blink_flag = false;
        self.second_flag = false;
        self.flasher_active = false;
        self.timer = 0;
        if flash_pending {
            self.flash_timer_flag = false;
            self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, 0, 1, 20, 0.0);
        }
        self.base.control_handler_id.map(|_| 60)
    }

    /// `0x01009AE3`: `pb_tlight_message`
    #[allow(clippy::too_many_arguments)]
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        renderer: &mut Renderer,
        time_ticks: i32,
        self_id: ComponentId,
        flasher_cb_id: u32,
        expired_cb_id: u32,
        current_player: usize,
        player_count: usize,
        code: i32,
        value: f32,
    ) -> i32 {
        if code > 1020 {
            if code != 1024 {
                return 0;
            }
            self.reset(timers, renderer);
            let backup = LightPlayerBackup {
                flasher_active: self.flasher_active,
                float_index: self.float_index,
                bmp_index: self.bmp_index,
                message_field: self.base.message_field,
            };
            for slot in self.player_backup.iter_mut().take(player_count.min(4)) {
                *slot = backup;
            }
            return 0;
        }
        if code == 1020 {
            if current_player < 4 {
                self.player_backup[current_player] = LightPlayerBackup {
                    flasher_active: self.flasher_active,
                    float_index: self.float_index,
                    bmp_index: self.bmp_index,
                    message_field: self.base.message_field,
                };
            }
            self.reset(timers, renderer);
            let idx = f64::from(value).floor() as i32;
            if (0..4).contains(&idx) {
                let b = self.player_backup[idx as usize];
                self.flasher_active = b.flasher_active;
                self.float_index = b.float_index;
                self.bmp_index = b.bmp_index;
                self.base.message_field = b.message_field;
            }
            if self.float_index != 0 {
                let fi = self.float_index as f32;
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 11, fi);
            }
            if self.bmp_index != 0 {
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 1, 0.0);
            }
            if self.flasher_active {
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 4, 0.0);
            }
            return 0;
        }

        match code {
            0 => {
                self.bmp_index = 0;
                if !self.flasher_active && !self.blink_flag && !self.second_flag
                    && let Some(sp) = self.base.render_sprite
                {
                    renderer.render_sprite_set_bitmap(sp, self.flasher.bitmap[0]);
                }
                0
            }
            1 => {
                self.bmp_index = 1;
                if !self.flasher_active && !self.blink_flag && !self.second_flag
                    && let Some(sp) = self.base.render_sprite
                {
                    renderer.render_sprite_set_bitmap(sp, self.flasher.bitmap[1]);
                }
                0
            }
            2 => self.bmp_index,
            3 => i32::from(self.flasher_active),
            4 => {
                self.schedule_timeout(timers, time_ticks, self_id, expired_cb_id, 0.0);
                if !self.flasher_active || self.flasher.timer == 0 {
                    let bi = self.bmp_index as usize & 1;
                    self.flasher_active = true;
                    self.second_flag = false;
                    self.blink_flag = false;
                    self.flash_timer_flag = false;
                    self.flasher.start(timers, renderer, time_ticks, self_id, flasher_cb_id, bi);
                }
                0
            }
            5 => {
                self.flasher.delay[0] = (f64::from(value) * f64::from(self.timer_time0)) as f32;
                self.flasher.delay[1] = (f64::from(value) * f64::from(self.timer_time1)) as f32;
                0
            }
            6 => {
                self.flasher.delay = [self.timer_time0, self.timer_time1];
                0
            }
            7 => {
                if !self.flasher_active {
                    let bi = self.bmp_index as usize & 1;
                    self.flasher.start(timers, renderer, time_ticks, self_id, flasher_cb_id, bi);
                }
                self.flasher_active = true;
                self.second_flag = false;
                self.flash_timer_flag = false;
                self.blink_flag = false;
                self.schedule_timeout(timers, time_ticks, self_id, expired_cb_id, value);
                0
            }
            8 => {
                if !self.blink_flag {
                    if self.flasher_active {
                        self.flasher.stop(timers, renderer, 0);
                        self.flasher_active = false;
                    } else if let Some(sp) = self.base.render_sprite {
                        renderer.render_sprite_set_bitmap(sp, self.flasher.bitmap[0]);
                    }
                    self.blink_flag = true;
                    self.second_flag = false;
                }
                self.schedule_timeout(timers, time_ticks, self_id, expired_cb_id, value);
                0
            }
            9 => {
                if !self.second_flag {
                    if self.flasher_active {
                        self.flasher.stop(timers, renderer, 1);
                        self.flasher_active = false;
                    } else if let Some(sp) = self.base.render_sprite {
                        renderer.render_sprite_set_bitmap(sp, self.flasher.bitmap[1]);
                    }
                    self.second_flag = true;
                    self.blink_flag = false;
                }
                self.schedule_timeout(timers, time_ticks, self_id, expired_cb_id, value);
                0
            }
            11 => {
                let mut fi = f64::from(value).floor() as i32;
                // Original: `FloatIndex` darf bis `Count` gehen (das Bitmap dahinter ist dann leer, `None`).
                let count = self.base.bitmaps.len() as i32;
                if fi > count {
                    fi = count;
                }
                if fi < 0 {
                    fi = 0;
                }
                self.float_index = fi;
                self.flasher.bitmap[0] = None;
                self.flasher.bitmap[1] = self.base.bitmaps.get(fi as usize).copied();
                let idx = if self.flasher_active {
                    self.flasher.index
                } else if self.blink_flag {
                    0
                } else if !self.second_flag {
                    self.bmp_index as usize & 1
                } else {
                    1
                };
                if let Some(sp) = self.base.render_sprite {
                    renderer.render_sprite_set_bitmap(sp, self.flasher.bitmap[idx]);
                }
                0
            }
            12 => {
                let count = self.base.bitmaps.len() as i32;
                let idx = (self.float_index + 1).min(count);
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 11, idx as f32)
            }
            13 => {
                let idx = (self.float_index - 1).max(0);
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 11, idx as f32)
            }
            14 => {
                if self.timer != 0 {
                    timers.kill(self.timer);
                }
                self.timer = 0;
                if self.flasher_active {
                    self.flasher.stop(timers, renderer, -1);
                }
                self.flasher_active = false;
                self.blink_flag = false;
                self.second_flag = false;
                if let Some(sp) = self.base.render_sprite {
                    renderer.render_sprite_set_bitmap(sp, self.flasher.bitmap[self.bmp_index as usize & 1]);
                }
                0
            }
            15 => {
                self.flash_timer_flag = false;
                if self.flash_timer != 0 {
                    timers.kill(self.flash_timer);
                }
                self.flash_timer = 0;
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 1, 0.0);
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 7, value);
                0
            }
            16 => {
                if self.flash_timer != 0 {
                    timers.kill(self.flash_timer);
                }
                self.flash_timer = 0;
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 7, value);
                self.flash_timer_flag = true;
                0
            }
            17 => {
                let sub = if f64::from(value).floor() as i32 != 0 { 1 } else { 0 };
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, sub, 0.0);
                self.bmp_index
            }
            18 => {
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 17, value);
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 14, 0.0);
                self.bmp_index
            }
            19 => {
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 1, 0.0);
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 14, 0.0);
                0
            }
            20 => {
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 0, 0.0);
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 14, 0.0);
                0
            }
            21 => {
                let v = if self.bmp_index == 0 { 1.0 } else { 0.0 };
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 17, v);
                self.bmp_index
            }
            22 => {
                let v = if self.bmp_index == 0 { 1.0 } else { 0.0 };
                self.message(timers, renderer, time_ticks, self_id, flasher_cb_id, expired_cb_id, current_player, player_count, 18, v);
                self.bmp_index
            }
            23 => {
                self.base.message_field = f64::from(value).floor() as i32;
                0
            }
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LightGroupBackup {
    pub message_field: i32,
    pub animation_code: i32,
    pub animation_speed: f32,
}

/// `TLightGroup` (`light.c:487-1083`).
#[derive(Debug, Clone)]
pub struct LightGroup {
    pub base: ComponentBase,
    pub lights: Vec<ComponentId>,
    pub animation_timer: i32,
    pub timer: i32,
    pub default_animation_speed: f32,
    pub animation_speed: f32,
    pub animation_code: i32,
    pub unknown_3e: i32,
    pub player_backup: [LightGroupBackup; 4],
}

impl LightGroup {
    /// `0x0100ADB1`: `pb_tlightgroup_ctor`
    pub fn new(base: ComponentBase, default_speed: f32, lights: Vec<ComponentId>) -> Self {
        Self {
            base,
            lights,
            animation_timer: 0,
            timer: 0,
            default_animation_speed: default_speed,
            // C: `lightgroup_reset` laeuft im Konstruktor VOR dem Laden der Standardgeschwindigkeit -> 0 bis zum naechsten Reset
            animation_speed: 0.0,
            animation_code: 0,
            unknown_3e: 0,
            player_backup: [LightGroupBackup::default(); 4],
        }
    }

    /// `0x01009FEB`: `pb_tlightgroup_reset`
    pub fn reset(&mut self, timers: &mut TimerQueue) {
        if self.animation_timer != 0 {
            timers.kill(self.animation_timer);
        }
        self.animation_timer = 0;
        if self.timer != 0 {
            timers.kill(self.timer);
        }
        self.timer = 0;
        self.animation_code = 0;
        self.unknown_3e = 0;
        self.animation_speed = self.default_animation_speed;
    }

    /// `0x0100A04A`: `pb_tlightgroup_reschedule_animation`
    pub fn reschedule_animation(
        &mut self,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        expired_cb_id: u32,
        time: f32,
    ) {
        if self.animation_timer != 0 {
            timers.kill(self.animation_timer);
        }
        self.animation_timer = 0;
        if time > 0.0 {
            self.animation_speed = time;
        } else if time < 0.0 {
            self.animation_speed = self.default_animation_speed;
        } else {
            self.animation_code = 0;
            self.unknown_3e = 0;
            return;
        }
        self.animation_timer = timers.set(time_ticks, self.animation_speed, self_id.0 as u32, expired_cb_id);
    }

    /// `0x0100A149`: `pb_tlightgroup_notify_timer_expired`
    pub fn notify_timer_expired(&mut self) -> i32 {
        self.timer = 0;
        0x3D
    }

    /// `0x0100A027`: `pb_tlightgroup_timer_expired`
    pub fn take_timer_expired(&mut self) -> (i32, f32) {
        self.animation_timer = 0;
        (self.animation_code, self.animation_speed)
    }

    /// `0x0100A0B4`: `pb_tlightgroup_next_light_up`
    pub fn next_light_up<F: Fn(ComponentId) -> bool>(&self, is_lit: F) -> Option<usize> {
        self.lights.iter().position(|&id| !is_lit(id))
    }

    /// `0x0100A0DE`: `pb_tlightgroup_next_light_down`
    pub fn next_light_down<F: Fn(ComponentId) -> bool>(&self, is_lit: F) -> Option<usize> {
        self.lights.iter().rposition(|&id| is_lit(id))
    }

    /// `0x0100A104`: `pb_tlightgroup_start_animation`
    pub fn start_animation<L, M>(&self, timers: &mut TimerQueue, is_lit: L, mut send_light: M)
    where
        L: Fn(ComponentId) -> bool,
        M: FnMut(&mut TimerQueue, ComponentId, i32, f32),
    {
        for &id in self.lights.iter().rev() {
            let code = if is_lit(id) { 9 } else { 8 };
            send_light(timers, id, code, 0.0);
        }
    }

    /// `0x0100A166`: `pb_tlightgroup_message` (vollständige Implementierung inkl. 0x18..0x2E, 0x3FC, 0x400).
    /// `ctrl_log`: sammelt ausgelöste Control-Handler-Codes (z. B. `0x2D` vor der Indexprüfung wie in `light.c:1043`).
    #[allow(clippy::too_many_arguments)]
    pub fn message<G, S, M>(
        &mut self,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        expired_cb_id: u32,
        notify_cb_id: u32,
        current_player: usize,
        player_count: usize,
        code: i32,
        value: f32,
        get_light: &G,
        set_light_msg: &mut S,
        send_light: &mut M,
        ctrl_log: &mut Vec<i32>,
    ) -> i32
    where
        G: Fn(ComponentId) -> (i32, i32, bool, bool, bool), // (bmp_index, msg_field, flasher_active, second_flag, blink_flag)
        S: FnMut(ComponentId, i32),
        M: FnMut(&mut TimerQueue, ComponentId, i32, f32),
    {
        if code > 0x3F1 {
            if code == 0x3F3 || code == 0x3FE {
                return 0;
            }
            if code == 0x3FC {
                if current_player < 4 {
                    self.player_backup[current_player] = LightGroupBackup {
                        message_field: self.base.message_field,
                        animation_code: self.animation_code,
                        animation_speed: self.animation_speed,
                    };
                }
                self.reset(timers);
                let idx = f64::from(value).floor() as i32;
                if (0..4).contains(&idx) {
                    let b = self.player_backup[idx as usize];
                    self.base.message_field = b.message_field;
                    self.animation_code = b.animation_code;
                    self.animation_speed = b.animation_speed;
                }
                if self.base.message_field != 0 {
                    let (ac, asp) = self.take_timer_expired();
                    return self.message(rng, timers, time_ticks, self_id, expired_cb_id, notify_cb_id, current_player, player_count, ac, asp, get_light, set_light_msg, send_light, ctrl_log);
                }
                return 0;
            }
            if code == 0x400 {
                self.reset(timers);
                let backup = LightGroupBackup {
                    message_field: self.base.message_field,
                    animation_code: self.animation_code,
                    animation_speed: self.animation_speed,
                };
                for slot in self.player_backup.iter_mut().take(player_count.min(4)) {
                    *slot = backup;
                }
                return 0;
            }
        } else if code == 0x3F0 || code == 0x3F1 {
            return 0;
        } else if (0x18..=0x2E).contains(&code) {
            let count = self.lights.len();
            match code {
                0x18 if count > 0 => {
                    let last = get_light(self.lights[count - 1]);
                    if last.2 || last.3 || last.4 {
                        return 0;
                    }
                    if self.animation_code != 0 {
                        self.message(rng, timers, time_ticks, self_id, expired_cb_id, notify_cb_id, current_player, player_count, 0x22, 0.0, get_light, set_light_msg, send_light, ctrl_log);
                    }
                    self.unknown_3e = 1;
                    self.animation_code = code;
                    let (saved_bmp, saved_msg) = (last.0, last.1);
                    for i in (1..count).rev() {
                        let prev = get_light(self.lights[i - 1]);
                        send_light(timers, self.lights[i], i32::from(prev.0 != 0), 0.0);
                        set_light_msg(self.lights[i], prev.1);
                    }
                    send_light(timers, self.lights[0], i32::from(saved_bmp != 0), 0.0);
                    set_light_msg(self.lights[0], saved_msg);
                    self.reschedule_animation(timers, time_ticks, self_id, expired_cb_id, value);
                    return 0;
                }
                0x19 if count > 0 => {
                    let last = get_light(self.lights[count - 1]);
                    if last.2 || last.3 || last.4 {
                        return 0;
                    }
                    if self.animation_code != 0 {
                        self.message(rng, timers, time_ticks, self_id, expired_cb_id, notify_cb_id, current_player, player_count, 0x22, 0.0, get_light, set_light_msg, send_light, ctrl_log);
                    }
                    let first = get_light(self.lights[0]);
                    self.unknown_3e = 1;
                    self.animation_code = code;
                    let (saved_bmp, saved_msg) = (first.0, first.1);
                    for k in 0..count - 1 {
                        let next = get_light(self.lights[k + 1]);
                        send_light(timers, self.lights[k], i32::from(next.0 != 0), 0.0);
                        set_light_msg(self.lights[k], next.1);
                    }
                    send_light(timers, self.lights[count - 1], i32::from(saved_bmp != 0), 0.0);
                    set_light_msg(self.lights[count - 1], saved_msg);
                    self.reschedule_animation(timers, time_ticks, self_id, expired_cb_id, value);
                    return 0;
                }
                0x1A if count > 0 => {
                    if self.unknown_3e != 0 || self.animation_code == 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    self.animation_code = code;
                    self.unknown_3e = 0;
                    let saved = get_light(self.lights[count - 1]).3;
                    for i in (1..count).rev() {
                        let prev = get_light(self.lights[i - 1]).3;
                        send_light(timers, self.lights[i], 8 + i32::from(prev), 0.0);
                    }
                    send_light(timers, self.lights[0], 8 + i32::from(saved), 0.0);
                    self.reschedule_animation(timers, time_ticks, self_id, expired_cb_id, value);
                    return 0;
                }
                0x1B if count > 0 => {
                    if self.unknown_3e != 0 || self.animation_code == 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    self.animation_code = code;
                    self.unknown_3e = 0;
                    let saved = get_light(self.lights[0]).3;
                    for k in 0..count - 1 {
                        let next = get_light(self.lights[k + 1]).3;
                        send_light(timers, self.lights[k], 8 + i32::from(next), 0.0);
                    }
                    send_light(timers, self.lights[count - 1], 8 + i32::from(saved), 0.0);
                    self.reschedule_animation(timers, time_ticks, self_id, expired_cb_id, value);
                    return 0;
                }
                0x1C => {
                    if self.unknown_3e != 0 || self.animation_code == 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    self.animation_code = code;
                    self.unknown_3e = 0;
                    for k in 0..count.saturating_sub(1) {
                        if (rng.next_i32() % 100) > 70 {
                            let t = ((f64::from(rng.next_i32()) * PB_RAND_SCALE) * f64::from(value))
                                * PB_BLINK_MULT
                                + PB_BLINK_BASE;
                            send_light(timers, self.lights[k], 9, t as f32);
                        }
                    }
                    self.reschedule_animation(timers, time_ticks, self_id, expired_cb_id, value);
                    return 0;
                }
                0x1D => {
                    if self.unknown_3e != 0 || self.animation_code == 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    self.animation_code = code;
                    self.unknown_3e = 0;
                    for k in 0..count.saturating_sub(1) {
                        let v = if (rng.next_i32() % 100) > 70 { 1.0 } else { 0.0 };
                        send_light(timers, self.lights[k], 0x12, v);
                    }
                    self.reschedule_animation(timers, time_ticks, self_id, expired_cb_id, value);
                    return 0;
                }
                0x1E if count > 0 => {
                    let num_dark = self.lights.iter().rev().filter(|&&id| get_light(id).0 == 0).count() as i32;
                    if num_dark == 0 {
                        return 0;
                    }
                    let mut pick = rng.next_i32() % num_dark;
                    for &id in self.lights.iter().rev() {
                        if get_light(id).0 == 0 {
                            if pick == 0 {
                                send_light(timers, id, 1, 0.0);
                                break;
                            }
                            pick -= 1;
                        }
                    }
                    if self.animation_code != 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    return 0;
                }
                0x1F if count > 0 => {
                    let num_lit = self.lights.iter().rev().filter(|&&id| get_light(id).0 != 0).count() as i32;
                    if num_lit == 0 {
                        return 0;
                    }
                    let mut pick = rng.next_i32() % num_lit;
                    for &id in self.lights.iter().rev() {
                        if get_light(id).0 != 0 {
                            if pick == 0 {
                                send_light(timers, id, 0, 0.0);
                                break;
                            }
                            pick -= 1;
                        }
                    }
                    if self.animation_code != 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    return 0;
                }
                0x20 => {
                    let Some(idx) = self.next_light_up(|id| get_light(id).0 != 0) else {
                        return 0;
                    };
                    send_light(timers, self.lights[idx], 1, 0.0);
                    if self.animation_code != 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    return 1;
                }
                0x21 => {
                    let Some(idx) = self.next_light_down(|id| get_light(id).0 != 0) else {
                        return 0;
                    };
                    send_light(timers, self.lights[idx], 0, 0.0);
                    if self.animation_code != 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    return 1;
                }
                0x22 => {
                    if self.animation_timer != 0 {
                        timers.kill(self.animation_timer);
                    }
                    let anim = self.animation_code;
                    self.animation_timer = 0;
                    if anim == 0x1A || anim == 0x1B || anim == 0x1C {
                        self.message(rng, timers, time_ticks, self_id, expired_cb_id, notify_cb_id, current_player, player_count, 0x0E, 0.0, get_light, set_light_msg, send_light, ctrl_log);
                    }
                    self.animation_code = 0;
                    self.unknown_3e = 0;
                    return 0;
                }
                0x23 => {
                    let idx = f64::from(value).floor() as i32;
                    if idx < 0 || idx >= count as i32 {
                        return 0;
                    }
                    send_light(timers, self.lights[idx as usize], 1, 0.0);
                    if self.animation_code != 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    return 0;
                }
                0x24 => {
                    let idx = f64::from(value).floor() as i32;
                    if idx < 0 || idx >= count as i32 {
                        return 0;
                    }
                    send_light(timers, self.lights[idx as usize], 0, 0.0);
                    if self.animation_code != 0 {
                        self.start_animation(timers, |id| get_light(id).0 != 0, &mut *send_light);
                    }
                    return 0;
                }
                0x25 => {
                    return self.lights.iter().rev().filter(|&&id| get_light(id).0 != 0).count() as i32;
                }
                0x26 => return count as i32,
                0x27 => return self.animation_code,
                0x28 => return self.unknown_3e,
                0x29 => {
                    let Some(idx) = self.next_light_up(|id| get_light(id).0 != 0) else {
                        return 0;
                    };
                    if self.animation_code != 0 || self.unknown_3e != 0 {
                        self.message(rng, timers, time_ticks, self_id, expired_cb_id, notify_cb_id, current_player, player_count, 0x22, 0.0, get_light, set_light_msg, send_light, ctrl_log);
                    }
                    send_light(timers, self.lights[idx], 0x0F, value);
                    return 1;
                }
                0x2A => {
                    let Some(idx) = self.next_light_down(|id| get_light(id).0 != 0) else {
                        return 0;
                    };
                    if self.animation_code != 0 || self.unknown_3e != 0 {
                        self.message(rng, timers, time_ticks, self_id, expired_cb_id, notify_cb_id, current_player, player_count, 0x22, 0.0, get_light, set_light_msg, send_light, ctrl_log);
                    }
                    send_light(timers, self.lights[idx], 0x10, value);
                    return 1;
                }
                0x2B => {
                    if self.timer != 0 {
                        timers.kill(self.timer);
                    }
                    self.timer = 0;
                    if matches!(value.partial_cmp(&0.0), Some(std::cmp::Ordering::Greater) | None) {
                        self.timer = timers.set(time_ticks, value, self_id.0 as u32, notify_cb_id);
                    }
                    return 0;
                }
                0x2C => {
                    for &id in self.lights.iter().rev() {
                        if get_light(id).0 != 0 {
                            send_light(timers, id, 0, 0.0);
                            send_light(timers, id, 0x10, value);
                        }
                    }
                    return 0;
                }
                0x2D => {
                    ctrl_log.push(0x2D);
                    let idx = f64::from(value).floor() as i32;
                    if idx < 0 || idx > count as i32 {
                        return 0;
                    }
                    let mut i = count as i32 - 1;
                    while i > idx {
                        send_light(timers, self.lights[i as usize], 0x14, 0.0);
                        i -= 1;
                    }
                    while i >= 0 {
                        send_light(timers, self.lights[i as usize], 0x13, 0.0);
                        i -= 1;
                    }
                    return 0;
                }
                0x2E => {
                    let Some(idx) = self.next_light_down(|id| get_light(id).0 != 0) else {
                        return 0;
                    };
                    send_light(timers, self.lights[idx], 4, 0.0);
                    return 0;
                }
                _ => return 0,
            }
        }

        // Default: broadcast last-to-first
        for &id in self.lights.iter().rev() {
            send_light(timers, id, code, value);
        }
        0
    }
}

/// `TLightBargraph` (`light.c:1090-1266`).
#[derive(Debug, Clone)]
pub struct LightBargraph {
    pub group: LightGroup,
    pub timer: i32,
    pub current_value: i32,
    pub pulse_array: Vec<f32>,
    pub player_backup: [i32; 4],
}

impl LightBargraph {
    /// `0x0100AE72`: `pb_tlightbargraph_ctor`
    pub fn new(base: ComponentBase, default_speed: f32, lights: Vec<ComponentId>, pulse_array: Vec<f32>) -> Self {
        let mut group = LightGroup::new(base, default_speed, lights);
        // C: `lightbargraph_reset` im Konstruktor ruft `lightgroup_reset` (setzt die Geschwindigkeit auf den Standard)
        group.animation_speed = group.default_animation_speed;
        Self { group, timer: 0, current_value: 0, pulse_array, player_backup: [0; 4] }
    }

    /// `0x0100AAA9`: `pb_tlightbargraph_reset`
    pub fn reset(&mut self, timers: &mut TimerQueue) {
        if self.timer != 0 {
            timers.kill(self.timer);
            self.timer = 0;
        }
        self.current_value = 0;
        self.group.reset(timers);
    }

    /// `0x0100AAD9`: `pb_tlightbargraph_timer_expired`
    /// Liefert `(next_msg_code, next_msg_value, control_code)`.
    /// Vorstufe fuer den Tisch-Dispatch: fuehrt die Schritte aus, die `pb_tlightbargraph_message` **vor** dem
    /// Control-Aufruf `0x2D` macht (in C ruft `TLightGroup::Message(0x2D)` den Handler als erste Anweisung,
    /// `light.c:1043`, also bevor die Lichter gefuellt und `CurrentValue` gesetzt sind).
    ///
    /// Liefert `None`, wenn die Nachricht damit schon fertig ist (Rueckgabe 0), sonst die Nachricht, die danach mit
    /// [`LightBargraph::message`] laufen muss, und ob vorher `control_handler(0x2D)` aufzurufen ist.
    pub fn pre_control(&mut self, timers: &mut TimerQueue, current_player: usize, code: i32, value: f32) -> Option<(i32, f32, bool)> {
        let fills = |s: &Self, v: f32| {
            let count2 = (s.group.lights.len() as i32) << 1;
            (f64::from(v).floor() as i32).min(count2 - 1) >= 0
        };
        match code {
            0x2D => {
                if self.timer != 0 {
                    timers.kill(self.timer);
                }
                self.timer = 0;
                Some((0x2D, value, fills(self, value)))
            }
            0x3FC => {
                if self.timer != 0 {
                    timers.kill(self.timer);
                }
                self.timer = 0;
                if current_player < 4 {
                    self.player_backup[current_player] = self.current_value;
                }
                self.reset(timers);
                let idx = f64::from(value).floor() as i32;
                let restored = if (0..4).contains(&idx) { self.player_backup[idx as usize] } else { 0 };
                self.current_value = restored;
                if restored == 0 {
                    return None;
                }
                Some((0x2D, restored as f32, fills(self, restored as f32)))
            }
            _ => Some((code, value, false)),
        }
    }

    pub fn timer_expired(&mut self) -> (i32, f32, i32) {
        let cur = self.current_value;
        self.timer = 0;
        if cur != 0 {
            (0x2D, (cur - 1) as f32, 0x3C)
        } else {
            (0x14, 0.0, 0x2F)
        }
    }

    /// `0x0100AB28`: `pb_tlightbargraph_message`
    #[allow(clippy::too_many_arguments)]
    pub fn message<G, S, M>(
        &mut self,
        rng: &mut MsvcRng,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        group_expired_cb_id: u32,
        group_notify_cb_id: u32,
        bar_expired_cb_id: u32,
        current_player: usize,
        player_count: usize,
        code: i32,
        value: f32,
        get_light: &G,
        set_light_msg: &mut S,
        send_light: &mut M,
        ctrl_log: &mut Vec<i32>,
    ) -> i32
    where
        G: Fn(ComponentId) -> (i32, i32, bool, bool, bool),
        S: FnMut(ComponentId, i32),
        M: FnMut(&mut TimerQueue, ComponentId, i32, f32),
    {
        if code == 0x25 {
            return self.current_value;
        }
        if code == 0x2D {
            if self.timer != 0 {
                timers.kill(self.timer);
            }
            self.timer = 0;
            let mut idx = f64::from(value).floor() as i32;
            let count2 = (self.group.lights.len() as i32) << 1;
            if idx >= count2 {
                idx = count2 - 1;
            }
            if idx < 0 {
                self.group.message(rng, timers, time_ticks, self_id, group_expired_cb_id, group_notify_cb_id, current_player, player_count, 0x14, 0.0, get_light, set_light_msg, send_light, ctrl_log);
                self.current_value = 0;
                return 0;
            }
            self.group.message(rng, timers, time_ticks, self_id, group_expired_cb_id, group_notify_cb_id, current_player, player_count, 0x2D, (idx / 2) as f32, get_light, set_light_msg, send_light, ctrl_log);
            if (idx & 1) == 0 {
                self.group.message(rng, timers, time_ticks, self_id, group_expired_cb_id, group_notify_cb_id, current_player, player_count, 0x2E, 0.0, get_light, set_light_msg, send_light, ctrl_log);
            }
            if let Some(&delay) = self.pulse_array.get(idx as usize) {
                self.timer = timers.set(time_ticks, delay, self_id.0 as u32, bar_expired_cb_id);
            }
            self.current_value = idx;
            return 0;
        }
        if code == 0x3F3 {
            self.reset(timers);
            return 0;
        }
        if code == 0x3FC {
            if self.timer != 0 {
                timers.kill(self.timer);
            }
            self.timer = 0;
            if current_player < 4 {
                self.player_backup[current_player] = self.current_value;
            }
            self.reset(timers);
            let idx = f64::from(value).floor() as i32;
            let restored = if (0..4).contains(&idx) {
                self.player_backup[idx as usize]
            } else {
                0
            };
            self.current_value = restored;
            if restored != 0 {
                self.message(
                    rng,
                    timers,
                    time_ticks,
                    self_id,
                    group_expired_cb_id,
                    group_notify_cb_id,
                    bar_expired_cb_id,
                    current_player,
                    player_count,
                    0x2D,
                    restored as f32,
                    get_light,
                    set_light_msg,
                    send_light,
                    ctrl_log,
                );
            }
            return 0;
        }
        if code == 0x400 {
            self.reset(timers);
            for slot in self.player_backup.iter_mut().take(player_count.min(4)) {
                *slot = self.current_value;
            }
            self.group.message(rng, timers, time_ticks, self_id, group_expired_cb_id, group_notify_cb_id, current_player, player_count, 0x400, value, get_light, set_light_msg, send_light, ctrl_log);
            return 0;
        }
        self.group.message(rng, timers, time_ticks, self_id, group_expired_cb_id, group_notify_cb_id, current_player, player_count, code, value, get_light, set_light_msg, send_light, ctrl_log);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn light_and_group_flasher_cross_target() {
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
        let mut rng = MsvcRng::new(9001);

        let mut base = ComponentBase::new(Some(1), None);
        base.bitmaps.push(bmp);
        base.render_sprite = Some(sp);
        let mut l = Light::new(base, 0.25, 0.5, &mut tq, &mut renderer);
        assert_eq!(l.bmp_index, 0);
        assert_eq!(l.message(&mut tq, &mut renderer, 0, ComponentId(1), 1, 2, 0, 1, 1, 0.0), 0);
        assert_eq!(l.message(&mut tq, &mut renderer, 0, ComponentId(1), 1, 2, 0, 1, 2, 0.0), 1);
        l.message(&mut tq, &mut renderer, 0, ComponentId(1), 1, 2, 0, 1, 7, 1.0);
        assert!(l.flasher_active);
        assert_ne!(l.timer, 0);
        assert_ne!(l.flasher.timer, 0);
        let idx_before = l.flasher.index;
        l.flasher.callback(&mut tq, &mut renderer, 250, ComponentId(1), 1);
        assert_eq!(l.flasher.index, 1 - idx_before);
        l.flasher.callback(&mut tq, &mut renderer, 500, ComponentId(1), 1);
        assert_eq!(l.flasher.index, idx_before);

        // Toggle via code 22 (hard reset)
        assert_eq!(l.message(&mut tq, &mut renderer, 10, ComponentId(1), 1, 2, 0, 1, 22, 0.0), 0);
        assert!(!l.flasher_active && l.timer == 0 && l.flasher.timer == 0);

        // LightGroup next_light_up / shift / random + LightBargraph
        let mut grp = LightGroup::new(ComponentBase::new(Some(2), None), 0.2, vec![ComponentId(10), ComponentId(11), ComponentId(12)]);
        let states = std::cell::RefCell::new([(1i32, 10i32, false, false, false), (0, 20, false, false, false), (0, 30, false, false, false)]);
        let log = std::cell::RefCell::new(Vec::new());
        let mut ctrl_log = Vec::new();
        assert_eq!(grp.next_light_up(|id| states.borrow()[id.0 - 10].0 != 0), Some(1));
        assert_eq!(grp.next_light_down(|id| states.borrow()[id.0 - 10].0 != 0), Some(0));
        grp.message(
            &mut rng, &mut tq, 0, ComponentId(2), 3, 4, 0, 1, 0x18, 0.5,
            &|id| states.borrow()[id.0 - 10],
            &mut |id, m| states.borrow_mut()[id.0 - 10].1 = m,
            &mut |_, id, c, _| { log.borrow_mut().push((id.0, c)); if c == 0 || c == 1 { states.borrow_mut()[id.0 - 10].0 = c; } },
            &mut ctrl_log,
        );
        assert_eq!(states.borrow()[1].0, 1);
        assert_eq!(states.borrow()[1].1, 10);
        assert_eq!(states.borrow()[0].0, 0);
        assert_eq!(states.borrow()[0].1, 30);

        // LightBargraph cross-target test: 0x2D fills & triggers ctrl 0x2D, 0x25 queries, timer_expired counts down
        let mut bar = LightBargraph::new(
            ComponentBase::new(Some(3), None),
            0.2,
            vec![ComponentId(10), ComponentId(11), ComponentId(12)],
            vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6],
        );
        ctrl_log.clear();
        bar.message(
            &mut rng, &mut tq, 0, ComponentId(3), 3, 4, 5, 0, 2, 0x2D, 4.0,
            &|id| states.borrow()[id.0 - 10],
            &mut |id, m| states.borrow_mut()[id.0 - 10].1 = m,
            &mut |_, id, c, _| {
                if c == 0x13 { states.borrow_mut()[id.0 - 10].0 = 1; }
                else if c == 0x14 { states.borrow_mut()[id.0 - 10].0 = 0; }
                else if c == 4 { states.borrow_mut()[id.0 - 10].2 = true; }
            },
            &mut ctrl_log,
        );
        assert_eq!(bar.current_value, 4);
        assert_eq!(ctrl_log, vec![0x2D]);
        assert!(states.borrow()[2].2); // even index 4 flashes last lit light (index 2)
        assert_eq!(bar.timer_expired(), (0x2D, 3.0, 0x3C));
        bar.current_value = 0;
        assert_eq!(bar.timer_expired(), (0x14, 0.0, 0x2F));
    }

}
