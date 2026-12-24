// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! The codes and the bits of JPEG files. The first bit of a code is the highest one, so they have
//! nothing in common with the ones of PNG files.

use crate::Error;
use crate::reader::Reader;

/// Codes up to this many bits have a table.
const FAST_BITS: usize = 9;
/// There is no fast entry.
const SLOW: u8 = 0xFF;

const fn corrupt() -> Error {
    Error::Corrupt("a code is wrong")
}

/// The codes for symbols.
#[derive(Clone, Debug)]
pub(crate) struct Code {
    /// The index of the symbol for the first bits.
    fast: [u8; 1 << FAST_BITS],
    /// The number behind a short code, with the zeros before it.
    fast_numbers: [Option<FastNumber>; 1 << FAST_BITS],
    symbols: [u8; 256],
    lengths: [u8; 256],
    /// The first code that is longer than each length, moved to 16 bits.
    end: [u32; 17],
    /// From a code to the index of its symbol, for each length.
    offsets: [i32; 17],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FastNumber {
    pub value: i8,
    /// How many zeros are before it.
    pub zeros: u8,
    length: u8,
}

impl Default for Code {
    /// Without symbols.
    fn default() -> Self {
        Self {
            fast: [SLOW; 1 << FAST_BITS],
            fast_numbers: [None; 1 << FAST_BITS],
            symbols: [0; 256],
            lengths: [0; 256],
            end: [0; 17],
            offsets: [0; 17],
        }
    }
}

impl Code {
    /// Reads how many codes each length has, and the symbols. Returns the number of symbols, too.
    pub fn read(reader: &mut Reader<'_>) -> Result<(Self, usize), Error> {
        let counts = reader.array::<16>();
        let count = counts.iter().map(|&count| usize::from(count)).sum();
        let mut this = Self::default();
        if count > this.symbols.len() {
            return Err(corrupt());
        }
        let (mut code, mut index) = (0u32, 0);
        for (length, count) in (1..).zip(counts.map(usize::from)) {
            this.offsets[length] = index as i32 - code as i32;
            for index in index..index + count {
                this.lengths[index] = length as u8;
                if length <= FAST_BITS {
                    let start = (code as usize) << (FAST_BITS - length);
                    let entries = this
                        .fast
                        .get_mut(start..start + (1 << (FAST_BITS - length)));
                    entries.ok_or_else(corrupt)?.fill(index as u8);
                }
                code += 1;
            }
            if count != 0 && code > 1 << length {
                return Err(corrupt());
            }
            this.end[length] = code << (16 - length);
            code <<= 1;
            index += count;
        }
        for symbol in &mut this.symbols[..count] {
            *symbol = reader.u8();
        }
        for bits in 0..1 << FAST_BITS {
            this.fast_numbers[bits] = this.fast_number(bits);
        }
        Ok((this, count))
    }

    /// Finds a number whose code and bits are short enough for the table.
    fn fast_number(&self, bits: usize) -> Option<FastNumber> {
        let index = self.fast[bits];
        if index == SLOW {
            return None;
        }
        let symbol = self.symbols[usize::from(index)];
        let length = usize::from(self.lengths[usize::from(index)]);
        let (zeros, size) = (symbol >> 4, usize::from(symbol & 0xF));
        if size == 0 || length + size > FAST_BITS {
            return None;
        }
        let number = bits >> (FAST_BITS - length - size) & ((1 << size) - 1);
        Some(FastNumber {
            value: extend(number as u32, size as u32).try_into().ok()?,
            zeros,
            length: (length + size) as u8,
        })
    }
}

/// Numbers that start with 0 are negative.
fn extend(number: u32, size: u32) -> i32 {
    let number = number as i32;
    if number < 1 << (size - 1) {
        number - (1 << size) + 1
    } else {
        number
    }
}

/// Reads the bits between two markers.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bits {
    buffer: u32,
    /// How many bits of the buffer are valid. It is negative after too many were taken.
    count: i32,
    is_at_marker: bool,
    pub marker: Option<u8>,
}

impl Bits {
    /// After a marker, there are zeros.
    pub fn fill(&mut self, reader: &mut Reader<'_>) {
        loop {
            let byte = if self.is_at_marker { 0 } else { reader.u8() };
            if byte == 0xFF {
                let marker = reader.u8();
                if marker != 0 {
                    self.marker = (marker != 0xFF).then_some(marker);
                    self.is_at_marker = true;
                    return;
                }
            }
            if byte != 0 {
                self.buffer |= u32::from(byte) << (24 - self.count);
            }
            self.count += 8;
            if self.count > 24 {
                return;
            }
        }
    }

    pub fn fill_to(&mut self, count: i32, reader: &mut Reader<'_>) {
        if self.count < count {
            self.fill(reader);
        }
    }

    fn drop(&mut self, count: u32) {
        self.buffer = self.buffer.checked_shl(count).unwrap_or(0);
        self.count -= count as i32;
    }

    pub fn take(&mut self, count: u32, reader: &mut Reader<'_>) -> u32 {
        if count == 0 {
            return 0;
        }
        self.fill_to(count as i32, reader);
        let value = self.buffer >> (32 - count);
        self.drop(count);
        value
    }

    pub fn flag(&mut self, reader: &mut Reader<'_>) -> bool {
        self.take(1, reader) != 0
    }

    /// Reads a number that has `size` bits.
    pub fn number(&mut self, size: u8, reader: &mut Reader<'_>) -> Result<i32, Error> {
        match size {
            0 => Ok(0),
            1..16 => Ok(extend(self.take(size.into(), reader), size.into())),
            _ => Err(corrupt()),
        }
    }

    pub fn fast_number(&mut self, code: &Code, reader: &mut Reader<'_>) -> Option<FastNumber> {
        self.fill_to(16, reader);
        let number = code.fast_numbers[(self.buffer >> (32 - FAST_BITS)) as usize]?;
        self.drop(number.length.into());
        Some(number)
    }

    pub fn symbol(&mut self, code: &Code, reader: &mut Reader<'_>) -> Result<u8, Error> {
        self.fill_to(16, reader);
        let fast = code.fast[(self.buffer >> (32 - FAST_BITS)) as usize];
        let (index, length) = if fast == SLOW {
            let bits = self.buffer >> 16;
            let length = (FAST_BITS + 1..=16)
                .find(|&length| bits < code.end[length])
                .ok_or_else(corrupt)?;
            let index = (bits >> (16 - length)) as i32 + code.offsets[length];
            (index as usize, length as i32)
        } else {
            let index = usize::from(fast);
            (index, i32::from(code.lengths[index]))
        };
        if length > self.count {
            return Err(corrupt());
        }
        self.drop(length as u32);
        code.symbols.get(index).copied().ok_or_else(corrupt)
    }
}
