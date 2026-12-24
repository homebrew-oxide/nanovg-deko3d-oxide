// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

//! The texture with the pixels of the glyphs.

use alloc::vec;
use alloc::vec::Vec;

use crate::atlas::Atlas;
use crate::blur::blur;

/// The corner of the screen where both coordinates are 0.
#[doc(alias = "FONSflags")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    #[doc(alias = "FONS_ZERO_TOPLEFT")]
    TopLeft = 1,
    #[doc(alias = "FONS_ZERO_BOTTOMLEFT")]
    BottomLeft = 2,
}

/// A part of the texture, in pixels. `right` and `bottom` are not in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Area {
    pub(crate) fn new([x, y]: [i32; 2], width: i32, height: i32) -> Self {
        Self {
            left: x as u32,
            top: y as u32,
            right: (x + width) as u32,
            bottom: (y + height) as u32,
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Texture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    pub atlas: Atlas,
    /// What changed since the program asked.
    pub changes: Option<Area>,
}

impl Texture {
    pub fn new(width: u32, height: u32) -> Self {
        let mut texture = Self {
            width: width as usize,
            height: height as usize,
            pixels: vec![0; width as usize * height as usize],
            atlas: Atlas::new(width as i32, height as i32),
            changes: None,
        };
        // An opaque area in the corner, for areas without a glyph.
        if let Some(place) = texture.atlas.add(2, 2) {
            texture.write(place, 2, &[0xff; 4]);
            texture.mark(Area::new(place, 2, 2));
        }
        texture
    }

    pub fn expand(&mut self, width: u32, height: u32) {
        let mut pixels = vec![0; width as usize * height as usize];
        let rows = pixels.chunks_exact_mut(width as usize);
        for (new, old) in rows.zip(self.pixels.chunks_exact(self.width)) {
            new[..self.width].copy_from_slice(old);
        }
        self.pixels = pixels;
        self.atlas.expand(width as i32, height as i32);
        let used = self.atlas.nodes.iter().map(|node| node.y).max();
        self.changes = Some(Area::new([0, 0], self.width as i32, used.unwrap_or(0)));
        self.width = width as usize;
        self.height = height as usize;
    }

    fn mark(&mut self, area: Area) {
        self.changes = Some(self.changes.map_or(area, |changes| changes.union(area)));
    }

    fn write(&mut self, [x, y]: [i32; 2], width: usize, pixels: &[u8]) {
        if width == 0 {
            return;
        }
        let rows = self.pixels[y as usize * self.width..].chunks_exact_mut(self.width);
        for (row, pixels) in rows.zip(pixels.chunks_exact(width)) {
            row[x as usize..][..width].copy_from_slice(pixels);
        }
    }

    /// Finds a place for a glyph with free pixels around it. `coverage` makes its pixels.
    pub fn add_glyph(
        &mut self,
        [width, height]: [i32; 2],
        padding: i32,
        blur_radius: i16,
        coverage: impl FnOnce() -> Vec<u8>,
    ) -> Option<[i32; 2]> {
        let (outer_width, outer_height) = (width + padding * 2, height + padding * 2);
        let place = self.atlas.add(outer_width, outer_height)?;
        let [x, y] = place;
        self.write([x + padding, y + padding], width as usize, &coverage());
        if blur_radius > 0 {
            blur(
                &mut self.pixels[y as usize * self.width + x as usize..],
                outer_width as usize,
                outer_height as usize,
                self.width,
                blur_radius,
            );
        }
        self.mark(Area::new(place, outer_width, outer_height));
        Some(place)
    }
}
