//! The few custom-drawn controls.

use crate::theme;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense, Shape,
    Stroke, Ui, WidgetInfo, WidgetType,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    PreviousFrame,
    NextFrame,
    MarkIn,
    MarkOut,
    Close,
}

pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, theme::CONTROL_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::SURFACE_HOVER);
    }
    draw_icon(ui, icon, rect.center());
    response.on_hover_text(name)
}

fn draw_icon(ui: &Ui, icon: Icon, c: Pos2) {
    let p = ui.painter();
    let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
    let stroke = Stroke::new(1.5, theme::TEXT);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
    };
    match icon {
        Icon::Play => {
            let points = vec![at(-4.0, -6.0), at(6.0, 0.0), at(-4.0, 6.0)];
            p.add(Shape::convex_polygon(points, theme::TEXT, Stroke::NONE));
        }
        Icon::Pause => {
            for x in [-3.5, 3.5] {
                p.rect_filled(Rect::from_center_size(at(x, 0.0), vec2(3.0, 12.0)), 0.0, theme::TEXT);
            }
        }
        Icon::PreviousFrame => {
            line(&[(3.0, -5.0), (-2.0, 0.0), (3.0, 5.0)]);
            line(&[(-5.0, -5.0), (-5.0, 5.0)]);
        }
        Icon::NextFrame => {
            line(&[(-3.0, -5.0), (2.0, 0.0), (-3.0, 5.0)]);
            line(&[(5.0, -5.0), (5.0, 5.0)]);
        }
        Icon::MarkIn => line(&[(3.0, -6.0), (-2.0, -6.0), (-2.0, 6.0), (3.0, 6.0)]),
        Icon::MarkOut => line(&[(-3.0, -6.0), (2.0, -6.0), (2.0, 6.0), (-3.0, 6.0)]),
        Icon::Close => {
            line(&[(-4.0, -4.0), (4.0, 4.0)]);
            line(&[(4.0, -4.0), (-4.0, 4.0)]);
        }
    }
}

/// A word that lights up, with a thin line under the chosen one.
pub fn tab(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let font = FontId::proportional(13.0);
    let width = ui.painter().layout_no_wrap(text.into(), font.clone(), theme::TEXT).size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::CONTROL_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, text));
    let bright = selected || response.hovered() || response.has_focus();
    let color = if bright { theme::TEXT } else { theme::MUTED };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    if selected {
        let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.right_bottom());
        ui.painter().rect_filled(line, 0.0, theme::ACCENT);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The one filled button on screen.
pub fn primary_button(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    let (fill, color) = if enabled {
        (theme::ACCENT, Color32::WHITE)
    } else {
        (theme::SURFACE, theme::MUTED)
    };
    let button = egui::Button::new(egui::RichText::new(text).color(color))
        .fill(fill)
        .min_size(vec2(96.0, theme::CONTROL_HEIGHT));
    ui.add_enabled(enabled, button)
}

pub fn progress_bar(ui: &mut Ui, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::SURFACE);
    let done = Rect::from_min_size(rect.min, vec2(rect.width() * fraction, rect.height()));
    ui.painter().rect_filled(done, 0.0, theme::ACCENT);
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

/// The clip as a flat bar: drag the ends to trim, click or drag elsewhere to seek.
pub fn timeline(ui: &mut Ui, duration: f64, now: f64, start: f64, end: f64) -> Vec<TimelineEvent> {
    const HANDLE: f32 = 4.0;
    const GRAB: f32 = 14.0;
    let (area, track) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click_and_drag());
    track.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, "Timeline"));
    // Room for the handles at both ends.
    let bar = area.shrink2(vec2(HANDLE, 4.0));
    let x = |t: f64| bar.left() + bar.width() * (t / duration).clamp(0.0, 1.0) as f32;
    let time = |x: f32| f64::from(((x - bar.left()) / bar.width()).clamp(0.0, 1.0)) * duration;

    // The grab zones sit outside the selection, so even a tiny one keeps both reachable.
    let start_zone = Rect::from_min_max(pos2(x(start) - GRAB, area.top()), pos2(x(start) + 2.0, area.bottom()));
    let end_zone = Rect::from_min_max(pos2(x(end) - 2.0, area.top()), pos2(x(end) + GRAB, area.bottom()));
    let handle = |ui: &mut Ui, zone: Rect, name: &str| {
        let r = ui.interact(zone, ui.id().with(name), Sense::drag());
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Slider, true, name));
        r.on_hover_cursor(CursorIcon::ResizeHorizontal)
    };
    let start_handle = handle(ui, start_zone, "Start");
    let end_handle = handle(ui, end_zone, "End");

    let p = ui.painter();
    p.rect_filled(bar, 0.0, theme::SURFACE);
    let selection = Rect::from_min_max(pos2(x(start), bar.top()), pos2(x(end), bar.bottom()));
    p.rect_filled(selection, 0.0, theme::ACCENT_DARK);
    for (left, right) in [(x(start) - HANDLE, x(start)), (x(end), x(end) + HANDLE)] {
        let r = Rect::from_min_max(pos2(left, bar.top()), pos2(right, bar.bottom()));
        p.rect_filled(r, 0.0, theme::ACCENT);
    }
    let head = Rect::from_center_size(pos2(x(now), area.center().y), vec2(2.0, area.height()));
    p.rect_filled(head, 0.0, theme::TEXT);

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
