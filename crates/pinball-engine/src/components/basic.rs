//! Blatt- und Hilfskomponenten (`TSound`, `TTimer`, `TComponentGroup`).
//!
//! 1:1-Port von `components_basic.c` (Schritt F2), vollständig ohne `unsafe`.

use crate::components::base::{ComponentBase, ComponentId};
use crate::timer::TimerQueue;

/// `TSound` (`components_basic.c:37-55`).
#[derive(Debug, Clone)]
pub struct SoundComponent {
    pub base: ComponentBase,
    pub sound_index: i32,
}

impl SoundComponent {
    /// `0x0101AA18`: `pb_tsound_ctor`
    pub fn new(group_index: Option<usize>, name: Option<String>, sound_index: i32) -> Self {
        Self {
            base: ComponentBase::new(group_index, name),
            sound_index,
        }
    }

    /// `0x0101797E`: `pb_tsound_play`
    pub fn play<F: FnMut(i32) -> f32>(&self, mut play_sound: F) -> f32 {
        play_sound(self.sound_index)
    }
}

/// `TTimer` (`components_basic.c:58-86`).
#[derive(Debug, Clone)]
pub struct TimerComponent {
    pub base: ComponentBase,
    pub timer: i32,
}

impl TimerComponent {
    /// `0x0101AA56`: `pb_ttimer_ctor`
    pub fn new(group_index: Option<usize>, name: Option<String>) -> Self {
        Self {
            base: ComponentBase::new(group_index, name),
            timer: 0,
        }
    }

    /// `0x0101798C`: `pb_ttimer_timer_expired` — gibt Control-Code `60` zurück.
    pub fn timer_expired(&mut self) -> i32 {
        self.timer = 0;
        60
    }

    /// `0x01018F5B`: `pb_ttimer_message`
    pub fn message(
        &mut self,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        code: i32,
        value: f32,
        callback_id: u32,
    ) -> i32 {
        if code == 59 {
            if self.timer != 0 {
                timers.kill(self.timer);
            }
            self.timer = timers.set(time_ticks, value, self_id.0 as u32, callback_id);
        } else if (code == 1011 || code == 1022 || code == 1024) && self.timer != 0 {
            timers.kill(self.timer);
            self.timer = 0;
        }
        0
    }
}

/// `TComponentGroup` (`components_basic.c:89-161`).
#[derive(Debug, Clone)]
pub struct ComponentGroup {
    pub base: ComponentBase,
    pub members: Vec<ComponentId>,
    pub timer: i32,
}

impl ComponentGroup {
    /// `0x01018FFD`: `pb_tcomponentgroup_ctor`
    pub fn new(group_index: Option<usize>, name: Option<String>, members: Vec<ComponentId>) -> Self {
        Self {
            base: ComponentBase::new(group_index, name),
            members,
            timer: 0,
        }
    }

    /// `0x010159DC`: `pb_tcomponentgroup_notify_timer_expired` — gibt Control-Code `61` zurück.
    pub fn notify_timer_expired(&mut self) -> i32 {
        self.timer = 0;
        61
    }

    /// `0x010159F9`: `pb_tcomponentgroup_message`
    /// Leitet zulässige Codes in **umgekehrter Reihenfolge** (`rev()`) an alle Mitglieder weiter.
    #[allow(clippy::too_many_arguments)]
    pub fn message<F>(
        &mut self,
        timers: &mut TimerQueue,
        time_ticks: i32,
        self_id: ComponentId,
        code: i32,
        value: f32,
        notify_cb_id: u32,
        mut send_to_member: F,
    ) -> i32
    where
        F: FnMut(ComponentId, i32, f32),
    {
        if code == 48 {
            if self.timer != 0 {
                timers.kill(self.timer);
                self.timer = 0;
            }
            if f64::from(value) > 0.0 {
                self.timer = timers.set(time_ticks, value, self_id.0 as u32, notify_cb_id);
            }
        } else if !((code > 1007 && code <= 1011) || code == 1020 || code == 1022) {
            for &member in self.members.iter().rev() {
                send_to_member(member, code, value);
            }
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sound_timer_and_group_semantics_cross_target() {
        let s = SoundComponent::new(Some(1), Some("snd".into()), 17);
        let mut played = Vec::new();
        let dur = s.play(|id| {
            played.push(id);
            0.25
        });
        assert_eq!(played, vec![17]);
        assert_eq!(dur.to_bits(), 0.25_f32.to_bits());

        let mut tq = TimerQueue::new(64);
        let mut t = TimerComponent::new(Some(2), Some("tmr".into()));
        t.message(&mut tq, 0, ComponentId(2), 59, 0.5, 10);
        assert_ne!(t.timer, 0);
        let old = t.timer;
        // Re-arming kills the old timer and sets a new one.
        t.message(&mut tq, 100, ComponentId(2), 59, 1.0, 10);
        assert_ne!(t.timer, old);
        assert_eq!(tq.active_count(), 1);
        // 1011 / 1022 / 1024 cancel the timer.
        t.message(&mut tq, 200, ComponentId(2), 1011, 0.0, 10);
        assert_eq!(t.timer, 0);
        assert_eq!(tq.active_count(), 0);
        assert_eq!(t.timer_expired(), 60);

        let mut g = ComponentGroup::new(
            Some(3),
            Some("grp".into()),
            vec![ComponentId(10), ComponentId(20), ComponentId(30)],
        );
        // Code 48 schedules notify timer only when value > 0.
        g.message(&mut tq, 0, ComponentId(3), 48, 0.2, 11, |_, _, _| {});
        assert_ne!(g.timer, 0);
        assert_eq!(tq.active_count(), 1);
        g.message(&mut tq, 0, ComponentId(3), 48, 0.0, 11, |_, _, _| {});
        assert_eq!(g.timer, 0);
        assert_eq!(tq.active_count(), 0);
        assert_eq!(g.notify_timer_expired(), 61);

        // Filtered codes (1008..=1011, 1020, 1022) must NOT be forwarded.
        let mut log = Vec::new();
        for blocked in [1008, 1009, 1010, 1011, 1020, 1022] {
            g.message(&mut tq, 0, ComponentId(3), blocked, 1.0, 11, |id, c, _| {
                log.push((id.0, c));
            });
        }
        assert!(log.is_empty());

        // Normal codes forward in REVERSE order (Count - 1 down to 0).
        g.message(&mut tq, 0, ComponentId(3), 77, 1.5, 11, |id, c, _| {
            log.push((id.0, c));
        });
        assert_eq!(log, vec![(30, 77), (20, 77), (10, 77)]);
    }

}
