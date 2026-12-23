//! Palette → RGBA-LUT und Bottom-Up-`Bitmap8` → Top-Down-RGBA-Konvertierung (Schritt D4).
//!
//! Entspricht `video_hal.c` Zeilen 130–166 (`pb_gdrv_display_palette`):
//! - Indizes `0..10` und `246..256` sind die 20 Windows-Systemfarben
//!   (Index `0` = Schwarz `0x000000`, Index `255` = Weiß `0xFFFFFF`).
//! - Indizes `10..246` stammen aus der `BGRA`-Palette von `PINBALL.DAT` (`[B, G, R, A]` → `[R, G, B, 255]`).

use crate::gfx::bitmap::{Bitmap8, Palette};

/// Klassische 10 untere Windows-Systempalettenfarben (RGB).
const WIN_SYS_LOW: [[u8; 3]; 10] = [
    [0x00, 0x00, 0x00], // 0: Schwarz
    [0x80, 0x00, 0x00], // 1: Dunkelrot
    [0x00, 0x80, 0x00], // 2: Dunkelgrün
    [0x80, 0x80, 0x00], // 3: Oliv
    [0x00, 0x00, 0x80], // 4: Dunkelblau
    [0x80, 0x00, 0x80], // 5: Violett
    [0x00, 0x80, 0x80], // 6: Türkis
    [0xC0, 0xC0, 0xC0], // 7: Hellgrau
    [0xC0, 0xDC, 0xC0], // 8: Money Green
    [0xA6, 0xCA, 0xF0], // 9: Sky Blue
];

/// Klassische 10 obere Windows-Systempalettenfarben (RGB, Indizes 246..256).
const WIN_SYS_HIGH: [[u8; 3]; 10] = [
    [0xFF, 0xFB, 0xF0], // 246: Cream
    [0xA0, 0xA0, 0xA4], // 247: Medium Gray
    [0x80, 0x80, 0x80], // 248: Dunkelgrau
    [0xFF, 0x00, 0x00], // 249: Rot
    [0x00, 0xFF, 0x00], // 250: Grün
    [0xFF, 0xFF, 0x00], // 251: Gelb
    [0x00, 0x00, 0xFF], // 252: Blau
    [0xFF, 0x00, 0xFF], // 253: Magenta
    [0x00, 0xFF, 0xFF], // 254: Cyan
    [0xFF, 0xFF, 0xFF], // 255: Weiß
];

impl Palette {
    /// Konvertiert die 256-Farben-`BGRA`-Palette in eine `RGBA8`-Lookup-Tabelle.
    pub fn to_rgba_lut(&self) -> [[u8; 4]; 256] {
        let mut lut = [[0u8, 0u8, 0u8, 255u8]; 256];
        for (i, rgb) in WIN_SYS_LOW.iter().enumerate() {
            lut[i] = [rgb[0], rgb[1], rgb[2], 255];
        }
        for (i, slot) in lut.iter_mut().enumerate().take(246).skip(10) {
            let bgra = self.bgra[i];
            *slot = [bgra[2], bgra[1], bgra[0], 255];
        }
        for (i, rgb) in WIN_SYS_HIGH.iter().enumerate() {
            lut[246 + i] = [rgb[0], rgb[1], rgb[2], 255];
        }
        lut
    }
}

/// Wandelt ein **bottom-up** `Bitmap8` über `lut` in einen **top-down** RGBA8-Puffer um.
/// Erwartet `out.len() == width * abs(height) * 4`.
pub fn blit_to_rgba(bmp: &Bitmap8, lut: &[[u8; 4]; 256], out: &mut [u8]) {
    let w = bmp.width.max(0) as usize;
    let h = bmp.height.unsigned_abs() as usize;
    let stride = bmp.stride.max(0) as usize;
    assert_eq!(out.len(), w * h * 4, "RGBA-Zielpuffer hat falsche Größe");

    for y in 0..h {
        let src_row = (h - 1 - y) * stride;
        let dst_row = y * w * 4;
        for x in 0..w {
            let idx = bmp.pixels[src_row + x] as usize;
            let px = lut[idx];
            let o = dst_row + x * 4;
            out[o..o + 4].copy_from_slice(&px);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn palette_lut_and_bottom_up_rgba_blit_cross_target() {
        let mut bgra = [[0u8; 4]; 256];
        // Index 10: B=0x11, G=0x22, R=0x33 -> RGBA = [0x33, 0x22, 0x11, 0xFF]
        bgra[10] = [0x11, 0x22, 0x33, 0x00];
        // Index 200: B=0xAA, G=0xBB, R=0xCC -> RGBA = [0xCC, 0xBB, 0xAA, 0xFF]
        bgra[200] = [0xAA, 0xBB, 0xCC, 0x00];
        // Index 0 & 255 in Quellpalette absichtlich falsch -> Systemfarben müssen gewinnen
        bgra[0] = [0x55, 0x66, 0x77, 0x00];
        bgra[255] = [0x10, 0x20, 0x30, 0x00];
        let pal = Palette { bgra };
        let lut = pal.to_rgba_lut();

        assert_eq!(lut[0], [0, 0, 0, 255]);
        assert_eq!(lut[255], [255, 255, 255, 255]);
        assert_eq!(lut[10], [0x33, 0x22, 0x11, 255]);
        assert_eq!(lut[200], [0xCC, 0xBB, 0xAA, 255]);

        // 3x2 bottom-up Bitmap mit stride=4 (Padding-Byte 0xEE wird ignoriert)
        let bmp = Bitmap8 {
            width: 3,
            height: 2,
            stride: 4,
            bitmap_type: 2,
            resolution: 0,
            x_pos: 0,
            y_pos: 0,
            // Speicherzeile 0 = untere Bildzeile (y=1), Speicherzeile 1 = obere Bildzeile (y=0)
            pixels: vec![
                0, 200, 255, 0xEE, // bottom row (y=1)
                10, 255, 0, 0xEE,  // top row (y=0)
            ],
        };
        let mut rgba = vec![0u8; 3 * 2 * 4];
        blit_to_rgba(&bmp, &lut, &mut rgba);

        let expected: Vec<u8> = [
            // top row (y=0): [10, 255, 0]
            lut[10], lut[255], lut[0],
            // bottom row (y=1): [0, 200, 255]
            lut[0], lut[200], lut[255],
        ]
        .into_iter()
        .flatten()
        .collect();
        assert_eq!(rgba, expected);
    }
}
