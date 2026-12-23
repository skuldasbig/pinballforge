//! Sortierte Timer-Warteschlange (1:1-Port von `clean/timer.c`, Schritt B4).
//!
//! Bewahrt alle Eigenheiten des Originals:
//! - Pool-Grenze (`max_count`, im Spiel 64): `set()` liefert `0`, wenn der Pool voll ist.
//! - Sortiertes Einfügen nach `target_time` (gleiche Zielzeiten bleiben in FIFO-Reihenfolge).
//! - `check()` feuert zunächst höchstens **2** fällige Timer und danach alle weiteren,
//!   die mindestens **100 ms überfällig** sind (`time_ticks >= target_time + 100`).
//! - Der Eintrag wird **vor** dem Callback ausgehängt, sodass der Callback gefahrlos
//!   Timer setzen oder löschen darf.

/// Standard-Poolgröße aus Space Cadet Pinball.
pub const DEFAULT_TIMER_POOL: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TimerEntry {
    target_time: i32,
    caller: u32,
    callback: u32,
    timer_id: i32,
}

/// Zustand eines laufenden `pb_timer_check` (siehe [`TimerQueue::check_step`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct CheckState {
    phase: u8,
    /// Anzahl bisher ausgeloester Timer (Rueckgabewert von `pb_timer_check`).
    pub fired: i32,
}

#[derive(Debug, Clone)]
pub struct TimerQueue {
    active: Vec<TimerEntry>,
    max_count: usize,
    set_count: i32,
}

impl Default for TimerQueue {
    fn default() -> Self {
        Self::new(DEFAULT_TIMER_POOL)
    }
}

impl TimerQueue {
    pub fn new(max_count: usize) -> Self {
        Self {
            active: Vec::with_capacity(max_count),
            max_count,
            set_count: 1,
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn max_count(&self) -> usize {
        self.max_count
    }

    pub fn target_time(&self, timer_id: i32) -> Option<i32> {
        self.active.iter().find(|e| e.timer_id == timer_id).map(|e| e.target_time)
    }

    /// Aktive Timer in Ausloese-Reihenfolge: `(target_time, caller, callback, timer_id)`.
    pub fn entries(&self) -> Vec<(i32, u32, u32, i32)> {
        self.active.iter().map(|e| (e.target_time, e.caller, e.callback, e.timer_id)).collect()
    }

    pub fn clear(&mut self) {
        self.active.clear();
        self.set_count = 1;
    }

    /// Entspricht `pb_timer_set`.
    pub fn set(&mut self, time_ticks: i32, seconds: f32, caller: u32, callback: u32) -> i32 {
        let target_time = time_ticks.wrapping_sub((f64::from(seconds) * -1000.0) as i32);
        if self.active.len() >= self.max_count {
            return 0;
        }

        let insert_at = self
            .active
            .iter()
            .position(|entry| target_time < entry.target_time)
            .unwrap_or(self.active.len());

        let timer_id = self.set_count;
        self.active.insert(
            insert_at,
            TimerEntry { target_time, caller, callback, timer_id },
        );

        self.set_count = self.set_count.wrapping_add(1);
        if self.set_count <= 0 {
            self.set_count = 1;
        }
        timer_id
    }

    /// Entspricht `pb_timer_check`.
    /// `on_fire(queue, callback_id, timer_id, caller)` darf `set`/`kill` auf `queue` aufrufen.
    pub fn check<F>(&mut self, time_ticks: i32, mut on_fire: F) -> i32
    where
        F: FnMut(&mut Self, u32, i32, u32),
    {
        let mut st = CheckState::default();
        while let Some((callback, timer_id, caller)) = self.check_step(time_ticks, &mut st) {
            on_fire(self, callback, timer_id, caller);
        }
        st.fired
    }

    /// Ein Schritt von `pb_timer_check`: liefert den naechsten auszuloesenden Timer `(callback, timer_id, caller)`
    /// (der Eintrag ist schon ausgehaengt) oder `None`, wenn nichts mehr faellig ist. Der Aufrufer darf zwischen den
    /// Schritten `set`/`kill` ausfuehren (der Tisch ruft so die Callbacks, die den ganzen Tisch brauchen).
    pub fn check_step(&mut self, time_ticks: i32, st: &mut CheckState) -> Option<(u32, i32, u32)> {
        loop {
            match st.phase {
                0 => {
                    if self.active.is_empty() {
                        st.phase = 3;
                        return None;
                    }
                    st.phase = 1;
                }
                // Phase 1: bis zu 2 faellige Timer ausloesen.
                1 => {
                    let Some(front) = self.active.first().copied() else {
                        st.phase = 2;
                        continue;
                    };
                    if time_ticks < front.target_time {
                        st.phase = 2;
                        continue;
                    }
                    self.active.remove(0);
                    st.fired += 1;
                    if st.fired > 1 {
                        st.phase = 2;
                    }
                    if front.callback != 0 {
                        return Some((front.callback, front.timer_id, front.caller));
                    }
                }
                // Phase 2: uebrige Timer ausloesen, die >= 100 ms ueberfaellig sind.
                2 => {
                    let Some(front) = self.active.first().copied() else {
                        st.phase = 3;
                        return None;
                    };
                    if time_ticks < front.target_time.wrapping_add(100) {
                        st.phase = 3;
                        return None;
                    }
                    self.active.remove(0);
                    st.fired += 1;
                    if front.callback != 0 {
                        return Some((front.callback, front.timer_id, front.caller));
                    }
                }
                _ => return None,
            }
        }
    }

    /// Entspricht `pb_timer_kill`.
    pub fn kill(&mut self, timer_id: i32) -> i32 {
        if let Some(idx) = self.active.iter().position(|e| e.timer_id == timer_id) {
            self.active.remove(idx);
            timer_id
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::parse;

    const TIMER_VEC: &str = include_str!("../../../tests/vectors/timer.vec");

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn timer_matches_all_5000_c_steps() {
        let lines = parse("timer.vec", TIMER_VEC).unwrap();
        assert_eq!(lines.len(), 5000);
        let mut q = TimerQueue::new(DEFAULT_TIMER_POOL);
        let mut last_ids = [0i32; 128];
        let mut last_id_count = 0usize;
        let mut pool_full_hits = 0usize;

        let record_id = |id: i32, buf: &mut [i32; 128], cnt: &mut usize| {
            if id > 0 {
                buf[*cnt % 128] = id;
                *cnt += 1;
            }
        };

        for rec in &lines {
            let op = rec.bits32("op")[0];
            let ticks = rec.bits32("ticks")[0] as i32;
            let sec = rec.f32("sec");
            let caller = rec.bits32("caller")[0];
            let cb = rec.bits32("cb")[0];
            let kid = rec.bits32("kid")[0] as i32;
            let want_ret = rec.bits32("ret")[0] as i32;
            let want_active = rec.bits32("active")[0] as usize;
            let want_ncb = rec.bits32("ncb")[0] as usize;

            let mut fired_log: Vec<u32> = Vec::new();
            let got_ret = match op {
                1 => {
                    let id = q.set(ticks, sec, caller, cb);
                    if id == 0 {
                        pool_full_hits += 1;
                    }
                    record_id(id, &mut last_ids, &mut last_id_count);
                    id
                }
                2 => q.kill(kid),
                3 => q.check(ticks, |queue, cb_id, timer_id, caller_id| {
                    fired_log.push(timer_id as u32);
                    fired_log.push(cb_id);
                    fired_log.push(caller_id);
                    if cb_id == 90 && last_id_count > 0 {
                        let target = last_ids[(last_id_count - 1) % 128];
                        queue.kill(target);
                    } else if cb_id == 91 {
                        let nid = queue.set(ticks, 0.05, 0xF000 + timer_id as u32, 1);
                        record_id(nid, &mut last_ids, &mut last_id_count);
                    }
                }),
                other => panic!("unbekannte Timer-Operation: {other}"),
            };

            assert_eq!(got_ret, want_ret, "{}:{} ret", rec.source, rec.line);
            assert_eq!(q.active_count(), want_active, "{}:{} active", rec.source, rec.line);
            assert_eq!(fired_log.len() / 3, want_ncb, "{}:{} ncb", rec.source, rec.line);
            if want_ncb > 0 {
                assert_eq!(fired_log.as_slice(), rec.bits32("cbs").as_slice(), "{}:{} cbs", rec.source, rec.line);
            }
        }
        assert!(pool_full_hits >= 6, "Pool-Grenze muss getestet worden sein");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn timer_id_wraps_to_one_instead_of_zero() {
        let mut q = TimerQueue::new(4);
        q.set_count = i32::MAX;
        assert_eq!(q.set(0, 1.0, 0, 1), i32::MAX);
        assert_eq!(q.set(0, 1.0, 0, 1), 1);
    }
}
