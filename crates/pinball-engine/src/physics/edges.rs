//! Kanten, Geometrie-Primitive und räumliches 10×15-Kollisionsraster.
//!
//! 1:1-Port von `edges.c` (Schritt E1), vollständig ohne `unsafe`.
//! Alle `f64`-Zwischenrechnungen und x87-Rundungsstellen entsprechen exakt der C-Referenz.

use crate::math::{
    Circle, Line, NO_HIT_DIST, Ray, Vec3, distance_squared, line_init, normalize_2d,
    ray_intersect_circle, ray_intersect_circle_d, ray_intersect_line_d,
};
use crate::objlist::ObjList;

pub const GRID_MAX_X: i32 = 10;
pub const GRID_MAX_Y: i32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EdgeId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId(pub usize);

/// Basisdaten eines `TEdgeSegment` (`0x01015866`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeSegment {
    pub wall_obj: usize,
    pub active: bool,
    pub processed: bool,
    pub collision_group: u32,
}

impl EdgeSegment {
    /// `pb_tedgesegment_ctor`
    pub fn new(wall_obj: usize, active: bool, collision_group: u32) -> Self {
        Self {
            wall_obj,
            active,
            processed: false,
            collision_group,
        }
    }
}

/// `TCircle` (`edges.c:498-531`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircleEdge {
    pub base: EdgeSegment,
    pub circle: Circle,
}

impl CircleEdge {
    /// `0x01015898`: `pb_tcircle_ctor`
    pub fn new(
        wall_obj: usize,
        active: bool,
        collision_group: u32,
        center: Vec3,
        radius: f32,
    ) -> Self {
        Self {
            base: EdgeSegment::new(wall_obj, active, collision_group),
            circle: Circle {
                center,
                radius_sq: radius * radius,
            },
        }
    }

    /// `0x010158D6`: `pb_tcircle_find_collision_distance` (ungerundet `f64`).
    pub fn find_collision_distance(&self, ray: &Ray) -> f64 {
        ray_intersect_circle_d(ray, &self.circle)
    }

    /// `0x0101CB7C`: `pb_tcircle_place_in_grid`
    pub fn place_in_grid(&self, mgr: &mut EdgeManager, edge_id: EdgeId) {
        mgr.insert_circle(&self.circle, Some(edge_id), None);
    }

    /// `0x0101CC8D`: `pb_tcircle_edge_collision`
    pub fn edge_collision(
        &self,
        ball_pos: Vec3,
        ball_dir: Vec3,
        dist: f32,
    ) -> (Vec3, Vec3) {
        // x87-Original: Produkt + Summe in f64, einmal auf f32 gerundet.
        let pos = Vec3 {
            x: (f64::from(dist) * f64::from(ball_dir.x) + f64::from(ball_pos.x)) as f32,
            y: (f64::from(dist) * f64::from(ball_dir.y) + f64::from(ball_pos.y)) as f32,
            z: 0.0,
        };
        let mut normal = Vec3 {
            x: pos.x - self.circle.center.x,
            y: pos.y - self.circle.center.y,
            z: 0.0,
        };
        normalize_2d(&mut normal);
        (pos, normal)
    }
}

/// `TLine` (`edges.c:534-687`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineEdge {
    pub base: EdgeSegment,
    pub line: Line,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl LineEdge {
    /// `0x0101C6FD`: `pb_tline_ctor_xy`
    pub fn from_xy(
        wall_obj: usize,
        active: bool,
        collision_group: u32,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
    ) -> Self {
        let mut line = Line::default();
        line_init(&mut line, x0, y0, x1, y1);
        Self {
            base: EdgeSegment::new(wall_obj, active, collision_group),
            line,
            x0,
            y0,
            x1,
            y1,
        }
    }

    /// `0x0101C77E`: `pb_tline_ctor_vec`
    pub fn from_vec(
        wall_obj: usize,
        active: bool,
        collision_group: u32,
        p0: Vec3,
        p1: Vec3,
    ) -> Self {
        Self::from_xy(wall_obj, active, collision_group, p0.x, p0.y, p1.x, p1.y)
    }

    /// `0x0101C764`: `pb_tline_find_collision_distance` (ungerundet `f64`).
    pub fn find_collision_distance(&mut self, ray: &Ray) -> f64 {
        ray_intersect_line_d(ray, &mut self.line)
    }

    /// `0x0101C813`: `pb_tline_offset`
    pub fn offset(&mut self, dist: f32) {
        let dx = f64::from(dist) * f64::from(self.line.perpendicular_c.x);
        let dy = f64::from(dist) * f64::from(self.line.perpendicular_c.y);
        self.x0 = (dx + f64::from(self.x0)) as f32;
        self.y0 = (dy + f64::from(self.y0)) as f32;
        self.x1 = (dx + f64::from(self.x1)) as f32;
        self.y1 = (dy + f64::from(self.y1)) as f32;
        line_init(&mut self.line, self.x0, self.y0, self.x1, self.y1);
    }

    /// `0x0101C87B`: `pb_tline_place_in_grid`
    pub fn place_in_grid(&self, mgr: &mut EdgeManager, edge_id: EdgeId) {
        let bx0 = mgr.box_x(self.x0);
        let by0 = mgr.box_y(self.y0);
        let bx1 = mgr.box_x(self.x1);
        let by1 = mgr.box_y(self.y1);

        let dir_x = if self.x0 < self.x1 { 1 } else { -1 };
        let dir_y = if self.y0 < self.y1 { 1 } else { -1 };

        if by0 == by1 {
            if dir_x == 1 {
                for x in bx0..=bx1 {
                    mgr.add_edge_to_box(x, by0, edge_id);
                }
            } else {
                for x in (bx1..=bx0).rev() {
                    mgr.add_edge_to_box(x, by0, edge_id);
                }
            }
        } else if bx0 == bx1 {
            if dir_y == 1 {
                for y in by0..=by1 {
                    mgr.add_edge_to_box(bx0, y, edge_id);
                }
            } else {
                for y in (by1..=by0).rev() {
                    mgr.add_edge_to_box(bx0, y, edge_id);
                }
            }
        } else {
            let slope = (self.y0 - self.y1) / (self.x0 - self.x1);
            let intercept = self.y0 - slope * self.x0;
            let mut cx = bx0;
            let mut cy = by0;
            mgr.add_edge_to_box(cx, cy, edge_id);

            if dir_x == 1 {
                if dir_y == 1 {
                    let mut gx = bx0 + 1;
                    let mut gy = by0 + 1;
                    loop {
                        let y_line = f64::from(gy) * f64::from(mgr.box_height) + f64::from(mgr.y);
                        let y_at_x = (f64::from(gx) * f64::from(mgr.box_width) + f64::from(mgr.x))
                            * f64::from(slope)
                            + f64::from(intercept);
                        if y_at_x < y_line {
                            cx += 1;
                            gx += 1;
                        } else if y_at_x == y_line {
                            cx += 1;
                            gx += 1;
                            cy += 1;
                            gy += 1;
                        } else {
                            cy += 1;
                            gy += 1;
                        }
                        mgr.add_edge_to_box(cx, cy, edge_id);
                        if cx == bx1 && cy == by1 {
                            break;
                        }
                    }
                } else {
                    let mut gx = bx0 + 1;
                    loop {
                        let y_line = f64::from(cy) * f64::from(mgr.box_height) + f64::from(mgr.y);
                        let y_at_x = (f64::from(gx) * f64::from(mgr.box_width) + f64::from(mgr.x))
                            * f64::from(slope)
                            + f64::from(intercept);
                        if y_at_x > y_line {
                            cx += 1;
                            gx += 1;
                        } else if y_at_x == y_line {
                            cx += 1;
                            gx += 1;
                            cy -= 1;
                        } else {
                            cy -= 1;
                        }
                        mgr.add_edge_to_box(cx, cy, edge_id);
                        if cx == bx1 && cy == by1 {
                            break;
                        }
                    }
                }
            } else if dir_y == 1 {
                let mut gy = by0 + 1;
                loop {
                    let y_line = f64::from(gy) * f64::from(mgr.box_height) + f64::from(mgr.y);
                    let y_at_x = (f64::from(cx) * f64::from(mgr.box_width) + f64::from(mgr.x))
                        * f64::from(slope)
                        + f64::from(intercept);
                    if y_at_x < y_line {
                        cx -= 1;
                    } else if y_at_x == y_line {
                        cx -= 1;
                        cy += 1;
                        gy += 1;
                    } else {
                        cy += 1;
                        gy += 1;
                    }
                    mgr.add_edge_to_box(cx, cy, edge_id);
                    if cx == bx1 && cy == by1 {
                        break;
                    }
                }
            } else {
                loop {
                    let y_line = f64::from(cy) * f64::from(mgr.box_height) + f64::from(mgr.y);
                    let y_at_x = (f64::from(cx) * f64::from(mgr.box_width) + f64::from(mgr.x))
                        * f64::from(slope)
                        + f64::from(intercept);
                    if y_at_x > y_line {
                        cx -= 1;
                    } else if y_at_x == y_line {
                        cx -= 1;
                        cy -= 1;
                    } else {
                        cy -= 1;
                    }
                    mgr.add_edge_to_box(cx, cy, edge_id);
                    if cx == bx1 && cy == by1 {
                        break;
                    }
                }
            }
        }
    }

    /// `0x0101C7E6`: `pb_tline_edge_collision`
    pub fn edge_collision(&self) -> (Vec3, Vec3) {
        (self.line.ray_intersect, self.line.perpendicular_c)
    }
}

/// Polymorphe Kante für `EdgeManager::find_collision_distance`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edge {
    Circle(CircleEdge),
    Line(LineEdge),
    /// Platzhalter fuer eine `TFlipperEdge`: die Kante selbst lebt im Flipper-Bauteil des Tisches
    /// (`table.rs`), hier steht nur die `EdgeId` im Raster. Die Distanz wertet der Tisch aus.
    Flipper(EdgeSegment),
}

impl Edge {
    pub fn base(&self) -> &EdgeSegment {
        match self {
            Edge::Circle(c) => &c.base,
            Edge::Line(l) => &l.base,
            Edge::Flipper(b) => b,
        }
    }

    pub fn base_mut(&mut self) -> &mut EdgeSegment {
        match self {
            Edge::Circle(c) => &mut c.base,
            Edge::Line(l) => &mut l.base,
            Edge::Flipper(b) => b,
        }
    }

    pub fn find_collision_distance(&mut self, ray: &Ray) -> f64 {
        match self {
            Edge::Circle(c) => c.find_collision_distance(ray),
            Edge::Line(l) => l.find_collision_distance(ray),
            Edge::Flipper(_) => f64::from(NO_HIT_DIST),
        }
    }
}

/// `field_effect_type` (`pinball_structs.h:339`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldEffect {
    pub active: bool,
    pub mask: u32,
    pub field_obj: usize,
}

/// `0x0100B072`: `pb_tball_already_hit`
pub fn tball_already_hit(count: i32, list: &[EdgeId], edge: EdgeId) -> bool {
    if count == 0 {
        return false;
    }
    let limit = (count.max(0) as usize).min(5).min(list.len());
    for &item in &list[..limit] {
        if item == edge {
            return true;
        }
    }
    false
}

/// `TEdgeBox` (`0x0100B0D1` / `0x0100B2C9`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeBox {
    pub edges: ObjList<EdgeId>,
    pub fields: ObjList<FieldId>,
}

impl Default for EdgeBox {
    fn default() -> Self {
        Self::new()
    }
}

impl EdgeBox {
    /// `pb_tedgebox_ctor`
    pub fn new() -> Self {
        Self {
            edges: ObjList::new(0, 4),
            fields: ObjList::new(0, 1),
        }
    }

    /// `pb_tedgebox_dtor`
    pub fn clear(&mut self) {
        self.fields.clear();
        self.edges.clear();
    }
}

/// `TEdgeManager` (`edges.c:45-485`).
#[derive(Debug, Clone)]
pub struct EdgeManager {
    pub box_width: f32,
    pub box_height: f32,
    pub inv_box_width: f32,
    pub inv_box_height: f32,
    pub max_box_x: i32,
    pub max_box_y: i32,
    pub x: f32,
    pub y: f32,
    pub boxes: Vec<EdgeBox>,
    edge_array: Vec<EdgeId>,
}

impl EdgeManager {
    /// `0x0100B883`: `pb_tedgemanager_ctor`
    pub fn new(pos_x: f32, pos_y: f32, width: f32, height: f32) -> Self {
        let max_box_x = GRID_MAX_X;
        let max_box_y = GRID_MAX_Y;
        let box_width = width * 0.1_f32;
        let box_height = height * (1.0_f32 / 15.0_f32);
        let inv_box_width = (1.0_f64 / f64::from(box_width)) as f32;
        let inv_box_height = (1.0_f64 / f64::from(box_height)) as f32;
        let total = (max_box_x * max_box_y) as usize;
        let boxes = (0..total).map(|_| EdgeBox::new()).collect();
        Self {
            box_width,
            box_height,
            inv_box_width,
            inv_box_height,
            max_box_x,
            max_box_y,
            x: pos_x,
            y: pos_y,
            boxes,
            edge_array: Vec::new(),
        }
    }

    /// `0x0100B9B3`: `pb_tedgemanager_dtor`
    pub fn clear(&mut self) {
        for b in self.boxes.iter_mut().rev() {
            b.clear();
        }
        self.edge_array.clear();
    }

    #[inline]
    pub fn cell(&self, x: i32, y: i32) -> &EdgeBox {
        &self.boxes[(y * self.max_box_x + x) as usize]
    }

    #[inline]
    pub fn cell_mut(&mut self, x: i32, y: i32) -> &mut EdgeBox {
        &mut self.boxes[(y * self.max_box_x + x) as usize]
    }

    /// `0x0100B0F4`: `pb_tedgemanager_box_x`
    pub fn box_x(&self, x: f32) -> i32 {
        let max_idx = f64::from(self.max_box_x - 1);
        let mut idx = ((f64::from(x) - f64::from(self.x)) * f64::from(self.inv_box_width)).floor();
        if idx > max_idx {
            idx = max_idx;
        }
        if idx <= 0.0 {
            return 0;
        }
        idx as i32
    }

    /// `0x0100B1AE`: `pb_tedgemanager_box_y`
    pub fn box_y(&self, y: f32) -> i32 {
        let max_idx = f64::from(self.max_box_y - 1);
        let mut idx = ((f64::from(y) - f64::from(self.y)) * f64::from(self.inv_box_height)).floor();
        if idx > max_idx {
            idx = max_idx;
        }
        if idx <= 0.0 {
            return 0;
        }
        idx as i32
    }

    /// `0x0100B268`: `pb_tedgemanager_increment_box_x`
    pub fn increment_box_x(&self, x: i32) -> i32 {
        let next = x + 1;
        if next < self.max_box_x {
            next
        } else {
            self.max_box_x - 1
        }
    }

    /// `0x0100B284`: `pb_tedgemanager_increment_box_y`
    pub fn increment_box_y(&self, y: i32) -> i32 {
        let next = y + 1;
        if next < self.max_box_y {
            next
        } else {
            self.max_box_y - 1
        }
    }

    /// `0x0100B961`: `pb_tedgemanager_add_edge_to_box`
    pub fn add_edge_to_box(&mut self, x: i32, y: i32, edge_id: EdgeId) {
        self.cell_mut(x, y).edges.add(edge_id);
    }

    /// `0x0100B989`: `pb_tedgemanager_add_field_to_box`
    pub fn add_field_to_box(&mut self, x: i32, y: i32, field_id: FieldId) {
        self.cell_mut(x, y).fields.add(field_id);
    }

    /// `0x0100B316`: `pb_tedgemanager_field_effects`
    pub fn field_effects<F>(
        &self,
        ball_pos: Vec3,
        ball_field_flag: i32,
        fields: &[FieldEffect],
        out_vec: &mut Vec3,
        mut eval_field: F,
    ) where
        F: FnMut(usize) -> Option<Vec3>,
    {
        let bx = self.box_x(ball_pos.x);
        let by = self.box_y(ball_pos.y);
        let cell = self.cell(bx, by);
        for &fid in cell.fields.as_slice().iter().rev() {
            let fe = &fields[fid.0];
            if fe.active
                && (fe.mask & (ball_field_flag as u32)) != 0
                && let Some(delta) = eval_field(fe.field_obj)
            {
                out_vec.x += delta.x;
                out_vec.y += delta.y;
                out_vec.z += delta.z;
            }
        }
    }

    /// `0x0100B3AE`: `pb_tedgemanager_test_grid_box`
    #[allow(clippy::too_many_arguments)]
    pub fn test_grid_box<F>(
        &mut self,
        x: i32,
        y: i32,
        dist_ptr: &mut f32,
        edge_out: &mut Option<EdgeId>,
        ray: &Ray,
        edges: &mut [Edge],
        already_hit_count: i32,
        already_hit_list: &[EdgeId],
        mut find_dist: F,
    ) where
        F: FnMut(&mut Edge, &Ray) -> f64,
    {
        if !(0..GRID_MAX_X).contains(&x) || !(0..GRID_MAX_Y).contains(&y) {
            return;
        }
        let idx = (y * self.max_box_x + x) as usize;
        let len = self.boxes[idx].edges.len();
        for i in (0..len).rev() {
            let eid = self.boxes[idx].edges.as_slice()[i];
            let seg = edges[eid.0].base();
            if seg.processed {
                continue;
            }
            if !seg.active {
                continue;
            }
            if (ray.field_flag & seg.collision_group) == 0 {
                continue;
            }
            if tball_already_hit(already_hit_count, already_hit_list, eid) {
                continue;
            }
            self.edge_array.push(eid);
            edges[eid.0].base_mut().processed = true;
            // x87-Original: ungerundeten f64-Abstand gegen *dist_ptr vergleichen!
            let d = find_dist(&mut edges[eid.0], ray);
            if d < f64::from(*dist_ptr) {
                *dist_ptr = d as f32;
                *edge_out = Some(eid);
            }
        }
    }

    /// `0x0100B486`: `pb_tedgemanager_find_collision_distance`
    pub fn find_collision_distance<F>(
        &mut self,
        ray: &Ray,
        edges: &mut [Edge],
        already_hit_count: i32,
        already_hit_list: &[EdgeId],
        mut find_dist: F,
    ) -> (f32, Option<EdgeId>)
    where
        F: FnMut(&mut Edge, &Ray) -> f64,
    {
        let mut best_dist = NO_HIT_DIST;
        let mut edge_out = None;
        self.edge_array.clear();

        let x0 = ray.origin.x;
        let y0 = ray.origin.y;
        // x87-Original: Produkt + Summe in f64, einmal auf f32 gerundet.
        let x1 = (f64::from(ray.direction.x) * f64::from(ray.max_distance) + f64::from(x0)) as f32;
        let y1 = (f64::from(ray.direction.y) * f64::from(ray.max_distance) + f64::from(y0)) as f32;

        let bx0 = self.box_x(x0);
        let by0 = self.box_y(y0);
        let bx1 = self.box_x(x1);
        let by1 = self.box_y(y1);

        let dir_x = if x0 < x1 { 1 } else { -1 };
        let dir_y = if y0 < y1 { 1 } else { -1 };

        if by0 == by1 {
            if dir_x == 1 {
                for x in bx0..=bx1 {
                    self.test_grid_box(
                        x,
                        by0,
                        &mut best_dist,
                        &mut edge_out,
                        ray,
                        edges,
                        already_hit_count,
                        already_hit_list,
                        &mut find_dist,
                    );
                }
            } else {
                for x in (bx1..=bx0).rev() {
                    self.test_grid_box(
                        x,
                        by0,
                        &mut best_dist,
                        &mut edge_out,
                        ray,
                        edges,
                        already_hit_count,
                        already_hit_list,
                        &mut find_dist,
                    );
                }
            }
        } else if bx0 == bx1 {
            if dir_y == 1 {
                for y in by0..=by1 {
                    self.test_grid_box(
                        bx0,
                        y,
                        &mut best_dist,
                        &mut edge_out,
                        ray,
                        edges,
                        already_hit_count,
                        already_hit_list,
                        &mut find_dist,
                    );
                }
            } else {
                for y in (by1..=by0).rev() {
                    self.test_grid_box(
                        bx0,
                        y,
                        &mut best_dist,
                        &mut edge_out,
                        ray,
                        edges,
                        already_hit_count,
                        already_hit_list,
                        &mut find_dist,
                    );
                }
            }
        } else {
            let slope = (y0 - y1) / (x0 - x1);
            let intercept = y0 - slope * x0;
            let mut cx = bx0;
            let mut cy = by0;
            self.test_grid_box(
                cx,
                cy,
                &mut best_dist,
                &mut edge_out,
                ray,
                edges,
                already_hit_count,
                already_hit_list,
                &mut find_dist,
            );

            if dir_x == 1 {
                if dir_y == 1 {
                    let mut gx = bx0 + 1;
                    let mut gy = by0 + 1;
                    loop {
                        let y_line = f64::from(gy) * f64::from(self.box_height) + f64::from(self.y);
                        let y_at_x =
                            (f64::from(gx) * f64::from(self.box_width) + f64::from(self.x))
                                * f64::from(slope)
                                + f64::from(intercept);
                        if y_at_x < y_line {
                            cx += 1;
                            gx += 1;
                        } else if y_at_x == y_line {
                            cx += 1;
                            gx += 1;
                            cy += 1;
                            gy += 1;
                        } else {
                            cy += 1;
                            gy += 1;
                        }
                        self.test_grid_box(
                            cx,
                            cy,
                            &mut best_dist,
                            &mut edge_out,
                            ray,
                            edges,
                            already_hit_count,
                            already_hit_list,
                            &mut find_dist,
                        );
                        if cx >= bx1 && cy >= by1 {
                            break;
                        }
                    }
                } else {
                    let mut gx = bx0 + 1;
                    loop {
                        let y_line = f64::from(cy) * f64::from(self.box_height) + f64::from(self.y);
                        let y_at_x =
                            (f64::from(gx) * f64::from(self.box_width) + f64::from(self.x))
                                * f64::from(slope)
                                + f64::from(intercept);
                        if y_at_x > y_line {
                            cx += 1;
                            gx += 1;
                        } else if y_at_x == y_line {
                            cx += 1;
                            gx += 1;
                            cy -= 1;
                        } else {
                            cy -= 1;
                        }
                        self.test_grid_box(
                            cx,
                            cy,
                            &mut best_dist,
                            &mut edge_out,
                            ray,
                            edges,
                            already_hit_count,
                            already_hit_list,
                            &mut find_dist,
                        );
                        if cx >= bx1 && cy <= by1 {
                            break;
                        }
                    }
                }
            } else if dir_y == 1 {
                let mut gy = by0 + 1;
                loop {
                    let y_line = f64::from(gy) * f64::from(self.box_height) + f64::from(self.y);
                    let y_at_x = (f64::from(cx) * f64::from(self.box_width) + f64::from(self.x))
                        * f64::from(slope)
                        + f64::from(intercept);
                    if y_at_x < y_line {
                        cx -= 1;
                    } else if y_at_x == y_line {
                        cx -= 1;
                        cy += 1;
                        gy += 1;
                    } else {
                        cy += 1;
                        gy += 1;
                    }
                    self.test_grid_box(
                        cx,
                        cy,
                        &mut best_dist,
                        &mut edge_out,
                        ray,
                        edges,
                        already_hit_count,
                        already_hit_list,
                        &mut find_dist,
                    );
                    if cx <= bx1 && cy >= by1 {
                        break;
                    }
                }
            } else {
                loop {
                    let y_line = f64::from(cy) * f64::from(self.box_height) + f64::from(self.y);
                    let y_at_x = (f64::from(cx) * f64::from(self.box_width) + f64::from(self.x))
                        * f64::from(slope)
                        + f64::from(intercept);
                    if y_at_x > y_line {
                        cx -= 1;
                    } else if y_at_x == y_line {
                        cx -= 1;
                        cy -= 1;
                    } else {
                        cy -= 1;
                    }
                    self.test_grid_box(
                        cx,
                        cy,
                        &mut best_dist,
                        &mut edge_out,
                        ray,
                        edges,
                        already_hit_count,
                        already_hit_list,
                        &mut find_dist,
                    );
                    if cx <= bx1 && cy <= by1 {
                        break;
                    }
                }
            }
        }

        for &eid in &self.edge_array {
            edges[eid.0].base_mut().processed = false;
        }
        self.edge_array.clear();
        (best_dist, edge_out)
    }

    /// `0x0100B9C7`: `pb_edges_insert_circle`
    pub fn insert_circle(
        &mut self,
        circle: &Circle,
        edge_id: Option<EdgeId>,
        field_id: Option<FieldId>,
    ) {
        let r = f64::from(circle.radius_sq).sqrt() + f64::from(self.box_width) * 0.001;
        let r_sq = (r * r) as f32;
        let min_x = (f64::from(circle.center.x) - r) as f32;
        let min_y = (f64::from(circle.center.y) - r) as f32;
        let max_x = (f64::from(circle.center.x) + r) as f32;
        let max_y = (f64::from(circle.center.y) + r) as f32;

        let bx0 = (self.box_x(min_x) - 1).max(0);
        let by0 = (self.box_y(min_y) - 1).max(0);
        let bx1 = self.increment_box_x(self.box_x(max_x));
        let by1 = self.increment_box_y(self.box_y(max_y));

        let start_x = bx0 as f32 * self.box_width + self.x;
        let start_y = by0 as f32 * self.box_height + self.y;

        let mut cell_x = start_x;
        for ix in bx0..=bx1 {
            let mut cell_y = start_y;
            for iy in by0..=by1 {
                let cell_x1 = cell_x + self.box_width;
                let cell_y1 = cell_y + self.box_height;
                if max_x >= cell_x && min_x <= cell_x1 && max_y >= cell_y && min_y <= cell_y1 {
                    let mut hit = false;
                    // Center inside box
                    if circle.center.x <= cell_x1
                        && circle.center.x >= cell_x
                        && circle.center.y <= cell_y1
                        && circle.center.y >= cell_y
                    {
                        hit = true;
                    }
                    // 4 corners
                    if !hit {
                        let mut pt = Vec3 {
                            x: cell_x,
                            y: cell_y,
                            z: 0.0,
                        };
                        if distance_squared(pt, circle.center) <= r_sq {
                            hit = true;
                        } else {
                            pt.x += self.box_width;
                            if distance_squared(pt, circle.center) <= r_sq {
                                hit = true;
                            } else {
                                pt.y += self.box_height;
                                if distance_squared(pt, circle.center) <= r_sq {
                                    hit = true;
                                } else {
                                    pt.x -= self.box_width;
                                    if distance_squared(pt, circle.center) <= r_sq {
                                        hit = true;
                                    }
                                }
                            }
                        }
                    }
                    // 4 box edges in both directions via ray_intersect_circle
                    if !hit {
                        let mut ray = Ray {
                            origin: Vec3 {
                                x: cell_x,
                                y: cell_y,
                                z: 0.0,
                            },
                            direction: Vec3 {
                                x: 1.0,
                                y: 0.0,
                                z: 0.0,
                            },
                            max_distance: self.box_width,
                            ..Ray::default()
                        };
                        if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                            hit = true;
                        }
                        if !hit {
                            ray.origin.x += self.box_width;
                            ray.direction.x = -1.0;
                            if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                                hit = true;
                            }
                        }
                        if !hit {
                            ray.direction.x = 0.0;
                            ray.direction.y = 1.0;
                            ray.max_distance = self.box_height;
                            if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                                hit = true;
                            }
                        }
                        if !hit {
                            ray.origin.y += self.box_height;
                            ray.direction.y = -1.0;
                            if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                                hit = true;
                            }
                        }
                        if !hit {
                            ray.direction.x = -1.0;
                            ray.direction.y = 0.0;
                            ray.max_distance = self.box_width;
                            if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                                hit = true;
                            }
                        }
                        if !hit {
                            ray.origin.x -= self.box_width;
                            ray.direction.x = 1.0;
                            if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                                hit = true;
                            }
                        }
                        if !hit {
                            ray.direction.x = 0.0;
                            ray.direction.y = -1.0;
                            ray.max_distance = self.box_height;
                            if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                                hit = true;
                            }
                        }
                        if !hit {
                            ray.origin.y -= self.box_height;
                            ray.direction.y = 1.0;
                            if ray_intersect_circle(&ray, circle) < NO_HIT_DIST {
                                hit = true;
                            }
                        }
                    }
                    if hit {
                        if let Some(eid) = edge_id {
                            self.add_edge_to_box(ix, iy, eid);
                        }
                        if let Some(fid) = field_id {
                            self.add_field_to_box(ix, iy, fid);
                        }
                    }
                }
                cell_y += self.box_height;
            }
            cell_x += self.box_width;
        }
    }

    /// `0x0100BE21`: `pb_edges_insert_square` (Parameterreihenfolge wie in C: `y0, x0, y1, x1`).
    #[allow(clippy::too_many_arguments)]
    pub fn insert_square(
        &mut self,
        mut y0: f32,
        mut x0: f32,
        mut y1: f32,
        mut x1: f32,
        edge_id: Option<EdgeId>,
        field_id: Option<FieldId>,
    ) {
        // Original-Quirk: Truncation zu i32 vor Cast nach f32.
        let pad_x = ((f64::from(self.box_width) * 0.001) as i32) as f32;
        let pad_y = ((f64::from(self.box_height) * 0.001) as i32) as f32;
        x0 -= pad_x;
        x1 += pad_x;
        y0 -= pad_y;
        y1 += pad_y;

        let bx0 = self.box_x(x0);
        let by0 = self.box_y(y0);
        let bx1 = self.box_x(x1);
        let by1 = self.box_y(y1);

        let start_x = bx0 as f32 * self.box_width + self.x;
        let start_y = by0 as f32 * self.box_height + self.y;

        let mut cell_x = start_x;
        for ix in bx0..=bx1 {
            let mut cell_y = start_y;
            for iy in by0..=by1 {
                if x1 >= cell_x
                    && (cell_x + self.box_width) >= x0
                    && y1 >= cell_y
                    && (cell_y + self.box_height) >= y0
                {
                    if let Some(eid) = edge_id {
                        self.add_edge_to_box(ix, iy, eid);
                    }
                    if let Some(fid) = field_id {
                        self.add_field_to_box(ix, iy, fid);
                    }
                }
                cell_y += self.box_height;
            }
            cell_x += self.box_width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::parse;

    const EDGES_VEC: &str = include_str!("../../../../tests/vectors/edges.vec");

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn edges_matches_all_c_vectors_bit_exact() {
        let lines = parse("edges.vec", EDGES_VEC).unwrap();
        let mut mgr = EdgeManager::new(
            f32::from_bits(f32::to_bits(-8.5)),
            f32::from_bits(f32::to_bits(-15.2)),
            17.0,
            30.4,
        );
        let mut edges: Vec<Edge> = Vec::new();
        let mut fields: Vec<FieldEffect> = Vec::new();
        let mut field_forces: Vec<Vec3> = Vec::new();

        let mut box_ops = 0usize;
        let mut line_offs = 0usize;
        let mut rays = 0usize;
        let mut feffs = 0usize;
        let mut grid_cells = 0usize;
        let mut big_sq_cells = 0usize;

        let mut big_mgr = EdgeManager::new(0.0, 0.0, 15000.0, 22500.0);
        big_mgr.insert_square(1499.5, 1499.5, 1499.8, 1499.8, None, Some(FieldId(98)));

        for rec in &lines {
            match rec.func.as_str() {
                "mgr_init" => {
                    assert_eq!(mgr.x.to_bits(), rec.bits32("x")[0]);
                    assert_eq!(mgr.y.to_bits(), rec.bits32("y")[0]);
                    assert_eq!(mgr.box_width.to_bits(), rec.bits32("bw")[0]);
                    assert_eq!(mgr.box_height.to_bits(), rec.bits32("bh")[0]);
                    assert_eq!(mgr.inv_box_width.to_bits(), rec.bits32("ibw")[0]);
                    assert_eq!(mgr.inv_box_height.to_bits(), rec.bits32("ibh")[0]);
                }
                "box_op" => {
                    let px = f32::from_bits(rec.bits32("px")[0]);
                    let py = f32::from_bits(rec.bits32("py")[0]);
                    assert_eq!(mgr.box_x(px) as u32, rec.bits32("bx")[0], "line {}", rec.line);
                    assert_eq!(mgr.box_y(py) as u32, rec.bits32("by")[0], "line {}", rec.line);
                    let inx = rec.bits32("inx")[0] as i32;
                    let iny = rec.bits32("iny")[0] as i32;
                    assert_eq!(mgr.increment_box_x(inx) as u32, rec.bits32("ix")[0]);
                    assert_eq!(mgr.increment_box_y(iny) as u32, rec.bits32("iy")[0]);
                    box_ops += 1;
                }
                "line_off" => {
                    let inp = rec.bits32("in");
                    let ep = rec.bits32("ep");
                    let perp = rec.bits32("perp");
                    let dir = rec.bits32("dir");
                    let mut l = LineEdge::from_xy(
                        0,
                        true,
                        1,
                        f32::from_bits(inp[0]),
                        f32::from_bits(inp[1]),
                        f32::from_bits(inp[2]),
                        f32::from_bits(inp[3]),
                    );
                    l.offset(f32::from_bits(inp[4]));
                    assert_eq!(l.x0.to_bits(), ep[0], "line {} x0", rec.line);
                    assert_eq!(l.y0.to_bits(), ep[1], "line {} y0", rec.line);
                    assert_eq!(l.x1.to_bits(), ep[2], "line {} x1", rec.line);
                    assert_eq!(l.y1.to_bits(), ep[3], "line {} y1", rec.line);
                    assert_eq!(l.line.perpendicular_c.x.to_bits(), perp[0]);
                    assert_eq!(l.line.perpendicular_c.y.to_bits(), perp[1]);
                    assert_eq!(l.line.direction.x.to_bits(), dir[0]);
                    assert_eq!(l.line.direction.y.to_bits(), dir[1]);
                    assert_eq!(l.line.pre_comp1.to_bits(), rec.bits32("pc")[0]);
                    assert_eq!(l.line.min_x.to_bits(), rec.bits32("mn")[0]);
                    assert_eq!(l.line.max_x.to_bits(), rec.bits32("mx")[0]);
                    line_offs += 1;
                }
                "add_circle" => {
                    let id = rec.bits32("id")[0] as usize;
                    assert_eq!(id, edges.len());
                    let act = rec.bits32("act")[0] != 0;
                    let grp = rec.bits32("grp")[0];
                    let cx = f32::from_bits(rec.bits32("cx")[0]);
                    let cy = f32::from_bits(rec.bits32("cy")[0]);
                    let r = f32::from_bits(rec.bits32("r")[0]);
                    let ce = CircleEdge::new(id, act, grp, Vec3 { x: cx, y: cy, z: 0.0 }, r);
                    assert_eq!(ce.circle.radius_sq.to_bits(), rec.bits32("rsq")[0]);
                    ce.place_in_grid(&mut mgr, EdgeId(id));
                    edges.push(Edge::Circle(ce));
                }
                "add_line" => {
                    let id = rec.bits32("id")[0] as usize;
                    assert_eq!(id, edges.len());
                    let act = rec.bits32("act")[0] != 0;
                    let grp = rec.bits32("grp")[0];
                    let x0 = f32::from_bits(rec.bits32("x0")[0]);
                    let y0 = f32::from_bits(rec.bits32("y0")[0]);
                    let x1 = f32::from_bits(rec.bits32("x1")[0]);
                    let y1 = f32::from_bits(rec.bits32("y1")[0]);
                    let le = if id % 2 == 0 {
                        LineEdge::from_xy(id, act, grp, x0, y0, x1, y1)
                    } else {
                        LineEdge::from_vec(
                            id,
                            act,
                            grp,
                            Vec3 { x: x0, y: y0, z: 0.0 },
                            Vec3 { x: x1, y: y1, z: 0.0 },
                        )
                    };
                    le.place_in_grid(&mut mgr, EdgeId(id));
                    edges.push(Edge::Line(le));
                }
                "add_field_sq" => {
                    let id = rec.bits32("id")[0] as usize;
                    let act = rec.bits32("act")[0] != 0;
                    let mask = rec.bits32("mask")[0];
                    let fx = f32::from_bits(rec.bits32("fx")[0]);
                    let fy = f32::from_bits(rec.bits32("fy")[0]);
                    let rect = rec.bits32("rect");
                    let fid = FieldId(fields.len());
                    fields.push(FieldEffect { active: act, mask, field_obj: id });
                    field_forces.push(Vec3 { x: fx, y: fy, z: 0.0 });
                    mgr.insert_square(
                        f32::from_bits(rect[0]),
                        f32::from_bits(rect[1]),
                        f32::from_bits(rect[2]),
                        f32::from_bits(rect[3]),
                        None,
                        Some(fid),
                    );
                }
                "add_field_c" => {
                    let id = rec.bits32("id")[0] as usize;
                    let act = rec.bits32("act")[0] != 0;
                    let mask = rec.bits32("mask")[0];
                    let fx = f32::from_bits(rec.bits32("fx")[0]);
                    let fy = f32::from_bits(rec.bits32("fy")[0]);
                    let cx = f32::from_bits(rec.bits32("cx")[0]);
                    let cy = f32::from_bits(rec.bits32("cy")[0]);
                    let rsq = f32::from_bits(rec.bits32("rsq")[0]);
                    let fid = FieldId(fields.len());
                    fields.push(FieldEffect { active: act, mask, field_obj: id });
                    field_forces.push(Vec3 { x: fx, y: fy, z: 0.0 });
                    mgr.insert_circle(
                        &Circle {
                            center: Vec3 { x: cx, y: cy, z: 0.0 },
                            radius_sq: rsq,
                        },
                        None,
                        Some(fid),
                    );
                }
                "grid_cell" => {
                    let x = rec.bits32("x")[0] as i32;
                    let y = rec.bits32("y")[0] as i32;
                    let ec = rec.bits32("ec")[0] as usize;
                    let fc = rec.bits32("fc")[0] as usize;
                    let cell = mgr.cell(x, y);
                    assert_eq!(cell.edges.len(), ec, "cell ({x},{y}) ec");
                    assert_eq!(cell.fields.len(), fc, "cell ({x},{y}) fc");
                    if ec > 0 {
                        let got: Vec<u32> =
                            cell.edges.as_slice().iter().map(|e| e.0 as u32).collect();
                        assert_eq!(got, rec.bits32("edges"), "cell ({x},{y}) edges");
                    }
                    if fc > 0 {
                        let got: Vec<u32> = cell
                            .fields
                            .as_slice()
                            .iter()
                            .map(|f| fields[f.0].field_obj as u32)
                            .collect();
                        assert_eq!(got, rec.bits32("fields"), "cell ({x},{y}) fields");
                    }
                    grid_cells += 1;
                }
                "ray" => {
                    let ray = Ray {
                        origin: Vec3 {
                            x: f32::from_bits(rec.bits32("ox")[0]),
                            y: f32::from_bits(rec.bits32("oy")[0]),
                            z: 0.0,
                        },
                        direction: Vec3 {
                            x: f32::from_bits(rec.bits32("dx")[0]),
                            y: f32::from_bits(rec.bits32("dy")[0]),
                            z: 0.0,
                        },
                        max_distance: f32::from_bits(rec.bits32("maxd")[0]),
                        field_flag: rec.bits32("ff")[0],
                        ..Ray::default()
                    };
                    let ahc = rec.bits32("ahc")[0] as i32;
                    let ah_raw = rec.bits32("ah");
                    let mut ah = [EdgeId(0); 3];
                    for k in 0..(ahc as usize) {
                        ah[k] = EdgeId(ah_raw[k] as usize);
                    }
                    let (dist, hit) = mgr.find_collision_distance(
                        &ray,
                        &mut edges,
                        ahc,
                        &ah,
                        |edge, r| edge.find_collision_distance(r),
                    );
                    let want_eid = rec.bits32("eid")[0];
                    let got_eid = hit.map_or(0xFFFF_FFFF, |e| e.0 as u32);
                    assert_eq!(dist.to_bits(), rec.bits32("d")[0], "ray line {} dist", rec.line);
                    assert_eq!(got_eid, want_eid, "ray line {} eid", rec.line);

                    let (pos, normal) = match hit {
                        Some(eid) => match &edges[eid.0] {
                            Edge::Circle(c) => c.edge_collision(ray.origin, ray.direction, dist),
                            Edge::Line(l) => l.edge_collision(),
                            Edge::Flipper(_) => unreachable!("kein Flipper in den E1-Vektoren"),
                        },
                        None => (Vec3::default(), Vec3::default()),
                    };
                    assert_eq!(pos.x.to_bits(), rec.bits32("px")[0], "ray line {} px", rec.line);
                    assert_eq!(pos.y.to_bits(), rec.bits32("py")[0], "ray line {} py", rec.line);
                    assert_eq!(normal.x.to_bits(), rec.bits32("nx")[0], "ray line {} nx", rec.line);
                    assert_eq!(normal.y.to_bits(), rec.bits32("ny")[0], "ray line {} ny", rec.line);
                    rays += 1;
                }
                "feff" => {
                    let px = f32::from_bits(rec.bits32("px")[0]);
                    let py = f32::from_bits(rec.bits32("py")[0]);
                    let ff = rec.bits32("ff")[0] as i32;
                    let mut out = Vec3::default();
                    mgr.field_effects(
                        Vec3 { x: px, y: py, z: 0.0 },
                        ff,
                        &fields,
                        &mut out,
                        |fobj| Some(field_forces[fobj - 1]),
                    );
                    assert_eq!(out.x.to_bits(), rec.bits32("ox")[0], "feff line {} ox", rec.line);
                    assert_eq!(out.y.to_bits(), rec.bits32("oy")[0], "feff line {} oy", rec.line);
                    feffs += 1;
                }
                "big_sq" => {
                    let x = rec.bits32("x")[0] as i32;
                    let y = rec.bits32("y")[0] as i32;
                    let cell = big_mgr.cell(x, y);
                    assert_eq!(cell.fields.len(), rec.bits32("fc")[0] as usize);
                    big_sq_cells += 1;
                }
                other => panic!("unbekannte Zeile {}: {other}", rec.line),
            }
        }

        // Alle nicht-leeren Zellen müssen mit dem C-Dump übereinstimmen (keine Extra-Zellen).
        let mut actual_nonempty = 0usize;
        for y in 0..GRID_MAX_Y {
            for x in 0..GRID_MAX_X {
                let c = mgr.cell(x, y);
                if !c.edges.is_empty() || !c.fields.is_empty() {
                    actual_nonempty += 1;
                }
            }
        }
        assert_eq!(actual_nonempty, grid_cells);

        let mut actual_big_nonempty = 0usize;
        for y in 0..GRID_MAX_Y {
            for x in 0..GRID_MAX_X {
                if !big_mgr.cell(x, y).fields.is_empty() {
                    actual_big_nonempty += 1;
                }
            }
        }
        assert_eq!(actual_big_nonempty, big_sq_cells);
        assert_eq!(box_ops, 500);
        assert_eq!(line_offs, 500);
        assert_eq!(rays, 5000);
        assert_eq!(feffs, 200);
        assert_eq!(big_sq_cells, 4);

        // Sicherstellen, dass alle processed-Flags zurückgesetzt wurden.
        for e in &edges {
            assert!(!e.base().processed);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn already_hit_checks_up_to_five_entries() {
        let list = [EdgeId(1), EdgeId(2), EdgeId(3), EdgeId(4), EdgeId(5)];
        assert!(!tball_already_hit(0, &list, EdgeId(1)));
        assert!(tball_already_hit(1, &list, EdgeId(1)));
        assert!(!tball_already_hit(1, &list, EdgeId(2)));
        assert!(tball_already_hit(5, &list, EdgeId(5)));
        assert!(tball_already_hit(9, &list, EdgeId(5)));
        assert!(!tball_already_hit(5, &list, EdgeId(6)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn test_grid_box_compares_unrounded_f64_distance() {
        let mut mgr = EdgeManager::new(0.0, 0.0, 10.0, 15.0);
        let mut edges = vec![
            Edge::Circle(CircleEdge::new(0, true, 1, Vec3::default(), 1.0)),
            Edge::Circle(CircleEdge::new(1, true, 1, Vec3::default(), 1.0)),
        ];
        mgr.add_edge_to_box(0, 0, EdgeId(0));
        mgr.add_edge_to_box(0, 0, EdgeId(1));
        let ray = Ray {
            field_flag: 1,
            ..Ray::default()
        };
        let mut best_dist = NO_HIT_DIST;
        let mut hit = None;
        // Rückwärts-Iteration testet EdgeId(1) zuerst (1.0), dann EdgeId(0) (1.0 - 1e-10).
        // Beide runden auf dasselbe f32 (1.0), nur der ungerundete f64-Vergleich wählt EdgeId(0).
        mgr.test_grid_box(0, 0, &mut best_dist, &mut hit, &ray, &mut edges, 0, &[], |e, _| {
            if e.base().wall_obj == 1 {
                1.0_f64
            } else {
                1.0_f64 - 1e-10
            }
        });
        assert_eq!(hit, Some(EdgeId(0)));
        assert_eq!(best_dist.to_bits(), 1.0_f32.to_bits());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn find_collision_distance_computes_x1_in_f64() {
        // Manager mit box_width = 1.0, box_height = 1.0.
        // x1 = 0.54000002 * 3.0 + (-0.62000012):
        //   f64->f32 = 0.99999994 (Zelle 0)
        //   f32      = 1.00000000 (Zelle 1)
        let mut mgr = EdgeManager::new(0.0, 0.0, 10.0, 15.0);
        let mut edges = vec![Edge::Circle(CircleEdge::new(0, true, 1, Vec3::default(), 1.0))];
        mgr.add_edge_to_box(1, 0, EdgeId(0));
        let ray = Ray {
            origin: Vec3 {
                x: f32::from_bits(0xBF1E_B854),
                y: 0.5,
                z: 0.0,
            },
            direction: Vec3 {
                x: f32::from_bits(0x3F0A_3D71),
                y: 0.0,
                z: 0.0,
            },
            max_distance: 3.0,
            field_flag: 1,
            ..Ray::default()
        };
        let mut visited = 0usize;
        let (_, hit) = mgr.find_collision_distance(&ray, &mut edges, 0, &[], |_, _| {
            visited += 1;
            0.5
        });
        assert_eq!(visited, 0);
        assert_eq!(hit, None);
    }
}
