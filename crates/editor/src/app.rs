//! The whole window: the bar at the top, and the keyboard below it.

use crate::theme;
use eframe::egui::{Align, CentralPanel, Context, Frame, Layout, Margin, Panel, RichText, Stroke, Ui};

pub struct App {}

impl App {
    pub fn new(ctx: &Context) -> Self {
        theme::install(ctx);
        App {}
    }

    fn show(&mut self, ui: &mut Ui) {
        let bar = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::LINE))
            .inner_margin(Margin::symmetric(28, 0));
        Panel::top("bar").exact_size(60.0).frame(bar).show(ui, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new("Layerkey").font(theme::semibold(16.0)));
            });
        });
        CentralPanel::default().show(ui, |_ui| {});
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    /// The editor in a window that exists only in memory.
    fn editor() -> Harness<'static, App> {
        Harness::builder()
            .with_size([1280.0, 800.0])
            .with_theme(eframe::egui::Theme::Light)
            .wgpu()
            .build_eframe(|cc| App::new(&cc.egui_ctx))
    }

    #[test]
    fn the_window_opens() {
        let mut editor = editor();
        editor.run();
        editor.get_by_label("Layerkey");
        editor.snapshot("window");
    }
}
