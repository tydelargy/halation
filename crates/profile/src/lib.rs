//! Camera profiles.
//!
//! A profile turns white-balanced camera RGB into scene-linear sRGB-primaries
//! RGB (D65). It is a 3x3 matrix. It comes from one of two places:
//!
//! * the colour matrix stored in the raw file ([`CameraProfile::from_xyz_to_cam`]), or
//! * a least-squares fit to photographed chart patches ([`fit`]).
//!
//! A profile is a small TOML file so it can be read, diffed and edited by hand.

pub mod chart;
mod fit;

pub use fit::{FitError, FitOptions, FitReport, evaluate, fit, parse_patches};

use hl_core::LinearImage;
use hl_core::color::{self, Mat3};
use serde::{Deserialize, Serialize};

/// A camera colour profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraProfile {
    /// A human-readable name, usually the camera model.
    pub name: String,
    /// Where the matrix came from, such as "raw metadata" or "fit to 24 patches".
    pub source: String,
    /// White-balanced camera RGB to linear sRGB primaries. Row-major.
    pub camera_to_linear: Mat3,
}

/// Errors from building or loading a profile.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    /// The camera matrix cannot be inverted.
    #[error("the camera colour matrix is singular")]
    Singular,
    /// The TOML could not be parsed.
    #[error("invalid profile TOML: {0}")]
    Parse(#[from] toml::de::Error),
    /// The profile could not be written as TOML.
    #[error("cannot write profile TOML: {0}")]
    Write(#[from] toml::ser::Error),
}

impl CameraProfile {
    /// The identity profile: camera RGB is already linear sRGB.
    pub fn identity() -> Self {
        Self {
            name: "identity".into(),
            source: "none".into(),
            camera_to_linear: color::IDENTITY,
        }
    }

    /// Build from a DNG-style `ColorMatrix`: XYZ (D65) to native camera RGB.
    ///
    /// The result expects RGB that was white balanced so that D65 daylight is
    /// neutral. The matrix is composed as
    /// `XYZ_TO_SRGB * inverse(xyz_to_cam) * diag(xyz_to_cam * D65)`,
    /// which maps `(1, 1, 1)` to `(1, 1, 1)`.
    pub fn from_xyz_to_cam(name: &str, xyz_to_cam: Mat3) -> Result<Self, ProfileError> {
        let cam_to_xyz = color::invert(&xyz_to_cam).ok_or(ProfileError::Singular)?;
        let white = color::mul_vec(&xyz_to_cam, color::D65_XYZ);
        let diag = [
            [white[0], 0.0, 0.0],
            [0.0, white[1], 0.0],
            [0.0, 0.0, white[2]],
        ];
        let m = color::mul_mat(&color::XYZ_TO_SRGB, &color::mul_mat(&cam_to_xyz, &diag));
        Ok(Self {
            name: name.into(),
            source: "raw metadata".into(),
            camera_to_linear: m,
        })
    }

    /// Apply the profile to one pixel.
    pub fn apply_pixel(&self, p: [f32; 3]) -> [f32; 3] {
        color::apply(&self.camera_to_linear, p)
    }

    /// Apply the profile to a whole image in place.
    pub fn apply(&self, img: &mut LinearImage) {
        for p in img.pixels_mut() {
            *p = self.apply_pixel(*p);
        }
    }

    /// Serialise to TOML.
    pub fn to_toml(&self) -> Result<String, ProfileError> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Parse from TOML.
    pub fn from_toml(text: &str) -> Result<Self, ProfileError> {
        Ok(toml::from_str(text)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn identity_leaves_pixels_alone() {
        assert_eq!(
            CameraProfile::identity().apply_pixel([0.1, 0.5, 2.0]),
            [0.1, 0.5, 2.0]
        );
    }

    #[test]
    fn xyz_to_cam_profile_keeps_white_neutral() {
        // A made-up but plausible camera matrix.
        let xyz_to_cam = [[0.8, -0.1, -0.05], [-0.4, 1.2, 0.1], [0.0, 0.2, 0.7]];
        let p = CameraProfile::from_xyz_to_cam("test", xyz_to_cam).unwrap();
        let w = p.apply_pixel([1.0, 1.0, 1.0]);
        for c in w {
            assert_relative_eq!(c, 1.0, epsilon = 1e-4);
        }
    }

    #[test]
    fn singular_matrix_is_reported() {
        let err = CameraProfile::from_xyz_to_cam(
            "bad",
            [[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 0.0, 1.0]],
        );
        assert!(matches!(err, Err(ProfileError::Singular)));
    }

    #[test]
    fn toml_round_trip() {
        let p = CameraProfile::from_xyz_to_cam(
            "x",
            [[0.9, -0.2, 0.0], [-0.3, 1.1, 0.1], [0.0, 0.1, 0.8]],
        )
        .unwrap();
        let back = CameraProfile::from_toml(&p.to_toml().unwrap()).unwrap();
        assert_eq!(p.name, back.name);
        for i in 0..3 {
            for j in 0..3 {
                assert_relative_eq!(
                    p.camera_to_linear[i][j],
                    back.camera_to_linear[i][j],
                    epsilon = 1e-12
                );
            }
        }
    }

    #[test]
    fn apply_transforms_every_pixel() {
        let mut p = CameraProfile::identity();
        p.camera_to_linear = [[2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.5]];
        let mut img = LinearImage::filled(3, 3, [1.0, 1.0, 1.0]);
        p.apply(&mut img);
        assert_eq!(img.get(2, 2), [2.0, 1.0, 0.5]);
    }
}
