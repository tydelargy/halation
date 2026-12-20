//! The colour filter array and the sensor data laid out on it.

use hl_core::LinearImage;

/// The four Bayer arrangements, named by the top-left 2x2 block read row by row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cfa {
    /// R G / G B
    Rggb,
    /// B G / G R
    Bggr,
    /// G R / B G
    Grbg,
    /// G B / R G
    Gbrg,
}

impl Cfa {
    /// The colour sampled at `(x, y)`: 0 red, 1 green, 2 blue.
    pub fn color_at(self, x: usize, y: usize) -> usize {
        let (cx, cy) = (x & 1, y & 1);
        match self {
            Cfa::Rggb => [[0, 1], [1, 2]][cy][cx],
            Cfa::Bggr => [[2, 1], [1, 0]][cy][cx],
            Cfa::Grbg => [[1, 0], [2, 1]][cy][cx],
            Cfa::Gbrg => [[1, 2], [0, 1]][cy][cx],
        }
    }

    /// Identify the pattern from the colours of the top-left 2x2 block, or
    /// `None` if it is not a Bayer arrangement.
    pub fn from_block(block: [[usize; 2]; 2]) -> Option<Cfa> {
        [Cfa::Rggb, Cfa::Bggr, Cfa::Grbg, Cfa::Gbrg]
            .into_iter()
            .find(|c| (0..2).all(|y| (0..2).all(|x| c.color_at(x, y) == block[y][x])))
    }
}

/// Sensor values at one site per pixel, normalised so black is 0 and the
/// sensor's saturation is 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Mosaic {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// The colour filter pattern.
    pub cfa: Cfa,
    /// Row-major samples, `width * height` of them.
    pub data: Vec<f32>,
}

impl Mosaic {
    /// A mosaic. Panics if `data` has the wrong length.
    pub fn new(width: usize, height: usize, cfa: Cfa, data: Vec<f32>) -> Self {
        assert_eq!(data.len(), width * height, "mosaic size mismatch");
        Self {
            width,
            height,
            cfa,
            data,
        }
    }

    /// Sample an RGB image through a colour filter array. This is what a sensor
    /// does, and it is how the tests make known raw data.
    pub fn from_rgb(img: &LinearImage, cfa: Cfa) -> Self {
        let (w, h) = (img.width(), img.height());
        let mut data = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                data.push(img.get(x, y)[cfa.color_at(x, y)]);
            }
        }
        Self {
            width: w,
            height: h,
            cfa,
            data,
        }
    }

    /// The colour sampled at `(x, y)`.
    pub fn color_at(&self, x: usize, y: usize) -> usize {
        self.cfa.color_at(x, y)
    }

    /// Sample with coordinates mirrored at the frame edge.
    ///
    /// Mirroring `-1` to `1` (not clamping `-1` to `0`) keeps the colour filter
    /// phase: a mirrored coordinate always has the same parity as the one it
    /// replaces, so it lands on a site of the same colour.
    pub fn at_mirrored(&self, x: isize, y: isize) -> f32 {
        let mirror = |i: isize, n: usize| -> usize {
            if n == 1 {
                return 0;
            }
            let period = 2 * (n as isize - 1);
            let m = i.rem_euclid(period);
            (if m >= n as isize { period - m } else { m }) as usize
        };
        self.data[mirror(y, self.height) * self.width + mirror(x, self.width)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_has_one_red_one_blue_two_greens_per_block() {
        for cfa in [Cfa::Rggb, Cfa::Bggr, Cfa::Grbg, Cfa::Gbrg] {
            let mut counts = [0; 3];
            for y in 0..2 {
                for x in 0..2 {
                    counts[cfa.color_at(x, y)] += 1;
                }
            }
            assert_eq!(counts, [1, 2, 1], "{cfa:?}");
        }
    }

    #[test]
    fn pattern_repeats_every_two_pixels() {
        for cfa in [Cfa::Rggb, Cfa::Bggr, Cfa::Grbg, Cfa::Gbrg] {
            assert_eq!(cfa.color_at(5, 7), cfa.color_at(1, 1));
            assert_eq!(cfa.color_at(4, 6), cfa.color_at(0, 0));
        }
    }

    #[test]
    fn from_block_round_trips() {
        for cfa in [Cfa::Rggb, Cfa::Bggr, Cfa::Grbg, Cfa::Gbrg] {
            let block = [
                [cfa.color_at(0, 0), cfa.color_at(1, 0)],
                [cfa.color_at(0, 1), cfa.color_at(1, 1)],
            ];
            assert_eq!(Cfa::from_block(block), Some(cfa));
        }
        assert_eq!(Cfa::from_block([[0, 0], [1, 2]]), None);
    }

    #[test]
    fn from_rgb_samples_the_right_channel() {
        let img = LinearImage::filled(4, 4, [0.1, 0.2, 0.3]);
        let m = Mosaic::from_rgb(&img, Cfa::Rggb);
        assert_eq!(m.data[0], 0.1); // R
        assert_eq!(m.data[1], 0.2); // G
        assert_eq!(m.data[4 + 1], 0.3); // B
        let m = Mosaic::from_rgb(&img, Cfa::Bggr);
        assert_eq!(m.data[0], 0.3);
    }

    #[test]
    fn mirrored_access_stays_in_the_frame_and_keeps_the_colour() {
        let m = Mosaic::new(4, 4, Cfa::Rggb, (0..16).map(|i| i as f32).collect());
        assert_eq!(m.at_mirrored(-1, 0), m.data[1]);
        assert_eq!(m.at_mirrored(4, 3), m.data[3 * 4 + 2]);
        for y in -6isize..10 {
            for x in -6isize..10 {
                let (mx, my) = (x.rem_euclid(2) as usize, y.rem_euclid(2) as usize);
                // Find which site the value came from and check its colour.
                let v = m.at_mirrored(x, y) as usize;
                assert_eq!(
                    m.color_at(v % 4, v / 4),
                    Cfa::Rggb.color_at(mx, my),
                    "({x},{y})"
                );
            }
        }
        let tiny = Mosaic::new(1, 1, Cfa::Rggb, vec![7.0]);
        assert_eq!(tiny.at_mirrored(-3, 5), 7.0);
    }

    #[test]
    #[should_panic(expected = "mosaic size mismatch")]
    fn wrong_length_panics() {
        let _ = Mosaic::new(2, 2, Cfa::Rggb, vec![0.0; 3]);
    }
}
