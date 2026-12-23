#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod hub;
mod keys;
mod model;
mod platform;
mod recorder;
mod store;
mod theme;
mod widgets;

fn main() -> eframe::Result {
    platform::prepare();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("the icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Clickreel")
            .with_app_id("clickreel")
            .with_inner_size([1000.0, 660.0])
            .with_min_inner_size([940.0, 560.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("Clickreel", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
