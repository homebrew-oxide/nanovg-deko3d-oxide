// SPDX-License-Identifier: Zlib
// Copyright (C) 2020 fincs

//! What most programs that draw with [`deko3d`] need: a main loop that knows when the program is
//! in focus, and memory pools. This is a rewrite of the sample framework of deko3d and not the
//! original software.
//!
//! The other parts of the original are in [`deko3d`]: command buffers find their own memory,
//! [`deko3d::Shader::load`] loads shaders, and there are sets for descriptors.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod app;
mod free_list;
mod image;
#[cfg(target_os = "horizon")]
mod load;
mod pool;

pub use app::{Application, framebuffer_size, run};
pub use image::ExternalImage;
#[cfg(target_os = "horizon")]
pub use load::{LoadError, load_file, load_image};
pub use pool::{DEFAULT_BLOCK_SIZE, MemPool, Slice};
