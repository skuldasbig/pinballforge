//! Kollisions-, Feld- und Timer-Dispatch des Tisches (Schritt G5; Gegenstück zu `eng_comp_collision`,
//! `eng_comp_field_effect`, `eng_edge_*` und `eng_invoke_timer_cb` in `pb_engine.c`).
//!
//! Die Bauteil-Funktionen aus Phase F liefern Ton-IDs und Regel-Codes zurück; hier werden sie in der
//! Reihenfolge des Originals abgespielt/aufgerufen (Ton, dann Regel-Code, bei der Fahnendrehung `63`, Ton, `62`).

use crate::components::base::ComponentId;
use crate::components::demo::DemoCb;
use crate::math::{NO_HIT_DIST, Ray, Vec2, Vec3};
use crate::physics::edges::{Edge, EdgeId};
use crate::table::{Comp, Table};
use crate::table_dispatch::{TableHooks, cb};

/// Zwei verschiedene Bauteile gleichzeitig veränderbar ausleihen.
fn two_mut(v: &mut [Comp], a: usize, b: usize) -> (&mut Comp, &mut Comp) {
    assert_ne!(a, b, "Bauteil und Ball sind verschieden");
    if a < b {
        let (l, r) = v.split_at_mut(b);
        (&mut l[a], &mut r[0])
    } else {
        let (l, r) = v.split_at_mut(a);
        (&mut r[0], &mut l[b])
    }
}

impl Table {
    /// `ops->control_handler(code, comp)` des Originals.
    fn ctrl(&mut self, hooks: &mut dyn TableHooks, code: Option<i32>, id: ComponentId) {
        if let Some(c) = code {
            hooks.control_handler(self, c, id);
        }
    }

    fn sound_opt(&mut self, hooks: &mut dyn TableHooks, sound: Option<i32>) {
        if let Some(s) = sound {
            self.play_sound(hooks, s);
        }
    }

    // ------------------------------------------------------------------ Kollision

    /// `eng_comp_collision`: das Bauteil `id` reagiert auf den Treffer von `ball_id` (`np` = Auftreffpunkt, `dir` =
    /// Normale, `coef` = Abstand, `edge` = getroffene Kante).
    #[allow(clippy::too_many_arguments)]
    pub fn comp_collision(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, ball_id: ComponentId, np: Vec3, dir: Vec3, coef: f32, edge: EdgeId) {
        let tilt = self.tilt_lock_flag;
        let ticks = self.time_ticks;
        let (xo, yo) = (self.x_offset, self.y_offset);
        let mut ctrl_before: Option<i32> = None;
        let mut sound: Option<i32> = None;
        let mut ctrl: Option<i32> = None;
        let mut demo_wall: Option<(i32, f32)> = None;
        let mut drain_hit = false;
        {
            let (c, bcmp) = two_mut(&mut self.comps, id.0, ball_id.0);
            let Comp::Ball(bc) = bcmp else { return };
            let ball = &mut bc.ball;
            match c {
                Comp::Wall(w) => {
                    (sound, ctrl) = w.collision(
                        tilt,
                        &mut self.timers,
                        &mut self.renderer,
                        ticks,
                        id,
                        cb::WALL_EXPIRED,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        np,
                        dir,
                    );
                }
                Comp::Oneway(o) => {
                    let (passed, s, k) = o.collision(
                        tilt,
                        edge,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        &mut ball.acceleration,
                        np,
                        dir,
                        coef,
                    );
                    if passed {
                        ball.not_again(edge);
                    }
                    sound = s;
                    ctrl = k;
                }
                Comp::Bumper(b) => {
                    (sound, ctrl) = b.collision(
                        tilt,
                        &mut self.timers,
                        &mut self.renderer,
                        xo,
                        yo,
                        ticks,
                        id,
                        cb::BUMPER_EXPIRED,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        np,
                        dir,
                    );
                }
                Comp::FlagSpinner(f) => {
                    ball.not_again(edge);
                    let (c63, s, c62) = f.collision(
                        tilt,
                        edge,
                        &mut self.timers,
                        &mut self.renderer,
                        xo,
                        yo,
                        ticks,
                        id,
                        cb::FLAGSPINNER_SPIN,
                        &mut ball.position,
                        &mut ball.acceleration,
                        ball.speed,
                        np,
                        coef,
                    );
                    ctrl_before = c63.then_some(63);
                    sound = s;
                    ctrl = c62.then_some(62);
                }
                Comp::PopupTarget(p) => {
                    (sound, ctrl) = p.collision(
                        tilt,
                        &mut self.timers,
                        &mut self.renderer,
                        ticks,
                        id,
                        cb::POPUPTARGET_EXPIRED,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        np,
                        dir,
                    );
                }
                Comp::SoloTarget(s) => {
                    (sound, ctrl) = s.collision(
                        tilt,
                        &mut self.timers,
                        &mut self.renderer,
                        xo,
                        yo,
                        ticks,
                        id,
                        cb::SOLOTARGET_EXPIRED,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        np,
                        dir,
                    );
                }
                Comp::Rollover(r) => {
                    ball.not_again(edge);
                    (sound, ctrl) = r.collision(
                        tilt,
                        &mut self.timers,
                        &mut self.renderer,
                        ticks,
                        id,
                        cb::ROLLOVER_EXPIRED,
                        &mut ball.position,
                        &mut ball.acceleration,
                        np,
                        coef,
                    );
                }
                Comp::LightRollover(r) => {
                    ball.not_again(edge);
                    (sound, ctrl) = r.collision(
                        tilt,
                        &mut self.timers,
                        &mut self.renderer,
                        ticks,
                        id,
                        cb::ROLLOVER_EXPIRED,
                        cb::LIGHTROLLOVER_DELAY,
                        &mut ball.position,
                        &mut ball.acceleration,
                        np,
                        coef,
                    );
                }
                Comp::Tripwire(t) => {
                    ball.not_again(edge);
                    (sound, ctrl) = t.collision(tilt, &mut ball.position, &mut ball.acceleration, np, coef);
                }
                Comp::Kickback(k) => {
                    sound = k.collision(
                        tilt,
                        &mut self.timers,
                        ticks,
                        id,
                        cb::KICKBACK_EXPIRED,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        np,
                        dir,
                    );
                }
                Comp::Kickout(k) => {
                    (sound, ctrl) = k.collision(
                        tilt,
                        &mut self.timers,
                        ticks,
                        id,
                        cb::KICKOUT_EXPIRED,
                        ball_id.0,
                        &mut ball.collision_flag,
                        &mut ball.position,
                    );
                    if ball.collision_flag {
                        ball.collision_owner = Some(id);
                    }
                }
                Comp::Hole(h) => {
                    (sound, ctrl) = h.collision(
                        tilt,
                        &mut self.timers,
                        ticks,
                        id,
                        cb::HOLE_EXPIRED,
                        &mut ball.collision_flag,
                        &mut ball.position,
                        &mut ball.direction,
                    );
                    if ball.collision_flag {
                        ball.collision_owner = Some(id);
                    }
                }
                Comp::Ramp(r) => {
                    ball.not_again(edge);
                    (sound, ctrl) = r.collision(
                        tilt,
                        edge,
                        &mut ball.position,
                        &mut ball.acceleration,
                        ball.offset,
                        &mut ball.collision_mask,
                        &mut ball.field_flag,
                        &mut ball.ramp_normal,
                        &mut ball.ramp_field_force,
                        np,
                        coef,
                    );
                }
                Comp::Demo(d) => {
                    ball.not_again(edge);
                    ball.acceleration = (f64::from(ball.acceleration) - f64::from(coef)) as f32;
                    ball.position.x = np.x;
                    ball.position.y = np.y;
                    demo_wall = d.wall_id_for_edge(edge).map(|w| (w, ball.inv_radius));
                }
                Comp::Sink(s) => {
                    let (captured, snd, k) = s.collision(
                        tilt,
                        &mut ball.active_flag,
                        ball.render_sprite,
                        &mut self.renderer,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        np,
                        dir,
                    );
                    if captured {
                        bc.base.active_flag = ball.active_flag;
                    }
                    sound = snd;
                    ctrl = k;
                }
                Comp::Drain(_) => drain_hit = true,
                Comp::Plunger(p) => {
                    p.collision(
                        tilt,
                        &mut self.rng,
                        &mut self.timers,
                        ticks,
                        id,
                        cb::PLUNGER_RELEASED,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        np,
                        dir,
                    );
                }
                Comp::Flipper(_) => {}
                other => {
                    // `pb_collision_component_collision`: Tor, Blocker, Tischebene, ...
                    if let Some(coll) = other.coll() {
                        sound = coll.collision(tilt, &mut ball.position, &mut ball.direction, &mut ball.speed, np, dir);
                    }
                }
            }
        }
        if drain_hit {
            self.comp_message(hooks, ball_id, 1024, 0.0);
            let Comp::Drain(d) = &mut self.comps[id.0] else { return };
            ctrl = Some(d.collision(&mut self.timers, &mut self.ball_in_sink, ticks, id, cb::DRAIN_CALLBACK));
        }
        self.ctrl(hooks, ctrl_before, id);
        self.sound_opt(hooks, sound);
        self.ctrl(hooks, ctrl, id);
        if let Some((wall, inv_radius)) = demo_wall {
            self.demo_wall_action(hooks, id, wall, inv_radius);
        }
    }

    /// Ruft die Kante `edge` auf (`eng_edge_collision`): Kreis und Linie melden dem Bauteil den Treffer, die
    /// Flipperkante prallt selbst ab.
    pub fn edge_collision(&mut self, hooks: &mut dyn TableHooks, edge: EdgeId, ball_id: ComponentId, dist: f32) {
        let (ball_pos, ball_dir) = match &self.comps[ball_id.0] {
            Comp::Ball(b) => (b.ball.position, b.ball.direction),
            _ => return,
        };
        match self.edges[edge.0] {
            Edge::Circle(c) => {
                let (pos, normal) = c.edge_collision(ball_pos, ball_dir, dist);
                self.comp_collision(hooks, ComponentId(c.base.wall_obj), ball_id, pos, normal, dist, edge);
            }
            Edge::Line(l) => {
                let (pos, normal) = l.edge_collision();
                self.comp_collision(hooks, ComponentId(l.base.wall_obj), ball_id, pos, normal, dist, edge);
            }
            Edge::Flipper(seg) => {
                let (c, bcmp) = two_mut(&mut self.comps, seg.wall_obj, ball_id.0);
                let (Comp::Flipper(f), Comp::Ball(b)) = (c, bcmp) else { return };
                f.flipper.edge.edge_collision(&mut b.ball.position, &mut b.ball.direction, &mut b.ball.speed);
            }
        }
    }

    /// Die `active`-Flags der Kanten folgen im Original dem `ActiveFlag` ihres Bauteils (Zeiger); bei
    /// `TRollover`/`TLightRollover` zeigen die `603`-Kanten stattdessen auf `RolloverFlag`.
    fn sync_edge_active(&mut self) {
        for e in &mut self.edges {
            let owner = e.base().wall_obj;
            if let Some(c) = self.comps.get(owner) {
                e.base_mut().active = c.base().active_flag;
            }
        }
        for c in &self.comps {
            let r = match c {
                Comp::Rollover(r) => r,
                Comp::LightRollover(r) => &r.base,
                _ => continue,
            };
            for &eid in &r.rollover_edges {
                self.edges[eid.0].base_mut().active = r.rollover_flag;
            }
        }
    }

    /// `eng_pb_edge_find_col_dist`: nächste Kollision entlang `ray` für den Ball `ball_id`.
    pub fn edge_find_collision_distance(&mut self, ray: &Ray, ball_id: ComponentId) -> (f32, Option<EdgeId>) {
        self.sync_edge_active();
        let (count, list) = match &self.comps[ball_id.0] {
            Comp::Ball(b) => (b.ball.edge_collision_count, b.ball.edge_collision_list),
            _ => (0, [EdgeId(0); 5]),
        };
        let comps = &mut self.comps;
        self.edge_mgr.find_collision_distance(ray, &mut self.edges, count, &list, |edge, r| match edge {
            Edge::Flipper(seg) => match comps.get_mut(seg.wall_obj) {
                Some(Comp::Flipper(f)) => f64::from(f.flipper.edge.find_collision_distance(r)),
                _ => f64::from(NO_HIT_DIST),
            },
            other => other.find_collision_distance(r),
        })
    }

    // ------------------------------------------------------------------ Felder

    /// `eng_comp_field_effect`: Feld des Bauteils `id` auf den Ball; `Some(delta)`, wenn das Bauteil eine Kraft liefert.
    pub fn comp_field_effect(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, ball_id: ComponentId) -> Option<Vec3> {
        let gravity = self.gravity;
        let mut sound: Option<i32> = None;
        let mut ctrl: Option<i32> = None;
        let out: Option<Vec3>;
        {
            if id == ball_id {
                return None;
            }
            let (c, bcmp) = two_mut(&mut self.comps, id.0, ball_id.0);
            let Comp::Ball(bc) = bcmp else { return None };
            let ball = &mut bc.ball;
            match c {
                Comp::Kickout(k) => out = k.field_effect(ball.position, ball.direction, ball.speed).map(|d| Vec3 { x: d.x, y: d.y, z: 0.0 }),
                Comp::Hole(h) => {
                    let (d, s, c58) = h.field_effect(
                        gravity,
                        ball.radius,
                        &mut ball.position,
                        &mut ball.direction,
                        &mut ball.speed,
                        &mut ball.field_flag,
                        &mut ball.collision_flag,
                    );
                    sound = s;
                    ctrl = c58.then_some(58);
                    out = d.map(|d| Vec3 { x: d.x, y: d.y, z: 0.0 });
                }
                Comp::Ramp(r) => {
                    let d: Vec2 = r.field_effect(ball.ramp_field_force, ball.direction, ball.speed);
                    out = Some(Vec3 { x: d.x, y: d.y, z: 0.0 });
                }
                Comp::TableLayer(t) => {
                    out = Some(t.layer.field_effect(ball.direction, ball.speed, &mut self.rng));
                }
                _ => out = None,
            }
        }
        self.sound_opt(hooks, sound);
        self.ctrl(hooks, ctrl, id);
        out
    }

    /// `eng_pb_edge_field_effects`: Summe aller Felder, in denen der Ball gerade liegt.
    pub fn edge_field_effects(&mut self, hooks: &mut dyn TableHooks, ball_id: ComponentId) -> Vec3 {
        let (pos, flag) = match &self.comps[ball_id.0] {
            Comp::Ball(b) => (b.ball.position, b.ball.field_flag),
            _ => return Vec3::default(),
        };
        let bx = self.edge_mgr.box_x(pos.x);
        let by = self.edge_mgr.box_y(pos.y);
        let ids: Vec<usize> = self.edge_mgr.cell(bx, by).fields.as_slice().iter().rev().map(|f| f.0).collect();
        let mut out = Vec3::default();
        for fid in ids {
            let fe = self.fields[fid];
            // `ActiveFlag` ist im Original ein Zeiger auf das Flag des Bauteils.
            let active = self.comps.get(fe.field_obj).is_some_and(|c| c.base().active_flag);
            if active
                && (fe.mask & (flag as u32)) != 0
                && let Some(delta) = self.comp_field_effect(hooks, ComponentId(fe.field_obj), ball_id)
            {
                out.x += delta.x;
                out.y += delta.y;
                out.z += delta.z;
            }
        }
        out
    }

    // ------------------------------------------------------------------ Demo

    fn demo_cb(c: DemoCb) -> u32 {
        match c {
            DemoCb::PlungerRelease => cb::DEMO_PLUNGER_RELEASE,
            DemoCb::UnFlipRight => cb::DEMO_UNFLIP_RIGHT,
            DemoCb::UnFlipLeft => cb::DEMO_UNFLIP_LEFT,
            DemoCb::FlipRight => cb::DEMO_FLIP_RIGHT,
            DemoCb::FlipLeft => cb::DEMO_FLIP_LEFT,
            DemoCb::NewGameRestart => cb::DEMO_NEW_GAME_RESTART,
        }
    }

    /// `pb_tdemo_flip_left` / `pb_tdemo_flip_right`: Flipper-Taste der Demo. Die Tischnachricht steht mitten in der
    /// Funktion (davor Timer toeten, danach Zufallszahl und Timer): ihre Wirkung auf Zufall und Timer gehoert dazwischen.
    fn demo_flip(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, left: bool) {
        use crate::components::demo::{MSG_LEFT_FLIPPER_DOWN, MSG_RIGHT_FLIPPER_DOWN, jittered_delay};
        let Some(Comp::Demo(d)) = self.comps.get_mut(id.0) else { return };
        let (flag, timer) = if left { (d.flip_left_flag, d.flip_left_timer) } else { (d.flip_right_flag, d.flip_right_timer) };
        if flag {
            return;
        }
        if timer != 0 {
            self.timers.kill(timer);
            if left {
                d.flip_left_timer = 0;
            } else {
                d.flip_right_timer = 0;
            }
        }
        let next = self.time_next;
        self.message(hooks, if left { MSG_LEFT_FLIPPER_DOWN } else { MSG_RIGHT_FLIPPER_DOWN }, next);
        let ticks = self.time_ticks;
        let Some(Comp::Demo(d)) = self.comps.get_mut(id.0) else { return };
        if left {
            d.flip_left_flag = true;
        } else {
            d.flip_right_flag = true;
        }
        let hold = jittered_delay(&mut self.rng, d.unflip_timer_time, d.unflip_timer_random);
        let which = if left { DemoCb::UnFlipLeft } else { DemoCb::UnFlipRight };
        let _ = self.timers.set(ticks, hold, id.0 as u32, Self::demo_cb(which));
    }

    /// Wirkung der fuenf Ausloese-Waende der Demo (`pb_tdemo_collision`, hinter dem Ball-Teil).
    fn demo_wall_action(&mut self, hooks: &mut dyn TableHooks, id: ComponentId, wall: i32, ball_inv_radius: f32) {
        use crate::components::demo::{
            DEMO_WALL_LEFT_FLIP, DEMO_WALL_LEFT_ZONE, DEMO_WALL_PLUNGER, DEMO_WALL_RIGHT_FLIP, DEMO_WALL_RIGHT_ZONE, MSG_PLUNGER_PULL,
            PB_RAND_SCALE, jittered_delay,
        };
        let ticks = self.time_ticks;
        match wall {
            DEMO_WALL_LEFT_ZONE | DEMO_WALL_RIGHT_ZONE => {
                let left = wall == DEMO_WALL_LEFT_ZONE;
                let Some(Comp::Demo(d)) = self.comps.get_mut(id.0) else { return };
                let (timer, flag) = if left { (d.flip_left_timer, d.flip_left_flag) } else { (d.flip_right_timer, d.flip_right_flag) };
                if timer == 0 && !flag {
                    let delay = jittered_delay(&mut self.rng, d.flip_timer_time, d.flip_timer_random);
                    let which = if left { DemoCb::FlipLeft } else { DemoCb::FlipRight };
                    let new_id = self.timers.set(ticks, delay, id.0 as u32, Self::demo_cb(which));
                    if left {
                        d.flip_left_timer = new_id;
                    } else {
                        d.flip_right_timer = new_id;
                    }
                }
            }
            DEMO_WALL_LEFT_FLIP => self.demo_flip(hooks, id, true),
            DEMO_WALL_RIGHT_FLIP => self.demo_flip(hooks, id, false),
            DEMO_WALL_PLUNGER => {
                let Some(Comp::Demo(d)) = self.comps.get(id.0) else { return };
                if d.plunger_timer != 0 {
                    return;
                }
                self.message(hooks, MSG_PLUNGER_PULL, ball_inv_radius);
                let r = self.rng.next_i32();
                let delay = (f64::from(r) * PB_RAND_SCALE + 2.0) as f32;
                let new_id = self.timers.set(ticks, delay, id.0 as u32, Self::demo_cb(DemoCb::PlungerRelease));
                if let Some(Comp::Demo(d)) = self.comps.get_mut(id.0) {
                    d.plunger_timer = new_id;
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ Timer

    /// `pb_timer_check` des Tisches: löst alle fälligen Timer über [`Table::invoke_timer`] aus.
    pub fn timer_check(&mut self, hooks: &mut dyn TableHooks) -> i32 {
        let mut st = crate::timer::CheckState::default();
        while let Some((callback, timer_id, caller)) = self.timers.check_step(self.time_ticks, &mut st) {
            self.invoke_timer(hooks, callback, timer_id, caller);
        }
        st.fired
    }

    /// `eng_invoke_timer_cb`: ruft den Timer-Callback `callback` des Bauteils `caller` (oder des Tisches).
    pub fn invoke_timer(&mut self, hooks: &mut dyn TableHooks, callback: u32, timer_id: i32, caller: u32) {
        let id = ComponentId(caller as usize);
        let ticks = self.time_ticks;
        let (xo, yo) = (self.x_offset, self.y_offset);
        let tilt = self.tilt_lock_flag;
        let time_next = self.time_next;
        let callback = cb::normalize(callback);
        match callback {
            cb::DEMO_PLUNGER_RELEASE | cb::DEMO_UNFLIP_RIGHT | cb::DEMO_UNFLIP_LEFT | cb::DEMO_NEW_GAME_RESTART => {
                let mut sends: Vec<(i32, f32)> = Vec::new();
                if callback == cb::DEMO_NEW_GAME_RESTART {
                    if !matches!(self.comps.get(id.0), Some(Comp::Demo(_))) {
                        return;
                    }
                    // `demo.c:261`: erst `pb_replay_level(1)`, dann die Tischnachricht mit der (neuen) Spielerzahl.
                    hooks.replay_level(self, true);
                }
                let pc = self.player_count;
                let Some(Comp::Demo(d)) = self.comps.get_mut(id.0) else { return };
                match callback {
                    cb::DEMO_PLUNGER_RELEASE => d.plunger_release(time_next, |c, v| sends.push((c, v))),
                    cb::DEMO_UNFLIP_RIGHT => d.unflip_right(time_next, |c, v| sends.push((c, v))),
                    cb::DEMO_UNFLIP_LEFT => d.unflip_left(time_next, |c, v| sends.push((c, v))),
                    _ => d.new_game_restart_timer(pc, |c, v| sends.push((c, v))),
                }
                for (c, v) in sends {
                    self.message(hooks, c, v);
                }
            }
            cb::DEMO_FLIP_RIGHT => self.demo_flip(hooks, id, false),
            cb::DEMO_FLIP_LEFT => self.demo_flip(hooks, id, true),
            cb::FLASHER => {
                if let Some(Comp::Light(l)) = self.comps.get_mut(id.0) {
                    l.flasher.callback(&mut self.timers, &mut self.renderer, ticks, id, cb::FLASHER);
                }
            }
            cb::LIGHT_EXPIRED => {
                let ctrl = match self.comps.get_mut(id.0) {
                    Some(Comp::Light(l)) => l.timer_expired(&mut self.timers, &mut self.renderer, ticks, id, cb::FLASHER, cb::LIGHT_EXPIRED),
                    _ => None,
                };
                self.ctrl(hooks, ctrl, id);
            }
            cb::LIGHTGROUP_EXPIRED => {
                let msg = match self.comps.get_mut(id.0) {
                    Some(Comp::LightGroup(g)) => Some(g.take_timer_expired()),
                    _ => None,
                };
                if let Some((code, speed)) = msg {
                    self.comp_message(hooks, id, code, speed);
                }
            }
            cb::LIGHTGROUP_NOTIFY => {
                let ctrl = match self.comps.get_mut(id.0) {
                    Some(Comp::LightGroup(g)) => Some(g.notify_timer_expired()),
                    _ => None,
                };
                self.ctrl(hooks, ctrl, id);
            }
            cb::LIGHTBARGRAPH_EXPIRED => {
                let r = match self.comps.get_mut(id.0) {
                    Some(Comp::LightBargraph(b)) => Some(b.timer_expired()),
                    _ => None,
                };
                if let Some((code, value, ctrl)) = r {
                    self.comp_message(hooks, id, code, value);
                    self.ctrl(hooks, Some(ctrl), id);
                }
            }
            cb::UN_NUDGE_LEFT | cb::UN_NUDGE_RIGHT | cb::UN_NUDGE_UP => hooks.game_timer(self, callback),
            cb::TABLE_LIGHTSHOW_TIMEOUT | cb::TABLE_ENDGAME_TIMEOUT | cb::TABLE_REPLAY_TIMER | cb::TABLE_TILT_TIMEOUT => {
                self.invoke_table_timer(hooks, callback);
            }
            cb::TEXTBOX_EXPIRED => {
                let r = &mut self.renderer;
                let bg = r.bg_bitmap.map(|b| &r.bitmaps[b.0]);
                let has_bg = bg.is_some();
                let mut removed = false;
                if let Some(Comp::TextBox(tb)) = self.comps.get_mut(id.0) {
                    removed = tb.text_box.timer_expired(&mut r.vscreen, bg, self.msg_font.as_ref(), has_bg, &mut self.timers, ticks);
                }
                if removed {
                    self.ctrl(hooks, Some(60), id);
                }
            }
            cb::TTIMER_EXPIRED => {
                let ctrl = match self.comps.get_mut(id.0) {
                    Some(Comp::Timer(t)) => Some(t.timer_expired()),
                    _ => None,
                };
                self.ctrl(hooks, ctrl, id);
            }
            cb::COMPONENTGROUP_NOTIFY => {
                let ctrl = match self.comps.get_mut(id.0) {
                    Some(Comp::ComponentGroup(g)) => Some(g.notify_timer_expired()),
                    _ => None,
                };
                self.ctrl(hooks, ctrl, id);
            }
            cb::WALL_EXPIRED => {
                if let Some(Comp::Wall(w)) = self.comps.get_mut(id.0) {
                    w.timer_expired(&mut self.renderer);
                }
            }
            cb::BLOCKER_EXPIRED => {
                let ctrl = match self.comps.get_mut(id.0) {
                    Some(Comp::Blocker(b)) => Some(b.timer_expired()),
                    _ => None,
                };
                self.ctrl(hooks, ctrl, id);
            }
            cb::DRAIN_CALLBACK => {
                let ctrl = match self.comps.get(id.0) {
                    Some(Comp::Drain(d)) => Some(d.timer_callback()),
                    _ => None,
                };
                self.ctrl(hooks, ctrl, id);
            }
            cb::SINK_EXPIRED => {
                let Some(&ball_id) = self.ball_list.first() else { return };
                if ball_id == id {
                    return;
                }
                let (c, bcmp) = two_mut(&mut self.comps, id.0, ball_id.0);
                let (Comp::Sink(s), Comp::Ball(bc)) = (c, bcmp) else { return };
                let ball = &mut bc.ball;
                let sound = s.timer_expired(&mut self.rng, &mut ball.collision_flag, &mut ball.active_flag, &mut ball.position, &mut ball.direction, &mut ball.speed);
                bc.base.active_flag = ball.active_flag;
                self.sound_opt(hooks, sound);
            }
            cb::SOLOTARGET_EXPIRED => {
                if let Some(Comp::SoloTarget(s)) = self.comps.get_mut(id.0) {
                    s.timer_expired(&mut self.timers, &mut self.renderer, xo, yo);
                }
            }
            cb::POPUPTARGET_EXPIRED => {
                let sound = match self.comps.get_mut(id.0) {
                    Some(Comp::PopupTarget(p)) => p.timer_expired(timer_id, &mut self.renderer),
                    _ => None,
                };
                self.sound_opt(hooks, sound);
            }
            cb::FLAGSPINNER_SPIN => {
                let r = match self.comps.get_mut(id.0) {
                    Some(Comp::FlagSpinner(f)) => Some(f.spin_timer(tilt, &mut self.timers, &mut self.renderer, xo, yo, ticks, id, cb::FLAGSPINNER_SPIN)),
                    _ => None,
                };
                if let Some((c63, sound, c62)) = r {
                    self.ctrl(hooks, c63.then_some(63), id);
                    self.sound_opt(hooks, sound);
                    self.ctrl(hooks, c62.then_some(62), id);
                }
            }
            cb::ROLLOVER_EXPIRED => match self.comps.get_mut(id.0) {
                Some(Comp::Rollover(r)) => r.timer_expired(),
                Some(Comp::LightRollover(r)) => r.base.timer_expired(),
                _ => {}
            },
            cb::LIGHTROLLOVER_DELAY => {
                if let Some(Comp::LightRollover(r)) = self.comps.get_mut(id.0) {
                    r.delay_expired(&mut self.renderer);
                }
            }
            cb::BUMPER_EXPIRED => {
                if let Some(Comp::Bumper(b)) = self.comps.get_mut(id.0) {
                    b.timer_expired(&mut self.renderer, xo, yo);
                }
            }
            cb::KICKBACK_EXPIRED => {
                let r = match self.comps.get_mut(id.0) {
                    Some(Comp::Kickback(k)) => Some(k.timer_expired(&mut self.timers, &mut self.renderer, xo, yo, ticks, id, cb::KICKBACK_EXPIRED)),
                    _ => None,
                };
                if let Some((sound, ctrl)) = r {
                    self.sound_opt(hooks, sound);
                    self.ctrl(hooks, ctrl, id);
                }
            }
            cb::HOLE_EXPIRED => {
                if let Some(Comp::Hole(h)) = self.comps.get_mut(id.0) {
                    h.timer_expired();
                }
            }
            cb::KICKOUT_RESET_EXPIRED => {
                if let Some(Comp::Kickout(k)) = self.comps.get_mut(id.0) {
                    k.reset_timer_expired();
                }
            }
            cb::KICKOUT_EXPIRED => {
                let captured = match self.comps.get(id.0) {
                    Some(Comp::Kickout(k)) => k.captured_ball,
                    _ => return,
                };
                let sound = match captured {
                    Some(b) if b != id.0 => {
                        let (c, bcmp) = two_mut(&mut self.comps, id.0, b);
                        let (Comp::Kickout(k), Comp::Ball(bc)) = (c, bcmp) else { return };
                        let ball = &mut bc.ball;
                        k.timer_expired(
                            &mut self.rng,
                            &mut self.timers,
                            ticks,
                            id,
                            cb::KICKOUT_RESET_EXPIRED,
                            &mut ball.collision_flag,
                            &mut ball.position.z,
                            &mut ball.direction,
                            &mut ball.speed,
                        )
                    }
                    _ => {
                        let Some(Comp::Kickout(k)) = self.comps.get_mut(id.0) else { return };
                        let (mut flag, mut z, mut dir, mut speed) = (false, 0.0f32, Vec3::default(), 0.0f32);
                        k.timer_expired(&mut self.rng, &mut self.timers, ticks, id, cb::KICKOUT_RESET_EXPIRED, &mut flag, &mut z, &mut dir, &mut speed)
                    }
                };
                self.sound_opt(hooks, sound);
            }
            cb::PLUNGER_BALL_FEED => {
                let code = match self.comps.get_mut(id.0) {
                    Some(Comp::Plunger(p)) => Some(p.ball_feed_timer_expired()),
                    _ => None,
                };
                if let Some(code) = code {
                    self.comp_message(hooks, id, code, 0.0);
                }
            }
            cb::PLUNGER_RELEASED => {
                if let Some(Comp::Plunger(p)) = self.comps.get_mut(id.0) {
                    p.released_timer_expired();
                }
            }
            cb::PLUNGER_PULLBACK => {
                if let Some(Comp::Plunger(p)) = self.comps.get_mut(id.0) {
                    p.pullback_timer_expired(&mut self.timers, &mut self.renderer, xo, yo, ticks, id, cb::PLUNGER_PULLBACK);
                }
            }
            cb::FLIPPER_EXPIRED => self.flipper_timer_expired(id),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ Anzeige

    /// `eng_ball_repaint`: den Ball neu zeichnen.
    pub fn ball_repaint(&mut self, ball_id: ComponentId) {
        let (mat, d, cx, cy) = (self.proj_mat, self.proj_d, self.proj_cx, self.proj_cy);
        if let Some(Comp::Ball(b)) = self.comps.get_mut(ball_id.0) {
            b.ball.repaint(&mat, d, cx, cy, &mut self.renderer);
        }
    }

    /// `eng_score_update(table->CurScoreStruct)`: die Anzeige des laufenden Spielers neu zeichnen.
    pub fn score_update_current(&mut self) {
        let Some(idx) = self.cur_score_struct else { return };
        let r = &mut self.renderer;
        let bg = r.bg_bitmap.map(|b| &r.bitmaps[b.0]);
        let has_bg = bg.is_some();
        if let Some(rect) = self.scores[idx].update(&mut r.vscreen, bg, has_bg) {
            self.pending_blits.push(rect);
        }
    }
}
