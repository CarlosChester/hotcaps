//! The whole window: the bar at the top, and the keyboard below it.

use crate::{bar, keyboard, model::Model, theme};
use eframe::egui::{CentralPanel, Context, Frame, Margin, Panel, Stroke, Ui};
use layerkey_core::keys::Key;

pub struct App {
    model: Model,
    /// The text on a key, in the keyboard language of this PC.
    label: fn(Key) -> String,
    /// "Add function key" was clicked, and the next key that is clicked becomes one.
    adding: bool,
}

impl App {
    pub fn new(ctx: &Context, model: Model, label: fn(Key) -> String) -> Self {
        theme::install(ctx);
        App { model, label, adding: false }
    }

    fn show(&mut self, ui: &mut Ui) {
        let bar = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::LINE))
            .inner_margin(Margin::symmetric(28, 0));
        Panel::top("bar").exact_size(60.0).frame(bar).show(ui, |ui| {
            bar::top(ui, &mut self.model);
        });
        CentralPanel::default().show(ui, |ui| {
            bar::error(ui, &self.model);
            bar::layers(ui, &mut self.model, self.label, &mut self.adding);
            keyboard::show(ui, &mut self.model, self.label, &mut self.adding);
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
    use crate::model::Layer;
    use crate::model::tests::{TempDir, store, temp};
    use eframe::egui::{self, Modifiers};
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
            .with_theme(egui::Theme::Light)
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
    fn changes_can_be_undone() {
        let (_kept, mut editor) = editor();
        let before = editor.state().model.profile().clone();
        editor.state_mut().model.set(key("T"), Some("Alt+F4".parse().unwrap()));
        editor.run();
        let after = editor.state().model.profile().clone();
        editor.get_by_label("Undo").click();
        editor.run();
        assert_eq!(editor.state().model.profile(), &before);
        editor.get_by_label("Redo").click();
        editor.run();
        assert_eq!(editor.state().model.profile(), &after);
        editor.key_press_modifiers(Modifiers::COMMAND, egui::Key::Z);
        editor.run();
        assert_eq!(editor.state().model.profile(), &before);
        editor.key_press_modifiers(Modifiers::COMMAND, egui::Key::Y);
        editor.run();
        assert_eq!(editor.state().model.profile(), &after);
    }

    #[test]
    fn the_keyboard_can_be_changed() {
        let (_kept, mut editor) = editor();
        editor.get_by_label("Keyboard: 60%, ANSI (US)").click();
        editor.run();
        editor.snapshot("keyboard-menu");
        editor.get_by_label("75%").click();
        editor.run();
        editor.get_by_label("Keyboard: 75%, ANSI (US)").click();
        editor.run();
        editor.get_by_label("ISO (Europe)").click();
        editor.run();
        assert_eq!(editor.state().model.profile().keyboard, Keyboard { size: Size::P75, shape: Shape::Iso });
    }

    #[test]
    fn the_switch_turns_layerkey_off_and_on() {
        let (_kept, mut editor) = editor();
        editor.get_by_label("Layerkey is on").click();
        editor.run();
        assert!(!editor.state().model.settings().on);
        editor.snapshot("switched-off");
        editor.get_by_label("Layerkey is off").click();
        editor.run();
        assert!(editor.state().model.settings().on);
    }

    #[test]
    fn a_function_key_is_added_by_clicking_it() {
        let (_kept, mut editor) = editor();
        editor.get_by_label("Normal keys").click();
        editor.run();
        assert_eq!(editor.state().model.layer(), Layer::Normal);
        editor.snapshot("normal-keys");

        editor.get_by_label("+ Add function key").click();
        editor.run();
        editor.snapshot("adding");
        editor.key_press(egui::Key::Escape);
        editor.run();
        editor.get_by_label("Right Alt").click();
        editor.run();
        assert_eq!(editor.state().model.profile().function_keys.len(), 1, "Esc cancels");
        assert_eq!(editor.state().model.selected(), Some(key("RightAlt")));

        editor.get_by_label("+ Add function key").click();
        editor.run();
        editor.get_by_label("Right Alt").click();
        editor.run();
        assert_eq!(editor.state().model.layer(), Layer::Function(1));
        editor.snapshot("two-function-keys");
        editor.get_by_label("Hold Caps Lock").click();
        editor.run();
        assert_eq!(editor.state().model.layer(), Layer::Function(0));
    }

    #[test]
    fn a_broken_profile_is_explained() {
        let (kept, mut editor) = editor();
        std::fs::write(kept.0.path().join("profiles").join("Broken.json"), "not a profile").unwrap();
        editor.state_mut().model.open_profile("Broken");
        editor.run();
        editor.get_by_label_contains("This profile can't be read");
        editor.snapshot("error");
    }

    /// Everything still fits in the smallest window, even with many function keys.
    #[test]
    fn a_small_window_shows_everything() {
        let (_kept, mut editor) = editor();
        for id in ["RightAlt", "Tab", "RightCtrl", "Space", "RightShift"] {
            editor.state_mut().model.add_function_key(key(id));
        }
        editor.set_size(egui::vec2(900.0, 620.0));
        editor.run();
        for name in ["Hold Caps Lock", "Hold Right Shift", "+ Add function key", "Undo", "Layerkey is on"] {
            let rect = editor.get_by_label(name).rect();
            assert!(rect.left() >= 0.0 && rect.right() <= 900.0, "{name}: {rect:?}");
        }
        editor.snapshot("small-window");
    }

    #[test]
    fn every_keyboard_fits() {
        let (_kept, mut editor) = editor();
        for size in Size::ALL {
            for shape in Shape::ALL {
                editor.state_mut().model.set_keyboard(Keyboard { size, shape });
                editor.run();
                for key in editor.get_all_by_role(egui::Role::Button) {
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
