// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! TGA images.

use alloc::vec::Vec;

use crate::reader::Reader;
use crate::{Error, Image};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Gray,
    GrayAlpha,
    /// Five bits for each color.
    Rgb15,
    Rgb,
    Rgba,
}

impl Format {
    fn new(bits: u8, is_gray: bool) -> Option<Self> {
        Some(match bits {
            8 => Self::Gray,
            16 if is_gray => Self::GrayAlpha,
            15 | 16 => Self::Rgb15,
            24 => Self::Rgb,
            32 => Self::Rgba,
            _ => return None,
        })
    }

    fn read(self, reader: &mut Reader<'_>) -> [u8; 4] {
        match self {
            Self::Gray => {
                let gray = reader.u8();
                [gray, gray, gray, 0xFF]
            }
            Self::GrayAlpha => {
                let [gray, alpha] = reader.array();
                [gray, gray, gray, alpha]
            }
            Self::Rgb15 => {
                // The last bit is no alpha: in many files it is always 0.
                let pixel = reader.u16_le();
                let part = |shift: u32| ((pixel >> shift & 0x1F) * 255 / 31) as u8;
                [part(10), part(5), part(0), 0xFF]
            }
            Self::Rgb => {
                let [b, g, r] = reader.array();
                [r, g, b, 0xFF]
            }
            Self::Rgba => {
                let [b, g, r, a] = reader.array();
                [r, g, b, a]
            }
        }
    }
}

/// The format has no signature, so this looks at all values of the header.
pub(crate) fn is_tga(file: &[u8]) -> bool {
    let mut reader = Reader::new(file);
    let [_, has_palette, kind] = reader.array();
    reader.skip(4);
    let palette_bits = reader.u8();
    reader.skip(4);
    let (width, height) = (reader.u16_le(), reader.u16_le());
    let bits = reader.u8();
    let is_known = |bits| matches!(bits, 8 | 15 | 16 | 24 | 32);
    let is_valid = match has_palette {
        0 => matches!(kind, 2 | 3 | 10 | 11) && is_known(bits),
        1 => matches!(kind, 1 | 9) && is_known(palette_bits) && matches!(bits, 8 | 16),
        _ => false,
    };
    is_valid && width != 0 && height != 0
}

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    let [offset, has_palette, kind] = reader.array();
    let has_palette = has_palette != 0;
    let (palette_start, palette_length) = (reader.u16_le(), reader.u16_le());
    let palette_bits = reader.u8();
    reader.skip(4);
    let (width, height) = (reader.u16_le(), reader.u16_le());
    let [bits, flags] = reader.array();
    let (is_compressed, kind) = (kind >= 8, kind & 7);
    let format = if has_palette {
        Format::new(palette_bits, false)
    } else {
        Format::new(bits, kind == 3)
    };
    let format = format.ok_or(Error::Corrupt("the header is wrong"))?;
    let mut image = Image::new(width.into(), height.into())?;

    reader.skip(offset.into());
    let mut palette = Vec::new();
    if has_palette {
        reader.skip(palette_start.into());
        palette.extend((0..palette_length).map(|_| format.read(&mut reader)));
        if reader.is_at_end() {
            return Err(Error::Corrupt("there are no pixels"));
        }
    }
    let read = |reader: &mut Reader<'_>| {
        if !has_palette {
            return format.read(reader);
        }
        let index = match bits {
            8 => reader.u8().into(),
            _ => reader.u16_le(),
        };
        let color = palette.get(usize::from(index)).or(palette.first());
        color.copied().unwrap_or_default()
    };
    // Compressed images have packets of pixels, or of one pixel that is repeated.
    let mut packet = 0u8;
    let mut count = 0;
    let mut color = [0; 4];
    let mut next = || {
        if !is_compressed {
            return read(&mut reader);
        }
        let is_new = count == 0;
        if is_new {
            packet = reader.u8();
            count = (packet & 0x7F) + 1;
        }
        if is_new || packet & 0x80 == 0 {
            color = read(&mut reader);
        }
        count -= 1;
        color
    };
    let mut fill = |row: &mut [[u8; 4]]| row.fill_with(&mut next);
    if flags & 1 << 5 == 0 {
        image.rows().rev().for_each(&mut fill);
    } else {
        image.rows().for_each(&mut fill);
    }
    Ok(image)
}
