// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! From frequencies to pixels.

use core::num::Wrapping;

use super::Block;

const fn fixed(value: f32) -> Wrapping<i32> {
    // The sum has the precision of the original.
    Wrapping(((value * 4096.0) as f64 + 0.5) as i32)
}

/// The inverse transform of eight values. Returns the even and the odd part, whose sums are the
/// first four values, and whose differences are the last four from the end.
fn transform(s: [Wrapping<i32>; 8]) -> [[Wrapping<i32>; 4]; 2] {
    let both = (s[2] + s[6]) * fixed(0.541_196_1);
    let t2 = both + s[6] * fixed(-1.847_759_1);
    let t3 = both + s[2] * fixed(0.765_366_85);
    let t0 = (s[0] + s[4]) << 12;
    let t1 = (s[0] - s[4]) << 12;
    let even = [t0 + t3, t1 + t2, t1 - t2, t0 - t3];

    let [t0, t1, t2, t3] = [s[7], s[5], s[3], s[1]];
    let (p3, p4) = (t0 + t2, t1 + t3);
    let p5 = (p3 + p4) * fixed(1.175_875_7);
    let p1 = p5 + (t0 + t3) * fixed(-0.899_976_2);
    let p2 = p5 + (t1 + t2) * fixed(-2.562_915_3);
    let p3 = p3 * fixed(-1.961_570_6);
    let p4 = p4 * fixed(-0.390_180_65);
    let odd = [
        t3 * fixed(1.501_321_1) + p1 + p4,
        t2 * fixed(3.072_711) + p2 + p3,
        t1 * fixed(2.053_12) + p2 + p4,
        t0 * fixed(0.298_631_34) + p1 + p3,
    ];
    [even, odd]
}

/// Writes the 8 by 8 pixels of a block.
pub(super) fn write_block(output: &mut [u8], stride: usize, block: &Block) {
    let mut values = [Wrapping(0); 64];
    for column in 0..8 {
        let column_values = core::array::from_fn(|row| Wrapping(block[row * 8 + column].into()));
        let [even, odd] = transform(column_values);
        // Two bits after the point stay.
        for index in 0..4 {
            let even = even[index] + Wrapping(1 << 9);
            values[index * 8 + column] = (even + odd[index]) >> 10;
            values[(7 - index) * 8 + column] = (even - odd[index]) >> 10;
        }
    }
    for (row, pixels) in values.as_chunks().0.iter().zip(output.chunks_mut(stride)) {
        let [even, odd] = transform(*row);
        for index in 0..4 {
            // Half of a pixel for rounding, and the middle between black and white.
            let even = even[index] + Wrapping((1 << 16) + (128 << 17));
            let byte = |value: Wrapping<i32>| (value.0 >> 17).clamp(0, 0xFF) as u8;
            pixels[index] = byte(even + odd[index]);
            pixels[7 - index] = byte(even - odd[index]);
        }
    }
}
