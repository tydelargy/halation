//! Least-squares fitting of a camera matrix.

use crate::CameraProfile;
use hl_core::color::{self, Mat3};

/// Options for [`fit`].
#[derive(Debug, Clone, Copy)]
pub struct FitOptions {
    /// Force `(1, 1, 1)` to map to `(1, 1, 1)`, so neutrals stay neutral
    /// whatever the fit does to saturated colours. On by default.
    pub preserve_white: bool,
}

impl Default for FitOptions {
    fn default() -> Self {
        Self {
            preserve_white: true,
        }
    }
}

/// Errors from fitting.
#[derive(Debug, thiserror::Error)]
pub enum FitError {
    /// The two lists have different lengths.
    #[error("camera has {camera} patches but the reference has {reference}")]
    LengthMismatch {
        /// Number of camera patches.
        camera: usize,
        /// Number of reference patches.
        reference: usize,
    },
    /// Too few patches, or patches that do not span colour space.
    #[error("not enough independent patches to fit a matrix")]
    Degenerate,
    /// A line of patch text could not be parsed.
    #[error("line {line}: expected three numbers")]
    BadLine {
        /// One-based line number.
        line: usize,
    },
}

/// Error statistics for a profile against a chart.
#[derive(Debug, Clone, PartialEq)]
pub struct FitReport {
    /// CIE76 ΔE of each patch.
    pub per_patch: Vec<f64>,
    /// Mean ΔE.
    pub mean: f64,
    /// Worst ΔE.
    pub max: f64,
}

/// Parse patches from text: one `r g b` or `r,g,b` triple per line. Blank lines
/// and lines starting with `#` are skipped.
pub fn parse_patches(text: &str) -> Result<Vec<[f64; 3]>, FitError> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let nums: Vec<f64> = line
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        if nums.len() != 3 {
            return Err(FitError::BadLine { line: i + 1 });
        }
        out.push([nums[0], nums[1], nums[2]]);
    }
    Ok(out)
}

/// Solve the normal equations `(AᵀA) x = Aᵀ b` for `n` unknowns (n is 2 or 3).
fn solve_normal(rows: &[[f64; 3]], targets: &[f64], n: usize) -> Option<[f64; 3]> {
    let mut ata = [[0.0; 3]; 3];
    let mut atb = [0.0; 3];
    for (row, t) in rows.iter().zip(targets) {
        for i in 0..n {
            atb[i] += row[i] * t;
            for j in 0..n {
                ata[i][j] += row[i] * row[j];
            }
        }
    }
    if n == 2 {
        let d = ata[0][0] * ata[1][1] - ata[0][1] * ata[1][0];
        if d.abs() < 1e-12 {
            return None;
        }
        return Some([
            (atb[0] * ata[1][1] - atb[1] * ata[0][1]) / d,
            (ata[0][0] * atb[1] - ata[1][0] * atb[0]) / d,
            0.0,
        ]);
    }
    let inv = color::invert(&ata)?;
    Some(color::mul_vec(&inv, atb))
}

/// Fit a profile so that `matrix * camera[i] ≈ reference[i]`.
///
/// `camera` must already be white balanced. Both lists hold linear RGB.
pub fn fit(
    name: &str,
    camera: &[[f64; 3]],
    reference: &[[f64; 3]],
    opts: FitOptions,
) -> Result<CameraProfile, FitError> {
    if camera.len() != reference.len() {
        return Err(FitError::LengthMismatch {
            camera: camera.len(),
            reference: reference.len(),
        });
    }
    if camera.len() < 4 {
        return Err(FitError::Degenerate);
    }
    let mut m: Mat3 = [[0.0; 3]; 3];
    for (out, row) in m.iter_mut().enumerate() {
        let targets: Vec<f64> = reference.iter().map(|r| r[out]).collect();
        let sol = if opts.preserve_white {
            // Substitute m2 = 1 - m0 - m1 so the row sums to one.
            let rows: Vec<[f64; 3]> = camera
                .iter()
                .map(|c| [c[0] - c[2], c[1] - c[2], 0.0])
                .collect();
            let t: Vec<f64> = camera.iter().zip(&targets).map(|(c, t)| t - c[2]).collect();
            let s = solve_normal(&rows, &t, 2).ok_or(FitError::Degenerate)?;
            [s[0], s[1], 1.0 - s[0] - s[1]]
        } else {
            solve_normal(camera, &targets, 3).ok_or(FitError::Degenerate)?
        };
        *row = sol;
    }
    Ok(CameraProfile {
        name: name.into(),
        source: format!("fit to {} patches", camera.len()),
        camera_to_linear: m,
    })
}

/// ΔE of a profile against a chart.
pub fn evaluate(profile: &CameraProfile, camera: &[[f64; 3]], reference: &[[f64; 3]]) -> FitReport {
    let per_patch: Vec<f64> = camera
        .iter()
        .zip(reference)
        .map(|(c, r)| color::delta_e76(color::mul_vec(&profile.camera_to_linear, *c), *r))
        .collect();
    let mean = per_patch.iter().sum::<f64>() / per_patch.len().max(1) as f64;
    let max = per_patch.iter().copied().fold(0.0, f64::max);
    FitReport {
        per_patch,
        mean,
        max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::colorchecker_linear;
    use approx::assert_relative_eq;

    fn apply(m: &Mat3, ps: &[[f64; 3]]) -> Vec<[f64; 3]> {
        ps.iter().map(|p| color::mul_vec(m, *p)).collect()
    }

    #[test]
    fn fit_recovers_a_known_matrix() {
        // A camera whose rows sum to 1, so white is preserved.
        let cam_from_ref: Mat3 = [[0.7, 0.2, 0.1], [0.15, 0.75, 0.1], [0.05, 0.25, 0.7]];
        let reference = colorchecker_linear();
        let camera = apply(&cam_from_ref, &reference);
        let p = fit("t", &camera, &reference, FitOptions::default()).unwrap();
        let rep = evaluate(&p, &camera, &reference);
        assert!(rep.max < 0.01, "max dE {}", rep.max);
        let back = color::mul_mat(&p.camera_to_linear, &cam_from_ref);
        for (row, ideal) in back.iter().zip(&color::IDENTITY) {
            for (v, e) in row.iter().zip(ideal) {
                assert_relative_eq!(v, e, epsilon = 1e-6);
            }
        }
    }

    #[test]
    fn preserve_white_keeps_rows_summing_to_one_even_with_noise() {
        let reference = colorchecker_linear();
        let cam_from_ref: Mat3 = [[0.8, 0.15, 0.05], [0.1, 0.8, 0.1], [0.05, 0.2, 0.75]];
        let mut camera = apply(&cam_from_ref, &reference);
        for (i, c) in camera.iter_mut().enumerate() {
            c[0] *= 1.0 + 0.03 * ((i * 7 % 5) as f64 - 2.0) / 2.0;
            c[2] *= 1.0 - 0.03 * ((i * 3 % 5) as f64 - 2.0) / 2.0;
        }
        let p = fit("noisy", &camera, &reference, FitOptions::default()).unwrap();
        let w = color::mul_vec(&p.camera_to_linear, [1.0, 1.0, 1.0]);
        for c in w {
            assert_relative_eq!(c, 1.0, epsilon = 1e-9);
        }
    }

    #[test]
    fn unconstrained_fit_has_lower_or_equal_error_than_constrained() {
        let reference = colorchecker_linear();
        let cam_from_ref: Mat3 = [[0.9, 0.2, 0.05], [0.1, 0.8, 0.15], [0.0, 0.2, 0.9]];
        let camera = apply(&cam_from_ref, &reference);
        let constrained = fit(
            "c",
            &camera,
            &reference,
            FitOptions {
                preserve_white: true,
            },
        )
        .unwrap();
        let free = fit(
            "f",
            &camera,
            &reference,
            FitOptions {
                preserve_white: false,
            },
        )
        .unwrap();
        let (ec, ef) = (
            evaluate(&constrained, &camera, &reference).mean,
            evaluate(&free, &camera, &reference).mean,
        );
        assert!(ef <= ec + 1e-9, "free {ef} vs constrained {ec}");
    }

    #[test]
    fn length_mismatch_and_too_few_patches_are_errors() {
        let a = vec![[1.0; 3]; 5];
        let b = vec![[1.0; 3]; 4];
        assert!(matches!(
            fit("x", &a, &b, FitOptions::default()),
            Err(FitError::LengthMismatch { .. })
        ));
        assert!(matches!(
            fit("x", &a[..3], &b[..3], FitOptions::default()),
            Err(FitError::Degenerate)
        ));
    }

    #[test]
    fn identical_patches_are_degenerate() {
        let a = vec![[0.5, 0.5, 0.5]; 24];
        assert!(matches!(
            fit("x", &a, &a, FitOptions::default()),
            Err(FitError::Degenerate)
        ));
    }

    #[test]
    fn parse_accepts_commas_spaces_comments_and_blank_lines() {
        let text = "# header\n0.1, 0.2, 0.3\n\n0.4 0.5 0.6\n";
        assert_eq!(
            parse_patches(text).unwrap(),
            vec![[0.1, 0.2, 0.3], [0.4, 0.5, 0.6]]
        );
    }

    #[test]
    fn parse_reports_the_bad_line() {
        assert!(matches!(
            parse_patches("1 2 3\n1 2\n"),
            Err(FitError::BadLine { line: 2 })
        ));
    }
}
