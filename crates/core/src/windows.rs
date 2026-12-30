//! The few Windows calls that the engine and the editor share.

use crate::keys::{Group, Key};
use std::{env, io, path::PathBuf, process::Command, ptr::null};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};

pub const ENGINE_CLASS: &str = "LayerkeyEngine";
pub const EDITOR_TITLE: &str = "Layerkey";
/// The name that the window library gives its windows.
pub const EDITOR_CLASS: &str = "Window Class";
/// Tells the engine that a file changed.
pub const RELOAD: u32 = WM_APP + 1;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Asks the engine to read its files again. Returns false if it isn't running.
pub fn reload_engine() -> bool {
    unsafe {
        let window = FindWindowW(wide(ENGINE_CLASS).as_ptr(), null());
        !window.is_null() && PostMessageW(window, RELOAD, 0, 0) != 0
    }
}

/// Starts a program that sits next to this one.
pub fn start_sibling(name: &str) -> io::Result<()> {
    Command::new(sibling(name)?).spawn().map(drop)
}
fn sibling(name: &str) -> io::Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name(name))
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Layerkey";

pub fn starts_with_windows() -> bool {
    let (path, value) = (wide(RUN), wide(VALUE));
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    found == 0
}

pub fn set_starts_with_windows(on: bool) -> io::Result<()> {
    let (path, value) = (wide(RUN), wide(VALUE));
    let error = unsafe {
        if on {
            let command = wide(&format!("\"{}\"", sibling("layerkey.exe")?.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                command.len() as u32 * 2,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, path.as_ptr(), value.as_ptr())
        }
    };
    if error == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(error as i32)) }
}

/// The text on a physical key in the user's keyboard language.
pub fn label(key: Key) -> String {
    let info = key.info();
    if info.group == Group::Main && info.label.chars().count() == 1 {
        let letter = unsafe {
            let layout = GetKeyboardLayout(0);
            let vk = MapVirtualKeyExW(info.scan as u32, MAPVK_VSC_TO_VK_EX, layout);
            // The top bit marks an accent key.
            char::from_u32(MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, layout) & 0x7FFF_FFFF)
        };
        if let Some(letter) = letter.filter(|c| !c.is_control() && !c.is_whitespace()) {
            return letter.to_uppercase().collect();
        }
    }
    info.label.into()
}
