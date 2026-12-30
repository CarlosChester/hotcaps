# Layerkey

A simple, lightweight keyboard remapper for Windows. Hold any key, such as Caps Lock, to give the
other keys new jobs.

*Layerkey is a working name. The first version works, but isn't released yet.*

## What it does

- Any key can be a function key, and there can be several
- Click a key on a picture of your keyboard to change it, or record a shortcut by pressing it
- Keyboard sizes: full size, 80%, 75%, 70%, 65% and 60%
- Shortcuts such as Alt+F4, F-keys, arrows and media keys
- Profiles that can be shared as a file. An import shows what it changes first
- Tray icon, on/off switch and start with Windows

It needs Windows 10 (1809) or 11, 64-bit. It doesn't change keys inside programs that run as
administrator.

## Your keys stay private

A remapper sees every key you press. The part that does this never uses the network, keeps no record of
what you type, and blocks most ways for other programs to load code into it. Tests check for networking
libraries and for the blocks with every change.

## Build it

With [Rust](https://rustup.rs) on Windows:

```
cargo build --workspace --release
target\release\layerkey.exe
```

- `crates/core`: keys, profiles and what each key press turns into
- `crates/engine`: the small program that always runs, with the tray icon
- `crates/editor`: the window, which runs only while it is open
- `installer`: the installer, made with Inno Setup

`cargo test --workspace` is safe to run. Ignored tests press real keys and `installer/test.ps1` installs
the program, so those run on GitHub.
