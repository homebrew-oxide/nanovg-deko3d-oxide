// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! Draws frames into memory with the same steps as the GPU, so that tests can look at them.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use libm::{fabsf, floorf, roundf, sqrtf};

use crate::frame::ShaderKind;
use crate::{
    Blend, BlendFactor, Contour, Flags, Frame, ImageFlags, ImageFormat, ImageId, ImageInfo,
    ImageUpdate, Shape, Uniforms, Vertex,
};

/// Steps between two pixels for the corners of triangles.
const SUBPIXELS: i64 = 256;

#[derive(Clone, Debug)]
struct Image {
    info: ImageInfo,
    pixels: Vec<u8>,
}

impl Image {
    /// Mixes the four pixels around a position.
    fn sample(&self, [u, v]: [f32; 2]) -> [f32; 4] {
        let ImageInfo {
            width,
            height,
            flags,
            ..
        } = self.info;
        let (x, y) = (u * width as f32, v * height as f32);
        let wrap = |position: f32, size: u32, is_repeated: bool| {
            let position = floorf(position) as i64;
            if is_repeated {
                position.rem_euclid(i64::from(size)) as usize
            } else {
                position.clamp(0, i64::from(size) - 1) as usize
            }
        };
        let pixel = |x: f32, y: f32| {
            let column = wrap(x, width, flags.contains(ImageFlags::REPEAT_X));
            let row = wrap(y, height, flags.contains(ImageFlags::REPEAT_Y));
            let index = row * width as usize + column;
            match self.info.format {
                ImageFormat::Alpha => [f32::from(self.pixels[index]) / 255.0, 0.0, 0.0, 1.0],
                ImageFormat::Rgba => {
                    core::array::from_fn(|part| f32::from(self.pixels[index * 4 + part]) / 255.0)
                }
            }
        };
        if flags.contains(ImageFlags::NEAREST) {
            return pixel(x, y);
        }
        let (left, top) = (floorf(x - 0.5), floorf(y - 0.5));
        let (across, down) = (x - 0.5 - left, y - 0.5 - top);
        let upper = mix(pixel(left, top), pixel(left + 1.0, top), across);
        let lower = mix(pixel(left, top + 1.0), pixel(left + 1.0, top + 1.0), across);
        mix(upper, lower, down)
    }
}

fn mix(from: [f32; 4], to: [f32; 4], amount: f32) -> [f32; 4] {
    core::array::from_fn(|part| from[part] * (1.0 - amount) + to[part] * amount)
}

/// A pixel of a triangle, with the values between its corners.
#[derive(Clone, Copy, Debug)]
struct Fragment {
    index: usize,
    position: [f32; 2],
    texture: [f32; 2],
    is_front: bool,
}

/// What happens to the pixels of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stencil {
    Off,
    /// Adds front sides and takes away back sides, without a color.
    Count,
    /// Draws where the count is 0.
    Outside,
    /// Draws where the count is not 0, and sets it to 0.
    Inside,
    /// Draws where the count is 0, and adds 1.
    Once,
    /// Sets the count to 0, without a color.
    Clear,
}

/// How triangles are drawn.
#[derive(Clone, Copy, Debug)]
struct Pass<'a> {
    uniforms: Uniforms,
    image: Option<&'a Image>,
    blend: Blend,
    is_smooth: bool,
    stencil: Stencil,
}

/// An image with a stencil buffer.
#[derive(Clone, Debug)]
pub struct Picture {
    target: Target,
    images: BTreeMap<ImageId, Image>,
}

#[derive(Clone, Debug)]
struct Target {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
    stencil: Vec<u8>,
}

impl Picture {
    /// Starts with opaque black.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            target: Target {
                width,
                height,
                pixels: vec![[0, 0, 0, 0xFF]; width * height],
                stencil: vec![0; width * height],
            },
            images: BTreeMap::new(),
        }
    }

    pub fn width(&self) -> usize {
        self.target.width
    }

    pub fn height(&self) -> usize {
        self.target.height
    }

    /// Red, green, blue and alpha, row after row from the top.
    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.target.pixels
    }

    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        self.target.pixels[y * self.target.width + x]
    }

    /// Fills the whole picture with a color.
    pub fn clear(&mut self, color: [u8; 4]) {
        self.target.pixels.fill(color);
    }

    pub fn draw(&mut self, frame: &Frame) {
        for update in &frame.images {
            match update {
                ImageUpdate::Create { id, info } => {
                    let size = info.width * info.height * info.format.bytes_per_pixel();
                    let pixels = vec![0; size as usize];
                    self.images.insert(
                        *id,
                        Image {
                            info: *info,
                            pixels,
                        },
                    );
                }
                ImageUpdate::Write { id, rows, pixels } => {
                    if let Some(image) = self.images.get_mut(id) {
                        let row = image.info.width * image.info.format.bytes_per_pixel();
                        let start = (rows.start * row) as usize;
                        image.pixels[start..][..pixels.len()].copy_from_slice(pixels);
                    }
                }
                ImageUpdate::Delete { id } => {
                    self.images.remove(id);
                }
            }
        }

        let size = [self.target.width as f32, self.target.height as f32];
        let scale = [size[0] / frame.view[0], size[1] / frame.view[1]];
        let target = &mut self.target;
        let vertices =
            |range: &Range<u32>| &frame.vertices[range.start as usize..range.end as usize];
        let contours = |range: &Range<usize>| &frame.contours[range.clone()];
        for call in &frame.calls {
            let pass = Pass {
                uniforms: call.uniforms,
                image: call.image.and_then(|id| self.images.get(&id)),
                blend: call.blend,
                is_smooth: frame.flags.contains(Flags::ANTIALIAS),
                stencil: Stencil::Off,
            };
            let with = |stencil| Pass { stencil, ..pass };
            let mut strokes = |lines: &[Contour], pass: Pass<'_>| {
                for contour in lines {
                    target.strip(vertices(&contour.stroke), scale, &pass);
                }
            };
            match &call.shape {
                Shape::Fill {
                    contours: range,
                    bounds,
                } => {
                    for contour in contours(range) {
                        target.fan(vertices(&contour.fill), scale, &with(Stencil::Count));
                    }
                    for contour in contours(range) {
                        target.strip(vertices(&contour.stroke), scale, &with(Stencil::Outside));
                    }
                    target.strip(vertices(bounds), scale, &with(Stencil::Inside));
                }
                Shape::ConvexFill { contours: range } => {
                    for contour in contours(range) {
                        target.fan(vertices(&contour.fill), scale, &pass);
                        target.strip(vertices(&contour.stroke), scale, &pass);
                    }
                }
                Shape::Stroke { contours: range }
                    if frame.flags.contains(Flags::STENCIL_STROKES) =>
                {
                    strokes(
                        contours(range),
                        Pass {
                            uniforms: call.uniforms.opaque_part(),
                            ..with(Stencil::Once)
                        },
                    );
                    strokes(contours(range), with(Stencil::Outside));
                    strokes(contours(range), with(Stencil::Clear));
                }
                Shape::Stroke { contours: range } => strokes(contours(range), pass),
                Shape::Triangles { vertices: range } => {
                    for corners in vertices(range).as_chunks().0 {
                        target.triangle(corners, scale, &pass);
                    }
                }
            }
        }
    }
}

impl Target {
    fn fan(&mut self, vertices: &[Vertex], scale: [f32; 2], pass: &Pass<'_>) {
        for pair in vertices.get(1..).unwrap_or_default().windows(2) {
            self.triangle(&[vertices[0], pair[0], pair[1]], scale, pass);
        }
    }

    fn strip(&mut self, vertices: &[Vertex], scale: [f32; 2], pass: &Pass<'_>) {
        for (index, corners) in vertices.windows(3).enumerate() {
            let [a, b, c] = [corners[0], corners[1], corners[2]];
            // Every second triangle turns the other way.
            let corners = if index % 2 == 0 { [a, b, c] } else { [b, a, c] };
            self.triangle(&corners, scale, pass);
        }
    }

    fn triangle(&mut self, corners: &[Vertex; 3], scale: [f32; 2], pass: &Pass<'_>) {
        for fragment in rasterize(corners, scale, self.width, self.height) {
            let count = &mut self.stencil[fragment.index];
            if pass.stencil == Stencil::Count {
                *count = if fragment.is_front {
                    count.wrapping_add(1)
                } else {
                    count.wrapping_sub(1)
                };
                continue;
            }
            if !fragment.is_front {
                continue;
            }
            let Some(color) = shade(pass, &fragment) else {
                continue;
            };
            match pass.stencil {
                Stencil::Outside | Stencil::Once if *count != 0 => continue,
                Stencil::Once => *count = 1,
                Stencil::Inside if core::mem::take(count) == 0 => continue,
                Stencil::Clear => {
                    *count = 0;
                    continue;
                }
                _ => {}
            }
            let pixel = &mut self.pixels[fragment.index];
            let old = pixel.map(|part| f32::from(part) / 255.0);
            *pixel = blend(pass.blend, color, old).map(|part| roundf(part * 255.0) as u8);
        }
    }
}

fn blend(blend: Blend, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
    let src = src.map(|part| part.clamp(0.0, 1.0));
    core::array::from_fn(|part| {
        let factor = |factor| match factor {
            BlendFactor::Zero => 0.0,
            BlendFactor::One => 1.0,
            BlendFactor::SrcColor => src[part],
            BlendFactor::OneMinusSrcColor => 1.0 - src[part],
            BlendFactor::DstColor => dst[part],
            BlendFactor::OneMinusDstColor => 1.0 - dst[part],
            BlendFactor::SrcAlpha => src[3],
            BlendFactor::OneMinusSrcAlpha => 1.0 - src[3],
            BlendFactor::DstAlpha => dst[3],
            BlendFactor::OneMinusDstAlpha => 1.0 - dst[3],
            BlendFactor::SrcAlphaSaturate if part == 3 => 1.0,
            BlendFactor::SrcAlphaSaturate => src[3].min(1.0 - dst[3]),
        };
        let (src_factor, dst_factor) = if part == 3 {
            (blend.src_alpha, blend.dst_alpha)
        } else {
            (blend.src_rgb, blend.dst_rgb)
        };
        src[part] * factor(src_factor) + dst[part] * factor(dst_factor)
    })
}

/// Finds the pixels whose center is inside of a triangle. A center on an edge between two triangles
/// belongs to one of them.
fn rasterize(
    corners: &[Vertex; 3],
    [scale_x, scale_y]: [f32; 2],
    width: usize,
    height: usize,
) -> impl Iterator<Item = Fragment> + use<> {
    let snap = |value: f32| roundf(value * SUBPIXELS as f32) as i64;
    let cross = |[ax, ay]: [i64; 2], [bx, by]: [i64; 2], [cx, cy]: [i64; 2]| {
        (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
    };
    let [a, mut b, mut c] = *corners;
    let position = |corner: Vertex| [snap(corner.x * scale_x), snap(corner.y * scale_y)];
    let [pa, mut pb, mut pc] = [a, b, c].map(position);
    // The corners of the front go counterclockwise.
    let is_front = cross(pa, pb, pc) < 0;
    if is_front {
        (b, c) = (c, b);
        (pb, pc) = (pc, pb);
    }
    let area = cross(pa, pb, pc);

    let top = pa[1].min(pb[1]).min(pc[1]).div_euclid(SUBPIXELS).max(0);
    let bottom = pa[1].max(pb[1]).max(pc[1]).div_euclid(SUBPIXELS) + 1;
    let rows = if area == 0 {
        0..0
    } else {
        top..bottom.min(height as i64)
    };
    rows.flat_map(move |y| {
        let mut columns = 0..width as i64;
        let center = [SUBPIXELS / 2, y * SUBPIXELS + SUBPIXELS / 2];
        // The weight of each corner in the first column, and how much it changes with every column.
        let weights = [(pb, pc), (pc, pa), (pa, pb)].map(|(from, to)| {
            let first = cross(from, to, center);
            let step = (from[1] - to[1]) * SUBPIXELS;
            let is_top_or_left = to[1] < from[1] || (to[1] == from[1] && to[0] > from[0]);
            let spare = first - i64::from(!is_top_or_left);
            if step > 0 {
                columns.start = columns.start.max(-spare.div_euclid(step));
            } else if step < 0 {
                columns.end = columns.end.min(spare.div_euclid(-step) + 1);
            } else if spare < 0 {
                columns.end = 0;
            }
            (first, step)
        });
        columns.map(move |x| {
            let [wa, wb, wc] = weights.map(|(first, step)| (first + step * x) as f32 / area as f32);
            Fragment {
                index: y as usize * width + x as usize,
                position: [(x as f32 + 0.5) / scale_x, (y as f32 + 0.5) / scale_y],
                texture: [
                    a.u * wa + b.u * wb + c.u * wc,
                    a.v * wa + b.v * wb + c.v * wc,
                ],
                is_front,
            }
        })
    })
}

/// The fragment shader. Returns `None` for pixels that it discards.
fn shade(pass: &Pass<'_>, fragment: &Fragment) -> Option<[f32; 4]> {
    let uniforms = &pass.uniforms;
    let transform = |matrix: &[[f32; 4]; 3]| {
        let [x, y] = fragment.position;
        [0, 1].map(|row| matrix[0][row] * x + matrix[1][row] * y + matrix[2][row])
    };
    let mut scissor = 1.0;
    for (axis, distance) in transform(&uniforms.scissor_matrix).into_iter().enumerate() {
        let outside = fabsf(distance) - uniforms.scissor_extent[axis];
        scissor *= (0.5 - outside * uniforms.scissor_scale[axis]).clamp(0.0, 1.0);
    }
    let edge = if pass.is_smooth {
        let [u, v] = fragment.texture;
        ((1.0 - fabsf(u * 2.0 - 1.0)) * uniforms.stroke_multiplier).min(1.0) * v.min(1.0)
    } else {
        1.0
    };
    if edge < uniforms.stroke_threshold {
        return None;
    }

    let texel = |position: [f32; 2]| {
        let color = pass
            .image
            .map_or([0.0, 0.0, 0.0, 1.0], |image| image.sample(position));
        let [r, g, b, a] = color;
        match uniforms.texture_type {
            1 => [r * a, g * a, b * a, a],
            2 => [r; 4],
            _ => color,
        }
    };
    let (color, alpha) = if uniforms.kind == ShaderKind::FillGradient as i32 {
        let [x, y] = transform(&uniforms.paint_matrix);
        let radius = uniforms.radius;
        let dx = fabsf(x) - (uniforms.extent[0] - radius);
        let dy = fabsf(y) - (uniforms.extent[1] - radius);
        let (out_x, out_y) = (dx.max(0.0), dy.max(0.0));
        let distance = dx.max(dy).min(0.0) + sqrtf(out_x * out_x + out_y * out_y) - radius;
        let amount = ((distance + uniforms.feather * 0.5) / uniforms.feather).clamp(0.0, 1.0);
        let color = mix(uniforms.inner_color, uniforms.outer_color, amount);
        (color, edge * scissor)
    } else {
        let (position, alpha) = if uniforms.kind == ShaderKind::FillImage as i32 {
            let [x, y] = transform(&uniforms.paint_matrix);
            let [width, height] = uniforms.extent;
            ([x / width, y / height], edge * scissor)
        } else {
            (fragment.texture, scissor)
        };
        let texel = texel(position);
        let color = core::array::from_fn(|part| texel[part] * uniforms.inner_color[part]);
        (color, alpha)
    };
    Some(color.map(|part| part * alpha))
}
