//! The whole window: the bar at the top, then the keyboard and the panel that changes a key.

use crate::{bar, keyboard, model::Model, panel, theme};
use eframe::egui::{CentralPanel, Context, Frame, Margin, Panel, ScrollArea, Stroke, Ui};
use layerkey_core::keys::Key;

pub struct App {
    model: Model,
    /// The text on a key, in the keyboard language of this PC.
    label: fn(Key) -> String,
    /// "Add function key" was clicked, and the next key that is clicked becomes one.
    adding: bool,
    panel: panel::State,
}

impl App {
    pub fn new(ctx: &Context, model: Model, label: fn(Key) -> String) -> Self {
        theme::install(ctx);
        App { model, label, adding: false, panel: Default::default() }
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
            // In a low window, everything below the bar scrolls.
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                bar::error(ui, &self.model);
                bar::layers(ui, &mut self.model, self.label, &mut self.adding);
                keyboard::show(ui, &mut self.model, self.label, &mut self.adding);
                panel::show(ui, &mut self.model, self.label, self.adding, &mut self.panel);
            });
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
    use crate::record;
    use eframe::egui::{self, Modifiers, accesskit::Toggled};
    use egui_kittest::{Harness, kittest::NodeT, kittest::Queryable};
    use layerkey_core::keyboard::{Keyboard, Shape, Size};
    use layerkey_core::keys::{Action, key};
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
            // The panel's title can say the same as a tab, so all with the name are checked.
            for found in editor.get_all_by_label(name) {
                let rect = found.rect();
                assert!(rect.left() >= 0.0 && rect.right() <= 900.0, "{name}: {rect:?}");
            }
        }
        editor.snapshot("small-window");
    }

    fn click(editor: &mut Harness<'static, App>, name: &str) {
        editor.get_by_label(name).click();
        editor.run();
    }

    /// What the key does on the layer that is shown.
    fn does(editor: &Harness<'static, App>, id: &str) -> Option<Action> {
        editor.state().model.action(key(id))
    }

    fn action(text: &str) -> Option<Action> {
        Some(text.parse().unwrap())
    }

    /// Whether the button tells screen readers that it is on or chosen.
    fn is_on(editor: &Harness<'static, App>, name: &str) -> bool {
        editor.get_by_label(name).accesskit_node().toggled() == Some(Toggled::True)
    }

    #[test]
    fn a_shortcut_is_saved_once_when_its_key_is_chosen() {
        let (_kept, mut editor) = editor();
        let before = editor.state().model.profile().clone();
        click(&mut editor, "T");
        click(&mut editor, "Ctrl");
        click(&mut editor, "Shift");
        assert!(is_on(&editor, "Ctrl") && is_on(&editor, "Shift") && !is_on(&editor, "Alt"));
        assert_eq!(editor.state().model.profile(), &before, "no key is chosen yet");

        click(&mut editor, "Key: none");
        click(&mut editor, "Use A");
        assert_eq!(does(&editor, "T"), action("Ctrl+Shift+A"));
        assert!(editor.query_by_label("Use A").is_none(), "the popup closed");
        assert!(is_on(&editor, "Ctrl") && is_on(&editor, "Key: A"));

        click(&mut editor, "Undo");
        assert_eq!(editor.state().model.profile(), &before);
        assert!(!editor.state().model.can_undo(), "it was one step");
        assert!(!is_on(&editor, "Ctrl"));
    }

    #[test]
    fn a_shortcut_can_be_recorded() {
        let (_kept, mut editor) = editor();
        let before = editor.state().model.profile().clone();
        let press = |editor: &mut Harness<'static, App>, id: &str, down: bool| {
            record::tests::press(id, down);
            editor.run();
        };
        click(&mut editor, "T");
        click(&mut editor, "Record keys");
        editor.snapshot("panel-record");
        press(&mut editor, "LeftCtrl", true);
        assert_eq!(editor.state().model.profile(), &before, "more keys can follow");
        press(&mut editor, "F5", true);
        assert_eq!(does(&editor, "T"), action("Ctrl+F5"));
        press(&mut editor, "F5", false);
        press(&mut editor, "F6", true);
        assert_eq!(does(&editor, "T"), action("Ctrl+F5"), "it stopped listening");
        click(&mut editor, "Undo");
        assert_eq!(editor.state().model.profile(), &before, "it was one step");
    }

    #[test]
    fn recording_can_be_cancelled() {
        let (_kept, mut editor) = editor();
        let before = editor.state().model.profile().clone();
        for stop in ["Press the keys now", "Media", "Y", "+ Add function key", "Esc key", "another window"] {
            editor.state_mut().model.select(Some(key("T")));
            editor.run();
            click(&mut editor, "Record keys");
            match stop {
                "Esc key" => record::tests::press("Esc", true),
                "another window" => editor.input_mut().focused = false,
                name => editor.get_by_label(name).click(),
            }
            editor.run();
            // Still held back until Esc is let go.
            record::tests::press("Esc", false);
            editor.input_mut().focused = true;
            editor.run();
            record::tests::press("A", true);
            editor.run();
            assert_eq!(editor.state().model.profile(), &before, "{stop}");
            assert!(editor.query_by_label("Press the keys now").is_none(), "{stop}");
            if stop == "+ Add function key" {
                click(&mut editor, stop);
            }
            editor.state_mut().model.select(None);
            editor.run();
        }
    }

    #[test]
    fn a_modifier_can_be_turned_off() {
        let (_kept, mut editor) = editor();
        click(&mut editor, "4, does Alt F4");
        assert!(is_on(&editor, "Alt") && is_on(&editor, "Key: F4"));
        click(&mut editor, "Alt");
        assert_eq!(does(&editor, "4"), action("F4"));
        assert!(!is_on(&editor, "Alt"));
        click(&mut editor, "Win");
        assert_eq!(does(&editor, "4"), action("Win+F4"), "it is saved at once");
    }

    #[test]
    fn media_turn_off_and_clear_save() {
        let (_kept, mut editor) = editor();
        click(&mut editor, "T");
        click(&mut editor, "Ctrl");
        click(&mut editor, "Media");
        click(&mut editor, "Vol +");
        assert_eq!(does(&editor, "T"), action("VolumeUp"), "without modifiers");
        assert!(is_on(&editor, "Vol +") && !is_on(&editor, "Mute"));

        click(&mut editor, "Turn off");
        editor.get_by_label("This key does nothing while it is turned off.");
        click(&mut editor, "Turn off this key");
        assert_eq!(does(&editor, "T"), Some(Action::Off));
        editor.get_by_label("This key is turned off.");
        assert!(editor.query_by_label("Turn off this key").is_none());

        click(&mut editor, "Clear");
        assert_eq!(does(&editor, "T"), None);
        editor.get_by_label("Keeps its normal job");
        assert!(editor.get_by_label("Clear").accesskit_node().is_disabled());
    }

    #[test]
    fn the_panel_opens_at_the_tab_that_fits() {
        let (_kept, mut editor) = editor();
        click(&mut editor, "Space, does Play / Pause");
        assert!(is_on(&editor, "Media") && is_on(&editor, "Play / Pause"));
        editor.state_mut().model.set(key("T"), Some(Action::Off));
        editor.run();
        click(&mut editor, "T, does Off");
        assert!(is_on(&editor, "Turn off"));
        editor.get_by_label("This key is turned off.");
        click(&mut editor, "4, does Alt F4");
        assert!(is_on(&editor, "Key or shortcut"));
    }

    #[test]
    fn undo_changes_what_the_panel_shows() {
        let (_kept, mut editor) = editor();
        click(&mut editor, "4, does Alt F4");
        click(&mut editor, "Alt");
        click(&mut editor, "Undo");
        assert!(is_on(&editor, "Alt"));
        editor.get_by_label("Sends Alt F4");
        click(&mut editor, "Redo");
        assert!(!is_on(&editor, "Alt"));
        editor.get_by_label("Sends F4");

        click(&mut editor, "Media");
        click(&mut editor, "Mute");
        click(&mut editor, "Undo");
        assert!(is_on(&editor, "Key or shortcut") && is_on(&editor, "Key: F4"));
        click(&mut editor, "Redo");
        assert!(is_on(&editor, "Media") && is_on(&editor, "Mute"));
    }

    #[test]
    fn looking_around_changes_nothing() {
        let (_kept, mut editor) = editor();
        let before = editor.state().model.profile().clone();
        click(&mut editor, "4, does Alt F4");
        for name in ["Media", "Turn off", "Key or shortcut", "Key: F4"] {
            click(&mut editor, name);
        }
        editor.get_by_label("Use Number pad 1");
        editor.key_press(egui::Key::Escape);
        editor.run();
        assert!(editor.query_by_label("Use Number pad 1").is_none(), "Esc closes the popup");
        click(&mut editor, "T");
        click(&mut editor, "Space, does Play / Pause");
        assert_eq!(editor.state().model.profile(), &before);
        assert!(!editor.state().model.can_undo());
    }

    #[test]
    fn selecting_another_key_forgets_the_modifiers() {
        let (_kept, mut editor) = editor();
        click(&mut editor, "T");
        click(&mut editor, "Ctrl");
        click(&mut editor, "Y");
        assert!(!is_on(&editor, "Ctrl"));
        click(&mut editor, "T");
        assert!(!is_on(&editor, "Ctrl"));
        click(&mut editor, "Key: none");
        click(&mut editor, "Use A");
        assert_eq!(does(&editor, "T"), action("A"));
    }

    #[test]
    fn a_quick_press_can_be_chosen_and_the_function_key_removed() {
        let (_kept, mut editor) = editor();
        let tap = |editor: &Harness<'static, App>| editor.state().model.profile().function_keys[0].tap;
        click(&mut editor, "On its own: Nothing");
        assert!(is_on(&editor, "Nothing"));
        // Far down in the popup, so it has to scroll there first.
        editor.get_by_label("Use Left Shift").scroll_to_me();
        editor.run();
        click(&mut editor, "Use Left Shift");
        assert_eq!(tap(&editor), action("LeftShift"));
        click(&mut editor, "On its own: Shift");
        click(&mut editor, "Nothing");
        assert_eq!(tap(&editor), None);

        let before = editor.state().model.profile().clone();
        click(&mut editor, "Remove function key");
        assert!(editor.state().model.profile().function_keys.is_empty());
        editor.get_by_label("Click a key on the keyboard to change what it does.");
        click(&mut editor, "Undo");
        assert_eq!(editor.state().model.profile(), &before);
    }

    #[test]
    fn every_button_has_its_own_name() {
        let (_kept, mut editor) = editor();
        for opener in ["On its own: Nothing", "Key: none"] {
            click(&mut editor, opener);
            let mut names: Vec<String> = editor
                .get_all_by_role(egui::Role::Button)
                .filter_map(|button| button.accesskit_node().label())
                .collect();
            let count = names.len();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), count, "{names:?}");
            editor.key_press(egui::Key::Escape);
            editor.run();
            editor.state_mut().model.select(Some(key("T")));
            editor.run();
        }
    }

    #[test]
    fn the_panel_works_with_the_keyboard_alone() {
        let (_kept, mut editor) = editor();
        click(&mut editor, "T");
        let press = |editor: &mut Harness<'static, App>, name: &str, with: egui::Key| {
            editor.get_by_label(name).focus();
            editor.run();
            editor.key_press(with);
            editor.run();
        };
        press(&mut editor, "Ctrl", egui::Key::Space);
        press(&mut editor, "Key: none", egui::Key::Enter);
        press(&mut editor, "Use A", egui::Key::Space);
        assert_eq!(does(&editor, "T"), action("Ctrl+A"));
        assert!(editor.query_by_label("Use A").is_none(), "the popup closed");

        // From the key button, Tab leads into the popup.
        press(&mut editor, "Key: A", egui::Key::Enter);
        editor.get_by_label("Key: A").focus();
        editor.run();
        editor.key_press(egui::Key::Tab);
        editor.run();
        assert!(editor.get_by_label("Use Esc").accesskit_node().is_focused());
    }

    #[test]
    fn pictures_of_the_panel() {
        let (_kept, mut editor) = editor();
        editor.snapshot("panel-function-key");
        click(&mut editor, "4, does Alt F4");
        editor.snapshot("panel-shortcut");
        click(&mut editor, "Key: F4");
        editor.snapshot("panel-choose-key");
        editor.key_press(egui::Key::Escape);
        editor.run();
        click(&mut editor, "Space, does Play / Pause");
        editor.snapshot("panel-media");
        click(&mut editor, "Turn off");
        click(&mut editor, "Turn off this key");
        editor.snapshot("panel-off");
        click(&mut editor, "Undo");
        editor.set_size(egui::vec2(900.0, 620.0));
        editor.run();
        click(&mut editor, "4, does Alt F4");
        editor.snapshot("panel-small-window");
    }

    #[test]
    fn the_panel_scrolls_into_view_in_a_low_window() {
        let (_kept, mut editor) = editor();
        for id in ["RightAlt", "Tab", "RightCtrl", "Space", "RightShift"] {
            editor.state_mut().model.add_function_key(key(id));
        }
        editor.set_size(egui::vec2(900.0, 620.0));
        editor.run();
        assert!(editor.get_by_label("Remove function key").rect().bottom() > 620.0, "too low at first");
        editor.get_by_label("Remove function key").scroll_to_me();
        editor.run();
        assert!(editor.get_by_label("Remove function key").rect().bottom() <= 620.0);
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
