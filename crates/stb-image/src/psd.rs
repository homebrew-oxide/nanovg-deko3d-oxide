// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Images of Photoshop. This has the composed image, without the layers.

use crate::reader::Reader;
use crate::{Error, Image};

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    reader.skip(4);
    if reader.u16_be() != 1 {
        return Err(Error::Unsupported("the version is not known"));
    }
    reader.skip(6);
    let channels = usize::from(reader.u16_be());
    let (height, width) = (reader.u32_be(), reader.u32_be());
    let depth = reader.u16_be();
    let mode = reader.u16_be();
    if channels > 16 {
        return Err(Error::Corrupt("there are too many channels"));
    }
    if depth != 8 && depth != 16 {
        return Err(Error::Unsupported(
            "it does not have 8 or 16 bits per channel",
        ));
    }
    if mode != 3 {
        return Err(Error::Unsupported("its colors are not red, green and blue"));
    }
    // The palette, the resources, and the layers.
    for _ in 0..3 {
        let length = reader.u32_be();
        reader.skip(length as usize);
    }
    let compression = reader.u16_be();
    let mut image = Image::new(width, height)?;
    match compression {
        0 => {}
        // The lengths of the rows.
        1 => reader.skip((height as usize).saturating_mul(channels * 2)),
        _ => return Err(Error::Unsupported("the compression is not known")),
    }

    for channel in 0..4 {
        let mut output = image.pixels().iter_mut().map(|pixel| &mut pixel[channel]);
        if channel >= channels {
            let value = if channel == 3 { 0xFF } else { 0 };
            output.for_each(|output| *output = value);
        } else if compression == 0 {
            for output in output {
                *output = reader.u8();
                if depth == 16 {
                    reader.skip(1);
                }
            }
        } else {
            while output.len() != 0 {
                let command = reader.u8();
                let count = match command {
                    0..128 => usize::from(command) + 1,
                    128 => continue,
                    129.. => 257 - usize::from(command),
                };
                if count > output.len() {
                    return Err(Error::Corrupt("a row is too long"));
                }
                let value = if command > 128 { reader.u8() } else { 0 };
                for output in output.by_ref().take(count) {
                    *output = if command > 128 { value } else { reader.u8() };
                }
            }
        }
    }
    Ok(image)
}
