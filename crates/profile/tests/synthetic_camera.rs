//! Fit a profile for a camera whose spectral sensitivities we invent, then
//! check the profile recovers colours on patches it was not fitted to.

use hl_core::color;
use hl_core::spectrum::{self, Spectrum, Upsampler};
use hl_profile::{FitOptions, chart::colorchecker_linear, evaluate, fit};

fn camera_sensitivities() -> [Spectrum; 3] {
    [
        spectrum::from_fn(|l| {
            spectrum::gaussian(l, 600.0, 42.0) + 0.05 * spectrum::gaussian(l, 450.0, 30.0)
        }),
        spectrum::from_fn(|l| spectrum::gaussian(l, 540.0, 38.0)),
        spectrum::from_fn(|l| {
            spectrum::gaussian(l, 455.0, 30.0) + 0.04 * spectrum::gaussian(l, 600.0, 40.0)
        }),
    ]
}

/// Camera response to a patch lit by the reference daylight, white balanced on `white`.
fn respond(up: &Upsampler, sens: &[Spectrum; 3], rgb: [f64; 3], gains: [f64; 3]) -> [f64; 3] {
    let s = up.spectrum(rgb);
    std::array::from_fn(|c| spectrum::dot(&s, &sens[c]) * gains[c])
}

#[test]
fn fitted_profile_recovers_colours_for_a_synthetic_camera() {
    let up = Upsampler::new();
    let sens = camera_sensitivities();
    let white = up.spectrum([1.0, 1.0, 1.0]);
    let gains: [f64; 3] = std::array::from_fn(|c| 1.0 / spectrum::dot(&white, &sens[c]));

    let reference = colorchecker_linear();
    let camera: Vec<[f64; 3]> = reference
        .iter()
        .map(|r| respond(&up, &sens, *r, gains))
        .collect();

    let profile = fit("synthetic", &camera, &reference, FitOptions::default()).unwrap();
    let report = evaluate(&profile, &camera, &reference);
    assert!(report.mean < 3.0, "mean dE {}", report.mean);

    // Held-out colours.
    for rgb in [
        [0.3, 0.2, 0.1],
        [0.1, 0.3, 0.15],
        [0.15, 0.2, 0.5],
        [0.5, 0.5, 0.2],
    ] {
        let got = color::mul_vec(&profile.camera_to_linear, respond(&up, &sens, rgb, gains));
        let de = color::delta_e76(got, rgb);
        assert!(de < 6.0, "held-out {rgb:?} off by dE {de}");
    }
}

#[test]
fn a_raw_metadata_profile_and_a_fit_agree_on_the_same_camera() {
    // Build the "true" camera matrix, derive a DNG-style matrix from it, and
    // check from_xyz_to_cam gives the same transform as fitting.
    let cam_from_srgb = [[0.75, 0.2, 0.05], [0.12, 0.78, 0.10], [0.04, 0.16, 0.80]];
    let xyz_to_cam = color::mul_mat(&cam_from_srgb, &color::XYZ_TO_SRGB);
    let from_meta = hl_profile::CameraProfile::from_xyz_to_cam("meta", xyz_to_cam).unwrap();

    let reference = colorchecker_linear();
    let camera: Vec<[f64; 3]> = reference
        .iter()
        .map(|r| color::mul_vec(&cam_from_srgb, *r))
        .collect();
    let fitted = fit("fit", &camera, &reference, FitOptions::default()).unwrap();

    for r in &reference {
        let c = color::mul_vec(&cam_from_srgb, *r);
        let a = color::mul_vec(&fitted.camera_to_linear, c);
        // The metadata profile expects D65-balanced input, so scale by the
        // sensor's response to white first.
        let white = color::mul_vec(&cam_from_srgb, [1.0, 1.0, 1.0]);
        let balanced = [c[0] / white[0], c[1] / white[1], c[2] / white[2]];
        let b = color::mul_vec(&from_meta.camera_to_linear, balanced);
        assert!(color::delta_e76(a, b) < 0.5, "patch {r:?}: {a:?} vs {b:?}");
    }
}
