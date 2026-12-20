//! Colour maths: 3x3 matrices, sRGB transfer functions and XYZ conversion.
//!
//! The working space of Halation is linear Rec.709 / sRGB primaries with a D65
//! white point, with no clamping.

/// A row-major 3x3 matrix.
pub type Mat3 = [[f64; 3]; 3];

/// The identity matrix.
pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Linear sRGB (D65) to CIE XYZ.
pub const SRGB_TO_XYZ: Mat3 = [
    [0.4124564, 0.3575761, 0.1804375],
    [0.2126729, 0.7151522, 0.0721750],
    [0.0193339, 0.1191920, 0.9503041],
];

/// CIE XYZ to linear sRGB (D65).
pub const XYZ_TO_SRGB: Mat3 = [
    [3.2404542, -1.5371385, -0.4985314],
    [-0.9692660, 1.8760108, 0.0415560],
    [0.0556434, -0.2040259, 1.0572252],
];

/// The D65 white point as XYZ with Y = 1.
pub const D65_XYZ: [f64; 3] = [0.95047, 1.0, 1.08883];

/// Matrix times column vector.
pub fn mul_vec(m: &Mat3, v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Matrix times matrix.
pub fn mul_mat(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// Transpose.
pub fn transpose(m: &Mat3) -> Mat3 {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = m[j][i];
        }
    }
    out
}

/// Determinant.
pub fn det(m: &Mat3) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Inverse, or `None` when the matrix is singular.
pub fn invert(m: &Mat3) -> Option<Mat3> {
    let d = det(m);
    if d.abs() < 1e-14 {
        return None;
    }
    let inv_d = 1.0 / d;
    let c =
        |r0: usize, c0: usize, r1: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    Some([
        [
            c(1, 1, 2, 2) * inv_d,
            -c(0, 1, 2, 2) * inv_d,
            c(0, 1, 1, 2) * inv_d,
        ],
        [
            -c(1, 0, 2, 2) * inv_d,
            c(0, 0, 2, 2) * inv_d,
            -c(0, 0, 1, 2) * inv_d,
        ],
        [
            c(1, 0, 2, 1) * inv_d,
            -c(0, 0, 2, 1) * inv_d,
            c(0, 0, 1, 1) * inv_d,
        ],
    ])
}

/// Apply a matrix to one `f32` pixel.
pub fn apply(m: &Mat3, p: [f32; 3]) -> [f32; 3] {
    let v = mul_vec(m, [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

/// sRGB encode: linear to display-referred, clamped to `0..=1`.
pub fn srgb_encode(linear: f32) -> f32 {
    let v = linear.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB decode: display-referred to linear.
pub fn srgb_decode(encoded: f32) -> f32 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// CIE XYZ to CIE L*a*b* relative to `white`.
pub fn xyz_to_lab(xyz: [f64; 3], white: [f64; 3]) -> [f64; 3] {
    let f = |t: f64| {
        const D: f64 = 6.0 / 29.0;
        if t > D * D * D {
            t.cbrt()
        } else {
            t / (3.0 * D * D) + 4.0 / 29.0
        }
    };
    let (fx, fy, fz) = (
        f(xyz[0] / white[0]),
        f(xyz[1] / white[1]),
        f(xyz[2] / white[2]),
    );
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// CIE76 colour difference between two linear sRGB colours.
pub fn delta_e76(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = xyz_to_lab(mul_vec(&SRGB_TO_XYZ, a), D65_XYZ);
    let lb = xyz_to_lab(mul_vec(&SRGB_TO_XYZ, b), D65_XYZ);
    ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn srgb_matrices_are_inverses() {
        let id = mul_mat(&SRGB_TO_XYZ, &XYZ_TO_SRGB);
        for i in 0..3 {
            for j in 0..3 {
                assert_relative_eq!(id[i][j], IDENTITY[i][j], epsilon = 1e-4);
            }
        }
    }

    #[test]
    fn invert_round_trips() {
        let m = [[2.0, 1.0, 0.5], [0.0, 3.0, 1.0], [1.0, 0.0, 4.0]];
        let id = mul_mat(&m, &invert(&m).unwrap());
        for i in 0..3 {
            for j in 0..3 {
                assert_relative_eq!(id[i][j], IDENTITY[i][j], epsilon = 1e-12);
            }
        }
    }

    #[test]
    fn singular_matrix_has_no_inverse() {
        assert!(invert(&[[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 1.0, 1.0]]).is_none());
    }

    #[test]
    fn srgb_transfer_round_trips() {
        for i in 0..=100 {
            let l = i as f32 / 100.0;
            assert_relative_eq!(srgb_decode(srgb_encode(l)), l, epsilon = 1e-5);
        }
    }

    #[test]
    fn srgb_encode_clamps() {
        assert_eq!(srgb_encode(-1.0), 0.0);
        assert_relative_eq!(srgb_encode(40.0), 1.0, epsilon = 1e-6);
    }

    #[test]
    fn d65_white_is_srgb_white() {
        let rgb = mul_vec(&XYZ_TO_SRGB, D65_XYZ);
        for c in rgb {
            assert_relative_eq!(c, 1.0, epsilon = 1e-3);
        }
    }

    #[test]
    fn delta_e_is_zero_for_equal_colours_and_grows_with_distance() {
        let a = [0.2, 0.3, 0.4];
        assert_eq!(delta_e76(a, a), 0.0);
        assert!(delta_e76(a, [0.25, 0.3, 0.4]) > 1.0);
    }

    #[test]
    fn lab_of_white_is_100_0_0() {
        let lab = xyz_to_lab(D65_XYZ, D65_XYZ);
        assert_relative_eq!(lab[0], 100.0, epsilon = 1e-9);
        assert_relative_eq!(lab[1], 0.0, epsilon = 1e-9);
    }
}
