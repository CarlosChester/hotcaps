//! A profile: one keyboard and everything its keys do. Stored as a small JSON file.

use crate::keyboard::{Keyboard, Shape, Size};
use crate::keys::{Action, Key, key};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Bindings = BTreeMap<Key, Action>;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub keyboard: Keyboard,
    /// Changes that always apply.
    #[serde(default)]
    pub keys: Bindings,
    #[serde(default)]
    pub function_keys: Vec<FunctionKey>,
}

/// A key that changes what other keys do while it is held.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionKey {
    pub hold: Key,
    /// What a quick press on its own does. Nothing if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tap: Option<Action>,
    #[serde(default)]
    pub keys: Bindings,
}

impl FunctionKey {
    /// Keys people type with keep working when tapped. Caps Lock and modifiers do nothing alone.
    pub fn new(hold: Key) -> Self {
        let silent = hold.modifier().is_some() || hold == key("CapsLock");
        let tap = (!silent).then_some(Action::Send(Default::default(), hold));
        FunctionKey { hold, tap, keys: Bindings::new() }
    }
}

/// Reads changes written as "Esc=Backquote 4=Alt+F4". For text in the source, which the tests cover.
fn pairs(text: &'static str) -> impl Iterator<Item = (Key, Action)> {
    text.split_whitespace().map(|pair| {
        let (from, to) = pair.split_once('=').unwrap();
        (key(from), to.parse().unwrap())
    })
}

impl Profile {
    pub fn empty(keyboard: Keyboard) -> Self {
        Profile { keyboard, keys: Bindings::new(), function_keys: Vec::new() }
    }

    /// Mouse keys for the right hand. They are free in the starter profile, whose arrows are on the left.
    pub fn mouse_keys() -> impl Iterator<Item = (Key, Action)> {
        pairs(
            "I=MouseUp J=MouseLeft K=MouseDown L=MouseRight U=LeftClick O=RightClick Y=ScrollUp H=ScrollDown \
             N=MouseSlow",
        )
    }

    /// The profile people start with: a 60% keyboard with the missing keys and the mouse under Caps Lock.
    pub fn starter() -> Self {
        let mut caps = FunctionKey::new(key("CapsLock"));
        let missing = "Esc=Backquote 1=F1 2=F2 3=F3 4=Alt+F4 5=F5 6=F6 7=F7 8=F8 9=F9 0=F10 Minus=F11 \
                       Equal=F12 Backspace=Delete W=Up A=Left S=Down D=Right Q=Home E=End R=PageUp \
                       F=PageDown P=PrintScreen LeftBracket=VolumeDown RightBracket=VolumeUp \
                       Backslash=Mute Space=PlayPause";
        caps.keys.extend(pairs(missing).chain(Profile::mouse_keys()));
        let mut profile = Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi });
        profile.function_keys.push(caps);
        profile
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let profile: Profile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for (i, f) in profile.function_keys.iter().enumerate() {
            if profile.function_keys[..i].iter().any(|other| other.hold == f.hold) {
                return Err(format!("{} is listed as a function key twice", f.hold));
            }
        }
        Ok(profile)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap() + "\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_round_trip() {
        let p = Profile::starter();
        assert_eq!(Profile::from_json(&p.to_json()), Ok(p.clone()));
        assert!(p.to_json().contains(r#""4": "Alt+F4""#));
        // No two of its changes are for the same key.
        assert_eq!(p.function_keys[0].keys.len(), 27 + Profile::mouse_keys().count());
    }

    #[test]
    fn broken_profiles_are_rejected() {
        let twice = r#"{"keyboard":{"size":"60%","shape":"ANSI"},"function_keys":[{"hold":"A"},{"hold":"A"}]}"#;
        assert!(Profile::from_json(twice).unwrap_err().contains("twice"));
        assert!(Profile::from_json(r#"{"keyboard":{"size":"60%","shape":"ANSI"},"keys":{"A":"Nope"}}"#).is_err());
        assert!(Profile::from_json("").is_err());
    }

    #[test]
    fn random_bytes_never_panic() {
        let mut rng = crate::Rng::new(0x5A5A_1234);
        for _ in 0..1000 {
            let n = rng.below(200);
            let mut text = vec![0u8; n];
            for b in &mut text {
                *b = rng.below(256) as u8;
            }
            // Must not panic; errors are fine.
            let _ = Profile::from_json(&String::from_utf8_lossy(&text));
        }
    }

    #[test]
    fn edited_valid_profiles_never_panic_and_round_trip() {
        let mut rng = crate::Rng::new(0xC0FF_EE01);
        let base = Profile::starter();
        let valid = base.to_json();
        for _ in 0..1000 {
            let mut bytes = valid.as_bytes().to_vec();
            let edits = rng.below(8);
            for _ in 0..edits {
                if bytes.is_empty() {
                    break;
                }
                let i = rng.below(bytes.len());
                match rng.below(3) {
                    0 => bytes[i] = rng.below(256) as u8, // change a byte
                    1 => {
                        bytes.remove(i); // remove a byte
                    }
                    _ => {
                        bytes.insert(i, rng.below(256) as u8); // repeat a byte
                    }
                }
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if let Ok(p) = Profile::from_json(&text) {
                // Whatever it accepts must survive a round trip unchanged.
                let round = Profile::from_json(&p.to_json());
                assert_eq!(round, Ok(p), "{text}");
            }
        }
    }
}
