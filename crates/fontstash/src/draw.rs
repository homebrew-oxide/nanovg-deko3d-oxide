// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

//! Drawing with a renderer.

use alloc::vec::Vec;

use crate::stash::FontStash;
use crate::text::{GlyphBitmap, GlyphError, Quad};
use crate::texture::Area;

/// A renderer gets at most this many vertices at once.
#[doc(alias = "FONS_VERTEX_COUNT")]
pub const VERTEX_BATCH: usize = 1024;

/// A corner of a triangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Vertex {
    pub position: [f32; 2],
    /// From 0 to 1.
    pub texture: [f32; 2],
    /// From [`FontStash::set_color`].
    pub color: u32,
}

/// What to do when the texture has no room for another glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtlasChange {
    /// Make the texture larger, as with [`FontStash::expand_atlas`].
    Expand { width: u32, height: u32 },
    /// Go on with an empty texture, as with [`FontStash::reset_atlas`].
    Reset { width: u32, height: u32 },
}

/// Draws triangles with the texture of a [`FontStash`].
#[doc(alias = "FONSparams")]
pub trait Renderer {
    /// Copies a part of the texture. `pixels` are the ones of the whole texture.
    #[doc(alias = "renderUpdate")]
    fn update(&mut self, area: Area, pixels: &[u8]);

    /// Draws triangles. Every three vertices are one.
    #[doc(alias = "renderDraw")]
    fn draw(&mut self, vertices: &[Vertex]);

    /// There is no room in the texture. Without a change, the glyph is left out.
    ///
    /// The vertices so far are drawn before the change.
    fn atlas_full(&mut self, _width: u32, _height: u32) -> Option<AtlasChange> {
        None
    }

    /// The texture gets a new size. If this returns `false`, the change does not happen.
    #[doc(alias = "renderResize")]
    fn resize(&mut self, _width: u32, _height: u32) -> bool {
        false
    }
}

/// Vertices that the renderer does not have yet.
#[derive(Debug, Default)]
struct Batch(Vec<Vertex>);

impl Batch {
    fn flush(&mut self, stash: &mut FontStash<'_>, renderer: &mut impl Renderer) {
        if let Some(area) = stash.take_changes() {
            renderer.update(area, stash.texture_data());
        }
        if !self.0.is_empty() {
            renderer.draw(&self.0);
            self.0.clear();
        }
    }

    fn add(
        &mut self,
        stash: &mut FontStash<'_>,
        renderer: &mut impl Renderer,
        quad: &Quad,
        color: u32,
    ) {
        if self.0.len() + 6 > VERTEX_BATCH {
            self.flush(stash, renderer);
        }
        let vertex = |x, y, s, t| Vertex {
            position: [x, y],
            texture: [s, t],
            color,
        };
        let upper_left = vertex(quad.x0, quad.y0, quad.s0, quad.t0);
        let upper_right = vertex(quad.x1, quad.y0, quad.s1, quad.t0);
        let lower_left = vertex(quad.x0, quad.y1, quad.s0, quad.t1);
        let lower_right = vertex(quad.x1, quad.y1, quad.s1, quad.t1);
        self.0.extend([
            upper_left,
            lower_right,
            upper_right,
            upper_left,
            lower_left,
            lower_right,
        ]);
    }
}

impl FontStash<'_> {
    /// Draws a text with the current settings. Returns the position after it.
    #[doc(alias = "fonsDrawText")]
    pub fn draw_text(&mut self, renderer: &mut impl Renderer, x: f32, y: f32, text: &str) -> f32 {
        let color = self.state().color;
        let Some(mut iter) = self.text_iter(x, y, text, GlyphBitmap::Required) else {
            return x;
        };
        let mut batch = Batch::default();
        let mut before = iter;
        while let Some(mut glyph) = iter.advance(self) {
            if glyph == Err(GlyphError::AtlasFull) && self.change_atlas(renderer, &mut batch) {
                iter = before;
                glyph = iter.advance(self).expect("the character is still there");
            }
            if let Ok(quad) = glyph {
                batch.add(self, renderer, &quad, color);
            }
            before = iter;
        }
        batch.flush(self, renderer);
        iter.next_x
    }

    fn change_atlas(&mut self, renderer: &mut impl Renderer, batch: &mut Batch) -> bool {
        let [width, height] = self.atlas_size();
        let Some(change) = renderer.atlas_full(width, height) else {
            return false;
        };
        batch.flush(self, renderer);
        match change {
            AtlasChange::Expand {
                width: new_width,
                height: new_height,
            } => {
                let (width, height) = (width.max(new_width), height.max(new_height));
                let is_done = renderer.resize(width, height);
                if is_done {
                    self.expand_atlas(width, height);
                }
                is_done
            }
            AtlasChange::Reset { width, height } => {
                let is_done = renderer.resize(width, height);
                if is_done {
                    self.reset_atlas(width, height);
                }
                is_done
            }
        }
    }

    /// Draws the texture, and red lines where glyphs have taken the room above.
    #[doc(alias = "fonsDrawDebug")]
    pub fn draw_debug(&mut self, renderer: &mut impl Renderer, x: f32, y: f32) {
        const BACKGROUND: u32 = 0x0fff_ffff;
        const WHITE: u32 = 0xffff_ffff;
        const RED: u32 = 0xc000_00ff;
        let mut batch = Batch::default();
        let [width, height] = self.atlas_size().map(|size| size as f32);
        // The opaque pixels in the corner.
        let (s, t) = (1.0 / width, 1.0 / height);
        let area = |x0, y0, x1, y1| Quad {
            x0,
            y0,
            s0: s,
            t0: t,
            x1,
            y1,
            s1: s,
            t1: t,
        };
        let whole = area(x, y, x + width, y + height);
        batch.add(self, renderer, &whole, BACKGROUND);
        let texture = Quad {
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            ..whole
        };
        batch.add(self, renderer, &texture, WHITE);
        for index in 0..self.texture.atlas.nodes.len() {
            let node = self.texture.atlas.nodes[index];
            let (x0, y0) = (x + node.x as f32, y + node.y as f32);
            let line = area(x0, y0, x0 + node.width as f32, y0 + 1.0);
            batch.add(self, renderer, &line, RED);
        }
        batch.flush(self, renderer);
    }
}
