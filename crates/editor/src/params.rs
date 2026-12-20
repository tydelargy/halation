//! The film controls. Each function draws widgets for part of a stock and
//! returns `true` when something changed.

use eframe::egui::{self, Slider, Ui};
use hl_film::{Emulsion, FilmStock};

const LAYER_NAMES: [&str; 3] = [
    "Red-sensitive layer (forms cyan)",
    "Green-sensitive layer (forms magenta)",
    "Blue-sensitive layer (forms yellow)",
];

fn slider(ui: &mut Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>) -> bool {
    ui.add(Slider::new(value, range).text(label)).changed()
}

fn log_slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
) -> bool {
    ui.add(Slider::new(value, range).logarithmic(true).text(label))
        .changed()
}

/// Draw the whole stock editor.
pub fn stock_ui(ui: &mut Ui, stock: &mut FilmStock) -> bool {
    let mut changed = false;

    ui.collapsing("Negative", |ui| {
        changed |= slider(ui, "exposure (EV)", &mut stock.exposure_ev, -4.0..=4.0);
        changed |= emulsion_ui(ui, &mut stock.negative, "neg");
    });

    ui.collapsing("Inter-layer inhibition", |ui| {
        ui.label(
            "A strongly developed layer holds back its neighbours, which makes colours purer.",
        );
        let mut k = {
            let m = &stock.interlayer.inhibition;
            (m[0][1] + m[0][2] + m[1][0] + m[1][2] + m[2][0] + m[2][1]) / 6.0
        };
        if slider(ui, "strength", &mut k, 0.0..=0.6) {
            for (i, row) in stock.interlayer.inhibition.iter_mut().enumerate() {
                for (j, cell) in row.iter_mut().enumerate() {
                    *cell = if i == j { 0.0 } else { k };
                }
            }
            changed = true;
        }
    });

    ui.collapsing("Scatter", |ui| {
        changed |= slider(ui, "amount", &mut stock.scatter.amount, 0.0..=1.0);
        changed |= log_slider(
            ui,
            "radius (frame)",
            &mut stock.scatter.radius,
            0.0002..=0.01,
        );
    });

    egui::CollapsingHeader::new("Halation")
        .default_open(true)
        .show(ui, |ui| {
            ui.label("Light that bounced off the film base and re-exposed the layers.");
            let [r, g, b] = &mut stock.halation.strength;
            changed |= slider(ui, "red layer", r, 0.0..=1.0);
            changed |= slider(ui, "green layer", g, 0.0..=1.0);
            changed |= slider(ui, "blue layer", b, 0.0..=0.2);
            changed |= log_slider(
                ui,
                "core radius (frame)",
                &mut stock.halation.radius,
                0.0005..=0.05,
            );
            changed |= log_slider(
                ui,
                "tail radius (frame)",
                &mut stock.halation.tail_radius,
                0.002..=0.2,
            );
            changed |= slider(
                ui,
                "tail weight",
                &mut stock.halation.tail_weight,
                0.0..=1.0,
            );
        });

    ui.collapsing("Grain", |ui| {
        changed |= slider(ui, "amount", &mut stock.grain.amount, 0.0..=0.05);
        changed |= log_slider(ui, "size (frame)", &mut stock.grain.size, 0.0002..=0.004);
        let mut seed = stock.grain.seed as f64;
        if slider(ui, "seed", &mut seed, 0.0..=999.0) {
            stock.grain.seed = seed as u64;
            changed = true;
        }
    });

    ui.collapsing("Print", |ui| {
        changed |= slider(
            ui,
            "exposure (EV)",
            &mut stock.print.exposure_ev,
            -3.0..=3.0,
        );
        ui.label("Printer lights. More light in a channel makes the print less of that colour.");
        let [r, g, b] = &mut stock.print.lights_ev;
        changed |= slider(ui, "red light (EV)", r, -2.0..=2.0);
        changed |= slider(ui, "green light (EV)", g, -2.0..=2.0);
        changed |= slider(ui, "blue light (EV)", b, -2.0..=2.0);
        changed |= slider(
            ui,
            "mid-gray reflectance",
            &mut stock.print.gray_reflectance,
            0.05..=0.5,
        );
        changed |= emulsion_ui(ui, &mut stock.print.emulsion, "print");
    });

    changed
}

/// Controls for the three layers of an emulsion.
fn emulsion_ui(ui: &mut Ui, e: &mut Emulsion, id: &str) -> bool {
    let mut changed = false;

    // One slider for the contrast of all layers at once is the common need.
    let mut gamma = e.layers.iter().map(|l| l.curve.gamma).sum::<f64>() / 3.0;
    if slider(ui, "contrast (gamma, all layers)", &mut gamma, 0.2..=4.0) {
        let ratio = gamma / (e.layers.iter().map(|l| l.curve.gamma).sum::<f64>() / 3.0);
        for l in &mut e.layers {
            l.curve.gamma *= ratio;
        }
        changed = true;
    }

    for (i, layer) in e.layers.iter_mut().enumerate() {
        egui::CollapsingHeader::new(LAYER_NAMES[i])
            .id_salt((id, i))
            .show(ui, |ui| {
                let c = &mut layer.curve;
                changed |= slider(ui, "gamma", &mut c.gamma, 0.2..=4.0);
                changed |= slider(
                    ui,
                    "speed (log exposure at midpoint)",
                    &mut c.mid_log_exposure,
                    -2.0..=1.5,
                );
                changed |= slider(ui, "base + fog density", &mut c.d_min, 0.0..=1.5);
                let mut range = c.d_max - c.d_min;
                if slider(ui, "density range", &mut range, 0.5..=4.0) {
                    c.d_max = c.d_min + range;
                    changed = true;
                } else if changed {
                    // d_min may have moved: keep the range.
                    c.d_max = c.d_min + range;
                }
                ui.separator();
                ui.label("Spectral sensitivity");
                if let Some(l) = layer.sensitivity.first_mut() {
                    changed |= slider(ui, "centre (nm)", &mut l.center, 380.0..=780.0);
                    changed |= slider(ui, "width (nm)", &mut l.sigma, 5.0..=80.0);
                }
                ui.label("Dye absorption");
                if let Some(l) = layer.dye.first_mut() {
                    changed |= slider(ui, "dye centre (nm)", &mut l.center, 380.0..=780.0);
                    changed |= slider(ui, "dye width (nm)", &mut l.sigma, 15.0..=90.0);
                    changed |= slider(ui, "dye edge sharpness", &mut l.power, 1.0..=8.0);
                }
                for l in layer.dye.iter_mut().skip(1) {
                    changed |= slider(
                        ui,
                        &format!("unwanted absorption at {:.0} nm", l.center),
                        &mut l.amplitude,
                        0.0..=0.5,
                    );
                }
            });
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use hl_film::presets;

    /// Run one headless frame of the panel and report whether it changed the stock.
    fn run_frame(stock: &mut FilmStock) -> bool {
        let ctx = egui::Context::default();
        let mut changed = false;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                changed = stock_ui(ui, stock);
            });
        });
        changed
    }

    #[test]
    fn drawing_the_panel_without_input_changes_nothing() {
        for name in presets::NAMES {
            let mut stock = presets::by_name(name).unwrap();
            let before = stock.clone();
            assert!(!run_frame(&mut stock), "{name}");
            assert_eq!(stock, before, "{name}");
        }
    }
}
