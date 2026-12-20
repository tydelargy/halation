# Roadmap

In rough order of value.

## 1. Prove the raw path on real files

Nothing has run through `decode.rs` on a real raw file. Try a few cameras
(`halation info` first, then `halation develop`). Check black and white levels,
as-shot white balance, the Bayer pattern after cropping, orientation, and that the
embedded profile gives sane colour. Add a small real DNG as a test fixture if the
licence allows.

## 2. Real film data

* Replace the invented presets with stocks built from data sheets.
* Real CIE 1931 tables and a real D65 table in place of the analytic versions.
* Jakob-Hanika spectral upsampling.
* A loader for sampled spectra (CSV), not only lobes.

## 3. Better colour

* Fit neutrality across the whole ramp, not just at mid-gray
  ([RFC 0001](../rfcs/0001-fit-neutral-axis.md)).
* A camera profile built from known spectral sensitivities, for cameras where
  they are published.
* A second profile route that is not a matrix (a small LUT or root-polynomial fit).
* Chromatic adaptation for scenes that are not D65-balanced.

## 4. Better raw development

* An adaptive demosaic (RCD or similar). Malvar-He-Cutler is a baseline.
* X-Trans support.
* Highlight reconstruction beyond clipping.
* Lens corrections and noise reduction.

## 5. Better film

* Wavelength-dependent halation, and an anti-halation layer.
* Adjacency effects (spatial inter-layer inhibition).
* A grain model with size and clumping that depend on density.
* A 3-D lookup table of the density-to-colour step, for speed on large images.
* Optional scan stage: scanner, not print.

## 6. Editor

* Zoom, pan, and side-by-side before and after.
* Plots of the characteristic curves and the spectra being edited.
* Histogram and clipping warnings.
* Batch export and copy-look-to-selection.
* A calibration view: the step wedge and swatches through the current stock.
* Native file dialogs.

## Smaller items

* Video of a slider drag in the README.
* CI.
* Benchmarks.
