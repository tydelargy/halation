//! A spectral physical model of a colour negative and its print.
//!
//! The chain is the one a lab uses:
//!
//! 1. **Expose the negative.** Scene-linear RGB becomes a spectrum. Each of the
//!    three layers integrates it against its own spectral sensitivity.
//! 2. **Spread the light.** Scatter softens detail. Halation adds light that
//!    bounced off the base. Both act on exposure, before development.
//! 3. **Develop.** A characteristic curve turns each layer's exposure into dye
//!    density. Layers inhibit each other a little. Grain is added here.
//! 4. **Print.** Light passes through the negative's dyes, spectrally, and
//!    exposes a second, paper emulsion.
//! 5. **View.** The print's dyes filter the viewing light. That spectrum becomes
//!    display RGB.
//!
//! Contrast roll-off, highlight compression, colour crosstalk and halation are
//! not separate effects here. They fall out of the curves, the overlapping
//! spectra and the extra exposure.
//!
//! ```
//! use hl_film::{Film, presets};
//! use hl_core::LinearImage;
//!
//! let film = Film::new(presets::by_name("neutral").unwrap()).unwrap();
//! let scene = LinearImage::filled(8, 8, [0.18, 0.18, 0.18]);
//! let print = film.develop(&scene);
//! // Mid-gray prints to mid-gray.
//! assert!((print.get(4, 4)[1] - 0.18).abs() < 0.01);
//! ```

mod film;
pub mod presets;
pub mod spatial;
mod stock;

pub use film::{Film, Trace, View};
pub use stock::{
    Curve, Emulsion, FilmStock, Grain, Halation, Interlayer, Layer, Lobe, Print, Scatter,
    StockError,
};
