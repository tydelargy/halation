# CLAUDE.md

Rules for every person and every agent that changes this repository. Read this
file first. Follow it exactly. If a rule is wrong, change the rule.

## The project

Halation is a film emulator in Rust. It develops raw photos to scene-linear
images, then runs them through a spectral model of a colour negative and its
print. The effects of film should come from the physics of the model, not from
filters added on top.

When you choose between two designs, choose the one that keeps the model
physical and the numbers editable.

## Repository map

| Path | Content |
|---|---|
| `crates/core/` | `hl-core`. Images, colour maths, spectra, blur, I/O, the test scene. |
| `crates/profile/` | `hl-profile`. Camera profiles. |
| `crates/raw/` | `hl-raw`. Raw decoding and development. The only place that uses `rawler`. |
| `crates/film/` | `hl-film`. The film model and presets. |
| `crates/cli/` | `hl-cli`. The `halation` binary. |
| `crates/editor/` | `hl-editor`. The `halation-editor` binary. |
| `docs/` | Design, decisions, research, plans, RFCs. |

Dependencies go one way: `core` ← `profile` ← `raw`; `core` ← `film`; the two
binaries use everything. `film` never depends on `raw`.

## Rules

1. **Pixels are scene-linear and unclamped.** A highlight 16 times brighter than
   diffuse white is 16.0. Clamp only at the last step, when making a display
   image. Never clamp inside the raw or film pipeline.
2. **Radii are fractions of the image's long edge.** A preview and a full render
   must look the same.
3. **Every film parameter is plain data** in `FilmStock` and round-trips through
   TOML. Do not hide a constant in the film code that a person should be able to
   tune.
4. **Presets are invented, not measured.** Do not name a preset after a real
   film, and do not claim it matches one.
5. **Test behaviour, not just code.** A film change needs a test that states what
   the change does to the picture (neutrality, roll-off, halation). Prefer
   synthetic inputs with a known answer.
6. **Raw decoding stays in `crates/raw/src/decode.rs`.** The rest of the crate works
   on a `Mosaic`, so it can be tested without a file.
7. **Docs in `crates/` describe only what the code does now.** Plans and
   proposals go in `docs/`.

## Commands

```sh
cargo nextest run --workspace      # tests (not `cargo test`)
cargo clippy --workspace --all-targets
cargo fmt --all
```

This repository uses `jj`. Make small commits, one idea each. Do not push
without being asked.
