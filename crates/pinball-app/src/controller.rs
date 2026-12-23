//! Controller-Unterstuetzung ueber `gilrs` (Schritt J6, nativ XInput/evdev/IOKit & Web Gamepad-API).
//!
//! - Standardbelegung (Xbox-Layout):
//!   - LB / LT → Linker Flipper (`Action::FlipperLeft`)
//!   - RB / RT → Rechter Flipper (`Action::FlipperRight`)
//!   - A / Rechter Stick nach unten → Plunger (`Action::Plunger`)
//!   - X / Linker Stick links → Tisch links stossen (`Action::NudgeRight`)
//!   - B / Linker Stick rechts → Tisch rechts stossen (`Action::NudgeLeft`)
//!   - Y / Linker Stick hoch → Tisch unten stossen (`Action::NudgeUp`)
//!   - Start → Pause, Back/Select → Neues Spiel, Guide/Mode → Menue
//! - Hot-Plug-sicher: wird ein Controller getrennt, werden alle seine gedrueckten Aktionen sofort
//!   losgelassen, ohne Absturz und ohne die Tastatursteuerung zu stoeren.

use pinball_engine::{Action, InputState};
use std::collections::BTreeMap;

/// Schwellwert fuer analoge Trigger (LT/RT).
pub const TRIGGER_THRESHOLD: f32 = 0.35;
/// Schwellwert fuer den rechten Stick nach unten (Plunger).
pub const PLUNGER_STICK_THRESHOLD: f32 = 0.45;
/// Schwellwert fuer den linken Stick (Tisch stossen).
pub const NUDGE_STICK_THRESHOLD: f32 = 0.55;

/// Plattformunabhaengige Controller-Buttons fuer den testbaren [`ControllerMapper`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadButton {
    LeftBumper,
    LeftTrigger,
    RightBumper,
    RightTrigger,
    South,
    West,
    East,
    North,
    Start,
    Select,
    Mode,
}

/// Plattformunabhaengige Controller-Achsen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadAxis {
    LeftStickX,
    LeftStickY,
    RightStickY,
}

/// Simulierbares Controller-Ereignis (getrennt von echter Hardware fuer Unit-Tests).
#[derive(Debug, Clone, PartialEq)]
pub enum PadEvent {
    Connected { id: usize, name: String },
    Disconnected { id: usize },
    ButtonChanged { id: usize, button: PadButton, pressed: bool },
    AxisChanged { id: usize, axis: PadAxis, value: f32 },
}

#[derive(Debug, Clone, Default)]
struct PadState {
    name: String,
    lb: bool,
    lt: bool,
    rb: bool,
    rt: bool,
    south: bool,
    west: bool,
    east: bool,
    north: bool,
    start: bool,
    select: bool,
    mode: bool,
    left_x: f32,
    left_y: f32,
    right_y: f32,
}

impl PadState {
    fn clear_inputs(&mut self) {
        self.lb = false;
        self.lt = false;
        self.rb = false;
        self.rt = false;
        self.south = false;
        self.west = false;
        self.east = false;
        self.north = false;
        self.start = false;
        self.select = false;
        self.mode = false;
        self.left_x = 0.0;
        self.left_y = 0.0;
        self.right_y = 0.0;
    }

    fn apply_to(&self, out: &mut InputState) {
        if self.lb || self.lt {
            out.set(Action::FlipperLeft, true);
        }
        if self.rb || self.rt {
            out.set(Action::FlipperRight, true);
        }
        if self.south || self.right_y <= -PLUNGER_STICK_THRESHOLD {
            out.set(Action::Plunger, true);
        }
        if self.west || self.left_x <= -NUDGE_STICK_THRESHOLD {
            out.set(Action::NudgeRight, true);
        }
        if self.east || self.left_x >= NUDGE_STICK_THRESHOLD {
            out.set(Action::NudgeLeft, true);
        }
        if self.north || self.left_y >= NUDGE_STICK_THRESHOLD {
            out.set(Action::NudgeUp, true);
        }
        if self.start {
            out.set(Action::Pause, true);
        }
        if self.select {
            out.set(Action::NewGame, true);
        }
        if self.mode {
            out.set(Action::Menu, true);
        }
    }
}

/// Hardwarefreie Zustandsmaschine: bildet Controller-Ereignisse auf [`InputState`] ab.
#[derive(Debug, Clone, Default)]
pub struct ControllerMapper {
    pads: BTreeMap<usize, PadState>,
}

impl ControllerMapper {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn handle_event(&mut self, event: PadEvent) {
        match event {
            PadEvent::Connected { id, name } => {
                self.pads.insert(
                    id,
                    PadState {
                        name,
                        ..PadState::default()
                    },
                );
            }
            PadEvent::Disconnected { id } => {
                // Entfernen loescht alle gedrueckten Aktionen dieses Geraets sofort (Hot-Plug-sicher).
                self.pads.remove(&id);
            }
            PadEvent::ButtonChanged { id, button, pressed } => {
                let pad = self.pads.entry(id).or_default();
                match button {
                    PadButton::LeftBumper => pad.lb = pressed,
                    PadButton::LeftTrigger => pad.lt = pressed,
                    PadButton::RightBumper => pad.rb = pressed,
                    PadButton::RightTrigger => pad.rt = pressed,
                    PadButton::South => pad.south = pressed,
                    PadButton::West => pad.west = pressed,
                    PadButton::East => pad.east = pressed,
                    PadButton::North => pad.north = pressed,
                    PadButton::Start => pad.start = pressed,
                    PadButton::Select => pad.select = pressed,
                    PadButton::Mode => pad.mode = pressed,
                }
            }
            PadEvent::AxisChanged { id, axis, value } => {
                let pad = self.pads.entry(id).or_default();
                match axis {
                    PadAxis::LeftStickX => pad.left_x = value,
                    PadAxis::LeftStickY => pad.left_y = value,
                    PadAxis::RightStickY => pad.right_y = value,
                }
            }
        }
    }

    /// Vereinigt die gedrueckten Aktionen aller verbundenen Controller.
    pub fn input_state(&self) -> InputState {
        let mut out = InputState::default();
        for pad in self.pads.values() {
            pad.apply_to(&mut out);
        }
        out
    }

    /// Laesst alle Controller-Aktionen los (z. B. bei Fokusverlust).
    pub fn release_all(&mut self) {
        for pad in self.pads.values_mut() {
            pad.clear_inputs();
        }
    }

    pub fn connected_count(&self) -> usize {
        self.pads.len()
    }

    pub fn connected_names(&self) -> Vec<&str> {
        self.pads.values().map(|p| p.name.as_str()).collect()
    }
}

fn map_gilrs_button(btn: gilrs::Button) -> Option<PadButton> {
    use gilrs::Button;
    Some(match btn {
        Button::LeftTrigger => PadButton::LeftBumper,
        Button::LeftTrigger2 => PadButton::LeftTrigger,
        Button::RightTrigger => PadButton::RightBumper,
        Button::RightTrigger2 => PadButton::RightTrigger,
        Button::South => PadButton::South,
        Button::West => PadButton::West,
        Button::East => PadButton::East,
        Button::North => PadButton::North,
        Button::Start => PadButton::Start,
        Button::Select => PadButton::Select,
        Button::Mode => PadButton::Mode,
        _ => return None,
    })
}

fn map_gilrs_axis(axis: gilrs::Axis) -> Option<PadAxis> {
    use gilrs::Axis;
    Some(match axis {
        Axis::LeftStickX => PadAxis::LeftStickX,
        Axis::LeftStickY => PadAxis::LeftStickY,
        Axis::RightStickY => PadAxis::RightStickY,
        _ => return None,
    })
}

/// Live-Adapter fuer `gilrs` (funktioniert nativ unter Windows/Linux/macOS und als WASM Gamepad-API).
pub struct ControllerHost {
    gilrs: Option<gilrs::Gilrs>,
    mapper: ControllerMapper,
}

impl Default for ControllerHost {
    fn default() -> Self {
        Self::new()
    }
}

impl ControllerHost {
    pub fn new() -> Self {
        let mut mapper = ControllerMapper::new();
        #[cfg(target_arch = "wasm32")]
        let gilrs = if web_sys::window().is_some() {
            gilrs::Gilrs::new().ok()
        } else {
            None
        };
        #[cfg(not(target_arch = "wasm32"))]
        let gilrs = gilrs::Gilrs::new().ok();
        if let Some(ref g) = gilrs {
            for (id, gp) in g.gamepads() {
                if gp.is_connected() {
                    mapper.handle_event(PadEvent::Connected {
                        id: usize::from(id),
                        name: gp.name().to_string(),
                    });
                }
            }
        }
        Self { gilrs, mapper }
    }

    /// Fragt alle neuen Controller-Ereignisse ab und liefert den aktuellen [`InputState`].
    pub fn poll(&mut self) -> InputState {
        if let Some(ref mut g) = self.gilrs {
            while let Some(ev) = g.next_event() {
                let id = usize::from(ev.id);
                match ev.event {
                    gilrs::EventType::Connected => {
                        let name = g.gamepad(ev.id).name().to_string();
                        self.mapper.handle_event(PadEvent::Connected { id, name });
                    }
                    gilrs::EventType::Disconnected => {
                        self.mapper.handle_event(PadEvent::Disconnected { id });
                    }
                    gilrs::EventType::ButtonPressed(btn, _) => {
                        if let Some(button) = map_gilrs_button(btn) {
                            self.mapper.handle_event(PadEvent::ButtonChanged {
                                id,
                                button,
                                pressed: true,
                            });
                        }
                    }
                    gilrs::EventType::ButtonReleased(btn, _) => {
                        if let Some(button) = map_gilrs_button(btn) {
                            self.mapper.handle_event(PadEvent::ButtonChanged {
                                id,
                                button,
                                pressed: false,
                            });
                        }
                    }
                    gilrs::EventType::ButtonChanged(btn, val, _) => {
                        if let Some(button) = map_gilrs_button(btn) {
                            self.mapper.handle_event(PadEvent::ButtonChanged {
                                id,
                                button,
                                pressed: val >= TRIGGER_THRESHOLD,
                            });
                        }
                    }
                    gilrs::EventType::AxisChanged(axis, val, _) => {
                        if let Some(a) = map_gilrs_axis(axis) {
                            self.mapper.handle_event(PadEvent::AxisChanged {
                                id,
                                axis: a,
                                value: val,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        self.mapper.input_state()
    }

    pub fn release_all(&mut self) {
        self.mapper.release_all();
    }

    pub fn connected_count(&self) -> usize {
        self.mapper.connected_count()
    }

    pub fn connected_names(&self) -> Vec<&str> {
        self.mapper.connected_names()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn simulated_xbox_events_map_to_all_actions() {
        let mut m = ControllerMapper::new();
        m.handle_event(PadEvent::Connected {
            id: 1,
            name: "Xbox Controller".to_string(),
        });
        assert_eq!(m.connected_count(), 1);
        assert_eq!(m.connected_names(), vec!["Xbox Controller"]);

        let cases = [
            (PadButton::LeftBumper, Action::FlipperLeft),
            (PadButton::LeftTrigger, Action::FlipperLeft),
            (PadButton::RightBumper, Action::FlipperRight),
            (PadButton::RightTrigger, Action::FlipperRight),
            (PadButton::South, Action::Plunger),
            (PadButton::West, Action::NudgeRight),
            (PadButton::East, Action::NudgeLeft),
            (PadButton::North, Action::NudgeUp),
            (PadButton::Start, Action::Pause),
            (PadButton::Select, Action::NewGame),
            (PadButton::Mode, Action::Menu),
        ];

        for (btn, act) in cases {
            m.handle_event(PadEvent::ButtonChanged {
                id: 1,
                button: btn,
                pressed: true,
            });
            assert!(m.input_state().is_down(act), "{btn:?} muss {act:?} ausloesen");
            m.handle_event(PadEvent::ButtonChanged {
                id: 1,
                button: btn,
                pressed: false,
            });
            assert!(!m.input_state().is_down(act), "{btn:?} loslassen muss {act:?} loeschen");
        }

        // Analoge Sticks (Plunger + Nudges)
        m.handle_event(PadEvent::AxisChanged {
            id: 1,
            axis: PadAxis::RightStickY,
            value: -0.8,
        });
        assert!(m.input_state().is_down(Action::Plunger));
        m.handle_event(PadEvent::AxisChanged {
            id: 1,
            axis: PadAxis::RightStickY,
            value: -0.1,
        });
        assert!(!m.input_state().is_down(Action::Plunger));

        m.handle_event(PadEvent::AxisChanged {
            id: 1,
            axis: PadAxis::LeftStickX,
            value: -0.7,
        });
        assert!(m.input_state().is_down(Action::NudgeRight));
        m.handle_event(PadEvent::AxisChanged {
            id: 1,
            axis: PadAxis::LeftStickX,
            value: 0.7,
        });
        assert!(m.input_state().is_down(Action::NudgeLeft));
        assert!(!m.input_state().is_down(Action::NudgeRight));
        m.handle_event(PadEvent::AxisChanged {
            id: 1,
            axis: PadAxis::LeftStickY,
            value: 0.7,
        });
        assert!(m.input_state().is_down(Action::NudgeUp));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn disconnect_releases_all_held_actions_without_crashing() {
        let mut m = ControllerMapper::new();
        m.handle_event(PadEvent::Connected {
            id: 42,
            name: "Pad".to_string(),
        });
        m.handle_event(PadEvent::ButtonChanged {
            id: 42,
            button: PadButton::LeftBumper,
            pressed: true,
        });
        m.handle_event(PadEvent::AxisChanged {
            id: 42,
            axis: PadAxis::RightStickY,
            value: -1.0,
        });
        assert!(m.input_state().is_down(Action::FlipperLeft));
        assert!(m.input_state().is_down(Action::Plunger));

        // Geraet im gedrueckten Zustand trennen -> kein Absturz, alle Aktionen losgelassen
        m.handle_event(PadEvent::Disconnected { id: 42 });
        assert_eq!(m.connected_count(), 0);
        let st = m.input_state();
        for act in Action::ALL {
            assert!(!st.is_down(act), "Aktion {act:?} muss nach Trennung aus sein");
        }

        // Doppeltes Disconnect eines unbekannten Geraets bleibt harmlos
        m.handle_event(PadEvent::Disconnected { id: 42 });
        assert_eq!(m.connected_count(), 0);
    }

    #[test]
    fn controller_host_init_and_poll_never_panic() {
        let mut host = ControllerHost::new();
        let _ = host.poll();
        host.release_all();
    }
}
