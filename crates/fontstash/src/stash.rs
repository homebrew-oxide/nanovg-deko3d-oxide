// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

//! Fonts, the settings for the text, and the glyphs that were used.

use alloc::borrow::{Cow, ToOwned};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use stb_truetype::{FaceParsingError, FontFile};

use crate::text::{Glyph, GlyphBitmap, GlyphError};
use crate::texture::{Area, Origin, Texture};

/// [`FontStash::push_state`] fails when there are more.
#[doc(alias = "FONS_MAX_STATES")]
pub const MAX_STATES: usize = 20;
const MAX_BLUR: i16 = 20;

/// The number of a font in its [`FontStash`]. The default is the font that was added first.
///
/// It means nothing to other stashes, and functions can panic when they get it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FontId(usize);

/// Which part of the text is at the position from left to right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HorizontalAlign {
    #[default]
    #[doc(alias("FONS_ALIGN_LEFT", "NVG_ALIGN_LEFT"))]
    Left = 1 << 0,
    #[doc(alias("FONS_ALIGN_CENTER", "NVG_ALIGN_CENTER"))]
    Center = 1 << 1,
    #[doc(alias("FONS_ALIGN_RIGHT", "NVG_ALIGN_RIGHT"))]
    Right = 1 << 2,
}

/// Which part of the text is at the position from top to bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalAlign {
    #[doc(alias("FONS_ALIGN_TOP", "NVG_ALIGN_TOP"))]
    Top = 1 << 3,
    #[doc(alias("FONS_ALIGN_MIDDLE", "NVG_ALIGN_MIDDLE"))]
    Middle = 1 << 4,
    #[doc(alias("FONS_ALIGN_BOTTOM", "NVG_ALIGN_BOTTOM"))]
    Bottom = 1 << 5,
    #[default]
    #[doc(alias("FONS_ALIGN_BASELINE", "NVG_ALIGN_BASELINE"))]
    Baseline = 1 << 6,
}

/// Where the text is relative to its position. The default is right of it, on the baseline.
#[doc(alias("FONSalign", "NVGalign"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Align {
    pub horizontal: HorizontalAlign,
    pub vertical: VerticalAlign,
}

impl From<HorizontalAlign> for Align {
    fn from(horizontal: HorizontalAlign) -> Self {
        Self {
            horizontal,
            ..Self::default()
        }
    }
}

impl From<VerticalAlign> for Align {
    fn from(vertical: VerticalAlign) -> Self {
        Self {
            vertical,
            ..Self::default()
        }
    }
}

impl From<(HorizontalAlign, VerticalAlign)> for Align {
    fn from((horizontal, vertical): (HorizontalAlign, VerticalAlign)) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
}

/// The settings for the text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct State {
    pub font: FontId,
    pub align: Align,
    pub size: f32,
    pub color: u32,
    pub blur: f32,
    pub spacing: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            font: FontId::default(),
            align: Align::default(),
            size: 12.0,
            color: 0xffff_ffff,
            blur: 0.0,
            spacing: 0.0,
        }
    }
}

/// Size and blur of a text in the units that the glyphs are stored with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Style {
    /// In tenths of a pixel.
    pub size: i16,
    pub blur: i16,
}

impl Style {
    pub fn pixels(self) -> f32 {
        f32::from(self.size) / 10.0
    }
}

impl State {
    pub fn style(&self) -> Style {
        Style {
            size: (self.size * 10.0) as i32 as i16,
            blur: self.blur as i32 as i16,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StashFont<'f> {
    name: String,
    pub file: FontFile<'f>,
    /// Relative to the height of a line, and so are the next two. The gap between two lines
    /// belongs to it.
    pub ascender: f32,
    /// Negative below the baseline.
    pub descender: f32,
    pub line_height: f32,
    glyphs: BTreeMap<(char, Style), Glyph>,
    fallbacks: Vec<FontId>,
}

/// Why the settings were not stored or not restored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateError {
    /// There are [`MAX_STATES`] already.
    #[doc(alias = "FONS_STATES_OVERFLOW")]
    Overflow,
    /// There is nothing to restore.
    #[doc(alias = "FONS_STATES_UNDERFLOW")]
    Underflow,
}

impl core::fmt::Display for StateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Overflow => "too many states are stored",
            Self::Underflow => "no state is stored",
        })
    }
}

impl core::error::Error for StateError {}

/// Fonts, the settings for the text, and a texture with one byte for each pixel.
///
/// The fonts can borrow their data, and then `'f` is how long it lives.
#[doc(alias = "FONScontext")]
#[derive(Clone, Debug)]
pub struct FontStash<'f> {
    pub(crate) origin: Origin,
    pub(crate) fonts: Vec<StashFont<'f>>,
    pub(crate) texture: Texture,
    states: Vec<State>,
}

impl<'f> FontStash<'f> {
    /// Makes a stash without fonts. The size is the one of the texture.
    #[doc(alias("fonsCreateInternal", "FONSparams"))]
    pub fn new(width: u32, height: u32, origin: Origin) -> Self {
        Self {
            origin,
            fonts: Vec::new(),
            texture: Texture::new(width, height),
            states: vec![State::default()],
        }
    }

    /// The width and the height of the texture.
    #[doc(alias = "fonsGetAtlasSize")]
    pub fn atlas_size(&self) -> [u32; 2] {
        [self.texture.width as u32, self.texture.height as u32]
    }

    /// Makes the texture larger. The glyphs stay where they are, so only the coordinates of
    /// vertices change, which are relative to the size.
    #[doc(alias = "fonsExpandAtlas")]
    pub fn expand_atlas(&mut self, width: u32, height: u32) {
        let old = self.atlas_size();
        let new = [width.max(old[0]), height.max(old[1])];
        if new != old {
            self.texture.expand(new[0], new[1]);
        }
    }

    /// Starts with an empty texture. Take the [changes](Self::take_changes) first if the old one
    /// is still in use.
    #[doc(alias = "fonsResetAtlas")]
    pub fn reset_atlas(&mut self, width: u32, height: u32) {
        self.texture = Texture::new(width, height);
        for font in &mut self.fonts {
            font.glyphs.clear();
        }
    }

    /// Adds a font from a file. `index` selects a font in a collection, and is 0 for other files.
    #[cfg(target_os = "horizon")]
    #[doc(alias = "fonsAddFont")]
    pub fn add_font(&mut self, name: &str, path: &str, index: u32) -> Option<FontId> {
        self.add_font_mem(name, nx::fs::read(path).ok()?, index)
            .ok()
    }

    /// Adds a font from the content of a file, which the stash can own or borrow.
    #[doc(alias = "fonsAddFontMem")]
    pub fn add_font_mem(
        &mut self,
        name: &str,
        data: impl Into<Cow<'f, [u8]>>,
        index: u32,
    ) -> Result<FontId, FaceParsingError> {
        let file = FontFile::parse(data, index)?;
        let font = file.font();
        let ascent = i32::from(font.ascent()) + i32::from(font.line_gap());
        let descent = i32::from(font.descent());
        let height = (ascent - descent) as f32;
        let (ascender, descender) = (ascent as f32 / height, descent as f32 / height);
        self.fonts.push(StashFont {
            name: name.to_owned(),
            file,
            ascender,
            descender,
            line_height: ascender - descender,
            glyphs: BTreeMap::new(),
            fallbacks: Vec::new(),
        });
        Ok(FontId(self.fonts.len() - 1))
    }

    #[doc(alias = "fonsGetFontByName")]
    pub fn font_by_name(&self, name: &str) -> Option<FontId> {
        let index = self.fonts.iter().position(|font| font.name == name)?;
        Some(FontId(index))
    }

    /// Takes characters that `base` does not have from `fallback`. A font can have more than one,
    /// and the first one with the character is used.
    ///
    /// Characters that were used before stay as they are.
    #[doc(alias = "fonsAddFallbackFont")]
    pub fn add_fallback_font(&mut self, base: FontId, fallback: FontId) {
        self.fonts[base.0].fallbacks.push(fallback);
    }

    #[doc(alias = "fonsResetFallbackFont")]
    pub fn reset_fallback_fonts(&mut self, base: FontId) {
        let font = &mut self.fonts[base.0];
        font.fallbacks.clear();
        font.glyphs.clear();
    }

    /// Stores the settings for [`pop_state`](Self::pop_state).
    #[doc(alias = "fonsPushState")]
    pub fn push_state(&mut self) -> Result<(), StateError> {
        if self.states.len() >= MAX_STATES {
            return Err(StateError::Overflow);
        }
        self.states.push(*self.state());
        Ok(())
    }

    #[doc(alias = "fonsPopState")]
    pub fn pop_state(&mut self) -> Result<(), StateError> {
        if self.states.len() <= 1 {
            return Err(StateError::Underflow);
        }
        self.states.pop();
        Ok(())
    }

    /// Goes back to the default settings: the first font, 12 pixels, white, no blur and no extra
    /// space, left of the text and on the baseline.
    #[doc(alias = "fonsClearState")]
    pub fn clear_state(&mut self) {
        *self.state_mut() = State::default();
    }

    /// The size in pixels, in steps of a tenth.
    #[doc(alias = "fonsSetSize")]
    pub fn set_size(&mut self, size: f32) {
        self.state_mut().size = size;
    }

    /// The color that the [vertices](crate::Vertex) get. Its format is up to the program, but
    /// [`draw_debug`](Self::draw_debug) uses red in the lowest byte, and alpha in the highest.
    #[doc(alias = "fonsSetColor")]
    pub fn set_color(&mut self, color: u32) {
        self.state_mut().color = color;
    }

    /// The space between two glyphs in pixels, in addition to the one from the font.
    #[doc(alias = "fonsSetSpacing")]
    pub fn set_spacing(&mut self, spacing: f32) {
        self.state_mut().spacing = spacing;
    }

    /// The blur in whole pixels, at most 20.
    #[doc(alias = "fonsSetBlur")]
    pub fn set_blur(&mut self, blur: f32) {
        self.state_mut().blur = blur;
    }

    #[doc(alias = "fonsSetAlign")]
    pub fn set_align(&mut self, align: impl Into<Align>) {
        self.state_mut().align = align.into();
    }

    #[doc(alias = "fonsSetFont")]
    pub fn set_font(&mut self, font: FontId) {
        self.state_mut().font = font;
    }

    /// The pixels of the texture, row after row.
    #[doc(alias = "fonsGetTextureData")]
    pub fn texture_data(&self) -> &[u8] {
        &self.texture.pixels
    }

    /// Returns the part of the texture that changed since the last call.
    #[doc(alias = "fonsValidateTexture")]
    pub fn take_changes(&mut self) -> Option<Area> {
        self.texture.changes.take()
    }

    pub(crate) fn state(&self) -> &State {
        self.states.last().expect("there is always a state")
    }

    fn state_mut(&mut self) -> &mut State {
        self.states.last_mut().expect("there is always a state")
    }

    pub(crate) fn current_font(&self) -> Option<&StashFont<'f>> {
        self.fonts.get(self.state().font.0)
    }

    pub(crate) fn font(&self, id: FontId) -> &StashFont<'f> {
        &self.fonts[id.0]
    }

    /// Finds a glyph, or makes it.
    pub(crate) fn glyph(
        &mut self,
        font: FontId,
        character: char,
        style: Style,
        bitmap: GlyphBitmap,
    ) -> Result<Glyph, GlyphError> {
        /// Free pixels around each glyph: one against leaking, and one for interpolation.
        const PADDING: i32 = 2;

        if style.size < 2 {
            return Err(GlyphError::TooSmall);
        }
        let style = Style {
            blur: style.blur.min(MAX_BLUR),
            ..style
        };
        let key = (character, style);
        let base = &self.fonts[font.0];
        if let Some(&glyph) = base.glyphs.get(&key)
            && (bitmap == GlyphBitmap::Optional || glyph.place.is_some())
        {
            return Ok(glyph);
        }

        let find = |font: &StashFont<'f>| {
            let index = font.file.font().glyph_index(character);
            (index != 0).then_some(index)
        };
        let (index, source) = match find(base) {
            Some(index) => (index, base),
            None => {
                let fallbacks = base.fallbacks.iter().map(|id| &self.fonts[id.0]);
                let mut found = fallbacks.filter_map(|font| Some((find(font)?, font)));
                // Without the character, there is the glyph for missing ones.
                found.next().unwrap_or((0, base))
            }
        };
        let source = source.file.font();
        let scale = source.scale_for_em(style.pixels());
        let area = source.pixel_box(index, scale);
        let padding = i32::from(style.blur) + PADDING;
        let place = match bitmap {
            GlyphBitmap::Optional => None,
            GlyphBitmap::Required => {
                let size = [area.width, area.height];
                let coverage = || source.coverage(index, scale, area);
                let place = self
                    .texture
                    .add_glyph(size, padding, style.blur, coverage)
                    .ok_or(GlyphError::AtlasFull)?;
                Some(place)
            }
        };
        let glyph = Glyph {
            index,
            advance: (scale * f32::from(source.advance(index)) * 10.0) as i32 as i16,
            offset: [area.left - padding, area.top - padding],
            size: [area.width + padding * 2, area.height + padding * 2],
            place,
        };
        self.fonts[font.0].glyphs.insert(key, glyph);
        Ok(glyph)
    }
}
