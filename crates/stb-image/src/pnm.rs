// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Binary PGM and PPM images.

use crate::reader::Reader;
use crate::{Error, Image};

/// Reads a number after space and comments. `byte` is the one before the position of the reader.
fn number(reader: &mut Reader<'_>, byte: &mut u8) -> u32 {
    while matches!(byte, b' ' | b'\t'..=b'\r' | b'#') {
        if *byte == b'#' {
            while !reader.is_at_end() && !matches!(byte, b'\n' | b'\r') {
                *byte = reader.u8();
            }
        }
        *byte = reader.u8();
    }
    let mut number = 0u32;
    while byte.is_ascii_digit() {
        number = number
            .saturating_mul(10)
            .saturating_add(u32::from(*byte - b'0'));
        *byte = reader.u8();
    }
    number
}

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    let is_gray = reader.array() == *b"P5";
    let mut byte = reader.u8();
    let [width, height, maximum] = [(); 3].map(|()| number(&mut reader, &mut byte));
    if maximum > 0xFF {
        return Err(Error::Unsupported("it has 16 bits per channel"));
    }
    let mut image = Image::new(width, height)?;
    image.pixels().fill_with(|| {
        let [r, g, b] = if is_gray {
            [reader.u8(); 3]
        } else {
            reader.array()
        };
        [r, g, b, 0xFF]
    });
    Ok(image)
}
