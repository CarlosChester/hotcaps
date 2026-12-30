//! The part of Layerkey that is always running: a keyboard hook and a tray icon.
//! It has no timers. Windows wakes it for key events and tray clicks.
#![windows_subsystem = "windows"]

mod tray;

use layerkey_core::keys::{EXTENDED, Key, key};
use layerkey_core::mapper::{Mapper, Output};
use layerkey_core::store::Store;
use layerkey_core::windows::{ENGINE_CLASS, RELOAD, start_sibling, wide};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Marks the keys we send, so the hook lets them through.
const OURS: usize = 0x4C4B_4559;
/// The extra Ctrl press that Windows adds before AltGr.
const ALTGR_CTRL: u32 = 0x21D;

struct Engine {
    store: Store,
    mapper: Mapper,
    hook: HHOOK,
    tray: tray::Tray,
    altgr_ctrl_hidden: bool,
}

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

/// Runs `f` on the engine. Never send keys inside `f`: Windows may call the hook again.
fn with<R>(f: impl FnOnce(&mut Engine) -> R) -> Option<R> {
    ENGINE.with(|e| e.try_borrow_mut().ok()?.as_mut().map(f))
}

fn main() {
    unsafe {
        let class_name = wide(ENGINE_CLASS);
        if !FindWindowW(class_name.as_ptr(), null()).is_null() {
            // Already running, so opening it again means "show me the editor".
            let _ = start_sibling("layerkey-editor.exe");
            return;
        }
        let Ok(store) = Store::open() else {
            let text = wide("Layerkey can't open its folder in %APPDATA%.");
            MessageBoxW(null_mut(), text.as_ptr(), wide("Layerkey").as_ptr(), MB_ICONERROR);
            return;
        };
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&class);
        // Hidden, but a real window: only those hear about sign-in and Explorer restarts.
        let window =
            CreateWindowExW(0, class_name.as_ptr(), null(), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
        WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        let tray = tray::Tray::new(window);
        ENGINE.set(Some(Engine { store, mapper: Mapper::off(), hook: null_mut(), tray, altgr_ctrl_hidden: false }));
        install_hook();
        reload();

        let mut message = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

/// Windows can drop a hook during sleep, so this also runs on wake and sign-in.
fn install_hook() {
    with(|e| unsafe {
        if !e.hook.is_null() {
            UnhookWindowsHookEx(e.hook);
        }
        e.hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0);
    });
}

fn release_all() {
    let mut out = Vec::new();
    with(|e| e.mapper.release_all(&mut out));
    send(&out);
}

/// Reads the settings and the active profile again.
fn reload() {
    release_all();
    let caps_is_function = with(|e| {
        let settings = e.store.settings();
        let profile = e.store.load(&settings.profile);
        e.mapper = match &profile {
            Ok(profile) if settings.on => Mapper::new(profile),
            _ => Mapper::off(),
        };
        e.tray.show(&settings, profile.is_ok());
        e.mapper.is_function(key("CapsLock"))
    });
    // Otherwise the user would be stuck in capitals, with no key to turn them off.
    if caps_is_function == Some(true) && unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0 {
        let caps = key("CapsLock");
        send(&[Output { key: caps, down: true }, Output { key: caps, down: false }]);
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != OURS && handle(event) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// Returns true to hide the key from Windows.
fn handle(event: &KBDLLHOOKSTRUCT) -> bool {
    let down = event.flags & LLKHF_UP == 0;
    if event.scanCode == ALTGR_CTRL {
        return with(|e| {
            if down {
                e.altgr_ctrl_hidden = e.mapper.captures(key("RightAlt"));
            }
            e.altgr_ctrl_hidden
        })
        .unwrap_or(false);
    }
    let Some(key) = Key::from_event(event.scanCode, event.flags & LLKHF_EXTENDED != 0, event.vkCode) else {
        return false;
    };
    let mut out = Vec::new();
    let hide = with(|e| e.mapper.event(key, down, event.time, &mut out)).unwrap_or(false);
    send(&out);
    hide
}

fn send(keys: &[Output]) {
    if keys.is_empty() {
        return;
    }
    // Letters and punctuation follow the keyboard language of the app in front.
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), null_mut())) };
    let inputs: Vec<INPUT> = keys.iter().map(|o| input(o, layout)).collect();
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
}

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

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        RELOAD => reload(),
        tray::CLICK => tray_click(window, lparam as u32),
        // Key releases are lost while the PC sleeps or is locked.
        WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
            release_all();
            install_hook();
            return 1;
        }
        WM_DESTROY => {
            release_all();
            with(|e| {
                unsafe { UnhookWindowsHookEx(e.hook) };
                e.tray.remove();
            });
            unsafe { PostQuitMessage(0) };
        }
        _ => {
            // Explorer restarted, and the tray is empty again.
            if with(|e| message == e.tray.explorer_restarted) == Some(true) {
                reload();
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
    }
    0
}

fn tray_click(window: HWND, event: u32) {
    match event {
        WM_LBUTTONUP => open_editor(),
        WM_RBUTTONUP => {
            let Some((names, mut settings)) = with(|e| (e.store.names(), e.store.settings())) else { return };
            match tray::menu(window, &names, &settings) {
                Some(tray::Choice::Edit) => return open_editor(),
                Some(tray::Choice::Toggle) => settings.on = !settings.on,
                Some(tray::Choice::Profile(i)) => settings.profile = names[i].clone(),
                Some(tray::Choice::Quit) => {
                    unsafe { DestroyWindow(window) };
                    return;
                }
                None => return,
            }
            let _ = with(|e| e.store.save_settings(&settings));
            reload();
        }
        _ => {}
    }
}

fn open_editor() {
    let _ = start_sibling("layerkey-editor.exe");
}
