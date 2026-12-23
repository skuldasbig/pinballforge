//! Deterministischer MSVC-LCG-Zufallsgenerator (Schritt B2).
//!
//! 1:1-Nachbildung von `sim_rand()` in `sim_runner.c`:
//! `state = state * 214013 + 2531011`, Rückgabe `(state >> 16) & 0x7FFF`.

/// MSVC-kompatibler 32-Bit-LCG (`rand()`-Ersatz für deterministische Simulation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsvcRng {
    state: u32,
    calls: u32,
}

impl MsvcRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed, calls: 0 }
    }

    pub fn reseed(&mut self, seed: u32) {
        self.state = seed;
        self.calls = 0;
    }

    pub const fn state(&self) -> u32 {
        self.state
    }

    pub const fn calls(&self) -> u32 {
        self.calls
    }

    /// Liefert eine Zufallszahl im Bereich `0..=32767` (identisch zu MSVC `rand()`).
    pub fn next_i32(&mut self) -> i32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        self.calls = self.calls.wrapping_add(1);
        ((self.state >> 16) & 0x7FFF) as i32
    }
}

impl Default for MsvcRng {
    fn default() -> Self {
        Self::new(1337)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::vectors::parse;

    const RNG_VEC: &str = include_str!("../../../tests/vectors/rng.vec");

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn msvc_lcg_matches_all_c_vectors() {
        let lines = parse("rng.vec", RNG_VEC).unwrap();
        assert_eq!(lines.len(), 2500);
        let mut rng = MsvcRng::new(0);
        let mut current_seed = None;
        let mut total_vals = 0usize;

        for rec in &lines {
            let seed = rec.bits32("seed")[0];
            let idx = rec.bits32("idx")[0];
            if current_seed != Some(seed) {
                rng.reseed(seed);
                current_seed = Some(seed);
                assert_eq!(idx, 0);
            }
            assert_eq!(rng.calls(), idx);
            let want = rec.bits32("vals");
            for (k, &w) in want.iter().enumerate() {
                let got = rng.next_i32() as u32;
                assert_eq!(got, w, "{}:{} seed={seed:#X} idx={}", rec.source, rec.line, idx as usize + k);
                total_vals += 1;
            }
            assert_eq!(rng.state(), rec.bits32("state")[0], "{}:{} state", rec.source, rec.line);
        }
        assert_eq!(total_vals, 50_000);
    }
}
