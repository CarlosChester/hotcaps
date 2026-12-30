//! Live tests: they press real keys on this computer's keyboard, so they are ignored by
//! default. Run them with
//! `cargo test -p layerkey --test live -- --ignored`, and don't type meanwhile.

mod common;
use common::Rig;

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
fn off_sends_nothing() {
    let mut rig = Rig::start(r#""keys":{"Q":"Off"}"#);
    assert_eq!(rig.run("+Q -Q +W -W"), "+W -W");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}
