//! Windows' own dialogs to open and save a profile file.

use layerkey_core::windows::wide;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

/// How the editor asks for a file. The tests answer without a dialog.
#[derive(Clone, Copy)]
pub struct Files {
    /// Asks which file to open.
    pub open: fn() -> Option<PathBuf>,
    /// Asks where to save a file, and suggests a name without an ending.
    pub save: fn(&str) -> Option<PathBuf>,
}

/// The dialogs of Windows. They wait until the user is done.
pub const WINDOWS: Files = Files { open, save };

fn open() -> Option<PathBuf> {
    ask("Import a profile", "", OFN_FILEMUSTEXIST, |dialog| unsafe { GetOpenFileNameW(dialog) })
}

fn save(name: &str) -> Option<PathBuf> {
    ask("Export this profile", name, OFN_OVERWRITEPROMPT, |dialog| unsafe { GetSaveFileNameW(dialog) })
}

/// Fills in what both dialogs share. Returns `None` if the user cancels.
fn ask(title: &str, name: &str, flags: u32, show: fn(*mut OPENFILENAMEW) -> i32) -> Option<PathBuf> {
    let (title, filter, ending) = (wide(title), wide("Layerkey profile (*.json)\0*.json\0"), wide("json"));
    // Windows writes the chosen path over the suggested name.
    let mut path = wide(name);
    path.resize(32_768, 0);
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        // The editor can't be clicked while the dialog is open.
        hwndOwner: unsafe { GetActiveWindow() },
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        lpstrDefExt: ending.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | flags,
        ..Default::default()
    };
    if show(&mut dialog) == 0 {
        return None;
    }
    let end = path.iter().position(|letter| *letter == 0)?;
    Some(OsString::from_wide(&path[..end]).into())
}
