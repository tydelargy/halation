# 0004: TOML for stocks, profiles and per-image looks

**Context.** The point of the project is control. Looks must be inspectable and
repeatable.

**Decision.** `FilmStock`, `CameraProfile` and the editor's sidecar are all
`serde` structs saved as TOML. Optional sections (scatter, halation, grain,
inter-layer inhibition) default when missing, and lobe shapes default to
Gaussian, so a small hand-written file is valid.

**Consequences.**

* Looks diff cleanly and can live in version control.
* The sidecar stores the **whole stock**, not a preset name, so changing a preset
  in the code never changes an old look.
* Adding a field needs a `#[serde(default)]` to keep old files loading.
