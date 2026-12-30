//! Global shortcuts belong to the user, independently of display presets.
use serde::{Deserialize, Serialize};
use std::fmt;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_F1, VK_F11, VK_O,
};

pub const MODIFIERS: &[(u32, &str)] = &[
    (MOD_CONTROL | MOD_ALT, "Ctrl+Alt"),
    (MOD_CONTROL | MOD_SHIFT, "Ctrl+Shift"),
    (MOD_ALT | MOD_SHIFT, "Alt+Shift"),
    (MOD_CONTROL | MOD_ALT | MOD_SHIFT, "Ctrl+Alt+Shift"),
];
// Win32 virtual-key codes for letters, digits and F1..F11.
pub const KEYS: &[u8] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789\x70\x71\x72\x73\x74\x75\x76\x77\x78\x79\x7a";

pub fn key_name(key: u8) -> String {
    if (VK_F1..=VK_F11).contains(&u16::from(key)) {
        format!("F{}", u16::from(key) - VK_F1 + 1)
    } else {
        char::from(key).to_string()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    pub modifiers: u32,
    pub key: u8,
}

impl Shortcut {
    fn modifier_name(self) -> Option<&'static str> {
        MODIFIERS
            .iter()
            .find(|m| m.0 == self.modifiers)
            .map(|m| m.1)
    }
    pub fn valid(self) -> bool {
        self.modifier_name().is_some() && KEYS.contains(&self.key)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}+{}",
            self.modifier_name().unwrap_or("?"),
            key_name(self.key)
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    pub toggle: Option<Shortcut>,
    pub peek: Option<Shortcut>,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            toggle: Some(Shortcut {
                modifiers: MOD_CONTROL | MOD_ALT,
                key: VK_O as u8,
            }),
            peek: None,
        }
    }
}

impl Shortcuts {
    pub fn sanitize(&mut self) {
        self.toggle = self.toggle.filter(|key| key.valid());
        self.peek = self
            .peek
            .filter(|key| key.valid() && Some(*key) != self.toggle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Store;

    #[test]
    fn legacy_and_explicitly_disabled_shortcuts_are_distinct() {
        let mut store: Store = serde_json::from_str(r#"{"active":{"language":"en"}}"#).unwrap();
        assert_eq!(store.shortcuts.toggle.unwrap().to_string(), "Ctrl+Alt+O");
        assert_eq!(store.shortcuts.peek, None);
        store.shortcuts.toggle = None;
        let json = serde_json::to_string(&store).unwrap();
        assert_eq!(
            serde_json::from_str::<Store>(&json).unwrap().shortcuts,
            store.shortcuts
        );
    }
    #[test]
    fn rejects_reserved_keys_unknown_modifiers_and_duplicates() {
        let mut keys = Shortcuts::default();
        keys.peek = keys.toggle;
        keys.sanitize();
        assert!(keys.toggle.is_some() && keys.peek.is_none());
        for (modifiers, key) in [(0, b'A'), (8, b'O'), (MOD_CONTROL, 0x7b), (MOD_ALT, 0)] {
            assert!(!Shortcut { modifiers, key }.valid());
        }
        assert_eq!(key_name(VK_F1 as u8), "F1");
        assert_eq!(key_name(*KEYS.last().unwrap()), "F11");
    }
}
