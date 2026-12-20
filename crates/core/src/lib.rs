//! Shared building blocks for Halation: image buffers, colour maths, spectral
//! basics, image I/O and a Gaussian blur.
//!
//! Every pixel value in this workspace is **scene-linear** unless a function says
//! otherwise. Values are not clamped to 1.0. A highlight that is 16 times
//! brighter than diffuse white is stored as 16.0, because the film model needs
//! that headroom.

pub mod color;
pub mod filter;
pub mod image;
pub mod io;
pub mod spectrum;
pub mod synth;

pub use color::Mat3;
pub use image::LinearImage;
