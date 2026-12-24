// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

use libm::{cosf, sinf, sqrtf, tanf};

/// Moves, turns, scales and skews coordinates.
///
/// The numbers `[a, b, c, d, e, f]` are the first two rows of a matrix, column after column:
///
/// ```text
/// [a c e]
/// [b d f]
/// [0 0 1]
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform(pub [f32; 6]);

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    /// Changes nothing.
    #[doc(alias = "nvgTransformIdentity")]
    pub const IDENTITY: Self = Self::translate(0.0, 0.0);

    #[doc(alias = "nvgTransformTranslate")]
    pub const fn translate(x: f32, y: f32) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    #[doc(alias = "nvgTransformScale")]
    pub const fn scale(x: f32, y: f32) -> Self {
        Self([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    /// Angles are in radians, here and in the other functions.
    #[doc(alias = "nvgTransformRotate")]
    pub fn rotate(angle: f32) -> Self {
        let (sin, cos) = (sinf(angle), cosf(angle));
        Self([cos, sin, -sin, cos, 0.0, 0.0])
    }

    #[doc(alias = "nvgTransformSkewX")]
    pub fn skew_x(angle: f32) -> Self {
        Self([1.0, 0.0, tanf(angle), 1.0, 0.0, 0.0])
    }

    #[doc(alias = "nvgTransformSkewY")]
    pub fn skew_y(angle: f32) -> Self {
        Self([1.0, tanf(angle), 0.0, 1.0, 0.0, 0.0])
    }

    /// Does this transform first and then `next`.
    #[doc(alias = "nvgTransformMultiply")]
    pub fn multiply(self, next: Self) -> Self {
        let (t, s) = (self.0, next.0);
        Self([
            t[0] * s[0] + t[1] * s[2],
            t[0] * s[1] + t[1] * s[3],
            t[2] * s[0] + t[3] * s[2],
            t[2] * s[1] + t[3] * s[3],
            t[4] * s[0] + t[5] * s[2] + s[4],
            t[4] * s[1] + t[5] * s[3] + s[5],
        ])
    }

    /// Does `first` and then this transform.
    #[doc(alias = "nvgTransformPremultiply")]
    pub fn premultiply(self, first: Self) -> Self {
        first.multiply(self)
    }

    /// Returns `None` if it puts all points on a line, because that cannot be undone.
    #[doc(alias = "nvgTransformInverse")]
    pub fn inverse(self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0.map(f64::from);
        let determinant = a * d - c * b;
        if determinant > -1e-6 && determinant < 1e-6 {
            return None;
        }
        let scale = 1.0 / determinant;
        let inverse = [
            d * scale,
            -b * scale,
            -c * scale,
            a * scale,
            (c * f - d * e) * scale,
            (b * e - a * f) * scale,
        ];
        Some(Self(inverse.map(|value| value as f32)))
    }

    #[doc(alias = "nvgTransformPoint")]
    pub fn point(self, x: f32, y: f32) -> [f32; 2] {
        let [a, b, c, d, e, f] = self.0;
        [x * a + y * c + e, x * b + y * d + f]
    }

    /// How much longer lines get in both directions.
    pub(crate) fn scales(self) -> [f32; 2] {
        let [a, b, c, d, ..] = self.0;
        [sqrtf(a * a + c * c), sqrtf(b * b + d * d)]
    }

    pub(crate) fn average_scale(self) -> f32 {
        let [x, y] = self.scales();
        (x + y) * 0.5
    }

    /// The columns of a matrix with 3 rows, as the shader gets them.
    pub(crate) fn columns(self) -> [[f32; 4]; 3] {
        let [a, b, c, d, e, f] = self.0;
        [[a, b, 0.0, 0.0], [c, d, 0.0, 0.0], [e, f, 1.0, 0.0]]
    }
}
