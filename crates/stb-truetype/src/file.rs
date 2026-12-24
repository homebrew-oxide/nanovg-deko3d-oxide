// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

use alloc::borrow::Cow;

use crate::kerning::Kerning;
use crate::{FaceParsingError, Font};

/// A font together with the bytes of its file, which it can own.
///
/// It only remembers where the tables are, so that a program can keep it as long as it wants. Get
/// the [`font`](Self::font) for everything that needs more than kerning.
#[derive(Clone, Debug)]
pub struct FontFile<'a> {
    data: Cow<'a, [u8]>,
    index: u32,
    kerning: Kerning,
    units_per_em: u16,
}

impl<'a> FontFile<'a> {
    /// `index` is the number of the font in a collection, and 0 for other files.
    pub fn parse(data: impl Into<Cow<'a, [u8]>>, index: u32) -> Result<Self, FaceParsingError> {
        let data = data.into();
        let font = Font::parse_index(&data, index)?;
        Ok(Self {
            index,
            kerning: font.kerning.clone(),
            units_per_em: font.units_per_em(),
            data,
        })
    }

    /// Finds the tables again, so keep the font for more than one glyph.
    pub fn font(&self) -> Font<'_> {
        Font::parse_index(&self.data, self.index).expect("the font was read before")
    }

    /// See [`Font::scale_for_em`].
    pub fn scale_for_em(&self, pixels: f32) -> f32 {
        pixels / f32::from(self.units_per_em)
    }

    /// See [`Font::kerning`].
    pub fn kerning(&self, left: u16, right: u16) -> i16 {
        self.kerning.advance(&self.data, left, right)
    }
}
