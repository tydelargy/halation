# The film model

This page describes what `hl-film` computes, where its numbers come from, and
where it is wrong.

## The chain

A colour negative has three dye-forming layers. Seen from the lens: a
blue-sensitive layer (forms yellow dye), a green-sensitive layer (magenta), a
red-sensitive layer (cyan), then the base. A lab exposes a paper through the
developed negative, and the paper has the same three layers.

For each pixel:

1. **Spectrum.** Scene RGB becomes a spectrum on a 380 to 780 nm grid, 10 nm
   steps, 41 samples.
2. **Negative exposure.** Each layer integrates the spectrum against its
   sensitivity. This is linear, so it is one 3x3 matrix, computed once. Each
   sensitivity is scaled so that RGB `(1, 1, 1)` exposes every layer to exactly
   1.0.
3. **Spread the light.** On the three exposure planes: scatter, then halation.
4. **Develop.** Each layer's exposure becomes dye density through its
   characteristic curve. Layers inhibit each other. Grain is added to density.
5. **Print.** White light passes through the negative. The transmittance is
   `T(λ) = 10^-(D_c·a_c(λ) + D_m·a_m(λ) + D_y·a_y(λ))`, where `a(λ)` is each dye's
   absorption per unit density. That light exposes the three paper layers.
6. **Develop the paper** with its own curves.
7. **View.** The print's reflectance is `10^-(…)` through its own dyes, lit by
   daylight, integrated against the CIE observer, converted to linear sRGB.
   Colours that fall outside sRGB are pulled toward their own luminance just far
   enough to be non-negative.

## What falls out of it

| Look | Where it comes from |
|---|---|
| Highlight roll-off | The shoulder of the logistic curve, in both the negative and the paper. There is no tone curve to add. |
| Long toe, soft shadows | The toe of the same curves. |
| Colour crosstalk and hue shifts | Overlapping layer sensitivities and the unwanted absorption of dyes. |
| Slightly warm shadows, cool highlights | Dye absorption changing with density. A real "crossover". |
| Orange negative | The base density of each layer, `d_min`. The "orange mask" is just a stock whose yellow and magenta layers have more base density. |
| Halation | Light returning from the base re-exposes the layers. It is added **before** the curve, so a very bright source drives a wide glow into the shoulder. Red-sensitive layers sit nearest the base, so they get the most, and the glow is warm. |
| Purer colours | Inter-layer inhibition. A strongly developed layer holds back its neighbours. |

## The numbers

A `FilmStock` is plain data. All of it can be saved as TOML and edited.

**Layers** (`negative.layers[i]`, `print.emulsion.layers[i]`, in the order red-,
green-, blue-sensitive):

* `sensitivity`: a list of lobes, `amplitude * exp(-0.5 * |(λ - center) / sigma|^power)`.
* `dye`: the same, for the absorption of the dye that layer forms. The first
  lobe is the main band; later lobes are unwanted absorption. A `power` above 2
  makes a band boxier, which is how real dyes look.
* `curve`: `d_min`, `d_max`, `gamma` (slope at the midpoint, density per log10
  exposure) and `mid_log_exposure`. The curve is logistic:
  `D = d_min + (d_max - d_min) / (1 + exp(-s (log10 E - mid)))` with
  `s = 4 gamma / (d_max - d_min)`.

**Spatial** (`scatter`, `halation`, `grain`): radii are fractions of the long
edge, so previews match full renders.

**Print**: `exposure_ev`, `lights_ev` (colour timing), `gray_reflectance`.

## Calibration

A real lab times each print so a gray card prints gray. Halation does the same.
When a `Film` is built it finds the paper densities that make a 0.18 scene patch
print as a neutral gray at `gray_reflectance` (Newton iteration on the dye
spectra), inverts the paper curves to get the exposures that give those
densities, and stores the scale. It includes the extra light halation adds to a
uniform field, so raising halation does not shift the mid-tones.

`print.lights_ev` and `print.exposure_ev` are then applied on top. They work like
a real printer: more red light exposes the red-sensitive paper layer more, which
forms more cyan dye, so the print has **less** red.

## Known limits

These are real. Do not paper over them.

* **The presets are invented.** They were tuned by scanning parameters against
  ColorChecker patches. In that scan, hues stayed within roughly 10 degrees and
  colours came out somewhat less saturated than the input (about 0.8 of its
  chroma relative to lightness). The scan was run on parameters close to, not
  identical to, the shipped presets. They match no real stock.
* **Neutral drift.** Mid-gray is exactly neutral. Away from it the ramp drifts:
  within about 13 % from -2 to +4 stops, growing in the deep shadows (a warm
  cast below -3 stops). Highlights lean slightly green. Real prints cross over
  too, but this is more than it should be. See
  [RFC 0001](../rfcs/0001-fit-neutral-axis.md).
* **Spectral upsampling is simple.** Three broad Gaussians, exact for the RGB
  round trip but not a good model of real reflectances. Saturated colours need
  negative weights, so their spectra are not physical.
* **Analytic spectra.** CIE 1931 is the Wyman-Sloan-Shirley multi-lobe fit. The
  illuminant is a 6504 K blackbody, which is near D65 but is not D65. Both are
  small errors next to the invented stocks.
* **Halation is done per layer, not per wavelength.** Each layer's exposure is
  blurred and added back. A green light therefore makes a warm halo only through
  the overlap of the layers' sensitivities, not through the base's spectral
  reflectance.
* **No adjacency effects.** Inter-layer inhibition acts within a pixel. Real
  DIR couplers also act across space, which raises edge sharpness.
* **Grain is simple.** Gaussian-ish noise on density, stronger at mid density,
  independent per layer. It is not a model of crystals or dye clouds.
* **Sizes are relative.** There is no physical film format. Radii are fractions
  of the long edge.
* **Cost.** Each pixel does about 80 `exp` calls in the two spectral passes. A
  lookup table over the three densities would be faster; it has not been needed.

## Making a real stock

Take a manufacturer's data sheet. Read off the spectral sensitivity curves, the
dye density curves and the characteristic curves. Fit lobes to them (or add more
lobes) and write the numbers into a TOML file. `halation stocks neutral` prints a
complete file to start from. Nothing in the code needs to change.
