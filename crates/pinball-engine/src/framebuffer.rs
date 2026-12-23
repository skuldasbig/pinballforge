//! CPU-Framebuffer (RGBA8). Der Software-Renderer schreibt hierhin, die App zeigt ihn als Textur.

/// Platzhalter-Groesse (Standard-Tisch, Original: 600x416). Wird bei der Portierung von `render.c` bestaetigt.
pub const TABLE_WIDTH: usize = 600;
pub const TABLE_HEIGHT: usize = 416;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Framebuffer {
    pub width: usize,
    pub height: usize,
    /// RGBA, 4 Byte pro Pixel, Zeile fuer Zeile.
    pub pixels: Vec<u8>,
}

impl Framebuffer {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![0; width * height * 4] }
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        let i = (y * self.width + x) * 4;
        self.pixels[i..i + 4].copy_from_slice(&rgba);
    }

    /// Deterministisches Testbild (Verlauf + Raster). Dient nur dem Scaffold.
    pub fn test_pattern(&mut self, frame: u32) {
        for y in 0..self.height {
            for x in 0..self.width {
                let grid = (x % 40 == 0) || (y % 40 == 0);
                let c = if grid {
                    [255, 255, 255, 255]
                } else {
                    [
                        (x * 255 / self.width) as u8,
                        (y * 255 / self.height) as u8,
                        (frame % 256) as u8,
                        255,
                    ]
                };
                self.set_pixel(x, y, c);
            }
        }
    }

    /// CRC32 ueber die Pixeldaten (fuer Golden-Trace-Vergleiche).
    pub fn crc32(&self) -> u32 {
        crc32(&self.pixels)
    }
}

/// Einfaches CRC32 (IEEE 802.3), ohne externe Abhaengigkeit.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn crc32_known_vector() {
        // Standardtestvektor
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn test_pattern_is_deterministic() {
        let mut a = Framebuffer::new(TABLE_WIDTH, TABLE_HEIGHT);
        let mut b = Framebuffer::new(TABLE_WIDTH, TABLE_HEIGHT);
        a.test_pattern(7);
        b.test_pattern(7);
        assert_eq!(a.crc32(), b.crc32());
        b.test_pattern(8);
        assert_ne!(a.crc32(), b.crc32());
    }

    /// Fester Referenzwert: muss auf nativ UND wasm32 identisch sein (Cross-Target-Gleichheit).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn test_pattern_crc_is_pinned() {
        let mut fb = Framebuffer::new(TABLE_WIDTH, TABLE_HEIGHT);
        fb.test_pattern(0);
        assert_eq!(fb.crc32(), 0xCF632232);
    }
}
