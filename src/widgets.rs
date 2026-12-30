//! Controls in the style of Windows 11.

use crate::theme::{self, CARD_RADIUS, CONTROL_HEIGHT, CONTROL_RADIUS};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, ComboBox, CursorIcon, FontId, Layout, Margin, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
};

/// Symbols from Windows' own icon font.
pub mod icon {
    pub const PLAY: &str = "\u{E768}";
    pub const PAUSE: &str = "\u{E769}";
    pub const PREVIOUS: &str = "\u{E892}";
    pub const NEXT: &str = "\u{E893}";
    pub const CHEVRON_DOWN: &str = "\u{E70D}";
    pub const CLOSE: &str = "\u{E711}";
    pub const CHECK: &str = "\u{E73E}";
    pub const WARNING: &str = "\u{E7BA}";
    pub const VIDEO: &str = "\u{E714}";
    pub const SIZE: &str = "\u{E74E}";
    pub const RESOLUTION: &str = "\u{E740}";
    pub const FRAME_RATE: &str = "\u{EC4A}";
    pub const CODEC: &str = "\u{E950}";
    pub const AUDIO: &str = "\u{E8D6}";
    pub const VOLUME: &str = "\u{E767}";
}

/// Width of the control on the right of a settings row.
const ROW_CONTROL_WIDTH: f32 = 136.0;

/// A borderless square button that only shows its background when pointed at.
pub fn icon_button(ui: &mut Ui, icon: &str, name: &str) -> Response {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, CONTROL_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, CONTROL_RADIUS, p.control_pressed);
    } else if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, CONTROL_RADIUS, p.control_hover);
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, theme::icons(16.0), p.text);
    response.on_hover_text(name)
}

/// A full-width button without emphasis.
pub fn wide_button(ui: &mut Ui, text: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    let look = *ui.style().interact(&response);
    ui.painter().rect(rect, CONTROL_RADIUS, look.weak_bg_fill, look.bg_stroke, StrokeKind::Inside);
    let font = FontId::proportional(14.0);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, look.fg_stroke.color);
    response
}

/// The one filled button on screen.
pub fn primary_button(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    let p = theme::palette(ui);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));
    let (fill, color) = if !enabled {
        (p.control, p.text_disabled)
    } else if response.hovered() || response.has_focus() {
        (p.strong_hover, p.on_strong)
    } else {
        (p.strong, p.on_strong)
    };
    ui.painter().rect_filled(rect, CONTROL_RADIUS, fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::semibold(14.0), color);
    response
}

/// Equal-width choices in one box, with a short line under the chosen one.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, choices: &[(T, &str)]) {
    let p = theme::palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), CONTROL_HEIGHT), Sense::hover());
    ui.painter().rect(rect, CONTROL_RADIUS, p.control_pressed, Stroke::new(1.0, p.control_border), StrokeKind::Inside);
    let width = rect.width() / choices.len() as f32;
    for (i, (choice, name)) in choices.iter().enumerate() {
        let left = rect.left() + width * i as f32;
        let item = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
        let response = ui.interact(item, ui.id().with(name), Sense::click());
        let selected = *value == *choice;
        response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, *name));
        if selected {
            ui.painter().rect(item, CONTROL_RADIUS, p.control_hover, Stroke::new(1.0, p.control_border), StrokeKind::Inside);
            let line = Rect::from_center_size(pos2(item.center().x, item.bottom() - 2.5), vec2(16.0, 3.0));
            ui.painter().rect_filled(line, 1.5, p.strong);
        } else if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(item.shrink(3.0), CONTROL_RADIUS, p.control);
        }
        let color = if selected { p.text } else { p.text_secondary };
        ui.painter().text(item.center(), Align2::CENTER_CENTER, name, FontId::proportional(14.0), color);
        if response.clicked() {
            *value = *choice;
        }
    }
}

pub fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = theme::palette(ui);
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.card_border))
        .corner_radius(CONTROL_RADIUS)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

/// One line of settings, as in Windows Settings: icon, name, and a control on the right.
pub fn row(ui: &mut Ui, icon: &str, name: &str, control: impl FnOnce(&mut Ui)) {
    let p = theme::palette(ui);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(RichText::new(icon).font(theme::icons(16.0)).color(p.text));
            ui.label(name);
            ui.with_layout(Layout::right_to_left(Align::Center), control);
        });
    });
}

pub fn dropdown(ui: &mut Ui, id: &str, current: &str, contents: impl FnOnce(&mut Ui)) {
    ComboBox::from_id_salt(id)
        .width(ROW_CONTROL_WIDTH)
        .truncate()
        .selected_text(current)
        .icon(|ui, rect, _, _| {
            let color = theme::palette(ui).text_secondary;
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::CHEVRON_DOWN, theme::icons(10.0), color);
        })
        .show_ui(ui, |ui| {
            // Menu items are plain until pointed at, unlike buttons.
            let w = &mut ui.visuals_mut().widgets;
            for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                state.bg_stroke = Stroke::NONE;
            }
            ui.spacing_mut().item_spacing.y = 2.0;
            contents(ui);
        });
}

pub fn number(ui: &mut Ui, value: egui::DragValue) -> Response {
    ui.add_sized(vec2(ROW_CONTROL_WIDTH, CONTROL_HEIGHT - 2.0), value)
}

pub fn progress_bar(ui: &mut Ui, fraction: f32) {
    let p = theme::palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    ui.painter().rect_filled(rect, 1.5, p.track);
    let done = Rect::from_min_size(rect.min, vec2(rect.width() * fraction, rect.height()));
    ui.painter().rect_filled(done, 1.5, p.strong);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Playhead,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimelineEvent {
    Grab,
    Move(Part, f64),
    Release,
}

/// Room for a handle at each end of the timeline.
pub const TIMELINE_INSET: f32 = 12.0;

/// The trim bar: drag the grips to trim, click or drag elsewhere to seek.
pub fn timeline(ui: &mut Ui, duration: f64, now: f64, start: f64, end: f64) -> Vec<TimelineEvent> {
    let palette = theme::palette(ui);
    let (area, track) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click_and_drag());
    track.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, "Timeline"));
    let bar = area.shrink2(vec2(TIMELINE_INSET, 4.0));
    let x = |t: f64| bar.left() + bar.width() * (t / duration).clamp(0.0, 1.0) as f32;
    let time = |x: f32| f64::from(((x - bar.left()) / bar.width()).clamp(0.0, 1.0)) * duration;

    // The grips sit outside the selection, so even a tiny one keeps both reachable.
    let start_grip = Rect::from_min_max(pos2(x(start) - TIMELINE_INSET, bar.top()), pos2(x(start), bar.bottom()));
    let end_grip = Rect::from_min_max(pos2(x(end), bar.top()), pos2(x(end) + TIMELINE_INSET, bar.bottom()));
    let handle = |ui: &mut Ui, grip: Rect, name: &str| {
        let r = ui.interact(grip.expand2(vec2(2.0, 4.0)), ui.id().with(name), Sense::drag());
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, name));
        r.on_hover_cursor(CursorIcon::ResizeHorizontal)
    };
    let start_handle = handle(ui, start_grip, "Start");
    let end_handle = handle(ui, end_grip, "End");

    let p = ui.painter();
    p.rect_filled(area.shrink2(vec2(0.0, 4.0)), CARD_RADIUS - 2, palette.track);
    let selection = Rect::from_min_max(pos2(x(start), bar.top()), pos2(x(end), bar.bottom()));
    p.rect_filled(selection, 0.0, palette.track_selected);
    let r = CARD_RADIUS - 2;
    for (grip, response, corners) in [
        (start_grip, &start_handle, egui::CornerRadius { nw: r, sw: r, ne: 0, se: 0 }),
        (end_grip, &end_handle, egui::CornerRadius { nw: 0, sw: 0, ne: r, se: r }),
    ] {
        let active = response.hovered() || response.dragged();
        p.rect_filled(grip, corners, if active { palette.strong_hover } else { palette.strong });
        let notch = Rect::from_center_size(grip.center(), vec2(2.0, 14.0));
        p.rect_filled(notch, 1.0, palette.on_strong);
    }
    let head = Rect::from_center_size(pos2(x(now), area.center().y), vec2(3.0, area.height()));
    // A dark edge keeps it visible on top of the white grips and selection.
    p.rect_filled(head.expand(1.0), 2.5, palette.on_strong);
    p.rect_filled(head, 1.5, palette.strong);

    let mut events = Vec::new();
    for (response, part) in [(track, Part::Playhead), (start_handle, Part::Start), (end_handle, Part::End)] {
        let pointer = response.interact_pointer_pos();
        if response.drag_started() {
            events.push(TimelineEvent::Grab);
        }
        if let (true, Some(pointer)) = (response.dragged() || response.clicked(), pointer) {
            events.push(TimelineEvent::Move(part, time(pointer.x)));
        }
        if response.drag_stopped() {
            events.push(TimelineEvent::Release);
        }
    }
    events
}

/// A picture with rounded corners.
pub fn rounded_image(ui: &Ui, texture: egui::TextureId, rect: Rect) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let shape = egui::epaint::RectShape::filled(rect, CARD_RADIUS, Color32::WHITE).with_texture(texture, uv);
    ui.painter().add(shape);
}
