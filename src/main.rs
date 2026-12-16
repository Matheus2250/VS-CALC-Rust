#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use vs_calc_rust::app::{window_icon, App};

fn main() -> eframe::Result {
    vs_calc_rust::update::handle_startup();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("VS Calc")
        .with_inner_size([1360.0, 900.0])
        .with_min_inner_size([900.0, 620.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "VS Calc",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
