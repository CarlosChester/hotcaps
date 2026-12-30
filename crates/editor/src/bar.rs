//! What is above the keyboard: the bar at the top, a message if something is wrong, and the layers.

use crate::model::{Layer, Model};
use crate::{keyboard, profiles, theme};
use eframe::egui::{
    self, Align, Button, Color32, Frame, Layout, Margin, Modifiers, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextStyle, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use layerkey_core::keyboard::{Keyboard, Shape, Size};
use layerkey_core::keys::Key;

/// The room that undo, redo and the switch need at the right end of the bar.
const RIGHT: f32 = 250.0;

/// The bar: the name of the app, the profile and keyboard menus, undo and redo, and the switch.
/// While a dialog is open, Ctrl+Z and Ctrl+Y belong to its text field.
pub fn top(ui: &mut Ui, model: &mut Model, in_dialog: bool) -> Option<profiles::Command> {
    let pressed = |ui: &mut Ui, key| !in_dialog && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
    let mut undo = pressed(ui, egui::Key::Z);
    let mut redo = pressed(ui, egui::Key::Y);

    let mut command = None;
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.label(RichText::new("Layerkey").font(theme::semibold(16.0)));
        ui.add_space(20.0);
        let mut keyboard = model.profile().keyboard;
        let text = format!("Keyboard: {}, {}", keyboard.size.label(), keyboard.shape.label());

        // The name of the profile gets what the rest of the bar leaves over.
        let font = TextStyle::Body.resolve(ui.style());
        let other = ui.painter().layout_no_wrap(text.clone(), font, theme::TEXT).size().x;
        let padding = 2.0 * ui.spacing().button_padding.x;
        let room = ui.available_width() - other - 2.0 * padding - ui.spacing().item_spacing.x - RIGHT;
        command = profiles::menu(ui, model, room);

        if model.broken() {
            ui.add_enabled(false, Button::new(text));
        } else {
            ui.menu_button(text, |ui| {
                for size in Size::ALL {
                    if ui.selectable_label(keyboard.size == size, size.label()).clicked() {
                        keyboard = Keyboard { size, ..keyboard };
                    }
                }
                ui.separator();
                for shape in Shape::ALL {
                    if ui.selectable_label(keyboard.shape == shape, shape.label()).clicked() {
                        keyboard = Keyboard { shape, ..keyboard };
                    }
                }
            });
            model.set_keyboard(keyboard);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let on = model.settings().on;
            if switch(ui, on) {
                model.set_on(!on);
            }
            ui.add_space(16.0);
            redo |= ui.add_enabled(model.can_redo(), Button::new("Redo")).clicked();
            undo |= ui.add_enabled(model.can_undo(), Button::new("Undo")).clicked();
        });
    });
    if undo {
        model.undo();
    }
    if redo {
        model.redo();
    }
    command
}

/// The switch: the word "On" or "Off" next to the rounded shape, all one thing to click.
fn switch(ui: &mut Ui, on: bool) -> bool {
    let (text, label_color, fill) =
        if on { ("On", theme::ON_TEXT, theme::ON) } else { ("Off", theme::QUIET, theme::OFF) };
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::semibold(14.0), label_color);
    // The text and the 36 by 20 shape are one rectangle, 34 high, with 9 between them.
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 9.0 + 36.0, 34.0), Sense::click());
    let label_text = if on { "Layerkey is on" } else { "Layerkey is off" };
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, label_text));
    ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, label_color);
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand2(vec2(6.0, 0.0)), 8.0, Stroke::new(2.0, theme::TEXT), StrokeKind::Inside);
    }
    let shape = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(36.0, 20.0));
    ui.painter().rect_filled(shape, 10.0, fill);
    let knob = if on { shape.right() - 10.0 } else { shape.left() + 10.0 };
    ui.painter().circle_filled(pos2(knob, shape.center().y), 7.0, Color32::WHITE);
    response.clicked()
}

/// A column as wide as the keyboard, in the center of the window.
pub fn column(ui: &mut Ui, drawn: Keyboard, add: impl FnOnce(&mut Ui)) {
    let room = ui.available_rect_before_wrap();
    let width = keyboard::width(drawn, room.width());
    let column = Rect::from_min_size(pos2(room.center().x - width / 2.0, room.top()), vec2(width, room.height()));
    ui.scope_builder(UiBuilder::new().max_rect(column), add);
}

/// Says what is wrong, if something is.
pub fn error(ui: &mut Ui, model: &Model) {
    let Some(message) = model.error() else { return };
    ui.add_space(16.0);
    column(ui, model.profile().keyboard, |ui| {
        Frame::new().fill(theme::ERROR_SURFACE).corner_radius(8.0).inner_margin(Margin::symmetric(16, 10)).show(
            ui,
            |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(message).color(theme::ERROR));
            },
        );
    });
}

/// The tabs that choose which keys the keyboard shows.
pub fn layers(ui: &mut Ui, model: &mut Model, label: fn(Key) -> String, adding: &mut bool) {
    if *adding && ui.input_mut(|input| input.consume_key(Modifiers::NONE, egui::Key::Escape)) {
        *adding = false;
    }
    let mut tabs = vec![(Layer::Normal, "Normal keys".to_string())];
    for (index, function_key) in model.profile().function_keys.iter().enumerate() {
        tabs.push((Layer::Function(index), format!("Hold {}", keyboard::full_name(function_key.hold, label))));
    }
    let hint = if *adding { "Click the key you want to hold, or press Esc" } else { "Click a key to change it" };

    let mut chosen = None;
    let mut add_clicked = false;
    ui.add_space(24.0);
    column(ui, model.profile().keyboard, |ui| {
        let right = ui.max_rect().right();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (layer, text) in &tabs {
                if tab(ui, text, model.layer() == *layer && !*adding, false).clicked() {
                    chosen = Some(*layer);
                }
            }
            add_clicked = tab(ui, "+ Add function key", *adding, true).clicked();

            let hint = ui.painter().layout_no_wrap(hint.into(), theme::regular(14.0), theme::QUIET);
            let space = right - ui.cursor().left() - hint.size().x;
            if space >= 16.0 {
                ui.add_space(space);
                ui.label(hint);
            }
        });
    });
    ui.add_space(18.0);

    if add_clicked {
        *adding = !*adding;
    } else if let Some(layer) = chosen {
        *adding = false;
        model.show(layer);
    }
}

/// One tab. The one that is shown is filled, and `outlined` draws a thin line around it.
fn tab(ui: &mut Ui, text: &str, shown: bool, outlined: bool) -> Response {
    // The placeholder color is replaced when the text is painted.
    let galley = ui.painter().layout_no_wrap(text.into(), theme::semibold(14.0), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 32.0, 38.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    let color = if shown {
        ui.painter().rect_filled(rect, 8.0, theme::ACCENT);
        Color32::WHITE
    } else if response.hovered() || response.has_focus() {
        theme::TEXT
    } else {
        theme::QUIET
    };
    let line = if response.has_focus() { 2.0 } else { 1.0 };
    if outlined && !shown || response.has_focus() {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(line, color), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}
