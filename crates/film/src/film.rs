//! The compiled film: tables built once from a [`FilmStock`], then used per pixel.

use crate::spatial;
use crate::stock::{Curve, Emulsion, FilmStock, Lobe, StockError};
use hl_core::LinearImage;
use hl_core::color::{self, Mat3};
use hl_core::spectrum::{self, LAMBDA_STEP, N, Spectrum, Upsampler};
use rayon::prelude::*;

const LN10: f32 = std::f32::consts::LN_10;

/// What [`Film::develop_view`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The finished print, as seen under daylight.
    Print,
    /// The developed negative, backlit with daylight. It is orange.
    Negative,
}

/// A curve with its constants precomputed for `f32`.
#[derive(Debug, Clone, Copy)]
struct FastCurve {
    d_min: f32,
    span: f32,
    slope: f32,
    mid: f32,
}

impl FastCurve {
    fn new(c: &Curve) -> Self {
        let span = c.d_max - c.d_min;
        Self {
            d_min: c.d_min as f32,
            span: span as f32,
            slope: (4.0 * c.gamma / span) as f32,
            mid: c.mid_log_exposure as f32,
        }
    }

    #[inline]
    fn density(&self, e: f32) -> f32 {
        let x = e.max(1e-9).log10();
        self.d_min + self.span / (1.0 + (-self.slope * (x - self.mid)).exp())
    }
}

type Table = [[f32; N]; 3];

fn lobes_to_spectrum(lobes: &[Lobe]) -> Spectrum {
    spectrum::from_fn(|l| {
        lobes
            .iter()
            .map(|b| b.amplitude * spectrum::bump(l, b.center, b.sigma, b.power))
            .sum()
    })
}

fn to_f32(s: &Spectrum) -> [f32; N] {
    std::array::from_fn(|i| s[i] as f32)
}

/// Bring a colour that falls outside sRGB back inside.
///
/// Dyes can be more saturated than sRGB, which gives a negative component. This
/// moves the colour toward its own luminance by the least amount that makes
/// every component non-negative, so luminance and hue are kept.
fn gamut_map(rgb: [f32; 3]) -> [f32; 3] {
    let min = rgb[0].min(rgb[1]).min(rgb[2]);
    if min >= 0.0 {
        return rgb;
    }
    let y = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    if y <= 0.0 {
        return [0.0; 3];
    }
    let t = y / (y - min);
    [
        y + t * (rgb[0] - y),
        y + t * (rgb[1] - y),
        y + t * (rgb[2] - y),
    ]
    .map(|v| v.max(0.0))
}

/// A film ready to process images.
#[derive(Debug, Clone)]
pub struct Film {
    stock: FilmStock,
    /// RGB to the three negative layer exposures, including the stock's exposure.
    exposure: [[f32; 3]; 3],
    neg_curves: [FastCurve; 3],
    /// Inter-layer inhibition, `[i][j]` in log10 exposure per unit density.
    inhibition: [[f32; 3]; 3],
    print_curves: [FastCurve; 3],
    /// Dye absorption per unit density, per layer.
    neg_dyes: Table,
    print_dyes: Table,
    /// Printer light times paper sensitivity, normalised to sum to 1.
    print_weights: Table,
    /// Reflectance or transmittance spectrum to linear RGB, white = (1,1,1).
    rgb_weights: Table,
    /// Automatic print exposure scale that makes mid-gray neutral.
    print_scale: [f64; 3],
    /// `print_scale` with the user's colour timing and print exposure applied.
    print_gain: [f32; 3],
}

impl Film {
    /// Build a film from a stock. Validates it and balances the print.
    pub fn new(stock: FilmStock) -> Result<Self, StockError> {
        stock.validate()?;
        let up = Upsampler::new();

        // Layer sensitivities, each scaled so that daylight white exposes it to 1.
        let sens: Vec<Spectrum> = stock
            .negative
            .layers
            .iter()
            .map(|l| lobes_to_spectrum(&l.sensitivity))
            .collect();
        let w_white = up.weights([1.0, 1.0, 1.0]);
        let white_spec: Spectrum = spectrum::from_fn(|l| {
            let i = ((l - spectrum::LAMBDA_MIN) / LAMBDA_STEP).round() as usize;
            (0..3).map(|k| w_white[k] * up.primaries()[k][i]).sum()
        });
        let unit_weights: [[f64; 3]; 3] = std::array::from_fn(|c| {
            let mut e = [0.0; 3];
            e[c] = 1.0;
            up.weights(e)
        });
        let ev_gain = 2f64.powf(stock.exposure_ev);
        let exposure: [[f32; 3]; 3] = std::array::from_fn(|i| {
            let norm = spectrum::dot(&white_spec, &sens[i]);
            let dot_ps: [f64; 3] =
                std::array::from_fn(|k| spectrum::dot(&up.primaries()[k], &sens[i]));
            std::array::from_fn(|c| {
                ((0..3).map(|k| dot_ps[k] * unit_weights[c][k]).sum::<f64>() / norm * ev_gain)
                    as f32
            })
        });

        let dyes = |e: &Emulsion| -> Table {
            std::array::from_fn(|i| to_f32(&lobes_to_spectrum(&e.layers[i].dye)))
        };
        let curves = |e: &Emulsion| -> [FastCurve; 3] {
            std::array::from_fn(|i| FastCurve::new(&e.layers[i].curve))
        };

        // The printer light is daylight; paper sensitivities are normalised so an
        // empty negative exposes each paper layer to exactly 1.
        let day = spectrum::daylight();
        let print_weights: Table = std::array::from_fn(|j| {
            let s = lobes_to_spectrum(&stock.print.emulsion.layers[j].sensitivity);
            let mut w: Spectrum = std::array::from_fn(|i| s[i] * day[i]);
            let total: f64 = w.iter().sum();
            w.iter_mut().for_each(|v| *v /= total);
            to_f32(&w)
        });

        // Viewing: reflectance under daylight to linear RGB, white mapped to (1,1,1).
        let y_white: f64 = (0..N)
            .map(|i| day[i] * spectrum::cie_xyz(spectrum::lambda(i))[1])
            .sum();
        let mut rgb_w = [[0.0f64; N]; 3];
        let mut white_rgb = [0.0f64; 3];
        for i in 0..N {
            let cmf = spectrum::cie_xyz(spectrum::lambda(i));
            let xyz = [
                cmf[0] * day[i] / y_white,
                cmf[1] * day[i] / y_white,
                cmf[2] * day[i] / y_white,
            ];
            let rgb = color::mul_vec(&color::XYZ_TO_SRGB, xyz);
            for c in 0..3 {
                rgb_w[c][i] = rgb[c];
                white_rgb[c] += rgb[c];
            }
        }
        let rgb_weights: Table =
            std::array::from_fn(|c| std::array::from_fn(|i| (rgb_w[c][i] / white_rgb[c]) as f32));

        let mut film = Self {
            exposure,
            neg_curves: curves(&stock.negative),
            inhibition: std::array::from_fn(|i| {
                std::array::from_fn(|j| stock.interlayer.inhibition[i][j] as f32)
            }),
            print_curves: curves(&stock.print.emulsion),
            neg_dyes: dyes(&stock.negative),
            print_dyes: dyes(&stock.print.emulsion),
            print_weights,
            rgb_weights,
            print_scale: [1.0; 3],
            print_gain: [1.0; 3],
            stock,
        };
        film.calibrate()?;
        Ok(film)
    }

    /// The stock this film was built from.
    pub fn stock(&self) -> &FilmStock {
        &self.stock
    }

    /// The automatic per-channel print exposure that makes mid-gray neutral.
    pub fn print_scale(&self) -> [f64; 3] {
        self.print_scale
    }

    /// Light on a print layer: the negative's transmittance weighted by the
    /// printer light and the paper sensitivity. `1.0` for a clear negative.
    fn raw_print_exposure(&self, d: [f32; 3]) -> [f32; 3] {
        let mut e = [0.0f32; 3];
        for i in 0..N {
            let a = d[0] * self.neg_dyes[0][i]
                + d[1] * self.neg_dyes[1][i]
                + d[2] * self.neg_dyes[2][i];
            let t = (-LN10 * a).exp();
            for (j, ej) in e.iter_mut().enumerate() {
                *ej += t * self.print_weights[j][i];
            }
        }
        e
    }

    /// The colour of a spectrum made by three dye densities, viewed in daylight.
    fn view_dyes(&self, dyes: &Table, d: [f32; 3]) -> [f32; 3] {
        let mut rgb = [0.0f32; 3];
        for i in 0..N {
            let a = d[0] * dyes[0][i] + d[1] * dyes[1][i] + d[2] * dyes[2][i];
            let r = (-LN10 * a).exp();
            for (c, v) in rgb.iter_mut().enumerate() {
                *v += r * self.rgb_weights[c][i];
            }
        }
        gamut_map(rgb)
    }

    /// Develop the negative: each layer's density from the three exposures.
    ///
    /// Without inhibition this is three independent curves. With it, a first
    /// pass finds how far each layer would develop alone, and each layer's
    /// exposure is then held back in proportion to how far the *other* layers
    /// developed.
    fn negative_densities(&self, e: [f32; 3]) -> [f32; 3] {
        let alone: [f32; 3] = std::array::from_fn(|i| self.neg_curves[i].density(e[i]));
        if self.inhibition.iter().flatten().all(|k| *k == 0.0) {
            return alone;
        }
        std::array::from_fn(|i| {
            let held: f32 = (0..3)
                .filter(|j| *j != i)
                .map(|j| self.inhibition[i][j] * (alone[j] - self.neg_curves[j].d_min))
                .sum();
            self.neg_curves[i].density(e[i] * 10f32.powf(-held))
        })
    }

    fn print_densities(&self, d: [f32; 3]) -> [f32; 3] {
        let raw = self.raw_print_exposure(d);
        std::array::from_fn(|j| self.print_curves[j].density(raw[j] * self.print_gain[j]))
    }

    /// Layer exposures from scene RGB.
    fn layer_exposure(&self, rgb: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| {
            let m = &self.exposure[i];
            (m[0] * rgb[0] + m[1] * rgb[1] + m[2] * rgb[2]).max(0.0)
        })
    }

    /// Choose the print exposure so that a 0.18 gray patch prints neutral at the
    /// stock's `gray_reflectance`.
    fn calibrate(&mut self) -> Result<(), StockError> {
        let fail = |m: &str| StockError::Calibration(m.to_string());
        let target = self.stock.print.gray_reflectance as f32;

        // What the negative holds for a 0.18 gray, including the light halation
        // adds to a uniform field. Calibrated at 0 EV so exposure changes matter.
        let mut ev0 = self.clone();
        let g = 2f64.powf(-self.stock.exposure_ev) as f32;
        for row in &mut ev0.exposure {
            for v in row {
                *v *= g;
            }
        }
        let e_gray: [f32; 3] = std::array::from_fn(|i| {
            0.18 * (1.0 + self.stock.halation.strength[i] as f32)
                * ev0.exposure[i].iter().sum::<f32>()
        });
        let d_neg = ev0.negative_densities(e_gray);
        let raw = self.raw_print_exposure(d_neg);

        // Find print densities whose colour is (target, target, target).
        let mut x = [-(target.log10()); 3];
        let paper = &self.stock.print.emulsion.layers;
        let bounds = |j: usize| {
            (
                paper[j].curve.d_min as f32 + 1e-3,
                paper[j].curve.d_max as f32 - 1e-3,
            )
        };
        let residual = |x: [f32; 3]| -> [f32; 3] {
            let rgb = self.view_dyes(&self.print_dyes, x);
            [rgb[0] - target, rgb[1] - target, rgb[2] - target]
        };
        let mut converged = false;
        for _ in 0..60 {
            let f = residual(x);
            if f.iter().all(|v| v.abs() < 1e-6) {
                converged = true;
                break;
            }
            // Jacobian by finite differences.
            let mut jac = [[0.0f64; 3]; 3];
            for j in 0..3 {
                let mut xp = x;
                xp[j] += 1e-3;
                let fp = residual(xp);
                for i in 0..3 {
                    jac[i][j] = f64::from(fp[i] - f[i]) / 1e-3;
                }
            }
            let inv =
                color::invert(&jac).ok_or_else(|| fail("the print dyes cannot make a neutral"))?;
            let step = color::mul_vec(&inv, [f64::from(f[0]), f64::from(f[1]), f64::from(f[2])]);
            for j in 0..3 {
                let (lo, hi) = bounds(j);
                x[j] = (x[j] - step[j] as f32).clamp(lo, hi);
            }
        }
        if !converged {
            return Err(fail("no print density gives a neutral at that reflectance"));
        }

        for j in 0..3 {
            let e = paper[j]
                .curve
                .exposure_for(f64::from(x[j]))
                .ok_or_else(|| fail("the needed print density is outside the paper's range"))?;
            self.print_scale[j] = e / f64::from(raw[j]);
        }
        self.print_gain = std::array::from_fn(|j| {
            (self.print_scale[j]
                * 2f64.powf(self.stock.print.lights_ev[j] + self.stock.print.exposure_ev))
                as f32
        });
        Ok(())
    }

    /// Process one RGB value through the whole chain **without** spatial
    /// effects or grain. Useful for curves and tests.
    pub fn develop_pixel(&self, rgb: [f32; 3]) -> [f32; 3] {
        let d = self.negative_densities(self.layer_exposure(rgb));
        self.view_dyes(&self.print_dyes, self.print_densities(d))
    }

    /// Develop an image to a print.
    pub fn develop(&self, img: &LinearImage) -> LinearImage {
        self.develop_view(img, View::Print)
    }

    /// Develop an image and show either the print or the negative.
    pub fn develop_view(&self, img: &LinearImage, view: View) -> LinearImage {
        let (w, h) = (img.width(), img.height());
        let n = w * h;

        // 1. Expose.
        let exposures: Vec<[f32; 3]> = img
            .pixels()
            .par_iter()
            .map(|p| self.layer_exposure(*p))
            .collect();
        let mut planes: [Vec<f32>; 3] =
            std::array::from_fn(|i| exposures.iter().map(|e| e[i]).collect());
        drop(exposures);

        // 2. Spread the light.
        spatial::expose(&mut planes, w, h, &self.stock.scatter, &self.stock.halation);

        // 3. Develop.
        let developed: Vec<[f32; 3]> = (0..n)
            .into_par_iter()
            .map(|i| self.negative_densities([planes[0][i], planes[1][i], planes[2][i]]))
            .collect();
        for (i, plane) in planes.iter_mut().enumerate() {
            plane
                .iter_mut()
                .zip(&developed)
                .for_each(|(p, d)| *p = d[i]);
        }
        drop(developed);
        let ranges: [(f32, f32); 3] = std::array::from_fn(|i| {
            let c = &self.stock.negative.layers[i].curve;
            (c.d_min as f32, c.d_max as f32)
        });
        spatial::grain(&mut planes, w, h, ranges, &self.stock.grain);

        // 4 and 5. Print and view, or just view the negative.
        let mut out = vec![[0.0f32; 3]; n];
        out.par_iter_mut().enumerate().for_each(|(i, px)| {
            let d = [planes[0][i], planes[1][i], planes[2][i]];
            *px = match view {
                View::Print => self.view_dyes(&self.print_dyes, self.print_densities(d)),
                View::Negative => self.view_dyes(&self.neg_dyes, d),
            };
        });
        LinearImage::from_pixels(w, h, out)
    }
}

/// Every intermediate value for one pixel, for inspection and the editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trace {
    /// Exposure of the three negative layers.
    pub exposure: [f32; 3],
    /// Density of the three negative layers after development.
    pub negative_density: [f32; 3],
    /// Exposure of the three paper layers.
    pub print_exposure: [f32; 3],
    /// Density of the three paper layers.
    pub print_density: [f32; 3],
    /// The final linear RGB.
    pub rgb: [f32; 3],
}

impl Film {
    /// Follow one pixel through the chain (no spatial effects, no grain).
    pub fn trace_pixel(&self, rgb: [f32; 3]) -> Trace {
        let exposure = self.layer_exposure(rgb);
        let negative_density = self.negative_densities(exposure);
        let raw = self.raw_print_exposure(negative_density);
        let print_exposure = std::array::from_fn(|j| raw[j] * self.print_gain[j]);
        let print_density = self.print_densities(negative_density);
        Trace {
            exposure,
            negative_density,
            print_exposure,
            print_density,
            rgb: self.view_dyes(&self.print_dyes, print_density),
        }
    }
}

/// The 3x3 that maps RGB to layer exposure, for inspection and tests.
impl Film {
    /// Rows are layers (red, green, blue sensitive), columns are R, G, B.
    pub fn exposure_matrix(&self) -> Mat3 {
        std::array::from_fn(|i| std::array::from_fn(|c| f64::from(self.exposure[i][c])))
    }
}

#[cfg(test)]
mod tests {
    use super::gamut_map;

    #[test]
    fn in_gamut_colours_are_untouched() {
        assert_eq!(gamut_map([0.2, 0.5, 0.1]), [0.2, 0.5, 0.1]);
    }

    #[test]
    fn out_of_gamut_colours_become_non_negative_and_keep_luminance() {
        let c = [-0.05, 0.4, 0.2];
        let m = gamut_map(c);
        assert!(m.iter().all(|v| *v >= 0.0), "{m:?}");
        let y = |p: [f32; 3]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        assert!((y(m) - y(c)).abs() < 1e-5);
        // Hue direction is kept: the largest component stays the largest.
        assert!(m[1] > m[2] && m[2] > m[0]);
    }

    #[test]
    fn a_colour_with_no_luminance_becomes_black() {
        assert_eq!(gamut_map([-0.1, 0.0, 0.0]), [0.0; 3]);
    }
}
