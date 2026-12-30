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

use eframe::egui;
use layerkey_core::store::Store;
use layerkey_core::windows::{EDITOR_TITLE, label, reload_engine};

fn main() -> eframe::Result {
    let viewport =
        egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_min_inner_size([900.0, 620.0]);
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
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
