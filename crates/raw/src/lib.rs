//! Raw decoding, demosaicing and development.
//!
//! The job of this crate is to get from a camera's raw file to the most honest
//! scene-linear image it can, with the highlights intact, ready for the film
//! model. It does not tone map, add contrast or sharpen.
//!
//! * [`mosaic`]: the Bayer pattern and sensor data.
//! * [`demosaic`]: bilinear and Malvar-He-Cutler interpolation.
//! * [`develop`]: white balance, highlights, exposure and the camera profile.
//! * [`decode`]: reading real raw files with `rawler`.

pub mod decode;
pub mod demosaic;
pub mod develop;
pub mod mosaic;

pub use decode::{RawFile, load_raw};
pub use demosaic::Demosaic;
pub use develop::{DevelopOptions, Exposure, HighlightMode, ProfileChoice, WhiteBalance, develop};
pub use mosaic::{Cfa, Mosaic};

use hl_core::LinearImage;
use std::path::Path;

/// Errors from reading images.
#[derive(Debug, thiserror::Error)]
pub enum RawError {
    /// The raw decoder failed.
    #[error("cannot decode raw file: {0}")]
    Decode(String),
    /// The file is a raw format Halation cannot develop yet.
    #[error("unsupported raw file: {0}")]
    Unsupported(String),
    /// An ordinary image failed to load.
    #[error(transparent)]
    Image(#[from] hl_core::io::IoError),
}

/// File extensions treated as raw.
pub const RAW_EXTENSIONS: &[&str] =
    &["dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2", "pef", "srw", "erf", "3fr", "iiq", "mef", "mrw", "x3f"];

/// True when the path has a raw extension.
pub fn is_raw(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| RAW_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// True when the path has an extension Halation can open, raw or not.
pub fn is_supported(path: &Path) -> bool {
    is_raw(path)
        || path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| hl_core::io::IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Open any supported file as scene-linear, upright, with the highlights kept.
///
/// Raw files are developed with the default options. Ordinary images are
/// decoded from sRGB.
pub fn open(path: &Path) -> Result<LinearImage, RawError> {
    if is_raw(path) {
        let raw = load_raw(path)?;
        Ok(develop(&raw, &DevelopOptions::default()))
    } else {
        Ok(hl_core::io::load(path)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_checks_ignore_case() {
        assert!(is_raw(Path::new("a/IMG_0001.CR3")));
        assert!(is_raw(Path::new("x.dng")));
        assert!(!is_raw(Path::new("x.png")));
        assert!(is_supported(Path::new("x.PNG")));
        assert!(is_supported(Path::new("x.arw")));
        assert!(!is_supported(Path::new("x.txt")));
        assert!(!is_supported(Path::new("noext")));
    }

    #[test]
    fn open_reads_ordinary_images() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.exr");
        hl_core::io::save(&LinearImage::filled(4, 4, [3.0, 2.0, 1.0]), &path).unwrap();
        let img = open(&path).unwrap();
        assert!((img.get(1, 1)[0] - 3.0).abs() < 1e-3);
    }

    #[test]
    fn open_reports_a_missing_file() {
        assert!(open(Path::new("/nonexistent/file.png")).is_err());
        assert!(open(Path::new("/nonexistent/file.dng")).is_err());
    }
}
