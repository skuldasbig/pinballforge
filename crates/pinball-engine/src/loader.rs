//! Tabellen-Loader (1:1-Port von `loader.c`, Schritt C5).
//!
//! Arbeitet rein auf einem geparsten [`pinball_assets::dat::DatFile`] – kein `unsafe`,
//! kein Dateisystem.

use crate::math::Vec3;
use pinball_assets::dat::DatFile;

pub const MAX_SOUND_LIST: usize = 65;

/// Entspricht `visualKickerStruct`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VisualKicker {
    pub threshold: f32,
    pub boost: f32,
    pub throw_ball_mult: f32,
    pub throw_ball_angle: Vec3,
    pub throw_ball_angle_mult: f32,
    pub hard_hit_sound_id: i32,
}

/// Entspricht `visualStruct` (mit Gruppen-Indizes statt Rohzeigern).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VisualStruct {
    pub smoothness: f32,
    pub elasticity: f32,
    pub float_arr_count: i32,
    pub float_arr: Vec<f32>,
    pub soft_hit_sound_id: i32,
    pub kicker: VisualKicker,
    pub collision_group: u32,
    pub sound_index_4: i32,
    pub sound_index_3: i32,
    /// Gruppen-Index der Bitmap (Feldtyp 1), falls vorhanden.
    pub bitmap_group: Option<usize>,
    /// Gruppen-Index der Z-Map (Feldtyp 12), falls vorhanden.
    pub zmap_group: Option<usize>,
}

impl VisualStruct {
    /// Entspricht `pb_loader_default_vsi`.
    pub fn default_vsi() -> Self {
        Self {
            smoothness: f32::from_bits(0x3F73_3333), // 0.95f
            elasticity: f32::from_bits(0x3F19_999A), // 0.60f
            float_arr_count: 0,
            float_arr: Vec::new(),
            soft_hit_sound_id: 0,
            kicker: VisualKicker {
                threshold: f32::from_bits(0x51A7_A358), // 89999998976.0f
                hard_hit_sound_id: 0,
                ..VisualKicker::default()
            },
            collision_group: 0,
            sound_index_4: 0,
            sound_index_3: 0,
            bitmap_group: None,
            zmap_group: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoaderSoundEntry {
    pub group_index: i32,
    pub loaded: i32,
    pub duration: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderError {
    pub error_code: i32,
    pub caption_code: i32,
}

fn rd_i16_le(bytes: &[u8], idx: usize) -> Option<i16> {
    let off = idx.checked_mul(2)?;
    let s = bytes.get(off..off + 2)?;
    Some(i16::from_le_bytes([s[0], s[1]]))
}

fn rd_f32_le(bytes: &[u8], idx: usize) -> Option<f32> {
    let off = idx.checked_mul(4)?;
    let s = bytes.get(off..off + 4)?;
    Some(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn key_from_f32(v: f32) -> i16 {
    f64::from(v).floor() as i32 as i16
}

/// Tabellen-Loader mit 1-basierter Sound-Liste (wie `g_pb_loader_sound_list[65]`).
pub struct Loader<'a> {
    dat: &'a DatFile,
    pub sound_list: Vec<LoaderSoundEntry>,
}

impl<'a> Loader<'a> {
    /// Entspricht `pb_loader_loadfrom`.
    pub fn from_dat(dat: &'a DatFile) -> Self {
        let mut sound_list = vec![LoaderSoundEntry { group_index: 0, loaded: 0, duration: 0.0 }];
        for (i, _grp) in dat.groups.iter().enumerate() {
            if let Some(hdr) = dat.field(i, 0)
                && rd_i16_le(hdr, 0) == Some(202)
                && sound_list.len() < MAX_SOUND_LIST
            {
                sound_list.push(LoaderSoundEntry {
                    group_index: i as i32,
                    loaded: 0,
                    duration: 0.0,
                });
            }
        }
        Self { dat, sound_list }
    }

    pub fn dat(&self) -> &'a DatFile {
        self.dat
    }

    /// Entspricht `pb_loader_query_handle`.
    pub fn query_handle(&self, name: &str) -> Option<usize> {
        self.dat.record_labeled(name)
    }

    /// Entspricht `pb_loader_query_name`.
    pub fn query_name(&self, group_index: usize) -> Option<&str> {
        let raw = self.dat.field(group_index, 3)?;
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        std::str::from_utf8(&raw[..end]).ok()
    }

    /// Entspricht `pb_loader_query_visual_states`.
    pub fn query_visual_states(&self, group_index: usize) -> i32 {
        if let Some(iva) = self.dat.field(group_index, 10)
            && rd_i16_le(iva, 0) == Some(100)
            && let Some(states) = rd_i16_le(iva, 1)
        {
            return i32::from(states);
        }
        1
    }

    /// Entspricht `pb_loader_state_id`.
    pub fn state_id(&self, group_index: usize, group_flag: i32) -> Result<usize, LoaderError> {
        let states = self.query_visual_states(group_index) as i16;
        if states <= 0 {
            return Err(LoaderError { error_code: 0x0C, caption_code: 0x18 });
        }
        let hdr = self.dat.field(group_index, 0).ok_or(LoaderError { error_code: 1, caption_code: 0x18 })?;
        if rd_i16_le(hdr, 0) != Some(200) {
            return Err(LoaderError { error_code: 5, caption_code: 0x18 });
        }
        if group_flag > i32::from(states) || group_flag < 0 {
            return Err(LoaderError { error_code: 0x0C, caption_code: 0x18 });
        }
        if group_flag == 0 {
            return Ok(group_index);
        }
        let sid = group_index + group_flag as usize;
        let shdr = self.dat.field(sid, 0).ok_or(LoaderError { error_code: 1, caption_code: 0x18 })?;
        if rd_i16_le(shdr, 0) != Some(201) {
            return Err(LoaderError { error_code: 6, caption_code: 0x18 });
        }
        Ok(sid)
    }

    /// Entspricht `pb_loader_query_float_attribute` (liefert alle `f32`-Werte nach dem Attribut-ID-Kopf).
    pub fn query_float_attribute(
        &self,
        group_index: usize,
        group_flag: i32,
        attr_id: i32,
    ) -> Result<Vec<f32>, LoaderError> {
        let sid = self.state_id(group_index, group_flag).map_err(|_| LoaderError { error_code: 0x10, caption_code: 0x16 })?;
        for nth in 0.. {
            let Some(fva) = self.dat.field_nth(sid, 11, nth) else {
                return Err(LoaderError { error_code: 0x0D, caption_code: 0x16 });
            };
            let head = rd_f32_le(fva, 0).ok_or(LoaderError { error_code: 0x0D, caption_code: 0x16 })?;
            if i32::from(key_from_f32(head)) == attr_id {
                let count = fva.len() / 4;
                let mut out = Vec::with_capacity(count.saturating_sub(1));
                for k in 1..count {
                    if let Some(v) = rd_f32_le(fva, k) {
                        out.push(v);
                    }
                }
                return Ok(out);
            }
        }
        unreachable!()
    }

    /// Entspricht `pb_loader_query_iattribute`.
    /// Bewahrt die Original-Eigenheit: `out_count` basiert auf der Größe des 0. Feld-10-Eintrags.
    pub fn query_iattribute(&self, group_index: usize, attr_id: i32) -> Result<Vec<i16>, LoaderError> {
        for nth in 0.. {
            let Some(iva) = self.dat.field_nth(group_index, 10, nth) else {
                return Err(LoaderError { error_code: 2, caption_code: 0x17 });
            };
            let id = rd_i16_le(iva, 0).ok_or(LoaderError { error_code: 2, caption_code: 0x17 })?;
            if i32::from(id) == attr_id {
                let sz0 = self.dat.field_size(group_index, 10);
                let out_count = (sz0 / 2).saturating_sub(1);
                let mut out = Vec::with_capacity(out_count);
                for k in 0..out_count {
                    out.push(rd_i16_le(iva, k + 1).unwrap_or(0));
                }
                return Ok(out);
            }
        }
        unreachable!()
    }

    /// Entspricht `pb_loader_get_sound_id`.
    /// `sound_size`: Dateigröße des WAVs in Bytes (oder `None` für `quick_flag`/unbekannt).
    pub fn get_sound_id<F>(&mut self, group_index: i32, mut wav_file_size: F) -> Result<i32, LoaderError>
    where
        F: FnMut(&str) -> Option<i32>,
    {
        let Some(idx) = self.sound_list.iter().enumerate().skip(1).find(|(_, e)| e.group_index == group_index).map(|(i, _)| i) else {
            return Err(LoaderError { error_code: 0x19, caption_code: 0x1A });
        };

        if self.sound_list[idx].loaded == 0 {
            let grp = self.sound_list[idx].group_index;
            self.sound_list[idx].duration = 0.0;
            if grp > 0
                && let Some(hdr) = self.dat.field(grp as usize, 0)
                && rd_i16_le(hdr, 0) == Some(202)
            {
                let size = self
                    .dat
                    .field(grp as usize, 9)
                    .and_then(|raw| {
                        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                        std::str::from_utf8(&raw[..end]).ok()
                    })
                    .and_then(&mut wav_file_size)
                    .unwrap_or(-1);
                self.sound_list[idx].duration = pinball_assets::wav::loader_sound_duration(size);
            }
        }
        self.sound_list[idx].loaded += 1;
        Ok(idx as i32)
    }

    /// Entspricht `pb_loader_material`.
    pub fn material<F>(&mut self, group_index: i32, visual: &mut VisualStruct, wav_file_size: &mut F) -> Result<(), LoaderError>
    where
        F: FnMut(&str) -> Option<i32>,
    {
        if group_index < 0 {
            return Err(LoaderError { error_code: 0, caption_code: 0x15 });
        }
        let group_index = group_index as usize;
        let hdr = self.dat.field(group_index, 0).ok_or(LoaderError { error_code: 1, caption_code: 0x15 })?;
        if rd_i16_le(hdr, 0) != Some(300) {
            return Err(LoaderError { error_code: 3, caption_code: 0x15 });
        }
        let fva = self.dat.field(group_index, 11).ok_or(LoaderError { error_code: 0x0B, caption_code: 0x15 })?;
        let count = fva.len() >> 2;
        let mut i = 0usize;
        while i < count {
            let key = key_from_f32(rd_f32_le(fva, i).unwrap_or(0.0));
            i += 1;
            match key {
                301 => {
                    visual.smoothness = rd_f32_le(fva, i).unwrap_or(0.0);
                    i += 1;
                }
                302 => {
                    visual.elasticity = rd_f32_le(fva, i).unwrap_or(0.0);
                    i += 1;
                }
                304 => {
                    let snd_grp = key_from_f32(rd_f32_le(fva, i).unwrap_or(0.0));
                    i += 1;
                    visual.soft_hit_sound_id = self.get_sound_id(i32::from(snd_grp), &mut *wav_file_size)?;
                }
                _ => return Err(LoaderError { error_code: 9, caption_code: 0x15 }),
            }
        }
        Ok(())
    }

    /// Entspricht `pb_loader_kicker`.
    pub fn kicker<F>(&mut self, group_index: i32, kicker: &mut VisualKicker, wav_file_size: &mut F) -> Result<(), LoaderError>
    where
        F: FnMut(&str) -> Option<i32>,
    {
        if group_index < 0 {
            return Err(LoaderError { error_code: 0, caption_code: 0x14 });
        }
        let group_index = group_index as usize;
        let hdr = self.dat.field(group_index, 0).ok_or(LoaderError { error_code: 1, caption_code: 0x14 })?;
        if rd_i16_le(hdr, 0) != Some(400) {
            return Err(LoaderError { error_code: 4, caption_code: 0x14 });
        }
        let fva = self.dat.field(group_index, 11).ok_or(LoaderError { error_code: 0x0B, caption_code: 0x14 })?;
        let count = fva.len() >> 2;
        let mut i = 0usize;
        while i < count {
            let key = key_from_f32(rd_f32_le(fva, i).unwrap_or(0.0));
            i += 1;
            match key {
                401 => { kicker.threshold = rd_f32_le(fva, i).unwrap_or(0.0); i += 1; }
                402 => { kicker.boost = rd_f32_le(fva, i).unwrap_or(0.0); i += 1; }
                403 => { kicker.throw_ball_mult = rd_f32_le(fva, i).unwrap_or(0.0); i += 1; }
                404 => {
                    kicker.throw_ball_angle = Vec3 {
                        x: rd_f32_le(fva, i).unwrap_or(0.0),
                        y: rd_f32_le(fva, i + 1).unwrap_or(0.0),
                        z: rd_f32_le(fva, i + 2).unwrap_or(0.0),
                    };
                    i += 3;
                }
                405 => { kicker.throw_ball_angle_mult = rd_f32_le(fva, i).unwrap_or(0.0); i += 1; }
                406 => {
                    let snd_grp = key_from_f32(rd_f32_le(fva, i).unwrap_or(0.0));
                    i += 1;
                    kicker.hard_hit_sound_id = self.get_sound_id(i32::from(snd_grp), &mut *wav_file_size)?;
                }
                _ => return Err(LoaderError { error_code: 0x0A, caption_code: 0x14 }),
            }
        }
        Ok(())
    }

    /// Entspricht `pb_loader_query_visual`.
    pub fn query_visual<F>(&mut self, group_index: usize, group_flag: i32, mut wav_file_size: F) -> Result<VisualStruct, LoaderError>
    where
        F: FnMut(&str) -> Option<i32>,
    {
        let mut visual = VisualStruct::default_vsi();
        let sid = self.state_id(group_index, group_flag).map_err(|_| LoaderError { error_code: 0x10, caption_code: 0x12 })?;

        visual.bitmap_group = self.dat.field(sid, 1).map(|_| sid);
        visual.zmap_group = self.dat.field(sid, 12).map(|_| sid);

        if let Some(iva) = self.dat.field(sid, 10) {
            let count = iva.len() >> 1;
            let mut i = 0usize;
            while i < count {
                let key = rd_i16_le(iva, i).unwrap_or(0);
                i += 1;
                match key {
                    100 => {
                        if group_flag != 0 {
                            return Err(LoaderError { error_code: 7, caption_code: 0x12 });
                        }
                        i += 1;
                    }
                    300 => {
                        let mat_grp = i32::from(rd_i16_le(iva, i).unwrap_or(0));
                        i += 1;
                        self.material(mat_grp, &mut visual, &mut wav_file_size)
                            .map_err(|_| LoaderError { error_code: 0x0F, caption_code: 0x12 })?;
                    }
                    304 => {
                        let snd_grp = i32::from(rd_i16_le(iva, i).unwrap_or(0));
                        i += 1;
                        visual.soft_hit_sound_id = self.get_sound_id(snd_grp, &mut wav_file_size)?;
                    }
                    400 => {
                        let kick_grp = i32::from(rd_i16_le(iva, i).unwrap_or(0));
                        i += 1;
                        self.kicker(kick_grp, &mut visual.kicker, &mut wav_file_size)
                            .map_err(|_| LoaderError { error_code: 0x0E, caption_code: 0x12 })?;
                    }
                    406 => {
                        let snd_grp = i32::from(rd_i16_le(iva, i).unwrap_or(0));
                        i += 1;
                        visual.kicker.hard_hit_sound_id = self.get_sound_id(snd_grp, &mut wav_file_size)?;
                    }
                    602 => {
                        let bit = (rd_i16_le(iva, i).unwrap_or(0) as u8) & 31;
                        i += 1;
                        visual.collision_group |= 1u32 << bit;
                    }
                    1100 => {
                        let snd_grp = i32::from(rd_i16_le(iva, i).unwrap_or(0));
                        i += 1;
                        visual.sound_index_4 = self.get_sound_id(snd_grp, &mut wav_file_size)?;
                    }
                    1101 => {
                        let snd_grp = i32::from(rd_i16_le(iva, i).unwrap_or(0));
                        i += 1;
                        visual.sound_index_3 = self.get_sound_id(snd_grp, &mut wav_file_size)?;
                    }
                    1500 => {
                        i += 8;
                    }
                    _ => return Err(LoaderError { error_code: 9, caption_code: 0x12 }),
                }
            }
        }

        if visual.collision_group == 0 {
            visual.collision_group = 1;
        }

        if let Some(fva) = self.dat.field(sid, 11)
            && rd_f32_le(fva, 0) == Some(600.0)
        {
            let nfloats = fva.len() >> 2;
            let mut arr_count = (nfloats as i32 / 2) - 2;
            let fp1 = rd_f32_le(fva, 1).unwrap_or(0.0);
            let shape = (f64::from(fp1).floor() - 1.0) as i32 as i16;
            if shape == 0 {
                arr_count = 1;
            } else if shape == 1 {
                arr_count = 2;
            } else if i32::from(shape) != arr_count {
                return Err(LoaderError { error_code: 8, caption_code: 0x12 });
            }
            visual.float_arr_count = arr_count;
            let mut arr = Vec::with_capacity(nfloats.saturating_sub(2));
            for k in 2..nfloats {
                if let Some(v) = rd_f32_le(fva, k) {
                    arr.push(v);
                }
            }
            visual.float_arr = arr;
        }

        Ok(visual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn loader_error_paths_work_cross_target() {
        let dat = DatFile { app_name: String::new(), description: String::new(), groups: Vec::new() };
        let mut loader = Loader::from_dat(&dat);
        let mut no_wav = |_: &str| None;
        let mut vs = VisualStruct::default_vsi();
        assert_eq!(loader.material(-1, &mut vs, &mut no_wav).unwrap_err().error_code, 0);
        assert_eq!(loader.kicker(-1, &mut vs.kicker, &mut no_wav).unwrap_err().error_code, 0);
        assert_eq!(loader.state_id(0, 0).unwrap_err().error_code, 1);
        assert_eq!(loader.get_sound_id(0, no_wav).unwrap_err().error_code, 0x19);
    }

}
