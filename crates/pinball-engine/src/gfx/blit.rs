//! 8-Bit-Software-Blitter (`gdrv.obj`) und 16-Bit-Z-Buffer-Operationen (`zdrv.obj`)
//! – 1:1-Port von `video_sw.c` (Schritt D1).
//!
//! Bitmaps und Z-Maps liegen **bottom-up** im Speicher (wie Windows-DIBs):
//! Bildschirmzeile `y` liegt im Puffer ab Zeile `abs(height) - h - y`.

use super::bitmap::{Bitmap8, ZMap};

#[inline]
fn abs_i32(v: i32) -> i32 {
    if v < 0 { -v } else { v }
}

#[inline]
fn read_z(zmap: &ZMap, elem_idx: usize) -> u16 {
    let off = elem_idx * 2;
    u16::from_le_bytes([zmap.data[off], zmap.data[off + 1]])
}

#[inline]
fn write_z(zmap: &mut ZMap, elem_idx: usize, val: u16) {
    let off = elem_idx * 2;
    let b = val.to_le_bytes();
    zmap.data[off] = b[0];
    zmap.data[off + 1] = b[1];
}

/// Entspricht `pb_gdrv_fill_bitmap` (`0x010047FA`).
///
/// Original-Quirk aus `video_sw.c:20`: die Startzeile wird mit `bmp.width`
/// berechnet, der Zeilenfortschritt verwendet aber `bmp.stride`.
pub fn gdrv_fill_bitmap(
    bmp: &mut Bitmap8,
    width: i32,
    height: i32,
    x_off: i32,
    y_off: i32,
    color: u8,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let bmp_h = abs_i32(bmp.height);
    let mut dst = ((bmp_h - height - y_off) * bmp.width + x_off) as usize;
    let w = width as usize;
    let stride = bmp.stride as isize;
    for _ in 0..height {
        bmp.pixels[dst..dst + w].fill(color);
        dst = (dst as isize + stride) as usize;
    }
}

/// Entspricht `pb_gdrv_copy_bitmap` (`0x01004870`).
#[allow(clippy::too_many_arguments)]
pub fn gdrv_copy_bitmap(
    dst: &mut Bitmap8,
    width: i32,
    height: i32,
    dst_x: i32,
    dst_y: i32,
    src: &Bitmap8,
    src_x: i32,
    src_y: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let src_h = abs_i32(src.height);
    let dst_h = abs_i32(dst.height);
    let mut s = ((src_h - height - src_y) * src.stride + src_x) as usize;
    let mut d = ((dst_h - height - dst_y) * dst.stride + dst_x) as usize;
    let w = width as usize;
    let s_stride = src.stride as isize;
    let d_stride = dst.stride as isize;
    for _ in 0..height {
        dst.pixels[d..d + w].copy_from_slice(&src.pixels[s..s + w]);
        s = (s as isize + s_stride) as usize;
        d = (d as isize + d_stride) as usize;
    }
}

/// Entspricht `pb_gdrv_copy_bitmap_w_transparency` (`0x010048EC`).
/// Farbe `0` gilt als transparent und lässt das Zielpixel unverändert.
#[allow(clippy::too_many_arguments)]
pub fn gdrv_copy_bitmap_w_transparency(
    dst: &mut Bitmap8,
    width: i32,
    height: i32,
    dst_x: i32,
    dst_y: i32,
    src: &Bitmap8,
    src_x: i32,
    src_y: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let src_h = abs_i32(src.height);
    let dst_h = abs_i32(dst.height);
    let mut s = ((src_h - height - src_y) * src.stride + src_x) as usize;
    let mut d = ((dst_h - height - dst_y) * dst.stride + dst_x) as usize;
    let w = width as usize;
    let s_stride = src.stride as isize;
    let d_stride = dst.stride as isize;
    for _ in 0..height {
        for col in 0..w {
            let px = src.pixels[s + col];
            if px != 0 {
                dst.pixels[d + col] = px;
            }
        }
        s = (s as isize + s_stride) as usize;
        d = (d as isize + d_stride) as usize;
    }
}

/// Entspricht `pb_zdrv_fill` (`0x01004A08`).
pub fn zdrv_fill(
    zmap: &mut ZMap,
    width: i32,
    height: i32,
    x_off: i32,
    y_off: i32,
    fill_depth: u16,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let mut dst = ((i32::from(zmap.height) - height - y_off) * i32::from(zmap.stride) + x_off) as usize;
    let w = width as usize;
    let stride = zmap.stride as isize;
    for _ in 0..height {
        for col in 0..w {
            write_z(zmap, dst + col, fill_depth);
        }
        dst = (dst as isize + stride) as usize;
    }
}

/// Entspricht `pb_zdrv_paint` (`0x01004A76`).
/// Schreibt Pixel **und** Z-Wert wenn `d_z >= s_z` (auch bei `s_px == 0`).
#[allow(clippy::too_many_arguments)]
pub fn zdrv_paint(
    width: i32,
    height: i32,
    dst_bmp: &mut Bitmap8,
    dst_x: i32,
    dst_y: i32,
    dst_zmap: &mut ZMap,
    dst_zx: i32,
    dst_zy: i32,
    src_bmp: &Bitmap8,
    src_x: i32,
    src_y: i32,
    src_zmap: &ZMap,
    src_zx: i32,
    src_zy: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let dst_h = abs_i32(dst_bmp.height);
    let src_h = abs_i32(src_bmp.height);

    let mut s_px = ((src_h - height - src_y) * src_bmp.stride + src_x) as usize;
    let mut d_px = ((dst_h - height - dst_y) * dst_bmp.stride + dst_x) as usize;
    let mut s_z = ((i32::from(src_zmap.height) - height - src_zy) * i32::from(src_zmap.stride) + src_zx) as usize;
    let mut d_z = ((i32::from(dst_zmap.height) - height - dst_zy) * i32::from(dst_zmap.stride) + dst_zx) as usize;

    let w = width as usize;
    let s_px_stride = src_bmp.stride as isize;
    let d_px_stride = dst_bmp.stride as isize;
    let s_z_stride = src_zmap.stride as isize;
    let d_z_stride = dst_zmap.stride as isize;

    for _ in 0..height {
        for col in 0..w {
            let sz = read_z(src_zmap, s_z + col);
            let dz = read_z(dst_zmap, d_z + col);
            if dz >= sz {
                dst_bmp.pixels[d_px + col] = src_bmp.pixels[s_px + col];
                write_z(dst_zmap, d_z + col, sz);
            }
        }
        s_px = (s_px as isize + s_px_stride) as usize;
        d_px = (d_px as isize + d_px_stride) as usize;
        s_z = (s_z as isize + s_z_stride) as usize;
        d_z = (d_z as isize + d_z_stride) as usize;
    }
}

/// Entspricht `pb_zdrv_paint_flat` (`0x01004B75`).
/// Schreibt nur das Pixel (Z-Buffer bleibt unverändert), wenn `px != 0 && d_z > depth` (echt größer!).
#[allow(clippy::too_many_arguments)]
pub fn zdrv_paint_flat(
    width: i32,
    height: i32,
    dst_bmp: &mut Bitmap8,
    dst_x: i32,
    dst_y: i32,
    dst_zmap: &ZMap,
    dst_zx: i32,
    dst_zy: i32,
    src_bmp: &Bitmap8,
    src_x: i32,
    src_y: i32,
    depth: u16,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let dst_h = abs_i32(dst_bmp.height);
    let src_h = abs_i32(src_bmp.height);

    let mut s_px = ((src_h - height - src_y) * src_bmp.stride + src_x) as usize;
    let mut d_px = ((dst_h - height - dst_y) * dst_bmp.stride + dst_x) as usize;
    let mut d_z = ((i32::from(dst_zmap.height) - height - dst_zy) * i32::from(dst_zmap.stride) + dst_zx) as usize;

    let w = width as usize;
    let s_px_stride = src_bmp.stride as isize;
    let d_px_stride = dst_bmp.stride as isize;
    let d_z_stride = dst_zmap.stride as isize;

    for _ in 0..height {
        for col in 0..w {
            let px = src_bmp.pixels[s_px + col];
            if px != 0 && read_z(dst_zmap, d_z + col) > depth {
                dst_bmp.pixels[d_px + col] = px;
            }
        }
        s_px = (s_px as isize + s_px_stride) as usize;
        d_px = (d_px as isize + d_px_stride) as usize;
        d_z = (d_z as isize + d_z_stride) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_assets::crc::crc32;

    const VEC: &str = include_str!("../../../../tests/vectors/video_sw.vec");

    struct VecRng(u64);
    impl VecRng {
        fn new(seed: u64) -> Self {
            Self(if seed != 0 { seed } else { 0x9E37_79B9_7F4A_7C15 })
        }
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
    }

    fn fill_bytes(len: usize, seed: u64, sparse_zero: bool) -> Vec<u8> {
        let mut r = VecRng::new(seed);
        (0..len)
            .map(|_| {
                let v = r.next();
                if sparse_zero && (v & 3) == 0 {
                    0
                } else {
                    ((v >> 8) & 0xFF) as u8
                }
            })
            .collect()
    }

    fn fill_zmap_bytes(count: usize, seed: u64, range_mod: u16) -> Vec<u8> {
        let mut r = VecRng::new(seed);
        let mut out = Vec::with_capacity(count * 2);
        for _ in 0..count {
            let v = r.next();
            let raw = (v >> 16) as u16;
            let val = if range_mod != 0 { raw % range_mod } else { raw };
            out.extend_from_slice(&val.to_le_bytes());
        }
        out
    }

    fn make_bmp(w: i32, h: i32, s: i32, pixels: Vec<u8>) -> Bitmap8 {
        Bitmap8 {
            width: w,
            height: h,
            stride: s,
            bitmap_type: 1,
            resolution: 0,
            x_pos: 0,
            y_pos: 0,
            pixels,
        }
    }

    fn make_zmap(w: i16, h: i16, s: i16, data: Vec<u8>) -> ZMap {
        ZMap { width: w, height: h, stride: s, resolution: 0, data }
    }

    fn parse_kv_i32(tokens: &[&str], key: &str) -> i32 {
        parse_kv_u32(tokens, key) as i32
    }

    fn parse_kv_u32(tokens: &[&str], key: &str) -> u32 {
        let prefix = format!("{key}=");
        for t in tokens {
            if let Some(hex) = t.strip_prefix(&prefix) {
                return u32::from_str_radix(hex, 16).unwrap();
            }
        }
        panic!("Schlüssel '{key}' fehlt in Zeile: {:?}", tokens);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn video_sw_vectors_match_c_bit_for_bit() {
        let mut counts = [0usize; 6];
        for (lineno, line) in VEC.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let t: Vec<&str> = line.split_whitespace().collect();
            let ln = lineno + 1;
            match t[0] {
                "fill_bmp" => {
                    counts[0] += 1;
                    let bw = parse_kv_i32(&t, "bw");
                    let bh = parse_kv_i32(&t, "bh");
                    let bs = parse_kv_i32(&t, "bs");
                    let rw = parse_kv_i32(&t, "rw");
                    let rh = parse_kv_i32(&t, "rh");
                    let x = parse_kv_i32(&t, "x");
                    let y = parse_kv_i32(&t, "y");
                    let col = parse_kv_u32(&t, "col") as u8;
                    let seed = parse_kv_u32(&t, "seed") as u64;
                    let exp = parse_kv_u32(&t, "crc");
                    let len = (bs as usize) * (bh.unsigned_abs() as usize);
                    let mut bmp = make_bmp(bw, bh, bs, fill_bytes(len, seed, false));
                    gdrv_fill_bitmap(&mut bmp, rw, rh, x, y, col);
                    assert_eq!(crc32(&bmp.pixels), exp, "fill_bmp line {ln}");
                }
                "copy_bmp" | "copy_tr" => {
                    let is_tr = t[0] == "copy_tr";
                    counts[if is_tr { 2 } else { 1 }] += 1;
                    let dw = parse_kv_i32(&t, "dw");
                    let dh = parse_kv_i32(&t, "dh");
                    let ds = parse_kv_i32(&t, "ds");
                    let sw = parse_kv_i32(&t, "sw");
                    let sh = parse_kv_i32(&t, "sh");
                    let ss = parse_kv_i32(&t, "ss");
                    let rw = parse_kv_i32(&t, "rw");
                    let rh = parse_kv_i32(&t, "rh");
                    let dx = parse_kv_i32(&t, "dx");
                    let dy = parse_kv_i32(&t, "dy");
                    let sx = parse_kv_i32(&t, "sx");
                    let sy = parse_kv_i32(&t, "sy");
                    let dseed = parse_kv_u32(&t, "dseed") as u64;
                    let sseed = parse_kv_u32(&t, "sseed") as u64;
                    let exp = parse_kv_u32(&t, "crc");
                    let dlen = (ds as usize) * (dh.unsigned_abs() as usize);
                    let slen = (ss as usize) * (sh.unsigned_abs() as usize);
                    let mut dst = make_bmp(dw, dh, ds, fill_bytes(dlen, dseed, false));
                    let src = make_bmp(sw, sh, ss, fill_bytes(slen, sseed, is_tr));
                    if is_tr {
                        gdrv_copy_bitmap_w_transparency(&mut dst, rw, rh, dx, dy, &src, sx, sy);
                    } else {
                        gdrv_copy_bitmap(&mut dst, rw, rh, dx, dy, &src, sx, sy);
                    }
                    assert_eq!(crc32(&dst.pixels), exp, "{} line {ln}", t[0]);
                }
                "zfill" => {
                    counts[3] += 1;
                    let zw = parse_kv_i32(&t, "zw") as i16;
                    let zh = parse_kv_i32(&t, "zh") as i16;
                    let zs = parse_kv_i32(&t, "zs") as i16;
                    let rw = parse_kv_i32(&t, "rw");
                    let rh = parse_kv_i32(&t, "rh");
                    let x = parse_kv_i32(&t, "x");
                    let y = parse_kv_i32(&t, "y");
                    let depth = parse_kv_u32(&t, "depth") as u16;
                    let seed = parse_kv_u32(&t, "seed") as u64;
                    let exp = parse_kv_u32(&t, "crc");
                    let cnt = (zs as usize) * (zh as usize);
                    let mut z = make_zmap(zw, zh, zs, fill_zmap_bytes(cnt, seed, 0));
                    zdrv_fill(&mut z, rw, rh, x, y, depth);
                    assert_eq!(crc32(&z.data), exp, "zfill line {ln}");
                }
                "zpaint" => {
                    counts[4] += 1;
                    let rw = parse_kv_i32(&t, "rw");
                    let rh = parse_kv_i32(&t, "rh");
                    let dw = parse_kv_i32(&t, "dw");
                    let dh = parse_kv_i32(&t, "dh");
                    let ds = parse_kv_i32(&t, "ds");
                    let dx = parse_kv_i32(&t, "dx");
                    let dy = parse_kv_i32(&t, "dy");
                    let dzw = parse_kv_i32(&t, "dzw") as i16;
                    let dzh = parse_kv_i32(&t, "dzh") as i16;
                    let dzs = parse_kv_i32(&t, "dzs") as i16;
                    let dzx = parse_kv_i32(&t, "dzx");
                    let dzy = parse_kv_i32(&t, "dzy");
                    let sw = parse_kv_i32(&t, "sw");
                    let sh = parse_kv_i32(&t, "sh");
                    let ss = parse_kv_i32(&t, "ss");
                    let sx = parse_kv_i32(&t, "sx");
                    let sy = parse_kv_i32(&t, "sy");
                    let szw = parse_kv_i32(&t, "szw") as i16;
                    let szh = parse_kv_i32(&t, "szh") as i16;
                    let szs = parse_kv_i32(&t, "szs") as i16;
                    let szx = parse_kv_i32(&t, "szx");
                    let szy = parse_kv_i32(&t, "szy");
                    let zmod = parse_kv_u32(&t, "zmod") as u16;
                    let seed = parse_kv_u32(&t, "seed") as u64;
                    let exp_d = parse_kv_u32(&t, "dcrc");
                    let exp_z = parse_kv_u32(&t, "zcrc");
                    let mut dbmp = make_bmp(dw, dh, ds, fill_bytes((ds * dh) as usize, seed, false));
                    let sbmp = make_bmp(sw, sh, ss, fill_bytes((ss * sh) as usize, seed + 0x100, true));
                    let mut dz = make_zmap(dzw, dzh, dzs, fill_zmap_bytes((dzs as usize) * (dzh as usize), seed + 0x200, zmod));
                    let sz = make_zmap(szw, szh, szs, fill_zmap_bytes((szs as usize) * (szh as usize), seed + 0x300, zmod));
                    zdrv_paint(rw, rh, &mut dbmp, dx, dy, &mut dz, dzx, dzy, &sbmp, sx, sy, &sz, szx, szy);
                    assert_eq!(crc32(&dbmp.pixels), exp_d, "zpaint dcrc line {ln}");
                    assert_eq!(crc32(&dz.data), exp_z, "zpaint zcrc line {ln}");
                }
                "zpaint_flat" => {
                    counts[5] += 1;
                    let rw = parse_kv_i32(&t, "rw");
                    let rh = parse_kv_i32(&t, "rh");
                    let dw = parse_kv_i32(&t, "dw");
                    let dh = parse_kv_i32(&t, "dh");
                    let ds = parse_kv_i32(&t, "ds");
                    let dx = parse_kv_i32(&t, "dx");
                    let dy = parse_kv_i32(&t, "dy");
                    let dzw = parse_kv_i32(&t, "dzw") as i16;
                    let dzh = parse_kv_i32(&t, "dzh") as i16;
                    let dzs = parse_kv_i32(&t, "dzs") as i16;
                    let dzx = parse_kv_i32(&t, "dzx");
                    let dzy = parse_kv_i32(&t, "dzy");
                    let sw = parse_kv_i32(&t, "sw");
                    let sh = parse_kv_i32(&t, "sh");
                    let ss = parse_kv_i32(&t, "ss");
                    let sx = parse_kv_i32(&t, "sx");
                    let sy = parse_kv_i32(&t, "sy");
                    let depth = parse_kv_u32(&t, "depth") as u16;
                    let zmod = parse_kv_u32(&t, "zmod") as u16;
                    let seed = parse_kv_u32(&t, "seed") as u64;
                    let exp_d = parse_kv_u32(&t, "dcrc");
                    let exp_z = parse_kv_u32(&t, "zcrc");
                    let mut dbmp = make_bmp(dw, dh, ds, fill_bytes((ds * dh) as usize, seed, false));
                    let sbmp = make_bmp(sw, sh, ss, fill_bytes((ss * sh) as usize, seed + 0x100, true));
                    let dz = make_zmap(dzw, dzh, dzs, fill_zmap_bytes((dzs as usize) * (dzh as usize), seed + 0x200, zmod));
                    zdrv_paint_flat(rw, rh, &mut dbmp, dx, dy, &dz, dzx, dzy, &sbmp, sx, sy, depth);
                    assert_eq!(crc32(&dbmp.pixels), exp_d, "zpaint_flat dcrc line {ln}");
                    assert_eq!(crc32(&dz.data), exp_z, "zpaint_flat zcrc line {ln}");
                }
                other => panic!("Unbekannte Vektorzeile {ln}: {other}"),
            }
        }
        assert_eq!(counts, [60, 60, 60, 60, 60, 60]);
    }
}
