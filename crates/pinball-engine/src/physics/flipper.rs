//! Flipper-Kollision (`TFlipperEdge`) und Flipper-Komponente (`TFlipper`).
//!
//! 1:1-Port von `flipper.c` (Schritt E3), vollständig ohne `unsafe`.
//! Alle `static mut`-Globals des Originals liegen als `FlipperGeoScratch`-Feld ohne globalen Zustand.

use crate::math::{
    Circle, Line, NO_HIT_DIST, Ray, Vec3, acos_f64, cross, distance, distance_squared,
    dot_product_d, line_init, normalize_2d, rotate_pt, sin_cos,
};
use crate::physics::edges::{EdgeId, EdgeManager, EdgeSegment};
use crate::physics::helpers::{FlipperScratch, basic_collision, distance_to_flipper, vswap};

const FLIPPER_NUDGE: f64 = 1e-5;
const FLIPPER_MIN_TIME: f64 = 1e-7;
const FLIPPER_BUMP_SQ: f64 = 1.01;
const FLIPPER_RAY_BACK: f64 = 5.0;
const FLIPPER_RAY_PAD: f64 = 10.0;

#[inline]
fn flipper_cross(ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64) -> f64 {
    (ax - bx) * (py - by) - (ay - by) * (px - bx)
}

/// Ersetzt die globalen Scratch-Variablen `0x0102565C..0x0102571F` ohne `static mut`.
#[derive(Debug, Clone, Default)]
pub struct FlipperGeoScratch {
    pub sin_angle: f32,
    pub cos_angle: f32,
    pub circle_base: Circle,
    pub circle_t1: Circle,
    pub line_a: Line,
    pub line_b: Line,
    pub a1: Vec3,
    pub a2: Vec3,
    pub b1: Vec3,
    pub b2: Vec3,
    pub t1: Vec3,
}

/// `TFlipperEdge` (`flipper.c:55-591`).
#[derive(Debug, Clone)]
pub struct FlipperEdge {
    pub base: EdgeSegment,
    pub input_flag: i32,
    pub elasticity: f32,
    pub smoothness: f32,
    pub circle_base: Vec3,
    pub base_radius: f32,
    pub tip_radius: f32,
    pub base_radius_sq: f32,
    pub tip_radius_sq: f32,
    pub base_bump_sq: f32,
    pub tip_bump_sq: f32,
    pub flipper_angle: f32,
    pub start_angle: f32,
    pub end_angle: f32,
    pub edge_flag: i32,
    pub tip_flag: i32,
    pub collision_direction: Vec3,
    pub a1: Vec3,
    pub a2: Vec3,
    pub b1: Vec3,
    pub b2: Vec3,
    pub impulse_mult: f32,
    pub t1: Vec3,
    pub t2: Vec3,
    pub distance_div_sq: f32,
    pub rotary_time_step: f32,
    pub collision_point: Vec3,
    pub next_pos: Vec3,
    pub sticky_flag: i32,
    pub start_time: f32,
    pub end_time: f32,
    pub current_duration: f32,
    pub extend_duration: f32,
    pub retract_duration: f32,
    pub scratch: FlipperGeoScratch,
}

impl FlipperEdge {
    /// `0x0101C2BA`: `pb_tflipperedge_ctor`
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        wall_obj: usize,
        active: bool,
        collision_group: u32,
        collision_comp_offset: f32,
        origin_vec: Vec3,
        t1_vec: Vec3,
        t2_vec: Vec3,
        extend_dur: f32,
        retract_dur: f32,
        impulse: f32,
        elasticity: f32,
        smoothness: f32,
    ) -> Self {
        let tip_radius = (f64::from(t1_vec.z) + f64::from(collision_comp_offset)) as f32;
        let base_radius = (f64::from(origin_vec.z) + f64::from(collision_comp_offset)) as f32;
        let tip_bump = f64::from(tip_radius) * FLIPPER_BUMP_SQ;
        let base_bump = f64::from(base_radius) * FLIPPER_BUMP_SQ;
        let tip_bump_sq = (tip_bump * tip_bump) as f32;
        let base_bump_sq = (base_bump * base_bump) as f32;

        let circle_base = Vec3 {
            x: origin_vec.x,
            y: origin_vec.y,
            z: 0.0,
        };
        let tip_radius_sq = (f64::from(tip_radius) * f64::from(tip_radius)) as f32;
        let base_radius_sq = (f64::from(base_radius) * f64::from(base_radius)) as f32;

        let raw_dx = (f64::from(t1_vec.x) - f64::from(origin_vec.x)) as f32;
        let raw_dy = (f64::from(t1_vec.y) - f64::from(origin_vec.y)) as f32;
        let mut v1 = Vec3 {
            x: raw_dx,
            y: raw_dy,
            z: 0.0,
        };
        normalize_2d(&mut v1);

        let mut v2 = Vec3 {
            x: (f64::from(t2_vec.x) - f64::from(origin_vec.x)) as f32,
            y: (f64::from(t2_vec.y) - f64::from(origin_vec.y)) as f32,
            z: 0.0,
        };
        normalize_2d(&mut v2);

        let mut flipper_angle = acos_f64(dot_product_d(&v1, &v2)) as f32;
        let cr = cross(&v1, &v2);
        if f64::from(cr.z) < 0.0 {
            flipper_angle = -flipper_angle;
        }

        let mut dir_n = Vec3 {
            x: raw_dx,
            y: raw_dy,
            z: 0.0,
        };
        normalize_2d(&mut dir_n);

        let nx = f64::from(dir_n.x);
        let neg_ny = -f64::from(dir_n.y);
        let mut a2 = Vec3 {
            x: (neg_ny * f64::from(base_radius) + f64::from(origin_vec.x)) as f32,
            y: (nx * f64::from(base_radius) + f64::from(origin_vec.y)) as f32,
            z: 0.0,
        };
        let mut a1 = Vec3 {
            x: (neg_ny * f64::from(tip_radius) + f64::from(t1_vec.x)) as f32,
            y: (nx * f64::from(tip_radius) + f64::from(t1_vec.y)) as f32,
            z: 0.0,
        };

        let ny = -neg_ny;
        let neg_nx = -nx;
        let mut b1 = Vec3 {
            x: (ny * f64::from(base_radius) + f64::from(origin_vec.x)) as f32,
            y: (neg_nx * f64::from(base_radius) + f64::from(origin_vec.y)) as f32,
            z: 0.0,
        };
        let mut b2 = Vec3 {
            x: (ny * f64::from(tip_radius) + f64::from(t1_vec.x)) as f32,
            y: (neg_nx * f64::from(tip_radius) + f64::from(t1_vec.y)) as f32,
            z: 0.0,
        };

        if f64::from(flipper_angle) < 0.0 {
            vswap(&mut a1, &mut b1);
            vswap(&mut a2, &mut b2);
        }

        let lever_dx = f64::from(t1_vec.x) - f64::from(circle_base.x);
        let lever_dy = f64::from(t1_vec.y) - f64::from(circle_base.y);
        let lever = (lever_dy * lever_dy + lever_dx * lever_dx).sqrt()
            + f64::from(collision_comp_offset)
            + f64::from(t1_vec.z);
        let distance_div_sq = (lever * lever) as f32;

        let min_dur = if f64::from(extend_dur) < f64::from(retract_dur) {
            f64::from(extend_dur)
        } else {
            f64::from(retract_dur)
        };
        let tip_step = f64::from(distance(&t1_vec, &t2_vec)) / f64::from(tip_radius);
        let rotary_time_step = (min_dur / (tip_step + tip_step)) as f32;

        Self {
            base: EdgeSegment::new(wall_obj, active, collision_group),
            input_flag: 0,
            elasticity,
            smoothness,
            circle_base,
            base_radius,
            tip_radius,
            base_radius_sq,
            tip_radius_sq,
            base_bump_sq,
            tip_bump_sq,
            flipper_angle,
            start_angle: 0.0,
            end_angle: 0.0,
            edge_flag: 0,
            tip_flag: 0,
            collision_direction: Vec3::default(),
            a1,
            a2,
            b1,
            b2,
            impulse_mult: impulse,
            t1: t1_vec,
            t2: t2_vec,
            distance_div_sq,
            rotary_time_step,
            collision_point: Vec3::default(),
            next_pos: Vec3::default(),
            sticky_flag: 0,
            start_time: 0.0,
            end_time: 0.0,
            current_duration: 0.0,
            extend_duration: extend_dur,
            retract_duration: retract_dur,
            scratch: FlipperGeoScratch::default(),
        }
    }

    /// Bounding-Box für `place_in_grid` (`y0, x0, y1, x1`).
    pub fn grid_bounds(&self) -> (f32, f32, f32, f32) {
        let centers = [self.circle_base, self.t1, self.t2];
        let radii = [self.base_radius, self.tip_radius, self.tip_radius];

        let mut x0 = (f64::from(centers[0].x) - f64::from(radii[0])) as f32;
        let mut y0 = (f64::from(centers[0].y) - f64::from(radii[0])) as f32;
        let mut x1 = (f64::from(radii[0]) + f64::from(centers[0].x)) as f32;
        let mut y1 = (f64::from(centers[0].y) + f64::from(radii[0])) as f32;

        for i in 1..3 {
            let cx = f64::from(centers[i].x);
            let cy = f64::from(centers[i].y);
            let r = f64::from(radii[i]);
            if cx - r < f64::from(x0) {
                x0 = (cx - r) as f32;
            }
            if cy - r < f64::from(y0) {
                y0 = (cy - r) as f32;
            }
            if cx + r > f64::from(x1) {
                x1 = (cx + r) as f32;
            }
            if cy + r > f64::from(y1) {
                y1 = (cy + r) as f32;
            }
        }
        (y0, x0, y1, x1)
    }

    /// `0x0101B0D4`: `pb_tflipperedge_place_in_grid`
    pub fn place_in_grid(&self, mgr: &mut EdgeManager, edge_id: EdgeId) {
        let (y0, x0, y1, x1) = self.grid_bounds();
        mgr.insert_square(y0, x0, y1, x1, Some(edge_id), None);
    }

    /// `0x0101B1F7`: `pb_tflipperedge_flipper_angle_d`
    pub fn flipper_angle_d(&self, time: f32) -> f64 {
        if self.input_flag == 0 {
            return f64::from(self.end_angle);
        }

        let mut total_dur = (f64::from(self.end_angle) - f64::from(self.start_angle))
            / f64::from(self.flipper_angle)
            * f64::from(self.current_duration);
        if total_dur < 0.0 {
            total_dur = -total_dur;
        }

        let mut frac = if total_dur < FLIPPER_MIN_TIME {
            1.0
        } else {
            (f64::from(time) - f64::from(self.start_time)) / total_dur
        };
        frac = frac.clamp(0.0, 1.0);
        if self.input_flag == 2 {
            frac = 1.0 - frac;
        }
        frac * f64::from(self.flipper_angle)
    }

    /// `0x0101B1F7`: `pb_tflipperedge_flipper_angle`
    pub fn flipper_angle(&self, time: f32) -> f32 {
        self.flipper_angle_d(time) as f32
    }

    /// `0x0101B281`: `pb_tflipperedge_build_edges_in_motion`
    pub fn build_edges_in_motion(&mut self) {
        let gl = &mut self.scratch;
        line_init(&mut gl.line_a, gl.a1.x, gl.a1.y, gl.a2.x, gl.a2.y);
        line_init(&mut gl.line_b, gl.b1.x, gl.b1.y, gl.b2.x, gl.b2.y);

        gl.circle_base.radius_sq = self.base_radius_sq;
        gl.circle_base.center.x = self.circle_base.x;
        gl.circle_base.center.y = self.circle_base.y;

        gl.circle_t1.radius_sq = self.tip_radius_sq;
        gl.circle_t1.center.x = gl.t1.x;
        gl.circle_t1.center.y = gl.t1.y;
    }

    /// `0x0101B327`: `pb_tflipperedge_set_control_points`
    pub fn set_control_points(&mut self, time: f32) {
        let angle = self.flipper_angle_d(time) as f32;
        let (s, c) = sin_cos(angle);
        self.scratch.sin_angle = s;
        self.scratch.cos_angle = c;

        self.scratch.a1 = self.a1;
        self.scratch.a2 = self.a2;
        self.scratch.b1 = self.b1;
        self.scratch.b2 = self.b2;
        self.scratch.t1 = self.t1;

        let origin = self.circle_base;
        rotate_pt(&mut self.scratch.a1, s, c, &origin);
        rotate_pt(&mut self.scratch.a2, s, c, &origin);
        rotate_pt(&mut self.scratch.t1, s, c, &origin);
        rotate_pt(&mut self.scratch.b1, s, c, &origin);
        rotate_pt(&mut self.scratch.b2, s, c, &origin);
    }

    /// `0x0101B5A8`: `pb_tflipperedge_is_ball_inside`
    pub fn is_ball_inside(&self, x: f32, y: f32) -> i32 {
        let gl = &self.scratch;
        let dy_a1 = (f64::from(y) - f64::from(gl.a1.y)) as f32;
        let dx_a1 = (f64::from(x) - f64::from(gl.a1.x)) as f32;

        let mut inside = true;
        let c1 = (f64::from(gl.a2.x) - f64::from(gl.a1.x)) * f64::from(dy_a1)
            - (f64::from(gl.a2.y) - f64::from(gl.a1.y)) * f64::from(dx_a1);
        if c1 < 0.0
            || flipper_cross(
                f64::from(gl.b1.x),
                f64::from(gl.b1.y),
                f64::from(gl.a2.x),
                f64::from(gl.a2.y),
                f64::from(x),
                f64::from(y),
            ) < 0.0
            || flipper_cross(
                f64::from(gl.b2.x),
                f64::from(gl.b2.y),
                f64::from(gl.b1.x),
                f64::from(gl.b1.y),
                f64::from(x),
                f64::from(y),
            ) < 0.0
            || flipper_cross(
                f64::from(gl.a1.x),
                f64::from(gl.a1.y),
                f64::from(gl.b2.x),
                f64::from(gl.b2.y),
                f64::from(x),
                f64::from(y),
            ) < 0.0
        {
            let dx_b = f64::from(self.circle_base.x) - f64::from(x);
            let dy_b = f64::from(self.circle_base.y) - f64::from(y);
            if dx_b * dx_b + dy_b * dy_b > f64::from(self.base_radius_sq) {
                let dx_t = f64::from(gl.t1.x) - f64::from(x);
                let dy_t = f64::from(gl.t1.y) - f64::from(y);
                if dx_t * dx_t + dy_t * dy_t >= f64::from(self.tip_radius_sq) {
                    inside = false;
                }
            }
        }
        if !inside {
            return 0;
        }

        if f64::from(self.flipper_angle) >= 0.0 {
            let c_face = match self.input_flag {
                1 => flipper_cross(
                    f64::from(self.circle_base.x),
                    f64::from(self.circle_base.y),
                    f64::from(gl.b2.x),
                    f64::from(gl.b2.y),
                    f64::from(x),
                    f64::from(y),
                ),
                2 => {
                    (f64::from(self.circle_base.x) - f64::from(gl.a1.x)) * f64::from(dy_a1)
                        - (f64::from(self.circle_base.y) - f64::from(gl.a1.y)) * f64::from(dx_a1)
                }
                _ => flipper_cross(
                    f64::from(self.circle_base.x),
                    f64::from(self.circle_base.y),
                    f64::from(gl.t1.x),
                    f64::from(gl.t1.y),
                    f64::from(x),
                    f64::from(y),
                ),
            };
            if c_face < 0.0 { 4 } else { 5 }
        } else {
            let c_face = match self.input_flag {
                1 => flipper_cross(
                    f64::from(self.circle_base.x),
                    f64::from(self.circle_base.y),
                    f64::from(gl.b1.x),
                    f64::from(gl.b1.y),
                    f64::from(x),
                    f64::from(y),
                ),
                2 => flipper_cross(
                    f64::from(self.circle_base.x),
                    f64::from(self.circle_base.y),
                    f64::from(gl.a2.x),
                    f64::from(gl.a2.y),
                    f64::from(x),
                    f64::from(y),
                ),
                _ => flipper_cross(
                    f64::from(self.circle_base.x),
                    f64::from(self.circle_base.y),
                    f64::from(gl.t1.x),
                    f64::from(gl.t1.y),
                    f64::from(x),
                    f64::from(y),
                ),
            };
            if c_face < 0.0 { 5 } else { 4 }
        }
    }

    fn dist_to_scratch(&mut self, ray1: &Ray, ray2: &mut Ray) -> f32 {
        let mut sc = FlipperScratch {
            circle_base: &self.scratch.circle_base,
            circle_t1: &self.scratch.circle_t1,
            line_a: &mut self.scratch.line_a,
            line_b: &mut self.scratch.line_b,
        };
        distance_to_flipper(&mut sc, ray1, Some(ray2))
    }

    fn pushout(&mut self, ox: f32, oy: f32, dir: Vec3, max_dist: f32, min_dist: f32) -> bool {
        let push_ray = Ray {
            origin: Vec3 {
                x: (f64::from(ox) - f64::from(dir.x) * FLIPPER_RAY_BACK) as f32,
                y: (f64::from(oy) - f64::from(dir.y) * FLIPPER_RAY_BACK) as f32,
                z: 0.0,
            },
            direction: dir,
            max_distance: (f64::from(max_dist) + FLIPPER_RAY_PAD) as f32,
            min_distance: min_dist,
            ..Ray::default()
        };
        let mut out_ray = Ray::default();
        let d = self.dist_to_scratch(&push_ray, &mut out_ray);
        self.collision_point = out_ray.direction;
        if f64::from(d) >= 1_000_000_000.0 {
            return false;
        }
        self.next_pos = Vec3 {
            x: (f64::from(out_ray.origin.x) - f64::from(dir.x) * FLIPPER_NUDGE) as f32,
            y: (f64::from(out_ray.origin.y) - f64::from(dir.y) * FLIPPER_NUDGE) as f32,
            z: out_ray.origin.z,
        };
        true
    }

    /// `0x0101B825`: `pb_tflipperedge_find_collision_distance`
    pub fn find_collision_distance(&mut self, ray: &Ray) -> f32 {
        if f64::from(ray.time_now) >= f64::from(self.end_time) {
            self.input_flag = 0;
        }

        if self.sticky_flag != 0 {
            self.sticky_flag = 0;
            return NO_HIT_DIST;
        }

        // Idle flipper
        if self.input_flag == 0 {
            self.sticky_flag = 0;
            self.edge_flag = 0;
            self.tip_flag = 0;

            self.set_control_points(ray.time_now);
            self.build_edges_in_motion();

            let inside = self.is_ball_inside(ray.origin.x, ray.origin.y);
            if inside == 0 {
                let step_ray = Ray {
                    origin: ray.origin,
                    direction: ray.direction,
                    max_distance: ray.max_distance,
                    min_distance: ray.min_distance,
                    ..Ray::default()
                };
                let mut out_ray = Ray::default();
                let d = self.dist_to_scratch(&step_ray, &mut out_ray);
                self.next_pos = out_ray.origin;
                if f64::from(d) == 0.0 {
                    self.next_pos.x =
                        (f64::from(self.next_pos.x) - f64::from(ray.direction.x) * FLIPPER_NUDGE)
                            as f32;
                    self.next_pos.y =
                        (f64::from(self.next_pos.y) - f64::from(ray.direction.y) * FLIPPER_NUDGE)
                            as f32;
                }
                self.collision_point = out_ray.direction;
                return d;
            }

            let mut push_dir = if f64::from(distance_squared(ray.origin, self.circle_base))
                < f64::from(self.base_bump_sq)
            {
                let mut p = Vec3 {
                    x: (f64::from(self.circle_base.x) - f64::from(ray.origin.x)) as f32,
                    y: (f64::from(self.circle_base.y) - f64::from(ray.origin.y)) as f32,
                    z: 0.0,
                };
                normalize_2d(&mut p);
                p
            } else if f64::from(distance_squared(ray.origin, self.scratch.t1))
                < f64::from(self.tip_bump_sq)
            {
                let mut p = Vec3 {
                    x: (f64::from(self.scratch.t1.x) - f64::from(ray.origin.x)) as f32,
                    y: (f64::from(self.scratch.t1.y) - f64::from(ray.origin.y)) as f32,
                    z: 0.0,
                };
                normalize_2d(&mut p);
                p
            } else {
                let edge_line = if inside == 4 {
                    &self.scratch.line_a
                } else {
                    &self.scratch.line_b
                };
                Vec3 {
                    x: -edge_line.perpendicular_c.x,
                    y: -edge_line.perpendicular_c.y,
                    z: 0.0,
                }
            };

            if self.pushout(
                ray.origin.x,
                ray.origin.y,
                push_dir,
                ray.max_distance,
                ray.min_distance,
            ) {
                return 0.0;
            }

            push_dir = Vec3 {
                x: (f64::from(self.circle_base.x) - f64::from(ray.origin.x)) as f32,
                y: (f64::from(self.circle_base.y) - f64::from(ray.origin.y)) as f32,
                z: 0.0,
            };
            normalize_2d(&mut push_dir);
            if self.pushout(
                ray.origin.x,
                ray.origin.y,
                push_dir,
                ray.max_distance,
                ray.min_distance,
            ) {
                return 0.0;
            }
            return NO_HIT_DIST;
        }

        // Moving flipper sweep
        let mut step_x = ray.origin.x;
        let mut step_y = ray.origin.y;
        let mut step_t = ray.time_now;
        let ray_step_dist =
            (f64::from(self.rotary_time_step) * f64::from(ray.max_distance)) as f32;
        let step_dx = (f64::from(self.rotary_time_step) * f64::from(ray.direction.x)) as f32;
        let step_dy = (f64::from(ray.direction.y) * f64::from(self.rotary_time_step)) as f32;
        let end_step_t = f64::from(ray.time_delta) + f64::from(ray.time_now);

        if end_step_t <= f64::from(step_t) {
            return NO_HIT_DIST;
        }

        loop {
            self.set_control_points(step_t);
            self.build_edges_in_motion();

            let inside = self.is_ball_inside(step_x, step_y);
            if inside == 0 {
                let step_ray = Ray {
                    origin: ray.origin,
                    direction: ray.direction,
                    max_distance: ray_step_dist,
                    min_distance: ray.min_distance,
                    ..Ray::default()
                };
                let mut out_ray = Ray::default();
                let d = self.dist_to_scratch(&step_ray, &mut out_ray);
                if f64::from(d) < 1_000_000_000.0 {
                    // x87 `fst`: gespeichertes f32, aber ungerundetes f64 für Seitentest.
                    let npx_d = f64::from(out_ray.origin.x) - f64::from(ray.direction.x) * FLIPPER_NUDGE;
                    let npy_d = f64::from(out_ray.origin.y) - f64::from(ray.direction.y) * FLIPPER_NUDGE;
                    self.next_pos = Vec3 {
                        x: npx_d as f32,
                        y: npy_d as f32,
                        z: out_ray.origin.z,
                    };

                    let c = (f64::from(self.circle_base.x) - f64::from(self.scratch.t1.x))
                        * (npy_d - f64::from(self.scratch.t1.y))
                        - (f64::from(self.circle_base.y) - f64::from(self.scratch.t1.y))
                            * (npx_d - f64::from(self.scratch.t1.x));
                    let side = if f64::from(self.flipper_angle) > 0.0 {
                        i32::from(c < 0.0)
                    } else {
                        i32::from(c >= 0.0)
                    };

                    if self.input_flag == 2 {
                        self.edge_flag = i32::from(side == 0);
                        self.collision_direction = self.scratch.line_b.perpendicular_c;
                    } else {
                        self.edge_flag = side;
                        self.collision_direction = self.scratch.line_a.perpendicular_c;
                    }
                    self.collision_point = out_ray.direction;
                    return d;
                }

                step_t = (f64::from(step_t) + f64::from(self.rotary_time_step)) as f32;
                step_x = (f64::from(step_x) + f64::from(step_dx)) as f32;
                step_y = (f64::from(step_y) + f64::from(step_dy)) as f32;
                if f64::from(ray.time_delta) + f64::from(ray.time_now) <= f64::from(step_t) {
                    return NO_HIT_DIST;
                }
                continue;
            }

            // Ball im bewegten Flipperblatt
            let push_perp = if self.input_flag == 1 && inside != 5 {
                self.edge_flag = 1;
                self.tip_flag = 0;
                Some(self.scratch.line_a.perpendicular_c)
            } else if self.input_flag == 2 && inside != 4 {
                // Original setzt in BEIDEN aktiven Push-Zweigen EdgeFlag = 1 (0x0101BC16)!
                self.edge_flag = 1;
                self.tip_flag = 0;
                Some(self.scratch.line_b.perpendicular_c)
            } else {
                None
            };

            if let Some(perp) = push_perp {
                let push_dir = Vec3 {
                    x: -perp.x,
                    y: -perp.y,
                    z: 0.0,
                };
                self.collision_direction = perp;
                if self.pushout(ray.origin.x, ray.origin.y, push_dir, ray.max_distance, 0.002) {
                    return 0.0;
                }
                return NO_HIT_DIST;
            }

            self.edge_flag = 0;
            self.tip_flag = 1;
            let mut push_dir = Vec3 {
                x: (f64::from(self.circle_base.x) - f64::from(step_x)) as f32,
                y: (f64::from(self.circle_base.y) - f64::from(step_y)) as f32,
                z: 0.0,
            };
            normalize_2d(&mut push_dir);
            if !self.pushout(step_x, step_y, push_dir, ray.max_distance, ray.min_distance) {
                self.next_pos.x = step_x;
                self.next_pos.y = step_y;
                self.collision_point.x = -push_dir.x;
                self.collision_point.y = -push_dir.y;
            }
            return 0.0;
        }
    }

    /// `0x0101BE06`: `pb_tflipperedge_edge_collision`
    pub fn edge_collision(
        &mut self,
        ball_pos: &mut Vec3,
        ball_dir: &mut Vec3,
        ball_speed: &mut f32,
    ) -> (f32, f32, f32) {
        self.sticky_flag = 1;

        let dx = f64::from(self.next_pos.x) - f64::from(self.circle_base.x);
        let dy = f64::from(self.next_pos.y) - f64::from(self.circle_base.y);
        let radius_bump_sq = f64::from(self.scratch.circle_base.radius_sq) * FLIPPER_BUMP_SQ;

        if self.input_flag != 0 {
            if self.edge_flag != 0 {
                let dist_sq = dx * dx + dy * dy;
                let mut boost_d = 0.0;
                if dist_sq > radius_bump_sq {
                    let speed_scale = ((dist_sq / f64::from(self.distance_div_sq)).sqrt()
                        * (f64::from(self.flipper_angle).abs()
                            / f64::from(self.current_duration)))
                        as f32;
                    let dot = dot_product_d(&self.collision_direction, &self.collision_point);
                    let signed_v = if dot >= 0.0 {
                        dot * f64::from(speed_scale)
                    } else {
                        0.0
                    };
                    boost_d = signed_v * f64::from(self.impulse_mult);
                }
                let threshold = if boost_d <= 0.0 { NO_HIT_DIST } else { -1.0 };
                let imp = basic_collision(
                    ball_pos,
                    ball_dir,
                    ball_speed,
                    self.next_pos,
                    self.collision_point,
                    self.elasticity,
                    self.smoothness,
                    threshold,
                    boost_d as f32,
                );
                return (imp, threshold, boost_d as f32);
            }

            if self.tip_flag != 0 {
                let dist_sq = dx * dx + dy * dy;
                let elast = if dist_sq > radius_bump_sq {
                    ((1.0 - (dist_sq / f64::from(self.distance_div_sq)).sqrt())
                        * f64::from(self.elasticity)) as f32
                } else {
                    self.elasticity
                };
                let imp = basic_collision(
                    ball_pos,
                    ball_dir,
                    ball_speed,
                    self.next_pos,
                    self.collision_point,
                    elast,
                    self.smoothness,
                    NO_HIT_DIST,
                    0.0,
                );
                return (imp, NO_HIT_DIST, 0.0);
            }
        }

        let imp = basic_collision(
            ball_pos,
            ball_dir,
            ball_speed,
            self.next_pos,
            self.collision_point,
            self.elasticity,
            self.smoothness,
            NO_HIT_DIST,
            0.0,
        );
        (imp, NO_HIT_DIST, 0.0)
    }

    /// `0x0101BF98`: `pb_tflipperedge_set_motion`
    pub fn set_motion(&mut self, code: i32, time: f32) {
        match code {
            1 => {
                self.start_angle = self.flipper_angle_d(time) as f32;
                self.end_angle = self.flipper_angle;
                self.current_duration = self.extend_duration;
            }
            2 => {
                self.start_angle = self.flipper_angle_d(time) as f32;
                self.end_angle = 0.0;
                self.current_duration = self.retract_duration;
            }
            1024 => {
                self.input_flag = 0;
                self.end_angle = 0.0;
                return;
            }
            _ => {}
        }

        if self.input_flag == 0 {
            self.start_time = time;
        }
        self.input_flag = code;
        self.end_time = (f64::from(self.current_duration) + f64::from(self.start_time)) as f32;
    }

    /// `0x0101C026`: `pb_tflipperedge_port_draw`
    pub fn port_draw(&mut self) {
        self.set_control_points(self.start_time);
        self.build_edges_in_motion();
    }
}

/// Teil 2 (`TFlipper`, `flipper.c:597-812`) – Zustand für die Tisch-Bindung in Phase F/G.
#[derive(Debug, Clone)]
pub struct Flipper {
    pub current_frame: i32,
    pub timer_id: i32,
    pub extend_frame_time: f32,
    pub retract_frame_time: f32,
    pub frame_time: f32,
    pub timer_start_time: f32,
    pub message_field: i32,
    pub hard_hit_sound_id: i32,
    pub soft_hit_sound_id: i32,
    pub frame_count: i32,
    pub edge: FlipperEdge,
}

impl Flipper {
    pub fn new(edge: FlipperEdge, frame_count: i32, hard_hit_sound_id: i32, soft_hit_sound_id: i32) -> Self {
        let steps = (frame_count - 1).max(1) as f64;
        Self {
            current_frame: 0,
            timer_id: 0,
            extend_frame_time: (f64::from(edge.extend_duration) / steps) as f32,
            retract_frame_time: (f64::from(edge.retract_duration) / steps) as f32,
            frame_time: 0.0,
            timer_start_time: 0.0,
            message_field: 0,
            hard_hit_sound_id,
            soft_hit_sound_id,
            frame_count,
            edge,
        }
    }

    /// `0x0101C070`: Fortschritt eines Animations-Ticks; liefert `(finished, new_delay)`.
    pub fn advance_animation(&mut self, time_now: f32) -> (bool, f32) {
        let mut elapsed = (f64::from(time_now) - f64::from(self.timer_start_time))
            / f64::from(self.frame_time)
            + 0.5;
        elapsed = elapsed.floor();
        let count_f = f64::from(self.frame_count as f32);
        elapsed = elapsed.clamp(0.0, count_f);
        let mut steps = elapsed as i32;
        if steps == 0 {
            steps = 1;
        }
        let mut finished = false;
        if self.message_field == 1 {
            self.current_frame = self.current_frame.wrapping_add(steps);
            let last = self.frame_count - 1;
            if self.current_frame >= last {
                self.current_frame = last;
                finished = true;
            }
        }
        if self.message_field == 2 {
            self.current_frame = self.current_frame.wrapping_sub(steps);
            if self.current_frame <= 0 {
                self.current_frame = 0;
                finished = true;
            }
        }
        if finished {
            self.message_field = 0;
            self.timer_id = 0;
            (true, 0.0)
        } else {
            (false, self.frame_time)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::parse;

    const VEC: &str = include_str!("../../../../tests/vectors/flipper.vec");

    fn make_flipper(f: usize) -> FlipperEdge {
        let orig = [
            Vec3 { x: -2.1, y: -6.2, z: 0.22 },
            Vec3 { x: 2.1, y: -6.2, z: 0.22 },
        ][f];
        let t1 = [
            Vec3 { x: -0.4, y: -6.9, z: 0.14 },
            Vec3 { x: 0.4, y: -6.9, z: 0.14 },
        ][f];
        let t2 = [
            Vec3 { x: -0.5, y: -5.5, z: 0.14 },
            Vec3 { x: 0.5, y: -5.5, z: 0.14 },
        ][f];
        FlipperEdge::new(f, true, 1, 0.25, orig, t1, t2, 0.045, 0.085, 12.5, 0.65, 0.92)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn flipper_matches_all_c_vectors_bit_exact() {
        let lines = parse("flipper.vec", VEC).unwrap();
        let mut fe = [make_flipper(0), make_flipper(1)];
        let (mut c_ctor, mut c_step, mut c_ins, mut c_col) = (0, 0, 0, 0);

        for rec in &lines {
            match rec.func.as_str() {
                "ctor" => {
                    let f = rec.bits32("f")[0] as usize;
                    let e = &fe[f];
                    assert_eq!(e.flipper_angle.to_bits(), rec.bits32("fa")[0]);
                    assert_eq!(e.distance_div_sq.to_bits(), rec.bits32("ddsq")[0]);
                    assert_eq!(e.rotary_time_step.to_bits(), rec.bits32("rts")[0]);
                    assert_eq!(e.base_radius.to_bits(), rec.bits32("br")[0]);
                    assert_eq!(e.tip_radius.to_bits(), rec.bits32("tr")[0]);
                    assert_eq!(e.base_bump_sq.to_bits(), rec.bits32("bbs")[0]);
                    assert_eq!(e.tip_bump_sq.to_bits(), rec.bits32("tbs")[0]);
                    let (y0, x0, y1, x1) = e.grid_bounds();
                    assert_eq!(
                        [y0.to_bits(), x0.to_bits(), y1.to_bits(), x1.to_bits()],
                        rec.bits32("sq").as_slice()
                    );
                    assert_eq!([e.a1.x.to_bits(), e.a1.y.to_bits()], rec.bits32("a1").as_slice());
                    assert_eq!([e.b2.x.to_bits(), e.b2.y.to_bits()], rec.bits32("b2").as_slice());
                    c_ctor += 1;
                }
                "step" => {
                    let f = rec.bits32("f")[0] as usize;
                    let ms = rec.bits32("ms")[0] as i32;
                    let t = ms as f32 * 0.001_f32;
                    let e = &mut fe[f];
                    match ms {
                        100 | 380 | 1600 => e.set_motion(1, t),
                        350 | 1000 => e.set_motion(2, t),
                        1500 => e.set_motion(1024, t),
                        _ => {}
                    }
                    let ang = e.flipper_angle_d(t);
                    e.set_control_points(t);
                    assert_eq!(ang.to_bits(), rec.bits64("ang")[0], "step f={f} ms={ms} ang");
                    assert_eq!(
                        [e.scratch.a1.x.to_bits(), e.scratch.a1.y.to_bits()],
                        rec.bits32("a1").as_slice()
                    );
                    assert_eq!(
                        [e.scratch.t1.x.to_bits(), e.scratch.t1.y.to_bits()],
                        rec.bits32("t1").as_slice()
                    );
                    assert_eq!(
                        [e.scratch.b2.x.to_bits(), e.scratch.b2.y.to_bits()],
                        rec.bits32("b2").as_slice()
                    );
                    c_step += 1;
                }
                "ins" => {
                    let f = rec.bits32("f")[0] as usize;
                    let mode = rec.bits32("m")[0] as i32;
                    let t = f32::from_bits(rec.bits32("t")[0]);
                    let px = f32::from_bits(rec.bits32("px")[0]);
                    let py = f32::from_bits(rec.bits32("py")[0]);
                    let e = &mut fe[f];
                    e.input_flag = mode;
                    e.start_time = 0.0;
                    e.end_time = 1.0;
                    e.start_angle = 0.0;
                    e.end_angle = if mode == 2 { 0.0 } else { e.flipper_angle };
                    e.current_duration = if mode == 2 { 0.085 } else { 0.045 };
                    e.set_control_points(t);
                    e.build_edges_in_motion();
                    assert_eq!(e.is_ball_inside(px, py) as u32, rec.bits32("r")[0], "line {}", rec.line);
                    c_ins += 1;
                }
                "col" => {
                    let f = rec.bits32("f")[0] as usize;
                    let mode = rec.bits32("m")[0] as i32;
                    let t_now = f32::from_bits(rec.bits32("t")[0]);
                    let rv = rec.bits32("r");
                    let mut e = make_flipper(f);
                    if mode == 1 {
                        e.set_motion(1, 0.0);
                    } else if mode == 2 {
                        e.set_motion(1, 0.0);
                        e.set_motion(2, 0.01);
                    }
                    e.sticky_flag = 0;
                    let ray = Ray {
                        origin: Vec3 { x: f32::from_bits(rv[0]), y: f32::from_bits(rv[1]), z: 0.0 },
                        direction: Vec3 { x: f32::from_bits(rv[2]), y: f32::from_bits(rv[3]), z: 0.0 },
                        max_distance: f32::from_bits(rv[4]),
                        min_distance: 0.002,
                        time_now: t_now,
                        time_delta: 0.016,
                        ..Ray::default()
                    };
                    let d = e.find_collision_distance(&ray);
                    let mut bpos = ray.origin;
                    let mut bdir = ray.direction;
                    let mut bspd = f32::from_bits(rec.bits32("ispd")[0]);
                    let (bc, th, bo) = if d < NO_HIT_DIST {
                        let (_, th, bo) = e.edge_collision(&mut bpos, &mut bdir, &mut bspd);
                        (1u32, th, bo)
                    } else {
                        (0u32, 0.0, 0.0)
                    };
                    assert_eq!(d.to_bits(), rec.bits32("d")[0], "col line {} d", rec.line);
                    assert_eq!(e.edge_flag as u32, rec.bits32("ef")[0], "col line {} ef", rec.line);
                    assert_eq!(e.tip_flag as u32, rec.bits32("tf")[0], "col line {} tf", rec.line);
                    assert_eq!([e.next_pos.x.to_bits(), e.next_pos.y.to_bits()], rec.bits32("np").as_slice(), "col line {} np", rec.line);
                    assert_eq!([e.collision_point.x.to_bits(), e.collision_point.y.to_bits()], rec.bits32("cp").as_slice(), "col line {} cp", rec.line);
                    assert_eq!([e.collision_direction.x.to_bits(), e.collision_direction.y.to_bits()], rec.bits32("cd").as_slice(), "col line {} cd", rec.line);
                    assert_eq!(bc, rec.bits32("bc")[0], "col line {} bc", rec.line);
                    assert_eq!([bpos.x.to_bits(), bpos.y.to_bits()], rec.bits32("op").as_slice(), "col line {} op", rec.line);
                    assert_eq!([bdir.x.to_bits(), bdir.y.to_bits()], rec.bits32("od").as_slice(), "col line {} od", rec.line);
                    assert_eq!(bspd.to_bits(), rec.bits32("os")[0], "col line {} os", rec.line);
                    assert_eq!(th.to_bits(), rec.bits32("th")[0], "col line {} th", rec.line);
                    assert_eq!(bo.to_bits(), rec.bits32("bo")[0], "col line {} bo", rec.line);
                    c_col += 1;
                }
                other => panic!("unbekanntes op: {other}"),
            }
        }
        assert_eq!((c_ctor, c_step, c_ins, c_col), (2, 402, 400, 2000));
    }
}
