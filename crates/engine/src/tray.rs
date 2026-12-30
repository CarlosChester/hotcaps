//! The icon next to the clock, and its menu.

use hotcaps_core::store::Settings;
use hotcaps_core::windows::{set_starts_with_windows, starts_with_windows, wide};
use std::mem::{size_of, zeroed};
use std::ptr::null;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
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
            on: icon(1),
            off: icon(2),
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
        let tip = format!("HotCaps: {} ({state})", settings.profile);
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

/// An icon that the build script put into the program.
fn icon(id: usize) -> HICON {
    // Windows makes it smaller where needed.
    unsafe { LoadImageW(GetModuleHandleW(null()), id as *const u16, IMAGE_ICON, 32, 32, 0) }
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
        add(TOGGLE, "HotCaps is on", settings.on);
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
