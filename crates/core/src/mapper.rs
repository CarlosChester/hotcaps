//! Decides what each key press becomes. No Windows calls, so it can be tested on its own.

use crate::keys::{Action, COUNT, Key, Mods, key};
use crate::mouse::{Mouse, Pointer};
use crate::profile::{Bindings, Profile};

/// A function key held for longer than this no longer counts as a tap.
const TAP_MS: u32 = 300;

/// The key at slot `i` of the held table, without adding a constructor to [`Key`].
fn key_id(i: usize) -> Key {
    Key::all().nth(i).unwrap()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Output {
    Key { key: Key, down: bool },
    Mouse { mouse: Mouse, down: bool },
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
    Mouse(Mouse),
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
    /// Where the mouse keys take the cursor. It needs a clock, so the engine runs it.
    pub pointer: Pointer,
}

impl Mapper {
    /// Changes nothing. Used while HotCaps is off.
    pub fn off() -> Self {
        Mapper {
            base: [None; COUNT],
            functions: Vec::new(),
            held: [Held::No; COUNT],
            active: Vec::new(),
            pointer: Pointer::default(),
        }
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
            (true, Held::Sending(k)) => out.push(Output::Key { key: k, down: true }),
            // Holding Ctrl+Z may repeat. Holding Alt+F4 must not close every window.
            (true, Held::Shortcut(mods, k)) if !mods.has(Mods::ALT.with(Mods::WIN)) => self.shortcut(mods, k, out),
            (true, _) => {}
            (false, held) => {
                self.held[key.index()] = Held::No;
                match held {
                    Held::No | Held::Untouched => return false,
                    Held::Sending(k) => out.push(Output::Key { key: k, down: false }),
                    Held::Mouse(mouse) => out.push(Output::Mouse { mouse, down: false }),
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
                Some(Action::Mouse(mouse)) => {
                    out.push(Output::Mouse { mouse, down: true });
                    Held::Mouse(mouse)
                }
                Some(Action::Send(Mods::NONE, k)) => {
                    out.push(Output::Key { key: k, down: true });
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
        if f.used || now.wrapping_sub(f.since) >= TAP_MS {
            return;
        }
        match f.tap {
            Some(Action::Send(mods, k)) => self.shortcut(mods, k, out),
            Some(Action::Mouse(mouse)) => out.extend([true, false].map(|down| Output::Mouse { mouse, down })),
            Some(Action::Off) | None => {}
        }
    }

    /// Sends a whole shortcut at once, leaving alone the modifiers the user already holds.
    fn shortcut(&self, mods: Mods, k: Key, out: &mut Vec<Output>) {
        let mods = mods.without(self.modifiers());
        for (m, _, id) in Mods::ALL {
            if mods.has(m) {
                out.push(Output::Key { key: key(id), down: true });
            }
        }
        out.push(Output::Key { key: k, down: true });
        out.push(Output::Key { key: k, down: false });
        for (m, _, id) in Mods::ALL.into_iter().rev() {
            if mods.has(m) {
                out.push(Output::Key { key: key(id), down: false });
            }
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
    /// Sends a release for every key and mouse button Windows saw as down, both the ones we sent
    /// and the ones that passed through untouched, then marks nothing as held. A release that
    /// never comes back (Win+L swallowing the Win release) can't then leave Windows or us stuck.
    pub fn release_all(&mut self, out: &mut Vec<Output>) {
        for (i, held) in self.held.iter_mut().enumerate() {
            match *held {
                Held::Sending(k) => out.push(Output::Key { key: k, down: false }),
                Held::Untouched => out.push(Output::Key { key: key_id(i), down: false }),
                Held::Mouse(mouse) => out.push(Output::Mouse { mouse, down: false }),
                _ => {}
            }
            *held = Held::No;
        }
        self.active.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    use crate::keyboard::{Keyboard, Shape, Size};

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
                    out.push(Output::Key { key: k, down });
                }
                seen.extend(out.iter().map(|o| match o {
                    Output::Key { key, down } => format!("{}{key}", if *down { '+' } else { '-' }),
                    Output::Mouse { mouse, down } => format!("{}{}", if *down { '+' } else { '-' }, mouse.id()),
                }));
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
        assert_eq!(out, [Output::Key { key: key("Up"), down: false }]);
        assert_eq!(r.run("+W -W"), "+W -W");
    }

    /// Win+L: Windows locks the screen and the release of Win never reaches us. A key set to
    /// Win+E must still send Win, then work normally, not just E.
    #[test]
    fn release_all_lets_go_of_keys_that_passed_through() {
        let mut r = Rig::new(r#""keys":{"E":"Win+E"}"#);
        // LeftWin passes through untouched.
        assert_eq!(r.run("+LeftWin"), "+LeftWin");
        let mut out = Vec::new();
        r.mapper.release_all(&mut out);
        assert_eq!(out, [Output::Key { key: key("LeftWin"), down: false }]);
        // Win is free again: Win+E sends Win down, E down, E up, Win up.
        assert_eq!(r.run("+E"), "+LeftWin +E -E -LeftWin");
    }

    /// A held key turned into something else, then released after a release_all: nothing stuck.
    #[test]
    fn release_all_then_a_new_function_key_sends_nothing_stuck() {
        let mut r = Rig::new(r#""keys":{"W":"Up"},"function_keys":[{"hold":"CapsLock","keys":{"W":"Down"}}]"#);
        r.run("+W"); // W is held, sending Up down. W is Held::Sending(Up).
        // Also press LeftShift so it becomes Untouched (passes through, not in held table).
        r.run("+LeftShift");
        let mut out = Vec::new();
        r.mapper.release_all(&mut out);
        // release_all must send Ups for Sending keys and Untouched keys. LeftShift was Untouched,
        // so old code misses its Up. Assert both ups are present.
        assert!(out.contains(&Output::Key { key: key("Up"), down: false }), "release_all did not send Up up");
        assert!(
            out.contains(&Output::Key { key: key("LeftShift"), down: false }),
            "release_all did not send LeftShift up"
        );
        // CapsLock turns the held W into Down; repeating W and releasing it leaves nothing.
        assert_eq!(r.run("+CapsLock +W +W -W -CapsLock"), "+Down +Down -Down");
        // W is untouched again and sends Up on its own.
        assert_eq!(r.run("+W -W"), "+Up -Up");
        assert_eq!(r.mapper.modifiers(), Mods::NONE);
    }

    #[test]
    fn mouse_keys_are_held_and_never_repeat() {
        let mut r = Rig::new(
            r#""function_keys":[{"hold":"CapsLock","tap":"RightClick","keys":{"U":"LeftClick","L":"MouseRight"}}]"#,
        );
        assert_eq!(r.run("+CapsLock +U +U +L +L -L -U"), "+LeftClick +MouseRight -MouseRight -LeftClick");
        // Letting go of Caps Lock first keeps the drag until its own key is up.
        assert_eq!(r.run("+U -CapsLock +U -U +U -U"), "+LeftClick -LeftClick +U -U");
        assert_eq!(r.run("+CapsLock -CapsLock"), "+RightClick -RightClick");
        assert_eq!(
            r.run("+LeftShift +CapsLock +U -U -CapsLock -LeftShift"),
            "+LeftShift +LeftClick -LeftClick -LeftShift"
        );
        r.run("+CapsLock +U +L");
        let mut out = Vec::new();
        r.mapper.release_all(&mut out);
        for mouse in [Mouse::LeftClick, Mouse::Right] {
            assert!(out.contains(&Output::Mouse { mouse, down: false }), "{mouse:?} is stuck");
        }
    }

    /// Keys Windows believes are held: everything the mapper sends plus the original keys it
    /// lets through. A key is in the set while it has a pending press and no release.
    struct Windows {
        down: [bool; COUNT],
        mouse: [bool; Mouse::ALL.len()],
    }
    impl Windows {
        fn new() -> Self {
            Windows { down: [false; COUNT], mouse: [false; Mouse::ALL.len()] }
        }
        fn apply(&mut self, key: Key, is_down: bool) {
            self.down[key.index()] = is_down;
        }
        fn send(&mut self, sent: Vec<Output>) {
            for output in sent {
                match output {
                    Output::Key { key, down } => self.apply(key, down),
                    Output::Mouse { mouse, down } => self.mouse[mouse as usize] = down,
                }
            }
        }
        fn held(&self) -> Vec<&'static str> {
            let keys = Key::all().filter(|k| self.down[k.index()]).map(|k| k.info().id);
            keys.chain(Mouse::ALL.into_iter().filter(|(m, _)| self.mouse[*m as usize]).map(|(_, id)| id)).collect()
        }
    }

    /// A random action: Off sometimes, otherwise random modifiers and a key.
    fn random_action(rng: &mut Rng, keys: &[Key]) -> Action {
        if rng.below(8) == 0 {
            return Action::Off;
        }
        if rng.below(5) == 0 {
            return Action::Mouse(rng.pick(&Mouse::ALL).0);
        }
        let mut mods = Mods::NONE;
        for (m, ..) in Mods::ALL {
            if rng.below(2) == 0 {
                mods = mods.with(m);
            }
        }
        Action::Send(mods, *rng.pick(keys))
    }

    /// The pool every random case uses. Small and fixed, so function keys meet changed keys
    /// and modifiers meet shortcuts. Always includes two modifiers.
    fn pool() -> Vec<Key> {
        vec![
            key("LeftShift"),
            key("LeftWin"),
            key("LeftAlt"),
            key("CapsLock"),
            key("Space"),
            key("W"),
            key("E"),
            key("F4"),
            key("Q"),
            key("Z"),
        ]
    }

    /// A random profile: 0 to 4 function keys, 0 to 6 changes in each and in the base keys.
    fn random_profile(rng: &mut Rng, keys: &[Key]) -> Profile {
        use crate::profile::FunctionKey;
        let mut profile = Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi });
        for _ in 0..rng.below(5) {
            // Function keys must be distinct.
            let hold = loop {
                let k = *rng.pick(keys);
                if !profile.function_keys.iter().any(|f| f.hold == k) {
                    break k;
                }
            };
            let tap = (rng.below(2) == 0).then(|| random_action(rng, keys));
            let mut bindings = Bindings::new();
            for _ in 0..rng.below(7) {
                bindings.insert(*rng.pick(keys), random_action(rng, keys));
            }
            profile.function_keys.push(FunctionKey { hold, tap, keys: bindings });
        }
        for _ in 0..rng.below(7) {
            profile.keys.insert(*rng.pick(keys), random_action(rng, keys));
        }
        profile
    }

    /// One random case: a random profile and about 60 events. About one event in four repeats a
    /// key that is already down. Returns the keys still held by Windows after every physical
    /// key is released, the modifiers the mapper still believes, and how many times a function
    /// key was active while a changed key was pressed.
    fn random_case(rng: &mut Rng, keys: &[Key], release_all: bool) -> (Vec<&'static str>, Mods, u64) {
        let profile = random_profile(rng, keys);
        let mut mapper = Mapper::new(&profile);
        let mut windows = Windows::new();
        // Physical keys currently down, so events can press, repeat, or release them.
        let mut physical: Vec<Key> = Vec::new();
        let mut now: u32 = 0;
        let mut meets = 0u64;
        for _ in 0..60 {
            now = now.wrapping_add(rng.below(400) as u32);
            // About one event in four repeats a key that is already down.
            let k = if !physical.is_empty() && rng.below(4) == 0 { *rng.pick(&physical) } else { *rng.pick(keys) };
            let down = physical.is_empty() || rng.below(3) != 0;
            if down && !physical.contains(&k) && !mapper.active.is_empty() && mapper.resolve(k).is_some() {
                meets += 1;
            }
            let mut out = Vec::new();
            if !mapper.event(k, down, now, &mut out) {
                windows.apply(k, down);
            }
            windows.send(out);
            if down && !physical.contains(&k) {
                physical.push(k);
            } else if !down {
                physical.retain(|p| *p != k);
            }
            if release_all && rng.below(20) == 0 {
                let mut out = Vec::new();
                mapper.release_all(&mut out);
                windows.send(out);
            }
        }
        // Let go of every physical key.
        for k in physical {
            now = now.wrapping_add(rng.below(100) as u32);
            let mut out = Vec::new();
            if !mapper.event(k, false, now, &mut out) {
                windows.apply(k, false);
            }
            windows.send(out);
        }
        (windows.held(), mapper.modifiers(), meets)
    }

    #[test]
    fn random_key_streams_never_leave_a_key_stuck() {
        let seed: u64 = 0x0123_4567_89AB_CDEF;
        let keys = pool();
        let mut rng = Rng::new(seed);
        let mut meets = 0u64;
        for case in 0..2000 {
            let (held, mods, m) = random_case(&mut rng, &keys, false);
            assert!(held.is_empty(), "seed {seed}, case {case}: stuck keys {held:?}");
            assert_eq!(mods, Mods::NONE, "seed {seed}, case {case}: modifiers still held {mods:?}");
            meets += m;
        }
        // The cases must reach the interesting state, not just coast.
        assert!(meets > 2000, "only {meets} presses of a changed key under a function key");
    }

    #[test]
    fn random_release_all_never_leaves_a_key_stuck() {
        let seed: u64 = 0x1111_2222_3333_4444;
        let keys = pool();
        let mut rng = Rng::new(seed);
        let mut meets = 0u64;
        for case in 0..2000 {
            let (held, mods, m) = random_case(&mut rng, &keys, true);
            assert!(held.is_empty(), "seed {seed}, case {case}: stuck keys {held:?}");
            assert_eq!(mods, Mods::NONE, "seed {seed}, case {case}: modifiers still held {mods:?}");
            meets += m;
        }
        assert!(meets > 2000, "only {meets} presses of a changed key under a function key");
    }
}
