// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Makes the colors as large as the brightness.

use alloc::vec;
use alloc::vec::Vec;

use super::Component;

/// Returns the rows of a component in the size of the image.
pub(super) struct Upsampler<'a> {
    component: &'a Component,
    /// How many times larger the image is.
    scale_x: usize,
    scale_y: usize,
    /// The number of pixels in a row of the component.
    width: usize,
    /// The next row is between these two rows of the component.
    rows: [usize; 2],
    step: usize,
    output: Vec<u8>,
}

impl<'a> Upsampler<'a> {
    pub fn new(component: &'a Component, [max_x, max_y]: [usize; 2], width: usize) -> Self {
        let (scale_x, scale_y) = (max_x / component.blocks_x, max_y / component.blocks_y);
        let width = width.div_ceil(scale_x);
        Self {
            component,
            scale_x,
            scale_y,
            width,
            rows: [0; 2],
            step: scale_y / 2,
            output: vec![0; width * scale_x],
        }
    }

    pub fn row(&self) -> &[u8] {
        &self.output
    }

    pub fn next_row(&mut self) {
        let [mut near, mut far] = self.rows;
        if self.step >= self.scale_y / 2 {
            core::mem::swap(&mut near, &mut far);
        }
        let row = |index: usize| {
            let start = index * self.component.stride;
            &self.component.pixels[start..start + self.width]
        };
        upsample(
            row(near),
            row(far),
            [self.scale_x, self.scale_y],
            &mut self.output,
        );
        self.step += 1;
        if self.step >= self.scale_y {
            self.step = 0;
            let [_, next] = self.rows;
            let last = self.component.height - 1;
            self.rows = [next, (next + 1).min(last)];
        }
    }
}

/// Three quarters of the value come from the near pixel, for each direction that is doubled.
fn upsample(near: &[u8], far: &[u8], scale: [usize; 2], output: &mut [u8]) {
    let vertical = |index: usize| u16::from(near[index]) * 3 + u16::from(far[index]);
    match scale {
        [1, 1] => output.copy_from_slice(near),
        [1, 2] => {
            for (index, output) in output.iter_mut().enumerate() {
                *output = ((vertical(index) + 2) >> 2) as u8;
            }
        }
        [2, 1] => {
            horizontal(near.len(), |index| u16::from(near[index]), 0, output);
            // The original has the two weights the other way round here.
            if let [.., left, right] = *near {
                let mixed = u16::from(left) * 3 + u16::from(right) + 2;
                output[near.len() * 2 - 2] = (mixed >> 2) as u8;
            }
        }
        [2, 2] => horizontal(near.len(), vertical, 2, output),
        [scale_x, _] => {
            for (output, &near) in output.chunks_exact_mut(scale_x).zip(near) {
                output.fill(near);
            }
        }
    }
}

/// Doubles a row. The values have `bits` bits after the point.
fn horizontal(width: usize, value: impl Fn(usize) -> u16, bits: u32, output: &mut [u8]) {
    let half = 1 << bits >> 1;
    output[0] = ((value(0) + half) >> bits) as u8;
    output[width * 2 - 1] = ((value(width - 1) + half) >> bits) as u8;
    let half = 1 << (bits + 1);
    for index in 1..width {
        let (left, right) = (value(index - 1), value(index));
        output[index * 2 - 1] = ((left * 3 + right + half) >> (bits + 2)) as u8;
        output[index * 2] = ((right * 3 + left + half) >> (bits + 2)) as u8;
    }
}
