//! Rampen-Komponente (`TRamp`).
//!
//! 1:1-Port von `components_ramp.c` (Schritt F6), vollständig ohne `unsafe`.
//! Hinweis: Nutzt `math::{sin_f64, cos_f64}` statt `f64::sin`/`f64::cos` für Plattformgleichheit.

use crate::components::base::CollisionBase;
use crate::math::{Vec2, Vec3, cos_f64, sin_f64};
use crate::physics::edges::{Edge, EdgeId, EdgeManager, LineEdge};
use crate::physics::helpers::{RampPlaneVertices, WallSegment, find_closest_edge};

#[derive(Debug, Clone, Copy, Default)]
pub struct RampPlane {
    pub ball_collision_offset: Vec3,
    pub v1: Vec2,
    pub v2: Vec2,
    pub v3: Vec2,
    pub gravity_angle1: f32,
    pub gravity_angle2: f32,
    pub field_force: Vec2,
}

impl RampPlane {
    /// Parst eine Ebene (`ramp_plane_type`: 13 Floats = 0x34 = 52 Byte) aus `attr_1300[1..]`.
    pub fn from_floats(f: &[f32]) -> Self {
        Self {
            ball_collision_offset: Vec3 {
                x: f[0],
                y: f[1],
                z: f[2],
            },
            v1: Vec2 { x: f[3], y: f[4] },
            v2: Vec2 { x: f[5], y: f[6] },
            v3: Vec2 { x: f[7], y: f[8] },
            gravity_angle1: f[9],
            gravity_angle2: f[10],
            field_force: Vec2 { x: f[11], y: f[12] },
        }
    }

    pub fn vertex(&self, idx: usize) -> Vec2 {
        match idx {
            0 => self.v1,
            1 => self.v2,
            _ => self.v3,
        }
    }
}

#[inline]
fn min3_v3_v1_v2(v3: f32, v1: f32, v2: f32) -> f32 {
    let m = if v3 < v1 { v3 } else { v1 };
    if m > v2 { v2 } else { m }
}

#[inline]
fn max3_v3_v1_v2(v3: f32, v1: f32, v2: f32) -> f32 {
    let m = if v3 > v1 { v3 } else { v1 };
    if m < v2 { v2 } else { m }
}

/// `TRamp` (`components_ramp.c:58-262`).
#[derive(Debug, Clone)]
pub struct Ramp {
    pub coll: CollisionBase,
    pub collision_group: u32,
    pub ball_field_mult: f32,
    pub unknown_6e: i32,
    pub planes: Vec<RampPlane>,
    pub line1: Option<EdgeId>,
    pub line2: Option<EdgeId>,
    pub line3: Option<EdgeId>,
    pub field_flag1: u32,
    pub field_flag2: u32,
    pub ramp_z1: f32,
    pub ramp_z2: f32,
    /// Zuordnung `EdgeId -> Some(plane_index)` für `TEdgeSegment::Next`.
    pub edge_plane_map: Vec<(EdgeId, usize)>,
    pub field_bounds: (f32, f32, f32, f32), // (y_min, x_min, y_max, x_max)
    pub scores: [i32; 4],
}

impl Ramp {
    /// `0x01019BB8`: `pb_tramp_ctor`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mut coll: CollisionBase,
        wall_obj: usize,
        collision_group: u32,
        gravity: f32,
        attr_701: Option<f32>,
        attr_1305: Option<f32>,
        attr_1300: &[f32],
        attr_1301: &[f32],
        attr_1302: &[f32],
        attr_1303: &[f32],
        edges: &mut Vec<Edge>,
        mgr: &mut EdgeManager,
    ) -> Self {
        coll.base.message_field = 0;
        coll.base.unused_base_flag = true;
        let ball_field_mult = attr_701.unwrap_or(0.2);
        let unknown_6e = attr_1305.map(|v| f64::from(v).floor() as i32).unwrap_or(0);
        let plane_count = f64::from(attr_1300[0]).floor() as usize;
        let mut planes: Vec<RampPlane> = (0..plane_count)
            .map(|i| RampPlane::from_floats(&attr_1300[1 + i * 13..]))
            .collect();

        let mut edge_plane_map = Vec::new();
        let mut add_line = |cg: u32, p0: Vec2, p1: Vec2, plane_idx: Option<usize>| -> EdgeId {
            let le = LineEdge::from_vec(
                wall_obj,
                true,
                cg,
                Vec3 { x: p0.x, y: p0.y, z: 0.0 },
                Vec3 { x: p1.x, y: p1.y, z: 0.0 },
            );
            let eid = EdgeId(edges.len());
            le.place_in_grid(mgr, eid);
            edges.push(Edge::Line(le));
            coll.edge_list.push(eid);
            if let Some(pi) = plane_idx {
                edge_plane_map.push((eid, pi));
            }
            eid
        };

        // attr 1303: Line1
        let l1_shift = f64::from(attr_1303[0]).floor() as i32;
        let l1_group = 1u32 << (l1_shift & 31);
        let line1 = add_line(
            l1_group,
            Vec2 { x: attr_1303[4], y: attr_1303[5] },
            Vec2 { x: attr_1303[2], y: attr_1303[3] },
            None,
        );

        let tris: Vec<RampPlaneVertices> = planes
            .iter()
            .map(|p| RampPlaneVertices {
                v1: p.v1,
                v2: p.v2,
                v3: p.v3,
            })
            .collect();
        let find_edge = |wx1: f32, wy1: f32, wx2: f32, wy2: f32| -> ((usize, usize), (usize, usize)) {
            find_closest_edge(
                &tris,
                WallSegment {
                    x0: wx1,
                    y0: wy1,
                    x1: wx2,
                    y1: wy2,
                },
            )
            .unwrap()
        };

        // attr 1301: Line2 & FieldFlag1
        let f1_shift = f64::from(attr_1301[0]).floor() as i32;
        let field_flag1 = 1u32 << (f1_shift & 31);
        let wall1_flag = f64::from(attr_1301[1]).floor() as i32;
        let ramp_z1 = attr_1301[7];
        let (out1_p1, out1_p2) = find_edge(attr_1301[3], attr_1301[4], attr_1301[5], attr_1301[6]);
        let line2 = add_line(
            collision_group,
            planes[out1_p2.0].vertex(out1_p2.1),
            planes[out1_p1.0].vertex(out1_p1.1),
            None,
        );

        // attr 1302: Line3 & FieldFlag2
        let f2_shift = f64::from(attr_1302[0]).floor() as i32;
        let field_flag2 = 1u32 << (f2_shift & 31);
        let wall2_flag = f64::from(attr_1302[1]).floor() as i32;
        let ramp_z2 = attr_1302[7];
        let (out2_p1, out2_p2) = find_edge(attr_1302[3], attr_1302[4], attr_1302[5], attr_1302[6]);
        let line3 = add_line(
            collision_group,
            planes[out2_p2.0].vertex(out2_p2.1),
            planes[out2_p1.0].vertex(out2_p1.1),
            None,
        );

        let mut x_min = 1_000_000_000.0f32;
        let mut y_min = 1_000_000_000.0f32;
        let mut x_max = -1_000_000_000.0f32;
        let mut y_max = -1_000_000_000.0f32;

        for (i, plane) in planes.iter_mut().enumerate() {
            let px_min = min3_v3_v1_v2(plane.v3.x, plane.v1.x, plane.v2.x);
            if px_min <= x_min {
                x_min = px_min;
            }
            let py_min = min3_v3_v1_v2(plane.v3.y, plane.v1.y, plane.v2.y);
            // Exakter Original-Tippfehler aus Pinball.exe (`components_ramp.c:143-148`):
            // y_min, x_max, y_max werden gegen x_min verglichen!
            y_min = if x_min < py_min { x_min } else { py_min };
            let px_max = max3_v3_v1_v2(plane.v3.x, plane.v1.x, plane.v2.x);
            x_max = if px_max >= x_min { px_max } else { x_min };
            let py_max = max3_v3_v1_v2(plane.v3.y, plane.v1.y, plane.v2.y);
            y_max = if py_max >= x_min { py_max } else { x_min };

            let tri = [(0usize, 1usize), (1, 2), (2, 0)];
            for &(a, b) in &tri {
                let pa = (i, a);
                let pb = (i, b);
                let mask = if pa == out1_p1 && pb == out1_p2 {
                    if wall1_flag != 0 { field_flag1 } else { 0 }
                } else if pa == out2_p1 && pb == out2_p2 {
                    if wall2_flag != 0 { field_flag2 } else { 0 }
                } else {
                    collision_group
                };
                if mask != 0 {
                    add_line(mask, plane.vertex(a), plane.vertex(b), Some(i));
                }
            }

            let ga1_sin = sin_f64(f64::from(plane.gravity_angle1));
            plane.field_force.x =
                (cos_f64(f64::from(plane.gravity_angle2)) * ga1_sin * f64::from(gravity)) as f32;
            plane.field_force.y = (sin_f64(f64::from(plane.gravity_angle2))
                * sin_f64(f64::from(plane.gravity_angle1))
                * f64::from(gravity)) as f32;
        }

        Self {
            coll,
            collision_group,
            ball_field_mult,
            unknown_6e,
            planes,
            line1: Some(line1),
            line2: Some(line2),
            line3: Some(line3),
            field_flag1,
            field_flag2,
            ramp_z1,
            ramp_z2,
            edge_plane_map,
            field_bounds: (y_min, x_min, y_max, x_max),
            scores: [0; 4],
        }
    }

    pub fn plane_for_edge(&self, edge_id: EdgeId) -> Option<&RampPlane> {
        self.edge_plane_map
            .iter()
            .find(|(e, _)| *e == edge_id)
            .map(|(_, idx)| &self.planes[*idx])
    }

    /// `0x01016C24`: `pb_tramp_collision`
    /// Liefert `(played_sound_id, control_code)`.
    /// Hinweis für Phase G: Aufrufer ruft `ball.not_again(edge_id)` auf.
    #[allow(clippy::too_many_arguments)]
    pub fn collision(
        &self,
        tilt_lock: bool,
        edge_id: EdgeId,
        ball_pos: &mut Vec3,
        ball_accel: &mut f32,
        ball_offset: f32,
        ball_collision_mask: &mut i32,
        ball_field_flag: &mut i32,
        ball_ramp_normal: &mut Vec3,
        ball_ramp_field_force: &mut Vec2,
        next_pos: Vec3,
        coef: f32,
    ) -> (Option<i32>, Option<i32>) {
        *ball_accel = (f64::from(*ball_accel) - f64::from(coef)) as f32;
        ball_pos.x = next_pos.x;
        ball_pos.y = next_pos.y;

        if let Some(plane) = self.plane_for_edge(edge_id) {
            *ball_collision_mask = 1;
            *ball_ramp_normal = plane.ball_collision_offset;
            *ball_ramp_field_force = plane.field_force;
            let pz = (f64::from(ball_ramp_normal.x) * f64::from(ball_pos.x)
                + f64::from(ball_pos.y) * f64::from(ball_ramp_normal.y))
                + f64::from(ball_offset)
                + f64::from(ball_ramp_normal.z);
            ball_pos.z = pz as f32;
            *ball_field_flag = self.collision_group as i32;
            return (None, None);
        }

        if self.line1 == Some(edge_id) {
            if !tilt_lock {
                return (Some(self.coll.hard_hit_sound_id), Some(63));
            }
            return (None, None);
        }

        *ball_collision_mask = 0;
        if self.line2 == Some(edge_id) {
            *ball_field_flag = self.field_flag1 as i32;
            if self.unknown_6e != 0 {
                ball_pos.z = (f64::from(ball_offset) + f64::from(self.ramp_z1)) as f32;
            }
        } else {
            *ball_field_flag = self.field_flag2 as i32;
            if self.unknown_6e != 0 {
                ball_pos.z = (f64::from(ball_offset) + f64::from(self.ramp_z2)) as f32;
            }
        }
        (None, None)
    }

    /// `0x01016D2E`: `pb_tramp_field_effect`
    pub fn field_effect(
        &self,
        ball_ramp_field_force: Vec2,
        ball_dir: Vec3,
        ball_speed: f32,
    ) -> Vec2 {
        Vec2 {
            x: (f64::from(ball_ramp_field_force.x)
                - f64::from(ball_dir.x) * f64::from(ball_speed) * f64::from(self.ball_field_mult))
                as f32,
            y: (f64::from(ball_ramp_field_force.y)
                - f64::from(ball_dir.y) * f64::from(ball_speed) * f64::from(self.ball_field_mult))
                as f32,
        }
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
    fn ramp_field_force_and_collision_cross_target() {
        let mut mgr = EdgeManager::new(-10.0, -10.0, 20.0, 20.0);
        let mut edges = Vec::new();
        let coll = CollisionBase::new(Some(1), None, 0.0, 0.5, 0.9, 0.0, 77, 0);
        let attr_1300 = [
            1.0, // 1 plane
            0.0, 0.0, 0.5, // ball_collision_offset
            0.0, 0.0, // v1
            4.0, 0.0, // v2
            0.0, 4.0, // v3
            0.5, 1.0, // gravity_angle1, gravity_angle2
            0.0, 0.0, // field_force (0x2C..0x34)
        ];
        let attr_1301 = [2.0, 1.0, 0.0, 0.0, 0.0, 4.0, 0.0, 1.25];
        let attr_1302 = [3.0, 1.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.75];
        let attr_1303 = [4.0, 0.0, 1.0, 0.0, 3.0, 0.0];
        let ramp = Ramp::new(
            coll,
            0,
            0x10,
            25.0,
            Some(0.25),
            Some(1.0),
            &attr_1300,
            &attr_1301,
            &attr_1302,
            &attr_1303,
            &mut edges,
            &mut mgr,
        );
        let expected_fx = (cos_f64(1.0) * sin_f64(0.5) * 25.0) as f32;
        let expected_fy = (sin_f64(1.0) * sin_f64(0.5) * 25.0) as f32;
        assert_eq!(ramp.planes[0].field_force.x.to_bits(), expected_fx.to_bits());
        assert_eq!(ramp.planes[0].field_force.y.to_bits(), expected_fy.to_bits());

        let fe = ramp.field_effect(ramp.planes[0].field_force, Vec3 { x: 1.0, y: 0.0, z: 0.0 }, 4.0);
        assert_eq!(fe.x.to_bits(), ((f64::from(expected_fx) - 1.0) as f32).to_bits());
        assert_eq!(fe.y.to_bits(), expected_fy.to_bits());

        let mut pos = Vec3::default();
        let mut acc = 1.0;
        let mut cm = 0;
        let mut ff = 0;
        let mut rn = Vec3::default();
        let mut rff = Vec2::default();
        assert_eq!(
            ramp.collision(false, ramp.line1.unwrap(), &mut pos, &mut acc, 0.3, &mut cm, &mut ff, &mut rn, &mut rff, Vec3 { x: 1.0, y: 2.0, z: 0.0 }, 0.25),
            (Some(77), Some(63))
        );
        assert_eq!(acc.to_bits(), 0.75_f32.to_bits());
    }

}
