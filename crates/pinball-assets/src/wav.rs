//! RIFF/WAV-Parser (1:1-Port von `pb_wav_load_file` in `clean/sound.c`, Schritt C6).
//!
//! Konvertiert PCM 8/16-Bit (mono/stereo) in mono 16-Bit signed PCM @ `11025 Hz`.

/// Ziel-Abtastrate des Software-Mixers (`PB_SOUND_SAMPLE_RATE` in `sound.h`).
pub const SOUND_SAMPLE_RATE: u32 = 11_025;

/// Exakte IEEE-754-Konstante aus `loader.c` (`0x3F17D4CE4A19B16E` ≈ `1.0 / 11000.0`).
const LOADER_INV_RATE: f64 = f64::from_bits(0x3F17_D4CE_4A19_B16E);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WavClip {
    pub samples: Vec<i16>,
    pub orig_rate: u32,
    pub orig_channels: u16,
    pub orig_bits: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WavError {
    TooShort,
    BadHeader,
    UnsupportedFormat,
    EmptyData,
}

impl std::fmt::Display for WavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WavError::TooShort => write!(f, "WAV-Datei ist zu kurz"),
            WavError::BadHeader => write!(f, "Ungültiger RIFF/WAVE-Header"),
            WavError::UnsupportedFormat => write!(f, "Nicht unterstütztes WAV-Format (erwartet PCM 8/16-Bit mono/stereo)"),
            WavError::EmptyData => write!(f, "WAV-Datei enthält keine Audiodaten"),
        }
    }
}

impl std::error::Error for WavError {}

/// Berechnet `loader_sound_entry.Duration` identisch zu `pb_loader_get_sound_id` in `loader.c`.
pub fn loader_sound_duration(file_size: i32) -> f32 {
    (f64::from(file_size) * LOADER_INV_RATE) as f32
}

/// Parst eine RIFF/WAV-Datei im Speicher (identisch zu `pb_wav_load_file`).
pub fn parse_wav(buf: &[u8]) -> Result<WavClip, WavError> {
    if buf.len() < 44 {
        return Err(WavError::TooShort);
    }
    if &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
        return Err(WavError::BadHeader);
    }

    let mut have_fmt = false;
    let mut fmt_tag = 0u16;
    let mut channels = 0u16;
    let mut rate = 0u32;
    let mut bits = 0u16;
    let mut pcm_data: Option<&[u8]> = None;

    let mut pos = 12usize;
    while pos + 8 <= buf.len() {
        let id = &buf[pos..pos + 4];
        let mut csize = u32::from_le_bytes([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]) as usize;
        let data_start = pos + 8;
        if data_start.saturating_add(csize) > buf.len() {
            csize = buf.len() - data_start;
        }
        let cdata = &buf[data_start..data_start + csize];
        if id == b"fmt " && csize >= 16 {
            fmt_tag = u16::from_le_bytes([cdata[0], cdata[1]]);
            channels = u16::from_le_bytes([cdata[2], cdata[3]]);
            rate = u32::from_le_bytes([cdata[4], cdata[5], cdata[6], cdata[7]]);
            bits = u16::from_le_bytes([cdata[14], cdata[15]]);
            have_fmt = true;
        } else if id == b"data" {
            pcm_data = Some(cdata);
        }
        pos = data_start + csize + (csize & 1);
    }

    let Some(pcm) = pcm_data else {
        return Err(WavError::EmptyData);
    };
    if !have_fmt
        || fmt_tag != 1
        || rate == 0
        || (channels != 1 && channels != 2)
        || (bits != 8 && bits != 16)
    {
        return Err(WavError::UnsupportedFormat);
    }

    let frame_bytes = usize::from(channels) * usize::from(bits / 8);
    let src_frames = pcm.len() / frame_bytes;
    if src_frames == 0 {
        return Err(WavError::EmptyData);
    }

    let dst_frames = if rate == SOUND_SAMPLE_RATE {
        src_frames
    } else {
        ((src_frames as u64 * u64::from(SOUND_SAMPLE_RATE)) / u64::from(rate)) as usize
    };
    if dst_frames == 0 {
        return Err(WavError::EmptyData);
    }

    let mut samples = Vec::with_capacity(dst_frames);
    for i in 0..dst_frames {
        let mut si = if rate == SOUND_SAMPLE_RATE {
            i
        } else {
            ((i as u64 * u64::from(rate)) / u64::from(SOUND_SAMPLE_RATE)) as usize
        };
        if si >= src_frames {
            si = src_frames - 1;
        }
        let fp = &pcm[si * frame_bytes..];
        let mut acc: i32 = 0;
        for c in 0..usize::from(channels) {
            if bits == 8 {
                acc += (i32::from(fp[c]) - 128) << 8;
            } else {
                let s = i16::from_le_bytes([fp[c * 2], fp[c * 2 + 1]]);
                acc += i32::from(s);
            }
        }
        samples.push((acc / i32::from(channels)) as i16);
    }

    Ok(WavClip { samples, orig_rate: rate, orig_channels: channels, orig_bits: bits })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn invalid_wav_returns_error() {
        assert!(matches!(parse_wav(b""), Err(WavError::TooShort)));
        assert!(matches!(parse_wav(&[0u8; 44]), Err(WavError::BadHeader)));
    }

    fn build_synth_wav(rate: u32, ch: u16, bits: u16, pcm: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(44 + pcm.len());
        let riff_sz = (36 + pcm.len()) as u32;
        let byte_rate = rate * u32::from(ch) * u32::from(bits / 8);
        let align = ch * (bits / 8);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_sz.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&ch.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        out.extend_from_slice(pcm);
        out
    }

    /// Synthetische WAV-Formate (16-Bit, Stereo, Resampling 22050/8000/44100 Hz):
    /// exakte Referenz-CRCs aus C `pb_wav_load_file`, laufen nativ und auf wasm32.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn synthetic_16bit_stereo_and_resampling_match_c() {
        let pcm: Vec<u8> = (0..256usize).map(|i| ((i * 73 + 19) & 0xFF) as u8).collect();
        let cases: [(&str, u32, u16, u16, usize, u32); 6] = [
            ("mono_16_11025", 11025, 1, 16, 128, 0x5DA8_967F),
            ("stereo_8_11025", 11025, 2, 8, 128, 0x4FC6_1589),
            ("stereo_16_11025", 11025, 2, 16, 64, 0xA228_D968),
            ("mono_16_22050", 22050, 1, 16, 64, 0x7EC5_AC93),
            ("stereo_16_8000", 8000, 2, 16, 88, 0xB181_E7CA),
            ("mono_8_44100", 44100, 1, 8, 64, 0xA5B8_74B7),
        ];
        for (name, rate, ch, bits, want_len, want_crc) in cases {
            let raw = build_synth_wav(rate, ch, bits, &pcm);
            let clip = parse_wav(&raw).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clip.samples.len(), want_len, "{name} len");
            let mut bytes = Vec::with_capacity(clip.samples.len() * 2);
            for &s in &clip.samples {
                bytes.extend_from_slice(&s.to_le_bytes());
            }
            assert_eq!(crate::crc::crc32(&bytes), want_crc, "{name} crc");
        }
    }

}
