# Architecture

## The two halves

Halation does two jobs that need different kinds of care.

1. **Develop the raw.** Get from sensor data to the most honest scene-linear
   picture available. Accuracy matters. Taste does not. Nothing here adds
   contrast, a tone curve or sharpening.
2. **Expose film.** Treat that picture as light in front of a camera loaded with
   a negative, and simulate what happens. Taste lives here, in the numbers of a
   `FilmStock`.

The line between them is **scene-linear, unclamped RGB** in linear sRGB
primaries. Values above 1.0 are real. A window that is 30 times brighter than
mid-gray is 30 times larger than 0.18, and the film responds to that.

## Crates

```
hl-core  ◄── hl-profile ◄── hl-raw ◄──┐
   ▲                                    ├── hl-cli     (halation)
   └──────── hl-film ◄──────────────────┤
                                        └── hl-editor  (halation-editor)
```

* `hl-core` has no knowledge of cameras or film. It has the image type, colour
  maths, spectral basics, a blur, file I/O and the test scene.
* `hl-profile` is the camera-to-scene colour step. It knows nothing about raw
  files, only about 3x3 matrices and patches.
* `hl-raw` reads and develops raw files. `rawler` is used in one file
  (`decode.rs`) and nowhere else.
* `hl-film` takes a `LinearImage` and a `FilmStock` and returns a `LinearImage`.
  It does not know where the image came from.
* The two binaries are thin. The CLI commands are plain functions; the editor
  keeps its logic (sidecars, folder scan, render worker) apart from its egui code
  so the logic is tested without a window.

## Data that people edit

| Thing | Format | Made by |
|---|---|---|
| Camera profile | TOML (`CameraProfile`) | `halation profile from-raw`, `profile fit`, by hand |
| Film stock | TOML (`FilmStock`) | `halation stocks NAME`, the editor's Save button, by hand |
| Per-image look | `IMAGE.halation.toml` | the editor |

All three are plain numbers that round-trip exactly, so a look can be diffed,
copied between images and kept in version control.

## Performance

The film model is per pixel and parallel with `rayon`. Measured in a release
build on a 1200x800 image (about 1 megapixel): `reference` 0.06 s, the stocks with
halation and grain 0.15 s. The cost is mostly two spectral passes of 41
wavelengths per pixel and the blurs. The editor previews at 1400 pixels on the
long edge so sliders stay live, and renders the full image only on export.

Halation radii are large. Blurs above about 6 pixels run on a downsampled copy
(`hl_core::filter::blur_large`) so cost does not grow with radius.
