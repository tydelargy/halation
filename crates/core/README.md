# hl-core

The shared base. It knows nothing about cameras or film.

| Module | What it has |
|---|---|
| `image` | `LinearImage`: a row-major `f32` RGB buffer. Auto exposure, EXIF orientation, box downscale. |
| `color` | 3x3 matrices (multiply, invert), sRGB transfer functions, XYZ and Lab, ΔE76. |
| `spectrum` | A 41-sample wavelength grid, the CIE 1931 observer, daylight and tungsten, and `Upsampler` from RGB to spectrum. |
| `filter` | Gaussian blur, and `blur_large` which stays cheap at any radius. |
| `io` | Load and save PNG, JPEG, TIFF and OpenEXR. |
| `synth` | A test scene with a step wedge, swatches, ramps and bright lights. |

## Conventions

* Pixels are **scene-linear and unclamped**. Display formats are decoded from sRGB
  on load and encoded on save. EXR is stored linear.
* The working space is linear sRGB primaries, D65.
* Spectra are on a fixed grid, 380 to 780 nm in 10 nm steps.

## The upsampler

`Upsampler` turns RGB into a spectrum made of three broad Gaussian primaries
times the daylight. Weights come from inverting the 3x3 that projects the
primaries to RGB, so the round trip is exact. `weights()` is linear and
unclamped; `spectrum()` clamps at zero, which slightly desaturates very saturated
colours. The CIE curves and the daylight are analytic approximations. See
`docs/design/film-model.md`.

## Tests

`cargo nextest run -p hl-core`. They check, among other things: matrix inverses,
sRGB round trips, the observer's peak at 555 nm, upsampling round trips, blur
energy and variance, `blur_large` against the exact blur, EXR round trips above
1.0, and that the test scene's wedge rises one stop per step.
