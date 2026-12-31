//! The panel below the keyboard. It changes what the selected key does or, with no key selected,
//! what the function key does when it is pressed on its own.

use crate::model::{Layer, Model};
use crate::record::{Recorded, Recorder};
use crate::{bar, keyboard, theme};
use eframe::egui::{
    Align, Color32, Frame, Grid, Layout, Margin, Popup, PopupCloseBehavior, Response, RichText, Role, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use hotcaps_core::keys::{Action, Group, Key, Mods};
use hotcaps_core::mouse::{Mouse, MouseSettings, Speed, Step};

/// The room for the name of the key and what it does.
const LEFT: f32 = 270.0;
/// The height of the buttons that say what a key sends.
const TALL: f32 = 42.0;
/// The height of the tabs and the other buttons, and of the keys in the popup.
pub const NORMAL: f32 = 34.0;
const SMALL: f32 = 30.0;

/// The mouse actions, as their tab offers them and as the text on the left says them.
const MOUSE: [(Mouse, &str, &str); 10] = [
    (Mouse::Up, "Move up", "Moves the mouse up"),
    (Mouse::Down, "Move down", "Moves the mouse down"),
    (Mouse::Left, "Move left", "Moves the mouse left"),
    (Mouse::Right, "Move right", "Moves the mouse right"),
    (Mouse::LeftClick, "Left click", "Clicks with the left button"),
    (Mouse::RightClick, "Right click", "Clicks with the right button"),
    (Mouse::MiddleClick, "Middle click", "Clicks with the middle button"),
    (Mouse::ScrollUp, "Scroll up", "Scrolls up"),
    (Mouse::ScrollDown, "Scroll down", "Scrolls down"),
    (Mouse::Slow, "Slow", "Slows the mouse down while held"),
];

/// What the panel keeps between frames.
#[derive(Default)]
pub struct State {
    /// What was shown in the last frame. When it is something else, the rest starts fresh.
    seen: Option<Seen>,
    tab: Tab,
    /// The modifiers that are on while no key is chosen yet. Once one is, they are saved with it.
    mods: Mods,
    /// Exists while a shortcut is recorded, and until its last key is let go.
    recorder: Option<Recorder>,
}

impl State {
    /// Stops listening for a shortcut, so keys are typed as usual again.
    pub fn stop_recording(&mut self) {
        self.recorder = None;
    }
}

/// A change to `action` that the panel didn't make is undo or redo.
#[derive(PartialEq)]
struct Seen {
    profile: String,
    layer: Layer,
    /// The function key of the layer, if it is one.
    held: Option<Key>,
    key: Option<Key>,
    action: Option<Action>,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Shortcut,
    Media,
    Mouse,
    TurnOff,
}

/// The tab that shows what a key does now.
fn fitting(action: Option<Action>) -> Tab {
    match action {
        Some(Action::Off) => Tab::TurnOff,
        Some(Action::Mouse(_)) => Tab::Mouse,
        Some(Action::Send(mods, sent)) if mods.is_empty() && sent.info().group == Group::Media => Tab::Media,
        _ => Tab::Shortcut,
    }
}

/// Draws the panel. While a function key is being added there is none.
pub fn show(ui: &mut Ui, model: &mut Model, label: fn(Key) -> String, adding: bool, state: &mut State) {
    // Keys that are typed somewhere else are none of our business.
    if adding || !ui.input(|input| input.focused) {
        state.recorder = None;
    }
    if adding {
        return;
    }
    let layer = model.layer();
    let held = match layer {
        Layer::Function(index) => model.profile().function_keys.get(index).map(|function_key| function_key.hold),
        Layer::Normal => None,
    };
    let key = model.selected();
    let action = key.and_then(|key| model.action(key));
    let seen = Seen { profile: model.settings().profile.clone(), layer, held, key, action };
    if state.seen.as_ref() != Some(&seen) {
        *state = State { seen: Some(seen), tab: fitting(action), mods: Mods::NONE, recorder: None };
        // A popup with keys belongs to what was shown before.
        Popup::close_all(ui.ctx());
    }

    ui.add_space(22.0 - ui.spacing().item_spacing.y);
    bar::column(ui, model.profile().keyboard, |ui| {
        let frame = Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::LINE))
            .corner_radius(12.0)
            .inner_margin(Margin::symmetric(22, 20));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            match (key, layer, held) {
                (Some(key), ..) => selected(ui, model, label, state, key, held),
                (None, Layer::Function(index), Some(held)) => function_key(ui, model, label, index, held),
                _ => quiet(ui, "Click a key on the keyboard to change what it does."),
            }
        });
    });

    // A change made here is no reason to start fresh, but the modifiers are saved or gone now.
    let action = key.and_then(|key| model.action(key));
    if let Some(seen) = &mut state.seen
        && seen.action != action
    {
        seen.action = action;
        state.mods = Mods::NONE;
    }
}

/// A key is selected: what it does on the left, the ways to change it on the right.
fn selected(ui: &mut Ui, model: &mut Model, label: fn(Key) -> String, state: &mut State, key: Key, held: Option<Key>) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(LEFT, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(LEFT);
            let mut name = keyboard::full_name(key, label);
            if let Some(held) = held {
                name = format!("{} + {name}", keyboard::full_name(held, label));
            }
            title(ui, &name);
            let does = match model.action(key) {
                None => "Keeps its normal job".into(),
                Some(Action::Off) => "Does nothing".into(),
                Some(Action::Mouse(mouse)) => {
                    MOUSE.iter().find(|(other, ..)| *other == mouse).map_or("", |(.., does)| does).into()
                }
                Some(action) => format!("Sends {}", keyboard::describe(action, label)),
            };
            quiet(ui, &does);
        });
        ui.add_space(16.0);
        ui.vertical(|ui| {
            tabs(ui, model, state, key);
            ui.add_space(16.0);
            match state.tab {
                Tab::Shortcut => shortcut(ui, model, label, state, key),
                Tab::Media => media(ui, model, label, key),
                Tab::Mouse => mouse(ui, model, key),
                Tab::TurnOff => turn_off(ui, model, key),
            }
        });
    });
}

/// The row of tabs, with "Clear" at its end.
fn tabs(ui: &mut Ui, model: &mut Model, state: &mut State, key: Key) {
    ui.horizontal(|ui| {
        let all = [
            (Tab::Shortcut, "Key or shortcut"),
            (Tab::Media, "Media"),
            (Tab::Mouse, "Mouse"),
            (Tab::TurnOff, "Turn off"),
        ];
        for (tab, text) in all {
            let open = state.tab == tab;
            let response = button(ui, text, if open { Look::OpenTab } else { Look::Tab }, NORMAL);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, text));
            if response.clicked() {
                state.tab = tab;
                state.recorder = None;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let changed = model.action(key).is_some();
            let response = button(ui, "Clear", if changed { Look::Plain } else { Look::Disabled }, NORMAL);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, changed, "Clear"));
            if response.on_hover_text("Give this key its normal job back").clicked() {
                state.recorder = None;
                model.set(key, None);
            }
        });
    });
}

/// The modifiers and the key that is sent with them.
fn shortcut(ui: &mut Ui, model: &mut Model, label: fn(Key) -> String, state: &mut State, key: Key) {
    if let Some(recorder) = &state.recorder {
        if let Some(Recorded::Keys(mods, sent)) = recorder.take() {
            model.set(key, Some(Action::Send(mods, sent)));
        }
        if recorder.released() {
            state.recorder = None;
        }
    }
    let recording = state.recorder.as_ref().is_some_and(Recorder::listening);

    let (mods, chosen) = match model.action(key) {
        Some(Action::Send(mods, chosen)) => (mods, Some(chosen)),
        _ => (state.mods, None),
    };
    row(ui, |ui| {
        for (modifier, name, _) in Mods::ALL {
            let on = mods.has(modifier);
            let response = button(ui, name, Look::chosen(on), TALL);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
            if response.clicked() {
                let mods = mods.toggled(modifier);
                match chosen {
                    Some(chosen) => model.set(key, Some(Action::Send(mods, chosen))),
                    None => state.mods = mods,
                }
            }
        }
        ui.label(RichText::new("+").color(theme::QUIET));

        let text = chosen.map_or("Choose a key".into(), |chosen| keyboard::full_name(chosen, label));
        let spoken = format!("Key: {}", chosen.map_or("none".into(), |chosen| spoken_name(chosen, label)));
        let response = button(ui, &text, Look::chosen(chosen.is_some()), TALL);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen.is_some(), &spoken));
        if let Some(Some(picked)) = key_popup(&response, label, chosen, false) {
            model.set(key, Some(Action::Send(mods, picked)));
        }

        ui.add_space(8.0);
        let text = if recording { "Press the keys now" } else { "Record keys" };
        let response = button(ui, text, Look::chosen(recording), TALL);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, recording, text));
        if response.clicked() {
            let ctx = ui.ctx().clone();
            state.recorder = if recording { None } else { Recorder::start(move || ctx.request_repaint()) };
        }
    });
    if recording {
        ui.add_space(8.0);
        quiet(ui, "Press a key or a shortcut, or Esc to cancel. For a shortcut with Win, use the Win button instead.");
    }
}

/// A button for every media key.
fn media(ui: &mut Ui, model: &mut Model, label: fn(Key) -> String, key: Key) {
    let action = model.action(key);
    row(ui, |ui| {
        for media in Key::all().filter(|media| media.info().group == Group::Media) {
            let used = matches!(action, Some(Action::Send(_, sent)) if sent == media);
            let name = label(media);
            let response = button(ui, &name, Look::chosen(used), TALL);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, used, &name));
            if response.clicked() {
                model.set(key, Some(Action::Send(Mods::NONE, media)));
            }
        }
    });
}

/// A button for every mouse action, and how the mouse moves.
fn mouse(ui: &mut Ui, model: &mut Model, key: Key) {
    let action = model.action(key);
    row(ui, |ui| {
        for (mouse, name, _) in MOUSE {
            let used = action == Some(Action::Mouse(mouse));
            let mut response = button(ui, name, Look::chosen(used), TALL);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, used, name));
            if mouse == Mouse::Slow {
                response = response.on_hover_text("Hold it to move and scroll slowly");
            }
            if response.clicked() {
                model.set(key, Some(Action::Mouse(mouse)));
            }
        }
    });

    ui.add_space(16.0);
    quiet(ui, "Speed and tap size are the same in all profiles.");
    ui.add_space(4.0);
    let settings = model.settings().mouse;
    // Side by side if there is room, so both are in view in a window of the usual size.
    let narrow = ui.available_width() < 620.0;
    Grid::new("mouse settings").spacing(vec2(16.0, 8.0)).min_row_height(NORMAL).show(ui, |ui| {
        let speeds = [(Speed::Slow, "Slow"), (Speed::Normal, "Normal"), (Speed::Fast, "Fast")];
        if let Some(speed) = setting(ui, "Speed", speeds, settings.speed) {
            model.set_mouse(MouseSettings { speed, ..settings });
        }
        if narrow {
            ui.end_row();
        }
        let steps = [(Step::Small, "Small"), (Step::Medium, "Medium"), (Step::Large, "Large")];
        if let Some(step) = setting(ui, "One tap moves", steps, settings.step) {
            model.set_mouse(MouseSettings { step, ..settings });
        }
    });
}

/// One setting: its name and its choices. Returns the one that was clicked.
fn setting<T: Copy + PartialEq>(ui: &mut Ui, heading: &str, choices: [(T, &str); 3], current: T) -> Option<T> {
    let mut picked = None;
    ui.label(heading);
    ui.horizontal(|ui| {
        for (choice, name) in choices {
            let chosen = choice == current;
            let response = button(ui, name, Look::chosen(chosen), NORMAL);
            // "Slow" is also an action, so the name of the setting is said too.
            let spoken = format!("{heading}: {name}");
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, &spoken));
            if response.clicked() {
                picked = Some(choice);
            }
        }
    });
    picked
}

fn turn_off(ui: &mut Ui, model: &mut Model, key: Key) {
    if model.action(key) == Some(Action::Off) {
        ui.label("This key is turned off.");
        return;
    }
    ui.label("This key does nothing while it is turned off.");
    ui.add_space(8.0);
    if plain(ui, "Turn off this key").clicked() {
        model.set(key, Some(Action::Off));
    }
}

/// No key is selected on a function layer: what a quick press does, and a way to remove the layer.
fn function_key(ui: &mut Ui, model: &mut Model, label: fn(Key) -> String, index: usize, held: Key) {
    let name = keyboard::full_name(held, label);
    title(ui, &format!("Hold {name}"));
    quiet(ui, &format!("Click a key on the keyboard to change what it does while you hold {name}."));
    ui.add_space(16.0);

    let Some(tap) = model.profile().function_keys.get(index).map(|function_key| function_key.tap) else { return };
    row(ui, |ui| {
        ui.label("Pressed on its own it does:");
        let text = tap.map_or("Nothing".into(), |tap| keyboard::describe(tap, label));
        let spoken = format!("On its own: {text}");
        let response = button(ui, &text, Look::chosen(tap.is_some()), TALL);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, tap.is_some(), &spoken));
        let current = match tap {
            Some(Action::Send(_, sent)) => Some(sent),
            _ => None,
        };
        if let Some(picked) = key_popup(&response, label, current, true) {
            model.set_tap(index, picked.map(|picked| Action::Send(Mods::NONE, picked)));
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if plain(ui, "Remove function key").clicked() {
                model.remove_function_key(index);
            }
        });
    });

    if !model.new_mouse_keys(index).is_empty() {
        ui.add_space(8.0);
        let hover = "I, J, K and L move, U and O click, Y and H scroll, N is slow. Keys you changed stay as they are.";
        if plain(ui, "Add mouse keys").on_hover_text(hover).clicked() {
            model.add_mouse_keys(index);
        }
    }
}

/// The popup with all keys but the media keys, opened by a click on `opener`. `current` is marked.
/// Returns what was clicked: a key, or `None` for "Nothing", which is there `with_nothing`.
fn key_popup(
    opener: &Response,
    label: fn(Key) -> String,
    current: Option<Key>,
    with_nothing: bool,
) -> Option<Option<Key>> {
    let frame = Frame::popup(&opener.ctx.global_style()).fill(theme::SURFACE).corner_radius(10.0).inner_margin(8);
    let popup = Popup::from_toggle_button_response(opener)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(6.0)
        .frame(frame);
    let shown = popup.show(|ui| {
        ui.set_width(544.0);
        let mut scroll = ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]);
        // It opens at the top, not where it was scrolled to the last time.
        if opener.clicked() {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        // The margin keeps the line around a focused key from being cut off, and the keys clear
        // of the scroll bar.
        let margin = Margin { left: 4, right: 12, top: 4, bottom: 4 };
        let keys = scroll.show(ui, |ui| {
            Frame::new().inner_margin(margin).show(ui, |ui| keys(ui, label, current, with_nothing)).inner
        });
        if keys.inner.is_some() {
            ui.close();
        }
        keys.inner
    });
    shown.and_then(|shown| shown.inner)
}

/// What is in the popup.
fn keys(ui: &mut Ui, label: fn(Key) -> String, current: Option<Key>, with_nothing: bool) -> Option<Option<Key>> {
    let mut picked = None;
    if with_nothing {
        let none = current.is_none();
        let response = button(ui, "Nothing", Look::chosen(none), SMALL);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, none, "Nothing"));
        if response.clicked() {
            picked = Some(None);
        }
        ui.add_space(6.0);
    }

    // What screen readers have said so far. A keyboard can have the same text on two keys.
    let mut said: Vec<String> = Vec::new();
    for (group, heading) in [
        (Group::Main, "Letters and symbols"),
        (Group::Function, "F keys"),
        (Group::Navigation, "Navigation"),
        (Group::Modifier, "Ctrl, Shift, Alt and Win"),
        (Group::Numpad, "Number pad"),
    ] {
        ui.label(RichText::new(heading).font(theme::semibold(13.0)).color(theme::QUIET));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for key in Key::all().filter(|key| key.info().group == group) {
                let mut spoken = format!("Use {}", spoken_name(key, label));
                let same = said.iter().filter(|other| **other == spoken).count();
                said.push(spoken.clone());
                if same > 0 {
                    spoken += &format!(" ({})", same + 1);
                }

                let chosen = current == Some(key);
                let response = button(ui, &keyboard::full_name(key, label), Look::chosen(chosen), SMALL);
                response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, &spoken));
                if response.clicked() {
                    picked = Some(Some(key));
                }
            }
        });
        ui.add_space(6.0);
    }
    picked
}

/// The name of a key for screen readers, which can't see that it is on the number pad.
pub fn spoken_name(key: Key, label: fn(Key) -> String) -> String {
    match key.info().group {
        Group::Numpad => format!("Number pad {}", label(key)),
        _ => keyboard::full_name(key, label),
    }
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::semibold(17.0)));
}

pub fn quiet(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::QUIET));
}

/// A row for tall buttons, which goes on in the next line when it is full.
fn row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        // The height a row starts with, so what is in it is centered.
        ui.spacing_mut().interact_size.y = TALL;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            add(ui);
        });
    });
}

/// How a button looks.
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Plain,
    Disabled,
    /// A modifier that is on, or the key that is chosen.
    Chosen,
    OpenTab,
    Tab,
    /// The main button of a dialog.
    Primary,
}

impl Look {
    fn chosen(chosen: bool) -> Look {
        if chosen { Look::Chosen } else { Look::Plain }
    }
}

/// A plain button whose text says what it does.
fn plain(ui: &mut Ui, text: &str) -> Response {
    let response = button(ui, text, Look::Plain, NORMAL);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    response
}

/// How wide `button` draws a text.
pub fn width(ui: &Ui, text: &str, height: f32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.into(), theme::semibold(14.0), Color32::PLACEHOLDER);
    (galley.size().x + height * 0.7).max(height)
}

/// Draws one button of the panel or of a dialog. The caller says what screen readers are told.
pub fn button(ui: &mut Ui, text: &str, look: Look, height: f32) -> Response {
    // The placeholder color is replaced when the text is painted.
    let galley = ui.painter().layout_no_wrap(text.into(), theme::semibold(14.0), Color32::PLACEHOLDER);
    let width = width(ui, text, height);
    let sense = if look == Look::Disabled { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    // Tab can reach a button that is scrolled out of sight.
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    // The picture changes with the click, so it is drawn once more.
    if response.clicked() {
        ui.ctx().request_repaint();
    }

    let usual = ui.style().interact(&response);
    let (fill, line, color) = match look {
        Look::Plain => (usual.weak_bg_fill, usual.bg_stroke, theme::TEXT),
        Look::Disabled => (Color32::TRANSPARENT, Stroke::new(1.0, theme::LINE), theme::QUIET.gamma_multiply(0.6)),
        Look::Chosen => (theme::CHOSEN, Stroke::new(2.0, theme::ACCENT), theme::CHANGED.action),
        Look::OpenTab => (theme::TEXT, Stroke::NONE, Color32::WHITE),
        Look::Tab if response.hovered() => (Color32::TRANSPARENT, Stroke::NONE, theme::TEXT),
        Look::Tab => (Color32::TRANSPARENT, Stroke::NONE, theme::QUIET),
        Look::Primary => (theme::ACCENT, Stroke::NONE, Color32::WHITE),
    };
    ui.painter().rect(rect, 7.0, fill, line, StrokeKind::Inside);
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(3.0), 10.0, Stroke::new(2.0, theme::TEXT), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}
