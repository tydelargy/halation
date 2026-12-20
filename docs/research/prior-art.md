# Prior art

Written from memory of these projects, not from a fresh reading. Links and claims
should be checked before relying on them.

| Project | What it does | What to take from it |
|---|---|---|
| agx-emulsion | Open-source Python spectral simulation of negative and print, with halation and grain | The closest to this project. Compare its data and its calibration approach. |
| Filmulator | Simulates development chemistry: reaction and diffusion in the developer | A different physical idea: development as a process in time, not a curve. Good source for how contrast and edge effects arise. |
| Negative Lab Pro | Converts scanned negatives to positives | The reverse problem. Useful for what a negative should look like. |
| Dehancer, FilmConvert | Commercial film looks, mostly empirical | The visual bar. Their halation and grain controls show what people want to adjust. |
| darktable / RawTherapee | Open raw developers | Reference for demosaic and profile handling. |

## Papers and methods

* Malvar, He, Cutler. *High-quality linear interpolation for demosaicing of
  Bayer-patterned color images.* ICASSP 2004. Used here for demosaicing.
* Wyman, Sloan, Shirley. *Simple analytic approximations to the CIE XYZ color
  matching functions.* Journal of Computer Graphics Techniques, 2013. Used here
  for the observer.
* Jakob, Hanika. *A low-dimensional function space for efficient spectral
  upsampling.* Computer Graphics Forum, 2019. The planned replacement for the
  three-Gaussian upsampler.
* Manufacturer data sheets for colour negative and print films: spectral
  sensitivity, spectral dye density and characteristic curves. The source of
  real stock numbers.

## Open questions

* How much of the look of a real stock is the curves and spectra, and how much is
  inter-layer and adjacency chemistry? The model has the first and a simple form
  of the second.
* How wavelength-dependent is halation? The base and the anti-halation layer
  reflect and absorb differently by wavelength. The model uses one glow per layer.
