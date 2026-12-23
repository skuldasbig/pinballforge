//! `TTableLayer`: Tisch-Ebene, Außenwände und Schwerkraft-/Dämpfungsfeld.
//!
//! 1:1-Port von `ball_layer.c` (Schritt E4), vollständig ohne `unsafe`.

use crate::math::{Vec3, cos_f64, sin_f64};
use crate::physics::edges::{Edge, EdgeId, EdgeManager, FieldEffect, FieldId, LineEdge};
use crate::rng::MsvcRng;

/// `PB_RAND_SCALE = 1.0 / 32767.0` (`0x01001A28`: exaktes Bitmuster).
pub const PB_RAND_SCALE: f64 = f64::from_bits(0x3F00_0020_0040_0080);

/// Default-Gravity-Winkel Y (`0x3FC90FD8` ≈ pi/2).
pub const DEFAULT_GRAVITY_ANGLE_Y: f32 = f32::from_bits(0x3FC9_0FD8);

/// Default-Dämpfungsfaktor (`0x3E4CCCCD` ≈ 0.2).
pub const DEFAULT_GRAVITY_MULT: f32 = f32::from_bits(0x3E4C_CCCD);

/// x87 `fsin` Guard (`|x| >= 2^63` lässt den Operanden unverändert).
#[inline]
pub fn x87_sin(x: f64) -> f64 {
    if x.abs() >= 9_223_372_036_854_775_808.0 && !x.is_infinite() {
        x
    } else {
        sin_f64(x)
    }
}

/// x87 `fcos` Guard (`|x| >= 2^63` lässt den Operanden unverändert).
#[inline]
pub fn x87_cos(x: f64) -> f64 {
    if x.abs() >= 9_223_372_036_854_775_808.0 && !x.is_infinite() {
        x
    } else {
        cos_f64(x)
    }
}

#[inline]
fn min3(a: f32, b: f32, c: f32) -> f32 {
    a.min(b).min(c)
}

#[inline]
fn max3(a: f32, b: f32, c: f32) -> f32 {
    a.max(b).max(c)
}

/// `TTableLayer` (`pinball_structs.h:825-837`, `ball_layer.c:187-318`).
#[derive(Debug, Clone)]
pub struct TableLayer {
    pub x_min: f32,
    pub y_min: f32,
    pub x_max: f32,
    pub y_max: f32,
    pub gravity: f32,
    pub gravity_angle_x: f32,
    pub gravity_angle_y: f32,
    pub gravity_dir_x: f32,
    pub gravity_dir_y: f32,
    pub gravity_mult: f32,
    pub threshold: f32,
    pub boost: f32,
    pub field: FieldEffect,
    pub edge_list: Vec<EdgeId>,
}

impl TableLayer {
    /// Berechnet `gravity_dir_x/y`, Bounding-Box, `EdgeManager`, Außenwand-Linien
    /// und das Schwerkraft-Feld wie `pb_ttablelayer_ctor`.
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        gravity_attr: Option<(f32, f32, f32)>,
        gravity_mult_attr: Option<f32>,
        threshold: f32,
        collision_group: u32,
        polygon_pts: &[[f32; 2]],
        edges: &mut Vec<Edge>,
        fields: &mut Vec<FieldEffect>,
    ) -> (Self, EdgeManager) {
        let (gravity, gravity_angle_x, gravity_angle_y) =
            gravity_attr.unwrap_or((25.0, 0.5, DEFAULT_GRAVITY_ANGLE_Y));
        let sin_x = x87_sin(f64::from(gravity_angle_x));
        let gravity_dir_x =
            (x87_cos(f64::from(gravity_angle_y)) * sin_x * f64::from(gravity)) as f32;
        let gravity_dir_y =
            (x87_sin(f64::from(gravity_angle_y)) * sin_x * f64::from(gravity)) as f32;
        let gravity_mult = gravity_mult_attr.unwrap_or(DEFAULT_GRAVITY_MULT);

        let (x_min, x_max, y_min, y_max) = if polygon_pts.len() >= 3 {
            (
                min3(polygon_pts[1][0], polygon_pts[2][0], polygon_pts[0][0]),
                max3(polygon_pts[1][0], polygon_pts[2][0], polygon_pts[0][0]),
                min3(polygon_pts[1][1], polygon_pts[2][1], polygon_pts[0][1]),
                max3(polygon_pts[1][1], polygon_pts[2][1], polygon_pts[0][1]),
            )
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };

        let mut mgr = EdgeManager::new(
            x_min,
            y_min,
            (f64::from(x_max) - f64::from(x_min)) as f32,
            (f64::from(y_max) - f64::from(y_min)) as f32,
        );

        let mut edge_list = Vec::new();
        if polygon_pts.len() >= 2 {
            for i in 0..polygon_pts.len() - 1 {
                let p0 = polygon_pts[i];
                let p1 = polygon_pts[i + 1];
                let line = LineEdge::from_xy(0, true, collision_group, p1[0], p1[1], p0[0], p0[1]);
                let eid = EdgeId(edges.len());
                line.place_in_grid(&mut mgr, eid);
                edges.push(Edge::Line(line));
                edge_list.push(eid);
            }
        }

        let field = FieldEffect {
            active: true,
            mask: 0xFFFF_FFFF,
            field_obj: 0,
        };
        let fid = FieldId(fields.len());
        fields.push(field);
        mgr.insert_square(y_min, x_min, y_max, x_max, None, Some(fid));

        (
            Self {
                x_min,
                y_min,
                x_max,
                y_max,
                gravity,
                gravity_angle_x,
                gravity_angle_y,
                gravity_dir_x,
                gravity_dir_y,
                gravity_mult,
                threshold,
                boost: 15.0,
                field,
                edge_list,
            },
            mgr,
        )
    }

    /// `0x010173E7`: `pb_ttablelayer_field_effect`
    pub fn field_effect(&self, ball_dir: Vec3, ball_speed: f32, rng: &mut MsvcRng) -> Vec3 {
        let grav_x = f64::from(self.gravity_dir_x);
        let r = rng.next_i32();
        let mut damp_x = (0.5 - f64::from(r) * PB_RAND_SCALE) + f64::from(ball_dir.x);
        damp_x *= f64::from(ball_speed);
        damp_x *= f64::from(self.gravity_mult);
        let out_x = (grav_x - damp_x) as f32;

        let damp_y = f64::from(ball_dir.y) * f64::from(ball_speed) * f64::from(self.gravity_mult);
        let out_y = (f64::from(self.gravity_dir_y) - damp_y) as f32;
        Vec3 {
            x: out_x,
            y: out_y,
            z: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ball::Ball;
    use crate::testutil::vectors::parse;

    const VEC: &str = include_str!("../../../../tests/vectors/ball_layer.vec");

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ball_layer_matches_all_c_vectors_bit_exact() {
        let lines = parse("ball_layer.vec", VEC).unwrap();
        let mut rng = MsvcRng::new(0xE401_CAFE);
        let mut ball = Ball::new();
        let zarr = [10.0_f32, 8.0, 6.0, 4.0, 2.0];
        let (mut c_feff, mut c_na, mut c_zsel) = (0, 0, 0);

        for rec in &lines {
            match rec.func.as_str() {
                "feff" => {
                    let layer = TableLayer {
                        x_min: 0.0,
                        y_min: 0.0,
                        x_max: 0.0,
                        y_max: 0.0,
                        gravity: 0.0,
                        gravity_angle_x: 0.0,
                        gravity_angle_y: 0.0,
                        gravity_dir_x: f32::from_bits(rec.bits32("gx")[0]),
                        gravity_dir_y: f32::from_bits(rec.bits32("gy")[0]),
                        gravity_mult: f32::from_bits(rec.bits32("gm")[0]),
                        threshold: 0.0,
                        boost: 15.0,
                        field: FieldEffect {
                            active: true,
                            mask: u32::MAX,
                            field_obj: 0,
                        },
                        edge_list: Vec::new(),
                    };
                    let dir = Vec3 {
                        x: f32::from_bits(rec.bits32("dx")[0]),
                        y: f32::from_bits(rec.bits32("dy")[0]),
                        z: 0.0,
                    };
                    let spd = f32::from_bits(rec.bits32("spd")[0]);
                    let out = layer.field_effect(dir, spd, &mut rng);
                    assert_eq!(out.x.to_bits(), rec.bits32("ox")[0], "feff line {} ox", rec.line);
                    assert_eq!(out.y.to_bits(), rec.bits32("oy")[0], "feff line {} oy", rec.line);
                    assert_eq!(rng.calls() as u32, rec.bits32("rngc")[0]);
                    c_feff += 1;
                }
                "na" => {
                    let i = rec.bits32("i")[0] as usize;
                    let eid = EdgeId(i + 1);
                    ball.not_again(eid);
                    assert_eq!(ball.edge_collision_count as u32, rec.bits32("cnt")[0]);
                    assert_eq!(u32::from(ball.already_hit(eid)), rec.bits32("hs")[0]);
                    assert_eq!(u32::from(ball.already_hit(EdgeId(1))), rec.bits32("h1")[0]);
                    assert_eq!(u32::from(ball.already_hit(EdgeId(99))), rec.bits32("ho")[0]);
                    c_na += 1;
                }
                "zsel" => {
                    let depth = f32::from_bits(rec.bits32("d")[0]);
                    assert_eq!(
                        Ball::select_visual_index(&zarr, depth) as u32,
                        rec.bits32("idx")[0],
                        "zsel line {}",
                        rec.line
                    );
                    c_zsel += 1;
                }
                other => panic!("unbekanntes op: {other}"),
            }
        }
        assert_eq!((c_feff, c_na, c_zsel), (1000, 8, 11));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn x87_trig_guard_handles_huge_finite_values() {
        let huge = 9_223_372_036_854_775_808.0_f64;
        assert_eq!(x87_sin(huge).to_bits(), huge.to_bits());
        assert_eq!(x87_cos(huge).to_bits(), huge.to_bits());
        assert_eq!(x87_sin(0.5).to_bits(), sin_f64(0.5).to_bits());
        assert_eq!(x87_cos(0.5).to_bits(), cos_f64(0.5).to_bits());
    }

}
