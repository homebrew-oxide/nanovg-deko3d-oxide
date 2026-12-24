// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

//! Reads numbers from a file.

/// A position in a file. After the end, there are zeros.
#[derive(Clone, Debug)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub fn is_at_end(&self) -> bool {
        self.data.is_empty()
    }

    pub fn u8(&mut self) -> u8 {
        self.array::<1>()[0]
    }

    pub fn array<const N: usize>(&mut self) -> [u8; N] {
        let mut array = [0; N];
        let length = N.min(self.data.len());
        array[..length].copy_from_slice(&self.data[..length]);
        self.data = &self.data[length..];
        array
    }

    pub fn u16_be(&mut self) -> u16 {
        u16::from_be_bytes(self.array())
    }

    pub fn u32_be(&mut self) -> u32 {
        u32::from_be_bytes(self.array())
    }

    pub fn u16_le(&mut self) -> u16 {
        u16::from_le_bytes(self.array())
    }

    pub fn u32_le(&mut self) -> u32 {
        u32::from_le_bytes(self.array())
    }

    pub fn skip(&mut self, length: usize) {
        self.data = self.data.get(length..).unwrap_or_default();
    }

    /// Returns `None` if there are not enough bytes, and stays where it is then.
    pub fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.data.split_at_checked(length)?;
        self.data = rest;
        Some(taken)
    }

    /// Everything that was not read.
    pub fn rest(&self) -> &'a [u8] {
        self.data
    }
}
