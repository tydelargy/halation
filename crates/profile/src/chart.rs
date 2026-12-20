//! Reference values for a 24-patch colour chart.
//!
//! The values are the commonly published sRGB renderings of the ColorChecker
//! Classic. They are good enough to fit a first-draft profile. For a profile
//! you trust, measure your own chart.

use hl_core::color::srgb_decode;

/// Patch names in chart order, left to right, top to bottom.
pub const COLORCHECKER_NAMES: [&str; 24] = [
    "dark skin",
    "light skin",
    "blue sky",
    "foliage",
    "blue flower",
    "bluish green",
    "orange",
    "purplish blue",
    "moderate red",
    "purple",
    "yellow green",
    "orange yellow",
    "blue",
    "green",
    "red",
    "yellow",
    "magenta",
    "cyan",
    "white",
    "neutral 8",
    "neutral 6.5",
    "neutral 5",
    "neutral 3.5",
    "black",
];

/// 8-bit sRGB values of the 24 patches.
pub const COLORCHECKER_SRGB8: [[u8; 3]; 24] = [
    [115, 82, 68],
    [194, 150, 130],
    [98, 122, 157],
    [87, 108, 67],
    [133, 128, 177],
    [103, 189, 170],
    [214, 126, 44],
    [80, 91, 166],
    [193, 90, 99],
    [94, 60, 108],
    [157, 188, 64],
    [224, 163, 46],
    [56, 61, 150],
    [70, 148, 73],
    [175, 54, 60],
    [231, 199, 31],
    [187, 86, 149],
    [8, 133, 161],
    [243, 243, 242],
    [200, 200, 200],
    [160, 160, 160],
    [122, 122, 121],
    [85, 85, 85],
    [52, 52, 52],
];

/// The 24 patches as linear sRGB, normalised so the white patch is 1.0.
pub fn colorchecker_linear() -> Vec<[f64; 3]> {
    let white = COLORCHECKER_SRGB8[18].map(|c| f64::from(srgb_decode(f32::from(c) / 255.0)));
    COLORCHECKER_SRGB8
        .iter()
        .map(|p| {
            let lin = p.map(|c| f64::from(srgb_decode(f32::from(c) / 255.0)));
            [lin[0] / white[0], lin[1] / white[1], lin[2] / white[2]]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_24_patches_with_names() {
        assert_eq!(colorchecker_linear().len(), 24);
        assert_eq!(COLORCHECKER_NAMES.len(), COLORCHECKER_SRGB8.len());
    }

    #[test]
    fn white_patch_is_one_and_the_neutral_row_descends() {
        let p = colorchecker_linear();
        assert!(p[18].iter().all(|c| (c - 1.0).abs() < 1e-9));
        let ys: Vec<f64> = (18..24).map(|i| p[i][1]).collect();
        assert!(ys.windows(2).all(|w| w[0] > w[1]));
    }
}
