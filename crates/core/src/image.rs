//! The pixel buffer used everywhere in Halation.

/// A three-channel `f32` image. Row-major, no padding.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearImage {
    width: usize,
    height: usize,
    data: Vec<[f32; 3]>,
}

impl LinearImage {
    /// A black image.
    pub fn new(width: usize, height: usize) -> Self {
        Self::filled(width, height, [0.0; 3])
    }

    /// An image where every pixel has the same value.
    pub fn filled(width: usize, height: usize, value: [f32; 3]) -> Self {
        Self {
            width,
            height,
            data: vec![value; width * height],
        }
    }

    /// Wrap existing pixel data. Panics if the length does not match.
    pub fn from_pixels(width: usize, height: usize, data: Vec<[f32; 3]>) -> Self {
        assert_eq!(
            data.len(),
            width * height,
            "pixel count must equal width * height"
        );
        Self {
            width,
            height,
            data,
        }
    }

    /// Build an image by calling `f(x, y)` for every pixel.
    pub fn from_fn(
        width: usize,
        height: usize,
        mut f: impl FnMut(usize, usize) -> [f32; 3],
    ) -> Self {
        let mut data = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                data.push(f(x, y));
            }
        }
        Self {
            width,
            height,
            data,
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> usize {
        self.height
    }

    /// All pixels, row-major.
    pub fn pixels(&self) -> &[[f32; 3]] {
        &self.data
    }

    /// All pixels, row-major, mutable.
    pub fn pixels_mut(&mut self) -> &mut [[f32; 3]] {
        &mut self.data
    }

    /// One pixel. Panics when out of bounds.
    pub fn get(&self, x: usize, y: usize) -> [f32; 3] {
        self.data[y * self.width + x]
    }

    /// Set one pixel. Panics when out of bounds.
    pub fn set(&mut self, x: usize, y: usize, value: [f32; 3]) {
        self.data[y * self.width + x] = value;
    }

    /// Multiply every channel by `gain`.
    pub fn scale(&mut self, gain: f32) {
        for p in &mut self.data {
            for c in p {
                *c *= gain;
            }
        }
    }

    /// Relative luminance (Rec.709 weights) of every pixel.
    pub fn luminance(&self) -> Vec<f32> {
        self.data
            .iter()
            .map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2])
            .collect()
    }

    /// The exposure gain that puts the geometric mean luminance at `key`.
    ///
    /// Pixels at or below zero are ignored. Returns 1.0 for an all-black image.
    pub fn auto_exposure_gain(&self, key: f32) -> f32 {
        let (mut sum, mut n) = (0.0f64, 0usize);
        for l in self.luminance() {
            if l > 1e-6 {
                sum += f64::from(l).ln();
                n += 1;
            }
        }
        if n == 0 {
            return 1.0;
        }
        (f64::from(key) / (sum / n as f64).exp()) as f32
    }

    /// Apply an EXIF orientation (1 to 8) so the image displays upright.
    /// Any other value returns a copy.
    pub fn oriented(&self, exif: u16) -> LinearImage {
        let (w, h) = (self.width, self.height);
        // Each case maps an output pixel (x, y) back to a source pixel.
        let (nw, nh) = if (5..=8).contains(&exif) {
            (h, w)
        } else {
            (w, h)
        };
        LinearImage::from_fn(nw, nh, |x, y| {
            let (sx, sy) = match exif {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                8 => (w - 1 - y, x),
                _ => (x, y),
            };
            self.get(sx, sy)
        })
    }

    /// Box-filter downscale so the long edge is at most `max_edge`. Returns a
    /// copy when the image is already small enough.
    pub fn downscaled(&self, max_edge: usize) -> LinearImage {
        let long = self.width.max(self.height);
        if long <= max_edge || max_edge == 0 {
            return self.clone();
        }
        let factor = long.div_ceil(max_edge);
        let (nw, nh) = (self.width / factor, self.height / factor);
        let (nw, nh) = (nw.max(1), nh.max(1));
        LinearImage::from_fn(nw, nh, |x, y| {
            let mut acc = [0.0f32; 3];
            let mut n = 0.0;
            for dy in 0..factor {
                for dx in 0..factor {
                    let (sx, sy) = (x * factor + dx, y * factor + dy);
                    if sx < self.width && sy < self.height {
                        let p = self.get(sx, sy);
                        for c in 0..3 {
                            acc[c] += p[c];
                        }
                        n += 1.0;
                    }
                }
            }
            [acc[0] / n, acc[1] / n, acc[2] / n]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn from_fn_is_row_major() {
        let img = LinearImage::from_fn(3, 2, |x, y| [x as f32, y as f32, 0.0]);
        assert_eq!(img.get(2, 1), [2.0, 1.0, 0.0]);
        assert_eq!(img.pixels()[3], [0.0, 1.0, 0.0]);
    }

    #[test]
    #[should_panic(expected = "pixel count")]
    fn from_pixels_rejects_wrong_length() {
        let _ = LinearImage::from_pixels(2, 2, vec![[0.0; 3]; 3]);
    }

    #[test]
    fn scale_multiplies_every_channel() {
        let mut img = LinearImage::filled(2, 2, [1.0, 2.0, 3.0]);
        img.scale(2.0);
        assert_eq!(img.get(1, 1), [2.0, 4.0, 6.0]);
    }

    #[test]
    fn auto_exposure_moves_the_geometric_mean_to_the_key() {
        let mut img = LinearImage::filled(4, 4, [0.5, 0.5, 0.5]);
        let gain = img.auto_exposure_gain(0.18);
        assert_relative_eq!(gain, 0.36, epsilon = 1e-4);
        img.scale(gain);
        assert_relative_eq!(img.luminance()[0], 0.18, epsilon = 1e-4);
    }

    #[test]
    fn auto_exposure_of_black_is_neutral() {
        assert_eq!(LinearImage::new(2, 2).auto_exposure_gain(0.18), 1.0);
    }

    #[test]
    fn orientation_rotates_and_flips() {
        // 3 wide, 2 tall. Values encode the source position.
        let img = LinearImage::from_fn(3, 2, |x, y| [x as f32, y as f32, 0.0]);
        assert_eq!(img.oriented(1), img);
        assert_eq!(img.oriented(2).get(0, 0), [2.0, 0.0, 0.0]);
        assert_eq!(img.oriented(3).get(0, 0), [2.0, 1.0, 0.0]);
        assert_eq!(img.oriented(4).get(0, 0), [0.0, 1.0, 0.0]);
        // 6: rotate 90 clockwise. Output is 2 wide, 3 tall; its top-left is the
        // source bottom-left.
        let r = img.oriented(6);
        assert_eq!((r.width(), r.height()), (2, 3));
        assert_eq!(r.get(0, 0), [0.0, 1.0, 0.0]);
        assert_eq!(r.get(1, 0), [0.0, 0.0, 0.0]);
        // 8: rotate 90 counter-clockwise. Top-left is the source top-right.
        assert_eq!(img.oriented(8).get(0, 0), [2.0, 0.0, 0.0]);
        // Rotating four times by 6 returns the original.
        let back = img.oriented(6).oriented(6).oriented(6).oriented(6);
        assert_eq!(back, img);
        assert_eq!(img.oriented(99), img);
    }

    #[test]
    fn downscale_averages_and_respects_the_edge_limit() {
        let img = LinearImage::filled(100, 60, [0.25, 0.5, 1.0]);
        let small = img.downscaled(50);
        assert!(small.width().max(small.height()) <= 50);
        assert_relative_eq!(small.get(0, 0)[2], 1.0, epsilon = 1e-6);
        assert_eq!(img.downscaled(1000), img);
    }
}
