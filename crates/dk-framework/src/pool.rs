// SPDX-License-Identifier: Zlib
// Copyright (C) 2020 fincs

//! Many small pieces of memory in a few large blocks.

use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::fmt;
use core::ops::Deref;

use deko3d::{
    BlockRange, Device, MEMBLOCK_ALIGNMENT, MemBlock, MemBlockFlags, Result,
    SHADER_CODE_UNUSABLE_SIZE,
};
use nx_sf::Kernel;

use crate::free_list::FreeList;

#[doc(alias = "DefaultBlockSize")]
pub const DEFAULT_BLOCK_SIZE: u32 = 0x80_0000;

struct Blocks<K: Kernel> {
    blocks: Vec<MemBlock<K>>,
    free: FreeList,
}

/// Memory for the GPU. All of it has the same flags.
///
/// The memory of a block is freed with the pool and the last [`Slice`].
#[doc(alias = "CMemPool")]
pub struct MemPool<K: Kernel> {
    device: Device<K>,
    flags: MemBlockFlags,
    block_size: u32,
    blocks: Rc<RefCell<Blocks<K>>>,
}

impl<K: Kernel> MemPool<K> {
    /// `block_size` is how much memory the pool gets at once. A slice can be larger than that.
    pub fn new(device: &Device<K>, flags: MemBlockFlags, block_size: u32) -> Self {
        Self {
            device: device.clone(),
            flags,
            block_size,
            blocks: Rc::new(RefCell::new(Blocks {
                blocks: Vec::new(),
                free: FreeList::default(),
            })),
        }
    }

    /// Takes memory from the pool. The size is rounded up to a multiple of the alignment.
    ///
    /// The memory has the content of its last user, or zeros.
    ///
    /// # Panics
    ///
    /// If `alignment` is not a power of two.
    pub fn allocate(&self, size: u32, alignment: u32) -> Result<Slice<K>> {
        assert!(alignment.is_power_of_two(), "the alignment is wrong");
        // A block of this size does not exist, so creating it fails.
        let round_up = |size: u32, to: u32| size.checked_next_multiple_of(to).unwrap_or(u32::MAX);
        let size = round_up(size.max(1), alignment);
        let blocks = &mut *self.blocks.borrow_mut();
        let (index, start) = match blocks.free.take(size, alignment) {
            Some(place) => place,
            None => {
                let unusable = if self.flags.contains(MemBlockFlags::CODE) {
                    SHADER_CODE_UNUSABLE_SIZE
                } else {
                    0
                };
                let whole = size.saturating_add(unusable).max(self.block_size);
                let whole = round_up(whole, MEMBLOCK_ALIGNMENT);
                let block = MemBlock::new(&self.device, whole, self.flags)?;
                let index = blocks.blocks.len();
                blocks.blocks.push(block);
                blocks.free.give(index, size..whole - unusable);
                (index, 0)
            }
        };
        Ok(Slice {
            range: blocks.blocks[index].range(start..start + size)?,
            index,
            blocks: self.blocks.clone(),
        })
    }
}

impl<K: Kernel> fmt::Debug for MemPool<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemPool")
            .field("flags", &self.flags)
            .field("block_size", &self.block_size)
            .field("free", &self.blocks.borrow().free)
            .finish_non_exhaustive()
    }
}

/// A part of a pool. It goes back to the pool when it is dropped, and somebody else can get it
/// then, so wait until the GPU does not use it any more.
#[doc(alias("Handle", "CMemPool::Handle"))]
pub struct Slice<K: Kernel> {
    range: BlockRange<K>,
    index: usize,
    blocks: Rc<RefCell<Blocks<K>>>,
}

impl<K: Kernel> Deref for Slice<K> {
    type Target = BlockRange<K>;

    fn deref(&self) -> &BlockRange<K> {
        &self.range
    }
}

impl<K: Kernel> Drop for Slice<K> {
    fn drop(&mut self) {
        let start = self.range.offset();
        let range = start..start + self.range.size();
        self.blocks.borrow_mut().free.give(self.index, range);
    }
}

impl<K: Kernel> fmt::Debug for Slice<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Slice")
            .field("block", &self.index)
            .field("offset", &self.range.offset())
            .field("size", &self.range.size())
            .finish_non_exhaustive()
    }
}
