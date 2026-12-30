//! Window-owned hotkeys. Acquire replacements before persisting the draft.
//! Keeping shared registrations alive also makes a two-key swap gapless.
use crate::game::{self, HOTKEY_ID as FIRST_ID};
use music_overlay::shortcut::{Shortcut, Shortcuts};
use std::rc::Rc;
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::MOD_NOREPEAT};

const SLOTS: usize = 4; // two active plus two tentative registrations

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Toggle,
    Peek,
}

struct Registration {
    hwnd: HWND,
    id: i32,
    key: Shortcut,
}

impl Drop for Registration {
    fn drop(&mut self) {
        // Probe instances use no OS registrations.
        if !self.hwnd.is_null() {
            game::unregister_hotkey(self.hwnd, self.id);
        }
    }
}

#[derive(Default)]
pub struct Hotkeys {
    toggle: Option<Rc<Registration>>,
    peek: Option<Rc<Registration>>,
}

impl Hotkeys {
    pub fn live(&self) -> Shortcuts {
        Shortcuts {
            toggle: self.toggle.as_ref().map(|r| r.key),
            peek: self.peek.as_ref().map(|r| r.key),
        }
    }

    pub fn command(&self, id: usize, data: isize) -> Option<Command> {
        for (binding, command) in [(&self.toggle, Command::Toggle), (&self.peek, Command::Peek)] {
            let Some(r) = binding else { continue };
            // Ignore a queued notification if its slot now names a different key.
            if r.id as usize == id
                && (data == 0
                    || ((data as u32 & 0xffff) & !MOD_NOREPEAT == r.key.modifiers
                        && (data as u32 >> 16) == u32::from(r.key.key)))
            {
                return Some(command);
            }
        }
        None
    }

    // At startup keep whichever shortcuts are available. During edits a new
    // conflict must reject the entire draft, including any earlier new key.
    pub fn start(hwnd: HWND, wanted: Shortcuts) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let result = Self::default().reserve(hwnd, wanted, |e| errors.push(e));
        (result, errors)
    }

    pub fn prepare(&self, hwnd: HWND, wanted: Shortcuts) -> Result<Self, String> {
        let mut error = None;
        let candidate = self.reserve(hwnd, wanted, |e| error = Some(e));
        match error {
            Some(e) => Err(e),
            None => Ok(candidate),
        }
    }

    fn reserve(&self, hwnd: HWND, wanted: Shortcuts, mut report: impl FnMut(String)) -> Self {
        let old = [self.toggle.as_ref(), self.peek.as_ref()];
        let mut slots = (FIRST_ID..FIRST_ID + SLOTS as i32)
            .filter(|id| !old.iter().flatten().any(|r| r.id == *id));
        let mut acquire = |key: Shortcut| {
            if !key.valid() {
                report("잘못된 키 조합 / Invalid shortcut".into());
                return None;
            }
            if let Some(r) = old.iter().flatten().find(|r| r.key == key) {
                return Some(Rc::clone(r));
            }
            let id = slots.next()?;
            if !hwnd.is_null()
                && let Err(error) = game::register_hotkey(hwnd, id, key)
            {
                report(error);
                return None;
            }
            Some(Rc::new(Registration { hwnd, id, key }))
        };
        let toggle = wanted.toggle.and_then(&mut acquire);
        let peek = if wanted.peek.is_some() && wanted.peek == wanted.toggle {
            report("단축키 중복 / Duplicate shortcut".into());
            None
        } else {
            wanted.peek.and_then(acquire)
        };
        Self { toggle, peek }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    #[ignore = "Temporarily reserves Ctrl+Alt+Shift+F9 through F11 on an interactive desktop"]
    fn live_collision_releases_tentative_keys_but_keeps_original_registration() {
        use crate::shell::Shell;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        let win = Shell::create(true).unwrap().unwrap();
        let other = Shell::create(true).unwrap().unwrap();
        let key = |vk| Shortcut {
            modifiers: MOD_CONTROL | MOD_ALT | MOD_SHIFT,
            key: vk as u8,
        };
        let initial = Shortcuts {
            toggle: Some(key(VK_F9)),
            peek: None,
        };
        let (active, errors) = Hotkeys::start(win.hwnd, initial);
        assert!(errors.is_empty(), "{errors:?}");
        let blocker = Shortcuts {
            toggle: Some(key(VK_F11)),
            peek: None,
        };
        let (held, errors) = Hotkeys::start(other.hwnd, blocker);
        assert!(errors.is_empty(), "{errors:?}");
        let edit = Shortcuts {
            toggle: Some(key(VK_F10)),
            peek: blocker.toggle,
        };
        assert!(active.prepare(win.hwnd, edit).is_err());
        assert_eq!(active.live(), initial);
        // Another window can claim the provisional key but not the original.
        let (partial, errors) = Hotkeys::start(
            other.hwnd,
            Shortcuts {
                toggle: initial.toggle,
                peek: edit.toggle,
            },
        );
        assert_eq!(errors.len(), 1);
        assert_eq!(
            partial.live(),
            Shortcuts {
                toggle: None,
                peek: edit.toggle
            }
        );
        drop(partial);
        drop(held);
        let new = active.prepare(win.hwnd, edit).unwrap();
        drop(active);
        let (_, errors) = Hotkeys::start(other.hwnd, initial);
        assert!(errors.is_empty());
        let swapped = new
            .prepare(
                win.hwnd,
                Shortcuts {
                    toggle: edit.peek,
                    peek: edit.toggle,
                },
            )
            .unwrap();
        drop(new);
        assert_eq!(swapped.live().toggle, edit.peek);
        let (_, errors) = Hotkeys::start(other.hwnd, edit);
        assert_eq!(errors.len(), 2);
        drop(swapped);
        let (_, errors) = Hotkeys::start(other.hwnd, edit);
        assert!(errors.is_empty());
    }

    #[test]
    fn replacement_swap_disable_and_stale_events() {
        let window = null_mut();
        let defaults = Shortcuts::default();
        let old = defaults.toggle.unwrap();
        let both = Shortcuts {
            peek: Some(Shortcut { key: b'P', ..old }),
            ..defaults
        };
        let (keys, errors) = Hotkeys::start(window, both);
        assert!(errors.is_empty());
        let data = ((old.key as isize) << 16) | old.modifiers as isize;
        let id = FIRST_ID as usize;
        assert_eq!(keys.command(id, data), Some(Command::Toggle));
        assert_eq!(keys.command(id, data + (1 << 16)), None);
        let swapped = keys
            .prepare(
                window,
                Shortcuts {
                    toggle: both.peek,
                    peek: both.toggle,
                },
            )
            .unwrap();
        assert_eq!(swapped.command(id, data), Some(Command::Peek));
        assert_eq!(keys.live(), both);
        assert!(
            keys.prepare(
                window,
                Shortcuts {
                    peek: both.toggle,
                    ..both
                }
            )
            .is_err()
        );
        let off = keys
            .prepare(
                window,
                Shortcuts {
                    toggle: None,
                    peek: None,
                },
            )
            .unwrap();
        assert_eq!(off.command(id, data), None);
        assert!(
            keys.prepare(
                window,
                Shortcuts {
                    toggle: Some(Shortcut {
                        modifiers: 0,
                        ..old
                    }),
                    ..both
                }
            )
            .is_err()
        );
        assert_eq!(keys.live(), both);
    }
}
