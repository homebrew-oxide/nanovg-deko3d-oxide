// SPDX-License-Identifier: Zlib
// Copyright (C) 2020 fincs

//! Files in memory for the GPU.

use core::fmt;

use deko3d::{ImageLayoutConfig, Queue};
use nx::Horizon;

use crate::{ExternalImage, MemPool, Slice};

/// Why a file is not in memory.
#[derive(Debug)]
pub enum LoadError {
    File(nx::fs::Error),
    Gpu(deko3d::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(error) => error.fmt(f),
            Self::Gpu(error) => error.fmt(f),
        }
    }
}

impl core::error::Error for LoadError {}

impl From<nx::fs::Error> for LoadError {
    fn from(error: nx::fs::Error) -> Self {
        Self::File(error)
    }
}

impl From<deko3d::Error> for LoadError {
    fn from(error: deko3d::Error) -> Self {
        Self::Gpu(error)
    }
}

/// Reads a whole file into a pool that the processor can write to.
#[doc(alias = "LoadFile")]
pub fn load_file(
    pool: &MemPool<Horizon>,
    path: &str,
    alignment: u32,
) -> Result<Slice<Horizon>, LoadError> {
    let contents = nx::fs::read(path)?;
    let slice = pool.allocate(contents.len() as u32, alignment)?;
    slice.write(0, &contents)?;
    Ok(slice)
}

/// Makes an image from a file that only has its pixels. See [`ExternalImage::new`].
#[doc(alias = "CExternalImage::load")]
pub fn load_image(
    images: &MemPool<Horizon>,
    scratch: &MemPool<Horizon>,
    queue: &mut Queue<Horizon>,
    path: &str,
    config: &ImageLayoutConfig,
) -> Result<ExternalImage<Horizon>, LoadError> {
    let pixels = nx::fs::read(path)?;
    Ok(ExternalImage::new(images, scratch, queue, &pixels, config)?)
}
