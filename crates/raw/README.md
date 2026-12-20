# hl-raw

Raw decoding, demosaicing and development to a scene-linear image.

```rust
let raw = hl_raw::load_raw(path)?;                       // black-subtracted, normalised mosaic
let img = hl_raw::develop(&raw, &DevelopOptions::default());
// or, for any image file:
let img = hl_raw::open(path)?;
```

| Module | Content |
|---|---|
| `decode` | `load_raw` via `rawler`. The only place `rawler` is used. Gives a `RawFile`. |
| `mosaic` | `Cfa` (four Bayer patterns), `Mosaic`, and `Mosaic::from_rgb` to build a mosaic from a known image. |
| `demosaic` | `Bilinear` and `MalvarHeCutler`. |
| `develop` | White balance, highlight clip, demosaic, profile, exposure, orientation. |

## Options

`DevelopOptions { demosaic, white_balance, highlights, exposure, profile }`:

* `WhiteBalance`: `AsShot`, `Multipliers([r, g, b])`, `None`.
* `HighlightMode`: `Clip` (neutral highlights, the default) or `Keep`.
* `Exposure`: `Raw`, `Ev(x)`, `Auto` (geometric mean to 0.18).
* `ProfileChoice`: `Embedded` (from the file), `Custom(profile)`, `None`.

## Supported

Bayer sensors. Other sensors return `RawError::Unsupported`. `is_raw` and
`is_supported` check extensions.

## Not yet tried

**No real raw file has been run through `decode.rs`.** It is tested for its error
paths only. The rest of the crate is tested on synthetic mosaics. Try
`halation info FILE` on a real file before trusting anything.

## Tests

`cargo nextest run -p hl-raw`. They cover every Bayer pattern, exactness of both
demosaics on flat fields and linear gradients, that sensor samples pass through
untouched, edge mirroring that keeps the pattern, neutral edges, white balance,
clipping, exposure, profile choice and orientation.
