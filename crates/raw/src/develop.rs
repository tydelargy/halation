//! Turn a [`RawFile`] into a scene-linear image.
//!
//! The steps, in order:
//!
//! 1. Scale each sensor site by its white balance multiplier.
//! 2. Optionally clip every channel at the lowest channel's saturation, so a
//!    blown highlight stays white and does not turn magenta.
//! 3. Demosaic.
//! 4. Apply exposure.
//! 5. Apply the camera profile: camera RGB to linear sRGB primaries.
//! 6. Orient upright.
//!
//! Nothing here adds contrast or a tone curve.

use crate::decode::RawFile;
use crate::demosaic::{Demosaic, demosaic};
use crate::mosaic::Mosaic;
use hl_core::LinearImage;
use hl_profile::CameraProfile;

/// How to choose the white balance multipliers.
#[derive(Debug, Clone, PartialEq)]
pub enum WhiteBalance {
    /// The multipliers the camera recorded.
    AsShot,
    /// Explicit `[red, green, blue]` multipliers.
    Multipliers([f32; 3]),
    /// No white balance.
    None,
}

/// How to treat sensor saturation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HighlightMode {
    /// Clip all channels at the lowest saturation level. Highlights stay neutral.
    #[default]
    Clip,
    /// Do not clip. Partly saturated highlights may show a colour cast.
    Keep,
}

/// How to scale the image.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Exposure {
    /// Sensor saturation is 1.0.
    #[default]
    Raw,
    /// Multiply by `2^ev`.
    Ev(f32),
    /// Place the geometric mean luminance at 0.18.
    Auto,
}

/// Which camera profile to apply.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ProfileChoice {
    /// The matrix stored in the raw file, if there is one.
    #[default]
    Embedded,
    /// A profile you made.
    Custom(CameraProfile),
    /// Leave in camera RGB.
    None,
}

/// Everything that can change how a raw file is developed.
#[derive(Debug, Clone, PartialEq)]
pub struct DevelopOptions {
    /// Interpolation method.
    pub demosaic: Demosaic,
    /// White balance.
    pub white_balance: WhiteBalance,
    /// Highlight handling.
    pub highlights: HighlightMode,
    /// Exposure.
    pub exposure: Exposure,
    /// Camera profile.
    pub profile: ProfileChoice,
}

impl Default for DevelopOptions {
    fn default() -> Self {
        Self {
            demosaic: Demosaic::default(),
            white_balance: WhiteBalance::AsShot,
            highlights: HighlightMode::default(),
            exposure: Exposure::default(),
            profile: ProfileChoice::default(),
        }
    }
}

/// Develop a raw file.
pub fn develop(raw: &RawFile, opts: &DevelopOptions) -> LinearImage {
    let mut img = develop_mosaic(&raw.mosaic, resolve_wb(raw, &opts.white_balance), opts);
    match &opts.profile {
        ProfileChoice::Embedded => {
            if let Some(p) = &raw.profile {
                p.apply(&mut img);
            }
        }
        ProfileChoice::Custom(p) => p.apply(&mut img),
        ProfileChoice::None => {}
    }
    // Exposure comes after the profile so auto exposure measures real luminance.
    let gain = match opts.exposure {
        Exposure::Raw => 1.0,
        Exposure::Ev(ev) => 2f32.powf(ev),
        Exposure::Auto => img.auto_exposure_gain(0.18),
    };
    img.scale(gain);
    img.oriented(raw.orientation)
}

fn resolve_wb(raw: &RawFile, wb: &WhiteBalance) -> [f32; 3] {
    match wb {
        WhiteBalance::AsShot => raw.as_shot_wb,
        WhiteBalance::Multipliers(m) => *m,
        WhiteBalance::None => [1.0; 3],
    }
}

/// White balance, clip and demosaic a mosaic, without profile or exposure.
pub fn develop_mosaic(m: &Mosaic, wb: [f32; 3], opts: &DevelopOptions) -> LinearImage {
    let clip = wb.iter().cloned().fold(f32::INFINITY, f32::min);
    let mut balanced = m.clone();
    for y in 0..m.height {
        for x in 0..m.width {
            let i = y * m.width + x;
            let v = balanced.data[i] * wb[m.color_at(x, y)];
            balanced.data[i] = if opts.highlights == HighlightMode::Clip {
                v.min(clip)
            } else {
                v
            };
        }
    }
    demosaic(&balanced, opts.demosaic)
}

/// White balance multipliers that make a patch with camera response `rgb`
/// neutral. Green is fixed at 1.
pub fn multipliers_from_neutral(rgb: [f32; 3]) -> [f32; 3] {
    [rgb[1] / rgb[0], 1.0, rgb[1] / rgb[2]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mosaic::Cfa;
    use approx::assert_relative_eq;

    fn raw_from(img: &LinearImage, wb: [f32; 3]) -> RawFile {
        RawFile {
            make: "Test".into(),
            model: "Synthetic".into(),
            mosaic: Mosaic::from_rgb(img, Cfa::Rggb),
            as_shot_wb: wb,
            profile: None,
            orientation: 1,
        }
    }

    #[test]
    fn white_balance_makes_a_neutral_from_a_tinted_sensor_response() {
        // The sensor sees gray as (0.4, 0.8, 0.5); multipliers (2, 1, 1.6) fix that.
        let tinted = LinearImage::filled(8, 8, [0.4, 0.8, 0.5]);
        let out = develop(
            &raw_from(&tinted, [2.0, 1.0, 1.6]),
            &DevelopOptions::default(),
        );
        for c in 0..3 {
            assert_relative_eq!(out.get(4, 4)[c], 0.8, epsilon = 1e-5);
        }
    }

    #[test]
    fn clip_mode_keeps_blown_highlights_neutral() {
        // Red and blue saturate at 1.0 * multiplier, green at 1.0. A fully
        // saturated sensor should come out white (all channels equal).
        let blown = LinearImage::filled(8, 8, [1.0, 1.0, 1.0]);
        let raw = raw_from(&blown, [2.0, 1.0, 1.5]);
        let clipped = develop(&raw, &DevelopOptions::default());
        let p = clipped.get(4, 4);
        assert_relative_eq!(p[0], p[1], epsilon = 1e-5);
        assert_relative_eq!(p[2], p[1], epsilon = 1e-5);
        let keep = develop(
            &raw,
            &DevelopOptions {
                highlights: HighlightMode::Keep,
                ..Default::default()
            },
        );
        assert!(
            keep.get(4, 4)[0] > keep.get(4, 4)[1] * 1.5,
            "keep shows the cast"
        );
    }

    #[test]
    fn exposure_modes() {
        let img = LinearImage::filled(8, 8, [0.1, 0.1, 0.1]);
        let raw = raw_from(&img, [1.0; 3]);
        let ev = develop(
            &raw,
            &DevelopOptions {
                exposure: Exposure::Ev(2.0),
                ..Default::default()
            },
        );
        assert_relative_eq!(ev.get(4, 4)[1], 0.4, epsilon = 1e-5);
        let auto = develop(
            &raw,
            &DevelopOptions {
                exposure: Exposure::Auto,
                ..Default::default()
            },
        );
        assert_relative_eq!(auto.get(4, 4)[1], 0.18, epsilon = 1e-4);
    }

    #[test]
    fn explicit_multipliers_override_the_as_shot_ones() {
        let img = LinearImage::filled(8, 8, [0.2, 0.2, 0.2]);
        let raw = raw_from(&img, [3.0, 1.0, 3.0]);
        let opts = DevelopOptions {
            white_balance: WhiteBalance::Multipliers([1.0, 1.0, 1.0]),
            highlights: HighlightMode::Keep,
            ..Default::default()
        };
        assert_relative_eq!(develop(&raw, &opts).get(4, 4)[0], 0.2, epsilon = 1e-5);
        let none = DevelopOptions {
            white_balance: WhiteBalance::None,
            ..opts
        };
        assert_relative_eq!(develop(&raw, &none).get(4, 4)[0], 0.2, epsilon = 1e-5);
    }

    #[test]
    fn a_custom_profile_is_applied_after_white_balance() {
        let img = LinearImage::filled(8, 8, [0.5, 0.5, 0.5]);
        let raw = raw_from(&img, [1.0; 3]);
        let mut p = CameraProfile::identity();
        p.camera_to_linear = [[2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let out = develop(
            &raw,
            &DevelopOptions {
                profile: ProfileChoice::Custom(p),
                ..Default::default()
            },
        );
        assert_relative_eq!(out.get(4, 4)[0], 1.0, epsilon = 1e-5);
        assert_relative_eq!(out.get(4, 4)[1], 0.5, epsilon = 1e-5);
    }

    #[test]
    fn the_embedded_profile_is_used_by_default_and_can_be_switched_off() {
        let img = LinearImage::filled(8, 8, [0.5, 0.5, 0.5]);
        let mut raw = raw_from(&img, [1.0; 3]);
        let mut p = CameraProfile::identity();
        p.camera_to_linear = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.5]];
        raw.profile = Some(p);
        assert_relative_eq!(
            develop(&raw, &DevelopOptions::default()).get(4, 4)[2],
            0.25,
            epsilon = 1e-5
        );
        let off = DevelopOptions {
            profile: ProfileChoice::None,
            ..Default::default()
        };
        assert_relative_eq!(develop(&raw, &off).get(4, 4)[2], 0.5, epsilon = 1e-5);
    }

    #[test]
    fn orientation_is_applied_last() {
        let img = LinearImage::filled(8, 4, [0.3; 3]);
        let mut raw = raw_from(&img, [1.0; 3]);
        raw.orientation = 6;
        let out = develop(&raw, &DevelopOptions::default());
        assert_eq!((out.width(), out.height()), (4, 8));
    }

    #[test]
    fn multipliers_from_a_neutral_patch() {
        let m = multipliers_from_neutral([0.4, 0.8, 0.5]);
        assert_relative_eq!(m[0], 2.0);
        assert_relative_eq!(m[2], 1.6);
    }

    #[test]
    fn bright_highlights_above_diffuse_white_survive_when_exposure_lifts_them() {
        // A sensor at 0.5 of saturation, exposed +3 stops, must read 4.0, not clip at 1.
        let img = LinearImage::filled(8, 8, [0.5; 3]);
        let raw = raw_from(&img, [1.0; 3]);
        let out = develop(
            &raw,
            &DevelopOptions {
                exposure: Exposure::Ev(3.0),
                ..Default::default()
            },
        );
        assert_relative_eq!(out.get(4, 4)[1], 4.0, epsilon = 1e-4);
    }
}
