//! Colors and fonts. Every color in the editor comes from here.

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme, Visuals,
    vec2,
};
use std::sync::Arc;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const BACKGROUND: Color32 = rgb(0xE9EBEE);
pub const SURFACE: Color32 = rgb(0xF8F9FA);
pub const LINE: Color32 = rgb(0xD6DADE);
pub const TEXT: Color32 = rgb(0x1D2126);

/// Text that matters less: hints, and tabs that aren't shown.
pub const QUIET: Color32 = rgb(0x4A525B);
/// The tab of the function key that is shown. The same color as that key.
pub const ACCENT: Color32 = rgb(0xD9501E);
/// Behind a button of the panel that is on or chosen.
pub const CHOSEN: Color32 = rgb(0xFFF4EF);
/// The switch and its text while Layerkey is on.
pub const ON: Color32 = rgb(0x2F8A50);
pub const ON_TEXT: Color32 = rgb(0x23703F);
/// The switch while Layerkey is off.
pub const OFF: Color32 = rgb(0x8A929B);
pub const ERROR: Color32 = rgb(0xA3260F);
pub const ERROR_SURFACE: Color32 = rgb(0xFDEBE7);

const BUTTON: Color32 = Color32::WHITE;
const BUTTON_HOVERED: Color32 = rgb(0xF1F3F5);
const BUTTON_PRESSED: Color32 = rgb(0xE3E6EA);
const BUTTON_LINE: Color32 = rgb(0xCBD0D6);

/// The panel behind the keys.
pub const BOARD: Color32 = rgb(0xC9CED4);

/// The colors of one key.
#[derive(Clone, Copy)]
pub struct KeyColors {
    pub fill: Color32,
    pub shadow: Color32,
    pub name: Color32,
    /// The text that says what the key does.
    pub action: Color32,
}
/// A key that keeps its normal job.
pub const PLAIN: KeyColors =
    KeyColors { fill: rgb(0xE6E9EC), shadow: rgb(0xA9B0B8), name: rgb(0x59616A), action: rgb(0xB63D10) };
/// A key that is changed on the layer that is shown.
pub const CHANGED: KeyColors =
    KeyColors { fill: rgb(0xFBFCFC), shadow: rgb(0xA9B0B8), name: rgb(0x6A727B), action: rgb(0xB63D10) };
/// The function key whose layer is shown.
pub const HELD: KeyColors =
    KeyColors { fill: ACCENT, shadow: rgb(0x96330E), name: Color32::WHITE, action: Color32::WHITE };

/// Text in the regular weight.
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Text in the heavier weight, for titles, buttons and what a key does.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Uses the font of Windows. If it is missing, the built-in font of egui takes over.
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (family, file) in
        [(FontFamily::Proportional, "segoeui.ttf"), (FontFamily::Name("semibold".into()), "seguisb.ttf")]
    {
        let mut names = fallback.clone();
        let folder = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        if let Ok(data) = std::fs::read(format!(r"{folder}\Fonts\{file}")) {
            fonts.font_data.insert(file.into(), Arc::new(FontData::from_owned(data)));
            names.insert(0, file.into());
        }
        fonts.families.insert(family, names);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(Theme::Light);
    let mut visuals = Visuals { panel_fill: BACKGROUND, override_text_color: Some(TEXT), ..Visuals::light() };
    let widgets = &mut visuals.widgets;
    for (look, fill) in [
        (&mut widgets.inactive, BUTTON),
        (&mut widgets.hovered, BUTTON_HOVERED),
        (&mut widgets.active, BUTTON_PRESSED),
        (&mut widgets.open, BUTTON_PRESSED),
    ] {
        look.weak_bg_fill = fill;
        look.bg_stroke = Stroke::new(1.0, BUTTON_LINE);
        look.corner_radius = CornerRadius::same(7);
        look.expansion = 0.0;
    }
    visuals.selection.bg_fill = BUTTON_PRESSED;
    ctx.set_visuals_of(Theme::Light, visuals);
    ctx.style_mut_of(Theme::Light, |style| {
        // Without animations, the window is only drawn again when something changes. Drawing is slow
        // on a PC without a graphics card.
        style.animation_time = 0.0;
        style.text_styles.insert(TextStyle::Body, regular(14.0));
        style.text_styles.insert(TextStyle::Button, semibold(14.0));
        style.spacing.button_padding = vec2(14.0, 6.0);
        style.spacing.interact_size.y = 34.0;
        // A thin scroll bar shows that there is more, also while the mouse is elsewhere.
        style.spacing.scroll.floating_width = 4.0;
        style.spacing.scroll.foreground_color = true;
        style.spacing.scroll.dormant_handle_opacity = 0.4;
    });
}
