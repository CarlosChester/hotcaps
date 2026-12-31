//! The part of HotCaps that is always running: the hidden window, the tray, the files, and the
//! key thread's start-up and quit. The hook and the mapper live on the key thread in `keys`;
//! this thread reads files, builds mappers and hands them over as boxed values through messages.
//! It has no timers. Windows wakes it for tray clicks, wake events and its own messages.
#![windows_subsystem = "windows"]

mod input;
mod keys;
mod protect;
mod tray;

use crate::keys::should_reset;
use hotcaps_core::mapper::Mapper;
use hotcaps_core::mouse::Pointer;
use hotcaps_core::profile::Profile;
use hotcaps_core::store::{Settings, Store};
use hotcaps_core::windows::{ENGINE_CLASS, RELOAD, set_starts_with_windows, start_sibling, wide};
use std::cell::RefCell;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use tray::Tray;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The main thread's state: the Store, the tray, and the key thread's handle and id. Nothing
/// that touches the hook lives here.
struct Engine {
    store: Store,
    tray: Tray,
    key_thread: std::thread::JoinHandle<()>,
    thread: u32,
}

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

fn main() {
    protect::keep_foreign_code_out();
    // The installer asks for this. It can't do it itself, because it can run as another user.
    if std::env::args().any(|option| option == "--start-with-windows") {
        let _ = set_starts_with_windows(true);
    }
    // Another instance is already running: hand the window to it and exit.
    let instance = unsafe {
        let class_name = wide(ENGINE_CLASS);
        if !FindWindowW(class_name.as_ptr(), null()).is_null() {
            let _ = start_sibling("hotcaps-editor.exe");
            return;
        }
        GetModuleHandleW(null())
    };

    // The Store comes first: a failure here has nothing to clean up, because the key thread
    // has not started yet.
    let Ok(store) = Store::open() else {
        unsafe {
            MessageBoxW(
                null_mut(),
                wide("HotCaps can't open its folder in %APPDATA%").as_ptr(),
                wide("HotCaps").as_ptr(),
                MB_ICONERROR,
            );
        }
        return;
    };

    // The hook must live on its own thread, so start it next: the main thread keeps the hidden
    // window, the tray and the Store, and never touches the hook itself. `start` reports only
    // once the hook is set, so a hook that could not be installed is a visible error, not a
    // remapper that silently does nothing.
    let Some((key_thread, thread)) = (unsafe { keys::start() }) else {
        unsafe {
            MessageBoxW(
                null_mut(),
                wide("HotCaps can't listen to the keyboard.").as_ptr(),
                wide("HotCaps").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
        return;
    };

    // Register the class and create the hidden window, then hand over the first mapper so the
    // key thread has something to work with before the first tray click.
    unsafe {
        let class_name = wide(ENGINE_CLASS);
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
        let tray = Tray::new(window);
        ENGINE.set(Some(Engine { store, tray, key_thread, thread }));
        with_engine(reload);

        let mut message = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
        // Every way out ends here. Wait for the key thread, so it can let go of held keys.
        if let Some(engine) = ENGINE.take() {
            engine.tray.remove();
            keys::post_command(engine.thread, keys::STOP);
            let _ = engine.key_thread.join();
        }
    }
}

/// The mapper the key thread should run now: the profile's mapper when the settings are on and
/// the profile reads, and the do-nothing mapper when the settings are off or the profile can't
/// be read. A pure function, so the choice is unit-tested.
fn mapper_for(settings: &Settings, profile: &Result<Profile, String>) -> Mapper {
    if settings.on
        && let Ok(profile) = profile
    {
        let mut mapper = Mapper::new(profile);
        mapper.pointer = Pointer::new(settings.mouse);
        return mapper;
    }
    Mapper::off()
}

/// Reads the settings and the active profile again, then hands a fresh mapper to the key thread.
/// Quits if the key thread is gone: a remapper that silently does nothing is worse.
fn reload(engine: &mut Engine) {
    let settings = engine.store.settings();
    let profile = engine.store.load(&settings.profile);
    let readable = profile.is_ok();
    engine.tray.show(&settings, readable);
    let mapper = Box::new(mapper_for(&settings, &profile));
    if unsafe { keys::post_use_mapper(engine.thread, mapper) }.is_err() {
        unsafe { PostQuitMessage(0) };
    }
}

/// Runs `f` on the engine, or returns `None` if it is in use. Windows can call `window_proc` again
/// while the tray icon is being changed, and a second borrow would end the program.
fn with_engine<R>(f: impl FnOnce(&mut Engine) -> R) -> Option<R> {
    ENGINE.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        RELOAD => {
            with_engine(reload);
            return 1;
        }
        tray::CLICK => tray_click(window, lparam as u32),
        // Key releases are lost while the PC sleeps or is locked: the key thread resets.
        // The event code arrives in `wparam`, not `lparam`.
        WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
            if should_reset(message, wparam) {
                with_engine(|engine| unsafe { keys::post_command(engine.thread, keys::RESET) });
            }
            return 1;
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {
            // Explorer restarted, and the tray is empty again.
            if with_engine(|engine| message == engine.tray.explorer_restarted) == Some(true) {
                with_engine(reload);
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
            let Some((names, mut settings)) = with_engine(|e| (e.store.names(), e.store.settings())) else { return };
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
            let _ = with_engine(|e| e.store.save_settings(&settings));
            with_engine(reload);
        }
        _ => {}
    }
}

fn open_editor() {
    let _ = start_sibling("hotcaps-editor.exe");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(on: bool) -> Settings {
        Settings { profile: "My 60%".to_string(), on, mouse: Default::default() }
    }

    #[test]
    fn on_and_readable_uses_the_profile() {
        let profile = Profile::from_json(r#"{"keyboard":{"size":"60%","shape":"ANSI"},"keys":{"A":"B"}}"#).unwrap();
        let mapper = mapper_for(&settings(true), &Ok(profile));
        assert!(mapper.captures(hotcaps_core::keys::key("A")));
    }

    #[test]
    fn off_changes_nothing() {
        let profile = Profile::from_json(r#"{"keyboard":{"size":"60%","shape":"ANSI"},"keys":{"A":"B"}}"#).unwrap();
        let mapper = mapper_for(&settings(false), &Ok(profile));
        assert!(!mapper.captures(hotcaps_core::keys::key("A")));
    }

    #[test]
    fn unreadable_changes_nothing() {
        let mapper = mapper_for(&settings(true), &Err("broken".to_string()));
        assert!(!mapper.captures(hotcaps_core::keys::key("A")));
    }
}
