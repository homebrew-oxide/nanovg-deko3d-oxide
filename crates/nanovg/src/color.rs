// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

use libm::fmodf;

/// Red, green, blue and alpha from 0 to 1, not multiplied with each other.
#[doc(alias = "NVGcolor")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    #[doc(alias = "nvgRGB")]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    #[doc(alias = "nvgRGBf")]
    pub const fn rgbf(r: f32, g: f32, b: f32) -> Self {
        Self::rgbaf(r, g, b, 1.0)
    }

    #[doc(alias = "nvgRGBA")]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::rgbaf(
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        )
    }

    #[doc(alias = "nvgRGBAf")]
    pub const fn rgbaf(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Makes a color from hue, saturation and lightness, which go from 0 to 1.
    #[doc(alias = "nvgHSL")]
    pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Self {
        Self::hsla(hue, saturation, lightness, 255)
    }

    #[doc(alias = "nvgHSLA")]
    pub fn hsla(hue: f32, saturation: f32, lightness: f32, a: u8) -> Self {
        let mut hue = fmodf(hue, 1.0);
        if hue < 0.0 {
            hue += 1.0;
        }
        let saturation = saturation.clamp(0.0, 1.0);
        let lightness = lightness.clamp(0.0, 1.0);
        let high = if lightness <= 0.5 {
            lightness * (1.0 + saturation)
        } else {
            lightness + saturation - lightness * saturation
        };
        let low = 2.0 * lightness - high;
        let part = |hue| hue_part(hue, low, high).clamp(0.0, 1.0);
        Self {
            r: part(hue + 1.0 / 3.0),
            g: part(hue),
            b: part(hue - 1.0 / 3.0),
            a: f32::from(a) / 255.0,
        }
    }

    /// The same color with another alpha.
    #[doc(alias = "nvgTransRGBA")]
    pub const fn with_alpha(self, a: u8) -> Self {
        self.with_alphaf(a as f32 / 255.0)
    }

    #[doc(alias = "nvgTransRGBAf")]
    pub const fn with_alphaf(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// Mixes two colors. The result is this color for 0, and the other one for 1.
    #[doc(alias = "nvgLerpRGBA")]
    pub fn lerp(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let mix = |from: f32, to: f32| from * (1.0 - amount) + to * amount;
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: mix(self.a, other.a),
        }
    }

    pub(crate) fn premultiplied(self) -> [f32; 4] {
        let Self { r, g, b, a } = self;
        [r * a, g * a, b * a, a]
    }
}

/// One of the three parts of a color.
fn hue_part(mut hue: f32, low: f32, high: f32) -> f32 {
    if hue < 0.0 {
        hue += 1.0;
    }
    if hue > 1.0 {
        hue -= 1.0;
    }
    if hue < 1.0 / 6.0 {
        low + (high - low) * hue * 6.0
    } else if hue < 3.0 / 6.0 {
        high
    } else if hue < 4.0 / 6.0 {
        low + (high - low) * (2.0 / 3.0 - hue) * 6.0
    } else {
        low
    }
}
