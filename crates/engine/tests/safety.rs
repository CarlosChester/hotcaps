//! The engine sees every key, so these tests keep networking and unknown code out of it.

use std::process::Command;

/// Everything the engine is built from. Adding a name here is a security decision.
const APPROVED: [&str; 15] = [
    "itoa",
    "layerkey",
    "layerkey-core",
    "memchr",
    "proc-macro2",
    "quote",
    "serde",
    "serde_core",
    "serde_derive",
    "serde_json",
    "syn",
    "unicode-ident",
    "windows-link",
    "windows-sys",
    "zmij",
];

#[test]
fn only_approved_dependencies() {
    let tree = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "layerkey",
            "-e",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{lib}|{p}",
            "--offline",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let text = String::from_utf8(tree.stdout).unwrap();
    let names: Vec<&str> = text.lines().filter_map(|l| l.split_once('|')?.1.split_whitespace().next()).collect();
    assert!(names.contains(&"windows-sys"), "cargo tree failed: {}", String::from_utf8_lossy(&tree.stderr));
    for name in names {
        assert!(APPROVED.contains(&name), "{name} is not an approved dependency of the engine");
    }
}

#[test]
fn no_networking_libraries() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_layerkey")).unwrap().to_ascii_lowercase();
    let has = |name: &str| program.windows(name.len()).any(|w| w == name.as_bytes());
    assert!(has("user32.dll"), "the check can't read library names any more");
    for name in ["ws2_32", "wsock32", "mswsock", "winhttp", "wininet", "urlmon", "dnsapi", "iphlpapi", "webio"] {
        assert!(!has(name), "the engine uses the networking library {name}");
    }
}
