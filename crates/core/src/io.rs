//! Reading and writing ordinary image files.
//!
//! Display-referred formats (PNG, JPEG, TIFF) are decoded from sRGB to scene
//! linear on load and encoded back on save. OpenEXR is stored as linear float
//! with no transfer function, which is the right format for intermediates.

use crate::color::{srgb_decode, srgb_encode};
use crate::image::LinearImage;
use image::{DynamicImage, ImageBuffer, Rgb};
use std::path::Path;

/// Errors from image I/O.
#[derive(Debug, thiserror::Error)]
pub enum IoError {
    /// The image crate failed to read or write the file.
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    /// The file extension is not one Halation can write.
    #[error("unsupported output format: {0}")]
    UnsupportedFormat(String),
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// File extensions that [`load`] can read.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "exr"];

/// Load an image file as scene-linear.
pub fn load(path: &Path) -> Result<LinearImage, IoError> {
    let ext = extension(path);
    let img = image::open(path)?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    if ext == "exr" {
        let rgb = img.into_rgb32f();
        return Ok(LinearImage::from_pixels(
            w,
            h,
            rgb.pixels().map(|p| p.0).collect(),
        ));
    }
    let rgb = img.into_rgb32f();
    let data = rgb
        .pixels()
        .map(|p| {
            [
                srgb_decode(p.0[0]),
                srgb_decode(p.0[1]),
                srgb_decode(p.0[2]),
            ]
        })
        .collect();
    Ok(LinearImage::from_pixels(w, h, data))
}

/// Save an image. EXR keeps linear floats. PNG and TIFF are written as 16-bit
/// sRGB. JPEG is written as 8-bit sRGB. Values are clamped to `0..=1` before
/// encoding for the display formats.
pub fn save(img: &LinearImage, path: &Path) -> Result<(), IoError> {
    let (w, h) = (img.width() as u32, img.height() as u32);
    match extension(path).as_str() {
        "exr" => {
            let buf: ImageBuffer<Rgb<f32>, Vec<f32>> =
                ImageBuffer::from_raw(w, h, img.pixels().iter().flatten().copied().collect())
                    .expect("size matches");
            DynamicImage::ImageRgb32F(buf).save(path)?;
        }
        "png" | "tif" | "tiff" => {
            let raw: Vec<u16> = img
                .pixels()
                .iter()
                .flatten()
                .map(|c| (srgb_encode(*c) * 65535.0 + 0.5) as u16)
                .collect();
            let buf: ImageBuffer<Rgb<u16>, Vec<u16>> =
                ImageBuffer::from_raw(w, h, raw).expect("size matches");
            DynamicImage::ImageRgb16(buf).save(path)?;
        }
        "jpg" | "jpeg" => {
            let buf = ImageBuffer::from_raw(w, h, to_srgb8(img)).expect("size matches");
            DynamicImage::ImageRgb8(buf).save(path)?;
        }
        other => return Err(IoError::UnsupportedFormat(other.to_string())),
    }
    Ok(())
}

/// Encode to interleaved 8-bit sRGB, for previews and JPEG.
pub fn to_srgb8(img: &LinearImage) -> Vec<u8> {
    img.pixels()
        .iter()
        .flatten()
        .map(|c| (srgb_encode(*c) * 255.0 + 0.5) as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    fn sample() -> LinearImage {
        LinearImage::from_fn(8, 4, |x, y| [x as f32 / 7.0, y as f32 / 3.0, 0.25])
    }

    #[test]
    fn exr_round_trip_keeps_values_above_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.exr");
        let mut img = sample();
        img.set(1, 1, [12.5, 0.0, 3.25]);
        save(&img, &path).unwrap();
        let back = load(&path).unwrap();
        assert_eq!((back.width(), back.height()), (8, 4));
        assert_relative_eq!(back.get(1, 1)[0], 12.5, max_relative = 1e-3);
        assert_relative_eq!(back.get(1, 1)[2], 3.25, max_relative = 1e-3);
    }

    #[test]
    fn png_round_trip_is_close_within_the_display_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        let img = sample();
        save(&img, &path).unwrap();
        let back = load(&path).unwrap();
        for (a, b) in img.pixels().iter().zip(back.pixels()) {
            for c in 0..3 {
                assert_relative_eq!(a[c], b[c], epsilon = 1e-3);
            }
        }
    }

    #[test]
    fn png_clamps_overbright_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hot.png");
        save(&LinearImage::filled(2, 2, [9.0, 9.0, 9.0]), &path).unwrap();
        assert_relative_eq!(load(&path).unwrap().get(0, 0)[0], 1.0, epsilon = 1e-4);
    }

    #[test]
    fn unknown_extension_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = save(&sample(), &dir.path().join("a.xyz")).unwrap_err();
        assert!(matches!(err, IoError::UnsupportedFormat(_)));
    }

    #[test]
    fn eight_bit_encoding_has_three_bytes_per_pixel() {
        assert_eq!(to_srgb8(&sample()).len(), 8 * 4 * 3);
    }
}
