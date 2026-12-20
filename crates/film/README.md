# hl-film

A spectral model of a colour negative and its print.

```rust
use hl_film::{Film, presets};

let film = Film::new(presets::by_name("warm-halation").unwrap())?;
let print = film.develop(&scene);            // LinearImage in, LinearImage out
```

The output is linear display RGB in `0..=1`. Encode it with sRGB to show it.

| Module | Content |
|---|---|
| `stock` | `FilmStock` and its parts: `Emulsion`, `Layer`, `Curve`, `Lobe`, `Interlayer`, `Scatter`, `Halation`, `Grain`, `Print`. Saved as TOML. |
| `film` | `Film`: the compiled model. `develop`, `develop_view`, `develop_pixel`, `trace_pixel`. |
| `spatial` | Scatter, halation and grain. |
| `presets` | `reference`, `neutral`, `warm-halation`, `vivid`. **Invented, not measured.** |

![the stocks](images/neutral.jpg)

| `reference` | `neutral` | `warm-halation` | `vivid` |
|---|---|---|---|
| ![](images/reference.jpg) | ![](images/neutral.jpg) | ![](images/warm-halation.jpg) | ![](images/vivid.jpg) |

| `warm-halation` with halation off | The same, with halation on | The developed negative |
|---|---|---|
| ![](images/warm-no-halation.jpg) | ![](images/warm-halation.jpg) | ![](images/negative.jpg) |

## Use

* `develop(&img)`: the full chain, with scatter, halation and grain.
* `develop_view(&img, View::Negative)`: the developed negative, backlit.
* `develop_pixel(rgb)`: one value, no spatial effects or grain. Use it for curves.
* `trace_pixel(rgb)`: every intermediate value for one pixel: layer exposure,
  negative density, paper exposure, paper density, output.

`Film::new` validates the stock and balances the print so a 0.18 patch prints
neutral. It returns `StockError` for bad numbers or a stock it cannot balance.

## Stocks

`FilmStock::to_toml` and `from_toml` round-trip exactly. Missing optional sections
default. See `docs/design/film-model.md` for what every number means, how the
print is calibrated, and the **known limits**: the stocks are invented, neutrals
drift away from mid-gray, and the spectra are analytic approximations.

## Tests

`cargo nextest run -p hl-film`. Behaviour tests in `tests/behaviour.rs` state what
the model should do: mid-gray prints neutral for every preset; output rises with
exposure; highlights roll off instead of clipping; printer lights warm and cool
the print as a real printer does; halation puts a warm glow around a bright
light, grows with its brightness and is absent when switched off; halation looks
the same at any resolution; grain is deterministic; bad stocks are rejected;
nothing produces NaN, including for negative and extreme inputs.
