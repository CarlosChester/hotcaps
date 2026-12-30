//! Colors and fonts. Every color in the editor comes from here.

use eframe::egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Theme, Visuals};
use std::sync::Arc;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const BACKGROUND: Color32 = rgb(0xE9EBEE);
pub const SURFACE: Color32 = rgb(0xF8F9FA);
pub const LINE: Color32 = rgb(0xD6DADE);
pub const TEXT: Color32 = rgb(0x1D2126);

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
    KeyColors { fill: rgb(0xD9501E), shadow: rgb(0x96330E), name: Color32::WHITE, action: Color32::WHITE };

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
    ctx.set_visuals_of(
        Theme::Light,
        Visuals { panel_fill: BACKGROUND, override_text_color: Some(TEXT), ..Visuals::light() },
    );
}
