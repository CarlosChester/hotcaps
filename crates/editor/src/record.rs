//! "Record keys": press a shortcut instead of choosing it.
//!
//! The hook belongs to the thread of the editor's window. Windows only calls it for keys that are
//! typed into this window, never for other apps, and it exists only while something is recorded.
//! It holds the keys back, so recording Alt+F4 doesn't close the window.

use layerkey_core::keys::{Key, Mods};
use std::cell::RefCell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Recorded {
    Keys(Mods, Key),
    Cancelled,
}

/// What was pressed so far.
#[derive(Default)]
struct Presses {
    /// The modifiers that are down.
    held: Vec<Key>,
    /// The key that ended the recording. Until it is let go, its repeats are held back too.
    last: Option<Key>,
    result: Option<Recorded>,
    released: bool,
}

impl Presses {
    fn mods(&self) -> Mods {
        self.held.iter().filter_map(|key| key.modifier()).fold(Mods::NONE, Mods::with)
    }

    fn end(&mut self, key: Key, result: Recorded) {
        self.last = Some(key);
        self.result = Some(result);
    }

    fn key(&mut self, key: Key, down: bool) {
        if let Some(last) = self.last {
            self.released |= key == last && !down;
            return;
        }
        match (key.modifier().is_some(), down) {
            (true, true) if !self.held.contains(&key) => self.held.push(key),
            // A modifier on its own counts when it is let go, because more could follow before that.
            (true, false) if self.held.contains(&key) => {
                self.held.retain(|held| *held != key);
                self.end(key, Recorded::Keys(self.mods(), key));
                self.released = true;
            }
            (true, _) => {}
            (false, true) if key.info().id == "Esc" && self.held.is_empty() => self.end(key, Recorded::Cancelled),
            (false, true) => self.end(key, Recorded::Keys(self.mods(), key)),
            // Windows only tells a window that Print Screen was let go.
            (false, false) if key.info().id == "PrintScreen" => {
                self.end(key, Recorded::Keys(self.mods(), key));
                self.released = true;
            }
            (false, false) => {}
        }
    }
}

struct Active {
    presses: Presses,
    wake: Box<dyn Fn()>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// Records until it is dropped.
pub struct Recorder(HHOOK);

impl Recorder {
    /// `wake` is called after every key, so the window looks at the result. Returns `None` if
    /// Windows refuses the hook, or if this thread already records.
    pub fn start(wake: impl Fn() + 'static) -> Option<Recorder> {
        if ACTIVE.with_borrow(|active| active.is_some()) {
            return None;
        }
        // SAFETY: `hook` lives as long as the program, and the hook is for this thread only.
        let handle = unsafe { SetWindowsHookExW(WH_KEYBOARD, Some(hook), null_mut(), GetCurrentThreadId()) };
        if handle.is_null() {
            return None;
        }
        ACTIVE.set(Some(Active { presses: Presses::default(), wake: Box::new(wake) }));
        Some(Recorder(handle))
    }

    /// What was recorded, once.
    pub fn take(&self) -> Option<Recorded> {
        ACTIVE.with_borrow_mut(|active| active.as_mut()?.presses.result.take())
    }

    /// Whether it still waits for keys.
    pub fn listening(&self) -> bool {
        ACTIVE.with_borrow(|active| active.as_ref().is_some_and(|active| active.presses.last.is_none()))
    }

    /// Whether the recorded key was let go, so the recorder can be dropped.
    pub fn released(&self) -> bool {
        ACTIVE.with_borrow(|active| active.as_ref().is_none_or(|active| active.presses.released))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // SAFETY: the handle came from `SetWindowsHookExW` and is removed once.
        unsafe { UnhookWindowsHookEx(self.0) };
        ACTIVE.set(None);
    }
}

fn pressed(key: Key, down: bool) {
    // Taken out while it is woken, so that can't borrow it a second time.
    let Some(mut active) = ACTIVE.take() else { return };
    active.presses.key(key, down);
    (active.wake)();
    ACTIVE.set(Some(active));
}

unsafe extern "system" fn hook(code: i32, vk: WPARAM, about: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 {
        // SAFETY: passes on exactly what Windows gave us.
        return unsafe { CallNextHookEx(null_mut(), code, vk, about) };
    }
    let bit = |n: u32| about >> n & 1 != 0;
    let (scan, extended, was_down, down) = ((about >> 16 & 0xFF) as u32, bit(24), bit(30), !bit(31));
    // A repeat is no new press: it can come from the key that clicked "Record keys".
    if !(down && was_down)
        && let Some(key) = Key::from_event(scan, extended, vk as u32)
    {
        pressed(key, down);
    }
    1
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use layerkey_core::keys::key;
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Does what the hook does when a key is pressed, for tests without a real window.
    pub fn press(id: &str, down: bool) {
        pressed(key(id), down);
    }

    fn record(keys: &str) -> (Option<Recorded>, bool) {
        let mut presses = Presses::default();
        for name in keys.split_whitespace() {
            presses.key(key(&name[1..]), name.starts_with('+'));
        }
        (presses.result, presses.released)
    }

    #[test]
    fn shortcuts_are_recorded() {
        let (ctrl, shift) = (Mods::CTRL, Mods::SHIFT);
        for (keys, mods, sent, released) in [
            ("+A", Mods::NONE, "A", false),
            ("+A -A", Mods::NONE, "A", true),
            ("+LeftAlt +F4 -LeftAlt", Mods::ALT, "F4", false),
            ("+LeftCtrl +RightShift +Esc -Esc", ctrl.with(shift), "Esc", true),
            // Only what is still held counts, and what comes later doesn't.
            ("+LeftCtrl +A -A +B -B", ctrl, "A", true),
            // The key that clicked the button is let go after the start.
            ("-Space +LeftCtrl +C", ctrl, "C", false),
            ("+RightCtrl -RightCtrl", Mods::NONE, "RightCtrl", true),
            ("+LeftCtrl +LeftShift -LeftShift", ctrl, "LeftShift", true),
            ("+LeftAlt -PrintScreen", Mods::ALT, "PrintScreen", true),
        ] {
            assert_eq!(record(keys), (Some(Recorded::Keys(mods, key(sent))), released), "{keys}");
        }
        assert_eq!(record("+LeftCtrl +LeftShift"), (None, false));
        assert_eq!(record("+Esc"), (Some(Recorded::Cancelled), false));
    }

    /// Calls the hook with the numbers Windows gives for a key.
    fn hooked(vk: usize, scan: isize, flags: isize) -> LRESULT {
        // SAFETY: with `HC_ACTION` the hook only reads the numbers.
        unsafe { hook(HC_ACTION as i32, vk, flags | scan << 16 | 1) }
    }
    const UP: isize = 0xC000_0000;
    const REPEAT: isize = 1 << 30;
    const EXTENDED: isize = 1 << 24;

    #[test]
    fn the_hook_reads_what_windows_says() {
        let recorder = Recorder::start(|| {}).unwrap();
        assert!(Recorder::start(|| {}).is_none(), "one at a time");
        // The Space that clicked the button repeats, and isn't recorded.
        assert_eq!(hooked(0x20, 0x39, REPEAT), 1);
        assert!(recorder.listening());
        assert_eq!(hooked(0x11, 0x1D, EXTENDED), 1);
        assert_eq!(hooked(0x26, 0x48, EXTENDED), 1);
        assert_eq!(recorder.take(), Some(Recorded::Keys(Mods::CTRL, key("Up"))));
        assert_eq!(recorder.take(), None);
        assert!(!recorder.listening() && !recorder.released());
        hooked(0x26, 0x48, EXTENDED | UP);
        assert!(recorder.released());
        drop(recorder);
        Recorder::start(|| {}).expect("it can record again");
    }

    /// Presses and lets go of Alt+F4. Returns how many of the four messages a window of ours got.
    fn alt_f4(window: HWND) -> usize {
        for (vk, scan, flags) in
            [(0x12, 0x38, 0), (0x73, 0x3E, 0), (0x73, 0x3E, KEYEVENTF_KEYUP), (0x12, 0x38, KEYEVENTF_KEYUP)]
        {
            let ki = KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
            let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
            unsafe {
                assert_eq!(GetForegroundWindow(), window, "another program took the front");
                assert_eq!(SendInput(1, &input, size_of::<INPUT>() as i32), 1);
            }
        }
        let mut got = 0;
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(500) {
            unsafe {
                let mut message = std::mem::zeroed();
                // Only keys: the window asks to be painted forever, because nobody paints it.
                while PeekMessageW(&mut message, null_mut(), WM_KEYFIRST, WM_KEYLAST, PM_REMOVE) != 0 {
                    got += 1;
                }
            }
            sleep(Duration::from_millis(5));
        }
        got
    }

    #[test]
    #[ignore = "presses real keys, so it only runs on GitHub"]
    fn real_keys_are_held_back_only_while_recording() {
        let class = layerkey_core::windows::wide("STATIC");
        let window = unsafe {
            let (nobody, style) = (null_mut(), WS_POPUP | WS_VISIBLE);
            CreateWindowExW(
                WS_EX_TOPMOST,
                class.as_ptr(),
                class.as_ptr(),
                style,
                0,
                0,
                300,
                100,
                nobody,
                nobody,
                nobody,
                nobody,
            )
        };
        unsafe {
            SetForegroundWindow(window);
            SetFocus(window);
        }
        assert_eq!(alt_f4(window), 4);

        let recorder = Recorder::start(|| {}).unwrap();
        assert_eq!(alt_f4(window), 0);
        assert_eq!(recorder.take(), Some(Recorded::Keys(Mods::ALT, key("F4"))));
        drop(recorder);

        assert_eq!(alt_f4(window), 4, "the hook is gone");
        unsafe { DestroyWindow(window) };
    }
}
