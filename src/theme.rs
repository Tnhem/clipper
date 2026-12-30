//! The Windows 11 look: Mica behind the window, see-through cards on top, and Segoe.
//! Everything is black, white or grey, in a dark and a light version.

use eframe::egui::{
    self, epaint::Shadow, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Stroke, TextStyle, Ui,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::Arc;
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
};

pub struct Palette {
    /// Behind everything when Mica isn't available.
    pub solid: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_disabled: Color32,
    pub card: Color32,
    pub card_border: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub control_pressed: Color32,
    pub control_border: Color32,
    /// Menus and tooltips.
    pub flyout: Color32,
    pub flyout_border: Color32,
    /// The Export button, the progress bar and other things that should stand out.
    pub strong: Color32,
    pub strong_hover: Color32,
    pub on_strong: Color32,
    /// The chosen item in a menu.
    pub selected: Color32,
    pub track: Color32,
    pub track_selected: Color32,
}

const fn grey(level: u8, alpha: u8) -> Color32 {
    // Premultiplied, as egui stores colours.
    let c = (level as u16 * alpha as u16 / 255) as u8;
    Color32::from_rgba_premultiplied(c, c, c, alpha)
}

static DARK: Palette = Palette {
    solid: grey(32, 255),
    text: grey(255, 255),
    text_secondary: grey(255, 200),
    text_disabled: grey(255, 93),
    card: grey(255, 13),
    card_border: grey(0, 48),
    control: grey(255, 15),
    control_hover: grey(255, 24),
    control_pressed: grey(255, 8),
    control_border: grey(255, 20),
    flyout: grey(44, 255),
    flyout_border: grey(66, 255),
    strong: grey(255, 255),
    strong_hover: grey(224, 255),
    on_strong: grey(0, 255),
    selected: grey(255, 32),
    track: grey(255, 20),
    track_selected: grey(255, 72),
};

static LIGHT: Palette = Palette {
    solid: grey(243, 255),
    text: grey(0, 228),
    text_secondary: grey(0, 158),
    text_disabled: grey(0, 92),
    card: grey(255, 178),
    card_border: grey(0, 15),
    control: grey(255, 178),
    control_hover: grey(246, 200),
    control_pressed: grey(240, 90),
    control_border: grey(0, 28),
    flyout: grey(252, 255),
    flyout_border: grey(222, 255),
    strong: grey(26, 255),
    strong_hover: grey(58, 255),
    on_strong: grey(255, 255),
    selected: grey(0, 24),
    track: grey(0, 18),
    track_selected: grey(0, 72),
};

pub const CONTROL_RADIUS: u8 = 4;
pub const CARD_RADIUS: u8 = 8;
pub const CONTROL_HEIGHT: f32 = 32.0;

pub fn palette(ui: &Ui) -> &'static Palette {
    of(ui.visuals().dark_mode)
}

fn of(dark: bool) -> &'static Palette {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Ask Windows for the Mica backdrop. False on Windows 10, which doesn't have it.
pub fn enable_mica(window: &impl HasWindowHandle) -> bool {
    let Ok(handle) = window.window_handle() else { return false };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { return false };
    let backdrop = DWMSBT_MAINWINDOW;
    // SAFETY: the window is alive while its handle is borrowed, and the value is passed
    // with its real size.
    let result = unsafe {
        DwmSetWindowAttribute(
            handle.hwnd.get() as _,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            std::ptr::from_ref(&backdrop).cast(),
            std::mem::size_of_val(&backdrop) as u32,
        )
    };
    result >= 0
}

pub fn apply(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::ThemePreference::System);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(theme, |style| set_style(style, of(theme == egui::Theme::Dark)));
    }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    // The icon font is called differently on Windows 10, but has the same symbols.
    for (family, files) in [
        (FontFamily::Proportional, &["segoeui.ttf"][..]),
        (FontFamily::Name("semibold".into()), &["seguisb.ttf"][..]),
        (FontFamily::Name("icons".into()), &["SegoeIcons.ttf", "segmdl2.ttf"][..]),
    ] {
        let mut names = fallback.clone();
        let found = files.iter().find_map(|file| {
            Some((file, std::fs::read(format!("{windows}\\Fonts\\{file}")).ok()?))
        });
        if let Some((file, bytes)) = found {
            fonts.font_data.insert(file.to_string(), Arc::new(FontData::from_owned(bytes)));
            names.insert(0, file.to_string());
        }
        fonts.families.insert(family, names);
    }
    fonts
}

fn set_style(style: &mut egui::Style, p: &Palette) {
    style.text_styles = [
        (TextStyle::Small, 12.0),
        (TextStyle::Body, 14.0),
        (TextStyle::Button, 14.0),
        (TextStyle::Monospace, 13.0),
        (TextStyle::Heading, 20.0),
    ]
    .map(|(name, size)| {
        let font = if name == TextStyle::Heading { semibold(size) } else { FontId::proportional(size) };
        (name, font)
    })
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(11.0, 5.0);
    style.spacing.interact_size.y = CONTROL_HEIGHT;
    style.spacing.menu_margin = egui::Margin::same(4);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style.interaction.selectable_labels = false;

    let v = &mut style.visuals;
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.flyout;
    v.window_stroke = Stroke::new(1.0, p.flyout_border);
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.menu_corner_radius = CornerRadius::same(CARD_RADIUS);
    v.extreme_bg_color = p.flyout;
    v.text_edit_bg_color = Some(p.flyout);
    v.selection.bg_fill = p.selected;
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.weak_text_color = Some(p.text_secondary);

    let w = &mut v.widgets;
    for (state, fill, border, text) in [
        (&mut w.noninteractive, Color32::TRANSPARENT, p.card_border, p.text),
        (&mut w.inactive, p.control, p.control_border, p.text),
        (&mut w.hovered, p.control_hover, p.control_border, p.text),
        (&mut w.active, p.control_pressed, p.control_border, p.text_secondary),
        (&mut w.open, p.control_pressed, p.control_border, p.text),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, border);
        state.fg_stroke = Stroke::new(1.0, text);
        state.corner_radius = CornerRadius::same(CONTROL_RADIUS);
        state.expansion = 0.0;
    }
}
