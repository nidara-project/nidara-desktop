// SPDX-License-Identifier: LGPL-3.0-or-later
use std::{
    env,
    fs::File,
    os::unix::fs::FileExt,
    time::{Duration, Instant},
};
use xkbcommon::xkb::{self, compose};

const MAX_KEYMAP_BYTES: u32 = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Key {
    /// Originating wl_keyboard serial. None for repeats or synthetic keys.
    pub serial: Option<u32>,
    pub sym: u32,
    pub text: String,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}
impl Key {
    /// Whether this press is `accelerator`, in GTK's syntax (`<Control>s`, `<Control><Shift>n`,
    /// `F1`; shortcuts that do the same separated by spaces). A letter is the same with and
    /// without Shift or Caps Lock, so Shift counts only as it is written; for a sign that Shift
    /// itself makes (`<Control>question`) it does not have to be written.
    pub fn matches(&self, accelerator: &str) -> bool {
        accelerator
            .split_whitespace()
            .any(|one| self.is_one(one).unwrap_or(false))
    }
    /// The press an accelerator names (`<Control>s`, `Return`, `a`): what a script presses. None
    /// when it is not one.
    pub fn of(accelerator: &str) -> Option<Self> {
        let (ctrl, alt, shift, sym) = parse(accelerator)?;
        let text = char::from_u32(xkb::keysym_to_utf32(sym))
            .filter(|c| !c.is_control() && *c != '\0' && !ctrl && !alt)
            .map(String::from)
            .unwrap_or_default();
        Some(Self {
            serial: Some(1),
            sym: sym.raw(),
            text,
            shift,
            ctrl,
            alt,
        })
    }
    /// None when `one` is not an accelerator.
    fn is_one(&self, one: &str) -> Option<bool> {
        let (ctrl, alt, shift, wanted) = parse(one)?;
        let lower = |sym: u32| {
            let c = char::from_u32(xkb::keysym_to_utf32(sym.into()))?;
            c.is_alphabetic().then(|| c.to_lowercase().next())?
        };
        let (letter, pressed) = (lower(wanted.raw()), lower(self.sym));
        let same = self.sym == wanted.raw() || (letter.is_some() && letter == pressed);
        let sign = letter.is_none() && xkb::keysym_to_utf32(wanted) > 0x20;
        let held = self.shift == shift || (sign && self.shift);
        Some(same && self.ctrl == ctrl && self.alt == alt && held)
    }
}
/// Control, Alt, Shift and the key of an accelerator.
fn parse(one: &str) -> Option<(bool, bool, bool, xkb::Keysym)> {
    let (mut ctrl, mut alt, mut shift, mut rest) = (false, false, false, one);
    while let Some(after) = rest.strip_prefix('<') {
        let (name, tail) = after.split_once('>')?;
        match name.to_ascii_lowercase().as_str() {
            "control" | "ctrl" | "ctl" | "primary" => ctrl = true,
            "alt" | "mod1" => alt = true,
            "shift" => shift = true,
            // Super's shortcuts are the desktop's, never an app's.
            _ => return None,
        }
        rest = tail;
    }
    let wanted = xkb::keysym_from_name(rest, xkb::KEYSYM_NO_FLAGS);
    if wanted.raw() == 0 {
        return None;
    }
    Some((ctrl, alt, shift, wanted))
}
#[derive(Clone, Copy, Debug, Default)]
pub struct PointerModifiers {
    pub ctrl: bool,
    pub shift: bool,
}

pub struct Keyboard {
    pub root_enter: Option<u32>,
    pub(super) menu_focus: Option<crate::PopupId>,
    context: xkb::Context,
    pub state: Option<xkb::State>,
    compose: Option<compose::State>,
    last_bad_keymap: Option<&'static str>,
    pub rate: i32,
    pub delay: i32,
    pub repeat: Option<(u32, Key, Instant)>,
}
impl Keyboard {
    pub fn caps_lock(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|s| s.mod_name_is_active(xkb::MOD_NAME_CAPS, xkb::STATE_MODS_LOCKED))
    }
    pub fn pointer_modifiers(&self) -> PointerModifiers {
        self.state
            .as_ref()
            .map_or_else(PointerModifiers::default, |state| PointerModifiers {
                ctrl: state.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE),
                shift: state.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE),
            })
    }
    pub fn new() -> Self {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let locale = env::var("LC_ALL")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| env::var("LC_CTYPE").ok())
            .or_else(|| env::var("LANG").ok())
            .unwrap_or("C.UTF-8".into());
        let compose = compose::Table::new_from_locale(
            &context,
            std::ffi::OsStr::new(&locale),
            compose::COMPILE_NO_FLAGS,
        )
        .ok()
        .map(|t| compose::State::new(&t, compose::STATE_NO_FLAGS));
        Self {
            root_enter: None,
            menu_focus: None,
            context,
            state: None,
            compose,
            last_bad_keymap: None,
            rate: 0,
            delay: 0,
            repeat: None,
        }
    }
    pub(super) fn set_keymap(&mut self, file: File, size: u32) {
        match self.read_keymap(file, size) {
            Ok(map) => {
                self.state = Some(xkb::State::new(&map));
                self.last_bad_keymap = None;
                self.reset();
            }
            Err(reason) => {
                if self.last_bad_keymap != Some(reason) {
                    eprintln!("nk-wayland: discarded XKB keymap: {reason}");
                    self.last_bad_keymap = Some(reason);
                }
            }
        }
    }

    fn read_keymap(&self, file: File, size: u32) -> Result<xkb::Keymap, &'static str> {
        if size == 0 || size > MAX_KEYMAP_BYTES {
            return Err("invalid size");
        }
        let mut bytes = vec![0; size as usize];
        // Several clients may hold duplicates of this fd. Leave its shared offset alone.
        file.read_exact_at(&mut bytes, 0)
            .map_err(|_| "could not read map")?;
        let text = String::from_utf8(bytes).map_err(|_| "map is not UTF-8")?;
        xkb::Keymap::new_from_string(
            &self.context,
            text,
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or("map syntax was rejected")
    }

    pub(super) fn remove_device(&mut self) {
        self.root_enter = None;
        self.menu_focus = None;
        self.state = None;
        self.last_bad_keymap = None;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.repeat = None;
        if let Some(c) = &mut self.compose {
            c.reset();
        }
    }
    pub fn press(&mut self, code: u32) -> Option<Key> {
        let s = self.state.as_ref()?;
        let keycode = xkb::Keycode::new(code + 8);
        let sym = s.key_get_one_sym(keycode);
        let mut text = s.key_get_utf8(keycode);
        let ctrl = s.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
        let alt = s.mod_name_is_active(xkb::MOD_NAME_ALT, xkb::STATE_MODS_EFFECTIVE);
        if !ctrl
            && !alt
            && let Some(c) = &mut self.compose
        {
            c.feed(sym);
            match c.status() {
                compose::Status::Composing => text.clear(),
                compose::Status::Composed => {
                    text = c.utf8().unwrap_or_default();
                    c.reset();
                }
                compose::Status::Cancelled => {
                    text.clear();
                    c.reset();
                }
                _ => {}
            }
        }
        let key = Key {
            serial: None,
            sym: sym.raw(),
            text,
            ctrl,
            alt,
            shift: s.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE),
        };
        if self.rate > 0 && s.get_keymap().key_repeats(keycode) {
            self.repeat = Some((
                code,
                key.clone(),
                Instant::now() + Duration::from_millis(self.delay.max(0) as u64),
            ));
        }
        Some(key)
    }
    pub fn refresh_repeat(&mut self) {
        if let (Some((code, key, _)), Some(s)) = (&mut self.repeat, &self.state) {
            let code = xkb::Keycode::new(*code + 8);
            key.sym = s.key_get_one_sym(code).raw();
            key.text = s.key_get_utf8(code);
            key.ctrl = s.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
            key.alt = s.mod_name_is_active(xkb::MOD_NAME_ALT, xkb::STATE_MODS_EFFECTIVE);
            key.shift = s.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE);
        }
    }
    pub fn tick(&mut self) -> Option<Key> {
        let (_, key, when) = self.repeat.as_mut()?;
        let now = Instant::now();
        if now < *when {
            return None;
        }
        *when = now + Duration::from_secs_f64(1. / self.rate.max(1) as f64);
        Some(key.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, Write};

    fn keymap_file(data: &[u8]) -> File {
        let fd =
            rustix::fs::memfd_create("nk-keymap-test", rustix::fs::MemfdFlags::CLOEXEC).unwrap();
        let mut file = File::from(fd);
        file.write_all(data).unwrap();
        file
    }

    fn send_map(keyboard: &mut Keyboard, layout: &str) {
        let map = xkb::Keymap::new_from_names(
            &keyboard.context,
            "evdev",
            "pc105",
            layout,
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .unwrap();
        let mut bytes = map.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1).into_bytes();
        bytes.push(0);
        let mut file = keymap_file(&bytes);
        keyboard.set_keymap(file.try_clone().unwrap(), bytes.len() as u32);
        assert_eq!(file.stream_position().unwrap(), bytes.len() as u64);
    }

    #[test]
    fn a_press_is_an_accelerator_whatever_the_caps_lock() {
        let key = |sym: u32, ctrl, shift| Key {
            serial: None,
            sym,
            text: String::new(),
            shift,
            ctrl,
            alt: false,
        };
        assert!(key(0x73, true, false).matches("<Control>s"));
        assert!(key(0x53, true, false).matches("<Primary>s"), "Caps Lock");
        assert!(!key(0x53, true, true).matches("<Control>s"));
        assert!(key(0x53, true, true).matches("<Control><Shift>s"));
        assert!(!key(0x73, false, false).matches("<Control>s"));
        assert!(key(0x3f, true, true).matches("F1 <Control>question"));
        assert!(key(0xffbe, false, false).matches("F1 <Control>question"));
        assert!(!key(0xffbe, false, true).matches("F1"));
        assert!(!key(0x73, true, false).matches("<Super>s <Control nothing"));
    }

    #[test]
    fn rejects_bad_keymap_without_replacing_state_and_accepts_a_later_map() {
        let mut keyboard = Keyboard::new();
        keyboard.set_keymap(keymap_file(b""), MAX_KEYMAP_BYTES + 1);
        assert!(keyboard.press(21).is_none());
        assert_eq!(keyboard.last_bad_keymap, Some("invalid size"));

        keyboard.rate = 25;
        send_map(&mut keyboard, "us");
        assert_eq!(keyboard.press(21).unwrap().text, "y");
        assert!(keyboard.repeat.is_some());

        keyboard.set_keymap(keymap_file(b"x"), 2);
        assert_eq!(keyboard.last_bad_keymap, Some("could not read map"));
        assert!(keyboard.repeat.is_some());
        assert_eq!(keyboard.press(21).unwrap().text, "y");

        keyboard.set_keymap(keymap_file(&[0xff]), 1);
        assert_eq!(keyboard.last_bad_keymap, Some("map is not UTF-8"));
        assert_eq!(keyboard.press(21).unwrap().text, "y");

        send_map(&mut keyboard, "de");
        assert!(keyboard.last_bad_keymap.is_none());
        assert!(keyboard.repeat.is_none());
        assert_eq!(keyboard.press(21).unwrap().text, "z");

        keyboard.remove_device();
        assert!(keyboard.press(21).is_none());
    }
}
