# 0002: Analytic spectra first, data tables later

**Context.** A spectral model needs the CIE observer, a daylight illuminant, and
an RGB-to-spectrum method. Typing in published tables from memory is error-prone.

**Decision.** Use the Wyman-Sloan-Shirley multi-lobe fit for the CIE 1931 curves,
a 6504 K blackbody for daylight, and three broad Gaussian primaries for upsampling.
Unit tests check the round trip: RGB to spectrum and back is exact.

**Consequences.**

* No data files in the first draft, and every number is checkable in code.
* Small known errors: the fit is within a few percent of the tables, and the
  blackbody is not D65. White is exact by construction because every conversion
  is normalised against the same illuminant.
* The upsampling is not a good model of real reflectances. Replacing it with the
  Jakob-Hanika method, and the illuminant and CMFs with real tables, is on the
  roadmap. Only `hl-core::spectrum` changes.
