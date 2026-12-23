//! Native Audio-Ausgabe ueber `cpal` (Schritt I2).
//!
//! Der Audio-Callback laeuft im eigenen `cpal`-Thread, liest mono 16-Bit-PCM (22 050 Hz)
//! aus dem gemeinsamen [`AudioRingBuffer`] und resampelt/hochmischt auf das Ausgabegeraet.
//! Bei Unterlauf wird automatisch Stille (`0i16`) ausgegeben.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use pinball_platform::{
    AudioRingBuffer, AudioSink, DEFAULT_RING_CAPACITY, LinearResampler, NullAudioSink,
    OUTPUT_SAMPLE_RATE,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

struct SharedAudio {
    ring: AudioRingBuffer,
    resampler: LinearResampler,
    enabled: bool,
    primed: bool,
}

impl SharedAudio {
    fn new(capacity: usize, dst_rate: u32) -> Self {
        Self {
            ring: AudioRingBuffer::new(capacity),
            resampler: LinearResampler::new(OUTPUT_SAMPLE_RATE, dst_rate),
            enabled: true,
            primed: false,
        }
    }

    fn fill_f32(&mut self, out: &mut [f32], channels: usize) {
        if !self.enabled || !self.primed {
            out.fill(0.0);
            return;
        }
        self.resampler.render_ring_f32(&mut self.ring, out, channels);
    }

    fn fill_i16(&mut self, out: &mut [i16], channels: usize) {
        if !self.enabled || !self.primed {
            out.fill(0);
            return;
        }
        self.resampler.render_ring_i16(&mut self.ring, out, channels);
    }

    fn fill_u16(&mut self, out: &mut [u16], channels: usize) {
        if !self.enabled || !self.primed {
            out.fill(32_768);
            return;
        }
        self.resampler.render_ring_u16(&mut self.ring, out, channels);
    }
}

/// Desktop-Audio-Sink auf Basis von `cpal` (Windows WASAPI, Linux ALSA, macOS CoreAudio).
pub struct NativeAudioSink {
    _stream: Stream,
    shared: Arc<Mutex<SharedAudio>>,
    stream_error: Arc<AtomicBool>,
    output_rate: u32,
    channels: usize,
    device_name: String,
}

impl NativeAudioSink {
    /// Oeffnet das Standard-Ausgabegeraet mit Standard-Ringpuffer-Kapazitaet.
    pub fn open() -> Result<Self, String> {
        Self::open_with_capacity(DEFAULT_RING_CAPACITY)
    }

    /// Oeffnet das Standard-Ausgabegeraet mit gegebener Ringpuffer-Kapazitaet (in 22 050-Hz-Samples).
    pub fn open_with_capacity(capacity: usize) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "kein Standard-Audiogeraet gefunden".to_string())?;
        let device_name = device.to_string();
        let default_cfg = device
            .default_output_config()
            .map_err(|e| format!("Audio-Konfiguration fehlgeschlagen: {e}"))?;

        let sample_format = default_cfg.sample_format();
        let output_rate = default_cfg.sample_rate();
        let channels = usize::from(default_cfg.channels());
        let config: StreamConfig = default_cfg.into();

        let shared = Arc::new(Mutex::new(SharedAudio::new(capacity, output_rate)));
        let stream_error = Arc::new(AtomicBool::new(false));

        let err_flag = Arc::clone(&stream_error);
        let err_fn = move |err: cpal::Error| {
            err_flag.store(true, Ordering::Relaxed);
            eprintln!("pinball-platform-native: Audio-Stream-Fehler: {err}");
        };

        let shared_cb = Arc::clone(&shared);
        let stream = match sample_format {
            SampleFormat::F32 => device.build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    let mut st = shared_cb.lock().unwrap_or_else(|e| e.into_inner());
                    st.fill_f32(data, channels);
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    let mut st = shared_cb.lock().unwrap_or_else(|e| e.into_inner());
                    st.fill_i16(data, channels);
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_output_stream(
                config,
                move |data: &mut [u16], _| {
                    let mut st = shared_cb.lock().unwrap_or_else(|e| e.into_inner());
                    st.fill_u16(data, channels);
                },
                err_fn,
                None,
            ),
            other => {
                return Err(format!("nicht unterstuetztes Sample-Format: {other}"));
            }
        }
        .map_err(|e| format!("Audio-Stream konnte nicht erstellt werden: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Audio-Stream konnte nicht gestartet werden: {e}"))?;

        Ok(Self {
            _stream: stream,
            shared,
            stream_error,
            output_rate,
            channels,
            device_name,
        })
    }

    /// Name des geoeffneten Ausgabegeraets.
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    /// Oeffnet das Standard-Audiogeraet oder faellt still auf [`NullAudioSink`] zurueck.
    pub fn open_or_null() -> Box<dyn AudioSink> {
        match Self::open() {
            Ok(sink) => Box::new(sink),
            Err(reason) => Box::new(NullAudioSink::new(reason)),
        }
    }
}

impl AudioSink for NativeAudioSink {
    fn output_sample_rate(&self) -> u32 {
        self.output_rate
    }

    fn push_samples(&mut self, samples: &[i16]) -> usize {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !st.enabled {
            return 0;
        }
        let written = st.ring.push(samples);
        if written > 0 {
            st.primed = true;
        }
        written
    }

    fn queued_samples(&self) -> usize {
        let st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.ring.len()
    }

    fn clear(&mut self) {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.ring.clear();
        st.resampler.reset();
        st.primed = false;
    }

    fn set_enabled(&mut self, enabled: bool) {
        let mut st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.enabled = enabled;
        if !enabled {
            st.ring.clear();
            st.resampler.reset();
            st.primed = false;
        }
    }

    fn is_enabled(&self) -> bool {
        let st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.enabled
    }

    fn is_running(&self) -> bool {
        !self.stream_error.load(Ordering::Relaxed)
    }

    fn underrun_samples(&self) -> u64 {
        let st = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        st.ring.underrun_samples()
    }

    fn status_text(&self) -> String {
        format!("cpal {} Hz {}ch", self.output_rate, self.channels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_audio_muted_outputs_silence_without_underrun() {
        let mut st = SharedAudio::new(64, 48_000);
        st.primed = true;
        st.enabled = false;

        let mut f32_buf = [1.0f32; 8];
        st.fill_f32(&mut f32_buf, 2);
        assert_eq!(f32_buf, [0.0; 8]);

        let mut i16_buf = [123i16; 8];
        st.fill_i16(&mut i16_buf, 2);
        assert_eq!(i16_buf, [0; 8]);

        let mut u16_buf = [0u16; 8];
        st.fill_u16(&mut u16_buf, 2);
        assert_eq!(u16_buf, [32_768; 8]);

        assert_eq!(st.ring.underrun_samples(), 0);
    }

    #[test]
    fn shared_audio_pulls_ring_and_underruns_to_silence() {
        let mut st = SharedAudio::new(64, OUTPUT_SAMPLE_RATE);
        st.ring.push(&[16_384, -16_384]);
        st.primed = true;

        let mut out = [99.0f32; 8]; // 4 Stereo-Frames: 2 echte + 2 Unterlauf
        st.fill_f32(&mut out, 2);
        assert!((out[0] - 0.5).abs() < 1e-6);
        assert!((out[1] - 0.5).abs() < 1e-6);
        assert!((out[2] + 0.5).abs() < 1e-6);
        assert!((out[3] + 0.5).abs() < 1e-6);
        assert_eq!(out[4], 0.0);
        assert_eq!(out[5], 0.0);
        assert_eq!(out[6], 0.0);
        assert_eq!(out[7], 0.0);
        assert_eq!(st.ring.underrun_samples(), 2);
    }

    #[test]
    fn open_or_null_never_panics() {
        let mut sink = NativeAudioSink::open_or_null();
        let _ = sink.status_text();
        sink.set_enabled(false);
        assert!(!sink.is_enabled());
        sink.set_enabled(true);
        assert!(sink.is_enabled());
        sink.clear();
    }
}
