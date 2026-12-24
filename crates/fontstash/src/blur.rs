// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

//! Based on Exponential blur, Jani Huhtanen, 2006.

use libm::expf;

const ALPHA_BITS: u32 = 16;
const STATE_BITS: u32 = 7;

/// Mixes every pixel with the ones before it.
fn mix(pixels: &mut [u8], indices: impl Iterator<Item = usize>, alpha: i32) {
    let mut state = 0;
    for index in indices {
        let pixel = i32::from(pixels[index]) << STATE_BITS;
        state += (alpha * (pixel - state)) >> ALPHA_BITS;
        pixels[index] = (state >> STATE_BITS) as u8;
    }
}

/// Blurs one row or column in both directions. The first and the last pixel get 0.
fn blur_line(pixels: &mut [u8], start: usize, step: usize, count: usize, alpha: i32) {
    let last = start + (count - 1) * step;
    mix(pixels, (start + step..=last).step_by(step), alpha);
    pixels[last] = 0;
    mix(pixels, (start..last).step_by(step).rev(), alpha);
    pixels[start] = 0;
}

/// Blurs an area at the start of `pixels`, whose rows are `stride` apart. The area is larger than
/// one pixel in both directions.
pub(crate) fn blur(pixels: &mut [u8], width: usize, height: usize, stride: usize, radius: i16) {
    // 90% of the kernel are within the radius. The kernel has no end.
    let sigma = f32::from(radius) * 0.57735;
    let alpha = ((1 << ALPHA_BITS) as f32 * (1.0 - expf(-2.3 / (sigma + 1.0)))) as i32;
    for _ in 0..2 {
        for x in 0..width {
            blur_line(pixels, x, stride, height, alpha);
        }
        for y in 0..height {
            blur_line(pixels, y * stride, 1, width, alpha);
        }
    }
}
