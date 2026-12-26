//! Effects that mix neighbouring pixels: scatter, halation and grain.
//!
//! All radii in a stock are fractions of the image's long edge. That keeps a
//! preview and a full-resolution render looking the same.

use crate::stock::{Grain, Halation, Scatter};
use hl_core::filter::{blur_large, gaussian_blur, noise_restore_gain};

fn sigma_px(fraction: f64, width: usize, height: usize) -> f32 {
    (fraction * width.max(height) as f64) as f32
}

/// Apply scatter, then halation, to the three layer exposure planes.
///
/// Scatter mixes a fraction of each plane with a blurred copy, so the total
/// light is unchanged. Halation *adds* light: the light that came back off the
/// base, spread over a wide area, in proportion to each layer's `strength`.
pub fn expose(
    planes: &mut [Vec<f32>; 3],
    width: usize,
    height: usize,
    scatter: &Scatter,
    halation: &Halation,
) {
    for (layer, plane) in planes.iter_mut().enumerate() {
        if scatter.amount > 0.0 {
            let mut blurred = plane.clone();
            gaussian_blur(
                &mut blurred,
                width,
                height,
                sigma_px(scatter.radius, width, height),
            );
            let a = scatter.amount as f32;
            for (p, b) in plane.iter_mut().zip(&blurred) {
                *p = (1.0 - a) * *p + a * b;
            }
        }
        let strength = halation.strength[layer] as f32;
        if strength > 0.0 {
            let tail_w = halation.tail_weight as f32;
            let mut core = plane.clone();
            blur_large(
                &mut core,
                width,
                height,
                sigma_px(halation.radius, width, height),
            );
            let mut tail = plane.clone();
            blur_large(
                &mut tail,
                width,
                height,
                sigma_px(halation.tail_radius, width, height),
            );
            for ((p, c), t) in plane.iter_mut().zip(&core).zip(&tail) {
                *p += strength * ((1.0 - tail_w) * c + tail_w * t);
            }
        }
    }
}

/// splitmix64: a good, fast integer hash.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Approximately standard-normal noise for a pixel, from four 16-bit uniforms.
fn noise(seed: u64, layer: u64, index: u64) -> f32 {
    let h = mix(seed ^ mix(layer.wrapping_mul(0x1234_5678_9ABC) ^ mix(index)));
    let sum: f32 = (0..4)
        .map(|k| ((h >> (16 * k)) & 0xFFFF) as f32 / 65536.0)
        .sum();
    // Irwin-Hall n=4 has mean 2 and variance 1/3.
    (sum - 2.0) * 3f32.sqrt()
}

/// Add grain to the three density planes.
///
/// Noise is strongest at mid density and fades toward `d_min` and `d_max`,
/// because a layer with no silver or fully saturated silver has no
/// grain to show. It is seeded per pixel, so it does not depend on thread
/// scheduling.
pub fn grain(
    planes: &mut [Vec<f32>; 3],
    width: usize,
    height: usize,
    ranges: [(f32, f32); 3],
    grain: &Grain,
) {
    if grain.amount <= 0.0 {
        return;
    }
    let sigma = sigma_px(grain.size, width, height);
    // Blurring white noise lowers its RMS, so scale it back up.
    let restore = noise_restore_gain(sigma);
    for (layer, plane) in planes.iter_mut().enumerate() {
        let mut n: Vec<f32> = (0..plane.len())
            .map(|i| noise(grain.seed, layer as u64, i as u64))
            .collect();
        gaussian_blur(&mut n, width, height, sigma);
        let (d_min, d_max) = ranges[layer];
        for (d, n) in plane.iter_mut().zip(&n) {
            let t = ((*d - d_min) / (d_max - d_min)).clamp(0.0, 1.0);
            let shape = (4.0 * t * (1.0 - t)).sqrt();
            *d += grain.amount as f32 * shape * n * restore;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    fn planes(w: usize, h: usize, v: f32) -> [Vec<f32>; 3] {
        [vec![v; w * h], vec![v; w * h], vec![v; w * h]]
    }

    #[test]
    fn scatter_keeps_total_light() {
        let (w, h) = (64, 64);
        let mut p = planes(w, h, 0.0);
        p[0][32 * w + 32] = 100.0;
        let before: f32 = p[0].iter().sum();
        expose(
            &mut p,
            w,
            h,
            &Scatter {
                amount: 0.5,
                radius: 0.03,
            },
            &Halation::default(),
        );
        assert_relative_eq!(p[0].iter().sum::<f32>(), before, max_relative = 1e-3);
        assert!(p[0][32 * w + 32] < 100.0 && p[0][32 * w + 35] > 0.0);
    }

    #[test]
    fn halation_adds_light_only_to_layers_with_strength() {
        let (w, h) = (64, 64);
        let mut p = planes(w, h, 0.0);
        for plane in &mut p {
            plane[32 * w + 32] = 100.0;
        }
        let hal = Halation {
            strength: [0.2, 0.0, 0.0],
            radius: 0.05,
            tail_radius: 0.1,
            tail_weight: 0.3,
        };
        expose(&mut p, w, h, &Scatter::default(), &hal);
        // Total added light is strength * source for the red plane only.
        assert_relative_eq!(p[0].iter().sum::<f32>(), 120.0, max_relative = 0.02);
        assert_relative_eq!(p[1].iter().sum::<f32>(), 100.0, max_relative = 1e-5);
        assert!(p[0][32 * w + 40] > 0.0);
        assert_eq!(p[2][32 * w + 40], 0.0);
    }

    #[test]
    fn halation_is_a_wider_glow_with_a_longer_tail() {
        let (w, h) = (200, 1);
        let mut p = planes(w, h, 0.0);
        p[0][100] = 1000.0;
        let hal = Halation {
            strength: [1.0, 0.0, 0.0],
            radius: 0.02,
            tail_radius: 0.1,
            tail_weight: 0.5,
        };
        expose(&mut p, w, h, &Scatter::default(), &hal);
        // 1-D falloff decreases away from the source.
        assert!(p[0][105] > p[0][120] && p[0][120] > p[0][150]);
        assert!(p[0][150] > 0.0);
    }

    #[test]
    fn zero_strength_and_zero_scatter_do_nothing() {
        let (w, h) = (16, 16);
        let mut p = planes(w, h, 0.5);
        p[1][5] = 9.0;
        let before = p.clone();
        expose(&mut p, w, h, &Scatter::default(), &Halation::default());
        assert_eq!(p, before);
    }

    #[test]
    fn noise_is_roughly_standard_normal_and_repeatable() {
        let v: Vec<f32> = (0..50_000).map(|i| noise(7, 1, i)).collect();
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32;
        assert!(mean.abs() < 0.03, "mean {mean}");
        assert_relative_eq!(var, 1.0, epsilon = 0.05);
        assert_eq!(noise(7, 1, 123), noise(7, 1, 123));
        assert_ne!(noise(7, 1, 123), noise(8, 1, 123));
        assert_ne!(noise(7, 1, 123), noise(7, 2, 123));
    }

    #[test]
    fn grain_has_the_requested_rms_at_mid_density() {
        let (w, h) = (128, 128);
        let mut p = planes(w, h, 1.0);
        let g = Grain {
            amount: 0.03,
            size: 0.0,
            seed: 3,
        };
        grain(&mut p, w, h, [(0.0, 2.0); 3], &g);
        let mean = p[0].iter().sum::<f32>() / p[0].len() as f32;
        let rms = (p[0].iter().map(|d| (d - mean).powi(2)).sum::<f32>() / p[0].len() as f32).sqrt();
        assert_relative_eq!(rms, 0.03, epsilon = 0.003);
        assert_relative_eq!(mean, 1.0, epsilon = 0.003);
    }

    #[test]
    fn grain_fades_at_the_ends_of_the_curve() {
        let (w, h) = (64, 64);
        let mut lo = planes(w, h, 0.0);
        grain(
            &mut lo,
            w,
            h,
            [(0.0, 2.0); 3],
            &Grain {
                amount: 0.05,
                size: 0.0,
                seed: 1,
            },
        );
        assert!(lo[0].iter().all(|d| *d == 0.0));
    }

    #[test]
    fn grain_is_deterministic_and_off_when_amount_is_zero() {
        let (w, h) = (32, 32);
        let mut a = planes(w, h, 1.0);
        let mut b = planes(w, h, 1.0);
        let g = Grain {
            amount: 0.02,
            size: 0.001,
            seed: 9,
        };
        grain(&mut a, w, h, [(0.0, 2.0); 3], &g);
        grain(&mut b, w, h, [(0.0, 2.0); 3], &g);
        assert_eq!(a, b);
        let mut c = planes(w, h, 1.0);
        grain(&mut c, w, h, [(0.0, 2.0); 3], &Grain { amount: 0.0, ..g });
        assert_eq!(c, planes(w, h, 1.0));
    }

    #[test]
    fn blurred_grain_keeps_its_rms() {
        let (w, h) = (160, 160);
        let mut p = planes(w, h, 1.0);
        grain(
            &mut p,
            w,
            h,
            [(0.0, 2.0); 3],
            &Grain {
                amount: 0.03,
                size: 0.01,
                seed: 3,
            },
        );
        let mean = p[1].iter().sum::<f32>() / p[1].len() as f32;
        let rms = (p[1].iter().map(|d| (d - mean).powi(2)).sum::<f32>() / p[1].len() as f32).sqrt();
        assert_relative_eq!(rms, 0.03, epsilon = 0.008);
    }

    #[test]
    fn grain_rms_does_not_depend_on_resolution() {
        let (w, h) = (128, 128);
        // Blur widths in pixels, as small previews of the presets produce them.
        for sigma in [0.25, 0.31, 0.4, 0.5, 0.6, 0.84, 1.6] {
            let mut p = planes(w, h, 1.0);
            let g = Grain {
                amount: 0.03,
                size: sigma / w as f64,
                seed: 3,
            };
            grain(&mut p, w, h, [(0.0, 2.0); 3], &g);
            let mean = p[0].iter().sum::<f32>() / p[0].len() as f32;
            let var = p[0].iter().map(|d| (d - mean).powi(2)).sum::<f32>() / p[0].len() as f32;
            assert_relative_eq!(var.sqrt(), 0.03, epsilon = 0.002);
        }
    }
}
