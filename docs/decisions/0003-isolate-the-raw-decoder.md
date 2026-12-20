# 0003: Isolate the raw decoder behind a mosaic

**Context.** Raw decoding is a large, fast-moving dependency. `rawler` was chosen
because it supports many cameras and exposes black and white levels, white
balance and colour matrices. No raw files were available to test against when
this was written.

**Decision.** Only `crates/raw/src/decode.rs` imports `rawler`. It returns a
`RawFile` holding a normalised `Mosaic`. Everything else works on that.

**Consequences.**

* Demosaicing, white balance, clipping and exposure are tested with synthetic
  mosaics, with no files.
* Swapping decoders touches one file.
* The decode path itself is only tested on error cases until real files are
  tried. This is recorded as the biggest gap.
