// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

//! Places the glyphs of a text, and keeps their pixels in a texture. This is a rewrite of
//! [fontstash] and not the original software.
//!
//! A [`FontStash`] has the fonts, the settings for the text, and the texture. There are two ways to
//! draw with it:
//!
//! - [`FontStash::draw_text`] gives triangles and changes of the texture to a [`Renderer`].
//! - A [`TextIter`] returns one [`Quad`] after the other. The program looks for changes of the
//!   texture with [`FontStash::take_changes`].
//!
//! [fontstash]: https://github.com/memononen/fontstash

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod atlas;
mod blur;
mod draw;
mod stash;
mod text;
mod texture;

pub use draw::{AtlasChange, Renderer, VERTEX_BATCH, Vertex};
pub use stash::{Align, FontId, FontStash, HorizontalAlign, MAX_STATES, StateError, VerticalAlign};
pub use stb_truetype::FaceParsingError;
pub use text::{GlyphBitmap, GlyphError, Quad, TextBounds, TextIter, VerticalMetrics};
pub use texture::{Area, Origin};
