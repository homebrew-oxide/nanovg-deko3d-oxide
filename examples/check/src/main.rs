// SPDX-License-Identifier: Zlib

//! Draws the same frames with the GPU and in software, and compares the pictures.
//!
//! It prints a line for each frame, and writes the pictures of the GPU to the SD card.

#![cfg_attr(target_os = "horizon", no_std, no_main)]

#[cfg(target_os = "horizon")]
extern crate alloc;

#[cfg(target_os = "horizon")]
mod compare;
#[cfg(target_os = "horizon")]
#[path = "../../common/scene.rs"]
mod scene;
#[cfg(target_os = "horizon")]
#[path = "../../common/screen.rs"]
mod screen;
#[cfg(target_os = "horizon")]
mod shapes;

#[cfg(not(target_os = "horizon"))]
fn main() {
    eprintln!("This example only runs on Horizon.");
}
