//! Sending keys and moving the mouse, and turning a posted mapper box back into a `Mapper`. Shared by the key
//! thread's hook path and its command path, and by nothing else: only the key thread sends
//! keys, so only it needs this.

use hotcaps_core::keys::{EXTENDED, Key};
use hotcaps_core::mapper::{Mapper, Output};
use hotcaps_core::mouse::{Mouse, Move};
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{LPARAM, POINT};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA,
};

/// Marks the keys we send, so the hook lets them through.
pub const OURS: usize = 0x4843_4150;

/// Builds one `INPUT` for a key, following the keyboard language of the app in front.
fn key_input(key: Key, down: bool, layout: HKL) -> INPUT {
    let info = key.info();
    let (mut vk, mut scan) = (info.vk, info.scan & 0xFF);
    unsafe {
        if vk == 0 {
            vk = MapVirtualKeyExW(scan as u32, MAPVK_VSC_TO_VK_EX, layout) as u16;
        } else if (b'A' as u16..=b'Z' as u16).contains(&vk) {
            scan = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, layout) as u16;
        }
    }
    let mut flags = 0;
    if info.scan & EXTENDED != 0 {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } },
    }
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: x, dy: y, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: OURS },
        },
    }
}

/// Builds the press or release of a mouse button. `None` for what moves and scrolls.
fn button_input(mouse: Mouse, down: bool) -> Option<INPUT> {
    // Windows swaps the buttons of left-handed people once more, and a click must stay a click.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (press, release) = match mouse {
        Mouse::LeftClick if !swapped => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        Mouse::RightClick if swapped => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        Mouse::LeftClick | Mouse::RightClick => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        Mouse::MiddleClick => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => return None,
    };
    Some(mouse_input(if down { press } else { release }, 0, 0, 0))
}

fn cursor() -> Option<POINT> {
    let mut at = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut at) } != 0).then_some(at)
}

/// The scaling of the screen the cursor is on: 1.5 for 150%.
pub fn scale() -> f64 {
    let (mut x, mut y) = (0, 0);
    let monitor = unsafe { MonitorFromPoint(cursor().unwrap_or_default(), MONITOR_DEFAULTTONEAREST) };
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } == 0 { f64::from(x) / 96.0 } else { 1.0 }
}

/// Moves the cursor and turns the wheel. False if Windows doesn't allow it now, as while it asks
/// for an administrator's permission.
pub fn go(go: Move) -> bool {
    let mut inputs = Vec::new();
    if (go.x, go.y) != (0, 0) {
        let Some(at) = cursor() else { return false };
        // An exact place, because Windows would speed up a relative move. The place is a part of
        // all screens together, in 65536 steps, and rounding up makes Windows arrive at the same pixel.
        let place = |at: i32, by: i32, start, size| {
            let (start, size) = unsafe { (GetSystemMetrics(start), GetSystemMetrics(size).max(1)) };
            let pixel = i64::from((at + by - start).clamp(0, size - 1));
            ((pixel * 65536 + i64::from(size) - 1) / i64::from(size)) as i32
        };
        let x = place(at.x, go.x, SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN);
        let y = place(at.y, go.y, SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN);
        inputs.push(mouse_input(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, x, y, 0));
    }
    if go.wheel != 0 {
        inputs.push(mouse_input(MOUSEEVENTF_WHEEL, 0, 0, go.wheel * WHEEL_DELTA as i32));
    }
    send_inputs(&inputs)
}

fn send_inputs(inputs: &[INPUT]) -> bool {
    inputs.is_empty()
        || unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) } == inputs.len() as u32
}

/// Sends the keys and mouse buttons, marked as ours. Never call while the mapper is borrowed: `SendInput` can
/// make Windows call the hook again, and the mapper would be borrowed twice.
pub fn send(outputs: &[Output]) {
    if outputs.is_empty() {
        return;
    }
    // Letters and punctuation follow the keyboard language of the app in front.
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), null_mut())) };
    let input = |output: &Output| match *output {
        Output::Key { key, down } => Some(key_input(key, down, layout)),
        Output::Mouse { mouse, down } => button_input(mouse, down),
    };
    send_inputs(&outputs.iter().filter_map(input).collect::<Vec<INPUT>>());
}

/// Turns a LPARAM back into a mapper, for the key thread's own use.
///
/// The pointer came from `Box::into_raw` on the main thread and was posted once; this message is
/// delivered once, so rebuilding the box here takes it exactly once.
///
/// # Safety
/// `pointer` must be a pointer returned by `Box::into_raw` on a `Box<Mapper>` that was posted
/// through a message and not consumed anywhere else.
pub unsafe fn take_mapper_box(pointer: LPARAM) -> Mapper {
    // SAFETY: the pointer came from `Box::into_raw` on a `Box<Mapper>` posted through the
    // message, and each posted box is delivered exactly once, so this takes it exactly once.
    *unsafe { Box::from_raw(pointer as *mut Mapper) }
}
