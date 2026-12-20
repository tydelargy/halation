//! Per-image settings saved next to the image.
//!
//! For `IMG_0001.dng` the sidecar is `IMG_0001.dng.halation.toml`. It holds the
//! rating, the scene exposure and the whole film stock, so a look is never
//! lost and can be copied, diffed and edited by hand.

use hl_film::FilmStock;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A keep-or-toss mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    /// Not looked at yet.
    #[default]
    Unrated,
    /// Keep.
    Pick,
    /// Toss.
    Reject,
}

/// What is saved for one image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sidecar {
    /// The mark.
    pub rating: Rating,
    /// Scene exposure in stops, applied before the film.
    pub scene_ev: f32,
    /// The film stock settings used for this image.
    pub stock: FilmStock,
}

/// Where the sidecar for `image` lives.
pub fn path_for(image: &Path) -> PathBuf {
    let mut name = image.file_name().unwrap_or_default().to_os_string();
    name.push(".halation.toml");
    image.with_file_name(name)
}

/// Read a sidecar. `None` if there is none or it cannot be parsed.
pub fn load(image: &Path) -> Option<Sidecar> {
    toml::from_str(&std::fs::read_to_string(path_for(image)).ok()?).ok()
}

/// Write a sidecar.
pub fn save(image: &Path, sidecar: &Sidecar) -> anyhow::Result<()> {
    std::fs::write(path_for(image), toml::to_string_pretty(sidecar)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hl_film::presets;

    fn sample() -> Sidecar {
        Sidecar {
            rating: Rating::Pick,
            scene_ev: -1.25,
            stock: presets::by_name("warm-halation").unwrap(),
        }
    }

    #[test]
    fn the_sidecar_sits_beside_the_image_and_keeps_the_extension() {
        assert_eq!(
            path_for(Path::new("/a/b/IMG_1.dng")),
            PathBuf::from("/a/b/IMG_1.dng.halation.toml")
        );
        assert_eq!(
            path_for(Path::new("x.png")),
            PathBuf::from("x.png.halation.toml")
        );
    }

    #[test]
    fn a_saved_sidecar_loads_back_identically() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("a.png");
        save(&img, &sample()).unwrap();
        assert_eq!(load(&img), Some(sample()));
    }

    #[test]
    fn a_missing_or_broken_sidecar_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("a.png");
        assert_eq!(load(&img), None);
        std::fs::write(path_for(&img), "rating = 7 this is not toml").unwrap();
        assert_eq!(load(&img), None);
    }

    #[test]
    fn ratings_are_written_as_words() {
        let text = toml::to_string_pretty(&sample()).unwrap();
        assert!(text.contains("rating = \"pick\""), "{text}");
    }
}
