// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Decodes the compressed data in PNG files.

use alloc::vec::Vec;

use crate::Error;
use crate::reader::Reader;

/// Codes up to this many bits have a table.
const FAST_BITS: u32 = 9;

const fn corrupt() -> Error {
    Error::Corrupt("the compressed data is wrong")
}

/// A canonical Huffman code. The first bit of a code is the lowest one in the data.
#[derive(Clone, Debug)]
struct Code {
    /// The length of the code in the upper bits, and the symbol in the lower nine.
    fast: [u16; 1 << FAST_BITS],
    first_code: [u32; 16],
    first_symbol: [usize; 16],
    /// The first code that is longer than each length, moved to 16 bits.
    end: [u32; 17],
    symbols: [u16; 288],
}

impl Code {
    fn new(lengths: &[u8]) -> Result<Self, Error> {
        let mut this = Self {
            fast: [0; 1 << FAST_BITS],
            first_code: [0; 16],
            first_symbol: [0; 16],
            end: [0; 17],
            symbols: [0; 288],
        };
        let mut counts = [0u32; 16];
        for &length in lengths {
            counts[usize::from(length)] += 1;
        }
        let mut next_code = [0; 16];
        let (mut code, mut symbol) = (0, 0);
        for length in 1..16 {
            next_code[length] = code;
            this.first_code[length] = code;
            this.first_symbol[length] = symbol;
            code += counts[length];
            if counts[length] != 0 && code > 1 << length {
                return Err(corrupt());
            }
            this.end[length] = code << (16 - length);
            code <<= 1;
            symbol += counts[length] as usize;
        }
        this.end[16] = 1 << 16;

        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let index = usize::from(length);
            let code = next_code[index];
            next_code[index] += 1;
            let offset = (code - this.first_code[index]) as usize;
            this.symbols[this.first_symbol[index] + offset] = symbol as u16;
            if u32::from(length) <= FAST_BITS {
                let start = (code as u16).reverse_bits() >> (16 - length);
                for entry in this.fast[usize::from(start)..]
                    .iter_mut()
                    .step_by(1 << length)
                {
                    *entry = u16::from(length) << FAST_BITS | symbol as u16;
                }
            }
        }
        Ok(this)
    }
}

/// Reads bits, the lowest one first.
#[derive(Clone, Debug)]
struct Bits<'a> {
    reader: Reader<'a>,
    buffer: u32,
    /// How many bits of the buffer are from the data. The rest is 0.
    count: u32,
}

impl Bits<'_> {
    fn fill(&mut self) {
        while self.count <= 24 && !self.reader.is_at_end() {
            self.buffer |= u32::from(self.reader.u8()) << self.count;
            self.count += 8;
        }
    }

    fn drop(&mut self, count: u32) -> Result<(), Error> {
        self.count = self.count.checked_sub(count).ok_or_else(corrupt)?;
        self.buffer >>= count;
        Ok(())
    }

    fn take(&mut self, count: u32) -> Result<u32, Error> {
        if self.count < count {
            self.fill();
        }
        let value = self.buffer & ((1 << count) - 1);
        self.drop(count)?;
        Ok(value)
    }

    fn symbol(&mut self, code: &Code) -> Result<usize, Error> {
        if self.count < 16 {
            self.fill();
        }
        let fast = code.fast[(self.buffer & ((1 << FAST_BITS) - 1)) as usize];
        if fast != 0 {
            self.drop(u32::from(fast >> FAST_BITS))?;
            return Ok(usize::from(fast & ((1 << FAST_BITS) - 1)));
        }
        let bits = u32::from((self.buffer as u16).reverse_bits());
        let length = (FAST_BITS as usize + 1..16)
            .find(|&length| bits < code.end[length])
            .ok_or_else(corrupt)?;
        self.drop(length as u32)?;
        let offset = (bits >> (16 - length)).checked_sub(code.first_code[length]);
        let index = code.first_symbol[length] + offset.ok_or_else(corrupt)? as usize;
        Ok(usize::from(code.symbols[index]))
    }
}

/// Decodes data until there are `length` bytes. More of them are an error if they are missing, and
/// are left out if there are too many.
pub(crate) fn inflate(data: &[u8], has_header: bool, length: usize) -> Result<Vec<u8>, Error> {
    let mut reader = Reader::new(data);
    if has_header {
        let header = reader.u16_be();
        let has_dictionary = header & 1 << 5 != 0;
        if header % 31 != 0 || has_dictionary || header >> 8 & 0xF != 8 {
            return Err(corrupt());
        }
    }
    let mut bits = Bits {
        reader,
        buffer: 0,
        count: 0,
    };
    let mut output = Vec::new();
    output
        .try_reserve_exact(length)
        .map_err(|_| Error::TooLarge)?;
    loop {
        let is_last = bits.take(1)? != 0;
        match bits.take(2)? {
            0 => stored_block(&mut bits, &mut output, length)?,
            1 => {
                let mut lengths = [8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                let symbols = Code::new(&lengths)?;
                block(
                    &mut bits,
                    &symbols,
                    &Code::new(&[5; 32])?,
                    &mut output,
                    length,
                )?;
            }
            2 => {
                let (symbols, distances) = codes(&mut bits)?;
                block(&mut bits, &symbols, &distances, &mut output, length)?;
            }
            _ => return Err(corrupt()),
        }
        if output.len() == length {
            return Ok(output);
        }
        if is_last {
            return Err(Error::Corrupt("there are not enough pixels"));
        }
    }
}

fn stored_block(bits: &mut Bits<'_>, output: &mut Vec<u8>, limit: usize) -> Result<(), Error> {
    bits.drop(bits.count % 8)?;
    let length = bits.take(16)?;
    if bits.take(16)? != length ^ 0xFFFF {
        return Err(corrupt());
    }
    let mut length = length as usize;
    while length != 0 && bits.count != 0 {
        output.push(bits.take(8)? as u8);
        length -= 1;
    }
    output.extend_from_slice(bits.reader.take(length).ok_or_else(corrupt)?);
    output.truncate(limit);
    Ok(())
}

/// Reads the codes of a block, which are compressed, too.
fn codes(bits: &mut Bits<'_>) -> Result<(Code, Code), Error> {
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let symbols = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let count = bits.take(4)? as usize + 4;
    let mut lengths = [0; 19];
    for &index in &ORDER[..count] {
        lengths[index] = bits.take(3)? as u8;
    }
    let code = Code::new(&lengths)?;

    let mut lengths = [0u8; 288 + 32];
    let mut position = 0;
    while position < symbols + distances {
        let (value, count) = match bits.symbol(&code)? {
            16 => {
                let previous = position.checked_sub(1).ok_or_else(corrupt)?;
                (lengths[previous], bits.take(2)? as usize + 3)
            }
            17 => (0, bits.take(3)? as usize + 3),
            18 => (0, bits.take(7)? as usize + 11),
            length => (length as u8, 1),
        };
        let end = position + count;
        if end > symbols + distances {
            return Err(corrupt());
        }
        lengths[position..end].fill(value);
        position = end;
    }
    let (symbols, distances) = lengths[..position].split_at(symbols);
    Ok((Code::new(symbols)?, Code::new(distances)?))
}

fn block(
    bits: &mut Bits<'_>,
    symbols: &Code,
    distances: &Code,
    output: &mut Vec<u8>,
    limit: usize,
) -> Result<(), Error> {
    const LENGTHS: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LENGTH_BITS: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DISTANCES: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DISTANCE_BITS: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    let number = |bases: &[u16], extra: &[u8], index: usize, bits: &mut Bits<'_>| {
        let base = *bases.get(index).ok_or_else(corrupt)?;
        Ok(usize::from(base) + bits.take(u32::from(extra[index]))? as usize)
    };
    while output.len() < limit {
        let symbol = bits.symbol(symbols)?;
        match symbol {
            0..256 => output.push(symbol as u8),
            256 => return Ok(()),
            _ => {
                let length = number(&LENGTHS, &LENGTH_BITS, symbol - 257, bits)?;
                let index = bits.symbol(distances)?;
                let distance = number(&DISTANCES, &DISTANCE_BITS, index, bits)?;
                let start = output.len().checked_sub(distance).ok_or_else(corrupt)?;
                for index in start..start + length.min(limit - output.len()) {
                    output.push(output[index]);
                }
            }
        }
    }
    Ok(())
}
