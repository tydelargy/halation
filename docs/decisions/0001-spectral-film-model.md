# 0001: Model film spectrally, from physical parts

**Context.** Most film emulation is a colour lookup table or a set of curves plus
overlays for halation and grain. Those can look good, but every effect is
separate, so nothing interacts. The goal here is for effects to emerge.

**Decision.** Model the negative and print as three-layer emulsions with spectral
sensitivities, characteristic curves and dye absorption spectra. Light is a
spectrum on a 41-sample grid. Halation is extra exposure added before the curve.

**Consequences.**

* Roll-off, crosstalk, hue shifts and the orange mask come out of the numbers.
* Halation depends on how bright the source is, because it passes through the
  same curve as everything else.
* Every parameter has a physical meaning, which makes the editor's controls
  honest. It also means a real stock can be entered from a data sheet.
* It costs more per pixel than a lookup table (about 80 `exp` calls). Acceptable
  at this scale. A 3-D lookup over densities is the escape hatch.
* It is harder to hit an exact look. Tuning the presets showed this: saturation
  came from boxier dye bands and more contrast, not from a single saturation
  control.
