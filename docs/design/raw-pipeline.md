# The raw pipeline

`hl-raw` turns a raw file into a scene-linear `LinearImage`. The steps are in
`develop.rs`.

1. **Decode** (`decode.rs`, via `rawler`). Crop to the recommended area. Subtract
   black level (a repeating pattern, so per-site) and divide by white level,
   so sensor saturation is 1.0. Read the Bayer pattern from the top-left of the
   crop, so an odd crop offset does not break the pattern. Read the as-shot white
   balance, the orientation and the colour matrix.
2. **White balance.** Multiply each sensor site by its channel's multiplier
   (green fixed at 1), **before** demosaicing, so interpolation sees balanced
   data.
3. **Highlights.** By default clip every site at the lowest channel's saturation
   level, so a blown highlight is neutral. `Keep` leaves them alone and lets a
   partly clipped highlight show a cast.
4. **Demosaic.** Bilinear or Malvar-He-Cutler (the default). Edges mirror by an
   even offset, so a mirrored sample is always the same colour as the one it
   replaces. Clamping would break the pattern at the border.
5. **Camera profile.** A 3x3 from white-balanced camera RGB to linear sRGB. See
   below.
6. **Exposure.** `Raw` (saturation is 1.0), `Ev(x)`, or `Auto` (geometric mean
   luminance to 0.18).
7. **Orientation.** The EXIF orientation is applied last.

## Camera profiles

A profile is a 3x3 matrix in a TOML file. There are two sources.

* **From the file.** A raw file carries a DNG-style matrix from XYZ (D65) to
  camera RGB. The profile is `XYZ_TO_SRGB * inverse(M) * diag(M * D65)`, which
  expects D65-balanced input and maps `(1, 1, 1)` to `(1, 1, 1)`.
* **Fitted to a chart.** `halation profile sample` reads a 6x4 chart image
  (developed with `--profile none`) and prints 24 patches. `profile fit` solves
  for the matrix that best maps them to the ColorChecker reference, by least
  squares, with an optional constraint that white stays white. It reports ΔE per
  patch.

A matrix is the simplest profile. It cannot fix metamerism. For a camera whose
spectral sensitivities are known, a better route is to build the profile from
those spectra directly; see the roadmap.

## What is not supported

* Non-Bayer sensors (Fuji X-Trans, Foveon). `load_raw` returns `Unsupported`.
* Linear raw (some DNGs). Same.
* Multi-shot and pixel-shift files.
* Lens corrections, noise reduction, dead pixel repair.

## Tests

The raw code is tested on **synthetic** data: a known RGB image is sampled
through a colour filter array to make a mosaic, then developed. Tests cover flat
fields, linear gradients (exact in the interior), neutral edges, every Bayer
pattern, edge mirroring, white balance, clipping, exposure and orientation.
**No real raw file has been run through `decode.rs` yet.** It is tested only for
its error paths. This is the biggest gap in the project.
