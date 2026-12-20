//! The Halation editor: pick images, tune the film, see the print.

mod app;
mod params;
mod render;
mod session;
mod sidecar;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut folder = None;
    let mut image = None;
    let mut screenshot = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => screenshot = args.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!("usage: halation-editor [FOLDER | IMAGE] [--screenshot out.png]");
                return Ok(());
            }
            other => {
                let p = PathBuf::from(other);
                if p.is_dir() {
                    folder = Some(p);
                } else {
                    image = Some(p);
                }
            }
        }
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1500.0, 900.0])
            .with_title("Halation"),
        ..Default::default()
    };
    eframe::run_native(
        "Halation",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, folder, image, screenshot)))),
    )
}
