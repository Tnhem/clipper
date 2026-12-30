#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod export;
mod media;
mod plan;
mod player;
mod process;
mod sound;
mod theme;
mod widgets;

#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod export_tests;
#[cfg(test)]
mod player_tests;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the bundled icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Clipper")
            .with_icon(icon)
            .with_inner_size([1240.0, 760.0])
            .with_min_inner_size([900.0, 560.0])
            // Lets the Mica backdrop show through.
            .with_transparent(true)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    // Also makes "Open with" and dropping a video onto the exe work.
    let file = std::env::args_os().nth(1).map(Into::into);
    eframe::run_native(
        "Clipper",
        options,
        Box::new(|cc| {
            let mica = theme::enable_mica(cc);
            Ok(Box::new(app::App::new(&cc.egui_ctx, file, mica)))
        }),
    )
}
