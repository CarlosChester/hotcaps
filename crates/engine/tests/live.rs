//! Live tests: they press real keys on this computer's keyboard, so they are ignored by
//! default. Run them with
//! `cargo test -p hotcaps --test live -- --ignored`, and don't type meanwhile.

mod common;
#[path = "../src/protect.rs"]
#[allow(dead_code)]
mod protect;
use common::{Rig, cursor, pause, put_cursor};
use hotcaps_core::mouse::{MouseSettings, Speed, Step};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

const CAPS_W: &str = r#""function_keys":[{"hold":"CapsLock","keys":{"W":"Up"}}]"#;

#[test]
#[ignore = "types on the real keyboard"]
fn caps_and_w_is_up() {
    let mut rig = Rig::start(CAPS_W);
    assert_eq!(rig.run("+CapsLock +W -W -CapsLock"), "+Up -Up");
    assert_eq!(rig.run("+W -W"), "+W -W");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn foreign_code_is_kept_out() {
    let rig = Rig::start(CAPS_W);
    for (policy, flags) in protect::PROTECTIONS {
        assert_eq!(rig.protection(policy) & flags, flags, "protection {policy} is off");
    }
}

#[test]
#[ignore = "types on the real keyboard"]
fn off_sends_nothing() {
    let mut rig = Rig::start(r#""keys":{"Q":"Off"}"#);
    assert_eq!(rig.run("+Q -Q +W -W"), "+W -W");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn holding_repeats_and_any_release_order_is_safe() {
    let mut rig = Rig::start(CAPS_W);
    assert_eq!(rig.run("+CapsLock +W +W +W -W -CapsLock"), "+Up +Up +Up -Up");
    assert!(rig.held().is_empty(), "nothing is held in between");
    assert_eq!(rig.run("+CapsLock +W -CapsLock -W"), "+Up -Up");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn a_shortcut_sends_its_modifiers_in_order() {
    let mut rig = Rig::start(r#""function_keys":[{"hold":"CapsLock","keys":{"E":"Ctrl+Shift+F13"}}]"#);
    assert_eq!(rig.run("+CapsLock +E -E -CapsLock"), "+LeftCtrl +LeftShift +F13 -F13 -LeftShift -LeftCtrl");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn the_last_function_key_wins() {
    let mut rig =
        Rig::start(r#""function_keys":[{"hold":"CapsLock","keys":{"W":"Up"}},{"hold":"F20","keys":{"W":"Down"}}]"#);
    assert_eq!(rig.run("+CapsLock +F20 +W -W -F20 +W -W -CapsLock"), "+Down -Down +Up -Up");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn a_tap_must_be_short() {
    let mut rig = Rig::start(r#""function_keys":[{"hold":"F20","tap":"F13"}]"#);
    assert_eq!(rig.run("+F20 -F20"), "+F13 -F13");
    assert_eq!(rig.run("+F20 wait -F20"), "");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn turning_it_off_restores_the_keys() {
    let mut rig = Rig::start(r#""keys":{"Q":"Off"},"function_keys":[{"hold":"CapsLock","keys":{"W":"Up"}}]"#);
    rig.set_on(false);
    assert_eq!(rig.run("+Q -Q +W -W"), "+Q -Q +W -W");
    rig.set_on(true);
    assert_eq!(rig.run("+Q -Q +W -W"), "+W -W");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn a_changed_profile_is_used_after_a_reload() {
    let mut rig = Rig::start(r#""keys":{"Q":"A"}"#);
    rig.set_profile(r#""keys":{"Q":"B"}"#);
    assert_eq!(rig.run("+Q -Q"), "+B -B");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn closing_the_engine_lets_go_of_keys() {
    let mut rig = Rig::start(CAPS_W);
    rig.run("+CapsLock +W");
    assert!(!rig.held().is_empty(), "Up should be held before the engine closes");
    rig.stop_engine();
    assert!(rig.held().is_empty(), "the engine must let go of Up when it closes");
}

/// The keys the random test presses. No Shift: pressing it five times opens Sticky Keys.
const RANDOM_KEYS: [&str; 8] = ["CapsLock", "F20", "W", "A", "S", "D", "Q", "E"];

/// A small xorshift, like the one `hotcaps_core::Rng` shares with its unit tests (which that
/// crate keeps behind `#[cfg(test)]`). Fixed seed, so a failure can be replayed.
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(6364136223846793005).wrapping_add(1) | 1)
    }
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) as u32 % n as u32) as usize
    }
}

/// The JSON of the random profile: two function keys with taps and a few changed keys, so
/// presses become arrows, F13 and F14, or nothing. `Rig::start` adds the keyboard part.
fn random_profile(rng: &mut Rng) -> String {
    let results = ["Up", "Down", "Left", "Right", "F13", "F14"];
    let mut function_keys = Vec::new();
    let mut keys = Vec::new();
    for hold in ["CapsLock", "F20"] {
        let mut bindings = Vec::new();
        for _ in 0..3 {
            bindings.push(format!(
                "\"{}\":\"{}\"",
                RANDOM_KEYS[rng.below(RANDOM_KEYS.len())],
                results[rng.below(results.len())]
            ));
        }
        function_keys.push(format!("{{\"hold\":\"{hold}\",\"tap\":\"F14\",\"keys\":{{{}}}}}", bindings.join(",")));
    }
    for _ in 0..4 {
        keys.push(format!(
            "\"{}\":\"{}\"",
            RANDOM_KEYS[rng.below(RANDOM_KEYS.len())],
            results[rng.below(results.len())]
        ));
    }
    format!(r#""function_keys":[{}],"keys":{{{}}}"#, function_keys.join(","), keys.join(","))
}

#[test]
#[ignore = "types on the real keyboard"]
fn fast_random_typing_leaves_nothing_held() {
    const SEED: u64 = 0x0123_4567_89AB_CDEF;
    let mut rng = Rng::new(SEED);
    let mut rig = Rig::start(r#""keys":{}"#);
    for case in 0..5 {
        let profile = random_profile(&mut rng);
        rig.set_profile(&profile);
        let mut script: Vec<String> = (0..500)
            .map(|_| format!("{}{}", ["+", "-"][rng.below(2)], RANDOM_KEYS[rng.below(RANDOM_KEYS.len())]))
            .collect();
        // Let go of the physical keys only. A key the engine left pressed must stay visible.
        script.extend(RANDOM_KEYS.map(|k| format!("-{k}")));
        let seen = rig.run(&script.join(" "));
        assert!(seen.contains("+F1") || seen.contains("+Up"), "case {case}: no changed key was reached");
        let held = rig.held();
        assert!(held.is_empty(), "seed {SEED}, case {case}: keys still held {held:?} with {profile}");
    }
}

/// Without a function key, so the scripts are short.
const MOUSE: &str = r#""keys":{"I":"MouseUp","J":"MouseLeft","K":"MouseDown","L":"MouseRight","U":"LeftClick",
    "O":"RightClick","M":"MiddleClick","Y":"ScrollUp","H":"ScrollDown","N":"MouseSlow"}"#;

/// Every place on the way has to be exact, or the cursor would drift.
#[test]
#[ignore = "types on the real keyboard"]
fn a_tap_moves_the_cursor_one_exact_step() {
    let mut rig = Rig::start(MOUSE);
    let (mut x, mut y) = (333, 222);
    put_cursor(x, y);
    let mut rng = Rng::new(7);
    for i in 0..200 {
        let (tap, dx, dy) = [("+I -I", 0, -1), ("+J -J", -1, 0), ("+K -K", 0, 1), ("+L -L", 1, 0)][rng.below(4)];
        // Every other step is a slow one, of a single pixel.
        let (step, script) = if i % 2 == 0 { (10, tap.to_string()) } else { (1, format!("+N {tap} -N")) };
        rig.run(&script);
        (x, y) = (x + dx * step, y + dy * step);
        assert_eq!(cursor(), (x, y), "after {i} steps and {script}");
        if !(100..700).contains(&x) || !(100..500).contains(&y) {
            (x, y) = (400 + i, 300 + i);
            put_cursor(x, y);
        }
    }
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn holding_glides_and_letting_go_stops() {
    let mut rig = Rig::start(MOUSE);
    put_cursor(50, 300);
    rig.press("+L");
    pause(1000);
    rig.press("-L");
    rig.run("");
    let (x, y) = cursor();
    println!("one second moved the cursor {} pixels", x - 50);
    // 439 is what the arithmetic says. The rest is room for a busy computer.
    assert!((390..=560).contains(&(x - 50)), "it moved {} pixels", x - 50);
    assert_eq!(y, 300, "it moved straight");
    pause(300);
    assert_eq!(cursor(), (x, y), "it stands still");
}

#[test]
#[ignore = "types on the real keyboard"]
fn the_cursor_reaches_every_edge() {
    let mut rig = Rig::start(MOUSE);
    rig.set_mouse(MouseSettings { speed: Speed::Fast, step: Step::Large });
    let (right, bottom) = unsafe { (GetSystemMetrics(SM_CXSCREEN) - 1, GetSystemMetrics(SM_CYSCREEN) - 1) };
    for (keys, edge) in [("+L +K", (right, bottom)), ("+J +I", (0, 0))] {
        rig.press(keys);
        pause(2000);
        rig.press(&keys.replace('+', "-"));
        rig.run("");
        assert_eq!(cursor(), edge);
    }
}

#[test]
#[ignore = "types on the real keyboard"]
fn clicks_and_scrolling_reach_the_program() {
    let mut rig = Rig::start(MOUSE);
    put_cursor(150, 50);
    assert_eq!(rig.run("+U -U +M -M"), "+LeftClick -LeftClick +MiddleClick -MiddleClick");
    assert_eq!(rig.run("+O -O"), "+RightClick -RightClick");
    // One by one, because Windows adds up scrolling that a program hasn't read yet.
    assert_eq!(rig.run("+Y -Y"), "wheel+120");
    assert_eq!(rig.run("+H -H"), "wheel-120");
    // A held click key is one press, so moving meanwhile drags.
    assert_eq!(rig.run("+U +U +L -L +U -U"), "+LeftClick -LeftClick");
    assert_eq!(cursor(), (160, 50));
    assert_eq!(rig.run("+LeftShift +U -U -LeftShift"), "+LeftShift +LeftClick -LeftClick -LeftShift");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}

#[test]
#[ignore = "types on the real keyboard"]
fn holding_scroll_goes_on() {
    let mut rig = Rig::start(MOUSE);
    put_cursor(150, 50);
    rig.press("+H");
    pause(1000);
    let seen = rig.run("-H");
    // One at once, then 18 a second after a quarter of a second.
    let count = seen.matches("wheel-120").count();
    assert!((10..=20).contains(&count), "{count} times: {seen}");
}

/// Everything that ends the mouse keys while they are held.
#[test]
#[ignore = "types on the real keyboard"]
fn nothing_goes_on_when_the_engine_stops_or_turns_off() {
    let mut rig = Rig::start(MOUSE);
    for how in ["off", "another profile", "quit"] {
        put_cursor(150, 50);
        rig.press("+U +N +K");
        pause(300);
        assert!(!rig.held().is_empty(), "{how}: the button should be held before");
        match how {
            "off" => rig.set_on(false),
            "another profile" => rig.set_profile(CAPS_W),
            _ => rig.stop_engine(),
        }
        let at = cursor();
        pause(300);
        assert_eq!(cursor(), at, "{how}: the cursor still moves");
        rig.press("-U -N -K");
        pause(50);
        assert!(rig.held().is_empty(), "{how}: still held {:?}", rig.held());
        if how != "quit" {
            rig.set_on(true);
            rig.set_profile(MOUSE);
        }
    }
}
