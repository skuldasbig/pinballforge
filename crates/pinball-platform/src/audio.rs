//! Plattformneutrale Audio-Bausteine (Schritt I2): Ringpuffer, Resampler und [`AudioSink`].
//!
//! Der Engine-Mixer (`SoundMixer`) erzeugt mono 16-Bit-PCM mit 11 025 Hz.
//! Die Plattform-Sinks entkoppeln den Audio-Thread (nativ `cpal` / Web WebAudio)
//! ueber [`AudioRingBuffer`] und passen die Sample-Rate per [`LinearResampler`] an.

/// Sample-Rate des Software-Mixers (`PB_SOUND_SAMPLE_RATE`, 11 025 Hz mono).
pub const MIXER_SAMPLE_RATE: u32 = 11_025;

/// Sample-Rate zwischen App und [`AudioSink`]: doppelte Mixer-Rate, damit die Musik nicht dumpf klingt.
pub const OUTPUT_SAMPLE_RATE: u32 = 2 * MIXER_SAMPLE_RATE;

/// Standard-Kapazitaet des Eingabe-Ringpuffers in Samples (~371 ms bei 22 050 Hz).
pub const DEFAULT_RING_CAPACITY: usize = 8_192;

/// Standard-Zielfuellstand fuer die Spielschleife (~70 ms bei 22 050 Hz).
pub const DEFAULT_TARGET_BUFFER: usize = 1_536;

/// Fester FIFO-Ringpuffer fuer `i16`-PCM-Samples ohne `unsafe`.
///
/// - Beim Schreiben (`push`) werden keine ungelesenen Samples ueberschrieben;
///   ueberzaehlige Samples werden gezaehlt (`dropped_samples`).
/// - Beim Lesen (`pop` / `pop_one`) wird ein Unterlauf immer mit Stille (`0i16`)
///   aufgefuellt und in `underrun_samples` gezaehlt.
#[derive(Debug, Clone)]
pub struct AudioRingBuffer {
    buf: Vec<i16>,
    read_pos: usize,
    write_pos: usize,
    len: usize,
    underrun_samples: u64,
    dropped_samples: u64,
}

impl AudioRingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: vec![0i16; capacity],
            read_pos: 0,
            write_pos: 0,
            len: 0,
            underrun_samples: 0,
            dropped_samples: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_full(&self) -> bool {
        self.len == self.buf.len()
    }

    pub fn available_write(&self) -> usize {
        self.buf.len() - self.len
    }

    pub fn underrun_samples(&self) -> u64 {
        self.underrun_samples
    }

    pub fn dropped_samples(&self) -> u64 {
        self.dropped_samples
    }

    /// Leert den Puffer (Zaehler fuer Unterlaeufe/Verwuerfe bleiben erhalten).
    pub fn clear(&mut self) {
        self.read_pos = 0;
        self.write_pos = 0;
        self.len = 0;
    }

    /// Schreibt so viele Samples wie Platz ist. Gibt die Anzahl geschriebener Samples zurueck.
    pub fn push(&mut self, samples: &[i16]) -> usize {
        let cap = self.buf.len();
        let free = cap - self.len;
        let to_write = samples.len().min(free);
        self.dropped_samples += (samples.len() - to_write) as u64;
        if to_write == 0 {
            return 0;
        }
        let first = to_write.min(cap - self.write_pos);
        self.buf[self.write_pos..self.write_pos + first].copy_from_slice(&samples[..first]);
        let second = to_write - first;
        if second > 0 {
            self.buf[..second].copy_from_slice(&samples[first..to_write]);
        }
        self.write_pos = (self.write_pos + to_write) % cap;
        self.len += to_write;
        to_write
    }

    /// Liest bis zu `out.len()` Samples in `out`. Fehlende Samples werden mit Stille (`0i16`)
    /// aufgefuellt. Gibt die Anzahl echter (nicht aufgefuellter) Samples zurueck.
    pub fn pop(&mut self, out: &mut [i16]) -> usize {
        let cap = self.buf.len();
        let to_read = out.len().min(self.len);
        if to_read > 0 {
            let first = to_read.min(cap - self.read_pos);
            out[..first].copy_from_slice(&self.buf[self.read_pos..self.read_pos + first]);
            let second = to_read - first;
            if second > 0 {
                out[first..to_read].copy_from_slice(&self.buf[..second]);
            }
            self.read_pos = (self.read_pos + to_read) % cap;
            self.len -= to_read;
        }
        if to_read < out.len() {
            out[to_read..].fill(0);
            self.underrun_samples += (out.len() - to_read) as u64;
        }
        to_read
    }

    /// Liest genau ein Sample oder liefert bei leerem Puffer Stille (`0i16`).
    #[inline]
    pub fn pop_one(&mut self) -> i16 {
        if self.len == 0 {
            self.underrun_samples += 1;
            return 0;
        }
        let sample = self.buf[self.read_pos];
        self.read_pos += 1;
        if self.read_pos == self.buf.len() {
            self.read_pos = 0;
        }
        self.len -= 1;
        sample
    }
}

/// Konvertiert ein vorzeichenbehaftetes 16-Bit-PCM-Sample nach `[-1.0, 1.0]`.
#[inline]
pub fn i16_to_f32(sample: i16) -> f32 {
    (f32::from(sample) / 32768.0).clamp(-1.0, 1.0)
}

/// Konvertiert ein vorzeichenbehaftetes 16-Bit-PCM-Sample nach vorzeichenlosem 16-Bit-PCM.
#[inline]
pub fn i16_to_u16(sample: i16) -> u16 {
    (i32::from(sample) + 32768) as u16
}

/// Zustandsbehafteter linearer Mono-Resampler (`src_rate` → `dst_rate`) ohne Knackser
/// an Blockgrenzen. Bei `src_rate == dst_rate` erfolgt eine verlustfreie 1:1-Weitergabe.
#[derive(Debug, Clone)]
pub struct LinearResampler {
    src_rate: u32,
    dst_rate: u32,
    step: f64,
    phase: f64,
    prev: i16,
    curr: i16,
    initialized: bool,
}

impl LinearResampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        let src_rate = src_rate.max(1);
        let dst_rate = dst_rate.max(1);
        Self {
            src_rate,
            dst_rate,
            step: f64::from(src_rate) / f64::from(dst_rate),
            phase: 0.0,
            prev: 0,
            curr: 0,
            initialized: false,
        }
    }

    pub fn src_rate(&self) -> u32 {
        self.src_rate
    }

    pub fn dst_rate(&self) -> u32 {
        self.dst_rate
    }

    /// Setzt den Interpolationszustand zurueck (z. B. nach `clear()` / Stummschaltung).
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.prev = 0;
        self.curr = 0;
        self.initialized = false;
    }

    #[inline]
    fn next_interpolated(&mut self, next_src: &mut impl FnMut() -> i16) -> f64 {
        if !self.initialized {
            self.prev = next_src();
            self.curr = next_src();
            self.initialized = true;
            self.phase = 0.0;
        }
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            self.prev = self.curr;
            self.curr = next_src();
        }
        let val = f64::from(self.prev) + (f64::from(self.curr) - f64::from(self.prev)) * self.phase;
        self.phase += self.step;
        val
    }

    /// Fuellt einen verschachtelten `f32`-Ausgabepuffer (`channels` Kanaele, Mono hochgemischt).
    /// Zieht bei Bedarf aus `ring` (Unterlauf = Stille `0i16`).
    pub fn render_ring_f32(&mut self, ring: &mut AudioRingBuffer, out: &mut [f32], channels: usize) {
        if channels == 0 || out.is_empty() {
            return;
        }
        if self.src_rate == self.dst_rate {
            for frame in out.chunks_exact_mut(channels) {
                let s = i16_to_f32(ring.pop_one());
                frame.fill(s);
            }
            return;
        }
        let mut pull = || ring.pop_one();
        for frame in out.chunks_exact_mut(channels) {
            let val = self.next_interpolated(&mut pull);
            let s = (val / 32768.0).clamp(-1.0, 1.0) as f32;
            frame.fill(s);
        }
    }

    /// Fuellt einen verschachtelten `i16`-Ausgabepuffer (`channels` Kanaele, Mono hochgemischt).
    pub fn render_ring_i16(&mut self, ring: &mut AudioRingBuffer, out: &mut [i16], channels: usize) {
        if channels == 0 || out.is_empty() {
            return;
        }
        if self.src_rate == self.dst_rate {
            for frame in out.chunks_exact_mut(channels) {
                let s = ring.pop_one();
                frame.fill(s);
            }
            return;
        }
        let mut pull = || ring.pop_one();
        for frame in out.chunks_exact_mut(channels) {
            let val = self.next_interpolated(&mut pull);
            let s = val.round().clamp(-32768.0, 32767.0) as i16;
            frame.fill(s);
        }
    }

    /// Fuellt einen verschachtelten `u16`-Ausgabepuffer (`channels` Kanaele, Mono hochgemischt).
    pub fn render_ring_u16(&mut self, ring: &mut AudioRingBuffer, out: &mut [u16], channels: usize) {
        if channels == 0 || out.is_empty() {
            return;
        }
        if self.src_rate == self.dst_rate {
            for frame in out.chunks_exact_mut(channels) {
                let s = i16_to_u16(ring.pop_one());
                frame.fill(s);
            }
            return;
        }
        let mut pull = || ring.pop_one();
        for frame in out.chunks_exact_mut(channels) {
            let val = self.next_interpolated(&mut pull);
            let s_i16 = val.round().clamp(-32768.0, 32767.0) as i16;
            frame.fill(i16_to_u16(s_i16));
        }
    }

    /// Resampelt alle verfuegbaren Eingabe-Samples aus `ring` nach Mono-`f32` in `out`,
    /// **ohne** bei leerem Puffer Stille zu erfinden (fuer Push-Sinks wie WebAudio).
    /// Das Ergebnis ist unabhaengig von der Blockgroesse, in der Samples gepusht werden.
    pub fn drain_ring_mono_f32(&mut self, ring: &mut AudioRingBuffer, out: &mut Vec<f32>) {
        if self.src_rate == self.dst_rate {
            out.reserve(ring.len());
            while !ring.is_empty() {
                out.push(i16_to_f32(ring.pop_one()));
            }
            return;
        }
        if !self.initialized {
            if ring.len() < 2 {
                return;
            }
            self.prev = ring.pop_one();
            self.curr = ring.pop_one();
            self.initialized = true;
            self.phase = 0.0;
        }
        loop {
            while self.phase >= 1.0 {
                if ring.is_empty() {
                    return;
                }
                self.phase -= 1.0;
                self.prev = self.curr;
                self.curr = ring.pop_one();
            }
            let val = f64::from(self.prev) + (f64::from(self.curr) - f64::from(self.prev)) * self.phase;
            out.push((val / 32768.0).clamp(-1.0, 1.0) as f32);
            self.phase += self.step;
        }
    }
}

/// Plattform-Schnittstelle fuer PCM-Audio-Ausgabe (nativ `cpal`, Web WebAudio).
pub trait AudioSink {
    /// Erwartete Eingabe-Sample-Rate (mono `i16`), standardmaessig 22 050 Hz.
    fn input_sample_rate(&self) -> u32 {
        OUTPUT_SAMPLE_RATE
    }

    /// Tatsaechliche Ausgaberate des Geraets (z. B. 44 100 oder 48 000 Hz).
    fn output_sample_rate(&self) -> u32 {
        self.input_sample_rate()
    }

    /// Schiebt mono-`i16`-Samples in die Ausgabewarteschlange.
    /// Gibt die Anzahl angenommener Samples zurueck.
    fn push_samples(&mut self, samples: &[i16]) -> usize;

    /// Anzahl aktuell gepufferter Eingabe-Samples (zur Steuerung der Nachlieferung).
    fn queued_samples(&self) -> usize;

    /// Empfohlener Zielfuellstand in Eingabe-Samples.
    fn target_buffer_samples(&self) -> usize {
        DEFAULT_TARGET_BUFFER
    }

    /// Wie viele Eingabe-Samples jetzt gemischt und nachgeschoben werden sollten.
    fn samples_needed(&self) -> usize {
        if !self.is_enabled() || !self.is_running() {
            return 0;
        }
        self.target_buffer_samples().saturating_sub(self.queued_samples())
    }

    /// Leert gepufferte Samples (z. B. beim Stummschalten oder Pausieren).
    fn clear(&mut self);

    /// Schaltet die Ausgabe ein oder aus (Stummschaltung).
    fn set_enabled(&mut self, enabled: bool);

    /// Ob die Ausgabe aktuell eingeschaltet ist.
    fn is_enabled(&self) -> bool;

    /// Signalisiert eine Nutzergeste (Klick/Taste), um z. B. WebAudio zu entsperren.
    fn resume_on_user_gesture(&mut self) {}

    /// Ob die Ausgabe aktiv laeuft (im Web erst nach Nutzergeste `true`).
    fn is_running(&self) -> bool {
        true
    }

    /// Anzahl mit Stille aufgefuellter Samples seit Start (Diagnose).
    fn underrun_samples(&self) -> u64 {
        0
    }

    /// Kurzer Diagnosetext fuer UI/Logs (Geraet, Rate, Zustand).
    fn status_text(&self) -> String {
        format!("{} Hz", self.output_sample_rate())
    }
}

/// Stiller Fallback-Sink (fuer Headless-Tests oder Systeme ohne Audiogeraet).
#[derive(Debug, Clone)]
pub struct NullAudioSink {
    enabled: bool,
    reason: String,
}

impl Default for NullAudioSink {
    fn default() -> Self {
        Self::new("kein Audiogeraet")
    }
}

impl NullAudioSink {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            enabled: true,
            reason: reason.into(),
        }
    }
}

impl AudioSink for NullAudioSink {
    fn push_samples(&mut self, samples: &[i16]) -> usize {
        samples.len()
    }

    fn queued_samples(&self) -> usize {
        0
    }

    fn clear(&mut self) {}

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn is_running(&self) -> bool {
        false
    }

    fn status_text(&self) -> String {
        format!("stumm ({})", self.reason)
    }
}

/// Plattform-Schnittstelle fuer Hintergrundmusik (MIDI, Schritt I3).
///
/// Die App nutzt eine Software-Synthese; [`NullMusicSink`] bleibt fuer Tests ohne Ausgabe.
pub trait MusicSink {
    /// Startet bzw. startet die Titelmusik neu (`midi_play_pb_theme(0)`).
    fn play_theme(&mut self);

    /// Stoppt die laufende Hintergrundmusik (`midi_music_stop()`).
    fn stop(&mut self);

    /// Uebergibt die SoundFont (`.sf2`), mit der die Noten erzeugt werden.
    fn load_soundfont(&mut self, _sf2: &[u8]) -> Result<(), String> {
        Ok(())
    }

    /// Uebergibt das Musikstueck (`PINBALL.MID`); `None` entfernt es.
    fn load_song(&mut self, _midi: Option<&[u8]>) -> Result<(), String> {
        Ok(())
    }

    /// Addiert die naechsten Mono-Samples ([`OUTPUT_SAMPLE_RATE`]) saettigend auf `out`.
    fn mix_into(&mut self, _out: &mut [i16]) {}
}

/// Platzhalter-Musik-Sink ohne Ausgabe (No-op).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NullMusicSink;

impl NullMusicSink {
    pub fn new() -> Self {
        Self
    }
}

impl MusicSink for NullMusicSink {
    fn play_theme(&mut self) {}
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ring_buffer_fifo_and_wrap_across_block_sizes() {
        for &(cap, push_sz, pop_sz) in &[
            (16, 5, 3),
            (17, 7, 11),
            (64, 19, 13),
            (128, 64, 64),
            (256, 37, 53),
            (512, 184, 128),
        ] {
            let mut ring = AudioRingBuffer::new(cap);
            let total = 5_000usize;
            let expected: Vec<i16> = (0..total)
                .map(|i| ((i as i32 * 37 - 16_000) % 32_767) as i16)
                .collect();
            let mut produced = 0usize;
            let mut out = Vec::with_capacity(total);
            let mut tmp = vec![0i16; pop_sz];

            while out.len() < total {
                if produced < total && ring.available_write() >= push_sz.min(total - produced) {
                    let end = (produced + push_sz).min(total);
                    let written = ring.push(&expected[produced..end]);
                    assert_eq!(written, end - produced, "cap={cap} push={push_sz} pop={pop_sz}");
                    produced += written;
                }
                if !ring.is_empty() {
                    let want = pop_sz.min(ring.len());
                    let read = ring.pop(&mut tmp[..want]);
                    assert_eq!(read, want);
                    out.extend_from_slice(&tmp[..read]);
                }
            }

            assert_eq!(out, expected, "Datenverlust/Duplikat bei cap={cap} push={push_sz} pop={pop_sz}");
            assert!(ring.is_empty());
            assert_eq!(ring.underrun_samples(), 0);
            assert_eq!(ring.dropped_samples(), 0);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ring_buffer_underrun_fills_silence_and_counts() {
        let mut ring = AudioRingBuffer::new(8);
        assert_eq!(ring.push(&[100, -200, 300]), 3);

        let mut out = [999i16; 7];
        let real = ring.pop(&mut out);
        assert_eq!(real, 3);
        assert_eq!(out, [100, -200, 300, 0, 0, 0, 0]);
        assert_eq!(ring.underrun_samples(), 4);
        assert!(ring.is_empty());

        // Komplett leer -> pop_one liefert Stille und zaehlt weiter
        assert_eq!(ring.pop_one(), 0);
        assert_eq!(ring.underrun_samples(), 5);

        // Danach wieder regulaeres Push/Pop ohne Ueberreste
        assert_eq!(ring.push(&[42, -42]), 2);
        assert_eq!(ring.pop_one(), 42);
        assert_eq!(ring.pop_one(), -42);
        assert_eq!(ring.underrun_samples(), 5);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ring_buffer_overflow_does_not_overwrite_unread_data() {
        let mut ring = AudioRingBuffer::new(4);
        assert_eq!(ring.push(&[1, 2, 3]), 3);
        assert_eq!(ring.available_write(), 1);
        assert_eq!(ring.push(&[4, 5, 6]), 1);
        assert!(ring.is_full());
        assert_eq!(ring.dropped_samples(), 2);

        let mut out = [0i16; 4];
        assert_eq!(ring.pop(&mut out), 4);
        assert_eq!(out, [1, 2, 3, 4]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ring_buffer_clear_resets_length_and_positions() {
        let mut ring = AudioRingBuffer::new(6);
        assert_eq!(ring.push(&[10, 20, 30, 40]), 4);
        assert_eq!(ring.pop_one(), 10);
        ring.clear();
        assert!(ring.is_empty());
        assert_eq!(ring.available_write(), 6);
        assert_eq!(ring.push(&[1, 2, 3, 4, 5, 6]), 6);
        let mut out = [0i16; 6];
        assert_eq!(ring.pop(&mut out), 6);
        assert_eq!(out, [1, 2, 3, 4, 5, 6]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ring_buffer_zero_capacity_is_safe() {
        let mut ring = AudioRingBuffer::new(0);
        assert!(ring.is_empty());
        assert!(ring.is_full());
        assert_eq!(ring.push(&[1, 2]), 0);
        assert_eq!(ring.dropped_samples(), 2);
        let mut out = [7i16; 3];
        assert_eq!(ring.pop(&mut out), 0);
        assert_eq!(out, [0, 0, 0]);
        assert_eq!(ring.underrun_samples(), 3);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn resampler_identity_passthrough_is_exact() {
        let mut ring = AudioRingBuffer::new(16);
        let input = [0i16, 16_384, -32_768, 32_767, -1_234];
        ring.push(&input);

        let mut rs = LinearResampler::new(11_025, 11_025);
        let mut stereo_i16 = [0i16; 10];
        rs.render_ring_i16(&mut ring, &mut stereo_i16, 2);
        for (i, &s) in input.iter().enumerate() {
            assert_eq!(stereo_i16[i * 2], s);
            assert_eq!(stereo_i16[i * 2 + 1], s);
        }
        assert_eq!(ring.underrun_samples(), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn resampler_upsamples_linearly_to_stereo_and_handles_underrun() {
        // 11 025 -> 22 050 Hz (Faktor 2): zwischen 0 und 1000 liegt exakt 500
        let mut ring = AudioRingBuffer::new(16);
        ring.push(&[0, 1_000, 2_000, 3_000]);

        let mut rs = LinearResampler::new(11_025, 22_050);
        let mut stereo = [0i16; 12]; // 6 Stereo-Frames
        rs.render_ring_i16(&mut ring, &mut stereo, 2);
        assert_eq!(
            stereo,
            [0, 0, 500, 500, 1_000, 1_000, 1_500, 1_500, 2_000, 2_000, 2_500, 2_500]
        );
        assert_eq!(ring.underrun_samples(), 0);

        // Weiterlesen ueber das Ende hinaus -> gleitet sauber nach Stille 0
        let mut tail = [99i16; 12];
        rs.render_ring_i16(&mut ring, &mut tail, 2);
        assert_eq!(tail[0], 3_000);
        assert_eq!(tail[1], 3_000);
        assert_eq!(tail[2], 1_500);
        assert_eq!(tail[4], 0);
        assert_eq!(tail[10], 0);
        assert_eq!(tail[11], 0);
        assert!(ring.underrun_samples() > 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn resampler_drain_is_chunk_size_invariant() {
        // Gleiches Signal (11 025 -> 48 000 Hz) in einem Stueck vs. kleinen Bloecken
        // muss bitidentische f32-Ausgabe liefern (keine Knackser an Blockgrenzen).
        let input: Vec<i16> = (0..256)
            .map(|i| (((i as f64) * 0.23).sin() * 28_000.0) as i16)
            .collect();

        let mut ring_a = AudioRingBuffer::new(512);
        ring_a.push(&input);
        let mut rs_a = LinearResampler::new(11_025, 48_000);
        let mut out_a = Vec::new();
        rs_a.drain_ring_mono_f32(&mut ring_a, &mut out_a);

        let mut ring_b = AudioRingBuffer::new(512);
        let mut rs_b = LinearResampler::new(11_025, 48_000);
        let mut out_b = Vec::new();
        for chunk in input.chunks(13) {
            ring_b.push(chunk);
            rs_b.drain_ring_mono_f32(&mut ring_b, &mut out_b);
        }

        assert_eq!(out_a.len(), out_b.len());
        assert!(out_a.len() > 1_000);
        for (idx, (a, b)) in out_a.iter().zip(out_b.iter()).enumerate() {
            assert_eq!(a.to_bits(), b.to_bits(), "Abweichung an Sample {idx}");
        }
        // Gegenprobe gegen render_ring_f32 (stellt exakte Phasenfortschreibung sicher)
        let mut ring_ref = AudioRingBuffer::new(512);
        ring_ref.push(&input);
        let mut rs_ref = LinearResampler::new(11_025, 48_000);
        let mut out_ref = vec![0.0f32; out_a.len()];
        rs_ref.render_ring_f32(&mut ring_ref, &mut out_ref, 1);
        for (idx, (a, r)) in out_a.iter().zip(out_ref.iter()).enumerate() {
            assert_eq!(a.to_bits(), r.to_bits(), "Drain vs Render an Sample {idx}");
        }
        assert_eq!(ring_a.underrun_samples(), 0);
        assert_eq!(ring_b.underrun_samples(), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ring_buffer_pop_one_wraps_around_capacity() {
        let mut ring = AudioRingBuffer::new(5);
        for round in 0..5i16 {
            let chunk = [round * 10 + 1, round * 10 + 2, round * 10 + 3, round * 10 + 4];
            assert_eq!(ring.push(&chunk), 4);
            for &want in &chunk {
                assert_eq!(ring.pop_one(), want);
            }
        }
        assert!(ring.is_empty());
        assert_eq!(ring.underrun_samples(), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sample_conversions_and_null_sink() {
        assert_eq!(i16_to_f32(-32_768), -1.0);
        assert_eq!(i16_to_f32(0), 0.0);
        assert!((i16_to_f32(16_384) - 0.5).abs() < 1e-6);
        assert_eq!(i16_to_u16(-32_768), 0);
        assert_eq!(i16_to_u16(0), 32_768);
        assert_eq!(i16_to_u16(32_767), 65_535);

        let mut null = NullAudioSink::default();
        assert!(!null.is_running());
        assert_eq!(null.samples_needed(), 0);
        assert_eq!(null.push_samples(&[1, 2, 3]), 3);
        null.set_enabled(false);
        assert!(!null.is_enabled());

        let mut music: Box<dyn MusicSink> = Box::new(NullMusicSink::new());
        music.play_theme();
        music.stop();
    }
}
