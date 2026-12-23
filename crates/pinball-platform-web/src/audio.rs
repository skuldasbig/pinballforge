//! WebAudio-Ausgabe fuer den Browser (`wasm32`, Schritt I2).
//!
//! - Startet erst nach der ersten Nutzergeste (`resume_on_user_gesture`), gemaess Browser-Autoplay-Regeln.
//! - Nutzt primaer ein Inline-`AudioWorklet` (eigener Audio-Thread im Browser, Ringpuffer, Unterlauf = Stille).
//! - Faellt in nicht-sicheren Kontexten (ohne `audioWorklet`) oder waehrend des initialen Modulladens
//!   nahtlos auf geplante `AudioBufferSourceNode`-Bloecke mit kontinuierlichem [`LinearResampler`] zurueck.

/// Zielfuellstand im Browser (~93 ms bei 22 050 Hz): puffert Frame-Schwankungen bei 30–60 fps ab.
pub const WEB_TARGET_BUFFER_SAMPLES: usize = 2_048;

/// Berechnet die verbleibende gepufferte Eingabe-Sample-Anzahl aus `play_head_sec - now_sec`.
pub fn estimated_remote_queued_samples(play_head_sec: f64, now_sec: f64, input_rate: u32) -> usize {
    let ahead = (play_head_sec - now_sec).max(0.0);
    (ahead * f64::from(input_rate)).round() as usize
}

/// Inline-JS fuer den `AudioWorkletProcessor`: eigener Ringpuffer, Unterlauf liefert Stille `0.0`.
#[cfg(target_arch = "wasm32")]
const WORKLET_PROCESSOR_JS: &str = r#"
class PinballPcmProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.cap = 16384;
    this.buf = new Float32Array(this.cap);
    this.r = 0;
    this.w = 0;
    this.len = 0;
    this.muted = false;
    this.port.onmessage = (ev) => {
      const d = ev.data;
      if (d === 'clear') {
        this.r = 0;
        this.w = 0;
        this.len = 0;
      } else if (d === 'mute') {
        this.muted = true;
        this.r = 0;
        this.w = 0;
        this.len = 0;
      } else if (d === 'unmute') {
        this.muted = false;
      } else if (d instanceof Float32Array) {
        const free = this.cap - this.len;
        const n = Math.min(d.length, free);
        for (let i = 0; i < n; i++) {
          this.buf[this.w] = d[i];
          this.w = (this.w + 1) % this.cap;
        }
        this.len += n;
      }
    };
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) return true;
    const frames = out[0].length;
    if (this.muted) {
      for (let ch = 0; ch < out.length; ch++) out[ch].fill(0);
      return true;
    }
    for (let i = 0; i < frames; i++) {
      let s = 0;
      if (this.len > 0) {
        s = this.buf[this.r];
        this.r = (this.r + 1) % this.cap;
        this.len--;
      }
      for (let ch = 0; ch < out.length; ch++) {
        out[ch][i] = s;
      }
    }
    return true;
  }
}
registerProcessor('pinball-pcm-processor', PinballPcmProcessor);
"#;

#[cfg(target_arch = "wasm32")]
mod web_impl {
    use super::{WEB_TARGET_BUFFER_SAMPLES, WORKLET_PROCESSOR_JS, estimated_remote_queued_samples};
    use pinball_platform::{
        AudioRingBuffer, AudioSink, DEFAULT_RING_CAPACITY, LinearResampler, OUTPUT_SAMPLE_RATE,
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{AudioContext, AudioContextState, AudioWorkletNode, Blob, BlobPropertyBag, Url};

    enum WorkletState {
        Idle,
        Loading,
        Ready(AudioWorkletNode),
        Fallback,
    }

    struct WorkletSlot {
        state: WorkletState,
        muted: bool,
    }

    /// WebAudio-Implementierung von [`AudioSink`] fuer `wasm32`.
    pub struct WebAudioSink {
        ctx: Option<AudioContext>,
        worklet: Rc<RefCell<WorkletSlot>>,
        ring: AudioRingBuffer,
        resampler: LinearResampler,
        f32_scratch: Vec<f32>,
        output_rate: u32,
        play_head_sec: f64,
        enabled: bool,
        last_error: Option<String>,
    }

    impl Default for WebAudioSink {
        fn default() -> Self {
            Self::new()
        }
    }

    impl WebAudioSink {
        /// Erstellt den Sink im Wartezustand (legt noch keinen `AudioContext` an).
        pub fn new() -> Self {
            Self {
                ctx: None,
                worklet: Rc::new(RefCell::new(WorkletSlot {
                    state: WorkletState::Idle,
                    muted: false,
                })),
                ring: AudioRingBuffer::new(DEFAULT_RING_CAPACITY),
                resampler: LinearResampler::new(OUTPUT_SAMPLE_RATE, 48_000),
                f32_scratch: Vec::with_capacity(4_096),
                output_rate: 48_000,
                play_head_sec: 0.0,
                enabled: true,
                last_error: None,
            }
        }

        fn init_context(&mut self) {
            if self.ctx.is_some() {
                return;
            }
            let ctx = match AudioContext::new() {
                Ok(c) => c,
                Err(e) => {
                    self.last_error = Some(format!("AudioContext fehlgeschlagen: {e:?}"));
                    return;
                }
            };
            let rate = (ctx.sample_rate().round() as u32).max(8_000);
            self.output_rate = rate;
            self.resampler = LinearResampler::new(OUTPUT_SAMPLE_RATE, rate);
            self.play_head_sec = ctx.current_time();
            self.last_error = None;

            self.start_worklet_loader(&ctx);
            self.ctx = Some(ctx);
        }

        fn start_worklet_loader(&self, ctx: &AudioContext) {
            let Ok(worklet) = ctx.audio_worklet() else {
                self.worklet.borrow_mut().state = WorkletState::Fallback;
                return;
            };

            let parts = js_sys::Array::new();
            parts.push(&JsValue::from_str(WORKLET_PROCESSOR_JS));
            let props = BlobPropertyBag::new();
            props.set_type("application/javascript");
            let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &props) else {
                self.worklet.borrow_mut().state = WorkletState::Fallback;
                return;
            };
            let Ok(url) = Url::create_object_url_with_blob(&blob) else {
                self.worklet.borrow_mut().state = WorkletState::Fallback;
                return;
            };
            let Ok(promise) = worklet.add_module(&url) else {
                let _ = Url::revoke_object_url(&url);
                self.worklet.borrow_mut().state = WorkletState::Fallback;
                return;
            };

            self.worklet.borrow_mut().state = WorkletState::Loading;
            let ctx_clone = ctx.clone();
            let slot = Rc::clone(&self.worklet);
            spawn_local(async move {
                let loaded = JsFuture::from(promise).await;
                let _ = Url::revoke_object_url(&url);
                if loaded.is_err() {
                    slot.borrow_mut().state = WorkletState::Fallback;
                    return;
                }
                match AudioWorkletNode::new(&ctx_clone, "pinball-pcm-processor") {
                    Ok(node) => {
                        if node.connect_with_audio_node(&ctx_clone.destination()).is_ok() {
                            let mut s = slot.borrow_mut();
                            if s.muted
                                && let Ok(port) = node.port()
                            {
                                let _ = port.post_message(&JsValue::from_str("mute"));
                            }
                            s.state = WorkletState::Ready(node);
                        } else {
                            slot.borrow_mut().state = WorkletState::Fallback;
                        }
                    }
                    Err(_) => {
                        slot.borrow_mut().state = WorkletState::Fallback;
                    }
                }
            });
        }

        fn post_worklet_cmd(&self, cmd: &str) {
            let slot = self.worklet.borrow();
            if let WorkletState::Ready(ref node) = slot.state
                && let Ok(port) = node.port()
            {
                let _ = port.post_message(&JsValue::from_str(cmd));
            }
        }

        fn flush_to_web_audio(&mut self) {
            let Some(ctx) = self.ctx.clone() else {
                return;
            };
            if ctx.state() != AudioContextState::Running || !self.enabled {
                return;
            }

            self.f32_scratch.clear();
            self.resampler
                .drain_ring_mono_f32(&mut self.ring, &mut self.f32_scratch);
            if self.f32_scratch.is_empty() {
                return;
            }

            let now = ctx.current_time();
            let dur_sec = self.f32_scratch.len() as f64 / f64::from(self.output_rate);

            // Primaerpfad: AudioWorkletNode
            let sent_via_worklet = {
                let slot = self.worklet.borrow();
                if let WorkletState::Ready(ref node) = slot.state
                    && let Ok(port) = node.port()
                {
                    let arr = js_sys::Float32Array::from(self.f32_scratch.as_slice());
                    port.post_message(&arr.into()).is_ok()
                } else {
                    false
                }
            };

            if sent_via_worklet {
                if self.play_head_sec < now {
                    self.play_head_sec = now;
                }
                self.play_head_sec += dur_sec;
                return;
            }

            // Fallback (waehrend Worklet laedt oder ohne SecureContext): AudioBufferSourceNode
            let Ok(buf) = ctx.create_buffer(1, self.f32_scratch.len() as u32, self.output_rate as f32)
            else {
                return;
            };
            if buf.copy_to_channel(&self.f32_scratch, 0).is_err() {
                return;
            }
            let Ok(src) = ctx.create_buffer_source() else {
                return;
            };
            src.set_buffer(Some(&buf));
            if src.connect_with_audio_node(&ctx.destination()).is_err() {
                return;
            }
            let start_time = self.play_head_sec.max(now + 0.015);
            if src.start_with_when(start_time).is_ok() {
                self.play_head_sec = start_time + dur_sec;
            }
        }
    }

    impl AudioSink for WebAudioSink {
        fn output_sample_rate(&self) -> u32 {
            self.output_rate
        }

        fn target_buffer_samples(&self) -> usize {
            WEB_TARGET_BUFFER_SAMPLES
        }

        fn push_samples(&mut self, samples: &[i16]) -> usize {
            if !self.enabled || !self.is_running() {
                return 0;
            }
            let written = self.ring.push(samples);
            self.flush_to_web_audio();
            written
        }

        fn queued_samples(&self) -> usize {
            let remote = self.ctx.as_ref().map_or(0, |ctx| {
                estimated_remote_queued_samples(
                    self.play_head_sec,
                    ctx.current_time(),
                    OUTPUT_SAMPLE_RATE,
                )
            });
            self.ring.len() + remote
        }

        fn clear(&mut self) {
            self.ring.clear();
            self.resampler.reset();
            self.play_head_sec = self.ctx.as_ref().map_or(0.0, AudioContext::current_time);
            self.post_worklet_cmd("clear");
        }

        fn set_enabled(&mut self, enabled: bool) {
            self.enabled = enabled;
            self.worklet.borrow_mut().muted = !enabled;
            if enabled {
                self.post_worklet_cmd("unmute");
            } else {
                self.ring.clear();
                self.resampler.reset();
                self.play_head_sec = self.ctx.as_ref().map_or(0.0, AudioContext::current_time);
                self.post_worklet_cmd("mute");
            }
        }

        fn is_enabled(&self) -> bool {
            self.enabled
        }

        fn resume_on_user_gesture(&mut self) {
            self.init_context();
            if let Some(ref ctx) = self.ctx
                && ctx.state() != AudioContextState::Running
            {
                let _ = ctx.resume();
            }
        }

        fn is_running(&self) -> bool {
            self.ctx
                .as_ref()
                .is_some_and(|ctx| ctx.state() == AudioContextState::Running)
        }

        fn underrun_samples(&self) -> u64 {
            self.ring.underrun_samples()
        }

        fn status_text(&self) -> String {
            if let Some(ref err) = self.last_error {
                return format!("WebAudio Fehler: {err}");
            }
            let Some(ref ctx) = self.ctx else {
                return "WebAudio (wartet auf Klick/Taste)".to_string();
            };
            let mode = match self.worklet.borrow().state {
                WorkletState::Ready(_) => "Worklet",
                WorkletState::Fallback => "Buffer",
                WorkletState::Loading => "laedt",
                WorkletState::Idle => "bereit",
            };
            match ctx.state() {
                AudioContextState::Running => format!("WebAudio {} Hz ({mode})", self.output_rate),
                AudioContextState::Suspended => {
                    format!("WebAudio pausiert ({} Hz, Klick noetig)", self.output_rate)
                }
                AudioContextState::Closed => "WebAudio geschlossen".to_string(),
                _ => format!("WebAudio ({} Hz)", self.output_rate),
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use web_impl::WebAudioSink;

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_platform::MIXER_SAMPLE_RATE;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn remote_queue_estimate_clamps_at_zero_and_scales_by_rate() {
        assert_eq!(estimated_remote_queued_samples(1.0, 1.5, MIXER_SAMPLE_RATE), 0);
        assert_eq!(estimated_remote_queued_samples(2.0, 2.0, MIXER_SAMPLE_RATE), 0);
        assert_eq!(
            estimated_remote_queued_samples(2.1, 2.0, MIXER_SAMPLE_RATE),
            1_103
        );
    }
}
