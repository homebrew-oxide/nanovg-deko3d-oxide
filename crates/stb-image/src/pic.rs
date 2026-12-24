// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Images of Softimage.

use alloc::vec::Vec;

use crate::reader::Reader;
use crate::{Error, Image};

const TOO_SHORT: Error = Error::Corrupt("the file is too short");
const TOO_LONG: Error = Error::Corrupt("a row is too long");

/// Some channels of the image. Each row has all packets one after the other.
#[derive(Clone, Copy, Debug)]
struct Packet {
    compression: u8,
    /// Red is the highest bit, then green, blue and alpha.
    channels: u8,
}

impl Packet {
    fn has(self, channel: usize) -> bool {
        self.channels & 0x80 >> channel != 0
    }

    /// Reads the channels of the packet, and leaves the others as they are.
    fn read(self, reader: &mut Reader<'_>, pixel: &mut [u8; 4]) -> Result<(), Error> {
        for (channel, value) in pixel.iter_mut().enumerate() {
            if self.has(channel) {
                if reader.is_at_end() {
                    return Err(TOO_SHORT);
                }
                *value = reader.u8();
            }
        }
        Ok(())
    }

    /// Reads one pixel, and repeats it.
    fn repeat(self, reader: &mut Reader<'_>, pixels: &mut [[u8; 4]]) -> Result<(), Error> {
        let mut color = [0; 4];
        self.read(reader, &mut color)?;
        for pixel in pixels {
            for (channel, value) in color.into_iter().enumerate() {
                if self.has(channel) {
                    pixel[channel] = value;
                }
            }
        }
        Ok(())
    }

    fn row(self, reader: &mut Reader<'_>, mut row: &mut [[u8; 4]]) -> Result<(), Error> {
        while !row.is_empty() {
            let command = if self.compression == 0 {
                0
            } else {
                reader.u8()
            };
            if self.compression != 0 && reader.is_at_end() {
                return Err(TOO_SHORT);
            }
            let (count, is_repeated) = match (self.compression, command) {
                (0, _) => (row.len(), false),
                (1, count) => (row.len().min(count.into()), true),
                (2, 0..128) => (usize::from(command) + 1, false),
                (2, 128) => (reader.u16_be().into(), true),
                (2, 129..) => (usize::from(command) - 127, true),
                _ => return Err(Error::Corrupt("the compression is not known")),
            };
            let (pixels, rest) = row.split_at_mut_checked(count).ok_or(TOO_LONG)?;
            if is_repeated {
                self.repeat(reader, pixels)?;
            } else {
                for pixel in pixels {
                    self.read(reader, pixel)?;
                }
            }
            row = rest;
        }
        Ok(())
    }
}

pub(crate) fn is_pic(file: &[u8]) -> bool {
    file.starts_with(b"\x53\x80\xF6\x34") && file.get(88..92) == Some(b"PICT")
}

pub(crate) fn load(mut reader: Reader<'_>) -> Result<Image, Error> {
    reader.skip(92);
    let (width, height) = (reader.u16_be(), reader.u16_be());
    if reader.is_at_end() {
        return Err(TOO_SHORT);
    }
    // The ratio of the pixels, and the fields of a video.
    reader.skip(8);
    let mut packets = Vec::new();
    loop {
        let [has_next, size, compression, channels] = reader.array();
        if reader.is_at_end() {
            return Err(TOO_SHORT);
        }
        if size != 8 {
            return Err(Error::Unsupported("it does not have 8 bits per channel"));
        }
        packets.push(Packet {
            compression,
            channels,
        });
        if has_next == 0 {
            break;
        }
        if packets.len() == 10 {
            return Err(Error::Corrupt("there are too many packets"));
        }
    }

    let mut image = Image::new(width.into(), height.into())?;
    image.pixels.fill(0xFF);
    for row in image.rows() {
        for packet in &packets {
            packet.row(&mut reader, row)?;
        }
    }
    Ok(image)
}
