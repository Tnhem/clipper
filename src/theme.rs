//! The whole look: a handful of flat colours and one font.

use eframe::egui::{
    self, epaint::Shadow, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Stroke, TextStyle,
};
use std::sync::Arc;

pub const BACKGROUND: Color32 = Color32::from_rgb(17, 17, 19);
pub const SURFACE: Color32 = Color32::from_rgb(30, 30, 34);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(42, 42, 48);
pub const TEXT: Color32 = Color32::from_rgb(237, 237, 240);
pub const MUTED: Color32 = Color32::from_rgb(148, 148, 158);
pub const ACCENT: Color32 = Color32::from_rgb(255, 51, 102);
/// The accent mixed into the background, for the selected part of the timeline.
pub const ACCENT_DARK: Color32 = Color32::from_rgb(92, 30, 47);
pub const WARNING: Color32 = Color32::from_rgb(251, 191, 36);

pub const RADIUS: u8 = 4;
pub const CONTROL_HEIGHT: f32 = 28.0;

pub fn apply(ctx: &egui::Context) {
    // Windows' own interface font. egui's built-in one is the fallback.
    let mut fonts = FontDefinitions::default();
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    if let Ok(bytes) = std::fs::read(format!("{windows}\\Fonts\\segoeui.ttf")) {
        fonts.font_data.insert("segoe".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".into());
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, 12.0),
            (TextStyle::Body, 13.0),
            (TextStyle::Button, 13.0),
            (TextStyle::Monospace, 12.0),
            (TextStyle::Heading, 18.0),
        ]
        .map(|(name, size)| {
            let family = match name {
                TextStyle::Monospace => FontFamily::Monospace,
                _ => FontFamily::Proportional,
            };
            (name, FontId::new(size, family))
        })
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = CONTROL_HEIGHT;
        style.interaction.selectable_labels = false;

        let v = &mut style.visuals;
        v.panel_fill = BACKGROUND;
        v.window_fill = SURFACE;
        v.extreme_bg_color = SURFACE;
        v.window_stroke = Stroke::NONE;
        v.window_shadow = Shadow::NONE;
        v.popup_shadow = Shadow::NONE;
        v.menu_corner_radius = CornerRadius::same(RADIUS);
        v.selection.bg_fill = ACCENT_DARK;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        let w = &mut v.widgets;
        for (state, fill) in [
            (&mut w.noninteractive, BACKGROUND),
            (&mut w.inactive, SURFACE),
            (&mut w.hovered, SURFACE_HOVER),
            (&mut w.active, SURFACE_HOVER),
            (&mut w.open, SURFACE_HOVER),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.0, TEXT);
            state.corner_radius = CornerRadius::same(RADIUS);
            state.expansion = 0.0;
        }
    });
}
