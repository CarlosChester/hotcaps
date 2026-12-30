//! The whole window: the bar at the top, and the keyboard below it.

use crate::{keyboard, model::Model, theme};
use eframe::egui::{Align, CentralPanel, Context, Frame, Layout, Margin, Panel, RichText, Stroke, Ui};
use layerkey_core::keys::Key;

pub struct App {
    model: Model,
    /// The text on a key, in the keyboard language of this PC.
    label: fn(Key) -> String,
}

impl App {
    pub fn new(ctx: &Context, model: Model, label: fn(Key) -> String) -> Self {
        theme::install(ctx);
        App { model, label }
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
        CentralPanel::default().show(ui, |ui| {
            ui.add_space(24.0);
            keyboard::show(ui, &mut self.model, self.label);
        });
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
    use crate::model::tests::{TempDir, store, temp};
    use egui_kittest::{Harness, kittest::Queryable};
    use layerkey_core::keyboard::{Keyboard, Shape, Size};
    use layerkey_core::keys::key;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// Windows' software renderer crashes when several windows draw at once, so tests take turns.
    static DRAWING: Mutex<()> = Mutex::new(());

    /// The editor in a window that exists only in memory, with the starter profile in a temporary
    /// folder. The labels don't depend on the keyboard language of the PC.
    fn editor() -> ((TempDir, MutexGuard<'static, ()>), Harness<'static, App>) {
        let turn = DRAWING.lock().unwrap_or_else(PoisonError::into_inner);
        let temp = temp();
        let model = Model::open(store(&temp), || {});
        let editor = Harness::builder()
            .with_size([1280.0, 800.0])
            .with_theme(eframe::egui::Theme::Light)
            .wgpu()
            .build_eframe(|cc| App::new(&cc.egui_ctx, model, |key| key.info().label.into()));
        ((temp, turn), editor)
    }

    #[test]
    fn the_window_opens() {
        let (_kept, mut editor) = editor();
        editor.run();
        editor.get_by_label("Layerkey");
        editor.snapshot("window");
    }

    #[test]
    fn clicking_a_key_selects_it() {
        let (_kept, mut editor) = editor();
        editor.get_by_label("W, does ↑").click();
        editor.run();
        assert_eq!(editor.state().model.selected(), Some(key("W")));
        editor.snapshot("selected");
        editor.get_by_label("W, does ↑").click();
        editor.run();
        assert_eq!(editor.state().model.selected(), None);
    }

    #[test]
    fn the_held_key_and_fn_cant_be_selected() {
        let (_kept, mut editor) = editor();
        editor.state_mut().model.set_keyboard(Keyboard { size: Size::P65, shape: Shape::Ansi });
        editor.run();
        for name in ["Caps Lock, held", "Fn"] {
            editor.get_by_label(name).click();
            editor.run();
            assert_eq!(editor.state().model.selected(), None, "{name}");
        }
    }

    #[test]
    fn every_keyboard_fits() {
        let (_kept, mut editor) = editor();
        for size in Size::ALL {
            for shape in Shape::ALL {
                editor.state_mut().model.set_keyboard(Keyboard { size, shape });
                editor.run();
                for key in editor.get_all_by_role(eframe::egui::Role::Button) {
                    let rect = key.rect();
                    assert!(rect.left() >= 24.0 && rect.right() <= 1256.0, "{size:?} {shape:?}: {rect:?}");
                }
                if shape == Shape::Ansi || matches!(size, Size::Full | Size::P60) {
                    editor.snapshot(format!("keyboard-{size:?}-{shape:?}").to_lowercase());
                }
            }
        }
    }
}
