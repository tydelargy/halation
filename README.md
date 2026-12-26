# Halation

A film emulator written in Rust. It develops a raw photo as cleanly as it can,
then runs the result through a physical model of a colour negative and its
print. Halation, highlight roll-off, colour crosstalk and grain are not filters
painted on top. They come out of the model.

| The scene, plain sRGB | Through the `neutral` stock | Through `warm-halation` |
|---|---|---|
| ![original](crates/film/images/scene-original.jpg) | ![neutral](crates/film/images/neutral.jpg) | ![warm](crates/film/images/warm-halation.jpg) |

The scene is synthetic (`halation synth`): a step wedge, colour swatches, ramps
and bright lights in a dark room. In the plain image the wedge and the window
clip to white. On the print the top steps of the wedge are still apart, the
lights bloom, and the window glows into the room with a warm halo.

## Status: a first draft

Everything works end to end, with 155 tests and a doctest. Be aware of what has **not** been
done:

* **Raw files are untested on real data.** Decoding uses `rawler` and the
  development code is tested on synthetic mosaics, but no real raw file has been
  run through it yet. Try `halation info your.dng` first.
* **The film stocks are invented.** The four presets show what the model can do.
  They are not measurements of any real film. See
  [`docs/design/film-model.md`](docs/design/film-model.md).
* **Spectra are analytic approximations.** The colour matching functions and the
  daylight are fitted curves, so there are no data tables yet.

The full list of limits and what comes next is in
[`docs/planning/roadmap.md`](docs/planning/roadmap.md).

## Try it

```sh
cargo build --release

# A synthetic scene, so you need no raw file.
target/release/halation synth -o scene.exr

# Through a stock. Output format follows the extension.
target/release/halation film scene.exr -s warm-halation -o print.png

# The developed negative, backlit. It is orange.
target/release/halation film scene.exr --view negative -o negative.png

# A real raw file.
target/release/halation info IMG_0001.dng
target/release/halation film IMG_0001.dng --auto-exposure -s neutral -o print.jpg

# The editor.
target/release/halation-editor path/to/folder
```

![The editor](crates/editor/images/editor.png)

## How it works

```
raw  →  demosaic  →  white balance  →  camera profile  →  scene-linear RGB
                                                              │
            ┌─────────────────────────────────────────────────┘
            ▼
  spectrum  →  expose three layers  →  scatter + halation  →  develop (H&D curves)
                                                                  │
            ┌─────────────────────────────────────────────────────┘
            ▼
  light through the negative's dyes  →  expose paper  →  develop  →  view under daylight
```

The pipeline keeps values above 1.0 all the way to the film, because halation
is driven by highlights that a display could not show. See
[`docs/design/architecture.md`](docs/design/architecture.md).

## Layout

| Path | Content |
|---|---|
| `crates/core/` | `hl-core`. Image buffer, colour maths, spectra, blur, I/O, the test scene. |
| `crates/profile/` | `hl-profile`. Camera profiles: from a raw file's matrix, or fitted to a chart. |
| `crates/raw/` | `hl-raw`. Raw decoding, demosaicing and development. |
| `crates/film/` | `hl-film`. The film model and the presets. |
| `crates/cli/` | `hl-cli`. The `halation` command. |
| `crates/editor/` | `hl-editor`. The `halation-editor` window. |
| `docs/` | Design, decisions, research, plans and proposals. |

## Develop

```sh
cargo nextest run --workspace
cargo clippy --workspace --all-targets
cargo fmt --all

# Rebuild the lookbook sheets (needs Python with Pillow and network access)
cargo build --release && python3 scripts/lookbook.py
```

The licence is MIT or Apache-2.0.
