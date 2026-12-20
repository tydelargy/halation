//! A synthetic test scene.
//!
//! It exists so every tool can show what the film model does without a raw
//! file. It has a step wedge, colour swatches, smooth ramps and bright lights
//! on a dark field, which is the situation that makes halation visible.

use crate::image::LinearImage;

/// Stops below and above mid-gray covered by the step wedge.
pub const WEDGE_STOPS: (i32, i32) = (-8, 5);

/// The colour swatches: saturated, then pastel. All linear scene values.
pub const SWATCHES: [[f32; 3]; 12] = [
    [0.40, 0.03, 0.03],
    [0.03, 0.30, 0.03],
    [0.03, 0.03, 0.40],
    [0.03, 0.30, 0.30],
    [0.40, 0.03, 0.40],
    [0.45, 0.35, 0.02],
    [0.45, 0.25, 0.20],
    [0.20, 0.35, 0.18],
    [0.20, 0.25, 0.45],
    [0.30, 0.38, 0.40],
    [0.38, 0.28, 0.38],
    [0.50, 0.45, 0.28],
];

/// The lights in the dark panel: `(x, y, radius)` as fractions of the width, and an RGB level.
pub const LIGHTS: [((f32, f32, f32), [f32; 3]); 5] = [
    ((0.70, 0.18, 0.012), [4.0, 4.0, 4.0]),
    ((0.82, 0.18, 0.012), [16.0, 16.0, 16.0]),
    ((0.94, 0.18, 0.012), [64.0, 64.0, 64.0]),
    ((0.76, 0.40, 0.012), [48.0, 14.0, 3.0]),
    ((0.90, 0.40, 0.012), [4.0, 14.0, 48.0]),
];

/// Fill a rectangle (in fractions of the frame) with `f(u, v)`, where `u` and `v`
/// run from 0 to 1 across the rectangle.
fn paint(
    img: &mut LinearImage,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    f: &dyn Fn(f32, f32) -> [f32; 3],
) {
    let (width, height) = (img.width(), img.height());
    let (w, h) = (width as f32, height as f32);
    let (px0, px1) = ((x0 * w) as usize, ((x1 * w) as usize).min(width));
    let (py0, py1) = ((y0 * h) as usize, ((y1 * h) as usize).min(height));
    for y in py0..py1 {
        for x in px0..px1 {
            let (u, v) = (
                (x as f32 + 0.5 - x0 * w) / ((x1 - x0) * w),
                (y as f32 + 0.5 - y0 * h) / ((y1 - y0) * h),
            );
            img.set(x, y, f(u, v));
        }
    }
}

/// Build the scene at the given size. Everything is placed in fractions of the
/// frame, so any size looks the same.
pub fn test_scene(width: usize, height: usize) -> LinearImage {
    let mut img = LinearImage::filled(width, height, [0.05; 3]);
    let w = width as f32;
    // Left panel, mid-gray surround.
    paint(&mut img, 0.0, 0.0, 0.62, 1.0, &|_, _| [0.18; 3]);
    // Step wedge.
    let n = (WEDGE_STOPS.1 - WEDGE_STOPS.0 + 1) as f32;
    paint(&mut img, 0.02, 0.05, 0.60, 0.27, &|u, _| {
        let step = (u * n).floor().min(n - 1.0) as i32 + WEDGE_STOPS.0;
        [0.18 * 2f32.powi(step); 3]
    });
    // Colour swatches in two rows of six.
    for (i, rgb) in SWATCHES.iter().enumerate() {
        let (col, row) = ((i % 6) as f32, (i / 6) as f32);
        let x0 = 0.02 + col * 0.0966;
        let y0 = 0.32 + row * 0.19;
        let rgb = *rgb;
        paint(&mut img, x0, y0, x0 + 0.085, y0 + 0.16, &|_, _| rgb);
    }
    // Smooth gray ramp, linear 0 to 2, and a hue sweep.
    paint(&mut img, 0.02, 0.72, 0.60, 0.82, &|u, _| [2.0 * u; 3]);
    paint(&mut img, 0.02, 0.86, 0.60, 0.96, &|u, _| {
        let h = u * 6.0;
        let f = |k: f32| (((h + k) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        [
            0.05 + 0.4 * f(0.0),
            0.05 + 0.4 * f(4.0),
            0.05 + 0.4 * f(2.0),
        ]
    });

    // Right panel: a dark room with lights in it.
    paint(&mut img, 0.62, 0.0, 1.0, 1.0, &|_, _| [0.004; 3]);
    for ((cx, cy, r), level) in LIGHTS {
        let (px, py, pr) = (cx * w, cy * w, r * w);
        for y in 0..height {
            for x in 0..width {
                if ((x as f32 - px).powi(2) + (y as f32 - py).powi(2)).sqrt() <= pr {
                    img.set(x, y, level);
                }
            }
        }
    }
    // A bright window.
    paint(&mut img, 0.68, 0.58, 0.96, 0.92, &|_, _| [30.0, 30.0, 28.0]);
    // A gray card inside the dark room so there is a known reference.
    paint(&mut img, 0.64, 0.95, 0.99, 0.99, &|_, _| [0.18; 3]);
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scene_has_the_requested_size_and_is_finite() {
        let img = test_scene(300, 200);
        assert_eq!((img.width(), img.height()), (300, 200));
        assert!(
            img.pixels()
                .iter()
                .flatten()
                .all(|v| v.is_finite() && *v >= 0.0)
        );
    }

    #[test]
    fn the_wedge_rises_by_one_stop_per_step() {
        let img = test_scene(600, 400);
        let n = (WEDGE_STOPS.1 - WEDGE_STOPS.0 + 1) as usize;
        let x_of =
            |i: usize| (0.02 * 600.0 + (0.58 * 600.0) * (i as f32 + 0.5) / n as f32) as usize;
        let y = (0.16 * 400.0) as usize;
        for i in 1..n {
            let ratio = img.get(x_of(i), y)[1] / img.get(x_of(i - 1), y)[1];
            assert!((ratio - 2.0).abs() < 0.01, "step {i}: {ratio}");
        }
    }

    #[test]
    fn it_contains_lights_far_above_diffuse_white() {
        let img = test_scene(600, 400);
        let peak = img.pixels().iter().flatten().cloned().fold(0.0, f32::max);
        assert!(peak >= 60.0);
    }

    #[test]
    fn the_dark_panel_is_dark_and_the_surround_is_mid_gray() {
        let img = test_scene(600, 400);
        assert!(img.get(500, 380)[0] > 0.1); // gray card strip
        assert!(img.get(400, 250)[0] < 0.01); // empty dark room
        assert!((img.get(10, 395)[0] - 0.18).abs() < 1e-6);
    }

    #[test]
    fn it_scales_to_any_size_with_the_same_layout() {
        let a = test_scene(300, 200);
        let b = test_scene(900, 600);
        // Same relative spot on each: the first colour swatch.
        let pa = a.get((0.06 * 300.0) as usize, (0.40 * 200.0) as usize);
        let pb = b.get((0.06 * 900.0) as usize, (0.40 * 600.0) as usize);
        assert_eq!(pa, pb);
    }
}
