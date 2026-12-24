// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! What a renderer gets.

use alloc::vec::Vec;
use core::ops::Range;

use bitflags::bitflags;
use bytemuck::{Pod, Zeroable};

use crate::paint::{Blend, Paint, Scissor};
use crate::{Contour, Transform, Vertex};

bitflags! {
    /// How a [`Context`](crate::Context) draws.
    #[doc(alias = "NVGcreateFlags")]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Flags: u32 {
        /// Shapes get smooth edges. This may not be needed with multisampling.
        #[doc(alias = "NVG_ANTIALIAS")]
        const ANTIALIAS = 1 << 0;
        /// Strokes are drawn with the stencil buffer. That is a bit slower, but where a stroke
        /// crosses itself, it is drawn just once.
        #[doc(alias = "NVG_STENCIL_STROKES")]
        const STENCIL_STROKES = 1 << 1;
        /// Has no effect. It is here because the original has it.
        #[doc(alias = "NVG_DEBUG")]
        const DEBUG = 1 << 2;
    }
}

bitflags! {
    /// How an image is stored and drawn.
    #[doc(alias = "NVGimageFlags")]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ImageFlags: u32 {
        /// Selects the filter for small versions of the image. No renderer here makes them, so
        /// there is only the image itself.
        #[doc(alias = "NVG_IMAGE_GENERATE_MIPMAPS")]
        const GENERATE_MIPMAPS = 1 << 0;
        /// Repeats the image from left to right.
        #[doc(alias = "NVG_IMAGE_REPEATX")]
        const REPEAT_X = 1 << 1;
        /// Repeats the image from top to bottom.
        #[doc(alias = "NVG_IMAGE_REPEATY")]
        const REPEAT_Y = 1 << 2;
        /// Turns the image upside down when it is drawn.
        #[doc(alias = "NVG_IMAGE_FLIPY")]
        const FLIP_Y = 1 << 3;
        /// The colors of the image are multiplied with their alpha.
        #[doc(alias = "NVG_IMAGE_PREMULTIPLIED")]
        const PREMULTIPLIED = 1 << 4;
        /// Shows sharp pixels instead of mixing them.
        #[doc(alias = "NVG_IMAGE_NEAREST")]
        const NEAREST = 1 << 5;
    }
}

/// The number of an image. Numbers are not used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImageId(pub(crate) u32);

/// What the pixels of an image are.
#[doc(alias = "NVGtexture")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    /// One byte. Fonts use it.
    #[doc(alias = "NVG_TEXTURE_ALPHA")]
    Alpha = 1,
    /// Red, green, blue and alpha.
    #[doc(alias = "NVG_TEXTURE_RGBA")]
    Rgba = 2,
}

impl ImageFormat {
    pub const fn bytes_per_pixel(self) -> u32 {
        match self {
            Self::Alpha => 1,
            Self::Rgba => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub flags: ImageFlags,
}

/// A change of the images. All of them come before the first call of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageUpdate {
    /// Makes an image. All of its bytes are 0.
    #[doc(alias = "renderCreateTexture")]
    Create { id: ImageId, info: ImageInfo },
    /// Sets whole rows.
    #[doc(alias = "renderUpdateTexture")]
    Write {
        id: ImageId,
        rows: Range<u32>,
        pixels: Vec<u8>,
    },
    #[doc(alias = "renderDeleteTexture")]
    Delete { id: ImageId },
}

/// The triangles of a call.
#[doc(alias = "DKNVGcallType")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Contours that need the stencil buffer to find out what is inside.
    #[doc(alias = "DKNVG_FILL")]
    Fill {
        contours: Range<usize>,
        /// A triangle strip around all contours.
        bounds: Range<u32>,
    },
    /// A contour whose fan covers exactly the inside.
    #[doc(alias = "DKNVG_CONVEXFILL")]
    ConvexFill { contours: Range<usize> },
    /// The strips of the contours.
    #[doc(alias = "DKNVG_STROKE")]
    Stroke { contours: Range<usize> },
    /// Triangles with an image.
    #[doc(alias = "DKNVG_TRIANGLES")]
    Triangles { vertices: Range<u32> },
}

#[doc(alias = "DKNVGcall")]
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub shape: Shape,
    pub uniforms: Uniforms,
    pub image: Option<ImageId>,
    pub blend: Blend,
}

/// Everything that a renderer needs for one picture. The colors are multiplied with their alpha.
///
/// A renderer has to get every frame, because later frames build on its images.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub flags: Flags,
    /// The width and the height that the coordinates of the vertices are in.
    pub view: [f32; 2],
    pub images: Vec<ImageUpdate>,
    pub vertices: Vec<Vertex>,
    pub contours: Vec<Contour>,
    pub calls: Vec<Call>,
}

impl Frame {
    /// Removes everything except for the images.
    pub(crate) fn clear_calls(&mut self) {
        self.vertices.clear();
        self.contours.clear();
        self.calls.clear();
    }
}

/// What the fragment shader does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum ShaderKind {
    FillGradient = 0,
    FillImage = 1,
    Simple = 2,
    Image = 3,
}

/// The uniforms of the fragment shader, in the `std140` layout.
#[doc(alias = "DKNVGfragUniforms")]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Uniforms {
    pub(crate) scissor_matrix: [[f32; 4]; 3],
    pub(crate) paint_matrix: [[f32; 4]; 3],
    pub(crate) inner_color: [f32; 4],
    pub(crate) outer_color: [f32; 4],
    pub(crate) scissor_extent: [f32; 2],
    pub(crate) scissor_scale: [f32; 2],
    pub(crate) extent: [f32; 2],
    pub(crate) radius: f32,
    pub(crate) feather: f32,
    pub(crate) stroke_multiplier: f32,
    pub(crate) stroke_threshold: f32,
    pub(crate) texture_type: i32,
    pub(crate) kind: i32,
}

impl Uniforms {
    /// For drawing into the stencil buffer only.
    pub const STENCIL: Self = Self {
        scissor_matrix: [[0.0; 4]; 3],
        paint_matrix: [[0.0; 4]; 3],
        inner_color: [0.0; 4],
        outer_color: [0.0; 4],
        scissor_extent: [0.0; 2],
        scissor_scale: [0.0; 2],
        extent: [0.0; 2],
        radius: 0.0,
        feather: 0.0,
        stroke_multiplier: 0.0,
        stroke_threshold: -1.0,
        texture_type: 0,
        kind: ShaderKind::Simple as i32,
    };

    /// `image` is the one of the paint. It can be gone.
    pub(crate) fn new(
        paint: &Paint,
        image: Option<&ImageInfo>,
        scissor: Option<&Scissor>,
        width: f32,
        fringe: f32,
    ) -> Self {
        let (scissor_matrix, scissor_extent, scissor_scale) = match scissor {
            None => ([[0.0; 4]; 3], [1.0; 2], [1.0; 2]),
            Some(Scissor { transform, extent }) => {
                let inverse = transform.inverse().unwrap_or_default();
                let scale = transform.scales().map(|scale| scale / fringe);
                (inverse.columns(), *extent, scale)
            }
        };
        let gradient = Self {
            scissor_matrix,
            paint_matrix: [[0.0; 4]; 3],
            inner_color: paint.inner_color.premultiplied(),
            outer_color: paint.outer_color.premultiplied(),
            scissor_extent,
            scissor_scale,
            extent: paint.extent,
            radius: 0.0,
            feather: 0.0,
            stroke_multiplier: (width * 0.5 + fringe * 0.5) / fringe,
            stroke_threshold: -1.0,
            texture_type: 0,
            kind: ShaderKind::FillGradient as i32,
        };
        let matrix = |transform: Transform| transform.inverse().unwrap_or_default().columns();
        match (paint.image, image) {
            (None, _) => Self {
                paint_matrix: matrix(paint.transform),
                radius: paint.radius,
                feather: paint.feather,
                ..gradient
            },
            (Some(_), None) => gradient,
            (Some(_), Some(info)) => {
                let transform = if info.flags.contains(ImageFlags::FLIP_Y) {
                    let half = paint.extent[1] * 0.5;
                    let flip = Transform::translate(0.0, -half).multiply(
                        Transform::scale(1.0, -1.0)
                            .multiply(Transform::translate(0.0, half).multiply(paint.transform)),
                    );
                    matrix(flip)
                } else {
                    matrix(paint.transform)
                };
                let is_premultiplied = info.flags.contains(ImageFlags::PREMULTIPLIED);
                Self {
                    paint_matrix: transform,
                    texture_type: match info.format {
                        ImageFormat::Rgba if is_premultiplied => 0,
                        ImageFormat::Rgba => 1,
                        ImageFormat::Alpha => 2,
                    },
                    kind: ShaderKind::FillImage as i32,
                    ..gradient
                }
            }
        }
    }

    /// For the first step of a stroke with the stencil buffer: only its opaque part.
    #[must_use]
    pub fn opaque_part(self) -> Self {
        Self {
            stroke_threshold: 1.0 - 0.5 / 255.0,
            ..self
        }
    }

    /// For triangles with texture coordinates.
    #[must_use]
    pub(crate) fn triangles(self) -> Self {
        Self {
            kind: ShaderKind::Image as i32,
            ..self
        }
    }
}
