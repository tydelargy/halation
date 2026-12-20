# hl-profile

Camera profiles. A profile turns **white-balanced camera RGB** into **scene-linear
sRGB-primaries RGB**. It is a 3x3 matrix in a small TOML file.

```toml
name = "My camera"
source = "fit to 24 patches"
camera_to_linear = [[1.62, -0.51, -0.11], [-0.2, 1.35, -0.15], [0.02, -0.4, 1.38]]
```

## Two sources

```rust
// From the DNG-style matrix in a raw file (XYZ D65 to camera).
let p = CameraProfile::from_xyz_to_cam("name", xyz_to_cam)?;

// Fitted to chart patches.
let p = hl_profile::fit("name", &camera_patches, &reference_patches, FitOptions::default())?;
let report = hl_profile::evaluate(&p, &camera_patches, &reference_patches);
```

`FitOptions { preserve_white: true }` (the default) forces each matrix row to sum
to 1, so `(1, 1, 1)` stays `(1, 1, 1)` and neutrals stay neutral however the
saturated patches pull.

`chart::colorchecker_linear()` gives the 24 reference patches, from the commonly
published sRGB values of the ColorChecker Classic, normalised to white = 1. They
are a good starting reference, not a measurement of your chart.

`parse_patches` reads `r g b` or `r,g,b` lines. The CLI uses it.

## Limits

A matrix cannot fix metamerism, and the embedded-matrix profile assumes D65
white balance. See `docs/design/raw-pipeline.md`.

## Tests

`cargo nextest run -p hl-profile`. The integration test invents a camera with
Gaussian spectral sensitivities, shoots the chart spectrally, fits a profile, and
checks it recovers held-out colours. Another checks the raw-metadata profile and
a fit agree on the same camera.
