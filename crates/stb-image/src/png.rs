// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! PNG images.

use alloc::vec::Vec;

use crate::inflate::inflate;
use crate::reader::Reader;
use crate::{Error, Image, MAX_BYTES};

pub(crate) const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_SIZE: u32 = 1 << 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Color {
    Gray,
    Rgb,
    Palette,
    GrayAlpha,
    Rgba,
}

impl Color {
    fn channels(self) -> usize {
        match self {
            Self::Gray | Self::Palette => 1,
            Self::GrayAlpha => 2,
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Header {
    width: u32,
    height: u32,
    /// Bits per channel.
    depth: usize,
    color: Color,
    is_interlaced: bool,
}

impl Header {
    fn read(reader: &mut Reader<'_>, length: u32) -> Result<Self, Error> {
        let (width, height) = (reader.u32_be(), reader.u32_be());
        let [depth, color, compression, filter, interlace] = reader.array();
        if length != 13 || compression != 0 || filter != 0 || interlace > 1 {
            return Err(Error::Corrupt("the header is wrong"));
        }
        if width > MAX_SIZE || height > MAX_SIZE {
            return Err(Error::TooLarge);
        }
        let color = match (color, depth) {
            (0 | 2 | 4 | 6, 16) => {
                return Err(Error::Unsupported("it has 16 bits per channel"));
            }
            (0, 1 | 2 | 4 | 8) => Color::Gray,
            (2, 8) => Color::Rgb,
            (3, 1 | 2 | 4 | 8) => Color::Palette,
            (4, 8) => Color::GrayAlpha,
            (6, 8) => Color::Rgba,
            _ => return Err(Error::Corrupt("the header is wrong")),
        };
        Ok(Self {
            width,
            height,
            depth: usize::from(depth),
            color,
            is_interlaced: interlace == 1,
        })
    }

    /// The number of bytes in a row, without the one for the filter.
    fn row_length(&self, width: u32) -> usize {
        (width as usize * self.color.channels() * self.depth).div_ceil(8)
    }

    /// Gray values are scaled to a whole byte.
    fn scale(&self) -> u8 {
        match (self.color, self.depth) {
            (Color::Palette, _) | (_, 8) => 1,
            (_, 4) => 0x11,
            (_, 2) => 0x55,
            _ => 0xFF,
        }
    }
}

/// How a part of an interlaced image is spread over the whole one.
#[derive(Clone, Copy, Debug)]
struct Pass {
    x: u32,
    y: u32,
    step_x: u32,
    step_y: u32,
}

impl Pass {
    const WHOLE: Self = Self::new(0, 0, 1, 1);
    const INTERLACED: [Self; 7] = [
        Self::new(0, 0, 8, 8),
        Self::new(4, 0, 8, 8),
        Self::new(0, 4, 4, 8),
        Self::new(2, 0, 4, 4),
        Self::new(0, 2, 2, 4),
        Self::new(1, 0, 2, 2),
        Self::new(0, 1, 1, 2),
    ];

    const fn new(x: u32, y: u32, step_x: u32, step_y: u32) -> Self {
        Self {
            x,
            y,
            step_x,
            step_y,
        }
    }

    fn size(&self, header: &Header) -> [u32; 2] {
        [
            header.width.saturating_sub(self.x).div_ceil(self.step_x),
            header.height.saturating_sub(self.y).div_ceil(self.step_y),
        ]
    }
}

/// Turns the values of a pixel into red, green, blue and alpha.
#[derive(Clone, Debug)]
struct Palette {
    colors: [[u8; 4]; 256],
    length: usize,
    /// The color that is transparent.
    key: Option<[u8; 3]>,
}

impl Palette {
    fn pixel(&self, color: Color, values: &[u8]) -> [u8; 4] {
        let pixel = match *values {
            [index] if color == Color::Palette => return self.colors[usize::from(index)],
            [gray] => [gray, gray, gray, 0xFF],
            [gray, alpha] => [gray, gray, gray, alpha],
            [r, g, b] => [r, g, b, 0xFF],
            [r, g, b, a, ..] => [r, g, b, a],
            [] => [0; 4],
        };
        match self.key {
            Some([r, g, b]) if pixel[..3] == [r, g, b] => [r, g, b, 0],
            _ => pixel,
        }
    }
}

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    reader.skip(SIGNATURE.len());
    let mut header: Option<Header> = None;
    let mut palette = Palette {
        colors: [[0; 4]; 256],
        length: 0,
        key: None,
    };
    let mut data = Vec::new();
    let mut has_data = false;
    let mut is_iphone = false;
    loop {
        let length = reader.u32_be();
        let kind = reader.array::<4>();
        match (&kind, header) {
            (b"CgBI", _) => {
                is_iphone = true;
                reader.skip(length as usize);
            }
            (b"IHDR", None) => header = Some(Header::read(&mut reader, length)?),
            (b"IHDR", Some(_)) => return Err(Error::Corrupt("there are two headers")),
            (_, None) => return Err(Error::Corrupt("there is no header")),
            (b"PLTE", Some(_)) => {
                if length > 256 * 3 || length % 3 != 0 {
                    return Err(Error::Corrupt("the palette is wrong"));
                }
                palette.length = length as usize / 3;
                for color in &mut palette.colors[..palette.length] {
                    let [r, g, b] = reader.array();
                    *color = [r, g, b, 0xFF];
                }
            }
            (b"tRNS", Some(header)) => {
                let length = length as usize;
                let is_valid = match header.color {
                    Color::Palette => length <= palette.length,
                    Color::Gray => length == 2,
                    Color::Rgb => length == 6,
                    Color::GrayAlpha | Color::Rgba => false,
                };
                if has_data || !is_valid {
                    return Err(Error::Corrupt("the transparency is wrong"));
                }
                if header.color == Color::Palette {
                    for color in &mut palette.colors[..length] {
                        color[3] = reader.u8();
                    }
                } else {
                    let mut value = || (reader.u16_be() as u8).wrapping_mul(header.scale());
                    palette.key = Some(match header.color {
                        Color::Gray => [value(); 3],
                        _ => [value(), value(), value()],
                    });
                }
            }
            (b"IDAT", Some(header)) => {
                if header.color == Color::Palette && palette.length == 0 {
                    return Err(Error::Corrupt("there is no palette"));
                }
                let part = reader
                    .take(length as usize)
                    .ok_or(Error::Corrupt("the file is too short"))?;
                data.extend_from_slice(part);
                has_data = true;
            }
            (b"IEND", Some(header)) => {
                if !has_data {
                    return Err(Error::Corrupt("there are no pixels"));
                }
                return decode(&header, &palette, &data, is_iphone);
            }
            // A capital letter means that the image is wrong without the chunk.
            _ if kind[0] & 1 << 5 == 0 => return Err(Error::Unsupported("a chunk is not known")),
            _ => reader.skip(length as usize),
        }
        // The checksum.
        reader.skip(4);
    }
}

fn decode(
    header: &Header,
    palette: &Palette,
    data: &[u8],
    is_iphone: bool,
) -> Result<Image, Error> {
    let mut image = Image::new(header.width, header.height)?;
    let passes = if header.is_interlaced {
        &Pass::INTERLACED[..]
    } else {
        &[Pass::WHOLE]
    };
    let length = passes.iter().map(|pass| {
        let [width, height] = pass.size(header);
        match width {
            0 => 0,
            _ => (header.row_length(width) + 1) * height as usize,
        }
    });
    let length = length.sum();
    if length > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let mut data = inflate(data, !is_iphone, length)?;

    let mut rest = data.as_mut_slice();
    for pass in passes {
        let [width, height] = pass.size(header);
        if width == 0 {
            continue;
        }
        let row_length = header.row_length(width);
        let (rows, next) = rest.split_at_mut((row_length + 1) * height as usize);
        rest = next;
        unfilter(rows, row_length, header.color.channels())?;
        for (index, row) in rows.chunks_exact(row_length + 1).enumerate() {
            let y = pass.y as usize + index * pass.step_y as usize;
            let output = &mut image.pixels()[y * header.width as usize..][pass.x as usize..];
            let output = output.iter_mut().step_by(pass.step_x as usize);
            write_row(header, palette, &row[1..], output.take(width as usize));
        }
    }
    if is_iphone && header.color != Color::Palette {
        for [r, g, b, a] in image.pixels() {
            core::mem::swap(r, b);
            if *a != 0 && matches!(header.color, Color::Rgb | Color::Rgba) {
                for part in [r, g, b] {
                    *part = (u32::from(*part) * 255 / u32::from(*a)) as u8;
                }
            }
        }
    }
    Ok(image)
}

/// Each row is stored as the difference to the row above or to the pixel on the left.
fn unfilter(rows: &mut [u8], row_length: usize, pixel_length: usize) -> Result<(), Error> {
    let mut above = &[][..];
    for row in rows.chunks_exact_mut(row_length + 1) {
        let (filter, row) = row.split_first_mut().expect("a row has the filter");
        let up = |index: usize| above.get(index).copied().unwrap_or(0);
        for index in 0..row.len() {
            let (left, upper_left) = match index.checked_sub(pixel_length) {
                Some(before) => (row[before], up(before)),
                None => (0, 0),
            };
            let prediction = match filter {
                0 => break,
                1 => left,
                2 => up(index),
                3 => u8::midpoint(left, up(index)),
                4 => paeth(left, up(index), upper_left),
                _ => return Err(Error::Corrupt("a filter is not known")),
            };
            row[index] = row[index].wrapping_add(prediction);
        }
        above = row;
    }
    Ok(())
}

/// Returns the neighbor that is closest to the difference of the others.
fn paeth(left: u8, up: u8, upper_left: u8) -> u8 {
    let [a, b, c] = [left, up, upper_left].map(i16::from);
    let to_left = (b - c).abs();
    let to_up = (a - c).abs();
    let to_upper_left = (a + b - c * 2).abs();
    if to_left <= to_up && to_left <= to_upper_left {
        left
    } else if to_up <= to_upper_left {
        up
    } else {
        upper_left
    }
}

fn write_row<'a>(
    header: &Header,
    palette: &Palette,
    row: &[u8],
    output: impl Iterator<Item = &'a mut [u8; 4]>,
) {
    if header.depth == 8 {
        for (pixel, values) in output.zip(row.chunks_exact(header.color.channels())) {
            *pixel = palette.pixel(header.color, values);
        }
        return;
    }
    let (depth, scale) = (header.depth, header.scale());
    for (index, pixel) in output.enumerate() {
        let position = index * depth;
        let shift = 8 - depth - position % 8;
        let value = row[position / 8] >> shift & ((1 << depth) - 1);
        *pixel = palette.pixel(header.color, &[value * scale]);
    }
}
