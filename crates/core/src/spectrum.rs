//! Spectral basics: a wavelength grid, the CIE 1931 observer, a daylight-like
//! illuminant, and RGB to spectrum upsampling.
//!
//! These are analytic approximations, chosen so there are no data tables to
//! type in. The colour matching functions are the multi-lobe Gaussian fit of
//! Wyman, Sloan and Shirley (2013). The illuminant is a 6504 K blackbody, which
//! is close to D65 but not equal to it. See `docs/design/film-model.md` for the
//! accuracy limits and the upgrade path.

use crate::color::{self, Mat3};

/// First wavelength of the grid, in nanometres.
pub const LAMBDA_MIN: f64 = 380.0;
/// Step of the grid, in nanometres.
pub const LAMBDA_STEP: f64 = 10.0;
/// Number of samples on the grid. It covers 380 nm to 780 nm.
pub const N: usize = 41;

/// A spectrum sampled on the shared wavelength grid.
pub type Spectrum = [f64; N];

/// Wavelength in nanometres of grid sample `i`.
pub fn lambda(i: usize) -> f64 {
    LAMBDA_MIN + LAMBDA_STEP * i as f64
}

/// Build a spectrum from a function of wavelength in nanometres.
pub fn from_fn(f: impl Fn(f64) -> f64) -> Spectrum {
    let mut s = [0.0; N];
    for (i, v) in s.iter_mut().enumerate() {
        *v = f(lambda(i));
    }
    s
}

/// A unit-peak Gaussian bump centred at `mu` with standard deviation `sigma`.
pub fn gaussian(lambda: f64, mu: f64, sigma: f64) -> f64 {
    (-0.5 * ((lambda - mu) / sigma).powi(2)).exp()
}

/// A generalised bump: `exp(-0.5 * |(λ - mu) / sigma|^power)`.
///
/// `power = 2` is a Gaussian. Larger powers give a flatter top and steeper
/// sides, which is the shape of a real dye's absorption band.
pub fn bump(lambda: f64, mu: f64, sigma: f64, power: f64) -> f64 {
    (-0.5 * ((lambda - mu) / sigma).abs().powf(power)).exp()
}

/// The sum of two spectra multiplied pointwise, integrated over the grid.
pub fn dot(a: &Spectrum, b: &Spectrum) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() * LAMBDA_STEP
}

fn piecewise_gauss(l: f64, mu: f64, s1: f64, s2: f64) -> f64 {
    let t = (l - mu) / if l < mu { s1 } else { s2 };
    (-0.5 * t * t).exp()
}

/// The CIE 1931 2-degree observer at `lambda` nm, as `[x̄, ȳ, z̄]`.
pub fn cie_xyz(l: f64) -> [f64; 3] {
    [
        1.056 * piecewise_gauss(l, 599.8, 37.9, 31.0)
            + 0.362 * piecewise_gauss(l, 442.0, 16.0, 26.7)
            - 0.065 * piecewise_gauss(l, 501.1, 20.4, 26.2),
        0.821 * piecewise_gauss(l, 568.8, 46.9, 40.5)
            + 0.286 * piecewise_gauss(l, 530.9, 16.3, 31.1),
        1.217 * piecewise_gauss(l, 437.0, 11.8, 36.0)
            + 0.681 * piecewise_gauss(l, 459.0, 26.0, 13.8),
    ]
}

/// Planck's law for a blackbody at `kelvin`, in arbitrary units.
pub fn blackbody(l_nm: f64, kelvin: f64) -> f64 {
    const C2: f64 = 1.438_776_877e-2; // second radiation constant, m*K
    let l = l_nm * 1e-9;
    1.0 / (l.powi(5) * ((C2 / (l * kelvin)).exp() - 1.0))
}

/// The reference "daylight" used for viewing and for balancing film: a 6504 K
/// blackbody normalised to a mean of 1.
pub fn daylight() -> Spectrum {
    let raw = from_fn(|l| blackbody(l, 6504.0));
    let mean = raw.iter().sum::<f64>() / N as f64;
    from_fn(|l| blackbody(l, 6504.0) / mean)
}

/// Tungsten-like light, a 3200 K blackbody normalised to a mean of 1.
pub fn tungsten() -> Spectrum {
    let raw = from_fn(|l| blackbody(l, 3200.0));
    let mean = raw.iter().sum::<f64>() / N as f64;
    from_fn(|l| blackbody(l, 3200.0) / mean)
}

/// XYZ of an emitted spectrum, scaled so that a spectrum equal to `white`
/// would have `Y = 1`.
pub fn emission_to_xyz(s: &Spectrum, white: &Spectrum) -> [f64; 3] {
    let mut xyz = [0.0; 3];
    let mut y_white = 0.0;
    for i in 0..N {
        let cmf = cie_xyz(lambda(i));
        for c in 0..3 {
            xyz[c] += s[i] * cmf[c];
        }
        y_white += white[i] * cmf[1];
    }
    [xyz[0] / y_white, xyz[1] / y_white, xyz[2] / y_white]
}

/// Linear sRGB of an emitted spectrum, relative to `white` having `Y = 1`.
pub fn emission_to_rgb(s: &Spectrum, white: &Spectrum) -> [f64; 3] {
    color::mul_vec(&color::XYZ_TO_SRGB, emission_to_xyz(s, white))
}

/// Turns linear RGB into a smooth, non-negative-ish spectrum that renders back
/// to the same RGB under the reference daylight.
///
/// The spectrum is a weighted sum of three broad Gaussian primaries. The
/// weights come from inverting the 3x3 matrix that projects the primaries to
/// RGB, so the round trip is exact by construction. Strongly saturated colours
/// can need a negative weight; [`Upsampler::spectrum`] clamps the result at
/// zero, which makes those colours slightly less saturated.
#[derive(Debug, Clone)]
pub struct Upsampler {
    primaries: [Spectrum; 3],
    inverse: Mat3,
    white: Spectrum,
}

impl Default for Upsampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Upsampler {
    /// Build the upsampler for the reference daylight.
    pub fn new() -> Self {
        let white = daylight();
        let centres = [(610.0, 45.0), (545.0, 40.0), (455.0, 32.0)];
        let primaries: [Spectrum; 3] = std::array::from_fn(|k| {
            let (mu, sigma) = centres[k];
            from_fn(|l| gaussian(l, mu, sigma) * white[((l - LAMBDA_MIN) / LAMBDA_STEP) as usize])
        });
        let mut m = [[0.0; 3]; 3];
        for (k, p) in primaries.iter().enumerate() {
            let rgb = emission_to_rgb(p, &white);
            for (row, v) in rgb.iter().enumerate() {
                m[row][k] = *v;
            }
        }
        let inverse = color::invert(&m).expect("the three primaries are linearly independent");
        Self {
            primaries,
            inverse,
            white,
        }
    }

    /// The reference white spectrum used for the projection.
    pub fn white(&self) -> &Spectrum {
        &self.white
    }

    /// The three primary spectra. A pixel's spectrum is a weighted sum of them.
    pub fn primaries(&self) -> &[Spectrum; 3] {
        &self.primaries
    }

    /// Weights of the three primaries that reproduce `rgb` exactly.
    pub fn weights(&self, rgb: [f64; 3]) -> [f64; 3] {
        color::mul_vec(&self.inverse, rgb)
    }

    /// A spectrum for `rgb`, clamped to be non-negative.
    pub fn spectrum(&self, rgb: [f64; 3]) -> Spectrum {
        let w = self.weights(rgb);
        let mut s = [0.0; N];
        for (i, v) in s.iter_mut().enumerate() {
            let sum: f64 = (0..3).map(|k| w[k] * self.primaries[k][i]).sum();
            *v = sum.max(0.0);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn grid_covers_380_to_780() {
        assert_eq!(lambda(0), 380.0);
        assert_eq!(lambda(N - 1), 780.0);
    }

    #[test]
    fn bump_with_power_two_is_the_gaussian_and_higher_powers_are_boxier() {
        for l in [400.0, 520.0, 600.0] {
            assert!((bump(l, 550.0, 40.0, 2.0) - gaussian(l, 550.0, 40.0)).abs() < 1e-12);
        }
        // Inside one sigma a boxy bump is higher; far outside it is lower.
        assert!(bump(570.0, 550.0, 40.0, 4.0) > bump(570.0, 550.0, 40.0, 2.0));
        assert!(bump(650.0, 550.0, 40.0, 4.0) < bump(650.0, 550.0, 40.0, 2.0));
        assert_eq!(bump(550.0, 550.0, 40.0, 4.0), 1.0);
    }

    #[test]
    fn y_bar_peaks_near_555nm_at_about_one() {
        let (peak_l, peak) = (0..N)
            .map(|i| (lambda(i), cie_xyz(lambda(i))[1]))
            .fold((0.0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        assert!((550.0..=570.0).contains(&peak_l), "peak at {peak_l}");
        assert_relative_eq!(peak, 1.0, epsilon = 0.02);
    }

    #[test]
    fn equal_energy_spectrum_has_xyz_near_one() {
        let flat = from_fn(|_| 1.0);
        let xyz = emission_to_xyz(&flat, &flat);
        assert_relative_eq!(xyz[1], 1.0, epsilon = 1e-12);
        assert_relative_eq!(xyz[0], 1.0, epsilon = 0.05);
        assert_relative_eq!(xyz[2], 1.0, epsilon = 0.05);
    }

    #[test]
    fn daylight_is_bluer_than_tungsten() {
        let (d, t) = (daylight(), tungsten());
        let blue = (lambda(8) - LAMBDA_MIN) / LAMBDA_STEP;
        let red = (lambda(30) - LAMBDA_MIN) / LAMBDA_STEP;
        let (b, r) = (blue as usize, red as usize);
        assert!(d[b] / d[r] > t[b] / t[r]);
    }

    #[test]
    fn upsampling_round_trips_in_gamut_colours() {
        let up = Upsampler::new();
        for rgb in [
            [0.18, 0.18, 0.18],
            [1.0, 1.0, 1.0],
            [0.5, 0.3, 0.2],
            [0.1, 0.4, 0.2],
            [0.2, 0.25, 0.6],
            [4.0, 3.0, 2.0],
        ] {
            let back = emission_to_rgb(&up.spectrum(rgb), up.white());
            for c in 0..3 {
                assert_relative_eq!(back[c], rgb[c], epsilon = 1e-6, max_relative = 1e-4);
            }
        }
    }

    #[test]
    fn upsampled_spectra_are_never_negative() {
        let up = Upsampler::new();
        let s = up.spectrum([0.9, 0.01, 0.01]);
        assert!(s.iter().all(|v| *v >= 0.0));
    }

    #[test]
    fn white_upsamples_to_a_positive_smooth_spectrum() {
        let up = Upsampler::new();
        let w = up.weights([1.0, 1.0, 1.0]);
        assert!(w.iter().all(|x| *x > 0.0), "weights {w:?}");
    }
}
