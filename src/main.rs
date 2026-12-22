#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod history;
mod model;
mod ui;

use eframe::egui;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/app-icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Omninotes — Pure Rust Stylus & AI Notes Studio")
        .with_inner_size([1240.0, 740.0])
        .with_min_inner_size([640.0, 480.0])
        .with_position([40.0, 24.0])
        .with_transparent(false);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        persist_window: false,
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "Omninotes",
        options,
        Box::new(|cc| Ok(Box::new(app::OmninotesApp::new(cc)))),
    )
}
