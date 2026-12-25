//! Separable Gaussian blur on `f32` planes.

use rayon::prelude::*;

/// The normalised 1-D kernel that [`gaussian_blur`] applies along each axis.
fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil() as usize;
    let mut kernel: Vec<f32> = (0..=2 * radius)
        .map(|i| {
            let d = i as f32 - radius as f32;
            (-0.5 * (d / sigma).powi(2)).exp()
        })
        .collect();
    let sum: f32 = kernel.iter().sum();
    for k in &mut kernel {
        *k /= sum;
    }
    kernel
}

/// How much to multiply white noise by after [`gaussian_blur`] so that it keeps
/// its RMS, away from the edges. `1.0` when the blur leaves the plane untouched.
///
/// This is measured from the sampled kernel. The continuous formula,
/// `2 * sigma * sqrt(pi)`, is up to 20% too high for a `sigma` near 0.4.
pub fn noise_restore_gain(sigma: f32) -> f32 {
    if sigma < 0.3 {
        return 1.0;
    }
    // Both passes cut the variance by the sum of squares, so the RMS of the
    // 2-D result is cut by that sum once.
    1.0 / gaussian_kernel(sigma).iter().map(|k| k * k).sum::<f32>()
}

/// Blur one plane in place with a Gaussian of standard deviation `sigma` pixels.
///
/// Edges are handled by clamping. A `sigma` below 0.3 leaves the plane
/// untouched. The kernel is normalised, so the plane's sum is preserved except
/// for what the edges clamp in.
pub fn gaussian_blur(plane: &mut [f32], width: usize, height: usize, sigma: f32) {
    assert_eq!(plane.len(), width * height);
    if sigma < 0.3 || width == 0 || height == 0 {
        return;
    }
    let kernel = gaussian_kernel(sigma);
    let radius = kernel.len() / 2;

    let mut tmp = vec![0.0f32; plane.len()];
    // Horizontal pass.
    tmp.par_chunks_mut(width)
        .zip(plane.par_chunks(width))
        .for_each(|(out, row)| {
            for (x, o) in out.iter_mut().enumerate() {
                let mut acc = 0.0;
                for (i, k) in kernel.iter().enumerate() {
                    let sx = (x + i).saturating_sub(radius).min(width - 1);
                    acc += k * row[sx];
                }
                *o = acc;
            }
        });
    // Vertical pass.
    plane
        .par_chunks_mut(width)
        .enumerate()
        .for_each(|(y, out)| {
            for (x, o) in out.iter_mut().enumerate() {
                let mut acc = 0.0;
                for (i, k) in kernel.iter().enumerate() {
                    let sy = (y + i).saturating_sub(radius).min(height - 1);
                    acc += k * tmp[sy * width + x];
                }
                *o = acc;
            }
        });
}

/// Blur with a large `sigma` cheaply.
///
/// Up to about 6 pixels this is [`gaussian_blur`]. Beyond that the plane is box
/// downsampled so the working sigma is about 3 pixels, blurred, and upsampled
/// bilinearly. That is accurate for smooth glows such as halation and costs
/// almost nothing at any radius.
pub fn blur_large(plane: &mut [f32], width: usize, height: usize, sigma: f32) {
    if sigma <= 6.0 || width < 4 || height < 4 {
        gaussian_blur(plane, width, height, sigma);
        return;
    }
    let f = (sigma / 3.0).floor().max(2.0) as usize;
    let (sw, sh) = (width.div_ceil(f), height.div_ceil(f));
    let mut sums = vec![0.0f32; sw * sh];
    let mut counts = vec![0.0f32; sw * sh];
    for y in 0..height {
        for x in 0..width {
            let i = (y / f) * sw + x / f;
            sums[i] += plane[y * width + x];
            counts[i] += 1.0;
        }
    }
    for (s, c) in sums.iter_mut().zip(&counts) {
        *s /= c;
    }
    gaussian_blur(&mut sums, sw, sh, sigma / f as f32);
    // Bilinear upsample. Small-grid sample (i, j) sits at full-grid
    // ((i + 0.5) * f - 0.5, (j + 0.5) * f - 0.5).
    for y in 0..height {
        let fy = ((y as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
        let (y0, ty) = (fy.floor() as usize, fy.fract());
        let y1 = (y0 + 1).min(sh - 1);
        for x in 0..width {
            let fx = ((x as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
            let (x0, tx) = (fx.floor() as usize, fx.fract());
            let x1 = (x0 + 1).min(sw - 1);
            let top = sums[y0 * sw + x0] * (1.0 - tx) + sums[y0 * sw + x1] * tx;
            let bot = sums[y1 * sw + x0] * (1.0 - tx) + sums[y1 * sw + x1] * tx;
            plane[y * width + x] = top * (1.0 - ty) + bot * ty;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn blur_large_matches_the_exact_blur_on_a_smooth_scene() {
        let (w, h) = (160, 120);
        let mut a: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                1.0 + (x / 25.0).sin() * (y / 30.0).cos()
            })
            .collect();
        let mut b = a.clone();
        gaussian_blur(&mut a, w, h, 12.0);
        blur_large(&mut b, w, h, 12.0);
        let (mut worst, mut at) = (0.0f32, 0);
        // The border differs slightly because the coarse grid replicates edges
        // differently; compare the interior.
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            let (px, py) = (i % w, i / w);
            if px < 24 || px >= w - 24 || py < 24 || py >= h - 24 {
                continue;
            }
            if (x - y).abs() > worst {
                (worst, at) = ((x - y).abs(), i);
            }
        }
        assert!(
            worst < 0.03,
            "worst difference {worst} at ({}, {})",
            at % w,
            at / w
        );
    }

    #[test]
    fn blur_large_keeps_a_constant_plane_constant() {
        let mut p = vec![2.0; 90 * 70];
        blur_large(&mut p, 90, 70, 20.0);
        assert!(p.iter().all(|v| (v - 2.0).abs() < 1e-4));
    }

    #[test]
    fn blur_large_roughly_preserves_energy_of_a_point() {
        let (w, h) = (200, 200);
        let mut p = vec![0.0; w * h];
        p[100 * w + 100] = 1000.0;
        blur_large(&mut p, w, h, 15.0);
        let total: f32 = p.iter().sum();
        assert_relative_eq!(total, 1000.0, max_relative = 0.02);
    }

    #[test]
    fn constant_plane_is_unchanged() {
        let mut p = vec![0.7; 20 * 15];
        gaussian_blur(&mut p, 20, 15, 2.0);
        for v in p {
            assert_relative_eq!(v, 0.7, epsilon = 1e-5);
        }
    }

    #[test]
    fn impulse_spreads_symmetrically_and_keeps_its_energy() {
        let (w, h) = (41, 41);
        let mut p = vec![0.0; w * h];
        p[20 * w + 20] = 1.0;
        gaussian_blur(&mut p, w, h, 3.0);
        assert_relative_eq!(p.iter().sum::<f32>(), 1.0, epsilon = 1e-4);
        assert_relative_eq!(p[20 * w + 17], p[20 * w + 23], epsilon = 1e-6);
        assert_relative_eq!(p[17 * w + 20], p[23 * w + 20], epsilon = 1e-6);
        assert!(p[20 * w + 20] < 0.1 && p[20 * w + 20] > p[20 * w + 22]);
    }

    #[test]
    fn tiny_sigma_is_a_no_op() {
        let mut p = vec![0.0, 1.0, 0.0, 0.0];
        gaussian_blur(&mut p, 2, 2, 0.1);
        assert_eq!(p, vec![0.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn variance_matches_sigma() {
        let (w, h) = (101, 1);
        let mut p = vec![0.0; w];
        p[50] = 1.0;
        gaussian_blur(&mut p, w, h, 4.0);
        let var: f32 = p
            .iter()
            .enumerate()
            .map(|(i, v)| v * (i as f32 - 50.0).powi(2))
            .sum();
        assert_relative_eq!(var, 16.0, epsilon = 0.3);
    }
}
