// SPDX-License-Identifier: Zlib

//! Drawings with everything that the renderer has to tell apart.

use alloc::vec::Vec;
use core::f32::consts::TAU;

use libm::{cosf, sinf};
use nanovg::{
    BlendFactor, Color, CompositeOperation, Context, HorizontalAlign, ImageFlags, ImageId, LineCap,
    LineJoin, Paint, VerticalAlign, Winding,
};

const ORANGE: Color = Color::rgba(255, 128, 0, 160);
const BLUE: Color = Color::rgba(0, 96, 255, 200);

/// The same small picture with different flags.
pub struct Images(Vec<ImageId>);

impl Images {
    pub fn new(vg: &mut Context<'_>) -> Self {
        let mut pixels = Vec::new();
        for y in 0..8 {
            for x in 0..8 {
                let is_light = (x + y) % 2 == 0;
                pixels.extend([if is_light { 220 } else { 40 }, x * 32, y * 32, 60 + x * 24]);
            }
        }
        let all_flags = [
            ImageFlags::empty(),
            ImageFlags::REPEAT_X,
            ImageFlags::REPEAT_Y | ImageFlags::NEAREST,
            ImageFlags::REPEAT_X | ImageFlags::REPEAT_Y,
            ImageFlags::FLIP_Y | ImageFlags::NEAREST,
            ImageFlags::PREMULTIPLIED,
            ImageFlags::GENERATE_MIPMAPS | ImageFlags::REPEAT_X | ImageFlags::REPEAT_Y,
        ];
        let create = |flags| vg.create_image_rgba(8, 8, flags, &pixels[..]);
        Self(all_flags.map(create).to_vec())
    }
}

pub fn draw(vg: &mut Context<'_>, images: &Images) {
    for (index, &image) in images.0.iter().enumerate() {
        image_pattern(vg, [20.0 + index as f32 * 170.0, 20.0], image);
    }
    let operations = [
        CompositeOperation::SourceOver,
        CompositeOperation::SourceIn,
        CompositeOperation::SourceOut,
        CompositeOperation::Atop,
        CompositeOperation::DestinationOver,
        CompositeOperation::DestinationIn,
        CompositeOperation::DestinationOut,
        CompositeOperation::DestinationAtop,
        CompositeOperation::Lighter,
        CompositeOperation::Copy,
        CompositeOperation::Xor,
    ];
    for (index, operation) in operations.into_iter().enumerate() {
        let position = [20.0 + index as f32 * 88.0, 190.0];
        blend(vg, position, |vg| vg.global_composite_operation(operation));
    }
    let factors = [
        (BlendFactor::SrcColor, BlendFactor::OneMinusSrcColor),
        (BlendFactor::DstColor, BlendFactor::OneMinusDstColor),
        (BlendFactor::SrcAlphaSaturate, BlendFactor::DstAlpha),
    ];
    for (index, (src, dst)) in factors.into_iter().enumerate() {
        let position = [988.0 + index as f32 * 88.0, 190.0];
        blend(vg, position, |vg| vg.global_composite_blend_func(src, dst));
    }

    stars(vg, [20.0, 290.0]);
    strokes(vg, [20.0, 460.0]);
    text(vg, [20.0, 640.0]);
}

/// The pattern is smaller than the shape, turned, and has a scissor with another angle.
fn image_pattern(vg: &mut Context<'_>, [x, y]: [f32; 2], image: ImageId) {
    vg.save();
    vg.translate(x, y);
    vg.rotate(0.1);
    vg.scissor(5.0, 0.0, 130.0, 130.0);
    vg.rotate(-0.1);
    vg.intersect_scissor(0.0, 0.0, 150.0, 150.0);
    vg.begin_path();
    vg.rounded_rect(0.0, 0.0, 150.0, 150.0, 20.0);
    vg.fill_paint(Paint::image_pattern(
        40.0, 20.0, 70.0, 60.0, 0.3, image, 0.9,
    ));
    vg.fill();
    vg.restore();
}

/// A shape on another one. The colors below are half transparent.
fn blend(vg: &mut Context<'_>, [x, y]: [f32; 2], set: impl Fn(&mut Context<'_>)) {
    vg.save();
    vg.global_composite_operation(CompositeOperation::Copy);
    vg.shape_anti_alias(false);
    vg.begin_path();
    vg.rect(x, y, 80.0, 80.0);
    let below = Paint::linear_gradient([x, y], [x + 80.0, y], BLUE, Color::rgba(0, 0, 0, 0));
    vg.fill_paint(below);
    vg.fill();
    set(vg);
    vg.begin_path();
    vg.rect(x + 10.0, y + 10.0, 60.0, 30.0);
    vg.fill_color(ORANGE);
    vg.fill();
    vg.begin_path();
    vg.circle(x + 40.0, y + 60.0, 15.0);
    vg.circle(x + 50.0, y + 60.0, 10.0);
    vg.path_winding(Winding::HOLE);
    vg.fill();
    vg.restore();
}

/// Shapes that cross themselves and have holes.
fn stars(vg: &mut Context<'_>, [x, y]: [f32; 2]) {
    for index in 0..7 {
        let points = 5 + index * 2;
        let (cx, cy) = (x + 75.0 + index as f32 * 170.0, y + 75.0);
        vg.begin_path();
        for point in 0..points {
            let angle = (point * (points / 2)) as f32 / points as f32 * TAU;
            let (px, py) = (cx + sinf(angle) * 74.0, cy - cosf(angle) * 74.0);
            if point == 0 {
                vg.move_to(px, py);
            } else {
                vg.line_to(px, py);
            }
        }
        vg.close_path();
        if index % 2 == 1 {
            vg.ellipse(cx, cy, 20.0, 30.0);
            vg.path_winding(Winding::HOLE);
        }
        let paint = Paint::radial_gradient([cx, cy], 10.0, 80.0, ORANGE, BLUE);
        vg.fill_paint(paint);
        vg.fill();
    }
}

/// Transparent lines that cross themselves.
fn strokes(vg: &mut Context<'_>, [x, y]: [f32; 2]) {
    let caps = [LineCap::Butt, LineCap::Round, LineCap::Square];
    let joins = [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel];
    for index in 0..9 {
        let x = x + index as f32 * 138.0;
        vg.save();
        vg.line_cap(caps[index / 3]);
        vg.line_join(joins[index % 3]);
        vg.stroke_width(0.5 + index as f32 * 3.0);
        vg.stroke_color(if index % 2 == 0 { ORANGE } else { BLUE });
        vg.begin_path();
        vg.move_to(x + 20.0, y + 20.0);
        vg.line_to(x + 110.0, y + 110.0);
        vg.bezier_to(x + 130.0, y + 10.0, x + 90.0, y, x + 20.0, y + 120.0);
        vg.quad_to(x, y + 40.0, x + 110.0, y + 50.0);
        vg.stroke();
        vg.restore();
    }
}

fn text(vg: &mut Context<'_>, [x, y]: [f32; 2]) {
    vg.save();
    vg.font_face("sans");
    vg.text_align((HorizontalAlign::Left, VerticalAlign::Top));
    let mut x = x;
    for (size, blur) in [
        (12.0, 0.0),
        (18.0, 0.0),
        (32.0, 0.0),
        (48.0, 0.0),
        (48.0, 4.0),
    ] {
        vg.font_size(size);
        vg.font_blur(blur);
        vg.fill_color(Color::rgba(255, 255, 255, 220));
        x = vg.text(x, y, "Vectors & text") + 10.0;
    }
    vg.restore();
}
