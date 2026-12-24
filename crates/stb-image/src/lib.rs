// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Loads images from the content of a file. This is a rewrite of [stb_image] 2.10 and not the
//! original software.
//!
//! | Format | What works |
//! | --- | --- |
//! | JPEG | 8 bits, gray or color, baseline and progressive |
//! | PNG | Up to 8 bits per channel, all color types, interlaced, and the variant of the iPhone |
//! | BMP | 4, 8, 16, 24 and 32 bits per pixel, without compression |
//! | GIF | The first image |
//! | PSD | The composed image, RGB with 8 or 16 bits per channel |
//! | PIC | All |
//! | PNM | Binary PGM and PPM with 8 bits per channel |
//! | HDR | As 8 bits per channel |
//! | TGA | All |
//!
//! [stb_image]: https://github.com/nothings/stb

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod bmp;
mod gif;
mod hdr;
mod huffman;
mod inflate;
mod jpeg;
mod pic;
mod png;
mod pnm;
mod psd;
mod reader;
mod tga;

use alloc::vec::Vec;

use crate::reader::Reader;

/// The largest number of bytes for an image.
const MAX_BYTES: usize = 1 << 30;

/// An image with red, green, blue and alpha, one byte each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Row after row from the top. The colors are not multiplied with alpha.
    pub pixels: Vec<u8>,
}

/// Why there is no image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file has no known type.
    UnknownType,
    /// The file is broken.
    Corrupt(&'static str),
    /// The file has a variant of its type that this crate does not know.
    Unsupported(&'static str),
    /// There is not enough memory for the image, or it needs more than 1 GiB.
    TooLarge,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownType => f.write_str("the image has no known type"),
            Self::Corrupt(what) => write!(f, "the image is corrupt: {what}"),
            Self::Unsupported(what) => write!(f, "the image is not supported: {what}"),
            Self::TooLarge => f.write_str("the image is too large"),
        }
    }
}

impl core::error::Error for Error {}

/// Loads an image from the content of a file.
#[doc(alias("stbi_load_from_memory", "stbi_load"))]
pub fn load(file: &[u8]) -> Result<Image, Error> {
    let load = if jpeg::is_jpeg(file) {
        jpeg::load
    } else if file.starts_with(png::SIGNATURE) {
        png::load
    } else if bmp::is_bmp(file) {
        bmp::load
    } else if file.starts_with(b"GIF89a") || file.starts_with(b"GIF87a") {
        gif::load
    } else if file.starts_with(b"8BPS") {
        psd::load
    } else if pic::is_pic(file) {
        pic::load
    } else if file.starts_with(b"P5") || file.starts_with(b"P6") {
        pnm::load
    } else if file.starts_with(hdr::SIGNATURE) {
        hdr::load
    } else if tga::is_tga(file) {
        // Its test is the weakest one, because the format has no signature.
        tga::load
    } else {
        return Err(Error::UnknownType);
    };
    load(Reader::new(file))
}

/// Makes a buffer with zeros, if there is enough memory.
fn allocate(length: usize) -> Result<Vec<u8>, Error> {
    let mut buffer = Vec::new();
    if length > MAX_BYTES || buffer.try_reserve_exact(length).is_err() {
        return Err(Error::TooLarge);
    }
    buffer.resize(length, 0);
    Ok(buffer)
}

impl Image {
    /// Starts with transparent black.
    fn new(width: u32, height: u32) -> Result<Self, Error> {
        if width == 0 || height == 0 {
            return Err(Error::Corrupt("there are no pixels"));
        }
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|size| size.checked_mul(4));
        Ok(Self {
            width,
            height,
            pixels: allocate(size.ok_or(Error::TooLarge)?)?,
        })
    }

    fn rows(&mut self) -> impl DoubleEndedIterator<Item = &mut [[u8; 4]]> {
        let pixels = self.pixels.as_chunks_mut().0;
        pixels.chunks_exact_mut(self.width as usize)
    }

    fn pixels(&mut self) -> &mut [[u8; 4]] {
        self.pixels.as_chunks_mut().0
    }
}
