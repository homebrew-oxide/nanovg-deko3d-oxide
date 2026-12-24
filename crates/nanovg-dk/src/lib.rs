// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! Draws the frames of [`nanovg`] with [`deko3d`]. This is a rewrite of [nanovg-deko3d] and not the
//! original software.
//!
//! ```no_run
//! use nanovg::{Color, Context, Flags};
//! use nanovg_dk::Renderer;
//! # use nx_sf::Kernel;
//!
//! # fn draw<K: Kernel>(queue: &mut deko3d::Queue<K>) -> deko3d::Result<()> {
//! let mut renderer = Renderer::new(queue.device())?;
//! let mut context = Context::new(Flags::ANTIALIAS | Flags::STENCIL_STROKES);
//!
//! context.begin_frame(1280.0, 720.0, 1.0);
//! context.circle(640.0, 360.0, 100.0);
//! context.fill_color(Color::rgb(255, 192, 0));
//! context.fill();
//! renderer.draw(queue, context.end_frame())
//! # }
//! ```
//!
//! [nanovg-deko3d]: https://github.com/Adubbz/nanovg-deko3d

#![no_std]
#![deny(unsafe_code)]

extern crate alloc;

mod state;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::Range;
use core::slice;

use bytemuck::{bytes_of, cast_slice};
use deko3d::{
    Barrier, BlitFlags, BlockRange, ColorState, ColorWriteState, CommandBuffer, CompareOp, Device,
    Face, Fence, Image, ImageDescriptorSet, ImageFlags, ImageFormat, ImageLayout,
    ImageLayoutConfig, ImageRect, InvalidateFlags, MEMBLOCK_ALIGNMENT, MemBlock, MemBlockFlags,
    Primitive, Queue, RasterizerState, Result, SamplerDescriptorSet, Shader, Stage, StageFlags,
    StencilOp, UNIFORM_BUF_ALIGNMENT, VtxBufferState, make_texture_handle,
};
use nanovg::{
    Call, Contour, Flags, Frame, ImageId, ImageInfo, ImageUpdate, Shape, Uniforms, Vertex,
};
use nx_sf::Kernel;

use crate::state::{
    ATTRIBUTES, SAMPLERS, blend_state, flat_state, sampler, sampler_index, stencil_state,
};

/// How many images there can be at the same time. More of them are not drawn.
pub const MAX_IMAGES: u32 = 0x1000;

/// The vertices of one frame.
struct VertexBuffer<K: Kernel> {
    block: MemBlock<K>,
    /// Signaled when the GPU has read the vertices.
    is_free: Option<Fence<K>>,
}

struct Texture<K: Kernel> {
    image: Image<K>,
    /// Its place in the descriptors.
    slot: u32,
    sampler: u32,
}

/// Draws frames to the render target that is bound to the queue.
///
/// The viewport and the scissor have to cover the picture. Next to the color, the target needs a
/// stencil buffer that is 0 everywhere, and [`draw`](Self::draw) leaves it that way. The shaders
/// and all other states of the queue are different after it.
#[doc(alias = "DkRenderer")]
#[allow(missing_debug_implementations)]
pub struct Renderer<K: Kernel> {
    commands: CommandBuffer<K>,
    vertex_shader: Shader<K>,
    smooth_shader: Shader<K>,
    /// For frames without [`Flags::ANTIALIAS`].
    sharp_shader: Shader<K>,
    view_uniforms: BlockRange<K>,
    uniforms: BlockRange<K>,
    descriptors: ImageDescriptorSet<K>,
    samplers: SamplerDescriptorSet<K>,
    textures: BTreeMap<ImageId, Texture<K>>,
    free_slots: Vec<u32>,
    /// The GPU can still read one while the next frame is written to the other.
    vertices: [Option<VertexBuffer<K>>; 2],
}

fn new_block<K: Kernel>(device: &Device<K>, size: usize) -> Result<MemBlock<K>> {
    let size = (size as u32).max(1).next_multiple_of(MEMBLOCK_ALIGNMENT);
    MemBlock::new(device, size, MemBlockFlags::default())
}

/// The file has to be one of `shaders`.
fn load_shader<K: Kernel>(device: &Device<K>, file: &[u8]) -> Result<Shader<K>> {
    // SAFETY: the shaders of this crate only use their inputs, the two uniform buffers, and the
    // texture.
    #[allow(unsafe_code)]
    unsafe {
        Shader::load(device, file)
    }
}

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".dksh"))
    };
}

impl<K: Kernel> Renderer<K> {
    #[doc(alias = "nvgCreateDk")]
    pub fn new(device: &Device<K>) -> Result<Self> {
        let samplers = SamplerDescriptorSet::new(device, SAMPLERS)?;
        for index in 0..SAMPLERS {
            samplers.write(index, &sampler(index).descriptor())?;
        }
        let uniforms = new_block(device, 1)?;
        Ok(Self {
            commands: CommandBuffer::new(device),
            vertex_shader: load_shader(device, shader!("fill_vsh"))?,
            smooth_shader: load_shader(device, shader!("fill_aa_fsh"))?,
            sharp_shader: load_shader(device, shader!("fill_fsh"))?,
            view_uniforms: uniforms.range(0..UNIFORM_BUF_ALIGNMENT)?,
            uniforms: uniforms.range(UNIFORM_BUF_ALIGNMENT..UNIFORM_BUF_ALIGNMENT * 2)?,
            descriptors: ImageDescriptorSet::new(device, MAX_IMAGES)?,
            samplers,
            textures: BTreeMap::new(),
            free_slots: (0..MAX_IMAGES).rev().collect(),
            vertices: [None, None],
        })
    }

    /// Submits the commands for a frame.
    ///
    /// The renderer has to get all frames of a [`nanovg::Context`] in their order, because later
    /// ones use the images of earlier ones.
    pub fn draw(&mut self, queue: &mut Queue<K>, frame: &Frame) -> Result<()> {
        self.update_images(queue, &frame.images)?;
        if frame.calls.is_empty() {
            return Ok(());
        }
        self.vertices.swap(0, 1);
        let vertices = self.write_vertices(queue.device(), &frame.vertices)?;
        self.bind_state(&vertices, frame);
        for call in &frame.calls {
            self.record(call, frame);
        }
        let done = queue.submit(&self.commands.finish()?)?;
        if let Some(buffer) = &mut self.vertices[0] {
            buffer.is_free = Some(done);
        }
        Ok(())
    }

    fn write_vertices(&mut self, device: &Device<K>, vertices: &[Vertex]) -> Result<BlockRange<K>> {
        let bytes: &[u8] = cast_slice(vertices);
        let buffer = match self.vertices[0].take() {
            Some(buffer) if buffer.block.size() as usize >= bytes.len() => {
                if let Some(is_free) = &buffer.is_free {
                    is_free.wait(None)?;
                }
                buffer
            }
            _ => VertexBuffer {
                block: new_block(device, bytes.len())?,
                is_free: None,
            },
        };
        buffer.block.write(0, bytes)?;
        let range = buffer.block.whole();
        self.vertices[0] = Some(buffer);
        Ok(range)
    }

    fn update_images(&mut self, queue: &mut Queue<K>, updates: &[ImageUpdate]) -> Result<()> {
        if updates.is_empty() {
            return Ok(());
        }
        // The last frame can still use the images and their descriptors.
        queue.wait_idle()?;
        for update in updates {
            match update {
                ImageUpdate::Create { id, info } => self.create_image(queue.device(), *id, info)?,
                ImageUpdate::Write { id, rows, pixels } => {
                    self.write_rows(queue.device(), *id, rows, pixels)?;
                }
                ImageUpdate::Delete { id } => {
                    let slot = self.textures.remove(id).map(|texture| texture.slot);
                    self.free_slots.extend(slot);
                }
            }
        }
        let invalidate = InvalidateFlags::IMAGE | InvalidateFlags::DESCRIPTORS;
        self.commands.barrier(Barrier::Full, invalidate);
        queue.submit(&self.commands.finish()?)?;
        Ok(())
    }

    fn create_image(&mut self, device: &Device<K>, id: ImageId, info: &ImageInfo) -> Result<()> {
        let format = match info.format {
            nanovg::ImageFormat::Alpha => ImageFormat::R8Unorm,
            nanovg::ImageFormat::Rgba => ImageFormat::Rgba8Unorm,
        };
        let layout = ImageLayout::new(&ImageLayoutConfig {
            flags: ImageFlags::empty(),
            ..ImageLayoutConfig::new(format, info.width, info.height)
        })?;
        let size = (layout.size() as u32).next_multiple_of(MEMBLOCK_ALIGNMENT);
        let flags = MemBlockFlags::default() | MemBlockFlags::IMAGE;
        let image = Image::new(&layout, &MemBlock::new(device, size, flags)?, 0)?;
        let descriptor = image.view().descriptor(false, false)?;
        if let Some(slot) = self.free_slots.pop() {
            self.descriptors.write(slot, &descriptor)?;
            let texture = Texture {
                image,
                slot,
                sampler: sampler_index(info.flags),
            };
            self.textures.insert(id, texture);
        }
        Ok(())
    }

    fn write_rows(
        &mut self,
        device: &Device<K>,
        id: ImageId,
        rows: &Range<u32>,
        pixels: &[u8],
    ) -> Result<()> {
        let Some(Texture { image, .. }) = self.textures.get(&id) else {
            return Ok(());
        };
        let block = new_block(device, pixels.len())?;
        block.write(0, pixels)?;
        let area = ImageRect {
            y: rows.start,
            ..ImageRect::new(image.layout().dimensions()[0], rows.end - rows.start)
        };
        self.commands.copy_buffer_to_image(
            &(&block.whole()).into(),
            &image.view(),
            &area,
            BlitFlags::empty(),
        );
        Ok(())
    }

    fn bind_state(&mut self, vertices: &BlockRange<K>, frame: &Frame) {
        let fragment_shader = if frame.flags.contains(Flags::ANTIALIAS) {
            &self.smooth_shader
        } else {
            &self.sharp_shader
        };
        let commands = &mut self.commands;
        commands.bind_shaders(
            StageFlags::GRAPHICS,
            &[&self.vertex_shader, fragment_shader],
        );
        commands.bind_image_descriptor_set(&self.descriptors);
        commands.bind_sampler_descriptor_set(&self.samplers);
        commands.bind_vtx_attrib_state(&ATTRIBUTES);
        commands.bind_vtx_buffer_state(&[VtxBufferState {
            stride: size_of::<Vertex>() as u32,
            divisor: 0,
        }]);
        commands.bind_vtx_buffers(0, slice::from_ref(vertices));
        commands.push_constants(&self.view_uniforms, 0, bytes_of(&frame.view));
        commands.bind_uniform_buffers(Stage::Vertex, 0, slice::from_ref(&self.view_uniforms));
        commands.bind_uniform_buffers(Stage::Fragment, 0, slice::from_ref(&self.uniforms));
        commands.bind_rasterizer_state(&RasterizerState::default());
        commands.bind_color_write_state(&ColorWriteState::default());
        commands.bind_depth_stencil_state(&flat_state());
        commands.set_stencil(Face::FrontAndBack, 0xFF, 0, 0xFF);
        commands.bind_color_state(&ColorState {
            blend_enable_mask: 1,
            ..ColorState::default()
        });
    }

    fn set_uniforms(&mut self, uniforms: &Uniforms) {
        self.commands
            .push_constants(&self.uniforms, 0, bytes_of(uniforms));
    }

    fn set_stencil(&mut self, compare: CompareOp, fail: StencilOp, pass: [StencilOp; 2]) {
        self.commands
            .bind_depth_stencil_state(&stencil_state(compare, fail, pass));
    }

    fn draw_vertices(&mut self, primitive: Primitive, vertices: &Range<u32>) {
        let count = vertices.end - vertices.start;
        if count > 0 {
            self.commands.draw(primitive, count, 1, vertices.start, 0);
        }
    }

    fn draw_strokes(&mut self, contours: &[Contour]) {
        for contour in contours {
            self.draw_vertices(Primitive::TriangleStrip, &contour.stroke);
        }
    }

    fn record(&mut self, call: &Call, frame: &Frame) {
        self.commands
            .bind_blend_states(0, &[blend_state(call.blend)]);
        if let Some(texture) = call.image.and_then(|id| self.textures.get(&id)) {
            let handle = make_texture_handle(texture.slot, texture.sampler);
            self.commands.bind_textures(Stage::Fragment, 0, &[handle]);
        }
        match &call.shape {
            Shape::Fill { contours, bounds } => {
                self.record_fill(&frame.contours[contours.clone()], bounds, &call.uniforms);
            }
            Shape::ConvexFill { contours } => {
                self.set_uniforms(&call.uniforms);
                for contour in &frame.contours[contours.clone()] {
                    self.draw_vertices(Primitive::TriangleFan, &contour.fill);
                    self.draw_vertices(Primitive::TriangleStrip, &contour.stroke);
                }
            }
            Shape::Stroke { contours } => {
                let contours = &frame.contours[contours.clone()];
                if frame.flags.contains(Flags::STENCIL_STROKES) {
                    self.record_stencil_stroke(contours, &call.uniforms);
                } else {
                    self.set_uniforms(&call.uniforms);
                    self.draw_strokes(contours);
                }
            }
            Shape::Triangles { vertices } => {
                self.set_uniforms(&call.uniforms);
                self.draw_vertices(Primitive::Triangles, vertices);
            }
        }
    }

    #[doc(alias = "DrawFill")]
    fn record_fill(&mut self, contours: &[Contour], bounds: &Range<u32>, uniforms: &Uniforms) {
        // Count how often the contours go around each pixel.
        let count = [StencilOp::IncrWrap, StencilOp::DecrWrap];
        self.set_stencil(CompareOp::Always, StencilOp::Keep, count);
        self.commands
            .bind_color_write_state(&ColorWriteState { masks: 0 });
        self.commands.bind_rasterizer_state(&RasterizerState {
            cull_mode: Face::None,
            ..RasterizerState::default()
        });
        self.set_uniforms(&Uniforms::STENCIL);
        for contour in contours {
            self.draw_vertices(Primitive::TriangleFan, &contour.fill);
        }
        self.commands
            .bind_color_write_state(&ColorWriteState::default());
        self.commands
            .bind_rasterizer_state(&RasterizerState::default());
        self.set_uniforms(uniforms);

        // The smooth edges outside of the shape. There are none in a sharp frame.
        self.set_stencil(CompareOp::Equal, StencilOp::Keep, [StencilOp::Keep; 2]);
        self.draw_strokes(contours);

        // The inside. This also clears the stencil buffer.
        self.set_stencil(CompareOp::NotEqual, StencilOp::Zero, [StencilOp::Zero; 2]);
        self.draw_vertices(Primitive::TriangleStrip, bounds);
        self.commands.bind_depth_stencil_state(&flat_state());
    }

    /// Draws each pixel once, even if the stroke crosses itself.
    #[doc(alias = "DrawStroke")]
    fn record_stencil_stroke(&mut self, contours: &[Contour], uniforms: &Uniforms) {
        self.set_uniforms(&uniforms.opaque_part());
        self.set_stencil(CompareOp::Equal, StencilOp::Keep, [StencilOp::Incr; 2]);
        self.draw_strokes(contours);

        // The smooth edges, where the opaque part is not.
        self.set_uniforms(uniforms);
        self.set_stencil(CompareOp::Equal, StencilOp::Keep, [StencilOp::Keep; 2]);
        self.draw_strokes(contours);

        self.commands
            .bind_color_write_state(&ColorWriteState { masks: 0 });
        self.set_stencil(CompareOp::Always, StencilOp::Zero, [StencilOp::Zero; 2]);
        self.draw_strokes(contours);
        self.commands
            .bind_color_write_state(&ColorWriteState::default());
        self.commands.bind_depth_stencil_state(&flat_state());
    }
}
