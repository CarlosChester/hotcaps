//! Resource tests: the engine's memory, idle CPU, and the delay it adds to a key. They type on
//! this computer's keyboard, so they are ignored by default. Run them with
//! `cargo test -p hotcaps --test resources -- --ignored`, and don't type meanwhile.

mod common;
use common::{Rig, pause, put_cursor};
use hotcaps_core::keys::key;
use std::time::Duration;

const GLIDE: &str = r#""keys":{"J":"MouseLeft","L":"MouseRight"}"#;
const CAPS_W: &str = r#""function_keys":[{"hold":"CapsLock","keys":{"W":"Up"}}]"#;

#[test]
#[ignore = "types on the real keyboard"]
fn memory_stays_under_5_mb() {
    let mut rig = Rig::start(CAPS_W);
    // 250 runs of the 4-key script (1,000 key events) in scripts of 50, with a reload between
    // each 10-run chunk inside a script: 5 scripts × 4 reloads = 20 reloads.
    for _ in 0..5 {
        for chunk in 0..5 {
            for _ in 0..10 {
                rig.run("+CapsLock +W -W -CapsLock");
            }
            if chunk < 4 {
                rig.set_on(true);
            }
        }
    }
    let (private, working_set) = rig.memory();
    println!("engine private memory: {} bytes, working set: {} bytes", private, working_set);
    assert!(private < 5 * 1024 * 1024, "private memory is {private} bytes, over 5 MB");
}

#[test]
#[ignore = "types on the real keyboard"]
fn idle_uses_no_cpu() {
    let mut rig = Rig::start(GLIDE);
    // Moving the cursor once must not leave a timer behind.
    rig.press("+L");
    pause(500);
    rig.press("-L");
    rig.run("");
    let before = rig.cpu_time();
    std::thread::sleep(Duration::from_secs(20));
    let used = rig.cpu_time() - before;
    println!("engine CPU in 20 seconds: {:.3} ms", used.as_secs_f64() * 1000.0);
    assert!(used <= Duration::from_millis(16), "the engine used {used:?} while idle, over 16 ms");
}

#[test]
#[ignore = "types on the real keyboard"]
fn gliding_uses_little_cpu() {
    let mut rig = Rig::start(GLIDE);
    put_cursor(400, 300);
    let before = rig.cpu_time();
    for _ in 0..5 {
        for keys in ["+L", "-L +J", "-J"] {
            rig.press(keys);
            pause(if keys == "-J" { 0 } else { 1000 });
        }
    }
    rig.run("");
    let used = rig.cpu_time() - before;
    println!("engine CPU in 10 seconds of moving the cursor: {:.3} ms", used.as_secs_f64() * 1000.0);
    assert!(used <= Duration::from_millis(300), "the engine used {used:?} in 10 seconds of moving, over 3%");
}

#[test]
#[ignore = "types on the real keyboard"]
fn the_engine_adds_under_1_ms() {
    let mut rig = Rig::start(CAPS_W);
    rig.run("+CapsLock");
    let remapped = sample(&mut rig, "W", "Up");
    rig.run("-CapsLock");
    let normal = sample(&mut rig, "F13", "F13");
    rig.stop_engine();
    let without = sample(&mut rig, "F13", "F13");
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    for (name, times) in [("remapped key", &remapped), ("normal key", &normal), ("no engine", &without)] {
        println!("{name}: median {:.3} ms, 99th percentile {:.3} ms", ms(times[500]), ms(times[989]));
    }
    for (name, times) in [("remapped", remapped), ("normal", normal)] {
        let added = times[989].saturating_sub(without[989]);
        assert!(added < Duration::from_millis(1), "the engine adds {added:?} to a {name} key at the 99th percentile");
    }
}

/// 1,000 round trips, fastest first.
fn sample(rig: &mut Rig, sent: &str, seen: &str) -> Vec<Duration> {
    let mut times: Vec<Duration> = (0..1000).map(|_| rig.round_trip(key(sent), key(seen))).collect();
    times.sort();
    times
}
