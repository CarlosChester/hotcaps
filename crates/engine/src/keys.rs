//! The key thread: the only place that owns the hook and the mapper.
//!
//! Nothing here reads files, uses the registry, touches the tray or waits on the main thread, so
//! a slow disk can never delay a key press. The hook, the mapper and `altgr_ctrl_hidden` belong
//! to this thread and no one else; there is no lock anywhere on the path of a key.
//!
//! Commands arrive by `PostThreadMessageW` on this thread's own queue: use this mapper, reset,
//! stop. While a mouse key is held, a timer moves the cursor from here too, so that needs no lock
//! either. The thread runs its own message loop, because a low-level hook is called on the thread that
//! installed it, and that thread must own the state the hook reads.

use crate::input::{self, send, take_mapper_box};
use hotcaps_core::keys::{Key, key};
use hotcaps_core::mapper::{Mapper, Output};
use hotcaps_core::mouse::Move;
use std::cell::RefCell;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::time::Instant;
use windows_sys::Win32::Foundation::{CloseHandle, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, GetCurrentThread, GetCurrentThreadId,
    SetThreadPriority, SetWaitableTimer, THREAD_PRIORITY_HIGHEST, TIMER_ALL_ACCESS,
};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Use this mapper instead of the current one. The `lparam` is a `Box<Mapper>`; the loop takes it
/// once, so a mapper box is never freed twice.
pub const USE_MAPPER: u32 = WM_APP + 3;
/// Lets go of held keys, then removes and reinstalls the hook. Windows can drop a hook during
/// sleep, so this also runs on wake, lock and unlock.
pub const RESET: u32 = WM_APP + 4;
/// Lets go of held keys, removes the hook, ends the loop.
pub const STOP: u32 = WM_APP + 5;
/// A key that moves or scrolls is held. The hook posts it, because it must return at once itself.
const GLIDE: u32 = WM_APP + 6;

/// Milliseconds between two moves of the cursor: 125 a second, like an ordinary mouse.
const TICK: i64 = 8;

/// The live state of the one key thread, reachable only from that thread: the hook callback runs
/// on it and so does the message loop, and no other thread ever touches it. The cell starts
/// empty and is only written by the key thread itself, so there is no sharing and no lock.
struct Keys {
    hook: HHOOK,
    mapper: Mapper,
    altgr_ctrl_hidden: bool,
    clock: Instant,
}

thread_local! {
    static KEYS: RefCell<Option<Keys>> = const { RefCell::new(None) };
}

/// Runs `f` with the key thread's state, or `None` if it is gone or the borrow is taken. The
/// hook and the loop are the only callers, both on the key thread, so the borrow is never held
/// across a send; `try_borrow_mut` keeps a panic inside the hook from ending the program.
fn with_keys<R>(f: impl FnOnce(&mut Keys) -> R) -> Option<R> {
    KEYS.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: `lparam` is a pointer to a `KBDLLHOOKSTRUCT` Windows owns for the callback.
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != crate::input::OURS && handle(event) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// Returns true to hide the key from Windows.
fn handle(event: &KBDLLHOOKSTRUCT) -> bool {
    let down = event.flags & LLKHF_UP == 0;
    if event.scanCode == ALTGR_CTRL {
        return with_keys(|keys| {
            if down {
                keys.altgr_ctrl_hidden = keys.mapper.captures(key("RightAlt"));
            }
            keys.altgr_ctrl_hidden
        })
        .unwrap_or(false);
    }
    let Some(key) = Key::from_event(event.scanCode, event.flags & LLKHF_EXTENDED != 0, event.vkCode) else {
        return false;
    };
    let mut out = Vec::new();
    // The mapper is borrowed while it decides, and `deliver` sends after the borrow ends, so
    // `SendInput` can never re-enter the hook while the mapper is borrowed.
    let hide = with_keys(|keys| keys.mapper.event(key, down, event.time, &mut out)).unwrap_or(false);
    deliver(&out);
    hide
}

/// Sends what the mapper decided, and moves the mouse for the keys that do that.
fn deliver(out: &[Output]) {
    if out.iter().any(|output| matches!(output, Output::Mouse { .. })) {
        let scale = input::scale();
        let moved = with_keys(|keys| {
            let now = keys.clock.elapsed();
            let pointer = &mut keys.mapper.pointer;
            let was_active = pointer.is_active();
            let mut all = Move::default();
            for output in out {
                if let Output::Mouse { mouse, down } = *output {
                    let go = pointer.key(mouse, down, now, scale);
                    all = Move { x: all.x + go.x, y: all.y + go.y, wheel: all.wheel + go.wheel };
                }
            }
            (all, pointer.is_active() && !was_active)
        });
        if let Some((all, starts)) = moved {
            // Before the buttons, so a click lands where the cursor should be by now.
            input::go(all);
            if starts {
                unsafe { PostThreadMessageW(GetCurrentThreadId(), GLIDE, 0, 0) };
            }
        }
    }
    send(out);
}

/// Moves the cursor and scrolls until the last key for it is let go. Keys and commands are handled
/// as usual meanwhile. Returns false when the loop must end.
fn glide() -> bool {
    let is_active = || with_keys(|keys| keys.mapper.pointer.is_active()).unwrap_or(false);
    // The usual timer of Windows ticks 64 times a second, which looks rough. Before Windows 10
    // 1803 there is no better one, so then the wait below just ends by itself.
    let timer =
        unsafe { CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS) };
    let mut message = unsafe { zeroed::<MSG>() };
    let mut goes_on = true;
    while goes_on && is_active() {
        unsafe {
            // Negative means from now, in steps of 100 ns.
            let due = -TICK * 10_000;
            let ticks = !timer.is_null() && SetWaitableTimer(timer, &due, 0, None, null(), 0) != 0;
            let longest = if ticks { 100 } else { TICK as u32 };
            MsgWaitForMultipleObjectsEx(ticks as u32, &timer, longest, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            // This also runs the hook, for keys that came in.
            while goes_on && PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                // A key that was let go and pressed again meanwhile is already part of this glide.
                if message.message != GLIDE {
                    goes_on = command(message.message, message.lParam);
                }
            }
        }
        let scale = input::scale();
        let go = with_keys(|keys| keys.mapper.pointer.advance(keys.clock.elapsed(), scale)).unwrap_or_default();
        if !input::go(go) {
            // Another desktop is in front, such as the one that asks for permission. Windows doesn't
            // tell us there that a key is let go, so the cursor would never stop.
            let mut out = Vec::new();
            release_held(&mut out);
            deliver(&out);
        }
    }
    if !timer.is_null() {
        unsafe { CloseHandle(timer) };
    }
    goes_on
}

/// The extra Ctrl press that Windows adds before AltGr.
const ALTGR_CTRL: u32 = 0x21D;

/// Installs the hook on this thread, replacing any hook it already has. False if Windows
/// refuses; a remapper that silently does nothing is worse than a visible error.
fn install_hook() -> bool {
    with_keys(|keys| {
        if !keys.hook.is_null() {
            unsafe { UnhookWindowsHookEx(keys.hook) };
        }
        keys.hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0) };
        !keys.hook.is_null()
    })
    .unwrap_or(false)
}

fn remove_hook() {
    with_keys(|keys| {
        if !keys.hook.is_null() {
            unsafe { UnhookWindowsHookEx(keys.hook) };
            keys.hook = null_mut();
        }
    });
}

/// The whole "use this mapper" command: release everything held, swap in the new mapper, then
/// turn off a lit CapsLock that is now a function key, or the user would be stuck in capitals
/// with no key to turn them off. The old mapper drops with the swap.
fn use_mapper(mapper: Mapper) {
    let mut out = Vec::new();
    release_held(&mut out);
    let is_function = with_keys(|keys| {
        keys.mapper = mapper;
        keys.mapper.is_function(key("CapsLock"))
    })
    .unwrap_or(false);
    // The buttons are let go here. The new mapper's pointer moves nothing yet.
    send(&out);
    if is_function && caps_on() {
        let caps = key("CapsLock");
        send(&[Output::Key { key: caps, down: true }, Output::Key { key: caps, down: false }]);
    }
}

fn release_held(out: &mut Vec<Output>) {
    with_keys(|keys| keys.mapper.release_all(out));
}

fn reset() {
    let mut out = Vec::new();
    release_held(&mut out);
    deliver(&out);
    install_hook();
}

/// Whether CapsLock is lit right now.
fn caps_on() -> bool {
    // VK_CAPITAL is a typed VIRTUAL_KEY constant, so take it apart as a plain integer.
    unsafe { GetKeyState(VK_CAPITAL as VIRTUAL_KEY as i32) & 1 != 0 }
}

/// Handles one posted command. Returns false when the loop must end.
fn command(message: u32, lparam: LPARAM) -> bool {
    match message {
        USE_MAPPER => {
            use_mapper(unsafe { take_mapper_box(lparam) });
            true
        }
        RESET => {
            reset();
            true
        }
        GLIDE => glide(),
        STOP => false,
        _ => true,
    }
}

/// The key thread's entry point. It touches `PeekMessageW` so its queue exists, raises its own
/// priority, installs the hook and runs the loop, reporting failure back over `ready`. The
/// cleanup happens once after the loop, for every way out.
fn key_thread_main(ready: mpsc::Sender<Result<u32, String>>) {
    let thread = unsafe { GetCurrentThreadId() };
    // A thread gets its message queue when it first waits on messages, so touch PeekMessageW
    // before anything is posted to the queue.
    let mut message = unsafe { zeroed::<MSG>() };
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
    // `GetCurrentThread` is the right argument for `SetThreadPriority`; the priority is raised
    // so the hook is never the slow part.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    // The cursor is placed in real pixels, whatever the scaling of each screen is.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let keys = Keys { hook: null_mut(), mapper: Mapper::off(), altgr_ctrl_hidden: false, clock: Instant::now() };
    KEYS.with(|cell| cell.borrow_mut().replace(keys));
    // Tell `main` only once the hook is set: a remapper that silently does nothing is worse than
    // a visible error. The channel is used once at start, then dropped.
    let installed = install_hook();
    if ready.send(if installed { Ok(thread) } else { Err("The keyboard hook could not be installed.".into()) }).is_err()
        || !installed
    {
        // `main` is gone, or the hook is not set: nothing can wait for us.
        return;
    }
    run_loop();
    // Cleanup, once, for every way out of the loop: let go of held keys, remove the hook, and
    // free any mapper boxes still waiting in the queue.
    let mut out = Vec::new();
    release_held(&mut out);
    send(&out);
    remove_hook();
    while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        if message.message == USE_MAPPER {
            drop(unsafe { take_mapper_box(message.lParam) });
        }
    }
    KEYS.with(|cell| cell.borrow_mut().take());
}

/// The key thread's message loop. It blocks on the queue, without a timer while no mouse key is held.
fn run_loop() {
    let mut message = unsafe { zeroed::<MSG>() };
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if !command(message.message, message.lParam) {
            return;
        }
    }
}

/// Posts a command to the key thread. The mapper box is taken by the loop when it is delivered,
/// or taken back here when the post fails, so it is freed exactly once either way.
///
/// # Safety
/// `thread` must be the id of the live key thread; the box is transferred by value and must not
/// be used elsewhere.
pub unsafe fn post_use_mapper(thread: u32, mapper: Box<Mapper>) -> Result<(), Box<Mapper>> {
    // SAFETY: `Box::into_raw` gives the owned box to the message as a pointer; the loop takes it
    // back exactly once through `take_mapper_box`, and a failed post returns it here to be freed.
    let pointer = Box::into_raw(mapper);
    if unsafe { PostThreadMessageW(thread, USE_MAPPER, 0, pointer as LPARAM) } == 0 {
        // The post failed, so take the box back and free it here, exactly once.
        return Err(unsafe { Box::from_raw(pointer) });
    }
    Ok(())
}

/// Posts a command that carries no box. False if the post failed; the caller quits, because a
/// command lost this way can leave a held key stuck.
///
/// # Safety
/// `thread` must be the id of the live key thread.
pub unsafe fn post_command(thread: u32, message: u32) -> bool {
    unsafe { PostThreadMessageW(thread, message, 0, 0) != 0 }
}

/// Starts the key thread and reports its id back over a channel used once at start. Returns the
/// join handle and the id, or `None` if the thread could not be created, the hook could not be
/// set, or the thread failed to report.
///
/// # Safety
/// Must be called on the main thread, once, before any command is posted.
pub unsafe fn start() -> Option<(std::thread::JoinHandle<()>, u32)> {
    let (send, recv) = mpsc::channel();
    let thread = std::thread::Builder::new().spawn(move || key_thread_main(send)).ok()?;
    // Wait until the hook is set, so a command posted afterwards can never be lost and a hook
    // that failed is reported before `main` continues.
    match recv.recv() {
        Ok(Ok(id)) => Some((thread, id)),
        _ => None,
    }
}

/// True if this event should make the key thread reset. Only sleep resume (automatic), lock,
/// unlock and the two remote session connects qualify: a battery level change must do nothing,
/// or a function key the user is holding would drop.
pub fn should_reset(message: u32, detail: usize) -> bool {
    match message {
        WM_WTSSESSION_CHANGE => {
            detail == WTS_SESSION_LOCK as usize
                || detail == WTS_SESSION_UNLOCK as usize
                || detail == WTS_CONSOLE_CONNECT as usize
                || detail == WTS_REMOTE_CONNECT as usize
        }
        WM_POWERBROADCAST => detail == PBT_APMRESUMEAUTOMATIC as usize,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PBT_APMPOWERSTATUSCHANGE, PBT_APMQUERYSUSPEND, WM_DESTROY, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE,
        WTS_CONSOLE_CONNECT, WTS_REMOTE_CONNECT, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };

    /// Only the five listed events reset: lock, unlock, the two remote connects, and an
    /// automatic sleep resume. Everything else, above all a battery change, must do nothing.
    #[test]
    fn only_the_five_listed_events_reset() {
        assert!(should_reset(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK as usize));
        assert!(should_reset(WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK as usize));
        assert!(should_reset(WM_WTSSESSION_CHANGE, WTS_CONSOLE_CONNECT as usize));
        assert!(should_reset(WM_WTSSESSION_CHANGE, WTS_REMOTE_CONNECT as usize));
        assert!(should_reset(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize));
        assert!(!should_reset(WM_POWERBROADCAST, PBT_APMPOWERSTATUSCHANGE as usize));
        assert!(!should_reset(WM_POWERBROADCAST, PBT_APMQUERYSUSPEND as usize));
        assert!(!should_reset(WM_POWERBROADCAST, 0));
        assert!(!should_reset(WM_DESTROY, 0));
        assert!(!should_reset(WM_DESTROY, WTS_SESSION_LOCK as usize));
        assert!(!should_reset(0, 0));
    }
}
