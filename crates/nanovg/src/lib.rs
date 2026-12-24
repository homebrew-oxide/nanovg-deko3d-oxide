// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! Vector graphics with smooth edges, and text. This is a rewrite of [NanoVG] and not the original
//! software.
//!
//! A [`Context`] has functions like the canvas of HTML. It turns the calls into a [`Frame`] with
//! triangles, uniforms and images. A renderer draws the frame, and there is one for deko3d in the
//! crate `nanovg-dk`.
//!
//! ```
//! use nanovg::{Color, Context, Flags, Paint};
//!
//! let mut context = Context::new(Flags::ANTIALIAS | Flags::STENCIL_STROKES);
//! context.begin_frame(1280.0, 720.0, 1.0);
//!
//! context.begin_path();
//! context.rounded_rect(100.0, 100.0, 300.0, 200.0, 16.0);
//! context.fill_paint(Paint::linear_gradient(
//!     [100.0, 100.0],
//!     [100.0, 300.0],
//!     Color::rgb(255, 192, 0),
//!     Color::rgb(192, 64, 0),
//! ));
//! context.fill();
//! context.stroke_color(Color::rgba(0, 0, 0, 128));
//! context.stroke_width(3.0);
//! context.stroke();
//!
//! let frame = context.end_frame();
//! assert_eq!(frame.calls.len(), 2);
//! ```
//!
//! [NanoVG]: https://github.com/memononen/nanovg

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod color;
mod context;
mod frame;
mod paint;
mod path;
#[cfg(feature = "software")]
mod software;
mod text;
mod transform;

pub use color::Color;
pub use context::{Context, MAX_STATES};
pub use fontstash::{Align, FontId, HorizontalAlign, TextBounds, VerticalAlign, VerticalMetrics};
pub use frame::{
    Call, Flags, Frame, ImageFlags, ImageFormat, ImageId, ImageInfo, ImageUpdate, Shape, Uniforms,
};
pub use paint::{Blend, BlendFactor, CompositeOperation, Paint};
pub use path::{Contour, LineCap, LineJoin, Vertex, Winding};
#[cfg(feature = "software")]
pub use software::Picture;
pub use text::{GlyphPosition, TextRow};
pub use transform::Transform;
