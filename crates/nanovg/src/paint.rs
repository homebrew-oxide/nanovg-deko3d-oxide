// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! What shapes are drawn with, and how it is mixed with the picture.

use libm::sqrtf;

use crate::{Color, ImageId, Transform};

/// What a shape is filled with: a color, a gradient or an image.
///
/// The gradients are all the same thing: a rounded rectangle whose edge goes from the inner to the
/// outer color.
#[doc(alias = "NVGpaint")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// From the paint to the drawing.
    pub transform: Transform,
    /// Half of the size of the rectangle, or the whole size of an image.
    pub extent: [f32; 2],
    /// Of the corners.
    pub radius: f32,
    /// The width of the edge.
    pub feather: f32,
    /// An image is multiplied with it.
    pub inner_color: Color,
    pub outer_color: Color,
    pub image: Option<ImageId>,
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self {
            transform: Transform::IDENTITY,
            extent: [0.0; 2],
            radius: 0.0,
            feather: 1.0,
            inner_color: color,
            outer_color: color,
            image: None,
        }
    }
}

impl Paint {
    /// Goes from one color at the start to another one at the end.
    #[doc(alias = "nvgLinearGradient")]
    pub fn linear_gradient(
        [start_x, start_y]: [f32; 2],
        [end_x, end_y]: [f32; 2],
        inner_color: Color,
        outer_color: Color,
    ) -> Self {
        /// Far enough that only one edge of the rectangle is visible.
        const LARGE: f32 = 1e5;
        let (mut dx, mut dy) = (end_x - start_x, end_y - start_y);
        let length = sqrtf(dx * dx + dy * dy);
        if length > 0.0001 {
            dx /= length;
            dy /= length;
        } else {
            (dx, dy) = (0.0, 1.0);
        }
        let (x, y) = (start_x - dx * LARGE, start_y - dy * LARGE);
        Self {
            transform: Transform([dy, -dx, dx, dy, x, y]),
            extent: [LARGE, LARGE + length * 0.5],
            feather: length.max(1.0),
            outer_color,
            ..inner_color.into()
        }
    }

    /// A rounded rectangle with a blurred edge, for shadows and highlights. The area is x, y, width
    /// and height, and `feather` is the width of the blur.
    #[doc(alias = "nvgBoxGradient")]
    pub fn box_gradient(
        [x, y, width, height]: [f32; 4],
        radius: f32,
        feather: f32,
        inner_color: Color,
        outer_color: Color,
    ) -> Self {
        Self {
            transform: Transform::translate(x + width * 0.5, y + height * 0.5),
            extent: [width * 0.5, height * 0.5],
            radius,
            feather: feather.max(1.0),
            outer_color,
            ..inner_color.into()
        }
    }

    /// Goes from one color to another between two circles around the same point.
    #[doc(alias = "nvgRadialGradient")]
    pub fn radial_gradient(
        [x, y]: [f32; 2],
        inner_radius: f32,
        outer_radius: f32,
        inner_color: Color,
        outer_color: Color,
    ) -> Self {
        let radius = (inner_radius + outer_radius) * 0.5;
        Self {
            transform: Transform::translate(x, y),
            extent: [radius; 2],
            radius,
            feather: (outer_radius - inner_radius).max(1.0),
            outer_color,
            ..inner_color.into()
        }
    }

    /// Repeats an image. `x` and `y` are the upper left corner, and `width` and `height` the size
    /// of one image. It is turned by `angle` around the corner.
    ///
    /// Outside of the first image, there is its border, or more images with
    /// [`ImageFlags::REPEAT_X`](crate::ImageFlags::REPEAT_X) and
    /// [`ImageFlags::REPEAT_Y`](crate::ImageFlags::REPEAT_Y).
    #[doc(alias = "nvgImagePattern")]
    pub fn image_pattern(
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        angle: f32,
        image: ImageId,
        alpha: f32,
    ) -> Self {
        let Transform([a, b, c, d, ..]) = Transform::rotate(angle);
        Self {
            transform: Transform([a, b, c, d, x, y]),
            extent: [width, height],
            feather: 0.0,
            image: Some(image),
            ..Color::rgbaf(1.0, 1.0, 1.0, alpha).into()
        }
    }

    pub(crate) fn with_alpha(mut self, alpha: f32) -> Self {
        self.inner_color.a *= alpha;
        self.outer_color.a *= alpha;
        self
    }
}

/// The rectangle that limits what is drawn.
#[doc(alias = "NVGscissor")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scissor {
    /// From the middle of the rectangle to the drawing.
    pub transform: Transform,
    /// Half of the size.
    pub extent: [f32; 2],
}

/// How a color is multiplied before it is mixed. The colors are multiplied with their alpha before
/// that.
#[doc(alias = "NVGblendFactor")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendFactor {
    #[doc(alias = "NVG_ZERO")]
    Zero = 1 << 0,
    #[doc(alias = "NVG_ONE")]
    One = 1 << 1,
    #[doc(alias = "NVG_SRC_COLOR")]
    SrcColor = 1 << 2,
    #[doc(alias = "NVG_ONE_MINUS_SRC_COLOR")]
    OneMinusSrcColor = 1 << 3,
    #[doc(alias = "NVG_DST_COLOR")]
    DstColor = 1 << 4,
    #[doc(alias = "NVG_ONE_MINUS_DST_COLOR")]
    OneMinusDstColor = 1 << 5,
    #[doc(alias = "NVG_SRC_ALPHA")]
    SrcAlpha = 1 << 6,
    #[doc(alias = "NVG_ONE_MINUS_SRC_ALPHA")]
    OneMinusSrcAlpha = 1 << 7,
    #[doc(alias = "NVG_DST_ALPHA")]
    DstAlpha = 1 << 8,
    #[doc(alias = "NVG_ONE_MINUS_DST_ALPHA")]
    OneMinusDstAlpha = 1 << 9,
    #[doc(alias = "NVG_SRC_ALPHA_SATURATE")]
    SrcAlphaSaturate = 1 << 10,
}

/// How new pixels go together with the ones in the picture. The names are the ones of the canvas in
/// HTML.
#[doc(alias = "NVGcompositeOperation")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompositeOperation {
    #[default]
    #[doc(alias = "NVG_SOURCE_OVER")]
    SourceOver,
    #[doc(alias = "NVG_SOURCE_IN")]
    SourceIn,
    #[doc(alias = "NVG_SOURCE_OUT")]
    SourceOut,
    #[doc(alias = "NVG_ATOP")]
    Atop,
    #[doc(alias = "NVG_DESTINATION_OVER")]
    DestinationOver,
    #[doc(alias = "NVG_DESTINATION_IN")]
    DestinationIn,
    #[doc(alias = "NVG_DESTINATION_OUT")]
    DestinationOut,
    #[doc(alias = "NVG_DESTINATION_ATOP")]
    DestinationAtop,
    #[doc(alias = "NVG_LIGHTER")]
    Lighter,
    #[doc(alias = "NVG_COPY")]
    Copy,
    #[doc(alias = "NVG_XOR")]
    Xor,
}

/// The factors for the new color (source) and the one in the picture (destination).
#[doc(alias("NVGcompositeOperationState", "DKNVGblend"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blend {
    pub src_rgb: BlendFactor,
    pub dst_rgb: BlendFactor,
    pub src_alpha: BlendFactor,
    pub dst_alpha: BlendFactor,
}

impl Blend {
    pub const fn new(src: BlendFactor, dst: BlendFactor) -> Self {
        Self {
            src_rgb: src,
            dst_rgb: dst,
            src_alpha: src,
            dst_alpha: dst,
        }
    }
}

impl From<CompositeOperation> for Blend {
    fn from(operation: CompositeOperation) -> Self {
        use BlendFactor::{DstAlpha, One, OneMinusDstAlpha, OneMinusSrcAlpha, SrcAlpha, Zero};
        let (src, dst) = match operation {
            CompositeOperation::SourceOver => (One, OneMinusSrcAlpha),
            CompositeOperation::SourceIn => (DstAlpha, Zero),
            CompositeOperation::SourceOut => (OneMinusDstAlpha, Zero),
            CompositeOperation::Atop => (DstAlpha, OneMinusSrcAlpha),
            CompositeOperation::DestinationOver => (OneMinusDstAlpha, One),
            CompositeOperation::DestinationIn => (Zero, SrcAlpha),
            CompositeOperation::DestinationOut => (Zero, OneMinusSrcAlpha),
            CompositeOperation::DestinationAtop => (OneMinusDstAlpha, SrcAlpha),
            CompositeOperation::Lighter => (One, One),
            CompositeOperation::Copy => (One, Zero),
            CompositeOperation::Xor => (OneMinusDstAlpha, OneMinusSrcAlpha),
        };
        Self::new(src, dst)
    }
}
