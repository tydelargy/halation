//! The list of images in a folder and the ratings on them.

use crate::sidecar::{self, Rating};
use std::path::{Path, PathBuf};

/// Which images to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    /// Everything.
    #[default]
    All,
    /// Picks only.
    Picks,
    /// Anything not rejected.
    NotRejected,
    /// Not yet rated.
    Unrated,
}

impl Filter {
    /// All filters, for a picker.
    pub const ALL: [Filter; 4] = [
        Filter::All,
        Filter::NotRejected,
        Filter::Picks,
        Filter::Unrated,
    ];

    /// A label for the picker.
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Picks => "Picks",
            Filter::NotRejected => "Not rejected",
            Filter::Unrated => "Unrated",
        }
    }

    /// Does an image with this rating pass?
    pub fn matches(self, r: Rating) -> bool {
        match self {
            Filter::All => true,
            Filter::Picks => r == Rating::Pick,
            Filter::NotRejected => r != Rating::Reject,
            Filter::Unrated => r == Rating::Unrated,
        }
    }
}

/// One image in the folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Full path.
    pub path: PathBuf,
    /// Current rating.
    pub rating: Rating,
}

impl Entry {
    /// The file name for display.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// Every image Halation can open in `dir`, sorted by name, with ratings from sidecars.
pub fn scan_folder(dir: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && hl_raw::is_supported(p))
        .map(|path| {
            let rating = sidecar::load(&path).map(|s| s.rating).unwrap_or_default();
            Entry { path, rating }
        })
        .collect();
    entries.sort_by_key(|e| e.name().to_lowercase());
    Ok(entries)
}

/// Indices of the entries that pass the filter.
pub fn visible(entries: &[Entry], filter: Filter) -> Vec<usize> {
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| filter.matches(e.rating))
        .map(|(i, _)| i)
        .collect()
}

/// The visible entry after (`step = 1`) or before (`step = -1`) `current`,
/// staying put at the ends. `current` need not itself be visible.
pub fn step(visible: &[usize], current: Option<usize>, step: isize) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    let Some(cur) = current else {
        return Some(visible[0]);
    };
    let pos = visible
        .iter()
        .position(|v| *v >= cur)
        .unwrap_or(visible.len() - 1);
    let next = (pos as isize + step).clamp(0, visible.len() as isize - 1) as usize;
    Some(visible[next])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidecar::Sidecar;
    use hl_film::presets;

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, b"x").unwrap();
        p
    }

    #[test]
    fn scanning_keeps_supported_files_sorted_and_ignores_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["b.png", "A.dng", "c.txt", "d.CR3", "a.png.halation.toml"] {
            touch(dir.path(), n);
        }
        std::fs::create_dir(dir.path().join("sub.png")).unwrap();
        let names: Vec<String> = scan_folder(dir.path())
            .unwrap()
            .iter()
            .map(Entry::name)
            .collect();
        assert_eq!(names, ["A.dng", "b.png", "d.CR3"]);
    }

    #[test]
    fn ratings_come_from_sidecars() {
        let dir = tempfile::tempdir().unwrap();
        let a = touch(dir.path(), "a.png");
        touch(dir.path(), "b.png");
        sidecar::save(
            &a,
            &Sidecar {
                rating: Rating::Reject,
                scene_ev: 0.0,
                stock: presets::by_name("neutral").unwrap(),
            },
        )
        .unwrap();
        let entries = scan_folder(dir.path()).unwrap();
        assert_eq!(entries[0].rating, Rating::Reject);
        assert_eq!(entries[1].rating, Rating::Unrated);
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        assert!(scan_folder(Path::new("/definitely/not/here")).is_err());
    }

    #[test]
    fn filters_select_by_rating() {
        let e = |r| Entry {
            path: "x.png".into(),
            rating: r,
        };
        let entries = [
            e(Rating::Pick),
            e(Rating::Reject),
            e(Rating::Unrated),
            e(Rating::Pick),
        ];
        assert_eq!(visible(&entries, Filter::All), [0, 1, 2, 3]);
        assert_eq!(visible(&entries, Filter::Picks), [0, 3]);
        assert_eq!(visible(&entries, Filter::NotRejected), [0, 2, 3]);
        assert_eq!(visible(&entries, Filter::Unrated), [2]);
    }

    #[test]
    fn stepping_moves_through_visible_entries_and_stops_at_the_ends() {
        let vis = [1, 4, 7];
        assert_eq!(step(&vis, Some(1), 1), Some(4));
        assert_eq!(step(&vis, Some(4), 1), Some(7));
        assert_eq!(step(&vis, Some(7), 1), Some(7));
        assert_eq!(step(&vis, Some(1), -1), Some(1));
        assert_eq!(step(&vis, Some(7), -1), Some(4));
        // The current image is no longer visible (just rejected): move to the next one.
        assert_eq!(step(&vis, Some(2), 1), Some(7));
        assert_eq!(step(&vis, None, 1), Some(1));
        assert_eq!(step(&[], Some(3), 1), None);
    }
}
