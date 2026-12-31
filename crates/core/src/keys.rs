//! The table of keys HotCaps knows.
//!
//! A key that is *pressed* is recognised by its position (scan code), so a profile works the same
//! on every keyboard language. A key that is *sent* uses its virtual-key code, so "Ctrl+C" means
//! the letter C. Punctuation has no fixed code (`vk` is 0) and is sent by position.

use crate::mouse::Mouse;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Main,
    Function,
    Navigation,
    Media,
    Modifier,
    Numpad,
}

pub struct Info {
    /// Name in profile files.
    pub id: &'static str,
    /// Text on the key.
    pub label: &'static str,
    pub group: Group,
    /// Scan code. `EXTENDED` marks keys that send an E0 prefix.
    pub scan: u16,
    pub vk: u16,
}

pub const EXTENDED: u16 = 0xE000;

const fn k(id: &'static str, label: &'static str, group: Group, scan: u16, vk: u16) -> Info {
    Info { id, label, group, scan, vk }
}

use Group::*;
#[rustfmt::skip]
pub static KEYS: [Info; 129] = [
    k("Esc", "Esc", Main, 0x01, 0x1B),
    k("1", "1", Main, 0x02, 0x31), k("2", "2", Main, 0x03, 0x32), k("3", "3", Main, 0x04, 0x33),
    k("4", "4", Main, 0x05, 0x34), k("5", "5", Main, 0x06, 0x35), k("6", "6", Main, 0x07, 0x36),
    k("7", "7", Main, 0x08, 0x37), k("8", "8", Main, 0x09, 0x38), k("9", "9", Main, 0x0A, 0x39),
    k("0", "0", Main, 0x0B, 0x30),
    k("Minus", "-", Main, 0x0C, 0), k("Equal", "=", Main, 0x0D, 0),
    k("Backspace", "Backspace", Main, 0x0E, 0x08), k("Tab", "Tab", Main, 0x0F, 0x09),
    k("Q", "Q", Main, 0x10, 0x51), k("W", "W", Main, 0x11, 0x57), k("E", "E", Main, 0x12, 0x45),
    k("R", "R", Main, 0x13, 0x52), k("T", "T", Main, 0x14, 0x54), k("Y", "Y", Main, 0x15, 0x59),
    k("U", "U", Main, 0x16, 0x55), k("I", "I", Main, 0x17, 0x49), k("O", "O", Main, 0x18, 0x4F),
    k("P", "P", Main, 0x19, 0x50),
    k("LeftBracket", "[", Main, 0x1A, 0), k("RightBracket", "]", Main, 0x1B, 0),
    k("Enter", "Enter", Main, 0x1C, 0x0D),
    k("A", "A", Main, 0x1E, 0x41), k("S", "S", Main, 0x1F, 0x53), k("D", "D", Main, 0x20, 0x44),
    k("F", "F", Main, 0x21, 0x46), k("G", "G", Main, 0x22, 0x47), k("H", "H", Main, 0x23, 0x48),
    k("J", "J", Main, 0x24, 0x4A), k("K", "K", Main, 0x25, 0x4B), k("L", "L", Main, 0x26, 0x4C),
    k("Semicolon", ";", Main, 0x27, 0), k("Quote", "'", Main, 0x28, 0),
    k("Backquote", "`", Main, 0x29, 0), k("Backslash", "\\", Main, 0x2B, 0),
    k("Z", "Z", Main, 0x2C, 0x5A), k("X", "X", Main, 0x2D, 0x58), k("C", "C", Main, 0x2E, 0x43),
    k("V", "V", Main, 0x2F, 0x56), k("B", "B", Main, 0x30, 0x42), k("N", "N", Main, 0x31, 0x4E),
    k("M", "M", Main, 0x32, 0x4D),
    k("Comma", ",", Main, 0x33, 0), k("Period", ".", Main, 0x34, 0), k("Slash", "/", Main, 0x35, 0),
    k("IntlBackslash", "\\", Main, 0x56, 0), k("IntlRo", "/", Main, 0x73, 0),
    k("Space", "Space", Main, 0x39, 0x20), k("CapsLock", "Caps Lock", Main, 0x3A, 0x14),

    k("LeftShift", "Shift", Modifier, 0x2A, 0xA0), k("RightShift", "Shift", Modifier, 0x36, 0xA1),
    k("LeftCtrl", "Ctrl", Modifier, 0x1D, 0xA2), k("RightCtrl", "Ctrl", Modifier, 0xE01D, 0xA3),
    k("LeftAlt", "Alt", Modifier, 0x38, 0xA4), k("RightAlt", "Alt", Modifier, 0xE038, 0xA5),
    k("LeftWin", "Win", Modifier, 0xE05B, 0x5B), k("RightWin", "Win", Modifier, 0xE05C, 0x5C),

    k("F1", "F1", Function, 0x3B, 0x70), k("F2", "F2", Function, 0x3C, 0x71),
    k("F3", "F3", Function, 0x3D, 0x72), k("F4", "F4", Function, 0x3E, 0x73),
    k("F5", "F5", Function, 0x3F, 0x74), k("F6", "F6", Function, 0x40, 0x75),
    k("F7", "F7", Function, 0x41, 0x76), k("F8", "F8", Function, 0x42, 0x77),
    k("F9", "F9", Function, 0x43, 0x78), k("F10", "F10", Function, 0x44, 0x79),
    k("F11", "F11", Function, 0x57, 0x7A), k("F12", "F12", Function, 0x58, 0x7B),
    k("F13", "F13", Function, 0x64, 0x7C), k("F14", "F14", Function, 0x65, 0x7D),
    k("F15", "F15", Function, 0x66, 0x7E), k("F16", "F16", Function, 0x67, 0x7F),
    k("F17", "F17", Function, 0x68, 0x80), k("F18", "F18", Function, 0x69, 0x81),
    k("F19", "F19", Function, 0x6A, 0x82), k("F20", "F20", Function, 0x6B, 0x83),
    k("F21", "F21", Function, 0x6C, 0x84), k("F22", "F22", Function, 0x6D, 0x85),
    k("F23", "F23", Function, 0x6E, 0x86), k("F24", "F24", Function, 0x76, 0x87),

    k("Up", "↑", Navigation, 0xE048, 0x26), k("Left", "←", Navigation, 0xE04B, 0x25),
    k("Down", "↓", Navigation, 0xE050, 0x28), k("Right", "→", Navigation, 0xE04D, 0x27),
    k("Home", "Home", Navigation, 0xE047, 0x24), k("End", "End", Navigation, 0xE04F, 0x23),
    k("PageUp", "PgUp", Navigation, 0xE049, 0x21), k("PageDown", "PgDn", Navigation, 0xE051, 0x22),
    k("Insert", "Insert", Navigation, 0xE052, 0x2D), k("Delete", "Delete", Navigation, 0xE053, 0x2E),
    k("PrintScreen", "PrtSc", Navigation, 0xE037, 0x2C), k("ScrollLock", "ScrLk", Navigation, 0x46, 0x91),
    k("Pause", "Pause", Navigation, 0x45, 0x13), k("Menu", "Menu", Navigation, 0xE05D, 0x5D),

    k("PlayPause", "Play / Pause", Media, 0xE022, 0xB3), k("PreviousTrack", "Previous", Media, 0xE010, 0xB1),
    k("NextTrack", "Next", Media, 0xE019, 0xB0), k("MediaStop", "Stop", Media, 0xE024, 0xB2),
    k("Mute", "Mute", Media, 0xE020, 0xAD), k("VolumeDown", "Vol −", Media, 0xE02E, 0xAE),
    k("VolumeUp", "Vol +", Media, 0xE030, 0xAF), k("BrowserBack", "Web back", Media, 0xE06A, 0xA6),
    k("BrowserForward", "Web forward", Media, 0xE069, 0xA7), k("Calculator", "Calculator", Media, 0xE021, 0xB7),

    k("NumLock", "Num", Numpad, 0xE045, 0x90),
    k("Numpad0", "0", Numpad, 0x52, 0x60), k("Numpad1", "1", Numpad, 0x4F, 0x61),
    k("Numpad2", "2", Numpad, 0x50, 0x62), k("Numpad3", "3", Numpad, 0x51, 0x63),
    k("Numpad4", "4", Numpad, 0x4B, 0x64), k("Numpad5", "5", Numpad, 0x4C, 0x65),
    k("Numpad6", "6", Numpad, 0x4D, 0x66), k("Numpad7", "7", Numpad, 0x47, 0x67),
    k("Numpad8", "8", Numpad, 0x48, 0x68), k("Numpad9", "9", Numpad, 0x49, 0x69),
    k("NumpadDecimal", ".", Numpad, 0x53, 0x6E), k("NumpadComma", ",", Numpad, 0x7E, 0xC2),
    k("NumpadEnter", "Enter", Numpad, 0xE01C, 0x0D), k("NumpadPlus", "+", Numpad, 0x4E, 0x6B),
    k("NumpadMinus", "-", Numpad, 0x4A, 0x6D), k("NumpadMultiply", "*", Numpad, 0x37, 0x6A),
    k("NumpadDivide", "/", Numpad, 0xE035, 0x6F),
];
pub const COUNT: usize = KEYS.len();

const NONE: u8 = u8::MAX;
const fn slot(scan: u16) -> usize {
    (scan & 0x7F) as usize | if scan & EXTENDED != 0 { 0x80 } else { 0 }
}
static BY_SCAN: [u8; 256] = {
    let mut table = [NONE; 256];
    let mut i = 0;
    while i < COUNT {
        table[slot(KEYS[i].scan)] = i as u8;
        i += 1;
    }
    // Windows reports Right Shift with and without the extended flag.
    table[slot(EXTENDED | 0x36)] = table[slot(0x36)];
    table
};

/// One key: an index into [`KEYS`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key(u8);

impl Key {
    pub fn all() -> impl Iterator<Item = Key> {
        (0..COUNT as u8).map(Key)
    }
    pub fn index(self) -> usize {
        self.0 as usize
    }
    pub fn info(self) -> &'static Info {
        &KEYS[self.index()]
    }
    /// Finds the key for a hook event. Falls back to the virtual key for software that sends
    /// key presses without a scan code.
    pub fn from_event(scan: u32, extended: bool, vk: u32) -> Option<Key> {
        if (1..0x80).contains(&scan) {
            let found = BY_SCAN[slot(scan as u16 | if extended { EXTENDED } else { 0 })];
            if found != NONE {
                return Some(Key(found));
            }
        }
        (scan == 0 && vk != 0).then(|| Key::all().find(|k| k.info().vk as u32 == vk)).flatten()
    }
    /// The modifier this key holds down, if any.
    pub fn modifier(self) -> Option<Mods> {
        match self.info().id {
            "LeftCtrl" | "RightCtrl" => Some(Mods::CTRL),
            "LeftShift" | "RightShift" => Some(Mods::SHIFT),
            "LeftAlt" | "RightAlt" => Some(Mods::ALT),
            "LeftWin" | "RightWin" => Some(Mods::WIN),
            _ => None,
        }
    }
}

impl FromStr for Key {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        KEYS.iter().position(|k| k.id == s).map(|i| Key(i as u8)).ok_or_else(|| format!("unknown key \"{s}\""))
    }
}
/// For key names written in the source, which the tests cover.
pub fn key(id: &str) -> Key {
    id.parse().unwrap()
}
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.info().id)
    }
}
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.info().id)
    }
}

/// A set of modifiers.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Mods(u8);

impl Mods {
    pub const NONE: Mods = Mods(0);
    pub const CTRL: Mods = Mods(1);
    pub const SHIFT: Mods = Mods(2);
    pub const ALT: Mods = Mods(4);
    pub const WIN: Mods = Mods(8);
    /// Each modifier with its name and the key that is sent for it.
    pub const ALL: [(Mods, &'static str, &'static str); 4] = [
        (Mods::CTRL, "Ctrl", "LeftCtrl"),
        (Mods::SHIFT, "Shift", "LeftShift"),
        (Mods::ALT, "Alt", "LeftAlt"),
        (Mods::WIN, "Win", "LeftWin"),
    ];
    pub fn has(self, other: Mods) -> bool {
        self.0 & other.0 != 0
    }
    pub fn with(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }
    pub fn toggled(self, other: Mods) -> Mods {
        Mods(self.0 ^ other.0)
    }
    pub fn without(self, other: Mods) -> Mods {
        Mods(self.0 & !other.0)
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// What a key does instead of its normal job. Written as "Alt+F4", "Up", "LeftClick" or "Off".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Send(Mods, Key),
    Mouse(Mouse),
    Off,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Action::Off => f.write_str("Off"),
            Action::Mouse(mouse) => f.write_str(mouse.id()),
            Action::Send(mods, key) => {
                for (m, name, _) in Mods::ALL {
                    if mods.has(m) {
                        write!(f, "{name}+")?;
                    }
                }
                write!(f, "{key}")
            }
        }
    }
}
impl FromStr for Action {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        if s == "Off" {
            return Ok(Action::Off);
        }
        if let Some(mouse) = Mouse::from_id(s) {
            return Ok(Action::Mouse(mouse));
        }
        let mut mods = Mods::NONE;
        let mut parts: Vec<&str> = s.split('+').collect();
        let last = parts.pop().unwrap_or_default();
        for part in parts {
            let (m, ..) = Mods::ALL
                .into_iter()
                .find(|(_, name, _)| *name == part)
                .ok_or_else(|| format!("unknown modifier \"{part}\" in \"{s}\""))?;
            mods = mods.with(m);
        }
        Ok(Action::Send(mods, last.parse()?))
    }
}

macro_rules! as_text {
    ($t:ty) => {
        impl Serialize for $t {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                String::deserialize(d)?.parse().map_err(D::Error::custom)
            }
        }
    };
}
as_text!(Key);
as_text!(Action);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_its_own_name_and_position() {
        for a in Key::all() {
            assert_eq!(a.info().id.parse(), Ok(a));
            let (scan, extended) = (a.info().scan as u32 & 0x7F, a.info().scan & EXTENDED != 0);
            assert_eq!(Key::from_event(scan, extended, 0), Some(a), "{a} shares a scan code");
        }
    }

    #[test]
    fn events_without_a_scan_code_use_the_virtual_key() {
        assert_eq!(Key::from_event(0, false, 0xAF), Some(key("VolumeUp")));
        assert_eq!(Key::from_event(0, false, 0), None);
        assert_eq!(Key::from_event(0x36, true, 0xA1), Some(key("RightShift")));
    }

    #[test]
    fn actions_round_trip_as_text() {
        for text in ["Alt+F4", "Ctrl+Shift+Alt+Win+Equal", "Up", "Off", "MouseUp", "LeftClick", "MouseSlow"] {
            assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
        }
        for bad in ["", "Alt+", "Hyper+A", "f4", "Alt+Off", "Ctrl+LeftClick"] {
            assert!(bad.parse::<Action>().is_err(), "{bad} should be rejected");
        }
    }
}
