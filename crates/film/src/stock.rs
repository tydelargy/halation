//! The description of a film stock: plain data that can be saved as TOML.
//!
//! A stock is a negative emulsion, an optional spatial model (scatter,
//! halation, grain) and a print emulsion. Everything in it is a number a person
//! can change.

use serde::{Deserialize, Serialize};

/// A bump on a spectrum: `amplitude * exp(-0.5 * |(λ - center) / sigma|^power)`.
///
/// With `power = 2` it is a Gaussian. Dye absorption bands are boxier than
/// that, with a flatter top and steeper sides, so dyes use a higher power.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lobe {
    /// Centre wavelength in nm.
    pub center: f64,
    /// Width in nm. For `power = 2` this is the standard deviation.
    pub sigma: f64,
    /// Height of the bump.
    pub amplitude: f64,
    /// Shape exponent, at least 1. Defaults to 2 (Gaussian).
    #[serde(default = "default_power")]
    pub power: f64,
}

fn default_power() -> f64 {
    2.0
}

impl Lobe {
    /// A Gaussian lobe.
    pub const fn new(center: f64, sigma: f64, amplitude: f64) -> Self {
        Self {
            center,
            sigma,
            amplitude,
            power: 2.0,
        }
    }

    /// A lobe with a shape exponent. Larger is boxier.
    pub const fn boxy(center: f64, sigma: f64, amplitude: f64, power: f64) -> Self {
        Self {
            center,
            sigma,
            amplitude,
            power,
        }
    }
}

/// The characteristic (H&D) curve of one layer: density against log exposure.
///
/// It is a logistic curve. That gives a toe and a shoulder with no extra
/// parameters, which is what produces highlight roll-off.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    /// Base plus fog density, the density at zero exposure.
    pub d_min: f64,
    /// Saturation density, the most the layer can reach.
    pub d_max: f64,
    /// Slope (density per log10 exposure) at the midpoint of the curve.
    pub gamma: f64,
    /// log10 exposure at the midpoint of the curve.
    pub mid_log_exposure: f64,
}

impl Curve {
    /// Density at exposure `e` (linear, relative units).
    pub fn density(&self, e: f64) -> f64 {
        let x = e.max(1e-9).log10();
        let span = self.d_max - self.d_min;
        let s = 4.0 * self.gamma / span;
        self.d_min + span / (1.0 + (-s * (x - self.mid_log_exposure)).exp())
    }

    /// The exposure that gives density `d`. `None` outside `(d_min, d_max)`.
    pub fn exposure_for(&self, d: f64) -> Option<f64> {
        let span = self.d_max - self.d_min;
        let t = (d - self.d_min) / span;
        if !(t > 0.0 && t < 1.0) {
            return None;
        }
        let s = 4.0 * self.gamma / span;
        Some(10f64.powf(self.mid_log_exposure + (t / (1.0 - t)).ln() / s))
    }
}

/// One dye-forming layer of an emulsion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// Spectral sensitivity: a sum of lobes. Normalised when the film is built.
    pub sensitivity: Vec<Lobe>,
    /// Absorption spectrum of the dye per unit density, a sum of lobes. The
    /// main band should have amplitude 1; smaller lobes are unwanted absorption.
    pub dye: Vec<Lobe>,
    /// The characteristic curve.
    pub curve: Curve,
}

/// Three layers: sensitive to red (forms cyan), green (magenta) and blue (yellow).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Emulsion {
    /// `[red-sensitive, green-sensitive, blue-sensitive]`.
    pub layers: [Layer; 3],
}

/// Halation: light that passes through the emulsion, bounces off the film base
/// and exposes the layers a second time, away from where it came in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Halation {
    /// For each layer, the fraction of its exposure that returns as halation.
    /// The red-sensitive layer sits nearest the base, so it gets the most.
    pub strength: [f64; 3],
    /// Standard deviation of the tight part of the glow, as a fraction of the
    /// image's long edge.
    pub radius: f64,
    /// Standard deviation of the long tail, as a fraction of the long edge.
    pub tail_radius: f64,
    /// How much of the glow is in the tail, `0..=1`.
    pub tail_weight: f64,
}

impl Default for Halation {
    fn default() -> Self {
        Self {
            strength: [0.0; 3],
            radius: 0.006,
            tail_radius: 0.03,
            tail_weight: 0.35,
        }
    }
}

/// Inter-layer inhibition, the "inter-image effect".
///
/// Development products from one layer slow development in the others. A
/// strongly developed green layer holds back the red and blue layers, so a green
/// object comes out purer than the overlapping spectra alone would allow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interlayer {
    /// `inhibition[i][j]`: how strongly layer `j`'s developed density slows
    /// layer `i`. Units are log10 exposure per unit density. The diagonal is
    /// ignored. Zero turns the effect off.
    pub inhibition: [[f64; 3]; 3],
}

impl Default for Interlayer {
    fn default() -> Self {
        Self {
            inhibition: [[0.0; 3]; 3],
        }
    }
}

/// Scatter inside the emulsion, which softens fine detail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scatter {
    /// Fraction of light that is scattered, `0..=1`.
    pub amount: f64,
    /// Standard deviation, as a fraction of the long edge.
    pub radius: f64,
}

impl Default for Scatter {
    fn default() -> Self {
        Self {
            amount: 0.0,
            radius: 0.0008,
        }
    }
}

/// Film grain: density noise from the random placement of silver and dye clouds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grain {
    /// RMS density noise at mid density. Zero turns grain off.
    pub amount: f64,
    /// Grain size as a fraction of the long edge.
    pub size: f64,
    /// Seed, so the same image always gets the same grain.
    pub seed: u64,
}

impl Default for Grain {
    fn default() -> Self {
        Self {
            amount: 0.0,
            size: 0.0007,
            seed: 1,
        }
    }
}

/// The print stage: a second emulsion exposed through the negative.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Print {
    /// The print emulsion.
    pub emulsion: Emulsion,
    /// Printer light trim per channel in stops, `[red, green, blue]`. This is
    /// colour timing, added on top of the automatic neutral balance. It works
    /// like a real printer: more red light exposes the red-sensitive paper layer
    /// more, which forms more cyan dye, so the print gets *less* red.
    pub lights_ev: [f64; 3],
    /// Overall print exposure in stops.
    pub exposure_ev: f64,
    /// The reflectance that a mid-gray (0.18) scene patch prints to.
    pub gray_reflectance: f64,
}

/// A complete film stock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilmStock {
    /// Short name.
    pub name: String,
    /// What the stock is meant to look like.
    pub description: String,
    /// Exposure of the negative in stops, relative to 0.18 gray at the curve's
    /// design point.
    pub exposure_ev: f64,
    /// The negative emulsion.
    pub negative: Emulsion,
    /// Inter-layer inhibition in the negative.
    #[serde(default)]
    pub interlayer: Interlayer,
    /// Scatter in the negative.
    #[serde(default)]
    pub scatter: Scatter,
    /// Halation in the negative.
    #[serde(default)]
    pub halation: Halation,
    /// Grain in the negative.
    #[serde(default)]
    pub grain: Grain,
    /// The print.
    pub print: Print,
}

/// A problem with a stock's numbers.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum StockError {
    /// A number is out of its allowed range.
    #[error("{0}")]
    Invalid(String),
    /// TOML parsing failed.
    #[error("invalid stock TOML: {0}")]
    Parse(String),
    /// The print cannot be balanced so mid-gray prints neutral.
    #[error("cannot balance the print for neutral gray: {0}")]
    Calibration(String),
}

fn check(cond: bool, msg: impl FnOnce() -> String) -> Result<(), StockError> {
    if cond {
        Ok(())
    } else {
        Err(StockError::Invalid(msg()))
    }
}

impl Emulsion {
    fn validate(&self, what: &str) -> Result<(), StockError> {
        for (i, l) in self.layers.iter().enumerate() {
            let name = ["red", "green", "blue"][i];
            check(!l.sensitivity.is_empty(), || {
                format!("{what} {name} layer has no sensitivity lobes")
            })?;
            check(!l.dye.is_empty(), || {
                format!("{what} {name} layer has no dye lobes")
            })?;
            for lobe in l.sensitivity.iter().chain(&l.dye) {
                check(lobe.sigma > 0.0, || {
                    format!("{what} {name} layer has a lobe with sigma <= 0")
                })?;
                check(lobe.amplitude >= 0.0, || {
                    format!("{what} {name} layer has a negative lobe")
                })?;
                check(lobe.power >= 1.0, || {
                    format!("{what} {name} layer has a lobe with power < 1")
                })?;
            }
            let c = &l.curve;
            check(c.gamma > 0.0, || {
                format!("{what} {name} gamma must be positive")
            })?;
            check(c.d_max > c.d_min && c.d_min >= 0.0, || {
                format!("{what} {name} needs 0 <= d_min < d_max")
            })?;
        }
        Ok(())
    }
}

impl FilmStock {
    /// Check every number. [`crate::Film::new`] calls this.
    pub fn validate(&self) -> Result<(), StockError> {
        self.negative.validate("negative")?;
        self.print.emulsion.validate("print")?;
        let h = &self.halation;
        check(h.strength.iter().all(|s| (0.0..=4.0).contains(s)), || {
            "halation strength must be in 0..=4".into()
        })?;
        check(h.radius >= 0.0 && h.tail_radius >= 0.0, || {
            "halation radii must be >= 0".into()
        })?;
        check((0.0..=1.0).contains(&h.tail_weight), || {
            "halation tail_weight must be in 0..=1".into()
        })?;
        check(
            self.interlayer
                .inhibition
                .iter()
                .flatten()
                .all(|k| (0.0..=3.0).contains(k)),
            || "interlayer inhibition must be in 0..=3".into(),
        )?;
        check((0.0..=1.0).contains(&self.scatter.amount), || {
            "scatter amount must be in 0..=1".into()
        })?;
        check(self.scatter.radius >= 0.0, || {
            "scatter radius must be >= 0".into()
        })?;
        check(self.grain.amount >= 0.0 && self.grain.size >= 0.0, || {
            "grain amount and size must be >= 0".into()
        })?;
        check(
            (0.0..1.0).contains(&self.print.gray_reflectance) && self.print.gray_reflectance > 0.0,
            || "print gray_reflectance must be in (0, 1)".into(),
        )?;
        Ok(())
    }

    /// Serialise to TOML.
    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("a stock is always serialisable")
    }

    /// Parse from TOML and validate.
    pub fn from_toml(text: &str) -> Result<Self, StockError> {
        let stock: Self = toml::from_str(text).map_err(|e| StockError::Parse(e.to_string()))?;
        stock.validate()?;
        Ok(stock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;
    use approx::assert_relative_eq;

    fn curve() -> Curve {
        Curve {
            d_min: 0.2,
            d_max: 2.4,
            gamma: 0.65,
            mid_log_exposure: -0.7,
        }
    }

    #[test]
    fn density_is_monotonic_and_bounded() {
        let c = curve();
        let mut last = 0.0;
        for i in -80..80 {
            let d = c.density(10f64.powf(i as f64 / 10.0));
            assert!(d >= last - 1e-12 && d >= c.d_min - 1e-9 && d <= c.d_max + 1e-9);
            last = d;
        }
        assert_relative_eq!(c.density(0.0), c.d_min, epsilon = 1e-3);
        assert_relative_eq!(c.density(1e9), c.d_max, epsilon = 1e-3);
    }

    #[test]
    fn slope_at_the_midpoint_is_gamma() {
        let c = curve();
        let (h, x0) = (1e-5, c.mid_log_exposure);
        let slope = (c.density(10f64.powf(x0 + h)) - c.density(10f64.powf(x0 - h))) / (2.0 * h);
        assert_relative_eq!(slope, c.gamma, epsilon = 1e-4);
    }

    #[test]
    fn midpoint_density_is_halfway() {
        let c = curve();
        assert_relative_eq!(
            c.density(10f64.powf(c.mid_log_exposure)),
            (c.d_min + c.d_max) / 2.0,
            epsilon = 1e-9
        );
    }

    #[test]
    fn exposure_for_inverts_density() {
        let c = curve();
        for e in [0.01, 0.18, 1.0, 5.0] {
            assert_relative_eq!(
                c.exposure_for(c.density(e)).unwrap(),
                e,
                max_relative = 1e-9
            );
        }
        assert!(c.exposure_for(0.1).is_none());
        assert!(c.exposure_for(3.0).is_none());
    }

    #[test]
    fn every_preset_validates_and_survives_a_toml_round_trip() {
        for name in presets::NAMES {
            let stock = presets::by_name(name).unwrap();
            stock.validate().unwrap();
            let back = FilmStock::from_toml(&stock.to_toml()).unwrap();
            assert_eq!(stock, back, "{name}");
        }
    }

    #[test]
    fn validation_catches_bad_numbers() {
        let mut s = presets::by_name("neutral").unwrap();
        s.negative.layers[0].curve.gamma = 0.0;
        assert!(matches!(s.validate(), Err(StockError::Invalid(m)) if m.contains("gamma")));

        let mut s = presets::by_name("neutral").unwrap();
        s.halation.tail_weight = 1.5;
        assert!(s.validate().is_err());

        let mut s = presets::by_name("neutral").unwrap();
        s.print.emulsion.layers[2].sensitivity[0].sigma = -1.0;
        assert!(s.validate().is_err());

        let mut s = presets::by_name("neutral").unwrap();
        s.negative.layers[1].dye.clear();
        assert!(s.validate().is_err());
    }

    #[test]
    fn optional_sections_may_be_omitted_from_toml() {
        let full = presets::by_name("neutral").unwrap();
        let text = full.to_toml();
        // Drop the three optional tables.
        let cut: String = text
            .split("\n[")
            .filter(|chunk| {
                !(chunk.starts_with("interlayer]")
                    || chunk.starts_with("scatter]")
                    || chunk.starts_with("halation]")
                    || chunk.starts_with("grain]"))
            })
            .collect::<Vec<_>>()
            .join("\n[");
        let parsed = FilmStock::from_toml(&cut).unwrap();
        assert_eq!(parsed.halation, Halation::default());
        assert_eq!(parsed.grain, Grain::default());
    }

    #[test]
    fn garbage_toml_is_a_parse_error() {
        assert!(matches!(
            FilmStock::from_toml("name = 3"),
            Err(StockError::Parse(_))
        ));
    }
}
