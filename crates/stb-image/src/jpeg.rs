// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! JPEG images.

mod transform;
mod upsample;

use alloc::vec;
use alloc::vec::Vec;

use self::transform::write_block;
use self::upsample::Upsampler;
use crate::huffman::{Bits, Code};
use crate::reader::Reader;
use crate::{Error, Image, MAX_BYTES, allocate};

/// The order of the values in the file, from low to high frequencies.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

type Block = [i16; 64];

fn zigzag(position: usize) -> usize {
    // Wrong files can go on after the end.
    usize::from(ZIGZAG[position.min(63)])
}

/// The brightness or one of the two colors.
#[derive(Clone, Debug, Default)]
struct Component {
    id: u8,
    /// How many blocks belong to one unit of the image.
    blocks_x: usize,
    blocks_y: usize,
    quantization: usize,
    dc_code: usize,
    ac_code: usize,
    /// The first value of the last block. The next one is relative to it.
    dc: i32,
    /// In pixels, without the ones that are there to fill a unit.
    width: usize,
    height: usize,
    /// The length of a row of pixels.
    stride: usize,
    pixels: Vec<u8>,
    /// The values of all blocks, for progressive images.
    values: Vec<i16>,
}

/// The part of the values that a scan has.
#[derive(Clone, Copy, Debug, Default)]
struct Scan {
    start: usize,
    end: usize,
    /// The bit that the last scan ended with. 0 for the first one.
    high: u8,
    /// The bit that this scan ends with.
    low: u8,
}

struct Decoder<'a> {
    reader: Reader<'a>,
    bits: Bits,
    dc_codes: Vec<Code>,
    ac_codes: Vec<Code>,
    quantization: [[u8; 64]; 4],
    width: usize,
    height: usize,
    is_progressive: bool,
    components: Vec<Component>,
    /// The size of the image in units.
    units_x: usize,
    units_y: usize,
    /// How many units are between two restart markers.
    restart_interval: u32,
    units_to_restart: u32,
    /// How many blocks without values follow.
    empty_blocks: u32,
}

/// Fill bytes can be between the start marker and other data.
pub(crate) fn is_jpeg(file: &[u8]) -> bool {
    let mut reader = Reader::new(file);
    reader.u8() == 0xFF
        && (0..file.len())
            .map(|_| reader.u8())
            .find(|&byte| byte != 0xFF)
            == Some(0xD8)
}

pub(crate) fn load(reader: Reader<'_>) -> Result<Image, Error> {
    let mut decoder = Decoder {
        reader,
        bits: Bits::default(),
        dc_codes: vec![Code::default(); 4],
        ac_codes: vec![Code::default(); 4],
        quantization: [[0; 64]; 4],
        width: 0,
        height: 0,
        is_progressive: false,
        components: Vec::new(),
        units_x: 0,
        units_y: 0,
        restart_interval: 0,
        units_to_restart: 0,
        empty_blocks: 0,
    };
    decoder.decode()?;
    decoder.image()
}

impl Decoder<'_> {
    /// Returns `None` if the next bytes are not a marker.
    fn marker(&mut self) -> Option<u8> {
        if let Some(marker) = self.bits.marker.take() {
            return Some(marker);
        }
        if self.reader.u8() != 0xFF {
            return None;
        }
        loop {
            match self.reader.u8() {
                0xFF => {}
                marker => return Some(marker),
            }
        }
    }

    /// Reads all components.
    fn decode(&mut self) -> Result<(), Error> {
        const NO_MARKER: Error = Error::Corrupt("there is no marker");
        // The start marker.
        self.marker();
        let mut marker = self.marker();
        self.is_progressive = loop {
            match marker.ok_or(NO_MARKER)? {
                0xC0 | 0xC1 => break false,
                0xC2 => break true,
                other => self.segment(other)?,
            }
            marker = self.marker();
            // Some files have bytes between two segments.
            while marker.is_none() && !self.reader.is_at_end() {
                marker = self.marker();
            }
        };
        self.frame_header()?;
        loop {
            match self.marker().ok_or(NO_MARKER)? {
                0xD9 => break,
                0xDA => {
                    self.scan()?;
                    if self.bits.marker.is_none() {
                        self.skip_zeros()?;
                    }
                }
                other => self.segment(other)?,
            }
        }
        if self.is_progressive {
            self.finish_progressive();
        }
        Ok(())
    }

    /// Some cameras write zeros after the pixels.
    fn skip_zeros(&mut self) -> Result<(), Error> {
        while !self.reader.is_at_end() {
            match self.reader.u8() {
                0 => {}
                0xFF => {
                    let marker = self.reader.u8();
                    self.bits.marker = (marker != 0xFF).then_some(marker);
                    break;
                }
                _ => return Err(Error::Corrupt("there is data before a marker")),
            }
        }
        Ok(())
    }

    fn segment(&mut self, marker: u8) -> Result<(), Error> {
        const WRONG_LENGTH: Error = Error::Corrupt("a segment has a wrong length");
        match marker {
            0xDD => {
                if self.reader.u16_be() != 4 {
                    return Err(WRONG_LENGTH);
                }
                self.restart_interval = self.reader.u16_be().into();
            }
            0xDB => {
                let mut length = i32::from(self.reader.u16_be()) - 2;
                while length > 0 {
                    // The upper half is 1 for 16 bits per value.
                    let table = self.reader.u8();
                    let table = self
                        .quantization
                        .get_mut(usize::from(table))
                        .ok_or(Error::Corrupt("a quantization table is wrong"))?;
                    for &index in &ZIGZAG {
                        table[usize::from(index)] = self.reader.u8();
                    }
                    length -= 65;
                }
                if length != 0 {
                    return Err(WRONG_LENGTH);
                }
            }
            0xC4 => {
                let mut length = i32::from(self.reader.u16_be()) - 2;
                while length > 0 {
                    let table = self.reader.u8();
                    let codes = match table >> 4 {
                        0 => &mut self.dc_codes,
                        1 => &mut self.ac_codes,
                        _ => return Err(Error::Corrupt("a code table is wrong")),
                    };
                    let code = codes
                        .get_mut(usize::from(table & 0xF))
                        .ok_or(Error::Corrupt("a code table is wrong"))?;
                    let count;
                    (*code, count) = Code::read(&mut self.reader)?;
                    length -= 17 + count as i32;
                }
                if length != 0 {
                    return Err(WRONG_LENGTH);
                }
            }
            // Data of programs, and comments.
            0xE0..=0xEF | 0xFE => {
                let length = usize::from(self.reader.u16_be());
                self.reader.skip(length.checked_sub(2).ok_or(WRONG_LENGTH)?);
            }
            _ => return Err(Error::Corrupt("a marker is not known")),
        }
        Ok(())
    }

    fn frame_header(&mut self) -> Result<(), Error> {
        let reader = &mut self.reader;
        let length = reader.u16_be();
        let depth = reader.u8();
        self.height = reader.u16_be().into();
        self.width = reader.u16_be().into();
        let count = reader.u8();
        if depth != 8 {
            return Err(Error::Unsupported("it does not have 8 bits per channel"));
        }
        if self.height == 0 {
            return Err(Error::Unsupported("the height is after the pixels"));
        }
        if count == 4 {
            return Err(Error::Unsupported("it has four channels"));
        }
        if self.width == 0 || !matches!(count, 1 | 3) || length != 8 + 3 * u16::from(count) {
            return Err(Error::Corrupt("the header is wrong"));
        }
        for index in 0..count {
            let [id, blocks, quantization] = reader.array();
            let (blocks_x, blocks_y) = (blocks >> 4, blocks & 0xF);
            // The standard starts with 1, but some programs with 0.
            if !(1..=4).contains(&blocks_x)
                || !(1..=4).contains(&blocks_y)
                || quantization > 3
                || (id != index && id != index + 1)
            {
                return Err(Error::Corrupt("a component is wrong"));
            }
            self.components.push(Component {
                id,
                blocks_x: blocks_x.into(),
                blocks_y: blocks_y.into(),
                quantization: quantization.into(),
                ..Component::default()
            });
        }
        if MAX_BYTES / self.width / usize::from(count) < self.height {
            return Err(Error::TooLarge);
        }

        let [max_x, max_y] = self.max_blocks();
        self.units_x = self.width.div_ceil(max_x * 8);
        self.units_y = self.height.div_ceil(max_y * 8);
        for component in &mut self.components {
            if max_x % component.blocks_x != 0 || max_y % component.blocks_y != 0 {
                return Err(Error::Unsupported("the size of a component is not even"));
            }
            component.width = (self.width * component.blocks_x).div_ceil(max_x);
            component.height = (self.height * component.blocks_y).div_ceil(max_y);
            component.stride = self.units_x * component.blocks_x * 8;
            let length = component.stride * self.units_y * component.blocks_y * 8;
            component.pixels = allocate(length)?;
            if self.is_progressive {
                component
                    .values
                    .try_reserve_exact(length)
                    .map_err(|_| Error::TooLarge)?;
                component.values.resize(length, 0);
            }
        }
        Ok(())
    }

    /// The number of blocks in a unit for the largest component.
    fn max_blocks(&self) -> [usize; 2] {
        self.components.iter().fold([1; 2], |[x, y], component| {
            [x.max(component.blocks_x), y.max(component.blocks_y)]
        })
    }

    fn scan(&mut self) -> Result<(), Error> {
        const WRONG_SCAN: Error = Error::Corrupt("the header of a scan is wrong");
        let length = self.reader.u16_be();
        let count = self.reader.u8();
        if count == 0
            || usize::from(count) > self.components.len()
            || length != 6 + 2 * u16::from(count)
        {
            return Err(WRONG_SCAN);
        }
        let mut order = Vec::new();
        for _ in 0..count {
            let [id, codes] = self.reader.array();
            let mut components = self.components.iter_mut();
            let index = components.position(|component| component.id == id);
            let index = index.ok_or(WRONG_SCAN)?;
            let component = &mut self.components[index];
            component.dc_code = usize::from(codes >> 4);
            component.ac_code = usize::from(codes & 0xF);
            if component.dc_code > 3 || component.ac_code > 3 {
                return Err(WRONG_SCAN);
            }
            order.push(index);
        }
        let [start, end, bits] = self.reader.array();
        let scan = Scan {
            start: start.into(),
            end: end.into(),
            high: bits >> 4,
            low: bits & 0xF,
        };
        let is_valid = if self.is_progressive {
            start <= end && end <= 63 && scan.high <= 13 && scan.low <= 13
        } else {
            start == 0 && bits == 0
        };
        if !is_valid {
            return Err(WRONG_SCAN);
        }

        self.restart();
        if let [index] = *order {
            // Only blocks with pixels of the image are there.
            let Component { width, height, .. } = self.components[index];
            for y in 0..height.div_ceil(8) {
                for x in 0..width.div_ceil(8) {
                    self.block(index, x, y, scan)?;
                    if self.is_scan_over() {
                        return Ok(());
                    }
                }
            }
            return Ok(());
        }
        for unit_y in 0..self.units_y {
            for unit_x in 0..self.units_x {
                for &index in &order {
                    let Component {
                        blocks_x, blocks_y, ..
                    } = self.components[index];
                    for y in 0..blocks_y {
                        for x in 0..blocks_x {
                            let (x, y) = (unit_x * blocks_x + x, unit_y * blocks_y + y);
                            // Scans with more than one component have no other values.
                            self.block(index, x, y, Scan { start: 0, ..scan })?;
                        }
                    }
                }
                if self.is_scan_over() {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn restart(&mut self) {
        self.bits = Bits::default();
        for component in &mut self.components {
            component.dc = 0;
        }
        self.units_to_restart = match self.restart_interval {
            0 => u32::MAX,
            interval => interval,
        };
        self.empty_blocks = 0;
    }

    /// Counts the units up to the next restart marker. Without a marker there, the rest of the
    /// image stays as it is.
    fn is_scan_over(&mut self) -> bool {
        self.units_to_restart -= 1;
        if self.units_to_restart != 0 {
            return false;
        }
        self.bits.fill_to(24, &mut self.reader);
        if !matches!(self.bits.marker, Some(0xD0..=0xD7)) {
            return true;
        }
        self.restart();
        false
    }

    fn block(&mut self, index: usize, x: usize, y: usize, scan: Scan) -> Result<(), Error> {
        let component = &mut self.components[index];
        if !self.is_progressive {
            let block = self.baseline_block(index)?;
            let component = &mut self.components[index];
            let start = (y * component.stride + x) * 8;
            write_block(&mut component.pixels[start..], component.stride, &block);
            return Ok(());
        }
        let start = (y * component.stride / 8 + x) * 64;
        let block = (&mut component.values[start..][..64])
            .try_into()
            .expect("a block has 64 values");
        if scan.start == 0 {
            if scan.end != 0 {
                return Err(Error::Corrupt("a scan has too many values"));
            }
            let code = &self.dc_codes[component.dc_code];
            progressive_dc(
                block,
                &mut component.dc,
                scan,
                code,
                &mut self.bits,
                &mut self.reader,
            )
        } else {
            let code = &self.ac_codes[component.ac_code];
            let empty_blocks = &mut self.empty_blocks;
            if scan.high == 0 {
                first_ac(
                    block,
                    scan,
                    code,
                    empty_blocks,
                    &mut self.bits,
                    &mut self.reader,
                )
            } else {
                refine_ac(
                    block,
                    scan,
                    code,
                    empty_blocks,
                    &mut self.bits,
                    &mut self.reader,
                )
            }
        }
    }

    fn baseline_block(&mut self, index: usize) -> Result<Block, Error> {
        let component = &mut self.components[index];
        let (bits, reader) = (&mut self.bits, &mut self.reader);
        let quantization = &self.quantization[component.quantization];
        let mut block = [0; 64];
        let size = bits.symbol(&self.dc_codes[component.dc_code], reader)?;
        component.dc = component.dc.wrapping_add(bits.number(size, reader)?);
        block[0] = component.dc.wrapping_mul(quantization[0].into()) as i16;

        let code = &self.ac_codes[component.ac_code];
        let mut position = 1;
        while position < 64 {
            let (zeros, value) = if let Some(number) = bits.fast_number(code, reader) {
                (number.zeros, i32::from(number.value))
            } else {
                let symbol = bits.symbol(code, reader)?;
                match (symbol >> 4, symbol & 0xF) {
                    (15, 0) => {
                        position += 16;
                        continue;
                    }
                    (_, 0) => break,
                    (zeros, size) => (zeros, bits.number(size, reader)?),
                }
            };
            position += usize::from(zeros);
            let index = zigzag(position);
            block[index] = (value * i32::from(quantization[index])) as i16;
            position += 1;
        }
        Ok(block)
    }

    /// Turns the values into pixels when all scans are there.
    fn finish_progressive(&mut self) {
        for component in &mut self.components {
            let quantization = &self.quantization[component.quantization];
            let blocks = component.values.as_chunks::<64>().0;
            for y in 0..component.height.div_ceil(8) {
                for x in 0..component.width.div_ceil(8) {
                    let mut block = blocks[y * component.stride / 8 + x];
                    for (value, &factor) in block.iter_mut().zip(quantization) {
                        *value = value.wrapping_mul(factor.into());
                    }
                    let start = (y * component.stride + x) * 8;
                    write_block(&mut component.pixels[start..], component.stride, &block);
                }
            }
        }
    }

    /// Makes all components as large as the image, and converts the colors.
    fn image(&self) -> Result<Image, Error> {
        let mut image = Image::new(self.width as u32, self.height as u32)?;
        let max_blocks = self.max_blocks();
        let mut upsamplers: Vec<_> = self
            .components
            .iter()
            .map(|component| Upsampler::new(component, max_blocks, self.width))
            .collect();
        for output in image.rows() {
            for upsampler in &mut upsamplers {
                upsampler.next_row();
            }
            match upsamplers.as_slice() {
                [luma, blue, red] => {
                    let colors = luma.row().iter().zip(blue.row()).zip(red.row());
                    for (pixel, ((&luma, &blue), &red)) in output.iter_mut().zip(colors) {
                        *pixel = to_rgb(luma, blue, red);
                    }
                }
                [luma, ..] => {
                    for (pixel, &luma) in output.iter_mut().zip(luma.row()) {
                        *pixel = [luma, luma, luma, 0xFF];
                    }
                }
                [] => {}
            }
        }
        Ok(image)
    }
}

fn progressive_dc(
    block: &mut Block,
    dc: &mut i32,
    scan: Scan,
    code: &Code,
    bits: &mut Bits,
    reader: &mut Reader<'_>,
) -> Result<(), Error> {
    bits.fill_to(16, reader);
    if scan.high == 0 {
        block.fill(0);
        let size = bits.symbol(code, reader)?;
        *dc = dc.wrapping_add(bits.number(size, reader)?);
        block[0] = dc.wrapping_shl(scan.low.into()) as i16;
    } else if bits.flag(reader) {
        block[0] = block[0].wrapping_add(1 << scan.low);
    }
    Ok(())
}

/// Reads the upper bits of the values.
fn first_ac(
    block: &mut Block,
    scan: Scan,
    code: &Code,
    empty_blocks: &mut u32,
    bits: &mut Bits,
    reader: &mut Reader<'_>,
) -> Result<(), Error> {
    if *empty_blocks != 0 {
        *empty_blocks -= 1;
        return Ok(());
    }
    let mut position = scan.start;
    while position <= scan.end {
        let (zeros, value) = if let Some(number) = bits.fast_number(code, reader) {
            (number.zeros, i32::from(number.value))
        } else {
            let symbol = bits.symbol(code, reader)?;
            match (symbol >> 4, symbol & 0xF) {
                (15, 0) => {
                    position += 16;
                    continue;
                }
                (size, 0) => {
                    *empty_blocks = (1 << size) - 1 + bits.take(size.into(), reader);
                    break;
                }
                (zeros, size) => (zeros, bits.number(size, reader)?),
            }
        };
        position += usize::from(zeros);
        block[zigzag(position)] = (value << scan.low) as i16;
        position += 1;
    }
    Ok(())
}

/// Reads one more bit of the values, and new values that are small.
fn refine_ac(
    block: &mut Block,
    scan: Scan,
    code: &Code,
    empty_blocks: &mut u32,
    bits: &mut Bits,
    reader: &mut Reader<'_>,
) -> Result<(), Error> {
    let bit = 1i16 << scan.low;
    let refine = |value: &mut i16, bits: &mut Bits, reader: &mut Reader<'_>| {
        if bits.flag(reader) && *value & bit == 0 {
            *value = value.wrapping_add(if *value > 0 { bit } else { -bit });
        }
    };
    let mut positions = scan.start..=scan.end;
    if *empty_blocks != 0 {
        *empty_blocks -= 1;
        for position in positions {
            let value = &mut block[zigzag(position)];
            if *value != 0 {
                refine(value, bits, reader);
            }
        }
        return Ok(());
    }
    while !positions.is_empty() {
        let symbol = bits.symbol(code, reader)?;
        let (mut zeros, new) = match (symbol >> 4, symbol & 0xF) {
            (15, 0) => (15, 0),
            (size, 0) => {
                *empty_blocks = (1 << size) - 1 + bits.take(size.into(), reader);
                // The rest of the block has no new values.
                (64, 0)
            }
            (zeros, 1) => (zeros, if bits.flag(reader) { bit } else { -bit }),
            _ => return Err(Error::Corrupt("a value is too large")),
        };
        for position in positions.by_ref() {
            let value = &mut block[zigzag(position)];
            if *value != 0 {
                refine(value, bits, reader);
            } else if zeros == 0 {
                *value = new;
                break;
            } else {
                zeros -= 1;
            }
        }
    }
    Ok(())
}

/// Converts brightness and the two colors, with 12 bits after the point.
fn to_rgb(luma: u8, blue: u8, red: u8) -> [u8; 4] {
    const fn fixed(value: f32) -> i32 {
        ((value * 4096.0 + 0.5) as i32) << 8
    }
    const RED: i32 = fixed(1.402);
    const RED_TO_GREEN: i32 = -fixed(0.71414);
    const BLUE_TO_GREEN: i32 = -fixed(0.34414);
    const BLUE: i32 = fixed(1.772);
    let luma = (i32::from(luma) << 20) + (1 << 19);
    let (blue, red) = (i32::from(blue) - 128, i32::from(red) - 128);
    let byte = |value: i32| (value >> 20).clamp(0, 0xFF) as u8;
    [
        byte(luma + red * RED),
        // The low bits are cut off, like in the versions with vector instructions.
        byte(luma + red * RED_TO_GREEN + ((blue * BLUE_TO_GREEN) & !0xFFFF)),
        byte(luma + blue * BLUE),
        0xFF,
    ]
}
