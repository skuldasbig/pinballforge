//! Abstrakte Eingabe: Die Engine kennt nur Aktionen, keine Tasten oder Buttons.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    FlipperLeft,
    FlipperRight,
    Plunger,
    NudgeLeft,
    NudgeRight,
    NudgeUp,
    Pause,
    NewGame,
    Menu,
}

impl Action {
    pub const ALL: [Action; 9] = [
        Action::FlipperLeft,
        Action::FlipperRight,
        Action::Plunger,
        Action::NudgeLeft,
        Action::NudgeRight,
        Action::NudgeUp,
        Action::Pause,
        Action::NewGame,
        Action::Menu,
    ];

    const fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// Zustand aller Aktionen fuer einen Simulationsschritt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState(u16);

impl InputState {
    pub fn set(&mut self, action: Action, down: bool) {
        if down {
            self.0 |= action.bit();
        } else {
            self.0 &= !action.bit();
        }
    }

    pub fn is_down(&self, action: Action) -> bool {
        self.0 & action.bit() != 0
    }

    /// Alle Aktionen loslassen (z. B. bei Fokusverlust).
    pub fn release_all(&mut self) {
        self.0 = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn set_and_release() {
        let mut s = InputState::default();
        for a in Action::ALL {
            assert!(!s.is_down(a));
        }
        s.set(Action::FlipperLeft, true);
        s.set(Action::Plunger, true);
        assert!(s.is_down(Action::FlipperLeft));
        assert!(s.is_down(Action::Plunger));
        assert!(!s.is_down(Action::FlipperRight));
        s.set(Action::FlipperLeft, false);
        assert!(!s.is_down(Action::FlipperLeft));
        s.release_all();
        assert_eq!(s, InputState::default());
    }
}
