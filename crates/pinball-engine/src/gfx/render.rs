//! Dirty-Rectangle-Sprite-/Ball-Renderer mit Z-Compositing (`render.obj`, alle 18 Funktionen)
//! – 1:1-Port von `render.c` (Schritt D2).

use crate::gfx::bitmap::{Bitmap8, ZMap};
use crate::gfx::blit::{
    gdrv_copy_bitmap, gdrv_fill_bitmap, zdrv_fill, zdrv_paint, zdrv_paint_flat,
};
use crate::math::{enclosing_box, rectangle_clip, Rect};

pub const RENDER_MAX_SPRITES: usize = 1000;
pub const RENDER_MAX_BALLS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpriteId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BitmapId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ZMapId(pub usize);

/// Ausgegebener Blit-Befehl eines Frames (ersetzt die C-`gfx`-Callbacks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlitOp {
    pub src_x: i32,
    pub src_y: i32,
    pub dst_x: i32,
    pub dst_y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone)]
pub struct RenderSprite {
    pub bmp_rect: Rect,
    pub bmp: Option<BitmapId>,
    pub zmap: Option<ZMapId>,
    pub zmap_offset_x: i32,
    pub zmap_offset_y: i32,
    pub delete_flag: bool,
    pub visual_type: u8,
    pub depth: u16,
    pub dirty_rect: Rect,
    pub dirty_rect_prev: Rect,
    pub bounding_rect: Rect,
    pub occlude_list: Vec<SpriteId>,
}

/// `0x01013340`: `pb_overlapping_box`
pub fn overlapping_box(r1: &Rect, r2: &Rect) -> Option<Rect> {
    let (x, w) = if r1.x < r2.x {
        (r1.x, r2.width - r1.x + r2.x + 1)
    } else {
        (r2.x, r1.width - r2.x + r1.x + 1)
    };
    let (y, h) = if r1.y < r2.y {
        (r1.y, r2.height - r1.y + r2.y + 1)
    } else {
        (r2.y, r1.height - r2.y + r1.y + 1)
    };

    if w > r1.width + r2.width || h > r1.height + r2.height {
        return None;
    }
    Some(Rect { x, y, width: w, height: h })
}

pub struct Renderer {
    pub vscreen: Bitmap8,
    pub zscreen: ZMap,
    pub vscreen_rect: Rect,
    pub vscreen_x: i32,
    pub vscreen_y: i32,
    pub ball_bitmaps: Vec<Bitmap8>,

    pub bitmaps: Vec<Bitmap8>,
    pub zmaps: Vec<ZMap>,
    sprites: Vec<Option<RenderSprite>>,

    pub sprite_list: Vec<SpriteId>,
    pub dirty_list: Vec<SpriteId>,
    pub ball_list: Vec<SpriteId>,

    pub render_blit: bool,
    pub offset_x: i32,
    pub offset_y: i32,
    pub bg_bitmap: Option<BitmapId>,
    pub bg_zmap: Option<ZMapId>,
    pub zmap_offset_x: i32,
    pub zmap_offset_y: i32,
    pub zmin: f32,
    pub zmax: f32,
    pub zscaler: f32,

    pub dirty_blit_rects: Vec<BlitOp>,
    pub last_full_blat: Option<(i32, i32)>,
}

impl Renderer {
    /// `0x01013705`: `pb_render_init`
    pub fn render_init(
        bg_bmp: Option<Bitmap8>,
        zmin: f32,
        zscaler: f32,
        width: i32,
        height: i32,
    ) -> Self {
        let zmax = (4_294_967_296.0 / f64::from(zscaler) + f64::from(zmin)) as f32;
        let mut vscreen = Bitmap8::new_raw(width, height, true).expect("vscreen dimensions");
        let mut zscreen = ZMap::new(width as i16, height as i16);
        let zw = i32::from(zscreen.width);
        let zh = i32::from(zscreen.height);
        zdrv_fill(&mut zscreen, zw, zh, 0, 0, 0xFFFF);

        let vscreen_rect = Rect { x: 0, y: 0, width, height };
        let mut ball_bitmaps = Vec::with_capacity(RENDER_MAX_BALLS);
        for _ in 0..RENDER_MAX_BALLS {
            ball_bitmaps.push(Bitmap8::new_raw(64, 64, true).expect("ball backup bitmap"));
        }

        let mut bitmaps = Vec::new();
        let bg_bitmap = if let Some(bg) = bg_bmp {
            gdrv_copy_bitmap(&mut vscreen, width, height, 0, 0, &bg, 0, 0);
            bitmaps.push(bg);
            Some(BitmapId(0))
        } else {
            let vw = vscreen.width;
            let vh = vscreen.height;
            gdrv_fill_bitmap(&mut vscreen, vw, vh, 0, 0, 0);
            None
        };

        Self {
            vscreen,
            zscreen,
            vscreen_rect,
            vscreen_x: 0,
            vscreen_y: 0,
            ball_bitmaps,
            bitmaps,
            zmaps: Vec::new(),
            sprites: Vec::new(),
            sprite_list: Vec::new(),
            dirty_list: Vec::new(),
            ball_list: Vec::new(),
            render_blit: true,
            offset_x: 0,
            offset_y: 0,
            bg_bitmap,
            bg_zmap: None,
            zmap_offset_x: 0,
            zmap_offset_y: 0,
            zmin,
            zmax,
            zscaler,
            dirty_blit_rects: Vec::new(),
            last_full_blat: None,
        }
    }

    pub fn add_bitmap(&mut self, bmp: Bitmap8) -> BitmapId {
        let id = BitmapId(self.bitmaps.len());
        self.bitmaps.push(bmp);
        id
    }

    pub fn add_zmap(&mut self, zmap: ZMap) -> ZMapId {
        let id = ZMapId(self.zmaps.len());
        self.zmaps.push(zmap);
        id
    }

    pub fn bitmap(&self, id: BitmapId) -> Option<&Bitmap8> {
        self.bitmaps.get(id.0)
    }

    pub fn sprite(&self, id: SpriteId) -> Option<&RenderSprite> {
        self.sprites.get(id.0).and_then(|s| s.as_ref())
    }

    /// `(lebende Sprites, belegte Plaetze)`: Plaetze entfernter Sprites bleiben als `None` stehen (Langlauf, H3).
    pub fn sprite_counts(&self) -> (usize, usize) {
        (self.sprites.iter().filter(|s| s.is_some()).count(), self.sprites.len())
    }

    pub fn sprite_mut(&mut self, id: SpriteId) -> Option<&mut RenderSprite> {
        self.sprites.get_mut(id.0).and_then(|s| s.as_mut())
    }

    fn alloc_sprite(&mut self, sprite: RenderSprite) -> SpriteId {
        for (i, slot) in self.sprites.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(sprite);
                return SpriteId(i);
            }
        }
        let id = SpriteId(self.sprites.len());
        self.sprites.push(Some(sprite));
        id
    }

    /// `0x01013670`: `pb_render_uninit`
    pub fn render_uninit(&mut self) {
        self.vscreen.pixels.clear();
        self.zscreen.data.clear();
        self.zscreen.width = 0;
        self.zscreen.height = 0;
        self.zscreen.stride = 0;
        self.sprite_list.clear();
        self.dirty_list.clear();
        self.ball_list.clear();
        self.sprites.clear();
        self.dirty_blit_rects.clear();
    }

    /// `0x0101394E`: `pb_render_set_background_zmap`
    pub fn render_set_background_zmap(&mut self, zmap: Option<ZMapId>, off_x: i32, off_y: i32) {
        self.bg_zmap = zmap;
        self.zmap_offset_x = off_x;
        self.zmap_offset_y = off_y;
    }

    /// `0x0101382A`: `pb_render_sprite_modified`
    pub fn render_sprite_modified(&mut self, id: SpriteId) {
        let Some(s) = self.sprite(id) else {
            return;
        };
        if s.visual_type != 2 && self.dirty_list.len() < RENDER_MAX_SPRITES - 1 {
            self.dirty_list.push(id);
        }
    }

    /// `0x0101385C`: `pb_render_create_sprite`
    pub fn render_create_sprite(
        &mut self,
        visual_type: i32,
        bmp: Option<BitmapId>,
        zmap: Option<ZMapId>,
        x: i32,
        y: i32,
        bounding_rect: Option<Rect>,
    ) -> SpriteId {
        let (bw, bh) = if let Some(bid) = bmp {
            let b = &self.bitmaps[bid.0];
            (b.width, b.height)
        } else {
            (0, 0)
        };
        let bmp_rect = Rect { x, y, width: bw, height: bh };
        let b_rect = bounding_rect.unwrap_or(Rect { x: 0, y: 0, width: -1, height: -1 });

        let (final_zmap, zoff_x, zoff_y) = if zmap.is_none() && visual_type != 2 {
            (self.bg_zmap, x - self.zmap_offset_x, y - self.zmap_offset_y)
        } else {
            (zmap, 0, 0)
        };

        let sprite = RenderSprite {
            bmp_rect,
            bmp,
            zmap: final_zmap,
            zmap_offset_x: zoff_x,
            zmap_offset_y: zoff_y,
            delete_flag: false,
            visual_type: visual_type as u8,
            depth: 0,
            dirty_rect: Rect::default(),
            dirty_rect_prev: bmp_rect,
            bounding_rect: b_rect,
            occlude_list: Vec::new(),
        };
        let id = self.alloc_sprite(sprite);
        if visual_type == 2 {
            self.ball_list.push(id);
        } else {
            self.sprite_list.push(id);
            self.render_sprite_modified(id);
        }
        id
    }

    /// `0x01013974`: `pb_render_sprite_set`
    pub fn render_sprite_set(
        &mut self,
        id: SpriteId,
        bmp: Option<BitmapId>,
        zmap: Option<ZMapId>,
        x: i32,
        y: i32,
    ) {
        let dims = bmp.map(|bid| {
            let b = &self.bitmaps[bid.0];
            (b.width, b.height)
        });
        let Some(s) = self.sprite_mut(id) else {
            return;
        };
        s.bmp_rect.x = x;
        s.bmp_rect.y = y;
        s.bmp = bmp;
        if let Some((w, h)) = dims {
            s.bmp_rect.width = w;
            s.bmp_rect.height = h;
        }
        s.zmap = zmap;
        self.render_sprite_modified(id);
    }

    /// `0x010139B6`: `pb_render_sprite_set_bitmap`
    pub fn render_sprite_set_bitmap(&mut self, id: SpriteId, bmp: Option<BitmapId>) {
        let dims = bmp.map(|bid| {
            let b = &self.bitmaps[bid.0];
            (b.width, b.height)
        });
        let Some(s) = self.sprite_mut(id) else {
            return;
        };
        if s.bmp == bmp {
            return;
        }
        s.bmp = bmp;
        if let Some((w, h)) = dims {
            s.bmp_rect.width = w;
            s.bmp_rect.height = h;
        }
        self.render_sprite_modified(id);
    }

    /// `0x010139EC`: `pb_render_ball_set`
    pub fn render_ball_set(
        &mut self,
        id: SpriteId,
        bmp: Option<BitmapId>,
        z_depth: f32,
        x: i32,
        y: i32,
    ) {
        let dims = bmp.map(|bid| {
            let b = &self.bitmaps[bid.0];
            (b.width, b.height)
        });
        let zmin = self.zmin;
        let zmax = self.zmax;
        let zscaler = self.zscaler;
        let Some(s) = self.sprite_mut(id) else {
            return;
        };
        s.bmp = bmp;
        if let Some((w, h)) = dims {
            s.bmp_rect.x = x;
            s.bmp_rect.y = y;
            s.bmp_rect.width = w;
            s.bmp_rect.height = h;
        }
        if z_depth < zmin {
            s.depth = 0;
        } else {
            let scaled = (f64::from(z_depth) - f64::from(zmin)) * f64::from(zscaler);
            if scaled > f64::from(zmax) {
                s.depth = 0xFFFF;
            } else {
                s.depth = (scaled as i32) as u16;
            }
        }
    }

    /// `0x01012F2A`: `pb_build_occlude_list`
    pub fn build_occlude_list(&mut self) {
        let list = self.sprite_list.clone();
        for &sid in &list {
            let (s_del, s_bound, s_bmp) = match self.sprite(sid) {
                Some(s) => (s.delete_flag, s.bounding_rect, s.bmp),
                None => continue,
            };
            if let Some(s) = self.sprite_mut(sid) {
                s.occlude_list.clear();
            }
            if s_del || s_bound.width == -1 {
                continue;
            }
            let mut occ = Vec::new();
            for &oid in &list {
                if let Some(o) = self.sprite(oid)
                    && !o.delete_flag
                    && o.bounding_rect.width != -1
                    && rectangle_clip(&s_bound, &o.bounding_rect).is_some()
                {
                    occ.push(oid);
                }
            }
            if !s_del && s_bmp.is_some() && occ.len() < 2 {
                occ.clear();
            }
            if let Some(s) = self.sprite_mut(sid) {
                s.occlude_list = occ;
            }
        }
    }

    /// `0x0101304D`: `pb_render_repaint`
    pub fn render_repaint(&mut self, sid: SpriteId) {
        let (occ, dirty_rect) = match self.sprite(sid) {
            Some(s) if !s.occlude_list.is_empty() => (s.occlude_list.clone(), s.dirty_rect),
            _ => return,
        };
        for oid in occ {
            let Some(o) = self.sprite(oid) else {
                continue;
            };
            if o.delete_flag {
                continue;
            }
            let Some(src_bmp_id) = o.bmp else {
                continue;
            };
            let Some(src_zmap_id) = o.zmap else {
                continue;
            };
            if let Some(clip) = rectangle_clip(&o.bmp_rect, &dirty_rect) {
                let src_x = clip.x - o.bmp_rect.x;
                let src_y = clip.y - o.bmp_rect.y;
                let zox = o.zmap_offset_x;
                let zoy = o.zmap_offset_y;
                zdrv_paint(
                    clip.width,
                    clip.height,
                    &mut self.vscreen,
                    clip.x,
                    clip.y,
                    &mut self.zscreen,
                    clip.x,
                    clip.y,
                    &self.bitmaps[src_bmp_id.0],
                    src_x,
                    src_y,
                    &self.zmaps[src_zmap_id.0],
                    src_x + zox,
                    src_y + zoy,
                );
            }
        }
    }

    /// `0x010130F3`: `pb_render_paint_balls`
    pub fn render_paint_balls(&mut self) {
        let count = self.ball_list.len();
        // Exakte Original-Sortierschleife aus render.c:125-139 bewahren
        if count > 1 {
            for i in 0..count {
                for j in i..(count / 2) {
                    let di = self.sprite(self.ball_list[i]).map_or(0, |b| b.depth);
                    let dj = self.sprite(self.ball_list[j]).map_or(0, |b| b.depth);
                    if di > dj {
                        self.ball_list.swap(i, j);
                    }
                }
            }
        }

        let vrect = self.vscreen_rect;
        for i in 0..count {
            let bid = self.ball_list[i];
            let (bmp_id, bmp_rect, depth) = match self.sprite(bid) {
                Some(b) => (b.bmp, b.bmp_rect, b.depth),
                None => continue,
            };
            if let (Some(src_id), Some(dirty)) = (bmp_id, rectangle_clip(&bmp_rect, &vrect)) {
                if let Some(b) = self.sprite_mut(bid) {
                    b.dirty_rect = dirty;
                }
                gdrv_copy_bitmap(
                    &mut self.ball_bitmaps[i],
                    dirty.width,
                    dirty.height,
                    0,
                    0,
                    &self.vscreen,
                    dirty.x,
                    dirty.y,
                );
                zdrv_paint_flat(
                    dirty.width,
                    dirty.height,
                    &mut self.vscreen,
                    dirty.x,
                    dirty.y,
                    &self.zscreen,
                    dirty.x,
                    dirty.y,
                    &self.bitmaps[src_id.0],
                    dirty.x - bmp_rect.x,
                    dirty.y - bmp_rect.y,
                    depth,
                );
            } else if let Some(b) = self.sprite_mut(bid) {
                b.dirty_rect.width = -1;
            }
        }
    }

    /// `0x0101320D`: `pb_render_unpaint_balls`
    pub fn render_unpaint_balls(&mut self) {
        let count = self.ball_list.len();
        for i in (0..count).rev() {
            let bid = self.ball_list[i];
            let dirty = match self.sprite(bid) {
                Some(b) => b.dirty_rect,
                None => continue,
            };
            if dirty.width > 0 {
                gdrv_copy_bitmap(
                    &mut self.vscreen,
                    dirty.width,
                    dirty.height,
                    dirty.x,
                    dirty.y,
                    &self.ball_bitmaps[i],
                    0,
                    0,
                );
            }
            if let Some(b) = self.sprite_mut(bid) {
                b.dirty_rect_prev = dirty;
            }
        }
    }

    /// `0x01013283`: `pb_render_remove_sprite`
    pub fn render_remove_sprite(&mut self, id: SpriteId) -> bool {
        if let Some(pos) = self.sprite_list.iter().position(|&x| x == id) {
            self.sprite_list.remove(pos);
            if id.0 < self.sprites.len() {
                self.sprites[id.0] = None;
            }
            return true;
        }
        false
    }

    /// `0x010132E8`: `pb_render_remove_ball`
    pub fn render_remove_ball(&mut self, id: SpriteId) -> bool {
        if let Some(pos) = self.ball_list.iter().position(|&x| x == id) {
            self.ball_list.remove(pos);
            if id.0 < self.sprites.len() {
                self.sprites[id.0] = None;
            }
            return true;
        }
        false
    }

    /// `0x010133C7`: `pb_render_update`
    pub fn render_update(&mut self) {
        self.dirty_blit_rects.clear();
        let dirty = self.dirty_list.clone();
        let vrect = self.vscreen_rect;

        // Pass 1: Dirty-Rectangles berechnen und ggf. Z/Hintergrund leeren
        for &sid in &dirty {
            let mut need_clear = false;
            let clear_rect = {
                let Some(s) = self.sprite_mut(sid) else {
                    continue;
                };
                if s.visual_type == 0 {
                    if let Some(c) = rectangle_clip(&s.bmp_rect, &vrect) {
                        s.dirty_rect = c;
                        if s.bmp.is_none() {
                            need_clear = true;
                        }
                    } else {
                        s.dirty_rect.width = -1;
                    }
                } else if s.visual_type == 1 {
                    if s.dirty_rect_prev.width > 0 {
                        s.dirty_rect = enclosing_box(&s.dirty_rect_prev, &s.bmp_rect);
                    }
                    if let Some(c) = rectangle_clip(&s.dirty_rect, &vrect) {
                        s.dirty_rect = c;
                        need_clear = true;
                    } else {
                        s.dirty_rect.width = -1;
                    }
                }
                s.dirty_rect
            };
            if need_clear {
                zdrv_fill(
                    &mut self.zscreen,
                    clear_rect.width,
                    clear_rect.height,
                    clear_rect.x,
                    clear_rect.y,
                    0xFFFF,
                );
                if let Some(bg_id) = self.bg_bitmap {
                    gdrv_copy_bitmap(
                        &mut self.vscreen,
                        clear_rect.width,
                        clear_rect.height,
                        clear_rect.x,
                        clear_rect.y,
                        &self.bitmaps[bg_id.0],
                        clear_rect.x,
                        clear_rect.y,
                    );
                } else {
                    gdrv_fill_bitmap(
                        &mut self.vscreen,
                        clear_rect.width,
                        clear_rect.height,
                        clear_rect.x,
                        clear_rect.y,
                        0,
                    );
                }
            }
        }

        // Pass 2: überdeckende Sprites in Dirty-Regionen neu zeichnen
        for &sid in &dirty {
            let do_repaint = self
                .sprite(sid)
                .is_some_and(|s| s.dirty_rect.width > 0 && (s.visual_type == 0 || s.visual_type == 1));
            if do_repaint {
                self.render_repaint(sid);
            }
        }

        self.render_paint_balls();

        // Pass 3: Dirty-Blit-Rects sammeln + gelöschte Sprites entfernen
        if self.render_blit {
            let off_x = self.vscreen_x + self.offset_x;
            let off_y = self.vscreen_y + self.offset_y;

            for &sid in &dirty {
                let (drect, del) = match self.sprite_mut(sid) {
                    Some(s) => {
                        let d = s.dirty_rect;
                        s.dirty_rect_prev = d;
                        (d, s.delete_flag)
                    }
                    None => continue,
                };
                if drect.width > 0 {
                    self.dirty_blit_rects.push(BlitOp {
                        src_x: drect.x,
                        src_y: drect.y,
                        dst_x: drect.x + off_x,
                        dst_y: drect.y + off_y,
                        width: drect.width,
                        height: drect.height,
                    });
                }
                if del {
                    self.render_remove_sprite(sid);
                }
            }

            let balls = self.ball_list.clone();
            for bid in balls {
                let (dr, drp) = match self.sprite(bid) {
                    Some(b) => (b.dirty_rect, b.dirty_rect_prev),
                    None => continue,
                };
                if let Some(merged) = overlapping_box(&dr, &drp)
                    && dr.width > 0
                {
                    if merged.width > 0 {
                        self.dirty_blit_rects.push(BlitOp {
                            src_x: merged.x,
                            src_y: merged.y,
                            dst_x: merged.x + off_x,
                            dst_y: merged.y + off_y,
                            width: merged.width,
                            height: merged.height,
                        });
                    }
                } else {
                    if dr.width > 0 {
                        self.dirty_blit_rects.push(BlitOp {
                            src_x: dr.x,
                            src_y: dr.y,
                            dst_x: dr.x + off_x,
                            dst_y: dr.y + off_y,
                            width: dr.width,
                            height: dr.height,
                        });
                    }
                    if drp.width > 0 {
                        self.dirty_blit_rects.push(BlitOp {
                            src_x: drp.x,
                            src_y: drp.y,
                            dst_x: drp.x + off_x,
                            dst_y: drp.y + off_y,
                            width: drp.width,
                            height: drp.height,
                        });
                    }
                }
            }
        }

        self.dirty_list.clear();
        self.render_unpaint_balls();
    }

    /// `0x01013A6A`: `pb_render_paint`
    pub fn render_paint(&mut self) {
        self.render_paint_balls();
        self.last_full_blat = Some((self.vscreen_x, self.vscreen_y));
        self.render_unpaint_balls();
    }

    /// `0x01013A8F`: `pb_render_shift`
    pub fn render_shift(&mut self, dx: i32, dy: i32, x: i32, y: i32, w: i32, h: i32) {
        self.offset_x += dx;
        self.offset_y += dy;
        self.render_paint_balls();
        self.dirty_blit_rects.clear();
        self.dirty_blit_rects.push(BlitOp {
            src_x: x,
            src_y: y,
            dst_x: x + self.vscreen_x + self.offset_x,
            dst_y: y + self.vscreen_y + self.offset_y,
            width: w,
            height: h,
        });
        self.render_unpaint_balls();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_assets::crc::crc32;

    fn make_solid_bmp(w: i32, h: i32, color: u8) -> Bitmap8 {
        let mut b = Bitmap8::new_raw(w, h, true).unwrap();
        b.pixels.fill(color);
        b
    }

    fn make_solid_zmap(w: i16, h: i16, depth: u16) -> ZMap {
        let mut z = ZMap::new(w, h);
        zdrv_fill(&mut z, i32::from(w), i32::from(h), 0, 0, depth);
        z
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn overlapping_box_matches_c_semantics() {
        let a = Rect { x: 10, y: 10, width: 20, height: 20 };
        let b = Rect { x: 25, y: 15, width: 10, height: 10 };
        let ov = overlapping_box(&a, &b).unwrap();
        assert_eq!(ov, Rect { x: 10, y: 10, width: 26, height: 16 });

        let far = Rect { x: 100, y: 10, width: 10, height: 10 };
        assert!(overlapping_box(&a, &far).is_none());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn synthetic_sprites_balls_occlude_and_shift_cross_target() {
        let bg = make_solid_bmp(80, 60, 7);
        let mut r = Renderer::render_init(Some(bg), 0.0, 100.0, 80, 60);
        let bg_z = r.add_zmap(make_solid_zmap(80, 60, 1000));
        r.render_set_background_zmap(Some(bg_z), 0, 0);

        let b1 = r.add_bitmap(make_solid_bmp(16, 16, 42));
        let z1 = r.add_zmap(make_solid_zmap(16, 16, 500));
        let b2 = r.add_bitmap(make_solid_bmp(16, 16, 99));
        let z2 = r.add_zmap(make_solid_zmap(16, 16, 300));
        let ball_bmp = r.add_bitmap(make_solid_bmp(8, 8, 255));

        let s1 = r.render_create_sprite(
            0,
            Some(b1),
            Some(z1),
            10,
            10,
            Some(Rect { x: 10, y: 10, width: 16, height: 16 }),
        );
        let s2 = r.render_create_sprite(
            0,
            Some(b2),
            Some(z2),
            18,
            18,
            Some(Rect { x: 18, y: 18, width: 16, height: 16 }),
        );
        let s3 = r.render_create_sprite(
            1,
            Some(b1),
            None,
            40,
            20,
            Some(Rect { x: 40, y: 20, width: 16, height: 16 }),
        );
        let ball = r.render_create_sprite(2, Some(ball_bmp), None, 12, 12, None);

        r.build_occlude_list();
        assert_eq!(r.sprite(s1).unwrap().occlude_list.len(), 2);
        assert_eq!(r.sprite(s2).unwrap().occlude_list.len(), 2);
        assert_eq!(r.sprite(s3).unwrap().occlude_list.len(), 0);

        // Ball zwischen s1 (500) und s2 (300)
        r.render_ball_set(ball, Some(ball_bmp), 4.0, 14, 14);
        assert_eq!(r.sprite(ball).unwrap().depth, 400);

        // render_paint muss Bälle nach dem Blat wieder sauber wegnehmen
        let before_v = r.vscreen.pixels.clone();
        r.render_update();
        assert_eq!(r.sprite_list.len(), 3);
        assert!(!r.dirty_blit_rects.is_empty());

        // s2 deckt s1 ab (300 < 500)
        let stride = r.vscreen.stride as usize;
        let h = r.vscreen.height as usize;
        let px_at = |x: usize, y: usize| r.vscreen.pixels[(h - 1 - y) * stride + x];
        assert_eq!(px_at(12, 12), 42);
        assert_eq!(px_at(20, 20), 99);
        assert_eq!(px_at(0, 0), 7);
        assert_ne!(before_v, r.vscreen.pixels);

        // DeleteFlag entfernt Sprite beim nächsten render_update
        r.sprite_mut(s2).unwrap().delete_flag = true;
        r.render_sprite_modified(s2);
        r.render_update();
        assert_eq!(r.sprite_list.len(), 2);
        assert!(r.sprite(s2).is_none());

        // render_shift aktualisiert offset_x/y und emittiert genau ein BlitOp
        r.render_shift(2, -1, 0, 0, 80, 60);
        assert_eq!(r.offset_x, 2);
        assert_eq!(r.offset_y, -1);
        assert_eq!(
            r.dirty_blit_rects,
            vec![BlitOp { src_x: 0, src_y: 0, dst_x: 2, dst_y: -1, width: 80, height: 60 }]
        );

        // Unpaint-Test: Ball mit tiefem z_depth (vor allem) darf beim paint->unpaint nichts zurücklassen
        let crc_before = crc32(&r.vscreen.pixels);
        r.render_ball_set(ball, Some(ball_bmp), 0.5, 14, 14);
        r.render_paint();
        assert_eq!(crc32(&r.vscreen.pixels), crc_before);

        // Z-Clamping testen
        r.render_ball_set(ball, Some(ball_bmp), -10.0, 0, 0);
        assert_eq!(r.sprite(ball).unwrap().depth, 0);
        r.render_ball_set(ball, Some(ball_bmp), 1.0e9, 0, 0);
        assert_eq!(r.sprite(ball).unwrap().depth, 0xFFFF);

        // Uninit räumt alles auf
        r.render_uninit();
        assert!(r.sprite_list.is_empty());
        assert!(r.ball_list.is_empty());
    }

}
