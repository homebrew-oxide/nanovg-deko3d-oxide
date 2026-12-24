// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! The images that the examples draw to.

use deko3d::{
    ClearValue, ColorMask, ColorState, ColorWriteState, CommandBuffer, CommandList, Device, Image,
    ImageFlags, ImageFormat, ImageLayout, ImageLayoutConfig, MemBlockFlags, RasterizerState,
    Result, Scissor, Viewport,
};
use dk_framework::{MemPool, Slice};
use nx::Horizon;

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 720;
const IMAGE_COUNT: usize = 2;
const BACKGROUND: [f32; 4] = [0.2, 0.3, 0.3, 1.0];

pub struct Screen {
    pub images: [Image<Horizon>; IMAGE_COUNT],
    /// Binds and clears an image, together with the stencil buffer.
    pub start: [CommandList<Horizon>; IMAGE_COUNT],
    _memory: [Slice<Horizon>; IMAGE_COUNT + 1],
}

impl Screen {
    pub fn new(device: &Device<Horizon>) -> Result<Self> {
        let flags = MemBlockFlags::GPU_CACHED | MemBlockFlags::IMAGE;
        let pool = MemPool::new(device, flags, 16 * 1024 * 1024);
        let image = |format, flags| {
            let layout = ImageLayout::new(&ImageLayoutConfig {
                flags: ImageFlags::USAGE_RENDER | ImageFlags::HW_COMPRESSION | flags,
                ..ImageLayoutConfig::new(format, WIDTH, HEIGHT)
            })?;
            let memory = pool.allocate(layout.size() as u32, layout.alignment())?;
            Result::Ok((
                Image::new(&layout, memory.block(), memory.offset())?,
                memory,
            ))
        };
        let (first, first_memory) = image(ImageFormat::Rgba8Unorm, ImageFlags::USAGE_PRESENT)?;
        let (second, second_memory) = image(ImageFormat::Rgba8Unorm, ImageFlags::USAGE_PRESENT)?;
        let (stencil, stencil_memory) = image(ImageFormat::S8, ImageFlags::empty())?;

        let mut commands = CommandBuffer::new(device);
        let mut start = |image: &Image<Horizon>| {
            commands.bind_render_targets(&[&image.view()], Some(&stencil.view()));
            commands.set_viewports(
                0,
                &[Viewport {
                    x: 0.0,
                    y: 0.0,
                    width: WIDTH as f32,
                    height: HEIGHT as f32,
                    near: 0.0,
                    far: 1.0,
                }],
            );
            commands.set_scissors(
                0,
                &[Scissor {
                    x: 0,
                    y: 0,
                    width: WIDTH,
                    height: HEIGHT,
                }],
            );
            commands.bind_rasterizer_state(&RasterizerState::default());
            commands.bind_color_state(&ColorState::default());
            commands.bind_color_write_state(&ColorWriteState::default());
            commands.clear_color(0, ColorMask::RGBA, ClearValue::Float(BACKGROUND));
            commands.clear_depth_stencil(None, 0xFF, 0);
            commands.finish()
        };
        Ok(Self {
            start: [start(&first)?, start(&second)?],
            images: [first, second],
            _memory: [first_memory, second_memory, stencil_memory],
        })
    }
}
