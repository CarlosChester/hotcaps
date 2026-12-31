//! The picture of the keyboard. Every key is a button.

use crate::model::{Layer, Model};
use crate::theme;
use eframe::egui::{Color32, FontId, Galley, Painter, Rect, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2};
use hotcaps_core::keyboard::{Cap, Keyboard};
use hotcaps_core::keys::{Action, Key, Mods, key};
use hotcaps_core::mouse::Mouse;
use std::sync::Arc;

/// The width of a normal key in pixels, when there is room for it.
const UNIT: f32 = 65.0;
/// The space between the window and the keyboard, and between the keyboard's edge and its keys.
const MARGIN: f32 = 24.0;
const PADDING: f32 = 12.0;

/// The size of the keyboard in pixels, and the width of a normal key, when there is `room` for it.
fn measure(caps: &[Cap], room: f32) -> (Vec2, f32) {
    let columns = caps.iter().map(|cap| cap.x + cap.w).fold(0.0, f32::max);
    let rows = caps.iter().map(|cap| cap.y + cap.h).fold(0.0, f32::max);
    let unit = ((room - 2.0 * (MARGIN + PADDING)) / columns).min(UNIT);
    (vec2(columns, rows) * unit + vec2(2.0, 2.0) * PADDING, unit)
}

/// How wide the keyboard is drawn, so what is above and below it can line up with it.
pub fn width(keyboard: Keyboard, room: f32) -> f32 {
    measure(&keyboard.caps(), room).0.x
}

/// Draws the keyboard of the profile. A click selects a key. While `adding`, it makes the key a
/// function key instead.
pub fn show(ui: &mut Ui, model: &mut Model, label: fn(Key) -> String, adding: &mut bool) {
    let caps = model.profile().keyboard.caps();
    let (size, unit) = measure(&caps, ui.available_width());
    let scale = unit / UNIT;

    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::hover());
    let board = Rect::from_center_size(area.center(), size);
    ui.painter().rect_filled(board, 14.0, theme::BOARD);
    let place = |x: f32, y: f32, w: f32, h: f32| {
        Rect::from_min_size(board.min + vec2(PADDING, PADDING) + vec2(x, y) * unit, vec2(w, h) * unit).shrink(3.0)
    };
    let held = match model.layer() {
        Layer::Function(index) => model.profile().function_keys.get(index).map(|function_key| function_key.hold),
        Layer::Normal => None,
    };

    // Clicks come first, so the picture already shows the new selection.
    let mut keys = Vec::with_capacity(caps.len());
    for (index, cap) in caps.iter().enumerate() {
        let rect = place(cap.x, cap.y, cap.w, cap.h);
        let can_click = cap.key.is_some() && cap.key != held && !model.broken();
        let sense = if can_click { Sense::click() } else { Sense::hover() };
        let response = ui.interact(rect, ui.scope_id().with(("key", index)), sense);
        if can_click && response.clicked() {
            match cap.key {
                Some(key) if std::mem::take(adding) => add_function_key(model, key),
                key => model.select(if model.selected() == key { None } else { key }),
            }
        }
        keys.push((cap, rect, can_click, response));
    }

    for (cap, rect, can_click, response) in keys {
        let is_held = cap.key.is_some() && cap.key == held;
        let action = cap.key.and_then(|key| model.action(key)).map(|action| describe(action, label));
        let mut colors = match (is_held, &action) {
            (true, _) => theme::HELD,
            (false, Some(_)) => theme::CHANGED,
            (false, None) => theme::PLAIN,
        };
        if can_click && response.hovered() {
            colors.fill = colors.fill.lerp_to_gamma(Color32::WHITE, 0.4);
        }

        // The tall Enter has a second part, which reaches into the first one.
        let corner =
            cap.corner().map(|(x, y, w, h)| place(x, y, w, h)).map(|corner| corner.with_max_x(rect.center().x));
        let paint = |grow: f32, down: f32, color: Color32| {
            for part in [Some(rect), corner].into_iter().flatten() {
                ui.painter().rect_filled(part.expand(grow).translate(vec2(0.0, down)), 7.0 + grow, color);
            }
        };
        let line = match (cap.key.is_some() && model.selected() == cap.key, response.has_focus()) {
            (true, _) => 3.0,
            (false, true) => 2.0,
            (false, false) => 0.0,
        };
        if line > 0.0 {
            paint(1.0 + line, 0.0, theme::TEXT);
            paint(1.0, 0.0, theme::BOARD);
        }
        paint(0.0, 2.0, colors.shadow);
        paint(0.0, 0.0, colors.fill);

        let name = cap.key.map_or("Fn".into(), label);
        let does = if is_held { Some("Held".into()) } else { action.clone() };
        let room = rect.width() - 14.0;
        let text = fit(ui.painter(), &name, theme::regular(12.0 * scale), room, colors.name);
        ui.painter().galley(pos2(rect.left() + 9.0, rect.top() + 6.0), text, colors.name);
        if let Some(does) = does {
            let text = fit(ui.painter(), &does, theme::semibold(15.0 * scale), room, colors.action);
            ui.painter().galley(pos2(rect.left() + 9.0, rect.bottom() - 6.0 - text.size().y), text, colors.action);
        }

        let mut spoken = cap.key.map_or(name, |key| full_name(key, label));
        if is_held {
            spoken += ", held";
        } else if let Some(action) = action {
            spoken += &format!(", does {action}");
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, can_click, &spoken));
        if cap.key.is_none() {
            response.on_hover_text("Windows never sees this key, so it can't be changed.");
        }
    }
}

/// Makes `key` a function key, or shows its layer if it already is one.
fn add_function_key(model: &mut Model, key: Key) {
    if !model.add_function_key(key)
        && let Some(index) = model.profile().function_keys.iter().position(|function_key| function_key.hold == key)
    {
        model.show(Layer::Function(index));
    }
}

/// The name of a key where it stands alone, so it has to say which Shift it is: "Left Shift".
pub fn full_name(key: Key, label: fn(Key) -> String) -> String {
    match key.modifier() {
        Some(_) if key.info().id.starts_with("Left") => format!("Left {}", label(key)),
        Some(_) => format!("Right {}", label(key)),
        None => label(key),
    }
}

/// What a key does, in a few letters: "Alt F4", "↑" or "Off".
pub fn describe(action: Action, label: fn(Key) -> String) -> String {
    match action {
        Action::Off => "Off".into(),
        Action::Mouse(mouse) => match mouse {
            Mouse::Up => "Move ↑",
            Mouse::Down => "Move ↓",
            Mouse::Left => "Move ←",
            Mouse::Right => "Move →",
            Mouse::LeftClick => "Click",
            // Short, so they can be read on a key.
            Mouse::RightClick => "R click",
            Mouse::MiddleClick => "M click",
            Mouse::ScrollUp => "Scroll ↑",
            Mouse::ScrollDown => "Scroll ↓",
            Mouse::Slow => "Slow",
        }
        .into(),
        Action::Send(mods, sent) => {
            let held = Mods::ALL.into_iter().filter(|(modifier, ..)| mods.has(*modifier));
            let mut names: Vec<String> = held.map(|(.., id)| label(key(id))).collect();
            names.push(label(sent));
            names.join(" ")
        }
    }
}

/// Lays out a text, smaller if it is wider than `room`.
fn fit(painter: &Painter, text: &str, mut font: FontId, room: f32, color: Color32) -> Arc<Galley> {
    loop {
        let galley = painter.layout_no_wrap(text.into(), font.clone(), color);
        if galley.size().x <= room || font.size <= 8.0 {
            return galley;
        }
        font.size -= 0.5;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(key: Key) -> String {
        key.info().label.into()
    }

    #[test]
    fn actions_are_short() {
        for (input, expected) in [
            ("Alt+F4", "Alt F4"),
            ("Ctrl+Shift+F13", "Ctrl Shift F13"),
            ("Up", "↑"),
            ("VolumeUp", "Vol +"),
            ("Off", "Off"),
            ("MouseLeft", "Move ←"),
            ("LeftClick", "Click"),
            ("RightClick", "R click"),
            ("MiddleClick", "M click"),
        ] {
            let action = input.parse::<Action>().unwrap();
            assert_eq!(describe(action, label), expected, "for {input}");
        }
    }
}
