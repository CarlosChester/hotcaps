//! The real engine and the real editor together. The test clicks and types on this computer, so it
//! is ignored by default. Build both programs first: `cargo build --workspace --release`.

mod common;

use common::{Rig, memory_of};
use layerkey_core::windows::{EDITOR_CLASS, EDITOR_TITLE, wide};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The window of the editor. Dropping it closes the editor, even after a panic.
struct Editor(HWND);

impl Editor {
    /// Waits for the window. It is shown once its first picture is drawn.
    fn wait() -> Editor {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Some(&window) = editors().first() {
                return Editor(window);
            }
            if let Some(text) = error_message() {
                panic!("the editor shows an error: {text}");
            }
            sleep(Duration::from_millis(5));
        }
        panic!("the editor did not open");
    }

    /// The memory that only the editor uses, in MB.
    fn memory(&self) -> usize {
        unsafe {
            let mut id = 0;
            GetWindowThreadProcessId(self.0, &mut id);
            let program = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            let (private, _) = memory_of(program);
            CloseHandle(program);
            private / (1024 * 1024)
        }
    }

    /// Clicks the switch, which is at the right end of the bar.
    fn click_switch(&self) {
        unsafe {
            SetWindowPos(self.0, HWND_TOP, 60, 110, 940, 640, SWP_SHOWWINDOW);
            sleep(Duration::from_millis(500));
            let scale = GetDpiForWindow(self.0) as f32 / 96.0;
            let mut inside: RECT = zeroed();
            GetClientRect(self.0, &mut inside);
            let mut at = POINT { x: inside.right - (47.0 * scale) as i32, y: (30.0 * scale) as i32 };
            ClientToScreen(self.0, &mut at);
            assert_eq!(WindowFromPoint(at), self.0, "another window covers the switch");
            SetCursorPos(at.x, at.y);
            for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
                sleep(Duration::from_millis(100));
                let mut input: INPUT = zeroed();
                input.r#type = INPUT_MOUSE;
                input.Anonymous.mi.dwFlags = flags;
                SendInput(1, &input, size_of::<INPUT>() as i32);
            }
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        unsafe { PostMessageW(self.0, WM_CLOSE, 0, 0) };
        let deadline = Instant::now() + Duration::from_secs(5);
        while !editors().is_empty() && Instant::now() < deadline {
            sleep(Duration::from_millis(10));
        }
    }
}

/// Every editor window that can be seen.
fn editors() -> Vec<HWND> {
    let (class, title) = (wide(EDITOR_CLASS), wide(EDITOR_TITLE));
    let mut found = Vec::new();
    let mut last = null_mut();
    loop {
        last = unsafe { FindWindowExW(null_mut(), last, class.as_ptr(), title.as_ptr()) };
        if last.is_null() {
            return found;
        }
        if unsafe { IsWindowVisible(last) } != 0 {
            found.push(last);
        }
    }
}

/// The text of the message that the editor shows when it can't open.
fn error_message() -> Option<String> {
    unsafe {
        let message = FindWindowW(wide("#32770").as_ptr(), wide(EDITOR_TITLE).as_ptr());
        let label = FindWindowExW(message, null_mut(), wide("Static").as_ptr(), null());
        let text_label = FindWindowExW(message, label, wide("Static").as_ptr(), null());
        if message.is_null() || text_label.is_null() {
            return None;
        }
        let mut text = [0u16; 1024];
        let length = GetWindowTextW(text_label, text.as_mut_ptr(), text.len() as i32);
        Some(String::from_utf16_lossy(&text[..length as usize]))
    }
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "clicks and types on the real computer"]
fn the_tray_opens_one_editor_and_its_changes_reach_the_keys() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut rig = Rig::start(r#""keys":{"Q":"W"}"#);
    assert_eq!(rig.run("+Q -Q"), "+W -W");

    // A double-click on the tray icon.
    let start = Instant::now();
    rig.click_tray();
    rig.click_tray();
    let editor = Editor::wait();
    println!("the editor opened in {} ms", start.elapsed().as_millis());
    sleep(Duration::from_secs(2));
    println!("the editor uses {} MB of memory", editor.memory());
    assert_eq!(editors().len(), 1, "a double-click opens one editor");

    for on in [false, true] {
        editor.click_switch();
        wait_for("the switch changes the settings", || rig.settings().on == on);
        // The editor tells the engine right after it has saved.
        sleep(Duration::from_millis(300));
        rig.to_front();
        assert_eq!(rig.run("+Q -Q"), if on { "+W -W" } else { "+Q -Q" }, "switched on: {on}");
    }

    drop(editor);
    assert!(editors().is_empty(), "the editor closes");
    assert_eq!(rig.run("+Q -Q"), "+W -W", "the keys still work without the editor");
    assert!(rig.held().is_empty(), "nothing is held at the end");
}
