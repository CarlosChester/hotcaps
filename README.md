<div align="center">

<img src="assets/icon.svg" width="112" alt="HotCaps icon: a flame on a keycap">

# HotCaps

### Give Caps Lock a real job.

It has one of the best spots on your keyboard, and you hardly ever use it.<br>
Hold it, and the keys around it become arrows, a mouse, media keys and shortcuts.

### [⬇ Download for Windows](https://github.com/CarlosChester/hotcaps/releases/download/v0.2.0/HotCaps-Setup.exe)

*Free and open source, for Windows 10 and 11. This is an early test version.*

<img src="crates/editor/tests/snapshots/window.png" width="860" alt="The HotCaps window with a picture of a keyboard. Orange labels show what each key does while Caps Lock is held.">

</div>

## Your hands stay where they are

| Hold Caps Lock and press | You get |
| --- | --- |
| **W A S D** | Arrow keys |
| **Q** and **E** | Home and End |
| **I J K L** | Move the mouse |
| **U** and **O** | Left and right click |
| **Y** and **H** | Scroll up and down |
| **1** to **=** | F1 to F12, and Alt+F4 on **4** |
| **Space** | Play and pause |
| **[** and **]** | Volume down and up |

That is what you start with. Change any of it.

## Even the mouse can wait

Tap a mouse key and the cursor takes one small step. Hold it and the cursor glides, faster and faster. Hold **N** too
when the target is tiny. Hold the click key while you move, and you drag. You choose the speed.

Made your profile with an older version? Select its function key and click **Add mouse keys**.

## See it, click it, done

- **No scripts and no manual.** Click a key on the picture and choose what it does, or press the shortcut
  you want.
- **Any key can do it.** Caps Lock is only the start. Right Shift? Menu? Every key you never touch can have a job.
- **Small keyboard? Get the missing keys back.** Made for 60%, 65%, 70%, 75%, 80% and full size.
- **Different keys for games and for work.** Switch between profiles, and share them with friends. You see what
  a shared profile changes before you use it.
- **Undo anything**, or turn it all off with one click.

## Light, and it minds its own business

- The part that always runs is made to use less than 5 MB of memory, and nothing of your processor while you don't type.
- It never uses the internet.
- It keeps no record of your keys.
- It installs where other programs can't change it without an administrator's permission.

## Install it

1. Download **HotCaps-Setup.exe** with the link at the top, and open it.
2. Windows may say **"Windows protected your PC"**, because the file isn't signed: a signature costs money, and
   this is a free project. If you got the file from this page, choose **More info**, then **Run anyway**.
3. Look for the flame next to the clock. Hold Caps Lock, press I, and the mouse moves up.

Using another key remapper, such as AutoHotkey or PowerToys? Close it first, so they don't get in each other's way.

## Tell us what you think

Something doesn't work, or you miss something? [Write it here](https://github.com/CarlosChester/hotcaps/issues/new).
Say which keyboard you have and what you expected to happen.

## Good to know

- It doesn't change keys or move the mouse inside programs that run as administrator.
- Some games ignore a mouse that is moved by a program, or don't allow it.
- Windows doesn't let any program change Ctrl+Alt+Delete.
- The Fn key of most laptops can't be changed, because Windows never hears about it.
- Something acting up? Right-click the flame next to the clock and choose **Quit**. Your keyboard is back to normal.

<details>
<summary><b>For developers</b></summary>

HotCaps is written in Rust. With [Rust](https://rustup.rs) on Windows:

```
cargo build --workspace --release
target\release\hotcaps.exe
```

- `crates/core`: keys, profiles and what each key press turns into
- `crates/engine`: the small program that always runs, with the tray icon
- `crates/editor`: the window, which runs only while it is open
- `installer`: the installer, made with Inno Setup

`cargo test --workspace` is safe to run. Ignored tests press real keys and `installer/test.ps1` installs
the program, so those run on GitHub. With every change, tests also check that the engine contains no networking
library, stays under 5 MB, is idle when you are, and keeps other programs' code out.

HotCaps has the [MIT license](LICENSE): use it, change it and share it as you like.

</details>
