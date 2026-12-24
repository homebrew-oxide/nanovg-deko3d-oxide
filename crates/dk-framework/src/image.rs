// SPDX-License-Identifier: Zlib
// Copyright (C) 2020 fincs

//! Images that come from somewhere else.

use deko3d::{
    BlitFlags, CommandBuffer, IMAGE_LINEAR_STRIDE_ALIGNMENT, Image, ImageDescriptor, ImageLayout,
    ImageLayoutConfig, ImageRect, Queue, Result,
};
use nx_sf::Kernel;

use crate::pool::{MemPool, Slice};

/// An image in a memory pool.
#[doc(alias = "CExternalImage")]
#[allow(missing_debug_implementations)]
pub struct ExternalImage<K: Kernel> {
    image: Image<K>,
    descriptor: ImageDescriptor<K>,
    _memory: Slice<K>,
}

impl<K: Kernel> ExternalImage<K> {
    /// Copies the pixels to the GPU, and waits until the queue is done.
    ///
    /// `pixels` has the rows from top to bottom without a gap. `images` is a pool for images, and
    /// `scratch` is one that the processor can write to.
    pub fn new(
        images: &MemPool<K>,
        scratch: &MemPool<K>,
        queue: &mut Queue<K>,
        pixels: &[u8],
        config: &ImageLayoutConfig,
    ) -> Result<Self> {
        let buffer = scratch.allocate(pixels.len() as u32, IMAGE_LINEAR_STRIDE_ALIGNMENT)?;
        buffer.write(0, pixels)?;
        let layout = ImageLayout::new(config)?;
        let memory = images.allocate(layout.size() as u32, layout.alignment())?;
        let image = Image::new(&layout, memory.block(), memory.offset())?;
        let descriptor = image.view().descriptor(false, false)?;

        let mut commands = CommandBuffer::new(queue.device());
        let [width, height, _] = layout.dimensions();
        commands.copy_buffer_to_image(
            &(&*buffer).into(),
            &image.view(),
            &ImageRect::new(width, height),
            BlitFlags::empty(),
        );
        queue.submit(&commands.finish()?)?;
        queue.wait_idle()?;
        Ok(Self {
            image,
            descriptor,
            _memory: memory,
        })
    }

    pub fn image(&self) -> &Image<K> {
        &self.image
    }

    pub fn descriptor(&self) -> &ImageDescriptor<K> {
        &self.descriptor
    }
}
