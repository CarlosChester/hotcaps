//! Pictures of keyboards: which keys each size has, and where. Units are key widths.

use crate::keys::{Key, key};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Size {
    #[serde(rename = "100%")]
    Full,
    #[serde(rename = "80%")]
    Tenkeyless,
    #[serde(rename = "75%")]
    P75,
    #[serde(rename = "70%")]
    P70,
    #[serde(rename = "65%")]
    P65,
    #[serde(rename = "60%")]
    P60,
}
impl Size {
    pub const ALL: [Size; 6] = [Size::Full, Size::Tenkeyless, Size::P75, Size::P70, Size::P65, Size::P60];
    pub fn label(self) -> &'static str {
        match self {
            Size::Full => "Full size (100%)",
            Size::Tenkeyless => "Tenkeyless (80%)",
            Size::P75 => "75%",
            Size::P70 => "70%",
            Size::P65 => "65%",
            Size::P60 => "60%",
        }
    }
}

/// The physical standard: it decides the Enter key and the keys next to Shift.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Shape {
    #[serde(rename = "ANSI")]
    Ansi,
    #[serde(rename = "ISO")]
    Iso,
    #[serde(rename = "ABNT2")]
    Abnt2,
}
impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Ansi, Shape::Iso, Shape::Abnt2];
    pub fn label(self) -> &'static str {
        match self {
            Shape::Ansi => "ANSI (US)",
            Shape::Iso => "ISO (Europe)",
            Shape::Abnt2 => "ABNT2 (Brazil)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Keyboard {
    pub size: Size,
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug)]
pub struct Cap {
    /// `None` is the keyboard's own Fn key, which Windows never sees.
    pub key: Option<Key>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Cap {
    /// The tall ISO Enter is wider at the top. Its extra corner, as (x, y, w, h).
    pub fn corner(&self) -> Option<(f32, f32, f32, f32)> {
        (self.key == Some(key("Enter")) && self.h > 1.0).then_some((self.x - 0.25, self.y, 0.5, 1.0))
    }
}

struct Caps(Vec<Cap>);
impl Caps {
    /// Adds keys from left to right. "Name:1.5" sets a width; the default is 1.
    fn row(&mut self, mut x: f32, y: f32, keys: &str) {
        for item in keys.split_whitespace() {
            let (name, w) = item.split_once(':').map_or((item, 1.0), |(n, w)| (n, w.parse().unwrap()));
            self.0.push(Cap { key: (name != "Fn").then(|| key(name)), x, y, w, h: 1.0 });
            x += w;
        }
    }
    fn tall(&mut self, x: f32, y: f32, w: f32, name: &str) {
        self.0.push(Cap { key: Some(key(name)), x, y, w, h: 2.0 });
    }
}

impl Keyboard {
    pub fn caps(self) -> Vec<Cap> {
        let mut caps = Caps(Vec::with_capacity(108));
        let compact = matches!(self.size, Size::P65 | Size::P75);
        let y = match self.size {
            Size::Full | Size::Tenkeyless => 1.25,
            Size::P75 => 1.0,
            _ => 0.0,
        };

        // The letters block.
        let corner = if y > 0.0 { "Backquote" } else { "Esc" };
        caps.row(0.0, y, &format!("{corner} 1 2 3 4 5 6 7 8 9 0 Minus Equal Backspace:2"));
        caps.row(0.0, y + 1.0, "Tab:1.5 Q W E R T Y U I O P LeftBracket RightBracket");
        caps.row(0.0, y + 2.0, "CapsLock:1.75 A S D F G H J K L Semicolon Quote");
        if self.shape == Shape::Ansi {
            caps.row(13.5, y + 1.0, "Backslash:1.5");
            caps.row(12.75, y + 2.0, "Enter:2.25");
            caps.row(0.0, y + 3.0, "LeftShift:2.25");
        } else {
            caps.row(12.75, y + 2.0, "Backslash");
            caps.tall(13.75, y + 1.0, 1.25, "Enter");
            caps.row(0.0, y + 3.0, "LeftShift:1.25 IntlBackslash");
        }
        caps.row(2.25, y + 3.0, "Z X C V B N M Comma Period Slash");
        let mut shift_x = 12.25;
        if self.shape == Shape::Abnt2 {
            caps.row(shift_x, y + 3.0, "IntlRo");
            shift_x += 1.0;
        }
        let shift_end = if compact { 14.0 } else { 15.0 };
        caps.row(shift_x, y + 3.0, &format!("RightShift:{}", shift_end - shift_x));
        caps.row(0.0, y + 4.0, "LeftCtrl:1.25 LeftWin:1.25 LeftAlt:1.25 Space:6.25");
        caps.row(
            10.0,
            y + 4.0,
            match self.size {
                Size::P65 | Size::P75 => "RightAlt Fn RightCtrl Left Down Right",
                Size::P60 | Size::P70 => "RightAlt:1.25 Fn:1.25 Menu:1.25 RightCtrl:1.25",
                _ => "RightAlt:1.25 RightWin:1.25 Menu:1.25 RightCtrl:1.25",
            },
        );

        // Everything around it.
        match self.size {
            Size::P60 => {}
            Size::P65 => {
                for (i, name) in ["Delete", "Home", "PageUp"].into_iter().enumerate() {
                    caps.row(15.0, i as f32, name);
                }
                caps.row(14.0, 3.0, "Up PageDown");
            }
            Size::P75 => {
                caps.row(0.0, 0.0, "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 PrintScreen Insert Delete");
                for (i, name) in ["Home", "PageUp", "PageDown"].into_iter().enumerate() {
                    caps.row(15.0, y + i as f32, name);
                }
                caps.row(14.0, y + 3.0, "Up End");
            }
            Size::P70 | Size::Tenkeyless | Size::Full => {
                caps.row(15.25, y, "Insert Home PageUp");
                caps.row(15.25, y + 1.0, "Delete End PageDown");
                caps.row(16.25, y + 3.0, "Up");
                caps.row(15.25, y + 4.0, "Left Down Right");
            }
        }
        if matches!(self.size, Size::Tenkeyless | Size::Full) {
            caps.row(0.0, 0.0, "Esc");
            caps.row(2.0, 0.0, "F1 F2 F3 F4");
            caps.row(6.5, 0.0, "F5 F6 F7 F8");
            caps.row(11.0, 0.0, "F9 F10 F11 F12");
            caps.row(15.25, 0.0, "PrintScreen ScrollLock Pause");
        }
        if self.size == Size::Full {
            let x = 18.5;
            caps.row(x, y, "NumLock NumpadDivide NumpadMultiply NumpadMinus");
            caps.row(x, y + 1.0, "Numpad7 Numpad8 Numpad9");
            caps.row(x, y + 2.0, "Numpad4 Numpad5 Numpad6");
            caps.row(x, y + 3.0, "Numpad1 Numpad2 Numpad3");
            caps.row(x, y + 4.0, "Numpad0:2 NumpadDecimal");
            caps.tall(x + 3.0, y + 3.0, 1.0, "NumpadEnter");
            if self.shape == Shape::Abnt2 {
                caps.row(x + 3.0, y + 1.0, "NumpadPlus");
                caps.row(x + 3.0, y + 2.0, "NumpadComma");
            } else {
                caps.tall(x + 3.0, y + 1.0, 1.0, "NumpadPlus");
            }
        }
        caps.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_have_the_expected_number_of_keys() {
        let count = |size, shape| Keyboard { size, shape }.caps().len();
        for (size, ansi) in [
            (Size::Full, 104),
            (Size::Tenkeyless, 87),
            (Size::P75, 84),
            (Size::P70, 71),
            (Size::P65, 68),
            (Size::P60, 61),
        ] {
            assert_eq!(count(size, Shape::Ansi), ansi, "{size:?}");
            assert_eq!(count(size, Shape::Iso), ansi + 1, "{size:?}");
            let numpad_comma = usize::from(size == Size::Full);
            assert_eq!(count(size, Shape::Abnt2), ansi + 2 + numpad_comma, "{size:?}");
        }
    }

    #[test]
    fn keys_never_overlap_or_repeat() {
        for size in Size::ALL {
            for shape in Shape::ALL {
                let caps = Keyboard { size, shape }.caps();
                for (i, a) in caps.iter().enumerate() {
                    assert!(a.w > 0.5);
                    for b in &caps[i + 1..] {
                        assert!(a.key != b.key, "{size:?} {shape:?} repeats {:?}", a.key);
                        let apart = a.x + a.w <= b.x + 0.001
                            || b.x + b.w <= a.x + 0.001
                            || a.y + a.h <= b.y + 0.001
                            || b.y + b.h <= a.y + 0.001;
                        assert!(apart, "{size:?} {shape:?}: {:?} covers {:?}", a.key, b.key);
                    }
                }
            }
        }
    }
}
