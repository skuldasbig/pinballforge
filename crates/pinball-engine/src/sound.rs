//! Software-Mixer (`sound.obj`, Schritt I1): 1:1-Port von `sound.c` Zeilen 187–417.
//!
//! Bis zu 8 Kanaele werden zu mono 16-Bit PCM @ 11 025 Hz summiert und auf `[-32768, 32767]` gesaettigt.
//! Statt globaler Zustaende und HAL-Aufrufen ist alles in [`SoundMixer`] gekapselt:
//! - Die Zeit fuer die Kanalwahl (`pb_rt_time_ms`) uebergibt der Aufrufer an [`SoundMixer::play_sound`].
//! - Der C-Callback (`event` 1 = gestartet, 2 = beendet) wird zu [`SoundEvent`]s, abholbar mit [`SoundMixer::take_events`].
//! - `hal_audio_open` gelingt immer; `hal_audio_set_active` wird zu [`SoundMixer::is_active`].
//! - Der Audio-Thread (I2) ruft [`SoundMixer::mix_i16`]; die Sperre (`hal_audio_lock`) uebernimmt dort ein `Mutex`.
//! - `pb_sound_load_wave_file` bekommt den Dateiinhalt statt eines Pfads ([`SoundMixer::load_wave`]).

use pinball_assets::wav::{parse_wav, WavClip};

/// `PB_SOUND_MAX_CHANNELS`
pub const MAX_CHANNELS: usize = 8;
/// `PB_SOUND_MAX_WAVES`
pub const MAX_WAVES: usize = 128;
/// `FLAG_NO_DUPLICATE`: nicht abspielen, wenn dieselbe Welle schon einem Kanal zugeordnet ist.
pub const FLAG_NO_DUPLICATE: u32 = 0x8000;
/// `loops_left`-Wert fuer Endlosschleife.
pub const LOOP_FOREVER: u16 = 0xFFFF;

const WAVE_HANDLE_MAGIC: u32 = 0x534E_0000;
const WAVE_HANDLE_MASK: u32 = 0xFFFF_0000;

/// `pb_wave_handle`: `0x534E0000 | (Platz + 1)`, `0` = ungueltig.
pub type WaveHandle = u32;

/// Callback-Ereignis aus `sound.c` (`g_sound_cb`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEvent {
    /// `event = 1`: `play_sound` hat `wave` dem Kanal `channel` zugeteilt.
    Started { wave: WaveHandle, channel: i32 },
    /// `event = 2`: `idle` meldet, dass `wave` auf `channel` zu Ende gespielt ist.
    Finished { wave: WaveHandle, channel: i32 },
}

/// `mixer_voice`
#[derive(Debug, Clone, Copy, Default)]
struct Voice {
    playing: bool,
    finished_pending: bool,
    wave_handle: WaveHandle,
    cursor: u32,
    loops_left: u16,
}

#[derive(Debug, Clone)]
pub struct SoundMixer {
    waves: Vec<Option<WavClip>>,
    voices: [Voice; MAX_CHANNELS],
    num_channels: i32,
    session_open: bool,
    enabled_mask: u16,
    chan_time: [u32; MAX_CHANNELS],
    chan_wave: [WaveHandle; MAX_CHANNELS],
    active: Option<bool>,
    events: Vec<SoundEvent>,
}

impl Default for SoundMixer {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundMixer {
    /// Zustand vor `pb_sound_init` (statische Initialisierung in `sound.c`).
    pub fn new() -> Self {
        Self {
            waves: vec![None; MAX_WAVES],
            voices: [Voice::default(); MAX_CHANNELS],
            num_channels: 0,
            session_open: false,
            enabled_mask: 0xFFFF,
            chan_time: [0; MAX_CHANNELS],
            chan_wave: [0; MAX_CHANNELS],
            active: None,
            events: Vec::new(),
        }
    }

    fn handle_to_slot(&self, h: WaveHandle) -> Option<usize> {
        if h & WAVE_HANDLE_MASK != WAVE_HANDLE_MAGIC {
            return None;
        }
        let idx = (h & 0xFFFF) as usize;
        let idx = idx.checked_sub(1)?;
        (idx < MAX_WAVES && self.waves[idx].is_some()).then_some(idx)
    }

    /// `pb_sound_mix_i16`: fuellt `out` vollstaendig (stille Kanaele ergeben `0`).
    pub fn mix_i16(&mut self, out: &mut [i16]) {
        for o in out.iter_mut() {
            let mut sum: i32 = 0;
            for ch in 0..self.channel_count() {
                if !self.voices[ch].playing {
                    continue;
                }
                let Some(slot) = self.handle_to_slot(self.voices[ch].wave_handle) else {
                    self.voices[ch].playing = false;
                    continue;
                };
                let samples = &self.waves[slot].as_ref().expect("Platz belegt").samples;
                let count = samples.len() as u32;
                let v = &mut self.voices[ch];
                if v.cursor < count {
                    sum += i32::from(samples[v.cursor as usize]);
                    v.cursor += 1;
                }
                if v.cursor >= count {
                    if v.loops_left == LOOP_FOREVER {
                        v.cursor = 0;
                    } else if v.loops_left > 0 {
                        v.loops_left -= 1;
                        v.cursor = 0;
                    } else {
                        v.playing = false;
                        v.finished_pending = true;
                    }
                }
            }
            *o = sum.clamp(-32768, 32767) as i16;
        }
    }

    /// `pb_sound_active_wave_count`
    pub fn active_wave_count(&self) -> usize {
        self.waves.iter().filter(|w| w.is_some()).count()
    }

    fn channel_count(&self) -> usize {
        usize::try_from(self.num_channels).unwrap_or(0)
    }

    /// `pb_sound_init`: `num_channels` wird auf `0..=8` begrenzt; `false`, wenn schon offen.
    pub fn init(&mut self, num_channels: i32) -> bool {
        let num_channels = num_channels.clamp(0, MAX_CHANNELS as i32);
        if self.session_open {
            return false;
        }
        self.enabled_mask = 0xFFFF;
        self.chan_time = [0; MAX_CHANNELS];
        self.chan_wave = [0; MAX_CHANNELS];
        self.num_channels = num_channels;
        self.voices = [Voice::default(); MAX_CHANNELS];
        self.session_open = true;
        true
    }

    /// `pb_sound_close`: stoppt alle Kanaele und gibt alle Wellen frei.
    pub fn close(&mut self) {
        self.voices = [Voice::default(); MAX_CHANNELS];
        self.waves.iter_mut().for_each(|w| *w = None);
        self.num_channels = 0;
        self.session_open = false;
    }

    /// `pb_sound_load_wave_file` mit dem Dateiinhalt; `0` bei geschlossener Sitzung, kaputter Datei oder vollem Pool.
    pub fn load_wave(&mut self, data: &[u8]) -> WaveHandle {
        if !self.session_open {
            return 0;
        }
        let Ok(clip) = parse_wav(data) else { return 0 };
        match self.waves.iter().position(Option::is_none) {
            Some(slot) => {
                self.waves[slot] = Some(clip);
                WAVE_HANDLE_MAGIC | (slot as u32 + 1)
            }
            None => 0,
        }
    }

    /// `pb_sound_free_sound`. Wie im C laesst das `chan_wave` stehen (wirkt weiter fuer `FLAG_NO_DUPLICATE`).
    pub fn free_sound(&mut self, wave: WaveHandle) {
        if wave == 0 || !self.session_open {
            return;
        }
        if let Some(slot) = self.handle_to_slot(wave) {
            for v in self.voices.iter_mut().filter(|v| v.wave_handle == wave) {
                *v = Voice::default();
            }
            self.waves[slot] = None;
        }
    }

    /// `pb_sound_deactivate`
    pub fn deactivate(&mut self) {
        if self.session_open {
            self.active = Some(false);
        }
    }

    /// `pb_sound_activate`
    pub fn activate(&mut self) {
        if self.session_open {
            self.active = Some(true);
        }
    }

    /// Letzter an die Ausgabe weitergegebene Zustand (`hal_audio_set_active`), `None` = nie gesetzt.
    pub fn is_active(&self) -> Option<bool> {
        self.active
    }

    /// `pb_sound_idle`: meldet zu Ende gespielte Kanaele ([`SoundEvent::Finished`]) und gibt sie frei.
    pub fn idle(&mut self) {
        if !self.session_open {
            return;
        }
        let mut finished = Vec::new();
        for ch in 0..self.channel_count() {
            let v = &mut self.voices[ch];
            if v.finished_pending {
                finished.push((v.wave_handle, ch));
                v.finished_pending = false;
                v.wave_handle = 0;
            }
        }
        for (wave, ch) in finished {
            self.chan_time[ch] = 0;
            self.chan_wave[ch] = 0;
            self.events.push(SoundEvent::Finished { wave, channel: ch as i32 });
        }
    }

    /// Kanalbereich wie im C begrenzen: `ch_max` hoechstens `num_channels - 1`; `None` = Aufruf wirkungslos.
    fn channel_range(&self, ch_min: i32, ch_max: i32) -> Option<(i32, i32)> {
        let ch_max = ch_max.min(self.num_channels - 1);
        (ch_min >= 0 && ch_max < self.num_channels).then_some((ch_min, ch_max))
    }

    /// `pb_sound_flush`: stoppt die Kanaele `ch_min..=ch_max` ohne Ereignis.
    pub fn flush(&mut self, ch_min: i32, ch_max: i32) {
        if !self.session_open {
            return;
        }
        let Some((lo, hi)) = self.channel_range(ch_min, ch_max) else { return };
        for ch in lo..=hi {
            let ch = ch as usize;
            self.voices[ch] = Voice::default();
            self.chan_time[ch] = 0;
            self.chan_wave[ch] = 0;
        }
    }

    /// `pb_sound_play_sound`: waehlt im Bereich den aktivierten Kanal mit der aeltesten Startzeit
    /// (`now_ms` = `pb_rt_time_ms()`); `loop_count` zusaetzliche Durchlaeufe (`0xFFFF` = endlos, nur die unteren 16 Bit zaehlen).
    pub fn play_sound(&mut self, wave: WaveHandle, ch_min: i32, ch_max: i32, flags: u32, loop_count: u32, now_ms: u32) {
        if !self.session_open {
            return;
        }
        let ch_max = ch_max.min(self.num_channels - 1);
        if wave == 0 || ch_min < 0 || ch_max >= self.num_channels || ch_min >= MAX_CHANNELS as i32 {
            return;
        }
        if flags & FLAG_NO_DUPLICATE != 0 && self.chan_wave[..self.channel_count()].contains(&wave) {
            return;
        }
        let enabled = |mask: u16, ch: usize| mask & (1u16 << ch) != 0;
        // `ch_min` kann groesser als `ch_max` (und als `num_channels`) sein: dann bleibt es bei `ch_min`, wie im C.
        let mut best = ch_min as usize;
        for ch in (ch_min + 1)..=ch_max {
            let ch = ch as usize;
            if enabled(self.enabled_mask, ch) && self.chan_time[ch] < self.chan_time[best] {
                best = ch;
            }
        }
        if !enabled(self.enabled_mask, best) {
            return;
        }
        self.events.push(SoundEvent::Started { wave, channel: best as i32 });
        self.chan_time[best] = now_ms;
        self.chan_wave[best] = wave;
        if self.handle_to_slot(wave).is_some() {
            self.voices[best] = Voice {
                playing: true,
                finished_pending: false,
                wave_handle: wave,
                cursor: 0,
                loops_left: (loop_count & 0xFFFF) as u16,
            };
        }
    }

    /// `pb_sound_enable`: schaltet Kanaele an/aus; ausgeschaltete werden sofort geleert.
    pub fn enable(&mut self, ch_min: i32, ch_max: i32, enable: bool) {
        if !self.session_open {
            return;
        }
        let Some((lo, hi)) = self.channel_range(ch_min, ch_max) else { return };
        for ch in lo..=hi {
            let bit = 1u16 << ch;
            if enable {
                self.enabled_mask |= bit;
            } else {
                self.enabled_mask &= !bit;
                self.flush(ch, ch);
            }
        }
    }

    /// Callback-Ereignisse seit dem letzten Aufruf, in Aufrufreihenfolge.
    pub fn take_events(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::{parse, VecLine};

    const SOUND_VEC: &str = include_str!("../../../tests/vectors/sound.vec");

    /// `vec_rng` des Vektor-Generators (xorshift64*).
    struct VecRng(u64);
    impl VecRng {
        fn new(seed: u64) -> Self {
            Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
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

    /// `write_clip` aus `sound_vec.c`: RIFF-Kopf + Rauschbytes.
    fn synth_clip(rate: u32, ch: u32, bits: u32, frames: u32, seed: u32) -> Vec<u8> {
        let bytes = frames * ch * (bits / 8);
        let mut o = Vec::new();
        o.extend_from_slice(b"RIFF");
        o.extend_from_slice(&(36 + bytes).to_le_bytes());
        o.extend_from_slice(b"WAVEfmt ");
        o.extend_from_slice(&16u32.to_le_bytes());
        o.extend_from_slice(&1u16.to_le_bytes());
        o.extend_from_slice(&(ch as u16).to_le_bytes());
        o.extend_from_slice(&rate.to_le_bytes());
        o.extend_from_slice(&(rate * ch * (bits / 8)).to_le_bytes());
        o.extend_from_slice(&((ch * (bits / 8)) as u16).to_le_bytes());
        o.extend_from_slice(&(bits as u16).to_le_bytes());
        o.extend_from_slice(b"data");
        o.extend_from_slice(&bytes.to_le_bytes());
        let mut r = VecRng::new(u64::from(seed));
        o.extend((0..bytes).map(|_| (r.next() >> 56) as u8));
        o
    }

    /// `crc32_bytes` aus `sound_vec.c` (Standard-CRC32 ueber int16 LE).
    fn crc_samples(s: &[i16]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for b in s.iter().flat_map(|v| v.to_le_bytes()) {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
            }
        }
        !c
    }

    /// Fuehrt alle `op`-Zeilen aus und vergleicht `ret`, `waves`, `crc` und die Ereignisse.
    /// `source(a)` liefert den Dateiinhalt der Quelle `a`. Gibt (Zeilen, Mischbloecke, Ereignisse) zurueck.
    fn replay(lines: &[VecLine], source: &dyn Fn(u32) -> Option<Vec<u8>>) -> (usize, usize, usize) {
        let mut m = SoundMixer::new();
        let (mut ops, mut mixes, mut evs) = (0, 0, 0);
        for l in lines.iter().filter(|l| l.func == "op") {
            let g = |k: &str| l.bits32(k)[0];
            let (code, now, a, b, c, d, e) = (g("op"), g("t"), g("a"), g("b"), g("c"), g("d"), g("e"));
            let mut ret = 0u32;
            let mut crc = None;
            match code {
                0 => ret = u32::from(m.init(a as i32)),
                1 => m.close(),
                2 => ret = source(a).map_or(0, |data| if m.session_open { m.load_wave(&data) } else { 0 }),
                3 => m.free_sound(a),
                4 => m.play_sound(a, b as i32, c as i32, d, e, now),
                5 => {
                    let mut buf = vec![0x1234i16; a as usize];
                    m.mix_i16(&mut buf);
                    crc = Some(crc_samples(&buf));
                }
                6 => m.idle(),
                7 => m.flush(a as i32, b as i32),
                8 => m.enable(a as i32, b as i32, c != 0),
                9 => {
                    m.active = None;
                    if a != 0 { m.activate() } else { m.deactivate() }
                    ret = m.is_active().map_or(u32::MAX, u32::from);
                }
                _ => panic!("{}:{} unbekannte op {code}", l.source, l.line),
            }
            let at = format!("{}:{} (op {code}, s={})", l.source, l.line, g("s"));
            assert_eq!(ret, g("ret"), "ret {at}");
            assert_eq!(m.active_wave_count() as u32, g("waves"), "waves {at}");
            if let Some(crc) = crc {
                assert_eq!(crc, g("crc"), "Misch-CRC {at}");
                mixes += 1;
            }
            let got: Vec<u32> = m
                .take_events()
                .iter()
                .flat_map(|ev| match *ev {
                    SoundEvent::Started { wave, channel } => [1, wave, channel as u32],
                    SoundEvent::Finished { wave, channel } => [2, wave, channel as u32],
                })
                .collect();
            let want = l.bits32("ev");
            let want = if g("nev") == 0 { &[][..] } else { &want[..] };
            assert_eq!(got, want, "Ereignisse {at}");
            evs += got.len() / 3;
            ops += 1;
        }
        (ops, mixes, evs)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn mixer_matches_c_vectors_synthetic() {
        let lines = parse("sound.vec", SOUND_VEC).unwrap();
        let clips: Vec<Vec<u8>> = lines
            .iter()
            .filter(|l| l.func == "clip")
            .map(|l| {
                let g = |k: &str| l.bits32(k)[0];
                synth_clip(g("rate"), g("ch"), g("bits"), g("frames"), g("seed"))
            })
            .collect();
        assert_eq!(clips.len(), 10);
        let (ops, mixes, evs) = replay(&lines, &|a| clips.get(a as usize).cloned());
        assert_eq!(ops, 4670);
        assert!(mixes > 1000 && evs > 1000, "Abdeckung: {mixes} Mischbloecke, {evs} Ereignisse");
    }

    fn clip_mixer(samples: &[i16]) -> (SoundMixer, WaveHandle) {
        let mut m = SoundMixer::new();
        assert!(m.init(8));
        let mut pcm = Vec::new();
        samples.iter().for_each(|s| pcm.extend_from_slice(&s.to_le_bytes()));
        let mut wav = synth_clip(11025, 1, 16, 0, 1);
        wav.truncate(40);
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        let h = m.load_wave(&wav);
        assert_ne!(h, 0);
        (m, h)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn saturates_and_loops_exactly() {
        let (mut m, h) = clip_mixer(&[20000, -20000, 7]);
        m.play_sound(h, 0, 7, 0, 1, 10);
        m.play_sound(h, 0, 7, 0, 0, 20);
        let mut out = [0i16; 8];
        m.mix_i16(&mut out);
        assert_eq!(out, [32767, -32768, 14, 20000, -20000, 7, 0, 0], "2 Stimmen gesaettigt, dann 1 Wiederholung");
        m.idle();
        assert_eq!(m.take_events().iter().filter(|e| matches!(e, SoundEvent::Finished { .. })).count(), 2);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ninth_sound_steals_oldest_channel_and_no_duplicate_blocks() {
        let (mut m, h) = clip_mixer(&[1; 100]);
        for t in 0..9u32 {
            m.play_sound(h, 0, 7, 0, 0, 100 + t);
        }
        let ch: Vec<i32> = m.take_events().iter().map(|e| match e { SoundEvent::Started { channel, .. } => *channel, _ => -1 }).collect();
        assert_eq!(ch, [0, 1, 2, 3, 4, 5, 6, 7, 0], "nur echt aeltere Kanaele gewinnen: 0..7, dann der aelteste (0)");
        m.play_sound(h, 0, 7, FLAG_NO_DUPLICATE, 0, 500);
        assert!(m.take_events().is_empty());
    }
}
