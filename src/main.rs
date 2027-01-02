//! Schola Sumeriana : apprendre à lire et à tracer le cunéiforme sumérien.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clay;
mod data;
mod exercise;
mod phonetics;
mod progress;
mod screens;
mod seal;
mod session;
mod theme;
mod tour;
mod trace;
mod tracing;
mod voice;

use eframe::egui;

fn main() -> eframe::Result {
    // Sert à `tools/voix` : la liste des sons à enregistrer.
    if std::env::args().nth(1).as_deref() == Some("--lister-sons") {
        print!("{}", phonetics::listing());
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("icône embarquée");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Schola Sumeriana")
            .with_app_id("schola-sumeriana")
            .with_icon(icon)
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([1000.0, 680.0]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "schola-sumeriana",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
