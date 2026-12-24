// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

//! Where the glyphs of a text are.

use libm::floorf;

use crate::stash::{FontId, FontStash, HorizontalAlign, StashFont, State, Style, VerticalAlign};
use crate::texture::Origin;

/// Whether the pixels of a glyph have to be in the texture.
#[doc(alias = "FONSglyphBitmap")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphBitmap {
    /// For measuring. The texture coordinates mean nothing.
    #[doc(alias = "FONS_GLYPH_BITMAP_OPTIONAL")]
    Optional = 1,
    /// For drawing.
    #[doc(alias = "FONS_GLYPH_BITMAP_REQUIRED")]
    Required = 2,
}

/// Why there is no glyph for a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphError {
    /// The texture has no room for another glyph.
    #[doc(alias = "FONS_ATLAS_FULL")]
    AtlasFull,
    /// The font has less than 0.2 pixels.
    TooSmall,
}

impl core::fmt::Display for GlyphError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::AtlasFull => "the texture has no room for the glyph",
            Self::TooSmall => "the size of the font is too small",
        })
    }
}

impl core::error::Error for GlyphError {}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
    pub index: u16,
    /// In tenths of a pixel.
    pub advance: i16,
    /// From the position on the baseline to the upper left corner, with the free pixels around.
    pub offset: [i32; 2],
    pub size: [i32; 2],
    /// Where it is in the texture.
    pub place: Option<[i32; 2]>,
}

/// A glyph on the screen and in the texture. The first corner is the upper left one.
#[doc(alias = "FONSquad")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quad {
    pub x0: f32,
    pub y0: f32,
    pub s0: f32,
    pub t0: f32,
    pub x1: f32,
    pub y1: f32,
    pub s1: f32,
    pub t1: f32,
}

/// How large a text is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextBounds {
    /// From the start of the text to the position for more text.
    pub advance: f32,
    /// The smallest x and y, and the largest x and y.
    pub bounds: [f32; 4],
}

/// The height of a line in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VerticalMetrics {
    pub ascender: f32,
    /// Negative below the baseline.
    pub descender: f32,
    pub line_height: f32,
}

/// Goes from one glyph of a text to the next.
///
/// It is a plain value. A copy from before a glyph returns the glyph again.
#[doc(alias = "FONStextIter")]
#[derive(Clone, Copy, Debug)]
pub struct TextIter<'t> {
    text: &'t str,
    /// The position of the last glyph.
    pub x: f32,
    pub y: f32,
    /// The position after the last glyph.
    pub next_x: f32,
    pub next_y: f32,
    /// The character of the last glyph.
    pub character: char,
    /// Where the character starts in the text, in bytes.
    pub start: usize,
    /// Where the next character starts.
    pub next: usize,
    font: FontId,
    style: Style,
    /// From units of the font to pixels.
    scale: f32,
    spacing: f32,
    previous: Option<u16>,
    bitmap: GlyphBitmap,
}

impl TextIter<'_> {
    /// Moves over one character. Returns `None` at the end of the text.
    ///
    /// There is no quad when the glyph has an error, and the position does not change. The text
    /// goes on with the next character.
    #[doc(alias = "fonsTextIterNext")]
    pub fn advance(&mut self, stash: &mut FontStash<'_>) -> Option<Result<Quad, GlyphError>> {
        self.start = self.next;
        self.character = self.text[self.next..].chars().next()?;
        self.next += self.character.len_utf8();
        (self.x, self.y) = (self.next_x, self.next_y);
        let glyph = stash.glyph(self.font, self.character, self.style, self.bitmap);
        let kerned = self.previous.take();
        Some(glyph.map(|glyph| {
            let font = stash.font(self.font);
            if let Some(previous) = kerned {
                let kerning = f32::from(font.file.kerning(previous, glyph.index)) * self.scale;
                self.next_x += (kerning + self.spacing + 0.5) as i32 as f32;
            }
            self.previous = Some(glyph.index);
            let quad = stash.quad(&glyph, self.next_x, self.next_y);
            self.next_x += (f32::from(glyph.advance) / 10.0 + 0.5) as i32 as f32;
            quad
        }))
    }
}

impl StashFont<'_> {
    /// The height of the text above the position, in direction of the screen.
    fn vertical_offset(&self, align: VerticalAlign, size: i16, origin: Origin) -> f32 {
        let part = match align {
            VerticalAlign::Top => self.ascender,
            VerticalAlign::Middle => (self.ascender + self.descender) / 2.0,
            VerticalAlign::Baseline => return 0.0,
            VerticalAlign::Bottom => self.descender,
        };
        let part = match origin {
            Origin::TopLeft => part,
            Origin::BottomLeft => -part,
        };
        part * f32::from(size) / 10.0
    }
}

impl FontStash<'_> {
    fn quad(&self, glyph: &Glyph, x: f32, y: f32) -> Quad {
        // One free pixel around the glyph belongs to the quad.
        let [left, top] = glyph.offset.map(|offset| (offset + 1) as f32);
        // Without pixels, the place is outside of the texture.
        let place = glyph.place.unwrap_or([-1; 2]).map(|start| start + 1);
        let [s0, t0] = place.map(|start| start as f32);
        let s1 = (place[0] + glyph.size[0] - 2) as f32;
        let t1 = (place[1] + glyph.size[1] - 2) as f32;
        let x0 = floorf(x + left);
        let (y0, y1) = match self.origin {
            Origin::TopLeft => {
                let y0 = floorf(y + top);
                (y0, y0 + t1 - t0)
            }
            Origin::BottomLeft => {
                let y0 = floorf(y - top);
                (y0, y0 - t1 + t0)
            }
        };
        let [width, height] = self.atlas_size().map(|size| 1.0 / size as f32);
        Quad {
            x0,
            y0,
            s0: s0 * width,
            t0: t0 * height,
            x1: x0 + s1 - s0,
            y1,
            s1: s1 * width,
            t1: t1 * height,
        }
    }

    /// Goes through the glyphs of a text, with the current settings. Returns `None` when the
    /// stash does not have the font.
    #[doc(alias = "fonsTextIterInit")]
    pub fn text_iter<'t>(
        &mut self,
        x: f32,
        y: f32,
        text: &'t str,
        bitmap: GlyphBitmap,
    ) -> Option<TextIter<'t>> {
        let align = self.state().align.horizontal;
        let mut iter = self.unaligned_iter(x, y, text, bitmap)?;
        if align != HorizontalAlign::Left {
            let advance = self.text_bounds(x, y, text).advance;
            iter.x -= match align {
                HorizontalAlign::Center => advance * 0.5,
                _ => advance,
            };
            iter.next_x = iter.x;
        }
        Some(iter)
    }

    /// The text starts at `x`.
    fn unaligned_iter<'t>(
        &self,
        x: f32,
        y: f32,
        text: &'t str,
        bitmap: GlyphBitmap,
    ) -> Option<TextIter<'t>> {
        let state = self.state();
        let style = state.style();
        let font = self.current_font()?;
        let y = y + font.vertical_offset(state.align.vertical, style.size, self.origin);
        Some(TextIter {
            text,
            x,
            y,
            next_x: x,
            next_y: y,
            character: '\0',
            start: 0,
            next: 0,
            font: state.font,
            style,
            scale: font.file.scale_for_em(style.pixels()),
            spacing: state.spacing,
            previous: None,
            bitmap,
        })
    }

    /// Measures a text. Everything is 0 when the stash does not have the font.
    #[doc(alias = "fonsTextBounds")]
    pub fn text_bounds(&mut self, x: f32, y: f32, text: &str) -> TextBounds {
        let Some(mut iter) = self.unaligned_iter(x, y, text, GlyphBitmap::Optional) else {
            return TextBounds::default();
        };
        let mut bounds = [x, iter.y, x, iter.y];
        while let Some(glyph) = iter.advance(self) {
            let Ok(quad) = glyph else { continue };
            let (top, bottom) = match self.origin {
                Origin::TopLeft => (quad.y0, quad.y1),
                Origin::BottomLeft => (quad.y1, quad.y0),
            };
            bounds = [
                bounds[0].min(quad.x0),
                bounds[1].min(top),
                bounds[2].max(quad.x1),
                bounds[3].max(bottom),
            ];
        }
        let advance = iter.next_x - x;
        let offset = match self.state().align.horizontal {
            HorizontalAlign::Left => 0.0,
            HorizontalAlign::Center => advance * 0.5,
            HorizontalAlign::Right => advance,
        };
        bounds[0] -= offset;
        bounds[2] -= offset;
        TextBounds { advance, bounds }
    }

    /// The smallest and the largest y of a line of text at `y`. `None` when the stash does not
    /// have the font.
    #[doc(alias = "fonsLineBounds")]
    pub fn line_bounds(&self, y: f32) -> Option<[f32; 2]> {
        let state @ State { align, .. } = self.state();
        let size = state.style().size;
        let font = self.current_font()?;
        let y = y + font.vertical_offset(align.vertical, size, self.origin);
        let size = f32::from(size);
        let height = font.line_height * size / 10.0;
        let low = match self.origin {
            Origin::TopLeft => y - font.ascender * size / 10.0,
            Origin::BottomLeft => y + font.descender * size / 10.0,
        };
        Some([low, low + height])
    }

    /// Returns `None` when the stash does not have the font.
    #[doc(alias = "fonsVertMetrics")]
    pub fn vertical_metrics(&self) -> Option<VerticalMetrics> {
        let size = f32::from(self.state().style().size);
        let font = self.current_font()?;
        Some(VerticalMetrics {
            ascender: font.ascender * size / 10.0,
            descender: font.descender * size / 10.0,
            line_height: font.line_height * size / 10.0,
        })
    }
}
