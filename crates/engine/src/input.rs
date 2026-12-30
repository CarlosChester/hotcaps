//! Sending keys, and turning a posted mapper box back into a `Mapper`. Shared by the key
//! thread's hook path and its command path, and by nothing else: only the key thread sends
//! keys, so only it needs this.

use layerkey_core::keys::EXTENDED;
use layerkey_core::mapper::{Mapper, Output};
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Marks the keys we send, so the hook lets them through.
pub const OURS: usize = 0x4C4B_4559;

/// Builds one `INPUT` from an `Output`, following the keyboard language of the app in front.
fn input(output: &Output, layout: HKL) -> INPUT {
    let info = output.key.info();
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
    if !output.down {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } },
    }
}

/// Sends the keys, marked as ours. Never call while the mapper is borrowed: `SendInput` can
/// make Windows call the hook again, and the mapper would be borrowed twice.
pub fn send(keys: &[Output]) {
    if keys.is_empty() {
        return;
    }
    // Letters and punctuation follow the keyboard language of the app in front.
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), null_mut())) };
    let inputs: Vec<INPUT> = keys.iter().map(|o| input(o, layout)).collect();
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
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
