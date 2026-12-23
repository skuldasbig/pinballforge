//! `TBall`: Ballzustand, Treffer-Historie und Tiefensortierung/Repaint.
//!
//! 1:1-Port von `ball_layer.c` (Schritt E4), vollständig ohne `unsafe`.

use crate::gfx::render::{BitmapId, Renderer, SpriteId};
use crate::math::{IntVec2, Matrix4, Vec2, Vec3, proj_xform_to_2d, proj_z_distance};
use crate::physics::edges::{EdgeId, tball_already_hit};

/// `TBall` (`pinball_structs.h:389-410`, `ball_layer.c:56-170`).
#[derive(Debug, Clone)]
pub struct Ball {
    pub active_flag: bool,
    pub position: Vec3,
    pub direction: Vec3,
    pub speed: f32,
    pub acceleration: f32,
    pub radius: f32,
    pub inv_radius: f32,
    pub collision_offset: Vec2,
    pub ramp_field_force: Vec2,
    pub collision_flag: bool,
    pub field_flag: i32,
    pub edge_collision_list: [EdgeId; 5],
    pub edge_collision_count: i32,
    pub ramp_normal: Vec3,
    pub collision_mask: i32,
    pub offset: f32,
    pub visual_z_array: Vec<f32>,
    pub bitmaps: Vec<BitmapId>,
    pub render_sprite: Option<SpriteId>,
    /// Bauteil, das den Ball festhaelt (`CollisionFlag` ist im Original ein Zeiger auf dieses Bauteil).
    pub collision_owner: Option<crate::components::base::ComponentId>,
}

impl Default for Ball {
    fn default() -> Self {
        Self::new()
    }
}

impl Ball {
    /// `0x01019309`: Grundzustand wie `pb_tball_ctor` (ohne Asset-Bindung).
    pub fn new() -> Self {
        Self {
            active_flag: true,
            position: Vec3::default(),
            direction: Vec3::default(),
            speed: 0.0,
            acceleration: 0.0,
            radius: 0.0,
            inv_radius: 0.0,
            collision_offset: Vec2 { x: 1.0e9, y: 1.0e9 },
            ramp_field_force: Vec2::default(),
            collision_flag: false,
            field_flag: 1,
            edge_collision_list: [EdgeId(0); 5],
            edge_collision_count: 0,
            ramp_normal: Vec3::default(),
            collision_mask: 0,
            offset: 0.0,
            visual_z_array: Vec::new(),
            bitmaps: Vec::new(),
            render_sprite: None,
            collision_owner: None,
        }
    }

    /// Bindet `offset`, `visual_z_array` (über `proj_z_distance`) und Sprite-IDs.
    pub fn init_visuals(
        &mut self,
        offset: f32,
        ref_points: &[Vec3],
        bitmaps: Vec<BitmapId>,
        proj_mat: &Matrix4,
        render_sprite: SpriteId,
    ) {
        self.offset = offset;
        self.position.z = offset;
        self.visual_z_array = ref_points
            .iter()
            .map(|p| proj_z_distance(proj_mat, p))
            .collect();
        self.bitmaps = bitmaps;
        self.render_sprite = Some(render_sprite);
    }

    /// `0x0101590F`: `pb_tball_not_again` — merkt sich bis zu 5 getroffene Kanten.
    pub fn not_again(&mut self, edge: EdgeId) {
        if self.edge_collision_count < 5 {
            let idx = self.edge_collision_count.max(0) as usize;
            self.edge_collision_list[idx] = edge;
            self.edge_collision_count += 1;
        }
    }

    /// `0x0100B072`: `pb_tball_already_hit`
    pub fn already_hit(&self, edge: EdgeId) -> bool {
        tball_already_hit(self.edge_collision_count, &self.edge_collision_list, edge)
    }

    /// Leert die Treffer-Historie für den nächsten Physik-Schritt.
    pub fn reset_collisions(&mut self) {
        self.edge_collision_count = 0;
    }

    /// `0x01015B9C`: `pb_tball_message`
    pub fn message(&mut self, code: i32, renderer: &mut Renderer) {
        if code == 1024 {
            if let Some(sp) = self.render_sprite {
                renderer.render_ball_set(sp, None, 0.0, 0, 0);
            }
            self.position = Vec3 {
                x: 0.0,
                y: 0.0,
                z: self.offset,
            };
            self.collision_flag = false;
            self.active_flag = false;
            self.collision_mask = 0;
            self.field_flag = 1;
            self.direction = Vec3::default();
            self.speed = 0.0;
            self.acceleration = 0.0;
        }
    }

    /// Wählt den Bitmap-Index anhand von `VisualZArray` (`ball_layer.c:159-163`).
    pub fn select_visual_index(visual_z_array: &[f32], depth: f32) -> usize {
        if visual_z_array.is_empty() {
            return 0;
        }
        let last = visual_z_array.len() - 1;
        let mut index = 0;
        while index < last && depth < visual_z_array[index] {
            index += 1;
        }
        index
    }

    /// `0x01015C08`: `pb_tball_repaint` — liefert `(bitmap_index, x, y, depth)`.
    pub fn repaint(
        &mut self,
        proj_mat: &Matrix4,
        proj_d: f32,
        proj_cx: f32,
        proj_cy: f32,
        renderer: &mut Renderer,
    ) -> (usize, i32, i32, f32) {
        if self.collision_mask != 0 {
            let mut z = f64::from(self.ramp_normal.y) * f64::from(self.position.y)
                + f64::from(self.ramp_normal.x) * f64::from(self.position.x);
            z += f64::from(self.offset);
            z += f64::from(self.ramp_normal.z);
            self.position.z = z as f32;
        }

        let mut pos2d = IntVec2::default();
        proj_xform_to_2d(proj_mat, proj_d, proj_cx, proj_cy, &self.position, &mut pos2d);
        let depth = proj_z_distance(proj_mat, &self.position);

        let index = Self::select_visual_index(&self.visual_z_array, depth);
        if let Some(&bmp_id) = self.bitmaps.get(index) {
            let bmp = &renderer.bitmaps[bmp_id.0];
            pos2d.x += bmp.width / -2;
            pos2d.y += bmp.height / -2;
            if let Some(sp) = self.render_sprite {
                renderer.render_ball_set(sp, Some(bmp_id), depth, pos2d.x, pos2d.y);
            }
        }
        (index, pos2d.x, pos2d.y, depth)
    }
}
