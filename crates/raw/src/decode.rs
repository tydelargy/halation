//! Reading raw files. This is the only module that touches `rawler`.

use crate::RawError;
use crate::mosaic::{Cfa, Mosaic};
use hl_core::color::Mat3;
use hl_profile::CameraProfile;
use rawler::imgop::xyz::Illuminant;
use rawler::rawimage::RawPhotometricInterpretation;
use std::path::Path;

/// A decoded raw file, normalised and ready to develop.
#[derive(Debug, Clone)]
pub struct RawFile {
    /// Camera make.
    pub make: String,
    /// Camera model.
    pub model: String,
    /// Sensor data, black subtracted and scaled so saturation is 1.0.
    pub mosaic: Mosaic,
    /// As-shot white balance multipliers `[R, G, B]` with green fixed at 1.
    pub as_shot_wb: [f32; 3],
    /// The profile built from the colour matrix stored in the file.
    pub profile: Option<CameraProfile>,
    /// EXIF orientation, 1 to 8.
    pub orientation: u16,
}

fn orientation_number(o: rawler::Orientation) -> u16 {
    use rawler::Orientation::*;
    match o {
        Normal | Unknown => 1,
        HorizontalFlip => 2,
        Rotate180 => 3,
        VerticalFlip => 4,
        Transpose => 5,
        Rotate90 => 6,
        Transverse => 7,
        Rotate270 => 8,
    }
}

/// Decode a raw file.
pub fn load_raw(path: &Path) -> Result<RawFile, RawError> {
    let raw = rawler::decode_file(path).map_err(|e| RawError::Decode(e.to_string()))?;

    let RawPhotometricInterpretation::Cfa(cfg) = &raw.photometric else {
        return Err(RawError::Unsupported(format!(
            "{} {} is not a Bayer sensor",
            raw.clean_make, raw.clean_model
        )));
    };
    if raw.cpp != 1 {
        return Err(RawError::Unsupported("multi-component raw data".into()));
    }

    // Crop to the recommended area, or the active area, or the whole frame.
    let (x0, y0, w, h) = match raw.crop_area.or(raw.active_area) {
        Some(r) => (r.p.x, r.p.y, r.d.w, r.d.h),
        None => (0, 0, raw.width, raw.height),
    };
    let (w, h) = (
        w.min(raw.width.saturating_sub(x0)),
        h.min(raw.height.saturating_sub(y0)),
    );

    let block = [
        [cfg.cfa.color_at(y0, x0), cfg.cfa.color_at(y0, x0 + 1)],
        [
            cfg.cfa.color_at(y0 + 1, x0),
            cfg.cfa.color_at(y0 + 1, x0 + 1),
        ],
    ];
    let cfa = Cfa::from_block(block)
        .ok_or_else(|| RawError::Unsupported(format!("colour filter pattern {}", cfg.cfa.name)))?;

    // Levels. Black is a repeating pattern of rational values; white is per colour or single.
    let black = &raw.blacklevel;
    let black_at = |x: usize, y: usize| -> f32 {
        let (bw, bh) = (black.width.max(1), black.height.max(1));
        let i = ((y % bh) * bw + (x % bw)).min(black.levels.len().saturating_sub(1));
        black.levels.get(i).map_or(0.0, |r| r.as_f32())
    };
    let white_for = |color: usize| -> f32 {
        let wl = &raw.whitelevel.0;
        match wl.len() {
            0 => 65535.0,
            1 | 2 => wl[0] as f32,
            _ => wl[color.min(wl.len() - 1)] as f32,
        }
    };

    let samples = raw.data.as_f32();
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let v = samples[(y0 + y) * raw.width + (x0 + x)];
            let (bl, wl) = (black_at(x0 + x, y0 + y), white_for(cfa.color_at(x, y)));
            data.push(((v - bl) / (wl - bl).max(1.0)).max(0.0));
        }
    }

    // As-shot white balance, normalised to green. Unknown values are NaN.
    let wb = raw.wb_coeffs;
    let as_shot_wb = if wb[1].is_finite()
        && wb[1] > 0.0
        && wb[0].is_finite()
        && wb[2].is_finite()
        && wb[0] > 0.0
        && wb[2] > 0.0
    {
        [wb[0] / wb[1], 1.0, wb[2] / wb[1]]
    } else {
        [1.0; 3]
    };

    let profile = embedded_profile(&raw);

    Ok(RawFile {
        make: raw.clean_make.clone(),
        model: raw.clean_model.clone(),
        mosaic: Mosaic::new(w, h, cfa, data),
        as_shot_wb,
        profile,
        orientation: orientation_number(raw.orientation),
    })
}

/// Build a profile from the file's colour matrix: D65 if present, else any, else the legacy field.
fn embedded_profile(raw: &rawler::RawImage) -> Option<CameraProfile> {
    let flat = raw
        .color_matrix
        .get(&Illuminant::D65)
        .or_else(|| raw.color_matrix.values().next());
    let m: Mat3 = match flat {
        Some(f) if f.len() >= 9 => {
            std::array::from_fn(|i| std::array::from_fn(|j| f64::from(f[i * 3 + j])))
        }
        _ => std::array::from_fn(|i| std::array::from_fn(|j| f64::from(raw.xyz_to_cam[i][j]))),
    };
    if m.iter().flatten().all(|v| *v == 0.0) || m.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    CameraProfile::from_xyz_to_cam(&format!("{} {}", raw.clean_make, raw.clean_model), m).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_a_decode_error() {
        assert!(matches!(
            load_raw(Path::new("/nonexistent.dng")),
            Err(RawError::Decode(_))
        ));
    }

    #[test]
    fn a_non_raw_file_is_a_decode_error() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("not-a-raw.dng");
        std::fs::write(&p, b"this is not a raw file").unwrap();
        assert!(load_raw(&p).is_err());
    }

    #[test]
    fn orientation_numbers_match_exif() {
        use rawler::Orientation::*;
        assert_eq!(orientation_number(Normal), 1);
        assert_eq!(orientation_number(Rotate90), 6);
        assert_eq!(orientation_number(Rotate270), 8);
    }
}
