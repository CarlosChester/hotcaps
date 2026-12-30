//! The icon next to the clock, and its menu.

use layerkey_core::store::Settings;
use layerkey_core::windows::{set_starts_with_windows, starts_with_windows, wide};
use std::mem::{size_of, zeroed};
use std::ptr::null;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLICK: u32 = WM_APP + 2;

pub struct Tray {
    data: NOTIFYICONDATAW,
    on: HICON,
    off: HICON,
    pub explorer_restarted: u32,
}

impl Tray {
    pub fn new(window: HWND) -> Self {
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: CLICK,
            ..unsafe { zeroed() }
        };
        Tray {
            data,
            on: icon([0xD9, 0x50, 0x1E]),
            off: icon([0x7A, 0x82, 0x8B]),
            explorer_restarted: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
        }
    }

    pub fn show(&mut self, settings: &Settings, readable: bool) {
        let active = settings.on && readable;
        let state = match (readable, settings.on) {
            (false, _) => "can't read this profile",
            (_, true) => "on",
            (_, false) => "off",
        };
        self.data.hIcon = if active { self.on } else { self.off };
        self.data.szTip = [0; 128];
        let tip = format!("Layerkey: {} ({state})", settings.profile);
        for (to, from) in self.data.szTip[..127].iter_mut().zip(tip.encode_utf16()) {
            *to = from;
        }
        unsafe {
            if Shell_NotifyIconW(NIM_MODIFY, &self.data) == 0 {
                Shell_NotifyIconW(NIM_ADD, &self.data);
            }
        }
    }

    pub fn remove(&self) {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) };
    }
}

/// Draws a keycap with an up arrow.
fn icon(color: [u8; 3]) -> HICON {
    const N: i32 = 32;
    let mut pixels = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            // Distance into the rounded corner, if any.
            let (dx, dy) = ((8 - x).max(x - 23).max(0), (8 - y).max(y - 23).max(0));
            let inside = dx * dx + dy * dy <= 56;
            let arrow = (8..17).contains(&y) && (x - 16).abs() <= y - 8 || (17..25).contains(&y) && (x - 16).abs() <= 2;
            let [r, g, b] = if arrow { [255; 3] } else { color };
            pixels.extend(if inside { [b, g, r, 255] } else { [0; 4] });
        }
    }
    let mask = [0u8; (N * N / 8) as usize];
    unsafe { CreateIcon(std::ptr::null_mut(), N, N, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
}

pub enum Choice {
    Edit,
    Toggle,
    Profile(usize),
    Quit,
}

pub fn menu(window: HWND, names: &[String], settings: &Settings) -> Option<Choice> {
    const EDIT: usize = 1;
    const TOGGLE: usize = 2;
    const STARTUP: usize = 3;
    const QUIT: usize = 4;
    const PROFILES: usize = 100;
    unsafe {
        let menu = CreatePopupMenu();
        let add = |id: usize, text: &str, checked: bool| {
            let check = if checked { MF_CHECKED } else { 0 };
            // A lone & would underline the next letter.
            AppendMenuW(menu, MF_STRING | check, id, wide(&text.replace('&', "&&")).as_ptr());
        };
        let line = || AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let startup = starts_with_windows();
        add(EDIT, "Edit keys…", false);
        add(TOGGLE, "Layerkey is on", settings.on);
        line();
        for (i, name) in names.iter().enumerate() {
            add(PROFILES + i, name, *name == settings.profile);
        }
        line();
        add(STARTUP, "Start with Windows", startup);
        add(QUIT, "Quit", false);
        SetMenuDefaultItem(menu, EDIT as u32, 0);

        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        // Without this the menu stays open when the user clicks elsewhere.
        SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, 0, window, null()) as usize;
        DestroyMenu(menu);
        match chosen {
            EDIT => Some(Choice::Edit),
            TOGGLE => Some(Choice::Toggle),
            QUIT => Some(Choice::Quit),
            STARTUP => {
                let _ = set_starts_with_windows(!startup);
                None
            }
            i if i >= PROFILES => Some(Choice::Profile(i - PROFILES)),
            _ => None,
        }
    }
}
