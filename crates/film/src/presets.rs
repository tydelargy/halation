//! Built-in stocks.
//!
//! These are **invented** parameter sets that show the range of the model. They
//! are not measurements of any real film. To imitate a real stock, copy one to
//! TOML and replace the numbers with values read from the manufacturer's data
//! sheet. See `docs/design/film-model.md`.

use crate::stock::{
    Curve, Emulsion, FilmStock, Grain, Halation, Interlayer, Layer, Lobe, Print, Scatter,
};

/// Names accepted by [`by_name`].
pub const NAMES: [&str; 4] = ["reference", "neutral", "warm-halation", "vivid"];

/// Look up a built-in stock.
pub fn by_name(name: &str) -> Option<FilmStock> {
    Some(match name {
        "reference" => reference(),
        "neutral" => neutral(),
        "warm-halation" => warm_halation(),
        "vivid" => vivid(),
        _ => return None,
    })
}

fn layer(sens: &[Lobe], dye: &[Lobe], d_min: f64, d_range: f64, gamma: f64) -> Layer {
    Layer {
        sensitivity: sens.to_vec(),
        dye: dye.to_vec(),
        curve: Curve {
            d_min,
            d_max: d_min + d_range,
            gamma,
            mid_log_exposure: -0.40,
        },
    }
}

/// `unwanted` scales the unwanted absorption of the dyes: 1.0 is typical, 0.5 is cleaner.
fn dyes(unwanted: f64) -> [Vec<Lobe>; 3] {
    [
        // Cyan, formed in the red-sensitive layer.
        vec![
            Lobe::boxy(650.0, 54.0, 1.0, 4.0),
            Lobe::new(545.0, 50.0, 0.10 * unwanted),
            Lobe::new(450.0, 50.0, 0.04 * unwanted),
        ],
        // Magenta, formed in the green-sensitive layer.
        vec![
            Lobe::boxy(548.0, 38.0, 1.0, 4.0),
            Lobe::new(440.0, 45.0, 0.22 * unwanted),
            Lobe::new(640.0, 45.0, 0.04 * unwanted),
        ],
        // Yellow, formed in the blue-sensitive layer.
        vec![
            Lobe::boxy(445.0, 48.0, 1.0, 4.0),
            Lobe::new(540.0, 55.0, 0.03 * unwanted),
        ],
    ]
}

fn negative(gamma: f64, unwanted: f64) -> Emulsion {
    let [cyan, magenta, yellow] = dyes(unwanted);
    // d_min is the orange mask plus base fog: highest under the yellow layer.
    Emulsion {
        layers: [
            layer(&[Lobe::new(640.0, 24.0, 1.0)], &cyan, 0.20, 2.2, gamma),
            layer(&[Lobe::new(545.0, 22.0, 1.0)], &magenta, 0.55, 2.2, gamma),
            layer(&[Lobe::new(450.0, 21.0, 1.0)], &yellow, 0.85, 2.2, gamma),
        ],
    }
}

fn paper(gamma: f64, unwanted: f64) -> Emulsion {
    let [cyan, magenta, yellow] = dyes(unwanted);
    let curve = |_: usize| Curve {
        d_min: 0.05,
        d_max: 2.4,
        gamma,
        mid_log_exposure: 0.0,
    };
    Emulsion {
        layers: [
            Layer {
                sensitivity: vec![Lobe::new(655.0, 26.0, 1.0)],
                dye: cyan,
                curve: curve(0),
            },
            Layer {
                sensitivity: vec![Lobe::new(550.0, 26.0, 1.0)],
                dye: magenta,
                curve: curve(1),
            },
            Layer {
                sensitivity: vec![Lobe::new(450.0, 24.0, 1.0)],
                dye: yellow,
                curve: curve(2),
            },
        ],
    }
}

fn stock(
    name: &str,
    description: &str,
    neg_gamma: f64,
    paper_gamma: f64,
    unwanted: f64,
) -> FilmStock {
    FilmStock {
        name: name.into(),
        description: description.into(),
        exposure_ev: 0.0,
        negative: negative(neg_gamma, unwanted),
        interlayer: Interlayer::default(),
        scatter: Scatter::default(),
        halation: Halation::default(),
        grain: Grain::default(),
        print: Print {
            emulsion: paper(paper_gamma, unwanted),
            lights_ev: [0.0; 3],
            exposure_ev: 0.0,
            gray_reflectance: 0.18,
        },
    }
}

/// No scatter, halation or grain. Shows what the colour chemistry alone does.
pub fn reference() -> FilmStock {
    stock(
        "reference",
        "Colour chemistry only: no scatter, halation or grain.",
        0.72,
        2.3,
        0.7,
    )
}

/// A restrained, general-purpose negative.
pub fn neutral() -> FilmStock {
    let mut s = stock(
        "neutral",
        "A restrained negative with a little halation and fine grain.",
        0.72,
        2.3,
        0.7,
    );
    s.scatter = Scatter {
        amount: 0.25,
        radius: 0.0008,
    };
    s.halation = Halation {
        strength: [0.05, 0.015, 0.002],
        radius: 0.006,
        tail_radius: 0.03,
        tail_weight: 0.35,
    };
    s.grain = Grain {
        amount: 0.006,
        size: 0.0007,
        seed: 1,
    };
    s
}

/// A soft, warm negative with strong red halation around highlights.
pub fn warm_halation() -> FilmStock {
    let mut s = stock(
        "warm-halation",
        "Soft contrast, warm balance, strong red halation around highlights.",
        0.62,
        2.0,
        1.0,
    );
    s.scatter = Scatter {
        amount: 0.35,
        radius: 0.0012,
    };
    s.halation = Halation {
        strength: [0.22, 0.07, 0.008],
        radius: 0.008,
        tail_radius: 0.04,
        tail_weight: 0.4,
    };
    s.grain = Grain {
        amount: 0.011,
        size: 0.0009,
        seed: 1,
    };
    s.print.lights_ev = [-0.1, 0.0, 0.15]; // less red light, more blue light: a warm print
    s
}

/// A contrasty, saturated negative with cleaner dyes.
pub fn vivid() -> FilmStock {
    let mut s = stock(
        "vivid",
        "High contrast and clean dyes for strong, saturated colour.",
        0.85,
        2.8,
        0.4,
    );
    s.interlayer = Interlayer {
        inhibition: [[0.0, 0.15, 0.15], [0.15, 0.0, 0.15], [0.15, 0.15, 0.0]],
    };
    s.scatter = Scatter {
        amount: 0.15,
        radius: 0.0006,
    };
    s.halation = Halation {
        strength: [0.07, 0.02, 0.003],
        radius: 0.005,
        tail_radius: 0.025,
        tail_weight: 0.3,
    };
    s.grain = Grain {
        amount: 0.005,
        size: 0.0006,
        seed: 1,
    };
    s
}
