//! Basis-Komponenten (`TPinballComponent`, `TCollisionComponent`, `install_wall`).
//!
//! 1:1-Port von `component_base.c` (Schritt F1), vollständig ohne `unsafe`.
//! Architektur: flache Arena (`ComponentId(usize)`) statt Rohzeiger.

use crate::gfx::render::{BitmapId, SpriteId, ZMapId};
use crate::math::{Vec3, cross};
use crate::physics::edges::{CircleEdge, Edge, EdgeId, EdgeManager, LineEdge};
use crate::physics::helpers::basic_collision;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComponentId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ControlHandlerId(pub usize);

/// `TPinballComponent` (`component_base.c:19-170`).
#[derive(Debug, Clone, Default)]
pub struct ComponentBase {
    pub group_index: Option<usize>,
    pub active_flag: bool,
    pub unused_base_flag: bool,
    pub name: Option<String>,
    pub message_field: i32,
    pub bitmaps: Vec<BitmapId>,
    pub zmaps: Vec<ZMapId>,
    pub render_sprite: Option<SpriteId>,
    pub control_handler_id: Option<ControlHandlerId>,
}

impl ComponentBase {
    /// `0x01017C6D`: `pb_pinball_component_ctor` (ohne Asset-Bindung).
    pub fn new(group_index: Option<usize>, name: Option<String>) -> Self {
        Self {
            group_index,
            active_flag: false,
            unused_base_flag: false,
            name,
            message_field: 0,
            bitmaps: Vec::new(),
            zmaps: Vec::new(),
            render_sprite: None,
            control_handler_id: None,
        }
    }

    /// `0x010159A9`: `pb_pinball_component_message`
    pub fn message(&mut self, code: i32, _value: f32) -> i32 {
        self.message_field = code;
        if code == 1024 {
            self.message_field = 0;
        }
        0
    }

    /// `0x010159CA`: `pb_pinball_component_get_scoring`
    pub fn get_scoring(&self, _index: usize) -> i32 {
        0
    }

    /// `0x010159D4`: `pb_pinball_component_put_scoring`
    pub fn put_scoring(&mut self, _index: usize, _value: i32) {}
}

/// `TCollisionComponent` (`component_base.c:278-417`).
#[derive(Debug, Clone, Default)]
pub struct CollisionBase {
    pub base: ComponentBase,
    pub edge_list: Vec<EdgeId>,
    pub threshold: f32,
    pub elasticity: f32,
    pub smoothness: f32,
    pub boost: f32,
    pub hard_hit_sound_id: i32,
    pub soft_hit_sound_id: i32,
}

impl CollisionBase {
    // 1:1-Felder von TCollisionComponent aus C.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        group_index: Option<usize>,
        name: Option<String>,
        threshold: f32,
        elasticity: f32,
        smoothness: f32,
        boost: f32,
        hard_hit_sound_id: i32,
        soft_hit_sound_id: i32,
    ) -> Self {
        let mut base = ComponentBase::new(group_index, name);
        base.active_flag = true;
        if base.name.is_some() {
            base.unused_base_flag = true;
        }
        Self {
            base,
            edge_list: Vec::new(),
            threshold,
            elasticity,
            smoothness,
            boost,
            hard_hit_sound_id,
            soft_hit_sound_id,
        }
    }

    /// `0x01017E85`: `pb_collision_component_collision` — gibt optionale Sound-ID zurück.
    pub fn collision(
        &self,
        tilt_lock: bool,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        next_pos: Vec3,
        normal: Vec3,
    ) -> Option<i32> {
        if tilt_lock {
            basic_collision(
                ball_pos,
                ball_dir,
                ball_speed,
                next_pos,
                normal,
                self.elasticity,
                self.smoothness,
                1_000_000_000.0,
                0.0,
            );
            return None;
        }
        let speed = basic_collision(
            ball_pos,
            ball_dir,
            ball_speed,
            next_pos,
            normal,
            self.elasticity,
            self.smoothness,
            self.threshold,
            self.boost,
        );
        let sound_id = if speed > self.threshold {
            self.hard_hit_sound_id
        } else if f64::from(speed) > 0.2 {
            self.soft_hit_sound_id
        } else {
            return None;
        };
        if sound_id != 0 { Some(sound_id) } else { None }
    }

    /// `0x01017F29`: `pb_collision_component_default_collision` — gibt `(hard_hit, sound_id)` zurück.
    pub fn default_collision(
        &self,
        tilt_lock: bool,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
        next_pos: Vec3,
        normal: Vec3,
    ) -> (bool, Option<i32>) {
        if tilt_lock {
            basic_collision(
                ball_pos,
                ball_dir,
                ball_speed,
                next_pos,
                normal,
                self.elasticity,
                self.smoothness,
                1_000_000_000.0,
                0.0,
            );
            return (false, None);
        }
        let speed = basic_collision(
            ball_pos,
            ball_dir,
            ball_speed,
            next_pos,
            normal,
            self.elasticity,
            self.smoothness,
            self.threshold,
            self.boost,
        );
        if speed > self.threshold {
            let sid = (self.hard_hit_sound_id != 0).then_some(self.hard_hit_sound_id);
            return (true, sid);
        }
        let sid = if f64::from(speed) > 0.2 && self.soft_hit_sound_id != 0 {
            Some(self.soft_hit_sound_id)
        } else {
            None
        };
        (false, sid)
    }
}

/// `0x010179A9`: `pb_install_wall`
/// Baut `CircleEdge`/`LineEdge` aus einem `PINBALL.DAT`-Attribut-`600`-Array (`float_arr`),
/// fügt sie in `mgr` ein und hängt ihre `EdgeId`s in exakt derselben Reihenfolge an `edge_list`.
#[allow(clippy::too_many_arguments)]
pub fn install_wall(
    float_arr: &[f32],
    wall_obj: usize,
    active: bool,
    collision_group: u32,
    offset: f32,
    edges: &mut Vec<Edge>,
    mgr: &mut EdgeManager,
    edge_list: &mut Vec<EdgeId>,
) -> Option<EdgeId> {
    if float_arr.is_empty() {
        return None;
    }
    let count = (f64::from(float_arr[0]).floor() as i32) - 1;
    let ptr = &float_arr[1..];
    let mut last_edge = None;

    if count == 0 {
        let center = Vec3 {
            x: ptr[0],
            y: ptr[1],
            z: 0.0,
        };
        let rad = (f64::from(offset) + f64::from(ptr[2])) as f32;
        let ce = CircleEdge::new(wall_obj, active, collision_group, center, rad);
        let eid = EdgeId(edges.len());
        ce.place_in_grid(mgr, eid);
        edges.push(Edge::Circle(ce));
        edge_list.push(eid);
        return Some(eid);
    }

    if count == 1 {
        let p0 = Vec3 {
            x: ptr[0],
            y: ptr[1],
            z: 0.0,
        };
        let p1 = Vec3 {
            x: ptr[2],
            y: ptr[3],
            z: 0.0,
        };
        let mut le = LineEdge::from_vec(wall_obj, active, collision_group, p0, p1);
        le.offset(offset);
        let eid = EdgeId(edges.len());
        le.place_in_grid(mgr, eid);
        edges.push(Edge::Line(le));
        edge_list.push(eid);
        return Some(eid);
    }

    if count > 1 {
        let c = count as usize;
        let mut prev_pt = Vec3 {
            x: ptr[(c - 1) * 2],
            y: ptr[(c - 1) * 2 + 1],
            z: 0.0,
        };

        for i in 0..c {
            let p = i * 2;
            let (next_x, next_y) = if i < c - 1 {
                (ptr[p + 2], ptr[p + 3])
            } else {
                (ptr[0], ptr[1])
            };
            let cur_pt = Vec3 {
                x: ptr[p],
                y: ptr[p + 1],
                z: 0.0,
            };

            if offset != 0.0 {
                let vec1 = Vec3 {
                    x: cur_pt.x - prev_pt.x,
                    y: cur_pt.y - prev_pt.y,
                    z: 0.0,
                };
                let vec2 = Vec3 {
                    x: next_x - cur_pt.x,
                    y: next_y - cur_pt.y,
                    z: 0.0,
                };
                let cr = cross(&vec1, &vec2);
                if (cr.z > 0.0 && offset > 0.0) || (cr.z < 0.0 && offset < 0.0) {
                    let rad = (f64::from(offset) * 1.001) as f32;
                    let ce = CircleEdge::new(wall_obj, active, collision_group, cur_pt, rad);
                    let eid = EdgeId(edges.len());
                    ce.place_in_grid(mgr, eid);
                    edges.push(Edge::Circle(ce));
                    edge_list.push(eid);
                }
            }

            let p0 = Vec3 {
                x: ptr[p],
                y: ptr[p + 1],
                z: 0.0,
            };
            let p1 = Vec3 {
                x: ptr[p + 2],
                y: ptr[p + 3],
                z: 0.0,
            };
            let mut le = LineEdge::from_vec(wall_obj, active, collision_group, p0, p1);
            le.offset(offset);
            let eid = EdgeId(edges.len());
            le.place_in_grid(mgr, eid);
            edges.push(Edge::Line(le));
            edge_list.push(eid);
            last_edge = Some(eid);

            prev_pt = cur_pt;
        }
    }

    last_edge
}

/// Arena-Komponententyp (wird in F2–F11 um die restlichen 29 Varianten erweitert).
#[derive(Debug, Clone)]
pub enum ComponentData {
    Empty,
    Collision,
}

#[derive(Debug, Clone)]
pub struct Component {
    pub base: ComponentBase,
    pub data: ComponentData,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::edges::EdgeManager;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn component_base_message_and_scoring() {
        let mut c = ComponentBase::new(Some(3), Some("test".to_string()));
        assert_eq!(c.message(5, 0.0), 0);
        assert_eq!(c.message_field, 5);
        assert_eq!(c.message(1024, 0.0), 0);
        assert_eq!(c.message_field, 0);
        // C: Basis-`put_scoring` ist ein No-op, `get_scoring` liefert immer 0
        c.put_scoring(2, 1500);
        assert_eq!(c.get_scoring(2), 0);
        assert_eq!(c.get_scoring(99), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn install_wall_circle_line_and_polygon_corner_circles() {
        let mut mgr = EdgeManager::new(-10.0, -10.0, 20.0, 20.0);
        let mut edges = Vec::new();
        let mut list = Vec::new();
        // Circle (count=0)
        install_wall(&[1.0, 0.0, 0.0, 1.5], 0, true, 1, 0.25, &mut edges, &mut mgr, &mut list);
        assert_eq!(list.len(), 1);
        assert!(matches!(edges[list[0].0], Edge::Circle(_)));
        // Line (count=1)
        list.clear();
        install_wall(&[2.0, -1.0, 0.0, 1.0, 0.0], 1, true, 1, 0.25, &mut edges, &mut mgr, &mut list);
        assert_eq!(list.len(), 1);
        assert!(matches!(edges[list[0].0], Edge::Line(_)));
        // Triangle CCW (count=3, corners produce circles for offset > 0)
        list.clear();
        install_wall(
            &[4.0, 0.0, 0.0, 2.0, 0.0, 1.0, 2.0, 0.0, 0.0],
            2,
            true,
            1,
            0.25,
            &mut edges,
            &mut mgr,
            &mut list,
        );
        assert_eq!(list.len(), 6);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn collision_base_tilt_lock_and_sounds() {
        let cb = CollisionBase::new(Some(1), Some("w".into()), 5.0, 0.5, 0.9, 10.0, 42, 7);
        let mut pos = Vec3::default();
        let mut dir = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut spd = 12.0;
        assert_eq!(
            cb.collision(true, &mut pos, &mut dir, &mut spd, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 }),
            None
        );
        let mut dir2 = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut spd2 = 12.0;
        assert_eq!(
            cb.collision(false, &mut pos, &mut dir2, &mut spd2, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 }),
            Some(42)
        );
        let mut dir3 = Vec3 { x: 0.0, y: -1.0, z: 0.0 };
        let mut spd3 = 1.0;
        assert_eq!(
            cb.default_collision(false, &mut pos, &mut dir3, &mut spd3, Vec3::default(), Vec3 { x: 0.0, y: 1.0, z: 0.0 }),
            (false, Some(7))
        );
    }

}
