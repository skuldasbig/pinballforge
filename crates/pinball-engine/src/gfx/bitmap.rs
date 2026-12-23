//! 8-Bit-Bitmaps, 16-Bit-Z-Maps und Palette aus `PINBALL.DAT` (Schritt C4).
//!
//! Entspricht `dat_bitmap_header` + `partman_load_records` (Feldtypen 1, 5, 12),
//! `video_hal.c` (`gdrv_create_*`) und `video_sw.c` (`zdrv_pad`, `zdrv_create_zmap`).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitmapError {
    TooShort,
    InvalidDimensions,
    SizeOverflow,
}

impl std::fmt::Display for BitmapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BitmapError::TooShort => write!(f, "Bitmap-/Z-Map-Feld ist zu kurz"),
            BitmapError::InvalidDimensions => write!(f, "Ungültige Bildmaße"),
            BitmapError::SizeOverflow => write!(f, "Pixel-/Z-Puffer größer als erwartet"),
        }
    }
}

impl std::error::Error for BitmapError {}

/// Entspricht `pb_zdrv_pad`: rundet `width` auf das nächste Vielfache von 4 auf.
pub const fn zdrv_pad(width: i32) -> i32 {
    let rem = width & 3;
    if rem != 0 { width - rem + 4 } else { width }
}

/// 8-Bit-Bitmap (bottom-up gespeichert, wie Windows-DIB / `gdrv_bitmap8`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap8 {
    pub width: i32,
    pub height: i32,
    pub stride: i32,
    /// `1` = raw, `2` = DIB (entspricht `gdrv_bitmap8.BitmapType`).
    pub bitmap_type: u8,
    pub resolution: i32,
    pub x_pos: i32,
    pub y_pos: i32,
    pub pixels: Vec<u8>,
}

impl Bitmap8 {
    /// Erzeugt ein `Bitmap8` aus einem DAT-Feld vom Typ 1 (`dat_bitmap_header` + Pixeldaten).
    pub fn from_dat_field(raw: &[u8]) -> Result<Self, BitmapError> {
        if raw.len() < 14 {
            return Err(BitmapError::TooShort);
        }
        let width = i32::from(i16::from_le_bytes([raw[1], raw[2]]));
        let height = i32::from(i16::from_le_bytes([raw[3], raw[4]]));
        let x_pos = i32::from(i16::from_le_bytes([raw[5], raw[6]]));
        let y_pos = i32::from(i16::from_le_bytes([raw[7], raw[8]]));
        let size = u32::from_le_bytes([raw[9], raw[10], raw[11], raw[12]]) as usize;
        let flags = raw[13];

        if width < 0 || height < 0 {
            return Err(BitmapError::InvalidDimensions);
        }
        let is_dib = (flags & 2) != 0;
        let align4 = is_dib || (flags & 1) != 0;
        let mut stride = width;
        if align4 {
            let rem = width % 4;
            if rem != 0 {
                stride += 4 - rem;
            }
        }
        let buf_len = (stride as usize)
            .checked_mul(height as usize)
            .ok_or(BitmapError::SizeOverflow)?;
        let src = raw.get(14..14 + size).ok_or(BitmapError::TooShort)?;
        if src.len() > buf_len {
            return Err(BitmapError::SizeOverflow);
        }
        let mut pixels = vec![0u8; buf_len];
        pixels[..src.len()].copy_from_slice(src);

        Ok(Self {
            width,
            height,
            stride,
            bitmap_type: if is_dib { 2 } else { 1 },
            resolution: 0,
            x_pos,
            y_pos,
            pixels,
        })
    }

    /// Erzeugt ein leeres `Bitmap8` (raw, optional 4-Byte-aligned).
    pub fn new_raw(width: i32, height: i32, align4: bool) -> Result<Self, BitmapError> {
        if width < 0 || height < 0 {
            return Err(BitmapError::InvalidDimensions);
        }
        let mut stride = width;
        if align4 {
            let rem = width % 4;
            if rem != 0 {
                stride += 4 - rem;
            }
        }
        let buf_len = (stride as usize)
            .checked_mul(height as usize)
            .ok_or(BitmapError::SizeOverflow)?;
        Ok(Self {
            width,
            height,
            stride,
            bitmap_type: 1,
            resolution: 0,
            x_pos: 0,
            y_pos: 0,
            pixels: vec![0u8; buf_len],
        })
    }
}

/// 16-Bit-Z-Map (entspricht `zmap_header_type`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZMap {
    pub width: i16,
    pub height: i16,
    pub stride: i16,
    pub resolution: i16,
    /// Roh-Bytes der Z-Werte (`u16 LE`), 1:1 zur C-Repräsentation.
    pub data: Vec<u8>,
}

impl ZMap {
    /// Erzeugt eine `ZMap` aus einem DAT-Feld vom Typ 12 (14-Byte-Header + Z-Daten).
    pub fn from_dat_field(raw: &[u8]) -> Result<Self, BitmapError> {
        if raw.len() < 14 {
            return Err(BitmapError::TooShort);
        }
        let width = i16::from_le_bytes([raw[0], raw[1]]);
        let height = i16::from_le_bytes([raw[2], raw[3]]);
        let stride = i16::from_le_bytes([raw[4], raw[5]]);
        let data = raw[14..].to_vec();
        Ok(Self { width, height, stride, resolution: 0, data })
    }

    pub fn new(width: i16, height: i16) -> Self {
        let stride = zdrv_pad(i32::from(width)) as i16;
        let bytes = (stride.max(0) as usize) * (height.max(0) as usize) * 2;
        Self { width, height, stride, resolution: 0, data: vec![0u8; bytes] }
    }
}

/// 256-Farben-Palette im BGRA-Format (DAT-Feldtyp 5, 1024 Bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub bgra: [[u8; 4]; 256],
}

impl Palette {
    pub fn from_dat_field(raw: &[u8]) -> Result<Self, BitmapError> {
        if raw.len() < 1024 {
            return Err(BitmapError::TooShort);
        }
        let mut bgra = [[0u8; 4]; 256];
        for (i, slot) in bgra.iter_mut().enumerate() {
            slot.copy_from_slice(&raw[i * 4..i * 4 + 4]);
        }
        Ok(Self { bgra })
    }

    pub fn as_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1024);
        for e in &self.bgra {
            out.extend_from_slice(e);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn zdrv_pad_and_bitmap_errors_work_cross_target() {
        assert_eq!(zdrv_pad(0), 0);
        assert_eq!(zdrv_pad(1), 4);
        assert_eq!(zdrv_pad(4), 4);
        assert_eq!(zdrv_pad(5), 8);
        assert_eq!(zdrv_pad(13), 16);

        assert!(matches!(Bitmap8::from_dat_field(&[0u8; 13]), Err(BitmapError::TooShort)));
        assert!(matches!(ZMap::from_dat_field(&[0u8; 13]), Err(BitmapError::TooShort)));
        assert!(matches!(Palette::from_dat_field(&[0u8; 1023]), Err(BitmapError::TooShort)));

        // Negative Breite -> InvalidDimensions
        let mut neg = [0u8; 14];
        neg[1..3].copy_from_slice(&(-4i16).to_le_bytes());
        assert!(matches!(Bitmap8::from_dat_field(&neg), Err(BitmapError::InvalidDimensions)));
        assert!(matches!(Bitmap8::new_raw(-1, 4, false), Err(BitmapError::InvalidDimensions)));

        // Payload groesser als stride * height -> SizeOverflow
        let mut ov = vec![0u8; 24];
        ov[1..3].copy_from_slice(&2i16.to_le_bytes()); // w=2
        ov[3..5].copy_from_slice(&2i16.to_le_bytes()); // h=2 (buf_len=4)
        ov[9..13].copy_from_slice(&10u32.to_le_bytes()); // size=10 > 4
        assert!(matches!(Bitmap8::from_dat_field(&ov), Err(BitmapError::SizeOverflow)));
    }

}
