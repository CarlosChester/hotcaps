//! Decides what each key press becomes. No Windows calls, so it can be tested on its own.

use crate::keys::{Action, COUNT, Key, Mods, key};
use crate::profile::{Bindings, Profile};

/// A function key held for longer than this no longer counts as a tap.
const TAP_MS: u32 = 300;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Output {
    pub key: Key,
    pub down: bool,
}

/// What a physical key is doing right now. It is fixed when the key goes down, so letting go of
/// the function key first can't leave another key stuck.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    No,
    /// Windows got the press as it was.
    Untouched,
    Swallowed,
    Sending(Key),
    Shortcut(Mods, Key),
    Function(u8),
}

type Table = [Option<Action>; COUNT];
fn table(bindings: &Bindings) -> Table {
    let mut table = [None; COUNT];
    for (key, action) in bindings {
        table[key.index()] = Some(*action);
    }
    table
}

struct Function {
    hold: Key,
    tap: Option<Action>,
    keys: Table,
    since: u32,
    used: bool,
}

pub struct Mapper {
    base: Table,
    functions: Vec<Function>,
    held: [Held; COUNT],
    /// Function keys that are down, oldest first.
    active: Vec<u8>,
}

impl Mapper {
    /// Changes nothing. Used while Layerkey is off.
    pub fn off() -> Self {
        Mapper { base: [None; COUNT], functions: Vec::new(), held: [Held::No; COUNT], active: Vec::new() }
    }

    pub fn new(profile: &Profile) -> Self {
        Mapper {
            base: table(&profile.keys),
            functions: profile
                .function_keys
                .iter()
                .map(|f| Function { hold: f.hold, tap: f.tap, keys: table(&f.keys), since: 0, used: false })
                .collect(),
            ..Mapper::off()
        }
    }

    pub fn is_function(&self, key: Key) -> bool {
        self.functions.iter().any(|f| f.hold == key)
    }

    /// Whether a new press of this key would be replaced.
    pub fn captures(&self, key: Key) -> bool {
        self.is_function(key) || self.resolve(key).is_some()
    }

    fn resolve(&self, key: Key) -> Option<Action> {
        self.active.iter().rev().find_map(|&i| self.functions[i as usize].keys[key.index()]).or(self.base[key.index()])
    }

    /// Handles a key event. Adds what to send to `out`, and returns true if Windows must not see
    /// the original key.
    pub fn event(&mut self, key: Key, down: bool, now: u32, out: &mut Vec<Output>) -> bool {
        match (down, self.held[key.index()]) {
            (true, Held::No) => self.press(key, now, out),
            (true, Held::Sending(k)) => out.push(Output { key: k, down: true }),
            // Holding Ctrl+Z may repeat. Holding Alt+F4 must not close every window.
            (true, Held::Shortcut(mods, k)) if !mods.has(Mods::ALT.with(Mods::WIN)) => self.shortcut(mods, k, out),
            (true, _) => {}
            (false, held) => {
                self.held[key.index()] = Held::No;
                match held {
                    Held::No | Held::Untouched => return false,
                    Held::Sending(k) => out.push(Output { key: k, down: false }),
                    Held::Function(i) => self.release_function(i, now, out),
                    Held::Swallowed | Held::Shortcut(..) => {}
                }
                return true;
            }
        }
        self.held[key.index()] != Held::Untouched
    }

    fn press(&mut self, key: Key, now: u32, out: &mut Vec<Output>) {
        for &i in &self.active {
            self.functions[i as usize].used = true;
        }
        let held = if let Some(i) = self.functions.iter().position(|f| f.hold == key) {
            self.functions[i].since = now;
            self.functions[i].used = false;
            self.active.push(i as u8);
            Held::Function(i as u8)
        } else {
            match self.resolve(key) {
                None => Held::Untouched,
                Some(Action::Off) => Held::Swallowed,
                Some(Action::Send(Mods::NONE, k)) => {
                    out.push(Output { key: k, down: true });
                    Held::Sending(k)
                }
                Some(Action::Send(mods, k)) => {
                    self.shortcut(mods, k, out);
                    Held::Shortcut(mods, k)
                }
            }
        };
        self.held[key.index()] = held;
    }

    fn release_function(&mut self, i: u8, now: u32, out: &mut Vec<Output>) {
        self.active.retain(|&a| a != i);
        let f = &self.functions[i as usize];
        if let Some(Action::Send(mods, k)) = f.tap
            && !f.used
            && now.wrapping_sub(f.since) < TAP_MS
        {
            self.shortcut(mods, k, out);
        }
    }

    /// Sends a whole shortcut at once, leaving alone the modifiers the user already holds.
    fn shortcut(&self, mods: Mods, k: Key, out: &mut Vec<Output>) {
        let first = out.len();
        let mods = mods.without(self.modifiers());
        for (m, _, id) in Mods::ALL {
            if mods.has(m) {
                out.push(Output { key: key(id), down: true });
            }
        }
        let pressed = out.len();
        out.push(Output { key: k, down: true });
        out.push(Output { key: k, down: false });
        for i in (first..pressed).rev() {
            out.push(Output { down: false, ..out[i] });
        }
    }

    /// The modifiers Windows currently sees as held.
    fn modifiers(&self) -> Mods {
        let mut mods = Mods::NONE;
        for k in Key::all() {
            let seen = match self.held[k.index()] {
                Held::Untouched => k.modifier(),
                Held::Sending(sent) => sent.modifier(),
                _ => None,
            };
            mods = mods.with(seen.unwrap_or_default());
        }
        mods
    }

    /// Lets go of everything, for when Windows stops telling us about keys (lock screen, sleep).
    pub fn release_all(&mut self, out: &mut Vec<Output>) {
        for held in &mut self.held {
            if let Held::Sending(k) = *held {
                out.push(Output { key: k, down: false });
            }
            *held = Held::No;
        }
        self.active.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rig {
        mapper: Mapper,
        now: u32,
    }
    impl Rig {
        fn new(json: &str) -> Self {
            let text = format!(r#"{{"keyboard":{{"size":"60%","shape":"ANSI"}},{json}}}"#);
            Rig { mapper: Mapper::new(&Profile::from_json(&text).unwrap()), now: 0 }
        }
        /// "+W" presses W and "-W" releases it. Returns what Windows sees.
        fn run(&mut self, events: &str) -> String {
            let mut seen = Vec::new();
            for e in events.split_whitespace() {
                self.now = self.now.wrapping_add(10);
                let (down, k) = (e.starts_with('+'), key(&e[1..]));
                let mut out = Vec::new();
                if !self.mapper.event(k, down, self.now, &mut out) {
                    out.push(Output { key: k, down });
                }
                seen.extend(out.iter().map(|o| format!("{}{}", if o.down { '+' } else { '-' }, o.key)));
            }
            seen.join(" ")
        }
    }
    const CAPS: &str = r#""function_keys":[{"hold":"CapsLock","keys":{"W":"Up","4":"Alt+F4","Z":"Ctrl+Z","G":"Off"}}]"#;

    #[test]
    fn caps_and_w_is_up() {
        let mut r = Rig::new(CAPS);
        assert_eq!(r.run("+CapsLock +W -W -CapsLock"), "+Up -Up");
        assert_eq!(r.run("+W -W"), "+W -W");
    }

    #[test]
    fn caps_and_4_is_alt_f4_once() {
        let mut r = Rig::new(CAPS);
        assert_eq!(r.run("+CapsLock +4 +4 +4 -4 -CapsLock"), "+LeftAlt +F4 -F4 -LeftAlt");
    }

    #[test]
    fn safe_shortcuts_and_plain_keys_repeat() {
        let mut r = Rig::new(CAPS);
        assert_eq!(r.run("+CapsLock +W +W -W"), "+Up +Up -Up");
        let once = "+LeftCtrl +Z -Z -LeftCtrl";
        assert_eq!(r.run("+Z +Z -Z -CapsLock"), format!("{once} {once}"));
    }

    #[test]
    fn letting_go_of_caps_first_leaves_nothing_stuck() {
        let mut r = Rig::new(CAPS);
        assert_eq!(r.run("+CapsLock +W -CapsLock +W -W +W -W"), "+Up +Up -Up +W -W");
        assert_eq!(r.run("+W +CapsLock -W -CapsLock"), "+W -W");
    }

    #[test]
    fn modifiers_the_user_holds_are_kept() {
        let mut r = Rig::new(CAPS);
        assert_eq!(r.run("+LeftShift +CapsLock +W -W -CapsLock -LeftShift"), "+LeftShift +Up -Up -LeftShift");
        assert_eq!(r.run("+RightAlt +CapsLock +4 -4 -RightAlt -CapsLock"), "+RightAlt +F4 -F4 -RightAlt");
    }

    #[test]
    fn unassigned_keys_work_normally_and_off_does_nothing() {
        let mut r = Rig::new(CAPS);
        assert_eq!(r.run("+CapsLock +H -H +G -G -CapsLock"), "+H -H");
    }

    #[test]
    fn several_function_keys_work_together() {
        let mut r = Rig::new(
            r#""keys":{"X":"Y"},"function_keys":[
                {"hold":"CapsLock","keys":{"W":"Up","X":"F1"}},{"hold":"RightAlt","keys":{"W":"Home"}}]"#,
        );
        assert_eq!(r.run("+X -X +CapsLock +X -X +RightAlt +W -W +X -X"), "+Y -Y +F1 -F1 +Home -Home +F1 -F1");
        assert_eq!(r.run("-RightAlt +W -W -CapsLock +X -X"), "+Up -Up +Y -Y");
    }

    #[test]
    fn a_tap_only_counts_when_short_and_alone() {
        let mut r = Rig::new(r#""function_keys":[{"hold":"Space","tap":"Space","keys":{"W":"Up"}}]"#);
        assert_eq!(r.run("+Space -Space"), "+Space -Space");
        assert_eq!(r.run("+Space +W -W -Space"), "+Up -Up");
        assert_eq!(r.run("+Space"), "");
        r.now += 1000;
        assert_eq!(r.run("-Space"), "");
    }

    #[test]
    fn release_all_lets_go_of_sent_keys() {
        let mut r = Rig::new(CAPS);
        r.run("+CapsLock +W");
        let mut out = Vec::new();
        r.mapper.release_all(&mut out);
        assert_eq!(out, [Output { key: key("Up"), down: false }]);
        assert_eq!(r.run("+W -W"), "+W -W");
    }
}
