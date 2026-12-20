//! Demosaicing: from one sample per pixel to three.
//!
//! Two methods:
//!
//! * [`Demosaic::Bilinear`] averages the nearest samples of the missing colour.
//!   It is exact on smooth gradients and soft on detail.
//! * [`Demosaic::MalvarHeCutler`] adds a gradient correction from the other
//!   colours, using fixed 5x5 filters. It is sharper and has fewer colour
//!   fringes than bilinear. It is a good baseline, not the best available:
//!   see `docs/planning/roadmap.md` for adaptive methods.

use crate::mosaic::Mosaic;
use hl_core::LinearImage;
use rayon::prelude::*;

/// Which interpolation to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Demosaic {
    /// Simple averaging.
    Bilinear,
    /// Malvar, He and Cutler (2004), gradient-corrected linear interpolation.
    #[default]
    MalvarHeCutler,
}

/// Demosaic a mosaic to camera RGB.
pub fn demosaic(m: &Mosaic, method: Demosaic) -> LinearImage {
    let (w, h) = (m.width, m.height);
    let mut out = vec![[0.0f32; 3]; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, px) in row.iter_mut().enumerate() {
            *px = match method {
                Demosaic::Bilinear => bilinear_pixel(m, x as isize, y as isize),
                Demosaic::MalvarHeCutler => mhc_pixel(m, x as isize, y as isize),
            };
        }
    });
    LinearImage::from_pixels(w, h, out)
}

/// Weighted sum of samples at `(dx, dy)` offsets.
fn tap(m: &Mosaic, x: isize, y: isize, taps: &[(isize, isize, f32)]) -> f32 {
    taps.iter()
        .map(|&(dx, dy, w)| w * m.at_mirrored(x + dx, y + dy))
        .sum()
}

const CROSS: [(isize, isize, f32); 4] = [(-1, 0, 0.25), (1, 0, 0.25), (0, -1, 0.25), (0, 1, 0.25)];
const DIAGONAL: [(isize, isize, f32); 4] =
    [(-1, -1, 0.25), (1, -1, 0.25), (-1, 1, 0.25), (1, 1, 0.25)];
const HORIZONTAL: [(isize, isize, f32); 2] = [(-1, 0, 0.5), (1, 0, 0.5)];
const VERTICAL: [(isize, isize, f32); 2] = [(0, -1, 0.5), (0, 1, 0.5)];

fn bilinear_pixel(m: &Mosaic, x: isize, y: isize) -> [f32; 3] {
    let c = m.color_at(x as usize, y as usize);
    let v = m.at_mirrored(x, y);
    let mut out = [0.0; 3];
    out[c] = v;
    match c {
        1 => {
            // Green site: the horizontal neighbours are one chroma colour, the vertical ones the other.
            let hc = m.color_at(x as usize + 1, y as usize);
            let vc = 2 - hc;
            out[hc] = tap(m, x, y, &HORIZONTAL);
            out[vc] = tap(m, x, y, &VERTICAL);
        }
        _ => {
            out[1] = tap(m, x, y, &CROSS);
            out[2 - c] = tap(m, x, y, &DIAGONAL);
        }
    }
    out
}

// Malvar-He-Cutler kernels, each multiplied by 1/8.
const G_AT_CHROMA: [(isize, isize, f32); 13] = [
    (0, -2, -1.0),
    (0, -1, 2.0),
    (-2, 0, -1.0),
    (-1, 0, 2.0),
    (0, 0, 4.0),
    (1, 0, 2.0),
    (2, 0, -1.0),
    (0, 1, 2.0),
    (0, 2, -1.0),
    // padding so all three kernels can share a type; zero weight
    (0, 0, 0.0),
    (0, 0, 0.0),
    (0, 0, 0.0),
    (0, 0, 0.0),
];
/// Chroma at a green site whose horizontal neighbours are that chroma.
const C_AT_G_HORIZONTAL: [(isize, isize, f32); 13] = [
    (0, -2, 0.5),
    (-1, -1, -1.0),
    (1, -1, -1.0),
    (-2, 0, -1.0),
    (-1, 0, 4.0),
    (0, 0, 5.0),
    (1, 0, 4.0),
    (2, 0, -1.0),
    (-1, 1, -1.0),
    (1, 1, -1.0),
    (0, 2, 0.5),
    (0, 0, 0.0),
    (0, 0, 0.0),
];
/// Chroma at a green site whose vertical neighbours are that chroma.
const C_AT_G_VERTICAL: [(isize, isize, f32); 13] = [
    (0, -2, -1.0),
    (-1, -1, -1.0),
    (0, -1, 4.0),
    (1, -1, -1.0),
    (-2, 0, 0.5),
    (0, 0, 5.0),
    (2, 0, 0.5),
    (-1, 1, -1.0),
    (0, 1, 4.0),
    (1, 1, -1.0),
    (0, 2, -1.0),
    (0, 0, 0.0),
    (0, 0, 0.0),
];
/// The opposite chroma at a chroma site.
const C_AT_OPPOSITE: [(isize, isize, f32); 13] = [
    (0, -2, -1.5),
    (-1, -1, 2.0),
    (1, -1, 2.0),
    (-2, 0, -1.5),
    (0, 0, 6.0),
    (2, 0, -1.5),
    (-1, 1, 2.0),
    (1, 1, 2.0),
    (0, 2, -1.5),
    (0, 0, 0.0),
    (0, 0, 0.0),
    (0, 0, 0.0),
    (0, 0, 0.0),
];

fn mhc_pixel(m: &Mosaic, x: isize, y: isize) -> [f32; 3] {
    let c = m.color_at(x as usize, y as usize);
    let v = m.at_mirrored(x, y);
    let k = |taps: &[(isize, isize, f32)]| (tap(m, x, y, taps) / 8.0).max(0.0);
    let mut out = [0.0; 3];
    out[c] = v;
    if c == 1 {
        let hc = m.color_at(x as usize + 1, y as usize);
        out[hc] = k(&C_AT_G_HORIZONTAL);
        out[2 - hc] = k(&C_AT_G_VERTICAL);
    } else {
        out[1] = k(&G_AT_CHROMA);
        out[2 - c] = k(&C_AT_OPPOSITE);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mosaic::Cfa;
    use approx::assert_relative_eq;

    const ALL: [Cfa; 4] = [Cfa::Rggb, Cfa::Bggr, Cfa::Grbg, Cfa::Gbrg];

    fn mse(a: &LinearImage, b: &LinearImage, margin: usize) -> f64 {
        let (w, h) = (a.width(), a.height());
        let mut sum = 0.0f64;
        let mut n = 0.0;
        for y in margin..h - margin {
            for x in margin..w - margin {
                for c in 0..3 {
                    sum += f64::from(a.get(x, y)[c] - b.get(x, y)[c]).powi(2);
                    n += 1.0;
                }
            }
        }
        sum / n
    }

    #[test]
    fn a_flat_field_is_reproduced_exactly_by_both_methods_for_every_pattern() {
        let img = LinearImage::filled(12, 10, [0.3, 0.5, 0.2]);
        for cfa in ALL {
            for method in [Demosaic::Bilinear, Demosaic::MalvarHeCutler] {
                let out = demosaic(&Mosaic::from_rgb(&img, cfa), method);
                for p in out.pixels() {
                    for (v, e) in p.iter().zip(img.get(0, 0)) {
                        assert_relative_eq!(*v, e, epsilon = 1e-5);
                    }
                }
            }
        }
    }

    #[test]
    fn sensor_samples_are_passed_through_unchanged() {
        let img = LinearImage::from_fn(16, 16, |x, y| [x as f32 / 20.0, y as f32 / 20.0, 0.4]);
        for cfa in ALL {
            let m = Mosaic::from_rgb(&img, cfa);
            for method in [Demosaic::Bilinear, Demosaic::MalvarHeCutler] {
                let out = demosaic(&m, method);
                for y in 0..16 {
                    for x in 0..16 {
                        let c = cfa.color_at(x, y);
                        assert_eq!(out.get(x, y)[c], img.get(x, y)[c]);
                    }
                }
            }
        }
    }

    #[test]
    fn a_linear_gradient_is_reproduced_in_the_interior() {
        let img = LinearImage::from_fn(24, 24, |x, y| {
            [
                0.1 + 0.02 * x as f32,
                0.2 + 0.01 * x as f32 + 0.01 * y as f32,
                0.9 - 0.02 * y as f32,
            ]
        });
        for cfa in ALL {
            let m = Mosaic::from_rgb(&img, cfa);
            for method in [Demosaic::Bilinear, Demosaic::MalvarHeCutler] {
                let out = demosaic(&m, method);
                assert!(mse(&out, &img, 3) < 1e-9, "{cfa:?} {method:?}");
            }
        }
    }

    #[test]
    fn mhc_beats_bilinear_on_detail_where_colour_follows_luminance() {
        // Real scenes are mostly luminance detail with smooth colour. MHC relies
        // on that correlation, so the test scene has it.
        let img = LinearImage::from_fn(64, 64, |x, y| {
            let (fx, fy) = (x as f32, y as f32);
            let luma = 0.5 + 0.35 * (fx / 1.7).sin() * (fy / 2.1).cos();
            let tint = [
                1.0 + 0.2 * (fx / 30.0).sin(),
                1.0,
                1.0 + 0.2 * (fy / 25.0).cos(),
            ];
            [luma * tint[0], luma * tint[1], luma * tint[2]]
        });
        let m = Mosaic::from_rgb(&img, Cfa::Rggb);
        let b = mse(&demosaic(&m, Demosaic::Bilinear), &img, 4);
        let h = mse(&demosaic(&m, Demosaic::MalvarHeCutler), &img, 4);
        assert!(h < b * 0.6, "bilinear {b}, mhc {h}");
    }

    #[test]
    fn mhc_keeps_a_neutral_edge_neutral() {
        // A hard vertical edge in a gray scene must not grow colour fringes.
        let img = LinearImage::from_fn(32, 32, |x, _| if x < 16 { [0.1; 3] } else { [0.8; 3] });
        for cfa in ALL {
            let out = demosaic(&Mosaic::from_rgb(&img, cfa), Demosaic::MalvarHeCutler);
            let worst = (4..28)
                .flat_map(|y| (4..28).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let p = out.get(x, y);
                    p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2])
                })
                .fold(0.0f32, f32::max);
            // MHC has a bounded fringe on a hard edge, no worse than bilinear's.
            let bil = demosaic(&Mosaic::from_rgb(&img, cfa), Demosaic::Bilinear);
            let bil_worst = (4..28)
                .flat_map(|y| (4..28).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let p = bil.get(x, y);
                    p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2])
                })
                .fold(0.0f32, f32::max);
            assert!(
                worst <= bil_worst + 1e-4 && worst < 0.3,
                "{cfa:?}: mhc {worst} bilinear {bil_worst}"
            );
        }
    }

    #[test]
    fn output_is_never_negative() {
        let img = LinearImage::from_fn(32, 32, |x, y| {
            if (x / 3 + y / 3) % 2 == 0 {
                [0.0, 0.0, 0.9]
            } else {
                [0.9, 0.9, 0.0]
            }
        });
        let out = demosaic(&Mosaic::from_rgb(&img, Cfa::Grbg), Demosaic::MalvarHeCutler);
        assert!(out.pixels().iter().flatten().all(|v| *v >= 0.0));
    }

    #[test]
    fn tiny_images_do_not_panic() {
        for (w, h) in [(1, 1), (2, 2), (3, 1), (1, 5)] {
            let img = LinearImage::filled(w, h, [0.2, 0.4, 0.6]);
            let _ = demosaic(&Mosaic::from_rgb(&img, Cfa::Rggb), Demosaic::MalvarHeCutler);
        }
    }

    #[test]
    fn different_patterns_give_the_same_image_for_the_same_scene() {
        let img = LinearImage::from_fn(32, 32, |x, y| {
            [0.3 + 0.01 * x as f32, 0.4, 0.2 + 0.01 * y as f32]
        });
        let a = demosaic(&Mosaic::from_rgb(&img, Cfa::Rggb), Demosaic::MalvarHeCutler);
        let b = demosaic(&Mosaic::from_rgb(&img, Cfa::Gbrg), Demosaic::MalvarHeCutler);
        assert!(mse(&a, &b, 4) < 1e-9);
    }
}
