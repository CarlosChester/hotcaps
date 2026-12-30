//! The window where people change what their keys do. It runs only while it is open.
#![windows_subsystem = "windows"]

mod app;
mod bar;
mod files;
mod keyboard;
mod model;
mod panel;
mod profiles;
mod record;
mod theme;

use eframe::{egui, egui_wgpu::WgpuSetup};
use hotcaps_core::store::Store;
use hotcaps_core::windows::{EDITOR_CLASS, EDITOR_TITLE, label, reload_engine, wide};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn main() {
    if already_open() {
        return;
    }
    // Without this message, a click on the tray icon would seem to do nothing.
    if let Err(error) = run() {
        let text = wide(&format!("HotCaps can't open its window.\n\n{error}"));
        unsafe { MessageBoxW(null_mut(), text.as_ptr(), wide(EDITOR_TITLE).as_ptr(), MB_ICONERROR) };
    }
}

/// Whether the editor is open already. Then its window comes to the front, because two editors
/// would write over each other's changes.
fn already_open() -> bool {
    unsafe {
        // Windows keeps the name until this program ends. Looking for the window alone isn't enough:
        // a double-click on the tray icon starts two editors before either has one.
        CreateMutexW(null(), 0, wide("HotCapsEditor").as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let window = FindWindowW(wide(EDITOR_CLASS).as_ptr(), wide(EDITOR_TITLE).as_ptr());
        if !window.is_null() {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
        true
    }
}

fn run() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png")).unwrap_or_default();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([900.0, 620.0])
        .with_icon(icon);
    let mut options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, ..Default::default() };
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = wgpu::Backends::DX12;
        // A keyboard picture doesn't need the fast graphics card of a laptop.
        setup.power_preference = wgpu::PowerPreference::LowPower;
        // By default it reserves memory in blocks that are meant for games.
        let describe = setup.device_descriptor.clone();
        setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..describe(adapter)
        });
    }
    eframe::run_native(
        EDITOR_TITLE,
        options,
        Box::new(|cc| {
            // If the engine isn't running, it reads the files when it starts.
            let notify = || {
                reload_engine();
            };
            let model = model::Model::open(Store::open()?, notify);
            Ok(Box::new(app::App::new(&cc.egui_ctx, model, label, files::WINDOWS)))
        }),
    )
}
