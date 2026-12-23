//! Reine Geometrie-, Vektor-, Matrix-, Projektions- und Clipping-Funktionen.
//!
//! 1:1-Port von `maths.c` (Schritt B1).
//! Fließkomma-Reihenfolge und `f32`/`f64`-Typen entsprechen exakt der C-Referenz,
//! um bitgleiche Ergebnisse nativ und auf `wasm32-unknown-unknown` sicherzustellen.
//! Transzendente Funktionen (`sin`, `cos`, `acos`) laufen über `libm` statt über
//! plattformabhängige OS-Mathematikbibliotheken.

/// Abstandswert bei fehlendem Schnittpunkt (`PB_NO_HIT_DIST`).
pub const NO_HIT_DIST: f32 = 1_000_000_000.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IntVec2 {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Matrix4 {
    pub row: [[f32; 4]; 4],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Circle {
    pub center: Vec3,
    pub radius_sq: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
    pub max_distance: f32,
    pub min_distance: f32,
    pub time_now: f32,
    pub time_delta: f32,
    pub field_flag: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Line {
    pub perpendicular_c: Vec3,
    pub direction: Vec3,
    pub pre_comp1: f32,
    pub min_x: f32,
    pub max_x: f32,
    pub ray_intersect: Vec3,
}

impl Line {
    /// Initialisiert eine Linie aus zwei Endpunkten (entspricht `pb_line_init` auf nullierter Struktur).
    pub fn from_endpoints(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        let mut line = Self::default();
        line_init(&mut line, x0, y0, x1, y1);
        line
    }
}

// ============================================================================
// Transzendente Helfer (deterministisch über libm)
// ============================================================================

#[inline]
pub fn sin_f64(x: f64) -> f64 {
    libm::sin(x)
}

#[inline]
pub fn cos_f64(x: f64) -> f64 {
    libm::cos(x)
}

#[inline]
pub fn acos_f64(x: f64) -> f64 {
    libm::acos(x)
}

// ============================================================================
// geometry.obj
// ============================================================================

/// `0x01008AE9`: `pb_normalize_2d`
pub fn normalize_2d(vec: &mut Vec3) -> f32 {
    let x = f64::from(vec.x);
    let y = f64::from(vec.y);
    let len = (x * x + y * y).sqrt();
    if len != 0.0 {
        let inv = 1.0 / len;
        vec.x = (inv * x) as f32;
        vec.y = (inv * y) as f32;
    }
    len as f32
}

/// `0x01008B34`: `pb_ray_intersect_circle_d` (ungerundetes `f64`-Ergebnis wie x87 `st0`).
pub fn ray_intersect_circle_d(ray: &Ray, circle: &Circle) -> f64 {
    let dx = circle.center.x - ray.origin.x;
    let dy = circle.center.y - ray.origin.y;
    // x87-Original: `dy` wird gerundet gespeichert, das erste Produkt nutzt aber
    // den ungerundeten `f64`-Wert; die Abstandsquadrate nutzen wieder `dx`/`dy`.
    let dy_exact = f64::from(circle.center.y) - f64::from(ray.origin.y);
    let proj = dy_exact * f64::from(ray.direction.y) + f64::from(dx) * f64::from(ray.direction.x);
    if proj < 0.0 {
        return f64::from(NO_HIT_DIST);
    }

    let dist_sq = f64::from(dy) * f64::from(dy) + f64::from(dx) * f64::from(dx);
    let radius_sq = f64::from(circle.radius_sq);
    if dist_sq < radius_sq {
        let disc = radius_sq - dist_sq + proj * proj;
        return proj - disc.sqrt();
    }

    let disc = radius_sq - dist_sq + proj * proj;
    if disc < 0.0 {
        return f64::from(NO_HIT_DIST);
    }
    let t = proj - disc.sqrt();
    if t < 0.0 || t > f64::from(ray.max_distance) {
        return f64::from(NO_HIT_DIST);
    }
    t
}

/// `0x01008B34`: `pb_ray_intersect_circle`
pub fn ray_intersect_circle(ray: &Ray, circle: &Circle) -> f32 {
    ray_intersect_circle_d(ray, circle) as f32
}

/// `0x01008BEB`: `pb_line_init`
pub fn line_init(line: &mut Line, x0: f32, y0: f32, x1: f32, y1: f32) {
    line.direction.x = x1 - x0;
    line.direction.y = y1 - y0;
    normalize_2d(&mut line.direction);

    line.perpendicular_c.x = line.direction.y;
    line.perpendicular_c.y = -line.direction.x;
    line.pre_comp1 = (-(f64::from(line.perpendicular_c.x) * f64::from(x0))
        - (f64::from(line.perpendicular_c.y) * f64::from(y0))) as f32;

    let dx = f64::from(line.direction.x);
    if dx < 1e-9 && dx > -1e-9 {
        line.direction.x = 0.0;
        if y0 < y1 {
            line.min_x = y0;
            line.max_x = y1;
        } else {
            line.min_x = y1;
            line.max_x = y0;
        }
    } else if x0 < x1 {
        line.min_x = x0;
        line.max_x = x1;
    } else {
        line.min_x = x1;
        line.max_x = x0;
    }
}

/// `0x01008C8F`: `pb_ray_intersect_line_d` (ungerundetes `f64`-Ergebnis wie x87 `st0`).
pub fn ray_intersect_line_d(ray: &Ray, line: &mut Line) -> f64 {
    let denom = f64::from(line.perpendicular_c.y) * f64::from(ray.direction.y)
        + f64::from(line.perpendicular_c.x) * f64::from(ray.direction.x);
    if denom >= 0.0 {
        return f64::from(NO_HIT_DIST);
    }

    let num = f64::from(ray.origin.x) * f64::from(line.perpendicular_c.x)
        + f64::from(ray.origin.y) * f64::from(line.perpendicular_c.y)
        + f64::from(line.pre_comp1);
    let t = -(num / denom);
    if t < -f64::from(ray.min_distance) || t > f64::from(ray.max_distance) {
        return f64::from(NO_HIT_DIST);
    }

    let ix = t * f64::from(ray.direction.x) + f64::from(ray.origin.x);
    let iy = t * f64::from(ray.direction.y) + f64::from(ray.origin.y);
    line.ray_intersect.x = ix as f32;
    line.ray_intersect.y = iy as f32;

    if f64::from(line.direction.x) == 0.0 {
        if iy < f64::from(line.min_x) || iy > f64::from(line.max_x) {
            return f64::from(NO_HIT_DIST);
        }
    } else if line.min_x > line.ray_intersect.x || line.ray_intersect.x > line.max_x {
        return f64::from(NO_HIT_DIST);
    }
    t
}

/// `0x01008C8F`: `pb_ray_intersect_line`
pub fn ray_intersect_line(ray: &Ray, line: &mut Line) -> f32 {
    ray_intersect_line_d(ray, line) as f32
}

// ============================================================================
// matrix.obj / matmul.obj
// ============================================================================

/// `0x01008DFF`: `pb_magnitude`
pub fn magnitude(vec: &Vec3) -> f32 {
    let x = f64::from(vec.x);
    let y = f64::from(vec.y);
    let z = f64::from(vec.z);
    let sq = x * x + y * y + z * z;
    if sq == 0.0 {
        return 0.0;
    }
    sq.sqrt() as f32
}

/// `0x01008DB8`: `pb_cross`
pub fn cross(v1: &Vec3, v2: &Vec3) -> Vec3 {
    let (x1, y1, z1) = (f64::from(v1.x), f64::from(v1.y), f64::from(v1.z));
    let (x2, y2, z2) = (f64::from(v2.x), f64::from(v2.y), f64::from(v2.z));
    Vec3 {
        x: (y1 * z2 - z1 * y2) as f32,
        y: (-(x1 * z2 - z1 * x2)) as f32,
        z: (x1 * y2 - y1 * x2) as f32,
    }
}

/// `0x01008D4E`: `pb_proj_matrix_vector_multiply`
pub fn proj_matrix_vector_multiply(mat: &Matrix4, v: &Vec3) -> Vec3 {
    let (x, y, z) = (f64::from(v.x), f64::from(v.y), f64::from(v.z));
    Vec3 {
        x: (f64::from(mat.row[0][2]) * z
            + f64::from(mat.row[0][1]) * y
            + f64::from(mat.row[0][0]) * x
            + f64::from(mat.row[0][3])) as f32,
        y: (f64::from(mat.row[1][2]) * z
            + f64::from(mat.row[1][1]) * y
            + f64::from(mat.row[1][0]) * x
            + f64::from(mat.row[1][3])) as f32,
        z: (f64::from(mat.row[2][2]) * z
            + f64::from(mat.row[2][1]) * y
            + f64::from(mat.row[2][0]) * x
            + f64::from(mat.row[2][3])) as f32,
    }
}

// ============================================================================
// proj.obj
// ============================================================================

/// `0x01008E4B`: `pb_proj_init`
pub fn proj_init(src_mat: &Matrix4, d: f32, center_x: f32, center_y: f32) -> (Matrix4, f32, f32, f32) {
    let mut proj_mat = *src_mat;
    proj_mat.row[3] = [0.0, 0.0, 0.0, 1.0];
    (proj_mat, d, center_x, center_y)
}

/// `0x01008EBA`: `pb_proj_recenter`
pub fn proj_recenter(cx: &mut f32, cy: &mut f32, center_x: f32, center_y: f32) {
    *cx = center_x;
    *cy = center_y;
}

/// `0x01008ED8`: `pb_proj_z_distance`
pub fn proj_z_distance(proj_mat: &Matrix4, vec: &Vec3) -> f32 {
    let tmp = proj_matrix_vector_multiply(proj_mat, vec);
    magnitude(&tmp)
}

/// `0x01008F03`: `pb_proj_xform_to_2d`
pub fn proj_xform_to_2d(
    proj_mat: &Matrix4,
    proj_d: f32,
    cx: f32,
    cy: f32,
    vec: &Vec3,
    out: &mut IntVec2,
) -> f32 {
    let tmp = proj_matrix_vector_multiply(proj_mat, vec);
    let scale = if f64::from(tmp.z) == 0.0 {
        999_999.875
    } else {
        f64::from(proj_d) / f64::from(tmp.z)
    };
    out.x = (f64::from(tmp.x) * scale + f64::from(cx)) as i32;
    out.y = (f64::from(tmp.y) * scale + f64::from(cy)) as i32;
    1.0
}

// ============================================================================
// vector.obj
// ============================================================================

/// `0x0101CB8E`: `pb_vector_add` (nur X und Y, wie Original).
pub fn vector_add(dst: &mut Vec3, src: &Vec3) {
    dst.x = (f64::from(dst.x) + f64::from(src.x)) as f32;
    dst.y = (f64::from(src.y) + f64::from(dst.y)) as f32;
}

/// `0x0101CBB1`: `pb_rotate_pt`
pub fn rotate_pt(pt: &mut Vec3, sin_a: f32, cos_a: f32, origin: &Vec3) {
    let dx = f64::from(pt.x) - f64::from(origin.x);
    let dy = f64::from(pt.y) - f64::from(origin.y);
    let s = f64::from(sin_a);
    let c = f64::from(cos_a);
    pt.x = (dx * c - dy * s + f64::from(origin.x)) as f32;
    pt.y = (dx * s + dy * c + f64::from(origin.y)) as f32;
}

/// `0x0101CBF5`: `pb_distance`
pub fn distance(v1: &Vec3, v2: &Vec3) -> f32 {
    let dx = f64::from(v1.x) - f64::from(v2.x);
    let dy = f64::from(v1.y) - f64::from(v2.y);
    (dy * dy + dx * dx).sqrt() as f32
}

/// `0x0101CC23`: `pb_distance_squared`
pub fn distance_squared(v1: Vec3, v2: Vec3) -> f32 {
    let dx = f64::from(v1.x) - f64::from(v2.x);
    let dy = f64::from(v1.y) - f64::from(v2.y);
    (dy * dy + dx * dx) as f32
}

/// `0x0101CC4B`: `pb_dot_product_d`
pub fn dot_product_d(v1: &Vec3, v2: &Vec3) -> f64 {
    f64::from(v1.y) * f64::from(v2.y) + f64::from(v1.x) * f64::from(v2.x)
}

/// `0x0101CC4B`: `pb_dot_product`
pub fn dot_product(v1: &Vec3, v2: &Vec3) -> f32 {
    dot_product_d(v1, v2) as f32
}

/// `0x0101CC6B`: `pb_sin_cos`
pub fn sin_cos(angle: f32) -> (f32, f32) {
    let a = f64::from(angle);
    (sin_f64(a) as f32, cos_f64(a) as f32)
}

/// `0x0101CCF3`: `pb_rotate_vector`
/// Bewahrt die exakte Original-Reihenfolge (bereits aktualisiertes `nx` fließt in `Y` ein).
pub fn rotate_vector(vec: &mut Vec3, angle: f32) {
    let a = f64::from(angle);
    let s = sin_f64(a);
    let c = cos_f64(a);
    let nx = c * f64::from(vec.x) - s * f64::from(vec.y);
    vec.x = nx as f32;
    vec.y = (nx * s + c * f64::from(vec.y)) as f32;
}

// ============================================================================
// clip.obj
// ============================================================================

/// `0x0100400B`: `pb_rectangle_clip`
pub fn rectangle_clip(r1: &Rect, r2: &Rect) -> Option<Rect> {
    let mut x1 = r1.x;
    let mut y1 = r1.y;
    let mut w1 = r1.width;
    let mut h1 = r1.height;

    let r2_right = r2.x + r2.width;
    let r2_bottom = r2.y + r2.height;

    if x1 + w1 < r2.x || x1 >= r2_right || y1 + h1 < r2.y || y1 >= r2_bottom {
        return None;
    }

    if x1 < r2.x {
        w1 += x1 - r2.x;
        x1 = r2.x;
    }
    if x1 + w1 > r2_right {
        w1 = r2_right - x1;
    }

    if y1 < r2.y {
        h1 += y1 - r2.y;
        y1 = r2.y;
    }
    if y1 + h1 > r2_bottom {
        h1 = r2_bottom - y1;
    }

    if w1 == 0 || h1 == 0 {
        return None;
    }
    Some(Rect { x: x1, y: y1, width: w1, height: h1 })
}

/// `0x010040C2`: `pb_enclosing_box`
pub fn enclosing_box(r1: &Rect, r2: &Rect) -> Rect {
    let mut x = r1.x;
    let mut y = r1.y;
    let mut w = r1.width;
    let mut h = r1.height;

    if r2.x < x {
        w += x - r2.x;
        x = r2.x;
    }
    if r2.y < y {
        h += y - r2.y;
        y = r2.y;
    }
    if r2.x + r2.width > x + w {
        w = r2.x + r2.width - x;
    }
    if r2.y + r2.height > y + h {
        h = r2.y + r2.height - y;
    }

    Rect { x, y, width: w, height: h }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::{VecLine, assert_bits_eq, assert_bits_eq64, parse};

    const MATHS_VEC: &str = include_str!("../../../tests/vectors/maths.vec");

    fn vec3_from(s: &[f32]) -> Vec3 {
        Vec3 { x: s[0], y: s[1], z: s[2] }
    }

    fn mat_from(s: &[f32]) -> Matrix4 {
        let mut row = [[0.0; 4]; 4];
        for r in 0..4 {
            for c in 0..4 {
                row[r][c] = s[r * 4 + c];
            }
        }
        Matrix4 { row }
    }

    fn line_from(s: &[f32]) -> Line {
        Line {
            perpendicular_c: Vec3 { x: s[0], y: s[1], z: s[2] },
            direction: Vec3 { x: s[3], y: s[4], z: s[5] },
            pre_comp1: s[6],
            min_x: s[7],
            max_x: s[8],
            ray_intersect: Vec3 { x: s[9], y: s[10], z: s[11] },
        }
    }

    fn ray_from(s: &[f32]) -> Ray {
        Ray {
            origin: Vec3 { x: s[0], y: s[1], z: 0.0 },
            direction: Vec3 { x: s[2], y: s[3], z: 0.0 },
            max_distance: s[4],
            min_distance: s[5],
            time_now: 0.0,
            time_delta: 0.0,
            field_flag: 0,
        }
    }

    fn rect_from(bits: &[u32]) -> Rect {
        Rect {
            x: bits[0] as i32,
            y: bits[1] as i32,
            width: bits[2] as i32,
            height: bits[3] as i32,
        }
    }

    fn assert_vec3(rec: &VecLine, key: &str, v: Vec3) {
        assert_bits_eq!(rec, key, 0, v.x);
        assert_bits_eq!(rec, key, 1, v.y);
        assert_bits_eq!(rec, key, 2, v.z);
    }

    fn assert_mat(rec: &VecLine, key: &str, m: &Matrix4) {
        for r in 0..4 {
            for c in 0..4 {
                assert_bits_eq!(rec, key, r * 4 + c, m.row[r][c]);
            }
        }
    }

    fn assert_line(rec: &VecLine, key: &str, l: &Line) {
        assert_bits_eq!(rec, key, 0, l.perpendicular_c.x);
        assert_bits_eq!(rec, key, 1, l.perpendicular_c.y);
        assert_bits_eq!(rec, key, 2, l.perpendicular_c.z);
        assert_bits_eq!(rec, key, 3, l.direction.x);
        assert_bits_eq!(rec, key, 4, l.direction.y);
        assert_bits_eq!(rec, key, 5, l.direction.z);
        assert_bits_eq!(rec, key, 6, l.pre_comp1);
        assert_bits_eq!(rec, key, 7, l.min_x);
        assert_bits_eq!(rec, key, 8, l.max_x);
        assert_bits_eq!(rec, key, 9, l.ray_intersect.x);
        assert_bits_eq!(rec, key, 10, l.ray_intersect.y);
        assert_bits_eq!(rec, key, 11, l.ray_intersect.z);
    }

    fn assert_rect(rec: &VecLine, key: &str, r: Rect) {
        let want = rec.bits32(key);
        assert_eq!(r.x as u32, want[0], "{}:{} {} {}[0]", rec.source, rec.line, rec.func, key);
        assert_eq!(r.y as u32, want[1], "{}:{} {} {}[1]", rec.source, rec.line, rec.func, key);
        assert_eq!(r.width as u32, want[2], "{}:{} {} {}[2]", rec.source, rec.line, rec.func, key);
        assert_eq!(r.height as u32, want[3], "{}:{} {} {}[3]", rec.source, rec.line, rec.func, key);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn all_maths_vectors_match_bitwise() {
        let lines = parse("maths.vec", MATHS_VEC).unwrap();
        let mut counts = [0usize; 22];

        let mut trig_sin_mismatches = 0usize;
        let mut trig_cos_mismatches = 0usize;
        let mut acos_mismatches = 0usize;

        for rec in &lines {
            match rec.func.as_str() {
                "pb_magnitude" => {
                    counts[0] += 1;
                    let v = vec3_from(&rec.f32s("in"));
                    assert_bits_eq!(rec, "ret", 0, magnitude(&v));
                }
                "pb_normalize_2d" => {
                    counts[1] += 1;
                    let mut v = vec3_from(&rec.f32s("in"));
                    let ret = normalize_2d(&mut v);
                    assert_vec3(rec, "out", v);
                    assert_bits_eq!(rec, "ret", 0, ret);
                }
                "pb_ray_intersect_circle" => {
                    counts[2] += 1;
                    let ray = ray_from(&rec.f32s("ray"));
                    let cf = rec.f32s("circ");
                    let circle = Circle { center: Vec3 { x: cf[0], y: cf[1], z: 0.0 }, radius_sq: cf[2] };
                    assert_bits_eq64!(rec, "ret_d", 0, ray_intersect_circle_d(&ray, &circle));
                    assert_bits_eq!(rec, "ret", 0, ray_intersect_circle(&ray, &circle));
                }
                "pb_line_init" => {
                    counts[3] += 1;
                    let inp = rec.f32s("in");
                    let line = Line::from_endpoints(inp[0], inp[1], inp[2], inp[3]);
                    assert_line(rec, "out", &line);
                }
                "pb_ray_intersect_line" => {
                    counts[4] += 1;
                    let ray = ray_from(&rec.f32s("ray"));
                    let mut line_d = line_from(&rec.f32s("line"));
                    let mut line_f = line_d;
                    let ret_d = ray_intersect_line_d(&ray, &mut line_d);
                    let ret_f = ray_intersect_line(&ray, &mut line_f);
                    assert_bits_eq!(rec, "ix", 0, line_d.ray_intersect.x);
                    assert_bits_eq!(rec, "ix", 1, line_d.ray_intersect.y);
                    assert_bits_eq64!(rec, "ret_d", 0, ret_d);
                    assert_bits_eq!(rec, "ret", 0, ret_f);
                }
                "pb_cross" => {
                    counts[5] += 1;
                    let v1 = vec3_from(&rec.f32s("v1"));
                    let v2 = vec3_from(&rec.f32s("v2"));
                    assert_vec3(rec, "out", cross(&v1, &v2));
                }
                "pb_proj_matrix_vector_multiply" => {
                    counts[6] += 1;
                    let m = mat_from(&rec.f32s("m"));
                    let v = vec3_from(&rec.f32s("v"));
                    assert_vec3(rec, "out", proj_matrix_vector_multiply(&m, &v));
                }
                "pb_proj_init" => {
                    counts[7] += 1;
                    let src = mat_from(&rec.f32s("src"));
                    let inp = rec.f32s("in");
                    let (dst, d, cx, cy) = proj_init(&src, inp[0], inp[1], inp[2]);
                    assert_mat(rec, "dst", &dst);
                    assert_bits_eq!(rec, "out", 0, d);
                    assert_bits_eq!(rec, "out", 1, cx);
                    assert_bits_eq!(rec, "out", 2, cy);
                }
                "pb_proj_recenter" => {
                    counts[8] += 1;
                    let inp = rec.f32s("in");
                    let (mut cx, mut cy) = (0.0, 0.0);
                    proj_recenter(&mut cx, &mut cy, inp[0], inp[1]);
                    assert_bits_eq!(rec, "out", 0, cx);
                    assert_bits_eq!(rec, "out", 1, cy);
                }
                "pb_proj_z_distance" => {
                    counts[9] += 1;
                    let m = mat_from(&rec.f32s("m"));
                    let v = vec3_from(&rec.f32s("v"));
                    assert_bits_eq!(rec, "ret", 0, proj_z_distance(&m, &v));
                }
                "pb_proj_xform_to_2d" => {
                    counts[10] += 1;
                    let m = mat_from(&rec.f32s("m"));
                    let p = rec.f32s("params");
                    let v = vec3_from(&rec.f32s("v"));
                    let mut out = IntVec2::default();
                    let ret = proj_xform_to_2d(&m, p[0], p[1], p[2], &v, &mut out);
                    let want = rec.bits32("out");
                    assert_eq!(out.x as u32, want[0], "{}:{} out.x", rec.source, rec.line);
                    assert_eq!(out.y as u32, want[1], "{}:{} out.y", rec.source, rec.line);
                    assert_bits_eq!(rec, "ret", 0, ret);
                }
                "pb_vector_add" => {
                    counts[11] += 1;
                    let mut dst = vec3_from(&rec.f32s("dst"));
                    let src = vec3_from(&rec.f32s("src"));
                    vector_add(&mut dst, &src);
                    assert_vec3(rec, "out", dst);
                }
                "pb_rotate_pt" => {
                    counts[12] += 1;
                    let mut pt = vec3_from(&rec.f32s("pt"));
                    let sc = rec.f32s("sc");
                    let org = vec3_from(&rec.f32s("org"));
                    rotate_pt(&mut pt, sc[0], sc[1], &org);
                    assert_vec3(rec, "out", pt);
                }
                "pb_distance" => {
                    counts[13] += 1;
                    let v1 = vec3_from(&rec.f32s("v1"));
                    let v2 = vec3_from(&rec.f32s("v2"));
                    assert_bits_eq!(rec, "ret", 0, distance(&v1, &v2));
                }
                "pb_distance_squared" => {
                    counts[14] += 1;
                    let v1 = vec3_from(&rec.f32s("v1"));
                    let v2 = vec3_from(&rec.f32s("v2"));
                    assert_bits_eq!(rec, "ret", 0, distance_squared(v1, v2));
                }
                "pb_dot_product" => {
                    counts[15] += 1;
                    let v1 = vec3_from(&rec.f32s("v1"));
                    let v2 = vec3_from(&rec.f32s("v2"));
                    assert_bits_eq64!(rec, "ret_d", 0, dot_product_d(&v1, &v2));
                    assert_bits_eq!(rec, "ret", 0, dot_product(&v1, &v2));
                }
                "pb_sin_cos" => {
                    counts[16] += 1;
                    let a = rec.f32("in");
                    let (s, c) = sin_cos(a);
                    assert_bits_eq!(rec, "out", 0, s);
                    assert_bits_eq!(rec, "out", 1, c);
                }
                "trig_f64" => {
                    counts[17] += 1;
                    let a = rec.f64s("in")[0];
                    let gs = sin_f64(a);
                    let gc = cos_f64(a);
                    let ws = f64::from_bits(rec.bits64("out")[0]);
                    let wc = f64::from_bits(rec.bits64("out")[1]);
                    assert_eq!((gs as f32).to_bits(), (ws as f32).to_bits(), "{}:{} sin f32", rec.source, rec.line);
                    assert_eq!((gc as f32).to_bits(), (wc as f32).to_bits(), "{}:{} cos f32", rec.source, rec.line);
                    let ds = gs.to_bits().abs_diff(ws.to_bits());
                    let dc = gc.to_bits().abs_diff(wc.to_bits());
                    if ds != 0 {
                        trig_sin_mismatches += 1;
                        assert!(ds <= 1, "{}:{} sin ULP={ds}", rec.source, rec.line);
                    }
                    if dc != 0 {
                        trig_cos_mismatches += 1;
                        assert!(dc <= 1, "{}:{} cos ULP={dc}", rec.source, rec.line);
                    }
                }
                "acos_f64" => {
                    counts[18] += 1;
                    let x = rec.f64s("in")[0];
                    let ga = acos_f64(x);
                    let wa = f64::from_bits(rec.bits64("ret")[0]);
                    assert_eq!((ga as f32).to_bits(), (wa as f32).to_bits(), "{}:{} acos f32", rec.source, rec.line);
                    let da = ga.to_bits().abs_diff(wa.to_bits());
                    if da != 0 {
                        acos_mismatches += 1;
                        assert!(da <= 1, "{}:{} acos ULP={da}", rec.source, rec.line);
                    }
                }
                "pb_rotate_vector" => {
                    counts[19] += 1;
                    let mut v = vec3_from(&rec.f32s("v"));
                    let a = rec.f32("a");
                    rotate_vector(&mut v, a);
                    assert_vec3(rec, "out", v);
                }
                "pb_rectangle_clip" => {
                    counts[20] += 1;
                    let r1 = rect_from(&rec.bits32("r1"));
                    let r2 = rect_from(&rec.bits32("r2"));
                    let want_ret = rec.bits32("ret")[0];
                    let res = rectangle_clip(&r1, &r2);
                    if want_ret == 0 {
                        assert!(res.is_none(), "{}:{} erwartet None, ist {res:?}", rec.source, rec.line);
                    } else {
                        assert_rect(rec, "out", res.expect("erwartet Some(Rect)"));
                    }
                }
                "pb_enclosing_box" => {
                    counts[21] += 1;
                    let r1 = rect_from(&rec.bits32("r1"));
                    let r2 = rect_from(&rec.bits32("r2"));
                    assert_rect(rec, "out", enclosing_box(&r1, &r2));
                }
                other => panic!("unbekannte Vektorfunktion: {other}"),
            }
        }

        // libm 0.2.16 vs. MSVC UCRT: alle f32-Ausgaben (inkl. pb_sin_cos, pb_rotate_vector, acos as f32)
        // sind 100 % bitgleich; in f64 treten höchstens 1-ULP-Differenzen auf.
        assert_eq!(trig_sin_mismatches, 143, "erwartete libm/MSVC 1-ULP-Differenzen bei sin_f64");
        assert_eq!(trig_cos_mismatches, 189, "erwartete libm/MSVC 1-ULP-Differenzen bei cos_f64");
        assert_eq!(acos_mismatches, 13, "erwartete libm/MSVC 1-ULP-Differenzen bei acos_f64");
        assert_eq!(counts[0], 1000);
        assert_eq!(counts[1], 520);
        assert_eq!(counts[2], 550);
        assert_eq!(counts[3], 520);
        assert_eq!(counts[4], 550);
        assert_eq!(counts[5], 520);
        assert_eq!(counts[6], 520);
        assert_eq!(counts[7], 520);
        assert_eq!(counts[8], 520);
        assert_eq!(counts[9], 520);
        assert_eq!(counts[10], 520);
        assert_eq!(counts[11], 520);
        assert_eq!(counts[12], 520);
        assert_eq!(counts[13], 520);
        assert_eq!(counts[14], 520);
        assert_eq!(counts[15], 520);
        assert_eq!(counts[16], 10_000);
        assert_eq!(counts[17], 10_000);
        assert_eq!(counts[18], 1000);
        assert_eq!(counts[19], 1000);
        assert_eq!(counts[20], 520);
        assert_eq!(counts[21], 520);
    }
}
