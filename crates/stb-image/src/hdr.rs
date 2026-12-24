// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Radiance images, which have an exponent for each pixel.

use alloc::vec;

use libm::{ldexpf, pow};

use crate::reader::Reader;
use crate::{Error, Image};

pub(crate) const SIGNATURE: &[u8] = b"#?RADIANCE\n";
const WRONG_HEADER: Error = Error::Corrupt("the header is wrong");

fn line<'a>(reader: &mut Reader<'a>) -> &'a [u8] {
    let rest = reader.rest();
    let length = rest.iter().position(|&byte| byte == b'\n');
    let line = &rest[..length.unwrap_or(rest.len())];
    reader.skip(line.len() + 1);
    line
}

/// Reads a number and removes it.
fn number(text: &mut &[u8]) -> Option<u32> {
    *text = text.trim_ascii_start();
    let length = text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let (digits, rest) = text.split_at(length);
    *text = rest;
    str::from_utf8(digits).ok()?.parse().ok()
}

/// The size is always in this order, for images whose rows go down and to the right.
fn size(line: &[u8]) -> Option<[u32; 2]> {
    let mut text = line.strip_prefix(b"-Y ")?;
    let height = number(&mut text)?;
    let mut text = text.trim_ascii_start().strip_prefix(b"+X ")?;
    let width = number(&mut text)?;
    Some([width, height])
}

/// Converts a pixel to the brightness of a screen.
fn to_rgba([r, g, b, exponent]: [u8; 4]) -> [u8; 4] {
    if exponent == 0 {
        return [0, 0, 0, 0xFF];
    }
    let scale = ldexpf(1.0, i32::from(exponent) - (128 + 8));
    let part = |value: u8| {
        let value = f64::from(f32::from(value) * scale);
        let value = pow(value, f64::from(1.0f32 / 2.2)) as f32 * 255.0 + 0.5;
        value.clamp(0.0, 255.0) as u8
    };
    [part(r), part(g), part(b), 0xFF]
}

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    line(&mut reader);
    let mut is_known = false;
    loop {
        match line(&mut reader) {
            b"" => break,
            b"FORMAT=32-bit_rle_rgbe" => is_known = true,
            _ => {}
        }
    }
    if !is_known {
        return Err(Error::Unsupported("the format of the pixels is not known"));
    }
    let [width, height] = size(line(&mut reader)).ok_or(WRONG_HEADER)?;
    let mut image = Image::new(width, height)?;

    let mut is_compressed = (8..32768).contains(&width);
    let mut channels = vec![[0; 4]; width as usize];
    for row in image.rows() {
        // The mark is no valid pixel, so files without compression do not have it.
        is_compressed &= matches!(reader.clone().array(), [2, 2, 0..0x80]);
        if !is_compressed {
            channels.fill_with(|| reader.array());
        } else {
            reader.skip(2);
            if u32::from(reader.u16_be()) != width {
                return Err(Error::Corrupt("a row has a wrong length"));
            }
            for channel in 0..4 {
                let mut output = channels.iter_mut().map(|pixel| &mut pixel[channel]);
                while output.len() != 0 {
                    let command = reader.u8();
                    let is_repeated = command > 128;
                    let count = usize::from(if is_repeated { command - 128 } else { command });
                    if count == 0 || count > output.len() {
                        return Err(Error::Corrupt("a row has a wrong length"));
                    }
                    let value = if is_repeated { reader.u8() } else { 0 };
                    for output in output.by_ref().take(count) {
                        *output = if is_repeated { value } else { reader.u8() };
                    }
                }
            }
        }
        for (output, &pixel) in row.iter_mut().zip(&channels) {
            *output = to_rgba(pixel);
        }
    }
    Ok(image)
}
