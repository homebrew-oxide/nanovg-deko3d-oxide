// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! Text.

use alloc::borrow::Cow;

use fontstash::{
    Align, FontId, GlyphBitmap, GlyphError, HorizontalAlign, Quad, TextBounds, VerticalMetrics,
};
use stb_truetype::FaceParsingError;

use crate::context::{MAX_FONT_IMAGE_SIZE, MAX_FONT_IMAGES};
use crate::frame::ImageUpdate;
use crate::{Context, Vertex};

/// Where a glyph of a text is.
#[doc(alias = "NVGglyphPosition")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphPosition {
    /// Where the character starts in the text, in bytes.
    pub start: usize,
    /// The position that the next glyph is relative to.
    pub x: f32,
    /// The left side of the visible part.
    pub min_x: f32,
    /// The right side of the visible part.
    pub max_x: f32,
}

/// A line of a text that was broken to fit in a width.
#[doc(alias = "NVGtextRow")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextRow<'t> {
    /// The text without the space at the start and at the end.
    pub text: &'t str,
    /// The text of the rows after this one. It can start with space.
    pub rest: &'t str,
    /// The width for aligning the row.
    pub width: f32,
    /// The visible part, relative to the start of the row. It can be a bit larger than the width.
    pub min_x: f32,
    pub max_x: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Space,
    NewLine,
    Character,
    /// A line can break before and after it.
    Ideograph,
}

impl Kind {
    fn new(character: char, previous: Option<char>) -> Self {
        match character {
            '\t' | '\x0b' | '\x0c' | ' ' | '\u{a0}' => Self::Space,
            '\n' if previous == Some('\r') => Self::Space,
            '\r' if previous == Some('\n') => Self::Space,
            '\n' | '\r' | '\u{85}' => Self::NewLine,
            '\u{4e00}'..='\u{9fff}'
            | '\u{3000}'..='\u{30ff}'
            | '\u{ff00}'..='\u{ffef}'
            | '\u{1100}'..='\u{11ff}'
            | '\u{3130}'..='\u{318f}'
            | '\u{ac00}'..='\u{d7af}' => Self::Ideograph,
            _ => Self::Character,
        }
    }

    fn is_visible(self) -> bool {
        matches!(self, Self::Character | Self::Ideograph)
    }
}

/// The row that [`Context::text_break_lines`] is at. The positions are in pixels of the font.
#[derive(Clone, Copy, Debug)]
struct Row {
    start: usize,
    start_x: f32,
    /// After the last visible character.
    end: usize,
    width: f32,
    min_x: f32,
    max_x: f32,
    /// The last word.
    word: usize,
    word_x: f32,
    word_min_x: f32,
    /// The end of the last word that is complete, if it is not the start of the row.
    break_end: usize,
    break_width: f32,
    break_max_x: f32,
}

impl<'f> Context<'f> {
    /// Adds a font from a file. Returns `None` if there is no such file, or no font in it.
    #[cfg(target_os = "horizon")]
    #[doc(alias = "nvgCreateFont")]
    pub fn create_font(&mut self, name: &str, path: &str) -> Option<FontId> {
        self.create_font_at_index(name, path, 0)
    }

    /// Adds a font from a collection.
    #[cfg(target_os = "horizon")]
    #[doc(alias = "nvgCreateFontAtIndex")]
    pub fn create_font_at_index(&mut self, name: &str, path: &str, index: u32) -> Option<FontId> {
        self.fonts.add_font(name, path, index)
    }

    /// Adds a font from the content of a file, which the context can own or borrow.
    #[doc(alias = "nvgCreateFontMem")]
    pub fn create_font_mem(
        &mut self,
        name: &str,
        data: impl Into<Cow<'f, [u8]>>,
    ) -> Result<FontId, FaceParsingError> {
        self.create_font_mem_at_index(name, data, 0)
    }

    /// Adds a font from the content of a collection.
    #[doc(alias = "nvgCreateFontMemAtIndex")]
    pub fn create_font_mem_at_index(
        &mut self,
        name: &str,
        data: impl Into<Cow<'f, [u8]>>,
        index: u32,
    ) -> Result<FontId, FaceParsingError> {
        self.fonts.add_font_mem(name, data, index)
    }

    #[doc(alias = "nvgFindFont")]
    pub fn find_font(&self, name: &str) -> Option<FontId> {
        self.fonts.font_by_name(name)
    }

    /// Takes characters that `base` does not have from `fallback`. A font can have more than one.
    #[doc(alias = "nvgAddFallbackFontId")]
    pub fn add_fallback_font_id(&mut self, base: FontId, fallback: FontId) {
        self.fonts.add_fallback_font(base, fallback);
    }

    /// Like [`add_fallback_font_id`](Self::add_fallback_font_id). Returns `false` if a font does
    /// not exist.
    #[doc(alias = "nvgAddFallbackFont")]
    pub fn add_fallback_font(&mut self, base: &str, fallback: &str) -> bool {
        let fonts = self.find_font(base).zip(self.find_font(fallback));
        if let Some((base, fallback)) = fonts {
            self.add_fallback_font_id(base, fallback);
        }
        fonts.is_some()
    }

    #[doc(alias = "nvgResetFallbackFontsId")]
    pub fn reset_fallback_fonts_id(&mut self, base: FontId) {
        self.fonts.reset_fallback_fonts(base);
    }

    /// Does nothing if the font does not exist.
    #[doc(alias = "nvgResetFallbackFonts")]
    pub fn reset_fallback_fonts(&mut self, base: &str) {
        if let Some(base) = self.find_font(base) {
            self.reset_fallback_fonts_id(base);
        }
    }

    /// The size of the text. It is the height of a line without the gap between lines.
    #[doc(alias = "nvgFontSize")]
    pub fn font_size(&mut self, size: f32) {
        self.state_mut().font_size = size;
    }

    /// Blurs the text, for shadows.
    #[doc(alias = "nvgFontBlur")]
    pub fn font_blur(&mut self, blur: f32) {
        self.state_mut().font_blur = blur;
    }

    /// Adds space between the glyphs.
    #[doc(alias = "nvgTextLetterSpacing")]
    pub fn text_letter_spacing(&mut self, spacing: f32) {
        self.state_mut().letter_spacing = spacing;
    }

    /// The distance between the rows of a text box, relative to the one of the font.
    #[doc(alias = "nvgTextLineHeight")]
    pub fn text_line_height(&mut self, height: f32) {
        self.state_mut().line_height = height;
    }

    #[doc(alias = "nvgTextAlign")]
    pub fn text_align(&mut self, align: impl Into<Align>) {
        self.state_mut().text_align = align.into();
    }

    #[doc(alias = "nvgFontFaceId")]
    pub fn font_face_id(&mut self, font: FontId) {
        self.state_mut().font = Some(font);
    }

    /// Selects a font by its name. If it does not exist, there is no text until another one is
    /// selected.
    #[doc(alias = "nvgFontFace")]
    pub fn font_face(&mut self, name: &str) {
        self.state_mut().font = self.find_font(name);
    }

    /// Gives the settings for the text to the fonts. Returns the scale from the coordinates to
    /// pixels, or `None` without a font.
    fn prepare_text(&mut self) -> Option<f32> {
        let state = self.state();
        let font = state.font?;
        let steps = (state.transform.average_scale() / 0.01 + 0.5) as i32;
        let scale = (steps as f32 * 0.01).min(4.0) * self.pixel_ratio;
        let (size, spacing) = (state.font_size * scale, state.letter_spacing * scale);
        let (blur, align) = (state.font_blur * scale, state.text_align);
        self.fonts.set_size(size);
        self.fonts.set_spacing(spacing);
        self.fonts.set_blur(blur);
        self.fonts.set_align(align);
        self.fonts.set_font(font);
        Some(scale)
    }

    /// Adds the new glyphs to the image.
    pub(crate) fn flush_font_image(&mut self) {
        if let Some(area) = self.fonts.take_changes() {
            let width = self.fonts.atlas_size()[0] as usize;
            let bytes = area.top as usize * width..area.bottom as usize * width;
            self.frame.images.push(ImageUpdate::Write {
                id: self.font_images[self.font_image],
                rows: area.top..area.bottom,
                pixels: self.fonts.texture_data()[bytes].into(),
            });
        }
    }

    /// Goes on with the next image when there is no room for more glyphs. Returns `false` if all
    /// of them are full.
    fn next_font_image(&mut self) -> bool {
        self.flush_font_image();
        let next = self.font_image + 1;
        if next >= MAX_FONT_IMAGES {
            return false;
        }
        let existing = self.font_images.get(next);
        let [width, height] = match existing.and_then(|&image| self.image_size(image)) {
            Some(size) => size,
            None => {
                let [mut width, mut height] = self.fonts.atlas_size();
                if width > height {
                    height *= 2;
                } else {
                    width *= 2;
                }
                if width.max(height) > MAX_FONT_IMAGE_SIZE {
                    (width, height) = (MAX_FONT_IMAGE_SIZE, MAX_FONT_IMAGE_SIZE);
                }
                let image = self.create_font_image(width, height);
                self.font_images.push(image);
                [width, height]
            }
        };
        self.font_image = next;
        self.fonts.reset_atlas(width, height);
        true
    }

    /// Draws a line of text with the paint for fills. Returns the position for more text.
    #[doc(alias = "nvgText")]
    pub fn text(&mut self, x: f32, y: f32, text: &str) -> f32 {
        let Some(scale) = self.prepare_text() else {
            return x;
        };
        let (scaled_x, scaled_y) = (x * scale, y * scale);
        let iter = self
            .fonts
            .text_iter(scaled_x, scaled_y, text, GlyphBitmap::Required);
        let Some(mut iter) = iter else {
            return x;
        };
        let transform = self.state().transform;
        let inverse_scale = 1.0 / scale;
        let mut start = self.frame.vertices.len() as u32;
        loop {
            let previous = iter;
            let mut glyph = iter.advance(&mut self.fonts);
            if glyph == Some(Err(GlyphError::AtlasFull)) {
                let end = self.frame.vertices.len() as u32;
                self.draw_glyphs(start..end);
                start = end;
                if !self.next_font_image() {
                    break;
                }
                iter = previous;
                glyph = iter.advance(&mut self.fonts);
            }
            let quad = match glyph {
                Some(Ok(quad)) => quad,
                Some(Err(GlyphError::TooSmall)) => continue,
                Some(Err(GlyphError::AtlasFull)) | None => break,
            };
            let corner = |x: f32, y: f32, u: f32, v: f32| {
                let [x, y] = transform.point(x * inverse_scale, y * inverse_scale);
                Vertex::new(x, y, u, v)
            };
            let upper_left = corner(quad.x0, quad.y0, quad.s0, quad.t0);
            let upper_right = corner(quad.x1, quad.y0, quad.s1, quad.t0);
            let lower_right = corner(quad.x1, quad.y1, quad.s1, quad.t1);
            let lower_left = corner(quad.x0, quad.y1, quad.s0, quad.t1);
            self.frame.vertices.extend([
                upper_left,
                lower_right,
                upper_right,
                upper_left,
                lower_left,
                lower_right,
            ]);
        }
        self.flush_font_image();
        self.draw_glyphs(start..self.frame.vertices.len() as u32);
        iter.next_x / scale
    }

    /// Draws a text in rows that are at most as wide as `width`, if the words are not longer.
    ///
    /// `x` is the left side of the box, also for text on the right side, and `y` is the position
    /// of the first row.
    #[doc(alias = "nvgTextBox")]
    pub fn text_box(&mut self, x: f32, y: f32, width: f32, text: &str) {
        self.for_each_row(x, y, width, text, |context, row, x, y| {
            context.text(x, y, row.text);
        });
    }

    /// Calls `f` with every row and its position. The text is aligned to the left then.
    fn for_each_row(
        &mut self,
        x: f32,
        mut y: f32,
        width: f32,
        mut text: &str,
        mut f: impl FnMut(&mut Self, &TextRow<'_>, f32, f32),
    ) {
        let align = self.state().text_align;
        let line_height = self.text_metrics().line_height * self.state().line_height;
        self.state_mut().text_align.horizontal = HorizontalAlign::Left;
        let mut buffer = [TextRow::default(); 2];
        loop {
            let rows = self.text_break_lines(text, width, &mut buffer);
            let Some(last) = rows.last() else {
                break;
            };
            for row in rows {
                let x = match align.horizontal {
                    HorizontalAlign::Left => x,
                    HorizontalAlign::Center => x + width * 0.5 - row.width * 0.5,
                    HorizontalAlign::Right => x + width - row.width,
                };
                f(self, row, x, y);
                y += line_height;
            }
            text = last.rest;
        }
        self.state_mut().text_align = align;
    }

    /// Measures a line of text. The bounds are as high as a line of the font, for any text.
    #[doc(alias = "nvgTextBounds")]
    pub fn text_bounds(&mut self, x: f32, y: f32, text: &str) -> TextBounds {
        let Some(scale) = self.prepare_text() else {
            return TextBounds::default();
        };
        let TextBounds {
            advance,
            bounds: [min_x, _, max_x, _],
        } = self.fonts.text_bounds(x * scale, y * scale, text);
        let [min_y, max_y] = self.fonts.line_bounds(y * scale).unwrap_or_default();
        let inverse_scale = 1.0 / scale;
        TextBounds {
            advance: advance * inverse_scale,
            bounds: [min_x, min_y, max_x, max_y].map(|value| value * inverse_scale),
        }
    }

    /// Measures what [`text_box`](Self::text_box) draws. Returns the smallest x and y, and the
    /// largest x and y.
    #[doc(alias = "nvgTextBoxBounds")]
    pub fn text_box_bounds(&mut self, x: f32, y: f32, width: f32, text: &str) -> [f32; 4] {
        let Some(scale) = self.prepare_text() else {
            return [0.0; 4];
        };
        let inverse_scale = 1.0 / scale;
        let line_bounds = self.fonts.line_bounds(0.0).unwrap_or_default();
        let [line_min_y, line_max_y] = line_bounds.map(|y| y * inverse_scale);
        let mut bounds = [x, y, x, y];
        self.for_each_row(x, y, width, text, |_, row, x, y| {
            bounds = [
                bounds[0].min(x + row.min_x),
                bounds[1].min(y + line_min_y),
                bounds[2].max(x + row.max_x),
                bounds[3].max(y + line_max_y),
            ];
        });
        bounds
    }

    /// Finds where the glyphs of a text are. Returns the part of `positions` that it used. If the
    /// text has more glyphs, the rest is missing.
    #[doc(alias = "nvgTextGlyphPositions")]
    pub fn text_glyph_positions<'p>(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        positions: &'p mut [GlyphPosition],
    ) -> &'p [GlyphPosition] {
        let Some(scale) = self.prepare_text() else {
            return &[];
        };
        let (scaled_x, scaled_y) = (x * scale, y * scale);
        let iter = self
            .fonts
            .text_iter(scaled_x, scaled_y, text, GlyphBitmap::Optional);
        let Some(mut iter) = iter else {
            return &[];
        };
        let inverse_scale = 1.0 / scale;
        let mut count = 0;
        for position in &mut *positions {
            let Some(glyph) = iter.advance(&mut self.fonts) else {
                break;
            };
            let (min_x, max_x) = visible(glyph, iter.x, iter.next_x);
            *position = GlyphPosition {
                start: iter.start,
                x: iter.x * inverse_scale,
                min_x: iter.x.min(min_x) * inverse_scale,
                max_x: iter.next_x.max(max_x) * inverse_scale,
            };
            count += 1;
        }
        &positions[..count]
    }

    /// The height of a line. Everything is 0 without a font.
    #[doc(alias = "nvgTextMetrics")]
    pub fn text_metrics(&mut self) -> VerticalMetrics {
        let scale = self.prepare_text();
        let Some((scale, metrics)) = scale.zip(self.fonts.vertical_metrics()) else {
            return VerticalMetrics::default();
        };
        let inverse_scale = 1.0 / scale;
        VerticalMetrics {
            ascender: metrics.ascender * inverse_scale,
            descender: metrics.descender * inverse_scale,
            line_height: metrics.line_height * inverse_scale,
        }
    }

    /// Breaks a text into rows that are at most as wide as `width`. Words that are longer are
    /// broken, too. Space at the start of a row is left out.
    ///
    /// Returns the part of `rows` that it used, which is empty for a text without a word. Call it
    /// again with [`TextRow::rest`] of the last one for more.
    #[doc(alias = "nvgTextBreakLines")]
    pub fn text_break_lines<'t, 'r>(
        &mut self,
        text: &'t str,
        width: f32,
        rows: &'r mut [TextRow<'t>],
    ) -> &'r [TextRow<'t>] {
        let Some(scale) = self.prepare_text() else {
            return &[];
        };
        if rows.is_empty() {
            return &[];
        }
        let Some(mut iter) = self.fonts.text_iter(0.0, 0.0, text, GlyphBitmap::Optional) else {
            return &[];
        };
        let inverse_scale = 1.0 / scale;
        let width = width * scale;
        let mut count = 0;
        // Returns `true` when there is no room for another row.
        let mut push = |start, end, rest, [width, min_x, max_x]: [f32; 3]| {
            rows[count] = TextRow {
                text: &text[start..end],
                rest: &text[rest..],
                width: width * inverse_scale,
                min_x: min_x * inverse_scale,
                max_x: max_x * inverse_scale,
            };
            count += 1;
            count == rows.len()
        };

        let mut row = None;
        let mut previous = None;
        let mut previous_kind = Kind::Space;
        let mut is_full = false;
        while !is_full && let Some(glyph) = iter.advance(&mut self.fonts) {
            let (min_x, max_x) = visible(glyph, iter.x, iter.next_x);
            let kind = Kind::new(iter.character, previous);
            // A row that starts with the current character.
            let new_row = Row {
                start: iter.start,
                start_x: iter.x,
                end: iter.next,
                width: iter.next_x - iter.x,
                min_x: min_x - iter.x,
                max_x: max_x - iter.x,
                word: iter.start,
                word_x: iter.x,
                word_min_x: min_x - iter.x,
                break_end: iter.start,
                break_width: 0.0,
                break_max_x: 0.0,
            };
            match &mut row {
                None if kind == Kind::NewLine => {
                    is_full = push(iter.start, iter.start, iter.next, [0.0; 3]);
                }
                None => row = kind.is_visible().then_some(new_row),
                Some(current) if kind == Kind::NewLine => {
                    let size = [current.width, current.min_x, current.max_x];
                    is_full = push(current.start, current.end, iter.next, size);
                    row = None;
                }
                Some(current) => {
                    if kind.is_visible() {
                        current.end = iter.next;
                        current.width = iter.next_x - current.start_x;
                        current.max_x = max_x - current.start_x;
                    }
                    let is_ideograph = kind == Kind::Ideograph;
                    if (previous_kind.is_visible() && kind == Kind::Space) || is_ideograph {
                        current.break_end = iter.start;
                        current.break_width = current.width;
                        current.break_max_x = current.max_x;
                    }
                    if (previous_kind == Kind::Space && kind.is_visible()) || is_ideograph {
                        current.word = iter.start;
                        current.word_x = iter.x;
                        current.word_min_x = min_x;
                    }

                    if kind.is_visible() && iter.next_x - current.start_x > width {
                        if current.break_end == current.start {
                            // The word is longer than the row.
                            let size = [current.width, current.min_x, current.max_x];
                            is_full = push(current.start, iter.start, iter.start, size);
                            *current = new_row;
                        } else {
                            let size = [current.break_width, current.min_x, current.break_max_x];
                            is_full = push(current.start, current.break_end, current.word, size);
                            *current = Row {
                                start: current.word,
                                start_x: current.word_x,
                                end: iter.next,
                                width: iter.next_x - current.word_x,
                                min_x: current.word_min_x - current.word_x,
                                max_x: max_x - current.word_x,
                                break_end: current.word,
                                break_width: 0.0,
                                break_max_x: 0.0,
                                ..*current
                            };
                        }
                    }
                }
            }
            previous = Some(iter.character);
            previous_kind = kind;
        }
        if !is_full && let Some(row) = row {
            let size = [row.width, row.min_x, row.max_x];
            push(row.start, row.end, text.len(), size);
        }
        &rows[..count]
    }
}

/// The left and the right side of a glyph. Without a glyph, it has the size of its space.
fn visible(glyph: Result<Quad, GlyphError>, x: f32, next_x: f32) -> (f32, f32) {
    glyph.map_or((x, next_x), |quad| (quad.x0, quad.x1))
}
