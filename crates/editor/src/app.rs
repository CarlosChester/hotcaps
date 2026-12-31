//! The whole window: the bar at the top, then the keyboard and the panel that changes a key.

use crate::{bar, files::Files, keyboard, model::Model, panel, profiles, theme};
use eframe::egui::{CentralPanel, Context, Event, Frame, Margin, Panel, ScrollArea, Stroke, Ui};
use hotcaps_core::keys::Key;

pub struct App {
    model: Model,
    /// The text on a key, in the keyboard language of this PC.
    label: fn(Key) -> String,
    /// "Add function key" was clicked, and the next key that is clicked becomes one.
    adding: bool,
    panel: panel::State,
    profiles: profiles::State,
}

impl App {
    pub fn new(ctx: &Context, model: Model, label: fn(Key) -> String, files: Files) -> Self {
        theme::install(ctx);
        App { model, label, adding: false, panel: Default::default(), profiles: profiles::State::new(files) }
    }

    fn show(&mut self, ui: &mut Ui) {
        // The tray menu can have changed the settings while another window had the focus.
        if ui.input(|input| input.events.contains(&Event::WindowFocused(true))) && self.model.refresh() {
            self.adding = false;
            self.panel.stop_recording();
            self.profiles.close();
        }
        let bar = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::LINE))
            .inner_margin(Margin::symmetric(28, 0));
        let in_dialog = self.profiles.is_open();
        let mut command = None;
        Panel::top("bar").exact_size(60.0).frame(bar).show(ui, |ui| {
            command = bar::top(ui, &mut self.model, in_dialog);
        });
        CentralPanel::default().show(ui, |ui| {
            // In a low window, everything below the bar scrolls.
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                bar::error(ui, &self.model);
                // Of a profile that can't be read, there is only the picture of a keyboard.
                if self.model.broken() {
                    ui.add_space(24.0);
                    keyboard::show(ui, &mut self.model, self.label, &mut self.adding);
                    return;
                }
                bar::layers(ui, &mut self.model, self.label, &mut self.adding);
                keyboard::show(ui, &mut self.model, self.label, &mut self.adding);
                panel::show(ui, &mut self.model, self.label, self.adding, &mut self.panel);
            });
        });
        // A new dialog is first drawn in the next frame, so the key or click that asked for it
        // doesn't also act inside it.
        self.profiles.show(ui.ctx(), &mut self.model, self.label);
        if let Some(command) = command {
            self.adding = false;
            // A recording would swallow what is typed into a dialog, ours or one of Windows.
            self.panel.stop_recording();
            self.profiles.run(ui.ctx(), &mut self.model, command);
        }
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
    use hotcaps_core::keyboard::{Keyboard, Shape, Size};
    use hotcaps_core::keys::{Action, key};
    use hotcaps_core::mouse::{MouseSettings, Speed, Step};
    use hotcaps_core::profile::{FunctionKey, Profile};
    use hotcaps_core::store::Settings;
    use std::cell::{Cell, RefCell};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// Windows' software renderer crashes when several windows draw at once, so tests take turns.
    static DRAWING: Mutex<()> = Mutex::new(());

    // What the dialogs of Windows would answer, and what the engine was told. Each test has its own.
    thread_local! {
        static OPEN: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
        static SAVE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
        static SUGGESTED: RefCell<String> = const { RefCell::new(String::new()) };
        static NOTICES: Cell<usize> = const { Cell::new(0) };
    }

    /// Answers without showing a dialog.
    const FILES: Files = Files {
        open: || OPEN.with_borrow(Clone::clone),
        save: |name| {
            SUGGESTED.set(name.into());
            SAVE.with_borrow(Clone::clone)
        },
    };

    fn notices() -> usize {
        NOTICES.get()
    }

    /// The editor in a window that exists only in memory, with the starter profile in a temporary
    /// folder. The labels don't depend on the keyboard language of the PC.
    fn editor() -> ((TempDir, MutexGuard<'static, ()>), Harness<'static, App>) {
        let turn = DRAWING.lock().unwrap_or_else(PoisonError::into_inner);
        let temp = temp();
        let model = Model::open(store(&temp), || NOTICES.set(NOTICES.get() + 1));
        let editor = Harness::builder()
            .with_size([1280.0, 800.0])
            .with_theme(egui::Theme::Light)
            // A dialog takes a few frames: it is measured, placed, and its first control gets the focus.
            .with_max_steps(12)
            .wgpu()
            .build_eframe(|cc| App::new(&cc.egui_ctx, model, |key| key.info().label.into(), FILES));
        ((temp, turn), editor)
    }

    #[test]
    fn the_window_opens() {
        let (_kept, mut editor) = editor();
        editor.run();
        editor.get_by_label("HotCaps");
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
    fn the_switch_turns_hotcaps_off_and_on() {
        let (_kept, mut editor) = editor();
        editor.get_by_label("HotCaps is on").click();
        editor.run();
        assert!(!editor.state().model.settings().on);
        editor.snapshot("switched-off");
        editor.get_by_label("HotCaps is off").click();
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
        for name in ["Hold Caps Lock", "Hold Right Shift", "+ Add function key", "Undo", "HotCaps is on"] {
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
        for stop in ["Press the keys now", "Media", "V", "+ Add function key", "Esc key", "another window"] {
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
        click(&mut editor, "V");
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
        for opener in ["On its own: Nothing", "Key: none", "Mouse"] {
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
    fn a_mouse_action_is_chosen_by_clicking_it() {
        let (_kept, mut editor) = editor();
        editor.set_size(egui::vec2(1280.0, 1000.0));
        editor.run();
        click(&mut editor, "T");
        click(&mut editor, "Mouse");
        for (name, id, text) in [
            ("Move up", "MouseUp", "Moves the mouse up"),
            ("Move down", "MouseDown", "Moves the mouse down"),
            ("Move left", "MouseLeft", "Moves the mouse left"),
            ("Move right", "MouseRight", "Moves the mouse right"),
            ("Left click", "LeftClick", "Clicks with the left button"),
            ("Right click", "RightClick", "Clicks with the right button"),
            ("Middle click", "MiddleClick", "Clicks with the middle button"),
            ("Scroll up", "ScrollUp", "Scrolls up"),
            ("Scroll down", "ScrollDown", "Scrolls down"),
            ("Slow", "MouseSlow", "Slows the mouse down while held"),
        ] {
            click(&mut editor, name);
            assert_eq!(does(&editor, "T"), action(id), "{name}");
            assert!(is_on(&editor, name) && is_on(&editor, "Mouse"), "{name}");
            editor.get_by_label(text);
        }
        assert!(!is_on(&editor, "Move up"), "only the one in use is marked");

        editor.get_by_label("Slow").hover();
        editor.run_steps(4);
        editor.get_by_label("Hold it to move and scroll slowly");
    }

    #[test]
    fn the_mouse_tab_opens_for_a_mouse_key() {
        let (_kept, mut editor) = editor();
        click(&mut editor, "I, does Move ↑");
        assert!(is_on(&editor, "Mouse") && is_on(&editor, "Move up"));
        editor.get_by_label("Moves the mouse up");
        click(&mut editor, "O, does R click");
        assert!(is_on(&editor, "Mouse") && is_on(&editor, "Right click"));
    }

    #[test]
    fn mouse_settings_are_saved_from_the_panel() {
        let (kept, mut editor) = editor();
        editor.set_size(egui::vec2(1280.0, 1000.0));
        editor.run();
        click(&mut editor, "I, does Move ↑");
        editor.get_by_label("Speed and tap size are the same in all profiles.");
        assert!(is_on(&editor, "Speed: Normal") && is_on(&editor, "One tap moves: Medium"));

        click(&mut editor, "Speed: Fast");
        click(&mut editor, "One tap moves: Small");
        let chosen = MouseSettings { speed: Speed::Fast, step: Step::Small };
        assert_eq!(store(&kept.0).settings().mouse, chosen);
        assert!(is_on(&editor, "Speed: Fast") && is_on(&editor, "One tap moves: Small"));
        assert!(!is_on(&editor, "Speed: Normal"));
        assert_eq!(notices(), 2);
        assert!(!editor.state().model.can_undo());

        // A folder where the settings are written first, so they can't be saved.
        std::fs::create_dir(kept.0.path().join("settings.tmp")).unwrap();
        click(&mut editor, "Speed: Slow");
        editor.get_by_label("Your change isn't saved: the settings could not be written.");
        assert_eq!(editor.state().model.settings().mouse, chosen);
        assert_eq!(notices(), 2);

        // In the smallest window they go in two lines, and nothing sticks out.
        editor.set_size(egui::vec2(900.0, 620.0));
        editor.run();
        editor.get_by_label("One tap moves: Large").scroll_to_me();
        editor.run();
        for name in ["Speed: Fast", "One tap moves: Large"] {
            let rect = editor.get_by_label(name).rect();
            assert!(rect.right() <= 900.0 && rect.bottom() <= 620.0, "{name}: {rect:?}");
        }
        assert!(
            editor.get_by_label("One tap moves: Small").rect().top() > editor.get_by_label("Speed: Slow").rect().top()
        );
    }

    #[test]
    fn mouse_keys_can_be_added_to_a_function_key() {
        let (_kept, mut editor) = editor();
        assert!(editor.query_by_label("Add mouse keys").is_none(), "the starter has them");
        editor.state_mut().model.add_function_key(key("RightAlt"));
        editor.run();
        editor.snapshot("panel-add-mouse-keys");
        let before = editor.state().model.profile().clone();

        editor.get_by_label("Add mouse keys").hover();
        editor.run_steps(4);
        editor.get_by_label_contains("I, J, K and L move");
        click(&mut editor, "Add mouse keys");
        assert_eq!(does(&editor, "I"), action("MouseUp"));
        assert_eq!(editor.state().model.profile().function_keys[1].keys, Profile::mouse_keys().collect());
        assert!(editor.query_by_label("Add mouse keys").is_none());
        click(&mut editor, "Undo");
        assert_eq!(editor.state().model.profile(), &before, "it was one step");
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

        editor.set_size(egui::vec2(1280.0, 800.0));
        editor.run();
        editor.state_mut().model.set(key("M"), Some("MiddleClick".parse().unwrap()));
        editor.run();
        click(&mut editor, "I, does Move ↑");
        editor.snapshot("panel-mouse");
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

    /// Opens the profile menu and clicks a line of it.
    fn choose(editor: &mut Harness<'static, App>, line: &str) {
        let shown = editor.state().model.settings().profile.clone();
        click(editor, &format!("Profile: {shown}"));
        click(editor, line);
    }

    /// Replaces what is selected in the name field, which is all of it when a dialog opens.
    fn type_name(editor: &mut Harness<'static, App>, name: &str) {
        editor.event(egui::Event::Text(name.into()));
        editor.run();
    }

    fn name_field(editor: &Harness<'static, App>) -> String {
        editor.get_by_role(egui::Role::TextInput).accesskit_node().value().unwrap_or_default()
    }

    fn press(editor: &mut Harness<'static, App>, key: egui::Key) {
        editor.key_press(key);
        editor.run();
    }

    fn click_at(editor: &mut Harness<'static, App>, pos: egui::Pos2) {
        editor.hover_at(pos);
        editor.drag_at(pos);
        editor.drop_at(pos);
        editor.run();
    }

    fn dialog_is_open(editor: &Harness<'static, App>) -> bool {
        editor.state().profiles.is_open()
    }

    /// Every file of the folder with what is in it, the chosen profile and the switch.
    fn folder(temp: &TempDir) -> (Vec<(String, Vec<u8>)>, Settings) {
        let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(temp.path().join("profiles"))
            .unwrap()
            .map(|file| {
                let file = file.unwrap();
                (file.file_name().into_string().unwrap(), std::fs::read(file.path()).unwrap())
            })
            .collect();
        files.sort();
        (files, store(temp).settings())
    }

    /// A file outside the profiles, which "Import…" then picks.
    fn pick(temp: &TempDir, name: &str, text: &str) -> PathBuf {
        let path = temp.path().join(name);
        std::fs::write(&path, text).unwrap();
        OPEN.set(Some(path.clone()));
        path
    }

    /// A profile with changes on the normal keys and on two function keys.
    fn shared() -> Profile {
        let mut profile = Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi });
        profile.keys.insert(key("4"), "Alt+F4".parse().unwrap());
        profile.keys.insert(key("Q"), Action::Off);
        profile.keys.insert(key("Numpad4"), "Home".parse().unwrap());
        let mut caps = FunctionKey::new(key("CapsLock"));
        caps.tap = Some("Esc".parse().unwrap());
        caps.keys.insert(key("W"), "Up".parse().unwrap());
        caps.keys.insert(key("Space"), "PlayPause".parse().unwrap());
        caps.keys.insert(key("O"), "RightClick".parse().unwrap());
        caps.keys.insert(key("M"), "MiddleClick".parse().unwrap());
        profile.function_keys.push(caps);
        profile.function_keys.push(FunctionKey::new(key("RightAlt")));
        profile.function_keys[1].tap = None;
        profile
    }

    #[test]
    fn the_menu_switches_the_profile() {
        let (kept, mut editor) = editor();
        store(&kept.0).save("Games", &shared()).unwrap();
        click(&mut editor, "Profile: My 60%");
        assert!(is_on(&editor, "My 60%") && !is_on(&editor, "Games"));
        editor.snapshot("profile-menu");
        click(&mut editor, "My 60%");
        assert!(editor.query_by_label("New profile…").is_none(), "the menu closed");
        assert_eq!(notices(), 0, "nothing changed");

        choose(&mut editor, "Games");
        assert_eq!(editor.state().model.settings().profile, "Games");
        assert_eq!(editor.state().model.profile(), &shared());
        assert_eq!(store(&kept.0).settings().profile, "Games");
        assert_eq!(notices(), 1);
        editor.get_by_label("Profile: Games");
        assert!(editor.query_by_label("New profile…").is_none(), "the menu closed");
    }

    #[test]
    fn profiles_are_made_copied_renamed_and_deleted() {
        let (kept, mut editor) = editor();
        choose(&mut editor, "New profile…");
        assert_eq!(name_field(&editor), "New profile");
        assert!(editor.get_by_role(egui::Role::TextInput).accesskit_node().is_focused());
        editor.snapshot("profile-new");
        type_name(&mut editor, "   ");
        assert!(editor.get_by_label("Create").accesskit_node().is_disabled());
        click(&mut editor, "Create");
        assert!(dialog_is_open(&editor), "only spaces are no name");
        editor.get_by_role(egui::Role::TextInput).focus();
        editor.run();
        press(&mut editor, egui::Key::Enter);
        assert!(dialog_is_open(&editor), "Enter is no other way around that");
        assert_eq!(editor.state().model.names(), ["My 60%"]);
        // After Enter the field has the focus again, with everything selected.
        type_name(&mut editor, "Games");
        press(&mut editor, egui::Key::Enter);
        assert!(!dialog_is_open(&editor));
        assert_eq!(editor.state().model.names(), ["Games", "My 60%"]);
        assert_eq!(editor.state().model.settings().profile, "Games");
        assert!(editor.state().model.profile().function_keys.is_empty());

        choose(&mut editor, "New profile…");
        click(&mut editor, "Create");
        assert_eq!(editor.state().model.settings().profile, "New profile");

        choose(&mut editor, "Duplicate");
        assert!(!dialog_is_open(&editor));
        assert_eq!(editor.state().model.settings().profile, "New profile 2");

        choose(&mut editor, "Rename…");
        assert_eq!(name_field(&editor), "New profile 2");
        type_name(&mut editor, "Work");
        click(&mut editor, "Rename");
        assert!(!dialog_is_open(&editor));
        assert_eq!(editor.state().model.names(), ["Games", "My 60%", "New profile", "Work"]);
        assert_eq!(store(&kept.0).settings().profile, "Work");

        choose(&mut editor, "Delete…");
        editor.get_by_label("Delete \"Work\"?");
        assert!(editor.get_by_label("Cancel").accesskit_node().is_focused());
        editor.snapshot("profile-delete");
        // Enter does what has the focus, which is not "Delete".
        press(&mut editor, egui::Key::Enter);
        assert!(!dialog_is_open(&editor));
        assert_eq!(editor.state().model.names().len(), 4);
        choose(&mut editor, "Delete…");
        click(&mut editor, "Delete");
        assert!(!dialog_is_open(&editor));
        assert_eq!(editor.state().model.names(), ["Games", "My 60%", "New profile"]);
        assert_eq!(store(&kept.0).settings().profile, "New profile");
    }

    #[test]
    fn changes_from_the_tray_are_followed() {
        let (kept, mut editor) = editor();
        let store = store(&kept.0);
        store.save("Games", &shared()).unwrap();
        store.save_settings(&Settings { profile: "My 60%".into(), on: false, mouse: Default::default() }).unwrap();
        choose(&mut editor, "Rename…");
        editor.event(egui::Event::WindowFocused(true));
        editor.run();
        assert!(!editor.state().model.settings().on);
        assert!(dialog_is_open(&editor), "it is still about the profile that is shown");
        press(&mut editor, egui::Key::Escape);

        choose(&mut editor, "Delete…");
        store.save_settings(&Settings { profile: "Games".into(), on: false, mouse: Default::default() }).unwrap();
        editor.event(egui::Event::WindowFocused(true));
        editor.run();
        assert!(!dialog_is_open(&editor), "it asked about the other profile");
        editor.get_by_label("Profile: Games");
        assert_eq!(editor.state().model.profile(), &shared());
        assert_eq!(notices(), 0, "the engine knows already");

        // The next change goes to the right profile, and doesn't turn HotCaps back on.
        editor.state_mut().model.set(key("T"), Some(Action::Off));
        assert_eq!(store.load("My 60%"), Ok(Profile::starter()));
        assert_ne!(store.load("Games"), Ok(shared()));
        assert!(!store.settings().on);
    }

    #[test]
    fn cancelling_a_dialog_changes_nothing() {
        let (kept, mut editor) = editor();
        let good = pick(&kept.0, "Good.json", &shared().to_json());
        let bad = pick(&kept.0, "Bad.json", "not a profile");
        let before = folder(&kept.0);
        let profile = editor.state().model.profile().clone();
        for (line, file, button) in [
            ("New profile…", None, "Cancel"),
            ("Rename…", None, "Cancel"),
            ("Delete…", None, "Cancel"),
            ("Import…", Some(&good), "Cancel"),
            ("Import…", Some(&bad), "Close"),
        ] {
            OPEN.set(file.cloned());
            for way in [button, "Esc", "outside"] {
                choose(&mut editor, line);
                assert!(dialog_is_open(&editor), "{line}");
                if line == "Rename…" {
                    type_name(&mut editor, "Other");
                }
                match way {
                    "Esc" => press(&mut editor, egui::Key::Escape),
                    "outside" => click_at(&mut editor, egui::pos2(40.0, 400.0)),
                    button => click(&mut editor, button),
                }
                assert!(!dialog_is_open(&editor), "{line}, {way}");
                assert_eq!(folder(&kept.0), before, "{line}, {way}");
                assert_eq!(editor.state().model.profile(), &profile, "{line}, {way}");
                assert_eq!(notices(), 0, "{line}, {way}");
            }
        }
        // Without a file from the dialog of Windows, there is no dialog of ours.
        OPEN.set(None);
        choose(&mut editor, "Import…");
        assert!(!dialog_is_open(&editor));
        choose(&mut editor, "Export…");
        assert_eq!(folder(&kept.0), before);
        assert_eq!(editor.state().model.error(), None);
    }

    #[test]
    fn a_taken_name_keeps_the_rename_dialog_open() {
        let (kept, mut editor) = editor();
        store(&kept.0).save("Games", &shared()).unwrap();
        choose(&mut editor, "Rename…");
        type_name(&mut editor, "games");
        press(&mut editor, egui::Key::Enter);
        let error = "There already is a profile called \"games\".";
        editor.get_by_label(error);
        assert!(dialog_is_open(&editor));
        editor.snapshot("profile-rename-taken");
        assert_eq!(store(&kept.0).load("Games"), Ok(shared()));

        type_name(&mut editor, "Work");
        assert!(editor.query_by_label(error).is_none(), "the text changed");
        press(&mut editor, egui::Key::Enter);
        assert!(!dialog_is_open(&editor));
        assert_eq!(editor.state().model.names(), ["Games", "Work"]);
        assert_eq!(editor.state().model.settings().profile, "Work");
    }

    #[test]
    fn an_import_shows_every_change_before_it_writes() {
        let (kept, mut editor) = editor();
        // The same name as the profile that is there.
        pick(&kept.0, "My 60%.json", &shared().to_json());
        let before = folder(&kept.0);
        choose(&mut editor, "Import…");
        assert_eq!(name_field(&editor), "My 60%");
        editor.get_by_label("For a 60% keyboard, ANSI (US)");
        for text in [
            "Normal keys",
            "4 → Alt F4",
            "Q → Off",
            "Number pad 4 → Home",
            "Hold Caps Lock",
            "Pressed on its own → Esc",
            "W → ↑",
            "Space → Play / Pause",
            "O → R click",
            "M → M click",
            "Hold Right Alt",
            "Pressed on its own → Nothing",
        ] {
            // The window behind the dialog has a tab with the same text as one of the headings.
            assert!(editor.query_all_by_label(text).next().is_some(), "{text}");
        }
        editor.snapshot("profile-import");
        assert_eq!(folder(&kept.0), before, "nothing is written before the click");
        assert_eq!(notices(), 0);

        click(&mut editor, "Import");
        assert!(!dialog_is_open(&editor));
        assert_eq!(editor.state().model.settings().profile, "My 60% 2");
        assert_eq!(editor.state().model.profile(), &shared());
        assert_eq!(store(&kept.0).load("My 60%"), Ok(Profile::starter()), "it isn't replaced");
        assert_eq!(notices(), 1);
    }

    #[test]
    fn a_long_import_can_be_read_with_the_keyboard() {
        let (kept, mut editor) = editor();
        let mut profile = Profile::starter();
        profile.keys = profile.function_keys[0].keys.clone();
        pick(&kept.0, "Long.json", &profile.to_json());
        editor.set_size(egui::vec2(900.0, 620.0));
        editor.run();
        choose(&mut editor, "Import…");
        for name in ["Import", "Cancel"] {
            assert!(editor.get_by_label(name).rect().bottom() <= 620.0, "{name}");
        }
        let top = |editor: &Harness<'static, App>| editor.get_by_label("Pressed on its own → Nothing").rect().top();
        let first = top(&editor);
        press(&mut editor, egui::Key::PageDown);
        assert!(top(&editor) < first - 100.0, "it scrolled");
        press(&mut editor, egui::Key::PageUp);
        assert_eq!(top(&editor), first);
        press(&mut editor, egui::Key::Enter);
        assert_eq!(editor.state().model.settings().profile, "Long");
    }

    #[test]
    fn an_empty_profile_is_imported_as_one() {
        let (kept, mut editor) = editor();
        pick(&kept.0, "Empty.json", &Profile::empty(Keyboard { size: Size::Full, shape: Shape::Iso }).to_json());
        choose(&mut editor, "Import…");
        editor.get_by_label("For a Full size (100%) keyboard, ISO (Europe)");
        editor.get_by_label("This profile doesn't change any keys.");
    }

    #[test]
    fn a_file_that_is_no_profile_is_refused() {
        let (kept, mut editor) = editor();
        // A good profile, but with so much space after it that the file is 2 MB.
        let big = shared().to_json() + &" ".repeat(2 * 1024 * 1024);
        for (name, text) in [("Text.json", "not a profile"), ("Big.json", &big)] {
            pick(&kept.0, name, text);
            let before = folder(&kept.0);
            choose(&mut editor, "Import…");
            editor.get_by_label("This file can't be imported");
            assert!(editor.query_by_label("Import").is_none() && editor.query_by_label("Cancel").is_none(), "{name}");
            assert!(editor.get_by_label("Close").accesskit_node().is_focused(), "{name}");
            if name == "Text.json" {
                editor.snapshot("profile-import-refused");
            }
            press(&mut editor, egui::Key::Enter);
            assert!(!dialog_is_open(&editor), "{name}");
            assert_eq!(folder(&kept.0), before, "{name}");
        }
    }

    #[test]
    fn the_name_field_has_its_own_undo() {
        let (_kept, mut editor) = editor();
        editor.state_mut().model.set(key("T"), Some(Action::Off));
        editor.state_mut().model.set(key("Y"), Some(Action::Off));
        editor.state_mut().model.undo();
        editor.run();
        let before = editor.state().model.profile().clone();
        choose(&mut editor, "Rename…");
        type_name(&mut editor, "Other");
        for shortcut in [egui::Key::Z, egui::Key::Y, egui::Key::Z] {
            editor.key_press_modifiers(Modifiers::COMMAND, shortcut);
            editor.run();
            assert_eq!(editor.state().model.profile(), &before, "{shortcut:?}");
        }
        assert!(editor.state().model.can_undo() && editor.state().model.can_redo());
    }

    #[test]
    fn a_dialog_stops_a_recording() {
        let (kept, mut editor) = editor();
        let before = editor.state().model.profile().clone();
        SAVE.set(Some(kept.0.path().join("out.json")));
        for line in ["New profile…", "Export…"] {
            editor.state_mut().model.select(Some(key("T")));
            editor.run();
            click(&mut editor, "Record keys");
            choose(&mut editor, line);
            assert!(editor.query_by_label("Press the keys now").is_none(), "{line}");
            record::tests::press("A", true);
            editor.run();
            assert_eq!(editor.state().model.profile(), &before, "{line}");
            if dialog_is_open(&editor) {
                press(&mut editor, egui::Key::Escape);
            }
            editor.state_mut().model.select(None);
            editor.run();
        }
    }

    #[test]
    fn an_export_can_be_imported() {
        let (kept, mut editor) = editor();
        let path = kept.0.path().join("shared.json");
        SAVE.set(Some(path.clone()));
        choose(&mut editor, "Export…");
        assert_eq!(SUGGESTED.with_borrow(Clone::clone), "My 60%");
        assert_eq!(hotcaps_core::store::read_profile(&path), Ok(Profile::starter()));
        assert_eq!(editor.state().model.error(), None);

        OPEN.set(Some(path));
        choose(&mut editor, "Import…");
        click(&mut editor, "Import");
        assert_eq!(editor.state().model.names(), ["My 60%", "shared"]);
        assert_eq!(editor.state().model.profile(), &Profile::starter());
    }

    #[test]
    fn a_failed_export_is_explained() {
        let (kept, mut editor) = editor();
        SAVE.set(Some(Path::new(kept.0.path()).join("missing").join("out.json")));
        choose(&mut editor, "Export…");
        editor.get_by_label_contains("The file can't be saved");
        click(&mut editor, "T");
        click(&mut editor, "Turn off");
        click(&mut editor, "Turn off this key");
        assert!(editor.query_by_label_contains("The file can't be saved").is_none(), "a change was saved");

        // An export that works clears the message too.
        choose(&mut editor, "Export…");
        SAVE.set(Some(kept.0.path().join("out.json")));
        choose(&mut editor, "Export…");
        assert_eq!(editor.state().model.error(), None);
    }

    #[test]
    fn a_broken_profile_can_only_be_left_or_removed() {
        let (kept, mut editor) = editor();
        std::fs::write(kept.0.path().join("profiles").join("Broken.json"), "not a profile").unwrap();
        choose(&mut editor, "Broken");
        editor.get_by_label_contains("This profile can't be read");
        for name in ["Normal keys", "+ Add function key", "Click a key to change it"] {
            assert!(editor.query_by_label(name).is_none(), "{name}");
        }
        assert!(editor.query_by_label_contains("Click a key on the keyboard").is_none(), "no panel");
        assert!(editor.get_by_label("Keyboard: 60%, ANSI (US)").accesskit_node().is_disabled());
        for name in ["Q", "Caps Lock", "Space"] {
            assert!(editor.get_by_label(name).accesskit_node().is_disabled(), "{name}");
            click(&mut editor, name);
            assert_eq!(editor.state().model.selected(), None, "{name}");
        }

        click(&mut editor, "Profile: Broken");
        for name in ["Duplicate", "Export…"] {
            assert!(editor.get_by_label(name).accesskit_node().is_disabled(), "{name}");
        }
        click(&mut editor, "Delete…");
        click(&mut editor, "Delete");
        assert_eq!(editor.state().model.names(), ["My 60%"]);
        assert!(editor.query_all_by_label("Hold Caps Lock").next().is_some(), "the tabs and the panel are back");
    }

    #[test]
    fn profiles_work_with_the_keyboard_alone() {
        let (_kept, mut editor) = editor();
        let activate = |editor: &mut Harness<'static, App>, name: &str, with: egui::Key| {
            editor.get_by_label(name).focus();
            editor.run();
            press(editor, with);
        };
        activate(&mut editor, "Profile: My 60%", egui::Key::Enter);
        // From the menu button, Tab leads into the menu.
        editor.get_by_label("Profile: My 60%").focus();
        editor.run();
        press(&mut editor, egui::Key::Tab);
        assert!(editor.get_by_label("My 60%").accesskit_node().is_focused());
        activate(&mut editor, "New profile…", egui::Key::Space);
        assert!(editor.query_by_label("Duplicate").is_none(), "the menu closed");
        assert_eq!(name_field(&editor), "New profile", "the Space isn't typed into the field");
        type_name(&mut editor, "Games");
        press(&mut editor, egui::Key::Enter);
        assert_eq!(editor.state().model.settings().profile, "Games");

        activate(&mut editor, "Profile: Games", egui::Key::Enter);
        activate(&mut editor, "Delete…", egui::Key::Enter);
        assert!(editor.get_by_label("Cancel").accesskit_node().is_focused());
        press(&mut editor, egui::Key::Tab);
        assert!(editor.get_by_label("Delete").accesskit_node().is_focused());
        // Tab doesn't leave the dialog.
        press(&mut editor, egui::Key::Tab);
        assert!(editor.get_by_label("Cancel").accesskit_node().is_focused());
        press(&mut editor, egui::Key::Tab);
        press(&mut editor, egui::Key::Enter);
        assert_eq!(editor.state().model.names(), ["My 60%"]);
    }

    #[test]
    fn a_long_list_of_profiles_scrolls() {
        let (kept, mut editor) = editor();
        for n in 10..50 {
            store(&kept.0).save(&format!("Profile {n}"), &shared()).unwrap();
        }
        editor.set_size(egui::vec2(900.0, 620.0));
        editor.run();
        click(&mut editor, "Profile: My 60%");
        for name in ["New profile…", "Delete…"] {
            assert!(editor.get_by_label(name).rect().bottom() <= 620.0, "{name}");
        }
        assert!(editor.get_by_label("Profile 49").rect().bottom() > 620.0, "it is further down");
        editor.get_by_label("Profile 49").focus();
        editor.run();
        assert!(editor.get_by_label("Profile 49").rect().bottom() < editor.get_by_label("Delete…").rect().top());
        press(&mut editor, egui::Key::Enter);
        assert_eq!(editor.state().model.settings().profile, "Profile 49");
    }

    #[test]
    fn a_long_name_fits_the_bar() {
        let (_kept, mut editor) = editor();
        let name = "Wide Writing And Gaming Keys For Mondays";
        assert_eq!(name.len(), 40);
        editor.state_mut().model.rename(name).unwrap();
        editor.set_size(egui::vec2(900.0, 620.0));
        editor.run();
        editor.snapshot("profile-long-name");
        for size in Size::ALL {
            for shape in Shape::ALL {
                editor.state_mut().model.set_keyboard(Keyboard { size, shape });
                editor.run();
                let keyboard = format!("Keyboard: {}, {}", size.label(), shape.label());
                let labels = [format!("Profile: {name}"), keyboard, "Undo".into(), "Redo".into()];
                let mut left = 0.0;
                for label in labels.iter().map(String::as_str).chain(["HotCaps is on"]) {
                    let rect = editor.get_by_label(label).rect();
                    assert!(rect.left() >= left && rect.right() <= 900.0, "{label}: {rect:?}, {size:?} {shape:?}");
                    left = rect.right();
                }
            }
        }
    }
}
