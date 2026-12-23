//! Tastatur-Belegung (Schritt J5): Standardtasten aus `Pinball.exe` (`0x9F..=0xA4`),
//! Mapping `egui::Key ↔ Windows-VK → Action`, Speichern/Laden ueber `Options`/`Storage`
//! (100 % kompatibel zu `pinball_recomp.ini`, inkl. `"Left Flippper key"`), Doppelbelegung verhindert.

use eframe::egui;
use pinball_assets::pe::PeResources;
use pinball_engine::game::c_atoi;
use pinball_engine::options::Options;
use pinball_engine::{Action, InputState};

/// Erste Stringtable-Resource-ID der 6 Standardtasten (`0x9F..=0xA4`, `options_hsdlg.c:84`).
pub const RC_KEY_BASE: u32 = 0x9F;

/// Fallback-Standardtasten wie `k_def_vks` in `options_hsdlg.c:74`.
pub const FALLBACK_DEFAULT_VKS: [i32; 6] = [0x5A, 0xBF, 0x20, 0x58, 0xBE, 0x26];

/// Exakte INI-Schluesselnamen aus `options_hsdlg.c:95-100` (inkl. Original-Tippfehler `Flippper`).
pub const KEY_INI_NAMES: [&str; 6] = [
    "Left Flippper key",
    "Right Flipper key",
    "Plunger key",
    "Left Table Bump key",
    "Right Table Bump key",
    "Bottom Table Bump key",
];

/// Anzeigenamen fuer den egui-Tastenbelegungs-Dialog.
pub const KEY_LABELS: [&str; 6] = [
    "Linker Flipper",
    "Rechter Flipper",
    "Plunger (Abschuss)",
    "Tisch links stossen",
    "Tisch rechts stossen",
    "Tisch unten stossen",
];

/// Zuordnung der 6 belegbaren Slots zu Engine-[`Action`]s (analog `game.rs::action_key`).
pub const KEY_ACTIONS: [Action; 6] = [
    Action::FlipperLeft,
    Action::FlipperRight,
    Action::Plunger,
    Action::NudgeRight,
    Action::NudgeLeft,
    Action::NudgeUp,
];

/// Liest die 6 Standard-VK-Codes aus den PE-Resources der Original-`Pinball.exe`
/// (`pb_get_rc_int(0x9F + i)` aus `config.c:142` / `options_hsdlg.c:84`).
pub fn default_vks_from_pe(pe: &PeResources) -> [i32; 6] {
    let mut vks = FALLBACK_DEFAULT_VKS;
    for (i, slot) in vks.iter_mut().enumerate() {
        if let Some(s) = pe.get_string(RC_KEY_BASE + i as u32)
            && !s.is_empty()
        {
            *slot = c_atoi(s);
        }
    }
    vks
}

/// Bildet eine [`egui::Key`] auf den zugehoerigen Windows-VK-Code ab.
pub fn egui_key_to_vk(key: egui::Key) -> Option<i32> {
    use egui::Key;
    Some(match key {
        Key::A => 0x41,
        Key::B => 0x42,
        Key::C => 0x43,
        Key::D => 0x44,
        Key::E => 0x45,
        Key::F => 0x46,
        Key::G => 0x47,
        Key::H => 0x48,
        Key::I => 0x49,
        Key::J => 0x4A,
        Key::K => 0x4B,
        Key::L => 0x4C,
        Key::M => 0x4D,
        Key::N => 0x4E,
        Key::O => 0x4F,
        Key::P => 0x50,
        Key::Q => 0x51,
        Key::R => 0x52,
        Key::S => 0x53,
        Key::T => 0x54,
        Key::U => 0x55,
        Key::V => 0x56,
        Key::W => 0x57,
        Key::X => 0x58,
        Key::Y => 0x59,
        Key::Z => 0x5A,
        Key::Num0 => 0x30,
        Key::Num1 => 0x31,
        Key::Num2 => 0x32,
        Key::Num3 => 0x33,
        Key::Num4 => 0x34,
        Key::Num5 => 0x35,
        Key::Num6 => 0x36,
        Key::Num7 => 0x37,
        Key::Num8 => 0x38,
        Key::Num9 => 0x39,
        Key::Space => 0x20,
        Key::Enter => 0x0D,
        Key::Tab => 0x09,
        Key::Backspace => 0x08,
        Key::ArrowLeft => 0x25,
        Key::ArrowUp => 0x26,
        Key::ArrowRight => 0x27,
        Key::ArrowDown => 0x28,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::Semicolon => 0xBA,
        Key::Equals => 0xBB,
        Key::Comma => 0xBC,
        Key::Minus => 0xBD,
        Key::Period => 0xBE,
        Key::Slash => 0xBF,
        Key::Backtick => 0xC0,
        Key::OpenBracket => 0xDB,
        Key::Backslash => 0xDC,
        Key::CloseBracket => 0xDD,
        Key::Quote => 0xDE,
        _ => return None,
    })
}

/// Bildet einen Windows-VK-Code auf [`egui::Key`] ab.
pub fn vk_to_egui_key(vk: i32) -> Option<egui::Key> {
    use egui::Key;
    Some(match vk {
        0x41 => Key::A,
        0x42 => Key::B,
        0x43 => Key::C,
        0x44 => Key::D,
        0x45 => Key::E,
        0x46 => Key::F,
        0x47 => Key::G,
        0x48 => Key::H,
        0x49 => Key::I,
        0x4A => Key::J,
        0x4B => Key::K,
        0x4C => Key::L,
        0x4D => Key::M,
        0x4E => Key::N,
        0x4F => Key::O,
        0x50 => Key::P,
        0x51 => Key::Q,
        0x52 => Key::R,
        0x53 => Key::S,
        0x54 => Key::T,
        0x55 => Key::U,
        0x56 => Key::V,
        0x57 => Key::W,
        0x58 => Key::X,
        0x59 => Key::Y,
        0x5A => Key::Z,
        0x30 => Key::Num0,
        0x31 => Key::Num1,
        0x32 => Key::Num2,
        0x33 => Key::Num3,
        0x34 => Key::Num4,
        0x35 => Key::Num5,
        0x36 => Key::Num6,
        0x37 => Key::Num7,
        0x38 => Key::Num8,
        0x39 => Key::Num9,
        0x20 => Key::Space,
        0x0D => Key::Enter,
        0x09 => Key::Tab,
        0x08 => Key::Backspace,
        0x25 => Key::ArrowLeft,
        0x26 => Key::ArrowUp,
        0x27 => Key::ArrowRight,
        0x28 => Key::ArrowDown,
        0x2D => Key::Insert,
        0x2E => Key::Delete,
        0x24 => Key::Home,
        0x23 => Key::End,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0xBA => Key::Semicolon,
        0xBB => Key::Equals,
        0xBC => Key::Comma,
        0xBD => Key::Minus,
        0xBE => Key::Period,
        0xBF => Key::Slash,
        0xC0 => Key::Backtick,
        0xDB => Key::OpenBracket,
        0xDC => Key::Backslash,
        0xDD => Key::CloseBracket,
        0xDE => Key::Quote,
        _ => return None,
    })
}

/// Lesbare Bezeichnung eines Windows-VK-Codes fuer die UI.
pub fn vk_display_name(vk: i32) -> String {
    match vk {
        0x41..=0x5A | 0x30..=0x39 => char::from_u32(vk as u32)
            .map(|c| c.to_string())
            .unwrap_or_else(|| format!("0x{vk:02X}")),
        0x20 => "Leertaste".to_string(),
        0x0D => "Enter".to_string(),
        0x09 => "Tab".to_string(),
        0x08 => "Ruecktaste".to_string(),
        0x25 => "Pfeil links".to_string(),
        0x26 => "Pfeil hoch".to_string(),
        0x27 => "Pfeil rechts".to_string(),
        0x28 => "Pfeil runter".to_string(),
        0x2D => "Einfg".to_string(),
        0x2E => "Entf".to_string(),
        0x24 => "Pos1".to_string(),
        0x23 => "Ende".to_string(),
        0x21 => "Bild hoch".to_string(),
        0x22 => "Bild runter".to_string(),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        other => format!("VK 0x{other:02X}"),
    }
}

/// Konfigurierbare Tastenbelegung mit Standardwerten aus `Pinball.exe` und Duplikatschutz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBindings {
    defaults: [i32; 6],
    vks: [i32; 6],
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            defaults: FALLBACK_DEFAULT_VKS,
            vks: FALLBACK_DEFAULT_VKS,
        }
    }
}

impl KeyBindings {
    pub fn from_defaults(defaults: [i32; 6]) -> Self {
        Self {
            defaults,
            vks: defaults,
        }
    }

    /// Laedt benutzerdefinierte Tasten aus `Options` (Fallback auf `defaults` aus `Pinball.exe`).
    pub fn from_options(defaults: [i32; 6], opt: &Options) -> Self {
        let mut vks = defaults;
        for (i, slot) in vks.iter_mut().enumerate() {
            *slot = opt.get_int("Pinball", KEY_INI_NAMES[i], defaults[i]);
        }
        Self { defaults, vks }
    }

    /// Schreibt alle 6 Tasten unter den Original-INI-Namen in `Options`.
    pub fn save_to_options(&self, opt: &mut Options) {
        for (i, &vk) in self.vks.iter().enumerate() {
            opt.set_int("Pinball", KEY_INI_NAMES[i], vk);
        }
    }

    pub fn vks(&self) -> &[i32; 6] {
        &self.vks
    }

    pub fn defaults(&self) -> &[i32; 6] {
        &self.defaults
    }

    /// Belegt `slot` (`0..6`) neu. Verhindert Doppelbelegung: ist `vk` schon einem anderen Slot
    /// zugeordnet, bleibt alles unveraendert und `Err(belegter_slot)` wird zurueckgegeben.
    pub fn set_key(&mut self, slot: usize, vk: i32) -> Result<(), usize> {
        if slot >= 6 {
            return Err(slot);
        }
        for (other, &existing) in self.vks.iter().enumerate() {
            if other != slot && existing == vk {
                return Err(other);
            }
        }
        self.vks[slot] = vk;
        Ok(())
    }

    /// Setzt alle 6 Tasten auf die Standardwerte aus `Pinball.exe` zurueck.
    pub fn reset_defaults(&mut self) {
        self.vks = self.defaults;
    }

    /// Ordnet einer [`egui::Key`] die konfigurierte [`Action`] zu (inkl. fester Systemtasten F2/F3/Esc).
    pub fn action_for_egui_key(&self, key: egui::Key) -> Option<Action> {
        match key {
            egui::Key::F2 => return Some(Action::NewGame),
            egui::Key::F3 => return Some(Action::Pause),
            egui::Key::Escape => return Some(Action::Menu),
            _ => {}
        }
        let vk = egui_key_to_vk(key)?;
        for (i, &bound) in self.vks.iter().enumerate() {
            if bound == vk {
                return Some(KEY_ACTIONS[i]);
            }
        }
        None
    }

    /// Liest den aktuellen Tastaturzustand aus `egui::InputState` in unser [`InputState`].
    pub fn poll_egui_input(&self, egui_in: &egui::InputState, out: &mut InputState) {
        out.release_all();
        for (i, &vk) in self.vks.iter().enumerate() {
            if let Some(key) = vk_to_egui_key(vk)
                && egui_in.key_down(key)
            {
                out.set(KEY_ACTIONS[i], true);
            }
        }
        if egui_in.key_down(egui::Key::F2) {
            out.set(Action::NewGame, true);
        }
        if egui_in.key_down(egui::Key::F3) {
            out.set(Action::Pause, true);
        }
        if egui_in.key_down(egui::Key::Escape) {
            out.set(Action::Menu, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinball_platform::{MemStorage, Storage as _};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn egui_key_mapping_save_load_and_duplicate_rejection() {
        let mut kb = KeyBindings::default();
        assert_eq!(kb.action_for_egui_key(egui::Key::Z), Some(Action::FlipperLeft));
        assert_eq!(kb.action_for_egui_key(egui::Key::Slash), Some(Action::FlipperRight));
        assert_eq!(kb.action_for_egui_key(egui::Key::Space), Some(Action::Plunger));
        assert_eq!(kb.action_for_egui_key(egui::Key::X), Some(Action::NudgeRight));
        assert_eq!(kb.action_for_egui_key(egui::Key::Period), Some(Action::NudgeLeft));
        assert_eq!(kb.action_for_egui_key(egui::Key::ArrowUp), Some(Action::NudgeUp));
        assert_eq!(kb.action_for_egui_key(egui::Key::F2), Some(Action::NewGame));
        assert_eq!(kb.action_for_egui_key(egui::Key::F3), Some(Action::Pause));
        assert_eq!(kb.action_for_egui_key(egui::Key::Escape), Some(Action::Menu));

        // Doppelbelegung wird abgelehnt: Slot 0 darf nicht auf Slash (Slot 1) gelegt werden
        let err = kb.set_key(0, egui_key_to_vk(egui::Key::Slash).unwrap());
        assert_eq!(err, Err(1));
        assert_eq!(kb.vks()[0], 0x5A);

        // Dieselbe Taste erneut auf denselben Slot ist erlaubt
        assert_eq!(kb.set_key(0, 0x5A), Ok(()));

        // Freie Taste A zuweisen + Round-Trip ueber Options & Storage (inkl. "Left Flippper key")
        assert_eq!(kb.set_key(0, egui_key_to_vk(egui::Key::A).unwrap()), Ok(()));
        assert_eq!(kb.action_for_egui_key(egui::Key::A), Some(Action::FlipperLeft));
        assert_eq!(kb.action_for_egui_key(egui::Key::Z), None);

        let mut opt = Options::new();
        kb.save_to_options(&mut opt);
        let ini = opt.to_ini();
        assert!(ini.contains("Left Flippper key=65"), "INI muss Original-Keynamen enthalten: {ini}");

        let mut storage = MemStorage::new();
        storage.set("pinball_recomp.ini", ini.as_bytes());
        let loaded_opt = Options::from_ini(
            std::str::from_utf8(&storage.get("pinball_recomp.ini").unwrap()).unwrap(),
        );
        let loaded_kb = KeyBindings::from_options(FALLBACK_DEFAULT_VKS, &loaded_opt);
        assert_eq!(loaded_kb, kb);

        // Reset stellt Standardwerte wieder her
        let mut kb2 = loaded_kb;
        kb2.reset_defaults();
        assert_eq!(kb2.vks(), &FALLBACK_DEFAULT_VKS);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn vk_egui_roundtrip_and_display_names() {
        for vk in FALLBACK_DEFAULT_VKS {
            let k = vk_to_egui_key(vk).expect("Standard-VK muss auf egui::Key abbilden");
            assert_eq!(egui_key_to_vk(k), Some(vk));
            assert!(!vk_display_name(vk).is_empty());
        }
        assert_eq!(vk_display_name(0x20), "Leertaste");
        assert_eq!(vk_display_name(0x5A), "Z");
        assert_eq!(vk_display_name(0xBF), "/");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn vl_default_keys_from_pinball_exe_match_c_get_rc_int() {
        let Ok(dir) = std::env::var("PB_ASSETS") else {
            println!("SKIPPED (keine Assets): vl_default_keys_from_pinball_exe_match_c_get_rc_int");
            return;
        };
        let loaded = crate::native_assets::load_assets_from_dir(std::path::Path::new(&dir))
            .expect("PB_ASSETS laden");
        use pinball_platform::AssetSource as _;
        let exe = loaded.assets.read("Pinball.exe").expect("Pinball.exe");
        let pe = PeResources::parse(&exe).expect("PE parsen");
        let vks = default_vks_from_pe(&pe);
        // Referenzwerte aus Original-Pinball.exe (`pb_get_rc_int(0x9F..=0xA4)`):
        // 0x9F=90 ('Z'), 0xA0=191 (VK_OEM_2 '/'), 0xA1=32 (VK_SPACE),
        // 0xA2=88 ('X'), 0xA3=190 (VK_OEM_PERIOD '.'), 0xA4=38 (VK_UP)
        assert_eq!(vks, [90, 191, 32, 88, 190, 38]);
    }
}
