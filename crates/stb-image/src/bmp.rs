// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! BMP images.

use crate::reader::Reader;
use crate::{Error, Image};

const UNSUPPORTED: Error = Error::Unsupported("its variant of BMP is not known");

/// Where a channel is in a pixel.
#[derive(Clone, Copy, Debug, Default)]
struct Mask(u32);

impl Mask {
    /// Scales the value to 8 bits. Short values are repeated.
    fn value(self, pixel: u32) -> u8 {
        let (last, bits) = (31 - self.0.leading_zeros(), self.0.count_ones());
        let value = pixel & self.0;
        let value = if last < 7 {
            value << (7 - last)
        } else {
            value >> (last - 7)
        };
        let repeated = (bits..8).step_by(bits as usize).map(|shift| value >> shift);
        (value + repeated.sum::<u32>()) as u8
    }
}

pub(crate) fn is_bmp(file: &[u8]) -> bool {
    let mut reader = Reader::new(file);
    reader.array() == *b"BM" && {
        reader.skip(12);
        matches!(reader.u32_le(), 12 | 40 | 56 | 108 | 124)
    }
}

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    let file = reader.clone();
    reader.skip(10);
    let offset = reader.u32_le() as usize;
    let header_size = reader.u32_le();
    let (width, height) = match header_size {
        12 => (reader.u16_le().into(), reader.u16_le().into()),
        _ => (reader.u32_le() as i32, reader.u32_le() as i32),
    };
    let planes = reader.u16_le();
    let depth = reader.u16_le();
    if planes != 1 || width <= 0 {
        return Err(Error::Corrupt("the header is wrong"));
    }
    let compression = match header_size {
        12 => 0,
        _ => reader.u32_le(),
    };
    // The size of the pixels, the resolution, and the number of colors.
    reader.skip(if header_size == 12 { 0 } else { 20 });

    // Red, green, blue and alpha.
    let mut masks = [Mask(0); 4];
    // Many programs do not set the alpha.
    let mut has_unknown_alpha = false;
    match (header_size, compression, depth) {
        (_, 1 | 2, _) => return Err(Error::Unsupported("it is compressed")),
        (108 | 124, ..) => masks = masks.map(|_| Mask(reader.u32_le())),
        (_, 0, 16) => masks = [0x7C00, 0x3E0, 0x1F, 0].map(Mask),
        (_, 0, 32) => {
            masks = [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000].map(Mask);
            has_unknown_alpha = true;
        }
        (_, 0, _) => {}
        (_, 3, 16 | 32) => {
            for mask in &mut masks[..3] {
                *mask = Mask(reader.u32_le());
            }
            if header_size == 56 {
                masks[3] = Mask(reader.u32_le());
            }
        }
        _ => return Err(UNSUPPORTED),
    }

    let mut palette = [[0, 0, 0, 0xFF]; 256];
    if depth < 16 {
        let entry_size = if header_size == 12 { 3 } else { 4 };
        let start = 14 + header_size as usize;
        reader = file.clone();
        reader.skip(start);
        let size = offset.checked_sub(start);
        let count = size.map_or(0, |size| size / entry_size);
        if count == 0 || count > palette.len() {
            return Err(Error::Corrupt("the palette is wrong"));
        }
        for color in &mut palette[..count] {
            let [b, g, r] = reader.array();
            *color = [r, g, b, 0xFF];
            reader.skip(entry_size - 3);
        }
    } else if depth != 24 && masks[..3].iter().any(|mask| mask.0 == 0) {
        return Err(Error::Corrupt("the masks are wrong"));
    }

    let mut reader = file;
    reader.skip(offset);
    let mut image = Image::new(width as u32, height.unsigned_abs())?;
    let row_length = (width as usize * usize::from(depth)).div_ceil(8);
    let padding = row_length.next_multiple_of(4) - row_length;
    let mut alphas = 0;
    let mut load_row = |row: &mut [[u8; 4]]| {
        match depth {
            4 => {
                for pixels in row.chunks_mut(2) {
                    let indices = reader.u8();
                    for (pixel, index) in pixels.iter_mut().zip([indices >> 4, indices & 0xF]) {
                        *pixel = palette[usize::from(index)];
                    }
                }
            }
            8 => row.fill_with(|| palette[usize::from(reader.u8())]),
            24 => row.fill_with(|| {
                let [b, g, r] = reader.array();
                [r, g, b, 0xFF]
            }),
            16 | 32 => row.fill_with(|| {
                let pixel = match depth {
                    16 => reader.u16_le().into(),
                    _ => reader.u32_le(),
                };
                let color = masks.map(|mask| match mask {
                    Mask(0) => 0xFF,
                    mask => mask.value(pixel),
                });
                alphas |= color[3];
                color
            }),
            _ => return Err(UNSUPPORTED),
        }
        reader.skip(padding);
        Ok(())
    };
    // The first row is the lowest one, if the height is not negative.
    if height > 0 {
        image.rows().rev().try_for_each(&mut load_row)?;
    } else {
        image.rows().try_for_each(&mut load_row)?;
    }
    if has_unknown_alpha && alphas == 0 {
        for pixel in image.pixels() {
            pixel[3] = 0xFF;
        }
    }
    Ok(image)
}
