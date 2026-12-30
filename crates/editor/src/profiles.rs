//! The profile menu in the bar, and the dialogs it opens.

use crate::files::Files;
use crate::model::Model;
use crate::panel::{self, Look};
use crate::{keyboard, theme};
use eframe::egui::style::ScrollAnimation;
use eframe::egui::text::{CCursorRange, LayoutJob, TextWrapping};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    self, Button, Context, Frame, Id, Margin, Modal, Modifiers, Popup, Response, RichText, Role, ScrollArea, Stroke,
    StrokeKind, TextEdit, TextStyle, TextWrapMode, Ui, WidgetInfo, vec2,
};
use layerkey_core::keys::{Action, Key};
use layerkey_core::profile::{Bindings, Profile};
use layerkey_core::store::{clean_name, read_profile};
use std::mem::discriminant;

/// The widths of the dialogs, and the room between their edge and what is in them.
const WIDTH: f32 = 420.0;
const WIDE: f32 = 560.0;
const PADDING: i8 = 22;
/// How far one press of an arrow key and of a page key scrolls the list of an import.
const LINE_STEP: f32 = 40.0;
const PAGE_STEP: f32 = 240.0;

/// What was chosen in the menu.
pub enum Command {
    Open(String),
    New,
    Duplicate,
    Rename,
    Import,
    Export,
    Delete,
}

enum Dialog {
    New(String),
    Rename {
        name: String,
        error: Option<String>,
    },
    Delete {
        error: Option<String>,
    },
    /// Nothing of the file is saved before "Import" is clicked.
    Import {
        name: String,
        profile: Profile,
    },
    /// The file that was chosen isn't a profile.
    Refused,
}

/// The dialog that is open, if one is.
pub struct State {
    files: Files,
    dialog: Option<Dialog>,
    /// The dialog was just opened, so its first control gets the focus.
    fresh: bool,
}

/// The menu button and what is in it. The name on the button is cut so it isn't wider than `room`.
pub fn menu(ui: &mut Ui, model: &Model, room: f32) -> Option<Command> {
    let shown = &model.settings().profile;
    let spoken = format!("Profile: {shown}");
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::simple_singleline(spoken.clone(), font, theme::TEXT);
    job.wrap = TextWrapping::truncate_at_width(room);
    let text = ui.painter().layout_job(job);

    let mut command = None;
    let response = ui.menu_button(text, |ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        // What is below the list takes this much, so it stays in sight however long the list is.
        let height = (ui.ctx().content_rect().height() - 330.0).max(80.0);
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            for name in model.names() {
                let current = name == *shown;
                let response = ui.selectable_label(current, &name);
                if item(ui, response) && !current {
                    command = Some(Command::Open(name));
                }
            }
        });
        ui.separator();
        let healthy = !model.broken();
        for (text, enabled, chosen) in [
            ("New profile…", true, Command::New),
            ("Duplicate", healthy, Command::Duplicate),
            ("Rename…", true, Command::Rename),
            ("Import…", true, Command::Import),
            ("Export…", healthy, Command::Export),
        ] {
            let response = ui.add_enabled(enabled, Button::new(text));
            if item(ui, response) {
                command = Some(chosen);
            }
        }
        ui.separator();
        let response = ui.button("Delete…");
        if item(ui, response) {
            command = Some(Command::Delete);
        }
    });
    let response = response.response;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &spoken));
    response.on_hover_text(shown);
    command
}

/// What every line of the menu does. Returns whether it was chosen, which closes the menu.
fn item(ui: &mut Ui, response: Response) -> bool {
    // Tab can reach a line that is scrolled out of sight.
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect, 7.0, Stroke::new(2.0, theme::TEXT), StrokeKind::Inside);
    }
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}

impl State {
    pub fn new(files: Files) -> State {
        State { files, dialog: None, fresh: false }
    }

    pub fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// Closes the dialog. What it asked was about the profile that was shown before.
    pub fn close(&mut self) {
        self.dialog = None;
    }

    /// Does what was chosen in the menu, or opens the dialog that asks about it first.
    pub fn run(&mut self, ctx: &Context, model: &mut Model, command: Command) {
        Popup::close_all(ctx);
        let dialog = match command {
            Command::Open(name) => {
                model.open_profile(&name);
                None
            }
            Command::New => Some(Dialog::New("New profile".into())),
            Command::Duplicate => {
                model.duplicate();
                None
            }
            Command::Rename => Some(Dialog::Rename { name: model.settings().profile.clone(), error: None }),
            Command::Delete => Some(Dialog::Delete { error: None }),
            Command::Import => (self.files.open)().map(|path| match read_profile(&path) {
                Ok(profile) => {
                    let name = clean_name(&path.file_stem().unwrap_or_default().to_string_lossy());
                    Dialog::Import { name, profile }
                }
                Err(_) => Dialog::Refused,
            }),
            Command::Export => {
                if let Some(path) = (self.files.save)(&model.settings().profile) {
                    model.export_and_report(&path);
                }
                None
            }
        };
        self.fresh = dialog.is_some();
        self.dialog = dialog;
        ctx.request_repaint();
    }

    /// Draws the dialog that is open.
    pub fn show(&mut self, ctx: &Context, model: &mut Model, label: fn(Key) -> String) {
        let Some(dialog) = &mut self.dialog else { return };
        let fresh = &mut self.fresh;
        let width = if matches!(dialog, Dialog::Import { .. }) { WIDE } else { WIDTH };
        let frame = Frame::popup(&ctx.global_style()).fill(theme::SURFACE).corner_radius(12).inner_margin(PADDING);
        // Each dialog has its own place, so none starts with the size of another.
        let id = Id::unique(("dialog", discriminant(dialog)));
        let response = Modal::new(id).frame(frame).show(ctx, |ui| {
            ui.set_width(width - 2.0 * f32::from(PADDING));
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            match dialog {
                Dialog::New(name) => new_profile(ui, model, name, fresh),
                Dialog::Rename { name, error } => rename(ui, model, name, error, fresh),
                Dialog::Delete { error } => delete(ui, model, error, fresh),
                Dialog::Import { name, profile } => import(ui, model, label, name, profile, fresh),
                Dialog::Refused => refused(ui, fresh),
            }
        });
        if response.should_close() || response.inner {
            self.dialog = None;
            ctx.request_repaint();
        }
    }
}

// Each dialog returns whether it is done and can close.

fn new_profile(ui: &mut Ui, model: &mut Model, name: &mut String, fresh: &mut bool) -> bool {
    panel::title(ui, "New profile");
    let (_, entered) = name_field(ui, name, fresh);
    let ready = !name.trim().is_empty();
    let (cancel, main) = buttons(ui, "Create", ready);
    if ready && (entered || main.clicked()) {
        model.create(name);
        return true;
    }
    // Enter leaves the field. It goes back when there is nothing to do.
    *fresh |= entered;
    cancel.clicked()
}

fn rename(ui: &mut Ui, model: &mut Model, name: &mut String, error: &mut Option<String>, fresh: &mut bool) -> bool {
    panel::title(ui, "Rename profile");
    let (changed, entered) = name_field(ui, name, fresh);
    if changed {
        *error = None;
    }
    show_error(ui, error.as_deref());
    let ready = !name.trim().is_empty();
    let (cancel, main) = buttons(ui, "Rename", ready);
    if ready && (entered || main.clicked()) {
        match model.rename(name) {
            Ok(()) => return true,
            Err(why) => *error = Some(why),
        }
        ui.ctx().request_repaint();
    }
    *fresh |= entered;
    cancel.clicked()
}

fn delete(ui: &mut Ui, model: &mut Model, error: &mut Option<String>, fresh: &mut bool) -> bool {
    panel::title(ui, &format!("Delete \"{}\"?", model.settings().profile));
    ui.label("This can't be undone.");
    show_error(ui, error.as_deref());
    let (cancel, main) = buttons(ui, "Delete", true);
    focus(ui, &cancel, fresh);
    if main.clicked() {
        match model.delete() {
            Ok(()) => return true,
            Err(why) => *error = Some(why),
        }
        ui.ctx().request_repaint();
    }
    cancel.clicked()
}

fn import(
    ui: &mut Ui,
    model: &mut Model,
    label: fn(Key) -> String,
    name: &mut String,
    profile: &Profile,
    fresh: &mut bool,
) -> bool {
    panel::title(ui, "Import a profile");
    // The list of changes can be scrolled with the keyboard. Read before the text field can.
    let scroll = ui.input_mut(|input| {
        let mut pressed = |key| input.count_and_consume_key(Modifiers::NONE, key) as f32;
        (pressed(egui::Key::ArrowUp) - pressed(egui::Key::ArrowDown)) * LINE_STEP
            + (pressed(egui::Key::PageUp) - pressed(egui::Key::PageDown)) * PAGE_STEP
    });
    let (_, entered) = name_field(ui, name, fresh);
    let keyboard = profile.keyboard;
    panel::quiet(ui, &format!("For a {} keyboard, {}", keyboard.size.label(), keyboard.shape.label()));
    changes(ui, profile, label, scroll);
    let ready = !name.trim().is_empty();
    let (cancel, main) = buttons(ui, "Import", ready);
    if ready && (entered || main.clicked()) {
        model.add(name, profile);
        return true;
    }
    *fresh |= entered;
    cancel.clicked()
}

fn refused(ui: &mut Ui, fresh: &mut bool) -> bool {
    panel::title(ui, "This file can't be imported");
    ui.label("It isn't a Layerkey profile, it is damaged, or it was made by a newer version of Layerkey.");
    ui.add_space(8.0);
    let close = ui
        .horizontal(|ui| {
            ui.spacing_mut().interact_size.y = panel::NORMAL;
            ui.add_space(ui.available_width() - panel::width(ui, "Close", panel::NORMAL) - ui.spacing().item_spacing.x);
            dialog_button(ui, "Close", Look::Primary, true)
        })
        .inner;
    focus(ui, &close, fresh);
    close.clicked()
}

/// Everything an imported profile changes, so nobody imports something they haven't seen.
fn changes(ui: &mut Ui, profile: &Profile, label: fn(Key) -> String, scroll: f32) {
    if profile.keys.is_empty() && profile.function_keys.is_empty() {
        ui.label("This profile doesn't change any keys.");
        return;
    }
    let frame = Frame::new().stroke(Stroke::new(1.0, theme::LINE)).corner_radius(8.0).inner_margin(Margin::same(10));
    frame.show(ui, |ui| {
        ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
            if scroll != 0.0 {
                ui.scroll_with_delta_animation(vec2(0.0, scroll), ScrollAnimation::none());
            }
            if !profile.keys.is_empty() {
                heading(ui, "Normal keys");
                lines(ui, &profile.keys, label);
            }
            for function_key in &profile.function_keys {
                heading(ui, &format!("Hold {}", keyboard::full_name(function_key.hold, label)));
                let tap = function_key.tap.map_or("Nothing".into(), |tap| keyboard::describe(tap, label));
                ui.label(format!("Pressed on its own → {tap}"));
                lines(ui, &function_key.keys, label);
            }
        });
    });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).font(theme::semibold(14.0)));
}

/// One line for each key that is changed, in three columns.
fn lines(ui: &mut Ui, keys: &Bindings, label: fn(Key) -> String) {
    let keys: Vec<(&Key, &Action)> = keys.iter().collect();
    for row in keys.chunks(3) {
        ui.columns(3, |columns| {
            for (column, (key, action)) in columns.iter_mut().zip(row) {
                let name = panel::spoken_name(**key, label);
                column.label(format!("{name} → {}", keyboard::describe(**action, label)));
            }
        });
    }
}

/// The field for a name. Returns whether the text changed, and whether Enter was pressed in it.
fn name_field(ui: &mut Ui, name: &mut String, fresh: &mut bool) -> (bool, bool) {
    let title = ui.label("Name");
    let id = ui.make_persistent_id("name");
    // While a dialog is measured, in its first frame, nothing in it can have the focus.
    if *fresh && !ui.is_sizing_pass() {
        *fresh = false;
        ui.memory_mut(|memory| memory.request_focus(id));
        // The dialog was measured before it was drawn like this, so it is drawn once more.
        ui.ctx().request_repaint();
        let mut state = TextEditState::default();
        state.cursor.set_char_range(Some(CCursorRange::select_all_str(name)));
        state.store(ui.ctx(), id);
    }
    let field = TextEdit::singleline(name).id(id).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8));
    let response = ui.add(field).labelled_by(title.id);
    let entered = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if entered {
        ui.ctx().request_repaint();
    }
    (response.changed(), entered)
}

fn show_error(ui: &mut Ui, error: Option<&str>) {
    if let Some(error) = error {
        ui.label(RichText::new(error).color(theme::ERROR));
    }
}

/// "Cancel" and the main button, at the right.
fn buttons(ui: &mut Ui, main: &str, ready: bool) -> (Response, Response) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = panel::NORMAL;
        let widths = panel::width(ui, "Cancel", panel::NORMAL) + panel::width(ui, main, panel::NORMAL);
        ui.add_space(ui.available_width() - widths - ui.spacing().item_spacing.x);
        let cancel = dialog_button(ui, "Cancel", Look::Plain, true);
        let look = if ready { Look::Primary } else { Look::Disabled };
        (cancel, dialog_button(ui, main, look, ready))
    })
    .inner
}

fn dialog_button(ui: &mut Ui, text: &str, look: Look, enabled: bool) -> Response {
    let response = panel::button(ui, text, look, panel::NORMAL);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    response
}

/// Gives a button of a dialog that was just opened the focus.
fn focus(ui: &Ui, response: &Response, fresh: &mut bool) {
    if *fresh && !ui.is_sizing_pass() {
        *fresh = false;
        response.request_focus();
        ui.ctx().request_repaint();
    }
}
