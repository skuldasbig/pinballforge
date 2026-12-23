//! Score-Anzeige und `PBMSG_FT`-Meldungsfont – 1:1-Port von
//! `score.c` Zeilen 200–394 (Schritt D3).

use crate::gfx::bitmap::Bitmap8;
use crate::gfx::blit::{gdrv_copy_bitmap, gdrv_copy_bitmap_w_transparency, gdrv_fill_bitmap};
use crate::math::Rect;
use pinball_assets::dat::DatFile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MsgFontError {
    TooShort,
    InvalidGlyph,
}

impl std::fmt::Display for MsgFontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MsgFontError::TooShort => write!(f, "PBMSG_FT-Daten sind zu kurz"),
            MsgFontError::InvalidGlyph => write!(f, "Ungültiges Glyph in PBMSG_FT"),
        }
    }
}

impl std::error::Error for MsgFontError {}

/// Geladener `PBMSG_FT`-Bitmap-Font (`score_msg_font_type`).
#[derive(Debug, Clone)]
pub struct MsgFont {
    pub gap_width: i32,
    pub height: i32,
    pub chars: Vec<Option<Bitmap8>>, // genau 128 Einträge
}

impl MsgFont {
    /// Entspricht `pb_score_load_msg_font` (`0x01013E73`).
    ///
    /// Layout:
    /// - Offset 0..2: `gap_w: i16 LE`
    /// - Offset 4..6: `height: i16 LE`
    /// - Offset 6..134: `char_w[0..128]: i8`
    /// - Ab Offset 0x86: je Zeichen mit `char_w != 0` 1 Führungsbyte + `char_w * height`
    ///   **top-down**-Pixel, die **bottom-up** in `Bitmap8` (`align4 = false`) kopiert werden.
    pub fn from_rcdata(res: &[u8]) -> Result<Self, MsgFontError> {
        if res.len() < 0x86 {
            return Err(MsgFontError::TooShort);
        }
        let gap_width = i32::from(i16::from_le_bytes([res[0], res[1]]));
        let height = i32::from(i16::from_le_bytes([res[4], res[5]]));
        let mut cursor = 0x86usize;
        let mut chars: Vec<Option<Bitmap8>> = Vec::with_capacity(128);

        for i in 0..128 {
            let char_w = i32::from(res[6 + i] as i8);
            if char_w == 0 {
                chars.push(None);
                continue;
            }
            if char_w < 0 || height < 0 {
                return Err(MsgFontError::InvalidGlyph);
            }
            let mut bmp = Bitmap8::new_raw(char_w, height, false)
                .map_err(|_| MsgFontError::InvalidGlyph)?;
            let glyph_bytes = (char_w as usize)
                .checked_mul(height as usize)
                .ok_or(MsgFontError::InvalidGlyph)?;
            let start = cursor.checked_add(1).ok_or(MsgFontError::TooShort)?;
            let end = start.checked_add(glyph_bytes).ok_or(MsgFontError::TooShort)?;
            let payload = res.get(start..end).ok_or(MsgFontError::TooShort)?;
            cursor = end;

            if height > 0 {
                let stride = bmp.stride as usize;
                let w = char_w as usize;
                let mut dst_row = (bmp.height as usize - 1) * stride;
                for row in 0..(height as usize) {
                    let src_start = row * w;
                    bmp.pixels[dst_row..dst_row + w]
                        .copy_from_slice(&payload[src_start..src_start + w]);
                    if row + 1 < height as usize {
                        dst_row -= stride;
                    }
                }
            }
            chars.push(Some(bmp));
        }

        Ok(Self { gap_width, height, chars })
    }
}

/// Ziffern-Score-Anzeige (`score_type`).
#[derive(Debug, Clone)]
pub struct ScoreDisplay {
    pub score: i32,
    pub dirty_flag: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub char_bmp: [Option<Bitmap8>; 10],
}

impl ScoreDisplay {
    /// Entspricht `pb_score_create` (`0x01013BB3`).
    pub fn from_dat(dat: &DatFile, field_name: &str) -> Option<Self> {
        let attr = dat.field_labeled(field_name, 10)?;
        if attr.len() < 10 {
            return None;
        }
        let read_i16 = |idx: usize| i32::from(i16::from_le_bytes([attr[idx], attr[idx + 1]]));
        let group_id = read_i16(0);
        let x = read_i16(2);
        let y = read_i16(4);
        let width = read_i16(6);
        let height = read_i16(8);

        let mut char_bmp: [Option<Bitmap8>; 10] = Default::default();
        for (i, slot) in char_bmp.iter_mut().enumerate() {
            let g = (group_id + i as i32) as usize;
            if let Some(raw) = dat.field_nth(g, 1, 0) {
                *slot = Bitmap8::from_dat_field(raw).ok();
            }
        }

        Some(Self {
            score: -9999,
            dirty_flag: false,
            x,
            y,
            width,
            height,
            char_bmp,
        })
    }

    /// Entspricht `pb_score_set` (`0x01013C89`).
    pub fn set(&mut self, value: i32) {
        self.score = value;
        self.dirty_flag = true;
    }

    /// Entspricht `pb_score_erase` (`0x01013CAA`).
    pub fn erase(&self, vscreen: &mut Bitmap8, bg: Option<&Bitmap8>, blit_flag: bool) -> Option<Rect> {
        if let Some(bg_bmp) = bg {
            gdrv_copy_bitmap(vscreen, self.width, self.height, self.x, self.y, bg_bmp, self.x, self.y);
        } else {
            gdrv_fill_bitmap(vscreen, self.width, self.height, self.x, self.y, 0);
        }
        if blit_flag {
            Some(Rect { x: self.x, y: self.y, width: self.width, height: self.height })
        } else {
            None
        }
    }

    /// Entspricht `pb_score_update` (`0x01013D2D`).
    /// Ignoriert `score > 1_000_000_000`; bei `score < 0` wird nur gelöscht.
    pub fn update(
        &mut self,
        vscreen: &mut Bitmap8,
        bg: Option<&Bitmap8>,
        render_has_bg: bool,
    ) -> Option<Rect> {
        if !self.dirty_flag || self.score > 1_000_000_000 {
            return None;
        }
        let mut x = self.x + self.width;
        let y = self.y;
        self.dirty_flag = false;

        self.erase(vscreen, bg, false);

        if self.score >= 0 {
            let buf = format!("{}", self.score);
            for b in buf.bytes().rev() {
                let digit = (b - b'0') as usize;
                if let Some(ref bmp) = self.char_bmp[digit] {
                    x -= bmp.width;
                    if render_has_bg {
                        gdrv_copy_bitmap_w_transparency(
                            vscreen,
                            bmp.width,
                            bmp.height,
                            x,
                            y,
                            bmp,
                            0,
                            0,
                        );
                    } else {
                        gdrv_copy_bitmap(vscreen, bmp.width, bmp.height, x, y, bmp, 0, 0);
                    }
                }
            }
        }

        Some(Rect { x: self.x, y: self.y, width: self.width, height: self.height })
    }
}
