//! Test helpers: start the engine in its own folder, and type at a real window on the test
//! thread. Shared by the live tests in `live.rs`.
// `common/mod.rs` is compiled into each test file separately, so a helper only one file uses
// would warn as dead code in the others.
#![allow(dead_code)]

use hotcaps_core::keys::{EXTENDED, Key, key};
use hotcaps_core::mouse::MouseSettings;
use hotcaps_core::store::{Settings, Store};
use hotcaps_core::windows::{ENGINE_CLASS, RELOAD, wide};
use std::cell::RefCell;
use std::mem::size_of;
use std::mem::zeroed;
use std::os::windows::io::AsRawHandle;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use std::{env, fs, thread};
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, GetProcessMitigationPolicy, GetProcessTimes, PROCESS_MITIGATION_POLICY,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// One test at a time: two engines typing at each other's window would be worse than slow.
static LOCK: Mutex<()> = Mutex::new(());

const TEST_CLASS: &str = "HotCapsTest";

/// The mark on everything the engine sends: `input::OURS`.
const OURS: isize = 0x4843_4150;

thread_local! {
    /// What the test window received, in order, as "+Name" and "-Name".
    static RECEIVED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

// The keys sent as down and not yet released, so `Drop` can let them go.
thread_local! {
    static PRESSED: RefCell<Vec<Key>> = const { RefCell::new(Vec::new()) };
}

/// The lock guard plus what one test needs: the temporary folder, the engine process and the
/// window keys go to. Dropping it stops the engine and deletes the folder, even after a panic.
pub struct Rig {
    _lock: MutexGuard<'static, ()>,
    folder: std::path::PathBuf,
    store: Store,
    engine: std::process::Child,
    window: HWND,
}

/// The profile the tests run: a 60% ANSI keyboard plus the part under test.
fn profile_from_json(json: &str) -> hotcaps_core::profile::Profile {
    hotcaps_core::profile::Profile::from_json(&format!(r#"{{"keyboard":{{"size":"60%","shape":"ANSI"}},{json}}}"#))
        .expect("the profile in the test is valid")
}

impl Rig {
    /// Starts the engine with the profile `{"keyboard":{"size":"60%","shape":"ANSI"},<json>}`,
    /// and a front window that records the keys it receives.
    pub fn start(json: &str) -> Rig {
        let lock = match LOCK.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let engine_class = wide(ENGINE_CLASS);
        if !unsafe { FindWindowW(engine_class.as_ptr(), null()) }.is_null() {
            panic!("A HotCaps engine is already running; the live tests cannot start their own.");
        }
        let folder = unique_folder();
        let store = Store::at(folder.join("HotCaps")).expect("the store opens in the temporary folder");
        let profile = profile_from_json(json);
        store.save("Test", &profile).expect("the profile saves");
        store
            .save_settings(&Settings { profile: "Test".into(), on: true, mouse: Default::default() })
            .expect("the settings save");

        // The test of the installer runs the installed engine.
        let program = env::var("HOTCAPS_EXE").unwrap_or(env!("CARGO_BIN_EXE_hotcaps").into());
        let engine =
            std::process::Command::new(program).env("APPDATA", &folder).spawn().expect("the engine binary starts");
        // From here on, a panic drops the rig, which stops the engine.
        let mut rig = Rig { _lock: lock, folder, store, engine, window: null_mut() };
        wait_for_engine();
        rig.window = make_window();
        // The engine's window exists before its first profile is loaded, so wait for a full reload.
        rig.reload();
        rig
    }

    /// Types the script `"+Name -Name wait"` and returns what the window received before the
    /// F24 that ends the wait, as "+Name" and "-Name" joined with spaces.
    pub fn run(&mut self, script: &str) -> String {
        for word in script.split_whitespace() {
            if word == "wait" {
                thread::sleep(Duration::from_millis(400));
                continue;
            }
            let (down, name) = (word.starts_with('+'), &word[1..]);
            let k = key(name);
            self.send(k, down);
        }
        self.send(key("F24"), true);
        self.send(key("F24"), false);
        let deadline = Instant::now() + Duration::from_secs(2);
        while RECEIVED.with(|r| r.borrow().last().is_none_or(|e| e != "-F24")) {
            assert!(Instant::now() < deadline, "the test window got no F24, only {:?}", RECEIVED.take());
            handle_messages();
            thread::sleep(Duration::from_millis(1));
        }
        let mut all = RECEIVED.take();
        all.retain(|e| !e.ends_with("F24"));
        all.join(" ")
    }

    /// Turns HotCaps on or off in the saved settings and waits for the engine to use it.
    pub fn set_on(&mut self, on: bool) {
        let mut settings = self.store.settings();
        settings.on = on;
        self.store.save_settings(&settings).expect("the settings save");
        self.reload();
    }

    /// Saves the speed of the mouse keys and waits for the engine to use it.
    pub fn set_mouse(&mut self, mouse: MouseSettings) {
        let settings = Settings { mouse, ..self.store.settings() };
        self.store.save_settings(&settings).expect("the settings save");
        self.reload();
    }

    /// Presses and releases keys as `run` does, but waits for nothing.
    pub fn press(&self, script: &str) {
        for word in script.split_whitespace() {
            self.send(key(&word[1..]), word.starts_with('+'));
        }
    }

    /// Saves `json` as the active profile and waits for the engine to use it.
    pub fn set_profile(&mut self, json: &str) {
        self.store.save("Test", &profile_from_json(json)).expect("the profile saves");
        self.reload();
    }

    /// Tells the engine its files changed. When `SendMessageW` returns, the new mapper is waiting in
    /// the key thread's queue. Two round trips with an unused key give that thread time to take it.
    fn reload(&mut self) {
        let window = unsafe { FindWindowW(wide(ENGINE_CLASS).as_ptr(), null()) };
        assert!(!window.is_null(), "the engine is still running");
        unsafe { SendMessageW(window, RELOAD, 0, 0) };
        self.run("");
        self.run("");
    }

    /// Asks the engine to quit and waits for it, like `Drop` does.
    pub fn stop_engine(&mut self) {
        let window = unsafe { FindWindowW(wide(ENGINE_CLASS).as_ptr(), null()) };
        if !window.is_null() {
            unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while matches!(self.engine.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if !matches!(self.engine.try_wait(), Ok(Some(_))) {
            let _ = self.engine.kill();
            let _ = self.engine.wait();
        }
    }

    /// What a left click on the tray icon sends to the engine.
    pub fn click_tray(&self) {
        let window = unsafe { FindWindowW(wide(ENGINE_CLASS).as_ptr(), null()) };
        assert!(!window.is_null(), "the engine is still running");
        // The message is `tray::CLICK`.
        unsafe { PostMessageW(window, WM_APP + 2, 0, WM_LBUTTONUP as LPARAM) };
    }

    /// The settings as they are on disk.
    pub fn settings(&self) -> Settings {
        self.store.settings()
    }

    /// Clicks the test window, so keys go to it again.
    pub fn to_front(&self) {
        click(150, 50);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !self.is_front() || unsafe { GetFocus() } != self.window {
            assert!(Instant::now() < deadline, "the test window did not come to the front");
            handle_messages();
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// The flags of one Windows protection in the running engine.
    pub fn protection(&self, policy: PROCESS_MITIGATION_POLICY) -> u32 {
        let mut flags = 0u32;
        let engine = self.engine.as_raw_handle();
        let ok = unsafe { GetProcessMitigationPolicy(engine, policy, (&raw mut flags).cast(), size_of::<u32>()) };
        assert!(ok != 0, "can't read protection {policy}");
        flags
    }

    /// Private bytes and working set of the running engine, from `K32GetProcessMemoryInfo`.
    pub fn memory(&self) -> (usize, usize) {
        memory_of(self.engine.as_raw_handle())
    }

    /// CPU time of the running engine, kernel plus user, from `GetProcessTimes`.
    pub fn cpu_time(&self) -> Duration {
        let [mut created, mut ended, mut kernel, mut user] = unsafe { zeroed::<[FILETIME; 4]>() };
        let engine = self.engine.as_raw_handle();
        let ok = unsafe { GetProcessTimes(engine, &mut created, &mut ended, &mut kernel, &mut user) };
        assert!(ok != 0, "can't read the engine's CPU time");
        Duration::from_nanos(filetime_to_nanos(kernel) + filetime_to_nanos(user))
    }

    /// One round trip: presses `sent`, and takes the time until the test window has received
    /// `seen`. Then releases the key without timing it. Leaves the received list empty.
    pub fn round_trip(&mut self, sent: Key, seen: Key) -> Duration {
        let start = Instant::now();
        self.send(sent, true);
        wait_until_received(&format!("+{seen}"), start);
        let press = start.elapsed();
        self.send(sent, false);
        wait_until_received(&format!("-{seen}"), Instant::now());
        press
    }

    /// The virtual keys the hardware reports down right now, mouse buttons included.
    pub fn held(&self) -> Vec<i32> {
        (1..=254).filter(|&vk| unsafe { GetAsyncKeyState(vk) }.is_negative()).collect()
    }

    /// Sends a key, but only while the test window is in front.
    fn send(&self, k: Key, down: bool) {
        let info = k.info();
        if info.id == "Delete" {
            panic!("Delete would type over the user's work; the live tests must not use it");
        }
        assert!(!matches!(info.id, "LeftWin" | "RightWin"), "Win would open Start; the live tests must not press it");
        if !self.is_front() {
            panic!("the HotCaps test window is not in front; sending nothing");
        }
        inject(k, down);
        PRESSED.with(|pressed| {
            let mut held = pressed.borrow_mut();
            match held.iter().position(|&h| h == k) {
                Some(_) if !down => {
                    held.retain(|&h| h != k);
                }
                _ if down => held.push(k),
                _ => {}
            }
        });
    }

    fn is_front(&self) -> bool {
        unsafe { GetForegroundWindow() == self.window }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // 1. Release what this rig pressed and never released, without the front-window check:
        // a stuck key is worse than a release that types nothing.
        for k in PRESSED.take() {
            inject(k, false);
        }
        // 2. Stop only the engine this rig started: ask it to quit, then kill just that child.
        self.stop_engine();
        // 3. Destroy the test window and delete the folder. Nothing in `Drop` panics.
        unsafe { DestroyWindow(self.window) };
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Private bytes and working set of a program.
pub fn memory_of(program: HANDLE) -> (usize, usize) {
    let mut counters = unsafe { zeroed::<PROCESS_MEMORY_COUNTERS_EX>() };
    counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(program, (&raw mut counters).cast(), counters.cb) };
    assert!(ok != 0, "can't read the program's memory");
    (counters.PrivateUsage, counters.WorkingSetSize)
}

/// Waits, and answers Windows meanwhile, like every program with a window. Otherwise a click on
/// another window can't take the focus from the test window.
pub fn pause(milliseconds: u64) {
    let end = Instant::now() + Duration::from_millis(milliseconds);
    while Instant::now() < end {
        handle_messages();
        thread::sleep(Duration::from_millis(5));
    }
}

/// Where the cursor is.
pub fn cursor() -> (i32, i32) {
    let mut at = POINT { x: 0, y: 0 };
    assert!(unsafe { GetCursorPos(&mut at) } != 0, "can't read where the cursor is");
    (at.x, at.y)
}

pub fn put_cursor(x: i32, y: i32) {
    unsafe { SetCursorPos(x, y) };
    assert_eq!(cursor(), (x, y));
}

/// Clicks with the left mouse button at a place on the screen.
pub fn click(x: i32, y: i32) {
    unsafe { SetCursorPos(x, y) };
    for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
        pause(50);
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..unsafe { zeroed() } } },
        };
        unsafe { SendInput(1, &raw const input, size_of::<INPUT>() as i32) };
    }
}

/// The one function that sends keys. Everything but the releases in `Drop` goes through
/// `Rig::send`, which checks the window in front first.
fn inject(k: Key, down: bool) {
    let info = k.info();
    let mut vk = info.vk;
    if vk == 0 {
        vk = unsafe { MapVirtualKeyW(info.scan as u32 & 0xFF, MAPVK_VSC_TO_VK_EX) } as u16;
    }
    let mut flags = 0;
    if info.scan & EXTENDED != 0 {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: info.scan & 0xFF, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    };
    unsafe { SendInput(1, &raw const input, size_of::<INPUT>() as i32) };
}

/// Handles every message that is waiting for this thread.
fn handle_messages() {
    let mut message = unsafe { zeroed::<MSG>() };
    while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        unsafe { DispatchMessageW(&message) };
    }
}

/// Handles messages in a tight loop, without sleeping, until the window has received the
/// entry `name`, like `+F13` or `-F13`. Panics after 2 seconds, and empties the received list.
fn wait_until_received(name: &str, start: Instant) {
    let deadline = start + Duration::from_secs(2);
    while Instant::now() < deadline {
        handle_messages();
        if RECEIVED.with(|received| received.borrow().last().is_some_and(|e| e == name)) {
            RECEIVED.take();
            return;
        }
    }
    panic!("the test window did not receive {name} within 2 seconds");
}

/// Turns a `FILETIME` into nanoseconds, like a `Duration` from 100ns ticks.
fn filetime_to_nanos(time: FILETIME) -> u64 {
    let ticks = ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64;
    ticks.saturating_mul(100)
}

/// A fresh folder for each test.
fn unique_folder() -> std::path::PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = env::temp_dir().join(format!("hotcaps-test-{}-{id}", std::process::id()));
    fs::create_dir_all(&folder).expect("the temporary folder is created");
    folder
}

/// Waits up to 5 seconds for the engine's window, and panics with a clear message otherwise.
fn wait_for_engine() {
    let class = wide(ENGINE_CLASS);
    for _ in 0..500 {
        let window = unsafe { FindWindowW(class.as_ptr(), null()) };
        if !window.is_null() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("The HotCaps engine did not show its window within 5 seconds.");
}

/// The visible topmost window the keys go to, brought to the front.
fn make_window() -> HWND {
    let class = wide(TEST_CLASS);
    let instance = unsafe { GetModuleHandleW(null()) };
    let wndclass = unsafe {
        WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance, lpszClassName: class.as_ptr(), ..zeroed() }
    };
    unsafe { RegisterClassW(&wndclass) };
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            300,
            100,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        )
    };
    assert!(!window.is_null(), "the test window is created");
    bring_to_front(window);
    for _ in 0..200 {
        if unsafe { GetForegroundWindow() } == window {
            return window;
        }
        thread::sleep(Duration::from_millis(10));
        handle_messages();
    }
    panic!("The test window did not come to the front within 2 seconds; another program took it.");
}

/// Borrows the foreground thread's input queue so `SetForegroundWindow` works.
fn bring_to_front(window: HWND) {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.is_null() {
        unsafe { SetForegroundWindow(window) };
        return;
    }
    let foreground_thread = unsafe { GetWindowThreadProcessId(foreground, null_mut()) };
    let own_thread = unsafe { GetCurrentThreadId() };
    if foreground_thread != own_thread {
        unsafe { AttachThreadInput(own_thread, foreground_thread, 1) };
    }
    unsafe { SetForegroundWindow(window) };
    unsafe { SetFocus(window) };
    if foreground_thread != own_thread {
        unsafe { AttachThreadInput(own_thread, foreground_thread, 0) };
    }
}

/// The window procedure: keys go into `RECEIVED`, and so do clicks and scrolling from the engine.
unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            // Bits 16 to 23 hold the scan code, and bit 24 marks an extended key.
            let scan = (lparam >> 16) as u32 & 0xFF;
            let extended = lparam >> 24 & 1 != 0;
            if let Some(k) = Key::from_event(scan, extended, wparam as u32) {
                let down = !matches!(message, WM_KEYUP | WM_SYSKEYUP);
                // Windows merges fast repeats into one message, and counts them in the low 16 bits.
                let count = if down { lparam as usize & 0xFFFF } else { 1 };
                let name = format!("{}{k}", if down { '+' } else { '-' });
                RECEIVED.with(|received| received.borrow_mut().extend(vec![name; count]));
            }
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP
        | WM_MOUSEWHEEL
            if unsafe { GetMessageExtraInfo() } == OURS =>
        {
            let name = match message {
                WM_LBUTTONDOWN => "+LeftClick".into(),
                WM_LBUTTONUP => "-LeftClick".into(),
                WM_RBUTTONDOWN => "+RightClick".into(),
                WM_RBUTTONUP => "-RightClick".into(),
                WM_MBUTTONDOWN => "+MiddleClick".into(),
                WM_MBUTTONUP => "-MiddleClick".into(),
                _ => format!("wheel{:+}", (wparam >> 16) as i16),
            };
            RECEIVED.with(|received| received.borrow_mut().push(name));
            0
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
