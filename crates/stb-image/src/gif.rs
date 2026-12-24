// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! GIF images. This loads the first image of an animation.

use alloc::vec;
use alloc::vec::Vec;

use crate::reader::Reader;
use crate::{Error, Image};

type Colors = [[u8; 4]; 256];

const WRONG_CODE: Error = Error::Corrupt("a code is wrong");
const MAX_CODES: usize = 1 << 12;

fn read_colors(reader: &mut Reader<'_>, flags: u8) -> Colors {
    let mut colors = [[0; 4]; 256];
    for color in &mut colors[..2 << (flags & 7)] {
        let [r, g, b] = reader.array();
        *color = [r, g, b, 0xFF];
    }
    colors
}

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    reader.skip(6);
    let (width, height) = (reader.u16_le(), reader.u16_le());
    let [flags, background, _ratio] = reader.array();
    let global = (flags & 0x80 != 0).then(|| read_colors(&mut reader, flags));
    let mut image = Image::new(width.into(), height.into())?;
    let [r, g, b, _] = global.map_or([0; 4], |colors| colors[usize::from(background)]);
    image.pixels().fill([r, g, b, 0]);

    let mut transparent = None;
    loop {
        match reader.u8() {
            0x2C => {
                let [x, y, width, height] = [(); 4].map(|()| usize::from(reader.u16_le()));
                if x + width > image.width as usize || y + height > image.height as usize {
                    return Err(Error::Corrupt("a part is outside of the image"));
                }
                let flags = reader.u8();
                let colors = if flags & 0x80 != 0 {
                    Some(read_colors(&mut reader, flags))
                } else {
                    global
                };
                let mut colors = colors.ok_or(Error::Corrupt("there are no colors"))?;
                if let Some(index) = transparent {
                    colors[usize::from(index)][3] = 0;
                }
                let rows = rows(height, flags & 0x40 != 0);
                let indices = decode(&mut reader, width * height)?;
                if width != 0 {
                    for (row, indices) in rows.zip(indices.chunks(width)) {
                        let start = (y + row) * image.width as usize + x;
                        let output = &mut image.pixels()[start..];
                        for (pixel, &index) in output.iter_mut().zip(indices) {
                            let color = colors[usize::from(index)];
                            if color[3] != 0 {
                                *pixel = color;
                            }
                        }
                    }
                }
                return Ok(image);
            }
            0x21 => {
                if reader.u8() == 0xF9 {
                    let length = reader.u8();
                    if length != 4 {
                        reader.skip(length.into());
                        continue;
                    }
                    let [flags, _, _, index] = reader.array();
                    transparent = (flags & 1 != 0).then_some(index);
                }
                skip_blocks(&mut reader);
            }
            0x3B => return Err(Error::Corrupt("there are no pixels")),
            _ => return Err(Error::Corrupt("a block is not known")),
        }
    }
}

fn skip_blocks(reader: &mut Reader<'_>) {
    loop {
        match reader.u8() {
            0 => return,
            length => reader.skip(length.into()),
        }
    }
}

/// The order of the rows. Interlaced images have every eighth row first.
fn rows(height: usize, is_interlaced: bool) -> impl Iterator<Item = usize> {
    const INTERLACED: [(usize, usize); 4] = [(0, 8), (4, 8), (2, 4), (1, 2)];
    let passes = if is_interlaced {
        &INTERLACED[..]
    } else {
        &[(0, 1)]
    };
    let rows = move |&(start, step): &(usize, usize)| (start..height).step_by(step);
    passes.iter().flat_map(rows)
}

/// A string of indices, as the string before its last index.
#[derive(Clone, Copy, Debug, Default)]
struct Entry {
    previous: Option<u16>,
    first: u8,
    last: u8,
}

/// Reads at most `limit` indices.
fn decode(reader: &mut Reader<'_>, limit: usize) -> Result<Vec<u8>, Error> {
    let start_bits = reader.u8();
    if start_bits > 12 {
        return Err(WRONG_CODE);
    }
    let clear = 1usize << start_bits;
    let mut entries = vec![Entry::default(); MAX_CODES];
    for (index, entry) in entries[..clear].iter_mut().enumerate() {
        entry.first = index as u8;
        entry.last = index as u8;
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(limit)
        .map_err(|_| Error::TooLarge)?;

    let mut code_bits = u32::from(start_bits) + 1;
    let mut count = clear + 2;
    let mut previous: Option<usize> = None;
    let mut is_started = false;
    let (mut buffer, mut buffer_bits) = (0u32, 0);
    let mut block = 0;
    loop {
        while buffer_bits < code_bits {
            if block == 0 {
                block = reader.u8();
                if block == 0 {
                    return Ok(output);
                }
            }
            block -= 1;
            buffer |= u32::from(reader.u8()) << buffer_bits;
            buffer_bits += 8;
        }
        let code = (buffer & ((1 << code_bits) - 1)) as usize;
        buffer >>= code_bits;
        buffer_bits -= code_bits;

        if code == clear {
            code_bits = u32::from(start_bits) + 1;
            count = clear + 2;
            previous = None;
            is_started = true;
            continue;
        }
        if code == clear + 1 {
            return Ok(output);
        }
        if !is_started {
            return Err(Error::Corrupt("the first code is wrong"));
        }
        if let Some(previous) = previous {
            if code > count || count >= MAX_CODES {
                return Err(WRONG_CODE);
            }
            let first = entries[previous].first;
            entries[count] = Entry {
                previous: Some(previous as u16),
                first,
                last: 0,
            };
            entries[count].last = entries[code].first;
            count += 1;
        } else if code >= count {
            return Err(WRONG_CODE);
        }

        // The string is stored from the end.
        let start = output.len();
        let mut next = (start < limit).then_some(code as u16);
        while let Some(code) = next {
            let entry = &entries[usize::from(code)];
            output.push(entry.last);
            next = entry.previous;
        }
        output[start..].reverse();
        output.truncate(limit);

        if count & ((1 << code_bits) - 1) == 0 && count < MAX_CODES {
            code_bits += 1;
        }
        previous = Some(code);
    }
}
