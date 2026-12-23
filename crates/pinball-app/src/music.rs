//! Titelmusik: spielt `PINBALL.MID` per Software-Synthese (`rustysynth`), nativ und im Browser gleich.
//!
//! Wie das Original (MCI) laeuft das Stueck in Schleife und beginnt nach Stopp wieder von vorn.

use pinball_platform::{MusicSink, OUTPUT_SAMPLE_RATE};
use rustysynth::{MidiFile, MidiFileSequencer, SoundFont, Synthesizer, SynthesizerSettings};
use std::sync::Arc;

/// Dateiname der SoundFont (liegt neben dem Programm bzw. neben `index.html`).
pub const SOUNDFONT_FILE: &str = "TimGM6mb.sf2";

#[derive(Default)]
pub struct MidiMusic {
    sequencer: Option<MidiFileSequencer>,
    song: Option<Arc<MidiFile>>,
    playing: bool,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl MidiMusic {
    pub fn new() -> Self {
        Self::default()
    }

    /// Startet das Stueck von vorn, sobald SoundFont und MIDI-Datei da sind.
    fn restart(&mut self) {
        if let (Some(seq), Some(song)) = (self.sequencer.as_mut(), self.song.as_ref()) {
            seq.play(song, true);
        }
    }
}

impl MusicSink for MidiMusic {
    fn play_theme(&mut self) {
        self.playing = true;
        self.restart();
    }

    fn stop(&mut self) {
        self.playing = false;
        if let Some(seq) = self.sequencer.as_mut() {
            seq.stop();
        }
    }

    fn load_soundfont(&mut self, mut sf2: &[u8]) -> Result<(), String> {
        let font = SoundFont::new(&mut sf2).map_err(|e| format!("SoundFont defekt: {e}"))?;
        let settings = SynthesizerSettings::new(OUTPUT_SAMPLE_RATE as i32);
        let synth = Synthesizer::new(&Arc::new(font), &settings)
            .map_err(|e| format!("Synthesizer: {e}"))?;
        self.sequencer = Some(MidiFileSequencer::new(synth));
        if self.playing {
            self.restart();
        }
        Ok(())
    }

    fn load_song(&mut self, midi: Option<&[u8]>) -> Result<(), String> {
        if let Some(seq) = self.sequencer.as_mut() {
            seq.stop();
        }
        self.song = None;
        let Some(mut data) = midi else {
            return Ok(());
        };
        let song = MidiFile::new(&mut data).map_err(|e| format!("MIDI-Datei defekt: {e}"))?;
        self.song = Some(Arc::new(song));
        if self.playing {
            self.restart();
        }
        Ok(())
    }

    fn mix_into(&mut self, out: &mut [i16]) {
        if !self.playing || self.song.is_none() {
            return;
        }
        let Some(seq) = self.sequencer.as_mut() else {
            return;
        };
        self.left.resize(out.len(), 0.0);
        self.right.resize(out.len(), 0.0);
        seq.render(&mut self.left, &mut self.right);
        for ((o, l), r) in out.iter_mut().zip(&self.left).zip(&self.right) {
            let music = ((l + r) * 0.5 * 32_767.0).clamp(-32_768.0, 32_767.0) as i16;
            *o = o.saturating_add(music);
        }
    }
}

/// Sucht die SoundFont neben dem Programm, im Arbeitsordner und in `soundfont/` darueber.
#[cfg(not(target_arch = "wasm32"))]
pub fn find_soundfont() -> Option<Vec<u8>> {
    let exe = std::env::current_exe().ok();
    let cwd = std::env::current_dir().ok();
    exe.iter()
        .flat_map(|p| p.ancestors().skip(1).take(3))
        .chain(cwd.as_deref())
        .flat_map(|dir| [dir.join(SOUNDFONT_FILE), dir.join("soundfont").join(SOUNDFONT_FILE)])
        .find_map(|path| std::fs::read(path).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOUNDFONT: &[u8] = include_bytes!("../../../soundfont/TimGM6mb.sf2");

    /// Minimale MIDI-Datei: eine Viertelnote (C4) auf Kanal 1.
    const ONE_NOTE: &[u8] = &[
        b'M', b'T', b'h', b'd', 0, 0, 0, 6, 0, 0, 0, 1, 0, 96, b'M', b'T', b'r', b'k', 0, 0, 0, 12,
        0x00, 0x90, 60, 100, 0x60, 0x80, 60, 0, 0x00, 0xFF, 0x2F, 0x00,
    ];

    fn peak(music: &mut MidiMusic) -> u16 {
        let mut out = vec![0i16; 4_096];
        music.mix_into(&mut out);
        out.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn plays_in_any_load_order_loops_and_stops() {
        let mut music = MidiMusic::new();
        music.play_theme();
        assert_eq!(peak(&mut music), 0);
        music.load_song(Some(ONE_NOTE)).unwrap();
        music.load_soundfont(SOUNDFONT).unwrap();
        assert!(peak(&mut music) > 500);
        // Lange nach Ende des Stuecks ist dank Schleife weiter etwas zu hoeren.
        for _ in 0..40 {
            peak(&mut music);
        }
        assert!((0..8).any(|_| peak(&mut music) > 500));
        music.stop();
        assert_eq!(peak(&mut music), 0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn broken_input_is_an_error_not_a_panic() {
        let mut music = MidiMusic::new();
        assert!(music.load_song(Some(b"kaputt")).is_err());
        assert!(music.load_soundfont(b"kaputt").is_err());
    }
}
