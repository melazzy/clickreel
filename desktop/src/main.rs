#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod hub;
mod icons;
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
    let loaded = store::load();
    let mode = loaded.0.profiles[loaded.0.current].mode;
    let trusted = platform::allowed();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Clickreel")
            .with_app_id("clickreel")
            .with_inner_size(app::window_size(mode, trusted))
            .with_min_inner_size(app::least_size(mode, trusted))
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("Clickreel", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, loaded)))))
}
