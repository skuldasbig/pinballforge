//! Reine Geometrie- und Kollisions-Helfer.
//!
//! 1:1-Port von `physics_helpers.c` (Schritt E2), vollständig ohne `unsafe`.

use crate::math::{
    Circle, Line, NO_HIT_DIST, Ray, Vec2, Vec3, distance, normalize_2d, ray_intersect_circle_d,
    ray_intersect_line_d, rotate_vector,
};
use crate::rng::MsvcRng;

/// `1.0 / 32767.0` (`PB_INV_RAND_MAX`, exaktes Bitmuster).
pub const INV_RAND_MAX: f64 = f64::from_bits(0x3F00_0020_0040_0080);

/// `ramp_plane_type` (nur die für `find_closest_edge` benötigten Eckpunkte).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RampPlaneVertices {
    pub v1: Vec2,
    pub v2: Vec2,
    pub v3: Vec2,
}

/// `wall_point_type`-Ausschnitt für `find_closest_edge`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WallSegment {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// `pb_flipper_scratch` für `distance_to_flipper`.
pub struct FlipperScratch<'a> {
    pub circle_base: &'a Circle,
    pub circle_t1: &'a Circle,
    pub line_a: &'a mut Line,
    pub line_b: &'a mut Line,
}

/// `0x0101B0A4`: `pb_vswap`
#[inline]
pub fn vswap(a: &mut Vec3, b: &mut Vec3) {
    core::mem::swap(a, b);
}

/// `0x0101B43A`: `pb_distance_to_flipper`
pub fn distance_to_flipper(
    fl: &mut FlipperScratch<'_>,
    ray1: &Ray,
    mut ray2: Option<&mut Ray>,
) -> f32 {
    let mut best_dist = NO_HIT_DIST;
    let mut hit_id = -1i32;

    // Vergleich mit ungerundetem f64 (x87: fcom auf st0), gespeichert als f32.
    let mut d = ray_intersect_line_d(ray1, fl.line_a);
    if d < f64::from(NO_HIT_DIST) {
        best_dist = d as f32;
        hit_id = 0;
    }

    d = ray_intersect_circle_d(ray1, fl.circle_base);
    if d < f64::from(best_dist) {
        best_dist = d as f32;
        hit_id = 2;
    }

    d = ray_intersect_circle_d(ray1, fl.circle_t1);
    if d < f64::from(best_dist) {
        best_dist = d as f32;
        hit_id = 3;
    }

    d = ray_intersect_line_d(ray1, fl.line_b);
    if d < f64::from(best_dist) {
        best_dist = d as f32;
        hit_id = 1;
    }

    if let Some(ref mut r2) = ray2
        && f64::from(best_dist) < 1_000_000_000.0
    {
        match hit_id {
            -1 => return NO_HIT_DIST,
            0 => {
                r2.direction = fl.line_a.perpendicular_c;
                r2.origin = fl.line_a.ray_intersect;
            }
            1 => {
                r2.direction = fl.line_b.perpendicular_c;
                r2.origin = fl.line_b.ray_intersect;
            }
            2 => {
                r2.origin.x =
                    (f64::from(best_dist) * f64::from(ray1.direction.x) + f64::from(ray1.origin.x))
                        as f32;
                r2.origin.y =
                    (f64::from(best_dist) * f64::from(ray1.direction.y) + f64::from(ray1.origin.y))
                        as f32;
                r2.direction.x =
                    (f64::from(r2.origin.x) - f64::from(fl.circle_base.center.x)) as f32;
                r2.direction.y =
                    (f64::from(r2.origin.y) - f64::from(fl.circle_base.center.y)) as f32;
                normalize_2d(&mut r2.direction);
            }
            3 => {
                r2.origin.x =
                    (f64::from(best_dist) * f64::from(ray1.direction.x) + f64::from(ray1.origin.x))
                        as f32;
                r2.origin.y =
                    (f64::from(best_dist) * f64::from(ray1.direction.y) + f64::from(ray1.origin.y))
                        as f32;
                r2.direction.x =
                    (f64::from(r2.origin.x) - f64::from(fl.circle_t1.center.x)) as f32;
                r2.direction.y =
                    (f64::from(r2.origin.y) - f64::from(fl.circle_t1.center.y)) as f32;
                normalize_2d(&mut r2.direction);
            }
            _ => {}
        }
    }

    best_dist
}

/// `0x01017883`: `pb_basic_collision`
#[allow(clippy::too_many_arguments)]
pub fn basic_collision(
    ball_pos: &mut Vec3,
    ball_dir: &mut Vec3,
    ball_speed: &mut f32,
    next_pos: Vec3,
    normal: Vec3,
    elasticity: f32,
    smoothness: f32,
    threshold: f32,
    boost: f32,
) -> f32 {
    ball_pos.x = next_pos.x;
    ball_pos.y = next_pos.y;

    let proj_d = -(f64::from(normal.y) * f64::from(ball_dir.y)
        + f64::from(normal.x) * f64::from(ball_dir.x));
    let mut proj = proj_d as f32;

    if proj_d <= 0.0 {
        proj = (-proj_d) as f32;
    } else {
        // Exakt wie physics_helpers.c: nx nutzt proj_d, ny nutzt gerundetes proj!
        let nx = proj_d * f64::from(normal.x);
        let ny = f64::from(normal.y) * f64::from(proj);
        let tx = (nx + f64::from(ball_dir.x)) as f32;
        let ty = (ny + f64::from(ball_dir.y)) as f32;
        let rx = (nx * f64::from(elasticity)) as f32;
        let ry = ny * f64::from(elasticity);
        let sx = f64::from(tx) * f64::from(smoothness);
        let sy = (f64::from(ty) * f64::from(smoothness)) as f32;
        ball_dir.x = (sx + f64::from(rx)) as f32;
        ball_dir.y = (f64::from(sy) + ry) as f32;
        normalize_2d(ball_dir);
    }

    let impact_speed = (f64::from(proj) * f64::from(*ball_speed)) as f32;
    let new_speed_d =
        f64::from(*ball_speed) - (1.0 - f64::from(elasticity)) * f64::from(impact_speed);
    *ball_speed = new_speed_d as f32;

    if impact_speed >= threshold {
        ball_dir.x =
            (new_speed_d * f64::from(ball_dir.x) + f64::from(normal.x) * f64::from(boost)) as f32;
        ball_dir.y =
            (new_speed_d * f64::from(ball_dir.y) + f64::from(normal.y) * f64::from(boost)) as f32;
        *ball_speed = normalize_2d(ball_dir);
    }

    impact_speed
}

/// `0x01016B27`: `pb_find_closest_edge`
/// Liefert `Some(((plane_idx, vertex_a), (plane_idx, vertex_b)))` mit `vertex` ∈ `{0, 1, 2}` für `v1, v2, v3`.
pub fn find_closest_edge(
    planes: &[RampPlaneVertices],
    wall: WallSegment,
) -> Option<((usize, usize), (usize, usize))> {
    if planes.is_empty() {
        return None;
    }

    let pt0 = Vec3 {
        x: wall.x0,
        y: wall.y0,
        z: 0.0,
    };
    let pt1 = Vec3 {
        x: wall.x1,
        y: wall.y1,
        z: 0.0,
    };
    let mut best_dist = NO_HIT_DIST;
    let mut out = None;

    for (i, plane) in planes.iter().enumerate() {
        let v1 = Vec3 {
            x: plane.v1.x,
            y: plane.v1.y,
            z: 0.0,
        };
        let v2 = Vec3 {
            x: plane.v2.x,
            y: plane.v2.y,
            z: 0.0,
        };
        let v3 = Vec3 {
            x: plane.v3.x,
            y: plane.v3.y,
            z: 0.0,
        };

        let mut d1 = distance(&pt0, &v1);
        let mut d = f64::from(distance(&pt1, &v2)) + f64::from(d1);
        if d < f64::from(best_dist) {
            best_dist = d as f32;
            out = Some(((i, 0), (i, 1)));
        }

        d1 = distance(&pt1, &v3);
        d = f64::from(distance(&pt0, &v2)) + f64::from(d1);
        if d < f64::from(best_dist) {
            best_dist = d as f32;
            out = Some(((i, 1), (i, 2)));
        }

        d1 = distance(&pt0, &v3);
        d = f64::from(distance(&pt1, &v1)) + f64::from(d1);
        if d < f64::from(best_dist) {
            best_dist = d as f32;
            out = Some(((i, 2), (i, 0)));
        }
    }

    out
}

/// `0x01015935`: `pb_throw_ball`
// 1:1-Signatur zu C `pb_throw_ball` (TBall-Felder einzeln vor E4).
#[allow(clippy::too_many_arguments)]
pub fn throw_ball(
    ball_collision_flag: &mut bool,
    ball_dir: &mut Vec3,
    ball_speed: &mut f32,
    angle_mult: Vec3,
    angle_range: f32,
    speed_mult1: f32,
    speed_mult2: f32,
    rng: &mut MsvcRng,
) {
    *ball_collision_flag = false;
    *ball_dir = angle_mult;

    let r1 = f64::from(rng.next_i32()) * INV_RAND_MAX;
    let rot_angle = ((1.0 - (r1 + r1)) * f64::from(angle_range)) as f32;
    rotate_vector(ball_dir, rot_angle);

    let r2 = f64::from(rng.next_i32()) * INV_RAND_MAX;
    let speed_delta = (1.0 - (r2 + r2)) * (f64::from(speed_mult1) * f64::from(speed_mult2));
    *ball_speed = (speed_delta + f64::from(speed_mult1)) as f32;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::line_init;
    use crate::testutil::vectors::parse;

    const VEC: &str = include_str!("../../../../tests/vectors/physics_helpers.vec");

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn physics_helpers_match_all_c_vectors_bit_exact() {
        let lines = parse("physics_helpers.vec", VEC).unwrap();
        let mut rng = MsvcRng::new(0x1234_5678);
        let (mut c_vswap, mut c_df, mut c_bc, mut c_ce, mut c_tb) = (0, 0, 0, 0, 0);

        for rec in &lines {
            match rec.func.as_str() {
                "vswap" => {
                    let av = rec.bits32("a");
                    let bv = rec.bits32("b");
                    let mut a = Vec3 {
                        x: f32::from_bits(av[0]),
                        y: f32::from_bits(av[1]),
                        z: f32::from_bits(av[2]),
                    };
                    let mut b = Vec3 {
                        x: f32::from_bits(bv[0]),
                        y: f32::from_bits(bv[1]),
                        z: f32::from_bits(bv[2]),
                    };
                    vswap(&mut a, &mut b);
                    let oa = rec.bits32("oa");
                    let ob = rec.bits32("ob");
                    assert_eq!([a.x.to_bits(), a.y.to_bits(), a.z.to_bits()], oa.as_slice());
                    assert_eq!([b.x.to_bits(), b.y.to_bits(), b.z.to_bits()], ob.as_slice());
                    c_vswap += 1;
                }
                "dist_flip" => {
                    let cbv = rec.bits32("cb");
                    let ctv = rec.bits32("ct");
                    let r1v = rec.bits32("r1");
                    let cb = Circle {
                        center: Vec3 {
                            x: f32::from_bits(cbv[0]),
                            y: f32::from_bits(cbv[1]),
                            z: 0.0,
                        },
                        radius_sq: f32::from_bits(cbv[2]),
                    };
                    let ct = Circle {
                        center: Vec3 {
                            x: f32::from_bits(ctv[0]),
                            y: f32::from_bits(ctv[1]),
                            z: 0.0,
                        },
                        radius_sq: f32::from_bits(ctv[2]),
                    };
                    let rb = f64::from(cb.radius_sq).sqrt() as f32;
                    let rt = f64::from(ct.radius_sq).sqrt() as f32;
                    let mut la = Line::default();
                    let mut lb = Line::default();
                    line_init(&mut la, cb.center.x, cb.center.y + rb, ct.center.x, ct.center.y + rt);
                    line_init(&mut lb, ct.center.x, ct.center.y - rt, cb.center.x, cb.center.y - rb);
                    let mut fl = FlipperScratch {
                        circle_base: &cb,
                        circle_t1: &ct,
                        line_a: &mut la,
                        line_b: &mut lb,
                    };
                    let ray1 = Ray {
                        origin: Vec3 {
                            x: f32::from_bits(r1v[0]),
                            y: f32::from_bits(r1v[1]),
                            z: 0.0,
                        },
                        direction: Vec3 {
                            x: f32::from_bits(r1v[2]),
                            y: f32::from_bits(r1v[3]),
                            z: 0.0,
                        },
                        max_distance: f32::from_bits(r1v[4]),
                        ..Ray::default()
                    };
                    let mut ray2 = Ray::default();
                    let d = distance_to_flipper(&mut fl, &ray1, Some(&mut ray2));
                    assert_eq!(d.to_bits(), rec.bits32("d")[0], "line {} d", rec.line);
                    let r2o = rec.bits32("r2o");
                    let r2d = rec.bits32("r2d");
                    assert_eq!(ray2.origin.x.to_bits(), r2o[0], "line {} r2ox", rec.line);
                    assert_eq!(ray2.origin.y.to_bits(), r2o[1], "line {} r2oy", rec.line);
                    assert_eq!(ray2.direction.x.to_bits(), r2d[0], "line {} r2dx", rec.line);
                    assert_eq!(ray2.direction.y.to_bits(), r2d[1], "line {} r2dy", rec.line);
                    c_df += 1;
                }
                "basic_col" => {
                    let idir = rec.bits32("idir");
                    let np = rec.bits32("np");
                    let n = rec.bits32("n");
                    let p = rec.bits32("p");
                    let mut bpos = Vec3::default();
                    let mut bdir = Vec3 {
                        x: f32::from_bits(idir[0]),
                        y: f32::from_bits(idir[1]),
                        z: 0.0,
                    };
                    let mut bspd = f32::from_bits(rec.bits32("ispd")[0]);
                    let imp = basic_collision(
                        &mut bpos,
                        &mut bdir,
                        &mut bspd,
                        Vec3 {
                            x: f32::from_bits(np[0]),
                            y: f32::from_bits(np[1]),
                            z: 0.0,
                        },
                        Vec3 {
                            x: f32::from_bits(n[0]),
                            y: f32::from_bits(n[1]),
                            z: 0.0,
                        },
                        f32::from_bits(p[0]),
                        f32::from_bits(p[1]),
                        f32::from_bits(p[2]),
                        f32::from_bits(p[3]),
                    );
                    assert_eq!(imp.to_bits(), rec.bits32("imp")[0], "line {} imp", rec.line);
                    assert_eq!(
                        [bpos.x.to_bits(), bpos.y.to_bits()],
                        rec.bits32("op").as_slice()
                    );
                    assert_eq!(
                        [bdir.x.to_bits(), bdir.y.to_bits()],
                        rec.bits32("odir").as_slice(),
                        "line {} odir",
                        rec.line
                    );
                    assert_eq!(bspd.to_bits(), rec.bits32("ospd")[0], "line {} ospd", rec.line);
                    c_bc += 1;
                }
                "closest" => {
                    let cnt = rec.bits32("cnt")[0] as usize;
                    let w = rec.bits32("w");
                    let v = rec.bits32("v");
                    let mut planes = Vec::with_capacity(cnt);
                    for k in 0..cnt {
                        let o = k * 6;
                        planes.push(RampPlaneVertices {
                            v1: Vec2 {
                                x: f32::from_bits(v[o]),
                                y: f32::from_bits(v[o + 1]),
                            },
                            v2: Vec2 {
                                x: f32::from_bits(v[o + 2]),
                                y: f32::from_bits(v[o + 3]),
                            },
                            v3: Vec2 {
                                x: f32::from_bits(v[o + 4]),
                                y: f32::from_bits(v[o + 5]),
                            },
                        });
                    }
                    let wall = WallSegment {
                        x0: f32::from_bits(w[0]),
                        y0: f32::from_bits(w[1]),
                        x1: f32::from_bits(w[2]),
                        y1: f32::from_bits(w[3]),
                    };
                    let got = find_closest_edge(&planes, wall).unwrap();
                    let out = rec.bits32("out");
                    assert_eq!((got.0.0 * 3 + got.0.1) as u32, out[0], "line {}", rec.line);
                    assert_eq!((got.1.0 * 3 + got.1.1) as u32, out[1], "line {}", rec.line);
                    c_ce += 1;
                }
                "throw" => {
                    let am = rec.bits32("am");
                    let sm = rec.bits32("sm");
                    let mut flag = true;
                    let mut dir = Vec3::default();
                    let mut spd = 0.0;
                    throw_ball(
                        &mut flag,
                        &mut dir,
                        &mut spd,
                        Vec3 {
                            x: f32::from_bits(am[0]),
                            y: f32::from_bits(am[1]),
                            z: 0.0,
                        },
                        f32::from_bits(rec.bits32("ar")[0]),
                        f32::from_bits(sm[0]),
                        f32::from_bits(sm[1]),
                        &mut rng,
                    );
                    assert!(!flag);
                    assert_eq!(
                        [dir.x.to_bits(), dir.y.to_bits()],
                        rec.bits32("odir").as_slice(),
                        "line {} odir",
                        rec.line
                    );
                    assert_eq!(spd.to_bits(), rec.bits32("ospd")[0], "line {} ospd", rec.line);
                    assert_eq!(rng.calls() as u32, rec.bits32("rngc")[0]);
                    c_tb += 1;
                }
                other => panic!("unbekanntes op: {other}"),
            }
        }
        assert_eq!((c_vswap, c_df, c_bc, c_ce, c_tb), (500, 500, 600, 500, 500));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn distance_to_flipper_compares_unrounded_f64() {
        // line_a geht durch (2.0, 0.0) mit geneigter Normale (perp.y != 0) -> d_line = 2.0.
        // circle_base bei (3.0, 0.0), r^2 = 0x3F80_0001 -> d_circle = 1.999999940395357 < 2.0 (f64),
        // rundet aber als f32 exakt auf 2.0. Nur der ungerundete f64-Vergleich wählt circle_base (dir.y == 0).
        let cb = Circle {
            center: Vec3 { x: 3.0, y: 0.0, z: 0.0 },
            radius_sq: f32::from_bits(0x3F80_0001),
        };
        let ct = Circle {
            center: Vec3 { x: 10.0, y: 0.0, z: 0.0 },
            radius_sq: 1.0,
        };
        let mut la = Line::from_endpoints(1.9, 5.0, 2.1, -5.0);
        let mut lb = Line::from_endpoints(10.0, 5.0, 10.0, -5.0);
        let mut fl = FlipperScratch {
            circle_base: &cb,
            circle_t1: &ct,
            line_a: &mut la,
            line_b: &mut lb,
        };
        let ray = Ray {
            origin: Vec3 { x: 0.0, y: 0.0, z: 0.0 },
            direction: Vec3 { x: 1.0, y: 0.0, z: 0.0 },
            max_distance: 20.0,
            ..Ray::default()
        };
        let mut hit_ray = Ray::default();
        let d = distance_to_flipper(&mut fl, &ray, Some(&mut hit_ray));
        assert_eq!(d.to_bits(), 2.0_f32.to_bits());
        assert_eq!(hit_ray.direction.x.to_bits(), (-1.0_f32).to_bits());
        assert_eq!(hit_ray.direction.y.to_bits(), 0.0_f32.to_bits());
    }
}
