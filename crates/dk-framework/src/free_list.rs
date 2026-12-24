// SPDX-License-Identifier: Zlib
// Copyright (C) 2020 fincs

//! Which parts of the blocks of a pool are free.

use alloc::collections::{BTreeMap, BTreeSet};
use core::ops::Range;

#[derive(Debug, Default)]
pub(crate) struct FreeList {
    /// The end of each free range, by its block and start.
    ends: BTreeMap<(usize, u32), u32>,
    /// Size, block and start of the same ranges.
    sizes: BTreeSet<(u32, usize, u32)>,
}

impl FreeList {
    /// Takes a part of the smallest range that it fits in. Returns its block and start.
    ///
    /// `alignment` is a power of two.
    pub fn take(&mut self, size: u32, alignment: u32) -> Option<(usize, u32)> {
        let mut candidates = self.sizes.range((size, 0, 0)..);
        let (block, free, start) = candidates.find_map(|&(length, block, first)| {
            let start = first.checked_next_multiple_of(alignment)?;
            let end = first + length;
            (start <= end && size <= end - start).then_some((block, first..end, start))
        })?;
        self.remove(block, free.start);
        self.insert(block, free.start..start);
        self.insert(block, start + size..free.end);
        Some((block, start))
    }

    /// Gives a range back, and joins it with the free ranges next to it.
    pub fn give(&mut self, block: usize, range: Range<u32>) {
        let mut joined = range;
        let before = self.ends.range(..(block, joined.start)).next_back();
        if let Some((&(other, start), &end)) = before
            && other == block
            && end == joined.start
        {
            self.remove(block, start);
            joined.start = start;
        }
        if let Some(end) = self.remove(block, joined.end) {
            joined.end = end;
        }
        self.insert(block, joined);
    }

    fn insert(&mut self, block: usize, range: Range<u32>) {
        if !range.is_empty() {
            self.ends.insert((block, range.start), range.end);
            self.sizes
                .insert((range.end - range.start, block, range.start));
        }
    }

    fn remove(&mut self, block: usize, start: u32) -> Option<u32> {
        let end = self.ends.remove(&(block, start))?;
        self.sizes.remove(&(end - start, block, start));
        Some(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_range_that_fits_is_used() {
        let mut list = FreeList::default();
        list.give(0, 0..0x1000);
        list.give(1, 0..0x100);
        assert_eq!(list.take(0x80, 4), Some((1, 0)));
        assert_eq!(list.take(0x81, 4), Some((0, 0)));
        assert_eq!(list.take(0x80, 4), Some((1, 0x80)));
        assert_eq!(list.take(0x1000, 4), None);
    }

    #[test]
    fn the_space_before_an_aligned_range_stays_free() {
        let mut list = FreeList::default();
        list.give(0, 0x10..0x300);
        assert_eq!(list.take(0x100, 0x100), Some((0, 0x100)));
        assert_eq!(list.take(0x100, 0x100), Some((0, 0x200)));
        assert_eq!(list.take(0xF0, 0x10), Some((0, 0x10)));
        assert_eq!(list.take(1, 1), None);
    }

    #[test]
    fn a_larger_range_is_used_when_the_alignment_needs_it() {
        let mut list = FreeList::default();
        list.give(0, 0x10..0x120);
        list.give(1, 0..0x1000);
        assert_eq!(list.take(0x100, 0x100), Some((1, 0)));
    }

    #[test]
    fn neighbors_become_one_range() {
        for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [2, 1, 0], [2, 0, 1]] {
            let mut list = FreeList::default();
            // The same offsets in other blocks are no neighbors.
            list.give(2, 0..0x100);
            list.give(0, 0x100..0x200);
            for index in order {
                list.give(1, index * 0x100..(index + 1) * 0x100);
            }
            assert_eq!(list.ends.len(), 3);
            assert_eq!(list.take(0x300, 0x100), Some((1, 0)));
            assert_eq!(list.take(0x300, 0x100), None);
        }
    }
}
